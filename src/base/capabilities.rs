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

#[cfg(test)]
mod tests {
    use super::api_version_at_least;
    use ash::vk;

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
}
