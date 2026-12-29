mod camera;
mod material;
mod mesh;
mod shader;
mod texture;

pub use camera::{Camera, Transform};
pub use material::{AddressMode, Filter, MaterialDesc, SamplerDesc};
pub use mesh::{MeshData, Vertex};
pub(crate) use shader::ShaderStage;
pub use shader::{ShaderSet, ShaderSource};
pub use texture::{TextureData, TextureFormat};

use crate::error::Result;

/// CPU-side description of the initial scene owned by a renderer.
#[derive(Debug)]
pub struct SceneDesc {
    pub mesh: MeshData,
    pub material: MaterialDesc,
}

impl SceneDesc {
    pub(crate) fn validate(&self) -> Result<()> {
        self.mesh.validate()?;
        self.material.base_color.validate()
    }
}
