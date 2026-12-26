in vec2 v_px;
out vec4 o_color;
uniform vec2 u_screen;
vec2 uv(vec2 px) {
    return vec2(px.x, u_screen.y - px.y) / u_screen;
}
// Eight bits are too few for dark slopes: a fine grain hides the steps.
vec3 grain(vec3 c) {
    float n = fract(52.9829189 * fract(dot(gl_FragCoord.xy, vec2(0.06711056, 0.00583715))));
    return c + (n - .5) / 255.;
}