//! Minimal owned views over SPIRV-Reflect's C API.
//!
//! Raw pointers stay in this module. The high-level crate conversions are not
//! used because they can panic or construct slices from null pointers.

use std::ffi::{CStr, c_char, c_void};
use std::ptr;

use spirv_reflect::ffi;

use crate::error::Result;
use crate::scene::ShaderStage;

use super::reflection_error;

pub(crate) struct Module {
    raw: ffi::SpvReflectShaderModule,
}

pub(crate) struct EntryPoint {
    pub name: String,
    pub shader_stage: i32,
}

#[derive(Clone, Copy)]
pub(crate) struct NumericTraits {
    pub scalar_width: u32,
    pub signedness: u32,
    pub vector_components: u32,
    pub matrix_columns: u32,
    pub matrix_rows: u32,
    pub matrix_stride: u32,
}

impl From<ffi::SpvReflectNumericTraits> for NumericTraits {
    fn from(traits: ffi::SpvReflectNumericTraits) -> Self {
        Self {
            scalar_width: traits.scalar.width,
            signedness: traits.scalar.signedness,
            vector_components: traits.vector.component_count,
            matrix_columns: traits.matrix.column_count,
            matrix_rows: traits.matrix.row_count,
            matrix_stride: traits.matrix.stride,
        }
    }
}

pub(crate) struct InputVariable {
    pub location: u32,
    pub storage_class: i32,
    pub decoration_flags: u32,
    pub numeric: NumericTraits,
    pub array_dims_count: u32,
    pub member_count: u32,
    pub format: i32,
    pub type_flags: Option<u32>,
}

pub(crate) struct ImageTraits {
    pub dim: i32,
    pub depth: u32,
    pub arrayed: u32,
    pub ms: u32,
    pub sampled: u32,
    pub image_format: i32,
}

impl From<ffi::SpvReflectImageTraits> for ImageTraits {
    fn from(traits: ffi::SpvReflectImageTraits) -> Self {
        Self {
            dim: traits.dim,
            depth: traits.depth,
            arrayed: traits.arrayed,
            ms: traits.ms,
            sampled: traits.sampled,
            image_format: traits.image_format,
        }
    }
}

pub(crate) struct BlockMember {
    pub offset: u32,
    pub size: u32,
    pub padded_size: u32,
    pub decoration_flags: u32,
    pub numeric: NumericTraits,
    pub array_dims_count: u32,
    pub member_count: u32,
    pub type_flags: Option<u32>,
}

pub(crate) struct Block {
    pub size: u32,
    pub padded_size: u32,
    pub members: Vec<BlockMember>,
}

pub(crate) struct DescriptorBinding {
    pub set: u32,
    pub binding: u32,
    pub descriptor_type: i32,
    pub count: u32,
    pub array_dims_count: u32,
    pub image: ImageTraits,
    pub block: Block,
}

fn result_message(result: ffi::SpvReflectResult) -> &'static str {
    match result {
        ffi::SpvReflectResult_SPV_REFLECT_RESULT_NOT_READY => "SPIR-V reflection is not ready",
        ffi::SpvReflectResult_SPV_REFLECT_RESULT_ERROR_PARSE_FAILED => "failed to parse SPIR-V",
        ffi::SpvReflectResult_SPV_REFLECT_RESULT_ERROR_ALLOC_FAILED => {
            "SPIR-V reflection allocation failed"
        }
        ffi::SpvReflectResult_SPV_REFLECT_RESULT_ERROR_RANGE_EXCEEDED => {
            "SPIR-V reflection range exceeded"
        }
        ffi::SpvReflectResult_SPV_REFLECT_RESULT_ERROR_NULL_POINTER => {
            "SPIR-V reflection received a null pointer"
        }
        ffi::SpvReflectResult_SPV_REFLECT_RESULT_ERROR_INTERNAL_ERROR => {
            "SPIR-V reflection internal error"
        }
        ffi::SpvReflectResult_SPV_REFLECT_RESULT_ERROR_COUNT_MISMATCH => {
            "SPIR-V reflection count mismatch"
        }
        ffi::SpvReflectResult_SPV_REFLECT_RESULT_ERROR_ELEMENT_NOT_FOUND => {
            "SPIR-V reflection element not found"
        }
        ffi::SpvReflectResult_SPV_REFLECT_RESULT_ERROR_SPIRV_INVALID_CODE_SIZE => {
            "invalid SPIR-V code size"
        }
        ffi::SpvReflectResult_SPV_REFLECT_RESULT_ERROR_SPIRV_INVALID_MAGIC_NUMBER => {
            "invalid SPIR-V magic number"
        }
        ffi::SpvReflectResult_SPV_REFLECT_RESULT_ERROR_SPIRV_UNEXPECTED_EOF => {
            "unexpected end of SPIR-V"
        }
        ffi::SpvReflectResult_SPV_REFLECT_RESULT_ERROR_SPIRV_INVALID_ID_REFERENCE => {
            "invalid SPIR-V ID reference"
        }
        ffi::SpvReflectResult_SPV_REFLECT_RESULT_ERROR_SPIRV_SET_NUMBER_OVERFLOW => {
            "SPIR-V set number overflow"
        }
        ffi::SpvReflectResult_SPV_REFLECT_RESULT_ERROR_SPIRV_INVALID_STORAGE_CLASS => {
            "invalid SPIR-V storage class"
        }
        ffi::SpvReflectResult_SPV_REFLECT_RESULT_ERROR_SPIRV_RECURSION => {
            "SPIR-V recursion limit exceeded"
        }
        _ => "unknown SPIR-V reflection error",
    }
}

