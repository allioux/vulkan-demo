use std::sync::Arc;

use ash::vk;

use crate::backend::vulkan::{Base, Texture, TextureData, objects::CommandPool, upload_textures};
use crate::error::Result;
use crate::scene::{TextureData as SceneTextureData, TextureFormat};

pub(crate) struct GpuTexture {
    texture: Texture,
}

impl GpuTexture {
    pub(crate) fn new_batch(
        base: &Base,
        command_pool: &Arc<CommandPool>,
        data: Vec<SceneTextureData>,
    ) -> Result<Vec<Self>> {
        let data = data
            .into_iter()
            .map(|data| {
                let SceneTextureData {
                    width,
                    height,
                    format,
                    pixels,
                } = data;
                TextureData {
                    pixels,
                    extent: vk::Extent3D {
                        width,
                        height,
                        depth: 1,
                    },
                    format: texture_format(format),
                }
            })
            .collect();
        let textures = upload_textures(base, command_pool, data)?;
        Ok(textures
            .into_iter()
            .map(|texture| Self { texture })
            .collect())
    }

    pub(crate) fn view(&self) -> vk::ImageView {
        self.texture.view()
    }

    pub(crate) fn layout(&self) -> vk::ImageLayout {
        self.texture.layout()
    }
}

fn texture_format(format: TextureFormat) -> vk::Format {
    match format {
        TextureFormat::Rgba8Unorm => vk::Format::R8G8B8A8_UNORM,
        TextureFormat::Rgba8Srgb => vk::Format::R8G8B8A8_SRGB,
        TextureFormat::Bgra8Unorm => vk::Format::B8G8R8A8_UNORM,
        TextureFormat::Bgra8Srgb => vk::Format::B8G8R8A8_SRGB,
    }
}
