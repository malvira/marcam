// The 3D view's grid (Mar, 2027-01-01: "a real dimensioned grid that subdivides properly at the
// current zoom level"): lines at round mm of the setup's own axes, counted from its work zero, so what
// it says at a line is the program's coordinate there. In perspective it lies flat (X and Y) under the
// stock and its vise; in a face view (orthographic) it faces the view: X and Y from the top, X and Z
// from the front, Y and Z from the side.
//
// Decades: lines 8 px apart or less are not drawn, they fade in as the view comes nearer, and every
// tenth is heavier; worked out at each pixel, so near and far have each their own step and nothing
// pops. The axes through zero have the work zero's colours. The numbers stand beside the work, along its
// sides towards the viewer (on the axes themselves the part and the vise's jaws covered them), or along
// the view's edge while those are off it.
//
// The lines are on a canvas of their own behind the 3D view's (which is see-through), where the page's
// wallpaper grid was: they cannot cover the part, fight with it for depth, be picked or be counted in
// what the view is fitted to. The numbers are on one over it, or a part or jaw filling the view hid
// those at its edge; clicks go through both. They are drawn again only when the camera, the plane or
// the colours change. The maths (no browser) is tested in web/tests/viewgrid.test.mjs.

/** Lines nearer each other than this on the screen (CSS px) are not drawn. */
export const MIN_PX = 8;
const LEVELS = 7;

/** The smallest decade (mm: ..., 0.1, 1, 10, ...) whose lines are `minPx` or more apart. */
export function gridStep(mmPerPx, minPx = MIN_PX) {
  return 10 ** Math.ceil(Math.log10(mmPerPx * minPx) - 1e-9);
}

/** `v`, a multiple of `step` (a decade or five of one), as written: no more decimals than it needs. */
export function gridText(v, step) {
  const d = Math.max(0, -Math.floor(Math.log10(step) + 1e-9));
  const s = (Math.round(v / step) * step).toFixed(d);
  return (d ? s.replace(/\.?0+$/, "") : s).replace(/^-0$/, "0");
}

/** The plane drawn on. `dir`: the way the camera looks; `zero`: the work zero; `floor`: the Z of the
 *  lowest of what is shown. In a face view there is no depth, so where the plane is along `dir` is
 *  nothing to see. */
export function gridPlane(ortho, dir, zero, floor) {
  const a = dir.map(Math.abs);
  const k = !ortho || (a[2] >= a[0] && a[2] >= a[1]) ? 2 : a[1] >= a[0] ? 1 : 0;
  const [iu, iv] = k === 2 ? [0, 1] : k === 1 ? [0, 2] : [1, 2];
  const origin = [...zero];
  if (!ortho) origin[2] = floor;
  return { iu, iv, n: k, origin };
}

/** The plane to the screen: a 3x3 (rows) taking (u, v, 1), mm from the point `at` of the plane, to
 *  (x w, y w, w), CSS px from the view's top left. `m`: projection x view, column by column. */
export function gridHomography(m, plane, at, width, height) {
  const clip = (i) => [m[i + 4 * plane.iu], m[i + 4 * plane.iv], m[i] * at[0] + m[i + 4] * at[1] + m[i + 8] * at[2] + m[i + 12]];
  const x = clip(0), y = clip(1), w = clip(3);
  return [x.map((c, i) => ((c + w[i]) * width) / 2), y.map((c, i) => ((w[i] - c) * height) / 2), w];
}

export function invert3([[a, b, c], [d, e, f], [g, h, i]]) {
  const A = e * i - f * h, B = f * g - d * i, C = d * h - e * g;
  const det = a * A + b * B + c * C;
  if (!det || !Number.isFinite(det)) return null;
  return [[A, c * h - b * i, b * f - c * e], [B, a * i - c * g, c * d - a * f], [C, b * g - a * h, a * e - b * d]].map((r) => r.map((x) => x / det));
}

/** (u, v) on the screen: [x, y, w]; w <= 0 is behind the camera. */
export function gridProject(H, u, v) {
  const [x, y, w] = H.map((r) => r[0] * u + r[1] * v + r[2]);
  return [x / w, y / w, w];
}

