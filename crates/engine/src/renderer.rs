use std::{num::NonZeroU32, sync::Arc, time::Duration};

use ash::vk;
use winit::dpi::PhysicalSize;
use winit::window::Window;

use crate::backend::objects::{CommandBufferList, CommandPool, FenceList, SemaphoreList};
use crate::backend::{Base, wait_allows_cleanup};
use crate::error::{RenderError, Result, VkResultExt, VulkanError};
use crate::requirements::RendererRequirements;
use crate::scene::{
    Camera, MaterialDesc, MaterialId, MeshData, MeshId, ObjectDesc, ObjectId, Scene,
    ShaderInterface, ShaderProgramId, ShaderSet, TextureData, TextureId, Transform, UiFrame,
    UiTextureId,
};
use crate::validation::ValidationLog;

pub(crate) mod frame;
mod gpu_timer;
pub(crate) mod resources;
pub(crate) mod retirement;
pub(crate) mod scene;
mod ui;

pub use crate::backend::{DeviceInfo, InstanceInfo, MemoryUsage, VulkanVersion};
pub use frame::FrameStatus;
use frame::{
    FrameState, PresentAction, complete_recreation, is_fatal_recreation_error, present_action,
};
use gpu_timer::GpuTimer;
use resources::{
    create_command_resources, create_frame_synchronization, create_render_finished_semaphores,
};
use scene::{DrawCounts, GpuScene};
use ui::UiRenderer;

fn is_transient_reclaim_error(error: &RenderError) -> bool {
    // A poisoned renderer cannot be recovered by retrying reclamation.
    !matches!(error, RenderError::RendererFailed) && !is_fatal_recreation_error(error)
}

struct PreparedFrame {
    frame_index: usize,
    camera_uniform: scene::CameraUniform,
}

enum AcquiredFrame {
    Image { image_index: u32, suboptimal: bool },
    Status(FrameStatus),
}

/// Measurements of recent rendering work.
#[derive(Clone, Copy, Debug)]
pub struct RenderStats {
    /// GPU time between the start and the end of the latest measured frame. `None` before
    /// the first measurement, or without timestamp support.
    pub gpu_frame_time: Option<Duration>,
    /// `None` when the driver does not report memory budgets.
    pub memory: Option<MemoryUsage>,
    /// Draw calls of the latest recorded frame, without the user interface.
    pub draw_calls: usize,
    /// Triangles submitted in the latest recorded frame, without the user interface.
    pub triangles: usize,
    /// Size of the rendered image in pixels.
    pub width: u32,
    pub height: u32,
    /// Fixed sample count selected for the color and depth attachments.
    pub msaa_sample_count: u32,
}

/// Renderer-wide configuration.
#[derive(Debug)]
pub struct RendererConfig {
    pub frames_in_flight: NonZeroU32,
    /// Application-specific capabilities validated during initialization.
    pub requirements: RendererRequirements,
}

impl RendererConfig {
    pub fn new(requirements: RendererRequirements) -> Self {
        Self {
            frames_in_flight: NonZeroU32::new(2).expect("two is nonzero"),
            requirements,
        }
    }
}

/// Public rendering API backed by the private Vulkan implementation.
pub struct Renderer {
    // Fields drop in declaration order after the idle wait in Drop. Base is last so
    // every child resource releases its device and instance references first.
    command_buffers: CommandBufferList,
    scene: GpuScene,
    ui: UiRenderer,
    gpu_timer: Option<GpuTimer>,
    draw_counts: DrawCounts,
    command_pool: Arc<CommandPool>,
    image_available_semaphores: SemaphoreList,
    render_finished_semaphores: SemaphoreList,
    in_flight_fences: FenceList,
    frame: FrameState,
    base: Base,
}

impl Renderer {
    fn initialize(window: Arc<Window>, config: RendererConfig) -> Result<Self> {
        let RendererConfig {
            frames_in_flight,
            requirements,
        } = config;
        let in_flight_frames = frames_in_flight.get();

        let window_size = window.inner_size();
        let base = Base::new(window, &requirements)?;
        let (command_pool, command_buffers) = create_command_resources(&base, in_flight_frames)?;

        let scene = GpuScene::new(&base, in_flight_frames)?;
        let ui = UiRenderer::new(&base, in_flight_frames)?;
        let gpu_timer = GpuTimer::new(&base, in_flight_frames)?;
        let (image_available_semaphores, render_finished_semaphores, in_flight_fences) =
            create_frame_synchronization(&base, in_flight_frames)?;

        Ok(Self {
            command_buffers,
            scene,
            ui,
            gpu_timer,
            draw_counts: DrawCounts::default(),
            command_pool,
            image_available_semaphores,
            render_finished_semaphores,
            in_flight_fences,
            frame: FrameState::new(window_size, in_flight_frames),
            base,
        })
    }

