// Per-pixel debug of the surface finish view: reads the shown cast's position/normal textures back,
// runs a JS port of exFinishAt over the view and explains the red (> 0.100 mm) pixels.
//   MARCAM_E2E_GPU=1 node web/tests/finish_debug.mjs <project.marcam> [--zoom 2.5,-12,0,0]
import { writeFileSync, mkdirSync } from "node:fs";
import { resolve, join, dirname } from "node:path";
import { fileURLToPath } from "node:url";
import { sleep, startApp, waitFor } from "./harness.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const out = join(here, "screenshots", "finish_perf");
mkdirSync(out, { recursive: true });
const file = process.argv[2];
const arg = (k, d) => (process.argv.includes(k) ? process.argv[process.argv.indexOf(k) + 1] : d);
const app = await startApp();
const { js, S } = app;
const press = async (sel) => { const p = await js(`(() => { const b = document.querySelector(${JSON.stringify(sel)}); const r = b.getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2]; })()`); for (const type of ["mouseMoved", "mousePressed", "mouseReleased"]) await S("Input.dispatchMouseEvent", { type, x: p[0], y: p[1], button: "left", clickCount: 1 }); };
try {
  await js("(() => { window.confirm = () => true; return true; })()");
  const doc = await S("DOM.getDocument");
  const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
  await S("DOM.setFileInputFiles", { files: [resolve(file)], nodeId });
  await sleep(3000);
  await waitFor(() => js("document.body.dataset.state === 'done' && !!window.__marcam.state.result && window.__marcam.planIdle?.() !== false"), "planned", 1500000);
  const zoom = arg("--zoom", null);
  if (zoom) {
    const [f, tx, ty, tz] = zoom.split(",").map(Number);
    await js(`(() => { const v = window.__marcam.state.three; const c = v.camera, t = v.controls.target; const d = c.position.clone().sub(t).multiplyScalar(1 / ${f}); t.add(new v.THREE.Vector3(${tx}, ${ty}, ${tz})); c.position.copy(t).add(d); v.controls.update(); window.__marcam.kickView?.(); return true; })()`);
  }
  for (let i = 0; i < 3 && (await js("window.__marcam.state.machining.view.paths")) !== "off"; i++) { await press(".view-toggles button[data-v=paths]"); await sleep(300); }
  if (!(await js("window.__marcam.state.machining.view.finish"))) await press(".view-toggles button[data-v=finish]");
  await waitFor(() => js("(() => { const m = window.__marcam.machining.state; return m.exact?.quadMat.uniforms.uFinish.value === 1 && !!m.exact.complete && m.exact.quad.visible; })()"), "the surface finish", 600000);
  await sleep(2000);
  const { data } = await S("Page.captureScreenshot", { format: "png" });
  writeFileSync(join(out, "debug_view.png"), Buffer.from(data, "base64"));
  // read the shown cast back and port the shader
  const rep = await js(`(() => {
    const m = window.__marcam.machining.state, ex = m.exact, v = window.__marcam.state.three, r = v.renderer, gl = r.getContext();
    const rt = ex.shownRt, W = rt.width, H = rt.height;
    const fb = r.properties.get(rt).__webglFramebuffer;
    const prev = gl.getParameter(gl.FRAMEBUFFER_BINDING);
    gl.bindFramebuffer(gl.FRAMEBUFFER, fb);
    const rd = (i) => { gl.readBuffer(gl.COLOR_ATTACHMENT0 + i); const b = new Float32Array(W * H * 4); gl.readPixels(0, 0, W, H, gl.RGBA, gl.FLOAT, b); return b; };
    const pos = rd(1), nrm = rd(2);
    gl.readBuffer(gl.COLOR_ATTACHMENT0);
    gl.bindFramebuffer(gl.FRAMEBUFFER, prev);
    // (what the read-back holds: a GL error, or all zero, says the read failed, not that nothing is measured)
    const glErr = gl.getError();
    let onPart = 0;
    for (let k = 3; k < pos.length; k += 4) if (pos[k] > 0.5 && pos[k] < 2.5) onPart++;
    // (the finish pass's own picture, read as it is: its point and scallop a pixel; the port below is
    // compared with it)
    const fin = ex.fin && ex.fin.cur >= 0 ? ex.fin.rts[ex.fin.cur] : null;
    let finPx = null;
    if (fin) { finPx = new Float32Array(W * H * 4); r.readRenderTargetPixels(fin, 0, 0, W, H, finPx); }
    const u = ex.quadMat.uniforms, fu = ex.finishPass.m.uniforms;
    const e = u.uMVP.value.elements;
    const R = fu.uFinR.value, N0 = fu.uFinN.value, UNC = fu.uFinUncut.value;
    const left = (w) => { const base = w < 1.125 ? 1 : w < 1.3125 ? 1.25 : w < 1.5 ? 1.375 : 2; return (w - base) * 512; };
    const scr = (x, y, z) => { const cx = e[0]*x+e[4]*y+e[8]*z+e[12], cy = e[1]*x+e[5]*y+e[9]*z+e[13], cw = e[3]*x+e[7]*y+e[11]*z+e[15]; return [(cx/cw*0.5+0.5)*W, (cy/cw*0.5+0.5)*H]; };
    const P = (x, y) => { const k = (y * W + x) * 4; return [pos[k], pos[k+1], pos[k+2], pos[k+3]]; };
    const Nn = (x, y) => { const k = (y * W + x) * 4; return [nrm[k], nrm[k+1], nrm[k+2]]; };
    // (the part's normal the cast packed in the normal texture's w: exact.js exPackN / exFinPartN)
    const PN = (x, y) => {
      const c = Math.floor(nrm[(y * W + x) * 4 + 3] / 16384);
      if (c < 0.5) return [0, 0, 0];
      const ex = Math.floor(c / 32) / 31 * 2 - 1, ey = (c % 32) / 31 * 2 - 1;
      let nx = ex, ny = ey; const nz = 1 - Math.abs(ex) - Math.abs(ey);
      if (nz < 0) { nx = (1 - Math.abs(ey)) * (ex >= 0 ? 1 : -1); ny = (1 - Math.abs(ex)) * (ey >= 0 ? 1 : -1); }
      const l = Math.hypot(nx, ny, nz); return [nx / l, ny / l, nz / l];
    };
    const dist = (a, b) => Math.hypot(a[0]-b[0], a[1]-b[1], a[2]-b[2]);
    // returns {h, why} for a pixel, keeping the lines when asked
    const at = (x, y, keep) => {
      const a = P(x, y);
      if (a[3] < 0.5 || a[3] > 2.5) return null;
      const d0 = left(a[3]);
      if (d0 >= 14.125) return null;
      const n0 = Nn(x, y), p0 = PN(x, y);
      const s0 = scr(a[0], a[1], a[2]);
      const rl = (dx, dy, dz) => { const s = scr(a[0]+dx, a[1]+dy, a[2]+dz); return Math.hypot(s[0]-s0[0], s[1]-s0[1]); };
      let rpx = Math.max(rl(R,0,0), rl(0,R,0), rl(0,0,R));
      rpx = Math.min(512, Math.max(1, rpx));
      const nS = Math.floor(Math.min(48, Math.max(N0, Math.ceil(rpx / 4))));
      const dot3 = (u, v) => u[0]*v[0] + u[1]*v[1] + u[2]*v[2];
      // (the nearest part another face than the stock's own: uncut from 0.1 mm left, else not measured)
      if (dot3(p0, n0) < 0.5) return d0 >= UNC ? { h: 1e3, d0, a } : null;
      const dc = Math.min(0.5, Math.max(-0.02, d0));
      let scallop = 0, base = 1e9, best = null;
      for (let k = 0; k < 4; k++) {
        const dir = [[1,0],[0,1],[0.70710678,0.70710678],[0.70710678,-0.70710678]][k];
        const ln = [], info = [];
        let edB = false, edA = false;
        let ci = 0;
        for (let j = -nS; j <= nS; j++) {
          if (j === 0) { ci = ln.length; ln.push(dc); info.push({ j, left: d0, centre: true }); continue; }
          const qx = x + Math.round(dir[0] * rpx * j / nS), qy = y + Math.round(dir[1] * rpx * j / nS);
          if (qx < 0 || qy < 0 || qx >= W || qy >= H) continue;
          const pn = P(qx, qy);
          if (pn[3] < 0.5 || pn[3] > 2.5 || dist(pn, a) > R) continue;
          const dn = left(pn[3]);
          if (dn >= 14.5) continue;
          // (another face's: the line ends there, the samples before it on this side dropped)
          const qp = PN(qx, qy);
          if (dot3(qp, qp) < 0.5) continue;
          if (dot3(qp, p0) < 0.5) {
            if (j < 0) { ln.length = 0; info.length = 0; edB = true; continue; }
            edA = true; break;
          }
          ln.push(dn >= 14.125 ? -0.02 : Math.min(0.5, Math.max(-0.02, dn)));
          info.push({ j, left: dn, d: +dist(pn, a).toFixed(3), z: +pn[2].toFixed(3) });
        }
        // (the hill the pixel stands on, as the shader's walk: see exact.js exFinishAt)
        const cnt = ln.length, TOL = 0.0002;
        const walk = (step) => {
          const v0 = ln[ci];
          let top = v0, low = v0, down = false, fst = 0, ref = v0, flat = 0;
          for (let i = ci + step; i >= 0 && i < cnt; i += step) {
            const v = ln[i];
            if (fst === 0 && Math.abs(v - v0) > TOL) fst = v < v0 ? -1 : 1;
            if (!down) {
              // (a rise after a flat run of five samples: a hill of its own, not this one's flank)
              if (v > ref + TOL) { if (flat >= 5) break; ref = v; flat = 0; }
              else if (v >= ref - TOL) flat++;
              else flat = 0;
              top = Math.max(top, v); low = v; down = v < top - TOL;
            }
            else if (v <= low + TOL) low = Math.min(low, v);
            else break;
          }
          return { top, low, fst };
        };
        const R_ = walk(1), L_ = walk(-1);
        const hl = L_.top - Math.max(ln[ci], L_.low), hr = R_.top - Math.max(ln[ci], R_.low);
        const hasL = ci > 0 && !edB, hasR = ci < cnt - 1 && !edA;
        const hill = L_.fst >= 0 && R_.fst >= 0 ? (hasL === hasR ? Math.min(hl, hr) : hasR ? hr : hl) : Math.max(L_.top, R_.top) - Math.max(L_.low, R_.low);
        const pr = Math.max(0, hill);
        if (pr > scallop) { scallop = pr; best = keep ? { k, i: ci, ci, cnt, floor: Math.max(L_.low, R_.low), ln: ln.map((v) => +v.toFixed(3)), info } : { k, i: ci, ci, cnt }; }
        base = Math.min(base, Math.max(Math.min(...ln.slice(0, ci + 1)), Math.min(...ln.slice(ci))));
      }
      return { h: base > UNC ? 1e3 : scallop, d0, rpx, nS, best, a };
    };
    const reds = [], hist = { n: 0, red: 0, uncut: 0 }, vs = { compared: 0, agree: 0, off: [] };
    const finHist = { n: 0, red: 0, uncut: 0 };
    const why = { centreIsPeak: 0, peakAtPlateau05: 0, peakOther: 0, floorNeg: 0, nS: {} };
    const x0 = Math.floor(W * 0.28), x1 = Math.floor(W * 0.9), y0 = Math.floor(H * 0.18), y1 = Math.floor(H * 0.92);
    for (let y = y0; y < y1; y += 3) for (let x = x0; x < x1; x += 3) {
      const r = at(x, y, false);
      if (finPx) {
        const h = finPx[(y * W + x) * 4 + 3];
        if (h >= 0) { finHist.n++; if (h >= 999) finHist.uncut++; else if (h > 0.1) finHist.red++; }
        // (the port against the pass, pixel for pixel, where both measured: within a micron)
        if (r && h >= 0) {
          vs.compared++;
          if (Math.abs(Math.min(r.h, 1e3) - Math.min(h, 1e3)) <= 0.001) vs.agree++;
          else if (vs.off.length < 12) vs.off.push([x, y, +r.h.toFixed(4), +h.toFixed(4)]);
        }
      }
      if (!r) continue;
      hist.n++;
      if (r.h >= 999) { hist.uncut++; continue; }
      if (r.h > 0.1) {
        hist.red++;
        reds.push([x, y]);
        if (r.best.i === r.best.ci) why.centreIsPeak++;
        why.nS[r.nS] = (why.nS[r.nS] || 0) + 1;
      }
    }
    // detail on a handful of red pixels spread across the set
    const detail = [];
    const pickN = Math.min(6, reds.length);
    for (let q = 0; q < pickN; q++) {
      const [x, y] = reds[Math.floor(((q + 0.5) * reds.length) / pickN)];
      const r = at(x, y, true);
      // the width of a screen pixel at this pixel, in mm, and the cast's own neighbours' left
      const near = [[-3,0],[3,0],[0,-3],[0,3]].map(([dx, dy]) => { const p = P(x+dx, y+dy); return p[3] > 0.5 && p[3] < 2.5 ? +left(p[3]).toFixed(3) : null; });
      detail.push({ x, y, h: +r.h.toFixed(3), d0: +r.d0.toFixed(3), rpx: +r.rpx.toFixed(1), nS: r.nS, world: r.a.slice(0, 3).map((v) => +v.toFixed(2)), near, best: r.best });
    }
    return { W, H, hist, finHist, vs, glErr, onPart, why, detail, redCount: reds.length, scale: ex.shownScale, viewport: [r.domElement.width, r.domElement.height] };
  })()`);
  writeFileSync(join(out, "debug_report.json"), JSON.stringify(rep, null, 1));
  console.log(JSON.stringify({ W: rep.W, H: rep.H, hist: rep.hist, finHist: rep.finHist, vs: rep.vs, glErr: rep.glErr, onPart: rep.onPart, why: rep.why, scale: rep.scale }));
  for (const d of rep.detail) console.log(JSON.stringify({ ...d, best: { ...d.best, info: undefined, ln: d.best.ln.join(" ") } }));
  for (const d of rep.detail.slice(0, 3)) console.log("INFO", d.x, d.y, JSON.stringify(d.best.info.map((s) => [s.j, +s.left.toFixed(3), s.d])));
} catch (e) {
  console.log("ERROR", e.stack || e.message);
}
await app.close();
process.exit(0);
