// (EVALUATION, branch eval/matleft-surface-bake-v5) The surface bake (web/gpu/bake.js) measured: Material left
// turned on (the time to the first picture and which it was, the bake's levels, the exact picture whole), an
// orbit (frame times, then the settle), the bake against the exact picture at rest (each pixel's material
// left, mm), the Surface finish the same, and the bake's scallop against `marcam surface-finish --sites`
// site by site. `--off`: the same with the bake off (`__marcam.surfaceBake = false`), the baseline.
//
//   MARCAM_E2E_GPU=1 node web/tests/surface_bake.mjs --project <file | example> [--off] [--sites <json>]
//       [--size 1400x900 [--dsf 2]] [--out <dir>] [--name <file>] [--no-finish] [--assert] [--url <page>]
//       [--wheel-ms 4000] [--wheel-finish-ms <ms>] [--knurl [--diag]] [--patchwork [--rounds done] [--borders v2,0.5/0.1/0,...]] [--res <0.2 to 1>] [--cputail 0]
//       [--settle [--reps 2] [--during first] [--redraw always]]
//
// --knurl (the knob) and --patchwork (Mar's impeller): the user's eye on the page's screenshots, one view three
// ways (while it turns, the exact picture at rest, the moving view's picture held): docs/gpu.md, "The check".
// --settle: how long the view takes to come to rest after an orbit, the bake on and off and the CPU hand-off on
// and off in one page, from the same view each time (which goes first turned about each time), with what the
// picture's job was at frame by frame; then, Surface finish turned on, the same while the scallop's sites are
// measured, the picture first against a GPU batch each in turn (--during first: never in turn). --redraw always:
// the bake's mesh drawn each frame while it stands at rest, as before.
// --res: Material left's Resolution slider (the share of the view's pixels along a side cast at rest);
// --cputail 0: the CPU hand-off of the last rays off (it is on by default).
//
// --assert (the knob, CI has no GPU: run by hand): the bake shown first, done, drawn while the view moves,
// the exact picture back at rest, the bake within 0.02 mm of it on 95 pixels in 100.
// --complete --assert: the bake's progress ring in the view while each bake is made and gone after, nothing of the
// bake drawn before all of it is made (docs/gpu.md, "Fifth version").
// Needs the GPU (the PC test lock; on chug the llm-server idle: exit 87 when it generated meanwhile).
import { mkdirSync, writeFileSync, existsSync, readFileSync } from "node:fs";
import { inflateSync } from "node:zlib";
import { join, resolve } from "node:path";
import { endTiming } from "./gpu_guard.mjs";
import { sleep, startApp, waitFor } from "./harness.mjs";

const arg = (k, d) => (process.argv.includes(k) ? process.argv[process.argv.indexOf(k) + 1] : d);
const has = (k) => process.argv.includes(k);
const project = arg("--project", "knob");
const out = resolve(arg("--out", "."));
const name = arg("--name", has("--off") ? "surface_bake_off" : "surface_bake");
const [W, H] = arg("--size", "").split("x").map(Number);
const sitesFile = arg("--sites", "");
const flags = arg("--flags", "");
mkdirSync(out, { recursive: true });
const T0 = Date.now();
const say = (w) => process.stderr.write(`[${((Date.now() - T0) / 1000).toFixed(0)} s] ${w}\n`);
if (!process.env.MARCAM_E2E_GPU) throw new Error("needs the real GPU: MARCAM_E2E_GPU=1");
const app = await startApp(arg("--url", "") ? { url: arg("--url") } : {});
const { js, S } = app;
if (W && H) await S("Emulation.setDeviceMetricsOverride", { width: W, height: H, deviceScaleFactor: Number(arg("--dsf", "1")), mobile: false });
const R = { project, off: has("--off"), stages: {} };
const fails = [];
// (a page function's answer, awaited there)
const call = async (expr) => JSON.parse(await js(`JSON.stringify((await ${expr}) ?? null)`));
const shot = async (n) => {
  const { data } = await S("Page.captureScreenshot", { format: "png" });
  const buf = Buffer.from(data, "base64");
  writeFileSync(join(out, `${name}-${n}.png`), buf);
  return png(buf);
};
// a PNG's pixels (usereye.mjs's)
function png(buf) {
  let p = 8, w = 0, h = 0, ct = 0;
  const idat = [];
  while (p < buf.length) {
    const len = buf.readUInt32BE(p), type = buf.toString("ascii", p + 4, p + 8), data = buf.subarray(p + 8, p + 8 + len);
    if (type === "IHDR") [w, h, ct] = [data.readUInt32BE(0), data.readUInt32BE(4), data[9]];
    else if (type === "IDAT") idat.push(data);
    p += 12 + len;
  }
  const bpp = ct === 6 ? 4 : 3, raw = inflateSync(Buffer.concat(idat)), px = Buffer.alloc(w * h * bpp), stride = w * bpp;
  for (let y = 0; y < h; y++) {
    const f = raw[y * (stride + 1)], row = raw.subarray(y * (stride + 1) + 1, (y + 1) * (stride + 1));
    for (let x = 0; x < stride; x++) {
      const a = x >= bpp ? px[y * stride + x - bpp] : 0, b = y > 0 ? px[(y - 1) * stride + x] : 0, c = x >= bpp && y > 0 ? px[(y - 1) * stride + x - bpp] : 0;
      let v = row[x];
      if (f === 1) v += a;
      else if (f === 2) v += b;
      else if (f === 3) v += (a + b) >> 1;
      else if (f === 4) {
        const pp = a + b - c, pa = Math.abs(pp - a), pb = Math.abs(pp - b), pc = Math.abs(pp - c);
        v += pa <= pb && pa <= pc ? a : pb <= pc ? b : c;
      }
      px[y * stride + x] = v & 255;
    }
  }
  return { w, h, bpp, px };
}
// The fine detail of a picture of the view (`rect`: the canvas on the page, less the legend's and the buttons'
// margins): each pixel's brightness less the mean of the 5 x 5 round it, over the stock's pixels well inside its
// outline (coloured, and the pixels 4 round it coloured: no silhouette, no background grid). A knurl's grooves
// are such detail; so is a moire.
function detail(img, rect) {
  const { w, bpp, px } = img, [x0, y0, x1, y1] = rect, W = x1 - x0, H = y1 - y0;
  const lum = new Float32Array(W * H), col = new Uint8Array(W * H);
  for (let y = 0; y < H; y++)
    for (let x = 0; x < W; x++) {
      const o = ((y + y0) * w + x + x0) * bpp, r = px[o], g = px[o + 1], b = px[o + 2];
      lum[y * W + x] = 0.299 * r + 0.587 * g + 0.114 * b;
      col[y * W + x] = Math.max(r, g, b) - Math.min(r, g, b) > 40 ? 1 : 0;
    }
  const hp = new Float32Array(W * H), inside = new Uint8Array(W * H);
  let n = 0, ss = 0;
  for (let y = 4; y < H - 4; y++)
    for (let x = 4; x < W - 4; x++) {
      let all = 1;
      for (let j = -4; j <= 4 && all; j += 2) for (let i = -4; i <= 4; i += 2) if (!col[(y + j) * W + x + i]) { all = 0; break; }
      if (!all) continue;
      inside[y * W + x] = 1;
      let s = 0;
      for (let j = -2; j <= 2; j++) for (let i = -2; i <= 2; i++) s += lum[(y + j) * W + x + i];
      const v = (hp[y * W + x] = lum[y * W + x] - s / 25);
      n++;
      ss += v * v;
    }
  return { W, H, hp, inside, n, rms: +(n ? Math.sqrt(ss / n) : 0).toFixed(2) };
}
// Two pictures of one view: how alike their fine detail is where both show the stock (corr 1: the same grooves in
// the same places; 0: unrelated), the share of those pixels where `b` has detail (over 10 of 255) and `a` is smooth
// (under 3): what `b` draws that is not there (extra), and the other way round (lost).
function alike(a, b) {
  let n = 0, ab = 0, aa = 0, bb = 0, extra = 0, lost = 0;
  for (let i = 0; i < a.hp.length; i++) {
    if (!a.inside[i] || !b.inside[i]) continue;
    n++;
    ab += a.hp[i] * b.hp[i];
    aa += a.hp[i] * a.hp[i];
    bb += b.hp[i] * b.hp[i];
    if (Math.abs(b.hp[i]) > 10 && Math.abs(a.hp[i]) < 3) extra++;
    if (Math.abs(a.hp[i]) > 10 && Math.abs(b.hp[i]) < 3) lost++;
  }
  return { n, corr: +(ab / Math.sqrt(aa * bb || 1)).toFixed(3), rmsA: +Math.sqrt(aa / (n || 1)).toFixed(2), rmsB: +Math.sqrt(bb / (n || 1)).toFixed(2), extra: +(extra / (n || 1)).toFixed(4), lost: +(lost / (n || 1)).toFixed(4) };
}

