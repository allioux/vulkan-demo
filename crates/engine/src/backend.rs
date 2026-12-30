use std::sync::Arc;

use ash::khr::portability_enumeration;
use ash::vk::TaggedStructure;
use ash::{Entry, VkResult, ext::debug_utils as ash_debug_utils, vk};
use nalgebra_glm::Mat4;
use winit::dpi::PhysicalSize;
use winit::{raw_window_handle::HasDisplayHandle, window::Window};

pub use commands::SingleTimeCommandBuffer;
pub(crate) use commands::wait_allows_cleanup;
pub use device_data::DeviceData;
pub use image::{Image, ImageDescriptor, ImageView};
pub use info::{DeviceInfo, InstanceInfo, VulkanVersion};
pub use surface_data::SurfaceData;
pub use swapchain_data::SwapchainData;
pub use texture::{Texture, TextureData, upload_textures};

use self::debug_utils::DebugUtilsMessenger;
use self::objects::{CommandPool, Instance};
use crate::backend::buffer::{Buffer, MappedBuffer};
use crate::error::{RenderError, Result, VkResultExt, VulkanError};
use crate::scene::BASE_COLOR_PUSH_CONSTANT_OFFSET;
use crate::validation::ValidationLog;

pub mod buffer;
mod capabilities;
mod commands;
mod debug_utils;
mod device_data;
mod image;
mod info;
pub(crate) mod objects;
mod surface_data;
mod swapchain_data;
mod swapchain_handle;
mod texture;

pub(crate) struct DrawCommand {
    pub(crate) pipeline: vk::Pipeline,
    pub(crate) pipeline_layout: vk::PipelineLayout,
    pub(crate) model: Mat4,
    pub(crate) base_color_factor: [f32; 4],
    pub(crate) vertex_buffer: vk::Buffer,
    pub(crate) index_buffer: vk::Buffer,
    pub(crate) index_count: u32,
    pub(crate) descriptor_set: vk::DescriptorSet,
}

fn f32_bytes(values: &[f32]) -> &[u8] {
    // SAFETY: A float slice exposes contiguous, initialized f32 values. Reading
    // their representation as bytes is valid for exactly this length.
    unsafe {
        std::slice::from_raw_parts(values.as_ptr().cast::<u8>(), std::mem::size_of_val(values))
    }
}

fn mat4_bytes(matrix: &Mat4) -> &[u8] {
    f32_bytes(matrix.as_slice())
}

pub struct PipelineDescriptor<'a> {
    pub pipeline_layout: vk::PipelineLayout,
    pub vertex_input_info: vk::PipelineVertexInputStateCreateInfo<'a>,
    pub shader_stages_info: &'a [vk::PipelineShaderStageCreateInfo<'a>],
}

#[derive(Clone, Copy, Default)]
pub struct TransitionImageLayoutDesc {
    pub old_layout: vk::ImageLayout,
    pub new_layout: vk::ImageLayout,
    pub src_access_mask: vk::AccessFlags2,
    pub dst_access_mask: vk::AccessFlags2,
    pub src_stage_mask: vk::PipelineStageFlags2,
    pub dst_stage_mask: vk::PipelineStageFlags2,
}

