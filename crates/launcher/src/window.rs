use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;

use eframe::egui::{
    self, Align, Align2, Button, CentralPanel, Color32, ColorImage, Context, CornerRadius,
    Direction, FontData, FontDefinitions, FontFamily, FontId, Frame, Key, Layout, Mesh, Pos2,
    ProgressBar, Rect, RichText, Stroke, TextWrapMode, TextureHandle, TextureOptions, UiBuilder,
    Vec2, ViewportBuilder, ViewportCommand, Visuals,
};

use crate::maps::{MAPS, Map};
use crate::start;
use crate::update::{Download, Game, Next, Settings};

pub(crate) const TITLE: &str = "Dream Garden";
const PLAY: &str = "START";
const SIZE: Vec2 = Vec2::new(600.0, 380.0);
/// Where the map titles start, below the face in the garden's picture.
const TITLES_TOP: f32 = 250.0;
const TITLE_SIZE: Vec2 = Vec2::new(165.0, 30.0);
const TITLE_GAP: f32 = 16.0;
/// Where the text starts.
const TEXT_TOP: f32 = 290.0;

const DREAMY_FONT: &[u8] = include_bytes!("../assets/rakkas.ttf");

const NIGHT: Color32 = Color32::from_rgb(8, 9, 22);
const CREAM: Color32 = Color32::from_rgb(255, 236, 214);
const PALE: Color32 = Color32::from_rgb(218, 219, 224);
const PALE_BRIGHT: Color32 = Color32::from_rgb(240, 241, 245);
const PALE_DIM: Color32 = Color32::from_rgb(178, 180, 188);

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
                pictures: MAPS.each_ref().map(|map| {
                    let picture = picture(map)?;
                    Some(context.load_texture(map.name, picture, TextureOptions::LINEAR))
                }),
                selected: 0,
            };
            window.update(context);
            Ok(Box::new(window))
        }),
    )
}

struct Window {
    settings: Arc<Settings>,
    state: Arc<Mutex<State>>,
    pictures: [Option<TextureHandle>; MAPS.len()],
    /// An index into the maps.
    selected: usize,
}

/// The window also works without its pictures.
fn picture(map: &Map) -> Option<ColorImage> {
    let picture = image::load_from_memory(map.picture).ok()?.into_rgb8();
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

/// Night, with pale controls that suit every map.
fn visuals() -> Visuals {
    let mut visuals = Visuals::dark();
    visuals.override_text_color = Some(CREAM);
    visuals.weak_text_color = Some(CREAM.gamma_multiply(0.75));
    visuals.panel_fill = NIGHT;
    visuals.window_fill = NIGHT;
    visuals.extreme_bg_color = Color32::from_black_alpha(150);
    let widgets = &mut visuals.widgets;
    for (widget, fill) in [
        (&mut widgets.inactive, PALE),
        (&mut widgets.hovered, PALE_BRIGHT),
        (&mut widgets.active, PALE_DIM),
    ] {
        widget.weak_bg_fill = fill;
        widget.bg_stroke = Stroke::NONE;
        widget.corner_radius = CornerRadius::same(21);
    }
    visuals
}

/// Fills the window with a picture, which fades into the night behind the text.
fn paint_background(ui: &egui::Ui, picture: Option<&TextureHandle>) {
    let window = ui.max_rect();
    let painter = ui.painter();
    if let Some(picture) = picture {
        let whole = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
        painter.image(picture.id(), window, whole, Color32::WHITE);
    }
    let mut shade = Mesh::default();
    for (index, (y, alpha)) in [(190.0, 0), (TITLES_TOP, 170), (window.height(), 235)]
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
        *lock(&self.state) = started(start::game(folder, MAPS[self.selected].name));
    }

    /// Lets the player choose a map with the mouse or the arrow keys.
    fn choose_map(&mut self, ui: &mut egui::Ui, maps: &[usize]) {
        let Some(last) = maps.len().checked_sub(1) else {
            return;
        };
        let mut place = maps.iter().position(|map| *map == self.selected);
        let (back, forward) = ui.input(|input| {
            (
                input.key_pressed(Key::ArrowLeft),
                input.key_pressed(Key::ArrowRight),
            )
        });
        if back {
            place = place.map(|place| place.saturating_sub(1));
        }
        if forward {
            place = place.map(|place| (place + 1).min(last));
        }
        self.selected = maps[place.unwrap_or(0)];

        let step = TITLE_SIZE.x + TITLE_GAP;
        let left = ui.max_rect().center_top() + Vec2::new(-step * last as f32 / 2.0, TITLES_TOP);
        for (place, map) in maps.iter().copied().enumerate() {
            let center = left + Vec2::new(step * place as f32, TITLE_SIZE.y / 2.0);
            let area = Rect::from_center_size(center, TITLE_SIZE);
            let text = RichText::new(MAPS[map].title).size(20.0).family(dreamy());
            let chosen = map == self.selected;
            let color = if chosen || ui.rect_contains_pointer(area) {
                CREAM
            } else {
                CREAM.gamma_multiply(0.55)
            };
            // A separate area keeps the titles from moving the text below.
            let mut slot = ui.new_child(
                UiBuilder::new()
                    .max_rect(area)
                    .layout(Layout::centered_and_justified(Direction::TopDown)),
            );
            let title = Button::new(text.color(color))
                .frame(false)
                .min_size(TITLE_SIZE)
                .wrap_mode(TextWrapMode::Extend);
            if slot.add(title).clicked() {
                self.selected = map;
                ui.ctx().request_repaint();
            }
            if chosen {
                let line = area.shrink2(Vec2::new(12.0, 0.0)).x_range();
                ui.painter()
                    .hline(line, area.bottom(), Stroke::new(2.0, PALE));
            }
        }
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
            paint_background(ui, self.pictures[self.selected].as_ref());
            match &state {
                State::Checking | State::Downloading { .. } => {
                    self.choose_map(ui, &std::array::from_fn::<_, { MAPS.len() }, _>(|map| map));
                }
                State::Ready(game) => {
                    let installed: Vec<_> = (0..MAPS.len())
                        .filter(|map| start::has_map(&game.folder, MAPS[*map].name))
                        .collect();
                    self.choose_map(ui, &installed);
                }
                State::Failed(_) | State::Done => {}
            }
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
                        ui.add(egui::Spinner::new().color(PALE));
                    }
                    State::Downloading { what, done, total } => {
                        let text = match what {
                            Download::Launcher => "Updating the launcher",
                            Download::Game => "Downloading the game",
                        };
                        status(ui, text);
                        ui.add_space(10.0);
                        let progress = done as f32 / total.max(1) as f32;
                        let bar = ProgressBar::new(progress).desired_width(400.0).fill(PALE);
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
                        ui.add_space(8.0);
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
    fn pictures_are_twice_the_size_of_the_window() {
        for map in &MAPS {
            let size = picture(map).unwrap().resolution();
            assert_eq!(size.map(|side| side as f32), [SIZE.x * 2.0, SIZE.y * 2.0]);
        }
    }

    #[test]
    fn maps_exist_in_the_game() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../demo/assets");
        for map in &MAPS {
            assert!(assets.join(map.name).with_extension("glb").is_file());
        }
    }
}
