// Measures the surface finish view's cost and looks for its glitches (a probe, not a gate).
//   MARCAM_E2E_GPU=1 node web/tests/finish_perf.mjs [--part knob|impeller|both] [--orbit 5000] [--size 2560x1440] [--dpr 1]
// Per part and mode (none / Material left / Surface finish): the first toggle's hold, frame times
// while orbiting / zooming / panning, the GPU draw of the whole scene at rest (gl.finish() around
// render), and a log of the quad's visibility per frame (flicker). Then toggles, an op edit, a
// resize and a playback with the finish on. Screenshots: web/tests/screenshots/finish_perf/.
// Run on the GPU only inside the PC lock, one at a time.
import { existsSync, mkdirSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { sleep, startApp, waitFor } from "./harness.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const out = join(here, "screenshots", "finish_perf");
mkdirSync(out, { recursive: true });
const arg = (k, d) => { const i = process.argv.indexOf(k); return i > 0 ? process.argv[i + 1] : d; };
const PART = arg("--part", "both");
const ORBIT_MS = +arg("--orbit", 5000);
// --size WxH [--dpr 2]: the view's size in CSS pixels and the device pixel ratio (the drawing buffer is
// W*dpr by H*dpr), emulated; the resize round trips at the end return to it
const SIZE = (arg("--size", null) || "").match(/^(\d+)x(\d+)$/)?.slice(1, 3).map(Number) || null;
const DPR = +arg("--dpr", 1);

const app = await startApp();
const { S, js } = app;
const applySize = async () => {
  if (SIZE || DPR !== 1) await S("Emulation.setDeviceMetricsOverride", { width: SIZE ? SIZE[0] : 1400, height: SIZE ? SIZE[1] : 900, deviceScaleFactor: DPR, mobile: false });
};
if (SIZE || DPR !== 1) console.log(`size ${SIZE ? SIZE.join("x") : "default"} at device pixel ratio ${DPR}`);
await applySize();
const results = [];
const bugs = [];
const say = (...a) => console.log(...a);
let shotN = 0;
const shot = async (name) => {
  const { data } = await S("Page.captureScreenshot", { format: "png" });
  const f = join(out, `${String(++shotN).padStart(2, "0")}_${name}.png`);
  writeFileSync(f, Buffer.from(data, "base64"));
  say(`      shot ${f}`);
  return f;
};
const where = (css, text) => js(`(() => { const re = ${text ? `new RegExp(${JSON.stringify(text)}, 'i')` : "null"}; for (const e of document.querySelectorAll(${JSON.stringify(css)})) { if (re && !re.test(e.textContent.trim() || e.value || e.title || '')) continue; const r = e.getBoundingClientRect(); if (r.width < 2) continue; return [r.left + r.width / 2, r.top + r.height / 2]; } return null; })()`);
const mouse = (type, x, y, o = {}) => S("Input.dispatchMouseEvent", { type, x, y, ...o });
const click = async (css, text) => {
  const p = await where(css, text);
  if (!p) throw new Error(`nothing to click: ${css} ${text ?? ""}`);
  await mouse("mouseMoved", p[0], p[1]);
  await mouse("mousePressed", p[0], p[1], { button: "left", clickCount: 1 });
  await mouse("mouseReleased", p[0], p[1], { button: "left", clickCount: 1 });
};
const press = async (title, want) => {
  const p = await js(`(() => { const b = [...document.querySelectorAll('.view-toggles button')].find((b) => /${title}/.test(b.title)); if (!b) return null; const r = b.getBoundingClientRect(); return b.getAttribute('aria-pressed') === '${want}' ? 'already' : [r.left + r.width / 2, r.top + r.height / 2]; })()`);
  if (!p || p === "already") return p;
  await mouse("mouseMoved", p[0], p[1]);
  await mouse("mousePressed", p[0], p[1], { button: "left", clickCount: 1 });
  await mouse("mouseReleased", p[0], p[1], { button: "left", clickCount: 1 });
  return p;
};
const viewRect = () => js("(() => { const r = document.getElementById('view3d').getBoundingClientRect(); return [r.left, r.top, r.width, r.height]; })()");

// ---- the in-page recorder
const install = () => js(`(() => {
  const fp = (window.__fp = { rec: false, fin: false, dt: [], vis: [], render: [], step: [], lost: 0, long: [], last: performance.now() });
  const m = window.__marcam;
  const v = m.state.three;
  const gl = v.renderer.getContext();
  v.renderer.domElement.addEventListener('webglcontextlost', () => fp.lost++);
  fp.ext = !!gl.getExtension('EXT_disjoint_timer_query_webgl2');
  const r0 = v.renderer.render.bind(v.renderer); fp.r0 = r0;
  v.renderer.render = (s, c) => {
    if (!fp.rec) return r0(s, c);
    if (fp.fin) gl.finish();
    const t = performance.now();
    r0(s, c);
    if (fp.fin) gl.finish();
    fp.render.push(performance.now() - t);
  };
  const mc = m.machining, e0 = mc.exactStep;
  mc.exactStep = () => { if (!fp.rec) return e0(); const t = performance.now(); const r = e0(); fp.step.push(performance.now() - t); return r; };
  try { new PerformanceObserver((l) => { for (const e of l.getEntries()) if (fp.rec) fp.long.push(e.duration); }).observe({ entryTypes: ['longtask'] }); } catch {}
  const loop = (t) => {
    requestAnimationFrame(loop);
    if (!fp.rec) { fp.last = t; return; }
    fp.dt.push(t - fp.last); fp.last = t;
    const ex = mc.state.exact;
    fp.vis.push([ex?.quad.visible ? 1 : 0, ex?.complete ? 1 : 0, mc.state.meshShown ? 1 : 0].join(''));
  };
  requestAnimationFrame(loop);
  return fp.ext;
})()`).then((x) => say(`      (EXT_disjoint_timer_query_webgl2: ${x}; page timing by gl.finish() instead)`));

const rec = (on, fin = false) => js(`(() => { const f = window.__fp; if (${on}) { f.dt = []; f.vis = []; f.render = []; f.step = []; f.long = []; f.last = performance.now(); } f.fin = ${fin}; f.rec = ${on}; return true; })()`);
const take = () => js("(() => { const f = window.__fp; return { dt: f.dt, vis: f.vis, render: f.render, step: f.step, long: f.long, lost: f.lost }; })()");
const q = (a, p) => { if (!a.length) return 0; const s = [...a].sort((x, y) => x - y); return s[Math.min(s.length - 1, Math.floor(p * s.length))]; };
const f1 = (x) => Math.round(x * 10) / 10;
const stats = (r) => {
  const flips = r.vis.reduce((n, v, i) => n + (i && v[0] !== r.vis[i - 1][0] ? 1 : 0), 0);
  const cflips = r.vis.reduce((n, v, i) => n + (i && v[1] !== r.vis[i - 1][1] ? 1 : 0), 0);
  return {
    frames: r.dt.length, med: f1(q(r.dt, 0.5)), p95: f1(q(r.dt, 0.95)), max: f1(Math.max(0, ...r.dt)), over100: r.dt.filter((x) => x > 100).length,
    renderMed: f1(q(r.render, 0.5)), renderMax: f1(Math.max(0, ...r.render)), stepMed: f1(q(r.step, 0.5)), stepMax: f1(Math.max(0, ...r.step)),
    longTasks: r.long.length, longMax: f1(Math.max(0, ...r.long)), quadFlips: flips, completeFlips: cflips, quadHiddenFrames: r.vis.filter((v) => v[0] === "0").length,
  };
};
const guard = (r, what) => {
  if (r.lost || Math.max(0, ...r.dt) > 4000) { say(`ABORT: ${what}: context lost ${r.lost}, longest frame ${Math.max(0, ...r.dt)} ms`); bugs.push(`ABORT ${what}`); throw new Error("abort: GPU trouble"); }
};

// ---- gestures
const orbit = async (ms, name) => {
  const [x0, y0, w, h] = await viewRect();
  const cx = x0 + w / 2, cy = y0 + h / 2;
  await mouse("mouseMoved", cx, cy);
  await mouse("mousePressed", cx, cy, { button: "left", buttons: 1, clickCount: 1 });
  const t0 = Date.now();
  let a = 0;
  while (Date.now() - t0 < ms) {
    a += 0.05;
    await mouse("mouseMoved", cx + 160 * Math.sin(a), cy + 90 * Math.sin(a * 0.7), { button: "left", buttons: 1 });
    await sleep(12);
  }
  await mouse("mouseReleased", cx, cy, { button: "left", clickCount: 1 });
};
const zoom = async (ms) => {
  const [x0, y0, w, h] = await viewRect();
  const cx = x0 + w / 2, cy = y0 + h / 2, t0 = Date.now();
  let k = 0;
  while (Date.now() - t0 < ms) { await mouse("mouseWheel", cx, cy, { deltaX: 0, deltaY: (Math.floor(k++ / 12) % 2 ? 1 : -1) * 60 }); await sleep(30); }
};
const pan = async (ms) => {
  const [x0, y0, w, h] = await viewRect();
  const cx = x0 + w / 2, cy = y0 + h / 2;
  await mouse("mouseMoved", cx, cy);
  await mouse("mousePressed", cx, cy, { button: "right", buttons: 2, clickCount: 1 });
  const t0 = Date.now();
  let a = 0;
  while (Date.now() - t0 < ms) { a += 0.07; await mouse("mouseMoved", cx + 120 * Math.sin(a), cy + 60 * Math.cos(a), { button: "right", buttons: 2 }); await sleep(12); }
  await mouse("mouseReleased", cx, cy, { button: "right", clickCount: 1 });
};
const whole = (mode, ms = 180000) => waitFor(() => js(`(() => { const m = window.__marcam.machining.state; const u = m.exact?.quadMat.uniforms.uFinish.value; return !!m.exact && m.exact.uniforms.exLeftMode.value === ${mode === "none" ? 0 : 1} && u === ${mode === "finish" ? 1 : 0} && !!m.exact.complete && m.exact.quad.visible; })()`), `${mode} whole`, ms).then(() => true, () => false);
const legend = () => js("(() => { const e = document.getElementById('finishBar'); return !!e && !e.classList.contains('hidden') && e.getBoundingClientRect().width > 2; })()");
const legendLeft = () => js("(() => { const e = document.getElementById('leftBar'); return !!e && !e.classList.contains('hidden') && e.getBoundingClientRect().width > 2; })()");

/** Back-to-back full renders at rest, gl.finish() around each: the scene's GPU time. */
const bench = (n = 8) => js(`(() => { const v = window.__marcam.state.three, gl = v.renderer.getContext(); const r0 = window.__fp.r0; const ts = []; for (let i = 0; i < ${n}; i++) { gl.finish(); const t = performance.now(); r0(v.scene, v.camera); gl.finish(); const d = performance.now() - t; ts.push(d); if (d > 600) break; } return ts; })()`);

const modeSet = async (mode) => {
  // exclusive: Surface finish turns Material left off and vice versa
  const t0 = Date.now();
  await rec(true);
  if (mode === "none") { await press("Material left", "false"); await press("Surface finish", "false"); }
  else if (mode === "left") await press("Material left", "true");
  else await press("Surface finish", "true");
  const ok = await whole(mode);
  const ms = Date.now() - t0;
  await rec(false);
  const r = await take();
  guard(r, `toggle ${mode}`);
  return { ok, ms, hold: f1(Math.max(0, ...r.dt)), ...stats(r) };
};

const loadPart = async (which) => {
  await S("Page.navigate", { url: app.url });
  await waitFor(() => js("['ready', 'done'].includes(document.body.dataset.state) && window.__marcam.planIdle?.() !== false"), "the engine", 120000);
  await sleep(1000);
  if (which === "knob") {
    await js("(() => { const s = document.getElementById('example'); s.value = 'knob'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#loadExample");
  } else {
    const local = process.env.MARCAM_FIXTURES_LOCAL || join(here, "..", "..", "..", "fixtures-local");
    const file = join(local, "impeller-adaptive-finish.marcam");
    if (!existsSync(file)) return false;
    await js("(() => { window.confirm = () => true; return true; })()");
    const doc = await S("DOM.getDocument");
    const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
    await S("DOM.setFileInputFiles", { files: [file], nodeId });
    await waitFor(() => js("/impeller-adaptive-finish/.test(document.getElementById('job').value)"), "the project open", 60000).catch(() => {});
  }
  await sleep(3000);
  await waitFor(() => js("document.body.dataset.state !== 'busy'"), "settled", 300000).catch(() => {});
  await waitFor(() => js("document.body.dataset.state === 'done' && window.__marcam.planIdle()"), "planned", 600000).catch(() => {});
  await sleep(2500);
  // (a fresh page: our recorder again; the toolbar's state as the page keeps it)
  return true;
};

const installRecorder = async () => {};

for (const which of PART === "both" ? ["knob", "impeller"] : [PART]) {
  say(`\n=== ${which} ===`);
  if (!(await loadPart(which))) { say("(skipped: part missing)"); continue; }
  // the recorder lives in the page: after a navigation it is gone; re-install by re-running its source
  await install();
  await press("Simulated stock", "true");
  for (let i = 0; i < 3; i++) {
    const p = await js("window.__marcam.machining.state.view.paths");
    if (p === "off") break;
    const pb = await where(".view-toggles button[data-v=paths]");
    if (pb) { await mouse("mousePressed", pb[0], pb[1], { button: "left", clickCount: 1 }); await mouse("mouseReleased", pb[0], pb[1], { button: "left", clickCount: 1 }); }
    await sleep(300);
  }
  for (const mode of ["none", "left", "finish"]) try {
    say(`--- ${which} / ${mode}`);
    const t = await modeSet(mode);
    say("  toggle:", JSON.stringify(t));
    await sleep(1500);
    await shot(`${which}_${mode}_rest`);
    const leg = { finish: await legend(), left: await legendLeft() };
    if (mode === "finish" && !leg.finish) bugs.push(`${which}: finish on, no legend`);
    if (mode !== "finish" && leg.finish) bugs.push(`${which}: ${mode}: finish legend shown`);
    if (mode === "left" && !leg.left) bugs.push(`${which}: left on, no left legend`);
    if (mode === "none" && leg.left) bugs.push(`${which}: none: left legend shown`);
    // rest: idle redraws (twice a second) and the scene's GPU time
    await rec(true);
    await sleep(3000);
    await rec(false);
    const idle = await take();
    const bn = await bench();
    say("  idle 3 s:", JSON.stringify(stats(idle)), "idle renders:", idle.render.length);
    say("  bench render (GPU, ms):", bn.map(f1).join(" "));
    // (the finish pass's own numbers: its longest batch of tiles on the GPU's clock (a bound for any single draw of
    // it), what it took to make the picture, how many tiles it drew)
    const finishPass = mode === "finish" ? await js("(() => { const f = window.__marcam.machining.state.exact?.fin; return f ? { longestMs: f.longestMs, longestTimerMs: f.longestTimerMs, longestFenceMs: f.longestFenceMs, measured: f.measured, builtMs: f.builtMs, draws: f.draws, tiles: f.tiles, w: f.w, h: f.h } : null; })()") : null;
    if (finishPass) say("  finish pass:", JSON.stringify(finishPass));
    const row = { which, mode, toggle: t, idle: stats(idle), idleRenders: idle.render.length, bench: bn.map(f1), finishPass };
    for (const [name, fn, fin] of [["orbit", () => orbit(ORBIT_MS), false], ["orbitFinished", () => orbit(3000), true], ["zoom", () => zoom(3000), false], ["pan", () => pan(3000), false]]) {
      await rec(true, fin);
      await fn();
      await sleep(300);
      await rec(false);
      const r = await take();
      guard(r, `${which}/${mode}/${name}`);
      row[name] = stats(r);
      say(`  ${name}:`, JSON.stringify(row[name]));
      if (name === "orbit") await shot(`${which}_${mode}_after_orbit`);
    }
    // after the gestures: back to whole, how long
    const t1 = Date.now();
    const back = await whole(mode, 120000);
    row.settleAfterMs = Date.now() - t1;
    row.settled = back;
    say("  settled after gestures:", back, row.settleAfterMs, "ms");
    await shot(`${which}_${mode}_settled`);
    results.push(row);
  } catch (e) { say("ERR", mode, e.message); if (/abort/.test(e.message)) throw e; }

  // ---- what the finish pass costs: its longest draw, the picture's cost against Material left's, long frames
  {
    const row = (m) => results.find((x) => x.which === which && x.mode === m);
    const [rf, rl] = [row("finish"), row("left")];
    if (rf?.finishPass && rf.finishPass.longestMs > 50) bugs.push(`${which}: the finish pass's longest batch ${f1(rf.finishPass.longestMs)} ms (limit 50)`);
    if (rf && rl) {
      const [mf, ml] = [q(rf.bench, 0.5), q(rl.bench, 0.5)];
      say(`  scene at rest, median GPU ms: finish ${f1(mf)}, material left ${f1(ml)}`);
      if (mf > ml * 1.25 + 2) bugs.push(`${which}: the scene with Finish on costs ${f1(mf)} ms at rest against Material left's ${f1(ml)}`);
    }
    for (const g of ["orbit", "orbitFinished"]) if (rf?.[g]?.over100 > 0) bugs.push(`${which}: ${rf[g].over100} frames over 100 ms while ${g === "orbit" ? "orbiting" : "orbiting, gl.finish() each frame"} with Finish on`);
  }

  // ---- toggles Finish <-> Left, five round trips
  say("--- toggles");
  const tog = [];
  for (let i = 0; i < 5; i++) try {
    tog.push(["finish", (await modeSet("finish")).ms], ["left", (await modeSet("left")).ms]);
    const fl = { f: await legend(), l: await legendLeft() };
    if (fl.f) bugs.push(`${which}: after toggle to Left (round ${i}) the finish legend is still shown`);
    if (!fl.l) bugs.push(`${which}: after toggle to Left (round ${i}) no left legend`);
  } catch (e) { say("ERR toggles", e.message); if (/abort/.test(e.message)) throw e; }
  say("  toggle ms:", JSON.stringify(tog));
  await modeSet("finish");
  await sleep(1200);
  await shot(`${which}_finish_after_toggles`);

  // ---- an op edit while Finish is on
  say("--- op edit with Finish on");
  try {
    const ops = await js("document.querySelectorAll('#tree .tree-op .tree-label').length");
    const lastLabel = `#tree .tree-op:nth-last-of-type(1) .tree-label`;
    const pos = await js("(() => { const l = [...document.querySelectorAll('#tree .tree-op .tree-label')]; const e = l[l.length - 1]; const r = e.getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2]; })()");
    await mouse("mousePressed", pos[0], pos[1], { button: "left", clickCount: 1 });
    await mouse("mouseReleased", pos[0], pos[1], { button: "left", clickCount: 1 });
    await sleep(800);
    const sel = (await where("#opForm [name=stepover]")) ? "stepover" : (await where("#opForm [name=stepover_mm]")) ? "stepover_mm" : null;
    if (!sel) { say("  no stepover field on the last op"); }
    else {
      const cur = +(await js(`document.querySelector('#opForm [name=${sel}]').value`));
      const nv = (cur * 0.8).toFixed(3);
      const p = await where(`#opForm [name=${sel}]`);
      await mouse("mousePressed", p[0], p[1], { button: "left", clickCount: 3 });
      await mouse("mouseReleased", p[0], p[1], { button: "left", clickCount: 3 });
      await S("Input.dispatchKeyEvent", { type: "keyDown", key: "a", modifiers: 2, windowsVirtualKeyCode: 65 });
      await S("Input.dispatchKeyEvent", { type: "keyUp", key: "a", modifiers: 2 });
      await rec(true);
      for (const ch of nv) { await S("Input.dispatchKeyEvent", { type: "keyDown", key: ch, text: ch, windowsVirtualKeyCode: ch === "." ? 190 : ch.charCodeAt(0) }); await S("Input.dispatchKeyEvent", { type: "keyUp", key: ch }); }
      const t0 = Date.now();
      const states = new Set();
      let shotted = false;
      while (Date.now() - t0 < 120000) {
        const st = await js("document.body.dataset.state");
        states.add(st);
        if (!shotted && st === "busy") { await shot(`${which}_finish_during_replan`); shotted = true; }
        if (states.size > 1 && st !== "busy" && (await js("window.__marcam.planIdle()"))) break;
        await sleep(150);
      }
      const ok = await whole("finish", 120000);
      await rec(false);
      const r = await take();
      guard(r, "op edit");
      say(`  edit ${sel} ${cur} -> ${nv}: replan+recast ${Date.now() - t0} ms, whole again: ${ok}`, JSON.stringify(stats(r)), "states", [...states].join());
      row_push(results, { which, edit: stats(r), ms: Date.now() - t0 });
      await sleep(1500);
      await shot(`${which}_finish_after_edit`);
      const lg = await legend();
      if (!lg) bugs.push(`${which}: after an op edit with Finish on the legend is gone`);
    }
  } catch (e) { say("  op edit failed:", e.message); }

  // ---- resize
  say("--- resize");
  for (const [w, h] of [[1000, 700], [1400, 900], [1700, 1000], SIZE || [1400, 900]]) {
    await S("Emulation.setDeviceMetricsOverride", { width: w, height: h, deviceScaleFactor: DPR, mobile: false });
    await rec(true);
    const t0 = Date.now();
    await sleep(400);
    const ok = await whole("finish", 60000);
    await rec(false);
    const r = await take();
    guard(r, `resize ${w}x${h}`);
    say(`  ${w}x${h}: whole again ${ok} in ${Date.now() - t0} ms`, JSON.stringify(stats(r)));
    await sleep(800);
    await shot(`${which}_finish_resize_${w}x${h}`);
    if (!ok) bugs.push(`${which}: not whole after resize to ${w}x${h}`);
  }

  // ---- playback with Finish on
  say("--- playback");
  try {
    if (await where("#simOpen")) await click("#simOpen");
    await sleep(1500);
    if (await where("#simPlay")) {
      await rec(true);
      await click("#simPlay");
      await sleep(4000);
      await shot(`${which}_finish_playing`);
      await sleep(1000);
      await click("#simPlay");
      await rec(false);
      const r = await take();
      guard(r, "playback");
      say("  playback:", JSON.stringify(stats(r)));
      results.push({ which, playback: stats(r) });
      const lg = await legend();
      say("  legend while playing/paused:", lg);
      await shot(`${which}_finish_paused`);
    } else say("  no #simPlay");
    if (await where("#simOpen")) await click("#simOpen");
    await sleep(1500);
  } catch (e) { say("  playback failed:", e.message); }
  await shot(`${which}_finish_end`);
}
function row_push(a, x) { a.push(x); }

writeFileSync(join(out, "results.json"), JSON.stringify({ results, bugs }, null, 1));
say("\nBUGS:", JSON.stringify(bugs, null, 1));
say("errors:", JSON.stringify(app.pageErrors().slice(0, 10)));
await app.close();

// (the red-band debug, in the same lock hold: the browser above is closed, so the GPU is free)
if (process.env.FINISH_DEBUG !== "0") {
  const { spawn } = await import("node:child_process");
  const bundle = join(here, "..", "..", "..", "surface-finish-compare", "bundles", "impeller-17-adaptive_finish.marcam");
  if (existsSync(bundle)) {
    await new Promise((res) => {
      const c = spawn(process.execPath, [join(here, "finish_debug.mjs"), bundle, "--zoom", "2.5,-12,0,0"], { stdio: "inherit", env: { ...process.env, MARCAM_GPU_LOCKED: "1" } });
      c.on("exit", res);
    });
  }
}
process.exit(0);
