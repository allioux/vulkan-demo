use crate::error::{RenderError, Result};

/// Vertex layout consumed by the initial material pipeline.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vertex {
    pub position: [f32; 3],
    pub color: [f32; 3],
    pub tex_coord: [f32; 2],
}

#[derive(Debug, Default)]
pub struct MeshData {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
}

impl MeshData {
    pub(crate) fn validate(&self) -> Result<()> {
        if self.vertices.is_empty() {
            return Err(RenderError::NoMeshVertices);
        }
        if self.indices.is_empty() {
            return Err(RenderError::NoMeshIndices);
        }

        if let Some(&index) = self
            .indices
            .iter()
            .find(|&&index| index as usize >= self.vertices.len())
        {
            return Err(RenderError::MeshIndexOutOfBounds {
                index,
                vertex_count: self.vertices.len(),
            });
        }

        u32::try_from(self.indices.len()).map_err(RenderError::MeshIndexCountConversion)?;
        let byte_len = self
            .vertices
            .len()
            .checked_mul(size_of::<Vertex>())
            .ok_or(RenderError::MeshBufferSizeOverflow)?;
        u64::try_from(byte_len).map_err(|_| RenderError::MeshBufferSizeOverflow)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::mem::offset_of;

    use super::*;

    #[test]
    fn vertex_layout_is_stable() {
        assert_eq!(size_of::<Vertex>(), 32);
        assert_eq!(offset_of!(Vertex, position) as i32, 0);
        assert_eq!(offset_of!(Vertex, color), 12);
        assert_eq!(offset_of!(Vertex, tex_coord), 24);
    }

    #[test]
    fn accepts_a_valid_mesh() {
        let mesh = MeshData {
            vertices: vec![Vertex::default(); 3],
            indices: vec![0, 1, 2],
        };
        assert!(mesh.validate().is_ok());
    }

    #[test]
    fn rejects_empty_vertex_and_index_lists() {
        assert!(matches!(
            MeshData::default().validate(),
            Err(RenderError::NoMeshVertices)
        ));

        let mesh = MeshData {
            vertices: vec![Vertex::default()],
            indices: Vec::new(),
        };
        assert!(matches!(mesh.validate(), Err(RenderError::NoMeshIndices)));
    }

    #[test]
    fn rejects_an_out_of_bounds_index() {
        let mesh = MeshData {
            vertices: vec![Vertex::default(); 3],
            indices: vec![0, 1, 3],
        };
        assert!(matches!(
            mesh.validate(),
            Err(RenderError::MeshIndexOutOfBounds {
                index: 3,
                vertex_count: 3
            })
        ));
    }
}
