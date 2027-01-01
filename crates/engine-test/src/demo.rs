use std::num::TryFromIntError;
use std::path::{Path, PathBuf};

use engine::{
    AddressMode, Camera, Filter, FrameStatus, LightmapDesc, MaterialDesc, MaterialId, MeshData,
    MeshId, ObjectDesc, RenderError, Renderer, RendererConfig, RendererRequirements, SamplerDesc,
    Scene, ShaderInterface, ShaderProgramId, ShaderSet, ShaderSource, TextureData, TextureFormat,
    TextureId, TextureRequirement, Transform, Vertex,
};
use eyre::{Result as EyreResult, eyre};
use image::ImageReader;
use nalgebra_glm::Mat4;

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
    pub shaders: ShaderSet,
    pub mesh: MeshData,
    pub room_texture: TextureData,
    pub checker_texture: TextureData,
}

pub(crate) struct DemoObjects {
    pub room: ObjectDesc,
    pub checker: ObjectDesc,
}

fn asset_path(relative_path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(relative_path)
}

fn demo_shaders() -> ShaderSet {
    ShaderSet {
        vertex: ShaderSource::new(
            include_bytes!(concat!(env!("OUT_DIR"), "/shader_vert.spv")).to_vec(),
            "main",
        ),
        fragment: ShaderSource::new(
            include_bytes!(concat!(env!("OUT_DIR"), "/shader_frag.spv")).to_vec(),
            "main",
        ),
    }
}

fn lightmapped_demo_shaders() -> ShaderSet {
    ShaderSet {
        vertex: ShaderSource::new(
            include_bytes!(concat!(env!("OUT_DIR"), "/lightmapped_vert.spv")).to_vec(),
            "main",
        ),
        fragment: ShaderSource::new(
            include_bytes!(concat!(env!("OUT_DIR"), "/lightmapped_frag.spv")).to_vec(),
            "main",
        ),
    }
}

impl DemoAssets {
    pub fn load() -> Result<Self, DemoError> {
        let mesh = load_mesh(&asset_path("models/viking_room.obj"))?;
        let config = RendererConfig::new(RendererRequirements {
            textures: vec![TextureRequirement::Mipmapped(TextureFormat::Rgba8Srgb)],
        });
        let shaders = demo_shaders();
        let room_texture = load_texture(&asset_path("textures/viking_room.png"))?;
        Ok(Self {
            config,
            shaders,
            mesh,
            room_texture,
            checker_texture: checker_texture(true),
        })
    }
}

pub(crate) fn create_object_descs(
    renderer: &mut Renderer,
    program: ShaderProgramId,
    mesh: MeshData,
    room_texture: TextureData,
    checker_texture: TextureData,
) -> Result<DemoObjects, engine::RenderError> {
    let mesh = renderer.create_mesh(mesh)?;
    let [room_texture, checker_texture]: [TextureId; 2] = renderer
        .create_textures(vec![room_texture, checker_texture])?
        .try_into()
        .expect("two textures were requested");
    let room_material = renderer.create_material(MaterialDesc {
        program,
        base_color: room_texture,
        base_color_factor: [1.0; 4],
        sampler: SamplerDesc {
            mipmap_filter: Some(Filter::Linear),
            ..SamplerDesc::default()
        },
        lightmap: None,
    })?;
    let checker_material = renderer.create_material(MaterialDesc {
        program,
        base_color: checker_texture,
        base_color_factor: [1.0; 4],
        sampler: SamplerDesc {
            mipmap_filter: Some(Filter::Linear),
            max_mip_level: Some(1),
            ..SamplerDesc::default()
        },
        lightmap: None,
    })?;

    let room = ObjectDesc {
        mesh,
        material: room_material,
        transform: transform_from_matrix(&Mat4::identity()),
    };
    let checker = ObjectDesc {
        mesh,
        material: checker_material,
        transform: make_checker_transform(),
    };
    Ok(DemoObjects { room, checker })
}

fn expect_mesh_still_referenced(result: Result<(), RenderError>, expected: MeshId) {
    match result {
        Err(RenderError::MeshStillReferenced(actual)) if actual == expected => {}
        Err(error) => panic!("unexpected mesh destruction error: {error}"),
        Ok(()) => panic!("mesh destruction unexpectedly succeeded"),
    }
}

