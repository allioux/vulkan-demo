//! Draws user-interface triangles over the scene. It does not depend on a UI library.

use std::mem::offset_of;
use std::sync::Arc;

use ash::vk;

use crate::backend::buffer::{Buffer, MappedBuffer};
use crate::backend::objects::{
    CommandPool, DescriptorPool, DescriptorSetLayout, Pipeline, PipelineLayout, Sampler,
};
use crate::backend::{
    Base, Blend, PipelineDescriptor, Texture, UiCommand, UiPass, upload_textures,
};
use crate::error::{RenderError, Result, VkResultExt};
use crate::scene::{ResourceStore, TextureData, UiFrame, UiTextureId, UiVertex};

use super::resources::create_shader_module;
use super::retirement::RetirementQueue;

const VERTEX_SHADER: &[u8] = include_bytes!("../../shaders/ui.vert.spv");
const FRAGMENT_SHADER: &[u8] = include_bytes!("../../shaders/ui.frag.spv");

struct UiTexture {
    descriptor_set: vk::DescriptorSet,
    // Destroying the pool frees the set, which references the texture.
    _descriptor_pool: Arc<DescriptorPool>,
    _texture: Texture,
}

struct SizedBuffer<T> {
    // The allocation can be larger than the buffer that the GPU may read.
    size: u64,
    mapped: MappedBuffer<T>,
}

#[derive(Default)]
struct FrameBuffers {
    vertices: Option<SizedBuffer<UiVertex>>,
    indices: Option<SizedBuffer<u32>>,
}

pub(crate) struct UiRenderer {
    frame: UiFrame,
    // One entry per frame slot, written only while the slot is idle.
    buffers: Vec<FrameBuffers>,
    // Retired textures can still be used by frames in flight.
    retirements: RetirementQueue,
    textures: ResourceStore<UiTextureId, UiTexture>,
    pipeline: Pipeline,
    pipeline_layout: Arc<PipelineLayout>,
    sampler: Arc<Sampler>,
    descriptor_set_layout: Arc<DescriptorSetLayout>,
}

impl UiRenderer {
    pub(crate) fn new(base: &Base, in_flight_frames: u32) -> Result<Self> {
        let device = &base.device_data.device;
        let sampler_info = vk::SamplerCreateInfo::default()
            .mag_filter(vk::Filter::LINEAR)
            .min_filter(vk::Filter::LINEAR)
            .address_mode_u(vk::SamplerAddressMode::CLAMP_TO_EDGE)
            .address_mode_v(vk::SamplerAddressMode::CLAMP_TO_EDGE)
            // UI textures intentionally sample only their base level. The
            // positive max LOD keeps minification active without selecting level 1.
            .mipmap_mode(vk::SamplerMipmapMode::NEAREST)
            .min_lod(0.0)
            .max_lod(0.25);
        let sampler = Sampler::new(
            device,
            unsafe { device.create_sampler(&sampler_info, None) }
                .map_vk(RenderError::CreateSampler)?,
        );

        let binding = vk::DescriptorSetLayoutBinding::default()
            .binding(0)
            .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
            .descriptor_count(1)
            .stage_flags(vk::ShaderStageFlags::FRAGMENT);
        let set_layout_info =
            vk::DescriptorSetLayoutCreateInfo::default().bindings(std::slice::from_ref(&binding));
        let descriptor_set_layout = DescriptorSetLayout::new(
            device,
            unsafe { device.create_descriptor_set_layout(&set_layout_info, None) }
                .map_vk(RenderError::CreateDescriptorSetLayout)?,
        );

        let set_layouts = [descriptor_set_layout.handle()];
        let push_range = vk::PushConstantRange::default()
            .stage_flags(vk::ShaderStageFlags::VERTEX)
            .size(size_of::<[f32; 2]>() as u32);
        let layout_info = vk::PipelineLayoutCreateInfo::default()
            .set_layouts(&set_layouts)
            .push_constant_ranges(std::slice::from_ref(&push_range));
        let pipeline_layout = PipelineLayout::new(
            device,
            unsafe { device.create_pipeline_layout(&layout_info, None) }
                .map_vk(RenderError::CreatePipelineLayout)?,
        );

        Ok(Self {
            frame: UiFrame::default(),
            buffers: (0..in_flight_frames)
                .map(|_| FrameBuffers::default())
                .collect(),
            retirements: RetirementQueue::new(in_flight_frames),
            textures: ResourceStore::new(),
            pipeline: create_pipeline(base, &pipeline_layout)?,
            pipeline_layout,
            sampler,
            descriptor_set_layout,
        })
    }

