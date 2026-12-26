// A rectangle in pixels from the left top corner.
uniform vec2 u_screen;
uniform vec4 u_quad;
out vec2 v_px;
void main() {
    vec2 corner = vec2(float(gl_VertexID & 1), float(gl_VertexID >> 1));
    v_px = mix(u_quad.xy, u_quad.zw, corner);
    vec2 n = v_px / u_screen * 2. - 1.;
    gl_Position = vec4(n.x, -n.y, 0., 1.);
}