use std::ops::Deref;
use std::sync::Arc;

use ash::vk;

pub struct Instance {
    instance: ash::Instance,
}

impl Instance {
    pub fn new(instance: ash::Instance) -> Arc<Self> {
        Arc::new(Self { instance })
    }
}

impl Deref for Instance {
    type Target = ash::Instance;

    fn deref(&self) -> &Self::Target {
        &self.instance
    }
}

impl Drop for Instance {
    fn drop(&mut self) {
        unsafe {
            self.instance.destroy_instance(None);
        }
    }
}

pub struct Device {
    device: ash::Device,
    _instance: Arc<Instance>,
}

impl Device {
    pub fn new(device: ash::Device, instance: &Arc<Instance>) -> Arc<Self> {
        Arc::new(Self {
            device,
            _instance: Arc::clone(instance),
        })
    }
}

impl Deref for Device {
    type Target = ash::Device;

    fn deref(&self) -> &Self::Target {
        &self.device
    }
}

impl Drop for Device {
    fn drop(&mut self) {
        unsafe {
            self.device.destroy_device(None);
        }
    }
}

pub struct Allocator {
    allocator: Option<vk_mem::Allocator>,
    _device: Arc<Device>,
}

impl Allocator {
    pub fn new(allocator: vk_mem::Allocator, device: &Arc<Device>) -> Arc<Self> {
        Arc::new(Self {
            allocator: Some(allocator),
            _device: Arc::clone(device),
        })
    }
}

impl Deref for Allocator {
    type Target = vk_mem::Allocator;

    fn deref(&self) -> &Self::Target {
        match &self.allocator {
            Some(allocator) => allocator,
            None => unreachable!("allocator accessed while its owner is being dropped"),
        }
    }
}

impl Drop for Allocator {
    fn drop(&mut self) {
        // Take the VMA allocator before the device field is dropped.
        drop(self.allocator.take());
    }
}

macro_rules! device_handle {
    ($name:ident, $handle_type:ty, $destroy:ident) => {
        pub struct $name {
            device: Arc<Device>,
            handle: $handle_type,
        }

        impl $name {
            pub fn new(device: &Arc<Device>, handle: $handle_type) -> Arc<Self> {
                Arc::new(Self {
                    device: Arc::clone(device),
                    handle,
                })
            }

            pub fn handle(&self) -> $handle_type {
                self.handle
            }
        }

        impl Drop for $name {
            fn drop(&mut self) {
                unsafe {
                    self.device.$destroy(self.handle, None);
                }
            }
        }
    };
}

device_handle!(ShaderModule, vk::ShaderModule, destroy_shader_module);
device_handle!(CommandPool, vk::CommandPool, destroy_command_pool);
device_handle!(Sampler, vk::Sampler, destroy_sampler);
device_handle!(DescriptorPool, vk::DescriptorPool, destroy_descriptor_pool);
device_handle!(
    DescriptorSetLayout,
    vk::DescriptorSetLayout,
    destroy_descriptor_set_layout
);
device_handle!(PipelineLayout, vk::PipelineLayout, destroy_pipeline_layout);

pub struct Pipeline {
    device: Arc<Device>,
    handle: vk::Pipeline,
    _layout: Arc<PipelineLayout>,
}

impl Pipeline {
    pub fn new(device: &Arc<Device>, handle: vk::Pipeline, layout: &Arc<PipelineLayout>) -> Self {
        Self {
            device: Arc::clone(device),
            handle,
            _layout: Arc::clone(layout),
        }
    }

    pub fn handle(&self) -> vk::Pipeline {
        self.handle
    }
}

impl Drop for Pipeline {
    fn drop(&mut self) {
        unsafe {
            self.device.destroy_pipeline(self.handle, None);
        }
    }
}

macro_rules! device_handle_list {
    ($name:ident, $handle_type:ty, $destroy:ident) => {
        pub struct $name {
            device: Arc<Device>,
            handles: Vec<$handle_type>,
        }

        impl $name {
            pub fn new(device: &Arc<Device>) -> Self {
                Self {
                    device: Arc::clone(device),
                    handles: Vec::new(),
                }
            }

            pub fn push(&mut self, handle: $handle_type) {
                self.handles.push(handle);
            }

            pub fn cleanup(&mut self) {
                while let Some(handle) = self.handles.pop() {
                    unsafe {
                        self.device.$destroy(handle, None);
                    }
                }
            }
        }

        impl Extend<$handle_type> for $name {
            fn extend<T: IntoIterator<Item = $handle_type>>(&mut self, iter: T) {
                for handle in iter {
                    self.push(handle);
                }
            }
        }

        impl Deref for $name {
            type Target = [$handle_type];

            fn deref(&self) -> &Self::Target {
                &self.handles
            }
        }

        impl Drop for $name {
            fn drop(&mut self) {
                self.cleanup();
            }
        }
    };
}

device_handle_list!(SemaphoreList, vk::Semaphore, destroy_semaphore);
device_handle_list!(FenceList, vk::Fence, destroy_fence);

pub struct CommandBufferList {
    device: Arc<Device>,
    command_pool: Arc<CommandPool>,
    handles: Vec<vk::CommandBuffer>,
}

impl CommandBufferList {
    pub fn new(
        device: &Arc<Device>,
        command_pool: &Arc<CommandPool>,
        handles: Vec<vk::CommandBuffer>,
    ) -> Self {
        Self {
            device: Arc::clone(device),
            command_pool: Arc::clone(command_pool),
            handles,
        }
    }

    pub fn cleanup(&mut self) {
        if self.handles.is_empty() {
            return;
        }

        unsafe {
            self.device
                .free_command_buffers(self.command_pool.handle(), &self.handles);
        }
        self.handles.clear();
    }
}

impl Deref for CommandBufferList {
    type Target = [vk::CommandBuffer];

    fn deref(&self) -> &Self::Target {
        &self.handles
    }
}

impl Drop for CommandBufferList {
    fn drop(&mut self) {
        self.cleanup();
    }
}

pub struct DescriptorSetList {
    device: Arc<Device>,
    descriptor_pool: Arc<DescriptorPool>,
    // Descriptor sets can access their layout allocation input for their entire lifetime.
    _layout: Arc<DescriptorSetLayout>,
    handles: Vec<vk::DescriptorSet>,
}

impl DescriptorSetList {
    pub fn new(
        device: &Arc<Device>,
        descriptor_pool: &Arc<DescriptorPool>,
        layout: &Arc<DescriptorSetLayout>,
        handles: Vec<vk::DescriptorSet>,
    ) -> Self {
        Self {
            device: Arc::clone(device),
            descriptor_pool: Arc::clone(descriptor_pool),
            _layout: Arc::clone(layout),
            handles,
        }
    }

    fn cleanup(&mut self) -> ash::VkResult<()> {
        if self.handles.is_empty() {
            return Ok(());
        }

        let result = unsafe {
            self.device
                .free_descriptor_sets(self.descriptor_pool.handle(), &self.handles)
        };
        // The specification invalidates the sets after this call, even on error.
        self.handles.clear();
        result
    }
}

impl Deref for DescriptorSetList {
    type Target = [vk::DescriptorSet];

    fn deref(&self) -> &Self::Target {
        &self.handles
    }
}

impl Drop for DescriptorSetList {
    fn drop(&mut self) {
        if let Err(error) = self.cleanup() {
            eprintln!("Failed to free descriptor sets: {error}");
        }
    }
}
