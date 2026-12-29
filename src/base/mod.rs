use std::error::Error;
use std::sync::Arc;

use ash::khr::portability_enumeration;
use ash::vk::TaggedStructure;
use ash::{ext::debug_utils, vk, Entry, Instance, VkResult};
use simple_error::bail;
use winit::dpi::PhysicalSize;
use winit::{raw_window_handle::HasDisplayHandle, window::Window};

pub use device_data::DeviceData;
pub use image::{Image, ImageDescriptor, ImageView};
pub use surface_data::SurfaceData;
pub use swapchain_data::SwapchainData;
pub use texture::{upload_textures, Texture, TextureData};

use crate::base::buffer::Buffer;

pub mod buffer;
mod capabilities;
mod device_data;
mod image;
mod surface_data;
mod swapchain_data;
mod texture;

pub fn upload_texture(
    base: &Base,
    command_pool: vk::CommandPool,
    data: TextureData,
) -> Result<Texture, Box<dyn Error>> {
    upload_textures(base, command_pool, vec![data])?
        .pop()
        .ok_or_else(|| "Vulkan returned no uploaded texture".into())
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
    ) -> Result<TransitionImageLayoutDesc, Box<dyn Error>> {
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
            Err("Image layout transition not supported.".into())
        }
    }
}

// Fields drop in declaration order: the view is destroyed before the image.
struct DepthBufferingData {
    depth_image_view: ImageView,
    _depth_image: Image, // Held only for its Drop implementation.
}

pub struct Base {
    pub instance: Instance,
    pub surface_data: SurfaceData,
    pub device_data: DeviceData,
    pub present_queue: vk::Queue,
    pub swapchain_data: SwapchainData,
    swapchain_valid: bool,
    depth_buffering_data: Option<DepthBufferingData>,
}

