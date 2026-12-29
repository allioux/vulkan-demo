use std::{marker::PhantomData, ptr::NonNull, sync::Arc};

use ash::vk;
use vk_mem::Alloc;

use super::objects::Allocator;
use crate::error::{RenderError, Result, VkResultExt};

pub struct Buffer {
    allocator: Arc<Allocator>,
    pub buffer: vk::Buffer,
    pub allocation: vk_mem::Allocation,
    mapped: bool,
}

impl Buffer {
    pub fn new(
        allocator: Arc<Allocator>,
        size: vk::DeviceSize,
        usage: vk::BufferUsageFlags,
        properties: vk::MemoryPropertyFlags,
    ) -> Result<Buffer> {
        let buffer_info = vk::BufferCreateInfo::default()
            .size(size)
            .usage(usage)
            .sharing_mode(vk::SharingMode::EXCLUSIVE);

        let create_info = vk_mem::AllocationCreateInfo {
            required_flags: properties,
            ..Default::default()
        };

        let (buffer, allocation) = unsafe { allocator.create_buffer(&buffer_info, &create_info) }
            .map_vk(RenderError::CreateBuffer)?;

        Ok(Buffer {
            allocator,
            buffer,
            allocation,
            mapped: false,
        })
    }

    fn map_memory<T>(&mut self) -> Result<*mut T> {
        if self.mapped {
            return Err(RenderError::BufferAlreadyMapped);
        }

        let data_ptr = unsafe { self.allocator.map_memory(&mut self.allocation) }
            .map_vk(RenderError::MapBuffer)? as *mut T;
        self.mapped = true;
        Ok(data_ptr)
    }

    fn unmap_memory(&mut self) {
        if !self.mapped {
            return;
        }

        unsafe {
            self.allocator.unmap_memory(&mut self.allocation);
        }
        self.mapped = false;
    }
}

impl Drop for Buffer {
    fn drop(&mut self) {
        self.unmap_memory();
        unsafe {
            self.allocator
                .destroy_buffer(self.buffer, &mut self.allocation);
        }
    }
}

fn mapped_pointer<T>(pointer: *mut u8) -> Result<NonNull<u8>> {
    let pointer = NonNull::new(pointer).ok_or(RenderError::MappedBufferNullPointer)?;
    let address = pointer.as_ptr() as usize;
    let required_alignment = align_of::<T>();
    if !address.is_multiple_of(required_alignment) {
        return Err(RenderError::MappedBufferMisalignedPointer {
            address,
            required_alignment,
        });
    }
    Ok(pointer)
}

fn checked_copy_size<T>(
    source_len: vk::DeviceSize,
    allocation_size: vk::DeviceSize,
) -> Result<vk::DeviceSize> {
    let element_size = vk::DeviceSize::try_from(size_of::<T>())
        .map_err(|_| RenderError::MappedBufferCopySizeOverflow)?;
    let source_bytes = source_len
        .checked_mul(element_size)
        .ok_or(RenderError::MappedBufferCopySizeOverflow)?;
    if source_bytes > allocation_size {
        return Err(RenderError::MappedBufferCopyOutOfBounds {
            source_bytes,
            allocation_size,
        });
    }
    Ok(source_bytes)
}

/// A buffer owner and its mapped view, kept together so the view cannot outlive
/// the allocation during normal use.
pub struct MappedBuffer<T> {
    // Fields drop in declaration order: release the view before the owner.
    pointer: NonNull<u8>,
    allocation_size: vk::DeviceSize,
    _marker: PhantomData<fn() -> T>,
    buffer: Buffer,
}

impl<T> MappedBuffer<T> {
    pub fn new(mut buffer: Buffer) -> Result<Self> {
        let pointer = mapped_pointer::<T>(buffer.map_memory::<u8>()?)?;
        let allocation_size = buffer
            .allocator
            .get_allocation_info(&buffer.allocation)
            .size;
        Ok(Self {
            pointer,
            allocation_size,
            _marker: PhantomData,
            buffer,
        })
    }

    pub fn handle(&self) -> vk::Buffer {
        self.buffer.buffer
    }

    /// Unmaps the buffer and returns its owner for transfer operations.
    pub fn into_unmapped(self) -> Buffer {
        let Self { mut buffer, .. } = self;
        buffer.unmap_memory();
        buffer
    }
}

impl<T: Copy> MappedBuffer<T> {
    pub fn copy_from_slice(&mut self, source: &[T]) -> Result<()> {
        let source_len = vk::DeviceSize::try_from(source.len())
            .map_err(|_| RenderError::MappedBufferCopySizeOverflow)?;
        checked_copy_size::<T>(source_len, self.allocation_size)?;

        // SAFETY: construction checked the destination alignment for T, and the
        // byte-length check above keeps the write inside the allocation. The
        // source is a valid slice and cannot alias this private view in safe code.
        unsafe {
            std::ptr::copy_nonoverlapping(
                source.as_ptr(),
                self.pointer.as_ptr().cast::<T>(),
                source.len(),
            );
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_mapped_pointer_alignment() {
        // These pointers are checked but never dereferenced.
        assert!(matches!(
            mapped_pointer::<u32>(std::ptr::null_mut()),
            Err(RenderError::MappedBufferNullPointer)
        ));

        let aligned = NonNull::<u32>::dangling().as_ptr().cast::<u8>();
        assert!(mapped_pointer::<u32>(aligned).is_ok());

        let misaligned = (aligned as usize + 1) as *mut u8;
        assert!(matches!(
            mapped_pointer::<u32>(misaligned),
            Err(RenderError::MappedBufferMisalignedPointer {
                required_alignment: 4,
                ..
            })
        ));
    }

    #[test]
    fn checks_copy_size_against_allocation() {
        // Trailing allocation bytes do not need to form a whole element.
        assert_eq!(checked_copy_size::<u32>(1, 6).unwrap(), 4);
        assert!(matches!(
            checked_copy_size::<u32>(2, 6),
            Err(RenderError::MappedBufferCopyOutOfBounds {
                source_bytes: 8,
                allocation_size: 6
            })
        ));
        assert!(matches!(
            checked_copy_size::<u32>(u64::MAX, u64::MAX),
            Err(RenderError::MappedBufferCopySizeOverflow)
        ));
    }
}
