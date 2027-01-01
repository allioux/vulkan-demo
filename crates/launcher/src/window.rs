use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;

use eframe::egui::{
    self, Align, Align2, Button, CentralPanel, Color32, ColorImage, Context, CornerRadius,
    FontData, FontDefinitions, FontFamily, FontId, Frame, Key, Layout, Mesh, Pos2, ProgressBar,
    Rect, RichText, Stroke, TextureHandle, TextureOptions, Vec2, ViewportBuilder, ViewportCommand,
    Visuals,
};

use crate::start;
use crate::update::{Download, Game, Next, Settings};

pub(crate) const TITLE: &str = "Dream Garden";
const PLAY: &str = "I CONSENT TO THE DREAM";
const SIZE: Vec2 = Vec2::new(600.0, 380.0);
/// Where the text starts, below the face in the picture.
const TEXT_TOP: f32 = 264.0;

/// The start of Dream Garden, at twice the window's size for sharp screens.
const GARDEN: &[u8] = include_bytes!("../assets/garden.jpg");
const DREAMY_FONT: &[u8] = include_bytes!("../assets/rakkas.ttf");

const NIGHT: Color32 = Color32::from_rgb(8, 9, 22);
const CREAM: Color32 = Color32::from_rgb(255, 236, 214);
const LAMP: Color32 = Color32::from_rgb(255, 138, 48);
const LAMP_BRIGHT: Color32 = Color32::from_rgb(255, 166, 84);
const LAMP_DIM: Color32 = Color32::from_rgb(222, 104, 28);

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
            .with_inner_size(SIZE)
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
            context.set_visuals(visuals());
            context.set_fonts(fonts());
            // A viewport command would only apply after the window appears, and Windows may then
            // keep a light title bar.
            if let Some(window) = creation.winit_window() {
                window.set_theme(Some(winit::window::Theme::Dark));
            }
            let window = Window {
                settings,
                state: Arc::new(Mutex::new(State::Checking)),
                garden: garden()
                    .map(|picture| context.load_texture("garden", picture, TextureOptions::LINEAR)),
            };
            window.update(context);
            Ok(Box::new(window))
        }),
    )
}

struct Window {
    settings: Arc<Settings>,
    state: Arc<Mutex<State>>,
    garden: Option<TextureHandle>,
}

/// The window also works without its picture.
fn garden() -> Option<ColorImage> {
    let picture = image::load_from_memory(GARDEN).ok()?.into_rgb8();
    let size = [picture.width() as usize, picture.height() as usize];
    Some(ColorImage::from_rgb(size, &picture))
}

/// Adds a flared serif like those on 1970s posters. The default font stays for long or small text.
fn fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert(
        "dreamy".to_owned(),
        Arc::new(FontData::from_static(DREAMY_FONT)),
    );
    let mut family = vec!["dreamy".to_owned()];
    family.extend(fonts.families[&FontFamily::Proportional].iter().cloned());
    fonts.families.insert(dreamy(), family);
    fonts
}

fn dreamy() -> FontFamily {
    FontFamily::Name("dreamy".into())
}

fn status(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).size(21.0).family(dreamy()));
}

/// Night, with the orange of the garden's lamps.
fn visuals() -> Visuals {
    let mut visuals = Visuals::dark();
    visuals.override_text_color = Some(CREAM);
    visuals.weak_text_color = Some(CREAM.gamma_multiply(0.75));
    visuals.panel_fill = NIGHT;
    visuals.window_fill = NIGHT;
    visuals.extreme_bg_color = Color32::from_black_alpha(150);
    let widgets = &mut visuals.widgets;
    for (widget, fill) in [
        (&mut widgets.inactive, LAMP),
        (&mut widgets.hovered, LAMP_BRIGHT),
        (&mut widgets.active, LAMP_DIM),
    ] {
        widget.weak_bg_fill = fill;
        widget.bg_stroke = Stroke::NONE;
        widget.corner_radius = CornerRadius::same(21);
    }
    visuals
}

/// Fills the window with the garden, which fades into the night behind the text.
fn paint_background(ui: &egui::Ui, garden: Option<&TextureHandle>) {
    let window = ui.max_rect();
    let painter = ui.painter();
    if let Some(garden) = garden {
        let whole = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
        painter.image(garden.id(), window, whole, Color32::WHITE);
    }
    let mut shade = Mesh::default();
    for (index, (y, alpha)) in [(200.0, 0), (TEXT_TOP, 170), (window.height(), 235)]
        .into_iter()
        .enumerate()
    {
        let color = Color32::from_rgba_unmultiplied(NIGHT.r(), NIGHT.g(), NIGHT.b(), alpha);
        shade.colored_vertex(window.left_top() + Vec2::new(0.0, y), color);
        shade.colored_vertex(window.right_top() + Vec2::new(0.0, y), color);
        if index > 0 {
            let first = 2 * index as u32 - 2;
            shade.add_triangle(first, first + 1, first + 2);
            shade.add_triangle(first + 1, first + 3, first + 2);
        }
    }
    painter.add(shade);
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
    let text = RichText::new(text).size(24.0).family(dreamy()).color(NIGHT);
    ui.spacing_mut().button_padding.x = 24.0;
    let button = Button::new(text).min_size([170.0, 42.0].into());
    ui.add(button).clicked() || ui.input(|input| input.key_pressed(Key::Enter))
}

impl eframe::App for Window {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let state = lock(&self.state).clone();
        CentralPanel::default().frame(Frame::NONE).show(ui, |ui| {
            paint_background(ui, self.garden.as_ref());
            let version = match &state {
                State::Ready(game) => Some(&game.version),
                _ => self.settings.own_version.as_ref(),
            };
            if let Some(version) = version {
                ui.painter().text(
                    ui.max_rect().right_bottom() - Vec2::new(10.0, 8.0),
                    Align2::RIGHT_BOTTOM,
                    version,
                    FontId::proportional(11.0),
                    CREAM.gamma_multiply(0.6),
                );
            }
            ui.with_layout(Layout::top_down(Align::Center), |ui| {
                ui.add_space(TEXT_TOP);
                match state {
                    State::Checking => {
                        status(ui, "Looking for updates...");
                        ui.add_space(10.0);
                        ui.add(egui::Spinner::new().color(LAMP));
                    }
                    State::Downloading { what, done, total } => {
                        let text = match what {
                            Download::Launcher => "Updating the launcher",
                            Download::Game => "Downloading the game",
                        };
                        status(ui, text);
                        ui.add_space(10.0);
                        let progress = done as f32 / total.max(1) as f32;
                        let bar = ProgressBar::new(progress).desired_width(400.0).fill(LAMP);
                        ui.add(bar.desired_height(12.0));
                        ui.add_space(4.0);
                        ui.weak(format!(
                            "{:.0}% ({:.1} of {:.1} MB)",
                            progress * 100.0,
                            megabytes(done),
                            megabytes(total)
                        ));
                    }
                    State::Ready(game) => {
                        ui.add_space(20.0);
                        if big_button(ui, PLAY) {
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
                        if big_button(ui, "TRY AGAIN") {
                            self.update(ui.ctx());
                        }
                    }
                    State::Done => ui.ctx().send_viewport_cmd(ViewportCommand::Close),
                }
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picture_is_twice_the_size_of_the_window() {
        let size = garden().unwrap().resolution();
        assert_eq!(size.map(|side| side as f32), [SIZE.x * 2.0, SIZE.y * 2.0]);
    }
}
