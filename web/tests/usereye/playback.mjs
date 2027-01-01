// usereye: the stock and the playback: the stock without a click, one background simulation, Alt+Up,
// the playback in 3D, an old project's Rotary finish along, the holder's near miss, the warnings and
// errors bar.
// Run by web/tests/usereye.mjs, in its order (after the views before it); the harness (the browser,
// check, shot, want, SECTION_S, the options) is ./common.mjs. The helpers it takes from the views
// before it come in `shared`.

import { mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { sleep, waitFor } from "../harness.mjs";
import { S, SLACK, VISIBLE, appUp, check, clean, click, key, openIssues, read, root, shot, softDrawn, storedZip, type,
  url, viewRect, want, where } from "./common.mjs";

export default async function (shared) {
  const { settled } = shared;
  // ---------------------------------------------------------------- the stock without a click
  // (Mar: "the sim is kinda glitchy to get started. I have to click on the window to get the
  // machining sim to get the stock and show the cuts") the grid set Ultra (too slow to run by
  // itself), the stock shown, the knob's mesh roughing and finish loaded: its simulated stock
  // on the screen, with nothing clicked or moved over the view; and the playback's line says
  // what is shown
  if (want("the stock without a click")) {
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    // (the stock shown before the project is loaded, as it is left from one day to the next:
    // the simulation was asked for while the plan was still under way, and dropped)
    const on = await read("[...document.querySelectorAll('.view-toggles button')].find((b) => /Simulated stock/.test(b.title))?.getAttribute('aria-pressed') === 'true'");
    if (!on) await click(".view-toggles button[title^='Simulated stock']");
    // (and another project open before it, its stock in 3D still being made when this one is
    // loaded: that work stopped at once, not left in front of this project's simulation, which
    // waited minutes behind it)
    await read("(() => { window.confirm = () => true; const s = document.getElementById('example'); s.value = 'knob'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#loadExample");
    const building = await waitFor(() => read("!!window.__marcam.state.sim?.surfacing"), "the knob's stock in 3D being made", 120000 * SLACK).then(() => true, () => false);
    await read("(() => { window.confirm = () => true; const r = document.getElementById('simRes'); r.value = 'ultra'; r.dispatchEvent(new Event('change', { bubbles: true })); const s = document.getElementById('example'); s.value = 'knob_finish'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#loadExample");
    await sleep(1000);
    const leftOver = await read("window.__marcam.inFlight().filter((c) => c.cmd === 'simSurface' || c.cmd === 'simHeavy').length");
    check("another project loaded while the one before's stock in 3D was being made: that work stopped at once", leftOver === 0, JSON.stringify({ building, leftOver }));
    // (from here nothing is clicked, nothing moved over the view)
    await settled();
    // (the background simulation's stock, or the sim's stock drawn exact in its place)
    const shown = await waitFor(() => read("(() => { const v = window.__marcam.state.three; const g = v?.groups?.simFinal; const ex = window.__marcam.state.machining.exact; return !!window.__marcam.state.sim && ((!!g && g.visible && g.children.length > 0) || (!!ex?.quad.visible && !!ex.complete)); })()"), "the stock, by itself", 240000 * SLACK).catch(() => false);
    await sleep(1500);
    const img = await shot("stock_without_a_click");
    const vr = await viewRect();
    // (the stock drawn: coloured pixels in the view, not just the background)
    let px = 0;
    for (let y = vr[1]; y < vr[1] + vr[3]; y += 3)
      for (let x = vr[0]; x < vr[0] + vr[2]; x += 3) {
        const c = img.at(x, y);
        if (c[2] > 120 && c[0] < 140) px++;
      }
    const backend = await read("window.__marcam.state.simBackend || ''");
    check("the stock simulated and drawn after the plan with nothing clicked, the stock shown before loading (the grid too slow to run by itself: Coarse first)", shown && px > 300, JSON.stringify({ shown, px, backend }));
    await read("(() => { const r = document.getElementById('simRes'); r.value = 'normal'; r.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await clean("the stock without a click");
  }
  // (full-17, Windows: after one edit, the stock shown, the same stock was simulated two and
  // three times over, back to back, 20 minutes: the plan's own background run, and another
  // asked for by the playback opening again before the first had its stock) one edit, one
  // background simulation of its results
  if (want("one background simulation per edit")) {
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; const s = document.getElementById('example'); s.value = 'knob'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#loadExample");
    await settled();
    const on = await read("[...document.querySelectorAll('.view-toggles button')].find((b) => /Simulated stock/.test(b.title))?.getAttribute('aria-pressed') === 'true'");
    if (!on) await click(".view-toggles button[title^='Simulated stock']");
    const simDone = () => waitFor(() => read("!!window.__marcam.state.sim && !window.__marcam.simLock.busy && !window.__marcam.simLock.waiting && !window.__marcam.inFlight().some((c) => c.cmd === 'simulate' || c.cmd === 'simSurface') && window.__marcam.planIdle()"), "the stock simulated", 600000 * SLACK).then(() => true, () => false);
    await simDone();
    await settled();
    const sims0 = await read("window.__marcam.calls.simulate || 0");
    // the edit (every operation's feed, in the project's text, as the frame-budget test makes it)
    const edited = await read(`(() => { const t = document.getElementById('job'); const j = JSON.parse(t.value); let n = 0; for (const x of [...(j.programs || []), ...(j.setups || [])]) for (const o of x.operations || []) if (o.feed) (o.feed = Math.round(o.feed * 0.9), n++); t.value = JSON.stringify(j, null, 2); t.dispatchEvent(new Event('input', { bubbles: true })); return n; })()`);
    await sleep(800);
    await waitFor(() => read("window.__marcam.planIdle() && document.body.dataset.state !== 'busy'"), "the replan", 240000 * SLACK).catch(() => {});
    const done = await simDone();
    await sleep(1500);
    const sims = (await read("window.__marcam.calls.simulate || 0")) - sims0;
    const res = await read("document.getElementById('simRes').value");
    check("one edit with the stock shown: its stock simulated once in the background (Coarse, then the grid chosen), not again and again", done && edited > 0 && sims >= 1 && sims <= (res === "coarse" ? 1 : 2), JSON.stringify({ done, edited, sims, res }));
    await clean("one background simulation per edit");
  }
  // ---------------------------------------------------------------- Alt+Up after a click
  // (an operation clicked by its name, then Alt+Up: the keys went to the page, not the tree,
  // and nothing moved) the plate's third operation clicked, Alt+Up: one place up; Ctrl+Z back
  if (want("Alt+Up after a click")) {
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; const s = document.getElementById('example'); s.value = 'plate'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#loadExample");
    await settled();
    const order = () => read("JSON.stringify(JSON.parse(document.getElementById('job').value).setups[0].outputs[0].operations)").then(JSON.parse);
    const before = await order();
    const third = before[2];
    await click(`#tree .tree-op[data-op=${third}] .tree-label`);
    await sleep(300);
    await S("Input.dispatchKeyEvent", { type: "keyDown", key: "ArrowUp", code: "ArrowUp", modifiers: 1, windowsVirtualKeyCode: 38 });
    await S("Input.dispatchKeyEvent", { type: "keyUp", key: "ArrowUp", code: "ArrowUp", modifiers: 1, windowsVirtualKeyCode: 38 });
    await sleep(800);
    await settled();
    const after = await order();
    check("an operation clicked by its name, then Alt+Up: one place up", after.indexOf(third) === 1 && after.length === before.length, JSON.stringify({ before, after }));
    await key("z", 2);
    await settled();
    await clean("Alt+Up after a click");
  }
  // ---------------------------------------------------------------- the playback in 3D
  // (Mar: "the simulation should be more realistic: there is no way these weird rectangular
  // spiky slices would happen") the knob's mesh roughing and finish played with the stock
  // shown: the stock is the one in 3D (made in tiles as the tool goes), and at the end of the
  // finish it is round (the knob is turned: the same radius all round at each X, no fins)
  if (want("the playback in 3D")) {
    // (what the sections before left in the browser's storage -- a resolution, the view's toggles --
    // is not this section's: it starts from the app's own defaults, as a first visit does)
    await read("(() => { for (const k of Object.keys(localStorage)) if (/^marcam[.](simRes|view[.])/.test(k)) localStorage.removeItem(k); return true; })()");
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; const s = document.getElementById('example'); s.value = 'knob_finish'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#loadExample");
    await settled();
    if (!(await read("[...document.querySelectorAll('.view-toggles button')].find((b) => /Simulated stock/.test(b.title))?.getAttribute('aria-pressed') === 'true'"))) await click(".view-toggles button[title^='Simulated stock']");
    // (Play once it can be pressed, as a person waits for it: disabled while the playback opens)
    await waitFor(() => read("!document.getElementById('vtPlay').disabled"), "the play button enabled", 60000 * SLACK).catch(() => {});
    await click(".view-toggles button[title^='Play']");
    await waitFor(() => read("(() => { const m = window.__marcam.machining.state; return !!m.session && !!m.stock && m.expanded && !m.busy; })()"), "the playback with its stock", 240000 * SLACK).catch(() => {});
    await waitFor(() => where("#simEnd"), "the playback's controls", 60000 * SLACK).catch(() => {});
    if (await read("window.__marcam.machining.state.playing")) await click("#simPlay");
    // to the end, as the bar is dragged there
    await click("#simEnd");
    await waitFor(() => read("(() => { const m = window.__marcam.machining.state; return !m.busy && m.pos >= m.session.segments; })()"), "the end", 300000 * SLACK).catch(() => {});
    await sleep(1500);
    await shot("playback_3d_end");
    const st = await read(`(() => {
      const m = window.__marcam.machining.state;
      if (!m.solid || !m.tiles) return JSON.stringify({ solid: !!m.solid });
      // the stock's radius round the axis in slices of X across the knob's finished body
      const by = new Map();
      for (const t of m.tiles.values()) {
        const a = t.geometry.attributes.position.array;
        for (let k = 0; k < a.length; k += 3) {
          const x = a[k], r = Math.hypot(a[k + 1], a[k + 2]);
          if (x < -28 || x > -12 || r < 2) continue;
          const key = Math.round(x * 2);
          if (!by.has(key)) by.set(key, []);
          by.get(key).push(r);
        }
      }
      // in each slice the outermost surface: its spread round the axis (fins). A slice at a
      // shoulder, its outermost radius not its neighbours', holds the step's face too: left out
      const rows = [];
      for (const [k, rs] of by) {
        rs.sort((p, q) => q - p);
        const top = rs.slice(0, Math.max(8, Math.floor(rs.length / 4)));
        if (top.length >= 8) rows.push({ k, r: top[0], spread: top[0] - top[top.length - 1] });
      }
      rows.sort((a, b) => a.k - b.k);
      let worst = 0, slices = 0, shoulders = 0;
      rows.forEach((w, i) => {
        const near = [rows[i - 1], rows[i + 1]].filter((n) => n && Math.abs(n.k - w.k) === 1);
        if (near.length < 2 || near.some((n) => Math.abs(n.r - w.r) > 0.3)) return void shoulders++;
        slices++;
        worst = Math.max(worst, w.spread);
      });
      return JSON.stringify({ solid: true, tiles: m.tiles.size, slices, shoulders, worst: +worst.toFixed(3) });
    })()`).then(JSON.parse);
    check("the playback's stock is the one in 3D, and the turned knob's finished body is round at the end (no fins: the outer surface within 0.5 mm all round in each slice)",
      st.solid && st.tiles > 0 && st.slices > 10 && st.worst < 0.5, JSON.stringify(st));
    // (Mar: the simulation's jagged edges) the turned body shaded from the tool's own surface,
    // not the grid's facets: on its outer surface the drawn normals point out from the axis
    // at least as well as the facets' would, and they are not the facets'
    {
      const sh = await read(`(() => {
        const m = window.__marcam.machining.state;
        let n = 0, own = 0, facet = 0, differ = 0;
        for (const t of m.tiles.values()) {
          const g = t.geometry, a = g.attributes.position.array, nv = g.attributes.normal.array;
          const f = g.clone();
          f.computeVertexNormals();
          const fv = f.attributes.normal.array;
          for (let k = 0; k < a.length; k += 3) {
            const x = a[k], r = Math.hypot(a[k + 1], a[k + 2]);
            if (x < -26 || x > -14 || r < 2) continue;
            const ry = a[k + 1] / r, rz = a[k + 2] / r;
            const d1 = nv[k + 1] * ry + nv[k + 2] * rz, d2 = fv[k + 1] * ry + fv[k + 2] * rz;
            // (the outer surface: facing out)
            if (d2 < 0.5) continue;
            n++;
            if (d1 > 0.97) own++;
            if (d2 > 0.97) facet++;
            if (Math.hypot(nv[k] - fv[k], nv[k + 1] - fv[k + 1], nv[k + 2] - fv[k + 2]) > 1e-3) differ++;
          }
          f.dispose();
        }
        return JSON.stringify({ n, own: +(own / n).toFixed(3), facet: +(facet / n).toFixed(3), differ: +(differ / n).toFixed(3) });
      })()`).then(JSON.parse);
      check("the playback's stock shaded from the tool's own surface: on the turned body its normals point out from the axis (as well as the grid's facets' at least) and are not the facets'",
        sh.n > 500 && sh.own >= sh.facet - 0.01 && sh.own > 0.6 && sh.differ > 0.5, JSON.stringify(sh));
    }
    // (Mar: "there cant be visual artifacts as that defeats the point of the sim") the
    // playback's stock drawn exact once the view rests: the bar less the tool's own swept
    // volumes, a ray each pixel (web/gpu/exact.js), shown instead of the grid's tiles; the
    // knob's knurl and turned body in their operations' colours on screen. (A browser
    // drawing without a GPU keeps the tiles: said, not checked.)
    {
      const soft = await softDrawn();
      if (soft) console.log(`      (the exact stock skipped: ${soft})`);
      else {
        await waitFor(() => read("!!window.__marcam.machining.state.exact?.complete"), "the stock drawn exact", 120000 * SLACK).catch(() => {});
        await shot("playback_exact");
        const ex = await read(`(() => {
          const m = window.__marcam.machining.state, v = window.__marcam.state.three;
          const c = v.renderer.domElement, w = c.width, h = c.height;
          const cv = document.createElement('canvas'); cv.width = w; cv.height = h;
          const cx = cv.getContext('2d'); cx.drawImage(c, 0, 0);
          const px = cx.getImageData(0, 0, w, h).data;
          // the pixels near each operation's colour (sRGB, as drawn: lit, so by hue)
          const hue = (r, g, b) => { const mx = Math.max(r, g, b), mn = Math.min(r, g, b); if (mx - mn < 30) return -1; let H = mx === r ? (g - b) / (mx - mn) : mx === g ? 2 + (b - r) / (mx - mn) : 4 + (r - g) / (mx - mn); return ((H * 60) + 360) % 360; };
          const want = m.session.ops.map((o) => { const [r, g, b] = m.colors[o.tag] || [0, 0, 0]; return { tag: o.tag, h: hue(r * 255, g * 255, b * 255) }; });
          const seen = Object.fromEntries(want.map((o) => [o.tag, 0]));
          for (let i = 0; i < px.length; i += 16) {
            const H = hue(px[i], px[i + 1], px[i + 2]);
            if (H < 0) continue;
            for (const o of want) if (o.h >= 0 && Math.min(Math.abs(H - o.h), 360 - Math.abs(H - o.h)) < 12) seen[o.tag]++;
          }
          return JSON.stringify({ complete: !!m.exact?.complete, shown: !!(m.exact?.quad.visible || m.exactMesh?.seen), tiles: !!m.stockMesh?.visible, settle: Math.round(m.exact?.settleMs || -1), seen });
        })()`).then(JSON.parse);
        const tags = Object.values(ex.seen);
        check("the playback's stock drawn exact once the view rests (the tool's own swept volumes, not the grid's tiles), its operations' colours on screen",
          ex.complete && ex.shown && !ex.tiles && tags.filter((n) => n > 50).length >= 2, JSON.stringify(ex));
        // turned, the view shows the tiles at once, and the exact stock again once it rests
        const back = await read(`(async () => {
          const v = window.__marcam.state.three, m = window.__marcam.machining.state;
          // (the view drawn again for the new camera: not the drawing of the one before)
          const key0 = m.exact?.key;
          v.camera.position.applyAxisAngle(new v.THREE.Vector3(0, 0, 1), 0.2);
          v.controls.update();
          window.__marcam.kickView?.();
          await new Promise((r) => setTimeout(r, 60));
          const moving = { exact: !!(m.exact?.quad.visible || m.exactMesh?.seen), tiles: !!m.stockMesh?.visible };
          const t0 = performance.now();
          while (!(m.exact?.complete && m.exact.key !== key0) && performance.now() - t0 < 20000) await new Promise((r) => setTimeout(r, 50));
          // (what held it, if anything: the page's frames, the view's state)
          let raf = 0;
          const r0 = performance.now();
          await new Promise((res) => { const f = () => { raf++; if (performance.now() - r0 < 500) requestAnimationFrame(f); else res(); }; requestAnimationFrame(f); setTimeout(res, 1000); });
          const why = { vis: document.visibilityState, focus: document.hasFocus(), raf, ready: !!m.exact?.ready, progress: m.exact?.progress, open: m.open, solid: m.solid, size: [v.renderer.domElement.width, v.renderer.domElement.height] };
          return JSON.stringify({ moving, again: !!m.exact?.complete && !!(m.exact?.quad.visible || m.exactMesh?.seen), ms: Math.round(performance.now() - t0), why });
        })()`).then(JSON.parse);
        check("the view turned: the exact stock at once (drawn coarser while it moves, never the grid's tiles), drawn pixel for pixel again once it rests (within 2 s)", back.moving.exact && !back.moving.tiles && back.again && back.ms < 2000 * SLACK, JSON.stringify(back));
        // (Mar: "It still goes fuzzy during a view move or a zoom and then clears up. ... Always
        // display the clear view") turning and zooming the view, frame after frame: every frame
        // the stock the exact one (never the grid's tiles), drawn anew for each new view
        {
          const ev = await read(`(async () => {
            const v = window.__marcam.state.three, m = window.__marcam.machining.state;
            const T = v.controls.target.clone(), ax = new v.THREE.Vector3(0, 0, 1);
            const frame = () => new Promise((r) => requestAnimationFrame(() => r(performance.now())));
            let frames = 0, exact = 0, fresh = 0, last = await frame();
            const dts = [];
            for (let i = 0; i < 90; i++) {
              const key0 = m.exact?.key;
              if (i < 45) v.camera.position.sub(T).applyAxisAngle(ax, 0.02).add(T);
              else v.camera.position.sub(T).multiplyScalar(0.985).add(T);
              v.controls.update();
              window.__marcam.kickView?.();
              const t = await frame();
              dts.push(t - last);
              last = t;
              frames++;
              if ((m.exact?.quad.visible || m.exactMesh?.seen) && !m.stockMesh?.visible) exact++;
              // (a new picture: cast for it, or the mesh drawn in it)
              if (m.exact?.key !== key0 || m.exactMesh?.seen) fresh++;
            }
            dts.sort((a, b) => a - b);
            return JSON.stringify({ frames, exact, fresh, medianMs: +dts[dts.length >> 1].toFixed(1), p95Ms: +dts[Math.floor(dts.length * 0.95)].toFixed(1), scale: +(m.exact?.scale || 0).toFixed(2) });
          })()`).then(JSON.parse);
          check("turning and zooming the view: every frame the exact stock (never the grid's tiles), drawn anew each frame", ev.frames === 90 && ev.exact === 90 && ev.fresh >= 88, JSON.stringify(ev));
          console.log(`      (orbit and zoom: median frame ${ev.medianMs} ms, 95% ${ev.p95Ms} ms, live scale ${ev.scale})`);
        }
        // (Mar: "the clear view should also be displayed during playback while the tool is
        // removing material") played at x1 and x10: every frame the exact stock, cut to the
        // playhead (never the grid's tiles)
        {
          await read("window.__marcam.machining.seek(0).then(() => true)");
          await waitFor(() => read("!window.__marcam.state.machining.busy"), "the playback at its start", 60000 * SLACK).catch(() => {});
          for (const sp of ["0", "1"]) {
            await read(`(() => { const s = document.getElementById('simSpeed'); s.value = '${sp}'; s.dispatchEvent(new Event('input')); s.dispatchEvent(new Event('change')); return true; })()`);
            if (!(await read("window.__marcam.state.machining.playing"))) await click("#simPlay");
            await sleep(500);
            const pl = await read(`(async () => {
              const m = window.__marcam.machining.state;
              const frame = () => new Promise((r) => requestAnimationFrame(() => r(performance.now())));
              let frames = 0, exact = 0, moved = 0, last = await frame(), cut0 = m.exact?.uniforms.exCut.value;
              const dts = [];
              // (2.5 s of it, 60 frames at least: at x1 a move takes a second and more)
              for (const t0 = last; frames < 60 || last - t0 < 2500; ) {
                const t = await frame();
                dts.push(t - last);
                last = t;
                if (!m.playing) break;
                frames++;
                if ((m.exact?.quad.visible || m.exactMesh?.seen) && !m.stockMesh?.visible) exact++;
              }
              moved = (m.exact?.uniforms.exCut.value ?? 0) - (cut0 ?? 0);
              dts.sort((a, b) => a - b);
              return JSON.stringify({ frames, exact, moved, medianMs: +dts[dts.length >> 1].toFixed(1), p95Ms: +dts[Math.floor(dts.length * 0.95)].toFixed(1) });
            })()`).then(JSON.parse);
            check(`played at x${sp === "0" ? 1 : 10}: every frame the exact stock, cut to the playhead (never the grid's tiles)`, pl.frames >= 50 && pl.exact === pl.frames && pl.moved > 0, JSON.stringify(pl));
            console.log(`      (playing at x${sp === "0" ? 1 : 10}: median frame ${pl.medianMs} ms, 95% ${pl.p95Ms} ms)`);
          }
          if (await read("window.__marcam.state.machining.playing")) await click("#simPlay");
          // (Mar: "yes I want playback sped up too") with the mesh kept for it, at x100 and dragged back by
          // the slider's thumb: the stock shown near the playhead all along (with a GPU; a software one
          // has the page's workers and its drawing share the cores)
          if (process.env.MARCAM_E2E_GPU) {
            await waitFor(() => read("!!window.__marcam.machining.state.exactMesh?.allPrepared"), "the mesh kept for the playback", 120000);
            const follow = (ms) => read(`(async () => {
              const m = window.__marcam.machining.state, x = m.exactMesh, t0 = performance.now();
              let n = 0, meshed = 0, moved = 0, was = null; const gap = [];
              while (performance.now() - t0 < ${ms}) {
                await new Promise((r) => requestAnimationFrame(r));
                n++;
                if (x.patch.visible) meshed++;
                if (x.patchCut !== was) { moved++; was = x.patchCut; }
                gap.push(Math.abs(m.exact.uniforms.exCut.value - x.patchCut));
              }
              gap.sort((a, b) => a - b);
              return { n, meshed, moved, at: [m.exact.uniforms.exCut.value, x.patchCut], behind: { median: gap[gap.length >> 1], max: gap[gap.length - 1] }, speed: document.getElementById('simSpeedLabel').textContent };
            })()`);
            await read("(() => { const s = document.getElementById('simSpeed'); s.value = '2'; s.dispatchEvent(new Event('input')); s.dispatchEvent(new Event('change')); return true; })()");
            await click("#simPlay");
            await sleep(400);
            const f = await follow(2000);
            await click("#simPlay");
            check("played at x100: the mesh in every frame, the stock in it moving on and near the playhead", f.meshed >= f.n - 2 && f.moved >= 0.3 * f.n && f.behind.median <= 200, JSON.stringify(f));
            const bar = await read("(() => { const r = document.getElementById('simScrub').getBoundingClientRect(), s = document.getElementById('simScrub'); return [r.left, r.top + r.height / 2, r.width, +s.value / +s.max]; })()");
            const x0 = bar[0] + 8 + (bar[2] - 16) * bar[3];
            await S("Input.dispatchMouseEvent", { type: "mousePressed", x: x0, y: bar[1], button: "left", clickCount: 1 });
            const back = follow(1500);
            for (let i = 1; i <= 20; i++) {
              await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: x0 + (bar[0] + 8 - x0) * (i / 20), y: bar[1], button: "left", buttons: 1 });
              await sleep(40);
            }
            const g = await back;
            await S("Input.dispatchMouseEvent", { type: "mouseReleased", x: bar[0] + 8, y: bar[1], button: "left", clickCount: 1 });
            check("the slider dragged back to the start: the stock went back with it", g.moved >= 4 && g.at[0] === g.at[1], JSON.stringify(g));
            await waitFor(() => read("!window.__marcam.state.machining.busy"), "the playback there", 60000 * SLACK).catch(() => {});
          }
        }
        // close in 16 and 64 times on the stock's surface (at the view's middle, as a person
        // zooms on a feature): the exact stock still whole surfaces and clean edges there, no
        // speckle (the camera's nearness once left its cut stock salt and pepper): few pixels
        // unlike all four of their neighbours. And with the camera inside the stock (closed in
        // past its surface): what is nearer than the view's near plane cut away flat
        for (const k of [16, 64, "inside"]) {
          const z = await read(`(async () => {
            const v = window.__marcam.state.three, m = window.__marcam.machining.state;
            const key0 = m.exact?.key;
            const rc = new v.THREE.Raycaster();
            rc.setFromCamera(new v.THREE.Vector2(0, 0), v.camera);
            const was = m.stockMesh.visible;
            m.stockMesh.visible = true;
            const h = rc.intersectObject(m.stockMesh, true)[0];
            m.stockMesh.visible = was;
            if (!h) return JSON.stringify({ hit: false });
            const dir = h.point.clone().sub(v.camera.position).normalize();
            const target = ${k === "inside" ? "h.point.clone().addScaledVector(dir, 2)" : "h.point.clone()"};
            const p = ${k === "inside" ? "target.clone().addScaledVector(dir, -0.5)" : `v.camera.position.clone().sub(h.point).multiplyScalar(${1 / k}).add(h.point)`};
            v.camera.position.copy(p);
            v.controls.target.copy(target);
            v.controls.update();
            window.__marcam.kickView?.();
            await new Promise((r) => setTimeout(r, 100));
            const t0 = performance.now();
            while (!(m.exact?.complete && m.exact.key !== key0) && performance.now() - t0 < 20000) await new Promise((r) => setTimeout(r, 50));
            await new Promise((r) => setTimeout(r, 200));
            const c = v.renderer.domElement, w = c.width, hh = c.height;
            const cv = document.createElement('canvas'); cv.width = w; cv.height = hh;
            const cx = cv.getContext('2d'); cx.drawImage(c, 0, 0);
            const px = cx.getImageData(0, 0, w, hh).data;
            const at = (x, y) => 4 * (y * w + x);
            const diff = (i, j) => Math.abs(px[i] - px[j]) + Math.abs(px[i + 1] - px[j + 1]) + Math.abs(px[i + 2] - px[j + 2]);
            let drawn = 0, lone = 0;
            for (let y = 1; y < hh - 1; y += 2) for (let x = 1; x < w - 1; x += 2) {
              const i = at(x, y);
              if (px[i] + px[i + 1] + px[i + 2] < 30) continue;
              drawn++;
              if ([at(x - 1, y), at(x + 1, y), at(x, y - 1), at(x, y + 1)].every((j) => diff(i, j) > 60)) lone++;
            }
            return JSON.stringify({ hit: true, complete: !!m.exact?.complete && m.exact.key !== key0, drawn, lone: +(lone / Math.max(1, drawn)).toFixed(4) });
          })()`).then(JSON.parse);
          await shot(`playback_exact_${k}x`);
          check(k === "inside" ? "the stock drawn exact with the camera inside it: cut away flat at the near plane, no speckle" : `the stock drawn exact closed in ${k} times: whole surfaces, no speckle (under 1% of pixels unlike all their neighbours)`, z.hit && z.complete && z.drawn > 1000 && z.lone < 0.01, JSON.stringify(z));
        }
      }
    }
    // (Mar: a 10 s scrub to the middle of the impeller) its snapshots built in the background
    // while it sits; then the bar clicked near the start and at three quarters, as a person
    // jumps: each there in a couple of seconds at most, and back at the end the same stock
    {
      const triangles = () => read("[...window.__marcam.machining.state.tiles.values()].reduce((n, t) => n + (t.geometry.index?.count || 0), 0)");
      // (at the end first, by its button: the checks before it played it from the start, as a
      // person might, and left it part way)
      if (await read("window.__marcam.machining.state.playing")) await click("#simPlay");
      await click("#simEnd");
      await waitFor(() => read("(() => { const m = window.__marcam.machining.state; return !m.busy && m.pos >= m.session.segments; })()"), "the end", 300000 * SLACK).catch(() => {});
      await sleep(800);
      const endTris = await triangles();
      const tWarm = Date.now();
      await waitFor(() => read("(() => { const m = window.__marcam.machining.state; return !!m.snapshotInfo && !m.warming; })()"), "the snapshots built", 120000 * SLACK).catch(() => {});
      const warmS = (Date.now() - tWarm) / 1000;
      // (2026-12-23: the exact picture's mesh calls kept the snapshots waiting, 62 s against 4 s) what they wait behind
      const blockers = await read(`JSON.stringify([["exactPatch", "mesh0"], ["exactMesh", "mesh3"], ["exactCast", "mesh1"], ["simSurface", "sim"], ["simHeavy", "sim"], ["simWarm", "sim"], ["planAndPost", "main"], ["restCheck", "rest"], ["exactGrid", "pool0"]].map(([cmd, worker]) => window.__marcam.machining.warmBlockers([{ cmd, worker }]).length))`).then(JSON.parse);
      check("the snapshots wait behind planning and the like, not behind the exact picture's mesh calls nor the 3D extras", JSON.stringify(blockers) === "[0,0,0,0,0,1,1,1,1]", `${JSON.stringify(blockers)}; built in ${warmS.toFixed(1)} s with the exact picture ${await read("!!window.__marcam.machining.state.exactMesh")}`);
      const info = await read("JSON.stringify({ built: (window.__marcam.machining.state.snapshots || []).length, ...window.__marcam.machining.state.snapshotInfo })").then(JSON.parse);
      const sr = await read("(() => { const r = document.getElementById('simScrub').getBoundingClientRect(); return [r.left, r.top + r.height / 2, r.width]; })()");
      const jumps = [];
      for (const f of [0.1, 0.75, 1]) {
        const x = sr[0] + 6 + (sr[2] - 12) * f;
        const t0 = Date.now();
        await S("Input.dispatchMouseEvent", { type: "mouseMoved", x, y: sr[1] });
        await S("Input.dispatchMouseEvent", { type: "mousePressed", x, y: sr[1], button: "left", clickCount: 1 });
        await S("Input.dispatchMouseEvent", { type: "mouseReleased", x, y: sr[1], button: "left", clickCount: 1 });
        const want = await read("+document.getElementById('simScrub').value");
        await sleep(100);
        await waitFor(() => read(`(() => { const m = window.__marcam.machining.state; return !m.busy && Math.abs(m.pos - ${want}) <= 2; })()`), `the playback at ${f}`, 60000 * SLACK).catch(() => {});
        jumps.push({ f, want, s: +((Date.now() - t0) / 1000).toFixed(2) });
      }
      await sleep(800);
      const backTris = await triangles();
      check("long jumps in the playback: its snapshots built while it sits (no more than the memory allows), each jump there in 2 s, back at the end the same stock",
        info.built === info.wanted && info.built >= 2 && info.mb <= 256 && jumps.every((j) => j.s < 2 * SLACK) && backTris === endTris, JSON.stringify({ info, jumps, endTris, backTris }));
    }
    await clean("the playback in 3D");
  }
  // ---------------------------------------------------------------- a Rotary finish along in an old project
  // (Mar, 2026-12-19: "yes remove duplicate op": Rotary finish "along" wrote the same G-code as
  // Rotary parallel "line") an old project (tests/fixtures/old_finish_along.marcam.toml, its
  // finish "Old finish" a Rotary finish with the pattern along) opened from File > Open: the
  // operation is listed as Rotary parallel, its Style Line, its id, name and output as they
  // were, its angular stepover (3) kept; the page makes the plan; and the Add operation list has no
  // Rotary finish (Mar, 2026-12-20: it went too, its "around" being Rotary parallel's Spiral)
  if (want("a Rotary finish along in an old project")) {
    // the project with the knob's mesh in one .marcam, as File > Save writes it (a bare .toml has no mesh)
    const file = join(mkdtempSync(join(tmpdir(), "marcam-oldalong-")), "old_finish_along.marcam");
    writeFileSync(file, storedZip([
      ["project.toml", readFileSync(join(root, "tests", "fixtures", "old_finish_along.marcam.toml"))],
      ["knob.stl", readFileSync(join(root, "examples", "knob", "knob.stl"))],
    ]));
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    {
      const doc = await S("DOM.getDocument");
      const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
      await S("DOM.setFileInputFiles", { files: [file], nodeId });
    }
    await waitFor(() => read("JSON.parse(document.getElementById('job').value).setups?.[0]?.operations?.some((o) => o.id === 'op2')"), "the old project", 180000 * SLACK).catch(() => {});
    await settled();
    await waitFor(() => read("document.body.dataset.state !== 'busy'"), "planned", 240000 * SLACK).catch(() => {});
    await settled();
    const op = await read("JSON.stringify((() => { const s = JSON.parse(document.getElementById('job').value).setups[0]; const o = s.operations.find((o) => o.id === 'op2'); return { type: o?.type, pattern: o?.pattern, name: o?.name, stepover_deg: o?.stepover_deg, x_range: o?.x_range, output: s.outputs.find((u) => u.operations.includes('op2'))?.name }; })())").then(JSON.parse);
    // its form: Rotary parallel, Style Line
    await click("#tree .tree-op[data-op=op2] .tree-label");
    await settled();
    const form = await read("JSON.stringify((() => { const f = document.getElementById('opForm'); const sel = f?.elements.pattern; return { pattern: sel?.value, shown: sel?.selectedOptions?.[0]?.textContent, options: sel ? [...sel.options].map((o) => o.value) : [], stepover_deg: f?.elements.stepover_deg?.value }; })())").then(JSON.parse);
    const gcode = await read("(window.__marcam.state.result?.programs || []).map((p) => (p.gcode || '').split('\\n').length).join()");
    await shot("old_finish_along");
    check("an old project with a Rotary finish along: listed as Rotary parallel, Style Line, its id, name, output and 3 degree stepover as they were, planned",
      op.type === "rotary_parallel" && op.pattern === "line" && op.name === "Old finish" && op.stepover_deg === 3 && op.x_range?.[0] === -21 && op.output === "old_finish_along" &&
        form.pattern === "line" && /^line$/i.test(form.shown || "") && form.options.includes("circular") && form.options.includes("spiral") && !form.options.includes("along") && Number(form.stepover_deg) === 3 && +gcode.split(",")[0] > 100,
      JSON.stringify({ op, form, gcode }));
    // the Add operation list: no Rotary finish (Mar, 2026-12-20: it was Rotary parallel's Line and Spiral
    // all along), and the engine still answers it, as Rotary parallel
    const offered = await read("JSON.stringify([...document.getElementById('treeAddType').options].map((o) => o.value))").then(JSON.parse);
    const alias = await read("(async () => { const d = JSON.parse(document.getElementById('job').value); const { result } = await window.__marcam.engine('opDefaults', d, { type: 'rotary_finish', setup: d.setups[0].id, tool: 3 }); return JSON.stringify({ type: result.type, pattern: result.pattern }); })()").then(JSON.parse);
    check("Add operation: no Rotary finish (Rotary parallel is, with Line, Circular and Spiral); opDefaults 'rotary_finish' answers with Rotary parallel's",
      offered.includes("rotary_parallel") && !offered.includes("rotary_finish") && alias.type === "rotary_parallel" && alias.pattern === "spiral", JSON.stringify({ offered, alias }));
    await clean("a Rotary finish along in an old project");
  }
  // ---------------------------------------------------------------- the holder check's near miss
  // (Mar's impeller turned end for end: its roughing shank 0.02 mm from the stock, and the
  // check said "clear") a pocket opened from File > Open, its tool's flutes 5 mm long: clear
  // 4.5 deep; its depth typed to 6 in its form: the shank runs down the pocket's walls, the
  // check in yellow, a near miss, no collision; typed back (4.5): clear again
  if (want("the holder check's near miss")) {
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    {
      const doc = await S("DOM.getDocument");
      const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
      await S("DOM.setFileInputFiles", { files: [join(root, "tests", "fixtures", "near_miss.marcam.toml")], nodeId });
    }
    await waitFor(() => read("!!document.getElementById('holderCheck') && document.body.dataset.state !== 'busy'"), "the near-miss project", 180000 * SLACK).catch(() => {});
    await settled();
    const holder = () => read(`(() => { const vis = ${VISIBLE}; const e = document.getElementById('holderCheck'); if (!e) return null; e.scrollIntoView({ block: 'nearest' }); const c = getComputedStyle(e); return { shown: vis(e), cls: e.className, text: e.textContent, bg: c.backgroundColor, fg: c.color }; })()`);
    await openIssues();
    const before = await holder();
    await click("#tree .tree-op[data-op=op1] .tree-label");
    await settled();
    const floorCss = "#opForm [name=depth]";
    const typeFloor = async (v) => {
      await click(floorCss);
      await key("a", 2);
      for (const ch of v) await type(ch);
      await S("Input.dispatchKeyEvent", { type: "keyDown", key: "Tab", code: "Tab", windowsVirtualKeyCode: 9 });
      await S("Input.dispatchKeyEvent", { type: "keyUp", key: "Tab", code: "Tab", windowsVirtualKeyCode: 9 });
      await sleep(1200);
      await settled();
      await waitFor(() => read("document.body.dataset.state !== 'busy'"), "planned", 240000 * SLACK).catch(() => {});
      await settled();
    };
    await typeFloor("6");
    const near = await holder();
    await shot("near_miss");
    await typeFloor("4.5");
    const after = await holder();
    check("the holder check: a pocket within its tool's flutes clear; typed deeper (6) than its 5 mm of flutes, a yellow near miss on the screen (no collision); typed back to 4.5, clear",
      before && /check: clear/.test(before.text) &&
        near && near.shown && /warn/.test(near.cls) && /no collision, but [0-9]+ move/.test(near.text) && /within 0[.]5 mm/.test(near.text) && near.bg !== before.bg &&
        after && /check: clear/.test(after.text),
      JSON.stringify({ before, near, after }));
    await clean("the holder check's near miss");
  }
  // ---------------------------------------------------------------- the warnings and errors bar
  // (Mar, 2026-12-16: "all the warning boxes to go somewhere else ... at the bottom under an
  // accordion. Collapsed would have number badges for the number of warnings or errors. When you
  // expand the accordion, then you can get the list") in light and in dark: a clean pocket, its
  // bar under the views saying 0 issues; a project with 1 error (its spindle over the machine's) and
  // 2 warnings (its feed over the cap, the holder's near miss): the badges say so, folded, no box in
  // the summary or the bar; a click on the bar: every box under it, the limits' entries a click
  // more, the near miss's link to its place in the playback; a click again: folded
  if (want("the warnings and errors bar")) {
    const scheme0 = ["dark", "light"].find((s) => process.argv.includes(`--${s}`)) || "";
    const openFixture = async (name) => {
      await S("Page.navigate", { url });
      await appUp();
      await sleep(1000);
      await read("(() => { window.confirm = () => true; return true; })()");
      const doc = await S("DOM.getDocument");
      const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
      await S("DOM.setFileInputFiles", { files: [join(root, "tests", "fixtures", name)], nodeId });
      // (its own results: the file opened, every program shown one of its outputs. The page's
      // startup knob of then, 1 warning (its feeds over the controller's cap), was still being planned
      // when the file was given; under load its results landed while the file was read, the page
      // at rest, and the bar was read off them before the file's own plan came)
      const own = `(() => { const st = window.__marcam.state; const outs = new Set((st.tree?.doc?.setups || []).flatMap((s) => (s.outputs || []).map((o) => o.name))); return window.__marcam.project?.state?.fileName === ${JSON.stringify(name)} && !!st.result?.programs?.length && st.result.programs.every((p) => outs.has(p.name)); })()`;
      await waitFor(() => read(`${own} && !document.getElementById('issues').classList.contains('hidden') && !!document.getElementById('holderCheck') && document.body.dataset.state !== 'busy'`), `${name} planned`, 180000 * SLACK).catch(() => {});
      await settled();
    };
    // what a person sees of the bar: where it is against the views, its badges and their colours,
    // the boxes shown in it and in the summary above (shown: not in a folded <details>, whose content
    // keeps its boxes in Chrome, hidden by content-visibility)
    const bar = () => read(`(() => { const vis = ${VISIBLE}; const b = document.getElementById('issues'); const r = b.getBoundingClientRect(); const v = document.getElementById('views').getBoundingClientRect(); const probe = (c) => { const d = document.createElement('div'); d.style.background = c; document.body.appendChild(d); const x = getComputedStyle(d).backgroundColor; d.remove(); return x; }; const badge = (id) => { const e = document.getElementById(id); return e && vis(e) ? { text: e.textContent.trim(), bg: getComputedStyle(e).backgroundColor } : null; }; const seen = (e) => e.checkVisibility({ contentVisibilityAuto: true, opacityProperty: true, visibilityProperty: true }) && vis(e); const boxes = (root) => [...document.querySelectorAll(root + ' .issues, ' + root + ' .limits, ' + root + ' .error')].filter(seen).map((e) => (e.querySelector('summary') || e).textContent.trim().slice(0, 140)); return { shown: vis(b.querySelector('summary')), open: b.open, below: r.top >= v.bottom - 1, h: Math.round(r.height), title: b.querySelector('summary').textContent.trim(), errors: badge('issuesErrors'), warnings: badge('issuesWarnings'), none: badge('issuesNone'), badBg: probe('var(--bad-bg)'), warnBg: probe('var(--warn-bg)'), okBg: probe('var(--ok-bg)'), inBar: boxes('#issuesList'), inSummary: boxes('#summary'), time: vis(document.getElementById('timeEst')), view: Math.round(document.getElementById('view3d').getBoundingClientRect().height) }; })()`);
    // (a check failed on its badges: what the bar holds, read folded as it is, and whose results
    // they are; once "1 warning" on the clean pocket under load, its text not known)
    const barSaid = () => read("(() => { const st = window.__marcam.state; const p = st.result?.programs?.[st.tab]; return { file: window.__marcam.project?.state?.fileName ?? null, program: p?.name ?? null, busy: document.body.dataset.state === 'busy', said: [...document.querySelectorAll('#issuesList > *')].map((e) => e.textContent.replace(/\\s+/g, ' ').trim().slice(0, 300)).filter(Boolean) }; })()");
    const bgs = {};
    for (const scheme of ["light", "dark"]) {
      await S("Emulation.setEmulatedMedia", { features: [{ name: "prefers-color-scheme", value: scheme }] });
      // a clean pocket: 0 issues, folded
      await openFixture("near_miss.marcam.toml");
      const ok = await bar();
      const okPass = ok.shown && !ok.open && ok.below && ok.h < 40 && ok.none?.text === "0 issues" && ok.none.bg === ok.okBg && !ok.errors && !ok.warnings && !ok.inSummary.length && ok.time;
      check(`warnings bar (${scheme}): a clean pocket: one slim bar under the views, "0 issues" in green, no box in the summary`,
        okPass, JSON.stringify(okPass ? ok : { ...ok, ...(await barSaid()) }));
      // 1 error, 2 warnings
      await openFixture("warnings_bar.marcam.toml");
      const c = await bar();
      await shot(`warnings_bar_${scheme}_collapsed`);
      const cPass = c.shown && !c.open && c.below && c.h < 40 && c.errors?.text === "1 error" && c.errors.bg === c.badBg && c.warnings?.text === "2 warnings" && c.warnings.bg === c.warnBg && c.badBg !== c.warnBg && !c.none && !c.inBar.length && !c.inSummary.length && c.time;
      check(`warnings bar (${scheme}): folded, "1 error" in red and "2 warnings" in amber, under the views, slim; no box shown in it or in the summary, the estimated time still up there`,
        cPass, JSON.stringify(cPass ? c : { ...c, ...(await barSaid()) }));
      bgs[scheme] = c.errors?.bg;
      // unfolded with a click
      await click("#issues > summary");
      await sleep(400);
      const e = await bar();
      check(`warnings bar (${scheme}): a click unfolds it: the verifier's line, the machine limits (2 problems) and the holder's near miss in it, the badges still on its bar, the view shorter by no more than the list`,
        e.open && e.below && e.inBar.some((t) => /^Verifier: 0 issues/.test(t)) && e.inBar.some((t) => /Machine limits .*: 2 problems/.test(t)) && e.inBar.some((t) => /Holder\/shank check: no collision, but .* within 0\.5 mm/.test(t)) && e.errors?.text === "1 error" && e.warnings?.text === "2 warnings" && !e.inSummary.length, JSON.stringify(e));
      await click("#limits > summary");
      await sleep(300);
      const items = await read(`(() => { const vis = ${VISIBLE}; return [...document.querySelectorAll('#limits li')].filter((e) => { e.scrollIntoView({ block: 'nearest' }); return vis(e); }).map((e) => e.textContent.trim()); })()`);
      await shot(`warnings_bar_${scheme}_expanded`);
      check(`warnings bar (${scheme}): the limits unfolded: the spindle's error and the feed's warning, each its line`,
        items.length === 2 && items.some((t) => /^error: spindle 40000 rpm/.test(t)) && items.some((t) => /^warning: .*F30000/.test(t)), JSON.stringify(items));
      // the near miss's link: the playback at that move
      const link = await read("(() => { const a = document.querySelector('#issuesList #holderCheck a.jump'); return a ? +a.dataset.move : null; })()");
      if (link != null) await click("#issuesList #holderCheck a.jump");
      const at = link == null ? null : await waitFor(() => read(`(() => { const m = window.__marcam.machining.state; const s = m.session; if (!s || !s.moves || m.busy || !m.expanded || !m.pos) return null; return s.moves[m.pos - 1] >= ${link} && (m.pos < 2 || s.moves[m.pos - 2] < ${link}) ? m.pos : null; })()`), "the playback at the near miss", 120000 * SLACK).catch(() => null);
      check(`warnings bar (${scheme}): the near miss's line, a link in the bar: the playback at its first move`, link != null && !!at, JSON.stringify({ link, at }));
      // folded again
      await click("#issues > summary");
      await sleep(400);
      const f = await bar();
      check(`warnings bar (${scheme}): a click again folds it: the badges alone, no box shown`, !f.open && f.h < 40 && f.errors?.text === "1 error" && f.warnings?.text === "2 warnings" && !f.inBar.length && !f.inSummary.length, JSON.stringify(f));
    }
    check("warnings bar: its badges in the dark scheme's colours there, not the light's", !!bgs.light && !!bgs.dark && bgs.light !== bgs.dark, JSON.stringify(bgs));
    await S("Emulation.setEmulatedMedia", { features: [{ name: "prefers-color-scheme", value: scheme0 }] });
    await clean("the warnings and errors bar");
  }
}
