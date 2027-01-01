use crate::error::{RenderError, Result};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum TextureFormat {
    Rgba8Unorm,
    Rgba8Srgb,
    Bgra8Unorm,
    Bgra8Srgb,
}

impl TextureFormat {
    pub(crate) const fn bytes_per_pixel(self) -> usize {
        match self {
            Self::Rgba8Unorm | Self::Rgba8Srgb | Self::Bgra8Unorm | Self::Bgra8Srgb => 4,
        }
    }
}

/// Tightly packed texels for a two-dimensional texture.
#[derive(Debug)]
pub struct TextureData {
    pub width: u32,
    pub height: u32,
    pub format: TextureFormat,
    pub pixels: Vec<u8>,
    /// Generate a full mipmap chain when the dimensions permit it. If false,
    /// the image has one level and needs no blit support, regardless of size.
    /// Multi-level uploads require a `Mipmapped` declaration; single-level
    /// uploads require `Sampled`, which `Mipmapped` also includes.
    pub generate_mipmaps: bool,
}

impl TextureData {
    pub(crate) fn validate(&self) -> Result<()> {
        if self.width == 0 || self.height == 0 {
            return Err(RenderError::ZeroTextureExtent);
        }

        let width = usize::try_from(self.width).map_err(RenderError::TextureWidthConversion)?;
        let height = usize::try_from(self.height).map_err(RenderError::TextureHeightConversion)?;
        let expected = self
            .format
            .bytes_per_pixel()
            .checked_mul(width)
            .and_then(|size| size.checked_mul(height))
            .ok_or(RenderError::TextureSizeOverflow)?;

        if self.pixels.len() != expected {
            return Err(RenderError::TextureDataLength {
                actual: self.pixels.len(),
                expected,
            });
        }
        Ok(())
    }

    pub(crate) fn validate_device_limits(&self, max_dimension: u32) -> Result<()> {
        if self.width > max_dimension || self.height > max_dimension {
            return Err(RenderError::TextureDimensionsExceedDeviceLimit {
                width: self.width,
                height: self.height,
                max_dimension,
            });
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texture(width: u32, height: u32, pixels: Vec<u8>) -> TextureData {
        TextureData {
            width,
            height,
            format: TextureFormat::Rgba8Srgb,
            pixels,
            generate_mipmaps: false,
        }
    }

    #[test]
    fn accepts_exact_packed_data() {
        assert!(texture(2, 2, vec![0; 16]).validate().is_ok());
    }

    #[test]
    fn rejects_zero_extents_and_incorrect_lengths() {
        assert!(matches!(
            texture(0, 1, Vec::new()).validate(),
            Err(RenderError::ZeroTextureExtent)
        ));
        assert!(matches!(
            texture(2, 2, vec![0; 15]).validate(),
            Err(RenderError::TextureDataLength {
                actual: 15,
                expected: 16
            })
        ));
    }

    #[test]
    fn accepts_dimensions_at_the_device_limit() {
        let data = texture(64, 64, vec![0; 64 * 64 * 4]);
        assert!(data.validate_device_limits(64).is_ok());
    }

    #[test]
    fn rejects_dimensions_above_the_device_limit() {
        assert!(matches!(
            texture(65, 64, vec![0; 65 * 64 * 4]).validate_device_limits(64),
            Err(RenderError::TextureDimensionsExceedDeviceLimit {
                width: 65,
                height: 64,
                max_dimension: 64
            })
        ));
        assert!(matches!(
            texture(64, 65, vec![0; 64 * 65 * 4]).validate_device_limits(64),
            Err(RenderError::TextureDimensionsExceedDeviceLimit {
                width: 64,
                height: 65,
                max_dimension: 64
            })
        ));
    }

    #[test]
    fn rejects_size_overflow() {
        assert!(matches!(
            texture(u32::MAX, u32::MAX, Vec::new()).validate(),
            Err(RenderError::TextureSizeOverflow)
        ));
    }
}
