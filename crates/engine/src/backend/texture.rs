use std::sync::Arc;

use super::capabilities;
use ash::vk;

use crate::backend::buffer::Buffer;
use crate::backend::objects::CommandPool;
use crate::backend::{Base, Image, ImageDescriptor, ImageView, TransitionImageLayoutDesc};
use crate::error::{RenderError, Result, VkResultExt};
use crate::requirements::TextureRequirement;
use crate::scene::TextureData;

pub struct Texture {
    view: ImageView,
    layout: vk::ImageLayout,
}

impl Texture {
    pub fn view(&self) -> vk::ImageView {
        self.view.view
    }

    pub fn layout(&self) -> vk::ImageLayout {
        self.layout
    }

    pub fn level_count(&self) -> u32 {
        self.view.image.level_count()
    }
}

struct PendingTexture {
    staging_buffer: Buffer,
    image: Image,
    extent: vk::Extent3D,
    format: vk::Format,
}

fn upload_staged_textures(
    base: &Base,
    command_pool: &Arc<CommandPool>,
    pending_textures: &[PendingTexture],
) -> Result<()> {
    if pending_textures.is_empty() {
        return Ok(());
    }

    let command_buffer = base
        .begin_single_time_commands(command_pool)
        .map_vk(RenderError::BeginTextureUpload)?;
    for pending in pending_textures {
        let image = pending.image.image;
        let mip_levels = pending.image.level_count();
        base.transition_image_layout(
            command_buffer.handle(),
            image,
            vk::ImageAspectFlags::COLOR,
            TransitionImageLayoutDesc::UNDEFINED_TO_TRANSFER_DST,
            mip_levels,
        );
        base.record_copy_buffer_to_image(
            command_buffer.handle(),
            &pending.staging_buffer,
            image,
            pending.extent,
        );
        generate_mipmaps(
            base,
            command_buffer.handle(),
            image,
            pending.extent.width,
            pending.extent.height,
            mip_levels,
            vk::ImageAspectFlags::COLOR,
        )?;
    }
    base.end_single_time_commands(command_buffer)
        .map_vk(RenderError::EndTextureUpload)
}

fn texture_usage(mip_levels: u32) -> vk::ImageUsageFlags {
    let mut usage = vk::ImageUsageFlags::TRANSFER_DST | vk::ImageUsageFlags::SAMPLED;
    if mip_levels > 1 {
        usage |= vk::ImageUsageFlags::TRANSFER_SRC;
    }
    usage
}

fn upload_mip_levels(width: u32, height: u32, generate_mipmaps: bool) -> Option<u32> {
    let full_chain = Image::mip_levels(width, height)?;
    Some(if generate_mipmaps { full_chain } else { 1 })
}

fn prepare_texture(base: &Base, data: TextureData) -> Result<PendingTexture> {
    let extent = vk::Extent3D {
        width: data.width,
        height: data.height,
        depth: 1,
    };
    let format = capabilities::vulkan_format(data.format);
    let mip_levels = upload_mip_levels(extent.width, extent.height, data.generate_mipmaps)
        .ok_or(RenderError::ZeroTextureExtent)?;
    let requirement = if mip_levels > 1 {
        TextureRequirement::Mipmapped(data.format)
    } else {
        TextureRequirement::Sampled(data.format)
    };
    capabilities::validate_texture_declaration(
        requirement,
        base.device_data.texture_declaration(data.format),
    )?;

    let image = base.create_image(ImageDescriptor {
        extent,
        format,
        tiling: vk::ImageTiling::OPTIMAL,
        usage: texture_usage(mip_levels),
        properties: vk::MemoryPropertyFlags::DEVICE_LOCAL,
        mip_levels,
        samples: vk::SampleCountFlags::TYPE_1,
    })?;
    let staging_buffer = base.create_staging_buffer(&data.pixels)?;

    Ok(PendingTexture {
        staging_buffer,
        image,
        extent,
        format,
    })
}

/// Uploads textures whose data the caller has already validated.
pub fn upload_textures(
    base: &Base,
    command_pool: &Arc<CommandPool>,
    texture_data: Vec<TextureData>,
) -> Result<Vec<Texture>> {
    let pending_textures = texture_data
        .into_iter()
        .map(|data| prepare_texture(base, data))
        .collect::<Result<Vec<_>>>()?;

    upload_staged_textures(base, command_pool, &pending_textures)?;

    pending_textures
        .into_iter()
        .map(|pending| {
            let view = ImageView::new(
                &base.device_data.device,
                pending.image,
                pending.format,
                vk::ImageAspectFlags::COLOR,
            )
            .map_vk(RenderError::CreateImageView)?;
            Ok(Texture {
                view,
                layout: vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
            })
        })
        .collect()
}

