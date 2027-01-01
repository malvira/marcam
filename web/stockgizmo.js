// (Mar: "stock sizing should get visual gizmos as well") The stock's sizes as handles in the 3D
// view, shown while the Stock's pane is (the Stock selected): the handles look and drag as an
// operation's limits do (rangegizmo.js). A block: its X and Y sides (it grows about its middle, as
// typed) and its bottom (its top stays: Z0). A bar on the 4th axis: its back end (its length) and
// its top (its diameter, side, height or across flats), and a rectangular bar's side (its width);
// a bar lying in a vise (or standing in it): its far end, and its section's free sides.
// As one is dragged its field in the pane follows and the stock is drawn from it at once (the
// field's "scrubstep", as when the field is dragged); let go, the field applies as typed: one edit,
// one plan. (Mar: "changing stock size with handles should have snaps, maybe 0.1mm and shift goes
// to fine adjust") Sizes snap to 0.1 mm; Shift held: fine, 0.01 mm and the pointer's travel a
// tenth as far. Never below 0.1.
// (Mar: "we also need handles to translate and rotate the stock") The Stock pane's Handles row
// (Size | Position | Rotation, where the stock has them: stockpane.js stockHandleKinds) picks which:
// Position, arrows through the stock's middle: a block's middle X, middle Y and top Z (stPX, stPY,
// stPZ), a stock from a file's offset, a carried piece's offset; Rotation, rings: a bar's flats about
// its axis (Turned, stAngle), a carried piece's three angles. A position snaps to 0.1 mm (Shift:
// 0.01) and a turn to 1 degree (Shift: 0.1), as sizes do; the fields follow live, the stock drawn
// from them, and the one edit is made on release.

import { dragSnap } from "./dragsnap.js";

export const TURN_STEP = 1;
export const TURN_FINE_STEP = 0.1;

/** The angle (degrees) a ring's drag gives, as stockDragSize does for a length: `dr` is the drag
 *  ({ from, t0, k }: `from` the angle where the pointer was at `t0` degrees round the ring), `t`
 *  where the pointer is now (unwrapped: past 180 goes on to 181), `fine` whether Shift is held
 *  (0.1 degree steps and a tenth of the travel; else 1 degree). Never jumps when Shift changes. */
export function stockDragAngle(dr, t, fine) {
  return dragSnap(dr, t, fine, -Infinity, TURN_STEP, TURN_FINE_STEP);
}

/** The position a move handle's drag gives (mm, 0.1; Shift 0.01), any value allowed. */
export function stockDragPosition(dr, t, fine) {
  return dragSnap(dr, t, fine);
}

/** The angle of a pointer ray's hit on the plane through `c` (an array) with normal axis `k`, in
 *  degrees about that axis (right-handed: about X from +Y to +Z), or null (the ray along the
 *  plane). `o` and `d`: the ray's origin and direction (arrays). */
export function ringAngle(o, d, c, k) {
  const dn = d[k];
  if (Math.abs(dn) < 1e-4) return null;
  const t = (c[k] - o[k]) / dn;
  const p = [0, 1, 2].map((i) => o[i] + t * d[i] - c[i]);
  const [a, b] = [[1, 2], [2, 0], [0, 1]][k];
  return (Math.atan2(p[b], p[a]) * 180) / Math.PI;
}

/** `a` degrees moved to the nearest turn of 360 to `prev` (so a drag past 180 goes on). */
export function unwrap(prev, a) {
  return a + 360 * Math.round((prev - a) / 360);
}

const COLOR = { x: 0xff5a3c, y: 0x35c46a, z: 0x3c8cff };

/** The size a handle's drag gives: `dr` is the drag ({ from, t0, k }, `from` the size where the
 *  pointer was at `t0` along the handle's line, `k` how much the size grows per mm the face moves),
 *  `t` where the pointer is now along the line, `fine` whether Shift is held (0.01 mm steps, a
 *  tenth of the travel; else 0.1 mm). When `fine` changes the drag starts again from where it is
 *  (`dr.at`, the last pointer place, and `dr.value`, the size shown), so the size never jumps:
 *  `dr` is updated (at, fine, and on a change from and t0). Snapped to the step, never below 0.1. */
