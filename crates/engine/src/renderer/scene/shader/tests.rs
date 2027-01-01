use std::ffi::CString;

use ash::vk;
use rspirv::binary::Assemble;
use rspirv::dr::{Instruction, Loader, Module as DrModule, Operand};
use rspirv::spirv;
use shaderc::ShaderKind;

use super::reflection::{ImageTraits, SampledScalar};
use super::{
    ReflectionModule, ShaderLayout, is_canonical_sampled_image, validate_shader,
    validate_vertex_input_list,
};
use crate::error::{RenderError, Result};
use crate::scene::{ShaderInterface, ShaderSource, ShaderStage};

const VERTEX: &str = r#"#version 450

layout(binding = 0) uniform CameraUniform {
    mat4 view;
    mat4 proj;
} camera;

layout(push_constant) uniform ModelPushConstants {
    mat4 model;
} push;

layout(location = 0) in vec3 inPosition;
layout(location = 1) in vec3 inColor;
layout(location = 2) in vec2 inTexCoord;

layout(location = 0) out vec3 fragColor;
layout(location = 1) out vec2 fragTexCoord;

void main() {
    gl_Position = camera.proj * camera.view * push.model * vec4(inPosition, 1);
    fragColor = inColor;
    fragTexCoord = inTexCoord;
}
"#;

const FRAGMENT: &str = r#"#version 450

layout(location = 0) in vec3 fragColor;
layout(location = 1) in vec2 fragTexCoord;

layout(binding = 1) uniform sampler2D texSampler;

layout(push_constant) uniform MaterialPushConstants {
    layout(offset = 64) vec4 baseColor;
} material;

layout(location = 0) out vec4 outColor;

void main() {
    outColor = texture(texSampler, fragTexCoord);
}
"#;

const LIGHTMAPPED_VERTEX: &str = r#"#version 450

layout(binding = 0) uniform CameraUniform {
    mat4 view;
    mat4 proj;
} camera;

layout(push_constant) uniform ModelPushConstants {
    mat4 model;
} push;

layout(location = 0) in vec3 inPosition;
layout(location = 1) in vec3 inColor;
layout(location = 2) in vec2 inTexCoord;
layout(location = 3) in vec2 inLightmapCoord;

layout(location = 0) out vec3 fragColor;
layout(location = 1) out vec2 fragTexCoord;
layout(location = 2) out vec2 fragLightmapCoord;

void main() {
    gl_Position = camera.proj * camera.view * push.model * vec4(inPosition, 1);
    fragColor = inColor;
    fragTexCoord = inTexCoord;
    fragLightmapCoord = inLightmapCoord;
}
"#;

const LIGHTMAPPED_FRAGMENT: &str = r#"#version 450

layout(location = 0) in vec3 fragColor;
layout(location = 1) in vec2 fragTexCoord;
layout(location = 2) in vec2 fragLightmapCoord;

layout(binding = 1) uniform sampler2D texSampler;
layout(binding = 2) uniform sampler2D lightmapSampler;

layout(push_constant) uniform MaterialPushConstants {
    layout(offset = 64) vec4 baseColor;
} material;

layout(location = 0) out vec4 outColor;

void main() {
    vec3 base = texture(texSampler, fragTexCoord).rgb * material.baseColor.rgb;
    vec3 light = texture(lightmapSampler, fragLightmapCoord).rgb;
    outColor = vec4(base * light, 1.0);
}
"#;

fn compile_source_with_options(
    source: &str,
    kind: ShaderKind,
    options: Option<&shaderc::CompileOptions>,
) -> (Vec<u32>, ShaderSource) {
    let compiler = shaderc::Compiler::new().unwrap();
    let binary = compiler
        .compile_into_spirv(source, kind, "fixture.glsl", "main", options)
        .unwrap();
    let words = binary.as_binary().to_vec();
    let code = binary.as_binary_u8().to_vec();
    (words, ShaderSource::new(code, "main"))
}

fn compile_fixture(
    source: &str,
    kind: ShaderKind,
    stage: ShaderStage,
) -> (ReflectionModule, ShaderSource) {
    let (words, source) = compile_source_with_options(source, kind, None);
    let module = ReflectionModule::new(&words, stage).unwrap();
    (module, source)
}

fn parse_valid_module(code: &[u32]) -> DrModule {
    // The general parser is used only on known-valid compiler output in tests.
    // Production input goes through the bounded reader instead.
    let mut loader = Loader::new();
    rspirv::binary::parse_words(code, &mut loader).unwrap();
    loader.module()
}

fn source_from_words(words: &[u32]) -> ShaderSource {
    let code = words.iter().flat_map(|word| word.to_le_bytes()).collect();
    ShaderSource::new(code, "main")
}

fn validate_dr_module(module: &DrModule, stage: ShaderStage) -> Result<()> {
    let words = module.assemble();
    let source = source_from_words(&words);
    let module = ReflectionModule::new(&words, stage)?;
    validate_shader(&module, &source, stage, &textured_layout()).map(|_| ())
}

fn allocate_id(module: &mut DrModule) -> u32 {
    let header = module.header.as_mut().unwrap();
    let id = header.bound;
    header.bound = id.checked_add(1).unwrap();
    id
}

fn decoration_target(module: &DrModule, decoration: spirv::Decoration, value: u32) -> u32 {
    module
        .annotations
        .iter()
        .find_map(|instruction| {
            if instruction.class.opcode != spirv::Op::Decorate
                || instruction.operands.get(1) != Some(&Operand::Decoration(decoration))
                || instruction.operands.get(2) != Some(&Operand::LiteralBit32(value))
            {
                return None;
            }
            match instruction.operands.first() {
                Some(Operand::IdRef(id)) => Some(*id),
                _ => None,
            }
        })
        .unwrap()
}

fn binding_target(module: &DrModule, binding: u32) -> u32 {
    decoration_target(module, spirv::Decoration::Binding, binding)
}

fn location_target(module: &DrModule, location: u32) -> u32 {
    decoration_target(module, spirv::Decoration::Location, location)
}

fn variable_pointee(module: &DrModule, variable_id: u32) -> u32 {
    let variable = module
        .types_global_values
        .iter()
        .find(|instruction| instruction.result_id == Some(variable_id))
        .unwrap();
    let pointer = module
        .types_global_values
        .iter()
        .find(|instruction| instruction.result_id == variable.result_type)
        .unwrap();
    match pointer.operands.get(1) {
        Some(Operand::IdRef(id)) => *id,
        _ => panic!("invalid test pointer"),
    }
}

fn push_constant_target(module: &DrModule) -> u32 {
    module
        .types_global_values
        .iter()
        .find(|instruction| {
            instruction.class.opcode == spirv::Op::Variable
                && matches!(
                    instruction.operands.first(),
                    Some(Operand::StorageClass(spirv::StorageClass::PushConstant))
                )
        })
        .unwrap()
        .result_id
        .unwrap()
}

