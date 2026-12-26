// usereye: the 4th axis's operations: rest roughing, parallel, flowline, picks finer than faces, a
// tapered ball, wall finishing, deburr, pocket roughing; an overloaded operation, knurl.
// Run by web/tests/usereye.mjs, in its order (after the views before it); the harness (the browser,
// check, shot, want, SECTION_S, the options) is ./common.mjs. The helpers it takes from the views
// before it come in `shared`.

import { mkdtempSync, readdirSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { sleep, waitFor } from "../harness.mjs";
import { B, S, SLACK, SUMMARY_LINES, VISIBLE, appUp, check, clean, click, drag, key, openIssues, read, root, shot,
  stockToggleOn, type, url, viewRect, want, where } from "./common.mjs";

export default async function (shared) {
  const { openMore, settled } = shared;
  // ---------------------------------------------------------------- rest roughing on the 4th axis
  // (Mar's impeller: the hub under the blades no index of the roughing reached, the ball's
  // finish buried in it) the overhang fixture on the 4th axis: Indexed roughing (3+1), then
  // Rotary roughing (mesh) with a ball and "rest" ticked (a click): it plans its passes along
  // X only where stock is left (the 3D in-process stock), clean
  // (the G-code's comments never nested since v1.2.12: "(--- rest roughing [along X] ---)")
  if (want("rest roughing on the 4th axis")) {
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
    const addType = async (type, toolRe) => {
      await read(`(() => { const s = document.getElementById('treeAddType'); s.value = '${type}'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()`);
      await click("#treeAdd");
      const lib = await waitFor(() => where("dialog[open] .tp-row", toolRe), "the library", 15000).catch(() => null);
      if (lib) await click("dialog[open] .tp-row", toolRe);
      await waitFor(() => read("!!document.getElementById('opForm')"), "the form", 60000);
      await settled();
    };
    await addType("rough3d:indexed", "Spiral O Metal 3\.175 x 12");
    await addType("rotary_rough", "Ball nose 3\.175 x 22");
    await read("document.querySelector('#opForm [name=rest]')?.scrollIntoView({ block: 'center' }), true");
    await click("#opForm [name=rest]");
    await settled();
    await waitFor(() => read("document.body.dataset.state !== 'busy'"), "planned", 240000 * SLACK).catch(() => {});
    await settled();
    const rr = await read(`(() => { const vis = ${VISIBLE}; const d = JSON.parse(document.getElementById('job').value); const op = d.setups[0].operations.find((o) => o.type === 'rotary_rough'); const all = (window.__marcam.state.result?.programs || []).map((p) => p.gcode || '').join(' '); const t = ${SUMMARY_LINES}; return { rest: op?.rest === true, along: /rest roughing [([]along X[)\\]]/.test(all), tabs: [...document.querySelectorAll('#tabs button')].filter((b) => vis(b)).map((b) => b.textContent), verifier: t.filter((x) => /^Verifier/.test(x)).sort((a, b) => a.length - b.length)[0] || '', gouge: t.filter((x) => /^Gouge check/.test(x)).sort((a, b) => a.length - b.length)[0] || '', error: vis(document.getElementById('error')) ? document.getElementById('error').textContent : '' }; })()`);
    await shot("rest_roughing");
    check("rotary rest roughing after indexed roughing (rest ticked by a click): planned along X where stock is left, clean (no verifier issue, no gouge)",
      rr.rest && rr.along && rr.tabs.length && rr.tabs.every((x) => /OK/.test(x)) && /0 issues/.test(rr.verifier) && (!rr.gouge || /deepest 0\.0[0-1]\d* mm/.test(rr.gouge)) && !rr.error, JSON.stringify(rr));
    // (Mar's impeller: a full step where the rest is thin, two half steps where a pass would
    // take too much; by default 1.5 times the tool's normal bite, nothing new in the form) a
    // "Max bite" typed in under More: its passes over it go in two (more of them), clean
    const restCode = `(() => { const d = JSON.parse(document.getElementById('job').value); const op = d.setups[0].operations.find((o) => o.type === 'rotary_rough'); const g = (window.__marcam.state.result?.programs || []).map((p) => p.gcode || '').join(' '); const i = g.search(/rest roughing [([]along X[)\\]]/); const tail = i < 0 ? '' : g.slice(i); const fs = [...tail.matchAll(/G1[^F]*F([0-9]+)/g)].map((m) => +m[1]); const tl = (d.tools || []).find((t) => t.number === op?.tool); return { ball: /ball/i.test(tl?.description || tl?.tool || ''), feed: op?.feed, maxBite: op?.max_bite ?? null, limit: (tail.match(/at most ([0-9.]+) mm3 a mm a pass/) || [])[1] || null, lines: tail.split(String.fromCharCode(10)).length, slowest: fs.length ? Math.min(...fs.filter((f) => f > op.plunge_feed + 1)) : null, slower: fs.filter((f) => f > op.plunge_feed + 1 && f < op.feed).length }; })()`;
    const before = await read(restCode);
    const mbCss = "#opForm [name=max_bite]";
    const folded = await read(`(() => { const d = document.querySelector('${mbCss}')?.closest('details'); return !!d && !d.open; })()`);
    if (folded) await click(`#opForm details:has([name=max_bite]) > summary`);
    await read(`document.querySelector('${mbCss}')?.scrollIntoView({ block: 'center' }), true`);
    await click(mbCss);
    await key("a", 2);
    for (const ch of "0.3") await type(ch);
    await S("Input.dispatchKeyEvent", { type: "keyDown", key: "Tab", code: "Tab", windowsVirtualKeyCode: 9 });
    await S("Input.dispatchKeyEvent", { type: "keyUp", key: "Tab", code: "Tab", windowsVirtualKeyCode: 9 });
    await settled();
    await waitFor(() => read("document.body.dataset.state !== 'busy'"), "planned", 240000 * SLACK).catch(() => {});
    await settled();
    const after = await read(restCode);
    const rb = await read(`(() => { const vis = ${VISIBLE}; const t = ${SUMMARY_LINES}; return { tabs: [...document.querySelectorAll('#tabs button')].filter((b) => vis(b)).map((b) => b.textContent), verifier: t.filter((x) => /^Verifier/.test(x)).sort((a, b) => a.length - b.length)[0] || '', gouge: t.filter((x) => /^Gouge check/.test(x)).sort((a, b) => a.length - b.length)[0] || '', error: vis(document.getElementById('error')) ? document.getElementById('error').textContent : '' }; })()`);
    await shot("rest_roughing_max_bite");
    check("rest roughing: its Max bite empty, folded under More (nothing new in the form), the limit worked out (1.5 x the 3.175 tool's normal bite: a ball's 5.94, a flat's 7.56); typed in there (0.3 mm3/mm): passes in two where over it, clean",
      folded && before.maxBite === null && before.limit === (before.ball ? "5.94" : "7.56") && after.maxBite === 0.3 && after.limit === "0.30" && after.lines > before.lines && rb.tabs.every((x) => /OK/.test(x)) && /0 issues/.test(rb.verifier) && (!rb.gouge || /deepest 0\.0[0-1]\d* mm/.test(rb.gouge)) && !rb.error, JSON.stringify({ folded, before, after, rb }));
    await clean("rest roughing on the 4th axis");
  }
  // ---------------------------------------------------------------- rotary parallel (4-axis simultaneous)
  // (Mar: real simultaneous 4-axis toolpaths) the overhang fixture on the 4th axis: Rotary
  // parallel picked from the menu with a ball, as it comes (a spiral: X and A together, a full
  // turn at each end), then its Style switched to Circular (rings round the axis): each
  // planned, clean (no verifier issue, no gouge, no red)
  if (want("rotary parallel (4-axis simultaneous)")) {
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
    const offered = await read("[...document.getElementById('treeAddType').options].some((o) => o.value === 'rotary_parallel' && /Rotary parallel/.test(o.textContent))");
    await read("(() => { const s = document.getElementById('treeAddType'); s.value = 'rotary_parallel'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#treeAdd");
    const lib = await waitFor(() => where("dialog[open] .tp-row", "Ball nose 3\.175 x 22"), "the library", 15000).catch(() => null);
    if (lib) await click("dialog[open] .tp-row", "Ball nose 3\.175 x 22");
    await waitFor(() => read("JSON.parse(document.getElementById('job').value).setups[0].operations.some((o) => o.type === 'rotary_parallel')"), "rotary parallel added", 60000);
    await settled();
    await waitFor(() => read("document.body.dataset.state !== 'busy'"), "planned", 240000 * SLACK).catch(() => {});
    await settled();
    const parallelState = `(() => { const vis = ${VISIBLE}; const d = JSON.parse(document.getElementById('job').value); const op = d.setups[0].operations.find((o) => o.type === 'rotary_parallel'); const g = (window.__marcam.state.result?.programs || []).map((p) => p.gcode || '').join(String.fromCharCode(10)).split(String.fromCharCode(10)); const t = ${SUMMARY_LINES}; return { pattern: op?.pattern, ...(() => { let x = null, a = null, xa = 0, aOnly = 0; for (const l of g) { if (!/^G1 /.test(l)) { const mx = l.match(/X(-?[0-9.]+)/), ma = l.match(/A(-?[0-9.]+)/); if (mx) x = +mx[1]; if (ma) a = +ma[1]; continue; } const mx = l.match(/X(-?[0-9.]+)/), ma = l.match(/A(-?[0-9.]+)/); const nx = mx ? +mx[1] : x, na = ma ? +ma[1] : a; if (nx !== x && na !== a) xa++; else if (nx === x && na !== a) aOnly++; x = nx; a = na; } return { xa, aOnly }; })(), tabs: [...document.querySelectorAll('#tabs button')].filter((b) => vis(b)).map((b) => b.textContent), verifier: t.filter((x) => /^Verifier/.test(x)).sort((a, b) => a.length - b.length)[0] || '', gouge: t.filter((x) => /^Gouge check/.test(x)).sort((a, b) => a.length - b.length)[0] || '', error: vis(document.getElementById('error')) ? document.getElementById('error').textContent : '' }; })()`;
    const okPlan = (r) => r.tabs.length && r.tabs.every((x) => /OK/.test(x)) && /0 issues/.test(r.verifier) && (!r.gouge || /deepest 0[.]0[0-1][0-9]* mm/.test(r.gouge)) && !r.error;
    const spiral = await read(parallelState);
    await shot("rotary_parallel_spiral");
    check("rotary parallel, offered in the menu and picked with a ball: a spiral, X and A moving together, clean",
      offered && spiral.pattern === "spiral" && spiral.xa > 100 && okPlan(spiral), JSON.stringify({ offered, spiral }));
    // its Style switched to Circular in its form
    await read("document.querySelector('#opForm [name=pattern]')?.scrollIntoView({ block: 'center' }), true");
    await read("(() => { const s = document.querySelector('#opForm [name=pattern]'); s.value = 'circular'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await settled();
    await waitFor(() => read("document.body.dataset.state !== 'busy'"), "planned", 240000 * SLACK).catch(() => {});
    await settled();
    const circular = await read(parallelState);
    await shot("rotary_parallel_circular");
    check("rotary parallel's Style switched to Circular: rings round the axis (the A axis turning at fixed X), clean",
      circular.pattern === "circular" && circular.aOnly > 100 && okPlan(circular), JSON.stringify(circular));
    // (Mar 12-19: "B and C should be options that can be selected as part of the operation")
    // its Ring spacing: shown with Circular, Even (plan view) as it comes; Mean slope and
    // Steepest slope each plan with more rings on a part that slopes, the choice kept in the
    // project and in a saved .marcam opened again
    {
      const spacing = () => read("(() => { const d = JSON.parse(document.getElementById('job').value); const op = d.setups[0].operations.find((o) => o.type === 'rotary_parallel'); const sel = document.querySelector('#opForm [name=ring_spacing]'); const g = (window.__marcam.state.result?.programs || []).map((p) => p.gcode || '').join(String.fromCharCode(10)).split(String.fromCharCode(10)); return { shown: !!sel && (sel.__seg || sel).getClientRects().length > 0, value: sel?.value, texts: sel ? [...sel.options].map((o) => o.textContent) : [], saved: op?.ring_spacing ?? null, cuts: g.filter((l) => /^G1 /.test(l)).length }; })()");
      const choose = async (v) => {
        await read(`(() => { const s = document.querySelector('#opForm [name=ring_spacing]'); s.value = '${v}'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()`);
        await settled();
        await waitFor(() => read("document.body.dataset.state !== 'busy'"), "planned", 240000 * SLACK).catch(() => {});
        await settled();
        return spacing();
      };
      const even = await spacing();
      const mean = await choose("mean");
      const steep = await choose("steepest");
      check("rotary parallel, circular: a Ring spacing select (Even (plan view), Mean slope, Steepest slope), Even as it comes; Mean slope and Steepest slope plan with no fewer cuts than Even (more, on a part that slopes), the choice in the project",
        even.shown && even.value === "constant" && even.texts.join("|") === "Even (plan view)|Mean slope|Steepest slope" && mean.saved === "mean" && steep.saved === "steepest" && mean.cuts >= even.cuts && steep.cuts >= mean.cuts && steep.cuts > even.cuts, JSON.stringify({ even, mean, steep }));
      // saved and opened again: still Steepest slope
      const dl = mkdtempSync(join(tmpdir(), "marcam-eye-ring-"));
      await B("Browser.setDownloadBehavior", { behavior: "allow", downloadPath: dl });
      await click("#menuFile > summary");
      await sleep(200);
      await click("#projectSave");
      const file = await waitFor(() => readdirSync(dl).find((x) => /\.marcam$/.test(x)), "the .marcam file", 30000).catch(() => null);
      await sleep(500);
      await B("Browser.setDownloadBehavior", { behavior: "default" });
      await read("(() => { window.confirm = () => true; return true; })()");
      // (Even chosen first: the saved file, if it loads, is what brings Steepest slope back)
      await choose("constant");
      if (file) {
        const doc = await S("DOM.getDocument");
        const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
        await S("DOM.setFileInputFiles", { files: [join(dl, file)], nodeId });
        await waitFor(() => read("JSON.parse(document.getElementById('job').value).setups[0].operations.some((o) => o.type === 'rotary_parallel' && o.ring_spacing === 'steepest')"), "the saved project's Steepest slope", 180000 * SLACK).catch(() => {});
        await waitFor(() => read("document.body.dataset.state !== 'busy'"), "the saved project", 180000 * SLACK).catch(() => {});
        await settled();
        await click("#tree .tree-op .tree-label");
        await settled();
      }
      const back = await spacing();
      check("rotary parallel, circular: Steepest slope saved in the .marcam file and kept when it is opened again", !!file && back.saved === "steepest" && back.value === "steepest", JSON.stringify({ file, back }));
      await choose("constant");
      // another Style: no Ring spacing in the form
      await read("(() => { const s = document.querySelector('#opForm [name=pattern]'); s.value = 'line'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
      await settled();
      const lined = await spacing();
      check("rotary parallel, a line Style: no Ring spacing in its form", !lined.shown, JSON.stringify(lined));
      await read("(() => { const s = document.querySelector('#opForm [name=pattern]'); s.value = 'circular'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
      await settled();
      await waitFor(() => read("document.body.dataset.state !== 'busy'"), "planned", 240000 * SLACK).catch(() => {});
      await settled();
    }
    // a Y offset needs a ball: the operation's tool a ball (from the library, in its form's
    // tool list, if the setup's first tool was taken)
    const isBall = () => read("(() => { const d = JSON.parse(document.getElementById('job').value); const op = d.setups[0].operations.find((o) => o.type === 'rotary_parallel'); const tl = (d.tools || []).find((t) => t.number === op?.tool); return /ball/i.test(tl?.description || tl?.tool || ''); })()");
    if (!(await isBall())) {
      await read("(() => { const s = document.querySelector('#opForm [name=tool]'); s.value = '__add'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
      await waitFor(() => where("dialog[open] .tp-row", "Ball nose 3\.175 x 22"), "the library", 15000).catch(() => null);
      await click("dialog[open] .tp-row", "Ball nose 3\.175 x 22");
      await settled();
      await waitFor(() => read("document.body.dataset.state !== 'busy'"), "planned", 240000 * SLACK).catch(() => {});
      await settled();
    }
    // a Y offset typed in its form: the ball off the axis (its tool upright), the same cut
    await read("document.querySelector('#opForm [name=y_offset]')?.scrollIntoView({ block: 'center' }), true");
    await click("#opForm [name=y_offset]");
    await key("a", 2);
    for (const ch of "0.8") await type(ch);
    await S("Input.dispatchKeyEvent", { type: "keyDown", key: "Tab", code: "Tab", windowsVirtualKeyCode: 9 });
    await S("Input.dispatchKeyEvent", { type: "keyUp", key: "Tab", code: "Tab", windowsVirtualKeyCode: 9 });
    await settled();
    await waitFor(() => read("document.body.dataset.state !== 'busy'"), "planned", 240000 * SLACK).catch(() => {});
    await settled();
    const offsetY = await read(`(() => { const d = JSON.parse(document.getElementById('job').value); const op = d.setups[0].operations.find((o) => o.type === 'rotary_parallel'); const g = (window.__marcam.state.result?.programs || []).map((p) => p.gcode || '').join(String.fromCharCode(10)); return { y: op?.y_offset, words: g.split(String.fromCharCode(10)).filter((l) => / Y0[.]800/.test(l.split('(')[0])).length }; })()`);
    const circularY = { ...(await read(parallelState)), ...offsetY };
    await shot("rotary_parallel_y_offset");
    check("rotary parallel with a Y offset typed in (0.8 mm): the G-code has the tool 0.8 off the axis in Y, the same rings, clean",
      circularY.y === 0.8 && circularY.words > 100 && circularY.aOnly > 100 && okPlan(circularY), JSON.stringify(circularY));
    await clean("rotary parallel");
  }
  // ---------------------------------------------------------------- rotary flowline (4-axis simultaneous)
  // (Mar: real simultaneous 4-axis toolpaths; the impeller's blade channels) a hub with four
  // twisting fins on the 4th axis: Rotary flowline picked from the menu with a ball, as it
  // comes: its channels found, followed round as they twist (A and X together), one plunge a
  // channel, clean (no verifier issue, no gouge, no red)
  if (want("rotary flowline (4-axis simultaneous)")) {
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
      await S("DOM.setFileInputFiles", { files: [join(root, "tests", "fixtures", "finned_hub.stl")], nodeId });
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
    const offeredF = await read("[...document.getElementById('treeAddType').options].some((o) => o.value === 'rotary_flowline' && /Rotary flowline/.test(o.textContent))");
    await read("(() => { const s = document.getElementById('treeAddType'); s.value = 'rotary_flowline'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#treeAdd");
    const libF = await waitFor(() => where("dialog[open] .tp-row", "Ball nose 3\.175 x 22"), "the library", 15000).catch(() => null);
    if (libF) await click("dialog[open] .tp-row", "Ball nose 3\.175 x 22");
    await waitFor(() => read("JSON.parse(document.getElementById('job').value).setups[0].operations.some((o) => o.type === 'rotary_flowline')"), "rotary flowline added", 60000);
    await settled();
    await waitFor(() => read("document.body.dataset.state !== 'busy'"), "planned", 240000 * SLACK).catch(() => {});
    await settled();
    const flowState = `(() => { const vis = ${VISIBLE}; const g = (window.__marcam.state.result?.programs || []).map((p) => p.gcode || '').join(String.fromCharCode(10)).split(String.fromCharCode(10)); let x = null, a = null, z = null, xa = 0, plunges = 0; for (const l of g) { const c = l.split('(')[0]; const mx = c.match(/X(-?[0-9.]+)/), ma = c.match(/A(-?[0-9.]+)/), mz = c.match(/Z(-?[0-9.]+)/); const nx = mx ? +mx[1] : x, na = ma ? +ma[1] : a, nz = mz ? +mz[1] : z; if (/^G1 /.test(c)) { if (nx !== x && na !== a) xa++; if (!mx && !ma && mz && nz < z) plunges++; } x = nx; a = na; z = nz; } const t = ${SUMMARY_LINES}; return { xa, plunges, tabs: [...document.querySelectorAll('#tabs button')].filter((b) => vis(b)).map((b) => b.textContent), verifier: t.filter((x) => /^Verifier/.test(x)).sort((a, b) => a.length - b.length)[0] || '', gouge: t.filter((x) => /^Gouge check/.test(x)).sort((a, b) => a.length - b.length)[0] || '', error: vis(document.getElementById('error')) ? document.getElementById('error').textContent : '' }; })()`;
    const flow = await read(flowState);
    await shot("rotary_flowline");
    check("rotary flowline, offered in the menu and picked with a ball on the finned hub: its channels followed round (A and X together), a plunge a channel, clean",
      offeredF && flow.xa > 200 && flow.plunges >= 4 && flow.plunges <= 8 && flow.tabs.length && flow.tabs.every((x) => /OK/.test(x)) && /0 issues/.test(flow.verifier) && (!flow.gouge || /deepest 0[.]0[0-1][0-9]* mm/.test(flow.gouge)) && !flow.error, JSON.stringify({ offeredF, flow }));
    await clean("rotary flowline");
    // (Mar's impeller: one side of each blade left in terraces) Blade sides in its form switched
    // to both, then a Y offset typed: the tool off the axis to one side and the other, clean
    const okSides = (r) => r.tabs.length && r.tabs.every((x) => /OK/.test(x)) && /0 issues/.test(r.verifier) && (!r.gouge || /deepest 0[.]0[0-1][0-9]* mm/.test(r.gouge)) && !r.error;
    const isBallF = () => read("(() => { const d = JSON.parse(document.getElementById('job').value); const op = d.setups[0].operations.find((o) => o.type === 'rotary_flowline'); const tl = (d.tools || []).find((t) => t.number === op?.tool); return /ball/i.test(tl?.description || tl?.tool || ''); })()");
    if (!(await isBallF())) {
      await read("(() => { const s = document.querySelector('#opForm [name=tool]'); s.value = '__add'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
      await waitFor(() => where("dialog[open] .tp-row", "Ball nose 3\.175 x 22"), "the library", 15000).catch(() => null);
      await click("dialog[open] .tp-row", "Ball nose 3\.175 x 22");
      await settled();
      await waitFor(() => read("document.body.dataset.state !== 'busy'"), "planned", 240000 * SLACK).catch(() => {});
      await settled();
    }
    await read("document.querySelector('#opForm [name=sides]')?.scrollIntoView({ block: 'center' }), true");
    const sidesSeen = await where("#opForm [data-seg-for=sides]");
    await read("(() => { const s = document.querySelector('#opForm [name=sides]'); s.value = 'both'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await settled();
    await waitFor(() => read("document.body.dataset.state !== 'busy'"), "planned", 240000 * SLACK).catch(() => {});
    await settled();
    const sides = await read(flowState);
    await shot("rotary_flowline_sides");
    check("rotary flowline's Blade sides switched to both: each channel's two walls, clean",
      !!sidesSeen && sides.xa > 400 && okSides(sides), JSON.stringify({ sidesSeen: !!sidesSeen, sides }));
    await read("document.querySelector('#opForm [name=y_offset]')?.scrollIntoView({ block: 'center' }), true");
    await click("#opForm [name=y_offset]");
    await key("a", 2);
    for (const ch of "1.5") await type(ch);
    await S("Input.dispatchKeyEvent", { type: "keyDown", key: "Tab", code: "Tab", windowsVirtualKeyCode: 9 });
    await S("Input.dispatchKeyEvent", { type: "keyUp", key: "Tab", code: "Tab", windowsVirtualKeyCode: 9 });
    await settled();
    await waitFor(() => read("document.body.dataset.state !== 'busy'"), "planned", 240000 * SLACK).catch(() => {});
    await settled();
    const sidesY = { ...(await read(flowState)), ...(await read(`(() => { const d = JSON.parse(document.getElementById('job').value); const op = d.setups[0].operations.find((o) => o.type === 'rotary_flowline'); const g = (window.__marcam.state.result?.programs || []).map((p) => p.gcode || '').join(String.fromCharCode(10)); const ys = g.split(String.fromCharCode(10)).map((l) => / Y(-?[0-9.]+)/.exec(l.split('(')[0])?.[1]).filter(Boolean); return { op: [op?.sides, op?.y_offset], plus: ys.filter((y) => y === '1.500').length, minus: ys.filter((y) => y === '-1.500').length }; })()`)) };
    await shot("rotary_flowline_sides_y");
    check("rotary flowline's Y offset typed in (1.5 mm): the G-code has the tool 1.5 off the axis to either side, clean",
      sidesY.op[0] === "both" && sidesY.op[1] === 1.5 && sidesY.plus > 0 && sidesY.minus > 0 && okSides(sidesY), JSON.stringify(sidesY));
    await clean("rotary flowline on blade sides");
  }
  // ---------------------------------------------------------------- picking finer than faces
  // (Mar: smooth blades merge into one face) the finned hub's finishing: Patches split where the
  // part turns (finer with its slider), a click picks one and Erase takes it away; Grow from a
  // click until an edge; the Brush painted over the part by a drag, the view not turning; each
  // planned again, only what is picked finished; undone, redone and cleared
  if (want("picking finer than faces")) {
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
    await read("(() => { const s = document.getElementById('treeAddType'); s.value = 'rotary_parallel'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#treeAdd");
    const libP = await waitFor(() => where("dialog[open] .tp-row", "Ball nose 3\.175 x 22"), "the library", 8000).catch(() => null);
    if (libP) await click("dialog[open] .tp-row", "Ball nose 3\.175 x 22");
    await waitFor(() => read("JSON.parse(document.getElementById('job').value).setups[0].operations.some((o) => o.type === 'rotary_parallel')"), "rotary finishing added", 60000);
    await read("(() => { const s = document.querySelector('#opForm [name=pattern]'); s.value = 'line'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await sleep(800);
    await settled();
    // (as the Rotary finish it replaced: 3 degrees apart)
    await read("(() => { const e = document.querySelector('#opForm [name=stepover_deg]'); if (!e) return false; e.value = '3'; e.dispatchEvent(new Event('input', { bubbles: true })); e.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await sleep(800);
    await settled();
    const planned = async () => {
      await settled();
      await waitFor(() => read("document.body.dataset.state !== 'busy'"), "planned", 240000 * SLACK).catch(() => {});
      await settled();
    };
    await planned();
    // what the form and the project say: triangles picked, patches, the painted id, G-code lines
    const said = () => read(`(() => { const vis = ${VISIBLE}; const i = document.getElementById('surfInfo'); const text = i && vis(i) ? i.textContent : ''; const num = (re) => { const m = re.exec(text); return m ? +m[1].replace(/,/g, '') : 0; }; const op = JSON.parse(document.getElementById('job').value).setups[0].operations.find((o) => o.type === 'rotary_parallel'); const ids = (op.geometry || []).flatMap((g) => g.ids || []); const e = document.getElementById('error'); return { text, picked: num(/^([0-9,]+) of/), of: num(/of ([0-9,]+) tri/), patches: num(/([0-9,]+) patches/), painted: ids.filter((x) => x.startsWith('tri:')).length, faces: ids.length, lines: (window.__marcam.state.result?.programs || []).map((p) => p.gcode || '').join('').split(String.fromCharCode(10)).length, error: vis(e) ? e.textContent : '' }; })()`);
    const toolsSeen = await waitFor(() => where("#surfTools [data-surf=patches]"), "the surface tools", 15000).catch(() => null);
    const whole = await said();
    const [vx, vy, vw, vh] = await viewRect();
    // (the part's middle on the screen)
    const at = [vx + vw * 0.5, vy + vh * 0.5];
    const clickAt = async (q, mods = 0) => {
      for (const t of ["mouseMoved", "mousePressed", "mouseReleased"]) await S("Input.dispatchMouseEvent", { type: t, x: q[0], y: q[1], button: t === "mouseMoved" ? "none" : "left", clickCount: t === "mouseMoved" ? 0 : 1, modifiers: mods });
      await sleep(200);
    };
    await read("document.querySelector('#surfTools')?.scrollIntoView({ block: 'center' }), true");
    await click("#surfTools [data-surf=patches]");
    await read("document.querySelector('#surfTools')?.scrollIntoView({ block: 'center' }), true");
    await waitFor(async () => (await said()).patches > 0, "the patches", 60000 * SLACK).catch(() => {});
    const coarse = await said();
    // the Patch slider dragged down: finer patches
    const sl = await read("(() => { const e = document.querySelector('[data-surf-set=spread]'); e.scrollIntoView({ block: 'center' }); const r = e.getBoundingClientRect(); return [r.left, r.top + r.height / 2, r.width, (+e.value - +e.min) / (+e.max - +e.min)]; })()");
    await drag([sl[0] + 8 + (sl[2] - 16) * sl[3], sl[1]], [sl[0] + 10, sl[1]]);
    await waitFor(async () => (await said()).patches > coarse.patches, "finer patches", 60000 * SLACK).catch(() => {});
    const fine = await said();
    await shot("surface_patches");
    check("a finishing operation on a mesh: Patches splits the part where it turns, finer with its slider",
      !!toolsSeen && coarse.patches > 4 && fine.patches > coarse.patches && fine.picked === 0, JSON.stringify({ toolsSeen: !!toolsSeen, coarse: coarse.patches, fine: fine.patches }));
    await drag([sl[0] + 10, sl[1]], [sl[0] + 8 + (sl[2] - 16) * sl[3], sl[1]]);
    await sleep(600);
    await waitFor(async () => !/looking/.test((await said()).text), "the patches again", 60000 * SLACK).catch(() => {});
    await clickAt(at);
    await planned();
    const one = await said();
    await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: vx + 30, y: vy + vh - 30 });
    await sleep(400);
    const img = await shot("surface_patch_picked");
    const px = img.at(Math.round(at[0]), Math.round(at[1]));
    const blue = px[2] > px[0] + 40;
    check("a patch clicked: blue, in the operation's faces, only it finished",
      one.picked > 0 && one.picked < one.of && one.painted === 1 && blue && one.lines < whole.lines && !one.error, JSON.stringify({ one, px, whole: whole.lines }));
    await click("#surfTools [data-surf-erase]");
    await clickAt(at);
    await planned();
    const none = await said();
    check("Erase, and the same click: none left, the whole part finished again", none.picked === 0 && none.faces === 0 && none.lines === whole.lines && !none.error, JSON.stringify(none));
    await click("#surfTools [data-surf-erase]");
    await click("#surfTools [data-surf=grow]");
    await sleep(500);
    await clickAt(at);
    await planned();
    const grown = await said();
    await shot("surface_grown");
    check("Grow, from a click until an edge: some of the part, not all of it", grown.picked > 0 && grown.picked < grown.of && grown.painted === 1 && !grown.error, JSON.stringify(grown));
    await click("#clearFaces");
    await planned();
    const cleared = await said();
    await click("#surfTools [data-surf=brush]");
    await sleep(500);
    const before = await shot("surface_before_brush");
    await drag([at[0] - 50, at[1]], [at[0] + 50, at[1] + 6], 20);
    await planned();
    const brushed = await said();
    await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: vx + 30, y: vy + vh - 30 });
    await sleep(400);
    const after = await shot("surface_brushed");
    // (the view did not turn: its cube, top right, as it was)
    let moved = 0;
    for (let y = vy + 10; y < vy + 100; y += 2) for (let x = vx + vw - 100; x < vx + vw - 10; x += 2) if (Math.abs(before.at(Math.round(x), Math.round(y))[0] - after.at(Math.round(x), Math.round(y))[0]) > 60) moved++;
    check("the Brush dragged over the part: what it went over picked, the view not turned",
      cleared.picked === 0 && brushed.picked > 0 && brushed.picked < brushed.of && brushed.painted === 1 && moved < 60 && !brushed.error, JSON.stringify({ cleared: cleared.picked, brushed, moved }));
    // Shift held: the brush erases
    await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: at[0] - 50, y: at[1] });
    await S("Input.dispatchMouseEvent", { type: "mousePressed", x: at[0] - 50, y: at[1], button: "left", clickCount: 1, modifiers: 8 });
    for (let k = 1; k <= 20; k++) await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: at[0] - 50 + k * 2, y: at[1], button: "left", buttons: 1, modifiers: 8 });
    await S("Input.dispatchMouseEvent", { type: "mouseReleased", x: at[0] - 10, y: at[1], button: "left", clickCount: 1, modifiers: 8 });
    await planned();
    const less = await said();
    check("with Shift held it takes away", less.picked > 0 && less.picked < brushed.picked, JSON.stringify([brushed.picked, less.picked]));
    await read("document.activeElement?.blur?.(), true");
    await key("z", 2);
    await planned();
    const undone = await said();
    check("undone: what was painted before", undone.picked === brushed.picked, JSON.stringify([undone.picked, brushed.picked]));
    await clean("picking finer than faces");
  }
  // ---------------------------------------------------------------- a tapered ball on the 4th axis
  // a groove 6 mm deep round a bar by Makera's 1 mm tapered ball (6 mm shank): the stock played in
  // 3D has the groove of the tool's own shape, narrow at its foot and 1.5 mm wide half way up, not
  // a 6 mm ball's; drawn exact, the same tool
  if (want("a tapered ball on the 4th axis")) {
    const file = join(mkdtempSync(join(tmpdir(), "marcam-taper-")), "groove.marcam.json");
    const gcode = ["G21 G90", "M3 S12000", "G0 X-20 Z20 A0", "G1 Z6.5 F60", "G1 A370 F600", "G0 Z20", "M5", ""].join("\n");
    writeFileSync(file, JSON.stringify({
      schema_version: "0.2", name: "tapered groove", models: [],
      tools: [{ number: 1, library: "makera-starter", tool: "ball-engraving-1x30.5" }],
      setups: [{ id: "setup1", name: "4th axis", kind: "rotary", machine: "makera-z1-4axis", clearance: 3, part: [], spindle_rpm: 12000,
        stock: { shape: "cylinder", radius: 12.5, length: 60 }, holding: { kind: "rotary_chuck", tailstock: false },
        operations: [{ id: "op1", type: "custom", tool: 1, gcode, feed: 600, plunge_feed: 60 }], outputs: [{ name: "groove", title: "groove", operations: ["op1"] }] }],
    }));
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    {
      const doc = await S("DOM.getDocument");
      const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
      await S("DOM.setFileInputFiles", { files: [file], nodeId });
    }
    await waitFor(() => read("/tapered groove/.test(document.getElementById('job').value)"), "the project open", 30000).catch(() => {});
    await settled();
    await waitFor(() => read("document.body.dataset.state === 'done' && (window.__marcam.state.result?.programs || []).length > 0"), "planned", 60000 * SLACK).catch(() => {});
    if (!(await read("[...document.querySelectorAll('.view-toggles button')].find((b) => /Simulated stock/.test(b.title))?.getAttribute('aria-pressed') === 'true'"))) await click(".view-toggles button[title^='Simulated stock']");
    await waitFor(() => read("!document.getElementById('vtPlay').disabled"), "the play button enabled", 60000 * SLACK).catch(() => {});
    await click(".view-toggles button[title^='Play']");
    await waitFor(() => read("(() => { const m = window.__marcam.machining.state; return !!m.session && m.expanded && !m.busy; })()"), "the playback", 240000 * SLACK).catch(() => {});
    await stockToggleOn();
    await waitFor(() => read("(() => { const m = window.__marcam.machining.state; return !!m.session && !!m.stock && m.expanded && !m.busy && !m.swapping && m.open; })()"), "the playback with its stock", 240000 * SLACK).catch(() => {});
    if (await read("window.__marcam.machining.state.playing")) await click("#simPlay");
    await click("#simEnd");
    await waitFor(() => read("(() => { const m = window.__marcam.machining.state; return !m.busy && m.pos >= m.session.segments; })()"), "the end", 120000 * SLACK).catch(() => {});
    await sleep(1500);
    const g = await read(`(() => {
      const m = window.__marcam.machining.state;
      // how far from the groove's middle its walls are, by radius (the bar's top 12.5, its foot 6.5)
      const wall = {}, n = {};
      let foot = Infinity;
      for (const t of m.tiles?.values() || []) {
        const p = t.geometry.attributes.position.array;
        for (let k = 0; k < p.length; k += 3) {
          const dx = Math.abs(p[k] + 20), r = Math.hypot(p[k + 1], p[k + 2]);
          if (dx > 5) continue;
          foot = Math.min(foot, r);
          for (const at of [8, 10, 12]) if (Math.abs(r - at) < 0.15 && dx < 4) { wall[at] = Math.max(wall[at] || 0, dx); n[at] = (n[at] || 0) + 1; }
        }
      }
      return { solid: !!m.solid, foot: +foot.toFixed(2), wall, n, skipped: m.exactSkipped || '', tools: m.exact?.data?.tools || null, error: document.getElementById('error')?.offsetParent ? document.getElementById('error').textContent : '' };
    })()`);
    await shot("tapered_groove");
    // (the tool's half width there: its ball 0.5 mm, its sides 4.75 degrees each)
    const tan = Math.tan((4.75 * Math.PI) / 180), sn = Math.sin((4.75 * Math.PI) / 180), cs = Math.cos((4.75 * Math.PI) / 180);
    const half = (r) => 0.5 * cs + (r - 6.5 - 0.5 * (1 - sn)) * tan;
    check("a groove by a tapered ball on the 4th axis, played: its walls where the tool's own sides are (not a ball of its 6 mm shank), its foot at its depth",
      g.solid && Math.abs(g.foot - 6.5) < 0.35 && [8, 10, 12].every((r) => g.n[r] > 20 && Math.abs(g.wall[r] - half(r)) < 0.35) && !g.error, JSON.stringify({ g, half: [8, 10, 12].map((r) => +half(r).toFixed(2)) }));
    if (g.skipped) console.log(`      (the exact stock skipped: ${g.skipped})`);
    else {
      await waitFor(() => read("!!window.__marcam.machining.state.exact?.complete"), "the stock drawn exact", 120000 * SLACK).catch(() => {});
      const ex = await read("(() => { const m = window.__marcam.machining.state; return { complete: !!m.exact?.complete, tools: m.exact?.data?.tools || [] }; })()");
      await shot("tapered_groove_exact");
      check("drawn exact, the groove's tool is the tapered ball", ex.complete && ex.tools.length === 1 && Math.abs(ex.tools[0][3] - 0.5) < 1e-6 && Math.abs(ex.tools[0][2] - tan) < 1e-4 && Math.abs(ex.tools[0][0] - 3) < 1e-6, JSON.stringify(ex));
    }
    await clean("a tapered ball on the 4th axis");
  }
  // ---------------------------------------------------------------- flowline on picked faces
  // (Mar: should the flowline follow your face picks: yes) the finned hub's Rotary flowline, Blade
  // sides both: one fin's side picked with Patches: only it finished, the ball nowhere nearer to
  // the rest of the part (worked out here from the G-code itself); cleared, the G-code as it was
  if (want("flowline on picked faces")) {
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
      await S("DOM.setFileInputFiles", { files: [join(root, "tests", "fixtures", "finned_hub.stl")], nodeId });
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
    await read("(() => { const s = document.getElementById('treeAddType'); s.value = 'rotary_flowline'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#treeAdd");
    const libK = await waitFor(() => where("dialog[open] .tp-row", "Ball nose 3\\.175 x 22"), "the library", 8000).catch(() => null);
    if (libK) await click("dialog[open] .tp-row", "Ball nose 3\\.175 x 22");
    await waitFor(() => read("JSON.parse(document.getElementById('job').value).setups[0].operations.some((o) => o.type === 'rotary_flowline')"), "rotary flowline added", 60000);
    const planned = async () => {
      await settled();
      await waitFor(() => read("document.body.dataset.state !== 'busy'"), "planned", 240000 * SLACK).catch(() => {});
      await settled();
    };
    await planned();
    const isBallK = () => read("(() => { const d = JSON.parse(document.getElementById('job').value); const op = d.setups[0].operations.find((o) => o.type === 'rotary_flowline'); const tl = (d.tools || []).find((t) => t.number === op.tool); return /ball/i.test(JSON.stringify(tl || {})); })()");
    if (!(await isBallK())) {
      await read("(() => { const s = document.querySelector('#opForm [name=tool]'); s.value = '__add'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
      await waitFor(() => where("dialog[open] .tp-row", "Ball nose 3\\.175 x 22"), "the library", 15000).catch(() => null);
      await click("dialog[open] .tp-row", "Ball nose 3\\.175 x 22");
      await planned();
    }
    await read("(() => { const s = document.querySelector('#opForm [name=sides]'); s.value = 'both'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await planned();
    const gcode = () => read("(window.__marcam.state.result?.programs || []).map((p) => p.gcode || '').join('\\n')");
    // (the tool's number and its options' note aside: the moves)
    const movesOf = (g) => g.split("\n").map((l) => l.split("(")[0].trim()).filter((l) => /^(G0|G1)\b/.test(l));
    const whole = movesOf(await gcode());
    const said = () => read(`(() => { const vis = ${VISIBLE}; const i = document.getElementById('surfInfo'); const text = i && vis(i) ? i.textContent : ''; const num = (re) => { const m = re.exec(text); return m ? +m[1].replace(/,/g, '') : 0; }; const op = JSON.parse(document.getElementById('job').value).setups[0].operations.find((o) => o.type === 'rotary_flowline'); const ids = (op.geometry || []).flatMap((g) => g.ids || []); const e = document.getElementById('error'); const t = ${SUMMARY_LINES}; return { picked: num(/^([0-9,]+) of/), of: num(/of ([0-9,]+) tri/), patches: num(/([0-9,]+) patches/), painted: ids.filter((x) => x.startsWith('tri:')).length, id: ids.find((x) => x.startsWith('tri:')) || '', verifier: t.filter((x) => /^Verifier/.test(x)).sort((a, b) => a.length - b.length)[0] || '', gouge: t.filter((x) => /^Gouge check/.test(x)).sort((a, b) => a.length - b.length)[0] || '', error: vis(e) ? e.textContent : '' }; })()`);
    await read("document.querySelector('#surfTools')?.scrollIntoView({ block: 'center' }), true");
    const toolsSeen = await waitFor(() => where("#surfTools [data-surf=patches]"), "the surface tools", 15000).catch(() => null);
    await click("#surfTools [data-surf=patches]");
    await waitFor(async () => (await said()).patches > 0, "the patches", 60000 * SLACK).catch(() => {});
    await read("document.querySelector('#surfTools')?.scrollIntoView({ block: 'center' }), true");
    await sleep(400);
    // where on the screen a fin's side is: facing round the axis, half way out
    const spot = await read(`(() => {
      const v = window.__marcam.state.three, T = window.__marcam.state.tree.regions.tri;
      const el = v.renderer.domElement.getBoundingClientRect();
      const g = new v.THREE.BufferGeometry();
      g.setAttribute('position', new v.THREE.BufferAttribute(T, 3));
      const mesh = new v.THREE.Mesh(g, new v.THREE.MeshBasicMaterial({ side: v.THREE.DoubleSide }));
      const at = v.groups.pick || v.groups.part || v.scene;
      at.updateWorldMatrix(true, false);
      mesh.matrixWorld.copy(at.matrixWorld);
      let rMax = 0;
      for (let k = 0; k < T.length; k += 3) rMax = Math.max(rMax, Math.hypot(T[k + 1], T[k + 2]));
      const ray = new v.THREE.Raycaster();
      let best = null;
      for (let i = 2; i < 78; i++) for (let j = 2; j < 78; j++) {
        const x = i / 80, y = j / 80;
        ray.setFromCamera(new v.THREE.Vector2(2 * x - 1, 1 - 2 * y), v.camera);
        const h = ray.intersectObject(mesh)[0];
        if (!h) continue;
        const p = h.point.clone().applyMatrix4(mesh.matrixWorld.clone().invert());
        const r = Math.hypot(p.y, p.z), n = h.face.normal;
        const round = Math.abs(n.z * p.y - n.y * p.z) / r;
        const off = Math.abs(r / rMax - 0.75);
        if (round > 0.8 && off < 0.15 && (!best || off < best.off)) best = { off, x: el.left + x * el.width, y: el.top + y * el.height, round: +round.toFixed(2), r: +r.toFixed(2), rMax: +rMax.toFixed(2) };
      }
      return best;
    })()`);
    if (spot) for (const t of ["mouseMoved", "mousePressed", "mouseReleased"]) await S("Input.dispatchMouseEvent", { type: t, x: spot.x, y: spot.y, button: t === "mouseMoved" ? "none" : "left", clickCount: t === "mouseMoved" ? 0 : 1 });
    await planned();
    const one = await said();
    await shot("flowline_picked");
    const part = movesOf(await gcode());
    // the G-code's own ball, at each feed move's end: how much nearer it is to the rest of the part
    const stray = await read(`(async () => {
      const { decodePainted } = await import('./surfacepick.js');
      const T = window.__marcam.state.tree.regions.tri, n = T.length / 9;
      const on = decodePainted(${JSON.stringify(one.id)}, n);
      if (!on) return null;
      const d = JSON.parse(document.getElementById('job').value);
      const tl = window.__marcam.state.result.tools?.[0] || null;
      const R = 3.175 / 2;
      const dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2], sub = (a, b) => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
      const dist = (p, k) => {
        const c = [0, 1, 2].map((i) => [T[9 * k + 3 * i], T[9 * k + 3 * i + 1], T[9 * k + 3 * i + 2]]);
        const u = sub(c[1], c[0]), v = sub(c[2], c[0]), w = sub(p, c[0]);
        const uu = dot(u, u), uv = dot(u, v), vv = dot(v, v), wu = dot(w, u), wv = dot(w, v), det = uu * vv - uv * uv;
        if (det > 1e-12) {
          const s = (vv * wu - uv * wv) / det, r = (uu * wv - uv * wu) / det;
          if (s >= 0 && r >= 0 && s + r <= 1) { const q = [0, 1, 2].map((i) => c[0][i] + s * u[i] + r * v[i]); return Math.sqrt(dot(sub(p, q), sub(p, q))); }
        }
        let b = Infinity;
        for (let i = 0; i < 3; i++) {
          const e = sub(c[(i + 1) % 3], c[i]), s = Math.max(0, Math.min(1, dot(sub(p, c[i]), e) / Math.max(1e-12, dot(e, e))));
          const q = [0, 1, 2].map((j) => c[i][j] + s * e[j]);
          b = Math.min(b, Math.sqrt(dot(sub(p, q), sub(p, q))));
        }
        return b;
      };
      const at = { X: 0, Y: 0, Z: 0, A: 0 };
      let worst = -Infinity, feeds = 0, touch = -Infinity;
      for (const l of ${JSON.stringify(part)}) {
        for (const m of l.matchAll(/([XYZA])(-?[0-9.]+)/g)) at[m[1]] = +m[2];
        if (!/^G1\\b/.test(l)) continue;
        feeds++;
        const a = (at.A * Math.PI) / 180, z = at.Z + R;
        const c = [at.X, Math.cos(a) * at.Y + Math.sin(a) * z, Math.cos(a) * z - Math.sin(a) * at.Y];
        let p = Infinity, q = Infinity;
        for (let k = 0; k < n; k++) { const e = dist(c, k); if (on[k]) p = Math.min(p, e); else q = Math.min(q, e); }
        worst = Math.max(worst, p - q);
        touch = Math.max(touch, p - R);
      }
      return { feeds, worst: +worst.toFixed(4), touch: +touch.toFixed(4), picked: on.reduce((x, y) => x + y, 0), n };
    })()`);
    check("rotary flowline with a fin's side picked by Patches: only it finished, clean",
      !!toolsSeen && !!spot && one.picked > 0 && one.picked < one.of && one.painted === 1 && part.length > 20 && part.length * 3 < whole.length && /0 issues/.test(one.verifier) && (!one.gouge || /deepest 0[.]0[0-1][0-9]* mm/.test(one.gouge)) && !one.error,
      JSON.stringify({ toolsSeen: !!toolsSeen, spot, one: { ...one, id: one.id.length }, moves: [part.length, whole.length] }));
    check("its path stays on the picked side (each feed move of the G-code ends with the ball at it, nearer than to the rest of the part by 0.02 mm at most)",
      !!stray && stray.feeds > 15 && stray.worst < 0.02 && stray.touch < 0.1, JSON.stringify(stray));
    await click("#clearFaces");
    await planned();
    const none = movesOf(await gcode());
    const cleared = await said();
    check("the pick cleared: every channel again, its moves as they were", cleared.picked === 0 && none.length === whole.length && none.every((l, i) => l === whole[i]), JSON.stringify({ picked: cleared.picked, moves: [none.length, whole.length] }));
    await clean("flowline on picked faces");
  }
  // ---------------------------------------------------------------- rotary wall finishing (4-axis simultaneous)
  // (Mar's impeller: its blade faces left 0.1 to 0.2 mm by every radial finish) the finned
  // hub on the 4th axis: Rotary wall finishing picked from the menu with a ball, as it comes:
  // waterlines on both faces of every fin, along their twist (A and X together), clean (no
  // verifier issue, no gouge, no red)
  if (want("rotary wall finishing (4-axis simultaneous)")) {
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
      await S("DOM.setFileInputFiles", { files: [join(root, "tests", "fixtures", "finned_hub.stl")], nodeId });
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
    const offeredW = await read("[...document.getElementById('treeAddType').options].some((o) => o.value === 'rotary_wall' && /Rotary wall finishing/.test(o.textContent))");
    await read("(() => { const s = document.getElementById('treeAddType'); s.value = 'rotary_wall'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#treeAdd");
    const libW = await waitFor(() => where("dialog[open] .tp-row", "Ball nose 3\.175 x 22"), "the library", 15000).catch(() => null);
    if (libW) await click("dialog[open] .tp-row", "Ball nose 3\.175 x 22");
    await waitFor(() => read("JSON.parse(document.getElementById('job').value).setups[0].operations.some((o) => o.type === 'rotary_wall')"), "rotary wall finishing added", 60000);
    await settled();
    await waitFor(() => read("document.body.dataset.state !== 'busy'"), "planned", 240000 * SLACK).catch(() => {});
    await settled();
    const wallR = await read(`(() => { const vis = ${VISIBLE}; const g = (window.__marcam.state.result?.programs || []).map((p) => p.gcode || '').join(String.fromCharCode(10)).split(String.fromCharCode(10)); let x = null, a = null, z = null, xa = 0, plunges = 0; for (const l of g) { const c = l.split('(')[0]; const mx = c.match(/X(-?[0-9.]+)/), ma = c.match(/A(-?[0-9.]+)/), mz = c.match(/Z(-?[0-9.]+)/); const nx = mx ? +mx[1] : x, na = ma ? +ma[1] : a, nz = mz ? +mz[1] : z; if (/^G1 /.test(c)) { if (nx !== x && na !== a) xa++; if (nx === x && na === a && mz && nz < z) plunges++; } x = nx; a = na; z = nz; } const t = ${SUMMARY_LINES}; return { xa, plunges, tabs: [...document.querySelectorAll('#tabs button')].filter((b) => vis(b)).map((b) => b.textContent), verifier: t.filter((x) => /^Verifier/.test(x)).sort((a, b) => a.length - b.length)[0] || '', gouge: t.filter((x) => /^Gouge check/.test(x)).sort((a, b) => a.length - b.length)[0] || '', error: vis(document.getElementById('error')) ? document.getElementById('error').textContent : '' }; })()`);
    await shot("rotary_wall");
    check("rotary wall finishing, offered in the menu and picked with a ball on the finned hub: waterlines on the fins' faces along their twist (A and X together), clean",
      offeredW && wallR.xa > 200 && wallR.plunges >= 8 && wallR.tabs.length && wallR.tabs.every((x) => /OK/.test(x)) && /0 issues/.test(wallR.verifier) && (!wallR.gouge || /deepest 0[.]0[0-1][0-9]* mm/.test(wallR.gouge)) && !wallR.error, JSON.stringify({ offeredW, wallR }));
    await clean("rotary wall finishing");
  }
  // ---------------------------------------------------------------- rotary deburr (4-axis simultaneous)
  // (Mar's list: "rotary deburr/chamfer of edges") the finned hub on the 4th axis: Rotary
  // roughing, then Rotary deburr picked from the menu with the 90° V-bit, as it comes: the fins' top edges followed
  // (X and A together), clean (no verifier issue, no red; the edges it takes off are the part's on purpose)
  if (want("rotary deburr (4-axis simultaneous)")) {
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
      await S("DOM.setFileInputFiles", { files: [join(root, "tests", "fixtures", "finned_hub.stl")], nodeId });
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
    // (roughed first, as a person does: a deburr on the whole bar is not one)
    await read("(() => { const s = document.getElementById('treeAddType'); s.value = 'rotary_rough'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#treeAdd");
    const libR = await waitFor(() => where("dialog[open] .tp-row", "3\.175 x 12"), "the library", 8000).catch(() => null);
    if (libR) await click("dialog[open] .tp-row", "3\.175 x 12");
    await waitFor(() => read("JSON.parse(document.getElementById('job').value).setups[0].operations.some((o) => o.type === 'rotary_rough')"), "rotary roughing added", 60000);
    await settled();
    await waitFor(() => read("document.body.dataset.state !== 'busy'"), "planned", 240000 * SLACK).catch(() => {});
    await settled();
    const offeredW = await read("[...document.getElementById('treeAddType').options].some((o) => o.value === 'rotary_deburr' && /Rotary deburr/.test(o.textContent))");
    await read("(() => { const s = document.getElementById('treeAddType'); s.value = 'rotary_deburr'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#treeAdd");
    const libW = await waitFor(() => where("dialog[open] .tp-row", "90 deg V-bit"), "the library", 15000).catch(() => null);
    if (libW) await click("dialog[open] .tp-row", "90 deg V-bit");
    await waitFor(() => read("JSON.parse(document.getElementById('job').value).setups[0].operations.some((o) => o.type === 'rotary_deburr')"), "rotary deburr added", 60000);
    await settled();
    await waitFor(() => read("document.body.dataset.state !== 'busy'"), "planned", 240000 * SLACK).catch(() => {});
    await settled();
    const wallR = await read(`(() => { const vis = ${VISIBLE}; const g = (window.__marcam.state.result?.programs || []).map((p) => p.gcode || '').join(String.fromCharCode(10)).split(String.fromCharCode(10)); let x = null, a = null, z = null, xa = 0, plunges = 0; for (const l of g) { const c = l.split('(')[0]; const mx = c.match(/X(-?[0-9.]+)/), ma = c.match(/A(-?[0-9.]+)/), mz = c.match(/Z(-?[0-9.]+)/); const nx = mx ? +mx[1] : x, na = ma ? +ma[1] : a, nz = mz ? +mz[1] : z; if (/^G1 /.test(c)) { if (nx !== x && na !== a) xa++; if (!mx && !ma && mz && nz < z) plunges++; } x = nx; a = na; z = nz; } const t = ${SUMMARY_LINES}; return { xa, plunges, tabs: [...document.querySelectorAll('#tabs button')].filter((b) => vis(b)).map((b) => b.textContent), verifier: t.filter((x) => /^Verifier/.test(x)).sort((a, b) => a.length - b.length)[0] || '', gouge: t.filter((x) => /^Gouge check/.test(x)).sort((a, b) => a.length - b.length)[0] || '', error: vis(document.getElementById('error')) ? document.getElementById('error').textContent : '' }; })()`);
    await shot("rotary_deburr");
    check("rotary deburr, offered in the menu and picked with the 90° V-bit on the finned hub: the fins' top edges followed (X and A together), clean",
      offeredW && wallR.xa > 50 && wallR.plunges >= 4 && wallR.tabs.length && wallR.tabs.every((x) => /OK/.test(x)) && /0 issues/.test(wallR.verifier) && !wallR.error, JSON.stringify({ offeredW, wallR }));
    // (survey item 7) Order in its form, nearest at first; tour: the same edges, planned again, clean
    // (an advanced field: under the form's More, as the UI overhaul put those, and a choice of two
    // shown as its segmented control, its select hidden; full-31: read as not shown)
    await openMore("opEditor");
    // (full-31: below the form's fold, read as not shown) brought into view first
    await read(`(() => { const e = document.querySelector('#opForm [name=order]'); (e?.__seg || e)?.scrollIntoView({ block: 'center' }); return true; })()`);
    await sleep(300);
    const ord = await read(`(() => { const vis = ${VISIBLE}; const e = document.querySelector('#opForm [name=order]'); return { shown: !!e && vis(e.__seg || e), value: e?.value, options: e ? [...e.options].map((o) => o.textContent.trim()) : [] }; })()`);
    await read(`document.querySelector('#opForm [name=order]')?.scrollIntoView({ block: 'center' }), true`);
    await read(`(() => { const e = document.querySelector('#opForm [name=order]'); if (!e) return false; e.value = 'tour'; e.dispatchEvent(new Event('change', { bubbles: true })); return true; })()`);
    await waitFor(() => read("JSON.parse(document.getElementById('job').value).setups[0].operations.find((o) => o.type === 'rotary_deburr')?.order === 'tour'"), "order tour", 20000).catch(() => {});
    await sleep(1500);
    await waitFor(() => read("document.body.dataset.state !== 'busy'"), "planned", 240000 * SLACK).catch(() => {});
    await settled();
    // (plunges: straight down, X and A still; full-31: a run cut the other way in the tour, down
    // the fin's edge as A turns, was counted as thousands of them)
    const wallT = await read(`(() => { const vis = ${VISIBLE}; const g = (window.__marcam.state.result?.programs || []).map((p) => p.gcode || '').join(String.fromCharCode(10)).split(String.fromCharCode(10)); let x = null, a = null, z = null, xa = 0, plunges = 0; for (const l of g) { const c = l.split('(')[0]; const mx = c.match(/X(-?[0-9.]+)/), ma = c.match(/A(-?[0-9.]+)/), mz = c.match(/Z(-?[0-9.]+)/); const nx = mx ? +mx[1] : x, na = ma ? +ma[1] : a, nz = mz ? +mz[1] : z; if (/^G1 /.test(c)) { if (nx !== x && na !== a) xa++; if (nx === x && na === a && mz && nz < z) plunges++; } x = nx; a = na; z = nz; } const t = ${SUMMARY_LINES}; return { xa, plunges, tabs: [...document.querySelectorAll('#tabs button')].filter((b) => vis(b)).map((b) => b.textContent), verifier: t.filter((x) => /^Verifier/.test(x)).sort((a, b) => a.length - b.length)[0] || '', gouge: t.filter((x) => /^Gouge check/.test(x)).sort((a, b) => a.length - b.length)[0] || '', error: vis(document.getElementById('error')) ? document.getElementById('error').textContent : '' }; })()`);
    await shot("rotary_deburr_tour");
    check("Order: in rotary deburr's form, nearest or tour, nearest at first; tour: the same edges followed, clean",
      ord.shown && ord.value === "nearest" && ord.options.join() === "nearest,tour" && wallT.plunges === wallR.plunges && wallT.xa > 50 && wallT.tabs.every((x) => /OK/.test(x)) && /0 issues/.test(wallT.verifier) && !wallT.error, JSON.stringify({ ord, wallT }));
    await clean("rotary deburr");
  }
  // ---------------------------------------------------------------- rotary pocket roughing (4-axis simultaneous)
  // (Mar's list: "rotary pocket roughing (simultaneous), with a constant-engagement option and
  // rest on the dexel") the finned hub on the 4th axis: Rotary pocket picked from the menu, as
  // it comes (the setup's flat): its channels cleared level by level, the cuts moving X and A
  // together, clean (no verifier issue, no gouge, no red); its stock simulated: no rapid
  // through it, nothing overloaded
  if (want("rotary pocket roughing (4-axis simultaneous)")) {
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
      await S("DOM.setFileInputFiles", { files: [join(root, "tests", "fixtures", "finned_hub.stl")], nodeId });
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
    const offeredW = await read("[...document.getElementById('treeAddType').options].some((o) => o.value === 'rotary_pocket' && /Rotary pocket/.test(o.textContent))");
    await read("(() => { const s = document.getElementById('treeAddType'); s.value = 'rotary_pocket'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#treeAdd");
    // (the library, if the setup has no flat: a flat end mill from it)
    const libW = await waitFor(() => where("dialog[open] .tp-row", "3\.175 x 12"), "the library", 8000).catch(() => null);
    if (libW) await click("dialog[open] .tp-row", "3\.175 x 12");
    await waitFor(() => read("JSON.parse(document.getElementById('job').value).setups[0].operations.some((o) => o.type === 'rotary_pocket')"), "rotary pocket added", 60000);
    await settled();
    await waitFor(() => read("document.body.dataset.state !== 'busy'"), "planned", 240000 * SLACK).catch(() => {});
    await settled();
    const wallR = await read(`(() => { const vis = ${VISIBLE}; const g = (window.__marcam.state.result?.programs || []).map((p) => p.gcode || '').join(String.fromCharCode(10)).split(String.fromCharCode(10)); let x = null, a = null, z = null, xa = 0, plunges = 0; for (const l of g) { const c = l.split('(')[0]; const mx = c.match(/X(-?[0-9.]+)/), ma = c.match(/A(-?[0-9.]+)/), mz = c.match(/Z(-?[0-9.]+)/); const nx = mx ? +mx[1] : x, na = ma ? +ma[1] : a, nz = mz ? +mz[1] : z; if (/^G1 /.test(c)) { if (nx !== x && na !== a) xa++; if (!mx && !ma && mz && nz < z) plunges++; } x = nx; a = na; z = nz; } const t = ${SUMMARY_LINES}; return { xa, plunges, tabs: [...document.querySelectorAll('#tabs button')].filter((b) => vis(b)).map((b) => b.textContent), verifier: t.filter((x) => /^Verifier/.test(x)).sort((a, b) => a.length - b.length)[0] || '', gouge: t.filter((x) => /^Gouge check/.test(x)).sort((a, b) => a.length - b.length)[0] || '', error: vis(document.getElementById('error')) ? document.getElementById('error').textContent : '' }; })()`);
    await shot("rotary_pocket");
    // its stock simulated, as a person turns it on
    await click(".view-toggles button[title^='Simulated stock']");
    await waitFor(() => read("/Simulated stock:/.test(document.getElementById('summary').textContent)"), "the hub's simulation", 300000 * SLACK).catch(() => {});
    await waitFor(() => read("!window.__marcam.simLock.busy"), "the overload check", 300000 * SLACK).catch(() => {});
    await settled();
    const simP = await read("(() => { const t = document.getElementById('summary').textContent; return { through: (/(\\d+) rapid\\(s\\) through stock/.exec(t) || [])[1] ?? '', heavy: !!document.getElementById('heavyBites') }; })()");
    check("rotary pocket, offered in the menu and picked on the finned hub: its channels cleared level by level, the cuts moving X and A together, clean; simulated: no rapid through the stock, nothing overloaded",
      offeredW && wallR.xa > 200 && simP.through === "0" && !simP.heavy && wallR.tabs.length && wallR.tabs.every((x) => /OK/.test(x)) && /0 issues/.test(wallR.verifier) && (!wallR.gouge || /deepest 0[.]0[0-1][0-9]* mm/.test(wallR.gouge)) && !wallR.error, JSON.stringify({ offeredW, wallR, simP }));
    await clean("rotary pocket");
  }
  // ---------------------------------------------------------------- an overloaded operation
  // (Mar's impeller-6: its roughing stopped where its tool reaches, the ball finish after it
  // took up to 5.7 times its bite, and nothing said so) the finned hub on the 4th axis with a
  // ball finish straight into the bar, its stock simulated: the finish said to be overloaded
  if (want("an overloaded operation")) {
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
      await S("DOM.setFileInputFiles", { files: [join(root, "tests", "fixtures", "finned_hub.stl")], nodeId });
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
    // (only a finish: the starter roughing removed, if the import added one)
    await read("(() => { const s = document.getElementById('treeAddType'); s.value = 'rotary_parallel'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#treeAdd");
    const libH = await waitFor(() => where("dialog[open] .tp-row", "Ball nose 3\.175 x 22"), "the library", 15000).catch(() => null);
    if (libH) await click("dialog[open] .tp-row", "Ball nose 3\.175 x 22");
    await waitFor(() => read("JSON.parse(document.getElementById('job').value).setups[0].operations.some((o) => o.type === 'rotary_parallel')"), "rotary finish added", 60000);
    for (const id of await read("JSON.stringify(JSON.parse(document.getElementById('job').value).setups[0].operations.filter((o) => o.type !== 'rotary_parallel').map((o) => o.id))").then(JSON.parse)) {
      await click(`#tree .tree-op[data-op=${id}] [data-act=delete]`);
      await settled();
    }
    await waitFor(() => read("document.body.dataset.state !== 'busy'"), "planned", 240000 * SLACK).catch(() => {});
    await settled();
    // (passes along X about 2 mm apart, each the bar's whole depth: far more than the tool's bite)
    const finishId = await read("JSON.parse(document.getElementById('job').value).setups[0].operations.find((o) => o.type === 'rotary_parallel').id");
    // (selected when it was added: a click on a selected operation's line deselects it, so
    // it is clicked only when its form is not the one shown; on when the form shows it)
    const formShown = () => read(`!!document.querySelector('#opForm [name=pattern]') && document.querySelector('#tree .tree-op.sel')?.dataset.op === '${finishId}'`);
    if (!(await formShown())) await click(`#tree .tree-op[data-op=${finishId}] .tree-label`);
    await waitFor(formShown, "the finish's form", 30000);
    await read("(() => { const s = document.querySelector('#opForm [name=pattern]'); s.value = 'line'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await sleep(800);
    await settled();
    // (Mar, a new finish with a finish slider comes with the project's ball: along X on a ball it
    // is spaced by angle, its stepover in degrees the one shown; 10° is about 2 mm at the hub's
    // fins. On another tool, the stepover in mm)
    const spacing = (await where("#opForm [name=stepover_deg]")) ? ["stepover_deg", "10"] : ["stepover_mm", "2"];
    await click(`#opForm [name=${spacing[0]}]`);
    await key("a", 2);
    for (const ch of spacing[1]) await type(ch);
    await S("Input.dispatchKeyEvent", { type: "keyDown", key: "Tab", code: "Tab", windowsVirtualKeyCode: 9 });
    await S("Input.dispatchKeyEvent", { type: "keyUp", key: "Tab", code: "Tab", windowsVirtualKeyCode: 9 });
    await sleep(1200);
    await settled();
    await waitFor(() => read("document.body.dataset.state !== 'busy'"), "planned", 240000 * SLACK).catch(() => {});
    await settled();
    // its stock simulated, as a person turns it on (the view's Simulated stock), at Coarse
    await read("(() => { const s = document.getElementById('simRes'); s.value = 'coarse'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    const stockOn = await read("[...document.querySelectorAll('.view-toggles button')].find((b) => /Simulated stock/.test(b.title))?.getAttribute('aria-pressed') === 'true'");
    if (!stockOn) {
      const at = await read("JSON.stringify((() => { const b = [...document.querySelectorAll('.view-toggles button')].find((b) => /Simulated stock/.test(b.title)); const r = b.getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2]; })())").then(JSON.parse);
      await S("Input.dispatchMouseEvent", { type: "mousePressed", x: at[0], y: at[1], button: "left", clickCount: 1 });
      await S("Input.dispatchMouseEvent", { type: "mouseReleased", x: at[0], y: at[1], button: "left", clickCount: 1 });
    }
    await openIssues();
    const heavy = await waitFor(() => read(`(() => { const vis = ${VISIBLE}; const e = document.getElementById('heavyBites'); return e && vis(e) ? e.textContent : ''; })()`), "the overload warning", 300000 * SLACK).catch(() => "");
    await shot("overloaded");
    check("a ball finish straight into the bar, its stock simulated: said to be overloaded (more than 2x its tool's normal bite, with how many moves and the worst), on the screen",
      /Overloaded: .*more than 2.*T[0-9]+.*normal bite on [0-9,]+ move.*worst [0-9.]+.*rest roughing/.test(heavy), heavy);
    // (Mar: "these warnings / errors need to be collapsable and if you click a specific one,
    // it should go to that location and time in the sim") folded to its line at first;
    // unfolded with a click on it; an entry clicked: the playback at that move, the tool
    // there, the view's centre on it
    const folded = await read("!document.getElementById('heavyBites')?.open");
    await click("#heavyBites > summary");
    await sleep(500);
    const unfolded = await read("!!document.getElementById('heavyBites')?.open");
    const entry = await read("(() => { const a = document.querySelector('#heavyBites a.jump'); return a ? JSON.stringify({ prog: +a.dataset.prog, move: +a.dataset.move }) : ''; })()");
    await click("#heavyBites a.jump");
    const want = entry ? JSON.parse(entry) : null;
    // (the playback opened first, at the place it was: on until it is at the entry's move, or
    // the time is up)
    const atNow = () => read("(() => { const m = window.__marcam.machining.state; if (!m.session || !m.session.moves || m.busy || !m.pos) return ''; const v = window.__marcam.state.three; const p = v.groups.toolModel.getWorldPosition(new v.THREE.Vector3()); return JSON.stringify({ pos: m.pos, move: m.session.moves[m.pos - 1], expanded: m.expanded, toTarget: p.distanceTo(v.controls.target) }); })()");
    // (full-14, Ubuntu: never there, the playback being made again (swapping, at 0) with a seek on its
    // way; slow or stuck, not told) what it is doing, every 5 s while it is waited for: said only
    let lastSaid = Date.now();
    const sayPlayback = async () => {
      if (Date.now() - lastSaid < 5000) return;
      lastSaid = Date.now();
      const p = await read("JSON.stringify((() => { const m = window.__marcam.machining.state; return { target: m.target, wanted: m.wanted, pos: m.pos, busy: !!m.busy, swapping: !!m.swapping, open: !!m.open, expanded: !!m.expanded, state: document.body.dataset.state, inFlight: window.__marcam.inFlight().map((c) => `${c.cmd}@${c.worker} ${c.s}s ${c.phase || ''}`) }; })())").catch((e) => e.message);
      console.log(`      (the playback, waited for at the entry: ${p})`);
    };
    await waitFor(async () => { await sayPlayback(); const a = await atNow(); return a && want && JSON.parse(a).move === want.move; }, "the playback at the entry", 120000 * SLACK).catch(() => null);
    // (full-19, Ubuntu: read 0.5 s later, in a rebuild of the playback that began after the jump had
    // landed, the stock at the grid asked for just in: at 0 and swapping then, though the old one stayed
    // on the screen and the new one went back to the entry) read at rest: nothing seeking, swapping or
    // being opened, for a second
    const atRest = "(() => { const m = window.__marcam.machining.state; return !m.busy && !m.swapping && !window.__marcam.simLock.lane.busy; })()";
    let still = 0;
    await waitFor(async () => {
      await sayPlayback();
      if (!(await read(atRest))) return (still = 0), false;
      still = still || Date.now();
      return Date.now() - still > 1000;
    }, "the playback at rest", 120000 * SLACK).catch(() => null);
    const at = await atNow().then((a) => (a ? JSON.parse(a) : null));
    // (not there: what the playback was doing, said)
    const playback = at ? null : await read("JSON.stringify((() => { const m = window.__marcam.machining.state; return { session: !!m.session, moves: !!m.session?.moves, segments: m.session?.segments, busy: !!m.busy, pos: m.pos, open: !!m.open, expanded: !!m.expanded, swapping: !!m.swapping, planning: !!window.__marcam.state.planning, state: document.body.dataset.state, status: document.getElementById('status').textContent, inFlight: window.__marcam.inFlight() }; })())").then(JSON.parse).catch((e) => e.message);
    // (the fold stays as left through an update of the results)
    await read("(() => { const i = window.__marcam.state.tab ?? 0; document.querySelectorAll('#tabs button')[i]?.click(); return true; })()");
    await sleep(500);
    const kept = await read("!!document.getElementById('heavyBites')?.open");
    await shot("overload_jumped");
    check("the overload warning folds to its line (folded at first, unfolded with a click, kept so); its entry clicked: the playback at that move, the tool there, the view centred on it",
      folded && unfolded && kept && !!want && !!at && at.expanded && at.move === want.move && at.toTarget < 0.5, JSON.stringify({ folded, unfolded, kept, want, at, ...(playback ? { playback } : {}) }));
    await clean("an overloaded operation");
  }
  // ---------------------------------------------------------------- knurl: diamond or straight
  // (Mar: "the knurling operation should have a selection box as a parameter for diamond
  // knurl or stright knurls") the knob's knurl selected, its Pattern picked Straight in its
  // form: its grooves along X (no A in them), the view changing; back to Diamond, helices again
  if (want("knurl: diamond or straight")) {
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; const s = document.getElementById('example'); s.value = 'knob'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#loadExample");
    await settled();
    // (the knob example is a 0.1 job, its text without setups until an edit: the project tree's)
    const knurlOp = await read("window.__marcam.state.tree.doc.setups[0].operations.find((o) => o.type === 'helical_knurl')?.id || ''");
    // (on when its form shows: a click is not taken as done)
    await click(`#tree .tree-op[data-op=${knurlOp}] .tree-label`);
    await waitFor(() => read("!!document.querySelector('#opForm [name=pattern]')"), "the knurl's form", 30000).catch(() => {});
    await settled();
    const offered = await read("[...(document.querySelector('#opForm [name=pattern]')?.options || [])].map((o) => o.value).join(',')");
    // the knurl's G1 moves that turn A (helices) of all its G1 moves
    // (the post writes A on every move: a move that turns A is one whose A differs from the one
    // before)
    const turning = () => read("(() => { const p = (window.__marcam.state.result?.programs || []).find((p) => /knurl/.test(p.name)); if (!p) return -1; let a = null, n = 0, k = 0; for (const l of p.gcode.split(String.fromCharCode(10))) { const m = / A(-?[0-9.]+)/.exec(l); const b = m ? +m[1] : a; if (/^G1 /.test(l)) { n++; if (a !== null && b !== a) k++; } a = b; } return k / Math.max(1, n); })()");
    // (the toolpaths shown, all of them, as a person who looks at them has them: the view's
    // toggles are remembered from one case to the next)
    for (let i = 0; i < 3 && (await read("window.__marcam.machining.state.view.paths")) !== "all"; i++) {
      await click(".view-toggles button[title^='Toolpaths']");
      await sleep(300);
    }
    await settled();
    const vr = await viewRect();
    const t0 = await turning();
    const i0 = await shot("knurl_diamond");
    await read("(() => { const s = document.querySelector('#opForm [name=pattern]'); s.value = 'straight'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await sleep(1200);
    await settled();
    await waitFor(() => read("document.body.dataset.state !== 'busy'"), "planned", 120000 * SLACK).catch(() => {});
    await settled();
    const t1 = await turning();
    const i1 = await shot("knurl_straight");
    let px = 0;
    for (let y = vr[1]; y < vr[1] + vr[3]; y += 2)
      for (let x = vr[0]; x < vr[0] + vr[2]; x += 2) {
        const a = i0.at(x, y), b = i1.at(x, y);
        if (Math.abs(a[0] - b[0]) + Math.abs(a[1] - b[1]) + Math.abs(a[2] - b[2]) > 60) px++;
      }
    const helixShown = await read("!!document.querySelector('#opForm [name=helix_angle]')");
    check("the knurl's Pattern: Diamond or Straight in its form; Straight: its grooves along X (no A turning in them), the view changes, the helix angle not asked",
      offered === "diamond,straight" && t0 > 0.8 && t1 >= 0 && t1 < 0.1 && px > 3 && !helixShown, JSON.stringify({ offered, t0, t1, px, helixShown }));
    await read("document.activeElement?.blur?.(); true");
    await key("z", 2);
    await settled();
    await clean("knurl pattern");
  }
}
