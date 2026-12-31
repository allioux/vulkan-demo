use std::sync::Arc;

use ash::{VkResult, khr::swapchain, vk};

use super::SurfaceData;
use super::image::create_image_view;
use super::objects::Device;

pub(crate) struct Swapchain {
    device: Arc<Device>,
    extension: swapchain::Device,
    handle: vk::SwapchainKHR,
    // Swapchains can access their surface creation input for their entire lifetime.
    _surface: Arc<SurfaceData>,
}

impl Swapchain {
    pub fn new(
        device: &Arc<Device>,
        surface: &Arc<SurfaceData>,
        extension: swapchain::Device,
        handle: vk::SwapchainKHR,
    ) -> Arc<Self> {
        Arc::new(Self {
            device: Arc::clone(device),
            extension,
            handle,
            _surface: Arc::clone(surface),
        })
    }
}

impl Drop for Swapchain {
    fn drop(&mut self) {
        unsafe {
            self.extension.destroy_swapchain(self.handle, None);
        }
    }
}

pub(crate) struct SwapchainImageView {
    device: Arc<Device>,
    // Keep the swapchain alive without creating a cycle through SwapchainData.
    _swapchain: Arc<Swapchain>,
    pub(crate) view: vk::ImageView,
}

impl SwapchainImageView {
    pub fn new(
        swapchain: &Arc<Swapchain>,
        image: vk::Image,
        format: vk::Format,
        aspect_flags: vk::ImageAspectFlags,
    ) -> VkResult<Self> {
        let view = create_image_view(&swapchain.device, image, format, aspect_flags, 1)?;
        Ok(Self {
            device: Arc::clone(&swapchain.device),
            _swapchain: Arc::clone(swapchain),
            view,
        })
    }
}

impl Drop for SwapchainImageView {
    fn drop(&mut self) {
        unsafe {
            self.device.destroy_image_view(self.view, None);
        }
    }
}