impl TransitionImageLayoutDesc {
    pub fn from_layouts(
        old_layout: vk::ImageLayout,
        new_layout: vk::ImageLayout,
    ) -> Result<TransitionImageLayoutDesc> {
        if old_layout == vk::ImageLayout::UNDEFINED
            && new_layout == vk::ImageLayout::TRANSFER_DST_OPTIMAL
        {
            Ok(TransitionImageLayoutDesc {
                old_layout,
                new_layout,
                dst_access_mask: vk::AccessFlags2::TRANSFER_WRITE,
                src_stage_mask: vk::PipelineStageFlags2::TOP_OF_PIPE,
                dst_stage_mask: vk::PipelineStageFlags2::TRANSFER,
                ..Default::default()
            })
        } else if old_layout == vk::ImageLayout::TRANSFER_DST_OPTIMAL
            && new_layout == vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL
        {
            Ok(TransitionImageLayoutDesc {
                old_layout,
                new_layout,
                src_access_mask: vk::AccessFlags2::TRANSFER_WRITE,
                dst_access_mask: vk::AccessFlags2::SHADER_READ,
                src_stage_mask: vk::PipelineStageFlags2::TRANSFER,
                dst_stage_mask: vk::PipelineStageFlags2::FRAGMENT_SHADER,
            })
        } else if old_layout == vk::ImageLayout::UNDEFINED
            && new_layout == vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL
        {
            Ok(TransitionImageLayoutDesc {
                old_layout,
                new_layout,
                dst_access_mask: vk::AccessFlags2::COLOR_ATTACHMENT_WRITE,
                src_stage_mask: vk::PipelineStageFlags2::BOTTOM_OF_PIPE,
                dst_stage_mask: vk::PipelineStageFlags2::COLOR_ATTACHMENT_OUTPUT,
                ..Default::default()
            })
        } else if old_layout == vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL
            && new_layout == vk::ImageLayout::PRESENT_SRC_KHR
        {
            Ok(TransitionImageLayoutDesc {
                old_layout,
                new_layout,
                src_access_mask: vk::AccessFlags2::COLOR_ATTACHMENT_WRITE,
                src_stage_mask: vk::PipelineStageFlags2::COLOR_ATTACHMENT_OUTPUT,
                dst_stage_mask: vk::PipelineStageFlags2::BOTTOM_OF_PIPE,
                ..Default::default()
            })
        } else if old_layout == vk::ImageLayout::UNDEFINED
            && new_layout == vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL
        {
            Ok(TransitionImageLayoutDesc {
                old_layout,
                new_layout,
                src_access_mask: vk::AccessFlags2::empty(),
                dst_access_mask: vk::AccessFlags2::DEPTH_STENCIL_ATTACHMENT_READ
                    | vk::AccessFlags2::DEPTH_STENCIL_ATTACHMENT_WRITE,
                src_stage_mask: vk::PipelineStageFlags2::TOP_OF_PIPE,
                dst_stage_mask: vk::PipelineStageFlags2::EARLY_FRAGMENT_TESTS
                    | vk::PipelineStageFlags2::LATE_FRAGMENT_TESTS,
            })
        } else {
            Err(RenderError::UnsupportedImageLayoutTransition)
        }
    }
}

fn depth_attachment_barrier() -> TransitionImageLayoutDesc {
    let stages = vk::PipelineStageFlags2::EARLY_FRAGMENT_TESTS
        | vk::PipelineStageFlags2::LATE_FRAGMENT_TESTS;
    let access = vk::AccessFlags2::DEPTH_STENCIL_ATTACHMENT_READ
        | vk::AccessFlags2::DEPTH_STENCIL_ATTACHMENT_WRITE;

    TransitionImageLayoutDesc {
        old_layout: vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL,
        new_layout: vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL,
        src_access_mask: access,
        dst_access_mask: access,
        src_stage_mask: stages,
        dst_stage_mask: stages,
    }
}

fn depth_aspect_mask(format: vk::Format) -> vk::ImageAspectFlags {
    if matches!(
        format,
        vk::Format::D32_SFLOAT_S8_UINT | vk::Format::D24_UNORM_S8_UINT
    ) {
        vk::ImageAspectFlags::DEPTH | vk::ImageAspectFlags::STENCIL
    } else {
        vk::ImageAspectFlags::DEPTH
    }
}

// Fields drop in declaration order: the view is destroyed before the image.
struct DepthBufferingData {
    depth_image_view: ImageView,
    depth_image: Image,
    aspect_mask: vk::ImageAspectFlags,
}

fn invalidate_with_wait(wait_result: VkResult<()>, cleanup: impl FnOnce()) -> VkResult<()> {
    if wait_allows_cleanup(&wait_result) {
        cleanup();
    }
    wait_result
}

pub struct Base {
    pub instance: Arc<Instance>,
    pub instance_info: InstanceInfo,
    pub surface_data: Arc<SurfaceData>,
    pub device_data: DeviceData,
    pub present_queue: vk::Queue,
    pub swapchain_data: SwapchainData,
    depth_buffering_data: Option<DepthBufferingData>,
    // Keep validation active while every other backend field is destroyed.
    _debug_utils_messenger: Option<DebugUtilsMessenger>,
}

