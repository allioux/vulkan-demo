use std::ffi::CStr;

use ash::vk;

use crate::error::{RenderError, Result};
use crate::requirements::TextureRequirement;
use crate::scene::TextureFormat;

pub(crate) fn vulkan_format(format: TextureFormat) -> vk::Format {
    match format {
        TextureFormat::Rgba8Unorm => vk::Format::R8G8B8A8_UNORM,
        TextureFormat::Rgba8Srgb => vk::Format::R8G8B8A8_SRGB,
        TextureFormat::Bgra8Unorm => vk::Format::B8G8R8A8_UNORM,
        TextureFormat::Bgra8Srgb => vk::Format::B8G8R8A8_SRGB,
    }
}

const DEPTH_FORMAT_CANDIDATES: [vk::Format; 3] = [
    vk::Format::D32_SFLOAT,
    vk::Format::D32_SFLOAT_S8_UINT,
    vk::Format::D24_UNORM_S8_UINT,
];

const SAMPLE_COUNT_PREFERENCE: [vk::SampleCountFlags; 7] = [
    vk::SampleCountFlags::TYPE_64,
    vk::SampleCountFlags::TYPE_32,
    vk::SampleCountFlags::TYPE_16,
    vk::SampleCountFlags::TYPE_8,
    vk::SampleCountFlags::TYPE_4,
    vk::SampleCountFlags::TYPE_2,
    vk::SampleCountFlags::TYPE_1,
];

/// Selects the highest count supported by both exact attachment configurations.
pub(crate) fn highest_common_sample_count(
    color: vk::SampleCountFlags,
    depth: vk::SampleCountFlags,
) -> Option<vk::SampleCountFlags> {
    let common = color & depth;
    SAMPLE_COUNT_PREFERENCE
        .into_iter()
        .find(|count| common.contains(*count))
}

pub(crate) fn find_depth_format(
    mut query: impl FnMut(vk::Format) -> vk::FormatFeatureFlags2,
) -> Option<vk::Format> {
    DEPTH_FORMAT_CANDIDATES
        .into_iter()
        .find(|&format| query(format).contains(vk::FormatFeatureFlags2::DEPTH_STENCIL_ATTACHMENT))
}

/// Validates device support for a texture requirement without accessing Vulkan.
pub(crate) fn validate_texture_features(
    format: vk::Format,
    optimal_features: vk::FormatFeatureFlags2,
    generate_mipmaps: bool,
) -> Result<()> {
    let upload_and_sampling = vk::FormatFeatureFlags2::TRANSFER_DST
        | vk::FormatFeatureFlags2::SAMPLED_IMAGE
        | vk::FormatFeatureFlags2::SAMPLED_IMAGE_FILTER_LINEAR;
    if !optimal_features.contains(upload_and_sampling) {
        return Err(RenderError::TextureFormatUnsupported(format));
    }

    if generate_mipmaps {
        let mipmap_generation = vk::FormatFeatureFlags2::TRANSFER_SRC
            | vk::FormatFeatureFlags2::BLIT_SRC
            | vk::FormatFeatureFlags2::BLIT_DST;
        if !optimal_features.contains(mipmap_generation) {
            return Err(RenderError::MipmapGenerationUnsupported(format));
        }
    }

    Ok(())
}

/// Checks the application's declaration after initialization validated support.
pub(crate) fn validate_texture_declaration(
    requirement: TextureRequirement,
    declared_mipmaps: Option<bool>,
) -> Result<()> {
    let Some(declared_mipmaps) = declared_mipmaps else {
        return Err(RenderError::TextureRequirementNotDeclared(requirement));
    };
    if requirement.mipmapped() && !declared_mipmaps {
        return Err(RenderError::TextureRequirementNotDeclared(requirement));
    }
    Ok(())
}

pub fn api_version_at_least(actual: u32, required: u32) -> bool {
    (vk::api_version_major(actual), vk::api_version_minor(actual))
        >= (
            vk::api_version_major(required),
            vk::api_version_minor(required),
        )
}

pub fn has_extension(properties: &[vk::ExtensionProperties], name: &CStr) -> bool {
    properties.iter().any(|property| {
        property
            .extension_name_as_c_str()
            .is_ok_and(|candidate| candidate == name)
    })
}

pub fn has_layer(properties: &[vk::LayerProperties], name: &CStr) -> bool {
    properties.iter().any(|property| {
        property
            .layer_name_as_c_str()
            .is_ok_and(|candidate| candidate == name)
    })
}

