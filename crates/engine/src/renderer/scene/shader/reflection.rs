//! Owned, read-only SPIR-V views used by canonical shader validation.

use std::collections::{HashMap, HashSet};
use std::ffi::CStr;

use ash::vk;
use rspirv::dr::{Instruction, Module as DrModule, Operand};
use rspirv::spirv;

use crate::error::Result;
use crate::scene::ShaderStage;

use super::{reflection_error, unsupported_interface};

mod reader;
mod types;

use reader::read_module;
use types::{
    Context, DecorationMap, Decorations, TypeResult, execution_model_operand, id_operand, round_up,
    string_operand,
};
pub(crate) use types::{ImageTraits, NumericKind, NumericTraits, SampledScalar};

const MAX_RESOURCE_DEPTH: usize = 64;
// The camera and model blocks have at most two members. Reject larger blocks
// before allocating their member vectors.
const MAX_CANONICAL_BLOCK_MEMBERS: usize = 2;
// Vertex stages have one camera UBO. Fragment stages have at most base-color
// and lightmap images. Count candidates before expanding resources so variables
// sharing a wide struct cannot multiply allocations.
fn max_canonical_descriptors(stage: ShaderStage) -> usize {
    match stage {
        ShaderStage::Vertex => 1,
        ShaderStage::Fragment => 2,
    }
}

fn is_variable_with_storage_class(
    instruction: &Instruction,
    storage_class: spirv::StorageClass,
) -> bool {
    instruction.class.opcode == spirv::Op::Variable
        && matches!(
            instruction.operands.first(),
            Some(Operand::StorageClass(actual)) if *actual == storage_class
        )
}

pub(crate) struct Module {
    module: DrModule,
    instruction_indices: HashMap<u32, usize>,
    decorations: DecorationMap,
}

pub(crate) struct EntryPoint {
    pub name: String,
    pub execution_model: spirv::ExecutionModel,
}

pub(crate) struct InputVariable {
    pub location: Option<u32>,
    pub component: Option<u32>,
    pub storage_class: spirv::StorageClass,
    pub built_in: bool,
    pub numeric: NumericTraits,
    pub is_array: bool,
    pub has_members: bool,
}

pub(crate) struct BlockMember {
    pub offset: Option<u32>,
    pub size: Option<u32>,
    pub padded_size: Option<u32>,
    pub matrix_stride: Option<u32>,
    pub column_major: bool,
    pub row_major: bool,
    pub numeric: NumericTraits,
    pub is_array: bool,
    pub has_members: bool,
}

pub(crate) struct Block {
    pub size: Option<u32>,
    pub padded_size: Option<u32>,
    pub members: Vec<BlockMember>,
}

pub(crate) struct DescriptorBinding {
    pub set: u32,
    pub binding: u32,
    pub descriptor_type: Option<vk::DescriptorType>,
    pub count: u32,
    pub is_array: bool,
    pub image: Option<ImageTraits>,
    pub block: Option<Block>,
}

struct Resource {
    descriptor_type: Option<vk::DescriptorType>,
    count: u32,
    is_array: bool,
    image: Option<ImageTraits>,
    block: Option<Block>,
}

impl Default for Resource {
    fn default() -> Self {
        Self {
            descriptor_type: None,
            count: 1,
            is_array: false,
            image: None,
            block: None,
        }
    }
}

fn lift_type<T>(stage: ShaderStage, result: TypeResult<T>) -> Result<T> {
    result.map_err(|error| reflection_error(stage, error))
}

fn instruction_indices(module: &DrModule) -> TypeResult<HashMap<u32, usize>> {
    let mut result = HashMap::new();
    for (index, instruction) in module.types_global_values.iter().enumerate() {
        if let Some(id) = instruction.result_id
            && result.insert(id, index).is_some()
        {
            return Err("duplicate SPIR-V result id");
        }
    }
    Ok(result)
}

impl Module {
    pub(crate) fn new(code: &[u32], stage: ShaderStage) -> Result<Self> {
        if code.len() < 5 {
            return Err(reflection_error(stage, "invalid SPIR-V code size"));
        }
        let module = lift_type(stage, read_module(code))?;
        let instruction_indices = lift_type(stage, instruction_indices(&module))?;
        let decorations = lift_type(stage, DecorationMap::new(&module))?;
        Ok(Self {
            module,
            instruction_indices,
            decorations,
        })
    }

