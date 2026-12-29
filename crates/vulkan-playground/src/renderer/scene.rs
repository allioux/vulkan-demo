use std::mem::offset_of;
use std::sync::Arc;

use ash::vk;
use nalgebra_glm::Mat4;

use crate::backend::vulkan::objects::{
    CommandPool, DescriptorSetLayout, Pipeline, PipelineLayout, ShaderModule,
};
use crate::backend::vulkan::{Base, DrawCommand, PipelineDescriptor};
use crate::error::{ReflectionError, RenderError, Result, VkResultExt};
use crate::renderer::resources::create_shader_module;
use crate::renderer::store::ResourceStore;
use crate::scene::{
    Camera, MaterialId, MeshData, MeshId, ObjectDesc, ObjectId, SamplerDesc, ShaderSet,
    ShaderSource, ShaderStage, TextureData, TextureId, Transform, Vertex,
};

mod material;
mod mesh;
mod object;
mod retirement;
mod texture;

use material::GpuMaterial;
use mesh::GpuMesh;
use object::GpuObject;
use retirement::Retirements;
use texture::GpuTexture;

fn vertex_binding_description() -> vk::VertexInputBindingDescription {
    vk::VertexInputBindingDescription::default()
        .binding(0)
        .stride(size_of::<Vertex>() as u32)
        .input_rate(vk::VertexInputRate::VERTEX)
}

fn vertex_attribute_descriptions() -> Vec<vk::VertexInputAttributeDescription> {
    vec![
        vk::VertexInputAttributeDescription::default()
            .binding(0)
            .location(0)
            .format(vk::Format::R32G32B32_SFLOAT)
            .offset(offset_of!(Vertex, position) as u32),
        vk::VertexInputAttributeDescription::default()
            .binding(0)
            .location(1)
            .format(vk::Format::R32G32B32_SFLOAT)
            .offset(offset_of!(Vertex, color) as u32),
        vk::VertexInputAttributeDescription::default()
            .binding(0)
            .location(2)
            .format(vk::Format::R32G32_SFLOAT)
            .offset(offset_of!(Vertex, tex_coord) as u32),
    ]
}

fn reflection_error(stage: ShaderStage, error: &'static str) -> RenderError {
    let error = ReflectionError::new(error);
    match stage {
        ShaderStage::Vertex => RenderError::ReflectVertexShader(error),
        ShaderStage::Fragment => RenderError::ReflectFragmentShader(error),
    }
}

fn unsupported_interface(stage: ShaderStage) -> RenderError {
    match stage {
        ShaderStage::Vertex => RenderError::UnsupportedVertexShaderInterface,
        ShaderStage::Fragment => RenderError::UnsupportedFragmentShaderInterface,
    }
}

fn validate_shader(
    module: &spirv_reflect::ShaderModule,
    source: &ShaderSource,
    stage: ShaderStage,
) -> Result<()> {
    // The initial API intentionally supports single-entry-point modules. The
    // canonical vertex and descriptor layouts are documented on ShaderSet.
    if module.get_entry_point_name() != source.entry_point {
        return Err(match stage {
            ShaderStage::Vertex => RenderError::VertexShaderEntryPointNotFound {
                requested: source.entry_point.clone(),
            },
            ShaderStage::Fragment => RenderError::FragmentShaderEntryPointNotFound {
                requested: source.entry_point.clone(),
            },
        });
    }

    let expected_stage = match stage {
        ShaderStage::Vertex => spirv_reflect::types::ReflectShaderStageFlags::VERTEX,
        ShaderStage::Fragment => spirv_reflect::types::ReflectShaderStageFlags::FRAGMENT,
    };
    if module.get_shader_stage() != expected_stage {
        return Err(unsupported_interface(stage));
    }
    Ok(())
}

#[derive(Clone, Copy)]
#[repr(C)]
pub(crate) struct UniformBufferObject {
    model: Mat4,
    view: Mat4,
    proj: Mat4,
}

struct GpuResources {
    // Fields drop in declaration order. Objects reference materials and meshes;
    // materials reference textures. Dependents therefore drop before dependencies.
    objects: ResourceStore<ObjectId, GpuObject>,
    materials: ResourceStore<MaterialId, GpuMaterial>,
    textures: ResourceStore<TextureId, GpuTexture>,
    meshes: ResourceStore<MeshId, GpuMesh>,
}