fn clone_variable_with_fresh_id(module: &mut DrModule, source: u32) -> u32 {
    let mut variable = module
        .types_global_values
        .iter()
        .find(|instruction| instruction.result_id == Some(source))
        .unwrap()
        .clone();
    let id = allocate_id(module);
    variable.result_id = Some(id);
    module.types_global_values.push(variable);
    id
}

fn clone_direct_decorations(module: &mut DrModule, source: u32, target: u32) {
    let decorations: Vec<_> = module
        .annotations
        .iter()
        .filter(|instruction| {
            instruction.class.opcode == spirv::Op::Decorate
                && instruction.operands.first() == Some(&Operand::IdRef(source))
        })
        .cloned()
        .collect();
    for mut instruction in decorations {
        instruction.operands[0] = Operand::IdRef(target);
        module.annotations.push(instruction);
    }
}

fn group_direct_decorations(module: &mut DrModule, target: u32) {
    let group = allocate_id(module);
    let mut retained = Vec::new();
    let mut grouped = Vec::new();
    for instruction in std::mem::take(&mut module.annotations) {
        let matches = instruction.class.opcode == spirv::Op::Decorate
            && matches!(instruction.operands.first(), Some(Operand::IdRef(id)) if *id == target);
        if matches {
            let mut instruction = instruction;
            instruction.operands[0] = Operand::IdRef(group);
            grouped.push(instruction);
        } else {
            retained.push(instruction);
        }
    }
    assert!(!grouped.is_empty());
    retained.extend(grouped);
    retained.push(Instruction::new(
        spirv::Op::DecorationGroup,
        None,
        Some(group),
        Vec::new(),
    ));
    retained.push(Instruction::new(
        spirv::Op::GroupDecorate,
        None,
        None,
        vec![Operand::IdRef(group), Operand::IdRef(target)],
    ));
    module.annotations = retained;
}

fn group_member_decorations(module: &mut DrModule, struct_id: u32, member: u32) {
    let group = allocate_id(module);
    let mut retained = Vec::new();
    let mut grouped = Vec::new();
    for instruction in std::mem::take(&mut module.annotations) {
        let matches = instruction.class.opcode == spirv::Op::MemberDecorate
            && instruction.operands.first() == Some(&Operand::IdRef(struct_id))
            && instruction.operands.get(1) == Some(&Operand::LiteralBit32(member));
        if matches {
            let mut operands = vec![Operand::IdRef(group)];
            operands.extend(instruction.operands.iter().skip(2).cloned());
            grouped.push(Instruction::new(spirv::Op::Decorate, None, None, operands));
        } else {
            retained.push(instruction);
        }
    }
    assert!(!grouped.is_empty());
    retained.extend(grouped);
    retained.push(Instruction::new(
        spirv::Op::DecorationGroup,
        None,
        Some(group),
        Vec::new(),
    ));
    retained.push(Instruction::new(
        spirv::Op::GroupMemberDecorate,
        None,
        None,
        vec![
            Operand::IdRef(group),
            Operand::IdRef(struct_id),
            Operand::LiteralBit32(member),
        ],
    ));
    module.annotations = retained;
}

fn uncall_main_helpers(module: &mut DrModule) {
    let main_id = match &module.entry_points[0].operands[1] {
        Operand::IdRef(id) => *id,
        _ => panic!("invalid test entry point"),
    };
    let vector_type = module
        .types_global_values
        .iter()
        .find(|instruction| {
            instruction.class.opcode == spirv::Op::TypeVector
                && instruction.operands.get(1) == Some(&Operand::LiteralBit32(4))
        })
        .unwrap()
        .result_id
        .unwrap();
    let null = allocate_id(module);
    let insertion = module
        .types_global_values
        .iter()
        .position(|instruction| instruction.class.opcode == spirv::Op::Variable)
        .unwrap();
    module.types_global_values.insert(
        insertion,
        Instruction::new(
            spirv::Op::ConstantNull,
            Some(vector_type),
            Some(null),
            Vec::new(),
        ),
    );

    let function_count = module.functions.len();
    let main = module
        .functions
        .iter_mut()
        .find(|function| {
            function
                .def
                .as_ref()
                .and_then(|instruction| instruction.result_id)
                == Some(main_id)
        })
        .unwrap();
    let mut replaced_calls = 0;
    for block in &mut main.blocks {
        for instruction in &mut block.instructions {
            if instruction.class.opcode == spirv::Op::FunctionCall {
                *instruction = Instruction::new(
                    spirv::Op::CopyObject,
                    instruction.result_type,
                    instruction.result_id,
                    vec![Operand::IdRef(null)],
                );
                replaced_calls += 1;
            }
        }
    }
    assert!(replaced_calls > 0);
    assert!(function_count > 1, "test helper function was stripped");
    assert!(module.functions.iter().all(|function| {
        function.blocks.iter().all(|block| {
            block
                .instructions
                .iter()
                .all(|instruction| instruction.class.opcode != spirv::Op::FunctionCall)
        })
    }));
}

fn has_storage_buffer_variable(code: &[u32]) -> bool {
    let mut offset = 5;
    while offset < code.len() {
        let word_count = (code[offset] >> 16) as usize;
        assert!(word_count > 0 && offset + word_count <= code.len());
        let instruction = &code[offset..offset + word_count];
        if instruction[0] & 0xffff == spirv::Op::Variable as u32
            && instruction.len() >= 4
            && instruction[3] == spirv::StorageClass::StorageBuffer as u32
        {
            return true;
        }
        offset += word_count;
    }
    false
}

fn raw_instruction(opcode: spirv::Op, operands: &[u32]) -> Vec<u32> {
    let word_count = u32::try_from(operands.len() + 1).unwrap();
    let mut words = vec![(word_count << 16) | opcode as u32];
    words.extend_from_slice(operands);
    words
}

fn malformed_module(instruction: &[u32]) -> Vec<u32> {
    let mut code = vec![0x0723_0203, 0x0001_0000, 0, 16, 0];
    code.extend_from_slice(instruction);
    code
}

fn assert_reflection_error(code: &[u32], expected: &str) {
    match ReflectionModule::new(code, ShaderStage::Vertex) {
        Err(RenderError::ReflectVertexShader(error)) => {
            assert_eq!(error.to_string(), expected);
        }
        Err(error) => panic!("unexpected reflection error: {error}"),
        Ok(_) => panic!("accepted malformed SPIR-V: {expected}"),
    }
}

fn textured_layout() -> ShaderLayout {
    ShaderLayout::new(ShaderInterface::TexturedMaterial)
}

