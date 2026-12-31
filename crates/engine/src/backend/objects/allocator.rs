use std::{ops::Deref, sync::Arc};

use super::Device;

pub struct Allocator {
    // Fields drop in declaration order: the allocator is destroyed before the device.
    allocator: vk_mem::Allocator,
    _device: Arc<Device>,
}

impl Allocator {
    pub fn new(allocator: vk_mem::Allocator, device: &Arc<Device>) -> Arc<Self> {
        Arc::new(Self {
            allocator,
            _device: Arc::clone(device),
        })
    }
}

impl Deref for Allocator {
    type Target = vk_mem::Allocator;

    fn deref(&self) -> &Self::Target {
        &self.allocator
    }
}
