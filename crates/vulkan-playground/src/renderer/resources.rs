use std::sync::Arc;

use ash::vk;

use super::frame::create_handles;
use crate::backend::vulkan::Base;
use crate::backend::vulkan::objects::{
    CommandBufferList, CommandPool, FenceList, SemaphoreList, ShaderModule,
};
use crate::error::{RenderError, Result, VkResultExt};

pub(crate) fn create_command_resources(
    base: &Base,
    in_flight_frames: u32,
) -> Result<(Arc<CommandPool>, CommandBufferList)> {
    let command_pool_info = vk::CommandPoolCreateInfo::default()
        .flags(vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER)
        .queue_family_index(base.device_data.queue_family_index);

    let command_pool = CommandPool::new(&base.device_data.device, unsafe {
        base.device_data
            .device
            .create_command_pool(&command_pool_info, None)
            .map_vk(RenderError::CreateCommandPool)?
    });

    let allocate_info = vk::CommandBufferAllocateInfo::default()
        .command_pool(command_pool.handle())
        .level(vk::CommandBufferLevel::PRIMARY)
        .command_buffer_count(in_flight_frames);

    let command_buffers = CommandBufferList::new(&base.device_data.device, &command_pool, unsafe {
        base.device_data
            .device
            .allocate_command_buffers(&allocate_info)
            .map_vk(RenderError::AllocateCommandBuffers)?
    });

    Ok((command_pool, command_buffers))
}

pub(crate) fn create_shader_module(base: &Base, code: Vec<u32>) -> Result<Arc<ShaderModule>> {
    let shader_info = vk::ShaderModuleCreateInfo::default().code(&code);
    let module = unsafe {
        base.device_data
            .device
            .create_shader_module(&shader_info, None)
            .map_vk(RenderError::CreateShaderModule)?
    };
    Ok(ShaderModule::new(&base.device_data.device, module))
}

pub(crate) fn create_render_finished_semaphores(base: &Base) -> Result<SemaphoreList> {
    let device = &base.device_data.device;
    let semaphore_info = vk::SemaphoreCreateInfo::default();
    let image_count = base.swapchain_data.images.len();
    let semaphores = SemaphoreList::new(device);

    create_handles(semaphores, image_count, || unsafe {
        device
            .create_semaphore(&semaphore_info, None)
            .map_vk(RenderError::CreateRenderFinishedSemaphore)
    })
}

pub(crate) fn create_frame_synchronization(
    base: &Base,
    in_flight_frames: u32,
) -> Result<(SemaphoreList, SemaphoreList, FenceList)> {
    let semaphore_info = vk::SemaphoreCreateInfo::default();
    let fence_info = vk::FenceCreateInfo::default().flags(vk::FenceCreateFlags::SIGNALED);

    let mut image_available_semaphores = SemaphoreList::new(&base.device_data.device);
    let mut in_flight_fences = FenceList::new(&base.device_data.device);

    for _ in 0..in_flight_frames {
        let semaphore = unsafe {
            base.device_data
                .device
                .create_semaphore(&semaphore_info, None)
                .map_vk(RenderError::CreateImageAvailableSemaphore)?
        };
        image_available_semaphores.push(semaphore);

        let fence = unsafe {
            base.device_data
                .device
                .create_fence(&fence_info, None)
                .map_vk(RenderError::CreateFence)?
        };
        in_flight_fences.push(fence);
    }

    let render_finished_semaphores = create_render_finished_semaphores(base)?;
    Ok((
        image_available_semaphores,
        render_finished_semaphores,
        in_flight_fences,
    ))
}
