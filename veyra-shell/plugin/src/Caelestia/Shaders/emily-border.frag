#version 440

layout(location = 0) in vec2 qt_TexCoord0;
layout(location = 0) out vec4 fragColor;

layout(std140, binding = 0) uniform buf {
    mat4 qt_Matrix;
    float qt_Opacity;
    float uTime;
    float uWidth;
    float uHeight;
    float uRadius;
    float uEnergy;
};

float sdRoundRect(vec2 p, vec2 b, float r) {
    vec2 q = abs(p) - b + vec2(r);
    return length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - r;
}

vec3 prismPalette(float t) {
    vec3 c0 = vec3(0.08, 0.90, 1.00);
    vec3 c1 = vec3(0.38, 0.44, 1.00);
    vec3 c2 = vec3(0.68, 0.28, 1.00);
    vec3 c3 = vec3(1.00, 0.24, 0.68);
    vec3 c4 = vec3(0.18, 0.96, 0.80);
    float x = fract(t) * 5.0;
    if (x < 1.0) return mix(c0, c1, smoothstep(0.0, 1.0, x));
    if (x < 2.0) return mix(c1, c2, smoothstep(0.0, 1.0, x - 1.0));
    if (x < 3.0) return mix(c2, c3, smoothstep(0.0, 1.0, x - 2.0));
    if (x < 4.0) return mix(c3, c4, smoothstep(0.0, 1.0, x - 3.0));
    return mix(c4, c0, smoothstep(0.0, 1.0, x - 4.0));
}

void main() {
    float pad = 10.0;
    vec2 size = max(vec2(uWidth, uHeight), vec2(24.0));
    vec2 p = (qt_TexCoord0 - 0.5) * size;
    vec2 halfBox = max(size * 0.5 - vec2(pad), vec2(4.0));
    float rad = clamp(uRadius, 2.0, min(halfBox.x, halfBox.y));

    float d = sdRoundRect(p, halfBox, rad);

    // Crisp glowing rim right on card boundary (d = -2..+2) + soft feathered outer aura
    float rim = smoothstep(2.4, 0.0, abs(d));
    float outerBloom = (d >= 0.0 ? exp(-d * 0.30) : 0.0) * (1.0 - smoothstep(pad - 4.0, pad, d)) * mix(0.40, 0.70, uEnergy);
    float innerFade = d < 0.0 ? smoothstep(-3.0, -0.5, d) : 1.0;

    float ang = atan(p.y, p.x) / 6.2831853;
    float wave = 0.5 + 0.5 * sin(ang * 12.566 + uTime * 1.4);
    vec3 col = prismPalette(ang + uTime * 0.14 + 0.08 * sin(uTime * 0.7 + p.x * 0.01));
    col = mix(col, vec3(0.82, 0.94, 1.0), wave * 0.18 * rim);

    float intensity = clamp(rim * 0.95 + outerBloom, 0.0, 1.0) * innerFade;
    fragColor = vec4(col * intensity, intensity) * qt_Opacity;
}
