// The paw of the app's picture: four toes and a cloud. Or a shape made by mark.rs.
uniform vec3 u_at;
uniform vec2 u_turn;
uniform vec4 u_paw;
uniform sampler2D u_sharp;
// The colors of the shape, and in the last place how far its edge is.
uniform sampler2D u_mark;
// 0: the paw. 1: a shape in the color of the paws. 2: a picture.
uniform float u_kind;

float egg(vec2 p, vec2 at, vec2 r, vec2 tilt) {
    p -= at;
    p = vec2(tilt.x * p.x + tilt.y * p.y, tilt.x * p.y - tilt.y * p.x);
    float a = length(p / r);
    float b = length(p / (r * r));
    return a * (a - 1.) / max(b, 1e-4);
}
float join(float a, float b, float k) {
    float h = max(k - abs(a - b), 0.) / k;
    return min(a, b) - h * h * k * .25;
}
float paw(vec2 p) {
    vec2 m = vec2(abs(p.x), p.y);
    float toes = min(
        egg(m, vec2(.155, -.265), vec2(.122, .168), vec2(.996, .087)),
        egg(m, vec2(.368, -.050), vec2(.105, .148), vec2(.940, .342)));
    float pad = length(p - vec2(0., .180)) - .212;
    pad = join(pad, length(m - vec2(.232, .285)) - .158, .06);
    vec2 q = abs(p - vec2(0., .345)) - vec2(.135, 0.);
    pad = join(pad, length(max(q, 0.)) - .098, .03);
    return min(toes, pad);
}
vec4 mark(vec2 p) {
    return textureLod(u_mark, p / 1.3 + .5, 0.);
}
float edge(vec2 p) {
    return u_kind < .5 ? paw(p) : mark(p).a;
}
void main() {
    vec2 p = (v_px - u_at.xy) / u_at.z;
    p = vec2(u_turn.x * p.x + u_turn.y * p.y, u_turn.x * p.y - u_turn.y * p.x);
    float d = edge(p);
    vec2 e = vec2(.012, 0.);
    vec2 n = vec2(edge(p + e.xy) - edge(p - e.xy), edge(p + e.yx) - edge(p - e.yx));
    n = normalize(n + 1e-6);
    n = vec2(u_turn.x * n.x - u_turn.y * n.y, u_turn.y * n.x + u_turn.x * n.y);
    float cover = clamp(.5 - d * u_at.z, 0., 1.);
    float s = 1. - clamp(-d / .09, 0., 1.);
    float sun = dot(n, vec2(-.6, -.8));
    float rim = s * s * (.10 + .90 * pow(max(sun, 0.), 2.)) + s * s * s * .8 * pow(max(-sun, 0.), 2.);
    vec3 behind = textureLod(u_sharp, uv(v_px - n * s * s * .2 * u_at.z), 0.).rgb;
    vec3 c = mix(behind, u_paw.rgb, .30 + .10 * s) + u_paw.rgb * rim * .75;
    if (u_kind > 1.5) {
        c = mix(behind, mark(p).rgb, .92) + rim * .25;
    }
    float a = cover * u_paw.a;
    o_color = vec4(grain(c) * a, a);
}