impl GpuResources {
    fn empty() -> Self {
        Self {
            objects: ResourceStore::new(),
            materials: ResourceStore::new(),
            textures: ResourceStore::new(),
            meshes: ResourceStore::new(),
        }
    }
}

pub(crate) struct GpuScene {
    // Pipelines and layouts drop before the objects and resources they reference.
    pipeline: Pipeline,
    pipeline_layout: Arc<PipelineLayout>,
    descriptor_set_layout: Arc<DescriptorSetLayout>,
    _vert_module: Arc<ShaderModule>,
    _frag_module: Arc<ShaderModule>,
    in_flight_frames: u32,
    // Retired objects can reference active dependencies, so they drop first.
    retirements: Retirements,
    resources: GpuResources,
}

impl GpuScene {
    pub(crate) fn new(base: &Base, shaders: ShaderSet, in_flight_frames: u32) -> Result<Self> {
        let ShaderSet { vertex, fragment } = shaders;

        unsafe {
            let vert_code = vertex.words(ShaderStage::Vertex)?;
            let vert_reflect = spirv_reflect::ShaderModule::load_u32_data(&vert_code)
                .map_err(|error| reflection_error(ShaderStage::Vertex, error))?;
            validate_shader(&vert_reflect, &vertex, ShaderStage::Vertex)?;
            let vert_entry_name = std::ffi::CString::new(vertex.entry_point.as_str())
                .map_err(RenderError::VertexEntryPointName)?;
            let vert_module = create_shader_module(base, vert_code)?;

            let frag_code = fragment.words(ShaderStage::Fragment)?;
            let frag_reflect = spirv_reflect::ShaderModule::load_u32_data(&frag_code)
                .map_err(|error| reflection_error(ShaderStage::Fragment, error))?;
            validate_shader(&frag_reflect, &fragment, ShaderStage::Fragment)?;
            let frag_entry_name = std::ffi::CString::new(fragment.entry_point.as_str())
                .map_err(RenderError::FragmentEntryPointName)?;
            let frag_module = create_shader_module(base, frag_code)?;

            let vertex_binding_description = vertex_binding_description();
            let vertex_attribute_descriptions = vertex_attribute_descriptions();
            let vertex_input_info = vk::PipelineVertexInputStateCreateInfo::default()
                .vertex_binding_descriptions(std::slice::from_ref(&vertex_binding_description))
                .vertex_attribute_descriptions(&vertex_attribute_descriptions);
            let shader_stages_info = [
                vk::PipelineShaderStageCreateInfo::default()
                    .stage(vk::ShaderStageFlags::VERTEX)
                    .module(vert_module.handle())
                    .name(vert_entry_name.as_c_str()),
                vk::PipelineShaderStageCreateInfo::default()
                    .stage(vk::ShaderStageFlags::FRAGMENT)
                    .module(frag_module.handle())
                    .name(frag_entry_name.as_c_str()),
            ];

            let ubo_layout_binding = vk::DescriptorSetLayoutBinding::default()
                .binding(0)
                .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::VERTEX);
            let sampler_layout_binding = vk::DescriptorSetLayoutBinding::default()
                .binding(1)
                .descriptor_count(1)
                .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT);
            let bindings = [ubo_layout_binding, sampler_layout_binding];
            let layout_info = vk::DescriptorSetLayoutCreateInfo::default().bindings(&bindings);
            let descriptor_set_layout = DescriptorSetLayout::new(
                &base.device_data.device,
                base.device_data
                    .device
                    .create_descriptor_set_layout(&layout_info, None)
                    .map_vk(RenderError::CreateDescriptorSetLayout)?,
            );

            let descriptor_set_layout_handle = descriptor_set_layout.handle();
            let pipeline_layout_info = vk::PipelineLayoutCreateInfo::default()
                .set_layouts(std::slice::from_ref(&descriptor_set_layout_handle));
            let pipeline_layout = PipelineLayout::new(
                &base.device_data.device,
                base.device_data
                    .device
                    .create_pipeline_layout(&pipeline_layout_info, None)
                    .map_vk(RenderError::CreatePipelineLayout)?,
            );
            let pipeline = Pipeline::new(
                &base.device_data.device,
                base.create_pipeline(&PipelineDescriptor {
                    pipeline_layout: pipeline_layout.handle(),
                    vertex_input_info,
                    shader_stages_info: &shader_stages_info,
                })?,
                &pipeline_layout,
            );

