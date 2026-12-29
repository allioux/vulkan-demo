use std::{ops::Deref, sync::Arc};

use ash::vk;

use super::{DescriptorPool, DescriptorSetLayout, Device};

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
