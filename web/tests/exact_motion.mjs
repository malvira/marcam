// The exact stock while the view moves and while it plays (Mar: "Always display the clear
// view"; "also ... during playback"): frame times, how often and how far its drawing went
// coarser than the view, and pictures at the coarsest; the app's own loop throughout.
//
//   node web/tests/exact_motion.mjs --project <file | example> [--camera px,py,pz,tx,ty,tz]
//        [--aim x,y] [--out dir] [--name prefix] [--play]
import { mkdirSync, writeFileSync, existsSync } from "node:fs";
import { join, resolve } from "node:path";
import { sleep, startApp, waitFor } from "./harness.mjs";

const arg = (k, d) => (process.argv.includes(k) ? process.argv[process.argv.indexOf(k) + 1] : d);
const project = arg("--project", "knob");
const out = resolve(arg("--out", "."));
const name = arg("--name", "motion");
const cam = arg("--camera", null);
const aim = arg("--aim", null);
mkdirSync(out, { recursive: true });
const app = await startApp();
const { js, S } = app;
const report = { project, views: {} };
const snap = async (file) => {
  const { data } = await S("Page.captureScreenshot", { format: "png" });
  writeFileSync(join(out, file), Buffer.from(data, "base64"));
};
try {
  await js("(() => { const m = window.__marcam.state.machining; if (!m.view.stock) window.__marcam.machining.toggle('stock'); for (let i = 0; i < 3 && m.view.paths !== 'off'; i++) window.__marcam.machining.toggle('paths'); return true; })()");
  // (the plan of the knob startApp loads, so it is not taken for the one asked for)
  await waitFor(() => js("document.body.dataset.state === 'done' && !!window.__marcam.state.result"), "started", 120000);
  await js("window.__r0 = window.__marcam.state.result; true");
  if (existsSync(project)) {
    const doc = await S("DOM.getDocument");
    const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
    await S("DOM.setFileInputFiles", { files: [resolve(project)], nodeId });
    await sleep(1500);
    // (an opened project plans by itself: one that stays unplanned has no operation to plan)
    for (let i = 0; i < 10 && (await js("document.body.dataset.state === 'ready'")); i++) await sleep(1000);
    if (await js("document.body.dataset.state === 'ready'")) throw new Error("opened, and nothing planned: a project without operations?");
  } else {
    await js(`document.getElementById('example').value = '${project}'; document.getElementById('loadExample').click(); true`);
    await sleep(500);
  }
  await waitFor(() => js(`document.body.dataset.state === 'done' && !!window.__marcam.state.result && (window.__marcam.state.result !== window.__r0 || ${project === "knob"})`), "planned", 600000);
  await waitFor(() => js("!!window.__marcam.state.machining.exact?.complete"), "the exact stock at rest", 300000);
  if (cam) {
    const [px, py, pz, tx, ty, tz] = cam.split(",").map(Number);
    await js(`(() => { const v = window.__marcam.state.three; v.camera.position.set(${px}, ${py}, ${pz}); v.controls.target.set(${tx}, ${ty}, ${tz}); v.controls.update(); return true; })()`);
  }
  if (aim) {
    const [ax, ay] = aim.split(",").map(Number);
    await js(`(() => { const v = window.__marcam.state.three, m = window.__marcam.state.machining; const rc = new v.THREE.Raycaster(); rc.setFromCamera(new v.THREE.Vector2(${2 * ax - 1}, ${1 - 2 * ay}), v.camera); const was = m.stockMesh?.visible; let h = null; for (const g of [m.stockMesh, v.groups.simFinal, v.groups.work]) { if (!g) continue; h = rc.intersectObject(g, true).find((x) => x.object.isMesh && !x.object.userData.exactStock); if (h) break; } if (h) v.controls.target.copy(h.point); v.controls.update(); return !!h; })()`);
  }
  // orbit then zoom, frame by frame, at 1x and 16x nearer
  const motion = (zoom, label) => js(`await (async () => {
    const v = window.__marcam.state.three, m = window.__marcam.state.machining, ex = m.exact;
    const T = v.controls.target.clone(), ax = new v.THREE.Vector3(0, 0, 1);
    v.camera.position.sub(T).multiplyScalar(${1 / zoom}).add(T);
    v.controls.update();
    const frame = () => new Promise((r) => requestAnimationFrame(() => r(performance.now())));
    await frame(); await frame();
    const dts = [];
    let last = await frame(), exact = 0, frames = 0;
    for (let i = 0; i < 120; i++) {
      if (i < 60) v.camera.position.sub(T).applyAxisAngle(ax, 0.015).add(T);
      else v.camera.position.sub(T).multiplyScalar(i < 90 ? 0.99 : 1.01).add(T);
      v.controls.update();
      window.__marcam.kickView?.();
      const t = await frame();
      dts.push(t - last);
      last = t;
      frames++;
      if (ex.quad.visible && !(m.stockMesh?.visible)) exact++;
    }
    const sorted = [...dts].sort((a, b) => a - b);
    return JSON.stringify({ frames, exact, medianMs: +sorted[sorted.length >> 1].toFixed(1), p95Ms: +sorted[Math.floor(sorted.length * 0.95)].toFixed(1), maxMs: +sorted[sorted.length - 1].toFixed(1), fps: +(1000 / sorted[sorted.length >> 1]).toFixed(0) });
  })()`).then(JSON.parse);
  for (const [zoom, label] of [[1, "1x"], [16, "16x"]]) {
    report.views[label] = await motion(zoom, label);
    // the drawing mid-move, held there (no refining) and pictured mid-move
    await js(`(() => { const ex = window.__marcam.state.machining.exact; window.__marcam.exactNoRefine = true; const v = window.__marcam.state.three; v.camera.position.applyAxisAngle(new v.THREE.Vector3(0, 0, 1), 0.01); v.controls.update(); window.__marcam.kickView?.(); return true; })()`);
    await sleep(400);
    await snap(`${name}_${label}_moving.png`);
    await js("(() => { window.__marcam.exactNoRefine = false; return true; })()");
    await waitFor(() => js("!!window.__marcam.state.machining.exact?.complete"), "refined", 60000);
    await snap(`${name}_${label}_rest.png`);
    // (back out for the next)
    await js(`(() => { const v = window.__marcam.state.three; const T = v.controls.target.clone(); v.camera.position.sub(T).multiplyScalar(${zoom}).add(T); v.controls.update(); return true; })()`);
    await sleep(600);
  }
  if (process.argv.includes("--play")) {
    // the playback with its stock, played from the start at x1, x10 and x1000
    await js("document.getElementById('simOpen').click(); true");
    await waitFor(() => js("(() => { const m = window.__marcam.state.machining; return !!(m.open && m.expanded && m.solid && m.session && !m.busy); })()"), "the playback with its stock", 600000);
    await waitFor(() => js("!!window.__marcam.state.machining.exact?.complete"), "the exact stock in the playback", 300000);
    await js("(() => { const m = window.__marcam.state.machining; for (let i = 0; i < 3 && m.view.paths !== 'off'; i++) window.__marcam.machining.toggle('paths'); return true; })()");
    report.play = {};
    for (const sp of ["0", "1", "3"]) {
      await js("await window.__marcam.machining.seek(0); true");
      await waitFor(() => js("!window.__marcam.state.machining.busy"), "start", 120000);
      await waitFor(() => js("!!window.__marcam.state.machining.exact?.complete"), "drawn at the start", 60000).catch(() => {});
      await js(`(() => { const s = document.getElementById('simSpeed'); s.value = '${sp}'; s.dispatchEvent(new Event('input')); s.dispatchEvent(new Event('change')); return true; })()`);
      await js("document.getElementById('simPlay').click(); true");
      await sleep(300);
      report.play[`x${10 ** sp}`] = await js(`await (async () => {
        const m = window.__marcam.state.machining, ex = m.exact;
        const frame = () => new Promise((r) => requestAnimationFrame(() => r(performance.now())));
        const swaps0 = ex.swaps || 0, moved0 = ex.reprojFrames || 0;
        ex.slowestBatch = 0;
        const t0 = performance.now();
        const dts = [];
        // (the playhead whose stock is on the screen: how often it moves on, how far it lags)
        const shown = new Set(), lag = [];
        let last = await frame(), exact = 0, frames = 0;
        for (let i = 0; i < 120; i++) {
          const t = await frame();
          dts.push(t - last);
          shown.add(ex.rtCut);
          lag.push(ex.uniforms.exCut.value - (ex.rtCut ?? 0));
          last = t;
          if (!m.playing) break;
          frames++;
          if (ex.quad.visible && !(m.stockMesh?.visible)) exact++;
        }
        const sorted = [...dts].sort((a, b) => a - b);
        return JSON.stringify({ frames, exact, playheads: shown.size, playheadsPerS: +(shown.size / ((performance.now() - t0) / 1000)).toFixed(1), maxLagMoves: Math.max(...lag), endLagMoves: lag[lag.length - 1], castFrames: (ex.swaps || 0) - swaps0, movedFrames: (ex.reprojFrames || 0) - moved0, perS: +(((ex.swaps || 0) - swaps0) / ((performance.now() - t0) / 1000)).toFixed(1), slowestBatchMs: +(ex.slowestBatch || 0).toFixed(0), maxMs: +sorted[sorted.length - 1].toFixed(0), medianMs: +sorted[sorted.length >> 1].toFixed(1), p95Ms: +sorted[Math.floor(sorted.length * 0.95)].toFixed(1) });
      })()`).then(JSON.parse);
      await snap(`${name}_play_x${10 ** sp}.png`);
      await js("document.getElementById('simPlay').click(); true");
      await sleep(500);
    }
  }
  report.size = await js("(() => { const c = window.__marcam.state.three.renderer.domElement; return [c.width, c.height]; })()");
  report.errors = app.pageErrors();
} catch (e) {
  report.error = e.message;
  report.errors = app.pageErrors();
} finally {
  console.log(JSON.stringify(report));
  await app.close();
  process.exit(report.error ? 1 : 0);
}
