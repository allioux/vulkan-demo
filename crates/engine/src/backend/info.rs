use std::ffi::{CStr, c_char};
use std::fmt;

use ash::vk;
use ash::vk::TaggedStructure;

/// A Vulkan API version decoded into its major, minor, and patch components.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct VulkanVersion {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
}

impl VulkanVersion {
    pub(crate) fn from_raw(version: u32) -> Self {
        Self {
            major: vk::api_version_major(version),
            minor: vk::api_version_minor(version),
            patch: vk::api_version_patch(version),
        }
    }
}

impl fmt::Display for VulkanVersion {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

/// The instance version and the instance-level choices made by the renderer.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct InstanceInfo {
    pub instance_version: VulkanVersion,
    pub requested_api_version: VulkanVersion,
    pub extensions: Vec<String>,
    pub layers: Vec<String>,
}

impl InstanceInfo {
    pub(crate) fn new(
        instance_version: u32,
        requested_api_version: u32,
        extensions: &[*const c_char],
        layers: &[*const c_char],
    ) -> Self {
        Self {
            instance_version: VulkanVersion::from_raw(instance_version),
            requested_api_version: VulkanVersion::from_raw(requested_api_version),
            extensions: names_from_ptrs(extensions),
            layers: names_from_ptrs(layers),
        }
    }
}

/// The physical device and device-level choices made by the renderer.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DeviceInfo {
    pub name: String,
    pub device_type: String,
    pub api_version: VulkanVersion,
    pub driver_version: u32,
    pub driver_name: Option<String>,
    pub driver_info: Option<String>,
    pub vendor_id: u32,
    pub device_id: u32,
    pub extensions: Vec<String>,
}

impl DeviceInfo {
    pub(crate) fn new(
        instance: &ash::Instance,
        physical_device: vk::PhysicalDevice,
        extensions: &[*const c_char],
    ) -> Self {
        let mut driver_properties = vk::PhysicalDeviceDriverProperties::default();
        let mut properties = vk::PhysicalDeviceProperties2::default().push(&mut driver_properties);
        unsafe {
            instance.get_physical_device_properties2(physical_device, &mut properties);
        }
        let properties = properties.properties;

        Self {
            name: optional_string(properties.device_name_as_c_str())
                .unwrap_or_else(|| "Unknown Vulkan device".to_owned()),
            device_type: device_type_name(properties.device_type),
            api_version: VulkanVersion::from_raw(properties.api_version),
            driver_version: properties.driver_version,
            driver_name: optional_string(driver_properties.driver_name_as_c_str()),
            driver_info: optional_string(driver_properties.driver_info_as_c_str()),
            vendor_id: properties.vendor_id,
            device_id: properties.device_id,
            extensions: names_from_ptrs(extensions),
        }
    }
}

fn optional_string<E>(value: std::result::Result<&CStr, E>) -> Option<String> {
    value
        .ok()
        .map(|value| value.to_string_lossy().into_owned())
        .filter(|value| !value.is_empty())
}

fn names_from_ptrs(names: &[*const c_char]) -> Vec<String> {
    names
        .iter()
        .map(|&name| {
            // SAFETY: these are NUL-terminated names supplied by ash, ash-window,
            // or static C string literals, and they outlive this conversion.
            unsafe { CStr::from_ptr(name) }
                .to_string_lossy()
                .into_owned()
        })
        .collect()
}

fn device_type_name(device_type: vk::PhysicalDeviceType) -> String {
    let name = match device_type {
        vk::PhysicalDeviceType::OTHER => "other",
        vk::PhysicalDeviceType::INTEGRATED_GPU => "integrated GPU",
        vk::PhysicalDeviceType::DISCRETE_GPU => "discrete GPU",
        vk::PhysicalDeviceType::VIRTUAL_GPU => "virtual GPU",
        vk::PhysicalDeviceType::CPU => "CPU",
        _ => return format!("unknown ({})", device_type.as_raw()),
    };
    name.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_and_formats_a_vulkan_version() {
        let version = VulkanVersion::from_raw(vk::make_api_version(0, 1, 4, 370));
        assert_eq!(version.to_string(), "1.4.370");
    }

    #[test]
    fn converts_enabled_names_to_owned_strings() {
        let names = [c"VK_KHR_surface".as_ptr(), c"VK_EXT_debug_utils".as_ptr()];
        assert_eq!(
            names_from_ptrs(&names),
            ["VK_KHR_surface", "VK_EXT_debug_utils"]
        );
    }
}
