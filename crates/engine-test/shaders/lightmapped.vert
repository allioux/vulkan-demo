#version 450

layout(set = 0, binding = 0) uniform CameraUniform {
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