fn lightmapped_layout() -> ShaderLayout {
    ShaderLayout::new(ShaderInterface::LightmappedMaterial)
}

fn validate_fixture_using_layout(
    source: &str,
    kind: ShaderKind,
    stage: ShaderStage,
    layout: &ShaderLayout,
) -> Result<()> {
    let (module, source) = compile_fixture(source, kind, stage);
    validate_shader(&module, &source, stage, layout).map(|_| ())
}

fn validate_fixture_with_entry(
    source: &str,
    kind: ShaderKind,
    stage: ShaderStage,
    entry_point: &str,
) -> Result<()> {
    let (module, source) = compile_fixture(source, kind, stage);
    let source = ShaderSource::new(source.code, entry_point);
    validate_shader(&module, &source, stage, &textured_layout()).map(|_| ())
}

fn validate_fixture(source: &str, kind: ShaderKind, stage: ShaderStage) -> Result<()> {
    validate_fixture_with_entry(source, kind, stage, "main")
}

fn replaced(source: &str, from: &str, to: &str) -> String {
    let result = source.replace(from, to);
    assert_ne!(result, source, "fixture pattern not found: {from}");
    result
}

fn assert_vertex_unsupported(result: Result<()>) {
    assert!(
        matches!(&result, Err(RenderError::UnsupportedVertexShaderInterface)),
        "unexpected result: {result:?}"
    );
}

fn assert_fragment_unsupported(result: Result<()>) {
    assert!(
        matches!(
            &result,
            Err(RenderError::UnsupportedFragmentShaderInterface)
        ),
        "unexpected result: {result:?}"
    );
}

fn validate_fragment_words(code: &[u32], source: &ShaderSource) -> Result<()> {
    let module = ReflectionModule::new(code, ShaderStage::Fragment)?;
    validate_shader(&module, source, ShaderStage::Fragment, &textured_layout()).map(|_| ())
}

fn sampled_image_with_depth(depth: u32) -> ImageTraits {
    ImageTraits {
        dim: spirv::Dim::Dim2D,
        depth,
        arrayed: 0,
        ms: 0,
        sampled: 1,
        image_format: spirv::ImageFormat::Unknown,
        sampled_scalar: Some(SampledScalar::Float(32)),
    }
}

#[test]
fn sampled_image_depth_accepts_only_colour_and_unknown() {
    for depth in [0, 2] {
        assert!(
            is_canonical_sampled_image(&sampled_image_with_depth(depth)),
            "rejected colour/unknown value {depth}"
        );
    }
    for depth in [1, 3, u32::MAX] {
        assert!(
            !is_canonical_sampled_image(&sampled_image_with_depth(depth)),
            "accepted depth/reserved value {depth}"
        );
    }
}

#[test]
fn rejects_a_reserved_image_depth_in_the_module() {
    let (words, _) = compile_source_with_options(FRAGMENT, ShaderKind::Fragment, None);
    let mut module = parse_valid_module(&words);
    let image = module
        .types_global_values
        .iter_mut()
        .find(|instruction| instruction.class.opcode == spirv::Op::TypeImage)
        .unwrap();
    image.operands[2] = Operand::LiteralBit32(3);
    assert_fragment_unsupported(validate_dr_module(&module, ShaderStage::Fragment));
}

#[test]
fn accepts_canonical_shader_interfaces() {
    assert!(validate_fixture(VERTEX, ShaderKind::Vertex, ShaderStage::Vertex).is_ok());
    assert!(validate_fixture(FRAGMENT, ShaderKind::Fragment, ShaderStage::Fragment).is_ok());

    let built_in_input = replaced(
        VERTEX,
        "fragColor = inColor;",
        "fragColor = inColor + vec3(float(gl_VertexIndex));",
    );
    assert!(validate_fixture(&built_in_input, ShaderKind::Vertex, ShaderStage::Vertex).is_ok());
}

#[test]
fn lightmapped_layout_has_canonical_vertex_and_descriptor_bindings() {
    let textured = textured_layout();
    assert_eq!(textured.vertex_bindings.len(), 1);
    assert_eq!(textured.vertex_attributes.len(), 3);
    assert_eq!(textured.descriptor_bindings.len(), 2);

    let layout = lightmapped_layout();
    assert_eq!(layout.vertex_bindings.len(), 2);
    assert_eq!(layout.vertex_bindings[0].binding, 0);
    assert_eq!(layout.vertex_bindings[0].stride, 32);
    assert_eq!(layout.vertex_bindings[1].binding, 1);
    assert_eq!(layout.vertex_bindings[1].stride, 8);
    assert_eq!(layout.vertex_attributes.len(), 4);

    let uv1 = layout
        .vertex_attributes
        .iter()
        .find(|attribute| attribute.location == 3)
        .unwrap();
    assert_eq!(uv1.binding, 1);
    assert_eq!(uv1.format, vk::Format::R32G32_SFLOAT);
    assert_eq!(uv1.offset, 0);

    assert_eq!(layout.descriptor_bindings.len(), 3);
    let lightmap = layout
        .descriptor_bindings
        .iter()
        .find(|binding| binding.binding == 2)
        .unwrap();
    assert_eq!(
        lightmap.descriptor_type,
        vk::DescriptorType::COMBINED_IMAGE_SAMPLER
    );
    assert_eq!(lightmap.stage_flags, vk::ShaderStageFlags::FRAGMENT);
}

#[test]
fn accepts_canonical_lightmapped_shader_interfaces() {
    assert!(
        validate_fixture_using_layout(
            LIGHTMAPPED_VERTEX,
            ShaderKind::Vertex,
            ShaderStage::Vertex,
            &lightmapped_layout(),
        )
        .is_ok()
    );
    let fragment_result = validate_fixture_using_layout(
        LIGHTMAPPED_FRAGMENT,
        ShaderKind::Fragment,
        ShaderStage::Fragment,
        &lightmapped_layout(),
    );
    assert!(fragment_result.is_ok(), "{fragment_result:?}");
}

#[test]
fn lightmapped_layout_rejects_missing_uv1_and_lightmap() {
    let missing_uv1 = replaced(
        LIGHTMAPPED_VERTEX,
        "layout(location = 3) in vec2 inLightmapCoord;\n",
        "",
    );
    let missing_uv1 = replaced(
        &missing_uv1,
        "fragLightmapCoord = inLightmapCoord;",
        "fragLightmapCoord = fragTexCoord;",
    );
    assert_vertex_unsupported(validate_fixture_using_layout(
        &missing_uv1,
        ShaderKind::Vertex,
        ShaderStage::Vertex,
        &lightmapped_layout(),
    ));

    let missing_lightmap = replaced(
        LIGHTMAPPED_FRAGMENT,
        "layout(binding = 2) uniform sampler2D lightmapSampler;\n",
        "",
    );
    let missing_lightmap = replaced(
        &missing_lightmap,
        "vec3 light = texture(lightmapSampler, fragLightmapCoord).rgb;",
        "vec3 light = vec3(1.0);",
    );
    assert_fragment_unsupported(validate_fixture_using_layout(
        &missing_lightmap,
        ShaderKind::Fragment,
        ShaderStage::Fragment,
        &lightmapped_layout(),
    ));
}

