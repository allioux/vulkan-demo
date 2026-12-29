use std::sync::Arc;

use ash::{khr::swapchain, vk};

use super::objects::Instance;
use super::swapchain_handle::{Swapchain, SwapchainImageView};
use super::{DeviceData, SurfaceData};
use crate::error::{RenderError, Result, VkResultExt};

pub struct SwapchainData {
    pub swapchain_extension: swapchain::Device,
    pub swapchain: vk::SwapchainKHR,
    pub images: Vec<vk::Image>,
    pub image_views: Vec<SwapchainImageView>,
    swapchain_owner: Option<Arc<Swapchain>>,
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

fn initialize_swapchain_images<I: Copy, T, E>(
    enumerate: impl FnOnce() -> std::result::Result<Vec<I>, E>,
    mut create_view: impl FnMut(I) -> std::result::Result<T, E>,
) -> std::result::Result<(Vec<I>, Vec<T>), E> {
    let images = enumerate()?;
    let mut views = Vec::with_capacity(images.len());
    for &image in &images {
        views.push(create_view(image)?);
    }
    Ok((images, views))
}

impl SwapchainData {
    pub fn new(
        instance: &Arc<Instance>,
        device_data: &DeviceData,
        surface_data: &Arc<SurfaceData>,
        surface_resolution: vk::Extent2D,
        surface_format: &vk::SurfaceFormatKHR,
    ) -> Result<SwapchainData> {
        let device = &device_data.device;
        let surface_extension = &surface_data.surface_extension;
        let surface = surface_data.surface;
        let physical_device = device_data.physical_device;

        unsafe {
            let surface_capabilities = surface_extension
                .get_physical_device_surface_capabilities(physical_device, surface)
                .map_vk(RenderError::GetSurfaceCapabilities)?;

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
                .get_physical_device_surface_present_modes(physical_device, surface)
                .map_vk(RenderError::GetSurfacePresentModes)?;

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

            let swapchain = swapchain_extension
                .create_swapchain(&swapchain_create_info, None)
                .map_vk(RenderError::CreateSwapchain)?;
            let swapchain_owner =
                Swapchain::new(device, surface_data, swapchain_extension.clone(), swapchain);
            let mut swapchain_data = SwapchainData {
                swapchain_extension,
                swapchain,
                images: Vec::new(),
                image_views: Vec::new(),
                swapchain_owner: Some(Arc::clone(&swapchain_owner)),
            };

            let (images, image_views) = initialize_swapchain_images(
                || {
                    swapchain_data
                        .swapchain_extension
                        .get_swapchain_images(swapchain)
                        .map_vk(RenderError::EnumerateSwapchainImages)
                },
                |image| {
                    SwapchainImageView::new(
                        &swapchain_owner,
                        image,
                        surface_format.format,
                        vk::ImageAspectFlags::COLOR,
                    )
                    .map_vk(RenderError::CreateSwapchainImageView)
                },
            )?;
            swapchain_data.images = images;
            swapchain_data.image_views = image_views;

            Ok(swapchain_data)
        }
    }

    pub fn cleanup(&mut self) {
        // Views must be destroyed before their parent swapchain.
        self.image_views.clear();
        self.images.clear();
        self.swapchain = vk::SwapchainKHR::null();
        drop(self.swapchain_owner.take());
    }
}

impl Drop for SwapchainData {
    fn drop(&mut self) {
        self.cleanup();
    }
}

#[cfg(test)]
mod tests {
    use std::{cell::RefCell, rc::Rc};

    use ash::{VkResult, vk};

    use super::{choose_image_count, initialize_swapchain_images};

    #[derive(Debug, PartialEq, Eq)]
    enum Event {
        Enumerate,
        Create(u32),
        Destroy(u32),
    }

    struct MockView {
        id: u32,
        events: Rc<RefCell<Vec<Event>>>,
    }

    impl Drop for MockView {
        fn drop(&mut self) {
            self.events.borrow_mut().push(Event::Destroy(self.id));
        }
    }

    fn assert_error<T>(result: VkResult<T>, expected: vk::Result) {
        match result {
            Ok(_) => panic!("operation unexpectedly succeeded"),
            Err(error) => assert_eq!(error, expected),
        }
    }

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

    #[test]
    fn enumeration_failure_creates_no_views() {
        let events = Rc::new(RefCell::new(Vec::new()));
        let enumerate_events = Rc::clone(&events);

        let result = initialize_swapchain_images(
            || -> VkResult<Vec<u32>> {
                enumerate_events.borrow_mut().push(Event::Enumerate);
                Err(vk::Result::ERROR_OUT_OF_DEVICE_MEMORY)
            },
            |_| -> VkResult<MockView> { panic!("view creation should not be called") },
        );

        assert_error(result, vk::Result::ERROR_OUT_OF_DEVICE_MEMORY);
        assert_eq!(*events.borrow(), vec![Event::Enumerate]);
    }

    #[test]
    fn view_failure_destroys_prior_views_and_stops_creation() {
        let events = Rc::new(RefCell::new(Vec::new()));
        let enumerate_events = Rc::clone(&events);
        let view_events = Rc::clone(&events);

        let result = initialize_swapchain_images(
            || -> VkResult<Vec<u32>> {
                enumerate_events.borrow_mut().push(Event::Enumerate);
                Ok(vec![1, 2, 3])
            },
            |image: u32| -> VkResult<MockView> {
                view_events.borrow_mut().push(Event::Create(image));
                if image == 2 {
                    Err(vk::Result::ERROR_OUT_OF_DEVICE_MEMORY)
                } else {
                    Ok(MockView {
                        id: image,
                        events: Rc::clone(&view_events),
                    })
                }
            },
        );

        assert_error(result, vk::Result::ERROR_OUT_OF_DEVICE_MEMORY);
        assert_eq!(
            *events.borrow(),
            vec![
                Event::Enumerate,
                Event::Create(1),
                Event::Create(2),
                Event::Destroy(1),
            ]
        );
    }
}