// Two pictures of one view, the stock's pixels: the share whose colours are over 48 of 255 apart in a channel.
function coloursApart(a, b, rect, mask) {
  const [x0, y0, x1, y1] = rect;
  let n = 0, apart = 0;
  for (let y = y0; y < y1; y++)
    for (let x = x0; x < x1; x++) {
      if (!mask.at(x, y) || !mask.at(x - 2, y) || !mask.at(x + 2, y) || !mask.at(x, y - 2) || !mask.at(x, y + 2)) continue;
      const o = (y * a.w + x) * a.bpp, q = (y * b.w + x) * b.bpp;
      n++;
      if (Math.max(Math.abs(a.px[o] - b.px[q]), Math.abs(a.px[o + 1] - b.px[q + 1]), Math.abs(a.px[o + 2] - b.px[q + 2])) > 48) apart++;
    }
  return { n, apart: +(apart / (n || 1)).toFixed(4) };
}
// The Surface finish's colours in two pictures of one view: each of the part's pixels given the legend's colour it is
// nearest (by hue: the lighting changes how bright; 0 to 5 the bins, 6 the uncut's grey), where either picture is
// coloured: the share with the same colour, within one bin, two or more bins apart (grey against a colour counted so),
// grey in `b` alone (greyOnly) and in `a` alone (greyLost): the two sides of a smear over a border of the uncut.
const FIN_LEGEND = ["#2b6cb0", "#14a3c7", "#4caf50", "#e5c22e", "#f08a24", "#d0312d"]; // (exact.js FINISH_COLORS)
function finAlike(a, b, rect, mask) {
  const leg = FIN_LEGEND.map((h) => hue(...[1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16))));
  const cls = (img, o) => {
    const r = img.px[o], g = img.px[o + 1], bl = img.px[o + 2], mx = Math.max(r, g, bl), mn = Math.min(r, g, bl);
    if (mx - mn < 0.25 * mx) return 6;
    const h = hue(r, g, bl);
    let best = 0, bd = 9;
    leg.forEach((l, i) => { const d = Math.min(Math.abs(l - h), 360 - Math.abs(l - h)); if (d < bd) { bd = d; best = i; } });
    return best;
  };
  const [x0, y0, x1, y1] = rect, c = { n: 0, same: 0, within1: 0, far: 0, greyOnly: 0, greyLost: 0, greyBoth: 0, classesA: [0, 0, 0, 0, 0, 0, 0], classesB: [0, 0, 0, 0, 0, 0, 0] };
  for (let y = y0; y < y1; y++)
    for (let x = x0; x < x1; x++) {
      // (the stock's pixels in the exact picture, less its outline's)
      if (!mask.at(x, y) || !mask.at(x - 2, y) || !mask.at(x + 2, y) || !mask.at(x, y - 2) || !mask.at(x, y + 2)) continue;
      const o = (y * a.w + x) * a.bpp, ca = cls(a, o), cb = cls(b, (y * b.w + x) * b.bpp);
      // (grey in both, the uncut bar mostly: agreed, and not counted, or the bar would be most of the part)
      if (ca === 6 && cb === 6) { c.greyBoth++; continue; }
      c.n++;
      c.classesA[ca]++;
      c.classesB[cb]++;
      if (ca === cb) c.same++;
      if (ca === cb || (ca < 6 && cb < 6 && Math.abs(ca - cb) <= 1)) c.within1++;
      else c.far++;
      if (cb === 6 && ca < 6) c.greyOnly++;
      if (ca === 6 && cb < 6) c.greyLost++;
    }
  const n = c.n || 1;
  return { ...c, same: +(c.same / n).toFixed(3), within1: +(c.within1 / n).toFixed(3), far: +(c.far / n).toFixed(3), greyOnly: +(c.greyOnly / n).toFixed(3), greyLost: +(c.greyLost / n).toFixed(3) };
}
function hue(r, g, b) {
  const mx = Math.max(r, g, b), mn = Math.min(r, g, b), d = mx - mn || 1;
  const h = mx === r ? ((g - b) / d) % 6 : mx === g ? (b - r) / d + 2 : (r - g) / d + 4;
  return (h * 60 + 360) % 360;
}
// (the checks' limits: see docs/gpu.md, "the knurl and the patchwork")
const KNURL_RMS = 1.5, KNURL_CORR = 0.5, KNURL_CORR_RES = 0.4, MOIRE_MOST = 0.02, COLOUR_MOST = 0.1, FIN_SAME = 0.6, FIN_FAR = 0.2, FIN_GREY = 0.05;

