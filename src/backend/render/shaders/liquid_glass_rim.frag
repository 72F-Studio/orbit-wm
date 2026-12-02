// SPDX-License-Identifier: GPL-3.0-only
//
// Orbit: the lit stroke of liquid glass. Drawn above the surface it belongs
// to, so the surface's own background can't hide it, and composited as white
// at the highlight's strength, which with premultiplied "over" blending is a
// screen blend: it brightens without clipping to a flat white bar.
//
// The shape math matches liquid_glass.frag. Keep the two in step.
//
// This is a pixel shader: smithay prepends `#version 100` itself, so this file
// must not have its own (a second one fails to compile and the session can't
// start).

precision highp float;
uniform float alpha;
#if defined(DEBUG_FLAGS)
uniform float tint;
#endif
// Logical size of the surface, set by the renderer.
uniform vec2 size;
varying vec2 v_coords;

uniform vec4 corner_radius;
// Width of the bending band along the edge, in logical pixels.
uniform float bezel;
// Brightness of the stroke, 0 turns it off.
uniform float rim;
// Width of the stroke, in logical pixels.
uniform float stroke_width;
// Where the light comes from, in radians from straight up. Negative is from
// the left.
uniform float light_angle;
// Soft glow just inside the lit edge.
uniform float sheen;
// Faint highlight on the edge facing away from the light.
uniform float glint;
// Same bend shaping as the refraction.
uniform float falloff;

// Signed distance to a rounded rectangle, negative inside. Corner order:
// top-left, top-right, bottom-right, bottom-left.
float sd_rounded_rect(vec2 p, vec2 box, vec4 radii) {
    vec2 half_size = box * 0.5;
    vec2 c = p - half_size;
    float r = c.x < 0.0
        ? (c.y < 0.0 ? radii.x : radii.w)
        : (c.y < 0.0 ? radii.y : radii.z);
    r = min(r, min(half_size.x, half_size.y));
    vec2 q = abs(c) - half_size + r;
    return min(max(q.x, q.y), 0.0) + length(max(q, 0.0)) - r;
}

void main() {
    vec2 p = v_coords * size;
    float d = sd_rounded_rect(p, size, corner_radius);
    float coverage = 1.0 - smoothstep(-0.5, 0.5, d);
    if (coverage <= 0.0 || rim <= 0.0 || alpha <= 0.0) {
        discard;
    }

    // Same rounded lens shape as the refraction, so the light follows the
    // curve without seams in tight corners.
    float band = max(min(bezel, 0.5 * min(size.x, size.y)), 1.0);
    vec4 lens_radius = max(corner_radius, vec4(band));
    float d_lens = sd_rounded_rect(p, size, lens_radius);
    vec2 e = vec2(0.5, 0.0);
    vec2 n = vec2(
        sd_rounded_rect(p + e.xy, size, lens_radius) - sd_rounded_rect(p - e.xy, size, lens_radius),
        sd_rounded_rect(p + e.yx, size, lens_radius) - sd_rounded_rect(p - e.yx, size, lens_radius)
    );
    float n_len = length(n);
    n = n_len > 0.0 ? n / n_len : vec2(0.0);
    float t = clamp(-d_lens / band, 0.0, 1.0);
    float u = 1.0 - t;
    float bend = pow(1.0 - sqrt(max(1.0 - u * u, 0.0)), falloff);

    // Brightest along the edge facing the light, fading down the sides, with
    // a glint on the opposite corner. Every edge keeps a trace so the outline
    // never disappears.
    vec2 light = vec2(sin(light_angle), -cos(light_angle));
    float facing = dot(n, light);
    float key = min(1.4 * max(facing, 0.0) * max(facing, 0.0), 1.0);
    float back = glint * pow(max(-facing, 0.0), 3.0);
    float spec = 0.10 + key + back;

    // The stroke fades inward instead of ending in a hard line, so a wide one
    // still reads as light on an edge rather than a painted frame.
    float line = pow(1.0 - smoothstep(0.0, stroke_width * 1.3, -d), 1.5);
    float inner = (1.0 - smoothstep(0.0, 8.0, -d)) * sheen * key;
    float highlight = clamp(rim * (1.6 * spec * line + inner + bend * 0.10 * key), 0.0, 1.0);

    float a = highlight * coverage * alpha;
    vec4 color = vec4(a, a, a, a);

    #if defined(DEBUG_FLAGS)
    if (tint == 1.0)
        color = vec4(0.0, 0.2, 0.0, 0.2) + color * 0.8;
    #endif

    gl_FragColor = color;
}
