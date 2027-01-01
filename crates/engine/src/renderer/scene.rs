use std::sync::Arc;

use ash::vk;

use crate::backend::objects::CommandPool;
use crate::backend::{Base, DrawCommand, FrameTimestamps, Texture, UiPass, upload_textures};
use crate::error::{RenderError, Result};
use crate::renderer::retirement::RetirementQueue;
use crate::scene::store::ResourceStore;
use crate::scene::{
    Camera, MaterialDesc, MaterialId, MeshData, MeshId, ObjectDesc, ObjectId, Scene,
    ShaderInterface, ShaderProgramId, ShaderSet, TextureData, TextureId, Transform,
};

mod frame_data;
mod material;
mod mesh;
mod program;
mod shader;
mod sync;

use frame_data::CameraBuffers;
pub(crate) use frame_data::CameraUniform;
use material::GpuMaterial;
use mesh::GpuMesh;
use program::GpuProgram;
use sync::{SceneOps, SceneSync, sync_scene as synchronize_scene};

/// Scene work recorded for one frame, without the user interface.
#[derive(Clone, Copy, Default)]
pub(crate) struct DrawCounts {
    pub(crate) draw_calls: usize,
    pub(crate) triangles: usize,
}

struct GpuResources {
    // Objects own no Vulkan resources; they name a mesh and a material.
    objects: ResourceStore<ObjectId, ObjectDesc>,
    // Fields drop in declaration order. Materials reference programs and textures.
    materials: ResourceStore<MaterialId, GpuMaterial>,
    programs: ResourceStore<ShaderProgramId, GpuProgram>,
    textures: ResourceStore<TextureId, Texture>,
    meshes: ResourceStore<MeshId, GpuMesh>,
}

impl GpuResources {
    fn empty() -> Self {
        Self {
            objects: ResourceStore::new(),
            materials: ResourceStore::new(),
            programs: ResourceStore::new(),
            textures: ResourceStore::new(),
            meshes: ResourceStore::new(),
        }
    }
}

// These operations deliberately leave SceneSync untouched. The direct API wrappers and the
// synchronization driver each update draw-order tracking after the operation succeeds.
impl SceneOps for GpuResources {
    type Error = RenderError;

    fn create_object(&mut self, desc: ObjectDesc) -> Result<ObjectId> {
        let mesh = self
            .meshes
            .get(desc.mesh)
            .ok_or(RenderError::InvalidMeshId(desc.mesh))?;
        let material = self
            .materials
            .get(desc.material)
            .ok_or(RenderError::InvalidMaterialId(desc.material))?;
        if material.is_lightmapped() && !mesh.has_lightmap_tex_coords() {
            return Err(RenderError::MissingLightmapTexCoords {
                mesh: desc.mesh,
                material: desc.material,
            });
        }
        Ok(self.objects.insert(desc))
    }

    fn destroy_object(&mut self, id: ObjectId) -> Result<()> {
        self.objects
            .remove(id)
            .map(|_| ())
            .ok_or(RenderError::InvalidObjectId(id))
    }

    fn set_object_transform(&mut self, id: ObjectId, transform: Transform) -> Result<()> {
        let object = self
            .objects
            .get_mut(id)
            .ok_or(RenderError::InvalidObjectId(id))?;
        object.transform = transform;
        Ok(())
    }
}

pub(crate) struct GpuScene {
    // Retired materials can reference active dependencies, so they drop first.
    retirements: RetirementQueue,
    sync: SceneSync,
    resources: GpuResources,
    // Active and retired descriptor sets reference these buffers, so they drop last.
    camera_buffers: CameraBuffers,
}

impl GpuScene {
    pub(crate) fn new(base: &Base, in_flight_frames: u32) -> Result<Self> {
        Ok(Self {
            retirements: RetirementQueue::new(in_flight_frames),
            sync: SceneSync::new(),
            resources: GpuResources::empty(),
            camera_buffers: CameraBuffers::new(base, in_flight_frames)?,
        })
    }

