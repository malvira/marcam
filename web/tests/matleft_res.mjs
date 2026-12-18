// Material left's resolution slider measured (eval branch): for each resolution (percent of the view's
// pixels along a side), the time to settle after a turn, the frames of an orbit (median, 95th
// percentile, worst), the time to draw Material left on, and the picture at rest (PNG), compared with
// the 100% picture (the share of pixels that differ).
//
//   MARCAM_E2E_GPU=1 node web/tests/matleft_res.mjs --project <file | example> --out <dir>
//        [--name impeller] [--fins 100,75,50,35] [--camera px,py,pz,tx,ty,tz] [--turns 3]
//        | --analyze <dir of pictures taken>
//
// Needs the GPU (software GL never builds the sharp view); wrap in pc-test-lock.sh.
import { mkdirSync, writeFileSync, existsSync } from "node:fs";
import { join, resolve } from "node:path";
import { gpuResets, sleep, startApp, waitFor } from "./harness.mjs";

const arg = (k, d) => (process.argv.includes(k) ? process.argv[process.argv.indexOf(k) + 1] : d);
const project = arg("--project", "knob");
const out = resolve(arg("--out", arg("--analyze", ".")));
const name = arg("--name", "matleft");
const fins = arg("--fins", "100,75,50,35").split(",").map(Number);
const cam = arg("--camera", null);
const turns = Number(arg("--turns", 3));
mkdirSync(out, { recursive: true });
const T0 = new Date();
const say = (w) => process.stderr.write(`[${((Date.now() - T0.getTime()) / 1000).toFixed(0)} s] ${w}\n`);
const analyze = arg("--analyze", null);
const app = await startApp();
const { js, S } = app;
const report = { project, pairs: {} };  // (pairs: by resolution, "100", "50"...)

const clickStats = `
window.__cmp = async (aB64, bB64) => {
  const load = (b) => new Promise((res) => { const i = new Image(); i.onload = () => res(i); i.src = "data:image/png;base64," + b; });
  const [A, B] = await Promise.all([load(aB64), load(bB64)]);
  const w = A.width, h = A.height;
  const px = (im) => { const c = document.createElement("canvas"); c.width = w; c.height = h; const g = c.getContext("2d"); g.drawImage(im, 0, 0, w, h); return g.getImageData(0, 0, w, h).data; };
  const a = px(A), b = px(B);
  const fuch = (d, i) => d[i] > 150 && d[i + 2] > 150 && d[i + 1] < 90;
  const red = (d, i) => d[i] > 170 && d[i + 1] < 80 && d[i + 2] < 80;
  const comps = (d, cls) => {
    const seen = new Uint8Array(w * h), list = [];
    for (let s = 0; s < w * h; s++) {
      if (seen[s] || !cls(d, s * 4)) continue;
      const st = [s]; seen[s] = 1; const pts = [];
      while (st.length) { const p = st.pop(); pts.push(p); const x = p % w, y = (p / w) | 0; for (let dy = -1; dy <= 1; dy++) for (let dx = -1; dx <= 1; dx++) { const nx = x + dx, ny = y + dy; if (nx < 0 || ny < 0 || nx >= w || ny >= h) continue; const q = ny * w + nx; if (!seen[q] && cls(d, q * 4)) { seen[q] = 1; st.push(q); } } }
      list.push(pts);
    }
    return list;
  };
  const near = (d, cls, p) => { const x = p % w, y = (p / w) | 0; for (let dy = -2; dy <= 2; dy++) for (let dx = -2; dx <= 2; dx++) { const nx = x + dx, ny = y + dy; if (nx >= 0 && ny >= 0 && nx < w && ny < h && cls(d, (ny * w + nx) * 4)) return true; } return false; };
  const cls = (name, f) => {
    const ca = comps(a, f), cb = comps(b, f);
    const small = ca.filter((c) => c.length <= 40);
    const kept = (list) => list.filter((c) => c.some((p) => near(b, f, p))).length;
    return { full: ca.length, reduced: cb.length, fullPx: ca.reduce((n, c) => n + c.length, 0), reducedPx: cb.reduce((n, c) => n + c.length, 0), smallFull: small.length, smallKept: kept(small), kept: kept(ca) };
  };
  let sum = 0, big = 0;
  for (let i = 0; i < a.length; i += 4) { const d = Math.abs(a[i] - b[i]) + Math.abs(a[i + 1] - b[i + 1]) + Math.abs(a[i + 2] - b[i + 2]); sum += d; if (d > 90) big++; }
  return JSON.stringify({ w, h, meanAbsRGB: +(sum / (w * h * 3)).toFixed(2), pctPixelsOff: +(100 * big / (w * h)).toFixed(2), fuchsia: cls("fuchsia", fuch), red: cls("red", red) });
};
true`;

