//! Bounded reader for the global SPIR-V data used by canonical reflection.
//!
//! This deliberately does not use `rspirv::binary`: that general parser has
//! panic paths for malformed input. Function bodies are skipped using checked
//! instruction boundaries; only reflection-relevant global nodes are decoded.

use std::collections::HashSet;

use rspirv::dr::{Instruction, Module as DrModule, ModuleHeader, Operand};
use rspirv::grammar::{self, OperandKind};
use rspirv::spirv;

use super::types::TypeResult;

const SPIRV_MAGIC: u32 = 0x0723_0203;
const HEADER_WORDS: usize = 5;

struct RawInstruction<'a> {
    opcode: spirv::Op,
    result_type: Option<u32>,
    result_id: Option<u32>,
    operand_start: usize,
    bound: u32,
    words: &'a [u32],
}

impl RawInstruction<'_> {
    fn operands(&self) -> &[u32] {
        &self.words[self.operand_start..]
    }

    fn instruction(&self, operands: Vec<Operand>) -> Instruction {
        Instruction::new(self.opcode, self.result_type, self.result_id, operands)
    }
}

fn word(words: &[u32], index: usize) -> TypeResult<u32> {
    words
        .get(index)
        .copied()
        .ok_or("missing SPIR-V instruction operand")
}

fn exact_words(words: &[u32], expected: usize) -> TypeResult<()> {
    if words.len() == expected {
        Ok(())
    } else {
        Err("incorrect SPIR-V instruction operand count")
    }
}

fn check_id(id: u32, bound: u32) -> TypeResult<u32> {
    if id == 0 || id >= bound {
        Err("SPIR-V id is outside the module bound")
    } else {
        Ok(id)
    }
}

fn id_operand(raw: &RawInstruction<'_>, value: u32) -> TypeResult<Operand> {
    Ok(Operand::IdRef(check_id(value, raw.bound)?))
}

trait FromSpvWord: Sized {
    fn from_spv_word(word: u32) -> Option<Self>;
}

macro_rules! impl_from_spv_word {
    ($($type:ty),+ $(,)?) => {
        $(
            impl FromSpvWord for $type {
                fn from_spv_word(word: u32) -> Option<Self> {
                    Self::from_u32(word)
                }
            }
        )+
    };
}

impl_from_spv_word!(
    spirv::ExecutionModel,
    spirv::BuiltIn,
    spirv::Decoration,
    spirv::StorageClass,
    spirv::FPEncoding,
    spirv::Dim,
    spirv::ImageFormat,
    spirv::AccessQualifier,
);

fn enum_operand<T: FromSpvWord>(value: u32) -> TypeResult<T> {
    T::from_spv_word(value).ok_or("invalid SPIR-V enum operand")
}

fn next_instruction<'a>(
    code: &'a [u32],
    offset: usize,
    bound: u32,
    seen_ids: &mut HashSet<u32>,
) -> TypeResult<(RawInstruction<'a>, usize)> {
    let first = *code.get(offset).ok_or("unexpected end of SPIR-V module")?;
    let word_count = (first >> 16) as usize;
    if word_count == 0 {
        return Err("invalid zero-sized SPIR-V instruction");
    }
    let end = offset
        .checked_add(word_count)
        .ok_or("SPIR-V instruction range overflow")?;
    let words = code
        .get(offset..end)
        .ok_or("truncated SPIR-V instruction")?;
    let grammar = grammar::INSTRUCTION_TABLE
        .lookup_opcode(first & 0xffff)
        .ok_or("unknown SPIR-V opcode")?;

    let mut logical_index = 0;
    let mut operand_start = 1;
    let mut result_type = None;
    let mut result_id = None;
    if grammar
        .operands
        .get(logical_index)
        .is_some_and(|operand| operand.kind == OperandKind::IdResultType)
    {
        result_type = Some(check_id(word(words, operand_start)?, bound)?);
        logical_index += 1;
        operand_start += 1;
    }
    if grammar
        .operands
        .get(logical_index)
        .is_some_and(|operand| operand.kind == OperandKind::IdResult)
    {
        let id = check_id(word(words, operand_start)?, bound)?;
        if !seen_ids.insert(id) {
            return Err("duplicate SPIR-V result id");
        }
        result_id = Some(id);
        operand_start += 1;
    }

    Ok((
        RawInstruction {
            opcode: grammar.opcode,
            result_type,
            result_id,
            operand_start,
            bound,
            words,
        },
        end,
    ))
}

