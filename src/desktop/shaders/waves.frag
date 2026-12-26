// Sheets of dark glass that overlap. Only light and dark, the colors come later.
void main() {
    // Words lie in the middle: less light there, and softer folds.
    vec2 m = v_px / u_screen - vec2(.55, .48);
    float words = exp(-dot(m, m) * 7.);
    vec2 p = v_px / u_screen.y;
    vec2 q = vec2(p.x, p.y + .20 * (p.x - .8));
    float body = 0.;
    float crest = 0.;
    for (int i = 0; i < 7; i++) {
        float k = float(i);
        float y = -.10 + .19 * k + .085 * sin(q.x * (1.55 + .21 * k) + 1.9 * k + .6)
            + .030 * sin(q.x * (3.7 - .3 * k) - 1.3 * k);
        float d = q.y - y;
        float fold = mix(.0014, .010, words);
        float inside = smoothstep(-fold, fold, d);
        float lit = .5 + .5 * sin(q.x * 1.9 + k * 2.4);
        float under = 1. - .75 * exp(min(d, 0.) * 13.);
        float b = (.06 + .30 * lit) * exp(-max(d, 0.) * 5.5);
        float c = (.01 + .20 * lit * lit) * exp(-max(d, 0.) * 40.);
        body = mix(body * under, b, inside);
        crest = mix(crest * under, c, inside);
    }
    o_color = vec4(vec2(body, crest) * (1. - .55 * words), 0., 1.);
}