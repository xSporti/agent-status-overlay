//! Win32 parts: show without stealing focus, monitor choice, VS Code window lookup.

use agent_status_core::config::Config;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT};
use windows_sys::Win32::Graphics::Dwm::{DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute};
use windows_sys::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITORINFO, MONITORINFOEXW,
    MonitorFromWindow,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy)]
pub struct Window(isize);

struct Monitor {
    number: u32,
    area: RECT,
    primary: bool,
}

impl Window {
    pub fn new(handle: isize) -> Self {
        let window = Self(handle);
        let round = DWMWCP_ROUND;
        // SAFETY: valid window handle, pointer and size describe a live i32.
        unsafe {
            DwmSetWindowAttribute(window.hwnd(), DWMWA_WINDOW_CORNER_PREFERENCE as u32, (&raw const round).cast(), 4);
        }
        window
    }

    fn hwnd(self) -> HWND {
        self.0 as HWND
    }

    pub fn is_visible(self) -> bool {
        // SAFETY: plain query on a window handle, as in the methods below.
        unsafe { IsWindowVisible(self.hwnd()) != 0 }
    }

    /// Visible and prepared by `show`. The UI library shows the window on its own at
    /// startup and may reset the styles, so visibility alone is not enough.
    pub fn is_ready(self) -> bool {
        let style = unsafe { GetWindowLongPtrW(self.hwnd(), GWL_EXSTYLE) };
        self.is_visible() && style & WS_EX_NOACTIVATE as isize != 0
    }

    pub fn hide(self) {
        unsafe { ShowWindow(self.hwnd(), SW_HIDE) };
    }

    /// Shows the window topmost at its configured place, without activating it.
    pub fn show(self, config: &Config) {
        unsafe {
            // Clicks on buttons must not pull the keyboard out of the editor.
            let style = GetWindowLongPtrW(self.hwnd(), GWL_EXSTYLE);
            SetWindowLongPtrW(self.hwnd(), GWL_EXSTYLE, style | WS_EX_NOACTIVATE as isize | WS_EX_TOOLWINDOW as isize);
            ShowWindow(self.hwnd(), SW_SHOWNOACTIVATE);
        }
        self.place(config);
    }

    pub fn place(self, config: &Config) {
        let monitors = monitors();
        let Some(monitor) = monitors
            .iter()
            .find(|monitor| monitor.number == config.display)
            .or_else(|| monitors.iter().find(|monitor| !monitor.primary))
            .or_else(|| monitors.first())
        else {
            return;
        };
        let flags = SWP_NOACTIVATE | SWP_NOSIZE;
        // Twice: moving to a monitor with another scaling changes the width.
        for _ in 0..2 {
            let width = self.rect().right - self.rect().left;
            let x = (monitor.area.right - width - config.right).max(monitor.area.left);
            let y = (monitor.area.top + config.top).min(monitor.area.bottom - 60);
            unsafe { SetWindowPos(self.hwnd(), HWND_TOPMOST, x, y, 0, 0, flags) };
        }
    }

    /// Reads the current place into the config.
    pub fn remember(self, config: &mut Config) {
        let handle = unsafe { MonitorFromWindow(self.hwnd(), MONITOR_DEFAULTTONEAREST) };
        if let Some(monitor) = monitor_info(handle) {
            let rect = self.rect();
            config.display = monitor.number;
            config.right = monitor.area.right - rect.right;
            config.top = rect.top - monitor.area.top;
        }
    }

    pub fn take_keyboard(self) {
        unsafe { SetForegroundWindow(self.hwnd()) };
    }

    fn rect(self) -> RECT {
        let mut rect = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        unsafe { GetWindowRect(self.hwnd(), &mut rect) };
        rect
    }
}

pub fn mouse_down() -> bool {
    unsafe { GetAsyncKeyState(i32::from(VK_LBUTTON)) < 0 }
}

pub fn next_display(current: u32) -> u32 {
    let mut numbers: Vec<u32> = monitors().iter().map(|monitor| monitor.number).collect();
    numbers.sort_unstable();
    numbers.iter().copied().find(|number| *number > current).or(numbers.first().copied()).unwrap_or(current)
}

fn monitors() -> Vec<Monitor> {
    unsafe extern "system" fn collect(handle: HMONITOR, _: HDC, _: *mut RECT, list: LPARAM) -> i32 {
        // SAFETY: `list` is the vector passed below, alive during the enumeration.
        let list = unsafe { &mut *(list as *mut Vec<Monitor>) };
        list.extend(monitor_info(handle));
        1
    }
    let mut list: Vec<Monitor> = Vec::new();
    unsafe { EnumDisplayMonitors(null_mut(), null(), Some(collect), &raw mut list as LPARAM) };
    list
}

fn monitor_info(handle: HMONITOR) -> Option<Monitor> {
    // SAFETY: MONITORINFOEXW is plain data, and cbSize tells Windows its real size.
    let mut info: MONITORINFOEXW = unsafe { std::mem::zeroed() };
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    if unsafe { GetMonitorInfoW(handle, (&raw mut info).cast::<MONITORINFO>()) } == 0 {
        return None;
    }
    let device = String::from_utf16_lossy(&info.szDevice);
    Some(Monitor {
        number: device.trim_end_matches('\0').rsplit("DISPLAY").next()?.parse().ok()?,
        area: info.monitorInfo.rcWork,
        primary: info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
    })
}

/// Brings the VS Code window with this project folder to the front.
pub fn show_project(project: &str) {
    struct Search<'a> {
        project: &'a str,
        found: HWND,
    }
    unsafe extern "system" fn check(window: HWND, search: LPARAM) -> i32 {
        // SAFETY: `search` is the struct passed below, alive during the enumeration.
        let search = unsafe { &mut *(search as *mut Search) };
        let mut title = [0u16; 512];
        let length = unsafe { GetWindowTextW(window, title.as_mut_ptr(), title.len() as i32) };
        let title = String::from_utf16_lossy(&title[..length.max(0) as usize]);
        let mut parts = title.split(" - ");
        if title.contains("Visual Studio Code") && parts.any(|part| part.trim() == search.project) {
            search.found = window;
            return 0;
        }
        1
    }
    let mut search = Search { project, found: null_mut() };
    unsafe {
        EnumWindows(Some(check), &raw mut search as LPARAM);
        if !search.found.is_null() {
            if IsIconic(search.found) != 0 {
                ShowWindow(search.found, SW_RESTORE);
            }
            SetForegroundWindow(search.found);
        }
    }
}

pub fn error_box(text: &str) {
    let wide = |text: &str| text.encode_utf16().chain([0]).collect::<Vec<u16>>();
    unsafe { MessageBoxW(null_mut(), wide(text).as_ptr(), wide("agent-status").as_ptr(), MB_ICONERROR) };
}
