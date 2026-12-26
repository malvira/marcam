// usereye: custom toolpaths and NC: a custom toolpath, import nc, unsupported G code; facing to the
// stock's edge, the part shaded smoothly, under an overhang.
// Run by web/tests/usereye.mjs, in its order (after the views before it); the harness (the browser,
// check, shot, want, SECTION_S, the options) is ./common.mjs. The helpers it takes from the views
// before it come in `shared`.

import { spawnSync } from "node:child_process";
import { existsSync, mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { sleep, waitFor } from "../harness.mjs";
import { S, SLACK, SUMMARY_LINES, VISIBLE, appUp, check, clean, click, drag, events, key, partDrawn, read, root, shot,
  testsDir, type, url, viewRect, want, where } from "./common.mjs";

export default async function (shared) {
  const { settled } = shared;
  // ---------------------------------------------------------------- a custom toolpath
  // (Mar: "full custom toolpaths ... user generated gcode via python or similar") the plate:
  // Custom toolpath (G-code) added, a .nc made by a small Python script chosen in its form,
  // its lines read (what it can't read listed), its path on the screen, then simulated
  if (want("a custom toolpath")) {
    const nc = join(mkdtempSync(join(tmpdir(), "marcam-custom-")), "custom_slot.nc");
    const py = spawnSync(process.env.PYTHON || (process.platform === "win32" ? "python" : "python3"), [join(testsDir, "fixtures", "custom_slot.py"), nc], { encoding: "utf8" });
    if (py.status !== 0) throw new Error(`the custom toolpath's Python fixture: ${py.stderr || py.error}`);
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; const s = document.getElementById('example'); s.value = 'plate'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#loadExample");
    await settled();
    const offered = await read("[...document.getElementById('treeAddType').options].some((o) => o.value === 'custom' && /Custom toolpath/.test(o.textContent))");
    check("a custom toolpath: the operation picker offers \"Custom toolpath (G-code)\"", offered);
    await read("(() => { const s = document.getElementById('treeAddType'); s.value = 'custom'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    const tabs0 = await read("JSON.stringify([...document.querySelectorAll('#tabs button')].map((b) => b.textContent))");
    await click("#treeAdd");
    const lib = await waitFor(() => where("dialog[open] .tp-row", "3\\.175"), "the library", 15000).catch(() => null);
    if (lib) await click("dialog[open] .tp-row", "3\\.175");
    await waitFor(() => where("#opForm [name=gcode]"), "the custom toolpath's form", 60000);
    await settled();
    // the program chosen as a file, as a person does (its file button)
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
    await click("#opForm label.filebtn", "G-code file");
    const fc = await Promise.race([chooser, sleep(10000).then(() => null)]);
    if (!fc) throw new Error("a custom toolpath: no file chooser from its G-code file button");
    await S("DOM.setFileInputFiles", { files: [nc], backendNodeId: fc.backendNodeId });
    await waitFor(() => read("/feed moves read/.test(document.getElementById('gcodeLines')?.textContent || '')"), "the program read", 60000).catch(() => {});
    await settled();
    const lines = await read("document.getElementById('gcodeLines')?.textContent || ''");
    const prog = await read(`(() => { const vis = ${VISIBLE}; const d = JSON.parse(document.getElementById('job').value); const op = d.setups[0].operations.find((o) => o.type === 'custom'); return { op: !!op, lines: (op?.gcode || '').split('\\n').length, tabs: [...document.querySelectorAll('#tabs button')].filter((b) => vis(b)).map((b) => b.textContent), error: vis(document.getElementById('error')) ? document.getElementById('error').textContent : '' }; })()`);
    check("a custom toolpath: the .nc from a Python script chosen in its form: read (its feed moves counted, nothing it couldn't read), in the project, planned",
      /\d+ feed moves read/.test(lines) && /0 errors/.test(lines) && prog.op && prog.lines > 20 && prog.tabs.some((t) => /OK|issue/.test(t)) && !prog.error, `${lines.slice(0, 160)} | ${JSON.stringify(prog)} | before ${tabs0}`);
    // its path on the screen: the blue of its cuts where the slot and the pocket are, seen in
    // the stock they cut (its Simulated stock toggle on, as a person turns it on to look: the
    // toggles are remembered from section to section, and under the bare stock's see-through
    // box a cut 0.5 mm down is drawn pale, not blue)
    const simOn0 = await read("[...document.querySelectorAll('.view-toggles button')].find((b) => /Simulated stock/.test(b.title))?.getAttribute('aria-pressed') === 'true'");
    if (!simOn0) {
      await click(".view-toggles button[title^='Simulated stock']");
      await waitFor(() => read("/Simulated stock:/.test(document.getElementById('summary').textContent)"), "the simulation", 180000 * SLACK).catch(() => {});
      await settled();
    }
    await read("window.__marcam.setView('top', {})");
    await sleep(1200);
    const vr = await viewRect();
    const img = await shot("custom_toolpath_path");
    const at = (x, y) => read(`(() => { const v = window.__marcam.state.three; const p = new v.THREE.Vector3(${x}, ${y}, -0.5).project(v.camera); const r = v.renderer.domElement.getBoundingClientRect(); return [r.left + (p.x + 1) / 2 * r.width, r.top + (1 - p.y) / 2 * r.height]; })()`);
    const blueNear = async (x, y) => {
      const [px, py2] = await at(x, y);
      let n = 0;
      for (let dy = -8; dy <= 8; dy++)
        for (let dx = -8; dx <= 8; dx++) {
          const q = img.at(Math.round(px + dx), Math.round(py2 + dy));
          if (q && q[2] > 120 && q[2] > q[0] + 40) n++;
        }
      return n;
    };
    const onSlot = await blueNear(20, 8), inPocket = await blueNear(44, 24);
    check("a custom toolpath: its path on the screen (its cuts drawn at the slot and in the pocket)", onSlot > 3 && inPocket > 3, JSON.stringify({ onSlot, inPocket, view: vr }));
    // (its program's rows: the estimated time and the verifier's, for the program it is in)
    const rows = await read(`(() => { const vis = ${VISIBLE}; const t = ${SUMMARY_LINES}; return { time: t.filter((x) => /^Estimated time: /.test(x)).sort((a, b) => a.length - b.length)[0] || '', verifier: t.find((x) => /^Verifier: /.test(x)) || '', tree: [...document.querySelectorAll('#tree .tree-op')].map((e) => e.textContent).find((x) => /Custom/.test(x))?.replace(/\\s+/g, ' ').slice(0, 80) || '' }; })()`);
    check("a custom toolpath: its estimated time and the verifier's line shown, its time in the tree", /Estimated time: .*\d/.test(rows.time) && /Verifier: /.test(rows.verifier) && /\d+ (s|min)/.test(rows.tree), JSON.stringify(rows));
    // simulated: the stock as the program leaves it, on the screen (the view's Simulated stock
    // toggle on, as a person does)
    // (left on by a section before: off, then on, as a person does to see it again)
    const simState = await read("(() => { const b = [...document.querySelectorAll('.view-toggles button')].find((b) => /Simulated stock/.test(b.title)); const r = b.getBoundingClientRect(); return { on: b.getAttribute('aria-pressed') === 'true', at: [r.left + r.width / 2, r.top + r.height / 2] }; })()");
    const simToggle = simState.at;
    if (simState.on) {
      await drag(simToggle, simToggle, 1);
      await settled();
    }
    await drag(simToggle, simToggle, 1);
    await waitFor(() => read("/Simulated stock:/.test(document.getElementById('summary').textContent)"), "the simulation", 180000 * SLACK).catch(() => {});
    await settled();
    const sim = await read(`(() => { const vis = ${VISIBLE}; return { status: document.getElementById('status').textContent.slice(0, 80), summary: [...document.querySelectorAll('#summary *')].filter((e) => vis(e)).map((e) => e.textContent).find((t) => /Simulated stock/.test(t))?.slice(0, 120) || '' }; })()`);
    await shot("custom_toolpath_simulated");
    check("a custom toolpath: simulated, the stock it leaves on the screen", /Simulated stock:/.test(sim.summary), JSON.stringify(sim));
    // (Mar: "this operation colored the wrong thing on the stock": a cut at a column's top
    // tinted its whole side down to the vise) the block's front face near its bottom, never
    // cut there: the stock's own colour, not an operation's
    {
      await read("window.__marcam.setView('iso', {})");
      await sleep(1500);
      const face = await read("(async () => { const st = window.__marcam.state, v = st.three; const sb = (await window.__marcam.engine('setupFrame', st.tree.doc, { setup: st.tree.setup })).result.stock_box; const r = v.renderer.domElement.getBoundingClientRect(); const pts = []; for (const f of [0.3, 0.5, 0.7]) { const p = new v.THREE.Vector3(sb.min[0] + (sb.max[0] - sb.min[0]) * f, sb.min[1], sb.min[2] + 1).project(v.camera); pts.push([r.left + (p.x + 1) / 2 * r.width, r.top + (1 - p.y) / 2 * r.height]); } const ops = st.tree.doc.setups[0].operations; const PAL = ['#3b82f6', '#f59e0b', '#10b981', '#ef4444', '#a855f7', '#14b8a6', '#e11d48', '#84cc16']; return { pts, hexes: ops.map((o, i) => o.color || PAL[i % PAL.length]) }; })()");
      const img = await shot("sim_sides_uncut");
      const hs = ([r, g, b]) => { const mx = Math.max(r, g, b), d = mx - Math.min(r, g, b); if (!d) return [0, 0]; const h = mx === r ? ((g - b) / d) % 6 : mx === g ? (b - r) / d + 2 : (r - g) / d + 4; return [(h * 60 + 360) % 360, d / mx]; };
      const opHues = face.hexes.map((x) => hs([1, 3, 5].map((k) => parseInt(x.slice(k, k + 2), 16)))).filter(([, s]) => s > 0.5).map(([h]) => h);
      const hits = face.pts.map(([x, y]) => { const q = img.at(Math.round(x), Math.round(y)); const [h, s] = hs(q); return { q, op: s > 0.45 && opHues.some((h0) => Math.min(Math.abs(h - h0), 360 - Math.abs(h - h0)) < 15 && Math.abs(h - 210) > 25) }; });
      check("the simulated block: its sides below the cuts in the stock's own colour (an operation's colour only where it cut)", hits.every((h) => !h.op), JSON.stringify({ hits, face }));
    }
    // (left as it was)
    if (!simState.on) await drag(simToggle, simToggle, 1);
    await clean("a custom toolpath");
  }
  // ---------------------------------------------------------------- import nc
  // (Mar: "marcam should have the ability to import .nc files ... an op called import nc; the
  // imported nc would use the same tool indexes as is in the marcam project, and the stock in
  // the project") the plate (its tools are T1, T3 and T4): Import NC picked from the operation
  // list, a .nc with a slot cut by T1 and a line by T4 chosen in its form: its tools shown as the
  // project's, its path on the screen in the project's stock, its tool changes in the NC
  if (want("import nc")) {
    const dir = mkdtempSync(join(tmpdir(), "marcam-import-nc-"));
    const nc = join(dir, "two_tools.nc");
    writeFileSync(nc, "%\n(a program from another CAM)\nG21 G90 G17\nT1 M6\nS12000 M3\nG0 X10 Y10 Z5\nG1 Z-1 F60\nG1 X40 F400\nG0 Z5\nT4 M6\nS12000 M3\nG0 X10 Y30 Z5\nG1 Z-0.5 F60\nG1 X40 F400\nG0 Z5\nM5\nM30\n%\n");
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; const s = document.getElementById('example'); s.value = 'plate'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#loadExample");
    await settled();
    const offered = await read("[...document.getElementById('treeAddType').options].some((o) => o.value === 'import_nc' && /Import NC/.test(o.textContent))");
    check("import nc: the operation picker offers \"Import NC\"", offered);
    await read("(() => { const s = document.getElementById('treeAddType'); s.value = 'import_nc'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#treeAdd");
    const lib = await waitFor(() => where("dialog[open] .tp-row", "3\\.175"), "the library", 15000).catch(() => null);
    if (lib) await click("dialog[open] .tp-row", "3\\.175");
    await waitFor(() => where("#opForm [name=gcode]"), "the import's form", 60000);
    await settled();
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
    await click("#opForm label.filebtn", "G-code file");
    const fc = await Promise.race([chooser, sleep(10000).then(() => null)]);
    if (!fc) throw new Error("import nc: no file chooser from its file button");
    await S("DOM.setFileInputFiles", { files: [nc], backendNodeId: fc.backendNodeId });
    await waitFor(() => read("/feed moves read/.test(document.getElementById('gcodeLines')?.textContent || '')"), "the program read", 60000).catch(() => {});
    // (the import went into the plate's last program, the dome's: its tab opened, as a person does)
    await read("(() => { document.querySelectorAll('#tabs button')[1]?.click(); return true; })()");
    await sleep(1500);
    await waitFor(() => read("window.__marcam.planIdle() && document.body.dataset.state !== 'busy' && /T4 M6/.test(document.getElementById('gcode').value)"), "planned", 60000 * SLACK).catch(() => {});
    await settled();
    const lines = await read("document.getElementById('gcodeLines')?.textContent || ''");
    await read("(() => { document.querySelectorAll('#tabs button')[1]?.click(); return true; })()");
    await sleep(2500);
    const prog = await read(`(() => { const vis = ${VISIBLE}; const d = JSON.parse(document.getElementById('job').value); const op = d.setups[0].operations.find((o) => o.type === 'import_nc'); const nc = document.getElementById('gcode').value; return { op: !!op, tool: op?.tool, lines: (op?.gcode || '').split('\\n').length, changes: [...nc.matchAll(/^T(\\d+) M6/gm)].map((m) => +m[1]), title: nc.split('\\n').slice(0, 3).join(' | ').slice(0, 160), tLines: nc.split('\\n').filter((l) => /^T\\d|M6/.test(l)).join(' | ').slice(0, 300), sel: document.querySelector('#tabs [aria-selected=true]')?.textContent,  active: [...document.querySelectorAll('#tabs button')].map((b) => b.className + ':' + b.textContent).join(','), error: vis(document.getElementById('error')) ? document.getElementById('error').textContent : '' }; })()`);
    check("import nc: the .nc chosen in its form: read, its tools shown as the project's (T1 and T4, by number), in the project, starting with its own first tool",
      /\d+ feed moves read/.test(lines) && /0 errors/.test(lines) && /T1 · /.test(lines) && /T4 · /.test(lines) && !/is not one of the project/.test(lines) && prog.op && prog.tool === 1 && prog.lines > 10 && !prog.error, `${lines.slice(0, 220)} | ${JSON.stringify(prog)}`);
    check("import nc: its tool changes are in the posted NC, the project's tools by number, T4 in the middle of the operation", prog.changes.includes(1) && prog.changes.includes(4) && prog.changes.indexOf(1) < prog.changes.indexOf(4), JSON.stringify(prog));
    // its path on the screen, in the project's stock (the simulated stock on, as a person looks)
    const simOn0 = await read("[...document.querySelectorAll('.view-toggles button')].find((b) => /Simulated stock/.test(b.title))?.getAttribute('aria-pressed') === 'true'");
    if (!simOn0) {
      await click(".view-toggles button[title^='Simulated stock']");
      await waitFor(() => read("/Simulated stock:/.test(document.getElementById('summary').textContent)"), "the simulation", 180000 * SLACK).catch(() => {});
      await settled();
    }
    await read("window.__marcam.setView('top', {})");
    await sleep(1200);
    const img = await shot("import_nc_path");
    const at = (x, y) => read(`(() => { const v = window.__marcam.state.three; const p = new v.THREE.Vector3(${x}, ${y}, -0.5).project(v.camera); const r = v.renderer.domElement.getBoundingClientRect(); return [r.left + (p.x + 1) / 2 * r.width, r.top + (1 - p.y) / 2 * r.height]; })()`);
    const blueNear = async (x, y) => {
      const [px, py2] = await at(x, y);
      let n = 0;
      for (let dy = -8; dy <= 8; dy++)
        for (let dx = -8; dx <= 8; dx++) {
          const q = img.at(Math.round(px + dx), Math.round(py2 + dy));
          if (q && q[2] > 120 && q[2] > q[0] + 40) n++;
        }
      return n;
    };
    const slot = await blueNear(25, 10), line = await blueNear(25, 30);
    check("import nc: its path on the screen, in the project's stock (T1's slot and T4's line)", slot > 3 && line > 3, JSON.stringify({ slot, line }));
    if (!simOn0) await click(".view-toggles button[title^='Simulated stock']");
    await clean("import nc");
  }
  // ---------------------------------------------------------------- a custom program's unsupported G code
  // (Mar: a user-eye check of the reader's warning before merge) the plate: a custom toolpath
  // added, a small program with a drilling cycle (G81) pasted into its form as a person pastes
  // it; its line list says the cycle's line, that the program is not read from it on, and
  // counts only the feed moves before it (the cycle's next hole is not taken for a move)
  if (want("a custom program's unsupported G code")) {
    const program = ["(a slot, then a drilling cycle)", "G21 G90 G17", "T1 M6", "S12000 M3", "G0 X8 Y8 Z5", "G1 Z-1 F60", "G1 X30 F400", "G0 Z5", "G81 X40 Y20 Z-2 R2 F60", "X44 Y24", "G80", "G0 Z5", "M5", "M30"].join("\n");
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; const s = document.getElementById('example'); s.value = 'plate'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#loadExample");
    await settled();
    await read("(() => { const s = document.getElementById('treeAddType'); s.value = 'custom'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#treeAdd");
    const lib = await waitFor(() => where("dialog[open] .tp-row", "3\\.175"), "the library", 15000).catch(() => null);
    if (lib) await click("dialog[open] .tp-row", "3\\.175");
    await waitFor(() => where("#opForm [name=gcode]"), "the custom toolpath's form", 60000);
    await settled();
    // pasted: a click in its box, the text put in at the caret, Tab out of it
    await click("#opForm [name=gcode]");
    await S("Input.insertText", { text: program });
    await key("Tab");
    await waitFor(() => read("/feed moves? read/.test(document.getElementById('gcodeLines')?.textContent || '')"), "the program read", 60000).catch(() => {});
    await settled();
    const got = await read(`(() => { const vis = ${VISIBLE}; const el = document.getElementById('gcodeLines'); const d = JSON.parse(document.getElementById('job').value); const op = d.setups[0].operations.find((o) => o.type === 'custom'); return { seen: !!el && vis(el), head: el?.firstElementChild?.textContent || '', warns: [...(el?.querySelectorAll('.gcode-msg.warn') || [])].filter((e) => vis(e)).map((e) => e.textContent), errors: el?.querySelectorAll('.gcode-msg.error').length ?? -1, lines: (op?.gcode || '').split('\\n').length }; })()`);
    await shot("custom_unsupported_code");
    check("a custom program with a G81 pasted into its form: its line list says line 9's G81 is not supported and the program is not read from that line on (not simulated or checked), once; the 2 feed moves before it counted, no error",
      got.seen && got.lines === 14 && /^2 feed moves read.*; 0 errors, /.test(got.head) && got.errors === 0 &&
        got.warns.filter((w) => /not read from this line on/.test(w)).length === 1 &&
        got.warns.some((w) => /^9: G81 X40 Y20 Z-2 R2 F60 G81 not supported: the program is not read from this line on \(not simulated or checked\)$/.test(w)),
      JSON.stringify(got));
    await clean("a custom program's unsupported G code");
  }
  // ---------------------------------------------------------------- facing to the stock's edge
  // (Mar's knob3: the bar's corners left at the top when facing round the part) the plate on
  // the vise: Facing added, its "clear to stock" and "outward only" ticked as a person ticks
  // them; its path reaches out to the block's corners, round the dome, nothing cut into it
  if (want("facing to the stock's edge")) {
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; const s = document.getElementById('example'); s.value = 'plate'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#loadExample");
    await settled();
    await read("(() => { const s = document.getElementById('treeAddType'); s.value = 'face'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#treeAdd");
    const lib = await waitFor(() => where("dialog[open] .tp-row", "3\\.175"), "the library", 15000).catch(() => null);
    if (lib) await click("dialog[open] .tp-row", "3\\.175");
    await waitFor(() => read("!!document.querySelector('#opForm [name=clear_to_stock]')"), "the facing's form", 60000);
    await read("document.querySelector('#opForm [name=clear_to_stock]').scrollIntoView({ block: 'center' }), true");
    await settled();
    await click("#opForm [name=clear_to_stock]");
    await settled();
    await read("document.querySelector('#opForm [name=outward_only]')?.scrollIntoView({ block: 'center' }), true");
    await click("#opForm [name=outward_only]");
    await settled();
    const op = await read("(() => { const st = window.__marcam.state; const s = st.tree.doc.setups.find((x) => x.id === st.tree.setup); return s.operations.find((o) => o.id === st.tree.selected) || null; })()");
    // its program's tab, as a person clicks it (its time, verifier and gouge check)
    const tabAt = await read("(() => { const st = window.__marcam.state; const k = st.result.programs.findIndex((p) => (p.toolpath?.ops || []).some((o) => o.id === st.tree.selected)); return k; })()");
    if (tabAt >= 0) await click(`#tabs button:nth-child(${tabAt + 1})`);
    await settled();
    // the block's corners (a tool's width in, just under its top) on the screen, from the top
    await read("window.__marcam.setView('top', {})");
    await sleep(2500);
    const pts = await read("(async () => { const st = window.__marcam.state, v = st.three; const sb = (await window.__marcam.engine('setupFrame', st.tree.doc, { setup: st.tree.setup })).result.stock_box; const r = v.renderer.domElement.getBoundingClientRect(); const z = sb.max[2] - 0.3, k = 2.2; return [[sb.min[0] + k, sb.min[1] + k], [sb.max[0] - k, sb.min[1] + k], [sb.min[0] + k, sb.max[1] - k], [sb.max[0] - k, sb.max[1] - k]].map(([x, y]) => { const p = new v.THREE.Vector3(x, y, z).project(v.camera); return [r.left + (p.x + 1) / 2 * r.width, r.top + (1 - p.y) / 2 * r.height]; }); })()");
    const shown = await shot("facing_clear_to_stock");
    // its path: what its eye shows and hides there (the view only)
    await click(`#tree .tree-op[data-op="${op?.id}"] [data-act=eye]`);
    await sleep(1500);
    const hidden = await shot("facing_clear_to_stock_hidden");
    await click(`#tree .tree-op[data-op="${op?.id}"] [data-act=eye]`);
    await settled();
    const at = pts.map(([x, y]) => { let n = 0; for (let dy = -8; dy <= 8; dy++) for (let dx = -8; dx <= 8; dx++) { const q = shown.at(Math.round(x + dx), Math.round(y + dy)), w = hidden.at(Math.round(x + dx), Math.round(y + dy)); if (q && w && Math.abs(q[0] - w[0]) + Math.abs(q[1] - w[1]) + Math.abs(q[2] - w[2]) > 60) n++; } return n; });
    const res = await read(`(() => { const vis = ${VISIBLE}; const t = ${SUMMARY_LINES}; return { gouge: t.filter((x) => /^Gouge check/.test(x)).sort((a, b) => a.length - b.length)[0] || '', red: t.filter((x) => /GOUGE/.test(x)).slice(0, 2), error: vis(document.getElementById('error')) ? document.getElementById('error').textContent : '' }; })()`);
    check("facing ticked \"clear to stock\" and \"outward only\" (clicks, no typing): its path out at all four corners of the block, round the dome, no gouge",
      op?.type === "face" && op.clear_to_stock === true && op.outward_only === true && at.every((n) => n >= 4) && (!res.gouge || /deepest 0\.0+ mm/.test(res.gouge)) && !res.red.length && !res.error, JSON.stringify({ op: op && { clear: op.clear_to_stock, outward: op.outward_only, depth: op.depth }, at, res }));
    // (survey item 27) Links in its form, retract at first; stay_down: planned again, fewer
    // lifts to the safe height (hops over the dome instead), the same clean result
    const lifts = `(() => { const st = window.__marcam.state; const k = st.result.programs.findIndex((p) => (p.toolpath?.ops || []).some((o) => o.id === st.tree.selected)); const g = (st.result.programs[k]?.gcode || '').split(String.fromCharCode(10)); let z = null, up = 0; for (const l of g) { const c = l.split('(')[0]; const m = c.match(/Z(-?[0-9.]+)/); if (m) { if (/^G0 /.test(c) && z !== null && +m[1] > z + 2) up++; z = +m[1]; } } return up; })()`;
    const up0 = await read(lifts);
    const lk = await read(`(() => { const e = document.querySelector('#opForm [name=link]'); return e ? { value: e.value, options: [...e.options].map((o) => o.textContent.trim()) } : null; })()`);
    await read(`(() => { const e = document.querySelector('#opForm [name=link]'); if (!e) return false; e.scrollIntoView({ block: 'center' }); e.value = 'stay_down'; e.dispatchEvent(new Event('change', { bubbles: true })); return true; })()`);
    await waitFor(() => read("(() => { const st = window.__marcam.state; const s = st.tree.doc.setups.find((x) => x.id === st.tree.setup); return s.operations.find((o) => o.id === st.tree.selected)?.link === 'stay_down'; })()"), "links stay_down", 20000).catch(() => {});
    await sleep(1500);
    await waitFor(() => read("document.body.dataset.state !== 'busy'"), "planned", 120000 * SLACK).catch(() => {});
    await settled();
    const up1 = await read(lifts);
    const res2 = await read(`(() => { const vis = ${VISIBLE}; const t = ${SUMMARY_LINES}; return { gouge: t.filter((x) => /^Gouge check/.test(x)).sort((a, b) => a.length - b.length)[0] || '', verifier: t.filter((x) => /^Verifier/.test(x)).sort((a, b) => a.length - b.length)[0] || '', red: t.filter((x) => /GOUGE/.test(x)).slice(0, 2), error: vis(document.getElementById('error')) ? document.getElementById('error').textContent : '' }; })()`);
    await shot("facing_clear_to_stock_stay_down");
    check("Links: in facing's form, retract or stay_down, retract at first; stay_down: fewer lifts to the safe height, no gouge, the NC clean",
      !!lk && lk.value === "retract" && lk.options.join() === "retract,stay_down" && up1 < up0 && (!res2.gouge || /deepest 0\.0+ mm/.test(res2.gouge)) && (!res2.verifier || /0 issues/.test(res2.verifier)) && !res2.red.length && !res2.error, JSON.stringify({ lk, up0, up1, res2 }));
    // (Mar) the stock's outline: a view toggle, on by default; off, the block is not drawn
    // (the view changes), on again, it is back
    await read("window.__marcam.setView('iso', {})");
    await sleep(1500);
    const ol0 = await read("document.querySelector('#viewToggles button[data-v=outline]')?.getAttribute('aria-pressed')");
    const vrO2 = await viewRect();
    const withO = await shot("outline_on");
    await click("#viewToggles button[data-v=outline]");
    await sleep(1200);
    const withoutO = await shot("outline_off");
    const stockShown = await read("window.__marcam.state.three.groups.stock.visible");
    await click("#viewToggles button[data-v=outline]");
    await sleep(1200);
    const backO = await read("window.__marcam.state.three.groups.stock.visible");
    let dO = 0, nO = 0;
    for (let y = vrO2[1]; y < vrO2[1] + vrO2[3]; y += 4)
      for (let x = vrO2[0]; x < vrO2[0] + vrO2[2]; x += 4) {
        const a = withO.at(x, y), b = withoutO.at(x, y);
        nO++;
        if (Math.abs(a[0] - b[0]) + Math.abs(a[1] - b[1]) + Math.abs(a[2] - b[2]) > 40) dO++;
      }
    check("the stock's outline: a view toggle, on by default; off, the block is not drawn (the view changes); on, back", ol0 === "true" && !stockShown && backO && dO > nO * 0.005, JSON.stringify({ ol0, stockShown, backO, dO, nO }));
    await clean("facing to the stock's edge");
  }
  // ---------------------------------------------------------------- roughing round a flat piece
  // (Mar's knob4: 4 h of a rough round a carried piece mostly in the air) the plate cut in the
  // vise goes on the 4th axis (a flat piece, 40 x 10 across); Rotary roughing (mesh) added, its
  // depth kept to the flutes (min radius typed); where the tool meets none of the piece round a
  // level it goes faster: its G-code at a feed above its own, planned clean, its time shown
  if (want("facing to the stock's edge")) {
    const pickSel = (id, v) => read(`(() => { const s = document.getElementById('${id}'); s.value = [...s.options].find((o) => o.value === '${v}')?.value ?? ''; s.dispatchEvent(new Event('change', { bubbles: true })); return s.value; })()`);
    await pickSel("treeAddKind", "rotary");
    await pickSel("treeAddFrom", "carry");
    // (an operation type picked in the vise setup, then the tree drawn again as a plan landing
    // draws it: the pick stays)
    const vicePick = await pickSel("treeAddType", "contour");
    await read("window.__marcam.tree.refresh().then(() => true)");
    const viceKept = await read("document.getElementById('treeAddType').value");
    const setupsBefore = await read("window.__marcam.tree.state.doc.setups.length");
    // (while the setup is being added the add controls are greyed, the list the old setup's
    // never offered; a person waits for them, the new setup's list in them)
    await read("(() => { window.__greyed = { add: false }; const o = new MutationObserver(() => { const a = document.getElementById('treeAdd'); if (a?.disabled) window.__greyed.add = true; }); o.observe(document.getElementById('tree'), { subtree: true, attributes: true, childList: true }); window.__greyedObs = o; return true; })()");
    await click("#treeAddSetup");
    await waitFor(() => read(`(() => { const t = window.__marcam.tree.state, d = t.doc; return !document.getElementById('treeAdd').disabled && !!d && d.setups.length === ${setupsBefore + 1} && t.setup === d.setups[d.setups.length - 1].id; })()`), "the new setup, its add controls back", 30000);
    const greyed = await read("(window.__greyedObs.disconnect(), window.__greyed.add)");
    await settled();
    const offered = await read("[...document.getElementById('treeAddType').options].map((o) => o.value)");
    check("adding a setup: an operation type picked stays when the tree is drawn again; the add controls greyed until the new setup is there, then its own types", vicePick === "contour" && viceKept === "contour" && greyed && offered.includes("rotary_rough"), JSON.stringify({ vicePick, viceKept, greyed, offered: offered.length }));
    await pickSel("treeAddType", "rotary_rough");
    await click("#treeAdd");
    const lib = await waitFor(() => where("dialog[open] .tp-row", "3\.175"), "the library", 15000).catch(() => null);
    if (lib) await click("dialog[open] .tp-row", "3\.175");
    await waitFor(() => read("!!document.querySelector('#opForm [name=min_radius]')"), "the roughing's form", 60000);
    await read("document.querySelector('#opForm [name=min_radius]').scrollIntoView({ block: 'center' }), true");
    await settled();
    await click("#opForm [name=min_radius]");
    await key("a", 2);
    for (const ch of "10") await type(ch);
    await S("Input.dispatchKeyEvent", { type: "keyDown", key: "Tab", code: "Tab", windowsVirtualKeyCode: 9 });
    await S("Input.dispatchKeyEvent", { type: "keyUp", key: "Tab", code: "Tab", windowsVirtualKeyCode: 9 });
    await settled();
    const rr = await read(`(() => { const vis = ${VISIBLE}; const st = window.__marcam.state; const s = st.tree.doc.setups.find((x) => x.id === st.tree.setup); const op = s.operations.find((o) => o.type === 'rotary_rough'); const g = document.getElementById('gcode').value; const fs = [...g.matchAll(/F(\\d+(?:\\.\\d+)?)/g)].map((m) => +m[1]); const t = ${SUMMARY_LINES}; return { feed: op?.feed, fast: fs.filter((f) => f > (op?.feed || 1e9) * 1.01 && f <= 2000).length, feeds: fs.length, time: t.filter((x) => /^Estimated time: /.test(x)).sort((a, b) => a.length - b.length)[0] || '', tabs: [...document.querySelectorAll('#tabs button')].filter((b) => vis(b)).map((b) => b.textContent), error: vis(document.getElementById('error')) ? document.getElementById('error').textContent : '' }; })()`);
    await shot("rough_flat_piece");
    check("rotary roughing round a flat carried piece: planned clean, its time shown, the air round it crossed at a feed above its own (in its G-code)",
      rr.fast > 20 && rr.feeds > rr.fast && /Estimated time: .*\d/.test(rr.time) && rr.tabs.some((x) => /OK/.test(x)) && !rr.error, JSON.stringify(rr));
    // (Mar) the chuck and the tailstock: view toggles of a 4th-axis setup, off by default; the
    // chuck's drawn round the piece's back end when its toggle is pressed, gone again after
    await read("window.__marcam.setView('iso', {})");
    await sleep(1500);
    const tg = await read("[...document.querySelectorAll('#viewToggles button[data-v]')].filter((b) => ['chuck', 'tailstock'].includes(b.dataset.v)).map((b) => ({ v: b.dataset.v, shown: !b.hidden && b.getBoundingClientRect().width > 0, on: b.getAttribute('aria-pressed') === 'true' }))");
    const vrC = await viewRect();
    const off = await shot("chuck_off");
    await click("#viewToggles button[data-v=chuck]");
    await sleep(1500);
    const on = await shot("chuck_on");
    let diffC = 0, seenC = 0;
    for (let y = vrC[1]; y < vrC[1] + vrC[3]; y += 4)
      for (let x = vrC[0]; x < vrC[0] + vrC[2]; x += 4) {
        const a = off.at(x, y), b = on.at(x, y);
        seenC++;
        if (Math.abs(a[0] - b[0]) + Math.abs(a[1] - b[1]) + Math.abs(a[2] - b[2]) > 60) diffC++;
      }
    const pressed = await read("document.querySelector('#viewToggles button[data-v=chuck]').getAttribute('aria-pressed')");
    await click("#viewToggles button[data-v=chuck]");
    await sleep(800);
    const chuck = tg.find((t) => t.v === "chuck"), tail = tg.find((t) => t.v === "tailstock");
    check("the 4th axis's chuck: a view toggle, off by default, drawn when pressed (the view changes); no tailstock toggle without a tailstock",
      chuck?.shown && !chuck.on && pressed === "true" && diffC > seenC * 0.01 && tail && !tail.shown, JSON.stringify({ tg, pressed, diffC, seenC }));
    await clean("roughing round a flat piece");
  }
  // ---------------------------------------------------------------- the part shaded smoothly
  // (Mar: thin light and dark stripes fanned across the impeller's blades, next to their top
  // edges and near the hub) the part was drawn flat, one normal a triangle; its curved
  // surfaces are now smooth and its edges sharp. Mar's small impeller (fixtures-local) put in
  // a new project, looked at close up by a blade's top edge
  if (want("the part shaded smoothly")) {
    const local = process.env.MARCAM_FIXTURES_LOCAL || join(testsDir, "..", "..", "..", "fixtures-local");
    const small = join(local, "impeller-small.stl");
    if (!existsSync(small)) console.log("      (skipped: no impeller-small.stl beside the checkout)");
    else {
      await S("Page.navigate", { url });
      await appUp();
      await sleep(1000);
      await read("(() => { window.confirm = () => true; return true; })()");
      await click("#menuFile");
      await click("#menuFile button, #menuFile [role=menuitem], #menuFile li, #menuFile a", "^New");
      await settled();
      {
        const doc = await S("DOM.getDocument");
        const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#importStlFile" });
        await S("DOM.setFileInputFiles", { files: [small], nodeId });
      }
      await waitFor(() => partDrawn(), "the impeller drawn", 120000 * SLACK);
      await settled();
      // the part's mesh as drawn: where two triangles meet and turn less than 30 deg, how far
      // their normals at the shared points are apart (drawn flat: the angle they turn)
      const m = await read(`(() => { const v = window.__marcam.state.three; let g = null; v.groups.part.traverse((o) => { if (o.isMesh && o.geometry?.attributes?.position?.count > (g?.attributes.position.count || 0)) g = o.geometry; }); if (!g) return null; const P = g.attributes.position.array, N = g.attributes.normal.array, nt = P.length / 9; const fn = (t) => { const o = 9 * t; const u = [P[o+3]-P[o], P[o+4]-P[o+1], P[o+5]-P[o+2]], w = [P[o+6]-P[o], P[o+7]-P[o+1], P[o+8]-P[o+2]]; const c = [u[1]*w[2]-u[2]*w[1], u[2]*w[0]-u[0]*w[2], u[0]*w[1]-u[1]*w[0]]; const l = Math.hypot(...c) || 1; return c.map((x) => x / l); }; const dg = (a, b) => Math.acos(Math.max(-1, Math.min(1, a[0]*b[0] + a[1]*b[1] + a[2]*b[2]))) * 180 / Math.PI; const cn = (c) => [N[3*c], N[3*c+1], N[3*c+2]]; const key = (c) => P[3*c] + ',' + P[3*c+1] + ',' + P[3*c+2]; const at = new Map(); let smoothEdges = 0, stepped = 0, flatStepped = 0; for (let t = 0; t < nt; t++) for (let e = 0; e < 3; e++) { const c0 = 3*t+e, c1 = 3*t+(e+1)%3, k0 = key(c0), k1 = key(c1), k = k0 < k1 ? k0 + '|' + k1 : k1 + '|' + k0; const o = at.get(k); if (!o) { at.set(k, [t, c0, c1]); continue; } at.delete(k); const turn = dg(fn(t), fn(o[0])); if (turn >= 30) continue; smoothEdges++; if (turn > 3) flatStepped++; const s0 = key(o[1]) === k0 ? o[1] : o[2], s1 = s0 === o[1] ? o[2] : o[1]; if (Math.max(dg(cn(c0), cn(s0)), dg(cn(c1), cn(s1))) > 3) stepped++; } return { triangles: nt, smoothEdges, stepped, flatStepped }; })()`);
      // (thinned for display past 150 000 triangles, its crumpled triangles leave some steps
      // where a point has triangles each side of the crease: 1928 against flat's 16 719)
      check("the impeller's curved surfaces shaded smoothly: a fifth of the steps in shading or fewer where its triangles meet (drawn flat, thousands)",
        !!m && m.smoothEdges > 1000 && m.stepped * 5 < m.flatStepped, JSON.stringify(m));
      // close up by a blade's top edge, as Mar saw it (the shot for the eye)
      const b = await read("(() => { const v = window.__marcam.state.three; const box = new v.THREE.Box3().setFromObject(v.groups.part); const c = box.getCenter(new v.THREE.Vector3()), s = box.getSize(new v.THREE.Vector3()); return { c: c.toArray(), s: s.toArray() }; })()");
      await read(`(() => { const v = window.__marcam.state.three; const [cx, cy, cz] = ${JSON.stringify(b.c)}, [sx, sy, sz] = ${JSON.stringify(b.s)}; const m = Math.max(sx, sy, sz); v.controls.target.set(cx, cy, cz); v.camera.position.set(cx + 0.9 * m, cy - 0.9 * m, cz + 0.7 * m); v.camera.lookAt(cx, cy, cz); v.controls.update(); return true; })()`);
      await sleep(1500);
      await shot("impeller_shaded");
      await clean("the part shaded smoothly");
    }
  }
  // ---------------------------------------------------------------- under an overhang
  // (Mar's impeller: 1700 "gouged" cells 10.7 mm deep where the gouge check found none) a
  // hub with two ledges standing out past a gap (tests/fixtures/overhang_ledge.py) on the 4th
  // axis; a ball finish round the hub beside the ledges; simulated: the stock map cannot hold
  // the gap under a ledge, and a cut beside it is no gouge: none said, none in red
  if (want("under an overhang")) {
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    await click("#menuFile");
    await click("#menuFile button, #menuFile [role=menuitem], #menuFile li, #menuFile a", "^New");
    await settled();
    {
      const doc = await S("DOM.getDocument");
      const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#importStlFile" });
      await S("DOM.setFileInputFiles", { files: [join(root, "tests", "fixtures", "overhang_ledge.stl")], nodeId });
    }
    await settled();
    // on the 4th axis (its card), the bar fitted to the part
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
    await read("(() => { const s = document.getElementById('treeAddType'); s.value = 'rotary_parallel'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#treeAdd");
    const lib = await waitFor(() => where("dialog[open] .tp-row", "Ball nose 3\.175 x 22"), "the library", 15000).catch(() => null);
    if (lib) await click("dialog[open] .tp-row", "Ball nose 3\.175 x 22");
    await waitFor(() => read("JSON.parse(document.getElementById('job').value).setups[0].operations.some((o) => o.type === 'rotary_parallel')"), "the finish added", 60000);
    await read("(() => { const s = document.querySelector('#opForm [name=pattern]'); s.value = 'line'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await sleep(800);
    await settled();
    // (as the Rotary finish it replaced: 3 degrees apart)
    await read("(() => { const e = document.querySelector('#opForm [name=stepover_deg]'); if (!e) return false; e.value = '3'; e.dispatchEvent(new Event('input', { bubbles: true })); e.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await sleep(800);
    await settled();
    await settled();
    // the simulated stock on (off first if a section before left it on), as a person does
    const simB = await read("(() => { const b = [...document.querySelectorAll('.view-toggles button')].find((b) => /Simulated stock/.test(b.title)); const r = b.getBoundingClientRect(); return { on: b.getAttribute('aria-pressed') === 'true', at: [r.left + r.width / 2, r.top + r.height / 2] }; })()");
    if (simB.on) {
      await drag(simB.at, simB.at, 1);
      await settled();
    }
    await drag(simB.at, simB.at, 1);
    await waitFor(() => read("/Simulated stock:/.test(document.getElementById('summary').textContent)"), "the simulation", 180000 * SLACK).catch(() => {});
    await settled();
    const ov = await read(`(() => { const vis = ${VISIBLE}; const t = ${SUMMARY_LINES}; const sim = window.__marcam.state.sim?.stocks?.[0]; return { summary: t.filter((x) => /^Simulated stock:/.test(x)).sort((a, b) => a.length - b.length)[0] || '', gc: t.filter((x) => /^Gouge check/.test(x)).sort((a, b) => a.length - b.length)[0] || '', cells: sim?.gouge_cells ?? null, red: vis(document.getElementById('error')) ? document.getElementById('error').textContent : '', tabs: [...document.querySelectorAll('#tabs button')].filter((b) => vis(b)).map((b) => b.textContent) }; })()`);
    await shot("overhang_sim");
    check("under an overhang: a ball finish beside the ledges, simulated: no gouge said (0 cells, under 0.02 mm), none in red, the gouge check's too",
      +((ov.summary.match(/deepest gouge ([\d.]+) mm/) || [])[1] ?? 9) < 0.02 && ov.cells === 0 && !/gouge/i.test(ov.red) && /deepest 0\.0[0-1]\d* mm/.test(ov.gc) && ov.tabs.some((x) => /OK/.test(x)), JSON.stringify(ov));
    if (!simB.on) await drag(simB.at, simB.at, 1);
    await clean("under an overhang");
  }
}