    pub(crate) fn create_shader_program(
        &mut self,
        base: &Base,
        shaders: ShaderSet,
        interface: ShaderInterface,
    ) -> Result<ShaderProgramId> {
        let program = GpuProgram::new(base, shaders, interface)?;
        Ok(self.resources.programs.insert(program))
    }

    pub(crate) fn create_mesh(
        &mut self,
        base: &Base,
        command_pool: &Arc<CommandPool>,
        data: MeshData,
    ) -> Result<MeshId> {
        data.validate()?;
        let mesh = GpuMesh::new(base, command_pool, data)?;
        Ok(self.resources.meshes.insert(mesh))
    }

    pub(crate) fn create_textures(
        &mut self,
        base: &Base,
        command_pool: &Arc<CommandPool>,
        data: Vec<TextureData>,
    ) -> Result<Vec<TextureId>> {
        if data.is_empty() {
            return Ok(Vec::new());
        }

        let max_dimension = base.device_data.properties().limits.max_image_dimension2_d;
        for texture in &data {
            texture.validate()?;
            texture.validate_device_limits(max_dimension)?;
        }

        let textures = upload_textures(base, command_pool, data)?;
        Ok(textures
            .into_iter()
            .map(|texture| self.resources.textures.insert(texture))
            .collect())
    }

    pub(crate) fn create_material(
        &mut self,
        base: &Base,
        desc: MaterialDesc,
    ) -> Result<MaterialId> {
        let program = self
            .resources
            .programs
            .get(desc.program)
            .ok_or(RenderError::InvalidShaderProgramId(desc.program))?;
        let texture = self
            .resources
            .textures
            .get(desc.base_color)
            .ok_or(RenderError::InvalidTextureId(desc.base_color))?;
        let lightmap_texture = desc
            .lightmap
            .map(|lightmap| {
                self.resources
                    .textures
                    .get(lightmap.texture)
                    .ok_or(RenderError::InvalidTextureId(lightmap.texture))
            })
            .transpose()?;
        desc.validate_interface(program.interface())?;
        let base_color_factor = desc.validated_base_color_factor()?;
        let material = GpuMaterial::new(
            base,
            desc,
            base_color_factor,
            program.descriptor_set_layout(),
            texture,
            lightmap_texture,
            &self.camera_buffers,
        )?;
        Ok(self.resources.materials.insert(material))
    }

    pub(crate) fn create_object(&mut self, desc: ObjectDesc) -> Result<ObjectId> {
        let id = self.resources.create_object(desc)?;
        self.sync.track_object(id);
        Ok(id)
    }

    pub(crate) fn set_object_transform(
        &mut self,
        id: ObjectId,
        transform: Transform,
    ) -> Result<()> {
        self.resources.set_object_transform(id, transform)
    }

    /// Frames in flight keep using the object's mesh and material, whose own destruction
    /// is deferred, so the object itself can be dropped immediately.
    pub(crate) fn destroy_object(&mut self, id: ObjectId) -> Result<()> {
        self.resources.destroy_object(id)?;
        self.sync.untrack_object(id);
        Ok(())
    }

    pub(crate) fn sync_scene(&mut self, scene: &Scene) -> Result<()> {
        synchronize_scene(&mut self.resources, &mut self.sync, scene)
    }

    pub(crate) fn destroy_material(&mut self, id: MaterialId) -> Result<()> {
        if self.material_is_referenced(id) {
            return Err(RenderError::MaterialStillReferenced(id));
        }
        let material = self
            .resources
            .materials
            .remove(id)
            .ok_or(RenderError::InvalidMaterialId(id))?;
        self.retirements.retire(material);
        Ok(())
    }

    pub(crate) fn destroy_shader_program(&mut self, id: ShaderProgramId) -> Result<()> {
        if self.program_is_referenced(id) {
            return Err(RenderError::ShaderProgramStillReferenced(id));
        }
        let program = self
            .resources
            .programs
            .remove(id)
            .ok_or(RenderError::InvalidShaderProgramId(id))?;
        self.retirements.retire(program);
        Ok(())
    }

