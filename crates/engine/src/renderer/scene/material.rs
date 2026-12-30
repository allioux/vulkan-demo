use std::sync::Arc;

use ash::vk;

use crate::backend::{Base, objects::Sampler};
use crate::error::{RenderError, Result, VkResultExt};
use crate::scene::{AddressMode, Filter, SamplerDesc, ShaderProgramId, TextureId};

pub(crate) struct GpuMaterial {
    sampler: Arc<Sampler>,
    program_id: ShaderProgramId,
    texture_id: TextureId,
    base_color_factor: [f32; 4],
}

impl GpuMaterial {
    pub(crate) fn new(
        base: &Base,
        program_id: ShaderProgramId,
        texture_id: TextureId,
        base_color_factor: [f32; 4],
        sampler_desc: SamplerDesc,
    ) -> Result<Self> {
        let properties = unsafe {
            base.instance
                .get_physical_device_properties(base.device_data.physical_device)
        };
        let sampler_info = vk::SamplerCreateInfo::default()
            .mag_filter(filter(sampler_desc.mag_filter))
            .min_filter(filter(sampler_desc.min_filter))
            .address_mode_u(address_mode(sampler_desc.address_mode))
            .address_mode_v(address_mode(sampler_desc.address_mode))
            .address_mode_w(address_mode(sampler_desc.address_mode))
            .anisotropy_enable(sampler_desc.anisotropy)
            .max_anisotropy(properties.limits.max_sampler_anisotropy)
            .border_color(vk::BorderColor::INT_OPAQUE_BLACK)
            .unnormalized_coordinates(false)
            .compare_enable(false)
            .compare_op(vk::CompareOp::ALWAYS)
            .mipmap_mode(vk::SamplerMipmapMode::LINEAR)
            .mip_lod_bias(0.0)
            .min_lod(0.0)
            // A positive max LOD is required for minification filter selection.
            // The Vulkan spec suggests 0.25 for non-mipmapped GL filters.
            .max_lod(0.25);

        let sampler = Sampler::new(
            &base.device_data.device,
            unsafe { base.device_data.device.create_sampler(&sampler_info, None) }
                .map_vk(RenderError::CreateSampler)?,
        );
        Ok(Self {
            sampler,
            program_id,
            texture_id,
            base_color_factor,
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

    pub(crate) fn sampler_handle(&self) -> vk::Sampler {
        self.sampler.handle()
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