pub fn select_surface_extent(
    capabilities: &vk::SurfaceCapabilitiesKHR,
    window_extent: vk::Extent2D,
) -> Option<vk::Extent2D> {
    if window_extent.width == 0 || window_extent.height == 0 {
        return None;
    }

    let extent = if capabilities.current_extent.width != u32::MAX {
        capabilities.current_extent
    } else {
        vk::Extent2D {
            width: window_extent.width.clamp(
                capabilities.min_image_extent.width,
                capabilities.max_image_extent.width,
            ),
            height: window_extent.height.clamp(
                capabilities.min_image_extent.height,
                capabilities.max_image_extent.height,
            ),
        }
    };

    (extent.width != 0 && extent.height != 0).then_some(extent)
}

#[cfg(test)]
mod tests {
    use super::{
        api_version_at_least, find_depth_format, highest_common_sample_count,
        select_surface_extent, validate_texture_declaration, validate_texture_features,
    };
    use ash::vk;

    use crate::error::RenderError;
    use crate::requirements::TextureRequirement;
    use crate::scene::TextureFormat;

    fn extent(width: u32, height: u32) -> vk::Extent2D {
        vk::Extent2D { width, height }
    }

    fn capabilities(
        current: vk::Extent2D,
        min: vk::Extent2D,
        max: vk::Extent2D,
    ) -> vk::SurfaceCapabilitiesKHR {
        vk::SurfaceCapabilitiesKHR {
            current_extent: current,
            min_image_extent: min,
            max_image_extent: max,
            ..Default::default()
        }
    }

    #[test]
    fn compares_api_versions_by_major_and_minor() {
        assert!(api_version_at_least(
            vk::API_VERSION_1_4,
            vk::API_VERSION_1_4
        ));
        assert!(api_version_at_least(
            vk::make_api_version(0, 1, 4, 312),
            vk::API_VERSION_1_4
        ));
        assert!(api_version_at_least(
            vk::make_api_version(0, 2, 0, 0),
            vk::API_VERSION_1_4
        ));
        assert!(!api_version_at_least(
            vk::API_VERSION_1_3,
            vk::API_VERSION_1_4
        ));
    }

    #[test]
    fn uses_a_fixed_surface_extent() {
        let capabilities = capabilities(extent(800, 600), extent(320, 240), extent(1920, 1080));
        assert_eq!(
            select_surface_extent(&capabilities, extent(1024, 768)),
            Some(extent(800, 600))
        );
    }

    #[test]
    fn clamps_a_variable_surface_extent() {
        let capabilities = capabilities(
            extent(u32::MAX, u32::MAX),
            extent(320, 240),
            extent(1920, 1080),
        );
        assert_eq!(
            select_surface_extent(&capabilities, extent(1024, 768)),
            Some(extent(1024, 768))
        );
        assert_eq!(
            select_surface_extent(&capabilities, extent(100, 50)),
            Some(extent(320, 240))
        );
        assert_eq!(
            select_surface_extent(&capabilities, extent(5000, 4000)),
            Some(extent(1920, 1080))
        );
    }

    #[test]
    fn rejects_zero_window_dimensions() {
        let capabilities = capabilities(
            extent(u32::MAX, u32::MAX),
            extent(320, 240),
            extent(1920, 1080),
        );
        assert_eq!(select_surface_extent(&capabilities, extent(0, 768)), None);
        assert_eq!(select_surface_extent(&capabilities, extent(1024, 0)), None);
    }

    #[test]
    fn rejects_a_zero_fixed_surface_extent() {
        let capabilities = capabilities(extent(0, 0), extent(320, 240), extent(1920, 1080));
        assert_eq!(
            select_surface_extent(&capabilities, extent(1024, 768)),
            None
        );
    }

    #[test]
    fn sample_count_selection_uses_the_highest_common_bit() {
        let color = vk::SampleCountFlags::TYPE_1
            | vk::SampleCountFlags::TYPE_2
            | vk::SampleCountFlags::TYPE_4
            | vk::SampleCountFlags::TYPE_8;
        let depth = vk::SampleCountFlags::TYPE_1
            | vk::SampleCountFlags::TYPE_4
            | vk::SampleCountFlags::TYPE_16;

        assert_eq!(
            highest_common_sample_count(color, depth),
            Some(vk::SampleCountFlags::TYPE_4)
        );
        assert_eq!(
            highest_common_sample_count(color, vk::SampleCountFlags::TYPE_1),
            Some(vk::SampleCountFlags::TYPE_1)
        );
    }

