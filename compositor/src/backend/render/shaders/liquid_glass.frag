// SPDX-License-Identifier: GPL-3.0-only
//
// Orbit: liquid glass. Draws an already blurred backdrop like clipped_surface
// does, then bends it near the edges like a lens and splits the colours a
// little where it bends. The lit stroke is liquid_glass_rim.frag, drawn above
// the surface.
//
// The input texture is the blur capture, which reaches past the surface by the
// blur's extended radius. Refraction samples into that margin, so the rim shows
// what is just outside the surface, pulled inward.

#version 100

//_DEFINES_

#if defined(EXTERNAL)
#extension GL_OES_EGL_image_external : require
#endif

precision highp float;
#if defined(EXTERNAL)
uniform samplerExternalOES tex;
#else
uniform sampler2D tex;
#endif

uniform float alpha;
varying vec2 v_coords;

#if defined(DEBUG_FLAGS)
uniform float tint;
#endif

uniform vec2 geo_size;
uniform vec4 corner_radius;
uniform mat3 input_to_geo;
uniform float noise;

// Width of the bending band along the edge, in logical pixels.
uniform float bezel;
// How far the backdrop is pulled at the very edge, in logical pixels.
uniform float refraction;
// How far red and blue split from green where it bends, 0 turns it off.
uniform float chromatic;
// Colour boost, 1 is none.
uniform float saturation;
// Added to what shows through, -1 to 1. 0 is none.
uniform float brightness;
// Contrast of what shows through, 1 is none.
uniform float contrast;
// Shapes the bend: below 1 spreads it wider and softer, above 1 keeps it
// tight to the edge.
uniform float falloff;

// Signed distance to a rounded rectangle, negative inside. Corner order
// matches clipped_surface: top-left, top-right, bottom-right, bottom-left.
float sd_rounded_rect(vec2 p, vec2 size, vec4 radii) {
    vec2 half_size = size * 0.5;
    vec2 c = p - half_size;
    float r = c.x < 0.0
        ? (c.y < 0.0 ? radii.x : radii.w)
        : (c.y < 0.0 ? radii.y : radii.z);
    r = min(r, min(half_size.x, half_size.y));
    vec2 q = abs(c) - half_size + r;
    return min(max(q.x, q.y), 0.0) + length(max(q, 0.0)) - r;
}

float hash(vec2 p) {
    vec3 p3 = fract(vec3(p.xyx) * 727.727);
    p3 += dot(p3, p3.xyz + 33.33);
    return fract((p3.x + p3.y) * p3.z);
}

vec4 sample_tex(vec2 coords) {
    // The draw pass leaves wrapping on REPEAT, so keep samples inside.
    vec4 color = texture2D(tex, clamp(coords, vec2(0.0), vec2(1.0)));
    #if defined(NO_ALPHA)
    color = vec4(color.rgb, 1.0);
    #endif
    return color;
}

void main() {
    if (alpha <= 0.0) {
        discard;
    }

    vec3 coords_geo = input_to_geo * vec3(v_coords, 1.0);
    if (coords_geo.x < 0.0 || 1.0 < coords_geo.x || coords_geo.y < 0.0 || 1.0 < coords_geo.y) {
        discard;
    }

    vec2 p = coords_geo.xy * geo_size;
    float d = sd_rounded_rect(p, geo_size, corner_radius);
    // Antialiased edge, same 1px ramp as clipped_surface.
    float coverage = 1.0 - smoothstep(-0.5, 0.5, d);
    if (coverage <= 0.0) {
        discard;
    }

    // Width of the bending band, never more than half the surface.
    float band = max(min(bezel, 0.5 * min(geo_size.x, geo_size.y)), 1.0);

    // The bend follows a shape whose corners are at least as round as the band
    // is wide. With the real, tighter corners its inner contours turn into
    // sharp right angles and the bend direction jumps across the diagonal,
    // which draws triangular seams in the corners.
    vec4 lens_radius = max(corner_radius, vec4(band));
    float d_lens = sd_rounded_rect(p, geo_size, lens_radius);

    // Outward normal from the lens shape.
    vec2 e = vec2(0.5, 0.0);
    vec2 n = vec2(
        sd_rounded_rect(p + e.xy, geo_size, lens_radius) - sd_rounded_rect(p - e.xy, geo_size, lens_radius),
        sd_rounded_rect(p + e.yx, geo_size, lens_radius) - sd_rounded_rect(p - e.yx, geo_size, lens_radius)
    );
    float n_len = length(n);
    n = n_len > 0.0 ? n / n_len : vec2(0.0);

    // 0 at the edge, 1 where the flat middle starts. The bend is the slope of
    // a quarter-circle edge: steep at the rim, flat by the end of the band.
    float t = clamp(-d_lens / band, 0.0, 1.0);
    float u = 1.0 - t;
    float bend = pow(1.0 - sqrt(max(1.0 - u * u, 0.0)), falloff);

    // Surfaces thinner than the bezel bend less, and the pull never goes past
    // one and a half band widths, which would drag in doubled lines from
    // outside the surface.
    float pull = min(refraction * min(1.0, band / max(bezel, 1.0)), band * 1.5);

    // Logical pixels to texture coordinates.
    vec2 px_to_uv = 1.0 / (geo_size * vec2(input_to_geo[0][0], input_to_geo[1][1]));
    vec2 shift = n * pull * bend * px_to_uv;

    vec4 color;
    if (bend > 0.0) {
        // Split the channels slightly where the glass bends the most.
        vec4 g = sample_tex(v_coords + shift);
        float r = sample_tex(v_coords + shift * (1.0 + chromatic)).r;
        float b = sample_tex(v_coords + shift * (1.0 - chromatic)).b;
        color = vec4(r, g.g, b, g.a);
    } else {
        color = sample_tex(v_coords);
    }
    if (color.a <= 0.0) {
        discard;
    }

    // Extra saturation, so the glass reads as glass and not fog.
    float luma = dot(color.rgb, vec3(0.2126, 0.7152, 0.0722));
    color.rgb = mix(vec3(luma), color.rgb, saturation);
    // Premultiplied, so mid-grey and the offset scale with alpha.
    color.rgb = (color.rgb - 0.5 * color.a) * contrast + (0.5 + brightness) * color.a;

    color = clamp(color, 0.0, 1.0) * coverage;

    if (noise > 0.0) {
        float noiseAmount = hash(v_coords) - 0.5;
        color.rgb += noiseAmount * noise * color.a;
    }

    color *= alpha;

    #if defined(DEBUG_FLAGS)
    if (tint == 1.0)
        color = vec4(0.0, 0.2, 0.0, 0.2) + color * 0.8;
    #endif

    gl_FragColor = color;
}
