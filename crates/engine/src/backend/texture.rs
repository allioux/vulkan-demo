use std::sync::Arc;

use ash::vk;

use crate::backend::buffer::Buffer;
use crate::backend::objects::CommandPool;
use crate::backend::{Base, Image, ImageDescriptor, ImageView, TransitionImageLayoutDesc};
use crate::error::{RenderError, Result, VkResultExt};
use crate::scene::{TextureData, TextureFormat};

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
}

fn vulkan_format(format: TextureFormat) -> vk::Format {
    match format {
        TextureFormat::Rgba8Unorm => vk::Format::R8G8B8A8_UNORM,
        TextureFormat::Rgba8Srgb => vk::Format::R8G8B8A8_SRGB,
        TextureFormat::Bgra8Unorm => vk::Format::B8G8R8A8_UNORM,
        TextureFormat::Bgra8Srgb => vk::Format::B8G8R8A8_SRGB,
    }
}

fn upload_host_textures(base: &Base, pending_textures: &[PendingTexture]) -> Result<()> {
    let host_textures: Vec<_> = pending_textures
        .iter()
        .filter_map(|pending| match &pending.source {
            UploadSource::Host(pixels) => Some((pending, pixels)),
            UploadSource::Staging(_) => None,
        })
        .collect();
    if host_textures.is_empty() {
        return Ok(());
    }

    let transitions: Vec<_> = host_textures
        .iter()
        .map(|(pending, _)| {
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
    let device = &base.device_data.device;
    unsafe {
        device
            .transition_image_layout(&transitions)
            .map_vk(RenderError::TransitionHostImageLayout)?;
    }

    for (pending, pixels) in host_textures {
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
            device
                .copy_memory_to_image(&copy_info)
                .map_vk(RenderError::CopyHostImage)?;
        }
    }

    Ok(())
}

fn upload_staged_textures(
    base: &Base,
    command_pool: &Arc<CommandPool>,
    pending_textures: &[PendingTexture],
) -> Result<()> {
    let staged_textures: Vec<_> = pending_textures
        .iter()
        .filter_map(|pending| match &pending.source {
            UploadSource::Staging(buffer) => Some((pending, buffer)),
            UploadSource::Host(_) => None,
        })
        .collect();
    if staged_textures.is_empty() {
        return Ok(());
    }

    let command_buffer = base
        .begin_single_time_commands(command_pool)
        .map_vk(RenderError::BeginTextureUpload)?;
    for (pending, staging_buffer) in staged_textures {
        let image = pending.image.image;
        base.transition_image_layout(
            command_buffer.handle(),
            image,
            vk::ImageAspectFlags::COLOR,
            TransitionImageLayoutDesc::UNDEFINED_TO_TRANSFER_DST,
        );
        base.record_copy_buffer_to_image(
            command_buffer.handle(),
            staging_buffer,
            image,
            pending.extent,
        );
        base.transition_image_layout(
            command_buffer.handle(),
            image,
            vk::ImageAspectFlags::COLOR,
            TransitionImageLayoutDesc::TRANSFER_DST_TO_SHADER_READ,
        );
    }
    base.end_single_time_commands(command_buffer)
        .map_vk(RenderError::EndTextureUpload)
}

fn prepare_texture(base: &Base, data: TextureData) -> Result<PendingTexture> {
    let extent = vk::Extent3D {
        width: data.width,
        height: data.height,
        depth: 1,
    };
    let format = vulkan_format(data.format);
    let create_image = |usage| {
        base.create_image(ImageDescriptor {
            extent,
            format,
            tiling: vk::ImageTiling::OPTIMAL,
            usage: usage | vk::ImageUsageFlags::SAMPLED,
            properties: vk::MemoryPropertyFlags::DEVICE_LOCAL,
        })
    };

    if base.supports_host_image_copy(format) {
        match create_image(vk::ImageUsageFlags::HOST_TRANSFER) {
            Ok(image) => {
                return Ok(PendingTexture {
                    source: UploadSource::Host(data.pixels),
                    image,
                    extent,
                    format,
                });
            }
            // HOST_TRANSFER can restrict the compatible memory types. VMA destroys
            // the image when allocation fails, so this texture can safely use staging.
            Err(RenderError::CreateImage(error))
                if error.result() == vk::Result::ERROR_FEATURE_NOT_PRESENT => {}
            Err(error) => return Err(error),
        }
    }

    Ok(PendingTexture {
        image: create_image(vk::ImageUsageFlags::TRANSFER_DST)?,
        source: UploadSource::Staging(base.create_staging_buffer(&data.pixels)?),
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

    upload_host_textures(base, &pending_textures)?;
    upload_staged_textures(base, command_pool, &pending_textures)?;

    pending_textures
        .into_iter()
        .map(|pending| {
            let layout = match pending.source {
                UploadSource::Host(_) => vk::ImageLayout::GENERAL,
                UploadSource::Staging(_) => vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
            };
            let view = ImageView::new(
                &base.device_data.device,
                pending.image,
                pending.format,
                vk::ImageAspectFlags::COLOR,
            )
            .map_vk(RenderError::CreateImageView)?;
            Ok(Texture { view, layout })
        })
        .collect()
}
