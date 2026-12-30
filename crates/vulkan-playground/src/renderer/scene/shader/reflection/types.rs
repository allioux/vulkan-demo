//! Safe SPIR-V type and decoration lookups used by canonical validation.

use std::collections::{HashMap, VecDeque};

use rspirv::dr::{Instruction, Module as DrModule, Operand};
use rspirv::spirv;

const MAX_TYPE_DEPTH: usize = 64;

pub(crate) type TypeResult<T> = Result<T, &'static str>;

pub(crate) fn operand(instruction: &Instruction, index: usize) -> TypeResult<&Operand> {
    instruction
        .operands
        .get(index)
        .ok_or("missing SPIR-V instruction operand")
}

fn expect_id(operand: &Operand) -> TypeResult<u32> {
    match operand {
        Operand::IdRef(id) => Ok(*id),
        _ => Err("expected a SPIR-V id operand"),
    }
}

fn expect_literal(operand: &Operand) -> TypeResult<u32> {
    match operand {
        Operand::LiteralBit32(value) => Ok(*value),
        _ => Err("expected a SPIR-V 32-bit literal operand"),
    }
}

pub(crate) fn id_operand(instruction: &Instruction, index: usize) -> TypeResult<u32> {
    expect_id(operand(instruction, index)?)
}

pub(crate) fn literal_operand(instruction: &Instruction, index: usize) -> TypeResult<u32> {
    expect_literal(operand(instruction, index)?)
}

pub(crate) fn storage_class_operand(
    instruction: &Instruction,
    index: usize,
) -> TypeResult<spirv::StorageClass> {
    match operand(instruction, index)? {
        Operand::StorageClass(storage_class) => Ok(*storage_class),
        _ => Err("expected a SPIR-V storage-class operand"),
    }
}

fn decoration_operand(instruction: &Instruction, index: usize) -> TypeResult<spirv::Decoration> {
    match operand(instruction, index)? {
        Operand::Decoration(decoration) => Ok(*decoration),
        _ => Err("expected a SPIR-V decoration operand"),
    }
}

pub(crate) fn execution_model_operand(
    instruction: &Instruction,
    index: usize,
) -> TypeResult<spirv::ExecutionModel> {
    match operand(instruction, index)? {
        Operand::ExecutionModel(model) => Ok(*model),
        _ => Err("expected a SPIR-V execution-model operand"),
    }
}

