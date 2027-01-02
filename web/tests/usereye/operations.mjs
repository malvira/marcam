// usereye: an operation's form and wizards: why one is not added, roughness, a flat floor, the feed
// guard, the stock suggestion, the flip wizard and register, the tree steady.
// Run by web/tests/usereye.mjs, in its order (after the views before it); the harness (the browser,
// check, shot, want, SECTION_S, the options) is ./common.mjs. The helpers it takes from the views
// before it come in `shared`.

import { mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { sleep, waitFor } from "../harness.mjs";
import { B, S, SLACK, SUMMARY_LINES, VISIBLE, appUp, check, clean, click, knobUp, projectOpened, read, root, shot, storedZip, testsDir, url,
  viewRect, want, where } from "./common.mjs";

export default async function (shared) {
  const { opened, settled } = shared;
  if (want("why an operation is not added")) {
    await S("Page.navigate", { url });
    await waitFor(() => read("!!document.getElementById('status') && !/Loading engine/i.test(document.getElementById('status').textContent) && document.body.dataset.state !== 'busy'"), "the app", 120000 * SLACK);
    await sleep(1000);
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
    const add = async (name) => {
      await read(`(() => { const s = document.getElementById('treeAddType'); s.value = [...s.options].find((o) => o.textContent.trim() === ${JSON.stringify(name)}).value; s.dispatchEvent(new Event('change', { bubbles: true })); })()`);
      await click("#treeAdd");
      // (the library, for a first tool, or the operation's form: whichever comes, however slow the machine)
      const lib = await waitFor(async () => (await where("dialog[open] .tp-row", "Spiral O Metal 3\.175 x 12")) || (await read("(() => { const t = window.__marcam.state.tree; return !t.adding && (!!t.draft || !!t.selected); })()")) ? { row: await where("dialog[open] .tp-row", "Spiral O Metal 3\.175 x 12") } : null, "the library or the form", 4000 * SLACK).then((x) => x.row, () => null);
      if (lib) await click("dialog[open] .tp-row", "Spiral O Metal 3\.175 x 12");
      await settled();
    };
    const state = () => read(`(() => { const vis = ${VISIBLE}; const w = document.getElementById('addWhy'); if (w && !w.classList.contains('hidden')) w.scrollIntoView({ block: 'nearest' }); return { ops: [...document.querySelectorAll('#tree .tree-op .tree-label')].map((e) => e.textContent.trim().replace(/\\s+/g, ' ')), why: vis(w) ? w.textContent : '' }; })()`);
    await add("Pocket (3-axis)");
    const w0 = await state();
    await shot("add_why_pocket");
    if (!w0.why) console.log(`      (no reason shown: ${await read("(() => { const t = window.__marcam.state.tree; return JSON.stringify({ adding: t.adding, draft: t.draft?.op.type ?? null, selected: t.selected, types: [...document.getElementById('treeAddType').options].map((o) => o.textContent.trim()).join(), type: document.getElementById('treeAddType').value, dialog: document.querySelector('dialog[open]:not(.embedded)')?.id ?? null, rows: document.querySelectorAll('#tpList .tp-row').length, first: document.querySelector('#tpList .tp-row')?.textContent.slice(0, 60) ?? null, setup: t.doc?.setups.find((s) => s.id === t.setup)?.kind ?? null, tools: t.doc?.tools?.length, inFlight: window.__marcam.inFlight(), state: document.body.dataset.state, status: document.getElementById('status').textContent.slice(0, 90), error: document.getElementById('error').textContent.slice(0, 160) }); })()")})`);
    check("a Pocket added with nothing picked: not in the list, a warning says why and what to pick", w0.ops.length === 0 && /^Pocket \(3-axis\) is not in the list yet\. Nothing picked\. Pick .*pocket/.test(w0.why), JSON.stringify(w0));
    await click("#tree [data-act=stock]");
    await settled();
    const w1 = await state();
    check("left without a pick: the warning says it was not added", w1.ops.length === 0 && /^Pocket \(3-axis\) was not added: nothing was picked for it\.$/.test(w1.why), JSON.stringify(w1));
    await add("Custom toolpath (G-code)");
    const wc = await state();
    check("a custom toolpath with no G-code: the warning says so", wc.ops.length === 0 && /^Custom toolpath \(G-code\) is not in the list yet: it has no G-code/.test(wc.why), JSON.stringify(wc));
    await add("Pocket (3-axis)");
    // (the pocket's wall and floor: where the view says they are)
    const at = await viewRect();
    let w2 = null;
    for (const [fx, fy] of [[0.5, 0.5], [0.47, 0.52], [0.53, 0.48], [0.5, 0.45], [0.5, 0.55]]) {
      const p = [at[0] + at[2] * fx, at[1] + at[3] * fy];
      await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: p[0], y: p[1] });
      await sleep(300);
      await S("Input.dispatchMouseEvent", { type: "mousePressed", x: p[0], y: p[1], button: "left", clickCount: 1 });
      await S("Input.dispatchMouseEvent", { type: "mouseReleased", x: p[0], y: p[1], button: "left", clickCount: 1 });
      await settled();
      w2 = await state();
      if (w2.ops.length) break;
    }
    await shot("add_why_picked");
    check("picked on the part: the Pocket is in the list, the warning gone", w2.ops.length === 1 && /^Pocket/.test(w2.ops[0]) && !w2.why, JSON.stringify(w2));
    await add("Facing (3-axis)");
    const w3 = await state();
    check("an operation that needs no pick: in the list at once, no warning", w3.ops.length === 2 && w3.ops.some((x) => /^Facing/.test(x)) && !w3.why, JSON.stringify(w3));
    // one added while another is being planned: it comes by itself once that is done (the plan
    // landing dropped it without a word), the wait said meanwhile
    const pickType = (name) => read(`(() => { const s = document.getElementById('treeAddType'); s.value = [...s.options].find((o) => o.textContent.trim() === ${JSON.stringify(name)}).value; s.dispatchEvent(new Event('change', { bubbles: true })); })()`);
    await pickType("3D roughing");
    await click("#treeAdd");
    await waitFor(() => read("document.body.dataset.state === 'busy' && document.querySelectorAll('#tree .tree-op').length === 3"), "the roughing being planned", 20000).catch(() => {});
    await pickType("3D waterline finishing");
    await click("#treeAdd");
    let waited = "";
    for (let i = 0; i < 600 && (await read("document.querySelectorAll('#tree .tree-op').length")) < 4; i++) {
      waited ||= (/waiting for the toolpaths being planned/.exec((await state()).why) || [""])[0];
      await sleep(200);
    }
    const w4 = await state();
    check("one added while another is being planned: in the list once that is done", w4.ops.length === 4 && /waterline/i.test(w4.ops[3]), JSON.stringify({ w4, waited }));
    await settled();
    await clean("why an operation is not added");
  }
  // ---------------------------------------------------------------- roughness target
  // (survey item 40) its before/after project opened as a person opens it: the after finish's
  // Ra as set, the project plans clean
  if (want("roughness target")) {
    const file = join(testsDir, "..", "..", "tests", "fixtures", "roughness", "roughness_before_after.marcam");
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    const doc = await S("DOM.getDocument");
    const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
    await S("DOM.setFileInputFiles", { files: [file], nodeId });
    await projectOpened();
    await opened();
    // (the after setup may start folded: opened as a person does, a click on it)
    // (below the fold of a long tree, the setup scrolled to first, as a person scrolls to it)
    await read(`document.querySelector('#tree .tree-setup[data-setup="after"] [data-act=setup]')?.scrollIntoView({ block: "center" }) ?? true`);
    await sleep(200);
    await click(`#tree .tree-setup[data-setup="after"] [data-act=setup]`);
    await waitFor(() => read("!!document.querySelector('#tree .tree-op[data-op=after1]')"), "the after setup's operation", 60000 * SLACK);
    // (the tree settled after the setup opened, the op scrolled to, and clicked again if its form
    // did not open: a click while the tree redraws lands on what was there)
    await settled();
    const opCss = "#tree .tree-op[data-op=after1] .tree-label";
    await read(`document.querySelector('${opCss}')?.scrollIntoView({ block: "center" }) ?? true`);
    await sleep(300);
    await click(opCss);
    if (!(await waitFor(() => read("!!document.getElementById('opForm')"), "the op's form", 20000 * SLACK).catch(() => false))) await click(opCss);
    await waitFor(() => read("window.__marcam.planIdle() && document.body.dataset.state !== 'busy'"), "planned", 240000 * SLACK).catch(() => {});
    await settled();
    const form = await read("(() => { const f = document.getElementById('opForm'); return { ra: f?.elements['ra']?.value ?? null }; })()");
    const res = await read(`(() => { const vis = ${VISIBLE}; const t = ${SUMMARY_LINES}; return { tabs: [...document.querySelectorAll('#tabs button')].filter((b) => vis(b)).map((b) => b.textContent), red: t.filter((x) => /GOUGE/.test(x)).slice(0, 2), error: vis(document.getElementById('error')) ? document.getElementById('error').textContent : '' }; })()`);
    await shot("roughness_after");
    check("roughness target: the after finish's Ra 0.5 as set, the project planned clean",
      +form.ra === 0.5 && res.tabs.length >= 1 && res.tabs.every((x) => /OK/.test(x)) && !res.red.length && !res.error, JSON.stringify({ form, res }));
    await clean("roughness target");
  }
  // ---------------------------------------------------------------- rough to a flat floor
  // (Mar: "a hard time getting the bottom of that pocket to final dimension. I think the 3d rough
  // with floor 0 should work") tests/fixtures/rough_flats: a pocket's floor at Z-6.3, between the
  // adaptive roughing's step-downs (1.8 apart). Opened as a person opens it, the roughing clicked
  // in the tree: its G-code cuts a level at the floor, Z-6.300, and the program plans clean
  if (want("rough to a flat floor")) {
    // the project with its mesh in one .marcam, as File > Save writes it (a bare .toml has no mesh)
    const fx = join(testsDir, "..", "..", "tests", "fixtures", "rough_flats");
    const file = join(mkdtempSync(join(tmpdir(), "marcam-flats-")), "rough_flats.marcam");
    writeFileSync(file, storedZip([
      ["project.toml", readFileSync(join(fx, "rough_flats.marcam.toml"))],
      ["pocket_block.stl", readFileSync(join(fx, "pocket_block.stl"))],
    ]));
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    const doc = await S("DOM.getDocument");
    const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
    await S("DOM.setFileInputFiles", { files: [file], nodeId });
    await waitFor(() => read("!!document.querySelector('#tree .tree-op[data-op=rough1]') && document.body.dataset.state !== 'busy'"), "the project opened", 120000 * SLACK);
    await settled();
    const opCss = "#tree .tree-op[data-op=rough1] .tree-label";
    await click(opCss);
    if (!(await waitFor(() => read("!!document.getElementById('opForm')"), "the roughing's form", 20000 * SLACK).catch(() => false))) await click(opCss);
    await waitFor(() => read("window.__marcam.planIdle() && document.body.dataset.state !== 'busy' && /3D roughing/.test(document.getElementById('gcode').value)"), "planned", 240000 * SLACK).catch(() => {});
    await settled();
    // the heights the roughing cuts at (feed moves' Z, 20 or more of them: a level)
    const lv = await read(`(() => {
      const g = document.getElementById('gcode').value;
      const n = new Map();
      let g1 = false;
      for (const line of g.split('\\n')) {
        if (line.startsWith('(')) continue;
        const m = line.match(/\\bG0?([01])\\b/);
        if (m) g1 = m[1] === '1';
        const z = line.match(/Z(-?[\\d.]+)/);
        if (g1 && z && /[XY]/.test(line)) n.set(z[1], (n.get(z[1]) || 0) + 1);
      }
      return [...n].filter(([, c]) => c >= 20).map(([z]) => +z).sort((a, b) => b - a);
    })()`);
    const res = await read(`(() => { const vis = ${VISIBLE}; const t = ${SUMMARY_LINES}; return { tabs: [...document.querySelectorAll('#tabs button')].filter((b) => vis(b)).map((b) => b.textContent), red: t.filter((x) => /GOUGE|COLLISION/.test(x)).slice(0, 2), error: vis(document.getElementById('error')) ? document.getElementById('error').textContent : '' }; })()`);
    await shot("rough_flat_floor");
    check("rough to a flat floor: the roughing cuts a level at the pocket's floor, Z-6.3 (none below it)",
      lv.some((z) => Math.abs(z + 6.3) < 1e-6) && Math.min(...lv) > -6.3 - 1e-6, JSON.stringify(lv));
    check("rough to a flat floor: the program plans clean",
      res.tabs.length >= 1 && res.tabs.every((x) => /OK/.test(x)) && !res.red.length && !res.error, JSON.stringify(res));
    await clean("rough to a flat floor");
  }
  // ---------------------------------------------------------------- feed guard
  // (survey item 39) its before/after project opened as a person opens it: every setup plans
  // clean, the after program's G-code fed at 72 with the guard's comment
  if (want("feed guard")) {
    const file = join(testsDir, "..", "..", "tests", "fixtures", "microfeed", "microfeed_before_after.marcam");
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    const doc = await S("DOM.getDocument");
    const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
    await S("DOM.setFileInputFiles", { files: [file], nodeId });
    await projectOpened();
    await opened();
    // (the after setup may start folded: opened as a person does, a click on it)
    // (below the fold of a long tree, the setup scrolled to first, as a person scrolls to it)
    await read(`document.querySelector('#tree .tree-setup[data-setup="after"] [data-act=setup]')?.scrollIntoView({ block: "center" }) ?? true`);
    await sleep(200);
    await click(`#tree .tree-setup[data-setup="after"] [data-act=setup]`);
    await waitFor(() => read("!!document.querySelector('#tree .tree-op[data-op=after1]')"), "the after setup's operation", 60000 * SLACK);
    await click("#tree .tree-op[data-op=after1] .tree-label");
    await waitFor(() => read("window.__marcam.planIdle() && document.body.dataset.state !== 'busy'"), "planned", 240000 * SLACK).catch(() => {});
    await settled();
    const res = await read(`(() => { const vis = ${VISIBLE}; const t = ${SUMMARY_LINES}; return { tabs: [...document.querySelectorAll('#tabs button')].filter((b) => vis(b)).map((b) => b.textContent), red: t.filter((x) => /GOUGE/.test(x)).slice(0, 2), error: vis(document.getElementById('error')) ? document.getElementById('error').textContent : '' }; })()`);
    await shot("microfeed_after");
    check("feed guard: the project planned clean", res.tabs.length >= 1 && res.tabs.every((x) => /OK/.test(x)) && !res.red.length && !res.error, JSON.stringify(res));
    await clean("feed guard");
  }
  // ---------------------------------------------------------------- stock suggestion
  // (survey item 35) its before/after project opened as a person opens it: the part as drawn in
  // the block round it, and laid flat in the block `marcam suggest` gives; both plan clean
  if (want("stock suggestion")) {
    const file = join(testsDir, "..", "..", "tests", "fixtures", "suggest", "suggest_before_after.marcam");
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    const doc = await S("DOM.getDocument");
    const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
    await S("DOM.setFileInputFiles", { files: [file], nodeId });
    await projectOpened();
    await opened();
    // (the after setup may start folded: opened as a person does, a click on it)
    // (below the fold of a long tree, the setup scrolled to first, as a person scrolls to it)
    await read(`document.querySelector('#tree .tree-setup[data-setup="after"] [data-act=setup]')?.scrollIntoView({ block: "center" }) ?? true`);
    await sleep(200);
    await click(`#tree .tree-setup[data-setup="after"] [data-act=setup]`);
    await waitFor(() => read("!!document.querySelector('#tree .tree-op[data-op=after1]')"), "the after setup's operation", 60000 * SLACK);
    // (the tree settled after the setup opened, the op scrolled to, and clicked again if its form
    // did not open: a click while the tree redraws lands on what was there)
    await settled();
    const opCss = "#tree .tree-op[data-op=after1] .tree-label";
    await read(`document.querySelector('${opCss}')?.scrollIntoView({ block: "center" }) ?? true`);
    await sleep(300);
    await click(opCss);
    if (!(await waitFor(() => read("!!document.getElementById('opForm')"), "the op's form", 20000 * SLACK).catch(() => false))) await click(opCss);
    await waitFor(() => read("window.__marcam.planIdle() && document.body.dataset.state !== 'busy'"), "planned", 600000 * SLACK).catch(() => {});
    await settled();
    const res = await read(`(() => { const vis = ${VISIBLE}; const t = ${SUMMARY_LINES}; return { tabs: [...document.querySelectorAll('#tabs button')].filter((b) => vis(b)).map((b) => b.textContent), red: t.filter((x) => /GOUGE/.test(x)).slice(0, 2), error: vis(document.getElementById('error')) ? document.getElementById('error').textContent : '' }; })()`);
    await shot("stock_suggestion_after");
    check("stock suggestion: the part as drawn and laid flat as suggested, the project planned clean",
      res.tabs.length >= 1 && res.tabs.every((x) => /OK/.test(x)) && !res.red.length && !res.error, JSON.stringify(res));
    await clean("stock suggestion");
  }
  // ---------------------------------------------------------------- flip wizard
  // (survey item 36) its before/after project (the wizard's output beside the before) opened as a
  // person opens it: the flipped setup's facing plans
  if (want("flip wizard")) {
    const file = join(testsDir, "..", "..", "tests", "fixtures", "flip", "flip_before_after.marcam");
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    const doc = await S("DOM.getDocument");
    const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
    await S("DOM.setFileInputFiles", { files: [file], nodeId });
    await projectOpened();
    await opened();
    // (it opens on its first setup: the op's own setup made the active one)
    for (const sid of JSON.parse(await read("JSON.stringify([...document.querySelectorAll('#tree .tree-setup[data-setup]')].map((e) => e.dataset.setup))"))) {
      if (await read("!!document.querySelector('#tree .tree-op[data-op=after_flip_face]')")) break;
      await click(`#tree .tree-setup[data-setup="${sid}"] [data-act=setup]`);
      await sleep(1500);
    }
    await waitFor(() => read("!!document.querySelector('#tree .tree-op[data-op=after_flip_face]')"), "the after setup's operation", 60000 * SLACK);
    await click("#tree .tree-op[data-op=after_flip_face] .tree-label");
    await waitFor(() => read("window.__marcam.planIdle() && document.body.dataset.state !== 'busy'"), "planned", 240000 * SLACK).catch(() => {});
    await settled();
    const res = await read(`(() => { const vis = ${VISIBLE}; return { tabs: [...document.querySelectorAll('#tabs button')].filter((b) => vis(b)).map((b) => b.textContent), error: vis(document.getElementById('error')) ? document.getElementById('error').textContent : '' }; })()`);
    await shot("flip_after");
    check("flip wizard: the project planned", res.tabs.length >= 1 && res.tabs.every((x) => /OK/.test(x)) && !res.error, JSON.stringify(res));
    await clean("flip wizard");
  }
  // ---------------------------------------------------------------- flip register
  // (survey item 36, Kiri:Moto's register) the before/after project (the vise stop alone; dowel
  // holes) opened as a person opens it: the after's flipped setup, its register check first, plans
  if (want("flip register")) {
    const file = join(testsDir, "..", "..", "tests", "fixtures", "flip", "flip_register_before_after.marcam");
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    const doc = await S("DOM.getDocument");
    const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
    await S("DOM.setFileInputFiles", { files: [file], nodeId });
    await projectOpened(3);
    await opened();
    await click(`#tree .tree-setup[data-setup="after_flip"] [data-act=setup]`);
    await waitFor(() => read("!!document.querySelector('#tree .tree-op[data-op=after_flip_register]')"), "the register check", 60000 * SLACK);
    await click("#tree .tree-op[data-op=after_flip_register] .tree-label");
    await waitFor(() => read("window.__marcam.planIdle() && document.body.dataset.state !== 'busy'"), "planned", 240000 * SLACK).catch(() => {});
    await settled();
    const res = await read(`(() => { const vis = ${VISIBLE}; return { tabs: [...document.querySelectorAll('#tabs button')].filter((b) => vis(b)).map((b) => b.textContent), error: vis(document.getElementById('error')) ? document.getElementById('error').textContent : '' }; })()`);
    await shot("flip_register_after");
    check("flip register: the flipped setup with its register check planned", res.tabs.length >= 2 && !res.error, JSON.stringify(res));
    await clean("flip register");
  }
  // ---------------------------------------------------------------- the tree steady as times come in
  // (Mar, 2026-12-15: "keep line heights steady") a project opened: its setups' names stay where
  // they are as its first plan lands and each operation's time comes in (they moved ~30 px half a
  // second after Opened, and a click aimed at one took what moved under it)
  if (want("the tree steady as times come in")) {
    const file = join(testsDir, "..", "..", "tests", "fixtures", "flip", "flip_register_before_after.marcam");
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    // (each setup name's place on the screen, from the moment the project is opened until its first plan's
    // times are in. The page says "Opened" then, but not when its plan began first: the end of its opening
    // counts as well)
    await read("(() => { window.__tops = []; const t0 = performance.now(); const f = () => { const h = [...document.querySelectorAll('#tree .tree-setup[data-setup] > .tree-setuphead')]; const o = !!window.__marcam.state.opening; if (/^Opened/.test(document.getElementById('status')?.textContent || '') || (window.__opening && !o)) window.__open = true; window.__opening = o; if (window.__open && h.length > 3) window.__tops.push(h.map((e) => Math.round(e.getBoundingClientRect().top))); if (performance.now() - t0 < 120000) setTimeout(f, 30); }; f(); return true; })()");
    const doc = await S("DOM.getDocument");
    const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
    await S("DOM.setFileInputFiles", { files: [file], nodeId });
    await projectOpened(3);
    await opened();
    await waitFor(() => read("[...document.querySelectorAll('#tree .tree-op .tree-time')].some((e) => e.offsetWidth)"), "the operations' times", 120000 * SLACK).catch(() => {});
    await sleep(500);
    const r = JSON.parse(await read("JSON.stringify({ tops: window.__tops, times: [...document.querySelectorAll('#tree .tree-op .tree-time')].filter((e) => e.offsetWidth).map((e) => e.textContent) })"));
    const first = r.tops[0] || [], last = r.tops.at(-1) || [];
    const moved = Math.max(0, ...r.tops.flatMap((t) => t.map((y, i) => Math.abs(y - (first[i] ?? y)))));
    check("the tree steady: a setup's name stays put as the opened project's operation times come in (0 px)", r.times.length > 0 && first.length > 3 && moved === 0, JSON.stringify({ first, last, moved, samples: r.tops.length, times: r.times }));
    await clean("the tree steady as times come in");
  }
  // ---------------------------------------------------------------- the setup list steady
  // (Mar's rule: what the page does by itself moves nothing under the pointer) a setup clicked: the
  // rows are placed once, its Detected: line with them (it came in after, and moved the setups below
  // it down a row; here each search for features is held 1.5 s, as on a big part). And a list scrolled
  // down stays there as the tree is drawn again, a plan landing (a part with many features: it went
  // back up by the height of that line, 580 px here)
  if (want("the setup list steady")) {
    const fixture = async (...path) => {
      await S("Page.navigate", { url });
      await appUp();
      await sleep(1000);
      await read("(() => { window.confirm = () => true; return true; })()");
      const doc = await S("DOM.getDocument");
      const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
      await S("DOM.setFileInputFiles", { files: [join(testsDir, "..", "..", "tests", "fixtures", ...path)], nodeId });
      await projectOpened();
      await opened();
      // (the other setups' features looked for ahead)
      await waitFor(() => read("window.__marcam.tree.detectedAhead?.() ?? true"), "the other setups' features", 60000 * SLACK).catch(() => {});
      await settled();
    };
    // the setups' names' places and the list's scroll, at each change
    const watch = () => read("(() => { const w = (window.__rows = { on: true, seen: [] }); const f = () => { if (!w.on) return; const s = JSON.stringify([document.getElementById('treeList').scrollTop, ...[...document.querySelectorAll('#tree .tree-setup[data-setup] > .tree-setuphead')].map((e) => e.getBoundingClientRect().top)].map(Math.round)); if (w.seen.at(-1) !== s) w.seen.push(s); requestAnimationFrame(f); }; f(); return true; })()");
    const seen = async () => JSON.parse(await read("(window.__rows.on = false, JSON.stringify(window.__rows.seen))"));
    await fixture("flip", "flip_before_after.marcam");
    await read("(() => { window.__marcam.callBusy.pickables = 1500; return true; })()");
    const moves = {};
    let lines = 0;
    for (const id of ["after", "after_flip", "before"]) {
      await watch();
      await read(`(() => { document.querySelector('#tree .tree-setup[data-setup="${id}"] [data-act=setup]').click(); return true; })()`);
      await sleep(2500);
      await settled();
      moves[id] = await seen();
      if (await read("!!document.querySelector('#detected .detected-btn')")) lines++;
    }
    await read("(() => { window.__marcam.callBusy.pickables = 0; return true; })()");
    // (as before the click, then as the setup is drawn: two places at the most)
    check("a setup clicked: the setups' rows are placed once, nothing moves them after (its Detected: line there at once)",
      lines >= 2 && Object.values(moves).every((m) => m.length === 2), JSON.stringify({ lines, moves }));
    await fixture("vcarve_inlay", "vcarve_inlay_before_after.marcam");
    const plug = '#tree .tree-setup[data-setup="plug"] [data-act=setup]';
    await read(`(() => { document.querySelector('${plug}').scrollIntoView({ block: "center" }); return true; })()`);
    await sleep(200);
    await watch();
    await read("window.__marcam.tree.refresh().then(() => true)");
    await read("(() => { document.getElementById('generate').click(); return true; })()");
    await sleep(500);
    await waitFor(() => read("window.__marcam.planIdle() && document.body.dataset.state !== 'busy'"), "planned", 120000 * SLACK).catch(() => {});
    await settled();
    const list = await seen();
    check("the setup list scrolled down stays there as the tree is drawn again and a plan lands", list.length === 1 && JSON.parse(list[0])[0] > 100, JSON.stringify(list));
    await clean("the setup list steady");
  }
  // ---------------------------------------------------------------- a project opened as the one before is planned
  // (the plan of the project before, here 2 s longer than it takes, ends while the next one is read,
  // held 12 s: the page said "Updated ...", done, until the next was in; it says "Opening ..." all along)
  if (want("a project opened as the one before is planned")) {
    const slow = new URL(url);
    slow.searchParams.set("testPlanBusyMs", "2000");
    await S("Page.navigate", { url: slow.href });
    // (the plan of the one before: the knob's; the app starts with a blank project, nothing to plan)
    await knobUp();
    await opened();
    // (each status said, and whether a plan was under way then)
    await read("(() => { window.confirm = () => true; const M = window.__marcam; M.callBusy.bundleRead = 12000; const w = (window.__said = []); let last = null; const f = () => { const s = `${document.body.dataset.state}: ${document.getElementById('status').textContent}`; if (s !== last) w.push([(last = s), !!M.state.planning]); }; f(); new MutationObserver(f).observe(document.body, { attributes: true, attributeFilter: ['data-state'], childList: true, characterData: true, subtree: true }); return true; })()");
    const doc = await S("DOM.getDocument");
    const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
    await read("(() => { window.__was = window.__marcam.state.result; document.getElementById('generate').click(); return true; })()");
    await S("DOM.setFileInputFiles", { files: [join(testsDir, "..", "..", "tests", "fixtures", "flip", "flip_before_after.marcam")], nodeId });
    const landed = await waitFor(() => read("window.__marcam.state.result !== window.__was && !window.__marcam.state.planning && window.__marcam.state.tree.doc.setups.length === 1"), "the plan before, ended", 11500).then(() => true, () => false);
    await read("(() => { window.__marcam.callBusy.bundleRead = 0; return true; })()");
    await projectOpened();
    await opened();
    const said = JSON.parse(await read("JSON.stringify(window.__said)"));
    const from = said.findIndex(([x]) => /Opening flip/.test(x)), next = said.slice(from + 1).find(([x]) => !/^busy: Opening flip/.test(x));
    check("a project opened as the plan of the one before ends: \"Opening ...\" until it is opened, never \"Updated\" or \"Generated\" meanwhile",
      landed && from >= 0 && said[from][1] && /^ready: Opened|^busy: Updating/.test(next?.[0] ?? ""), JSON.stringify({ landed, said }));
    await clean("a project opened as the one before is planned");
  }
  // ---------------------------------------------------------------- a rest pocket after an edited one
  // (2027-01-02, machine safety) tests/fixtures/rest_after_edit: a rotary pocket, a short one and a third with
  // Rest. The first made shallower: the third kept the toolpath of the stock as it was, from the plan
  // cache, and went through what the first no longer takes. The G-code is what the engine makes of the
  // project from nothing
  if (want("a rest pocket after an edited one")) {
    const { load } = await import("../../pkg/marcam.js");
    const cam = await load(readFileSync(join(root, "web", "pkg", "marcam.wasm")));
    const fx = join(root, "tests", "fixtures"), part = readFileSync(join(fx, "finned_hub.stl"));
    const p = cam.checkProject(readFileSync(join(fx, "rest_after_edit.marcam.toml"), "utf8")).project;
    const file = join(mkdtempSync(join(tmpdir(), "marcam-rest-edit-")), "rest_after_edit.marcam");
    writeFileSync(file, storedZip([["rest_after_edit.project.json", Buffer.from(JSON.stringify(p))], ["finned_hub.stl", part]]));
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    const doc = await S("DOM.getDocument");
    const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
    await S("DOM.setFileInputFiles", { files: [file], nodeId });
    await waitFor(() => read("document.querySelectorAll('#tree .tree-op').length === 3 && window.__marcam.planIdle() && window.__marcam.state.result?.programs?.length === 1"), "the project planned", 240000 * SLACK);
    await settled();
    const gcode = () => read("window.__marcam.state.result.programs[0].gcode");
    /** The project as it is in the page, planned by an engine that has planned nothing. */
    const fresh = async () => cam.planAndPost(await read("document.getElementById('job').value"), "makera-z1-4axis", part, { setup: "setup1", max_points: 1000 }).programs[0].gcode;
    const g0 = await gcode();
    await read("(() => { const t = document.getElementById('job'), j = JSON.parse(t.value); j.setups[0].operations[0].min_radius = 12; t.value = JSON.stringify(j, null, 2); t.dispatchEvent(new Event('input', { bubbles: true })); return true; })()");
    await sleep(1500);
    await waitFor(() => read("window.__marcam.planIdle()"), "planned again", 240000 * SLACK);
    await settled();
    const g1 = await gcode(), f1 = await fresh();
    await shot("rest_after_edit");
    check("a rest pocket after an edited one: the first made shallower: the G-code is of the stock it leaves now", g1 !== g0 && g1 === f1, JSON.stringify({ lines: g1.split("\n").length, fresh: f1.split("\n").length, before: g0.split("\n").length }));
    await clean("a rest pocket after an edited one");
  }
  // ---------------------------------------------------------------- an export of a rest roughing alone
  // (2027-01-02, machine safety) tests/fixtures/rough_flats with a second, finer roughing of what the
  // first left (Rest): an NC export of it alone was written, though it goes through what the first was
  // to take. Not written, and why; the first's export put before it: written
  if (want("a rest roughing's export")) {
    const { load } = await import("../../pkg/marcam.js");
    const cam = await load(readFileSync(join(root, "web", "pkg", "marcam.wasm")));
    const fx = join(root, "tests", "fixtures", "rough_flats");
    const p = cam.checkProject(readFileSync(join(fx, "rough_flats.marcam.toml"), "utf8")).project, s = p.setups[0];
    p.tools.push({ number: 2, description: "2 mm flat", kind: "flat", diameter: 2, flute_length: 12 });
    s.operations[0].pattern = "zigzag";
    s.operations.push({ ...structuredClone(s.operations[0]), id: "rest2", name: "Rest", tool: 2, rest: true, step_down: 1 });
    s.outputs[0].operations = ["rough1", "rest2"];
    s.exports = [{ name: "rest", operations: ["rest2"] }];
    const dir = mkdtempSync(join(tmpdir(), "marcam-rest-"));
    await B("Browser.setDownloadBehavior", { behavior: "allow", downloadPath: dir });
    const openIt = async (name) => {
      const file = join(dir, `${name}.marcam`);
      writeFileSync(file, storedZip([[`${name}.project.json`, Buffer.from(JSON.stringify(p))], ["pocket_block.stl", readFileSync(join(fx, "pocket_block.stl"))]]));
      await S("Page.navigate", { url });
      await appUp();
      await sleep(1000);
      await read("(() => { window.confirm = () => true; return true; })()");
      const doc = await S("DOM.getDocument");
      const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
      await S("DOM.setFileInputFiles", { files: [file], nodeId });
      await waitFor(() => read(`document.querySelectorAll('#treeExports .tree-exp').length === ${s.exports.length} && window.__marcam.state.result?.exports?.length === ${s.exports.length} && window.__marcam.planIdle()`), "the project planned", 120000 * SLACK);
      await settled();
    };
    /** The rest's export written by its ⤓: its line's state, the error, the file. */
    const press = async () => {
      const state = await read("document.querySelector(\"#treeExports .tree-exp[data-export='rest'] .exp-state\").textContent");
      await click("#treeExports .tree-exp[data-export='rest'] button[data-act=writeexp]");
      const file = await waitFor(async () => readdirSync(dir).find((f) => f === "rest.nc") || ((await read("document.getElementById('error').textContent")) ? "error" : null), "the file, or why not", 30000 * SLACK);
      await sleep(500);
      return { state, file, error: await read("document.getElementById('error').textContent") };
    };
    await openIt("rest_alone");
    const a = await press();
    await shot("rest_export_alone");
    check("a rest roughing's export, the roughing in no export: not written, and why", /not written/.test(a.state) && a.file === "error" && !readdirSync(dir).includes("rest.nc") && /rest2 skips what rough1 cleared/.test(a.error), JSON.stringify(a));
    s.exports.unshift({ name: "rough", operations: ["rough1"] });
    await openIt("rest_after");
    const b = await press();
    check("a rest roughing's export after the roughing's: written", b.file === "rest.nc" && !b.error, JSON.stringify(b));
    await clean("a rest roughing's export");
    await B("Browser.setDownloadBehavior", { behavior: "default" });
    rmSync(dir, { recursive: true, force: true });
  }
}