#[test]
fn textured_and_lightmapped_interfaces_are_not_interchangeable() {
    assert_vertex_unsupported(validate_fixture_using_layout(
        LIGHTMAPPED_VERTEX,
        ShaderKind::Vertex,
        ShaderStage::Vertex,
        &textured_layout(),
    ));
    assert_fragment_unsupported(validate_fixture_using_layout(
        LIGHTMAPPED_FRAGMENT,
        ShaderKind::Fragment,
        ShaderStage::Fragment,
        &textured_layout(),
    ));
    assert_vertex_unsupported(validate_fixture_using_layout(
        VERTEX,
        ShaderKind::Vertex,
        ShaderStage::Vertex,
        &lightmapped_layout(),
    ));
    assert_fragment_unsupported(validate_fixture_using_layout(
        FRAGMENT,
        ShaderKind::Fragment,
        ShaderStage::Fragment,
        &lightmapped_layout(),
    ));
}

#[test]
fn accepts_helper_only_and_unused_expected_descriptors() {
    let helper_only = replaced(
        FRAGMENT,
        "void main() {",
        "vec4 sampleBaseColor() {\n    return texture(texSampler, fragTexCoord);\n}\n\nvoid main() {",
    );
    let helper_only = replaced(
        &helper_only,
        "outColor = texture(texSampler, fragTexCoord);",
        "outColor = sampleBaseColor();",
    );

    let helper_parameter = replaced(
        FRAGMENT,
        "void main() {",
        "vec4 sampleBaseColor(sampler2D tex, vec2 uv) {\n    return texture(tex, uv);\n}\n\nvoid main() {",
    );
    let helper_parameter = replaced(
        &helper_parameter,
        "outColor = texture(texSampler, fragTexCoord);",
        "outColor = sampleBaseColor(texSampler, fragTexCoord);",
    );

    let unused_expected = replaced(
        FRAGMENT,
        "outColor = texture(texSampler, fragTexCoord);",
        "outColor = vec4(1.0);",
    );

    for (name, source) in [
        ("helper only", helper_only),
        ("helper parameter", helper_parameter),
        ("unused expected", unused_expected),
    ] {
        assert!(
            validate_fixture(&source, ShaderKind::Fragment, ShaderStage::Fragment).is_ok(),
            "rejected {name} expected descriptor"
        );
    }
}

#[test]
fn accepts_a_genuinely_uncalled_expected_helper() {
    let source = replaced(
        FRAGMENT,
        "void main() {",
        "vec4 sampleBaseColor() {\n    return texture(texSampler, fragTexCoord);\n}\n\nvoid main() {",
    );
    let source = replaced(
        &source,
        "outColor = texture(texSampler, fragTexCoord);",
        "outColor = sampleBaseColor();",
    );
    let (words, _) = compile_source_with_options(&source, ShaderKind::Fragment, None);
    let mut module = parse_valid_module(&words);
    uncall_main_helpers(&mut module);
    assert!(validate_dr_module(&module, ShaderStage::Fragment).is_ok());
}

#[test]
fn rejects_missing_expected_descriptors() {
    let fragment = replaced(
        FRAGMENT,
        "layout(binding = 1) uniform sampler2D texSampler;\n",
        "",
    );
    let fragment = replaced(
        &fragment,
        "outColor = texture(texSampler, fragTexCoord);",
        "outColor = vec4(1.0);",
    );
    assert_fragment_unsupported(validate_fixture(
        &fragment,
        ShaderKind::Fragment,
        ShaderStage::Fragment,
    ));

    let vertex = replaced(
        VERTEX,
        "layout(binding = 0) uniform CameraUniform {\n    mat4 view;\n    mat4 proj;\n} camera;\n\n",
        "",
    );
    let vertex = replaced(
        &vertex,
        "gl_Position = camera.proj * camera.view * push.model * vec4(inPosition, 1);",
        "gl_Position = push.model * vec4(inPosition, 1);",
    );
    assert_vertex_unsupported(validate_fixture(
        &vertex,
        ShaderKind::Vertex,
        ShaderStage::Vertex,
    ));
}

#[test]
fn rejects_an_unused_extra_descriptor() {
    let source = replaced(
        FRAGMENT,
        "layout(binding = 1) uniform sampler2D texSampler;",
        "layout(binding = 1) uniform sampler2D texSampler;\nlayout(binding = 2) uniform sampler2D extraSampler;",
    );
    assert_fragment_unsupported(validate_fixture(
        &source,
        ShaderKind::Fragment,
        ShaderStage::Fragment,
    ));
}

#[test]
fn rejects_a_helper_only_extra_descriptor() {
    let source = replaced(
        FRAGMENT,
        "layout(binding = 1) uniform sampler2D texSampler;",
        "layout(binding = 1) uniform sampler2D texSampler;\nlayout(binding = 2) uniform sampler2D extraSampler;",
    );
    let source = replaced(
        &source,
        "void main() {",
        "vec4 sampleExtra(sampler2D tex, vec2 uv) {\n    return texture(tex, uv);\n}\n\nvoid main() {",
    );
    let source = replaced(
        &source,
        "outColor = texture(texSampler, fragTexCoord);",
        "outColor = texture(texSampler, fragTexCoord) + sampleExtra(extraSampler, fragTexCoord);",
    );
    assert_fragment_unsupported(validate_fixture(
        &source,
        ShaderKind::Fragment,
        ShaderStage::Fragment,
    ));
}

#[test]
fn rejects_a_genuinely_uncalled_extra_helper() {
    let source = replaced(
        FRAGMENT,
        "layout(binding = 1) uniform sampler2D texSampler;",
        "layout(binding = 1) uniform sampler2D texSampler;\nlayout(binding = 2) uniform sampler2D extraSampler;",
    );
    let source = replaced(
        &source,
        "void main() {",
        "vec4 sampleExtra() {\n    return texture(extraSampler, fragTexCoord);\n}\n\nvoid main() {",
    );
    let source = replaced(
        &source,
        "outColor = texture(texSampler, fragTexCoord);",
        "outColor = texture(texSampler, fragTexCoord) + sampleExtra();",
    );
    let (words, _) = compile_source_with_options(&source, ShaderKind::Fragment, None);
    let mut module = parse_valid_module(&words);
    uncall_main_helpers(&mut module);
    assert_fragment_unsupported(validate_dr_module(&module, ShaderStage::Fragment));
}