/** The part of a line of the plane inside `box` ([left, top, right, bottom], px) and nearer than depth
 *  `far`: [from, to] along it, or null. `along` 0: a line along u at v = `c`; 1: along v at u = `c`.
 *  (Every bound is linear in the place along the line once multiplied by w.) */
export function lineRange(H, along, c, box, far = Infinity) {
  const [X, Y, W] = H.map((r) => [r[along], r[1 - along] * c + r[2]]);
  let lo = -Infinity, hi = Infinity;
  const keep = (k, d) => {
    if (k > 0) lo = Math.max(lo, -d / k);
    else if (k < 0) hi = Math.min(hi, -d / k);
    else if (d < 0) hi = -Infinity;
  };
  const less = (a, q) => [a[0] - q * W[0], a[1] - q * W[1]];
  const neg = (a) => [-a[0], -a[1]];
  keep(W[0], W[1] - 1e-9);
  keep(...less(X, box[0]));
  keep(...neg(less(X, box[2])));
  keep(...less(Y, box[1]));
  keep(...neg(less(Y, box[3])));
  if (Number.isFinite(far)) keep(-W[0], far - W[1]);
  return hi > lo && Number.isFinite(lo) && Number.isFinite(hi) ? [lo, hi] : null;
}

const smooth = (a, b, x) => {
  const t = Math.max(0, Math.min(1, (x - a) / (b - a)));
  return t * t * (3 - 2 * t);
};

/** The numbers along one line of the plane: [{ value, text, x, y, alpha, step }]. Steps of 1, 5, 10,
 *  50...: each of them is in every finer one, so a number stays where it is as finer ones come in
 *  between, and none is nearer its neighbour than its text needs. `origin`: where 0 is along the line;
 *  `width(text)`: its px. */
export function axisNumbers(H, along, c, origin, box, far, width) {
  const range = lineRange(H, along, c, box, far);
  if (!range) return [];
  const at = (t) => (along ? gridProject(H, c, t) : gridProject(H, t, c));
  const p = at(range[0]), q = at(range[1]);
  const len = Math.hypot(q[0] - p[0], q[1] - p[1]);
  if (!(len > 1)) return [];
  const dx = Math.abs(q[0] - p[0]) / len, dy = Math.abs(q[1] - p[1]) / len;
  // (a step is `k step / w^2` px long where the depth is w)
  const k = (len * p[2] * q[2]) / (range[1] - range[0]);
  const near = Math.min(p[2], q[2]);
  const out = new Map();
  // from steps longer than the view down to those too short for their text where the view is nearest
  for (let e = Math.ceil(Math.log10(range[1] - range[0])) + 1; e > -7; e--) {
    let any = false;
    for (const step of [5 * 10 ** e, 10 ** e]) {
      const big = Math.max(Math.abs(range[0] - origin), Math.abs(range[1] - origin));
      const text = `-${gridText(Math.ceil(big / step) * step, step)}`;
      const need = Math.max(30, Math.min((width(text) + 14) / Math.max(dx, 1e-6), 24 / Math.max(dy, 1e-6)));
      if ((k * step) / near ** 2 < need) continue;
      any = true;
      const r = lineRange(H, along, c, box, Math.min(far, Math.sqrt((k * step) / need)));
      if (!r) continue;
      for (let i = Math.ceil((r[0] - origin) / step - 1e-9); i <= (r[1] - origin) / step + 1e-9; i++) {
        const value = i * step, name = gridText(value, step);
        if (out.has(name)) continue;
        const [x, y, w] = at(origin + value);
        out.set(name, { value: +name, text: name, x, y, step, alpha: value === 0 ? 1 : smooth(need, 1.25 * need, (k * step) / w ** 2) });
      }
    }
    if (!any && 10 ** e < range[1] - range[0]) break;
  }
  return [...out.values()];
}

/** Where the numbers go: [{ along, c, side, pinned }], X's line at its place across it (`c`), Y's at
 *  its own. Beside the work and the axis, towards the viewer: `lo`, `hi` (u, v) is the work's box with
 *  the zero in it, `sides` the way out to the viewer across u and across v (1 or -1). Kept in the
 *  view (`pinned`): no further out than it shows across its middle. */
