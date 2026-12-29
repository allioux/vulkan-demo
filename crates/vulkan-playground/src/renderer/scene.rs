use std::mem::offset_of;
use std::sync::Arc;

use ash::util::Align;
use ash::vk;
use nalgebra_glm::Mat4;

use crate::backend::vulkan::buffer::Buffer;
use crate::backend::vulkan::objects::{
    CommandPool, DescriptorPool, DescriptorSetLayout, DescriptorSetList, Pipeline, PipelineLayout,
    Sampler, ShaderModule,
};
use crate::backend::vulkan::{Base, PipelineDescriptor, Texture, TextureData, upload_texture};
use crate::error::{ReflectionError, RenderError, Result, VkResultExt};
use crate::renderer::resources::create_shader_module;
use crate::scene::{
    AddressMode, Camera, Filter, MaterialDesc, MeshData, SceneDesc, ShaderSet, ShaderSource,
    ShaderStage, TextureData as SceneTextureData, TextureFormat, Transform, Vertex,
};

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

fn texture_format(format: TextureFormat) -> vk::Format {
    match format {
        TextureFormat::Rgba8Unorm => vk::Format::R8G8B8A8_UNORM,
        TextureFormat::Rgba8Srgb => vk::Format::R8G8B8A8_SRGB,
        TextureFormat::Bgra8Unorm => vk::Format::B8G8R8A8_UNORM,
        TextureFormat::Bgra8Srgb => vk::Format::B8G8R8A8_SRGB,
    }
}

fn filter(value: Filter) -> vk::Filter {
    match value {
        Filter::Nearest => vk::Filter::NEAREST,
        Filter::Linear => vk::Filter::LINEAR,
    }
}