export function stockDragSize(dr, t, fine) {
  // (the one rule, dragsnap.js: the operations' limit handles snap as these do)
  return dragSnap(dr, t, fine, 0.1);
}

export function stockHandles({ state, $, modeOf = () => "size" }) {
  const g = { root: null, drag: null, handles: [], rings: [], now: null };

  /** What the handles are for now: the stock's box and the handles to show (`list`: each `{ kind:
   *  "size" | "move" | "turn", id (its field's), ax, sign, k, ... }`), or null. */
  function current() {
    const t = state.tree, v = state.three;
    if (!t?.doc || !v || v.failed || t.selected || t.picking || t.focus !== "stock") return null;
    if (document.body.dataset.playback === "open" || !$("stockPane")) return null;
    const s = t.doc.setups?.find((x) => x.id === t.setup);
    const st = s?.stock;
    if (!st) return null;
    const mode = modeOf(t.doc, s, state.stockHandleMode);
    const box = boxOf(v.groups.stock);
    if (!box) return null;
    const field = (id) => (document.getElementById(id)?.closest("#stockPane") ? id : null);
    const mv = (ids) => ({ box, mode, list: ids.filter(([id]) => field(id)).map(([id, ax, label]) => ({ kind: "move", id, ax, sign: 1, k: 1, label })) });
    // (Mar: translate and rotate) a stock the engine places by an offset: a stock from a file, a carried piece
    if (st.shape === "from_previous") {
      if (mode === "turn") return { box, mode, list: ["X", "Y", "Z"].map((a, i) => ({ kind: "turn", id: `stRot${a}`, ax: "xyz"[i], k: 1, label: `Turn ${a}`, centred: true })).filter((h) => field(h.id)) };
      return mv([["stOffX", "x", "X"], ["stOffY", "y", "Y"], ["stOffZ", "z", "Z"]]);
    }
    if (st.shape === "file") return mode === "move" ? mv([["stFOffX", "x", "X"], ["stFOffY", "y", "Y"], ["stFOffZ", "z", "Z"]]) : null;
    if (st.shape === "box" && mode === "move") return mv([["stPX", "x", "X"], ["stPY", "y", "Y"], ["stPZ", "z", "Z"]]);
    // (a bar's flats about its axis: the Turned field)
    if (mode === "turn") return field("stAngle") ? { box, mode, list: [{ kind: "turn", id: "stAngle", ax: "x", k: 1, label: "Turned", wrap: true, centred: true }] } : null;
    const vise = s.kind === "vise" || s.holding?.kind === "vise";
    // (Mar: "stock handles should allow you to translate the stock") a block's size handles and its
    // position arrows together, no Handles row choice needed to move it
    if (st.shape === "box") return { box, mode, list: [...[["stX", "x", 1, 2], ["stY", "y", 1, 2], ["stZ", "z", -1, 1]].filter(([id]) => field(id)).map(([id, ax, sign, k]) => ({ kind: "size", id, ax, sign, k })), ...mv([["stPX", "x", "X"], ["stPY", "y", "Y"], ["stPZ", "z", "Z"]]).list] };
    // (Mar: "are you going to add handles to vise stock?") a bar lying in a vise (as
    // project.js lyingBar has it): its far end (its length), the side of its section away from
    // where it sits (its low Y side at 0, its top at Z0), each moving alone
    const height = st.shape === "cylinder" || st.radius != null ? "stDia" : field("stSide") ? "stSide" : field("stH") ? "stH" : field("stAf") ? "stAf" : null;
    let sz;
    if (vise) {
      const along = s.holding?.along || "x";
      const [len, wide, high] = along === "y" ? [["y", 1], ["x", 1], ["z", -1]] : along === "z" ? [["z", -1], ["x", 1], ["y", 1]] : [["x", 1], ["y", 1], ["z", -1]];
      sz = [["stLen", len[0], len[1], 1]];
      if (height) sz.push([height, high[0], high[1], 1]);
      if (field("stW")) sz.push(["stW", wide[0], wide[1], 1]);
    } else {
      sz = [["stLen", "x", -1, 1]];
      if (height) sz.push([height, "z", 1, 2]);
      if (field("stW")) sz.push(["stW", "y", 1, 2]);
    }
    return { box, mode, list: sz.filter(([id]) => field(id)).map(([id, ax, sign, k]) => ({ kind: "size", id, ax, sign, k })) };
  }

  /** The box round what a group draws (its edges' lines and its faces), or null. */
  function boxOf(group) {
    const T = state.three.THREE;
    const b = new T.Box3();
    group.traverse((o) => {
      if ((o.isMesh || o.isLineSegments) && !o.userData.guide && o.geometry) b.expandByObject(o);
    });
    return b.isEmpty() ? null : b;
  }

  function mat(color, opacity = 1) {
    const T = state.three.THREE;
    return new T.MeshBasicMaterial({ color, transparent: true, opacity, depthTest: false, depthWrite: false, side: T.DoubleSide });
  }

  /** A handle: a white ball with two cones along `d`, and a bigger sphere, not drawn, to catch
   *  the pointer (as the operations' limits). */
  function handle(color, d) {
    const T = state.three.THREE;
    const a = new T.Group();
    for (const s of [1, -1]) {
      const c = new T.Mesh(new T.ConeGeometry(0.5, 1.4, 20), mat(color));
      const dd = d.clone().multiplyScalar(s);
      c.position.copy(dd).multiplyScalar(1.25);
      c.quaternion.setFromUnitVectors(new T.Vector3(0, 1, 0), dd);
      a.add(c);
    }
    a.add(new T.Mesh(new T.SphereGeometry(0.45, 20, 12), mat(0xffffff)));
    const pick = new T.Mesh(new T.SphereGeometry(2.1, 12, 8), new T.MeshBasicMaterial({ transparent: true, opacity: 0, depthWrite: false, depthTest: false }));
    a.add(pick);
    a.userData.pick = pick;
    return a;
  }

  /** A ring about axis `ax` (a drawn ring and a fatter one, not drawn, to catch the pointer). Its
   *  radius `r` is in mm; its tubes are a few pixels, set each frame (scale). */
  function ring(color, k) {
    const T = state.three.THREE;
    const a = new T.Group();
    a.userData.axis = k;
    a.userData.mat = mat(color, 0.95);
    a.userData.pickMat = new T.MeshBasicMaterial({ transparent: true, opacity: 0, depthWrite: false, depthTest: false });
    // (the grip: a white ball on the ring at the value, so there is a place to take hold of)
    a.userData.grip = new T.Mesh(new T.SphereGeometry(1, 20, 12), mat(0xffffff));
    a.add(a.userData.grip);
    return a;
  }

  /** (Re)build a ring's tubes for radius `r` and a pixel of `mm`. */
  function shape(a, r, mm) {
    const T = state.three.THREE;
    const key = `${r.toFixed(2)}/${mm.toFixed(4)}`;
    if (a.userData.key === key) return;
    a.userData.key = key;
    for (const o of [a.userData.vis, a.userData.pick]) {
      if (o) {
        a.remove(o);
        o.geometry.dispose();
      }
    }
    const k = a.userData.axis;
    const orient = (geo) => {
      // (a torus lies about Z: turned to lie about X or Y)
      if (k === 0) geo.rotateY(Math.PI / 2);
      else if (k === 1) geo.rotateX(Math.PI / 2);
      return geo;
    };
    a.userData.vis = new T.Mesh(orient(new T.TorusGeometry(r, 1.5 * mm, 8, 96)), a.userData.mat);
    a.userData.pick = new T.Mesh(orient(new T.TorusGeometry(r, 9 * mm, 8, 64)), a.userData.pickMat);
    a.add(a.userData.vis, a.userData.pick);
    a.userData.grip.scale.setScalar(4.5 * mm);
    for (const o of [a.userData.vis, a.userData.pick]) {
      o.renderOrder = 890;
      o.userData.guide = true;
    }
  }

  function make() {
    const v = state.three, T = v.THREE;
    const root = new T.Group();
    root.name = "stockHandles";
    // (six arrows: a size's three, then a move's three, shown together on a block)
    g.handles = ["x", "y", "z", "x", "y", "z"].map((ax) => {
      const h = handle(COLOR[ax], new T.Vector3(ax === "x" ? 1 : 0, ax === "y" ? 1 : 0, ax === "z" ? 1 : 0));
      root.add(h);
      return h;
    });
    g.rings = [0, 1, 2].map((k) => {
      const r = ring(COLOR["xyz"[k]], k);
      root.add(r);
      return r;
    });
    root.traverse((o) => {
      o.renderOrder = 890;
      o.userData.guide = true;
    });
    // (one of the view's groups, as every other thing drawn in it)
    v.groups.stockHandles = root;
    v.scene.add(root);
    g.root = root;
    g.readout = document.createElement("div");
    g.readout.className = "handle-readout hidden";
    g.readout.id = "stockReadout";
    $("view3d").appendChild(g.readout);
    g.ray = new T.Raycaster();
    const el = v.renderer.domElement;
    el.addEventListener("pointerdown", down, true);
    el.addEventListener("pointermove", move);
    el.addEventListener("pointerup", up);
    el.addEventListener("pointercancel", up);
    // (the press that dragged a handle is no click on the part)
    $("view3d").addEventListener(
      "click",
      (ev) => {
        if (!g.dragged) return;
        g.dragged = false;
        ev.stopImmediatePropagation();
      },
      true,
    );
    // (a handle as big on the screen however far the view is)
    const tick = () => {
      if (root.visible) scale();
      requestAnimationFrame(tick);
    };
    requestAnimationFrame(tick);
  }

  /** How many mm a pixel is at `w` in the view. */
  function mmAt(w) {
    const v = state.three;
    const h = v.renderer.domElement.clientHeight || 1;
    const d = v.camera.position.distanceTo(w);
    return v.camera.isPerspectiveCamera ? (2 * d * Math.tan((v.camera.fov * Math.PI) / 360)) / h : (v.camera.top - v.camera.bottom) / v.camera.zoom / h;
  }

  function scale() {
    const v = state.three;
    const w = new v.THREE.Vector3();
    for (const a of g.handles) {
      if (!a.visible) continue;
      a.getWorldPosition(w);
      const mm = mmAt(w);
      a.scale.setScalar(8 * mm);
      if (a.userData.out) {
        const i = "xyz".indexOf(a.userData.ax);
        a.position.copy(a.userData.base);
        a.position.setComponent(i, a.userData.base.getComponent(i) + 3 * 8 * mm);
      }
      a.updateMatrixWorld(true);
    }
    for (const a of g.rings) {
      if (!a.visible) continue;
      a.getWorldPosition(w);
      shape(a, a.userData.r, mmAt(w));
      a.updateMatrixWorld(true);
    }
  }

  /** The point on ring `a` at `deg` degrees (about its axis; as ringAngle has it). */
  function ringPoint(a, deg) {
    const T = state.three.THREE, k = a.userData.axis;
    const [u, w] = [[1, 2], [2, 0], [0, 1]][k];
    const q = [0, 0, 0];
    q[u] = Math.cos((deg * Math.PI) / 180);
    q[w] = Math.sin((deg * Math.PI) / 180);
    return new T.Vector3(...q).multiplyScalar(a.userData.r).add(a.position);
  }

  /** The grip (the white ball) on ring `r`: where a bar's flat faces (+Z, 90 degrees round X) turned `deg`. */
  function grip(r, deg) {
    r.userData.grip.position.copy(ringPoint(r, 90 + deg)).sub(r.position);
  }

  /** Each handle in its place: a size's on its face of the stock's box (the face it moves, at its
   *  middle); a move's arrow out from the middle of the box along its axis; a ring about the box. */
  function place(c) {
    const { min, max } = c.box;
    const mid = [0, 1, 2].map((k) => (min.getComponent(k) + max.getComponent(k)) / 2);
    for (const h of g.handles) h.visible = false;
    for (const r of g.rings) r.visible = false;
    for (const it of c.list) {
      const i = "xyz".indexOf(it.ax);
      if (it.kind === "turn") {
        // (about the axis through the origin that is nearest the box's middle: the bar's own on the rotary
        // axis; the engine turns a carried piece about the origin)
        const r = g.rings[i];
        const p = [0, 0, 0];
        p[i] = mid[i];
        r.position.set(...p);
        // (the ring round the box's far corners)
        let far = 0;
        for (const cx of [min.x, max.x]) for (const cy of [min.y, max.y]) for (const cz of [min.z, max.z]) {
          const d = [cx - p[0], cy - p[1], cz - p[2]];
          far = Math.max(far, Math.hypot(...d.filter((_, j) => j !== i)));
        }
        r.userData.r = Math.max(8, far * 1.12 + 3);
        r.userData.key = null;
        Object.assign(r.userData, { id: it.id, ax: it.ax, item: it });
        grip(r, it.id === "stAngle" ? +document.getElementById("stAngle")?.value || 0 : 0);
        r.visible = true;
        continue;
      }
      const h = g.handles[i + (it.kind === "move" ? 3 : 0)];
      const p = [...mid];
      if (it.kind === "size") p[i] = it.sign > 0 ? max.getComponent(i) : min.getComponent(i);
      h.position.set(...p);
      // (a move's arrows stand a little way out from the middle along their own axes, apart: scale())
      Object.assign(h.userData, { id: it.id, ax: it.ax, sign: it.sign, k: it.k, item: it, base: new state.three.THREE.Vector3(...p), out: it.kind === "move" });
      h.visible = true;
    }
    window.__marcam.kickView?.();
  }

  function refresh() {
    const c = current();
    g.now = c;
    if (!c) {
      if (g.root?.visible) {
        g.root.visible = false;
        window.__marcam.kickView?.();
      }
      return;
    }
    if (!g.root) make();
    g.root.visible = true;
    // (a carried piece being turned: its ring stays as it was taken hold of, not resized or moved
    // under the pointer as the piece's box changes)
    if (g.drag?.ring && g.drag.id !== "stAngle") return;
    place(c);
  }

  function rayAt(ev) {
    const v = state.three;
    const r = v.renderer.domElement.getBoundingClientRect();
    g.ray.setFromCamera(new v.THREE.Vector2(((ev.clientX - r.left) / r.width) * 2 - 1, 1 - ((ev.clientY - r.top) / r.height) * 2), v.camera);
    return g.ray.ray;
  }

  /** How far along the line p + t d the pointer is (the point of it nearest the pointer's ray). */
  function along(ev, p, d) {
    const ray = rayAt(ev);
    const w = p.clone().sub(ray.origin);
    const b = d.dot(ray.direction), k = 1 - b * b;
    if (k < 1e-4) return null;
    return (b * ray.direction.dot(w) - d.dot(w)) / k;
  }

  function down(ev) {
    if (!g.root?.visible || ev.button !== 0) return;
    rayAt(ev);
    const arrows = g.handles.filter((h) => h.visible).map((h) => h.userData.pick);
    const rings = g.rings.filter((h) => h.visible).map((h) => h.userData.pick);
    const hit = g.ray.intersectObjects([...arrows, ...rings], false)[0];
    if (!hit) return;
    const v = state.three, T = v.THREE;
    const h = hit.object.parent;
    const { id } = h.userData;
    const el = document.getElementById(id);
    const from = +el?.value;
    if (!el || !Number.isFinite(from)) return;
    ev.stopImmediatePropagation();
    ev.preventDefault();
    let dr;
    if (h.userData.axis != null) {
      // (a ring: the pointer's angle about it, kept past 180)
      const k = h.userData.axis, ray = g.ray.ray;
      const a0 = ringAngle(ray.origin.toArray(), ray.direction.toArray(), h.position.toArray(), k);
      if (a0 == null) return;
      dr = { id, el, from, from0: from, was: el.value, ring: h, t0: a0, k: 1, value: null, fine: ev.shiftKey, at: a0, prev: a0, wrap: !!h.userData.item?.wrap, label: h.userData.item?.label };
    } else {
      const { ax, sign, k } = h.userData;
      const p = new T.Vector3();
      h.getWorldPosition(p);
      const d = new T.Vector3(ax === "x" ? sign : 0, ax === "y" ? sign : 0, ax === "z" ? sign : 0);
      const t0 = along(ev, p, d);
      if (t0 == null) return;
      dr = { id, el, from, from0: from, was: el.value, p, d, t0, k, value: null, fine: ev.shiftKey, at: t0, kind: h.userData.item?.kind || "size", label: h.userData.item?.label };
    }
    v.renderer.domElement.setPointerCapture?.(ev.pointerId);
    v.controls.enabled = false;
    g.drag = dr;
    g.dragged = false;
  }

  function move(ev) {
    const dr = g.drag;
    if (!dr) return;
    let value, shown;
    const v = state.three;
    const rect = v.renderer.domElement.getBoundingClientRect();
    if (dr.ring) {
      const ray = rayAt(ev);
      const a = ringAngle(ray.origin.toArray(), ray.direction.toArray(), dr.ring.position.toArray(), dr.ring.userData.axis);
      if (a == null) return;
      const t = unwrap(dr.prev, a);
      dr.prev = t;
      g.dragged = true;
      value = stockDragAngle(dr, t, ev.shiftKey);
      shown = dr.wrap ? ((value % 360) + 360) % 360 : value;
      shown = Math.round(shown * 100) / 100;
      if (shown >= 360) shown = 0;
    } else {
      const t = along(ev, dr.p, dr.d);
      if (t == null) return;
      g.dragged = true;
      value = dr.kind === "move" ? stockDragPosition(dr, t, ev.shiftKey) : stockDragSize(dr, t, ev.shiftKey);
      shown = value;
    }
    if (value !== dr.value) {
      dr.value = value;
      dr.shown = shown;
      // (the field follows, live: the stock drawn from it at once, nothing applied yet)
      const el = document.getElementById(dr.id) || dr.el;
      dr.el = el;
      el.value = String(shown);
      el.closest(".scrub")?.classList.remove("at-default");
      el.dispatchEvent(new CustomEvent("scrubstep", { bubbles: true }));
    }
    // (the readout beside the handle where the snapped value puts it)
    const label = dr.label || document.querySelector(`label:has(#${dr.id})`)?.firstChild?.textContent.trim() || dr.id;
    let at;
    if (dr.ring) {
      // (by the grip: the ring's point at the value)
      at = ringPoint(dr.ring, dr.t0 + (value - dr.from0)).project(v.camera);
      g.readout.textContent = `${label} ${shown}°`;
      if (dr.id === "stAngle") grip(dr.ring, shown);
    } else {
      at = dr.p.clone().addScaledVector(dr.d, (value - dr.from0) / dr.k).project(v.camera);
      g.readout.textContent = `${label} ${shown} mm`;
    }
    g.readout.style.left = `${((at.x + 1) / 2) * rect.width + 16}px`;
    g.readout.style.top = `${((1 - at.y) / 2) * rect.height - 26}px`;
    g.readout.classList.remove("hidden");
  }

  function up() {
    const dr = g.drag;
    if (!dr) return;
    g.drag = null;
    g.readout.classList.add("hidden");
    state.three.controls.enabled = true;
    const el = document.getElementById(dr.id) || dr.el;
    if (dr.value != null && String(dr.shown) !== dr.was) {
      // (as typed: the pane applies it, one edit; no step of the drag drawn after it)
      window.__marcam.previewEnd?.(false);
      el.dispatchEvent(new Event("input", { bubbles: true }));
      el.dispatchEvent(new Event("change", { bubbles: true }));
    } else {
      el.value = dr.was;
      window.__marcam.previewEnd?.();
    }
    refresh();
  }

  /** (tests) Where a handle is on the screen (its field's id), or null: an arrow's ball, or (a
   *  ring) its point `ang` degrees round it. */
  function screenOf(id, ang = 45) {
    if (!g.root?.visible) return null;
    const ring = g.rings.find((x) => x.visible && x.userData.id === id);
    const h = ring || g.handles.find((x) => x.visible && x.userData.id === id);
    if (!h) return null;
    const v = state.three;
    const q = ring ? ringPoint(ring, ang) : new v.THREE.Vector3();
    if (!ring) h.getWorldPosition(q);
    q.project(v.camera);
    const r = v.renderer.domElement.getBoundingClientRect();
    return [r.left + ((q.x + 1) / 2) * r.width, r.top + ((1 - q.y) / 2) * r.height];
  }

  return { refresh, screenOf, state: g };
}
