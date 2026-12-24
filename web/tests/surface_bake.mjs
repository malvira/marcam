// (EVALUATION, branch eval/matleft-surface-bake) The surface bake (web/gpu/bake.js) measured: Material left
// turned on (the time to the first picture and which it was, the bake's levels, the exact picture whole), an
// orbit (frame times, then the settle), the bake against the exact picture at rest (each pixel's material
// left, mm), the Surface finish the same, and the bake's scallop against `marcam surface-finish --sites`
// site by site. `--off`: the same with the bake off (`__marcam.surfaceBake = false`), the baseline.
//
//   MARCAM_E2E_GPU=1 node web/tests/surface_bake.mjs --project <file | example> [--off] [--sites <json>]
//       [--size 1400x900] [--out <dir>] [--name <file>] [--no-finish] [--assert]
//
// --assert (the knob, CI has no GPU: run by hand): the bake shown first, done, drawn while the view moves,
// the exact picture back at rest, the bake within 0.02 mm of it on 95 pixels in 100.
// Needs the GPU (the PC test lock; on chug the llm-server idle: exit 87 when it generated meanwhile).
import { mkdirSync, writeFileSync, existsSync, readFileSync } from "node:fs";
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
const app = await startApp({});
const { js, S } = app;
if (W && H) await S("Emulation.setDeviceMetricsOverride", { width: W, height: H, deviceScaleFactor: 1, mobile: false });
const R = { project, off: has("--off"), stages: {} };
const fails = [];
// (a page function's answer, awaited there)
const call = async (expr) => JSON.parse(await js(`JSON.stringify((await ${expr}) ?? null)`));
const shot = async (n) => {
  const { data } = await S("Page.captureScreenshot", { format: "png" });
  writeFileSync(join(out, `${name}-${n}.png`), Buffer.from(data, "base64"));
};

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
      if (bk?.group.visible && (!fin || bk.finMesh?.visible)) ev.bakeShown ??= at;
      if (ex.quad.visible && (!fin || ex.finishShown)) ev.exactShown ??= at;
      if (ex.complete && !m.busy && (!fin || ex.finishCurrent || ex.finishFailed)) ev.exactWhole ??= at;
      if (bk?.ready(false)) ev.bakeFirstLevel ??= at;
      if (fin && bk?.ready(true)) ev.bakeFirstFinish ??= at;
      if (bk?.done && (!fin || bk.wantFinish)) ev.bakeDone ??= at;
      if (bk?.failed) ev.bakeFailed = bk.failed;
      const bakeEnd = window.__marcam.surfaceBake === false || (!!bk && (!!bk.failed || (bk.done && (!fin || bk.wantFinish))));
      if (ev.exactWhole != null && bakeEnd && t - t0 > 500) break;
      if (t - t0 > 1200000) { ev.timedOut = true; break; }
    }
    ev.first = Math.min(ev.bakeShown ?? Infinity, ev.exactShown ?? Infinity);
    ev.firstWas = ev.first === Infinity ? null : ev.first === ev.bakeShown ? "bake" : "exact";
    const bk = M().bake;
    return { ev, frames: stats(gaps), over100: gaps.filter((g) => g > 100).length, log: bk?.log, baker: bk?.baker?.stats };
  };
  B.orbit = async (n = 120, rad = 0.015) => {
    const ex = () => M().exact;
    await frame(); await frame();
    const orbit = []; let last = await frame(), bakeSeen = 0, quadSeen = 0;
    for (let i = 0; i < n; i++) { B.turn(rad); const t = await frame(); orbit.push(t - last); last = t; if (M().bake?.group.visible) bakeSeen++; if (ex().quad.visible) quadSeen++; }
    const t0 = performance.now(), post = [];
    for (let i = 0; i < 6000; i++) { const t = await frame(); post.push(t - last); last = t; const e = ex(); if (B.lost != null) break; if (e.complete && !M().busy && e.quad.visible && t - t0 > 300) break; }
    return { lostAt: B.lost, now: Math.round(performance.now() - B.t0), orbit: stats(orbit), orbitOver50: orbit.filter((g) => g > 50).length, bakeSeen, quadSeen, post: stats(post), settleMs: Math.round(performance.now() - t0), complete: !!ex().complete, quadBack: !!ex().quad.visible };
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
      fragmentShader: "in float vD; in vec3 vK; in vec3 vF; uniform int uFin; layout(location = 0) out highp vec4 o; void main() { if (vK.x > 0.5) discard; o = uFin == 1 ? vec4(vF.x, vF.y > 0.5 ? 1.0 : 0.0, vF.z > 0.5 ? 1.0 : 0.0, 1.0) : vec4(vD, vK.y > 0.5 ? 1.0 : 0.0, vK.z > 0.5 ? 1.0 : 0.0, 1.0); }",
      uniforms: { uFin: { value: fin ? 1 : 0 } } });
    const meshes = fin ? [bk.finMesh] : [bk.leftMesh, bk.refineMesh].filter(Boolean);
    const sc = new THREE.Scene();
    const keep = meshes.map((x) => [x, x.material, x.visible, x.parent, x.matrix.clone(), x.matrixAutoUpdate]);
    const prev = r.getRenderTarget(), cc = r.getClearColor(new THREE.Color()), ca = r.getClearAlpha();
    bk.group.updateWorldMatrix(true, false);
    for (const x of meshes) { x.material = mat; x.visible = true; sc.add(x); x.matrixAutoUpdate = false; x.matrix.copy(bk.group.matrixWorld); }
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
  B.gl = () => { const v = window.__marcam.state.three, gl = v.renderer.getContext(), e = gl.getExtension("WEBGL_debug_renderer_info"); return { renderer: e ? gl.getParameter(e.UNMASKED_RENDERER_WEBGL) : "", lost: gl.isContextLost(), geometries: v.renderer.info.memory.geometries, textures: v.renderer.info.memory.textures }; };
  return true;
})()`;

try {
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

  // Material left on
  R.left = await call("window.__bk.watch('left', 'left')");
  say(`material left: first picture ${R.left.ev.first} ms (${R.left.ev.firstWas}); exact whole ${R.left.ev.exactWhole} ms; bake first level ${R.left.ev.bakeFirstLevel}, done ${R.left.ev.bakeDone} ms`);
  for (const l of R.left.log || []) say(`  ${l.kind} ${l.h} mm: ${l.samples} samples (${l.verts} vertices), ${l.rays} rays, ${l.ms} ms (cpu ${l.cpuMs}, read ${l.readMs}), at ${l.sinceStart} ms${l.skipped ? " SKIPPED: " + l.skipped : ""}`);
  await sleep(500);
  await shot("left-exact");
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
    await waitFor(() => js("!!window.__marcam.state.machining.bake?.group.visible"), "the bake held in view", 20000);
    await sleep(400);
    await shot("left-bake-turned");
    await js("window.__marcam.surfaceBakeHold = false; window.__marcam.kickView(); true");
    await waitFor(() => js("!!window.__marcam.state.machining.exact?.quad.visible"), "the exact picture back", 60000);
  }

  if (!has("--no-finish")) {
    R.finish = await call("window.__bk.watch('finish', 'finish')");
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
      await waitFor(() => js("!!window.__marcam.state.machining.bake?.finMesh?.visible && !!window.__marcam.state.machining.bake?.group.visible"), "the bake held in view", 20000);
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
  R.glEnd = await call("window.__bk.gl()");
  R.bake = await js("(() => { const b = window.__marcam.state.machining.bake; return b ? { failed: b.failed || null, log: b.log, baker: b.baker?.stats } : null; })()");
  R.errors = app.pageErrors();
  if (has("--assert")) {
    const L = R.left, o = R.orbitLeft2, d = R.diffLeft;
    if (L.ev.firstWas !== "bake") fails.push(`the first picture was ${L.ev.firstWas}, not the bake`);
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
  try { R.debug = await js("(() => { const m = window.__marcam.state.machining, e = m.exact, b = m.bake; return { busy: m.busy, meshShown: !!m.meshShown, meshStill: m.meshStill, exact: e ? { ready: e.ready, complete: e.complete, showing: e.showing, quad: e.quad.visible, job: e.job ? { cursor: e.job.cursor, kind: e.job.lastKind, resume: e.job.resume?.phase } : null, mv: !!e.mv, prev: !!e.prev, prevExact: e.prevExact, batchOf: String(e.batchOf && (e.batchOf.cut != null ? 'job' : e.batchOf)), fence: !!e.fence, noReuse: e.noReuse, skipped: m.exactSkipped } : null, bake: b ? { failed: b.failed, done: b.done, building: !!b.building, task: b.task ? { kind: b.task.kind, h: b.task.h, from: b.task.from, rays: b.task.rays, gen: !!b.task.gen } : null, vis: b.group.visible, log: b.log, phase: b.baker?.phase, live: b.baker?.live, stats: b.baker?.stats } : null }; })()"); } catch (e) { R.debug = String(e.message); }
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
