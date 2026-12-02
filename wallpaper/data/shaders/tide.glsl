// Tide: layered waves rolling slowly at dusk.
// SPDX-License-Identifier: MPL-2.0
void mainImage(out vec4 fragColor, in vec2 fragCoord) {
    vec2 uv = fragCoord / iResolution.xy;
    float t = iTime * 0.12;
    vec3 top = vec3(0.98, 0.62, 0.48);
    vec3 bottom = vec3(0.10, 0.12, 0.30);
    vec3 color = mix(bottom, top, smoothstep(0.35, 1.0, uv.y));
    for (int i = 0; i < 5; i++) {
        float fi = float(i);
        float depth = fi / 4.0;
        float height = 0.55 - depth * 0.11
            + 0.025 * sin(uv.x * (5.0 + fi * 1.3) + t * (1.0 + fi * 0.3) + fi * 2.0)
            + 0.012 * sin(uv.x * (13.0 + fi * 2.1) - t * 1.7 + fi);
        float edge = smoothstep(height + 0.004, height - 0.004, uv.y);
        vec3 wave = mix(vec3(0.42, 0.30, 0.55), vec3(0.06, 0.08, 0.22), depth);
        color = mix(color, wave, edge);
    }
    fragColor = vec4(color, 1.0);
}
