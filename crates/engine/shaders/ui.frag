#version 450

layout(location = 0) in vec2 fragUv;
layout(location = 1) in vec4 fragColor;

layout(set = 0, binding = 0) uniform sampler2D uiTexture;

layout(location = 0) out vec4 outColor;

// Colors are premultiplied sRGB values. The attachment encodes its input, so decode here.
void main() {
    vec4 color = fragColor * texture(uiTexture, fragUv);
    vec3 low = color.rgb / 12.92;
    vec3 high = pow((color.rgb + 0.055) / 1.055, vec3(2.4));
    outColor = vec4(mix(low, high, greaterThan(color.rgb, vec3(0.04045))), color.a);
}