fn expect_material_still_referenced(result: Result<(), RenderError>, expected: MaterialId) {
    match result {
        Err(RenderError::MaterialStillReferenced(actual)) if actual == expected => {}
        Err(error) => panic!("unexpected material destruction error: {error}"),
        Ok(()) => panic!("material destruction unexpectedly succeeded"),
    }
}

fn expect_shader_program_still_referenced(
    result: Result<(), RenderError>,
    expected: ShaderProgramId,
) {
    match result {
        Err(RenderError::ShaderProgramStillReferenced(actual)) if actual == expected => {}
        Err(error) => panic!("unexpected shader program destruction error: {error}"),
        Ok(()) => panic!("shader program destruction unexpectedly succeeded"),
    }
}

fn expect_texture_still_referenced(result: Result<(), RenderError>, expected: TextureId) {
    match result {
        Err(RenderError::TextureStillReferenced(actual)) if actual == expected => {}
        Err(error) => panic!("unexpected texture destruction error: {error}"),
        Ok(()) => panic!("texture destruction unexpectedly succeeded"),
    }
}

fn expect_stale_resource_ids(
    renderer: &mut Renderer,
    program: ShaderProgramId,
    mesh: MeshId,
    texture: TextureId,
    material: MaterialId,
) {
    assert!(matches!(
        renderer.destroy_material(material),
        Err(RenderError::InvalidMaterialId(actual)) if actual == material
    ));
    assert!(matches!(
        renderer.destroy_shader_program(program),
        Err(RenderError::InvalidShaderProgramId(actual)) if actual == program
    ));
    assert!(matches!(
        renderer.destroy_texture(texture),
        Err(RenderError::InvalidTextureId(actual)) if actual == texture
    ));
    assert!(matches!(
        renderer.destroy_mesh(mesh),
        Err(RenderError::InvalidMeshId(actual)) if actual == mesh
    ));
}

const MAX_PRESENT_ATTEMPTS: usize = 8;

fn render_presented(renderer: &mut Renderer, camera: &Camera) -> EyreResult<()> {
    for _ in 0..MAX_PRESENT_ATTEMPTS {
        match renderer.render(camera)? {
            FrameStatus::Presented => return Ok(()),
            FrameStatus::Recreated => {}
            FrameStatus::Suspended => {
                return Err(eyre!(
                    "Vulkan self-test cannot render while the window is suspended"
                ));
            }
        }
    }
    Err(eyre!(
        "Vulkan self-test did not present a frame after {MAX_PRESENT_ATTEMPTS} attempts"
    ))
}

