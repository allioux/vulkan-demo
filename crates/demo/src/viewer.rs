use std::path::Path;

use engine::{
    Camera, LightmapDesc, MaterialDesc, MeshId, ObjectDesc, RenderError, Renderer, RendererConfig,
    RendererRequirements, Scene, ShaderProgramId, ShaderSet, ShaderSource, TextureFormat,
    TextureId, TextureRequirement,
};

use crate::{
    camera_controller::CameraController,
    collision::CollisionWorld,
    gltf::{ImportError, MapData, load},
};

pub(crate) struct ViewerShaders {
    pub(crate) textured: ShaderSet,
    pub(crate) lightmapped: ShaderSet,
}

pub(crate) struct ViewerAssets {
    pub(crate) config: RendererConfig,
    pub(crate) shaders: ViewerShaders,
    pub(crate) map: MapData,
}

impl ViewerAssets {
    pub(crate) fn load(path: &Path) -> Result<Self, ImportError> {
        Ok(Self {
            config: RendererConfig::new(RendererRequirements {
                textures: vec![
                    TextureRequirement::Mipmapped(TextureFormat::Rgba8Srgb),
                    TextureRequirement::Sampled(TextureFormat::Rgba8Unorm),
                ],
            }),
            shaders: viewer_shaders(),
            map: load(path)?,
        })
    }
}

fn viewer_shaders() -> ViewerShaders {
    ViewerShaders {
        textured: ShaderSet {
            vertex: ShaderSource::new(
                include_bytes!(concat!(env!("OUT_DIR"), "/shader_vert.spv")).to_vec(),
                "main",
            ),
            fragment: ShaderSource::new(
                include_bytes!(concat!(env!("OUT_DIR"), "/shader_frag.spv")).to_vec(),
                "main",
            ),
        },
        lightmapped: ShaderSet {
            vertex: ShaderSource::new(
                include_bytes!(concat!(env!("OUT_DIR"), "/lightmapped_vert.spv")).to_vec(),
                "main",
            ),
            fragment: ShaderSource::new(
                include_bytes!(concat!(env!("OUT_DIR"), "/lightmapped_frag.spv")).to_vec(),
                "main",
            ),
        },
    }
}

pub(crate) struct Viewer {
    pub(crate) controller: CameraController,
    scene: Scene,
}

impl Viewer {
    pub(crate) fn new(
        renderer: &mut Renderer,
        textured_program: ShaderProgramId,
        lightmapped_program: ShaderProgramId,
        map: MapData,
    ) -> Result<Self, RenderError> {
        let MapData {
            meshes,
            textures,
            materials,
            instances,
            sounds: _,
            collision,
        } = map;
        let meshes: Vec<MeshId> = meshes
            .into_iter()
            .map(|mesh| renderer.create_mesh(mesh))
            .collect::<Result<_, _>>()?;
        let textures: Vec<TextureId> = renderer.create_textures(textures)?;
        let materials = materials
            .into_iter()
            .map(|material| {
                let program = if material.lightmap.is_some() {
                    lightmapped_program
                } else {
                    textured_program
                };
                let lightmap = material.lightmap.map(|lightmap| LightmapDesc {
                    texture: textures[lightmap.texture],
                    sampler: lightmap.sampler,
                    scale: lightmap.scale,
                });
                renderer.create_material(MaterialDesc {
                    program,
                    base_color: textures[material.base_color_texture],
                    base_color_factor: material.base_color_factor,
                    sampler: material.sampler,
                    lightmap,
                })
            })
            .collect::<Result<Vec<_>, _>>()?;

        let mut scene = Scene::new();
        for instance in instances {
            scene.add_node(ObjectDesc {
                mesh: meshes[instance.mesh],
                material: materials[instance.material],
                transform: instance.transform,
            });
        }
        renderer.sync_scene(&scene)?;

        let camera = Camera {
            eye: [0.0, -5.5, 2.4],
            target: [0.0, 1.5, 1.5],
            up: [0.0, 0.0, 1.0],
            fov_y_radians: 55.0_f32.to_radians(),
            near_plane: 0.1,
            far_plane: 1000.0,
        };
        Ok(Self {
            controller: CameraController::new(camera, CollisionWorld::new(collision)),
            scene,
        })
    }

    pub(crate) fn scene(&self) -> &Scene {
        &self.scene
    }
}
