use std::cmp;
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
    pub mip_levels: u32,
    pub samples: vk::SampleCountFlags,
}

pub struct Image {
    allocator: Arc<Allocator>,
    pub(crate) image: vk::Image,
    allocation: vk_mem::Allocation,
    mip_levels: u32,
}

impl Image {
    pub fn new(allocator: Arc<Allocator>, descriptor: ImageDescriptor) -> Result<Self> {
        let ImageDescriptor {
            extent,
            format,
            tiling,
            usage,
            properties,
            mip_levels,
            samples,
        } = descriptor;

        let image_info = vk::ImageCreateInfo::default()
            .image_type(vk::ImageType::TYPE_2D)
            .extent(extent)
            .mip_levels(mip_levels)
            .array_layers(1)
            .format(format)
            .tiling(tiling)
            .initial_layout(vk::ImageLayout::UNDEFINED)
            .usage(usage)
            .sharing_mode(vk::SharingMode::EXCLUSIVE)
            .samples(samples);

        let allocation_info = vk_mem::AllocationCreateInfo {
            required_flags: properties,
            ..Default::default()
        };

        let (image, allocation) = unsafe { allocator.create_image(&image_info, &allocation_info) }
            .map_vk(RenderError::CreateImage)?;

        Ok(Self {
            allocator,
            image,
            allocation,
            mip_levels,
        })
    }

    pub(crate) fn mip_levels(width: u32, height: u32) -> Option<u32> {
        if width == 0 || height == 0 {
            return None;
        }
        Some(cmp::max(width, height).ilog2() + 1)
    }

    pub(crate) fn level_count(&self) -> u32 {
        self.mip_levels
    }
}

impl Drop for Image {
    fn drop(&mut self) {
        unsafe {
            self.allocator
                .destroy_image(self.image, &mut self.allocation);
        }
    }
}

/// Owns an image and its view. Drop destroys the view before the image field.
pub struct ImageView {
    device: Arc<Device>,
    pub(crate) image: Image,
    pub(crate) view: vk::ImageView,
}

impl ImageView {
    pub fn new(
        device: &Arc<Device>,
        image: Image,
        format: vk::Format,
        aspect_flags: vk::ImageAspectFlags,
    ) -> VkResult<Self> {
        let view = create_image_view(
            device,
            image.image,
            format,
            aspect_flags,
            image.level_count(),
        )?;
        Ok(Self {
            device: Arc::clone(device),
            image,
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
    mip_levels: u32,
) -> VkResult<vk::ImageView> {
    let subresource_range = vk::ImageSubresourceRange::default()
        .aspect_mask(aspect_flags)
        .base_mip_level(0)
        .level_count(mip_levels)
        .base_array_layer(0)
        .layer_count(1);

    let image_view_info = vk::ImageViewCreateInfo::default()
        .image(image)
        .view_type(vk::ImageViewType::TYPE_2D)
        .format(format)
        .subresource_range(subresource_range);

    unsafe { device.create_image_view(&image_view_info, None) }
}

#[cfg(test)]
mod tests {
    use super::Image;

    #[test]
    fn single_texel_has_one_mip_level() {
        assert_eq!(Image::mip_levels(1, 1), Some(1));
    }

    #[test]
    fn counts_rectangular_and_non_power_of_two_textures() {
        assert_eq!(Image::mip_levels(3, 3), Some(2));
        assert_eq!(Image::mip_levels(5, 9), Some(4));
        assert_eq!(Image::mip_levels(1024, 1), Some(11));
        assert_eq!(Image::mip_levels(1, 1024), Some(11));
    }

    #[test]
    fn mip_count_does_not_round_through_floats() {
        assert_eq!(Image::mip_levels(33_554_431, 1), Some(25));
        assert_eq!(Image::mip_levels(u32::MAX, 1), Some(32));
    }

    #[test]
    fn zero_dimensions_have_no_mip_chain() {
        assert_eq!(Image::mip_levels(0, 0), None);
        assert_eq!(Image::mip_levels(0, 1), None);
        assert_eq!(Image::mip_levels(1, 0), None);
    }
}
