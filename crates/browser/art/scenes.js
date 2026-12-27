"use strict";
// Not part of Dust: this painted the pictures in ui/scenes, which are 1920 x 1080, and 264 x 160 for the small ones. To change one,
// run paintScenes in any page of a browser and keep what it gives back. Painting them while Dust runs held its interface up for over a second.
// Backgrounds that Dust paints itself. Each is painted once by the graphics card and kept as a picture, so an open homepage costs nothing.
const SCENES = {
  silk: [tr("Silk"), 0, 3.1, "#0b1026", "#27407e", "#8fb4f2", "#f3e9d2"], ember: [tr("Ember"), 0, 8.7, "#1a0608", "#7a1f1c", "#f08a4b", "#ffe3b0"],
  velvet: [tr("Velvet"), 0, 5.4, "#12061f", "#4b1d6b", "#c56bd6", "#ffd9ec"], dunes: [tr("Dunes"), 1, 2.2, "#1d1a35", "#c96f4a", "#ffd9a0", "#3a1a22"],
  mist: [tr("Misty hills"), 1, 6.8, "#20384a", "#7fa7a8", "#f4ead2", "#0d1f28"], aurora: [tr("Northern lights"), 4, 1.7, "#040b1a", "#0f3d4f", "#4ff0b0", "#9a6bff"],
  nebula: [tr("Stardust"), 2, 4.3, "#05040f", "#2c1b5e", "#e0669b", "#ffd6a0"], marble: [tr("Black marble"), 3, 7.9, "#0b0c0e", "#24272c", "#d9ab5e", "#fff0cf"],
};
const PAINT = `precision highp float; uniform vec2 r; uniform int m; uniform float s; uniform vec3 a, b, c, d;
float h(vec2 p) { p = fract(p * vec2(123.34, 456.21)); p += dot(p, p + 45.32); return fract(p.x * p.y); }
float n(vec2 p) { vec2 i = floor(p), f = fract(p); f = f * f * f * (f * (f * 6. - 15.) + 10.); return mix(mix(h(i), h(i + vec2(1, 0)), f.x), mix(h(i + vec2(0, 1)), h(i + vec2(1, 1)), f.x), f.y); }
float fbm(vec2 p) { float v = 0., k = .5; for (int i = 0; i < 6; i++) { v += k * n(p); p = mat2(1.6, 1.2, -1.2, 1.6) * p + 3.7; k *= .5; } return v; }
float stars(vec2 q, float many) { vec2 g = floor(q), f = fract(q) - .5; float k = h(g + s); return step(1. - many, k) * smoothstep(.22, .0, length(f - (vec2(h(g + 1.3), h(g + 2.7)) - .5) * .5)) * (.35 + .65 * h(g + 4.1)); }
void main() {
  vec2 u = gl_FragCoord.xy / r, p = vec2(u.x * r.x / r.y, u.y); vec3 o;
  if (m == 0) {
    vec2 q = mat2(.8, -.6, .6, .8) * p * 1.15 + s; float w = n(q * 1.1), z = n(q * .8 + 4. * w);
    float e = q.x * 2.6 + z * 7. + w * 3., f = .5 + .5 * sin(e), g = .5 + .5 * sin(e * 1.9 + z * 4. + 1.);
    o = mix(a, b, smoothstep(0., 1., f)); o = mix(o, c, pow(f, 5.) * (.25 + .6 * g)); o += d * pow(f, 26.) * .35 * g; o *= .5 + .6 * smoothstep(0., .7, z);
  } else if (m == 1) {
    vec2 sun = vec2(.68 * r.x / r.y, .72); float l = length(p - sun);
    o = mix(b, a, smoothstep(.35, 1.1, u.y)); o = mix(o, c, exp(-l * 3.2) * .8); o += c * smoothstep(.071, .067, l) * .55;
    for (int i = 0; i < 6; i++) { float k = float(i), x = p.x * (.9 + k * .22) + s * 3. + k * 9.1, y = .56 - k * .098 + (.17 - k * .012) * (n(vec2(x, k)) - .5) + .035 * n(vec2(x * 3.1, k + 5.));
      float slope = n(vec2(x + .05, k)) - n(vec2(x - .05, k)); vec3 v = mix(mix(b, c, .28), d, (k + .6) / 6.); v *= 1. + clamp(slope * 2.2, -.3, .45); v = mix(v, mix(b, c, .5), .38 * smoothstep(.16, 0., y - u.y) * (1. - k / 7.));
      o = mix(o, v, smoothstep(-.0012, .0012, y - u.y)); }
  } else if (m == 2) {
    vec2 q = p * 1.7 + s; vec2 w = vec2(fbm(q), fbm(q + 5.2)); float f = fbm(q + 2.6 * w), g = fbm(q * 1.4 + 3. * w.yx + 9.);
    o = mix(a, b, smoothstep(.3, .75, f)); o = mix(o, c, pow(smoothstep(.42, .85, g), 1.6) * .8 * smoothstep(.3, .6, f)); o = mix(o, d, pow(smoothstep(.55, .9, f * g * 2.1), 3.) * .7); o *= .55 + .75 * smoothstep(.25, .7, w.x);
    o += (stars(p * 70., .035) + stars(p * 34., .02) * 1.4) * vec3(.95, .95, 1.);
  } else if (m == 3) {
    vec2 q = p * 1.5 + s; vec2 w = vec2(fbm(q), fbm(q + 7.3)); float f = fbm(q + 2.2 * w), v = abs(fbm(q * 1.1 + 3.2 * w) - .5), t = abs(fbm(q * 2.3 + 2.1 * w.yx + 3.) - .5);
    o = mix(a, b, smoothstep(.3, .8, f)); o += vec3(.05) * smoothstep(.03, 0., t); float gold = smoothstep(.011, .0, v) * smoothstep(.36, .62, w.x), glow = smoothstep(.06, .0, v) * smoothstep(.36, .62, w.x);
    o = mix(o, c * .55, glow * .3); o = mix(o, mix(c, d, n(p * 40.)), gold);
  } else {
    o = mix(b, a, smoothstep(.05, .75, u.y)); o += stars(p * 60., .03) * .8 * smoothstep(.3, .6, u.y);
    for (int i = 0; i < 3; i++) { float k = float(i), x = p.x * (.8 + k * .3) + s + k * 4., y = .3 + k * .1 + .26 * (n(vec2(x * 1.3, k)) - .3), t = u.y - y;
      float ray = .55 + .45 * n(vec2(x * 16. + 3. * n(vec2(x * 4., k)), k)), v = smoothstep(-.02, .05, t) * exp(-max(t, 0.) * (4.2 + k)) * ray * smoothstep(.25, .6, n(vec2(x * 1.1 + 3., k + 8.))); o += mix(c, d, clamp(t * 2.6 + k * .12, 0., 1.)) * v * (.85 - k * .18); }
    float y = .13 + .09 * fbm(vec2(p.x * 2.2 + s, 1.)); o = mix(o, a * .45, smoothstep(-.001, .0015, y - u.y));
  }
  vec2 v = u - .5; o *= 1. - .55 * dot(v, v); o += (h(gl_FragCoord.xy + s) - .5) / 110.; gl_FragColor = vec4(o, 1.);
}`;
const painted = new Map();
/** Paints scenes in one go, and lets the graphics card go afterwards. What cannot be painted is null. */
function paintScenes(names, width, height, quality) {
  const canvas = el("canvas", { width, height }), gl = canvas.getContext("webgl", { antialias: false, alpha: false, preserveDrawingBuffer: true });
  if (!gl) return names.map(() => null);
  const program = gl.createProgram();
  for (const [kind, text] of [[gl.VERTEX_SHADER, "attribute vec2 p; void main() { gl_Position = vec4(p, 0., 1.); }"], [gl.FRAGMENT_SHADER, PAINT]]) {
    const part = gl.createShader(kind);
    gl.shaderSource(part, text);
    gl.compileShader(part);
    gl.attachShader(program, part);
  }
  gl.bindAttribLocation(program, 0, "p");
  gl.linkProgram(program);
  if (!gl.getProgramParameter(program, gl.LINK_STATUS)) return names.map(() => null);
  gl.useProgram(program);
  gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);
  gl.enableVertexAttribArray(0);
  gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);
  gl.viewport(0, 0, width, height);
  const at = name => gl.getUniformLocation(program, name);
  gl.uniform2f(at("r"), width, height);
  const pictures = names.map(name => {
    const [, mode, seed, ...colors] = SCENES[name];
    gl.uniform1i(at("m"), mode);
    gl.uniform1f(at("s"), seed);
    ["a", "b", "c", "d"].forEach((part, i) => gl.uniform3f(at(part), ...[1, 3, 5].map(n => parseInt(colors[i].slice(n, n + 2), 16) / 255)));
    gl.drawArrays(gl.TRIANGLES, 0, 3);
    return canvas.toDataURL("image/webp", quality);
  });
  gl.getExtension("WEBGL_lose_context")?.loseContext();
  return pictures;
}
/** The whole picture. Only the last one is kept. */
function sceneOf(name) {
  if (!painted.has(name)) {
    const scale = Math.min(1, 1920 / (screen.width * devicePixelRatio)) * devicePixelRatio;
    const [picture] = paintScenes([name], Math.round(screen.width * scale), Math.round(screen.height * scale), 0.93);
    painted.clear();
    painted.set(name, picture ?? "data:,");
  }
  return painted.get(name);
}
let samples = null;
const samplesOf = () => samples ??= paintScenes(Object.keys(SCENES), 264, 160, 0.85);