// in the page: the recorder, the orbit, the comparisons
const PAGE = `(() => {
  const M = () => window.__marcam.state.machining;
  const frame = () => new Promise((r) => requestAnimationFrame(() => r(performance.now())));
  const stats = (a) => { if (!a.length) return null; const s = [...a].sort((x, y) => x - y); const q = (p) => +s[Math.min(s.length - 1, Math.floor(s.length * p))].toFixed(4); return { n: s.length, p50: q(0.5), p90: q(0.9), p95: q(0.95), p99: q(0.99), worst: +s[s.length - 1].toFixed(4) }; };
  const B = (window.__bk = { stats });
  // (when the WebGL context was lost, if it was: ms since this was set up)
  { const c = window.__marcam.state.three.renderer.domElement, t0 = performance.now(); B.lost = null; c.addEventListener("webglcontextlost", () => { B.lost ??= Math.round(performance.now() - t0); }); B.t0 = t0; }
  B.turn = (rad) => { const v = window.__marcam.state.three; const T = v.controls.target.clone(); v.camera.position.sub(T).applyAxisAngle(new v.THREE.Vector3(0, 0, 1), rad).add(T); v.controls.update(); window.__marcam.kickView?.(); };
  // what is seen from a toggle on, a frame at a time, until the exact picture is whole and the bake done
  B.watch = async (toggle, want) => {
    const t0 = performance.now(), ev = {}, gaps = [];
    window.__marcam.machining.toggle(toggle);
    let last = await frame();
    for (let i = 0; i < 200000; i++) {
      const t = await frame();
      gaps.push(t - last); last = t;
      const m = M(), ex = m.exact, bk = m.bake, at = Math.round(t - t0);
      if (!ex) continue;
      const fin = want === "finish";
      // (the moving view's own picture in the view: the bake's colours on a mesh, not rays)
      if (m.meshShown && (!fin || bk?.finMesh?.visible || m.exactMesh?.bake?.on.value === 2)) ev.bakeShown ??= at;
      if (ex.quad.visible && (!fin || ex.finishShown)) ev.exactShown ??= at;
      if (ex.complete && !m.busy && (!fin || ex.finishCurrent || ex.finishFailed)) ev.exactWhole ??= at;
      if (bk?.ready(false)) ev.bakeFirstLevel ??= at;
      if (fin && bk?.ready(true)) ev.bakeFirstFinish ??= at;
      if ((bk?.whole ?? bk?.done) && (!fin || bk.wantFinish)) ev.bakeDone ??= at;
      if (bk?.failed) ev.bakeFailed = bk.failed;
      // (the bake's progress ring: in the view, the percents it tells, whether it stands once all is made ("late"), and
      // whether the mesh is drawn in the bake's colours before all is made ("early": only with ?bakeearly=1 or ?bakefirst)
      {
        const w = (ev.wheel ??= { frames: 0, seen: 0, pcts: [], late: 0, early: 0, shownAt: null, goneAt: null });
        const el = document.getElementById("bakeRing"), vis = !!el && !el.classList.contains("hidden") && !!el.offsetParent;
        const made = !!bk && bk.progress(fin) >= 1;
        w.frames++;
        if (vis) { w.seen++; w.shownAt ??= at; w.goneAt = null; const p = +el.dataset.pct; if (w.pcts[w.pcts.length - 1] !== p) w.pcts.push(p); if (made) w.late++; } else if (w.seen) w.goneAt ??= at;
        if ((m.exactMesh?.bake?.on.value === 1 || m.exactMesh?.bake?.on.value === 2) && m.exactMesh.group.visible && !made) w.early++;
      }
      const bakeEnd = window.__marcam.surfaceBake === false || (!!bk && (!!bk.failed || ((bk.whole ?? bk.done) && (!fin || bk.wantFinish))));
      if (ev.exactWhole != null && bakeEnd && t - t0 > 500) break;
      if (B.lost != null) { ev.lost = true; break; }
      if (t - t0 > 1200000) { ev.timedOut = true; break; }
    }
    // (the ring a moment after: gone)
    await new Promise((r) => setTimeout(r, 700));
    if (ev.wheel) { const el = document.getElementById("bakeRing"); ev.wheel.shownAfter = !!el && !el.classList.contains("hidden") && !!el.offsetParent; }
    ev.first = Math.min(ev.bakeShown ?? Infinity, ev.exactShown ?? Infinity);
    ev.firstWas = ev.first === Infinity ? null : ev.first === ev.bakeShown ? "bake" : "exact";
    const bk = M().bake;
    return { ev, frames: stats(gaps), over100: gaps.filter((g) => g > 100).length, log: bk?.log, baker: bk?.baker?.stats };
  };
  // (the view kept, and put back: the same view for each of the settles compared)
  B.keep = () => { const v = window.__marcam.state.three; B.kept = [v.camera.position.clone(), v.controls.target.clone(), v.camera.up.clone()]; };
  B.restore = () => { const v = window.__marcam.state.three; v.camera.position.copy(B.kept[0]); v.controls.target.copy(B.kept[1]); v.camera.up.copy(B.kept[2]); v.controls.update(); window.__marcam.kickView?.(); };
  B.orbit = async (n = 120, rad = 0.015) => {
    const ex = () => M().exact;
    await frame(); await frame();
    const orbit = []; let last = await frame(), bakeSeen = 0, quadSeen = 0;
    for (let i = 0; i < n; i++) { B.turn(rad); const t = await frame(); orbit.push(t - last); last = t; if (M().meshShown) bakeSeen++; if (ex().quad.visible) quadSeen++; }
    const t0 = performance.now(), post = [];
    // (where the settle's time goes: what the exact picture's job is at, frame by frame, as runs of one state)
    const tr = [], tl0 = (window.__marcam.exactTailLog || []).length;
    const what = () => { const e = ex(), j = e.job, b = e.batchOf; return [e.complete ? "whole" : j ? (j.resume ? j.resume.phase || "resume" : "cast") : e.mv ? "move" : "none", b == null ? "-" : typeof b === "string" ? b : "job", M().meshShown ? "mesh" : "rays", M().meshStill ? "still" : "moving"].join(" "); };
    for (let i = 0; i < 6000; i++) { const t = await frame(); post.push(t - last); last = t; const e = ex(); const w = what(), at = Math.round(t - t0); if (tr.length && tr[tr.length - 1][0] === w) { tr[tr.length - 1][2] = at; tr[tr.length - 1][3]++; } else tr.push([w, at, at, 1]); if (B.lost != null) break; if (e.complete && !M().busy && e.quad.visible && t - t0 > 300) break; }
    B.lastTrace = { runs: tr, tail: (window.__marcam.exactTailLog || []).slice(tl0), wholeMs: Math.round(ex().wholeMs ?? -1), tickTiles: ex().tickTiles, rt: [ex().prev?.rt.width, ex().prev?.rt.height] };
    return { trace: B.lastTrace, lostAt: B.lost, now: Math.round(performance.now() - B.t0), orbit: stats(orbit), orbitOver50: orbit.filter((g) => g > 50).length, bakeSeen, quadSeen, post: stats(post), settleMs: Math.round(performance.now() - t0), complete: !!ex().complete, quadBack: !!ex().quad.visible };
  };
  const readTarget = (rt, k, comps = 4) => {
    const v = window.__marcam.state.three, r = v.renderer, gl = r.getContext();
    const pv = gl.getParameter(gl.READ_FRAMEBUFFER_BINDING);
    gl.bindFramebuffer(gl.READ_FRAMEBUFFER, r.properties.get(rt).__webglFramebuffer);
    gl.readBuffer(gl.COLOR_ATTACHMENT0 + k);
    const px = new Float32Array(rt.width * rt.height * 4);
    gl.readPixels(0, 0, rt.width, rt.height, gl.RGBA, gl.FLOAT, px);
    gl.readBuffer(gl.COLOR_ATTACHMENT0);
    gl.bindFramebuffer(gl.READ_FRAMEBUFFER, pv);
    return px;
  };
  // the bake drawn for the view as it is, a number a pixel: (material left, overcut, not measured, 1), or with fin (scallop, uncut, measured, 1)
  const drawBake = (fin, w, h) => {
    const v = window.__marcam.state.three, THREE = v.THREE, r = v.renderer, bk = M().bake;
    const tgt = new THREE.WebGLRenderTarget(w, h, { type: THREE.FloatType });
    tgt.texture.minFilter = tgt.texture.magFilter = THREE.NearestFilter;
    const mat = new THREE.ShaderMaterial({ glslVersion: THREE.GLSL3,
      vertexShader: "in float aD; in vec4 aK; in float aF; in vec2 aG; out float vD; out vec3 vK; out vec3 vF; void main() { vD = aD; vK = aK.xyz; vF = vec3(aF, aG); gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0); }",
      fragmentShader: "in float vD; in vec3 vK; in vec3 vF; uniform int uFin; layout(location = 0) out highp vec4 o; void main() { if (vK.x > 0.5) discard; o = uFin == 2 ? vec4(vD, vF.y > 0.5 ? 1.0 : 0.0, vF.z > 0.5 ? 1.0 : 0.0, 1.0) : uFin == 1 ? vec4(vF.x, vF.y > 0.5 ? 1.0 : 0.0, vF.z > 0.5 ? 1.0 : 0.0, 1.0) : vec4(vD, vK.y > 0.5 ? 1.0 : 0.0, vK.z > 0.5 ? 1.0 : 0.0, 1.0); }",
      uniforms: { uFin: { value: fin === 2 ? 2 : fin ? 1 : 0 } } });
    // (the stock's mesh with the bake's values; the first version's: its own meshes on the part's surface)
    const old = !!bk.leftMesh || !!bk.finMesh;
    if (!old) { mat.vertexShader = "in float aLeft; in vec2 aLK; in float aF; in vec2 aG; out float vD; out vec3 vK; out vec3 vF; void main() { vD = aLeft; vK = vec3(0.0, aLK); vF = vec3(aF, aG); gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0); }"; }
    const meshes = old ? (fin ? [bk.finMesh] : [bk.leftMesh, bk.refineMesh].filter(Boolean)) : [...M().exactMesh.group.children];
    const grp = old ? bk.group : M().exactMesh.group;
    const sc = new THREE.Scene();
    const keep = meshes.map((x) => [x, x.material, x.visible, x.parent, x.matrix.clone(), x.matrixAutoUpdate]);
    const prev = r.getRenderTarget(), cc = r.getClearColor(new THREE.Color()), ca = r.getClearAlpha();
    grp.updateWorldMatrix(true, false);
    for (const x of meshes) { x.material = mat; x.visible = true; sc.add(x); x.matrixAutoUpdate = false; x.matrix.copy(grp.matrixWorld); }
    r.setRenderTarget(tgt); r.setClearColor(0x000000, 0); r.clear(true, true, false);
    r.render(sc, v.camera);
    const px = new Float32Array(w * h * 4);
    r.readRenderTargetPixels(tgt, 0, 0, w, h, px);
    for (const [x, m0, vis, par, mx, au] of keep) { x.material = m0; x.visible = vis; x.matrix.copy(mx); x.matrixAutoUpdate = au; par.add(x); }
    r.setRenderTarget(prev); r.setClearColor(cc, ca);
    tgt.dispose(); mat.dispose();
    return px;
  };
  const dOf = (w) => { if (!(w > 0.5)) return [0, 0]; if (w > 2.75) return [5, 0]; const base = w < 1.125 ? 1 : w < 1.3125 ? 1.25 : w < 1.5 ? 1.375 : 2; const d = (w - base) * 512; return d >= 14.5 ? [4, d] : d >= 14.125 ? [3, 0] : [1, d]; };
  // the bake against the exact picture at rest: each pixel's material left
  B.diffLeft = () => {
    const ex = M().exact, rt = ex.prev.rt, w = rt.width, h = rt.height;
    const ep = readTarget(rt, 1), bp = drawBake(false, w, h);
    const diffs = [], near = [];
    // (exactNear: the exact picture's stock within 0.45 mm of the part, what the bake's colours stand for;
    // exactFar and exactPast: stock that stands away from the part, or past its ends, which the stock's mesh
    // draws over the bake, not the bake itself)
    const c = { pixels: w * h, exactStock: 0, exactNear: 0, both: 0, nearNoBake: 0, onlyBake: 0, exactFar: 0, exactFarBakeUnder: 0, exactPast: 0, exactOvercut: 0, overcutBoth: 0, bakeOvercutOnly: 0, bakePastOnly: 0, over: { "0.005": 0, "0.01": 0, "0.02": 0, "0.05": 0 } };
    for (let i = 0; i < w * h; i++) {
      const [k, d] = dOf(ep[4 * i + 3]), b = bp[4 * i + 3] > 0.5;
      if (k === 0 || k === 5) { if (b) c.onlyBake++; continue; }
      c.exactStock++;
      if (k === 4) { c.exactPast++; continue; }
      if (k === 1 && d > 0.45) { c.exactFar++; if (b) c.exactFarBakeUnder++; continue; }
      c.exactNear++;
      if (!b) { c.nearNoBake++; continue; }
      c.both++;
      const bo = bp[4 * i + 1] > 0.5, bu = bp[4 * i + 2] > 0.5;
      if (k === 3) { c.exactOvercut++; if (bo) c.overcutBoth++; continue; }
      if (bo) { c.bakeOvercutOnly++; continue; }
      if (bu) { c.bakePastOnly++; continue; }
      const dd = Math.abs(bp[4 * i] - d);
      diffs.push(dd);
      for (const key in c.over) if (dd > +key) c.over[key]++;
    }
    return { ...c, diff: stats(diffs) };
  };
  // the same of the scallop: the bake's against the finish pass's picture
  B.diffFinish = () => {
    const ex = M().exact, f = ex.fin;
    if (!f || f.cur < 0) return { error: "no finish picture" };
    const rt = f.rts[f.cur], w = rt.width, h = rt.height;
    const ep = readTarget(rt, 0), bp = drawBake(true, w, h);
    const bins = [0.005, 0.01, 0.02, 0.05, 0.1], bin = (x) => { const i = bins.findIndex((b) => x <= b); return i < 0 ? 5 : i; };
    const c = { both: 0, sameBin: 0, binWithin1: 0, uncutBoth: 0, uncutExactOnly: 0, uncutBakeOnly: 0, exactMeasured: 0, bakeMeasured: 0, exactBins: [0, 0, 0, 0, 0, 0], bakeBins: [0, 0, 0, 0, 0, 0] };
    const diffs = [];
    for (let i = 0; i < w * h; i++) {
      const e = ep[4 * i + 3], b = bp[4 * i + 3] > 0.5 && bp[4 * i + 2] > 0.5;
      const eu = e >= 999, em = e >= 0 && !eu, bu = b && bp[4 * i + 1] > 0.5, bm = b && !bu;
      if (em) { c.exactMeasured++; c.exactBins[bin(e)]++; }
      if (bm) { c.bakeMeasured++; c.bakeBins[bin(bp[4 * i])]++; }
      if (eu && bu) c.uncutBoth++; else if (eu && bm) c.uncutExactOnly++; else if (bu && em) c.uncutBakeOnly++;
      if (!(em && bm)) continue;
      c.both++;
      const a = bin(e), q = bin(bp[4 * i]);
      if (a === q) c.sameBin++;
      if (Math.abs(a - q) <= 1) c.binWithin1++;
      diffs.push(Math.abs(e - bp[4 * i]));
    }
    return { ...c, diff: stats(diffs) };
  };
  // where the exact finish picture is grey (uncut) and the mesh coloured, and the other way about: the pixels by
  // the mesh's own material left there (mm, by its upper end), and by the exact picture's own
  B.greyWhy = () => {
    const ex = M().exact, f = ex.fin;
    if (!f || f.cur < 0) return { error: "no finish picture" };
    const rt = f.rts[f.cur], w = rt.width, h = rt.height, pr = ex.prev.rt;
    const ep = readTarget(rt, 0), bp = drawBake(2, w, h), xp = pr.width === w && pr.height === h ? readTarget(pr, 1) : null;
    const ends = [0.05, 0.1, 0.15, 0.2, 0.3, 0.45, 99], hist = () => ends.map(() => 0), put = (a, x) => { a[ends.findIndex((e) => x <= e)]++; };
    const c = { exactUncut: 0, exactCut: 0, lost: { n: 0, meshCut: 0, meshUnmeasured: 0, meshLeft: hist(), exactLeft: hist() }, only: { n: 0, meshLeft: hist(), exactLeft: hist() }, both: 0 };
    for (let i = 0; i < w * h; i++) {
      const e = ep[4 * i + 3], b = bp[4 * i + 3] > 0.5;
      if (!b) continue;
      const eu = e >= 999, em = e >= 0 && !eu, bmz = bp[4 * i + 2] > 0.5, bu = bmz && bp[4 * i + 1] > 0.5, xl = xp ? dOf(xp[4 * i + 3])[1] : -1;
      if (eu) c.exactUncut++; else if (em) c.exactCut++;
      if (eu && bu) c.both++;
      else if (eu) { c.lost.n++; if (bmz) c.lost.meshCut++; else c.lost.meshUnmeasured++; put(c.lost.meshLeft, bp[4 * i]); if (xp) put(c.lost.exactLeft, xl); }
      else if (bu && em) { c.only.n++; put(c.only.meshLeft, bp[4 * i]); if (xp) put(c.only.exactLeft, xl); }
    }
    return { ends, ...c };
  };
  // sites given (surface-finish --sites): measured by the bake's rays
  B.sites = async (sites) => {
    const bk = M().bake, n = sites.length, pos = new Float32Array(3 * n), fn = new Float32Array(3 * n);
    sites.forEach((s, i) => { pos.set(s.at, 3 * i); fn.set(s.normal, 3 * i); });
    const t0 = performance.now();
    const p = bk.measure(pos, fn);
    window.__marcam.kickView?.();
    const r = await p;
    const bins = [0.005, 0.01, 0.02, 0.05, 0.1], bin = (x) => { const i = bins.findIndex((b) => x <= b); return i < 0 ? 5 : i; };
    const c = { sites: n, ms: Math.round(performance.now() - t0), bothMeasured: 0, sameBin: 0, binWithin1: 0, uncutBoth: 0, uncutCliOnly: 0, uncutBakeOnly: 0, unseenCli: 0, unseenBake: 0, cliBins: [0, 0, 0, 0, 0, 0], bakeBins: [0, 0, 0, 0, 0, 0], hOver: { "0.001": 0, "0.002": 0, "0.005": 0 } };
    const dh = [], dlo = [], dhi = [], worst = [];
    sites.forEach((s, i) => {
      const seen = r.F[3 * i + 2] > 0.5, bu = seen && r.F[3 * i + 1] > 0.5, bh = seen && !bu ? r.F[3 * i] : null;
      const cliSeen = s.min_left != null && Number.isFinite(s.min_left);
      if (!cliSeen) c.unseenCli++;
      if (!seen) c.unseenBake++;
      if (s.uncut && bu) c.uncutBoth++; else if (s.uncut && seen) c.uncutCliOnly++; else if (bu && cliSeen) c.uncutBakeOnly++;
      if (s.h != null) c.cliBins[bin(s.h)]++;
      if (bh != null) c.bakeBins[bin(bh)]++;
      if (cliSeen && seen) { dlo.push(Math.abs(Math.max(s.min_left, 0) - Math.max(r.LH[2 * i], 0))); dhi.push(Math.abs(s.max_left - r.LH[2 * i + 1])); }
      if (s.h == null || bh == null) return;
      c.bothMeasured++;
      const d = Math.abs(s.h - bh);
      dh.push(d);
      for (const key in c.hOver) if (d > +key) c.hOver[key]++;
      if (bin(s.h) === bin(bh)) c.sameBin++;
      if (Math.abs(bin(s.h) - bin(bh)) <= 1) c.binWithin1++;
      worst.push([+d.toFixed(4), +s.h.toFixed(4), +bh.toFixed(4)]);
    });
    worst.sort((a, b) => b[0] - a[0]);
    return { ...c, dh: stats(dh), dMinLeft: stats(dlo), dMaxLeft: stats(dhi), worst: worst.slice(0, 8) };
  };
  // what the moving view draws: "bake" (the part's surface, coloured), "mesh" (the stock's mesh), null (rays)
  B.shown = () => { const m = M(), e = m.exact, x = m.exactMesh; return { moving: m.meshShown ? (m.bake && m.meshShown === m.bake.group ? "bake" : "mesh") : null, meshVisible: !!x?.group.visible, quad: !!e?.quad.visible, still: !!m.meshStill, complete: !!e?.complete, finish: !!e?.finishCurrent, log: (m.bake?.log || []).map((l) => l.kind + " " + l.h + (l.skipped ? " skipped" : "")).join(", "), meshH: x?.h ?? null }; };
  B.steps = async (n, rad) => { for (let i = 0; i < n; i++) { B.turn(rad); await frame(); } return B.shown(); };
  B.triad = (on) => { const o = window.__marcam.state.three.scene.getObjectByName("wcsTriad"); if (!o) return false; if (on) { delete o.visible; o.visible = true; } else Object.defineProperty(o, "visible", { get: () => false, set() {}, configurable: true }); window.__marcam.kickView?.(); return true; };
  // the view from near, as Mar looked at the knob: the camera this far (mm) from a point of the work (its own
  // coordinates), along a direction given in them
  B.pose = (at, dir, dist) => { const v = window.__marcam.state.three, w = v.groups.work; w.updateWorldMatrix(true, false); const T = w.localToWorld(new v.THREE.Vector3(...at)), d = new v.THREE.Vector3(...dir).transformDirection(w.matrixWorld); v.controls.target.copy(T); v.camera.position.copy(T).addScaledVector(d, dist); v.controls.update(); window.__marcam.kickView?.(); return true; };
  B.rect = () => { const r = document.getElementById("view3d").getBoundingClientRect(); return [Math.round(r.left) + 4, Math.round(r.top) + 50, Math.round(r.right) - 150, Math.round(r.bottom) - 80]; };
  // everything drawn in the view now: each visible mesh, what it is
  B.scene = () => {
    const v = window.__marcam.state.three, out = [];
    const vis = (o) => { for (let p = o; p; p = p.parent) if (!p.visible) return false; return true; };
    v.scene.traverse((o) => {
      if (!(o.isMesh || o.isLine || o.isPoints) || !vis(o)) return;
      const path = []; for (let p = o; p && p !== v.scene; p = p.parent) path.unshift(p.name || Object.keys(p.userData).join("+") || p.type);
      const mt = Array.isArray(o.material) ? o.material[0] : o.material;
      out.push({ path: path.join("/"), type: o.type, verts: o.geometry?.attributes?.position?.count, mat: mt?.type, depthTest: mt?.depthTest, depthWrite: mt?.depthWrite, transparent: mt?.transparent, opacity: mt?.opacity, offset: mt?.polygonOffset ? [mt.polygonOffsetFactor, mt.polygonOffsetUnits] : null, side: mt?.side, order: o.renderOrder });
    });
    const gl = v.renderer.getContext();
    return { meshes: out, near: v.camera.near, far: v.camera.far, ortho: !!v.camera.isOrthographicCamera, depthBits: gl.getParameter(gl.DEPTH_BITS), logDepth: !!v.renderer.capabilities.logarithmicDepthBuffer, dist: v.camera.position.distanceTo(v.controls.target) };
  };
  // (a variant for the moire: every mesh hidden whose path matches, or all but those; undone by B.unhide)
  B.hide = (re, invert) => { const v = window.__marcam.state.three, rx = new RegExp(re); B.hidden = []; v.scene.traverse((o) => { if (!(o.isMesh || o.isLine || o.isPoints)) return; const path = []; for (let p = o; p && p !== v.scene; p = p.parent) path.unshift(p.name || Object.keys(p.userData).join("+") || p.type); if (rx.test(path.join("/")) === !invert) { B.hidden.push(o); Object.defineProperty(o, "visible", { get: () => false, set() {}, configurable: true }); } }); window.__marcam.kickView?.(); return B.hidden.length; };
  B.unhide = () => { for (const o of B.hidden || []) { delete o.visible; o.visible = true; } B.hidden = []; window.__marcam.machining.applyLayers?.(); window.__marcam.kickView?.(); return true; };
  // the bake's finest level of material left, a millimetre of X at a time: its sites' kinds, their material
  // left (mean, deviation), and how many of its triangles' edges join samples over 0.1 mm apart in it
  B.slices = () => {
    const L = M().bake?.left; if (!L) return null;
    const { pos, index, d, kind } = L, by = new Map();
    const at = (x) => { const k = Math.floor(x); let s = by.get(k); if (!s) by.set(k, (s = { x: k, n: 0, sum: 0, sq: 0, kinds: [0, 0, 0, 0, 0, 0], edges: 0, jumps: 0, mixed: 0, none: { x: [1e9, -1e9], r: [1e9, -1e9] }, stock: { r: [1e9, -1e9] } })); return s; };
    const ext = (a, x) => { a[0] = +Math.min(a[0], x).toFixed(3); a[1] = +Math.max(a[1], x).toFixed(3); };
    for (let v = 0; v < d.length; v++) { const s = at(pos[3 * v]), r = Math.hypot(pos[3 * v + 1], pos[3 * v + 2]); s.n++; s.kinds[kind[v]]++; if (kind[v] === 1) { s.sum += d[v]; s.sq += d[v] * d[v]; ext(s.stock.r, r); } if (kind[v] === 0) { ext(s.none.x, pos[3 * v]); ext(s.none.r, r); } }
    for (let t = 0; t < index.length; t += 3) for (let e = 0; e < 3; e++) { const a = index[t + e], b = index[t + (e + 1) % 3], s = at(pos[3 * a]); s.edges++; if (kind[a] !== kind[b]) s.mixed++; else if (Math.abs(d[a] - d[b]) > 0.1) s.jumps++; }
    return { h: L.h, slices: [...by.values()].sort((a, b) => a.x - b.x).map((s) => { const n1 = s.kinds[1] || 1, mean = s.sum / n1; return { x: s.x, n: s.n, kinds: s.kinds, none: s.kinds[0] ? s.none : undefined, stockR: s.stock.r, mean: +mean.toFixed(4), sd: +Math.sqrt(Math.max(0, s.sq / n1 - mean * mean)).toFixed(4), jumps: +(s.jumps / (s.edges || 1)).toFixed(4), mixed: +(s.mixed / (s.edges || 1)).toFixed(4) }; }) };
  };
  // the moving view's surface against the exact picture's, a pixel at a time: how far apart the two points are
  // (mm), where both draw the stock. The moving view's: its visible meshes' own positions, drawn into a float target.
  B.diffShape = () => {
    const v = window.__marcam.state.three, THREE = v.THREE, r = v.renderer, m = M(), ex = m.exact, rt = ex.prev.rt, w = rt.width, h = rt.height, xm = m.exactMesh;
    const ep = readTarget(rt, 1);
    const tgt = new THREE.WebGLRenderTarget(w, h, { type: THREE.FloatType });
    tgt.texture.minFilter = tgt.texture.magFilter = THREE.NearestFilter;
    const farMin = xm?.far && xm.far.on.value > 0 && xm.far.min ? xm.far.min.value : -1e9;
    const mk = (pre, test) => new THREE.ShaderMaterial({ glslVersion: THREE.GLSL3, uniforms: { uMin: { value: farMin } },
      vertexShader: pre + " out vec3 vP; out float vX; void main() { vP = position; vX = " + test + "; gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0); }",
      fragmentShader: "in vec3 vP; in float vX; layout(location = 0) out highp vec4 o; void main() { if (vX > 0.5) discard; o = vec4(vP, 1.0); }" });
    const mats = { bake: mk("in vec4 aK;", "aK.x"), far: mk("in float aLeft; uniform float uMin;", "aLeft < uMin ? 1.0 : 0.0"), plain: mk("", "0.0") };
    const list = [];
    for (const g of [m.bake?.group, xm?.group]) g?.traverse((o) => { if (!o.isMesh) return; for (let p = o; p && p !== g.parent; p = p.parent) if (!p.visible) return; list.push(o); });
    const sc = new THREE.Scene(), keep = list.map((x) => [x, x.material, x.parent, x.matrix.clone(), x.matrixAutoUpdate]);
    const prev = r.getRenderTarget(), cc = r.getClearColor(new THREE.Color()), ca = r.getClearAlpha();
    v.groups.work.updateWorldMatrix(true, true);
    for (const x of list) { const mw = x.matrixWorld.clone(); x.material = x.geometry.attributes.aK ? mats.bake : x.geometry.attributes.aLeft && farMin > -1e8 ? mats.far : mats.plain; sc.add(x); x.matrixAutoUpdate = false; x.matrix.copy(mw); }
    r.setRenderTarget(tgt); r.setClearColor(0x000000, 0); r.clear(true, true, false);
    r.render(sc, v.camera);
    const bp = new Float32Array(w * h * 4);
    r.readRenderTargetPixels(tgt, 0, 0, w, h, bp);
    for (const [x, m0, par, mx, au] of keep) { x.material = m0; x.matrix.copy(mx); x.matrixAutoUpdate = au; par.add(x); }
    r.setRenderTarget(prev); r.setClearColor(cc, ca); tgt.dispose(); for (const k in mats) mats[k].dispose();
    const gaps = [], c = { meshes: list.length, exact: 0, both: 0, onlyExact: 0, onlyMoving: 0, over: { "0.02": 0, "0.05": 0, "0.1": 0, "0.2": 0 } };
    for (let i = 0; i < w * h; i++) {
      const e = ep[4 * i + 3] > 0.5 && ep[4 * i + 3] < 2.75, b = bp[4 * i + 3] > 0.5;
      if (e) c.exact++;
      if (e && !b) c.onlyExact++; else if (!e && b) c.onlyMoving++;
      if (!(e && b)) continue;
      c.both++;
      const g = Math.hypot(ep[4 * i] - bp[4 * i], ep[4 * i + 1] - bp[4 * i + 1], ep[4 * i + 2] - bp[4 * i + 2]);
      gaps.push(g);
      for (const key in c.over) if (g > +key) c.over[key]++;
    }
    return { ...c, gap: stats(gaps) };
  };
  // the scallop bake's finest sites (the mesh's own vertices), a cell of that many mm at a time: how many of the cells
  // hold values of 1, 2, 3 or more of the legend's bins (uncut: a bin of its own)
  B.finCells = (cell) => {
    const g = M().bake?.finMesh?.geometry; if (!g) return null;
    const pos = g.attributes.position.array, f = g.attributes.aF.array, u = g.attributes.aG.array, by = new Map(), bins = [0.005, 0.01, 0.02, 0.05, 0.1];
    let verts = 0, uncut = 0, unseen = 0;
    for (let v = 0; v < f.length; v++) {
      verts++;
      if (u[2 * v + 1] < 128) { unseen++; continue; }
      const un = u[2 * v] > 127; if (un) uncut++;
      const i = bins.findIndex((b) => f[v] <= b), bin = un ? 6 : i < 0 ? 5 : i;
      const key = Math.floor(pos[3 * v] / cell) + "," + Math.floor(pos[3 * v + 1] / cell) + "," + Math.floor(pos[3 * v + 2] / cell);
      by.set(key, (by.get(key) || 0) | (1 << bin));
    }
    const hist = [0, 0, 0, 0, 0, 0, 0, 0]; let spread3 = 0;
    for (const m of by.values()) { let n = 0, lo = 9, hi = -1; for (let b = 0; b < 7; b++) if (m & (1 << b)) { n++; if (b < 6) { lo = Math.min(lo, b); hi = Math.max(hi, b); } } hist[n]++; if (hi - lo >= 2) spread3++; }
    return { h: M().bake.fin?.h, cell, verts, uncut, unseen, cells: by.size, binsInACell: hist, cellsSpanning3Bins: spread3 };
  };
  // the exact picture's pixels of the stock, top row first, as runs (none, stock, none, ...), and the canvas on the page
  B.mask = () => {
    const ex = M().exact, rt = ex.prev.rt, w = rt.width, h = rt.height, ep = readTarget(rt, 1), runs = [];
    let cur = 0, n = 0;
    for (let y = h - 1; y >= 0; y--) for (let x = 0; x < w; x++) { const s = ep[4 * (y * w + x) + 3] > 0.5 ? 1 : 0; if (s === cur) n++; else { runs.push(n); cur = s; n = 1; } }
    runs.push(n);
    const r = window.__marcam.state.three.renderer.domElement.getBoundingClientRect();
    return { w, h, runs, left: r.left, top: r.top, cw: r.width, ch: r.height };
  };
  // what the moving view's finish colours say at the CLI's sites (surface-finish --sites): the bin of the coloured
  // vertex over the site (the nearest along the part's surface, within 0.2 mm of the site's normal's line, from
  // 0.2 mm under the part to 0.8 over it, facing as the site does: the stock's surface there) against the CLI's
  // own (uncut: a bin of its own)
  B.cliShown = (sites) => {
    const m = M(), geos = [];
    if (m.bake?.finMesh) geos.push(m.bake.finMesh.geometry);
    for (const c of m.exactMesh?.group.children || []) if (c.geometry?.attributes.aF) geos.push(c.geometry);
    if (!geos.length) return null;
    const cell = 0.5, grid = new Map(), key = (x, y, z) => x + "," + y + "," + z;
    // (the stock's mesh's positions are kept by the bake: the attribute's own array is gone once on the GPU)
    const P = (g) => g.userData.baked?.pos || g.attributes.position.array, NR = (g) => g.userData.baked?.nrm || g.attributes.normal.array;
    geos.forEach((g, gi) => { const p = P(g); for (let v = 0; v < p.length / 3; v++) { const k = key(Math.floor(p[3 * v] / cell), Math.floor(p[3 * v + 1] / cell), Math.floor(p[3 * v + 2] / cell)); let a = grid.get(k); if (!a) grid.set(k, (a = [])); a.push(gi, v); } });
    const bins = [0.005, 0.01, 0.02, 0.05, 0.1], bin = (x) => { const i = bins.findIndex((b) => x <= b); return i < 0 ? 5 : i; };
    const c = { sites: sites.length, found: 0, cliUncut: 0, shownUncut: 0, uncutBoth: 0, uncutShownOnly: 0, uncutCliOnly: 0, both: 0, sameBin: 0, within1: 0, apart2: 0, unseenShown: 0 };
    for (const s of sites) {
      const [x, y, z] = s.at, ix = Math.floor(x / cell), iy = Math.floor(y / cell), iz = Math.floor(z / cell);
      let best = 1e9, bg = -1, bv = -1;
      for (let dx = -1; dx <= 1; dx++) for (let dy = -1; dy <= 1; dy++) for (let dz = -1; dz <= 1; dz++) {
        const a = grid.get(key(ix + dx, iy + dy, iz + dz)); if (!a) continue;
        for (let i = 0; i < a.length; i += 2) {
          const p = P(geos[a[i]]), nr = NR(geos[a[i]]), v = a[i + 1], ax = p[3 * v] - x, ay = p[3 * v + 1] - y, az = p[3 * v + 2] - z, [nx, ny, nz] = s.normal;
          const dn = ax * nx + ay * ny + az * nz, dt2 = ax * ax + ay * ay + az * az - dn * dn;
          if (dn < -0.2 || dn > 0.8 || dt2 > 0.04 || nr[4 * v] * nx + nr[4 * v + 1] * ny + nr[4 * v + 2] * nz < 38) continue;
          const d = dt2 + 0.05 * dn * dn;
          if (d < best) { best = d; bg = a[i]; bv = v; }
        }
      }
      if (bg < 0) continue;
      c.found++;
      const g = geos[bg], seen = g.attributes.aG.array[2 * bv + 1] > 127, un = seen && g.attributes.aG.array[2 * bv] > 127;
      if (!seen) { c.unseenShown++; continue; }
      if (s.uncut) c.cliUncut++;
      if (un) c.shownUncut++;
      if (s.uncut && un) c.uncutBoth++; else if (un) c.uncutShownOnly++; else if (s.uncut) c.uncutCliOnly++;
      if (s.h == null || un) continue;
      c.both++;
      const a = bin(s.h), b = bin(g.attributes.aF.array[bv]);
      if (a === b) c.sameBin++;
      if (Math.abs(a - b) <= 1) c.within1++; else c.apart2++;
    }
    return c;
  };
  // (--verify: every so many of the bake's own sites measured again under other options of the bake, against
  // what the bake has for them: how many differ at all, and the greatest difference, mm)
  B.verify = async (stride, flags) => {
    const bk = M().bake, S = bk.sites, idx = [];
    for (let i = 0; i < S.n; i += stride) idx.push(i);
    const pos = new Float32Array(3 * idx.length), fn = new Float32Array(3 * idx.length);
    idx.forEach((q, i) => { for (let c = 0; c < 3; c++) { pos[3 * i + c] = S.pos[3 * q + c]; fn[3 * i + c] = S.fn[3 * q + c]; } });
    const was = window.__marcam.surfaceBake;
    window.__marcam.surfaceBake = flags;
    const t0 = performance.now(), p = bk.measure(pos, fn);
    window.__marcam.kickView?.();
    const r = await p;
    window.__marcam.surfaceBake = was;
    const c = { sites: idx.length, ms: Math.round(performance.now() - t0), differ: 0, lhDiffer: 0, uncutDiffer: 0, seenDiffer: 0, worst: 0, worstLH: 0, uncut: 0, overcutSites: 0 };
    idx.forEach((q, i) => {
      const dh = Math.abs(r.F[3 * i] - S.F[3 * q]);
      if (r.F[3 * i + 1] !== S.F[3 * q + 1]) c.uncutDiffer++;
      if (r.F[3 * i + 2] !== S.F[3 * q + 2]) c.seenDiffer++;
      if (S.F[3 * q + 1] > 0.5) c.uncut++;
      if (S.LH[2 * q] < -0.02) c.overcutSites++;
      const dl = Math.max(Math.abs((r.LH[2 * i] || 0) - (S.LH[2 * q] || 0)), Math.abs((r.LH[2 * i + 1] || 0) - (S.LH[2 * q + 1] || 0)));
      if (dh > 0) c.differ++;
      if (dl > 0) c.lhDiffer++;
      c.worst = Math.max(c.worst, dh); c.worstLH = Math.max(c.worstLH, dl);
    });
    return c;
  };
  B.gl = () => { const v = window.__marcam.state.three, gl = v.renderer.getContext(), e = gl.getExtension("WEBGL_debug_renderer_info"); return { renderer: e ? gl.getParameter(e.UNMASKED_RENDERER_WEBGL) : "", lost: gl.isContextLost(), geometries: v.renderer.info.memory.geometries, textures: v.renderer.info.memory.textures }; };
  return true;
})()`;

