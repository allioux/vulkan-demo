use std::ffi::CStr;

use ash::vk;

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
    use super::{api_version_at_least, select_surface_extent};
    use ash::vk;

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
}
