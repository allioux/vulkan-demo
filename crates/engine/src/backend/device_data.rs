use std::collections::HashMap;
use std::ffi::CStr;
use std::sync::Arc;

use ash::vk;
use ash::vk::TaggedStructure;
use ash::{ext, khr};

use super::SurfaceData;
use super::capabilities;
use super::info::DeviceInfo;
use super::objects::{Allocator, Device, Instance};
use crate::error::{RenderError, Result, VkResultExt};
use crate::requirements::RendererRequirements;
use crate::scene::TextureFormat;

const PORTABILITY_SUBSET_NAME: &CStr = c"VK_KHR_portability_subset";

pub struct DeviceData {
    pub allocator: Arc<Allocator>,
    pub device: Arc<Device>,
    pub device_info: DeviceInfo,
    pub physical_device: vk::PhysicalDevice,
    properties: vk::PhysicalDeviceProperties,
    texture_declarations: HashMap<TextureFormat, bool>,
    depth_format: vk::Format,
    framebuffer_sample_count: vk::SampleCountFlags,
    pub queue_family_index: u32,
    pub surface_extent: vk::Extent2D,
    pub surface_format_khr: vk::SurfaceFormatKHR,
    /// Zero when the queue does not support timestamps.
    pub timestamp_valid_bits: u32,
    memory_budget: bool,
}

/// Device-local memory, in bytes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MemoryUsage {
    /// Memory used by this process, including the driver's own allocations.
    pub used: u64,
    /// Memory this process can use before the system runs short. It changes with
    /// the needs of other programs.
    pub budget: u64,
}

struct SelectedDevice {
    physical_device: vk::PhysicalDevice,
    properties: vk::PhysicalDeviceProperties,
    queue_family_index: u32,
    timestamp_valid_bits: u32,
    portability_subset: bool,
    memory_budget: bool,
}

fn required_features_supported(
    instance: &ash::Instance,
    physical_device: vk::PhysicalDevice,
) -> bool {
    unsafe {
        let mut dynamic_rendering = vk::PhysicalDeviceDynamicRenderingFeatures::default();
        let mut synchronization2 = vk::PhysicalDeviceSynchronization2Features::default();
        let mut features2 = vk::PhysicalDeviceFeatures2::default()
            .push(&mut dynamic_rendering)
            .push(&mut synchronization2);
        instance.get_physical_device_features2(physical_device, &mut features2);

        features2.features.sampler_anisotropy == vk::TRUE
            && dynamic_rendering.dynamic_rendering == vk::TRUE
            && synchronization2.synchronization2 == vk::TRUE
    }
}

fn select_physical_device(
    instance: &ash::Instance,
    surface: vk::SurfaceKHR,
    surface_extension: &khr::surface::Instance,
) -> Result<SelectedDevice> {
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

        if !required_features_supported(instance, physical_device) {
            continue;
        }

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
                return Ok(SelectedDevice {
                    physical_device,
                    properties,
                    queue_family_index: index as u32,
                    timestamp_valid_bits: queue_family.timestamp_valid_bits,
                    portability_subset: capabilities::has_extension(
                        &extensions,
                        PORTABILITY_SUBSET_NAME,
                    ),
                    memory_budget: capabilities::has_extension(
                        &extensions,
                        ext::memory_budget::NAME,
                    ),
                });
            }
        }
    }

    Err(RenderError::NoSuitableDevice)
}

fn query_format_features(
    instance: &ash::Instance,
    physical_device: vk::PhysicalDevice,
    format: vk::Format,
) -> vk::FormatFeatureFlags2 {
    let mut properties3 = vk::FormatProperties3::default();
    let mut properties2 = vk::FormatProperties2::default().push(&mut properties3);
    unsafe {
        instance.get_physical_device_format_properties2(physical_device, format, &mut properties2);
    }
    properties3.optimal_tiling_features
}

fn query_image_format_sample_counts(
    instance: &ash::Instance,
    physical_device: vk::PhysicalDevice,
    format: vk::Format,
    usage: vk::ImageUsageFlags,
) -> Result<vk::SampleCountFlags> {
    unsafe {
        instance
            .get_physical_device_image_format_properties(
                physical_device,
                format,
                vk::ImageType::TYPE_2D,
                vk::ImageTiling::OPTIMAL,
                usage,
                vk::ImageCreateFlags::empty(),
            )
            .map(|properties| properties.sample_counts)
            .map_vk(RenderError::GetImageFormatProperties)
    }
}

