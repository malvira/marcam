// Scratch, guarded: GPU time of the splat and the cast passes per orbit frame (timer queries).
import { gpuResets, startApp, waitFor } from "./harness.mjs";
const T0 = new Date();
const project = process.argv[2] || "knob";
const cam = process.argv[3] || "-45,-50,28,-14,0,0";
const app = await startApp();
const { js, S } = app;
try {
  await js("(() => { const m = window.__marcam.state.machining; if (!m.view.stock) window.__marcam.machining.toggle('stock'); for (let i = 0; i < 3 && m.view.paths !== 'off'; i++) window.__marcam.machining.toggle('paths'); return true; })()");
  if (project.includes("/")) { const doc = await S("DOM.getDocument"); const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" }); await S("DOM.setFileInputFiles", { files: [project], nodeId }); }
  else await js(`document.getElementById('example').value = '${project}'; document.getElementById('loadExample').click(); true`);
  await waitFor(() => js("document.body.dataset.state === 'done' && !!window.__marcam.state.result"), "planned", 900000);
  await js(`(() => { const v = window.__marcam.state.three; const [px, py, pz, tx, ty, tz] = [${cam}]; v.camera.position.set(px, py, pz); v.controls.target.set(tx, ty, tz); v.controls.update(); return true; })()`);
  await waitFor(() => js("!!window.__marcam.state.machining.exact?.complete"), "rest", 300000);
  console.log(await js(`await (async () => {
    const v = window.__marcam.state.three, ex = window.__marcam.state.machining.exact, R = v.renderer, gl = R.getContext();
    const ext = gl.getExtension("EXT_disjoint_timer_query_webgl2");
    if (!ext) return "no timer queries";
    const orig = R.render.bind(R); const pending = [];
    R.render = (scene, cam) => { const q = gl.createQuery(); gl.beginQuery(ext.TIME_ELAPSED_EXT, q); orig(scene, cam); gl.endQuery(ext.TIME_ELAPSED_EXT); pending.push([scene === ex.scene ? "cast" : scene === ex.splatScene ? "splat" : "main", q, frameNo]); };
    let frameNo = 0;
    const T = v.controls.target.clone();
    const frame = () => new Promise((r) => requestAnimationFrame(() => r(performance.now())));
    let last = await frame(); const dts = [];
    for (let i = 0; i < 30; i++) { frameNo = i; v.camera.position.sub(T).applyAxisAngle(new v.THREE.Vector3(0, 0, 1), 0.015).add(T); v.controls.update(); window.__marcam.kickView?.(); const t = await frame(); dts.push(Math.round(t - last) + "/" + R.info.render.calls + "/" + R.info.memory.textures + "/" + R.info.memory.geometries); last = t; }
    R.render = orig;
    for (let k = 0; k < 60; k++) await frame();
    const per = {};
    for (const [kind, q, f] of pending) { if (!gl.getQueryParameter(q, gl.QUERY_RESULT_AVAILABLE)) continue; const ns = gl.getQueryParameter(q, gl.QUERY_RESULT); (per[f] ||= {})[kind] = +(((per[f]?.[kind]) || 0) + ns / 1e6).toFixed(2); }
    return JSON.stringify({ dts, gpu: per, disjoint: gl.getParameter(ext.GPU_DISJOINT_EXT) });
  })()`));
  console.log("gpu resets:", gpuResets(T0));
} catch (e) { console.log("error", e.message); } finally { await app.close(); process.exit(0); }
