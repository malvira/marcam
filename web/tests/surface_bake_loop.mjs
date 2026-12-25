// (EVALUATION, branch eval/matleft-surface-bake-v5) The surface bake made again and again on the knob, as the user-eye
// section "the surface bake" makes it (the knob loaded from the examples, the Simulated stock and the toolpaths
// toggled by a click on their buttons, Material left turned on by a click about 2.5 s after the plan looks at rest,
// while the exact picture and the stock's mesh are still being made), a fresh browser each load: each load's bake
// made in time or not, and, when not, a trace of what it waited on (each half second, its changes). Made to find
// the stall of the fifth version (docs/gpu.md, "Fifth version", the stall). `--fail`: each load's bake made to fail
// instead (`__marcam.surfaceBake = { failAt }`: thrown, or standing still until the bake's watch fails it) and the ring and the exact picture checked after.
//
//   MARCAM_E2E_GPU=1 node web/tests/surface_bake_loop.mjs --url http://127.0.0.1:8027/web/ [--loads 20] [--cap 120]
//       [--fail cast|timeout|lost] [--finish] [--out <log.json>]
import { writeFileSync } from "node:fs";
import { sleep, startApp, waitFor } from "./harness.mjs";

const arg = (k, d) => (process.argv.includes(k) ? process.argv[process.argv.indexOf(k) + 1] : d);
const has = (k) => process.argv.includes(k);
if (!process.env.MARCAM_E2E_GPU) throw new Error("needs the real GPU: MARCAM_E2E_GPU=1");
const loads = Number(arg("--loads", "20")), cap = 1000 * Number(arg("--cap", "120")), failKind = arg("--fail", ""), out = arg("--out", "");
// (the user-eye check's browser flags: no timer throttling of a page in the background)
process.env.MARCAM_BROWSER_ARGS = [process.env.MARCAM_BROWSER_ARGS, "--disable-background-timer-throttling --disable-renderer-backgrounding --disable-backgrounding-occluded-windows"].filter(Boolean).join(" ");
const results = [];
const T0 = Date.now();
const say = (w) => console.log(`[${((Date.now() - T0) / 1000).toFixed(0)} s] ${w}`);

// (the bake's state, each half second, a row when it changed; frames and the bake's steps counted)
const TRACE = `(() => {
  const T = (window.__bkLoop = { at: performance.now(), last: '', rows: [], frames: 0, steps: 0, lost: 0, restored: 0 });
  const cv = window.__marcam.state.three?.renderer.domElement;
  cv?.addEventListener('webglcontextlost', () => T.lost++);
  cv?.addEventListener('webglcontextrestored', () => T.restored++);
  const f = () => { T.frames++; if (!T.stop) requestAnimationFrame(f); };
  requestAnimationFrame(f);
  T.id = setInterval(() => {
    // (the longest gap between two of these ticks: a page frozen, as when the run is paused (SIGSTOP) while another
    // thread holds the test lock, shows as one; such a run is not counted)
    const tn = performance.now();
    if (T.tick) T.gap = Math.max(T.gap || 0, Math.round(tn - T.tick));
    T.tick = tn;
    const st = window.__marcam.machining.state, b = st.bake, e = st.exact, xm = st.exactMesh;
    if (b && !b.__counted) { b.__counted = true; const s = b.step.bind(b); b.step = (...a) => (T.steps++, s(...a)); }
    const bk = b?.baker, t = b?.task, r = e?.job?.resume;
    const row = [
      'idle ' + (window.__marcam.planIdle?.() ? 1 : 0), 'lost ' + (window.__marcam.state.three?.renderer.getContext().isContextLost() ? 1 : 0) + ' (' + T.lost + '/' + T.restored + ')',
      'task ' + (t ? t.kind + ':' + t.from + '/' + t.rays + (t.sheet ? ' sheet ' + t.sheet : '') : '-'),
      'baker ' + (bk ? bk.phase + ' ' + bk.cursor + ' ' + bk.kind + ' live ' + bk.live : '-'),
      'mine ' + (b?.mine ? 1 : 0), 'waits ' + (t?.prof?.waits ?? '-'), 'building ' + (b?.building ? 1 : 0), 'failed ' + (b?.failed || '-'),
      'fence ' + (e?.fence ? 1 : 0), 'of ' + (typeof e?.batchOf === 'string' ? e.batchOf : e?.batchOf ? 'job' : '-'),
      'complete ' + (e?.complete ? 1 : 0), 'job ' + (e?.job ? (r ? r.phase + ' r' + r.rounds + (r.tailDone ? ' tail' : '') + (r.tailEnd ? ' end' : '') : 'cast ' + e.job.cursor) : '-'),
      'held ' + (st.bakeHeld ?? '-'), 'shown ' + (st.meshShown ? 1 : 0), 'still ' + (st.meshStill ? 1 : 0),
      'xm ' + (xm ? xm.done + '/' + xm.run + ' jobs ' + xm.jobs?.size : '-'), 'pend ' + (b ? b.pending('far').length : '-'), 'done ' + (b?.done ? 1 : 0) + (b?.whole ? 'w' : ''),
      'ring ' + (document.getElementById('bakeRing')?.classList.contains('hidden') === false ? document.getElementById('bakeRing').dataset.pct : '-'),
    ].join(', ');
    const now = Math.round(performance.now() - T.at);
    if (row !== T.last) { T.last = row; T.rows.push(now + ' ms [' + T.frames + ' frames, ' + T.steps + ' steps]: ' + row); if (T.rows.length > 120) T.rows.splice(10, 1); }
    T.now = now + ' ms [' + T.frames + ' frames, ' + T.steps + ' steps, longest gap ' + (T.gap || 0) + ' ms]: ' + row;
  }, 500);
  return true;
})()`;