fn decode_string(words: &[u32]) -> TypeResult<(String, usize)> {
    let mut bytes = Vec::new();
    for (index, word) in words.iter().enumerate() {
        let encoded = word.to_le_bytes();
        if let Some(nul) = encoded.iter().position(|byte| *byte == 0) {
            if encoded[nul + 1..].iter().any(|byte| *byte != 0) {
                return Err("invalid SPIR-V string padding");
            }
            bytes.extend_from_slice(&encoded[..nul]);
            let string = String::from_utf8(bytes).map_err(|_| "invalid SPIR-V string UTF-8")?;
            return Ok((string, index + 1));
        }
        bytes.extend_from_slice(&encoded);
    }
    Err("unterminated SPIR-V string")
}

fn parse_entry_point(raw: &RawInstruction<'_>) -> TypeResult<Instruction> {
    let words = raw.operands();
    let model = enum_operand(word(words, 0)?)?;
    let entry_point = id_operand(raw, word(words, 1)?)?;
    let string_words = words.get(2..).ok_or("missing SPIR-V entry-point name")?;
    let (name, consumed) = decode_string(string_words)?;
    let interface_start = 2_usize
        .checked_add(consumed)
        .ok_or("SPIR-V entry-point interface overflow")?;
    let interface = words
        .get(interface_start..)
        .ok_or("invalid SPIR-V entry-point interface")?;
    let mut operands = vec![
        Operand::ExecutionModel(model),
        entry_point,
        Operand::LiteralString(name),
    ];
    for id in interface {
        operands.push(id_operand(raw, *id)?);
    }
    Ok(raw.instruction(operands))
}

fn parse_decoration_operands(
    decoration: spirv::Decoration,
    words: &[u32],
) -> TypeResult<Vec<Operand>> {
    match decoration {
        spirv::Decoration::BuiltIn => {
            exact_words(words, 1)?;
            Ok(vec![Operand::BuiltIn(enum_operand(word(words, 0)?)?)])
        }
        spirv::Decoration::DescriptorSet
        | spirv::Decoration::Binding
        | spirv::Decoration::Location
        | spirv::Decoration::Component
        | spirv::Decoration::Offset
        | spirv::Decoration::MatrixStride
        | spirv::Decoration::ArrayStride => {
            exact_words(words, 1)?;
            Ok(vec![Operand::LiteralBit32(word(words, 0)?)])
        }
        spirv::Decoration::Block
        | spirv::Decoration::BufferBlock
        | spirv::Decoration::ColMajor
        | spirv::Decoration::RowMajor => {
            exact_words(words, 0)?;
            Ok(Vec::new())
        }
        // Decorations irrelevant to the canonical contract remain opaque. Their
        // words stay inside this instruction and are never interpreted as IDs.
        _ => Ok(words
            .iter()
            .map(|word| Operand::LiteralBit32(*word))
            .collect()),
    }
}

fn parse_annotation(raw: &RawInstruction<'_>) -> TypeResult<Instruction> {
    let words = raw.operands();
    match raw.opcode {
        spirv::Op::Decorate => {
            let target = id_operand(raw, word(words, 0)?)?;
            let decoration = enum_operand(word(words, 1)?)?;
            let mut operands = vec![target, Operand::Decoration(decoration)];
            operands.extend(parse_decoration_operands(
                decoration,
                words.get(2..).ok_or("missing SPIR-V decoration operands")?,
            )?);
            Ok(raw.instruction(operands))
        }
        spirv::Op::MemberDecorate => {
            let target = id_operand(raw, word(words, 0)?)?;
            let member = word(words, 1)?;
            let decoration = enum_operand(word(words, 2)?)?;
            let mut operands = vec![
                target,
                Operand::LiteralBit32(member),
                Operand::Decoration(decoration),
            ];
            operands.extend(parse_decoration_operands(
                decoration,
                words
                    .get(3..)
                    .ok_or("missing SPIR-V member-decoration operands")?,
            )?);
            Ok(raw.instruction(operands))
        }
        spirv::Op::DecorationGroup => {
            exact_words(words, 0)?;
            Ok(raw.instruction(Vec::new()))
        }
        spirv::Op::GroupDecorate => {
            let group = id_operand(raw, word(words, 0)?)?;
            let mut operands = vec![group];
            for id in words.get(1..).ok_or("missing SPIR-V group targets")? {
                operands.push(id_operand(raw, *id)?);
            }
            Ok(raw.instruction(operands))
        }
        spirv::Op::GroupMemberDecorate => {
            let group = id_operand(raw, word(words, 0)?)?;
            let targets = words
                .get(1..)
                .ok_or("missing SPIR-V group-member targets")?;
            if !targets.len().is_multiple_of(2) {
                return Err("odd SPIR-V group-member target count");
            }
            let mut operands = vec![group];
            for pair in targets.as_chunks::<2>().0 {
                operands.push(id_operand(raw, word(pair, 0)?)?);
                operands.push(Operand::LiteralBit32(word(pair, 1)?));
            }
            Ok(raw.instruction(operands))
        }
        _ => Err("unsupported SPIR-V annotation"),
    }
}

