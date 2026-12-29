use std::sync::Arc;

use ash::vk;
use vk_mem::Alloc;

use super::objects::Allocator;
use crate::error::{RenderError, Result, VkResultExt};

pub struct Buffer {
    allocator: Arc<Allocator>,
    pub buffer: vk::Buffer,
    pub allocation: vk_mem::Allocation,
    mapped: bool,
}

impl Buffer {
    pub fn new(
        allocator: Arc<Allocator>,
        size: vk::DeviceSize,
        usage: vk::BufferUsageFlags,
        properties: vk::MemoryPropertyFlags,
    ) -> Result<Buffer> {
        let buffer_info = vk::BufferCreateInfo::default()
            .size(size)
            .usage(usage)
            .sharing_mode(vk::SharingMode::EXCLUSIVE);

        let create_info = vk_mem::AllocationCreateInfo {
            required_flags: properties,
            ..Default::default()
        };

        let (buffer, allocation) = unsafe { allocator.create_buffer(&buffer_info, &create_info) }
            .map_vk(RenderError::CreateBuffer)?;

        Ok(Buffer {
            allocator,
            buffer,
            allocation,
            mapped: false,
        })
    }

    pub fn map_memory<T>(&mut self) -> Result<*mut T> {
        if self.mapped {
            return Err(RenderError::BufferAlreadyMapped);
        }

        let data_ptr = unsafe { self.allocator.map_memory(&mut self.allocation) }
            .map_vk(RenderError::MapBuffer)? as *mut T;
        self.mapped = true;
        Ok(data_ptr)
    }

    pub fn unmap_memory(&mut self) {
        if !self.mapped {
            return;
        }

        unsafe {
            self.allocator.unmap_memory(&mut self.allocation);
        }
        self.mapped = false;
    }
}

impl Drop for Buffer {
    fn drop(&mut self) {
        self.unmap_memory();
        unsafe {
            self.allocator
                .destroy_buffer(self.buffer, &mut self.allocation);
        }
    }
}
