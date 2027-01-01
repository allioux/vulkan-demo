use std::ffi::{CStr, CString};
use std::mem::offset_of;

use ash::vk;
use nalgebra_glm::Mat4;
use rspirv::spirv;

use crate::error::{ReflectionError, RenderError, Result};
use crate::scene::{
    BASE_COLOR_PUSH_CONSTANT_OFFSET, LIGHTMAP_DESCRIPTOR_BINDING, ShaderInterface, ShaderSource,
    ShaderStage, Vertex,
};

use super::frame_data::{CameraUniform, MaterialPushConstants, ModelPushConstants};

mod reflection;
#[cfg(test)]
mod tests;

pub(crate) use reflection::Module as ReflectionModule;
use reflection::{Block, BlockMember, ImageTraits, InputVariable, NumericKind, SampledScalar};

const DESCRIPTOR_SET: u32 = 0;

pub(crate) struct ShaderLayout {
    pub(crate) interface: ShaderInterface,
    pub(crate) vertex_bindings: Vec<vk::VertexInputBindingDescription>,
    pub(crate) vertex_attributes: Vec<vk::VertexInputAttributeDescription>,
    pub(crate) descriptor_bindings: Vec<vk::DescriptorSetLayoutBinding<'static>>,
    pub(crate) push_constant_ranges: Vec<vk::PushConstantRange>,
}

impl ShaderLayout {
    pub(crate) fn new(interface: ShaderInterface) -> Self {
        let (vertex_bindings, vertex_attributes, descriptor_bindings) = match interface {
            ShaderInterface::TexturedMaterial => (
                vec![vertex_binding_description(0, size_of::<Vertex>())],
                vertex_attribute_descriptions(),
                descriptor_set_layout_bindings(false),
            ),
            ShaderInterface::LightmappedMaterial => {
                let mut attributes = vertex_attribute_descriptions();
                attributes.push(
                    vk::VertexInputAttributeDescription::default()
                        .binding(1)
                        .location(3)
                        .format(vk::Format::R32G32_SFLOAT)
                        .offset(0),
                );
                (
                    vec![
                        vertex_binding_description(0, size_of::<Vertex>()),
                        vertex_binding_description(1, size_of::<[f32; 2]>()),
                    ],
                    attributes,
                    descriptor_set_layout_bindings(true),
                )
            }
        };
        Self {
            interface,
            vertex_bindings,
            vertex_attributes,
            descriptor_bindings,
            push_constant_ranges: push_constant_ranges().into_iter().collect(),
        }
    }
}

fn vertex_binding_description(binding: u32, stride: usize) -> vk::VertexInputBindingDescription {
    vk::VertexInputBindingDescription::default()
        .binding(binding)
        .stride(stride as u32)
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

fn descriptor_set_layout_bindings(
    lightmapped: bool,
) -> Vec<vk::DescriptorSetLayoutBinding<'static>> {
    let mut bindings = vec![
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
    ];
    if lightmapped {
        bindings.push(
            vk::DescriptorSetLayoutBinding::default()
                .binding(LIGHTMAP_DESCRIPTOR_BINDING)
                .descriptor_count(1)
                .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT),
        );
    }
    bindings
}

