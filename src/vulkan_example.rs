use std::error::Error;
use std::mem::offset_of;
use std::sync::Arc;
use std::time::Instant;

use ash::util::{read_spv, Align};
use ash::vk::{self};
use image::ImageReader;
use nalgebra_glm::{vec2, vec3, Mat4, Vec2, Vec3};
use winit::dpi::PhysicalSize;
use winit::window::Window;

use crate::base::buffer::Buffer;
use crate::base::owners::{
    CommandBufferList, CommandPool, DescriptorPool, DescriptorSetLayout, DescriptorSetList,
    FenceList, Pipeline, PipelineLayout, Sampler, SemaphoreList, ShaderModule,
};
use crate::base::{
    upload_texture, wait_allows_cleanup, Base, PipelineDescriptor, Texture, TextureData,
};

#[derive(Debug)]
pub struct RecreatePending {
    error: Box<dyn Error>,
}

impl RecreatePending {
    fn new(error: Box<dyn Error>) -> Self {
        Self { error }
    }
}

impl std::fmt::Display for RecreatePending {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "Swapchain recreation failed: {}; will retry on the next nonzero resize",
            self.error
        )
    }
}

impl Error for RecreatePending {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        Some(self.error.as_ref())
    }
}

#[derive(Debug)]
struct FatalRecreationError {
    primary: Box<dyn Error>,
    cleanup: vk::Result,
}

impl FatalRecreationError {
    fn new(primary: Box<dyn Error>, cleanup: vk::Result) -> Self {
        Self { primary, cleanup }
    }
}

impl std::fmt::Display for FatalRecreationError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "Fatal swapchain cleanup error: {}; primary recreation error: {}",
            self.cleanup, self.primary
        )
    }
}

impl Error for FatalRecreationError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        Some(self.primary.as_ref())
    }
}