fn parse_variable(raw: &RawInstruction<'_>) -> TypeResult<Instruction> {
    let words = raw.operands();
    if !(1..=2).contains(&words.len()) {
        return Err("incorrect SPIR-V variable operand count");
    }
    let mut operands = vec![Operand::StorageClass(enum_operand(word(words, 0)?)?)];
    if words.len() == 2 {
        operands.push(id_operand(raw, word(words, 1)?)?);
    }
    Ok(raw.instruction(operands))
}

fn parse_constant(raw: &RawInstruction<'_>) -> TypeResult<Instruction> {
    let words = raw.operands();
    let literal = match words.len() {
        1 => Operand::LiteralBit32(word(words, 0)?),
        2 => {
            let low = u64::from(word(words, 0)?);
            let high = u64::from(word(words, 1)?);
            Operand::LiteralBit64(low | (high << 32))
        }
        _ => return Err("incorrect SPIR-V scalar constant operand count"),
    };
    Ok(raw.instruction(vec![literal]))
}

fn parse_type(raw: &RawInstruction<'_>) -> TypeResult<Instruction> {
    let words = raw.operands();
    let operands = match raw.opcode {
        spirv::Op::TypeBool | spirv::Op::TypeSampler => {
            exact_words(words, 0)?;
            Vec::new()
        }
        spirv::Op::TypeInt => {
            exact_words(words, 2)?;
            vec![
                Operand::LiteralBit32(word(words, 0)?),
                Operand::LiteralBit32(word(words, 1)?),
            ]
        }
        spirv::Op::TypeFloat => {
            if !(1..=2).contains(&words.len()) {
                return Err("incorrect SPIR-V float operand count");
            }
            let mut operands = vec![Operand::LiteralBit32(word(words, 0)?)];
            if words.len() == 2 {
                operands.push(Operand::FPEncoding(enum_operand(word(words, 1)?)?));
            }
            operands
        }
        spirv::Op::TypeVector | spirv::Op::TypeMatrix => {
            exact_words(words, 2)?;
            vec![
                id_operand(raw, word(words, 0)?)?,
                Operand::LiteralBit32(word(words, 1)?),
            ]
        }
        spirv::Op::TypeImage => {
            if !(7..=8).contains(&words.len()) {
                return Err("incorrect SPIR-V image operand count");
            }
            let mut operands = vec![
                id_operand(raw, word(words, 0)?)?,
                Operand::Dim(enum_operand(word(words, 1)?)?),
                Operand::LiteralBit32(word(words, 2)?),
                Operand::LiteralBit32(word(words, 3)?),
                Operand::LiteralBit32(word(words, 4)?),
                Operand::LiteralBit32(word(words, 5)?),
                Operand::ImageFormat(enum_operand(word(words, 6)?)?),
            ];
            if words.len() == 8 {
                operands.push(Operand::AccessQualifier(enum_operand(word(words, 7)?)?));
            }
            operands
        }
        spirv::Op::TypeSampledImage | spirv::Op::TypeRuntimeArray => {
            exact_words(words, 1)?;
            vec![id_operand(raw, word(words, 0)?)?]
        }
        spirv::Op::TypeArray | spirv::Op::TypePointer => {
            exact_words(words, 2)?;
            if raw.opcode == spirv::Op::TypeArray {
                vec![
                    id_operand(raw, word(words, 0)?)?,
                    id_operand(raw, word(words, 1)?)?,
                ]
            } else {
                vec![
                    Operand::StorageClass(enum_operand(word(words, 0)?)?),
                    id_operand(raw, word(words, 1)?)?,
                ]
            }
        }
        spirv::Op::TypeStruct => words
            .iter()
            .map(|id| id_operand(raw, *id))
            .collect::<TypeResult<Vec<_>>>()?,
        _ => return Err("unsupported SPIR-V type instruction"),
    };
    Ok(raw.instruction(operands))
}

