// The sheets of waves.frag in the colors of the desk.
uniform sampler2D u_waves;
uniform vec3 u_ground;
uniform vec3 u_wave;
uniform vec3 u_crest;
void main() {
    vec2 w = textureLod(u_waves, uv(v_px), 0.).rg;
    o_color = vec4(grain(mix(mix(u_ground, u_wave, w.r), u_crest, w.g)), 1.);
}
