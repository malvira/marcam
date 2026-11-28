import { writeFileSync } from "node:fs";
import { inflateSync } from "node:zlib";
import { gpuResets, sleep, startApp, waitFor } from "./harness.mjs";
const T0 = new Date();
const app = await startApp();
const { js, S } = app;
try {
  await js("(() => { const m = window.__marcam.state.machining; if (!m.view.stock) window.__marcam.machining.toggle('stock'); for (let i = 0; i < 3 && m.view.paths !== 'off'; i++) window.__marcam.machining.toggle('paths'); return true; })()");
  await js("document.getElementById('example').value = 'knob'; document.getElementById('loadExample').click(); true");
  await waitFor(() => js("document.body.dataset.state === 'done' && !!window.__marcam.state.result"), "planned", 900000);
  await waitFor(() => js("!!window.__marcam.state.machining.exact?.complete"), "rest", 300000);
  await js(`(() => { const v = window.__marcam.state.three; v.camera.position.set(-45, -50, 28); v.controls.target.set(-14, 0, 0); v.controls.update(); return true; })()`);
  await waitFor(() => js("!!window.__marcam.state.machining.exact?.complete"), "rest", 300000);
  for (let i = 0; i < 10; i++) {
    const r = await js(`await (async () => {
      const v = window.__marcam.state.three, ex = window.__marcam.state.machining.exact, R = v.renderer;
      const T = v.controls.target.clone();
      v.camera.position.sub(T).applyAxisAngle(new v.THREE.Vector3(0, 0, 1), 0.015).add(T); v.controls.update();
      window.__marcam.kickView?.();
      await new Promise((r) => requestAnimationFrame(r));
      const t0 = performance.now();
      const rt = ex.prev.rt; const w = rt.width, h = rt.height; const gl = R.getContext(); gl.bindFramebuffer(gl.FRAMEBUFFER, R.properties.get(rt).__webglFramebuffer); gl.readBuffer(gl.COLOR_ATTACHMENT0); const buf = new Float32Array(4 * w * h); gl.readPixels(0, 0, w, h, gl.RGBA, gl.FLOAT, buf); gl.bindFramebuffer(gl.FRAMEBUFFER, null); R.setRenderTarget(null);
      const f = (x) => x;
      let mag = 0, any = 0;
      for (let k = 0; k < w * h; k++) { const a = f(buf[4 * k + 3]); if (a < 0.5) continue; any++; if (f(buf[4 * k]) > 0.99 && f(buf[4 * k + 1]) < 0.01 && f(buf[4 * k + 2]) > 0.99) mag++; }
      return JSON.stringify({ at: ex.moveAt, stockPx: any, recast: mag, frac: +(mag / Math.max(1, any)).toFixed(3), readMs: Math.round(performance.now() - t0) });
    })()`);
    console.log(r);
    if (gpuResets(T0)) { console.log("GPU reset: stopped"); break; }
  }
} catch (e) { console.log("error", e.message); } finally { await app.close(); process.exit(0); }