#[test]
fn rejects_integer_samplers() {
    let unsigned = replaced(
        FRAGMENT,
        "uniform sampler2D texSampler",
        "uniform usampler2D texSampler",
    );
    let unsigned = replaced(
        &unsigned,
        "outColor = texture(texSampler, fragTexCoord);",
        "outColor = vec4(float(texture(texSampler, fragTexCoord).x));",
    );
    let signed = replaced(
        FRAGMENT,
        "uniform sampler2D texSampler",
        "uniform isampler2D texSampler",
    );
    let signed = replaced(
        &signed,
        "outColor = texture(texSampler, fragTexCoord);",
        "outColor = vec4(float(texture(texSampler, fragTexCoord).x));",
    );

    for (name, source) in [("unsigned", unsigned), ("signed", signed)] {
        assert!(
            matches!(
                validate_fixture(&source, ShaderKind::Fragment, ShaderStage::Fragment),
                Err(RenderError::UnsupportedFragmentShaderInterface)
            ),
            "accepted {name} integer sampler"
        );
    }
}

#[test]
fn rejects_multiple_fragment_push_constant_blocks_before_expansion() {
    let (words, _) = compile_source_with_options(FRAGMENT, ShaderKind::Fragment, None);
    let mut module = parse_valid_module(&words);
    let source = push_constant_target(&module);
    clone_variable_with_fresh_id(&mut module, source);
    let words = module.assemble();
    let module = ReflectionModule::new(&words, ShaderStage::Fragment).unwrap();
    assert_fragment_unsupported(
        module
            .push_constant_blocks(ShaderStage::Fragment)
            .map(|_| ()),
    );
}

#[test]
fn accepts_used_canonical_material_push_constants() {
    let source = replaced(
        FRAGMENT,
        "outColor = texture(texSampler, fragTexCoord);",
        "outColor = texture(texSampler, fragTexCoord) * material.baseColor;",
    );
    assert!(validate_fixture(&source, ShaderKind::Fragment, ShaderStage::Fragment).is_ok());
}

#[test]
fn rejects_noncanonical_material_push_constants() {
    let declaration = "layout(push_constant) uniform MaterialPushConstants {\n    layout(offset = 64) vec4 baseColor;\n} material;\n\n";
    let missing = replaced(FRAGMENT, declaration, "");
    let wrong_offset = replaced(
        FRAGMENT,
        "layout(offset = 64) vec4 baseColor;",
        "layout(offset = 0) vec4 baseColor;",
    );
    let wrong_type = replaced(FRAGMENT, "vec4 baseColor", "vec3 baseColor");

    for source in [missing, wrong_offset, wrong_type] {
        assert_fragment_unsupported(validate_fixture(
            &source,
            ShaderKind::Fragment,
            ShaderStage::Fragment,
        ));
    }
}

#[test]
fn rejects_noncanonical_model_push_constants() {
    let missing = replaced(
        VERTEX,
        "layout(push_constant) uniform ModelPushConstants {\n    mat4 model;\n} push;\n\n",
        "",
    );
    let missing = replaced(
        &missing,
        "gl_Position = camera.proj * camera.view * push.model * vec4(inPosition, 1);",
        "gl_Position = camera.proj * camera.view * vec4(inPosition, 1);",
    );

    let wrong_member = replaced(VERTEX, "    mat4 model;", "    vec4 model;");
    let wrong_member = replaced(
        &wrong_member,
        "gl_Position = camera.proj * camera.view * push.model * vec4(inPosition, 1);",
        "gl_Position = camera.proj * camera.view * vec4(inPosition + push.model.xyz, 1);",
    );

    let row_major = replaced(
        VERTEX,
        "    mat4 model;",
        "    layout(row_major) mat4 model;",
    );

    for source in [missing, wrong_member, row_major] {
        assert_vertex_unsupported(validate_fixture(
            &source,
            ShaderKind::Vertex,
            ShaderStage::Vertex,
        ));
    }
}

#[test]
fn rejects_multiple_push_constant_blocks_before_expansion() {
    let (words, _) = compile_source_with_options(VERTEX, ShaderKind::Vertex, None);
    let mut module = parse_valid_module(&words);
    let source = push_constant_target(&module);
    clone_variable_with_fresh_id(&mut module, source);
    let words = module.assemble();
    let module = ReflectionModule::new(&words, ShaderStage::Vertex).unwrap();
    assert_vertex_unsupported(module.push_constant_blocks(ShaderStage::Vertex).map(|_| ()));
}

#[test]
fn rejects_multiple_descriptor_variables_before_expansion() {
    let (words, _) = compile_source_with_options(VERTEX, ShaderKind::Vertex, None);
    let mut module = parse_valid_module(&words);
    let source = binding_target(&module, 0);
    let cloned = clone_variable_with_fresh_id(&mut module, source);
    clone_direct_decorations(&mut module, source, cloned);
    let words = module.assemble();
    let module = ReflectionModule::new(&words, ShaderStage::Vertex).unwrap();
    assert_vertex_unsupported(module.descriptor_bindings(ShaderStage::Vertex).map(|_| ()));
}

#[test]
fn rejects_excess_fragment_descriptors_before_expansion() {
    let (words, _) = compile_source_with_options(LIGHTMAPPED_FRAGMENT, ShaderKind::Fragment, None);
    let mut module = parse_valid_module(&words);
    let source = binding_target(&module, 2);
    let cloned = clone_variable_with_fresh_id(&mut module, source);
    clone_direct_decorations(&mut module, source, cloned);
    let words = module.assemble();
    let module = ReflectionModule::new(&words, ShaderStage::Fragment).unwrap();
    assert_fragment_unsupported(
        module
            .descriptor_bindings(ShaderStage::Fragment)
            .map(|_| ()),
    );
}

#[test]
fn rejects_wide_blocks_before_member_allocation() {
    let (words, _) = compile_source_with_options(VERTEX, ShaderKind::Vertex, None);
    let mut module = parse_valid_module(&words);
    let push_constant = push_constant_target(&module);
    let struct_id = variable_pointee(&module, push_constant);
    let struct_index = module
        .types_global_values
        .iter()
        .position(|instruction| instruction.result_id == Some(struct_id))
        .unwrap();
    let member = module.types_global_values[struct_index].operands[0].clone();
    module.types_global_values[struct_index]
        .operands
        .push(member.clone());
    module.types_global_values[struct_index]
        .operands
        .push(member);
    let words = module.assemble();
    let module = ReflectionModule::new(&words, ShaderStage::Vertex).unwrap();
    assert_vertex_unsupported(module.push_constant_blocks(ShaderStage::Vertex).map(|_| ()));
}