    pub(crate) fn create_texture(
        &mut self,
        base: &Base,
        command_pool: &Arc<CommandPool>,
        data: TextureData,
    ) -> Result<UiTextureId> {
        validate_texture(base, &data)?;
        let texture = upload_textures(base, command_pool, vec![data])?
            .pop()
            .expect("one texture was uploaded");

        let device = &base.device_data.device;
        let pool_size = vk::DescriptorPoolSize::default()
            .ty(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
            .descriptor_count(1);
        let pool_info = vk::DescriptorPoolCreateInfo::default()
            .pool_sizes(std::slice::from_ref(&pool_size))
            .max_sets(1);
        let descriptor_pool = DescriptorPool::new(
            device,
            unsafe { device.create_descriptor_pool(&pool_info, None) }
                .map_vk(RenderError::CreateDescriptorPool)?,
        );
        let set_layouts = [self.descriptor_set_layout.handle()];
        let allocate_info = vk::DescriptorSetAllocateInfo::default()
            .descriptor_pool(descriptor_pool.handle())
            .set_layouts(&set_layouts);
        let descriptor_set = unsafe { device.allocate_descriptor_sets(&allocate_info) }
            .map_vk(RenderError::AllocateDescriptorSets)?[0];
        let image_info = vk::DescriptorImageInfo::default()
            .image_layout(texture.layout())
            .image_view(texture.view())
            .sampler(self.sampler.handle());
        let write = vk::WriteDescriptorSet::default()
            .dst_set(descriptor_set)
            .dst_binding(0)
            .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
            .image_info(std::slice::from_ref(&image_info));
        unsafe { device.update_descriptor_sets(std::slice::from_ref(&write), &[]) };

        Ok(self.textures.insert(UiTexture {
            descriptor_set,
            _descriptor_pool: descriptor_pool,
            _texture: texture,
        }))
    }

    pub(crate) fn destroy_texture(&mut self, id: UiTextureId) -> Result<()> {
        if self.textures.get(id).is_some() && self.frame.draws.iter().any(|draw| draw.texture == id)
        {
            return Err(RenderError::UiTextureStillReferenced(id));
        }
        let texture = self
            .textures
            .remove(id)
            .ok_or(RenderError::InvalidUiTextureId(id))?;
        self.retirements.retire(texture);
        Ok(())
    }

    pub(crate) fn reclaim_slot(&mut self, frame_index: usize) {
        self.retirements.reclaim_slot(frame_index);
    }

    /// Replaces the frame, or leaves the previous one in place if the new one is invalid.
    pub(crate) fn set_frame(&mut self, frame: UiFrame) -> Result<()> {
        validate_ranges(&frame)?;
        for draw in &frame.draws {
            if self.textures.get(draw.texture).is_none() {
                return Err(RenderError::InvalidUiTextureId(draw.texture));
            }
        }
        self.frame = frame;
        Ok(())
    }

    /// Writes the slot's buffers. The slot's previous submission must have completed.
    pub(crate) fn prepare(
        &mut self,
        base: &Base,
        frame_index: usize,
        extent: vk::Extent2D,
    ) -> Result<Option<UiPass>> {
        let commands: Vec<UiCommand> = self
            .frame
            .draws
            .iter()
            .filter(|draw| !draw.indices.is_empty())
            .filter_map(|draw| {
                let texture = self.textures.get(draw.texture)?;
                Some(UiCommand {
                    descriptor_set: texture.descriptor_set,
                    scissor: scissor(draw.clip, extent)?,
                    first_index: draw.indices.start,
                    index_count: draw.indices.end - draw.indices.start,
                })
            })
            .collect();
        if commands.is_empty() {
            return Ok(None);
        }
        let buffers = &mut self.buffers[frame_index];
        Ok(Some(UiPass {
            pipeline: self.pipeline.handle(),
            pipeline_layout: self.pipeline_layout.handle(),
            vertices: write_buffer(
                base,
                &mut buffers.vertices,
                &self.frame.vertices,
                vk::BufferUsageFlags::VERTEX_BUFFER,
            )?,
            indices: write_buffer(
                base,
                &mut buffers.indices,
                &self.frame.indices,
                vk::BufferUsageFlags::INDEX_BUFFER,
            )?,
            commands,
        }))
    }
}

fn validate_texture(base: &Base, data: &TextureData) -> Result<()> {
    let properties = unsafe {
        base.instance
            .get_physical_device_properties(base.device_data.physical_device)
    };
    data.validate()?;
    data.validate_device_limits(properties.limits.max_image_dimension2_d)
}

/// Rejects ranges and indices that would make the GPU read outside the buffers.
fn validate_ranges(frame: &UiFrame) -> Result<()> {
    let vertex_count = frame.vertices.len();
    if frame
        .indices
        .iter()
        .any(|&index| index as usize >= vertex_count)
    {
        return Err(RenderError::UiIndexOutOfBounds);
    }
    let index_count = frame.indices.len();
    if frame.draws.iter().any(|draw| {
        draw.indices.start > draw.indices.end || draw.indices.end as usize > index_count
    }) {
        return Err(RenderError::UiIndexOutOfBounds);
    }
    Ok(())
}

/// Returns the visible part of a clip rectangle, or `None` when nothing is visible.
fn scissor([left, top, right, bottom]: [f32; 4], extent: vk::Extent2D) -> Option<vk::Rect2D> {
    // Float-to-integer casts saturate, and turn NaN into zero.
    let clamp = |value: f32, limit: u32| (value.round() as u32).min(limit);
    let (left, right) = (clamp(left, extent.width), clamp(right, extent.width));
    let (top, bottom) = (clamp(top, extent.height), clamp(bottom, extent.height));
    (left < right && top < bottom).then(|| vk::Rect2D {
        offset: vk::Offset2D {
            x: left as i32,
            y: top as i32,
        },
        extent: vk::Extent2D {
            width: right - left,
            height: bottom - top,
        },
    })
}

/// Copies values into the slot's buffer, replacing it first when it is too small.
fn write_buffer<T: Copy>(
    base: &Base,
    buffer: &mut Option<SizedBuffer<T>>,
    values: &[T],
    usage: vk::BufferUsageFlags,
) -> Result<vk::Buffer> {
    let required = size_of_val(values) as u64;
    if buffer.as_ref().is_none_or(|buffer| buffer.size < required) {
        let size = required.next_power_of_two();
        *buffer = Some(SizedBuffer {
            size,
            mapped: MappedBuffer::new(Buffer::new(
                Arc::clone(&base.device_data.allocator),
                size,
                usage,
                vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
            )?)?,
        });
    }
    let mapped = &mut buffer.as_mut().expect("the buffer was just created").mapped;
    mapped.copy_from_slice(values)?;
    Ok(mapped.handle())
}

fn spirv_words(bytes: &[u8]) -> Vec<u32> {
    let words = bytes.as_chunks::<4>().0;
    words.iter().map(|word| u32::from_le_bytes(*word)).collect()
}

fn create_pipeline(base: &Base, layout: &Arc<PipelineLayout>) -> Result<Pipeline> {
    let vertex_module = create_shader_module(base, spirv_words(VERTEX_SHADER))?;
    let fragment_module = create_shader_module(base, spirv_words(FRAGMENT_SHADER))?;
    let stages = [
        vk::PipelineShaderStageCreateInfo::default()
            .stage(vk::ShaderStageFlags::VERTEX)
            .module(vertex_module.handle())
            .name(c"main"),
        vk::PipelineShaderStageCreateInfo::default()
            .stage(vk::ShaderStageFlags::FRAGMENT)
            .module(fragment_module.handle())
            .name(c"main"),
    ];
    let binding = vk::VertexInputBindingDescription::default().stride(size_of::<UiVertex>() as u32);
    let attribute = |location, format, offset: usize| {
        vk::VertexInputAttributeDescription::default()
            .location(location)
            .format(format)
            .offset(offset as u32)
    };
    let attributes = [
        attribute(0, vk::Format::R32G32_SFLOAT, offset_of!(UiVertex, position)),
        attribute(1, vk::Format::R32G32_SFLOAT, offset_of!(UiVertex, uv)),
        attribute(2, vk::Format::R8G8B8A8_UNORM, offset_of!(UiVertex, color)),
    ];
    let pipeline = base.create_pipeline(&PipelineDescriptor {
        pipeline_layout: layout.handle(),
        vertex_input_info: vk::PipelineVertexInputStateCreateInfo::default()
            .vertex_binding_descriptions(std::slice::from_ref(&binding))
            .vertex_attribute_descriptions(&attributes),
        shader_stages_info: &stages,
        depth_test: false,
        blend: Blend::PremultipliedAlpha,
    })?;
    Ok(Pipeline::new(&base.device_data.device, pipeline, layout))
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXTENT: vk::Extent2D = vk::Extent2D {
        width: 800,
        height: 600,
    };

    #[test]
    fn scissor_is_limited_to_the_image() {
        let rect = scissor([-10.0, 20.4, 900.0, 100.0], EXTENT).unwrap();
        assert_eq!((rect.offset.x, rect.offset.y), (0, 20));
        assert_eq!((rect.extent.width, rect.extent.height), (800, 80));
    }

    #[test]
    fn invisible_clip_rectangles_are_skipped() {
        assert!(scissor([10.0, 10.0, 10.0, 20.0], EXTENT).is_none());
        assert!(scissor([20.0, 10.0, 10.0, 20.0], EXTENT).is_none());
        assert!(scissor([900.0, 0.0, 1000.0, 20.0], EXTENT).is_none());
        assert!(scissor([f32::NAN; 4], EXTENT).is_none());
    }

    #[test]
    fn indices_must_stay_inside_the_vertices() {
        let vertex = UiVertex {
            position: [0.0; 2],
            uv: [0.0; 2],
            color: [255; 4],
        };
        let mut frame = UiFrame {
            vertices: vec![vertex; 3],
            indices: vec![0, 1, 2],
            draws: Vec::new(),
        };
        assert!(validate_ranges(&frame).is_ok());
        frame.indices[2] = 3;
        assert!(matches!(
            validate_ranges(&frame),
            Err(RenderError::UiIndexOutOfBounds)
        ));
    }

    #[test]
    #[ignore = "writes the compiled shaders into the source tree"]
    fn regenerate_ui_shaders() {
        let compiler = shaderc::Compiler::new().unwrap();
        let directory = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("shaders");
        for (name, kind) in [
            ("ui.vert", shaderc::ShaderKind::Vertex),
            ("ui.frag", shaderc::ShaderKind::Fragment),
        ] {
            let source = std::fs::read_to_string(directory.join(name)).unwrap();
            let binary = compiler
                .compile_into_spirv(&source, kind, name, "main", None)
                .unwrap();
            std::fs::write(directory.join(format!("{name}.spv")), binary.as_binary_u8()).unwrap();
        }
    }
}
