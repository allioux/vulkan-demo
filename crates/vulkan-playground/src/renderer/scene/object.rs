use std::sync::Arc;

use ash::util::Align;
use ash::vk;

use crate::backend::vulkan::Base;
use crate::backend::vulkan::buffer::Buffer;
use crate::backend::vulkan::objects::{DescriptorPool, DescriptorSetLayout, DescriptorSetList};
use crate::error::{RenderError, Result, VkResultExt};
use crate::scene::{MeshId, ObjectDesc, Transform};

use super::UniformBufferObject;
use super::material::GpuMaterial;
use super::texture::GpuTexture;

pub(crate) struct GpuObject {
    mesh_id: MeshId,
    transform: Transform,
    // Descriptor sets reference the uniform buffers and material resources, so
    // they must be dropped first. Objects themselves drop before materials.
    descriptor_sets: DescriptorSetList,
    _uniform_buffers: Vec<Buffer>,
    uniform_buffers_mapped: Vec<Align<UniformBufferObject>>,
}

impl GpuObject {
    pub(crate) fn new(
        base: &Base,
        layout: &Arc<DescriptorSetLayout>,
        desc: ObjectDesc,
        material: &GpuMaterial,
        texture: &GpuTexture,
        in_flight_frames: u32,
    ) -> Result<Self> {
        let ObjectDesc {
            mesh: mesh_id,
            material: _,
            transform,
        } = desc;
        let allocator = Arc::clone(base.device_data.allocator()?);
        let buffer_size = size_of::<UniformBufferObject>() as u64;
        let mut uniform_buffers = vec![];
        let mut uniform_buffers_mapped: Vec<Align<UniformBufferObject>> = vec![];
        for _ in 0..in_flight_frames {
            let mut buffer = Buffer::new(
                Arc::clone(&allocator),
                buffer_size,
                vk::BufferUsageFlags::UNIFORM_BUFFER,
                vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
            )?;
            uniform_buffers_mapped.push(unsafe {
                Align::new(
                    buffer.map_memory()?,
                    align_of::<UniformBufferObject>() as u64,
                    allocator.get_allocation_info(&buffer.allocation).size,
                )
            });
            uniform_buffers.push(buffer);
        }

        let ubo_pool_size = vk::DescriptorPoolSize::default()
            .ty(vk::DescriptorType::UNIFORM_BUFFER)
            .descriptor_count(in_flight_frames);
        let sampler_pool_size = vk::DescriptorPoolSize::default()
            .ty(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
            .descriptor_count(in_flight_frames);
        let pool_sizes = [ubo_pool_size, sampler_pool_size];
        let pool_info = vk::DescriptorPoolCreateInfo::default()
            .flags(vk::DescriptorPoolCreateFlags::FREE_DESCRIPTOR_SET)
            .pool_sizes(&pool_sizes)
            .max_sets(in_flight_frames);
        let descriptor_pool = DescriptorPool::new(
            &base.device_data.device,
            unsafe {
                base.device_data
                    .device
                    .create_descriptor_pool(&pool_info, None)
            }
            .map_vk(RenderError::CreateDescriptorPool)?,
        );

        let layouts = vec![layout.handle(); in_flight_frames as usize];
        let descriptor_set_allocate_info = vk::DescriptorSetAllocateInfo::default()
            .descriptor_pool(descriptor_pool.handle())
            .set_layouts(&layouts);
        let descriptor_sets = DescriptorSetList::new(
            &base.device_data.device,
            &descriptor_pool,
            layout,
            unsafe {
                base.device_data
                    .device
                    .allocate_descriptor_sets(&descriptor_set_allocate_info)
            }
            .map_vk(RenderError::AllocateDescriptorSets)?,
        );

        for i in 0..in_flight_frames {
            let ubo_info = vk::DescriptorBufferInfo::default()
                .buffer(uniform_buffers[i as usize].buffer)
                .offset(0)
                .range(size_of::<UniformBufferObject>() as u64);
            let ubo_descriptor_write = vk::WriteDescriptorSet::default()
                .dst_set(descriptor_sets[i as usize])
                .dst_binding(0)
                .dst_array_element(0)
                .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                .descriptor_count(1)
                .buffer_info(std::slice::from_ref(&ubo_info));
            let image_info = vk::DescriptorImageInfo::default()
                .image_layout(texture.layout())
                .image_view(texture.view())
                .sampler(material.sampler_handle());
            let image_descriptor_write = vk::WriteDescriptorSet::default()
                .dst_set(descriptor_sets[i as usize])
                .dst_binding(1)
                .dst_array_element(0)
                .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
                .descriptor_count(1)
                .image_info(std::slice::from_ref(&image_info));
            let descriptor_writes = [ubo_descriptor_write, image_descriptor_write];
            unsafe {
                base.device_data
                    .device
                    .update_descriptor_sets(&descriptor_writes, &[]);
            }
        }

        Ok(Self {
            mesh_id,
            transform,
            descriptor_sets,
            _uniform_buffers: uniform_buffers,
            uniform_buffers_mapped,
        })
    }

    pub(crate) fn mesh_id(&self) -> MeshId {
        self.mesh_id
    }

    pub(crate) fn transform(&self) -> Transform {
        self.transform
    }

    pub(crate) fn set_transform(&mut self, transform: Transform) {
        self.transform = transform;
    }

    pub(crate) fn descriptor_set(&self, frame_index: usize) -> vk::DescriptorSet {
        self.descriptor_sets[frame_index]
    }

    pub(crate) fn update_uniform(&mut self, uniform: &UniformBufferObject, frame_index: usize) {
        self.uniform_buffers_mapped[frame_index].copy_from_slice(std::slice::from_ref(uniform));
    }
}