async function shotView(file) {
  // (the colour bar and toggles hidden: the picture alone)
  await js("(() => { for (const id of ['leftBar', 'viewToggles']) { const e = document.getElementById(id); if (e) e.style.visibility = 'hidden'; } return true; })()");
  const r = JSON.parse(await js("(() => { const b = document.getElementById('view3d').getBoundingClientRect(); return JSON.stringify({ x: b.x, y: b.y, w: b.width, h: b.height }); })()"));
  const { data } = await S("Page.captureScreenshot", { format: "png", clip: { x: r.x, y: r.y, width: r.w, height: r.h, scale: 1 } });
  writeFileSync(join(out, file), Buffer.from(data, "base64"));
  await js("(() => { for (const id of ['leftBar', 'viewToggles']) { const e = document.getElementById(id); if (e) e.style.visibility = ''; } return true; })()");
  return data;
}
async function compare(a64, b64) {
  await js(`(() => { window.__cmpOut = null; window.__cmp(${JSON.stringify(a64)}, ${JSON.stringify(b64)}).then((r) => { window.__cmpOut = r; }, (e) => { window.__cmpOut = JSON.stringify({ error: String(e && e.message || e) }); }); return true; })()`);
  await waitFor(() => js("window.__cmpOut !== null"), "the comparison", 120000);
  return JSON.parse(await js("window.__cmpOut"));
}
const complete = () => js("!!window.__marcam.state.machining.exact?.complete && !window.__marcam.state.machining.busy");

