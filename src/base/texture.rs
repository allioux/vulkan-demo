use std::error::Error;
use std::sync::Arc;

use ash::vk;

use crate::base::buffer::Buffer;
use crate::base::owners::CommandPool;
use crate::base::{Base, Image, ImageDescriptor, ImageView, TransitionImageLayoutDesc};

/// Tightly packed 8-bit RGBA/BGRA texels for a two-dimensional image.
///
/// `format` must be R8G8B8A8 or B8G8R8A8, in UNORM or SRGB form.
pub struct TextureData {
    pub pixels: Vec<u8>,
    pub extent: vk::Extent3D,
    pub format: vk::Format,
}

// Fields drop in declaration order: the view is destroyed before the image.
pub struct Texture {
    view: ImageView,
    _image: Image,
    layout: vk::ImageLayout,
}

impl Texture {
    pub fn view(&self) -> vk::ImageView {
        self.view.view
    }

    pub fn layout(&self) -> vk::ImageLayout {
        self.layout
    }
}

enum UploadSource {
    Staging(Buffer),
    Host(Vec<u8>),
}

struct PendingTexture {
    source: UploadSource,
    image: Image,
    extent: vk::Extent3D,
    format: vk::Format,
    layout: vk::ImageLayout,
}

impl PendingTexture {
    fn uses_host_copy(&self) -> bool {
        matches!(&self.source, UploadSource::Host(_))
    }
}

fn upload_host_textures(
    base: &Base,
    pending_textures: &[PendingTexture],
) -> Result<(), Box<dyn Error>> {
    let transitions: Vec<_> = pending_textures
        .iter()
        .filter(|pending| pending.uses_host_copy())
        .map(|pending| {
            vk::HostImageLayoutTransitionInfo::default()
                .image(pending.image.image)
                .old_layout(vk::ImageLayout::UNDEFINED)
                .new_layout(vk::ImageLayout::GENERAL)
                .subresource_range(
                    vk::ImageSubresourceRange::default()
                        .aspect_mask(vk::ImageAspectFlags::COLOR)
                        .base_mip_level(0)
                        .level_count(1)
                        .base_array_layer(0)
                        .layer_count(1),
                )
        })
        .collect();

    if transitions.is_empty() {
        return Ok(());
    }

    let device = &base.device_data.device;
    unsafe {
        device.transition_image_layout(&transitions)?;
    }

    for pending in pending_textures
        .iter()
        .filter(|pending| pending.uses_host_copy())
    {
        let UploadSource::Host(pixels) = &pending.source else {
            continue;
        };
        let region = vk::MemoryToImageCopy::default()
            .host_pointer(pixels.as_ptr().cast())
            .memory_row_length(0)
            .memory_image_height(0)
            .image_subresource(
                vk::ImageSubresourceLayers::default()
                    .aspect_mask(vk::ImageAspectFlags::COLOR)
                    .mip_level(0)
                    .base_array_layer(0)
                    .layer_count(1),
            )
            .image_offset(vk::Offset3D { x: 0, y: 0, z: 0 })
            .image_extent(pending.extent);
        let copy_info = vk::CopyMemoryToImageInfo::default()
            .dst_image(pending.image.image)
            .dst_image_layout(vk::ImageLayout::GENERAL)
            .regions(std::slice::from_ref(&region));

        unsafe {
            device.copy_memory_to_image(&copy_info)?;
        }
    }

    Ok(())
}

fn validate_texture_data(data: &TextureData) -> Result<(), Box<dyn Error>> {
    if data.extent.width == 0 || data.extent.height == 0 || data.extent.depth == 0 {
        return Err("Texture extent must be nonzero".into());
    }
    if data.extent.depth != 1 {
        return Err("Only two-dimensional textures are supported".into());
    }

    let bytes_per_texel = match data.format {
        vk::Format::R8G8B8A8_UNORM
        | vk::Format::R8G8B8A8_SRGB
        | vk::Format::B8G8R8A8_UNORM
        | vk::Format::B8G8R8A8_SRGB => 4usize,
        _ => {
            return Err(format!(
                "Texture format {} does not have a supported packed layout",
                data.format.as_raw()
            )
            .into())
        }
    };
    let width = usize::try_from(data.extent.width)?;
    let height = usize::try_from(data.extent.height)?;
    let depth = usize::try_from(data.extent.depth)?;
    let expected_len = bytes_per_texel
        .checked_mul(width)
        .and_then(|size| size.checked_mul(height))
        .and_then(|size| size.checked_mul(depth))
        .ok_or("Texture byte size overflows addressable memory")?;

    if data.pixels.len() != expected_len {
        return Err(format!(
            "Texture has {} data bytes; expected {expected_len}",
            data.pixels.len()
        )
        .into());
    }

    Ok(())
}

fn create_texture_image(
    base: &Base,
    data: &TextureData,
    usage: vk::ImageUsageFlags,
) -> Result<Image, Box<dyn Error>> {
    base.create_image(ImageDescriptor {
        extent: data.extent,
        format: data.format,
        tiling: vk::ImageTiling::OPTIMAL,
        usage,
        properties: vk::MemoryPropertyFlags::DEVICE_LOCAL,
    })
}

fn create_staging_buffer(base: &Base, data: &TextureData) -> Result<Buffer, Box<dyn Error>> {
    let allocator = base.device_data.allocator()?;
    let buffer_size = vk::DeviceSize::try_from(data.pixels.len())?;
    let mut staging_buffer = Buffer::new(
        Arc::clone(allocator),
        buffer_size,
        vk::BufferUsageFlags::TRANSFER_SRC,
        vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
    )?;

    let destination = staging_buffer.map_memory::<u8>()?;
    unsafe {
        std::ptr::copy_nonoverlapping(data.pixels.as_ptr(), destination, data.pixels.len());
    }
    staging_buffer.unmap_memory();

    Ok(staging_buffer)
}

