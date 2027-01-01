use std::ffi::CString;

use crate::error::{RenderError, Result};

const SPIRV_HEADER_SIZE: usize = 5 * size_of::<u32>();

pub(crate) const BASE_COLOR_PUSH_CONSTANT_OFFSET: u32 = 64;
pub(crate) const LIGHTMAP_DESCRIPTOR_BINDING: u32 = 2;

/// Shader-interface contract used to create a program and validate its modules.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum ShaderInterface {
    /// Position/color/texture-coordinate vertices, a two-mat4 camera uniform
    /// buffer, one combined image sampler, a 64-byte vertex model push constant,
    /// and a 16-byte fragment base-color factor at push-constant offset 64.
    ///
    /// Each module must declare the canonical descriptors for its stage. The
    /// declarations are checked module-wide, including descriptors used only by
    /// helper functions. Expected declarations may be unused, but missing
    /// expected declarations and unexpected declarations (even unused ones) are
    /// rejected. Vertex inputs must use component zero and appear in the
    /// entry-point interface. The vertex stage must declare the canonical model
    /// push-constant block, and the fragment stage must declare the canonical
    /// base-color block. Noncanonical layouts are rejected. Integer or depth
    /// sampled images are not supported;
    /// image depth 2 (unknown) is accepted for the engine's known colour
    /// textures, while reserved values are rejected.
    TexturedMaterial,
    /// The textured-material contract plus a second UV vertex stream at location 3 and
    /// a lightmap combined image sampler at set 0, binding 2. Vertex binding 0 retains
    /// the canonical [`Vertex`](crate::scene::Vertex) layout; binding 1 contains packed
    /// `vec2` lightmap coordinates. Push constants and all other descriptors are unchanged.
    LightmappedMaterial,
}

/// Vertex and fragment shaders for a shader program.
///
/// The selected [`ShaderInterface`] defines the required entry points, vertex
/// inputs, descriptor bindings, uniform and push-constant layouts, and the
/// sampled-image interface. Validation examines the final SPIR-V rather than
/// the source language. In particular, these matrices must have the canonical column-major
/// float32 4x4 memory layout; source-level matrix modifiers from GLSL, HLSL, or
/// DXC do not override that requirement. A producer such as DXC is supported
/// only when its emitted layout and matrix math match this contract.
///
/// Modules may target SPIR-V 1.0 through 1.6. A private, bounded Rust reader
/// checks the global reflection data without entering a C parser or the
/// general `rspirv::binary` parser. Unsupported operations, including
/// spec-constant operations and continued structs, are rejected rather than
/// allowed to bypass the canonical interface checks.
#[derive(Debug)]
pub struct ShaderSet {
    pub vertex: ShaderSource,
    pub fragment: ShaderSource,
}

#[derive(Debug)]
pub struct ShaderSource {
    pub code: Vec<u8>,
    pub entry_point: String,
}

impl ShaderSource {
    pub fn new(code: Vec<u8>, entry_point: impl Into<String>) -> Self {
        Self {
            code,
            entry_point: entry_point.into(),
        }
    }

    pub(crate) fn validate(&self, stage: ShaderStage) -> Result<()> {
        if self.code.len() < SPIRV_HEADER_SIZE || !self.code.len().is_multiple_of(size_of::<u32>())
        {
            return Err(match stage {
                ShaderStage::Vertex => RenderError::InvalidVertexShaderLength {
                    actual: self.code.len(),
                },
                ShaderStage::Fragment => RenderError::InvalidFragmentShaderLength {
                    actual: self.code.len(),
                },
            });
        }
        if self.entry_point.is_empty() {
            return Err(match stage {
                ShaderStage::Vertex => RenderError::EmptyVertexShaderEntryPoint,
                ShaderStage::Fragment => RenderError::EmptyFragmentShaderEntryPoint,
            });
        }

        CString::new(self.entry_point.as_str()).map_err(|source| match stage {
            ShaderStage::Vertex => RenderError::VertexEntryPointName(source),
            ShaderStage::Fragment => RenderError::FragmentEntryPointName(source),
        })?;
        Ok(())
    }

    pub(crate) fn words(&self, stage: ShaderStage) -> Result<Vec<u32>> {
        self.validate(stage)?;
        Ok(self
            .code
            .as_chunks::<4>()
            .0
            .iter()
            .map(|bytes| u32::from_le_bytes(*bytes))
            .collect())
    }
}

impl ShaderSet {
    pub(crate) fn validate(&self) -> Result<()> {
        self.vertex.validate(ShaderStage::Vertex)?;
        self.fragment.validate(ShaderStage::Fragment)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ShaderStage {
    Vertex,
    Fragment,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_little_endian_spirv_bytes() {
        let source = ShaderSource::new(
            vec![1, 0, 0, 0, 2, 0, 0, 0, 3, 0, 0, 0, 4, 0, 0, 0, 5, 0, 0, 0],
            "main",
        );
        assert_eq!(
            source.words(ShaderStage::Vertex).unwrap(),
            vec![1, 2, 3, 4, 5]
        );
    }

    #[test]
    fn rejects_invalid_lengths_and_entry_points() {
        for actual in [0, 4, 8, 12, 16] {
            let invalid_length = ShaderSource::new(vec![0; actual], "main");
            assert!(matches!(
                invalid_length.validate(ShaderStage::Vertex),
                Err(RenderError::InvalidVertexShaderLength { actual: seen }) if seen == actual
            ));
        }

        let invalid_length = ShaderSource::new(vec![0; 3], "main");
        assert!(matches!(
            invalid_length.validate(ShaderStage::Vertex),
            Err(RenderError::InvalidVertexShaderLength { actual: 3 })
        ));

        let empty_entry = ShaderSource::new(vec![0; SPIRV_HEADER_SIZE], "");
        assert!(matches!(
            empty_entry.validate(ShaderStage::Fragment),
            Err(RenderError::EmptyFragmentShaderEntryPoint)
        ));

        let nul_entry = ShaderSource::new(vec![0; SPIRV_HEADER_SIZE], "main\0bad");
        assert!(matches!(
            nul_entry.validate(ShaderStage::Vertex),
            Err(RenderError::VertexEntryPointName(_))
        ));
    }
}
