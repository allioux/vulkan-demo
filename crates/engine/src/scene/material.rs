use crate::error::{RenderError, Result};

use super::{ShaderInterface, ShaderProgramId, TextureId};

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

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LightmapDesc {
    pub texture: TextureId,
    pub sampler: SamplerDesc,
    /// Linear multiplier used to decode the lightmap's stored RGB values.
    pub scale: f32,
}

#[derive(Debug)]
pub struct MaterialDesc {
    pub program: ShaderProgramId,
    pub base_color: TextureId,
    /// RGBA multiplier applied to the base-color texture.
    pub base_color_factor: [f32; 4],
    pub sampler: SamplerDesc,
    pub lightmap: Option<LightmapDesc>,
}

impl MaterialDesc {
    pub(crate) fn validate_interface(&self, actual: ShaderInterface) -> Result<()> {
        let expected = if self.lightmap.is_some() {
            ShaderInterface::LightmappedMaterial
        } else {
            ShaderInterface::TexturedMaterial
        };
        if actual != expected {
            return Err(RenderError::MaterialProgramInterfaceMismatch {
                program: self.program,
                expected,
                actual,
            });
        }
        Ok(())
    }

    /// Validates lightmap data and returns the fragment multiplier without allocating GPU resources.
    pub(crate) fn validated_base_color_factor(&self) -> Result<[f32; 4]> {
        let mut factor = self.base_color_factor;
        let Some(lightmap) = self.lightmap else {
            return Ok(factor);
        };
        if !lightmap.scale.is_finite() || lightmap.scale <= 0.0 {
            return Err(RenderError::InvalidLightmapScale(lightmap.scale));
        }
        for component in &mut factor[..3] {
            *component *= lightmap.scale;
        }
        if factor[..3].iter().any(|component| !component.is_finite()) {
            return Err(RenderError::NonFiniteMaterialColorFactor(factor));
        }
        Ok(factor)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::ResourceId;

    fn lightmap(scale: f32) -> LightmapDesc {
        LightmapDesc {
            texture: TextureId::from_parts(1, 0, 1),
            sampler: SamplerDesc::default(),
            scale,
        }
    }

    fn material(lightmap: Option<LightmapDesc>) -> MaterialDesc {
        MaterialDesc {
            program: ShaderProgramId::from_parts(0, 0, 1),
            base_color: TextureId::from_parts(0, 0, 1),
            base_color_factor: [0.5, 0.25, 0.125, 0.75],
            sampler: SamplerDesc::default(),
            lightmap,
        }
    }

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

    #[test]
    fn material_without_a_lightmap_preserves_its_factor() {
        assert_eq!(
            material(None).validated_base_color_factor().unwrap(),
            [0.5, 0.25, 0.125, 0.75]
        );
    }

    #[test]
    fn lightmap_scale_folds_into_rgb_only() {
        assert_eq!(
            material(Some(lightmap(2.0)))
                .validated_base_color_factor()
                .unwrap(),
            [1.0, 0.5, 0.25, 0.75]
        );
    }

    #[test]
    fn rejects_invalid_lightmap_scales() {
        for scale in [0.0, -1.0, f32::NAN, f32::INFINITY] {
            assert!(matches!(
                material(Some(lightmap(scale))).validated_base_color_factor(),
                Err(RenderError::InvalidLightmapScale(_))
            ));
        }
    }

    #[test]
    fn rejects_non_finite_scaled_rgb() {
        let mut desc = material(Some(lightmap(2.0)));
        desc.base_color_factor = [f32::MAX, 0.0, 0.0, 1.0];
        assert!(matches!(
            desc.validated_base_color_factor(),
            Err(RenderError::NonFiniteMaterialColorFactor(_))
        ));

        desc.base_color_factor = [f32::NAN, 0.0, 0.0, 1.0];
        assert!(matches!(
            desc.validated_base_color_factor(),
            Err(RenderError::NonFiniteMaterialColorFactor(_))
        ));
    }

    #[test]
    fn material_lightmap_option_must_match_the_program_interface() {
        assert!(
            material(None)
                .validate_interface(ShaderInterface::TexturedMaterial)
                .is_ok()
        );
        assert!(
            material(Some(lightmap(1.0)))
                .validate_interface(ShaderInterface::LightmappedMaterial)
                .is_ok()
        );

        assert!(matches!(
            material(None).validate_interface(ShaderInterface::LightmappedMaterial),
            Err(RenderError::MaterialProgramInterfaceMismatch {
                expected: ShaderInterface::TexturedMaterial,
                actual: ShaderInterface::LightmappedMaterial,
                ..
            })
        ));
        assert!(matches!(
            material(Some(lightmap(1.0))).validate_interface(ShaderInterface::TexturedMaterial),
            Err(RenderError::MaterialProgramInterfaceMismatch {
                expected: ShaderInterface::LightmappedMaterial,
                actual: ShaderInterface::TexturedMaterial,
                ..
            })
        ));
    }
}
