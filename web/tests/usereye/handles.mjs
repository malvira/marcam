// usereye: clicks and handles in the view: toolbar clicks, playback marks, parting, an operation's
// limits dragged, facing handles, flowline Y extents, every operation's limit handles, a copy, fixture
// presets.
// Run by web/tests/usereye.mjs, in its order (after the views before it); the harness (the browser,
// check, shot, want, SECTION_S, the options) is ./common.mjs. The helpers it takes from the views
// before it come in `shared`.

import { join } from "node:path";
import { sleep, waitFor } from "../harness.mjs";
import { curvedPocketsStl } from "../curved_pockets.mjs";
import { S, SLACK, VISIBLE, appAsIs, appUp, check, clean, click, drag, key, read, root, shot, url, want, where } from "./common.mjs";

export default async function (shared) {
  const { pocketEye, settled, typeInto } = shared;
  // (thread milling: "clicking a view-toolbar button also picks the hovered geometry under it") the
  // curved pockets part's new pocket picking, the view slid so a face it can pick is under the Simulated
  // stock button (the control: a ray there hits it); Simulated stock and Play clicked: no pick added
  // or removed, no "not a ..." said
  if (want("toolbar clicks pick nothing")) {
    // (a new pocket on the curved pockets part: picking, its pockets offered to pick)
    const { addPocket } = await pocketEye(curvedPocketsStl());
    await addPocket();
    await read("window.__marcam.setView('top', {})");
    await sleep(1500);
    const picks = () => read("(() => { const p = window.__marcam.state.tree.pick; return { sel: [...(p?.sel || [])].sort().join(','), notes: (p?.notes || []).join(' '), picking: !!window.__marcam.state.tree.picking }; })()");
    const at = await where('#viewToggles button[data-v="stock"]');
    // (a pickable face of the pocket moved under the Simulated stock button: the camera slid
    // sideways, so that face is what a click there would pick)
    await waitFor(() => read("!!window.__marcam.state.tree.pickMesh && !!window.__marcam.state.tree.pick?.list?.length"), "the pocket's pickables", 60000).catch(() => {});
    await settled();
    await sleep(1500);
    // (a point of the view over a face the pocket can pick: a grid of rays across the view)
    const spot = await read("(() => { const v = window.__marcam.state.three, t = window.__marcam.state.tree; if (!t.pickMesh) return null; const ok = new Set((t.pick?.list || []).flatMap((x) => x.faces || [])); const el = v.renderer.domElement, rc = el.getBoundingClientRect(); const ray = new v.THREE.Raycaster(); for (let i = 2; i < 19; i++) for (let j = 2; j < 19; j++) { const sx = rc.left + rc.width * i / 20, sy = rc.top + rc.height * j / 20; ray.setFromCamera(new v.THREE.Vector2(((sx - rc.left) / rc.width) * 2 - 1, -((sy - rc.top) / rc.height) * 2 + 1), v.camera); const h = ray.intersectObject(t.pickMesh)[0]; const id = h ? t.regions.list[t.regions.of[h.faceIndex]]?.id : null; if (id != null && ok.has(id)) return [sx, sy]; } return null; })()");
    const why = spot ? null : await read("(() => { const t = window.__marcam.state.tree; const l = t.pick?.list || []; return { mesh: !!t.pickMesh, n: l.length, first: l[0] ? Object.keys(l[0]).join(' ') : '', kinds: [...new Set(l.map((x) => x.kind))].join(' '), regions: t.regions?.list?.length || 0 }; })()");
    const under = await read(`(() => { const v = window.__marcam.state.three, t = window.__marcam.state.tree; const el = v.renderer.domElement, rc = el.getBoundingClientRect(); const ray = new v.THREE.Raycaster(); const cast = (sx, sy) => { ray.setFromCamera(new v.THREE.Vector2(((sx - rc.left) / rc.width) * 2 - 1, -((sy - rc.top) / rc.height) * 2 + 1), v.camera); return ray; }; if (!${JSON.stringify(spot)}) return { moved: false }; const [px, py] = ${JSON.stringify(spot || [0, 0])}; const hit = cast(px, py).intersectObject(t.pickMesh)[0]; if (!hit) return { moved: false }; const P = hit.point.clone(); const r = cast(${at[0]}, ${at[1]}).ray; const Q = r.origin.clone().add(r.direction.clone().multiplyScalar(P.clone().sub(r.origin).dot(r.direction))); const d = P.clone().sub(Q); v.camera.position.add(d); v.controls.target.add(d); v.camera.updateMatrixWorld(); v.controls.update(); const h2 = cast(${at[0]}, ${at[1]}).intersectObject(t.pickMesh)[0]; const id = h2 ? t.regions.list[t.regions.of[h2.faceIndex]]?.id : null; return { moved: true, id, pickable: !!id && (t.pick?.list || []).some((x) => (x.faces || []).includes(id)) }; })()`);
    await sleep(1000);
    const reached = !!under?.pickable;
    const hit = async (p) => {
      for (const ty of ["mouseMoved", "mousePressed", "mouseReleased"]) await S("Input.dispatchMouseEvent", { type: ty, x: p[0], y: p[1], button: ty === "mouseMoved" ? "none" : "left", clickCount: ty === "mouseMoved" ? 0 : 1 });
      await sleep(800);
    };
    const before = await picks();
    await hit(at);
    await hit(at);
    const afterStock = await picks();
    const play = await where("#vtPlay");
    const canPlay = play && !(await read("document.getElementById('vtPlay').disabled"));
    if (canPlay) {
      await hit(play);
      await sleep(1000);
      // (stopped as it was started: Play's own button, the picks still what they were)
      if (await read("!!window.__marcam.state.machining?.playing")) await hit(play);
      await sleep(800);
    }
    const afterPlay = await picks();
    await shot("toolbar_no_pick");
    check("With an operation picking and a face it can pick under the Simulated stock button: clicks on the view's toolbar (Simulated stock, Play) pick nothing, the operation still picking",
      reached && before.picking && afterStock.picking && afterStock.sel === before.sel && afterStock.notes === "" && afterPlay.sel === before.sel && afterPlay.notes === "",
      JSON.stringify({ spot, why, under, before, afterStock, canPlay: !!canPlay, afterPlay }));
    await clean("toolbar clicks pick nothing");
  }
  if (want("playback operation marks")) {
    // (Mar: "the simulation playback should have snap markers in the time line for each op. the
    // time line should be colored to match the operations"; "buttons that rewind or fast forward to
    // the next operation boundary and the arrow keys should do that also"; "space should pause/play")
    // the plate's playback open: under its bar each operation's stretch in its legend colour, a
    // mark where it starts; dragged near a mark it snaps there; ⏭ ⏮ and the arrow keys go from
    // start to start, the arrows on the bar itself one move; Space plays and pauses with the
    // pointer off the view
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; const s = document.getElementById('example'); s.value = 'plate'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#loadExample");
    await settled();
    if (!(await where("#simPlay"))) {
      await waitFor(() => read("!document.getElementById('vtPlay').disabled"), "the play button enabled", 120000 * SLACK).catch(() => {});
      await click("#vtPlay");
      await waitFor(() => where("#simPlay"), "the playback's controls", 120000 * SLACK).catch(() => {});
      await sleep(500);
      if (/Pause/.test(await read("document.getElementById('simPlay').textContent"))) await click("#simPlay");
    }
    await settled();
    const strip = await read(`(() => {
      const m = window.__marcam.state.machining, s = m.session, n = s.segments;
      const legend = Object.fromEntries([...document.querySelectorAll('#opLegend input[type=color]')].map((e) => [e.dataset.tag, e.value]));
      const hex = (rgb) => '#' + rgb.match(/\\d+/g).slice(0, 3).map((v) => (+v).toString(16).padStart(2, '0')).join('');
      const tags = []; let prev = null; for (let k = 0; k < n; k++) { const t = s.path[7 * k + 6]; if (t !== prev) tags.push({ at: k, tag: t }); prev = t; }
      const box = document.getElementById('simOps'), bar = document.getElementById('simScrub').getBoundingClientRect(), br = box.getBoundingClientRect();
      const segs = [...box.querySelectorAll('.simop')].map((e) => ({ tag: e.dataset.tag, at: +e.dataset.at, color: hex(getComputedStyle(e).backgroundColor), left: +((e.getBoundingClientRect().left - br.left) / br.width).toFixed(4), shown: e.getBoundingClientRect().width > 0 }));
      return { n, tags, segs, legend, under: br.top >= bar.top && br.top <= bar.bottom + 8 && br.width > bar.width * 0.8 };
    })()`);
    await shot("playback_op_marks");
    const near = (a, b, e) => Math.abs(a - b) <= e;
    check("playback operation marks: under the bar each operation's stretch in its legend colour, starting where it starts along the bar",
      strip.segs.length >= 3 && strip.segs.length === strip.tags.length && strip.under &&
      strip.segs.every((g, i) => g.at === strip.tags[i].at && g.color === strip.legend[g.tag] && near(g.left, g.at / strip.n, 0.002)),
      JSON.stringify(strip));
    const marks = strip.tags.map((t) => t.at).filter((a) => a > 0);
    const pos = () => read("+document.getElementById('simScrub').value");
    // dragged with the pointer to a few pixels past the second operation's start: put on it
    const sr = await read("(() => { const r = document.getElementById('simScrub').getBoundingClientRect(); return [r.left, r.top + r.height / 2, r.width]; })()");
    const xOf = (at) => sr[0] + 8 + ((sr[2] - 16) * at) / strip.n;
    await drag([xOf(0), sr[1]], [xOf(marks[0]) + 3, sr[1]]);
    await sleep(1500);
    const snapped = await pos();
    check("playback operation marks: the bar dragged a few pixels past an operation's start snaps to it", snapped === marks[0], JSON.stringify({ snapped, mark: marks[0] }));
    // ⏭ ⏮ from the start
    await read("(() => { document.getElementById('simScrub').value = '0'; document.getElementById('simScrub').dispatchEvent(new Event('input', { bubbles: true })); return true; })()");
    await sleep(800);
    const steps = [];
    await click("#simNextOp");
    await sleep(800);
    steps.push(await pos());
    await click("#simNextOp");
    await sleep(800);
    steps.push(await pos());
    await click("#simPrevOp");
    await sleep(800);
    steps.push(await pos());
    check("playback operation marks: ⏭ goes to the next operation's start, again to the one after; ⏮ back to the one before",
      steps[0] === marks[0] && steps[1] === marks[1] && steps[2] === marks[0], JSON.stringify({ steps, marks }));
    // the arrow keys, the page focused (the pointer off the view)
    await read("(() => { document.activeElement?.blur?.(); return true; })()");
    await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: 5, y: 5 });
    const arrows = [];
    await key("ArrowRight");
    await sleep(800);
    arrows.push(await pos());
    await key("ArrowLeft");
    await sleep(800);
    arrows.push(await pos());
    // on the bar itself: one move (Mar)
    await read("(() => { document.getElementById('simScrub').focus(); return true; })()");
    await key("ArrowRight");
    await sleep(800);
    arrows.push(await pos());
    check("playback operation marks: Right and Left arrows go to the next and back; on the bar itself Right steps one move",
      arrows[0] === marks[1] && arrows[1] === marks[0] && arrows[2] === marks[0] + 1, JSON.stringify({ arrows, marks }));
    // Space with the bar focused, the pointer off the view: plays; again: pauses
    const playing = () => read("!!window.__marcam.state.machining.playing");
    // (the speed as the page starts with it, x10: the slider keeps what the sections before it left, and at
    // x1000 the plate plays through in well under a second and stops at its end by itself, before p1 is read)
    await read("(() => { const s = document.getElementById('simSpeed'); s.value = '1'; s.dispatchEvent(new Event('input')); s.dispatchEvent(new Event('change')); return true; })()");
    const at = () => read("window.__marcam.machining.state.pos");
    const pos0 = await at();
    await key(" ");
    await sleep(1200);
    const p1 = await playing();
    const pos1 = await at();
    await key(" ");
    await sleep(500);
    const p2 = await playing();
    const pos2 = await at();
    await sleep(600);
    const pos3 = await at();
    const state = await read("(() => { const m = window.__marcam.machining.state; return { session: !!m.session, expanded: m.expanded, open: m.open, busy: m.busy, swapping: m.swapping, playing: m.playing, pos: m.pos, segments: m.session?.segments, speed: document.getElementById('simSpeed')?.value, stock: !!m.stock, resim: window.__marcam.resimPending(), idle: window.__marcam.planIdle(), focus: document.activeElement?.id || document.activeElement?.tagName }; })()");
    check("playback operation marks: Space plays and pauses with the pointer off the view (the bar focused)", p1 && !p2 && pos1 > pos0 && pos3 === pos2, JSON.stringify({ p1, p2, pos: [pos0, pos1, pos2, pos3], state }));
    const bad = await read(`(() => { const vis = ${VISIBLE}; const e = document.getElementById('error'); return e && vis(e) ? e.textContent.trim() : ''; })()`);
    check("playback operation marks: no red error", !bad, bad);
  }
  if (want("parting right through")) {
    // (Mar: "parting operations should be allowed to go all the way through") the knob, a
    // parting added: its Right through box unticked (a neck, as before); ticked: no neck ring nor
    // depth handle in the view, the G-code's cut "right through", its tip 0.2 mm past the axis,
    // a depth typed under the neck not set back to it; Undo unticks it
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; const s = document.getElementById('example'); s.value = 'knob'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#loadExample");
    await settled();
    await read(`(() => { const s = document.getElementById('treeAddType'); s.value = 'parting'; s.dispatchEvent(new Event('change', { bubbles: true })); return s.value; })()`);
    await click("#treeAdd");
    const lib = await waitFor(() => where("dialog[open] .tp-row"), "the library", 6000).catch(() => null);
    if (lib) await click("dialog[open] .tp-row");
    await waitFor(() => read("!!document.querySelector('#opForm [name=through]')"), "its form", 60000);
    const planned = async () => {
      await sleep(800);
      await waitFor(() => read("document.body.dataset.state !== 'busy' && window.__marcam.planIdle()"), "planned", 300000 * SLACK).catch(() => {});
      await settled();
    };
    await planned();
    const look = () => read(`(() => {
      const vis = ${VISIBLE};
      const st = window.__marcam.state, g = window.__marcam.partingHandles.state;
      const f = document.getElementById('opForm');
      const op = st.tree.doc.setups.flatMap((s) => s.operations).find((o) => o.type === 'parting');
      let cut = '', low = Infinity;
      for (const p of st.result?.programs || []) { let on = false; for (const l of String(p.gcode || '').split('\\n')) { if (/^\\(---/.test(l)) { on = /parting at X/.test(l); if (on) cut = l; } if (!on) continue; const Z = /Z(-?[0-9.]+)/.exec(l); if (Z) low = Math.min(low, +Z[1]); } }
      const e = document.getElementById('error');
      return { stop: op?.stop_radius, box: !!f?.elements.through && vis(f.elements.through), ticked: !!f?.elements.through?.checked, through: !!op?.through, neck: !!g.neck?.visible, depth: !!g.ar?.visible, cut, low: Number.isFinite(low) ? +low.toFixed(3) : null, note: !!document.getElementById('neckNote'), error: e && vis(e) ? e.textContent.trim() : '', red: [...document.querySelectorAll('#tree .op-error')].filter((x) => vis(x)).map((x) => x.title) };
    })()`);
    const a = await look();
    check("parting right through: a new parting's Right through box in its form, unticked; it stops at a neck (neck ring and depth handle in the view)",
      a.box && !a.ticked && !a.through && a.neck && a.depth && /down to a radius/.test(a.cut) && !a.error, JSON.stringify(a));
    await read("(() => { const e = document.querySelector('#opForm [name=through]'); e.scrollIntoView({ block: 'center' }); return true; })()");
    await click("#opForm [name=through]");
    await planned();
    const b = await look();
    await shot("parting_right_through");
    // (the G-code's Z from the work zero: the axis is where the neck's cut was, less the neck)
    check("parting right through: ticked, the cut goes right through (said in the G-code), its tip 0.2 mm below the axis; no neck ring nor depth handle; nothing in red",
      b.ticked && b.through && !b.neck && !b.depth && /right through/.test(b.cut) && b.low != null && a.low != null && Math.abs(b.low - (a.low - Math.max(a.stop, 0.2) - 0.2)) < 0.01 && !b.error && !b.red.length, JSON.stringify({ a, b }));
    await typeInto("#opForm [name=stop_radius]", "0");
    await planned();
    const c = await look();
    check("parting right through: a depth of 0 typed is left as typed (no \"kept at 0.2 mm\" note)", !c.note && c.ticked, JSON.stringify(c));
    await read("document.activeElement?.blur?.(); true");
    await key("z", 2);
    await planned();
    await key("z", 2);
    await planned();
    const d = await look();
    check("parting right through: Undo takes it back to a neck", !d.through && d.neck && /down to a radius/.test(d.cut), JSON.stringify(d));
  }
  if (want("an operation's limits dragged in the view")) {
    // (Mar: each operation's X, Y, Z and A limits set by handles in the 3D view, as the
    // parting's are) the knob's rotary finishing selected: its region round the bar and handles
    // for its X range's ends, its A range's and the radius its tip stays above; each dragged sets
    // its field under Advanced and plans; typed, the handle follows; the camera stays put. Then
    // the plate's dome (a vise): X, Y and the floor
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    const load = async (name) => {
      await read(`(() => { window.confirm = () => true; const s = document.getElementById('example'); s.value = ${JSON.stringify(name)}; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()`);
      await click("#loadExample");
      await settled();
    };
    const planned = async () => {
      await sleep(800);
      await waitFor(() => read("document.body.dataset.state !== 'busy' && window.__marcam.planIdle()"), "planned", 300000 * SLACK).catch(() => {});
      await settled();
    };
    const look = () => read(`(() => {
      const vis = ${VISIBLE};
      const st = window.__marcam.state, rh = window.__marcam.rangeHandles, g = rh.state;
      const f = document.getElementById('opForm');
      const op = st.tree.doc.setups.flatMap((s) => s.operations).find((o) => o.id === st.tree.selected);
      const field = (n) => f?.elements[n]?.value ?? null;
      const at = {};
      for (const [k, n] of [['x_range', 2], ['y_range', 2], ['a_range', 2], ['floor', 1], ['min_radius', 1]]) for (let i = 0; i < n; i++) { const p = rh.screenOf(k, i); if (p) at[k + i] = p.map(Math.round); }
      const e = document.getElementById('error');
      return { shown: !!g.root?.visible, at, op: op && { x: op.x_range, y: op.y_range, a: op.a_range, floor: op.floor, minR: op.min_radius }, field: { x: field('x_range'), y: field('y_range'), a: field('a_range'), floor: field('floor'), minR: field('min_radius') }, now: g.now && { x: g.now.x, y: g.now.y, a: g.now.a, floor: g.now.floor, minR: g.now.minR }, cam: st.three.camera.position.toArray().map((v) => +v.toFixed(3)), error: e && vis(e) ? e.textContent.trim() : '', red: [...document.querySelectorAll('#tree .op-error')].filter((x) => vis(x)).map((x) => x.title) };
    })()`);
    /** Where on the screen a world point is. */
    const screen = (xyz) => read(`(() => { const v = window.__marcam.state.three; const p = new v.THREE.Vector3(${xyz.join(",")}).project(v.camera); const r = v.renderer.domElement.getBoundingClientRect(); return [r.left + ((p.x + 1) / 2) * r.width, r.top + ((1 - p.y) / 2) * r.height]; })()`);
    /** A handle's world position, moved `mm` along its own drag direction (key, end). */
    const ahead = (k, i, mm) => read(`(() => { const v = window.__marcam.state.three, g = window.__marcam.rangeHandles.state; const h = g.handles.find((x) => x.userData.key === ${JSON.stringify(k)} && x.userData.i === ${i}); const p = new v.THREE.Vector3(); h.getWorldPosition(p); const d = ${JSON.stringify(k)} === 'x_range' ? new v.THREE.Vector3(1, 0, 0) : ${JSON.stringify(k)} === 'y_range' ? new v.THREE.Vector3(0, 1, 0).applyQuaternion(g.box.quaternion) : ${JSON.stringify(k)} === 'floor' ? new v.THREE.Vector3(0, 0, 1).applyQuaternion(g.box.quaternion) : new v.THREE.Vector3(0, p.y, p.z).normalize(); if (d.length() < 0.5) d.set(0, 0, 1); p.addScaledVector(d, ${mm}); p.project(v.camera); const r = v.renderer.domElement.getBoundingClientRect(); return [r.left + ((p.x + 1) / 2) * r.width, r.top + ((1 - p.y) / 2) * r.height]; })()`);
    const near = (a, b, tol) => a != null && b != null && Math.abs(+a - +b) <= tol;
    // ---- on the 4th axis: the knob's rotary finishing
    await load("knob_finish");
    await click("#tree .tree-op[data-op=op2] .tree-label");
    await settled();
    const k0 = await look();
    await shot("limits_rotary_selected");
    check("the knob's rotary finishing selected: its region and handles in the view, for its X range's two ends, its A range's two ends and the radius its tip stays above",
      k0.shown && k0.at.x_range0 && k0.at.x_range1 && k0.at.a_range0 && k0.at.a_range1 && k0.at.min_radius0 && !k0.at.y_range0 && !k0.at.floor0 && JSON.stringify(k0.now.x) === JSON.stringify(k0.op.x) && !k0.error, JSON.stringify(k0));
    // X's first end dragged 3 mm along the bar
    await drag(k0.at.x_range0, await ahead("x_range", 0, 3), 12);
    await planned();
    const k1 = await look();
    await shot("limits_rotary_x_dragged");
    check("its X range's first end dragged 3 mm along the bar: the field under Advanced, the operation and the handle there, the other end as it was, the camera where it was, nothing in red",
      near(k1.op.x?.[0], k0.op.x[0] + 3, 0.5) && k1.op.x[1] === k0.op.x[1] && k1.field.x === k1.op.x.join(", ") && near(k1.now.x[0], k1.op.x[0], 0.001) && JSON.stringify(k1.cam) === JSON.stringify(k0.cam) && !k1.error && !k1.red.length, JSON.stringify({ k0: k0.op, k1 }));
    // A: a whole turn, its start dragged round 40° the way A grows (A 0 on top, 90 towards +Y)
    const aAt = await read("(() => { const g = window.__marcam.rangeHandles.state; const p = new window.__marcam.state.three.THREE.Vector3(); g.ha[0].getWorldPosition(p); return [p.x, Math.hypot(p.y, p.z)]; })()");
    const to = await screen([aAt[0], aAt[1] * Math.sin((40 * Math.PI) / 180), aAt[1] * Math.cos((40 * Math.PI) / 180)]);
    await drag(k1.at.a_range0, to, 16);
    await planned();
    const k2 = await look();
    await shot("limits_rotary_a_dragged");
    check("its A range (a whole turn) dragged 40° round from the top: from about 40° to 360°, set in the field and the operation, nothing in red",
      Array.isArray(k2.op.a) && near(k2.op.a[0], 40, 6) && k2.op.a[1] === 360 && k2.field.a === k2.op.a.join(", ") && !k2.error && !k2.red.length, JSON.stringify(k2));
    // the radius the tip stays above, dragged 4 mm out
    await drag(k2.at.min_radius0, await ahead("min_radius", 0, 4), 12);
    await planned();
    const k3 = await look();
    await shot("limits_rotary_radius_dragged");
    check("the radius its tip stays above dragged 4 mm out from the axis: about 4 in the field and the operation",
      near(k3.op.minR, 4, 0.6) && near(k3.field.minR, k3.op.minR, 0.001) && !k3.error, JSON.stringify(k3));
    // typed: the handles follow
    await read("(() => { const d = document.getElementById('opAdvanced'); if (d) d.open = true; document.querySelector('#opForm [name=x_range]').scrollIntoView({ block: 'center' }); return true; })()");
    await typeInto("#opForm [name=x_range]", "-15, 0.6");
    await planned();
    const k4 = await look();
    check("its X range typed (-15, 0.6): the handles there", near(k4.now.x[0], -15, 0.001) && near(k4.now.x[1], 0.6, 0.001) && JSON.stringify(k4.op.x) === "[-15,0.6]", JSON.stringify(k4));
    // (the Material left thread: a drag begun on the middle of the part, to turn the view, moved
    // a range handle there) a drag from the middle of the view turns the view; no limit moves
    const mid = await read("(() => { const r = window.__marcam.state.three.renderer.domElement.getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2]; })()");
    await drag(mid, [mid[0] + 80, mid[1] + 30], 12);
    await settled();
    const k5 = await look();
    check("a drag begun on the middle of the part turns the view, not a limit: the camera moved, the operation's X, A and radius as they were",
      JSON.stringify(k5.cam) !== JSON.stringify(k4.cam) && JSON.stringify(k5.op) === JSON.stringify(k4.op), JSON.stringify({ k4: { cam: k4.cam, op: k4.op }, k5: { cam: k5.cam, op: k5.op } }));
    // (Mar: "there needs to be a way to reset them to full range") a handle double-clicked: its
    // limit back to its full range (A: the whole turn; X: the part's ends)
    const dbl = async (p) => {
      for (const n of [1, 2]) {
        await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: p[0], y: p[1] });
        await S("Input.dispatchMouseEvent", { type: "mousePressed", x: p[0], y: p[1], button: "left", clickCount: n });
        await S("Input.dispatchMouseEvent", { type: "mouseReleased", x: p[0], y: p[1], button: "left", clickCount: n });
      }
    };
    await dbl(k5.at.a_range0);
    await planned();
    const k6 = await look();
    await dbl(k6.at.x_range0);
    await planned();
    const k7 = await look();
    const ends = await read("window.__marcam.rangeHandles.state.now.ends");
    await shot("limits_reset_full");
    check("its A range's handle double-clicked: the whole turn again (0, 360); its X range's: the part's ends; in the fields and the operation, nothing in red",
      JSON.stringify(k6.op.a) === "[0,360]" && k6.field.a === "0, 360" && Array.isArray(k7.op.x) && Math.abs(k7.op.x[0] - ends[0]) < 0.02 && Math.abs(k7.op.x[1] - ends[1]) < 0.02 && JSON.stringify(k7.op.a) === "[0,360]" && !k7.error && !k7.red.length, JSON.stringify({ k5: k5.op, k6: k6.op, k7: k7.op, ends }));
    await clean("an operation's limits on the 4th axis");
    // ---- on a vise: the plate's dome (3D finishing)
    await load("plate");
    await click("#tree .tree-op .tree-label", "^Dome");
    await settled();
    const p0 = await look();
    await shot("limits_vise_selected");
    check("the plate's dome selected: its region (a box) and handles for its X range's ends, its Y range's ends and its floor; no A or radius handles",
      p0.shown && p0.at.x_range0 && p0.at.x_range1 && p0.at.y_range0 && p0.at.y_range1 && p0.at.floor0 && !p0.at.a_range0 && !p0.at.min_radius0 && !p0.error, JSON.stringify(p0));
    await drag(p0.at.y_range1, await ahead("y_range", 1, -4), 12);
    await planned();
    const p1 = await look();
    await shot("limits_vise_y_dragged");
    check("its Y range's second end dragged 4 mm in: 4 mm less in the field and the operation, the first end as it was",
      near(p1.op.y?.[1], p0.op.y[1] - 4, 0.5) && p1.op.y[0] === p0.op.y[0] && p1.field.y === p1.op.y.join(", ") && JSON.stringify(p1.cam) === JSON.stringify(p0.cam) && !p1.error, JSON.stringify({ p0: p0.op, p1 }));
    await drag(p1.at.floor0, await ahead("floor", 0, 1.5), 12);
    await planned();
    const p2 = await look();
    await shot("limits_vise_floor_dragged");
    check("its floor dragged 1.5 mm up: in the field and the operation", near(p2.op.floor, p1.op.floor + 1.5, 0.3) && !p2.error, JSON.stringify({ was: p1.op.floor, p2 }));
    // another operation without X, Y or floor limits (the bore): only its top and depth
    await click("#tree .tree-op .tree-label", "^Bore");
    await settled();
    const p3 = await look();
    const p3z = await read("[window.__marcam.rangeHandles.screenOf('top', 0), window.__marcam.rangeHandles.screenOf('depth', 0)].map((p) => !!p)");
    check("an operation with no X, Y or floor limits selected (the bore): no X, Y or floor handles, only its top's and depth's", p3.shown && !p3.at.x_range0 && !p3.at.y_range0 && !p3.at.floor0 && p3z[0] && p3z[1], JSON.stringify({ p3, p3z }));
    await clean("an operation's limits on a vise");
  }
  // ---------------------------------------------------------------- facing handles
  // (Mar: "3axis facing should have handles to set full boundary as well as depth") the plate, a
  // Facing (3-axis) added as a person adds it: the area it faces drawn as a box with a handle on
  // each side (X start and end, Y start and end) and one at the bottom of the cut. Each dragged with
  // real mouse moves (and a pause mid-drag: nothing applied under the hand): the box and the field
  // follow live, nothing planned; let go, one edit and one plan, the facing's passes there, the
  // camera unmoved. Then the X end with Shift held: 0.01 mm steps, a tenth as far, no jump
  if (want("facing handles")) {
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
    const planned = async () => {
      await sleep(800);
      await waitFor(() => read("document.body.dataset.state !== 'busy' && window.__marcam.planIdle()"), "planned", 300000 * SLACK).catch(() => {});
      await settled();
    };
    await planned();
    await read("window.__marcam.setView('iso', {})");
    await sleep(1500);
    const look = () => read(`(() => {
      const vis = ${VISIBLE};
      const st = window.__marcam.state, rh = window.__marcam.rangeHandles, g = rh.state;
      const f = document.getElementById('opForm');
      const op = st.tree.doc.setups.flatMap((s) => s.operations).find((o) => o.id === st.tree.selected);
      const at = {};
      for (const [k, n] of [['x_range', 2], ['y_range', 2], ['depth', 1], ['top', 1]]) for (let i = 0; i < n; i++) { const p = rh.screenOf(k, i); if (p) at[k + i] = p.map(Math.round); }
      // the facing's cutting moves: their extents
      let ext = null;
      for (const p of st.result?.programs || []) { const ops = (p.toolpath?.ops || []).filter((o) => o.start != null).sort((a, b) => a.start - b.start); const k = ops.findIndex((o) => o.id === op?.id); if (k < 0) continue; const end = k + 1 < ops.length ? ops[k + 1].start : p.toolpath.points.length / 4; const P = p.toolpath.points; const e = [Infinity, -Infinity, Infinity, -Infinity, Infinity]; for (let i = ops[k].start; i < end; i++) { if (!(P[4 * i + 3] % 2)) continue; e[0] = Math.min(e[0], P[4 * i]); e[1] = Math.max(e[1], P[4 * i]); e[2] = Math.min(e[2], P[4 * i + 1]); e[3] = Math.max(e[3], P[4 * i + 1]); e[4] = Math.min(e[4], P[4 * i + 2]); } ext = e.map((x) => +x.toFixed(3)); }
      const e = document.getElementById('error');
      return { type: op?.type, id: op?.id, shown: !!g.root?.visible, box: !!g.box?.visible, at, op: op && { x: op.x_range ?? null, y: op.y_range ?? null, depth: op.depth }, field: { x: f?.elements.x_range?.value ?? null, y: f?.elements.y_range?.value ?? null, depth: f?.elements.depth?.value ?? null }, now: g.now && { x: g.now.x, y: g.now.y, zBot: g.now.zBot, zTop: g.now.zTop }, ext, plans: window.__marcam.calls.planAndPost || 0, cam: st.three.camera.position.toArray().map((v) => +v.toFixed(3)), error: e && vis(e) ? e.textContent.trim() : '', red: [...document.querySelectorAll('#tree .op-error')].filter((x) => vis(x)).map((x) => x.title), readout: document.getElementById('rangeReadout')?.classList.contains('hidden') ? '' : document.getElementById('rangeReadout')?.textContent || '' };
    })()`);
    /** Where a handle would be on the screen moved \`mm\` along its line (key, end). */
    const ahead = (k, i, mm) => read(`(() => { const v = window.__marcam.state.three, g = window.__marcam.rangeHandles.state; const h = g.handles.find((x) => x.userData.key === ${JSON.stringify(k)} && x.userData.i === ${i}); const p = new v.THREE.Vector3(); h.getWorldPosition(p); const d = ${JSON.stringify(k)} === 'x_range' ? new v.THREE.Vector3(1, 0, 0) : ${JSON.stringify(k)} === 'y_range' ? new v.THREE.Vector3(0, 1, 0) : new v.THREE.Vector3(0, 0, 1); p.addScaledVector(d, ${mm}); p.project(v.camera); const r = v.renderer.domElement.getBoundingClientRect(); return [r.left + ((p.x + 1) / 2) * r.width, r.top + ((1 - p.y) / 2) * r.height]; })()`);
    const near = (a, b, tol) => a != null && b != null && Math.abs(+a - +b) <= tol;
    const tenth = (x) => Math.abs(x * 10 - Math.round(x * 10)) < 1e-6;
    const hundredth = (x) => Math.abs(x * 100 - Math.round(x * 100)) < 1e-6;
    // (the project's edits as they land: the facing's area and depth)
    await read(`(() => { const j = document.getElementById('job'); const seen = window.__faceSeen = []; const at = () => { try { const o = JSON.parse(j.value).setups.flatMap((s) => s.operations).find((o) => o.id === window.__marcam.state.tree.selected); return JSON.stringify([o?.x_range, o?.y_range, o?.depth]); } catch { return null; } }; let last = at(); clearInterval(window.__faceWatch); window.__faceWatch = setInterval(() => { const v = at(); if (v !== last) seen.push(v), (last = v); }, 10); return true; })()`);
    const f0 = await look();
    await shot("facing_handles_selected");
    check("a Facing (3-axis) added to the plate and selected: its area drawn as a box with handles for X's two ends, Y's two ends and the bottom of the cut, its area the stock's (nothing set), planned, nothing in red",
      f0.type === "face" && f0.shown && f0.box && f0.at.x_range0 && f0.at.x_range1 && f0.at.y_range0 && f0.at.y_range1 && f0.at.depth0 && f0.op.x == null && f0.op.y == null && !!f0.ext && !f0.error && !f0.red.length, JSON.stringify(f0));
    /** A handle dragged with real moves, a pause of 1.2 s on the way (nothing applied under the
     *  hand), the box and field seen mid-drag; `shift`: Shift held from the start. */
    const dragHandle = async (k, i, mm, name, { shift = false, steps = 14 } = {}) => {
      const from = (await look()).at[k + i];
      const to = await ahead(k, i, mm);
      const mods = shift ? 8 : 0;
      const pre = await look();
      await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: from[0], y: from[1] });
      await sleep(50);
      await S("Input.dispatchMouseEvent", { type: "mousePressed", x: from[0], y: from[1], button: "left", clickCount: 1, modifiers: mods });
      const fields = [];
      let mid = null;
      for (let s = 1; s <= steps; s++) {
        await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: from[0] + ((to[0] - from[0]) * s) / steps, y: from[1] + ((to[1] - from[1]) * s) / steps, button: "left", buttons: 1, modifiers: mods });
        await sleep(30);
        if (s === Math.round(steps * 0.6)) {
          await sleep(1200);
          mid = await look();
          await shot(`${name}_mid_drag`);
        }
        fields.push(await read(`document.getElementById('opForm')?.elements[${JSON.stringify(k === "top" ? "top" : k)}]?.value ?? ''`));
      }
      const held = await look();
      await S("Input.dispatchMouseEvent", { type: "mouseReleased", x: to[0], y: to[1], button: "left", clickCount: 1, modifiers: mods });
      await planned();
      const after = await look();
      return { pre, mid, held, after, fields };
    };
    const edits0 = () => read("window.__faceSeen.length");
    const results = {};
    for (const [k, i, mm, label] of [["x_range", 0, 6, "X start"], ["x_range", 1, -9, "X end"], ["y_range", 0, 4, "Y start"], ["y_range", 1, -5, "Y end"], ["depth", 0, -1.2, "the depth"]]) {
      const e0 = await edits0();
      const r = await dragHandle(k, i, mm, `facing_${k}${i}`);
      const e1 = await edits0();
      results[label] = r;
      const pi = k === "depth" ? null : i;
      const live = k === "depth" ? r.mid?.now && near(r.mid.now.zBot, r.pre.now.zBot + mm * 0.6, 0.6) && r.mid.field.depth !== r.pre.field.depth
        : r.mid?.now && near(r.mid.now[k === "x_range" ? "x" : "y"][pi], r.pre.now[k === "x_range" ? "x" : "y"][pi] + mm * 0.6, 0.6) && r.mid.field[k === "x_range" ? "x" : "y"] !== r.pre.field[k === "x_range" ? "x" : "y"];
      // (the handle moved on the screen with it)
      const px = r.mid?.at[k + i] ? Math.hypot(r.mid.at[k + i][0] - r.pre.at[k + i][0], r.mid.at[k + i][1] - r.pre.at[k + i][1]) : 0;
      const moved = px > 2;
      check(`facing handles: ${label} dragged (real moves, a 1.2 s pause on the way): the box, its handle and the field follow live, the readout says it, nothing applied or planned while held`,
        !!live && moved && /mm|\d/.test(r.mid?.readout || "") && r.mid.plans === r.pre.plans && r.held.plans === r.pre.plans && JSON.stringify(r.mid.op) === JSON.stringify(r.pre.op),
        JSON.stringify({ px: +px.toFixed(1), pre: r.pre.now, mid: r.mid && { now: r.mid.now, field: r.mid.field, readout: r.mid.readout, plans: r.mid.plans, op: r.mid.op }, prePlans: r.pre.plans }));
      const a = r.after, p = r.pre;
      let landed;
      if (k === "depth") landed = near(a.op.depth, p.op.depth - mm, 0.3) && tenth(a.op.depth) && a.ext && near(a.ext[4], p.ext[4] + mm, 0.31);
      else {
        const key = k === "x_range" ? "x" : "y", e = k === "x_range" ? [0, 1] : [2, 3];
        landed = Array.isArray(a.op[key]) && near(a.op[key][i], p.now[key][i] + mm, 0.3) && a.op[key].every(tenth) && a.field[key] === a.op[key].join(", ") && a.ext && near(a.ext[e[i]], p.ext[e[i]] + mm, 0.31) && near(a.ext[e[1 - i]], p.ext[e[1 - i]], 0.001);
      }
      check(`facing handles: ${label} let go: one edit, one plan, the facing's passes moved with it (0.1 mm steps), the camera unmoved, nothing in red`,
        landed && e1 - e0 === 1 && a.plans - p.plans === 1 && JSON.stringify(a.cam) === JSON.stringify(p.cam) && !a.error && !a.red.length,
        JSON.stringify({ op: [p.op, a.op], field: a.field, ext: [p.ext, a.ext], edits: e1 - e0, plans: a.plans - p.plans, cam: [p.cam, a.cam], error: a.error, red: a.red }));
    }
    // Shift held: the X end in 0.01 mm steps, a tenth as far for the same travel
    const e0 = await edits0();
    const sh = await dragHandle("x_range", 1, 8, "facing_x_end_fine", { shift: true, steps: 20 });
    const e1 = await edits0();
    const xs = sh.fields.map((t) => +t.split(",")[1]).filter(Number.isFinite);
    const moved = sh.after.op.x[1] - sh.pre.now.x[1];
    check("facing handles: Shift held, the X end moves in 0.01 mm steps (off the 0.1 grid seen), about a tenth of the travel, the readout says fine; let go, one edit and one plan",
      xs.length > 5 && xs.every(hundredth) && xs.some((x) => !tenth(x)) && moved > 0.3 && moved < 1.6 && /fine/.test(sh.mid?.readout || "") && e1 - e0 === 1 && sh.after.plans - sh.pre.plans === 1 && !sh.after.error,
      JSON.stringify({ xs, moved, readout: sh.mid?.readout, edits: e1 - e0, plans: sh.after.plans - sh.pre.plans }));
    // double-clicked: the X range back to the stock's (emptied), planned once
    const z0 = await look();
    const p = z0.at.x_range0;
    await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: p[0], y: p[1] });
    for (const c of [1, 2]) {
      await S("Input.dispatchMouseEvent", { type: "mousePressed", x: p[0], y: p[1], button: "left", clickCount: c });
      await S("Input.dispatchMouseEvent", { type: "mouseReleased", x: p[0], y: p[1], button: "left", clickCount: c });
    }
    await planned();
    const z1 = await look();
    await shot("facing_handles_reset");
    check("facing handles: an X handle double-clicked: the X range emptied (the stock's again), the passes back over the stock's length",
 z1.type === "face" && z1.op.x == null && z1.field.x === "" && z1.ext && near(z1.ext[0], f0.ext[0], 0.001) && near(z1.ext[1], f0.ext[1], 0.001) && !z1.error, JSON.stringify({ op: z1.op, field: z1.field, ext: [f0.ext, z1.ext] }));
    await read("(() => { clearInterval(window.__faceWatch); return true; })()");
    await clean("facing handles");
  }
  // (Mar: "flowline should get definable Y extents using gizmo handles") the finned hub on the 4th
  // axis, a rotary flowline on both blade sides: selected, its Y range shown as two planes across
  // the bar with a handle each past the part's free end; each handle dragged like a person would
  // (real moves): the field follows live, nothing planned while held, one edit and one plan on
  // release; every feed move's Y in the G-code then inside the range, still cutting; double-click
  // a handle: that end back to no limit. In light and in dark.
  if (want("flowline y extents")) {
    const scheme0 = ["dark", "light"].find((x) => process.argv.includes(`--${x}`));
    await S("Emulation.setEmulatedMedia", { features: [{ name: "prefers-color-scheme", value: "light" }] });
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
    const jobOps = "JSON.parse(document.getElementById('job').value).setups[0].operations";
    await read("(() => { const s = document.getElementById('treeAddType'); s.value = 'rotary_flowline'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#treeAdd");
    const lib = await waitFor(() => where("dialog[open] .tp-row", "Ball nose 3\.175 x 22"), "the library", 8000).catch(() => null);
    if (lib) await click("dialog[open] .tp-row", "Ball nose 3\.175 x 22");
    await waitFor(() => read(`${jobOps}.length > 0`), "rotary flowline added", 60000);
    const id = await read(`${jobOps}[0].id`);
    if (!(await where("#opForm [data-seg-for=sides]"))) await click(`#tree .tree-op[data-op="${id}"] .tree-label`);
    await waitFor(() => where("#opForm [data-seg-for=sides]"), "Blade sides in its form", 20000);
    await read("(() => { const s = document.querySelector('#opForm [name=sides]'); s.value = 'both'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await waitFor(() => read(`${jobOps}[0].sides === 'both'`), "both sides", 20000).catch(() => {});
    await settled();
    if (await read(`document.querySelector('#tree .tree-op[data-op="${id}"] .op-state')?.dataset.state === 'paused'`)) await click(`#tree .tree-op[data-op="${id}"] .op-state`);
    const planned = async () => {
      await sleep(800);
      await waitFor(() => read("document.body.dataset.state !== 'busy' && window.__marcam.planIdle()"), "planned", 600000 * SLACK).catch(() => {});
      await settled();
    };
    await planned();
    await read("window.__marcam.setView('iso', {})");
    await sleep(1500);
    const look = () => read(`(() => {
      const vis = ${VISIBLE};
      const st = window.__marcam.state, rh = window.__marcam.rangeHandles, g = rh.state;
      const f = document.getElementById('opForm');
      const op = ${jobOps}[0];
      const at = {};
      for (let i = 0; i < 2; i++) { const p = rh.screenOf('y_range', i); if (p) at['y' + i] = p.map(Math.round); }
      // every feed move's Y in the G-code (G1 to the next G0), and how many there are
      const nl = String.fromCharCode(10), gc = (st.result?.programs || []).map((p) => p.gcode || '').join(nl);
      let feed = false, y = 0, n = 0, lo = Infinity, hi = -Infinity;
      for (const l0 of gc.split(nl)) { const l = l0.split('(')[0].split(';')[0]; if (/^G0+(?![0-9])| G0 /.test(l)) feed = false; if (/^G0*1(?![0-9])/.test(l)) feed = true; const m = l.match(/Y(-?[0-9.]+)/); if (m) y = +m[1]; if (feed && /[XYZA]-?[0-9.]/.test(l)) { n++; lo = Math.min(lo, y); hi = Math.max(hi, y); } }
      const e = document.getElementById('error');
      return { shown: !!g.root?.visible, planes: !!g.yPlanes?.visible, at, op: op?.y_range ?? null, field: f?.elements.y_range?.value ?? null, now: g.now?.y ?? null, R: g.now?.R ?? null, feeds: n, ylo: n ? +lo.toFixed(3) : null, yhi: n ? +hi.toFixed(3) : null, plans: window.__marcam.calls.planAndPost || 0, cam: st.three.camera.position.toArray().map((v) => +v.toFixed(3)), error: e && vis(e) ? e.textContent.trim() : '', red: [...document.querySelectorAll('#tree .op-error')].filter((x) => vis(x)).map((x) => x.title), readout: document.getElementById('rangeReadout')?.classList.contains('hidden') ? '' : document.getElementById('rangeReadout')?.textContent || '', dark: matchMedia('(prefers-color-scheme: dark)').matches };
    })()`);
    const ahead = (i, mm) => read(`(() => { const v = window.__marcam.state.three, g = window.__marcam.rangeHandles.state; const h = g.handles.find((x) => x.userData.key === 'y_range' && x.userData.i === ${i} && x.visible); const p = new v.THREE.Vector3(); h.getWorldPosition(p); p.y += ${mm}; p.project(v.camera); const r = v.renderer.domElement.getBoundingClientRect(); return [r.left + ((p.x + 1) / 2) * r.width, r.top + ((1 - p.y) / 2) * r.height]; })()`);
    const near = (a, b, tol) => a != null && b != null && Math.abs(+a - +b) <= tol;
    const tenth = (x) => Math.abs(x * 10 - Math.round(x * 10)) < 1e-6;
    const y0 = await look();
    await shot("flowline_y_extents_selected");
    check("flowline y extents: a rotary flowline on both blade sides selected: its Y range drawn as two planes with a handle each, no limit set (the bar's radius either side), the field empty, planned with Y either side of the axis, nothing in red",
      y0.shown && y0.planes && !!y0.at.y0 && !!y0.at.y1 && y0.op == null && y0.field === "" && y0.feeds > 200 && y0.ylo < -0.5 && y0.yhi > 0.5 && !y0.error && !y0.red.length, JSON.stringify(y0));
    // each end dragged in to half of how far the passes went that way
    const want2 = [Math.round(y0.ylo * 5) / 10, Math.round(y0.yhi * 5) / 10];
    let prev = y0;
    for (const i of [1, 0]) {
      const from = prev.at["y" + i], mm = want2[i] - prev.now[i];
      const to = await ahead(i, mm);
      await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: from[0], y: from[1] });
      await sleep(50);
      await S("Input.dispatchMouseEvent", { type: "mousePressed", x: from[0], y: from[1], button: "left", clickCount: 1 });
      let mid = null;
      const steps = 14;
      for (let s = 1; s <= steps; s++) {
        await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: from[0] + ((to[0] - from[0]) * s) / steps, y: from[1] + ((to[1] - from[1]) * s) / steps, button: "left", buttons: 1 });
        await sleep(30);
        if (s === Math.round(steps * 0.6)) {
          await sleep(1200);
          mid = await look();
          await shot(`flowline_y_extents_${i ? "max" : "min"}_mid_drag`);
        }
      }
      await S("Input.dispatchMouseEvent", { type: "mouseReleased", x: to[0], y: to[1], button: "left", clickCount: 1 });
      await planned();
      const after = await look();
      check(`flowline y extents: Y ${i ? "to" : "from"} dragged (real moves, a 1.2 s pause on the way): its handle, the planes and the field follow live, the readout says it, nothing planned while held`,
        !!mid && near(mid.now?.[i], prev.now[i] + mm * 0.6, 0.6) && mid.field !== prev.field && /Y/.test(mid.readout) && mid.plans === prev.plans && JSON.stringify(mid.op) === JSON.stringify(prev.op),
        JSON.stringify({ mid: mid && { now: mid.now, field: mid.field, readout: mid.readout, plans: mid.plans }, prev: { now: prev.now, plans: prev.plans } }));
      const r = after.op;
      check(`flowline y extents: Y ${i ? "to" : "from"} let go: one plan, the range set in 0.1 mm steps (the field says it), every feed move's Y in the G-code inside it, still cutting, the camera unmoved, nothing in red`,
        Array.isArray(r) && near(r[i], want2[i], 0.3) && r.every(tenth) && after.field === r.join(", ") && after.plans - prev.plans === 1 && after.feeds > 100 && after.ylo >= Math.min(...r) - 0.001 && after.yhi <= Math.max(...r) + 0.001 && JSON.stringify(after.cam) === JSON.stringify(prev.cam) && !after.error && !after.red.length,
        JSON.stringify({ op: r, field: after.field, want: want2, feeds: after.feeds, y: [after.ylo, after.yhi], plans: after.plans - prev.plans, error: after.error, red: after.red }));
      prev = after;
    }
    await shot("flowline_y_extents_set");
    // dark: the same, drawn in the dark scheme
    await S("Emulation.setEmulatedMedia", { features: [{ name: "prefers-color-scheme", value: "dark" }] });
    await sleep(1500);
    const dk = await look();
    await shot("flowline_y_extents_dark");
    check("flowline y extents: in the dark scheme the planes and both handles are shown, where they were, the range unchanged",
      dk.dark && dk.shown && dk.planes && !!dk.at.y0 && !!dk.at.y1 && JSON.stringify(dk.op) === JSON.stringify(prev.op), JSON.stringify(dk));
    await S("Emulation.setEmulatedMedia", { features: [{ name: "prefers-color-scheme", value: "light" }] });
    await sleep(800);
    // double-clicked: Y to back to no limit
    const z0 = await look();
    const p = z0.at.y1;
    await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: p[0], y: p[1] });
    for (const c of [1, 2]) {
      await S("Input.dispatchMouseEvent", { type: "mousePressed", x: p[0], y: p[1], button: "left", clickCount: c });
      await S("Input.dispatchMouseEvent", { type: "mouseReleased", x: p[0], y: p[1], button: "left", clickCount: c });
    }
    await planned();
    const z1 = await look();
    await shot("flowline_y_extents_reset");
    check("flowline y extents: a Y handle double-clicked: the range emptied (no limit), the passes go as far as before",
      z1.op == null && z1.field === "" && z1.feeds > 200 && near(z1.yhi, y0.yhi, 0.01) && near(z1.ylo, y0.ylo, 0.01) && !z1.error, JSON.stringify({ op: z1.op, field: z1.field, y: [y0.ylo, y0.yhi, z1.ylo, z1.yhi] }));
    await S("Emulation.setEmulatedMedia", { features: scheme0 ? [{ name: "prefers-color-scheme", value: scheme0 }] : [] });
    await clean("flowline y extents");
  }
  if (want("every operation's limit handles")) {
    // (Mar: "consider checking for each op that they have the range handles that are available
    // to them") every example's every operation selected in turn: a handle for each limit its
    // type has (X ends: a range, a thread's From and To, a knurl's body ends, a chamfer's corner;
    // Y ends; A ends; the floor; the radius its tip stays above; its top and depth), and none for
    // a limit it lacks; then the knob's knurl's body end and the plate's pocket's depth dragged
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    const load = async (name) => {
      await read(`(() => { window.confirm = () => true; const s = document.getElementById('example'); s.value = ${JSON.stringify(name)}; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()`);
      await click("#loadExample");
      await settled();
    };
    const planned = async () => {
      await sleep(800);
      await waitFor(() => read("document.body.dataset.state !== 'busy' && window.__marcam.planIdle()"), "planned", 300000 * SLACK).catch(() => {});
      await settled();
    };
    /** The selected operation: its type, the limits it has, the handles shown, its fields. */
    const look = () => read(`(() => {
      const st = window.__marcam.state, rh = window.__marcam.rangeHandles, info = window.__marcam.tree.rangeInfo();
      const op = st.tree.doc.setups.flatMap((s) => s.operations).find((o) => o.id === st.tree.selected);
      const shown = [];
      for (const k of ['x_range', 'y_range', 'a_range', 'floor', 'min_radius', 'top', 'depth']) for (const i of [0, 1]) { const p = rh.screenOf(k, i); if (p) shown.push(k + i); }
      const at = {};
      for (const k of shown) at[k] = rh.screenOf(k.slice(0, -1), +k.slice(-1)).map(Math.round);
      return { type: op?.type, name: op?.name, keys: info?.keys || [], box: !!info?.box, shown, at, op: op && Object.fromEntries(['x_range', 'x_start', 'x_end', 'body_back', 'body_front', 'edge', 'top', 'depth', 'max_depth'].filter((k) => k in op).map((k) => [k, op[k]])) };
    })()`);
    /** The handles an operation with these limits should show. */
    const expected = (keys) => {
      const k = new Set(keys), e = new Set();
      if (k.has("x_range") || (k.has("x_start") && k.has("x_end")) || (k.has("body_back") && k.has("body_front"))) e.add("x_range0").add("x_range1");
      if (k.has("edge")) e.add("x_range0").add("top0");
      if (k.has("y_range")) e.add("y_range0").add("y_range1");
      if (k.has("a_range")) e.add("a_range0").add("a_range1");
      if (k.has("floor")) e.add("floor0");
      if (k.has("min_radius")) e.add("min_radius0");
      if (k.has("top")) e.add("top0");
      return e;
    };
    const ahead = (k, i, dir, mm) => read(`(() => { const v = window.__marcam.state.three, g = window.__marcam.rangeHandles.state; const h = g.handles.find((x) => x.userData.key === ${JSON.stringify(k)} && x.userData.i === ${i}); const p = new v.THREE.Vector3(); h.getWorldPosition(p); const d = new v.THREE.Vector3(${dir.join(",")}); p.addScaledVector(d, ${mm}); p.project(v.camera); const r = v.renderer.domElement.getBoundingClientRect(); return [r.left + ((p.x + 1) / 2) * r.width, r.top + ((1 - p.y) / 2) * r.height]; })()`);
    const seen = {};
    for (const ex of ["knob", "knob_finish", "knob_indexed", "ring", "plate"]) {
      await load(ex);
      const n = await read("[...document.querySelectorAll('#tree .tree-op .tree-label')].length");
      for (let i = 0; i < n; i++) {
        const p = await read(`(() => { const e = [...document.querySelectorAll('#tree .tree-op .tree-label')][${i}]; if (!e) return null; e.scrollIntoView({ block: 'nearest' }); const r = e.getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2]; })()`);
        if (!p) continue;
        await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: p[0], y: p[1] });
        await S("Input.dispatchMouseEvent", { type: "mousePressed", x: p[0], y: p[1], button: "left", clickCount: 1 });
        await S("Input.dispatchMouseEvent", { type: "mouseReleased", x: p[0], y: p[1], button: "left", clickCount: 1 });
        await settled();
        const o = await look();
        if (!o.type || o.type === "parting") continue;
        const want_ = [...expected(o.keys)].sort(), got = [...o.shown].filter((k) => k !== "depth0").sort();
        // (a depth's handle shows when it has one)
        const depthOk = !(o.keys.includes("depth") || o.keys.includes("max_depth")) ? !o.shown.includes("depth0") : (o.op?.depth ?? o.op?.max_depth) == null || o.shown.includes("depth0");
        const ok = JSON.stringify(want_) === JSON.stringify(got) && depthOk;
        seen[o.type] = seen[o.type] || { ok: true, ex, name: o.name, keys: o.keys, shown: o.shown };
        if (!ok) seen[o.type] = { ok: false, ex, name: o.name, keys: o.keys, shown: o.shown, want: want_ };
      }
      await clean(`every operation's limit handles: ${ex}`);
    }
    const bad = Object.entries(seen).filter(([, v]) => !v.ok);
    check(`every example's operations but the plaque's (its 3D roughing has the dome's limits; ${Object.keys(seen).sort().join(", ")}): each shows a handle for each limit its type has and none for one it lacks`, Object.keys(seen).length > 5 && !bad.length, JSON.stringify(bad.length ? bad : seen));
    // the knob's knurl: its front body end dragged 2 mm back along the bar
    await load("knob");
    await click("#tree .tree-op .tree-label", "knurl");
    await settled();
    const n0 = await look();
    await drag(n0.at.x_range1, await ahead("x_range", 1, [1, 0, 0], -2), 12);
    await planned();
    const n1 = await look();
    await shot("limits_knurl_dragged");
    check("the knob's knurl: its body's front end dragged 2 mm along the bar: its body front's X 2 mm less, its radius as it was, the back end as it was",
      Array.isArray(n1.op.body_front) && Math.abs(n1.op.body_front[0] - (n0.op.body_front[0] - 2)) < 0.5 && n1.op.body_front[1] === n0.op.body_front[1] && JSON.stringify(n1.op.body_back) === JSON.stringify(n0.op.body_back), JSON.stringify({ n0: n0.op, n1: n1.op }));
    await clean("the knurl's body end dragged");
    // (Mar: A limits on the rotary operations that cut all the way round) the knob's turning: its
    // A range's start dragged 60° round from the top: about 60 to 360 in the operation, its cuts
    // planned only there
    await click("#tree .tree-op .tree-label", "Rotary turning");
    await settled();
    const t0 = await look();
    // (full-27: a full turn is left out of the project, and its field stood empty in the form)
    const aField = await read("document.getElementById('opForm')?.elements.a_range?.value ?? null");
    check("the knob's rotary turning, cutting all the way round: its A range field reads 0, 360 (the registry's default), not empty",
      /^0,\s*360$/.test(aField || ""), JSON.stringify({ aField, a: t0.op?.a_range }));
    const aAt = await read("(() => { const g = window.__marcam.rangeHandles.state; const p = new window.__marcam.state.three.THREE.Vector3(); g.ha[0].getWorldPosition(p); return [p.x, Math.hypot(p.y, p.z)]; })()");
    const aTo = await read(`(() => { const v = window.__marcam.state.three; const p = new v.THREE.Vector3(${aAt[0]}, ${aAt[1]} * Math.sin(Math.PI / 3), ${aAt[1]} * Math.cos(Math.PI / 3)).project(v.camera); const r = v.renderer.domElement.getBoundingClientRect(); return [r.left + ((p.x + 1) / 2) * r.width, r.top + ((1 - p.y) / 2) * r.height]; })()`);
    if (t0.at.a_range0) {
      await drag(t0.at.a_range0, aTo, 16);
      await planned();
    }
    const t1 = await read(`(() => {
      const st = window.__marcam.state;
      const op = st.tree.doc.setups.flatMap((s) => s.operations).find((o) => o.id === st.tree.selected);
      let n = 0, out = 0;
      const [a0, a1] = op?.a_range || [0, 360];
      for (const p of st.result?.programs || []) {
        const ops = (p.toolpath?.ops || []).filter((o) => o.start != null), pts = p.toolpath?.points || [];
        const k = ops.findIndex((o) => o.id === op?.id);
        if (k < 0) continue;
        const end = ops[k + 1]?.start ?? pts.length / 4;
        // (a cut's point: x, r, A, 1; the first after a link starts where the tool came in)
        for (let i = ops[k].start + 1; i < end; i++) if (pts[4 * i + 3] === 1 && pts[4 * i - 1] === 1) { n++; const d = ((pts[4 * i + 2] - a0) % 360 + 360) % 360; if (d > a1 - a0 + 0.05) out++; }
      }
      const e = document.getElementById('error');
      return { a: op?.a_range, n, out, error: e && !e.hidden && e.offsetParent ? e.textContent.trim() : '' };
    })()`);
    await shot("limits_turning_a_dragged");
    check("the knob's rotary turning: A handles; its A range's start dragged 60° round: about 60 to 360 in the operation, its cuts planned only there, nothing in red",
      !!t0.at.a_range0 && !!t0.at.a_range1 && Array.isArray(t1.a) && Math.abs(t1.a[0] - 60) < 8 && t1.a[1] === 360 && t1.n > 0 && t1.out === 0 && !t1.error, JSON.stringify({ t0: t0.at, t1 }));
    await clean("the turning's A range dragged");
    // the plate's pocket: its depth's handle dragged 1 mm up (less deep)
    await load("plate");
    await click("#tree .tree-op .tree-label", "pocket");
    await settled();
    const q0 = await look();
    const dk = "depth" in (q0.op || {}) ? "depth" : "max_depth";
    if (q0.at.depth0) {
      await drag(q0.at.depth0, await ahead("depth", 0, [0, 0, 1], 1), 12);
      await planned();
    }
    const q1 = await look();
    await shot("limits_pocket_depth_dragged");
    check("the plate's pocket: its depth's handle dragged 1 mm up: its depth 1 mm less",
      !!q0.at.depth0 && Math.abs(q1.op[dk] - (q0.op[dk] - 1)) < 0.3, JSON.stringify({ q0, q1 }));
    await clean("the pocket's depth dragged");
  }
  if (want("a parting's starting depth dragged")) {
    // (Mar: "the parting operation should have a gizmo for setting the starting depth of cut in
    // addition to the final depth") the knob, a parting added: an amber handle for where the cut
    // starts (its top) beside the depth's; dragged 0.8 mm in (under the 0.3 x tool diameter it may
    // plunge into uncut stock), the form's top and the operation
    // follow and the G-code's cut starts there; the depth handle then held below it; dragged back
    // out to the bar's surface, the top emptied (the stock's)
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; const s = document.getElementById('example'); s.value = 'knob'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#loadExample");
    await settled();
    await read(`(() => { const s = document.getElementById('treeAddType'); s.value = 'parting'; s.dispatchEvent(new Event('change', { bubbles: true })); return s.value; })()`);
    await click("#treeAdd");
    const lib = await waitFor(() => where("dialog[open] .tp-row"), "the library", 6000).catch(() => null);
    if (lib) await click("dialog[open] .tp-row");
    await waitFor(() => read("!!document.querySelector('#opForm [name=top]')"), "its form", 60000);
    const planned = async () => {
      await sleep(800);
      await waitFor(() => read("document.body.dataset.state !== 'busy' && window.__marcam.planIdle()"), "planned", 300000 * SLACK).catch(() => {});
      await settled();
    };
    await planned();
    const look = () => read(`(() => {
      const vis = ${VISIBLE};
      const st = window.__marcam.state, g = window.__marcam.partingHandles.state;
      const f = document.getElementById('opForm');
      const op = st.tree.doc.setups.flatMap((s) => s.operations).find((o) => o.type === 'parting');
      let high = -Infinity, low = Infinity;
      for (const p of st.result?.programs || []) { let on = false, feed = false; for (const l of String(p.gcode || '').split('\\n')) { if (/^\\(---/.test(l)) on = /parting at X/.test(l); if (!on) continue; if (/^G0\\b|^G00\\b/.test(l)) feed = false; else if (/^G1\\b|^G01\\b/.test(l)) feed = true; const Z = /Z(-?[0-9.]+)/.exec(l); if (Z && (feed || /^G0?1\\b/.test(l))) { high = Math.max(high, +Z[1]); low = Math.min(low, +Z[1]); } } }
      const e = document.getElementById('error');
      return { top: f?.elements.top?.value ?? null, opTop: op?.top ?? null, stop: op?.stop_radius, R: +st.three.bounds.R.toFixed(3), handle: !!g.at?.visible, ring: g.start ? +g.start.scale.y.toFixed(2) : null, at: window.__marcam.partingHandles.screenOf('top'), depthAt: window.__marcam.partingHandles.screenOf('stop_radius'), high: Number.isFinite(high) ? +high.toFixed(3) : null, low: Number.isFinite(low) ? +low.toFixed(3) : null, error: e && vis(e) ? e.textContent.trim() : '', red: [...document.querySelectorAll('#tree .op-error')].filter((x) => vis(x)).map((x) => x.title) };
    })()`);
    const ahead = (k, mm) => read(`(() => { const v = window.__marcam.state.three, g = window.__marcam.partingHandles.state; const h = ${JSON.stringify(k)} === 'top' ? g.at : g.ar; const p = h.position.clone(); p.z += ${mm}; p.project(v.camera); const r = v.renderer.domElement.getBoundingClientRect(); return [r.left + ((p.x + 1) / 2) * r.width, r.top + ((1 - p.y) / 2) * r.height]; })()`);
    const a = await look();
    await shot("parting_start_handle");
    check("a parting's starting depth: an amber handle and its ring at the bar's surface (its top field the bar's radius, or empty: the stock's), the depth's handle too",
      a.handle && a.at && a.depthAt && (a.top === "" || Math.abs(+a.top - a.R) < 0.01) && Math.abs(a.ring - a.R) < 0.05 && !a.error, JSON.stringify(a));
    // (under the bar: in is up)
    await drag(a.at, await ahead("top", 0.8), 12);
    await planned();
    const b = await look();
    await shot("parting_start_dragged");
    check("its start dragged 0.8 mm in: the form's top and the operation 0.8 mm under the bar's radius, the ring there, the G-code's cut starting no higher",
      Math.abs(+b.top - (a.R - 0.8)) < 0.15 && Math.abs(b.opTop - +b.top) < 0.001 && Math.abs(b.ring - +b.top) < 0.01 && b.high != null && a.high != null && b.high < a.high - 0.5 && !b.error && !b.red.length, JSON.stringify({ a, b }));
    await drag(b.depthAt, await ahead("stop_radius", 40), 12);
    await planned();
    const c = await look();
    check("the depth's handle dragged far out: held under the start (top less 0.1 mm at most)", c.stop <= b.opTop - 0.1 + 1e-9 && !c.error, JSON.stringify(c));
    await drag(c.at, await ahead("top", -10), 12);
    await planned();
    const d = await look();
    check("its start dragged back out past the bar: the top field emptied (the stock's), the ring at the surface again", d.top === "" && d.opTop == null && Math.abs(d.ring - d.R) < 0.05 && !d.error, JSON.stringify(d));
    await clean("a parting's starting depth");
  }
  if (want("a copy plans nothing")) {
    // (Mar: "copying an op (like the last op) triggers a regen of the op that was copied. it
    // shouldn't") the plate planned; its last operation copied with its ⧉: the original never
    // shown planned again, nor planned again by the engine; the copy (a new operation) paused,
    // as Add operation's are (planned at once, its path, the same as the original's, was drawn
    // over the original's as it came: the original seemed planned again)
    const asIs = appAsIs(url);
    await S("Page.navigate", { url: asIs });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; const s = document.getElementById('example'); s.value = 'plate'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#loadExample");
    const states = () => read("JSON.stringify(Object.fromEntries([...document.querySelectorAll('#tree .tree-op:not(.off) .op-state')].map((e) => [e.dataset.stateFor, e.dataset.state])))").then(JSON.parse);
    await waitFor(async () => { const s = await states(); return Object.keys(s).length > 0 && Object.values(s).every((v) => v === "planned") && (await read("document.body.dataset.state !== 'busy'")); }, "the plate example planned", 180000 * SLACK);
    await settled();
    // the last operation planned (its files' order)
    const last = await read("(() => { const s = window.__marcam.state.tree.doc.setups.find((x) => x.id === window.__marcam.state.tree.setup); return s.outputs.flatMap((o) => o.operations).pop(); })()");
    const ids0 = await read("window.__marcam.state.tree.doc.setups[0].operations.map((o) => o.id)");
    // what its badge shows from here on (every change), and the engine's counts
    await read(`(() => { const R = window.__copyRec = { seen: [], pc: JSON.stringify(window.__marcam.state.result?.plan_cache), result: window.__marcam.state.result };
      const look = () => { const e = document.querySelector('#tree .op-state[data-state-for="${last}"]'); const v = e?.dataset.state || 'gone'; if (R.seen[R.seen.length - 1] !== v) R.seen.push(v); };
      look(); window.__copyObs?.disconnect(); window.__copyObs = new MutationObserver(look); window.__copyObs.observe(document.body, { subtree: true, childList: true, attributes: true }); return true; })()`);
    await click(`#tree .tree-op[data-op="${last}"] [data-act="dup"]`);
    await waitFor(() => read(`window.__marcam.state.tree.doc.setups[0].operations.length === ${ids0.length + 1}`), "the copy added", 30000).catch(() => {});
    await sleep(2500);
    await settled();
    const rec = await read("(() => { window.__copyObs?.disconnect(); const R = window.__copyRec; return { seen: R.seen, pc: R.pc, pcNow: JSON.stringify(window.__marcam.state.result?.plan_cache), sameResult: R.result === window.__marcam.state.result }; })()");
    const copy = await read(`window.__marcam.state.tree.doc.setups[0].operations.map((o) => o.id).find((id) => !${JSON.stringify(ids0)}.includes(id))`);
    const after = await states();
    await shot("copy_plans_nothing");
    check("A copy plans nothing: the last operation copied with its ⧉, its badge stays planned throughout (never changed or being planned), the copy added after it paused, as a new operation is; the results as they were",
      !!copy && rec.seen.every((v) => v === "planned") && after[last] === "planned" && after[copy] === "paused" && (rec.sameResult || JSON.parse(rec.pcNow || "{}").planned === 0),
      JSON.stringify({ last, copy, rec, after }));
    // resumed: only the copy planned, the original replayed
    await click(`#tree .op-state[data-state-for="${copy}"]`);
    await waitFor(async () => (await states())[copy] === "planned", "the copy planned", 120000 * SLACK).catch(() => {});
    await settled();
    const pc = await read("window.__marcam.state.result?.plan_cache");
    const after2 = await states();
    check("A copy plans nothing: resumed (its badge clicked), it alone is planned, every operation before it reused",
      after2[copy] === "planned" && after2[last] === "planned" && pc?.planned === 1 && pc?.reused === ids0.length, JSON.stringify({ pc, after2 }));
  }
  // (Mar: "vise and chuck and tailstock need a way to set the defaults and/or have presets") the
  // plate's vise: its jaw width 100 saved as a preset (Save as... asks the name), made the default;
  // the width typed again: (none) shown; the preset picked: 100 again, one Undo step back; a setup
  // added: its vise starts with the default's 100; the preset deleted: gone from the list
  if (want("fixture presets")) {
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { localStorage.removeItem('marcam.fixtures'); window.confirm = () => true; window.prompt = () => 'Wide jaws'; const s = document.getElementById('example'); s.value = 'plate'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#loadExample");
    await settled();
    const pane = async () => {
      if (!(await read("!!document.getElementById('fxSaved')"))) await click("#tree .tree-setup.active [data-act=fixture]");
      await settled();
    };
    const typeW = async (v) => {
      await read(`(() => { const e = document.getElementById('fxJawW'); e.value = '${v}'; e.dispatchEvent(new Event('input', { bubbles: true })); return true; })()`);
      await sleep(800);
      await settled();
    };
    const said = () => read("(() => { const s = document.getElementById('fxSaved'); const h = JSON.parse(document.getElementById('job').value).setups.at(-1).holding || {}; return { opts: [...(s?.options || [])].map((o) => o.textContent).join(','), shown: s?.selectedOptions[0]?.textContent || '', width: h.jaw_width ?? null, ticked: !!document.getElementById('fxDefault')?.checked, del: !!document.getElementById('fxDelete') && !document.getElementById('fxDelete').disabled }; })()");
    await pane();
    const offered = await said();
    await typeW(100);
    await click("#fxSaveAs");
    await settled();
    const saved = await said();
    await click("#fxDefault");
    await settled();
    const ticked = await said();
    await typeW(80);
    const typed = await said();
    await read("(() => { const s = document.getElementById('fxSaved'); s.value = 'Wide jaws'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await settled();
    const picked = await said();
    await shot("fixture_presets");
    await key("z", 2);
    await sleep(1500);
    await pane();
    const undone = await said();
    check("Fixture presets: Save as keeps the sizes as a named preset, ticked the default (★); typed again it is (none); picked: its sizes, one Undo step",
      offered.opts === "(none)" && saved.opts === "(none),Wide jaws" && saved.shown === "Wide jaws" && saved.del && ticked.ticked && ticked.opts === "(none),★ Wide jaws" &&
      typed.shown === "(none)" && typed.width === 80 && !typed.del && picked.width === 100 && picked.shown === "★ Wide jaws" && undone.width === 80,
      JSON.stringify({ offered, saved, ticked, typed, picked, undone }));
    await click("#treeAddSetup");
    await sleep(2500);
    await settled();
    await click("#tree .tree-setup.active [data-act=fixture]");
    await settled();
    const added = await said();
    await click("#fxDelete");
    await settled();
    const deleted = await said();
    const kept = await read("localStorage.getItem('marcam.fixtures')");
    check("Fixture presets: a setup added starts with the default's sizes; the preset deleted: gone from the list, the setup keeping its sizes",
      added.width === 100 && added.shown === "★ Wide jaws" && deleted.opts === "(none)" && deleted.width === 100, JSON.stringify({ added, deleted, kept }));
    await read("localStorage.removeItem('marcam.fixtures')");
    await clean("fixture presets");
  }
}
