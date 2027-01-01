use std::error::Error as StdError;
use std::ffi::NulError;
use std::fmt;
use std::num::TryFromIntError;

use ash::vk;

use crate::requirements::TextureRequirement;
use crate::scene::{
    MaterialId, MeshId, ObjectId, ShaderInterface, ShaderProgramId, TextureId, UiTextureId,
};

/// A Vulkan status code without exposing the backend type in the public API.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VulkanError(vk::Result);

impl VulkanError {
    pub(crate) fn new(error: vk::Result) -> Self {
        Self(error)
    }

    /// Returns the raw Vulkan status code.
    pub fn code(self) -> i32 {
        self.0.as_raw()
    }

    pub(crate) fn result(self) -> vk::Result {
        self.0
    }
}

impl fmt::Display for VulkanError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

impl StdError for VulkanError {}

/// A shader-reflection failure reported with a static message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReflectionError(&'static str);

impl ReflectionError {
    pub(crate) fn new(message: &'static str) -> Self {
        Self(message)
    }
}

impl fmt::Display for ReflectionError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.0)
    }
}

impl StdError for ReflectionError {}

pub type Result<T> = std::result::Result<T, RenderError>;

/// Errors produced by the rendering library, grouped by the failed operation.
#[derive(Clone, Debug, thiserror::Error)]
pub enum RenderError {
    #[error("Invalid mesh ID: {0:?}")]
    InvalidMeshId(MeshId),
    #[error("Invalid texture ID: {0:?}")]
    InvalidTextureId(TextureId),
    #[error("Invalid material ID: {0:?}")]
    InvalidMaterialId(MaterialId),
    #[error("Invalid shader program ID: {0:?}")]
    InvalidShaderProgramId(ShaderProgramId),
    #[error("Invalid object ID: {0:?}")]
    InvalidObjectId(ObjectId),
    #[error("Cannot destroy mesh {0:?}: it is still referenced by an object")]
    MeshStillReferenced(MeshId),
    #[error("Cannot destroy texture {0:?}: it is still referenced by a material")]
    TextureStillReferenced(TextureId),
    #[error("Invalid user-interface texture ID: {0:?}")]
    InvalidUiTextureId(UiTextureId),
    #[error("Cannot destroy user-interface texture {0:?}: the current frame uses it")]
    UiTextureStillReferenced(UiTextureId),
    #[error("A user-interface index is outside its buffer")]
    UiIndexOutOfBounds,
    #[error("Cannot destroy material {0:?}: it is still referenced by an object")]
    MaterialStillReferenced(MaterialId),
    #[error("Cannot destroy shader program {0:?}: it is still referenced by a material")]
    ShaderProgramStillReferenced(ShaderProgramId),

