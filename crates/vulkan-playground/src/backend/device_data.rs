use std::ffi::CStr;
use std::sync::Arc;

use ash::khr::{self};
use ash::vk;
use ash::vk::TaggedStructure;

use super::SurfaceData;
use super::capabilities;
use super::info::DeviceInfo;
use super::objects::{Allocator, Device, Instance};
use crate::error::{RenderError, Result, VkResultExt};

const PORTABILITY_SUBSET_NAME: &CStr = c"VK_KHR_portability_subset";

pub struct DeviceData {
    pub allocator: Option<Arc<Allocator>>,
    pub device: Arc<Device>,
    pub device_info: DeviceInfo,
    pub physical_device: vk::PhysicalDevice,
    pub queue_family_index: u32,
    pub surface_extent: vk::Extent2D,
    pub surface_format_khr: vk::SurfaceFormatKHR,
    pub host_image_copy: bool,
}

// Returns the optional host-image-copy support when all required features are present.
fn query_required_features(
    instance: &ash::Instance,
    physical_device: vk::PhysicalDevice,
) -> Option<bool> {
    unsafe {
        let features = instance.get_physical_device_features(physical_device);
        let mut dynamic_rendering = vk::PhysicalDeviceDynamicRenderingFeatures::default();
        let mut synchronization2 = vk::PhysicalDeviceSynchronization2Features::default();
        let mut host_image_copy = vk::PhysicalDeviceHostImageCopyFeatures::default();
        let mut features2 = vk::PhysicalDeviceFeatures2::default()
            .push(&mut dynamic_rendering)
            .push(&mut synchronization2)
            .push(&mut host_image_copy);
        instance.get_physical_device_features2(physical_device, &mut features2);

        (features.sampler_anisotropy == vk::TRUE
            && dynamic_rendering.dynamic_rendering == vk::TRUE
            && synchronization2.synchronization2 == vk::TRUE)
            .then_some(host_image_copy.host_image_copy == vk::TRUE)
    }
}

fn select_physical_device(
    instance: &ash::Instance,
    surface: vk::SurfaceKHR,
    surface_extension: &khr::surface::Instance,
) -> Result<(vk::PhysicalDevice, u32, bool, bool)> {
    let physical_devices = unsafe { instance.enumerate_physical_devices() }
        .map_vk(RenderError::EnumeratePhysicalDevices)?;

    for &physical_device in &physical_devices {
        let properties = unsafe { instance.get_physical_device_properties(physical_device) };
        if !capabilities::api_version_at_least(properties.api_version, vk::API_VERSION_1_4) {
            continue;
        }

        let extensions = unsafe { instance.enumerate_device_extension_properties(physical_device) }
            .map_vk(RenderError::EnumerateDeviceExtensionProperties)?;
        if !capabilities::has_extension(&extensions, khr::swapchain::NAME) {
            continue;
        }
        let use_portability_subset =
            capabilities::has_extension(&extensions, PORTABILITY_SUBSET_NAME);

        let Some(host_image_copy) = query_required_features(instance, physical_device) else {
            continue;
        };

        let queue_families =
            unsafe { instance.get_physical_device_queue_family_properties(physical_device) };
        for (index, queue_family) in queue_families.iter().enumerate() {
            if !queue_family.queue_flags.contains(vk::QueueFlags::GRAPHICS) {
                continue;
            }

            let surface_support = unsafe {
                surface_extension.get_physical_device_surface_support(
                    physical_device,
                    index as u32,
                    surface,
                )
            }
            .map_vk(RenderError::GetPhysicalDeviceSurfaceSupport)?;
            if surface_support {
                return Ok((
                    physical_device,
                    index as u32,
                    use_portability_subset,
                    host_image_copy,
                ));
            }
        }
    }

    Err(RenderError::NoSuitableDevice)
}