    pub fn new(
        window: Arc<Window>,
        config: RendererConfig,
    ) -> std::result::Result<Self, RenderError> {
        Self::initialize(window, config)
    }

    /// Returns a shared log containing error-severity Vulkan debug messages.
    pub fn validation_log(&self) -> ValidationLog {
        self.base.instance.validation_log()
    }

    /// Returns information about the Vulkan instance and its enabled layers and extensions.
    pub fn instance_info(&self) -> &InstanceInfo {
        &self.base.instance_info
    }

    /// Returns information about the selected Vulkan physical device.
    pub fn device_info(&self) -> &DeviceInfo {
        &self.base.device_data.device_info
    }

    /// Returns the GPU time of the latest measured frame, without querying the driver.
    pub fn gpu_frame_time(&self) -> Option<Duration> {
        self.gpu_timer.as_ref().and_then(GpuTimer::latest)
    }

    /// Returns measurements of recent frames. Memory usage is queried from the driver.
    pub fn stats(&self) -> RenderStats {
        let device_data = &self.base.device_data;
        RenderStats {
            gpu_frame_time: self.gpu_frame_time(),
            memory: self.base.memory_usage(),
            draw_calls: self.draw_counts.draw_calls,
            triangles: self.draw_counts.triangles,
            width: device_data.surface_extent.width,
            height: device_data.surface_extent.height,
            msaa_sample_count: device_data.framebuffer_sample_count().as_raw(),
        }
    }

    /// Uploads a texture for user-interface triangles.
    pub fn create_ui_texture(&mut self, data: TextureData) -> Result<UiTextureId> {
        self.reclaim_completed_slots()?;
        self.ui.create_texture(&self.base, &self.command_pool, data)
    }

    /// Destroys a texture that the current [`UiFrame`] does not use. Frames in flight keep it
    /// alive until they complete.
    pub fn destroy_ui_texture(&mut self, id: UiTextureId) -> Result<()> {
        self.frame.ensure_usable()?;
        self.ui.destroy_texture(id)
    }

    /// Replaces the user interface drawn over every later frame.
    pub fn set_ui(&mut self, frame: UiFrame) -> Result<()> {
        self.ui.set_frame(frame)
    }

    fn reclaim_completed_slots(&mut self) -> Result<()> {
        self.frame.ensure_usable()?;
        let device = &self.base.device_data.device;
        let command_buffers = &self.command_buffers;
        let in_flight_fences = &self.in_flight_fences;
        let scene = &mut self.scene;
        let ui = &mut self.ui;
        retirement::reclaim_completed_slots(
            in_flight_fences.len(),
            |frame_index| {
                unsafe { device.get_fence_status(in_flight_fences[frame_index]) }
                    .map_vk(RenderError::GetFrameFenceStatus)
            },
            |frame_index| {
                unsafe {
                    device.reset_command_buffer(
                        command_buffers[frame_index],
                        vk::CommandBufferResetFlags::empty(),
                    )
                }
                .map_vk(RenderError::ResetCommandBuffer)
            },
            |frame_index| {
                scene.reclaim_slot(frame_index);
                ui.reclaim_slot(frame_index);
            },
        )
    }

    /// Leaves the queues intact on temporary errors, so a later call can retry.
    fn reclaim_if_possible(&mut self) -> Result<()> {
        match self.reclaim_completed_slots() {
            Err(error) if is_transient_reclaim_error(&error) => Ok(()),
            result => result,
        }
    }

    /// Creates a shared shader program using the selected interface contract.
    pub fn create_shader_program(
        &mut self,
        shaders: ShaderSet,
        interface: ShaderInterface,
    ) -> std::result::Result<ShaderProgramId, RenderError> {
        self.reclaim_completed_slots()?;
        self.scene
            .create_shader_program(&self.base, shaders, interface)
    }

    pub fn create_mesh(&mut self, data: MeshData) -> std::result::Result<MeshId, RenderError> {
        self.reclaim_completed_slots()?;
        self.scene.create_mesh(&self.base, &self.command_pool, data)
    }

    pub fn create_texture(
        &mut self,
        data: TextureData,
    ) -> std::result::Result<TextureId, RenderError> {
        self.create_textures(vec![data])?
            .pop()
            .ok_or(RenderError::NoUploadedTexture)
    }

    /// Uploads textures in one batch and returns their IDs in input order.
    /// Empty input returns an empty vector. All inputs are validated before upload,
    /// and no IDs from the batch are inserted if any upload fails.
    pub fn create_textures(
        &mut self,
        data: Vec<TextureData>,
    ) -> std::result::Result<Vec<TextureId>, RenderError> {
        self.reclaim_completed_slots()?;
        self.scene
            .create_textures(&self.base, &self.command_pool, data)
    }

