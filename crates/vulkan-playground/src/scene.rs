mod camera;
mod id;
mod material;
mod mesh;
mod object;
mod shader;
mod texture;

pub use camera::{Camera, Transform};
pub(crate) use id::ResourceId;
pub use id::{MaterialId, MeshId, ObjectId, TextureId};
pub use material::{AddressMode, Filter, MaterialDesc, SamplerDesc};
pub use mesh::{MeshData, Vertex};
pub use object::ObjectDesc;
pub(crate) use shader::ShaderStage;
pub use shader::{ShaderSet, ShaderSource};
pub use texture::{TextureData, TextureFormat};