fn is_fatal_recreation_error(error: &(dyn Error + 'static)) -> bool {
    let mut current = Some(error);
    while let Some(error) = current {
        if error.downcast_ref::<FatalRecreationError>().is_some() {
            return true;
        }
        if error.downcast_ref::<vk::Result>().is_some_and(|result| {
            matches!(
                *result,
                vk::Result::ERROR_DEVICE_LOST | vk::Result::ERROR_SURFACE_LOST_KHR
            )
        }) {
            return true;
        }
        current = error.source();
    }
    false
}

fn complete_recreation(
    result: Result<bool, Box<dyn Error>>,
    invalidate: impl FnOnce() -> Result<(), vk::Result>,
) -> Result<bool, Box<dyn Error>> {
    match result {
        Ok(value) => Ok(value),
        Err(primary_error) => {
            // Do not leave a new swapchain generation paired with old semaphores.
            // The next nonzero resize performs a complete recreation.
            match invalidate() {
                Ok(()) => Err(primary_error),
                Err(cleanup_error) => Err(Box::new(FatalRecreationError::new(
                    primary_error,
                    cleanup_error,
                ))),
            }
        }
    }
}

fn create_handles<T, L: Extend<T>>(
    mut handles: L,
    count: usize,
    mut create: impl FnMut() -> Result<T, vk::Result>,
) -> Result<L, vk::Result> {
    for _ in 0..count {
        handles.extend([create()?]);
    }
    Ok(handles)
}

fn recreation_outcome(result: Result<bool, Box<dyn Error>>) -> (bool, Result<(), Box<dyn Error>>) {
    match result {
        Ok(true) => (false, Ok(())),
        Ok(false) => (true, Ok(())),
        Err(error) if is_fatal_recreation_error(error.as_ref()) => (true, Err(error)),
        Err(error) => (true, Err(Box::new(RecreatePending::new(error)))),
    }
}

#[repr(C)]
struct Vertex {
    pos: Vec3,
    color: Vec3,
    tex_coord: Vec2,
}

impl Vertex {
    fn get_binding_description() -> vk::VertexInputBindingDescription {
        vk::VertexInputBindingDescription::default()
            .binding(0)
            .stride(size_of::<Vertex>() as u32)
            .input_rate(vk::VertexInputRate::VERTEX)
    }

    fn get_attribute_descriptions() -> Vec<vk::VertexInputAttributeDescription> {
        vec![
            vk::VertexInputAttributeDescription::default()
                .binding(0)
                .location(0)
                .format(vk::Format::R32G32B32_SFLOAT)
                .offset(offset_of!(Vertex, pos) as u32),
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
}

#[derive(Clone, Copy)]
#[repr(C)]
struct UniformBufferObject {
    model: Mat4,
    view: Mat4,
    proj: Mat4,
}

pub struct VulkanExample {
    // Fields drop in declaration order after the idle wait in Drop.
    command_buffers: CommandBufferList,
    descriptor_sets: DescriptorSetList,
    pipeline: Pipeline,
    pipeline_layout: Arc<PipelineLayout>,
    _descriptor_set_layout: Arc<DescriptorSetLayout>,
    _vert_module: Arc<ShaderModule>,
    _frag_module: Arc<ShaderModule>,
    command_pool: Arc<CommandPool>,
    image_available_semaphores: SemaphoreList,
    render_finished_semaphores: SemaphoreList,
    in_flight_fences: FenceList,
    in_flight_frames: u32,
    current_frame: u32,
    is_suspended: bool,
    window_size: PhysicalSize<u32>,
    _sampler: Arc<Sampler>,
    _texture: Texture,
    vertex_buffer: Buffer,
    index_buffer: Buffer,
    index_count: u32,
    _uniform_buffers: Vec<Buffer>,
    uniform_buffers_mapped: Vec<Align<UniformBufferObject>>,
    instant: Instant,
    // Shared owners keep the device and instance alive for every child resource.
    base: Base,
}

impl VulkanExample {
    fn create_shader_module(
        base: &Base,
        code: Vec<u32>,
    ) -> Result<Arc<ShaderModule>, Box<dyn Error>> {
        let shader_info = vk::ShaderModuleCreateInfo::default().code(&code);
        let module = unsafe {
            base.device_data
                .device
                .create_shader_module(&shader_info, None)?
        };
        Ok(ShaderModule::new(&base.device_data.device, module))
    }

    fn create_render_finished_semaphores(base: &Base) -> Result<SemaphoreList, Box<dyn Error>> {
        let device = &base.device_data.device;
        let semaphore_info = vk::SemaphoreCreateInfo::default();
        let image_count = base.swapchain_data.images.len();
        let semaphores = SemaphoreList::new(device);

        Ok(create_handles(semaphores, image_count, || unsafe {
            device.create_semaphore(&semaphore_info, None)
        })?)
    }

    pub fn new(window: Arc<Window>) -> Result<VulkanExample, Box<dyn Error>> {
        let window_size = window.inner_size();
        let texture_path = "textures/viking_room.png";
        let model_path = "models/viking_room.obj";

        let in_flight_frames = 2;

        let (vertices, indices) = Self::load_model(model_path)?;

        let mut base = Base::new(window)?;
        let allocator = Arc::clone(base.device_data.allocator()?);

        let (
            vert_module,
            frag_module,
            pipeline_layout,
            pipeline,
            command_pool,
            command_buffers,
            image_available_semaphores,
            render_finished_semaphores,
            in_flight_fences,
            uniform_buffers,
            uniform_buffers_mapped,
            descriptor_set_layout,
            descriptor_sets,
            texture,
            sampler,
            vertex_buffer,
            index_buffer,
            index_count,
        ) = unsafe {
            let mut vert_shader = std::fs::File::open("shaders/shader_vert.spv")?;
            let mut frag_shader = std::fs::File::open("shaders/shader_frag.spv")?;

            let vert_code = read_spv(&mut vert_shader)?;
            let vert_reflect = spirv_reflect::ShaderModule::load_u32_data(&vert_code)?;

            let frag_code = read_spv(&mut frag_shader)?;
            let frag_reflect = spirv_reflect::ShaderModule::load_u32_data(&frag_code)?;

            let vert_module = Self::create_shader_module(&base, vert_code)?;
            let frag_module = Self::create_shader_module(&base, frag_code)?;

            let vert_entry_name = std::ffi::CString::new(vert_reflect.get_entry_point_name())?;
            let frag_entry_name = std::ffi::CString::new(frag_reflect.get_entry_point_name())?;

            let vertex_binding_description = Vertex::get_binding_description();
            let vertex_attribute_descriptions = Vertex::get_attribute_descriptions();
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

            // COMMAND POOL

            let command_pool_info = vk::CommandPoolCreateInfo::default()
                .flags(vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER)
                .queue_family_index(base.device_data.queue_family_index);

            let command_pool = CommandPool::new(
                &base.device_data.device,
                base.device_data
                    .device
                    .create_command_pool(&command_pool_info, None)?,
            );

            let allocate_info = vk::CommandBufferAllocateInfo::default()
                .command_pool(command_pool.handle())
                .level(vk::CommandBufferLevel::PRIMARY)
                .command_buffer_count(in_flight_frames);

            let command_buffers = CommandBufferList::new(
                &base.device_data.device,
                &command_pool,
                base.device_data
                    .device
                    .allocate_command_buffers(&allocate_info)?,
            );

            base.enable_depth_buffering(&command_pool)?;

            // TEXTURE IMAGE

            let image_data = ImageReader::open(texture_path)?.decode()?.to_rgba8();
            let (width, height) = image_data.dimensions();
            let texture = upload_texture(
                &base,
                &command_pool,
                TextureData {
                    pixels: image_data.into_raw(),
                    extent: vk::Extent3D {
                        height,
                        width,
                        depth: 1,
                    },
                    format: vk::Format::R8G8B8A8_SRGB,
                },
            )?;

            // SAMPLER

            let properties = base
                .instance
                .get_physical_device_properties(base.device_data.physical_device);

            let sampler_info = vk::SamplerCreateInfo::default()
                .mag_filter(vk::Filter::LINEAR)
                .min_filter(vk::Filter::LINEAR)
                .address_mode_u(vk::SamplerAddressMode::REPEAT)
                .address_mode_v(vk::SamplerAddressMode::REPEAT)
                .address_mode_w(vk::SamplerAddressMode::REPEAT)
                .anisotropy_enable(true)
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
                    .create_sampler(&sampler_info, None)?,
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
                    .create_descriptor_pool(&pool_info, None)?,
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
                    .create_descriptor_set_layout(&layout_info, None)?,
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
                    .allocate_descriptor_sets(&descriptor_set_allocate_info)?,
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
                    .create_pipeline_layout(&pipeline_layout_info, None)?,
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
                &command_pool,
                vk::BufferUsageFlags::VERTEX_BUFFER,
                vertices,
            )?;

            let index_count = indices.len() as u32;

            let index_buffer = base.create_and_populate_buffer(
                &command_pool,
                vk::BufferUsageFlags::INDEX_BUFFER,
                indices,
            )?;

            // SYNC OBJECTS

            let semaphore_info = vk::SemaphoreCreateInfo::default();
            let fence_info = vk::FenceCreateInfo::default().flags(vk::FenceCreateFlags::SIGNALED);

            let mut image_available_semaphores = SemaphoreList::new(&base.device_data.device);
            let mut in_flight_fences = FenceList::new(&base.device_data.device);

            for _ in 0..in_flight_frames {
                let semaphore = base
                    .device_data
                    .device
                    .create_semaphore(&semaphore_info, None)?;
                image_available_semaphores.push(semaphore);

                let fence = base.device_data.device.create_fence(&fence_info, None)?;
                in_flight_fences.push(fence);
            }

            let render_finished_semaphores = Self::create_render_finished_semaphores(&base)?;

            (
                vert_module,
                frag_module,
                pipeline_layout,
                pipeline,
                command_pool,
                command_buffers,
                image_available_semaphores,
                render_finished_semaphores,
                in_flight_fences,
                uniform_buffers,
                uniform_buffers_mapped,
                descriptor_set_layout,
                descriptor_sets,
                texture,
                sampler,
                vertex_buffer,
                index_buffer,
                index_count,
            )
        };

        Ok(VulkanExample {
            command_buffers,
            descriptor_sets,
            pipeline,
            pipeline_layout,
            _descriptor_set_layout: descriptor_set_layout,
            _vert_module: vert_module,
            _frag_module: frag_module,
            command_pool,
            image_available_semaphores,
            render_finished_semaphores,
            in_flight_fences,
            in_flight_frames,
            current_frame: 0,
            is_suspended: false,
            window_size,
            _sampler: sampler,
            _texture: texture,
            vertex_buffer,
            index_buffer,
            index_count,
            _uniform_buffers: uniform_buffers,
            uniform_buffers_mapped,
            instant: Instant::now(),
            base,
        })
    }

    fn load_model(file: &str) -> Result<(Vec<Vertex>, Vec<u32>), Box<dyn Error>> {
        let (models, _) = tobj::load_obj(file, &tobj::LoadOptions::default())?;

        let mut vertices = vec![];
        let mut indices = vec![];

        for model in models {
            let index_offset = vertices.len() as u32;

            for &index in &model.mesh.indices {
                indices.push(index + index_offset);
            }

            for i in 0..model.mesh.positions.len() / 3 {
                vertices.push(Vertex {
                    pos: vec3(
                        model.mesh.positions[3 * i],
                        model.mesh.positions[3 * i + 1],
                        model.mesh.positions[3 * i + 2],
                    ),
                    tex_coord: vec2(
                        model.mesh.texcoords[2 * i],
                        1.0 - model.mesh.texcoords[2 * i + 1],
                    ),
                    color: vec3(1.0, 1.0, 1.0),
                })
            }
        }

        Ok((vertices, indices))
    }

    pub fn draw_frame(&mut self) -> Result<(), Box<dyn Error>> {
        if self.is_suspended {
            return Ok(());
        }

        let frame_index = self.current_frame as usize;
        let device = &self.base.device_data.device;
        unsafe {
            device.wait_for_fences(
                std::slice::from_ref(&self.in_flight_fences[frame_index]),
                true,
                u64::MAX,
            )?;

            device.reset_command_buffer(
                self.command_buffers[frame_index],
                vk::CommandBufferResetFlags::empty(),
            )?;

            let acquire_image_result = self
                .base
                .swapchain_data
                .swapchain_extension
                .acquire_next_image(
                    self.base.swapchain_data.swapchain,
                    u64::MAX,
                    self.image_available_semaphores[frame_index],
                    vk::Fence::null(),
                );

            match acquire_image_result {
                Ok((image_index, acquire_suboptimal)) => {
                    device
                        .reset_fences(std::slice::from_ref(&self.in_flight_fences[frame_index]))?;

                    self.base.record_command_buffer(
                        self.command_buffers[frame_index],
                        self.base.swapchain_data.images[image_index as usize],
                        self.base.swapchain_data.image_views[image_index as usize].view,
                        self.pipeline.handle(),
                        self.pipeline_layout.handle(),
                        &[self.vertex_buffer.buffer],
                        self.index_buffer.buffer,
                        vk::IndexType::UINT32,
                        self.index_count,
                        &self.descriptor_sets,
                        frame_index as u32,
                    )?;

                    // UPDATING UNIFORM DATA
                    let elapsed = self.instant.elapsed();

                    let model_matrix = nalgebra_glm::rotate(
                        &Mat4::identity(),
                        90.0_f32.to_radians() * elapsed.as_millis() as f32 / 1000.,
                        &Vec3::z(),
                    );

                    let view_matrix = nalgebra_glm::look_at(
                        &vec3(2.0, 2.0, 2.0),
                        &vec3(0.0, 0.0, 0.0),
                        &vec3(0.0, 0.0, 1.0),
                    );

                    let proj_matrix = nalgebra_glm::perspective(
                        self.base.device_data.surface_extent.width as f32
                            / self.base.device_data.surface_extent.height as f32,
                        45.0_f32.to_radians(),
                        0.1,
                        10.0,
                    );

                    let mut ubo = UniformBufferObject {
                        model: model_matrix,
                        view: view_matrix,
                        proj: proj_matrix,
                    };

                    ubo.proj[(1, 1)] *= -1.;

                    self.uniform_buffers_mapped[frame_index].copy_from_slice(&[ubo]);

                    let render_finished_semaphore =
                        self.render_finished_semaphores[image_index as usize];
                    let signal_semaphores = [render_finished_semaphore];
                    let wait_semaphore_infos = [vk::SemaphoreSubmitInfo::default()
                        .semaphore(self.image_available_semaphores[frame_index])
                        .stage_mask(vk::PipelineStageFlags2::COLOR_ATTACHMENT_OUTPUT)];
                    let command_buffer_infos = [vk::CommandBufferSubmitInfo::default()
                        .command_buffer(self.command_buffers[frame_index])];
                    let signal_semaphore_infos = [vk::SemaphoreSubmitInfo::default()
                        .semaphore(render_finished_semaphore)
                        .stage_mask(vk::PipelineStageFlags2::ALL_COMMANDS)];

                    let submit_info = vk::SubmitInfo2::default()
                        .wait_semaphore_infos(&wait_semaphore_infos)
                        .command_buffer_infos(&command_buffer_infos)
                        .signal_semaphore_infos(&signal_semaphore_infos);

                    device.queue_submit2(
                        self.base.present_queue,
                        &[submit_info],
                        self.in_flight_fences[frame_index],
                    )?;

                    let present_info = vk::PresentInfoKHR::default()
                        .wait_semaphores(&signal_semaphores)
                        .swapchains(std::slice::from_ref(&self.base.swapchain_data.swapchain))
                        .image_indices(std::slice::from_ref(&image_index));

                    let queue_present_result = self
                        .base
                        .swapchain_data
                        .swapchain_extension
                        .queue_present(self.base.present_queue, &present_info);

                    match queue_present_result {
                        Ok(present_suboptimal) => {
                            if acquire_suboptimal || present_suboptimal {
                                return self.recreate_swapchain(self.window_size);
                            }
                        }
                        Err(vk::Result::ERROR_OUT_OF_DATE_KHR | vk::Result::SUBOPTIMAL_KHR) => {
                            return self.recreate_swapchain(self.window_size)
                        }
                        Err(err) => return Err(Box::new(err)),
                    }
                }
                Err(vk::Result::ERROR_OUT_OF_DATE_KHR | vk::Result::SUBOPTIMAL_KHR) => {
                    return self.recreate_swapchain(self.window_size)
                }
                Err(err) => return Err(Box::new(err)),
            }

            self.current_frame = (self.current_frame + 1) % self.in_flight_frames;
            Ok(())
        }
    }

    fn recreate_swapchain(&mut self, window_size: PhysicalSize<u32>) -> Result<(), Box<dyn Error>> {
        let (is_suspended, result) = recreation_outcome(self.try_recreate_swapchain(window_size));
        self.is_suspended = is_suspended;
        result
    }

    fn try_recreate_swapchain(
        &mut self,
        window_size: PhysicalSize<u32>,
    ) -> Result<bool, Box<dyn Error>> {
        let result = self.recreate_swapchain_inner(window_size);
        complete_recreation(result, || self.base.invalidate_swapchain())
    }

    fn recreate_swapchain_inner(
        &mut self,
        window_size: PhysicalSize<u32>,
    ) -> Result<bool, Box<dyn Error>> {
        if !self
            .base
            .recreate_swapchain(window_size, &self.command_pool)?
        {
            return Ok(false);
        }

        let device = &self.base.device_data.device;
        unsafe {
            device.device_wait_idle()?;
        }

        let render_finished_semaphores = Self::create_render_finished_semaphores(&self.base)?;

        self.render_finished_semaphores = render_finished_semaphores;

        Ok(true)
    }

    pub fn resize(&mut self, window_size: PhysicalSize<u32>) -> Result<(), Box<dyn Error>> {
        self.window_size = window_size;
        if window_size.width == 0 || window_size.height == 0 {
            self.is_suspended = true;
            return Ok(());
        }
        self.recreate_swapchain(window_size)
    }
}

impl Drop for VulkanExample {
    fn drop(&mut self) {
        let wait_result = unsafe { self.base.device_data.device.device_wait_idle() };
        if !wait_allows_cleanup(&wait_result) {
            // Do not unwind fields while pending work may still reference them.
            std::process::abort();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{cell::RefCell, error::Error, rc::Rc};

    use ash::vk;

    use super::{
        complete_recreation, create_handles, is_fatal_recreation_error, recreation_outcome,
        FatalRecreationError, RecreatePending,
    };

    fn expect_error<T>(result: Result<T, Box<dyn Error>>) -> Box<dyn Error> {
        match result {
            Ok(_) => panic!("operation unexpectedly succeeded"),
            Err(error) => error,
        }
    }

    fn expect_vk_error(error: &(dyn Error + 'static), expected: vk::Result) {
        assert_eq!(error.downcast_ref::<vk::Result>(), Some(&expected));
    }

    fn expect_fatal_errors(
        error: &(dyn Error + 'static),
        expected_primary: vk::Result,
        expected_cleanup: vk::Result,
    ) {
        let fatal = error
            .downcast_ref::<FatalRecreationError>()
            .expect("expected a fatal recreation error");
        expect_vk_error(fatal.primary.as_ref(), expected_primary);
        assert_eq!(fatal.cleanup, expected_cleanup);
    }

    #[derive(Debug, PartialEq, Eq)]
    enum HandleEvent {
        Create(u32),
        Destroy(u32),
    }

    struct MockHandle {
        id: u32,
        events: Rc<RefCell<Vec<HandleEvent>>>,
    }

    impl Drop for MockHandle {
        fn drop(&mut self) {
            self.events.borrow_mut().push(HandleEvent::Destroy(self.id));
        }
    }

    #[test]
    fn successful_and_suspended_recreation_skip_invalidation() {
        for expected in [true, false] {
            let mut invalidate_calls = 0;
            let result = complete_recreation(Ok(expected), || {
                invalidate_calls += 1;
                Ok(())
            });

            assert!(matches!(result, Ok(value) if value == expected));
            assert_eq!(invalidate_calls, 0);
        }
    }

    #[test]
    fn allocation_failure_is_preserved_when_invalidation_succeeds() {
        let mut invalidate_calls = 0;
        let result = complete_recreation(
            Err(Box::new(vk::Result::ERROR_OUT_OF_DEVICE_MEMORY)),
            || {
                invalidate_calls += 1;
                Ok(())
            },
        );

        let error = expect_error(result);
        expect_vk_error(error.as_ref(), vk::Result::ERROR_OUT_OF_DEVICE_MEMORY);
        assert!(!is_fatal_recreation_error(error.as_ref()));
        assert_eq!(invalidate_calls, 1);
    }

    #[test]
    fn device_loss_during_invalidation_takes_precedence() {
        let mut invalidate_calls = 0;
        let result = complete_recreation(
            Err(Box::new(vk::Result::ERROR_OUT_OF_DEVICE_MEMORY)),
            || {
                invalidate_calls += 1;
                Err(vk::Result::ERROR_DEVICE_LOST)
            },
        );

        let error = expect_error(result);
        expect_fatal_errors(
            error.as_ref(),
            vk::Result::ERROR_OUT_OF_DEVICE_MEMORY,
            vk::Result::ERROR_DEVICE_LOST,
        );
        assert_eq!(invalidate_calls, 1);
    }

    #[test]
    fn unknown_invalidation_error_takes_precedence() {
        let mut invalidate_calls = 0;
        let result = complete_recreation(
            Err(Box::new(vk::Result::ERROR_OUT_OF_DEVICE_MEMORY)),
            || {
                invalidate_calls += 1;
                Err(vk::Result::ERROR_UNKNOWN)
            },
        );

        let error = expect_error(result);
        expect_fatal_errors(
            error.as_ref(),
            vk::Result::ERROR_OUT_OF_DEVICE_MEMORY,
            vk::Result::ERROR_UNKNOWN,
        );
        assert_eq!(invalidate_calls, 1);
    }

    #[test]
    fn original_device_loss_is_preserved_when_invalidation_succeeds() {
        let mut invalidate_calls = 0;
        let result = complete_recreation(Err(Box::new(vk::Result::ERROR_DEVICE_LOST)), || {
            invalidate_calls += 1;
            Ok(())
        });

        let error = expect_error(result);
        expect_vk_error(error.as_ref(), vk::Result::ERROR_DEVICE_LOST);
        assert_eq!(invalidate_calls, 1);
    }

    #[test]
    fn semaphore_creation_failure_destroys_prior_handles() {
        let events = Rc::new(RefCell::new(Vec::new()));
        let create_events = Rc::clone(&events);
        let handle_events = Rc::clone(&events);
        let mut next_id = 0_u32;

        let result = create_handles(Vec::new(), 3, move || {
            next_id += 1;
            let id = next_id;
            create_events.borrow_mut().push(HandleEvent::Create(id));
            if id == 2 {
                Err(vk::Result::ERROR_OUT_OF_DEVICE_MEMORY)
            } else {
                Ok(MockHandle {
                    id,
                    events: Rc::clone(&handle_events),
                })
            }
        });

        let Err(error) = result else {
            panic!("semaphore creation unexpectedly succeeded");
        };
        assert_eq!(error, vk::Result::ERROR_OUT_OF_DEVICE_MEMORY);
        assert_eq!(
            *events.borrow(),
            vec![
                HandleEvent::Create(1),
                HandleEvent::Create(2),
                HandleEvent::Destroy(1),
            ]
        );
    }

    #[test]
    fn recreation_outcome_maps_success_and_suspension() {
        for (input, expected_suspended) in [(true, false), (false, true)] {
            let (is_suspended, result) = recreation_outcome(Ok(input));

            assert_eq!(is_suspended, expected_suspended);
            assert!(result.is_ok());
        }
    }

    #[test]
    fn recreation_outcome_wraps_retryable_errors() {
        let (is_suspended, result) =
            recreation_outcome(Err(Box::new(vk::Result::ERROR_OUT_OF_DEVICE_MEMORY)));

        assert!(is_suspended);
        let error = expect_error(result);
        let pending = error
            .downcast_ref::<RecreatePending>()
            .expect("expected a retryable recreation error");
        expect_vk_error(
            pending.error.as_ref(),
            vk::Result::ERROR_OUT_OF_DEVICE_MEMORY,
        );
    }

    #[test]
    fn recreation_outcome_preserves_fatal_errors() {
        let (is_suspended, result) =
            recreation_outcome(Err(Box::new(vk::Result::ERROR_DEVICE_LOST)));

        assert!(is_suspended);
        let error = expect_error(result);
        assert!(error.downcast_ref::<RecreatePending>().is_none());
        expect_vk_error(error.as_ref(), vk::Result::ERROR_DEVICE_LOST);
    }

    #[test]
    fn fatal_classification_walks_error_sources() {
        let fatal = RecreatePending::new(Box::new(vk::Result::ERROR_DEVICE_LOST));
        let retryable = RecreatePending::new(Box::new(vk::Result::ERROR_OUT_OF_HOST_MEMORY));

        assert!(is_fatal_recreation_error(&fatal));
        assert!(!is_fatal_recreation_error(&retryable));
    }

    #[test]
    fn device_and_surface_loss_are_fatal() {
        assert!(is_fatal_recreation_error(&vk::Result::ERROR_DEVICE_LOST));
        assert!(is_fatal_recreation_error(
            &vk::Result::ERROR_SURFACE_LOST_KHR
        ));
    }

    #[test]
    fn other_recreation_errors_can_be_retried() {
        assert!(!is_fatal_recreation_error(
            &vk::Result::ERROR_OUT_OF_HOST_MEMORY
        ));
    }
}