fn is_reflection_type(opcode: spirv::Op) -> bool {
    matches!(
        opcode,
        spirv::Op::TypeBool
            | spirv::Op::TypeInt
            | spirv::Op::TypeFloat
            | spirv::Op::TypeVector
            | spirv::Op::TypeMatrix
            | spirv::Op::TypeImage
            | spirv::Op::TypeSampler
            | spirv::Op::TypeSampledImage
            | spirv::Op::TypeArray
            | spirv::Op::TypeRuntimeArray
            | spirv::Op::TypeStruct
            | spirv::Op::TypePointer
    )
}

fn can_skip_global(opcode: spirv::Op) -> bool {
    matches!(
        opcode,
        spirv::Op::Capability
            | spirv::Op::Extension
            | spirv::Op::ExtInstImport
            | spirv::Op::MemoryModel
            | spirv::Op::ExecutionMode
            | spirv::Op::ExecutionModeId
            | spirv::Op::String
            | spirv::Op::SourceExtension
            | spirv::Op::Source
            | spirv::Op::SourceContinued
            | spirv::Op::Name
            | spirv::Op::MemberName
            | spirv::Op::ModuleProcessed
            | spirv::Op::Undef
    ) || grammar::reflect::is_location_debug(opcode)
        || opcode.is_annotation()
        || opcode.is_type()
        || opcode.is_constant()
}

pub(crate) fn read_module(code: &[u32]) -> TypeResult<DrModule> {
    let header = code.get(..HEADER_WORDS).ok_or("invalid SPIR-V code size")?;
    if header[0] != SPIRV_MAGIC {
        return Err("invalid SPIR-V magic number");
    }
    let major = (header[1] >> 16) & 0xff;
    let minor = (header[1] >> 8) & 0xff;
    if major != 1 || minor > 6 {
        return Err("unsupported SPIR-V version");
    }
    let bound = header[3];
    if bound == 0 {
        return Err("invalid SPIR-V id bound");
    }

    let mut module = DrModule::new();
    module.header = Some(ModuleHeader {
        magic_number: header[0],
        version: header[1],
        generator: header[2],
        bound,
        reserved_word: header[4],
    });
    let mut seen_ids = HashSet::new();
    let mut offset = HEADER_WORDS;
    let mut in_function = false;
    while offset < code.len() {
        let (raw, next) = next_instruction(code, offset, bound, &mut seen_ids)?;
        offset = next;
        match raw.opcode {
            spirv::Op::SpecConstantOp => {
                return Err("unsupported SPIR-V spec-constant operation");
            }
            spirv::Op::TypeStructContinuedINTEL => {
                return Err("unsupported SPIR-V struct continuation");
            }
            spirv::Op::Function => {
                if in_function {
                    return Err("nested SPIR-V function");
                }
                in_function = true;
                continue;
            }
            spirv::Op::FunctionEnd => {
                if !in_function {
                    return Err("SPIR-V function end outside a function");
                }
                in_function = false;
                continue;
            }
            _ => {}
        }
        if in_function {
            continue;
        }

        match raw.opcode {
            spirv::Op::EntryPoint => module.entry_points.push(parse_entry_point(&raw)?),
            spirv::Op::Decorate
            | spirv::Op::MemberDecorate
            | spirv::Op::DecorationGroup
            | spirv::Op::GroupDecorate
            | spirv::Op::GroupMemberDecorate => {
                module.annotations.push(parse_annotation(&raw)?);
            }
            spirv::Op::Variable => module.types_global_values.push(parse_variable(&raw)?),
            spirv::Op::Constant | spirv::Op::SpecConstant => {
                module.types_global_values.push(parse_constant(&raw)?);
            }
            opcode if is_reflection_type(opcode) => {
                module.types_global_values.push(parse_type(&raw)?);
            }
            opcode if can_skip_global(opcode) => {}
            _ => return Err("unsupported global SPIR-V instruction"),
        }
    }
    if in_function {
        return Err("unclosed SPIR-V function");
    }
    Ok(module)
}
