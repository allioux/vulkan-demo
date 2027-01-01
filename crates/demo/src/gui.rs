//! Connects egui to the window and the renderer.

use std::collections::HashMap;

use egui::epaint::{ImageData, ImageDelta, Primitive};
use egui::{Color32, ColorImage, TextureId};
use engine::{
    RenderError, Renderer, TextureData, TextureFormat, UiDraw, UiFrame, UiTextureId, UiVertex,
};
use winit::event::WindowEvent;
use winit::window::Window;

struct GuiTexture {
    // egui sends partial updates. The renderer's textures are immutable, so each update
    // edits this copy and uploads it again. Updates are rare: mostly new characters.
    image: ColorImage,
    id: UiTextureId,
}

pub(crate) struct Gui {
    context: egui::Context,
    input: egui_winit::State,
    textures: HashMap<TextureId, GuiTexture>,
    // Used by the current frame, but not by the next one.
    expired: Vec<UiTextureId>,
}

impl Gui {
    pub(crate) fn new(window: &Window) -> Self {
        let context = dark_context();
        let input = egui_winit::State::new(
            context.clone(),
            egui::ViewportId::ROOT,
            window,
            Some(window.scale_factor() as f32),
            window.theme(),
            None,
        );
        Self {
            context,
            input,
            textures: HashMap::new(),
            expired: Vec::new(),
        }
    }

    /// Forwards an event and returns whether the interface used it. A slider keeps the
    /// keyboard focus after a click, so only text fields block the viewer's keys.
    pub(crate) fn window_event(&mut self, window: &Window, event: &WindowEvent) -> bool {
        let consumed = self.input.on_window_event(window, event).consumed;
        match event {
            WindowEvent::KeyboardInput { .. } => self.context.text_edit_focused(),
            _ => consumed,
        }
    }

    /// Whether the pointer is over, or dragging, a part of the interface.
    pub(crate) fn wants_pointer(&self) -> bool {
        self.context.egui_wants_pointer_input()
    }

    /// Builds the interface and hands it to the renderer for the next frame.
    pub(crate) fn run(
        &mut self,
        window: &Window,
        renderer: &mut Renderer,
        cursor_grabbed: bool,
        build: impl FnMut(&mut egui::Ui),
    ) -> Result<(), RenderError> {
        let input = self.input.take_egui_input(window);
        let mut output = self.context.run_ui(input, build);
        // The viewer controls the cursor while it is captured.
        if !cursor_grabbed {
            self.input
                .handle_platform_output(window, std::mem::take(&mut output.platform_output));
        }
        let mut deltas = std::mem::take(&mut output.textures_delta);
        let set = std::mem::take(&mut deltas.set);
        let free = std::mem::take(&mut deltas.free);
        let scale = output.pixels_per_point;
        let primitives = self
            .context
            .tessellate(std::mem::take(&mut output.shapes), scale);

        for (id, deltas) in set {
            let replaced = self.update_texture(renderer, id, &deltas)?;
            self.expired.extend(replaced);
        }
        renderer.set_ui(ui_frame(&primitives, scale, |id| {
            self.textures.get(&id).map(|texture| texture.id)
        }))?;
        for id in self.expired.drain(..) {
            renderer.destroy_ui_texture(id)?;
        }
        // egui frees textures after the frame that last draws them.
        for id in free {
            let texture = self.textures.remove(&id);
            self.expired.extend(texture.map(|texture| texture.id));
        }
        Ok(())
    }

    /// Returns the renderer texture that the update replaced, if any.
    fn update_texture(
        &mut self,
        renderer: &mut Renderer,
        id: TextureId,
        deltas: &[ImageDelta],
    ) -> Result<Option<UiTextureId>, RenderError> {
        let previous = self.textures.remove(&id);
        let old_id = previous.as_ref().map(|texture| texture.id);
        let mut image = previous.map(|texture| texture.image).unwrap_or_default();
        for delta in deltas {
            apply_delta(&mut image, delta);
        }
        let [width, height] = image.resolution();
        let new_id = renderer.create_ui_texture(TextureData {
            width: width as u32,
            height: height as u32,
            format: TextureFormat::Rgba8Unorm,
            pixels: image.pixels().iter().flat_map(Color32::to_array).collect(),
            generate_mipmaps: false,
        })?;
        self.textures.insert(id, GuiTexture { image, id: new_id });
        Ok(old_id)
    }
}