    pub(crate) fn destroy_texture(&mut self, id: TextureId) -> Result<()> {
        if self.texture_is_referenced(id) {
            return Err(RenderError::TextureStillReferenced(id));
        }
        let texture = self
            .resources
            .textures
            .remove(id)
            .ok_or(RenderError::InvalidTextureId(id))?;
        self.retirements.retire(texture);
        Ok(())
    }

    pub(crate) fn destroy_mesh(&mut self, id: MeshId) -> Result<()> {
        if self.mesh_is_referenced(id) {
            return Err(RenderError::MeshStillReferenced(id));
        }
        let mesh = self
            .resources
            .meshes
            .remove(id)
            .ok_or(RenderError::InvalidMeshId(id))?;
        self.retirements.retire(mesh);
        Ok(())
    }

    fn material_is_referenced(&self, id: MaterialId) -> bool {
        self.resources
            .objects
            .iter()
            .any(|(_, object)| object.material == id)
    }

    fn program_is_referenced(&self, id: ShaderProgramId) -> bool {
        self.resources
            .materials
            .iter()
            .any(|(_, material)| material.program_id() == id)
    }

    fn texture_is_referenced(&self, id: TextureId) -> bool {
        self.resources.materials.iter().any(|(_, material)| {
            material.texture_id() == id || material.lightmap_texture_id() == Some(id)
        })
    }

    fn mesh_is_referenced(&self, id: MeshId) -> bool {
        self.resources
            .objects
            .iter()
            .any(|(_, object)| object.mesh == id)
    }

    pub(crate) fn reclaim_slot(&mut self, frame_index: usize) {
        self.retirements.reclaim_slot(frame_index);
    }

    pub(crate) fn camera_uniform(
        &self,
        camera: &Camera,
        aspect_ratio: f32,
    ) -> Result<CameraUniform> {
        CameraUniform::new(camera, aspect_ratio)
    }

    fn collect_forward_draws(&self, frame_index: usize) -> Vec<DrawCommand> {
        self.sync
            .object_order()
            .iter()
            .map(|id| {
                let object = self
                    .resources
                    .objects
                    .get(*id)
                    .expect("ordered object must exist");
                let material = self
                    .resources
                    .materials
                    .get(object.material)
                    .expect("object material must exist");
                let program = self
                    .resources
                    .programs
                    .get(material.program_id())
                    .expect("material program must exist");
                let mesh = self
                    .resources
                    .meshes
                    .get(object.mesh)
                    .expect("object mesh must exist");
                let lightmap_vertex_buffer = if material.is_lightmapped() {
                    Some(
                        mesh.lightmap_vertex_buffer()
                            .expect("lightmapped objects require UV1 coordinates"),
                    )
                } else {
                    None
                };
                DrawCommand {
                    pipeline: program.pipeline(),
                    pipeline_layout: program.pipeline_layout(),
                    model: object.transform.to_matrix(),
                    base_color_factor: material.base_color_factor(),
                    vertex_buffer: mesh.vertex_buffer(),
                    lightmap_vertex_buffer,
                    index_buffer: mesh.index_buffer(),
                    index_count: mesh.index_count(),
                    descriptor_set: material.descriptor_set(frame_index),
                }
            })
            .collect()
    }

    /// Records the engine's single forward pass, resolving into the acquired
    /// swapchain image when multisampling is active.
    pub(crate) fn record_forward_pass(
        &self,
        base: &Base,
        command_buffer: vk::CommandBuffer,
        image_index: usize,
        frame_index: usize,
        ui: Option<&UiPass>,
        timestamps: Option<&FrameTimestamps>,
    ) -> Result<DrawCounts> {
        let draws = self.collect_forward_draws(frame_index);
        base.record_command_buffer(
            command_buffer,
            base.swapchain_data.images[image_index],
            base.swapchain_data.image_views[image_index].view,
            &draws,
            ui,
            timestamps,
        )?;
        Ok(DrawCounts {
            draw_calls: draws.len(),
            triangles: draws.iter().map(|draw| draw.index_count as usize / 3).sum(),
        })
    }

    pub(crate) fn update_camera_uniform(
        &mut self,
        uniform: &CameraUniform,
        frame_index: usize,
    ) -> Result<()> {
        self.camera_buffers.update(uniform, frame_index)
    }
}
