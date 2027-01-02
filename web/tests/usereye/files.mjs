// usereye: files and views: the stock from a file, a bundle from the command line, a click while a plan
// runs, unticked and paused operations, the part scaled, a flipped setup's stock, fixed views, saved
// with its toolpaths.
// Run by web/tests/usereye.mjs, in its order (after the views before it); the harness (the browser,
// check, shot, want, SECTION_S, the options) is ./common.mjs. The helpers it takes from the views
// before it come in `shared`.

import { spawnSync } from "node:child_process";
import { existsSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { inflateRawSync } from "node:zlib";
import { sleep, waitFor } from "../harness.mjs";
import { stl } from "../open_pockets.mjs";
import { B, S, SLACK, VISIBLE, appUp, check, clean, click, drag, events, faceAt, key, read, root, shot, storedZip,
  testsDir, type, url, viewRect, want, where } from "./common.mjs";

export default async function (shared) {
  const { settled, typeInto } = shared;
  // (Mar: "need a way to have stock be defined by a mesh or an openscad") the plate's vise: the
  // Stock's type "From a file", a casting picked (60 x 40 x 10, its right half 2 lower): the stock
  // is it, as in its file (the part's file placement), its box in the pane; drawn as its solid,
  // the arrows on it; Centred on the part, an Offset typed, the arrows dragged: each moves it, one
  // Undo step each; planned from it, clean; a saved project keeps the file, reopened the same
  if (want("stock from a file")) {
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; const s = document.getElementById('example'); s.value = 'plate'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#loadExample");
    await settled();
    // the casting: an L in X and Z, 40 deep in Y (its right half, X 30 to 60, 2 lower)
    const L = [[0, -10], [60, -10], [60, -2], [30, -2], [30, 0], [0, 0]];
    const T = [];
    const P = (q, y) => [q[0], y, q[1]];
    for (let k = 1; k + 1 < L.length; k++) {
      T.push([P(L[0], 0), P(L[k], 0), P(L[k + 1], 0)]);
      T.push([P(L[0], 40), P(L[k + 1], 40), P(L[k], 40)]);
    }
    for (let k = 0; k < L.length; k++) {
      const a = L[k], b = L[(k + 1) % L.length];
      T.push([P(a, 0), P(a, 40), P(b, 40)], [P(a, 0), P(b, 40), P(b, 0)]);
    }
    const casting = join(mkdtempSync(join(tmpdir(), "marcam-casting-")), "casting.stl");
    writeFileSync(casting, stl({ triangles: () => T }));
    await click("#tree .tree-setup.active [data-act=stock]");
    await settled();
    const stockNow = () => read("(() => { const d = JSON.parse(document.getElementById('job').value); const s = d.setups[0]; const m = d.models.find((x) => s.part.includes(x.id)); const v = window.__marcam.state.three; const solid = v.groups.stock.children.find((c) => c.userData.carried); let drawn = null; if (solid) { const b = new v.THREE.Box3().setFromObject(solid); drawn = [b.min.toArray(), b.max.toArray()].map((p) => p.map((x) => +x.toFixed(2))); } const t = window.__marcam.handles?.target?.(); return { st: s.stock, part: m?.translate || [0, 0, 0], pane: { file: document.getElementById('stFileName')?.textContent || '', place: document.getElementById('stPlace')?.value || '', fit: !!document.getElementById('stFit'), size: document.getElementById('stFileSize')?.textContent || '', type: document.getElementById('stType')?.value || '' }, drawn, handles: t?.kind || null, arrow: !!window.__marcam.handles?.screenOf?.('translate', 'X') }; })()");
    await read("(() => { const s = document.getElementById('stType'); s.value = 'file'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await sleep(500);
    {
      const doc = await S("DOM.getDocument");
      const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#stockFile" });
      await S("DOM.setFileInputFiles", { files: [casting], nodeId });
    }
    await settled();
    await waitFor(() => read("window.__marcam.state.three.groups.stock.children.some((o) => o.userData.carried)"), "the stock's solid", 60000 * SLACK).catch(() => {});
    await sleep(800);
    const a = await stockNow();
    await shot("stock_from_file");
    const near = (p, q, e = 0.05) => !!p && !!q && p.every((v, k) => Math.abs(v - q[k]) < e);
    const add = (p, d) => p.map((v, k) => v + d[k]);
    check("Stock from a file: the casting picked is the stock, as in its file (with the part's placement), its size in the pane, no Fit to part; drawn as its solid, the arrows on it",
      a.st.shape === "file" && a.st.name === "casting.stl" && near(a.st.min, add([0, 0, -10], a.part)) && near(a.st.max, add([60, 40, 0], a.part)) &&
      a.pane.type === "file" && a.pane.file === a.st.file && a.pane.place === "as_in_file" && !a.pane.fit && /60 x 40 x 10/.test(a.pane.size) &&
      near(a.drawn?.[0], a.st.min, 0.2) && near(a.drawn?.[1], a.st.max, 0.2) && a.handles === "filestock" && a.arrow, JSON.stringify(a));
    // centred on the part, then 1 mm down
    await read("(() => { const s = document.getElementById('stPlace'); s.value = 'centred'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await settled();
    const b = await stockNow();
    const partBox = await read("(async () => { const t = window.__marcam.state.tree; const r = (await window.__marcam.engine('meshTriangles', t.doc, { setup: t.setup, max_triangles: 1 }, window.__marcam.state.mesh)).result; return r.bounds; })()");
    const mid = (lo, hi) => lo.map((v, k) => (v + hi[k]) / 2);
    await read("(() => { const e = document.getElementById('stFOffZ'); e.focus(); e.value = '-1'; e.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await settled();
    const c = await stockNow();
    await read("document.activeElement?.blur?.(); true");
    await key("z", 2);
    await sleep(1500);
    await settled();
    const undone = await stockNow();
    check("Stock from a file: Centred on the part puts its middle at the part's; an Offset typed moves it; Undo takes one step back",
      b.st.place === "centred" && near(mid(b.st.min, b.st.max), mid(partBox[0], partBox[1]), 0.05) &&
      near(c.st.min, add(b.st.min, [0, 0, -1])) && near(c.st.max, add(b.st.max, [0, 0, -1])) && near(undone.st.min, b.st.min) && !undone.st.offset,
      JSON.stringify({ b, partBox, c, undone }));
    // the arrows dragged: its offset
    const ax = await read("JSON.stringify(window.__marcam.handles.screenOf('translate', 'X'))").then((t) => (t ? JSON.parse(t) : null));
    let dragged = null;
    if (ax) {
      await drag(ax, [ax[0] + 60, ax[1]]);
      await sleep(1500);
      await settled();
      dragged = await stockNow();
    }
    check("Stock from a file: its X arrow dragged moves it (its offset), the solid drawn there",
      !!dragged && Math.abs(dragged.st.offset?.[0] ?? 0) > 0.5 && near(dragged.st.min, add(b.st.min, dragged.st.offset), 0.05) && near(dragged.drawn?.[0], dragged.st.min, 0.2), JSON.stringify({ ax, dragged }));
    // planned from it: clean
    await waitFor(() => read("document.body.dataset.state !== 'busy'"), "planned", 240000 * SLACK).catch(() => {});
    await settled();
    const plan = await read(`(() => { const vis = ${VISIBLE}; return { tabs: [...document.querySelectorAll('#tabs button')].filter((b) => vis(b)).map((b) => b.textContent), error: vis(document.getElementById('error')) ? document.getElementById('error').textContent : '', bad: [...document.querySelectorAll('#tree .op-badge, #tree [data-state]')].map((e) => e.dataset.state || '').filter((x) => /fail|error/.test(x)) }; })()`);
    check("Stock from a file: planned from it, every program OK, nothing failed", plan.tabs.length && plan.tabs.every((x) => /OK/.test(x)) && !plan.error && !plan.bad.length, JSON.stringify(plan));
    // saved and opened again: the file kept in it
    const bundle = await read("(async () => { const d = JSON.parse(document.getElementById('job').value); const st = d.setups[0].stock; const e = window.__marcam.state.extraMeshes.get(st.file); const files = [{ name: st.file, bytes: e.bytes }]; const zip = (await window.__marcam.engine('bundleWrite', d, files)).result.bytes; const back = (await window.__marcam.engine('bundleRead', Uint8Array.from(atob(zip), (c) => c.charCodeAt(0)))).result; return { names: back.files.map((f) => f.name), stock: back.project.setups[0].stock }; })()");
    check("Stock from a file: a saved project keeps its file, and its stock as it was", bundle.names.includes(bundle.stock.file) && bundle.stock.shape === "file" && bundle.stock.place === "centred", JSON.stringify(bundle));
    await clean("stock from a file");
  }
  // ---------------------------------------------------------------- a stock from a file, the part with no file
  // the knob, its part a profile in the project (no part file): the Stock's type "From a file", a bar
  // picked 13 mm in radius (the example's own is 12.5). The bar never reached the engine ("its stock's
  // file ... is not given"): the part files are given in place of the part's, and there is none.
  // Planned, played to the end and an operation added, as on any other stock; saved and opened again
  if (want("a stock from a file, the part with no file")) {
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; const s = document.getElementById('example'); s.value = 'knob'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#loadExample");
    await settled();
    const R = 13, N = 72, T = [];
    const at = (x, k) => [x, R * Math.cos((2 * Math.PI * k) / N), R * Math.sin((2 * Math.PI * k) / N)];
    for (let k = 0; k < N; k++) {
      T.push([at(-60, k), at(0, k), at(0, k + 1)].reverse(), [at(-60, k), at(0, k + 1), at(-60, k + 1)].reverse());
      T.push([[0, 0, 0], at(0, k), at(0, k + 1)], [[-60, 0, 0], at(-60, k + 1), at(-60, k)]);
    }
    const dir = mkdtempSync(join(tmpdir(), "marcam-bar-"));
    writeFileSync(join(dir, "bar.stl"), stl({ triangles: () => T }));
    const give = async (selector, file) => {
      const doc = await S("DOM.getDocument");
      const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector });
      await S("DOM.setFileInputFiles", { files: [file], nodeId });
    };
    const now = () => read(`(() => {
      const vis = ${VISIBLE};
      const st = JSON.parse(document.getElementById('job').value).setups[0].stock;
      const solid = window.__marcam.state.three.groups.stock.children.find((o) => o.userData.carried);
      return { shape: st.shape, file: st.file, bytes: window.__marcam.state.extraMeshes.get(st.file)?.bytes?.length || 0, part: window.__marcam.state.mesh?.length ?? null, solid: !!solid,
        ops: [...document.querySelectorAll('#tree .tree-op .op-state')].map((e) => e.dataset.state), state: document.body.dataset.state,
        tabs: [...document.querySelectorAll('#tabs button')].filter((b) => vis(b)).map((b) => b.textContent),
        error: vis(document.getElementById('error')) ? document.getElementById('error').textContent.trim() : '' };
    })()`);
    const planned = async () => {
      await waitFor(async () => { const n = await now(); return n.shape === "file" && (n.error || (n.state === "done" && n.tabs.length > 0)); }, "planned", 120000 * SLACK).catch(() => {});
      await settled();
      return now();
    };
    const good = (n) => n.shape === "file" && n.bytes > 0 && n.part === null && n.solid && !n.error && n.tabs.length > 0 && n.tabs.every((x) => /OK/.test(x)) && n.ops.length > 0 && n.ops.every((x) => x === "planned");
    await click("#tree .tree-setup.active [data-act=stock]");
    await settled();
    await give("#stockFile", join(dir, "bar.stl"));
    const a = await planned();
    await shot("stock_file_no_part_file");
    check("a stock from a file, the part with no file: the bar is the stock, drawn, and every operation is planned from it", good(a), JSON.stringify(a));
    // each thing the page asks the engine about the project, asked as the page asks it (with the part's file, here none)
    const asked = await read(`(async () => {
      const { engine, state } = window.__marcam;
      const d = () => JSON.parse(document.getElementById('job').value);
      const s = d().setups[0].id;
      const out = {};
      for (const [cmd, a] of [["planAndPost", [null, {}]], ["planPreview", [null, { setup: s }]], ["simGrid", [{ setup: s }]], ["simulate", [{ setup: s }]],
        ["workZero", [{ setup: s }]], ["carriedMesh", [{ setup: s }]], ["restCheck", [{ setup: s }]], ["opDefaults", [{ type: "rotary_turning", setup: s, machine: null }]]]) {
        const [first, ...rest] = a;
        out[cmd] = await engine(cmd, d(), first, state.mesh, ...rest).then(() => "ok", (e) => String(e.message || e).slice(0, 160));
      }
      out.gouge = Math.max(...state.result.programs.map((p) => p.gouge?.max_depth ?? 99));
      return out;
    })()`);
    check("a stock from a file, the part with no file: the engine has the bar for the plan, the simulation, the work zero, the rest check and a new operation's defaults, and does not take it for the part (no gouge)",
      Object.entries(asked).every(([k, x]) => (k === "gouge" ? x < 0.05 : x === "ok")), JSON.stringify(asked));
    // played to the end: the stock behind the knob still the bar's 13 mm
    if (!(await read("[...document.querySelectorAll('.view-toggles button')].find((b) => /Simulated stock/.test(b.title))?.getAttribute('aria-pressed') === 'true'"))) await click(".view-toggles button[title^='Simulated stock']");
    await waitFor(() => read("!document.getElementById('vtPlay').disabled"), "the play button enabled", 60000 * SLACK).catch(() => {});
    await click(".view-toggles button[title^='Play']");
    await waitFor(() => read("(() => { const m = window.__marcam.machining.state; return !!m.session && !!m.stock && m.expanded && !m.busy; })()"), "the playback with its stock", 60000 * SLACK).catch(() => {});
    if ((await read("!!window.__marcam.machining.state.playing")) && (await where("#simPlay"))) await click("#simPlay");
    if (await where("#simEnd")) await click("#simEnd");
    await waitFor(() => read("(() => { const m = window.__marcam.machining.state; return !m.busy && !!m.session && m.pos >= m.session.segments; })()"), "the end", 60000 * SLACK).catch(() => {});
    await sleep(1500);
    await shot("stock_file_no_part_file_played");
    // (the stock's radius over its grid, as the playback draws it)
    const played = await read(`(() => {
      const m = window.__marcam.machining.state;
      return { end: !!m.session && m.pos >= m.session.segments, r: +(m.r || []).reduce((a, x) => Math.max(a, x), 0).toFixed(2), least: +(m.r || []).reduce((a, x) => Math.min(a, x), 99).toFixed(2) };
    })()`);
    check("a stock from a file, the part with no file: played to the end, the stock behind the knob the bar's 13 mm, the knob cut", played.end && Math.abs(played.r - R) < 0.05 && played.least < 5, JSON.stringify(played));
    // saved and opened again
    const zip = await read("(async () => { const d = JSON.parse(document.getElementById('job').value); const st = d.setups[0].stock; const e = window.__marcam.state.extraMeshes.get(st.file); return (await window.__marcam.engine('bundleWrite', d, [{ name: st.file, bytes: e.bytes }])).result.bytes; })()");
    writeFileSync(join(dir, "knob_bar.marcam"), Buffer.from(zip, "base64"));
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    await give("#projectOpenFile", join(dir, "knob_bar.marcam"));
    const back = await planned();
    check("a stock from a file, the part with no file: saved and opened again, planned the same", good(back), JSON.stringify(back));
    await clean("a stock from a file, the part with no file");
  }
  // ---------------------------------------------------------------- the part replaced, its stock from a file
  // (found 2026-12-28) with a stock from a file, a part given in the place of the old one lost every operation: the
  // engine was given the new part under the old one's name (or none), and the part was placed on the stock's file as on
  // a bar with no size. The knob (its part a profile) and the plate, each with its stock from a file: Replace model and
  // Import part keep the operations that fit, planned, and the stock where it was
  if (want("the part replaced, its stock from a file")) {
    const dir = mkdtempSync(join(tmpdir(), "marcam-replace-"));
    const N = 72, bar = [], at = (x, k) => [x, 13 * Math.cos((2 * Math.PI * k) / N), 13 * Math.sin((2 * Math.PI * k) / N)];
    for (let k = 0; k < N; k++) bar.push([at(-60, k), at(0, k + 1), at(0, k)], [at(-60, k), at(-60, k + 1), at(0, k + 1)], [[0, 0, 0], at(0, k), at(0, k + 1)], [[-60, 0, 0], at(-60, k + 1), at(-60, k)]);
    writeFileSync(join(dir, "bar.stl"), stl({ triangles: () => bar }));
    const c = (i) => [i & 1 ? 60 : 0, i & 2 ? 40 : 0, i & 4 ? 0 : -10];
    const block = [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]].flatMap(([i, j, k, l]) => [[c(i), c(j), c(k)], [c(i), c(k), c(l)]]);
    writeFileSync(join(dir, "block.stl"), stl({ triangles: () => block }));
    writeFileSync(join(dir, "new_knob.stl"), readFileSync(join(root, "examples", "knob", "knob.stl")));
    writeFileSync(join(dir, "new_dome.stl"), readFileSync(join(root, "examples", "plate", "dome.stl")));
    const give = async (selector, file) => {
      const doc = await S("DOM.getDocument");
      const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector });
      await S("DOM.setFileInputFiles", { files: [join(dir, file)], nodeId });
    };
    const now = () => read(`(() => {
      const vis = ${VISIBLE};
      const d = JSON.parse(document.getElementById('job').value), s = d.setups?.[0];
      return { file: d.models?.find((m) => s?.part.includes(m.id))?.file || '', ops: (s?.operations || []).map((o) => o.type), box: [s?.stock.min, s?.stock.max], shape: s?.stock.shape,
        states: [...document.querySelectorAll('#tree .tree-op .op-state')].map((e) => e.dataset.state), state: document.body.dataset.state,
        tabs: [...document.querySelectorAll('#tabs button')].filter((b) => vis(b)).map((b) => b.textContent),
        error: vis(document.getElementById('error')) ? document.getElementById('error').textContent.trim() : '' };
    })()`);
    const done = async (is) => {
      await waitFor(async () => { const n = await now(); return is(n) && n.state !== "busy" && (n.error || n.states.every((x) => x === "planned")); }, "the part in", 60000 * SLACK).catch(() => {});
      await settled();
      return now();
    };
    // (the operation that does not fit, the knob's profile turning, said in red, and still once it is planned again)
    const noted = (n, example) => (example === "knob" ? /^Setup changed: removed \(they do not fit this setup\): op1 \(rotary_turning: [^)]*\)$/.test(n.error) : !n.error);
    // (each done on the example with its own stock as well: the same operations, programs and issues. The plate's dome is
    // put in the middle of the block, under the pocket, which then cuts into it: an issue on either stock)
    for (const [example, stock, what, selector, file, ops] of [
      ["knob", "bar.stl", "Replace model", "#replaceModelFile", "new_knob.stl", "helical_knurl,flank_chamfer"],
      ["knob", "bar.stl", "Import part", "#importStlFile", "new_knob.stl", "helical_knurl,flank_chamfer"],
      ["plate", "block.stl", "Import part", "#importStlFile", "new_dome.stl", "face,pocket,drill,contour,raster3d,bore"],
    ]) {
      const got = [];
      let a = null;
      for (const own of [true, false]) {
        await S("Page.navigate", { url });
        await appUp();
        await sleep(1000);
        await read(`(() => { window.confirm = () => true; const s = document.getElementById('example'); s.value = '${example}'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()`);
        await click("#loadExample");
        await settled();
        if (!own) {
          await give("#stockFile", stock);
          a = await done((n) => n.shape === "file" && n.tabs.length > 0);
        }
        await give(selector, file);
        got.push(await done((n) => n.file === file));
      }
      const [w, b] = got;
      check(`the part replaced, its stock from a file: ${what} on the ${example} keeps the operations that fit, planned as with its own stock, and the stock where it was`,
        w.ops.join() === ops && w.tabs.length > 0 && a.shape === "file" && b.shape === "file" && b.file === file && b.ops.join() === ops && b.states.length > 0 && b.states.every((x) => x === "planned") &&
        JSON.stringify(b.tabs) === JSON.stringify(w.tabs) && noted(b, example) && noted(w, example) && JSON.stringify(a.box) === JSON.stringify(b.box), JSON.stringify({ own: w, before: a, after: b }));
    }
    // (the engine turns the stock's file as the part's is: a part drawn along Z turns the bar, and that is said)
    {
      const b = readFileSync(join(dir, "new_knob.stl")), n = b.readUInt32LE(80);
      for (let t = 0; t < n; t++) for (let v = 0; v < 4; v++) {
        const o = 84 + 50 * t + 12 * v, [x, y, z] = [0, 4, 8].map((k) => b.readFloatLE(o + k));
        [y, z, x].forEach((q, k) => b.writeFloatLE(q, o + 4 * k));
      }
      writeFileSync(join(dir, "knob_up.stl"), b);
      await S("Page.navigate", { url });
      await appUp();
      await sleep(1000);
      await read("(() => { window.confirm = () => true; const s = document.getElementById('example'); s.value = 'knob'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
      await click("#loadExample");
      await settled();
      await give("#stockFile", "bar.stl");
      await done((n) => n.shape === "file" && n.tabs.length > 0);
      await give("#importStlFile", "knob_up.stl");
      await waitFor(async () => (await now()).file === "knob_up.stl", "the part in", 60000 * SLACK).catch(() => {});
      await settled();
      // (the note comes a moment after the plan)
      await waitFor(() => read("/is turned with its part/.test(document.getElementById('error').textContent)"), "the note", 20000 * SLACK).catch(() => {});
      const said = await read("[...document.querySelectorAll('#error, #status, #setupNote')].map((e) => e.textContent).join(' | ')");
      check("the part replaced, its stock from a file: a part drawn along another axis: the stock turned with it is said", /bar\.stl is turned with its part/.test(said), said);
    }
    // picked operations (the grip: an oval's face, the other oval's pocket, the outline): Replace model with the grip
    // that has one oval keeps two and names the third, and Import part with the same grip under another name keeps all,
    // with the block as it is and from a file
    const fx = join(root, "tests", "fixtures", "picking");
    const proj = JSON.parse(readFileSync(join(fx, "oval_grip.project.json"), "utf8"));
    const g = proj.setups[0], { min, max } = g.stock;
    const cg = (i) => [(i & 1 ? max : min)[0], (i & 2 ? max : min)[1], (i & 4 ? max : min)[2]];
    writeFileSync(join(dir, "grip_block.stl"), stl({ triangles: () => [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]].flatMap(([i, j, k, l]) => [[cg(i), cg(j), cg(k)], [cg(i), cg(k), cg(l)]]) }));
    writeFileSync(join(dir, "one_oval.stl"), readFileSync(join(fx, "oval_grip_one_oval.stl")));
    writeFileSync(join(dir, "same_grip.stl"), readFileSync(join(fx, "oval_grip.stl")));
    const cut = { tool: 2, step_down: 1.5, feed: 800, plunge_feed: 200 };
    g.operations = [{ id: "op1", type: "face", ...cut, depth: 0.1, stepover: 0.6 }, { id: "op2", type: "pocket", ...cut, rect: [1, 1, 5, 5], depth: 0.1, stepover: 0.5 }, { id: "op3", type: "contour", ...cut, path: [[1, 1], [5, 1], [5, 5]], side: "outside", depth: 0.1 }];
    g.outputs = [{ name: "grip", title: "grip", operations: ["op1", "op2", "op3"] }];
    const text = JSON.stringify({ format: "marcam-project", version: 1, project: proj, meshes: { "oval_grip.stl": readFileSync(join(fx, "oval_grip.stl")).toString("base64") } });
    for (const [what, selector, file, wanted] of [["Replace model", "#replaceModelFile", "one_oval.stl", [0, 1, 0]], ["Import part", "#importStlFile", "same_grip.stl", [0, 0, 0]]]) {
      const got = [];
      for (const own of [true, false]) {
        await S("Page.navigate", { url });
        await appUp();
        await sleep(1000);
        await read(`(async () => {
          window.confirm = () => true;
          const M = window.__marcam;
          await M.project.openText(${JSON.stringify(text)}, "oval_grip.marcam.json");
          const d = JSON.parse(document.getElementById('job').value), s = d.setups[0];
          const list = (await M.engine('pickables', d, { setup: s.id }, M.state.mesh)).result;
          const all = list.pickables ?? list;
          const at = [all.find((x) => x.kind === 'flat_face' && x.data.z < -1.4 && x.data.cx < 30), all.find((x) => x.kind === 'pocket' && x.data.outline[0][0] > 30), all.find((x) => x.kind === 'outline')];
          for (const [k, o] of s.operations.entries()) {
            const r = (await M.engine('applyPicks', d, { type: o.type, ids: [at[k].id], setup: s.id, tool: 2, op: o }, M.state.mesh)).result;
            Object.assign(o, r.params, { picks: r.params.picks ?? [at[k].signature] });
            delete o.rect;
          }
          await M.project.openText(JSON.stringify({ ...${text}, project: d }), "oval_grip.marcam.json");
          return true;
        })()`);
        await settled();
        if (!own) {
          await give("#stockFile", "grip_block.stl");
          await waitFor(async () => (await now()).shape === "file", "the block in", 60000 * SLACK).catch(() => {});
          await settled();
        }
        await give(selector, file);
        await waitFor(async () => (await now()).file === file, "the part in", 60000 * SLACK).catch(() => {});
        await settled();
        got.push(await read("(() => { const s = JSON.parse(document.getElementById('job').value).setups[0]; return { shape: s.stock.shape, ops: s.operations.map((o) => [o.type, o.picks?.length || 0, o.error || '']) }; })()"));
      }
      check(`the part replaced, its stock from a file: ${what} with operations on picked features: found again on the new part, with the block as it is and from a file`,
        got[1].shape === "file" && got.every((x) => x.ops.length === 3 && x.ops.every(([, n, e], k) => n === 1 && !!e === !!wanted[k] && (!e || /not on the new model/.test(e)))), JSON.stringify(got));
    }
    await clean("the part replaced, its stock from a file");
  }
  // ---------------------------------------------------------------- the picks kept, the setups with parts of their own
  // (found 2026-12-28) the grip's setup, its three operations on picked features, beside a setup on the same part and one
  // with a part of its own. The first setup's part made another one (a file, or the third's part): its picks were looked
  // for between the two files, or, in the same place, not at all. Another setup's part replaced, and every one of the grip's
  // operations said its feature was "not on the new model". Each change leaves the picked operations of every setup
  // whose features are there as they are, planned, and marks the others
  if (want("the picks kept, the setups with parts of their own")) {
    const fx = join(root, "tests", "fixtures", "picking");
    const dir = mkdtempSync(join(tmpdir(), "marcam-picks-"));
    writeFileSync(join(dir, "new_dome.stl"), readFileSync(join(root, "examples", "plate", "dome.stl")));
    writeFileSync(join(dir, "one_oval.stl"), readFileSync(join(fx, "oval_grip_one_oval.stl")));
    const GONE = "1Pocket 20.00 x 14.00, 1.50 deep, 1 island: not on the new model";
    const bytes = { "oval_grip.stl": readFileSync(join(fx, "oval_grip.stl")), "bracket.stl": readFileSync(join(fx, "bracket.stl")), "grip_too.stl": readFileSync(join(fx, "oval_grip_one_oval.stl")) };
    const proj = JSON.parse(readFileSync(join(fx, "oval_grip.project.json"), "utf8"));
    const cut = { tool: 2, step_down: 1.5, feed: 800, plunge_feed: 200, depth: 0.1 };
    const outputs = (ops) => (ops.length ? [{ name: `grip_${ops[0].id}`, title: "grip", operations: ops.map((o) => o.id) }] : []);
    // (the part and the block where the setup's form puts them: another part in it is in the same place)
    const g = { ...proj.setups[0], stock: { shape: "box", min: [0, 0, -10.5], max: [61, 31, 0] }, operations: [{ id: "op1", type: "face", ...cut, stepover: 0.6 }, { id: "op2", type: "pocket", ...cut, rect: [1, 1, 5, 5], stepover: 0.5 }, { id: "op3", type: "contour", ...cut, path: [[1, 1], [5, 1], [5, 5]], side: "outside" }] };
    const m = { ...proj.models[0], axis: "x", translate: [0.5, 0.5, -0.5] };
    /** The grip's setup, a second one (its part `second`) and a third with a part file of its own (the grip with one oval). */
    const project = (second) => {
      const own = second !== "part";
      return {
        ...proj,
        models: [m, ...(own ? [{ ...m, id: "part2", file: "bracket.stl", name: "bracket.stl" }] : []), { ...m, id: "part3", file: "grip_too.stl", name: "grip_too.stl" }],
        setups: [g, { ...g, id: "setup2", name: "Second", part: [own ? "part2" : "part"], operations: own ? [] : g.operations.map((o, k) => ({ ...o, id: `op${k + 4}` })) }, { ...g, id: "setup3", name: "Third", part: ["part3"], operations: [] }].map((s) => ({ ...s, outputs: outputs(s.operations) })),
      };
    };
    const now = () => read(`(() => { const d = JSON.parse(document.getElementById('job').value), e = document.getElementById('error');
      return { files: d.setups.map((s) => d.models.find((m) => s.part.includes(m.id))?.file), ops: d.setups.map((s) => s.operations.map((o) => (o.picks?.length || 0) + (o.error || ''))), at: d.models.find((m) => d.setups[0].part.includes(m.id))?.translate,
        states: [...document.querySelectorAll('#tree .tree-op .op-state')].map((x) => x.dataset.state),
        marked: document.querySelectorAll('#tree .tree-op .op-error').length, error: e.getClientRects().length ? e.textContent.trim() : '' }; })()`);
    const give = async (selector, file) => {
      const doc = await S("DOM.getDocument");
      const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector });
      await S("DOM.setFileInputFiles", { files: [join(dir, file)], nodeId });
    };
    /** The first setup's form. */
    const form = async () => {
      await read(`(() => { document.querySelector('#tree .tree-setup[data-setup="${g.id}"] [data-act=setup]').click(); return true; })()`);
      await waitFor(() => read("document.getElementById('setupDialog').open && [...document.getElementById('sdModel').options].some((o) => o.value === 'setup:setup3')"), "the first setup's form", 30000 * SLACK);
    };
    for (const [what, second, act, files, first] of [
      ["Replace model on the first setup, its part its own", "part2", () => give("#replaceModelFile", "one_oval.stl"), ["one_oval.stl", "bracket.stl", "grip_too.stl"], ["1", GONE, "1"]],
      ["Replace model on the second setup, its part another file", "part2", async () => {
        await click('#tree .tree-setup[data-setup="setup2"] [data-act=setup]');
        await waitFor(() => read("window.__marcam.state.tree.setup === 'setup2'"), "the second setup", 30000 * SLACK);
        await settled();
        await give("#replaceModelFile", "new_dome.stl");
      }, ["oval_grip.stl", "new_dome.stl", "grip_too.stl"], ["1", "1", "1"]],
      ["the first setup's part, shared with the second, another file in its form", "part", async () => {
        await form();
        await give("#sdModelFile", "one_oval.stl");
        await waitFor(() => read("document.getElementById('sdModel').value === 'picked'"), "the file read", 30000 * SLACK);
        await read("document.getElementById('sdOk').click(); true");
      }, ["one_oval.stl", "oval_grip.stl", "grip_too.stl"], ["1", GONE, "1"]],
      ["the first setup's part, shared with the second, the third's in its form", "part", async () => {
        await form();
        await read("(() => { const s = document.getElementById('sdModel'); s.value = 'setup:setup3'; s.dispatchEvent(new Event('change', { bubbles: true })); document.getElementById('sdOk').click(); return true; })()");
      }, ["grip_too.stl", "oval_grip.stl", "grip_too.stl"], ["1", GONE, "1"]],
      ["the first setup's part, its own, the third's in its form", "part2", async () => {
        await form();
        await read("(() => { const s = document.getElementById('sdModel'); s.value = 'setup:setup3'; s.dispatchEvent(new Event('change', { bubbles: true })); document.getElementById('sdOk').click(); return true; })()");
      }, ["grip_too.stl", "bracket.stl", "grip_too.stl"], ["1", GONE, "1"]],
    ]) {
      await S("Page.navigate", { url });
      await appUp();
      await sleep(1000);
      // (each picked operation on its feature, as a click on it makes it)
      const made = await read(`(async () => {
        window.confirm = () => true;
        const M = window.__marcam, d = ${JSON.stringify(project(second))};
        const grip = Uint8Array.from(atob("${bytes["oval_grip.stl"].toString("base64")}"), (c) => c.charCodeAt(0));
        const all = (await M.engine('pickables', d, { setup: d.setups[0].id }, grip)).result.pickables;
        const at = [all.find((x) => x.kind === 'flat_face' && x.data.z < -1.9 && x.data.cx < 30), all.find((x) => x.kind === 'pocket' && x.data.outline[0][0] > 30), all.find((x) => x.kind === 'outline')];
        for (const s of d.setups) for (const [k, o] of s.operations.entries()) {
          Object.assign(o, { picks: [at[k].signature] }, (await M.engine('applyPicks', d, { type: o.type, ids: [at[k].id], setup: s.id, tool: 2, op: o }, grip)).result.params);
          delete o.rect;
        }
        return JSON.stringify(d);
      })()`);
      writeFileSync(join(dir, "grip.marcam"), storedZip([["grip.project.json", Buffer.from(made)], ...Object.entries(bytes).filter(([f]) => JSON.parse(made).models.some((x) => x.file === f))]));
      await give("#projectOpenFile", "grip.marcam");
      await waitFor(async () => (await now()).ops[0]?.length === 3, "the project open", 60000 * SLACK).catch(() => {});
      await settled();
      const before = await now();
      await act();
      await waitFor(async () => JSON.stringify((await now()).files) === JSON.stringify(files), what, 60000 * SLACK).catch(() => {});
      await settled();
      const said = (await now()).error;
      // (the first setup's operations in the tree, planned)
      await click(`#tree .tree-setup[data-setup="${g.id}"] [data-act=setup]`);
      await waitFor(async () => (await now()).states.length === 3, "the first setup's operations", 30000 * SLACK).catch(() => {});
      await settled();
      const after = await now();
      const gone = first.filter((x) => x !== "1").length;
      check(`the picks kept, the setups with parts of their own: ${what}: the picked operations whose features are there as they were, the others marked`,
        before.ops[0].join() === "1,1,1" && JSON.stringify(after.files) === JSON.stringify(files) && JSON.stringify(after.ops) === JSON.stringify([first, ...before.ops.slice(1)]) && after.states.length === 3 && after.states.every((x) => x !== "planning") && after.marked === gone && (gone || !said) && JSON.stringify(after.at) === JSON.stringify(before.at), JSON.stringify({ before, after, said }));
    }
    await clean("the picks kept, the setups with parts of their own");
  }
  // ---------------------------------------------------------------- a changed part imported under its old name
  // (found 2026-12-28, in review) File > Import part with the part's file, changed and written again under the same name:
  // nothing had another name or place, so the picks were not looked for, and an operation whose feature was gone stayed
  // planned with nothing said. The same where the part was a profile (the knob), whatever the file's name. The part as it
  // was, given again, changes nothing
  if (want("a changed part imported under its old name")) {
    const fx = join(root, "tests", "fixtures", "picking");
    const dirs = ["same", "changed"].map((x) => mkdtempSync(join(tmpdir(), `marcam-import-${x}-`)));
    const grip = readFileSync(join(fx, "oval_grip.stl"));
    writeFileSync(join(dirs[0], "oval_grip.stl"), grip);
    writeFileSync(join(dirs[1], "oval_grip.stl"), readFileSync(join(fx, "oval_grip_one_oval.stl")));
    const N = 72, bar = [], at = (x, k) => [x, 9 * Math.cos((2 * Math.PI * k) / N), 9 * Math.sin((2 * Math.PI * k) / N)];
    for (let k = 0; k < N; k++) bar.push([at(-40, k), at(0, k + 1), at(0, k)], [at(-40, k), at(-40, k + 1), at(0, k + 1)], [[0, 0, 0], at(0, k), at(0, k + 1)], [[-40, 0, 0], at(-40, k + 1), at(-40, k)]);
    writeFileSync(join(dirs[1], "bar.stl"), stl({ triangles: () => bar }));
    const proj = JSON.parse(readFileSync(join(fx, "oval_grip.project.json"), "utf8")), g = proj.setups[0];
    const cut = { tool: 2, step_down: 1.5, feed: 800, plunge_feed: 200, depth: 0.1 };
    g.operations = [{ id: "op1", type: "face", ...cut, stepover: 0.6 }, { id: "op2", type: "pocket", ...cut, rect: [1, 1, 5, 5], stepover: 0.5 }, { id: "op3", type: "contour", ...cut, path: [[1, 1], [5, 1], [5, 5]], side: "outside" },
      { id: "op4", type: "raster3d", tool: 2, x_range: [0, 60], y_range: [0, 30], stepover: 1, sample: 0.3, step_down: 1.5, floor: -9, feed: 800, plunge_feed: 200, geometry: [{ kind: "faces", model: proj.models[0].id, ids: [`tri:${grip.readUInt32LE(80)}:0.4`] }] }];
    g.outputs = [{ name: "grip", title: "grip", operations: ["op1", "op2", "op3"] }];
    const text = JSON.stringify({ format: "marcam-project", version: 1, project: proj, meshes: { "oval_grip.stl": grip.toString("base64") } });
    const errors = () => read("(JSON.parse(document.getElementById('job').value).setups?.[0]?.operations || []).map((o) => (o.picks?.length || 0) + (o.error || ''))");
    const info = () => read("document.getElementById('meshInfo').textContent + '|' + (JSON.parse(document.getElementById('job').value).models || []).map((m) => m.kind + ' ' + (m.file || '')).join()");
    const open = async () => {
      await S("Page.navigate", { url });
      await appUp();
      await sleep(1000);
    };
    const give = async (path) => {
      // (the part put in place is what the import does last before it plans: said by a new `setMesh`)
      await read("(() => { window.confirm = () => true; window.__bytes = window.__marcam.state.mesh; return true; })()");
      const doc = await S("DOM.getDocument");
      const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#importStlFile" });
      await S("DOM.setFileInputFiles", { files: [path], nodeId });
      await waitFor(() => read("window.__marcam.state.mesh !== window.__bytes"), "the part in", 60000 * SLACK).catch(() => {});
      await settled();
    };
    const got = {};
    for (const [k, dir] of [["same", dirs[0]], ["changed", dirs[1]], ["missing", dirs[0]]]) {
      await open();
      await read(`(async () => {
        const M = window.__marcam;
        await M.project.openText(${JSON.stringify(text)}, "oval_grip.marcam.json");
        const d = JSON.parse(document.getElementById('job').value), s = d.setups[0];
        const all = (await M.engine('pickables', d, { setup: s.id }, M.state.mesh)).result.pickables;
        const at = [all.find((x) => x.kind === 'flat_face' && x.data.z < -1.4 && x.data.cx < 30), all.find((x) => x.kind === 'pocket' && x.data.outline[0][0] > 30), all.find((x) => x.kind === 'outline')];
        for (const [k, o] of s.operations.slice(0, 3).entries()) {
          Object.assign(o, { picks: [at[k].signature] }, (await M.engine('applyPicks', d, { type: o.type, ids: [at[k].id], setup: s.id, tool: 2, op: o }, M.state.mesh)).result.params);
          delete o.rect;
        }
        await M.project.openText(JSON.stringify({ ...${text}, project: d, ...(${k === "missing"} ? { meshes: {} } : {}) }), "oval_grip.marcam.json");
        return true;
      })()`);
      await settled();
      const before = await errors();
      await give(join(dir, "oval_grip.stl"));
      got[k] = { before, after: await errors(), info: await info() };
    }
    const as = "1,1,1,0";
    check("a changed part imported under its old name: the part as it was changes nothing, nor the file a project was saved without; changed, the pocket it does not have and the painted faces are marked, the others as they were",
      got.same.before.join() === as && got.same.after.join() === as && got.missing.before.join() === as && got.missing.after.join() === as && got.changed.before.join() === as && /mesh oval_grip\.stl$/.test(got.changed.info) && got.changed.after[0] === "1" && /^1Pocket .*: not on the new model$/.test(got.changed.after[1]) && got.changed.after[2] === "1" && /^0its painted faces are on the part before/.test(got.changed.after[3]), JSON.stringify(got));
    // the knob (its part a profile), its knurl picked on its band, and a plain bar in its place
    await open();
    await read(`(() => {
      window.confirm = () => true;
      const e = document.getElementById('example');
      e.value = 'knob'; e.dispatchEvent(new Event('change', { bubbles: true }));
      document.getElementById('loadExample').click();
      return true;
    })()`);
    await settled();
    const knurl = await read(`(async () => {
      const M = window.__marcam;
      // (the example is a 0.1 job: as a project, for its setup)
      const d = (await M.engine('checkProject', JSON.parse(document.getElementById('job').value))).result.project, s = d.setups[0], o = s.operations.find((x) => x.type === 'helical_knurl');
      const all = (await M.engine('pickables', d, { setup: s.id }, null)).result.pickables;
      const at = all.find((x) => /^Cone X-15/.test(x.label));
      if (!at) return { none: all.map((x) => x.kind) };
      Object.assign(o, { picks: [at.signature] }, (await M.engine('applyPicks', d, { type: o.type, ids: [at.id], setup: s.id, tool: o.tool, op: o }, null)).result.params);
      s.exports = [{ name: "chamfer_only", operations: [s.operations.find((x) => x.type === "flank_chamfer").id] }];
      window.__knobText = JSON.stringify({ format: "marcam-project", version: 1, project: d, meshes: {} });
      await M.project.openText(window.__knobText, "knob.marcam.json");
      return { at: at.label, model: d.models.map((m) => m.kind).join(), id: o.id };
    })()`);
    await settled();
    const op = () => read(`(() => { const o = JSON.parse(document.getElementById('job').value).setups[0].operations.find((x) => x.type === 'helical_knurl'); return o ? (o.picks?.length || 0) + (o.error || '') : 'gone'; })()`);
    const was = await op();
    await give(join(dirs[1], "bar.stl"));
    const now = await op(), what = await info();
    check("a changed part imported under its old name: a file in the place of the knob's profile: its knurl, picked on a band the file does not have, is marked",
      knurl.model === "profile" && was === "1" && /mesh bar\.stl$/.test(what) && /^1.*: not on the new model$/.test(now), JSON.stringify({ knurl, was, now, what }));
    // what was removed stays said (Mar, 2027-01-02): over the plan that follows by itself, what a plan says shown under
    // it, the view and the tree used, and a save; gone with the next change, an undo or another project
    const red = () => read("(() => { const e = document.getElementById('error'); return e.classList.contains('hidden') || !e.offsetHeight ? '' : e.textContent; })()");
    const removed = /^Setup changed: removed \(they do not fit this setup\): op1 \(rotary_turning: [^)]*\)$/;
    const r0 = await red();
    await shot("removed_note_after_replan");
    await read("(() => { window.__marcam.showError('a plan says this'); return true; })()");
    const r1 = await red();
    await read("(() => { document.getElementById('generate').click(); return true; })()");
    await settled();
    const r2 = await red();
    const [vx, vy, vw, vh] = await viewRect();
    await drag([vx + vw * 0.3, vy + vh * 0.7], [vx + vw * 0.4, vy + vh * 0.6]);
    await S("Input.dispatchMouseEvent", { type: "mouseWheel", x: vx + vw / 2, y: vy + vh / 2, deltaX: 0, deltaY: -120 });
    await click("#tree .tree-op");
    await click("#tree .tree-setup.active [data-act=setup]");
    await sleep(1000);
    const r3 = await red();
    const dl = mkdtempSync(join(tmpdir(), "marcam-note-save-"));
    await B("Browser.setDownloadBehavior", { behavior: "allow", downloadPath: dl });
    await read("(() => { window.prompt = () => 'noted'; return true; })()");
    await click("#menuFile > summary");
    await sleep(200);
    await click("#projectSaveAs");
    await waitFor(() => existsSync(join(dl, "noted.marcam")), "noted.marcam saved", 30000 * SLACK);
    await sleep(500);
    const r5 = await red();
    // (and a .nc written: its export says so in the project, no change of the person's)
    await read("(() => { window.showSaveFilePicker = undefined; document.querySelector('#tree [data-act=writeexp]').click(); return true; })()");
    const nc = join(dl, "chamfer_only.nc");
    await waitFor(async () => existsSync(nc) ? read("!!JSON.parse(document.getElementById('job').value).setups[0].exports[0].posted") : (await read("document.getElementById('rapidsContinue')?.click()"), false), "chamfer_only.nc written", 60000 * SLACK);
    await sleep(500);
    const r6 = await red();
    check("a changed part imported under its old name: the operation removed is still said once it is planned again, with what a plan says under it, and with the view turned, zoomed, an operation selected, the project saved and a .nc written",
      removed.test(r0) && r1 === `${r0}\na plan says this` && r2 === r0 && r3 === r0 && r5 === r0 && r6 === r0, JSON.stringify({ r0, r1, r2, r3, saved: r5, written: r6 }));
    await read("(() => { window.__marcam.tree.edit((d) => ((d.setups[0].operations[0].feed = 321), 'Edited the feed.')); return true; })()");
    await settled();
    const r4 = await red(), fed = await read("JSON.parse(document.getElementById('job').value).setups[0].operations[0].feed");
    check("a changed part imported under its old name: the next change takes the message away", r4 === "" && fed === 321, JSON.stringify({ r4, fed }));
    // (the knob's profile and its turning back, and the bar in their place again)
    const again = async () => {
      await read("window.__marcam.project.openText(window.__knobText, 'knob.marcam.json').then(() => true)");
      await settled();
      await give(join(dirs[1], "bar.stl"));
      return red();
    };
    const u0 = await again();
    await read("(() => { document.activeElement?.blur?.(); return true; })()");
    await key("z", 2);
    await settled();
    const u1 = await red(), o0 = await again();
    await read("(() => { const e = document.getElementById('example'); e.value = 'plate'; e.dispatchEvent(new Event('change', { bubbles: true })); document.getElementById('loadExample').click(); return true; })()");
    const o1 = await red();
    await settled();
    const o2 = await red();
    check("a changed part imported under its old name: an undo takes the message away, and so does another project, as it begins to load", removed.test(u0) && u1 === "" && removed.test(o0) && o1 === "" && o2 === "", JSON.stringify({ u0, u1, o0, o1, o2 }));
    await clean("a changed part imported under its old name");
  }
  // ---------------------------------------------------------------- a CLI bundle with a stock from a file
  // (Mar, 2026-12-10: `marcam convert --bundle` left the stock's file out, and the bundle opened
  // without its stock) the plate with its block from a file, 1 mm taller, bundled by the release
  // command line and opened with File > Open: the stock the file's, its solid drawn, planned clean
  if (want("a bundle from the command line with a stock from a file")) {
    const exe = process.env.MARCAM_BIN || join(root, "target", "release", process.platform === "win32" ? "marcam.exe" : "marcam");
    if (!existsSync(exe)) spawnSync("cargo", ["build", "--release", "-p", "marcam-cli"], { cwd: root, stdio: "inherit" });
    const dir = mkdtempSync(join(tmpdir(), "marcam-clibundle-"));
    writeFileSync(join(dir, "dome.stl"), readFileSync(join(root, "examples", "plate", "dome.stl")));
    // the block, X 0 to 60, Y 0 to 40, Z -10 to 1
    const B = [[0, -10], [40, -10], [40, 1], [0, 1]];
    const T = [];
    for (let k = 0; k < B.length; k++) {
      const [y0, z0] = B[k], [y1, z1] = B[(k + 1) % B.length];
      T.push([[0, y0, z0], [60, y0, z0], [60, y1, z1]], [[0, y0, z0], [60, y1, z1], [0, y1, z1]]);
      T.push([[0, 0, 0], [0, y1, z1], [0, y0, z0]], [[60, 0, 0], [60, y0, z0], [60, y1, z1]]);
    }
    writeFileSync(join(dir, "blank.stl"), stl({ triangles: () => T }));
    const text = readFileSync(join(root, "examples", "plate", "plate.marcam.toml"), "utf8").replace(/\r\n/g, "\n")
      .replace('shape = "box"\nmin = [0.0, 0.0, -10.0]\nmax = [60.0, 40.0, 0.0]', 'shape = "file"\nfile = "blank.stl"');
    writeFileSync(join(dir, "plate.marcam.toml"), text);
    const bundle = join(dir, "plate.marcam");
    const cv = spawnSync(exe, ["convert", join(dir, "plate.marcam.toml"), "--bundle", bundle], { encoding: "utf8" });
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    {
      const doc = await S("DOM.getDocument");
      const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
      await S("DOM.setFileInputFiles", { files: [bundle], nodeId });
    }
    await waitFor(() => read("/blank\\.stl/.test(document.getElementById('job').value)"), "the bundle open", 30000).catch(() => {});
    await settled();
    await waitFor(() => read("window.__marcam.state.three.groups.stock.children.some((o) => o.userData.carried)"), "the stock's solid", 60000 * SLACK).catch(() => {});
    await waitFor(() => read("document.body.dataset.state === 'done' && (window.__marcam.state.result?.programs || []).length > 0"), "planned", 120000 * SLACK).catch(() => {});
    await sleep(800);
    await shot("cli_bundle_stock");
    const got = await read(`(() => {
      const vis = ${VISIBLE};
      const st = JSON.parse(document.getElementById('job').value).setups[0].stock;
      const e = window.__marcam.state.extraMeshes.get(st.file);
      return { converted: ${JSON.stringify(cv.status === 0 ? "" : (cv.stderr || "failed").slice(0, 200))}, shape: st.shape, file: st.file, bytes: e?.bytes?.length || 0,
        solid: window.__marcam.state.three.groups.stock.children.some((o) => o.userData.carried),
        tabs: [...document.querySelectorAll('#tabs button')].filter((b) => vis(b)).map((b) => b.textContent),
        error: vis(document.getElementById('error')) ? document.getElementById('error').textContent : '' };
    })()`);
    check("a bundle from the command line with a stock from a file: opened, its stock the file's (in the bundle), its solid drawn",
      !got.converted && got.shape === "file" && got.file === "blank.stl" && got.bytes > 0 && got.solid && !got.error, JSON.stringify(got));
    check("a bundle from the command line with a stock from a file: planned from it, every program OK",
      got.tabs.length > 0 && got.tabs.every((x) => /OK/.test(x)), JSON.stringify(got.tabs));
    await clean("a bundle from the command line with a stock from a file");
  }
  // ---------------------------------------------------------------- a click while a plan runs
  // (Mar: "clicking an op's checkbox, or pausing ops, while things are replanning can leave the plan
  // spinners spinning forever") the plate example, every plan holding its worker 20 s longer
  // (?testPlanBusyMs) as a long plan does; an edit typed, and while its plan runs an operation's
  // checkbox clicked off: the plan of the edit stopped, the one of the click done in about one
  // plan's time (not the rest of the first one and then its own); again with a pause mark clicked
  if (want("a click while a plan runs")) {
    const BUSY = 20000;
    await S("Page.navigate", { url: `${url}${url.includes("?") ? "&" : "?"}testPlanBusyMs=${BUSY}` });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; const s = document.getElementById('example'); s.value = 'plate'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#loadExample");
    const states = () => read("JSON.stringify(Object.fromEntries([...document.querySelectorAll('#tree .tree-op .op-state')].map((e) => [e.dataset.stateFor, e.dataset.state])))").then(JSON.parse);
    const atRest = async () => {
      const s = await states();
      return Object.keys(s).length > 0 && Object.values(s).every((v) => /^(planned|off|empty|paused|held)$/.test(v)) && (await read("document.body.dataset.state !== 'busy'"));
    };
    await waitFor(atRest, "the plate example planned", 240000 * SLACK);
    await settled();
    const badgeOf = (id) => `#tree .tree-op[data-op="${id}"] .op-state`;
    const plans = () => read("window.__marcam.calls.planAndPost || 0");
    /** op5's stepover typed again: a plan under way (some badge being planned). */
    const editPlanned = async () => {
      // (selected already, after the first: a click on it again folds its form away)
      const op5 = () => read(`!!document.querySelector('#tree .tree-op.sel[data-op="op5"]')`);
      if (!(await op5()) || !(await where("#opForm [name=stepover]"))) await click(`#tree .tree-op[data-op="op5"] .tree-label`);
      await waitFor(async () => (await op5()) && !!(await where("#opForm [name=stepover]")), "op5 selected, its form shown", 10000);
      // (the form drawn again as the plan before lands: its field gone for a moment)
      await sleep(1000);
      await waitFor(async () => (await op5()) && !!(await where("#opForm [name=stepover]")), "op5's form", 10000);
      const so = await read("document.querySelector('#opForm [name=stepover]')?.value");
      await typeInto("#opForm [name=stepover]", so === "0.35" ? "0.4" : "0.35");
      await waitFor(async () => Object.values(await states()).includes("planning"), "the edit's plan under way", 20000);
      await sleep(3000);
    };
    // ---- a checkbox clicked off while the edit is planned
    await editPlanned();
    const p0 = await plans();
    const t0 = Date.now();
    await click(`#tree .tree-op[data-op="op3"] input[data-act=enable]`);
    await waitFor(atRest, "planned after the click", 120000 * SLACK).catch(() => {});
    const took1 = Date.now() - t0;
    const s1 = await states();
    const st1 = await read("document.getElementById('status').textContent");
    await shot("click_while_planning");
    check(`an operation's checkbox clicked off while an edit is planned: the edit's plan stopped, the click's done in about one plan's time (${(took1 / 1000).toFixed(1)} s, a plan ${BUSY / 1000} s); every badge planned again, op3 off`,
      took1 < 1.6 * BUSY && s1.op3 === "off" && Object.entries(s1).every(([k, v]) => k === "op3" || v === "planned") && /Updated/.test(st1) && (await plans()) - p0 === 1,
      JSON.stringify({ took1, s1, st1, plans: (await plans()) - p0 }));
    // ---- a pause mark clicked while the edit is planned
    await editPlanned();
    const t2 = Date.now();
    await click(badgeOf("op2"));
    await waitFor(atRest, "planned after the pause", 120000 * SLACK).catch(() => {});
    const took2 = Date.now() - t2;
    const s2 = await states();
    await shot("pause_while_planning");
    const order = await read("JSON.parse(document.getElementById('job').value).setups[0].outputs.flatMap((o) => o.operations)");
    const after2 = order.slice(order.indexOf("op2") + 1).filter((k) => s2[k] && s2[k] !== "off");
    // (and later still: the stopped plan's results never come back over the pause)
    await sleep(BUSY);
    const s3 = await states();
    check(`a pause mark clicked while an edit is planned: the edit's plan stopped, done in about one plan's time (${(took2 / 1000).toFixed(1)} s); op2 paused, the ones after it waiting, and still so a plan's time later`,
      took2 < 1.6 * BUSY && s2.op2 === "paused" && after2.length > 0 && after2.every((k) => s2[k] === "held") && JSON.stringify(s3) === JSON.stringify(s2),
      JSON.stringify({ took2, s2, s3 }));
    await click(badgeOf("op2"));
    await click(`#tree .tree-op[data-op="op3"] input[data-act=enable]`);
    await clean("a click while a plan runs");
    await S("Page.navigate", { url });
    await appUp();
  }
  // ---------------------------------------------------------------- an operation unticked: the wheels after it fill
  // (Mar: "disabling an op with its checkbox triggers a full replan of every op, and the spinners
  // just spin without progress") Mar's impeller-13 (fixtures-local; skipped without it): op2's
  // checkbox clicked off, the badges looked at every 250 ms until the plan is in: op1 kept (never
  // planned again), and each operation planned after it fills its wheel as it goes, none of them
  // only turning for long
  if (want("an operation unticked: the wheels after it fill")) {
    const local = process.env.MARCAM_FIXTURES_LOCAL || join(testsDir, "..", "..", "..", "fixtures-local");
    const file = join(local, "impeller-13.marcam");
    if (!existsSync(file)) console.log("      (skipped: no impeller-13.marcam beside the checkout)");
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
      await waitFor(() => read("/impeller/i.test(document.getElementById('job').value)"), "the project open", 60000).catch(() => {});
      const planned = () => read("document.body.dataset.state !== 'busy' && window.__marcam.planIdle() && [...document.querySelectorAll('#tree .tree-op')].every((e) => !e.querySelector('[data-act=enable]')?.checked || ['planned', 'error', 'empty'].includes(e.querySelector('.op-state')?.dataset.state))");
      await sleep(3000);
      await waitFor(planned, "the impeller planned", 900000 * SLACK);
      await settled();
      await read(`(() => { const L = (window.__badges = []), t0 = performance.now(); window.__badgeTimer = setInterval(() => L.push([Math.round(performance.now() - t0), [...document.querySelectorAll('#tree .tree-op:not(.off)')].map((e) => { const b = e.querySelector('.op-state'); return [e.dataset.op, b?.dataset.state || '', b?.classList.contains('spin') ? -1 : +(getComputedStyle(b).getPropertyValue('--p') || 0)]; })]), 250); return true; })()`);
      await click(`#tree .tree-op[data-op="op2"] input[data-act=enable]`);
      await sleep(3000);
      await waitFor(planned, "planned without op2", 900000 * SLACK).catch(() => {});
      const log = await read("(() => { clearInterval(window.__badgeTimer); return JSON.stringify(window.__badges); })()").then(JSON.parse);
      const st = await read("document.getElementById('status').textContent");
      await shot("unticked_wheels");
      // per operation: how long it was planned, the longest it only turned, the most it filled
      const per = {};
      let last = 0;
      for (const [t, row] of log) {
        for (const [id, state, p] of row) {
          const o = (per[id] ||= { planning: 0, spin: 0, spinRun: 0, most: 0, t: null });
          if (state === "planning" && o.t != null) {
            o.planning += t - last;
            if (p < 0) { o.spinRun += t - last; o.spin = Math.max(o.spin, o.spinRun); } else o.spinRun = 0;
            o.most = Math.max(o.most, p);
          }
          o.t = t;
        }
        last = t;
      }
      const after = Object.entries(per).filter(([id, o]) => id !== "op1" && o.planning > 10000);
      check(`op2 unticked on the impeller: op1 kept, never planned again; each operation planned after it (${after.map(([id, o]) => `${id} ${(o.planning / 1000).toFixed(0)} s, filled to ${o.most.toFixed(2)}, only turning ${(o.spin / 1000).toFixed(0)} s at most`).join("; ")}) fills its wheel as it goes`,
        (per.op1?.planning ?? 0) === 0 && after.length >= 1 && after.every(([, o]) => o.most >= 0.8 && o.spin < 15000) && /1 unchanged/.test(st),
        JSON.stringify({ per, st }));
      await clean("an operation unticked: the wheels after it fill");
      await S("Page.navigate", { url });
      await appUp();
    }
  }
  // ---------------------------------------------------------------- an eye with an operation paused
  // (Mar: "the hiding toolpath buttons don't seem to hide toolpaths for the op anymore") the plate,
  // seen from the top: op4 paused (op5 held behind it): their toolpaths go from the view; then
  // op6's eye clicked: its toolpath goes too, and comes back with a click again
  if (want("an eye with an operation paused")) {
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; const s = document.getElementById('example'); s.value = 'plate'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#loadExample");
    const states = () => read("JSON.stringify(Object.fromEntries([...document.querySelectorAll('#tree .tree-op .op-state')].map((e) => [e.dataset.stateFor, e.dataset.state])))").then(JSON.parse);
    const atRest = async () => {
      const s = await states();
      return Object.keys(s).length > 0 && Object.values(s).every((v) => /^(planned|off|empty|paused|held)$/.test(v)) && (await read("document.body.dataset.state !== 'busy'"));
    };
    await waitFor(atRest, "the plate example planned", 240000 * SLACK);
    await settled();
    await read("window.__marcam.setView('top', {})");
    await sleep(2500);
    const vr = await viewRect();
    /** Pixels of the view that differ between two shots. */
    const changed = (a, b) => {
      let n = 0;
      for (let y = vr[1] + 40; y < vr[1] + vr[3] - 30; y += 2)
        for (let x = vr[0]; x < vr[0] + vr[2] - 140; x += 2) {
          const p = a.at(x, y), q = b.at(x, y);
          if (p && q && Math.abs(p[0] - q[0]) + Math.abs(p[1] - q[1]) + Math.abs(p[2] - q[2]) > 60) n++;
        }
      return n;
    };
    /** Until the view stops changing (the playback opened again). */
    const still = async (name) => {
      let last = await shot(name);
      for (let i = 0; i < 30; i++) {
        await sleep(1000);
        await settled();
        const now = await shot(name);
        if (changed(last, now) < 20) return now;
        last = now;
      }
      return last;
    };
    const all = await still("eye_paused_all");
    await click(`#tree .tree-op[data-op="op4"] .op-state`);
    await waitFor(async () => (await states()).op4 === "paused" && (await atRest()), "op4 paused", 60000 * SLACK);
    const paused = await still("eye_paused_op4");
    const s1 = await states();
    const goneP = changed(all, paused);
    check(`op4 paused (op5 held behind it): their toolpaths go from the view (${goneP} pixels changed)`,
      s1.op4 === "paused" && s1.op5 === "held" && goneP > 300, JSON.stringify({ s1, goneP }));
    await click(`#tree .tree-op[data-op="op6"] [data-act=eye]`);
    const hidden = await still("eye_paused_op6_hidden");
    await click(`#tree .tree-op[data-op="op6"] [data-act=eye]`);
    const back = await still("eye_paused_op6_back");
    const goneE = changed(paused, hidden), backE = changed(paused, back);
    check(`with op4 paused, op6's eye clicked: its toolpath goes from the view (${goneE} pixels changed), and comes back with a click again (${backE} differ from before)`,
      // (op6 alone: 359 pixels on the PC, 299 on GitHub's ubuntu runner)
      goneE > 150 && backE < goneE / 5, JSON.stringify({ goneE, backE }));
    await click(`#tree .tree-op[data-op="op4"] .op-state`);
    await clean("an eye with an operation paused");
    await S("Page.navigate", { url });
    await appUp();
  }
  // ---------------------------------------------------------------- the part scaled
  // (Mar #30: "scale parts ... part of the part positioning ... visual gizmos ... a separate visual
  // editing mode from position and rotation ... the option to type in scaling") the plate example's
  // dome: Scale in the Part's Handles row (the arrows and rings gone, the cubes there); its X cube
  // dragged out (the percent beside it, the part wider about its middle, X only, Locked unticked);
  // Ctrl+Z; 200 typed Locked (all three); the middle cube dragged (all alike); Reset to 100%;
  // Position again (the arrows back). Its operations' picks stay picked throughout.
  if (want("the part scaled")) {
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; const s = document.getElementById('example'); s.value = 'plate'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#loadExample");
    await waitFor(() => read("document.getElementById('meshInfo').textContent.includes('dome.stl')"), "the plate", 60000);
    await settled();
    await click("#tree .tree-setup.active [data-act=part]");
    await settled();
    const placed = () => read(`(async () => { const M = window.__marcam; const d = JSON.parse(document.getElementById('job').value); const id = M.state.tree.setup; const [lo, hi] = (await M.engine('meshTriangles', d, { setup: id }, M.state.mesh)).result.bounds; const s = d.setups.find((x) => x.id === id); const m = d.models.find((x) => s.part.includes(x.id) && x.kind === 'mesh'); return { mid: [0, 1, 2].map((i) => (lo[i] + hi[i]) / 2), size: [0, 1, 2].map((i) => hi[i] - lo[i]), scale: m.scale || null, errors: s.operations.filter((o) => o.error).map((o) => o.id + ': ' + o.error), typed: JSON.stringify(s.operations.map((o) => [o.rect, o.x_range, o.y_range, o.points, o.holes])) }; })()`);
    const shown = () => read("(() => { const h = window.__marcam.handles.state; const v = (id) => document.getElementById(id)?.value ?? null; return { arrows: !!h.tc?.visible, rings: !!h.rc?.visible, cubes: !!h.sc?.visible, x: v('ptSX'), y: v('ptSY'), z: v('ptSZ'), lock: document.getElementById('ptSLock')?.checked ?? null, on: document.querySelector('#partPane .handle-modes .on')?.textContent || '' }; })()");
    const cube = (axis, rf) => read(`JSON.stringify(window.__marcam.handles.screenOf('scale', '${axis}'${rf == null ? "" : `, ${rf}`}))`).then((t) => (t ? JSON.parse(t) : null));
    const near = (a, b, tol = 0.02) => a.every((v, i) => Math.abs(v - b[i]) < tol);
    const p0 = await placed();
    const img0 = await shot("scale_before");
    await click('#partPane .handle-modes [data-hmode="scale"]');
    await settled();
    const sh = await shown();
    await shot("scale_mode");
    check("Scale in the Part's Handles row: the arrows and rings gone, the cubes in the view, X, Y and Z typed at 100 %, Locked", !sh.arrows && !sh.rings && sh.cubes && sh.on === "Scale" && sh.x === "100" && sh.y === "100" && sh.z === "100" && sh.lock === true, JSON.stringify(sh));
    // the X cube dragged out half as far again along its stem
    const a = await cube("X"), b = await cube("X", 1.5);
    let said = "";
    if (a && b) said = await drag(a, b, 16);
    await settled();
    const p1 = await placed();
    const img1 = await shot("scale_x_dragged");
    const px = (i0, i1) => {
      let n = 0;
      for (let y = 0; y < i0.h; y += 3) for (let x = 0; x < i0.w; x += 3) { const p = i0.at(x, y), q = i1.at(x, y); if (Math.abs(p[0] - q[0]) + Math.abs(p[1] - q[1]) + Math.abs(p[2] - q[2]) > 60) n++; }
      return n;
    };
    const kx = p1.scale?.[0] ?? 1;
    const sh1 = await shown();
    check(`its X cube dragged out: the percent said as it went ("${said}"), the part ${(kx * 100).toFixed(0)}% along X only, about its middle (drawn wider), Locked unticked, its X field ${sh1.x}; the pocket, holes and outline typed on the stock where they were`,
      !!a && /^X \d+%$/.test(said) && `X ${Math.round(kx * 100)}%` === said && kx > 1.2 && kx < 1.8 && p1.scale[1] === 1 && p1.scale[2] === 1 && Math.abs(p1.size[0] - p0.size[0] * kx) < 0.02 && near(p1.size.slice(1), p0.size.slice(1)) && near(p1.mid, p0.mid) && sh1.lock === false && sh1.x === String(+(kx * 100).toFixed(2)) && px(img0, img1) > 150 && !p1.errors.length && p1.typed === p0.typed,
      JSON.stringify({ a, b, said, p0, p1, sh1 }));
    // one edit: Ctrl+Z takes it back
    await read("document.activeElement?.blur?.(); true");
    await key("z", 2);
    await settled();
    const p2 = await placed();
    check("Ctrl+Z takes the scale back (one edit)", p2.scale === null && near(p2.size, p0.size) && near(p2.mid, p0.mid), JSON.stringify(p2));
    // typed: Locked ticked again, 200 in X: all three 200 %
    if (!(await shown()).lock) await click("#ptSLock");
    await click("#ptSX");
    await key("a", 2);
    for (const ch of "200") await type(ch);
    await sleep(1200);
    await settled();
    const p3 = await placed();
    const sh3 = await shown();
    await shot("scale_typed_200");
    check(`200 typed in X, Locked: Y and Z say 200 too, the part twice its size along each, its middle where it was (fields ${sh3.x}, ${sh3.y}, ${sh3.z})`,
      JSON.stringify(p3.scale) === "[2,2,2]" && p3.typed === p0.typed && sh3.y === "200" && sh3.z === "200" && near(p3.size, p0.size.map((v) => 2 * v)) && near(p3.mid, p0.mid) && !p3.errors.length, JSON.stringify({ p3, sh3 }));
    // the middle cube: up and right, bigger alike along all three
    const c = await cube("all");
    let said2 = "";
    if (c) said2 = await drag(c, [c[0] + 60, c[1] - 40], 12);
    await settled();
    const p4 = await placed();
    check(`the middle cube dragged up and right: bigger alike along X, Y and Z ("${said2}")`,
      !!c && Array.isArray(p4.scale) && p4.scale[0] > 2.2 && p4.scale.every((v) => v === p4.scale[0]) && `${+(p4.scale[0] * 100).toFixed(2)}%` === said2 && near(p4.mid, p0.mid, 0.05) && !p4.errors.length, JSON.stringify({ c, said2, p4 }));
    // Reset to 100%: as in the file, where it was
    await click("#ptSReset");
    await settled();
    const p5 = await placed();
    const sh5 = await shown();
    check("Reset to 100%: the part as in its file, where it was, the fields 100", p5.scale === null && near(p5.size, p0.size) && near(p5.mid, p0.mid, 0.05) && sh5.x === "100" && sh5.y === "100" && sh5.z === "100", JSON.stringify({ p5, sh5 }));
    // Position again: the arrows back, no cubes
    await click('#partPane .handle-modes [data-hmode="move"]');
    await settled();
    const sh6 = await shown();
    check("Position again: the arrows back, the cubes and the scale fields gone", sh6.arrows && !sh6.rings && !sh6.cubes && sh6.x === null, JSON.stringify(sh6));
    await clean("the part scaled");
  }

  // ---------------------------------------------------------------- a flipped setup's stock see-through
  // (Mar, 2026-12-13: "when doing a flipped setup, the stock outline is rendering as solid. it should
  // just be an outline") Mar's wood bin (a copy, where it is beside the checkout): setup 1 faces the
  // block, setup 2 takes what it left turned over (x180). In light and dark: setup 2's stock drawn as
  // setup 1's is (the see-through tint, its outline), and the part seen through it: the Part toggle
  // clicked off and on changes the view where the part is, and nothing of the page is over it there
  if (want("a flipped setup's stock see-through")) {
    const local = process.env.MARCAM_FIXTURES_LOCAL || join(testsDir, "..", "..", "..", "fixtures-local");
    const file = join(local, "wood-gridfinity-bin.marcam");
    if (!existsSync(file)) console.log("      (skipped: no wood-gridfinity-bin.marcam beside the checkout)");
    else {
      for (const theme of ["light", "dark"]) {
        await S("Emulation.setEmulatedMedia", { features: [{ name: "prefers-color-scheme", value: theme }] });
        await S("Page.navigate", { url });
        await appUp();
        await sleep(1000);
        await read("(() => { window.confirm = () => true; return true; })()");
        {
          const doc = await S("DOM.getDocument");
          const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
          await S("DOM.setFileInputFiles", { files: [file], nodeId });
        }
        await waitFor(() => read("/wood-gridfinity-bin/.test(document.getElementById('job').value)"), "the project open", 60000).catch(() => {});
        await settled();
        // the stock as it is drawn: its see-through solids' look, whether its outline is drawn
        const look = () => read(`(() => { const v = window.__marcam.state.three; const out = { solids: [], lines: 0, carried: v.groups.stock.children.some((c) => c.userData.carried), dark: matchMedia('(prefers-color-scheme: dark)').matches };
          v.groups.stock.traverse((o) => { if (o.userData.guide) return; if (o.isLineSegments) out.lines++; else if (o.isMesh) out.solids.push({ transparent: o.material.transparent, opacity: +o.material.opacity.toFixed(3), color: o.material.color.getHexString(), depthWrite: o.material.depthWrite }); });
          return out; })()`);
        // the Part toggle clicked off, then on: how much of the view changed, and what is under the
        // part's middle on the screen
        const throughPart = async (name) => {
          await read("window.__marcam.setView('iso', {})");
          await sleep(1500);
          const vr = await viewRect();
          const mid = await read(`(() => { const v = window.__marcam.state.three; const b = new v.THREE.Box3().setFromObject(v.groups.part); if (b.isEmpty()) return null; const c = b.getCenter(new v.THREE.Vector3()).project(v.camera); const r = v.renderer.domElement.getBoundingClientRect(); const x = r.left + (c.x + 1) / 2 * r.width, y = r.top + (1 - c.y) / 2 * r.height; const e = document.elementFromPoint(x, y); return { at: [Math.round(x), Math.round(y)], view: e === v.renderer.domElement || !!e?.closest?.('#view3d') && e.tagName === 'CANVAS' }; })()`);
          const on = await shot(`${name}_${theme}`);
          await click("#viewToggles button[data-v=part]");
          await sleep(1200);
          const off = await shot(`${name}_${theme}_part_off`);
          await click("#viewToggles button[data-v=part]");
          await sleep(1200);
          let changed = 0, near = 0;
          for (let y = vr[1]; y < vr[1] + vr[3]; y += 3)
            for (let x = vr[0]; x < vr[0] + vr[2]; x += 3) {
              const p = on.at(x, y), q = off.at(x, y);
              if (p && q && Math.abs(p[0] - q[0]) + Math.abs(p[1] - q[1]) + Math.abs(p[2] - q[2]) > 30) changed++;
            }
          if (mid) for (let dy = -12; dy <= 12; dy += 2) for (let dx = -12; dx <= 12; dx += 2) { const p = on.at(mid.at[0] + dx, mid.at[1] + dy), q = off.at(mid.at[0] + dx, mid.at[1] + dy); if (p && q && Math.abs(p[0] - q[0]) + Math.abs(p[1] - q[1]) + Math.abs(p[2] - q[2]) > 30) near++; }
          return { changed, near, mid };
        };
        const l1 = await look();
        const s1 = await throughPart("flipped_stock_setup1");
        await click('#tree .tree-setup[data-setup="setup2"] [data-act=setup]');
        await settled();
        await waitFor(() => read("window.__marcam.state.three.groups.stock.children.some((o) => o.userData.carried) && !window.__marcam.state.three.drawing"), "the carried stock drawn", 120000 * SLACK).catch(() => {});
        await settled();
        const l2 = await look();
        const s2 = await throughPart("flipped_stock_setup2");
        const same = l1.solids.length > 0 && l2.solids.length > 0 && l2.solids.every((m) => m.transparent && !m.depthWrite && m.opacity < 1 && l1.solids.some((n) => n.opacity === m.opacity && n.color === m.color && n.transparent === m.transparent));
        check(`(${theme}) the flipped setup 2's stock drawn as setup 1's: the see-through tint and its outline, not a solid`,
          l2.carried && same && l2.lines > 0 && l1.lines > 0 && l2.dark === (theme === "dark"), JSON.stringify({ l1, l2 }));
        check(`(${theme}) the part seen through the flipped setup's stock: the Part toggle changes the view where the part is (as in setup 1), nothing over it on the page`,
          !!s2.mid && s2.mid.view && s2.near > 20 && s2.changed > 300 && s1.changed > 300, JSON.stringify({ s1, s2 }));
        await clean(`a flipped setup's stock (${theme})`);
      }
      await S("Emulation.setEmulatedMedia", { features: [] });
    }
  }

  // ---------------------------------------------------------------- saved with its toolpaths
  // (Mar #29: Save and Save As with "Include toolpaths": opened again, the operations nothing
  // changed for show done at once, not planned again; the paused ones still paused; a file
  // saved without them plans as before) the plate example, op4 paused, saved with the box
  // ticked and again unticked, each opened again
  // (Mar: "the fixed views (such as top) need to use the projection that doesn't show depth ...
  // this should just be a wide rectangle with a square inside it") New project, a 3-axis setup,
  // a square block imported into a wider stock; the view cube's Top face clicked: orthographic,
  // the stock's top and bottom drawn as one rectangle; zoomed with the wheel and orbited with a
  // drag: perspective again, framed as it was; a face picked by a click in the Top view. In the
  // dark and the light page.
  if (want("fixed views drawn flat")) {
    const dir = mkdtempSync(join(tmpdir(), "marcam-ortho-"));
    const sq = join(dir, "square_block.stl");
    {
      // a 20 x 20 x 10 block, its top at Z0
      const v = (i) => [i & 1 ? 20 : 0, i & 2 ? 20 : 0, i & 4 ? 0 : -10];
      const quads = [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]];
      const tris = quads.flatMap(([a, b, c, d]) => [[a, b, c], [a, c, d]]);
      const buf = Buffer.alloc(84 + 50 * tris.length);
      buf.write("marcam test: a square block", 0);
      buf.writeUInt32LE(tris.length, 80);
      tris.forEach((t, k) => t.forEach((i, j) => v(i).forEach((x, q) => buf.writeFloatLE(x, 84 + 50 * k + 12 + 12 * j + 4 * q))));
      writeFileSync(sq, buf);
    }
    const scheme0 = ["dark", "light"].find((x) => process.argv.includes(`--${x}`));
    const cam = () => read("window.__marcam.state.three.camera.type");
    /** The stock's top and bottom faces through the view's camera: two page rectangles; and its
     *  outline at the orbit target's height (where the two cameras are framed the same). */
    const faces = () => read(`(() => { const v = window.__marcam.state.three; const g = v.groups.stock; g.updateMatrixWorld(true); const b = new v.THREE.Box3().setFromObject(g); if (b.isEmpty()) return null; const rc = v.renderer.domElement.getBoundingClientRect(); const rect = (z) => { let lo = [Infinity, Infinity], hi = [-Infinity, -Infinity]; for (const x of [b.min.x, b.max.x]) for (const y of [b.min.y, b.max.y]) { const p = new v.THREE.Vector3(x, y, z).project(v.camera); const sx = rc.left + ((p.x + 1) / 2) * rc.width, sy = rc.top + ((1 - p.y) / 2) * rc.height; lo = [Math.min(lo[0], sx), Math.min(lo[1], sy)]; hi = [Math.max(hi[0], sx), Math.max(hi[1], sy)]; } return [...lo, ...hi].map((q) => +q.toFixed(1)); }; return JSON.stringify({ top: rect(b.max.z), bottom: rect(b.min.z), mid: rect(v.controls.target.z) }); })()`).then((t) => (t ? JSON.parse(t) : null));
    const same = (a, b, tol) => a && b && a.every((q, i) => Math.abs(q - b[i]) <= tol);
    const topFace = async () => {
      const p = JSON.parse(await read("JSON.stringify(window.__marcam.viewCube.screenOf('top'))"));
      await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: p[0], y: p[1] });
      await S("Input.dispatchMouseEvent", { type: "mousePressed", x: p[0], y: p[1], button: "left", clickCount: 1 });
      await S("Input.dispatchMouseEvent", { type: "mouseReleased", x: p[0], y: p[1], button: "left", clickCount: 1 });
      await sleep(200);
      await waitFor(() => read("!window.__marcam.viewCube.busy()"), "the view turned to the top", 5000).catch(() => {});
      await sleep(600);
    };
    for (const scheme of ["dark", "light"]) {
      await S("Emulation.setEmulatedMedia", { features: [{ name: "prefers-color-scheme", value: scheme }] });
      await S("Page.navigate", { url });
      await appUp();
      await sleep(1000);
      await read("(() => { window.confirm = () => true; return true; })()");
      await click("#menuFile > summary");
      await sleep(200);
      await click("#projectNew");
      await settled();
      await read("(() => { const s = document.getElementById('treeAddKind'); s.value = 'vise'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
      await click("#treeAddSetup");
      await settled();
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
      const fc = await Promise.race([chooser, sleep(10000).then(() => null)]);
      if (!fc) throw new Error("no file chooser opened by the Part line's Import model");
      await S("DOM.setFileInputFiles", { files: [sq], backendNodeId: fc.backendNodeId });
      await waitFor(() => read("/square_block/.test(document.querySelector('#tree .tree-setup.active [data-act=part]')?.textContent || '')"), "the square block as the part", 60000);
      await settled();
      // the stock selected (drawn, no handles), wider than the part
      await click("#tree [data-act=stock]");
      await sleep(800);
      const stock = await read("document.querySelector('#tree .tree-setup.active [data-act=stock]')?.textContent.trim() || ''");
      await settled();
      const iso = await cam();
      await shot(`ortho_${scheme}_iso`);
      await topFace();
      const f = await faces();
      const kind = await cam();
      await shot(`ortho_${scheme}_top`);
      check(`${scheme}: the view cube's Top clicked: orthographic, the stock's top and bottom drawn as one rectangle (no depth); the home view was perspective`,
        iso === "PerspectiveCamera" && kind === "OrthographicCamera" && !!f && same(f.top, f.bottom, 0.6) && f.top[2] - f.top[0] > 40,
        JSON.stringify({ stock, iso, kind, f }));
      // zoomed in with the wheel: still orthographic, drawn bigger
      const [x0, y0, w, h] = await viewRect();
      const mid = [Math.round(x0 + w * 0.5), Math.round(y0 + h * 0.55)];
      await S("Input.dispatchMouseEvent", { type: "mouseWheel", x: mid[0], y: mid[1], deltaX: 0, deltaY: -240 });
      await sleep(600);
      let fz = await faces();
      for (let i = 0; i < 20; i++) {
        await sleep(200);
        const again = await faces();
        if (same(again.top, fz.top, 0.1)) break;
        fz = again;
      }
      const kz = await cam();
      const wide = (r) => r[2] - r[0];
      check(`${scheme}: zoomed in the Top view: still orthographic, the stock drawn bigger, still one rectangle`,
        kz === "OrthographicCamera" && !!fz && wide(fz.top) > wide(f.top) * 1.05 && same(fz.top, fz.bottom, 0.6), JSON.stringify({ kz, before: f.top, after: fz?.top }));
      // orbited by a small drag: perspective, framed as it was (no jump)
      // (upward: from straight above, a drag down only pushes against the pole)
      await drag([mid[0], mid[1]], [mid[0] + 4, mid[1] - 10], 5);
      await sleep(600);
      const fo = await faces();
      const ko = await cam();
      await shot(`ortho_${scheme}_orbited`);
      const centre = (r) => [(r[0] + r[2]) / 2, (r[1] + r[3]) / 2];
      // (at the target's height: the top face, nearer the camera, is drawn bigger in perspective)
      const moved = fo ? Math.hypot(...centre(fo.mid).map((q, i) => q - centre(fz.mid)[i])) : Infinity;
      const ratio = fo ? wide(fo.mid) / wide(fz.mid) : 0;
      check(`${scheme}: orbited away by a drag: perspective again, the stock where it was and as big (no jump)`,
        ko === "PerspectiveCamera" && moved < 0.06 * w && ratio > 0.92 && ratio < 1.08, JSON.stringify({ ko, moved: +moved.toFixed(1), ratio: +ratio.toFixed(3), top: fo?.top, mid: fo?.mid, was: fz.mid }));
      // a facing on it, its faces picked by a click in the Top view
      await read("(() => { const s = document.getElementById('treeAddType'); const o = [...s.options].find((o) => /^Facing/.test(o.textContent.trim())); if (!o) return false; s.value = o.value; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
      await click("#treeAdd");
      const lib = await waitFor(() => where("dialog[open] .tp-row"), "the library", 4000).catch(() => null);
      if (lib) await click("dialog[open] .tp-row");
      await settled();
      if (!(await read("!!window.__marcam.state.tree.pickMesh"))) await click("#tree .tree-op [data-act=select]");
      await waitFor(() => read("!!window.__marcam.state.tree.pickMesh && !!window.__marcam.state.tree.pick"), "picking for the facing", 60000).catch(() => {});
      await sleep(500);
      await topFace();
      const kp = await cam();
      // (the block's top: the highest flat face)
      const at = await read(faceAt("(x) => x.kind === 'flat_face' && x.data.z === Math.max(...t.pick.list.filter((y) => y.kind === 'flat_face').map((y) => y.data.z))"));
      const kinds = await read("JSON.stringify((window.__marcam.state.tree.pick?.list || []).map((x) => x.kind + (x.data?.z != null ? '@' + (+x.data.z).toFixed(2) : '')))");
      const n0 = await read("document.querySelectorAll('#pickChips .pick-chip').length");
      if (at) {
        await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: at[0], y: at[1] });
        await S("Input.dispatchMouseEvent", { type: "mousePressed", x: at[0], y: at[1], button: "left", clickCount: 1 });
        await S("Input.dispatchMouseEvent", { type: "mouseReleased", x: at[0], y: at[1], button: "left", clickCount: 1 });
      }
      await waitFor(() => read(`document.querySelectorAll('#pickChips .pick-chip').length !== ${n0}`), "the pick", 10000).catch(() => {});
      await sleep(500);
      const chips = await read("[...document.querySelectorAll('#pickChips .pick-chip')].map((c) => c.textContent.replace('×', '').trim())");
      await shot(`ortho_${scheme}_picked`);
      check(`${scheme}: in the Top view (orthographic) a click on the block's top face picks it`,
        kp === "OrthographicCamera" && !!at && chips.length === n0 + 1 && chips.some((c) => /Flat face/i.test(c)), JSON.stringify({ kp, at, n0, chips, kinds }));
      await key("Escape");
      await settled();
      await clean(`fixed views drawn flat (${scheme})`);
    }
    await S("Emulation.setEmulatedMedia", { features: scheme0 ? [{ name: "prefers-color-scheme", value: scheme0 }] : [] });
    rmSync(dir, { recursive: true, force: true });
    await S("Page.navigate", { url });
    await appUp();
  }
  if (want("saved with its toolpaths")) {
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; const s = document.getElementById('example'); s.value = 'plate'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#loadExample");
    const states = () => read("JSON.stringify(Object.fromEntries([...document.querySelectorAll('#tree .tree-op .op-state')].map((e) => [e.dataset.stateFor, e.dataset.state])))").then(JSON.parse);
    const atRest = async () => {
      const s = await states();
      return Object.keys(s).length > 0 && Object.values(s).every((v) => /^(planned|off|empty|paused|held|error)$/.test(v)) && (await read("document.body.dataset.state !== 'busy' && window.__marcam.planIdle()"));
    };
    await waitFor(atRest, "the plate example planned", 240000 * SLACK);
    await settled();
    await click(`#tree .tree-op[data-op="op4"] .op-state`);
    await waitFor(async () => (await states()).op4 === "paused" && (await atRest()), "op4 paused", 60000 * SLACK);
    await settled();
    const before = await states();
    const dl = mkdtempSync(join(tmpdir(), "marcam-eye-paths-"));
    await B("Browser.setDownloadBehavior", { behavior: "allow", downloadPath: dl });
    /** File > Save as... to `name` (the box ticked or not): the file written. */
    const saveAs = async (name, tick) => {
      await read(`(() => { window.prompt = () => ${JSON.stringify(name)}; return true; })()`);
      await click("#menuFile > summary");
      await sleep(200);
      if ((await read("document.getElementById('saveToolpaths').checked")) !== tick) await click("#saveToolpaths");
      await sleep(200);
      if (!(await read("document.getElementById('menuFile').open"))) await click("#menuFile > summary");
      await sleep(200);
      await click("#projectSaveAs");
      const file = join(dl, `${name}.marcam`);
      await waitFor(() => existsSync(file) && !readdirSync(dl).some((f) => /\.crdownload$/.test(f)), `${name}.marcam saved`, 30000);
      await sleep(500);
      await read("(() => { const d = document.getElementById('menuFile'); if (d) d.open = false; return true; })()");
      return file;
    };
    const withPaths = await saveAs("plate-paths", true);
    const without = await saveAs("plate-plain", false);
    await B("Browser.setDownloadBehavior", { behavior: "default" });
    /** Open `file` in a fresh page: how long until it is at rest, the badges, what the status says. */
    const reopen = async (file) => {
      await S("Page.navigate", { url });
      await appUp();
      await sleep(1000);
      await read("(() => { window.confirm = () => true; window.__marcam.__statuses = []; const st = document.getElementById('status'); new MutationObserver(() => window.__marcam.__statuses.push(st.textContent)).observe(st, { childList: true, characterData: true, subtree: true }); window.__marcam.__banner = null; new MutationObserver(() => { const e = document.getElementById('emptyState'); if (e && /Generate/.test(e.textContent)) window.__marcam.__banner ||= e.textContent.trim(); }).observe(document.body, { childList: true, subtree: true }); return true; })()");
      const t0 = Date.now();
      {
        const doc = await S("DOM.getDocument");
        const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
        await S("DOM.setFileInputFiles", { files: [file], nodeId });
      }
      await waitFor(async () => Object.keys(await states()).length > 0, "the project open", 60000);
      await sleep(1500);
      await waitFor(atRest, "opened and at rest", 240000 * SLACK);
      await settled();
      const ms = Date.now() - t0;
      return { ms, states: await states(), box: await read("document.getElementById('saveToolpaths').checked"), banner: await read("window.__marcam.__banner"),
        said: (await read("JSON.stringify(window.__marcam.__statuses)").then(JSON.parse)).filter((s) => /planned/i.test(s)).slice(-3) };
    };
    const a = await reopen(withPaths);
    await shot("paths_reopened");
    const reused = a.said.some((s) => /planned 0 operations, \d+ unchanged/.test(s));
    // (Mar, 2026-12-17: "this banner needs to go") no "Opened ... Generate to plan its toolpaths."
    // card with a Generate button while it opens: it plans by itself
    check("a project opened (Update automatically on): no \"Generate to plan\" card nor Generate button over the view at any time while it opens",
      a.banner === null && (await read("!document.getElementById('emptyGenerate')")), JSON.stringify({ banner: a.banner }));
    check(`saved with "Include toolpaths", opened again: every operation shows as it was (planned, op4 paused, op5 held) without being planned again ("planned 0 operations"), in ${(a.ms / 1000).toFixed(1)} s, the box still ticked`,
      JSON.stringify(a.states) === JSON.stringify(before) && reused && a.box === true, JSON.stringify({ before, a }));
    // an edit after it: that operation planned again (the paths kept are no longer its own)
    await click(`#tree .tree-op[data-op="op4"] .op-state`);
    await waitFor(async () => (await states()).op4 !== "paused" && (await atRest()), "op4 resumed", 240000 * SLACK);
    const r = await states();
    check("then op4 resumed: it and op5 are planned", r.op4 === "planned" && r.op5 === "planned", JSON.stringify(r));
    const b = await reopen(without);
    check(`saved without the box ticked, opened again: planned as before (every operation planned, nothing paused), the box unticked`,
      Object.values(b.states).every((v) => /^(planned|off|empty)$/.test(v)) && !b.said.some((s) => /planned 0 operations/.test(s)) && b.box === false, JSON.stringify(b));
    // (Mar: "I saved a regenerated impeller-15 and included toolpaths but when I reloaded it it
    // started regenerating the toolpaths again": its file held no toolpaths) the same project
    // opened again in this page, its planning worker still keeping its operations (each reused,
    // none planned), saved with the box ticked: the file holds every operation's toolpaths
    {
      await read("(() => { window.confirm = () => true; return true; })()");
      const doc = await S("DOM.getDocument");
      const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
      await S("DOM.setFileInputFiles", { files: [without], nodeId });
      await sleep(1500);
      await waitFor(atRest, "opened again and at rest", 240000 * SLACK);
      await settled();
      await B("Browser.setDownloadBehavior", { behavior: "allow", downloadPath: dl });
      const again = await saveAs("plate-again", true);
      await B("Browser.setDownloadBehavior", { behavior: "default" });
      // (the zip's toolpaths.json, read from its local header: stored or deflated)
      const entry = (file, name) => {
        const z = readFileSync(file);
        for (let i = 0; i + 30 < z.length; i++) {
          if (z.readUInt32LE(i) !== 0x04034b50) continue;
          const method = z.readUInt16LE(i + 8), size = z.readUInt32LE(i + 18), n = z.readUInt16LE(i + 26), x = z.readUInt16LE(i + 28);
          if (z.toString("utf8", i + 30, i + 30 + n) !== name) continue;
          const data = z.subarray(i + 30 + n + x, i + 30 + n + x + size);
          return (method === 8 ? inflateRawSync(data) : data).toString("utf8");
        }
        return null;
      };
      const kept = JSON.parse(entry(again, "toolpaths.json") || "{}").ops || [];
      const ops = Object.values(await states()).filter((v) => v === "planned").length;
      check("the project opened again in the same page (its operations reused by the planning worker, none planned), saved with \"Include toolpaths\": the file holds every planned operation's toolpaths (it held none)",
        ops > 0 && kept.length >= ops, JSON.stringify({ kept: kept.length, planned: ops }));
    }
    rmSync(dl, { recursive: true, force: true });
    await clean("saved with its toolpaths");
    await S("Page.navigate", { url });
    await appUp();
  }
}
