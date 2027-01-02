// usereye: the core path (a new project, the knob in a vise, its handles, the stock typed, a setup
// added, an operation edited live, the playback, NC exports): every run does it; its helpers go to the
// views after it.
// Run by web/tests/usereye.mjs, in its order (after the views before it); the harness (the browser,
// check, shot, want, SECTION_S, the options) is ./common.mjs.
// What it returns goes on to the views after it, in `shared`.

import { existsSync, mkdtempSync, readdirSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { loadExample } from "../example.mjs";
import { sleep, waitFor } from "../harness.mjs";
import { B, FAST, S, SLACK, VISIBLE, appUp, check, clean, click, drag, events, handleColours, key, partDrawn, read,
  root, shot, type, url, viewRect, views, where } from "./common.mjs";

export default async function (shared) {
  // ---------------------------------------------------------------- a fresh page
  await appUp();
  await sleep(1500);
  // New project (File > New)
  await click("#menuFile > summary");
  await sleep(200);
  await click("#projectNew");
  await sleep(1200);
  // (File > New is done once the engine has let the old project go: its empty state then. A fixed
  // 1.2 s read it before that once, at a retry's start under the PC's full load; on the PC it
  // shows in 1.3-1.7 s under load)
  await waitFor(() => where("#emptyState button", "Add setup"), "the new project's empty state", 60000 * SLACK).catch(() => {});
  await clean("New project");
  // (Mar's left pane) no Machine and no Attach mesh at its top; "No setups yet" and its
  // button; Add setup makes one at once (a plate), its part then loaded on its Part line
  const top = await read(`(() => { const vis = ${VISIBLE}; return { machine: vis(document.getElementById('machine')), mesh: vis(document.getElementById('mesh')) }; })()`);
  check("a new project: no Machine and no Attach mesh at the top of the left pane", !top.machine && !top.mesh, JSON.stringify(top));
  const prompt = await read("document.getElementById('emptyState')?.textContent || ''");
  check("a new project says \"No setups yet\" with its + Add setup button (no Import STL there)", /No setups yet/.test(prompt) && !!(await where("#emptyState button", "Add setup")) && !(await where("#emptyState button", "Import STL")), prompt.trim());
  await click("#emptyState button", "Add setup");
  await waitFor(() => where("#tree .tree-setup [data-act=setup]"), "the setup added", 60000).catch(() => {});
  await sleep(1500);
  await clean("Add setup with nothing loaded");
  check("Add setup with nothing loaded: a setup at once (a plate)", /block|plate/i.test(await read("document.querySelector('#tree .tree-setup.active')?.textContent || ''")), await read("document.querySelector('#tree .tree-setup.active')?.textContent.trim().slice(0, 80) || ''"));
  await click("#tree .tree-setup.active [data-act=part]");
  await sleep(800);
  const stockShown = () => read("document.querySelector('#tree .tree-setup.active [data-act=stock]')?.textContent.trim() || ''");
  const plate = await stockShown();
  // the knob's STL through the Part line's file chooser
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
  await S("DOM.setFileInputFiles", { files: [join(root, "examples", "knob", "knob.stl")], backendNodeId: fc.backendNodeId });
  await sleep(1500);
  await clean("Import model (the Part line)");
  await waitFor(() => read("/knob/.test(document.querySelector('#tree .tree-setup.active [data-act=part]')?.textContent || '')"), "the knob as the setup's part", 60000);
  // (Mar: "importing a model shouldn't change the stock") the plate as it was, the knob in it
  check("importing a model leaves the stock as it was", (await stockShown()) === plate && /\d/.test(plate), `${plate} -> ${await stockShown()}`);
  // the setup selected: switched to a 3-axis vise in its details
  await click("#tree .tree-setup [data-act=setup]");
  await sleep(800);
  await clean("the setup selected");
  const vise = await where(".sd-kind", "3-axis vise");
  check("the setup's type can be changed in its details (no Edit setup button, no dialog)", !!vise && !(await where("button", "^Edit setup")));
  if (vise) {
    await click(".sd-kind", "3-axis vise");
    await waitFor(() => read("/vise/i.test(document.querySelector('#tree .tree-setup.active')?.textContent || '')"), "the setup a vise", 60000).catch(() => {});
    await sleep(2500);
  }
  await clean("switched to a vise");
  // (Mar, the Z1's vise: the jaws clamp left to right, the fixed one on the left) a new vise's jaws
  // stand one at each X face of its block, both at the block's middle in Y
  const jawBoxes = await read("(() => { const st = window.__marcam.state; const g = st.three.groups.jaws; const s = st.tree.doc.setups.find((x) => x.id === st.tree.setup); return JSON.stringify({ o: s?.holding?.orientation, jaws: g.children.filter((c) => c.userData.jaw).map((c) => [+c.position.x.toFixed(2), +c.position.y.toFixed(2)]), stock: s?.stock }); })()").then(JSON.parse);
  const sbx = jawBoxes.stock?.shape === "box" ? jawBoxes.stock : null;
  check("a new vise's jaws clamp left to right: one beside each X face of the block, both at its middle in Y", jawBoxes.o === "x_left" && !!sbx && jawBoxes.jaws.length === 2 && jawBoxes.jaws[0][0] < sbx.min[0] && jawBoxes.jaws[1][0] > sbx.max[0] && Math.abs(jawBoxes.jaws[0][1] - jawBoxes.jaws[1][1]) < 0.02 && Math.abs(jawBoxes.jaws[0][1] - (sbx.min[1] + sbx.max[1]) / 2) < 0.02, JSON.stringify(jawBoxes));
  // (Mar: "a way to set the vise orientation to support different setups") the Fixture's Jaws line: each
  // way picked on the screen moves the jaws, the fixed one on the side it names; nothing else moves
  // (settled is defined further down: the same wait, said here)
  const atRest = async () => {
    await waitFor(() => read("document.body.dataset.state !== 'busy'"), "the app at rest", 120000).catch(() => {});
    await sleep(2500);
  };
  await click("#tree .tree-setup.active [data-act=fixture]");
  await atRest();
  await waitFor(() => where("#fxOrient"), "the Fixture's Jaws line", 30000);
  const jawsNow = () => read("(() => { const st = window.__marcam.state; const g = st.three.groups.jaws; const s = st.tree.doc.setups.find((x) => x.id === st.tree.setup); return JSON.stringify({ o: s?.holding?.orientation, shown: document.getElementById('fxOrient')?.selectedOptions[0]?.textContent, jaws: g.children.filter((c) => c.userData.jaw).map((c) => [+c.position.x.toFixed(2), +c.position.y.toFixed(2), !!c.userData.fixed]) }); })()").then(JSON.parse);
  const pickJaws = async (v) => { await read(`(() => { const s = document.getElementById('fxOrient'); s.value = '${v}'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()`); await atRest(); await sleep(400); return jawsNow(); };
  const openY0 = (await where("#fxOpen"))?.[1];
  const jr = await pickJaws("x_right");
  check("Jaws: Left to right, fixed jaw right: the jaws at the X faces, the fixed one the right one, said in the line", jr.o === "x_right" && /fixed jaw right/i.test(jr.shown) && jr.jaws.length === 2 && jr.jaws[0][0] < 0 && jr.jaws[1][0] > 60 && jr.jaws[1][2] === true && jr.jaws[0][2] === false, JSON.stringify(jr));
  const jb = await pickJaws("y_back");
  check("Jaws: Front to back, fixed jaw back: the jaws at the Y faces (in front of and behind the block), the fixed one behind", jb.o === "y_back" && jb.jaws.length === 2 && jb.jaws[0][1] < 0 && jb.jaws[1][1] > 40 && Math.abs(jb.jaws[0][0] - 30) < 0.02 && jb.jaws[1][2] === true && jb.jaws[0][2] === false, JSON.stringify(jb));
  const jf = await pickJaws("y_front");
  check("Jaws: Front to back, fixed jaw front: the fixed one in front", jf.o === "y_front" && jf.jaws[0][1] < 0 && jf.jaws[0][2] === true && jf.jaws[1][2] === false, JSON.stringify(jf));
  const jl = await pickJaws("x_left");
  check("Jaws: back to Left to right, fixed jaw left; the Fixture's fields did not move", jl.o === "x_left" && jl.jaws[0][0] < 0 && jl.jaws[0][2] === true && jl.jaws[1][2] === false && Math.abs(((await where("#fxOpen"))?.[1] ?? -1) - (openY0 ?? -2)) < 1, JSON.stringify(jl));
  await shot("fixture_jaws_orientation");
  const r = await viewRect();
  let img = await shot("vise_setup_selected");
  let v = await views();
  check("exactly one 3D view drawn, and it is what is under the pointer", v.n === 1 && v.top === "CANVAS", JSON.stringify(v));
  let hc = handleColours(img, r);
  // (Mar: "the part modification gizmo should only be visible in the part modification
  // screen"): the handles only with the Part selected; none on the setup, the Stock, an
  // operation, the simulation
  const handlesOn = (hc) => hc.n.red > 40 && hc.n.green > 40 && hc.n.blue > 40;
  const handlesVisible = () => read("!!window.__marcam.handles?.state?.tc?.visible");
  check("the setup selected: no handles in the view", !handlesOn(hc) && !(await handlesVisible()), JSON.stringify(hc.n));
  // the Stock: its handles; its X size typed digit by digit, drawn wider as typed
  await click("#tree [data-act=stock]");
  await sleep(1000);
  const paneShown = (id) => read(`(() => { const vis = ${VISIBLE}; const e = document.getElementById('${id}'); if (!e) return false; e.scrollIntoView({ block: 'nearest' }); return vis(e.querySelector('.tree-outname') || e); })()`);
  check("clicking the Stock line (on its sizes) shows the Stock's pane", await paneShown("stockPane") && !(await paneShown("setupHost")));
  img = await shot("stock_selected");
  hc = handleColours(img, r);
  check("the Stock selected: no handles in the view", !handlesOn(hc) && !(await handlesVisible()), JSON.stringify(hc.n));
  // (how wide the stock is drawn, in the view's pixels: its box through the view's camera,
  // within the view. By its outline's colour the span came out short on CI: software GL draws
  // thin lines another way, and a long stock's edges were only partly found)
  const drawnSpan = () => read("(() => { const v = window.__marcam.state.three; const g = v.groups.stock; g.updateMatrixWorld(true); const b = new v.THREE.Box3().setFromObject(g); if (b.isEmpty()) return 0; const el = v.renderer.domElement; const w = el.clientWidth; let lo = Infinity, hi = -Infinity; for (const x of [b.min.x, b.max.x]) for (const y of [b.min.y, b.max.y]) for (const z of [b.min.z, b.max.z]) { const p = new v.THREE.Vector3(x, y, z).project(v.camera); const sx = Math.max(0, Math.min(w, ((p.x + 1) / 2) * w)); lo = Math.min(lo, sx); hi = Math.max(hi, sx); } return Math.round(hi - lo); })()");
  const span0 = await drawnSpan();
  const field = await where("#stX") || await where("#stLen");
  check("the stock's size is a field in the pane", !!field);
  const spans = [];
  if (field) {
    await click(await read("document.getElementById('stX') ? '#stX' : '#stLen'"));
    await key("a", 2);
    for (const ch of ["1", "5", "0"]) {
      await type(ch);
      await sleep(900);
      await shot(`typed_${ch}`);
      spans.push(await drawnSpan());
    }
    const shown = await read("(document.getElementById('stX') || document.getElementById('stLen')).value");
    check("typing 150 shows 150 and the stock is drawn bigger as it is typed", shown === "150" && spans[2] > spans[0] && spans[2] > span0, `shown ${shown}; spans ${span0} -> ${spans.join(", ")}`);
  }
  await clean("the stock typed");
  // the Part: its handles; the X arrow dragged, the part moved on screen, its value shown
  await click("#tree [data-act=part]");
  await sleep(1000);
  check("clicking the Part line (on its file name) shows the Part's pane", await paneShown("partPane"));
  img = await shot("part_selected");
  hc = handleColours(img, r);
  check("the Part selected: handles in the view", handlesOn(hc) && (await handlesVisible()), JSON.stringify(hc.n));
  const before = (await partDrawn())?.cx;
  if (hc.pts.red.length) {
    // the red arrow: from its pixels' middle, outward from the handles' middle
    const mid = (ps) => ps.reduce((a, p) => [a[0] + p[0] / ps.length, a[1] + p[1] / ps.length], [0, 0]);
    const c = mid([...hc.pts.green, ...hc.pts.blue]);
    const red = mid(hc.pts.red);
    const d = [red[0] - c[0], red[1] - c[1]];
    let l = Math.hypot(...d) || 1;
    // (the arrow's shaft starts at the middle, the ring goes round it: the red nearest the
    // middle, a little out, is the arrow)
    const near = hc.pts.red.filter((p) => Math.hypot(p[0] - c[0], p[1] - c[1]) > 12).sort((a, b) => Math.hypot(a[0] - c[0], a[1] - c[1]) - Math.hypot(b[0] - c[0], b[1] - c[1]));
    // (the arrow where the handles say it is: red pixels may be its ring's too)
    const ax = await read("JSON.stringify(window.__marcam.handles.screenOf('translate', 'X'))").then((t) => (t ? JSON.parse(t) : null));
    const from = ax || near[Math.min(near.length - 1, 6)] || red;
    d[0] = from[0] - c[0];
    d[1] = from[1] - c[1];
    l = Math.hypot(...d) || 1;
    const shownMid = await drag(from, [from[0] + (60 * d[0]) / l, from[1] + (60 * d[1]) / l]);
    await sleep(2500);
    img = await shot("part_dragged");
    const after = (await partDrawn())?.cx;
    check("a handle dragged: its value shown while dragging, the part moved on screen", /[XYZ] [+-][\d.]+ /.test(shownMid) && before != null && after != null && Math.abs(after - before) > 3, `shown "${shownMid}"; part x ${before?.toFixed(0)} -> ${after?.toFixed(0)}`);
  }
  await clean("the part dragged");
  // planned again with nothing pressed: the status moves on by itself
  const status = await read("document.getElementById('status').textContent");
  check("planned again by itself (no Generate pressed)", !/Generate/.test(status), status);
  // an inch file: the Part's button makes it 25.4 times bigger (the stock fitted round it),
  // Ctrl+Z takes it back
  const stockLine = () => read("document.querySelector('#tree .tree-setup.active ~ * [data-act=stock], #tree [data-act=stock]')?.textContent || ''");
  const firstNum = (t) => +(/([\d.]+)\s*x/.exec(t)?.[1] ?? NaN);
  const s0 = await stockLine();
  await click("#ptInch");
  await sleep(2500);
  const s1 = await stockLine();
  await key("z", 2);
  await sleep(2000);
  const s2 = await stockLine();
  check("an inch file: the Part's button makes it 25.4 times bigger, the stock fitted round it; Ctrl+Z takes it back", firstNum(s1) > 500 && firstNum(s2) === firstNum(s0), `${s0} | ${s1} | ${s2}`);
  await clean("the part in inches");
  // ---------------------------------------------------------------- placement that sticks
  // (Mar: "they just snap back"; "typing ... doesn't work either") every placement judged
  // after release and after the plan has settled, on the screen: in setup 1, in setup 2
  // continuing from setup 1 (the carried piece moves), in setup 2 independent
  const settled = async () => {
    await waitFor(() => read("document.body.dataset.state !== 'busy'"), "the app at rest", 120000).catch(() => {});
    await sleep(2500);
    // (a slow machine: what was asked for begun only after it looked at rest, a load's plan; at rest is
    // at rest still after that)
    for (let i = 0; i < 5 && (await read("document.body.dataset.state === 'busy'")); i++) {
      await waitFor(() => read("document.body.dataset.state !== 'busy'"), "the app at rest", 120000).catch(() => {});
      await sleep(2500);
    }
  };
  /** A project just opened from a file: its first plan landed before the tree is clicked (the
   *  tree's operations grow as their times come in, so a click aimed before that took what moved
   *  under it: "flip register" on the PC's full run, "feed guard" on GitHub's). */
  const opened = () => settled();
  const partBox = (img, [x0, y0, w, h]) => {
    let lo = [Infinity, Infinity], hi = [-Infinity, -Infinity], sx = 0, n = 0;
    for (let y = y0; y < y0 + h; y += 2)
      for (let x = x0; x < x0 + w; x += 2) {
        const [rr, g, b] = img.at(x, y);
        if (rr > 120 && Math.abs(rr - g) < 12 && Math.abs(g - b) < 14 && rr < 245) {
          lo = [Math.min(lo[0], x), Math.min(lo[1], y)];
          hi = [Math.max(hi[0], x), Math.max(hi[1], y)];
          sx += x;
          n++;
        }
      }
    return n ? { cx: sx / n, w: hi[0] - lo[0], h: hi[1] - lo[1], n } : null;
  };
  /** Type `text` into field `css` (its old text replaced) and Tab out. */
  const typeInto = async (css, text) => {
    await click(css);
    await key("a", 2);
    for (const ch of text) await type(ch);
    await S("Input.dispatchKeyEvent", { type: "keyDown", key: "Tab", code: "Tab", windowsVirtualKeyCode: 9 });
    await S("Input.dispatchKeyEvent", { type: "keyUp", key: "Tab", code: "Tab", windowsVirtualKeyCode: 9 });
  };
  const openMore = async (pane) => {
    const open = await read(`!!document.querySelector('#${pane} details.op-more[open]')`);
    if (!open) await click(`#${pane} details.op-more > summary`);
    await sleep(300);
  };
  /** The red arrow dragged 60 px outward; then where the part is, settled. */
  const dragArrow = async () => {
    const img0 = await shot("before_drag");
    const hc0 = handleColours(img0, r);
    if (!hc0.pts.red.length) return { moved: false, why: "no red handle" };
    const mid = (ps) => ps.reduce((a, p) => [a[0] + p[0] / ps.length, a[1] + p[1] / ps.length], [0, 0]);
    const c = mid([...hc0.pts.green, ...hc0.pts.blue]);
    const near = hc0.pts.red.filter((p) => Math.hypot(p[0] - c[0], p[1] - c[1]) > 12).sort((a, b) => Math.hypot(a[0] - c[0], a[1] - c[1]) - Math.hypot(b[0] - c[0], b[1] - c[1]));
    const ax = await read("JSON.stringify(window.__marcam.handles.screenOf('translate', 'X'))").then((t) => (t ? JSON.parse(t) : null));
    const from = ax || near[Math.min(near.length - 1, 6)];
    const d = [from[0] - c[0], from[1] - c[1]];
    const l = Math.hypot(...d) || 1;
    const b0 = await partDrawn();
    await drag(from, [from[0] + (60 * d[0]) / l, from[1] + (60 * d[1]) / l]);
    await settled();
    await shot("after_drag_settled");
    const b1 = await partDrawn();
    return { moved: !!(b0 && b1 && Math.abs(b1.cx - b0.cx) > 3), why: `part x ${b0?.cx.toFixed(0)} -> ${b1?.cx.toFixed(0)}` };
  };
  /** A typed value: it stays in its field after the plan settles, and the part moves. */
  const typed = async (pane, css, text) => {
    await openMore(pane);
    await shot("before_typed");
    const b0 = await partDrawn();
    await typeInto(css, text);
    await settled();
    await openMore(pane);
    const shown = await read(`document.querySelector('${css}')?.value`);
    await shot("after_typed");
    const b1 = await partDrawn();
    return { ok: shown === text && !!(b0 && b1 && (Math.abs(b1.cx - b0.cx) > 3 || Math.abs(b1.w - b0.w) > 3 || Math.abs(b1.h - b0.h) > 3)), why: `shown ${shown}; part ${JSON.stringify(b0 && [b0.cx.toFixed(0), b0.w, b0.h])} -> ${JSON.stringify(b1 && [b1.cx.toFixed(0), b1.w, b1.h])}` };
  };
  // setup 1: the part's position and angle typed (the handle drag above, settled, below)
  await click("#tree [data-act=part]");
  await settled();
  let res = await dragArrow();
  check("setup 1: the part dragged stays moved after release and the plan settling", res.moved, res.why);
  res = await typed("partPane", "#ptTX", "7");
  check("setup 1: a position typed (X 7) stays and moves the part", res.ok, res.why);
  res = await typed("partPane", "#ptRZ", "90");
  check("setup 1: an angle typed (Z 90) stays and turns the part", res.ok, res.why);
  await clean("setup 1 placed");
  // (the fast gate too: the Part pane's turn buttons did nothing for a day, the setups' reorder function took the name of the one that turns the part, and only the full run saw it)
  {
    const sizeNow = () => read(`(async () => { const M = window.__marcam; const d = JSON.parse(document.getElementById('job').value); const [lo, hi] = (await M.engine('meshTriangles', d, { setup: M.state.tree.setup }, M.state.mesh)).result.bounds; return [0, 1].map((i) => hi[i] - lo[i]); })()`);
    await click("#tree .tree-setup.active [data-act=part]");
    await settled();
    const w0 = await sizeNow();
    await click(".part-presets button", "^Z \\+90°$");
    await settled();
    const w1 = await sizeNow();
    check("the part pane's Z +90° turns the part (its X and Y sizes swap)", Math.abs(w1[0] - w0[1]) < 0.05 && Math.abs(w1[1] - w0[0]) < 0.05 && Math.abs(w0[0] - w0[1]) > 0.05, `${w0.map((v) => v.toFixed(2))} -> ${w1.map((v) => v.toFixed(2))}`);
    await read("document.activeElement?.blur?.(); true");
    await key("z", 2);
    await settled();
    const w2 = await sizeNow();
    check("the part pane's Z +90° turn: Ctrl+Z takes the turn back", Math.abs(w2[0] - w0[0]) < 0.05 && Math.abs(w2[1] - w0[1]) < 0.05, `${w2.map((v) => v.toFixed(2))} vs ${w0.map((v) => v.toFixed(2))}`);
  }
  if (!FAST) {
  // ---------------------------------------------------------------- the part's presets (vise)
  // (Mar: preset buttons) the knob in the vise: Center XY puts its middle at the block's, Top
  // flush its top at the block's top, Z +90° turns it (its outline on the screen turns); each
  // one edit. In setup 1, then in setup 2 independent (its own block), then continuing (the
  // piece itself is the block: turns only)
  const placed3 = () => read(`(async () => { const M = window.__marcam; const d = JSON.parse(document.getElementById('job').value); const id = M.state.tree.setup; const [lo, hi] = (await M.engine('meshTriangles', d, { setup: id }, M.state.mesh)).result.bounds; const sb = (await M.engine('setupFrame', d, { setup: id })).result.stock_box; return { mid: [0, 1, 2].map((i) => (lo[i] + hi[i]) / 2), top: hi[2], size: [0, 1, 2].map((i) => hi[i] - lo[i]), sb }; })()`);
  const presets3 = async (where_, positions) => {
    await click("#tree .tree-setup.active [data-act=part]");
    await settled();
    if (positions) {
      await click(".part-presets button", "^Center XY$");
      await settled();
      let p = await placed3();
      const cx = (p.sb.min[0] + p.sb.max[0]) / 2, cy = (p.sb.min[1] + p.sb.max[1]) / 2;
      check(`${where_}: Center XY puts the part's middle at the block's`, Math.abs(p.mid[0] - cx) < 0.01 && Math.abs(p.mid[1] - cy) < 0.01, `part ${p.mid.slice(0, 2).map((v) => v.toFixed(3))}, block ${[cx, cy].map((v) => v.toFixed(3))}`);
      await click(".part-presets button", "^Top flush$");
      await settled();
      p = await placed3();
      check(`${where_}: Top flush puts the part's top at the block's top`, Math.abs(p.top - p.sb.max[2]) < 0.01, `${p.top.toFixed(3)} vs ${p.sb.max[2]}`);
    }
    const before = await placed3();
    const vr3 = await viewRect();
    const i0 = await shot("preset_before_turn");
    await click(".part-presets button", "^Z \\+90°$");
    await settled();
    const after = await placed3();
    const i1 = await shot("preset_after_turn");
    let px = 0;
    for (let y = vr3[1]; y < vr3[1] + vr3[3]; y += 2)
      for (let x = vr3[0]; x < vr3[0] + vr3[2]; x += 2) {
        const p = i0.at(x, y), q = i1.at(x, y);
        if (Math.abs(p[0] - q[0]) + Math.abs(p[1] - q[1]) + Math.abs(p[2] - q[2]) > 60) px++;
      }
    const swapped = Math.abs(after.size[0] - before.size[1]) < 0.05 && Math.abs(after.size[1] - before.size[0]) < 0.05;
    check(`${where_}: Z +90° turns the part a quarter (its X and Y sizes swap; the screen changes)`, swapped && px > 150, `${before.size.slice(0, 2).map((v) => v.toFixed(2))} -> ${after.size.slice(0, 2).map((v) => v.toFixed(2))}; ${px} px changed`);
    await read("document.activeElement?.blur?.(); true");
    await key("z", 2);
    await settled();
    const undone = await placed3();
    check(`${where_}: Ctrl+Z takes the turn back (one edit)`, Math.abs(undone.size[0] - before.size[0]) < 0.05 && Math.abs(undone.size[1] - before.size[1]) < 0.05, `${undone.size.slice(0, 2).map((v) => v.toFixed(2))}`);
  };
  if (await read("JSON.parse(document.getElementById('job').value).setups[0].kind === 'vise'")) await presets3("setup 1", true);
  else check("setup 1 is a vise setup (for its presets)", false);
  // ---------------------------------------------------------------- the rotate rings
  // (Mar: "Bambu Studio-style") the part's Z ring dragged with the pointer on its ticks' band:
  // 5° at a time, released at exactly 40.00; then dragged inside the ring: free, an angle no
  // multiple of 5; both stay after the plan settles, and the part turns on the screen
  const ringAt = (ang, rf) => read(`JSON.stringify(window.__marcam.handles.screenOf('rotate', 'Z', ${ang}, ${rf}))`).then((s) => (s ? JSON.parse(s) : null));
  const rotZ = () => read("(() => { const d = JSON.parse(document.getElementById('job').value); const s = d.setups.find((x) => x.id === window.__marcam.state.tree.setup); const m = d.models.find((x) => s.part.includes(x.id) && x.kind === 'mesh'); return m?.rotate?.[2] ?? 0; })()");
  const turnRing = async (a0, a1, rf, name) => {
    const p0 = await ringAt(a0, 1);
    if (!p0) return { ok: false, why: "no Z ring" };
    const before = await shot(`${name}_before`);
    await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: p0[0], y: p0[1] });
    await sleep(60);
    await S("Input.dispatchMouseEvent", { type: "mousePressed", x: p0[0], y: p0[1], button: "left", clickCount: 1 });
    let seen = "";
    for (let i = 1; i <= 16; i++) {
      const q = await ringAt(a0 + ((a1 - a0) * i) / 16, 1 + (rf - 1) * Math.min(1, (2 * i) / 16));
      await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: q[0], y: q[1], button: "left", buttons: 1 });
      await sleep(20);
    }
    seen = await read("(() => { const e = document.getElementById('handleReadout'); return e && !e.classList.contains('hidden') ? e.textContent : ''; })()");
    const q = await ringAt(a1, rf);
    await S("Input.dispatchMouseEvent", { type: "mouseReleased", x: q[0], y: q[1], button: "left", clickCount: 1 });
    await settled();
    const after = await shot(`${name}_after`);
    const vr = await viewRect();
    let px = 0;
    for (let y = vr[1]; y < vr[1] + vr[3]; y += 2)
      for (let x = vr[0]; x < vr[0] + vr[2]; x += 2) {
        const a = before.at(x, y), b = after.at(x, y);
        if (Math.abs(a[0] - b[0]) + Math.abs(a[1] - b[1]) + Math.abs(a[2] - b[2]) > 60) px++;
      }
    return { seen, px };
  };
  {
    await click("#tree .tree-setup.active [data-act=part]");
    await settled();
    // (Mar #30: one kind of handle at a time) the rings: Rotation in the Part's Handles row
    await click('#partPane .handle-modes [data-hmode="turn"]');
    await settled();
    const z0 = await rotZ();
    const band = await turnRing(120, 160, 1.12, "ring_band");
    const z1 = await rotZ();
    check("the Z ring on its band: 5° at a time, released at exactly 40.00 (said while turning); the part turns on the screen", Math.abs(z1 - z0 - 40) < 1e-9 && /Z: 40\.00/.test(band.seen || "") && band.px > 150, `${z0} -> ${z1}; "${band.seen}"; ${band.px} px`);
    const free = await turnRing(120, 157.3, 0.55, "ring_inside");
    const z2 = await rotZ();
    const d = z2 - z1;
    check("inside the ring: free (an angle no multiple of 5), kept after the plan settles", Math.abs(d) > 1 && Math.abs(d / 5 - Math.round(d / 5)) > 0.01 && free.px > 150, `${z1} -> ${z2}; "${free.seen}"; ${free.px} px`);
    // (the arrows again, as before)
    await click('#partPane .handle-modes [data-hmode="move"]');
    await settled();
    await clean("the rings turned");
  }

  // ---------------------------------------------------------------- the cut result carried
  await click("#treeAddSetup");
  await sleep(2500);
  await clean("Add setup");
  img = await shot("setup_added");
  const stockOf = await read("document.getElementById('stType') ? document.getElementById('stType').selectedOptions[0]?.textContent : ''");
  check("a setup added at once, its Stock shown: the cut result of the one before", /Cut result/.test(stockOf), stockOf);
  hc = handleColours(img, r);
  check("the added setup's Stock shown: no handles in the view", !handlesOn(hc) && !(await handlesVisible()), JSON.stringify(hc.n));
  v = await views();
  check("still exactly one 3D view", v.n === 1 && v.top === "CANVAS", JSON.stringify(v));
  // setup 2 continuing from setup 1: the carried piece moved by the handles (under its Part)
  // and typed values
  await click("#tree .tree-setup.active [data-act=part]");
  await settled();
  hc = handleColours(await shot("carried_part_selected"), r);
  check("setup 2 (continuing): its Part selected, the carried piece's handles in the view", handlesOn(hc) && (await handlesVisible()), JSON.stringify(hc.n));
  res = await dragArrow();
  check("setup 2 (continuing): the carried piece dragged stays moved after the plan settles", res.moved, res.why);
  await click("#tree .tree-setup.active [data-act=stock]");
  await settled();
  res = await typed("stockPane", "#stOffX", "5");
  check("setup 2 (continuing): its offset typed (X 5) stays and moves the piece", res.ok, res.why);
  await clean("setup 2 continuing placed");
  // setup 2 independent: its own stock and part, placed as in setup 1
  await click("#tree .tree-setup.active [data-act=setup]");
  await settled();
  const src = await where("#stSource");
  check("setup 2: where it starts is a choice in its details (continuing / independent)", !!src);
  {
    // (an older build without the choice: its own stock picked in the Stock pane, as before)
    if (src) await read("(() => { const s = document.getElementById('stSource'); s.value = 'own'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    else {
      await click("#tree .tree-setup.active [data-act=stock]");
      await settled();
      await read("(() => { const t = document.getElementById('stType'); t.value = 'block'; t.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    }
    await settled();
    const own = await read("document.getElementById('stType')?.selectedOptions[0]?.textContent || ''");
    check("setup 2 independent: its own stock (not the cut result)", !!own && !/Cut result/.test(own), own);
    await click("#tree .tree-setup.active [data-act=part]");
    await settled();
    res = await dragArrow();
    check("setup 2 (independent): the part dragged stays moved after the plan settles", res.moved, res.why);
    res = await typed("partPane", "#ptTX", "4");
    check("setup 2 (independent): a position typed (X 4) stays and moves the part", res.ok, res.why);
    // back to continuing, by Undo (each change one step)
    // (out of the field first: Ctrl+Z in a field undoes its text; the app's edits undone one
    // at a time until the setup continues again, three of them: placed, dragged, independent)
    await read("document.activeElement?.blur?.(); true");
    for (let i = 0; i < 3; i++) {
      await key("z", 2);
      await sleep(900);
    }
    await settled();
    await click("#tree .tree-setup.active [data-act=setup]");
    await settled();
    const back = await read("document.getElementById('stSource')?.value");
    check("Undo takes setup 2 back to continuing from setup 1", back === "carry", back);
  }
  await clean("setup 2 independent placed");
  // the presets in setup 2: continuing (turns only: the piece is the block), then independent
  await presets3("setup 2 (continuing)", false);
  await click("#tree .tree-setup.active [data-act=setup]");
  await settled();
  await read("(() => { const s = document.getElementById('stSource'); s.value = 'own'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
  await settled();
  await presets3("setup 2 (independent)", true);

  }
  // ---------------------------------------------------------------- a new program's name
  // (Mar, 2026-12-08: programs and Save G-code named as NC exports are, "1-T1-Facing") a setup
  // added and a facing in it: its new program is named by its place among the project's
  // programs, its tool and the operation; the tree's file line says it (Save G-code writes
  // <name>.nc)
  {
    const before = await read("JSON.parse(document.getElementById('job').value).setups.flatMap((s) => s.outputs || []).length");
    const setups = await read("JSON.parse(document.getElementById('job').value).setups.length");
    await click("#treeAddSetup");
    await settled();
    await read("(() => { const s = document.getElementById('treeAddType'); s.value = 'face'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#treeAdd");
    await waitFor(() => read(`(() => { try { const d = JSON.parse(document.getElementById('job').value); return d.setups[${setups}]?.operations.length === 1 && document.body.dataset.state !== 'busy'; } catch { return false; } })()`), "the new setup's facing", 120000).catch(() => {});
    await settled();
    const pn = await read(`(() => { const d = JSON.parse(document.getElementById('job').value); const s = d.setups[${setups}]; const op = s?.operations[0]; return { name: s?.outputs?.[0]?.name || '', tool: op?.tool, line: [...document.querySelectorAll('#tree .tree-out .tree-outname')].map((e) => e.textContent.trim()).join(' | ') }; })()`);
    check("a new program is named by its place, its tool and its operation (as 2-T1-Facing)", pn.name === `${before + 1}-T${pn.tool}-Facing` && pn.line.includes(`${pn.name}.nc`), JSON.stringify({ before, ...pn }));
  }
  // ---------------------------------------------------------------- an operation edited live
  // (Mar: "don't want the apply button ... as you change the toolpaths should be updating")
  // the plate example's pocket: its step down typed digit by digit, nothing clicked after;
  // the toolpath on the screen changes, the field keeps what was typed, Ctrl+Z brings it back
  await read("window.confirm = () => true; true");
  await read("(() => { const s = document.getElementById('example'); s.value = 'plate'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
  await click("#loadExample");
  await waitFor(() => read("(() => { try { return JSON.parse(document.getElementById('job').value).setups[0].operations.some((o) => o.id === 'op2') && document.body.dataset.state !== 'busy'; } catch { return false; } })()"), "the plate example", 180000);
  await settled();
  await click("#tree .tree-op[data-op=op2] .tree-label");
  await settled();
  {
    // the handles: none with an operation selected or the simulated stock shown; the Part
    // selected, there; away from it, gone again
    const vr = await viewRect();
    const hcNow = async (name) => handleColours(await shot(name), vr);
    let h = await hcNow("gizmo_op");
    check("an operation selected: no part handles in the view", !handlesOn(h) && !(await handlesVisible()), JSON.stringify(h.n));
    const simBtn = "[...document.querySelectorAll('.view-toggles button')].find((b) => /Simulated stock/.test(b.title))";
    const simOn = () => read(`${simBtn}?.getAttribute('aria-pressed') === 'true'`);
    if (!(await simOn())) await read(`(${simBtn})?.click(); true`);
    await settled();
    await sleep(1500);
    h = await hcNow("gizmo_sim");
    check("the simulated stock shown: no part handles in the view", (await simOn()) && !handlesOn(h) && !(await handlesVisible()), JSON.stringify(h.n));
    await click("#tree .tree-setup.active [data-act=part]");
    await settled();
    await sleep(800);
    h = await hcNow("gizmo_part");
    check("the Part selected (part modification): its handles in the view", handlesOn(h) && (await handlesVisible()), JSON.stringify(h.n));
    await click("#tree .tree-op[data-op=op2] .tree-label");
    await settled();
    await sleep(800);
    h = await hcNow("gizmo_left");
    check("back to the operation: the handles gone again", !handlesOn(h) && !(await handlesVisible()), JSON.stringify(h.n));
    if (await simOn()) await read(`(${simBtn})?.click(); true`);
    await settled();
  }
  const sdCss = "#opForm [name=step_down]";
  check("the pocket's form: no Apply or Cancel button anywhere", !!(await where(sdCss)) && !(await where("button", "^(Apply|Cancel)$")));
  const diff = (a, b, [x0, y0, w, h]) => {
    let n = 0;
    for (let y = y0; y < y0 + h; y += 2)
      for (let x = x0; x < x0 + w; x += 2) {
        const p = a.at(x, y), q = b.at(x, y);
        if (Math.abs(p[0] - q[0]) + Math.abs(p[1] - q[1]) + Math.abs(p[2] - q[2]) > 60) n++;
      }
    return n;
  };
  const lr = await viewRect();
  // (the background simulation done first, each time: its stock coming in between two shots
  // was counted as the toolpath's change, on CI's slower software GL)
  const quiet = () => waitFor(() => read("!window.__marcam.simLock?.busy && (document.getElementById('simRing')?.classList.contains('hidden') ?? true)"), "the background simulation", 120000 * Number(process.env.MARCAM_PERF_SLACK || 1)).catch(() => {});
  await quiet();
  const v0 = await shot("pocket_before");
  const sd0 = await read(`document.querySelector('${sdCss}')?.value`);
  await click(sdCss);
  await key("a", 2);
  for (const ch of "2.5") {
    await type(ch);
    await sleep(120);
  }
  await settled();
  await quiet();
  const shownSd = await read(`document.querySelector('${sdCss}')?.value`);
  const focused = await read(`document.activeElement === document.querySelector('${sdCss}')`);
  const v1 = await shot("pocket_step_down_typed");
  const d1 = diff(v0, v1, lr);
  const saved = await read("JSON.parse(document.getElementById('job').value).setups[0].operations.find((o) => o.id === 'op2').step_down");
  check("a step down typed (2.5), nothing clicked: the toolpath on the screen changes", d1 > 150 && saved === 2.5, `pixels changed ${d1}; saved ${saved}`);
  check("the field keeps 2.5 and the focus after the plan settles", shownSd === "2.5" && focused, `shown ${shownSd}; focused ${focused}`);
  await clean("an operation edited live");
  await read("document.activeElement?.blur?.(); true");
  await key("z", 2);
  await settled();
  await quiet();
  const v2 = await shot("pocket_undone");
  const d2 = diff(v0, v2, lr);
  const back = await read(`document.querySelector('${sdCss}')?.value`);
  check("Ctrl+Z: the old toolpath back on the screen (one step for the typing)", back === sd0 && d2 < d1 / 3, `field ${back} (was ${sd0}); pixels off the old ${d2} (edit ${d1})`);
  {
    // (Mar: "changing a parameter in a later operation seems to force a regeneration of all
    // the toolpaths. Only the current toolpath and later toolpaths should get regenerated")
    // the plate's last operation (the dome, planned last) edited: while it is planned, the
    // operations before it keep their planned mark (never "being planned"); it is planned
    await settled();
    await quiet();
    await click("#tree .tree-op[data-op=op5] .tree-label");
    await settled();
    const states = () => read("JSON.stringify(Object.fromEntries([...document.querySelectorAll('#tree .op-state')].map((e) => [e.dataset.stateFor, e.dataset.state])))").then(JSON.parse);
    const s0 = await states();
    await click("#opForm [name=stepover]");
    await key("a", 2);
    for (const ch of "0.35") await type(ch);
    const seen = {};
    const t0 = Date.now();
    while (Date.now() - t0 < 15000) {
      const s = await states();
      for (const [k, v] of Object.entries(s)) (seen[k] ||= new Set()).add(v);
      if (seen.op5?.has("planning") && s.op5 === "planned") break;
      await sleep(80);
    }
    await settled();
    const earlier = ["op1", "op2", "op3", "op6", "op4"];
    const saved = await read("JSON.parse(document.getElementById('job').value).setups[0].operations.find((o) => o.id === 'op5').stepover");
    const seenOut = Object.fromEntries(Object.entries(seen).map(([k, v]) => [k, [...v]]));
    check("the plate's last operation edited (the dome's stepover): it is planned again; the five before it stay planned, never shown as being planned",
      saved === 0.35 && earlier.every((id) => s0[id] === "planned" && !seen[id]?.has("planning")) && (await states()).op5 === "planned",
      JSON.stringify({ saved, s0, seen: seenOut }));
    await read("document.activeElement?.blur?.(); true");
    await key("z", 2);
    await settled();
  }
  // ---------------------------------------------------------------- the playback's controls
  // (Mar: "the play stop and rewind controls are gone") after a plan lands: the small play
  // button opens the controls; Play, Step, the end, the speed and the playhead on the screen
  // (nothing over them); Play moves the playhead, Pause stops it, the playhead dragged to its
  // start rewinds. Again after the playback was cancelled from the ring in the view's corner
  // (that left both the controls and the play button gone). In setup 1 and in setup 2.
  const playhead = () => read("+document.getElementById('simScrub').value");
  const controls = async (where_) => {
    await settled();
    // (the controls' state before ▶, just after, a second later: for CI's log)
    let trail = [];
    // (the playback's controls, or the small play button that opens them)
    if (!(await where("#simPlay"))) {
      const p = await where("#vtPlay");
      check(`${where_}: the play button is on the screen when the controls are folded`, !!p);
      if (!p) return;
      // (a person presses it once it is enabled: pressed while disabled it does nothing, and
      // on CI's software GL the setup's playback can still be opening)
      await waitFor(() => read("!document.getElementById('vtPlay').disabled"), "the play button enabled", 60000 * Number(process.env.MARCAM_PERF_SLACK || 1)).catch(() => {});
      const st = "(() => { const m = window.__marcam.state.machining; return (m.expanded ? 'E' : 'e') + (m.open ? 'O' : 'o') + (m.session ? 'S' : 's') + (document.getElementById('vtPlay').disabled ? 'd' : '') + '/' + (document.body.dataset.playback || '-'); })()";
      trail = [await read(st)];
      const at = await click("#vtPlay");
      // (what is under the point pressed, and how many play buttons the page has)
      trail.push(await read(`(() => { const e = document.elementFromPoint(${at[0]}, ${at[1]}); return 'hit:' + (e ? (e.id || e.tagName + '.' + e.className) + (e.closest('#vtPlay') ? '(in vtPlay)' : '') : 'none') + ' n:' + document.querySelectorAll('#vtPlay').length; })()`));
      trail.push(await read(st));
      await sleep(1000);
      trail.push(await read(st));
      // (a setup continuing from another: its stock worked out first, from the setup before,
      // planned and simulated; slow on CI's software GL, hence its slack)
      await waitFor(() => where("#simPlay"), "the playback's controls", 60000 * Number(process.env.MARCAM_PERF_SLACK || 1)).catch(() => {});
      await sleep(500);
      // (the play button starts it: paused, to be judged below)
      if (/Pause/.test(await read("document.getElementById('simPlay').textContent"))) await click("#simPlay");
    }
    const seen = {};
    for (const id of ["simPlay", "simStep", "simEnd", "simSpeed", "simScrub"]) seen[id] = !!(await where(`#${id}`));
    // (not there: what the playback was doing, for CI's log, where its screenshots are not)
    const why = Object.values(seen).every(Boolean) ? "" : ` trail ${trail.join(" ")} ${JSON.stringify(await read("(() => { const m = window.__marcam.state.machining; return { open: m.open, expanded: m.expanded, stock: m.stock, busy: m.busy, session: !!m.session, controls: document.getElementById('simControls').className, playback: document.body.dataset.playback, lock: window.__marcam.simLock?.busy, status: document.getElementById('status').textContent.slice(0, 120), error: document.getElementById('error').textContent.slice(0, 160) }; })()"))}`;
    if (why) await shot(`controls_missing_${where_.replace(/\W+/g, "_")}`);
    check(`${where_}: Play, Step, the end, the speed and the playhead on the screen`, Object.values(seen).every(Boolean), JSON.stringify(seen) + why);
    if (!seen.simPlay || !seen.simScrub) return;
    const p0 = await playhead();
    await click("#simPlay");
    await sleep(1500);
    // (on CI's Windows software GL the first frames of a continuing setup's playback came after
    // the 1.5 s: it moved, 4 to 6, only by the time Pause was clicked) moving, waited for
    await waitFor(async () => (await playhead()) > p0, "the playhead moving", 30000 * Number(process.env.MARCAM_PERF_SLACK || 1)).catch(() => {});
    const p1 = await playhead();
    await click("#simPlay");
    await sleep(300);
    const p2 = await playhead();
    await sleep(1000);
    const p3 = await playhead();
    check(`${where_}: Play moves the playhead, Pause stops it`, p1 > p0 && p3 === p2, `${p0} -> ${p1} (playing), ${p2} -> ${p3} (paused)`);
    // rewound: the playhead dragged to its start
    const sr = await read("(() => { const r = document.getElementById('simScrub').getBoundingClientRect(); return [r.left, r.top + r.height / 2, r.width]; })()");
    const knob = [sr[0] + 6 + ((sr[2] - 12) * p3) / Math.max(1, await read("+document.getElementById('simScrub').max")), sr[1]];
    await drag(knob, [sr[0] - 20, sr[1]]);
    await sleep(2500);
    const p4 = await playhead();
    check(`${where_}: the playhead dragged to its start rewinds to 0`, p4 === 0, `${p3} -> ${p4}`);
  };
  await controls("setup 1 (the plate)");
  if (!FAST) {
  // cancelled from the ring while the stock is simulated along: the controls (or the play
  // button) still there
  // (Mar's impeller, a local fixture never committed: its playback open, a finer grid, an
  // edit: the playback lost on the way left both the controls and the play button gone.
  // Skipped where the file is not, as in CI.)
  const imp = join(process.env.MARCAM_FIXTURES_LOCAL || join(root, "..", "fixtures-local"), "53_1.marcam");
  if (existsSync(imp)) {
    const doc = await S("DOM.getDocument");
    const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
    await S("DOM.setFileInputFiles", { files: [imp], nodeId });
    await waitFor(() => read("document.title.includes('53_1') && document.body.dataset.state !== 'busy'"), "the impeller project", 180000).catch(() => {});
    await settled();
    if (await where("#vtPlay")) await click("#vtPlay");
    await sleep(3000);
    await read("(() => { const s = document.getElementById('simRes'); s.value = 'ultra'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#tree .tree-op [data-act=enable]");
    await sleep(8000);
    await settled();
    const left = !!((await where("#simPlay")) || (await where("#vtPlay")));
    check("the impeller (local): a playback lost after a finer grid and an edit leaves its controls or the play button", left);
    await read("(() => { const s = document.getElementById('simRes'); s.value = 'normal'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await read("window.confirm = () => true; (() => { const s = document.getElementById('example'); s.value = 'plate'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#loadExample");
    await settled();
  } else console.log("      (the impeller check skipped: no local fixture)");
  // (the simulation answered late, ?testSimDelayMs, a test's knob for timing only: its
  // ring up long enough to cancel it, or to open the project again over it)
  {
    const slow = url + (url.includes("?") ? "&" : "?") + "testSimDelayMs=2500";
    await S("Page.navigate", { url: slow });
    await waitFor(() => read("!!document.getElementById('loadExample') && !!window.__marcam?.project"), "the page (slow simulation)", 60000);
    await read("window.confirm = () => true; (() => { const s = document.getElementById('example'); s.value = 'plate'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#loadExample");
    await settled();
    // the playback open (late), then the stock simulated along again (off, on): late too, its
    // ring up while the playback is open
    // (the play button does nothing until the playback is made: pressed again until it opens)
    const openPlayback = async () => {
      for (let i = 0; i < 30 && !(await where("#simPlay")); i++) {
        if (await read("!document.getElementById('vtPlay').disabled")) await click("#vtPlay").catch(() => {});
        await sleep(3000);
      }
      return where("#simPlay");
    };
    const resimulate = async () => {
      const on = (await read("document.querySelector('button[data-v=stock]')?.dataset.state")) === "on";
      if (on) await click("button[data-v=stock]");
      await sleep(300);
      await click("button[data-v=stock]");
      return waitFor(() => where("#simRing"), "the simulation's ring", 20000).catch(() => null);
    };
    const left = async () => !!((await where("#simPlay")) || (await where("#vtPlay")));
    const opened = !!(await openPlayback());
    if (!opened) await shot("slow_playback_not_open");
    check("the playback opens (its simulation answered late)", opened, opened ? "" : await read("JSON.stringify({ctl: !document.getElementById('simControls').classList.contains('hidden'), m: document.body.dataset.machining, p: document.body.dataset.playback, st: document.getElementById('status').textContent.slice(0, 90), title: document.title, url: location.search})"));
    let ring = await resimulate();
    check("cancel: the simulation's ring shows while the playback is open", !!ring);
    if (ring) {
      await click("#simRing");
      await sleep(1500);
      check("a playback cancelled from the ring: its controls or the play button on the screen", await left());
    }
    await openPlayback();
    ring = await resimulate();
    check("superseded: the simulation's ring shows while the playback is open", !!ring);
    if (ring) {
      await click("#loadExample");
      await settled();
      await sleep(1000);
      check("a playback superseded (the project opened again meanwhile): its controls or the play button on the screen", await left());
    }
    await S("Page.navigate", { url });
    await waitFor(() => read("!!document.getElementById('loadExample') && !!window.__marcam?.project"), "the page", 60000);
    await read("window.confirm = () => true; (() => { const s = document.getElementById('example'); s.value = 'plate'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#loadExample");
    await settled();
  }
  await controls("setup 1 after a lost playback");
  // setup 2, continuing: a facing on it, planned; its playback
  await click("#treeAddSetup");
  await settled();
  await read("(() => { const s = document.getElementById('treeAddType'); s.value = 'face'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
  await click("#treeAdd");
  await waitFor(() => read("(() => { try { const d = JSON.parse(document.getElementById('job').value); return d.setups[1]?.operations.length === 1 && document.body.dataset.state !== 'busy'; } catch { return false; } })()"), "setup 2's facing", 120000).catch(() => {});
  // (2026-12-15, the PC's full runs, 3 in a row under load: its default 0.5 mm on the piece carried
  // from setup 1, already faced 0.5 mm there, met only what stands above that, a sliver;
  // a facing skips what is already cut, and it planned no moves at all, nothing to
  // play) 2 mm off the carried piece: a facing with work for certain
  if (await where("#opForm [name=depth]")) {
    await read("document.querySelector('#opForm [name=depth]').scrollIntoView({ block: 'center' }), true");
    await typeInto("#opForm [name=depth]", "2");
    await waitFor(() => read("(() => { try { const d = JSON.parse(document.getElementById('job').value); return d.setups[1]?.operations[0]?.depth === 2 && document.body.dataset.state !== 'busy'; } catch { return false; } })()"), "setup 2's facing 2 mm deep", 120000).catch(() => {});
  }
  await settled();
  await controls("setup 2 (continuing)");
  // (Windows CI: the example list gone here, the page itself gone or another: what it was,
  // for the log)
  if (!(await waitFor(() => read("!!document.getElementById('example')"), "the example list", 30000).then(() => true, () => false)))
    console.log(`  the page after setup 2: ${JSON.stringify(await read("({ url: location.href, ready: document.readyState, title: document.title, body: (document.body?.innerText || '').slice(0, 300) })").catch((e) => String(e)))}`);
  // ---------------------------------------------------------------- Replace model
  // (Mar: "the replace model button doesn't seem to work": the knurled knob example, its
  // Part's Replace model..., another file) the part on the screen changes, the Part line
  // names the new file, no error; Ctrl+Z brings the knob back
  await read("(() => { const s = document.getElementById('example'); s.value = 'knob'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
  await click("#loadExample");
  await settled();
  await click("#tree [data-act=part]");
  await settled();
  const vr = await viewRect();
  await shot("replace_before");
  // (where its meshes are drawn: grey pixels, on software GL, were the stock and the panes too)
  const r0 = await partDrawn();
  const line0 = await read("document.querySelector('#tree .tree-setup.active [data-act=part]')?.textContent || ''");
  check("the knob's Part pane has Replace model...", !!(await where("#ptReplace")));
  {
    const doc = await S("DOM.getDocument");
    const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#replaceModelFile" });
    await S("DOM.setFileInputFiles", { files: [join(root, "examples", "plate", "dome.stl")], nodeId });
  }
  await settled();
  await shot("replace_after");
  const r1 = await partDrawn();
  const line1 = await read("document.querySelector('#tree .tree-setup.active [data-act=part]')?.textContent || ''");
  const err1 = await read("document.getElementById('error').classList.contains('hidden') ? '' : document.getElementById('error').textContent");
  check("Replace model on the knob (a revolved profile): the Part line names the new file, the turning and the chamfer that do not fit it said to be removed, no other error", /dome/.test(line1) && /^Setup changed: removed \(they do not fit this setup\): op1 \(rotary_turning: [^)]*\), op3 \(flank_chamfer: [^)]*\)$/.test(err1), `${line0.trim()} -> ${line1.trim()}; ${err1}`);
  check("the part on the screen is the new one", !!(r0 && r1 && (Math.abs(r1.w - r0.w) > 6 || Math.abs(r1.h - r0.h) > 6 || Math.abs(r1.cx - r0.cx) > 6)), `${JSON.stringify(r0 && [r0.cx.toFixed(0), r0.w, r0.h])} -> ${JSON.stringify(r1 && [r1.cx.toFixed(0), r1.w, r1.h])}`);
  await read("document.activeElement?.blur?.(); true");
  await key("z", 2);
  await settled();
  const line2 = await read("document.querySelector('#tree .tree-setup.active [data-act=part]')?.textContent || ''");
  check("Ctrl+Z: the knob's own part back", !/dome/.test(line2), line2.trim());
  // ---------------------------------------------------------------- the 4th axis: across it
  // (Mar: "handles to translate ... in the radial directions too"; "a way in 4th to center up
  // a part") the knob's mesh on the rotary axis: its blue (Z) arrow dragged, the part off the
  // axis on the screen and in its fields; Center on axis brings it back; Flush to front puts
  // its front at X0
  await read("(() => { const s = document.getElementById('example'); s.value = 'knob_finish'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
  await click("#loadExample");
  await settled();
  await click("#tree .tree-setup.active [data-act=part]");
  await settled();
  await openMore("partPane");
  const tOf = () => read("['ptTX', 'ptTY', 'ptTZ'].map((id) => +document.getElementById(id)?.value)");
  const t0 = await tOf();
  const rv = await viewRect();
  const imgR = await shot("radial_before");
  const hcR = handleColours(imgR, rv);
  check("on the 4th axis: the part's arrows across the axis (green, blue) too", hcR.n.green > 40 && hcR.n.blue > 40, JSON.stringify(hcR.n));
  if (hcR.pts.blue.length) {
    const mid = (ps) => ps.reduce((a, p) => [a[0] + p[0] / ps.length, a[1] + p[1] / ps.length], [0, 0]);
    const c = mid([...hcR.pts.red, ...hcR.pts.green]);
    const far = hcR.pts.blue.filter((p) => Math.hypot(p[0] - c[0], p[1] - c[1]) > 14).sort((a, b) => Math.hypot(a[0] - c[0], a[1] - c[1]) - Math.hypot(b[0] - c[0], b[1] - c[1]));
    const from = far[Math.min(far.length - 1, 6)];
    const b0 = await partDrawn();
    await drag(from, [from[0], from[1] - 50]);
    await settled();
    await openMore("partPane");
    const t1 = await tOf();
    await shot("radial_dragged");
    const b1 = await partDrawn();
    check("the blue arrow dragged: the part off the axis on the screen and in its Z field", Math.abs(t1[2] - t0[2]) > 0.5 && !!(b0 && b1 && Math.hypot(b1.cx - b0.cx, b1.cy - b0.cy) > 20), `Z ${t0[2]} -> ${t1[2]}; part centre ${JSON.stringify(b0 && [Math.round(b0.cx), Math.round(b0.cy)])} -> ${JSON.stringify(b1 && [Math.round(b1.cx), Math.round(b1.cy)])}`);
  }
  check("on the 4th axis: Center on axis, Center along stock, Flush to front and back in the Part", !!(await where(".part-presets button", "^Center on axis$")) && !!(await where(".part-presets button", "^Flush to front$")));
  await click(".part-presets button", "^Center on axis$");
  await settled();
  await openMore("partPane");
  const t2 = await tOf();
  check("Center on axis: back on the axis (its Y and Z as they were)", Math.abs(t2[1] - t0[1]) < 0.01 && Math.abs(t2[2] - t0[2]) < 0.01, `${JSON.stringify(t0)} -> ${JSON.stringify(t2)}`);
  await click(".part-presets button", "^Flush to front$");
  await settled();
  await clean("4th axis placed");
  await openMore("partPane");
  const t4 = await tOf();
  // (halfway along the bar: the knob's front then stands in the bar, which a 12 mm flute
  // cannot cut down to the axis: the engine says so, rightly; not judged here)
  await click(".part-presets button", "^Center along stock$");
  await settled();
  await openMore("partPane");
  const t3 = await tOf();
  check("Flush to front puts its front at X0 (as it came); Center along stock moves it along X", Math.abs(t4[0] - t0[0]) < 0.3 && Math.abs(t3[0] - t4[0]) > 1, `X ${t0[0]} -> ${t4[0]} -> ${t3[0]}`);
  // (back flush to the front: halfway along, its roughing runs down to the axis, long)
  await click(".part-presets button", "^Flush to front$");
  await settled();
  // ---------------------------------------------------------------- vise, then the 4th axis
  // (Mar: "carry over the cut stock from a vise setup to a 4th axis isn't really working")
  // a square bar stood in the vise (its top a Ø25 step and a Ø15 boss), sized 30 x 30 by
  // typing; then on the 4th axis continuing, turned 90° about Y; a knurl added (its V-bit
  // offered from the library): its body on the part as the 4th axis holds it (it was the part
  // where the vise had it, X 2..32 and radii 60..68)
  await click("#menuFile");
  await click("#menuFile button, #menuFile [role=menuitem], #menuFile li, #menuFile a", "^New");
  await settled();
  {
    const doc = await S("DOM.getDocument");
    const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#importStlFile" });
    await S("DOM.setFileInputFiles", { files: [join(root, "tests", "fixtures", "stepped_bar.stl")], nodeId });
  }
  await settled();
  await click("#tree .tree-setup.active [data-act=setup]");
  await settled();
  await click("#treeDetails [data-setkind=vise]");
  await settled();
  check("a setup made a vise is named as one (it was 'Rotary 4th axis')", /vise/i.test(await read("JSON.parse(document.getElementById('job').value).setups[0].name")));
  await click("#tree .tree-setup.active [data-act=stock]");
  await settled();
  for (const [id, v] of [["#stX", "30"], ["#stY", "30"], ["#stZ", "62"]]) {
    await click(id);
    await key("a", 2);
    for (const ch of v) await type(ch);
  }
  await S("Input.dispatchKeyEvent", { type: "keyDown", key: "Tab", code: "Tab", windowsVirtualKeyCode: 9 });
  await S("Input.dispatchKeyEvent", { type: "keyUp", key: "Tab", code: "Tab", windowsVirtualKeyCode: 9 });
  await settled();
  const placed = await read("(() => { const d = JSON.parse(document.getElementById('job').value); return { tr: d.models[0].translate, st: d.setups[0].stock }; })()");
  check("the block typed down to 30 x 30: the part still in its middle", Math.abs(placed.tr[0] - (placed.st.min[0] + placed.st.max[0]) / 2) < 0.01 && Math.abs(placed.tr[1] - (placed.st.min[1] + placed.st.max[1]) / 2) < 0.01, JSON.stringify(placed));
  await read("(() => { for (const [id, v] of [['treeAddKind', 'rotary'], ['treeAddFrom', 'carry']]) { const s = document.getElementById(id); if (s) { s.value = v; s.dispatchEvent(new Event('change', { bubbles: true })); } } return true; })()");
  await click("#treeAddSetup");
  await settled();
  await click("#tree .tree-setup.active [data-act=stock]");
  await settled();
  await openMore("stockPane");
  await typeInto("#stRotY", "90");
  // (CI's Windows run: the knurl added before the turn was in the project, its body read off the
  // part as the vise held it, radius 31 and 36 on a 21 mm bar) the turn in the project first
  await waitFor(() => read("(JSON.parse(document.getElementById('job').value).setups[1]?.stock?.rotate || [])[1] === 90"), "the stock turned", 30000).catch(() => {});
  await settled();
  await read("(() => { const s = document.getElementById('treeAddType'); s.value = 'helical_knurl'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
  await click("#treeAdd");
  const lib = await waitFor(() => where("dialog[open] button", "V-bit"), "the library offering a V-bit", 30000).catch(() => null);
  check("a knurl with no V-bit in the setup: the library opens on V-bits (no error below the fold)", !!lib);
  if (lib) {
    await click("dialog[open] button", "V-bit");
    await waitFor(() => read("!!document.querySelector('#opForm [name=body_back]')"), "the knurl's form", 60000).catch(() => {});
    await settled();
    const body = await read("[document.querySelector('#opForm [name=body_back]')?.value, document.querySelector('#opForm [name=body_front]')?.value]");
    const nums = (body || []).map((t) => (t || "").split(",").map(Number));
    const ok = nums.length === 2 && nums.every(([x, r]) => x >= -60.6 && x <= 0.01 && r > 0 && r < 21.3);
    check("the knurl's body on the part as the 4th axis holds it (X within -60.5..0, radius under the bar's)", ok, JSON.stringify(body));
  }
  await clean("vise then the 4th axis");
  // ---------------------------------------------------------------- the Fixture
  // (Mar) a 4th-axis setup added from the tree, made 3-axis in its details: its Fixture line
  // a Vise, its opening typed wider, the jaws move on the screen; made 4th axis again with a
  // Chuck + tailstock: its sizes given; no dialogs
  await click("#menuFile > summary");
  await sleep(200);
  await click("#projectNew");
  await settled();
  // (the new project in the tree: behind a plan of the one before, on a slow machine)
  await waitFor(() => where("#treeAddKind"), "the new project's + Add setup", 60000);
  await read("(() => { const s = document.getElementById('treeAddKind'); s.value = 'rotary'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
  await click("#treeAddSetup");
  await settled();
  check("a 4th-axis setup added from the tree (+ Add setup, 4th axis)", /4th axis|Rotary/i.test(await read("document.querySelector('#tree .tree-setup.active')?.textContent || ''")));
  await click("#tree .tree-setup.active [data-act=setup]");
  await settled();
  await click("#treeDetails [data-setkind=vise]");
  await settled();
  check("made 3-axis in its details", /vise/i.test(await read("document.querySelector('#tree .tree-setup.active')?.textContent || ''")));
  await click("#tree .tree-setup.active [data-act=fixture]");
  await settled();
  const fxOpts = await read("[...(document.getElementById('fxPreset')?.options || [])].map((o) => o.textContent).join(',')");
  check("its Fixture line: a Vise, or None (the presets that fit a 3-axis setup)", fxOpts === "Vise,None", fxOpts);
  // (where each jaw stands on the axis they clamp along: X for a new vise's jaws, Y for one saved before orientations)
  const jawsAt = () => read("(() => { const st = window.__marcam.state; const g = st.three.groups.jaws; const s = st.tree.doc.setups.find((x) => x.id === st.tree.setup); const ax = String(s?.holding?.orientation || 'y_front').startsWith('x') ? 'x' : 'y'; return g ? g.children.filter((c) => c.userData.jaw).map((c) => +c.position[ax].toFixed(2)) : []; })()");
  const vrF = await viewRect();
  const j0 = await jawsAt();
  const iJ0 = await shot("fixture_jaws_before");
  await typeInto("#fxOpen", "90");
  await settled();
  const j1 = await jawsAt();
  const iJ1 = await shot("fixture_jaws_after");
  let pxJ = 0;
  for (let y = vrF[1]; y < vrF[1] + vrF[3]; y += 2)
    for (let x = vrF[0]; x < vrF[0] + vrF[2]; x += 2) {
      const a = iJ0.at(x, y), b = iJ1.at(x, y);
      if (Math.abs(a[0] - b[0]) + Math.abs(a[1] - b[1]) + Math.abs(a[2] - b[2]) > 60) pxJ++;
    }
  const spread = (j) => (j.length === 2 ? Math.abs(j[1] - j[0]) : 0);
  check("the Vise's opening typed (90): the jaws move apart, on the screen", spread(j1) > spread(j0) + 20 && pxJ > 150, `jaws ${JSON.stringify(j0)} -> ${JSON.stringify(j1)}; ${pxJ} px`);
  await clean("the Vise's opening");
  await click("#tree .tree-setup.active [data-act=setup]");
  await settled();
  await click("#treeDetails [data-setkind=rotary]");
  await settled();
  await click("#tree .tree-setup.active [data-act=fixture]");
  await settled();
  await read("(() => { const s = document.getElementById('fxPreset'); s.value = 'chuck_tailstock'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
  await settled();
  // (Mar: neither the chuck nor the tailstock is drawn on the 4th axis; their sizes are there)
  const tailRow = await where("#fxDepth");
  const drawn = await read("!!window.__marcam.state.three.groups.jaws?.children.some((c) => c.userData.tailstock || c.userData.chuck)");
  check("Chuck + tailstock: its sizes in the Fixture (the centre's depth), nothing drawn for it on the 4th axis", !!tailRow && !drawn, JSON.stringify({ row: !!tailRow, drawn }));
  await clean("Chuck + tailstock");
  // ---------------------------------------------------------------- indexed 3+1 roughing
  // (Mar: "not seeing the new indexed roughing for 4 axis") a new project, + Add setup as 4th
  // axis, the knob through its Part line; "Indexed roughing (3+1)" in the operation picker;
  // the library for a flat; its angles (index count) in its form; planned: on the screen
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
  const chooser2 = new Promise((resolve) => {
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
  const fc2 = await Promise.race([chooser2, sleep(10000).then(() => null)]);
  if (!fc2) throw new Error("no file chooser opened by the 4th-axis setup's Import model");
  await S("DOM.setFileInputFiles", { files: [join(root, "examples", "knob", "knob.stl")], backendNodeId: fc2.backendNodeId });
  await waitFor(() => read("/knob/.test(document.querySelector('#tree .tree-setup.active [data-act=part]')?.textContent || '')"), "the knob on the 4th axis", 60000);
  await settled();
  const offered = await read("[...document.getElementById('treeAddType').options].map((o) => o.textContent)");
  check("a 4th-axis setup's operation picker offers \"Indexed roughing (3+1)\"", offered.includes("Indexed roughing (3+1)"), offered.join(" | "));
  const vrI = await viewRect();
  const iI0 = await shot("indexed_before");
  await read("(() => { const s = document.getElementById('treeAddType'); s.value = [...s.options].find((o) => o.textContent === 'Indexed roughing (3+1)')?.value ?? ''; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
  await click("#treeAdd");
  // (no tool in the new project: the library opens on the cutters that suit it)
  const flat = await waitFor(() => where("dialog[open] .tp-row", "flat 3\\.175"), "the library offering a 3.175 flat", 30000).catch(() => null);
  check("Indexed roughing with no cutter in the setup: the library opens on the ones that suit it", !!flat);
  if (flat) await click("dialog[open] .tp-row", "flat 3\\.175");
  await waitFor(() => where("#opForm [name=index_count]"), "the index count in the form", 60000).catch(() => {});
  const fields = await read(`(() => { const vis = ${VISIBLE}; const f = (n) => { const e = document.querySelector('#opForm [name=' + n + ']'); if (!e) return null; e.scrollIntoView({ block: 'nearest' }); return { value: e.value, shown: vis(e), more: !!e.closest('#opMore') }; }; return { count: f('index_count'), indexes: f('indexes'), pattern: f('pattern') }; })()`);
  check("its form shows its angles: index count 6 (between the blades), indexes, adaptive; none under More",
    fields.count?.shown && fields.count.value === "6" && !fields.count.more && fields.indexes?.shown && !fields.indexes.more && fields.pattern?.value === "adaptive",
    JSON.stringify(fields));
  await settled();
  const planned = await waitFor(() => read(`(() => { const vis = ${VISIBLE}; const t = [...document.querySelectorAll('#tabs button')].find((b) => vis(b)); return t && /OK|issue/.test(t.textContent) ? t.textContent : null; })()`), "the indexed roughing planned", 240000).catch(() => null);
  const iI1 = await shot("indexed_planned");
  let pxI = 0;
  for (let y = vrI[1]; y < vrI[1] + vrI[3]; y += 2)
    for (let x = vrI[0]; x < vrI[0] + vrI[2]; x += 2) {
      const q = iI1.at(x, y);
      // (the cuts: blue)
      if (q[2] > 150 && q[2] > q[0] + 60 && q[2] > q[1] + 20) pxI++;
    }
  const line = await read("[...document.querySelectorAll('#tree .tree-op .tree-label')].map((e) => e.textContent.trim()).join(' | ')");
  check("planned: its program's tab, the operation in the tree by its name, and its cuts drawn on the screen", !!planned && /Indexed roughing \(3\+1\)/.test(line) && pxI > 400, `${planned}; ${line}; ${pxI} blue px`);
  await clean("indexed 3+1 roughing");
  // ---------------------------------------------------------------- "No setups yet"
  // (Mar: "the 'no setups yet' banner sticks around even after making the first setup") gone
  // once a setup is made (+ Add setup; File > Import part into an empty project), back when
  // the last one is deleted
  const banner = () => read(`(${VISIBLE})(document.getElementById('emptyState'))`);
  await click("#menuFile > summary");
  await sleep(200);
  await click("#projectNew");
  await settled();
  const b0 = await banner();
  await click("#emptyState button", "Add setup");
  await settled();
  const b1 = await banner();
  await click("#tree .tree-setup.active [data-act=delsetup]");
  await settled();
  const b2 = await banner();
  check("\"No setups yet\": shown in a new project, gone once + Add setup makes one, back when the last is deleted", b0 && !b1 && b2, JSON.stringify({ b0, b1, b2 }));
  const chooser3 = new Promise((resolve) => {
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
  const fc3 = await Promise.race([chooser3, sleep(10000).then(() => null)]);
  if (!fc3) throw new Error("no file chooser opened by File > Import part");
  await S("DOM.setFileInputFiles", { files: [join(root, "examples", "knob", "knob.stl")], backendNodeId: fc3.backendNodeId });
  await waitFor(() => where("#tree .tree-setup [data-act=setup]"), "the setup the import made", 60000).catch(() => {});
  await settled();
  const b3 = await banner();
  check("\"No setups yet\" gone after File > Import part into an empty project (its setup made)", !b3 && !!(await where("#tree .tree-setup [data-act=setup]")), JSON.stringify({ b3 }));
  await clean("File > Import part into an empty project");
  // ---------------------------------------------------------------- 4th axis: quarter turns
  // (Mar: "missing the quick buttons for part rotation") the knob just imported (on the 4th
  // axis): its Part's Rotation row; Z +90° turns it on the screen, kept on the axis with its
  // front at X0; Center on axis then leaves it there
  const turnedBox = () => read("(async () => { const M = window.__marcam; const d = M.state.tree.doc; const { result } = await M.engine('meshTriangles', d, { setup: M.state.tree.setup }, M.state.mesh); const [lo, hi] = result.bounds; return { lo: lo.map((v) => +v.toFixed(2)), hi: hi.map((v) => +v.toFixed(2)) }; })()");
  const onAxis = (b) => Math.abs(b.lo[1] + b.hi[1]) < 0.05 && Math.abs(b.lo[2] + b.hi[2]) < 0.05 && Math.abs(b.hi[0]) < 0.05;
  await click("#tree .tree-setup.active [data-act=part]");
  await settled();
  const rowShown = !!(await where("#partPane [data-preset=turn]", "Z \\+90")) && !!(await where("#partPane [data-preset=unturn]", "0°"));
  check("a 4th-axis setup's Part: the Rotation row (X/Y/Z −90° / +90°, 0°) beside its Position buttons", rowShown && !!(await where("#partPane [data-preset=axis]", "Center on axis")));
  const vrR = await viewRect();
  const pb0 = await turnedBox();
  const iR0 = await shot("rotary_turn_before");
  await click("#partPane [data-preset=turn]", "Z \\+90");
  await settled();
  const pb1 = await turnedBox();
  const iR1 = await shot("rotary_turn_after");
  let pxR = 0;
  for (let y = vrR[1]; y < vrR[1] + vrR[3]; y += 2)
    for (let x = vrR[0]; x < vrR[0] + vrR[2]; x += 2) {
      const a = iR0.at(x, y), b = iR1.at(x, y);
      if (Math.abs(a[0] - b[0]) + Math.abs(a[1] - b[1]) + Math.abs(a[2] - b[2]) > 60) pxR++;
    }
  check("Z +90°: the part turns on the screen, kept on the axis with its front at X0", pxR > 300 && onAxis(pb1) && JSON.stringify(pb1) !== JSON.stringify(pb0), `${pxR} px changed; ${JSON.stringify(pb0)} -> ${JSON.stringify(pb1)}`);
  await click("#partPane [data-preset=axis]", "Center on axis");
  await settled();
  const pb2 = await turnedBox();
  check("Center on axis afterwards: on the axis", onAxis(pb2) || (Math.abs(pb2.lo[1] + pb2.hi[1]) < 0.05 && Math.abs(pb2.lo[2] + pb2.hi[2]) < 0.05), JSON.stringify(pb2));
  await click("#partPane [data-preset=unturn]", "0°");
  await settled();
  const pb3 = await turnedBox();
  check("0°: not turned, still on the axis with its front at X0", onAxis(pb3) && Math.abs(pb3.hi[0] - pb3.lo[0] - (pb0.hi[0] - pb0.lo[0])) < 0.05, `${JSON.stringify(pb0)} -> ${JSON.stringify(pb3)}`);
  await clean("the 4th axis's quarter turns");
  }
  // ---------------------------------------------------------------- a tool added while it plans
  // (Mar, 2026-12-01: a tool added from the library while a plan ran, from an operation's tool
  // list or with the tree's "+ from library", showed and could be picked only once the plan was
  // done: the tree asked the planning worker first) the knob example, each plan holding its
  // worker a minute (?testPlanBusyMs) as a long plan does: a tool added both ways is in the
  // tree and the operation's tool list within seconds, the plan still running
  {
    await S("Page.navigate", { url: `${url}${url.includes("?") ? "&" : "?"}testPlanBusyMs=60000` });
    await loadExample(read, "knob");
    const planning = () => read("(window.__marcam?.inFlight?.() || []).some((p) => p.cmd === 'planAndPost')");
    await waitFor(planning, "a plan under way", 120000);
    await waitFor(() => where("#tree .tree-op .tree-label"), "the operations in the tree", 30000);
    const jobTools = () => read("JSON.parse(document.getElementById('job').value).tools.map((t) => t.number)");
    const seen = (n) => read(`(() => { const sel = document.querySelector('#opForm select[name=tool]'); return { tree: !!document.querySelector('#tree .tree-tool[data-tool="${n}"]'), option: !!sel && [...sel.options].some((o) => o.value === '${n}' && !o.disabled), chosen: sel?.value ?? null }; })()`);
    const within = async (n, ms) => {
      const t0 = Date.now();
      let s = await seen(n);
      while (!(s.tree && s.option) && Date.now() - t0 < ms) {
        await sleep(100);
        s = await seen(n);
      }
      return { ...s, ms: Date.now() - t0 };
    };
    // an operation's tool list: Add tool from library..., a row picked
    await click("#tree .tree-op .tree-label");
    await waitFor(() => where("#opForm select[name=tool]"), "the operation's tool list", 15000);
    const n0 = await jobTools();
    await read("(() => { const e = document.querySelector('#opForm select[name=tool]'); e.value = '__add'; e.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await waitFor(() => where("dialog[open] #tpList .tp-row"), "the tool dialog", 15000);
    // (the list opens on the tools of the operation's type: its first one)
    await click("#tpList .tp-row");
    const n1 = Math.max(...(await jobTools()));
    const a = await within(n1, 8000);
    const busyA = await planning();
    await shot("tool_added_while_planning");
    check("while it plans: a tool added from the operation's tool list is in the tree and chosen in the list at once", n1 > Math.max(...n0) && a.tree && a.option && a.chosen === String(n1) && busyA, JSON.stringify({ n1, ...a, planning: busyA }));
    // the tree's + from library
    await click("#treeAddTool");
    await waitFor(() => where("dialog[open] #tpList .tp-row"), "the tool dialog", 15000);
    await click("#tpSearch");
    for (const ch of "corn") await type(ch);
    await sleep(300);
    await click("#tpList .tp-row");
    const n2 = Math.max(...(await jobTools()));
    const t0 = Date.now();
    while (!(await read(`!!document.querySelector('#tree .tree-tool[data-tool="${n2}"]')`)) && Date.now() - t0 < 8000) await sleep(100);
    const treeMs = Date.now() - t0;
    // and offered in the operation's tool list, picked there
    await click("#tree .tree-op .tree-label");
    await waitFor(() => where("#opForm select[name=tool]"), "the operation's tool list", 15000);
    const b = await within(n2, 3000);
    const busyB = await planning();
    check("while it plans: a tool added with + from library is in the tree at once and can be picked for an operation", n2 > n1 && treeMs < 8000 && b.tree && b.option && busyB, JSON.stringify({ n2, treeMs, ...b, planning: busyB }));
    // (Mar: "Save and Save As sometimes get stuck and don't work": saving waited for the plan)
    // File > Save while it plans: the .marcam file is downloaded within seconds, the plan still running
    {
      const dl = mkdtempSync(join(tmpdir(), "marcam-eye-save-"));
      await B("Browser.setDownloadBehavior", { behavior: "allow", downloadPath: dl });
      await click("#menuFile > summary");
      await sleep(200);
      await click("#projectSave");
      const t1 = Date.now();
      let files = [];
      while (Date.now() - t1 < 10000 && !(files = readdirSync(dl).filter((f) => /\.marcam$/.test(f))).length) await sleep(200);
      const saveMs = Date.now() - t1;
      const busyS = await planning();
      const said = await read("document.getElementById('status').textContent");
      check("while it plans: File > Save writes the .marcam file at once (not when the plan is done)", files.length === 1 && saveMs < 10000 && busyS, JSON.stringify({ files, saveMs, planning: busyS, said }));
      await B("Browser.setDownloadBehavior", { behavior: "default" });
    }
    // (Mar: "the geometry picker is sometimes unavailable"; picking waited for the plan) an operation
    // that takes picks selected while it plans: picking is on within seconds (its line says what to
    // click on the part), the plan still running
    {
      const labels = await read("[...document.querySelectorAll('#tree .tree-op .tree-label')].map((e) => e.textContent.trim())");
      let pickOn = null;
      for (const l of labels) {
        await click("#tree .tree-op .tree-label", `^${l.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}`);
        await sleep(300);
        if (!(await where("#pickRow"))) continue;
        const t1 = Date.now();
        let info = "";
        while (Date.now() - t1 < 10000 && !/^click /.test((info = await read("document.getElementById('pickInfo')?.textContent || ''")))) await sleep(150);
        pickOn = { op: l, info, ms: Date.now() - t1, planning: await planning() };
        break;
      }
      await shot("picking_while_planning");
      check("while it plans: an operation that takes picks, selected, is ready to pick on the part within seconds", !!pickOn && /^click /.test(pickOn.info) && pickOn.ms < 10000 && pickOn.planning, JSON.stringify({ pickOn, labels }));
    }
    // (left at once: the page's plan holds its worker a while yet)
    await S("Page.navigate", { url });
    await appUp();
  }
  return { handlesOn, handlesVisible, openMore, opened, settled, typeInto };
}
