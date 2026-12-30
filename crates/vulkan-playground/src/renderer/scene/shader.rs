use std::ffi::{CStr, CString};
use std::mem::offset_of;

use ash::vk;
use nalgebra_glm::Mat4;
use spirv_reflect::ffi;

use crate::error::{ReflectionError, RenderError, Result};
use crate::scene::{ShaderInterface, ShaderSource, ShaderStage, Vertex};

use super::UniformBufferObject;

mod reflection;
#[cfg(test)]
mod tests;

pub(crate) use reflection::Module as ReflectionModule;
use reflection::{Block, BlockMember, ImageTraits, InputVariable};

const DESCRIPTOR_SET: u32 = 0;

pub(crate) struct ShaderLayout {
    pub(crate) interface: ShaderInterface,
    pub(crate) vertex_binding: vk::VertexInputBindingDescription,
    pub(crate) vertex_attributes: Vec<vk::VertexInputAttributeDescription>,
    pub(crate) descriptor_bindings: Vec<vk::DescriptorSetLayoutBinding<'static>>,
}

impl ShaderLayout {
    pub(crate) fn new(interface: ShaderInterface) -> Self {
        match interface {
            ShaderInterface::TexturedMaterial => Self {
                interface,
                vertex_binding: vertex_binding_description(),
                vertex_attributes: vertex_attribute_descriptions(),
                descriptor_bindings: descriptor_set_layout_bindings().into_iter().collect(),
            },
        }
    }
}

fn vertex_binding_description() -> vk::VertexInputBindingDescription {
    vk::VertexInputBindingDescription::default()
        .binding(0)
        .stride(size_of::<Vertex>() as u32)
        .input_rate(vk::VertexInputRate::VERTEX)
}

fn vertex_attribute_descriptions() -> Vec<vk::VertexInputAttributeDescription> {
    vec![
        vk::VertexInputAttributeDescription::default()
            .binding(0)
            .location(0)
            .format(vk::Format::R32G32B32_SFLOAT)
            .offset(offset_of!(Vertex, position) as u32),
        vk::VertexInputAttributeDescription::default()
            .binding(0)
            .location(1)
            .format(vk::Format::R32G32B32_SFLOAT)
            .offset(offset_of!(Vertex, color) as u32),
        vk::VertexInputAttributeDescription::default()
            .binding(0)
            .location(2)
            .format(vk::Format::R32G32_SFLOAT)
            .offset(offset_of!(Vertex, tex_coord) as u32),
    ]
}

fn descriptor_set_layout_bindings() -> [vk::DescriptorSetLayoutBinding<'static>; 2] {
    [
        vk::DescriptorSetLayoutBinding::default()
            .binding(0)
            .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
            .descriptor_count(1)
            .stage_flags(vk::ShaderStageFlags::VERTEX),
        vk::DescriptorSetLayoutBinding::default()
            .binding(1)
            .descriptor_count(1)
            .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
            .stage_flags(vk::ShaderStageFlags::FRAGMENT),
    ]
}

pub(crate) fn reflection_error(stage: ShaderStage, error: &'static str) -> RenderError {
    let error = ReflectionError::new(error);
    match stage {
        ShaderStage::Vertex => RenderError::ReflectVertexShader(error),
        ShaderStage::Fragment => RenderError::ReflectFragmentShader(error),
    }
}

fn unsupported_interface(stage: ShaderStage) -> RenderError {
    match stage {
        ShaderStage::Vertex => RenderError::UnsupportedVertexShaderInterface,
        ShaderStage::Fragment => RenderError::UnsupportedFragmentShaderInterface,
    }
}

fn expected_stage(stage: ShaderStage) -> i32 {
    match stage {
        ShaderStage::Vertex => {
            ffi::SpvReflectShaderStageFlagBits_SPV_REFLECT_SHADER_STAGE_VERTEX_BIT
        }
        ShaderStage::Fragment => {
            ffi::SpvReflectShaderStageFlagBits_SPV_REFLECT_SHADER_STAGE_FRAGMENT_BIT
        }
    }
}

