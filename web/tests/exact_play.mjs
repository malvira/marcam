// The stock while the playback plays and is scrubbed: how often the picture is a new one, how often
// the stock in it is cut further, and how far that is behind the playhead, at x1, x10, x100 and x1000,
// the view still and turning.
//
//   node web/tests/exact_play.mjs [--project <file | example>] [--rays] [--secs 5] [--at 0.3] [--url u]
import { existsSync } from "node:fs";
import { resolve } from "node:path";
import { gpuResets, sleep, startApp, waitFor } from "./harness.mjs";

const arg = (k, d) => (process.argv.includes(k) ? process.argv[process.argv.indexOf(k) + 1] : d);
const project = arg("--project", "knob");
const secs = +arg("--secs", "5");
const from = +arg("--at", "0.3");
const rays = process.argv.includes("--rays");
const url = arg("--url", "");
const T0 = new Date();
const app = await startApp(url ? { url } : {});
const { js, S } = app;
let failed = 0;
try {
  await js(`window.__marcam.noExactMesh = ${rays}; true`);
  await js("(() => { const m = window.__marcam.state.machining; if (!m.view.stock) window.__marcam.machining.toggle('stock'); for (let i = 0; i < 3 && m.view.paths !== 'off'; i++) window.__marcam.machining.toggle('paths'); return true; })()");
  const planned = () => waitFor(() => js("document.body.dataset.state === 'done' && !!window.__marcam.state.result && window.__marcam.state.result !== window.__r0 && window.__marcam.planIdle?.() !== false"), "planned", 900000);
  await planned();
  if (project !== "knob") {
    await js("window.__r0 = window.__marcam.state.result; true");
    if (existsSync(project)) {
      const doc = await S("DOM.getDocument");
      const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
      await S("DOM.setFileInputFiles", { files: [resolve(project)], nodeId });
      await sleep(1500);
    } else await js(`document.getElementById('example').value = '${project}'; document.getElementById('loadExample').click(); true`);
    await planned();
  }
  await sleep(1500);
  await waitFor(() => js("!!window.__marcam.machining.state.exact?.complete"), "the stock drawn exact", 300000);
  await js("document.getElementById('simOpen').click(); true");
  await waitFor(() => js("(() => { const m = window.__marcam.machining.state; return !!(m.open && m.expanded && m.solid && m.session && !m.busy); })()"), "the playback", 600000);
  await js("(() => { const m = window.__marcam.state.machining; for (let i = 0; i < 3 && m.view.paths !== 'off'; i++) window.__marcam.machining.toggle('paths'); return true; })()");
  // a frame after another for `ms`: what is shown of them. `each`: run before each one
  await js(`(() => {
    window.__watch = async (ms, each) => {
      const st = window.__marcam.state, v = st.three, m = window.__marcam.machining.state;
      const now = () => performance.now(), hist = [];
      const t0 = now();
      let last = t0, frames = 0, pictures = 0, steps = 0, meshed = 0, fine = 0, none = 0, cutWas = null, meshWas = null;
      let shows0 = (m.exact.shows || 0) + (m.exact.reprojFrames || 0);
      const dts = [], lag = [], behind = [];
      const ticks = [];
      while (now() - t0 < ms) {
        await new Promise((r) => requestAnimationFrame(r));
        const t = now();
        each?.(t - t0);
        dts.push(t - last); last = t; frames++;
        const ex = m.exact, xm = m.exactMesh;
        const head = m.exact.uniforms.exCut.value - m.exact.base;
        const want = window.__scrubTo ?? head;
        if (!hist.length || hist[hist.length - 1][1] !== want) hist.push([t, want]);
        const mesh = !!(xm?.group.visible || xm?.patch?.visible);
        const shows = (ex.shows || 0) + (ex.reprojFrames || 0);
        if (mesh) { meshed++; pictures++; if (xm.patch?.visible && xm.on === xm.fine) fine++; } else if (shows !== shows0) pictures++;
        shows0 = shows;
        const shown = mesh ? (xm.group.visible ? xm.cut : xm.patchCut) - ex.base : ex.quad.visible ? (ex.rtCut == null ? null : ex.rtCut) : m.pos;
        if (shown == null) none++;
        if (shown !== cutWas) { steps++; cutWas = shown; }
        // (how long ago the playhead was at what is shown: 0, it is there)
        if (shown != null && shown !== want) {
          // (the mesh: since the playhead left where it was as this one was asked for; the rays: since
          // it was last at the stock shown)
          let k = hist.length - 1;
          if (mesh && xm.patch?.visible && xm.on.asked != null) while (k > 0 && hist[k][0] > xm.on.asked) k--;
          else while (k > 0 && hist[k][1] !== shown && !(hist[k - 1][1] <= shown && shown < hist[k][1]) && !(hist[k - 1][1] >= shown && shown > hist[k][1])) k--;
          lag.push(k < hist.length - 1 ? t - hist[k + 1][0] : 0);
          behind.push(Math.abs(want - shown)); (window.__tr ||= []).push([Math.round(t - t0), want, shown, Math.round(lag[lag.length - 1]), xm?.on === xm?.fine ? 1 : 0]);
        } else { lag.push(0); behind.push(0); }
        if (!m.playing && !each) break;
      }
      const s = (now() - t0) / 1000, q = (a, f) => { const b = [...a].sort((x, y) => x - y); return b.length ? +b[Math.min(b.length - 1, Math.floor(b.length * f))].toFixed(1) : null; };
      return { s: +s.toFixed(1), fps: +(frames / s).toFixed(1), picturesPerS: +(pictures / s).toFixed(1), stockPerS: +(steps / s).toFixed(1), meshFrames: meshed, finest: fine, rayFrames: frames - meshed, lagMs: { median: q(lag, 0.5), p95: q(lag, 0.95), max: q(lag, 1) }, movesBehind: { median: q(behind, 0.5), max: q(behind, 1) }, frameMs: { median: q(dts, 0.5), p95: q(dts, 0.95), max: q(dts, 1) } };
    };
    return true;
  })()`);
  const say = (what, r) => console.log(`${what.padEnd(28)} ${JSON.stringify(r)}`);
  const at = async (f) => {
    await js(`(() => { const s = document.getElementById('simScrub'); s.value = String(Math.floor(window.__marcam.machining.state.session.segments * ${f})); s.dispatchEvent(new Event('input')); return true; })()`);
    await sleep(600);
    await waitFor(() => js("!window.__marcam.machining.state.busy"), "there", 300000);
    await waitFor(() => js("!!window.__marcam.machining.state.exact?.complete"), "drawn there", 120000);
    if (!rays) await waitFor(() => js("(() => { const x = window.__marcam.machining.state.exactMesh; return !!x && (!('prepare' in x) || (!!x.allPrepared && !x.following)); })()"), "the mesh there", 300000).catch(() => console.log("      (no mesh there)"));
  };
  if (!rays) await at(1);
  console.log(`      (the kept mesh: ${await js("(() => { const x = window.__marcam.machining.state.exactMesh; return JSON.stringify(x ? { readyMs: Math.round(x.prepared || 0), allMs: Math.round(x.allPrepared || 0), workers: x.workers.length, kept: [x.fine, x.quick].map((k) => k && { h: k.h, MB: Math.round(k.bytes / 1e6), msAMove: +k.perMove.toFixed(3) }) } : null); })()")})`);
  console.log(`${project.replace(/.*[\\/]/, "")}, ${rays ? "rays" : "as it is"}: ${await js("JSON.stringify({ segments: window.__marcam.machining.state.session.segments, minutes: +(window.__marcam.machining.state.session.times.at(-1) / 60).toFixed(1), pieces: window.__marcam.machining.state.exact.data.pieces.length / 16, size: [window.__marcam.state.three.renderer.domElement.width, window.__marcam.state.three.renderer.domElement.height] })")}`);
  for (const turning of [false, true])
    for (const sp of [0, 1, 2, 3]) {
      await at(from);
      await js(`(() => { const s = document.getElementById('simSpeed'); s.value = '${sp}'; s.dispatchEvent(new Event('input')); s.dispatchEvent(new Event('change')); document.getElementById('simPlay').click(); return true; })()`);
      await sleep(300);
      const each = turning ? "(() => { const v = window.__marcam.state.three, T = v.controls.target.clone(), ax = new v.THREE.Vector3(0, 0, 1); return () => { v.camera.position.sub(T).applyAxisAngle(ax, 0.01).add(T); v.controls.update(); window.__marcam.kickView?.(); }; })()" : "null";
      const r = await js(`await window.__watch(${secs * 1000}, ${each})`);
      say(`x${10 ** sp}${turning ? ", the view turning" : ""}`, r);
      if (await js("window.__marcam.machining.state.playing")) await js("document.getElementById('simPlay').click(); true");
      await sleep(300);
      if (gpuResets(T0)) throw new Error("the GPU was reset: stopped");
    }
  // scrubbed: the slider on 2 s and back over a tenth of the program
  await at(from);
  const r = await js(`await (async () => {
    const m = window.__marcam.machining.state, s = document.getElementById('simScrub'), n = m.session.segments, a = Math.floor(n * ${from});
    window.__tr = []; const r = await window.__watch(4000, (t) => { const f = t < 2000 ? t / 2000 : 2 - t / 2000; window.__scrubTo = Math.round(a + 0.1 * n * Math.max(0, f)); s.value = String(window.__scrubTo); s.dispatchEvent(new Event('input')); });
    return r;
  })()`);
  say("scrubbed there and back", r);
  if (process.argv.includes("--trace")) console.log(JSON.stringify(await js("window.__tr.slice(-240).filter((x, i) => i % 6 === 0 || x[3] > 200)")).slice(0, 4000));
  // and let go: how long until the stock shown is the one there
  const t = await js(`await (async () => {
    const m = window.__marcam.machining.state, s = document.getElementById('simScrub'), n = m.session.segments, t0 = performance.now();
    const to = Math.floor(n * 0.15); window.__scrubTo = to; s.value = String(to); s.dispatchEvent(new Event('input'));
    let first = null;
    while (performance.now() - t0 < 60000) {
      await new Promise((r) => requestAnimationFrame(r));
      const ex = m.exact, xm = m.exactMesh, mesh = !!(xm?.group.visible || xm?.patch?.visible);
      const shown = mesh ? (xm.group.visible ? xm.cut : xm.patchCut) - ex.base : ex.rtCut;
      if (first == null && shown === to) first = performance.now() - t0;
      if (first != null && ex.complete && ex.quad.visible) break;
    }
    window.__scrubTo = undefined;
    return { shownThereMs: first && Math.round(first), exactMs: Math.round(performance.now() - t0) };
  })()`);
  say("dragged back to 15 %", t);
} catch (e) {
  failed = 1;
  console.log("FAIL ", e.message);
} finally {
  const errs = app.pageErrors();
  if (errs.length) console.log("page errors", JSON.stringify(errs).slice(0, 600));
  await app.close();
  process.exit(failed || (errs.length ? 1 : 0));
}
