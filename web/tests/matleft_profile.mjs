// Material left's pipeline profiled (eval branch eval/matleft-profile; measurement only): the stages
// from the project open to the settled picture, a turn's batches by kind with the GPU's own clock
// (EXT_disjoint_timer_query_webgl2), the per-tile cost, how much of a settle the GPU is busy for,
// the JS time in the exact stock's calls, an orbit's frames, and ablations.
//
//   MARCAM_E2E_GPU=1 node web/tests/matleft_profile.mjs --project <file | example> --out <dir> [--name impeller]
//
// Needs the GPU; wrap in pc-test-lock.sh (one hold). Stops on a GPU reset (nvlddmkm 153) and on any
// batch over 2500 ms on the GPU clock (a batch is several draws; a TDR is one draw over 2 s).
import { mkdirSync, writeFileSync, existsSync } from "node:fs";
import { join, resolve } from "node:path";
import { gpuResets, sleep, startApp, waitFor } from "./harness.mjs";

const arg = (k, d) => (process.argv.includes(k) ? process.argv[process.argv.indexOf(k) + 1] : d);
const project = arg("--project", "knob");
const out = resolve(arg("--out", "."));
const name = arg("--name", "profile");
mkdirSync(out, { recursive: true });
const T0 = new Date();
const say = (w) => process.stderr.write(`[${((Date.now() - T0.getTime()) / 1000).toFixed(0)} s] ${w}\n`);
const app = await startApp();
const { js, S } = app;
const R = { project, stages: {}, turns: [], tiles: null, ceiling: [], ablation: {}, orbit: null, resume: null };
const complete = () => js("!!window.__marcam.state.machining.exact?.complete && !window.__marcam.state.machining.busy");
const guard = async () => {
  if (gpuResets(T0)) throw new Error("the GPU was reset: stopped");
  const worst = await js("Math.max(0, ...((window.__marcam.exactProf?.batches) || []).map((b) => b.gpuMs || 0))");
  if (worst > 2500) throw new Error(`a batch took ${worst} ms on the GPU: stopped`);
};

// the page's helpers: the turn, the batch summary, the CPU wrappers
const helpers = `
window.__turn = (rad) => { const v = window.__marcam.state.three; const T = v.controls.target.clone(); v.camera.position.sub(T).applyAxisAngle(new v.THREE.Vector3(0, 0, 1), rad).add(T); v.controls.update(); window.__marcam.kickView?.(); return true; };
window.__sum = (bs) => {
  const by = {};
  for (const b of bs) {
    const k = b.kind;
    const o = (by[k] ||= { n: 0, tiles: 0, gpuMs: 0, gpuN: 0, gpuMax: 0, wallMs: 0 });
    o.n++; o.tiles += b.tiles || 0; o.wallMs += b.t1 - b.t0;
    if (b.gpuMs != null) { o.gpuMs += b.gpuMs; o.gpuN++; o.gpuMax = Math.max(o.gpuMax, b.gpuMs); }
  }
  for (const o of Object.values(by)) for (const k of Object.keys(o)) o[k] = +o[k].toFixed(2);
  return by;
};
window.__wrap = () => {
  const m = window.__marcam.state.machining, P = Object.getPrototypeOf(m.exact);
  if (P.__wrapped) return Object.keys(P.__wrapped);
  P.__wrapped = {};
  window.__cpu = {};
  const depth = { n: 0 };
  for (const k of ["step", "runJob", "resumeStep", "reproject", "relight", "moveBands", "moveRound", "castHoles", "takePose", "resumeCopyMark", "backgroundMask", "sweepRetired", "screenRect", "barRect"]) {
    const f = P[k];
    if (typeof f !== "function") continue;
    P.__wrapped[k] = f;
    P[k] = function (...a) {
      const t = performance.now();
      try { return f.apply(this, a); } finally { const d = performance.now() - t; const o = (window.__cpu[k] ||= { n: 0, ms: 0, max: 0 }); o.n++; o.ms += d; o.max = Math.max(o.max, d); }
    };
  }
  return Object.keys(P.__wrapped);
};
window.__cpuTake = () => { const r = JSON.parse(JSON.stringify(window.__cpu || {})); window.__cpu = {}; for (const o of Object.values(r)) { o.ms = +o.ms.toFixed(1); o.max = +o.max.toFixed(1); } return r; };
true`;