export function numberLines(H, lo, hi, sides, box, far) {
  return [0, 1].map((along) => {
    const k = 1 - along, side = sides[k];
    const want = side > 0 ? hi[k] : lo[k];
    const r = lineRange(H, k, 0, box, far);
    // (a hair inside: a line on the very edge is in or out of the view by rounding)
    const in_ = r ? 1e-6 * (r[1] - r[0]) : 0;
    const c = r ? Math.max(r[0] + in_, Math.min(r[1] - in_, want)) : want;
    return { along, c, side, pinned: c !== want };
  });
}

const VERT = `#version 300 es
void main() { gl_Position = vec4(gl_VertexID == 1 ? 3.0 : -1.0, gl_VertexID == 2 ? 3.0 : -1.0, 0.0, 1.0); }`;
const FRAG = `#version 300 es
precision highp float;
uniform mat3 inv;       // px from the middle point to the plane (mm from there), times 1 / depth
uniform vec2 middle;    // that point on the screen (px)
uniform vec2 view;      // the canvas's height (its own pixels), its pixels a CSS px
uniform float steps[${LEVELS}];
uniform vec2 phase[${LEVELS}];  // the middle point's place between two lines of each step (0 to 1)
uniform vec2 zero;      // the work zero (mm from the middle point)
uniform vec3 fade;      // perspective: 1; the camera's height over the plane / the middle's depth
uniform vec4 ink;       // the lines' colour, the minor ones' strength
uniform float heavy;    // the heavier ones' strength
uniform vec3 inkU, inkV; // the axes'
out vec4 colour;
// how much of a pixel a line "d" px off and "w" px wide covers
vec2 cover(vec2 d, vec2 w) { return clamp(0.5 * w + 0.5 - d, 0.0, 1.0) * min(w, 1.0); }
void main() {
  vec2 p = vec2(gl_FragCoord.x, view.x - gl_FragCoord.y) / view.y - middle;
  vec3 q = inv * vec3(p, 1.0);
  if (q.z <= 0.0) discard;
  vec2 at = q.xy / q.z;
  // mm a CSS px, across each family of lines
  vec2 dx = (inv[0].xy - at * inv[0].z) / q.z, dy = (inv[1].xy - at * inv[1].z) / q.z;
  vec2 mm = vec2(length(vec2(dx.x, dy.x)), length(vec2(dx.y, dy.y)));
  float keep = fade.x > 0.5 ? smoothstep(0.06, 0.3, q.z) * smoothstep(0.03, 0.14, fade.y * q.z) : 1.0;
  if (keep <= 0.0) discard;
  vec2 a = vec2(0.0);
  // the first step shown here and the two over it, for each family: every line of a longer one is a line
  // of the third, as heavy already
  ivec2 first = ivec2(clamp(ceil(log(mm * ${MIN_PX.toFixed(1)} / steps[0]) / log(10.0)), 0.0, ${(LEVELS - 1).toFixed(1)}));
  for (int i = 0; i < 3; i++) {
    ivec2 k = min(first + i, ivec2(${LEVELS - 1}));
    vec2 size10 = vec2(steps[k.x], steps[k.y]);
    vec2 x = at / size10 + vec2(phase[k.x].x, phase[k.y].y);
    vec2 px = size10 / mm;
    vec2 d = abs(fract(x + 0.5) - 0.5) * px;
    vec2 size = log(px / ${MIN_PX.toFixed(1)}) / log(10.0);
    vec2 big = smoothstep(0.75, 1.3, size);
    vec2 s = smoothstep(0.0, 0.4, size) * mix(vec2(ink.a), vec2(heavy), big);
    a = max(a, s * cover(d * view.y, mix(vec2(1.0), vec2(1.3), big) * view.y));
  }
  float lines = max(a.x, a.y);
  vec4 c = vec4(ink.rgb, 1.0) * lines;
  vec2 ax = 0.85 * cover(abs(at - zero) / mm * view.y, vec2(1.6 * view.y));
  // (along u: where v is zero)
  c = mix(c, vec4(inkU, 1.0), ax.y);
  c = mix(c, vec4(inkV, 1.0), ax.x);
  colour = c * keep;
}`;

