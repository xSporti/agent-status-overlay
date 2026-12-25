#![windows_subsystem = "windows"]

mod cli;

use agent_status_core::broker::{Broker, default_pipe};
use agent_status_core::chime::{Chime, Watch};
use agent_status_core::config::Config;
use agent_status_core::language::{self, Language, tr};
use agent_status_core::snapshot::{Card, Collector, State};
use agent_status_core::usage::{self, Refresher, Usage};
use agent_status_core::{claude_dir, now_ms};
use agent_status_overlay::sound;
use agent_status_overlay::theme;
use agent_status_overlay::tray;
use agent_status_overlay::view::{Action, View, WIDTH};
use agent_status_overlay::window::{self, Window};
use eframe::egui::{self, ViewportBuilder, ViewportCommand};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::process::ExitCode;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

const MAX_HEIGHT: f32 = 860.0;

type Shared = Mutex<(Vec<Card>, Option<Usage>)>;

/// Wakes the worker before its next regular round.
enum Wake {
    Changed,
    ClearDone,
    Dragged,
    Monitor(isize),
    Mute(bool),
    Tray(tray::Event),
}

struct App {
    view: View,
    data: Arc<Shared>,
    broker: Broker,
    window: Window,
    worker: Sender<Wake>,
    height: f32,
}

fn main() -> ExitCode {
    language::set(Config::load().language.unwrap_or_else(Language::of_windows));
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    if !args.is_empty() {
        return cli::main(&args);
    }
    overlay();
    ExitCode::SUCCESS
}

fn overlay() {
    let (wake, woken) = channel();
    let notify = wake.clone();
    let broker = match Broker::start(&default_pipe(), false, move || drop(notify.send(Wake::Changed))) {
        Ok(broker) => broker,
        // Started again, for example from the start menu: bring up the running one.
        Err(_) if tray::show_running() => return,
        Err(error) => return window::error_box(&format!(
            "{}\n\n{error}",
            tr("Start nicht möglich, läuft das Overlay schon?", "Cannot start. Is the overlay already running?")
        )),
    };
    // Starting the program is all it takes to set it up. A development build leaves the
    // installed hook alone. In the background, because the shortcut takes a moment.
    if !cfg!(debug_assertions) {
        std::thread::spawn(|| {
            if let Err(error) = cli::setup() {
                window::error_box(&format!("{}:\n\n{error}", tr("Einrichten nicht möglich", "Setup failed")));
            }
        });
    }
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_title("agent-status")
            .with_inner_size([WIDTH, 60.0])
            .with_transparent(true)
            .with_decorations(false)
            .with_resizable(false)
            .with_taskbar(false)
            .with_active(false)
            .with_always_on_top(),
        ..Default::default()
    };
    let result = eframe::run_native("agent-status", options, Box::new(move |cc| Ok(Box::new(App::new(cc, broker, wake, woken)?))));
    tray::remove();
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
        let RawWindowHandle::Win32(handle) = cc.window_handle()?.as_raw() else { return Err(tr("kein Win32-Fenster", "no Win32 window").into()) };
        let window = Window::new(handle.hwnd.get());
        theme::fonts(&cc.egui_ctx);
        theme::style(&cc.egui_ctx);
        let data = Arc::new(Shared::default());
        let (ctx, shared, source) = (cc.egui_ctx.clone(), data.clone(), broker.clone());
        let notify = worker.clone();
        let clicks = worker.clone();
        tray::start(window, move |event| drop(clicks.send(Wake::Tray(event))));
        std::thread::spawn(move || work(&ctx, &shared, &source, window, &notify, &woken));
        Ok(Self { view: View::new(window.blur(), !Config::load().sound), data, broker, window, worker, height: 0.0 })
    }
}

/// Collects data and controls visibility. A hidden window gets no frames, so this
/// cannot happen in the UI thread.
fn work(ctx: &egui::Context, shared: &Shared, broker: &Broker, window: Window, notify: &Sender<Wake>, woken: &Receiver<Wake>) {
    let mut collector = Collector::new(claude_dir()).with_history(Config::path().with_file_name("history.json"));
    let mut config = Config::load();
    let mut watch = Watch::default();
    let mut refresher = Refresher::default();
    // What the user chose in the tray. None shows the window whenever there are cards.
    let mut chosen = None;
    loop {
        let sessions = collector.sessions();
        broker.reconcile(&sessions);
        let cards = collector.cards(&sessions, &broker.pending(), now_ms(), config.keep());
        if chosen == Some(true) && !cards.is_empty() {
            chosen = None; // Shown anyway, and hidden again once all is gone.
        }
        let wanted = chosen.unwrap_or(!cards.is_empty());
        // Look even when muted, so that turning the sound on does not replay old news.
        if let Some(chime) = watch.look(&cards).filter(|_| config.sound) {
            sound::play(chime);
        }
        let usage = usage::read();
        // Nothing uses up the limits while all is done, so look less often then.
        let pause = if cards.iter().all(|card| card.state == State::Done) { 6 } else { 1 };
        let notify = notify.clone();
        refresher.tick(usage.as_ref(), now_ms(), config.usage_minutes * 60_000 * pause, move || drop(notify.send(Wake::Changed)));
        *shared.lock().unwrap_or_else(PoisonError::into_inner) = (cards, usage);
        if wanted && !window.is_ready() {
            window.show(&config);
        } else if !wanted && window.is_visible() {
            window.hide();
        }
        ctx.request_repaint();
        match woken.recv_timeout(Duration::from_secs(1)) {
            Ok(Wake::Mute(muted)) => {
                config.sound = !muted;
                let _ = config.save();
                if config.sound {
                    sound::play(Chime::Finished); // Shows how loud it is.
                }
            }
            Ok(Wake::Tray(tray::Event::Show)) => chosen = Some(true),
            Ok(Wake::Tray(tray::Event::Hide)) => chosen = Some(false),
            Ok(Wake::Tray(tray::Event::Language(language))) => {
                language::set(language);
                collector.retell();
                config.language = Some(language);
                let _ = config.save();
            }
            Ok(Wake::Tray(tray::Event::Quit)) => {
                // A hidden window gets no frames, so it would never see a close command.
                tray::remove();
                std::process::exit(0);
            }
            Ok(Wake::ClearDone) => collector.clear_done(now_ms(), config.keep()),
            Ok(Wake::Dragged) => {
                while window::mouse_down() {
                    std::thread::sleep(Duration::from_millis(50));
                }
                window.remember(&mut config);
                let _ = config.save();
            }
            Ok(Wake::Monitor(step)) => {
                config.display = window.neighbor(step).unwrap_or(config.display);
                window.place(&config);
                let _ = config.save();
            }
            _ => {}
        }
    }
}

impl eframe::App for App {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0; 4] // The view draws the background, half transparent on glass.
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let (cards, usage) = self.data.lock().unwrap_or_else(PoisonError::into_inner).clone();
        let (actions, height) = self.view.show(ui, &cards, usage.as_ref(), now_ms());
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
                Action::Mute(muted) => drop(self.worker.send(Wake::Mute(muted))),
                Action::ClearDone => drop(self.worker.send(Wake::ClearDone)),
                Action::Drag => {
                    ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
                    let _ = self.worker.send(Wake::Dragged);
                }
                Action::Monitor(step) => drop(self.worker.send(Wake::Monitor(step))),
                Action::Quit => ui.ctx().send_viewport_cmd(ViewportCommand::Close),
            }
        }
    }
}
