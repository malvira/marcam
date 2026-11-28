import { startApp, waitFor } from "./harness.mjs";
const app = await startApp();
const { js } = app;
try {
  await js("(() => { const m = window.__marcam.state.machining; if (!m.view.stock) window.__marcam.machining.toggle('stock'); for (let i = 0; i < 3 && m.view.paths !== 'off'; i++) window.__marcam.machining.toggle('paths'); return true; })()");
  await js("document.getElementById('example').value = 'knob'; document.getElementById('loadExample').click(); true");
  await waitFor(() => js("document.body.dataset.state === 'done' && !!window.__marcam.state.result"), "planned", 900000);
  await waitFor(() => js("!!window.__marcam.state.machining.exact?.complete"), "rest", 300000);
  await js(`(() => { const v = window.__marcam.state.three; v.camera.position.set(-45, -50, 28); v.controls.target.set(-14, 0, 0); v.controls.update(); return true; })()`);
  await waitFor(() => js("!!window.__marcam.state.machining.exact?.complete"), "rest", 300000);
  for (const skip of [""]) {
    const r = await js(`await (async () => {
      const v = window.__marcam.state.three, ex = window.__marcam.state.machining.exact;
      globalThis.__dbgSkip = "${skip}";
      if ("${skip}" === "both") globalThis.__dbgSkip = "splat";
      const T = v.controls.target.clone(), ax = new v.THREE.Vector3(0, 0, 1);
      const frame = () => new Promise((r) => requestAnimationFrame(() => r(performance.now())));
      if ("${skip}" === "exactoff") window.__marcam.noExactStep = true;
      let last = await frame(); const dts = [];
      const rec = [];
      for (let i = 0; i < 60; i++) { const r0 = ex.reprojFrames || 0, l0 = ex.liveFrames || 0, c0 = ex.cursor, b0 = ex.budget; v.camera.position.sub(T).applyAxisAngle(ax, 0.015).add(T); if (i % 3 == 0) v.camera.position.sub(T).multiplyScalar(i < 30 ? 0.99 : 1.01).add(T); v.controls.update(); window.__marcam.kickView?.(); const t = await frame(); dts.push(t - last); if (t - last > 60) rec.push([i, Math.round(t - last), (ex.reprojFrames || 0) - r0, (ex.liveFrames || 0) - l0, c0, ex.cursor, Math.round(b0), ex.complete]); last = t; }
      window.__rec = rec;
      globalThis.__dbgSkip = ""; window.__marcam.noExactStep = false;
      dts.sort((a, b) => a - b);
      return "median " + dts[30].toFixed(1) + " spikes [i, ms, reproj, live, cursor0, cursor1, budget, complete] " + JSON.stringify(window.__rec);
    })()`);
    console.log(r);
  }
} catch (e) { console.log("error", e.message); } finally { await app.close(); process.exit(0); }
