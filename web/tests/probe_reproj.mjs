// Scratch: the reprojection's passes timed (gl.finish between) while the view orbits at 1x.
import { sleep, startApp, waitFor } from "./harness.mjs";
const project = process.argv[2] || "knob";
const app = await startApp();
const { js, S } = app;
try {
  await js("(() => { const m = window.__marcam.state.machining; if (!m.view.stock) window.__marcam.machining.toggle('stock'); for (let i = 0; i < 3 && m.view.paths !== 'off'; i++) window.__marcam.machining.toggle('paths'); return true; })()");
  if (project.includes("/")) {
    const doc = await S("DOM.getDocument");
    const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
    await S("DOM.setFileInputFiles", { files: [project], nodeId });
  } else await js(`document.getElementById('example').value = '${project}'; document.getElementById('loadExample').click(); true`);
  await waitFor(() => js("document.body.dataset.state === 'done' && !!window.__marcam.state.result"), "planned", 900000);
  await waitFor(() => js("!!window.__marcam.state.machining.exact?.complete"), "rest", 300000);
  if (process.argv[3]) await js(`(() => { const v = window.__marcam.state.three; const [px, py, pz, tx, ty, tz] = [${process.argv[3]}]; v.camera.position.set(px, py, pz); v.controls.target.set(tx, ty, tz); v.controls.update(); return true; })()`);
  if (process.argv[4]) { const [ax, ay] = process.argv[4].split(",").map(Number); await js(`(() => { const v = window.__marcam.state.three; const rc = new v.THREE.Raycaster(); rc.setFromCamera(new v.THREE.Vector2(${2 * ax - 1}, ${1 - 2 * ay}), v.camera); let h = null; for (const g of [v.groups.simFinal, v.groups.work, v.groups.stock]) { if (!g) continue; h = rc.intersectObject(g, true).find((x) => x.object.isMesh && !x.object.userData.exactStock); if (h) break; } if (h) v.controls.target.copy(h.point); v.controls.update(); return !!h; })()`); }
  await waitFor(() => js("!!window.__marcam.state.machining.exact?.complete"), "rest again", 300000);
  await S("Profiler.enable"); await S("Profiler.setSamplingInterval", { interval: 200 }); await S("Profiler.start");
  console.log(await js(`await (async () => {
    const v = window.__marcam.state.three, ex = window.__marcam.state.machining.exact, gl = v.renderer.getContext();
    const T = v.controls.target.clone(), ax = new v.THREE.Vector3(0, 0, 1);
    const R = v.renderer;
    const origRender = R.render.bind(R);
    const log = []; const px = new Uint8Array(4); const fbt = (rt) => rt && rt.type === 1016 ? new Float32Array(4) : px; const sync = () => { const rt = R.getRenderTarget(); if (rt) { try { R.readRenderTargetPixels(rt, 0, 0, 1, 1, rt.texture.type === v.THREE.HalfFloatType ? new Uint16Array(4) : px); } catch (e) {} } else gl.readPixels(0, 0, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, px); };
    R.render = (scene, cam) => { sync(); const t = performance.now(); origRender(scene, cam); sync(); log.push([scene === ex.scene ? 'cast' : scene === ex.splatScene ? 'splat' : 'main', +(performance.now() - t).toFixed(1)]); };
    const frame = () => new Promise((r) => requestAnimationFrame(() => r(performance.now())));
    await frame();
    const per = [];
    for (let i = 0; i < 40; i++) { const tf = performance.now();
      log.length = 0;
      v.camera.position.sub(T).applyAxisAngle(ax, 0.015).add(T);
      v.controls.update();
      window.__marcam.kickView?.();
      await frame();
      per.push(Math.round(performance.now() - tf) + 'ms ' + log.map((x) => x.join(':')).join(' '));
    }
    R.render = origRender;
    const size = R.getDrawingBufferSize(new v.THREE.Vector2());
    return JSON.stringify({ size: [size.x, size.y], reproj: ex.reprojFrames, frames: per });
  })()`));
  const { profile } = await S("Profiler.stop");
  const self = new Map(); const byId = new Map(profile.nodes.map((n) => [n.id, n]));
  const dt = profile.timeDeltas; const counts = new Map();
  for (let i = 0; i < profile.samples.length; i++) counts.set(profile.samples[i], (counts.get(profile.samples[i]) || 0) + (dt[i] || 0));
  for (const [id, us] of counts) { const n = byId.get(id); const k = `${n.callFrame.functionName || "(anon)"} ${n.callFrame.url.split("/").pop()}:${n.callFrame.lineNumber + 1}`; self.set(k, (self.get(k) || 0) + us); }
  console.log([...self.entries()].sort((a, b) => b[1] - a[1]).slice(0, 15).map(([k, us]) => `${(us / 1000).toFixed(0)}ms ${k}`).join(" | "));
} catch (e) { console.log("error", e.message); } finally { await app.close(); process.exit(0); }