    pub fn create_material(
        &mut self,
        desc: MaterialDesc,
    ) -> std::result::Result<MaterialId, RenderError> {
        self.reclaim_completed_slots()?;
        self.scene.create_material(&self.base, desc)
    }

    pub fn create_object(
        &mut self,
        desc: ObjectDesc,
    ) -> std::result::Result<ObjectId, RenderError> {
        self.frame.ensure_usable()?;
        self.scene.create_object(desc)
    }

    pub fn set_object_transform(
        &mut self,
        id: ObjectId,
        transform: Transform,
    ) -> std::result::Result<(), RenderError> {
        self.frame.ensure_usable()?;
        self.scene.set_object_transform(id, transform)
    }

    pub fn destroy_object(&mut self, id: ObjectId) -> std::result::Result<(), RenderError> {
        self.frame.ensure_usable()?;
        self.scene.destroy_object(id)
    }

    pub fn destroy_material(&mut self, id: MaterialId) -> std::result::Result<(), RenderError> {
        self.frame.ensure_usable()?;
        self.scene.destroy_material(id)
    }

    pub fn destroy_shader_program(
        &mut self,
        id: ShaderProgramId,
    ) -> std::result::Result<(), RenderError> {
        self.frame.ensure_usable()?;
        self.scene.destroy_shader_program(id)
    }

    pub fn destroy_texture(&mut self, id: TextureId) -> std::result::Result<(), RenderError> {
        self.frame.ensure_usable()?;
        self.scene.destroy_texture(id)
    }

    pub fn destroy_mesh(&mut self, id: MeshId) -> std::result::Result<(), RenderError> {
        self.frame.ensure_usable()?;
        self.scene.destroy_mesh(id)
    }

    /// Synchronizes CPU scene nodes with their GPU objects in scene order.
    ///
    /// Transform changes update existing objects in place, and removed nodes are destroyed
    /// immediately because objects own no GPU resources. Mesh and material assignments are fixed for a node's
    /// lifetime; remove and re-add a node to change them. Objects created directly with
    /// [`Renderer::create_object`] are not managed by this method. Direct objects keep their
    /// relative slot order, but their order relative to scene-bound objects is history-dependent
    /// when slots are reused; use one creation path consistently when mixed ordering matters.
    ///
    /// Only one CPU scene is tracked at a time. Synchronizing a different scene processes
    /// removals first, so old scene objects can be destroyed even if a later upsert fails. Dropping
    /// a [`Scene`] does not itself destroy its objects; synchronize an empty scene when desired.
    ///
    /// Removals are processed before upserts; upserts follow scene order. The first failed upsert
    /// stops later upserts. Completed changes are retained and a later call can retry, but a
    /// permanently invalid node must be removed before later nodes can make progress; re-add it
    /// with valid IDs if it is still needed.
    /// Transient reclamation errors are ignored so a suspended renderer can retry; fatal errors
    /// and an unusable renderer are still returned.
    pub fn sync_scene(&mut self, scene: &Scene) -> std::result::Result<(), RenderError> {
        // Reclaiming old slots is not a prerequisite for applying scene changes. Match the
        // suspended render path so temporary reclamation failures remain retryable.
        self.reclaim_if_possible()?;
        self.scene.sync_scene(scene)
    }

    pub fn render(&mut self, camera: &Camera) -> std::result::Result<FrameStatus, RenderError> {
        let result = self.render_frame(camera);
        self.frame.finish_operation(result)
    }

    fn render_frame(&mut self, camera: &Camera) -> Result<FrameStatus> {
        self.frame.ensure_usable()?;
        if let Some(error) = self.frame.retry_pending_error() {
            return Err(error);
        }
        if self.frame.is_suspended() {
            self.reclaim_if_possible()?;
            return Ok(FrameStatus::Suspended);
        }
        let prepared = self.prepare_frame(camera)?;
        let (image_index, acquire_suboptimal) = match self.acquire_frame(prepared.frame_index)? {
            AcquiredFrame::Image {
                image_index,
                suboptimal,
            } => (image_index, suboptimal),
            AcquiredFrame::Status(status) => return Ok(status),
        };

        self.record_frame(&prepared, image_index)?;
        self.submit_and_present(&prepared, image_index, acquire_suboptimal)
    }

    fn prepare_frame(&self, camera: &Camera) -> Result<PreparedFrame> {
        let extent = self.base.device_data.surface_extent;
        let camera_uniform = self
            .scene
            .camera_uniform(camera, extent.width as f32 / extent.height as f32)?;
        Ok(PreparedFrame {
            frame_index: self.frame.current_frame as usize,
            camera_uniform,
        })
    }

