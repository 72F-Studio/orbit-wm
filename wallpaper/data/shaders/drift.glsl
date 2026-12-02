// Drift: six soft lights wandering slowly and mixing where they meet.
// SPDX-License-Identifier: MPL-2.0
vec3 palette(float i) {
    vec3 a[6] = vec3[6](
        vec3(0.95, 0.45, 0.55), vec3(0.45, 0.35, 0.95), vec3(0.20, 0.70, 0.90),
        vec3(0.95, 0.65, 0.35), vec3(0.55, 0.30, 0.70), vec3(0.25, 0.55, 0.75));
    return a[int(i)];
}

void mainImage(out vec4 fragColor, in vec2 fragCoord) {
    vec2 uv = fragCoord / iResolution.xy;
    float aspect = iResolution.x / iResolution.y;
    vec2 p = vec2(uv.x * aspect, uv.y);
    float t = iTime * 0.05;
    vec3 color = vec3(0.04, 0.03, 0.08);
    for (int i = 0; i < 6; i++) {
        float fi = float(i);
        vec2 center = vec2(
            (0.5 + 0.42 * sin(t * (0.7 + fi * 0.13) + fi * 1.7)) * aspect,
            0.5 + 0.40 * cos(t * (0.9 + fi * 0.11) + fi * 2.3));
        float d = length(p - center);
        color += palette(fi) * 0.55 * exp(-d * d * 5.0);
    }
    // A little grain so the gradients don't band.
    float grain = fract(sin(dot(fragCoord, vec2(12.9898, 78.233))) * 43758.5453) - 0.5;
    color += grain / 255.0;
    fragColor = vec4(pow(color / (1.0 + color), vec3(0.85)), 1.0);
}
