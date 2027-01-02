// usereye: the sharp stock: the stock at rest, NC exports' cycles, 3D roughing's rapids, the view
// dragged while it plays, sharp in the vise, material left in the vise, sharp with an operation
// selected, New while an example loads.
// Run by web/tests/usereye.mjs, in its order (after the views before it); the harness (the browser,
// check, shot, want, SECTION_S, the options) is ./common.mjs. The helpers it takes from the views
// before it come in `shared`.

import { existsSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { sleep, waitFor } from "../harness.mjs";
import { B, RESULT_TEXT, S, SLACK, VISIBLE, appUp, check, clean, click, drag, events, key, oldPlate, projectOpened, read, root, shot,
  softDrawn, storedZip, testsDir, type, url, viewRect, want, where, zipEntries } from "./common.mjs";

export default async function (shared) {
  const { opened, settled, typeInto } = shared;
  // ---------------------------------------------------------------- the stock at rest, untouched
  // (Mar: "what is this view when tool paths are first generated? also I have to click the
  // screen to show the sim") the knob planned with the Simulated stock on, the view never
  // clicked: the sim's stock (the exact one, the whole job's) on the screen by itself. Then
  // (Mar: "the material left view is useful. But there doesn't seem to be a way to trigger
  // it") its button found by its name: the stock coloured by the material left; again: back
  // to the sim's colours
  if (want("the stock at rest, untouched")) {
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    const stockBtn = await read("(() => { const b = [...document.querySelectorAll('.view-toggles button')].find((b) => /Simulated stock/.test(b.title)); const r = b.getBoundingClientRect(); return b.getAttribute('aria-pressed') === 'true' ? null : [r.left + r.width / 2, r.top + r.height / 2]; })()");
    if (stockBtn) await drag(stockBtn, stockBtn, 1);
    await read("(() => { const s = document.getElementById('example'); s.value = 'knob'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#loadExample");
    await settled();
    // (the stock on, as it is left from one session to the next: its button pressed if the
    // project's loading left it off)
    const stockBtn2 = await read("(() => { const b = [...document.querySelectorAll('.view-toggles button')].find((b) => /Simulated stock/.test(b.title)); const r = b.getBoundingClientRect(); return b.getAttribute('aria-pressed') === 'true' ? null : [r.left + r.width / 2, r.top + r.height / 2]; })()");
    if (stockBtn2) await drag(stockBtn2, stockBtn2, 1);
    const soft = await softDrawn();
    if (soft) console.log(`      (the stock at rest checked without the exact stock: ${soft})`);
    else {
      const t0 = Date.now();
      const shown = await waitFor(() => read("(() => { const m = window.__marcam.machining.state; return !m.expanded && !!m.exact?.complete && !!m.exact.quad.visible; })()"), "the sim's stock at rest", 60000 * SLACK).catch(() => false);
      await shot("rest_sim_untouched");
      check("planned, the view never clicked: the sim's stock (exact, the whole job's) on the screen by itself", !!shown, `${Date.now() - t0} ms; ${await read(`(() => { const m = window.__marcam.machining.state, t = window.__marcam.state.tree, e = m.exact; return JSON.stringify({ open: m.open, expanded: m.expanded, segs: m.session?.segments, exact: !!e, ready: e?.ready, complete: e?.complete, showing: e?.showing, quad: e?.quad.visible, keyOk: e?.key0 === m.exactFor, focus: t?.focus, selected: t?.selected, editing: m.editing, stock: m.view.stock, left: m.view.left, inFlight: window.__marcam.inFlight() }); })()`)}`);
      const vr = await viewRect();
      const differ = (p, q) => {
        let d = 0, n = 0;
        for (let y = vr[1]; y < vr[1] + vr[3]; y += 2)
          for (let x = vr[0]; x < vr[0] + vr[2]; x += 2) {
            const u = p.at(x, y), w = q.at(x, y);
            n++;
            if (Math.abs(u[0] - w[0]) + Math.abs(u[1] - w[1]) + Math.abs(u[2] - w[2]) > 60) d++;
          }
        return d / n;
      };
      // (the stock looked at with the toolpaths off, as a person turns them off to see it: the
      // knob's paths cover its part's end; pressed on the toolbar, all, to the playhead, off)
      const pathsMode = () => read("window.__marcam.machining.state.view.paths");
      for (let i = 0; i < 3 && (await pathsMode()) !== "off"; i++) {
        const pb = await where(".view-toggles button[data-v=paths]");
        if (pb) await drag(pb, pb, 1);
        await sleep(300);
      }
      check("the toolpaths turned off on the view's toolbar", (await pathsMode()) === "off", await pathsMode());
      await waitFor(() => read("(() => { const m = window.__marcam.machining.state; return !!m.exact?.complete && !!m.exact.quad.visible; })()"), "drawn again", 30000 * SLACK).catch(() => {});
      await sleep(300);
      // (the work zero's triad, its arrows in colours of their own, not drawn for the pictures'
      // colours: not the stock's)
      await read("(() => { const o = window.__marcam.state.three.scene.getObjectByName('wcsTriad'); if (o) Object.defineProperty(o, 'visible', { get: () => false, set() {}, configurable: true }); return !!o; })()");
      await sleep(700);
      const a = await shot("rest_sim_paths_off");
      const leftBtn = await where(".view-toggles button", "Material left");
      check("the material left's button in the view's toolbar, found by its name", !!leftBtn);
      if (leftBtn) {
        const drawnAgain = (mode) => waitFor(() => read(`(() => { const m = window.__marcam.machining.state; return m.exact?.uniforms.exLeftMode.value === ${mode} && !!m.exact.complete && m.exact.quad.visible; })()`), "drawn again", 30000 * SLACK).catch(() => false);
        await drag(leftBtn, leftBtn, 1);
        const on = await drawnAgain(1);
        await sleep(300);
        const b = await shot("rest_material_left");
        const pressed = await read("[...document.querySelectorAll('.view-toggles button')].find((b) => /Material left/.test(b.title))?.getAttribute('aria-pressed')");
        check("material left clicked: its button pressed, the stock coloured by what is left on the part (the picture changed)", !!on && pressed === "true" && differ(a, b) > 0.005, JSON.stringify({ on: !!on, pressed, differ: +differ(a, b).toFixed(4) }));
        // (Mar: "the material left view needs a color bar showing what the colors mean. there
        // should be a way to adjust the extents") its bar in the view; its top value typed
        const barSeen = await read(`(() => { const vis = ${VISIBLE}; const b = document.getElementById('leftBar'); return !!b && vis(b) ? b.innerText.replace(/\s+/g, ' ').trim() : ''; })()`);
        check("material left on: its colour bar in the view (mm, 0 to 0.5, a reset)", /mm/.test(barSeen) && /0\.5/.test(barSeen) && /↺/.test(barSeen), barSeen);
        await click("#leftBar [data-lb=hi]");
        await key("a", 2);
        for (const ch of "0.2") await type(ch);
        await key("Enter");
        const ranged = await waitFor(() => read("(() => { const m = window.__marcam.machining.state; return m.exact?.uniforms.exLeftHi.value === 0.2 && !!m.exact.complete && m.exact.quad.visible; })()"), "drawn to 0.2 mm", 30000 * SLACK).catch(() => false);
        await sleep(300);
        const b2 = await shot("rest_material_left_02");
        const bar2 = await read("document.getElementById('leftBar')?.innerText.replace(/\s+/g, ' ').trim() || ''");
        check("the colour bar's top typed 0.2: it reads 0.2, the stock coloured again (the picture changed)", !!ranged && /\b0\.2\b/.test(bar2) && !/0\.5/.test(bar2) && differ(b, b2) > 0.002, JSON.stringify({ bar2, differ: +differ(b, b2).toFixed(4) }));
        // (Mar: "while orbiting in material left mode the op cut colors show on top") a real drag
        // in the view, the mouse held: the frame mid-move against the same view drawn at rest
        // (the camera kept, put back after: the comparisons below are at this view)
        const cam0 = await read("JSON.stringify((() => { const v = window.__marcam.state.three; return [...v.camera.position.toArray(), ...v.controls.target.toArray()]; })())").then(JSON.parse);
        const camBack = async () => {
          await read(`(() => { const v = window.__marcam.state.three; v.camera.position.set(${cam0.slice(0, 3)}); v.controls.target.set(${cam0.slice(3)}); v.controls.update(); window.__marcam.kickView?.(); return true; })()`);
          await waitFor(() => read("(() => { const m = window.__marcam.machining.state; return !!m.exact?.complete && m.exact.quad.visible; })()"), "drawn at the first view", 30000 * SLACK).catch(() => {});
        };
        const vr0 = await viewRect();
        const c0 = [vr0[0] + vr0[2] * 0.5, vr0[1] + vr0[3] * 0.55];
        await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: c0[0], y: c0[1] });
        await S("Input.dispatchMouseEvent", { type: "mousePressed", x: c0[0], y: c0[1], button: "left", clickCount: 1 });
        for (let i = 1; i <= 12; i++) {
          await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: c0[0] + 6 * i, y: c0[1] + 2 * i, button: "left", buttons: 1 });
          await sleep(30);
        }
        const moving = await shot("material_left_mid_orbit");
        const movingExact = await read("(() => { const m = window.__marcam.machining.state; return !!(m.exact?.quad.visible || m.exactMesh?.seen) && !m.stockMesh?.visible; })()");
        await waitFor(() => read("!!window.__marcam.machining.state.exact?.complete"), "drawn at rest, the mouse still held", 30000 * SLACK).catch(() => {});
        await sleep(300);
        const resting = await shot("material_left_rest_same_view");
        // (the same view in the operations' colours, M pressed, the mouse still held)
        await key("m");
        await waitFor(() => read("(() => { const m = window.__marcam.machining.state; return m.exact?.uniforms.exLeftMode.value === 0 && !!m.exact.complete; })()"), "the operations' colours at rest", 30000 * SLACK).catch(() => {});
        await sleep(300);
        const restingOps = await shot("material_left_ops_same_view");
        await key("m");
        await waitFor(() => read("(() => { const m = window.__marcam.machining.state; return m.exact?.uniforms.exLeftMode.value === 1 && !!m.exact.complete; })()"), "material left at rest again", 30000 * SLACK).catch(() => {});
        check("material left, orbiting by a drag: the frame mid-move coloured by material left (nearer the view at rest by material left than in the operations' colours)", differ(moving, resting) < differ(moving, restingOps) && differ(resting, restingOps) > 0.005, JSON.stringify({ movingExact, toLeft: +differ(moving, resting).toFixed(4), toOps: +differ(moving, restingOps).toFixed(4) }));
        // (strictly: no pixel of the stock mid-move in an operation's colour, lit or shaded; only
        // the ramp's colours or the uncut stock's) colours by their chromaticity (each over its
        // sum: lighting scales them), against the operations' and the ramp's
        const pal = await read("JSON.stringify(window.__marcam.machining.state.exact?.palette || [])").then(JSON.parse);
        const chroma = ([r, g, b]) => { const t = r + g + b; return t > 30 ? [r / t, g / t, b / t] : null; };
        const ramp = [];
        const stops = [[40, 60, 200], [30, 190, 210], [240, 210, 40], [210, 40, 40]];
        for (let i = 0; i <= 90; i++) {
          const f = (i / 90) * 3, k = Math.min(2, Math.floor(f)), u = f - k;
          ramp.push(chroma(stops[k].map((x, j) => x + (stops[k + 1][j] - x) * u)));
        }
        const uncut = pal[0] ? chroma(pal[0].map((x) => x * 255)) : null;
        const ops = pal.slice(1).map((c) => chroma(c.map((x) => x * 255))).filter(Boolean);
        const dist = (a, b) => Math.hypot(a[0] - b[0], a[1] - b[1], a[2] - b[2]);
        let stockPx = 0, opPx = 0;
        const bg = moving.at(vr0[0] + 4, vr0[1] + vr0[3] - 4);
        for (let y = vr0[1] + 30; y < vr0[1] + vr0[3] - 30; y += 2)
          for (let x = vr0[0] + 10; x < vr0[0] + vr0[2] - 60; x += 2) {
            const px = moving.at(x, y);
            if (Math.abs(px[0] - bg[0]) + Math.abs(px[1] - bg[1]) + Math.abs(px[2] - bg[2]) < 24) continue;
            const c = chroma(px);
            if (!c) continue;
            stockPx++;
            const dRamp = Math.min(...ramp.map((q) => dist(c, q)), uncut ? dist(c, uncut) : 9);
            const dOp = ops.length ? Math.min(...ops.map((q) => dist(c, q))) : 9;
            if (dOp < 0.03 && dOp < dRamp) opPx++;
          }
        check("material left, mid-orbit: no pixel of the stock in an operation's colour (only the ramp's or the uncut stock's)", stockPx > 500 && opPx === 0, JSON.stringify({ stockPx, opPx, ops: ops.length }));
        // M pressed mid-orbit: the next frames in the operations' colours, every pixel
        for (let i = 13; i <= 18; i++) {
          await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: c0[0] + 6 * i, y: c0[1] + 2 * i, button: "left", buttons: 1 });
          await sleep(30);
        }
        await key("m");
        await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: c0[0] + 6 * 19, y: c0[1] + 2 * 19, button: "left", buttons: 1 });
        await sleep(60);
        const movingOff = await shot("material_left_off_mid_orbit");
        await waitFor(() => read("(() => { const m = window.__marcam.machining.state; return m.exact?.uniforms.exLeftMode.value === 0 && !!m.exact.complete; })()"), "drawn at rest in the operations' colours", 30000 * SLACK).catch(() => {});
        await sleep(300);
        const restingOff = await shot("material_left_off_rest_same_view");
        await S("Input.dispatchMouseEvent", { type: "mouseReleased", x: c0[0] + 6 * 19, y: c0[1] + 2 * 19, button: "left", clickCount: 1 });
        // (Mar, shipping it choppy: by its colours only; the picture follows the turn as fast as its
        // rays are cast) what material left colours, as it and as the operations do (the two
        // pictures at rest, where they differ; below the toolbar's blue buttons): none of it in material left's colours any more
        const asLeft = [], asOps = [];
        for (let y = vr0[1] + 50; y < vr0[1] + vr0[3] - 30; y += 2)
          for (let x = vr0[0] + 10; x < vr0[0] + vr0[2] - 60; x += 2) {
            const p = resting.at(x, y), q = restingOps.at(x, y);
            if (Math.abs(p[0] - q[0]) + Math.abs(p[1] - q[1]) + Math.abs(p[2] - q[2]) <= 60) continue;
            const c = chroma(p), o = chroma(q);
            if (c && o) asLeft.push(c), asOps.push(o);
          }
        const some = (l) => l.filter((_, i) => i % Math.ceil(l.length / 300) === 0);
        const [inLeft, inOps] = [some(asLeft), some(asOps)];
        const count = (img) => {
          const bg2 = img.at(vr0[0] + 4, vr0[1] + vr0[3] - 4);
          let all = 0, left = 0;
          for (let y = vr0[1] + 50; y < vr0[1] + vr0[3] - 30; y += 2)
            for (let x = vr0[0] + 10; x < vr0[0] + vr0[2] - 60; x += 2) {
              const px = img.at(x, y);
              if (Math.abs(px[0] - bg2[0]) + Math.abs(px[1] - bg2[1]) + Math.abs(px[2] - bg2[2]) < 24) continue;
              const c = chroma(px);
              if (!c) continue;
              all++;
              const l = Math.min(...inLeft.map((q) => dist(c, q)));
              if (l < 0.02 && l < Math.min(...inOps.map((q) => dist(c, q)))) left++;
            }
          return { all, left };
        };
        const offNow = count(movingOff), onThen = count(moving);
        check("M pressed mid-orbit: the next picture in the operations' colours (none of material left's)", asLeft.length > 100 && onThen.left > 100 && offNow.all > 500 && offNow.left === 0, JSON.stringify({ offNow, onThen, samples: asLeft.length, toRestOff: +differ(movingOff, restingOff).toFixed(4), toLeft: +differ(movingOff, resting).toFixed(4) }));
        // (back on, for the press below that turns it off)
        await key("m");
        await waitFor(() => read("window.__marcam.machining.state.exact?.uniforms.exLeftMode.value === 1"), "material left again", 10000).catch(() => {});
        // (the view back where it was, its home button, for the comparisons below)
        await camBack();
        // (the extents back to 0 to 0.5: its reset)
        await click("#leftBar [data-lb=reset]");
        await sleep(300);
        check("the colour bar's reset: 0 to 0.5 mm again", /0\.5/.test(await read("document.getElementById('leftBar')?.innerText || ''")), await read("document.getElementById('leftBar')?.innerText || ''"));
        // (Mar: "Always display the clear view", "also during playback") every frame while the
        // view orbits (a drag), zooms (the wheel) and plays (x1, x10): the exact stock the one
        // shown, at the view's own resolution, and no WebGL error (a draw the browser refused
        // went unnoticed once, until the GPU was reset over it). Recorded by the page as it draws
        // (it reads; it draws nothing).
        await read(`(() => { const m = window.__marcam.machining.state; const R = window.__everyRec = { frames: 0, exact: 0, coarse: 0, tiles: 0 }; window.__marcam.glErrors = []; window.__marcam.watchGl = true;
          const tick = () => { if (!window.__everyRec) return; const ex = m.exact; R.frames++; if (ex?.quad.visible && !(m.stockMesh?.visible)) R.exact++; if (m.stockMesh?.visible) R.tiles++; if ((ex?.shownScale ?? 1) < 0.999) R.coarse++; requestAnimationFrame(tick); }; requestAnimationFrame(tick); return true; })()`);
        const vr1 = await viewRect();
        const c1 = [vr1[0] + vr1[2] * 0.5, vr1[1] + vr1[3] * 0.55];
        await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: c1[0], y: c1[1] });
        await S("Input.dispatchMouseEvent", { type: "mousePressed", x: c1[0], y: c1[1], button: "left", clickCount: 1 });
        for (let i = 1; i <= 30; i++) {
          await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: c1[0] + 5 * i, y: c1[1] + 1 * i, button: "left", buttons: 1 });
          await sleep(16);
        }
        await S("Input.dispatchMouseEvent", { type: "mouseReleased", x: c1[0] + 150, y: c1[1] + 30, button: "left", clickCount: 1 });
        for (let i = 0; i < 12; i++) {
          await S("Input.dispatchMouseEvent", { type: "mouseWheel", x: c1[0], y: c1[1], deltaX: 0, deltaY: i < 6 ? -120 : 120 });
          await sleep(30);
        }
        const moveRec = await read("JSON.stringify(window.__everyRec)").then(JSON.parse);
        check("orbiting by a drag and zooming by the wheel: every frame the exact stock, at the view's resolution (none coarser, no tiles)", moveRec.frames > 20 && moveRec.exact === moveRec.frames && moveRec.coarse === 0 && moveRec.tiles === 0, JSON.stringify(moveRec));
        // playing, x1 then x10, from the start
        await read("(() => { window.__everyRec = { frames: 0, exact: 0, coarse: 0, tiles: 0 }; const m = window.__marcam.machining.state; const R = window.__everyRec; const tick = () => { if (window.__everyRec !== R) return; const ex = m.exact; if (m.playing) { R.frames++; if (ex?.quad.visible && !(m.stockMesh?.visible)) R.exact++; if (m.stockMesh?.visible) R.tiles++; if ((ex?.shownScale ?? 1) < 0.999) R.coarse++; } requestAnimationFrame(tick); }; requestAnimationFrame(tick); return true; })()");
        await read("(() => { const s = document.getElementById('simSpeed'); if (s) { s.value = '0'; s.dispatchEvent(new Event('input')); s.dispatchEvent(new Event('change')); } return true; })()");
        await click("#vtPlay");
        await waitFor(() => read("!!window.__marcam.machining.state.playing"), "playing", 60000).catch(() => {});
        await sleep(2500);
        await read("(() => { const s = document.getElementById('simSpeed'); if (s) { s.value = '1'; s.dispatchEvent(new Event('input')); s.dispatchEvent(new Event('change')); } return true; })()");
        await sleep(2500);
        if (await read("!!window.__marcam.machining.state.playing")) await click("#vtPlay").catch(() => {});
        const playRec = await read("JSON.stringify(window.__everyRec)").then(JSON.parse);
        check("playing (x1, then x10): every frame the exact stock, at the view's resolution", playRec.frames > 20 && playRec.exact === playRec.frames && playRec.coarse === 0 && playRec.tiles === 0, JSON.stringify(playRec));
        const glErrs = await read("(() => { window.__marcam.watchGl = false; window.__everyRec = null; return JSON.stringify(window.__marcam.glErrors || []); })()").then(JSON.parse);
        check("no WebGL error while it orbited, zoomed and played", glErrs.length === 0, JSON.stringify(glErrs.slice(0, 10)));
        if (await where("#simClose")) await click("#simClose");
        await settled();
        await camBack();
        // (the button looked for again where it is now, as a person's eye would: and said if it
        // moved, the view's toolbar shifting under the pointer being the app's fault)
        const leftBtn2 = (await where(".view-toggles button", "Material left")) || leftBtn;
        await drag(leftBtn2, leftBtn2, 1);
        const off = await drawnAgain(0);
        await sleep(300);
        const c = await shot("rest_sim_again");
        const pressed2 = await read("[...document.querySelectorAll('.view-toggles button')].find((b) => /Material left/.test(b.title))?.getAttribute('aria-pressed')");
        // (the same samples lit by the operations again: exactly the picture before, to the pixel)
        // (Mar: "allow it": up to 0.05% of the pixels, the GPU answering the same cast one of two ways)
        // (the stock's picture: not what is laid over it, the toolbar's buttons under the pointer,
        // the progress wheel)
        const over = await read(`(() => { const vis = ${VISIBLE}; const a = ${vr[2] * vr[3]}; return [...document.querySelectorAll('#view3d *')].filter((e) => e.tagName !== 'CANVAS' && vis(e)).map((e) => e.getBoundingClientRect()).filter((r) => r.width * r.height < 0.1 * a).map((r) => [r.left - 2, r.top - 2, r.right + 2, r.bottom + 2]); })()`);
        // (the ring's corner, gone by now or not: 22 px, 8 px in)
        over.push([vr[0], vr[1] + vr[3] - 36, vr[0] + 36, vr[1] + vr[3]]);
        const exactShare = (p, q) => {
          let d = 0, n = 0;
          for (let y = vr[1]; y < vr[1] + vr[3]; y += 1)
            for (let x = vr[0]; x < vr[0] + vr[2]; x += 1) {
              if (over.some((r) => x >= r[0] && x <= r[2] && y >= r[1] && y <= r[3])) continue;
              const u = p.at(x, y), w = q.at(x, y);
              n++;
              if (Math.abs(u[0] - w[0]) + Math.abs(u[1] - w[1]) + Math.abs(u[2] - w[2]) > 0) d++;
            }
          return n > 0.8 * vr[2] * vr[3] ? d / n : 1;
        };
        check("material left clicked again: the sim's stock in its operations' colours, exactly as before", !!off && pressed2 === "false" && differ(a, c) < 0.01 && exactShare(a, c) <= 0.0005, JSON.stringify({ off: !!off, pressed: pressed2, differ: +differ(a, c).toFixed(4), share: exactShare(a, c), at: leftBtn, now: leftBtn2, leftMode: await read("window.__marcam.machining.state.exact?.uniforms.exLeftMode.value") }));
        check("the view's toolbar where it was between the two presses (nothing above it grew a line)", Math.abs(leftBtn2[1] - leftBtn[1]) < 1, JSON.stringify({ at: leftBtn, now: leftBtn2 }));
        check("material left off: its colour bar gone", !(await read(`(() => { const vis = ${VISIBLE}; const b = document.getElementById('leftBar'); return !!b && vis(b); })()`)));
      }
      // (the toolpaths back on, all, for the sections after: the toggles are remembered)
      for (let i = 0; i < 3 && (await pathsMode()) !== "all"; i++) {
        const pb = await where(".view-toggles button[data-v=paths]");
        if (pb) await drag(pb, pb, 1);
        await sleep(300);
      }
    }
    await clean("the stock at rest and material left");
  }
  // ---------------------------------------------------------------- an operation added
  // (Mar: "adding a new operation will trigger a full toolpath regen when it shouldn't. should
  // only start generating the new toolpath") the knob as planned, an operation added in the
  // tree: it alone planned, the ones before replayed, their G-code the same
  if (want("the stock at rest, untouched")) {
    const before = await read("JSON.stringify({ n: (window.__marcam.state.result?.programs || []).length, ops: (() => { const t = window.__marcam.state.tree; const st = t?.doc?.setups?.find((x) => x.id === t.setup) || t?.doc?.setups?.[0]; return st?.operations?.length ?? -1; })(), gcode: (window.__marcam.state.result?.programs || []).map((p) => [p.name, (p.gcode || '').length, (p.gcode || '').slice(0, 2000)]) })").then(JSON.parse);
    const kind = await read("(() => { const s = document.getElementById('treeAddType'); const o = [...s.options].find((o) => /turning|face|contour|pocket/i.test(o.value)) || s.options[0]; s.value = o.value; s.dispatchEvent(new Event('change', { bubbles: true })); return o.value; })()");
    const t0 = Date.now();
    await read("(() => { window.__resBefore = window.__marcam.state.result; return true; })()");
    await click("#treeAdd");
    const added = await waitFor(() => read(`(() => { const t = window.__marcam.state.tree; const st = t?.doc?.setups?.find((x) => x.id === t.setup) || t?.doc?.setups?.[0]; return st?.operations?.length === ${before.ops + 1} && document.body.dataset.state === 'done' && window.__marcam.state.result !== window.__resBefore && window.__marcam.state.result?.plan_cache != null; })()`), "the operation added and planned", 240000 * SLACK).catch(() => false);
    await settled();
    const after = await read("JSON.stringify({ pc: window.__marcam.state.result?.plan_cache, gcode: (window.__marcam.state.result?.programs || []).map((p) => [p.name, (p.gcode || '').length, (p.gcode || '').slice(0, 2000)]) })").then(JSON.parse);
    const same = before.gcode.every(([name, len, head]) => after.gcode.some(([n2, l2, h2]) => n2 === name && h2 === head && (l2 === len || l2 > len)));
    check(`an operation added (${kind}): it alone planned, the ${before.ops} before it replayed, their G-code the same`, !!added && after.pc?.planned === 1 && after.pc?.reused === before.ops && same, JSON.stringify({ ms: Date.now() - t0, pc: after.pc, same, ops: before.ops }));
    await clean("an operation added");
  }
  // ---------------------------------------------------------------- NC exports
  // (Mar: "as Fusion") the knob's turning and its chamfer (two files) Ctrl-clicked in the tree,
  // + New under NC exports: one export of the two, named, written to its own file (this
  // browser has no file chooser for pages: downloaded); its line says in sync. The chamfer's
  // feed changed: the toolpaths update by themselves and the export's line says out of sync;
  // written again (its line's button): in sync.
  {
    const dl = mkdtempSync(join(tmpdir(), "marcam-eye-dl-"));
    await B("Browser.setDownloadBehavior", { behavior: "allow", downloadPath: dl });
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; const s = document.getElementById('example'); s.value = 'knob'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#loadExample");
    await settled();
    const ctrlClick = async (css, text) => {
      const p = await where(css, text);
      if (!p) throw new Error(`nothing visible to Ctrl-click: ${css} ${text ?? ""}`);
      await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: p[0], y: p[1], modifiers: 2 });
      await S("Input.dispatchMouseEvent", { type: "mousePressed", x: p[0], y: p[1], button: "left", clickCount: 1, modifiers: 2 });
      await S("Input.dispatchMouseEvent", { type: "mouseReleased", x: p[0], y: p[1], button: "left", clickCount: 1, modifiers: 2 });
    };
    await ctrlClick("#tree .tree-op .tree-label", "Rotary turning");
    await sleep(300);
    await ctrlClick("#tree .tree-op .tree-label", "V-bit flank chamfer");
    await sleep(300);
    const picked = await read("[...document.querySelectorAll('#tree .tree-op.sel .tree-label')].map((e) => e.textContent.trim().split(/\\s+op\\d/)[0])");
    check("NC exports: two operations of two files Ctrl-clicked, both shown picked", picked.length === 2, JSON.stringify(picked));
    // (Mar: "adding an nc export regenerates all the toolpaths"; the ops all showed "changed";
    // the new export not on the screen until the list was clicked) what the page shows meanwhile,
    // every change of it recorded: the exports' NC states, any operation's badge, the page busy
    const record = () => read(`(() => { const R = window.__expRec = { gen: [], pending: false, busy: false, result: window.__marcam.state.result, pc: JSON.stringify(window.__marcam.state.result?.plan_cache) };
      const look = () => { for (const e of document.querySelectorAll('#tree [data-exp-gen]')) { const k = e.className.replace('exp-gen', '').trim(); const last = R.gen[R.gen.length - 1]; if (last !== e.dataset.expGen + ':' + k) R.gen.push(e.dataset.expGen + ':' + k); } if ([...document.querySelectorAll('#tree .op-state')].some((e) => e.dataset.state === 'pending' || e.dataset.state === 'planning')) R.pending = true; if (document.body.dataset.state === 'busy') R.busy = true; };
      look(); window.__expObs?.disconnect(); window.__expObs = new MutationObserver(look); window.__expObs.observe(document.body, { subtree: true, childList: true, attributes: true, characterData: true }); return true; })()`);
    const recorded = () => read("(() => { window.__expObs?.disconnect(); const R = window.__expRec; return JSON.stringify({ gen: R.gen, pending: R.pending, busy: R.busy, sameResult: R.result === window.__marcam.state.result, pc: R.pc, pcNow: JSON.stringify(window.__marcam.state.result?.plan_cache), badges: [...document.querySelectorAll('#tree .op-state')].map((e) => e.dataset.state) }); })()").then(JSON.parse);
    const exportFp = (name) => read(`window.__marcam.state.result?.exports?.find((e) => e.name === ${JSON.stringify(name)})?.fingerprint || ''`);
    await click("#treeExports button", "New");
    await settled();
    const row = () => read(`(() => { const vis = ${VISIBLE}; const r = document.querySelector('#treeExports .tree-exp'); if (!r) return ''; r.scrollIntoView({ block: 'nearest' }); return vis(r) ? r.textContent.replace(/\\s+/g, ' ').trim() : ''; })()`);
    const pane = () => read(`(() => { const vis = ${VISIBLE}; const p = document.getElementById('exportPane'); if (!p) return ''; p.scrollIntoView({ block: 'nearest' }); return vis(document.getElementById('expStatus')) ? p.textContent.replace(/\\s+/g, ' ').trim() : ''; })()`);
    const r1 = await row();
    const p1 = await pane();
    check("NC exports: + New makes an export of the two, its line under the files (not written), its details beside", /\b2 ops\b/.test(r1) && /not written/.test(r1) && /Not written yet/.test(p1) && /Rotary turning/.test(p1), JSON.stringify({ r1, p1: p1.slice(0, 200) }));
    // (Mar, 2026-12-07: "NC export names should default to the name of the operation with an appended
    // number if not a unique name. They should be prepended with index for the order of the NC files.
    // The middle field should be the T# index. so like 1-T1-Facing") its place, its tools, its first
    // operation
    const names1 = await read("[...document.querySelectorAll('#treeExports .tree-exp')].map((r) => r.dataset.export)");
    check("NC exports: + New names it by its place, its tools and its first operation (1-T1+T2-Rotary_turning)", names1.length === 1 && names1[0] === "1-T1+T2-Rotary_turning" && r1.includes("1-T1+T2-Rotary_turning"), JSON.stringify({ names1, r1 }));
    // (a second export, of every operation: the project is the one planned now, as a person's
    // own project is; the first edit above wrote the example, a 0.1 job, as 0.2)
    await click("#tree .tree-setuphead .tree-label[data-act=setup]");
    await settled();
    await record();
    const rows0 = await read("document.querySelectorAll('#treeExports .tree-exp').length");
    await click("#treeExports button", "New");
    // (looked at as it is once it has come, before anything else is clicked or scrolled)
    // (within a second, nothing else done meanwhile: Mar's new export showed only after the list
    // was clicked)
    const t1 = Date.now();
    const came = await waitFor(() => read(`document.querySelectorAll('#treeExports .tree-exp').length === ${rows0 + 1}`), "the new export's line", 1000).then(() => true, () => false);
    const cameMs = Date.now() - t1;
    const seen = await read(`(() => { const r = [...document.querySelectorAll('#treeExports .tree-exp')].pop(); if (!r) return 'none'; const b = r.querySelector('.tree-label').getBoundingClientRect(); const h = document.elementFromPoint(b.left + b.width / 2, b.top + b.height / 2); return h && r.contains(h) ? r.dataset.export : 'hidden ' + r.dataset.export + ' at ' + Math.round(b.top); })()`);
    await waitFor(() => read("[...document.querySelectorAll('#tree [data-exp-gen]')].every((e) => e.classList.contains('ready'))"), "the export's G-code ready", 60000).catch(() => {});
    const addRec = await recorded();
    const name1 = seen.replace(/^hidden /, "").split(" ")[0];
    check("NC exports: a second export, of every operation, its first one's name taken: numbered (2-T1+T2-Rotary_turning-2)", name1 === "2-T1+T2-Rotary_turning-2", name1);
    check("NC exports: + New: the new export on the screen within a second, nothing else clicked or scrolled", came && seen !== "none" && !/^hidden/.test(seen), `${seen}; ${came ? `came in ${cameMs} ms` : "not there after 1 s"}`);
    check("NC exports: + New planned nothing: no Generate (the same results, the page never busy), no operation marked changed", addRec.sameResult && !addRec.busy && !addRec.pending && addRec.pc === addRec.pcNow && addRec.badges.every((b) => b === "planned"), JSON.stringify(addRec));
    check("NC exports: + New: its G-code seen generating, then ready", addRec.gen.some((x) => x === name1 + ":generating") && addRec.gen.filter((x) => x.startsWith(name1 + ":")).pop() === name1 + ":ready", JSON.stringify(addRec.gen));
    // one of its operations unticked in its details, and ticked again: its G-code alone made again
    const fp0 = await exportFp(name1);
    await record();
    await click("#expOps input[type=checkbox]");
    // (its G-code made again: the export's own, the rows ready again)
    await waitFor(async () => (await exportFp(name1)) !== fp0 && (await read("[...document.querySelectorAll('#tree [data-exp-gen]')].every((e) => e.classList.contains('ready'))")), "its G-code made again", 10000).catch(() => {});
    const fp1 = await exportFp(name1);
    const tickRec = await recorded();
    check("NC exports: an operation unticked in an export: nothing planned, no operation marked changed, its G-code made again", tickRec.sameResult && !tickRec.busy && !tickRec.pending && tickRec.badges.every((b) => b === "planned") && !!fp1 && fp1 !== fp0 && tickRec.gen.some((x) => /:generating$/.test(x)), JSON.stringify({ tickRec, fp0, fp1 }));
    await click("#expOps input[type=checkbox]");
    await waitFor(async () => (await exportFp(name1)) === fp0, "ticked again", 60000).catch(() => {});
    check("NC exports: ticked again: its G-code as before", (await exportFp(name1)) === fp0, fp0);
    // the second export deleted: nothing planned either
    await record();
    await click("#expDelete");
    await sleep(800);
    const delRec = await recorded();
    check("NC exports: an export deleted: nothing planned, no operation marked changed", delRec.sameResult && !delRec.busy && !delRec.pending && delRec.badges.every((b) => b === "planned"), JSON.stringify(delRec));
    // (the first one's details again, for what follows)
    await click("#treeExports .tree-exp .tree-label");
    await settled();
    const p1b = await pane();
    check("NC exports: the first export's details shown again", /Rotary turning/.test(p1b), p1b.slice(0, 120));
    // its name typed, as a person renames it
    await click("#expName");
    await key("a", 2);
    for (const ch of "knob_turn_chamfer") await type(ch);
    await key("Tab");
    await settled();
    const r2 = await row();
    check("NC exports: renamed by typing its name", /knob_turn_chamfer\.nc/.test(r2), r2);
    await click("#expWrite");
    const file = await waitFor(() => readdirSync(dl).find((f) => /^knob_turn_chamfer.*\.nc$/.test(f) && !f.endsWith(".crdownload")), "the export's file", 60000).catch(() => null);
    const text = file ? readFileSync(join(dl, file), "utf8") : "";
    await settled();
    const r3 = await row();
    check("NC exports: Write saves knob_turn_chamfer.nc, the turning (T1) then the chamfer (T2) in it", file === "knob_turn_chamfer.nc" && text.startsWith("(knob_turn_chamfer)") && /T1 M6/.test(text) && /T2 M6/.test(text) && text.indexOf("T1 M6") < text.indexOf("T2 M6") && !/knurl/i.test(text), JSON.stringify({ file, lines: text.split("\n").length }));
    // (Mar's impeller on the Z1: no Y word in the file, cut beside the part) after each tool
    // change the file writes X, Y, Z and A before its first cut
    const placed = (() => {
      const out = [];
      let seen = null;
      for (const l of text.split("\n")) {
        const c = l.split("(")[0].trim();
        if (/^T[0-9]+ M6\b/.test(c)) { seen = new Set(); continue; }
        if (!seen) continue;
        if (/^G[123]\b/.test(c)) { out.push([...seen].sort().join("")); seen = null; continue; }
        for (const m of c.matchAll(/([XYZA])-?[0-9.]/g)) seen.add(m[1]);
      }
      return out;
    })();
    check("NC exports: the written file says X, Y, Z and A after each tool change, before it cuts", placed.length === 2 && placed.every((s) => s === "AXYZ"), JSON.stringify(placed));
    check("NC exports: once written its line says in sync",/in sync/.test(r3) && !/out of sync/.test(r3), r3);
    // the chamfer's feed changed: planned again by itself, the export's file is now out of date
    await click("#tree .tree-op .tree-label", "V-bit flank chamfer");
    await sleep(500);
    await record();
    await click("#opForm input[name=feed]");
    await key("a", 2);
    for (const ch of "260") await type(ch);
    await key("Tab");
    await settled();
    await waitFor(() => read("[...document.querySelectorAll('#tree .op-state')].every((e) => e.dataset.state === 'planned') && document.querySelector('#tree [data-exp-gen]')?.classList.contains('ready')"), "planned again", 120000).catch(() => {});
    const editRec = await recorded();
    check("NC exports: an operation's feed changed: its badge went changed, then planned (✓) by itself; the export's G-code waited, then ready", editRec.pending && editRec.badges.every((b) => b === "planned") && editRec.gen.some((x) => /:(waiting|generating)$/.test(x)) && /:ready$/.test(editRec.gen[editRec.gen.length - 1] || ""), JSON.stringify(editRec));
    await waitFor(async () => /out of sync/.test(await row()), "out of sync", 60000).catch(() => {});
    const r4 = await row();
    check("NC exports: the chamfer's feed changed, the toolpaths updated by themselves: its line says out of sync", /out of sync/.test(r4), r4);
    // (12-14, a survey ship's gate: once the file written again never came, the line in sync: the page
    // had written it. Chrome writes a download of the same name over the file there, by replacing
    // it, which on Windows fails when something holds the old file then, a virus scan of the new
    // file just written say) written again into a folder of its own, nothing there to replace; and
    // what Chrome said of the download, should it not come
    const dl2 = mkdtempSync(join(tmpdir(), "marcam-eye-dl-"));
    await B("Browser.setDownloadBehavior", { behavior: "allow", downloadPath: dl2, eventsEnabled: true });
    const ev0 = events.length;
    await click("#treeExports .tree-exp button[data-act=writeexp]");
    const newer = () => readdirSync(dl2).filter((f) => /^knob_turn_chamfer.*\.nc$/.test(f)).map((f) => [f, readFileSync(join(dl2, f), "utf8")]).find(([, t]) => t && t !== text);
    const [file2, text2] = (await waitFor(newer, "the file written again", 60000).catch(() => null)) || [null, ""];
    await settled();
    const r5 = await row();
    const said = text2 ? undefined : events.slice(ev0).filter((e) => /^Browser\.download/.test(e.method)).map((e) => e.params.state || e.params.suggestedFilename || e.method).slice(-6);
    check("NC exports: written again from its line: the file changed, in sync again", !!text2 && text2 !== text && /in sync/.test(r5) && !/out of sync/.test(r5), JSON.stringify({ file2, r5, said }));
    await B("Browser.setDownloadBehavior", { behavior: "allow", downloadPath: dl });
    rmSync(dl2, { recursive: true, force: true });
    await shot("nc_exports");
    await clean("NC exports");
  }
  // ---------------------------------------------------------------- NC exports dragged into another order
  // (Mar, 2026-12-30: "need to have a way to reorder NC exports by drag and drop") the knob with an
  // export of each of three operations, the first written: the last one's line dragged with the real
  // mouse above the first (Escape first: nothing moves), a feed's plan landing while it is held; the
  // drop line, the order, the numbers in the default names, the file written under the old number
  // said out of sync and left as it was, the operations planned in the new order; Alt+Down; a typed name kept; Undo; saved
  // and opened again. Then tests/fixtures/rest_export: what the facing cuts follows
  // where the pocket's export is
  if (want("NC exports dragged into another order")) {
    const dl = mkdtempSync(join(tmpdir(), "marcam-eye-exp-"));
    await B("Browser.setDownloadBehavior", { behavior: "allow", downloadPath: dl });
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; const s = document.getElementById('example'); s.value = 'knob'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#loadExample");
    await settled();
    const lines = () => read(`[...document.querySelectorAll('#treeExports .tree-exp')].map((r) => ({ name: r.dataset.export, text: r.querySelector('.tree-label').textContent.trim().split(/\\s/)[0], state: r.querySelector('.exp-state').textContent, why: r.querySelector('.exp-state').title, gen: r.querySelector('.exp-gen').className.replace('exp-gen', '').trim() }))`);
    const names = async () => (await lines()).map((l) => l.name);
    const inProject = () => read("(JSON.parse(document.getElementById('job').value).setups[0].exports || []).map((e) => ({ name: e.name, ops: e.operations }))");
    const ready = () => waitFor(() => read("window.__marcam.planIdle() && [...document.querySelectorAll('#tree [data-exp-gen]')].every((e) => /ready|error/.test(e.className))"), "the exports' G-code made", 60000 * SLACK).catch(() => {});
    const lineAt = (name, frac) => read(`(() => { const r0 = [...document.querySelectorAll('#treeExports .tree-exp')].find((e) => e.dataset.export === ${JSON.stringify(name)}); r0.scrollIntoView({ block: 'nearest' }); const r = r0.querySelector('.tree-label').getBoundingClientRect(), b = r0.getBoundingClientRect(); return [Math.round(r.left + 30), Math.round(b.top + b.height * ${frac})]; })()`);
    const marks = () => read("[...document.querySelectorAll('#tree .drop-before, #tree .drop-after')].map((e) => e.dataset.export + ':' + (e.classList.contains('drop-before') ? 'before' : 'after')).join()");
    const faded = () => read("[...document.querySelectorAll('#tree .tree-exp')].filter((e) => +getComputedStyle(e).opacity < 1).map((e) => e.dataset.export).join()");
    /** Export `name`'s line pressed and dragged over `over`'s (`frac` down it), `held()` done there,
     *  then dropped, or let go with Escape. */
    const dragExport = async (name, over, frac, { held = null, escape = false } = {}) => {
      const from = await lineAt(name, 0.5);
      const t0 = events.length;
      await S("Input.setInterceptDrags", { enabled: true });
      await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: from[0], y: from[1] });
      await sleep(50);
      await S("Input.dispatchMouseEvent", { type: "mousePressed", x: from[0], y: from[1], button: "left", buttons: 1, clickCount: 1 });
      let data = null;
      for (let i = 1; i <= 8 && !data; i++) {
        await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: from[0] + i * 3, y: from[1] + i, button: "left", buttons: 1 });
        await sleep(40);
        data = events.slice(t0).find((e) => e.method === "Input.dragIntercepted")?.params.data || null;
      }
      let to = await lineAt(over, frac);
      const out = { started: !!data };
      if (data) {
        await S("Input.dispatchDragEvent", { type: "dragEnter", x: from[0], y: from[1], data });
        for (let i = 1; i <= 8; i++) await S("Input.dispatchDragEvent", { type: "dragOver", x: from[0] + ((to[0] - from[0]) * i) / 8, y: from[1] + ((to[1] - from[1]) * i) / 8, data });
        if (held) await held();
        // (the line where it is by now, as a person sees it: the list gets shorter or longer as the
        // operation's form under it is drawn; over a line come to anew the first is its dragenter
        // only, and held still a mouse's go on)
        const was = to;
        to = await lineAt(over, frac);
        if (was[1] !== to[1]) out.shifted = to[1] - was[1];
        const over3 = async () => {
          for (let i = 0; i < 3; i++) {
            await S("Input.dispatchDragEvent", { type: "dragOver", x: to[0], y: to[1], data });
            await sleep(60);
          }
        };
        await over3();
        Object.assign(out, { marks: await marks(), faded: await faded() });
        await shot(escape ? "exports_drag_escape" : "exports_drag");
        await over3();
        await S("Input.dispatchDragEvent", { type: escape ? "dragCancel" : "drop", x: to[0], y: to[1], data });
      }
      await S("Input.dispatchMouseEvent", { type: "mouseReleased", x: to[0], y: to[1], button: "left", clickCount: 1 });
      await S("Input.setInterceptDrags", { enabled: false });
      return out;
    };
    // an export of each of the first three operations
    const ops = await read("[...document.querySelectorAll('#tree .tree-op')].slice(0, 3).map((e) => e.dataset.op)");
    for (const op of ops) {
      await click(`#tree .tree-op[data-op="${op}"] .tree-label`);
      await sleep(300);
      await click("#treeExports button", "New");
      await sleep(600);
    }
    await settled();
    await ready();
    const n0 = await names();
    const tail = (n) => n.replace(/^\d+/, "");
    check("NC exports' order: an export of each of three operations, numbered 1, 2, 3", n0.length === 3 && n0.every((n, i) => n.startsWith(`${i + 1}-T`)), JSON.stringify(n0));
    await click(`#treeExports .tree-exp[data-export="${n0[0]}"] button[data-act=writeexp]`);
    const file = join(dl, `${n0[0]}.nc`);
    await waitFor(() => existsSync(file), "the first export's file", 60000 * SLACK).catch(() => {});
    await settled();
    const written = existsSync(file) ? readFileSync(file, "utf8") : "";
    const l0 = await lines();
    check("NC exports' order: the first written: in sync", /✓ in sync/.test(l0[0].state) && written.startsWith(`(${n0[0]})`), JSON.stringify(l0[0]));
    await shot("exports_before");
    // let go with Escape: nothing moves
    const esc = await dragExport(n0[2], n0[0], 0.2, { escape: true });
    await sleep(500);
    check("NC exports' order: the last line dragged over the first's upper half: the drop line above it, the line held faded; Escape: no line left, nothing moved",
      esc.started && esc.marks === `${n0[0]}:before` && esc.faded === n0[2] && (await marks()) === "" && (await faded()) === "" && (await names()).join() === n0.join(), JSON.stringify(esc));
    // the last one's details open, its line dragged above the first
    await click(`#treeExports .tree-exp[data-export="${n0[2]}"] .tree-label`);
    await sleep(500);
    check("NC exports' order: a plain click on a line still opens its details", (await read("document.getElementById('expName')?.value")) === n0[2]);
    await read("window.__was = window.__marcam.state.result; true");
    const d1 = await dragExport(n0[2], n0[0], 0.2);
    await sleep(300);
    await ready();
    const want1 = [n0[2], n0[0], n0[1]].map((n, i) => `${i + 1}${tail(n)}`);
    const l1 = await lines();
    const p1 = await inProject();
    check("NC exports' order: dropped: it is first, in the list and in the project, each with its own operation, the names numbered by their new places",
      d1.started && d1.marks === `${n0[0]}:before` && l1.map((l) => l.name).join() === want1.join() && l1.every((l) => l.text === `${l.name}.nc`) && JSON.stringify(p1) === JSON.stringify(want1.map((name, i) => ({ name, ops: [[ops[2], ops[0], ops[1]][i]] }))), JSON.stringify({ d1, l1: l1.map((l) => l.name), p1 }));
    check("NC exports' order: the operations planned in the exports' new order; every export's G-code ready under its new name", (await read(`window.__was !== window.__marcam.state.result && window.__marcam.state.result.programs.slice(0, 3).map((p) => p.name).join() === ${JSON.stringify(want1.join())}`)) && (await read("[...document.querySelectorAll('#tree .op-state')].every((e) => e.dataset.state === 'planned')")) && l1.every((l) => l.gen === "ready") && (await read("window.__marcam.state.result.exports.every((e) => e.gcode.startsWith('(' + e.name + ')'))")), JSON.stringify(l1.map((l) => l.gen)));
    check("NC exports' order: the one written says out of sync, and under which name it was written; the file is as it was, no other file",
      /out of sync/.test(l1[1].state) && l1[1].why.includes(`as ${n0[0]}.`) && l1[1].why.includes(`as ${want1[1]}.`) && /not written/.test(l1[0].state) && readFileSync(file, "utf8") === written && readdirSync(dl).length === 1, JSON.stringify({ l: l1[1], files: readdirSync(dl) }));
    check("NC exports' order: the details stay open on the export moved, its new name in them", (await read("document.getElementById('expName')?.value")) === want1[0]);
    await shot("exports_after");
    // written again: a file of its new name, beside the old one
    await click(`#treeExports .tree-exp[data-export="${want1[1]}"] button[data-act=writeexp]`);
    const file2 = join(dl, `${want1[1]}.nc`);
    await waitFor(() => existsSync(file2), "the file of its new name", 60000 * SLACK).catch(() => {});
    await settled();
    check("NC exports' order: written again: a file of the new name, in sync; the old file still as it was", existsSync(file2) && readFileSync(file2, "utf8").startsWith(`(${want1[1]})`) && /✓ in sync/.test((await lines())[1].state) && readFileSync(file, "utf8") === written, JSON.stringify(readdirSync(dl)));
    // the keyboard, as with an operation: the line clicked, Alt+Down
    await click(`#treeExports .tree-exp[data-export="${want1[0]}"] .tree-label`);
    await sleep(300);
    await key("ArrowDown", 1);
    await sleep(500);
    await ready();
    const n2 = await names();
    const back2 = [n0[0], n0[2], n0[1]].map((n, i) => `${i + 1}${tail(n)}`);
    check("NC exports' order: Alt+Down moves the open one a place down", n2.join() === back2.join() && (await read("document.getElementById('expName')?.value")) === back2[1], JSON.stringify(n2));
    // a typed name, then moved: kept
    await click("#expName");
    await key("a", 2);
    for (const ch of "7-T1-mine") await type(ch);
    await key("Tab");
    await settled();
    // (a feed changed, its plan landing while the line is held: the drag goes on)
    await click(`#tree .tree-op[data-op="${ops[2]}"] .tree-label`);
    await sleep(500);
    // (each plan sent to the engine `ms` late from here on the page: one long enough to be worked under)
    const slowPlans = (ms) => read(`(() => { const post = Worker.prototype.postMessage; Worker.prototype.postMessage = function (m, ...rest) { if (m?.cmd === 'planAndPost') setTimeout(() => post.call(this, m, ...rest), ${ms}); else post.call(this, m, ...rest); }; return true; })()`);
    await slowPlans(3000);
    const feed = async (v) => {
      await click("#opForm input[name=feed]");
      await key("a", 2);
      for (const ch of v) await type(ch);
      await read("window.__was = window.__marcam.state.result; true");
      await key("Tab");
    };
    const held = () => waitFor(() => read("window.__was !== window.__marcam.state.result && window.__marcam.planIdle()"), "the plan landed under the drag", 60000).then(() => sleep(1000));
    await feed("332");
    const e3 = await dragExport("7-T1-mine", back2[2], 0.8, { held, escape: true });
    await sleep(500);
    check("NC exports' order: Escape after a plan landed under the drag: no line left, none faded, nothing moved", e3.started && e3.faded === "7-T1-mine" && (await marks()) === "" && (await faded()) === "" && (await names()).join() === [back2[0], "7-T1-mine", back2[2]].join(), JSON.stringify({ e3, marks: await marks(), faded: await faded() }));
    await feed("333");
    const d3 = await dragExport("7-T1-mine", back2[2], 0.8, { held });
    await settled();
    await ready();
    const n3 = await names();
    const want3 = [`1${tail(n0[0])}`, `2${tail(n0[1])}`, "7-T1-mine"];
    check("NC exports' order: a plan landing while a line is held: the drop line and the faded line still there, the drop still works, the feed kept",
      d3.started && d3.marks === `${back2[2]}:after` && d3.faded === "7-T1-mine" && n3.join() === want3.join() && (await read(`JSON.parse(document.getElementById('job').value).setups[0].operations.find((o) => o.id === ${JSON.stringify(ops[2])}).feed`)) === 333, JSON.stringify({ d3, n3 }));
    check("NC exports' order: a name the person typed stays as typed, the others numbered by their places", n3[2] === "7-T1-mine" && n3[1].startsWith("2-"), JSON.stringify(n3));
    await key("z", 2);
    await settled();
    await ready();
    const undone = await names();
    await key("z", 10);
    await settled();
    await ready();
    const redone = await names();
    check("NC exports' order: Ctrl+Z puts the order and the names back, Ctrl+Shift+Z moves it again", undone.join() === [back2[0], "7-T1-mine", back2[2]].join() && redone.join() === want3.join(), JSON.stringify({ undone, redone }));
    // saved, opened in a fresh page
    await read("(() => { window.prompt = () => 'exports-order'; return true; })()");
    await click("#menuFile > summary");
    await sleep(200);
    await click("#projectSaveAs");
    const saved = join(dl, "exports-order.marcam");
    await waitFor(() => existsSync(saved), "the project saved", 30000 * SLACK);
    await sleep(500);
    const openFile = async (f, n) => {
      await S("Page.navigate", { url });
      await appUp();
      await sleep(1000);
      await read("window.confirm = () => true");
      const doc = await S("DOM.getDocument");
      const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
      await S("DOM.setFileInputFiles", { files: [f], nodeId });
      await waitFor(() => read(`document.querySelectorAll('#treeExports .tree-exp').length === ${n}`), "the project opened", 120000 * SLACK);
      await settled();
      await ready();
    };
    await openFile(saved, 3);
    check("NC exports' order: saved and opened again: the same order and names", (await names()).join() === want3.join(), JSON.stringify(await names()));
    await dragExport(want3[1], want3[0], 0.2);
    await sleep(500);
    await ready();
    check("NC exports' order: opened again, dragged: numbered still, the typed name still kept", (await names()).join() === [`1${tail(n0[1])}`, `2${tail(n0[0])}`, "7-T1-mine"].join(), JSON.stringify(await names()));
    // written while a plan runs, and moved meanwhile: the file has the name it has then
    const w0 = await names();
    await click(`#tree .tree-op[data-op="${ops[2]}"] .tree-label`);
    await sleep(500);
    const had = readdirSync(dl);
    await slowPlans(8000);
    await feed("334");
    await waitFor(() => read("!window.__marcam.planIdle()"), "the plan asked for", 10000);
    await click(`#treeExports .tree-exp[data-export="${w0[0]}"] button[data-act=writeexp]`);
    // (held at the list's lower edge, it scrolls along: let go under the last line, it goes where the
    // drop line is)
    const d4 = await dragExport(w0[0], w0[1], 0.8);
    const early = readdirSync(dl).length - had.length;
    const fresh = () => readdirSync(dl).filter((f) => !had.includes(f) && f.endsWith(".nc"));
    await waitFor(() => fresh().length, "the file written meanwhile", 120000 * SLACK).catch(() => {});
    await settled();
    const f4 = fresh();
    check("NC exports' order: written as a plan runs and moved meanwhile: one file, under the name it has then, in sync", early === 0 && f4.join() === `2${tail(w0[0])}.nc` && (await names())[1] === `2${tail(w0[0])}` && /✓ in sync/.test((await lines())[1].state) && readFileSync(join(dl, f4[0]), "utf8").startsWith(`(${f4[0].replace(/( \(\d+\))?\.nc$/, "")})`) && f4[0].includes(tail(w0[0])), JSON.stringify({ d4, early, f4, w0, now: await names() }));
    await clean("NC exports' order");
    // the order counts: the facing skips what the pocket cleared, where the pocket's export is before it
    await openFile(join(testsDir, "..", "..", "tests", "fixtures", "rest_export", "rest_export.marcam.toml"), 3);
    const long = () => read("Object.fromEntries(window.__marcam.state.result.exports.map((e) => [e.name, e.lines]))");
    const r0 = await lines(), c0 = await long();
    await dragExport("2-pocket", "1-facing-alone", 0.2);
    await sleep(300);
    await ready();
    const r1 = await lines(), c1 = await long();
    check("NC exports' order: the facing's export first: it faces all of the plate; the pocket's dragged before it: it skips what the pocket cleared; all ready",
      r1.map((l) => l.name).join() === "2-pocket,1-facing-alone,3-facing-after" && [...r0, ...r1].every((l) => l.gen === "ready" && !/⚠/.test(l.state)) && c0["1-facing-alone"] !== c1["1-facing-alone"] && c0["2-pocket"] === c1["2-pocket"], JSON.stringify({ r0, c0, r1, c1 }));
    await dragExport("2-pocket", "3-facing-after", 0.8);
    // (the list drawn in the new order first: aimed at before, the click came down on the line there since)
    const t2 = Date.now();
    await waitFor(async () => (await names()).join() === "1-facing-alone,3-facing-after,2-pocket", "the list in its new order", 10000 * SLACK);
    const drawn = Date.now() - t2;
    // (written at once after a drop: what is cut in the new order, never the G-code of the order before)
    await click("#treeExports .tree-exp[data-export='3-facing-after'] button[data-act=writeexp]");
    await waitFor(() => readdirSync(dl).some((f) => f === "3-facing-after.nc"), "the facing written", 60000 * SLACK).catch(() => {});
    await ready();
    const r2 = await lines(), c2 = await long();
    const wrote = readdirSync(dl).includes("3-facing-after.nc") ? readFileSync(join(dl, "3-facing-after.nc"), "utf8") : "";
    check("NC exports' order: the pocket's dragged last: the facing faces all of it again, and so does its file written at once after the drop",
      r2.map((l) => l.name).join() === "1-facing-alone,3-facing-after,2-pocket" && r2.every((l) => l.gen === "ready") && JSON.stringify(c2["1-facing-alone"]) === JSON.stringify(c0["1-facing-alone"]) && wrote === (await read("window.__marcam.state.result.exports.find((e) => e.name === '3-facing-after').gcode")), JSON.stringify({ drawn, r2, c2, files: readdirSync(dl) }));
    await B("Browser.setDownloadBehavior", { behavior: "default" });
    rmSync(dl, { recursive: true, force: true });
  }
  // ---------------------------------------------------------------- export all NC
  // (Mar, 2027-01-01: "there needs to be an 'export all NC' button. and an option to export for all
  // setups and a way to export per setup") tests/fixtures/export_all: three setups, two with an export
  // of the same name, one export that is refused, one with a rapid through the stock. Every setup's in
  // one zip (this browser writes no files of its own), byte for byte what each one's ⤓ then writes;
  // one setup's from the choice beside the button and from its line; a paused operation's left out;
  // then into a folder (the browser's own folder kept for a page stands in for the one its chooser
  // gives, as a test cannot drive that one)
  if (want("export all NC")) {
    const dl = mkdtempSync(join(tmpdir(), "marcam-eye-all-"));
    await B("Browser.setDownloadBehavior", { behavior: "allow", downloadPath: dl });
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("window.confirm = () => true");
    const doc = await S("DOM.getDocument");
    const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
    await S("DOM.setFileInputFiles", { files: [join(testsDir, "..", "..", "tests", "fixtures", "export_all.marcam.toml")], nodeId });
    await projectOpened(2);
    await settled();
    const plans = () => read("window.__marcam.calls.planAndPost || 0");
    const status = () => read("document.getElementById('status').textContent");
    const over = () => waitFor(() => read("document.getElementById('exportAll')?.textContent === 'Export all NC' && document.body.dataset.state !== 'busy'"), "the export over", 120000 * SLACK);
    const dialog = (id) => waitFor(() => read(`(() => { const d = document.getElementById('${id}'); return d?.open ? d.innerText : null; })()`), `the dialog ${id}`, 60000 * SLACK).catch(() => null);
    const answer = async (id, text) => {
      await click(`#${id} button`, text);
      await waitFor(() => read(`!document.getElementById('${id}')?.open`), `${id} closed`, 10000);
    };
    const show = async (id) => {
      await click(`#tree .tree-setup[data-setup="${id}"] > .tree-setuphead .tree-label`);
      await waitFor(() => read(`window.__marcam.state.result?.setupId === '${id}' && window.__marcam.planIdle()`), `setup ${id} planned`, 60000 * SLACK);
      await settled();
    };
    const states = () => read("Object.fromEntries([...document.querySelectorAll('#treeExports .tree-exp')].map((r) => [r.dataset.export, r.querySelector('.exp-state').textContent]))");
    /** The next file downloaded, whole. */
    const downloaded = async (act) => {
      const had = new Set(readdirSync(dl));
      await act();
      const f = await waitFor(() => readdirSync(dl).find((x) => !had.has(x) && !/\.crdownload$|^\./.test(x)), "the file saved", 60000 * SLACK);
      await sleep(300);
      const bytes = readFileSync(join(dl, f));
      rmSync(join(dl, f));
      return { f, bytes };
    };
    // (opened, the setup's name is ready to be typed: the panel is scrolled to it)
    await read("document.getElementById('tree').scrollIntoView({ block: 'start' })");
    const look = await read(`(() => { const b = document.getElementById('exportAll'), r = b.getBoundingClientRect(); return { text: b.textContent, seen: r.width > 0 && r.top >= 0 && r.bottom <= innerHeight && document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2) === b, of: [...document.getElementById('exportAllOf').options].map((o) => o.text), lines: document.querySelectorAll('#tree .setup-exp').length }; })()`);
    check("export all NC: the button in sight, All setups or one of them beside it, one of its own on each setup's line",
      look.text === "Export all NC" && look.seen && look.of.join() === "All setups,Top side,Flip,4th axis" && look.lines === 3, JSON.stringify(look));
    await shot("export_all");

    // the 4th axis shown and simulated, then the first setup again; Flip never shown
    await show("rotary1");
    await waitFor(() => read("window.__marcam.rapidsOf(null).ops.length > 0"), "the rapid found", 120000 * SLACK);
    await show("vise1");
    const p0 = await plans();
    await click("#exportAll");
    const asked = await dialog("rapidsDialog");
    await shot("export_all_rapids");
    const all = await downloaded(() => answer("rapidsDialog", "Continue"));
    const report = await dialog("exportReport");
    await shot("export_all_report");
    const zip = zipEntries(all.bytes);
    const p1 = await plans();
    check("export all NC: the rapid through the stock found when the 4th axis was shown is asked about, its file and operation named", /4th_axis\/1-T1-Groove\.nc, Groove \(op1\): 1 rapid/.test(asked || ""), asked);
    check("export all NC: one zip, a folder for each setup, the two 1-T1-Pocket apart, the refused one not in it",
      all.f === "export_all_nc.zip" && [...zip.keys()].join() === "Top_side/1-T1-Pocket.nc,Top_side/2-T1-Facing.nc,Flip/1-T1-Pocket.nc,4th_axis/1-T1-Groove.nc,4th_axis/2-T1-Clean_pass.nc" && !zip.get("Top_side/1-T1-Pocket.nc").equals(zip.get("Flip/1-T1-Pocket.nc")), JSON.stringify([all.f, ...zip.keys()]));
    check("export all NC: what was not written is said, with why, and what was", /Wrote 5 of 6 NC files/.test(report || "") && /Flip\/1-facing-alone\.nc: face2 skips what slot2 cleared/.test(report || "") && /✓ Flip\/1-T1-Pocket\.nc/.test(report || ""), report);
    check("export all NC: only the setup never shown was planned, once; the one shown stays", p1 - p0 === 1 && (await read("window.__marcam.tree.state.setup")) === "vise1", `${p1 - p0} plan(s)`);
    await answer("exportReport", "Close");
    await over();

    // in sync, each; and each one's own ⤓ writes the same bytes
    const same = [], sync = [];
    for (const [id, dir] of [["vise1", "Top_side"], ["vise2", "Flip"], ["rotary1", "4th_axis"]]) {
      if (id !== "vise1") await show(id);
      const st = await states();
      for (const name of Object.keys(st)) {
        sync.push(`${dir}/${name}: ${st[name]}`);
        if (name === "1-facing-alone") continue;
        const one = await downloaded(async () => {
          await click(`#treeExports .tree-exp[data-export="${name}"] button[data-act=writeexp]`);
          if (name === "1-T1-Groove" && (await dialog("rapidsDialog"))) await answer("rapidsDialog", "Continue");
        });
        same.push(one.bytes.equals(zip.get(`${dir}/${name}.nc`)) && one.bytes.length > 50);
        await settled();
      }
    }
    check("export all NC: every file written says in sync on its line, the other not written", sync.length === 6 && sync.filter((x) => /✓ in sync/.test(x)).length === 5 && /not written/.test(sync.find((x) => /facing-alone/.test(x))), JSON.stringify(sync));
    check("export all NC: each file is byte for byte what that export's own ⤓ writes", same.length === 5 && same.every(Boolean), JSON.stringify(same));

    // one setup: from its line, then from the choice beside the button
    await show("vise1");
    const p2 = await plans();
    const top = await downloaded(() => click(`#tree .tree-setup[data-setup="vise1"] .setup-exp`));
    await over();
    check("export all NC: a setup's own ⤓: that setup's files only, nothing planned, no dialog when all are written",
      top.f === "export_all_Top_side_nc.zip" && [...zipEntries(top.bytes).keys()].join() === "Top_side/1-T1-Pocket.nc,Top_side/2-T1-Facing.nc" && (await plans()) === p2 && /^Wrote 2 NC files to export_all_Top_side_nc\.zip/.test(await status()) && !(await read("!!document.querySelector('dialog[open]:not(.embedded)')")), JSON.stringify([top.f, await status()]));
    await read("(() => { const s = document.getElementById('exportAllOf'); s.value = 'vise2'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    const flip = await downloaded(() => click("#exportAll"));
    const r2 = await dialog("exportReport");
    await answer("exportReport", "Close");
    await over();
    check("export all NC: Flip chosen beside the button: its file only, as it is; the other said", flip.f === "1-T1-Pocket.nc" && flip.bytes.equals(zip.get("Flip/1-T1-Pocket.nc")) && /Wrote 1 of 2 NC files/.test(r2 || "") && (await plans()) === p2, JSON.stringify([flip.f, r2]));
    await read("(() => { const s = document.getElementById('exportAllOf'); s.value = ''; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");

    // an operation paused: its export is left out, the other written
    await click(`#tree .tree-op[data-op="face1"] .op-state`);
    await settled();
    const pz = await downloaded(() => click(`#tree .tree-setup[data-setup="vise1"] .setup-exp`));
    const r3 = await dialog("exportReport");
    await answer("exportReport", "Close");
    await over();
    check("export all NC: a paused operation's export is not written, and why; the other is", pz.f === "1-T1-Pocket.nc" && pz.bytes.equals(zip.get("Top_side/1-T1-Pocket.nc")) && /2-T1-Facing\.nc: face1 is paused/.test(r3 || ""), JSON.stringify([pz.f, r3]));
    await click(`#tree .tree-op[data-op="face1"] .op-state`);
    await settled();

    // an edit just before: the files are of the toolpaths after it, never those before
    await click(`#tree .tree-op[data-op="pocket1"] .tree-label`);
    await sleep(500);
    await typeInto("#opForm [name=feed]", "333");
    const edited = zipEntries((await downloaded(() => click(`#tree .tree-setup[data-setup="vise1"] .setup-exp`))).bytes);
    await over();
    const g = (b) => b.toString("utf8");
    check("export all NC: pressed right after an edit, it waits for the new toolpaths", /F333\b/.test(g(edited.get("Top_side/1-T1-Pocket.nc"))) && !/F300\b/.test(g(edited.get("Top_side/1-T1-Pocket.nc"))));
    await settled();

    // into a folder: the chooser's answer stood in for
    await read(`(async () => {
      const root = await navigator.storage.getDirectory();
      for await (const k of root.keys()) await root.removeEntry(k, { recursive: true });
      window.__folder = await root.getDirectoryHandle("nc", { create: true });
      window.showSaveFilePicker = async () => { throw new DOMException("no", "AbortError"); };
      window.showDirectoryPicker = async () => { window.__picks = (window.__picks || 0) + 1; if (!navigator.userActivation.isActive) throw new DOMException("no click", "SecurityError"); return window.__folder; };
      return true;
    })()`);
    const folder = () => read(`(async () => { const out = {}; const walk = async (d, at) => { for await (const [k, h] of d.entries()) h.kind === "directory" ? await walk(h, at + k + "/") : (out[at + k] = await (await h.getFile()).text()); }; await walk(window.__folder, ""); return out; })()`);
    await click("#exportAll");
    await dialog("rapidsDialog");
    await answer("rapidsDialog", "Continue");
    const r4 = await dialog("exportReport");
    await shot("export_all_folder");
    await answer("exportReport", "Close");
    await over();
    const f1 = await folder();
    check("export all NC: into the folder chosen once, as in the zip, the same bytes",
      Object.keys(f1).sort().join() === [...zip.keys()].sort().join() && [...zip].every(([k, b]) => k === "Top_side/1-T1-Pocket.nc" || f1[k] === g(b)) && f1["Top_side/1-T1-Pocket.nc"] === g(edited.get("Top_side/1-T1-Pocket.nc")) && (await read("window.__picks")) === 1 && /to the folder nc/.test(r4 || "") && Object.values(await states()).every((x) => /✓ in sync/.test(x)), JSON.stringify([Object.keys(f1), r4]));
    // again: its own files are written over with no question; one that is not its own is asked about
    await click(`#tree .tree-setup[data-setup="vise1"] .setup-exp`);
    await sleep(500);
    await over();
    const again = await status();
    await read(`(async () => { const d = await window.__folder.getDirectoryHandle("other", { create: true }); const t = await d.getDirectoryHandle("Top_side", { create: true }); const w = await (await t.getFileHandle("1-T1-Pocket.nc", { create: true })).createWritable(); await w.write("someone else's"); await w.close(); await d.getFileHandle("Flip", { create: true }); window.__nc = window.__folder; window.__folder = d; return true; })()`);
    await click(`#tree .tree-setup[data-setup="vise1"] .setup-exp`);
    const q = await dialog("exportReplace");
    await shot("export_all_replace");
    await answer("exportReplace", "Cancel");
    await over();
    const f2 = await folder();
    check("export all NC: written again, no question; a file there that is not its own is asked about, and Cancel writes nothing",
      /^Wrote 2 NC files to the folder nc/.test(again) && /Top_side\/1-T1-Pocket\.nc/.test(q || "") && !/Facing/.test(q || "") && f2["Top_side/1-T1-Pocket.nc"] === "someone else's" && Object.keys(f2).length === 2, JSON.stringify([again, q, Object.keys(f2)]));
    // a setup's folder that cannot be made (a file has its name): its files fail, the others are written
    await click("#exportAll");
    await dialog("rapidsDialog");
    await answer("rapidsDialog", "Continue");
    await dialog("exportReplace");
    await answer("exportReplace", "Replace");
    const r5 = await dialog("exportReport");
    await answer("exportReport", "Close");
    await over();
    const f3 = await folder();
    check("export all NC: a file the folder refuses does not stop the others", /Wrote 4 of 6/.test(r5 || "") && /Flip\/1-T1-Pocket\.nc: /.test(r5 || "") && f3["Top_side/1-T1-Pocket.nc"] === f1["Top_side/1-T1-Pocket.nc"] && !!f3["4th_axis/2-T1-Clean_pass.nc"], JSON.stringify([r5, Object.keys(f3)]));

    // stopped while a setup is being planned: nothing written, and it can be asked again
    await read("(async () => { window.__folder = await window.__nc.getDirectoryHandle('stopped', { create: true }); return true; })()");
    await click(`#tree .tree-setup[data-setup="vise2"] > .tree-setuphead .tree-label`);
    await waitFor(() => read("window.__marcam.state.result?.setupId === 'vise2' && window.__marcam.planIdle()"), "Flip shown", 60000 * SLACK);
    await settled();
    await click(`#tree .tree-op[data-op="pocket2"] .tree-label`);
    await sleep(500);
    await typeInto("#opForm [name=feed]", "344");
    // (every line the status shows: the feed's plan, due by then, says its own after the cancelling)
    await read("(() => { const s = document.getElementById('status'); window.__said = []; window.__saidBy = new MutationObserver(() => window.__said.push(s.textContent)); window.__saidBy.observe(s, { childList: true, characterData: true, subtree: true }); return true; })()");
    await click("#exportAll");
    const mid = await read("document.getElementById('exportAll').textContent");
    await click("#exportAll");
    await over();
    await settled();
    const said = await read("(() => { window.__saidBy.disconnect(); return window.__said; })()");
    check("export all NC: Cancel export while it waits: nothing written, said", mid === "Cancel export" && said.some((x) => /nothing written/.test(x)) && !said.some((x) => /^Wrote/.test(x)) && !Object.keys(await folder()).length, JSON.stringify([mid, said]));
    await settled();
    await B("Browser.setDownloadBehavior", { behavior: "default" });
    await clean("export all NC");
    rmSync(dl, { recursive: true, force: true });
  }
  // ---------------------------------------------------------------- NC export packs
  // (Mar, 2027-01-01: "a way to make alternate NC export packs for a setup. each pack should be considered
  // independant from each other for the ourpose of ordering and stock / crash detection")
  // tests/fixtures/export_packs: the same facing and pocket in two packs, the other way round in the second,
  // where the short tool's holder goes into the stock. Each shown by itself, with what it crashes into; each
  // in a folder of its own in Export all NC; the next setup on the stock of the one chosen; added, named,
  // reordered, deleted, undone, saved and opened again
  if (want("NC export packs")) {
    const dl = mkdtempSync(join(tmpdir(), "marcam-eye-packs-"));
    await B("Browser.setDownloadBehavior", { behavior: "allow", downloadPath: dl });
    const openFile = async (f, n) => {
      await S("Page.navigate", { url });
      await appUp();
      await sleep(1000);
      await read("window.confirm = () => true");
      const doc = await S("DOM.getDocument");
      const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
      await S("DOM.setFileInputFiles", { files: [f], nodeId });
      await waitFor(() => read(`document.querySelectorAll('#treeExports .tree-exp').length === ${n}`), "the project opened", 120000 * SLACK);
      await ready();
      await read("document.getElementById('tree').scrollIntoView({ block: 'start' })");
    };
    const ready = async () => {
      await settled();
      await waitFor(() => read("window.__marcam.planIdle() && [...document.querySelectorAll('#tree [data-exp-gen]')].every((e) => /ready|error/.test(e.className))"), "the exports' G-code made", 60000 * SLACK);
    };
    const names = () => read("[...document.querySelectorAll('#treeExports .tree-exp')].map((e) => e.dataset.export).join()");
    const states = () => read("[...document.querySelectorAll('#treeExports .tree-exp .exp-state')].map((e) => e.textContent).join()");
    const choose = (id, text) => read(`(() => { const s = document.getElementById('${id}'); s.value = [...s.options].find((o) => o.text === ${JSON.stringify(text)}).value; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()`);
    const pack = async (name) => {
      await choose("packShown", name);
      await sleep(300);
      await ready();
    };
    const packNames = () => read("[...(document.getElementById('packShown')?.options || [])].map((o) => o.text).join()");
    const show = async (id) => {
      await click(`#tree .tree-setup[data-setup="${id}"] > .tree-setuphead .tree-label`);
      await waitFor(() => read(`window.__marcam.state.result?.setupId === '${id}' && window.__marcam.planIdle()`), `setup ${id} planned`, 60000 * SLACK);
      await ready();
    };
    /** The holder's hits by program, as in the results shown, and the page's words for them. */
    const crash = async () => ({ hits: await read("window.__marcam.state.result.programs.filter((p) => p.collisions?.count).map((p) => p.name).join()"), pack: await read("document.getElementById('issuesPack')?.textContent || ''"), badge: await read("!!document.getElementById('issuesErrors')") });
    const downloaded = async (act) => {
      const had = new Set(readdirSync(dl));
      await act();
      const f = await waitFor(() => readdirSync(dl).find((x) => !had.has(x) && !/\.crdownload$|^\./.test(x)), "the file saved", 60000 * SLACK);
      await sleep(300);
      const bytes = readFileSync(join(dl, f));
      rmSync(join(dl, f));
      await waitFor(() => read("document.getElementById('exportAll')?.textContent === 'Export all NC' && document.body.dataset.state !== 'busy'"), "the export over", 60000 * SLACK);
      return { f, bytes };
    };
    const fixtures = join(testsDir, "..", "..", "tests", "fixtures");

    await openFile(join(fixtures, "export_all.marcam.toml"), 2);
    check("NC export packs: a setup with one pack: no choice of pack, only + Pack beside + New", !(await read("!!document.getElementById('packRow')")) && (await read("document.getElementById('treeAddPack')?.textContent")) === "+ Pack");

    await openFile(join(fixtures, "export_packs.marcam.toml"), 2);
    const one = { names: await names(), packs: await packNames(), ...(await crash()) };
    await shot("packs_first");
    check("NC export packs: opened: the first pack, its two exports, and no crash", one.names === "1-T1-Facing,2-T2-Pocket" && one.packs === "Faced first,Pocket first" && !one.hits && !one.badge, JSON.stringify(one));
    await pack("Pocket first");
    const first = await read("window.__marcam.state.result.programs[0].name");
    await read(`window.__marcam.selectTab(0)`);
    const two = { names: await names(), ...(await crash()) };
    await shot("packs_second");
    check("NC export packs: the other pack: its own exports in its own order, its pocket's holder into the stock, and the warnings say which pack",
      two.names === "1-T2-Pocket,2-T1-Facing,3-T1-Ledge" && first === "1-T2-Pocket" && two.hits === "1-T2-Pocket" && /Pocket first/.test(two.pack) && two.badge, JSON.stringify({ two, first }));
    check("NC export packs: an operation of the other pack only is not planned in this one, and says so", await (async () => {
      await pack("Faced first");
      return (await read("document.querySelector('#tree .tree-op[data-op=ledge1] .op-state').dataset.state")) === "unpacked" && !(await crash()).hits;
    })());

    // every pack of every setup, then one pack
    let said = "";
    const all = await downloaded(async () => {
      await click("#exportAll");
      await waitFor(() => read("document.getElementById('exportReport')?.open"), "the report", 60000 * SLACK).catch(() => {});
      said = await read("document.getElementById('exportReport')?.innerText || ''");
      await shot("packs_export_report");
      await click("#exportReport button", "Close");
    });
    const zip = zipEntries(all.bytes);
    check("NC export packs: Export all NC: the pack not shown that crashes is named, all files written", /Wrote 6 NC files/.test(said) && /First side, Pocket first has 1 error: open it/.test(said) && !/Faced first has/.test(said) && !/Not written/.test(said), said);
    check("NC export packs: Export all NC: each pack in a folder of its own in its setup's; a setup with one pack as before",
      [...zip.keys()].join() === ["Faced_first/1-T1-Facing", "Faced_first/2-T2-Pocket", "Pocket_first/1-T2-Pocket", "Pocket_first/2-T1-Facing", "Pocket_first/3-T1-Ledge"].map((x) => `First_side/${x}.nc`).concat("Second_side/1-T1-Ledge.nc").join(), JSON.stringify([...zip.keys()]));
    const s1 = await states();
    const solo = await downloaded(() => click("#packExport"));
    const mine = zipEntries(solo.bytes);
    check("NC export packs: the pack's own ⤓: its files only, the same bytes", solo.f === "export_packs_First_side_Faced_first_nc.zip" && [...mine.keys()].join() === "First_side/Faced_first/1-T1-Facing.nc,First_side/Faced_first/2-T2-Pocket.nc" && [...mine].every(([k, b]) => b.equals(zip.get(k))) && !/not|out/.test(s1), JSON.stringify([solo.f, [...mine.keys()], s1]));

    // the next setup on the second pack's stock
    await choose("packCarry", "Pocket first");
    await ready();
    check("NC export packs: another pack's stock carried on: this setup's files stay in sync", !/not|out/.test(await states()), await states());
    await show("vise2");
    check("NC export packs: the next setup's toolpaths follow the pack it continues from: its file is out of sync", /out of sync/.test(await states()), await states());
    await show("vise1");

    // moved, and undone before it is planned again: in sync, as it was
    await click("#treeExports .tree-exp[data-export='1-T1-Facing'] .tree-label");
    await sleep(300);
    await key("ArrowDown", 1);
    await sleep(100);
    await key("z", 2);
    await sleep(800);
    await ready();
    check("NC export packs: an export moved and the move undone at once: as before, in sync", (await names()) === one.names && !/not|out/.test(await states()), JSON.stringify([await names(), await states()]));

    // the second pack's pocket moved after its facing: clear; the first as it was
    await pack("Pocket first");
    await click("#treeExports .tree-exp[data-export='1-T2-Pocket'] .tree-label");
    await sleep(300);
    await key("ArrowDown", 1);
    await sleep(600);
    await ready();
    const moved = { names: await names(), ...(await crash()) };
    await pack("Faced first");
    check("NC export packs: a pack's export moved: its crash is gone, and the other pack is as it was, in sync",
      moved.names === "1-T1-Facing,2-T2-Pocket,3-T1-Ledge" && !moved.hits && (await names()) === one.names && !/not|out/.test(await states()), JSON.stringify([moved, await names(), await states()]));

    // a copy, named, deleted, undone
    await click("#treeAddPack");
    await sleep(500);
    await ready();
    const copy = { names: await names(), packs: await packNames(), states: await states() };
    await click("#packRename");
    await key("a", 2);
    for (const ch of "Brass") await type(ch);
    await key("Enter");
    await sleep(500);
    await ready();
    const named = await packNames();
    await shot("packs_three");
    check("NC export packs: + Pack: a copy of the one shown, nothing of it written; named by typing", copy.names === one.names && copy.packs === "Faced first,Pocket first,Pack 2" && copy.states === "not written,not written" && named === "Faced first,Pocket first,Brass", JSON.stringify({ copy, named }));
    await click("#packDelete");
    await sleep(500);
    await ready();
    const gone = await packNames();
    await key("z", 2);
    await sleep(500);
    await ready();
    check("NC export packs: deleted, and Ctrl+Z brings it back", gone === "Faced first,Pocket first" && (await packNames()) === named, JSON.stringify([gone, await packNames()]));

    // saved and opened again
    await read("(() => { window.prompt = () => 'packs-kept'; return true; })()");
    await click("#menuFile > summary");
    await sleep(200);
    await click("#projectSaveAs");
    const saved = join(dl, "packs-kept.marcam");
    await waitFor(() => existsSync(saved), "the project saved", 30000 * SLACK);
    await sleep(500);
    await openFile(saved, 2);
    const kept = await packNames(), carry = await read("document.getElementById('packCarry')?.selectedOptions[0].text");
    await pack("Pocket first");
    check("NC export packs: saved and opened again: the packs, their orders and the one that carries on", kept === named && carry === "Pocket first" && (await names()) === moved.names, JSON.stringify([kept, carry, await names()]));
    await B("Browser.setDownloadBehavior", { behavior: "default" });
    await clean("NC export packs");
    rmSync(dl, { recursive: true, force: true });
  }
  // ---- (Mar, 2026-12-08: "if there is already a path generated and you change the starting depth,
  // there is either no way to regenerate the NC file or the NC file is always stale and uses the
  // old value") the knob's cut-off opened (the file chooser), an NC export of its parting written;
  // its top (the starting depth) typed 1.5 mm under the bar, deeper than 0.3 of its 3 mm tool:
  // refused; typed 0.5 mm under it: the export's line goes out of sync,
  // written again the file starts its cut there (a plunge from over the bar), in sync again
  // ---------------------------------------------------------------- a drill's canned cycle
  // (fix) a drill set to a canned cycle, first in its program with its own tool change, on a
  // machine with canned cycles (LinuxCNC's): its program writes the cycle (G81) after the M6, not
  // the holes as moves
  if (want("a drill's canned cycle after its tool change")) {
    const dir = mkdtempSync(join(tmpdir(), "marcam-eye-canned-"));
    const project = join(dir, "canned_drill.marcam");
    writeFileSync(project, storedZip([
      ["project.toml", Buffer.from(['schema_version = "0.2"', 'name = "canned_drill"', "", "[[models]]", 'id = "part"', 'name = "op_block.stl"', 'kind = "mesh"', 'file = "op_block.stl"', 'axis = "x"', "translate = [0.0, 0.0, 0.0]", "", "[[tools]]", "number = 1", 'description = "3 mm drill"', 'kind = "flat"', "diameter = 3.0", "flute_length = 12.0", "", "[[setups]]", 'id = "setup1"', 'name = "Vise"', 'machine = "linuxcnc-4axis"', 'kind = "vise"', "clearance = 3.0", 'part = ["part"]', "spindle_rpm = 12000", "", "[setups.stock]", 'shape = "box"', "min = [0.0, 0.0, -15.0]", "max = [60.0, 48.0, 0.0]", "", "[setups.holding]", 'kind = "vise"', "tailstock = false", "", "[[setups.operations]]", 'id = "op1"', 'name = "Holes"', 'type = "drill"', "tool = 1", "canned = true", "points = [[31.0, 9.5], [31.0, 18.5]]", "top = 0.0", "depth = 12.0", "peck = 0.0", "retract = 1.0", "feed = 120.0", "", "[[setups.outputs]]", 'name = "holes"', 'title = "holes"', 'operations = ["op1"]', ""].join("\n"))],
      ["op_block.stl", readFileSync(join(root, "tests", "fixtures", "op_tests", "op_block.stl"))],
    ]));
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("window.confirm = () => true");
    {
      const doc = await S("DOM.getDocument");
      const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
      await S("DOM.setFileInputFiles", { files: [project], nodeId });
    }
    await waitFor(() => where("#tree .tree-op .tree-label", "Holes"), "the drill in the tree", 120000).catch(() => {});
    await settled();
    // (an opened project's operations plan; one left paused is planned with a click on its badge)
    await waitFor(() => read("[...document.querySelectorAll('#tree .op-state')].every((e) => e.dataset.state === 'planned')"), "planned", 60000).catch(() => {});
    if (!(await read("[...document.querySelectorAll('#tree .op-state')].every((e) => e.dataset.state === 'planned')"))) {
      await click("#tree .op-state");
      await waitFor(() => read("[...document.querySelectorAll('#tree .op-state')].every((e) => e.dataset.state === 'planned')"), "planned", 120000).catch(() => {});
    }
    await waitFor(() => read("window.__marcam.planIdle() && document.body.dataset.state !== 'busy'"), "idle", 120000).catch(() => {});
    await settled();
    const g = await read(`(() => { const vis = ${VISIBLE}; const p = (window.__marcam.state.result?.programs || [])[0]; const ls = (p?.gcode || '').split('\\n'); const m6 = ls.findIndex((l) => /\\bM6\\b/.test(l)); const cyc = ls.map((l, i) => /\\bG81\\b/.test(l) ? i : -1).filter((i) => i >= 0); return { m6, cyc, fedDown: ls.filter((l) => /^G1\\b.*Z-12\\.000/.test(l)).length, tabs: [...document.querySelectorAll('#tabs button')].filter((b) => vis(b)).map((b) => b.textContent), error: vis(document.getElementById('error')) ? document.getElementById('error').textContent : '' }; })()`);
    await shot("canned_drill");
    check("a drill's canned cycle after its tool change: two G81 lines after the M6, the holes not written as moves too, no issue",
      g.m6 >= 0 && g.cyc.length === 2 && g.cyc[0] > g.m6 && g.fedDown === 0 && !g.error && g.tabs.length >= 1 && g.tabs.every((x) => /OK/.test(x)), JSON.stringify(g));
    await clean("a drill's canned cycle after its tool change");
    rmSync(dir, { recursive: true, force: true });
  }
  if (want("a parting's starting depth in its NC export")) {
    const dl = mkdtempSync(join(tmpdir(), "marcam-eye-dl-"));
    await B("Browser.setDownloadBehavior", { behavior: "allow", downloadPath: dl });
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("window.confirm = () => true");
    const doc = await S("DOM.getDocument");
    const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
    await S("DOM.setFileInputFiles", { files: [join(root, "examples", "knob", "knob_parting.marcam.toml")], nodeId });
    await waitFor(() => where("#tree .tree-op .tree-label", "Parting"), "the knob's parting in the tree", 120000).catch(() => {});
    await settled();
    await waitFor(() => read("[...document.querySelectorAll('#tree .op-state')].every((e) => e.dataset.state === 'planned')"), "planned", 180000).catch(() => {});
    await click("#tree .tree-op .tree-label", "Parting");
    await sleep(500);
    await click("#treeExports button", "New");
    await settled();
    const row = () => read(`(() => { const vis = ${VISIBLE}; const r = document.querySelector('#treeExports .tree-exp'); if (!r) return ''; r.scrollIntoView({ block: 'nearest' }); return vis(r) ? r.textContent.replace(/\\s+/g, ' ').trim() : ''; })()`);
    const status = () => read("document.getElementById('status').textContent");
    const files = () => readdirSync(dl).filter((f) => f.endsWith(".nc")).map((f) => readFileSync(join(dl, f), "utf8"));
    await waitFor(async () => /not written/.test(await row()) && (await where("#treeExports .tree-exp .exp-gen.ready")), "its export ready", 60000).catch(() => {});
    await click("#treeExports .tree-exp button[data-act=writeexp]");
    const text = (await waitFor(() => files()[0], "the parting's file", 60000).catch(() => null)) || "";
    await settled();
    const r1 = await row();
    check("a parting's starting depth: its NC export written, in sync", !!text && /in sync/.test(r1) && !/out of sync/.test(r1), JSON.stringify({ r1, lines: text.split("\n").length }));
    // the radius its first cut after the parting's comment starts from
    const cutStart = (t) => {
      const ls = t.split("\n");
      const k = ls.findIndex((l) => /parting at X/.test(l));
      const z = (re) => ls.slice(k).map((l) => l.split("(")[0]).find((l) => re.test(l))?.match(/Z(-?[0-9.]+)/)?.[1];
      return { firstG1: k < 0 ? null : +z(/^G1\b.*Z/), lowestG0: k < 0 ? null : Math.min(...ls.slice(k).map((l) => l.split("(")[0]).filter((l) => /^G0\b.*Z/.test(l)).map((l) => +l.match(/Z(-?[0-9.]+)/)[1]).filter((v) => v > 1)) };
    };
    const before = cutStart(text);
    const typeTop = async (v) => {
      // (selected already, its form up: not clicked again)
      // (a click on it when it is selected unselects it: clicked again)
      for (let i = 0; i < 2 && !(await where("#opForm input[name=top]")); i++) {
        await click("#tree .tree-op .tree-label", "Parting");
        await sleep(500);
      }
      await click("#opForm input[name=top]");
      await key("a", 2);
      for (const ch of v) await type(ch);
      await key("Tab");
      await settled();
    };
    // (Mar: "errors if you are going to plunge into uncut stock too deep", "do 0.3 of tool diameter")
    // its top typed 1.5 mm under the uncut bar (12.5), more than 0.3 of its 3 mm tool (0.9): refused,
    // and why, on the screen
    await typeTop("11");
    const said = () => read(`(() => { const vis = ${VISIBLE}; return [...document.querySelectorAll('body *')].some((e) => !e.children.length && /straight into uncut stock/.test(e.textContent) && vis(e)) || [...document.querySelectorAll('[title]')].some((e) => /straight into uncut stock/.test(e.title) && vis(e)); })()`);
    await waitFor(said, "the plunge refused", 120000).catch(() => {});
    check("a parting's starting depth typed 1.5 mm into the uncut bar (0.9 at most with its 3 mm tool): refused, saying it would plunge that deep straight into uncut stock", await said());
    // 0.5 mm under it, within 0.9: planned again by itself
    await typeTop("12");
    await waitFor(async () => /out of sync/.test(await row()), "out of sync", 120000).catch(() => {});
    const r2 = await row();
    check("a parting's starting depth typed 0.5 mm in: its toolpath planned again by itself, its export's line says out of sync", /out of sync/.test(r2), r2);
    await click("#treeExports .tree-exp button[data-act=writeexp]");
    const text2 = (await waitFor(() => files().find((t) => t !== text), "the file written again", 60000).catch(() => null)) || "";
    await settled();
    const r3 = await row();
    const after = cutStart(text2);
    check("written again: the file cuts from the starting depth (fed down to Z12 from over the bar, never a rapid into it), in sync again",
      !!text2 && after.firstG1 <= 12 + 1e-6 && after.firstG1 >= 11.9 && after.lowestG0 >= 12.5 && before.firstG1 > 12 && /in sync/.test(r3) && !/out of sync/.test(r3),
      JSON.stringify({ before, after, r3 }));
    // (Mar: "you should be able to regen the NC just by saving the file again. its not clear if that
    // is happening or not") each Write says it made the file from the current toolpaths, and whether
    // its G-code changed since the last write
    const s2 = await status();
    check("written again: the status says it was made from the current toolpaths and that its G-code changed", /from the current toolpaths/.test(s2) && /changed since its last write/.test(s2), s2);
    await click("#treeExports .tree-exp button[data-act=writeexp]");
    await waitFor(async () => /the same G-code/.test(await status()), "the third write", 60000).catch(() => {});
    const s3 = await status();
    check("written a third time, nothing changed: the status says the same G-code as its last write", /from the current toolpaths/.test(s3) && /the same G-code as its last write/.test(s3), s3);
    const warn = await read(`(() => { const vis = ${VISIBLE}; return [...document.querySelectorAll('body *')].filter((e) => !e.children.length && /plunges straight down/.test(e.textContent) && vis(e)).length > 0 || [...document.querySelectorAll('[title]')].some((e) => /plunges straight down/.test(e.title)); })()`);
    check("its warning says it plunges straight down to its start", warn);
    await shot("parting_start_nc");
    await clean("a parting's starting depth in its NC export");
  }
  // ---- 3D roughing a part with steep walls, its points far apart (a rapid down to what the level
  // above was taken to have left went through what it did leave)
  if (want("3D roughing: no rapid through stock")) {
    await S("Page.navigate", { url });
    await waitFor(() => read("!!document.getElementById('status') && !/Loading engine/i.test(document.getElementById('status').textContent) && document.body.dataset.state !== 'busy'"), "the app", 120000 * SLACK);
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    await click("#menuFile > summary");
    await sleep(200);
    await click("#projectNew");
    await settled();
    {
      const doc = await S("DOM.getDocument");
      const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#importStlFile" });
      await S("DOM.setFileInputFiles", { files: [join(root, "tests", "fixtures", "dome_grid", "ballnose_dome_grid.stl")], nodeId });
    }
    await settled();
    await click("#tree .tree-setup.active [data-act=setup]");
    await settled();
    if (await where("#treeDetails [data-setkind=vise]")) {
      await click("#treeDetails [data-setkind=vise]");
      await settled();
    }
    await click("#tree .tree-setup.active [data-act=stock]");
    await settled();
    if (await where("button", "^Fit to part$")) {
      await click("button", "^Fit to part$");
      await settled();
    }
    const planned = async () => {
      await settled();
      await waitFor(() => read("document.body.dataset.state !== 'busy' && document.querySelectorAll('#tree .op-state').length > 0 && [...document.querySelectorAll('#tree .op-state')].every((e) => e.dataset.state === 'planned')"), "planned", 240000).catch(() => {});
      await settled();
    };
    if (!(await read("document.querySelectorAll('#tree .tree-op').length"))) {
      const there = await read("(() => { const s = document.getElementById('treeAddType'); const o = [...s.options].find((o) => o.textContent.trim() === '3D roughing'); if (!o) return false; s.value = o.value; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
      check("3D roughing: in the operation menu by its name", there);
      await click("#treeAdd");
      const lib = await waitFor(() => where("dialog[open] .tp-row", "Spiral O Metal 3\\.175 x 12"), "the library", 8000).catch(() => null);
      if (lib) await click("dialog[open] .tp-row", "Spiral O Metal 3\\.175 x 12");
      await waitFor(() => read("document.querySelectorAll('#tree .tree-op').length > 0"), "added", 60000).catch(() => {});
      await planned();
    }
    // (the operation added is the one selected: its form is up)
    const setTo = async (name, value) => {
      if (!(await read(`!!document.querySelector('#opForm [name=${name}]')`))) return "no field";
      await typeInto(`#opForm [name=${name}]`, value);
      await planned();
      return read(`document.querySelector('#opForm [name=${name}]')?.value`);
    };
    const typed = [await setTo("step_down", "1"), await setTo("sample", "1")];
    check("3D roughing: its step down and sample typed in its form", typed.join() === "1,1", JSON.stringify(typed));
    await click(".view-toggles button[title^='Simulated stock']");
    const stats = () => read(`(() => { const m = ${RESULT_TEXT}.match(/Simulated stock: material left[^\\n]*through stock/); return m && m[0]; })()`);
    const line = await waitFor(stats, "simulated", 240000 * SLACK).catch(() => null);
    const n = /(\d+) rapid\(s\) through stock/.exec(line || "");
    check("3D roughing the dome grid, its points 1 mm apart: the simulation finds no rapid through stock", !!n && Number(n[1]) === 0, JSON.stringify({ line }));
    // (Mar's impeller: a thin shell left standing round the block) the tool's centre goes to the
    // block's edges in X and in Y, and stays above the vise's jaws past the part's outline
    const edge = await read(`(() => { const d = JSON.parse(document.getElementById('job').value); const st = d.setups[0].stock; const op = d.setups[0].operations.find((o) => o.type === 'rough3d'); let x = null, y = null, z = null; const lo = [1e9, 1e9], hi = [-1e9, -1e9]; for (const l of (window.__marcam.state.result?.programs || []).map((p) => p.gcode || '').join(String.fromCharCode(10)).split(String.fromCharCode(10))) { const c = l.split('(')[0]; const m = (k) => { const r = new RegExp(k + '(-?[0-9.]+)').exec(c); return r ? +r[1] : null; }; x = m('X') ?? x; y = m('Y') ?? y; z = m('Z') ?? z; if (/^G1 /.test(c) && z < 0) { lo[0] = Math.min(lo[0], x); hi[0] = Math.max(hi[0], x); lo[1] = Math.min(lo[1], y); hi[1] = Math.max(hi[1], y); } } const t = ${RESULT_TEXT}; return { moved: [hi[0] - lo[0], hi[1] - lo[1]], stock: [0, 1].map((k) => st.max[k] - st.min[k]), range: [op.x_range, op.y_range], jaws: /vise jaws/.test(t) }; })()`);
    check("3D roughing: the tool goes to the block's edges, past the part's outline; nothing cuts into the vise jaws", edge.stock[0] > edge.range[0][1] - edge.range[0][0] + 1 && [0, 1].every((k) => Math.abs(edge.moved[k] - edge.stock[k]) < 0.02) && !edge.jaws, JSON.stringify(edge));
    await shot("rough3d_rapids");
    // (the adaptive pattern went 0.4 mm into the jaws) chosen in its form: planned, no warning of it
    await read("(() => { const s = document.querySelector('#opForm [name=pattern]'); s.scrollIntoView({ block: 'center' }); s.value = 'adaptive'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await sleep(800);
    await planned();
    const adaptive = await read(`({ pattern: document.querySelector('#opForm [name=pattern]')?.value, g: /roughing.{0,4}adaptive/i.test((window.__marcam.state.result?.programs || []).map((p) => p.gcode || '').join(' ')), jaws: /vise jaws/.test(${RESULT_TEXT}) })`);
    check("3D roughing, the adaptive pattern chosen: nothing cuts into the vise jaws", adaptive.pattern === "adaptive" && adaptive.g && !adaptive.jaws, JSON.stringify(adaptive));
    await shot("rough3d_adaptive");
    await clean("3D roughing rapids");
  }
  // ---------------------------------------------------------------- adaptive finishing
  // Mar's finish-speed slider: the dome grid in a vise, "Adaptive finishing (surface finish)"
  // added by its name; its slider from Best finish to Fastest with the grades 5, 4, 3 on it
  // (estimates, lighter), the grade and the planned time said; dragged with the mouse: planned
  // again by itself, shorter, what was typed in the other fields kept, the slider where it was
  // let go; a turn of the view plans nothing
  // ---------------------------------------------------------------- why an operation is not added
  // (Mar added a Pocket with nothing picked: the list stayed empty and nothing said why) the
  // Pocket added on the dome grid's block: a warning beside the button says what to pick; left,
  // that it was not added; picked on the part, it is in the list and the warning is gone. An
  // operation that needs no pick is listed at once, with no warning
  // ---------------------------------------------------------------- the view dragged while it plays
  // (Mar: "if you orbit during sim playback, the material cutting doesn't update (but the tool keeps
  // moving)") the corner's play button pressed on a fresh plan (the playback opened and played at once)
  // and the view dragged round with the mouse all the while: the stock shown goes on with the
  // playhead; the mouse held still, its picture changes where it is cut (the tool not drawn). The knob, on
  // the 4th axis, and the finish test's domes and dishes in a vise (a ball, by its own menu)
  if (want("the view dragged while it plays")) {
    for (const part of ["the knob", "the finish test's block"]) {
      await S("Page.navigate", { url });
      await appUp();
      await sleep(1000);
      await read("(() => { window.confirm = () => true; return true; })()");
      if (part === "the knob") {
        await read("(() => { const s = document.getElementById('example'); s.value = 'knob'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
        await click("#loadExample");
      } else {
        await click("#menuTools > summary");
        await sleep(250);
        await click("#menuTools button", "^Finish test\.\.\.$");
        await sleep(500);
        await click("#finishWizard [name=material]");
        for (const ch of "aluminium") await type(ch);
        await key("Tab");
        await sleep(1500);
        await oldPlate();
        await click("#ftCreate");
        await waitFor(() => where("#finishLayout h3", "layout"), "the layout", 60000).catch(() => {});
        await click("#finishLayout button", "^Close$");
      }
      await settled();
      // (the knob example is written in the older format: its operations carry no state)
      await waitFor(() => read("document.body.dataset.state !== 'busy' && !!window.__marcam.state.result && window.__marcam.planIdle()"), "planned", 240000 * SLACK).catch(() => {});
      await settled();
      // (told by the drawing itself: the app says it skipped only once it is asked for the exact stock, and
      // the playback was waited for an hour where there is none)
      const soft = await softDrawn();
      if (soft) {
        console.log(`      (the exact stock skipped: ${soft})`);
        break;
      }
      if (!(await read("[...document.querySelectorAll('.view-toggles button')].find((b) => /Simulated stock/.test(b.title))?.getAttribute('aria-pressed') === 'true'"))) await click(".view-toggles button[title^='Simulated stock']");
      for (let k = 0; k < 3 && (await read("window.__marcam.machining.state.view.paths")) !== "off"; k++) await read("window.__marcam.machining.toggle('paths'); true");
      await waitFor(() => read("!document.getElementById('vtPlay').disabled"), "the play button", 60000 * SLACK).catch(() => {});
      await read("(() => { const s = document.getElementById('simSpeed'); s.value = '2'; s.dispatchEvent(new Event('input')); s.dispatchEvent(new Event('change')); return true; })()");
      await click(".view-toggles button[title^='Play']");
      await waitFor(() => read("(() => { const m = window.__marcam.machining.state; return !!(m.open && m.expanded && m.session && m.playing); })()"), "playing", 240000 * SLACK).catch(() => {});
      if (await read("window.__marcam.machining.state.view.tool")) await read("window.__marcam.machining.toggle('tool'); true");
      const vr = await viewRect();
      const c = [vr[0] + vr[2] / 2, vr[1] + vr[3] * 0.6];
      // what is on the screen: the mesh kept for it, the rays' picture; how far the playhead is past it
      const now = () => read("(() => { const m = window.__marcam.machining.state, x = m.exactMesh, ex = m.exact, t = m.session?.times; if (!ex) return null; const head = ex.uniforms.exCut.value - ex.base, mesh = !!x?.patch?.visible, rays = !!ex.quad.visible; const at = mesh ? x.patchCut - ex.base : rays && ex.rtCut != null ? ex.rtCut - ex.base : null; const time = (k) => (k > 0 ? t[Math.min(k, t.length) - 1] : 0); return { playing: !!m.playing, what: mesh ? 'mesh' : rays ? 'rays' : 'neither', head, at, late: at == null ? null : +((time(head) - time(at)) / 100).toFixed(2) }; })()");
      const seen = [];
      const t0 = Date.now();
      await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: c[0], y: c[1] });
      await S("Input.dispatchMouseEvent", { type: "mousePressed", x: c[0], y: c[1], button: "left", clickCount: 1 });
      for (let i = 1; Date.now() - t0 < 9000; i++) {
        await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: c[0] + 90 * Math.sin(i / 12), y: c[1] + 25 * Math.sin(i / 9), button: "left", buttons: 1 });
        await sleep(16);
        if (i % 12 === 0) seen.push({ s: +((Date.now() - t0) / 1000).toFixed(1), ...(await now()) });
      }
      // held still, the button down: two pictures of it a second apart
      const p = await shot("dragged_playing_a");
      const a0 = await now();
      await sleep(1200);
      const q = await shot("dragged_playing_b");
      const a1 = await now();
      await S("Input.dispatchMouseEvent", { type: "mouseReleased", x: c[0], y: c[1], button: "left", clickCount: 1 });
      if (await read("window.__marcam.machining.state.playing")) await click("#simPlay");
      await read("if (!window.__marcam.machining.state.view.tool) window.__marcam.machining.toggle('tool'); true");
      let changed = 0;
      for (let y = vr[1] + 40; y < vr[1] + vr[3]; y++)
        for (let x = vr[0]; x < vr[0] + vr[2]; x++) {
          const u = p.at(x, y), w = q.at(x, y);
          if (Math.abs(u[0] - w[0]) + Math.abs(u[1] - w[1]) + Math.abs(u[2] - w[2]) > 24) changed++;
        }
      // (the first three seconds: the kept mesh being made, the rays meanwhile)
      const later = seen.filter((x) => x.s > 3);
      const late = later.map((x) => x.late ?? 99).sort((u, w) => u - w);
      const detail = JSON.stringify({ seen: seen.length, what: [...new Set(seen.map((x) => x.what))], first: seen[0], moved: new Set(later.map((x) => x.at)).size, of: later.length, late: { median: late[late.length >> 1], most: late[late.length - 1] }, changed, still: [a0, a1] });
      check(`${part}, played at once at x100 and dragged round: the stock goes on with the playhead (half the time within 0.5 s of it, never 2 s behind), its picture changing as it is cut`, later.length > 5 && later.every((x) => x.playing) && new Set(later.map((x) => x.at)).size >= 0.7 * later.length && late[late.length >> 1] <= 0.5 && late[late.length - 1] < 2 && a1.at > a0.at && changed > 20, detail);
      await clean(`${part}, dragged while it plays`);
    }
  }
  // ---------------------------------------------------------------- sharp in the vise
  // (Mar: "where are we with the clear render everywhere?") a vise's block, and a piece a setup
  // before cut, turned over: the stock drawn exact as a bar's is, at rest, as the view turns and as
  // it plays, its columns never shown instead
  if (want("sharp in the vise")) {
    await S("Page.navigate", { url });
    await waitFor(() => read("!!document.getElementById('status') && !/Loading engine/i.test(document.getElementById('status').textContent) && document.body.dataset.state !== 'busy'"), "the app", 120000 * SLACK);
    await sleep(1000);
    await read("(() => { window.confirm = () => true; const s = document.getElementById('example'); s.value = 'plate'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#loadExample");
    await settled();
    if (!(await read("[...document.querySelectorAll('.view-toggles button')].find((b) => /Simulated stock/.test(b.title))?.getAttribute('aria-pressed') === 'true'"))) await click(".view-toggles button[title^='Simulated stock']");
    const open = () => waitFor(() => read("(() => { const m = window.__marcam.machining.state; return !!m.session && m.open && !m.busy && document.body.dataset.state === 'done'; })()"), "planned, its playback ready", 240000 * SLACK).catch(() => {});
    await open();
    await sleep(2000);
    const soft = await softDrawn();
    if (soft) console.log(`      (the exact stock skipped: ${soft})`);
    else {
      const now = () => read("(() => { const m = window.__marcam.machining.state; const seen = () => [m.exact?.quad, m.exactMesh?.group, m.exactMesh?.patch].some((o) => { if (!o) return false; for (; o; o = o.parent) if (!o.visible) return false; return true; }); return JSON.stringify({ exact: seen(), complete: !!m.exact?.complete, columns: !!m.stockMesh?.visible, base: m.exact?.base, pieces: m.exact?.count }); })()").then(JSON.parse);
      const drawn = (what) => waitFor(() => read("(() => { const m = window.__marcam.machining.state; return !!(m.exact?.complete && m.exact.quad.visible); })()"), what, 180000 * SLACK).catch(() => {});
      // the view turned frame by frame: every one the exact stock, drawn for it
      const turned = () => read(`(async () => {
        const v = window.__marcam.state.three, m = window.__marcam.machining.state;
        const seen = () => [m.exact?.quad, m.exactMesh?.group, m.exactMesh?.patch].some((o) => { if (!o) return false; for (; o; o = o.parent) if (!o.visible) return false; return true; });
        const T = v.controls.target.clone(), ax = new v.THREE.Vector3(0, 0, 1);
        let frames = 0, exact = 0, meshed = 0;
        const shows0 = m.exact?.shows || 0;
        for (let i = 0; i < 60; i++) {
          v.camera.position.sub(T).applyAxisAngle(ax, 0.01).add(T);
          v.controls.update();
          window.__marcam.kickView?.();
          await new Promise((r) => requestAnimationFrame(r));
          frames++;
          if (m.exactMesh?.seen) meshed++;
          if (seen() && !m.stockMesh?.visible) exact++;
        }
        return JSON.stringify({ frames, exact, pictures: (m.exact?.shows || 0) - shows0 + meshed });
      })()`).then(JSON.parse);
      // played from its start: every frame the exact stock, cut to the playhead
      const played = async (speed) => {
        await waitFor(() => read("!document.getElementById('vtPlay').disabled"), "the play button enabled", 60000 * SLACK).catch(() => {});
        await click(".view-toggles button[title^='Play']");
        await waitFor(() => read("(() => { const m = window.__marcam.machining.state; return !!m.session && !!m.stock && m.expanded && !m.busy; })()"), "the playback with its stock", 240000 * SLACK).catch(() => {});
        await read(`(() => { const s = document.getElementById('simSpeed'); s.value = '${speed}'; s.dispatchEvent(new Event('input')); s.dispatchEvent(new Event('change')); return true; })()`);
        if (await read("window.__marcam.machining.state.playing")) await click("#simPlay");
        await drawn("the playback's stock exact");
        await read("window.__marcam.machining.seek(0).then(() => true)");
        await sleep(500);
        await drawn("the start");
        await waitFor(() => read("!window.__marcam.machining.state.busy"), "the playback at its start", 60000 * SLACK).catch(() => {});
        if (!(await read("window.__marcam.machining.state.playing"))) await click("#simPlay");
        await waitFor(() => read("window.__marcam.machining.state.playing"), "playing", 10000 * SLACK).catch(() => {});
        const r = await read(`(async () => {
          const m = window.__marcam.machining.state;
          const seen = () => [m.exact?.quad, m.exactMesh?.group, m.exactMesh?.patch].some((o) => { if (!o) return false; for (; o; o = o.parent) if (!o.visible) return false; return true; });
          const frame = () => new Promise((res) => requestAnimationFrame(() => res(performance.now())));
          let frames = 0, exact = 0, last = await frame();
          const cut0 = m.exact?.uniforms.exCut.value ?? 0;
          for (const t0 = last; frames < 60 || last - t0 < 2500; ) {
            last = await frame();
            if (!m.playing) break;
            frames++;
            if (seen() && !m.stockMesh?.visible) exact++;
          }
          return JSON.stringify({ frames, exact, moved: (m.exact?.uniforms.exCut.value ?? 0) - cut0 });
        })()`).then(JSON.parse);
        if (await read("window.__marcam.machining.state.playing")) await click("#simPlay");
        return r;
      };
      const stop = async () => {
        await click("#simEnd");
        await sleep(1000);
        await drawn("the end");
      };
      await drawn("the block drawn exact");
      let r = await now();
      await shot("vise_exact");
      check("a vise's block at rest: its stock drawn exact, not its columns", r.exact && r.complete && !r.columns && r.base === 0 && r.pieces > 100, JSON.stringify(r));
      r = await turned();
      check("a vise's block, the view turned: every frame the exact stock", r.frames === 60 && r.exact === 60 && r.pictures > 3, JSON.stringify(r));
      r = await played("1.5");
      await shot("vise_exact_playing");
      check("a vise's block played: every frame the exact stock, cut to the playhead", r.frames >= 50 && r.exact === r.frames && r.moved > 0, JSON.stringify(r));
      await stop();
      r = await now();
      check("a vise's block played to its end: exact, not its columns", r.exact && !r.columns, JSON.stringify(r));
      // a setup added (what the first left, cut), faced
      await click("#treeAddSetup");
      await settled();
      await sleep(1500);
      const there = await read("(() => { const s = document.getElementById('treeAddType'); const o = [...s.options].find((o) => /^Facing/.test(o.textContent.trim())); if (!o) return false; s.value = o.value; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
      await click("#treeAdd");
      const lib = await waitFor(() => where("dialog[open] .tp-row", "Spiral O Metal 3\\.175 x 12"), "the library", 4000).catch(() => null);
      if (lib) await click("dialog[open] .tp-row", "Spiral O Metal 3\\.175 x 12");
      await settled();
      // (its setup selected again: an operation being picked for shows the part instead)
      await click("#tree .tree-setup.active [data-act=setup]");
      await settled();
      await open();
      await waitFor(() => read("window.__marcam.machining.state.exact?.base === 1"), "the carried piece's exact stock", 120000 * SLACK).catch(() => {});
      await drawn("the carried piece drawn exact");
      r = await now();
      await shot("carried_exact");
      check("a piece a setup before cut, carried on and faced: its stock drawn exact, that setup's cuts in it", there && r.exact && r.complete && !r.columns && r.base === 1 && r.pieces > 100, JSON.stringify(r));
      r = await turned();
      check("a carried piece, the view turned: every frame the exact stock", r.frames === 60 && r.exact === 60 && r.pictures > 3, JSON.stringify(r));
      r = await played("1");
      await shot("carried_exact_playing");
      check("a carried piece played: every frame the exact stock, cut to the playhead", r.frames >= 20 && r.exact === r.frames && r.moved > 0, JSON.stringify(r));
      await stop();
    }
    await clean("sharp in the vise");
  }
  // ---------------------------------------------------------------- material left in the vise
  // (Mar: "does material left view work for all setup types? 4th axis and 3 axis" ... "yes." to a
  // check of it) Material left turned on for 3-axis vise setups, as it is on the impeller and the
  // knob: (1) the plate example's block, all its operations planned; (2) the flip test part's
  // flipped setup, its stock carried from the setup before (its pocket, cut there, now underneath).
  // Each: the sharp picture whole and staying so; its stock pixels read back (each one's distance
  // to the part, which picks its colour): the ramp's on the machined faces, at the part on the
  // finished ones, the uncut stock's colour on the rest, no overcut; on the screen the colours
  // changed from the simulation's and no fuchsia
  if (want("material left in the vise")) {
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
      const pathsOff = async () => {
        for (let i = 0; i < 3 && (await read("window.__marcam.machining.state.view.paths")) !== "off"; i++) {
          const pb = await where(".view-toggles button[data-v=paths]");
          if (pb) await drag(pb, pb, 1);
          await sleep(300);
        }
      };
      const simmed = () => waitFor(() => read("/Simulated stock:/.test(document.getElementById('summary').textContent)"), "the stock simulated", 300000 * SLACK).catch(() => {});
      const whole = (left) => waitFor(() => read(`(() => { const m = window.__marcam.machining.state; return m.exact?.uniforms.exLeftMode.value === ${left ? 1 : 0} && !!m.exact.complete && m.exact.quad.visible; })()`), "the sharp picture whole", 120000 * SLACK).catch(() => false);
      // (whole, and still whole 2 s on: the view settled, not drawn again and again)
      const stays = () => read("(async () => { const m = window.__marcam.machining.state; let off = 0; for (let i = 0; i < 40; i++) { await new Promise((r) => setTimeout(r, 50)); if (!m.exact?.complete) off++; } return off; })()");
      // (the stock's pixels in the sharp picture: each one's distance to the part, as its colour is picked)
      const pixels = () => read(`(() => { const v = window.__marcam.state.three, r = v.renderer, e = window.__marcam.machining.state.exact, gl = r.getContext(); const rt = e.prev.rt, W = rt.width, H = rt.height; const pv = gl.getParameter(gl.READ_FRAMEBUFFER_BINDING); gl.bindFramebuffer(gl.READ_FRAMEBUFFER, r.properties.get(rt).__webglFramebuffer); gl.readBuffer(gl.COLOR_ATTACHMENT1); const px = new Float32Array(W * H * 4); gl.readPixels(0, 0, W, H, gl.RGBA, gl.FLOAT, px); gl.readBuffer(gl.COLOR_ATTACHMENT0); gl.bindFramebuffer(gl.READ_FRAMEBUFFER, pv);
        const o = { stock: 0, ramp: 0, atPart: 0, left: 0, red: 0, uncut: 0, over: 0, capped: 0 }; for (let k = 3; k < px.length; k += 4) { const w = px[k]; if (w <= 0.5) continue; if (w > 2.75) { o.capped++; continue; } o.stock++; const base = w < 1.125 ? 1 : w < 1.3125 ? 1.25 : w < 1.5 ? 1.375 : 2; const d = (w - base) * 512; if (d >= 14.5) o.uncut++; else if (d >= 14.125) o.over++; else { o.ramp++; if (d < 0.05) o.atPart++; else o.left++; if (d >= 0.45) o.red++; } } return o; })()`);
      // (on the screen: the pixels that changed from the simulation's colours, and the fuchsia ones,
      // the colour bar left out)
      const screen = async (name, before) => {
        const vr = await viewRect();
        const img = await shot(name);
        const bar = await read("(() => { const e = document.getElementById('leftBar'); const r = e && e.getBoundingClientRect(); return r && r.width ? [r.left - 2, r.top - 2, r.right + 2, r.bottom + 2] : [0, 0, 0, 0]; })()");
        let fuchsia = 0, changed = 0;
        for (let y = vr[1]; y < vr[1] + vr[3]; y++)
          for (let x = vr[0]; x < vr[0] + vr[2]; x++) {
            if (x >= bar[0] && x < bar[2] && y >= bar[1] && y < bar[3]) continue;
            const [r, g, b] = img.at(x, y);
            if (r > 120 && b > 120 && g < 0.35 * Math.min(r, b)) fuchsia++;
            const q = before?.at(x, y);
            if (q && Math.abs(r - q[0]) + Math.abs(g - q[1]) + Math.abs(b - q[2]) > 40) changed++;
          }
        return { img, fuchsia, changed };
      };
      // ---- (1) the plate example's block, all its operations
      await read("(() => { window.confirm = () => true; const s = document.getElementById('example'); s.value = 'plate'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
      await click("#loadExample");
      await settled();
      await press("Simulated stock");
      await pathsOff();
      await read("(() => { const o = window.__marcam.state.three.scene.getObjectByName('wcsTriad'); if (o) Object.defineProperty(o, 'visible', { get: () => false, set() {}, configurable: true }); return !!o; })()");
      await simmed();
      await whole(false);
      await sleep(500);
      const sim1 = await screen("vise_left_off");
      await press("Material left");
      const w1 = await whole(true);
      const off1 = await stays();
      const p1 = await pixels();
      const s1 = await screen("vise_left_on", sim1.img);
      const ops1 = await read("window.__marcam.machining.state.session?.ops?.length || 0");
      check("the plate's vise block, all its operations, Material left on: its sharp picture whole and staying so",
        !!w1 && off1 === 0, JSON.stringify({ whole: w1, offFor50msTimes: off1 }));
      check("the plate's vise block, Material left on: its machined faces in the ramp's colours (some at the part), the rest of the block the uncut stock's, no overcut",
        ops1 >= 2 && p1.ramp > 2000 && p1.atPart > 500 && p1.uncut > 2000 && p1.over === 0 && p1.capped < 0.03 * p1.stock, JSON.stringify({ ops: ops1, ...p1 }));
      check("the plate's vise block, Material left on: on the screen, the stock's colours changed from the simulation's, no fuchsia",
        s1.changed > 3000 && s1.fuchsia < 20, JSON.stringify({ changed: s1.changed, fuchsia: s1.fuchsia }));
      // ---- (2) the flip test part's flipped setup, its stock carried from the setup before
      await read("(() => { window.confirm = () => true; return true; })()");
      {
        const doc = await S("DOM.getDocument");
        const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
        await S("DOM.setFileInputFiles", { files: [join(testsDir, "..", "..", "tests", "fixtures", "flip", "flip_register_before_after.marcam")], nodeId });
      }
      await projectOpened(3);
      await opened();
      await click('#tree .tree-setup[data-setup="before_flip"] [data-act=setup]');
      await settled();
      await press("Simulated stock");
      await pathsOff();
      await press("Material left");
      await simmed();
      const w2 = await whole(true);
      const off2 = await stays();
      const base = await read("window.__marcam.machining.state.exact?.base || 0");
      const top = await pixels();
      const s2 = await screen("vise_flipped_left_on");
      // (from underneath: the old top, its pocket cut in the setup before)
      await read("(() => { const v = window.__marcam.state.three, T = v.THREE; const b = new T.Box3().setFromObject(v.groups.part), c = b.getCenter(new T.Vector3()); v.controls.target.copy(c); v.camera.position.copy(c).add(new T.Vector3(25, -45, -70)); v.camera.updateMatrixWorld(); v.controls.update(); v.controls.dispatchEvent({ type: 'change' }); return true; })()");
      await sleep(500);
      const w3 = await whole(true);
      const under = await pixels();
      const s3 = await screen("vise_flipped_left_under");
      check("the flipped vise setup (stock carried from the setup before), Material left on: its sharp picture whole and staying so, the setup before's cuts carried in",
        !!w2 && off2 === 0 && !!w3 && base > 0, JSON.stringify({ whole: w2, offFor50msTimes: off2, under: w3, carriedPieces: base }));
      check("the flipped vise setup, Material left on: from above its faced bottom in the ramp's colours; from underneath the setup before's pocket at the part, its floor with no strips 0.45 mm or more above it (were 3, at a stepover of 1.2 tool diameters); uncut stock beside; no overcut",
        top.ramp > 2000 && under.atPart > 500 && under.red < 100 && under.uncut > 500 && top.over === 0 && under.over === 0, JSON.stringify({ top, under }));
      check("the flipped vise setup, Material left on: no fuchsia on the screen, from above or underneath", s2.fuchsia < 20 && s3.fuchsia < 20, JSON.stringify({ above: s2.fuchsia, under: s3.fuchsia }));
    }
    await clean("material left in the vise");
  }
  // (Mar: "yes i want them") an operation selected, its faces to pick on: the stock drawn exact as
  // without it, at rest, turned and played, the picks over it and still picked by a click (through
  // the stock as well); a piece a setup before cut, in a setup with no operation yet: drawn exact
  if (want("sharp with an operation selected")) {
    await S("Page.navigate", { url });
    await waitFor(() => read("!!document.getElementById('status') && !/Loading engine/i.test(document.getElementById('status').textContent) && document.body.dataset.state !== 'busy'"), "the app", 120000 * SLACK);
    await sleep(1000);
    await read("(() => { window.confirm = () => true; const s = document.getElementById('example'); s.value = 'plate'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#loadExample");
    await settled();
    if (!(await read("[...document.querySelectorAll('.view-toggles button')].find((b) => /Simulated stock/.test(b.title))?.getAttribute('aria-pressed') === 'true'"))) await click(".view-toggles button[title^='Simulated stock']");
    await waitFor(() => read("(() => { const m = window.__marcam.machining.state; return !!m.session && m.open && !m.busy && document.body.dataset.state === 'done'; })()"), "planned", 240000 * SLACK).catch(() => {});
    await sleep(2000);
    const soft = await softDrawn();
    const SEEN = "const seenOf = (o) => { if (!o) return false; for (; o; o = o.parent) if (!o.visible) return false; return true; };";
    const now = () => read(`(() => { const st = window.__marcam.state, m = window.__marcam.machining.state, v = st.three; ${SEEN} return JSON.stringify({ exact: (seenOf(m.exact?.quad) || seenOf(m.exactMesh?.group) || seenOf(m.exactMesh?.patch)), complete: !!m.exact?.complete, columns: seenOf(m.stockMesh), sampled: (v.groups.sim.visible && v.groups.sim.children.length > 0) || (seenOf(v.groups.simFinal) && v.groups.simFinal.children.length > 0), picks: seenOf(st.tree.pickMesh), over: !!st.tree.pickMesh && st.tree.pickMesh.material === st.tree.pickMesh.userData.pick?.over, sel: st.tree.selected, base: m.exact?.base ?? null, pieces: m.exact?.count, playing: !!m.playing, segments: m.session?.segments, play: document.getElementById('vtPlay')?.disabled }); })()`).then(JSON.parse);
    const drawn = (what) => waitFor(() => read(`(() => { const m = window.__marcam.machining.state; ${SEEN} return !!(m.exact?.complete && seenOf(m.exact.quad)); })()`), what, 180000 * SLACK).catch(() => {});
    if (soft) console.log(`      (the exact stock skipped: ${soft})`);
    // the dome's finishing selected in the tree, as a person clicks it
    await click("#tree .tree-op", "Dome");
    await waitFor(() => read("!!window.__marcam.state.tree.pickMesh"), "picking on it", 60000 * SLACK).catch(() => {});
    await settled();
    if (!soft) await drawn("the stock exact with the operation selected");
    let r = await now();
    await shot("selected_sharp");
    check("an operation selected, its faces to pick on: they are over the simulated stock", r.picks && r.over && !!r.sel, JSON.stringify(r));
    if (!soft) {
      check("an operation selected: the stock drawn exact, not sampled nor its columns", r.exact && r.complete && !r.columns && !r.sampled, JSON.stringify(r));
      const turned = await read(`(async () => {
        const v = window.__marcam.state.three, m = window.__marcam.machining.state;
        ${SEEN}
        const T = v.controls.target.clone(), ax = new v.THREE.Vector3(0, 0, 1);
        let exact = 0;
        for (let i = 0; i < 60; i++) {
          v.camera.position.sub(T).applyAxisAngle(ax, 0.005).add(T);
          v.controls.update();
          window.__marcam.kickView?.();
          await new Promise((z) => requestAnimationFrame(z));
          if ((seenOf(m.exact?.quad) || seenOf(m.exactMesh?.group) || seenOf(m.exactMesh?.patch))) exact++;
        }
        return exact;
      })()`);
      check("an operation selected, the view turned: every frame the exact stock", turned === 60, String(turned));
      // (Mar: "the remaining stock is rendering translucent now") the stock's pixels as they are with
      // the playback's paths off: the same with an operation selected as with none, all over it, but
      // where something picked or under the pointer is; nothing of the part behind shows through
      {
        const paths = await read("window.__marcam.machining.state.view.paths");
        while ((await read("window.__marcam.machining.state.view.paths")) !== "off") await read("window.__marcam.machining.toggle('paths')");
        await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: 5, y: 5 });
        const grab = () => read(`(async () => {
          const v = window.__marcam.state.three, m = window.__marcam.machining.state;
          for (let i = 0; i < 200 && !m.exact?.complete; i++) await new Promise((z) => setTimeout(z, 50));
          await new Promise((z) => setTimeout(z, 400));
          const rt = m.exact.prev.rt, gl = v.renderer.getContext(), w = rt.width, h = rt.height;
          gl.bindFramebuffer(gl.FRAMEBUFFER, v.renderer.properties.get(rt).__webglFramebuffer);
          gl.readBuffer(gl.COLOR_ATTACHMENT0 + 1);
          const P = new Float32Array(4 * w * h);
          gl.readPixels(0, 0, w, h, gl.RGBA, gl.FLOAT, P);
          gl.bindFramebuffer(gl.FRAMEBUFFER, null);
          v.renderer.resetState();
          // (the work zero's triad, drawn over the stock while a setup is selected: not the stock's)
          const triad = v.scene.getObjectByName('wcsTriad'), shown = triad?.visible;
          if (triad) triad.visible = false;
          v.renderer.render(v.scene, v.camera);
          if (triad) triad.visible = shown;
          const px = new Uint8Array(4 * w * h);
          gl.readPixels(0, 0, w, h, gl.RGBA, gl.UNSIGNED_BYTE, px);
          const out = [];
          for (let y = 4; y < h; y += 5) for (let x = 4; x < w; x += 5) { const k = 4 * (y * w + x); if (P[k + 3] > 0.5) out.push([x, y, px[k], px[k + 1], px[k + 2]]); }
          return out;
        })()`);
        const sel = await grab();
        await key("Escape", 0);
        await waitFor(() => read("!window.__marcam.state.tree.selected && !window.__marcam.state.tree.pickMesh"), "nothing selected", 10000 * SLACK).catch(() => {});
        await settled();
        await drawn("the stock exact with nothing selected");
        const bare = await grab();
        await shot("selected_none");
        await click("#tree .tree-op", "Dome");
        await waitFor(() => read("!!window.__marcam.state.tree.pickMesh"), "picking on it", 60000 * SLACK).catch(() => {});
        await settled();
        await drawn("the stock exact with the operation selected");
        const of = new Map(bare.map((q) => [`${q[0]},${q[1]}`, q]));
        let off = 0, worst = 0, n = 0;
        for (const q of sel) {
          const b = of.get(`${q[0]},${q[1]}`);
          if (!b) continue;
          n++;
          const d = Math.max(Math.abs(q[2] - b[2]), Math.abs(q[3] - b[3]), Math.abs(q[4] - b[4]));
          if (d > 3) off++;
          worst = Math.max(worst, d);
        }
        check("the stock is opaque with an operation selected: its pixels as with none, nothing behind it through it", n > 2000 && sel.length === bare.length && off === 0, JSON.stringify({ n, sel: sel.length, bare: bare.length, off, worst }));
        while ((await read("window.__marcam.machining.state.view.paths")) !== paths) await read("window.__marcam.machining.toggle('paths')");
      }
    }
    // a face clicked on the view through the stock: the pick changes, and back
    const spot = await read(`(() => {
      const t = window.__marcam.state.tree, v = window.__marcam.state.three;
      const el = v.renderer.domElement, b = el.getBoundingClientRect(), ray = new v.THREE.Raycaster();
      for (let i = 4; i < 60; i++) for (let j = 4; j < 60; j++) {
        const x = i / 64, y = j / 64;
        const hits = [[0, 0], [3, 0], [-3, 0], [0, 3], [0, -3]].map(([dx, dy]) => { ray.setFromCamera(new v.THREE.Vector2(2 * (x + dx / b.width) - 1, 1 - 2 * (y + dy / b.height)), v.camera); const h = ray.intersectObject(t.pickMesh)[0]; return h ? t.pick.byFace.get(t.regions.list[t.regions.of[h.faceIndex]].id)?.[0]?.id : null; });
        if (hits[0] && hits.every((h) => h === hits[0]) && document.elementFromPoint(b.left + x * b.width, b.top + y * b.height) === el) return { x: b.left + x * b.width, y: b.top + y * b.height, id: hits[0], had: t.pick.sel.has(hits[0]) };
      }
      return null;
    })()`);
    const press = async () => {
      for (const t of ["mouseMoved", "mousePressed", "mouseReleased"]) await S("Input.dispatchMouseEvent", { type: t, x: spot.x, y: spot.y, button: t === "mouseMoved" ? "none" : "left", clickCount: t === "mouseMoved" ? 0 : 1 });
      await settled();
      await waitFor(() => read("document.body.dataset.state !== 'busy'"), "planned", 120000 * SLACK).catch(() => {});
      await sleep(1000);
      return read(`window.__marcam.state.tree.pick?.sel.has(${JSON.stringify(spot?.id)}) ?? null`);
    };
    const one = spot ? await press() : null;
    await shot("selected_picked");
    const two = spot ? await press() : null;
    check("a face clicked on the stock: picked (or not any more), and by a second click as it was", !!spot && one === !spot.had && two === spot.had, JSON.stringify({ spot, one, two }));
    if (!soft) {
      await drawn("the stock exact again");
      r = await now();
      check("after the picks, planned again: the exact stock, the picks over it", r.exact && !r.sampled && r.picks && r.over, JSON.stringify(r));
      // played with the operation selected
      await waitFor(() => read("!document.getElementById('vtPlay').disabled"), "the play button enabled", 60000 * SLACK).catch(() => {});
      await click(".view-toggles button[title^='Play']");
      await waitFor(() => read("(() => { const m = window.__marcam.machining.state; return !!m.session && !!m.stock && m.expanded && !m.busy; })()"), "the playback with its stock", 240000 * SLACK).catch(() => {});
      await read("(() => { const s = document.getElementById('simSpeed'); s.value = '1.5'; s.dispatchEvent(new Event('input')); s.dispatchEvent(new Event('change')); return true; })()");
      // (it plays by itself once opened: paused then)
      await waitFor(() => read("window.__marcam.machining.state.playing"), "playing by itself", 15000 * SLACK).catch(() => {});
      if (await read("window.__marcam.machining.state.playing")) await click("#simPlay");
      await waitFor(() => read("!window.__marcam.machining.state.playing"), "paused", 15000 * SLACK).catch(() => {});
      await sleep(500);
      await drawn("the playback's stock exact");
      r = await now();
      check("the playback's controls open and paused: the exact stock, the picks over it", r.exact && !r.columns && r.picks && r.over, JSON.stringify(r));
      await read("window.__marcam.machining.seek(0).then(() => true)");
      await sleep(500);
      await drawn("the start");
      await waitFor(() => read("!window.__marcam.machining.state.busy"), "at its start", 60000 * SLACK).catch(() => {});
      if (!(await read("window.__marcam.machining.state.playing"))) await click("#simPlay");
      await waitFor(() => read("window.__marcam.machining.state.playing"), "playing", 10000 * SLACK).catch(() => {});
      const pl = await read(`(async () => {
        const m = window.__marcam.machining.state, t = window.__marcam.state.tree;
        ${SEEN}
        const frame = () => new Promise((z) => requestAnimationFrame(() => z(performance.now())));
        let frames = 0, exact = 0, picks = 0, last = await frame();
        const cut0 = m.exact?.uniforms.exCut.value ?? 0;
        for (const t0 = last; frames < 60 || last - t0 < 2500; ) {
          last = await frame();
          if (!m.playing) break;
          frames++;
          if ((seenOf(m.exact?.quad) || seenOf(m.exactMesh?.group) || seenOf(m.exactMesh?.patch)) && !seenOf(m.stockMesh)) exact++;
          if (seenOf(t.pickMesh)) picks++;
        }
        return JSON.stringify({ frames, exact, picks, moved: (m.exact?.uniforms.exCut.value ?? 0) - cut0, sel: t.selected });
      })()`).then(JSON.parse);
      await shot("selected_playing");
      check("played with the operation selected: every frame the exact stock, cut to the playhead, the picks out of the way", pl.frames >= 50 && pl.exact === pl.frames && pl.picks === 0 && pl.moved > 0 && !!pl.sel, JSON.stringify(pl));
      if (await read("window.__marcam.machining.state.playing")) await click("#simPlay");
      await click("#simEnd");
      await sleep(1000);
      await drawn("the end");
    }
    // a setup added, continuing: its piece, nothing cut yet
    await click("#treeAddSetup");
    await settled();
    await waitFor(() => read("document.body.dataset.state === 'done'"), "planned", 120000 * SLACK).catch(() => {});
    await click("#tree .tree-setup.active [data-act=setup]");
    await settled();
    if (!soft) {
      await waitFor(() => read("window.__marcam.machining.state.exact?.base === 1"), "the carried piece's exact stock", 120000 * SLACK).catch(() => {});
      await drawn("the carried piece drawn exact");
      r = await now();
      await shot("carried_no_operation");
      check("a setup continuing, no operation in it yet: the piece it got drawn exact, its earlier cuts in it, nothing to play", r.exact && r.complete && !r.columns && r.base === 1 && r.pieces > 100 && r.segments === 0 && r.play === true, JSON.stringify(r));
    }
    // its Part: the piece's own screen, as before
    await click("#tree .tree-setup.active [data-act=part]");
    await settled();
    await sleep(800);
    const pt = await read(`(() => { const v = window.__marcam.state.three, m = window.__marcam.machining.state; ${SEEN} return JSON.stringify({ exact: (seenOf(m.exact?.quad) || seenOf(m.exactMesh?.group) || seenOf(m.exactMesh?.patch)), piece: v.groups.stock.visible && v.groups.stock.children.some((c) => c.userData.carried && c.visible) }); })()`).then(JSON.parse);
    check("its Part selected: the carried piece itself, to move, not the exact stock over it", !pt.exact && pt.piece, JSON.stringify(pt));
    await clean("sharp with an operation selected");
  }
  if (want("New while an example loads")) {
    // (New clicked while the example was still loading: the example came back over it) held back
    // as a slow disk would: its file answered only after New is done
    await S("Page.navigate", { url });
    await waitFor(() => read("!!document.getElementById('status') && !/Loading engine/i.test(document.getElementById('status').textContent) && document.body.dataset.state !== 'busy'"), "the app", 120000 * SLACK);
    await sleep(1000);
    await S("Fetch.enable", { patterns: [{ urlPattern: "*/examples/plate/*" }] });
    const held = () => events.filter((e) => e.method === "Fetch.requestPaused").map((e) => e.params.requestId);
    await read("(() => { const s = document.getElementById('example'); s.value = 'plate'; s.dispatchEvent(new Event('change', { bubbles: true })); })()");
    await click("#loadExample");
    await waitFor(() => held().length >= 2, "the example's files asked for", 20000);
    await click("#menuFile > summary");
    await sleep(200);
    await click("#projectNew");
    await waitFor(() => read("/No setups yet/.test(document.getElementById('emptyState')?.textContent || '')"), "the new project", 30000).catch(() => {});
    for (const requestId of held()) await S("Fetch.continueRequest", { requestId });
    await sleep(3000);
    await S("Fetch.disable");
    await settled();
    const after = await read(`({ setups: document.querySelectorAll('#tree .tree-setup').length, empty: document.getElementById('emptyState')?.textContent || '', status: document.getElementById('status').textContent })`);
    await shot("new_while_example_loads");
    check("New while an example loads: the new project stays (the example does not come back over it)", after.setups === 0 && /No setups yet/.test(after.empty), JSON.stringify(after));
  }
}