#[test]
fn accepts_an_unused_canonical_model_push_constant() {
    let source = replaced(
        VERTEX,
        "gl_Position = camera.proj * camera.view * push.model * vec4(inPosition, 1);",
        "gl_Position = camera.proj * camera.view * vec4(inPosition, 1);",
    );
    let (module, source) = compile_fixture(&source, ShaderKind::Vertex, ShaderStage::Vertex);
    assert_eq!(
        module
            .push_constant_blocks(ShaderStage::Vertex)
            .unwrap()
            .len(),
        1
    );
    assert!(validate_shader(&module, &source, ShaderStage::Vertex, &textured_layout()).is_ok());
}

#[test]
fn rejects_storage_buffer_descriptors() {
    let declaration = "layout(set = 0, binding = 2) buffer ExtraBuffer {\n    uint values[];\n} extra;\n\nlayout(location = 0) out vec4 outColor;";
    let unused = replaced(
        FRAGMENT,
        "layout(location = 0) out vec4 outColor;",
        declaration,
    );
    let used = replaced(
        &unused,
        "outColor = texture(texSampler, fragTexCoord);",
        "outColor = texture(texSampler, fragTexCoord) + vec4(float(extra.values[0]));",
    );

    let mut options = shaderc::CompileOptions::new().unwrap();
    options.set_target_spirv(shaderc::SpirvVersion::V1_5);
    for (name, source) in [("unused", unused), ("used", used)] {
        let (words, source) =
            compile_source_with_options(&source, ShaderKind::Fragment, Some(&options));
        assert!(
            has_storage_buffer_variable(&words),
            "{name} fixture did not contain a StorageBuffer variable"
        );
        assert_fragment_unsupported(validate_fragment_words(&words, &source));
    }
}

#[test]
fn accepts_canonical_spirv_1_0_through_1_6() {
    for version in [
        shaderc::SpirvVersion::V1_0,
        shaderc::SpirvVersion::V1_1,
        shaderc::SpirvVersion::V1_2,
        shaderc::SpirvVersion::V1_3,
        shaderc::SpirvVersion::V1_4,
        shaderc::SpirvVersion::V1_5,
        shaderc::SpirvVersion::V1_6,
    ] {
        let mut options = shaderc::CompileOptions::new().unwrap();
        options.set_target_spirv(version);
        for (source, kind, stage) in [
            (VERTEX, ShaderKind::Vertex, ShaderStage::Vertex),
            (FRAGMENT, ShaderKind::Fragment, ShaderStage::Fragment),
        ] {
            let (words, source) = compile_source_with_options(source, kind, Some(&options));
            assert_eq!(words[1], version as u32);
            let module = ReflectionModule::new(&words, stage).unwrap();
            assert!(
                validate_shader(&module, &source, stage, &textured_layout()).is_ok(),
                "rejected {version:?} {stage:?}"
            );
        }
    }
}

#[test]
fn accepts_a_group_decorated_expected_descriptor() {
    let (words, _) = compile_source_with_options(FRAGMENT, ShaderKind::Fragment, None);
    let mut module = parse_valid_module(&words);
    let sampler = binding_target(&module, 1);
    group_direct_decorations(&mut module, sampler);
    assert!(validate_dr_module(&module, ShaderStage::Fragment).is_ok());
}

#[test]
fn rejects_a_group_decorated_extra_descriptor() {
    let source = replaced(
        FRAGMENT,
        "layout(binding = 1) uniform sampler2D texSampler;",
        "layout(binding = 1) uniform sampler2D texSampler;\nlayout(binding = 2) uniform sampler2D extraSampler;",
    );
    let (words, _) = compile_source_with_options(&source, ShaderKind::Fragment, None);
    let mut module = parse_valid_module(&words);
    let extra = binding_target(&module, 2);
    group_direct_decorations(&mut module, extra);
    assert_fragment_unsupported(validate_dr_module(&module, ShaderStage::Fragment));
}

#[test]
fn accepts_a_group_decorated_ubo_layout() {
    let (words, _) = compile_source_with_options(VERTEX, ShaderKind::Vertex, None);
    let mut module = parse_valid_module(&words);
    let ubo = binding_target(&module, 0);
    let struct_id = variable_pointee(&module, ubo);
    group_direct_decorations(&mut module, struct_id);
    let member_count = module
        .types_global_values
        .iter()
        .find(|instruction| instruction.result_id == Some(struct_id))
        .unwrap()
        .operands
        .len();
    for member in 0..member_count {
        group_member_decorations(&mut module, struct_id, u32::try_from(member).unwrap());
    }
    assert!(validate_dr_module(&module, ShaderStage::Vertex).is_ok());
}

#[test]
fn rejects_a_continued_fourth_ubo_member() {
    let (words, _) = compile_source_with_options(VERTEX, ShaderKind::Vertex, None);
    let mut module = parse_valid_module(&words);
    let ubo = binding_target(&module, 0);
    let struct_id = variable_pointee(&module, ubo);
    let struct_index = module
        .types_global_values
        .iter()
        .position(|instruction| instruction.result_id == Some(struct_id))
        .unwrap();
    let matrix = match module.types_global_values[struct_index].operands.first() {
        Some(Operand::IdRef(id)) => *id,
        _ => panic!("invalid test struct"),
    };
    module.types_global_values.insert(
        struct_index + 1,
        Instruction::new(
            spirv::Op::TypeStructContinuedINTEL,
            None,
            None,
            vec![Operand::IdRef(matrix), Operand::IdRef(matrix)],
        ),
    );
    module.capabilities.push(Instruction::new(
        spirv::Op::Capability,
        None,
        None,
        vec![Operand::Capability(spirv::Capability::LongCompositesINTEL)],
    ));
    module.extensions.push(Instruction::new(
        spirv::Op::Extension,
        None,
        None,
        vec![Operand::LiteralString(
            "SPV_INTEL_long_composites".to_owned(),
        )],
    ));

    for member in [2_u32, 3] {
        for (decoration, value) in [
            (spirv::Decoration::Offset, Some(member * 64)),
            (spirv::Decoration::ColMajor, None),
            (spirv::Decoration::MatrixStride, Some(16)),
        ] {
            let mut operands = vec![
                Operand::IdRef(struct_id),
                Operand::LiteralBit32(member),
                Operand::Decoration(decoration),
            ];
            if let Some(value) = value {
                operands.push(Operand::LiteralBit32(value));
            }
            module.annotations.push(Instruction::new(
                spirv::Op::MemberDecorate,
                None,
                None,
                operands,
            ));
        }
    }

    assert_reflection_error(&module.assemble(), "unsupported SPIR-V struct continuation");
}

