// (probe, not committed) the first casts after Material left is turned on, Mar's impeller, a cold
// profile, in WARP (MARCAM_E2E_WARP=1: D3D11 on the CPU, no GPU): every draw of the exact programs
// timed with gl.finish() round it, its kind and budget kept; the longest printed.
//   MARCAM_E2E_WARP=1 node web/tests/p3_firstcast.mjs [--root <checkout>] [--secs 600]
import { existsSync } from "node:fs";
import { join, dirname } from "node:path";
import { fileURLToPath } from "node:url";
import { startApp, waitFor as waitFor5, sleep } from "./harness.mjs";
// (the harness caps a wait at 5 minutes; WARP is far slower: our own)
const waitFor = async (f, what, ms) => {
  const t = Date.now();
  for (;;) {
    if (await f().catch(() => false)) return true;
    if (Date.now() - t > ms) throw new Error(`gave up waiting for ${what}`);
    await sleep(1000);
  }
};

const argv = process.argv.slice(2);
const opt = (k, d) => (argv.includes(k) ? argv[argv.indexOf(k) + 1] : d);
const file = join(process.env.MARCAM_FIXTURES_LOCAL || join(dirname(fileURLToPath(import.meta.url)), "..", "..", "..", "fixtures-local"), "impeller-adaptive-finish.marcam");
if (!existsSync(file)) throw new Error("no impeller");
const app = await startApp({ root: opt("--root") });
const js = app.js, S = app.S;
try {
  await waitFor(() => js("!!window.__marcam?.state"), "the app", 60000);
  await js("(window.confirm = () => true, window.__marcam.exactOnSoftware = true, window.__marcam.noEarlyPrewarm = true, true)");
  // (the simulation on the CPU: its WebGPU path would run on the real GPU, WARP or not)
  await js("(() => { const e = document.getElementById('simGpu'); if (e && e.checked) { e.checked = false; e.dispatchEvent(new Event('change', { bubbles: true })); } return !document.getElementById('simGpu')?.checked; })()");
  const doc = await S("DOM.getDocument");
  const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
  await S("DOM.setFileInputFiles", { files: [file], nodeId });
  await waitFor(() => js("/impeller-adaptive-finish/.test(document.getElementById('job').value)"), "open", 60000);
  const planned = () => waitFor(() => js("document.body.dataset.state === 'done' && window.__marcam.planIdle()"), "planned", 900000);
  await planned();
  // (as usereye: the part centred on its axis, the adaptive finish on and selected)
  await js("(() => { document.querySelector('#tree .tree-setup.active [data-act=part]')?.click(); return true; })()");
  await sleep(800);
  await js("(() => { [...document.querySelectorAll('button[data-preset=axis]')].find((e) => /Center on axis/i.test(e.textContent || e.title || ''))?.click(); return true; })()");
  await sleep(3000);
  await planned();
  if (!(await js("document.querySelector('#tree .tree-op[data-op=op3] [data-act=enable]').checked"))) {
    await js("(() => { document.querySelector('#tree .tree-op[data-op=op3] [data-act=enable]').click(); return true; })()");
    await sleep(3000);
    await planned();
  }
  await js("(() => { document.querySelector('#tree .tree-op[data-op=op3] .tree-label')?.click(); return true; })()");
  await waitFor(() => js("(() => { const m = window.__marcam.machining.state; return !!m.exact && !m.busy; })()"), "the exact stock made", 1800000);
  await js("(() => { const v = window.__marcam.state.three, T = v.THREE; const c = v.groups.work.localToWorld(new T.Vector3(-5, 0, 0)); v.camera.position.copy(c).add(new T.Vector3(1, 0.3, 0.4).normalize().multiplyScalar(45)); v.controls.target.copy(c); v.controls.update(); window.__marcam.kickView?.(); return true; })()");
  await sleep(1500);
  // every exact draw timed (gl.finish before and after: WARP draws on the CPU, its time is the draw's)
  await js(`(() => { const v = window.__marcam.state.three, r = v.renderer, gl = r.getContext(); const g = (window.__fd = []); const o = r.render.bind(r); r.render = function (sc, cam) { const ex = window.__marcam.machining.state.exact; const kind = !ex ? null : sc === ex.scene ? 'cast' : sc === ex.holeScene ? 'holes' : null; if (!kind) return o(sc, cam); const px = new Float32Array(4); const sync = () => gl.readPixels(0, 0, 1, 1, gl.RGBA, gl.FLOAT, px); sync(); const t = performance.now(); o(sc, cam); sync(); const ms = performance.now() - t; const rt = r.getRenderTarget(); g.push({ kind, sub: kind === 'holes' ? (ex.drawKind ?? '?') + (ex.uniforms.exResume?.value ? '+resume' : '') : 'tile', work: ex.uniforms.exWorkMax.value, ms: Math.round(ms), sc: rt && rt.scissorTest ? [rt.scissor.x, rt.scissor.y, rt.scissor.z, rt.scissor.w] : null, at: Math.round(t) }); }; return true; })()`);
  await js("(() => { document.querySelector(\".view-toggles button[title^='Material left']\").click(); return true; })()");
  const secs = Number(opt("--secs", 600));
  await waitFor(() => js("!!window.__marcam.machining.state.exact?.complete"), "whole", secs * 1000).catch(() => console.log("(not whole in time)"));
  await js("(window.__fd0 = window.__fd.slice(), true)");
  // (the part's walk at each pixel shown, replayed in JS on the same hierarchy: its nodes and
  // triangles looked at, as exLeftAt's loop does them)
  try { console.log("walks:", await js(`(() => {
    const ex = window.__marcam.machining.state.exact, r = window.__marcam.state.three.renderer, gl = r.getContext();
    const rt = ex.rt, fb = r.properties.get(rt).__webglFramebuffer, w = rt.width, h = rt.height;
    gl.bindFramebuffer(gl.FRAMEBUFFER, fb); gl.readBuffer(gl.COLOR_ATTACHMENT1);
    const px = new Float32Array(w * h * 4); gl.readPixels(0, 0, w, h, gl.RGBA, gl.FLOAT, px);
    gl.readBuffer(gl.COLOR_ATTACHMENT0); gl.bindFramebuffer(gl.FRAMEBUFFER, null); r.setRenderTarget(null);
    const N = ex.partTextures[0].image.data, T = ex.partTextures[1].image.data, R = ex.uniforms.exLeftR.value, X = ex.uniforms.exPartX.value;
    const sub = (a, b) => [a[0] - b[0], a[1] - b[1], a[2] - b[2]], add = (a, b) => [a[0] + b[0], a[1] + b[1], a[2] + b[2]], mul = (a, k) => [a[0] * k, a[1] * k, a[2] * k], dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    // (Ericson's closest point on a triangle, as exClosestTri)
    const closest = (p, a, b, c) => {
      const ab = sub(b, a), ac = sub(c, a), ap = sub(p, a);
      const d1 = dot(ab, ap), d2 = dot(ac, ap); if (d1 <= 0 && d2 <= 0) return a;
      const bp = sub(p, b), d3 = dot(ab, bp), d4 = dot(ac, bp); if (d3 >= 0 && d4 <= d3) return b;
      const vc = d1 * d4 - d3 * d2; if (vc <= 0 && d1 >= 0 && d3 <= 0) return add(a, mul(ab, d1 / (d1 - d3)));
      const cp = sub(p, c), d5 = dot(ab, cp), d6 = dot(ac, cp); if (d6 >= 0 && d5 <= d6) return c;
      const vb = d5 * d2 - d1 * d6; if (vb <= 0 && d2 >= 0 && d6 <= 0) return add(a, mul(ac, d2 / (d2 - d6)));
      const va = d3 * d6 - d5 * d4; if (va <= 0 && d4 - d3 >= 0 && d5 - d6 >= 0) return add(b, mul(sub(c, b), (d4 - d3) / ((d4 - d3) + (d5 - d6))));
      const den = 1 / (va + vb + vc); return add(a, add(mul(ab, vb * den), mul(ac, vc * den)));
    };
    const nodes = [], tris = [], left = [];
    let shown = 0;
    for (let i = 0; i < w * h; i++) {
      const pw = px[4 * i + 3];
      if (!(pw >= 1 && pw < 3)) continue;
      shown++;
      const p = [px[4 * i], px[4 * i + 1], px[4 * i + 2]];
      if (p[0] < X.x - 0.25 || p[0] > X.y + 0.25) continue;
      let best = R, it = 0, nt = 0; const st = [0];
      while (st.length) {
        const ni = st.pop(); it++;
        const lo = [N[8 * ni], N[8 * ni + 1], N[8 * ni + 2]], first = N[8 * ni + 3], hi = [N[8 * ni + 4], N[8 * ni + 5], N[8 * ni + 6]], count = N[8 * ni + 7];
        let dd = 0; for (let k = 0; k < 3; k++) { const q = Math.min(Math.max(p[k], lo[k]), hi[k]); dd += (q - p[k]) ** 2; }
        if (Math.sqrt(dd) > best + 4e-6 + 2e-6 * best) continue;
        if (count === 0) { if (st.length < 46) st.push(first, first + 1); continue; }
        for (let k = 0; k < count && k < 4; k++) {
          nt++;
          const ti = first + k;
          const o = 12 * ti, A = [T[o], T[o + 1], T[o + 2]], B = [T[o + 4], T[o + 5], T[o + 6]], C = [T[o + 8], T[o + 9], T[o + 10]];
          const m = Math.hypot(...sub(p, closest(p, A, B, C)));
          best = Math.min(best, m);
        }
      }
      nodes.push(it); tris.push(nt); left.push((pw - (pw < 2 ? 1 : 2)) * 512);
    }
    const q = (a, f) => { const b = a.slice().sort((x, y) => x - y); return b[Math.min(b.length - 1, Math.floor(f * b.length))]; };
    const sum = (a) => a.reduce((x, y) => x + y, 0);
    return JSON.stringify({ w, h, shown, measured: nodes.length, partTris: ex.uniforms.exPartCount.value, nodesMean: Math.round(sum(nodes) / nodes.length), nodesP50: q(nodes, 0.5), nodesP99: q(nodes, 0.99), nodesMax: Math.max(...nodes), trisMean: Math.round(sum(tris) / tris.length), trisP99: q(tris, 0.99), trisMax: Math.max(...tris), totalNodes: sum(nodes), totalTris: sum(tris) });
  })()`)); } catch (e) { console.log("walks: error", e.message); }
  // (then the same view cast again with the part's walks left out, exPartCount 0: what they cost)
  const turn = async (deg) => js(`(() => { const v = window.__marcam.state.three; const c = v.controls; const o = v.camera.position.clone().sub(c.target); o.applyAxisAngle(new v.THREE.Vector3(0, 0, 1), ${deg} * Math.PI / 180); v.camera.position.copy(c.target).add(o); c.update(); window.__marcam.kickView?.(); return true; })()`);
  const recast = async (label, partOn) => {
    await js(`(() => { const ex = window.__marcam.machining.state.exact; if (ex.__pc == null) ex.__pc = ex.uniforms.exPartCount.value; ex.uniforms.exPartCount.value = ${partOn} ? ex.__pc : 0; return true; })()`);
    const n0 = await js("window.__fd.length");
    // (the view cast whole afresh, as exact_same's: nothing kept)
    await js("(() => { const e = window.__marcam.machining.state.exact; e.job = null; e.prev = null; e.prevExact = false; e.vals = null; e.complete = false; window.__marcam.kickView?.(); return true; })()");
    await sleep(500);
    await waitFor(() => js("!!window.__marcam.machining.state.exact?.complete"), "whole again", secs * 1000).catch(() => console.log("(not whole again)"));
    const dd = JSON.parse(await js(`JSON.stringify(window.__fd.slice(${n0}))`));
    const sum = (k) => dd.filter((x) => x.kind === k).reduce((a, x) => a + x.ms, 0);
    console.log(`recast ${label}:`, JSON.stringify({ draws: dd.length, castMs: sum("cast"), holesMs: sum("holes"), worst: dd.reduce((a, x) => Math.max(a, x.ms), 0) }));
  };
  if (!argv.includes("--no-ab")) try {
    await recast("part on", true);
    await recast("part off (its walks left out)", false);
    await recast("part on again", true);
  } catch (e) { console.log("recast: error", e.message); }
  const d = JSON.parse(await js("JSON.stringify(window.__fd0 || window.__fd)"));
  const by = {};
  for (const x of d) {
    const k = `${x.kind}:${x.sub}`;
    (by[k] ||= { n: 0, total: 0, max: 0, works: new Set() }).n++;
    by[k].total += x.ms;
    by[k].max = Math.max(by[k].max, x.ms);
    by[k].works.add(x.work);
  }
  for (const [k, v] of Object.entries(by)) console.log(k.padEnd(22), JSON.stringify({ n: v.n, total: v.total, max: v.max, works: [...v.works].slice(0, 8) }));
  console.log("longest:", JSON.stringify(d.sort((a, b) => b.ms - a.ms).slice(0, 12)));
  console.log("webgpu in the page:", await js("!!navigator.gpu"));
  console.log("renderer:", await js("(() => { const gl = window.__marcam.state.three.renderer.getContext(); return gl.getParameter(gl.getExtension('WEBGL_debug_renderer_info').UNMASKED_RENDERER_WEBGL); })()"));
} catch (e) {
  console.log("error", e.message, JSON.stringify(await js("({ state: document.body.dataset.state, summary: document.getElementById('summary')?.textContent?.slice(0, 300), sim: window.__marcam.machining?.state?.busy, ex: !!window.__marcam.machining?.state?.exact, skipped: window.__marcam.machining?.state?.exactSkipped })").catch(() => null)), app.pageErrors().join(' | ').slice(0, 1500));
} finally {
  await app.close();
  process.exit(0);
}
