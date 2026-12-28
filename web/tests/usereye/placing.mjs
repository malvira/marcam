// usereye: placing and carrying the part: a turn and a scale while it is moved, indexed roughing timed,
// the cut piece carried on, the view's paths and setups.
// Run by web/tests/usereye.mjs, in its order (after the views before it); the harness (the browser,
// check, shot, want, SECTION_S, the options) is ./common.mjs. The helpers it takes from the views
// before it come in `shared`.

import { existsSync, mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { capWait, sleep, waitFor } from "../harness.mjs";
import { finishedPartStl } from "../finished_part.mjs";
import { S, SLACK, VISIBLE, appUp, bladesStl, check, clean, click, drag, events, faceAt, read, root, shot, testsDir,
  type, url, viewRect, want, where } from "./common.mjs";

export default async function (shared) {
  const { openMore, settled, typeInto } = shared;
  // ---------------------------------------------------------------- a turn and a scale while the part is moved
  // (the Part's turn and scale asked the engine where the part is, a plan ahead holding the engine; a
  // move made then was not in the pivot they used, and the part landed off by the move; and a typed
  // scale asked again a moment later, while the engine was still held, was pivoted by the one before)
  // a move (the part's translate, as a handle makes it, committed) the moment the engine has been
  // asked, and the one call in flight is the turn's or scale's own, its edit not yet made (not with a
  // plan held: an edit drops the plan and posts the waiting calls again, with the project as it is
  // then); for the two scales, a plan held so that both are waiting at once
  if (want("a turn and a scale while the part is moved")) {
    const busyUrl = `${url}${url.includes("?") ? "&" : "?"}testPlanBusyMs=20000`;
    const near = (a, b, tol = 0.01) => a.every((v, i) => Math.abs(v - b[i]) < tol);
    const mv = [3, 6, -4];
    const planHeld = () => read("window.__marcam.inFlight().some((p) => p.cmd === 'planAndPost')");
    const hold = async () => {
      await waitFor(() => read("!document.getElementById('generate').disabled"), "Replan all", 60000);
      await settled();
      await click("#menuTools > summary");
      await sleep(250);
      await click("#menuTools button", "^Replan all");
      await waitFor(planHeld, "a plan held", 60000);
    };
    // (the part's bounds and placement as the project has them, asked of the engine: not while a plan is held)
    const where_ = () => read("(async () => { const M = window.__marcam; const d = JSON.parse(document.getElementById('job').value); const id = M.state.tree.setup; const [lo, hi] = (await M.engine('meshTriangles', d, { setup: id }, M.state.mesh)).result.bounds; const s = d.setups.find((x) => x.id === id); const m = d.models.find((x) => s.part.includes(x.id) && x.kind === 'mesh'); return { lo, hi, mid: [0, 1, 2].map((i) => (lo[i] + hi[i]) / 2), scale: m.scale || null, rotate: m.rotate || null, translate: m.translate || null }; })()");
    // the move, once the engine has been asked (`appliedJs`: the edit is in the project); what was in flight then, said
    const injectMove = (appliedJs) => read(`(() => { const M = window.__marcam; window.__moved = null; window.__valid = null; const t0 = Date.now(); const tick = () => { const f = M.inFlight(); const n = f.filter((p) => p.cmd === 'meshTriangles').length; if (n >= 1) { const T = M.state.tree; const x = T.doc.setups.find((y) => y.id === T.setup); const m = T.doc.models.find((y) => x.part?.includes(y.id) && y.kind === 'mesh'); window.__valid = { n, applied: !!(${appliedJs}), plan: f.some((p) => p.cmd === 'planAndPost') }; const nt = (m.translate || [0, 0, 0]).map((v, i) => Math.round((v + (${JSON.stringify(mv)})[i]) * 1000) / 1000); window.__nt = nt; M.tree.edit((doc) => { const x2 = doc.setups.find((y) => y.id === x.id); const m2 = doc.models.find((y) => y.id === m.id); m2.translate = nt; return 'Setup ' + (x2.name || x2.id) + ': the part moved.'; }); window.__moved = Date.now() - t0; } else if (Date.now() - t0 < 30000) setTimeout(tick, 0); else window.__moved = -1; }; tick(); return true; })()`);
    const valid = async () => {
      // (an edit from outside the tree, as the 3D view's move handles make it, committed)
      await waitFor(() => read("(() => { const T = window.__marcam.state.tree; const x = T.doc.setups.find((y) => y.id === T.setup); const m = T.doc.models.find((y) => x.part?.includes(y.id) && y.kind === 'mesh'); return JSON.stringify(m.translate) === JSON.stringify(window.__nt); })()"), "the move in the project", 15000).catch(() => {});
      const v = await read("window.__valid");
      return { ok: !!v && v.n === 1 && !v.applied, v };
    };
    // ---- the turn (the knob, on the 4th axis: kept on the axis, its front where it was)
    {
      await S("Page.navigate", { url: busyUrl });
      // (its start done: until then the start's knob is still to come, and took the place of a part
      // imported before it, on GitHub's Windows in full-51)
      await appUp();
      await waitFor(() => where("#menuFile > summary"), "the File menu", 60000);
      const chooser = new Promise((resolve) => {
        const t0 = events.length;
        const tick = setInterval(() => {
          const e = events.slice(t0).find((x) => x.method === "Page.fileChooserOpened");
          if (e) {
            clearInterval(tick);
            resolve(e.params);
          }
        }, 50);
      });
      await click("#menuFile > summary");
      await sleep(200);
      await click("#menuImport");
      const fc = await Promise.race([chooser, sleep(10000).then(() => null)]);
      if (!fc) throw new Error("no file chooser opened by File > Import part");
      await S("DOM.setFileInputFiles", { files: [join(root, "examples", "knob", "knob.stl")], backendNodeId: fc.backendNodeId });
      await waitFor(() => where("#tree .tree-setup [data-act=setup]"), "the setup the import made", 60000).catch(() => {});
      await settled();
      await click("#tree .tree-setup.active [data-act=part]");
      await settled();
      const b0 = await where_();
      await read(`document.querySelector('#partPane [data-preset=turn][data-axis=Z][data-deg="90"]').click(); true`);
      await injectMove("m.rotate");
      await waitFor(async () => (await read("window.__moved ?? null")) !== null, "the move", 35000);
      const v = await valid();
      await waitFor(async () => !!(await where_().catch(() => null))?.rotate, "turned", 150000 * SLACK).catch(() => {});
      await settled();
      const b1 = await where_();
      const c0 = b0.mid.map((x, i) => x + mv[i]);
      // (on the 4th axis the turned part keeps its middle in Y and Z, and its front in X, as the move put them)
      const off = [Math.abs(b1.mid[1] - c0[1]), Math.abs(b1.mid[2] - c0[2]), Math.abs(b1.hi[0] - (b0.hi[0] + mv[0]))];
      check("a turn while the part is moved: the move was made with the turn's one call in flight, not yet applied (the check is valid)", v.ok, JSON.stringify(v));
      check("a turn while the part is moved: turned about its own middle, where the move put it, its front too (0.01 mm)", !!b1.rotate && off.every((x) => x < 0.01), JSON.stringify({ b0, b1, off, mv }));
    }
    // ---- the scale (the plate's dome: typed, Locked)
    const plate = async () => {
      await S("Page.navigate", { url: busyUrl });
      await appUp();
      await sleep(1000);
      await read("(() => { window.confirm = () => true; const s = document.getElementById('example'); s.value = 'plate'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
      await click("#loadExample");
      await waitFor(() => read("document.getElementById('meshInfo').textContent.includes('dome.stl')"), "the plate", 60000);
      await settled();
      await click("#tree .tree-setup.active [data-act=part]");
      await settled();
      await click('#partPane .handle-modes [data-hmode="scale"]');
      await settled();
    };
    const typeScale = (v) => read(`(() => { const e = document.getElementById('ptSX'); e.value = '${v}'; e.dispatchEvent(new Event('input', { bubbles: true })); return true; })()`);
    {
      await plate();
      const b0 = await where_();
      await typeScale("150");
      await injectMove("m.scale");
      await waitFor(async () => (await read("window.__moved ?? null")) !== null, "the move", 35000);
      const v = await valid();
      await waitFor(async () => !!(await where_().catch(() => null))?.scale, "scaled", 150000 * SLACK).catch(() => {});
      await settled();
      const b1 = await where_();
      const c0 = b0.mid.map((x, i) => x + mv[i]);
      check("a scale while the part is moved: the move was made with the scale's one call in flight, not yet applied (the check is valid)", v.ok, JSON.stringify(v));
      check("a scale while the part is moved: scaled 150% about its own middle, where the move put it (0.01 mm)", !!b1.scale && Math.abs(b1.scale[0] - 1.5) < 1e-6 && near(b1.mid, c0), JSON.stringify({ b0, b1, mv }));
    }
    // two values typed 200 ms apart, the engine held: the second is made on the project the first left
    {
      await plate();
      const b0 = await where_();
      await hold();
      await typeScale("150");
      await sleep(200);
      await typeScale("200");
      const v = await read("window.__marcam.inFlight().filter((p) => p.cmd === 'meshTriangles').length");
      await waitFor(async () => { const w = await where_().catch(() => null); return !!w?.scale && w.scale[0] === 2; }, "scaled 200%", 150000 * SLACK).catch(() => {});
      await settled();
      const b1 = await where_();
      check("two scales typed 200 ms apart while the engine is held: 200%, its middle where it was (0.01 mm)", !!b1.scale && b1.scale.every((x) => x === 2) && near(b1.mid, b0.mid), JSON.stringify({ queued: v, b0, b1 }));
    }
    await S("Page.navigate", { url });
    await appUp();
  }
  if (want("indexed roughing, timed")) {
  // ---------------------------------------------------------------- indexed roughing, timed
  // (Mar's option b and a: the angle search across workers, the stock sampled coarser) a part
  // like the impeller (a hub with three blades) through Mar's path in a fresh page: Indexed
  // roughing (3+1) on the screen within the time it should take, the page answering
  // meanwhile; then the same with the browser saying it has one core (no workers): planned
  // the same (the same G-code)
  const blades = join(mkdtempSync(join(tmpdir(), "marcam-blades-")), "blades.stl");
  writeFileSync(blades, bladesStl());
  const indexedRun = async (what, file = blades, name = "blades", longest = 180000) => {
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await click("#menuFile > summary");
    await sleep(200);
    await click("#projectNew");
    await settled();
    // (the new project in the tree: behind a plan of the one before, on a slow machine)
    await waitFor(() => where("#treeAddKind"), "the new project's + Add setup", 60000);
    await read("(() => { const s = document.getElementById('treeAddKind'); s.value = 'rotary'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#treeAddSetup");
    await settled();
    await click("#tree .tree-setup.active [data-act=part]");
    await sleep(800);
    const ch = new Promise((resolve) => {
      const t0 = events.length;
      const tick = setInterval(() => {
        const e = events.slice(t0).find((x) => x.method === "Page.fileChooserOpened");
        if (e) {
          clearInterval(tick);
          resolve(e.params);
        }
      }, 50);
    });
    await click("#ptReplace", "Import model");
    const fc = await Promise.race([ch, sleep(10000).then(() => null)]);
    if (!fc) throw new Error(`${what}: no file chooser from Import model`);
    await S("DOM.setFileInputFiles", { files: [file], backendNodeId: fc.backendNodeId });
    await waitFor(() => read(`/${name}/.test(document.querySelector('#tree .tree-setup.active [data-act=part]')?.textContent || '')`), `${name} on the 4th axis`, 60000);
    await settled();
    // (the bar round it: its Stock's Fit to part)
    await click("#tree .tree-setup.active [data-act=stock]");
    await settled();
    await click("#stFit", "Fit to part");
    await settled();
    // the page's frames from here on: the longest wait between two
    await read("(() => { window.__eyeGap = 0; let last = performance.now(); const f = (t) => { window.__eyeGap = Math.max(window.__eyeGap, t - last); last = t; window.__eyeRaf = requestAnimationFrame(f); }; cancelAnimationFrame(window.__eyeRaf); window.__eyeRaf = requestAnimationFrame(f); return true; })()");
    await read("(() => { const s = document.getElementById('treeAddType'); s.value = [...s.options].find((o) => o.textContent === 'Indexed roughing (3+1)')?.value ?? ''; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#treeAdd");
    await waitFor(() => where("dialog[open] .tp-row", "flat 3\\.175"), `${what}: the library`, 30000);
    const previews = await read("window.__marcam.calls.planPreview || 0");
    const t0 = Date.now();
    await click("dialog[open] .tp-row", "flat 3\\.175");
    // (Mar: "a real progress wheel") the operation's ring, as it plans: on the screen, filling
    const fills = [];
    let tab = null;
    // (looked for up to the limit it is judged by: given up at 180 s, under CI's, it was judged
    // not there, and the play button's time counted from before the plan's end)
    while (Date.now() - t0 < capWait(Math.max(longest, 60000 * SLACK))) {
      const r = await read(`(() => { const vis = ${VISIBLE}; const t = [...document.querySelectorAll('#tabs button')].find((b) => vis(b)); const e = document.querySelector('#tree .op-state.planning'); return { tab: t && /OK|issue/.test(t.textContent) && !document.querySelector('#tree .op-state.planning') ? t.textContent : null, ring: e && vis(e) ? (e.classList.contains('spin') ? 'spin' : +getComputedStyle(e).getPropertyValue('--p')) : null }; })()`);
      if (r.ring != null && fills[fills.length - 1] !== r.ring) fills.push(r.ring);
      if (r.tab) {
        tab = r.tab;
        break;
      }
      await sleep(200);
    }
    const ms = Date.now() - t0;
    // (Mar: ▶ enabled as soon as the plan lands) the toolpaths handed to the simulating worker,
    // not planned there again: the play button ready within about a second of the toolpath
    const l0 = Date.now();
    let playMs = null;
    while (Date.now() - l0 < capWait(60000 * SLACK)) {
      if (await read("!document.getElementById('vtPlay').disabled")) {
        playMs = Date.now() - l0;
        break;
      }
      await sleep(50);
    }
    const ringAfter = await read(`(${VISIBLE})(document.querySelector('#tree .op-state.planning'))`);
    const gap = await read("(cancelAnimationFrame(window.__eyeRaf), window.__eyeGap)");
    await settled();
    const vr = await viewRect();
    const img = await shot(`indexed_${what.replace(/\W+/g, "_")}`);
    let px = 0;
    for (let y = vr[1]; y < vr[1] + vr[3]; y += 2)
      for (let x = vr[0]; x < vr[0] + vr[2]; x += 2) {
        const q = img.at(x, y);
        if (q[2] > 150 && q[2] > q[0] + 60 && q[2] > q[1] + 20) px++;
      }
    const status = await read("document.getElementById('status').textContent");
    const gcode = await read("(async () => { const t = document.getElementById('gcode').value; const b = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(t)); return [...new Uint8Array(b)].slice(0, 8).map((x) => x.toString(16).padStart(2, '0')).join('') + ' ' + t.length; })()");
    // (the holder check as the results show it: once its 3D confirmation is done)
    await waitFor(() => read("!!document.getElementById('holderCheck')"), `${what}: the holder check`, 120000 * SLACK).catch(() => {});
    const holder = await read("document.getElementById('holderCheck')?.textContent || ''");
    const asked = (await read("window.__marcam.calls.planPreview || 0")) - previews;
    return { tab, ms, playMs, gap: Math.round(gap), px, status, gcode, fills, ringAfter, holder, previews: asked, gapMs: Math.round(await read("window.__marcam.state.gapMs || 0")) };
  };
  const many = await indexedRun("workers");
  check("Indexed roughing (3+1) on a bladed part: its cuts on the screen within 60 s (the angles found across the workers)", !!many.tab && many.px > 400 && many.ms < 60000 * SLACK, JSON.stringify(many));
  check("the page answers while it plans (no frame held over 1 s)", many.gap < 1000 * SLACK, `${many.gap} ms`);
  // (Mar's impeller: the shank and the holder kept 1 mm clear region by region, deep pockets
  // roughed where they clear) no collision of the holder or the shank on the screen
  check("Indexed roughing on the bladed part: the holder check shows no collision (clear, or a near miss at most)", /Holder\/shank check: (clear|no collision)/.test(many.holder) && !/Holder\/shank collision/.test(many.holder), many.holder.slice(0, 200));
  check("the play button (▶) ready within about a second of the plan landing (its toolpaths handed to the simulation, not planned again)", many.playMs != null && many.playMs < 1500 * SLACK, `${many.playMs} ms`);
  const nums = many.fills.filter((f) => typeof f === "number");
  check("while it plans, the operation's progress wheel is on the screen and fills (angle by angle), gone when its toolpath shows",
    nums.length >= 3 && nums.every((f, i) => i === 0 || f > nums[i - 1]) && nums[nums.length - 1] > nums[0] && !many.ringAfter,
    `${JSON.stringify(many.fills)}; after ${many.ringAfter}`);
  await clean("indexed roughing across the workers");
  // (Mar: "indexed roughing doesn't seem to generate ever using impeller-small.stl") the planner is not
  // asked for a preview without its angles (it looked for them alone, minutes of a fine part, the plan behind
  // it); Mar's own part, where it is (355,000 triangles): its angles and its cuts there in time
  check("the planner is asked for no preview of it while its angles are looked for", many.previews === 0, `${many.previews} asked; the angles ${many.gapMs} ms`);
  {
    const local = process.env.MARCAM_FIXTURES_LOCAL || join(testsDir, "..", "..", "..", "fixtures-local");
    const small = join(local, "impeller-small.stl");
    if (!existsSync(small)) console.log("      (skipped: no impeller-small.stl beside the checkout)");
    else {
      const r = await indexedRun("small_impeller", small, "impeller.small", 300000);
      check("Indexed roughing on the small impeller: its angles within 20 s, its cuts on the screen within 100 s", !!r.tab && r.px > 400 && r.gapMs < 20000 * SLACK && r.ms < 100000 * SLACK && r.previews === 0, JSON.stringify(r).slice(0, 600));
      await clean("indexed roughing on the small impeller");
    }
  }
  // (Mar: "the index roughing simulation playback is super chunky", "when you set the speed
  // slider high") its playback with the stock: Play, the speed slider dragged to the top
  // (x1000); it starts within seconds, the frames in budget, the stock at the end in time
  {
    const pressed = await read("(() => { const b = [...document.querySelectorAll('.view-toggles button')].find((b) => /Simulated stock/.test(b.title)); const r = b.getBoundingClientRect(); return [b.getAttribute('aria-pressed') === 'true', r.left + r.width / 2, r.top + r.height / 2]; })()");
    if (!pressed[0]) await drag([pressed[1], pressed[2]], [pressed[1], pressed[2]], 1);
    await waitFor(() => read("!document.getElementById('vtPlay').disabled"), "the play button", 120000 * SLACK);
    const p0 = Date.now();
    await click("#vtPlay");
    await waitFor(() => read("(() => { const m = window.__marcam.state.machining; return !!(m.open && m.stock && m.playing); })()"), "playing with the stock", 120000 * SLACK).catch(() => {});
    const startMs = Date.now() - p0;
    const sp = await read("(() => { const r = document.getElementById('simSpeed').getBoundingClientRect(); return [r.left, r.top + r.height / 2, r.width, +document.getElementById('simSpeed').value]; })()");
    await drag([sp[0] + 8 + ((sp[2] - 16) * sp[3]) / 3, sp[1]], [sp[0] + sp[2] - 2, sp[1]], 10);
    const run = await read(`(async () => { const m = window.__marcam.state.machining; const w0 = performance.now(); let worst = 0, last = w0, frames = 0; const pos0 = m.head ?? m.pos; await new Promise((r) => { const f = (t) => { worst = Math.max(worst, t - last); last = t; frames++; if ((m.pos < m.session.segments || m.busy) && performance.now() - w0 < ${120000 * SLACK}) requestAnimationFrame(f); else r(); }; requestAnimationFrame(f); }); return { speed: document.getElementById('simSpeedLabel').textContent, endMs: Math.round(performance.now() - w0), worst: Math.round(worst), frames, from: pos0, at: m.pos, of: m.session.segments }; })()`);
    await shot("indexed_playback_end");
    // (every frame of the stock shown exact: at x1000 fewer of them, each cast over several
    // ticks while the one before stays on the screen; no tick held over half a second, for
    // now, the exact rays there being slow)
    const shown = await read("JSON.stringify({ swaps: window.__marcam.state.machining.exact?.swaps || 0, reproj: window.__marcam.state.machining.exact?.reprojFrames || 0 })").then(JSON.parse);
    check("Indexed roughing's playback with the stock: Play to playing within 10 s, the speed at the top (x1000), the stock to the end within 60 s, no tick held over 0.5 s",
      startMs < 10000 * SLACK && run.speed === "×1000" && run.at === run.of && run.endMs < 60000 * SLACK && run.worst < 500 * SLACK, JSON.stringify({ startMs, ...run, ...shown, shownPerS: +((shown.swaps + shown.reproj) / (run.endMs / 1000)).toFixed(1) }));
  }
  // a browser with one core: no workers; the planner finds the angles itself
  await S("Emulation.setHardwareConcurrencyOverride", { hardwareConcurrency: 1 });
  const one = await indexedRun("one core");
  await S("Emulation.setHardwareConcurrencyOverride", { hardwareConcurrency: 8 }).catch(() => {});
  check("with one core (no workers): planned too, the same G-code, on the screen, the page answering", !!one.tab && one.px > 400 && one.gcode === many.gcode && one.gap < 1000 * SLACK, `${JSON.stringify(one)} vs ${many.gcode}`);
  await clean("indexed roughing on one core");
  }
  // ---------------------------------------------------------------- the cut piece carried on
  // (Mar: "a standing bar stock in 3axis. mill a square boss with pocket inside it. Then do the
  // outer diameter with some contours. Next, add a setup where you put that cut stock into a
  // 4 axis setup and then knurl the OD.") all of it as a person does it, in a fresh page
  if (want("the cut piece carried on")) {
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await click("#menuFile > summary");
    await sleep(200);
    await click("#projectNew");
    await settled();
    const pick = (id, v) => read(`(() => { const s = document.getElementById('${id}'); s.value = [...s.options].find((o) => o.value === '${v}')?.value ?? ''; s.dispatchEvent(new Event('change', { bubbles: true })); return s.value; })()`);
    await pick("treeAddKind", "vise");
    await click("#treeAddSetup");
    await settled();
    // a round bar standing up in the vise
    await click("#tree .tree-setup.active [data-act=stock]");
    await settled();
    await pick("stType", "round");
    await settled();
    await pick("stAlong", "z");
    await settled();
    const bar = await read("document.querySelector('#tree .tree-setup.active [data-act=stock]')?.textContent || ''");
    check("carry-through: a round bar standing in the vise (its Stock: Round bar, Axis Z)", /bar/.test(bar) && (await read("document.getElementById('stAlong').value")) === "z", bar.trim());
    // (Mar: "no human will ever do that [type path coordinates] ... you shouldn't use it for
    // your testing") the finished part imported, its features picked on it in the 3D view
    const fin = join(mkdtempSync(join(tmpdir(), "marcam-finished-")), "finished_part.stl");
    writeFileSync(fin, finishedPartStl());
    await click("#tree .tree-setup.active [data-act=part]");
    await sleep(800);
    const chooser = new Promise((resolve) => {
      const t0 = events.length;
      const tick = setInterval(() => {
        const e = events.slice(t0).find((x) => x.method === "Page.fileChooserOpened");
        if (e) {
          clearInterval(tick);
          resolve(e.params);
        }
      }, 50);
    });
    await click("#ptReplace", "Import model");
    const fcp = await Promise.race([chooser, sleep(10000).then(() => null)]);
    if (!fcp) throw new Error("carry-through: no file chooser from Import model");
    await S("DOM.setFileInputFiles", { files: [fin], backendNodeId: fcp.backendNodeId });
    await waitFor(() => read("/finished_part/.test(document.querySelector('#tree .tree-setup.active [data-act=part]')?.textContent || '')"), "the finished part in the vise", 60000);
    await settled();
    // the bar fitted to it, no margin round it (a Ø20 bar)
    await click("#tree .tree-setup.active [data-act=stock]");
    await settled();
    // (the margin beside Fit to part since v1.4.0, not under a More)
    await typeInto("#stMargin", "0");
    await click("#stFit", "Fit to part");
    await settled();
    const fitted = await read("document.querySelector('#tree .tree-setup.active [data-act=stock]')?.textContent || ''");
    check("carry-through: the finished part imported, the bar fitted to it (Ø20)", /Ø20 /.test(fitted), fitted.trim());
    const addOp = async (type, lib) => {
      await pick("treeAddType", type);
      await click("#treeAdd");
      if (lib) {
        const row = await waitFor(() => where("dialog[open] .tp-row", lib), `the library (${lib})`, 30000).catch(() => null);
        if (row) await click("dialog[open] .tp-row", lib);
      }
      await waitFor(() => read("!!document.getElementById('opForm')"), `the ${type} form`, 60000);
      await settled();
    };
    // a feature picked as a person does: (Mar: no "Done picking": picking is on while the
    // operation is selected) a click on it in the 3D view (turned to the iso view first if it
    // cannot be seen), nothing pressed after: its path planned and drawn on its own
    // (the view still: a turn of the camera animates; aimed mid-turn, the click landed where
    // the part had been)
    const still = () => waitFor(async () => { const a = await read("window.__marcam.state.three.camera.position.toArray().map((x) => x.toFixed(3)).join()"); await sleep(250); return a === (await read("window.__marcam.state.three.camera.position.toArray().map((x) => x.toFixed(3)).join()")); }, "the view still", 20000).catch(() => {});
    // the selected operation's path as planned: its points (none: not planned)
    const opPath = "(() => { const st = window.__marcam.state, id = st.tree.selected; for (const p of st.result?.programs || []) { const ops = (p.toolpath?.ops || []).filter((o) => o.start != null).sort((a, b) => a.start - b.start); const k = ops.findIndex((o) => o.id === id); if (k < 0) continue; const end = k + 1 < ops.length ? ops[k + 1].start : p.toolpath.points.length / 4; return [...p.toolpath.points.slice(4 * ops[k].start, 4 * end)].map((x) => +x.toFixed(3)).join(); } return ''; })()";
    const pathChanges = [];
    const pickOn = async (pred, what) => {
      const path0 = await read(opPath);
      const pressed0 = await read("document.querySelectorAll('#opEditor button').length");
      await waitFor(() => read("!!window.__marcam.state.tree.pickMesh && !!window.__marcam.state.tree.pick?.list?.length"), `${what}: picking`, 60000);
      // (aimed once the view is still, as a person does: a plan landing meanwhile (the new
      // operation's) can frame the view again, and the point aimed at was then empty)
      await settled();
      await still();
      let at = await read(faceAt(pred));
      if (!at) {
        await read("window.__marcam.setView('iso', {})");
        await sleep(300);
        await still();
        at = await read(faceAt(pred));
      }
      const scene = "(() => { const v = window.__marcam.state.three, t = window.__marcam.state.tree; return { cam: v.camera.position.toArray().map((x) => +x.toFixed(2)).join(), mesh: t.pickMesh?.uuid?.slice(0, 8), mw: t.pickMesh ? [...t.pickMesh.matrixWorld.elements].map((x) => +x.toFixed(2)).join() : null, parent: t.pickMesh?.parent?.type, visible: t.pickMesh?.visible }; })()";
      const aimed = await read(scene);
      if (at) {
        await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: at[0], y: at[1] });
        await S("Input.dispatchMouseEvent", { type: "mousePressed", x: at[0], y: at[1], button: "left", clickCount: 1 });
        await S("Input.dispatchMouseEvent", { type: "mouseReleased", x: at[0], y: at[1], button: "left", clickCount: 1 });
        await sleep(1000);
      }
      const pickedNow = () => read("(() => { const t = window.__marcam.state.tree; return [...(t.pick?.sel || [])].map((id) => t.pick.list.find((x) => x.id === id)?.label).join(' | '); })()");
      // (missed, the view moved under the click: aimed again and clicked once more, as a
      // person does; the first miss in the log)
      if (at && !(await pickedNow())) {
        console.log(`  ${what}: the first click picked nothing; aimed again`);
        await settled();
        await still();
        const again = await read(faceAt(pred));
        if (again) {
          await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: again[0], y: again[1] });
          await S("Input.dispatchMouseEvent", { type: "mousePressed", x: again[0], y: again[1], button: "left", clickCount: 1 });
          await S("Input.dispatchMouseEvent", { type: "mouseReleased", x: again[0], y: again[1], button: "left", clickCount: 1 });
          await sleep(1000);
        }
      }
      const picked = await pickedNow();
      await shot(`carry_pick_${what.replace(/\W+/g, "_")}`);
      // (nothing picked by the click: what was under it, and whether the same point picks it
      // called directly, for the log; still a failure)
      if (!picked) {
        const diag = at ? await read(`(async () => { const v = window.__marcam.state.three, t = window.__marcam.state.tree; const e = document.elementFromPoint(${at[0]}, ${at[1]}); const r = v.renderer.domElement.getBoundingClientRect(); const pr = await window.__marcam.tree.pickAt(${at[0]} - r.left, ${at[1]} - r.top); const sel = [...t.pick.sel].length; if (sel) t.pick.sel.clear(); return { under: e ? (e.tagName + '#' + e.id + (e === v.renderer.domElement ? '(the view)' : '')) : 'none', notes: t.pick.notes, direct: pr ? (pr.pickable?.label || 'a face, nothing to pick') : 'no face', picking: !!t.picking, n: t.pick.list.length }; })()`) : { at: "no point of it seen" };
        console.log(`  ${what}: the click picked nothing: ${JSON.stringify(diag)}; aimed at ${JSON.stringify(at)} with ${JSON.stringify(aimed)}; now ${JSON.stringify(await read(scene))}; aimed now ${JSON.stringify(await read(faceAt(pred)))}`);
      }
      // nothing pressed: planned again on its own, its new path drawn
      await waitFor(async () => { const p = await read(opPath); return p && p !== path0; }, `${what}: planned again`, 120000 * SLACK).catch(() => {});
      await settled();
      const path1 = await read(opPath);
      // on the screen: the operation's own colour where its new path is
      const drawnAt = await read("(() => { const st = window.__marcam.state, v = st.three, id = st.tree.selected; const s = st.tree.doc.setups.find((x) => x.id === st.tree.setup); const PAL = ['#3b82f6', '#f59e0b', '#10b981', '#ef4444', '#a855f7', '#14b8a6', '#e11d48', '#84cc16']; const i0 = s.operations.findIndex((o) => o.id === id); const hex = s.operations[i0]?.color || PAL[i0 % PAL.length]; const p = st.result.programs[st.tab]; const ops = (p?.toolpath?.ops || []).filter((o) => o.start != null).sort((a, b) => a.start - b.start); const k = ops.findIndex((o) => o.id === id); if (k < 0) return { hex, pts: [] }; const end = k + 1 < ops.length ? ops[k + 1].start : p.toolpath.points.length / 4; const r = v.renderer.domElement.getBoundingClientRect(); const pts = []; const P = p.toolpath.points; const rc = new v.THREE.Raycaster(), pm = st.tree.pickMesh?.visible ? st.tree.pickMesh : null; pm?.updateWorldMatrix(true, false); /* (the design part stands in for the stock as the occluder: the stock is never smaller, so this only under-skips) */ const n = end - ops[k].start; for (let i = ops[k].start + 1; i < end; i += Math.max(1, Math.floor(n / 400))) { if (!(P[4 * i + 3] % 2)) continue; const w = new v.THREE.Vector3(P[4 * i], P[4 * i + 1], P[4 * i + 2]); const q = w.clone().project(v.camera); if (!(Math.abs(q.x) < 0.95 && Math.abs(q.y) < 0.95)) continue; rc.setFromCamera({ x: q.x, y: q.y }, v.camera); const hit = pm ? rc.intersectObject(pm, false)[0] : null; if (hit && hit.distance < w.clone().sub(rc.ray.origin).dot(rc.ray.direction) - 0.05) continue; pts.push([r.left + (q.x + 1) / 2 * r.width, r.top + (1 - q.y) / 2 * r.height]); } /* (the visible ones, thinned evenly to 40) */ if (pts.length > 40) { const all = pts.splice(0); for (let j = 0; j < 40; j++) pts.push(all[Math.floor(j * all.length / 40)]); } return { hex, pts }; })()");
      const img = await shot(`carry_picked_${what.replace(/\W+/g, "_")}`);
      const hs = ([r, g, b]) => { const mx = Math.max(r, g, b), d = mx - Math.min(r, g, b); if (!d) return [0, 0]; const h = mx === r ? ((g - b) / d) % 6 : mx === g ? (b - r) / d + 2 : (r - g) / d + 4; return [(h * 60 + 360) % 360, d / mx]; };
      const [h0] = hs([1, 3, 5].map((k) => parseInt(drawnAt.hex.slice(k, k + 2), 16)));
      let seen = 0;
      for (const [x, y] of drawnAt.pts) {
        let ok = false;
        for (let dy = -3; dy <= 3 && !ok; dy++) for (let dx = -3; dx <= 3 && !ok; dx++) { const q = img.at(Math.round(x + dx), Math.round(y + dy)); if (!q) continue; const [h, sat] = hs(q); if (sat > 0.2 && Math.min(Math.abs(h - h0), 360 - Math.abs(h - h0)) < 22) ok = true; }
        if (ok) seen++;
      }
      pathChanges.push({ seen: drawnAt.pts.length ? +(seen / drawnAt.pts.length).toFixed(2) : 0, n: drawnAt.pts.length, what, before: path0.length, after: path1.length, changed: !!path1 && path1 !== path0, picking: await read("!!window.__marcam.state.tree.picking"), buttons: [pressed0, await read("document.querySelectorAll('#opEditor button').length")], done: await read("[...document.querySelectorAll('#opEditor button, #treeDetails button')].filter((b) => b.offsetWidth && /^(done|apply|finish)/i.test(b.textContent.trim())).map((b) => b.textContent.trim())") });
      return picked;
    };
    const val = (name) => read(`document.getElementById('opForm')?.elements['${name}']?.value ?? null`);
    // the boss: its outline (the edge round its top), cut down its walls
    await addOp("contour", "3\\.175 x 12");
    // (Mar's picking rule) before its pick: the one-line prompt only, nothing planned, no error
    await read("document.getElementById('pickNone')?.scrollIntoView({ block: 'nearest' }), true");
    const before = await read(`(() => { const vis = ${VISIBLE}; return { prompt: vis(document.getElementById('pickNone')) ? document.getElementById('pickNone').textContent : '', tabs: [...document.querySelectorAll('#tabs button')].filter((b) => vis(b)).length, error: vis(document.getElementById('error')) ? document.getElementById('error').textContent : '', issues: [...document.querySelectorAll('.issues, #summary .error')].filter((e) => vis(e)).map((e) => e.textContent.slice(0, 60)) }; })()`);
    check("carry-through: a contour added, nothing picked yet: only the 'Nothing picked' line, not planned, no error", /^Nothing picked\. Pick/.test(before.prompt) && before.tabs === 0 && !before.error && !before.issues.length, JSON.stringify(before));
    const bossPick = await pickOn("(x) => x.kind === 'edge_loop' && x.data.side === 'outside' && Math.abs(x.data.length - 48) < 0.5", "the boss");
    const bossDepth = +(await val("depth"));
    // the pocket in it
    await addOp("pocket");
    const pocketPick = await pickOn("(x) => x.kind === 'pocket'", "the pocket");
    const pocketDepth = +(await val("depth"));
    // the turned OD (Ø18): the edge round its top, down its wall to the step
    await addOp("contour");
    const odPick = await pickOn("(x) => x.kind === 'edge_loop' && x.data.side === 'outside' && Math.abs(x.data.length - Math.PI * 18) < 1", "the turned OD");
    const odDepth = +(await val("depth"));
    check("carry-through: the boss, the pocket and the turned OD picked on the part (no coordinates typed)",
      /outline, 48\.0/.test(bossPick) && /Pocket 6\.00 x 6\.00/.test(pocketPick) && /outline, 56\.5/.test(odPick) && Math.abs(bossDepth - 6.5) < 0.05 && Math.abs(pocketDepth - 3) < 0.05 && Math.abs(odDepth - 16.5) < 0.05,
      JSON.stringify({ bossPick, bossDepth, pocketPick, pocketDepth, odPick, odDepth }));
    const s1 = await read(`(() => { const vis = ${VISIBLE}; const t = [...document.querySelectorAll('#tabs button')].find((b) => vis(b)); return { tab: t?.textContent || '', ops: [...document.querySelectorAll('#tree .tree-setup.active .tree-op .tree-label')].map((e) => e.textContent.trim().split(' ')[0]), error: vis(document.getElementById('error')) ? document.getElementById('error').textContent : '' }; })()`);
    check("carry-through, setup 1: the boss's contour, the pocket, the OD's contour, planned clean", /OK/.test(s1.tab) && s1.ops.length === 3 && !s1.error, JSON.stringify(s1));
    // (the pocket's picked face is 0.5 mm under the bar's top, never faced: its rapids came
    // down 0.375 mm into the stock, a crash) said, and its stock simulated as a person turns it
    // on: no rapid through it
    const descents = await read("[...document.querySelectorAll('#summary *, #issuesList *')].some((e) => /rapid descent\\(s\\) would have come down into the stock/.test(e.textContent))");
    await click(".view-toggles button[title^='Simulated stock']");
    await waitFor(() => read("/Simulated stock:/.test(document.getElementById('summary').textContent)"), "the plate's simulation", 180000 * SLACK).catch(() => {});
    const through = await read("(/(\\d+) rapid\\(s\\) through stock/.exec(document.getElementById('summary').textContent) || [])[1] ?? ''");
    check("carry-through, setup 1: the pocket's rapids stop above the unfaced top (said), its simulated stock has no rapid through it", descents && through === "0", JSON.stringify({ descents, through }));
    await click(".view-toggles button[title^='Simulated stock']");
    // (Mar: "I don't want a done picking button ... as you pick the toolpaths should update")
    check("live picking: no Done picking button; each pick planned again with nothing pressed, its new path drawn in its colour",
      !(await read("!!document.getElementById('pickFaces')")) && pathChanges.length === 3 && pathChanges.every((c) => c.changed && c.picking && !c.done.length && c.n >= 3 && c.seen >= 0.4), JSON.stringify(pathChanges));
    // deselected (Escape): picking ends; a click on the part picks nothing more
    const before2 = await read("JSON.stringify(window.__marcam.state.tree.doc.setups.find((s) => s.id === window.__marcam.state.tree.setup).operations.map((o) => o.picks || []))");
    await S("Input.dispatchKeyEvent", { type: "keyDown", key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 });
    await S("Input.dispatchKeyEvent", { type: "keyUp", key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 });
    await settled();
    const vr0 = await viewRect();
    const mid = [Math.round(vr0[0] + vr0[2] / 2), Math.round(vr0[1] + vr0[3] / 2)];
    await drag(mid, mid, 1);
    await settled();
    const after2 = await read("JSON.stringify(window.__marcam.state.tree.doc.setups.find((s) => s.id === window.__marcam.state.tree.setup).operations.map((o) => o.picks || []))");
    const off = await read("({ picking: !!window.__marcam.state.tree.picking, selected: window.__marcam.state.tree.selected, form: !!document.getElementById('opForm') })");
    check("live picking: Escape deselects the operation; picking off, a click on the part changes no picks", !off.picking && !off.selected && !off.form && before2 === after2, JSON.stringify(off));
    await shot("carry_setup1");
    // + Add setup: 4th axis, continuing from setup 1
    await pick("treeAddKind", "rotary");
    await pick("treeAddFrom", "carry");
    await click("#treeAddSetup");
    await settled();
    const vr = await viewRect();
    const img = await shot("carry_setup2_piece");
    let px = 0;
    for (let y = vr[1]; y < vr[1] + vr[3]; y += 3)
      for (let x = vr[0]; x < vr[0] + vr[2]; x += 3) {
        const q = img.at(x, y);
        if (q[0] + q[1] + q[2] > 180) px++;
      }
    const s2 = await read(`(() => { const vis = ${VISIBLE}; return { error: vis(document.getElementById('error')) ? document.getElementById('error').textContent : '', stock: document.querySelector('#tree .tree-setup.active [data-act=stock]')?.textContent.trim() || '', tabs: [...document.querySelectorAll('#tabs button')].filter((b) => vis(b)).length }; })()`);
    const frame = await read("window.__marcam.engine('setupFrame', window.__marcam.state.tree.doc, { setup: window.__marcam.state.tree.setup }).then((r) => r.result.stock)");
    check("carry-through, setup 2 (4th axis, continuing): the cut piece on the screen, lying along A, no error, nothing of setup 1 drawn over it",
      !s2.error && /left/.test(s2.stock) && s2.tabs === 0 && px > 2000 && frame.length > 59, `${JSON.stringify(s2)}; ${JSON.stringify(frame)}; ${px} px`);
    // (Mar: "I can't get it to orient correctly ... the UI makes all of this very unclear") the
    // carried piece on the A axis by default, its length along X, nothing drawn beside it; the
    // quick buttons (no typing): end for end, a quarter turn about A, as a person clicks them
    await click("#tree .tree-setup.active [data-act=stock]");
    await settled();
    const pieceNow = () => read("(() => { const v = window.__marcam.state.three; const B = new v.THREE.Box3(); const out = { piece: null, extra: 0, part: null, guide: !!v.groups.stock.children.find((c) => c.userData.guide) }; for (const c of v.groups.stock.children) { if (c.userData.guide) continue; B.setFromObject(c); if (c.userData.carried) out.piece = [B.min.toArray(), B.max.toArray()].map((p) => p.map((x) => +x.toFixed(2))); else out.extra++; } const p = v.groups.part.children[0]; if (p) { B.setFromObject(p); out.part = [B.min.toArray(), B.max.toArray()].map((q) => q.map((x) => +x.toFixed(2))); } return out; })()");
    const p0 = await pieceNow();
    const onAxis = (b) => b && Math.abs(b[0][1] + b[1][1]) < 0.5 && Math.abs(b[0][2] + b[1][2]) < 0.5 && b[1][0] - b[0][0] >= Math.max(b[1][1] - b[0][1], b[1][2] - b[0][2]);
    const buttons = await read("[...document.querySelectorAll('#carryQuick button')].map((b) => b.textContent.trim())");
    check("carried onto the 4th axis: the piece centred on A (Y, Z), its length along X, nothing else drawn as stock; the A axis and its ends labelled; plain-word buttons, typed coordinates folded away",
      onAxis(p0.piece) && p0.extra === 0 && p0.guide && buttons.some((b) => /Flip end for end/.test(b)) && buttons.some((b) => /Turn 90/.test(b)) && !(await read("document.getElementById('stTyped')?.open")), JSON.stringify({ p0, buttons }));
    // (Mar: the carried piece "drawn as striped slabs") at the Fine grid too: one solid, drawn from
    // the solid it was sampled from, the samples holding the same material (1%); (Mar, 2026-12-13)
    // drawn as the stock is, see-through, not opaque
    await read("(() => { const s = document.getElementById('simRes'); s.value = 'fine'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await settled();
    const fine = await read("(async () => { const v = window.__marcam.state.three; const ms = v.groups.stock.children.filter((c) => c.userData.carried); const mats = []; for (const c of ms) c.traverse((o) => { if (o.isMesh) mats.push(o.material); }); const t = window.__marcam.state.tree; const r = (await window.__marcam.engine('carriedMesh', t.doc, { setup: t.setup, res: 'fine' }, window.__marcam.state.mesh)).result; return { pieces: ms.length, meshes: mats.length, seeThrough: mats.every((m) => m.transparent && m.opacity < 1), solid: r.solid, vol: r.volume }; })()");
    check("the carried piece at the Fine grid: one solid (not slabs), drawn see-through as the stock is, its samples within 1% of its volume",
      fine.pieces === 1 && fine.meshes >= 1 && fine.seeThrough && fine.solid && Math.abs(fine.vol.simulated - fine.vol.drawn) <= 0.01 * fine.vol.drawn, JSON.stringify(fine));
    await read("(() => { const s = document.getElementById('simRes'); s.value = 'normal'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await settled();
    const imgA = await shot("carry_orient_before");
    await click("#carryQuick button", "Flip end for end");
    await settled();
    const p1 = await pieceNow();
    await click("#carryQuick button", "Turn 90");
    await settled();
    const p2 = await pieceNow();
    const imgB = await shot("carry_orient_after");
    const vrO = await viewRect();
    let changed = 0, seen = 0;
    for (let y = vrO[1]; y < vrO[1] + vrO[3]; y += 4)
      for (let x = vrO[0]; x < vrO[0] + vrO[2]; x += 4) {
        const p = imgA.at(x, y), q = imgB.at(x, y);
        seen++;
        if (Math.abs(p[0] - q[0]) + Math.abs(p[1] - q[1]) + Math.abs(p[2] - q[2]) > 60) changed++;
      }
    // (the part goes with it: end for end, its end at the other end of X)
    const midX = (b) => (b[0][0] + b[1][0]) / 2;
    // (a part as long as the piece moves little: its place along the piece mirrored, its ends
    // swapped, rather than a fixed distance)
    const flipped = (a, b) => { const len = a.piece[1][0] - a.piece[0][0], f0 = midX(a.part) - a.piece[0][0], f1 = midX(b.part) - b.piece[0][0]; return Math.abs(f1 - (len - f0)) < 1 && (Math.abs(f0 - len / 2) < 0.5 || Math.abs(f1 - f0) > 0.5); };
    check("the carried piece's quick buttons: Flip end for end puts the part at the other end, Turn 90° about A turns it, the piece stays on A, the view changes",
      onAxis(p1.piece) && onAxis(p2.piece) && p0.part && p1.part && flipped(p0, p1) && changed > seen * 0.01, JSON.stringify({ p0, p1, p2: p2.part, changed, seen }));
    // back as it was (the knurl after this is picked on the part where it was)
    await click("#carryQuick button", "Turn 90");
    await settled();
    await click("#carryQuick button", "Turn 90");
    await settled();
    await click("#carryQuick button", "Turn 90");
    await settled();
    await click("#carryQuick button", "Flip end for end");
    await settled();
    // the knurl on the OD, picked on the part (the library for a V-bit)
    await addOp("helical_knurl", "90 deg V-bit");
    const odBand = await pickOn("(x) => x.kind === 'cylindrical_band' && Math.abs(x.data.r[1] - 10) < 0.05", "the OD to knurl");
    const body = [await val("body_back"), await val("body_front")];
    const [back, front] = body.map((t) => (t || "").split(",").map(Number));
    await settled();
    const k = await read(`(() => { const vis = ${VISIBLE}; const t = [...document.querySelectorAll('#tabs button')].find((b) => vis(b)); return { tab: t?.textContent || '', error: vis(document.getElementById('error')) ? document.getElementById('error').textContent : '' }; })()`);
    // (an operation on the 4th axis changed to indexed roughing and back: its Type list offers
    // it, as the Add list does)
    const idxOpt = await read("[...(document.getElementById('opForm')?.elements.__type?.options || [])].map((o) => o.textContent).join('|')");
    check("carry-through: on the 4th axis, an operation's Type list offers Indexed roughing (3+1)", /Indexed roughing \(3\+1\)/.test(idxOpt), idxOpt);
    // (the knurl's simulation: no gouge where the knurl never cut, the carried piece's own
    // resolution on the turned OD was counted as 3340 gouged cells)
    // (as a person does: the playback folded, the view's Simulated stock toggle on, the
    // simulation runs behind)
    if (await where("#simClose")) await click("#simClose");
    await settled();
    const stockBtn = await read("(() => { const b = [...document.querySelectorAll('.view-toggles button')].find((b) => /Simulated stock/.test(b.title)); const r = b.getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2, b.getAttribute('aria-pressed') === 'true']; })()");
    // (on already: off and on again, its simulation started)
    if (stockBtn[2]) {
      await drag(stockBtn, stockBtn, 1);
      await sleep(500);
    }
    await drag(stockBtn, stockBtn, 1);
    const stockToggle = stockBtn[2] ? null : stockBtn;
    await waitFor(() => read("(window.__marcam.state.sim?.stocks || []).length > 0"), "the knurl's simulation", 180000 * SLACK).catch(() => {});
    await settled();
    const gouges = await read("({ error: document.getElementById('error').textContent, cells: (window.__marcam.state.sim?.stocks || []).map((s) => s.gouge_cells), summary: document.getElementById('summary').textContent.split('Simulated stock')[1]?.slice(0, 160) || '' })");
    check("carry-through: the knurl simulated: no gouge reported (the turned OD it never cut is not counted)", gouges.cells.length > 0 && !/gouged/.test(gouges.error) && gouges.cells.every((n) => n === 0), JSON.stringify(gouges));
    // (left on: setup 2's playback below is watched with its stock, as a person turning it on
    // here would see it; this section used to turn it back off, the playback then reading the
    // playback before's stock grid)
    void stockToggle;
    check("carry-through: the knurl on the OD picked on the part (radius 10, clear of the chuck, behind the turned-down part), planned",
      /Cylinder 20\.00/.test(odBand) && back && front && Math.abs(back[1] - 10) < 0.3 && Math.abs(front[1] - 10) < 0.3 && back[0] > -frame.length + 1.9 && front[0] <= -15 && /OK/.test(k.tab) && !k.error, `${odBand}; ${JSON.stringify(body)} ${JSON.stringify(k)}`);
    // its playback starts from the piece setup 1 left: the boss end narrower than the bar
    // (the stock on for it, as the knurl's simulation above left it: not pressed again here, a
    // toggle found off is the app's to answer for)
    const stockOnNow = await read("JSON.stringify({ pressed: [...document.querySelectorAll('.view-toggles button')].find((b) => /Simulated stock/.test(b.title))?.getAttribute('aria-pressed'), stock: window.__marcam.state.machining?.view?.stock, left: window.__marcam.state.machining?.view?.left })");
    check("carry-through: the Simulated stock toggle still on before setup 2's playback, as left", JSON.parse(stockOnNow).pressed === "true", stockOnNow);
    await click("#vtPlay");
    // (its own playback: a stock grid of its own, not the one before's arrays)
    await waitFor(() => read("(() => { const m = window.__marcam.state.machining; return !!m?.r && m.open && !!m.session?.grid && !m.busy; })()"), "the playback", 120000).catch(() => {});
    await sleep(500);
    const ends = await read("(() => { const m = window.__marcam.state.machining; const g = m.session?.grid; if (!g) return { noGrid: true, open: m.open, solid: m.solid, stock: m.view?.stock }; const at = (x) => { const i = Math.round((x - g.x0) / g.dx - 0.5); let mx = 0; for (let j = 0; j < g.na; j++) mx = Math.max(mx, m.r[i * g.na + j]); return +mx.toFixed(2); }; return { boss: at(-3), od: at(-10), bar: at(-40) }; })()");
    await shot("carry_setup2_playing");
    check("carry-through: setup 2's playback starts from what setup 1 left (the ring round the boss, the turned-down OD), not a fresh bar",
      ends.od < ends.bar - 0.5 && ends.bar > 9.5 && ends.bar < 10.5, JSON.stringify(ends));
    await click("#vtPlay").catch(() => {});
    // (the stock turned off again, as this section found it before the knurl: the view's toggles
    // are remembered, and the sections after it start with the stock off. The playback closed first:
    // planning and the playback each keep their own toggles, and it was planning's that was turned on;
    // pressed off in the open playback it stayed on in planning, and the next section's holes and bore
    // were hidden by the opaque stock round them)
    await settled();
    if (await where("#simClose")) await click("#simClose");
    await settled();
    await click(".view-toggles button[title^='Simulated stock']");
    await sleep(300);
    const stockAfter = await read("JSON.stringify({ mode: window.__marcam.viewMode(), kept: JSON.parse(localStorage.getItem('marcam.view.plan') || '{}').stock, pressed: [...document.querySelectorAll('.view-toggles button')].find((b) => /Simulated stock/.test(b.title))?.getAttribute('aria-pressed'), stock: window.__marcam.state.machining?.view?.stock })");
    const offNow = JSON.parse(stockAfter);
    check("carry-through: the playback closed, the Simulated stock toggle pressed off at the end: off in planning, and remembered so", offNow.mode === "plan" && offNow.pressed === "false" && offNow.kept === false, stockAfter);
    await clean("the cut piece carried on");
  }
  // ---------------------------------------------------------------- the view's paths and setups
  // (Mar: "toolpath color glitch": every path drawn in op1's blue while picking; "the toolpaths
  // don't always update when something changes ... hide and unhide"; "the carried over stock
  // looks weird ... should be solid"; "need a way to edit the type of setup after it's been
  // added")
  if (want("the view's paths and setups")) {
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; const s = document.getElementById('example'); s.value = 'plate'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#loadExample");
    await settled();
    await read("window.__marcam.setView('top', {})");
    await sleep(1500);
    // each operation's swatch colour, at points along its own path (projected to the screen)
    const opsAt = `(() => { const st = window.__marcam.state, v = st.three; const p = st.result.programs[st.tab]; const pts = p.toolpath.points, n = pts.length / 4; const starts = (p.toolpath.ops || []).filter((o) => o.id && o.start != null).sort((a, b) => a.start - b.start); const setup = st.tree.doc.setups.find((s) => s.id === st.tree.setup); const PAL = ["#3b82f6", "#f59e0b", "#10b981", "#ef4444", "#a855f7", "#14b8a6", "#e11d48", "#84cc16"]; const r = v.renderer.domElement.getBoundingClientRect(); return starts.map((o, k) => { const end = k + 1 < starts.length ? starts[k + 1].start : n; const i0 = setup.operations.findIndex((x) => x.id === o.id); const hex = setup.operations[i0]?.color || PAL[i0 % PAL.length]; const at = []; for (let i = o.start + 1; i < end && at.length < 40; i += Math.max(1, Math.floor((end - o.start) / 40))) { if (!(pts[4 * i + 3] % 2)) continue; const q = new v.THREE.Vector3(pts[4 * i], pts[4 * i + 1], pts[4 * i + 2]).project(v.camera); if (Math.abs(q.x) < 0.95 && Math.abs(q.y) < 0.95) at.push([r.left + (q.x + 1) / 2 * r.width, r.top + (1 - q.y) / 2 * r.height]); } return { id: o.id, hex, at }; }); })()`;
    // a colour's hue (degrees) and saturation: a path under the stock's light tint keeps its
    // hue, paler
    const hueSat = ([r, g, b]) => {
      const mx = Math.max(r, g, b), mn = Math.min(r, g, b), d = mx - mn;
      if (!d) return [0, 0];
      const h = mx === r ? ((g - b) / d) % 6 : mx === g ? (b - r) / d + 2 : (r - g) / d + 4;
      return [(h * 60 + 360) % 360, d / mx];
    };
    const near = (img, hex, at) => {
      const [h0] = hueSat([parseInt(hex.slice(1, 3), 16), parseInt(hex.slice(3, 5), 16), parseInt(hex.slice(5, 7), 16)]);
      let hit = 0;
      for (const [x, y] of at) {
        let ok = false;
        for (let dy = -3; dy <= 3 && !ok; dy++)
          for (let dx = -3; dx <= 3 && !ok; dx++) {
            const q = img.at(Math.round(x + dx), Math.round(y + dy));
            if (!q) continue;
            const [h, sat] = hueSat(q);
            const dh = Math.min(Math.abs(h - h0), 360 - Math.abs(h - h0));
            if (sat > 0.2 && dh < 22) ok = true;
          }
        if (ok) hit++;
      }
      return at.length ? hit / at.length : 0;
    };
    // looked at again, up to 10 s, until `ok` of what is seen holds. (These three checks red in the full
    // runs, green run again alone, full-31 to full-45: not a wait, but the section before leaving the
    // simulated stock on in planning, which hid the holes and the bore; it turns it off now)
    const coloursSeen = async (tag, ok = (seen) => seen.filter((o) => o.at >= 3).every((o) => o.seen >= 0.5)) => {
      let seen;
      for (const t0 = Date.now(); ; await sleep(1000)) {
        const ops = await read(opsAt);
        const img = await shot(`paths_colours_${tag}`);
        seen = ops.map((o) => ({ id: o.id, hex: o.hex, at: o.at.length, seen: +near(img, o.hex, o.at).toFixed(2) }));
        if (ok(seen) || Date.now() - t0 > 10000) return seen;
      }
    };
    const normal = await coloursSeen("normal");
    check("the view: each operation's path drawn in its own swatch colour, where its path is", normal.length >= 3 && normal.filter((o) => o.at >= 3).every((o) => o.seen >= 0.5), JSON.stringify(normal));
    // (Mar: "all the other toolpaths disappeared when I made this last one"; "the part is gone
    // and I can't get it back") letters typed with the page focused, the pointer off the view
    // (a form drawn again under the caret): the view's toggles stay as they are
    const view0 = await read("JSON.stringify(window.__marcam.state.machining.view)");
    await read("(() => { document.activeElement?.blur?.(); return true; })()");
    await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: 5, y: 5 });
    for (const ch of "optsr") await type(ch);
    await settled();
    const view1 = await read("JSON.stringify(window.__marcam.state.machining.view)");
    check("the view: letters typed off the view (o, p, t, s, r) toggle nothing", view0 === view1, `${view0} -> ${view1}`);
    // a new operation added (on another tool than some): every operation's path still drawn in
    // its own colour (none hidden by it being selected)
    // (a copy of the holes, as a person makes one with its ⧉ button: a new operation, selected;
    // drawn over its original, so one of the two colours is seen there)
    const idsBefore = await read("window.__marcam.state.tree.doc.setups[0].operations.map((o) => o.id)");
    await click('#tree .tree-op[data-op="op3"] [data-act="dup"]');
    await waitFor(() => read("window.__marcam.state.tree.doc.setups[0].operations.length === " + (normal.length + 1)), "the copy added", 60000).catch(() => {});
    await settled();
    await read("window.__marcam.setView('top', {})");
    await sleep(1500);
    const added = await coloursSeen("added", (a) => a.length === normal.length + 1 && a.filter((o) => o.at >= 3 && o.id !== "op3").length > 0 && Math.max(...a.filter((o) => o.id === "op3" || !normal.some((n) => n.id === o.id)).map((o) => o.seen)) >= 0.5 && a.filter((o) => o.at >= 3 && o.id !== "op3" && normal.some((n) => n.id === o.id)).every((o) => o.seen >= 0.5));
    const tools = await read("[...new Set(window.__marcam.state.tree.doc.setups[0].operations.map((o) => o.tool))].length");
    // (the copy goes in after its original: the id that is new)
    const copyOf = await read(`window.__marcam.state.tree.doc.setups[0].operations.map((o) => o.id).find((id) => !${JSON.stringify(idsBefore)}.includes(id))`);
    const seenOf = (id) => added.find((o) => o.id === id)?.seen ?? 0;
    check("the view: a new operation added and selected, ops on several tools: every operation's path still in its own colour at its path (the copy's over its original)",
      tools >= 2 && added.length === normal.length + 1 && added.filter((o) => o.at >= 3 && o.id !== "op3" && o.id !== copyOf).every((o) => o.seen >= 0.5) && Math.max(seenOf("op3"), seenOf(copyOf)) >= 0.5, JSON.stringify({ tools, copyOf, added }));
    // (the copy deleted, as a person does: its ✕; the checks after see the plate as it was)
    await read("(() => { window.confirm = () => true; return true; })()");
    await click(`#tree .tree-op[data-op="${copyOf}"] [data-act="delete"]`);
    await waitFor(() => read("window.__marcam.state.tree.doc.setups[0].operations.length === " + normal.length), "the copy deleted", 30000).catch(() => {});
    await settled();
    await read("window.__marcam.setView('top', {})");
    await sleep(1500);
    // picking for the pocket: the same colours (were all op1's blue)
    await click('#tree .tree-op[data-op="op2"] [data-act="select"]');
    await settled();
    // (picking is on while it is selected)
    await waitFor(() => read("!!window.__marcam.state.tree.picking"), "picking", 30000).catch(() => {});
    await read("window.__marcam.setView('top', {})");
    await sleep(1500);
    const picking = await coloursSeen("picking");
    check("the view while picking: each operation's path still in its own swatch colour (not all op1's)", picking.filter((o) => o.at >= 3).every((o) => o.seen >= 0.5) && picking.length === normal.length, JSON.stringify(picking));
    // the pocket's step-down and its colour changed: both on the screen, nothing toggled
    await read("window.__marcam.setView('iso', {})");
    await sleep(1200);
    const segs = () => read("(() => { const st = window.__marcam.state; const p = st.result.programs[st.tab]; return p.toolpath.points.length / 4; })()");
    const s0 = await segs();
    await openMore("opEditor");
    await typeInto("#opForm [name=step_down]", "0.5");
    await settled();
    const s1 = await segs();
    const drawn = await read("(() => { const v = window.__marcam.state.three, m = window.__marcam.state.machining; return { still: v.cutLines?.geometry.getAttribute('position')?.count || 0, playback: (m.paths?.cut || []).reduce((a, l) => a + l.geometry.getAttribute('position').count, 0) }; })()");
    const sw = await read("(() => { const r = document.querySelector('#tree .tree-op[data-op=\"op2\"] input[type=color]').getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2]; })()");
    await read("(() => { const i = document.querySelector('#tree .tree-op[data-op=\"op2\"] input[type=color]'); i.value = '#ff00ff'; i.dispatchEvent(new Event('input', { bubbles: true })); i.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await settled();
    await sleep(800);
    const after = await coloursSeen("recoloured");
    const pocket = after.find((o) => o.id === "op2");
    check("the view: the pocket's step-down changed: its new path drawn (no hide/show); its colour changed: drawn in it at once",
      s1 > s0 && (drawn.still >= 2 * (s1 - 2) * 0.5 || drawn.playback > 0) && pocket?.hex === "#ff00ff" && pocket.seen >= 0.5, JSON.stringify({ s0, s1, drawn, pocket, sw }));
    await clean("the paths in their colours");
    // the carried piece: drawn as the stock is (Mar, 2026-12-13: see-through, its outline), no
    // stripes of edges
    await read("(() => { for (const [id, v] of [['treeAddKind', 'vise'], ['treeAddFrom', 'carry']]) { const s = document.getElementById(id); s.value = v; s.dispatchEvent(new Event('change', { bubbles: true })); } return true; })()");
    await click("#treeAddSetup");
    await waitFor(() => read("window.__marcam.state.three.groups.stock.children.some((o) => o.userData.carried)"), "the carried piece", 120000 * SLACK).catch(() => {});
    await settled();
    await read("window.__marcam.setView('iso', {})");
    await sleep(1500);
    const box = await read("(() => { const v = window.__marcam.state.three; const g = v.groups.stock; const b = new v.THREE.Box3().setFromObject(g); const r = v.renderer.domElement.getBoundingClientRect(); let lo = [1e9, 1e9], hi = [-1e9, -1e9]; for (const x of [b.min.x, b.max.x]) for (const y of [b.min.y, b.max.y]) for (const z of [b.min.z, b.max.z]) { const q = new v.THREE.Vector3(x, y, z).project(v.camera); const sx = r.left + (q.x + 1) / 2 * r.width, sy = r.top + (1 - q.y) / 2 * r.height; lo = [Math.min(lo[0], sx), Math.min(lo[1], sy)]; hi = [Math.max(hi[0], sx), Math.max(hi[1], sy)]; } return { lo, hi, edges: g.children.some((o) => o.children.some((c) => c.isLineSegments)), seeThrough: g.children.filter((o) => !o.userData.guide).every((o) => o.children.every((c) => c.isLineSegments || (c.material?.transparent && c.material.opacity < 1))) }; })()");
    const pimg = await shot("carried_piece_solid");
    // the middle of its outline: covered (not the background), and few sharp light/dark
    // alternations along rows (stripes of edge lines)
    const [x0, y0] = [box.lo[0] + (box.hi[0] - box.lo[0]) * 0.3, box.lo[1] + (box.hi[1] - box.lo[1]) * 0.3];
    const [x1, y1] = [box.lo[0] + (box.hi[0] - box.lo[0]) * 0.7, box.lo[1] + (box.hi[1] - box.lo[1]) * 0.7];
    let covered = 0, n = 0, flips = 0, steps = 0;
    for (let y = Math.round(y0); y < y1; y += 3) {
      let prev = null;
      for (let x = Math.round(x0); x < x1; x += 1) {
        const q = pimg.at(x, y);
        if (!q) continue;
        const l = q[0] + q[1] + q[2];
        n++;
        if (l > 120) covered++;
        if (prev != null) {
          steps++;
          if (Math.abs(l - prev) > 90) flips++;
        }
        prev = l;
      }
    }
    check("the carried piece: drawn as the stock is (see-through, its outline), no stripes across it", box.edges && box.seeThrough && covered > n * 0.9 && flips < steps * 0.05, JSON.stringify({ edges: box.edges, seeThrough: box.seeThrough, covered, n, flips, steps }));
    // the setup's type, from its icon cards at the top of its details (Mar: "just move up the
    // icon based one"): for the carried setup, the
    // plate's first (a part, operations), and a setup with no part
    const typeSwitch = async (label, from, to) => {
      await click("#tree .tree-setup.active [data-act=setup]");
      await settled();
      const vr = await viewRect();
      const img0 = await shot(`type_${label}_before`);
      const before = await read("(() => { const st = window.__marcam.state; const s = st.tree.doc.setups.find((x) => x.id === st.tree.setup); return { kind: s.kind || '', holding: s.holding?.kind, stock: s.stock?.shape, jaws: st.three.groups.jaws?.children.length || 0, row: (r => Math.round(r.top))(document.getElementById('setupType').getBoundingClientRect()), icons: document.querySelectorAll('#setupType .sd-kind svg').length, shown: [...document.querySelectorAll('.sd-kind')].filter((e) => e.getBoundingClientRect().height > 0).length }; })()");
      await click(`#setupType [data-setkind=${to}]`);
      await waitFor(() => read(`(() => { const st = window.__marcam.state; return st.tree.doc.setups.find((x) => x.id === st.tree.setup)?.kind === '${to}'; })()`), `${label}: the type changed`, 30000).catch(() => {});
      await settled();
      await sleep(1000);
      const now = await read("(() => { const st = window.__marcam.state; const s = st.tree.doc.setups.find((x) => x.id === st.tree.setup); return { kind: s.kind || '', holding: s.holding?.kind, stock: s.stock?.shape, jaws: st.three.groups.jaws?.children.length || 0 }; })()");
      const img1 = await shot(`type_${label}_after`);
      let diff = 0, m = 0;
      for (let y = vr[1]; y < vr[1] + vr[3]; y += 4)
        for (let x = vr[0]; x < vr[0] + vr[2]; x += 4) {
          const p = img0.at(x, y), q = img1.at(x, y);
          m++;
          if (Math.abs(p[0] - q[0]) + Math.abs(p[1] - q[1]) + Math.abs(p[2] - q[2]) > 60) diff++;
        }
      check(`the setup's type (${label}): its icon cards at the top of its details (none further down); ${from} -> ${to} switches it, the stock and the fixture change on the screen`,
        before.row < 600 && before.icons === 3 && before.shown === 3 && now.kind === to && now.holding !== before.holding && (to === "vise" ? now.jaws > 0 : now.jaws === 0) && diff > m * 0.02, JSON.stringify({ before, now, diff, m }));
    };
    await typeSwitch("carried", "3-axis vise", "rotary");
    // the plate's first setup: a part and operations
    await click('#tree .tree-setup[data-setup="vise1"] [data-act=setup]');
    await settled();
    await typeSwitch("a part, operations", "3-axis vise", "rotary");
    await typeSwitch("back", "4th axis", "vise");
    // a setup with no part (a new project)
    await click("#menuFile > summary");
    await sleep(200);
    await click("#projectNew");
    await settled();
    // (the new project in the tree: behind a plan of the one before, on a slow machine)
    await waitFor(() => where("#treeAddKind"), "the new project's + Add setup", 60000);
    await read("(() => { const s = document.getElementById('treeAddKind'); s.value = 'rotary'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#treeAddSetup");
    await settled();
    await typeSwitch("no part", "4th axis", "vise");
    await clean("the setup's type");
  }
}
