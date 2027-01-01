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
    /// Optional second texture-coordinate stream, consumed by lightmapped materials.
    pub lightmap_tex_coords: Option<Vec<[f32; 2]>>,
    pub indices: Vec<u32>,
}

fn validate_buffer_size<T>(count: usize) -> Result<()> {
    let byte_len = count
        .checked_mul(size_of::<T>())
        .ok_or(RenderError::MeshBufferSizeOverflow)?;
    u64::try_from(byte_len).map_err(|_| RenderError::MeshBufferSizeOverflow)?;
    Ok(())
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
        validate_buffer_size::<Vertex>(self.vertices.len())?;
        if let Some(coordinates) = &self.lightmap_tex_coords {
            if coordinates.len() != self.vertices.len() {
                return Err(RenderError::LightmapTexCoordCount {
                    actual: coordinates.len(),
                    expected: self.vertices.len(),
                });
            }
            if coordinates.iter().flatten().any(|value| !value.is_finite()) {
                return Err(RenderError::NonFiniteLightmapTexCoords);
            }
            validate_buffer_size::<[f32; 2]>(coordinates.len())?;
        }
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
            lightmap_tex_coords: None,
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
            lightmap_tex_coords: None,
            indices: Vec::new(),
        };
        assert!(matches!(mesh.validate(), Err(RenderError::NoMeshIndices)));
    }

    #[test]
    fn rejects_an_out_of_bounds_index() {
        let mesh = MeshData {
            vertices: vec![Vertex::default(); 3],
            lightmap_tex_coords: None,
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

    #[test]
    fn validates_optional_lightmap_coordinates() {
        let mesh = || MeshData {
            vertices: vec![Vertex::default(); 3],
            lightmap_tex_coords: Some(vec![[0.25, 0.75]; 3]),
            indices: vec![0, 1, 2],
        };
        assert!(mesh().validate().is_ok());

        let mut wrong_count = mesh();
        wrong_count.lightmap_tex_coords = Some(vec![[0.0; 2]; 2]);
        assert!(matches!(
            wrong_count.validate(),
            Err(RenderError::LightmapTexCoordCount {
                actual: 2,
                expected: 3
            })
        ));

        let mut non_finite = mesh();
        non_finite.lightmap_tex_coords.as_mut().unwrap()[1][0] = f32::NAN;
        assert!(matches!(
            non_finite.validate(),
            Err(RenderError::NonFiniteLightmapTexCoords)
        ));
    }

    #[test]
    fn rejects_lightmap_buffer_size_overflow() {
        assert!(matches!(
            validate_buffer_size::<[f32; 2]>(usize::MAX),
            Err(RenderError::MeshBufferSizeOverflow)
        ));
    }
}