    fn context(&self) -> Context<'_> {
        Context::new(&self.module, &self.instruction_indices, &self.decorations)
    }

    pub(crate) fn entry_points(&self, stage: ShaderStage) -> Result<Vec<EntryPoint>> {
        self.module
            .entry_points
            .iter()
            .map(|instruction| {
                Ok(EntryPoint {
                    name: lift_type(stage, string_operand(instruction, 2))?.to_owned(),
                    execution_model: lift_type(stage, execution_model_operand(instruction, 0))?,
                })
            })
            .collect()
    }

    pub(crate) fn input_variables(
        &self,
        entry_point: &CStr,
        stage: ShaderStage,
    ) -> Result<Vec<InputVariable>> {
        let entry_name = entry_point
            .to_str()
            .map_err(|_| reflection_error(stage, "entry-point name is not UTF-8"))?;
        let entry = self
            .module
            .entry_points
            .iter()
            .find(|instruction| string_operand(instruction, 2).is_ok_and(|name| name == entry_name))
            .ok_or_else(|| reflection_error(stage, "SPIR-V entry point not found"))?;
        let context = self.context();
        let mut result = Vec::new();
        let mut interface_inputs = HashSet::new();
        for operand in entry.operands.iter().skip(3) {
            let id = match operand {
                Operand::IdRef(id) => *id,
                _ => {
                    return Err(reflection_error(
                        stage,
                        "invalid entry-point interface operand",
                    ));
                }
            };
            let variable = lift_type(stage, context.instruction(id))?;
            let (storage_class, pointee) = lift_type(stage, context.pointee(variable))?;
            if storage_class != spirv::StorageClass::Input {
                continue;
            }
            interface_inputs.insert(id);
            let info = lift_type(stage, context.type_info(pointee))?;
            let decorations = self.decorations.get(id);
            result.push(InputVariable {
                location: decorations.location,
                component: decorations.component,
                storage_class,
                built_in: decorations.built_in,
                numeric: info.numeric,
                is_array: info.is_array,
                has_members: info.has_members,
            });
        }

        // Do not let an incomplete interface hide an Input declaration. This
        // also rejects unused inputs omitted from the interface, keeping the
        // canonical vertex contract module-wide like descriptor validation.
        for variable in self
            .module
            .types_global_values
            .iter()
            .filter(|instruction| instruction.class.opcode == spirv::Op::Variable)
        {
            let id = variable
                .result_id
                .ok_or_else(|| reflection_error(stage, "SPIR-V variable has no result id"))?;
            let (storage_class, _) = lift_type(stage, context.pointee(variable))?;
            if storage_class == spirv::StorageClass::Input && !interface_inputs.contains(&id) {
                return Err(unsupported_interface(stage));
            }
        }
        Ok(result)
    }

    pub(crate) fn push_constant_blocks(&self, stage: ShaderStage) -> Result<Vec<Block>> {
        // Bound the count before block expansion for the same reason as descriptors.
        let maximum = 1;
        let variable_count = self
            .module
            .types_global_values
            .iter()
            .filter(|instruction| {
                is_variable_with_storage_class(instruction, spirv::StorageClass::PushConstant)
            })
            .take(maximum + 1)
            .count();
        if variable_count > maximum {
            return Err(unsupported_interface(stage));
        }

        let context = self.context();
        let mut result = Vec::with_capacity(variable_count);
        for variable in self
            .module
            .types_global_values
            .iter()
            .filter(|instruction| {
                is_variable_with_storage_class(instruction, spirv::StorageClass::PushConstant)
            })
        {
            let (_, pointee) = lift_type(stage, context.pointee(variable))?;
            let instruction = lift_type(stage, context.instruction(pointee))?;
            if instruction.class.opcode != spirv::Op::TypeStruct {
                return Err(unsupported_interface(stage));
            }
            let id = instruction
                .result_id
                .ok_or_else(|| reflection_error(stage, "SPIR-V struct has no result id"))?;
            let decorations = context.decorations.get(id);
            if !decorations.block || decorations.buffer_block {
                return Err(unsupported_interface(stage));
            }
            result.push(block_from_struct(&context, instruction, stage)?);
        }
        Ok(result)
    }

    fn descriptor_candidate(
        &self,
        context: &Context<'_>,
        variable: &Instruction,
        stage: ShaderStage,
    ) -> Result<Option<(spirv::StorageClass, u32, Decorations)>> {
        let id = variable
            .result_id
            .ok_or_else(|| reflection_error(stage, "SPIR-V variable has no result id"))?;
        let (storage_class, pointee) = lift_type(stage, context.pointee(variable))?;
        let decorations = self.decorations.get(id);
        let descriptor_storage = matches!(
            storage_class,
            spirv::StorageClass::Uniform
                | spirv::StorageClass::UniformConstant
                | spirv::StorageClass::StorageBuffer
        );
        let has_descriptor_decoration = decorations.set.is_some() || decorations.binding.is_some();
        Ok(
            (descriptor_storage || has_descriptor_decoration).then_some((
                storage_class,
                pointee,
                decorations,
            )),
        )
    }

    pub(crate) fn descriptor_bindings(&self, stage: ShaderStage) -> Result<Vec<DescriptorBinding>> {
        let context = self.context();
        let max_descriptors = max_canonical_descriptors(stage);
        let mut candidate_count = 0;
        for variable in self
            .module
            .types_global_values
            .iter()
            .filter(|instruction| instruction.class.opcode == spirv::Op::Variable)
        {
            if self
                .descriptor_candidate(&context, variable, stage)?
                .is_some()
            {
                candidate_count += 1;
                if candidate_count > max_descriptors {
                    return Err(unsupported_interface(stage));
                }
            }
        }
        if candidate_count == 0 {
            return Ok(Vec::new());
        }

        let mut result = Vec::with_capacity(candidate_count);
        for variable in self
            .module
            .types_global_values
            .iter()
            .filter(|instruction| instruction.class.opcode == spirv::Op::Variable)
        {
            let Some((storage_class, pointee, decorations)) =
                self.descriptor_candidate(&context, variable, stage)?
            else {
                continue;
            };
            let (Some(set), Some(binding)) = (decorations.set, decorations.binding) else {
                return Err(unsupported_interface(stage));
            };
            if !matches!(
                storage_class,
                spirv::StorageClass::Uniform | spirv::StorageClass::UniformConstant
            ) {
                return Err(unsupported_interface(stage));
            }
            let resource = resource(&context, pointee, storage_class, stage, 0)?;
            result.push(DescriptorBinding {
                set,
                binding,
                descriptor_type: resource.descriptor_type,
                count: resource.count,
                is_array: resource.is_array,
                image: resource.image,
                block: resource.block,
            });
        }
        Ok(result)
    }
}