for (let i = 1; i <= loads; i++) {
  const app = await startApp({ url: arg("--url", "http://127.0.0.1:8027/web/") });
  const { S, js } = app;
  const rec = { load: i };
  try {
    // (a click on a view toggle's button, by its title, as the user-eye check makes it)
    const press = async (title, want = "true") => {
      const p = await js(`(() => { const b = [...document.querySelectorAll('.view-toggles button')].find((b) => /${title}/.test(b.title)); if (!b) return null; const r = b.getBoundingClientRect(); return b.getAttribute('aria-pressed') === '${want}' ? null : [r.left + r.width / 2, r.top + r.height / 2]; })()`);
      if (!p) return;
      await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: p[0], y: p[1] });
      await sleep(50);
      await S("Input.dispatchMouseEvent", { type: "mousePressed", x: p[0], y: p[1], button: "left", clickCount: 1 });
      await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: p[0], y: p[1], button: "left", buttons: 1 });
      await S("Input.dispatchMouseEvent", { type: "mouseReleased", x: p[0], y: p[1], button: "left", clickCount: 1 });
    };
    const settled = async () => {
      await waitFor(() => js("document.body.dataset.state !== 'busy'"), "the app at rest", 120000).catch(() => {});
      await sleep(2500);
      for (let k = 0; k < 5 && (await js("document.body.dataset.state === 'busy'")); k++) {
        await waitFor(() => js("document.body.dataset.state !== 'busy'"), "the app at rest", 120000).catch(() => {});
        await sleep(2500);
      }
    };
    await sleep(1000);
    await js("(() => { const s = document.getElementById('example'); s.value = 'knob'; s.dispatchEvent(new Event('change', { bubbles: true })); document.getElementById('loadExample').click(); return true; })()");
    await settled();
    await press("Simulated stock");
    for (let k = 0; k < 3 && (await js("window.__marcam.machining.state.view.paths")) !== "off"; k++) {
      const p = await js("(() => { const b = document.querySelector('.view-toggles button[data-v=paths]'); const r = b.getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2]; })()");
      await S("Input.dispatchMouseEvent", { type: "mousePressed", x: p[0], y: p[1], button: "left", clickCount: 1 });
      await S("Input.dispatchMouseEvent", { type: "mouseReleased", x: p[0], y: p[1], button: "left", clickCount: 1 });
      await sleep(300);
    }
    // (made to fail 3 s after it began, the ring up: thrown at once, or nothing more made, which the bake's watch
    // fails after 5 s, as it would a minute)
    if (failKind && failKind !== "lost") await js(`window.__marcam.surfaceBake = { failAt: ${JSON.stringify(failKind)}, failAfter: 3000, stallMs: 5000 }; true`);
    await js(TRACE);
    const t0 = Date.now();
    await press("Material left");
    if (has("--finish")) await press("Surface finish");
    const fin = has("--finish");
    if (failKind === "lost") {
      // (the WebGL context lost 3 s into the bake, as Chrome loses it when its GPU process is frozen a long while: the
      // bake failed and its ring gone, not standing at its last percent; the view itself cannot be drawn until reloaded)
      await sleep(3000);
      const before = await js("(() => { const el = document.getElementById('bakeRing'); return !!el && !el.classList.contains('hidden'); })()");
      await js("(window.__marcam.state.three.renderer.forceContextLoss(), true)");
      const ok = await waitFor(() => js("(() => { const b = window.__marcam.machining.state.bake, el = document.getElementById('bakeRing'); return !!b?.failed && (!el || el.classList.contains('hidden')); })()"), "the bake failed, the ring gone", 30000).then(() => true, () => false);
      Object.assign(rec, { ok: ok && before, ms: Date.now() - t0, after: { ringBefore: before, failed: await js("window.__marcam.machining.state.bake?.failed || null") } });
    } else if (failKind) {
      // (the bake failed or timed out: the ring gone, the exact picture whole and shown, nothing of the bake drawn)
      const ok = await waitFor(() => js(`(() => { const st = window.__marcam.machining.state, b = st.bake, e = st.exact, el = document.getElementById('bakeRing'); return !!b?.failed && !!e?.complete && e.quad.visible && !st.meshShown && (!el || el.classList.contains('hidden')); })()`), "the bake failed, the exact picture shown", cap).then(() => true, () => false);
      await sleep(1500);
      const after = await js(`(() => { const st = window.__marcam.machining.state, b = st.bake, e = st.exact, el = document.getElementById('bakeRing'); return { failed: b?.failed || null, complete: !!e?.complete, quad: !!e?.quad.visible, meshShown: !!st.meshShown, ring: !!el && !el.classList.contains('hidden'), ringEver: !!el, finishShown: !!e?.finishShown, finishCurrent: !!e?.finishCurrent }; })()`);
      // (the exact view still works: the view orbited a little, the exact picture whole again where it rests)
      const vr = await js("(() => { const r = document.getElementById('view3d').getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2, r.width]; })()");
      await S("Input.dispatchMouseEvent", { type: "mousePressed", x: vr[0], y: vr[1], button: "left", clickCount: 1 });
      for (let k = 1; k <= 20; k++) await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: vr[0] + k * vr[2] * 0.01, y: vr[1], button: "left", buttons: 1 });
      await S("Input.dispatchMouseEvent", { type: "mouseReleased", x: vr[0] + vr[2] * 0.2, y: vr[1], button: "left", clickCount: 1 });
      const again = await waitFor(() => js(`(() => { const st = window.__marcam.machining.state, e = st.exact, el = document.getElementById('bakeRing'); return !!e?.complete && e.quad.visible && !st.meshShown && (!el || el.classList.contains('hidden'))${fin ? " && (e.finishCurrent || e.finishFailed)" : ""}; })()`), "the exact picture again", 60000).then(() => true, () => false);
      Object.assign(rec, { ok: ok && again && !after.ring && after.complete && after.quad && !after.meshShown, ms: Date.now() - t0, after, again });
    } else {
      const ok = await waitFor(() => js(`(() => { const st = window.__marcam.machining.state, b = st.bake, e = st.exact; return !!b && b.whole && !b.failed && !!e?.complete && e.quad.visible && !st.meshShown${fin ? " && (e.finishCurrent || e.finishFailed)" : ""}; })()`), "the bake made", cap).then(() => true, () => false);
      rec.ok = ok;
      rec.ms = Date.now() - t0;
      rec.log = await js("(window.__marcam.machining.state.bake?.log || []).map((l) => [l.kind, l.h, l.samples, l.ms, l.prof ? l.prof.waits + 'w ' + l.prof.cast + 'c ' + l.prof.resume + 'r' : ''].join(' '))");
      rec.failed = await js("window.__marcam.machining.state.bake?.failed || null");
      if (!ok) {
        rec.stallTrace = await js("window.__bkLoop.rows");
        rec.stallNow = await js("window.__bkLoop.now");
        rec.tailLog = await js("(window.__marcam.exactTailLog || []).slice(-10)");
        // (made after all, later?)
        const late = await waitFor(() => js("!!window.__marcam.machining.state.bake?.whole"), "the bake made late", 180000).then(() => true, () => false);
        rec.late = late ? Date.now() - t0 : null;
        rec.lateNow = await js("window.__bkLoop.now");
      }
    }
    rec.gap = await js("window.__bkLoop?.gap || 0");
    // (frozen 5 s or more: paused from outside, not counted)
    rec.paused = rec.gap > 5000;
    rec.errors = app.pageErrors().slice(0, 5);
  } catch (e) {
    rec.ok = false;
    rec.error = String(e?.message || e);
  }
  await app.close().catch(() => {});
  results.push(rec);
  say(`load ${i}: ${rec.paused ? "PAUSED (not counted) " : ""}${rec.ok ? "OK" : "STALL/FAIL"} ${rec.ms} ms (longest gap ${rec.gap} ms) ${rec.failed ? "failed " + rec.failed : ""} ${rec.log ? JSON.stringify(rec.log) : JSON.stringify(rec.after ?? rec.error ?? "")}`);
  if (!rec.ok) {
    say(`  late: ${rec.late}; now: ${rec.stallNow}`);
    for (const r of rec.stallTrace || []) say(`    ${r}`);
    say(`  later: ${rec.lateNow}`);
    say(`  tail: ${JSON.stringify(rec.tailLog)}`);
  }
  if (out) writeFileSync(out, JSON.stringify(results, null, 1));
}
const counted = results.filter((r) => !r.paused), bad = counted.filter((r) => !r.ok).length;
// (clean in a row: the longest run of counted loads made in time)
let run = 0, best = 0;
for (const r of counted) best = Math.max(best, (run = r.ok ? run + 1 : 0));
say(`${counted.length - bad} of ${counted.length} clean, ${best} in a row${bad ? `; ${bad} not` : ""}${results.length > counted.length ? `; ${results.length - counted.length} paused from outside, not counted` : ""}`);
process.exit(bad ? 1 : 0);
