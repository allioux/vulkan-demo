mod camera;
mod graph;
mod id;
mod material;
mod mesh;
mod object;
mod shader;
pub(crate) mod store;
mod texture;
mod ui;

pub use camera::{Camera, Transform};
pub use graph::Scene;
pub(crate) use id::ResourceId;
pub use id::{MaterialId, MeshId, NodeId, ObjectId, ShaderProgramId, TextureId, UiTextureId};
pub use material::{AddressMode, Filter, LightmapDesc, MaterialDesc, SamplerDesc};
pub use mesh::{MeshData, Vertex};
pub use object::ObjectDesc;
pub(crate) use shader::{
    BASE_COLOR_PUSH_CONSTANT_OFFSET, LIGHTMAP_DESCRIPTOR_BINDING, ShaderStage,
};
pub use shader::{ShaderInterface, ShaderSet, ShaderSource};
pub(crate) use store::ResourceStore;
pub use texture::{TextureData, TextureFormat};
pub use ui::{UiDraw, UiFrame, UiVertex};
