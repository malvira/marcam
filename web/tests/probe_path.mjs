// Scratch, guarded: which path the exact stock's step takes on each call while the view orbits.
import { gpuResets, startApp, waitFor } from "./harness.mjs";
const t0 = new Date();
const app = await startApp();
const { js } = app;
try {
  await js("(() => { const m = window.__marcam.state.machining; if (!m.view.stock) window.__marcam.machining.toggle('stock'); for (let i = 0; i < 3 && m.view.paths !== 'off'; i++) window.__marcam.machining.toggle('paths'); return true; })()");
  await js("document.getElementById('example').value = 'knob'; document.getElementById('loadExample').click(); true");
  await waitFor(() => js("document.body.dataset.state === 'done' && !!window.__marcam.state.result"), "planned", 900000);
  await waitFor(() => js("!!window.__marcam.state.machining.exact?.complete"), "rest", 300000);
  if (gpuResets(t0)) throw new Error("GPU reset while drawing at rest: stopped");
  console.log(await js(`await (async () => {
    const v = window.__marcam.state.three, ex = window.__marcam.state.machining.exact;
    const log = [];
    for (const k of ["reproject", "live", "more"]) { const f = ex[k].bind(ex); ex[k] = (...a) => { const pw = ex.prev?.rt?.width; const r = f(...a); log.push(k + "(prev " + pw + ")"); return r; }; }
    const st = ex.step.bind(ex); ex.step = (...a) => { const r = st(...a); log.push("step:" + r + (ex.complete ? ":complete" : "")); return r; };
    const T = v.controls.target.clone();
    const frame = () => new Promise((r) => requestAnimationFrame(() => r(performance.now())));
    const per = [];
    let last = await frame();
    for (let i = 0; i < 8; i++) { log.length = 0; v.camera.position.sub(T).applyAxisAngle(new v.THREE.Vector3(0, 0, 1), 0.015).add(T); v.controls.update(); window.__marcam.kickView?.(); const t = await frame(); per.push(Math.round(t - last) + "ms " + log.join(" ")); last = t; }
    return JSON.stringify({ size: [ex.prev.rt.width, ex.prev.rt.height], fixed: ex.fixed, frames: per });
  })()`));
  console.log("gpu resets:", gpuResets(t0));
} catch (e) { console.log("error", e.message); } finally { await app.close(); process.exit(0); }
