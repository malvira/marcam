// Frame times after an orbit ends, Material left on: the sharp view's resume batches are sized to about
// RESUME_MS each, so no frame after a turn takes 0.4 to 1 s. An orbit of 120 frames, then every frame's
// interval until the picture is whole: p50/p95/worst, and the settle. --assert <ms> fails when the worst
// frame after the orbit is longer.
//
//   MARCAM_E2E_GPU=1 node web/tests/post_orbit_frames.mjs --project <file | example> [--size 2560x1440]
//       [--assert 300] [--url http://127.0.0.1:8000/web/] [--out <dir>] [--name <file>] [--orbits 3]
//
// --orbits <n>: the orbit made n times in the one page (the first is the first after the page's load), each one's
// settle and what the CPU hand-off did in it (`tail`: the lines of exactTailLog it added; `held`: the longest a mesh
// job was out, ms, and how many frames had one out) under `orbits` in the JSON; the frame limits judge the first.
//
// Needs the GPU (the PC test lock); stops on a GPU reset (nvlddmkm 153).
import { mkdirSync, writeFileSync, existsSync } from "node:fs";
import { join, resolve } from "node:path";
import { endTiming } from "./gpu_guard.mjs";
import { gpuResets, sleep, startApp, waitFor } from "./harness.mjs";

const arg = (k, d) => (process.argv.includes(k) ? process.argv[process.argv.indexOf(k) + 1] : d);
const project = arg("--project", "knob");
const out = resolve(arg("--out", "."));
const name = arg("--name", "post_orbit");
const limit = +arg("--assert", 0);
const [W, H] = arg("--size", "").split("x").map(Number);
mkdirSync(out, { recursive: true });
const T0 = new Date();
const say = (w) => process.stderr.write(`[${((Date.now() - T0.getTime()) / 1000).toFixed(0)} s] ${w}\n`);
const flags = arg("--flags", "");
const orbits = Math.max(1, +arg("--orbits", 1));
const url = arg("--url", "");
const app = await startApp(url ? { url } : {});
const { js, S } = app;
if (W && H) await S("Emulation.setDeviceMetricsOverride", { width: W, height: H, deviceScaleFactor: 1, mobile: false });
const R = { project, size: null, orbit: null, post: null, stages: {} };
if (!process.env.MARCAM_E2E_GPU) throw new Error("needs the real GPU: MARCAM_E2E_GPU=1 (software GL times mean nothing)");
const complete = () => js("!!window.__marcam.state.machining.exact?.complete && !window.__marcam.state.machining.busy");
const guard = () => { if (gpuResets(T0)) throw new Error("the GPU was reset: stopped"); };

