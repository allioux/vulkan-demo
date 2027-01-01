use crate::scene::TextureFormat;

/// A texture capability that an application declares before renderer initialization.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TextureRequirement {
    /// Upload and sample with linear filtering without generating mipmaps.
    /// Base-level-only textures of any dimensions use this requirement.
    Sampled(TextureFormat),
    /// `Sampled`, plus the transfer and linear-blit operations needed for mipmaps.
    /// This also permits base-level-only uploads of the same format.
    Mipmapped(TextureFormat),
}

impl TextureRequirement {
    pub(crate) fn format(self) -> TextureFormat {
        match self {
            Self::Sampled(format) | Self::Mipmapped(format) => format,
        }
    }

    pub(crate) fn mipmapped(self) -> bool {
        matches!(self, Self::Mipmapped(_))
    }
}

/// Application-specific capabilities required when the renderer is initialized.
///
/// These are additional to the renderer's fixed Vulkan 1.4, dynamic-rendering,
/// synchronization2, anisotropic-filtering, graphics-queue, and depth-attachment
/// requirements. Initialization validates exactly these texture requirements.
/// Using an undeclared texture capability is an error rather than silently
/// expanding the device requirements after initialization.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct RendererRequirements {
    pub textures: Vec<TextureRequirement>,
}
