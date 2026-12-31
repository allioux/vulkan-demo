use super::UiTextureId;

/// A user-interface vertex.
#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(C)]
pub struct UiVertex {
    /// Pixels from the top-left corner of the image.
    pub position: [f32; 2],
    pub uv: [f32; 2],
    /// sRGB color with premultiplied alpha.
    pub color: [u8; 4],
}

/// A range of [`UiFrame`] indices drawn with one texture.
#[derive(Clone, Debug, PartialEq)]
pub struct UiDraw {
    pub texture: UiTextureId,
    /// Left, top, right, and bottom edges in pixels. Anything outside is hidden.
    pub clip: [f32; 4],
    pub indices: std::ops::Range<u32>,
}

/// User-interface triangles drawn over the scene, in order and without depth testing.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UiFrame {
    pub vertices: Vec<UiVertex>,
    /// Indices into `vertices`, three per triangle.
    pub indices: Vec<u32>,
    pub draws: Vec<UiDraw>,
}