fn resource(
    context: &Context<'_>,
    type_id: u32,
    storage_class: spirv::StorageClass,
    stage: ShaderStage,
    depth: usize,
) -> Result<Resource> {
    if depth >= MAX_RESOURCE_DEPTH {
        return Err(reflection_error(
            stage,
            "SPIR-V resource nesting is too deep",
        ));
    }
    let instruction = lift_type(stage, context.instruction(type_id))?;
    match instruction.class.opcode {
        spirv::Op::TypeArray => {
            let element =
                id_operand(instruction, 0).map_err(|error| reflection_error(stage, error))?;
            let length =
                id_operand(instruction, 1).map_err(|error| reflection_error(stage, error))?;
            let count = lift_type(stage, context.constant(length))?;
            let mut resource = resource(context, element, storage_class, stage, depth + 1)?;
            resource.count = count.unwrap_or(0);
            resource.is_array = true;
            Ok(resource)
        }
        spirv::Op::TypeRuntimeArray => {
            let element =
                id_operand(instruction, 0).map_err(|error| reflection_error(stage, error))?;
            let mut resource = resource(context, element, storage_class, stage, depth + 1)?;
            resource.count = 0;
            resource.is_array = true;
            Ok(resource)
        }
        spirv::Op::TypeSampledImage => {
            let image = lift_type(stage, context.image_traits(type_id))?;
            Ok(Resource {
                descriptor_type: (storage_class == spirv::StorageClass::UniformConstant)
                    .then_some(vk::DescriptorType::COMBINED_IMAGE_SAMPLER),
                image: Some(image),
                ..Resource::default()
            })
        }
        spirv::Op::TypeImage => {
            let image = lift_type(stage, context.image_traits(type_id))?;
            let descriptor_type = if storage_class == spirv::StorageClass::UniformConstant {
                match image.sampled {
                    1 => Some(vk::DescriptorType::SAMPLED_IMAGE),
                    2 => Some(vk::DescriptorType::STORAGE_IMAGE),
                    _ => None,
                }
            } else {
                None
            };
            Ok(Resource {
                descriptor_type,
                image: Some(image),
                ..Resource::default()
            })
        }
        spirv::Op::TypeSampler => Ok(Resource {
            descriptor_type: (storage_class == spirv::StorageClass::UniformConstant)
                .then_some(vk::DescriptorType::SAMPLER),
            ..Resource::default()
        }),
        spirv::Op::TypeStruct => {
            let block = block_from_struct(context, instruction, stage)?;
            let id = instruction
                .result_id
                .ok_or_else(|| reflection_error(stage, "SPIR-V struct has no result id"))?;
            let decorations = context.decorations.get(id);
            if decorations.block && decorations.buffer_block {
                return Err(reflection_error(
                    stage,
                    "conflicting SPIR-V block decorations",
                ));
            }
            let descriptor_type = match storage_class {
                spirv::StorageClass::Uniform if decorations.block => {
                    Some(vk::DescriptorType::UNIFORM_BUFFER)
                }
                spirv::StorageClass::Uniform if decorations.buffer_block => {
                    Some(vk::DescriptorType::STORAGE_BUFFER)
                }
                spirv::StorageClass::StorageBuffer => Some(vk::DescriptorType::STORAGE_BUFFER),
                _ => None,
            };
            Ok(Resource {
                descriptor_type,
                block: Some(block),
                ..Resource::default()
            })
        }
        _ => Ok(Resource::default()),
    }
}