#[test]
fn rejects_missing_descriptor_decorations() {
    let (words, _) = compile_source_with_options(FRAGMENT, ShaderKind::Fragment, None);
    for removed in [
        Some(spirv::Decoration::DescriptorSet),
        Some(spirv::Decoration::Binding),
        None,
    ] {
        let mut module = parse_valid_module(&words);
        let sampler = binding_target(&module, 1);
        module.annotations.retain(|instruction| {
            if instruction.operands.first() != Some(&Operand::IdRef(sampler)) {
                return true;
            }
            match removed {
                Some(decoration) => {
                    instruction.operands.get(1) != Some(&Operand::Decoration(decoration))
                }
                None => false,
            }
        });
        assert_fragment_unsupported(validate_dr_module(&module, ShaderStage::Fragment));
    }
}

#[test]
fn rejects_spirv_shorter_than_a_header() {
    for word_count in 0..5 {
        let code = vec![0; word_count];
        assert!(
            matches!(
                ReflectionModule::new(&code, ShaderStage::Vertex),
                Err(RenderError::ReflectVertexShader(_))
            ),
            "accepted a {word_count}-word SPIR-V module"
        );
    }
}

#[test]
fn rejects_invalid_instruction_counts() {
    let header = [0x0723_0203, 0x0001_0000, 0, 10, 0];
    let mut zero_count = header.to_vec();
    zero_count.push(0);
    let mut truncated = header.to_vec();
    truncated.push((2 << 16) | spirv::Op::TypeFloat as u32);

    for (code, expected) in [
        (zero_count, "invalid zero-sized SPIR-V instruction"),
        (truncated, "truncated SPIR-V instruction"),
    ] {
        match ReflectionModule::new(&code, ShaderStage::Vertex) {
            Err(RenderError::ReflectVertexShader(error)) => {
                assert_eq!(error.to_string(), expected);
            }
            Err(error) => panic!("unexpected reflection error: {error}"),
            Ok(_) => panic!("accepted a malformed instruction stream"),
        }
    }
}

#[test]
fn rejects_operand_short_global_instructions() {
    for (instruction, expected) in [
        (
            raw_instruction(spirv::Op::Variable, &[1, 2]),
            "incorrect SPIR-V variable operand count",
        ),
        (
            raw_instruction(spirv::Op::Decorate, &[1, spirv::Decoration::Binding as u32]),
            "incorrect SPIR-V instruction operand count",
        ),
        (
            raw_instruction(spirv::Op::TypeFloat, &[1]),
            "incorrect SPIR-V float operand count",
        ),
    ] {
        assert_reflection_error(&malformed_module(&instruction), expected);
    }
}

#[test]
fn rejects_malformed_entry_point_strings() {
    for (encoded, expected) in [
        (0x4141_4141, "unterminated SPIR-V string"),
        (0x0000_00ff, "invalid SPIR-V string UTF-8"),
        (0x0001_0041, "invalid SPIR-V string padding"),
    ] {
        let instruction = raw_instruction(
            spirv::Op::EntryPoint,
            &[spirv::ExecutionModel::Vertex as u32, 1, encoded],
        );
        assert_reflection_error(&malformed_module(&instruction), expected);
    }

    let mut instruction = raw_instruction(
        spirv::Op::EntryPoint,
        &[spirv::ExecutionModel::Vertex as u32, 1, 0x0000_0041],
    );
    instruction[0] = (8 << 16) | spirv::Op::EntryPoint as u32;
    assert_reflection_error(
        &malformed_module(&instruction),
        "truncated SPIR-V instruction",
    );
}

#[test]
fn rejects_spec_constant_operations() {
    for operation in [spirv::Op::IAdd, spirv::Op::SpecConstantOp] {
        let instruction = raw_instruction(spirv::Op::SpecConstantOp, &[1, 2, operation as u32]);
        assert_reflection_error(
            &malformed_module(&instruction),
            "unsupported SPIR-V spec-constant operation",
        );
    }
}

#[test]
fn rejects_a_spec_constant_operation_inside_a_function() {
    let (words, _) = compile_source_with_options(VERTEX, ShaderKind::Vertex, None);
    let mut module = parse_valid_module(&words);
    let constant = module
        .types_global_values
        .iter()
        .find(|instruction| instruction.class.opcode == spirv::Op::Constant)
        .unwrap()
        .clone();
    let result_id = allocate_id(&mut module);
    let instruction = Instruction::new(
        spirv::Op::SpecConstantOp,
        constant.result_type,
        Some(result_id),
        vec![
            Operand::LiteralSpecConstantOpInteger(spirv::Op::FAdd),
            Operand::IdRef(constant.result_id.unwrap()),
            Operand::IdRef(constant.result_id.unwrap()),
        ],
    );
    module.functions[0].blocks[0]
        .instructions
        .insert(0, instruction);
    assert_reflection_error(
        &module.assemble(),
        "unsupported SPIR-V spec-constant operation",
    );
}

#[test]
fn rejects_noncanonical_vertex_inputs() {
    let wrong_width = replaced(
        VERTEX,
        "layout(location = 1) in vec3 inColor;",
        "layout(location = 1) in vec4 inColor;",
    );
    let wrong_width = replaced(
        &wrong_width,
        "fragColor = inColor;",
        "fragColor = inColor.rgb;",
    );

    let missing = replaced(VERTEX, "layout(location = 1) in vec3 inColor;\n", "");
    let missing = replaced(&missing, "fragColor = inColor;", "fragColor = vec3(1.0);");

    let wrong_scalar_width = replaced(
        VERTEX,
        "layout(location = 1) in vec3 inColor;",
        "layout(location = 1) in dvec3 inColor;",
    );
    let wrong_scalar_width = replaced(
        &wrong_scalar_width,
        "fragColor = inColor;",
        "fragColor = vec3(inColor);",
    );

    let wrong_location = replaced(
        VERTEX,
        "layout(location = 2) in vec2 inTexCoord;",
        "layout(location = 3) in vec2 inTexCoord;",
    );

    for source in [wrong_width, missing, wrong_scalar_width, wrong_location] {
        assert_vertex_unsupported(validate_fixture(
            &source,
            ShaderKind::Vertex,
            ShaderStage::Vertex,
        ));
    }
}

#[test]
fn rejects_an_extra_unlocated_vertex_input() {
    let (module, _) = compile_fixture(VERTEX, ShaderKind::Vertex, ShaderStage::Vertex);
    let entry_point = CString::new("main").unwrap();
    let mut inputs = module
        .input_variables(&entry_point, ShaderStage::Vertex)
        .unwrap();
    let mut unlocated = module
        .input_variables(&entry_point, ShaderStage::Vertex)
        .unwrap()
        .remove(0);
    unlocated.location = None;
    inputs.push(unlocated);

    let layout = textured_layout();
    assert_vertex_unsupported(validate_vertex_input_list(
        inputs,
        &layout.vertex_attributes,
    ));
}

