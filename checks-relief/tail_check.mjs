// Material left's slowest rays finished on the CPU (eval, docs/gpu.md "CPU tail"): the same turn with the flag off (the pure
// GPU's picture) and on (`exactCpuTail`), round-robin, the settle time of each and every pixel of the settled picture compared:
// colour, the point (mm), the normal (degrees), nothing-or-stock. Real GPU: MARCAM_E2E_GPU=1; one test on the GPU at a time:
// wrap in chug's pc-test-lock.sh. Stops at a batch over 2500 ms on the GPU's clock.
//   MARCAM_E2E_GPU=1 node web/tests/matleft_stragglers.mjs --project tests/fixtures/op_tests/op_impeller.marcam --out <dir>
//   [--rounds 3] [--rad 0.2] [--tail '{"after":2,"max":300,"workers":4}']
import { mkdirSync, writeFileSync, existsSync, readFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";
const WT = process.env.WT;
const { sleep, startApp, waitFor } = await import(pathToFileURL(join(WT, "web/tests/harness.mjs")).href);
const { llmOverlapped } = await import(pathToFileURL(join(WT, "web/tests/llm_share.mjs")).href);

const arg = (k, d) => (process.argv.includes(k) ? process.argv[process.argv.indexOf(k) + 1] : d);
const project = arg("--project", "knob");
const out = resolve(arg("--out", "."));
const name = arg("--name", "stragglers");
const rounds = +arg("--rounds", 3);
const rad = +arg("--rad", 0.2);
const tailOpt = JSON.parse(arg("--tail", "true"));
// --assert: the allowances (impeller-13's, 1200 live, 8 workers: t 1 um, operation colour 40 px, normals over 1 deg 20 px) checked;
// --dump <file> saves the first pure-GPU picture's points and normals; --against <file> compares it with another build's (main's, with
// the flag off here: t, normals and operations the same within the pure GPU's own noise; its ramp colours differ run to run, so they
// are not compared). --root <dir>: serve another checkout (its web/pkg built; MARCAM_STALE_PKG_OK=1)
const ASSERT = process.argv.includes("--assert");
// --pictures-only: the pictures are what is judged (times are not): the llm-server generating during the run does not make it exit 87
const PICTURES_ONLY = process.argv.includes("--pictures-only");
const allow = { tPx: +arg("--allow-t-px", 0), op: +arg("--allow-op", 40), n1: +arg("--allow-n1", 20), nMax: +arg("--allow-nmax", 15) };
mkdirSync(out, { recursive: true });
const T0 = Date.now();
const say = (w) => process.stderr.write(`[${((Date.now() - T0) / 1000).toFixed(0)} s] ${w}\n`);
const app = await startApp(process.argv.includes("--url") ? { url: arg("--url") } : {});
const FLAGS = JSON.parse(arg("--flags", "{}"));
const { js, S } = app;
const R = { project, tailOpt, size: null, stages: {}, trials: [], diffs: [] };
const complete = () => js("!!window.__marcam.state.machining.exact?.complete && !window.__marcam.state.machining.busy");
const guard = async () => {
  const worst = await js("Math.max(0, ...((window.__marcam.exactProf?.batches) || []).map((b) => b.gpuMs || 0))");
  if (worst > 2500) throw new Error(`a batch took ${worst} ms on the GPU: stopped`);
};
const helpers = `
window.__turn = (rad) => { const v = window.__marcam.state.three; const T = v.controls.target.clone(); v.camera.position.sub(T).applyAxisAngle(new v.THREE.Vector3(0, 0, 1), rad).add(T); v.controls.update(); window.__marcam.kickView?.(); return true; };
// the settled picture's targets: colour, point, normal (the exact stock's own)
window.__read = () => {
  const q = window.__marcam.state.machining.exact, r = window.__marcam.state.three.renderer, gl = r.getContext(), rt = q.rt;
  const W = rt.width, H = rt.height, pv = gl.getParameter(gl.READ_FRAMEBUFFER_BINDING), res = [];
  gl.bindFramebuffer(gl.READ_FRAMEBUFFER, r.properties.get(rt).__webglFramebuffer);
  for (let a = 0; a < 3; a++) { gl.readBuffer(gl.COLOR_ATTACHMENT0 + a); const px = new Float32Array(W * H * 4); gl.readPixels(0, 0, W, H, gl.RGBA, gl.FLOAT, px); res.push(px); }
  gl.readBuffer(gl.COLOR_ATTACHMENT0); gl.bindFramebuffer(gl.READ_FRAMEBUFFER, pv);
  return { W, H, res };
};
window.__keep = (k) => { window.__snaps ||= {}; window.__snaps[k] = window.__read(); return true; };
window.__cmp = (a, b) => {
  const A = window.__snaps[a], B = window.__snaps[b], n = A.W * A.H;
  const o = { pixels: n, colourBig: 0, colourMax: 0, colour: 0, flag: 0, pointMax: 0, pointOver1e3: 0, pointOver1e2: 0, nrmMax: 0, nrmOver1: 0, opDiff: 0, list: [] };
  for (let i = 0; i < n; i++) {
    const c0 = A.res[0], p0 = A.res[1], n0 = A.res[2], c1 = B.res[0], p1 = B.res[1], n1 = B.res[2], k = 4 * i;
    const fa = p0[k + 3] > 0.5 ? 1 : 0, fb = p1[k + 3] > 0.5 ? 1 : 0;
    if (fa !== fb) { o.flag++; if (o.list.length < 8) o.list.push(["flag", i % A.W, Math.floor(i / A.W)]); continue; }
    if (!fa) continue;
    const cd = Math.max(Math.abs(c0[k] - c1[k]), Math.abs(c0[k + 1] - c1[k + 1]), Math.abs(c0[k + 2] - c1[k + 2])); o.colourMax = Math.max(o.colourMax, cd); if (cd > 0.1) o.colourBig++;
    if (Math.abs(c0[k] - c1[k]) + Math.abs(c0[k + 1] - c1[k + 1]) + Math.abs(c0[k + 2] - c1[k + 2]) > 1e-4) { o.colour++; if (o.list.length < 8) o.list.push(["colour", i % A.W, Math.floor(i / A.W)]); }
    const d = Math.hypot(p0[k] - p1[k], p0[k + 1] - p1[k + 1], p0[k + 2] - p1[k + 2]);
    o.pointMax = Math.max(o.pointMax, d); if (d > 1e-3) o.pointOver1e3++; if (d > 1e-2) o.pointOver1e2++;
    const cs = Math.min(1, Math.max(-1, n0[k] * n1[k] + n0[k + 1] * n1[k + 1] + n0[k + 2] * n1[k + 2])), ang = (Math.acos(cs) * 180) / Math.PI;
    o.nrmMax = Math.max(o.nrmMax, ang); if (ang > 1) o.nrmOver1++;
    if (Math.floor(n0[k + 3]) !== Math.floor(n1[k + 3])) o.opDiff++;
  }
  return o;
};
window.__sum = (bs) => { const by = {}; for (const b of bs) { const o = (by[b.kind] ||= { n: 0, gpuMs: 0, gpuMax: 0 }); o.n++; if (b.gpuMs != null) { o.gpuMs += b.gpuMs; o.gpuMax = Math.max(o.gpuMax, b.gpuMs); } } for (const o of Object.values(by)) for (const k of Object.keys(o)) o[k] = +o[k].toFixed(1); return by; };
true`;
const turn = async (label) => {
  await js("window.__marcam.exactProf = { batches: [] }; window.__marcam.exactTailLog = []; true");
  await js(`window.__t0 = performance.now(); window.__turn(${rad}); true`);
  await sleep(100);
  await waitFor(complete, "settled", 180000);
  const wall = await js("performance.now() - window.__t0");
  const by = JSON.parse(await js("JSON.stringify(window.__sum(window.__marcam.exactProf.batches))"));
  const ex = JSON.parse(await js("(() => { const q = window.__marcam.state.machining.exact; return JSON.stringify({ settleMs: q.settleMs, resumed: q.lastJob?.resumed, live: q.lastJob?.liveSeen, passes: q.lastJob?.passes, workScale: q.workScale }); })()"));
  const tail = JSON.parse(await js("JSON.stringify(window.__marcam.exactTailLog || [])"));
  await guard();
  return { label, wallMs: Math.round(wall), by, ex, tail };
};
try {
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
  R.size = await js("(() => { const c = window.__marcam.state.three.renderer.domElement; return [c.width, c.height]; })()");
  R.camera = JSON.parse(await js("(() => { const v = window.__marcam.state.three; return JSON.stringify({ pos: v.camera.position.toArray(), target: v.controls.target.toArray(), fov: v.camera.fov }); })()"));
  await js(helpers);
  await js(`Object.assign(window.__marcam, ${JSON.stringify(FLAGS)}); true`);
  await js("window.__marcam.exactProf = { batches: [] }; window.__marcam.machining.toggle('left'); true");
  await waitFor(() => js("!!window.__marcam.state.machining.exact?.ready"), "its program built", 600000);
  await waitFor(complete, "Material left whole", 600000);
  say("first picture whole");
  R.partSign = await js("window.__marcam.state.machining.exact.uniforms.exPartSign?.value");
  say("exPartSign " + R.partSign);
  await sleep(1500);
  await js(`window.__resetCam = () => { const c = ${JSON.stringify(R.camera)}; const v = window.__marcam.state.three; v.camera.position.fromArray(c.pos); v.controls.target.fromArray(c.target); v.controls.update(); window.__marcam.kickView?.(); }; true`);
  const setMode = (m) => js(`(() => { const M = window.__marcam; if (${m === "tail"}) M.exactCpuTail = ${JSON.stringify(tailOpt)}; else M.exactCpuTail = false; return true; })()`);
  for (let rd = 0; rd < rounds + 1; rd++) {
    for (const m of ["base", "tail"]) {
      await setMode("base");
      await js("window.__resetCam(); true");
      await sleep(300);
      await waitFor(complete, "whole at the start camera", 180000);
      await js("(() => { const q = window.__marcam.state.machining.exact; q.workScale = 0.5; q.tickTiles = 4; q.slowestBatch = 0; return true; })()");
      await setMode(m);
      const t = await turn(`${m} ${rd}`);
      await sleep(400);
      await js(`window.__keep('${m}${rd}'); true`);
      { const v = await js("(() => { const r = document.getElementById('view3d').getBoundingClientRect(); return { x: r.left, y: r.top, width: r.width, height: r.height }; })()"); const { data } = await S("Page.captureScreenshot", { format: "png", clip: { ...v, scale: 1 } }); writeFileSync(join(out, `${m}${rd}.png`), Buffer.from(data, "base64")); }
      t.mode = m;
      // (round 0 is the warm-up of the tail: its workers given the scene; not counted)
      t.warmup = rd === 0;
      R.trials.push(t);
      say(`${m} ${rd}: settle ${t.ex.settleMs?.toFixed?.(0)} ms, wall ${t.wallMs} ms, resumed ${t.ex.resumed}, tail ${JSON.stringify(t.tail.map((x) => ({ live: x.live, cast: x.castMs, waited: x.waitedMs, written: x.written, miss: x.miss, err: x.error })))}`);
    }
    R.diffs.push(JSON.parse(await js(`JSON.stringify(window.__cmp('base${rd}', 'tail${rd}'))`)));
    say(`diff ${rd}: ${JSON.stringify({ ...R.diffs[rd], list: undefined })}`);
    // (base against base: how much the pure GPU's own pictures differ run to run)
    if (rd > 0) R.diffs[rd].baseVsBase = JSON.parse(await js(`JSON.stringify((() => { const o = window.__cmp('base0', 'base${rd}'); delete o.list; return o; })())`));
    await js(`(() => { for (const k of Object.keys(window.__snaps)) if (!/^(base0|base${rd}|tail${rd})$/.test(k)) delete window.__snaps[k]; return true; })()`);
  }
  if (process.argv.includes("--dump") || process.argv.includes("--against")) {
    // (the first pure-GPU picture: points then normals, as the page read them, base64)
    const b64 = await js("(() => { const A = window.__snaps.base0; const u = (f) => { let s = ''; const b = new Uint8Array(f.buffer); for (let i = 0; i < b.length; i += 32768) s += String.fromCharCode(...b.subarray(i, i + 32768)); return btoa(s); }; return JSON.stringify({ W: A.W, H: A.H, pos: u(A.res[1]), nrm: u(A.res[2]) }); })()");
    const mine = JSON.parse(b64);
    const f32 = (s) => { const b = Buffer.from(s, "base64"); return new Float32Array(b.buffer, b.byteOffset, b.length / 4); };
    if (process.argv.includes("--dump")) writeFileSync(arg("--dump", "pic.json"), b64);
    if (process.argv.includes("--against")) {
      const other = JSON.parse(readFileSync(arg("--against", "pic.json"), "utf8"));
      const [p0, n0, p1, n1] = [f32(mine.pos), f32(mine.nrm), f32(other.pos), f32(other.nrm)];
      const o = { size: mine.W === other.W && mine.H === other.H, flag: 0, t1um: 0, op: 0, nrm1deg: 0, nrmMax: 0 };
      for (let i = 0; i < p0.length; i += 4) {
        const a = p0[i + 3] > 0.5, b = p1[i + 3] > 0.5;
        if (a !== b) { o.flag++; continue; }
        if (!a) continue;
        if (Math.hypot(p0[i] - p1[i], p0[i + 1] - p1[i + 1], p0[i + 2] - p1[i + 2]) > 1e-3) o.t1um++;
        if (Math.floor(n0[i + 3]) !== Math.floor(n1[i + 3])) o.op++;
        const ang = (Math.acos(Math.min(1, Math.max(-1, n0[i] * n1[i] + n0[i + 1] * n1[i + 1] + n0[i + 2] * n1[i + 2]))) * 180) / Math.PI;
        o.nrmMax = Math.max(o.nrmMax, ang);
        if (ang > 1) o.nrm1deg++;
      }
      R.against = o;
      say(`against ${arg("--against", "")}: ${JSON.stringify(o)}`);
      if (!o.size || o.flag || o.t1um || o.op || o.nrmMax > 0.1) R.failed = (R.failed || []).concat([`flag off differs from the other build: ${JSON.stringify(o)}`]);
    }
  }
  if (ASSERT) {
    R.failed ||= [];
    if (!R.trials.some((t) => !t.warmup && t.mode === "tail" && t.tail.some((x) => x.written > 0))) R.failed.push("the hand-off never ran (no run's tail log has an answer written into the picture)");
    for (const [i, d] of R.diffs.entries()) {
      if (i === 0) continue;
      if (d.flag) R.failed.push(`round ${i}: stock/nothing differs on ${d.flag} px`);
      if (d.pointOver1e3 > allow.tPx) R.failed.push(`round ${i}: t off by over 1 um on ${d.pointOver1e3} px (allowed ${allow.tPx})`);
      if (d.opDiff > allow.op) R.failed.push(`round ${i}: operation colour differs on ${d.opDiff} px (allowed ${allow.op})`);
      if (d.nrmOver1 > allow.n1) R.failed.push(`round ${i}: normals off by over 1 deg on ${d.nrmOver1} px (allowed ${allow.n1})`);
      const bb = d.baseVsBase;
      if (bb && (bb.flag || bb.pointOver1e3 || bb.opDiff || bb.nrmMax > 0.1)) R.failed.push(`round ${i}: the pure GPU against itself differs (points, operations or normals): ${JSON.stringify({ ...bb, list: undefined })}`);
    }
  }
  // the pure GPU's resume rounds: live rays and time of each batch (the stats' readback slows a round), one turn
  await setMode("base");
  await js("window.__resetCam(); true");
  await sleep(300);
  await waitFor(complete, "whole", 180000);
  await js("(() => { const q = window.__marcam.state.machining.exact; q.workScale = 0.5; q.tickTiles = 4; q.slowestBatch = 0; window.__marcam.exactResumeStats = true; window.__marcam.exactResumeTrace = true; return true; })()");
  await js(`window.__turn(${rad}); true`);
  await sleep(100);
  await waitFor(complete, "settled", 180000);
  R.trace = JSON.parse(await js("(() => { const q = window.__marcam.state.machining.exact; return JSON.stringify({ trace: q.lastJob?.trace, stopped: q.lastJob?.stopped, resumed: q.lastJob?.resumed, settleMs: q.settleMs }); })()"));
  await js("window.__marcam.exactResumeStats = false; window.__marcam.exactResumeTrace = false; true");
} catch (e) {
  R.error = e.message;
  R.errors = app.pageErrors();
} finally {
  // (the llm-server generated at some point of the run, or could not be read: its times are not the app's, or
  // nobody knows; rerun it)
  R.llmOverlapped = await llmOverlapped().catch(() => "unreadable");
  writeFileSync(join(out, `${name}.json`), JSON.stringify(R, null, 1));
  console.log(JSON.stringify({ llmOverlapped: R.llmOverlapped, error: R.error, trials: R.trials.map((t) => [t.label, t.ex.settleMs && Math.round(t.ex.settleMs), t.wallMs]) }));
  await app.close();
  for (const f of R.failed || []) console.log(`FAIL  ${f}`);
  // (beside a server that could not be read, what went wrong is still wrong)
  const wrong = R.error || R.failed?.length;
  process.exit(R.llmOverlapped && !PICTURES_ONLY && !(R.llmOverlapped === "unreadable" && wrong) ? 87 : R.error ? 1 : R.failed?.length ? 1 : 0);
}