/// The interface is designed for a dark theme, so it ignores the system's preference.
fn dark_context() -> egui::Context {
    let context = egui::Context::default();
    context.set_theme(egui::Theme::Dark);
    context
}

fn apply_delta(image: &mut ColorImage, delta: &ImageDelta) {
    let ImageData::Color(patch) = &delta.image;
    let Some([left, top]) = delta.pos else {
        *image = ColorImage::clone(patch);
        return;
    };
    let width = image.resolution()[0];
    let patch_width = patch.resolution()[0];
    if patch_width == 0 {
        return;
    }
    for (row, source) in patch.pixels().chunks_exact(patch_width).enumerate() {
        let start = (top + row) * width + left;
        image.pixels_mut()[start..start + patch_width].copy_from_slice(source);
    }
}

/// Merges egui's meshes and converts points to pixels.
fn ui_frame(
    primitives: &[egui::ClippedPrimitive],
    scale: f32,
    texture: impl Fn(TextureId) -> Option<UiTextureId>,
) -> UiFrame {
    let mut frame = UiFrame::default();
    for primitive in primitives {
        // Custom paint callbacks are not supported.
        let Primitive::Mesh(mesh) = &primitive.primitive else {
            continue;
        };
        let Some(texture) = texture(mesh.texture_id) else {
            continue;
        };
        let base = frame.vertices.len() as u32;
        let start = frame.indices.len() as u32;
        frame
            .vertices
            .extend(mesh.vertices.iter().map(|vertex| UiVertex {
                position: [vertex.pos.x * scale, vertex.pos.y * scale],
                uv: [vertex.uv.x, vertex.uv.y],
                color: vertex.color.to_array(),
            }));
        frame
            .indices
            .extend(mesh.indices.iter().map(|index| base + index));
        let clip = primitive.clip_rect;
        frame.draws.push(UiDraw {
            texture,
            clip: [clip.min.x, clip.min.y, clip.max.x, clip.max.y].map(|edge| edge * scale),
            indices: start..frame.indices.len() as u32,
        });
    }
    frame
}

#[cfg(test)]
mod tests {
    use egui::TextureOptions;

    use super::*;

    #[test]
    fn a_light_system_theme_keeps_the_interface_dark() {
        let dark_mode = |context: egui::Context| {
            let input = egui::RawInput {
                system_theme: Some(egui::Theme::Light),
                ..Default::default()
            };
            let mut dark = None;
            context
                .run_ui(input, |ui| dark = Some(ui.visuals().dark_mode))
                .drop_without_applying_deltas();
            dark
        };
        assert_eq!(dark_mode(egui::Context::default()), Some(false));
        assert_eq!(dark_mode(dark_context()), Some(true));
    }

    #[test]
    fn partial_updates_only_change_their_rectangle() {
        let mut image = ColorImage::filled([3, 3], Color32::BLACK);
        let patch = ColorImage::filled([2, 1], Color32::WHITE);
        apply_delta(
            &mut image,
            &ImageDelta::partial([1, 2], patch, TextureOptions::LINEAR),
        );
        let white: Vec<usize> = (0..9)
            .filter(|&index| image.pixels()[index] == Color32::WHITE)
            .collect();
        assert_eq!(white, [7, 8]);
    }

    #[test]
    fn full_updates_replace_the_image() {
        let mut image = ColorImage::filled([3, 3], Color32::BLACK);
        let replacement = ColorImage::filled([1, 2], Color32::WHITE);
        apply_delta(
            &mut image,
            &ImageDelta::full(replacement, TextureOptions::LINEAR),
        );
        assert_eq!(image.resolution(), [1, 2]);
    }
}