pub(crate) fn string_operand(instruction: &Instruction, index: usize) -> TypeResult<&str> {
    match operand(instruction, index)? {
        Operand::LiteralString(value) => Ok(value),
        _ => Err("expected a SPIR-V string operand"),
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum SampledScalar {
    Float(u32),
    Integer { width: u32, signedness: u32 },
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum NumericKind {
    Scalar,
    Vector,
    Matrix,
    #[default]
    Other,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct NumericTraits {
    pub kind: NumericKind,
    pub scalar: Option<SampledScalar>,
    pub vector_components: u32,
    pub matrix_columns: u32,
    pub matrix_rows: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct ImageTraits {
    pub dim: spirv::Dim,
    pub depth: u32,
    pub arrayed: u32,
    pub ms: u32,
    pub sampled: u32,
    pub image_format: spirv::ImageFormat,
    pub sampled_scalar: Option<SampledScalar>,
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Decorations {
    pub set: Option<u32>,
    pub binding: Option<u32>,
    pub location: Option<u32>,
    pub component: Option<u32>,
    pub built_in: bool,
    pub block: bool,
    pub buffer_block: bool,
    pub column_major: bool,
    pub row_major: bool,
    pub matrix_stride: Option<u32>,
    pub offset: Option<u32>,
    pub array_stride: Option<u32>,
}

fn set_value(target: &mut Option<u32>, value: u32) -> TypeResult<()> {
    if target.is_some_and(|existing| existing != value) {
        return Err("conflicting SPIR-V decorations");
    }
    *target = Some(value);
    Ok(())
}

fn merge_value(target: &mut Option<u32>, value: Option<u32>) -> TypeResult<bool> {
    let Some(value) = value else {
        return Ok(false);
    };
    if target.is_some_and(|existing| existing != value) {
        return Err("conflicting SPIR-V decorations");
    }
    if target.is_none() {
        *target = Some(value);
        return Ok(true);
    }
    Ok(false)
}

impl Decorations {
    fn apply(&mut self, decoration: spirv::Decoration, value: Option<&Operand>) -> TypeResult<()> {
        match decoration {
            spirv::Decoration::DescriptorSet => set_value(
                &mut self.set,
                expect_literal(value.ok_or("missing set value")?)?,
            ),
            spirv::Decoration::Binding => set_value(
                &mut self.binding,
                expect_literal(value.ok_or("missing binding value")?)?,
            ),
            spirv::Decoration::Location => set_value(
                &mut self.location,
                expect_literal(value.ok_or("missing location value")?)?,
            ),
            spirv::Decoration::Component => set_value(
                &mut self.component,
                expect_literal(value.ok_or("missing component value")?)?,
            ),
            spirv::Decoration::Offset => set_value(
                &mut self.offset,
                expect_literal(value.ok_or("missing offset value")?)?,
            ),
            spirv::Decoration::MatrixStride => set_value(
                &mut self.matrix_stride,
                expect_literal(value.ok_or("missing matrix-stride value")?)?,
            ),
            spirv::Decoration::ArrayStride => set_value(
                &mut self.array_stride,
                expect_literal(value.ok_or("missing array-stride value")?)?,
            ),
            spirv::Decoration::BuiltIn => {
                if !matches!(value, Some(Operand::BuiltIn(_))) {
                    return Err("invalid built-in decoration");
                }
                self.built_in = true;
                Ok(())
            }
            spirv::Decoration::Block => {
                self.block = true;
                Ok(())
            }
            spirv::Decoration::BufferBlock => {
                self.buffer_block = true;
                Ok(())
            }
            spirv::Decoration::ColMajor => {
                self.column_major = true;
                Ok(())
            }
            spirv::Decoration::RowMajor => {
                self.row_major = true;
                Ok(())
            }
            _ => Ok(()),
        }
    }

    fn merge(&mut self, other: Self) -> TypeResult<bool> {
        let mut changed = false;
        changed |= merge_value(&mut self.set, other.set)?;
        changed |= merge_value(&mut self.binding, other.binding)?;
        changed |= merge_value(&mut self.location, other.location)?;
        changed |= merge_value(&mut self.component, other.component)?;
        changed |= merge_value(&mut self.matrix_stride, other.matrix_stride)?;
        changed |= merge_value(&mut self.offset, other.offset)?;
        changed |= merge_value(&mut self.array_stride, other.array_stride)?;
        for (target, source) in [
            (&mut self.built_in, other.built_in),
            (&mut self.block, other.block),
            (&mut self.buffer_block, other.buffer_block),
            (&mut self.column_major, other.column_major),
            (&mut self.row_major, other.row_major),
        ] {
            if source && !*target {
                *target = true;
                changed = true;
            }
        }
        Ok(changed)
    }
}

#[derive(Default)]
pub(crate) struct DecorationMap {
    ids: HashMap<u32, Decorations>,
    members: HashMap<(u32, u32), Decorations>,
}

impl DecorationMap {
    pub(crate) fn new(module: &DrModule) -> TypeResult<Self> {
        let mut result = Self::default();
        let mut groups: HashMap<u32, Vec<u32>> = HashMap::new();
        let mut member_groups: HashMap<u32, Vec<(u32, u32)>> = HashMap::new();

        for instruction in &module.annotations {
            match instruction.class.opcode {
                spirv::Op::Decorate => {
                    let target = id_operand(instruction, 0)?;
                    let decoration = decoration_operand(instruction, 1)?;
                    result
                        .ids
                        .entry(target)
                        .or_default()
                        .apply(decoration, instruction.operands.get(2))?;
                }
                spirv::Op::MemberDecorate => {
                    let target = id_operand(instruction, 0)?;
                    let member = literal_operand(instruction, 1)?;
                    let decoration = decoration_operand(instruction, 2)?;
                    result
                        .members
                        .entry((target, member))
                        .or_default()
                        .apply(decoration, instruction.operands.get(3))?;
                }
                spirv::Op::GroupDecorate => {
                    let group = id_operand(instruction, 0)?;
                    for operand in instruction.operands.iter().skip(1) {
                        groups.entry(group).or_default().push(expect_id(operand)?);
                    }
                }
                spirv::Op::GroupMemberDecorate => {
                    let group = id_operand(instruction, 0)?;
                    let operands = instruction
                        .operands
                        .get(1..)
                        .ok_or("missing group-member targets")?;
                    if !operands.len().is_multiple_of(2) {
                        return Err("odd group-member target operand count");
                    }
                    for target in operands.as_chunks::<2>().0 {
                        member_groups
                            .entry(group)
                            .or_default()
                            .push((expect_id(&target[0])?, expect_literal(&target[1])?));
                    }
                }
                _ => {}
            }
        }

        // Groups are deprecated but still valid in older modules. Propagate all
        // decorations monotonically to a fixed point, including nested groups.
        let mut pending: VecDeque<u32> = result.ids.keys().copied().collect();
        while let Some(source) = pending.pop_front() {
            let decorations = result.get(source);
            if let Some(targets) = groups.get(&source) {
                for &target in targets {
                    if result.ids.entry(target).or_default().merge(decorations)? {
                        pending.push_back(target);
                    }
                }
            }
            if let Some(targets) = member_groups.get(&source) {
                for &target in targets {
                    result
                        .members
                        .entry(target)
                        .or_default()
                        .merge(decorations)?;
                }
            }
        }
        Ok(result)
    }

    pub(crate) fn get(&self, id: u32) -> Decorations {
        self.ids.get(&id).copied().unwrap_or_default()
    }

    pub(crate) fn member(&self, id: u32, member: u32) -> Decorations {
        self.members.get(&(id, member)).copied().unwrap_or_default()
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct TypeInfo {
    pub numeric: NumericTraits,
    pub size: Option<u32>,
    pub alignment: Option<u32>,
    pub padded_size: Option<u32>,
    pub is_array: bool,
    pub has_members: bool,
}

pub(crate) struct Context<'a> {
    module: &'a DrModule,
    instruction_indices: &'a HashMap<u32, usize>,
    pub decorations: &'a DecorationMap,
}

impl<'a> Context<'a> {
    pub(crate) fn new(
        module: &'a DrModule,
        instruction_indices: &'a HashMap<u32, usize>,
        decorations: &'a DecorationMap,
    ) -> Self {
        Self {
            module,
            instruction_indices,
            decorations,
        }
    }

    pub(crate) fn instruction(&self, id: u32) -> TypeResult<&'a Instruction> {
        let index = self
            .instruction_indices
            .get(&id)
            .ok_or("unknown SPIR-V result id")?;
        self.module
            .types_global_values
            .get(*index)
            .ok_or("invalid SPIR-V instruction index")
    }

    pub(crate) fn pointee(&self, variable: &Instruction) -> TypeResult<(spirv::StorageClass, u32)> {
        if variable.class.opcode != spirv::Op::Variable {
            return Err("expected a SPIR-V variable");
        }
        let storage_class = storage_class_operand(variable, 0)?;
        let pointer_id = variable
            .result_type
            .ok_or("SPIR-V variable has no result type")?;
        let pointer = self.instruction(pointer_id)?;
        if pointer.class.opcode != spirv::Op::TypePointer {
            return Err("SPIR-V variable type is not a pointer");
        }
        if storage_class_operand(pointer, 0)? != storage_class {
            return Err("SPIR-V variable and pointer storage classes differ");
        }
        Ok((storage_class, id_operand(pointer, 1)?))
    }

    pub(crate) fn constant(&self, id: u32) -> TypeResult<Option<u32>> {
        let instruction = self.instruction(id)?;
        if instruction.class.opcode != spirv::Op::Constant {
            return Ok(None);
        }
        match operand(instruction, 0)? {
            Operand::LiteralBit32(value) => Ok(Some(*value)),
            Operand::LiteralBit64(value) => Ok(Some(
                u32::try_from(*value).map_err(|_| "SPIR-V constant does not fit in 32 bits")?,
            )),
            _ => Err("invalid SPIR-V constant operand"),
        }
    }

    pub(crate) fn type_info(&self, id: u32) -> TypeResult<TypeInfo> {
        self.type_info_at(id, 0)
    }

    fn type_info_at(&self, id: u32, depth: usize) -> TypeResult<TypeInfo> {
        if depth >= MAX_TYPE_DEPTH {
            return Err("SPIR-V type nesting is too deep");
        }
        let instruction = self.instruction(id)?;
        match instruction.class.opcode {
            spirv::Op::TypeFloat => {
                let width = literal_operand(instruction, 0)?;
                Ok(TypeInfo::scalar(SampledScalar::Float(width), width))
            }
            spirv::Op::TypeInt => {
                let width = literal_operand(instruction, 0)?;
                let signedness = literal_operand(instruction, 1)?;
                Ok(TypeInfo::scalar(
                    SampledScalar::Integer { width, signedness },
                    width,
                ))
            }
            spirv::Op::TypeBool => Ok(TypeInfo {
                numeric: NumericTraits {
                    kind: NumericKind::Scalar,
                    ..NumericTraits::default()
                },
                ..TypeInfo::default()
            }),
            spirv::Op::TypeVector => self.vector_info(instruction, depth),
            spirv::Op::TypeMatrix => self.matrix_info(instruction, depth),
            spirv::Op::TypeArray => self.array_info(id, instruction, depth),
            spirv::Op::TypeRuntimeArray => {
                let element = self.type_info_at(id_operand(instruction, 0)?, depth + 1)?;
                Ok(TypeInfo {
                    alignment: element.alignment,
                    is_array: true,
                    has_members: element.has_members,
                    ..TypeInfo::default()
                })
            }
            spirv::Op::TypeStruct => Ok(TypeInfo {
                has_members: true,
                ..TypeInfo::default()
            }),
            _ => Ok(TypeInfo::default()),
        }
    }

    fn vector_info(&self, instruction: &Instruction, depth: usize) -> TypeResult<TypeInfo> {
        let component_id = id_operand(instruction, 0)?;
        let count = literal_operand(instruction, 1)?;
        if !matches!(count, 2..=4) {
            return Err("invalid SPIR-V vector component count");
        }
        let component = self.type_info_at(component_id, depth + 1)?;
        if component.numeric.kind != NumericKind::Scalar
            || component.is_array
            || component.has_members
        {
            return Err("invalid SPIR-V vector component type");
        }
        let size = component.size.and_then(|size| size.checked_mul(count));
        let alignment = component.alignment.and_then(|alignment| {
            let raw = alignment.checked_mul(count)?;
            if count == 3 {
                let full_vector = alignment.checked_mul(4)?;
                round_up(raw, full_vector)
            } else {
                Some(raw)
            }
        });
        let padded_size = match (size, alignment) {
            (Some(size), Some(alignment)) => round_up(size, alignment),
            _ => None,
        };
        Ok(TypeInfo {
            numeric: NumericTraits {
                kind: NumericKind::Vector,
                scalar: component.numeric.scalar,
                vector_components: count,
                ..NumericTraits::default()
            },
            size,
            alignment,
            padded_size,
            ..TypeInfo::default()
        })
    }

    fn matrix_info(&self, instruction: &Instruction, depth: usize) -> TypeResult<TypeInfo> {
        let column_id = id_operand(instruction, 0)?;
        let columns = literal_operand(instruction, 1)?;
        if columns == 0 {
            return Err("invalid SPIR-V matrix column count");
        }
        let column = self.type_info_at(column_id, depth + 1)?;
        if column.numeric.kind != NumericKind::Vector || column.is_array || column.has_members {
            return Err("invalid SPIR-V matrix column type");
        }
        Ok(TypeInfo {
            numeric: NumericTraits {
                kind: NumericKind::Matrix,
                scalar: column.numeric.scalar,
                vector_components: column.numeric.vector_components,
                matrix_columns: columns,
                matrix_rows: column.numeric.vector_components,
            },
            size: column.size.and_then(|size| size.checked_mul(columns)),
            alignment: column.alignment,
            padded_size: column
                .padded_size
                .and_then(|size| size.checked_mul(columns)),
            ..TypeInfo::default()
        })
    }

    fn array_info(&self, id: u32, instruction: &Instruction, depth: usize) -> TypeResult<TypeInfo> {
        let element = self.type_info_at(id_operand(instruction, 0)?, depth + 1)?;
        let count = self.constant(id_operand(instruction, 1)?)?;
        let stride = self
            .decorations
            .get(id)
            .array_stride
            .or(element.padded_size);
        Ok(TypeInfo {
            size: match (element.size, count) {
                (Some(size), Some(count)) => size.checked_mul(count),
                _ => None,
            },
            alignment: element.alignment,
            padded_size: match (stride, count) {
                (Some(stride), Some(count)) => stride.checked_mul(count),
                _ => None,
            },
            is_array: true,
            has_members: element.has_members,
            ..TypeInfo::default()
        })
    }

    fn scalar_at(&self, id: u32) -> TypeResult<Option<SampledScalar>> {
        let instruction = self.instruction(id)?;
        match instruction.class.opcode {
            spirv::Op::TypeFloat => {
                Ok(Some(SampledScalar::Float(literal_operand(instruction, 0)?)))
            }
            spirv::Op::TypeInt => Ok(Some(SampledScalar::Integer {
                width: literal_operand(instruction, 0)?,
                signedness: literal_operand(instruction, 1)?,
            })),
            _ => Ok(None),
        }
    }

    pub(crate) fn image_traits(&self, id: u32) -> TypeResult<ImageTraits> {
        self.image_traits_at(id, 0)
    }

    fn image_traits_at(&self, id: u32, depth: usize) -> TypeResult<ImageTraits> {
        if depth >= MAX_TYPE_DEPTH {
            return Err("SPIR-V image type nesting is too deep");
        }
        let instruction = self.instruction(id)?;
        let image_id = match instruction.class.opcode {
            spirv::Op::TypeSampledImage => id_operand(instruction, 0)?,
            spirv::Op::TypeImage => id,
            _ => return Err("expected a SPIR-V image type"),
        };
        let image = self.instruction(image_id)?;
        if image.class.opcode != spirv::Op::TypeImage {
            return Err("expected a SPIR-V image type");
        }
        let dim = match operand(image, 1)? {
            Operand::Dim(dim) => *dim,
            _ => return Err("invalid SPIR-V image dimension"),
        };
        let image_format = match operand(image, 6)? {
            Operand::ImageFormat(format) => *format,
            _ => return Err("invalid SPIR-V image format"),
        };
        Ok(ImageTraits {
            dim,
            depth: literal_operand(image, 2)?,
            arrayed: literal_operand(image, 3)?,
            ms: literal_operand(image, 4)?,
            sampled: literal_operand(image, 5)?,
            image_format,
            sampled_scalar: self.scalar_at(id_operand(image, 0)?)?,
        })
    }
}

impl TypeInfo {
    fn scalar(scalar: SampledScalar, width: u32) -> Self {
        let size = (width != 0 && width.is_multiple_of(8)).then_some(width / 8);
        Self {
            numeric: NumericTraits {
                kind: NumericKind::Scalar,
                scalar: Some(scalar),
                ..NumericTraits::default()
            },
            size,
            alignment: size,
            padded_size: size,
            ..Self::default()
        }
    }
}

pub(crate) fn round_up(value: u32, alignment: u32) -> Option<u32> {
    if alignment == 0 {
        return None;
    }
    value
        .checked_add(alignment - 1)
        .map(|value| value / alignment * alignment)
}
