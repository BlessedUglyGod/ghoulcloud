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
uniform sampler2D u_sharp;
uniform sampler2D u_soft;
uniform sampler2D u_deep;

float shape(vec2 p) {
    vec2 q = abs(p - u_box.xy) - u_box.zw + u_radius;
    return min(max(q.x, q.y), 0.) + length(max(q, 0.)) - u_radius;
}
vec2 outward(vec2 p) {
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
        if (s > 0.) {
            // Light on its way through a round edge, as Snell has it.
            float slope = s * s * s / pow(max(1. - s4, .002), .75);
            vec3 ray = refract(vec3(0., 0., -1.), normalize(vec3(n * slope, 1.)), 1. / 1.5);
            shift = ray.xy / -ray.z * bend;
        }
        // At the very rim a lot is squeezed into one pixel: sharp letters would sparkle there.
        float frost = max(u_feel.x * mix(.45, 1., x), min(u_feel.x, 1.) * smoothstep(.55, .9, s));
        c = behind(v_px + shift, frost);
        if (s > 0.) {
            // Colors part a little where the edge is steep.
            c.r = behind(v_px + shift * 1.07, frost).r;
            c.b = behind(v_px + shift * .93, frost).b;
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
        vec2 h = v_px - u_hand.xy;
        c += u_light * u_hand.w * exp(-dot(h, h) / max(u_hand.z * u_hand.z, 1.));
    }
    o_color = vec4(grain(c) * cover, cover + shade * (1. - cover)) * u_opacity;
}