const hex = (h) => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16) / 255);
const AXES = ["X", "Y", "Z"];
// (the work zero's triad's colours, wcs.js; darker on a light ground)
const LOOK = {
  dark: { ink: "#c3cede", minor: 0.13, heavy: 0.34, text: "#d5dce8", halo: "rgba(30, 35, 45, 0.85)", axes: ["#e5686c", "#58b368", "#5b9dff"] },
  light: { ink: "#33465f", minor: 0.13, heavy: 0.36, text: "#2b3a4e", halo: "rgba(240, 243, 247, 0.9)", axes: ["#c9373c", "#2f8043", "#2468c8"] },
};

/** The grid of the view `v` (getThree's: its camera, controls, groups, the work zero's axes), in
 *  `host`. `ground()`: the colour a person chose for the view's background, or "". Returns { draw(): call
 *  at each frame, costs nothing while nothing changed) }. What is written on the canvas, and where, is
 *  on the element too (`data-step`, mm; `data-numbers`: [axis, text, x, y] each, CSS px): a canvas does
 *  not say it. */
export function addViewGrid(v, host, ground) {
  const { THREE, renderer } = v;
  // (in a shadow root: the page's rules for the 3D view's own canvas, and whoever looks for that
  // canvas, do not meet these)
  const el = document.createElement("div");
  el.id = "viewGrid";
  el.setAttribute("aria-hidden", "true");
  const root = el.attachShadow({ mode: "open" });
  root.innerHTML = "<style>canvas { position: absolute; inset: 0; width: 100%; height: 100%; pointer-events: none; } canvas:first-of-type { z-index: -1; }</style><canvas></canvas><canvas></canvas>";
  host.appendChild(el);
  const [lines, text] = root.querySelectorAll("canvas");
  const pen = text.getContext("2d");
  const scheme = window.matchMedia("(prefers-color-scheme: dark)");
  let gl = null, at = null, last = "";

  function start() {
    gl = lines.getContext("webgl2", { alpha: true, antialias: false, depth: false, stencil: false });
    if (!gl) return;
    const prog = gl.createProgram();
    for (const [type, src] of [[gl.VERTEX_SHADER, VERT], [gl.FRAGMENT_SHADER, FRAG]]) {
      const s = gl.createShader(type);
      gl.shaderSource(s, src);
      gl.compileShader(s);
      gl.attachShader(prog, s);
    }
    gl.linkProgram(prog);
    if (!gl.getProgramParameter(prog, gl.LINK_STATUS)) {
      if (!gl.isContextLost()) console.warn(`the view's grid is not drawn: ${gl.getProgramInfoLog(prog)}`);
      gl = null;
      return;
    }
    gl.useProgram(prog);
    at = Object.fromEntries(["inv", "middle", "view", "steps", "phase", "zero", "fade", "ink", "heavy", "inkU", "inkV"].map((n) => [n, gl.getUniformLocation(prog, n)]));
    last = "";
  }
  lines.addEventListener("webglcontextlost", (ev) => {
    ev.preventDefault();
    gl = null;
  });
  lines.addEventListener("webglcontextrestored", start);
  start();
  document.fonts?.ready.then(() => (last = ""));

  const box3 = new THREE.Box3(), one = new THREE.Box3(), dir = new THREE.Vector3(), m4 = new THREE.Matrix4();
  /** The box round the stock, its vise and the part, the work zero in it: [low corner, high corner]
   *  (the work zero alone with none of them). */
  function work(zero) {
    box3.makeEmpty();
    for (const k of ["stock", "jaws", "part"]) for (const o of v.groups[k]?.children || []) if (!o.userData.guide) box3.union(one.setFromObject(o));
    const floor = box3.isEmpty() ? zero[2] : box3.min.z;
    box3.expandByPoint(v.axes.position);
    return { lo: box3.min.toArray(), hi: box3.max.toArray(), floor };
  }

  function draw() {
    const cam = v.camera, px = renderer.getPixelRatio();
    const W = renderer.domElement.width, H = renderer.domElement.height;
    if (!gl || !W || !H) return;
    const zero = v.axes.position.toArray();
    const { lo, hi, floor } = work(zero);
    cam.updateMatrixWorld();
    const own = ground();
    const dark = own ? hex(own).reduce((s, c, i) => s + c * [0.3, 0.59, 0.11][i], 0) < 0.5 : scheme.matches;
    m4.multiplyMatrices(cam.projectionMatrix, cam.matrixWorldInverse);
    // (rounded, far below a pixel: the controls round the camera's place a little, ~1e-14 mm, on each of the
    // ~110 frames after a view is framed, and the grid was drawn again on every one)
    const near = (a) => a.map((x) => Math.round(x * 1e9));
    const key = [W, H, px, near(zero), near(lo), near(hi), near([floor]), near(m4.elements), near(v.controls.target.toArray()), own, dark].join();
    if (key === last) return;
    last = key;
    if (lines.width !== W || lines.height !== H) for (const c of [lines, text]) Object.assign(c, { width: W, height: H });
    const w = W / px, h = H / px;
    gl.viewport(0, 0, W, H);
    gl.clearColor(0, 0, 0, 0);
    gl.clear(gl.COLOR_BUFFER_BIT);
    pen.setTransform(px, 0, 0, px, 0, 0);
    pen.clearRect(0, 0, w, h);
    delete el.dataset.step;
    el.dataset.numbers = "[]";

    const ortho = !!cam.isOrthographicCamera;
    cam.getWorldDirection(dir);
    const d = dir.toArray(), eye = cam.position.toArray();
    const plane = gridPlane(ortho, d, zero, floor);
    const { iu, iv, n } = plane;
    // the plane's point in the middle of the view; with the view along the plane or past its edge, the
    // one under what the view turns about
    const target = v.controls.target.toArray();
    const t = (plane.origin[n] - eye[n]) / d[n];
    const reach = 4 * Math.hypot(...target.map((c, i) => c - eye[i]));
    const mid = ortho || (t > 0 && t < reach) ? eye.map((c, i) => c + t * d[i]) : target;
    mid[n] = plane.origin[n];
    const Hm = gridHomography(m4.elements, plane, mid, w, h);
    const depth = Hm[2][2];
    if (!(depth > 1e-9)) return;
    const c = [Hm[0][2] / depth, Hm[1][2] / depth];
    // (counted from the middle point, its depth as 1: small numbers for the shader's)
    const inv = invert3([0, 1].map((i) => Hm[i].map((x, k) => (x - c[i] * Hm[2][k]) / depth)).concat([Hm[2].map((x) => x / depth)]));
    if (!inv) return;
    const mm = [0, 1].map((i) => Math.hypot(inv[i][0], inv[i][1]));
    const step = gridStep(Math.min(...mm));
    const from = [zero[iu] - mid[iu], zero[iv] - mid[iv]];
    const steps = Array.from({ length: LEVELS }, (_, i) => step * 10 ** (i - 2));
    const look = LOOK[dark ? "dark" : "light"];
    gl.uniformMatrix3fv(at.inv, true, inv.flat());
    gl.uniform2f(at.middle, ...c);
    gl.uniform2f(at.view, H, px);
    gl.uniform1fv(at.steps, steps);
    gl.uniform2fv(at.phase, steps.flatMap((s) => from.map((f) => -f / s - Math.floor(-f / s))));
    gl.uniform2f(at.zero, ...from);
    gl.uniform3f(at.fade, ortho ? 0 : 1, Math.abs(eye[n] - plane.origin[n]) / depth, 0);
    gl.uniform4f(at.ink, ...hex(look.ink), look.minor);
    gl.uniform1f(at.heavy, look.heavy);
    gl.uniform3f(at.inkU, ...hex(look.axes[iu]));
    gl.uniform3f(at.inkV, ...hex(look.axes[iv]));
    gl.drawArrays(gl.TRIANGLES, 0, 3);
    // (in a face view: below and left of the work, whichever way round it is seen)
    const sides = [iu, iv].map((k, i) => {
      const [x, y] = [Hm[0][i], Hm[1][i]];
      return (ortho ? (Math.abs(y) > Math.abs(x) ? y > 0 : x < 0) : 2 * eye[k] > lo[k] + hi[k]) ? 1 : -1;
    });
    const edges = [lo, hi].map((p) => [p[iu] - mid[iu], p[iv] - mid[iv]]);
    el.dataset.step = step;
    el.dataset.numbers = JSON.stringify(numbers(Hm, from, edges, sides, [iu, iv], w, h, depth, look, ortho ? null : Math.abs(eye[n] - plane.origin[n])));
  }

  /** The numbers and the axes' names, on the 2D canvas. `height`: the camera's over the plane. */
  function numbers(Hm, from, [lo, hi], sides, names, w, h, depth, look, height) {
    // (room for the text at the sides, and for the toolbar at the bottom)
    const box = [46, 22, w - 46, h - 78];
    // as far as the lines go: see the shader's `keep`
    const far = height == null ? Infinity : Math.min(depth / 0.12, height / 0.06);
    // (the view cube and its home button kept clear: [middle, middle, half its width, half its height])
    const out = [], boxes = [[w - 70, 56, 74, 60]];
    pen.font = '500 11px "IBM Plex Sans", system-ui, sans-serif';
    pen.textAlign = "center";
    pen.textBaseline = "middle";
    pen.lineJoin = "round";
    const width = (s) => pen.measureText(s).width;
    const put = (s, x, y, alpha, colour) => {
      const a = width(s) / 2 + 3;
      if (alpha < 0.02 || boxes.some((b) => Math.abs(b[0] - x) < b[2] + a && Math.abs(b[1] - y) < b[3] + 7.5)) return false;
      boxes.push([x, y, a, 7.5]);
      pen.globalAlpha = alpha;
      pen.lineWidth = 3;
      pen.strokeStyle = look.halo;
      pen.strokeText(s, x, y);
      pen.fillStyle = colour;
      pen.fillText(s, x, y);
      return true;
    };
    const on = numberLines(Hm, lo, hi, sides, box, far);
    const all = on.map((l) => {
      const r = lineRange(Hm, l.along, l.c, box, far);
      if (!r) return null;
      const at = (t, c = l.c) => (l.along ? gridProject(Hm, c, t) : gridProject(Hm, t, c));
      const p = at(r[0]), q = at(r[1]), len = Math.hypot(q[0] - p[0], q[1] - p[1]);
      if (!(len > 1)) return null;
      // the text stands off the line, on its side away from the work
      let nx = -(q[1] - p[1]) / len, ny = (q[0] - p[0]) / len;
      const m = (r[0] + r[1]) / 2, o = at(m), e = at(m, l.c + l.side * 1e-3 * (r[1] - r[0]));
      if (nx * (e[0] - o[0]) + ny * (e[1] - o[1]) < 0) [nx, ny] = [-nx, -ny];
      return { ...l, end: q, nx, ny };
    });
    // the axes' names and the unit first: at the far end of each
    for (const l of all) {
      if (!l) continue;
      const k = names[l.along], s = `${AXES[k]} mm`;
      const a = Math.abs(l.nx) * (width(s) / 2 + 6) + Math.abs(l.ny) * 11;
      put(s, l.end[0] + l.nx * a, l.end[1] + l.ny * a, 1, look.axes[k]);
    }
    for (const l of all) {
      if (!l) continue;
      for (const q of axisNumbers(Hm, l.along, l.c, from[l.along], box, far, width)) {
        const a = Math.abs(l.nx) * (width(q.text) / 2 + 9) + Math.abs(l.ny) * 14;
        if (!put(q.text, q.x + l.nx * a, q.y + l.ny * a, q.alpha, look.text)) continue;
        // its tick, from the line to it
        pen.strokeStyle = look.text;
        pen.lineWidth = 1;
        pen.beginPath();
        pen.moveTo(q.x, q.y);
        pen.lineTo(q.x + 5 * l.nx, q.y + 5 * l.ny);
        pen.stroke();
        out.push([AXES[names[l.along]], q.text, +q.x.toFixed(1), +q.y.toFixed(1)]);
      }
    }
    pen.globalAlpha = 1;
    return out;
  }

  return { draw };
}
