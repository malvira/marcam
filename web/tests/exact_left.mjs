// The exact stock's material left against the part itself: each sample's distance, as the GPU kept
// it, against one worked out here from the part's triangles (the nearest point, and which side of the
// part by how often the part goes round the sample): a sharp edge's points must not read as inside.
//
//   node web/tests/exact_left.mjs [--project <file | example>] [--samples 1500] [--work <n>]
// (`--work`: each ray's work in a draw at most n, exWorkMax: rays stopped in the part's walks and
// resumed there, the same distances asked for)
import { existsSync } from "node:fs";
import { resolve } from "node:path";
import { sleep, startApp, waitFor } from "./harness.mjs";

const arg = (k, d) => (process.argv.includes(k) ? process.argv[process.argv.indexOf(k) + 1] : d);
const project = arg("--project", "plate");
const samples = Number(arg("--samples", 1500));
const work = arg("--work", null);
const app = await startApp();
const { js, S } = app;
let ok = false;
try {
  // (MARCAM_E2E_WARP: D3D11 on the CPU, no GPU touched; the exact picture asked for there anyway)
  if (process.env.MARCAM_E2E_WARP) await js("(window.__marcam.exactOnSoftware = true)");
  if (work != null) await js(`(window.__marcam.exactWorkMax = ${Number(work)}, window.__marcam.exactResumeStats = true, true)`);
  await js("(() => { const m = window.__marcam.state.machining; if (!m.view.stock) window.__marcam.machining.toggle('stock'); return true; })()");
  const planned = () => waitFor(() => js("document.body.dataset.state === 'done' && !!window.__marcam.state.result && window.__marcam.state.result !== window.__r0 && window.__marcam.planIdle?.() !== false"), "planned", 900000);
  const t0 = Date.now(), stage = (w) => process.env.MARCAM_E2E_WARP && console.log(`      (${((Date.now() - t0) / 1000).toFixed(0)} s: ${w})`);
  await planned();
  stage("the first project planned");
  await js("window.__r0 = window.__marcam.state.result; true");
  if (existsSync(project)) {
    const doc = await S("DOM.getDocument");
    const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
    await S("DOM.setFileInputFiles", { files: [resolve(project)], nodeId });
    await sleep(1500);
  } else await js(`document.getElementById('example').value = '${project}'; document.getElementById('loadExample').click(); true`);
  await planned();
  stage("planned");
  await sleep(1500);
  await waitFor(() => js("(() => { const m = window.__marcam.machining.state; return !!m.exact?.complete && !m.busy; })()"), "the stock drawn", 300000);
  stage("the stock drawn");
  const r = JSON.parse(await js(`await (async () => {
    const v = window.__marcam.state.three, R = v.renderer, gl = R.getContext(), ex = window.__marcam.state.machining.exact, rt = ex.prev.rt;
    gl.bindFramebuffer(gl.FRAMEBUFFER, R.properties.get(rt).__webglFramebuffer);
    gl.readBuffer(gl.COLOR_ATTACHMENT0 + 1);
    const P = new Float32Array(4 * rt.width * rt.height);
    gl.readPixels(0, 0, rt.width, rt.height, gl.RGBA, gl.FLOAT, P);
    const T = ex.partTextures[1].image.data, n = ex.uniforms.exPartCount.value, sign = ex.uniforms.exPartSign.value, reach = ex.uniforms.exLeftR.value;
    const hit = [];
    for (let k = 0; k < P.length; k += 4) if (P[k + 3] >= 1 && (P[k + 3] - 1) * 512 < 14.5) hit.push(k);
    const dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2], sub = (a, b) => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    const len = (a) => Math.sqrt(dot(a, a));
    const at = (k, i) => [T[12 * k + 4 * i], T[12 * k + 4 * i + 1], T[12 * k + 4 * i + 2]];
    const out = { drawn: hit.length, triangles: n, looked: 0, off: 0, wrongSide: 0, worst: 0, first: [], rounds: ex.lastJob?.resumed || 0, stoppedFirst: ex.lastJob?.stopped?.[0] || null };
    const tris = Array.from({ length: n }, (_, k) => [at(k, 0), at(k, 1), at(k, 2)]);
    const N = Math.min(${samples}, hit.length);
    for (let s = 0; s < N; s++) {
      const k = hit[Math.floor(((s + 0.5) * hit.length) / N)], p = [P[k], P[k + 1], P[k + 2]], raw = (P[k + 3] - 1) * 512;
      // (inside the part past the overcut tolerance: kept as the overcut's tag, 14.25 (v4.8.0), read as 0)
      const got = raw > 14.125 && raw < 14.375 ? 0 : raw;
      if (got >= 14.5) continue;
      let best = Infinity, w = 0;
      for (const [a, b, c] of tris) {
        const u = sub(b, a), e = sub(c, a), q0 = sub(p, a);
        const uu = dot(u, u), uv = dot(u, e), vv = dot(e, e), wu = dot(q0, u), wv = dot(q0, e), det = uu * vv - uv * uv;
        let d = Infinity;
        if (det > 1e-14) { const x = (vv * wu - uv * wv) / det, y = (uu * wv - uv * wu) / det; if (x >= 0 && y >= 0 && x + y <= 1) d = len(sub(p, [0, 1, 2].map((i) => a[i] + x * u[i] + y * e[i]))); }
        if (d === Infinity) for (const [f, g] of [[a, b], [b, c], [c, a]]) { const h = sub(g, f), t = Math.max(0, Math.min(1, dot(sub(p, f), h) / Math.max(1e-14, dot(h, h)))); d = Math.min(d, len(sub(p, [0, 1, 2].map((i) => f[i] + t * h[i])))); }
        best = Math.min(best, d);
        const A = sub(a, p), B = sub(b, p), C = sub(c, p), la = len(A), lb = len(B), lc = len(C);
        const cr = [B[1] * C[2] - B[2] * C[1], B[2] * C[0] - B[0] * C[2], B[0] * C[1] - B[1] * C[0]];
        w += 2 * Math.atan2(dot(A, cr), la * lb * lc + dot(A, B) * lc + dot(B, C) * la + dot(C, A) * lb);
      }
      const inside = (w * sign) / (4 * Math.PI) > 0.5;
      const want = inside ? 0 : Math.min(best, reach);
      out.looked++;
      // (where the sample is at the surface, within what 32 bits know it by, either is right)
      const d = Math.abs(got - want);
      if (d > 0.005) { out.off++; if (inside !== (got === 0) && best > 0.005) out.wrongSide++; if (out.first.length < 6) out.first.push({ p: p.map((x) => +x.toFixed(4)), got: +got.toFixed(4), want: +want.toFixed(4), inside }); }
      out.worst = Math.max(out.worst, d);
      if (s % 200 === 0) await new Promise((z) => setTimeout(z));
    }
    return JSON.stringify(out);
  })()`));
  // (with --work, rays stopped in the part's walks, and resumed: w 4 or 5 in the first round)
  ok = r.looked > 200 && r.off === 0 && (work == null || (r.rounds >= 1 && r.stoppedFirst?.[2] > 0));
  console.log(`${ok ? "PASS" : "FAIL"}  material left as the part has it: ${r.off} of ${r.looked} samples off by more than 0.005 mm  (${JSON.stringify(r)})`);
  if (app.pageErrors().length) ok = console.log("FAIL  page errors", JSON.stringify(app.pageErrors()).slice(0, 600)) ?? false;
} catch (e) {
  console.log("FAIL ", e.message);
} finally {
  await app.close();
  process.exit(ok ? 0 : 1);
}
