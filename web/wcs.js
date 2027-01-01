// A setup's work zero (WCS): its pane in the setup's details (what it is anchored to, an offset
// from there, the G54.. register), its triad in the 3D view, and picking it there: the stock's
// and the part's corners and centres are drawn as dots, and a face of the part gives its centre
// (a hole or a cylinder its axis). On the 4th axis the zero stays on the rotation axis: only X.
// Where it is, and every point it can be put at, is the engine's (workZero).

import { kindOf, VISE_ZERO } from "./project.js";
import { dragSnap } from "./dragsnap.js";

const REGISTERS = ["G54", "G55", "G56", "G57", "G58", "G59", "G59.1", "G59.2", "G59.3", "G54.1 P1", "G54.1 P2", "G54.1 P3"];
const AXES = ["X", "Y", "Z"];
// (not the pure colours of the part's handles)
const COLOURS = [0xe5484d, 0x46a758, 0x3e8fff];
const STOCK_DOT = 0xffb020, PART_DOT = 0x2dd4bf, FEATURE_DOT = 0xff6ad5, HOT = 0xffffff;
const r3 = (x) => Math.round(x * 1000) / 1000 || 0;
const isRotary = (s) => kindOf(s) !== "vise";
// (whatever order their fields were saved in)
const plain = (z) => (z ? JSON.stringify([z.on, z.at, z.label ?? "", z.op ?? ""]) : "");
const same = (a, b) => plain(a) === plain(b);
const cap = (x) => x[0].toUpperCase() + x.slice(1);

/** A letter or a name drawn in the view. */
function sprite(THREE, text, colour) {
  const c = document.createElement("canvas");
  c.width = 160;
  c.height = 64;
  const g = c.getContext("2d");
  g.font = "bold 44px system-ui, sans-serif";
  g.textAlign = "center";
  g.textBaseline = "middle";
  g.lineWidth = 8;
  g.strokeStyle = "rgba(0, 0, 0, 0.75)";
  g.strokeText(text, 80, 32);
  g.fillStyle = colour;
  g.fillText(text, 80, 32);
  const m = new THREE.Sprite(new THREE.SpriteMaterial({ map: new THREE.CanvasTexture(c), transparent: true, depthTest: false, depthWrite: false }));
  m.scale.set(0.8, 0.32, 1);
  return m;
}

/** An arm of the work zero's triad (also a probe feature's, probegizmo.js): axis `k` (0 X, 1 Y,
 *  2 Z) from the middle out, a rod and a cone, and its letter: { arm, rod, tip, label }. */
export function axisArm(THREE, k) {
  const mat = () => new THREE.MeshBasicMaterial({ color: COLOURS[k], depthTest: false, depthWrite: false, transparent: true });
  const arm = new THREE.Group();
  const rod = new THREE.Mesh(new THREE.CylinderGeometry(0.028, 0.028, 0.78, 12), mat());
  rod.position.y = 0.39;
  const tip = new THREE.Mesh(new THREE.ConeGeometry(0.09, 0.24, 18), mat());
  tip.position.y = 0.88;
  arm.add(rod, tip);
  if (k === 0) arm.rotation.z = -Math.PI / 2;
  if (k === 2) arm.rotation.x = Math.PI / 2;
  const label = sprite(THREE, AXES[k], `#${COLOURS[k].toString(16).padStart(6, "0")}`);
  label.position.setComponent(k, 1.2);
  return { arm, rod, tip, label };
}

