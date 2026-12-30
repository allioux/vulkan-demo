use std::ffi::CString;

use shaderc::ShaderKind;

use super::{ReflectionModule, ShaderLayout, validate_shader, validate_vertex_input_list};
use crate::error::{RenderError, Result};
use crate::scene::{ShaderInterface, ShaderSource, ShaderStage};

const VERTEX: &str = r#"#version 450

layout(binding = 0) uniform UniformBufferObject {
    mat4 model;
    mat4 view;
    mat4 proj;
} ubo;

layout(location = 0) in vec3 inPosition;
layout(location = 1) in vec3 inColor;
layout(location = 2) in vec2 inTexCoord;

layout(location = 0) out vec3 fragColor;
layout(location = 1) out vec2 fragTexCoord;

void main() {
    gl_Position = ubo.proj * ubo.view * ubo.model * vec4(inPosition, 1);
    fragColor = inColor;
    fragTexCoord = inTexCoord;
}
"#;

const FRAGMENT: &str = r#"#version 450

layout(location = 0) in vec3 fragColor;
layout(location = 1) in vec2 fragTexCoord;

layout(binding = 1) uniform sampler2D texSampler;

layout(location = 0) out vec4 outColor;

void main() {
    outColor = texture(texSampler, fragTexCoord);
}
"#;

fn compile_fixture(
    source: &str,
    kind: ShaderKind,
    stage: ShaderStage,
) -> (ReflectionModule, ShaderSource) {
    let compiler = shaderc::Compiler::new().unwrap();
    let binary = compiler
        .compile_into_spirv(source, kind, "fixture.glsl", "main", None)
        .unwrap();
    let words = binary.as_binary().to_vec();
    let module = ReflectionModule::new(&words, stage).unwrap();
    let code = binary.as_binary_u8().to_vec();
    (module, ShaderSource::new(code, "main"))
}

fn textured_layout() -> ShaderLayout {
    ShaderLayout::new(ShaderInterface::TexturedMaterial)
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
    assert!(matches!(
        result,
        Err(RenderError::UnsupportedVertexShaderInterface)
    ));
}

fn assert_fragment_unsupported(result: Result<()>) {
    assert!(matches!(
        result,
        Err(RenderError::UnsupportedFragmentShaderInterface)
    ));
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
    unlocated.location = u32::MAX;
    inputs.push(unlocated);

    let layout = textured_layout();
    assert_vertex_unsupported(validate_vertex_input_list(
        inputs,
        &layout.vertex_attributes,
    ));
}

#[test]
fn rejects_noncanonical_vertex_descriptors() {
    let wrong_binding = replaced(
        VERTEX,
        "layout(binding = 0) uniform UniformBufferObject {",
        "layout(binding = 1) uniform UniformBufferObject {",
    );

    let wrong_member = replaced(VERTEX, "mat4 proj;", "vec4 proj;");
    let wrong_member = replaced(
        &wrong_member,
        "gl_Position = ubo.proj * ubo.view * ubo.model * vec4(inPosition, 1);",
        "gl_Position = ubo.view * ubo.model * vec4(inPosition, 1);",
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
