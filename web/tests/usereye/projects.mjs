// usereye: projects and files: rapids into the stock, a tool's reach, Makera's tools, a big ASCII STL,
// an unreadable project, a dense model, the stock changed, centring, an opened project planning, picks
// staying put, planning in step.
// Run by web/tests/usereye.mjs, in its order (after the views before it); the harness (the browser,
// check, shot, want, SECTION_S, the options) is ./common.mjs. The helpers it takes from the views
// before it come in `shared`.

import { existsSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { sleep, waitFor } from "../harness.mjs";
import { B, RESULT_TEXT, S, SLACK, VISIBLE, appUp, asciiStl, check, clean, click, denserStl, drag, flatBarStl,
  handleColours, key, openIssues, partDrawn, read, root, shot, starStl, stockToggleOn, storedZip, testsDir, type, url,
  viewRect, want, where } from "./common.mjs";

export default async function (shared) {
  const { handlesOn, handlesVisible, openMore, settled, typeInto } = shared;
  // ---------------------------------------------------------------- a rapid into the stock counted
  /** A fixture project opened as a person opens one (File > Open's file chooser), and its own plan
   *  landed (every program shown one of its outputs, the page at rest). */
  const openProjectFile = async (name) => {
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    const doc = await S("DOM.getDocument");
    const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
    await S("DOM.setFileInputFiles", { files: [join(root, "tests", "fixtures", name)], nodeId });
    const own = `(() => { const st = window.__marcam.state; const outs = new Set((st.tree?.doc?.setups || []).flatMap((s) => (s.outputs || []).map((o) => o.name))); return window.__marcam.project?.state?.fileName === ${JSON.stringify(name)} && !!st.result?.programs?.length && st.result.programs.every((p) => outs.has(p.name)); })()`;
    await waitFor(() => read(`${own} && document.body.dataset.state !== 'busy'`), `${name} planned`, 180000 * SLACK).catch(() => {});
    await settled();
  };
  /** The view's Simulated stock on, as a person presses it, and the simulation's line in the
   *  summary: its text (null: not simulated). */
  const simulatedLine = async () => {
    await stockToggleOn();
    const line = () => read(`(() => { const m = ${RESULT_TEXT}.match(/Simulated stock: [^\\n]*through stock/); return m && m[0]; })()`);
    const l = await waitFor(line, "the simulation", 240000 * SLACK).catch(() => null);
    await settled();
    return l;
  };
  // (the status line said "Updated 1 program(s) ..., 0 issue(s)" with a rapid through the stock in
  // the warnings and errors bar) tests/fixtures/rapid_into_stock.marcam.toml opened, the stock
  // simulated (Simulated stock pressed): the bar's "1 rapid(s) through the stock" and the status
  // line's "1 issue(s)"; a clean pocket (near_miss) simulated: "0 issue(s)" still
  if (want("a rapid into the stock counted")) {
    await openProjectFile("rapid_into_stock.marcam.toml");
    const line = await simulatedLine();
    await openIssues();
    const seen = await read(`(() => { const vis = ${VISIBLE}; const f = document.getElementById('rapidHits'); const st = document.getElementById('status'); return { fold: f && vis(f.querySelector('summary')) ? f.querySelector('summary').textContent.trim() : '', status: vis(st) ? st.textContent : '' }; })()`);
    await shot("rapid_into_stock_counted");
    check("a rapid into the stock: simulated, the bar says \"1 rapid(s) through the stock\" and the status line counts it, \"1 issue(s)\"",
      /1 rapid\(s\) through stock/.test(line || "") && /^1 rapid\(s\) through the stock/.test(seen.fold) && /, 1 issue\(s\);/.test(seen.status), JSON.stringify({ line, ...seen }));
    await openProjectFile("near_miss.marcam.toml");
    const line0 = await simulatedLine();
    const status0 = await read("document.getElementById('status').textContent");
    check("a clean pocket, simulated: no rapid through the stock, the status line \"0 issue(s)\"", /0 rapid\(s\) through stock/.test(line0 || "") && /, 0 issue\(s\);/.test(status0), JSON.stringify({ line0, status0 }));
    await clean("a rapid into the stock counted");
  }
  // ---------------------------------------------------------------- a download with a rapid into the stock
  // (Mar, 2026-12-26: "Warn, but allow the download") tests/fixtures/rapid_into_stock.marcam.toml
  // opened and simulated (Simulated stock pressed): Download .nc pressed, the app's dialog names
  // Groove (op1) and its 1 rapid through the stock (not Clean pass), Continue and Cancel, Cancel
  // focused; Cancel saves nothing, Escape too, Continue saves the file; its NC export groove_only's
  // ⤓ asks the same (here downloads: the page has no file chooser), clean_only's saves at once; a
  // clean pocket (near_miss) simulated: Download .nc saves with nothing asked
  if (want("a download with a rapid into the stock")) {
    const dl = mkdtempSync(join(tmpdir(), "marcam-rapids-"));
    await B("Browser.setDownloadBehavior", { behavior: "allow", downloadPath: dl });
    try {
      const dialog = () => read(`(() => { const vis = ${VISIBLE}; const d = document.getElementById('rapidsDialog'); if (!d || !d.open || !vis(d.querySelector('h3'))) return null; return { title: d.querySelector('h3').textContent, text: d.innerText.replace(/\\s+/g, ' ').trim(), items: [...d.querySelectorAll('li')].map((l) => l.textContent.trim()), buttons: [...d.querySelectorAll('button')].filter((b) => vis(b)).map((b) => b.textContent.trim()), focused: document.activeElement?.textContent.trim() || '', cls: d.className }; })()`);
      /** A press of `css` (then `answer` in the dialog, if one comes): what was asked, and the .nc
       *  files saved. */
      const press = async (css, answer, shotName) => {
        for (const f of readdirSync(dl)) rmSync(join(dl, f), { force: true });
        await click(css);
        const d = await waitFor(dialog, "the rapids dialog", answer ? 20000 : 4000).catch(() => null);
        if (d && shotName) await shot(shotName);
        if (d && answer === "Escape") {
          await S("Input.dispatchKeyEvent", { type: "keyDown", key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 });
          await S("Input.dispatchKeyEvent", { type: "keyUp", key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 });
        } else if (d && answer) await click("#rapidsDialog button", `^${answer}$`);
        await sleep(2500);
        const files = readdirSync(dl).filter((f) => f.endsWith(".nc"));
        return { d, files, text: files[0] ? readFileSync(join(dl, files[0]), "utf8") : "" };
      };
      await openProjectFile("rapid_into_stock.marcam.toml");
      const line = await simulatedLine();
      const cancel = await press("#download", "Cancel", "rapids_dialog");
      check("a download with a rapid into the stock: Download .nc shows the app's dialog, \"Rapids through the stock\", naming Groove (op1) and its 1 rapid through the stock (not Clean pass), with Continue and Cancel, Cancel focused",
        /1 rapid\(s\) through stock/.test(line || "") && !!cancel.d && /tool-dialog/.test(cancel.d.cls) && cancel.d.title === "Rapids through the stock" && cancel.d.items.join("|") === "Groove (op1): 1 rapid(s) through the stock" && /groove\.nc/.test(cancel.d.text) && cancel.d.buttons.join() === "Continue,Cancel" && cancel.d.focused === "Cancel",
        JSON.stringify({ line, d: cancel.d }));
      check("a download with a rapid into the stock: Cancel saves nothing, the dialog gone", !cancel.files.length && !(await dialog()), JSON.stringify(cancel.files));
      const esc = await press("#download", "Escape");
      check("a download with a rapid into the stock: Escape is Cancel: nothing saved, the dialog gone", !!esc.d && !esc.files.length && !(await dialog()), JSON.stringify({ d: !!esc.d, files: esc.files }));
      const go = await press("#download", "Continue");
      check("a download with a rapid into the stock: Continue saves groove.nc, its rapid into the bar in it", !!go.d && go.files.join() === "groove.nc" && /^G0 Z6\b/m.test(go.text) && !(await dialog()), JSON.stringify({ files: go.files, lines: go.text.split("\n").length }));
      const exp = await press("#treeExports .tree-exp[data-export=groove_only] [data-act=writeexp]", "Cancel");
      const expGo = await press("#treeExports .tree-exp[data-export=groove_only] [data-act=writeexp]", "Continue");
      const expClean = await press("#treeExports .tree-exp[data-export=clean_only] [data-act=writeexp]", null);
      check("a download with a rapid into the stock: the NC export groove_only's ⤓ asks the same (Cancel: nothing, Continue: groove_only.nc); clean_only's saves at once",
        !!exp.d && exp.d.items.join("|") === "Groove (op1): 1 rapid(s) through the stock" && !exp.files.length && !!expGo.d && expGo.files.join() === "groove_only.nc" && !expClean.d && expClean.files.join() === "clean_only.nc",
        JSON.stringify({ exp: [exp.d?.items, exp.files], expGo: [!!expGo.d, expGo.files], expClean: [!!expClean.d, expClean.files] }));
      await openProjectFile("near_miss.marcam.toml");
      const line0 = await simulatedLine();
      const clean0 = await press("#download", null);
      check("a download with a rapid into the stock: a clean pocket simulated, Download .nc saves at once, nothing asked", /0 rapid\(s\) through stock/.test(line0 || "") && !clean0.d && clean0.files.length === 1, JSON.stringify({ line0, files: clean0.files }));
      await clean("a download with a rapid into the stock");
    } finally {
      await B("Browser.setDownloadBehavior", { behavior: "default" }).catch(() => {});
      rmSync(dl, { recursive: true, force: true });
    }
  }
  // ---------------------------------------------------------------- a tool's reach on the stock as cut
  // (Mar: "your checks on effective tool length are too aggressive": a ball's flutes against the
  // bar's outside refused the whole plan) a rotary parallel with a new ball typed in with its
  // flutes, shank and stickout: planned, its collisions in red by operation with the flute length
  // that clears them; its sizes in its details; the library's form has the two fields too
  if (want("a tool's reach on the stock as cut")) {
    await S("Page.navigate", { url });
    await waitFor(() => read("!!document.getElementById('status') && !/Loading engine/i.test(document.getElementById('status').textContent) && document.body.dataset.state !== 'busy'"), "the app", 120000 * SLACK);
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
    await click("#treeAddTool");
    await waitFor(() => where("dialog[open] #tpNew summary"), "the tool dialog", 15000);
    await click("dialog[open] #tpNew summary");
    await sleep(300);
    await read("(() => { const s = document.getElementById('tpNewKind'); s.value = 'ball'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    for (const [id, v] of [["tpNewDia", "2"], ["tpNewFlute", "1.5"], ["tpNewShank", "3.175"], ["tpNewTaper", "0.5"], ["tpNewStickout", "20"]]) {
      await click(`#${id}`);
      await key("a", 2);
      for (const ch of v) await type(ch);
    }
    await shot("tool_reach_new");
    await click("#tpNewAdd");
    await settled();
    const details = await read("document.querySelector('#treeDetails .tool-details, .tool-details')?.textContent || ''");
    await read("(() => { const s = document.getElementById('treeAddType'); s.value = 'rotary_parallel'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#treeAdd");
    await waitFor(() => read("JSON.parse(document.getElementById('job').value).setups[0].operations.some((o) => o.type === 'rotary_parallel')"), "rotary parallel added", 60000);
    await settled();
    await read("(() => { const e = document.querySelector('#opForm [name=tool]'); e.value = '3'; e.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await sleep(1200);
    await settled();
    await waitFor(() => read("!!document.getElementById('holderCheck') && document.body.dataset.state !== 'busy'"), "planned", 240000 * SLACK).catch(() => {});
    await settled();
    await openIssues();
    const short = await read(`(() => { const vis = ${VISIBLE}; const e = document.getElementById('holderCheck'); if (e?.tagName === 'DETAILS') e.open = true; const n = e?.querySelector('.holder-need'); n?.scrollIntoView({ block: 'center' }); const d = JSON.parse(document.getElementById('job').value); return { head: e?.querySelector('summary')?.textContent || e?.textContent || '', cls: e?.className || '', need: n?.textContent || '', shown: !!n && vis(n), tool: d.tools[d.tools.length - 1], error: document.getElementById('error')?.textContent || '' }; })()`);
    await shot("tool_reach");
    check("a new ball typed with its flutes, shank and stickout: planned all the same, what its flutes are short for in red by operation, with the flute length that clears it",
      short.tool.flute_length === 1.5 && short.tool.shank_diameter === 3.175 && short.tool.shank_taper === 0.5 && short.tool.stickout === 20 &&
        /Shank diameter3[.]175 mm/.test(details) && /Shank taper0[.]5 mm/.test(details) && /Stickout20 mm/.test(details) &&
        /bad/.test(short.cls) && /collision: [0-9]+/.test(short.head) && short.shown && /rotary_parallel: [0-9]+ move.*needs [0-9.]+ mm of flutes [(]it has 1[.]5 mm[)] to clear/.test(short.need) && !/exceeds/.test(short.error),
      JSON.stringify({ details, short }));
    const form = await read("['tfShank', 'tfTaperLen', 'tfStickout'].every((id) => /Shank|Stickout/.test(document.getElementById(id)?.closest('label')?.textContent || ''))");
    check("the tool library's form: a shank diameter and a stickout", form, JSON.stringify({ form }));
    await clean("a tool's reach on the stock as cut");
  }
  // ---------------------------------------------------------------- Makera's tools in the library
  // (Mar: the 2 mm ball with 6 mm of reach for metal was not in the library) a new project,
  // rotary parallel added: the picker finds that ball by its words, its cone and shank beside
  // it; picked, it is the operation's, its sizes in the tree. The drills and the thread mills
  // there by type
  if (want("Makera's tools in the library")) {
    await S("Page.navigate", { url });
    await waitFor(() => read("!!document.getElementById('status') && !/Loading engine/i.test(document.getElementById('status').textContent) && document.body.dataset.state !== 'busy'"), "the app", 120000 * SLACK);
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
    await click("#treeAddTool");
    await waitFor(() => where("dialog[open] #tpSearch"), "the tool dialog", 15000);
    const kinds = {};
    const pickKind = (k) => read(`(() => { const s = document.getElementById('tpKind'); s.value = '${k}'; s.dispatchEvent(new Event('change', { bubbles: true })); return document.querySelectorAll('#tpList .tp-row').length; })()`);
    for (const k of ["drill", "thread_mill", ""]) kinds[k || "all"] = await pickKind(k);
    check("the tool picker: all of Makera's tools and the HOZLY tapered balls, its drills and thread mills by type", kinds.all === 134 && kinds.drill === 30 && kinds.thread_mill === 8, JSON.stringify(kinds));
    await click("#tpSearch");
    for (const ch of "ball metal 2x6") await type(ch);
    await sleep(300);
    const rows = await read("JSON.stringify([...document.querySelectorAll('#tpList .tp-row')].map((e) => e.textContent))").then(JSON.parse);
    await shot("makera_tools");
    check("the 2 x 6 mm metal ball found by its words, its flutes, cone, shank and stickout beside it", rows.length === 1 && /Ball nose metal 2 x 6 mm/.test(rows[0]) && /flutes 6, cone 3[.]5, shank Ø3[.]175, stickout 19/.test(rows[0]), JSON.stringify(rows));
    await click("#tpList .tp-row");
    await settled();
    const det = await read("document.querySelector('#treeDetails .tool-details, .tool-details')?.innerText || ''");
    await shot("makera_tool_details");
    check("picked, its sizes in the tree: flutes, shank, cone, stickout", /Flute length\s+6 mm/.test(det) && /Shank diameter\s+3[.]175 mm/.test(det) && /Shank taper\s+3[.]5 mm/.test(det) && /Stickout\s+19 mm/.test(det), det);
    await read("(() => { const s = document.getElementById('treeAddType'); s.value = 'rotary_parallel'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#treeAdd");
    await waitFor(() => read("JSON.parse(document.getElementById('job').value).setups[0].operations.some((o) => o.type === 'rotary_parallel')"), "rotary parallel added", 60000);
    await settled();
    await read("(() => { const d = JSON.parse(document.getElementById('job').value); const e = document.querySelector('#opForm [name=tool]'); e.value = String(d.tools[d.tools.length - 1].number); e.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await sleep(1200);
    await settled();
    await waitFor(() => read("!!document.getElementById('holderCheck') && document.body.dataset.state !== 'busy'"), "planned", 240000 * SLACK).catch(() => {});
    const got = await read("(() => { const d = JSON.parse(document.getElementById('job').value); return JSON.stringify({ t: d.tools[d.tools.length - 1], op: d.setups[0].operations[0].tool, error: document.getElementById('error')?.textContent || '', holder: document.getElementById('holderCheck')?.textContent || '' }); })()").then(JSON.parse);
    check("an operation takes it: planned and checked", got.t.tool === "ball-metal-2x6" && got.op === got.t.number && !got.error && /Holder\/shank/.test(got.holder), JSON.stringify(got));
    // My tools as it was saved before (the first 15, one renamed, one taken out): the rest are
    // added, the name and the one taken out kept; a tool taken out since stays out
    // (put back after: the sections after this one, the finish test's, found no 3.175 ball left)
    const libs0 = await read("JSON.stringify(['marcam.libraries', 'marcam.builtinSeen'].map((k) => [k, localStorage.getItem(k)]))");
    const mine = await read(`(async () => {
      const libs = JSON.parse(localStorage.getItem('marcam.libraries'));
      const first = ["spiral-o-metal-3.175x12", "ball-2x12", "corn-3.175x12"];
      const m = libs.find((l) => l.id === 'my-tools');
      m.tools = m.tools.filter((t) => first.includes(t.id)).map(({ stickout, ...t }) => ({ ...t, presets: t.presets.slice(0, 1) }));
      m.tools[0].name = 'Mine';
      localStorage.setItem('marcam.libraries', JSON.stringify(libs));
      localStorage.removeItem('marcam.builtinSeen');
      return m.tools.length;
    })()`);
    const reload = async () => {
      await S("Page.navigate", { url });
      await waitFor(() => read("!!document.getElementById('status') && !/Loading engine/i.test(document.getElementById('status').textContent) && document.body.dataset.state !== 'busy' && !!localStorage.getItem('marcam.builtinSeen')"), "the app", 120000 * SLACK);
      await sleep(500);
      return read("(() => { const m = JSON.parse(localStorage.getItem('marcam.libraries')).find((l) => l.id === 'my-tools'); return JSON.stringify({ n: m.tools.length, option: [...document.getElementById('library').options].find((o) => o.value === 'my-tools')?.textContent, first: m.tools[0].name, stickout: m.tools[0].stickout, mats: m.tools[0].presets.length, ball: m.tools.some((t) => t.id === 'ball-metal-2x6'), out: m.tools.some((t) => t.id === 'ball-1x4') }); })()").then(JSON.parse);
    };
    const grown = await reload();
    await read("(() => { const libs = JSON.parse(localStorage.getItem('marcam.libraries')); const m = libs.find((l) => l.id === 'my-tools'); m.tools = m.tools.filter((t) => t.id !== 'drill-0.5'); localStorage.setItem('marcam.libraries', JSON.stringify(libs)); return true; })()");
    const kept = await reload();
    check("My tools saved before: the new ones added once, what was changed or taken out kept so", mine === 3 && grown.n === 122 && /[(]122[)]/.test(grown.option) && grown.first === "Mine" && grown.stickout === 19 && grown.mats > 3 && grown.ball && !grown.out && kept.n === 121, JSON.stringify({ mine, grown, kept }));
    await read(`(() => { for (const [k, v] of ${libs0}) v == null ? localStorage.removeItem(k) : localStorage.setItem(k, v); return true; })()`);
    await clean("Makera's tools in the library");
  }
  // ---------------------------------------------------------------- a big ASCII STL
  // (Mar: the impeller rendered by OpenSCAD as an ASCII STL, 147 MB: the page froze 15 minutes
  // and more, nothing said) the finned hub cut into 446,464 triangles, written as OpenSCAD writes
  // an ASCII STL (about 140 MB): imported, then opened in a project (.marcam) beside it. Each
  // read in a worker: the page answers all the while (its main thread never held 2 s while
  // the file is read), "Reading <file>... N s" said as it goes; then the part drawn. A broken
  // one: what is wrong with it said, in red, the page not stuck.
  if (want("a big ASCII STL")) {
    const dir = mkdtempSync(join(tmpdir(), "marcam-ascii-"));
    const big = join(dir, "dense_hub_ascii.stl");
    writeFileSync(big, asciiStl(denserStl(readFileSync(join(root, "tests", "fixtures", "finned_hub.stl")), 4)));
    const mb = readFileSync(big).length / 1e6;
    // (the page's heartbeat: every 100 ms; the longest wait between beats while a file is read)
    const beat = "(() => { const st = document.getElementById('status'); window.__beat = { last: performance.now(), worst: 0, all: 0, said: [] }; clearInterval(window.__beatId); window.__beatId = setInterval(() => { const b = window.__beat, now = performance.now(), t = st.textContent; b.all = Math.max(b.all, now - b.last); if (/^Reading /.test(t)) { b.worst = Math.max(b.worst, now - b.last); if (b.said[b.said.length - 1] !== t) b.said.push(t); } b.last = now; }, 100); return true; })()";
    const beats = () => read("(() => { const b = window.__beat; return { worst: Math.round(b.worst), all: Math.round(b.all), said: b.said.slice(-3), n: b.said.length }; })()");
    const fresh = async () => {
      await S("Page.navigate", { url });
      await appUp();
      await sleep(1000);
      await read("(() => { window.confirm = () => true; return true; })()");
      await click("#menuFile");
      await click("#menuFile button, #menuFile [role=menuitem], #menuFile li, #menuFile a", "^New");
      await settled();
      await read(beat);
    };
    const give = async (selector, file) => {
      const doc = await S("DOM.getDocument");
      const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector });
      await S("DOM.setFileInputFiles", { files: [file], nodeId });
    };
    const named = () => read("/dense_hub_ascii/.test(document.querySelector('#tree .tree-setup.active [data-act=part]')?.textContent || '')");
    // imported
    await fresh();
    let t0 = Date.now();
    await give("#importStlFile", big);
    await waitFor(async () => (await named()) && (await partDrawn()), "the big ASCII STL imported", 180000 * SLACK).catch(() => {});
    const took = (Date.now() - t0) / 1000;
    await settled();
    const b1 = await beats();
    const d1 = await partDrawn();
    await shot("ascii_stl_import");
    check(`a big ASCII STL (${mb.toFixed(0)} MB) imported: read with the page answering (longest wait under 2 s), how long said as it goes, the part drawn`,
      mb > 120 && b1.worst < 2000 && b1.said.some((t) => /^Reading dense_hub_ascii\.stl\.\.\./.test(t)) && !!d1 && d1.w > 50, JSON.stringify({ mb: +mb.toFixed(0), took, ...b1, drawn: d1 }));
    await clean("a big ASCII STL imported");
    // in a project, beside it
    const project = join(dir, "big_ascii.marcam");
    writeFileSync(project, storedZip([
      ["project.toml", Buffer.from(['schema_version = "0.2"', 'name = "big_ascii"', "", "[[models]]", 'id = "part"', 'name = "dense_hub_ascii.stl"', 'kind = "mesh"', 'file = "dense_hub_ascii.stl"', 'axis = "x"', "translate = [0.0, 0.0, 0.0]", "", "[[tools]]", "number = 1", 'description = "3.175 mm flat end mill, 12 mm flute"', 'kind = "flat"', "diameter = 3.175", "flute_length = 12.0", "", "[[setups]]", 'id = "setup1"', 'name = "Rotary 4th axis"', 'machine = "makera-z1-4axis"', 'kind = "rotary"', "clearance = 3.0", 'part = ["part"]', "spindle_rpm = 12000", "operations = []", "outputs = []", "", "[setups.stock]", 'shape = "cylinder"', "radius = 20.0", "length = 40.0", "", "[setups.holding]", 'kind = "rotary_chuck"', "tailstock = false", ""].join("\n"))],
      ["dense_hub_ascii.stl", readFileSync(big)],
    ]));
    await fresh();
    t0 = Date.now();
    await give("#projectOpenFile", project);
    await waitFor(async () => /^Opened/.test(await read("document.getElementById('status').textContent")) && (await partDrawn()), "the project opened", 180000 * SLACK).catch(() => {});
    const took2 = (Date.now() - t0) / 1000;
    await settled();
    const b2 = await beats();
    const d2 = await partDrawn();
    check("a big ASCII STL in a project (.marcam): opened with the page answering (longest wait under 2 s), how long said as it goes, the part drawn",
      b2.worst < 2000 && b2.said.some((t) => /^Reading dense_hub_ascii\.stl\.\.\./.test(t)) && !!d2 && d2.w > 50, JSON.stringify({ took: took2, ...b2, drawn: d2 }));
    // (opened, not planned: its Generate card is the page's, as for any project opened)
    const e2 = await read("({ error: document.getElementById('error').classList.contains('hidden') ? '' : document.getElementById('error').textContent, dialog: [...document.querySelectorAll('dialog')].some((d) => d.open && !d.classList.contains('embedded')) })");
    check("a big ASCII STL in a project: no dialog, no red error", !e2.error && !e2.dialog, JSON.stringify(e2));
    // broken: a vertex that is not numbers
    const bad = join(dir, "broken_ascii.stl");
    writeFileSync(bad, "solid broken\n facet normal 0 0 1\n  outer loop\n   vertex 0 0 0\n   vertex 1 0 x\n   vertex 0 1 0\n  endloop\n endfacet\nendsolid broken\n");
    await fresh();
    await give("#importStlFile", bad);
    await waitFor(() => read("!document.getElementById('error').classList.contains('hidden')"), "the error said", 30000).catch(() => {});
    const e = await read("({ error: document.getElementById('error').textContent, status: document.getElementById('status').textContent, state: document.body.dataset.state })");
    check("a broken ASCII STL: what is wrong said in red (the line), the page not left busy", /broken_ascii\.stl: line 5: a vertex/.test(e.error) && e.state !== "busy", JSON.stringify(e));
    await read("(() => { clearInterval(window.__beatId); document.getElementById('error').classList.add('hidden'); return true; })()");
    rmSync(dir, { recursive: true, force: true });
  }
  // ---------------------------------------------------------------- a project it cannot read
  // (a project with a tool entry the engine does not know, its description left out: opened as if
  // it were fine, "Opened", Generate offered, the reason only in the tree) opened: what is wrong
  // said in red, as the CLI says it; nothing offered to plan
  if (want("a project it cannot read")) {
    const dir = mkdtempSync(join(tmpdir(), "marcam-badtool-"));
    // (JSON, as the CLI and older pages write it, and a bundle's project is read: TOML is checked
    // as it is read)
    const file = join(dir, "bad_tool.marcam.json");
    writeFileSync(file, JSON.stringify({ schema_version: "0.2", name: "bad_tool", tools: [{ number: 1, kind: "flat", diameter: 3.175, flute_length: 12 }], setups: [{ id: "setup1", name: "Vise", machine: "makera-z1-4axis", kind: "vise", clearance: 3, part: [], spindle_rpm: 12000, operations: [], outputs: [], stock: { shape: "box", min: [0, 0, 0], max: [20, 20, 10] } }] }));
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    {
      const doc = await S("DOM.getDocument");
      const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
      await S("DOM.setFileInputFiles", { files: [file], nodeId });
    }
    await waitFor(() => read("!document.getElementById('error').classList.contains('hidden')"), "the error said", 30000).catch(() => {});
    await settled();
    const e = await read(`(() => { const vis = ${VISIBLE}; return { error: vis(document.getElementById('error')) ? document.getElementById('error').textContent : '', status: document.getElementById('status').textContent, generate: [...document.querySelectorAll('button')].some((b) => /^Generate$/.test(b.textContent.trim()) && vis(b)) || (vis(document.getElementById('emptyState')) && /\\bGenerate\\b/.test(document.getElementById('emptyState').textContent)) }; })()`);
    check("a project the engine cannot read (a tool entry it does not know): what is wrong said in red, as the CLI says it; not \"Opened\", nothing offered to plan",
      /^bad_tool\.marcam\.json: project 0\.2: .*ToolEntry/.test(e.error) && !/^Opened/.test(e.status) && !e.generate, JSON.stringify(e));
    await read("(() => { document.getElementById('error').classList.add('hidden'); return true; })()");
    rmSync(dir, { recursive: true, force: true });
  }
  // ---------------------------------------------------------------- a dense model, typed in
  // (Mar's impeller from OpenSCAD, 355,710 triangles: its indexed roughing refused, "set too fine
  // to plan", the work counted as if every triangle near each point were looked at) the finned
  // hub cut into 446,464 triangles on the 4th axis, Indexed roughing added, its X range typed a
  // key at a time as a person types it: never "too fine", nothing in red while it is typed,
  // planned, its cuts on the screen
  if (want("a dense model, typed in")) {
    const dense = join(mkdtempSync(join(tmpdir(), "marcam-dense-")), "dense_hub.stl");
    writeFileSync(dense, denserStl(readFileSync(join(root, "tests", "fixtures", "finned_hub.stl")), 4));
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
      await S("DOM.setFileInputFiles", { files: [dense], nodeId });
    }
    await waitFor(() => read("/dense_hub/.test(document.querySelector('#tree .tree-setup.active [data-act=part]')?.textContent || '')"), "the dense model", 120000 * SLACK).catch(() => {});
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
    await read("(() => { const s = document.getElementById('treeAddType'); s.value = 'rough3d:indexed'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#treeAdd");
    const lib = await waitFor(() => where("dialog[open] .tp-row", "Spiral O Metal 3\\.175 x 12"), "the library", 15000).catch(() => null);
    if (lib) await click("dialog[open] .tp-row", "Spiral O Metal 3\\.175 x 12");
    await waitFor(() => read("!!document.querySelector('#opForm [name=x_range]')"), "the roughing's form", 60000);
    await waitFor(() => read("document.body.dataset.state !== 'busy' && window.__marcam.planIdle()"), "planned", 300000 * SLACK).catch(() => {});
    await settled();
    // what the screen says while the range is typed, as it changes
    await read("(() => { window.__denseSeen = []; const grab = () => { const t = [document.getElementById('error')?.textContent || '', document.getElementById('opErrors')?.textContent || '', [...document.querySelectorAll('#tree .op-error')].map((e) => e.title).join(' ')].map((x) => x.trim()).filter(Boolean).join(' | '); if (t && window.__denseSeen.at(-1) !== t) window.__denseSeen.push(t); }; window.__denseWatch = setInterval(grab, 100); return true; })()");
    // (the X range under the form's "Advanced: coordinates typed by hand": opened as a person
    // opens it)
    // (asked of the fold itself: VISIBLE accepts an ancestor under its clamped point, so a field in a shut fold,
    // its box below the screen, counted as visible and the fold stayed shut)
    if (!(await read("!!document.getElementById('opAdvanced')?.open")) && (await where("#opAdvanced > summary"))) {
      await click("#opAdvanced > summary");
      await waitFor(() => read("!!document.getElementById('opAdvanced')?.open"), "the Advanced fold open", 10000);
      await sleep(300);
    }
    await read("document.querySelector('#opForm [name=x_range]').scrollIntoView({ block: 'center' }), true");
    await click("#opForm [name=x_range]");
    await key("a", 2);
    await key("Backspace");
    await sleep(700);
    for (const ch of "-12 0") {
      await type(ch);
      await sleep(700);
    }
    await S("Input.dispatchKeyEvent", { type: "keyDown", key: "Tab", code: "Tab", windowsVirtualKeyCode: 9 });
    await S("Input.dispatchKeyEvent", { type: "keyUp", key: "Tab", code: "Tab", windowsVirtualKeyCode: 9 });
    await sleep(1200);
    await waitFor(() => read("document.body.dataset.state !== 'busy' && window.__marcam.planIdle()"), "planned again", 300000 * SLACK).catch(() => {});
    await settled();
    const seen = await read("(clearInterval(window.__denseWatch), window.__denseSeen)");
    const end = await read(`(() => { const vis = ${VISIBLE}; const t = [...document.querySelectorAll('#tabs button')].find((b) => vis(b)); return { x: document.querySelector('#opForm [name=x_range]')?.value, tab: t?.textContent || '', status: document.getElementById('status').textContent.slice(0, 120), badge: document.querySelector('#tree .tree-op .op-state')?.className || '' }; })()`);
    const vr = await viewRect();
    const img = await shot("dense_model_typed");
    let px = 0;
    for (let y = vr[1]; y < vr[1] + vr[3]; y += 2)
      for (let x = vr[0]; x < vr[0] + vr[2]; x += 2) {
        const q = img.at(x, y);
        if (q[2] > 150 && q[2] > q[0] + 60 && q[2] > q[1] + 20) px++;
      }
    check("a dense model (446,464 triangles), Indexed roughing's X range typed a key at a time: never \"too fine to plan\", nothing in red while typed, planned with its cuts on the screen",
      !seen.some((m) => /too fine/i.test(m)) && seen.length === 0 && /-12/.test(end.x) && /OK|issue/.test(end.tab) && /planned/.test(end.badge) && px > 400,
      JSON.stringify({ seen, end, px }));
    await clean("a dense model typed in");
  }
  // ---------------------------------------------------------------- moved, the stock changed
  // (Mar: "something about moving the part and changing the stock got it all confused": the
  // ranges 70 mm off the part, "T2: radial depth 11.025 mm exceeds usable flute length", the
  // parting left where the part's back had been) a finned hub on the 4th axis, an indexed
  // roughing and a parting; the part's X, the bar's diameter and length typed and Fit to part
  // pressed, in different orders: after each the roughing's range and the parting are where they
  // were on the part; planned at the end, nothing in red. The range typed off the part: said so,
  // where each is, nothing of flutes
  if (want("moved, the stock changed")) {
    await S("Page.navigate", { url });
    await waitFor(() => read("!!document.getElementById('status') && !/Loading engine/i.test(document.getElementById('status').textContent) && document.body.dataset.state !== 'busy'"), "the app", 120000 * SLACK);
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    await click("#menuFile");
    await click("#menuFile button, #menuFile [role=menuitem], #menuFile li, #menuFile a", "^New");
    await settled();
    {
      const doc = await S("DOM.getDocument");
      const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#importStlFile" });
      await S("DOM.setFileInputFiles", { files: [join(root, "tests", "fixtures", "finned_hub.stl")], nodeId });
    }
    await waitFor(() => read("/finned_hub/.test(document.querySelector('#tree .tree-setup.active [data-act=part]')?.textContent || '')"), "the hub", 60000).catch(() => {});
    await settled();
    await click("#tree .tree-setup.active [data-act=setup]");
    await settled();
    if (await where("#treeDetails [data-setkind=rotary]")) {
      await click("#treeDetails [data-setkind=rotary]");
      await settled();
    }
    const fitIt = async () => {
      await click("#tree .tree-setup.active [data-act=stock]");
      await settled();
      await click("#stFit", "Fit to part");
      await settled();
    };
    await fitIt();
    const add = async (type) => {
      await read(`(() => { const s = document.getElementById('treeAddType'); s.value = '${type}'; s.dispatchEvent(new Event('change', { bubbles: true })); return s.value; })()`);
      await click("#treeAdd");
      const lib = await waitFor(() => where("dialog[open] .tp-row", "Spiral O Metal 3\\.175 x 12"), "the library", 6000).catch(() => null);
      if (lib) await click("dialog[open] .tp-row", "Spiral O Metal 3\\.175 x 12");
      await waitFor(() => read("!!document.querySelector('#opForm [name=feed]')"), "its form", 60000);
      await waitFor(() => read("document.body.dataset.state !== 'busy' && window.__marcam.planIdle()"), "planned", 300000 * SLACK).catch(() => {});
      await settled();
    };
    await add("rough3d:indexed");
    await add("parting");
    // (down to the hub: right through is more than the cutter's flutes)
    await typeInto("#opForm [name=stop_radius]", "6");
    await waitFor(() => read("document.body.dataset.state !== 'busy' && window.__marcam.planIdle()"), "planned", 300000 * SLACK).catch(() => {});
    await settled();
    // where the roughing's range and the parting are, along the bar from the part
    const onPart = () => read("(() => { const j = JSON.parse(document.getElementById('job').value); const st = j.setups.find((q) => q.operations?.some((o) => o.type === 'parting')); const m = j.models.find((q) => st.part.includes(q.id)); const t = (m.translate || [0])[0]; const g = st.operations.find((o) => o.type === 'parting'), r = st.operations.find((o) => o.x_range); return { t, at: [...r.x_range, g.x].map((v) => Math.round((v - t) * 100) / 100), stock: st.stock, x: r.x_range }; })()");
    const p0 = await onPart();
    const typeX = async (v) => {
      await click("#tree .tree-setup.active [data-act=part]");
      await settled();
      await openMore("partPane");
      await typeInto("#ptTX", String(Math.round(v * 1000) / 1000));
      await settled();
    };
    const typeStock = async (id, v) => {
      await click("#tree .tree-setup.active [data-act=stock]");
      await settled();
      await typeInto(id, String(v));
      await settled();
    };
    const len = p0.stock.length, dia = 2 * p0.stock.radius;
    const trail = [];
    let follow = true, moved = 0;
    for (const [what, f] of [
      ["X off the bar", () => typeX(p0.t + 71.6)],
      ["Fit to part", fitIt],
      ["its diameter", () => typeStock("#stDia", dia + 1)],
      ["its length", () => typeStock("#stLen", len + 8)],
      ["X 2 mm in", () => typeX(p0.t - 2)],
      ["its length again", () => typeStock("#stLen", len + 5)],
      ["X 4 mm in", () => typeX(p0.t - 4)],
      ["Fit to part again", fitIt],
      ["X 2 mm in again", () => typeX(p0.t - 2)],
    ]) {
      await f();
      const q = await onPart();
      if (trail.length && Math.abs(q.t - trail[trail.length - 1].t) > 0.5) moved++;
      trail.push({ what, t: q.t, at: q.at });
      if (q.at.join() !== p0.at.join()) follow = false;
    }
    check("the part moved along X, the bar's sizes typed, Fit to part, in different orders: the roughing's range and the parting stay where they were on the part", follow && moved >= 4, JSON.stringify({ p0: p0.at, trail }));
    await waitFor(() => read("document.body.dataset.state !== 'busy' && window.__marcam.planIdle()"), "planned in place", 300000 * SLACK).catch(() => {});
    await settled();
    const onIt = await read(`(() => { const vis = ${VISIBLE}; const e = document.getElementById('error'); return { error: e && vis(e) ? e.textContent.trim() : '', tab: [...document.querySelectorAll('#tabs button')].find((b) => vis(b))?.textContent || '', red: [...document.querySelectorAll('#tree .op-error')].filter((x) => vis(x)).map((x) => x.title) }; })()`);
    check("and they are planned there, nothing in red", !onIt.error && !onIt.red.length && /OK|issue/.test(onIt.tab), JSON.stringify(onIt));
    await click("#tree .tree-op");
    await settled();
    if (!(await read("!!document.getElementById('opAdvanced')?.open")) && (await where("#opAdvanced > summary"))) {
      await click("#opAdvanced > summary");
      await waitFor(() => read("!!document.getElementById('opAdvanced')?.open"), "the Advanced fold open", 10000);
      await sleep(300);
    }
    const keep = await read("document.querySelector('#opForm [name=x_range]').value");
    // (full-31: Advanced still folded, the field below the form's fold: the click landed on
    // Advanced's title and nothing was typed) the field brought into view (Advanced opened by the click above)
    await read("(() => { document.querySelector('#opForm [name=x_range]').scrollIntoView({ block: 'center' }); return true; })()");
    await sleep(300);
    await typeInto("#opForm [name=x_range]", "59.6 69.6");
    const offPart = await waitFor(() => read(`(() => { const vis = ${VISIBLE}; for (const e of document.querySelectorAll('body *')) if (!e.children.length && vis(e) && /is off the part, at/.test(e.textContent)) return e.textContent.trim(); return null; })()`), "said to be off the part", 60000).catch(() => null);
    check("its X range typed off the part: \"its X range 59.6 to 69.6 is off the part, at ... to ...\" on the screen, nothing of flutes", !!offPart && /X range 59\.6 to 69\.6 is off the part, at -?[0-9.]+ to -?[0-9.]+/.test(offPart) && !/flute/.test(offPart), offPart || "nothing said");
    await typeInto("#opForm [name=x_range]", keep);
    await waitFor(() => read("document.body.dataset.state !== 'busy' && window.__marcam.planIdle()"), "planned again", 300000 * SLACK).catch(() => {});
    await settled();
    await clean("moved, the stock changed");
    // (Mar: the parting's line dragged in the view, its side chosen, its X and depth in the form)
    // the parting selected: its X, its side and how deep in the form itself, not under Advanced;
    // its handles in the view; the X handle dragged moves the line, the form's X and the cuts, and
    // is held at the part's end; the depth handle the neck and the cuts; the side takes the groove
    // to the other side of the line; X and the depth typed move the handles and the cuts
    await click("#tree .tree-op .tree-label", "Parting");
    await settled();
    const parts = () => read(`(() => {
      const vis = ${VISIBLE};
      const st = window.__marcam.state, g = window.__marcam.partingHandles.state;
      const f = document.getElementById('opForm');
      // (a choice of 2 to 4 shown as its segmented control since the UI overhaul, its select hidden)
      const val = (n) => { const e = f?.elements[n]; return e && vis(e.__seg || e) && !e.closest('#opAdvanced') && !e.closest('#opMore') ? e.value : null; };
      let lo = Infinity, hi = -Infinity, deep = Infinity;
      for (const p of st.result?.programs || []) { let on = false, x = null, z = null; for (const l of String(p.gcode || '').split('\\n')) { if (/^\\(---/.test(l)) on = /parting at X/.test(l); if (!on) continue; const X = /X(-?[0-9.]+)/.exec(l), Z = /Z(-?[0-9.]+)/.exec(l); if (X) x = +X[1]; if (Z) z = +Z[1]; if (x != null && z != null && z < st.three.bounds.R - 0.5) { lo = Math.min(lo, x); hi = Math.max(hi, x); deep = Math.min(deep, z); } } }
      return { x: val('x'), side: val('side'), stop: val('stop_radius'), shown: !!g.root?.visible, line: g.ring ? +g.ring.position.x.toFixed(2) : null, neck: g.neck ? +g.neck.scale.y.toFixed(2) : null, band: g.now ? [g.now.lo, g.now.hi].map((v) => +v.toFixed(2)) : null, cuts: [lo, hi, deep].map((v) => +v.toFixed(2)), marks: (g.marks || []).filter((m) => m.visible).map((m) => +m.position.x.toFixed(2)), at: ['x', 'stop_radius'].map((k) => window.__marcam.partingHandles.screenOf(k)) };
    })()`);
    const replanned = async () => {
      await sleep(800);
      await waitFor(() => read("document.body.dataset.state !== 'busy' && window.__marcam.planIdle()"), "the parting planned", 300000 * SLACK).catch(() => {});
      await settled();
    };
    await read("document.querySelector('#opForm [name=x]')?.scrollIntoView({ block: 'center' }), true");
    const q0 = await parts();
    const before = await shot("parting_handles");
    const reds = (img) => {
      const r = [0, 0];
      for (const [i, k] of [[0, q0.at[0]], [1, q0.at[1]]])
        for (let y = -14; k && y <= 14; y++) for (let x = -14; x <= 14; x++) { const c = img.at(Math.round(k[0] + x), Math.round(k[1] + y)); if (i === 0 ? c[0] > 180 && c[1] < 140 && c[2] < 120 : c[2] > 180 && c[0] < 120) r[i]++; }
      return r;
    };
    check("a parting selected: its X, the tool's side and how deep in its form (not under Advanced or More), its handles on the screen (the X's red, the depth's blue)", q0.x != null && q0.side === "left" && q0.stop != null && q0.shown && q0.at[0] && q0.at[1] && reds(before).every((n) => n > 20), JSON.stringify({ q0, px: reds(before) }));
    // dragged along the bar, in the view's own direction of +X
    const ahead = async (k, mm) => {
      const a = await read(`(() => { const v = window.__marcam.state.three, g = window.__marcam.partingHandles.state; const h = ${JSON.stringify(k)} === 'x' ? g.ax : g.ar; const p = h.position.clone(); ${k === "x" ? `p.x += ${mm}` : `p.z += ${mm}`}; p.project(v.camera); const r = v.renderer.domElement.getBoundingClientRect(); return [r.left + ((p.x + 1) / 2) * r.width, r.top + ((1 - p.y) / 2) * r.height]; })()`);
      return a;
    };
    await drag(q0.at[0], await ahead("x", 6), 12);
    await replanned();
    const q1 = await parts();
    await shot("parting_x_dragged");
    check("its X handle dragged 6 mm along: the form's X, the line on the screen and the cuts moved there (the groove behind the line)", Math.abs(+q1.x - +q0.x - 6) < 0.5 && Math.abs(q1.line - +q1.x) < 0.01 && Math.abs(q1.cuts[1] - (+q1.x - 1.59)) < 0.05 && q1.cuts[1] > q0.cuts[1] + 5, JSON.stringify({ q0, q1 }));
    // back near the part's end: held there
    await drag(q1.at[0], await ahead("x", q1.marks[0] - +q1.x + 0.3), 12);
    await replanned();
    const q2 = await parts();
    check("dragged to within a hair of the part's back end (marked): held at it exactly", q2.marks.length === 2 && Math.abs(+q2.x - q2.marks[0]) < 0.001, JSON.stringify(q2));
    // the depth
    await drag(q2.at[1], await ahead("stop_radius", 2), 12);
    await replanned();
    const q3 = await parts();
    await shot("parting_depth_dragged");
    check("its depth handle dragged 2 mm up: the form's radius, the neck and the cuts follow", Math.abs(+q3.stop - +q2.stop - 2) < 0.5 && Math.abs(q3.neck - +q3.stop) < 0.01 && Math.abs(q3.cuts[2] - +q3.stop) < 0.02, JSON.stringify({ was: q2, now: q3 }));
    await drag(q3.at[1], await ahead("stop_radius", -60), 12);
    await replanned();
    const q4 = await parts();
    check("dragged far down: a neck of 0.2 mm radius left, never through", Math.abs(+q4.stop - 0.2) < 0.001, JSON.stringify(q4));
    await typeInto("#opForm [name=stop_radius]", "0");
    await replanned();
    const q0n = await parts();
    const neckNote = await read(`(() => { const vis = ${VISIBLE}; const e = document.getElementById('neckNote'); return e && vis(e) ? e.textContent : ''; })()`);
    check("0 typed as its depth: kept at a 0.2 mm neck, said under the fields, the cuts stop there (never right through)", q0n.stop === "0.2" && q0n.neck === 0.2 && Math.abs(q0n.cuts[2] - 0.2) < 0.02 && /Kept at a radius of 0.2 mm, not 0/.test(neckNote), JSON.stringify({ q0n, neckNote }));
    await typeInto("#opForm [name=stop_radius]", "6");
    await replanned();
    const q5 = await parts();
    check("6 typed as its depth: the neck drawn and the cuts down to it", q5.neck === 6 && Math.abs(q5.cuts[2] - 6) < 0.02, JSON.stringify(q5));
    await read("document.querySelector('#opForm [name=side]').scrollIntoView({ block: 'center' }), true");
    for (const [side, off] of [["right", 1.59], ["centered", 0], ["left", -1.59]]) {
      await read(`(() => { const e = document.querySelector('#opForm [name=side]'); e.value = '${side}'; e.dispatchEvent(new Event('change', { bubbles: true })); return true; })()`);
      await replanned();
      const q = await parts();
      await shot(`parting_side_${side}`);
      check(`the tool's side ${side}: the groove drawn and cut on that side of the line`, q.side === side && Math.abs((q.band[0] + q.band[1]) / 2 - (+q.x + off)) < 0.05 && Math.abs(q.cuts[0] - (+q.x + off)) < 0.05, JSON.stringify(q));
    }
    await typeInto("#opForm [name=x]", String(Math.round((q2.marks[0] + 4) * 100) / 100));
    await replanned();
    const q6 = await parts();
    check("its X typed: the line and the cuts there", Math.abs(q6.line - (q2.marks[0] + 4)) < 0.01 && Math.abs(q6.cuts[1] - (q6.line - 1.59)) < 0.05, JSON.stringify(q6));
    // (4 mm into the part, its fins: said in red, by name, the program's tab no longer OK)
    await openIssues();
    const into = await read(`(() => { const vis = ${VISIBLE}; const e = document.getElementById('gougeErrors'); const t = [...document.querySelectorAll('#tabs button')].find((b) => vis(b)); return { said: e && vis(e) ? e.textContent.trim() : '', tab: t?.textContent || '' }; })()`);
    check("the parting 4 mm into the part: said in red which operation cuts how deep into it and where, the tab not OK", /Cuts into the part: op2 parting cuts [0-9.]+ mm into the part, at X -/.test(into.said) && /issue/.test(into.tab), JSON.stringify(into));
    await typeInto("#opForm [name=x]", String(q2.marks[0]));
    await replanned();
    const clear = await read(`(() => { const vis = ${VISIBLE}; const e = document.getElementById('gougeErrors'); const t = [...document.querySelectorAll('#tabs button')].find((b) => vis(b)); return { said: e && vis(e) ? e.textContent.trim() : '', tab: t?.textContent || '' }; })()`);
    check("back at the part's end: nothing said, the tab OK", !clear.said && /OK/.test(clear.tab), JSON.stringify(clear));
    await clean("the parting's handles");
  }
  // ---------------------------------------------------------------- an odd count centred
  // (Mar's 5-blade impeller from OpenSCAD: made along Z, put on across the bar, turned by hand;
  // Center on axis by its box's middle, the hub 0.58 mm off the axis; its part handles drawn
  // over the playback's stock after) a short, wide five-blade star made along Z, off its axis,
  // imported on the 4th axis: put on along it as it turns; Center on axis puts where it turns
  // on the axis (not its box's middle); then a roughing, the Part selected (its handles there)
  // and Play: no handles drawn over the stock while it plays
  if (want("a part with a flat centred")) {
    // (op test parts: op_sculpt, a flat on one side, put on by its box's middle, 0.25 mm off its
    // axis) a bar with a flat, its axis off the origin: on the 4th axis, on its own axis
    const bar = join(mkdtempSync(join(tmpdir(), "marcam-flat-")), "flatbar.stl");
    writeFileSync(bar, flatBarStl(3, -2));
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
      await S("DOM.setFileInputFiles", { files: [bar], nodeId });
    }
    await waitFor(() => read("/flatbar/.test(document.querySelector('#tree .tree-setup.active [data-act=part]')?.textContent || '')"), "the bar", 60000).catch(() => {});
    await settled();
    await click("#tree .tree-setup.active [data-act=setup]");
    await settled();
    if (await where("#treeDetails [data-setkind=rotary]")) {
      await click("#treeDetails [data-setkind=rotary]");
      await settled();
    }
    await click("#tree .tree-setup.active [data-act=part]");
    await settled();
    await click("button[data-preset=axis]", "Center on axis");
    await settled();
    const b = await read("(async () => { const m = window.__marcam; const t = m.tree.state; const r = (await m.engine('meshTriangles', t.doc, { setup: t.setup }, m.state.mesh)).result; return r.bounds; })()");
    await shot("flat_bar_on_axis");
    // round about the axis: radius 7 every way but the flat's (6.5)
    const ends = b ? [-b[0][1], b[1][1], -b[0][2], b[1][2]].map((v) => +v.toFixed(3)).sort((p, q) => p - q) : [];
    check("a bar with a flat on one side, Center on axis: on its own axis (7 mm out every way but the flat's 6.5), not its box's middle (6.75 either way)",
      ends.length === 4 && Math.abs(ends[0] - 6.5) < 0.01 && ends.slice(1).every((v) => Math.abs(v - 7) < 0.01), JSON.stringify({ b, ends }));
  }

  if (want("an odd count centred")) {
    const star = join(mkdtempSync(join(tmpdir(), "marcam-star-")), "star5.stl");
    writeFileSync(star, starStl(0.7, -0.45));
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
      await S("DOM.setFileInputFiles", { files: [star], nodeId });
    }
    await waitFor(() => read("/star5/.test(document.querySelector('#tree .tree-setup.active [data-act=part]')?.textContent || '')"), "the star", 60000).catch(() => {});
    await settled();
    await click("#tree .tree-setup.active [data-act=setup]");
    await settled();
    if (await where("#treeDetails [data-setkind=rotary]")) {
      await click("#treeDetails [data-setkind=rotary]");
      await settled();
    }
    await click("#tree .tree-setup.active [data-act=part]");
    await settled();
    // where it turns, and its box's middle, as the engine reads the part now
    const where5 = () => read("(async () => { const m = window.__marcam; const t = m.tree.state; const r = (await m.engine('meshTriangles', t.doc, { setup: t.setup }, m.state.mesh)).result; return { axis: r.axis, mid: [(r.bounds[0][1] + r.bounds[1][1]) / 2, (r.bounds[0][2] + r.bounds[1][2]) / 2], length: r.bounds[1][0] - r.bounds[0][0], model: t.doc.models[0].axis }; })()");
    // (Mar: "it still looks like the impeller doesn't center correctly") put on the 4th axis, nothing
    // pressed: where it turns on the axis already, not its box's middle
    const put = await where5();
    check("the five-blade part put on the 4th axis, nothing pressed: where it turns on the axis (within 0.01 mm), not its box's middle",
      !!put.axis && Math.hypot(put.axis[0], put.axis[1]) < 0.01 && Math.hypot(put.mid[0], put.mid[1]) > 0.3, JSON.stringify(put));
    await click("button[data-preset=axis]", "Center on axis");
    await settled();
    const placed = await where5();
    check("a short, wide five-blade part made along Z: on the 4th axis along it as it turns; Center on axis: where it turns on the axis (within 0.01 mm), not its box's middle",
      Math.abs(placed.length - 10) < 0.01 && !!placed.axis && Math.hypot(placed.axis[0], placed.axis[1]) < 0.01 && Math.hypot(placed.mid[0], placed.mid[1]) > 0.3, JSON.stringify(placed));
    await click("#tree .tree-setup.active [data-act=stock]");
    await settled();
    if (await where("button", "^Fit to part$")) {
      await click("button", "^Fit to part$");
      await settled();
    }
    {
      // the stock fitted to it: still where it turns on the axis, the bar round that
      const fit = await where5();
      const bar = await read("window.__marcam.tree.state.doc.setups.find((x) => x.id === window.__marcam.tree.state.setup)?.stock");
      await shot("star_fitted_on_axis");
      check("the five-blade part, the stock fitted to it (Fit to part): where it turns still on the axis (within 0.01 mm)", !!fit.axis && Math.hypot(fit.axis[0], fit.axis[1]) < 0.01, JSON.stringify({ fit, bar }));
    }
    await read("(() => { const s = document.getElementById('treeAddType'); s.value = 'rotary_rough'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#treeAdd");
    const lib = await waitFor(() => where("dialog[open] .tp-row", "Ball nose 3\\.175 x 22"), "the library", 15000).catch(() => null);
    if (lib) await click("dialog[open] .tp-row", "Ball nose 3\\.175 x 22");
    await waitFor(() => read("!!document.getElementById('opForm')"), "the roughing's form", 60000).catch(() => {});
    await waitFor(() => read("document.body.dataset.state !== 'busy' && window.__marcam.planIdle()"), "planned", 240000 * SLACK).catch(() => {});
    await settled();
    // the Part selected: its handles
    await click("#tree .tree-setup.active [data-act=part]");
    await settled();
    await sleep(800);
    const vr = await viewRect();
    const before = handleColours(await shot("star_part_handles"), vr);
    const shownBefore = await handlesVisible();
    // Play, the stock on: no handles over it while it plays
    await waitFor(() => read("!document.getElementById('vtPlay').disabled"), "the play button enabled", 60000 * SLACK).catch(() => {});
    await click(".view-toggles button[title^='Play']");
    await waitFor(() => read("(() => { const m = window.__marcam.machining.state; return !!m.session && m.expanded; })()"), "the playback", 120000 * SLACK).catch(() => {});
    await sleep(2000);
    const during = handleColours(await shot("star_playing"), vr);
    const shownDuring = await handlesVisible();
    if (await read("window.__marcam.machining.state.playing")) await click("#simPlay");
    check("the Part selected, its handles; then Play: no part handles drawn over the stock as it plays",
      handlesOn(before) && shownBefore && !handlesOn(during) && !shownDuring, JSON.stringify({ before: before.n, during: during.n, shownBefore, shownDuring }));
    await clean("an odd count centred");
    // (Mar: "Center on axis: operation "op4": model "part" has no faces to select") Mar's impeller project
    // (a copy, where it is beside the checkout): Center on axis with a ticked operation on a painted
    // surface and one bounded by a picked face: moved, no error, both still planned, the picked face
    // found where the part is
    {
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
        await settled();
        await waitFor(() => read("document.body.dataset.state === 'done' && window.__marcam.planIdle()"), "planned", 600000 * SLACK).catch(() => {});
        // ticked as Mar has them (op3, bounded by a picked face, left off: it is too fine to plan
        // as it stands, moved or not); its picked face is found again all the same
        const before = await read("JSON.stringify(window.__marcam.tree.state.doc.setups[0].operations.map((o) => [o.id, o.enabled !== false, JSON.stringify(o.geometry || []).slice(0, 60), o.error || '']))");
        await click("#tree .tree-setup.active [data-act=part]");
        await settled();
        const placedBefore = await read("JSON.stringify(JSON.parse(document.getElementById('job').value).models[0].translate || null)");
        await click("button[data-preset=axis]", "Center on axis");
        // (full-14, the PC: the page still said done, every badge planned, while the picks were found
        // again where the part goes (picksMoved, seconds on the impeller); the move and its plan came
        // after, and the badges were read planning) the move in the project first, then planned
        await waitFor(async () => (await read("JSON.stringify(JSON.parse(document.getElementById('job').value).models[0].translate || null)")) !== placedBefore, "the part moved", 120000 * SLACK).catch(() => {});
        await settled();
        await waitFor(() => read("document.body.dataset.state === 'done' && window.__marcam.planIdle()"), "planned again", 600000 * SLACK).catch(() => {});
        const after = await read(`(async () => {
          const m = window.__marcam, t = m.tree.state, d = t.doc;
          const r = (await m.engine('meshTriangles', d, { setup: t.setup }, m.state.mesh)).result;
          const err = document.getElementById('error');
          return JSON.stringify({ axis: r.axis, translate: d.models[0].translate, error: err?.offsetParent ? err.textContent : '',
            ops: d.setups[0].operations.map((o) => [o.id, o.enabled !== false, JSON.stringify(o.geometry || []).slice(0, 60), o.error || '']),
            states: [...document.querySelectorAll('#tree .tree-op')].map((e) => e.dataset.op + ':' + (e.querySelector('.op-state')?.dataset.state || '')) });
        })()`).then(JSON.parse);
        await shot("impeller_centred_with_picks");
        const ok = (id) => after.ops.find((o) => o[0] === id)?.[3] === "" && after.states.includes(`${id}:planned`);
        check("Mar's impeller with a painted surface ticked and a picked face: Center on axis moves it onto the axis, no error, its ticked operations planned, the picked face found where it is now",
          !after.error && !!after.axis && Math.hypot(after.axis[0], after.axis[1]) < 0.01 && ["op1", "op2", "op4"].every(ok) && after.ops.find((o) => o[0] === "op3")[2] !== JSON.parse(before).find((o) => o[0] === "op3")[2],
          JSON.stringify({ before: JSON.parse(before), after }).slice(0, 900));
        await clean("Mar's impeller centred with its picks");
      }
    }
  }
  // ---------------------------------------------------------------- planning in step
  // (Mar, 2026-12-09: ":8010 is good to merge") the page cross-origin isolated, as :8000 is served:
  // Mar's impeller (a copy, where it is beside the checkout) opened and planned by the planner and the
  // pool's workers in step (sets of answers handed between them), then opened again with
  // ?testNoStep, planned by one worker: the same G-code
  // (Mar, 2026-12-10: "if you load a project with planned toolpaths, they might not show up and the
  // progress wheels while regenerating don't work") Mar's knob (a local fixture), opened: planned on
  // opening, in step across the workers; while it plans its toolpaths drawn as they come and its
  // operations' wheels going on one after another; then the results' toolpaths drawn
  if (want("an opened project plans with its wheels and its lines")) {
    const local = process.env.MARCAM_FIXTURES_LOCAL || join(testsDir, "..", "..", "..", "fixtures-local");
    for (const name of (process.env.MARCAM_EYE_OPEN_FILES || "knob4.marcam").split(",")) {
      const file = join(local, name);
      if (!existsSync(file)) { console.log(`      (skipped: no ${name} beside the checkout)`); continue; }
      for (const q of (process.env.MARCAM_EYE_OPEN_QS || "").split(",")) {
        const u = q ? url + (url.includes("?") ? "&" : "?") + q : url;
        await S("Page.navigate", { url: u });
        await appUp();
        await sleep(1000);
        await read("(() => { window.confirm = () => true; return true; })()");
        const doc = await S("DOM.getDocument");
        const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
        await S("DOM.setFileInputFiles", { files: [file], nodeId });
        const probe = `(() => { const M = window.__marcam; const pp = M.planProgress; const pd = M.partialDrawn(); const ring = [...document.querySelectorAll('#tree .tree-op .op-state')].map((e) => e.dataset.stateFor + ':' + e.dataset.state + (e.style.getPropertyValue('--p') ? '@' + e.style.getPropertyValue('--p') : '')).join(' '); return { t: Math.round(performance.now()), planning: !!M.state.planning, busy: document.body.dataset.state, pp: pp ? { op: pp.op, done: pp.done.size, f: pp.f == null ? null : +pp.f.toFixed(3), opF: pp.opF == null ? null : +pp.opF.toFixed(3) } : null, segs: Math.round(pd.segs), lineOps: pd.ops.length, step: M.lastStep ? { sets: M.lastStep.sets, inStep: M.lastStep.inStep, alone: M.lastStep.alone, waitedMs: Math.round(M.lastStep.waitedMs || 0) } : null, ring, result: !!M.state.result, paths: !!M.state.three?.groups?.path?.visible }; })()`;
        const line = [];
        const t0 = Date.now();
        let started = false;
        for (let i = 0; i < 2400; i++) {
          const x = await read(probe);
          line.push(x);
          started ||= x.planning;
          if (started && !x.planning && x.busy !== "busy" && (await read("window.__marcam.planIdle()"))) break;
          await sleep(250);
        }
        await settled();
        const end = await read(probe);
        const shownNow = await read("(() => { const m = window.__marcam.state.machining; const v = window.__marcam.state.three; return { machiningPaths: !!m?.pathsOf, covered: !!window.__marcam.pathsCovered?.(m?.pathsOf), legacy: !!v?.groups?.path?.visible, partial: window.__marcam.partialLines() }; })()");
        const planning = line.filter((x) => x.planning);
        const ppSeen = planning.filter((x) => x.pp).length;
        const segsMax = Math.max(0, ...planning.map((x) => x.segs));
        const ops = [...new Set(planning.map((x) => x.pp?.op).filter(Boolean))];
        console.log(`      [${name} ${q || "in step"}] ${((Date.now() - t0) / 1000).toFixed(1)} s, ${planning.length} samples planning, progress in ${ppSeen}, ops named ${ops.length}, lines max ${segsMax} segs; end ${JSON.stringify(end)} ${JSON.stringify(shownNow)}`);
        for (const x of line.filter((_, i) => i % 8 === 0).slice(0, 60)) console.log("        " + JSON.stringify(x).slice(0, 400));
        // (the old wheels: a helper's place taken as the plan's, the one at work shown planned, or
        // the plan going back to an operation it had left)
        const stateOf = (x, op) => (x.ring.split(" ").find((r) => r.startsWith(op + ":")) || "").split(":")[1]?.split("@")[0];
        const atButDone = planning.filter((x) => x.pp?.op && stateOf(x, x.pp.op) !== "planning").map((x) => `${x.t}:${x.pp.op}:${stateOf(x, x.pp.op)}`);
        const order = [];
        for (const x of planning) if (x.pp?.op && order[order.length - 1] !== x.pp.op) order.push(x.pp.op);
        const back = order.filter((o, i) => order.indexOf(o) !== i);
        check(`${name} (${q || "in step"}) opened: while it plans, its operations' wheels go on in turn (the one at work planning, never back to one it left)`, planning.length > 0 && ppSeen > planning.length / 3 && ops.length > 1 && !atButDone.length && !back.length, JSON.stringify({ samples: planning.length, ppSeen, order, atButDone: atButDone.slice(0, 8), back }));
        check(`${name} (${q || "in step"}) opened: while it plans, its toolpaths drawn as they come`, segsMax > 0, String(segsMax));
        check(`${name} (${q || "in step"}) opened: planned, its toolpaths shown`, end.result && !shownNow.covered && (shownNow.machiningPaths || shownNow.legacy), JSON.stringify({ end, shownNow }));
      }
    }
    await clean("an opened project plans with its wheels and its lines");
  }
  // (Mar, 2026-12-10: "Face the walls" on his impeller's flowline over both blade sides refused as
  // "too fine to plan") a copy of his impeller-15 (a local fixture: its flowline alone, both sides,
  // Y offset 0, Face the walls on) opened: planned, not refused; Y varies along the passes with A
  if (want("flowline facing the walls plans")) {
    const local = process.env.MARCAM_FIXTURES_LOCAL || join(testsDir, "..", "..", "..", "fixtures-local");
    const file = join(local, "impeller-15-face-walls.marcam");
    if (!existsSync(file)) console.log("      (skipped: no impeller-15-face-walls.marcam beside the checkout)");
    else {
      await S("Page.navigate", { url });
      await appUp();
      await sleep(1000);
      await read("(() => { window.confirm = () => true; return true; })()");
      const doc = await S("DOM.getDocument");
      const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
      const t0 = Date.now();
      await S("DOM.setFileInputFiles", { files: [file], nodeId });
      await waitFor(() => read("/impeller-15/.test(document.title)"), "the project open", 60000).catch(() => {});
      await settled();
      await waitFor(() => read("!window.__marcam.state.planning && document.body.dataset.state !== 'busy' && (!!window.__marcam.state.result || !!window.__marcam.state.planError)"), "planned", 900000 * SLACK).catch(() => {});
      const r = await read(`(() => {
        const M = window.__marcam; const res = M.state.result;
        const g = (res?.programs || []).map((p) => p.gcode).join(String.fromCharCode(10));
        let ys = [], as = [];
        for (const l of g.split(String.fromCharCode(10))) { if (!/^G1/.test(l)) continue; const y = /Y(-?[0-9.]+)/.exec(l); const a = /A(-?[0-9.]+)/.exec(l); if (y) ys.push(+y[1]); if (a) as.push(+a[1]); }
        const span = (v) => v.length ? Math.max(...v) - Math.min(...v) : 0;
        return { error: M.state.planError?.message?.slice(0, 160) || document.getElementById('error')?.textContent?.slice(0, 160) || '', programs: res?.programs?.length || 0, yMoves: ys.length, yDistinct: new Set(ys.map((y) => y.toFixed(2))).size, ySpan: +span(ys).toFixed(2), aSpan: +span(as).toFixed(1) };
      })()`);
      r.s = Math.round((Date.now() - t0) / 1000);
      check(`Mar's impeller flowline, both blade sides facing the walls: planned, not refused (in ${r.s} s)`, r.programs > 0 && !/too fine/.test(r.error), JSON.stringify(r));
      check("facing the walls: Y varies along the passes with A (many Y values, over a millimetre)", r.yDistinct > 50 && r.ySpan > 1 && r.aSpan > 30, JSON.stringify(r));
      await clean("flowline facing the walls plans");
    }
  }
  // (Mar, 2026-12-17: "An operation should never overmachine into a region thats not picked") the
  // op test impeller with only its hub picked for the rotary flowline
  // (tests/fixtures/picks_strict/impeller_hub.marcam), opened as a person opens a project: the
  // passes end clear of the end shoulder at X -11 (the 2 mm ball's side 0.02 mm off it, its tip no
  // lower in X than -9.98), not touching it: until 2026-12-17 they ran to -9.9999, and each lift
  // and plunge there rubbed the shoulder's wall
  if (want("flowline stays on the picked hub")) {
    const file = join(testsDir, "..", "..", "tests", "fixtures", "picks_strict", "impeller_hub.marcam");
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    const doc = await S("DOM.getDocument");
    const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
    await S("DOM.setFileInputFiles", { files: [file], nodeId });
    await waitFor(() => read("/picks_strict_hub/.test(document.getElementById('job').value)"), "the project open", 60000).catch(() => {});
    await settled();
    await waitFor(() => read("document.body.dataset.state === 'done' && window.__marcam.planIdle() && !!window.__marcam.state.result"), "planned", 600000 * SLACK).catch(() => {});
    const r = await read(`(() => {
      const M = window.__marcam; const res = M.state.result;
      const g = (res?.programs || []).map((p) => p.gcode || '').join(String.fromCharCode(10));
      const xs = [];
      let mode = 0;
      for (const l of g.split(String.fromCharCode(10))) { const c = l.split('(')[0].split(';')[0].toUpperCase(); const gm = /G0*([0-3])(?![0-9])/.exec(c); if (gm) mode = +gm[1]; if (mode === 0) continue; const m = /X(-?[0-9.]+)/.exec(c); if (m) xs.push(+m[1]); }
      const op = JSON.parse(document.getElementById('job').value).setups[0].operations.find((o) => o.type === 'rotary_flowline');
      const e = document.getElementById('error');
      return { error: e && e.offsetParent ? e.textContent.slice(0, 160) : '', programs: res?.programs?.length || 0, feeds: xs.length, minX: xs.length ? Math.min(...xs) : null, picked: (op?.geometry || []).flatMap((g) => g.ids || []) };
    })()`);
    await shot("flowline_hub_picked");
    check("the op test impeller's flowline with only the hub picked: planned, the hub alone picked", r.programs > 0 && !r.error && r.picked.length === 1 && r.picked[0] === "f5e43e8a0", JSON.stringify(r));
    check("its passes end clear of the unpicked end shoulder (no feed move past X -9.98, and they reach to -9.9)", r.minX !== null && r.minX >= -9.9805 && r.minX <= -9.9, JSON.stringify(r));
    await clean("flowline stays on the picked hub");
  }
  // A rotary wall finishing with only the op test impeller's hub picked, upright over the axis
  // (tests/fixtures/picks_strict/impeller_wall_hub.marcam): the hub has no wall to follow, so it
  // cuts nothing and says so; until 2026-12-18 all of its 1640 poses on the part were on the
  // unpicked blade walls, up to 3.05 mm from the hub
  if (want("rotary wall keeps off unpicked walls")) {
    const file = join(testsDir, "..", "..", "tests", "fixtures", "picks_strict", "impeller_wall_hub.marcam");
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    const doc = await S("DOM.getDocument");
    const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
    await S("DOM.setFileInputFiles", { files: [file], nodeId });
    await waitFor(() => read("/picks_strict_wall_hub/.test(document.getElementById('job').value)"), "the project open", 60000).catch(() => {});
    await settled();
    await waitFor(() => read("document.body.dataset.state === 'done' && window.__marcam.planIdle() && !!window.__marcam.state.result"), "planned", 600000 * SLACK).catch(() => {});
    const r = await read(`(() => {
      const res = window.__marcam.state.result;
      const g = (res?.programs || []).map((p) => p.gcode || '').join(String.fromCharCode(10));
      let mode = 0, feeds = 0;
      for (const l of g.split(String.fromCharCode(10))) { const c = l.split('(')[0].split(';')[0].toUpperCase(); const gm = /G0*([0-3])(?![0-9])/.exec(c); if (gm) mode = +gm[1]; if (mode !== 0 && /[XYZA]-?[0-9.]/.test(c)) feeds++; }
      const op = JSON.parse(document.getElementById('job').value).setups[0].operations.find((o) => o.type === 'rotary_wall');
      const warns = (res?.programs || []).flatMap((p) => p.warnings || []);
      const e = document.getElementById('error');
      return { error: e && e.offsetParent ? e.textContent.slice(0, 160) : '', programs: res?.programs?.length || 0, feeds, faces: op?.faces || [], said: warns.filter((w) => /no wall of the picked faces/.test(w)).length, bar: /no wall of the picked faces/.test(document.body.innerText) };
    })()`);
    await shot("rotary_wall_hub_picked");
    check("the op test impeller's rotary wall with only the hub picked, upright: planned, the hub alone picked", r.programs > 0 && !r.error && r.faces.length === 1 && r.faces[0] === "f5e43e8a0", JSON.stringify(r));
    check("it cuts nothing (no feed move: no wall of the picks to follow) and says why", r.feeds === 0 && r.said > 0, JSON.stringify(r));
    await clean("rotary wall keeps off unpicked walls");
  }
  // A rotary parallel finishing with only op_sculpt's revolved band picked
  // (tests/fixtures/picks_strict/sculpt_parallel.marcam: setup 2's op6 alone, X -19 to -10): its
  // passes stay clear of the shoulder beyond the band. Until 2026-12-18 414 of its feed moves were
  // at X -10, the band's end, the ball's side against the shoulder there (9 poses 2.65 mm onto
  // it); now 64, and the end ring is cut held off the wall, just short of X -10.02 (157 feed moves
  // between X -10.15 and -10.02, 20 before)
  if (want("rotary parallel stays on the picks")) {
    const file = join(testsDir, "..", "..", "tests", "fixtures", "picks_strict", "sculpt_parallel.marcam");
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    const doc = await S("DOM.getDocument");
    const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
    await S("DOM.setFileInputFiles", { files: [file], nodeId });
    await waitFor(() => read("/picks_strict_sculpt_parallel/.test(document.getElementById('job').value)"), "the project open", 60000).catch(() => {});
    await settled();
    await waitFor(() => read("document.body.dataset.state === 'done' && window.__marcam.planIdle() && !!window.__marcam.state.result"), "planned", 600000 * SLACK).catch(() => {});
    const r = await read(`(() => {
      const res = window.__marcam.state.result;
      const g = (res?.programs || []).map((p) => p.gcode || '').join(String.fromCharCode(10));
      let mode = 0, feeds = 0, atEnd = 0, held = 0;
      for (const l of g.split(String.fromCharCode(10))) { const c = l.split('(')[0].split(';')[0].toUpperCase(); const gm = /G0*([0-3])(?![0-9])/.exec(c); if (gm) mode = +gm[1]; if (mode === 0) continue; const m = /X(-?[0-9.]+)/.exec(c); if (m) { feeds++; if (+m[1] >= -10.02) atEnd++; else if (+m[1] > -10.15) held++; } }
      const op = JSON.parse(document.getElementById('job').value).setups[0].operations.find((o) => o.type === 'rotary_parallel');
      const e = document.getElementById('error');
      return { error: e && e.offsetParent ? e.textContent.slice(0, 160) : '', programs: res?.programs?.length || 0, feeds, atEnd, held, picked: (op?.geometry || []).flatMap((g) => g.ids || []) };
    })()`);
    await shot("rotary_parallel_band_picked");
    check("op_sculpt's rotary parallel with only the revolved band picked: planned, the band alone picked", r.programs > 0 && !r.error && r.picked.length === 1 && r.picked[0] === "f47eb9e68", JSON.stringify(r));
    check("its passes cut the band (over 3000 feed moves) and few at X -10, where the ball's side met the shoulder (64 now, 414 before)", r.feeds > 3000 && r.atEnd <= 150, JSON.stringify(r));
    check("the end ring is still cut, held off the wall just short of it (over 100 feed moves between X -10.15 and -10.02: 157 now, 20 before)", r.held > 100, JSON.stringify(r));
    await clean("rotary parallel stays on the picks");
  }
  if (want("planning in step across the workers")) {
    const local = process.env.MARCAM_FIXTURES_LOCAL || join(testsDir, "..", "..", "..", "fixtures-local");
    const file = join(local, "impeller-adaptive-finish.marcam");
    const isolated = await read("globalThis.crossOriginIsolated === true");
    check("the page is cross-origin isolated, as :8000 serves it", isolated, String(isolated));
    if (!existsSync(file)) console.log("      (skipped: no impeller-adaptive-finish.marcam beside the checkout)");
    else {
      const planOnce = async (u) => {
        await S("Page.navigate", { url: u });
        await appUp();
        await sleep(1000);
        await read("(() => { window.confirm = () => true; return true; })()");
        const doc = await S("DOM.getDocument");
        const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
        await S("DOM.setFileInputFiles", { files: [file], nodeId });
        await waitFor(() => read("/impeller-adaptive-finish/.test(document.getElementById('job').value)"), "the project open", 60000).catch(() => {});
        await settled();
        const t0 = Date.now();
        await waitFor(() => read("document.body.dataset.state === 'done' && window.__marcam.planIdle() && !!window.__marcam.state.result"), "planned", 600000 * SLACK).catch(() => {});
        return read(`(async () => {
          const progs = window.__marcam.state.result?.programs || [];
          const text = progs.map((p) => p.name + String.fromCharCode(10) + p.gcode).join(String.fromCharCode(10));
          const d = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(text));
          return { ms: ${Date.now() - t0}, programs: progs.length, bytes: text.length, sha: [...new Uint8Array(d)].slice(0, 8).map((x) => x.toString(16).padStart(2, '0')).join(''), step: window.__marcam.lastStep || null };
        })()`);
      };
      // (off by default since 2026-12-10: asked for)
      const inStep = await planOnce(url + (url.includes("?") ? "&" : "?") + "planHelpers=3");
      const alone = await planOnce(url + (url.includes("?") ? "&" : "?") + "testNoStep");
      check("Mar's impeller planned in step: the pool's workers shared its sets of answers", !!inStep.step && inStep.step.sets > 0 && inStep.step.inStep > 0, JSON.stringify(inStep));
      check("the same G-code as planned by one worker", inStep.programs > 0 && inStep.sha === alone.sha && inStep.bytes === alone.bytes, JSON.stringify({ inStep, alone }));
      await clean("planning in step across the workers");
    }
  }
}