impl Base {
    pub fn new(window: Arc<Window>) -> Result<Base, Box<dyn Error>> {
        let window_size = window.inner_size();
        if window_size.width == 0 || window_size.height == 0 {
            return Err("Cannot initialize Vulkan with a zero-sized window".into());
        }

        unsafe {
            let entry = Entry::linked();
            let app_info = vk::ApplicationInfo::default().api_version(vk::API_VERSION_1_4);

            let validation_layer_available = cfg!(debug_assertions)
                && capabilities::has_layer(
                    &entry.enumerate_instance_layer_properties()?,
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

            let mut extension_names =
                ash_window::enumerate_required_extensions(window.display_handle()?.as_raw())?
                    .to_vec();
            let available_extensions = entry.enumerate_instance_extension_properties(None)?;
            if capabilities::has_extension(&available_extensions, debug_utils::NAME) {
                extension_names.push(debug_utils::NAME.as_ptr());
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

            let create_info = vk::InstanceCreateInfo::default()
                .application_info(&app_info)
                .enabled_layer_names(&layers_names_raw)
                .enabled_extension_names(&extension_names)
                .flags(flags);

            let instance = entry.create_instance(&create_info, None)?;

            let surface_data = SurfaceData::new(&entry, &instance, &window)?;

            let SurfaceData {
                ref surface,
                ref surface_extension,
            } = surface_data;

            let extent = vk::Extent2D {
                height: window_size.height,
                width: window_size.width,
            };

            let device_data = DeviceData::new(&instance, *surface, surface_extension, extent)?;

            let DeviceData {
                ref device,
                ref physical_device,
                ref queue_family_index,
                ref surface_format_khr,
                surface_extent,
                ..
            } = device_data;

            let present_queue = device.get_device_queue(*queue_family_index, 0);

            let swapchain_data = SwapchainData::new(
                &instance,
                &device_data,
                physical_device,
                surface_extension,
                *surface,
                surface_extent,
                surface_format_khr,
            )?;

            Ok(Base {
                instance,
                surface_data,
                device_data,
                present_queue,
                swapchain_data,
                swapchain_valid: true,
                depth_buffering_data: None,
            })
        }
    }

    fn cleanup_depth_buffering(&mut self) {
        drop(self.depth_buffering_data.take());
    }

    // Recreate the depth buffering data for initial creation and after swapchain resize.
    pub fn enable_depth_buffering(
        &mut self,
        command_pool: vk::CommandPool,
    ) -> Result<(), Box<dyn Error>> {
        let extent = self.device_data.surface_extent;
        let depth_buffering_data = self.create_depth_image(command_pool, extent)?;
        self.depth_buffering_data = Some(depth_buffering_data);
        Ok(())
    }

    pub fn recreate_swapchain(
        &mut self,
        window_size: PhysicalSize<u32>,
        command_pool: vk::CommandPool,
    ) -> Result<bool, Box<dyn Error>> {
        unsafe {
            self.device_data.device.device_wait_idle()?;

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
                )?;

            let Some(surface_extent) =
                capabilities::select_surface_extent(&surface_capabilities, extent)
            else {
                return Ok(false);
            };

            let new_depth_buffering_data = self.create_depth_image(command_pool, surface_extent)?;

            self.cleanup_swapchain();

            let new_swapchain_data = SwapchainData::new(
                &self.instance,
                &self.device_data,
                &self.device_data.physical_device,
                &self.surface_data.surface_extension,
                self.surface_data.surface,
                surface_extent,
                &self.device_data.surface_format_khr,
            )?;

            self.swapchain_data = new_swapchain_data;
            self.swapchain_valid = true;
            self.device_data.surface_extent = surface_extent;
            self.depth_buffering_data = Some(new_depth_buffering_data);

            Ok(true)
        }
    }

    fn cleanup_swapchain(&mut self) {
        if !self.swapchain_valid {
            return;
        }

        unsafe {
            for &view in &self.swapchain_data.image_views {
                self.device_data.device.destroy_image_view(view, None)
            }
            self.swapchain_data
                .swapchain_extension
                .destroy_swapchain(self.swapchain_data.swapchain, None);
        }

        self.swapchain_valid = false;
        self.swapchain_data.swapchain = vk::SwapchainKHR::null();
        self.swapchain_data.images.clear();
        self.swapchain_data.image_views.clear();
    }

    // These arguments are distinct Vulkan handles used directly by the recording commands.
    #[allow(clippy::too_many_arguments)]
    pub fn record_command_buffer(
        &self,
        command_buffer: vk::CommandBuffer,
        image: vk::Image,
        image_view: vk::ImageView,
        graphics_pipeline: vk::Pipeline,
        pipeline_layout: vk::PipelineLayout,
        vertex_buffers: &[vk::Buffer],
        index_buffer: vk::Buffer,
        index_type: vk::IndexType,
        index_count: u32,
        descriptor_sets: &[vk::DescriptorSet],
        frame_index: u32,
    ) -> Result<(), Box<dyn Error>> {
        unsafe {
            let DeviceData {
                ref device,
                surface_extent,
                ..
            } = self.device_data;

            let command_buffer_begin_info =
                vk::CommandBufferBeginInfo::default().flags(vk::CommandBufferUsageFlags::empty());

            device.begin_command_buffer(command_buffer, &command_buffer_begin_info)?;
            device.cmd_bind_vertex_buffers(command_buffer, 0, vertex_buffers, &[0]);
            device.cmd_bind_index_buffer(command_buffer, index_buffer, 0, index_type);

            device.cmd_bind_pipeline(
                command_buffer,
                vk::PipelineBindPoint::GRAPHICS,
                graphics_pipeline,
            );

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

            device.cmd_begin_rendering(command_buffer, &rendering_info);
            device.cmd_bind_descriptor_sets(
                command_buffer,
                vk::PipelineBindPoint::GRAPHICS,
                pipeline_layout,
                0,
                &[descriptor_sets[frame_index as usize]],
                &[],
            );

            device.cmd_draw_indexed(command_buffer, index_count, 1, 0, 0, 0);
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

            device.end_command_buffer(command_buffer)?;

            Ok(())
        }
    }

    pub fn create_pipeline(
        &self,
        pipeline_desc: &PipelineDescriptor,
    ) -> Result<vk::Pipeline, Box<dyn Error>> {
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
                    return Err(Box::new(error));
                }
            };

