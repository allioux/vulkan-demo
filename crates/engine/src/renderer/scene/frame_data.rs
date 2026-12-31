use std::sync::Arc;

use ash::vk;
use nalgebra_glm::Mat4;

use crate::backend::Base;
use crate::backend::buffer::{Buffer, MappedBuffer};
use crate::error::Result;
use crate::scene::Camera;

#[derive(Clone, Copy)]
#[repr(C)]
pub(crate) struct CameraUniform {
    pub(crate) view: Mat4,
    pub(crate) proj: Mat4,
}

impl CameraUniform {
    pub(crate) fn new(camera: &Camera, aspect_ratio: f32) -> Result<Self> {
        let (view, proj) = camera.matrices(aspect_ratio)?;
        Ok(Self { view, proj })
    }
}

#[derive(Clone, Copy)]
#[repr(C)]
pub(crate) struct ModelPushConstants {
    pub(crate) model: Mat4,
}

#[derive(Clone, Copy)]
#[repr(C)]
pub(crate) struct MaterialPushConstants {
    pub(crate) base_color: [f32; 4],
}

pub(crate) struct CameraBuffers {
    buffers: Vec<MappedBuffer<CameraUniform>>,
}

impl CameraBuffers {
    pub(crate) fn new(base: &Base, in_flight_frames: u32) -> Result<Self> {
        let allocator = Arc::clone(&base.device_data.allocator);
        let mut buffers = Vec::new();
        for _ in 0..in_flight_frames {
            let buffer = Buffer::new(
                Arc::clone(&allocator),
                size_of::<CameraUniform>() as u64,
                vk::BufferUsageFlags::UNIFORM_BUFFER,
                vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
            )?;
            buffers.push(MappedBuffer::new(buffer)?);
        }
        Ok(Self { buffers })
    }

    /// Returns the number of frame slots.
    pub(crate) fn len(&self) -> usize {
        self.buffers.len()
    }

    pub(crate) fn buffer_info(&self, frame_index: usize) -> vk::DescriptorBufferInfo {
        vk::DescriptorBufferInfo::default()
            .buffer(self.buffers[frame_index].handle())
            .offset(0)
            .range(size_of::<CameraUniform>() as u64)
    }

    pub(crate) fn update(&mut self, uniform: &CameraUniform, frame_index: usize) -> Result<()> {
        self.buffers[frame_index].copy_from_slice(std::slice::from_ref(uniform))
    }
}

#[cfg(test)]
mod tests {
    use std::mem::offset_of;

    use super::*;
    use crate::scene::BASE_COLOR_PUSH_CONSTANT_OFFSET;

    #[test]
    fn cpu_layouts_match_the_canonical_shader_contract() {
        assert_eq!(size_of::<ModelPushConstants>(), 64);
        assert_eq!(offset_of!(ModelPushConstants, model), 0);
        assert_eq!(size_of::<CameraUniform>(), 128);
        assert_eq!(offset_of!(CameraUniform, view), 0);
        assert_eq!(offset_of!(CameraUniform, proj), 64);
        assert_eq!(size_of::<MaterialPushConstants>(), 16);
        assert_eq!(offset_of!(MaterialPushConstants, base_color), 0);
        assert_eq!(BASE_COLOR_PUSH_CONSTANT_OFFSET as usize, 64);
        assert_eq!(
            BASE_COLOR_PUSH_CONSTANT_OFFSET as usize + size_of::<MaterialPushConstants>(),
            80
        );
    }
}