fn check_result(stage: ShaderStage, result: ffi::SpvReflectResult) -> Result<()> {
    if result == ffi::SpvReflectResult_SPV_REFLECT_RESULT_SUCCESS {
        Ok(())
    } else {
        Err(reflection_error(stage, result_message(result)))
    }
}

fn count_to_usize(count: u32, stage: ShaderStage) -> Result<usize> {
    usize::try_from(count)
        .map_err(|_| reflection_error(stage, "SPIR-V reflection count does not fit in memory"))
}

/// # Safety
///
/// `pointer` must reference a C array of `count` elements that remains valid for
/// the returned lifetime. Null is accepted only when `count` is zero.
unsafe fn raw_slice<'a, T>(pointer: *const T, count: u32, stage: ShaderStage) -> Result<&'a [T]> {
    let count = count_to_usize(count, stage)?;
    if count == 0 {
        return Ok(&[]);
    }
    if pointer.is_null() {
        return Err(reflection_error(
            stage,
            "SPIR-V reflection returned a null array",
        ));
    }
    // SAFETY: guaranteed by this function's caller.
    Ok(unsafe { std::slice::from_raw_parts(pointer, count) })
}

/// # Safety
///
/// `pointer` must be null or point to a valid NUL-terminated C string that
/// remains valid for the returned lifetime.
unsafe fn copy_string(pointer: *const c_char, stage: ShaderStage) -> Result<String> {
    if pointer.is_null() {
        return Err(reflection_error(
            stage,
            "SPIR-V reflection returned a null string",
        ));
    }
    // SAFETY: guaranteed by this function's caller.
    let string = unsafe { CStr::from_ptr(pointer) };
    string
        .to_str()
        .map(str::to_owned)
        .map_err(|_| reflection_error(stage, "SPIR-V reflection returned invalid UTF-8"))
}

fn enumerate<T>(
    stage: ShaderStage,
    mut enumerate: impl FnMut(*mut u32, *mut *mut T) -> ffi::SpvReflectResult,
) -> Result<Vec<*mut T>> {
    let mut count = 0;
    check_result(stage, enumerate(&mut count, ptr::null_mut()))?;
    if count == 0 {
        return Ok(Vec::new());
    }

    let capacity = count_to_usize(count, stage)?;
    let mut pointers = vec![ptr::null_mut(); capacity];
    let mut written = count;
    check_result(stage, enumerate(&mut written, pointers.as_mut_ptr()))?;
    let written = count_to_usize(written, stage)?;
    if written > capacity {
        return Err(reflection_error(
            stage,
            "SPIR-V reflection wrote past the supplied array",
        ));
    }
    pointers.truncate(written);
    Ok(pointers)
}

fn copy_input(
    pointer: *mut ffi::SpvReflectInterfaceVariable,
    stage: ShaderStage,
) -> Result<InputVariable> {
    if pointer.is_null() {
        return Err(reflection_error(
            stage,
            "SPIR-V reflection returned a null input variable",
        ));
    }
    // SAFETY: the pointer came from the module's input enumeration and the
    // module remains alive while this owned copy is made.
    let raw = unsafe { &*pointer };
    // SAFETY: the C type-description pointer is null or valid for the module lifetime.
    let type_flags =
        unsafe { raw.type_description.as_ref() }.map(|description| description.type_flags);
    Ok(InputVariable {
        location: raw.location,
        storage_class: raw.storage_class,
        decoration_flags: raw.decoration_flags,
        numeric: raw.numeric.into(),
        array_dims_count: raw.array.dims_count,
        member_count: raw.member_count,
        format: raw.format,
        type_flags,
    })
}