pub(crate) fn run_destruction_cycle(
    renderer: &mut Renderer,
    demo: &mut Demo,
    frames_in_flight: u32,
) -> EyreResult<()> {
    let camera = demo.camera;
    assert!(renderer.create_textures(Vec::new())?.is_empty());

    let ShaderSet { fragment, .. } = demo_shaders();
    let invalid_program = renderer.create_shader_program(
        ShaderSet {
            vertex: ShaderSource::new(vec![0; 4], "main"),
            fragment,
        },
        ShaderInterface::TexturedMaterial,
    );
    assert!(matches!(
        invalid_program,
        Err(RenderError::InvalidVertexShaderLength { actual: 4 })
    ));

    let program =
        renderer.create_shader_program(demo_shaders(), ShaderInterface::TexturedMaterial)?;
    let mesh = renderer.create_mesh(temporary_mesh())?;
    let texture = renderer.create_texture(checker_texture(false))?;
    let material = renderer.create_material(MaterialDesc {
        program,
        base_color: texture,
        base_color_factor: [1.0; 4],
        sampler: SamplerDesc::default(),
        lightmap: None,
    })?;
    let desc = ObjectDesc {
        mesh,
        material,
        transform: transform_from_matrix(&Mat4::identity()),
    };

    // Exercise the direct API before adding a temporary scene node. The mesh and
    // material checks prove the direct object's references; the program and texture
    // checks prove the material's references.
    let direct_object = renderer.create_object(desc)?;
    render_presented(renderer, &camera)?;
    expect_mesh_still_referenced(renderer.destroy_mesh(mesh), mesh);
    expect_material_still_referenced(renderer.destroy_material(material), material);
    expect_shader_program_still_referenced(renderer.destroy_shader_program(program), program);
    expect_texture_still_referenced(renderer.destroy_texture(texture), texture);

    // Fail real scene creation with stale IDs before any temporary object is retired.
    // The valid node follows both invalid nodes, so it can only be created by the final retry.
    let stale_mesh = renderer.create_mesh(temporary_mesh())?;
    renderer.destroy_mesh(stale_mesh)?;
    let stale_material = renderer.create_material(MaterialDesc {
        program,
        base_color: texture,
        base_color_factor: [1.0; 4],
        sampler: SamplerDesc::default(),
        lightmap: None,
    })?;
    renderer.destroy_material(stale_material)?;
    let invalid_mesh_desc = ObjectDesc {
        mesh: stale_mesh,
        ..desc
    };
    let invalid_mesh_node = demo.scene.add_node(invalid_mesh_desc);
    let invalid_material_desc = ObjectDesc {
        material: stale_material,
        ..desc
    };
    let invalid_material_node = demo.scene.add_node(invalid_material_desc);
    let node = demo.scene.add_node(desc);

    assert!(matches!(
        renderer.sync_scene(&demo.scene),
        Err(RenderError::InvalidMeshId(actual)) if actual == stale_mesh
    ));
    assert_eq!(
        demo.scene.remove_node(invalid_mesh_node),
        Some(invalid_mesh_desc)
    );
    assert!(matches!(
        renderer.sync_scene(&demo.scene),
        Err(RenderError::InvalidMaterialId(actual)) if actual == stale_material
    ));
    assert_eq!(
        demo.scene.remove_node(invalid_material_node),
        Some(invalid_material_desc)
    );
    renderer.sync_scene(&demo.scene)?;

    renderer.destroy_object(direct_object)?;
    assert!(matches!(
        renderer.destroy_object(direct_object),
        Err(RenderError::InvalidObjectId(actual)) if actual == direct_object
    ));
    assert!(matches!(
        renderer.set_object_transform(direct_object, desc.transform),
        Err(RenderError::InvalidObjectId(actual)) if actual == direct_object
    ));

    // The direct object is gone, so these references can only come from the valid node
    // created by the retry above.
    expect_mesh_still_referenced(renderer.destroy_mesh(mesh), mesh);
    expect_material_still_referenced(renderer.destroy_material(material), material);

    let updated_desc = ObjectDesc {
        transform: make_checker_transform(),
        ..desc
    };
    *demo.scene.transform_mut(node).expect("node exists") = updated_desc.transform;
    renderer.sync_scene(&demo.scene)?;

    // Submit another frame with a live transform update. Mesh and material checks
    // prove the object's references; program and texture checks prove the material's.
    render_presented(renderer, &camera)?;
    expect_mesh_still_referenced(renderer.destroy_mesh(mesh), mesh);
    expect_material_still_referenced(renderer.destroy_material(material), material);
    expect_shader_program_still_referenced(renderer.destroy_shader_program(program), program);
    expect_texture_still_referenced(renderer.destroy_texture(texture), texture);

    // Removing the CPU node retires its GPU object through deferred destruction.
    assert_eq!(demo.scene.remove_node(node), Some(updated_desc));
    renderer.sync_scene(&demo.scene)?;

    // Retired objects do not block destruction of their dependencies. Retire the
    // whole hierarchy back to back while the submitted frame may still reference it.
    renderer.destroy_material(material)?;
    renderer.destroy_shader_program(program)?;
    renderer.destroy_texture(texture)?;
    renderer.destroy_mesh(mesh)?;

    assert!(demo.scene.remove_node(node).is_none());
    expect_stale_resource_ids(renderer, program, mesh, texture, material);

    // Create replacements immediately after the destroy calls. Older frames may still be
    // pending initially, but mesh upload waits for queue idle. Only ID distinctness is checked,
    // not physical slot reuse or reclamation timing.
    let recycled_program =
        renderer.create_shader_program(demo_shaders(), ShaderInterface::TexturedMaterial)?;
    let recycled_mesh = renderer.create_mesh(temporary_mesh())?;
    let recycled_texture = renderer.create_texture(checker_texture(false))?;
    let recycled_material = renderer.create_material(MaterialDesc {
        program: recycled_program,
        base_color: recycled_texture,
        base_color_factor: [1.0; 4],
        sampler: SamplerDesc::default(),
        lightmap: None,
    })?;
    assert!(recycled_program != program);
    assert!(recycled_mesh != mesh);
    assert!(recycled_texture != texture);
    assert!(recycled_material != material);

    // Old IDs must not resolve to the active replacements and destroy their resources.
    expect_stale_resource_ids(renderer, program, mesh, texture, material);

    let recycled_object = renderer.create_object(ObjectDesc {
        mesh: recycled_mesh,
        material: recycled_material,
        transform: transform_from_matrix(&Mat4::identity()),
    })?;
    render_presented(renderer, &camera)?;
    renderer.destroy_object(recycled_object)?;
    renderer.destroy_material(recycled_material)?;
    renderer.destroy_shader_program(recycled_program)?;
    renderer.destroy_texture(recycled_texture)?;
    renderer.destroy_mesh(recycled_mesh)?;

    for _ in 0..frames_in_flight {
        renderer.sync_scene(&demo.scene)?;
        render_presented(renderer, &camera)?;
    }
    Ok(())
}

