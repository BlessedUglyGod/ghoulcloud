// Twice the size, without corners.
uniform sampler2D u_from;
uniform vec2 u_step;
void main() {
    vec2 at = uv(v_px);
    vec2 s = u_step * 2.;
    vec3 c = textureLod(u_from, at + vec2(-2. * s.x, 0.), 0.).rgb + textureLod(u_from, at + vec2(2. * s.x, 0.), 0.).rgb;
    c += textureLod(u_from, at + vec2(0., -2. * s.y), 0.).rgb + textureLod(u_from, at + vec2(0., 2. * s.y), 0.).rgb;
    c += 2. * (textureLod(u_from, at + s, 0.).rgb + textureLod(u_from, at - s, 0.).rgb);
    c += 2. * (textureLod(u_from, at + vec2(s.x, -s.y), 0.).rgb + textureLod(u_from, at + vec2(-s.x, s.y), 0.).rgb);
    o_color = vec4(c / 12., 1.);
}