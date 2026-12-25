//! Icon in the notification area. It has its own thread, because the overlay window gets
//! no events while it is hidden.

use crate::window::{Window, wide};
use agent_status_core::icon;
use agent_status_core::language::{self, Language, tr};
use std::ptr::{null, null_mut};
use std::sync::OnceLock;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW, Shell_NotifyIconW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Event {
    Show,
    Hide,
    Language(Language),
    Quit,
}

struct Tray {
    overlay: Window,
    send: Box<dyn Fn(Event) + Send + Sync>,
    /// Sent by Explorer when it restarts and has forgotten all icons.
    taskbar_created: u32,
}

static TRAY: OnceLock<Tray> = OnceLock::new();

const CLASS: &str = "agent-status-tray";
const CLICKED: u32 = WM_APP + 1;
const SHOW: u32 = WM_APP + 2;
const TOGGLE_ITEM: usize = 1;
const QUIT_ITEM: usize = 2;
const GERMAN_ITEM: usize = 3;
const ENGLISH_ITEM: usize = 4;

/// Adds the icon and reports clicks until the process ends.
pub fn start(overlay: Window, send: impl Fn(Event) + Send + Sync + 'static) {
    std::thread::spawn(move || {
        // SAFETY: all strings and structs outlive the calls that read them, and the window
        // belongs to this thread, which runs its message loop.
        unsafe {
            let taskbar_created = RegisterWindowMessageW(wide("TaskbarCreated").as_ptr());
            if TRAY.set(Tray { overlay, send: Box::new(send), taskbar_created }).is_err() {
                return;
            }
            let (class, instance) = (wide(CLASS), GetModuleHandleW(null()));
            let mut info: WNDCLASSW = std::mem::zeroed();
            info.lpfnWndProc = Some(handle);
            info.hInstance = instance;
            info.lpszClassName = class.as_ptr();
            RegisterClassW(&info);
            // A normal hidden window: message-only windows do not hear about Explorer restarts.
            let window =
                CreateWindowExW(0, class.as_ptr(), class.as_ptr(), 0, 0, 0, 0, 0, null_mut(), null_mut(), instance, null());
            if window.is_null() {
                return;
            }
            add(window);
            let mut message: MSG = std::mem::zeroed();
            while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
                DispatchMessageW(&message);
            }
        }
    });
}

/// Asks an overlay that is already running to show itself. False if there is none.
pub fn show_running() -> bool {
    // SAFETY: plain lookup and message without pointers.
    unsafe {
        let window = FindWindowW(wide(CLASS).as_ptr(), null());
        !window.is_null() && PostMessageW(window, SHOW, 0, 0) != 0
    }
}

/// Takes the icon away. Without this it stays until the mouse moves over it.
pub fn remove() {
    // SAFETY: see `show_running`. The struct outlives the call.
    unsafe {
        let window = FindWindowW(wide(CLASS).as_ptr(), null());
        if !window.is_null() {
            Shell_NotifyIconW(NIM_DELETE, &entry(window));
        }
    }
}

fn entry(window: HWND) -> NOTIFYICONDATAW {
    // SAFETY: NOTIFYICONDATAW is plain data.
    let mut entry: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
    entry.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    entry.hWnd = window;
    entry.uID = 1;
    entry
}

/// Fails while Explorer is not ready yet. It then sends `TaskbarCreated` later.
unsafe fn add(window: HWND) {
    let mut entry = entry(window);
    entry.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
    entry.uCallbackMessage = CLICKED;
    for (target, letter) in entry.szTip.iter_mut().zip(wide("agent-status")) {
        *target = letter;
    }
    // SAFETY: the image has the documented format, and Windows copies icon and entry.
    unsafe {
        let size = GetSystemMetrics(SM_CXSMICON);
        let image = icon::image(size as u32);
        entry.hIcon = CreateIconFromResourceEx(image.as_ptr(), image.len() as u32, 1, 0x0003_0000, size, size, LR_DEFAULTCOLOR);
        Shell_NotifyIconW(NIM_ADD, &entry);
        DestroyIcon(entry.hIcon);
    }
}

unsafe extern "system" fn handle(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let Some(tray) = TRAY.get() else { return unsafe { DefWindowProcW(window, message, wparam, lparam) } };
    let toggle = || (tray.send)(if tray.overlay.is_visible() { Event::Hide } else { Event::Show });
    match message {
        CLICKED => match lparam as u32 {
            WM_LBUTTONUP => toggle(),
            WM_RBUTTONUP => match unsafe { menu(window, tray.overlay.is_visible()) } {
                TOGGLE_ITEM => toggle(),
                GERMAN_ITEM => (tray.send)(Event::Language(Language::German)),
                ENGLISH_ITEM => (tray.send)(Event::Language(Language::English)),
                QUIT_ITEM => (tray.send)(Event::Quit),
                _ => {}
            },
            _ => {}
        },
        SHOW => (tray.send)(Event::Show),
        _ if message == tray.taskbar_created => unsafe { add(window) },
        _ => return unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
    0
}

/// Opens the menu at the mouse and returns the chosen item, 0 for none.
unsafe fn menu(window: HWND, visible: bool) -> usize {
    // SAFETY: the menu lives until DestroyMenu, which takes the submenu along. The strings are copied.
    unsafe {
        let menu = CreatePopupMenu();
        let toggle = if visible { tr("Verstecken", "Hide") } else { tr("Anzeigen", "Show") };
        AppendMenuW(menu, MF_STRING, TOGGLE_ITEM, wide(toggle).as_ptr());
        // Named in both languages, so that everyone finds the way back.
        let languages = CreatePopupMenu();
        AppendMenuW(languages, MF_STRING, GERMAN_ITEM, wide("Deutsch").as_ptr());
        AppendMenuW(languages, MF_STRING, ENGLISH_ITEM, wide("English").as_ptr());
        let current = if language::current() == Language::German { GERMAN_ITEM } else { ENGLISH_ITEM };
        CheckMenuRadioItem(languages, GERMAN_ITEM as u32, ENGLISH_ITEM as u32, current as u32, MF_BYCOMMAND);
        AppendMenuW(menu, MF_POPUP, languages as usize, wide("Sprache / Language").as_ptr());
        AppendMenuW(menu, MF_STRING, QUIT_ITEM, wide(tr("Beenden", "Quit")).as_ptr());
        SetMenuDefaultItem(menu, TOGGLE_ITEM as u32, 0);
        let mut mouse = POINT { x: 0, y: 0 };
        GetCursorPos(&mut mouse);
        // Without the foreground, a click elsewhere would not close the menu.
        SetForegroundWindow(window);
        let chosen = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON, mouse.x, mouse.y, 0, window, null());
        DestroyMenu(menu);
        chosen as usize
    }
}
