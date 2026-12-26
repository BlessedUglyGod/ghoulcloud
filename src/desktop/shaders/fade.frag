uniform sampler2D u_sharp;
uniform vec3 u_ends;
void main() {
    float t = 1. - clamp((v_px.y - u_ends.x) / (u_ends.y - u_ends.x), 0., 1.);
    float a = t * t * (3. - 2. * t) * u_ends.z;
    o_color = vec4(textureLod(u_sharp, uv(v_px), 0.).rgb * a, a);
}