// one turn: the batches, CPU and wall; resolves with the summary
const turn = async (label, rad = 0.2) => {
  await js("window.__marcam.exactProf = { batches: [] }; window.__cpuTake(); true");
  await js(`window.__t0 = performance.now(); window.__turn(${rad}); true`);
  await sleep(100);
  await waitFor(complete, "settled", 120000);
  const wall = await js("performance.now() - window.__t0");
  const bs = JSON.parse(await js("JSON.stringify(window.__marcam.exactProf.batches)"));
  const by = JSON.parse(await js("JSON.stringify(window.__sum(window.__marcam.exactProf.batches))"));
  const cpu = JSON.parse(await js("JSON.stringify(window.__cpuTake())"));
  const ex = JSON.parse(await js("(() => { const q = window.__marcam.state.machining.exact; return JSON.stringify({ settleMs: q.settleMs, wholeMs: q.wholeMs, interimMs: q.lastJob?.interimMs, resumed: q.lastJob?.resumed, stopped: q.lastJob?.stopped, passes: q.lastJob?.passes, workScale: q.workScale, rt: [q.rt?.width, q.rt?.height] }); })()"));
  const gpu = Object.values(by).reduce((n, o) => n + o.gpuMs, 0);
  await guard();
  return { label, wallMs: Math.round(wall), gpuTotalMs: +gpu.toFixed(1), gpuBusyPct: +((100 * gpu) / wall).toFixed(1), batches: bs.length, by, cpu, ex, batchList: bs };
};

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
  R.size = await js("(() => { const c = window.__marcam.state.three.renderer.domElement; return [c.width, c.height]; })()");
  R.camera = await js("(() => { const v = window.__marcam.state.three; return JSON.stringify({ pos: v.camera.position.toArray(), target: v.controls.target.toArray(), fov: v.camera.fov, aspect: v.camera.aspect, ortho: !!v.camera.isOrthographicCamera }); })()").then(JSON.parse);
  await js(helpers);

  // --- A. Material left on: the stages to the first picture
  await js("window.__marcam.exactProf = { batches: [] }; true");
  const tOn = Date.now();
  await js("(() => { window.__marcam.machining.toggle('left'); return true; })()");
  await waitFor(() => js("!!window.__marcam.state.machining.exact"), "the exact stock made", 600000);
  R.stages.toExactObjectMs = Date.now() - tOn;
  await waitFor(() => js("!!window.__marcam.state.machining.exact?.ready"), "its program built", 600000);
  R.stages.toReadyMs = Date.now() - tOn;
  await waitFor(complete, "Material left whole", 600000);
  R.stages.toCompleteMs = Date.now() - tOn;
  R.stages.exact = JSON.parse(await js("(() => { const q = window.__marcam.state.machining.exact; return JSON.stringify({ jobMs: q.jobMs, ctorMs: q.ctorMs, readyMs: q.readyMs, gridMs: q.gridMs, pieces: q.pieceCount, settleMs: q.settleMs, wholeMs: q.wholeMs }); })()"));
  R.stages.firstBatches = JSON.parse(await js("JSON.stringify(window.__sum(window.__marcam.exactProf.batches))"));
  say(`first picture: ${R.stages.toCompleteMs} ms`);
  await sleep(1500);
  await js("window.__wrap(); true");

  // --- B. three turns (the same as matleft_res.mjs's)
  for (let i = 0; i < 3; i++) {
    R.turns.push(await turn(`turn ${i + 1}`));
    say(`turn ${i + 1}: ${R.turns[i].wallMs} ms, GPU busy ${R.turns[i].gpuBusyPct}%`);
    await sleep(500);
  }

  // --- G. the resume rounds' trace, one turn
  await js("window.__marcam.exactResumeTrace = true; true");
  await js("window.__marcam.exactProf = { batches: [] }; true");
  await js("window.__turn(0.2); true");
  await sleep(100);
  await waitFor(complete, "settled", 120000);
  R.resume = JSON.parse(await js("(() => { const q = window.__marcam.state.machining.exact; return JSON.stringify({ trace: q.lastJob?.trace || null, resumed: q.lastJob?.resumed, stopped: q.lastJob?.stopped }); })()"));
  await js("window.__marcam.exactResumeTrace = false; true");
  await guard();

  // --- C. per-tile cost: one tile a batch, the GPU's clock for each
  await js("window.__marcam.exactProfTiles = 1; true");
  const tiles = await turn("one tile a batch");
  await js("window.__marcam.exactProfTiles = 0; true");
  R.tiles = { wallMs: tiles.wallMs, gpuTotalMs: tiles.gpuTotalMs, by: tiles.by, cast: tiles.batchList.filter((b) => b.kind === "cast").map((b) => ({ tile: b.tile, gpuMs: b.gpuMs })), size: tiles.ex.rt };

  // --- D. the scheduler's ceiling: more tiles a batch (a batch of 16 tiles stays short on this GPU)
  for (const n of [1, 2, 4, 8, 16]) {
    await js(`window.__marcam.exactProfTiles = ${n}; true`);
    const t = await turn(`${n} tiles a batch`);
    R.ceiling.push({ tilesPerBatch: n, wallMs: t.wallMs, gpuTotalMs: t.gpuTotalMs, gpuBusyPct: t.gpuBusyPct, batches: t.batches, by: t.by });
    say(`ceiling ${n}: ${t.wallMs} ms, GPU busy ${t.gpuBusyPct}%`);
  }
  await js("window.__marcam.exactProfTiles = 0; true");

  // --- E. ablations: the plain stock (Material left off), the work scale held
  await js("(() => { window.__marcam.machining.toggle('left'); return true; })()");
  await sleep(500);
  await waitFor(complete, "plain stock whole", 300000);
  R.ablation.plain = await turn("Material left off (the plain exact stock)");
  await js("(() => { window.__marcam.machining.toggle('left'); return true; })()");
  await sleep(500);
  await waitFor(complete, "Material left whole", 300000);
  for (const k of [0.25, 1]) {
    await js(`window.__marcam.exactWorkScale = ${k}; true`);
    R.ablation[`workScale ${k}`] = await turn(`work scale held at ${k}`);
  }
  await js("window.__marcam.exactWorkScale = undefined; true");

  // --- F. an orbit, frame by frame
  await js("window.__marcam.exactProf = { batches: [] }; window.__cpuTake(); true");
  R.orbit = JSON.parse(await js(`await (async () => {
    const v = window.__marcam.state.three, m = window.__marcam.state.machining, ex = m.exact;
    const frame = () => new Promise((r) => requestAnimationFrame(() => r(performance.now())));
    await frame(); await frame();
    const dts = []; let last = await frame(), shown = 0;
    for (let i = 0; i < 120; i++) { window.__turn(0.015); const t = await frame(); dts.push(t - last); last = t; if (ex.quad.visible) shown++; }
    const s = [...dts].sort((a, b) => a - b);
    return JSON.stringify({ frames: 120, medianMs: +s[60].toFixed(1), p95Ms: +s[114].toFixed(1), maxMs: +s[119].toFixed(1), by: window.__sum(window.__marcam.exactProf.batches), cpu: window.__cpuTake(), batches: window.__marcam.exactProf.batches.length });
  })()`));
  await waitFor(complete, "settled after the orbit", 120000);
  await guard();
  R.orbit.gpuTotalMs = +Object.values(R.orbit.by).reduce((n, o) => n + o.gpuMs, 0).toFixed(1);
  R.errors = app.pageErrors();
} catch (e) {
  R.error = e.message;
  R.errors = app.pageErrors();
} finally {
  writeFileSync(join(out, `${name}.json`), JSON.stringify(R, null, 1));
  console.log(JSON.stringify({ stages: R.stages, error: R.error, turns: R.turns.map((t) => ({ wallMs: t.wallMs, gpuBusyPct: t.gpuBusyPct })) }));
  await app.close();
  process.exit(R.error ? 1 : 0);
}
