use std::sync::Arc;

use ash::vk;

use crate::backend::objects::CommandPool;
use crate::backend::{Base, DrawCommand};
use crate::error::{RenderError, Result};
use crate::scene::store::ResourceStore;
use crate::scene::{
    Camera, MaterialId, MeshData, MeshId, ObjectDesc, ObjectId, SamplerDesc, Scene,
    ShaderInterface, ShaderProgramId, ShaderSet, TextureData, TextureId, Transform,
};

mod frame_data;
mod material;
mod mesh;
mod object;
mod program;
mod retirement;
mod shader;
mod sync;
mod texture;

use frame_data::CameraBuffers;
pub(crate) use frame_data::CameraUniform;
use material::GpuMaterial;
use mesh::GpuMesh;
use object::GpuObject;
use program::GpuProgram;
use retirement::Retirements;
use sync::{SceneOps, SceneSync, sync_scene as synchronize_scene};
use texture::GpuTexture;

struct GpuResources {
    // Fields drop in declaration order. Objects reference materials and meshes;
    // materials reference programs and textures. Dependents drop before dependencies.
    objects: ResourceStore<ObjectId, GpuObject>,
    materials: ResourceStore<MaterialId, GpuMaterial>,
    programs: ResourceStore<ShaderProgramId, GpuProgram>,
    textures: ResourceStore<TextureId, GpuTexture>,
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

// These resource operations deliberately leave SceneSync untouched. The direct API wrappers and
// the synchronization driver each update draw-order tracking after the operation succeeds.
fn create_object_untracked(
    resources: &mut GpuResources,
    camera_buffers: &CameraBuffers,
    in_flight_frames: u32,
    base: &Base,
    desc: ObjectDesc,
) -> Result<ObjectId> {
    resources
        .meshes
        .get(desc.mesh)
        .ok_or(RenderError::InvalidMeshId(desc.mesh))?;
    let material = resources
        .materials
        .get(desc.material)
        .ok_or(RenderError::InvalidMaterialId(desc.material))?;
    let program_id = material.program_id();
    let program = resources
        .programs
        .get(program_id)
        .ok_or(RenderError::InvalidShaderProgramId(program_id))?;
    let texture_id = material.texture_id();
    let texture = resources
        .textures
        .get(texture_id)
        .ok_or(RenderError::InvalidTextureId(texture_id))?;
    let object = GpuObject::new(
        base,
        program.descriptor_set_layout(),
        camera_buffers,
        desc,
        material,
        texture,
        in_flight_frames,
    )?;
    Ok(resources.objects.insert(object))
}

fn set_object_transform_untracked(
    resources: &mut GpuResources,
    id: ObjectId,
    transform: Transform,
) -> Result<()> {
    let object = resources
        .objects
        .get_mut(id)
        .ok_or(RenderError::InvalidObjectId(id))?;
    object.set_transform(transform);
    Ok(())
}

fn destroy_object_untracked(
    resources: &mut GpuResources,
    retirements: &mut Retirements,
    id: ObjectId,
) -> Result<()> {
    let object = resources
        .objects
        .remove(id)
        .ok_or(RenderError::InvalidObjectId(id))?;
    retirements.retire_object(object);
    Ok(())
}

pub(crate) struct GpuScene {
    in_flight_frames: u32,
    // Retired objects can reference active dependencies, so they drop first.
    retirements: Retirements,
    sync: SceneSync,
    resources: GpuResources,
    // Active and retired descriptor sets reference these buffers, so they drop last.
    camera_buffers: CameraBuffers,
}

struct GpuSceneOps<'a> {
    base: &'a Base,
    resources: &'a mut GpuResources,
    retirements: &'a mut Retirements,
    camera_buffers: &'a CameraBuffers,
    in_flight_frames: u32,
}

impl SceneOps for GpuSceneOps<'_> {
    type Error = RenderError;

    fn create_object(&mut self, desc: ObjectDesc) -> Result<ObjectId> {
        create_object_untracked(
            &mut *self.resources,
            self.camera_buffers,
            self.in_flight_frames,
            self.base,
            desc,
        )
    }

    fn destroy_object(&mut self, id: ObjectId) -> Result<()> {
        destroy_object_untracked(&mut *self.resources, &mut *self.retirements, id)
    }

    fn set_object_transform(&mut self, id: ObjectId, transform: Transform) -> Result<()> {
        set_object_transform_untracked(&mut *self.resources, id, transform)
    }
}