#[test]
fn validates_input_components() {
    let (words, _) = compile_source_with_options(VERTEX, ShaderKind::Vertex, None);
    for (component, accepted) in [(0, true), (1, false)] {
        let mut module = parse_valid_module(&words);
        let input = location_target(&module, 2);
        module.annotations.push(Instruction::new(
            spirv::Op::Decorate,
            None,
            None,
            vec![
                Operand::IdRef(input),
                Operand::Decoration(spirv::Decoration::Component),
                Operand::LiteralBit32(component),
            ],
        ));
        let result = validate_dr_module(&module, ShaderStage::Vertex);
        assert_eq!(
            result.is_ok(),
            accepted,
            "unexpected result for component {component}: {result:?}"
        );
    }
}

#[test]
fn rejects_inputs_missing_from_the_entry_point_interface() {
    let (words, _) = compile_source_with_options(VERTEX, ShaderKind::Vertex, None);

    let mut extra_input = parse_valid_module(&words);
    let source = location_target(&extra_input, 2);
    let extra = allocate_id(&mut extra_input);
    let mut variable = extra_input
        .types_global_values
        .iter()
        .find(|instruction| instruction.result_id == Some(source))
        .unwrap()
        .clone();
    variable.result_id = Some(extra);
    extra_input.types_global_values.push(variable);
    extra_input.annotations.push(Instruction::new(
        spirv::Op::Decorate,
        None,
        None,
        vec![
            Operand::IdRef(extra),
            Operand::Decoration(spirv::Decoration::Location),
            Operand::LiteralBit32(3),
        ],
    ));
    assert_vertex_unsupported(validate_dr_module(&extra_input, ShaderStage::Vertex));

    let mut omitted_input = parse_valid_module(&words);
    let omitted = location_target(&omitted_input, 1);
    omitted_input.entry_points[0]
        .operands
        .retain(|operand| *operand != Operand::IdRef(omitted));
    assert_vertex_unsupported(validate_dr_module(&omitted_input, ShaderStage::Vertex));
}

#[test]
fn rejects_conflicting_block_decorations() {
    let (words, _) = compile_source_with_options(VERTEX, ShaderKind::Vertex, None);
    let mut module = parse_valid_module(&words);
    let ubo = binding_target(&module, 0);
    let struct_id = variable_pointee(&module, ubo);
    module.annotations.push(Instruction::new(
        spirv::Op::Decorate,
        None,
        None,
        vec![
            Operand::IdRef(struct_id),
            Operand::Decoration(spirv::Decoration::BufferBlock),
        ],
    ));

    match validate_dr_module(&module, ShaderStage::Vertex) {
        Err(RenderError::ReflectVertexShader(error)) => {
            assert_eq!(error.to_string(), "conflicting SPIR-V block decorations");
        }
        result => panic!("unexpected result for conflicting block decorations: {result:?}"),
    }
}

#[test]
fn rejects_noncanonical_vertex_descriptors() {
    let wrong_binding = replaced(
        VERTEX,
        "layout(binding = 0) uniform CameraUniform {",
        "layout(binding = 1) uniform CameraUniform {",
    );

    let wrong_member = replaced(VERTEX, "mat4 proj;", "vec4 proj;");
    let wrong_member = replaced(
        &wrong_member,
        "gl_Position = camera.proj * camera.view * push.model * vec4(inPosition, 1);",
        "gl_Position = camera.view * push.model * vec4(inPosition, 1);",
    );

    let row_major = replaced(VERTEX, "mat4 proj;", "layout(row_major) mat4 proj;");

    for source in [wrong_binding, wrong_member, row_major] {
        assert_vertex_unsupported(validate_fixture(
            &source,
            ShaderKind::Vertex,
            ShaderStage::Vertex,
        ));
    }
}

#[test]
fn rejects_noncanonical_fragment_descriptors() {
    let wrong_binding = replaced(
        FRAGMENT,
        "layout(binding = 1) uniform sampler2D texSampler;",
        "layout(binding = 0) uniform sampler2D texSampler;",
    );

    let wrong_dimension = replaced(
        FRAGMENT,
        "layout(binding = 1) uniform sampler2D texSampler;",
        "layout(binding = 1) uniform sampler3D texSampler;",
    );
    let wrong_dimension = replaced(
        &wrong_dimension,
        "texture(texSampler, fragTexCoord)",
        "texture(texSampler, vec3(fragTexCoord, 0.0))",
    );

    let extra_descriptor = replaced(
        FRAGMENT,
        "layout(binding = 1) uniform sampler2D texSampler;",
        "layout(binding = 1) uniform sampler2D texSampler;\nlayout(binding = 2) uniform sampler2D extraSampler;",
    );
    let extra_descriptor = replaced(
        &extra_descriptor,
        "outColor = texture(texSampler, fragTexCoord);",
        "outColor = texture(texSampler, fragTexCoord) + texture(extraSampler, fragTexCoord);",
    );

    let array_descriptor = replaced(
        FRAGMENT,
        "layout(binding = 1) uniform sampler2D texSampler;",
        "layout(binding = 1) uniform sampler2D texSampler[1];",
    );
    let array_descriptor = replaced(
        &array_descriptor,
        "texture(texSampler, fragTexCoord)",
        "texture(texSampler[0], fragTexCoord)",
    );

    let array_image = replaced(
        FRAGMENT,
        "layout(binding = 1) uniform sampler2D texSampler;",
        "layout(binding = 1) uniform sampler2DArray texSampler;",
    );
    let array_image = replaced(
        &array_image,
        "texture(texSampler, fragTexCoord)",
        "texture(texSampler, vec3(fragTexCoord, 0.0))",
    );

    for source in [
        wrong_binding,
        wrong_dimension,
        extra_descriptor,
        array_descriptor,
        array_image,
    ] {
        assert_fragment_unsupported(validate_fixture(
            &source,
            ShaderKind::Fragment,
            ShaderStage::Fragment,
        ));
    }
}

#[test]
fn rejects_an_unknown_entry_point() {
    let result =
        validate_fixture_with_entry(VERTEX, ShaderKind::Vertex, ShaderStage::Vertex, "other");
    assert!(matches!(
        result,
        Err(RenderError::VertexShaderEntryPointNotFound { requested }) if requested == "other"
    ));
}

#[test]
fn rejects_the_wrong_shader_stage() {
    assert_fragment_unsupported(validate_fixture(
        VERTEX,
        ShaderKind::Vertex,
        ShaderStage::Fragment,
    ));
}