impl Base {
    pub fn new(window: Arc<Window>) -> Result<Base> {
        let window_size = window.inner_size();
        if window_size.width == 0 || window_size.height == 0 {
            return Err(RenderError::ZeroWindowExtent);
        }

        unsafe {
            let entry = Entry::linked();
            let app_info = vk::ApplicationInfo::default().api_version(vk::API_VERSION_1_4);
            let instance_version = entry
                .try_enumerate_instance_version()
                .map_vk(RenderError::EnumerateInstanceVersion)?
                .unwrap_or(vk::API_VERSION_1_0);

            let validation_layer_available = cfg!(debug_assertions)
                && capabilities::has_layer(
                    &entry
                        .enumerate_instance_layer_properties()
                        .map_vk(RenderError::EnumerateInstanceLayerProperties)?,
                    c"VK_LAYER_KHRONOS_validation",
                );
            if cfg!(debug_assertions) && !validation_layer_available {
                eprintln!("Vulkan validation layer is not available");
            }
            let layers_names_raw = if validation_layer_available {
                vec![c"VK_LAYER_KHRONOS_validation".as_ptr()]
            } else {
                vec![]
            };

            let display_handle = window
                .display_handle()
                .map_err(RenderError::GetDisplayHandle)?;
            let mut extension_names =
                ash_window::enumerate_required_extensions(display_handle.as_raw())
                    .map_vk(RenderError::EnumerateRequiredExtensions)?
                    .to_vec();
            let available_extensions = entry
                .enumerate_instance_extension_properties(None)
                .map_vk(RenderError::EnumerateInstanceExtensionProperties)?;
            let debug_utils_available =
                capabilities::has_extension(&available_extensions, ash_debug_utils::NAME);
            if debug_utils_available {
                extension_names.push(ash_debug_utils::NAME.as_ptr());
            }

            let use_portability_enumeration = cfg!(target_os = "macos")
                && capabilities::has_extension(
                    &available_extensions,
                    portability_enumeration::NAME,
                );
            if use_portability_enumeration {
                extension_names.push(portability_enumeration::NAME.as_ptr());
            }

            let flags = if use_portability_enumeration {
                vk::InstanceCreateFlags::ENUMERATE_PORTABILITY_KHR
            } else {
                vk::InstanceCreateFlags::default()
            };

            let instance_info = InstanceInfo::new(
                instance_version,
                app_info.api_version,
                &extension_names,
                &layers_names_raw,
            );
            let validation_log = ValidationLog::default();
            let mut messenger_info =
                debug_utils_available.then(|| debug_utils::create_info(&validation_log));
            let mut create_info = vk::InstanceCreateInfo::default()
                .application_info(&app_info)
                .enabled_layer_names(&layers_names_raw)
                .enabled_extension_names(&extension_names)
                .flags(flags);
            if let Some(messenger_info) = messenger_info.as_mut() {
                create_info = create_info.push(messenger_info);
            }

            let instance = Instance::new(
                entry
                    .create_instance(&create_info, None)
                    .map_vk(RenderError::CreateInstance)?,
                validation_log.clone(),
            );
            let debug_utils_messenger = if debug_utils_available {
                Some(DebugUtilsMessenger::new(&entry, &instance)?)
            } else {
                None
            };
            let surface_data = SurfaceData::new(&entry, &instance, window)?;

            let extent = vk::Extent2D {
                height: window_size.height,
                width: window_size.width,
            };

            let device_data = DeviceData::new(&instance, &surface_data, extent)?;
            let present_queue = device_data
                .device
                .get_device_queue(device_data.queue_family_index, 0);
            let swapchain_data = SwapchainData::new(
                &instance,
                &device_data,
                &surface_data,
                device_data.surface_extent,
                &device_data.surface_format_khr,
            )?;

            Ok(Base {
                instance,
                instance_info,
                surface_data,
                device_data,
                present_queue,
                swapchain_data,
                depth_buffering_data: None,
                _debug_utils_messenger: debug_utils_messenger,
            })
        }
    }

    fn cleanup_depth_buffering(&mut self) {
        drop(self.depth_buffering_data.take());
    }

    // Recreate the depth buffering data for initial creation and after swapchain resize.
    pub fn enable_depth_buffering(&mut self, command_pool: &Arc<CommandPool>) -> Result<()> {
        let extent = self.device_data.surface_extent;
        let depth_buffering_data = self.create_depth_image(command_pool, extent)?;
        self.depth_buffering_data = Some(depth_buffering_data);
        Ok(())
    }

    pub fn recreate_swapchain(
        &mut self,
        window_size: PhysicalSize<u32>,
        command_pool: &Arc<CommandPool>,
    ) -> Result<bool> {
        unsafe {
            let extent = vk::Extent2D {
                height: window_size.height,
                width: window_size.width,
            };

            let surface_capabilities = self
                .surface_data
                .surface_extension
                .get_physical_device_surface_capabilities(
                    self.device_data.physical_device,
                    self.surface_data.surface,
                )
                .map_vk(RenderError::GetRecreateSurfaceCapabilities)?;

            let Some(surface_extent) =
                capabilities::select_surface_extent(&surface_capabilities, extent)
            else {
                return Ok(false);
            };

            self.device_data
                .device
                .device_wait_idle()
                .map_vk(RenderError::RecreateDeviceWaitIdle)?;

            let new_depth_buffering_data = self.create_depth_image(command_pool, surface_extent)?;

            self.cleanup_swapchain();

            let new_swapchain_data = SwapchainData::new(
                &self.instance,
                &self.device_data,
                &self.surface_data,
                surface_extent,
                &self.device_data.surface_format_khr,
            )?;

            self.swapchain_data = new_swapchain_data;
            self.device_data.surface_extent = surface_extent;
            self.depth_buffering_data = Some(new_depth_buffering_data);

            Ok(true)
        }
    }

