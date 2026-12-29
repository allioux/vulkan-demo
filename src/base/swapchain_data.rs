use std::error::Error;
use std::sync::Arc;

use ash::khr::swapchain;
use ash::vk;

use super::image::ImageView;
use super::owners::{Device, Instance};
use super::{DeviceData, SurfaceData};

pub struct SwapchainData {
    pub swapchain_extension: swapchain::Device,
    pub swapchain: vk::SwapchainKHR,
    pub images: Vec<vk::Image>,
    pub image_views: Vec<ImageView>,
    device: Arc<Device>,
    _surface: Arc<SurfaceData>,
}

// Vulkan reports maxImageCount == 0 when there is no upper limit.
fn choose_image_count(capabilities: &vk::SurfaceCapabilitiesKHR) -> u32 {
    let requested = capabilities.min_image_count.saturating_add(1);
    if capabilities.max_image_count == 0 {
        requested
    } else {
        requested.min(capabilities.max_image_count)
    }
}

impl SwapchainData {
    pub fn new(
        instance: &Arc<Instance>,
        device_data: &DeviceData,
        surface_data: &Arc<SurfaceData>,
        surface_resolution: vk::Extent2D,
        surface_format: &vk::SurfaceFormatKHR,
    ) -> Result<SwapchainData, Box<dyn Error>> {
        let device = &device_data.device;
        let surface_extension = &surface_data.surface_extension;
        let surface = surface_data.surface;
        let physical_device = device_data.physical_device;

        unsafe {
            let surface_capabilities = surface_extension
                .get_physical_device_surface_capabilities(physical_device, surface)?;

            let desired_image_count = choose_image_count(&surface_capabilities);

            let pre_transform = if surface_capabilities
                .supported_transforms
                .contains(vk::SurfaceTransformFlagsKHR::IDENTITY)
            {
                vk::SurfaceTransformFlagsKHR::IDENTITY
            } else {
                surface_capabilities.current_transform
            };

            let present_modes = surface_extension
                .get_physical_device_surface_present_modes(physical_device, surface)?;

            let present_mode = present_modes
                .iter()
                .cloned()
                .find(|&mode| mode == vk::PresentModeKHR::MAILBOX)
                .unwrap_or(vk::PresentModeKHR::FIFO);

            let swapchain_extension = swapchain::Device::load(instance.as_ref(), device.as_ref());

            let swapchain_create_info = vk::SwapchainCreateInfoKHR::default()
                .surface(surface)
                .min_image_count(desired_image_count)
                .image_color_space(surface_format.color_space)
                .image_format(surface_format.format)
                .image_extent(surface_resolution)
                .image_usage(vk::ImageUsageFlags::COLOR_ATTACHMENT)
                .image_sharing_mode(vk::SharingMode::EXCLUSIVE)
                .pre_transform(pre_transform)
                .composite_alpha(vk::CompositeAlphaFlagsKHR::OPAQUE)
                .present_mode(present_mode)
                .clipped(true)
                .image_array_layers(1);

            let swapchain = swapchain_extension.create_swapchain(&swapchain_create_info, None)?;
            let mut swapchain_data = SwapchainData {
                swapchain_extension,
                swapchain,
                images: Vec::new(),
                image_views: Vec::new(),
                device: Arc::clone(device),
                _surface: Arc::clone(surface_data),
            };

            swapchain_data.images = swapchain_data
                .swapchain_extension
                .get_swapchain_images(swapchain)?;

            for &image in &swapchain_data.images {
                let view = ImageView::new(
                    &swapchain_data.device,
                    image,
                    surface_format.format,
                    vk::ImageAspectFlags::COLOR,
                )?;
                swapchain_data.image_views.push(view);
            }

            Ok(swapchain_data)
        }
    }

    pub fn cleanup(&mut self) {
        // Views must be destroyed before their parent swapchain.
        self.image_views.clear();
        self.images.clear();

        if self.swapchain != vk::SwapchainKHR::null() {
            unsafe {
                self.swapchain_extension
                    .destroy_swapchain(self.swapchain, None);
            }
            self.swapchain = vk::SwapchainKHR::null();
        }
    }
}

impl Drop for SwapchainData {
    fn drop(&mut self) {
        self.cleanup();
    }
}

#[cfg(test)]
mod tests {
    use super::choose_image_count;
    use ash::vk;

    #[test]
    fn clamps_to_max_image_count() {
        let capabilities = vk::SurfaceCapabilitiesKHR {
            min_image_count: 3,
            max_image_count: 3,
            ..Default::default()
        };
        assert_eq!(choose_image_count(&capabilities), 3);
    }

    #[test]
    fn treats_zero_max_image_count_as_unlimited() {
        let capabilities = vk::SurfaceCapabilitiesKHR {
            min_image_count: 2,
            max_image_count: 0,
            ..Default::default()
        };
        assert_eq!(choose_image_count(&capabilities), 3);
    }

    #[test]
    fn adds_one_image_when_the_max_allows_it() {
        let capabilities = vk::SurfaceCapabilitiesKHR {
            min_image_count: 2,
            max_image_count: 4,
            ..Default::default()
        };
        assert_eq!(choose_image_count(&capabilities), 3);
    }
}
