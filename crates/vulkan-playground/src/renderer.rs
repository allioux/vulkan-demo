use std::{num::NonZeroU32, sync::Arc};

use ash::vk;
use winit::dpi::PhysicalSize;
use winit::window::Window;

use crate::backend::vulkan::objects::{CommandBufferList, CommandPool, FenceList, SemaphoreList};
use crate::backend::vulkan::{Base, wait_allows_cleanup};
use crate::error::{RenderError, Result, VkResultExt, VulkanError};
use crate::scene::{Camera, SceneDesc, ShaderSet, Transform};

pub(crate) mod frame;
pub(crate) mod resources;
pub(crate) mod scene;

pub use frame::FrameStatus;
use frame::{FrameState, complete_recreation, recreation_outcome};
use resources::{
    create_command_resources, create_frame_synchronization, create_render_finished_semaphores,
};
use scene::GpuScene;

/// Renderer-wide configuration and shader inputs.
#[derive(Debug)]
pub struct RendererConfig {
    pub frames_in_flight: NonZeroU32,
    pub shaders: ShaderSet,
}

impl RendererConfig {
    pub fn new(shaders: ShaderSet) -> Self {
        Self {
            frames_in_flight: NonZeroU32::new(2).expect("two is nonzero"),
            shaders,
        }
    }
}

/// Public rendering API backed by the private Vulkan implementation.
pub struct Renderer {
    // Fields drop in declaration order after the idle wait in Drop. Base is last so
    // every child resource releases its device and instance references first.
    command_buffers: CommandBufferList,
    scene: GpuScene,
    command_pool: Arc<CommandPool>,
    image_available_semaphores: SemaphoreList,
    render_finished_semaphores: SemaphoreList,
    in_flight_fences: FenceList,
    frame: FrameState,
    base: Base,
}

impl Renderer {
    pub fn new(
        window: Arc<Window>,
        config: RendererConfig,
        scene: SceneDesc,
    ) -> std::result::Result<Self, RenderError> {
        let RendererConfig {
            frames_in_flight,
            shaders,
        } = config;
        let in_flight_frames = frames_in_flight.get();
        shaders.validate()?;
        scene.validate()?;

        let window_size = window.inner_size();
        let mut base = Base::new(window)?;
        let (command_pool, command_buffers) = create_command_resources(&base, in_flight_frames)?;
        base.enable_depth_buffering(&command_pool)?;

        let scene = GpuScene::new(&base, &command_pool, shaders, scene, in_flight_frames)?;
        let (image_available_semaphores, render_finished_semaphores, in_flight_fences) =
            create_frame_synchronization(&base, in_flight_frames)?;

        Ok(Self {
            command_buffers,
            scene,
            command_pool,
            image_available_semaphores,
            render_finished_semaphores,
            in_flight_fences,
            frame: FrameState::new(window_size, in_flight_frames),
            base,
        })
    }

    pub fn render(
        &mut self,
        transform: &Transform,
        camera: &Camera,
    ) -> std::result::Result<FrameStatus, RenderError> {
        self.frame.ensure_usable()?;
        let Some(frame_index) = self.frame.frame_index() else {
            return Ok(FrameStatus::Suspended);
        };

        let extent = self.base.device_data.surface_extent;
        let uniform = GpuScene::uniform(
            transform,
            camera,
            extent.width as f32 / extent.height as f32,
        )?;

        let device = &self.base.device_data.device;
        unsafe {
            device
                .wait_for_fences(
                    std::slice::from_ref(&self.in_flight_fences[frame_index]),
                    true,
                    u64::MAX,
                )
                .map_vk(RenderError::WaitForFrameFence)?;

            device
                .reset_command_buffer(
                    self.command_buffers[frame_index],
                    vk::CommandBufferResetFlags::empty(),
                )
                .map_vk(RenderError::ResetCommandBuffer)?;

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
                    self.frame.begin_frame();

                    self.scene.record(
                        &self.base,
                        self.command_buffers[frame_index],
                        image_index as usize,
                        frame_index,
                    )?;
                    self.scene.update_uniform(&uniform, frame_index);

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

                    // Reset only once there is work to submit that will signal the fence.
                    device
                        .reset_fences(std::slice::from_ref(&self.in_flight_fences[frame_index]))
                        .map_vk(RenderError::ResetFences)?;

                    device
                        .queue_submit2(
                            self.base.present_queue,
                            &[submit_info],
                            self.in_flight_fences[frame_index],
                        )
                        .map_vk(RenderError::SubmitQueue)?;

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
                            self.frame.complete_frame();
                            if acquire_suboptimal || present_suboptimal {
                                return self.recreate_swapchain(self.frame.window_size);
                            }
                        }
                        Err(vk::Result::ERROR_OUT_OF_DATE_KHR | vk::Result::SUBOPTIMAL_KHR) => {
                            self.frame.complete_frame();
                            return self.recreate_swapchain(self.frame.window_size);
                        }
                        Err(err) => {
                            return Err(RenderError::PresentQueue(VulkanError::new(err)));
                        }
                    }
                }
                Err(vk::Result::ERROR_OUT_OF_DATE_KHR | vk::Result::SUBOPTIMAL_KHR) => {
                    return self.recreate_swapchain(self.frame.window_size);
                }
                Err(err) => {
                    return Err(RenderError::AcquireNextImage(VulkanError::new(err)));
                }
            }

            self.frame.advance();
            Ok(FrameStatus::Presented)
        }
    }

    fn recreate_swapchain(&mut self, window_size: PhysicalSize<u32>) -> Result<FrameStatus> {
        let result = recreation_outcome(self.try_recreate_swapchain(window_size));
        self.frame.finish_recreation(&result);
        result
    }

    fn try_recreate_swapchain(&mut self, window_size: PhysicalSize<u32>) -> Result<FrameStatus> {
        let result = self.recreate_swapchain_inner(window_size);
        complete_recreation(result, || self.base.invalidate_swapchain())
    }

    fn recreate_swapchain_inner(&mut self, window_size: PhysicalSize<u32>) -> Result<FrameStatus> {
        if !self
            .base
            .recreate_swapchain(window_size, &self.command_pool)?
        {
            return Ok(FrameStatus::Suspended);
        }

        let device = &self.base.device_data.device;
        unsafe {
            device
                .device_wait_idle()
                .map_vk(RenderError::RecreateDeviceWaitIdle)?;
        }

        let render_finished_semaphores = create_render_finished_semaphores(&self.base)?;
        self.render_finished_semaphores = render_finished_semaphores;

        Ok(FrameStatus::Recreated)
    }

    pub fn resize(
        &mut self,
        window_size: PhysicalSize<u32>,
    ) -> std::result::Result<FrameStatus, RenderError> {
        self.frame.ensure_usable()?;
        self.frame.window_size = window_size;
        if window_size.width == 0 || window_size.height == 0 {
            self.frame.is_suspended = true;
            return Ok(FrameStatus::Suspended);
        }
        self.recreate_swapchain(window_size)
    }
}

impl Drop for Renderer {
    fn drop(&mut self) {
        let wait_result = unsafe { self.base.device_data.device.device_wait_idle() };
        if !wait_allows_cleanup(&wait_result) {
            // Do not unwind fields while pending work may still reference them.
            std::process::abort();
        }
    }
}