    pub fn invalidate_swapchain(&mut self) -> VkResult<()> {
        let wait_result = unsafe { self.device_data.device.device_wait_idle() };
        invalidate_with_wait(wait_result, || {
            self.cleanup_depth_buffering();
            self.cleanup_swapchain();
        })
    }

    fn cleanup_swapchain(&mut self) {
        self.swapchain_data.cleanup();
    }

    pub(crate) fn record_command_buffer(
        &self,
        command_buffer: vk::CommandBuffer,
        image: vk::Image,
        image_view: vk::ImageView,
        draws: &[DrawCommand],
    ) -> Result<()> {
        unsafe {
            let device = &self.device_data.device;
            let surface_extent = self.device_data.surface_extent;

            let command_buffer_begin_info =
                vk::CommandBufferBeginInfo::default().flags(vk::CommandBufferUsageFlags::empty());

            device
                .begin_command_buffer(command_buffer, &command_buffer_begin_info)
                .map_vk(RenderError::BeginCommandBuffer)?;

            let mut bound_pipeline = None;
            if let Some(draw) = draws.first() {
                device.cmd_bind_pipeline(
                    command_buffer,
                    vk::PipelineBindPoint::GRAPHICS,
                    draw.pipeline,
                );
                bound_pipeline = Some(draw.pipeline);
            }

            let viewport = vk::Viewport::default()
                .x(0.0)
                .y(0.0)
                .width(surface_extent.width as f32)
                .height(surface_extent.height as f32)
                .min_depth(0.0)
                .max_depth(1.0);
            device.cmd_set_viewport(command_buffer, 0, std::slice::from_ref(&viewport));

            let scissor: vk::Rect2D = surface_extent.into();
            device.cmd_set_scissor(command_buffer, 0, std::slice::from_ref(&scissor));

            let color_attachments = [vk::RenderingAttachmentInfo::default()
                .image_view(image_view)
                .image_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)
                .resolve_mode(vk::ResolveModeFlags::NONE)
                .load_op(vk::AttachmentLoadOp::CLEAR)
                .store_op(vk::AttachmentStoreOp::STORE)
                .clear_value(vk::ClearValue::default())];

            let depth_attachment = self.depth_buffering_data.as_ref().map(|data| {
                vk::RenderingAttachmentInfo::default()
                    .image_view(data.depth_image_view.view)
                    .image_layout(vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL)
                    .load_op(vk::AttachmentLoadOp::CLEAR)
                    .store_op(vk::AttachmentStoreOp::DONT_CARE)
                    .clear_value(vk::ClearValue {
                        depth_stencil: vk::ClearDepthStencilValue::default().depth(1.0),
                    })
            });

            let rendering_info = vk::RenderingInfo::default()
                .render_area(
                    vk::Rect2D::default()
                        .offset(vk::Offset2D::default())
                        .extent(
                            vk::Extent2D::default()
                                .height(surface_extent.height)
                                .width(surface_extent.width),
                        ),
                )
                .color_attachments(&color_attachments)
                .layer_count(1);

            let rendering_info = depth_attachment
                .as_ref()
                .map_or(rendering_info, |depth_attachment| {
                    rendering_info.depth_attachment(depth_attachment)
                });

            self.transition_image_layout(
                command_buffer,
                image,
                vk::ImageAspectFlags::COLOR,
                TransitionImageLayoutDesc::from_layouts(
                    vk::ImageLayout::UNDEFINED,
                    vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL,
                )?,
            );

            if let Some(data) = self.depth_buffering_data.as_ref() {
                // Frame slots can overlap on the same queue. Order all prior depth
                // reads, writes, and clears before this pass clears the shared image.
                self.transition_image_layout(
                    command_buffer,
                    data.depth_image.image,
                    data.aspect_mask,
                    depth_attachment_barrier(),
                );
            }

            device.cmd_begin_rendering(command_buffer, &rendering_info);
            for draw in draws {
                if bound_pipeline != Some(draw.pipeline) {
                    device.cmd_bind_pipeline(
                        command_buffer,
                        vk::PipelineBindPoint::GRAPHICS,
                        draw.pipeline,
                    );
                    bound_pipeline = Some(draw.pipeline);
                }
                device.cmd_bind_vertex_buffers(command_buffer, 0, &[draw.vertex_buffer], &[0]);
                device.cmd_bind_index_buffer(
                    command_buffer,
                    draw.index_buffer,
                    0,
                    vk::IndexType::UINT32,
                );
                device.cmd_bind_descriptor_sets(
                    command_buffer,
                    vk::PipelineBindPoint::GRAPHICS,
                    draw.pipeline_layout,
                    0,
                    &[draw.descriptor_set],
                    &[],
                );
                device.cmd_push_constants(
                    command_buffer,
                    draw.pipeline_layout,
                    vk::ShaderStageFlags::VERTEX,
                    0,
                    mat4_bytes(&draw.model),
                );
                device.cmd_push_constants(
                    command_buffer,
                    draw.pipeline_layout,
                    vk::ShaderStageFlags::FRAGMENT,
                    BASE_COLOR_PUSH_CONSTANT_OFFSET,
                    f32_bytes(&draw.base_color_factor),
                );
                device.cmd_draw_indexed(command_buffer, draw.index_count, 1, 0, 0, 0);
            }
            device.cmd_end_rendering(command_buffer);

            self.transition_image_layout(
                command_buffer,
                image,
                vk::ImageAspectFlags::COLOR,
                TransitionImageLayoutDesc::from_layouts(
                    vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL,
                    vk::ImageLayout::PRESENT_SRC_KHR,
                )?,
            );

            device
                .end_command_buffer(command_buffer)
                .map_vk(RenderError::EndCommandBuffer)?;

            Ok(())
        }
    }

    pub fn create_pipeline(&self, pipeline_desc: &PipelineDescriptor) -> Result<vk::Pipeline> {
        unsafe {
            let device = &self.device_data.device;

            let input_assembly_info = vk::PipelineInputAssemblyStateCreateInfo::default()
                .topology(vk::PrimitiveTopology::TRIANGLE_LIST)
                .primitive_restart_enable(false);

            let viewport_state_info = vk::PipelineViewportStateCreateInfo::default()
                .viewport_count(1)
                .scissor_count(1);

            let rasterizer_info = vk::PipelineRasterizationStateCreateInfo::default()
                .depth_clamp_enable(false)
                .rasterizer_discard_enable(false)
                .polygon_mode(vk::PolygonMode::FILL)
                .line_width(1.0)
                .cull_mode(vk::CullModeFlags::NONE)
                .front_face(vk::FrontFace::COUNTER_CLOCKWISE)
                .depth_bias_enable(false)
                .depth_bias_constant_factor(0.0)
                .depth_bias_clamp(0.0)
                .depth_bias_slope_factor(0.0);

            let multisampling_info = vk::PipelineMultisampleStateCreateInfo::default()
                .sample_shading_enable(false)
                .rasterization_samples(vk::SampleCountFlags::TYPE_1)
                .min_sample_shading(1.0)
                .alpha_to_coverage_enable(false)
                .alpha_to_one_enable(false);

            let color_blend_attachment_info = vk::PipelineColorBlendAttachmentState::default()
                .color_write_mask(vk::ColorComponentFlags::RGBA)
                .blend_enable(true)
                .src_color_blend_factor(vk::BlendFactor::SRC_ALPHA)
                .dst_color_blend_factor(vk::BlendFactor::ONE_MINUS_SRC_ALPHA)
                .color_blend_op(vk::BlendOp::ADD)
                .src_alpha_blend_factor(vk::BlendFactor::ONE)
                .dst_alpha_blend_factor(vk::BlendFactor::ZERO)
                .alpha_blend_op(vk::BlendOp::ADD);

            let color_blending_info = vk::PipelineColorBlendStateCreateInfo::default()
                .logic_op_enable(false)
                .logic_op(vk::LogicOp::COPY)
                .attachments(std::slice::from_ref(&color_blend_attachment_info))
                .blend_constants([0.0, 0.0, 0.0, 0.0]);

            let mut pipeline_rendering_info = vk::PipelineRenderingCreateInfo::default()
                .color_attachment_formats(std::slice::from_ref(
                    &self.device_data.surface_format_khr.format,
                ))
                .depth_attachment_format(self.find_depth_format()?);

            let dynamic_states = [vk::DynamicState::VIEWPORT, vk::DynamicState::SCISSOR];
            let dynamic_state_info =
                vk::PipelineDynamicStateCreateInfo::default().dynamic_states(&dynamic_states);

            let depth_stencil_info = vk::PipelineDepthStencilStateCreateInfo::default()
                .depth_test_enable(true)
                .depth_write_enable(true)
                .depth_compare_op(vk::CompareOp::LESS)
                .depth_bounds_test_enable(false)
                .stencil_test_enable(false);

            let pipeline_info = vk::GraphicsPipelineCreateInfo::default()
                .stages(pipeline_desc.shader_stages_info)
                .vertex_input_state(&pipeline_desc.vertex_input_info)
                .input_assembly_state(&input_assembly_info)
                .viewport_state(&viewport_state_info)
                .rasterization_state(&rasterizer_info)
                .multisample_state(&multisampling_info)
                .color_blend_state(&color_blending_info)
                .dynamic_state(&dynamic_state_info)
                .layout(pipeline_desc.pipeline_layout)
                .subpass(0)
                .depth_stencil_state(&depth_stencil_info)
                .push(&mut pipeline_rendering_info);

            let pipelines = match device.create_graphics_pipelines(
                vk::PipelineCache::null(),
                std::slice::from_ref(&pipeline_info),
                None,
            ) {
                Ok(pipelines) => pipelines,
                Err((pipelines, error)) => {
                    for pipeline in pipelines {
                        if pipeline != vk::Pipeline::null() {
                            device.destroy_pipeline(pipeline, None);
                        }
                    }
                    return Err(RenderError::CreateGraphicsPipelines(VulkanError::new(
                        error,
                    )));
                }
            };

            let pipeline = pipelines
                .into_iter()
                .next()
                .ok_or(RenderError::NoGraphicsPipeline)?;
            Ok(pipeline)
        }
    }

    pub fn create_image(&self, image_descriptor: ImageDescriptor) -> Result<Image> {
        let allocator = self.device_data.allocator()?;
        Image::new(Arc::clone(allocator), image_descriptor)
    }

    pub fn create_and_populate_buffer<T: Copy>(
        &self,
        command_pool: &Arc<CommandPool>,
        usage: vk::BufferUsageFlags,
        src: Vec<T>,
    ) -> Result<Buffer> {
        let allocator = self.device_data.allocator()?;

        let buffer_size = (src.len() * size_of::<T>()) as u64;

        let staging_buffer = Buffer::new(
            Arc::clone(allocator),
            buffer_size,
            vk::BufferUsageFlags::TRANSFER_SRC,
            vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
        )?;
        let mut staging_buffer = MappedBuffer::new(staging_buffer)?;
        staging_buffer.copy_from_slice(&src)?;
        let staging_buffer = staging_buffer.into_unmapped();

        let buffer = Buffer::new(
            Arc::clone(allocator),
            buffer_size,
            vk::BufferUsageFlags::TRANSFER_DST | usage,
            vk::MemoryPropertyFlags::DEVICE_LOCAL,
        )?;

        self.copy_buffer(command_pool, &staging_buffer, &buffer, buffer_size)
            .map_vk(RenderError::CopyBuffer)?;

        Ok(buffer)
    }

    pub fn begin_single_time_commands(
        &self,
        command_pool: &Arc<CommandPool>,
    ) -> VkResult<SingleTimeCommandBuffer> {
        SingleTimeCommandBuffer::allocate_and_begin(
            Arc::clone(&self.device_data.device),
            self.present_queue,
            Arc::clone(command_pool),
        )
    }

    pub fn end_single_time_commands(
        &self,
        command_buffer: SingleTimeCommandBuffer,
    ) -> VkResult<()> {
        command_buffer.submit_and_wait()
    }

    pub fn copy_buffer(
        &self,
        command_pool: &Arc<CommandPool>,
        src_buffer: &Buffer,
        dst_buffer: &Buffer,
        size: vk::DeviceSize,
    ) -> VkResult<()> {
        unsafe {
            let command_buffer = self.begin_single_time_commands(command_pool)?;

            let region = vk::BufferCopy::default()
                .src_offset(0)
                .dst_offset(0)
                .size(size);

            self.device_data.device.cmd_copy_buffer(
                command_buffer.handle(),
                src_buffer.buffer,
                dst_buffer.buffer,
                &[region],
            );

            self.end_single_time_commands(command_buffer)
        }
    }

    pub fn transition_image_layout(
        &self,
        command_buffer: vk::CommandBuffer,
        image: vk::Image,
        aspect_mask: vk::ImageAspectFlags,
        transition_image_layout_desc: TransitionImageLayoutDesc,
    ) {
        let TransitionImageLayoutDesc {
            old_layout,
            new_layout,
            src_access_mask,
            dst_access_mask,
            src_stage_mask,
            dst_stage_mask,
            ..
        } = transition_image_layout_desc;

        let subresource_range = vk::ImageSubresourceRange::default()
            .aspect_mask(aspect_mask)
            .base_mip_level(0)
            .level_count(1)
            .base_array_layer(0)
            .layer_count(1);

        let image_memory_barrier = vk::ImageMemoryBarrier2::default()
            .src_stage_mask(src_stage_mask)
            .dst_stage_mask(dst_stage_mask)
            .src_access_mask(src_access_mask)
            .dst_access_mask(dst_access_mask)
            .old_layout(old_layout)
            .new_layout(new_layout)
            .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .image(image)
            .subresource_range(subresource_range);
        let dependency_info = vk::DependencyInfo::default()
            .image_memory_barriers(std::slice::from_ref(&image_memory_barrier));

        unsafe {
            self.device_data
                .device
                .cmd_pipeline_barrier2(command_buffer, &dependency_info)
        }
    }

    pub fn record_copy_buffer_to_image(
        &self,
        command_buffer: vk::CommandBuffer,
        buffer: &Buffer,
        image: vk::Image,
        image_extent: vk::Extent3D,
    ) {
        let image_subresource = vk::ImageSubresourceLayers::default()
            .aspect_mask(vk::ImageAspectFlags::COLOR)
            .mip_level(0)
            .base_array_layer(0)
            .layer_count(1);

        let region = vk::BufferImageCopy::default()
            .buffer_offset(0)
            .buffer_row_length(0)
            .buffer_image_height(0)
            .image_subresource(image_subresource)
            .image_offset(vk::Offset3D { x: 0, y: 0, z: 0 })
            .image_extent(image_extent);

        unsafe {
            self.device_data.device.cmd_copy_buffer_to_image(
                command_buffer,
                buffer.buffer,
                image,
                vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                &[region],
            );
        }
    }

    pub fn supports_host_image_copy(&self, format: vk::Format) -> bool {
        if !self.device_data.host_image_copy {
            return false;
        }

        let mut properties3 = vk::FormatProperties3::default();
        let mut properties2 = vk::FormatProperties2::default().push(&mut properties3);
        unsafe {
            self.instance.get_physical_device_format_properties2(
                self.device_data.physical_device,
                format,
                &mut properties2,
            );
        }

        properties3
            .optimal_tiling_features
            .contains(vk::FormatFeatureFlags2::HOST_IMAGE_TRANSFER)
    }

    pub fn find_supported_format(
        &self,
        candidates: Vec<vk::Format>,
        tiling: vk::ImageTiling,
        features: vk::FormatFeatureFlags,
    ) -> Result<vk::Format> {
        unsafe {
            for candidate in candidates {
                let props = self.instance.get_physical_device_format_properties(
                    self.device_data.physical_device,
                    candidate,
                );

                let supported_features = match tiling {
                    vk::ImageTiling::LINEAR => props.linear_tiling_features,
                    vk::ImageTiling::OPTIMAL => props.optimal_tiling_features,
                    _ => continue,
                };

                if supported_features & features == features {
                    return Ok(candidate);
                }
            }
            Err(RenderError::NoSupportedFormat)
        }
    }

    pub fn find_depth_format(&self) -> Result<vk::Format> {
        let candidates = vec![
            vk::Format::D32_SFLOAT,
            vk::Format::D32_SFLOAT_S8_UINT,
            vk::Format::D24_UNORM_S8_UINT,
        ];
        self.find_supported_format(
            candidates,
            vk::ImageTiling::OPTIMAL,
            vk::FormatFeatureFlags::DEPTH_STENCIL_ATTACHMENT,
        )
    }

    fn create_depth_image(
        &self,
        command_pool: &Arc<CommandPool>,
        extent: vk::Extent2D,
    ) -> Result<DepthBufferingData> {
        let depth_format = self.find_depth_format()?;
        let depth_image = self.create_image(ImageDescriptor {
            extent: extent.into(),
            format: depth_format,
            tiling: vk::ImageTiling::OPTIMAL,
            properties: vk::MemoryPropertyFlags::DEVICE_LOCAL,
            usage: vk::ImageUsageFlags::DEPTH_STENCIL_ATTACHMENT,
        })?;

        let aspect_mask = depth_aspect_mask(depth_format);
        let transition = TransitionImageLayoutDesc::from_layouts(
            vk::ImageLayout::UNDEFINED,
            vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL,
        )?;
        let command_buffer = self
            .begin_single_time_commands(command_pool)
            .map_vk(RenderError::BeginSingleTimeCommands)?;
        self.transition_image_layout(
            command_buffer.handle(),
            depth_image.image,
            aspect_mask,
            transition,
        );
        self.end_single_time_commands(command_buffer)
            .map_vk(RenderError::EndSingleTimeCommands)?;

        let depth_image_view = ImageView::new(
            &self.device_data.device,
            &depth_image,
            depth_format,
            aspect_mask,
        )
        .map_vk(RenderError::CreateImageView)?;

        Ok(DepthBufferingData {
            depth_image_view,
            depth_image,
            aspect_mask,
        })
    }
}