export function setupWcs({ t, state, engine, $, esc, setup, commit, getThree, partModel, endPicking, showError }) {
  // what the engine said last, by setup: { key, result }
  const known = new Map();
  let asking = null;
  let triad = null;
  let pick = null; // the picking under way: { setup, points, byFace, regions, mesh, dots, hot }
  let starting = false;
  // (the stock being moved or sized by its handles) how far its zero went with it: { id, d }, until
  // the engine says where it is (see follow)
  let shift = null;

  /** What a setup's work zero depends on. */
  function keyOf(s) {
    const i = t.doc.setups.indexOf(s);
    const carried = s.stock?.shape === "from_previous";
    return JSON.stringify([s.id, s.kind, s.stock, s.holding, s.part, s.post?.zero, s.post?.origin, t.doc.models, state.meshesGen, state.mesh?.length || 0, carried ? t.doc.setups.slice(0, i).map((x) => [x.id, x.stock, x.kind, x.holding, x.part]) : null, t.doc.setups.map((x) => (x.operations || []).filter((o) => o.type === "probe_feature").map((o) => [o.id, o.x, o.y]))]);
  }

  /** Where setup `s`'s zero is, as far as it is known. */
  function originOf(s) {
    const got = known.get(s.id)?.result;
    if (got?.origin) return got.origin;
    return s.post?.zero ? [0, 0, 0] : s.post?.origin || [0, 0, 0];
  }

  /** The engine asked again when the setup changed; the triad and the pane follow. */
  async function refresh() {
    const s = setup();
    if (!s || !t.doc) return place();
    const key = keyOf(s);
    if (known.get(s.id)?.key === key && !window.__marcam.previewing?.()) shift = null;
    place();
    if (known.get(s.id)?.key === key || asking === key) return;
    asking = key;
    try {
      const { result } = await engine("workZero", t.doc, { setup: s.id }, state.mesh);
      if (asking !== key) return;
      known.set(s.id, { key, result });
      shift = null;
    } catch (e) {
      // (the engine restarted under it: asked again with the next draw)
      if (e?.message === "cancelled" || e?.message === "superseded") {
        if (asking === key) asking = null;
        setTimeout(refresh, 100);
        return;
      }
      if (asking !== key) return;
      shift = null;
      // (kept as it was, said in the pane)
      known.set(s.id, { key, result: { ...(known.get(s.id)?.result || {}), error: e.message } });
    }
    asking = null;
    place();
    fill();
  }

  // ---------------------------------------------------------------- the pane
  function anchors(s) {
    const got = known.get(s.id)?.result;
    const rotary = isRotary(s);
    const cur = s.post?.zero ?? null;
    const points = got?.points || [];
    const opt = (v, text) => `<option value="${esc(JSON.stringify(v))}" ${same(v, cur) ? "selected" : ""}>${esc(text)}</option>`;
    // (a vise: the default corner first; the setup's own zero is what older projects have)
    let html = rotary ? opt(null, "Bar front (default)") : opt(VISE_ZERO, "Stock top, lower left corner (default)") + opt(null, "Setup zero");
    const group = (kind, name) => {
      // (the bar's front is the usual one)
      const list = points.filter((p) => p.kind === kind && !(!rotary && same(p.zero, VISE_ZERO)) && (same(p.zero, cur) || !(rotary && kind === "stock" && p.at[0] === 0)));
      return list.length ? `<optgroup label="${name}">${list.map((p) => opt(p.zero, cap(p.label))).join("")}</optgroup>` : "";
    };
    html += group("stock", "Stock") + group("part", "Part") + group("feature", "Probe features");
    if (cur && !(!rotary && same(cur, VISE_ZERO)) && !points.some((p) => same(p.zero, cur))) html += `<optgroup label="Picked">${opt(cur, cur.on === "point" ? cap(cur.label || "a picked point") : cap(got?.words || cur.on))}</optgroup>`;
    return html;
  }

  function note(s) {
    const got = known.get(s.id)?.result;
    if (pick) return isRotary(s) ? "Click a dot, or a face: the zero goes to its X, on the axis." : "Click a dot, a face (its centre) or a hole (its axis).";
    if (got?.error) return got.error;
    const o = originOf(s);
    if (!isRotary(s) && same(s.post?.zero, VISE_ZERO) && !s.post.origin) return "X0 Y0 Z0 at the lower left corner (X-, Y-) of the stock's top face.";
    if (isRotary(s)) return o[0] ? `X${r3(o[0])} from the setup zero; Y0 Z0 on the rotation axis.` : "X0 at the bar's front; Y0 Z0 stay on the rotation axis.";
    if (o.some((v) => v)) return `At X${r3(o[0])} Y${r3(o[1])} Z${r3(o[2])} from the setup zero.`;
    // (a block resized keeps its part where it is: its corner may be off the setup's zero)
    const low = got?.points?.find((p) => p.label === "stock top, X- Y- corner");
    return !low || low.at.every((v) => !v) ? "X0 Y0 at the stock's low corner, Z0 at its top." : "The setup's own X0 Y0 Z0.";
  }

  /** The pane's HTML for setup `s`. */
  function pane(s) {
    const o = s.post?.origin || [0, 0, 0];
    const rotary = isRotary(s);
    const reg = s.post?.work_offset || "";
    const regs = REGISTERS.includes(reg) || !reg ? REGISTERS : [...REGISTERS, reg];
    const ax = rotary ? AXES.slice(0, 1) : AXES;
    return `<div id="wcsPane" class="stock-pane wcs-pane" data-setup="${esc(s.id)}"><div class="tree-outname">Work zero <span class="muted">WCS</span></div>
      <div class="wcs-row"><select id="wcsZero" aria-label="Where the work zero is" title="Where X0 Y0 Z0 of the programs is: it follows the stock and the part as they change">${anchors(s)}</select>
        <button type="button" id="wcsPick" aria-pressed="${!!pick}" class="${pick ? "on" : ""}" title="Pick it in the 3D view: a corner or centre of the stock or the part, a face, a hole (Escape: leave it)">Pick</button></div>
      <div class="wcs-row" title="Moved from there (mm)${rotary ? ": along X, the zero stays on the rotation axis" : ""}"><span class="muted">Offset</span>${ax.map((a, i) => `<label>${a} <input id="wcs${a}" type="text" inputmode="decimal" value="${r3(o[i])}" aria-label="Work zero offset ${a}"></label>`).join("")}<span class="u">mm</span></div>
      <div class="wcs-row"><label title="The work coordinate system the programs run in (written after the machine's start lines)">Register <select id="wcsReg" aria-label="Work offset register"><option value="">as the machine has it</option>${regs.map((x) => `<option ${x === reg ? "selected" : ""}>${esc(x)}</option>`).join("")}</select></label></div>
      <div class="muted small" id="wcsNote">${esc(note(s))}</div></div>`;
  }

  /** The pane's list and note as they are now known, the fields and the focus left alone. */
  function fill() {
    const s = setup();
    const p = $("wcsPane");
    if (!p || !s || p.dataset.setup !== s.id) return;
    const z = $("wcsZero");
    // (not under an open list)
    if (document.activeElement !== z) {
      const html = anchors(s);
      if (z.dataset.was !== html) {
        z.innerHTML = html;
        z.dataset.was = html;
      }
    }
    $("wcsNote").textContent = note(s);
    const b = $("wcsPick");
    b.classList.toggle("on", !!pick);
    b.setAttribute("aria-pressed", String(!!pick));
  }

  // ---------------------------------------------------------------- edits
  function clean(s) {
    const p = s.post;
    if (!p) return;
    if (p.origin && isRotary(s)) p.origin = [p.origin[0], 0, 0];
    if (p.origin && !p.origin.some((v) => v)) delete p.origin;
    if (!p.zero) delete p.zero;
    if (!p.work_offset) delete p.work_offset;
    if (!Object.keys(p).length) delete s.post;
  }

  /** The zero put at `zero` (null: the setup's own), its offset taken off; `at`: where that is,
   *  shown at once (the engine says the same a moment later, behind the plan). */
  async function setZero(s, zero, at, label) {
    s.post = { ...s.post, zero };
    delete s.post.origin;
    clean(s);
    const got = known.get(s.id);
    if (at) known.set(s.id, { key: null, result: { ...got?.result, error: undefined, origin: at, words: label } });
    place();
    await commit({ label: `Setup "${s.name || s.id}": the work zero at ${label}.` });
  }

  /** A field of the pane changed: true when it was one of its own. */
  async function onField(el, typing = false) {
    const s = setup();
    if (!s || !el.closest?.("#wcsPane")) return false;
    const name = `Setup "${s.name || s.id}"`;
    if (el.id === "wcsZero") {
      const zero = JSON.parse(el.value);
      const p = known.get(s.id)?.result?.points?.find((x) => same(x.zero, zero));
      await setZero(s, zero, zero ? p?.at : [0, 0, 0], p?.label || (zero ? "a picked point" : "the setup's own"));
      return true;
    }
    if (el.id === "wcsReg") {
      s.post = { ...s.post, work_offset: el.value || undefined };
      clean(s);
      await commit({ label: `${name}: work offset ${el.value || "as the machine has it"}.` });
      return true;
    }
    const k = AXES.findIndex((a) => el.id === `wcs${a}`);
    if (k < 0) return true;
    const text = el.value.trim().replace(",", ".");
    const v = text === "" ? 0 : +text;
    // (half typed, as "-", or not a number: left as it was; on leaving it, what it was)
    if ((typing && text === "") || !Number.isFinite(v)) {
      if (!typing) el.value = r3(s.post?.origin?.[k] ?? 0);
      return true;
    }
    const was = s.post?.origin || [0, 0, 0];
    if (r3(v) === was[k]) return true;
    const origin = [...was];
    origin[k] = r3(v);
    s.post = { ...s.post, origin };
    const got = known.get(s.id);
    if (got?.result?.origin) {
      const o = [...got.result.origin];
      o[k] = r3(o[k] - was[k] + origin[k]);
      known.set(s.id, { key: null, result: { ...got.result, error: undefined, origin: o } });
    }
    clean(s);
    place();
    await commit({ label: `${name}: the work zero's offset.`, ...(typing ? { typing: true } : {}) });
    return true;
  }

  // ---------------------------------------------------------------- the triad
  /** The view's group of it all. */
  function layer(v) {
    if (!v.groups.wcs) {
      v.groups.wcs = new v.THREE.Group();
      v.scene.add(v.groups.wcs);
    }
    return v.groups.wcs;
  }

  function makeTriad(v) {
    const { THREE } = v;
    const root = new THREE.Group();
    root.name = "wcsTriad";
    const mat = (color) => new THREE.MeshBasicMaterial({ color, depthTest: false, depthWrite: false, transparent: true });
    AXES.forEach((_, k) => {
      const { arm, label } = axisArm(THREE, k);
      root.add(arm, label);
    });
    root.add(new THREE.Mesh(new THREE.SphereGeometry(0.085, 20, 14), mat(0xf5f5f5)));
    root.traverse((o) => {
      o.renderOrder = 950;
      o.userData.guide = true;
      o.raycast = () => {};
    });
    layer(v).add(root);
    triad = { root, reg: null, regText: null };
    addTriadHandles(v, root);
    // (as big on the screen however far the view is)
    const tick = () => {
      requestAnimationFrame(tick);
      const on = shown();
      if (root.visible !== on) {
        root.visible = on;
        window.__marcam.kickView?.();
      }
      if (on) root.scale.setScalar(64 * mmPerPx(v, root.position));
      if (pick) for (const d of pick.dots) d.scale.setScalar((d === pick.hot?.dot ? 8 : 5) * mmPerPx(v, d.position));
    };
    requestAnimationFrame(tick);
  }
  // ---------------------------------------------------------------- translation handles
  // (Mar: "the WCS needs translation handles in the UI") the triad's arms and its middle are handles:
  // an arm drags the zero along its axis, the middle ball across X and Y. What moves is the typed offset
  // (post.origin, what the X Y Z fields in the pane say), so the anchor stays; lengths snap as the other
  // handles do (dragsnap.js: 0.1 mm, Shift 0.01 mm). The triad follows live and the pane's fields with
  // it; let go, one edit. A double click on a handle puts that axis's offset back to 0. A 4th-axis setup
  // has the X arm only.
  const tdr = { drag: null, ray: null, picks: [] };
  function addTriadHandles(v, root) {
    const { THREE } = v;
    const ghost = () => new THREE.MeshBasicMaterial({ transparent: true, opacity: 0, depthTest: false, depthWrite: false });
    const mk = (key, at, r) => {
      const m = new THREE.Mesh(new THREE.SphereGeometry(r, 12, 8), ghost());
      m.position.set(...at);
      m.userData = { guide: true, handle: key };
      m.renderOrder = 951;
      root.add(m);
      tdr.picks.push(m);
    };
    mk("x", [0.98, 0, 0], 0.24);
    mk("y", [0, 0.98, 0], 0.24);
    mk("z", [0, 0, 0.98], 0.24);
    mk("xy", [0, 0, 0], 0.16);
    tdr.ray = new THREE.Raycaster();
    const el = v.renderer.domElement;
    el.addEventListener("pointerdown", tDown, true);
    el.addEventListener("pointermove", tMove);
    el.addEventListener("pointerup", tUp);
    el.addEventListener("pointercancel", tUp);
    el.addEventListener("dblclick", tReset, true);
    $("view3d").addEventListener(
      "click",
      (ev) => {
        if (!tdr.dragged) return;
        tdr.dragged = false;
        ev.stopImmediatePropagation();
      },
      true,
    );
  }
  function tRay(ev) {
    const v = state.three;
    const r = v.renderer.domElement.getBoundingClientRect();
    tdr.ray.setFromCamera(new v.THREE.Vector2(((ev.clientX - r.left) / r.width) * 2 - 1, 1 - ((ev.clientY - r.top) / r.height) * 2), v.camera);
    return tdr.ray.ray;
  }
  /** The handle under the pointer ("x", "y", "z" or "xy") or null; only where the triad is live. */
  function tHit(ev) {
    const s = setup();
    if (!triad?.root.visible || pick || !s) return null;
    tRay(ev);
    const hit = tdr.ray.intersectObjects(tdr.picks, false)[0];
    const key = hit?.object.userData.handle;
    if (!key) return null;
    if (isRotary(s) && key !== "x") return null;
    return key;
  }
  function tAlong(ev, p, d) {
    const ray = tRay(ev);
    const w = p.clone().sub(ray.origin);
    const b = d.dot(ray.direction), k = 1 - b * b;
    if (k < 1e-4) return null;
    return (b * ray.direction.dot(w) - d.dot(w)) / k;
  }
  function tPlane(ev, z) {
    const ray = tRay(ev);
    if (Math.abs(ray.direction.z) < 1e-4) return null;
    const t = (z - ray.origin.z) / ray.direction.z;
    return t > 0 ? [ray.origin.x + t * ray.direction.x, ray.origin.y + t * ray.direction.y] : null;
  }
  function tDown(ev) {
    if (ev.button !== 0) return;
    const key = tHit(ev);
    const s = setup();
    if (!key || !s) return;
    const v = state.three;
    const p = triad.root.position.clone();
    const off = [...(s.post?.origin || [0, 0, 0])];
    const fine = ev.shiftKey;
    let d;
    if (key === "xy") {
      const q = tPlane(ev, p.z);
      if (!q) return;
      d = { key, s, off, was: [...off], origin: [...originOf(s)], dx: { from: off[0], t0: q[0], k: 1, fine }, dy: { from: off[1], t0: q[1], k: 1, fine } };
    } else {
      const dir = new v.THREE.Vector3(key === "x" ? 1 : 0, key === "y" ? 1 : 0, key === "z" ? 1 : 0);
      const k = AXES.findIndex((a) => a.toLowerCase() === key);
      const t0 = tAlong(ev, p, dir);
      if (t0 == null) return;
      d = { key, s, off, was: [...off], origin: [...originOf(s)], p, dir, k, dr: { from: off[k], t0, k: 1, fine, at: t0 } };
    }
    ev.stopImmediatePropagation();
    ev.preventDefault();
    v.renderer.domElement.setPointerCapture?.(ev.pointerId);
    v.controls.enabled = false;
    document.body.classList.add("handle-dragging");
    tdr.drag = d;
    tdr.dragged = false;
  }
  function tShow(d, vals, ev) {
    const o = d.origin.map((x, k) => (vals[k] === undefined ? x : r3(x + vals[k] - d.was[k])));
    known.set(d.s.id, { key: null, result: { ...(known.get(d.s.id)?.result || {}), error: undefined, origin: o } });
    place();
    for (const k of [0, 1, 2]) {
      const f = $(`wcs${AXES[k]}`);
      if (f && vals[k] !== undefined) f.value = vals[k];
    }
    const r = state.three.renderer.domElement.getBoundingClientRect();
    chip(`offset ${AXES.map((a, k) => (vals[k] === undefined ? "" : `${a} ${vals[k]}`)).filter(Boolean).join("  ")} mm`, ev.clientX - r.left, ev.clientY - r.top);
  }
  function tMove(ev) {
    const d = tdr.drag;
    if (!d) return;
    const vals = [];
    if (d.key === "xy") {
      const q = tPlane(ev, triad.root.position.z);
      if (!q) return;
      vals[0] = r3(dragSnap(d.dx, q[0], ev.shiftKey));
      vals[1] = r3(dragSnap(d.dy, q[1], ev.shiftKey));
    } else {
      const t = tAlong(ev, d.p, d.dir);
      if (t == null) return;
      vals[d.k] = r3(dragSnap(d.dr, t, ev.shiftKey));
    }
    d.now = vals;
    tdr.dragged = true;
    tShow(d, vals, ev);
  }
  async function tUp() {
    const d = tdr.drag;
    document.body.classList.remove("handle-dragging");
    if (state.three) state.three.controls.enabled = true;
    chip(null);
    if (!d) return;
    tdr.drag = null;
    if (!d.now) return;
    const origin = [...d.was];
    d.now.forEach((v, k) => {
      if (v !== undefined) origin[k] = v;
    });
    if (origin.every((v, k) => v === d.was[k])) return refresh();
    const s = d.s;
    s.post = { ...s.post, origin };
    clean(s);
    place();
    await commit({ label: `Setup "${s.name || s.id}": the work zero's offset.` });
  }
  async function tReset(ev) {
    const key = tHit(ev);
    const s = setup();
    if (!key || !s) return;
    ev.stopImmediatePropagation();
    ev.preventDefault();
    const was = [...(s.post?.origin || [0, 0, 0])];
    const origin = [...was];
    for (const k of key === "xy" ? [0, 1] : [AXES.findIndex((a) => a.toLowerCase() === key)]) origin[k] = 0;
    if (origin.every((v, k) => v === was[k])) return;
    s.post = { ...s.post, origin };
    clean(s);
    place();
    await commit({ label: `Setup "${s.name || s.id}": the work zero's offset back to 0.` });
  }
  /** (tests) Where a triad handle ("x", "y", "z", "xy") is on the screen, or null. */
  function handleAt(key) {
    const m = triad?.root.visible && tdr.picks.find((x) => x.userData.handle === key);
    if (!m) return null;
    const v = state.three;
    const q = new v.THREE.Vector3();
    m.getWorldPosition(q);
    q.project(v.camera);
    const r = v.renderer.domElement.getBoundingClientRect();
    return [r.left + ((q.x + 1) / 2) * r.width, r.top + ((1 - q.y) / 2) * r.height];
  }
  function mmPerPx(v, p) {
    const h = v.renderer.domElement.clientHeight || 1;
    return v.camera.isPerspectiveCamera ? (2 * v.camera.position.distanceTo(p) * Math.tan((v.camera.fov * Math.PI) / 360)) / h : (v.camera.top - v.camera.bottom) / v.camera.zoom / h;
  }
  /** Whether the triad is drawn large: the setup (nothing in it) selected, or picking it. */
  function shown() {
    if (!t.doc || !setup() || state.viewShow) return false;
    if (pick) return true;
    return !t.selected && !t.draft && (!t.focus || t.focus === "setup") && !state.machining?.playing;
  }

  /** The stock drawn from `was` to `now` (its boxes, [low, high]), nothing applied: a zero on a
   *  corner or a centre of it goes with it at once, as the engine will have it. `part`: gives the same
   *  of the part when it goes with the stock (a carried piece), else null. */
  function follow(was, now, part) {
    const s = setup();
    if (!s) return;
    const zero = s.post?.zero;
    const p = zero && known.get(s.id)?.result?.points?.find((x) => same(x.zero, zero));
    const [a, b] = p?.kind === "stock" ? [was, now] : p?.kind === "part" && part ? part() : [null, null];
    shift = null;
    if (a && b) {
      const d = p.at.map((v, k) => {
        const len = a[1][k] - a[0][k];
        return b[0][k] + (len > 1e-9 ? (v - a[0][k]) / len : 0) * (b[1][k] - b[0][k]) - v;
      });
      if (isRotary(s)) d[1] = d[2] = 0;
      shift = { id: s.id, d };
    }
    place();
  }

  /** The axes (and the triad) where the zero is. */
  function place() {
    const v = state.three;
    if (!v || v.failed) return;
    const s = setup();
    if (!s) {
      v.axes?.position.set(0, 0, 0);
      return;
    }
    if (!triad) makeTriad(v);
    const o = shift?.id === s.id ? originOf(s).map((x, k) => x + shift.d[k]) : originOf(s);
    v.axes?.position.set(...o);
    triad.root.position.set(...o);
    const reg = s.post?.work_offset || "";
    if (triad.regText !== reg) {
      if (triad.reg) {
        triad.root.remove(triad.reg);
        triad.reg.material.map.dispose();
        triad.reg.material.dispose();
      }
      triad.reg = reg ? sprite(v.THREE, reg, "#f5f5f5") : null;
      triad.regText = reg;
      if (triad.reg) {
        triad.reg.position.set(-0.22, -0.22, -0.22);
        triad.reg.renderOrder = 951;
        triad.reg.raycast = () => {};
        triad.root.add(triad.reg);
      }
    }
    window.__marcam.kickView?.();
  }

  // ---------------------------------------------------------------- picking it in the view
  const bytes = (b) => (typeof b === "string" ? Uint8Array.from(atob(b), (c) => c.charCodeAt(0)) : b);

  async function startPick() {
    const v = await getThree();
    if (!v || v.failed) return showError("Picking needs the 3D view");
    const s = setup();
    if (!s || pick || starting) return;
    if (t.picking) endPicking(false);
    starting = true;
    const gen = t.gen, key = keyOf(s);
    try {
      const model = s.part?.length ? partModel(s) : null;
      const [{ result }, regions] = await Promise.all([
        engine("workZero", t.doc, { setup: s.id, faces: true }, state.mesh),
        model ? engine("faceRegions", t.doc, JSON.stringify({ model, setup: s.id }), state.mesh).then((r) => r.result, () => null) : null,
      ]);
      // (another project or setup meanwhile, or something selected)
      if (gen !== t.gen || setup()?.id !== s.id || t.selected || keyOf(setup()) !== key) return;
      known.set(s.id, { key, result: { ...result, faces: undefined } });
      begin(v, s, result, regions);
    } catch (e) {
      if (e?.message !== "cancelled" && e?.message !== "superseded") showError(`Picking the work zero: ${e.message}`);
    } finally {
      starting = false;
      fill();
    }
  }

  function begin(v, s, result, regions) {
    const { THREE } = v;
    const dot = (p, color) => {
      const m = new THREE.Mesh(new THREE.SphereGeometry(1, 16, 12), new THREE.MeshBasicMaterial({ color, depthTest: false, depthWrite: false, transparent: true, opacity: 0.95 }));
      m.position.set(...p.at);
      m.renderOrder = 940;
      m.userData = { point: p, color };
      layer(v).add(m);
      return m;
    };
    // (a part as big as its stock: the stock's point stands for both)
    const at = (p) => p.at.map(r3).join();
    const of = new Set(result.points.filter((p) => p.kind === "stock").map(at));
    const dots = result.points.filter((p) => p.kind === "stock" || p.kind === "feature" || !of.has(at(p))).map((p) => dot(p, p.kind === "stock" ? STOCK_DOT : p.kind === "feature" ? FEATURE_DOT : PART_DOT));
    pick = { setup: s.id, key: keyOf(s), dots, hot: null, byFace: new Map((result.faces || []).map((f) => [f.face, f])) };
    if (regions) {
      pick.list = regions.regions;
      pick.of = new Uint16Array(bytes(regions.region_of).buffer);
      const g = new THREE.BufferGeometry();
      g.setAttribute("position", new THREE.BufferAttribute(new Float32Array(bytes(regions.triangles).buffer), 3));
      g.setAttribute("color", new THREE.BufferAttribute(new Float32Array(3 * 3 * pick.of.length).fill(0.72), 3));
      g.computeVertexNormals();
      pick.mesh = new THREE.Mesh(g, new THREE.MeshStandardMaterial({ vertexColors: true, side: THREE.DoubleSide }));
      pick.mesh.userData.wcs = true;
      layer(v).add(pick.mesh);
    }
    t.wcsPick = pick;
    document.body.dataset.wcspick = "1";
    window.__marcam.legacyLayers?.();
    place();
    fill();
  }

  function endPick() {
    if (!pick) return;
    const v = state.three;
    for (const d of pick.dots) {
      layer(v).remove(d);
      d.geometry.dispose();
      d.material.dispose();
    }
    if (pick.mesh) {
      layer(v).remove(pick.mesh);
      pick.mesh.geometry.dispose();
      pick.mesh.material.dispose();
    }
    pick = null;
    t.wcsPick = null;
    delete document.body.dataset.wcspick;
    chip(null);
    window.__marcam.legacyLayers?.();
    window.__marcam.kickView?.();
    fill();
  }

  /** The picking over when what it is about is no longer shown. */
  function check() {
    if (pick && (!t.doc || setup()?.id !== pick.setup || keyOf(setup()) !== pick.key || t.selected || (t.focus && t.focus !== "setup") || t.tabMode)) endPick();
  }

  let chipEl = null;
  function chip(text, x, y) {
    if (!chipEl) {
      chipEl = document.createElement("div");
      chipEl.className = "handle-readout hidden";
      chipEl.id = "wcsChip";
      $("view3d").appendChild(chipEl);
    }
    chipEl.classList.toggle("hidden", !text);
    if (!text) return;
    chipEl.textContent = text;
    chipEl.style.left = `${x + 14}px`;
    chipEl.style.top = `${y - 28}px`;
  }

  /** What is under a point of the canvas: the nearest dot within reach, else the face. */
  function under(px, py) {
    const v = state.three, T = v.THREE, el = v.renderer.domElement;
    let best = null;
    for (const d of pick.dots) {
      const q = d.position.clone().project(v.camera);
      if (q.z > 1) continue;
      const far = Math.hypot(((q.x + 1) / 2) * el.clientWidth - px, ((1 - q.y) / 2) * el.clientHeight - py);
      // (one behind another: the one in front)
      if (far < 11 && (!best || far < best.far - 1 || (Math.abs(far - best.far) <= 1 && q.z < best.z))) best = { far, z: q.z, dot: d, point: d.userData.point };
    }
    if (best || !pick.mesh) return best;
    const ray = new T.Raycaster();
    ray.setFromCamera(new T.Vector2((px / el.clientWidth) * 2 - 1, 1 - (py / el.clientHeight) * 2), v.camera);
    const h = ray.intersectObject(pick.mesh)[0];
    const id = h && pick.list[pick.of[h.faceIndex]]?.id;
    const f = id && pick.byFace.get(id);
    return f ? { face: id, point: f } : null;
  }

  function paint(hot) {
    if (hot?.dot === pick.hot?.dot && hot?.face === pick.hot?.face) return;
    const was = pick.hot;
    pick.hot = hot;
    for (const d of pick.dots) d.material.color.setHex(d === hot?.dot ? HOT : d.userData.color);
    // (a face's point: a dot of its own)
    if (was?.mark) {
      layer(state.three).remove(was.mark);
      pick.dots = pick.dots.filter((d) => d !== was.mark);
      was.mark.geometry.dispose();
      was.mark.material.dispose();
    }
    if (hot?.face) {
      const T = state.three.THREE;
      hot.mark = new T.Mesh(new T.SphereGeometry(1, 16, 12), new T.MeshBasicMaterial({ color: HOT, depthTest: false, depthWrite: false, transparent: true }));
      hot.mark.position.set(...hot.point.at);
      hot.mark.renderOrder = 941;
      hot.mark.userData = { point: hot.point, color: HOT };
      layer(state.three).add(hot.mark);
      pick.dots.push(hot.mark);
    }
    if (pick.mesh && was?.face !== hot?.face) {
      const col = pick.mesh.geometry.attributes.color;
      const set = (id, c) => {
        const k = id ? pick.list.findIndex((r) => r.id === id) : -1;
        if (k < 0) return;
        for (let i = 0; i < pick.of.length; i++) if (pick.of[i] === k) for (let q = 0; q < 3; q++) col.array.set(c, 9 * i + 3 * q);
      };
      set(was?.face, [0.72, 0.72, 0.72]);
      set(hot?.face, [0.96, 0.62, 0.04]);
      col.needsUpdate = true;
    }
    window.__marcam.kickView?.();
  }

  const host = $("view3d");
  let down = null, frame = 0;
  const inView = (ev) => {
    const el = state.three?.renderer?.domElement;
    if (!el || ev.target !== el) return null;
    const r = el.getBoundingClientRect();
    return [ev.clientX - r.left, ev.clientY - r.top];
  };
  host.addEventListener("pointerdown", (ev) => pick && (down = [ev.clientX, ev.clientY]), true);
  host.addEventListener("pointermove", (ev) => {
    if (!pick || ev.buttons || frame) return;
    const q = inView(ev);
    frame = requestAnimationFrame(() => {
      frame = 0;
      if (!pick) return;
      const hot = q && under(...q);
      paint(hot || null);
      chip(hot?.point.label && cap(hot.point.label), ...(q || [0, 0]));
    });
  });
  host.addEventListener("pointerleave", () => {
    if (!pick) return;
    paint(null);
    chip(null);
  });
  host.addEventListener("click", (ev) => {
    if (!pick) return;
    const q = inView(ev);
    if (!q) return;
    ev.stopImmediatePropagation();
    // (a drag turned the view)
    if (down && Math.hypot(ev.clientX - down[0], ev.clientY - down[1]) > 4) return;
    const hot = under(...q);
    if (!hot) return;
    const s = setup();
    endPick();
    setZero(s, hot.point.zero, hot.point.at, hot.point.label).catch((e) => showError(e.message));
  }, true);
  document.addEventListener("keydown", (ev) => {
    if (!pick || ev.key !== "Escape") return;
    ev.stopImmediatePropagation();
    endPick();
  }, true);

  function reset() {
    endPick();
    known.clear();
    asking = null;
  }

  return { pane, fill, refresh, place, follow, onField, handleAt, startPick, endPick, check, reset, originOf: () => (setup() ? originOf(setup()) : null), get picking() { return !!pick; } };
}
