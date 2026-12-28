// usereye: material left and the impeller: rotary adaptive finish across its slider, the impeller's
// material left, setup order, tree rows, one clock, an overcut in fuchsia, its resolution slider, the
// surface finish view.
// Run by web/tests/usereye.mjs, in its order (after the views before it); the harness (the browser,
// check, shot, want, SECTION_S, the options) is ./common.mjs. The helpers it takes from the views
// before it come in `shared`.

import { existsSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { sleep, startApp, waitFor } from "../harness.mjs";
import { S, SLACK, VISIBLE, appUp, check, clean, click, drag, events, nextStep, png, read, shot, shots, softDrawn,
  testsDir, url, viewRect, want, where } from "./common.mjs";

export default async function (shared) {
  const { settled } = shared;
  // ---------------------------------------------------------------- rotary adaptive finish across its slider
  // (Mar: rotary adaptive finishing "is set too fine to plan" on the impeller towards Best finish;
  // and at 0.6 a link from row to row 0.04 mm into the hub) Mar's impeller project (a copy, where it
  // is beside the checkout), centred, its adaptive finish ticked and dragged along its slider, as a
  // person does: planned at every place, nothing in red, the gouge check clean
  // (one section a place on the slider, Mar 2026-12-07: the four in one took an hour, a shard's whole
  // run on the PC; apart they spread over the shards run at once)
  for (const place of [0, 0.4, 0.6, 1]) if (want(`rotary adaptive finish across its slider at ${place}`)) {
    const local = process.env.MARCAM_FIXTURES_LOCAL || join(testsDir, "..", "..", "..", "fixtures-local");
    const file = join(local, "impeller-adaptive-finish.marcam");
    if (!existsSync(file)) console.log("      (skipped: no impeller-adaptive-finish.marcam beside the checkout)");
    else {
      await S("Page.navigate", { url });
      await appUp();
      await sleep(1000);
      await read("(() => { window.confirm = () => true; return true; })()");
      {
        const doc = await S("DOM.getDocument");
        const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
        await S("DOM.setFileInputFiles", { files: [file], nodeId });
      }
      await waitFor(() => read("/impeller-adaptive-finish/.test(document.getElementById('job').value)"), "the project open", 60000).catch(() => {});
      const planned = async () => {
        await settled();
        await waitFor(() => read("document.body.dataset.state !== 'busy' && window.__marcam.planIdle() && [...document.querySelectorAll('#tree .tree-op')].every((e) => !e.querySelector('[data-act=enable]')?.checked || ['planned', 'error'].includes(e.querySelector('.op-state')?.dataset.state))"), "planned", 900000 * SLACK).catch(() => {});
        await settled();
      };
      await planned();
      // centred on the axis, its adaptive finish (op3) ticked and open
      await click("#tree .tree-setup.active [data-act=part]");
      await settled();
      await click("button[data-preset=axis]", "Center on axis");
      await planned();
      if (!(await read("document.querySelector('#tree .tree-op[data-op=op3] [data-act=enable]').checked"))) {
        await click("#tree .tree-op[data-op=op3] [data-act=enable]");
        await planned();
      }
      await click("#tree .tree-op[data-op=op3] .tree-label");
      await settled();
      const see = () => read("document.querySelector('#opForm [data-slider]')?.scrollIntoView({ block: 'center' }), true");
      const slider = () => read("(() => { const el = document.querySelector('#opForm [data-slider]'); const r = el?.getBoundingClientRect(); return el ? { value: +el.value, rect: [r.left, r.top, r.width, r.height] } : null; })()");
      const result = () =>
        read(`(() => { const e = document.getElementById('error'); const p = (window.__marcam.state.result?.programs || [])[0]; const op = JSON.parse(document.getElementById('job').value).setups[0].operations.find((o) => o.id === 'op3'); return { finish: op?.finish, error: e?.offsetParent ? e.textContent.slice(0, 200) : '', state: document.querySelector('#tree .tree-op[data-op=op3] .op-state')?.dataset.state || '', gouge: p?.gouge ? +p.gouge.max_depth.toFixed(4) : null, cuts: (p?.warnings || []).filter((w) => /^GOUGE: /.test(w)).length, lines: (p?.gcode || '').split(String.fromCharCode(10)).length, status: document.getElementById('status').textContent.slice(0, 90) }; })()`);
      const seen = [];
      for (const v of [place]) {
        await see();
        const f = await slider();
        if (!f) break;
        const at = (x) => [f.rect[0] + 8 + (f.rect[2] - 16) * x, f.rect[1] + f.rect[3] / 2];
        const [from, to] = [at(f.value), at(v)];
        await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: from[0], y: from[1] });
        await S("Input.dispatchMouseEvent", { type: "mousePressed", x: from[0], y: from[1], button: "left", clickCount: 1 });
        for (let i = 1; i <= 12; i++) {
          await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: from[0] + ((to[0] - from[0]) * i) / 12, y: to[1], button: "left", buttons: 1 });
          await sleep(90);
        }
        await S("Input.dispatchMouseEvent", { type: "mouseReleased", x: to[0], y: to[1], button: "left", clickCount: 1 });
        const t0 = Date.now();
        await sleep(1500);
        await planned();
        seen.push({ at: v, s: Math.round((Date.now() - t0) / 1000), ...(await result()) });
      }
      await shot(`impeller_adaptive_finish_slider_${place}`);
      check(`Mar's impeller, its rotary adaptive finish dragged along its slider (Best finish to Fastest) to ${place}: planned there, never "too fine to plan", nothing in red`,
        seen.length === 1 && seen.every((r) => r.state === "planned" && !r.error && Math.abs(r.finish - r.at) < 0.03), JSON.stringify(seen));
      check(`Mar's impeller, its rotary adaptive finish at ${place} on its slider: the gouge check within 0.02 mm (no link from row to row into the hub)`,
        seen.length === 1 && seen.every((r) => r.gouge !== null && r.gouge < 0.02 && r.cuts === 0), JSON.stringify(seen.map((r) => [r.at, r.gouge, r.cuts, r.lines, r.s])));
      await clean(`rotary adaptive finish across its slider at ${place}`);
    }
  }
  // ---------------------------------------------------------------- the impeller's material left turned on
  // (Mar: the page stopped for seconds as Material left was turned on: the GPU's driver compiled the sharp
  // picture's programs at their first draw) in a browser of its own, new (a browser keeps the driver's
  // compile, and the sections before have drawn the sharp picture), with the GPU only (MARCAM_E2E_GPU=1):
  // Mar's impeller centred, its adaptive finish ticked and selected, the toolpaths off, seen from the
  // front right, then Material left from its button: the page's timers, its frames and the GPU (a pixel
  // read back waits for all it has to do, as the screen does) never held up over 2 s
  if (want("the impeller's material left turned on")) {
    const local = process.env.MARCAM_FIXTURES_LOCAL || join(testsDir, "..", "..", "..", "fixtures-local");
    const file = join(local, "impeller-adaptive-finish.marcam");
    if (!existsSync(file)) console.log("      (skipped: no impeller-adaptive-finish.marcam beside the checkout)");
    else if (await softDrawn()) console.log("      (skipped: software GL; MARCAM_E2E_GPU=1 for it)");
    else {
      // (its profile kept for a second browser after it: a person's browser keeps the driver's compile)
      const kept = mkdtempSync(join(tmpdir(), "marcam-kept-"));
      const b2 = await startApp({ url, profile: kept });
      try {
        const r2 = (e) => b2.js(e);
        const S2 = b2.S;
        const at = async (css, text) => {
          const p = await r2(`(() => { for (const e of document.querySelectorAll(${JSON.stringify(css)})) { if (${text ? `!new RegExp(${JSON.stringify(text)}, 'i').test(e.textContent || e.title || '')` : "false"}) continue; const r = e.getBoundingClientRect(); if (r.width < 2) continue; e.scrollIntoView({ block: 'nearest' }); const q = e.getBoundingClientRect(); return [q.left + q.width / 2, q.top + q.height / 2]; } return null; })()`);
          if (!p) throw new Error(`nothing to click: ${css}`);
          await S2("Input.dispatchMouseEvent", { type: "mouseMoved", x: p[0], y: p[1] });
          await S2("Input.dispatchMouseEvent", { type: "mousePressed", x: p[0], y: p[1], button: "left", clickCount: 1 });
          await S2("Input.dispatchMouseEvent", { type: "mouseReleased", x: p[0], y: p[1], button: "left", clickCount: 1 });
          await sleep(800);
        };
        const planned2 = () => waitFor(() => r2("document.body.dataset.state === 'done' && window.__marcam.planIdle()"), "planned", 600000 * SLACK).catch(() => {});
        await r2("(() => { window.confirm = () => true; return true; })()");
        // (the GPU from the app up: the sharp picture's programs compiled by its driver as the project loads,
        // the 3D view not drawn meanwhile; the longest it was held)
        await r2("(() => { const g = (window.__loadGpu = { gpu: 0 }); const px = new Uint8Array(4); window.__loadGpuTimer = setInterval(() => { const gl = window.__marcam.state.three?.renderer?.getContext(); if (!gl) return; const t = performance.now(); gl.readPixels(0, 0, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, px); const d = performance.now() - t; if (d > 300) (g.spans ||= []).push([Math.round(t), Math.round(d)]); if (d > g.gpu) { g.gpu = d; g.at = Math.round(t); } }, 100); return true; })()");
        {
          const doc = await S2("DOM.getDocument");
          const { nodeId } = await S2("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
          await S2("DOM.setFileInputFiles", { files: [file], nodeId });
        }
        await waitFor(() => r2("/impeller-adaptive-finish/.test(document.getElementById('job').value)"), "the project open", 60000).catch(() => {});
        await planned2();
        await at("#tree .tree-setup.active [data-act=part]");
        await at("button[data-preset=axis]", "Center on axis");
        await sleep(3000);
        await planned2();
        if (!(await r2("document.querySelector('#tree .tree-op[data-op=op3] [data-act=enable]').checked"))) {
          await at("#tree .tree-op[data-op=op3] [data-act=enable]");
          await sleep(3000);
          await planned2();
        }
        await at("#tree .tree-op[data-op=op3] .tree-label");
        await r2("(document.activeElement?.blur?.(), true)");
        const box = await r2("(() => { const r = document.getElementById('view3d').getBoundingClientRect(); return [r.left, r.top, r.width, r.height]; })()");
        await S2("Input.dispatchMouseEvent", { type: "mouseMoved", x: box[0] + box[2] / 2, y: box[1] + box[3] / 2 });
        for (let i = 0; i < 2; i++) {
          await S2("Input.dispatchKeyEvent", { type: "keyDown", key: "t", code: "KeyT", text: "t" });
          await S2("Input.dispatchKeyEvent", { type: "keyUp", key: "t", code: "KeyT" });
          await sleep(300);
        }
        // (the camera where Mar's frames were taken: the impeller from the front right, 45 mm off)
        await r2("(() => { const v = window.__marcam.state.three, T = v.THREE; const c = v.groups.work.localToWorld(new T.Vector3(-5, 0, 0)); v.camera.position.copy(c).add(new T.Vector3(1, 0.3, 0.4).normalize().multiplyScalar(45)); v.controls.target.copy(c); v.controls.update(); v.controls.dispatchEvent({ type: 'change' }); return true; })()");
        await sleep(1500);
        const loadGpu = await r2("(clearInterval(window.__loadGpuTimer), window.__loadGpu.gpu)");
        check("Mar's impeller opened (a new browser): the GPU held up by the sharp picture's programs as it loads for under 6 s at a time (its driver's compile; it was 7.5 s, twice)",
          loadGpu < 6000, JSON.stringify({ gpuMs: Math.round(loadGpu), warm: await r2("window.__marcam.exactWarmLog || null"), build: await r2("window.__marcam.exactBuildLog || null"), worstAt: await r2("window.__loadGpu.at"), spans: await r2("window.__loadGpu.spans") }));
        await r2("(() => { const g = (window.__eyeGaps = { js: 0, raf: 0, gpu: 0 }); let j = performance.now(), r = j; setInterval(() => { const n = performance.now(); g.js = Math.max(g.js, n - j); j = n; }, 50); const f = (t) => { g.raf = Math.max(g.raf, t - r); r = t; requestAnimationFrame(f); }; requestAnimationFrame(f); const px = new Uint8Array(4); setInterval(() => { const gl = window.__marcam.state.three.renderer.getContext(); const t = performance.now(); gl.readPixels(0, 0, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, px); const d = performance.now() - t; if (d > 300) (g.spans ||= []).push([Math.round(t), Math.round(d)]); if (d > g.gpu) { g.gpu = d; g.at = Math.round(t); } }, 100); return true; })()");
        // (every draw of the sharp picture's own programs timed by the GPU's clock, one query each, the
        // view's own timer off meanwhile: one query of a kind at a time. A draw past the driver's 2 s resets
        // the GPU, and the PC bluescreened: each ray's work is bounded, exWorkMax)
        await r2(`(() => { const v = window.__marcam.state.three, r = v.renderer, gl = r.getContext(), X = gl.getExtension('EXT_disjoint_timer_query_webgl2'); const g = (window.__draws = { on: !!X, cast: 0, holes: 0, n: 0 }); if (!X) return false; const pend = [], o = r.render.bind(r); r.render = function (sc, cam) { const ex = window.__marcam.machining.state.exact; const kind = !ex ? null : sc === ex.scene ? 'cast' : sc === ex.holeScene ? 'holes' : null; if (!kind) return o(sc, cam); const rt = r.getRenderTarget(); const sub = (kind === 'holes' ? (ex.uniforms.exResume.value ? 'resume' : 'band') : 'tile') + ':' + (rt && rt.scissorTest ? rt.scissor.z * rt.scissor.w : -1) + 'px@' + Math.round(ex.uniforms.exWorkMax.value); ex.timer = null; const q = gl.createQuery(); gl.beginQuery(X.TIME_ELAPSED_EXT, q); o(sc, cam); gl.endQuery(X.TIME_ELAPSED_EXT); pend.push([q, kind, sub]); }; setInterval(() => { while (pend.length && gl.getQueryParameter(pend[0][0], gl.QUERY_RESULT_AVAILABLE)) { const [q, kind, sub] = pend.shift(); if (!gl.getParameter(X.GPU_DISJOINT_EXT)) { const ms = gl.getQueryParameter(q, gl.QUERY_RESULT) / 1e6; g[kind] = Math.max(g[kind], ms); g.n++; g.most = Math.max(g.most || 0, +sub.split(':')[1].split('px')[0]); if (ms > 100) (g.long ||= []).push([sub, Math.round(ms)]); } gl.deleteQuery(q); } }, 30); return true; })()`);
        await at(".view-toggles button[title^='Material left']");
        await sleep(3000);
        await waitFor(() => r2("!!window.__marcam.machining.state.exact?.complete"), "the sharp picture whole", 120000 * SLACK).catch(() => {});
        await sleep(5000);
        const { data } = await S2("Page.captureScreenshot", { format: "png" });
        writeFileSync(join(shots, `${String(nextStep()).padStart(2, "0")}_impeller_material_left_turned_on.png`), Buffer.from(data, "base64"));
        const gaps = JSON.parse(await r2("JSON.stringify(window.__eyeGaps)"));
        check("Mar's impeller, Material left turned on (a new browser): the page never stopped (its timers, its frames and the GPU none held up over 2 s) until its sharp picture was made",
          gaps.js < 2000 && gaps.raf < 2000 && gaps.gpu < 2000, JSON.stringify({ jsMs: Math.round(gaps.js), frameMs: Math.round(gaps.raf), gpuMs: Math.round(gaps.gpu), whole: await r2("!!window.__marcam.machining.state.exact?.complete") }));
        // (the simulation's line under the summary first: while it is pending, its numbers and
        // warnings come in above the view, which is made shorter by them, and a view of another size
        // is cast whole again, the turn timed with it; seen as 5.3 s turns, half the runs)
        await waitFor(() => r2("/Simulated stock:/.test(document.getElementById('summary').textContent)"), "the impeller's simulation", 300000 * SLACK).catch(() => {});
        await waitFor(() => r2("!!window.__marcam.machining.state.exact?.complete"), "the sharp picture whole", 120000 * SLACK).catch(() => {});
        // (Mar: slow to settle after the view is turned) the view turned with the mouse, a little and quickly,
        // then further and slowly: its sharp picture whole again within 2.5 s of the button let go, each
        // time (it was 5.3 and 5.8 s: a moving frame for where it came to rest, then the whole one)
        const settle = [];
        // (phase 3: MARCAM_P3_MOVEWORK=a,b,..: the slow turn again with each moving budget)
        const moveWorks = (process.env.MARCAM_P3_MOVEWORK || "").split(",").filter(Boolean).map(Number);
        // (the last turn, "stats", not timed: each moving frame's rays read back as it is shown, none
        // still stopped; the read back holds every frame)
        for (const [dx, dy, ms, mw] of [[-15, 0, 300], [-70, -15, 2000], ...moveWorks.map((w, i) => [i % 2 ? 70 : -70, i % 2 ? 15 : -15, 2000, w]), [70, 15, 2000, "stats"]]) {
          // (phase 3: a moving frame's rays held to this much work a draw, the stopped ones resumed before it is shown)
          if (mw === "stats") await r2("(delete window.__marcam.exactMoveWork, window.__marcam.exactResumeStats = true, window.__marcam.machining.state.exact && (window.__marcam.machining.state.exact.moveStopped = []), true)");
          else if (mw != null) await r2(`(window.__marcam.exactMoveWork = ${mw}, true)`);
          await waitFor(() => r2("!!window.__marcam.machining.state.exact?.complete"), "the sharp picture whole", 120000 * SLACK).catch(() => {});
          await sleep(1000);
          const [x0, y0] = [box[0] + box[2] / 2, box[1] + box[3] / 2];
          await S2("Input.dispatchMouseEvent", { type: "mouseMoved", x: x0, y: y0 });
          await S2("Input.dispatchMouseEvent", { type: "mousePressed", x: x0, y: y0, button: "left", clickCount: 1 });
          // (phase 3, measured: the frames while the view turns, their intervals)
          await r2("(() => { const g = (window.__orbit = { on: true, d: [] }); let l = performance.now(); const f = (t) => { if (!g.on) return; g.d.push(t - l); l = t; requestAnimationFrame(f); }; requestAnimationFrame(f); return true; })()");
          const n = Math.max(2, Math.round(ms / 16));
          for (let k = 1; k <= n; k++) {
            await S2("Input.dispatchMouseEvent", { type: "mouseMoved", x: x0 + (dx * k) / n, y: y0 + (dy * k) / n, button: "left", buttons: 1 });
            await sleep(ms / n);
            // (phase 3: the moving picture mid-turn, as it looks)
            if (mw != null && k === Math.round(n / 2)) {
              const { data: dm } = await S2("Page.captureScreenshot", { format: "png" });
              writeFileSync(join(shots, `p3_orbit_mid_${mw}.png`), Buffer.from(dm, "base64"));
            }
          }
          await S2("Input.dispatchMouseEvent", { type: "mouseReleased", x: x0 + dx, y: y0 + dy, button: "left", clickCount: 1 });
          {
            const fr = await r2("(() => { const g = window.__orbit; g.on = false; const d = g.d.slice(1).sort((a, b) => a - b); const q = (x) => d.length ? Math.round(d[Math.min(d.length - 1, Math.floor(x * d.length))]) : null; return { frames: d.length, p50: q(0.5), p95: q(0.95), worst: q(1), over50: d.filter((x) => x > 50).length, over100: d.filter((x) => x > 100).length }; })()");
            console.log(`      (phase 3, orbit ${dx},${dy} over ${ms} ms${mw != null ? `, moving rays held to ${mw}` : ""}: ${JSON.stringify(fr)})`);
          if (mw != null) console.log(`      (phase 3, moving frames: ${JSON.stringify(await r2("(() => { const e = window.__marcam.machining.state.exact; const o = { shows: e.shows - (window.__p3shows ?? 0), dropped: e.dropped, slowestMove: Math.round(e.slowestMove || 0), rounds: e.moveRounds?.slice(-12) }; e.moveRounds = []; e.slowestMove = 0; window.__p3shows = e.shows; return o; })()"))})`);
          }
          const t = Date.now();
          let off = false;
          while (Date.now() - t < 60000) {
            const whole = await r2("!!window.__marcam.machining.state.exact?.complete");
            if (!whole) off = true;
            else if (off || Date.now() - t > 400) break;
            await sleep(15);
          }
          if (mw !== "stats") settle.push({ ms: Date.now() - t, moved: off });
        }
        {
          const { data: d2 } = await S2("Page.captureScreenshot", { format: "png" });
          writeFileSync(join(shots, `${String(nextStep()).padStart(2, "0")}_impeller_material_left_turned.png`), Buffer.from(d2, "base64"));
        }
        {
          const st = JSON.parse(await r2("(() => { const o = window.__marcam.machining.state.exact?.moveStopped || []; delete window.__marcam.exactResumeStats; return JSON.stringify(o); })()"));
          check("Mar's impeller, Material left on, turned: its moving frames shown sharp, none with a ray still stopped (each frame's stopped rays resumed before it is shown)", st.length > 0 && st.every((n) => n === 0), JSON.stringify({ frames: st.length, stopped: st.filter((n) => n > 0).length }));
        }
        check("Mar's impeller, Material left on, the view turned with the mouse a little, then further: its sharp picture whole again within 2.5 s of letting go, each time (it was 5.3 and 5.8 s)",
          settle.every((x) => x.moved && x.ms < 2500), JSON.stringify(settle));
        // (the rays stopped at their budget, w 3 in the picture's points: shown as their nearest exact
        // neighbour; how many of the stock's pixels)
        const capped = JSON.parse(await r2(`(() => { const v = window.__marcam.state.three, r = v.renderer, e = window.__marcam.machining.state.exact, gl = r.getContext(); const rt = e.prev.rt, W = rt.width, H = rt.height; const pv = gl.getParameter(gl.READ_FRAMEBUFFER_BINDING); gl.bindFramebuffer(gl.READ_FRAMEBUFFER, r.properties.get(rt).__webglFramebuffer); gl.readBuffer(gl.COLOR_ATTACHMENT1); const px = new Float32Array(W * H * 4); gl.readPixels(0, 0, W, H, gl.RGBA, gl.FLOAT, px); gl.readBuffer(gl.COLOR_ATTACHMENT0); gl.bindFramebuffer(gl.READ_FRAMEBUFFER, pv); let hit = 0, cap = 0; for (let k = 3; k < px.length; k += 4) { if (px[k] > 2.75) cap++; else if (px[k] > 0.5) hit++; } return JSON.stringify({ stock: hit + cap, capped: cap, share: +((100 * cap) / Math.max(1, hit + cap)).toFixed(3) }); })()`));
        const draws = JSON.parse(await r2("JSON.stringify(window.__draws)"));
        // (the most a draw may take, measured, with room: at 20,000 a tile 0.18 s, a round of resumed
        // rays 0.4 s; at 80,000 0.46 s, 2% stopped. No ray left stopped once whole)
        const { WORK_MAX } = await import("../gpu/exact.js");
        const drawMax = WORK_MAX > 100000 ? 1000 : 750, shareMax = WORK_MAX > 100000 ? 0.5 : 3;
        check(`Mar's impeller, Material left on, turned on and turned: no draw of its sharp picture over ${drawMax / 1000} s on the GPU's clock, nor over a tile's pixels (one took 1.6 s, near the driver's 2 s reset; each ray's work bounded at ${WORK_MAX}); its rays stopped at their budget ${shareMax}% of the stock at most`,
          draws.on && draws.n > 20 && draws.cast < drawMax && draws.holes < drawMax && !(draws.most > 128 * 128) && capped.share <= shareMax, JSON.stringify({ castMs: Math.round(draws.cast), holesMs: Math.round(draws.holes), draws: draws.n, mostPixels: draws.most, budget: WORK_MAX, ...capped, long: (draws.long || []).sort((a, b) => b[1] - a[1]).slice(0, 12) }));
        // (phase 3, measured: the longest frame and the time to whole after Material left off and on
        // again, and after the playhead moved; printed, not checked)
        {
          const gap = (what) => r2(`await (async () => { const g = { d: [] }; let l = performance.now(), on = true; const f = (t) => { if (!on) return; g.d.push(t - l); l = t; requestAnimationFrame(f); }; requestAnimationFrame(f); const t0 = performance.now(); ${what}; await new Promise((r) => setTimeout(r, 400)); for (let i = 0; i < 600 && !window.__marcam.machining.state.exact?.complete; i++) await new Promise((r) => setTimeout(r, 50)); const whole = Math.round(performance.now() - t0); on = false; const d = g.d.slice(1); return { whole, worst: Math.round(Math.max(0, ...d)), over100: d.filter((x) => x > 100).length, frames: d.length }; })()`);
          const off = await gap("document.querySelector(\".view-toggles button[title^='Material left']\").click()");
          await sleep(1500);
          const on = await gap("document.querySelector(\".view-toggles button[title^='Material left']\").click()");
          await sleep(1500);
          const scrub = await gap("(() => { const s = document.getElementById('simScrub'); s.value = String(Math.round(+s.max * 0.6)); s.dispatchEvent(new Event('input', { bubbles: true })); s.dispatchEvent(new Event('change', { bubbles: true })); })()");
          await sleep(1500);
          const back = await gap("(() => { const s = document.getElementById('simScrub'); s.value = s.max; s.dispatchEvent(new Event('input', { bubbles: true })); s.dispatchEvent(new Event('change', { bubbles: true })); })()");
          console.log(`      (phase 3, pauses: ${JSON.stringify({ leftOff: off, leftOn: on, scrubMid: scrub, scrubEnd: back })})`);
        }
      } catch (e) {
        check("Mar's impeller, Material left turned on (a new browser): driven to the end", false, e.message);
      } finally {
        await b2.close();
      }
      // (the impeller opened again in the same browser profile, as a person's browser opens it the next
      // time: the sharp picture's programs kept by the browser, the GPU never held up over 0.5 s from the
      // project opened until its sharp picture is whole. The first load per version of the shader is the
      // one above, the worst case)
      const b3 = await startApp({ url, profile: kept });
      try {
        const r3 = (e) => b3.js(e);
        await r3("(() => { window.confirm = () => true; return true; })()");
        await r3("(() => { const g = (window.__loadGpu = { gpu: 0 }); const px = new Uint8Array(4); window.__loadGpuTimer = setInterval(() => { const gl = window.__marcam.state.three?.renderer?.getContext(); if (!gl) return; const t = performance.now(); gl.readPixels(0, 0, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, px); const d = performance.now() - t; if (d > g.gpu) { g.gpu = d; g.at = Math.round(t); } }, 100); return true; })()");
        {
          const doc = await b3.S("DOM.getDocument");
          const { nodeId } = await b3.S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
          await b3.S("DOM.setFileInputFiles", { files: [file], nodeId });
        }
        await waitFor(() => r3("/impeller-adaptive-finish/.test(document.getElementById('job').value)"), "the project open", 60000).catch(() => {});
        await waitFor(() => r3("document.body.dataset.state === 'done' && window.__marcam.planIdle()"), "planned", 600000 * SLACK).catch(() => {});
        // (as above: its adaptive finish selected, the simulation done)
        await r3("(() => { const e = document.querySelector('#tree .tree-op[data-op=op3] .tree-label'); e?.click(); return !!e; })()");
        await waitFor(() => r3("/Simulated stock:/.test(document.getElementById('summary').textContent)"), "the impeller's simulation", 300000 * SLACK).catch(() => {});
        // (Material left as the profile kept it: turned on unless it is on already)
        const p = await r3("(() => { const e = document.querySelector(\".view-toggles button[title^='Material left']\"); if (!e) return null; const r = e.getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2]; })()");
        const wasOn = await r3("!!window.__marcam.state.machining.view?.left");
        if (p && !wasOn) {
          await b3.S("Input.dispatchMouseEvent", { type: "mouseMoved", x: p[0], y: p[1] });
          await b3.S("Input.dispatchMouseEvent", { type: "mousePressed", x: p[0], y: p[1], button: "left", clickCount: 1 });
          await b3.S("Input.dispatchMouseEvent", { type: "mouseReleased", x: p[0], y: p[1], button: "left", clickCount: 1 });
        }
        await waitFor(() => r3("!!window.__marcam.machining.state.exact?.complete"), "the sharp picture whole", 120000 * SLACK).catch(() => {});
        await sleep(1500);
        const again0 = await r3("(clearInterval(window.__loadGpuTimer), { gpuMs: Math.round(window.__loadGpu.gpu), whole: !!window.__marcam.machining.state.exact?.complete, left: !!window.__marcam.state.machining.view?.left, exact: !!window.__marcam.machining.state.exact, skipped: window.__marcam.machining.state.exactSkipped || null, warm: window.__marcam.exactWarmLog || null })");
        const again = { ...again0, wasOn };
        check("Mar's impeller opened again in the same browser profile (as a person's browser keeps the driver's compile): the GPU never held up over 0.5 s until its sharp picture was whole", !!p && again.whole && again.gpuMs < 500, JSON.stringify(again));
      } catch (e) {
        const again = { ...again0, wasOn };
        check("Mar's impeller opened again in the same browser profile: driven to the end", false, e.message);
      } finally {
        await b3.close();
        try { rmSync(kept, { recursive: true, force: true }); } catch {}
      }
    }
  }
  // ---------------------------------------------------------------- the impeller's material left
  // (Mar's impeller, #10: the simulated stock said "deepest gouge 0.000 mm" at Coarse, then 0.673 mm
  // at the chosen grid, the gouge check 0.0045 mm) Mar's impeller project (a copy, where it is beside the
  // checkout), as saved (its operations ticked as Mar has them), Material left turned on with its key: the
  // simulation's deepest gouge at the chosen grid within 0.02 mm, as the gouge check's
  if (want("the impeller's material left")) {
    const local = process.env.MARCAM_FIXTURES_LOCAL || join(testsDir, "..", "..", "..", "fixtures-local");
    const file = join(local, "impeller-adaptive-finish.marcam");
    if (!existsSync(file)) console.log("      (skipped: no impeller-adaptive-finish.marcam beside the checkout)");
    else {
      await S("Page.navigate", { url });
      await appUp();
      await sleep(1000);
      await read("(() => { window.confirm = () => true; return true; })()");
      {
        const doc = await S("DOM.getDocument");
        const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
        await S("DOM.setFileInputFiles", { files: [file], nodeId });
      }
      await waitFor(() => read("/impeller-adaptive-finish/.test(document.getElementById('job').value)"), "the project open", 60000).catch(() => {});
      const planned = async () => {
        await settled();
        await waitFor(() => read("document.body.dataset.state === 'done' && window.__marcam.planIdle()"), "planned", 600000 * SLACK).catch(() => {});
        await settled();
      };
      await planned();
      console.log("      (planned:", await read("document.getElementById('status').textContent.slice(0, 90)"), ")");
      // Material left with its key, the pointer over the view
      const [vx, vy, vw, vh] = await viewRect();
      await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: vx + vw / 2, y: vy + vh / 2 });
      await sleep(300);
      await S("Input.dispatchKeyEvent", { type: "keyDown", key: "m", code: "KeyM", text: "m" });
      await S("Input.dispatchKeyEvent", { type: "keyUp", key: "m", code: "KeyM" });
      // the lines as they read once the simulation at the chosen grid is in (its progress gone)
      const lines = () => read("JSON.stringify([...document.querySelectorAll('#summary .small')].map((e) => e.textContent).filter((t) => /Simulated stock|Gouge check/.test(t)))").then(JSON.parse);
      const grid = () => read("window.__marcam.state.sim?.grid?.dx || 0");
      const t0 = Date.now();
      let seen = [];
      for (;;) {
        seen = await lines();
        const g = await grid();
        if ((g && g <= 0.1 && seen.some((t) => /deepest gouge/.test(t)) && !/simulating|%/i.test(seen.join(" "))) || Date.now() - t0 > 300000 * SLACK) break;
        await sleep(1000);
      }
      console.log("      (the simulation in after", Math.round((Date.now() - t0) / 1000), "s)");
      await sleep(3000);
      seen = await lines();
      await shot("impeller_material_left");
      const num = (re) => { const m = seen.join(" ").match(re); return m ? +m[1] : null; };
      const sim = num(/deepest gouge ([0-9.]+) mm/), chk = num(/deepest ([0-9.]+) mm into the part/);
      check("Mar's impeller, Material left on: the simulated stock's deepest gouge at the chosen grid (Normal) within 0.02 mm, as the gouge check's (no gouge read under the blades leaning over the hub)",
        sim !== null && chk !== null && sim <= 0.02 && chk <= 0.02, JSON.stringify({ grid: await grid(), seen, s: Math.round((Date.now() - t0) / 1000) }));
      // (Mar: "any places where it over cuts ... fuchsia") no overcut to show: no fuchsia on the stock once
      // its sharp picture is whole (with the GPU; else the simulation's surface, as it is drawn)
      {
        // (the toolpaths off for it, as they lie over the stock; on again after)
        const pathsWas = await read("window.__marcam.machining.state.view.paths");
        for (let i = 0; i < 3 && (await read("window.__marcam.machining.state.view.paths")) !== "off"; i++) {
          const pb = await where(".view-toggles button[data-v=paths]");
          if (pb) await drag(pb, pb, 1);
          await sleep(300);
        }
        await waitFor(() => read("(() => { const m = window.__marcam.machining.state; return !m.exact || (!!m.exact.complete && m.exact.quad.visible); })()"), "material left whole", 60000 * SLACK).catch(() => {});
        await sleep(500);
        const img = await shot("impeller_overcut_none");
        // (the colour bar's Overcut swatch, over the view, left out)
        const bar = await read("(() => { const e = document.getElementById('leftBar'); const r = e && e.getBoundingClientRect(); return r && r.width ? [r.left - 2, r.top - 2, r.right + 2, r.bottom + 2] : [0, 0, 0, 0]; })()");
        let n = 0, sx = 0, sy = 0;
        for (let y = vy; y < vy + vh; y++)
          for (let x = vx; x < vx + vw; x++) {
            const [r, g, b] = img.at(x, y);
            if (x >= bar[0] && x < bar[2] && y >= bar[1] && y < bar[3]) continue;
            if (r > 120 && b > 120 && g < 0.35 * Math.min(r, b)) { n++; sx += x; sy += y; }
          }
        check("Mar's impeller, Material left on: no fuchsia (no overcut past 0.02 mm, as its deepest gouge says)", n < 20 || (sim ?? 0) > 0.02, JSON.stringify({ fuchsia: n, at: n ? [Math.round(sx / n), Math.round(sy / n)] : null, sim, chk }));
        for (let i = 0; i < 3 && (await read("window.__marcam.machining.state.view.paths")) !== pathsWas; i++) {
          const pb = await where(".view-toggles button[data-v=paths]");
          if (pb) await drag(pb, pb, 1);
          await sleep(300);
        }
      }
      // (Mar: "a lot of visual glitching ... while turning that view on and moving it"; 2026-12-05: "Never
      // paint picks in Material left") centred, its adaptive finish ticked and selected (its picked face
      // is the blades and hub), seen from the view cube's front-right edge, zoomed in with the wheel: with
      // Material left on its picks not drawn, at rest and held mid-drag; with it off, drawn
      await click("#tree .tree-setup.active [data-act=part]");
      await settled();
      await click("button[data-preset=axis]", "Center on axis");
      await planned();
      if (!(await read("document.querySelector('#tree .tree-op[data-op=op3] [data-act=enable]').checked"))) {
        await click("#tree .tree-op[data-op=op3] [data-act=enable]");
        await planned();
      }
      const select = async () => {
        for (let i = 0; i < 3 && !(await read("!!document.querySelector('#tree .tree-op.sel[data-op=op3]')")); i++) {
          await click("#tree .tree-op[data-op=op3] .tree-label");
          await settled();
        }
        await read("(document.activeElement?.blur?.(), true)");
      };
      await select();
      const vr2 = await viewRect();
      const mid = () => S("Input.dispatchMouseEvent", { type: "mouseMoved", x: vr2[0] + vr2[2] / 2, y: vr2[1] + vr2[3] / 2 });
      const away = () => S("Input.dispatchMouseEvent", { type: "mouseMoved", x: vr2[0] + 5, y: vr2[1] + vr2[3] - 5 });
      const key = async (k, code = `Key${k.toUpperCase()}`) => {
        await S("Input.dispatchKeyEvent", { type: "keyDown", key: k, code, text: k.length === 1 ? k : undefined });
        await S("Input.dispatchKeyEvent", { type: "keyUp", key: k, code });
        await sleep(300);
      };
      const pointClick = async ([x, y]) => {
        await S("Input.dispatchMouseEvent", { type: "mouseMoved", x, y });
        await S("Input.dispatchMouseEvent", { type: "mousePressed", x, y, button: "left", clickCount: 1 });
        await S("Input.dispatchMouseEvent", { type: "mouseReleased", x, y, button: "left", clickCount: 1 });
        await sleep(800);
      };
      // the toolpaths off (T: all, up to the playhead, off); the cube's front-right edge; the wheel in
      await mid();
      await key("t");
      await key("t");
      await pointClick(JSON.parse(await read("JSON.stringify(window.__marcam.viewCube.screenOf('right'))")));
      const [ix, iy] = JSON.parse(await read(`(() => { const v = window.__marcam.state.three, T = v.THREE; const p = v.groups.work.localToWorld(new T.Vector3(-5, 0, 0)).project(v.camera); const c = v.renderer.domElement.getBoundingClientRect(); return JSON.stringify([c.left + (p.x + 1) / 2 * c.width, c.top + (1 - p.y) / 2 * c.height]); })()`));
      for (let i = 0; i < 3; i++) {
        await S("Input.dispatchMouseEvent", { type: "mouseWheel", x: ix, y: iy, deltaX: 0, deltaY: -120 });
        await sleep(200);
      }
      await away();
      // (still: two pictures 1.5 s apart the same)
      const grab = async () => png(Buffer.from((await S("Page.captureScreenshot", { format: "png" })).data, "base64"));
      const whole = async () => {
        let a = await grab();
        for (let i = 0; i < 30; i++) {
          await sleep(1500);
          const b = await grab();
          const d = diff(a, b);
          a = b;
          if (d < 0.2) break;
        }
      };
      const diff = (p, q) => {
        let d = 0, n = 0;
        for (let y = vr2[1] + 40; y < vr2[1] + vr2[3] - 10; y += 2)
          for (let x = vr2[0] + 10; x < vr2[0] + vr2[2] - 110; x += 2) {
            const a = p.at(x, y), b = q.at(x, y);
            d += Math.abs(a[0] - b[0]) + Math.abs(a[1] - b[1]) + Math.abs(a[2] - b[2]);
            n += 3;
          }
        return d / n;
      };
      // (the stock simulated to the end of the selected operation, then the picture still)
      const simmed = () => waitFor(() => read("/Simulated stock: material left max [0-9]/.test(document.body.innerText)"), "the stock simulated", 300000 * SLACK).catch(() => {});
      const picks = () => read("(() => { let s = null; window.__marcam.state.three.scene.traverse((o) => { if (o.userData?.pick) s = o.visible; }); return s; })()");
      // (a click in the view, the cube's too, lets the operation go: selected again)
      await select();
      await away();
      await simmed();
      await whole();
      const rest = await picks();
      await shot("impeller_left_op3_rest");
      // held mid-drag
      const [hx, hy] = [vr2[0] + vr2[2] / 2, vr2[1] + vr2[3] / 2 + 100];
      await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: hx, y: hy });
      await S("Input.dispatchMouseEvent", { type: "mousePressed", x: hx, y: hy, button: "left", clickCount: 1 });
      for (let i = 1; i <= 5; i++) {
        await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: hx + 4 * i, y: hy, button: "left", buttons: 1 });
        await sleep(16);
      }
      await sleep(80);
      const held = await picks();
      await shot("impeller_left_op3_held");
      await S("Input.dispatchMouseEvent", { type: "mouseReleased", x: hx + 20, y: hy, button: "left", clickCount: 1 });
      // Material left off: the picks shown
      await mid();
      await read("(document.activeElement?.blur?.(), true)");
      await key("m");
      await select();
      await away();
      await whole();
      const off = await picks();
      await shot("impeller_off_op3");
      check("Mar's impeller, its adaptive finish selected: with Material left on its picked faces are not painted over the stock (at rest and held mid-drag), with it off they are shown",
        rest === false && held === false && off === true, JSON.stringify({ rest, held, off, selected: await read("document.querySelector('#tree .tree-op.sel')?.dataset.op || null") }));
      await clean("the impeller's material left");
    }
  }
  // ---------------------------------------------------------------- setup order: drag a setup's line
  // (Mar: drag and drop to reorder the setups) the plate with three setups, 2 continuing from 1, 3
  // independent: 3's line pressed and dragged with the real mouse onto 2's upper half; the drop
  // line, then the order in the tree and the project; 2 keeps carrying from 1; Undo; then 2
  // dragged above 1 (it carries from it): nothing moves, and the screen says so
  if (want("setup order: drag a setup's line")) {
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; const s = document.getElementById('example'); s.value = 'plate'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#loadExample");
    await settled();
    for (const own of [false, true]) {
      if (own) await read("(() => { const e = document.getElementById('treeAddFrom'); e.value = 'own'; e.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
      // (added at once, no dialog)
      const had = await read("document.querySelectorAll('#tree .tree-setup').length");
      await click("#treeAddSetup");
      await waitFor(() => read(`document.querySelectorAll('#tree .tree-setup').length > ${had}`), "the setup added", 120000 * SLACK);
      await settled();
    }
    const order = () => read("[...document.querySelectorAll('#tree .tree-setup')].map((e) => e.dataset.setup)");
    const job = () => read("JSON.parse(document.getElementById('job').value).setups.map((s) => ({ id: s.id, ops: s.operations.length, shape: s.stock?.shape, from: s.stock?.from || null }))");
    const ids = await order();
    const start = await job();
    // the middle of a setup's line, in its empty part (right of its words), as the mouse goes
    const lineAt = (id, frac) => read(`(() => { const h = document.querySelector('#tree .tree-setup[data-setup="${id}"] > .tree-setuphead'); h.scrollIntoView({ block: 'nearest' }); const r = h.getBoundingClientRect(); let right = r.right - 6; for (const b of h.querySelectorAll('button')) { const q = b.getBoundingClientRect(); if (q.width && q.left > r.left + r.width / 2) right = Math.min(right, q.left - 6); } let words = r.left; for (const e of h.querySelectorAll('.tree-label, .muted')) for (const rr of e.getClientRects()) words = Math.max(words, rr.right); return [Math.round((words + right) / 2), Math.round(r.top + r.height * ${frac})]; })()`);
    // a drag as the mouse does it: the press, moves, the drop; the browser's own drag (intercepted
    // by the test browser, as a headless one has no window to drag in) goes on over the drop line
    const dragLine = async (from, to) => {
      const t0 = events.length;
      await S("Input.setInterceptDrags", { enabled: true });
      await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: from[0], y: from[1] });
      await sleep(50);
      await S("Input.dispatchMouseEvent", { type: "mousePressed", x: from[0], y: from[1], button: "left", buttons: 1, clickCount: 1 });
      let data = null;
      for (let i = 1; i <= 8 && !data; i++) {
        await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: from[0] + i * 3, y: from[1] + i * 3, button: "left", buttons: 1 });
        await sleep(40);
        data = events.slice(t0).find((e) => e.method === "Input.dragIntercepted")?.params.data || null;
      }
      if (!data) { await S("Input.dispatchMouseEvent", { type: "mouseReleased", x: from[0], y: from[1], button: "left", clickCount: 1 }); await S("Input.setInterceptDrags", { enabled: false }); return { started: false }; }
      const at = (i) => [from[0] + ((to[0] - from[0]) * i) / 10, from[1] + ((to[1] - from[1]) * i) / 10];
      await S("Input.dispatchDragEvent", { type: "dragEnter", x: at(1)[0], y: at(1)[1], data });
      for (let i = 2; i <= 10; i++) await S("Input.dispatchDragEvent", { type: "dragOver", x: at(i)[0], y: at(i)[1], data });
      const line = await read("[...document.querySelectorAll('#tree .tree-setup.setup-drop-before, #tree .tree-setup.setup-drop-after')].map((e) => e.dataset.setup + ':' + (e.classList.contains('setup-drop-before') ? 'before' : 'after'))");
      await shot("setup_drag_line");
      await S("Input.dispatchDragEvent", { type: "drop", x: to[0], y: to[1], data });
      await S("Input.dispatchMouseEvent", { type: "mouseReleased", x: to[0], y: to[1], button: "left", clickCount: 1 });
      await S("Input.setInterceptDrags", { enabled: false });
      return { started: true, line };
    };
    check("setup order: three setups to work with, the second continuing from the first, the third independent", ids.length === 3 && start[1].shape === "from_previous" && !start[1].from && start[2].shape !== "from_previous", JSON.stringify(start));
    const d1 = await dragLine(await lineAt(ids[2], 0.5), await lineAt(ids[1], 0.25));
    await settled();
    const moved = await order();
    const after1 = await job();
    check("setup order: 3's line dragged with the mouse onto the upper half of 2's: the drop line above 2, then 1, 3, 2 in the tree and in the project, each with its operations and stock, 2 still continuing from 1",
      d1.started && d1.line.join() === ids[1] + ":before" && moved.join() === [ids[0], ids[2], ids[1]].join() && after1.map((x) => x.id).join() === moved.join() && after1.every((x) => x.ops === start.find((y) => y.id === x.id).ops && x.shape === start.find((y) => y.id === x.id).shape) && after1[2].shape === "from_previous" && (after1[2].from === ids[0]), JSON.stringify({ d1, moved, after1 }));
    await shot("setup_order_moved");
    // Undo (the Edit menu's, as a person reaches it)
    await read("document.getElementById('menuUndo').click(); true");
    await settled();
    const undone = await order();
    check("setup order: Undo puts the setups back as they were", undone.join() === ids.join() && JSON.stringify(await job()) === JSON.stringify(start), JSON.stringify({ undone }));
    // 2 carries from 1: dragged above it, nothing moves
    const d2 = await dragLine(await lineAt(ids[1], 0.5), await lineAt(ids[0], 0.25));
    await settled();
    const kept = await order();
    const said = await read("document.getElementById('status')?.textContent || ''");
    check("setup order: 2 (continuing from 1) dragged above 1: nothing moves, and the screen says why", d2.started && kept.join() === ids.join() && /Not moved/.test(said), JSON.stringify({ d2, kept, said }));
    await clean("setup order");
  }
  // ---------------------------------------------------------------- tree rows: the whole row
  // (Mar: "the setup line is hard to click on. you have to click on the bold word only. this
  // is different than the other lines in the tree where you can click anywhere on the row")
  // the plate: an operation selected, then each row clicked in its empty right-hand part (not
  // on its words): what it is for shown
  if (want("tree rows: the whole row")) {
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; const s = document.getElementById('example'); s.value = 'plate'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#loadExample");
    await settled();
    // a point of the row right of its words (and left of its buttons), and what is there
    const emptyOf = (css) => read(`(() => { const row = document.querySelector(${JSON.stringify(css)}); if (!row) return null; row.scrollIntoView({ block: 'nearest' }); const r = row.getBoundingClientRect(); let right = r.right - 6; for (const b of row.querySelectorAll('button')) { const q = b.getBoundingClientRect(); if (q.width && q.left > r.left + r.width / 2) right = Math.min(right, q.left - 6); } let words = r.left; for (const e of row.querySelectorAll('.tree-label, .muted')) { const q = e.getBoundingClientRect(); for (const rr of e.getClientRects()) if (Math.abs(rr.top + rr.height / 2 - (r.top + r.height / 2)) < r.height / 2) words = Math.max(words, rr.right); } const x = Math.round((words + right) / 2), y = Math.round(r.top + r.height / 2); const hit = document.elementFromPoint(x, y); const lab = row.querySelector('.tree-label'); const lr = lab?.getBoundingClientRect(); return { at: [x, y], room: Math.round(right - words), fills: !!lr && lr.width >= r.width - 30, hit: hit ? hit.className || hit.tagName : null, onWords: !!hit?.closest('.tree-label') && hit.closest('.tree-label') !== hit.closest('.tree-op .tree-label') }; })()`);
    const rows = [
      ["the setup's line", ".tree-setup.active > .tree-setuphead", "!!document.querySelector('#setupDialog.embedded') && document.querySelector('#setupDialog.embedded').getBoundingClientRect().height > 0"],
      ["Stock", ".tree-stock[data-node=stock]", "!!document.getElementById('stockPane')?.getBoundingClientRect().height"],
      ["Part", ".tree-stock[data-node=part]", "!!document.getElementById('partPane')?.getBoundingClientRect().height"],
      ["Fixture", ".tree-stock[data-node=fixture]", "!!document.getElementById('fixturePane')?.getBoundingClientRect().height"],
      ["a tool", ".tree-tool", "!!document.querySelector('.tool-details')?.getBoundingClientRect().height"],
      ["the Tool library", ".tree-lib > .tree-setuphead", "!!document.querySelector('.tree-lib.sel')"],
    ];
    for (const [what, css, shown] of rows) {
      // (an operation selected first: its form shown, not this row's details)
      await click(".tree-op .tree-label");
      await settled();
      const before = await read(shown);
      const e = await emptyOf(css);
      if (!e) {
        check(`tree rows: ${what} clicked right of its words: its details shown`, false, `no ${css}`);
        continue;
      }
      // (a row whose words fill it, its label's and the grey note beside it, as the Tool
      // library's may on a wider font: no room right of them; clicked on its grey note instead,
      // never on its bold label: Mar's complaint was a row only its label selected)
      const note = e.room > 20 || e.fills ? null : await read(`(() => { const row = document.querySelector(${JSON.stringify(css)}); const m = [...row.querySelectorAll('.muted')].find((x) => x.getBoundingClientRect().width > 4 && !x.closest('.tree-label, button')); if (!m) return null; const r = m.getBoundingClientRect(); const x = Math.round(r.left + r.width / 2), y = Math.round(r.top + r.height / 2); const hit = document.elementFromPoint(x, y); return { at: [x, y], text: m.textContent.trim().slice(0, 40), onLabel: !!hit?.closest('.tree-label') }; })()`);
      const at = note ? note.at : e.at;
      await drag(at, at, 1);
      await settled();
      const after = await read(shown);
      // (a row whose label fills it: clickable anywhere already, its far right clicked)
      check(`tree rows: ${what} clicked right of its words (not on them, or its far right where its label fills it, or its grey note where its words fill it): what it is for shown`, !before && after && ((e.room > 20 && !e.onWords) || e.fills || (!!note && !note.onLabel)), JSON.stringify({ before, after, note, ...e }));
    }
    await shot("tree_row_clicked");
    await clean("tree rows");
  }
  // ---------------------------------------------------------------- playback: one clock
  // (Mar: "the simulation sliders [are] not very consistent. changing the speed ... causes
  // visual bugs and the wrong playback speed"; chunky when fast) the knob playing with its
  // stock; the speed slider dragged low, high, low: the machine clock runs at the speed shown,
  // frames in budget, the stock right behind; the scrubber dragged while playing: it goes on
  // from there; paused, the stock drawn is the one a fresh seek to that place draws
  if (want("playback: one clock")) {
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { const s = document.getElementById('example'); s.value = 'knob'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#loadExample");
    await settled();
    // the stock on (its toggle), then Play
    const stockBtn = await read("(() => { const b = [...document.querySelectorAll('.view-toggles button')].find((b) => /Simulated stock/.test(b.title)); const r = b.getBoundingClientRect(); return b.getAttribute('aria-pressed') === 'true' ? null : [r.left + r.width / 2, r.top + r.height / 2]; })()");
    if (stockBtn) await drag(stockBtn, stockBtn, 1);
    await sleep(800);
    // (pressed once it can be: a press on it disabled does nothing, however long is waited after)
    await waitFor(() => read("!document.getElementById('vtPlay').disabled"), "the play button", 120000 * SLACK);
    await click("#vtPlay");
    await waitFor(() => read("document.body.dataset.playing === 'yes' && !!window.__marcam.state.machining?.session"), "the playback playing", 120000);
    await sleep(1500);
    const slider = await read("(() => { const r = document.getElementById('simSpeed').getBoundingClientRect(); return [r.left, r.top + r.height / 2, r.width]; })()");
    // the slider's place for a speed (×10^v, v 0..3)
    const at = (v) => [slider[0] + 8 + ((slider[2] - 16) * v) / 3, slider[1]];
    const thumb = async () => at(+(await read("document.getElementById('simSpeed').value")));
    // (the playback's machine clock itself, not the move the playhead is on: a move seconds
    // long held the move number still and the rate read low or high by where it fell)
    // (full-29, Ubuntu, flaky: the clock read when the check chose, against its own frames' times, was
    // a frame off at each end, the last frame's advance in it or not: with CI's software GL frames of
    // 100 ms, up to 8% of the 2.5 s; and a move that goes nowhere, a tool change, passed in a third of
    // a second by design, counted as speed) each frame of the playback's own: its clock's step against
    // its own time step (m.last, the frame's time, 0.1 s at most as it counts it); a step over twice the
    // speed's, a still move passed, left out and counted apart
    const measure = () => read(`(async () => { const m = window.__marcam.state.machining; const h = () => (m.playing && m.head != null ? m.head : m.pos); const w0 = performance.now(); let worst = 0, last = w0, pl = m.last, pc = m.clock, clockRan = 0, wall = 0, frames = 0, skipped = 0, skippedS = 0; const f0 = () => Math.pow(10, +document.getElementById('simSpeed').value); await new Promise((r) => { const f = (t) => { worst = Math.max(worst, t - last); last = t; if (m.last !== pl && m.clock != null && pc != null) { const dt = Math.min(100, m.last - pl) / 1000, dc = m.clock - pc; if (dc > 2 * dt * f0() + 1e-9) { skipped++; skippedS += dc; } else { clockRan += dc; wall += dt; frames++; } } pl = m.last; pc = m.clock; if (performance.now() - w0 < 2500) requestAnimationFrame(f); else r(); }; requestAnimationFrame(f); }); const shown = document.getElementById('simSpeedLabel').textContent; return { shown, factor: f0(), rate: wall > 0 ? clockRan / wall : 0, frames, skipped, skippedS: Math.round(skippedS * 10) / 10, worst, lag: h() - m.pos }; })()`);
    const runs = [];
    for (const v of [0.3, 2, 0.3]) {
      await drag(await thumb(), at(v), 10);
      await sleep(700);
      runs.push(await measure());
    }
    const SL = Number(process.env.MARCAM_PERF_SLACK || 1);
    const rateOk = runs.every((r) => r.frames >= 5 && Math.abs(r.rate / r.factor - 1) < 0.1);
    // (the knob turns under the cutter: at x100 it spins past 100 pixels of the view a frame, a new
    // strip of it cast exact each: up to 150 ms, choppy rather than coarse, as Mar chose; the
    // slower speeds under 50)
    const framesOk = runs.every((r) => r.worst < (r.factor > 50 ? 150 : 50) * SL);
    check("playback: the speed slider dragged low, high, low while playing: the machine clock runs at the speed shown (within 10%) each time", rateOk, JSON.stringify(runs.map((r) => ({ shown: r.shown, rate: +r.rate.toFixed(2), frames: r.frames, skipped: r.skipped, skippedS: r.skippedS }))));
    check("playback: frames in budget (none held over 50 ms at x2; over 150 ms at x100, the turning part's exact frames)", framesOk, JSON.stringify(runs.map((r) => ({ worst: Math.round(r.worst), lag: r.lag }))));
    // (full-16, Windows: the drags above, slow there, let the job play to its end at x100, where it
    // stops; four clicks from a stop end stopped, as they should) playing again from early in the
    // job, as the checks below take it to be: paused, the playhead set to a tenth of the way, Play
    if (await read("window.__marcam.state.machining.playing")) await click("#simPlay");
    await waitFor(() => read("!window.__marcam.state.machining.playing"), "paused before the clicks", 30000 * Number(process.env.MARCAM_PERF_SLACK || 1)).catch(() => {});
    await read("(() => { const s = document.getElementById('simScrub'); s.value = String(Math.round(+s.max / 10)); s.dispatchEvent(new Event('input', { bubbles: true })); return true; })()");
    await waitFor(() => read("!window.__marcam.state.machining.busy"), "the playhead set", 60000 * Number(process.env.MARCAM_PERF_SLACK || 1)).catch(() => {});
    await click("#simPlay");
    await waitFor(async () => { const a = await read("window.__marcam.state.machining.head ?? -1"); await sleep(300); return (await read("window.__marcam.state.machining.head ?? -1")) > a; }, "playing before the clicks", 30000 * Number(process.env.MARCAM_PERF_SLACK || 1)).catch(() => {});
    // one loop: Pause and Play pressed quickly twice; the clock still at the speed shown
    await click("#simPlay");
    await click("#simPlay");
    await click("#simPlay");
    await click("#simPlay");
    // (measured once it is playing again: Play first draws the stock afresh, then moves)
    await waitFor(async () => { const a = await read("window.__marcam.state.machining.head ?? -1"); await sleep(300); return (await read("window.__marcam.state.machining.head ?? -1")) > a; }, "playing again", 30000).catch(() => {});
    // (and the stock drawn again for the Play pressed last, a build queued behind the first:
    // the frame it holds is capped at 0.1 s of clock, so measured over it the clock runs slow)
    await sleep(1500);
    const again = await measure();
    check("playback: Pause/Play pressed quickly twice: one loop, still at the speed shown (not twice it)", Math.abs(again.rate / again.factor - 1) < 0.1, JSON.stringify({ shown: again.shown, rate: +again.rate.toFixed(2) }));
    // the scrubber dragged while playing: on from where it was dropped
    const scrub = await read("(() => { const r = document.getElementById('simScrub').getBoundingClientRect(); return [r.left, r.top + r.height / 2, r.width, +document.getElementById('simScrub').max]; })()");
    const pos = () => read("(() => { const m = window.__marcam.state.machining; return m.playing && m.head != null ? m.head : m.pos; })()");
    const xOf = (k) => scrub[0] + 8 + ((scrub[2] - 16) * k) / scrub[3];
    const now = await pos();
    const goal = Math.round(scrub[3] * 0.25);
    await drag([xOf(now), scrub[1]], [xOf(goal), scrub[1]], 12);
    await sleep(1200);
    const after = await pos();
    check("playback: the scrubber dragged while playing: the playhead goes on from where it was dropped", Math.abs(after - goal) < scrub[3] * 0.05 && after >= goal - 5, JSON.stringify({ from: now, dropped: goal, after }));
    // paused: the stock drawn is what a fresh seek to that place draws
    await click("#simPlay");
    await waitFor(() => read("document.body.dataset.playing !== 'yes' && !window.__marcam.state.machining.busy"), "paused", 30000);
    await sleep(800);
    const here = await read("window.__marcam.state.machining.pos");
    const vr = await viewRect();
    const a = await shot("playback_paused");
    // (back to the start and to the same place again by the scrubber: a fresh seek)
    await drag([xOf(here), scrub[1]], [xOf(0), scrub[1]], 6);
    await waitFor(() => read("window.__marcam.state.machining.pos === 0 && !window.__marcam.state.machining.busy"), "the start", 60000).catch(() => {});
    await read(`(() => { const s = document.getElementById('simScrub'); s.value = '${here}'; s.dispatchEvent(new Event('input', { bubbles: true })); return true; })()`);
    await waitFor(() => read(`window.__marcam.state.machining.pos === ${here} && !window.__marcam.state.machining.busy`), "the same place again", 120000).catch(() => {});
    await sleep(800);
    const b = await shot("playback_fresh_seek");
    let diff = 0, n = 0;
    for (let y = vr[1]; y < vr[1] + vr[3]; y += 2)
      for (let x = vr[0]; x < vr[0] + vr[2]; x += 2) {
        const p = a.at(x, y), q = b.at(x, y);
        n++;
        if (Math.abs(p[0] - q[0]) + Math.abs(p[1] - q[1]) + Math.abs(p[2] - q[2]) > 60) diff++;
      }
    check("playback: paused after all that, the stock drawn is the same as a fresh seek to that place draws", diff < n * 0.01, `${diff} of ${n} px differ at move ${here}`);
    await clean("the playback's speed and scrubber");
  }
  // ---------------------------------------------------------------- an overcut in fuchsia
  // (Mar: "material left should high light any places where it over cuts is a solid new color like
  // fuscia") the knob, Material left on: fuchsia nowhere. A custom toolpath driven 0.5 mm into the
  // part round a stretch of it, planned: fuchsia there and only there, whatever the colour bar's
  // ends, and the bar's Overcut swatch
  if (want("an overcut in fuchsia")) {
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    const soft = await softDrawn();
    if (soft) console.log(`      (the overcut checked without the exact stock: ${soft})`);
    else {
      await read("(() => { const s = document.getElementById('example'); s.value = 'knob'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
      await click("#loadExample");
      await settled();
      const press = async (title, want = "true") => {
        const b = await read(`(() => { const b = [...document.querySelectorAll('.view-toggles button')].find((b) => /${title}/.test(b.title)); if (!b) return null; const r = b.getBoundingClientRect(); return b.getAttribute('aria-pressed') === '${want}' ? null : [r.left + r.width / 2, r.top + r.height / 2]; })()`);
        if (b) await drag(b, b, 1);
      };
      await press("Simulated stock");
      for (let i = 0; i < 3 && (await read("window.__marcam.machining.state.view.paths")) !== "off"; i++) {
        const pb = await where(".view-toggles button[data-v=paths]");
        if (pb) await drag(pb, pb, 1);
        await sleep(300);
      }
      await press("Material left");
      await read("(() => { const o = window.__marcam.state.three.scene.getObjectByName('wcsTriad'); if (o) Object.defineProperty(o, 'visible', { get: () => false, set() {}, configurable: true }); return !!o; })()");
      const simmed = () => waitFor(() => read("/Simulated stock:/.test(document.getElementById('summary').textContent)"), "the stock simulated", 300000 * SLACK).catch(() => {});
      const whole = () => waitFor(() => read("(() => { const m = window.__marcam.machining.state; return m.exact?.uniforms.exLeftMode.value === 1 && !!m.exact.complete && m.exact.quad.visible; })()"), "material left whole", 60000 * SLACK).catch(() => false);
      await simmed();
      await whole();
      await sleep(500);
      const vr = await viewRect();
      // (fuchsia: red and blue high, green low; none of the ramp's colours nor the uncut stock's is)
      const fuchsia = async (img) => {
        // (the colour bar's Overcut swatch, over the view, left out)
        const bar = await read("(() => { const e = document.getElementById('leftBar'); const r = e && e.getBoundingClientRect(); return r && r.width ? [r.left - 2, r.top - 2, r.right + 2, r.bottom + 2] : [0, 0, 0, 0]; })()");
        let n = 0, sx = 0, sy = 0;
        for (let y = vr[1]; y < vr[1] + vr[3]; y++)
          for (let x = vr[0]; x < vr[0] + vr[2]; x++) {
            const [r, g, b] = img.at(x, y);
            if (x >= bar[0] && x < bar[2] && y >= bar[1] && y < bar[3]) continue;
            if (r > 120 && b > 120 && g < 0.35 * Math.min(r, b)) { n++; sx += x; sy += y; }
          }
        return { n, at: n ? [Math.round(sx / n), Math.round(sy / n)] : null };
      };
      const before = await fuchsia(await shot("overcut_none"));
      check("the knob, Material left on: no fuchsia (nothing cut into the part)", before.n < 20, JSON.stringify(before));
      // (a custom toolpath into the part: in the middle of its length, at its radius there less
      // 0.5 mm, round 60 degrees, with the knob's first tool)
      // (through the tree's edit, as a person's edit is: the example's old job becomes a project there)
      const plan = await read(`(async () => { const M = window.__marcam; const d = M.state.tree.doc; const s = d.setups.find((x) => x.id === M.state.tree.setup) || d.setups[0], s0 = s.id; const prof = M.state.result?.profile?.points || []; const xs = prof.map((q) => q[0]); const lo = [Math.min(...xs)], hi = [Math.max(...xs)]; const r = { bounds: [lo, hi] }; let xm = lo[0] + 0.35 * (hi[0] - lo[0]), R = 0, best = 0; /* (on the profile's longest level stretch, the tool within it: where nothing after it cuts, as the knurl would, last, over it) */ for (let i = 1; i < prof.length; i++) { const [xa, ra] = prof[i - 1], [xb, rb] = prof[i]; if (Math.abs(ra - rb) < 1e-6 && Math.abs(xb - xa) > best) { best = Math.abs(xb - xa); xm = (xa + xb) / 2; R = ra; } } const z = R - 0.5, up = R + 3; await M.tree.edit((dd) => { const ss = dd.setups.find((x) => x.id === s0); ss.operations.push({ id: 'opOver', type: 'custom', tool: ss.operations[0].tool, feed: 300, plunge_feed: 100, moves: [{ rapid: true, x: xm, z: up + 5, a: 0 }, { rapid: true, x: xm, z: up, a: 0 }, { x: xm, z, f: 100 }, { a: 60, f: 300 }, { z: up }] }); const out = ss.outputs?.[0]; if (out && !out.operations.includes('opOver')) out.operations.push('opOver'); return 'an overcut on purpose'; }); return { xm: +xm.toFixed(2), R: +R.toFixed(3), z: +z.toFixed(3), bounds: r.bounds, ops: JSON.parse(document.getElementById('job').value).setups?.find((x) => x.id === s0)?.operations.map((o) => o.id) }; })()`);
      console.log(`      (the overcut: ${JSON.stringify(plan)})`);
      await settled();
      await waitFor(() => read("!/Simulated stock:/.test(document.getElementById('summary').textContent)"), "the simulation again", 20000).catch(() => {});
      await simmed();
      await whole();
      // (the view brought to the cut, looked at square: a groove a few mm long, small in the whole bar)
      await read(`(() => { const v = window.__marcam.state.three, T = v.THREE, w = v.groups.work, q = Math.PI / 6; const at = w.localToWorld(new T.Vector3(${plan?.xm ?? 0}, ${plan?.z ?? 0} * Math.cos(q), ${plan?.z ?? 0} * Math.sin(q))); const eye = w.localToWorld(new T.Vector3(${plan?.xm ?? 0}, 28 * Math.cos(q), 28 * Math.sin(q))); v.controls.target.copy(at); v.camera.position.copy(eye); v.camera.updateMatrixWorld(); v.controls.update(); return true; })()`);
      await sleep(300);
      const w2 = await whole();
      console.log(`      (drawn: ${JSON.stringify(await read("(() => { const m = window.__marcam.machining.state, e = m.exact; return e ? { whole: w2, complete: !!e.complete, intended: [...(e.intended || [])], over: e.uniforms.exOvercut?.value, lo: e.uniforms.exLeftLo.value } : null; })()".replace("w2", String(w2))))})`);
      await sleep(500);
      const img = await shot("overcut_fuchsia");
      const after = await fuchsia(img);
      // (where the cut is on the screen: the plunge's floor projected)
      const cutAt = await read(`(() => { const v = window.__marcam.state.three, T = v.THREE, w = v.groups.work; const rc = v.renderer.domElement.getBoundingClientRect(); const out = []; for (const a of [0, 15, 30, 45, 60]) { const q = (a * Math.PI) / 180; const p = w.localToWorld(new T.Vector3(${plan?.xm ?? 0}, ${plan?.z ?? 0} * Math.cos(q), ${plan?.z ?? 0} * Math.sin(q))).project(v.camera); out.push([Math.round(rc.left + ((p.x + 1) / 2) * rc.width), Math.round(rc.top + ((1 - p.y) / 2) * rc.height)]); } return out; })()`);
      const near = after.at && cutAt?.some(([x, y]) => Math.hypot(x - after.at[0], y - after.at[1]) < 0.25 * vr[2]);
      check("a toolpath 0.5 mm into the knob: fuchsia where it cut, as many pixels as a groove shows, round where it was cut", after.n > 150 && !!near, JSON.stringify({ after, cutAt }));
      // (the colour bar's ends moved past the overcut's depth: it stays fuchsia)
      await read("(window.__marcam.setLeftRange(0.3, 1), true)");
      await waitFor(() => read("(() => { const m = window.__marcam.machining.state; return m.exact?.uniforms.exLeftLo.value === 0.3 && !!m.exact.complete && m.exact.quad.visible; })()"), "drawn at 0.3 to 1 mm", 60000 * SLACK).catch(() => {});
      await sleep(400);
      const ranged = await fuchsia(await shot("overcut_fuchsia_range"));
      check("the colour bar set to 0.3 to 1 mm: the overcut still fuchsia (not clipped by the bar's ends)", ranged.n > 0.6 * after.n, JSON.stringify({ ranged: ranged.n, before: after.n }));
      await read("(window.__marcam.setLeftRange(0, 0.5), true)");
      const sw = await read(`(() => { const vis = ${VISIBLE}; const s = document.querySelector('#leftBar .lb-over'); const i = s?.querySelector('i'); return s && vis(s) ? { text: s.textContent.trim(), bg: getComputedStyle(i).backgroundColor } : null; })()`);
      check("the colour bar: an Overcut swatch in fuchsia under its ramp", sw?.text === "Overcut" && /255,\s*0,\s*255/.test(sw?.bg || ""), JSON.stringify(sw));
    }
    await clean("an overcut in fuchsia");
  }
  // ---------------------------------------------------------------- material left's resolution slider
  // (Mar, 2026-12-18: "would a resolution slider for the material left view help speed it up?") the knob,
  // Material left turned on from its button: a Resolution slider in the colour bar, at 100%; dragged with the
  // mouse to the left: its percent follows, on letting go the picture is cast at that share of the view's
  // pixels (with a GPU) and the slider does not keep the focus; remembered over a reload; dragged back: every
  // pixel again; Material left off: no slider. In light and in dark.
  if (want("material left's resolution slider")) {
    const scheme0 = ["dark", "light"].find((x) => process.argv.includes(`--${x}`)) || "";
    const press = async (title, want = "true") => {
      const b = await read(`(() => { const b = [...document.querySelectorAll('.view-toggles button')].find((b) => /${title}/.test(b.title)); if (!b) return null; const r = b.getBoundingClientRect(); return b.getAttribute('aria-pressed') === '${want}' ? null : [r.left + r.width / 2, r.top + r.height / 2]; })()`);
      if (b) await drag(b, b, 1);
    };
    // what a person sees of the slider, and what the picture is cast at
    const look = () => read(`(() => { const vis = ${VISIBLE}; const bar = document.getElementById('leftBar'); const row = bar?.querySelector('.lb-res'); const inp = row?.querySelector('input[type=range]'); const out = row?.querySelector('output'); const m = window.__marcam.machining.state, e = m.exact; const v = window.__marcam.state.three; const buf = v.renderer.getDrawingBufferSize(new v.THREE.Vector2()); const rr = row?.getBoundingClientRect(), br = bar?.getBoundingClientRect(), vr = document.getElementById('view3d').getBoundingClientRect(); const ir = inp?.getBoundingClientRect(); const others = bar ? [...bar.children].filter((c) => c !== row && vis(c)).map((c) => c.getBoundingClientRect()) : []; return { shown: !!row && vis(row) && vis(inp) && vis(out), label: row?.querySelector('span')?.textContent.trim() ?? null, value: inp ? +inp.value : null, min: inp ? +inp.min : null, max: inp ? +inp.max : null, out: out?.textContent.trim() ?? null, inView: !!rr && rr.left >= vr.left && rr.right <= vr.right && rr.top >= vr.top && rr.bottom <= vr.bottom, inBar: !!rr && !!br && rr.left >= br.left - 1 && rr.right <= br.right + 1 && rr.bottom <= br.bottom + 1, clear: !!rr && others.every((o) => o.bottom <= rr.top + 1 || o.top >= rr.bottom - 1), track: ir ? [ir.left, ir.right, ir.top + ir.height / 2].map(Math.round) : null, colour: row ? getComputedStyle(row).color : null, bg: bar ? getComputedStyle(bar).backgroundColor : null, focus: document.activeElement === inp, kept: m.view.leftFin, res: e ? e.resFin ?? 1 : null, rt: e && e.shownRt ? [e.shownRt.width, e.shownRt.height] : null, buf: [buf.x, buf.y], whole: !!e && !!e.complete && e.quad.visible, dark: matchMedia('(prefers-color-scheme: dark)').matches }; })()`);
    // (the picture whole at `pct` percent of the view's pixels along a side)
    const castAt = (pct) => waitFor(async () => { const l = await look(); return l.whole && !!l.rt && Math.abs(l.rt[0] - Math.max(1, Math.round((l.buf[0] * pct) / 100))) <= 1 && Math.abs(l.rt[1] - Math.max(1, Math.round((l.buf[1] * pct) / 100))) <= 1; }, `the picture cast at ${pct}%`, 120000 * SLACK).then(() => true, () => false);
    // (the slider's thumb taken where it is and dragged to `frac` of its track with the mouse)
    const slide = async (frac) => {
      const l = await look();
      const [x0, x1, y] = l.track;
      const from = [x0 + 6 + ((x1 - x0 - 12) * (l.value - l.min)) / (l.max - l.min), y];
      await drag(from, [x0 + 6 + (x1 - x0 - 12) * frac, y], 10);
      await sleep(300);
    };
    const seen = {};
    for (const scheme of ["light", "dark"]) {
      await S("Emulation.setEmulatedMedia", { features: [{ name: "prefers-color-scheme", value: scheme }] });
      await S("Page.navigate", { url });
      await appUp();
      await sleep(1000);
      const soft = await softDrawn();
      if (soft) console.log(`      (the slider checked without the exact stock, its picture's size not read: ${soft})`);
      await read("(() => { const s = document.getElementById('example'); s.value = 'knob'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
      await click("#loadExample");
      await settled();
      await press("Simulated stock");
      await press("Material left");
      await waitFor(() => read("/Simulated stock:/.test(document.getElementById('summary').textContent)"), "the stock simulated", 300000 * SLACK).catch(() => {});
      await sleep(500);
      const a = await look();
      await shot(`matleft_res_${scheme}_100`);
      check(`resolution slider (${scheme}): Material left on from its button: a Resolution slider in its colour bar, 20 to 100, at 100%, in the view, in the bar, over nothing else of it`,
        a.shown && a.label === "Resolution" && a.min === 20 && a.max === 100 && a.value === 100 && a.out === "100%" && a.inView && a.inBar && a.clear && a.kept === 100 && a.dark === (scheme === "dark"), JSON.stringify(a));
      if (!soft) check(`resolution slider (${scheme}): at 100% the picture is cast at the view's own pixels`, await castAt(100), JSON.stringify(await look()));
      seen[scheme] = [a.colour, a.bg];
      // dragged to the left, about the middle of its track
      await slide(0.4);
      const b = await look();
      const pct = b.value;
      check(`resolution slider (${scheme}): dragged left with the mouse: a lower percent, a step of 5, said beside it and kept; the slider does not keep the focus (the view's keys still work)`,
        pct >= 20 && pct < 100 && pct % 5 === 0 && b.out === `${pct}%` && b.kept === pct && !b.focus, JSON.stringify(b));
      if (!soft) {
        const ok = await castAt(pct);
        await sleep(300);
        await shot(`matleft_res_${scheme}_${pct}`);
        check(`resolution slider (${scheme}): let go at ${pct}%: the picture whole again, cast at ${pct}% of the view's pixels along each side, shown filling the view`, ok, JSON.stringify(await look()));
      }
      // remembered over a reload
      await S("Page.navigate", { url });
      await appUp();
      await sleep(1000);
      await read("(() => { const s = document.getElementById('example'); s.value = 'knob'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
      await click("#loadExample");
      await settled();
      await press("Simulated stock");
      await press("Material left");
      await sleep(500);
      const c = await look();
      check(`resolution slider (${scheme}): the page loaded again: the slider where it was left`, c.shown && c.value === pct && c.out === `${pct}%`, JSON.stringify(c));
      // back to the right end: every pixel
      await slide(1);
      const d = await look();
      check(`resolution slider (${scheme}): dragged to the right end: 100%`, d.value === 100 && d.out === "100%" && d.kept === 100 && !d.focus, JSON.stringify(d));
      if (!soft) check(`resolution slider (${scheme}): back at 100% the picture is cast at the view's own pixels again`, await castAt(100), JSON.stringify(await look()));
      // Material left off: its bar, and the slider, gone
      await press("Material left", "false");
      await sleep(400);
      const e = await look();
      check(`resolution slider (${scheme}): Material left off: no slider shown`, !e.shown, JSON.stringify(e));
      await clean(`material left's resolution slider (${scheme})`);
    }
    check("resolution slider: drawn in the dark scheme's colours there, not the light's", !!seen.light && !!seen.dark && JSON.stringify(seen.light) !== JSON.stringify(seen.dark), JSON.stringify(seen));
    await S("Emulation.setEmulatedMedia", { features: [{ name: "prefers-color-scheme", value: scheme0 }] });
  }
  // ---------------------------------------------------------------- the surface finish view
  // (Mar, 2026-12-17: "a surface roughness estimate similar to material left. so you can visualize the
  // expected surface finish based on the actual tool paths") its button in the view's toolbar: the
  // stock in the legend's colours (the scallop's bins), the legend beside it, Material left off; the
  // knob, then Mar's impeller (when it is beside the checkout). With the GPU (MARCAM_E2E_GPU=1).
  if (want("the surface finish view")) {
    const soft = await softDrawn();
    const FIN = ["#2b6cb0", "#14a3c7", "#4caf50", "#e5c22e", "#f08a24", "#d0312d", "#5a5f68"].map((h) => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16)));
    const press = async (title, want = "true") => {
      const b = await read(`(() => { const b = [...document.querySelectorAll('.view-toggles button')].find((b) => /${title}/.test(b.title)); if (!b) return null; const r = b.getBoundingClientRect(); return b.getAttribute('aria-pressed') === '${want}' ? null : [r.left + r.width / 2, r.top + r.height / 2]; })()`);
      if (b) await drag(b, b, 1);
      return b;
    };
    const pathsOff = async () => {
      for (let i = 0; i < 3 && (await read("window.__marcam.machining.state.view.paths")) !== "off"; i++) {
        const pb = await where(".view-toggles button[data-v=paths]");
        if (pb) await drag(pb, pb, 1);
        await sleep(300);
      }
    };
    const whole = () => waitFor(() => read("(() => { const m = window.__marcam.machining.state; return m.exact?.uniforms.exLeftMode.value === 1 && m.exact.quadMat.uniforms.uFinish.value === 1 && !!m.exact.complete && m.exact.quad.visible; })()"), "the surface finish whole", 120000 * SLACK).catch(() => false);
    // (hue in degrees, saturation, value of an RGB colour)
    const hsv = (c) => {
      const r = c[0] / 255, g = c[1] / 255, b = c[2] / 255, mx = Math.max(r, g, b), d = mx - Math.min(r, g, b);
      let h = 0;
      if (d > 0) h = mx === r ? ((g - b) / d + 6) % 6 : mx === g ? (b - r) / d + 2 : (r - g) / d + 4;
      return [h * 60, mx ? d / mx : 0, mx];
    };
    const FINHUE = FIN.slice(0, 6).map((f) => hsv(f)[0]);
    // (each pixel of the view put to the scallop bin whose hue is nearest, within 12 degrees; the greys
    // (background, grid), the legend, the toolbar at the bottom and the view cube left out: lit and
    // shaded pixels keep their hue where the sRGB conversion bends their RGB direction)
    // (the view's rect and masked(x, y): true where the legends (the finish's, Material left's), the
    // toolbar at the bottom and the view cube are, so not the stock)
    const maskOf = async () => {
      const vr = await viewRect();
      const bars = await read("['finishBar', 'leftBar'].map((id) => { const e = document.getElementById(id); const r = e && e.getBoundingClientRect(); return r && r.width ? [r.left - 2, r.top - 2, r.right + 2, r.bottom + 2] : [0, 0, 0, 0]; })");
      const cube = (await read("(() => { const e = document.querySelector('.viewcube, #viewCube, [class*=viewcube]'); const r = e && e.getBoundingClientRect(); return r && r.width ? [r.left - 4, r.top - 4, r.right + 4, r.bottom + 4] : null; })()")) || [vr[0] + vr[2] - 140, vr[1], vr[0] + vr[2], vr[1] + 140];
      const inside = (r, x, y) => x >= r[0] && x < r[2] && y >= r[1] && y < r[3];
      return { vr, masked: (x, y) => y >= vr[1] + vr[3] - 70 || inside(cube, x, y) || bars.some((b) => inside(b, x, y)) };
    };
    const binsSeen = async (img) => {
      const { vr, masked } = await maskOf();
      const n = new Array(6).fill(0);
      for (let y = vr[1]; y < vr[1] + vr[3]; y += 2)
        for (let x = vr[0]; x < vr[0] + vr[2]; x += 2) {
          if (masked(x, y)) continue;
          const [h, s, v] = hsv(img.at(x, y));
          if (s < 0.35 || v < 0.15) continue;
          let best = -1, bd = 12;
          FINHUE.forEach((fh, i) => { const d = Math.abs(h - fh), dd = Math.min(d, 360 - d); if (dd <= bd) { bd = dd; best = i; } });
          if (best >= 0) n[best]++;
        }
      return n;
    };
    const legend = () => read("(() => { const e = document.getElementById('finishBar'); return e && !e.classList.contains('hidden') && e.getBoundingClientRect().width > 2 ? e.textContent : ''; })()");
    const one = async (name) => {
      await press("Simulated stock");
      await pathsOff();
      // (Material left first: turned off by the surface finish's button)
      await press("Material left");
      await sleep(500);
      // (the main thread's long tasks from the first toggle on: the finish pass's program is built ahead, so
      // turning it on stalls nothing for long)
      await read("(() => { window.__finLong = []; try { new PerformanceObserver((l) => { for (const e of l.getEntries()) window.__finLong.push(Math.round(e.duration)); }).observe({ entryTypes: ['longtask'] }); } catch {} return true; })()");
      const pressed = await press("Surface finish");
      check(`${name}: a "Surface finish" button in the view's toolbar`, !!pressed || (await read("window.__marcam.machining.state.view.finish")) === true);
      await waitFor(() => read("/Simulated stock:/.test(document.getElementById('summary').textContent)"), "the stock simulated", 300000 * SLACK).catch(() => {});
      const w = await whole();
      const longTasks = await read("window.__finLong || []");
      check(`${name}, Surface finish first turned on: no main-thread task over 200 ms`, Math.max(0, ...longTasks) <= 200, JSON.stringify(longTasks));
      await sleep(800);
      // (the axis triad hidden: its red, green and blue arrows are not the stock's bins)
      await read("(() => { const o = window.__marcam.state.three.scene.getObjectByName('wcsTriad'); if (o) Object.defineProperty(o, 'visible', { get: () => false, set() {}, configurable: true }); return !!o; })()");
      await sleep(300);
      const img = await shot(`surface_finish_${name.replace(/\W+/g, "_")}`);
      const text = await legend();
      const leftOff = await read("[...document.querySelectorAll('.view-toggles button')].find((b) => /^Material left/.test(b.title))?.getAttribute('aria-pressed') === 'false' && !!document.getElementById('leftBar')?.classList.contains('hidden')");
      check(`${name}, Surface finish on: its legend shows the scallop's bins (0.005 to 0.100 mm), uncut and overcut, and Material left is off`, /Scallop/.test(text) && /0\.005/.test(text) && /0\.100/.test(text) && /Uncut/.test(text) && /Overcut/.test(text) && leftOff, JSON.stringify({ text, leftOff }));
      const n = await binsSeen(img);
      const coloured = n.reduce((a, b) => a + b, 0);
      // (a roughed-only impeller is mostly Uncut grey, rightly: a few hundred coloured pixels there)
      check(`${name}, Surface finish on: the stock drawn sharp in the legend's colours`, !!w && coloured > 150 && n.some((k) => k > 50), JSON.stringify({ whole: w, bins: n }));
      // (Material left in its place: the stock coloured differently, not the same picture twice)
      const mask1 = await maskOf();
      await press("Material left");
      await waitFor(() => read("(() => { const m = window.__marcam.machining.state; return m.exact?.uniforms.exLeftMode.value === 1 && m.exact.quadMat.uniforms.uFinish.value === 0 && !!m.exact.complete && m.exact.quad.visible; })()"), "the material left whole", 120000 * SLACK).catch(() => false);
      await sleep(800);
      const img2 = await shot(`material_left_${name.replace(/\W+/g, "_")}`);
      const mask2 = await maskOf();
      let differ = 0;
      for (let y = mask1.vr[1]; y < mask1.vr[1] + mask1.vr[3]; y += 2)
        for (let x = mask1.vr[0]; x < mask1.vr[0] + mask1.vr[2]; x += 2) {
          if (mask1.masked(x, y) || mask2.masked(x, y)) continue;
          const a = img.at(x, y), b = img2.at(x, y);
          // (or of another hue: a well finished stock is blue in both, the finish's blue and the
          // material-left ramp's indigo, which shading brings within 40 of each other in RGB)
          const ha = hsv(a), hb = hsv(b), dh = Math.abs(ha[0] - hb[0]);
          const hued = ha[1] >= 0.25 && hb[1] >= 0.25 && ha[2] >= 0.15 && hb[2] >= 0.15 && Math.min(dh, 360 - dh) > 10;
          if (hued || Math.max(Math.abs(a[0] - b[0]), Math.abs(a[1] - b[1]), Math.abs(a[2] - b[2])) > 40) differ++;
        }
      check(`${name}: Surface finish and Material left colour the stock differently`, differ > 300, JSON.stringify({ differ }));
      // (the finish on again for the pass's own checks, the view then orbited)
      await press("Surface finish");
      await whole();
      // (Mar, 2026-12-19: "pretty buggy and freezes": the finish is a pass of its own, in tiles, drawn once the
      // picture is whole and still, not a walk in every frame of the quad) the pass's longest batch of tiles,
      // by the GPU's clock (a bound on any one draw of it), under 50 ms; then the view orbited with Finish on: no
      // frame over 100 ms (a generous two over, none past 400 ms: the rAF gaps of a busy machine), and the finish
      // picture made again for where it comes to rest, the legend not waiting
      const pass = await read("(() => { const f = window.__marcam.machining.state.exact?.fin; return f ? { draws: f.draws, measured: f.measured, longestMs: Math.round(f.longestMs * 10) / 10, timerMs: Math.round((f.longestTimerMs || 0) * 1000) / 1000, fenceMs: Math.round(f.longestFenceMs || 0), tiles: f.tiles, builtMs: Math.round(f.builtMs || 0) } : null; })()");
      check(`${name}, Surface finish on: the finish drawn by a pass of its own in tiles, the longest batch of them measured and under 50 ms`, !!pass && pass.draws >= 1 && pass.measured >= 1 && pass.longestMs > 0 && pass.longestMs < 50, JSON.stringify(pass));
      await read("(() => { const g = (window.__finOrbit = { d: [], on: true }); let l = performance.now(); const f = (t) => { if (!g.on) return; g.d.push(t - l); l = t; requestAnimationFrame(f); }; requestAnimationFrame(f); return true; })()");
      try {
        const vr = await viewRect();
        const c0 = [vr[0] + vr[2] / 2, vr[1] + vr[3] / 2];
        await drag(c0, [c0[0] + vr[2] * 0.2, c0[1] + vr[3] * 0.1], 60);
      } finally {
        await read("(() => { if (window.__finOrbit) window.__finOrbit.on = false; return true; })()");
      }
      const orbitGaps = await read("(() => { const g = window.__finOrbit; g.on = false; const d = g.d.slice(1); return { frames: d.length, worst: Math.round(Math.max(0, ...d)), over100: d.filter((x) => x > 100).length }; })()");
      check(`${name}, Surface finish on: no frame over 100 ms while the view is orbited (the finish is not worked out in moving frames)`, orbitGaps.frames > 5 && orbitGaps.over100 <= 2 && orbitGaps.worst < 400, JSON.stringify(orbitGaps));
      const wAfter = await whole();
      await sleep(500);
      const waiting = await read("document.getElementById('finishBar')?.classList.contains('waiting')");
      check(`${name}, Surface finish on: the finish picture made again where the view comes to rest, the legend not waiting`, !!wAfter && waiting === false, JSON.stringify({ wAfter, waiting }));
      // (an op edit with Finish on: the plan, the stock and the picture are new, so the old toolpaths' finish must not
      // stand on them unmarked: the legend waits until the finish of the new picture is whole)
      if (name === "the knob") {
        const field = await read("(() => { const l = [...document.querySelectorAll('#tree .tree-op .tree-label')]; if (!l.length) return null; l[l.length - 1].click(); return true; })()");
        await sleep(800);
        const sel = await read("(() => { const e = document.querySelector('#opForm [name=stepover]') || document.querySelector('#opForm [name=stepover_mm]'); return e ? [e.name, +e.value] : null; })()");
        if (!field || !sel) console.log("      (no stepover field on the knob's last operation: the op edit with Finish on skipped)");
        else {
          await read("(() => { window.__finWait = { seen: false, on: true }; const g = window.__finWait; const f = () => { if (!g.on) return; const b = document.getElementById('finishBar'); if (b && b.classList.contains('waiting')) g.seen = true; requestAnimationFrame(f); }; requestAnimationFrame(f); return true; })()");
          try {
            await read(`(() => { const e = document.querySelector('#opForm [name=${sel[0]}]'); e.value = '${(sel[1] * 0.8).toFixed(3)}'; e.dispatchEvent(new Event('input', { bubbles: true })); e.dispatchEvent(new Event('change', { bubbles: true })); return true; })()`);
            await sleep(1500);
            await waitFor(() => read("document.body.dataset.state === 'done' && window.__marcam.planIdle?.() !== false"), "the edit planned", 300000 * SLACK).catch(() => {});
            const wEdit = await whole();
            const seen = await read("window.__finWait.seen");
            const waitingAfter = await read("document.getElementById('finishBar')?.classList.contains('waiting')");
            check(`${name}, Surface finish on: after an op edit the legend waited until the finish of the new picture was whole, then not`, !!wEdit && seen === true && waitingAfter === false, JSON.stringify({ wEdit, seen, waitingAfter }));
          } finally {
            await read("(() => { if (window.__finWait) window.__finWait.on = false; return true; })()");
          }
        }
      }
      // (back to Material left, as the checks after it expect)
      await press("Material left");
      await sleep(300);
      // (the triad back; Material left off again: the operations' colours, the finish's legend gone)
      await read("(() => { const o = window.__marcam.state.three.scene.getObjectByName('wcsTriad'); if (o) { delete o.visible; o.visible = true; } return true; })()");
      await press("Material left", "false");
      await sleep(500);
      check(`${name}, Surface finish off: its legend gone`, (await legend()) === "");
    };
    if (soft) console.log(`      (the surface finish checked without the exact stock: ${soft})`);
    else {
      await S("Page.navigate", { url });
      await appUp();
      await sleep(1000);
      await read("(() => { const s = document.getElementById('example'); s.value = 'knob'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
      await click("#loadExample");
      await settled();
      await one("the knob");
      const local = process.env.MARCAM_FIXTURES_LOCAL || join(testsDir, "..", "..", "..", "fixtures-local");
      const file = join(local, "impeller-adaptive-finish.marcam");
      if (!existsSync(file)) console.log("      (the impeller skipped: no impeller-adaptive-finish.marcam beside the checkout)");
      else {
        await S("Page.navigate", { url });
        await appUp();
        await sleep(1000);
        await read("(() => { window.confirm = () => true; return true; })()");
        const doc = await S("DOM.getDocument");
        const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
        await S("DOM.setFileInputFiles", { files: [file], nodeId });
        await waitFor(() => read("/impeller-adaptive-finish/.test(document.getElementById('job').value)"), "the project open", 60000).catch(() => {});
        await settled();
        await waitFor(() => read("document.body.dataset.state === 'done' && window.__marcam.planIdle()"), "planned", 600000 * SLACK).catch(() => {});
        await settled();
        await one("Mar's impeller");
      }
    }
  }

  // ---------------------------------------------------------------- an open relief in the vise
  // (review item C1, 2026-12-27: the plaque example's relief is an open surface, not a solid, its heights
  // below Z0 in the vise; its faces were turned outward by the volume about the origin, negative there: read
  // inside out, Material left drew the stock over it as an overcut and Surface finish never coloured it) the
  // plaque loaded, Material left then Surface finish: the exact view's part sign +1, no overcut pixel on the
  // relief away from its open edges (from the picture's own buffer: each pixel's point and distance), and the
  // finish picture measured on it (its scallop, not uncut)
  if (want("an open relief in the vise")) {
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    const soft = await softDrawn();
    if (soft) console.log(`      (skipped: ${soft}; MARCAM_E2E_GPU=1 for it)`);
    else {
      const press = async (title, on = true) => {
        const b = await read(`(() => { const b = [...document.querySelectorAll('.view-toggles button')].find((b) => /${title}/.test(b.title)); if (!b) return null; const r = b.getBoundingClientRect(); return (b.getAttribute('aria-pressed') === 'true') === ${on} ? null : [r.left + r.width / 2, r.top + r.height / 2]; })()`);
        if (b) await drag(b, b, 1);
      };
      await read("(() => { window.__confirm0 = window.confirm; window.confirm = () => true; const s = document.getElementById('example'); s.value = 'plaque'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
      await click("#loadExample");
      await settled();
      await waitFor(() => read("document.body.dataset.state !== 'busy' && window.__marcam.planIdle()"), "the plaque planned", 300000 * SLACK).catch(() => {});
      await press("Simulated stock");
      for (let i = 0; i < 3 && (await read("window.__marcam.machining.state.view.paths")) !== "off"; i++) {
        const pb = await where(".view-toggles button[data-v=paths]");
        if (pb) await drag(pb, pb, 1);
        await sleep(300);
      }
      await waitFor(() => read("/Simulated stock:/.test(document.getElementById('summary').textContent)"), "the stock simulated", 300000 * SLACK).catch(() => {});
      await press("Material left");
      const left = await waitFor(() => read("(() => { const m = window.__marcam.machining.state; return m.exact?.uniforms.exLeftMode.value === 1 && !!m.exact.complete && m.exact.quad.visible; })()"), "material left whole", 120000 * SLACK).catch(() => false);
      await sleep(800);
      await shot("open_relief_material_left");
      // (the relief's interior: X 7 to 83, Y 7 to 63, 2 mm in from its open edges, in the setup's frame)
      // (the part sign the exact view turns the relief's faces by: set when its stock is built, drawn or not)
      const sign = await waitFor(() => read("window.__marcam.machining.state.exact?.uniforms.exPartSign?.value ?? null"), "the exact view's part sign", 120000 * SLACK).catch(() => null);
      check("the plaque in its vise, Material left: its open relief turned outward (the exact view's part sign +1)", sign === 1, JSON.stringify({ sign, whole: left }));
      if (!left) console.log("      (the sharp picture never whole on this GPU: its pixels not read; the part sign checked alone)");
      else {
        // (the cast's picture read back: each stock pixel's point (xyz) and its distance code (w), as
        // "material left in the vise" reads it; an overcut's code is 14.25)
        const over = await read(`(() => { const v = window.__marcam.state.three, r = v.renderer, e = window.__marcam.machining.state.exact, gl = r.getContext(); const rt = e.prev.rt, W = rt.width, H = rt.height; const pv = gl.getParameter(gl.READ_FRAMEBUFFER_BINDING); gl.bindFramebuffer(gl.READ_FRAMEBUFFER, r.properties.get(rt).__webglFramebuffer); gl.readBuffer(gl.COLOR_ATTACHMENT1); const px = new Float32Array(W * H * 4); gl.readPixels(0, 0, W, H, gl.RGBA, gl.FLOAT, px); gl.readBuffer(gl.COLOR_ATTACHMENT0); gl.bindFramebuffer(gl.READ_FRAMEBUFFER, pv);
          const o = { stock: 0, over: 0, inner: 0, at: null, lo: [1e9, 1e9, 1e9], hi: [-1e9, -1e9, -1e9] };
          for (let k = 3; k < px.length; k += 4) { const c = px[k]; if (c <= 0.5 || c > 2.75) continue; o.stock++; for (let a = 0; a < 3; a++) { o.lo[a] = Math.min(o.lo[a], px[k - 3 + a]); o.hi[a] = Math.max(o.hi[a], px[k - 3 + a]); } const base = c < 1.125 ? 1 : c < 1.3125 ? 1.25 : c < 1.5 ? 1.375 : 2; const d = (c - base) * 512; if (d < 14.125 || d >= 14.5) continue; o.over++;
            const [x, y, z] = [px[k - 3], px[k - 2], px[k - 1]]; if (x > 7 && x < 83 && y > 7 && y < 63) { o.inner++; o.at = o.at || [+x.toFixed(1), +y.toFixed(1), +z.toFixed(2)]; } }
          o.lo = o.lo.map((v) => +v.toFixed(1)); o.hi = o.hi.map((v) => +v.toFixed(1)); return o; })()`);
        check("the plaque in its vise, Material left: no overcut on the relief more than 2 mm in from its open edges", over.stock > 1000 && over.inner === 0, JSON.stringify(over));
      }
      await press("Surface finish");
      const fin = await waitFor(() => read("(() => { const m = window.__marcam.machining.state; return m.exact?.uniforms.exLeftMode.value === 1 && m.exact.quadMat.uniforms.uFinish.value === 1 && !!m.exact.complete && m.exact.quad.visible; })()"), "the surface finish whole", 120000 * SLACK).catch(() => false);
      if (!fin) console.log("      (the sharp picture never whole on this GPU: the surface finish not read)");
      else {
        const shown = await waitFor(() => read("document.getElementById('finishBar')?.classList.contains('waiting') === false"), "the finish shown", 60000 * SLACK).catch(() => false);
        await sleep(800);
        await shot("open_relief_surface_finish");
        // (the finish picture read back: each pixel's scallop in mm, -1 off the part, 1e3 uncut)
        const sc = await read(`(() => { const v = window.__marcam.state.three, f = window.__marcam.machining.state.exact?.fin; const rt = f?.rts?.[f.cur]; if (!rt) return null; const px = new Float32Array(rt.width * rt.height * 4); v.renderer.readRenderTargetPixels(rt, 0, 0, rt.width, rt.height, px);
          const o = { measured: 0, fine: 0, uncut: 0 }; for (let k = 3; k < px.length; k += 4) { const h = px[k]; if (h < 0) continue; if (h >= 999) o.uncut++; else { o.measured++; if (h <= 0.02) o.fine++; } } return o; })()`);
        check("the plaque in its vise, Surface finish: the relief coloured by its scallop (the legend not waiting, the finish picture measured, mostly 0.02 mm or less, little uncut)",
          !!shown && !!sc && sc.measured > 5000 && sc.fine > 0.8 * sc.measured && sc.uncut < 0.1 * sc.measured, JSON.stringify({ shown, sc }));
      }
      await press("Material left");
      await press("Material left", false);
      await read("(() => { if (window.__confirm0) { window.confirm = window.__confirm0; delete window.__confirm0; } return true; })()");
    }
    await clean("an open relief in the vise");
  }
}