fn vulkan_stage(stage: ShaderStage) -> vk::ShaderStageFlags {
    match stage {
        ShaderStage::Vertex => vk::ShaderStageFlags::VERTEX,
        ShaderStage::Fragment => vk::ShaderStageFlags::FRAGMENT,
    }
}

fn vertex_format(format: vk::Format) -> Option<(i32, u32)> {
    match format {
        vk::Format::R32G32B32_SFLOAT => Some((format.as_raw(), 3)),
        vk::Format::R32G32_SFLOAT => Some((format.as_raw(), 2)),
        _ => None,
    }
}

fn is_float_vector(variable: &InputVariable, components: u32) -> bool {
    let expected_flags = ffi::SpvReflectTypeFlagBits_SPV_REFLECT_TYPE_FLAG_FLOAT as u32
        | ffi::SpvReflectTypeFlagBits_SPV_REFLECT_TYPE_FLAG_VECTOR as u32;
    variable.numeric.scalar_width == 32
        && variable.numeric.signedness == 0
        && variable.numeric.vector_components == components
        && variable.array_dims_count == 0
        && variable.member_count == 0
        && variable.type_flags == Some(expected_flags)
}

fn is_float_mat4(member: &BlockMember) -> bool {
    let expected_flags = ffi::SpvReflectTypeFlagBits_SPV_REFLECT_TYPE_FLAG_FLOAT as u32
        | ffi::SpvReflectTypeFlagBits_SPV_REFLECT_TYPE_FLAG_VECTOR as u32
        | ffi::SpvReflectTypeFlagBits_SPV_REFLECT_TYPE_FLAG_MATRIX as u32;
    let column_major = ffi::SpvReflectDecorationFlagBits_SPV_REFLECT_DECORATION_COLUMN_MAJOR as u32;
    let row_major = ffi::SpvReflectDecorationFlagBits_SPV_REFLECT_DECORATION_ROW_MAJOR as u32;
    member.numeric.scalar_width == 32
        && member.numeric.signedness == 0
        && member.numeric.vector_components == 4
        && member.numeric.matrix_columns == 4
        && member.numeric.matrix_rows == 4
        && member.numeric.matrix_stride as usize == size_of::<[f32; 4]>()
        && member.array_dims_count == 0
        && member.member_count == 0
        && member.type_flags == Some(expected_flags)
        && (member.decoration_flags & (column_major | row_major)) == column_major
}

fn is_canonical_uniform_block(block: &Block) -> bool {
    let expected_offsets = [
        offset_of!(UniformBufferObject, model),
        offset_of!(UniformBufferObject, view),
        offset_of!(UniformBufferObject, proj),
    ];
    block.size as usize == size_of::<UniformBufferObject>()
        && block.padded_size as usize == size_of::<UniformBufferObject>()
        && block.members.len() == expected_offsets.len()
        && block
            .members
            .iter()
            .zip(expected_offsets)
            .all(|(member, expected_offset)| {
                member.offset as usize == expected_offset
                    && member.size as usize == size_of::<Mat4>()
                    && member.padded_size as usize == size_of::<Mat4>()
                    && is_float_mat4(member)
            })
}

fn is_canonical_sampled_image(image: &ImageTraits) -> bool {
    image.dim == ffi::SpvDim__SpvDim2D
        && image.depth == 0
        && image.arrayed == 0
        && image.ms == 0
        && image.sampled == 1
        && image.image_format == ffi::SpvImageFormat__SpvImageFormatUnknown
}

fn validate_vertex_inputs(
    module: &ReflectionModule,
    entry_point: &CStr,
    layout: &ShaderLayout,
) -> Result<()> {
    let inputs = module.input_variables(entry_point, ShaderStage::Vertex)?;
    validate_vertex_input_list(inputs, &layout.vertex_attributes)
}

