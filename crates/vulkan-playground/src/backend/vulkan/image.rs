use std::sync::Arc;

use ash::{VkResult, vk};
use vk_mem::Alloc;

use super::objects::{Allocator, Device};
use crate::error::{RenderError, Result, VkResultExt};

pub struct ImageDescriptor {
    pub extent: vk::Extent3D,
    pub format: vk::Format,
    pub tiling: vk::ImageTiling,
    pub usage: vk::ImageUsageFlags,
    pub properties: vk::MemoryPropertyFlags,
}

#[derive(Clone)]
pub struct Image {
    _inner: Arc<ImageInner>,
    pub(crate) image: vk::Image,
}

struct ImageInner {
    allocator: Arc<Allocator>,
    image: vk::Image,
    allocation: vk_mem::Allocation,
}

impl Image {
    pub fn new(allocator: Arc<Allocator>, descriptor: ImageDescriptor) -> Result<Self> {
        let ImageDescriptor {
            extent,
            format,
            tiling,
            usage,
            properties,
        } = descriptor;

        let image_info = vk::ImageCreateInfo::default()
            .image_type(vk::ImageType::TYPE_2D)
            .extent(extent)
            .mip_levels(1)
            .array_layers(1)
            .format(format)
            .tiling(tiling)
            .initial_layout(vk::ImageLayout::UNDEFINED)
            .usage(usage)
            .sharing_mode(vk::SharingMode::EXCLUSIVE)
            .samples(vk::SampleCountFlags::TYPE_1);

        let allocation_info = vk_mem::AllocationCreateInfo {
            required_flags: properties,
            ..Default::default()
        };

        let (image, allocation) = unsafe { allocator.create_image(&image_info, &allocation_info) }
            .map_vk(RenderError::CreateImage)?;

        Ok(Self {
            _inner: Arc::new(ImageInner {
                allocator,
                image,
                allocation,
            }),
            image,
        })
    }
}

impl Drop for ImageInner {
    fn drop(&mut self) {
        unsafe {
            self.allocator
                .destroy_image(self.image, &mut self.allocation);
        }
    }
}

pub struct ImageView {
    device: Arc<Device>,
    // Image views can access their creation input for their entire lifetime.
    _image: Image,
    pub(crate) view: vk::ImageView,
}

impl ImageView {
    pub fn new(
        device: &Arc<Device>,
        image: &Image,
        format: vk::Format,
        aspect_flags: vk::ImageAspectFlags,
    ) -> VkResult<Self> {
        let view = create_image_view(device, image.image, format, aspect_flags)?;
        Ok(Self {
            device: Arc::clone(device),
            _image: image.clone(),
            view,
        })
    }
}

impl Drop for ImageView {
    fn drop(&mut self) {
        unsafe {
            self.device.destroy_image_view(self.view, None);
        }
    }
}

pub(crate) fn create_image_view(
    device: &Arc<Device>,
    image: vk::Image,
    format: vk::Format,
    aspect_flags: vk::ImageAspectFlags,
) -> VkResult<vk::ImageView> {
    let subresource_range = vk::ImageSubresourceRange::default()
        .aspect_mask(aspect_flags)
        .base_mip_level(0)
        .level_count(1)
        .base_array_layer(0)
        .layer_count(1);

    let image_view_info = vk::ImageViewCreateInfo::default()
        .image(image)
        .view_type(vk::ImageViewType::TYPE_2D)
        .format(format)
        .subresource_range(subresource_range);

    unsafe { device.create_image_view(&image_view_info, None) }
}