impl Drop for Base {
    fn drop(&mut self) {
        if let Err(error) = self.invalidate_swapchain()
            && error != vk::Result::ERROR_DEVICE_LOST
        {
            // This wait result does not establish that the device is idle.
            // Destroying fields could free pending resources, so fail fast.
            std::process::abort();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use ash::vk;
    use nalgebra_glm::Mat4;

    use super::{
        TransitionImageLayoutDesc, depth_aspect_mask, depth_attachment_barrier, f32_bytes,
        invalidate_with_wait, mat4_bytes,
    };

    #[test]
    fn invalidation_cleanup_requires_cleanup_safe_wait() {
        for wait_result in [Ok(()), Err(vk::Result::ERROR_DEVICE_LOST)] {
            let cleanup_calls = Cell::new(0);
            let result = invalidate_with_wait(wait_result, || {
                cleanup_calls.set(cleanup_calls.get() + 1);
            });

            assert_eq!(result, wait_result);
            assert_eq!(cleanup_calls.get(), 1);
        }

        for wait_result in [
            Err(vk::Result::ERROR_UNKNOWN),
            Err(vk::Result::ERROR_OUT_OF_HOST_MEMORY),
        ] {
            let cleanup_calls = Cell::new(0);
            let result = invalidate_with_wait(wait_result, || {
                cleanup_calls.set(cleanup_calls.get() + 1);
            });

            assert_eq!(result, wait_result);
            assert_eq!(cleanup_calls.get(), 0);
        }
    }

    #[test]
    fn depth_barrier_covers_prior_and_current_attachment_access() {
        let barrier = depth_attachment_barrier();
        let stages = vk::PipelineStageFlags2::EARLY_FRAGMENT_TESTS
            | vk::PipelineStageFlags2::LATE_FRAGMENT_TESTS;
        let access = vk::AccessFlags2::DEPTH_STENCIL_ATTACHMENT_READ
            | vk::AccessFlags2::DEPTH_STENCIL_ATTACHMENT_WRITE;

        assert_eq!(
            barrier.old_layout,
            vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL
        );
        assert_eq!(barrier.new_layout, barrier.old_layout);
        assert_eq!(barrier.src_stage_mask, stages);
        assert_eq!(barrier.dst_stage_mask, stages);
        assert_eq!(barrier.src_access_mask, access);
        assert_eq!(barrier.dst_access_mask, access);
    }

    #[test]
    fn initial_depth_transition_remains_undefined_to_attachment_optimal() {
        let transition = TransitionImageLayoutDesc::from_layouts(
            vk::ImageLayout::UNDEFINED,
            vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL,
        )
        .expect("the initial depth transition is supported");

        assert_eq!(transition.old_layout, vk::ImageLayout::UNDEFINED);
        assert_eq!(
            transition.new_layout,
            vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL
        );
        assert_eq!(
            transition.src_stage_mask,
            vk::PipelineStageFlags2::TOP_OF_PIPE
        );
        assert!(transition.src_access_mask.is_empty());
        assert_eq!(
            transition.dst_stage_mask,
            vk::PipelineStageFlags2::EARLY_FRAGMENT_TESTS
                | vk::PipelineStageFlags2::LATE_FRAGMENT_TESTS
        );
        assert_eq!(
            transition.dst_access_mask,
            vk::AccessFlags2::DEPTH_STENCIL_ATTACHMENT_READ
                | vk::AccessFlags2::DEPTH_STENCIL_ATTACHMENT_WRITE
        );
    }

    #[test]
    fn depth_aspects_include_stencil_only_for_combined_formats() {
        assert_eq!(
            depth_aspect_mask(vk::Format::D32_SFLOAT),
            vk::ImageAspectFlags::DEPTH
        );
        for format in [
            vk::Format::D32_SFLOAT_S8_UINT,
            vk::Format::D24_UNORM_S8_UINT,
        ] {
            assert_eq!(
                depth_aspect_mask(format),
                vk::ImageAspectFlags::DEPTH | vk::ImageAspectFlags::STENCIL
            );
        }
    }

    #[test]
    fn model_push_constants_preserve_non_identity_column_major_bytes() {
        let matrix = Mat4::from_fn(|row, column| (1 + row + 4 * column) as f32);
        let bytes = mat4_bytes(&matrix);
        assert_eq!(bytes.len(), 64);
        for (index, value) in matrix.iter().enumerate() {
            assert_eq!(
                &bytes[index * 4..][..4],
                value.to_ne_bytes().as_slice(),
                "matrix element {index} changed byte order"
            );
        }
    }

    #[test]
    fn base_color_push_constants_preserve_rgba_bytes() {
        let factor: [f32; 4] = [1.0, 2.0, 3.0, 4.0];
        let bytes = f32_bytes(&factor);
        assert_eq!(bytes.len(), 16);
        for (index, value) in factor.iter().enumerate() {
            assert_eq!(&bytes[index * 4..][..4], value.to_ne_bytes().as_slice());
        }
    }
}