pub(crate) fn run_lightmap_cycle(
    renderer: &mut Renderer,
    demo: &Demo,
    frames_in_flight: u32,
) -> EyreResult<()> {
    let camera = demo.camera;
    let textured_program =
        renderer.create_shader_program(demo_shaders(), ShaderInterface::TexturedMaterial)?;
    let lightmapped_program = renderer.create_shader_program(
        lightmapped_demo_shaders(),
        ShaderInterface::LightmappedMaterial,
    )?;
    let [base_texture, lightmap_texture]: [TextureId; 2] = renderer
        .create_textures(vec![checker_texture(true), checker_texture(true)])?
        .try_into()
        .expect("two textures were requested");
    let without_uv1 = renderer.create_mesh(temporary_mesh())?;
    let with_uv1 = renderer.create_mesh(temporary_lightmap_mesh())?;
    let transform = transform_from_matrix(&Mat4::identity());
    let mut lightmapped_model = Mat4::identity();
    lightmapped_model[(0, 3)] = 0.75;
    let lightmapped_transform = transform_from_matrix(&lightmapped_model);

    let mismatch = renderer.create_material(MaterialDesc {
        program: textured_program,
        base_color: base_texture,
        base_color_factor: [1.0; 4],
        sampler: SamplerDesc::default(),
        lightmap: Some(lightmap_desc(lightmap_texture, 1.0)),
    });
    assert!(matches!(
        mismatch,
        Err(RenderError::MaterialProgramInterfaceMismatch {
            expected: ShaderInterface::LightmappedMaterial,
            actual: ShaderInterface::TexturedMaterial,
            ..
        })
    ));

    let invalid_scale = renderer.create_material(MaterialDesc {
        program: lightmapped_program,
        base_color: base_texture,
        base_color_factor: [1.0; 4],
        sampler: SamplerDesc::default(),
        lightmap: Some(lightmap_desc(lightmap_texture, 0.0)),
    });
    assert!(matches!(
        invalid_scale,
        Err(RenderError::InvalidLightmapScale(value)) if value == 0.0
    ));

    let lightmapped_material = renderer.create_material(MaterialDesc {
        program: lightmapped_program,
        base_color: base_texture,
        base_color_factor: [0.5, 0.25, 0.125, 1.0],
        sampler: SamplerDesc {
            mipmap_filter: Some(Filter::Linear),
            ..SamplerDesc::default()
        },
        lightmap: Some(lightmap_desc(lightmap_texture, 2.0)),
    })?;
    let missing_uv1 = renderer.create_object(ObjectDesc {
        mesh: without_uv1,
        material: lightmapped_material,
        transform,
    });
    assert!(matches!(
        missing_uv1,
        Err(RenderError::MissingLightmapTexCoords { mesh, material })
            if mesh == without_uv1 && material == lightmapped_material
    ));
    renderer.destroy_mesh(without_uv1)?;

    let unlit_material = renderer.create_material(MaterialDesc {
        program: textured_program,
        base_color: base_texture,
        base_color_factor: [1.0; 4],
        sampler: SamplerDesc::default(),
        lightmap: None,
    })?;
    let unlit_object = renderer.create_object(ObjectDesc {
        mesh: with_uv1,
        material: unlit_material,
        transform,
    })?;
    // Keep the lightmapped triangle visible instead of depth-occluded by the unlit one.
    let lightmapped_object = renderer.create_object(ObjectDesc {
        mesh: with_uv1,
        material: lightmapped_material,
        transform: lightmapped_transform,
    })?;
    render_presented(renderer, &camera)?;

    expect_mesh_still_referenced(renderer.destroy_mesh(with_uv1), with_uv1);
    expect_material_still_referenced(renderer.destroy_material(unlit_material), unlit_material);
    expect_material_still_referenced(
        renderer.destroy_material(lightmapped_material),
        lightmapped_material,
    );
    expect_shader_program_still_referenced(
        renderer.destroy_shader_program(textured_program),
        textured_program,
    );
    expect_shader_program_still_referenced(
        renderer.destroy_shader_program(lightmapped_program),
        lightmapped_program,
    );
    expect_texture_still_referenced(renderer.destroy_texture(base_texture), base_texture);
    expect_texture_still_referenced(renderer.destroy_texture(lightmap_texture), lightmap_texture);

    renderer.destroy_object(unlit_object)?;
    renderer.destroy_object(lightmapped_object)?;
    renderer.destroy_material(unlit_material)?;
    renderer.destroy_material(lightmapped_material)?;
    renderer.destroy_shader_program(textured_program)?;
    renderer.destroy_shader_program(lightmapped_program)?;
    renderer.destroy_texture(base_texture)?;
    renderer.destroy_texture(lightmap_texture)?;
    renderer.destroy_mesh(with_uv1)?;

    for _ in 0..frames_in_flight {
        renderer.sync_scene(demo.scene())?;
        render_presented(renderer, &camera)?;
    }
    Ok(())
}

