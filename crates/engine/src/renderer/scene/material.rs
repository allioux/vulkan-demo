use std::sync::Arc;

use ash::vk;

use crate::backend::objects::{DescriptorPool, DescriptorSetLayout, Sampler};
use crate::backend::{Base, Texture};
use crate::error::{RenderError, Result, VkResultExt};
use crate::scene::{AddressMode, Filter, MaterialDesc, SamplerDesc, ShaderProgramId, TextureId};

use super::frame_data::CameraBuffers;

pub(crate) struct GpuMaterial {
    program_id: ShaderProgramId,
    texture_id: TextureId,
    base_color_factor: [f32; 4],
    // One set per frame slot. Destroying the pool frees them. They reference the
    // sampler, the texture, and the shared camera buffers.
    descriptor_sets: Vec<vk::DescriptorSet>,
    _descriptor_pool: Arc<DescriptorPool>,
    // Descriptor sets can access their layout for their entire lifetime.
    _layout: Arc<DescriptorSetLayout>,
    _sampler: Arc<Sampler>,
}

impl GpuMaterial {
    pub(crate) fn new(
        base: &Base,
        desc: MaterialDesc,
        layout: &Arc<DescriptorSetLayout>,
        texture: &Texture,
        camera_buffers: &CameraBuffers,
    ) -> Result<Self> {
        let sampler = create_sampler(base, desc.sampler, texture.level_count())?;
        let (descriptor_pool, descriptor_sets) =
            create_descriptor_sets(base, layout, &sampler, texture, camera_buffers)?;
        Ok(Self {
            program_id: desc.program,
            texture_id: desc.base_color,
            base_color_factor: desc.base_color_factor,
            descriptor_sets,
            _descriptor_pool: descriptor_pool,
            _layout: Arc::clone(layout),
            _sampler: sampler,
        })
    }

    pub(crate) fn program_id(&self) -> ShaderProgramId {
        self.program_id
    }

    pub(crate) fn texture_id(&self) -> TextureId {
        self.texture_id
    }

    pub(crate) fn base_color_factor(&self) -> [f32; 4] {
        self.base_color_factor
    }

    pub(crate) fn descriptor_set(&self, frame_index: usize) -> vk::DescriptorSet {
        self.descriptor_sets[frame_index]
    }
}

fn create_sampler(base: &Base, sampler: SamplerDesc, level_count: u32) -> Result<Arc<Sampler>> {
    let properties = unsafe {
        base.instance
            .get_physical_device_properties(base.device_data.physical_device)
    };
    let (mipmap_mode, max_lod) =
        mipmap_settings(sampler.mipmap_filter, level_count, sampler.max_mip_level);
    let sampler_info = vk::SamplerCreateInfo::default()
        .mag_filter(filter(sampler.mag_filter))
        .min_filter(filter(sampler.min_filter))
        .address_mode_u(address_mode(sampler.address_mode))
        .address_mode_v(address_mode(sampler.address_mode))
        .address_mode_w(address_mode(sampler.address_mode))
        .anisotropy_enable(sampler.anisotropy)
        .max_anisotropy(properties.limits.max_sampler_anisotropy)
        .border_color(vk::BorderColor::INT_OPAQUE_BLACK)
        .unnormalized_coordinates(false)
        .compare_enable(false)
        .compare_op(vk::CompareOp::ALWAYS)
        .mipmap_mode(mipmap_mode)
        .mip_lod_bias(0.0)
        .min_lod(0.0)
        .max_lod(max_lod);

    Ok(Sampler::new(
        &base.device_data.device,
        unsafe { base.device_data.device.create_sampler(&sampler_info, None) }
            .map_vk(RenderError::CreateSampler)?,
    ))
}