/// Validates exactly the declared capabilities and retains their declarations.
fn validate_texture_requirements(
    requirements: &RendererRequirements,
    mut query: impl FnMut(TextureFormat) -> vk::FormatFeatureFlags2,
) -> Result<HashMap<TextureFormat, bool>> {
    let mut declarations = HashMap::new();
    for &requirement in &requirements.textures {
        declarations
            .entry(requirement.format())
            .and_modify(|mipmapped| *mipmapped |= requirement.mipmapped())
            .or_insert(requirement.mipmapped());
    }

    for (format, mipmapped) in &declarations {
        capabilities::validate_texture_features(
            capabilities::vulkan_format(*format),
            query(*format),
            *mipmapped,
        )?;
    }
    Ok(declarations)
}

impl DeviceData {
    pub fn new(
        instance: &Arc<Instance>,
        surface_data: &Arc<SurfaceData>,
        extent: vk::Extent2D,
        requirements: &RendererRequirements,
    ) -> Result<DeviceData> {
        unsafe {
            let SelectedDevice {
                physical_device,
                properties,
                queue_family_index,
                timestamp_valid_bits,
                portability_subset,
                memory_budget,
            } = select_physical_device(
                instance.as_ref(),
                surface_data.surface,
                &surface_data.surface_extension,
            )?;

            let texture_declarations = validate_texture_requirements(requirements, |format| {
                query_format_features(
                    instance.as_ref(),
                    physical_device,
                    capabilities::vulkan_format(format),
                )
            })?;
            let depth_format = capabilities::find_depth_format(|format| {
                query_format_features(instance.as_ref(), physical_device, format)
            })
            .ok_or(RenderError::NoSupportedFormat)?;

            let surface_formats = surface_data
                .surface_extension
                .get_physical_device_surface_formats(physical_device, surface_data.surface)
                .map_vk(RenderError::GetSurfaceFormats)?;
            let default_format = *surface_formats
                .first()
                .ok_or(RenderError::NoSurfaceFormats)?;
            let surface_format_khr = surface_formats
                .iter()
                .find(|surface_format| {
                    surface_format.format == vk::Format::B8G8R8A8_SRGB
                        && surface_format.color_space == vk::ColorSpaceKHR::SRGB_NONLINEAR
                })
                .copied()
                .unwrap_or(default_format);

            let color_sample_counts = query_image_format_sample_counts(
                instance.as_ref(),
                physical_device,
                surface_format_khr.format,
                vk::ImageUsageFlags::COLOR_ATTACHMENT,
            )?;
            let depth_sample_counts = query_image_format_sample_counts(
                instance.as_ref(),
                physical_device,
                depth_format,
                vk::ImageUsageFlags::DEPTH_STENCIL_ATTACHMENT,
            )?;
            let framebuffer_sample_count =
                capabilities::highest_common_sample_count(color_sample_counts, depth_sample_counts)
                    .ok_or(RenderError::NoSupportedSampleCount)?;

            let mut enabled_extension_names = vec![khr::swapchain::NAME.as_ptr()];
            if portability_subset {
                enabled_extension_names.push(PORTABILITY_SUBSET_NAME.as_ptr());
            }
            if memory_budget {
                enabled_extension_names.push(ext::memory_budget::NAME.as_ptr());
            }

            let mut dynamic_rendering_feature =
                vk::PhysicalDeviceDynamicRenderingFeatures::default().dynamic_rendering(true);
            let mut synchronization2_feature =
                vk::PhysicalDeviceSynchronization2Features::default().synchronization2(true);
            let enabled_features = vk::PhysicalDeviceFeatures::default().sampler_anisotropy(true);

            let queue_create_info = vk::DeviceQueueCreateInfo::default()
                .queue_family_index(queue_family_index)
                .queue_priorities(&[1.0]);

            let device_create_info = vk::DeviceCreateInfo::default()
                .queue_create_infos(std::slice::from_ref(&queue_create_info))
                .enabled_extension_names(&enabled_extension_names)
                .enabled_features(&enabled_features)
                .push(&mut dynamic_rendering_feature)
                .push(&mut synchronization2_feature);

            let device = Device::new(
                instance
                    .create_device(physical_device, &device_create_info, None)
                    .map_vk(RenderError::CreateDevice)?,
                instance,
            );

            let mut allocator_create_info = vk_mem::AllocatorCreateInfo::new(
                instance.as_ref(),
                device.as_ref(),
                physical_device,
            );
            allocator_create_info.vulkan_api_version = vk::API_VERSION_1_4;
            let allocator = vk_mem::Allocator::new(allocator_create_info)
                .map_vk(RenderError::CreateAllocator)?;
            let allocator = Allocator::new(allocator, &device);

            let surface_capabilities = surface_data
                .surface_extension
                .get_physical_device_surface_capabilities(physical_device, surface_data.surface)
                .map_vk(RenderError::GetSurfaceCapabilities)?;

            let surface_extent = capabilities::select_surface_extent(&surface_capabilities, extent)
                .ok_or(RenderError::ZeroSurfaceExtent)?;

            Ok(DeviceData {
                allocator,
                device,
                device_info: DeviceInfo::new(instance, physical_device, &enabled_extension_names),
                physical_device,
                properties,
                texture_declarations,
                depth_format,
                framebuffer_sample_count,
                queue_family_index,
                surface_extent,
                surface_format_khr,
                timestamp_valid_bits,
                memory_budget,
            })
        }
    }

