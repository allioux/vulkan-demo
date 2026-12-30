use std::ffi::CString;

use crate::error::{RenderError, Result};

const SPIRV_HEADER_SIZE: usize = 5 * size_of::<u32>();

/// Shader-interface contract used to create a program and validate its modules.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum ShaderInterface {
    /// Position/color/texture-coordinate vertices, a three-mat4 uniform buffer,
    /// and one combined image sampler for a textured material.
    TexturedMaterial,
}

/// Vertex and fragment shaders for a shader program.
///
/// The selected [`ShaderInterface`] defines the required entry points, vertex
/// inputs, descriptor bindings, uniform layout, and sampled-image interface.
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