pub fn upload_textures(
    base: &Base,
    command_pool: &Arc<CommandPool>,
    texture_data: Vec<TextureData>,
) -> Result<Vec<Texture>, Box<dyn Error>> {
    if texture_data.is_empty() {
        return Ok(Vec::new());
    }

    let mut pending_textures = Vec::with_capacity(texture_data.len());

    for data in texture_data {
        validate_texture_data(&data)?;

        let host_image = if base.supports_host_image_copy(data.format) {
            match create_texture_image(
                base,
                &data,
                vk::ImageUsageFlags::SAMPLED | vk::ImageUsageFlags::HOST_TRANSFER,
            ) {
                Ok(image) => Some(image),
                // HOST_TRANSFER can restrict the compatible memory types. VMA destroys
                // the image when allocation fails, so this texture can safely use staging.
                Err(error)
                    if error.downcast_ref::<vk::Result>()
                        == Some(&vk::Result::ERROR_FEATURE_NOT_PRESENT) =>
                {
                    None
                }
                Err(error) => return Err(error),
            }
        } else {
            None
        };

        let use_host_copy = host_image.is_some();
        let image = match host_image {
            Some(image) => image,
            None => create_texture_image(
                base,
                &data,
                vk::ImageUsageFlags::TRANSFER_DST | vk::ImageUsageFlags::SAMPLED,
            )?,
        };
        let source = if use_host_copy {
            UploadSource::Host(data.pixels)
        } else {
            UploadSource::Staging(create_staging_buffer(base, &data)?)
        };

        pending_textures.push(PendingTexture {
            source,
            image,
            extent: data.extent,
            format: data.format,
            layout: if use_host_copy {
                vk::ImageLayout::GENERAL
            } else {
                vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL
            },
        });
    }

    upload_host_textures(base, &pending_textures)?;

    if pending_textures
        .iter()
        .any(|pending| !pending.uses_host_copy())
    {
        let to_transfer = TransitionImageLayoutDesc::from_layouts(
            vk::ImageLayout::UNDEFINED,
            vk::ImageLayout::TRANSFER_DST_OPTIMAL,
        )?;
        let to_shader_read = TransitionImageLayoutDesc::from_layouts(
            vk::ImageLayout::TRANSFER_DST_OPTIMAL,
            vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
        )?;

        let command_buffer = base.begin_single_time_commands(command_pool)?;
        for pending in pending_textures
            .iter()
            .filter(|pending| !pending.uses_host_copy())
        {
            let UploadSource::Staging(staging_buffer) = &pending.source else {
                continue;
            };
            base.transition_image_layout(
                command_buffer.handle(),
                pending.image.image,
                vk::ImageAspectFlags::COLOR,
                to_transfer,
            );
            base.record_copy_buffer_to_image(
                command_buffer.handle(),
                staging_buffer,
                pending.image.image,
                pending.extent,
            );
            base.transition_image_layout(
                command_buffer.handle(),
                pending.image.image,
                vk::ImageAspectFlags::COLOR,
                to_shader_read,
            );
        }
        base.end_single_time_commands(command_buffer)?;
    }

    pending_textures
        .into_iter()
        .map(|pending| {
            let PendingTexture {
                source,
                image,
                format,
                layout,
                ..
            } = pending;
            drop(source);

            let view = ImageView::new(
                &base.device_data.device,
                image.image,
                format,
                vk::ImageAspectFlags::COLOR,
            )?;
            Ok(Texture {
                view,
                _image: image,
                layout,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texture_data(
        pixels: Vec<u8>,
        width: u32,
        height: u32,
        depth: u32,
        format: vk::Format,
    ) -> TextureData {
        TextureData {
            pixels,
            extent: vk::Extent3D {
                width,
                height,
                depth,
            },
            format,
        }
    }

    #[test]
    fn accepts_exact_packed_rgba_data() {
        let data = texture_data(vec![0; 16], 2, 2, 1, vk::Format::R8G8B8A8_SRGB);
        assert!(validate_texture_data(&data).is_ok());
    }

    #[test]
    fn rejects_an_incorrect_data_length() {
        let data = texture_data(vec![0; 15], 2, 2, 1, vk::Format::R8G8B8A8_SRGB);
        assert!(validate_texture_data(&data).is_err());
    }

    #[test]
    fn rejects_non_2d_and_zero_extents() {
        let non_2d = texture_data(vec![0; 8], 1, 1, 2, vk::Format::R8G8B8A8_UNORM);
        let zero_extent = texture_data(Vec::new(), 0, 1, 1, vk::Format::R8G8B8A8_UNORM);
        assert!(validate_texture_data(&non_2d).is_err());
        assert!(validate_texture_data(&zero_extent).is_err());
    }

    #[test]
    fn rejects_formats_without_a_validated_packed_layout() {
        let data = texture_data(vec![0; 16], 1, 1, 1, vk::Format::R32G32B32A32_SFLOAT);
        assert!(validate_texture_data(&data).is_err());
    }

    #[test]
    fn rejects_data_size_overflow() {
        let data = texture_data(
            Vec::new(),
            u32::MAX,
            u32::MAX,
            1,
            vk::Format::R8G8B8A8_UNORM,
        );
        assert!(validate_texture_data(&data).is_err());
    }
}
