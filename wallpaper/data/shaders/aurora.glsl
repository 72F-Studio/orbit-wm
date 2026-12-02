// Aurora: curtains of green and violet light folding over a night sky.
// SPDX-License-Identifier: MPL-2.0
float hash(vec2 p) {
    return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453);
}

float noise(vec2 p) {
    vec2 i = floor(p);
    vec2 f = fract(p);
    vec2 u = f * f * (3.0 - 2.0 * f);
    return mix(mix(hash(i), hash(i + vec2(1.0, 0.0)), u.x),
               mix(hash(i + vec2(0.0, 1.0)), hash(i + vec2(1.0, 1.0)), u.x), u.y);
}

float fbm(vec2 p) {
    float v = 0.0;
    float a = 0.5;
    for (int i = 0; i < 4; i++) {
        v += a * noise(p);
        p *= 2.03;
        a *= 0.5;
    }
    return v;
}

void mainImage(out vec4 fragColor, in vec2 fragCoord) {
    vec2 uv = fragCoord / iResolution.xy;
    float t = iTime * 0.04;
    vec3 sky = mix(vec3(0.01, 0.02, 0.06), vec3(0.03, 0.05, 0.12), uv.y);
    vec3 color = sky;
    for (int i = 0; i < 3; i++) {
        float fi = float(i);
        float x = uv.x * (1.5 + fi * 0.4) + fbm(vec2(uv.x * 2.0 + t + fi * 3.1, t * 0.7)) * 0.8;
        float band = 0.55 + 0.18 * sin(x * 3.0 + t * 2.0 + fi) + 0.08 * fi;
        float curtain = exp(-pow((uv.y - band) * 6.0, 2.0));
        float rays = fbm(vec2(x * 8.0, uv.y * 0.6 - t * 1.5));
        vec3 tint = mix(vec3(0.15, 0.95, 0.55), vec3(0.55, 0.30, 0.95), fi / 2.0 + 0.3 * uv.y);
        color += tint * curtain * rays * 0.7;
    }
    float stars = step(0.9975, hash(floor(fragCoord / 2.0))) * (0.5 + 0.5 * sin(iTime + hash(floor(fragCoord)) * 30.0));
    color += stars * (1.0 - uv.y * 0.3) * 0.6;
    fragColor = vec4(color, 1.0);
}