fn address_mode(value: AddressMode) -> vk::SamplerAddressMode {
    match value {
        AddressMode::Repeat => vk::SamplerAddressMode::REPEAT,
        AddressMode::ClampToEdge => vk::SamplerAddressMode::CLAMP_TO_EDGE,
    }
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

pub(crate) struct GpuScene {
    descriptor_sets: DescriptorSetList,
    pipeline: Pipeline,
    pipeline_layout: Arc<PipelineLayout>,
    _descriptor_set_layout: Arc<DescriptorSetLayout>,
    _vert_module: Arc<ShaderModule>,
    _frag_module: Arc<ShaderModule>,
    _sampler: Arc<Sampler>,
    _texture: Texture,
    vertex_buffer: Buffer,
    index_buffer: Buffer,
    index_count: u32,
    _uniform_buffers: Vec<Buffer>,
    uniform_buffers_mapped: Vec<Align<UniformBufferObject>>,
}

impl GpuScene {
    pub(crate) fn new(
        base: &Base,
        command_pool: &Arc<CommandPool>,
        shaders: ShaderSet,
        scene: SceneDesc,
        in_flight_frames: u32,
    ) -> Result<Self> {
        let ShaderSet { vertex, fragment } = shaders;
        let SceneDesc { mesh, material } = scene;
        let MeshData { vertices, indices } = mesh;
        let MaterialDesc {
            base_color,
            sampler: sampler_desc,
        } = material;
        let SceneTextureData {
            width,
            height,
            format,
            pixels,
        } = base_color;
        let allocator = Arc::clone(base.device_data.allocator()?);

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

            // UNIFORM BUFFERS

            let buffer_size = size_of::<UniformBufferObject>() as u64;
            let mut uniform_buffers = vec![];
            let mut uniform_buffers_mapped: Vec<Align<UniformBufferObject>> = vec![];
            for _ in 0..in_flight_frames {
                let mut buffer = Buffer::new(
                    Arc::clone(&allocator),
                    buffer_size,
                    vk::BufferUsageFlags::UNIFORM_BUFFER,
                    vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
                )?;
                uniform_buffers_mapped.push(Align::new(
                    buffer.map_memory()?,
                    align_of::<UniformBufferObject>() as u64,
                    allocator.get_allocation_info(&buffer.allocation).size,
                ));
                uniform_buffers.push(buffer);
            }

            let texture = upload_texture(
                base,
                command_pool,
                TextureData {
                    pixels,
                    extent: vk::Extent3D {
                        width,
                        height,
                        depth: 1,
                    },
                    format: texture_format(format),
                },
            )?;

            // SAMPLER

            let properties = base
                .instance
                .get_physical_device_properties(base.device_data.physical_device);

            let sampler_info = vk::SamplerCreateInfo::default()
                .mag_filter(filter(sampler_desc.mag_filter))
                .min_filter(filter(sampler_desc.min_filter))
                .address_mode_u(address_mode(sampler_desc.address_mode))
                .address_mode_v(address_mode(sampler_desc.address_mode))
                .address_mode_w(address_mode(sampler_desc.address_mode))
                .anisotropy_enable(sampler_desc.anisotropy)
                .max_anisotropy(properties.limits.max_sampler_anisotropy)
                .border_color(vk::BorderColor::INT_OPAQUE_BLACK)
                .unnormalized_coordinates(false)
                .compare_enable(false)
                .compare_op(vk::CompareOp::ALWAYS)
                .mipmap_mode(vk::SamplerMipmapMode::LINEAR)
                .mip_lod_bias(0.0)
                .min_lod(0.0)
                .max_lod(0.0);

            let sampler = Sampler::new(
                &base.device_data.device,
                base.device_data
                    .device
                    .create_sampler(&sampler_info, None)
                    .map_vk(RenderError::CreateSampler)?,
            );

            // DESCRIPTOR POOL

            let ubo_pool_size = vk::DescriptorPoolSize::default()
                .ty(vk::DescriptorType::UNIFORM_BUFFER)
                .descriptor_count(in_flight_frames);

            let sampler_pool_size = vk::DescriptorPoolSize::default()
                .ty(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
                .descriptor_count(in_flight_frames);

            let pool_sizes = [ubo_pool_size, sampler_pool_size];

            let pool_info = vk::DescriptorPoolCreateInfo::default()
                .flags(vk::DescriptorPoolCreateFlags::FREE_DESCRIPTOR_SET)
                .pool_sizes(&pool_sizes)
                .max_sets(in_flight_frames);

            let descriptor_pool = DescriptorPool::new(
                &base.device_data.device,
                base.device_data
                    .device
                    .create_descriptor_pool(&pool_info, None)
                    .map_vk(RenderError::CreateDescriptorPool)?,
            );

            // DESCRIPTOR SET LAYOUT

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

            // DESCRIPTOR SETS

            let layouts = vec![descriptor_set_layout.handle(); in_flight_frames as usize];
            let descriptor_set_allocate_info = vk::DescriptorSetAllocateInfo::default()
                .descriptor_pool(descriptor_pool.handle())
                .set_layouts(&layouts);

            let descriptor_sets = DescriptorSetList::new(
                &base.device_data.device,
                &descriptor_pool,
                &descriptor_set_layout,
                base.device_data
                    .device
                    .allocate_descriptor_sets(&descriptor_set_allocate_info)
                    .map_vk(RenderError::AllocateDescriptorSets)?,
            );

            for i in 0..in_flight_frames {
                let ubo_info = vk::DescriptorBufferInfo::default()
                    .buffer(uniform_buffers[i as usize].buffer)
                    .offset(0)
                    .range(size_of::<UniformBufferObject>() as u64);

                let ubo_descriptor_write = vk::WriteDescriptorSet::default()
                    .dst_set(descriptor_sets[i as usize])
                    .dst_binding(0)
                    .dst_array_element(0)
                    .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                    .descriptor_count(1)
                    .buffer_info(std::slice::from_ref(&ubo_info));

                let image_info = vk::DescriptorImageInfo::default()
                    .image_layout(texture.layout())
                    .image_view(texture.view())
                    .sampler(sampler.handle());

                let image_descriptor_write = vk::WriteDescriptorSet::default()
                    .dst_set(descriptor_sets[i as usize])
                    .dst_binding(1)
                    .dst_array_element(0)
                    .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
                    .descriptor_count(1)
                    .image_info(std::slice::from_ref(&image_info));

                let descriptor_writes = [ubo_descriptor_write, image_descriptor_write];

                base.device_data
                    .device
                    .update_descriptor_sets(&descriptor_writes, &[]);
            }

            // PIPELINE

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

            // VERTEX & INDEX BUFFERS

            let vertex_buffer = base.create_and_populate_buffer(
                command_pool,
                vk::BufferUsageFlags::VERTEX_BUFFER,
                vertices,
            )?;

            let index_count =
                u32::try_from(indices.len()).map_err(RenderError::MeshIndexCountConversion)?;

            let index_buffer = base.create_and_populate_buffer(
                command_pool,
                vk::BufferUsageFlags::INDEX_BUFFER,
                indices,
            )?;

            Ok(Self {
                descriptor_sets,
                pipeline,
                pipeline_layout,
                _descriptor_set_layout: descriptor_set_layout,
                _vert_module: vert_module,
                _frag_module: frag_module,
                _sampler: sampler,
                _texture: texture,
                vertex_buffer,
                index_buffer,
                index_count,
                _uniform_buffers: uniform_buffers,
                uniform_buffers_mapped,
            })
        }
    }

    pub(crate) fn record(
        &self,
        base: &Base,
        command_buffer: vk::CommandBuffer,
        image_index: usize,
        frame_index: usize,
    ) -> Result<()> {
        base.record_command_buffer(
            command_buffer,
            base.swapchain_data.images[image_index],
            base.swapchain_data.image_views[image_index].view,
            self.pipeline.handle(),
            self.pipeline_layout.handle(),
            &[self.vertex_buffer.buffer],
            self.index_buffer.buffer,
            vk::IndexType::UINT32,
            self.index_count,
            &self.descriptor_sets,
            frame_index as u32,
        )
    }

    pub(crate) fn uniform(
        transform: &Transform,
        camera: &Camera,
        aspect_ratio: f32,
    ) -> Result<UniformBufferObject> {
        let (view, proj) = camera.matrices(aspect_ratio)?;
        Ok(UniformBufferObject {
            model: transform.to_matrix(),
            view,
            proj,
        })
    }

    pub(crate) fn update_uniform(&mut self, uniform: &UniformBufferObject, frame_index: usize) {
        self.uniform_buffers_mapped[frame_index].copy_from_slice(std::slice::from_ref(uniform));
    }
}
