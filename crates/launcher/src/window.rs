use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;

use eframe::egui::{
    self, Align, Button, CentralPanel, Color32, Context, Key, Layout, ProgressBar, RichText,
    ViewportBuilder, ViewportCommand,
};

use crate::start;
use crate::update::{Download, Game, Next, Settings};

pub(crate) const TITLE: &str = "Demo";
const ACCENT: Color32 = Color32::from_rgb(40, 130, 150);

#[derive(Clone)]
enum State {
    Checking,
    Downloading {
        what: Download,
        done: u64,
        total: u64,
    },
    Ready(Game),
    Failed(String),
    /// Another program has started, so the window can close.
    Done,
}

pub(crate) fn show(settings: Arc<Settings>) -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_app_id("demo-launcher")
            .with_inner_size([440.0, 230.0])
            .with_resizable(false)
            .with_maximize_button(false),
        centered: true,
        ..Default::default()
    };
    eframe::run_native(
        TITLE,
        options,
        Box::new(|creation| {
            let context = &creation.egui_ctx;
            context.set_theme(egui::Theme::Dark);
            // A viewport command would only apply after the window appears, and Windows may then
            // keep a light title bar.
            if let Some(window) = creation.winit_window() {
                window.set_theme(Some(winit::window::Theme::Dark));
            }
            let window = Window {
                settings,
                state: Arc::new(Mutex::new(State::Checking)),
            };
            window.update(context);
            Ok(Box::new(window))
        }),
    )
}

struct Window {
    settings: Arc<Settings>,
    state: Arc<Mutex<State>>,
}

fn lock(state: &Mutex<State>) -> MutexGuard<'_, State> {
    state.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Window {
    /// Looks for updates without blocking the window.
    fn update(&self, context: &Context) {
        *lock(&self.state) = State::Checking;
        let settings = Arc::clone(&self.settings);
        let state = Arc::clone(&self.state);
        let context = context.clone();
        thread::spawn(move || {
            let set = |new| {
                *lock(&state) = new;
                context.request_repaint();
            };
            let next = settings.prepare(&|what, done, total| {
                set(State::Downloading { what, done, total });
            });
            set(match next {
                Ok(Next::Play(game)) => State::Ready(game),
                Ok(Next::Restart(version)) => {
                    started(start::launcher(&settings.launcher, &version))
                }
                Err(error) => State::Failed(format!("{error:#}")),
            });
        });
    }

    fn play(&self, folder: &Path) {
        *lock(&self.state) = started(start::game(folder));
    }
}

fn started(result: eyre::Result<()>) -> State {
    match result {
        Ok(()) => State::Done,
        Err(error) => State::Failed(format!("{error:#}")),
    }
}

fn megabytes(bytes: u64) -> f64 {
    bytes as f64 / 1e6
}

fn big_button(ui: &mut egui::Ui, text: &str) -> bool {
    let text = RichText::new(text)
        .size(18.0)
        .strong()
        .color(Color32::WHITE);
    let button = Button::new(text)
        .fill(ACCENT)
        .min_size([160.0, 42.0].into());
    ui.add(button).clicked() || ui.input(|input| input.key_pressed(Key::Enter))
}

impl eframe::App for Window {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let state = lock(&self.state).clone();
        CentralPanel::default().show(ui, |ui| {
            ui.with_layout(Layout::top_down(Align::Center), |ui| {
                ui.add_space(18.0);
                ui.label(RichText::new(TITLE).size(30.0).strong());
                ui.add_space(14.0);
                match state {
                    State::Checking => {
                        ui.label("Looking for updates...");
                        ui.add_space(10.0);
                        ui.spinner();
                    }
                    State::Downloading { what, done, total } => {
                        ui.label(match what {
                            Download::Launcher => "Updating the launcher",
                            Download::Game => "Downloading the game",
                        });
                        ui.add_space(10.0);
                        let progress = done as f32 / total.max(1) as f32;
                        let bar = ProgressBar::new(progress).desired_width(340.0).fill(ACCENT);
                        ui.add(bar.show_percentage());
                        ui.add_space(4.0);
                        ui.weak(format!(
                            "{:.1} of {:.1} MB",
                            megabytes(done),
                            megabytes(total)
                        ));
                    }
                    State::Ready(game) => {
                        ui.label(format!("Version {}", game.version));
                        ui.add_space(12.0);
                        if big_button(ui, "Play") {
                            self.play(&game.folder);
                            ui.ctx().request_repaint();
                        }
                        if let Some(warning) = game.warning {
                            ui.add_space(8.0);
                            ui.weak("Could not update. This may not be the latest version.")
                                .on_hover_text(warning);
                        }
                    }
                    State::Failed(error) => {
                        ui.label(error);
                        ui.add_space(12.0);
                        if big_button(ui, "Try again") {
                            self.update(ui.ctx());
                        }
                    }
                    State::Done => ui.ctx().send_viewport_cmd(ViewportCommand::Close),
                }
            });
        });
    }
}
