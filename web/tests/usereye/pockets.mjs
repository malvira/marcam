// usereye: pockets (pocketEye) and threads: any floor, picks removed, edits while the engine answers,
// open, drafted, stepped and through pockets, thread milling, a rounded rim.
// Run by web/tests/usereye.mjs, in its order (after the views before it); the harness (the browser,
// check, shot, want, SECTION_S, the options) is ./common.mjs. The helpers it takes from the views
// before it come in `shared`, and the ones it returns go on to the views after it.

import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { sleep, waitFor } from "../harness.mjs";
import { curvedPocketsStl, floorAt, roundedFloorAt, roundedRimTriangles } from "../curved_pockets.mjs";
import { barPart, draftedPart, flatBarPart, openPart, steepPart, stepPart, stl, throughPart, turnedPart } from "../open_pockets.mjs";
import { B, RESULT_TEXT, S, SLACK, appUp, check, clean, click, drag, key, read, root, shot, type, url, viewRect, want,
  where } from "./common.mjs";

export default async function (shared) {
  const { settled, typeInto } = shared;
  // ---------------------------------------------------------------- pockets of any floor
  // (Mar: pocket operations on pockets whose floor is not flat) a block with a filleted pocket and
  // a domed one, imported; a Pocket added, the filleted one clicked on the part: the whole pocket,
  // its outline the walls', lit and in the list; planned by itself, clean, the note to finish it;
  // the domed one in a second operation; the stock simulated to the end: both cut down to their
  // floors, nothing into the part. The form as it was: no new field
  const pocketEye = async (stl, { kind = "vise", file: named = "pockets.stl" } = {}) => {
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    await click("#menuFile > summary");
    await sleep(200);
    await click("#projectNew");
    await settled();
    {
      const file = join(mkdtempSync(join(tmpdir(), "marcam-floors-")), named);
      writeFileSync(file, stl);
      const doc = await S("DOM.getDocument");
      const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#importStlFile" });
      await S("DOM.setFileInputFiles", { files: [file], nodeId });
    }
    await settled();
    await click("#tree .tree-setup.active [data-act=setup]");
    await settled();
    if (await where(`#treeDetails [data-setkind=${kind}]`)) {
      await click(`#treeDetails [data-setkind=${kind}]`);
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
    const still = () => waitFor(async () => { const a = await read("window.__marcam.state.three.camera.position.toArray().map((x) => x.toFixed(3)).join()"); await sleep(250); return a === (await read("window.__marcam.state.three.camera.position.toArray().map((x) => x.toFixed(3)).join()")); }, "the view still", 20000).catch(() => {});
    // (the part's middle and top, where it is in the setup)
    const frame = () => read("(() => { const v = window.__marcam.state.three, t = window.__marcam.state.tree; const b = new v.THREE.Box3().setFromArray(t.regions.tri); const c = b.getCenter(new v.THREE.Vector3()); return [c.x, c.y, b.max.z]; })()");
    /** Where a point of the part is on the screen, when it is what is seen there. */
    const seenAt = async ([x, y, z]) => {
      const c = await frame();
      return read(`(() => { const v = window.__marcam.state.three, t = window.__marcam.state.tree; const el = v.renderer.domElement, r = el.getBoundingClientRect(); const c = new v.THREE.Vector3(${c[0] + x}, ${c[1] + y}, ${c[2] + z}); const p = c.clone().project(v.camera); const ray = new v.THREE.Raycaster(); ray.setFromCamera(new v.THREE.Vector2(p.x, p.y), v.camera); const h = ray.intersectObject(t.pickMesh)[0]; return h && h.point.distanceTo(c) < 0.3 ? [r.left + ((p.x + 1) / 2) * r.width, r.top + ((1 - p.y) / 2) * r.height] : null; })()`);
    };
    const move = (p) => S("Input.dispatchMouseEvent", { type: "mouseMoved", x: p[0], y: p[1], buttons: 0 });
    const amber = async (tag) => {
      const img = await shot(tag);
      const [x0, y0, w, h] = await viewRect();
      let n = 0;
      for (let y = y0; y < y0 + h; y++)
        for (let x = x0; x < x0 + w; x++) {
          const [r, g, b] = img.at(x, y);
          if (r > 170 && g > 85 && g < 205 && b < 110 && r - b > 90 && r > g + 25) n++;
        }
      return { n, img, rect: [x0, y0, w, h] };
    };
    /** The pixels `lit` shows warmer than `rest`, the same view (redder and less blue): the
     * highlight as seen through what is drawn over it. Since 9095196 the selected pocket's depth
     * faces, faint blue, are drawn over the part, the amber under them blue-grey (full-27). */
    const warmer = (lit, rest) => {
      const [x0, y0, w, h] = lit.rect;
      let n = 0;
      for (let y = y0; y < y0 + h; y++)
        for (let x = x0; x < x0 + w; x++) {
          const [r1, , b1] = lit.img.at(x, y), [r0, , b0] = rest.img.at(x, y);
          if (r1 - r0 > 30 && b0 - b1 > 30) n++;
        }
      return n;
    };
    const addOp = async (name, tool, kind) => {
      await read(`(() => { const s = document.getElementById('treeAddType'); s.value = [...s.options].find((o) => o.textContent.trim() === ${JSON.stringify(name)}).value; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()`);
      await click("#treeAdd");
      const lib = await waitFor(() => where("dialog[open] .tp-row", tool), "the library", 4000).catch(() => null);
      if (lib) await click("dialog[open] .tp-row", tool);
      await waitFor(() => read(`!!window.__marcam.state.tree.pickMesh && !!window.__marcam.state.tree.pick?.mode.kinds.includes(${JSON.stringify(kind)})`), `picking for ${name}`, 60000);
      await settled();
    };
    const addPocket = () => addOp("Pocket (3-axis)", "Spiral O Metal 3\\.175 x 12", "pocket");
    /** The view turned to look down into the pockets, as a person drags it, and closer. */
    const tilt = async () => {
      const [x, y, w, h] = await viewRect();
      await drag([x + w * 0.5, y + h * 0.2], [x + w * 0.5, y + h * 0.2 + 200]);
      for (let i = 0; i < 4; i++) await S("Input.dispatchMouseEvent", { type: "mouseWheel", x: x + w / 2, y: y + h / 2, deltaX: 0, deltaY: -120 });
      await sleep(800);
      await still();
    };
    /** The pocket clicked on the part, at one of these points (from the part's middle and top). */
    const pickAt = async (name, pts) => {
      await still();
      let p = null;
      for (const q of pts) if (!p) p = await seenAt(q);
      if (!p) {
        await tilt();
        for (const q of pts) if (!p) p = await seenAt(q);
      }
      if (!p) return { label: "no point of it seen", fields: [], text: "" };
      await move([p[0] - 1, p[1]]);
      await move(p);
      await sleep(800);
      const said = await read("document.getElementById('pickInfo')?.textContent || ''");
      await shot(`${name}_hover`);
      const n0 = await read("document.querySelectorAll('#tree .tree-op').length");
      await S("Input.dispatchMouseEvent", { type: "mousePressed", x: p[0], y: p[1], button: "left", clickCount: 1 });
      await S("Input.dispatchMouseEvent", { type: "mouseReleased", x: p[0], y: p[1], button: "left", clickCount: 1 });
      await waitFor(() => read(`document.querySelectorAll('#tree .tree-op').length > ${n0}`), "in the list", 60000).catch(() => {});
      await planned();
      // its entry hovered: the pocket lit on the part
      const off = await read("(() => { const r = document.getElementById('pickInfo').getBoundingClientRect(); return [r.left + 5, r.top + r.height / 2]; })()");
      await move(off);
      await sleep(900);
      const rest = await amber(`${name}_rest`);
      const chip = await read("(() => { const e = document.querySelector('#pickChips .pick-chip'); if (!e) return null; e.scrollIntoView({ block: 'nearest' }); const r = e.getBoundingClientRect(); return [r.left + 12, r.top + r.height / 2]; })()");
      if (chip) {
        await move([chip[0] - 1, chip[1]]);
        await move(chip);
        await sleep(900);
      }
      const lit = await amber(`${name}_lit`);
      await move(off);
      await sleep(400);
      return {
        said,
        more: Math.max(lit.n - rest.n, warmer(lit, rest)),
        label: await read("document.querySelector('#pickChips .pick-chip')?.textContent.trim().replace(/[ \\n]+/g, ' ') || ''"),
        depth: await read("document.getElementById('opForm')?.elements.depth?.value"),
        fields: await read("[...document.getElementById('opForm').elements].map((e) => e.name).filter(Boolean)"),
        text: await read("document.getElementById('treeDetails').innerText"),
      };
    };
    const summary = async () => {
      const lines = [];
      for (const t of await read("[...document.querySelectorAll('#tabs button')].map((b) => b.textContent.trim())")) {
        await click("#tabs button", `^${t.replace(/[^A-Za-z0-9]/g, ".")}$`);
        await sleep(800);
        lines.push(...(await read(`${RESULT_TEXT}.split(String.fromCharCode(10)).filter((l) => /^Verifier|^Gouge check|GOUGE|^Collision|^Holder.shank|rapid/i.test(l))`)));
      }
      return lines;
    };
    const cleanLines = (l) => !l.some((x) => /^Holder\/shank collision/i.test(x)) && l.some((x) => /^Verifier: 0 issues/.test(x)) && l.filter((x) => /^Verifier/.test(x)).every((x) => /: 0 issues/.test(x)) && !l.some((x) => /GOUGE/.test(x)) && l.filter((x) => /^Gouge check/i.test(x)).every((x) => /clean|no gouge|OK|0\.00/i.test(x));
    /** The paths against the part's own height at each point, then the stock to the end. Returns the
     *  lowest the tool went left and right of the middle. */
    const finish = async (tag, height) => {
      const c0 = await frame();
      // each point of the paths against the part's own shape, worked out here (not by the engine)
      const pts = await read("(window.__marcam.state.result?.programs || []).flatMap((p) => { const q = p.toolpath.points, out = []; for (let i = 0; i < q.length / 4; i++) out.push([0, 1, 2].map((k) => +q[4 * i + k].toFixed(4))); return out; })");
      const R = 3.175 / 2;
      let worst = 0;
      const low = [0, 0];
      for (const [x, y, z] of height ? pts : []) {
        const px = x - c0[0], py = y - c0[1], pz = z - c0[2];
        if (pz >= -0.001) continue;
        for (const f of [0, 0.5, 0.99])
          for (let k = 0; k < (f ? 24 : 1); k++) {
            const t = (2 * Math.PI * k) / 24;
            worst = Math.max(worst, height(px + f * R * Math.cos(t), py + f * R * Math.sin(t)) - pz);
          }
        const half = px < 0 ? 0 : 1;
        low[half] = Math.min(low[half], pz);
      }
      if (height) check("the tool never in the part (each point of the paths against the part's own shape)", worst < 0.02 && pts.length > 500, JSON.stringify({ worst: +worst.toFixed(4), n: pts.length }));
      // the stock, to the end
      if (!(await read("[...document.querySelectorAll('.view-toggles button')].find((b) => /Simulated stock/.test(b.title))?.getAttribute('aria-pressed') === 'true'"))) await click(".view-toggles button[title^='Simulated stock']");
      await waitFor(() => read("!document.getElementById('vtPlay').disabled"), "the play button enabled", 60000 * SLACK).catch(() => {});
      await click(".view-toggles button[title^='Play']");
      await waitFor(() => read("(() => { const m = window.__marcam.machining.state; return !!m.session && m.expanded && !m.busy; })()"), "the playback", 240000 * SLACK).catch(() => {});
      await waitFor(() => where("#simEnd"), "the playback's controls", 60000 * SLACK).catch(() => {});
      if (await read("window.__marcam.machining.state.playing")) await click("#simPlay");
      await click("#simEnd");
      await waitFor(() => read("(() => { const m = window.__marcam.machining.state; return !m.busy && m.pos >= m.session.segments; })()"), "the end", 300000 * SLACK).catch(() => {});
      await sleep(2500);
      await shot(`${tag}_stock`);
      const simText = await read("document.body.innerText.split(String.fromCharCode(10)).filter((l) => /rapid|collision|gouge/i.test(l)).slice(0, 12)");
      // (GitHub's Windows runner, 12-06 and 12-07, the rotary thread: the simulated stock read 0.02 mm
      // deep or more where the toolpath's own gouge check said 0.0014: its cells, not the cut. Where the
      // engine's gouge check runs (the rotary ops), the gouge is its reading, within 0.02 mm; where it
      // does not (the pockets: no such line), the simulated stock's deepest gouge, within 0.02 mm, as it
      // always was. Either way the simulated stock says no rapid through it)
      const engineGouge = simText.find((l) => /^Gouge check: /.test(l.trim()));
      const gougeOk = engineGouge ? /^Gouge check: [0-9,]+ cut moves, deepest 0(\.0[01][0-9]*)? mm/.test(engineGouge.trim()) : simText.some((l) => /deepest gouge 0\.0[01][0-9]* mm; 0 rapid\(s\) through stock/.test(l));
      check(`simulated: no rapid through the stock, no collision (the holder's and shank's included), no gouge (${engineGouge ? "the engine's gouge check" : "the simulated stock"})`, simText.some((l) => /; 0 rapid\(s\) through stock/.test(l)) && gougeOk && !simText.some((l) => /[1-9][0-9]* collision|GOUGE:|Holder\/shank collision/i.test(l)), simText.join(" | "));
      return low;
    };
    return { addOp, addPocket, frame, pickAt, summary, cleanLines, tilt, finish, seenAt, move, planned, still };
  };
  if (want("pockets of any floor")) {
    const { addPocket, pickAt, summary, cleanLines, tilt, finish } = await pocketEye(curvedPocketsStl());
    await addPocket();
    // (on the fillet, else the floor)
    const a = await pickAt("floors_filleted", [[-25 + 10.5, 0, floorAt(-25 + 10.5, 0)], [-25, 10.5, floorAt(-25, 10.5)], [-25, 6, -6], [-25, 0, -6]]);
    check("a pocket with a filleted floor, clicked on the part: picked whole, the walls its outline", /Pocket 24\.00 x 24\.00, 6\.00 deep, curved floor/.test(a.label) && Math.abs(+a.depth - 6) < 0.01, JSON.stringify({ label: a.label, depth: a.depth }));
    check("hovered it says what it is, and its entry lights all of it on the part", /Pocket 24\.00 x 24\.00/.test(a.said) && a.more > 2000, JSON.stringify({ said: a.said, more: a.more }));
    check("the note to finish its floor is shown", /Adaptive finish|3D raster/.test(a.text), a.text.slice(-400));
    check("the form has the fields a pocket always had", !a.fields.some((n) => /floor/.test(n)) && ["depth", "step_down", "stepover", "leave_z"].every((n) => a.fields.includes(n)), a.fields.join());
    const l1 = await summary();
    check("planned by itself, clean (verifier, gouge check)", cleanLines(l1), l1.join(" | "));
    await shot("floors_filleted_planned");
    await addPocket();
    const b = await pickAt("floors_domed", [[25 + 9, 0, floorAt(25 + 9, 0)], [25, 9, floorAt(25, 9)], [25, 0, -3]]);
    check("a domed pocket with no flat floor, clicked on its dome: picked, lit", /Pocket 30\.00 x 30\.00, 6\.00 deep, curved floor/.test(b.label) && b.more > 2000, JSON.stringify({ label: b.label, more: b.more }));
    const l2 = await summary();
    check("both planned, clean", cleanLines(l2) && (await read("document.querySelectorAll('#tree .tree-op').length")) === 2, l2.join(" | "));
    await tilt();
    await shot("floors_paths");
    const low = await finish("floors", floorAt);
    check("cut to the filleted floor's flat, and round the dome's foot", Math.abs(low[0] + 6) < 0.01 && low[1] < -4, JSON.stringify(low));
    await clean("pockets of any floor");
  }
  // ---------------------------------------------------------------- a pocket's floor picked alone
  // (Mar: "pocket can't pick only the bottom face. it does the walls too"; his pick: "Click the floor
  // once for the whole cavity, again for the floor face alone, a third time to unpick") the
  // bracket's pocket: its floor clicked on the part with a pocket being picked: the pocket; again: its
  // floor face alone (cut down to the floor inside its outline, planned clean); again: nothing picked
  if (want("a pocket's floor picked alone")) {
    const { addPocket, seenAt, move, still, planned, summary, cleanLines } = await pocketEye(readFileSync(join(root, "tests", "fixtures", "picking", "bracket.stl")));
    await addPocket();
    const chips = () => read("[...document.querySelectorAll('#pickChips .pick-chip')].map((e) => e.firstChild.textContent.trim())");
    const floor = [[-18, -8, -5], [-18, 8, -5], [-6, 8, -5], [-6, -8, -5]];
    await still();
    let p = null;
    for (const q of floor) if (!p) p = await seenAt(q);
    const press = async () => {
      // (where the floor is now: the view is fitted again once a pick is planned)
      let q2 = null;
      for (const q of floor) if (!q2) q2 = await seenAt(q);
      if (q2) p = q2;
      const before = JSON.stringify(await chips());
      await move([p[0] - 1, p[1]]);
      await move(p);
      await sleep(300);
      await S("Input.dispatchMouseEvent", { type: "mousePressed", x: p[0], y: p[1], button: "left", clickCount: 1 });
      await S("Input.dispatchMouseEvent", { type: "mouseReleased", x: p[0], y: p[1], button: "left", clickCount: 1 });
      await waitFor(async () => JSON.stringify(await chips()) !== before, "the picks changed", 30000).catch(() => {});
      await planned();
      return chips();
    };
    check("a pocket's floor picked alone: its floor seen on the screen", !!p, JSON.stringify(p));
    if (p) {
      const one = await press();
      check("a pocket's floor picked alone: the floor clicked once, the whole pocket picked", one.length === 1 && /^Pocket /.test(one[0]), JSON.stringify(one));
      // (moved off and back: what lights under the pointer is what a click there takes, the floor)
      await move([p[0] + 1, p[1]]);
      await sleep(400);
      const two = await press();
      const op = await read("(() => { const st = window.__marcam.state, t = st.tree; const s = t.doc.setups.find((x) => x.id === t.setup); const o = s.operations.find((x) => x.id === t.selected); return { depth: o?.depth, top: o?.top, regions: (o?.regions || []).length, follow: !!o?.follow_floor }; })()");
      await shot("pocket_floor_alone");
      // (cut from the operation's top down to the floor's own Z, the chip's)
      const fz = +((two[0] || "").match(/^Flat face at Z(-?[\d.]+)/) || [])[1];
      check("a pocket's floor picked alone: clicked again, its floor face alone in its place, cut down to the floor and not following a floor",
        two.length === 1 && Number.isFinite(fz) && Math.abs((+op.top || 0) - +op.depth - fz) < 0.01 && !op.follow, JSON.stringify({ two, op }));
      const l = await summary();
      check("a pocket's floor picked alone: planned clean", cleanLines(l), l.join(" | "));
      const three = await press();
      check("a pocket's floor picked alone: clicked a third time, nothing picked", three.length === 0, JSON.stringify(three));
    }
    await clean("a pocket's floor picked alone");
  }
  // ---------------------------------------------------------------- every pick removed
  // (Mar: "can't delete all the picked geometries": the × on a pocket's only pick left it there, and
  // the flat face of its floor beside it) the bracket: for each kind of operation its features clicked
  // on the part (the holes by "Select all similar"), then each pick's × clicked, one after another:
  // one fewer each time, none at the end, and none again after it is planned in the background
  if (want("every pick removed")) {
    const { addOp, seenAt, move, still } = await pocketEye(readFileSync(join(root, "tests", "fixtures", "picking", "bracket.stl")));
    // (an operation whose picks are all removed is not planned: no badge)
    const planned = async () => {
      await settled();
      await waitFor(() => read("document.body.dataset.state !== 'busy' && [...document.querySelectorAll('#tree .tree-op:not(.off) .op-state')].every((e) => ['planned', 'none'].includes(e.dataset.state))"), "planned", 240000 * SLACK).catch(() => {});
      await settled();
    };
    /** The selected operation in the results: its G-code, its time, its badge; the whole's time and size. */
    const inPlan = () => read("(() => { const st = window.__marcam.state, id = st.tree.selected; const ops = (st.result?.programs || []).flatMap((p) => p.toolpath?.ops || []); const g = (st.result?.programs || []).map((p) => p.gcode || '').join(''); return { path: ops.some((o) => o.id === id), time: (st.result?.programs || []).flatMap((p) => p.time?.ops || []).some((o) => o.id === id), total: (st.result?.programs || []).reduce((a, p) => a + (p.time?.total_s || 0), 0), lines: g.split(String.fromCharCode(10)).length, badge: document.querySelector('#tree .tree-op[data-op=\"' + id + '\"] .op-state')?.dataset.state, error: (() => { const e = document.getElementById('error'); return e && e.offsetWidth ? e.textContent.trim() : ''; })() }; })()");
    const chips = () => read("[...document.querySelectorAll('#pickChips .pick-chip')].map((e) => e.firstChild.textContent)");
    const press = async (p) => {
      await move([p[0] - 1, p[1]]);
      await move(p);
      await sleep(300);
      await S("Input.dispatchMouseEvent", { type: "mousePressed", x: p[0], y: p[1], button: "left", clickCount: 1 });
      await S("Input.dispatchMouseEvent", { type: "mouseReleased", x: p[0], y: p[1], button: "left", clickCount: 1 });
    };
    const clickOn = async (pts) => {
      await still();
      let p = null;
      for (const q of pts) if (!p) p = await seenAt(q);
      if (!p) return false;
      const n = (await chips()).length;
      await press(p);
      const came = await waitFor(async () => (await chips()).length > n, "the pick in the list", 30000).then(() => true, () => false);
      await planned();
      return came;
    };
    // (from the bracket's middle and top: the pocket's floor, the top, a through hole's wall)
    const floor = [[-18, -8, -5], [-18, 8, -5], [-6, 8, -5], [-6, -8, -5]];
    const top = [[4, 0, 0], [4, 5, 0], [22, 0, 0]];
    const hole = [];
    for (const [x, y] of [[10, -12], [22, -12], [10, 12], [22, 12]]) for (const z of [-0.6, -1.2, -2]) for (let k = 0; k < 16; k++) hole.push([x + 2.48 * Math.cos((k * Math.PI) / 8), y + 2.48 * Math.sin((k * Math.PI) / 8), z]);
    const flat = "Spiral O Metal 3\\.175 x 12";
    for (const [name, tool, kind, clicks, similar] of [
      ["Pocket (3-axis)", flat, "pocket", [floor], false],
      ["Pocket (3-axis)", flat, "pocket", [floor, top], false],
      ["Facing (3-axis)", flat, "flat_face", [top], false],
      ["2D contour (3-axis)", flat, "edge_loop", [top], false],
      ["Drilling / pecking (3-axis)", flat, "hole", [hole], true],
      ["3D parallel finishing", "Ball nose 3\\.175 x 22", "surface", [top, floor], false],
    ]) {
      const n0 = await read("document.querySelectorAll('#tree .tree-op').length");
      await addOp(name, tool, kind);
      const what = `${name}, ${clicks.length} clicked${similar ? ", all similar" : ""}`;
      let ok = true;
      for (const pts of clicks) ok = (await clickOn(pts)) && ok;
      if (similar) {
        await click("#pickSimilar");
        await sleep(600);
        await planned();
      }
      const got = await chips();
      const tag = `unpick_${kind}_${clicks.length}`;
      await shot(`${tag}_picked`);
      check(`every pick removed (${what}): picked, in the list`, ok && got.length >= Math.max(clicks.length, similar ? 2 : 1) && (await read("document.querySelectorAll('#tree .tree-op').length")) === n0 + 1, JSON.stringify(got));
      const was = await inPlan();
      const counts = [];
      for (let left = got.length; left > 0 && counts.length < 12; left = (await chips()).length) {
        const p = await read("(() => { const b = document.querySelector('#pickChips [data-unpick]'); b.scrollIntoView({ block: 'nearest' }); const r = b.getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2]; })()");
        await press(p);
        await waitFor(async () => (await chips()).length !== left, "the pick gone", 10000).catch(() => {});
        await sleep(600);
        await planned();
        counts.push((await chips()).length);
      }
      await sleep(2500);
      await planned();
      const end = { chips: await chips(), info: await read("document.getElementById('pickInfo')?.textContent || ''"), none: await read("(() => { const e = document.getElementById('pickNone'); if (!e) return ''; e.scrollIntoView({ block: 'nearest' }); return e.textContent; })()") };
      await shot(`${tag}_none`);
      check(`every pick removed (${what}): each × takes one, none left, none back after it is planned`, counts.every((c, i) => c === got.length - 1 - i) && counts.length === got.length && !end.chips.length && !/picked/.test(end.info) && /^Nothing picked/.test(end.none), JSON.stringify({ got, counts, end }));
      // (Mar) and it is not planned any more: no path, no time, no G-code of it; those that need no pick
      // work on the whole part again
      const now = await inPlan();
      const needs = /^(Pocket|2D contour|Drilling)/.test(name);
      check(`every pick removed (${what}): ${needs ? "not planned: no toolpath, no G-code, no time of it" : "planned on the whole part"}`, was.path && was.time && (needs ? !now.path && !now.time && now.badge === "none" && now.lines < was.lines && now.total < was.total && !/meanwhile/.test(end.none) : now.path && now.badge === "planned") && !now.error, JSON.stringify({ was, now }));
      // another operation selected, and this one again: still none
      await click("#tree [data-act=stock]");
      await settled();
      await read("(() => { const l = document.querySelectorAll('#tree .tree-op [data-act=select]'); l[l.length - 1].scrollIntoView({ block: 'nearest' }); return true; })()");
      const row = await read("(() => { const l = document.querySelectorAll('#tree .tree-op [data-act=select]'); const r = l[l.length - 1].getBoundingClientRect(); return [r.left + 20, r.top + r.height / 2]; })()");
      await press(row);
      await settled();
      await sleep(800);
      const again = await chips();
      check(`every pick removed (${what}): selected again: still none`, !again.length, JSON.stringify(again));
      if (name === "Pocket (3-axis)" && clicks.length === 1) {
        // saved to a file and opened again: still none, still not planned
        const text = await read("JSON.stringify({ format: 'marcam-project', version: 1, project: JSON.parse(document.getElementById('job').value), meshes: {} })");
        const p = JSON.parse(text);
        const id = await read("window.__marcam.state.tree.selected");
        check("every pick removed: kept so in the project", JSON.stringify(p.project.setups[0].operations.find((o) => o.id === id).picks) === "[]", text.slice(0, 0));
        p.meshes[p.project.models[0].file] = readFileSync(join(root, "tests", "fixtures", "picking", "bracket.stl")).toString("base64");
        const file = join(mkdtempSync(join(tmpdir(), "marcam-unpick-")), "cleared.marcam.json");
        writeFileSync(file, JSON.stringify(p));
        const doc = await S("DOM.getDocument");
        const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
        await S("DOM.setFileInputFiles", { files: [file], nodeId });
        await sleep(2500);
        await planned();
        await press(await read("(() => { const l = document.querySelectorAll('#tree .tree-op [data-act=select]'); const e = l[l.length - 1]; e.scrollIntoView({ block: 'nearest' }); const r = e.getBoundingClientRect(); return [r.left + 20, r.top + r.height / 2]; })()"));
        await settled();
        await sleep(1500);
        const back = await inPlan();
        check("every pick removed: saved and opened again: none, not planned", !(await chips()).length && !back.path && !back.time && back.badge === "none" && !back.error, JSON.stringify({ back, chips: await chips() }));
        // picked again: planned again as it was
        const re = await clickOn(floor);
        const then = await inPlan();
        check("every pick removed: picked again: planned again, as it was", re && then.path && then.time && then.badge === "planned" && Math.abs(then.lines - was.lines) <= 2, JSON.stringify({ was, then }));
      }
    }
  }
  // ---------------------------------------------------------------- edits made while the engine answers
  // (the project is brought back from the engine after every edit, and while a plan holds the engine, a
  // question about the part waits behind it: an edit made meanwhile, and the project's replacement by the
  // edit's own check, both happen before the answer. Whatever was read from the project before the question
  // was asked is then of a project that was dropped, and what is written to it is lost.) A slow call
  // is made by the page's `callBusy` knob (the worker holds the call a few seconds before it runs); the edit
  // is injected as the call is seen waiting, the way a handle in the 3D view makes one (`tree.edit`), and
  // the check says the project was replaced meanwhile (else the case proves nothing)
  if (want("edits made while the engine answers")) {
    const bracket = readFileSync(join(root, "tests", "fixtures", "picking", "bracket.stl"));
    const { addOp, seenAt, move, planned, still } = await pocketEye(bracket);
    const flat = "Spiral O Metal 3\\.175 x 12";
    const mv = [3, 6, -4];
        const press = async (p) => {
      await move([p[0] - 1, p[1]]);
      await move(p);
      await sleep(300);
      await S("Input.dispatchMouseEvent", { type: "mousePressed", x: p[0], y: p[1], button: "left", clickCount: 1 });
      await S("Input.dispatchMouseEvent", { type: "mouseReleased", x: p[0], y: p[1], button: "left", clickCount: 1 });
    };
    const chips = () => read("[...document.querySelectorAll('#pickChips .pick-chip')].length");
    const job = () => read("JSON.parse(document.getElementById('job').value)");
    // the selected operation as the project has it (what is written to the editor)
    const opNow = () => read("(() => { const d = JSON.parse(document.getElementById('job').value); const T = window.__marcam.state.tree; const x = d.setups.find((y) => y.id === T.setup); const o = x?.operations.find((y) => y.id === T.selected); return o ? { id: o.id, type: o.type, name: o.name || null, points: o.points || null, picks: (o.picks || []).length, error: o.error || null } : null; })()");
    // the next call `cmd` is held `ms` ms by its worker
    const hold = (cmd, ms = 8000) => read(`(() => { window.__marcam.callBusy[${JSON.stringify(cmd)}] = ${ms}; return true; })()`);
    // the edit `editJs` (the body of a function of `doc`, answering the Undo label) made once the call
    // `cmd` is seen waiting; the knob let go then (a call made again is not held); said: whether it was
    // seen, and whether the project was replaced by its own check while the call still waited
    const inject = (cmd, editJs) => read(`(() => { const M = window.__marcam; const T = M.state.tree; const t0 = Date.now(); const r = (window.__race = { seen: false, replaced: false, done: false, log: [] }); const lg = (x) => r.log.push([Date.now() - t0, x, M.inFlight().map((p) => p.cmd + ':' + p.worker + ':' + p.s).join(' ')]); const doc0 = T.doc; const tick = () => { const on = M.inFlight().some((p) => p.cmd === ${JSON.stringify(cmd)}); if (on && !r.seen) { r.seen = true; lg('seen'); M.callBusy[${JSON.stringify(cmd)}] = 0; M.tree.edit((doc) => { ${editJs} }); } else if (on && T.doc !== doc0 && !r.replaced) { r.replaced = true; lg('replaced'); } if (r.seen && !on) { r.done = true; lg('done'); return; } if (Date.now() - t0 < 90000) setTimeout(tick, 10); else r.done = true; }; tick(); return true; })()`);
    const answered = async () => {
      await waitFor(() => read("window.__race?.done === true"), "the held call answered", 120000 * SLACK);
      await settled();
      await planned();
      return read("window.__race");
    };
    const renameJs = (to) => `const T = window.__marcam.state.tree; const x = doc.setups.find((y) => y.id === T.setup); const o = x.operations.find((y) => y.id === T.selected); o.name = ${JSON.stringify(to)}; return 'Renamed.';`;
    const clickOn = async (pts) => {
      await still();
      let p = null;
      for (const q of pts) if (!p) p = await seenAt(q);
      if (!p) return false;
      const n = await chips();
      await press(p);
      const came = await waitFor(async () => (await chips()) !== n, "the pick in the list", 30000).then(() => true, () => false);
      await planned();
      return came;
    };
    // the bracket's holes, 5 mm: from the part's middle and top
    const hole = [];
    for (const [x, y] of [[10, -12], [22, -12], [10, 12], [22, 12]]) for (const z of [-0.6, -1.2, -2]) for (let k = 0; k < 16; k++) hole.push([x + 2.48 * Math.cos((k * Math.PI) / 8), y + 2.48 * Math.sin((k * Math.PI) / 8), z]);
    const one = [];
    for (const z of [-0.6, -1.2, -2]) for (let k = 0; k < 16; k++) one.push([10 + 2.48 * Math.cos((k * Math.PI) / 8), -12 + 2.48 * Math.sin((k * Math.PI) / 8), z]);
    const drill = async () => {
      await addOp("Drilling / pecking (3-axis)", flat, "hole");
      return clickOn(hole);
    };
    await drill();
    await click("#pickSimilar");
    await sleep(600);
    await planned();
    const n4 = await chips();
    const before = await opNow();
    check("edits while the engine answers: the drilling, its holes picked (all alike)", n4 >= 2 && before?.type === "drill" && before.picks === n4 && before.points?.length === n4, JSON.stringify({ n4, before }));
    // ---- a hole clicked off, the operation renamed meanwhile (the pick itself is written by the rename's
    // edit, from the project in memory: it is what the pick fills in, the points, that was lost)
    {
      await hold("applyPicks");
      await still();
      let p = null;
      for (const q of one) if (!p) p = await seenAt(q);
      await press(p);
      await inject("applyPicks", renameJs("RACE5"));
      const race = await answered();
      const after = await opNow();
      check("a pick made while the operation is renamed: the rename was made with the pick's one call waiting, the project replaced meanwhile (the check is valid)", race.seen && race.replaced, JSON.stringify(race));
      check("a pick made while the operation is renamed: the pick is in the operation with what it fills in (one hole fewer), and the new name kept", after?.picks === n4 - 1 && after.points?.length === n4 - 1 && after.name === "RACE5", JSON.stringify({ before, after }));
    }
    // ---- a pick removed from the Geometry list, the operation renamed meanwhile
    {
      await S("Input.dispatchKeyEvent", { type: "keyDown", key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 });
      await S("Input.dispatchKeyEvent", { type: "keyUp", key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 });
      await settled();
      // (the operation selected again: its Geometry list is there while the picking waits for its features, held here)
      await hold("pickables", 7000);
      await click("#tree .tree-op .tree-label", "RACE5|Drilling");
      await waitFor(() => read("document.querySelectorAll('#geometryList [data-ungeom]').length > 0"), "the Geometry list", 60000);
      await waitFor(() => read("!window.__marcam.inFlight().some((p) => p.cmd === 'resolvePicks')"), "no overlay call waiting", 60000);
      await read("(() => { window.__marcam.callBusy.pickables = 0; return true; })()");
      const b = await opNow();
      await hold("resolvePicks", 3000);
      const at = await read("(() => { const b = document.querySelector('#geometryList [data-ungeom=\"0\"]'); b.scrollIntoView({ block: 'nearest' }); const r = b.getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2]; })()");
      await press(at);
      await inject("resolvePicks", renameJs("RACE1"));
      const race = await answered();
      const a = await opNow();
      check("a pick removed while the operation is renamed: the rename was made with the removal's call waiting, the project replaced meanwhile (the check is valid)", race.seen && race.replaced, JSON.stringify(race));
      check("a pick removed while the operation is renamed: removed, and the new name kept", a?.picks === b.picks - 1 && a.points?.length === b.points.length - 1 && a.name === "RACE1", JSON.stringify({ b, a }));
    }
    // ---- a drilling made a bore ("Bore instead"), the operation renamed meanwhile
    {
      await addOp("Drilling / pecking (3-axis)", flat, "hole");
      const came = await clickOn(one);
      await waitFor(() => read("!!document.getElementById('boreInstead')"), "the Bore instead button", 30000).catch(() => {});
      const b = await opNow();
      await hold("opDefaults");
      await click("#boreInstead");
      await inject("opDefaults", renameJs("RACE2"));
      const race = await answered();
      const a = await opNow();
      check("a drilling made a bore while the operation is renamed: the rename was made with the bore's call waiting, the project replaced meanwhile (the check is valid)", came && race.seen && race.replaced, JSON.stringify({ came, race }));
      check("a drilling made a bore while the operation is renamed: it is a bore, of the holes picked, with the new name", a?.type === "bore" && a.id === b.id && a.name === "RACE2" && a.points?.length === 1, JSON.stringify({ b, a }));
    }
    // ---- the operation copied to another setup (Ctrl+drag), renamed meanwhile
    const setups = async () => (await job()).setups.map((x) => ({ id: x.id, name: x.name || null, ops: x.operations.map((o) => ({ id: o.id, name: o.name || null, picks: (o.picks || []).length, error: o.error || null })), stock: x.stock?.shape }));
    const pickSel = (id, v) => read(`(() => { const s = document.getElementById('${id}'); s.value = [...s.options].find((o) => o.value === '${v}')?.value ?? ''; s.dispatchEvent(new Event('change', { bubbles: true })); return s.value; })()`);
    {
      const s0 = (await setups())[0];
      const src = s0.ops.find((o) => o.picks > 0 && /^RACE1$/.test(o.name || ""));
      await click("#tree .tree-setup.active [data-act=setup]");
      await settled();
      await pickSel("treeAddKind", "vise");
      await pickSel("treeAddFrom", "carry");
      await click("#treeAddSetup");
      await settled();
      await waitFor(async () => (await setups()).length === 2, "the second setup", 60000);
      const two = await setups();
      await click(`#tree .tree-setup[data-setup="${two[0].id}"] [data-act=setup]`);
      await settled();
      await click(`#tree .tree-op[data-op="${src.id}"] .tree-label`);
      await settled();
      await hold("resolvePicks");
      await read(`(() => { const from = document.querySelector('#tree .tree-op[data-op="${src.id}"]'); const dt = new DataTransfer(); from.dispatchEvent(new DragEvent('dragstart', { bubbles: true, dataTransfer: dt })); const to = document.querySelector('#tree .tree-setup[data-setup="${two[1].id}"] .tree-setuphead .tree-label'); to.dispatchEvent(new DragEvent('drop', { bubbles: true, cancelable: true, dataTransfer: dt, ctrlKey: true })); return true; })()`);
      await inject("resolvePicks", renameJs("RACE4"));
      const race = await answered();
      const now = await setups();
      const copy = now[1].ops.find((o) => / copy$/.test(o.name || ""));
      check("an operation copied to another setup while it is renamed: the rename was made with the copy's call waiting, the project replaced meanwhile (the check is valid)", !!src && race.seen && race.replaced, JSON.stringify({ src, race }));
      check("an operation copied to another setup while it is renamed: the copy is in the other setup, made from the operation as renamed, the rename kept", !!copy && copy.name === "RACE4 copy" && now[0].ops.find((o) => o.id === src.id)?.name === "RACE4", JSON.stringify(now));
    }
    // ---- the second setup's stock made a block while its setup is renamed
    {
      const two = await setups();
      await click(`#tree .tree-setup[data-setup="${two[1].id}"] [data-act=stock]`);
      await settled();
      await waitFor(() => read("!!document.getElementById('stType')"), "the Stock pane", 30000);
      const was = (await setups())[1].stock;
      await hold("setupFrame");
      await pickSel("stType", "block");
      await inject("setupFrame", "const T = window.__marcam.state.tree; const x = doc.setups.find((y) => y.id === T.setup); x.name = 'RACE3'; return 'Renamed.';");
      const race = await answered();
      const d = await job();
      const x = d.setups[1];
      check("a stock's type changed while its setup is renamed: the rename was made with the box's call waiting, the project replaced meanwhile (the check is valid)", race.seen && race.replaced && was === "from_previous", JSON.stringify({ was, race }));
      check("a stock's type changed while its setup is renamed: the stock is the block, the incoming stock's box, the new name kept", x.name === "RACE3" && x.stock?.shape === "box" && Array.isArray(x.stock.min) && x.stock.max[2] > x.stock.min[2], JSON.stringify({ name: x.name, stock: x.stock }));
    }
    // ---- File in inches: the picks of both setups (the second shares the part's file) found again on the scaled part
    {
      const picked = () => read("(() => { const d = JSON.parse(document.getElementById('job').value); return d.setups.slice(1).flatMap((s) => s.operations.filter((o) => (o.picks || []).length && o.points?.length > 1).map((o) => { const a = o.points[0], b = o.points[o.points.length - 1]; return { setup: s.id, op: o.id, picks: o.picks.length, error: o.error || null, points: o.points, span: Math.hypot(a[0] - b[0], a[1] - b[1], (a[2] || 0) - (b[2] || 0)) }; })); })()");
      // (the second setup uses the first one's model itself, as a part shared by id is: its translate moves with it)
      await read("(() => { window.__marcam.tree.edit((doc) => { const own = doc.setups[0].part[0]; doc.models = doc.models.filter((m) => m.id !== doc.setups[1].part[0]); doc.setups[1].part = [own]; return 'Shared part.'; }); return true; })()");
      await settled();
      await planned();
      const was = await picked();
      const both = new Set(was.map((x) => x.setup)).size;
      const first = (await setups())[0].id;
      await click(`#tree .tree-setup[data-setup="${first}"] [data-act=setup]`);
      await settled();
      await click(`#tree .tree-setup[data-setup="${first}"] [data-act=part]`);
      await waitFor(() => where("#ptInch"), "the Part pane", 30000);
      await click("#ptInch");
      // (a uniform scale maps every face to one: the pick follows, its points the old ones 25.4 times further out)
      const landed = (n) => n.length === 1 && n[0].picks === was[0].picks && !n[0].error && n[0].points.length === was[0].points.length && n[0].points.every((q, i) => q.every((v, k) => Math.abs(v - was[0].points[i][k] * 25.4) < 0.01));
      await waitFor(async () => landed(await picked()), "the picks followed onto the scaled part", 240000 * SLACK).catch(() => {});
      await sleep(1500);
      const now = await picked();
      check("File in inches with a pick in a second setup sharing the part: the second setup has a pick to follow (the check is valid)", both === 1 && was[0].picks > 1 && !was[0].error, JSON.stringify(was));
      check("File in inches with a pick in a second setup sharing the part: the drill keeps its picks with no error, its points the old ones x25.4", landed(now), JSON.stringify({ was, now }));
    }
    await S("Page.navigate", { url });
    await appUp();
  }
  // ---------------------------------------------------------------- the part scaled while the project is edited
  // (File in inches re-makes the setup: the engine is asked for every operation's defaults, and the answer is
  // written over the project as it was read before. An edit made while the engine answers, held here by the
  // page's `callBusy` knob, was lost.) The rename is injected once the call is seen waiting, and the check says
  // the project was replaced meanwhile (else the case proves nothing)
  if (want("edits made while the engine answers, the part scaled")) {
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; const s = document.getElementById('example'); s.value = 'plate'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#loadExample");
    await waitFor(() => read("document.getElementById('meshInfo').textContent.includes('dome.stl')"), "the plate", 60000 * SLACK);
    await waitFor(() => read("document.body.dataset.state !== 'busy'"), "the app at rest", 120000).catch(() => {});
    await sleep(2500);
    await waitFor(() => where("#tree .tree-setup.active [data-act=part]"), "the setup row", 60000 * SLACK);
    await click("#tree .tree-setup.active [data-act=part]");
    await waitFor(() => where("#ptInch"), "the Part pane", 30000);
    const sizeOf = () => read("(() => { const M = window.__marcam; const d = JSON.parse(document.getElementById('job').value); return { name: d.setups.find((x) => x.id === M.state.tree.setup)?.name || null, ops: d.setups.reduce((n, x) => n + x.operations.length, 0), mesh: M.state.mesh?.length ?? 0, info: document.getElementById('meshInfo').textContent, error: document.getElementById('error').textContent }; })()");
    const was = await sizeOf();
    await read("(() => { window.__marcam.callBusy.opDefaults = 8000; const M = window.__marcam; const T = M.state.tree; const t0 = Date.now(); const r = (window.__race = { seen: false, replaced: false, done: false }); const doc0 = T.doc; const tick = () => { const on = M.inFlight().some((p) => p.cmd === 'opDefaults'); if (on && !r.seen) { r.seen = true; M.callBusy.opDefaults = 0; M.tree.edit((doc) => { doc.setups.find((y) => y.id === T.setup).name = 'RACE6'; return 'Renamed.'; }); } else if (on && T.doc !== doc0) r.replaced = true; if (r.seen && !on) { r.done = true; return; } if (Date.now() - t0 < 90000) setTimeout(tick, 10); else r.done = true; }; tick(); return true; })()");
    await click("#ptInch");
    await waitFor(() => read("window.__race?.done === true"), "the held call answered", 120000 * SLACK);
    // (the engine asked again, as the project was edited meanwhile: behind the plan that edit set off)
    await waitFor(async () => (await sizeOf()).info !== was.info, "the part scaled", 240000 * SLACK).catch(() => {});
    await sleep(1500);
    const race = await read("window.__race");
    const now = await sizeOf();
    check("the part scaled while the setup is renamed: the rename was made with the engine's call waiting, the project replaced meanwhile (the check is valid)", was.ops > 0 && race.seen && race.replaced, JSON.stringify({ was, race }));
    check("the part scaled while the setup is renamed: the part is 25.4 times bigger, and the new name kept", now.name === "RACE6" && now.mesh > 0 && /304\.80 x 304\.80 x 101\.60/.test(now.info), JSON.stringify({ was, now }));
    // (a part 25.4 times bigger is too much to simulate: the red bar says so, and nothing else)
    check("the part scaled while the setup is renamed: the red bar says only that the plan is too big", now.error === "" || /too much to simulate/.test(now.error), now.error);
    // Ctrl+Z on "in inches": the part as it was with the setup as renamed, not a scaled part on a setup that was not scaled
    await key("z", 2);
    await waitFor(async () => (await sizeOf()).mesh === was.mesh && !/304\.80/.test((await sizeOf()).info), "the part as it was", 120000 * SLACK).catch(() => {});
    await sleep(2500);
    const back = await sizeOf();
    check("the part scaled while the setup is renamed: Ctrl+Z gives the part as it was, the new name kept", back.mesh === was.mesh && !/304\.80/.test(back.info) && back.name === "RACE6", JSON.stringify({ was, back }));
    await clean("the part scaled while the project is edited");
  }
  // ---------------------------------------------------------------- the model replaced while the project is edited
  // (Replace model asks the engine to find the picks again on the new part, and wrote the project it had read
  // before asking: an edit made meanwhile was lost. The rename is made once the engine's call is seen waiting.)
  if (want("edits made while the engine answers, the model replaced")) {
    const bracket = readFileSync(join(root, "tests", "fixtures", "picking", "bracket.stl"));
    await pocketEye(bracket);
    const jobNow = () => read("(() => { const M = window.__marcam; const d = JSON.parse(document.getElementById('job').value); return { name: d.setups.find((x) => x.id === M.state.tree.setup)?.name || null, files: d.models.map((m) => m.file) }; })()");
    const was = await jobNow();
    await read("(() => { window.__marcam.callBusy.replaceModel = 8000; const M = window.__marcam; const T = M.state.tree; const t0 = Date.now(); const r = (window.__race = { seen: false, replaced: false, done: false }); const doc0 = T.doc; const tick = () => { const on = M.inFlight().some((p) => p.cmd === 'replaceModel'); if (on && !r.seen) { r.seen = true; M.callBusy.replaceModel = 0; M.tree.edit((doc) => { doc.setups.find((y) => y.id === T.setup).name = 'RACE7'; return 'Renamed.'; }); } else if (on && T.doc !== doc0) r.replaced = true; if (r.seen && !on) { r.done = true; return; } if (Date.now() - t0 < 90000) setTimeout(tick, 10); else r.done = true; }; tick(); return true; })()");
    await read(`(() => { const b = Uint8Array.from(atob(${JSON.stringify(bracket.toString("base64"))}), (c) => c.charCodeAt(0)); window.__replaced = window.__marcam.project.replaceModel(new File([b], 'bracket_two.stl')); return true; })()`);
    await waitFor(() => read("window.__race?.done === true"), "the held call answered", 120000 * SLACK);
    await read("window.__replaced");
    await sleep(1500);
    await settled();
    const race = await read("window.__race");
    const now = await jobNow();
    check("the model replaced while the setup is renamed: the rename was made with the engine's call waiting, the project replaced meanwhile (the check is valid)", race.seen && race.replaced, JSON.stringify({ was, race }));
    check("the model replaced while the setup is renamed: the new part is in the project, and the new name kept", now.name === "RACE7" && now.files.some((f) => /bracket_two/.test(f)), JSON.stringify({ was, now }));
    // Ctrl+Z: the model as it was, the rename kept
    await key("z", 2);
    await waitFor(async () => (await jobNow()).files.every((f) => !/bracket_two/.test(f)), "the model as it was", 60000 * SLACK).catch(() => {});
    await sleep(1500);
    const back = await jobNow();
    check("the model replaced while the setup is renamed: Ctrl+Z gives the model as it was, the new name kept", back.name === "RACE7" && back.files.every((f) => !/bracket_two/.test(f)), JSON.stringify({ was, back }));
    await clean("the model replaced while the project is edited");
  }
  // ---------------------------------------------------------------- the part imported while the project is edited
  // (Import re-makes the setups with the engine's answers, written over the project it had read before: an edit
  // made meanwhile would be lost. It is refused instead, nothing written and the part as it was, and says so.)
  if (want("edits made while the engine answers, the part imported")) {
    const bracket = readFileSync(join(root, "tests", "fixtures", "picking", "bracket.stl"));
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; const s = document.getElementById('example'); s.value = 'plate'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#loadExample");
    await waitFor(() => read("document.getElementById('meshInfo').textContent.includes('dome.stl')"), "the plate", 60000 * SLACK);
    await waitFor(() => read("document.body.dataset.state !== 'busy'"), "the app at rest", 120000).catch(() => {});
    await sleep(2500);
    const stateOf = () => read("(() => { const M = window.__marcam; const d = JSON.parse(document.getElementById('job').value); return { name: d.setups.find((x) => x.id === M.state.tree.setup)?.name || null, ops: d.setups.reduce((n, x) => n + x.operations.length, 0), files: d.models.map((m) => m.file), mesh: M.state.mesh?.length ?? 0, error: document.getElementById('error').textContent }; })()");
    const was = await stateOf();
    await read("(() => { window.__marcam.callBusy.opDefaults = 8000; const M = window.__marcam; const T = M.state.tree; const t0 = Date.now(); const r = (window.__race = { seen: false, replaced: false, done: false }); const doc0 = T.doc; const tick = () => { const on = M.inFlight().some((p) => p.cmd === 'opDefaults'); if (on && !r.seen) { r.seen = true; M.callBusy.opDefaults = 0; M.tree.edit((doc) => { doc.setups.find((y) => y.id === T.setup).name = 'RACE8'; return 'Renamed.'; }); } else if (on && T.doc !== doc0) r.replaced = true; if (r.seen && !on) { r.done = true; return; } if (Date.now() - t0 < 90000) setTimeout(tick, 10); else r.done = true; }; tick(); return true; })()");
    await read(`(() => { const b = Uint8Array.from(atob(${JSON.stringify(bracket.toString("base64"))}), (c) => c.charCodeAt(0)); window.__imported = window.__marcam.project.importMesh(new File([b], 'bracket_three.stl')); return true; })()`);
    await waitFor(() => read("window.__race?.done === true"), "the held call answered", 120000 * SLACK);
    await read("window.__imported");
    await sleep(1500);
    await settled();
    const race = await read("window.__race");
    const now = await stateOf();
    check("the part imported while the setup is renamed: the rename was made with the engine's call waiting, the project replaced meanwhile (the check is valid)", was.ops > 0 && race.seen && race.replaced, JSON.stringify({ was, race }));
    check("the part imported while the setup is renamed: nothing was written, the rename and the part as they were, and it says so", now.name === "RACE8" && now.mesh === was.mesh && now.files.every((f) => !/bracket_three/.test(f)) && /changed while the engine answered; nothing was done/.test(now.error), JSON.stringify({ was, now }));
    // (the history keeps the part as it was too: Ctrl+Z goes back one edit, to the plate before the rename)
    await key("z", 2);
    await sleep(2500);
    const undone = await stateOf();
    check("the part imported while the setup is renamed: Ctrl+Z after the refusal goes back over the rename only, the part still the plate's", undone.mesh === was.mesh && undone.files.every((f) => !/bracket_three/.test(f)), JSON.stringify({ was, undone }));
    // (not clean(): the red bar holds the refusal, which is what it must say and nothing else)
    check("the part imported while the setup is renamed: the red bar says only that the import was refused", undone.error === "Import: the project was changed while the engine answered; nothing was done, try again", JSON.stringify({ error: undone.error }));
  }
  // ---------------------------------------------------------------- picks on roughing and waterlines
  // (the page offers picks on both: a roughing with one failed to plan, a waterline cut everything)
  // the bracket: a hole's wall picked for a waterline, the pocket's floor for a 3D roughing: planned,
  // cutting there and nowhere else
  if (want("picks on a 3D roughing and a waterline")) {
    const { addOp, seenAt, move, planned, still, tilt } = await pocketEye(readFileSync(join(root, "tests", "fixtures", "picking", "bracket.stl")));
    const holes = [[10, -12], [22, -12], [10, 12], [22, 12]];
    const wall = [];
    for (const [x, y] of holes) for (const z of [-0.6, -1.2, -2]) for (let k = 0; k < 16; k++) wall.push([x + 2.48 * Math.cos((k * Math.PI) / 8), y + 2.48 * Math.sin((k * Math.PI) / 8), z]);
    // (the last operation's feed moves below the part's top, from its middle)
    const cuts = async () => {
      if (!(await read("!!window.__marcam.state.tree.regions?.tri"))) return [];
      const c = await frameOf();
      const g = await read("(window.__marcam.state.result?.programs || []).slice(-1)[0]?.toolpath.points ? (() => { const q = window.__marcam.state.result.programs.slice(-1)[0].toolpath.points, out = []; for (let i = 0; i < q.length / 4; i++) if (q[4 * i + 2] < -0.3) out.push([q[4 * i], q[4 * i + 1], q[4 * i + 2]]); return out; })() : []");
      return g.map(([x, y, z]) => [x - c[0], y - c[1], z - c[2]]);
    };
    const frameOf = () => read("(() => { const v = window.__marcam.state.three, t = window.__marcam.state.tree; const b = new v.THREE.Box3().setFromArray(t.regions.tri); const c = b.getCenter(new v.THREE.Vector3()); return [c.x, c.y, b.max.z]; })()");
    await still();
    for (const [name, tool, pts, inside] of [
      ["3D waterline finishing", "Ball nose 3\.175 x 22", wall, (p) => holes.some(([x, y]) => Math.hypot(p[0] - x, p[1] - y) < 2.5)],
      ["3D roughing", "Spiral O Metal 3\.175 x 12", [[-18, -8, -5], [-18, 8, -5], [-6, 8, -5], [-6, -8, -5]], (p) => p[0] < 3 && Math.abs(p[1]) < 17],
    ]) {
      // (the operations share a program: what was there before this one is left out)
      const there = new Set((await cuts()).map(String));
      await addOp(name, tool, "surface");
      await planned();
      const own = async () => (await cuts()).filter((q) => !there.has(String(q)));
      const before = await own();
      await still();
      let p = null;
      for (const q of pts) if (!p) p = await seenAt(q);
      if (!p) {
        await tilt();
        for (const q of pts) if (!p) p = await seenAt(q);
      }
      if (p) {
        await move([p[0] - 1, p[1]]);
        await move(p);
        await sleep(400);
        await S("Input.dispatchMouseEvent", { type: "mousePressed", x: p[0], y: p[1], button: "left", clickCount: 1 });
        await S("Input.dispatchMouseEvent", { type: "mouseReleased", x: p[0], y: p[1], button: "left", clickCount: 1 });
        await waitFor(() => read("document.querySelectorAll('#pickChips .pick-chip').length > 0"), "the pick in the list", 30000).catch(() => {});
        await sleep(600);
        await planned();
      }
      const after = await own();
      const st = await read("({ chips: [...document.querySelectorAll('#pickChips .pick-chip')].map((e) => e.firstChild.textContent), badges: [...document.querySelectorAll('#tree .tree-op .op-state')].map((e) => e.dataset.state) })");
      check(`${name}: a pick on the part limits it, planned`, !!p && st.chips.length === 1 && st.badges.every((b) => b === "planned") && before.some((q) => !inside(q)) && after.length > 10 && after.every(inside), JSON.stringify({ st, before: before.length, after: after.length, out: after.filter((q) => !inside(q)).slice(0, 3) }));
      await shot(`picks_${name.split(" ").slice(1).join("_")}`);
    }
    await clean("picks on a 3D roughing and a waterline");
  }
  // ---------------------------------------------------------------- pockets open at the side
  // (Mar: the list of pockets not handled yet) a slot open at both ends, its bottom round, and a notch
  // in a side, flat: each clicked on the part, picked whole, lit, planned by itself past the open side
  if (want("pockets open at the side")) {
    const { addPocket, pickAt, summary, cleanLines, tilt, finish } = await pocketEye(stl(openPart));
    await addPocket();
    const a = await pickAt("open_slot", [[-25, 5, -5.2], [-25, -10, -5.2], [-23, 0, openPart.height(-23, 0)], [-25, 0, -5.2]]);
    check("a slot open at both ends, its bottom round, clicked on the part: picked whole, lit", /Pocket 12\.00 x 50\.00, 5\.20 deep, open at the side, curved floor/.test(a.label) && a.more > 1500, JSON.stringify({ label: a.label, more: a.more, said: a.said }));
    check("said: the tool runs past the side", /runs past it/.test(a.text), a.text.slice(-400));
    check("the form has the fields a pocket always had", !a.fields.some((n) => /floor|open/.test(n)), a.fields.join());
    const l1 = await summary();
    check("the slot planned by itself, clean", cleanLines(l1), l1.join(" | "));
    await addPocket();
    const b = await pickAt("open_notch", [[40, 3, -5], [40, 0, -5], [45, 4, -5], [34, 0, -5]]);
    check("a notch in the part's side, flat, clicked on its floor: picked, lit", /Pocket 20\.00 x 14\.00, 5\.00 deep, open at the side/.test(b.label) && b.more > 800, JSON.stringify({ label: b.label, more: b.more }));
    const l2 = await summary();
    check("both planned, clean", cleanLines(l2) && (await read("document.querySelectorAll('#tree .tree-op').length")) === 2, l2.join(" | "));
    await tilt();
    await shot("open_paths");
    const past = await read("(() => { const b = new window.__marcam.state.three.THREE.Box3().setFromArray(window.__marcam.state.tree.regions.tri); const q = (window.__marcam.state.result?.programs || []).flatMap((p) => { const v = p.toolpath.points, o = []; for (let i = 0; i < v.length / 4; i++) if (v[4 * i + 2] < b.max.z - 1) o.push([v[4 * i], v[4 * i + 1]]); return o; }); return [Math.min(...q.map((p) => p[1])) - b.min.y, b.max.y - Math.max(...q.map((p) => p[1])), b.max.x - Math.max(...q.map((p) => p[0]))]; })()");
    check("the tool's middle runs past the part at the slot's two ends and the notch's side", past.every((v) => v < -0.5 && v > -3), JSON.stringify(past));
    const low = await finish("open", openPart.height);
    check("cut to the slot's bottom (what a flat tool reaches) and to the notch's floor", low[0] < -4 && Math.abs(low[1] + 5) < 0.01, JSON.stringify(low));
    await clean("pockets open at the side");
  }
  // ---------------------------------------------------------------- the pockets of a STEP part
  // (Mar: the list of what is left) a STEP file with each kind of pocket, its fillets faces of their
  // own: imported, each clicked on the part, picked whole, planned clean, the stock cut to the end
  if (want("the pockets of a STEP part") && existsSync(join(root, "web", "pkg", "marcam_step.wasm"))) {
    const { addPocket, pickAt, summary, cleanLines, tilt, finish } = await pocketEye(readFileSync(join(root, "tests", "fixtures", "step", "pockets.step")), { file: "pockets.step" });
    const all = [];
    for (const z of [-3, -5, -7, -9]) for (const y of [-3, 0, 3]) all.push([0, y, z], [14, y, z]);
    for (const z of [-3, -5, -7, -9]) for (const x of [4, 7, 10]) all.push([x, 7, z], [x, -7, z]);
    for (const [tag, label, pts] of [
      ["rim", /Pocket 24\.00 x 20\.00, 6\.00 deep, curved floor/, [[-40, 4, -6], [-40, -4, -6], [-44, 0, -6]]],
      ["open", /Pocket 12\.00 x 50\.00, 5\.00 deep, open at the side, curved floor/, [[-14, 8, -5], [-14, -8, -5], [-14, 0, -5]]],
      ["step", /Pocket 20\.00 x 16\.00, 8\.00 deep, rim over a step, curved floor/, [[30, -12, -8], [34, -10, -8], [26, -14, -8]]],
      ["rounded", /Pocket 18\.00 x 16\.00, 5\.00 deep, curved floor/, [[46, 12, -8], [48, 10, -8], [44, 13, -8]]],
      ["through", /Pocket 14\.00 x 14\.00 through, 14\.00 deep/, all],
    ]) {
      await addPocket();
      const a = await pickAt(`stepfile_${tag}`, pts);
      check(`STEP part (${tag}): clicked on the part, picked whole, lit`, label.test(a.label) && a.more > (tag === "through" ? 100 : 400), JSON.stringify({ label: a.label, more: a.more, said: a.said }));
    }
    const l = await summary();
    check("STEP part: the five planned, clean", cleanLines(l) && (await read("document.querySelectorAll('#tree .tree-op').length")) === 5, l.join(" | "));
    await tilt();
    await shot("stepfile_paths");
    await finish("stepfile", null);
    await clean("the pockets of a STEP part");
  }
  // ---------------------------------------------------------------- pockets on the 4th axis, indexed
  // (Mar: the list of what is left) a block on an indexed setup, its pockets to the side: the index typed
  // first, then each clicked on the part, picked as in a vise, planned clean, the bar simulated
  // (and a flat one, the bar above its rim: cleared down to it, no rapid through the bar)
  for (const [section, block, kinds] of [
    ["pockets on the 4th axis, indexed", barPart, [
      ["open", /Pocket 8\.00 x 24\.00, 5\.00 deep, open at the side, sloped floor/],
      ["floor", /Pocket 14\.00 x 12\.00, 5\.00 deep, sloped floor/],
      ["through", /Pocket 8\.00 x 10\.00 through, 14\.00 deep/],
    ]],
    ["a flat pocket on a bar, indexed", flatBarPart, [["flat", /Pocket 14\.00 x 12\.00, 5\.00 deep×?$/]]],
    ["a rim pocket on a faced bar, indexed", barPart, [["faced", /Pocket 14\.00 x 12\.00, 5\.00 deep, sloped floor/]]],
  ]) {
    if (!want(section)) continue;
    const faced = /faced bar/.test(section);
    const { addOp, pickAt, planned, still, summary } = await pocketEye(stl(turnedPart(block, 7, -90)), { kind: "indexed" });
    const flatTool = "Spiral O Metal 3\\.175 x 12";
    // (where the block's top is up: the A that turns it, found from the part's own faces)
    const at = await read("(() => { const t = window.__marcam.state.tree; return t.doc.setups[0].kind; })()");
    check("indexed: the setup is indexed 3+1", at === "indexed", at);
    // the index a person would type: the one whose picks have the pockets
    let index = null;
    for (const a of [0, 90, 180, 270]) {
      const n = await read(`window.__marcam.engine('pickables', window.__marcam.state.tree.doc, { setup: window.__marcam.state.tree.setup, index_a: ${a} }, window.__marcam.state.mesh).then(({ result }) => result.pickables.filter((p) => p.kind === 'pocket' && ${kinds[0][1]}.test(p.label)).length)`);
      if (n) index ??= a;
    }
    check("indexed: the block's pockets are up at one index", index != null, String(index));
    if (faced) {
      // the bar faced down to the block's top first (7.5 of its 14.5)
      await addOp("Facing (3-axis)", flatTool, "flat_face");
      for (const [name, v] of [["index_a", index], ["depth", 7.5]]) {
        await click(`#opForm input[name=${name}]`);
        await key("a", 2);
        for (const ch of String(v)) await type(ch);
        await key("Tab");
        await planned();
      }
    }
    for (const [tag, label] of kinds) {
      await addOp("Pocket (3-axis)", flatTool, "pocket");
      await click("#opForm input[name=index_a]");
      await key("a", 2);
      for (const ch of String(index)) await type(ch);
      await key("Tab");
      await waitFor(() => read(`window.__marcam.state.tree.pick?.indexA === ${index} && window.__marcam.state.tree.pick.list.some((x) => x.kind === 'pocket')`), "what is up at that index to pick", 30000).catch(() => {});
      check(`indexed (${tag}): the index as typed`, (await read("document.querySelector('#opForm input[name=index_a]')?.value")) === String(index), String(index));
      // a point of it seen on the part (the view turned round the bar till one is)
      const find = () => read(`(() => { const t = window.__marcam.state.tree, v = window.__marcam.state.three; const x = t.pick?.list.find((p) => p.kind === 'pocket' && ${label}.test(p.label)); if (!x) return null; const want = new Set(x.faces); const el = v.renderer.domElement, r = el.getBoundingClientRect(), ray = new v.THREE.Raycaster(); for (let k = 0; k < t.regions.of.length; k++) { if (!want.has(t.regions.list[t.regions.of[k]].id) || (x.on && !x.on[k])) continue; const q = new v.THREE.Vector3(...[0, 1, 2].map((d) => (t.regions.tri[9 * k + d] + t.regions.tri[9 * k + 3 + d] + t.regions.tri[9 * k + 6 + d]) / 3)); const p = t.pickMesh.localToWorld(q.clone()).project(v.camera); if (Math.abs(p.x) > 0.9 || Math.abs(p.y) > 0.9) continue; ray.setFromCamera(new v.THREE.Vector2(p.x, p.y), v.camera); const h = ray.intersectObject(t.pickMesh)[0]; if (h && h.faceIndex === k) return [r.left + ((p.x + 1) / 2) * r.width, r.top + ((1 - p.y) / 2) * r.height]; } return null; })()`);
      let p = null;
      const [vx, vy, vw, vh] = await viewRect();
      for (let turn = 0; turn < 8 && !p; turn++) {
        await still();
        p = await find();
        if (!p) {
          await drag([vx + vw * 0.5, vy + vh * 0.35], [vx + vw * 0.5 + 60, vy + vh * 0.35 + (turn % 2 ? -170 : 90)]);
          await sleep(700);
        }
      }
      await shot(`indexed_${tag}_before`);
      if (p) {
        await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: p[0] - 1, y: p[1] });
        await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: p[0], y: p[1] });
        await sleep(400);
        await S("Input.dispatchMouseEvent", { type: "mousePressed", x: p[0], y: p[1], button: "left", clickCount: 1 });
        await S("Input.dispatchMouseEvent", { type: "mouseReleased", x: p[0], y: p[1], button: "left", clickCount: 1 });
        await waitFor(() => where("#pickChips .pick-chip"), "the pick", 30000).catch(() => {});
        await planned();
      }
      const chip = await read("document.querySelector('#pickChips .pick-chip')?.textContent.trim() || ''");
      const op = await read("(() => { const t = window.__marcam.state.tree; const o = t.doc.setups[0].operations.find((x) => x.id === t.selected); return { index: o?.index_a, badge: document.querySelector('#tree .tree-op[data-op=\"' + t.selected + '\"] .op-state')?.dataset.state }; })()");
      await shot(`indexed_${tag}_picked`);
      check(`indexed (${tag}): clicked on the part, picked as in a vise, planned`, label.test(chip) && op.index === index && op.badge === "planned", JSON.stringify({ chip, op, p }));
    }
    if (faced) {
      // the heights it cuts at along, from the G-code (Z the machine's, the part turned to 90): the
      // facing's last level at 7, the rim; after it the pocket's, none above it again
      const z = await read("(() => { const g = (window.__marcam.state.result?.programs || []).map((p) => p.gcode || '').join(String.fromCharCode(10)); let z = null; const lv = []; for (const l of g.split(String.fromCharCode(10))) { const m = l.match(/Z(-?[0-9.]+)/); const nz = m ? +m[1] : z; if (/^G1/.test(l) && /[XY]/.test(l) && nz === z) lv.push(nz); z = nz; } const at = lv.indexOf(7); return { first: lv[0], at, after: at < 0 ? null : Math.max(...lv.slice(at).filter((v) => v !== 7)), low: Math.min(...lv) }; })()");
      check("on the faced bar the pocket starts at its rim, no pass in the air above it", z.at > 0 && z.first > 13 && z.after < 7 && z.low < 3, JSON.stringify(z));
    }
    const l = await summary();
    check(`indexed: the ${kinds.length} planned, no issues`, l.some((x) => /^Verifier: 0 issues/.test(x)) && l.filter((x) => /^Verifier/.test(x)).every((x) => /: 0 issues/.test(x)) && !l.some((x) => /GOUGE/.test(x)), l.join(" | "));
    if (!(await read("[...document.querySelectorAll('.view-toggles button')].find((b) => /Simulated stock/.test(b.title))?.getAttribute('aria-pressed') === 'true'"))) await click(".view-toggles button[title^='Simulated stock']");
    await waitFor(() => read("/Simulated stock: material left max [0-9]/.test(document.body.innerText)"), "simulated", 300000 * SLACK).catch(() => {});
    await sleep(2000);
    await shot(kinds.length > 1 ? "indexed_stock" : `indexed_${kinds[0][0]}_stock`);
    const sim = await read("document.body.innerText.split(String.fromCharCode(10)).filter((l) => /Simulated stock|rapid|gouge/i.test(l)).slice(0, 6)");
    check("indexed: simulated, no rapid through the stock", sim.some((l) => /0 rapid\(s\) through stock/.test(l)), sim.join(" | "));
    // (its shallow ramps were called overloaded, off the simulation's coarse stock)
    if (block === flatBarPart) check("nothing said to be overloaded", !(await read("/Overloaded/.test(document.body.innerText)")));
    await clean(section);
  }
  // ---------------------------------------------------------------- finishes beside steep walls
  // (a pocket with upright walls: a waterline with a flat tool and an adaptive finish, simulated: nothing
  // cut into the walls)
  // (and on a pocket whose wall lies on a row of the simulation's cell centres: read there, the wall's
  // top was taken for the part, and the tool beside it for a gouge)
  for (const [section, block] of [["finishes beside steep walls", steepPart], ["a wall on the simulation's cells", flatBarPart]]) {
    if (!want(section)) continue;
    const { addOp, planned } = await pocketEye(stl(block));
    await addOp("3D waterline finishing", "Spiral O Metal 3\\.175 x 12", "surface");
    await planned();
    await addOp("Adaptive finishing (surface finish)", "Ball nose 3\\.175 x 22", "surface");
    await planned();
    const kinds = await read("window.__marcam.state.job?.setups?.[0].operations.map((o) => [o.type, document.querySelector('#tree .tree-op[data-op=\"' + o.id + '\"] .op-state')?.dataset.state].join(':'))");
    check("a waterline and an adaptive finish, planned", (kinds || []).join() === "waterline:planned,adaptive_finish:planned", JSON.stringify(kinds));
    if (!(await read("[...document.querySelectorAll('.view-toggles button')].find((b) => /Simulated stock/.test(b.title))?.getAttribute('aria-pressed') === 'true'"))) await click(".view-toggles button[title^='Simulated stock']");
    await waitFor(() => read("/Simulated stock: material left max [0-9]/.test(document.body.innerText)"), "simulated", 300000 * SLACK).catch(() => {});
    await sleep(2000);
    await shot(block === steepPart ? "steep_finishes" : "steep_finishes_cells");
    const gouges = await read("(window.__marcam.state.sim?.stocks || []).map((s) => s?.max_gouge ?? null)");
    const shown = await read("(document.body.innerText.match(/deepest gouge ([0-9.]+) mm/g) || []).map((x) => +x.match(/[0-9.]+/)[0])");
    check("nothing cut into the walls (simulated)", gouges?.length >= 1 && gouges.every((g) => g != null && g < 0.05), JSON.stringify({ shown, gouges }));
    await clean(section);
  }
  // ---------------------------------------------------------------- pockets open on drafted sides
  // (Mar: the list of what is left) the same slot and notch, the block's sides drafted 8 degrees: open
  // there too, the tool past the sides, nothing cut into them
  if (want("pockets open on drafted sides")) {
    const { addPocket, pickAt, summary, cleanLines, tilt, finish } = await pocketEye(stl(draftedPart));
    await addPocket();
    const a = await pickAt("drafted_slot", [[-25, 5, -5.2], [-25, -10, -5.2], [-23, 0, openPart.height(-23, 0)], [-25, 0, -5.2]]);
    check("a slot open on two drafted sides, clicked on the part: picked whole, lit", /Pocket 12\.00 x 5[01]\.[0-9]+, 5\.20 deep, open at the side, curved floor/.test(a.label) && a.more > 1500, JSON.stringify({ label: a.label, more: a.more, said: a.said }));
    await addPocket();
    const b = await pickAt("drafted_notch", [[40, 3, -5], [40, 0, -5], [45, 4, -5], [34, 0, -5]]);
    check("a notch in a drafted side, clicked on its floor: picked, out to the floor's edge, lit", /Pocket 20\.70 x 14\.00, 5\.00 deep, open at the side/.test(b.label) && b.more > 800, JSON.stringify({ label: b.label, more: b.more }));
    const l = await summary();
    check("both planned, clean", cleanLines(l) && (await read("document.querySelectorAll('#tree .tree-op').length")) === 2, l.join(" | "));
    await tilt();
    await shot("drafted_paths");
    const low = await finish("drafted", draftedPart.height);
    check("cut to the slot's bottom and the notch's floor", low[0] < -4 && Math.abs(low[1] + 5) < 0.01, JSON.stringify(low));
    await clean("pockets open on drafted sides");
  }
  // ---------------------------------------------------------------- a pocket over a step
  // (Mar: the list of pockets not handled yet) a pocket whose rim crosses a step, its floor sloped: clicked
  // on the part, picked whole from the highest rim, cleared a step-down at a time
  if (want("a pocket over a step")) {
    const { addPocket, pickAt, summary, cleanLines, tilt, finish } = await pocketEye(stl(stepPart));
    await addPocket();
    const a = await pickAt("step_pocket", [[-6, 4, -6.5], [6, 4, -7.5], [0, 5, -7], [-6, -4, -6.5]]);
    check("a pocket whose rim crosses a step, clicked on its floor: picked whole, lit", /Pocket 24\.00 x 20\.00, 8\.00 deep, rim over a step, sloped floor/.test(a.label) && Math.abs(+a.depth - 8) < 0.01 && a.more > 1500, JSON.stringify({ label: a.label, depth: a.depth, more: a.more, said: a.said }));
    check("the form has the fields a pocket always had", !a.fields.some((n) => /floor|rim/.test(n)), a.fields.join());
    const l = await summary();
    check("planned by itself, clean", cleanLines(l), l.join(" | "));
    await tilt();
    await shot("step_paths");
    const tops = await read("(() => { const b = new window.__marcam.state.three.THREE.Box3().setFromArray(window.__marcam.state.tree.regions.tri); const z = (window.__marcam.state.result?.programs || []).flatMap((p) => { const v = p.toolpath.points, o = []; for (let i = 1; i < v.length / 4; i++) if (v[4 * i + 2] < b.max.z - 0.01 && Math.abs(v[4 * i + 2] - v[4 * i - 2]) < 1e-4) o.push(b.max.z - v[4 * i + 2]); return o; }); return Math.min(...z); })()");
    check("the first level is a step-down under the high side's rim, not the low side's", tops > 0.05 && tops < 1.1, String(tops));
    const low = await finish("step", stepPart.height);
    check("cut down both sides of the step", low[0] < -6 && low[1] < -7, JSON.stringify(low));
    await clean("a pocket over a step");
  }
  // ---------------------------------------------------------------- pockets that go through
  // (Mar: the list of pockets not handled yet) a pocket with a sloped floor and an opening through it:
  // picked down to its own floor, the opening a pick of its own; one straight through, with a ledge: picked,
  // cut past where it comes out
  if (want("pockets that go through")) {
    const { addPocket, pickAt, summary, cleanLines, tilt, finish } = await pocketEye(stl(throughPart));
    await addPocket();
    const a = await pickAt("through_outer", [[-25, 7, -6], [-30, 7, throughPart.height(-30, 7)], [-18, -7, throughPart.height(-18, -7)], [-33, 0, throughPart.height(-33, 0)]]);
    check("a pocket with an opening through its floor, clicked on its floor: picked down to its own floor, lit", /Pocket 24\.00 x 20\.00, 7\.00 deep, sloped floor/.test(a.label) && Math.abs(+a.depth - 7) < 0.01 && a.more > 800, JSON.stringify({ label: a.label, depth: a.depth, more: a.more }));
    await addPocket();
    const wall = [];
    for (const z of [-7.5, -8.5, -10]) for (const y of [3.5, 0, -3.5]) wall.push([-29, y, z], [-21, y, z]);
    for (const z of [-7.5, -8.5, -10]) for (const x of [-28, -25, -22]) wall.push([x, 4, z], [x, -4, z]);
    const b = await pickAt("through_inner", wall);
    check("the opening, clicked on its wall: a pick of its own, through", /Pocket 8\.00 x 8\.00 through/.test(b.label), JSON.stringify({ label: b.label, said: b.said }));
    await addPocket();
    const c = await pickAt("through_ledge", [[18, 4, -4], [18, 0, -4], [18, -4, -4]]);
    check("a pocket straight through, clicked on its ledge: picked, 0.2 past where it comes out", /Pocket 20\.00 x 16\.00 through, 14\.00 deep/.test(c.label) && Math.abs(+c.depth - 14.2) < 0.01, JSON.stringify({ label: c.label, depth: c.depth }));
    check("the note to hold the part is shown", /break through/.test(c.text), c.text.slice(-400));
    const l = await summary();
    check("the three planned, clean", cleanLines(l) && (await read("document.querySelectorAll('#tree .tree-op').length")) === 3, l.join(" | "));
    await tilt();
    await shot("through_paths");
    const low = await finish("through", throughPart.height);
    check("cut through on both sides", Math.abs(low[0] + 14.2) < 0.05 && Math.abs(low[1] + 14.2) < 0.05, JSON.stringify(low));
    const listed = await read("[...document.querySelectorAll('#detected .detected-btn')].map((b) => b.textContent)");
    check("Detected lists the pockets with a floor, as before", listed.some((t) => /24\.00 x 20\.00/.test(t)) && !listed.some((t) => /through,/.test(t)), listed.join(" | "));
    await clean("pockets that go through");
  }
  // ---------------------------------------------------------------- thread milling on a boss
  // (Mar: "lets add external thread picking") the thread plate (tests/fixtures/threads/boss_and_hole.stl:
  // an 8 mm boss 10 high, a 6 mm one, a tap-drilled hole) imported; Thread milling added with Makera's M8
  // thread mill, the 8 mm boss clicked on the part: picked and lit, the form says outside, 8 mm, M8's
  // pitch, down to a pitch above its shoulder; planned clean, the helix round the boss outside it
  if (want("thread milling on a boss")) {
    const part = readFileSync(join(root, "tests", "fixtures", "threads", "boss_and_hole.stl"));
    const { addOp, pickAt, summary, cleanLines, tilt, frame } = await pocketEye(part, { file: "boss_and_hole.stl" });
    await addOp("Thread milling (3-axis)", "Thread mill M8", "boss");
    // (the part's 3.175 mm end mill suits a thread mill operation too, so no library opened: the M8
    // thread mill taken from its tool list, "Add tool from library...", as a person does)
    if (!/Thread mill M8/.test(await read("document.querySelector('#opForm [name=tool]')?.selectedOptions[0]?.textContent || ''"))) {
      await read("(() => { const s = document.querySelector('#opForm [name=tool]'); s.value = '__add'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
      await waitFor(() => where("dialog[open] .tp-row", "Thread mill M8"), "the library", 15000).catch(() => null);
      await click("dialog[open] .tp-row", "Thread mill M8");
      await settled();
    }
    const toolName = await read("document.querySelector('#opForm [name=tool]')?.selectedOptions[0]?.textContent || ''");
    check("the op's tool: Makera's M8 thread mill", /Thread mill M8/.test(toolName), toolName);
    // (the part's middle is X25 Y15, its top the bosses' (Z18 in the STL; the app puts it at the stock's
    // top less the margin): the 8 mm boss at X10)
    const a = await pickAt("thread_boss", [[-15, -4, -5], [-15, -4, -3], [-15, -2, 0], [-15, 0, 0], [-19, 0, -5]]);
    check("the 8 mm boss, clicked on the part: picked, lit", /Boss 8\.00 mm, 10\.00 high/.test(a.label) && a.more > 300, JSON.stringify({ label: a.label, more: a.more, said: a.said }));
    const form = await read("(() => { const f = document.getElementById('opForm').elements; return { internal: f.internal ? f.internal.checked ?? f.internal.value : null, diameter: f.diameter?.value, pitch: f.pitch?.value, depth: f.depth?.value, top: f.top?.value }; })()");
    check("its form: outside, 8 mm, M8's 1.25 pitch, from its top 8.75 deep (a pitch above its shoulder)", (form.internal === false || form.internal === "false") && +form.diameter === 8 && +form.pitch === 1.25 && Math.abs(+form.depth - 8.75) < 1e-6 && Math.abs(+form.top - (await frame())[2]) < 1e-6, JSON.stringify(form));
    check("the note says which pitch it took", /M8's pitch, 1\.25 mm/.test(a.text) && !/in the way/.test(a.text), a.text.slice(-400));
    const l = await summary();
    // (the block round the boss is uncut here: the thread mill's shank in it is said, rightly; the boss
    // threaded once its recess is cleared, no collision: "thread test parts")
    check("planned: verifier clean, no gouge; the shank in the uncut block said", cleanLines(l.filter((x) => !/^Holder\/shank collision/i.test(x))) && l.some((x) => /^Holder\/shank collision: [1-9][0-9,]* move/i.test(x)), l.join(" | "));
    const c0 = await frame();
    const r = await read(`(() => { const out = []; for (const p of window.__marcam.state.result?.programs || []) { const q = p.toolpath.points; for (let i = 0; i < q.length / 4; i++) if (q[4 * i + 2] < ${c0[2]} + 0.7) out.push([Math.hypot(q[4 * i] - ${c0[0] - 15}, q[4 * i + 1] - ${c0[1]}), q[4 * i + 2] - ${c0[2]}]); } return out.length ? [Math.min(...out.map((x) => x[0])), Math.min(...out.map((x) => x[1])), out.length] : null; })()`);
    // the 6 mm tool's centre at 4 - 0.6134 x 1.25 + 3 from the axis at the last pass, down to the thread's end
    check("the helix goes round the boss outside it: the tool's centre a tool's radius out from the thread's root", r && Math.abs(r[0] - (4 - 0.6134 * 1.25 + 3)) < 0.01 && Math.abs(r[1] - (-8.75 - 0.625)) < 0.01 && r[2] > 500, JSON.stringify(r));
    await tilt();
    await shot("thread_boss_paths");
    // (not simulated here: the block round the bosses is uncut, the thread mill's shank in it; the boss
    // threaded after its recess is cleared, simulated: "thread test parts")
    await clean("thread milling on a boss");
  }
  // ---------------------------------------------------------------- rotary thread round the A axis
  // (Mar: "cutting threads with the rotary around the A axis") the thread bar
  // (tests/fixtures/threads/thread_bar.stl: a 10 mm stretch X -12..0 in front of a 16 mm shoulder) on the
  // 4th axis, roughed to it (nothing left on it), then Rotary thread added with a 60° V-bit from the library
  // and the 10 mm stretch clicked on the part: picked and lit, its form M10 x 1.5 over the stretch; planned
  // clean with nothing said against it, the stock simulated to the end with no gouge
  if (want("rotary thread round the A axis")) {
    const part = readFileSync(join(root, "tests", "fixtures", "threads", "thread_bar.stl"));
    const { addOp, pickAt, summary, cleanLines, tilt, finish, planned } = await pocketEye(part, { kind: "rotary", file: "thread_bar.stl" });
    await read("(() => { const s = document.getElementById('treeAddType'); s.value = 'rotary_rough'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#treeAdd");
    const libR = await waitFor(() => where("dialog[open] .tp-row", "3\.175 x 12"), "the library", 8000).catch(() => null);
    if (libR) await click("dialog[open] .tp-row", "3\.175 x 12");
    await waitFor(() => read("JSON.parse(document.getElementById('job').value).setups[0].operations.some((o) => o.type === 'rotary_rough')"), "rotary roughing added", 60000);
    await settled();
    // (down to the part: nothing left on it, half a millimetre a level)
    await typeInto("#opForm [name=leave_radial]", "0");
    await settled();
    await typeInto("#opForm [name=step_down]", "0.5");
    await planned();
    await addOp("Rotary thread (4-axis)", "Engraving metal 60", "cylindrical_band");
    check("Rotary thread is offered on the 4th axis, added with a 60° V-bit", await read("JSON.parse(document.getElementById('job').value).setups[0].operations.some((o) => o.type === 'rotary_thread')"));
    // (the part's middle and top: X -15, radius 8; the 10 mm stretch 9 mm in front of the middle)
    const a = await pickAt("rotary_thread", [[9, -3.536, -4.464], [9, 0, -3], [6, -3.536, -4.464], [9, -2, -3.417], [10, -4.5, -5.82]]);
    check("the 10 mm stretch, clicked on the part: picked, lit", /Cylinder 10\.00 mm/.test(a.label) && a.more > 300, JSON.stringify({ label: a.label, more: a.more, said: a.said }));
    const form = await read("(() => { const f = document.getElementById('opForm').elements; return { d: f.diameter?.value, p: f.pitch?.value, x0: f.x_start?.value, x1: f.x_end?.value, starts: f.starts?.value, hand: f.hand?.value }; })()");
    check("its form: M10 x 1.5, from the front of the stretch 12 mm back, one start, right hand", +form.d === 10 && +form.p === 1.5 && Math.abs(+form.x0 - +form.x1 - 12) < 1e-6 && +form.starts === 1 && form.hand === "right", JSON.stringify(form));
    check("the note says which pitch it took", /M10's pitch, 1\.5 mm/.test(a.text), a.text.slice(-400));
    const l = await summary();
    check("planned, clean (verifier, gouge check)", cleanLines(l), l.join(" | "));
    const text = await read("document.getElementById('treeDetails').innerText");
    check("nothing said against it (the bar roughed to 10 mm; a 60° V)", !/turn it to|an ISO metric thread's are 60/.test(text), text.slice(-400));
    // the thread's cuts: a pitch along X each turn of A, from the G-code (its G1 moves with X and A both; a run of
    // them a pass: four passes)
    const lead = await read("(() => { const g = (window.__marcam.state.result?.programs || []).map((p) => p.gcode || '').join(String.fromCharCode(10)); let on = false, x = null, a = null, run = null; const r = []; const end = () => { if (run && Math.abs(run[3] - run[1]) > 100) r.push(-(run[2] - run[0]) / (run[3] - run[1]) * 360); run = null; }; for (const l of g.split(String.fromCharCode(10))) { if (/^[(;]/.test(l)) { end(); if (/rotary thread/i.test(l)) on = true; else if (/^[(;] *op[0-9]|^[(;] *---/i.test(l)) on = false; continue; } const mx = l.match(/X(-?[0-9.]+)/), ma = l.match(/A(-?[0-9.]+)/); const nx = mx ? +mx[1] : x, na = ma ? +ma[1] : a; if (on && /^G1/.test(l) && mx && ma && x != null && a != null) { if (!run) run = [x, a, nx, na]; else { run[2] = nx; run[3] = na; } } else end(); x = nx; a = na; } end(); return r.length ? [Math.min(...r), Math.max(...r), r.length] : null; })()");
    check("the thread's cuts advance a pitch (1.5 mm) of X a turn of A, X falling as A rises (right hand)", lead && Math.abs(lead[0] - 1.5) < 0.02 && Math.abs(lead[1] - 1.5) < 0.02 && lead[2] >= 4, JSON.stringify(lead));
    await tilt();
    await shot("rotary_thread_paths");
    await finish("rotary_thread", null);
    await clean("rotary thread round the A axis");
  }
  // ---------------------------------------------------------------- thread test parts
  // (Mar: a thread test part, M6 inside and M8 outside, its projects made in the app as a person does)
  // tests/fixtures/threads/thread_test.scad's two defaults imported in the vise, the stock fitted, the
  // work zero on the part's top centre; inside: the 5 mm tap-drilled hole bored (no 5 mm drill in the
  // library), then threaded with Makera's M6 thread mill; outside: the recess round the boss cleared
  // as a pocket, then the boss threaded with the M8 thread mill, and again as M8 x 1 (fine), the pitch
  // typed in; each planned clean and simulated to the end with no gouge, the project saved
  // (THREAD_TEST_OUT: a folder to put the .marcam files in)
  if (want("thread test parts")) {
    const out = process.env.THREAD_TEST_OUT || mkdtempSync(join(tmpdir(), "marcam-threadtest-"));
    mkdirSync(out, { recursive: true });
    const dl = mkdtempSync(join(tmpdir(), "marcam-threadtest-dl-"));
    const fx = join(root, "tests", "fixtures", "threads");
    const save = async (name) => {
      await B("Browser.setDownloadBehavior", { behavior: "allow", downloadPath: dl });
      for (const f of readdirSync(dl)) rmSync(join(dl, f), { force: true });
      await click("#menuFile > summary");
      await sleep(200);
      await click("#projectSave");
      const f = await waitFor(() => readdirSync(dl).find((x) => /\.marcam$/.test(x)), "the .marcam file", 30000).catch(() => null);
      await sleep(500);
      await B("Browser.setDownloadBehavior", { behavior: "default" });
      if (f) writeFileSync(join(out, name), readFileSync(join(dl, f)));
      check(`saved ${name}`, !!f, String(f));
    };
    const useTool = async (name) => {
      const re = new RegExp(name);
      if (re.test(await read("document.querySelector('#opForm [name=tool]')?.selectedOptions[0]?.textContent || ''"))) return;
      await read("(() => { const s = document.querySelector('#opForm [name=tool]'); s.value = '__add'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
      await waitFor(() => where("dialog[open] .tp-row", name), "the library", 15000).catch(() => null);
      await click("dialog[open] .tp-row", name);
      await settled();
    };
    const zeroOnTop = async () => {
      await click("#tree .tree-setup.active [data-act=setup]");
      await waitFor(() => read("document.getElementById('wcsZero')?.options.length > 3"), "the work zero's points", 60000).catch(() => {});
      const at = await read("(() => { const s = document.getElementById('wcsZero'); if (!s) return null; const o = [...s.options].find((o) => /^Part top, centre$/.test(o.textContent.trim())) || [...s.options].find((o) => /^Stock top, centre$/.test(o.textContent.trim())); if (!o) return [...s.options].map((o) => o.textContent.trim()).join(' | '); s.value = o.value; s.dispatchEvent(new Event('change', { bubbles: true })); return o.textContent.trim(); })()");
      await settled();
      check("the work zero on the top centre", /top, centre$/.test(at || ""), String(at));
    };
    const tool = () => read("document.querySelector('#opForm [name=tool]')?.selectedOptions[0]?.textContent || ''");
    // (the thread still selected, picking on, while the view's buttons are pressed: a click on them picks
    // nothing under them, and the operation keeps its one pick)
    const noShank = async (what) => {
      const t = await read(`${RESULT_TEXT}`);
      check(`${what}: no holder or shank collision`, !/Holder\/shank collision/.test(t), (t.match(/Holder\/shank.*/) || [""])[0]);
    };
    const picks = () => read("document.querySelectorAll('#pickChips .pick-chip').length");
    const form = () => read("(() => { const f = document.getElementById('opForm').elements; return { internal: f.internal ? f.internal.checked : null, diameter: f.diameter?.value, pitch: f.pitch?.value, depth: f.depth?.value }; })()");
    const gouge = async () => {
      const g = await read("(window.__marcam.state.sim?.stocks || []).map((s) => s?.max_gouge ?? null)");
      return { g, ok: g?.length >= 1 && g.every((x) => x != null && x < 0.05) };
    };
    // inside: M6
    {
      const { addOp, pickAt, summary, cleanLines, tilt, finish, planned } = await pocketEye(readFileSync(join(fx, "thread_test_M6_internal.stl")), { file: "thread_test_M6_internal.stl" });
      await zeroOnTop();
      await addOp("Boring (3-axis)", "Spiral O Metal 3\\.175 x 12", "hole");
      const holeAt = [[0, 2.5, -1.5], [-1.77, 1.77, -1.5], [1.77, 1.77, -1.5], [0, 2.5, -4], [0, 0, -8]];
      const a = await pickAt("threadtest_m6_bore", holeAt);
      check("inside: the 5 mm hole picked to bore", /5\.00/.test(a.label), JSON.stringify({ label: a.label, said: a.said }));
      await planned();
      await addOp("Thread milling (3-axis)", "Thread mill M6", "hole");
      await useTool("Thread mill M6");
      const b = await pickAt("threadtest_m6_thread", holeAt);
      const f = await form();
      check("inside: the hole picked to thread: M6 x 1 inside, 7 deep (a pitch short of its bottom), Makera's M6 thread mill", /Thread mill M6/.test(await tool()) && f.internal === true && +f.diameter === 6 && +f.pitch === 1 && Math.abs(+f.depth - 7) < 1e-6, JSON.stringify({ f, label: b.label, tool: await tool() }));
      const l = await summary();
      check("inside: both planned, clean", cleanLines(l), l.join(" | "));
      check("inside: one pick, the hole", (await picks()) === 1, String(await picks()));
      await tilt();
      await shot("threadtest_m6_paths");
      await finish("threadtest_m6", null);
      await noShank("inside");
      const g = await gouge();
      check("inside: simulated to the end, no gouge", g.ok, JSON.stringify(g.g));
      await save("thread_test_M6_internal.marcam");
      await clean("thread test M6 inside");
    }
    // outside: M8, then M8 x 1
    {
      const { addOp, pickAt, summary, cleanLines, tilt, finish } = await pocketEye(readFileSync(join(fx, "thread_test_M8_external.stl")), { file: "thread_test_M8_external.stl" });
      await zeroOnTop();
      await addOp("Pocket (3-axis)", "Spiral O Metal 3\\.175 x 12", "pocket");
      const a = await pickAt("threadtest_m8_recess", [[10, 0, -8], [0, -10, -8], [-10, 0, -8], [7, -7, -8], [0, 10, -8]]);
      check("outside: the recess round the boss picked as a pocket", /Pocket/.test(a.label), JSON.stringify({ label: a.label, said: a.said }));
      await addOp("Thread milling (3-axis)", "Thread mill M8", "boss");
      await useTool("Thread mill M8");
      const b = await pickAt("threadtest_m8_thread", [[0, 0, 0], [1, 1, 0], [0, -4, -4], [2.83, -2.83, -4], [-4, 0, -4]]);
      const f = await form();
      check("outside: the boss picked to thread: M8 x 1.25 outside, 6.75 deep (a pitch above its shoulder), Makera's M8 thread mill", /Boss 8\.00 mm, 8\.00 high/.test(b.label) && /Thread mill M8/.test(await tool()) && f.internal === false && +f.diameter === 8 && +f.pitch === 1.25 && Math.abs(+f.depth - 6.75) < 1e-6 && !/in the way/.test(b.text), JSON.stringify({ f, label: b.label, tool: await tool() }));
      const l = await summary();
      check("outside: both planned, clean", cleanLines(l), l.join(" | "));
      check("outside: one pick, the boss", (await picks()) === 1, String(await picks()));
      await tilt();
      await shot("threadtest_m8_paths");
      await finish("threadtest_m8", null);
      await noShank("outside");
      const g = await gouge();
      check("outside: simulated to the end, no gouge", g.ok, JSON.stringify(g.g));
      await save("thread_test_M8_external.marcam");
      // M8 x 1: the thread (selected again if it is not), the pitch typed in (and the depth: a pitch above the shoulder)
      if (!(await where("#opForm [name=pitch]"))) await click("#tree .tree-op[data-op=\"op2\"] [data-act=select]");
      await waitFor(() => where("#opForm [name=pitch]"), "the thread's form", 30000);
      await settled();
      await typeInto("#opForm [name=pitch]", "1");
      await settled();
      await typeInto("#opForm [name=depth]", "7");
      const l2 = await summary();
      const f2 = await form();
      check("outside, fine: M8 x 1 typed in, planned clean", +f2.pitch === 1 && +f2.depth === 7 && cleanLines(l2), JSON.stringify({ f2, l2 }));
      // (the stock simulated again by itself, the playback still open: seen at its end)
      await waitFor(() => read("/Simulated stock: material left max [0-9]/.test(document.body.innerText) && document.body.dataset.state !== 'busy'"), "simulated", 300000 * SLACK).catch(() => {});
      await sleep(2500);
      await shot("threadtest_m8x1_stock");
      const g2 = await gouge();
      check("outside, fine: simulated to the end, no gouge", g2.ok, JSON.stringify(g2.g));
      check("outside, fine: still one pick, the boss", (await picks()) === 1, String(await picks()));
      await save("thread_test_M8x1_external.marcam");
      await clean("thread test M8 outside");
    }
    console.log(`thread test projects in ${out}`);
  }
  // ---------------------------------------------------------------- a pocket with a rounded rim
  // (Mar: the list of pockets not handled yet) an STL whose rim is rounded over, the top and the pocket one
  // smooth face: hovered and picked, the pocket lights and the top does not; a click on the top picks nothing
  if (want("a pocket with a rounded rim")) {
    const { addOp, addPocket, pickAt, summary, cleanLines, finish, frame, planned, seenAt, move, still } = await pocketEye(curvedPocketsStl(roundedRimTriangles()));
    await addPocket();
    await still();
    const top = (await seenAt([20, 0, 0])) || (await seenAt([20, 8, 0]));
    const hoverTop = await (async () => {
      await move([top[0] - 1, top[1]]);
      await move(top);
      await sleep(700);
      return read("document.getElementById('pickInfo')?.textContent || ''");
    })();
    // (the colours under the pointer's places, hovering the pocket: the top's stays as it is)
    // (the pocket's own colour, the top hovered, against it hovered: since its curves are shaded
    // smoothly (6f4f21f) its floor is lit less, and the lit colour is not 40 off the top's)
    const near = (img, p) => img.at(Math.round(p[0]), Math.round(p[1]));
    const floor = (await seenAt([0, 6, -6])) || (await seenAt([0, 0, -6]));
    const first = await shot("rounded_top_hover");
    const before = near(first, top), unlit = near(first, floor);
    await move([floor[0] - 1, floor[1]]);
    await move(floor);
    await sleep(800);
    const img = await shot("rounded_floor_hover");
    const after = near(img, top), lit = near(img, floor);
    const far = (a, b) => Math.max(...a.map((v, i) => Math.abs(v - b[i])));
    check("the pocket hovered lights, the top does not", far(before, after) < 12 && far(lit, unlit) > 40 && !/Pocket/.test(hoverTop), JSON.stringify({ before, after, unlit, lit, hoverTop }));
    await move(top);
    await S("Input.dispatchMouseEvent", { type: "mousePressed", x: top[0], y: top[1], button: "left", clickCount: 1 });
    await S("Input.dispatchMouseEvent", { type: "mouseReleased", x: top[0], y: top[1], button: "left", clickCount: 1 });
    await sleep(1000);
    const none = await read("document.querySelectorAll('#tree .tree-op').length");
    check("a click on the top picks nothing", none === 0, String(none));
    const a = await pickAt("rounded", [[0, 6, -6], [0, 0, -6], [3, 3, -6]]);
    check("the pocket clicked: picked, lit", /Pocket 28\.00 x 28\.00, 6\.00 deep/.test(a.label) && a.more > 800, JSON.stringify({ label: a.label, more: a.more }));
    const l = await summary();
    check("planned by itself, clean", cleanLines(l), l.join(" | "));
    const low = await finish("rounded", roundedFloorAt);
    check("cut to its floor", Math.abs(Math.min(...low) + 6) < 0.01, JSON.stringify(low));
    // a finish on that pocket: picked the same way, it stays in the pocket
    if (await where("#simClose")) await click("#simClose");
    await addOp("3D parallel finishing", "Ball nose 3\\.175 x 22", "pocket");
    await still();
    const c = await frame();
    const p = (await seenAt([0, 6, -6])) || (await seenAt([0, 0, -6])) || (await seenAt([3, 3, -6]));
    await move([p[0] - 1, p[1]]);
    await move(p);
    await sleep(600);
    await S("Input.dispatchMouseEvent", { type: "mousePressed", x: p[0], y: p[1], button: "left", clickCount: 1 });
    await S("Input.dispatchMouseEvent", { type: "mouseReleased", x: p[0], y: p[1], button: "left", clickCount: 1 });
    await waitFor(() => where("#pickChips .pick-chip"), "the finish's pick", 30000).catch(() => {});
    // (the results those of the operation as picked: the plan on the whole part, from before the pick, is
    // there till then)
    await waitFor(() => read("(() => { const st = window.__marcam.state, id = st.tree.selected; return document.body.dataset.state !== 'busy' && !!st.job?.setups?.[0].operations.find((o) => o.id === id)?.geometry?.length && document.querySelector('#tree .tree-op[data-op=\"' + id + '\"] .op-state')?.dataset.state === 'planned'; })()"), "the finish planned as picked", 120000 * SLACK).catch(() => {});
    await planned();
    await shot("rounded_finish");
    const fin = await read("(() => { const st = window.__marcam.state, id = st.tree.selected; for (const p of st.result?.programs || []) { const ops = (p.toolpath?.ops || []).filter((o) => o.start != null).sort((a, b) => a.start - b.start); const k = ops.findIndex((o) => o.id === id); if (k < 0) continue; const end = k + 1 < ops.length ? ops[k + 1].start : p.toolpath.points.length / 4; const q = p.toolpath.points, out = []; for (let i = ops[k].start; i < end; i++) out.push([0, 1, 2].map((d) => +q[4 * i + d].toFixed(3))); return out; } return []; })()");
    const chip = await read("document.querySelector('#pickChips .pick-chip')?.textContent || ''");
    const cuts = fin.map(([x, y, z]) => [x - c[0], y - c[1], z - c[2]]).filter((q) => q[2] < 0.002);
    const past = cuts.filter(([x, y]) => Math.abs(x) > 14.15 || Math.abs(y) > 14.15);
    check("a finish on the pocket picked on the part stays in it, not on the top", /Pocket 28/.test(chip) && cuts.length > 100 && !past.length, JSON.stringify({ chip, n: cuts.length, past: past.length, first: past[0] }));
    // (and cut into nothing on its steep walls)
    if (!(await read("[...document.querySelectorAll('.view-toggles button')].find((b) => /Simulated stock/.test(b.title))?.getAttribute('aria-pressed') === 'true'"))) await click(".view-toggles button[title^='Simulated stock']");
    await waitFor(() => read("/Simulated stock: material left max [0-9]/.test(document.body.innerText)"), "simulated", 300000 * SLACK).catch(() => {});
    const gouges = await read("(document.body.innerText.match(/deepest gouge ([0-9.]+) mm/g) || []).map((x) => +x.match(/[0-9.]+/)[0])");
    await shot("rounded_finish_stock");
    check("the finish cuts into none of its steep walls", gouges.length > 0 && Math.max(...gouges) < 0.05, gouges.join());
    await clean("a pocket with a rounded rim");
  }
  return { pocketEye };
}
