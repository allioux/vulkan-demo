use std::{ops::Deref, sync::Arc};

use super::Device;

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
