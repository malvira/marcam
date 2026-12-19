// Material left GPU-speed trials (eval branch eval/matleft-gpu-speed): the resume rounds' live rays, the governor held off for
// resume batches (exactGovResume), and resume draws coalesced over the live tiles (exactCoalesce), each against the same turn,
// round-robin, picture bytes compared with the baseline's. Wrap in ONE pc-test-lock hold; MARCAM_E2E_GPU=1.
//   node web/tests/matleft_gpuspeed.mjs --project <file> --out <dir> [--name impeller] [--rounds 3]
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


  // --- trials
  const rounds = +arg("--rounds", 3);
  const modes = {
    base: {},
    gov: { exactGovResume: true },
    coal: { exactCoalesce: 16384 },
    both: { exactGovResume: true, exactCoalesce: 16384 },
  };
  await js(`window.__resetCam = () => { const c = ${JSON.stringify(R.camera)}; const v = window.__marcam.state.three; v.camera.position.fromArray(c.pos); v.controls.target.fromArray(c.target); v.controls.update(); window.__marcam.kickView?.(); }; true`);
  const shot = async () => {
    const r = await S("Page.captureScreenshot", { format: "png" });
    const { createHash } = await import("node:crypto");
    return createHash("sha1").update(r.data).digest("hex");
  };
  const setMode = (m) => js(`(() => { const M = window.__marcam; delete M.exactGovResume; delete M.exactCoalesce; M.exactResumeStats = true; Object.assign(M, ${JSON.stringify(modes[m])}); return true; })()`);
  R.trials = [];
  for (let rd = 0; rd < rounds; rd++) {
    for (const m of Object.keys(modes)) {
      await setMode("base");
      await js("window.__resetCam(); true");
      await sleep(300);
      await waitFor(complete, "whole at the start camera", 120000);
      await js("window.__marcam.machining.state ? 0 : 0; true");
      // (the governor's scale back to its start so each trial begins the same)
      await js("(() => { const q = window.__marcam.state.machining.exact; q.workScale = 0.5; q.tickTiles = 4; q.slowestBatch = 0; return true; })()");
      await setMode(m);
      const t = await turn(`${m} round ${rd + 1}`);
      await sleep(400);
      t.hash = await shot();
      t.mode = m;
      t.workScale = await js("window.__marcam.state.machining.exact.workScale");
      delete t.batchList;
      R.trials.push(t);
      say(`${m} ${rd + 1}: ${t.wallMs} ms, GPU ${t.gpuTotalMs} ms, scale ${t.workScale}, ${t.hash.slice(0, 8)}`);
    }
  }
  // the live rays by round and the trace, one turn each in two modes (the stats' readback slows a round)
  R.live = {};
  for (const m of ["base", "coal"]) {
    await setMode("base");
    await js("window.__resetCam(); true");
    await sleep(300);
    await waitFor(complete, "whole", 120000);
    await js("(() => { const q = window.__marcam.state.machining.exact; q.workScale = 0.5; q.tickTiles = 4; q.slowestBatch = 0; return true; })()");
    await setMode(m);
    await js("window.__marcam.exactResumeStats = true; window.__marcam.exactResumeTrace = true; true");
    await js("window.__turn(0.2); true");
    await sleep(100);
    await waitFor(complete, "settled", 120000);
    R.live[m] = JSON.parse(await js("(() => { const q = window.__marcam.state.machining.exact; return JSON.stringify({ trace: q.lastJob?.trace || null, stopped: q.lastJob?.stopped, resumed: q.lastJob?.resumed }); })()"));
    await js("window.__marcam.exactResumeStats = false; window.__marcam.exactResumeTrace = false; true");
    await guard();
  }
  await setMode("base");

} catch (e) {
  R.error = e.message;
  R.errors = app.pageErrors();
} finally {
  writeFileSync(join(out, `${name}.json`), JSON.stringify(R, null, 1));
  console.log(JSON.stringify({ stages: R.stages, error: R.error, turns: R.turns.map((t) => ({ wallMs: t.wallMs, gpuBusyPct: t.gpuBusyPct })) }));
  await app.close();
  process.exit(R.error ? 1 : 0);
}
