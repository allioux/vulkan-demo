#version 450

layout(location = 0) in vec3 fragColor;
layout(location = 1) in vec2 fragTexCoord;
layout(location = 2) in vec2 fragLightmapCoord;

layout(set = 0, binding = 1) uniform sampler2D texSampler;
layout(set = 0, binding = 2) uniform sampler2D lightmapSampler;

layout(push_constant) uniform MaterialPushConstants {
    layout(offset = 64) vec4 baseColor;
} material;

layout(location = 0) out vec4 outColor;

float max3(vec3 value) {
    return max(value.r, max(value.g, value.b));
}

vec3 tonemap(vec3 value) {
    value += max(max3(value) - 1.5, 0.0) * 0.06;
    value *= 0.72;
    value *= clamp(pow(max(max3(value), 1e-5) / 0.18, 0.3), 0.4, 1.15);
    value = value * (2.51 * value + 0.03) / (value * (2.43 * value + 0.59) + 0.14);
    return clamp(value, 0.0, 1.0);
}

void main() {
    // The CPU folds LightmapDesc.scale into baseColor.rgb exactly once.
    vec3 base = texture(texSampler, fragTexCoord).rgb * material.baseColor.rgb;
    vec3 light = texture(lightmapSampler, fragLightmapCoord).rgb;
    outColor = vec4(tonemap(base * light), 1.0);
}
