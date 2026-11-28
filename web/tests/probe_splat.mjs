import { startApp, waitFor } from "./harness.mjs";
const app = await startApp();
const { js } = app;
try {
  await js("(() => { const m = window.__marcam.state.machining; if (!m.view.stock) window.__marcam.machining.toggle('stock'); for (let i = 0; i < 3 && m.view.paths !== 'off'; i++) window.__marcam.machining.toggle('paths'); return true; })()");
  await js("document.getElementById('example').value = 'knob'; document.getElementById('loadExample').click(); true");
  await waitFor(() => js("document.body.dataset.state === 'done' && !!window.__marcam.state.result"), "planned", 900000);
  await waitFor(() => js("!!window.__marcam.state.machining.exact?.complete"), "rest", 300000);
  console.log(await js(`await (async () => {
    const v = window.__marcam.state.three, ex = window.__marcam.state.machining.exact, R = v.renderer, gl = R.getContext();
    const stat = (rt, att) => { const w = rt.width, h = rt.height; gl.bindFramebuffer(gl.FRAMEBUFFER, R.properties.get(rt).__webglFramebuffer); gl.readBuffer(gl.COLOR_ATTACHMENT0 + att); const b = new Float32Array(4 * w * h); gl.readPixels(0, 0, w, h, gl.RGBA, gl.FLOAT, b); const e = gl.getError(); gl.bindFramebuffer(gl.FRAMEBUFFER, null); R.setRenderTarget(null); const ws = {}; for (let k = 0; k < w * h; k++) { const x = b[4 * k + 3]; const key = x === 0 ? 0 : x === 1 ? 1 : x === 2 ? 2 : 'o'; ws[key] = (ws[key] || 0) + 1; } return { att, e, ws, sample: [...b.slice(4 * (w * (h >> 1) + (w >> 1)), 4 * (w * (h >> 1) + (w >> 1)) + 4)] }; };
    const out = { rest: [stat(ex.prev.rt, 0), stat(ex.prev.rt, 1), stat(ex.prev.rt, 2)] };
    const T = v.controls.target.clone();
    v.camera.position.sub(T).applyAxisAngle(new v.THREE.Vector3(0, 0, 1), 0.015).add(T); v.controls.update(); window.__marcam.kickView?.();
    await new Promise((r) => requestAnimationFrame(r));
    out.splat = ex.splatRt ? [stat(ex.splatRt, 0), stat(ex.splatRt, 1)] : null;
    out.moved = [stat(ex.prev.rt, 1)];
    out.reproj = ex.reprojFrames; out.live = ex.liveFrames;
    out.dirty = [ex.uniforms.exDirtyLo.value.toArray(), ex.uniforms.exDirtyHi.value.toArray()];
    out.prevIsRt = ex.prev.rt === ex.rt;
    return JSON.stringify(out);
  })()`));
  console.log(JSON.stringify(app.pageErrors()).slice(0, 3000)); console.log(JSON.stringify(app.events.filter((e) => /console|exception/i.test(e.method)).map((e) => JSON.stringify(e.params).slice(0, 600))).slice(0, 4000));
} catch (e) { console.log("error", e.message); } finally { await app.close(); process.exit(0); }
