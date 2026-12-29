use std::num::TryFromIntError;
use std::path::{Path, PathBuf};
use std::time::Instant;

use image::ImageReader;
use nalgebra_glm::{Mat4, Vec3};
use vulkan_playground::{
    Camera, MaterialDesc, MeshData, ObjectDesc, ObjectId, Renderer, RendererConfig, SamplerDesc,
    ShaderSet, ShaderSource, TextureData, TextureFormat, Transform, Vertex,
};

#[derive(Debug, thiserror::Error)]
pub(crate) enum DemoError {
    #[error("Failed to load the example model: {0}")]
    LoadModel(#[source] tobj::LoadError),
    #[error("Model position data is not made of complete XYZ triples")]
    InvalidPositionData,
    #[error("Model is missing texture coordinates")]
    MissingTextureCoordinates,
    #[error("Model has too many vertices: {0}")]
    VertexCountConversion(#[source] TryFromIntError),
    #[error("Model index overflow")]
    ModelIndexOverflow,
    #[error("Failed to open the example texture: {0}")]
    OpenTexture(#[source] std::io::Error),
    #[error("Failed to decode the example texture: {0}")]
    DecodeTexture(#[source] image::ImageError),
}

pub(crate) struct DemoAssets {
    pub config: RendererConfig,
    pub mesh: MeshData,
    pub room_texture: TextureData,
    pub checker_texture: TextureData,
}

pub(crate) struct DemoObjects {
    pub room: ObjectId,
    pub checker: ObjectId,
}

fn asset_path(relative_path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(relative_path)
}

impl DemoAssets {
    pub fn load() -> Result<Self, DemoError> {
        let mesh = load_mesh(&asset_path("models/viking_room.obj"))?;
        let config = RendererConfig::new(ShaderSet {
            vertex: ShaderSource::new(
                include_bytes!(concat!(env!("OUT_DIR"), "/shader_vert.spv")).to_vec(),
                "main",
            ),
            fragment: ShaderSource::new(
                include_bytes!(concat!(env!("OUT_DIR"), "/shader_frag.spv")).to_vec(),
                "main",
            ),
        });
        let room_texture = load_texture(&asset_path("textures/viking_room.png"))?;
        Ok(Self {
            config,
            mesh,
            room_texture,
            checker_texture: checker_texture(),
        })
    }
}

pub(crate) fn create_objects(
    renderer: &mut Renderer,
    mesh: MeshData,
    room_texture: TextureData,
    checker_texture: TextureData,
) -> Result<DemoObjects, vulkan_playground::RenderError> {
    let mesh = renderer.create_mesh(mesh)?;
    let room_texture = renderer.create_texture(room_texture)?;
    let checker_texture = renderer.create_texture(checker_texture)?;
    let room_material = renderer.create_material(MaterialDesc {
        base_color: room_texture,
        sampler: SamplerDesc::default(),
    })?;
    let checker_material = renderer.create_material(MaterialDesc {
        base_color: checker_texture,
        sampler: SamplerDesc::default(),
    })?;

    let room = renderer.create_object(ObjectDesc {
        mesh,
        material: room_material,
        transform: transform_from_matrix(&Mat4::identity()),
    })?;
    let checker = renderer.create_object(ObjectDesc {
        mesh,
        material: checker_material,
        transform: make_checker_transform(),
    })?;
    Ok(DemoObjects { room, checker })
}

pub(crate) struct Demo {
    pub camera: Camera,
    pub room_object: ObjectId,
    pub checker_object: ObjectId,
    checker_transform: Transform,
    started: Instant,
}

impl Demo {
    pub fn new(objects: DemoObjects) -> Self {
        Self {
            camera: Camera {
                eye: [2.0, 2.0, 2.0],
                target: [0.0, 0.0, 0.0],
                up: [0.0, 0.0, 1.0],
                fov_y_radians: 45.0_f32.to_radians(),
                near_plane: 0.1,
                far_plane: 10.0,
            },
            room_object: objects.room,
            checker_object: objects.checker,
            checker_transform: make_checker_transform(),
            started: Instant::now(),
        }
    }

    pub fn transform(&self) -> Transform {
        let elapsed = self.started.elapsed();
        let model = nalgebra_glm::rotate(
            &Mat4::identity(),
            90.0_f32.to_radians() * elapsed.as_millis() as f32 / 1000.0,
            &Vec3::z(),
        );
        transform_from_matrix(&model)
    }

    pub fn checker_transform(&self) -> Transform {
        self.checker_transform
    }
}

fn load_mesh(path: &Path) -> Result<MeshData, DemoError> {
    let (models, _) =
        tobj::load_obj(path, &tobj::LoadOptions::default()).map_err(DemoError::LoadModel)?;

    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    for model in models {
        if model.mesh.positions.len() % 3 != 0 {
            return Err(DemoError::InvalidPositionData);
        }
        let model_vertex_count = model.mesh.positions.len() / 3;
        if model.mesh.texcoords.len() / 2 < model_vertex_count {
            return Err(DemoError::MissingTextureCoordinates);
        }

        let index_offset =
            u32::try_from(vertices.len()).map_err(DemoError::VertexCountConversion)?;
        for &index in &model.mesh.indices {
            indices.push(
                index
                    .checked_add(index_offset)
                    .ok_or(DemoError::ModelIndexOverflow)?,
            );
        }

        for index in 0..model_vertex_count {
            vertices.push(Vertex {
                position: [
                    model.mesh.positions[3 * index],
                    model.mesh.positions[3 * index + 1],
                    model.mesh.positions[3 * index + 2],
                ],
                color: [1.0, 1.0, 1.0],
                tex_coord: [
                    model.mesh.texcoords[2 * index],
                    1.0 - model.mesh.texcoords[2 * index + 1],
                ],
            });
        }
    }

    Ok(MeshData { vertices, indices })
}

fn load_texture(path: &Path) -> Result<TextureData, DemoError> {
    let image = ImageReader::open(path)
        .map_err(DemoError::OpenTexture)?
        .decode()
        .map_err(DemoError::DecodeTexture)?
        .to_rgba8();
    let (width, height) = image.dimensions();
    Ok(TextureData {
        width,
        height,
        format: TextureFormat::Rgba8Srgb,
        pixels: image.into_raw(),
    })
}

fn checker_texture() -> TextureData {
    let mut pixels = Vec::new();
    for y in 0..64u32 {
        for x in 0..64u32 {
            let color: [u8; 4] = if (x / 8 + y / 8) % 2 == 0 {
                [240, 240, 240, 255]
            } else {
                [32, 64, 128, 255]
            };
            pixels.extend_from_slice(&color);
        }
    }
    TextureData {
        width: 64,
        height: 64,
        format: TextureFormat::Rgba8Srgb,
        pixels,
    }
}

fn make_checker_transform() -> Transform {
    let mut model = Mat4::identity();
    model[(0, 0)] = 0.35;
    model[(1, 1)] = 0.35;
    model[(2, 2)] = 0.35;
    model[(0, 3)] = -1.5;
    transform_from_matrix(&model)
}

fn transform_from_matrix(matrix: &Mat4) -> Transform {
    Transform {
        model: std::array::from_fn(|column| std::array::from_fn(|row| matrix[(row, column)])),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn demo_transform_preserves_column_major_layout() {
        let matrix = Mat4::from_fn(|row, column| (row * 4 + column) as f32);
        let transform = transform_from_matrix(&matrix);
        for column in 0..4 {
            for row in 0..4 {
                assert_eq!(transform.model[column][row], matrix[(row, column)]);
            }
        }
    }

    #[test]
    fn checker_texture_has_packed_rgba_data() {
        let texture = checker_texture();
        assert_eq!(texture.width, 64);
        assert_eq!(texture.height, 64);
        assert_eq!(texture.pixels.len(), 64 * 64 * 4);
    }
}