impl GpuScene {
    pub(crate) fn new(base: &Base, in_flight_frames: u32) -> Result<Self> {
        Ok(Self {
            in_flight_frames,
            retirements: Retirements::new(in_flight_frames),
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

        let properties = unsafe {
            base.instance
                .get_physical_device_properties(base.device_data.physical_device)
        };
        let max_dimension = properties.limits.max_image_dimension2_d;
        for texture in &data {
            texture.validate()?;
            texture.validate_device_limits(max_dimension)?;
        }

        let textures = GpuTexture::new_batch(base, command_pool, data)?;
        Ok(textures
            .into_iter()
            .map(|texture| self.resources.textures.insert(texture))
            .collect())
    }

    pub(crate) fn create_material(
        &mut self,
        base: &Base,
        program_id: ShaderProgramId,
        texture_id: TextureId,
        base_color_factor: [f32; 4],
        sampler: SamplerDesc,
    ) -> Result<MaterialId> {
        if self.resources.programs.get(program_id).is_none() {
            return Err(RenderError::InvalidShaderProgramId(program_id));
        }
        if self.resources.textures.get(texture_id).is_none() {
            return Err(RenderError::InvalidTextureId(texture_id));
        }
        let material = GpuMaterial::new(base, program_id, texture_id, base_color_factor, sampler)?;
        Ok(self.resources.materials.insert(material))
    }

    pub(crate) fn create_object(&mut self, base: &Base, desc: ObjectDesc) -> Result<ObjectId> {
        let id = create_object_untracked(
            &mut self.resources,
            &self.camera_buffers,
            self.in_flight_frames,
            base,
            desc,
        )?;
        self.sync.track_object(id);
        Ok(id)
    }

    pub(crate) fn set_object_transform(
        &mut self,
        id: ObjectId,
        transform: Transform,
    ) -> Result<()> {
        set_object_transform_untracked(&mut self.resources, id, transform)
    }

    pub(crate) fn destroy_object(&mut self, id: ObjectId) -> Result<()> {
        destroy_object_untracked(&mut self.resources, &mut self.retirements, id)?;
        self.sync.untrack_object(id);
        Ok(())
    }

    pub(crate) fn sync_scene(&mut self, base: &Base, scene: &Scene) -> Result<()> {
        let GpuScene {
            in_flight_frames,
            retirements,
            sync,
            resources,
            camera_buffers,
        } = self;
        let mut ops = GpuSceneOps {
            base,
            resources,
            retirements,
            camera_buffers,
            in_flight_frames: *in_flight_frames,
        };
        synchronize_scene(&mut ops, sync, scene)
    }

    pub(crate) fn destroy_material(&mut self, id: MaterialId) -> Result<()> {
        if self.resources.materials.get(id).is_none() {
            return Err(RenderError::InvalidMaterialId(id));
        }
        if self.material_is_referenced(id) {
            return Err(RenderError::MaterialStillReferenced(id));
        }
        let material = self
            .resources
            .materials
            .remove(id)
            .expect("material existence checked");
        self.retirements.retire_material(material);
        Ok(())
    }

    pub(crate) fn destroy_shader_program(&mut self, id: ShaderProgramId) -> Result<()> {
        if self.resources.programs.get(id).is_none() {
            return Err(RenderError::InvalidShaderProgramId(id));
        }
        if self.program_is_referenced(id) {
            return Err(RenderError::ShaderProgramStillReferenced(id));
        }
        let program = self
            .resources
            .programs
            .remove(id)
            .expect("program existence checked");
        self.retirements.retire_program(program);
        Ok(())
    }

    pub(crate) fn destroy_texture(&mut self, id: TextureId) -> Result<()> {
        if self.resources.textures.get(id).is_none() {
            return Err(RenderError::InvalidTextureId(id));
        }
        if self.texture_is_referenced(id) {
            return Err(RenderError::TextureStillReferenced(id));
        }
        let texture = self
            .resources
            .textures
            .remove(id)
            .expect("texture existence checked");
        self.retirements.retire_texture(texture);
        Ok(())
    }

    pub(crate) fn destroy_mesh(&mut self, id: MeshId) -> Result<()> {
        if self.resources.meshes.get(id).is_none() {
            return Err(RenderError::InvalidMeshId(id));
        }
        if self.mesh_is_referenced(id) {
            return Err(RenderError::MeshStillReferenced(id));
        }
        let mesh = self
            .resources
            .meshes
            .remove(id)
            .expect("mesh existence checked");
        self.retirements.retire_mesh(mesh);
        Ok(())
    }

    fn material_is_referenced(&self, id: MaterialId) -> bool {
        self.resources
            .objects
            .iter()
            .any(|(_, object)| object.material_id() == id)
    }

    fn program_is_referenced(&self, id: ShaderProgramId) -> bool {
        self.resources
            .materials
            .iter()
            .any(|(_, material)| material.program_id() == id)
    }

    fn texture_is_referenced(&self, id: TextureId) -> bool {
        self.resources
            .materials
            .iter()
            .any(|(_, material)| material.texture_id() == id)
    }

    fn mesh_is_referenced(&self, id: MeshId) -> bool {
        self.resources
            .objects
            .iter()
            .any(|(_, object)| object.mesh_id() == id)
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
                    .get(object.material_id())
                    .expect("object material must exist");
                let program = self
                    .resources
                    .programs
                    .get(material.program_id())
                    .expect("material program must exist");
                let mesh = self
                    .resources
                    .meshes
                    .get(object.mesh_id())
                    .expect("object mesh must exist");
                DrawCommand {
                    pipeline: program.pipeline(),
                    pipeline_layout: program.pipeline_layout(),
                    model: object.transform().to_matrix(),
                    base_color_factor: material.base_color_factor(),
                    vertex_buffer: mesh.vertex_buffer(),
                    index_buffer: mesh.index_buffer(),
                    index_count: mesh.index_count(),
                    descriptor_set: object.descriptor_set(frame_index),
                }
            })
            .collect()
    }

    /// Records the engine's single forward pass into an acquired swapchain image.
    pub(crate) fn record_forward_pass(
        &self,
        base: &Base,
        command_buffer: vk::CommandBuffer,
        image_index: usize,
        frame_index: usize,
    ) -> Result<()> {
        let draws = self.collect_forward_draws(frame_index);
        base.record_command_buffer(
            command_buffer,
            base.swapchain_data.images[image_index],
            base.swapchain_data.image_views[image_index].view,
            &draws,
        )
    }

    pub(crate) fn update_camera_uniform(
        &mut self,
        uniform: &CameraUniform,
        frame_index: usize,
    ) -> Result<()> {
        self.camera_buffers.update(uniform, frame_index)
    }
}
