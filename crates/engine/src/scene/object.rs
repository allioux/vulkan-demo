use super::{MaterialId, MeshId, Transform};

/// CPU-side description of one object drawn by the renderer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ObjectDesc {
    pub mesh: MeshId,
    pub material: MaterialId,
    pub transform: Transform,
}
