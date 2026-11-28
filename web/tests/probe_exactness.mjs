// Scratch: the view orbited N frames (each frame the samples moved on, the holes cast), then the
// same view cast afresh at rest: how many stock pixels differ, and by how much.
import { writeFileSync } from "node:fs";
import { gpuResets, sleep, startApp, waitFor } from "./harness.mjs";
const T0 = new Date();
const project = process.argv[2] || "knob";
const N = +(process.argv[3] || 60);
const out = process.argv[4] || ".";
const mode = process.argv[5] || "orbit";
const zoom0 = +(process.argv[6] || 1);
const aim = process.argv[7] || null;
const app = await startApp();
const { js, S } = app;
const snap = async (f) => { const { data } = await S("Page.captureScreenshot", { format: "png" }); writeFileSync(`${out}/${f}`, Buffer.from(data, "base64")); };
try {
  await js("(() => { const m = window.__marcam.state.machining; if (!m.view.stock) window.__marcam.machining.toggle('stock'); for (let i = 0; i < 3 && m.view.paths !== 'off'; i++) window.__marcam.machining.toggle('paths'); return true; })()");
  if (project.includes("/")) {
    const doc = await S("DOM.getDocument");
    const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
    await S("DOM.setFileInputFiles", { files: [project], nodeId });
  } else await js(`document.getElementById('example').value = '${project}'; document.getElementById('loadExample').click(); true`);
  await waitFor(() => js("document.body.dataset.state === 'done' && !!window.__marcam.state.result"), "planned", 900000);
  await waitFor(() => js("!!window.__marcam.state.machining.exact?.complete"), "rest", 300000);
  if (aim) {
    const [ax2, ay2] = aim.split(",").map(Number);
    await js(`(() => { const v = window.__marcam.state.three, m = window.__marcam.state.machining; const rc = new v.THREE.Raycaster(); rc.setFromCamera(new v.THREE.Vector2(${2 * ax2 - 1}, ${1 - 2 * ay2}), v.camera); let h = null; for (const g of [v.groups.simFinal, v.groups.work, v.groups.stock]) { if (!g) continue; h = rc.intersectObject(g, true).find((x) => x.object.isMesh && !x.object.userData.exactStock); if (h) break; } if (h) v.controls.target.copy(h.point); v.controls.update(); return !!h; })()`);
  }
  const grab = `(() => { const v = window.__marcam.state.three, ex = window.__marcam.state.machining.exact, R = v.renderer, gl = R.getContext(); const rt = ex.prev.rt; const w = rt.width, h = rt.height; const fb = R.properties.get(rt).__webglFramebuffer; gl.bindFramebuffer(gl.FRAMEBUFFER, fb); gl.readBuffer(gl.COLOR_ATTACHMENT0); const buf = new Float32Array(4 * w * h); gl.readPixels(0, 0, w, h, gl.RGBA, gl.FLOAT, buf); gl.bindFramebuffer(gl.FRAMEBUFFER, null); R.setRenderTarget(null); return buf; })()`;
  const r = await js(`await (async () => {
    const v = window.__marcam.state.three, ex = window.__marcam.state.machining.exact;
    const T = v.controls.target.clone(), ax = new v.THREE.Vector3(0, 0, 1);
    const frame = () => new Promise((r) => requestAnimationFrame(r));
    if ("${mode}" === "inside") {
      // (the camera inside the bar's uncut end, looking along it: the near plane's cap fills much of the view)
      const L = ex.uniforms.exLength.value, Rr = ex.uniforms.exRadius.value;
      const w2 = v.groups.work.matrixWorld;
      v.camera.position.set(-L + 8, 0, 0.3 * Rr).applyMatrix4(w2); v.controls.target.set(-L / 2, 0, 0.6 * Rr).applyMatrix4(w2); v.controls.update();
      T.copy(v.controls.target);
    } else v.camera.position.sub(T).multiplyScalar(${1 / zoom0}).add(T);
    v.controls.update(); window.__marcam.kickView?.();
    for (let i = 0; i < 900 && !ex.complete; i++) await frame();
    window.__marcam.exactNoRefine = true;
    const near0 = v.camera.near;
    for (let i = 0; i < ${N}; i++) {
      if ("${mode}" === "zoomin") v.camera.position.sub(T).multiplyScalar(0.97).add(T);
      else if ("${mode}" === "inside") { v.camera.position.sub(T).applyAxisAngle(ax, 0.004).add(T); }
      else { v.camera.position.sub(T).applyAxisAngle(ax, 0.015).add(T); if (i % 3 == 0) v.camera.position.sub(T).multiplyScalar(i < ${N} / 2 ? 0.99 : 1.01).add(T); }
      v.controls.update(); window.__marcam.kickView?.(); await frame();
    }
    await frame();
    const moved = ${grab};
    const reproj = ex.reprojFrames;
    window.__marcam.exactNoRefine = false;
    window.__marcam.exactNoReuse = true;
    // (the same view drawn afresh: a nudge there and back, then the progressive cast whole)
    v.camera.position.x += 1e-3; v.controls.update(); window.__marcam.kickView?.(); await frame(); await frame();
    v.camera.position.x -= 1e-3; v.controls.update(); window.__marcam.kickView?.();
    for (let i = 0; i < 600 && !ex.complete; i++) await frame();
    await frame();
    const fresh = ${grab};
    window.__marcam.exactNoReuse = false;
    let stock = 0, diff = 0, big = 0, onlyOne = 0, maxd = 0;
    for (let k = 0; k < moved.length; k += 4) {
      const a = moved[k + 3] > 0.5, b = fresh[k + 3] > 0.5;
      if (!a && !b) continue;
      stock++;
      if (a !== b) { onlyOne++; diff++; continue; }
      const d = Math.abs(moved[k] - fresh[k]) + Math.abs(moved[k + 1] - fresh[k + 1]) + Math.abs(moved[k + 2] - fresh[k + 2]);
      if (d > 0.03) diff++;
      if (d > 0.2) big++;
      maxd = Math.max(maxd, d);
    }
    const cw = v.camera.position.clone().applyMatrix4(v.groups.work.matrixWorld.clone().invert());
    const camInside = Math.hypot(cw.y, cw.z) < ex.uniforms.exRadius.value && cw.x < 0 && cw.x > -ex.uniforms.exLength.value;
    {
      const w = ex.prev.rt.width, h = ex.prev.rt.height;
      const cv = document.createElement("canvas"); cv.width = w; cv.height = h; const g = cv.getContext("2d"); const im = g.createImageData(w, h);
      for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) { const k = 4 * (y * w + x), o = 4 * ((h - 1 - y) * w + x);
        const a = moved[k + 3] > 0.5, b = fresh[k + 3] > 0.5; const d = Math.abs(moved[k] - fresh[k]) + Math.abs(moved[k + 1] - fresh[k + 1]) + Math.abs(moved[k + 2] - fresh[k + 2]);
        const c = (x) => Math.round(Math.min(1, Math.max(0, x)) * 255);
        if (a !== b) { im.data[o] = 0; im.data[o + 1] = 255; im.data[o + 2] = 255; } else if (a && d > 0.2) { im.data[o] = 255; im.data[o + 1] = 0; im.data[o + 2] = 0; } else if (a && d > 0.03) { im.data[o] = 255; im.data[o + 1] = 200; im.data[o + 2] = 0; } else { im.data[o] = c(fresh[k] * 0.6); im.data[o + 1] = c(fresh[k + 1] * 0.6); im.data[o + 2] = c(fresh[k + 2] * 0.6); }
        im.data[o + 3] = 255; }
      g.putImageData(im, 0, 0); window.__diffPng = cv.toDataURL("image/png");
    }
    return JSON.stringify({ mode: "${mode}", zoom0: ${zoom0}, camInside, reproj, complete: ex.complete, stock, differ: diff, frac: +(diff / stock).toFixed(4), big, bigFrac: +(big / stock).toFixed(4), silhouette: onlyOne, maxd: +maxd.toFixed(3) });
  })()`);
  console.log(r, "gpu resets:", gpuResets(T0));
  const durl = await js("window.__diffPng || ''");
  if (durl) writeFileSync(`${out}/diff_${project.replace(/[^a-z0-9]+/gi, "_").slice(-20)}_${mode}_${zoom0}x.png`, Buffer.from(durl.split(",")[1], "base64"));
} catch (e) { console.log("error", e.message); } finally { await app.close(); process.exit(0); }