pub(crate) struct Demo {
    pub(crate) camera: Camera,
    scene: Scene,
}

impl Demo {
    pub fn new(renderer: &mut Renderer, objects: DemoObjects) -> Result<Self, RenderError> {
        let mut scene = Scene::new();
        scene.add_node(objects.room);
        scene.add_node(objects.checker);
        renderer.sync_scene(&scene)?;

        let camera = Camera {
            eye: [2.0, 2.0, 2.0],
            target: [0.0, 0.0, 0.0],
            up: [0.0, 0.0, 1.0],
            fov_y_radians: 45.0_f32.to_radians(),
            near_plane: 0.1,
            far_plane: 1000.0,
        };
        Ok(Self { camera, scene })
    }

    pub fn scene(&self) -> &Scene {
        &self.scene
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

    Ok(MeshData {
        vertices,
        lightmap_tex_coords: None,
        indices,
    })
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
        generate_mipmaps: true,
    })
}

fn lightmap_desc(texture: TextureId, scale: f32) -> LightmapDesc {
    LightmapDesc {
        texture,
        sampler: SamplerDesc {
            address_mode: AddressMode::ClampToEdge,
            anisotropy: false,
            mipmap_filter: Some(Filter::Linear),
            max_mip_level: Some(1),
            ..SamplerDesc::default()
        },
        scale,
    }
}

fn temporary_mesh() -> MeshData {
    MeshData {
        vertices: vec![
            Vertex {
                position: [0.0, 0.0, 0.0],
                color: [1.0; 3],
                tex_coord: [0.0, 0.0],
            },
            Vertex {
                position: [0.25, 0.0, 0.0],
                color: [1.0; 3],
                tex_coord: [1.0, 0.0],
            },
            Vertex {
                position: [0.0, 0.25, 0.0],
                color: [1.0; 3],
                tex_coord: [0.0, 1.0],
            },
        ],
        lightmap_tex_coords: None,
        indices: vec![0, 1, 2],
    }
}

fn temporary_lightmap_mesh() -> MeshData {
    let mut mesh = temporary_mesh();
    mesh.lightmap_tex_coords = Some(vec![[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]]);
    mesh
}

fn checker_texture(generate_mipmaps: bool) -> TextureData {
    const WIDTH: u32 = 13;
    const HEIGHT: u32 = 5;

    let mut pixels = Vec::new();
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let color: [u8; 4] = if (x / 2 + y / 2) % 2 == 0 {
                [240, 240, 240, 255]
            } else {
                [32, 64, 128, 255]
            };
            pixels.extend_from_slice(&color);
        }
    }
    TextureData {
        width: WIDTH,
        height: HEIGHT,
        format: TextureFormat::Rgba8Srgb,
        pixels,
        generate_mipmaps,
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
        let texture = checker_texture(false);
        assert_eq!(texture.width, 13);
        assert_eq!(texture.height, 5);
        assert_eq!(texture.pixels.len(), 13 * 5 * 4);
    }
}
