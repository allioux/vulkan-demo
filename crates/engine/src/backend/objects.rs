use std::{ops::Deref, sync::Arc};

use ash::vk;

#[macro_use]
mod macros;

mod allocator;
mod command_buffer_list;
mod descriptor_set_list;
mod device;
mod instance;
mod pipeline;

pub use allocator::Allocator;
pub use command_buffer_list::CommandBufferList;
pub use descriptor_set_list::DescriptorSetList;
pub use device::Device;
pub use instance::Instance;
pub use pipeline::Pipeline;

device_handle!(CommandPool, vk::CommandPool, destroy_command_pool);
device_handle!(DescriptorPool, vk::DescriptorPool, destroy_descriptor_pool);
device_handle!(
    DescriptorSetLayout,
    vk::DescriptorSetLayout,
    destroy_descriptor_set_layout
);
device_handle!(PipelineLayout, vk::PipelineLayout, destroy_pipeline_layout);
device_handle!(Sampler, vk::Sampler, destroy_sampler);
device_handle!(ShaderModule, vk::ShaderModule, destroy_shader_module);

device_handle_list!(FenceList, vk::Fence, destroy_fence);
device_handle_list!(SemaphoreList, vk::Semaphore, destroy_semaphore);
