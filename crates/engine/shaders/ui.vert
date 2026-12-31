#version 450

// After editing, regenerate the .spv files with:
// cargo test -p engine -- --ignored regenerate_ui_shaders

layout(location = 0) in vec2 position; // Pixels from the top-left corner.
layout(location = 1) in vec2 uv;
layout(location = 2) in vec4 color;

layout(push_constant) uniform Push {
    vec2 extent;
} push;

layout(location = 0) out vec2 fragUv;
layout(location = 1) out vec4 fragColor;

void main() {
    gl_Position = vec4(position / push.extent * 2.0 - 1.0, 0.0, 1.0);
    fragUv = uv;
    fragColor = color;
}