    /// Returns the immutable properties of the selected physical device.
    pub fn properties(&self) -> &vk::PhysicalDeviceProperties {
        &self.properties
    }

    pub(crate) fn texture_declaration(&self, format: TextureFormat) -> Option<bool> {
        self.texture_declarations.get(&format).copied()
    }

    pub(crate) fn depth_format(&self) -> vk::Format {
        self.depth_format
    }

    pub(crate) fn framebuffer_sample_count(&self) -> vk::SampleCountFlags {
        self.framebuffer_sample_count
    }

    /// Returns `None` when the driver does not report memory budgets.
    pub fn memory_usage(&self, instance: &Instance) -> Option<MemoryUsage> {
        if !self.memory_budget {
            return None;
        }
        let mut budget = vk::PhysicalDeviceMemoryBudgetPropertiesEXT::default();
        let mut properties = vk::PhysicalDeviceMemoryProperties2::default().push(&mut budget);
        unsafe {
            instance.get_physical_device_memory_properties2(self.physical_device, &mut properties);
        }
        let memory = properties.memory_properties;
        let heaps = memory
            .memory_heaps
            .iter()
            .take(memory.memory_heap_count as usize);
        let mut usage = MemoryUsage { used: 0, budget: 0 };
        for (index, heap) in heaps.enumerate() {
            if heap.flags.contains(vk::MemoryHeapFlags::DEVICE_LOCAL) {
                usage.used += budget.heap_usage[index];
                usage.budget += budget.heap_budget[index];
            }
        }
        Some(usage)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use ash::vk;

    use super::validate_texture_requirements;
    use crate::error::RenderError;
    use crate::requirements::{RendererRequirements, TextureRequirement};
    use crate::scene::TextureFormat;

    fn complete_texture_features() -> vk::FormatFeatureFlags2 {
        vk::FormatFeatureFlags2::TRANSFER_DST
            | vk::FormatFeatureFlags2::TRANSFER_SRC
            | vk::FormatFeatureFlags2::SAMPLED_IMAGE
            | vk::FormatFeatureFlags2::SAMPLED_IMAGE_FILTER_LINEAR
            | vk::FormatFeatureFlags2::BLIT_SRC
            | vk::FormatFeatureFlags2::BLIT_DST
    }

    #[test]
    fn validates_only_declared_formats_and_merges_duplicates() {
        for textures in [
            vec![
                TextureRequirement::Sampled(TextureFormat::Rgba8Srgb),
                TextureRequirement::Mipmapped(TextureFormat::Rgba8Srgb),
            ],
            vec![
                TextureRequirement::Mipmapped(TextureFormat::Rgba8Srgb),
                TextureRequirement::Sampled(TextureFormat::Rgba8Srgb),
            ],
        ] {
            let requirements = RendererRequirements { textures };
            let queries = Cell::new(0);

            let declarations = validate_texture_requirements(&requirements, |format| {
                queries.set(queries.get() + 1);
                assert_eq!(format, TextureFormat::Rgba8Srgb);
                complete_texture_features()
            })
            .unwrap();

            assert_eq!(queries.get(), 1);
            assert_eq!(declarations.len(), 1);
            assert!(declarations[&TextureFormat::Rgba8Srgb]);
        }
    }

    #[test]
    fn empty_requirements_do_not_query_texture_formats() {
        let queries = Cell::new(0);
        let captured = validate_texture_requirements(&RendererRequirements::default(), |_| {
            queries.set(queries.get() + 1);
            complete_texture_features()
        })
        .unwrap();

        assert_eq!(queries.get(), 0);
        assert!(captured.is_empty());
    }

    #[test]
    fn rejects_unsupported_declared_capability_during_precomputation() {
        let requirements = RendererRequirements {
            textures: vec![TextureRequirement::Mipmapped(TextureFormat::Bgra8Unorm)],
        };
        let baseline_only = vk::FormatFeatureFlags2::TRANSFER_DST
            | vk::FormatFeatureFlags2::SAMPLED_IMAGE
            | vk::FormatFeatureFlags2::SAMPLED_IMAGE_FILTER_LINEAR;

        let result = validate_texture_requirements(&requirements, |_| baseline_only);

        assert!(matches!(
            result,
            Err(RenderError::MipmapGenerationUnsupported(format))
                if format == vk::Format::B8G8R8A8_UNORM
        ));
    }
}