fn halve_dimension(dimension: i32) -> i32 {
    (dimension / 2).max(1)
}

/// Records the blit chain for an image whose levels are all in
/// `TRANSFER_DST_OPTIMAL`. Level zero must already contain the uploaded texels.
fn generate_mipmaps(
    base: &Base,
    command_buffer: vk::CommandBuffer,
    image: vk::Image,
    width: u32,
    height: u32,
    mip_levels: u32,
    aspect_mask: vk::ImageAspectFlags,
) -> Result<()> {
    if mip_levels == 0 {
        return Ok(());
    }

    let mut src_width = i32::try_from(width)
        .map_err(RenderError::TextureWidthConversion)?
        .max(1);
    let mut src_height = i32::try_from(height)
        .map_err(RenderError::TextureHeightConversion)?
        .max(1);

    for level in 1..mip_levels {
        base.transition_image_layout_range(
            command_buffer,
            image,
            aspect_mask,
            TransitionImageLayoutDesc::TRANSFER_DST_TO_TRANSFER_SRC,
            level - 1,
            1,
        );

        let dst_width = halve_dimension(src_width);
        let dst_height = halve_dimension(src_height);
        let blit = vk::ImageBlit::default()
            .src_subresource(
                vk::ImageSubresourceLayers::default()
                    .aspect_mask(aspect_mask)
                    .mip_level(level - 1)
                    .base_array_layer(0)
                    .layer_count(1),
            )
            .src_offsets([
                vk::Offset3D { x: 0, y: 0, z: 0 },
                vk::Offset3D {
                    x: src_width,
                    y: src_height,
                    z: 1,
                },
            ])
            .dst_subresource(
                vk::ImageSubresourceLayers::default()
                    .aspect_mask(aspect_mask)
                    .mip_level(level)
                    .base_array_layer(0)
                    .layer_count(1),
            )
            .dst_offsets([
                vk::Offset3D { x: 0, y: 0, z: 0 },
                vk::Offset3D {
                    x: dst_width,
                    y: dst_height,
                    z: 1,
                },
            ]);

        unsafe {
            base.device_data.device.cmd_blit_image(
                command_buffer,
                image,
                vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
                image,
                vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                &[blit],
                vk::Filter::LINEAR,
            );
        }

        base.transition_image_layout_range(
            command_buffer,
            image,
            aspect_mask,
            TransitionImageLayoutDesc::TRANSFER_SRC_TO_SHADER_READ,
            level - 1,
            1,
        );
        src_width = dst_width;
        src_height = dst_height;
    }

    base.transition_image_layout_range(
        command_buffer,
        image,
        aspect_mask,
        TransitionImageLayoutDesc::TRANSFER_DST_TO_SHADER_READ,
        mip_levels - 1,
        1,
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use ash::vk;

    use super::{halve_dimension, texture_usage, upload_mip_levels};

    #[test]
    fn transfer_src_is_only_used_for_mipmap_generation() {
        let single_level = texture_usage(1);
        assert!(
            single_level.contains(vk::ImageUsageFlags::TRANSFER_DST | vk::ImageUsageFlags::SAMPLED)
        );
        assert!(!single_level.contains(vk::ImageUsageFlags::TRANSFER_SRC));

        let mipmapped = texture_usage(2);
        assert!(mipmapped.contains(vk::ImageUsageFlags::TRANSFER_SRC));
    }

    #[test]
    fn upload_mip_levels_honors_the_generation_choice() {
        assert_eq!(upload_mip_levels(1024, 512, false), Some(1));
        assert_eq!(upload_mip_levels(1024, 512, true), Some(11));
        assert_eq!(upload_mip_levels(1, 1, true), Some(1));

        for generate_mipmaps in [false, true] {
            assert_eq!(upload_mip_levels(0, 512, generate_mipmaps), None);
            assert_eq!(upload_mip_levels(512, 0, generate_mipmaps), None);
        }
    }

    #[test]
    fn dimension_halving_handles_rectangular_and_one_pixel_axes() {
        let mut extent = (13, 5);
        let mut levels = vec![extent];
        for _ in 1..4 {
            extent = (halve_dimension(extent.0), halve_dimension(extent.1));
            levels.push(extent);
        }

        assert_eq!(levels, vec![(13, 5), (6, 2), (3, 1), (1, 1)]);
        assert_eq!(halve_dimension(1), 1);
    }
}