fn create_descriptor_sets(
    base: &Base,
    layout: &Arc<DescriptorSetLayout>,
    sampler: &Sampler,
    texture: &Texture,
    camera_buffers: &CameraBuffers,
) -> Result<(Arc<DescriptorPool>, Vec<vk::DescriptorSet>)> {
    let device = &base.device_data.device;
    let set_count = camera_buffers.len();
    let pool_sizes = [
        vk::DescriptorType::UNIFORM_BUFFER,
        vk::DescriptorType::COMBINED_IMAGE_SAMPLER,
    ]
    .map(|ty| {
        vk::DescriptorPoolSize::default()
            .ty(ty)
            .descriptor_count(set_count as u32)
    });
    let pool_info = vk::DescriptorPoolCreateInfo::default()
        .pool_sizes(&pool_sizes)
        .max_sets(set_count as u32);
    let descriptor_pool = DescriptorPool::new(
        device,
        unsafe { device.create_descriptor_pool(&pool_info, None) }
            .map_vk(RenderError::CreateDescriptorPool)?,
    );

    let layouts = vec![layout.handle(); set_count];
    let allocate_info = vk::DescriptorSetAllocateInfo::default()
        .descriptor_pool(descriptor_pool.handle())
        .set_layouts(&layouts);
    let descriptor_sets = unsafe { device.allocate_descriptor_sets(&allocate_info) }
        .map_vk(RenderError::AllocateDescriptorSets)?;

    let image_info = vk::DescriptorImageInfo::default()
        .image_layout(texture.layout())
        .image_view(texture.view())
        .sampler(sampler.handle());
    for (frame_index, &descriptor_set) in descriptor_sets.iter().enumerate() {
        let buffer_info = camera_buffers.buffer_info(frame_index);
        let writes = [
            vk::WriteDescriptorSet::default()
                .dst_set(descriptor_set)
                .dst_binding(0)
                .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                .buffer_info(std::slice::from_ref(&buffer_info)),
            vk::WriteDescriptorSet::default()
                .dst_set(descriptor_set)
                .dst_binding(1)
                .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
                .image_info(std::slice::from_ref(&image_info)),
        ];
        unsafe { device.update_descriptor_sets(&writes, &[]) };
    }
    Ok((descriptor_pool, descriptor_sets))
}

fn mipmap_settings(
    filter: Option<Filter>,
    level_count: u32,
    max_mip_level: Option<u32>,
) -> (vk::SamplerMipmapMode, f32) {
    match filter {
        Some(filter) if level_count <= 1 => (mipmap_mode(filter), 0.25),
        Some(filter) => {
            let available = level_count - 1;
            let max_level = max_mip_level.map_or(available, |limit| limit.min(available));
            if max_level == 0 {
                (vk::SamplerMipmapMode::NEAREST, 0.25)
            } else {
                (mipmap_mode(filter), max_level as f32)
            }
        }
        // A positive max LOD keeps minification active. NEAREST mip selection
        // at 0.25 still uses only level zero, like a non-mipmapped GL filter.
        None => (vk::SamplerMipmapMode::NEAREST, 0.25),
    }
}

fn mipmap_mode(value: Filter) -> vk::SamplerMipmapMode {
    match value {
        Filter::Nearest => vk::SamplerMipmapMode::NEAREST,
        Filter::Linear => vk::SamplerMipmapMode::LINEAR,
    }
}

fn filter(value: Filter) -> vk::Filter {
    match value {
        Filter::Nearest => vk::Filter::NEAREST,
        Filter::Linear => vk::Filter::LINEAR,
    }
}

fn address_mode(value: AddressMode) -> vk::SamplerAddressMode {
    match value {
        AddressMode::Repeat => vk::SamplerAddressMode::REPEAT,
        AddressMode::ClampToEdge => vk::SamplerAddressMode::CLAMP_TO_EDGE,
    }
}

#[cfg(test)]
mod tests {
    use ash::vk;

    use super::{Filter, mipmap_settings};

    #[test]
    fn non_mipmapped_sampling_stays_on_the_base_level() {
        assert_eq!(
            mipmap_settings(None, 8, None),
            (vk::SamplerMipmapMode::NEAREST, 0.25)
        );
    }

    #[test]
    fn mipmapped_sampling_uses_the_available_chain() {
        assert_eq!(
            mipmap_settings(Some(Filter::Linear), 4, None),
            (vk::SamplerMipmapMode::LINEAR, 3.0)
        );
        assert_eq!(
            mipmap_settings(Some(Filter::Nearest), 4, None),
            (vk::SamplerMipmapMode::NEAREST, 3.0)
        );
    }

    #[test]
    fn single_level_textures_keep_minification_active() {
        assert_eq!(
            mipmap_settings(Some(Filter::Linear), 1, None),
            (vk::SamplerMipmapMode::LINEAR, 0.25)
        );
    }

    #[test]
    fn mip_level_cap_limits_atlas_sampling() {
        assert_eq!(
            mipmap_settings(Some(Filter::Linear), 13, Some(1)),
            (vk::SamplerMipmapMode::LINEAR, 1.0)
        );
        assert_eq!(
            mipmap_settings(Some(Filter::Linear), 13, Some(0)),
            (vk::SamplerMipmapMode::NEAREST, 0.25)
        );
        assert_eq!(
            mipmap_settings(Some(Filter::Linear), 2, Some(12)),
            (vk::SamplerMipmapMode::LINEAR, 1.0)
        );
    }
}
