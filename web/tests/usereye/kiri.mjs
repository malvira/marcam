// usereye: the Kiri:Moto operations: outline, tabs, rough, trace, area, rings, drill.
// Run by web/tests/usereye.mjs, in its order (after the views before it); the harness (the browser,
// check, shot, want, SECTION_S, the options) is ./common.mjs. The helpers it takes from the views
// before it come in `shared`.

import { join } from "node:path";
import { sleep, waitFor } from "../harness.mjs";
import { S, SLACK, SUMMARY_LINES, VISIBLE, appUp, check, clean, click, faceAt, key, partDrawn, png, read, root, shot,
  type, url, want, where } from "./common.mjs";

export default async function (shared) {
  const { settled, typeInto } = shared;
  // ---------------------------------------------------------------- kiri outline
  // (Kiri:Moto set, K1) the op test part kiri_set (a bin: drafted wall, foot fillet, pocket, two
  // through-holes) imported as a person does, on a vise, the block fitted; "Outline (3-axis)"
  // found in the list by its name, added with nothing picked: it plans clean, its form shows
  // its own fields; then "Skip through-holes" ticked (a click): planned again with it, clean
  if (want("kiri outline")) {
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
      await S("DOM.setFileInputFiles", { files: [join(root, "tests", "fixtures", "op_tests", "kiri_set.stl")], nodeId });
    }
    await waitFor(() => partDrawn(), "the bin drawn", 120000 * SLACK);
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
    // the operation by its name in the list, as a person finds it
    const offered = await read("[...document.getElementById('treeAddType').options].map((o) => o.textContent.trim())");
    check("outline: offered in the vise setup's list as \"Outline (3-axis)\"", offered.includes("Outline (3-axis)"), JSON.stringify(offered));
    await read("(() => { const s = document.getElementById('treeAddType'); s.value = [...s.options].find((o) => o.textContent.trim() === 'Outline (3-axis)')?.value ?? ''; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#treeAdd");
    const lib = await waitFor(() => where("dialog[open] .tp-row", "Spiral O 3\\.175 x 25"), "the library", 15000).catch(() => null);
    if (lib) await click("dialog[open] .tp-row", "Spiral O 3\\.175 x 25");
    await waitFor(() => read("!!document.querySelector('#opForm [name=omit_through]')"), "the outline's form", 60000);
    await waitFor(() => read("window.__marcam.planIdle() && document.body.dataset.state !== 'busy'"), "planned", 240000 * SLACK).catch(() => {});
    await settled();
    const look = async () => read(`(() => { const vis = ${VISIBLE}; const st = window.__marcam.state; const s = st.tree.doc.setups.find((x) => x.id === st.tree.setup); const op = s.operations.find((o) => o.type === 'outline') || null; const t = ${SUMMARY_LINES}; const fields = [...document.querySelectorAll('#opForm label')].filter((l) => { l.scrollIntoView({ block: 'center' }); return vis(l); }).map((l) => l.textContent.trim().replace(/\\s+/g, ' ')); const moves = (st.result?.programs || []).reduce((n, p) => n + (p.toolpath?.points?.length || 0) / 4, 0); return { op, fields: fields.filter((f) => /^(side|skip through-holes|skip pockets|ramp|wide|tabs)/i.test(f)), moves, red: t.filter((x) => /GOUGE/.test(x)).slice(0, 2), tabs: [...document.querySelectorAll('#tabs button')].filter((b) => vis(b)).map((b) => b.textContent), error: vis(document.getElementById('error')) ? document.getElementById('error').textContent : '' }; })()`);
    const a = await look();
    await read("window.__marcam.setView('iso', {})");
    await sleep(1500);
    await shot("outline_planned");
    check("outline: added with nothing picked, its fields shown (side, skip through-holes, skip pockets, ramp, wide, tabs), planned clean with cuts",
      !!a.op && a.op.side === "both" && a.fields.length >= 5 && a.moves > 100 && !a.red.length && !a.error && a.tabs.length >= 1 && a.tabs.every((x) => /OK/.test(x)), JSON.stringify({ ...a, op: a.op && { side: a.op.side, step_down: a.op.step_down } }));
    await read("document.querySelector('#opForm [name=omit_through]').scrollIntoView({ block: 'center' }), true");
    await settled();
    await click("#opForm [name=omit_through]");
    await settled();
    await waitFor(() => read("window.__marcam.planIdle() && document.body.dataset.state !== 'busy'"), "planned again", 240000 * SLACK).catch(() => {});
    await settled();
    const b = await look();
    await shot("outline_skip_through");
    check("outline: \"Skip through-holes\" ticked: planned again with it, clean, fewer cuts (the two holes left out)",
      b.op?.omit_through === true && b.moves > 100 && b.moves < a.moves && !b.red.length && !b.error && b.tabs.every((x) => /OK/.test(x)), JSON.stringify({ before: a.moves, after: b.moves, omit: b.op?.omit_through, tabs: b.tabs, error: b.error }));
    await clean("kiri outline");
  }  // ---------------------------------------------------------------- kiri tabs
  // (Kiri:Moto set, K8; Mar 2026-12-14 "Add the Tabs line") the setup's Tabs line in the tree: a
  // count typed there gives the outline its tabs, a click on the part's side places one
  if (want("kiri tabs")) {
    const still = () => waitFor(async () => { const a = await read("window.__marcam.state.three.camera.position.toArray().map((x) => x.toFixed(3)).join()"); await sleep(250); return a === (await read("window.__marcam.state.three.camera.position.toArray().map((x) => x.toFixed(3)).join()")); }, "the view still", 20000).catch(() => {});
    const idle = () => waitFor(() => read("window.__marcam.planIdle() && document.body.dataset.state !== 'busy'"), "planned", 240000 * SLACK).catch(() => {});
    const typeIn = async (css, text) => {
      await click(css);
      await key("a", 2);
      for (const ch of text) await type(ch);
      await S("Input.dispatchKeyEvent", { type: "keyDown", key: "Tab", code: "Tab", windowsVirtualKeyCode: 9 });
      await S("Input.dispatchKeyEvent", { type: "keyUp", key: "Tab", code: "Tab", windowsVirtualKeyCode: 9 });
    };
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
      await S("DOM.setFileInputFiles", { files: [join(root, "tests", "fixtures", "op_tests", "kiri_set.stl")], nodeId });
    }
    await waitFor(() => partDrawn(), "the bin drawn", 120000 * SLACK);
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
    await read("(() => { const s = document.getElementById('treeAddType'); s.value = [...s.options].find((o) => o.textContent.trim() === 'Outline (3-axis)')?.value ?? ''; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#treeAdd");
    const lib = await waitFor(() => where("dialog[open] .tp-row", "Spiral O 3\\.175 x 25"), "the library", 15000).catch(() => null);
    if (lib) await click("dialog[open] .tp-row", "Spiral O 3\\.175 x 25");
    await waitFor(() => read("!!document.querySelector('#opForm [name=omit_through]')"), "the outline's form", 60000);
    await waitFor(() => read("window.__marcam.planIdle() && document.body.dataset.state !== 'busy'"), "planned", 240000 * SLACK).catch(() => {});
    await settled();
    // (how many toolpath points are at the tabs' top, 1.5 mm over the lowest cut; the setup's tabs and its line)
    const look = async () => read(`(() => { const st = window.__marcam.state; const s = st.tree.doc.setups.find((x) => x.id === st.tree.setup); const pts = (st.result?.programs || []).flatMap((p) => { const a = p.toolpath?.points || []; const z = []; for (let k = 2; k < a.length; k += 4) z.push(a[k]); return z; }); const lo = Math.min(...pts); const top = pts.filter((z) => Math.abs(z - lo - 1.5) < 0.02).length; const line = document.querySelector('#tree .tree-setup.active [data-act=tabs]')?.textContent.trim().replace(/\\s+/g, ' ') || ''; const t = [...document.querySelectorAll('#summary *')].map((e) => e.textContent.trim()); const js = st.job?.setups?.find((x) => x.id === st.tree.setup); return { tabs: s.tabs || null, top, moves: pts.length, dbg: { jobTabs: js?.tabs || null, state: window.__marcam.opState?.(s.id, s.operations[0]?.id), idle: window.__marcam.planIdle?.(), auto: document.getElementById('autoGen')?.checked, stale: !!st.stale, err: st.planError || null },  line, red: t.filter((x) => /GOUGE/.test(x)).slice(0, 3), error: document.getElementById('opErrors')?.textContent.trim() || '' }; })()`);
    const a = await look();
    // the Tabs line, clicked as a person does: its pane
    const hasLine = await where("#tree .tree-setup.active [data-act=tabs]");
    check("tabs: the vise setup has a Tabs line in the tree (none set)", !!hasLine && /^Tabs none/.test(a.line), JSON.stringify({ line: a.line }));
    await click("#tree .tree-setup.active [data-act=tabs]");
    await settled();
    const pane = await read(`(() => { const vis = ${VISIBLE}; const p = document.getElementById('tabsPane'); return p ? [...p.querySelectorAll('label')].filter((l) => { l.scrollIntoView({ block: 'center' }); return vis(l); }).map((l) => l.textContent.trim().replace(/\\s+/g, ' ')) : null; })()`);
    check("tabs: its pane shows Count, Width and Height", Array.isArray(pane) && ["Count", "Width", "Height"].every((n) => pane.some((l) => l.startsWith(n))), JSON.stringify(pane));
    await shot("tabs_pane");
    // (Mar 2026-12-17: "are the setup tabs suppose to be visible some how?") the tab boxes'
    // colour on the screen: magenta, none of it before any tab is set
    const magenta = async () => {
      const img = png(Buffer.from((await S("Page.captureScreenshot", { format: "png" })).data, "base64"));
      let n = 0;
      for (let y = 0; y < img.h; y += 2) for (let x = 0; x < img.w; x += 2) { const [r, g, bl] = img.at(x, y); if (r > 150 && bl > 100 && g < 90 && r - g > 100) n++; }
      return n;
    };
    const noTabsPx = await magenta();
    // a count and a height typed: the outline planned again with them
    await typeIn("#tbHeight", "1.5");
    await settled();
    await typeIn("#tbCount", "4");
    await settled();
    await idle();
    await settled();
    // (Mar: "yes", a note) the block fitted to the bin is within a tool of the jaws: the new
    // outline stops at their top, does not cut the part free and leaves no tab; it says so
    // (the tool notes are in the warnings and errors bar under the views, folded: read with it unfolded, then left as it was)
    const noteOf = "(() => { const d = document.getElementById('issues'); const was = d ? d.open : false; if (d) d.open = true; const t = [...document.querySelectorAll('#summary *, #issuesList *')].map((e) => e.textContent.trim()).find((t) => /setup's tabs are not left/.test(t) && t.length < 600) || ''; if (d) d.open = was; return t; })()";
    const jaw = await look();
    const jawNote = await read(noteOf);
    const jawSeen = await read(`(() => { const vis = ${VISIBLE}; const d = document.getElementById('issues'); const was = d ? d.open : false; if (d) d.open = true; const el = [...document.querySelectorAll('#summary *, #issuesList *')].find((e) => /setup's tabs are not left/.test(e.textContent) && ![...e.children].some((c) => /setup's tabs are not left/.test(c.textContent))); let seen = false; if (el) { el.scrollIntoView({ block: 'center' }); seen = vis(el); } if (d) d.open = was; return seen; })()`);
    await shot("tabs_jaws");
    check("tabs: 4 typed on an outline stopped at the jaws' top: none left, and it says why (the jaws' top, a roomier block or Bottom down to the part's bottom), on the screen",
      jaw.tabs?.count === 4 && jaw.top <= a.top && !!jawSeen && /vise jaws' top/.test(jawNote) && /more room/.test(jawNote) && /Bottom down to the part's bottom/.test(jawNote), JSON.stringify({ before: a.top, after: jaw.top, jawNote, jawSeen }));
    // its Bottom typed down to the part's bottom, as a person cutting it out does: the tabs left
    await click("#tree .tree-op .tree-label");
    await settled();
    const partLow = await read("(() => { const v = window.__marcam.state.three; const b = new v.THREE.Box3().setFromObject(v.groups.part); return +b.min.z.toFixed(2); })()");
    await read("(() => { const f = document.querySelector('#opForm [name=bottom]'); f.scrollIntoView({ block: 'center' }); return true; })()");
    await typeIn("#opForm [name=bottom]", String(partLow));
    await settled();
    await idle();
    await click("#tree .tree-setup.active [data-act=tabs]");
    await settled();
    const b = await look();
    await read("window.__marcam.setView('iso', {})");
    await sleep(1500);
    await shot("tabs_four");
    const openPx = await magenta();
    const drawn = await read("window.__marcam.setupTabsDrawn ?? -1");
    check("tabs: the 4 drawn on the part as boxes, bright while the Tabs pane is open (magenta on the screen, none before any was set)",
      drawn === 4 && openPx > 40 && noTabsPx < 10, JSON.stringify({ drawn, openPx, noTabsPx }));
    // the pane closed (the setup's own line clicked): still drawn, in their usual colour
    await click("#tree .tree-setup.active [data-act=stock]");
    await settled();
    await sleep(500);
    const shutPx = await magenta();
    await shot("tabs_drawn");
    check("tabs: with the Tabs pane closed the boxes stay drawn on the part", (await read("window.__marcam.setupTabsDrawn ?? -1")) === 4 && shutPx > 10, JSON.stringify({ shutPx }));
    await click("#tree .tree-setup.active [data-act=tabs]");
    await settled();
    check("tabs: Bottom typed down to the part's bottom: the outline planned again leaving them (passes over them at their top), its line says so, the note gone, clean",
      b.tabs?.count === 4 && b.top > jaw.top + 50 && /4 round/.test(b.line) && !b.red.length && !b.error && !(await read(noteOf)), JSON.stringify({ before: { top: jaw.top, moves: jaw.moves }, after: b }));
    // a click on the part's side: a tab placed there; again: removed
    const side = await read(`(() => { const v = window.__marcam.state.three; const el = v.renderer.domElement, rc = el.getBoundingClientRect(); const ray = new v.THREE.Raycaster(); const bb = new v.THREE.Box3().setFromObject(v.groups.part); for (let y = 0.1; y < 0.95; y += 0.01) for (let x = 0.1; x < 0.9; x += 0.01) { ray.setFromCamera(new v.THREE.Vector2(x * 2 - 1, -(y * 2 - 1)), v.camera); const h = ray.intersectObject(v.groups.part, true)[0]; if (!h || !h.face) continue; const n = h.face.normal.clone().transformDirection(h.object.matrixWorld); if (Math.abs(n.z) > 0.2) continue; const p = h.point; const outer = Math.min(Math.abs(p.x - bb.min.x), Math.abs(p.x - bb.max.x), Math.abs(p.y - bb.min.y), Math.abs(p.y - bb.max.y)) < 3 && p.z < bb.min.z + 4; if (!outer) continue; return [Math.round(rc.left + x * rc.width), Math.round(rc.top + y * rc.height)]; } window.__tabsDbg = { kids: v.groups.part.children.length, bb: [bb.min.toArray(), bb.max.toArray()] }; return null; })()`);
    const clickAt = async (at) => {
      await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: at[0], y: at[1] });
      await S("Input.dispatchMouseEvent", { type: "mousePressed", x: at[0], y: at[1], button: "left", clickCount: 1 });
      await S("Input.dispatchMouseEvent", { type: "mouseReleased", x: at[0], y: at[1], button: "left", clickCount: 1 });
      await sleep(800);
      await settled();
    };
    if (side) await clickAt(side);
    await idle();
    await settled();
    const c = await look();
    const info = await read("document.getElementById('tbInfo')?.textContent || ''");
    await shot("tabs_placed");
    const sideDbg = side ? null : await read("window.__tabsDbg || null");
    check("tabs: a click on the part's side places a tab there (1 placed), planned again clean",
      !!side && c.tabs?.at?.length === 1 && /^1 placed/.test(info) && /1 placed/.test(c.line) && !c.red.length && !c.error, JSON.stringify({ side, sideDbg, info, ...c }));
    if (side) await clickAt(side);
    await idle();
    const d = await look();
    check("tabs: a click on it again removes it", !d.tabs?.at?.length && /none placed/.test(await read("document.getElementById('tbInfo')?.textContent || ''")), JSON.stringify(d.tabs));
    await clean("kiri tabs");
  }

  // ---------------------------------------------------------------- kiri rough
  // (Kiri:Moto set, K3) 3D roughing's Kiri options, on the kiri_set bin imported as a person
  // imports it: the roughing added with the 3.175 mm flat shows Cut-out pass, Inside the part
  // only and Skip through-holes, off, and plans clean; the cut-out ticked: planned again with
  // more cuts; inside the part only ticked: fewer than at first
  if (want("kiri rough")) {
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
      await S("DOM.setFileInputFiles", { files: [join(root, "tests", "fixtures", "op_tests", "kiri_set.stl")], nodeId });
    }
    await waitFor(() => partDrawn(), "the bin drawn", 120000 * SLACK);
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
    await read("(() => { const s = document.getElementById('treeAddType'); s.value = [...s.options].find((o) => o.textContent.trim() === '3D roughing')?.value ?? ''; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#treeAdd");
    const lib = await waitFor(() => where("dialog[open] .tp-row", "Spiral O 3\\.175 x 25"), "the library", 15000).catch(() => null);
    if (lib) await click("dialog[open] .tp-row", "Spiral O 3\\.175 x 25");
    await waitFor(() => read("!!document.querySelector('#opForm [name=cut_out]')"), "the roughing's form", 60000);
    const idle = () => waitFor(() => read("window.__marcam.planIdle() && document.body.dataset.state !== 'busy'"), "planned", 300000 * SLACK).catch(() => {});
    await idle();
    await settled();
    const look = async () => read(`(() => { const vis = ${VISIBLE}; const st = window.__marcam.state; const s = st.tree.doc.setups.find((x) => x.id === st.tree.setup); const op = s.operations.find((o) => o.type === 'rough3d') || null; const t = ${SUMMARY_LINES}; const fields = [...document.querySelectorAll('#opForm label')].filter((l) => { l.scrollIntoView({ block: 'center' }); return vis(l); }).map((l) => l.textContent.trim().replace(/\\s+/g, ' ')); const moves = (st.result?.programs || []).reduce((n, p) => n + (p.toolpath?.points?.length || 0) / 4, 0); return { op, fields: fields.filter((f) => /^(cut-out pass|inside the part only|skip through-holes)/i.test(f)), moves, red: t.filter((x) => /GOUGE/.test(x)).slice(0, 2), tabs: [...document.querySelectorAll('#tabs button')].filter((b) => vis(b)).map((b) => b.textContent), error: vis(document.getElementById('error')) ? document.getElementById('error').textContent : '' }; })()`);
    const ok = (x) => x.moves > 100 && !x.red.length && !x.error && x.tabs.length >= 1 && x.tabs.every((t) => /OK/.test(t));
    const a = await look();
    await read("window.__marcam.setView('iso', {})");
    await sleep(1500);
    await shot("rough_kiri_planned");
    check("kiri rough: 3D roughing shows Cut-out pass, Inside the part only and Skip through-holes, all off, and plans clean",
      !!a.op && a.fields.length === 3 && !a.op.cut_out && !a.op.inside_only && !a.op.omit_through && ok(a), JSON.stringify({ ...a, op: a.op && { cut_out: a.op.cut_out, inside_only: a.op.inside_only } }));
    const tick = async (name) => {
      await read(`document.querySelector('#opForm [name=${name}]').scrollIntoView({ block: 'center' }), true`);
      await settled();
      await click(`#opForm [name=${name}]`);
      await settled();
      await idle();
      await settled();
      return look();
    };
    const b = await tick("cut_out");
    await shot("rough_kiri_cut_out");
    check("kiri rough: \"Cut-out pass\" ticked: planned again with it, clean, more cuts (the pass round the part)",
      b.op?.cut_out === true && ok(b) && b.moves > a.moves, JSON.stringify({ before: a.moves, after: b.moves, tabs: b.tabs, error: b.error }));
    const c = await tick("inside_only");
    await shot("rough_kiri_inside_only");
    check("kiri rough: \"Inside the part only\" ticked too: clean, fewer cuts than the whole block",
      c.op?.inside_only === true && ok(c) && c.moves < a.moves, JSON.stringify({ first: a.moves, now: c.moves, tabs: c.tabs, error: c.error }));
    await clean("kiri rough");
  }
  // ---------------------------------------------------------------- kiri trace
  // (Kiri:Moto set, K2) Trace: the chamfer's sloped edge on kiri_set picked with a click on it,
  // followed along its heights; then beside it (left)
  if (want("kiri trace")) {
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
      await S("DOM.setFileInputFiles", { files: [join(root, "tests", "fixtures", "op_tests", "kiri_set.stl")], nodeId });
    }
    await waitFor(() => partDrawn(), "the bin drawn", 120000 * SLACK);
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
    const offered = await read("[...document.getElementById('treeAddType').options].map((o) => o.textContent.trim())");
    check("trace: offered in the vise setup's list as \"Trace (3-axis)\"", offered.includes("Trace (3-axis)"), JSON.stringify(offered));
    await read("(() => { const s = document.getElementById('treeAddType'); s.value = [...s.options].find((o) => o.textContent.trim() === 'Trace (3-axis)')?.value ?? ''; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#treeAdd");
    const lib = await waitFor(() => where("dialog[open] .tp-row", "Spiral O 3\\.175 x 25"), "the library", 15000).catch(() => null);
    if (lib) await click("dialog[open] .tp-row", "Spiral O 3\\.175 x 25");
    await waitFor(() => read("!!document.querySelector('#opForm [name=follow]')"), "the trace's form", 60000);
    await settled();
    const fields = await read(`(() => { const vis = ${VISIBLE}; return [...document.querySelectorAll('#opForm label')].filter((l) => { l.scrollIntoView({ block: 'center' }); return vis(l); }).map((l) => l.textContent.trim().replace(/\\s+/g, ' ')).filter((f) => /^(side|follow the edge|depth|offset|cut through)/i.test(f)); })()`);
    const prompt = await read("document.getElementById('pickNone')?.textContent || ''");
    check("trace: its form (side, follow the edge's heights, depth, offset, cut through) and the prompt to pick an edge",
      fields.length >= 5 && /edge/.test(prompt), JSON.stringify({ fields, prompt }));
    // the chamfer's sloped edge: open, 3 mm or more high, the farthest out in X
    const pred = "(x) => x.kind === 'edge_chain' && !x.data.closed && x.data.z[1] - x.data.z[0] > 3 && x === window.__marcam.state.tree.pick.list.filter((y) => y.kind === 'edge_chain' && !y.data.closed && y.data.z[1] - y.data.z[0] > 3).sort((a, b) => Math.max(...b.data.path3.map((q) => q[0])) - Math.max(...a.data.path3.map((q) => q[0])))[0]";
    // a point beside the edge on one of its faces, where a click picks that edge (the nearest)
    const edgeAt = `(() => { const t = window.__marcam.state.tree, v = window.__marcam.state.three; const target = t.pick?.list.find(${pred}); if (!target) return null; const want = new Set(target.faces); const el = v.renderer.domElement, rc = el.getBoundingClientRect(); const ray = new v.THREE.Raycaster(); const l = target.data.path3; for (let k = 0; k + 1 < l.length; k++) { const m = [0, 1, 2].map((d) => (l[k][d] + l[k + 1][d]) / 2); for (const o of [[0.4, 0, 0], [-0.4, 0, 0], [0, 0.4, 0], [0, -0.4, 0], [0, 0, 0.4], [0, 0, -0.4]]) { const c = t.pickMesh.localToWorld(new v.THREE.Vector3(m[0] + o[0], m[1] + o[1], m[2] + o[2])); const p = c.clone().project(v.camera); if (Math.abs(p.x) > 0.9 || Math.abs(p.y) > 0.9) continue; ray.setFromCamera(new v.THREE.Vector2(p.x, p.y), v.camera); const h = ray.intersectObject(t.pickMesh)[0]; if (!h) continue; const region = t.regions.list[t.regions.of[h.faceIndex]]; if (!want.has(region.id)) continue; const q = t.pickMesh.worldToLocal(h.point.clone()); if (Math.hypot(q.x - m[0], q.y - m[1], q.z - m[2]) > 0.8) continue; return [Math.round(rc.left + ((p.x + 1) / 2) * rc.width), Math.round(rc.top + ((1 - p.y) / 2) * rc.height)]; } } return null; })()`;
    const still = () => waitFor(async () => { const a = await read("window.__marcam.state.three.camera.position.toArray().map((x) => x.toFixed(3)).join()"); await sleep(250); return a === (await read("window.__marcam.state.three.camera.position.toArray().map((x) => x.toFixed(3)).join()")); }, "the view still", 20000).catch(() => {});
    await waitFor(() => read("!!window.__marcam.state.tree.pickMesh && !!window.__marcam.state.tree.pick?.list?.length"), "trace: picking", 60000);
    await still();
    let at = await read(edgeAt);
    for (const vw of ["iso", "front", "back"]) {
      if (at) break;
      await read(`window.__marcam.setView('${vw}', {})`);
      await sleep(500);
      await still();
      at = await read(edgeAt);
    }
    const pickedNow = () => read("(() => { const t = window.__marcam.state.tree; return [...(t.pick?.sel || [])].map((id) => t.pick.list.find((x) => x.id === id)?.label).join(' | '); })()");
    if (at) {
      await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: at[0], y: at[1] });
      await S("Input.dispatchMouseEvent", { type: "mousePressed", x: at[0], y: at[1], button: "left", clickCount: 1 });
      await S("Input.dispatchMouseEvent", { type: "mouseReleased", x: at[0], y: at[1], button: "left", clickCount: 1 });
      await sleep(1200);
    }
    const picked = await pickedNow();
    await waitFor(() => read("window.__marcam.planIdle() && document.body.dataset.state !== 'busy'"), "planned", 240000 * SLACK).catch(() => {});
    await settled();
    const look = async () => read(`(() => { const vis = ${VISIBLE}; const st = window.__marcam.state; const s = st.tree.doc.setups.find((x) => x.id === st.tree.setup); const op = s.operations.find((o) => o.type === 'trace') || null; const t = ${SUMMARY_LINES}; const moves = (st.result?.programs || []).reduce((n, p) => n + (p.toolpath?.points?.length || 0) / 4, 0); const zs = (op?.paths?.[0] || []).map((q) => q[2]); return { side: op?.side, follow: op?.follow, edges: op?.paths?.length || 0, rise: zs.length ? +(Math.max(...zs) - Math.min(...zs)).toFixed(2) : 0, moves, red: t.filter((x) => /GOUGE/.test(x)).slice(0, 2), tabs: [...document.querySelectorAll('#tabs button')].filter((b) => vis(b)).map((b) => b.textContent), error: vis(document.getElementById('error')) ? document.getElementById('error').textContent : '' }; })()`);
    const a = await look();
    await shot("trace_chamfer_edge");
    check("trace: a click on the chamfer's sloped edge picks it, followed along its heights, planned clean",
      /^Edge .* \(open\)/.test(picked) && a.edges === 1 && a.rise > 3 && a.follow === true && a.moves > 10 && !a.red.length && !a.error && a.tabs.length >= 1 && a.tabs.every((x) => /OK/.test(x)), JSON.stringify({ at, picked, ...a }));
    await read("(() => { const s = document.querySelector('#opForm [name=side]'); s.value = 'left'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await settled();
    await waitFor(() => read("window.__marcam.planIdle() && document.body.dataset.state !== 'busy'"), "planned again", 240000 * SLACK).catch(() => {});
    await settled();
    const b = await look();
    await shot("trace_left_of_edge");
    check("trace: \"left\" of the edge: planned again beside it, clean",
      b.side === "left" && b.moves > 10 && !b.red.length && !b.error && b.tabs.every((x) => /OK/.test(x)), JSON.stringify(b));
    await clean("kiri trace");
  }
  // ---------------------------------------------------------------- kiri area
  // (Kiri:Moto set, K4) a pocket on a picked area: the bin's top rim picked on kiri_set, cleared,
  // then its walls only, then the area shrunk
  if (want("kiri area")) {
    const still = () => waitFor(async () => { const a = await read("window.__marcam.state.three.camera.position.toArray().map((x) => x.toFixed(3)).join()"); await sleep(250); return a === (await read("window.__marcam.state.three.camera.position.toArray().map((x) => x.toFixed(3)).join()")); }, "the view still", 20000).catch(() => {});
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
      await S("DOM.setFileInputFiles", { files: [join(root, "tests", "fixtures", "op_tests", "kiri_set.stl")], nodeId });
    }
    await waitFor(() => partDrawn(), "the bin drawn", 120000 * SLACK);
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
    await read("(() => { const s = document.getElementById('treeAddType'); s.value = [...s.options].find((o) => o.textContent.trim() === 'Pocket (3-axis)')?.value ?? ''; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#treeAdd");
    const lib = await waitFor(() => where("dialog[open] .tp-row", "Spiral O 3\\.175 x 25"), "the library", 15000).catch(() => null);
    if (lib) await click("dialog[open] .tp-row", "Spiral O 3\\.175 x 25");
    await waitFor(() => read("!!document.querySelector('#opForm [name=walls_only]')"), "the pocket's form", 60000);
    await settled();
    const fields = await read(`(() => { const vis = ${VISIBLE}; return [...document.querySelectorAll('#opForm label')].map((l) => l.textContent.trim().replace(/\\s+/g, ' ')).filter((f) => /^(Expand area|Smooth area|Walls only|Finish cut)/.test(f)); })()`);
    check("area: the pocket's form has expand area, smooth area, walls only and finish cut", fields.length >= 4, JSON.stringify(fields));
    // the bin's top rim: the flat face at Z-1
    const pred = "(x) => x.kind === 'flat_face' && (Math.abs(x.data.z + 1) < 0.01 || Math.abs(x.data.z + 0.5) < 0.01)";
    await waitFor(() => read("!!window.__marcam.state.tree.pickMesh && !!window.__marcam.state.tree.pick?.list?.length"), "area: picking", 60000);
    await still();
    let at = await read(faceAt(pred));
    for (const vw of ["iso", "front", "back"]) {
      if (at) break;
      await read(`window.__marcam.setView('${vw}', {})`);
      await sleep(500);
      await still();
      at = await read(faceAt(pred));
    }
    if (at) {
      await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: at[0], y: at[1] });
      await S("Input.dispatchMouseEvent", { type: "mousePressed", x: at[0], y: at[1], button: "left", clickCount: 1 });
      await S("Input.dispatchMouseEvent", { type: "mouseReleased", x: at[0], y: at[1], button: "left", clickCount: 1 });
      await sleep(1200);
    }
    const picked = await read("(() => { const t = window.__marcam.state.tree; return [...(t.pick?.sel || [])].map((id) => t.pick.list.find((x) => x.id === id)?.label).join(' | '); })()");
    const idle = () => waitFor(() => read("window.__marcam.planIdle() && document.body.dataset.state !== 'busy'"), "planned", 240000 * SLACK).catch(() => {});
    await idle();
    await settled();
    const look = async () => read(`(() => { const vis = ${VISIBLE}; const st = window.__marcam.state; const s = st.tree.doc.setups.find((x) => x.id === st.tree.setup); const op = s.operations.find((o) => o.type === 'pocket') || null; const t = [...document.querySelectorAll('#summary *')].filter((e) => vis(e)).map((e) => e.textContent.trim()); const moves = (st.result?.programs || []).reduce((n, p) => n + (p.toolpath?.points?.length || 0) / 4, 0); return { walls: op?.walls_only ?? false, offset: op?.area_offset ?? 0, paths: op?.paths?.length || 0, moves, red: t.filter((x) => /GOUGE/.test(x)).slice(0, 2), tabs: [...document.querySelectorAll('#tabs button')].filter((b) => vis(b)).map((b) => b.textContent), error: vis(document.getElementById('error')) ? document.getElementById('error').textContent : '' }; })()`);
    const a = await look();
    await read("window.__marcam.setView('iso', {})");
    await sleep(1200);
    await shot("area_rim_cleared");
    check("area: a click on the bin's top rim picks it, cleared clean", /^Flat face at Z-(1\.00|0\.50),/.test(picked) && a.paths >= 1 && a.moves > 20 && !a.red.length && !a.error && a.tabs.length >= 1 && a.tabs.every((x) => /OK/.test(x)), JSON.stringify({ at, picked, ...a }));
    // (under More, if the form folds it there: opened as a person does)
    if (await read("!!document.querySelector('#opForm [name=walls_only]')?.closest('details:not([open])')")) await click("#treeDetails details.op-more > summary");
    await read("document.querySelector('#opForm [name=walls_only]').scrollIntoView({ block: 'center' }), true");
    await settled();
    await click("#opForm [name=walls_only]");
    await settled();
    await idle();
    await settled();
    const b = await look();
    await shot("area_walls_only");
    check("area: \"Walls only\" ticked: planned again, clean, fewer points (the walls' lap alone)",
      b.walls === true && b.moves > 10 && b.moves < a.moves && !b.red.length && !b.error && b.tabs.every((x) => /OK/.test(x)), JSON.stringify({ before: a.moves, after: b.moves, ...b }));
    if (await read("!!document.querySelector('#opForm [name=area_offset]')?.closest('details:not([open])')")) await click("#treeDetails details.op-more > summary");
    await read("document.querySelector('#opForm [name=area_offset]').scrollIntoView({ block: 'center' }), true");
    await typeInto("#opForm [name=area_offset]", "-0.3");
    await settled();
    await idle();
    await settled();
    const c = await look();
    await shot("area_shrunk");
    check("area: \"Expand area\" -0.3: planned again, clean", c.offset === -0.3 && c.moves > 10 && !c.red.length && !c.error && c.tabs.every((x) => /OK/.test(x)), JSON.stringify(c));
    await clean("kiri area");
  }
  // ---------------------------------------------------------------- kiri rings
  // (Kiri:Moto set, K5) 3D parallel finishing in rings: the pocket's surface on kiri_set picked,
  // finished in rows, then the pattern set to rings: fewer points, planned clean
  if (want("kiri rings")) {
    const still = () => waitFor(async () => { const a = await read("window.__marcam.state.three.camera.position.toArray().map((x) => x.toFixed(3)).join()"); await sleep(250); return a === (await read("window.__marcam.state.three.camera.position.toArray().map((x) => x.toFixed(3)).join()")); }, "the view still", 20000).catch(() => {});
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
      await S("DOM.setFileInputFiles", { files: [join(root, "tests", "fixtures", "op_tests", "kiri_set.stl")], nodeId });
    }
    await waitFor(() => partDrawn(), "the bin drawn", 120000 * SLACK);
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
    await read("(() => { const s = document.getElementById('treeAddType'); s.value = [...s.options].find((o) => o.textContent.trim() === '3D parallel finishing')?.value ?? ''; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#treeAdd");
    const lib = await waitFor(() => where("dialog[open] .tp-row", "Ball nose metal 3\\.175 x 10"), "the library", 15000).catch(() => null);
    if (lib) await click("dialog[open] .tp-row", "Ball nose metal 3\\.175 x 10");
    await waitFor(() => read("!!document.querySelector('#opForm [name=pattern]')"), "the finish's form", 60000);
    await settled();
    const choices = await read("[...document.querySelector('#opForm [name=pattern]').options].map((o) => o.value)");
    check("rings: the 3D parallel finish's pattern offers rings", choices.includes("rings"), JSON.stringify(choices));
    // the pocket's surface (its floor, the dome, the filleted walls)
    const pred = "(x) => x.kind === 'surface' && /^Surface Z-1(1\\.00|0\\.50)\\.\\.-(1\\.00|0\\.50)/.test(x.label)";
    await waitFor(() => read("!!window.__marcam.state.tree.pickMesh && !!window.__marcam.state.tree.pick?.list?.length"), "rings: picking", 60000);
    await still();
    let at = await read(faceAt(pred));
    for (const vw of ["iso", "front", "back"]) {
      if (at) break;
      await read(`window.__marcam.setView('${vw}', {})`);
      await sleep(500);
      await still();
      at = await read(faceAt(pred));
    }
    if (at) {
      await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: at[0], y: at[1] });
      await S("Input.dispatchMouseEvent", { type: "mousePressed", x: at[0], y: at[1], button: "left", clickCount: 1 });
      await S("Input.dispatchMouseEvent", { type: "mouseReleased", x: at[0], y: at[1], button: "left", clickCount: 1 });
      await sleep(1200);
    }
    const idle = () => waitFor(() => read("window.__marcam.planIdle() && document.body.dataset.state !== 'busy'"), "planned", 300000 * SLACK).catch(() => {});
    await idle();
    await settled();
    const look = async () => read(`(() => { const vis = ${VISIBLE}; const st = window.__marcam.state; const s = st.tree.doc.setups.find((x) => x.id === st.tree.setup); const op = s.operations.find((o) => o.type === 'raster3d') || null; const t = [...document.querySelectorAll('#summary *')].filter((e) => vis(e)).map((e) => e.textContent.trim()); const moves = (st.result?.programs || []).reduce((n, p) => n + (p.toolpath?.points?.length || 0) / 4, 0); return { pattern: op?.pattern, faces: (op?.geometry || []).find((g) => g.kind === 'faces')?.faces?.length || op?.picks?.length || 0, moves, red: t.filter((x) => /GOUGE/.test(x)).slice(0, 2), tabs: [...document.querySelectorAll('#tabs button')].filter((b) => vis(b)).map((b) => b.textContent), error: vis(document.getElementById('error')) ? document.getElementById('error').textContent : '' }; })()`);
    const a = await look();
    await shot("rings_rows");
    check("rings: the pocket's surface picked, finished in rows, clean", a.faces >= 1 && a.moves > 100 && !a.red.length && !a.error && a.tabs.length >= 1 && a.tabs.every((x) => /OK/.test(x)), JSON.stringify(a));
    await read("(() => { const s = document.querySelector('#opForm [name=pattern]'); s.value = 'rings'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await settled();
    await idle();
    await settled();
    const b = await look();
    await read("window.__marcam.setView('iso', {})");
    await sleep(1200);
    await shot("rings_planned");
    check("rings: set to rings, planned again clean, fewer points than the rows",
      b.pattern === "rings" && b.moves > 100 && b.moves < a.moves && !b.red.length && !b.error && b.tabs.every((x) => /OK/.test(x)), JSON.stringify({ rows: a.moves, rings: b.moves, ...b }));
    await clean("kiri rings");
  }
  // ---------------------------------------------------------------- kiri drill
  // (Kiri:Moto set, K7) drilling's extras on kiri_set: a hole picked, Mark only and Dwell in the
  // form; marked: one feed down each hole, fewer points; a dwell: G4 at each hole's bottom
  if (want("kiri drill")) {
    const still = () => waitFor(async () => { const a = await read("window.__marcam.state.three.camera.position.toArray().map((x) => x.toFixed(3)).join()"); await sleep(250); return a === (await read("window.__marcam.state.three.camera.position.toArray().map((x) => x.toFixed(3)).join()")); }, "the view still", 20000).catch(() => {});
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
      await S("DOM.setFileInputFiles", { files: [join(root, "tests", "fixtures", "op_tests", "kiri_set.stl")], nodeId });
    }
    await waitFor(() => partDrawn(), "the bin drawn", 120000 * SLACK);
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
    await read("(() => { const s = document.getElementById('treeAddType'); s.value = [...s.options].find((o) => o.textContent.trim() === 'Drilling / pecking (3-axis)')?.value ?? ''; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#treeAdd");
    const lib = await waitFor(() => where("dialog[open] .tp-row", "Drill 3 x 12"), "the library", 15000).catch(() => null);
    if (lib) await click("dialog[open] .tp-row", "Drill 3 x 12");
    await waitFor(() => read("!!document.querySelector('#opForm [name=mark]')"), "the drill's form", 60000);
    await settled();
    // a hole picked
    const pred = "(x) => x.kind === 'hole' && /^Hole 4\\.00/.test(x.label)";
    await waitFor(() => read("!!window.__marcam.state.tree.pickMesh && !!window.__marcam.state.tree.pick?.list?.length"), "drill: picking", 60000);
    await still();
    let at = await read(faceAt(pred));
    for (const vw of ["top", "iso", "front"]) {
      if (at) break;
      await read(`window.__marcam.setView('${vw}', {})`);
      await sleep(500);
      await still();
      at = await read(faceAt(pred));
    }
    // (a 4 mm hole's wall is small in the whole part's view: the camera close to it, looking
    // down into it at a slant)
    for (const off of [[6, -6, 14], [6, 14, -6], [14, -6, 6], [-6, 6, 14], [-6, 14, 6], [6, 6, -14]]) {
      if (at) break;
      await read(`(() => { const t = window.__marcam.state.tree, v = window.__marcam.state.three; const target = t.pick.list.find(${pred}); if (!target) return false; const want = new Set(target.faces); const tri = t.regions.tri; const c = [0, 0, 0]; let n = 0; for (let k = 0; k < t.regions.of.length; k++) { if (!want.has(t.regions.list[t.regions.of[k]].id)) continue; for (let d = 0; d < 9; d++) c[d % 3] += tri[9 * k + d]; n += 3; } if (!n) return false; const w = t.pickMesh.localToWorld(new v.THREE.Vector3(c[0] / n, c[1] / n, c[2] / n)); v.controls.target.copy(w); v.camera.position.set(w.x + ${off[0]}, w.y + ${off[1]}, w.z + ${off[2]}); v.controls.update(); window.__marcam.kickView?.(); return true; })()`);
      await sleep(800);
      await still();
      at = await read(faceAt(pred));
    }
    if (at) {
      await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: at[0], y: at[1] });
      await S("Input.dispatchMouseEvent", { type: "mousePressed", x: at[0], y: at[1], button: "left", clickCount: 1 });
      await S("Input.dispatchMouseEvent", { type: "mouseReleased", x: at[0], y: at[1], button: "left", clickCount: 1 });
      await sleep(1200);
    }
    const idle = () => waitFor(() => read("window.__marcam.planIdle() && document.body.dataset.state !== 'busy'"), "planned", 300000 * SLACK).catch(() => {});
    await idle();
    await settled();
    const look = async () => read(`(() => { const vis = ${VISIBLE}; const st = window.__marcam.state; const s = st.tree.doc.setups.find((x) => x.id === st.tree.setup); const op = s.operations.find((o) => o.type === 'drill') || null; const t = [...document.querySelectorAll('#summary *')].filter((e) => vis(e)).map((e) => e.textContent.trim()); const fields = [...document.querySelectorAll('#opForm label')].filter((l) => { l.scrollIntoView({ block: 'center' }); return vis(l); }).map((l) => l.textContent.trim().replace(/\\s+/g, ' ')); const progs = st.result?.programs || []; const moves = progs.reduce((n, p) => n + (p.toolpath?.points?.length || 0) / 4, 0); const g4 = progs.reduce((n, p) => n + ((p.gcode || '').match(/^G4 P1\\.000?$/gm) || []).length, 0); return { points: op?.points?.length || 0, mark: op?.mark, dwell: op?.dwell, fields: fields.filter((f) => /^(mark only|dwell)/i.test(f)), moves, g4, red: t.filter((x) => /GOUGE/.test(x)).slice(0, 2), tabs: [...document.querySelectorAll('#tabs button')].filter((b) => vis(b)).map((b) => b.textContent), error: vis(document.getElementById('error')) ? document.getElementById('error').textContent : '' }; })()`);
    const a = await look();
    await shot("drill_holes");
    check("drill: a hole picked, Mark only and Dwell in the form, planned clean", a.points >= 1 && a.fields.length === 2 && a.moves > 3 && !a.red.length && !a.error && a.tabs.length >= 1 && a.tabs.every((x) => /OK/.test(x)), JSON.stringify(a));
    const setField = (name, v) => read(`(() => { const e = document.querySelector('#opForm [name=${name}]'); e.value = '${v}'; e.dispatchEvent(new Event('input', { bubbles: true })); e.dispatchEvent(new Event('change', { bubbles: true })); return true; })()`);
    await setField("mark", "0.5");
    await settled();
    await idle();
    await settled();
    const b = await look();
    check("drill: Mark only 0.5: planned again clean, fewer points (one feed down each hole)", b.mark === 0.5 && b.moves > 3 && b.moves < a.moves && !b.red.length && !b.error && b.tabs.every((x) => /OK/.test(x)), JSON.stringify({ before: a.moves, ...b }));
    await setField("mark", "0");
    await setField("dwell", "1");
    await settled();
    await idle();
    await settled();
    const c = await look();
    await shot("drill_dwell");
    check("drill: Dwell 1 s: the program holds at each hole's bottom (G4 P1)", c.dwell === 1 && c.g4 === c.points && !c.red.length && !c.error && c.tabs.every((x) => /OK/.test(x)), JSON.stringify(c));
    await clean("kiri drill");
  }
}