    #[test]
    fn sample_count_selection_rejects_empty_or_disjoint_masks() {
        assert_eq!(
            highest_common_sample_count(
                vk::SampleCountFlags::empty(),
                vk::SampleCountFlags::TYPE_4
            ),
            None
        );
        assert_eq!(
            highest_common_sample_count(vk::SampleCountFlags::TYPE_2, vk::SampleCountFlags::TYPE_4),
            None
        );
    }

    #[test]
    fn depth_selection_preserves_preference_and_short_circuits() {
        let mut queries = Vec::new();
        let selected = find_depth_format(|format| {
            queries.push(format);
            if format == vk::Format::D32_SFLOAT_S8_UINT {
                vk::FormatFeatureFlags2::DEPTH_STENCIL_ATTACHMENT
            } else {
                vk::FormatFeatureFlags2::empty()
            }
        });

        assert_eq!(selected, Some(vk::Format::D32_SFLOAT_S8_UINT));
        assert_eq!(
            queries,
            vec![vk::Format::D32_SFLOAT, vk::Format::D32_SFLOAT_S8_UINT]
        );

        let mut queries = Vec::new();
        let selected = find_depth_format(|format| {
            queries.push(format);
            vk::FormatFeatureFlags2::DEPTH_STENCIL_ATTACHMENT
        });
        assert_eq!(selected, Some(vk::Format::D32_SFLOAT));
        assert_eq!(queries, vec![vk::Format::D32_SFLOAT]);
    }

    #[test]
    fn depth_selection_rejects_when_no_candidate_is_supported() {
        let mut queries = Vec::new();
        let selected = find_depth_format(|format| {
            queries.push(format);
            vk::FormatFeatureFlags2::empty()
        });

        assert_eq!(selected, None);
        assert_eq!(queries.len(), 3);
    }

    #[test]
    fn validates_texture_features_without_vulkan() {
        let format = vk::Format::R8G8B8A8_SRGB;
        let upload_and_sampling = vk::FormatFeatureFlags2::TRANSFER_DST
            | vk::FormatFeatureFlags2::SAMPLED_IMAGE
            | vk::FormatFeatureFlags2::SAMPLED_IMAGE_FILTER_LINEAR;
        let mipmap_generation = vk::FormatFeatureFlags2::TRANSFER_SRC
            | vk::FormatFeatureFlags2::BLIT_SRC
            | vk::FormatFeatureFlags2::BLIT_DST;

        assert!(validate_texture_features(format, upload_and_sampling, false).is_ok());
        assert!(matches!(
            validate_texture_features(format, upload_and_sampling, true),
            Err(RenderError::MipmapGenerationUnsupported(actual)) if actual == format
        ));
        assert!(matches!(
            validate_texture_features(format, vk::FormatFeatureFlags2::empty(), false),
            Err(RenderError::TextureFormatUnsupported(actual)) if actual == format
        ));
        assert!(
            validate_texture_features(format, upload_and_sampling | mipmap_generation, true)
                .is_ok()
        );

        let missing_linear_filter =
            vk::FormatFeatureFlags2::TRANSFER_DST | vk::FormatFeatureFlags2::SAMPLED_IMAGE;
        assert!(matches!(
            validate_texture_features(format, missing_linear_filter, false),
            Err(RenderError::TextureFormatUnsupported(actual)) if actual == format
        ));
    }

    #[test]
    fn validates_texture_declarations() {
        let format = TextureFormat::Rgba8Unorm;
        let sampled = TextureRequirement::Sampled(format);
        let mipmapped = TextureRequirement::Mipmapped(format);

        assert!(matches!(
            validate_texture_declaration(sampled, None),
            Err(RenderError::TextureRequirementNotDeclared(actual)) if actual == sampled
        ));
        assert!(validate_texture_declaration(sampled, Some(false)).is_ok());
        assert!(matches!(
            validate_texture_declaration(mipmapped, Some(false)),
            Err(RenderError::TextureRequirementNotDeclared(actual)) if actual == mipmapped
        ));
        assert!(validate_texture_declaration(mipmapped, Some(true)).is_ok());
        assert!(validate_texture_declaration(sampled, Some(true)).is_ok());
    }
}