    fn acquire_frame(&mut self, frame_index: usize) -> Result<AcquiredFrame> {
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

            self.scene.reclaim_slot(frame_index);
            self.ui.reclaim_slot(frame_index);
            if let Some(timer) = &mut self.gpu_timer {
                timer.collect(&self.base, frame_index);
            }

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
                Ok((image_index, suboptimal)) => {
                    self.frame.begin_frame();
                    Ok(AcquiredFrame::Image {
                        image_index,
                        suboptimal,
                    })
                }
                Err(vk::Result::ERROR_OUT_OF_DATE_KHR) => self
                    .recreate_swapchain(self.frame.window_size)
                    .map(AcquiredFrame::Status),
                Err(err) => Err(RenderError::AcquireNextImage(VulkanError::new(err))),
            }
        }
    }

    fn record_frame(&mut self, prepared: &PreparedFrame, image_index: u32) -> Result<()> {
        let frame_index = prepared.frame_index;
        let extent = self.base.device_data.surface_extent;
        let ui = self.ui.prepare(&self.base, frame_index, extent)?;
        let timestamps = self
            .gpu_timer
            .as_mut()
            .map(|timer| timer.record(frame_index));
        self.draw_counts = self.scene.record_forward_pass(
            &self.base,
            self.command_buffers[frame_index],
            image_index as usize,
            frame_index,
            ui.as_ref(),
            timestamps.as_ref(),
        )?;
        self.scene
            .update_camera_uniform(&prepared.camera_uniform, prepared.frame_index)
    }

    fn submit_and_present(
        &mut self,
        prepared: &PreparedFrame,
        image_index: u32,
        acquire_suboptimal: bool,
    ) -> Result<FrameStatus> {
        let frame_index = prepared.frame_index;
        let device = &self.base.device_data.device;
        unsafe {
            let render_finished_semaphore = self.render_finished_semaphores[image_index as usize];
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

            match present_action(acquire_suboptimal, queue_present_result) {
                Ok(PresentAction::Presented) => {
                    self.frame.complete_presented();
                    Ok(FrameStatus::Presented)
                }
                Ok(PresentAction::Recreate) => {
                    self.frame.complete_frame();
                    self.recreate_swapchain(self.frame.window_size)
                }
                Err(err) => Err(RenderError::PresentQueue(VulkanError::new(err))),
            }
        }
    }

    fn recreate_swapchain(&mut self, window_size: PhysicalSize<u32>) -> Result<FrameStatus> {
        let result = self.try_recreate_swapchain(window_size);
        self.frame.finish_recreation(result)
    }

    fn try_recreate_swapchain(&mut self, window_size: PhysicalSize<u32>) -> Result<FrameStatus> {
        let result = self
            .reclaim_if_possible()
            .and_then(|()| self.recreate_swapchain_inner(window_size));
        complete_recreation(result, || self.base.invalidate_swapchain())
    }

    fn recreate_swapchain_inner(&mut self, window_size: PhysicalSize<u32>) -> Result<FrameStatus> {
        if !self.base.recreate_swapchain(window_size)? {
            return Ok(FrameStatus::Suspended);
        }

        // Recreation waited for the device, so the old semaphores are no longer in use.
        self.render_finished_semaphores = create_render_finished_semaphores(&self.base)?;

        Ok(FrameStatus::Recreated)
    }

    pub fn resize(
        &mut self,
        window_size: PhysicalSize<u32>,
    ) -> std::result::Result<FrameStatus, RenderError> {
        let result = self.resize_inner(window_size);
        self.frame.finish_operation(result)
    }

    fn resize_inner(&mut self, window_size: PhysicalSize<u32>) -> Result<FrameStatus> {
        self.frame.ensure_usable()?;
        self.frame.window_size = window_size;
        if window_size.width == 0 || window_size.height == 0 {
            self.frame.suspend();
            self.reclaim_if_possible()?;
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

#[cfg(test)]
mod tests {
    use ash::vk;

    use super::is_transient_reclaim_error;
    use crate::error::{RenderError, VulkanError};

    #[test]
    fn reclaim_retries_transient_errors_without_ignoring_renderer_poisoning() {
        for error in [
            RenderError::GetFrameFenceStatus(VulkanError::new(
                vk::Result::ERROR_OUT_OF_DEVICE_MEMORY,
            )),
            RenderError::ResetCommandBuffer(VulkanError::new(vk::Result::ERROR_OUT_OF_HOST_MEMORY)),
        ] {
            assert!(is_transient_reclaim_error(&error));
        }

        assert!(!is_transient_reclaim_error(&RenderError::RendererFailed));
        assert!(!is_transient_reclaim_error(
            &RenderError::GetFrameFenceStatus(VulkanError::new(vk::Result::ERROR_DEVICE_LOST),)
        ));
    }
}