            let pipeline = pipelines
                .into_iter()
                .next()
                .ok_or("Vulkan returned no graphics pipeline")?;
            Ok(pipeline)
        }
    }

    pub fn create_image(&self, image_descriptor: ImageDescriptor) -> Result<Image, Box<dyn Error>> {
        let allocator = self.device_data.allocator()?;
        Image::new(Arc::clone(allocator), image_descriptor)
    }

    pub fn create_and_populate_buffer<T>(
        &self,
        command_pool: vk::CommandPool,
        usage: vk::BufferUsageFlags,
        src: Vec<T>,
    ) -> Result<Buffer, Box<dyn Error>> {
        unsafe {
            let allocator = self.device_data.allocator()?;

            let buffer_size = (src.len() * size_of::<T>()) as u64;

            let mut staging_buffer = Buffer::new(
                Arc::clone(allocator),
                buffer_size,
                vk::BufferUsageFlags::TRANSFER_SRC,
                vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
            )?;

            let dst = staging_buffer.map_memory::<T>()?;

            std::ptr::copy_nonoverlapping(src.as_ptr(), dst.cast(), src.len());

            staging_buffer.unmap_memory();

            let buffer = Buffer::new(
                Arc::clone(allocator),
                buffer_size,
                vk::BufferUsageFlags::TRANSFER_DST | usage,
                vk::MemoryPropertyFlags::DEVICE_LOCAL,
            )?;

            self.copy_buffer(command_pool, &staging_buffer, &buffer, buffer_size)?;

            Ok(buffer)
        }
    }

    pub fn begin_single_time_commands(
        &self,
        command_pool: vk::CommandPool,
    ) -> VkResult<vk::CommandBuffer> {
        unsafe {
            let device = &self.device_data.device;

            let alloc_info = vk::CommandBufferAllocateInfo::default()
                .level(vk::CommandBufferLevel::PRIMARY)
                .command_pool(command_pool)
                .command_buffer_count(1);

            let command_buffer = device.allocate_command_buffers(&alloc_info)?[0];

            let begin_info = vk::CommandBufferBeginInfo::default()
                .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT);

            device.begin_command_buffer(command_buffer, &begin_info)?;

            Ok(command_buffer)
        }
    }

    pub fn end_single_time_commands(
        &self,
        command_pool: vk::CommandPool,
        command_buffer: vk::CommandBuffer,
    ) -> VkResult<()> {
        unsafe {
            let device = &self.device_data.device;
            device.end_command_buffer(command_buffer)?;

            let command_buffer_info =
                vk::CommandBufferSubmitInfo::default().command_buffer(command_buffer);
            let submit_info = vk::SubmitInfo2::default()
                .command_buffer_infos(std::slice::from_ref(&command_buffer_info));

            device.queue_submit2(self.present_queue, &[submit_info], vk::Fence::null())?;
            device.queue_wait_idle(self.present_queue)?;
            device.free_command_buffers(command_pool, std::slice::from_ref(&command_buffer));

            Ok(())
        }
    }

    pub fn copy_buffer(
        &self,
        command_pool: vk::CommandPool,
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
                command_buffer,
                src_buffer.buffer,
                dst_buffer.buffer,
                &[region],
            );

            self.end_single_time_commands(command_pool, command_buffer)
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
    ) -> Result<vk::Format, Box<dyn Error>> {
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
            bail!("Failed to find a supported format.");
        }
    }

    pub fn find_depth_format(&self) -> Result<vk::Format, Box<dyn Error>> {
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
        command_pool: vk::CommandPool,
        extent: vk::Extent2D,
    ) -> Result<DepthBufferingData, Box<dyn Error>> {
        let depth_format = self.find_depth_format()?;
        let depth_image = self.create_image(ImageDescriptor {
            extent: extent.into(),
            format: depth_format,
            tiling: vk::ImageTiling::OPTIMAL,
            properties: vk::MemoryPropertyFlags::DEVICE_LOCAL,
            usage: vk::ImageUsageFlags::DEPTH_STENCIL_ATTACHMENT,
        })?;

        let aspect_mask = if depth_format == vk::Format::D32_SFLOAT_S8_UINT
            || depth_format == vk::Format::D24_UNORM_S8_UINT
        {
            vk::ImageAspectFlags::DEPTH | vk::ImageAspectFlags::STENCIL
        } else {
            vk::ImageAspectFlags::DEPTH
        };
        let transition = TransitionImageLayoutDesc::from_layouts(
            vk::ImageLayout::UNDEFINED,
            vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL,
        )?;
        let command_buffer = self.begin_single_time_commands(command_pool)?;
        self.transition_image_layout(command_buffer, depth_image.image, aspect_mask, transition);
        self.end_single_time_commands(command_pool, command_buffer)?;

        let depth_image_view = ImageView::new(
            &self.device_data.device,
            depth_image.image,
            depth_format,
            aspect_mask,
        )?;

        Ok(DepthBufferingData {
            depth_image_view,
            _depth_image: depth_image,
        })
    }
}

impl Drop for Base {
    fn drop(&mut self) {
        unsafe {
            self.cleanup_depth_buffering();
            self.cleanup_swapchain();
            self.surface_data
                .surface_extension
                .destroy_surface(self.surface_data.surface, None);
            // All buffer and image owners must have been dropped before Base.
            // Taking the Option prevents DeviceData from dropping the Arc again.
            if let Some(allocator) = self.device_data.allocator.take() {
                debug_assert_eq!(Arc::strong_count(&allocator), 1);
                drop(allocator);
            }
            self.device_data.device.destroy_device(None);
            self.instance.destroy_instance(None);
        }
    }
}