impl DeviceData {
    pub fn new(
        instance: &Arc<Instance>,
        surface_data: &Arc<SurfaceData>,
        extent: vk::Extent2D,
    ) -> Result<DeviceData> {
        unsafe {
            let (physical_device, queue_family_index, use_portability_subset, host_image_copy) =
                select_physical_device(
                    instance.as_ref(),
                    surface_data.surface,
                    &surface_data.surface_extension,
                )?;

            let mut enabled_extension_names = vec![khr::swapchain::NAME.as_ptr()];
            if use_portability_subset {
                enabled_extension_names.push(PORTABILITY_SUBSET_NAME.as_ptr());
            }

            let mut dynamic_rendering_feature =
                vk::PhysicalDeviceDynamicRenderingFeatures::default().dynamic_rendering(true);
            let mut synchronization2_feature =
                vk::PhysicalDeviceSynchronization2Features::default().synchronization2(true);
            let mut host_image_copy_feature =
                vk::PhysicalDeviceHostImageCopyFeatures::default().host_image_copy(host_image_copy);
            let enabled_features = vk::PhysicalDeviceFeatures::default().sampler_anisotropy(true);

            let queue_create_info = vk::DeviceQueueCreateInfo::default()
                .queue_family_index(queue_family_index)
                .queue_priorities(&[1.0]);

            let mut device_create_info = vk::DeviceCreateInfo::default()
                .queue_create_infos(std::slice::from_ref(&queue_create_info))
                .enabled_extension_names(&enabled_extension_names)
                .enabled_features(&enabled_features)
                .push(&mut dynamic_rendering_feature)
                .push(&mut synchronization2_feature);
            if host_image_copy {
                device_create_info = device_create_info.push(&mut host_image_copy_feature);
            }

            let device = Device::new(
                instance
                    .create_device(physical_device, &device_create_info, None)
                    .map_vk(RenderError::CreateDevice)?,
                instance,
            );
            let mut device_data = DeviceData {
                device: Arc::clone(&device),
                device_info: DeviceInfo::new(instance, physical_device, &enabled_extension_names),
                physical_device,
                allocator: None,
                queue_family_index,
                surface_extent: extent,
                surface_format_khr: vk::SurfaceFormatKHR::default(),
                host_image_copy,
            };

            let mut allocator_create_info = vk_mem::AllocatorCreateInfo::new(
                instance.as_ref(),
                device.as_ref(),
                physical_device,
            );
            allocator_create_info.vulkan_api_version = vk::API_VERSION_1_4;
            let allocator = vk_mem::Allocator::new(allocator_create_info)
                .map_vk(RenderError::CreateAllocator)?;
            device_data.allocator = Some(Allocator::new(allocator, &device));

            let surface_formats = surface_data
                .surface_extension
                .get_physical_device_surface_formats(physical_device, surface_data.surface)
                .map_vk(RenderError::GetSurfaceFormats)?;

            let default_format = *surface_formats
                .first()
                .ok_or(RenderError::NoSurfaceFormats)?;

            device_data.surface_format_khr = surface_formats
                .iter()
                .find(|surface_format| {
                    surface_format.format == vk::Format::B8G8R8A8_SRGB
                        && surface_format.color_space == vk::ColorSpaceKHR::SRGB_NONLINEAR
                })
                .copied()
                .unwrap_or(default_format);

            let surface_capabilities = surface_data
                .surface_extension
                .get_physical_device_surface_capabilities(physical_device, surface_data.surface)
                .map_vk(RenderError::GetSurfaceCapabilities)?;

            device_data.surface_extent =
                capabilities::select_surface_extent(&surface_capabilities, extent)
                    .ok_or(RenderError::ZeroSurfaceExtent)?;

            Ok(device_data)
        }
    }

    pub fn allocator(&self) -> Result<&Arc<Allocator>> {
        self.allocator
            .as_ref()
            .ok_or(RenderError::AllocatorUnavailable)
    }
}

impl Drop for DeviceData {
    fn drop(&mut self) {
        // Release this object's allocator reference before its device reference.
        // Other objects keep the allocator, device, and instance alive as needed.
        drop(self.allocator.take());
    }
}
