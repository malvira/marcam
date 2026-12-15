// The exact stock the same however it came to be drawn: coloured again, turned and come to rest,
// played on, sought back, each against the same view cast whole afresh, sample by sample (read
// back from the GPU). Nothing allowed a large difference: no pixel's stock there in one and not
// the other, none's operation, none's hit point 0.02 mm away, none's colour.
//
//   node web/tests/exact_same.mjs [--project <file | example>] [--setup <id>]
import { existsSync, mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { gpuResets, sleep, startApp, waitFor } from "./harness.mjs";

const arg = (k, d) => (process.argv.includes(k) ? process.argv[process.argv.indexOf(k) + 1] : d);
const project = arg("--project", "knob");
const setup = arg("--setup", "");
const T0 = new Date();
// (`--resume-only`: done after the resumed rays' checks)
const RESUME_ONLY = Symbol("resume only");
const app = await startApp();
const { js, S } = app;
const fails = [];
const stage = (w) => console.log(`-- ${((Date.now() - T0.getTime()) / 1000).toFixed(0)} s: ${w}`);
const check = (name, ok, detail) => {
  console.log(`${((Date.now() - T0.getTime()) / 1000).toFixed(0)} s ${ok ? "PASS" : "FAIL"}  ${name}  (${JSON.stringify(detail)})`);
  if (!ok) fails.push(name);
  if (gpuResets(T0)) throw new Error("the GPU was reset: stopped");
};
try {
  // (MARCAM_E2E_WARP: D3D11 on the CPU, no GPU touched; the exact picture asked for there anyway)
  if (process.env.MARCAM_E2E_WARP) await js("(window.__marcam.exactOnSoftware = true)");
  await js("(() => { const m = window.__marcam.state.machining; if (!m.view.stock) window.__marcam.machining.toggle('stock'); for (let i = 0; i < 3 && m.view.paths !== 'off'; i++) window.__marcam.machining.toggle('paths'); return true; })()");
  const planned = () => waitFor(() => js("document.body.dataset.state === 'done' && !!window.__marcam.state.result && window.__marcam.state.result !== window.__r0 && window.__marcam.planIdle?.() !== false"), "planned", 900000);
  // (the example the app starts with first, so its plan is not taken for the one asked for)
  await planned();
  await js("window.__r0 = window.__marcam.state.result; true");
  if (existsSync(project)) {
    const doc = await S("DOM.getDocument");
    const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
    await S("DOM.setFileInputFiles", { files: [resolve(project)], nodeId });
    await sleep(1500);
    // (an opened project plans by itself: one that stays unplanned has no operation to plan)
    for (let i = 0; i < 10 && (await js("document.body.dataset.state === 'ready'")); i++) await sleep(1000);
    if (await js("document.body.dataset.state === 'ready'")) throw new Error("opened, and nothing planned: a project without operations?");
  } else if (project !== "knob") await js(`document.getElementById('example').value = '${project}'; document.getElementById('loadExample').click(); true`);
  if (project !== "knob") await planned();
  if (setup) {
    await js("window.__r0 = window.__marcam.state.result; true");
    await js(`(() => { const s = document.getElementById('treeSetup'); s.value = '${setup}'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()`);
    await planned();
  }
  // (the simulation's line under the summary too: while it is pending, its numbers and warnings come
  // in above the view and make it shorter, a picture taken before then not the same size as one
  // after; seen on Mar's impeller as "extents changed and back" red, the same camera 8% smaller)
  await waitFor(() => js("/Simulated stock:/.test(document.getElementById('summary').textContent)"), "the simulation", 300000).catch(() => {});
  stage("planned");
  const drawn = (what) => waitFor(() => js("(() => { const m = window.__marcam.machining.state; return !!m.exact?.complete && !m.busy; })()"), what, 300000);
  await sleep(1000);
  // (no GPU: the app draws the tiles instead, and there is nothing to compare here; waited for, it
  // failed on every machine without one, GitHub's)
  const skipped = await waitFor(() => js("window.__marcam.machining.state.exactSkipped || (window.__marcam.machining.state.exact ? 'no' : '')"), "the exact stock begun, or skipped", 120000);
  if (skipped !== "no") {
    console.log(`SKIP  the exact stock is not drawn here: ${skipped}. The PC's GPU part covers it, per commit: node scripts/gpu-part.mjs (--status <commit>)`);
    await app.close();
    process.exit(0);
  }
  await drawn("the stock at rest");
  stage("drawn at rest");
  // (a program's rounding changed once, about a second after it was first drawn, on the machine
  // this was found on: a point moved by some ten-thousandths of a millimetre; both pictures of
  // a comparison from after it)
  await sleep(3000);
  await js(`(() => {
    const v = window.__marcam.state.three, R = v.renderer, gl = R.getContext();
    const ex = () => window.__marcam.state.machining.exact;
    const frame = () => new Promise((r) => requestAnimationFrame(r));
    const grab = () => { const rt = ex().prev.rt, out = []; gl.bindFramebuffer(gl.FRAMEBUFFER, R.properties.get(rt).__webglFramebuffer); for (const a of [0, 1, 2]) { gl.readBuffer(gl.COLOR_ATTACHMENT0 + a); const b = new Float32Array(4 * rt.width * rt.height); gl.readPixels(0, 0, rt.width, rt.height, gl.RGBA, gl.FLOAT, b); out.push(b); } gl.bindFramebuffer(gl.FRAMEBUFFER, null); R.setRenderTarget(null); return out; };
    const rest = async () => { for (let i = 0; i < 5000; i++) { await frame(); if (ex().complete) return true; } return false; };
    // the view as it is, cast whole afresh: how many casts finished meanwhile
    const fresh = async () => { const e = ex(), n = e.swaps || 0; e.job = null; e.prev = null; e.prevExact = false; e.vals = null; e.complete = false; window.__marcam.kickView?.(); const ok = await rest(); return { ok, whole: !e.lastJob?.copy, casts: (e.swaps || 0) - n, data: grab() }; };
    window.__same = async () => {
      const ok0 = await rest(); const copied = !!ex().lastJob?.copy, A = grab(); const f = await fresh(); const B = f.data;
      const r = { copied, drawn: ok0 && f.ok && f.whole, freshCasts: f.casts, all: A[0].length / 4, stock: 0, coverage: 0, op: 0, far: 0, colour: 0, filled: 0, capped: 0, cappedBg: 0, worstMm: 0, worstColour: 0 };
      for (let k = 0; k < A[0].length; k += 4) {
        const a = A[0][k + 3] > 0.5, b = B[0][k + 3] > 0.5;
        if (!a && !b) continue;
        r.stock++;
        // (a ray stopped at its budget, w 3, in either: not known there, left out; a seeded ray does
        // less work than a fresh one, so one may stop where the other did not. The other the stock
        // there, never the background)
        const ca = A[1][k + 3] > 2.75, cb = B[1][k + 3] > 2.75;
        if (ca || cb) { r.capped++; if (ca !== cb && !(ca ? b : a)) r.cappedBg++; continue; }
        if (a !== b) { r.coverage++; continue; }
        if (A[1][k + 3] > 1.2 && A[1][k + 3] < 1.5) r.filled++;
        if (A[2][k + 3] !== B[2][k + 3]) r.op++;
        const d = Math.hypot(A[1][k] - B[1][k], A[1][k + 1] - B[1][k + 1], A[1][k + 2] - B[1][k + 2]);
        const c = Math.abs(A[0][k] - B[0][k]) + Math.abs(A[0][k + 1] - B[0][k + 1]) + Math.abs(A[0][k + 2] - B[0][k + 2]);
        if (d > 0.02) r.far++;
        if (c > 0.05) r.colour++;
        r.worstMm = Math.max(r.worstMm, d);
        r.worstColour = Math.max(r.worstColour, c);
      }
      r.worstMm = +r.worstMm.toFixed(5);
      r.worstColour = +r.worstColour.toFixed(4);
      return JSON.stringify(r);
    };
    // (rays stopped at their budget and resumed: the view cast whole afresh with each ray's work in a
    // draw at most \`b\` (many stopped, each resumed from where it stopped, round after round) and at
    // \`ref\` (0: no end), value for value; how many were stopped in the first, and in how many rounds)
    window.__resumed = async (b, ref) => {
      const u = ex().uniforms, keep = u.exWorkMax.value;
      window.__marcam.exactResumeStats = true;
      u.exWorkMax.value = b;
      const fa = await fresh();
      const ja = ex().lastJob;
      u.exWorkMax.value = ref;
      const fb = await fresh();
      u.exWorkMax.value = keep;
      window.__marcam.exactResumeStats = false;
      await fresh();
      const A = fa.data, B = fb.data;
      const r = { budget: b, ref, drawn: fa.ok && fb.ok && fa.whole && fb.whole, rounds: ja?.resumed || 0, stoppedFirst: ja?.stopped?.[0]?.[1] ?? null, all: A[0].length / 4, stock: 0, coverage: 0, op: 0, left: 0, differ: 0, colour: 0, worstMm: 0, worstColour: 0 };
      for (let k = 0; k < A[0].length; k += 4) {
        const a = A[0][k + 3] > 0.5, bb = B[0][k + 3] > 0.5;
        if (!a && !bb) continue;
        r.stock++;
        if (A[1][k + 3] > 2.75 || B[1][k + 3] > 2.75) { r.left++; continue; }
        if (a !== bb) { r.coverage++; if (!r.at) { const W = ex().prev.rt.width, i = k / 4; r.at = [i % W, Math.floor(i / W), [0, 1, 2].map((t) => Array.from(A[t].slice(k, k + 4))), [0, 1, 2].map((t) => Array.from(B[t].slice(k, k + 4)))]; } continue; }
        if (A[2][k + 3] !== B[2][k + 3]) r.op++;
        let d = false;
        for (const t of [0, 1, 2]) for (let q = 0; q < 4; q++) if (A[t][k + q] !== B[t][k + q]) d = true;
        if (d) { r.differ++; const W = ex().prev.rt.width; (r.tiles ||= {})[Math.floor(((k / 4) % W) / 128) + ',' + Math.floor(k / 4 / W / 128)] = 1; }
        const mm = Math.hypot(A[1][k] - B[1][k], A[1][k + 1] - B[1][k + 1], A[1][k + 2] - B[1][k + 2]);
        const c = Math.abs(A[0][k] - B[0][k]) + Math.abs(A[0][k + 1] - B[0][k + 1]) + Math.abs(A[0][k + 2] - B[0][k + 2]);
        if (c > 0.05) r.colour++;
        r.worstMm = Math.max(r.worstMm, mm);
        r.worstColour = Math.max(r.worstColour, c);
      }
      r.worstMm = +r.worstMm.toFixed(5);
      r.worstColour = +r.worstColour.toFixed(4);
      r.tiles = Object.keys(r.tiles || {}).length;
      return JSON.stringify(r);
    };
    window.__grab0 = () => { window.__g0 = grab(); return true; };
    // (how many values of each picture differ: colour, point, normal; the most any does)
    window.__same0 = () => { const B = grab(), A = window.__g0, n = [0, 0, 0], w = [0, 0, 0]; for (const t of [0, 1, 2]) for (let k = 0; k < A[t].length; k++) if (A[t][k] !== B[t][k]) { n[t]++; w[t] = Math.max(w[t], Math.abs(A[t][k] - B[t][k])); } return { n, worst: w }; };
    // (the same as a person sees it, and where the samples are: the pixels of the stock whose shown
    // colour, of 255, differs; those there in one only, or of another operation; how far a point is)
    window.__near0 = () => { const B = grab(), A = window.__g0, r = { stock: 0, pixels: 0, coverage: 0, op: 0, mm: 0 }; for (let k = 0; k < A[0].length; k += 4) { const a = A[0][k + 3] > 0.5, b = B[0][k + 3] > 0.5; if (!a && !b) continue; r.stock++; if (A[1][k + 3] > 2.75 || B[1][k + 3] > 2.75) { r.capped = (r.capped || 0) + 1; continue; } if (a !== b) { r.coverage++; continue; } if (A[2][k + 3] !== B[2][k + 3]) r.op++; let d = false; for (let q = 0; q < 3; q++) if (Math.round(255 * A[0][k + q]) !== Math.round(255 * B[0][k + q])) d = true; if (d) r.pixels++; r.mm = Math.max(r.mm, Math.hypot(A[1][k] - B[1][k], A[1][k + 1] - B[1][k + 1], A[1][k + 2] - B[1][k + 2])); } r.all = A[0].length / 4; r.share = r.pixels / r.all; return r; };
    window.__diff0 = () => { const B = grab(), A = window.__g0, W = ex().prev.rt.width, first = []; let pixels = 0; for (let k = 0; k < A[0].length; k += 4) { let d = false; for (const t of [0, 1, 2]) for (let q = 0; q < 4; q++) if (A[t][k + q] !== B[t][k + q]) d = true; if (!d) continue; pixels++; if (first.length < 2000) first.push({ x: (k / 4) % W, y: Math.floor(k / 4 / W), before: [0, 1, 2].map((t) => [...A[t].slice(k, k + 4)]), after: [0, 1, 2].map((t) => [...B[t].slice(k, k + 4)]) }); } return JSON.stringify({ pixels, W, first }); };
    window.__png0 = (which) => { const P = which === "before" ? window.__g0 : grab(), W = ex().prev.rt.width, H = ex().prev.rt.height, c = document.createElement("canvas"); c.width = W; c.height = H; const x = c.getContext("2d"), im = x.createImageData(W, H); for (let y = 0; y < H; y++) for (let i = 0; i < W; i++) { const s = 4 * (y * W + i), d = 4 * ((H - 1 - y) * W + i); for (let q = 0; q < 3; q++) im.data[d + q] = 255 * Math.min(1, Math.max(0, P[0][s + q])); im.data[d + 3] = P[0][s + 3] > 0.5 ? 255 : 0; } x.putImageData(im, 0, 0); return c.toDataURL("image/png"); };
    return true;
  })()`);
  // (Mar: "allow it") the GPU answers the same cast, its program's every value the same, one of two
  // ways: 85 of 551,586 pixels shown differently, a point 0.00051 mm off at most (measured on the
  // knob, 20 moves of the view away and back). Up to 0.05% of the view's pixels and 0.001 mm;
  // none of the stock there in one only, none another operation's
  const ALLOWED = 0.0005, ALLOWED_MM = 0.001;
  const same = async (what) => {
    const r = JSON.parse(await js("await window.__same()"));
    // (rays stopped at their budget: resumed until done, none left in a picture at rest, none shown
    // as a neighbour's)
    check(`${what}: as cast whole afresh, none far off`, r.drawn && r.freshCasts >= 1 && r.stock > 5000 && r.coverage === 0 && r.op === 0 && r.far === 0 && r.colour <= ALLOWED * r.all && r.filled === 0 && r.capped === 0, r);
    return r;
  };
  await same("at rest");
  // rays stopped at a small budget and resumed, against every ray to its end (`--resume-ref`, 0: no
  // budget; Mar's impeller uncapped holds the GPU near its driver's reset: its default budget instead)
  {
    const ref = Number(arg("--resume-ref", "0"));
    // (the work scale held at 1 meanwhile: the budget each ray is given the same on every GPU, the
    // same rays stopped at the same places run after run; `--resume-budgets a,b,..` several,
    // `--resume-rest <n>` the resumed draws' budget apart (0: none), and `--resume-only` none of the
    // checks after)
    await js("(window.__marcam.exactWorkScale = 1, true)");
    if (arg("--resume-rest", null) != null) await js(`(window.__marcam.exactResumeWork = ${Number(arg("--resume-rest"))}, true)`);
    for (const b of arg("--resume-budgets", arg("--resume-budget", "3000")).split(",").map(Number)) {
    // (Mar, 2026-12-10: "allow whole tiles") the GPU's cast of the knob takes one of two answers tile
    // by tile, whole 128 px tiles a ten-thousandth of a millimetre apart, the same with no budget at
    // all and on the shader before this one (v4.3.1): how many pixels differ is not held to the
    // allowance. Each the stock in both or neither, of the same operation, its colour as the
    // allowance holds it and its point within 0.002 mm (the tiles differing printed). (Mar,
    // 2026-12-13: "allow 0.002mm") the RTX 5080's two answers reach 0.00118 mm on 11 whole tiles
    // at budgets of 1,000 and more, with no budget too: 0.001 mm held this check red there
    const TILE_MM = 0.002;
    const r = JSON.parse(await js(`await window.__resumed(${b}, ${ref})`));
    check(`rays stopped at a budget of ${b} and resumed: as cast ${ref ? `at ${ref}` : "with no budget"}`, r.drawn && r.rounds >= 1 && r.stoppedFirst > 0 && r.left === 0 && r.coverage === 0 && r.op === 0 && r.colour <= ALLOWED * r.all && r.worstMm <= TILE_MM, r);
    }
    await js("(delete window.__marcam.exactWorkScale, delete window.__marcam.exactResumeWork, true)");
  }
  if (process.argv.includes("--resume-only")) throw RESUME_ONLY;
  // material left on, its extents changed, and off: the same picture back
  const set = async (f) => {
    await js(`(() => { window.__marcam.${f}; return true; })()`);
    await sleep(400);
    await drawn(f);
  };
  await js("window.__grab0()");
  await set("machining.toggle('left')");
  const changed = await js("window.__same0()");
  await set("setLeftRange(0, 0.2)");
  await set("setLeftRange(0, 0.5)");
  await set("machining.toggle('left')");
  const back = await js("window.__same0()");
  const near = await js("window.__near0()");
  if (!back.n.every((x) => x === 0)) {
    // (kept for whoever looks: both pictures, and the pixels that differ, what and by how much)
    const dir = mkdtempSync(join(tmpdir(), "marcam-exact-same-"));
    const px = JSON.parse(await js("window.__diff0()"));
    writeFileSync(join(dir, "differ.json"), JSON.stringify(px));
    for (const w of ["before", "after"]) writeFileSync(join(dir, `${w}.png`), Buffer.from((await js(`window.__png0("${w}")`)).split(",")[1], "base64"));
    console.log(`-- the pictures and the ${px.pixels} differing pixels: ${dir}; first ${JSON.stringify(px.first.slice(0, 5))}`);
  }
  check("material left on, its extents changed and back, off: as before (and changed meanwhile)", near.coverage === 0 && near.op === 0 && near.share <= ALLOWED && near.mm <= ALLOWED_MM && changed.n[0] > 1000, { near, back, whileOn: changed });
  await set("machining.toggle('left')");
  await same("material left");
  await set("setLeftRange(0, 3)");
  await same("material left, its top at 3 mm (looked for further)");
  await set("setLeftRange(0, 0.5)");
  await set("machining.toggle('left')");
  // turned by a drag, come to rest
  await js("(window.__marcam.exactResumeStats = true, window.__marcam.exactMoveWork = 300, window.__marcam.state.machining.exact && (window.__marcam.state.machining.exact.moveStopped = [], window.__marcam.state.machining.exact.moveRounds = []), true)");
  const c = await js("(() => { const r = document.getElementById('view3d').getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height * 0.55]; })()");
  await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: c[0], y: c[1] });
  await S("Input.dispatchMouseEvent", { type: "mousePressed", x: c[0], y: c[1], button: "left", clickCount: 1 });
  // (slowly, over about 2 s: long enough for moving frames to be cast and shown)
  for (let i = 1; i <= 60; i++) {
    await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: c[0] + (4 * i) / 3, y: c[1] + i / 3, button: "left", buttons: 1 });
    await sleep(process.env.MARCAM_E2E_WARP ? 250 : 33);
  }
  await S("Input.dispatchMouseEvent", { type: "mouseReleased", x: c[0] + 80, y: c[1] + 20, button: "left", clickCount: 1 });
  await sleep(500);
  await drawn("come to rest");
  await same("turned, come to rest");
  {
    // the moving frames as shown: none with a ray still stopped (each frame's stopped rays resumed
    // before it is shown; a small budget, so that some stop)
    const st = JSON.parse(await js("JSON.stringify({ rounds: window.__marcam.state.machining.exact?.moveRounds || [], stopped: window.__marcam.state.machining.exact?.moveStopped || [] })"));
    check("turned: each moving frame shown with none of its rays stopped (resumed first; a part whose whole picture is as quick shows none while it turns)", st.stopped.every((n) => n === 0), st);
    await js("(delete window.__marcam.exactResumeStats, delete window.__marcam.exactMoveWork, true)");
  }
  // the playback: sought on by little and by much, and back
  await js("(() => { document.getElementById('simOpen')?.click(); return true; })()");
  await waitFor(() => js("(() => { const m = window.__marcam.machining.state; return !!(m.open && m.expanded && m.session && !m.busy); })()"), "the playback", 300000);
  const n = await js("window.__marcam.machining.state.session.segments");
  const at = Math.floor(n * 0.3), back4 = Math.floor(n * 0.4);
  let copies = 0;
  stage(`the playback, ${n} moves`);
  // where the part is still while it is cut (a part that turns under the cutter is a view moved)
  const stills = [];
  const pose = async (k) => {
    await js(`await window.__marcam.machining.seek(${k}); true`);
    await sleep(150);
    return js("(() => { const m = window.__marcam.state.machining.exact.mesh.matrixWorld.elements; return [...m]; })()");
  };
  // (from the end, in a few moves: an indexed program may have no more)
  const tries = [...[26, 22, 18, 14, 10].map((x) => [n - x, 3, 8]), ...Array.from({ length: 39 }, (_, f) => [Math.floor((n * (39 - f)) / 40), 30, 100])];
  for (const [k, p, q] of tries) {
    if (stills.length || k < 0) continue;
    const a = await pose(k), b = await pose(k + p), d = await pose(k + q);
    if (a.every((x, i) => Math.abs(x - b[i]) < 1e-9 && Math.abs(x - d[i]) < 1e-9)) stills.push(["where the part is still, sought to", k], [`played on ${p} there`, k + p], [`played on ${q - p} more there`, k + q]);
  }
  for (const [what, to] of [["sought to", at], ["played on 20 moves", at + 20], ["played on 300 more", at + 320], ["played on much", Math.floor(n * 0.6)], ["sought back", back4], ["played on 50", back4 + 50], ...stills]) {
    await js(`await window.__marcam.machining.seek(${to}); true`);
    await sleep(300);
    await drawn(what);
    const r = await same(`the playback, ${what}`);
    if (r.copied) copies++;
  }
  if (project !== "knob") check("played on with the part still: what was not cut copied, the rest cast", copies > 0, { copies, stills });
} catch (e) {
  if (e !== RESUME_ONLY) {
    fails.push(e.message);
    console.log("FAIL ", e.message);
  }
} finally {
  const errs = app.pageErrors();
  if (errs.length) {
    fails.push("page errors");
    console.log("FAIL  page errors", JSON.stringify(errs).slice(0, 800));
  }
  console.log(fails.length ? `${fails.length} FAILED` : "ALL PASS");
  await app.close();
  process.exit(fails.length ? 1 : 0);
}