fn validate_vertex_input_list(
    mut inputs: Vec<InputVariable>,
    expected: &[vk::VertexInputAttributeDescription],
) -> Result<()> {
    let mut expected = expected.to_vec();
    inputs.retain(|input| {
        (input.decoration_flags
            & ffi::SpvReflectDecorationFlagBits_SPV_REFLECT_DECORATION_BUILT_IN as u32)
            == 0
    });
    inputs.sort_by_key(|input| input.location);

    expected.sort_by_key(|attribute| attribute.location);
    if inputs.len() != expected.len() {
        return Err(unsupported_interface(ShaderStage::Vertex));
    }

    for (input, attribute) in inputs.iter().zip(&expected) {
        let Some((format, components)) = vertex_format(attribute.format) else {
            return Err(unsupported_interface(ShaderStage::Vertex));
        };
        if input.location == u32::MAX
            || input.location != attribute.location
            || input.storage_class != ffi::SpvStorageClass__SpvStorageClassInput
            || input.format != format
            || !is_float_vector(input, components)
        {
            return Err(unsupported_interface(ShaderStage::Vertex));
        }
    }
    Ok(())
}

fn validate_descriptor_bindings(
    module: &ReflectionModule,
    entry_point: &CStr,
    stage: ShaderStage,
    layout: &ShaderLayout,
) -> Result<()> {
    let mut actual = module.descriptor_bindings(entry_point, stage)?;
    actual.sort_by_key(|binding| (binding.set, binding.binding));

    let stage_flags = vulkan_stage(stage);
    let mut expected: Vec<_> = layout
        .descriptor_bindings
        .iter()
        .filter(|binding| binding.stage_flags.contains(stage_flags))
        .collect();
    expected.sort_by_key(|binding| binding.binding);
    if actual.len() != expected.len() {
        return Err(unsupported_interface(stage));
    }

    for (actual, expected) in actual.iter().zip(&expected) {
        if actual.set != DESCRIPTOR_SET
            || actual.binding != expected.binding
            || actual.count != expected.descriptor_count
            || actual.array_dims_count != 0
            || actual.descriptor_type != expected.descriptor_type.as_raw()
        {
            return Err(unsupported_interface(stage));
        }

        let valid_resource = match (layout.interface, expected.descriptor_type) {
            (ShaderInterface::TexturedMaterial, vk::DescriptorType::UNIFORM_BUFFER) => {
                is_canonical_uniform_block(&actual.block)
            }
            (ShaderInterface::TexturedMaterial, vk::DescriptorType::COMBINED_IMAGE_SAMPLER) => {
                is_canonical_sampled_image(&actual.image)
            }
            _ => false,
        };
        if !valid_resource {
            return Err(unsupported_interface(stage));
        }
    }
    Ok(())
}

pub(crate) fn validate_shader(
    module: &ReflectionModule,
    source: &ShaderSource,
    stage: ShaderStage,
    layout: &ShaderLayout,
) -> Result<CString> {
    let entry_point = CString::new(source.entry_point.as_str()).map_err(|error| match stage {
        ShaderStage::Vertex => RenderError::VertexEntryPointName(error),
        ShaderStage::Fragment => RenderError::FragmentEntryPointName(error),
    })?;
    let entries = module.entry_points(stage)?;
    if !entries.iter().any(|entry| entry.name == source.entry_point) {
        return Err(match stage {
            ShaderStage::Vertex => RenderError::VertexShaderEntryPointNotFound {
                requested: source.entry_point.clone(),
            },
            ShaderStage::Fragment => RenderError::FragmentShaderEntryPointNotFound {
                requested: source.entry_point.clone(),
            },
        });
    }
    if entries.len() != 1 || entries[0].shader_stage != expected_stage(stage) {
        return Err(unsupported_interface(stage));
    }

    if stage == ShaderStage::Vertex {
        validate_vertex_inputs(module, entry_point.as_c_str(), layout)?;
    }
    validate_descriptor_bindings(module, entry_point.as_c_str(), stage, layout)?;
    Ok(entry_point)
}