fn block_from_struct(
    context: &Context<'_>,
    instruction: &Instruction,
    stage: ShaderStage,
) -> Result<Block> {
    if instruction.operands.len() > MAX_CANONICAL_BLOCK_MEMBERS {
        return Err(unsupported_interface(stage));
    }
    let struct_id = instruction
        .result_id
        .ok_or_else(|| reflection_error(stage, "SPIR-V struct has no result id"))?;
    let mut members = Vec::with_capacity(instruction.operands.len());
    let mut size = Some(0_u32);
    let mut alignment = Some(16_u32);

    for (index, operand) in instruction.operands.iter().enumerate() {
        let member_type = match operand {
            Operand::IdRef(id) => *id,
            _ => return Err(reflection_error(stage, "invalid SPIR-V struct member")),
        };
        let info = lift_type(stage, context.type_info(member_type))?;
        let member_index = u32::try_from(index)
            .map_err(|_| reflection_error(stage, "SPIR-V struct member index overflow"))?;
        let decorations = context.decorations.member(struct_id, member_index);
        let padded_size = if info.numeric.kind == NumericKind::Matrix {
            match (decorations.matrix_stride, info.numeric.matrix_columns) {
                (Some(stride), columns) => stride.checked_mul(columns),
                _ => None,
            }
        } else {
            info.padded_size
        };
        size = match (size, decorations.offset, padded_size) {
            (Some(current), Some(offset), Some(padded_size)) => {
                offset.checked_add(padded_size).map(|end| current.max(end))
            }
            _ => None,
        };
        alignment = match (alignment, info.alignment) {
            (Some(current), Some(member_alignment)) => Some(current.max(member_alignment)),
            _ => None,
        };
        members.push(BlockMember {
            offset: decorations.offset,
            size: info.size,
            padded_size,
            matrix_stride: decorations.matrix_stride,
            column_major: decorations.column_major,
            row_major: decorations.row_major,
            numeric: info.numeric,
            is_array: info.is_array,
            has_members: info.has_members,
        });
    }

    let padded_size = match (size, alignment) {
        (Some(size), Some(alignment)) => round_up(size, alignment),
        _ => None,
    };
    Ok(Block {
        size,
        padded_size,
        members,
    })
}
