// usereye: finishing: adaptive finishing (3-axis and the 4th axis), twisted blades, flowline spacing,
// tips and end faces, the two-sided tolerance, field passes, the finish slider, a picked entry hovered, walls picked.
// Run by web/tests/usereye.mjs, in its order (after the views before it); the harness (the browser,
// check, shot, want, SECTION_S, the options) is ./common.mjs. The helpers it takes from the views
// before it come in `shared`.

import { existsSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { sleep, waitFor } from "../harness.mjs";
import { bladeEndsProject } from "../blade_ends.mjs";
import { squareBarProject } from "../square_bar.mjs";
import { RESULT_TEXT, S, SLACK, VISIBLE, appUp, check, clean, click, drag, faceAt, key, openIssues, read, root, shot,
  type, url, viewRect, want, where } from "./common.mjs";

export default async function (shared) {
  const { opened, settled } = shared;
  if (want("adaptive finishing")) {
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
      await waitFor(() => read("document.body.dataset.state !== 'busy' && [...document.querySelectorAll('#tree .tree-op:not(.off) .op-state')].every((e) => e.dataset.state === 'planned')"), "planned", 240000 * SLACK).catch(() => {});
      await settled();
    };
    const addBy = async (name, toolRe) => {
      // (by its name as the list shows it)
      const there = await read(`(() => { const s = document.getElementById('treeAddType'); const o = [...s.options].find((o) => o.textContent.trim() === ${JSON.stringify(name)}); if (!o) return false; s.value = o.value; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()`);
      if (!there) return false;
      const n0 = await read("document.querySelectorAll('#tree .tree-op').length");
      await click("#treeAdd");
      const lib = await waitFor(() => where("dialog[open] .tp-row", toolRe), "the library", 8000).catch(() => null);
      if (lib) await click("dialog[open] .tp-row", toolRe);
      await waitFor(() => read(`document.querySelectorAll('#tree .tree-op').length > ${n0}`), "added", 60000).catch(() => {});
      await planned();
      return true;
    };
    if (!(await read("document.querySelectorAll('#tree .tree-op').length"))) await addBy("3D roughing", "Spiral O Metal 3\\.175 x 12");
    const offered = await addBy("Adaptive finishing (surface finish)", "Ball nose 3\\.175 x 22");
    check("adaptive finishing is in the operation menu by its name", offered);
    await read("document.querySelector('#opForm [data-slider]')?.scrollIntoView({ block: 'center' }), true");
    await sleep(300);
    const form = () =>
      read(`(() => { const vis = ${VISIBLE}; const f = document.getElementById('opForm'); const el = f?.querySelector('[data-slider]'); const w = el?.closest('.slider-field'); const r = el?.getBoundingClientRect(); const ticks = [...(w?.querySelectorAll('.slider-ticks span') || [])]; return { shown: !!el && vis(el), value: el ? +el.value : null, rect: r ? [r.left, r.top, r.width, r.height] : null, ticks: ticks.map((e) => e.textContent.trim()), tickVis: ticks.every((e) => e.getBoundingClientRect().width > 2), lighter: !!w?.querySelector('.slider-ticks.estimate'), ends: w?.querySelector('.slider-ends')?.innerText.replace(/\\s+/g, ' ').trim() || '', info: w?.querySelector('[data-slider-info]')?.textContent || '', feed: f?.querySelector('[name=feed]')?.value, split: f?.querySelector('[name=slope_shallow]')?.value, tool: f?.querySelector('[name=tool]')?.selectedOptions[0]?.textContent || '', folded: !!f?.querySelector('#opMore [name=slope_steep]') }; })()`);
    const gcode = () => read("(() => { const g = (window.__marcam.state.result?.programs || []).map((p) => p.gcode || '').join(''); let h = 0; for (let i = 0; i < g.length; i += 7) h = (h * 31 + g.charCodeAt(i)) | 0; return { n: g.length, h }; })()");
    const f0 = await form();
    await shot("adaptive_finish");
    check("adaptive finishing: its slider from Best finish to Fastest, the grades 5, 4, 3 ticked on it (lighter, estimates), the splits folded under More", f0.shown && f0.ticks.join() === "5,4,3" && f0.tickVis && f0.lighter && f0.ends === "Best finish Fastest" && f0.folded, JSON.stringify(f0));
    check("adaptive finishing: a ball, the grade and the planned time beside the slider", /ball/i.test(f0.tool) && /estimated grade 4/.test(f0.info) && /planned time/.test(f0.info), JSON.stringify(f0));
    // (every file's tab: its verifier and gouge lines)
    const lines = [];
    for (const t of await read("[...document.querySelectorAll('#tabs button')].map((b) => b.textContent.trim())")) {
      await click("#tabs button", `^${t.replace(/[^A-Za-z0-9]/g, ".")}$`);
      await sleep(800);
      lines.push(...(await read(`${RESULT_TEXT}.split(String.fromCharCode(10)).filter((l) => /^Verifier|^Gouge check|GOUGE:/i.test(l))`)));
    }
    check("adaptive finishing: planned clean (the verifier's issues, the gouge check)", lines.filter((l) => /^Verifier: 0 issues/.test(l)).length >= 1 && lines.filter((l) => /^Verifier/.test(l)).every((l) => /: 0 issues/.test(l)) && !lines.some((l) => /GOUGE:/.test(l)) && lines.filter((l) => /^Gouge check/i.test(l)).every((l) => /clean|no gouge|OK|0\.00/i.test(l)), lines.join(" | "));
    const g0 = await gcode();
    // another field typed first
    await click("#opForm input[name=feed]");
    await key("a", 2);
    for (const ch of "655") await type(ch);
    await key("Tab");
    await planned();
    const g1 = await gcode();
    const f1 = await form();
    const dragTo = async (v) => {
      await read("document.querySelector('#opForm [data-slider]')?.scrollIntoView({ block: 'center' }), true");
      const f = await form();
      const at = (x) => [f.rect[0] + 8 + (f.rect[2] - 16) * x, f.rect[1] + f.rect[3] / 2];
      const [from, to] = [at(f.value), at(v)];
      await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: from[0], y: from[1] });
      await S("Input.dispatchMouseEvent", { type: "mousePressed", x: from[0], y: from[1], button: "left", clickCount: 1 });
      // (slowly: planning starts under the drag)
      for (let i = 1; i <= 20; i++) {
        await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: from[0] + ((to[0] - from[0]) * i) / 20, y: to[1], button: "left", buttons: 1 });
        // (paused on the way, as a person does: the form was drawn again under the held slider, the drag lost)
        await sleep(i === 10 ? 1500 : 90);
      }
      const during = await form();
      await S("Input.dispatchMouseEvent", { type: "mouseReleased", x: to[0], y: to[1], button: "left", clickCount: 1 });
      return during;
    };
    const during = await dragTo(0.95);
    check("adaptive finishing: the slider follows the drag, its grade said as it moves", Math.abs(during.value - 0.95) < 0.04 && /grade 3/.test(during.info), JSON.stringify(during));
    await planned();
    await read("document.querySelector('#opForm [data-slider]')?.scrollIntoView({ block: 'center' }), true");
    const f2 = await form();
    const g2 = await gcode();
    await shot("adaptive_finish_fastest");
    check("adaptive finishing: dragged to Fastest: planned again by itself, a shorter program; the other fields and the slider as left", g2.h !== g1.h && g2.n < g1.n && f2.feed === "655" && f1.feed === "655" && f2.split === f0.split && f2.tool === f0.tool && Math.abs(f2.value - during.value) < 0.011 && /grade 3/.test(f2.info), JSON.stringify({ g0, g1, g2, f1, f2 }));
    // a turn of the view: the G-code the same, nothing planned
    const [vx, vy, vw, vh] = await viewRect();
    await drag([vx + vw * 0.5, vy + vh * 0.85], [vx + vw * 0.53, vy + vh * 0.85]);
    await sleep(1500);
    const g3 = await gcode();
    const busy = await read("document.body.dataset.state === 'busy' || [...document.querySelectorAll('#tree .op-state')].some((e) => e.dataset.state !== 'planned')");
    check("adaptive finishing: a turn of the view plans nothing", g3.h === g2.h && !busy, JSON.stringify({ g2, g3, busy }));
    await dragTo(0.2);
    await planned();
    await read("document.querySelector('#opForm [data-slider]')?.scrollIntoView({ block: 'center' }), true");
    const f4 = await form();
    const g4 = await gcode();
    await shot("adaptive_finish_best");
    check("adaptive finishing: dragged towards Best finish: a longer program, grade 5", g4.n > g2.n && /grade 5/.test(f4.info) && f4.feed === "655", JSON.stringify({ g4, f4 }));
    // the roughing switched off: said on the screen; on again: not
    const toggleRough = async () => {
      await click("#tree .tree-op [data-act=enable]");
      await planned();
      await openIssues();
      return read(`(() => { const vis = ${VISIBLE}; const w = document.getElementById('toolWarnings'); return w && vis(w) ? w.innerText : ''; })()`);
    };
    const without = await toggleRough();
    const withIt = await toggleRough();
    check("adaptive finishing with the roughing switched off: warned on the screen (how much material, add a 3D roughing); gone with it on again", /material stands on the surface/.test(without) && /add a 3D roughing/.test(without) && !/add a 3D roughing/.test(withIt), JSON.stringify({ without, withIt }));
    await clean("adaptive finishing");
  }
  // ---------------------------------------------------------------- adaptive finishing on the bar
  // (Mar: queue these up) the finish test's bar on the 4th axis: roughed, then rotary adaptive
  // finishing added by its name; its slider dragged, its Y offset typed
  if (want("adaptive finish on the 4th axis")) {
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
      await S("DOM.setFileInputFiles", { files: [join(root, "tests", "fixtures", "dome_bar", "dome_bar.stl")], nodeId });
    }
    await settled();
    await click("#tree .tree-setup.active [data-act=setup]");
    await settled();
    if (await where("#treeDetails [data-setkind=rotary]")) {
      await click("#treeDetails [data-setkind=rotary]");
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
      await waitFor(() => read("document.body.dataset.state !== 'busy' && [...document.querySelectorAll('#tree .tree-op:not(.off) .op-state')].every((e) => e.dataset.state === 'planned')"), "planned", 300000 * SLACK).catch(() => {});
      await settled();
    };
    const addBy = async (name, toolRe) => {
      const there = await read(`(() => { const s = document.getElementById('treeAddType'); const o = [...s.options].find((o) => o.textContent.trim().startsWith(${JSON.stringify(name)})); if (!o) return false; s.value = o.value; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()`);
      if (!there) return false;
      const n0 = await read("document.querySelectorAll('#tree .tree-op').length");
      await click("#treeAdd");
      const lib = await waitFor(() => where("dialog[open] .tp-row", toolRe), "the library", 8000).catch(() => null);
      if (lib) await click("dialog[open] .tp-row", toolRe);
      await waitFor(() => read(`document.querySelectorAll('#tree .tree-op').length > ${n0}`), "added", 60000).catch(() => {});
      await planned();
      return true;
    };
    const ops = () => read("JSON.parse(document.getElementById('job').value).setups[0].operations.map((o) => o.type)");
    if (!(await ops()).includes("rotary_rough")) await addBy("Rotary roughing", "Spiral O Metal 3\\.175 x 12");
    const offered = await addBy("Rotary adaptive finishing (surface finish)", "Ball nose 3\\.175 x 22");
    check("rotary adaptive finishing is in the operation menu by its name", offered && (await ops()).includes("rotary_adaptive_finish"), JSON.stringify(await ops()));
    const see = () => read("document.querySelector('#opForm [data-slider]')?.scrollIntoView({ block: 'center' }), true");
    const form = () =>
      read(`(() => { const vis = ${VISIBLE}; const f = document.getElementById('opForm'); const el = f?.querySelector('[data-slider]'); const w = el?.closest('.slider-field'); const r = el?.getBoundingClientRect(); const ticks = [...(w?.querySelectorAll('.slider-ticks span') || [])]; return { shown: !!el && vis(el), value: el ? +el.value : null, rect: r ? [r.left, r.top, r.width, r.height] : null, ticks: ticks.map((e) => e.textContent.trim()), ends: w?.querySelector('.slider-ends')?.innerText.replace(/\\s+/g, ' ').trim() || '', info: w?.querySelector('[data-slider-info]')?.textContent || '', feed: f?.querySelector('[name=feed]')?.value, tool: f?.querySelector('[name=tool]')?.selectedOptions[0]?.textContent || '', folded: ['slope_steep', 'y_offset', 'min_radius'].every((n) => !!f?.querySelector('#opMore [name=' + n + ']')), y: f?.querySelector('[name=y_offset]')?.value }; })()`);
    // the finishing operation's own G-code: its length, its lines off the axis
    const gcode = () => read("(() => { const g = (window.__marcam.state.result?.programs || []).map((p) => p.gcode || '').join(''); let h = 0; for (let i = 0; i < g.length; i += 7) h = (h * 31 + g.charCodeAt(i)) | 0; return { n: g.length, h, off: (g.match(/ Y-?(1\\.5|0\\.7)\\d/g) || []).length, turns: (g.match(/ A-?\\d/g) || []).length }; })()");
    await see();
    await sleep(300);
    const f0 = await form();
    await shot("rotary_adaptive_finish");
    check("rotary adaptive finishing: the same slider, its grades ticked; the splits, the Y offset and the least radius folded under More", f0.shown && f0.ticks.join() === "5,4,3" && f0.ends === "Best finish Fastest" && f0.folded && f0.y === "", JSON.stringify(f0));
    check("rotary adaptive finishing: a ball, the grade and the planned time beside the slider", /ball/i.test(f0.tool) && /grade 4/.test(f0.info) && /planned time/.test(f0.info), JSON.stringify(f0));
    const lines = [];
    for (const t of await read("[...document.querySelectorAll('#tabs button')].map((b) => b.textContent.trim())")) {
      await click("#tabs button", `^${t.replace(/[^A-Za-z0-9]/g, ".")}$`);
      await sleep(800);
      lines.push(...(await read(`${RESULT_TEXT}.split(String.fromCharCode(10)).filter((l) => /^Verifier|^Gouge check|GOUGE:/i.test(l))`)));
    }
    check("rotary adaptive finishing: planned clean (the verifier's issues, the gouge check)", lines.filter((l) => /^Verifier: 0 issues/.test(l)).length >= 1 && lines.filter((l) => /^Verifier/.test(l)).every((l) => /: 0 issues/.test(l)) && !lines.some((l) => /GOUGE:/.test(l)), lines.join(" | "));
    const g0 = await gcode();
    check("rotary adaptive finishing: A turns as it cuts, and the tool stands off the axis where the ball would cut with its tip", g0.turns > 3000 && g0.off > 1000, JSON.stringify(g0));
    const dragTo = async (v) => {
      await see();
      const f = await form();
      const at = (x) => [f.rect[0] + 8 + (f.rect[2] - 16) * x, f.rect[1] + f.rect[3] / 2];
      const [from, to] = [at(f.value), at(v)];
      await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: from[0], y: from[1] });
      await S("Input.dispatchMouseEvent", { type: "mousePressed", x: from[0], y: from[1], button: "left", clickCount: 1 });
      for (let i = 1; i <= 20; i++) {
        await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: from[0] + ((to[0] - from[0]) * i) / 20, y: to[1], button: "left", buttons: 1 });
        // (paused on the way, as a person does: the form was drawn again under the held slider, the drag lost)
        await sleep(i === 10 ? 1500 : 90);
      }
      const during = await form();
      await S("Input.dispatchMouseEvent", { type: "mouseReleased", x: to[0], y: to[1], button: "left", clickCount: 1 });
      return during;
    };
    const during = await dragTo(0.95);
    await planned();
    await see();
    const f1 = await form();
    const g1 = await gcode();
    await shot("rotary_adaptive_finish_fastest");
    check("rotary adaptive finishing: dragged to Fastest: planned again by itself, a shorter program, grade 3, the slider and the feed as left", g1.n < g0.n && /grade 3/.test(f1.info) && Math.abs(f1.value - during.value) < 0.011 && f1.feed === f0.feed, JSON.stringify({ g0, g1, f1 }));
    // its Y offset typed 0 and Face the walls off (on by default since Mar's #15: the levels on
    // steep walls then turn off the axis to face them, whatever the offset): never off the axis
    await read("(() => { const d = document.getElementById('opMore'); if (d && !d.open) d.querySelector('summary').click(); return true; })()");
    await sleep(300);
    await read("document.querySelector('#opForm [name=y_offset]')?.scrollIntoView({ block: 'center' }), true");
    await click("#opForm input[name=y_offset]");
    await key("a", 2);
    await type("0");
    await key("Tab");
    await planned();
    if (await read("!!document.querySelector('#opForm [name=follow_walls]')?.checked")) {
      await read("document.querySelector('#opForm [name=follow_walls]').scrollIntoView({ block: 'center' }), true");
      await click("#opForm [name=follow_walls]");
      await waitFor(() => read("JSON.parse(document.getElementById('job').value).setups.flatMap((s) => s.operations).find((o) => o.type === 'rotary_adaptive_finish')?.follow_walls === false"), "Face the walls off", 20000).catch(() => {});
      await planned();
    }
    const g2 = await gcode();
    check("rotary adaptive finishing: Y offset 0 and Face the walls off: over the axis all along", g2.off === 0 && g2.turns > 1000, JSON.stringify({ g1, g2 }));
    await clean("adaptive finish on the 4th axis");
  }
  // ---------------------------------------------------------------- smooth lean
  // (the toolpath survey's item 3) the twisted-blade test part on the 4th axis: rotary flowline on
  // both blade sides added by its name with a ball; its Lean field found in its form beside Face
  // the walls, per_point at first; set to smooth: planned again by itself, clean, and A turning
  // back on itself less often in its G-code than per point
  if (want("smooth lean on twisted blades")) {
    // (the before/after project opened, as a person opens it: building the operation in a new
    // project planned the whole part at the app's defaults, past the 5-minute cap, and the
    // G-code compared was the same both ways)
    const file = join(root, "tests", "fixtures", "twisted_blades", "lean_before_after.marcam");
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    {
      const doc = await S("DOM.getDocument");
      const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
      await S("DOM.setFileInputFiles", { files: [file], nodeId });
    }
    await waitFor(() => read("!!document.querySelector('#tree .tree-op[data-op=op2]') && document.body.dataset.state !== 'busy'"), "the project opened", 120000 * SLACK);
    await opened();
    const planned = async () => {
      await settled();
      await waitFor(() => read("document.body.dataset.state !== 'busy' && [...document.querySelectorAll('#tree .tree-op:not(.off) .op-state')].every((e) => e.dataset.state === 'planned')"), "planned", 300000 * SLACK).catch(() => {});
      await settled();
    };
    // (a paused operation's badge clicked: planned)
    for (const id of ["op1", "op2"]) {
      if (await read(`document.querySelector('#tree .tree-op[data-op=${id}] .op-state')?.dataset.state === 'paused'`)) await click(`#tree .tree-op[data-op=${id}] .op-state`);
    }
    await planned();
    const op = (id) => read(`JSON.parse(document.getElementById('job').value).setups.flatMap((s) => s.operations).find((o) => o.id === ${JSON.stringify(id)}) || null`);
    const choose = async (id, name, value) => {
      await read("(() => { const d = document.getElementById('opMore'); if (d && !d.open) d.querySelector('summary').click(); return true; })()");
      await read(`document.querySelector('#opForm [name=${name}]')?.scrollIntoView({ block: 'center' }), true`);
      // (2 to 4 choices: a segmented control stands for the select, hidden behind it)
      if (await read(`!!document.querySelector('#opForm [data-seg-for=${name}] [data-seg-val=${JSON.stringify(value)}]')`)) await click(`#opForm [data-seg-for=${name}] [data-seg-val=${JSON.stringify(value)}]`);
      else {
        await click(`#opForm [name=${name}]`);
        await read(`(() => { const e = document.querySelector('#opForm [name=${name}]'); e.value = ${JSON.stringify(value)}; e.dispatchEvent(new Event('change', { bubbles: true })); return true; })()`);
      }
      await waitFor(async () => (await op(id))?.[name] === value, `${name} ${value}`, 20000).catch(() => {});
    };
    // the G-code's A words in order, per program: how often A turns back on itself (a turn over
    // half a degree)
    const swings = (name) => read(`(() => { const p = (window.__marcam.state.result?.programs || []).find((p) => p.name === ${JSON.stringify(name)}); const g = p?.gcode || ''; const as = [...g.matchAll(/ A(-?[0-9.]+)/g)].map((m) => +m[1]); let back = 0, last = 0, prev = null; for (const a of as) { if (prev !== null) { const d = a - prev; if (Math.abs(d) > 0.5) { if (d * last < 0) back++; last = d; } } prev = a; } return { lines: g ? g.split(String.fromCharCode(10)).length : 0, back, n: as.length }; })()`);
    const cleanPlan = async () => {
      const lines = [];
      for (const t of await read("[...document.querySelectorAll('#tabs button')].map((b) => b.textContent.trim())")) {
        await click("#tabs button", `^${t.replace(/[^A-Za-z0-9]/g, ".")}$`);
        await sleep(800);
        lines.push(...(await read(`${RESULT_TEXT}.split(String.fromCharCode(10)).filter((l) => /^Verifier|^Gouge check|GOUGE:/i.test(l))`)));
      }
      return lines.filter((l) => /^Verifier/.test(l)).length > 0 && lines.filter((l) => /^Verifier/.test(l)).every((l) => /: 0 issues/.test(l)) && !lines.some((l) => /GOUGE:/.test(l)) ? "clean" : lines.join(" | ");
    };
    // Lean in each operation's form: per point on the before, smooth on the after
    const lean = async (id) => {
      await click(`#tree .tree-op[data-op=${id}] .tree-label`);
      await settled();
      // (optional fields: folded under the form's More)
      await read("(() => { const d = document.getElementById('opMore'); if (d && !d.open) d.querySelector('summary').click(); return true; })()");
      return read(`(() => { const vis = ${VISIBLE}; const e = document.querySelector('#opForm [name=lean]'); const lab = e?.closest('label'); const sg = document.querySelector('#opForm [data-seg-for=lean]'); (sg || e)?.scrollIntoView({ block: 'center' }); return { shown: !!e && (vis(e) || (!!sg && vis(sg))), value: e?.value, options: e ? [...e.options].map((o) => o.textContent.trim()) : [], label: lab ? lab.textContent.trim().split(String.fromCharCode(10))[0] : '' }; })()`);
    };
    const l1 = await lean("op1");
    const l2 = await lean("op2");
    check("smooth lean: Lean in rotary flowline's form, per_point or smooth: per_point before, smooth after", l1.shown && l1.value === "per_point" && l1.options.join() === "per_point,smooth" && /^Lean/.test(l1.label) && l2.value === "smooth", JSON.stringify({ l1, l2 }));
    const before = await swings("before_flowline");
    const after = await swings("after_flowline");
    const c0 = await cleanPlan();
    await shot("lean_before_after");
    check("smooth lean: both planned, clean", before.n > 0 && after.n > 0 && c0 === "clean", JSON.stringify({ c0 }));
    check("smooth lean: A turns back on itself less often than per point, in fewer lines", after.back < before.back && after.lines < before.lines, JSON.stringify({ before, after }));
    // (survey item 4) Side Y in the after's form, one at first; per_x: planned again, clean
    const sy = await read(`(() => { const vis = ${VISIBLE}; const e = document.querySelector('#opForm [name=side_y]'); const sg = document.querySelector('#opForm [data-seg-for=side_y]'); (sg || e)?.scrollIntoView({ block: 'center' }); return { shown: !!e && (vis(e) || (!!sg && vis(sg))), value: e?.value, options: e ? [...e.options].map((o) => o.textContent.trim()) : [] }; })()`);
    await choose("op2", "side_y", "per_x");
    await planned();
    const c2 = await cleanPlan();
    await shot("side_y_per_x");
    check("Side Y: in rotary flowline's form, one or per_x, one at first; per_x planned clean", sy.shown && sy.value === "one" && sy.options.join() === "one,per_x" && (await op("op2"))?.side_y === "per_x" && c2 === "clean", JSON.stringify({ sy, c2 }));
    // (survey item 10) Pose check in the same form, ends at first; between: checked again, clean
    const pc = await read(`(() => { const vis = ${VISIBLE}; const e = document.querySelector('#opForm [name=pose_check]'); const sg = document.querySelector('#opForm [data-seg-for=pose_check]'); return { shown: !!e && (vis(e) || (!!sg && vis(sg))), value: e?.value, options: e ? [...e.options].map((o) => o.textContent.trim()) : [] }; })()`);
    await choose("op2", "pose_check", "between");
    await planned();
    const c3 = await cleanPlan();
    check("Pose check: in rotary flowline's form, ends or between, ends at first; between checked clean", pc.shown && pc.value === "ends" && pc.options.join() === "ends,between" && (await op("op2"))?.pose_check === "between" && c3 === "clean", JSON.stringify({ pc, c3 }));
    await clean("smooth lean on twisted blades");
  }
  // ---------------------------------------------------------------- flowline pass spacing
  // (review item C2) the twisted-blade test part's rotary flowline on both blade sides, opened
  // from its file: Pass spacing found in its form by its label, "Even by fraction" at first and
  // not written in the project, the plan as it comes; set to "Even on the surface": planned
  // again by itself, clean, another program; set back: the program it was
  if (want("flowline pass spacing")) {
    const file = join(root, "tests", "fixtures", "twisted_blades", "lean_before_after.marcam");
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    {
      const doc = await S("DOM.getDocument");
      const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
      await S("DOM.setFileInputFiles", { files: [file], nodeId });
    }
    await waitFor(() => read("!!document.querySelector('#tree .tree-op[data-op=op2]') && document.body.dataset.state !== 'busy'"), "the project opened", 120000 * SLACK);
    await opened();
    const ID = "op2";
    const op = () => read(`JSON.parse(document.getElementById('job').value).setups.flatMap((s) => s.operations).find((o) => o.id === ${JSON.stringify(ID)}) || null`);
    // (its own program, as written: how many lines, and a hash of them)
    const program = () => read(`(() => { const p = (window.__marcam.state.result?.programs || []).find((p) => p.name === "after_flowline"); const g = p?.gcode || ''; let h = 2166136261; for (let i = 0; i < g.length; i++) h = Math.imul(h ^ g.charCodeAt(i), 16777619) >>> 0; return { lines: g ? g.split(String.fromCharCode(10)).length : 0, hash: h }; })()`);
    const planned = async () => {
      await settled();
      await waitFor(() => read(`document.body.dataset.state !== 'busy' && document.querySelector('#tree .tree-op[data-op=${ID}] .op-state')?.dataset.state === 'planned'`), "planned", 300000 * SLACK).catch(() => {});
      await settled();
    };
    // (a paused operation's badge clicked: planned)
    if (await read(`document.querySelector('#tree .tree-op[data-op=${ID}] .op-state')?.dataset.state === 'paused'`)) await click(`#tree .tree-op[data-op=${ID}] .op-state`);
    await planned();
    const cleanPlan = async () => {
      await click("#tabs button", "^after.flowline$").catch(() => {});
      await sleep(800);
      const lines = await read(`${RESULT_TEXT}.split(String.fromCharCode(10)).filter((l) => /^Verifier|^Gouge check|GOUGE:/i.test(l))`);
      return lines.filter((l) => /^Verifier/.test(l)).length > 0 && lines.filter((l) => /^Verifier/.test(l)).every((l) => /: 0 issues/.test(l)) && !lines.some((l) => /GOUGE:/.test(l)) ? "clean" : lines.join(" | ");
    };
    // the option, found by the label a person reads
    await click(`#tree .tree-op[data-op=${ID}] .tree-label`);
    await settled();
    await read("(() => { const d = document.getElementById('opMore'); if (d && !d.open) d.querySelector('summary').click(); return true; })()");
    const FIELD = `(() => { const lab = [...document.querySelectorAll('#opForm label')].find((l) => /^Pass spacing/.test(l.textContent.trim())); const e = lab?.querySelector('select'); return { lab, e, sg: e ? document.querySelector('#opForm [data-seg-for=' + e.name + ']') : null }; })()`;
    const field = () => read(`(() => { const vis = ${VISIBLE}; const { lab, e, sg } = ${FIELD}; (sg || e)?.scrollIntoView({ block: 'center' }); return { shown: !!e && (vis(e) || (!!sg && vis(sg))), name: e?.name, value: e?.value, chosen: e ? e.options[e.selectedIndex]?.textContent.trim() : '', options: e ? [...e.options].map((o) => o.textContent.trim()) : [], pressed: sg ? [...sg.querySelectorAll('[data-seg-val]')].filter((b) => b.getAttribute('aria-checked') === 'true').map((b) => b.textContent.trim()) : null }; })()`);
    const choose = async (text, value) => {
      await read("(() => { const d = document.getElementById('opMore'); if (d && !d.open) d.querySelector('summary').click(); return true; })()");
      const f = await field();
      // (two choices: a segmented control stands for the select, hidden behind it)
      if (f.pressed) await click(`#opForm [data-seg-for=${f.name}] [data-seg-val]`, `^${text}$`);
      else {
        await click(`#opForm [name=${f.name}]`);
        await read(`(() => { const { e } = ${FIELD}; e.value = [...e.options].find((o) => o.textContent.trim() === ${JSON.stringify(text)})?.value; e.dispatchEvent(new Event('change', { bubbles: true })); return true; })()`);
      }
      await waitFor(async () => ((await op())?.pass_spacing ?? "by_fraction") === value, `pass spacing ${value}`, 20000).catch(() => {});
    };
    const f0 = await field();
    const o0 = await op();
    const g0 = await program();
    const c0 = await cleanPlan();
    await shot("flowline_pass_spacing_default");
    check("flowline pass spacing: Pass spacing in rotary flowline's form, Even by fraction or Even on the surface, Even by fraction at first",
      f0.shown && f0.name === "pass_spacing" && f0.value === "by_fraction" && f0.chosen === "Even by fraction" && f0.options.join() === "Even by fraction,Even on the surface", JSON.stringify(f0));
    check("flowline pass spacing: at its default nothing of it is in the project, and the operation is planned, clean", !!o0 && !("pass_spacing" in o0) && g0.lines > 100 && c0 === "clean", JSON.stringify({ o0: o0 && o0.pass_spacing, g0, c0 }));
    // (the default picked again, as a person might: the plan is the one it was)
    await choose("Even by fraction", "by_fraction");
    await planned();
    const g0b = await program();
    check("flowline pass spacing: Even by fraction picked again: the same program, line for line", g0b.lines === g0.lines && g0b.hash === g0.hash, JSON.stringify({ g0, g0b }));
    await choose("Even on the surface", "on_surface");
    await waitFor(async () => (await program()).hash !== g0.hash, "planned again", 300000 * SLACK).catch(() => {});
    await planned();
    const f1 = await field();
    const g1 = await program();
    const c1 = await cleanPlan();
    await shot("flowline_pass_spacing_on_surface");
    check("flowline pass spacing: Even on the surface picked: in the project, shown picked, and planned again by itself into another program, clean",
      (await op())?.pass_spacing === "on_surface" && f1.value === "on_surface" && f1.chosen === "Even on the surface" && g1.lines > 100 && g1.hash !== g0.hash && c1 === "clean", JSON.stringify({ f1, g0, g1, c1 }));
    await choose("Even by fraction", "by_fraction");
    await waitFor(async () => (await program()).hash === g0.hash, "planned again", 300000 * SLACK).catch(() => {});
    await planned();
    const g2 = await program();
    check("flowline pass spacing: back to Even by fraction: the program it was at first", g2.lines === g0.lines && g2.hash === g0.hash, JSON.stringify({ g0, g2 }));
    await clean("flowline pass spacing");
  }
  // (review item C3) rotary flowline's Cut direction: the twisted blades' before/after project
  // opened, its first flowline (both blade sides) planned; Cut direction in its form, Zigzag or
  // One way, Zigzag at first and not in the project; One way clicked: planned again by itself,
  // clean, the tool lifted between the passes, each stretch it stays down going one way along X;
  // Zigzag clicked again: the G-code it had at first, to the line
  if (want("cut direction on twisted blades")) {
    const file = join(root, "tests", "fixtures", "twisted_blades", "lean_before_after.marcam");
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    {
      const doc = await S("DOM.getDocument");
      const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
      await S("DOM.setFileInputFiles", { files: [file], nodeId });
    }
    await waitFor(() => read("!!document.querySelector('#tree .tree-op[data-op=op2]') && document.body.dataset.state !== 'busy'"), "the project opened", 120000 * SLACK);
    await opened();
    const planned = async () => {
      await settled();
      await waitFor(() => read("document.body.dataset.state !== 'busy' && [...document.querySelectorAll('#tree .tree-op:not(.off) .op-state')].every((e) => e.dataset.state === 'planned' || e.dataset.state === 'paused') && document.querySelector('#tree .tree-op[data-op=op1] .op-state')?.dataset.state === 'planned'"), "planned", 300000 * SLACK).catch(() => {});
      await settled();
    };
    // (a paused operation's badge clicked: planned)
    if (await read("document.querySelector('#tree .tree-op[data-op=op1] .op-state')?.dataset.state === 'paused'")) await click("#tree .tree-op[data-op=op1] .op-state");
    await planned();
    const op = () => read("JSON.parse(document.getElementById('job').value).setups.flatMap((s) => s.operations).find((o) => o.id === 'op1') || null");
    // the program's G-code: its lines, its rapids, and each stretch of feed moves between two
    // rapids that goes more than 5 mm along X: how many go one way only (under a twentieth of
    // their way the other way) and how many both ways
    const cuts = () => read(`(() => { const p = (window.__marcam.state.result?.programs || []).find((p) => p.name === 'before_flowline'); const g = p?.gcode || ''; let mode = 0, x = null, up = 0, dn = 0, rapids = 0, one = 0, both = 0; const end = () => { if (up + dn > 5) { if (Math.min(up, dn) < 0.05 * (up + dn)) one++; else both++; } up = dn = 0; }; for (const l of g.split(String.fromCharCode(10))) { const c = l.split('(')[0].split(';')[0].toUpperCase(); const gm = /G0*([0-3])(?![0-9])/.exec(c); if (gm) mode = +gm[1]; const m = /X(-?[0-9.]+)/.exec(c); if (mode === 0) { if (gm) rapids++; end(); } else if (m && x !== null) { const d = +m[1] - x; if (d > 0) up += d; else dn -= d; } if (m) x = +m[1]; } end(); let h = 0; for (let i = 0; i < g.length; i++) h = (h * 31 + g.charCodeAt(i)) | 0; return { lines: g ? g.split(String.fromCharCode(10)).length : 0, hash: h, rapids, one, both }; })()`);
    const cleanPlan = async () => {
      // (the first program's tab: the first flowline's)
      const t = (await read("[...document.querySelectorAll('#tabs button')].map((b) => b.textContent.trim())"))[0] || "";
      await click("#tabs button", `^${t.replace(/[^A-Za-z0-9]/g, ".")}$`);
      await sleep(800);
      const lines = await read(`${RESULT_TEXT}.split(String.fromCharCode(10)).filter((l) => /^Verifier|^Gouge check|^Rapid check|GOUGE:|through (the )?stock/i.test(l))`);
      return lines.some((l) => /^Verifier/.test(l)) && lines.filter((l) => /^Verifier/.test(l)).every((l) => /: 0 issues/.test(l)) && !lines.some((l) => /GOUGE:/.test(l)) && !lines.some((l) => /rapid.*[1-9][0-9]* .*through/i.test(l)) ? "clean" : lines.join(" | ");
    };
    await click("#tree .tree-op[data-op=op1] .tree-label");
    await settled();
    // (optional fields: folded under the form's More; 2 to 4 choices: a segmented control stands
    // for the select, hidden behind it)
    await read("(() => { const d = document.getElementById('opMore'); if (d && !d.open) d.querySelector('summary').click(); return true; })()");
    const field = () => read(`(() => { const vis = ${VISIBLE}; const lab = [...document.querySelectorAll('#opForm label')].find((l) => /^Cut direction/.test(l.textContent.trim())); const e = lab?.querySelector('select') || null; const sg = e ? document.querySelector('#opForm [data-seg-for=' + e.name + ']') : null; (sg || e)?.scrollIntoView({ block: 'center' }); return { shown: !!e && (vis(e) || (!!sg && vis(sg))), name: e?.name, value: e?.value, options: e ? [...e.options].map((o) => o.textContent.trim()) : [], buttons: sg ? [...sg.querySelectorAll('[data-seg-val]')].filter((b) => vis(b)).map((b) => b.textContent.trim()) : [] }; })()`);
    // (clicked by the words a person reads: the segmented control's button, else the select's option)
    const choose = async (words, value) => {
      const f = await field();
      if (f.buttons.includes(words)) await click(`#opForm [data-seg-for=${f.name}] [data-seg-val]`, `^${words}$`);
      else {
        await click(`#opForm [name=${f.name}]`);
        await read(`(() => { const e = document.querySelector('#opForm [name=${f.name}]'); const o = [...e.options].find((o) => o.textContent.trim() === ${JSON.stringify(words)}); e.value = o.value; e.dispatchEvent(new Event('change', { bubbles: true })); return true; })()`);
      }
      await waitFor(async () => ((await op())?.cut_direction ?? "zigzag") === value, `Cut direction ${words}`, 20000).catch(() => {});
      await planned();
    };
    const f0 = await field();
    const zig = await cuts();
    const c0 = await cleanPlan();
    const o0 = await op();
    await shot("cut_direction_zigzag");
    check("cut direction: Cut direction in rotary flowline's form, Zigzag or One way, Zigzag at first and not in the project", f0.shown && f0.name === "cut_direction" && f0.value === "zigzag" && f0.options.join() === "Zigzag,One way" && !!o0 && !("cut_direction" in o0), JSON.stringify({ f0, set: o0?.cut_direction }));
    check("cut direction: zigzag planned clean, the tool down for many passes there and back (no stretch one way only)", zig.lines > 1000 && c0 === "clean" && zig.both > 0 && zig.one === 0, JSON.stringify({ zig, c0 }));
    await choose("One way", "one_way");
    const one = await cuts();
    const c1 = await cleanPlan();
    const f1 = await field();
    await shot("cut_direction_one_way");
    check("cut direction: One way clicked: planned again by itself, clean, another program", f1.value === "one_way" && (await op())?.cut_direction === "one_way" && one.lines > 1000 && one.hash !== zig.hash && c1 === "clean", JSON.stringify({ one, zig, c1 }));
    check("cut direction: one way every stretch the tool stays down goes one way along X, with a lift between (ten times the rapids)", one.one > 20 * zig.both && one.both === 0 && one.rapids > 10 * zig.rapids, JSON.stringify({ one, zig }));
    await choose("Zigzag", "zigzag");
    const back = await cuts();
    check("cut direction: Zigzag clicked again: the G-code it had at first, to the line", back.hash === zig.hash && back.lines === zig.lines && back.one === 0, JSON.stringify({ back, zig }));
    await clean("cut direction on twisted blades");
  }
  // ---------------------------------------------------------------- flowline tip lands and end faces
  // (review item C4) a hub with four blades, flat on top, ending 1.5 mm behind its front
  // (web/tests/blade_ends.mjs), its rotary flowline on both blade sides with a 2 mm Y offset typed,
  // opened from a file: Blade tip lands and Wrap the blades' end faces found in its form by their
  // labels, off at first and not written in the project. Each turned on by a click on its label:
  // in the project, planned again by itself into another program, clean, and its new passes in
  // the G-code (over the lands; round the blades' front ends). Both off again: the program it was
  if (want("flowline tip lands and end faces")) {
    const file = join(mkdtempSync(join(tmpdir(), "marcam-c4-")), "blade_ends.marcam.json");
    writeFileSync(file, JSON.stringify(bladeEndsProject()));
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    {
      const doc = await S("DOM.getDocument");
      const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
      await S("DOM.setFileInputFiles", { files: [file], nodeId });
    }
    await waitFor(() => read("!!document.querySelector('#tree .tree-op[data-op=op1]') && document.body.dataset.state !== 'busy'"), "the project opened", 120000 * SLACK);
    await opened();
    const ID = "op1";
    const op = () => read(`JSON.parse(document.getElementById('job').value).setups.flatMap((s) => s.operations).find((o) => o.id === ${JSON.stringify(ID)}) || null`);
    // (its program as written: how many lines, a hash of them, and its feed moves' ball centres
    // (the tool upright: Z + 1 over its tip), turned back by A to the part, on the lands (10.9 mm
    // off the axis or more: the tool's tip on a land 10 off it) and in front of the blades' front
    // ends (X -1.3 to 0.5, within the blade's 0.6 mm half thickness of its middle plane, 5.5 to
    // 10.5 mm off the axis): the new passes. The G-code's X is the part's)
    const program = () => read(`(() => { const p = (window.__marcam.state.result?.programs || []).find((p) => p.name === "flowline"); const g = p?.gcode || ''; let h = 2166136261; for (let i = 0; i < g.length; i++) h = Math.imul(h ^ g.charCodeAt(i), 16777619) >>> 0; const at = { X: 0, Y: 0, Z: 0, A: 0 }; let mode = 0, lands = 0, ends = 0; for (const l of g.split(String.fromCharCode(10))) { const c = l.replace(/\\(.*?\\)|;.*/g, '').toUpperCase(); const gm = c.match(/G0*([0-3])(?![0-9])/); if (gm) mode = +gm[1]; let moved = false; for (const m of c.matchAll(/([XYZA])(-?[0-9.]+)/g)) { at[m[1]] = +m[2]; moved = true; } if (!moved || mode === 0) continue; const a = at.A * Math.PI / 180, y = at.Y, z = at.Z + 1; const [yy, zz] = [y * Math.cos(a) - z * Math.sin(a), y * Math.sin(a) + z * Math.cos(a)]; const r = Math.hypot(yy, zz), t = Math.atan2(zz, yy); const off = Math.min(Math.abs(Math.sin(t)), Math.abs(Math.cos(t))) * r; if (r >= 10.9) lands++; if (at.X >= -1.3 && at.X <= 0.5 && off < 0.6 && r > 5.5 && r < 10.5) ends++; } return { lines: g ? g.split(String.fromCharCode(10)).length : 0, hash: h, lands, ends }; })()`);
    const planned = async () => {
      await settled();
      await waitFor(() => read(`document.body.dataset.state !== 'busy' && document.querySelector('#tree .tree-op[data-op=${ID}] .op-state')?.dataset.state === 'planned'`), "planned", 300000 * SLACK).catch(() => {});
      await settled();
    };
    if (await read(`document.querySelector('#tree .tree-op[data-op=${ID}] .op-state')?.dataset.state === 'paused'`)) await click(`#tree .tree-op[data-op=${ID}] .op-state`);
    await planned();
    const cleanPlan = async () => {
      await click("#tabs button", "^flowline").catch(() => {});
      await sleep(800);
      const lines = await read(`${RESULT_TEXT}.split(String.fromCharCode(10)).filter((l) => /^Verifier|^Gouge check|GOUGE:/i.test(l))`);
      return lines.filter((l) => /^Verifier/.test(l)).length > 0 && lines.filter((l) => /^Verifier/.test(l)).every((l) => /: 0 issues/.test(l)) && !lines.some((l) => /GOUGE:/.test(l)) ? "clean" : lines.join(" | ");
    };
    await click(`#tree .tree-op[data-op=${ID}] .tree-label`);
    await settled();
    // (each option by the label a person reads: the checkbox in it)
    const field = (text) => read(`(() => { const vis = ${VISIBLE}; const lab = [...document.querySelectorAll('#opForm label')].find((l) => l.textContent.trim() === ${JSON.stringify(text)}); const e = lab?.querySelector('input[type=checkbox]'); lab?.scrollIntoView({ block: 'center' }); return { shown: !!e && vis(lab), name: e?.name, checked: !!e?.checked }; })()`);
    const toggle = async (text, name, on) => {
      await field(text);
      await click("#opForm label", `^${text.replace(/'/g, ".")}$`);
      await waitFor(async () => !!(await op())?.[name] === on, `${name} ${on}`, 20000).catch(() => {});
    };
    const replanned = async (from) => {
      await waitFor(async () => (await program()).hash !== from, "planned again", 300000 * SLACK).catch(() => {});
      await planned();
    };
    const TIP = "Blade tip lands", WRAP = "Wrap the blades' end faces";
    const [t0, w0] = [await field(TIP), await field(WRAP)];
    const o0 = await op();
    const g0 = await program();
    const c0 = await cleanPlan();
    await shot("flowline_c4_off");
    check("flowline tip lands and end faces: Blade tip lands and Wrap the blades' end faces in rotary flowline's form, unticked",
      t0.shown && t0.name === "tip_lands" && !t0.checked && w0.shown && w0.name === "wrap_end_faces" && !w0.checked, JSON.stringify({ t0, w0 }));
    check("flowline tip lands and end faces: off, neither is in the project; the operation planned, clean, no pass over the lands or round the blades' front ends",
      !!o0 && !("tip_lands" in o0) && !("wrap_end_faces" in o0) && g0.lines > 100 && c0 === "clean" && g0.lands === 0 && g0.ends === 0, JSON.stringify({ g0, c0 }));
    await toggle(TIP, "tip_lands", true);
    await replanned(g0.hash);
    const t1 = await field(TIP);
    const g1 = await program();
    const c1 = await cleanPlan();
    await shot("flowline_c4_tip_lands");
    check("flowline tip lands and end faces: Blade tip lands ticked: in the project, planned again by itself into another program, clean, passes over the lands",
      (await op())?.tip_lands === true && t1.checked && g1.hash !== g0.hash && c1 === "clean" && g1.lands > 100, JSON.stringify({ t1, g1, c1 }));
    await toggle(WRAP, "wrap_end_faces", true);
    await replanned(g1.hash);
    const w2 = await field(WRAP);
    const g2 = await program();
    const c2 = await cleanPlan();
    await shot("flowline_c4_end_faces");
    check("flowline tip lands and end faces: Wrap the blades' end faces ticked too: in the project, planned again by itself into another program, clean, passes round the blades' front ends",
      (await op())?.wrap_end_faces === true && w2.checked && g2.hash !== g1.hash && c2 === "clean" && g2.lands >= g1.lands && g2.ends > 100, JSON.stringify({ w2, g2, c2 }));
    await toggle(TIP, "tip_lands", false);
    await toggle(WRAP, "wrap_end_faces", false);
    await waitFor(async () => (await program()).hash === g0.hash, "planned again", 300000 * SLACK).catch(() => {});
    await planned();
    const g3 = await program();
    const o3 = await op();
    check("flowline tip lands and end faces: both unticked: the program it was at first, neither in the project", g3.lines === g0.lines && g3.hash === g0.hash && !("tip_lands" in o3) && !("wrap_end_faces" in o3), JSON.stringify({ g0, g3 }));
    await clean("flowline tip lands and end faces");
  }
  // ---------------------------------------------------------------- two-sided tolerance round a square bar
  // (review item C5) a square bar 10 mm across (web/tests/square_bar.mjs), a rotary parallel in rings
  // round it, its points 10 degrees apart, opened from a file: Two-sided tolerance found in its form
  // by its label, off at first and not written in the project. Ticked by a click on its label: in
  // the project, planned again by itself into another, longer program (the moves that stood off the
  // flats split), clean. Unticked: the program it was
  if (want("two-sided tolerance round a square bar")) {
    const file = join(mkdtempSync(join(tmpdir(), "marcam-c5-")), "square_bar.marcam.json");
    writeFileSync(file, JSON.stringify(squareBarProject()));
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    {
      const doc = await S("DOM.getDocument");
      const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
      await S("DOM.setFileInputFiles", { files: [file], nodeId });
    }
    await waitFor(() => read("!!document.querySelector('#tree .tree-op[data-op=op1]') && document.body.dataset.state !== 'busy'"), "the project opened", 120000 * SLACK);
    await opened();
    const ID = "op1";
    const op = () => read(`JSON.parse(document.getElementById('job').value).setups.flatMap((s) => s.operations).find((o) => o.id === ${JSON.stringify(ID)}) || null`);
    const program = () => read(`(() => { const p = (window.__marcam.state.result?.programs || []).find((p) => p.name === "rings"); const g = p?.gcode || ''; let h = 2166136261; for (let i = 0; i < g.length; i++) h = Math.imul(h ^ g.charCodeAt(i), 16777619) >>> 0; return { lines: g ? g.split(String.fromCharCode(10)).length : 0, hash: h }; })()`);
    const planned = async () => {
      await settled();
      await waitFor(() => read(`document.body.dataset.state !== 'busy' && document.querySelector('#tree .tree-op[data-op=${ID}] .op-state')?.dataset.state === 'planned'`), "planned", 300000 * SLACK).catch(() => {});
      await settled();
    };
    if (await read(`document.querySelector('#tree .tree-op[data-op=${ID}] .op-state')?.dataset.state === 'paused'`)) await click(`#tree .tree-op[data-op=${ID}] .op-state`);
    await planned();
    const cleanPlan = async () => {
      await click("#tabs button", "^[Rr]ings").catch(() => {});
      await sleep(800);
      const lines = await read(`${RESULT_TEXT}.split(String.fromCharCode(10)).filter((l) => /^Verifier|^Gouge check|GOUGE:/i.test(l))`);
      return lines.filter((l) => /^Verifier/.test(l)).length > 0 && lines.filter((l) => /^Verifier/.test(l)).every((l) => /: 0 issues/.test(l)) && !lines.some((l) => /GOUGE:/.test(l)) ? "clean" : lines.join(" | ");
    };
    await click(`#tree .tree-op[data-op=${ID}] .tree-label`);
    await settled();
    // (the option by the label a person reads: the checkbox in it)
    const field = (text) => read(`(() => { const vis = ${VISIBLE}; const lab = [...document.querySelectorAll('#opForm label')].find((l) => l.textContent.trim() === ${JSON.stringify(text)}); const e = lab?.querySelector('input[type=checkbox]'); lab?.scrollIntoView({ block: 'center' }); return { shown: !!e && vis(lab), name: e?.name, checked: !!e?.checked }; })()`);
    const toggle = async (text, name, on) => {
      await field(text);
      await click("#opForm label", `^${text.replace(/'/g, ".")}$`);
      await waitFor(async () => !!(await op())?.[name] === on, `${name} ${on}`, 20000).catch(() => {});
    };
    const TWO = "Two-sided tolerance";
    const t0 = await field(TWO);
    const o0 = await op();
    const g0 = await program();
    const c0 = await cleanPlan();
    await shot("rotary_parallel_c5_off");
    check("two-sided tolerance: Two-sided tolerance in rotary parallel's form, unticked", t0.shown && t0.name === "two_sided_tolerance" && !t0.checked, JSON.stringify({ t0 }));
    check("two-sided tolerance: off, it is not in the project; the operation planned, clean",
      !!o0 && !("two_sided_tolerance" in o0) && g0.lines > 100 && c0 === "clean", JSON.stringify({ g0, c0 }));
    await toggle(TWO, "two_sided_tolerance", true);
    await waitFor(async () => (await program()).hash !== g0.hash, "planned again", 300000 * SLACK).catch(() => {});
    await planned();
    const t1 = await field(TWO);
    const g1 = await program();
    const c1 = await cleanPlan();
    await shot("rotary_parallel_c5_two_sided");
    check("two-sided tolerance: ticked: in the project, planned again by itself into another, longer program, clean",
      (await op())?.two_sided_tolerance === true && t1.checked && g1.hash !== g0.hash && g1.lines > g0.lines + 100 && c1 === "clean", JSON.stringify({ t1, g0, g1, c1 }));
    await toggle(TWO, "two_sided_tolerance", false);
    await waitFor(async () => (await program()).hash === g0.hash, "planned again", 300000 * SLACK).catch(() => {});
    await planned();
    const g3 = await program();
    const o3 = await op();
    check("two-sided tolerance: unticked: the program it was at first, not in the project", g3.lines === g0.lines && g3.hash === g0.hash && !("two_sided_tolerance" in o3), JSON.stringify({ g0, g3 }));
    await clean("two-sided tolerance round a square bar");
  }
  if (want("field passes on picked faces")) {
    // (survey items 5 and 6) a patch of the twisted blades picked for a rotary flowline; Passes
    // angle (as before), then morph and geodesic: planned on the picks, clean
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
      await S("DOM.setFileInputFiles", { files: [join(root, "tests", "fixtures", "twisted_blades", "twisted_blades.stl")], nodeId });
    }
    await settled();
    await click("#tree .tree-setup.active [data-act=setup]");
    await settled();
    if (await where("#treeDetails [data-setkind=rotary]")) {
      await click("#treeDetails [data-setkind=rotary]");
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
      await waitFor(() => read("document.body.dataset.state !== 'busy' && [...document.querySelectorAll('#tree .tree-op:not(.off) .op-state')].every((e) => e.dataset.state === 'planned')"), "planned", 300000 * SLACK).catch(() => {});
      await settled();
    };
    const there = await read(`(() => { const s = document.getElementById('treeAddType'); const o = [...s.options].find((o) => o.textContent.trim().startsWith("Rotary flowline")); if (!o) return false; s.value = o.value; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()`);
    if (there) {
      const n0 = await read("document.querySelectorAll('#tree .tree-op').length");
      await click("#treeAdd");
      const lib = await waitFor(() => where("dialog[open] .tp-row", "Ball nose 3\.175 x 22"), "the library", 8000).catch(() => null);
      if (lib) await click("dialog[open] .tp-row", "Ball nose 3\.175 x 22");
      await waitFor(() => read(`document.querySelectorAll('#tree .tree-op').length > ${n0}`), "added", 60000).catch(() => {});
    }
    const op = () => read("JSON.parse(document.getElementById('job').value).setups.flatMap((s) => s.operations).find((o) => o.type === 'rotary_flowline') || null");
    const opId = (await op())?.id;
    const choose = async (name, value) => {
      // (optional fields: folded under the form's More; 2 to 4 choices: a segmented control stands
      // for the select, hidden behind it)
      await read("(() => { const d = document.getElementById('opMore'); if (d && !d.open) d.querySelector('summary').click(); return true; })()");
      await read(`document.querySelector('#opForm [name=${name}]')?.scrollIntoView({ block: 'center' }), true`);
      if (await read(`!!document.querySelector('#opForm [data-seg-for=${name}] [data-seg-val=${JSON.stringify(value)}]')`)) await click(`#opForm [data-seg-for=${name}] [data-seg-val=${JSON.stringify(value)}]`);
      else {
        await click(`#opForm [name=${name}]`);
        await read(`(() => { const e = document.querySelector('#opForm [name=${name}]'); e.value = ${JSON.stringify(value)}; e.dispatchEvent(new Event('change', { bubbles: true })); return true; })()`);
      }
      await waitFor(async () => (await op())?.[name] === value, `${name} ${value}`, 20000).catch(() => {});
    };
    if (await read(`document.querySelector('#tree .tree-op[data-op="${opId}"] .op-state')?.dataset.state === 'paused'`)) await click(`#tree .tree-op[data-op="${opId}"] .op-state`);
    await planned();
    if (!(await read("!!document.getElementById('opForm')"))) await click(`#tree .tree-op[data-op="${opId}"] .tree-label`);
    // a patch picked where the view's middle is
    const toolsSeen = await waitFor(() => where("#surfTools [data-surf=patches]"), "the surface tools", 30000).catch(() => null);
    if (toolsSeen) {
      await read("document.querySelector('#surfTools')?.scrollIntoView({ block: 'center' }), true");
      await click("#surfTools [data-surf=patches]");
      await sleep(1500);
    }
    const [vx, vy, vw, vh] = await viewRect();
    const at = [vx + vw * 0.5, vy + vh * 0.5];
    for (const t of ["mouseMoved", "mousePressed", "mouseReleased"]) await S("Input.dispatchMouseEvent", { type: t, x: at[0], y: at[1], button: t === "mouseMoved" ? "none" : "left", clickCount: t === "mouseMoved" ? 0 : 1 });
    await sleep(1500);
    await planned();
    const picks = await read(`(() => { const o = JSON.parse(document.getElementById('job').value).setups[0].operations.find((o) => o.id === '${opId}'); return [...(o.faces || []), ...(o.geometry || []).flatMap((g) => g.ids || [])].length; })()`);
    const lines = () => read("(() => { const p = window.__marcam.state.result?.programs || []; return p.reduce((n, x) => n + (x.lines || 0), 0); })()");
    const cleanPlan = async () => {
      const out = [];
      for (const t of await read("[...document.querySelectorAll('#tabs button')].map((b) => b.textContent.trim())")) {
        await click("#tabs button", `^${t.replace(/[^A-Za-z0-9]/g, ".")}$`);
        await sleep(800);
        out.push(...(await read(`${RESULT_TEXT}.split(String.fromCharCode(10)).filter((l) => /^Verifier|^Gouge check|GOUGE:|^Error/i.test(l))`)));
      }
      const err = await read("(() => { const e = document.getElementById('error'); return e && e.offsetParent ? e.textContent : ''; })()");
      return !err && out.filter((l) => /^Verifier/.test(l)).length > 0 && out.filter((l) => /^Verifier/.test(l)).every((l) => /: 0 issues/.test(l)) && !out.some((l) => /GOUGE:/.test(l)) ? "clean" : `${err} ${out.join(" | ")}`;
    };
    await read("(() => { const d = document.getElementById('opMore'); if (d && !d.open) d.querySelector('summary').click(); return true; })()");
    // (scrolled to, as a person does: the form is longer than the pane, and fields added to it move this one)
    const field = await read(`(() => { const vis = ${VISIBLE}; const e = document.querySelector('#opForm [name=passes]'); const sg = document.querySelector('#opForm [data-seg-for=passes]'); (sg || e)?.scrollIntoView({ block: 'center' }); return { shown: !!e && (vis(e) || (!!sg && vis(sg))), value: e?.value, options: e ? [...e.options].map((o) => o.textContent.trim()) : [] }; })()`);
    check("field passes: Passes in rotary flowline's form, angle, morph or geodesic, angle at first; a patch picked", field.shown && field.value === "angle" && field.options.join() === "angle,morph,geodesic" && picks > 0, JSON.stringify({ field, picks }));
    const l0 = await lines();
    const c0 = await cleanPlan();
    await shot("field_angle");
    await choose("lean", "smooth");
    await choose("passes", "morph");
    await planned();
    const l1 = await lines();
    const c1 = await cleanPlan();
    await shot("field_morph");
    await choose("passes", "geodesic");
    await planned();
    const l2 = await lines();
    const c2 = await cleanPlan();
    await shot("field_geodesic");
    check("field passes: morph and geodesic planned on the picks by themselves, clean, as angle was", (await op())?.passes === "geodesic" && l1 > 0 && l2 > 0 && c0 === "clean" && c1 === "clean" && c2 === "clean", JSON.stringify({ l0, l1, l2, c0, c1, c2 }));
    await clean("field passes on picked faces");
  }
  // ---------------------------------------------------------------- finish slider
  // (Mar: the finish slider on the other finishing operations) each one added by its name with a
  // ball: the slider of adaptive finishing in its form, about where its stepover (or step down)
  // puts it; dragged with the mouse: what it gives said as it moves, the spacing's own field giving
  // way to it, planned again by itself, longer towards Best finish; the spacing typed: the
  // operation's again. No slider with a flat tool
  if (want("finish slider")) {
    const opened = async (file, kind) => {
      await S("Page.navigate", { url });
      await appUp();
      await sleep(1000);
      await read("(() => { window.confirm = () => true; return true; })()");
      await click("#menuFile > summary");
      await sleep(200);
      await click("#projectNew");
      await settled();
      const doc = await S("DOM.getDocument");
      const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#importStlFile" });
      await S("DOM.setFileInputFiles", { files: [file], nodeId });
      await settled();
      await click("#tree .tree-setup.active [data-act=setup]");
      await settled();
      if (await where(`#treeDetails [data-setkind=${kind}]`)) await click(`#treeDetails [data-setkind=${kind}]`);
      await settled();
      await click("#tree .tree-setup.active [data-act=stock]");
      await settled();
      if (await where("button", "^Fit to part$")) await click("button", "^Fit to part$");
      await settled();
    };
    const planned = async () => {
      await settled();
      await waitFor(() => read("document.body.dataset.state !== 'busy' && [...document.querySelectorAll('#tree .tree-op:not(.off) .op-state')].every((e) => e.dataset.state === 'planned')"), "planned", 240000 * SLACK).catch(() => {});
      await settled();
    };
    const doc = () => read("(() => { const s = JSON.parse(document.getElementById('job').value).setups[0]; return s.operations[s.operations.length - 1]; })()");
    const form = () =>
      read(`(() => { const vis = ${VISIBLE}; const f = document.getElementById('opForm'); const el = f?.querySelector('[data-slider]'); el?.scrollIntoView({ block: 'center' }); const w = el?.closest('.slider-field'); const r = el?.getBoundingClientRect(); const ticks = [...(w?.querySelectorAll('.slider-ticks span') || [])]; return { title: f?.querySelector('.tree-outname')?.textContent || '', shown: !!el && vis(el), value: el ? +el.value : null, rect: r ? [r.left, r.top, r.width, r.height] : null, ticks: ticks.map((e) => e.textContent.trim()).join(), ends: w?.querySelector('.slider-ends')?.innerText.replace(/\\s+/g, ' ').trim() || '', info: w?.querySelector('[data-slider-info]')?.textContent || '', fields: [...(f?.querySelectorAll('[name=stepover],[name=stepover_mm],[name=stepover_deg],[name=step_down],[name=scallop]') || [])].filter((e) => e.getBoundingClientRect().height > 0).map((e) => [e.name, e.value, e.placeholder]), error: f?.querySelector('#opErrors:not(.hidden)')?.textContent || '' }; })()`);
    const toTool = async (re) => {
      const now = await read("document.querySelector('#opForm [name=tool]')?.selectedOptions[0]?.textContent || ''");
      if (new RegExp(re).test(now)) return;
      const got = await read(`(() => { const s = document.querySelector('#opForm [name=tool]'); const o = [...s.options].find((o) => new RegExp(${JSON.stringify(re)}).test(o.textContent)); s.value = o ? o.value : '__add'; s.dispatchEvent(new Event('change', { bubbles: true })); return !!o; })()`);
      if (!got) {
        await waitFor(() => where("dialog[open] .tp-row", re), "the library", 15000).catch(() => null);
        await click("dialog[open] .tp-row", re);
      }
      await planned();
    };
    const add = async (title, tool) => {
      const there = await read(`(() => { const s = document.getElementById('treeAddType'); const o = [...s.options].find((o) => o.textContent.trim().startsWith(${JSON.stringify(title)})); if (!o) return false; s.value = o.value; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()`);
      if (!there) return false;
      const n0 = await read("document.querySelectorAll('#tree .tree-op').length");
      await click("#treeAdd");
      const lib = await waitFor(() => where("dialog[open] .tp-row", tool), "the library", 4000).catch(() => null);
      if (lib) await click("dialog[open] .tp-row", tool);
      await waitFor(() => read(`document.querySelectorAll('#tree .tree-op').length > ${n0}`), "added", 60000).catch(() => {});
      await planned();
      // (Mar: a new flowline came with the flat end mill, no slider) the project's ball, once it has one
      const first = await read("document.querySelector('#opForm [name=tool]')?.selectedOptions[0]?.textContent || ''");
      await toTool(tool);
      return first || "added";
    };
    const dragTo = async (v) => {
      const f = await form();
      const at = (x) => [f.rect[0] + 8 + (f.rect[2] - 16) * x, f.rect[1] + f.rect[3] / 2];
      const [from, to] = [at(f.value), at(v)];
      await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: from[0], y: from[1] });
      await S("Input.dispatchMouseEvent", { type: "mousePressed", x: from[0], y: from[1], button: "left", clickCount: 1 });
      // (slowly: planning starts under the drag)
      for (let i = 1; i <= 16; i++) {
        await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: from[0] + ((to[0] - from[0]) * i) / 16, y: to[1], button: "left", buttons: 1 });
        // (paused on the way, as a person does)
        await sleep(i === 8 ? 1500 : 90);
      }
      const during = await form();
      await S("Input.dispatchMouseEvent", { type: "mouseReleased", x: to[0], y: to[1], button: "left", clickCount: 1 });
      await planned();
      return during;
    };
    // (the planned time said, in seconds)
    const secs = (info) => {
      const m = /planned time (?:(\d+) h ?)?(?:(\d+) min ?)?(?:(\d+(?:\.\d+)?) s)?/.exec(info);
      return m ? 3600 * (m[1] || 0) + 60 * (m[2] || 0) + +(m[3] || 0) : 0;
    };
    const lines = () => read(`${RESULT_TEXT}.split(String.fromCharCode(10)).filter((l) => /^Verifier|GOUGE:/.test(l)).join(' | ')`);
    const spaced = /(stepover|step down) [0-9.]+ mm/;
    const each = async (title, field, name, second) => {
      const ok = await add(title, "Ball nose 3\\.175 x 22");
      if (second) check(`${title} added with the ball nose picked from the library: it comes with the ball, its slider in the form`, /ball/i.test(ok) && !!(await form()).shown, ok);
      const f0 = await form();
      const d0 = await doc();
      await shot(`finish_slider_${name}`);
      check(`${title}: the finish slider in its form, its grades and its ends, the spacing set by hand`, ok && f0.shown && f0.ticks === "5,4,3" && f0.ends === "Best finish Fastest" && /set by hand/.test(f0.info) && d0.finish === undefined, JSON.stringify({ f0, d0 }));
      const during = await dragTo(0.9);
      const f1 = await form();
      const d1 = await doc();
      await shot(`finish_slider_${name}_fast`);
      check(`${title}: dragged towards Fastest: grade 3 and the spacing said as it moves, its field giving way to it, planned again`, Math.abs(during.value - 0.9) < 0.04 && /estimated grade 3/.test(during.info) && spaced.test(during.info) && Math.abs(d1.finish - during.value) < 0.011 && Math.abs(f1.value - during.value) < 0.011 && d1[field] === d0[field] && f1.fields.some((q) => q[0] === field && q[1] === "" && /^[0-9.]+, from Finish$/.test(q[2])) && !f1.error && secs(f1.info) > 0, JSON.stringify({ during, f1, d1 }));
      await dragTo(0.3);
      const f2 = await form();
      const v = await lines();
      await shot(`finish_slider_${name}_best`);
      check(`${title}: dragged towards Best finish: grade 5, longer; clean`, /grade 5/.test(f2.info) && secs(f2.info) > 1.3 * secs(f1.info) && /Verifier: 0 issues/.test(v) && !/GOUGE:/.test(v), JSON.stringify({ f1: f1.info, f2: f2.info, v }));
    };
    const typeIn = async (field, text) => {
      await click(`#opForm input[name=${field}]`);
      await key("a", 2);
      for (const ch of text) await type(ch);
      await key("Tab");
      await planned();
    };
    const off = async () => {
      await read("(() => { const e = [...document.querySelectorAll('#tree .tree-op:not(.off) [data-act=enable]')].pop(); e.scrollIntoView({ block: 'center' }); e.click(); return true; })()");
      await planned();
    };
    await opened(join(root, "tests", "fixtures", "overhang_ledge.stl"), "rotary");
    await each("Rotary parallel (4-axis simultaneous)", "stepover_mm", "rotary_parallel", true);
    // the stepover typed: it is what is cut, the slider about where it puts it
    await typeIn("stepover_mm", "0.35");
    const t1 = await form();
    const td = await doc();
    await shot("finish_slider_typed");
    check("the stepover typed over the slider's: it is the operation's again, the slider about where it puts it", td.finish === undefined && td.stepover_mm === 0.35 && /stepover 0\.35 mm set by hand/.test(t1.info) && t1.value > 0.6 && t1.fields.some((q) => q[0] === "stepover_mm" && q[1] === "0.35"), JSON.stringify({ t1, td }));
    await dragTo(0.5);
    await toTool("Spiral O Metal 3\\.175 x 12");
    const t2 = await form();
    const t2d = await doc();
    await shot("finish_slider_flat");
    check("a flat tool: no finish slider, its own stepover", !t2.shown && t2.fields.some((q) => q[0] === "stepover_mm" && +q[1] > 0) && t2d.finish === undefined, JSON.stringify({ t2, t2d }));
    await clean("the finish slider on the bar");
    await opened(join(root, "tests", "fixtures", "finned_hub.stl"), "rotary");
    await each("Rotary flowline (4-axis simultaneous)", "stepover_mm", "rotary_flowline");
    // (2026-12-19) the lead-in settings, in More: both 0.5; 1 typed stays; 0.1 (under the 0.2 least)
    // is not taken; 0.5 typed back is the engine's own again
    {
      const moreOpen = () => read("!!document.getElementById('opMore')?.open");
      if (!(await moreOpen())) {
        await read("document.querySelector('#opMore summary')?.scrollIntoView({ block: 'center' }), true");
        await click("#opMore summary");
        await waitFor(moreOpen, "More open", 10000).catch(() => {});
      }
      const shown = () => read("(() => { const g = (n) => document.querySelector('#opForm input[name=' + n + ']')?.value; return [g('lead_in_mm'), g('pencil_lead_in_mm')]; })()");
      const leadOf = async () => (await doc()).lead_in_mm;
      const open0 = await moreOpen();
      const v0 = await shown();
      check("rotary flowline: Lead-in and Pencil lead-in in its More fold, both 0.5", open0 && v0[0] === "0.5" && v0[1] === "0.5" && (await leadOf()) === undefined, JSON.stringify({ open0, v0 }));
      await read("document.querySelector('#opForm input[name=lead_in_mm]')?.scrollIntoView({ block: 'center' }), true");
      await typeIn("lead_in_mm", "1");
      const v1 = await shown();
      const l1 = await leadOf();
      check("rotary flowline: Lead-in typed 1 stays 1 and the operation planned again", v1[0] === "1" && l1 === 1, JSON.stringify({ v1, l1 }));
      await typeIn("lead_in_mm", "0.1");
      const v2 = await shown();
      const l2 = await leadOf();
      const e2 = await read("(() => { const e = document.getElementById('error'); return e && e.offsetParent ? e.textContent : ''; })()");
      await shot("lead_in_too_small");
      check("rotary flowline: a Lead-in of 0.1 (under 0.2) is not taken: the operation keeps the 1, or the refusal names it", /lead_in_mm/.test(e2) || l2 === 1, JSON.stringify({ v2, l2, e2 }));
      await typeIn("lead_in_mm", "0.5");
      const v3 = await shown();
      const l3 = await leadOf();
      const e3 = await read("(() => { const e = document.getElementById('error'); return e && e.offsetParent ? e.textContent : ''; })()");
      check("rotary flowline: Lead-in typed back to 0.5: 0.5 shown, no error", v3[0] === "0.5" && (l3 === undefined || l3 === 0.5) && !/lead_in_mm/.test(e3), JSON.stringify({ v3, l3, e3 }));
    }
    await off();
    await each("Rotary wall finishing (4-axis simultaneous)", "step_down", "rotary_wall", true);
    await clean("the finish slider on the hub");
    await opened(join(root, "tests", "fixtures", "dome_grid", "ballnose_dome_grid.stl"), "vise");
    await add("3D roughing", "Spiral O Metal 3\\.175 x 12");
    await each("3D parallel finishing", "stepover", "raster3d");
    await off();
    await each("3D waterline finishing", "step_down", "waterline", true);
    await clean("the finish slider in the vise");
  }
  // ---------------------------------------------------------------- the picked entry hovered
  // (Mar: hovering a picked face or edge listed in an operation's settings highlights it on the
  // part) the bracket's holes drilled and its outline contoured, both from real clicks; each
  // entry hovered with the mouse: its feature amber on the part, nothing else changed
  if (want("a picked entry hovered lights it on the part")) {
    await S("Page.navigate", { url });
    await waitFor(() => read("!!document.getElementById('status') && !/Loading engine/i.test(document.getElementById('status').textContent) && document.body.dataset.state !== 'busy'"), "the app", 120000 * SLACK);
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    {
      const fx = join(root, "tests", "fixtures", "picking");
      const file = join(mkdtempSync(join(tmpdir(), "marcam-hover-")), "bracket.marcam.json");
      const project = JSON.parse(readFileSync(join(fx, "bracket.project.json"), "utf8"));
      writeFileSync(file, JSON.stringify({ format: "marcam-project", version: 1, project, meshes: { "bracket.stl": readFileSync(join(fx, "bracket.stl")).toString("base64") } }));
      const doc = await S("DOM.getDocument");
      const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
      await S("DOM.setFileInputFiles", { files: [file], nodeId });
    }
    await waitFor(() => where("#detected .detected-btn", "^Drill 4"), "the detected holes", 60000);
    await click("#detected .detected-btn", "^Drill 4");
    await waitFor(() => read("document.querySelectorAll('#pickChips .pick-chip').length === 4"), "the holes' entries", 60000);
    const planned = async () => {
      await settled();
      await waitFor(() => read("document.body.dataset.state !== 'busy' && [...document.querySelectorAll('#tree .tree-op:not(.off) .op-state')].every((e) => e.dataset.state === 'planned')"), "planned", 120000 * SLACK).catch(() => {});
      await settled();
    };
    await planned();
    const move = (x, y) => S("Input.dispatchMouseEvent", { type: "mouseMoved", x, y, buttons: 0 });
    const press = async (x, y) => {
      await S("Input.dispatchMouseEvent", { type: "mousePressed", x, y, button: "left", clickCount: 1 });
      await S("Input.dispatchMouseEvent", { type: "mouseReleased", x, y, button: "left", clickCount: 1 });
    };
    // off the entries, still in the panel: the line above them
    const away = async () => {
      const p = await read("(() => { const r = document.getElementById('pickInfo').getBoundingClientRect(); return [r.left + 5, r.top + r.height / 2]; })()");
      await move(p[0], p[1]);
      await sleep(900);
    };
    /** What is amber in the view, and what must not change: the camera (its numbers to 1e-9: the view's
     *  controls work them out again as each frame is drawn, and they came back 1e-14 off on CI), the
     *  panes, the entries. */
    const look = async (tag) => {
      const img = await shot(tag);
      const [x0, y0, w, h] = await viewRect();
      let n = 0, sx = 0, sy = 0;
      for (let y = y0; y < y0 + h; y++)
        for (let x = x0; x < x0 + w; x++) {
          const [r, g, b] = img.at(x, y);
          if (r > 170 && g > 85 && g < 205 && b < 110 && r - b > 90 && r > g + 25) {
            n++;
            sx += x;
            sy += y;
          }
        }
      const still = await read("(() => { const v = window.__marcam.state.three; const r = (e) => { const q = e.getBoundingClientRect(); return [q.left, q.top, q.width, q.height].map(Math.round).join(); }; return JSON.stringify([...[v.camera.position, v.camera.quaternion, v.controls.target].map((x) => x.toArray().map((y) => +y.toFixed(9) + 0)), r(document.getElementById('view3d')), r(document.getElementById('opForm')), [...document.querySelectorAll('#pickChips .pick-chip')].map(r)]); })()");
      return { n, at: n ? [sx / n, sy / n] : null, still };
    };
    const chipAt = (i) => read(`(() => { const e = document.querySelectorAll('#pickChips .pick-chip')[${i}]; if (!e) return null; e.scrollIntoView({ block: 'nearest' }); const r = e.getBoundingClientRect(); return [r.left + 12, r.top + r.height / 2]; })()`);
    const hoverEntry = async (i) => {
      const p = await chipAt(i);
      await move(p[0] - 1, p[1]);
      await move(p[0], p[1]);
      await sleep(900);
    };
    /** Where the entry's feature is on the screen: its faces' middle (the nearest hole is some 100
     *  px away; what is drawn is not centred on it, seen from the side: within 25 px). */
    const centreOf = (i) => read(`(() => { const t = window.__marcam.state.tree, v = window.__marcam.state.three; const id = document.querySelectorAll('#pickChips .pick-chip')[${i}].dataset.chip; const want = new Set(t.pick.list.find((x) => x.id === id).faces); const b = new v.THREE.Box3(); const p = new v.THREE.Vector3(); for (let k = 0; k < t.regions.of.length; k++) if (want.has(t.regions.list[t.regions.of[k]].id)) for (let q = 0; q < 3; q++) b.expandByPoint(p.fromArray(t.regions.tri, 9 * k + 3 * q)); const c = b.getCenter(new v.THREE.Vector3()).project(v.camera); const r = v.renderer.domElement.getBoundingClientRect(); return [r.left + ((c.x + 1) / 2) * r.width, r.top + ((1 - c.y) / 2) * r.height]; })()`);
    await chipAt(3);
    await away();
    const rest = await look("hover_rest");
    /** What is not as it was, named (the check's answer says which, not only that). */
    const moved = (still) => {
      const a = JSON.parse(rest.still), b = JSON.parse(still);
      return ["camera", "camera turn", "target", "view", "form", "entries"].filter((_, i) => JSON.stringify(a[i]) !== JSON.stringify(b[i])).map((w) => { const i = ["camera", "camera turn", "target", "view", "form", "entries"].indexOf(w); return `${w} ${JSON.stringify(a[i])} -> ${JSON.stringify(b[i])}`; });
    };
    const seen = [];
    for (let i = 0; i < 4; i++) {
      await hoverEntry(i);
      const s = await look(`hover_hole_${i}`);
      const c = await centreOf(i);
      seen.push({ more: s.n - rest.n, off: s.at ? Math.round(Math.hypot(s.at[0] - c[0], s.at[1] - c[1])) : null, same: s.still === rest.still, moved: moved(s.still), at: s.at?.map(Math.round) });
    }
    check("hovering each hole's entry lights that hole on the part, and only that one (amber, where the hole is)", seen.every((s) => s.more >= 40 && s.off <= 25) && new Set(seen.map((s) => String(s.at))).size === 4, JSON.stringify({ rest: rest.n, seen }));
    check("hovering the entries moves nothing: the camera, the view, the form and the entries as they were", seen.every((s) => s.same), JSON.stringify(seen.map((s) => (s.same ? true : s.moved))));
    // held on one: lit all the while
    await hoverEntry(1);
    const held = [];
    for (let i = 0; i < 8; i++) {
      await sleep(150);
      held.push((await look("hover_held")).n);
    }
    check("held on an entry: lit all the while, no flicker", Math.min(...held) >= rest.n + 40 && Math.max(...held) - Math.min(...held) <= 0.1 * Math.max(...held), held.join());
    await away();
    const off = await look("hover_off");
    check("the pointer off the entry: the part as it was", off.n === rest.n && off.still === rest.still, JSON.stringify({ rest: rest.n, off: off.n, moved: moved(off.still) }));
    // from an entry straight into the 3D view (out of the panel): out too
    await hoverEntry(0);
    const [vx, vy, vw, vh] = await viewRect();
    await move(vx + vw - 40, vy + vh * 0.5);
    await sleep(900);
    const inView = await look("hover_into_view");
    check("the pointer gone from the panel to the 3D view: out", inView.n === rest.n, JSON.stringify({ rest: rest.n, n: inView.n }));
    // the hovered entry removed with its ×: out with it
    await hoverEntry(3);
    const x3 = await read("(() => { const r = document.querySelectorAll('#pickChips .pick-chip')[3].querySelector('[data-unpick]').getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2]; })()");
    await move(x3[0], x3[1]);
    await sleep(300);
    const gone = await read("document.querySelectorAll('#pickChips .pick-chip')[3].dataset.chip");
    const litThen = await read("window.__marcam.state.three.scene.children.map((c) => c.userData.lit).filter(Boolean)");
    await press(x3[0], x3[1]);
    await waitFor(() => read("document.querySelectorAll('#pickChips .pick-chip').length === 3"), "the entry removed", 20000);
    await planned();
    await sleep(600);
    const litNow = await read("window.__marcam.state.three.scene.children.map((c) => c.userData.lit).filter(Boolean)");
    check("the hovered entry removed with its ×: not lit any more", litThen.join() === gone && !litNow.includes(gone), JSON.stringify({ gone, litThen, litNow }));
    // an edge: a contour, its edge loop clicked on the part
    await read("(() => { const s = document.getElementById('treeAddType'); s.value = 'contour'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#treeAdd");
    const lib = await waitFor(() => where("dialog[open] .tp-row"), "the library", 4000).catch(() => null);
    if (lib) await click("dialog[open] .tp-row");
    await waitFor(() => read("window.__marcam.state.tree.pick?.mode.kinds.includes('edge_loop') && !!window.__marcam.state.tree.pickMesh"), "picking for the contour", 60000);
    await sleep(800);
    // (a point of the bracket's top face that really is what is under the pointer)
    const top = await read("(() => { const t = window.__marcam.state.tree, v = window.__marcam.state.three; const el = v.renderer.domElement, r = el.getBoundingClientRect(); const ray = new v.THREE.Raycaster(); const target = t.pick.list.find((x) => x.kind === 'edge_loop' && x.data.side === 'outside' && x.data.up); if (!target) return null; const want = new Set(target.faces); for (let k = 0; k < t.regions.of.length; k++) { if (!want.has(t.regions.list[t.regions.of[k]].id)) continue; const c = new v.THREE.Vector3(...[0, 1, 2].map((d) => (t.regions.tri[9 * k + d] + t.regions.tri[9 * k + 3 + d] + t.regions.tri[9 * k + 6 + d]) / 3)).project(v.camera); ray.setFromCamera(new v.THREE.Vector2(c.x, c.y), v.camera); const hit = ray.intersectObject(t.pickMesh)[0]; const px = r.left + ((c.x + 1) / 2) * r.width, py = r.top + ((1 - c.y) / 2) * r.height; if (hit && want.has(t.regions.list[t.regions.of[hit.faceIndex]].id) && document.elementFromPoint(px, py) === el) return [px, py]; } return null; })()");
    await move(top[0], top[1]);
    await press(top[0], top[1]);
    await waitFor(() => where("#pickChips .pick-chip", "Edge loop"), "the edge's entry", 60000);
    await planned();
    await chipAt(0);
    await away();
    const edgeRest = await look("hover_edge_rest");
    await hoverEntry(0);
    const edge = await look("hover_edge");
    // (the lit edge lies on the picked loop: its box is the loop's, at the loop's Z)
    const fit = await read("(() => { const t = window.__marcam.state.tree, v = window.__marcam.state.three; const g = v.scene.children.find((c) => c.userData.lit); if (!g) return null; const x = t.pick.list.find((y) => y.id === g.userData.lit); const b = new v.THREE.Box3().setFromObject(g); const xs = x.data.path.map((p) => p[0]), ys = x.data.path.map((p) => p[1]); const want = [Math.min(...xs), Math.min(...ys), x.data.z, Math.max(...xs), Math.max(...ys), x.data.z]; return Math.max(...[...b.min.toArray(), ...b.max.toArray()].map((q, i) => Math.abs(q - want[i]))); })()");
    check("hovering an edge's entry lights the edge on the part", edge.n > edgeRest.n + 60 && edge.still === edgeRest.still && fit != null && fit < 0.8, JSON.stringify({ rest: edgeRest.n, lit: edge.n, fit }));
    await away();
    const edgeOff = await look("hover_edge_off");
    check("the pointer off the edge's entry: the part as it was", edgeOff.n === edgeRest.n && edgeOff.still === edgeRest.still, JSON.stringify({ rest: edgeRest.n, off: edgeOff.n }));
    await key("Escape");
  }
  // ---------------------------------------------------------------- walls picked for a contour
  // (Mar, 2026-12-14: "there is no way to mill these walls. I should be able to select them with a
  // contour path"; then the walls inside the pocket, "a simple contour like path that just traces the
  // wall and cuts them with the side of the mill") a bin like Mar's Gridfinity one, open side up: a
  // contour added, its outer wall clicked on the part, then the pocket's wall; each an entry, the
  // contour planned round them, no error. With Mar's own projects (fixtures-local) the same on his bin.
  if (want("walls picked for a contour")) {
    const planned = async () => {
      await settled();
      await waitFor(() => read("document.body.dataset.state !== 'busy' && [...document.querySelectorAll('#tree .tree-op:not(.off) .op-state')].every((e) => e.dataset.state === 'planned')"), "planned", 120000 * SLACK).catch(() => {});
      await settled();
    };
    const openFile = async (file) => {
      await S("Page.navigate", { url });
      await waitFor(() => read("!!document.getElementById('status') && !/Loading engine/i.test(document.getElementById('status').textContent) && document.body.dataset.state !== 'busy'"), "the app", 120000 * SLACK);
      await sleep(1000);
      await read("(() => { window.confirm = () => true; return true; })()");
      const doc = await S("DOM.getDocument");
      const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
      await S("DOM.setFileInputFiles", { files: [file], nodeId });
      await waitFor(() => read("document.querySelectorAll('#tree .tree-op, #tree .tree-setup').length > 0 && document.body.dataset.state !== 'busy'"), "the project", 60000);
      await settled();
    };
    /** A contour added from the tree's add row (its tool, if the library asks), picking on. */
    const addContour = async () => {
      await read("(() => { const s = document.getElementById('treeAddType'); s.value = 'contour'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
      await click("#treeAdd");
      const lib = await waitFor(() => where("dialog[open] .tp-row"), "the library", 4000).catch(() => null);
      if (lib) await click("dialog[open] .tp-row");
      await waitFor(() => read("window.__marcam.state.tree.pick?.mode.kinds.includes('wall') && !!window.__marcam.state.tree.pickMesh"), "picking for the contour", 60000);
      await sleep(800);
    };
    /** The wall `pred` picks clicked on the part, as a person clicks it; its entry and the plan. */
    const pickWall = async (pred, tag) => {
      const at = await read(faceAt(pred));
      if (!at) return { at: null };
      const n = await read("document.querySelectorAll('#pickChips .pick-chip').length");
      await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: at[0], y: at[1] });
      await sleep(300);
      const hover = await read("document.getElementById('pickInfo')?.textContent || ''");
      await S("Input.dispatchMouseEvent", { type: "mousePressed", x: at[0], y: at[1], button: "left", clickCount: 1 });
      await S("Input.dispatchMouseEvent", { type: "mouseReleased", x: at[0], y: at[1], button: "left", clickCount: 1 });
      await waitFor(() => read(`document.querySelectorAll('#pickChips .pick-chip').length > ${n}`), "the wall's entry", 60000).catch(() => {});
      await planned();
      await sleep(1500);
      await shot(tag);
      return { at, hover, ...JSON.parse(await read("JSON.stringify({ chips: [...document.querySelectorAll('#pickChips .pick-chip')].map((e) => e.textContent.replace('×', '').trim()), notes: document.getElementById('pickNotes')?.textContent || '', state: [...document.querySelectorAll('#tree .tree-op.selected .op-state, #tree .tree-op .op-state')].map((e) => e.dataset.state).pop() || '', error: [document.getElementById('error'), document.getElementById('opErrors')].map((e) => e && !e.classList.contains('hidden') ? e.textContent.trim() : '').join('') })")) };
    };
    const fx = join(root, "tests", "fixtures", "walls");
    const file = join(mkdtempSync(join(tmpdir(), "marcam-walls-")), "bin.marcam.json");
    const project = JSON.parse(readFileSync(join(fx, "bin.project.json"), "utf8"));
    writeFileSync(file, JSON.stringify({ format: "marcam-project", version: 1, project, meshes: { "bin.stl": readFileSync(join(fx, "bin.stl")).toString("base64") } }));
    await openFile(file);
    await addContour();
    // (Mar: "detect the edges / contours and add them to the pick list") the walls found, listed
    // ready to pick before any is clicked: outer first
    const foundOf = () => read("JSON.stringify([...document.querySelectorAll('#pickFound .pick-found')].map((e) => e.textContent.trim()))").then(JSON.parse);
    const found0 = await foundOf();
    await shot("walls_found_listed");
    check("walls: the bin's three walls listed as found, ready to pick, the outer first", found0.length === 3 && /^\+ Wall Z4\.75\.\.25\.00 \(outer/.test(found0[0]) && found0.some((f) => /\(inner/.test(f)), JSON.stringify(found0));
    const outer = await pickWall("(x) => x.kind === 'wall' && x.data.side === 'outside' && x.data.top > 20", "walls_outer_picked");
    check("walls: the bin's outer wall clicked for a contour: picked (its entry), planned round it, no error", !!outer.at && outer.chips.some((c) => /^Wall Z4\.75\.\.25\.00 \(outer/.test(c)) && outer.state === "planned" && !outer.error, JSON.stringify(outer));
    // (Mar: "circle around the wall in a spiral") picking the wall turned Spiral on, in its form
    const spiral = await read("(() => { const e = document.querySelector('#tree form input[name=spiral]'); return e ? e.checked : null; })()");
    check("walls: picking the wall turned the contour's Spiral on", spiral === true, String(spiral));
    const inner = await pickWall("(x) => x.kind === 'wall' && x.data.side === 'inside'", "walls_inner_picked");
    check("walls: the pocket's wall clicked too: both picked, planned, no error", !!inner.at && inner.chips.length === 2 && inner.chips.some((c) => /^Wall Z6\.50\.\.25\.00 \(inner/.test(c)) && inner.state === "planned" && !inner.error, JSON.stringify(inner));
    // the toolpath drawn round the outer wall and in the pocket: the contour's lines in the view
    const drawn = await read("(() => { const v = window.__marcam.state.three; let n = 0; v.scene.traverse((o) => { if ((o.isLine || o.isLineSegments) && o.visible && o.geometry?.attributes?.position) n += o.geometry.attributes.position.count; }); return n; })()");
    check("walls: the contour's toolpath is drawn", drawn > 100, String(drawn));
    // the one left listed (the band under the foot) picked from the list: a third entry, planned
    const found1 = await foundOf();
    await click("#pickFound .pick-found");
    await waitFor(() => read("document.querySelectorAll('#pickChips .pick-chip').length === 3"), "the third entry", 60000).catch(() => {});
    await planned();
    await shot("walls_found_picked");
    const third = JSON.parse(await read("JSON.stringify({ chips: document.querySelectorAll('#pickChips .pick-chip').length, found: document.querySelectorAll('#pickFound .pick-found').length, error: [document.getElementById('error'), document.getElementById('opErrors')].map((e) => e && !e.classList.contains('hidden') ? e.textContent.trim() : '').join('') })"));
    check("walls: the wall left in the found list picked from it: three entries, none left listed, no error", found1.length === 1 && third.chips === 3 && third.found === 0 && !third.error, JSON.stringify({ found1, third }));
    await key("Escape");
    // Mar's own bin (skipped without it): its outer walls, then (the bin turned over) its pocket's
    const local = process.env.MARCAM_FIXTURES_LOCAL || join(root, "..", "fixtures-local");
    for (const [name, setupName, pred, label] of [
      ["wood-gridfinity-bin-2.marcam", null, "(x) => x.kind === 'wall' && x.data.side === 'outside' && x.data.top - x.data.bottom > 12", "outer"],
      ["wood-gridfinity-bin-5.marcam", "Setup 2", "(x) => x.kind === 'wall' && x.data.side === 'inside' && x.data.top - x.data.bottom > 12", "inner"],
    ]) {
      const f = join(local, "gridfinity", name);
      if (!existsSync(f)) {
        console.log(`      (skipped: no ${f})`);
        continue;
      }
      await openFile(f);
      if (setupName) {
        await click("#tree .tree-setuphead .tree-label[data-act=setup]", `^${setupName}`);
        await settled();
      }
      await addContour();
      const got = await pickWall(pred, `walls_mars_${label}`);
      check(`walls: Mar's bin (${name}): its ${label} wall clicked for a contour, picked and planned, no error`, !!got.at && got.chips.some((c) => /^Wall /.test(c)) && got.state === "planned" && !got.error, JSON.stringify(got));
      await key("Escape");
    }
  }
}
