// usereye: the app round it: text size, rest material warning, the tool list, dropped operations,
// re-made setups, File in inches, the engine after a panic, names with markup, other servers blocked.
// Run by web/tests/usereye.mjs, in its order (after the views before it); the harness (the browser,
// check, shot, want, SECTION_S, the options) is ./common.mjs. The helpers it takes from the views
// before it come in `shared`.

import { existsSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { loadExample } from "../example.mjs";
import { sleep, waitFor } from "../harness.mjs";
import { stepPart, stl } from "../open_pockets.mjs";
import { S, SLACK, VISIBLE, appUp, check, clean, click, events, key, knobUp, openIssues, partDrawn, read, root, shot, storedZip,
  testsDir, url, viewRect, views, want, where } from "./common.mjs";

export default async function (shared) {
  const { pocketEye, settled, typeInto } = shared;
  // ---------------------------------------------------------------- the view's grid
  // (Mar, 2027-01-01: "it needs to be a real dimensioned grid that subdivides properly at the current zoom level")
  // the plate from the top, light and dark: the numbers written beside it (a canvas's, so read off the element that
  // says what is written and where) against the screen's own pixels: a line of the grid at each, and the vise's jaws,
  // 8 mm in front of the stock (Y 0 to 40) and behind it, where the numbers say -8 and 48; the wheel makes the step
  // finer and coarser, the jaws still where the numbers say; the work zero picked on the stock's corner through the
  // grid: its 0 goes there
  if (want("the view's grid")) {
    const plans = () => read("document.getElementById('status').textContent");
    const grid = () => read("(() => { const e = document.getElementById('viewGrid'); const r = document.querySelector('#view3d canvas').getBoundingClientRect(); return { step: +e.dataset.step, numbers: JSON.parse(e.dataset.numbers).map(([axis, text, x, y]) => ({ axis, v: +text, x: x + r.left, y: y + r.top })) }; })()");
    /** Where a value of an axis is on the screen, by its two numbers furthest apart (a face view: evenly spaced). */
    const at = (g, axis, v) => {
      const k = axis === "X" ? "x" : "y", list = g.numbers.filter((q) => q.axis === axis).sort((a, b) => a.v - b.v);
      const [a, b] = [list[0], list[list.length - 1]];
      return a[k] + ((v - a.v) * (b[k] - a[k])) / (b.v - a.v);
    };
    const wheel = async (n) => {
      const [x, y, w, h] = await viewRect();
      for (let i = 0; i < Math.abs(n); i++) {
        await S("Input.dispatchMouseEvent", { type: "mouseWheel", x: x + w / 2, y: y + h / 2, deltaX: 0, deltaY: n > 0 ? -120 : 120 });
        await sleep(30);
      }
      await sleep(900);
    };
    const lum = (c) => 0.3 * c[0] + 0.59 * c[1] + 0.11 * c[2];
    /** How far (px) the edge of the jaw at Y `v` is from where the numbers say it is: the strongest step between two
     *  rows within 4 px of it, each row averaged along the jaw (a number's text or tick is a small part of it). */
    const edgeOff = (img, g, v) => {
      const y = at(g, "Y", v), [x0, x1] = [1, 59].map((x) => Math.round(at(g, "X", x)));
      const row = (j) => { let t = 0; for (let x = x0; x <= x1; x++) t += lum(img.at(x, j)) / (x1 - x0 + 1); return t; };
      let best = [0, 99];
      for (let j = Math.round(y) - 4; j <= y + 4; j++) {
        const d = Math.abs(row(j) - row(j - 1));
        if (d > best[0]) best = [d, Math.abs(j - y)];
      }
      return best[0] > 4 ? best[1] : 99;
    };
    const jaws = (img, g) => [-8, 48].map((v) => +edgeOff(img, g, v).toFixed(1));
    for (const scheme of ["light", "dark"]) {
      await S("Emulation.setEmulatedMedia", { features: [{ name: "prefers-color-scheme", value: scheme }] });
      await S("Page.navigate", { url });
      await appUp();
      await loadExample(read, "plate");
      await settled();
      await sleep(1500);
      // framed again, as a project opened is: drawn once, not on each of the ~110 frames after in which the controls
      // still round the camera's place (1e-14 mm a frame; on a software renderer each took twice as long)
      await read(`(() => {
        const v = window.__marcam.state.three, c = v.controls.target.toArray(), w = (window.__redrawn = { n: 0, frames: 0 });
        new MutationObserver(() => w.n++).observe(document.getElementById('viewGrid'), { attributes: true });
        v.camera.position.set(c[0] - 64 * 0.3, c[1] - 64 * 1.2, c[2] + 64 * 0.9);
        v.controls.update();
        const f = () => { if (++w.frames < 120) requestAnimationFrame(f); };
        requestAnimationFrame(f);
        return true;
      })()`);
      await waitFor(() => read("window.__redrawn.frames >= 120"), "120 frames", 60000 * SLACK);
      const redrawn = await read("window.__redrawn.n");
      check(`${scheme}: the view framed: the grid drawn for it, then at rest`, redrawn >= 1 && redrawn <= 3, `drawn ${redrawn} times in 120 frames`);
      await S("Page.navigate", { url });
      await appUp();
      await loadExample(read, "plate");
      await settled();
      await sleep(1500);
      // (the view cube's Top, as it stands in the home view)
      const [x0, y0, w, h] = await viewRect();
      for (const type of ["mousePressed", "mouseReleased"]) await S("Input.dispatchMouseEvent", { type, x: x0 + w - 57, y: y0 + 35, button: "left", clickCount: 1 });
      await sleep(1500);
      const was = await plans();
      const g = await grid(), img = await shot(`grid_${scheme}_top`);
      // a line at each ten, over the empty ground above the vise
      const column = (x) => { let t = 0; for (let y = y0 + 3; y < y0 + 15; y++) t += lum(img.at(x, y)) / 12; return t; };
      const tens = g.numbers.filter((q) => q.axis === "X" && q.v % 10 === 0 && q.x < x0 + w - 160 && q.x > x0 + 130);
      const lines = tens.map((q) => Math.max(...[-1, 0, 1].map((d) => Math.abs(column(Math.round(q.x) + d) - (column(Math.round(q.x) - 4) + column(Math.round(q.x) + 4)) / 2))));
      check(`${scheme}: from the top, numbers on both axes and a line of the grid at every ten`, g.step === 1 && tens.length >= 3 && g.numbers.some((q) => q.axis === "Y") && lines.every((d) => d > 5), JSON.stringify({ step: g.step, tens: tens.map((q) => q.v), lines: lines.map((d) => +d.toFixed(1)) }));
      check(`${scheme}: the jaws' faces are where the numbers say Y -8 and 48`, jaws(img, g).every((d) => d <= 1.5), `px off: ${jaws(img, g)}`);
      await wheel(-18);
      const far = await grid(), farImg = await shot(`grid_${scheme}_far`);
      check(`${scheme}: the wheel out: a coarser step, the jaws still where the numbers say`, far.step === 10 && jaws(farImg, far).every((d) => d <= 1.5), JSON.stringify({ step: far.step, off: jaws(farImg, far) }));
      await wheel(78);
      const close = await grid();
      await shot(`grid_${scheme}_close`);
      const gap = (q) => { const v = q.numbers.filter((p) => p.axis === "X").map((p) => p.v).sort((a, b) => a - b); return Math.min(...v.slice(1).map((c, i) => c - v[i])); };
      check(`${scheme}: the wheel in: finer steps and numbers, those of both axes still in the view`, close.step <= 0.1 && gap(close) < gap(g) && ["X", "Y"].every((a) => close.numbers.filter((q) => q.axis === a).length >= 2), JSON.stringify({ step: close.step, gap: [gap(g), gap(close)] }));
      await wheel(-60);
      const back = await grid();
      check(`${scheme}: back out: the grid as it was, nothing planned`, back.step === g.step && Math.abs(at(back, "X", 0) - at(g, "X", 0)) < 1 && (await plans()) === was, JSON.stringify({ step: back.step, x0: [at(g, "X", 0), at(back, "X", 0)] }));
      // the work zero picked through it
      const corner = [at(back, "X", 60), at(back, "Y", 40)];
      const under = await read(`(() => { const e = document.elementFromPoint(${g.numbers[0].x}, ${g.numbers[0].y}); return e?.tagName + ' ' + !!e?.closest('#view3d'); })()`);
      await click("#tree .tree-setup.active [data-act=setup]");
      await waitFor(() => read("document.getElementById('wcsZero')?.options.length > 3"), "the points of the stock", 60000);
      await click("#wcsPick");
      await waitFor(() => read("document.getElementById('wcsPick')?.getAttribute('aria-pressed') === 'true'"), "the picking", 30000);
      await sleep(600);
      await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: corner[0], y: corner[1] });
      for (const type of ["mousePressed", "mouseReleased"]) await S("Input.dispatchMouseEvent", { type, x: corner[0], y: corner[1], button: "left", clickCount: 1 });
      const moved = await waitFor(async () => { const q = await grid(); return Math.abs(at(q, "X", 0) - corner[0]) < 1.5 && Math.abs(at(q, "Y", 0) - corner[1]) < 1.5 && q; }, "the grid's 0 on the corner", 20000).catch(() => null);
      await shot(`grid_${scheme}_zero`);
      check(`${scheme}: the work zero picked on the stock's corner through the grid: the grid's 0 is there`, !!moved && under === "CANVAS true", JSON.stringify({ corner: corner.map(Math.round), under }));
      await clean(`${scheme}: the view's grid`);
    }
    await S("Emulation.setEmulatedMedia", { features: [] });
  }
  // ---------------------------------------------------------------- text size
  // (Mar 2026-12-14: "add a way to scale the font size / UI. The text is all a little small")
  // View > Text size found by its name as a person finds it, made larger: the menus, the tree and
  // the fields' text grow together (measured on what is under the pointer), the 3D view still one
  // view under the pointer; remembered after a reload; the keys Ctrl+Shift+= and Ctrl+Shift+0; at
  // 150% and 90% nothing in the bar or the left pane runs out of its box.
  if (want("text size")) {
    const scheme = (await read("matchMedia('(prefers-color-scheme: dark)').matches")) ? "dark" : "light";
    /** The font size of what is under the pointer at the middle of the visible `css` (its `text`). */
    const fontAt = async (css, text) => {
      const p = await where(css, text);
      if (!p) return null;
      return read(`(() => { const e = document.elementFromPoint(${p[0]}, ${p[1]}); return e ? parseFloat(getComputedStyle(e).fontSize) : null; })()`);
    };
    const sizes = async () => ({
      menu: await fontAt("#projectBar details.menu > summary", "^View$"),
      tree: await fontAt("#tree .tree-label"),
      body: await read("parseFloat(getComputedStyle(document.body).fontSize)"),
    });
    const shownValue = () => read(`(() => { const vis = ${VISIBLE}; const g = [...document.querySelectorAll('[role=group]')].find((e) => /Text size/i.test(e.getAttribute('aria-label') || '') && vis(e)); return g ? g.querySelector('output')?.textContent.trim() ?? '' : null; })()`);
    const viewMenuOpen = async () => {
      if (!(await read("document.getElementById('menuView').open"))) await click("#projectBar details.menu > summary", "^View$");
      await sleep(200);
    };
    const keys = async (code, key, vk) => {
      await S("Input.dispatchKeyEvent", { type: "rawKeyDown", key, code, modifiers: 2 | 8, windowsVirtualKeyCode: vk });
      await S("Input.dispatchKeyEvent", { type: "keyUp", key, code, modifiers: 2 | 8, windowsVirtualKeyCode: vk });
      await sleep(300);
    };
    /** What runs out of its box: bar items overlapping, the left pane wider than itself, labels cut. */
    const overflow = () => read(`(() => { const vis = ${VISIBLE}; const out = []; const bar = [...document.getElementById('projectBar').children].filter((e) => vis(e) || e.tagName === 'DETAILS').map((e) => [e, e.getBoundingClientRect()]).filter(([, r]) => r.width > 2);
      for (let i = 0; i < bar.length; i++) for (let j = i + 1; j < bar.length; j++) { const [a, ra] = bar[i], [b, rb] = bar[j]; if (ra.left < rb.right - 1 && rb.left < ra.right - 1 && ra.top < rb.bottom - 1 && rb.top < ra.bottom - 1) out.push('bar: ' + (a.id || a.textContent.trim().slice(0, 20)) + ' over ' + (b.id || b.textContent.trim().slice(0, 20))); }
      for (const e of document.querySelectorAll('#projectBar select')) if (vis(e) && e.getBoundingClientRect().width < 100) out.push('bar: ' + (e.id || 'a list') + ' squeezed to ' + Math.round(e.getBoundingClientRect().width) + ' px');
      const left = document.getElementById('left'); if (left.scrollWidth > left.clientWidth + 1) out.push('left pane scrolls sideways: ' + left.scrollWidth + ' > ' + left.clientWidth);
      for (const e of document.querySelectorAll('#left button, #left label, #left summary, #left .tree-label, #projectBar summary, #projectBar button')) { if (!vis(e)) continue; const s = getComputedStyle(e); if (s.overflow === 'visible' && s.overflowX === 'visible') continue; if (s.textOverflow === 'ellipsis') continue; if (e.scrollWidth > e.clientWidth + 1 || e.scrollHeight > e.clientHeight + 2) out.push('cut: ' + e.textContent.trim().slice(0, 30)); }
      return out; })()`);
    await S("Page.navigate", { url });
    await knobUp();
    await settled();
    const s0 = await sizes();
    // found by its name: the View menu, its "Text size", the larger button
    await viewMenuOpen();
    const named = await shownValue();
    check(`[${scheme}] View > Text size is there by its name, at 100% to begin with`, named === "100%", JSON.stringify({ named, s0 }));
    await shot(`text_size_100_${scheme}`);
    await click("[role=group][aria-label='Text size'] button[aria-label='Larger text']");
    await click("[role=group][aria-label='Text size'] button[aria-label='Larger text']");
    await sleep(300);
    const v125 = await shownValue();
    const s1 = await sizes();
    await shot(`text_size_125_menu_${scheme}`);
    const near = (a, b) => a != null && b != null && Math.abs(a - b) < 0.3;
    check(`[${scheme}] two clicks on Larger: 125%, the menu still open, the menus' text, the tree's and the page's 1.25 times as big`,
      v125 === "125%" && near(s1.menu, s0.menu * 1.25) && near(s1.tree, s0.tree * 1.25) && near(s1.body, s0.body * 1.25), JSON.stringify({ v125, s0, s1 }));
    // remembered: a reload comes back at 125%, before anything is clicked
    await S("Page.navigate", { url });
    await knobUp();
    await settled();
    const s2 = await sizes();
    await shot(`text_size_125_${scheme}`);
    const vw = await views();
    check(`[${scheme}] reloaded: still 125% (the text as big as before the reload), the 3D view one view, under the pointer`,
      near(s2.menu, s1.menu) && near(s2.tree, s1.tree) && vw.n === 1 && vw.top === "CANVAS", JSON.stringify({ s2, vw }));
    // the keys: Ctrl+Shift+= twice, 150%
    await keys("Equal", "+", 187);
    await keys("Equal", "+", 187);
    await viewMenuOpen();
    const v150 = await shownValue();
    const s3 = await sizes();
    await click("#projectBar details.menu > summary", "^View$");
    await sleep(200);
    // the op tree usable at 150%: a click on an operation selects it, its fields at the bigger size
    const op = await where("#tree .tree-op .tree-label");
    if (op) await click("#tree .tree-op .tree-label");
    await sleep(800);
    const field = await fontAt("#treeDetails .scrub input[data-scrub]");
    await shot(`text_size_150_${scheme}`);
    const o150 = await overflow();
    check(`[${scheme}] Ctrl+Shift+= twice: 150%, the text 1.5 times as big, an operation's fields too after a click on it`,
      v150 === "150%" && near(s3.tree, s0.tree * 1.5) && (!op || (field != null && field > 12 * 1.4)), JSON.stringify({ v150, s3, field, op: !!op }));
    check(`[${scheme}] at 150%: nothing in the bar over something else, nothing cut in the left pane`, o150.length === 0, JSON.stringify(o150));
    // 90%: the Smaller button from 100%
    await keys("Digit0", ")", 48);
    await viewMenuOpen();
    await click("[role=group][aria-label='Text size'] button[aria-label='Smaller text']");
    await sleep(300);
    const v90 = await shownValue();
    const s4 = await sizes();
    await click("#projectBar details.menu > summary", "^View$");
    await sleep(200);
    await shot(`text_size_90_${scheme}`);
    const o90 = await overflow();
    check(`[${scheme}] Ctrl+Shift+0 then Smaller: 90%, the text 0.9 times as big, nothing over something else or cut`,
      v90 === "90%" && near(s4.tree, s0.tree * 0.9) && o90.length === 0, JSON.stringify({ v90, s4, o90 }));
    // back to 100% by the key, and so after a reload (the sections after this one at 100%)
    await keys("Digit0", ")", 48);
    await S("Page.navigate", { url });
    await knobUp();
    const s5 = await sizes();
    check(`[${scheme}] Ctrl+Shift+0: back to 100%, and so after a reload`, near(s5.menu, s0.menu) && near(s5.body, s0.body), JSON.stringify({ s5, s0 }));
    await clean("text size");
  }
  // ---------------------------------------------------------------- rest material warning
  // (Mar's impeller finish comparison, refinement 6) tests/fixtures/rest_material: the knob's 5 mm
  // step finished by a 3.175 ball, its corners out of reach: "REST: ..." in the Warnings and errors
  // bar a moment after "Updated"; kept (the same toolpaths: nothing asked again) and shown without a
  // flicker through a feed edit, through an edit of the toolpaths (the warning of the plan before
  // stays until the new answer lands) and an output's rename; the playback opens without waiting for
  // it (it is measured by a worker of its own, never the simulating one); not in the NC
  if (want("rest material warning")) {
    // the project with its mesh in one .marcam, as File > Save writes it (a bare .toml has no mesh)
    const fx = join(testsDir, "..", "..");
    const file = join(mkdtempSync(join(tmpdir(), "marcam-rest-")), "rest_material.marcam");
    writeFileSync(file, storedZip([
      ["project.toml", readFileSync(join(fx, "tests", "fixtures", "rest_material.marcam.toml"))],
      ["rest_material.stl", readFileSync(join(fx, "examples", "knob", "knob.stl"))],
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
    const restText = () => read("(() => { const st = window.__marcam.state; return (st.result?.programs || []).flatMap((p) => (p.warnings || []).filter((w) => /^REST: /.test(w))); })()");
    const badge = () => read("document.getElementById('issuesWarnings')?.textContent.trim() || ''");
    const listed = () => read("(() => { const l = document.getElementById('issuesList'); return l ? l.textContent : ''; })()");
    const planned = () => read("(() => { const st = window.__marcam.state; return window.__marcam.project?.state?.fileName === 'rest_material.marcam' && !!st.result?.programs?.length && window.__marcam.planIdle() && document.body.dataset.state !== 'busy'; })()");
    // the answer of the engine for the results shown: the page's stored key for the setup is theirs
    const answered = () => read("(() => { const st = window.__marcam.state; const r = st.result; const k = window.__marcam.restPage.get(r?.setupId ?? '')?.key; return !!r && !!r.rest_key && k === r.rest_key && !r.rest_pending; })()");
    await waitFor(planned, "rest_material planned", 240000 * SLACK);
    // after "Updated": the warning, in the bar's list and its badge
    await waitFor(async () => (await restText()).length > 0, "the REST warning", 120000 * SLACK).catch(() => {});
    await waitFor(answered, "the answer for the plan", 120000 * SLACK).catch(() => {});
    await settled();
    const first = await restText();
    await click("#issues > summary");
    await sleep(300);
    const text0 = await listed();
    await click("#issues > summary");
    check("rest material: the warning is in Warnings and errors after Updated: one REST line, naming the operation by its project id, the badge counting it, not marked as updating",
      first.length === 1 && /leaves \d+% of its picked faces uncut/.test(first[0]) && /op1/.test(first[0]) && /REST: /.test(text0) && !/updating/.test(text0) && /warning/.test(await badge()), JSON.stringify({ first, badge: await badge() }));
    // samples of the badge while a replan runs: it is there at every one, never gone and back
    const watch = (ms) => read(`(async () => { const out = []; const t0 = performance.now(); while (performance.now() - t0 < ${ms}) { const st = window.__marcam.state; out.push({ badge: !!document.getElementById('issuesWarnings'), rest: (st.result?.programs || []).some((p) => (p.warnings || []).some((w) => /^REST: /.test(w))), busy: document.body.dataset.state === 'busy' }); await new Promise((r) => setTimeout(r, 40)); } return out; })()`);
    const edit = (fn) => read(`(() => { const t = document.getElementById('job'); const j = JSON.parse(t.value); (${fn})(j); t.value = JSON.stringify(j, null, 2); t.dispatchEvent(new Event('input', { bubbles: true })); return true; })()`);
    const flicker = (samples) => samples.filter((x) => !x.badge || !x.rest).length;
    // a feed edit: no new answer asked for, no flicker
    let sampling = watch(8000);
    await edit("(j) => { j.setups[0].operations[0].feed += 25; }");
    let samples = await sampling;
    await waitFor(planned, "the replan after a feed edit", 240000 * SLACK);
    const afterFeed = await restText();
    check("rest material: a feed edit keeps the warning, at every sample of the replan (no flicker)",
      afterFeed.length === 1 && flicker(samples) === 0, JSON.stringify({ n: samples.length, gone: flicker(samples), afterFeed }));
    // the toolpaths edited (a finer stepover): the warning of the plan before stays, marked as
    // updating, until the new answer lands; the playback opens meanwhile, the check being a call of
    // its own worker alone
    const before = await read("(() => { const st = window.__marcam.state; window.__marcam.sessionWas = window.__marcam.machining?.state?.session || null; return { key: st.result.rest_key }; })()");
    const poll = read(`(async () => {
      const t0 = performance.now(); const o = { restOnRest: 0, restElsewhere: 0, newKeyAt: null, sessionAt: null, answerAt: null, updatingSeen: false, sessionWhileCheck: false };
      while (performance.now() - t0 < ${180000 * SLACK} && o.answerAt === null) {
        const st = window.__marcam.state; const now = Math.round(performance.now() - t0);
        const flight = window.__marcam.inFlight().filter((c) => c.cmd === 'restCheck');
        o.restOnRest += flight.filter((c) => c.worker === 'rest').length ? 1 : 0;
        o.restElsewhere += flight.filter((c) => c.worker !== 'rest').length;
        const fresh = st.result?.rest_key && st.result.rest_key !== ${JSON.stringify(before.key)};
        if (fresh && o.newKeyAt === null) o.newKeyAt = now;
        if (fresh && /updating/.test(document.getElementById('issuesList')?.textContent || '')) o.updatingSeen = true;
        const sess = window.__marcam.machining?.state?.session;
        if (fresh && sess && sess !== window.__marcam.sessionWas && o.sessionAt === null) { o.sessionAt = now; o.sessionWhileCheck = flight.length > 0; }
        if (fresh && window.__marcam.restPage.get(st.result.setupId ?? '')?.key === st.result.rest_key && !st.result.rest_pending) o.answerAt = now;
        await new Promise((r) => setTimeout(r, 20));
      }
      return o;
    })()`);
    sampling = watch(15000);
    await edit("(j) => { j.setups[0].operations[0].stepover_deg = 2.5; }");
    samples = await sampling;
    const o = await poll;
    await waitFor(planned, "the replan after a stepover edit", 240000 * SLACK);
    const after = await restText();
    check("rest material: an edit of the toolpaths keeps the warning of the plan before, marked updating, no flicker, and the new answer lands (the page's stored key is the new results')",
      after.length === 1 && flicker(samples) === 0 && o.answerAt !== null && o.updatingSeen, JSON.stringify({ n: samples.length, gone: flicker(samples), after, o }));
    check("rest material: the check is only ever a call of the rest worker (seen there, never on another), and the new plan's key was seen",
      o.restOnRest > 0 && o.restElsewhere === 0 && o.newKeyAt !== null, JSON.stringify(o));
    await waitFor(() => read("!!window.__marcam.machining?.state?.session && window.__marcam.machining.state.session !== window.__marcam.sessionWas"), "the new playback session", 120000 * SLACK).catch(() => {});
    check("rest material: the playback session of the new plan is open", await read("!!window.__marcam.machining?.state?.session && window.__marcam.machining.state.session !== window.__marcam.sessionWas"), JSON.stringify(o));
    // an output renamed: the same warning on the program under its new name
    sampling = watch(6000);
    await edit("(j) => { j.setups[0].outputs[0].name = 'renamed_finish'; }");
    samples = await sampling;
    await waitFor(planned, "the replan after a rename", 240000 * SLACK);
    const named = await read("window.__marcam.state.result.programs.map((p) => p.name)");
    check("rest material: an output's rename keeps its warning, on the program under the new name, no flicker",
      named.includes("renamed_finish") && (await restText()).length === 1 && flicker(samples) === 0, JSON.stringify({ named, n: samples.length, gone: flicker(samples) }));
    // the NC: no REST text (the warning's words; the program's own name, "Rest material: ...", is in its header)
    const nc = await read("document.getElementById('gcode').value");
    check("rest material: the NC has no REST text", nc.length > 1000 && !/REST:|uncut|nothing cuts here/i.test(nc), JSON.stringify({ len: nc.length }));
    // the condition removed (a 0.5 mm ball reaches the corners): the warning goes, and nothing says updating
    await edit("(j) => { const t = j.tools.find((x) => x.number === 3); t.diameter = 0.5; }");
    await waitFor(planned, "the replan with a 0.5 mm ball", 240000 * SLACK);
    await waitFor(answered, "the answer for the 0.5 mm ball", 120000 * SLACK).catch(() => {});
    await settled();
    const gone = await restText();
    const left = await listed();
    check("rest material: a 0.5 mm ball clears the warning: no REST line, none in the bar, nothing marked updating, the new answer stored",
      gone.length === 0 && !/REST: |updating/.test(left) && (await answered()), JSON.stringify({ gone, left: left.slice(0, 200) }));
    await clean("rest material warning");
  }
  // ---------------------------------------------------------------- the tool list: remove, reorder
  // (Mar, 2026-12-18: "the tool list needs a remove button per tool and drag-and-drop reordering;
  // reordering renumbers the tool index, the operations and NC export follow") in the tree's Tools
  // list: a tool no operation uses removed with its ✕; one an operation uses refused with a line
  // that names the operations; a tool dragged above another by the pointer: the two swap T numbers
  // and the operations that used them follow, in the project and in the tree
  if (want("tool list")) {
    await S("Page.navigate", { url });
    await knobUp();
    await waitFor(() => where("#tree .tree-op .tree-label"), "the operations in the tree", 60000 * SLACK);
    const job = () => read("(() => { const d = JSON.parse(document.getElementById('job').value); return { tools: d.tools.map((t) => [t.number, t.kind]), ops: d.setups.flatMap((s) => s.operations.map((o) => [o.id, o.tool])) }; })()");
    const rows = () => read("[...document.querySelectorAll('#tree .tree-tool')].map((e) => e.dataset.tool + ':' + e.querySelector('.tree-label').textContent.replace(/\\s+/g, ' ').trim())");
    // a tool no operation uses: T3, from the library
    await click("#treeAddTool");
    await waitFor(() => where("dialog[open] #tpList .tp-row"), "the tool dialog", 15000);
    await click("#tpList .tp-row");
    await waitFor(() => read("document.querySelectorAll('#tree .tree-tool').length >= 3"), "the third tool in the tree", 30000);
    const j0 = await job();
    const rows0 = await rows();
    const unused = j0.tools.map((t) => t[0]).find((n) => !j0.ops.some((o) => o[1] === n));
    check("tool list: every tool row has a ✕ Remove button and can be dragged", await read("[...document.querySelectorAll('#tree .tree-tool')].every((e) => e.draggable && !!e.querySelector('button.tool-del'))"), JSON.stringify(rows0));
    // a tool an operation uses: refused, and said why
    const usedN = j0.ops[0][1];
    await click(`#tree .tree-tool[data-tool="${usedN}"] .tool-del`);
    await sleep(500);
    const said = await read("document.getElementById('status').textContent");
    const note = await read("(() => { const e = document.querySelector('#tree .tool-note'); return e ? e.textContent : ''; })()");
    const j1 = await job();
    check("tool list: ✕ on a tool an operation uses is refused, naming the operation, nothing removed", j1.tools.length === j0.tools.length && new RegExp(`T${usedN} is used by.*${j0.ops[0][0]}`).test(note), JSON.stringify({ note, said, j1 }));
    await shot("tool_list_refused");
    // reorder: the first used tool dragged below the last row: the tools take the numbers in the new order
    const order0 = j0.tools.map((t) => t[0]);
    const a = await where(`#tree .tree-tool[data-tool="${order0[0]}"] .tree-label`);
    const lastRow = await read(`(() => { const e = document.querySelector('#tree .tree-tool[data-tool="${order0[order0.length - 1]}"]'); e.scrollIntoView({ block: 'nearest' }); const r = e.getBoundingClientRect(); return [r.left + r.width / 2, r.bottom - 2]; })()`);
    const kindOf = (j, n) => j.tools.find((t) => t[0] === n)?.[1];
    const firstKind = kindOf(j0, order0[0]);
    await S("Input.setInterceptDrags", { enabled: true });
    const seenAt = events.length;
    await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: a[0], y: a[1] });
    await S("Input.dispatchMouseEvent", { type: "mousePressed", x: a[0], y: a[1], button: "left", clickCount: 1 });
    for (let i = 1; i <= 10; i++) await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: a[0] + ((lastRow[0] - a[0]) * i) / 10, y: a[1] + ((lastRow[1] - a[1]) * i) / 10, button: "left", buttons: 1 });
    const got = await waitFor(() => events.slice(seenAt).find((e) => e.method === "Input.dragIntercepted") || null, "the drag started", 5000);
    const data = got.params.data;
    for (const type of ["dragEnter", "dragOver", "drop"]) await S("Input.dispatchDragEvent", { type, x: lastRow[0], y: lastRow[1], data });
    await S("Input.dispatchMouseEvent", { type: "mouseReleased", x: lastRow[0], y: lastRow[1], button: "left", clickCount: 1 });
    await S("Input.setInterceptDrags", { enabled: false });
    await sleep(800);
    const j2 = await job();
    const rows2 = await rows();
    const n = order0.length;
    // (the dragged tool, first, now holds the last number; each other tool one number lower)
    const followed = j0.ops.every(([id, tool]) => j2.ops.find((o) => o[0] === id)?.[1] === (tool === order0[0] ? order0[n - 1] : order0[order0.indexOf(tool) - 1]));
    check("tool list: dragging the first tool to the bottom: it takes the last T number, the others move up, the operations follow", kindOf(j2, order0[n - 1]) === firstKind && followed, JSON.stringify({ j0, j2 }));
    check("tool list: the tree lists them in the new order, numbered T1.. as the project has them", rows2.length === rows0.length && rows2.every((r, i) => r.startsWith(`${order0[i]}:T${order0[i]}`)) && rows2[n - 1] !== rows0[n - 1], JSON.stringify({ rows0, rows2 }));
    await shot("tool_list_reordered");
    // the unused one removed: it goes, the tools above it move down
    const j3a = await job();
    const unused2 = j3a.tools.map((t) => t[0]).find((x) => !j3a.ops.some((o) => o[1] === x));
    await click(`#tree .tree-tool[data-tool="${unused2}"] .tool-del`);
    await sleep(800);
    const j3 = await job();
    check("tool list: ✕ on a tool nothing uses removes it, the numbers have no gap, the operations are as they were", j3.tools.length === j3a.tools.length - 1 && j3.tools.map((t) => t[0]).sort((x, y) => x - y).every((x, i) => x === i + 1) && JSON.stringify(j3.ops) === JSON.stringify(j3a.ops.map(([id, t]) => [id, t > unused2 ? t - 1 : t])), JSON.stringify({ unused, unused2, j3a, j3 }));
    await shot("tool_list_removed");
    await clean("tool list");
  }
  // an operation that does not fit the setup is dropped when the setup is made again (File in inches
  // x25.4, as a type change or a new part's import): the person is told which, and Ctrl+Z brings it back
  if (want("dropped operations are named")) {
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; const s = document.getElementById('example'); s.value = 'plate'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#loadExample");
    await waitFor(() => read("document.getElementById('meshInfo').textContent.includes('dome.stl')"), "the plate", 60000 * SLACK);
    await waitFor(() => read("document.body.dataset.state !== 'busy'"), "the app at rest", 120000).catch(() => {});
    await sleep(2500);
    const ids = () => read("JSON.parse(document.getElementById('job').value).setups.flatMap((s) => s.operations.map((o) => o.id)).join(',')");
    // (a rotary-only operation put in the vise setup, as a project file written by hand may hold)
    const put = await read("(async () => { const M = window.__marcam; const T = M.state.tree; const ty = T.types.find((t) => t.machine_needs.includes('rotary_a')); if (!ty) return 'no such type'; const s0 = T.doc.setups.find((x) => x.id === T.setup); const d0 = (await M.engine('opDefaults', T.doc, { type: ty.kind, setup: T.setup, tool: s0.operations[0].tool, machine: s0.machine }, M.state.mesh)).result; await M.tree.edit((doc) => { const s = doc.setups.find((x) => x.id === T.setup); s.operations.push({ ...d0, id: 'opMisfit' }); return 'a misfit on purpose'; }); return ty.kind; })()");
    await sleep(1500);
    const n0 = await ids();
    await waitFor(() => read("document.body.dataset.state !== 'busy'"), "the app at rest", 120000).catch(() => {});
    await waitFor(() => where("#tree .tree-setup.active [data-act=part]"), "the setup row", 60000 * SLACK);
    await click("#tree .tree-setup.active [data-act=part]");
    await waitFor(() => where("#ptInch"), "the Part pane", 30000);
    // (a plan error of the part 25.4 times bigger may replace the notice after: every text the bar showed is kept)
    await read("(() => { const e = document.getElementById('error'); window.__said = []; new MutationObserver(() => window.__said.push(e.textContent)).observe(e, { childList: true, characterData: true, subtree: true }); return true; })()");
    await click("#ptInch");
    await waitFor(async () => !/opMisfit/.test(await ids()), "the misfit dropped", 120000 * SLACK).catch(() => {});
    await sleep(2500);
    const n1 = await ids();
    const said = await read("JSON.stringify(window.__said)");
    check("dropped operations: the misfit was in the project, and File in inches dropped it", /opMisfit/.test(n0) && !/opMisfit/.test(n1), JSON.stringify({ put, n0, n1 }));
    check("dropped operations: the message names the operation removed", /removed \(they do not fit this setup\).*opMisfit/.test(said), said);
    await key("z", 2);
    await sleep(2500);
    const n2 = await ids();
    check("dropped operations: Ctrl+Z brings it back", /opMisfit/.test(n2), n2);
    await clean("dropped operations");
  }
  // (Mar, 2026-12-21: "Only untouched defaults re-derive") a setup made again (File in inches, a Setup details edit) keeps
  // what was typed, dragged and picked in its operations; the fields never changed follow the new size; File in inches also
  // scales the typed coordinates and part lengths by 25.4
  if (want("a tuned operation survives a re-made setup")) {
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; const s = document.getElementById('example'); s.value = 'plate'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#loadExample");
    await waitFor(() => read("document.querySelectorAll('#tree .tree-op').length >= 4"), "the plate", 60000 * SLACK);
    await waitFor(() => read("document.body.dataset.state !== 'busy'"), "the app at rest", 120000).catch(() => {});
    await sleep(2500);
    // the operations: a raster tuned (picks, stepover, step down, feed, a typed range and floor), a stepped pocket as a pick
    // on a step sets it (top -1.5, depth 3.25) with a typed rectangle, a drill with a typed depth, and an untouched raster
    const tuned = await read(`(async () => {
      const M = window.__marcam, T = M.state.tree;
      const s0 = T.doc.setups.find((x) => x.id === T.setup);
      const op0 = s0.operations.find((o) => o.type === 'raster3d' && o.stepover !== undefined && o.step_down !== undefined && o.feed !== undefined && o.x_range);
      if (!op0) return JSON.stringify({ error: 'no raster operation', ops: s0.operations.map((o) => [o.id, o.type, Object.keys(o).join()]) });
      const model = s0.part[0];
      const faces = (await M.engine('faceRegions', T.doc, JSON.stringify({ model, setup: T.setup }), M.state.mesh)).result.regions;
      const ids = faces.filter((r) => r.shape !== 'plane' || r.area > 1).slice(0, 2).map((r) => r.id);
      if (!ids.length) return JSON.stringify({ error: 'no faces to pick', n: faces.length });
      const def = async (type) => (await M.engine('opDefaults', T.doc, { type, setup: T.setup, machine: null }, M.state.mesh)).result;
      const pocket = await def('pocket'), drill = await def('drill'), raster = await def('raster3d');
      await M.tree.edit((doc) => {
        const ops = doc.setups.find((x) => x.id === T.setup).operations;
        const o = ops.find((x) => x.id === op0.id);
        o.geometry = [{ kind: 'faces', model, ids }];
        o.stepover = 0.123; o.step_down = 0.07; o.feed = 333; o.leave_z = 0.04; o.x_range = [41, 45]; o.floor = -0.5;
        ops.push({ ...pocket, id: 'kpock', rect: [42, 16, 50, 24], top: -1.5, depth: 3.25, stepover: 0.41 });
        ops.push({ ...drill, id: 'kdrill', depth: 6 });
        ops.push({ ...raster, id: 'kfresh', enabled: false });
        return 'tuned';
      });
      return JSON.stringify({ id: op0.id, fresh: Object.keys(raster) });
    })()`).then(JSON.parse);
    check("a tuned operation: operations with picks, typed values and an untouched one to work on", !tuned.error && !!tuned.id, JSON.stringify(tuned));
    if (!tuned.id) throw new Error("no operation to tune");
    await sleep(1500);
    await waitFor(() => read("document.body.dataset.state !== 'busy'"), "the app at rest", 120000).catch(() => {});
    const look = () => read(`(() => { const T = window.__marcam.state.tree; const d = JSON.parse(document.getElementById('job').value); const s = d.setups.find((x) => x.id === T.setup); const m = d.models.find((x) => s.part.includes(x.id) && x.kind === 'mesh'); const f = (id) => s.operations.find((x) => x.id === id) || null; const o = f(${JSON.stringify(tuned.id)}); return JSON.stringify({ r: o && { stepover: o.stepover, step_down: o.step_down, feed: o.feed, leave_z: o.leave_z, x_range: o.x_range, floor: o.floor, ids: (o.geometry || []).flatMap((g) => g.ids || []).length }, p: f('kpock'), d: f('kdrill'), u: f('kfresh'), stock: s.stock, t: m.translate }); })()`).then(JSON.parse);
    const a0 = await look();
    const typed = (a) => a.r && a.r.stepover === 0.123 && a.r.step_down === 0.07 && a.r.feed === 333 && a.r.leave_z === 0.04 && a.r.ids > 0;
    check("a tuned operation: the typed values, the picks and the untouched operation are in the project", typed(a0) && a0.p?.top === -1.5 && a0.d?.depth === 6 && !!a0.u?.x_range, JSON.stringify(a0));
    const inStock = (st, r, i) => r[i] >= st.min[i] - 1e-6 && r[i + 2] <= st.max[i] + 1e-6;
    // a Setup details edit (the stock's margin)
    await waitFor(() => where("#tree .tree-setup.active [data-act=setup]"), "the setup row", 60000 * SLACK);
    await click("#tree .tree-setup.active [data-act=setup]");
    await waitFor(() => read("!!document.getElementById('setupOptions')"), "the setup's details", 30000);
    const edited = await read(`(() => { const e = document.getElementById('sdMxl') || document.getElementById('sdMargin'); if (!e) return 'no margin field'; e.scrollIntoView({ block: 'center' }); e.value = String(+e.value + 3); e.dispatchEvent(new Event('input', { bubbles: true })); e.dispatchEvent(new Event('change', { bubbles: true })); return e.id; })()`);
    await sleep(2500);
    await waitFor(() => read("document.body.dataset.state !== 'busy'"), "the app at rest", 120000).catch(() => {});
    await sleep(1500);
    const a1 = await look();
    check("a Setup details edit (the stock's margin): the stock changed, the typed values and picks stay", /^sd/.test(edited) && JSON.stringify(a1.stock) !== JSON.stringify(a0.stock) && typed(a1), JSON.stringify({ edited, a0: a0.stock, a1: a1.stock, r: a1.r }));
    check("a Setup details edit: the pocket's pick-set top and depth stay (a step: top -1.5, depth 3.25), its typed stepover too", a1.p?.top === -1.5 && a1.p?.depth === 3.25 && a1.p?.stepover === 0.41, JSON.stringify(a1.p));
    check("a Setup details edit: a typed drill depth stays (6 mm, not a share of the block's height)", a1.d?.depth === 6, JSON.stringify(a1.d));
    check("a Setup details edit: the untouched operation's ranges follow the new stock and lie in it", JSON.stringify(a1.u?.x_range) !== JSON.stringify(a0.u?.x_range) ? a1.u.x_range[0] >= a1.stock.min[0] - 1e-6 && a1.u.x_range[1] <= a1.stock.max[0] + 1e-6 : a1.u?.x_range?.[0] >= a1.stock.min[0] - 1e-6, JSON.stringify({ a0: a0.u?.x_range, a1: a1.u?.x_range, stock: a1.stock }));
    // File in inches
    await click("#tree .tree-setup.active [data-act=part]");
    await waitFor(() => where("#ptInch"), "the Part pane", 30000);
    await click("#ptInch");
    await waitFor(async () => JSON.stringify((await look()).stock) !== JSON.stringify(a1.stock), "the stock made bigger", 120000 * SLACK).catch(() => {});
    await sleep(2500);
    await waitFor(() => read("document.body.dataset.state !== 'busy'"), "the app at rest", 120000).catch(() => {});
    const a2 = await look();
    const K = 25.4, near = (x, y, e = 0.01) => Math.abs(x - y) <= e;
    const map = (v, i) => K * (v - a1.t[i]) + a2.t[i];
    check("File in inches: the stepover, step down, feed, leave and the picks stay as typed", JSON.stringify(a2.stock) !== JSON.stringify(a1.stock) && typed(a2) && near(a2.p.stepover, 0.41, 1e-9), JSON.stringify({ r: a2.r, p: a2.p }));
    const w0 = a1.p.rect[2] - a1.p.rect[0], h0 = a1.p.rect[3] - a1.p.rect[1];
    check("File in inches: a typed pocket rectangle is scaled x25.4 on the part and lies on the stock", near(a2.p.rect[2] - a2.p.rect[0], K * w0, 0.02) && near(a2.p.rect[3] - a2.p.rect[1], K * h0, 0.02) && near(a2.p.rect[0], map(a1.p.rect[0], 0), 0.02) && near(a2.p.rect[1], map(a1.p.rect[1], 1), 0.02) && inStock(a2.stock, a2.p.rect, 0) && inStock(a2.stock, a2.p.rect, 1), JSON.stringify({ was: a1.p.rect, now: a2.p.rect, t0: a1.t, t1: a2.t, stock: a2.stock }));
    check("File in inches: typed depths and levels scale (pocket depth, top; drill depth), the stepover not", near(a2.p.depth, K * 3.25, 0.01) && near(a2.p.top, map(-1.5, 2), 0.02) && near(a2.d.depth, K * 6, 0.01), JSON.stringify({ p: a2.p, d: a2.d, t0: a1.t, t1: a2.t }));
    check("File in inches: a typed range and floor on the tuned operation scale with the part, on the part's stock", a2.r.x_range && near(a2.r.x_range[0], map(a1.r.x_range[0], 0), 0.02) && near(a2.r.x_range[1], map(a1.r.x_range[1], 0), 0.02) && near(a2.r.x_range[1] - a2.r.x_range[0], K * (a1.r.x_range[1] - a1.r.x_range[0]), 0.02) && near(a2.r.floor, map(a1.r.floor, 2), 0.02), JSON.stringify({ was: a1.r, now: a2.r }));
    check("File in inches: an untouched default operation's ranges follow the new size and lie within the stock", !!a2.u?.x_range && JSON.stringify(a2.u.x_range) !== JSON.stringify(a1.u.x_range) && a2.u.x_range[0] >= a2.stock.min[0] - 1e-6 && a2.u.x_range[1] <= a2.stock.max[0] + 1e-6 && (!a2.u.y_range || (a2.u.y_range[0] >= a2.stock.min[1] - 1e-6 && a2.u.y_range[1] <= a2.stock.max[1] + 1e-6)), JSON.stringify({ was: a1.u?.x_range, now: a2.u?.x_range, y: a2.u?.y_range, stock: a2.stock }));
    // Undo: the inches first, then the margin edit; the values as typed all the way back
    const undo = async () => {
      await read("(() => { document.activeElement?.blur(); return true; })()");
      await key("z", 2);
      await sleep(3000);
      await waitFor(() => read("document.body.dataset.state !== 'busy'"), "the app at rest", 120000).catch(() => {});
    };
    await undo();
    const a3 = await look();
    await undo();
    const a4 = await look();
    check("Ctrl+Z brings the inches back, then the margin: the stock as it was, the values still as typed", JSON.stringify(a3.stock) === JSON.stringify(a1.stock) && JSON.stringify(a4.stock) === JSON.stringify(a0.stock) && typed(a3) && typed(a4) && a4.p?.top === -1.5 && a4.d?.depth === 6, JSON.stringify({ a3: a3.stock, a4: a4.stock }));
    await clean("a tuned operation survives a re-made setup");
  }
  // (Mar, 2026-12-21) a pocket picked on a real step keeps its picks through File in inches, its top and depth mapped to the
  // scaled part (a pick's values are not "defaults" to re-derive, nor to scale blindly)
  if (want("a picked pocket through File in inches")) {
    const { addPocket, pickAt } = await pocketEye(stl(stepPart));
    await addPocket();
    const a = await pickAt("step_pocket_inches", [[-6, 4, -6.5], [6, 4, -7.5], [0, 5, -7], [-6, -4, -6.5]]);
    check("a pocket over a step, clicked on its floor: picked whole", /Pocket 24\.00 x 20\.00, 8\.00 deep, rim over a step/.test(a.label), JSON.stringify({ label: a.label }));
    const look = () => read(`(() => { const T = window.__marcam.state.tree; const d = JSON.parse(document.getElementById('job').value); const s = d.setups.find((x) => x.id === T.setup); const m = d.models.find((x) => s.part.includes(x.id) && x.kind === 'mesh'); const o = s.operations.find((x) => x.type === 'pocket'); return JSON.stringify({ picks: (o?.picks || []).length, top: o?.top, depth: o?.depth, t: m?.translate || [0, 0, 0], stock: s.stock }); })()`).then(JSON.parse);
    await settled();
    const b0 = await look();
    check("the pick set its top and depth", b0.picks > 0 && Math.abs(b0.depth - 8) < 0.01, JSON.stringify(b0));
    await click("#tree .tree-setup.active [data-act=part]");
    await waitFor(() => where("#ptInch"), "the Part pane", 30000);
    await click("#ptInch");
    // (what is read is the project, which holds the scaled part, stock, picks and depth as soon as the setup is re-made: not the
    // plan after it, which on a part 25.4 times bigger runs about 10 minutes on chug, and the next section loads a page anyway; an error that plan would raise is not looked for here)
    const K = 25.4;
    await waitFor(async () => { const b = await look(); return JSON.stringify(b.stock) !== JSON.stringify(b0.stock) && b.picks === b0.picks && Math.abs(b.depth - 8 * K) < 0.2; }, "the setup re-made in inches", 120000 * SLACK).catch(() => {});
    await sleep(1500);
    const b1 = await look();
    const want1 = K * (b0.top - b0.t[2]) + b1.t[2];
    check("File in inches: the pocket keeps its picks, its depth is 8 x 25.4 and its top where the step is on the scaled part", b1.picks === b0.picks && Math.abs(b1.depth - 8 * K) < 0.2 && Math.abs(b1.top - want1) < 0.2, JSON.stringify({ b0, b1, want1 }));
    await clean("a picked pocket through File in inches");
  }
  // (Mar, 2026-12-21) coordinates typed for a block mean nothing on a bar: the operation that fits both is put in error, Undo or typing
  // them again clears it
  if (want("a re-made setup: typed block coordinates across vise and rotary")) {
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; const s = document.getElementById('example'); s.value = 'plate'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#loadExample");
    await waitFor(() => read("document.querySelectorAll('#tree .tree-op').length >= 4"), "the plate", 60000 * SLACK);
    await settled();
    await read(`(async () => {
      const M = window.__marcam, T = M.state.tree;
      const eng = (await M.engine('opDefaults', T.doc, { type: 'engrave', setup: T.setup, machine: null }, M.state.mesh)).result;
      await M.tree.edit((doc) => { doc.setups.find((x) => x.id === T.setup).operations.push({ ...eng, id: 'keng', text_at: [12, 7] }); return 'engrave typed'; });
      return true;
    })()`);
    await settled();
    const eng = () => read(`(() => { const d = JSON.parse(document.getElementById('job').value); const s = d.setups.find((x) => x.id === window.__marcam.state.tree.setup); const o = s.operations.find((x) => x.id === 'keng'); return JSON.stringify({ kind: s.kind || null, o: o ? { error: o.error || null, text_at: o.text_at } : null, n: s.operations.length }); })()`).then(JSON.parse);
    const switchTo = async () => {
      if (!(await where("#treeDetails [data-setkind=rotary]"))) {
        await click("#tree .tree-setup.active [data-act=setup]");
        await settled();
      }
      await click("#treeDetails [data-setkind=rotary]");
      await settled();
    };
    const e0 = await eng();
    check("an engraving with typed block coordinates is in the vise setup", !!e0.o && !e0.o.error && e0.kind !== "rotary", JSON.stringify(e0));
    await switchTo();
    const e1 = await eng();
    check("made a 4th-axis setup: the engraving is kept, put in error (its coordinates were typed for a block)", e1.kind === "rotary" && !!e1.o && /typed for the other kind of setup/.test(e1.o.error || ""), JSON.stringify(e1));
    await read("(() => { document.activeElement?.blur(); return true; })()");
    await key("z", 2);
    await sleep(3000);
    await settled();
    const e2 = await eng();
    check("Ctrl+Z: the vise setup again, the engraving without the error", e2.kind !== "rotary" && !!e2.o && !e2.o.error, JSON.stringify(e2));
    // (Ctrl+Shift+Z: the change again, in error as it was)
    await read("(() => { document.activeElement?.blur(); return true; })()");
    await key("z", 10);
    await sleep(3000);
    await settled();
    check("Ctrl+Shift+Z: the 4th-axis setup again, the engraving in error", /typed for the other kind/.test((await eng()).o?.error || ""), JSON.stringify(await eng()));
    // (the engraving selected, as a click on its row does: the tree draws no rows while it shows a setup's details)
    await read("(async () => { const T = window.__marcam.state.tree; T.selected = 'keng'; T.focus = null; await window.__marcam.tree.refresh?.(); return true; })()");
    await waitFor(() => where("#opForm [name=text_at]"), "the engraving's form", 30000);
    await typeInto("#opForm [name=text_at]", "3 4");
    await settled();
    const e3 = await eng();
    check("typing its position again clears the error", !!e3.o && !e3.o.error && JSON.stringify(e3.o.text_at) === "[3,4]", JSON.stringify(e3));
    await clean("a re-made setup: typed block coordinates across vise and rotary");
  }
  // a part imported into a project with two setups: what the setup that is not shown loses is named too
  if (want("dropped operations are named in other setups")) {
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; const s = document.getElementById('example'); s.value = 'plate'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#loadExample");
    await waitFor(() => read("document.getElementById('meshInfo').textContent.includes('dome.stl')"), "the plate", 60000 * SLACK);
    await waitFor(() => read("document.body.dataset.state !== 'busy'"), "the app at rest", 120000).catch(() => {});
    await sleep(2500);
    const ids = () => read("JSON.parse(document.getElementById('job').value).setups.map((s) => s.id + ':' + s.operations.map((o) => o.id).join('+')).join(' ')");
    // (a second setup, not the shown one, holding a rotary-only operation a vise cannot take)
    const put = await read("(async () => { const M = window.__marcam; const T = M.state.tree; const ty = T.types.find((t) => t.machine_needs.includes('rotary_a')); if (!ty) return 'no such type'; const s0 = T.doc.setups.find((x) => x.id === T.setup); const d0 = (await M.engine('opDefaults', T.doc, { type: ty.kind, setup: T.setup, tool: s0.operations[0].tool, machine: s0.machine }, M.state.mesh)).result; await M.tree.edit((doc) => { const s = doc.setups.find((x) => x.id === T.setup); const b = structuredClone(s); b.id = 'setupB'; b.name = 'Other side'; b.operations = [{ ...d0, id: 'opMisfitB' }]; b.outputs = []; doc.setups.push(b); return 'a second setup on purpose'; }); return ty.kind; })()");
    await sleep(1500);
    const n0 = await ids();
    await read("(() => { const e = document.getElementById('error'); window.__said = []; new MutationObserver(() => window.__said.push(e.textContent)).observe(e, { childList: true, characterData: true, subtree: true }); return true; })()");
    const doc = await S("DOM.getDocument");
    const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#importStlFile" });
    await S("DOM.setFileInputFiles", { files: [join(root, "examples", "knob", "knob.stl")], nodeId });
    await waitFor(() => read("document.getElementById('meshInfo').textContent.includes('knob')"), "the knob imported", 120000 * SLACK).catch(() => {});
    await settled();
    const n1 = await ids();
    const said = await read("JSON.stringify(window.__said)");
    check("dropped operations in another setup: the misfit was in setup B, and the import dropped it", /setupB:opMisfitB/.test(n0) && !/opMisfitB/.test(n1), JSON.stringify({ put, n0, n1 }));
    check("dropped operations in another setup: the message names it and its setup", /removed \(they do not fit this setup\).*Other side: opMisfitB/.test(said), said);
    // (the import is one step of Undo: the part and setup B's operation come back. The notice is gone once the plan the undo starts
    // has finished (a plan clears the bar when it starts), so the bar is read after that plan settles, and then clean() is read on it.
    // The focus is taken off the page's fields first, as a person clicking the view would: Ctrl+Z in a field is the field's own undo)
    await read("(() => { document.activeElement?.blur?.(); return true; })()");
    await key("z", 2);
    await waitFor(() => read("/opMisfitB/.test(document.getElementById('job').value)"), "the import undone", 60000 * SLACK).catch(() => {});
    await settled();
    const n2 = await ids();
    const left = await read("document.getElementById('error').textContent.trim()");
    check("dropped operations in another setup: Ctrl+Z takes the import back, setup B's operation with it", /setupB:opMisfitB/.test(n2), n2);
    check("dropped operations in another setup: and the bar is empty again after the plan that follows", !left, left);
    await clean("dropped operations in another setup");
  }
  // ---------------------------------------------------------------- the engine after a panic
  // (the review of 2026-12-24, A5) a panic in the engine ends the call as a WebAssembly trap; the
  // worker went on calling the same instance, its memory as the panic left it, and the error said
  // "unreachable". Now the error names the panic and where it was raised, and the worker is started
  // again: the next plan is a new engine's. The panic is forced (window.__marcam.callPanic).
  if (want("the engine after a panic")) {
    await S("Page.navigate", { url });
    await knobUp();
    await settled();
    const said = () => read("JSON.stringify({ error: document.getElementById('error').classList.contains('hidden') ? '' : document.getElementById('error').textContent.trim(), status: document.getElementById('status').textContent.trim(), stale: !!window.__marcam.state.stale, programs: (window.__marcam.state.result?.programs || []).length, traps: window.__marcam.traps || [], gcode: (window.__marcam.state.result?.programs || []).map((p) => { let h = 0; for (let i = 0; i < p.gcode.length; i++) h = (Math.imul(h, 31) + p.gcode.charCodeAt(i)) | 0; return p.gcode.length + ':' + h; }).join('|') })").then(JSON.parse);
    // (an edit that plans again: the first operation's first feed, 7 mm/min more each time)
    const edit = () => read("(() => { window.__marcam.tree.edit((doc) => { const op = doc.setups[0].operations[0]; const k = Object.keys(op).find((k) => /feed/.test(k) && typeof op[k] === 'number'); op[k] += 7; return 'Feed changed.'; }); return true; })()");
    const a = await said();
    check("the engine after a panic: the example planned first, nothing in the bar", a.programs > 0 && !a.error && !a.traps.length, JSON.stringify({ ...a, gcode: undefined }));
    await read("(() => { window.__marcam.callPanic.planAndPost = 'forced by usereye'; return true; })()");
    await edit();
    await waitFor(() => read("(window.__marcam.traps || []).length > 0 && !document.getElementById('error').classList.contains('hidden')"), "the plan that panics", 120000 * SLACK).catch(() => {});
    await settled();
    const b = await said();
    await shot("panic_said");
    check("the engine after a panic: the plan fails, and the bar names the panic and where it was raised (file:line:column)", /engine panic: forced by usereye at \S*lib\.rs:\d+:\d+/.test(b.error) && b.status === "Failed", JSON.stringify({ error: b.error, status: b.status }));
    check("the engine after a panic: the planning worker was ended and started again, once", b.traps.length === 1 && /^main: planAndPost: engine panic: forced by usereye/.test(b.traps[0]), JSON.stringify(b.traps));
    check("the engine after a panic: the last good results stay, marked out of date", b.programs === a.programs && b.stale && b.gcode === a.gcode, JSON.stringify({ programs: b.programs, stale: b.stale }));
    // the next plan, on the new engine
    await edit();
    await waitFor(() => read("document.getElementById('error').classList.contains('hidden') && !window.__marcam.state.stale && document.body.dataset.state !== 'busy'"), "the next plan", 120000 * SLACK).catch(() => {});
    await settled();
    const c = await said();
    check("the engine after a panic: the next plan succeeds: new G-code with the feed as edited, the bar empty, no other panic", !c.error && !c.stale && c.programs === a.programs && c.gcode !== a.gcode && c.status !== "Failed" && c.traps.length === 1, JSON.stringify({ ...c, gcode: c.gcode === a.gcode ? "as before" : "new" }));
    // a call waiting behind the one that panics is asked again of the new worker, and answered
    const q = await read("(async () => { const M = window.__marcam; M.callPanic.version = 'forced behind'; const first = M.engine('version').then(() => 'answered', (e) => e.message); const second = M.engine('profileList').then((r) => (r.result && !r.result.error ? 'answered' : 'error'), (e) => e.message); return JSON.stringify([await first, await second, M.traps.length]); })()").then(JSON.parse);
    check("the engine after a panic: a call waiting behind the one that panicked is answered by the new worker", /^engine panic: forced behind at /.test(q[0]) && q[1] === "answered" && q[2] === 2, JSON.stringify(q));
    // the simulating worker's engine: the same, and it answers again
    const r = await read("(async () => { const M = window.__marcam; M.callPanic.simClose = 'forced in the simulation'; const first = await M.engine('simClose').then(() => 'answered', (e) => e.message); const second = await M.engine('simClose').then(() => 'answered', (e) => e.message); return JSON.stringify([first, second, M.traps.length, M.traps[2] || '']); })()").then(JSON.parse);
    check("the engine after a panic: the simulating worker too: its call names the panic, the next is answered", /^engine panic: forced in the simulation at /.test(r[0]) && r[1] === "answered" && r[2] === 3 && /^sim: simClose/.test(r[3]), JSON.stringify(r));
    await settled();
    await clean("the engine after a panic");
  }
  // ---------------------------------------------------------------- an engine worker not started
  // (looking for what hung full-54's stress 4/4 on Windows) a worker started again long after the page (the one an
  // edit is checked on while a plan runs is ended after 15 s idle) whose script or engine could not be fetched, the
  // server away for a moment: its call was never answered, nor any later one. The failure is made: the next workers
  // get a script that is not there, or one that says its engine did not load.
  if (want("an engine worker that cannot be started")) {
    await S("Page.navigate", { url });
    await knobUp();
    await settled();
    await read(`(() => { const W = window.Worker; window.__bad = []; window.__starts = 0;
      window.Worker = class extends W { constructor(u, o) {
        const engine = /\\/worker\\.js/.test(String(u)), bad = engine ? window.__bad.shift() : null;
        if (engine) window.__starts++;
        super(bad === 'gone' ? new URL('./not_there.js', location.href) : bad === 'unloaded' ? URL.createObjectURL(new Blob(["onmessage = (e) => postMessage({ id: e.data.id, ok: false, error: 'no engine file', unloaded: true });"], { type: 'text/javascript' })) : u, o); } };
      // (a plan asked of the planner, and at once a project check, which then goes to the edit worker)
      window.__ask = async (bad) => { const M = window.__marcam, d = JSON.parse(document.getElementById('job').value), a = M.planArgs(); window.__bad = bad; window.__starts = 0; const t0 = performance.now();
        const plan = M.engine('planAndPost', d, a.machine, M.state.mesh, { max_points: 1000, libraries: a.libraries, setup: M.state.tree?.setup, cache: false }).then(() => 'answered', (e) => e.message);
        const one = M.engine('checkProject', d), where = M.inFlight().map((c) => c.worker + ':' + c.cmd).join();
        const said = (p) => Promise.race([p.then(() => 'answered', (e) => e.message), new Promise((k) => setTimeout(() => k('NEVER ANSWERED'), 20000))]);
        const check = await said(one);
        return JSON.stringify({ check, plan: await plan, where, starts: window.__starts, ms: Math.round(performance.now() - t0), left: M.inFlight().filter((c) => c.worker === 'edit').length }); };
      return true; })()`);
    const ask = async (bad) => {
      // (the edit worker of before ended, idle)
      await sleep(16500);
      return JSON.parse(await read(`window.__ask(${JSON.stringify(bad)})`));
    };
    const one = await ask(["gone"]);
    check("an engine worker that cannot be started: its script lost once, it is started again and the check answered", /edit:checkProject/.test(one.where) && one.check === "answered" && one.plan === "answered" && one.starts === 2 && one.left === 0, JSON.stringify(one));
    const two = await ask(["unloaded", "gone"]);
    check("an engine worker that cannot be started: its engine lost, then its script, the same", two.check === "answered" && two.starts === 3 && two.left === 0, JSON.stringify(two));
    const none = await ask(["gone", "gone", "gone"]);
    check("an engine worker that cannot be started: three times, the check fails and says why", /^the engine could not be started/.test(none.check) && none.plan === "answered" && none.starts === 3 && none.left === 0, JSON.stringify(none));
    // (the tree read again while a plan runs, its check failing late, and once more after the plan: that one stays)
    await sleep(16500);
    const tree = JSON.parse(await read(`(async () => { const M = window.__marcam, d = JSON.parse(document.getElementById('job').value), a = M.planArgs(); window.__bad = ['gone', 'gone', 'gone'];
      const plan = M.engine('planAndPost', d, a.machine, M.state.mesh, { max_points: 1000, libraries: a.libraries, setup: M.state.tree?.setup, cache: false });
      let late = true; const first = M.tree.refresh().then(() => (late = false)); await new Promise((k) => setTimeout(k, 50));
      const where = M.inFlight().map((c) => c.worker + ':' + c.cmd).join();
      await plan; await M.tree.refresh(); const drawn = document.querySelectorAll('#tree .tree-op').length, cameLast = late;
      await first; return JSON.stringify({ where, cameLast, drawn, after: document.querySelectorAll('#tree .tree-op').length, error: document.querySelector('#tree .error')?.textContent || '', left: window.__bad.length }); })()`));
    check("an engine worker that cannot be started: a tree check that fails late leaves the tree drawn since", /edit:checkProject/.test(tree.where) && tree.drawn > 0 && tree.after === tree.drawn && !tree.error && tree.left === 0, JSON.stringify(tree));
    const next = await ask([]);
    check("an engine worker that cannot be started: the next check, the server back, is answered", next.check === "answered" && next.starts === 1, JSON.stringify(next));
  }
  // ---------------------------------------------------------------- names with markup
  // (the review of 2026-12-24, A6) a project is a file, and its names are whatever the file says:
  // an output's name went into the result tabs, the playback's legend and the folded boxes' keys as
  // markup, a setup's into the setup form's lists. They are text there now. The fixture's names
  // hold an <img> whose onerror would set window.__markup, a <b>, and a quote that would end an
  // attribute; its second setup has plain names, whose markup on the page is as it always was.
  if (want("names with markup")) {
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    {
      const doc = await S("DOM.getDocument");
      const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
      await S("DOM.setFileInputFiles", { files: [join(root, "tests", "fixtures", "markup_names.marcam.toml")], nodeId });
    }
    const OUT = 'nm<img src=x onerror="window.__markup=1"><b>out</b>&amp;" data-markup="1';
    const SETUP = 'Vise <img src=x onerror="window.__markup=1"><b>setup</b> & "one"';
    await waitFor(() => read(`window.__marcam.project?.state?.fileName === 'markup_names.marcam.toml' && (window.__marcam.state.result?.programs || []).some((p) => p.name === ${JSON.stringify(OUT)}) && document.body.dataset.state !== 'busy'`), "the fixture planned", 180000 * SLACK).catch(() => {});
    await settled();
    // nothing on the whole page was made of a name: no element, no attribute, nothing run
    const made = () => read("JSON.stringify({ ran: window.__markup ?? null, imgs: document.querySelectorAll('img[src=\"x\"]').length, attrs: document.querySelectorAll('[data-markup]').length, bolds: [...document.querySelectorAll('b')].filter((b) => /^(names|tool|setup|op|out|title)$/.test(b.textContent)).length })").then(JSON.parse);
    const none = (m) => m.ran === null && !m.imgs && !m.attrs && !m.bolds;
    const tab = await read("(() => { const b = document.querySelector('#tabs button'); return b ? { text: b.firstChild?.nodeValue ?? null, kids: b.children.length, badge: b.lastElementChild?.outerHTML ?? '' } : null; })()");
    check("names with markup: the output's tab shows its name as the text it is, then its badge", !!tab && tab.text === OUT && tab.kids === 1 && /^<span class="badge (ok|bad)">(OK|\d+ issues?)<\/span>$/.test(tab.badge), JSON.stringify(tab));
    const m1 = await made();
    check("names with markup: the project opened and planned: no element or attribute made of a name, nothing in one ran", none(m1), JSON.stringify(m1));
    // the folded boxes of the warnings bar: their keys hold the output's name
    await openIssues();
    const folds = await read(`JSON.stringify([...document.querySelectorAll('#issuesList details[data-fold]')].map((d) => ({ key: d.dataset.fold, attrs: d.getAttributeNames().sort().join(' ') })))`).then(JSON.parse);
    check("names with markup: a folded box of the bar is keyed by the name, whole, and has no attribute of the name's making", folds.length > 0 && folds.every((f) => f.key.startsWith(`${OUT}|`) && /^(class data-fold id( open)?)$/.test(f.attrs)), JSON.stringify(folds));
    // the playback's legend
    await waitFor(() => read("!document.getElementById('vtPlay').disabled"), "the play button enabled", 120000 * SLACK).catch(() => {});
    if (!(await where("#simPlay"))) await click("#vtPlay").catch(() => {});
    await waitFor(() => read("document.querySelectorAll('#opLegend .oprow input[type=color]').length > 0"), "the playback's legend", 120000 * SLACK).catch(() => {});
    await sleep(500);
    if (/Pause/.test(await read("document.getElementById('simPlay')?.textContent ?? ''"))) await click("#simPlay").catch(() => {});
    await settled();
    const legend = await read("JSON.stringify([...document.querySelectorAll('#opLegend label.oprow')].map((r) => ({ text: r.querySelector('span')?.textContent ?? null, label: r.querySelector('input')?.getAttribute('aria-label') ?? null, kids: r.children.length, inner: r.querySelectorAll('*').length })))").then(JSON.parse);
    await shot("markup_names");
    check("names with markup: the playback's legend names the output as text, in its line and in its colour's label", legend.length === 1 && legend[0].text === `${OUT}: pocket (op1)` && legend[0].label === `Colour for ${OUT} pocket` && legend[0].kids === 2 && legend[0].inner === 2, JSON.stringify(legend));
    const m2 = await made();
    check("names with markup: with the bar unfolded and the playback open: still nothing made of a name", none(m2), JSON.stringify(m2));
    // the plain setup: the same markup as ever, to the character
    await click(".tree-setup[data-setup='vise2'] .tree-label");
    await waitFor(() => read("(window.__marcam.state.result?.programs || []).some((p) => p.name === 'plain') && document.body.dataset.state !== 'busy'"), "the plain setup planned", 180000 * SLACK).catch(() => {});
    await settled();
    const plainTab = await read("document.querySelector('#tabs button')?.innerHTML ?? ''");
    check("names with markup: a plain name's tab is marked up as it was: the name, then its badge's span", /^plain<span class="badge (ok|bad)">(OK|\d+ issues?)<\/span>$/.test(plainTab), plainTab);
    await waitFor(() => read("[...document.querySelectorAll('#opLegend label.oprow span')].some((e) => /^plain: /.test(e.textContent))"), "the plain setup's legend", 120000 * SLACK).catch(() => {});
    const plainRow = await read("document.querySelector('#opLegend label.oprow')?.innerHTML ?? ''");
    check("names with markup: a plain name's legend line is marked up as it was: the colour, a space, the line", /^<input type="color" value="#[0-9a-f]{6}" data-tag="\d+" aria-label="Colour for plain pocket"> <span>plain: pocket \(op2\)<\/span>$/.test(plainRow), plainRow);
    // the setup's form: the setups it can carry from, by name
    await read("(() => { window.__marcam.project.editSetup('vise2'); return true; })()");
    await waitFor(() => read("document.getElementById('setupDialog').open && document.getElementById('sdCarryFrom').options.length > 0"), "the setup's form", 60000 * SLACK).catch(() => {});
    const form = await read("JSON.stringify({ carry: [...document.getElementById('sdCarryFrom').options].map((o) => [o.value, o.textContent, o.children.length]), carryHtml: document.getElementById('sdCarryFrom').innerHTML.length, machines: document.getElementById('sdMachine').options.length, machine: document.getElementById('sdMachine').value, machineHtml: document.getElementById('sdMachine').options[0]?.outerHTML ?? '', materials: document.querySelectorAll('#sdMaterials option').length, material0: document.querySelector('#sdMaterials option')?.outerHTML ?? '', known: (window.__marcam.state.registry?.materials || []).length })").then(JSON.parse);
    check("names with markup: the setup form lists the setup to carry from by its name, as text", form.carry.length === 1 && form.carry[0][0] === "vise1" && form.carry[0][1] === SETUP && form.carry[0][2] === 0, JSON.stringify(form.carry));
    check("names with markup: its machines and materials are listed as they were (an option each, value and name)", form.machines > 1 && form.machine === "makera-carvera-4axis" && /^<option value="[^"<>]+">[^<>]+<\/option>$/.test(form.machineHtml) && form.materials === form.known && form.known > 0 && /^<option value="[^"<>]+"><\/option>$/.test(form.material0), JSON.stringify({ ...form, carry: undefined }));
    const m3 = await made();
    check("names with markup: with the setup's form open: still nothing made of a name", none(m3), JSON.stringify(m3));
    await click("#sdCancel").catch(() => {});
    await waitFor(() => read("!document.getElementById('setupDialog').open"), "the form closed", 20000).catch(() => {});
    await settled();
  }
  // ---------------------------------------------------------------- no other server
  // (the review of 2026-12-24, A9) three.js came from cdn.jsdelivr.net: with no way out to it the
  // page had no 3D view. It is in the checkout now (web/vendor/three-0.160.0/). The page loaded
  // with the CDNs blocked and nothing kept from before: the 3D view is up, and every request the
  // page made went to its own server.
  if (want("the app with every other server blocked")) {
    await S("Network.enable");
    await S("Network.setCacheDisabled", { cacheDisabled: true });
    await S("Network.setBlockedURLs", { urls: ["*://cdn.jsdelivr.net/*", "*://*.jsdelivr.net/*", "*://unpkg.com/*", "*://cdnjs.cloudflare.com/*", "*://esm.sh/*", "*://*.skypack.dev/*"] });
    const from = events.length;
    try {
      await S("Page.navigate", { url });
      await knobUp();
      await settled();
      const view = await read("(() => { const v = window.__marcam.state.three; return JSON.stringify({ up: !!v && !v.failed && !!v.renderer && !!v.controls, revision: v?.THREE?.REVISION ?? null, note: document.getElementById('viewNote').textContent, canvas: !!document.querySelector('#view3d canvas'), programs: (window.__marcam.state.result?.programs || []).length }); })()").then(JSON.parse);
      check("no other server: the 3D view is up with three.js r160, and the example planned", view.up && view.revision === "160" && view.canvas && !/unavailable/i.test(view.note) && view.programs > 0, JSON.stringify(view));
      // (the handles' controls, loaded when a handle is first shown: asked for here as the page asks)
      const addon = await read("import('three/addons/controls/TransformControls.js').then((m) => typeof m.TransformControls, (e) => String(e))");
      check("no other server: the handles' controls load too", addon === "function", addon);
      const asked = events.slice(from).filter((e) => e.method === "Network.requestWillBeSent").map((e) => e.params.request.url);
      const origin = new URL(url).origin;
      const other = [...new Set(asked.filter((u) => !u.startsWith(`${origin}/`) && !/^(data|blob|about):/.test(u)))];
      const three = asked.filter((u) => /\/web\/vendor\/three-0\.160\.0\//.test(u)).map((u) => u.split("/vendor/")[1]);
      check("no other server: three.js and its controls came from this server's web/vendor/", ["three-0.160.0/build/three.module.js", "three-0.160.0/examples/jsm/controls/OrbitControls.js", "three-0.160.0/examples/jsm/controls/TransformControls.js"].every((f) => three.includes(f)), JSON.stringify(three));
      check("no other server: every request of the page went to its own server", asked.length > 20 && !other.length, JSON.stringify({ requests: asked.length, other: other.slice(0, 10) }));
      await clean("no other server");
    } finally {
      await S("Network.setBlockedURLs", { urls: [] }).catch(() => {});
      await S("Network.setCacheDisabled", { cacheDisabled: false }).catch(() => {});
      await S("Network.disable").catch(() => {});
    }
  }
  // ---------------------------------------------------------------- the app starts blank
  // (Mar, 2027-01-01: "marcam should startup with a blank project") a fresh load, as a person has it: an
  // empty project, as File > New gives, nothing planned and nothing said; a reload with an example
  // open comes back blank too; from there a part by File > Import part, its setup made, and an operation
  // added and planned
  if (want("the app starts with a blank project")) {
    const from = events.length;
    await S("Page.navigate", { url });
    await appUp();
    await settled();
    const said = (since) => events.slice(since).filter((e) => e.method === "Runtime.exceptionThrown" || (e.method === "Runtime.consoleAPICalled" && e.params.type === "error")).map((e) => e.params.exceptionDetails?.exception?.description || (e.params.args || []).map((a) => a.value ?? a.description).join(" "));
    // (what is on the screen: the tree, the empty state, the bar; and the view's part)
    const shown = async () => ({
      ...JSON.parse(await read(`(() => { const vis = ${VISIBLE}; const t = (e) => (e && vis(e) ? e.textContent.replace(/\\s+/g, " ").trim() : ""); const q = (s) => document.querySelector(s); return JSON.stringify({
        title: document.title, name: t(q("#projectName")), unsaved: !!t(q("#projectDirty")), tree: t(q("#tree")), empty: t(q("#emptyState")),
        setups: document.querySelectorAll("#tree .tree-setup").length, ops: document.querySelectorAll("#tree .tree-op").length, files: document.querySelectorAll("#tabs button").length,
        issues: t(q("#issues")), error: t(q("#error")), download: q("#download").disabled }); })()`)),
      part: await partDrawn(),
    });
    const blank = (s) => s.title === "untitled - marcam" && s.name === "untitled" && !s.unsaved && /^No setups yet/.test(s.empty) && /No setups yet/.test(s.tree) && !s.setups && !s.ops && !s.files && !s.issues && !s.error && s.download && !s.part;
    const status = () => read("document.getElementById('status').textContent");
    const s0 = await shown(), st0 = await status(), e0 = said(from);
    await shot("start_blank");
    check("a fresh load: a blank project (untitled, no setup, no operation, no part in the view), nothing unsaved, no error or warning", blank(s0), JSON.stringify(s0));
    check("a fresh load: at rest, Ready, nothing planned, nothing in the console", st0 === "Ready" && !e0.length, JSON.stringify({ st0, e0 }));
    // File > New from there: nothing on the screen changes
    await click("#menuFile > summary");
    await sleep(200);
    await click("#projectNew");
    await settled();
    const s1 = await shown();
    check("a fresh load shows what File > New gives", JSON.stringify(s1) === JSON.stringify(s0), JSON.stringify({ s0, s1 }));
    // an example is still a click away, and a reload with it open is blank again
    await click("#loadExample");
    await waitFor(() => read("document.querySelectorAll('#tree .tree-op').length === 3 && document.querySelectorAll('#tabs button').length === 2 && document.body.dataset.state !== 'busy'"), "the knob example planned", 120000 * SLACK).catch(() => {});
    const ex = await shown();
    check("the Example list's Load opens the knob, planned", ex.ops === 3 && ex.files === 2 && !ex.error, JSON.stringify(ex));
    await S("Page.navigate", { url });
    await appUp();
    await settled();
    const s2 = await shown();
    check("loaded again with an example open: blank again", JSON.stringify(s2) === JSON.stringify(s0), JSON.stringify(s2));
    // File > Import part, through the file chooser
    const at = events.length;
    const chooser = waitFor(() => events.slice(at).find((x) => x.method === "Page.fileChooserOpened"), "the file chooser", 20000);
    await click("#menuFile > summary");
    await sleep(200);
    await click("#menuImport");
    await S("DOM.setFileInputFiles", { files: [join(root, "examples", "knob", "knob.stl")], backendNodeId: (await chooser).params.backendNodeId });
    await waitFor(() => where("#tree .tree-setup.active [data-act=part]", "knob"), "the part in the tree", 60000 * SLACK).catch(() => {});
    await settled();
    const s3 = await shown();
    await shot("start_part_imported");
    check("File > Import part on the blank start: a setup made with the part, drawn in the view, no operation, no error", s3.setups === 1 && !s3.ops && !s3.error && /knob/.test(s3.tree) && !!s3.part && s3.part.w > 50 && s3.unsaved, JSON.stringify(s3));
    await clean("a part imported on the blank start");
    // an operation added there, one that cuts a mesh part: planned
    await read("(() => { const e = document.getElementById('treeAddType'); e.value = 'rotary_rough'; e.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#treeAdd");
    await waitFor(() => read("document.querySelectorAll('#tree .tree-op').length === 1 && document.querySelectorAll('#tabs button').length === 1 && document.body.dataset.state !== 'busy'"), "the operation planned", 180000 * SLACK).catch(() => {});
    await settled();
    const s4 = await shown();
    await shot("start_operation_planned");
    check("an operation added to it: planned, its file there to download, no error", s4.ops === 1 && s4.files === 1 && !s4.download && !s4.error, JSON.stringify({ s4, status: await status() }));
    check("from the blank start on: nothing in the console", !said(at).length, JSON.stringify(said(at)));
  }
  // ---------------------------------------------------------------- a file given before the app is ready
  // (full-51, GitHub's Windows) the menus are up at once, the engine seconds later on a slow computer: a part
  // imported or dropped, a project opened, New or an example before the page's own start was done was lost, the
  // start's own project put in its place. The start held 6 s (at the engine's first answer, at its second, or
  // at the new project's own check), each way in used meanwhile: once the app is ready, it is there; New and then a part: both
  // done, in that order. An engine that does not load: that is said, the file not waited on for ever
  if (want("a file given before the app is ready")) {
    const knobStl = join(root, "examples", "knob", "knob.stl");
    const dir = mkdtempSync(join(tmpdir(), "marcam-early-"));
    const scad = join(dir, "early_part.scad");
    writeFileSync(scad, "cube([20, 12, 6]);\n");
    // (the knob under a name of its own: the example some of these load is a knob too)
    const early1 = join(dir, "early_knob.stl"), bad = join(dir, "bad.stl");
    writeFileSync(early1, readFileSync(knobStl));
    writeFileSync(bad, "not a part");
    const give = async (selector, file) => {
      const doc = await S("DOM.getDocument");
      const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector });
      await S("DOM.setFileInputFiles", { files: [file], nodeId });
    };
    const drop = (from, name) => read(`(async () => { const b = await (await fetch('${from}')).arrayBuffer(); const dt = new DataTransfer(); dt.items.add(new File([b], '${name}')); document.dispatchEvent(new DragEvent('drop', { dataTransfer: dt, bubbles: true, cancelable: true })); return true; })()`);
    const now = () => read("JSON.stringify({ status: document.getElementById('status').textContent, name: document.getElementById('projectName').textContent, part: window.__marcam.state.meshName, bytes: window.__marcam.state.mesh?.length ?? 0, setups: document.querySelectorAll('#tree .tree-setup').length, ops: [...document.querySelectorAll('#tree .tree-op')].map((e) => e.textContent.trim()).join('; ').slice(0, 200), programs: (window.__marcam.state.result?.programs || []).length, stock: (() => { try { const t = JSON.parse(document.getElementById('job').value).setups?.[0]?.stock; return [t?.shape, t?.name].filter(Boolean).join(' '); } catch { return ''; } })(), error: document.getElementById('error').textContent.slice(0, 200) })").then(JSON.parse);
    const early = async (what, held, act, there, said = /^Setup changed:/) => {
      // (a slow machine may take the whole hold to get to the act: once more then, held longer)
      let before = false;
      for (const ms of [6000, 30000]) {
        await S("Page.navigate", { url: `${url}${url.includes("?") ? "&" : "?"}testCallBusyMs=${held}:${ms}` });
        const holding = () => read(`!!window.__marcam?.project && window.__marcam.inFlight().some((p) => p.cmd === '${held}')`).catch(() => false);
        await waitFor(holding, "the start held", 120000);
        await read("(() => { window.confirm = () => true; return true; })()");
        await act();
        if ((before = await holding())) break;
      }
      await appUp();
      await settled();
      await waitFor(async () => there(await now()), what, 20000).catch(() => {});
      await settled();
      const n = await now();
      if (/not available here/.test(n.error)) return console.log(`SKIP  ${what}: OpenSCAD is not here (scripts/get-openscad.sh)`);
      // (what an example's setup could not keep with another part is said there: no failure)
      check(`before the app is ready: ${what}: there once it is, and nothing else said`, before && there(n) && (!n.error || said.test(n.error)), JSON.stringify({ before, ...n }));
    };
    const partIn = (file) => (n) => n.bytes > 0 && n.part.includes(file) && n.setups > 0;
    const cutOff = (n) => /knob, cut off/.test(n.name) && n.setups > 0;
    await early("a part imported while the engine loads", "version", () => give("#importStlFile", knobStl), partIn("knob.stl"));
    await early("a part imported while the new project is begun", "checkProject", () => give("#importStlFile", knobStl), partIn("knob.stl"));
    await early("a part dropped on the page", "profileList", () => drop("/examples/knob/knob.stl", "knob.stl"), partIn("knob.stl"));
    await early("an OpenSCAD part imported", "profileList", () => give("#importStlFile", scad), partIn("early_part"));
    if (existsSync(join(root, "web", "pkg", "marcam_sc.wasm"))) await early("a SolidCraft part dropped on the page", "profileList", () => drop("/tests/fixtures/solidcraft/bracket.sc", "bracket.sc"), partIn("bracket"));
    else console.log("SKIP  a SolidCraft part before the app is ready: the SolidCraft module is not built here");
    await early("a project opened", "version", () => give("#projectOpenFile", join(root, "examples", "knob", "knob_parting.marcam.toml")), cutOff);
    await early("a project dropped on the page", "version", () => drop("/examples/knob/knob_parting.marcam.toml", "knob_parting.marcam.toml"), cutOff);
    await early("New project", "version", () => read("(() => { document.getElementById('projectNew').click(); return true; })()"), (n) => n.name === "untitled" && n.setups === 0);
    await early("an example", "version", () => read("(() => { const s = document.getElementById('example'); s.value = 'plate'; s.dispatchEvent(new Event('change', { bubbles: true })); document.getElementById('loadExample').click(); return true; })()"), partIn("dome.stl"));
    await early("New project, then a part imported", "version", async () => { await read("(() => { document.getElementById('projectNew').click(); return true; })()"); await give("#importStlFile", early1); }, (n) => /early.knob/.test(n.name) && n.setups === 1 && n.bytes > 0 && n.part.includes("early_knob"));
    // (the knob example's setup has no part file: the one given becomes its part)
    await early("an example, then Replace model", "version", async () => { await read("(() => { document.getElementById('example').value = 'knob'; document.getElementById('loadExample').click(); return true; })()"); await give("#replaceModelFile", early1); }, partIn("early_knob"));
    await early("a part, then a stock's file", "version", async () => { await give("#importStlFile", knobStl); await give("#stockFile", early1); }, (n) => partIn("knob.stl")(n) && n.stock === "file early_knob.stl");
    // a file that cannot be read: said, and still said once the app is up, its project blank and nothing planned
    await early("a file that is no part, its message kept and the project blank", "profileList", () => give("#importStlFile", bad), (n) => /bad\.stl/.test(n.error) && n.name === "untitled" && n.setups === 0 && n.programs === 0, /bad\.stl/);
    // the same, and a good one given after it: the message does not come back over it
    await S("Page.navigate", { url: `${url}${url.includes("?") ? "&" : "?"}testCallBusyMs=profileList:6000&testPlanBusyMs=8000` });
    await waitFor(() => read("!!window.__marcam?.project && window.__marcam.inFlight().some((p) => p.cmd === 'profileList')").catch(() => false), "the start held", 120000);
    await give("#importStlFile", bad);
    await waitFor(() => read("/bad\\.stl/.test(document.getElementById('error').textContent)"), "the bad part said", 120000).catch(() => {});
    await give("#importStlFile", early1);
    await settled();
    await waitFor(async () => partIn("early_knob")(await now()), "the good part in", 20000).catch(() => {});
    await settled();
    const g = await now();
    check("before the app is ready: a file that is no part, then a good one: the good one is in, the message gone", partIn("early_knob")(g) && !/bad\.stl/.test(g.error), JSON.stringify(g));
    // a project whose part file is not in it: what it needs said, as at any other time, not a failed plan
    await early("a project opened without its part, what it needs said", "version", () => give("#projectOpenFile", join(root, "examples", "plate", "plate.marcam.toml")), (n) => /dome\.stl.*not in the file/.test(n.error) && !/fail/i.test(n.status), /dome\.stl.*not in the file/);
    // the engine not there (its worker's file missing): the reason stays on the page
    const gone = await S("Page.addScriptToEvaluateOnNewDocument", { source: "(() => { const W = window.Worker; window.Worker = class extends W { constructor(u, o) { super(/\\/worker\\.js/.test(String(u)) ? new URL('/web/no-such-worker.js', location.href) : u, o); } }; })()" });
    try {
      await S("Page.navigate", { url });
      await waitFor(() => read("!!window.__marcam?.project").catch(() => false), "the page", 120000);
      await give("#importStlFile", knobStl);
      await waitFor(() => read("/Build it first/.test(document.getElementById('error').textContent)"), "the failed start said", 60000).catch(() => {});
      await sleep(1500);
      const f = await read("JSON.stringify({ status: document.getElementById('status').textContent, state: document.body.dataset.state, error: document.getElementById('error').textContent.slice(0, 200) })").then(JSON.parse);
      check("the engine not loading: said, and it stays said with a part given meanwhile", /Engine failed/.test(f.status) && f.state === "error" && /Build it first/.test(f.error), JSON.stringify(f));
    } finally {
      await S("Page.removeScriptToEvaluateOnNewDocument", { identifier: gone.identifier }).catch(() => {});
    }
    await S("Page.navigate", { url });
    await appUp();
  }
  // ---------------------------------------------------------------- a .scad dropped on the page
  // the message for a file it cannot take said a .scad could be dropped, and a dropped .scad was refused with it.
  // Dropped on a new project: its part, in a setup made for it; another dropped then: the setup's part replaced
  if (want("a .scad dropped on the page")) {
    await S("Page.navigate", { url });
    await appUp();
    await read("(() => { window.confirm = () => true; document.getElementById('projectNew').click(); return true; })()");
    await waitFor(() => read("document.querySelectorAll('#tree .tree-setup').length === 0 && document.body.dataset.state !== 'busy'"), "the new project", 60000).catch(() => {});
    await settled();
    const drop = (name, text) => read(`(() => { const dt = new DataTransfer(); dt.items.add(new File([${JSON.stringify(text)}], '${name}')); document.dispatchEvent(new DragEvent('drop', { dataTransfer: dt, bubbles: true, cancelable: true })); return true; })()`);
    const now = () => read("JSON.stringify({ part: window.__marcam.state.meshName, bytes: window.__marcam.state.mesh?.length ?? 0, params: window.__marcam.state.meshSource?.scad?.params?.length ?? null, setups: document.querySelectorAll('#tree .tree-setup').length, line: document.querySelector('#tree .tree-setup.active [data-act=part]')?.textContent.trim() || '', error: document.getElementById('error').textContent.slice(0, 200) })").then(JSON.parse);
    for (const [what, name, text] of [["on a new project", "dropped_block.scad", "w = 20; // width\ncube([w, 12, 6]);\n"], ["on a project with a setup", "dropped_post.scad", "h = 9; // height\ncylinder(h = h, d = 10, $fn = 48);\n"]]) {
      const file = name.replace(".scad", "");
      await drop(name, text);
      await waitFor(async () => { const n = await now(); return n.part.includes(file) || !!n.error; }, "the .scad in", 240000).catch(() => {});
      await settled();
      const n = await now();
      if (/not available here/.test(n.error)) {
        console.log("SKIP  a .scad dropped: OpenSCAD is not here (scripts/get-openscad.sh)");
        break;
      }
      check(`a .scad dropped ${what}: rendered and made the part, its variables with it, no red error`, n.part.includes(file) && n.bytes > 0 && n.params === 1 && n.setups === 1 && !n.error, JSON.stringify(n));
    }
  }
}