    #[error("Mesh has no vertices")]
    NoMeshVertices,
    #[error("Mesh has no indices")]
    NoMeshIndices,
    #[error("Mesh index {index} is out of bounds for {vertex_count} vertices")]
    MeshIndexOutOfBounds { index: u32, vertex_count: usize },
    #[error("Mesh index count does not fit in u32: {0}")]
    MeshIndexCountConversion(#[source] TryFromIntError),
    #[error("Mesh vertex buffer size overflows addressable memory")]
    MeshBufferSizeOverflow,
    #[error("Mesh has {actual} lightmap texture coordinates for {expected} vertices")]
    LightmapTexCoordCount { actual: usize, expected: usize },
    #[error("Mesh lightmap texture coordinates contain a non-finite value")]
    NonFiniteLightmapTexCoords,
    #[error("Mesh {mesh:?} with material {material:?} requires lightmap texture coordinates")]
    MissingLightmapTexCoords { mesh: MeshId, material: MaterialId },
    #[error("Material lightmap scale must be finite and positive, got {0}")]
    InvalidLightmapScale(f32),
    #[error("Material base-color RGB is non-finite after lightmap scaling: {0:?}")]
    NonFiniteMaterialColorFactor([f32; 4]),
    #[error("Shader program {program:?} uses {actual:?}, but the material requires {expected:?}")]
    MaterialProgramInterfaceMismatch {
        program: ShaderProgramId,
        expected: ShaderInterface,
        actual: ShaderInterface,
    },

    #[error("Invalid vertex shader byte length {actual}; expected a nonzero multiple of 4")]
    InvalidVertexShaderLength { actual: usize },
    #[error("Invalid fragment shader byte length {actual}; expected a nonzero multiple of 4")]
    InvalidFragmentShaderLength { actual: usize },
    #[error("Vertex shader entry point must not be empty")]
    EmptyVertexShaderEntryPoint,
    #[error("Fragment shader entry point must not be empty")]
    EmptyFragmentShaderEntryPoint,
    #[error("Entry point {requested:?} was not found in the vertex shader")]
    VertexShaderEntryPointNotFound { requested: String },
    #[error("Entry point {requested:?} was not found in the fragment shader")]
    FragmentShaderEntryPointNotFound { requested: String },
    #[error("Vertex shader does not use the selected shader interface")]
    UnsupportedVertexShaderInterface,
    #[error("Fragment shader does not use the selected shader interface")]
    UnsupportedFragmentShaderInterface,

    #[error("Camera contains a non-finite value")]
    NonFiniteCamera,
    #[error("Camera field of view must be between 0 and pi radians, got {0}")]
    InvalidCameraFieldOfView(f32),
    #[error(
        "Camera near plane must be positive and less than far plane; got near {near}, far {far}"
    )]
    InvalidCameraClipPlanes { near: f32, far: f32 },
    #[error(
        "Camera eye and target must differ, and up must be nonzero and not parallel to the view"
    )]
    DegenerateCamera,
    #[error("Camera aspect ratio must be finite and positive, got {0}")]
    InvalidCameraAspectRatio(f32),

    #[error("Cannot initialize Vulkan with a zero-sized window")]
    ZeroWindowExtent,
    #[error("Failed to enumerate the Vulkan instance version: {0}")]
    EnumerateInstanceVersion(#[source] VulkanError),
    #[error("Failed to enumerate Vulkan instance layers: {0}")]
    EnumerateInstanceLayerProperties(#[source] VulkanError),
    #[error("Failed to get the window display handle: {0}")]
    GetDisplayHandle(#[source] winit::raw_window_handle::HandleError),
    #[error("Failed to enumerate required window extensions: {0}")]
    EnumerateRequiredExtensions(#[source] VulkanError),
    #[error("Failed to enumerate Vulkan instance extensions: {0}")]
    EnumerateInstanceExtensionProperties(#[source] VulkanError),
    #[error("Failed to create the Vulkan instance: {0}")]
    CreateInstance(#[source] VulkanError),
    #[error("Failed to create the Vulkan debug-utils messenger: {0}")]
    CreateDebugUtilsMessenger(#[source] VulkanError),
    #[error("Vulkan debug-utils reported error(s):\n{0}")]
    ValidationFailed(String),
    #[error("Failed to create the surface factory: {0}")]
    CreateSurfaceFactory(#[source] VulkanError),
    #[error("Failed to get the window handle: {0}")]
    GetWindowHandle(#[source] winit::raw_window_handle::HandleError),
    #[error("Failed to create the Vulkan surface: {0}")]
    CreateSurface(#[source] VulkanError),
    #[error("Failed to enumerate Vulkan physical devices: {0}")]
    EnumeratePhysicalDevices(#[source] VulkanError),
    #[error("Failed to enumerate Vulkan device extensions: {0}")]
    EnumerateDeviceExtensionProperties(#[source] VulkanError),
    #[error("Failed to query Vulkan surface support: {0}")]
    GetPhysicalDeviceSurfaceSupport(#[source] VulkanError),
    #[error(
        "Could not find a Vulkan 1.4 device with the required extensions, features, and queue support."
    )]
    NoSuitableDevice,
    #[error("Failed to create the Vulkan device: {0}")]
    CreateDevice(#[source] VulkanError),
    #[error("Failed to create the VMA allocator: {0}")]
    CreateAllocator(#[source] VulkanError),
    #[error("Failed to get Vulkan surface formats: {0}")]
    GetSurfaceFormats(#[source] VulkanError),
    #[error("The surface reported no supported formats")]
    NoSurfaceFormats,
    #[error("Failed to get Vulkan surface capabilities: {0}")]
    GetSurfaceCapabilities(#[source] VulkanError),
    #[error("Failed to get Vulkan image format properties: {0}")]
    GetImageFormatProperties(#[source] VulkanError),
    #[error("The selected color and depth formats have no common sample count")]
    NoSupportedSampleCount,
    #[error("Cannot initialize Vulkan with a zero surface extent")]
    ZeroSurfaceExtent,
    #[error("Failed to get Vulkan surface present modes: {0}")]
    GetSurfacePresentModes(#[source] VulkanError),
    #[error("Failed to create the Vulkan swapchain: {0}")]
    CreateSwapchain(#[source] VulkanError),
    #[error("Failed to enumerate swapchain images: {0}")]
    EnumerateSwapchainImages(#[source] VulkanError),
    #[error("Failed to create a swapchain image view: {0}")]
    CreateSwapchainImageView(#[source] VulkanError),

    #[error("Failed to create a Vulkan buffer: {0}")]
    CreateBuffer(#[source] VulkanError),
    #[error("Buffer is already mapped")]
    BufferAlreadyMapped,
    #[error("Failed to map a Vulkan buffer: {0}")]
    MapBuffer(#[source] VulkanError),
    #[error("Vulkan mapped a buffer to a null pointer")]
    MappedBufferNullPointer,
    #[error("Mapped buffer address {address} is not aligned to {required_alignment} bytes")]
    MappedBufferMisalignedPointer {
        address: usize,
        required_alignment: usize,
    },
    #[error("Mapped buffer copy size overflows addressable memory")]
    MappedBufferCopySizeOverflow,
    #[error(
        "Mapped buffer copy of {source_bytes} bytes exceeds the allocation size of {allocation_size} bytes"
    )]
    MappedBufferCopyOutOfBounds {
        source_bytes: u64,
        allocation_size: u64,
    },
    #[error("Failed to create a Vulkan image: {0}")]
    CreateImage(#[source] VulkanError),
    #[error("Failed to create a Vulkan image view: {0}")]
    CreateImageView(#[source] VulkanError),
    #[error("Failed to create the Vulkan graphics pipeline: {0}")]
    CreateGraphicsPipelines(#[source] VulkanError),
    #[error("Vulkan returned no graphics pipeline")]
    NoGraphicsPipeline,
    #[error("Failed to find a supported format.")]
    NoSupportedFormat,
    #[error("Failed to begin a Vulkan command buffer: {0}")]
    BeginCommandBuffer(#[source] VulkanError),
    #[error("Failed to end a Vulkan command buffer: {0}")]
    EndCommandBuffer(#[source] VulkanError),
    #[error("Failed to copy a Vulkan buffer: {0}")]
    CopyBuffer(#[source] VulkanError),
    #[error("Failed to wait for the device during swapchain recreation: {0}")]
    RecreateDeviceWaitIdle(#[source] VulkanError),
    #[error("Failed to get surface capabilities during swapchain recreation: {0}")]
    GetRecreateSurfaceCapabilities(#[source] VulkanError),

    #[error("Texture extent must be nonzero")]
    ZeroTextureExtent,
    #[error(
        "Texture dimensions {width}x{height} exceed the device limit of {max_dimension} for 2D images"
    )]
    TextureDimensionsExceedDeviceLimit {
        width: u32,
        height: u32,
        max_dimension: u32,
    },
    #[error("Texture width does not fit in memory: {0}")]
    TextureWidthConversion(#[source] TryFromIntError),
    #[error("Texture height does not fit in memory: {0}")]
    TextureHeightConversion(#[source] TryFromIntError),
    #[error("Texture byte size overflows addressable memory")]
    TextureSizeOverflow,
    #[error("Texture has {actual} data bytes; expected {expected}")]
    TextureDataLength { actual: usize, expected: usize },
    #[error("Failed to begin texture-upload commands: {0}")]
    BeginTextureUpload(#[source] VulkanError),
    #[error("Failed to submit texture-upload commands: {0}")]
    EndTextureUpload(#[source] VulkanError),
    #[error("Texture format {0:?} does not support the required sampling and transfer operations")]
    TextureFormatUnsupported(vk::Format),
    #[error("Texture format {0:?} does not support linear blit mipmap generation")]
    MipmapGenerationUnsupported(vk::Format),
    #[error("Texture requirement {0:?} was not declared at renderer initialization")]
    TextureRequirementNotDeclared(TextureRequirement),
    #[error("Vulkan returned no uploaded texture")]
    NoUploadedTexture,

    #[error("Failed to reflect the vertex shader: {0}")]
    ReflectVertexShader(#[source] ReflectionError),
    #[error("Failed to reflect the fragment shader: {0}")]
    ReflectFragmentShader(#[source] ReflectionError),
    #[error("Failed to create a Vulkan shader module: {0}")]
    CreateShaderModule(#[source] VulkanError),
    #[error("The vertex shader entry point contains a null byte: {0}")]
    VertexEntryPointName(#[source] NulError),
    #[error("The fragment shader entry point contains a null byte: {0}")]
    FragmentEntryPointName(#[source] NulError),
    #[error("Failed to create the Vulkan command pool: {0}")]
    CreateCommandPool(#[source] VulkanError),
    #[error("Failed to allocate Vulkan command buffers: {0}")]
    AllocateCommandBuffers(#[source] VulkanError),
    #[error("Failed to create the Vulkan query pool: {0}")]
    CreateQueryPool(#[source] VulkanError),
    #[error("Failed to create the Vulkan sampler: {0}")]
    CreateSampler(#[source] VulkanError),
    #[error("Failed to create the Vulkan descriptor pool: {0}")]
    CreateDescriptorPool(#[source] VulkanError),
    #[error("Failed to create the Vulkan descriptor-set layout: {0}")]
    CreateDescriptorSetLayout(#[source] VulkanError),
    #[error("Failed to allocate Vulkan descriptor sets: {0}")]
    AllocateDescriptorSets(#[source] VulkanError),
    #[error("Failed to create the Vulkan pipeline layout: {0}")]
    CreatePipelineLayout(#[source] VulkanError),
    #[error("Failed to create an image-available semaphore: {0}")]
    CreateImageAvailableSemaphore(#[source] VulkanError),
    #[error("Failed to create a Vulkan fence: {0}")]
    CreateFence(#[source] VulkanError),
    #[error("Failed to create a render-finished semaphore: {0}")]
    CreateRenderFinishedSemaphore(#[source] VulkanError),

    #[error("Failed to get the frame fence status: {0}")]
    GetFrameFenceStatus(#[source] VulkanError),
    #[error("Failed to wait for the frame fence: {0}")]
    WaitForFrameFence(#[source] VulkanError),
    #[error("Failed to reset the frame command buffer: {0}")]
    ResetCommandBuffer(#[source] VulkanError),
    #[error("Failed to acquire the next swapchain image: {0}")]
    AcquireNextImage(#[source] VulkanError),
    #[error("Failed to reset the frame fences: {0}")]
    ResetFences(#[source] VulkanError),
    #[error("Failed to submit the frame queue: {0}")]
    SubmitQueue(#[source] VulkanError),
    #[error("Failed to present the frame queue: {0}")]
    PresentQueue(#[source] VulkanError),
    #[error("The renderer is unusable because an earlier operation failed; create a new one")]
    RendererFailed,
    #[error("Swapchain recreation failed: {0}; an explicit retry may succeed")]
    RecreatePending(#[source] Box<RenderError>),
    #[error("Fatal swapchain cleanup error: {cleanup}; primary recreation error: {primary}")]
    FatalRecreation {
        #[source]
        primary: Box<RenderError>,
        cleanup: VulkanError,
    },
}

impl RenderError {
    #[cfg(test)]
    pub(crate) fn vulkan_result(&self) -> Option<vk::Result> {
        let mut current: Option<&(dyn StdError + 'static)> = Some(self);
        while let Some(error) = current {
            if let Some(error) = error.downcast_ref::<VulkanError>() {
                return Some(error.result());
            }
            current = error.source();
        }
        None
    }

    /// Returns true only for an outer retryable-recreation error.
    pub fn is_retry_pending(&self) -> bool {
        matches!(self, RenderError::RecreatePending(_))
    }

    pub(crate) fn is_fatal_recreation(&self) -> bool {
        let mut current: Option<&(dyn StdError + 'static)> = Some(self);
        while let Some(error) = current {
            if let Some(error) = error.downcast_ref::<RenderError>()
                && matches!(error, RenderError::FatalRecreation { .. })
            {
                return true;
            }
            if let Some(error) = error.downcast_ref::<VulkanError>()
                && matches!(
                    error.result(),
                    vk::Result::ERROR_DEVICE_LOST | vk::Result::ERROR_SURFACE_LOST_KHR
                )
            {
                return true;
            }
            current = error.source();
        }
        false
    }
}

pub(crate) trait VkResultExt<T> {
    fn map_vk(self, map: impl FnOnce(VulkanError) -> RenderError) -> Result<T>;
}

impl<T> VkResultExt<T> for ash::VkResult<T> {
    fn map_vk(self, map: impl FnOnce(VulkanError) -> RenderError) -> Result<T> {
        self.map_err(|error| map(VulkanError::new(error)))
    }
}
