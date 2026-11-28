import { startApp, waitFor } from "./harness.mjs";
const app = await startApp();
const { js } = app;
try {
  await js("(() => { const m = window.__marcam.state.machining; if (!m.view.stock) window.__marcam.machining.toggle('stock'); return true; })()");
  await js("document.getElementById('example').value = 'knob'; document.getElementById('loadExample').click(); true");
  await waitFor(() => js("document.body.dataset.state === 'done' && !!window.__marcam.state.result"), "planned", 900000);
  await waitFor(() => js("!!window.__marcam.state.machining.exact?.complete"), "rest", 300000);
  console.log(await js(`(() => { const v = window.__marcam.state.three, ex = window.__marcam.state.machining.exact, R = v.renderer, gl = R.getContext(); const rt = ex.prev.rt; const w = rt.width, h = rt.height;
    const props = R.properties.get(rt); const fb = props.__webglFramebuffer; gl.bindFramebuffer(gl.FRAMEBUFFER, fb);
    const out = {};
    for (const att of [0, 1]) { gl.readBuffer(gl.COLOR_ATTACHMENT0 + att); const buf = new Float32Array(4 * w * h); gl.readPixels(0, 0, w, h, gl.RGBA, gl.FLOAT, buf); let nz = 0, a1 = 0; for (let k = 0; k < w * h; k++) { if (buf[4 * k] || buf[4 * k + 1] || buf[4 * k + 2]) nz++; if (buf[4 * k + 3] > 0.5) a1++; } out[att] = { nz, a1, err: gl.getError() }; }
    gl.readBuffer(gl.COLOR_ATTACHMENT0); gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    return JSON.stringify({ w, h, isArr: Array.isArray(rt.texture), out }); })()`));
} catch (e) { console.log("error", e.message); } finally { await app.close(); process.exit(0); }