try {
  if (arg("--res", "")) await js(`window.__marcam.exactFinalRes = ${Number(arg("--res"))}; true`);
  if (arg("--cputail", "") === "0") await js("window.__marcam.exactCpuTail = false; true");
  R.res = Number(arg("--res", "1"));
  R.cputail = await js("(() => { const q = location.search.match(/[?&]cputail=(\\w+)/)?.[1]; return window.__marcam.exactCpuTail ?? !(q === '0' || q === 'off' || q === 'false'); })()");
  if (arg("--mesh-wait", "")) await js(`window.__marcam.exactMeshMostMs = ${1000 * Number(arg("--mesh-wait"))}; true`);
  if (has("--off")) await js("window.__marcam.surfaceBake = false; true");
  else if (flags) await js(`window.__marcam.surfaceBake = ${flags}; true`);
  await js("(() => { const m = window.__marcam.state.machining; if (!m.view.stock) window.__marcam.machining.toggle('stock'); for (let i = 0; i < 3 && m.view.paths !== 'off'; i++) window.__marcam.machining.toggle('paths'); return true; })()");
  await waitFor(() => js("document.body.dataset.state === 'done' && !!window.__marcam.state.result"), "started", 120000);
  await js("window.__r0 = window.__marcam.state.result; true");
  if (existsSync(project)) {
    const doc = await S("DOM.getDocument");
    const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
    await S("DOM.setFileInputFiles", { files: [resolve(project)], nodeId });
    await sleep(1500);
    for (let i = 0; i < 10 && (await js("document.body.dataset.state === 'ready'")); i++) await sleep(1000);
  } else {
    await js(`document.getElementById('example').value = '${project}'; document.getElementById('loadExample').click(); true`);
    await sleep(500);
  }
  await waitFor(() => js(`document.body.dataset.state === 'done' && !!window.__marcam.state.result && (window.__marcam.state.result !== window.__r0 || ${project === "knob"})`), "planned", 900000);
  say("planned");
  await js(PAGE);
  // (the exact stock made and its picture, in the operations' colours, whole: Material left is turned on over it)
  // (a WebGL context lost, as when the GPU's memory is short: said at once, exit 88, for whoever runs it again)
  const lost = () => js("!!window.__marcam.state.three?.renderer.getContext().isContextLost()");
  for (const t0 = Date.now(); ; await sleep(250)) {
    if (await lost()) throw new Error("CONTEXT LOST before the exact stock's first picture (no bake made yet)");
    if (await js("!!window.__marcam.state.machining.exact?.complete && !window.__marcam.state.machining.busy")) break;
    if (Date.now() - t0 > 600000) throw new Error("timed out waiting for the exact stock's first picture");
  }
  await sleep(1000);
  R.gl = await call("window.__bk.gl()");
  R.size = await js("(() => { const c = window.__marcam.state.three.renderer.domElement; return [c.width, c.height]; })()");
  say(`on ${R.gl.renderer}, view ${R.size}`);

  const state = () => call("window.__bk.shown()");
  const rect = await call("window.__bk.rect()");
  const restLeft = () => waitFor(() => js("(() => { const m = window.__marcam.state.machining, e = m.exact; return !!e?.complete && !m.busy && e.quad.visible && (window.__marcam.surfaceBakeHold || !m.meshShown); })()"), "the exact picture at rest", 180000);
  const restFin = () => waitFor(() => js("(() => { const m = window.__marcam.state.machining, e = m.exact; return !!e?.complete && !m.busy && e.quad.visible && (e.finishCurrent || e.finishFailed) && !m.meshShown; })()"), "the finish picture at rest", 600000);
  // One view three ways: a shot while it turns, the exact picture where it comes to rest, and what the moving
  // view draws held in that same view (surfaceBakeHold). `fin`: with the Surface finish.
  const three = async (tag, fin, steps = 30) => {
    const o = { before: await state() };
    o.turning = await call(`window.__bk.steps(${steps}, 0.015)`);
    o.moving = detail(await shot(`${tag}-moving`), rect);
    o.afterShot = await state();
    await (fin ? restFin() : restLeft());
    await sleep(400);
    o.atRest = await state();
    const rest = detail(await shot(`${tag}-rest`), rect);
    o.rest = rest;
    if (!has("--off")) {
      await js("window.__marcam.surfaceBakeHold = true; window.__marcam.kickView(); true");
      await waitFor(() => js("!!window.__marcam.state.machining.meshShown"), "the moving view's picture held", 5000).catch(() => {});
      await sleep(500);
      o.held = await state();
      const heldShot = await shot(`${tag}-held`);
      o.alike = alike(rest, detail(heldShot, rect));
      const mask = await stockMask(), restShot = await shotAgain(`${tag}-rest`);
      o.colours = coloursApart(restShot, heldShot, rect, mask);
      if (fin) o.bins = finAlike(restShot, heldShot, rect, mask);
      if (!fin && o.held.moving) o.shape = await call("window.__bk.diffShape()");
      await js("window.__marcam.surfaceBakeHold = false; window.__marcam.kickView(); true");
      await (fin ? restFin() : restLeft());
    }
    for (const k of ["moving", "rest"]) o[k] = { n: o[k].n, rms: o[k].rms };
    say(`${tag}: turning ${o.turning.moving || "rays"}, held ${o.held?.moving || "rays"}; fine detail (rms of 255) moving ${o.moving.rms}, at rest ${o.rest.rms}; held against rest ${JSON.stringify(o.alike)}, colours ${JSON.stringify(o.colours)}${o.bins ? "; bins " + JSON.stringify(o.bins) : ""}${o.shape ? "; shape " + JSON.stringify(o.shape) : ""}`);
    return o;
  };
  // (the exact picture's own pixels of the stock, as the page's pixels)
  const stockMask = async () => {
    const m = await call("window.__bk.mask()"), bits = new Uint8Array(m.w * m.h);
    let i = 0, v = 0;
    for (const n of m.runs) { if (v) bits.fill(1, i, i + n); i += n; v ^= 1; }
    return { at: (x, y) => { const cx = Math.floor((x - m.left) * m.w / m.cw), cy = Math.floor((y - m.top) * m.h / m.ch); return cx >= 0 && cy >= 0 && cx < m.w && cy < m.h ? bits[cy * m.w + cx] : 0; } };
  };
  const shotAgain = async (n) => png(readFileSync(join(out, `${name}-${n}.png`)));

  // Material left on
  // (a watch ended by the WebGL context lost: said so, exit 88)
  const watch = async (toggle, want) => { const r = await call(`window.__bk.watch('${toggle}', '${want}')`); if (r.ev.lost) throw new Error(`the WebGL context was lost while ${want} was watched`); return r; };
  // (--complete: a picture of the view while each bake is made, its progress ring beside the colour bar)
  const during = async (p, name, ms) => {
    if (has("--complete")) {
      await sleep(ms);
      await shot(name).catch(() => {});
      // (what the picture shows: the finish's exact picture or not, the stock plain or not, the ring)
      say(`  ${name} at ${ms} ms: ${await js("JSON.stringify((() => { const e = window.__marcam.state.machining.exact, el = document.getElementById('bakeRing'); return { finishShown: !!e?.finishShown, plain: e?.quadMat.uniforms.uPlain.value ?? null, ring: !!el && !el.classList.contains('hidden') ? el.dataset.pct : null }; })())")}`);
    }
    return p;
  };
  R.left = await during(watch("left", "left"), "wheel-left", Number(arg("--wheel-ms", "4000")));
  say(`material left: first picture ${R.left.ev.first} ms (${R.left.ev.firstWas}); exact whole ${R.left.ev.exactWhole} ms; bake first level ${R.left.ev.bakeFirstLevel}, done ${R.left.ev.bakeDone} ms`);
  say(`  progress ring: ${JSON.stringify(R.left.ev.wheel)}`);
  for (const l of R.left.log || []) say(`  ${l.kind} ${l.h} mm: ${l.samples} samples (${l.verts} vertices), ${l.rays} rays, ${l.ms} ms (cpu ${l.cpuMs}, read ${l.readMs}), at ${l.sinceStart} ms${l.skipped ? " SKIPPED: " + l.skipped : ""}`);
  await sleep(500);
  await shot("left-exact");
  if (has("--complete")) {
    // (how long until the baked colours are complete, Material left then Surface finish, and where the time went:
    // the stock's mesh's levels (the engine's workers), the bake's tasks, the GPU's batches)
    const C = (R.complete = { left: R.left.ev.bakeDone, leftFirst: R.left.ev.bakeFirstLevel });
    C.mesh = await js("(window.__marcam.state.machining.exactMesh?.log || []).map((l) => ({ h: l.h, ms: Math.round(l.ms), chunks: l.chunks, triangles: l.triangles, vertices: l.vertices, askMs: Math.round(l.askMs ?? -1) }))");
    for (const l of C.mesh) say(`  the stock's mesh ${l.h} mm: ${l.ms} ms (the workers' first answers ${l.askMs}), ${l.chunks} chunks, ${l.triangles} triangles`);
    if (!has("--no-finish")) {
      // (`--wheel-finish-ms`: the finish's picture taken sooner, before the finish's exact picture is there: the stock plain)
      R.finish = await during(watch("finish", "finish"), "wheel-finish", Number(arg("--wheel-finish-ms", arg("--wheel-ms", "4000"))));
      C.finish = R.finish.ev.bakeDone;
      say(`surface finish: bake done ${R.finish.ev.bakeDone} ms; frames ${JSON.stringify(R.finish.frames)}`);
      say(`  progress ring: ${JSON.stringify(R.finish.ev.wheel)}`);
      for (const l of (R.finish.log || []).filter((l) => l.kind !== "far")) say(`  ${l.kind} ${l.h} mm: ${l.samples} sites, ${l.rays} rays, ${l.ms} ms (cpu ${l.cpuMs}, read ${l.readMs}${l.linesAgain != null ? ", lines cast whole " + l.linesAgain : ""}${l.prof ? ", " + JSON.stringify(l.prof) : ""}), at ${l.sinceStart} ms${l.skipped ? " SKIPPED: " + l.skipped : ""}`);
      say(`  baker ${JSON.stringify(R.finish.baker)}`);
      await sleep(500);
      await shot("finish-exact");
    }
    if (arg("--verify", "") && !has("--no-finish")) {
      C.verify = await call(`window.__bk.verify(${Number(arg("--verify"))}, ${arg("--verify-flags", "{ lateColour: false, calm: false }")})`);
      say(`  verify (${arg("--verify-flags", "{ lateColour: false, calm: false }")}): ${JSON.stringify(C.verify)}`);
    }
    say(`COMPLETE: Material left ${C.left} ms (first level ${C.leftFirst}), Surface finish ${C.finish ?? "-"} ms`);
  } else if (has("--knurl")) {
    // (the knob: the knurl's grooves, cut into the part by intent, in the view moving and at rest)
    await call("window.__bk.triad(false)");
    await call("window.__bk.steps(20, 0.03)");
    await restLeft();
    const K = (R.knurl = {});
    K.left = await three("knurl-left", false);
    // (from near, the neck and the knob's end in the view: where Mar saw the moire)
    await call("window.__bk.pose([-12, 0, 0], [0.45, -0.85, 0.3], 60)");
    await restLeft();
    K.close = await three("knurl-close", false, 12);
    if (has("--diag") && !has("--off")) {
      K.slices = await call("window.__bk.slices()");
      await js("window.__marcam.surfaceBakeHold = true; window.__marcam.kickView(); true");
      await sleep(800);
      K.scene = await call("window.__bk.scene()");
      say(`drawn with the moving picture held: ${JSON.stringify(K.scene)}`);
      K.variants = {};
      // (the moire: is it two surfaces in one place, or the bake's own samples? each other thing hidden in turn)
      const tops = [...new Set(K.scene.meshes.map((x) => x.path.split("/").slice(0, 2).join("/")))].filter((t) => !/surfaceBake/.test(t));
      for (const [i, t] of [...tops.entries()].slice(0, 10)) {
        const n = await call(`window.__bk.hide(${JSON.stringify("^" + t.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"))}, false)`);
        await sleep(500);
        const d = detail(await shot(`knurl-diag-hide${i}`), rect);
        K.variants[`hide ${t}`] = { hidden: n, rms: d.rms, n: d.n };
        await call("window.__bk.unhide()");
        await sleep(200);
      }
      const n = await call(`window.__bk.hide("surfaceBake", true)`);
      await sleep(500);
      const d = detail(await shot("knurl-diag-bake-alone"), rect);
      K.variants["the bake alone"] = { hidden: n, rms: d.rms, n: d.n };
      await call("window.__bk.unhide()");
      say(`variants: ${JSON.stringify(K.variants)}`);
      await js("window.__marcam.surfaceBakeHold = false; window.__marcam.kickView(); true");
      await restLeft();
    }
    if (!has("--no-finish")) {
      R.finish = await watch("finish", "finish");
      say(`surface finish: bake's first ${R.finish.ev.bakeFirstFinish}, done ${R.finish.ev.bakeDone} ms`);
      K.finish = await three("knurl-finish", true);
      K.finCells = has("--off") ? null : await call("window.__bk.finCells(0.8)");
    }
    await call("window.__bk.triad(true)");
  } else if (has("--patchwork")) {
    // (Mar's impeller: the Surface finish from the moment it is turned on, the view turned at each of these times)
    const P = (R.patchwork = { rounds: [] });
    await call("window.__bk.triad(false)");
    const t0 = Date.now();
    await js("window.__marcam.machining.toggle('finish'); true");
    const doneNow = () => js("(() => { const b = window.__marcam.state.machining.bake; return window.__marcam.surfaceBake === false || (!!b && (!!b.failed || ((b.whole ?? b.done) && b.wantFinish))); })()");
    // (--rounds done: only the picture of the bake done)
    for (const at of arg("--rounds", "") === "done" ? ["done"] : [5, 40, 120, "done"]) {
      if (at === "done") {
        await waitFor(doneNow, "the bake done", 900000);
        P.doneS ??= Math.round((Date.now() - t0) / 1000);
        say(`the bake done ${P.doneS} s after Surface finish was turned on: ${JSON.stringify((await js("window.__marcam.state.machining.bake?.log || []")).filter((l) => l.kind !== "far").map((l) => [l.kind, l.h, l.samples, l.ms, l.sinceStart]))}`);
      }
      else while (Date.now() - t0 < at * 1000) await sleep(200);
      const r = await three(`fin-${at}`, true, 20);
      if (sitesFile && !has("--off")) {
        if (!P.sitesSent) {
          const sites = JSON.parse(readFileSync(sitesFile, "utf8"));
          await js(`window.__sites = ${JSON.stringify(sites.map((s) => ({ at: s.at, normal: s.normal, h: s.h, min_left: s.min_left, max_left: s.max_left, uncut: s.uncut, overcut: s.overcut })))}; true`);
          P.sitesSent = true;
        }
        r.cli = await call("window.__bk.cliShown(window.__sites)");
        say(`  at the CLI's sites, the colours shown (${r.atRest.log.split(", ").pop()}): ${JSON.stringify(r.cli)}`);
      }
      r.at = at;
      r.s = Math.round((Date.now() - t0) / 1000);
      P.rounds.push(r);
      if (at !== "done" && (await doneNow())) say(`(the bake was done ${r.s} s in)`);
    }
    if (arg("--borders", "") && !has("--off")) {
      // (the cut/uncut border's rules, bake.js BORDER, one after the other in this one view: the mesh coloured
      // again from the same sites, held, against the exact finish picture already taken)
      P.borders = {};
      const tag = "fin-done", mask = await stockMask(), restShot = await shotAgain(`${tag}-rest`);
      for (const b of arg("--borders").split(",")) {
        // ("v2", or share/over/lift, as 0.5/0.1/0)
        const [sh, ov, li, ba] = b.split("/"), val = b === "v2" ? '"v2"' : JSON.stringify({ share: +sh, over: +ov, lift: li === "1", bare: ba === "1" });
        // ("first:0.4": the mesh coloured from one site in each 0.4 mm alone, as the first level is; "first:0": from all)
        if (b.startsWith("first:")) say(`  sites ${await js(`(() => { const m = window.__marcam.state.machining; window.__marcam.surfaceBake = undefined; const n = m.bake.again(${+b.slice(6)}); window.__marcam.kickView(); return n; })()`)}`);
        else await js(`(() => { const m = window.__marcam.state.machining; window.__marcam.surfaceBake = { border: ${val} }; for (const c of m.exactMesh.group.children) c.geometry.userData.finOf = 0; window.__marcam.kickView(); return true; })()`);
        await sleep(300);
        await waitFor(doneNow, "the mesh coloured again", 120000);
        await js("window.__marcam.surfaceBakeHold = true; window.__marcam.kickView(); true");
        await waitFor(() => js("!!window.__marcam.state.machining.meshShown"), "the moving view's picture held", 20000).catch(() => {});
        await sleep(700);
        const heldShot = await shot(`border-${b.replace(/[\/:]/g, "_")}-held`);
        const o = { bins: finAlike(restShot, heldShot, rect, mask), cli: sitesFile ? await call("window.__bk.cliShown(window.__sites)") : null, why: has("--why") ? await call("window.__bk.greyWhy()") : undefined };
        if (o.why) say(`  grey, why: ${JSON.stringify(o.why)}`);
        await js("window.__marcam.surfaceBakeHold = false; window.__marcam.kickView(); true");
        await restFin();
        P.borders[b] = o;
        say(`border ${b}: bins ${JSON.stringify(o.bins)}; at the CLI's sites ${JSON.stringify(o.cli)}`);
      }
      await js("window.__marcam.surfaceBake = undefined; true");
    }
    P.finCells = has("--off") ? null : [await call("window.__bk.finCells(0.8)"), await call("window.__bk.finCells(0.4)")];
    say(`the finest scallop sites by cell: ${JSON.stringify(P.finCells)}`);
    R.bakeLog = await js("window.__marcam.state.machining.bake?.log || null");
    await call("window.__bk.triad(true)");
  } else if (has("--settle")) {
    // (how long the view takes to come to rest after an orbit, the bake on and off in one page, from the same
    // view each time, the mesh there for both: with the CPU hand-off of the last rays and without)
    const St = (R.settle = { rows: [], during: [] });
    await waitFor(() => js("(() => { const x = window.__marcam.state.machining.exactMesh; return !!x && x.done === x.run; })()"), "the stock's mesh whole", 600000);
    await js("window.__bk.keep(); true");
    const rest = () => waitFor(() => js("(() => { const m = window.__marcam.state.machining, e = m.exact; return !!e?.complete && !m.busy && e.quad.visible && !m.meshShown; })()"), "the exact picture at rest", 180000);
    const back = async () => { await js("window.__bk.restore(); true"); await sleep(300); await rest(); await sleep(300); };
    const brief = (o) => ({ settleMs: o.settleMs, bakeSeen: o.bakeSeen, runs: o.trace.runs.reduce((a, [w, t0, t1]) => { const k = w.split(" ")[0]; a[k] = (a[k] || 0) + (t1 - t0); return a; }, {}), tail: o.trace.tail });
    for (let rep = 0; rep < Number(arg("--reps", "2")); rep++)
      for (const tail of [true, false])
        // (which of the two goes first turned about each time: the second cast of the same rays is not the first)
        for (const bake of rep % 2 ? [false, true] : [true, false]) {
          await js(`window.__marcam.surfaceBake = ${bake ? (arg("--redraw", "") === "always" ? '{ redraw: "always" }' : "undefined") : "false"}; window.__marcam.exactCpuTail = ${tail ? "undefined" : "false"}; true`);
          await back();
          const a = await call("window.__bk.orbit()"), b = await call("window.__bk.orbit()");
          if (a.lostAt != null || b.lostAt != null) throw new Error("the WebGL context was lost");
          St.rows.push({ rep, bake, tail, first: brief(a), second: brief(b) });
          say(`settle, bake ${bake ? "on" : "off"}, CPU tail ${tail ? "on" : "off"}: ${a.settleMs} ms, again ${b.settleMs} ms (${JSON.stringify(brief(a).runs)}; ${JSON.stringify(brief(b).runs)})`);
        }
    await js("window.__marcam.surfaceBake = undefined; window.__marcam.exactCpuTail = undefined; true");
    await shot("settle-left-exact");
    if (!has("--no-finish")) {
      // (while the scallop's sites are measured: the picture first, against a batch each in turn)
      await back();
      await js("window.__marcam.machining.toggle('finish'); true");
      await sleep(3000);
      for (let i = 0; i < 8; i++) {
        // (--during first: the picture first each time, none in turn between)
        const turns = i % 2 && arg("--during", "") !== "first" ? "even" : "first";
        if (await js("(() => { const b = window.__marcam.state.machining.bake; return !b || !!b.failed || (b.done && b.wantFinish); })()")) break;
        await js(`window.__marcam.surfaceBake = ${turns === "even" ? '{ turns: "even" }' : "undefined"}; true`);
        await back();
        const a = await call("window.__bk.orbit()");
        const done = await js("(() => { const b = window.__marcam.state.machining.bake; return !b || !!b.failed || (b.done && b.wantFinish); })()");
        St.during.push({ turns, done, ...brief(a) });
        say(`settle while the sites are measured, ${turns}: ${a.settleMs} ms${done ? " (the bake done meanwhile)" : ""}`);
      }
      await js("window.__marcam.surfaceBake = undefined; true");
    }
  } else {
  R.orbitLeft = await call("window.__bk.orbit()");
  if (R.orbitLeft.lostAt != null) throw new Error(`the WebGL context was lost ${R.orbitLeft.lostAt} ms in (the orbit ended at ${R.orbitLeft.now - R.orbitLeft.settleMs})`);
  say(`orbit: p50 ${R.orbitLeft.orbit.p50} p95 ${R.orbitLeft.orbit.p95} worst ${R.orbitLeft.orbit.worst} ms; bake drawn in ${R.orbitLeft.bakeSeen}/120, settle ${R.orbitLeft.settleMs} ms`);
  R.orbitLeft2 = await call("window.__bk.orbit()");
  say(`orbit again: p50 ${R.orbitLeft2.orbit.p50} p95 ${R.orbitLeft2.orbit.p95} worst ${R.orbitLeft2.orbit.worst} ms; settle ${R.orbitLeft2.settleMs} ms`);
  await sleep(500);
  await shot("left-exact-turned");
  if (!has("--off")) {
    R.diffLeft = await call("window.__bk.diffLeft()");
    say(`bake against the exact picture: ${JSON.stringify(R.diffLeft)}`);
    await js("window.__marcam.surfaceBakeHold = true; window.__marcam.kickView(); true");
    await waitFor(() => js("!!window.__marcam.state.machining.meshShown"), "the bake held in view", 20000);
    await sleep(400);
    await shot("left-bake-turned");
    await js("window.__marcam.surfaceBakeHold = false; window.__marcam.kickView(); true");
    await waitFor(() => js("!!window.__marcam.state.machining.exact?.quad.visible"), "the exact picture back", 60000);
  }

  if (!has("--no-finish")) {
    R.finish = await watch("finish", "finish");
    say(`surface finish: first picture ${R.finish.ev.first} ms (${R.finish.ev.firstWas}); exact whole ${R.finish.ev.exactWhole} ms; bake's first ${R.finish.ev.bakeFirstFinish}, done ${R.finish.ev.bakeDone} ms`);
    for (const l of (R.finish.log || []).filter((l) => l.kind === "finish")) say(`  finish ${l.h} mm: ${l.samples} sites, ${l.rays} rays, ${l.ms} ms (cpu ${l.cpuMs}, read ${l.readMs}), at ${l.sinceStart} ms${l.skipped ? " SKIPPED: " + l.skipped : ""}`);
    await sleep(500);
    await shot("finish-exact");
    R.orbitFinish = await call("window.__bk.orbit()");
    say(`orbit, finish: p50 ${R.orbitFinish.orbit.p50} p95 ${R.orbitFinish.orbit.p95} worst ${R.orbitFinish.orbit.worst} ms; bake drawn in ${R.orbitFinish.bakeSeen}/120, settle ${R.orbitFinish.settleMs} ms`);
    await waitFor(() => js("(() => { const e = window.__marcam.state.machining.exact; return !!e.complete && (e.finishCurrent || e.finishFailed); })()"), "the finish picture", 120000);
    await sleep(500);
    await shot("finish-exact-turned");
    if (!has("--off")) {
      R.diffFinish = await call("window.__bk.diffFinish()");
      say(`bake against the finish picture: ${JSON.stringify(R.diffFinish)}`);
      await js("window.__marcam.surfaceBakeHold = true; window.__marcam.kickView(); true");
      await waitFor(() => js("!!window.__marcam.state.machining.meshShown"), "the bake held in view", 20000);
      await sleep(400);
      await shot("finish-bake-turned");
      await js("window.__marcam.surfaceBakeHold = false; window.__marcam.kickView(); true");
      if (sitesFile) {
        const sites = JSON.parse(readFileSync(sitesFile, "utf8"));
        await js(`window.__sites = ${JSON.stringify(sites.map((s) => ({ at: s.at, normal: s.normal, h: s.h, min_left: s.min_left, max_left: s.max_left, uncut: s.uncut, overcut: s.overcut })))}; true`);
        R.cli = await call("window.__bk.sites(window.__sites)");
        say(`against the CLI's sites: ${JSON.stringify(R.cli)}`);
      }
    }
  }
  }
  R.glEnd = await call("window.__bk.gl()");
  R.bake = await js("(() => { const b = window.__marcam.state.machining.bake; return b ? { failed: b.failed || null, log: b.log, baker: b.baker?.stats } : null; })()");
  R.errors = app.pageErrors();
  if (has("--assert") && R.knurl) {
    // (the user's eye on the knob: the knurl's grooves are fine detail of the picture at rest; the moving view
    // must show the same grooves in the same places and nothing that is not there)
    for (const [what, k] of Object.entries({ "Material left": R.knurl.left, "Material left from near": R.knurl.close, "Surface finish": R.knurl.finish })) {
      if (!k) continue;
      if (!(k.rest.rms >= KNURL_RMS)) fails.push(`${what}, at rest: the knurl's grooves are not seen (fine detail ${k.rest.rms} of 255, under ${KNURL_RMS})`);
      if (!(k.moving.rms >= 0.5 * k.rest.rms)) fails.push(`${what}, the view turning: the knurl's grooves are not seen (fine detail ${k.moving.rms}, at rest ${k.rest.rms})`);
      if (has("--off")) continue;
      // Under the Resolution slider the exact picture is the coarser one of the two (cast at
      // that share of the pixels and enlarged), so the mesh's sharper grooves agree with it less.
      const corr = R.res < 1 ? KNURL_CORR_RES : KNURL_CORR;
      if (!(k.alike.corr >= corr)) fails.push(`${what}: the moving view's picture does not show the grooves the exact picture of the same view does (their fine detail alike ${k.alike.corr}, under ${corr})`);
      if (!(k.colours.apart <= COLOUR_MOST)) fails.push(`${what}: the moving view's picture has another colour than the exact picture of the same view on ${(100 * k.colours.apart).toFixed(0)}% of the stock (over ${100 * COLOUR_MOST}%)`);
      if (!(k.alike.extra <= MOIRE_MOST)) fails.push(`${what}: the moving view's picture has fine detail (a moire) on ${(100 * k.alike.extra).toFixed(1)}% of the stock where the exact picture is smooth (over ${100 * MOIRE_MOST}%)`);
    }
    if (R.errors.length) fails.push(`page errors: ${R.errors.join(" | ").slice(0, 400)}`);
  } else if (has("--assert") && R.complete) {
    // (the progress ring while the bake is made, gone after; nothing of the bake drawn before all of it is made)
    const plain = !/[?&]bake(early|first)=/.test(arg("--url", ""));
    for (const [name, r] of [["Material left", R.left], ["Surface finish", R.finish]]) {
      if (!r) continue;
      const w = r.ev.wheel;
      if (r.ev.bakeDone == null) fails.push(`${name}: the bake was not done`);
      if (!w || w.seen < 5) fails.push(`${name}: the progress ring was in the view in ${w?.seen} frames while the bake was made`);
      else {
        if (!w.pcts.every((p, i) => !i || p >= w.pcts[i - 1])) fails.push(`${name}: the progress ring went back: ${w.pcts.join(" ")}`);
        if (!w.pcts.some((p) => p > 0 && p < 100)) fails.push(`${name}: the progress ring told no percent: ${w.pcts.join(" ")}`);
        if (w.late > 2 || w.shownAfter) fails.push(`${name}: the progress ring stood once the bake was made (${w.late} frames, still shown 0.7 s after: ${w.shownAfter})`);
      }
      if (plain && w?.early) fails.push(`${name}: the mesh was drawn in the bake's colours in ${w.early} frames before all of it was made`);
    }
    if (plain && (R.finish?.log || []).some((l) => l.kind === "first")) fails.push("Surface finish: a first level of the sites was coloured from");
    if (R.errors.length) fails.push(`page errors: ${R.errors.join(" | ").slice(0, 400)}`);
  } else if (has("--assert") && R.patchwork) {
    // (the impeller's Surface finish: whatever the moving view draws, whenever, agrees with the exact finish picture
    // of the same view)
    for (const r of R.patchwork.rounds) {
      if (has("--off") || !r.bins) continue;
      if (!(r.bins.same >= FIN_SAME)) fails.push(`Surface finish ${r.at} s in: the moving view's picture has the exact picture's colour on ${(100 * r.bins.same).toFixed(0)}% of the part (under ${100 * FIN_SAME}%)`);
      if (!(r.bins.far <= FIN_FAR)) fails.push(`Surface finish ${r.at} s in: the moving view's picture is two or more of the legend's bins from the exact picture on ${(100 * r.bins.far).toFixed(0)}% of the part (over ${100 * FIN_FAR}%): a patchwork`);
      if (!(r.bins.greyOnly <= FIN_GREY)) fails.push(`Surface finish ${r.at} s in: the moving view's picture is grey (uncut) on ${(100 * r.bins.greyOnly).toFixed(0)}% of the part where the exact picture is not (over ${100 * FIN_GREY}%)`);
    }
    if (R.errors.length) fails.push(`page errors: ${R.errors.join(" | ").slice(0, 400)}`);
  } else if (has("--assert")) {
    const L = R.left, o = R.orbitLeft2, d = R.diffLeft;
    if (L.ev.bakeDone == null || R.bake?.failed) fails.push(`the bake was not done: ${R.bake?.failed}`);
    if (o.bakeSeen < 110) fails.push(`the bake was drawn in ${o.bakeSeen} of 120 moving frames`);
    if (!o.quadBack || !o.complete) fails.push("the exact picture was not back at rest");
    if (!d?.diff || d.diff.n < 1000 || d.over["0.02"] > 0.05 * d.diff.n) fails.push(`the bake is over 0.02 mm off the exact picture on ${d?.over["0.02"]} of ${d?.diff?.n} pixels`);
    if (R.errors.length) fails.push(`page errors: ${R.errors.join(" | ").slice(0, 400)}`);
  }
} catch (e) {
  R.error = e.message;
  fails.push(e.message);
  R.errors = app.pageErrors();
  try { R.glEnd = await js("window.__bk?.gl()"); } catch {}
  try { R.debug = await js("(() => { const m = window.__marcam.state.machining, e = m.exact, b = m.bake; return { busy: m.busy, meshShown: !!m.meshShown, meshStill: m.meshStill, exact: e ? { ready: e.ready, complete: e.complete, showing: e.showing, quad: e.quad.visible, job: e.job ? { cursor: e.job.cursor, kind: e.job.lastKind, resume: e.job.resume?.phase } : null, mv: !!e.mv, prev: !!e.prev, prevExact: e.prevExact, batchOf: String(e.batchOf && (e.batchOf.cut != null ? 'job' : e.batchOf)), fence: !!e.fence, noReuse: e.noReuse, skipped: m.exactSkipped } : null, bake: b ? { failed: b.failed, done: b.done, building: !!b.building, task: b.task ? { kind: b.task.kind, h: b.task.h, from: b.task.from, rays: b.task.rays, gen: !!b.task.gen } : null, vis: !!m.meshShown, log: b.log, phase: b.baker?.phase, live: b.baker?.live, stats: b.baker?.stats } : null }; })()"); } catch (e) { R.debug = String(e.message); }
} finally {
  writeFileSync(join(out, `${name}.json`), JSON.stringify(R, null, 1));
  console.log(JSON.stringify({ error: R.error, fails, errors: (R.errors || []).slice(0, 5), gl: R.glEnd, debug: R.error ? R.debug : undefined }));
  await app.close();
  if (/CONTEXT LOST|context was lost/.test(R.error || "") || R.glEnd?.lost) {
    console.log("NOT MEASURED  the WebGL context was lost");
    process.exit(88);
  }
  await endTiming(fails);
}
