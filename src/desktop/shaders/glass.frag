uniform vec4 u_box;
uniform float u_radius;
uniform float u_scale;
uniform vec4 u_tint;
uniform vec3 u_tint_to;
uniform vec2 u_tilt;
uniform vec3 u_light;
uniform vec4 u_feel;
uniform vec3 u_shade;
uniform vec4 u_hand;
uniform float u_opacity;
// 1 / how strongly it bends light, how far colors part, how deep the facets are, how clear it is.
uniform vec4 u_matter;
// A second drop that hangs on the first one, and how softly they join.
uniform vec4 u_twin;
uniform float u_join;
uniform sampler2D u_sharp;
uniform sampler2D u_soft;
uniform sampler2D u_deep;

float box(vec2 p, vec4 b, float r) {
    vec2 q = abs(p - b.xy) - b.zw + r;
    return min(max(q.x, q.y), 0.) + length(max(q, 0.)) - r;
}
float shape(vec2 p) {
    float d = box(p, u_box, u_radius);
    if (u_join <= 0.) return d;
    float e = box(p, u_twin, min(u_radius, min(u_twin.z, u_twin.w)));
    float h = clamp(.5 + .5 * (e - d) / u_join, 0., 1.);
    return mix(e, d, h) - u_join * h * (1. - h);
}
vec2 outward(vec2 p) {
    if (u_join > 0.) {
        vec2 g = vec2(shape(p + vec2(1., 0.)) - shape(p - vec2(1., 0.)), shape(p + vec2(0., 1.)) - shape(p - vec2(0., 1.)));
        return dot(g, g) > 1e-6 ? normalize(g) : vec2(0., 1.);
    }
    vec2 c = p - u_box.xy;
    vec2 q = abs(c) - u_box.zw + u_radius;
    vec2 n = q.x > 0. && q.y > 0. ? normalize(q) : q.x > q.y ? vec2(1., 0.) : vec2(0., 1.);
    return n * vec2(c.x < 0. ? -1. : 1., c.y < 0. ? -1. : 1.);
}
// 0 sharp, 1 soft, 2 frosted.
vec3 behind(vec2 px, float frost) {
    vec2 at = uv(px);
    vec3 soft = textureLod(u_soft, at, 0.).rgb;
    return frost < 1. ? mix(textureLod(u_sharp, at, 0.).rgb, soft, frost) : mix(soft, textureLod(u_deep, at, 0.).rgb, frost - 1.);
}
void main() {
    float d = shape(v_px);
    float cover = clamp(.5 - d, 0., 1.);
    float shade = 0.;
    if (u_shade.x > 0. && cover < 1.) {
        float e = max(shape(v_px - vec2(0., u_shade.z)) + u_shade.y * .4, 0.) / u_shade.y;
        shade = u_shade.x * exp(-e * e * 1.6);
    }
    vec3 c = vec3(0.);
    if (cover > 0.) {
        float bend = u_feel.y;
        float shine = u_feel.w;
        vec2 n = outward(v_px);
        // 0 at the rim, 1 where the surface is flat.
        float x = clamp(-d / u_feel.z, 0., 1.);
        float s = 1. - x;
        float s4 = s * s * s * s;
        vec2 shift = vec2(0.);
        float spark = 0.;
        vec3 fire = vec3(0.);
        if (s > 0.) {
            // Light on its way through a round edge, as Snell has it.
            float slope = s * s * s / pow(max(1. - s4, .002), .75);
            vec3 up = normalize(vec3(n * slope, 1.));
            if (u_matter.z > 0.) {
                // Cut, not poured: two flat steps along the edge, and corners of straight pieces.
                float a = atan(n.y, n.x);
                float piece_ = floor(a / .3927 + .5) * .3927;
                vec2 m = vec2(cos(piece_), sin(piece_));
                float outer = step(x, .42);
                vec3 flat_ = normalize(vec3(m * mix(.42, 1.05, outer), 1.));
                up = normalize(mix(up, flat_, u_matter.z));
                vec2 sun = vec2(-.55, -.75) + (u_hand.w > 0. ? clamp((u_hand.xy - v_px) / (520. * u_scale), -.8, .8) : vec2(0.));
                float lit = max(dot(normalize(m), normalize(sun)), 0.);
                float seam = 1. - smoothstep(0., 1.3 * u_scale, abs(x - .42) * u_feel.z);
                float table_ = 1. - smoothstep(0., 1.2 * u_scale, abs(x - .97) * u_feel.z);
                float turn = abs(a - piece_) / .3927;
                float corner = smoothstep(.40, .5, turn) * step(.02, abs(n.x)) * step(.02, abs(n.y));
                spark = mix(.05, .16, outer) * lit * lit + (.30 * seam + .16 * table_) * (.25 + .75 * lit) + .22 * corner;
                // The fire of a cut stone: the light falls apart into colors.
                fire = (.5 + .5 * cos(6.2832 * (x * 1.4 + a * .8 + vec3(0., .33, .67)))) * (.04 + .16 * lit) * (.45 * outer * (1. - x) + seam + .5 * table_);
            }
            vec3 ray = refract(vec3(0., 0., -1.), up, u_matter.x);
            shift = ray.xy / -ray.z * bend;
        }
        // At the very rim a lot is squeezed into one pixel: sharp letters would sparkle there.
        float haze = u_feel.x * u_matter.w;
        float frost = max(haze * mix(.45, 1., x), min(haze, 1.) * smoothstep(.55, .9, s) * (1. - .7 * u_matter.z));
        c = behind(v_px + shift, frost);
        if (s > 0.) {
            // Colors part a little where the edge is steep.
            c.r = behind(v_px + shift * (1. + u_matter.y), frost).r;
            c.b = behind(v_px + shift * (1. - u_matter.y), frost).b;
        }
        vec2 way = (v_px - u_box.xy) / u_box.zw;
        float along = clamp(.5 + .5 * dot(way, u_tilt), 0., 1.);
        c = mix(c, mix(u_tint.rgb, u_tint_to, along), u_tint.a);
        float up = .5 - (v_px.y - u_box.y) / (2. * u_box.w);
        float sun = dot(n, vec2(-.66, -.75));
        // A veil of light from above, light gathered in the edge, and two glints where it is round.
        c += u_light * shine * (.030 * up + .075 * s * s * s * (.35 + .65 * abs(sun)));
        float rim = 1. - smoothstep(.2, 1.7, abs(d / u_scale + 1.1));
        float glint = pow(max(sun, 0.), 9.) + .6 * pow(max(-sun, 0.), 11.);
        c += u_light * shine * .55 * rim * glint;
        c += u_light * shine * spark * .5 + fire * min(shine, 1.4);
        vec2 h = v_px - u_hand.xy;
        c += u_light * u_hand.w * exp(-dot(h, h) / max(u_hand.z * u_hand.z, 1.));
    }
    o_color = vec4(grain(c) * cover, cover + shade * (1. - cover)) * u_opacity;
}