fn push_constant_ranges() -> [vk::PushConstantRange; 2] {
    [
        vk::PushConstantRange::default()
            .stage_flags(vk::ShaderStageFlags::VERTEX)
            .offset(0)
            .size(size_of::<ModelPushConstants>() as u32),
        vk::PushConstantRange::default()
            .stage_flags(vk::ShaderStageFlags::FRAGMENT)
            .offset(BASE_COLOR_PUSH_CONSTANT_OFFSET)
            .size(size_of::<MaterialPushConstants>() as u32),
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

fn expected_stage(stage: ShaderStage) -> spirv::ExecutionModel {
    match stage {
        ShaderStage::Vertex => spirv::ExecutionModel::Vertex,
        ShaderStage::Fragment => spirv::ExecutionModel::Fragment,
    }
}

fn vulkan_stage(stage: ShaderStage) -> vk::ShaderStageFlags {
    match stage {
        ShaderStage::Vertex => vk::ShaderStageFlags::VERTEX,
        ShaderStage::Fragment => vk::ShaderStageFlags::FRAGMENT,
    }
}

fn vertex_components(format: vk::Format) -> Option<u32> {
    match format {
        vk::Format::R32G32B32_SFLOAT => Some(3),
        vk::Format::R32G32_SFLOAT => Some(2),
        _ => None,
    }
}

fn is_float_vector(variable: &InputVariable, components: u32) -> bool {
    variable.numeric.kind == NumericKind::Vector
        && variable.numeric.scalar == Some(SampledScalar::Float(32))
        && variable.numeric.vector_components == components
        && !variable.is_array
        && !variable.has_members
}

fn is_float_mat4(member: &BlockMember) -> bool {
    member.numeric.kind == NumericKind::Matrix
        && member.numeric.scalar == Some(SampledScalar::Float(32))
        && member.numeric.vector_components == 4
        && member.numeric.matrix_columns == 4
        && member.numeric.matrix_rows == 4
        && member
            .matrix_stride
            .is_some_and(|stride| usize::try_from(stride).ok() == Some(size_of::<[f32; 4]>()))
        && !member.is_array
        && !member.has_members
        && member.column_major
        && !member.row_major
}

fn has_usize_value(value: Option<u32>, expected: usize) -> bool {
    value.and_then(|value| usize::try_from(value).ok()) == Some(expected)
}

fn is_canonical_mat4_block(
    block: &Block,
    expected_offsets: &[usize],
    expected_size: usize,
) -> bool {
    has_usize_value(block.size, expected_size)
        && has_usize_value(block.padded_size, expected_size)
        && block.members.len() == expected_offsets.len()
        && block
            .members
            .iter()
            .zip(expected_offsets.iter().copied())
            .all(|(member, expected_offset)| {
                has_usize_value(member.offset, expected_offset)
                    && has_usize_value(member.size, size_of::<Mat4>())
                    && has_usize_value(member.padded_size, size_of::<Mat4>())
                    && is_float_mat4(member)
            })
}

fn is_canonical_camera_block(block: &Block) -> bool {
    is_canonical_mat4_block(
        block,
        &[
            offset_of!(CameraUniform, view),
            offset_of!(CameraUniform, proj),
        ],
        size_of::<CameraUniform>(),
    )
}

fn is_canonical_model_push_constant_block(block: &Block) -> bool {
    is_canonical_mat4_block(
        block,
        &[offset_of!(ModelPushConstants, model)],
        size_of::<ModelPushConstants>(),
    )
}

fn is_canonical_material_push_constant_block(block: &Block) -> bool {
    let offset = BASE_COLOR_PUSH_CONSTANT_OFFSET as usize;
    let member_size = size_of::<MaterialPushConstants>();
    has_usize_value(block.size, offset + member_size)
        && has_usize_value(block.padded_size, offset + member_size)
        && block.members.len() == 1
        && block.members.first().is_some_and(|member| {
            has_usize_value(member.offset, offset)
                && has_usize_value(member.size, member_size)
                && has_usize_value(member.padded_size, member_size)
                && member.numeric.kind == NumericKind::Vector
                && member.numeric.scalar == Some(SampledScalar::Float(32))
                && member.numeric.vector_components == 4
                && !member.is_array
                && !member.has_members
        })
}

fn is_canonical_sampled_image(image: &ImageTraits) -> bool {
    // Zero declares a non-depth image and 2 gives no indication; DXC commonly
    // emits 2 for colour textures. Depth 1 and reserved values are rejected.
    image.dim == spirv::Dim::Dim2D
        && matches!(image.depth, 0 | 2)
        && image.arrayed == 0
        && image.ms == 0
        && image.sampled == 1
        && image.image_format == spirv::ImageFormat::Unknown
        && image.sampled_scalar == Some(SampledScalar::Float(32))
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
    inputs.retain(|input| !input.built_in);
    inputs.sort_by_key(|input| input.location);

    expected.sort_by_key(|attribute| attribute.location);
    if inputs.len() != expected.len() {
        return Err(unsupported_interface(ShaderStage::Vertex));
    }

    for (input, attribute) in inputs.iter().zip(&expected) {
        let Some(components) = vertex_components(attribute.format) else {
            return Err(unsupported_interface(ShaderStage::Vertex));
        };
        if input.location != Some(attribute.location)
            || input.component.is_some_and(|component| component != 0)
            || input.storage_class != spirv::StorageClass::Input
            || !is_float_vector(input, components)
        {
            return Err(unsupported_interface(ShaderStage::Vertex));
        }
    }
    Ok(())
}

fn validate_descriptor_bindings(
    module: &ReflectionModule,
    stage: ShaderStage,
    layout: &ShaderLayout,
) -> Result<()> {
    // Check every declaration, not just the entry point's static uses. Expected
    // bindings may be unused; unexpected bindings are rejected even when unused.
    let mut actual = module.descriptor_bindings(stage)?;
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
            || actual.is_array
            || actual.descriptor_type != Some(expected.descriptor_type)
        {
            return Err(unsupported_interface(stage));
        }

        let valid_resource = match (layout.interface, expected.descriptor_type) {
            (
                ShaderInterface::TexturedMaterial | ShaderInterface::LightmappedMaterial,
                vk::DescriptorType::UNIFORM_BUFFER,
            ) => actual.block.as_ref().is_some_and(is_canonical_camera_block),
            (
                ShaderInterface::TexturedMaterial | ShaderInterface::LightmappedMaterial,
                vk::DescriptorType::COMBINED_IMAGE_SAMPLER,
            ) => actual
                .image
                .as_ref()
                .is_some_and(is_canonical_sampled_image),
            _ => false,
        };
        if !valid_resource {
            return Err(unsupported_interface(stage));
        }
    }
    Ok(())
}

fn validate_push_constants(
    module: &ReflectionModule,
    stage: ShaderStage,
    layout: &ShaderLayout,
) -> Result<()> {
    let actual = module.push_constant_blocks(stage)?;
    let stage_flags = vulkan_stage(stage);
    let mut expected: Vec<_> = layout
        .push_constant_ranges
        .iter()
        .filter(|range| range.stage_flags.contains(stage_flags))
        .collect();
    expected.sort_by_key(|range| range.offset);
    if actual.len() != expected.len() {
        return Err(unsupported_interface(stage));
    }

    for (block, range) in actual.iter().zip(expected) {
        let valid = match (layout.interface, stage) {
            (
                ShaderInterface::TexturedMaterial | ShaderInterface::LightmappedMaterial,
                ShaderStage::Vertex,
            ) => {
                range.offset == 0
                    && has_usize_value(Some(range.size), size_of::<ModelPushConstants>())
                    && is_canonical_model_push_constant_block(block)
            }
            (
                ShaderInterface::TexturedMaterial | ShaderInterface::LightmappedMaterial,
                ShaderStage::Fragment,
            ) => {
                range.offset == BASE_COLOR_PUSH_CONSTANT_OFFSET
                    && has_usize_value(Some(range.size), size_of::<MaterialPushConstants>())
                    && is_canonical_material_push_constant_block(block)
            }
        };
        if !valid {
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
    if entries.len() != 1 || entries[0].execution_model != expected_stage(stage) {
        return Err(unsupported_interface(stage));
    }
    validate_push_constants(module, stage, layout)?;
    if stage == ShaderStage::Vertex {
        validate_vertex_inputs(module, entry_point.as_c_str(), layout)?;
    }
    validate_descriptor_bindings(module, stage, layout)?;
    Ok(entry_point)
}
