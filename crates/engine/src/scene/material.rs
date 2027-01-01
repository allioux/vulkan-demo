use super::{ShaderProgramId, TextureId};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Filter {
    Nearest,
    Linear,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AddressMode {
    Repeat,
    ClampToEdge,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SamplerDesc {
    pub min_filter: Filter,
    pub mag_filter: Filter,
    pub address_mode: AddressMode,
    pub anisotropy: bool,
    /// Filter used between mip levels, or `None` to sample only the base level.
    /// Has no effect unless the texture was uploaded with `generate_mipmaps: true`
    /// and has multiple levels.
    pub mipmap_filter: Option<Filter>,
    /// Highest mip level that may be sampled, or `None` for the texture's full chain.
    pub max_mip_level: Option<u32>,
}

impl Default for SamplerDesc {
    fn default() -> Self {
        Self {
            min_filter: Filter::Linear,
            mag_filter: Filter::Linear,
            address_mode: AddressMode::Repeat,
            anisotropy: true,
            mipmap_filter: None,
            max_mip_level: None,
        }
    }
}

#[derive(Debug)]
pub struct MaterialDesc {
    pub program: ShaderProgramId,
    pub base_color: TextureId,
    /// RGBA multiplier applied to the base-color texture.
    pub base_color_factor: [f32; 4],
    pub sampler: SamplerDesc,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_sampler_matches_the_existing_renderer() {
        assert_eq!(
            SamplerDesc::default(),
            SamplerDesc {
                min_filter: Filter::Linear,
                mag_filter: Filter::Linear,
                address_mode: AddressMode::Repeat,
                anisotropy: true,
                mipmap_filter: None,
                max_mip_level: None,
            }
        );
    }
}