try {
  if (analyze) {
    // (pictures already taken: each compared with the 100% one; no GPU needed)
    const { readFileSync, readdirSync } = await import("node:fs");
    await js(clickStats);
    const dir = resolve(analyze);
    const b64 = (f) => readFileSync(join(dir, f)).toString("base64");
    const base64 = b64(`${name}_100.png`);
    for (const f of readdirSync(dir).filter((x) => x.startsWith(`${name}_`) && x.endsWith(".png") && x !== `${name}_100.png`)) report.pairs[f] = await compare(base64, b64(f));
    process.exitCode = 0;
    throw new Error("analysis done");
  }
  await js("(() => { const m = window.__marcam.state.machining; if (!m.view.stock) window.__marcam.machining.toggle('stock'); for (let i = 0; i < 3 && m.view.paths !== 'off'; i++) window.__marcam.machining.toggle('paths'); return true; })()");
  await waitFor(() => js("document.body.dataset.state === 'done' && !!window.__marcam.state.result"), "started", 120000);
  await js("window.__r0 = window.__marcam.state.result; true");
  if (existsSync(project)) {
    const doc = await S("DOM.getDocument");
    const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
    await S("DOM.setFileInputFiles", { files: [resolve(project)], nodeId });
    await sleep(1500);
    for (let i = 0; i < 10 && (await js("document.body.dataset.state === 'ready'")); i++) await sleep(1000);
  } else {
    await js(`document.getElementById('example').value = '${project}'; document.getElementById('loadExample').click(); true`);
    await sleep(500);
  }
  await waitFor(() => js(`document.body.dataset.state === 'done' && !!window.__marcam.state.result && (window.__marcam.state.result !== window.__r0 || ${project === "knob"})`), "planned", 900000);
  say("planned");
  if (cam) {
    const [px, py, pz, tx, ty, tz] = cam.split(",").map(Number);
    await js(`(() => { const v = window.__marcam.state.three; v.camera.position.set(${px}, ${py}, ${pz}); v.controls.target.set(${tx}, ${ty}, ${tz}); v.controls.update(); return true; })()`);
  }
  await js(clickStats);
  report.size = await js("(() => { const c = window.__marcam.state.three.renderer.domElement; return [c.width, c.height]; })()");
  // (Material left on: the time to the exact picture whole, at each resolution; the first is the first load)
  let base = null;
  // (the same view for every pair: turns and orbits move the camera on)
  await js("(() => { const v = window.__marcam.state.three; window.__cam0 = { p: v.camera.position.toArray(), t: v.controls.target.toArray(), u: v.camera.up.toArray() }; return true; })()");
  const resetCam = () => js("(() => { const v = window.__marcam.state.three, c = window.__cam0; v.camera.position.fromArray(c.p); v.camera.up.fromArray(c.u); v.controls.target.fromArray(c.t); v.controls.update(); window.__marcam.kickView?.(); return true; })()");
  for (const fin of fins) {
    const key = `${fin}`;
    say(`pair ${key}`);
    if (gpuResets(T0)) throw new Error("the GPU was reset: stopped");
    const r = {};
    await js(`(() => { const m = window.__marcam.state.machining; if (m.view.left) window.__marcam.machining.toggle('left'); window.__marcam.setMatleftRes(${fin}); return true; })()`);
    await resetCam();
    await sleep(300);
    // (the plain stock cast whole at full size first)
    await waitFor(complete, "the plain stock whole", 300000);
    // time to draw: the toggle to the picture whole
    const t0 = Date.now();
    await js("(() => { window.__marcam.machining.toggle('left'); return true; })()");
    // (the picture of the new size cast: not the old one's `complete`)
    const want = `[Math.round(${report.size[0]} * ${fin} / 100), Math.round(${report.size[1]} * ${fin} / 100)]`;
    await waitFor(() => js(`(() => { const q = window.__marcam.state.machining.exact; const w = ${want}; return !!q?.complete && q.prev?.rt.width === w[0] && q.prev?.rt.height === w[1] && !window.__marcam.state.machining.busy; })()`), "Material left whole at its size", 300000);
    r.toggleOnMs = Date.now() - t0;
    await sleep(600);
    // the picture at rest
    r.shotFile = `${name}_${fin}.png`;
    const data = await shotView(r.shotFile);
    if (key === "100") base = data;
    if (base && key !== "100") r.vs100 = await compare(base, data);
    // turns: the time from the turn to the picture whole again
    const settles = [];
    for (let i = 0; i < turns; i++) {
      await js(`(() => { const v = window.__marcam.state.three; const T = v.controls.target.clone(); v.camera.position.sub(T).applyAxisAngle(new v.THREE.Vector3(0, 0, 1), 0.2).add(T); v.controls.update(); window.__marcam.kickView?.(); window.__t0 = performance.now(); return true; })()`);
      await sleep(80);
      await waitFor(complete, "settled after a turn", 120000);
      settles.push(Math.round(await js("performance.now() - window.__t0")));
      await sleep(400);
    }
    r.settleMs = settles;
    r.settleMedian = [...settles].sort((a, b) => a - b)[settles.length >> 1];
    // an orbit, frame by frame
    r.orbit = JSON.parse(await js(`await (async () => {
      const v = window.__marcam.state.three, m = window.__marcam.state.machining, ex = m.exact;
      const T = v.controls.target.clone(), ax = new v.THREE.Vector3(0, 0, 1);
      const frame = () => new Promise((r) => requestAnimationFrame(() => r(performance.now())));
      await frame(); await frame();
      ex.slowestBatch = 0;
      const dts = []; let last = await frame(), exact = 0;
      for (let i = 0; i < 120; i++) {
        v.camera.position.sub(T).applyAxisAngle(ax, 0.015).add(T);
        v.controls.update(); window.__marcam.kickView?.();
        const t = await frame(); dts.push(t - last); last = t;
        if (ex.quad.visible && !(m.stockMesh?.visible)) exact++;
      }
      const s = [...dts].sort((a, b) => a - b);
      return JSON.stringify({ frames: 120, exactFrames: exact, medianMs: +s[60].toFixed(1), p95Ms: +s[114].toFixed(1), maxMs: +s[119].toFixed(1), longestDrawMs: +(ex.slowestBatch || 0).toFixed(0) });
    })()`));
    await waitFor(complete, "settled after the orbit", 120000);
    r.finalSize = await js("(() => { const q = window.__marcam.state.machining.exact; return [q.prev?.rt.width, q.prev?.rt.height]; })()");
    report.pairs[key] = r;
    say(`${key}: toggle ${r.toggleOnMs} ms, settle ${r.settleMedian} ms, orbit p50 ${r.orbit.medianMs} p95 ${r.orbit.p95Ms}, longest draw ${r.orbit.longestDrawMs}`);
  }
  report.errors = app.pageErrors();
} catch (e) {
  if (e.message !== "analysis done") report.error = e.message;
  report.errors = app.pageErrors();
} finally {
  writeFileSync(join(out, `${name}${analyze ? "_cmp" : ""}.json`), JSON.stringify(report, null, 1));
  console.log(JSON.stringify(report));
  await app.close();
  process.exit(report.error ? 1 : 0);
}
