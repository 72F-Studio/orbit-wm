// Stardust: a quiet starfield drifting sideways, with a faint nebula.
// SPDX-License-Identifier: MPL-2.0
float hash(vec2 p) {
    p = fract(p * vec2(123.34, 456.21));
    p += dot(p, p + 45.32);
    return fract(p.x * p.y);
}

float stars(vec2 uv, float scale, float speed) {
    uv = uv * scale + vec2(iTime * speed, 0.0);
    vec2 cell = floor(uv);
    vec2 f = fract(uv) - 0.5;
    float h = hash(cell);
    vec2 offset = vec2(hash(cell + 7.1), hash(cell + 3.7)) - 0.5;
    float d = length(f - offset * 0.7);
    float twinkle = 0.6 + 0.4 * sin(iTime * (1.0 + h * 2.0) + h * 40.0);
    return step(0.85, h) * smoothstep(0.06, 0.0, d) * twinkle;
}

void mainImage(out vec4 fragColor, in vec2 fragCoord) {
    vec2 uv = fragCoord / iResolution.y;
    vec3 color = vec3(0.01, 0.01, 0.03);
    vec2 n = uv * 1.5 + vec2(iTime * 0.005, 0.0);
    float cloud = 0.5 + 0.5 * sin(n.x * 2.1 + sin(n.y * 3.3 + iTime * 0.02) * 1.5);
    color += vec3(0.20, 0.08, 0.30) * cloud * smoothstep(1.2, 0.0, abs(uv.y - 0.5 - 0.2 * sin(n.x)));
    color += vec3(0.9, 0.9, 1.0) * stars(uv, 40.0, 0.15);
    color += vec3(0.8, 0.85, 1.0) * stars(uv, 22.0, 0.30) * 0.8;
    color += vec3(1.0, 0.95, 0.9) * stars(uv, 12.0, 0.60) * 0.6;
    fragColor = vec4(color, 1.0);
}