            Ok(Self {
                pipeline,
                pipeline_layout,
                descriptor_set_layout,
                _vert_module: vert_module,
                _frag_module: frag_module,
                in_flight_frames,
                retirements: Retirements::new(in_flight_frames),
                resources: GpuResources::empty(),
            })
        }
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

    pub(crate) fn create_texture(
        &mut self,
        base: &Base,
        command_pool: &Arc<CommandPool>,
        data: TextureData,
    ) -> Result<TextureId> {
        data.validate()?;
        let properties = unsafe {
            base.instance
                .get_physical_device_properties(base.device_data.physical_device)
        };
        data.validate_device_limits(properties.limits.max_image_dimension2_d)?;
        let texture = GpuTexture::new(base, command_pool, data)?;
        Ok(self.resources.textures.insert(texture))
    }

    pub(crate) fn create_material(
        &mut self,
        base: &Base,
        texture_id: TextureId,
        sampler: SamplerDesc,
    ) -> Result<MaterialId> {
        if self.resources.textures.get(texture_id).is_none() {
            return Err(RenderError::InvalidTextureId(texture_id));
        }
        let material = GpuMaterial::new(base, texture_id, sampler)?;
        Ok(self.resources.materials.insert(material))
    }

    pub(crate) fn create_object(&mut self, base: &Base, desc: ObjectDesc) -> Result<ObjectId> {
        self.resources
            .meshes
            .get(desc.mesh)
            .ok_or(RenderError::InvalidMeshId(desc.mesh))?;
        let material = self
            .resources
            .materials
            .get(desc.material)
            .ok_or(RenderError::InvalidMaterialId(desc.material))?;
        let texture_id = material.texture_id();
        let texture = self
            .resources
            .textures
            .get(texture_id)
            .ok_or(RenderError::InvalidTextureId(texture_id))?;
        let object = GpuObject::new(
            base,
            &self.descriptor_set_layout,
            desc,
            material,
            texture,
            self.in_flight_frames,
        )?;
        Ok(self.resources.objects.insert(object))
    }

    pub(crate) fn set_object_transform(
        &mut self,
        id: ObjectId,
        transform: Transform,
    ) -> Result<()> {
        let object = self
            .resources
            .objects
            .get_mut(id)
            .ok_or(RenderError::InvalidObjectId(id))?;
        object.set_transform(transform);
        Ok(())
    }

    pub(crate) fn destroy_object(&mut self, id: ObjectId) -> Result<()> {
        let object = self
            .resources
            .objects
            .remove(id)
            .ok_or(RenderError::InvalidObjectId(id))?;
        self.retirements.retire_object(object);
        Ok(())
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

    pub(crate) fn uniforms(
        &self,
        camera: &Camera,
        aspect_ratio: f32,
    ) -> Result<Vec<UniformBufferObject>> {
        let (view, proj) = camera.matrices(aspect_ratio)?;
        Ok(self
            .resources
            .objects
            .iter()
            .map(|(_, object)| UniformBufferObject {
                model: object.transform().to_matrix(),
                view,
                proj,
            })
            .collect())
    }

    pub(crate) fn record(
        &self,
        base: &Base,
        command_buffer: vk::CommandBuffer,
        image_index: usize,
        frame_index: usize,
    ) -> Result<()> {
        let draws: Vec<_> = self
            .resources
            .objects
            .iter()
            .map(|(_, object)| {
                let mesh = self
                    .resources
                    .meshes
                    .get(object.mesh_id())
                    .expect("object mesh must exist");
                DrawCommand {
                    vertex_buffer: mesh.vertex_buffer(),
                    index_buffer: mesh.index_buffer(),
                    index_count: mesh.index_count(),
                    descriptor_set: object.descriptor_set(frame_index),
                }
            })
            .collect();
        base.record_command_buffer(
            command_buffer,
            base.swapchain_data.images[image_index],
            base.swapchain_data.image_views[image_index].view,
            self.pipeline.handle(),
            self.pipeline_layout.handle(),
            &draws,
        )
    }

    pub(crate) fn update_uniforms(
        &mut self,
        uniforms: Vec<UniformBufferObject>,
        frame_index: usize,
    ) -> Result<()> {
        debug_assert_eq!(self.resources.objects.len(), uniforms.len());
        for (object, uniform) in self.resources.objects.values_mut().zip(uniforms) {
            object.update_uniform(&uniform, frame_index)?;
        }
        Ok(())
    }
}