fn copy_block_member(raw: &ffi::SpvReflectBlockVariable) -> BlockMember {
    // SAFETY: the C type-description pointer is null or valid for the module lifetime.
    let type_flags =
        unsafe { raw.type_description.as_ref() }.map(|description| description.type_flags);
    BlockMember {
        offset: raw.offset,
        size: raw.size,
        padded_size: raw.padded_size,
        decoration_flags: raw.decoration_flags,
        numeric: raw.numeric.into(),
        array_dims_count: raw.array.dims_count,
        member_count: raw.member_count,
        type_flags,
    }
}

fn copy_block(raw: &ffi::SpvReflectBlockVariable, stage: ShaderStage) -> Result<Block> {
    // SAFETY: the block and its member array belong to the live module.
    let members = unsafe { raw_slice(raw.members, raw.member_count, stage) }?;
    Ok(Block {
        size: raw.size,
        padded_size: raw.padded_size,
        members: members.iter().map(copy_block_member).collect(),
    })
}

fn copy_descriptor(
    pointer: *mut ffi::SpvReflectDescriptorBinding,
    stage: ShaderStage,
) -> Result<DescriptorBinding> {
    if pointer.is_null() {
        return Err(reflection_error(
            stage,
            "SPIR-V reflection returned a null descriptor binding",
        ));
    }
    // SAFETY: the pointer came from the module's descriptor enumeration and
    // the module remains alive while this owned copy is made.
    let raw = unsafe { &*pointer };
    Ok(DescriptorBinding {
        set: raw.set,
        binding: raw.binding,
        descriptor_type: raw.descriptor_type,
        count: raw.count,
        array_dims_count: raw.array.dims_count,
        image: raw.image.into(),
        block: copy_block(&raw.block, stage)?,
    })
}

impl Module {
    pub(crate) fn new(code: &[u32], stage: ShaderStage) -> Result<Self> {
        // SPIRV-Reflect reads the generator word before returning a parse error.
        // Reject short inputs here so that read cannot go past the C allocation.
        if code.len() < 5 {
            return Err(reflection_error(stage, "invalid SPIR-V code size"));
        }

        let mut raw = ffi::SpvReflectShaderModule::default();
        // SAFETY: `code` is a valid SPIR-V word slice for `size_of_val(code)`
        // bytes, and `raw` is writable and zero-initialized.
        let result = unsafe {
            ffi::spvReflectCreateShaderModule(
                std::mem::size_of_val(code),
                code.as_ptr().cast::<c_void>(),
                &mut raw,
            )
        };
        check_result(stage, result)?;
        Ok(Self { raw })
    }

    pub(crate) fn entry_points(&self, stage: ShaderStage) -> Result<Vec<EntryPoint>> {
        // SAFETY: the entry-point array belongs to this live module.
        let entries =
            unsafe { raw_slice(self.raw.entry_points, self.raw.entry_point_count, stage) }?;
        entries
            .iter()
            .map(|entry| {
                // SAFETY: entry names belong to this live module.
                let name = unsafe { copy_string(entry.name, stage) }?;
                Ok(EntryPoint {
                    name,
                    shader_stage: entry.shader_stage,
                })
            })
            .collect()
    }

    pub(crate) fn input_variables(
        &self,
        entry_point: &CStr,
        stage: ShaderStage,
    ) -> Result<Vec<InputVariable>> {
        let pointers = enumerate(stage, |count, output| {
            // SAFETY: the module and entry-point string are valid, and `output`
            // is either null or points to the allocated pointer array.
            unsafe {
                ffi::spvReflectEnumerateEntryPointInputVariables(
                    &self.raw,
                    entry_point.as_ptr(),
                    count,
                    output,
                )
            }
        })?;
        pointers
            .into_iter()
            .map(|pointer| copy_input(pointer, stage))
            .collect()
    }

    pub(crate) fn descriptor_bindings(
        &self,
        entry_point: &CStr,
        stage: ShaderStage,
    ) -> Result<Vec<DescriptorBinding>> {
        let pointers = enumerate(stage, |count, output| {
            // SAFETY: the module and entry-point string are valid, and `output`
            // is either null or points to the allocated pointer array.
            unsafe {
                ffi::spvReflectEnumerateEntryPointDescriptorBindings(
                    &self.raw,
                    entry_point.as_ptr(),
                    count,
                    output,
                )
            }
        })?;
        pointers
            .into_iter()
            .map(|pointer| copy_descriptor(pointer, stage))
            .collect()
    }
}

impl Drop for Module {
    fn drop(&mut self) {
        // SAFETY: `raw` was successfully created and is destroyed exactly once.
        unsafe { ffi::spvReflectDestroyShaderModule(&mut self.raw) }
    }
}
