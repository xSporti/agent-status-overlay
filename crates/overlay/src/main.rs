#![windows_subsystem = "windows"]

mod window;

use agent_status_core::broker::{Broker, default_pipe};
use agent_status_core::config::Config;
use agent_status_core::snapshot::{Card, Collector};
use agent_status_core::{claude_dir, now_ms};
use agent_status_overlay::view::{Action, View, WIDTH, style};
use eframe::egui::{self, FontData, FontDefinitions, FontFamily, ViewportBuilder, ViewportCommand};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;
use window::Window;

const MAX_HEIGHT: f32 = 860.0;

/// Wakes the worker before its next regular round.
enum Wake {
    Changed,
    Dragged,
    NextMonitor,
}

struct App {
    view: View,
    cards: Arc<Mutex<Vec<Card>>>,
    broker: Broker,
    window: Window,
    worker: Sender<Wake>,
    height: f32,
}

fn main() {
    let (wake, woken) = channel();
    let notify = wake.clone();
    let broker = match Broker::start(&default_pipe(), false, move || drop(notify.send(Wake::Changed))) {
        Ok(broker) => broker,
        Err(error) => return window::error_box(&format!("Start nicht möglich, läuft das Overlay schon?\n\n{error}")),
    };
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_title("agent-status")
            .with_inner_size([WIDTH, 60.0])
            .with_decorations(false)
            .with_resizable(false)
            .with_taskbar(false)
            .with_active(false)
            .with_always_on_top(),
        ..Default::default()
    };
    let result = eframe::run_native("agent-status", options, Box::new(move |cc| Ok(Box::new(App::new(cc, broker, wake, woken)?))));
    if let Err(error) = result {
        window::error_box(&error.to_string());
    }
}

impl App {
    fn new(
        cc: &eframe::CreationContext,
        broker: Broker,
        worker: Sender<Wake>,
        woken: Receiver<Wake>,
    ) -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        let RawWindowHandle::Win32(handle) = cc.window_handle()?.as_raw() else { return Err("kein Win32-Fenster".into()) };
        let window = Window::new(handle.hwnd.get());
        system_font(&cc.egui_ctx);
        style(&cc.egui_ctx);
        let cards = Arc::new(Mutex::new(Vec::new()));
        let (ctx, shared, source) = (cc.egui_ctx.clone(), cards.clone(), broker.clone());
        std::thread::spawn(move || work(&ctx, &shared, &source, window, &woken));
        Ok(Self { view: View::default(), cards, broker, window, worker, height: 0.0 })
    }
}

/// Collects data and controls visibility. A hidden window gets no frames, so this
/// cannot happen in the UI thread.
fn work(ctx: &egui::Context, shared: &Mutex<Vec<Card>>, broker: &Broker, window: Window, woken: &Receiver<Wake>) {
    let mut collector = Collector::new(claude_dir());
    let mut config = Config::load();
    loop {
        let sessions = collector.sessions();
        broker.reconcile(&sessions);
        let cards = collector.cards(&sessions, &broker.pending(), now_ms(), config.finished_minutes * 60_000);
        let wanted = !cards.is_empty();
        *shared.lock().unwrap_or_else(PoisonError::into_inner) = cards;
        if wanted && !window.is_ready() {
            window.show(&config);
        } else if !wanted && window.is_visible() {
            window.hide();
        }
        ctx.request_repaint();
        match woken.recv_timeout(Duration::from_secs(1)) {
            Ok(Wake::Dragged) => {
                while window::mouse_down() {
                    std::thread::sleep(Duration::from_millis(50));
                }
                window.remember(&mut config);
                let _ = config.save();
            }
            Ok(Wake::NextMonitor) => {
                config.display = window::next_display(config.display);
                window.place(&config);
                let _ = config.save();
            }
            _ => {}
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let cards = self.cards.lock().unwrap_or_else(PoisonError::into_inner).clone();
        let (actions, height) = self.view.show(ui, &cards, now_ms());
        let limit = ui.input(|input| input.viewport().monitor_size).map_or(MAX_HEIGHT, |size| MAX_HEIGHT.min(size.y * 0.85));
        let height = height.min(limit).ceil();
        if (height - self.height).abs() >= 1.0 {
            self.height = height;
            ui.ctx().send_viewport_cmd(ViewportCommand::InnerSize(egui::vec2(WIDTH, height)));
        }
        for action in actions {
            match action {
                Action::Decide(id, decision) => drop(self.broker.decide(id, &decision)),
                Action::ShowProject(project) => window::show_project(&project),
                Action::TakeKeyboard => self.window.take_keyboard(),
                Action::Drag => {
                    ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
                    let _ = self.worker.send(Wake::Dragged);
                }
                Action::NextMonitor => drop(self.worker.send(Wake::NextMonitor)),
                Action::Quit => ui.ctx().send_viewport_cmd(ViewportCommand::Close),
            }
        }
    }
}

/// Segoe UI if present. The bundled font stays as fallback for missing glyphs.
fn system_font(ctx: &egui::Context) {
    let windows = std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".into());
    if let Ok(bytes) = std::fs::read(format!(r"{windows}\Fonts\segoeui.ttf")) {
        let mut fonts = FontDefinitions::default();
        fonts.font_data.insert("segoe".into(), Arc::new(FontData::from_owned(bytes)));
        fonts.families.entry(FontFamily::Proportional).or_default().insert(0, "segoe".into());
        ctx.set_fonts(fonts);
    }
}