try {
  await js("(() => { const m = window.__marcam.state.machining; if (!m.view.stock) window.__marcam.machining.toggle('stock'); for (let i = 0; i < 3 && m.view.paths !== 'off'; i++) window.__marcam.machining.toggle('paths'); return true; })()");
  await waitFor(() => js("document.body.dataset.state === 'done' && !!window.__marcam.state.result"), "started", 120000);
  await js("window.__r0 = window.__marcam.state.result; true");
  const tPlan = Date.now();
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
  R.stages.planWallMs = Date.now() - tPlan;
  say("planned");

  await js("window.__turn = (rad) => { const v = window.__marcam.state.three; const T = v.controls.target.clone(); v.camera.position.sub(T).applyAxisAngle(new v.THREE.Vector3(0, 0, 1), rad).add(T); v.controls.update(); window.__marcam.kickView?.(); return true; }; true");
  R.size = await js("(() => { const c = window.__marcam.state.three.renderer.domElement; return [c.width, c.height]; })()");
  await js("(() => { window.__marcam.machining.toggle('left'); return true; })()");
  await waitFor(() => js("!!window.__marcam.state.machining.exact"), "the exact stock made", 600000);
  await waitFor(complete, "Material left whole", 600000);
  await sleep(1500);
  // (--flags '{"exactResumeMs":80}': globalThis.__marcam properties set before the orbit; the resume trace is kept)
  if (flags) await js(`Object.assign(window.__marcam, ${flags}); true`);
  await js("window.__marcam.exactResumeTrace = true; true");
  // the orbit, then the frames until whole
  const one = () => js(`await (async () => {
    const exact = () => window.__marcam.state.machining.exact;
    const frame = () => new Promise((r) => requestAnimationFrame(() => r(performance.now())));
    const stats = (a) => { const s = [...a].sort((x, y) => x - y); const q = (p) => +s[Math.min(s.length - 1, Math.floor(s.length * p))].toFixed(1); return { n: s.length, p50: q(0.5), p95: q(0.95), worst: +s[s.length - 1].toFixed(1) }; };
    await frame(); await frame();
    exact().longestBatch = 0;
    const jobs0 = exact().swaps || 0;
    const tl0 = (window.__marcam.exactTailLog || []).length, mesh = () => window.__marcam.state.machining.exactMesh;
    let heldMax = 0, heldFrames = 0;
    const orbit = []; let last = await frame(), reopened = false;
    for (let i = 0; i < 120; i++) { window.__turn(0.015); const t = await frame(); orbit.push(t - last); last = t; if (!exact().complete) reopened = true; }
    const t0 = performance.now(), post = [];
    for (let i = 0; i < 4000; i++) { const t = await frame(); post.push(t - last); last = t; const hm = mesh()?.heldMs?.() || 0; heldMax = Math.max(heldMax, hm); if (mesh()?.jobs?.size) heldFrames++; const e = exact(); if (e.complete && !window.__marcam.state.machining.busy && t - t0 > 300) break; }
    const e = exact();
    return JSON.stringify({ orbit: stats(orbit), post: stats(post), settleMs: Math.round(performance.now() - t0), complete: !!e.complete, reopened, newPictures: (e.swaps || 0) - jobs0, longestBatchMs: +(e.longestBatch || 0).toFixed(1), passes: e.lastJob?.passes, resumed: e.lastJob?.resumed, trace: e.lastJob?.trace, tail: (window.__marcam.exactTailLog || []).slice(tl0), held: [Math.round(heldMax), heldFrames], warmed: !!e.tail?.warmed });
  })()`);
  const res = JSON.parse(await one());
  Object.assign(R, res);
  guard();
  say(`orbit p50 ${res.orbit.p50} p95 ${res.orbit.p95} worst ${res.orbit.worst}; after: p50 ${res.post.p50} p95 ${res.post.p95} worst ${res.post.worst} ms over ${res.post.n} frames, settle ${res.settleMs} ms, longest batch ${res.longestBatchMs} ms`);
  R.orbits = [{ settleMs: res.settleMs, tail: res.tail, held: res.held, warmed: res.warmed, resumed: res.resumed }];
  say(`  hand-off: ${JSON.stringify(res.tail)}, mesh held ${JSON.stringify(res.held)}, warmed ${res.warmed}`);
  for (let k = 1; k < orbits; k++) {
    await sleep(1500);
    const o = JSON.parse(await one());
    guard();
    R.orbits.push({ settleMs: o.settleMs, tail: o.tail, held: o.held, warmed: o.warmed, resumed: o.resumed });
    say(`orbit ${k + 1}: settle ${o.settleMs} ms, hand-off: ${JSON.stringify(o.tail)}, mesh held ${JSON.stringify(o.held)}`);
  }
  if (!res.reopened) throw new Error("the orbit never started a new picture (the check measured nothing)");
  if (!res.complete) throw new Error("the picture was not whole after 4000 frames");
  if (limit && res.post.worst > limit) R.overBudget = `a frame after the orbit took ${res.post.worst} ms (limit ${limit})`;
  R.errors = app.pageErrors();
} catch (e) {
  R.error = e.message;
  R.errors = app.pageErrors();
} finally {
  writeFileSync(join(out, `${name}.json`), JSON.stringify(R, null, 1));
  console.log(JSON.stringify({ size: R.size, orbit: R.orbit, post: R.post, settleMs: R.settleMs, settles: R.orbits?.map((o) => o.settleMs), error: R.error || R.overBudget }));
  await app.close();
  await endTiming(R.overBudget ? [R.overBudget] : [], R.error ? [R.error] : []);
}
