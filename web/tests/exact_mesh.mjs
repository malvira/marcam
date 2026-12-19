// The exact stock's mesh (gpu/exactmesh.js) against the exact picture: how long it takes to make and
// how big it is, how the view moves with it, and in several views how far its points are from the
// exact ones at the same pixels (mm and pixels), and where one has stock and the other not.
//
//   node web/tests/exact_mesh.mjs [--project <file | example>] [--setup <id>] [--play]
//
// `--play`: the playback's mesh, kept and cut on by the moves played (gpu/exactmesh.js's `patch`), against
// the exact picture at several playheads, played to and scrubbed to, and how it follows the playhead.
import { existsSync } from "node:fs";
import { resolve } from "node:path";
import { gpuResets, sleep, startApp, waitFor } from "./harness.mjs";

const arg = (k, d) => (process.argv.includes(k) ? process.argv[process.argv.indexOf(k) + 1] : d);
const project = arg("--project", "knob");
const setup = arg("--setup", "");
const T0 = new Date();
const app = await startApp();
const { js, S } = app;
const fails = [];
const check = (name, ok, detail) => {
  console.log(`${ok ? "PASS" : "FAIL"}  ${name}  (${JSON.stringify(detail)})`);
  if (!ok) fails.push(name);
  if (gpuResets(T0)) throw new Error("the GPU was reset: stopped");
};
try {
  await js("(() => { const m = window.__marcam.state.machining; if (!m.view.stock) window.__marcam.machining.toggle('stock'); for (let i = 0; i < 3 && m.view.paths !== 'off'; i++) window.__marcam.machining.toggle('paths'); return true; })()");
  const planned = () => waitFor(() => js("document.body.dataset.state === 'done' && !!window.__marcam.state.result && window.__marcam.state.result !== window.__r0 && window.__marcam.planIdle?.() !== false"), "planned", 900000);
  await planned();
  if (project !== "knob") {
    await js("window.__r0 = window.__marcam.state.result; true");
    if (existsSync(project)) {
      const doc = await S("DOM.getDocument");
      const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
      await S("DOM.setFileInputFiles", { files: [resolve(project)], nodeId });
      await sleep(1500);
    } else await js(`document.getElementById('example').value = '${project}'; document.getElementById('loadExample').click(); true`);
    await planned();
  }
  if (setup) {
    await js("window.__r0 = window.__marcam.state.result; true");
    await js(`(() => { const s = document.getElementById('treeSetup'); s.value = '${setup}'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()`);
    await planned();
  }
  await sleep(1500);
  await waitFor(() => js("!!window.__marcam.machining.state.exact?.complete"), "the stock drawn exact", 300000);
  const t0 = Date.now();
  // (the page meanwhile: its frames)
  await js("(() => { const P = (window.__pf = { last: performance.now(), worst: 0, n: 0, long: 0 }); const f = (t) => { const d = t - P.last; P.last = t; P.n++; P.worst = Math.max(P.worst, d); if (d > 100) P.long++; if (!P.stop) requestAnimationFrame(f); }; requestAnimationFrame(f); return true; })()");
  await waitFor(() => js("(() => { const x = window.__marcam.machining.state.exactMesh; return !!x && x.done === x.run; })()"), "the mesh made", 600000);
  const built = await js("(() => { const x = window.__marcam.machining.state.exactMesh; window.__pf.stop = true; return { levels: x.log.map((l) => ({ h: l.h, s: +(l.ms / 1000).toFixed(2), triangles: l.triangles, vertices: l.vertices, MB: +(l.bytes / 1e6).toFixed(1), showMs: +l.showMs.toFixed(1) })), workers: x.workers.length, cores: navigator.hardwareConcurrency, frames: window.__pf }; })()");
  console.log(`      (made in ${((Date.now() - t0) / 1000).toFixed(1)} s: ${JSON.stringify(built)})`);
  check("the mesh made in the background, finer as it goes", built.levels.length >= 2, built.levels.length);
  // the view turned, frame after frame: with it, and without (a ray a pixel), each 120 frames
  const turn = (mesh) =>
    js(`await (async () => {
    window.__marcam.noExactMesh = ${!mesh};
    const v = window.__marcam.state.three, m = window.__marcam.machining.state, ax = new v.THREE.Vector3(0, 0, 1), T = v.controls.target.clone();
    const gl = v.renderer.getContext();
    await new Promise((r) => setTimeout(r, 1500));
    const frame = () => new Promise((r) => requestAnimationFrame(r));
    const dts = []; let last = await frame(), seen = 0, pictures = m.exact.shows || 0;
    for (let i = 0; i < 120; i++) {
      v.camera.position.sub(T).applyAxisAngle(ax, 0.02).add(T);
      v.controls.update();
      window.__marcam.kickView?.();
      const t = await frame();
      dts.push(t - last);
      last = t;
      if (m.exactMesh?.group.visible) seen++;
    }
    pictures = (m.exact.shows || 0) - pictures;
    dts.sort((a, b) => a - b);
    // (what a frame of it costs: drawn 20 times, and waited for)
    let draw = null;
    if (${mesh}) {
      m.exactMesh.group.visible = true; m.exact.quad.visible = false;
      const px = new Uint8Array(4);
      v.renderer.render(v.scene, v.camera); gl.readPixels(0, 0, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, px);
      const a = performance.now();
      for (let i = 0; i < 20; i++) { v.renderer.render(v.scene, v.camera); gl.readPixels(0, 0, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, px); }
      draw = +((performance.now() - a) / 20).toFixed(2);
    }
    window.__marcam.noExactMesh = false;
    return { frames: dts.length, meshed: seen, pictures, medianMs: +dts[60].toFixed(1), p95Ms: +dts[114].toFixed(1), worstMs: +dts[119].toFixed(1), drawMs: draw, size: [v.renderer.domElement.width, v.renderer.domElement.height] };
  })()`);
  const on = await turn(true), off = await turn(false);
  console.log(`      (turned with the mesh ${JSON.stringify(on)}; with rays ${JSON.stringify(off)})`);
  check("the view turned: the mesh every frame, half of them within 20 ms", on.meshed >= 115 && on.medianMs < 20, on);
  // the mesh's points against the exact ones, in views from all round and close in
  const compare = (turnBy, zoom, which = "group") =>
    js(`await (async () => {
    const st = window.__marcam.state, v = st.three, m = window.__marcam.machining.state, { THREE, renderer: R, camera } = v, gl = R.getContext();
    const T = v.controls.target.clone();
    camera.position.sub(T).applyAxisAngle(new THREE.Vector3(0, 0, 1), ${turnBy}).multiplyScalar(${1 / zoom}).add(T);
    v.controls.update();
    window.__marcam.noExactMesh = true;
    window.__marcam.kickView?.();
    const t0 = performance.now();
    await new Promise((r) => setTimeout(r, 400));
    while (!m.exact.complete && performance.now() - t0 < 60000) await new Promise((r) => setTimeout(r, 50));
    const rt = m.exact.prev.rt, w = rt.width, h = rt.height;
    const grab = (f, k) => { gl.bindFramebuffer(gl.FRAMEBUFFER, R.properties.get(f).__webglFramebuffer); gl.readBuffer(gl.COLOR_ATTACHMENT0 + k); const b = new Float32Array(4 * w * h); gl.readPixels(0, 0, w, h, gl.RGBA, gl.FLOAT, b); return b; };
    const E = grab(rt, 1), EN = grab(rt, 2);
    const t2 = new THREE.WebGLRenderTarget(w, h, { type: THREE.FloatType, minFilter: THREE.NearestFilter, magFilter: THREE.NearestFilter });
    const mat = new THREE.ShaderMaterial({ glslVersion: THREE.GLSL3, vertexShader: "in float aOp; out vec3 vP; flat out float vOp; void main() { vP = position; vOp = aOp; gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0); }", fragmentShader: "precision highp float; in vec3 vP; flat in float vOp; layout(location = 0) out highp vec4 o; void main() { o = vec4(vP, 1.0 + vOp); }" });
    const g = ${which === "patch"} ? m.exactMesh.fine.group : m.exactMesh.group, sc = new THREE.Scene(), par = g.parent, was = g.visible;
    const mats = g.children.map((c) => c.material);
    g.children.forEach((c) => (c.material = mat));
    const holder = new THREE.Group();
    par.updateWorldMatrix(true, false);
    holder.matrixAutoUpdate = false; holder.matrix.copy(par.matrixWorld);
    sc.add(holder); holder.add(g); g.visible = true;
    const cc = R.getClearColor(new THREE.Color()), ca = R.getClearAlpha();
    R.setRenderTarget(t2); R.setClearColor(0, 0); R.clear(); R.render(sc, camera);
    const M = grab(t2, 0);
    R.setRenderTarget(null); R.setClearColor(cc, ca);
    par.add(g); g.visible = was;
    g.children.forEach((c, i) => (c.material = mats[i]));
    mat.dispose(); t2.dispose();
    window.__marcam.noExactMesh = false;
    window.__marcam.kickView?.();
    const inv = new THREE.Matrix4().copy(par.matrixWorld).invert();
    const cam = camera.position.clone().applyMatrix4(inv);
    const pxAt = (d) => h / (2 * Math.tan((camera.fov * Math.PI) / 360) * d);
    const mm = [], px = [];
    const r = { capped: 0, stock: 0, onlyExact: 0, onlyMesh: 0, inner: 0, op: 0, far: 0 };
    const has = (A, k) => A[k + 3] > 0.5;
    // (a pixel at an outline falls to either side: one inside it, round which the other has stock)
    const edge = (A, x, y) => { for (let j = -1; j <= 1; j++) for (let i = -1; i <= 1; i++) { const a = x + i, b = y + j; if (a < 0 || b < 0 || a >= w || b >= h) return true; if (!has(A, 4 * (b * w + a))) return true; } return false; };
    for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
      const k = 4 * (y * w + x), e = has(E, k), q = has(M, k);
      if (!e && !q) continue;
      // (where the view's near plane cuts the stock: shown flat by the exact one; the mesh is not shown
      // from there)
      if (E[k + 3] > 1.6) { r.capped++; continue; }
      r.stock++;
      if (e !== q) { if (e) r.onlyExact++; else r.onlyMesh++; if (!edge(e ? E : M, x, y)) r.inner++; continue; }
      const dx = E[k] - M[k], dy = E[k + 1] - M[k + 1], dz = E[k + 2] - M[k + 2];
      // (across the exact surface there: along the ray it is as much more as the ray slants)
      const d = Math.abs(dx * EN[k] + dy * EN[k + 1] + dz * EN[k + 2]);
      const dist = Math.hypot(E[k] - cam.x, E[k + 1] - cam.y, E[k + 2] - cam.z);
      // (another surface: where a near thing's outline hides a far one, a pixel off)
      if (Math.hypot(dx, dy, dz) > 0.5) { r.far++; continue; }
      mm.push(d); px.push(d * pxAt(dist));
      if (Math.abs(M[k + 3] - 1 - (EN[k + 3] % 16384)) > 0.5) r.op++;
    }
    const q = (a, f) => (a.length ? +a[Math.min(a.length - 1, Math.floor(a.length * f))].toFixed(4) : null);
    mm.sort((a, b) => a - b); px.sort((a, b) => a - b);
    return { ...r, h: ${which === "patch"} ? m.exactMesh.fine.h : m.exactMesh.h, pxPerMm: +pxAt(cam.length()).toFixed(1), mm: { median: q(mm, 0.5), p99: q(mm, 0.99), p999: q(mm, 0.999), max: q(mm, 1) }, px: { median: q(px, 0.5), p99: q(px, 0.99), p999: q(px, 0.999), max: q(px, 1) }, over02mm: mm.filter((d) => d > 0.02).length, over1px: px.filter((d) => d > 1).length, fits: ${which === "patch"} ? m.exactMesh.patchFits(pxAt(Math.max(0.1, cam.length()))) : m.exactMesh.fits(m.exact.uniforms.exCut.value, pxAt(Math.max(0.1, cam.length()))) };
  })()`);
  for (const [what, a, z] of [["as it is", 0, 1], ["turned 80 degrees", 1.4, 1], ["turned 160 degrees, 2.5 times closer", 1.4, 2.5], ["turned back, 2 times out", -2.2, 0.5]]) {
    const r = await compare(a, z);
    check(`the mesh against the exact picture, ${what}`, r.stock > 2000 && r.px.p99 < 1 && r.mm.p99 < 0.02 && r.far + r.inner <= 0.001 * r.stock, r);
  }
  // back at rest: the exact one again
  await sleep(500);
  await waitFor(() => js("!!window.__marcam.machining.state.exact?.complete"), "at rest", 60000).catch(() => {});
  await sleep(300);
  const rest = await js("(() => { const m = window.__marcam.machining.state; return { quad: m.exact.quad.visible, mesh: m.exactMesh.group.visible }; })()");
  check("come to rest: the exact picture, not the mesh", rest.quad && !rest.mesh, rest);
  if (process.argv.includes("--play")) {
    await js("document.getElementById('simOpen').click(); true");
    await waitFor(() => js("(() => { const m = window.__marcam.machining.state; return !!(m.open && m.expanded && m.solid && m.session && !m.busy); })()"), "the playback", 600000);
    await js("(() => { const m = window.__marcam.state.machining; for (let i = 0; i < 3 && m.view.paths !== 'off'; i++) window.__marcam.machining.toggle('paths'); return true; })()");
    await waitFor(() => js("!!window.__marcam.machining.state.exactMesh?.allPrepared"), "the mesh kept for it", 300000);
    const kept = await js("(() => { const x = window.__marcam.machining.state.exactMesh; return { ms: Math.round(x.allPrepared), quickMs: Math.round(x.prepared), kept: [x.fine, x.quick].map((k) => ({ h: k.h, MB: Math.round(k.bytes / 1e6), msAMove: +k.perMove.toFixed(3) })) }; })()");
    console.log(`      (the mesh kept for the playback: ${JSON.stringify(kept)})`);
    await js("(() => { const v = window.__marcam.state.three, T = v.controls.target; v.camera.position.sub(T).multiplyScalar(1.25).add(T); v.controls.update(); window.__cam = v.camera.position.toArray(); return true; })()");
    const scrub = (f) => js(`(() => { const m = window.__marcam.machining.state, s = document.getElementById('simScrub'); s.value = String(Math.floor(m.session.segments * ${f})); s.dispatchEvent(new Event('input')); return true; })()`);
    const there = async () => {
      await waitFor(() => js("(() => { const m = window.__marcam.machining.state; return !m.busy && !m.playing; })()"), "the playhead there", 300000);
      await sleep(600);
      await waitFor(() => js("(() => { const m = window.__marcam.machining.state, x = m.exactMesh; return m.exact.complete && m.exact.quad.visible && !x.seen && !x.following && x.fine.cut === m.exact.uniforms.exCut.value && x.refined === x.fine.cut; })()"), "the exact picture there", 120000);
    };
    const against = async (what) => {
      await there();
      const at = await js("(() => { const m = window.__marcam.machining.state; return [m.pos, m.session.segments]; })()");
      // (as far off as the mesh at rest was looked at from)
      for (const [w, a, z] of [["", 0, 1], [", turned 80 degrees", 1.4, 1], [", turned 160 degrees, 2.5 times closer", 2.8, 2.5]]) {
        await js("(() => { const v = window.__marcam.state.three; v.camera.position.fromArray(window.__cam); v.controls.update(); return true; })()");
        const r = await compare(a, z, "patch");
        await js("(() => { const v = window.__marcam.state.three; v.camera.position.fromArray(window.__cam); v.controls.update(); return true; })()");
        // (too close for it: the rays shown instead)
        if (process.argv.includes("--whole")) await js("(async () => { const m = window.__marcam.machining.state, x = m.exactMesh; x.wanted = null; await x.build(m.exact.uniforms.exCut.value); })().then(() => true)");
        if (process.argv.includes("--whole")) console.log("      whole", JSON.stringify(await compare(0, 1, "group")));
        if (!r.fits) console.log(`      (the mesh kept, ${what}${w}: not shown so close: ${JSON.stringify(r)})`);
        else check(`the mesh kept, ${what}${w}`, r.stock > 2000 && r.px.p99 < 1 && r.mm.p99 < 0.02 && r.far + r.inner <= 0.001 * r.stock, { at, ...r });
      }
    };
    // played a while from a place, at a speed, and paused
    const play = async (f, sp, ms) => {
      await scrub(f);
      await there();
      const r = await js(`await (async () => {
        const m = window.__marcam.machining.state, s = document.getElementById('simSpeed');
        s.value = '${sp}'; s.dispatchEvent(new Event('input')); s.dispatchEvent(new Event('change'));
        document.getElementById('simPlay').click();
        const t0 = performance.now(), hist = [], lag = []; let n = 0, meshed = 0;
        while (performance.now() - t0 < ${ms} && (m.playing || n < 10)) {
          await new Promise((r) => requestAnimationFrame(r));
          const t = performance.now(), want = m.exact.uniforms.exCut.value, shown = m.exactMesh.patchCut;
          if (!hist.length || hist[hist.length - 1][1] !== want) hist.push([t, want]);
          if (t - t0 < 150) continue;
          n++;
          if (m.exactMesh.patch.visible) meshed++;
          let k = hist.length - 1;
          while (k > 0 && hist[k][1] > shown) k--;
          lag.push(k === hist.length - 1 ? 0 : t - hist[k + 1][0]);
        }
        if (m.playing) document.getElementById('simPlay').click();
        lag.sort((a, b) => a - b);
        return { frames: n, meshed, lagMs: { median: Math.round(lag[lag.length >> 1]), p95: Math.round(lag[Math.floor(lag.length * 0.95)]), max: Math.round(lag[lag.length - 1]) } };
      })()`);
      check(`played at x${10 ** sp}: the mesh in every frame, half of them within 100 ms of the playhead`, r.meshed >= r.frames - 2 && r.lagMs.median <= 100, r);
    };
    await scrub(0);
    await against("the uncut stock");
    await play(0, 2, 2500);
    await against("played on from the start at x100");
    await play(0.3, 3, 1200);
    await against("played on from 30 % at x1000");
    await play(0.55, 1, 2500);
    await against("played on from 55 % at x10");
    await scrub(0.8);
    await against("scrubbed on to 80 %");
    await scrub(0.42);
    await against("scrubbed back to 42 %");
    await scrub(1);
    await against("at the end");
  }
} catch (e) {
  fails.push(e.message);
  console.log("FAIL ", e.message);
} finally {
  const errs = app.pageErrors();
  if (errs.length) {
    fails.push("page errors");
    console.log("FAIL  page errors", JSON.stringify(errs).slice(0, 800));
  }
  console.log(fails.length ? `${fails.length} FAILED` : "ALL PASS");
  await app.close();
  process.exit(fails.length ? 1 : 0);
}
