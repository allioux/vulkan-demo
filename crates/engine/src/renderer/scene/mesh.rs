use std::sync::Arc;

use ash::vk;

use crate::backend::{Base, buffer::Buffer, objects::CommandPool};
use crate::error::{RenderError, Result};
use crate::scene::MeshData;

pub(crate) struct GpuMesh {
    vertex_buffer: Buffer,
    lightmap_vertex_buffer: Option<Buffer>,
    index_buffer: Buffer,
    index_count: u32,
}

impl GpuMesh {
    pub(crate) fn new(
        base: &Base,
        command_pool: &Arc<CommandPool>,
        mesh: MeshData,
    ) -> Result<Self> {
        let MeshData {
            vertices,
            lightmap_tex_coords,
            indices,
        } = mesh;
        let vertex_buffer = base.create_and_populate_buffer(
            command_pool,
            vk::BufferUsageFlags::VERTEX_BUFFER,
            vertices,
        )?;
        let lightmap_vertex_buffer = lightmap_tex_coords
            .map(|coordinates| {
                base.create_and_populate_buffer(
                    command_pool,
                    vk::BufferUsageFlags::VERTEX_BUFFER,
                    coordinates,
                )
            })
            .transpose()?;
        let index_count =
            u32::try_from(indices.len()).map_err(RenderError::MeshIndexCountConversion)?;
        let index_buffer = base.create_and_populate_buffer(
            command_pool,
            vk::BufferUsageFlags::INDEX_BUFFER,
            indices,
        )?;

        Ok(Self {
            vertex_buffer,
            lightmap_vertex_buffer,
            index_buffer,
            index_count,
        })
    }

    pub(crate) fn vertex_buffer(&self) -> vk::Buffer {
        self.vertex_buffer.buffer
    }

    pub(crate) fn has_lightmap_tex_coords(&self) -> bool {
        self.lightmap_vertex_buffer.is_some()
    }

    pub(crate) fn lightmap_vertex_buffer(&self) -> Option<vk::Buffer> {
        self.lightmap_vertex_buffer
            .as_ref()
            .map(|buffer| buffer.buffer)
    }

    pub(crate) fn index_buffer(&self) -> vk::Buffer {
        self.index_buffer.buffer
    }

    pub(crate) fn index_count(&self) -> u32 {
        self.index_count
    }
}
