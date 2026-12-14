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

const COLOR = { x: 0xff5a3c, y: 0x35c46a, z: 0x3c8cff };
const r2 = (x) => Math.round(x * 100) / 100;

/** The size a handle's drag gives: `dr` is the drag ({ from, t0, k }, `from` the size where the
 *  pointer was at `t0` along the handle's line, `k` how much the size grows per mm the face moves),
 *  `t` where the pointer is now along the line, `fine` whether Shift is held (0.01 mm steps, a
 *  tenth of the travel; else 0.1 mm). When `fine` changes the drag starts again from where it is
 *  (`dr.at`, the last pointer place, and `dr.value`, the size shown), so the size never jumps:
 *  `dr` is updated (at, fine, and on a change from and t0). Snapped to the step, never below 0.1. */
export function stockDragSize(dr, t, fine) {
  if (dr.fine != null && dr.fine !== fine) {
    dr.from = dr.value ?? dr.from;
    dr.t0 = dr.at ?? dr.t0;
  }
  dr.fine = fine;
  dr.at = t;
  const q = fine ? 0.01 : 0.1;
  const raw = dr.from + dr.k * (t - dr.t0) * (fine ? 0.1 : 1);
  return r2(Math.max(0.1, Math.round(raw / q) * q));
}

export function stockHandles({ state, $ }) {
  const g = { root: null, drag: null, handles: [], now: null };

  /** What the handles are for now: the stock's kind and the fields each sets, or null. */
  function current() {
    const t = state.tree, v = state.three;
    if (!t?.doc || !v || v.failed || t.selected || t.picking || t.focus !== "stock") return null;
    if (document.body.dataset.playback === "open" || !$("stockPane")) return null;
    const s = t.doc.setups?.find((x) => x.id === t.setup);
    const st = s?.stock;
    if (!st || st.shape === "file" || st.shape === "from_previous") return null;
    const vise = s.kind === "vise" || s.holding?.kind === "vise";
    const box = boxOf(v.groups.stock);
    if (!box) return null;
    const field = (id) => (document.getElementById(id)?.closest("#stockPane") ? id : null);
    if (st.shape === "box") return { box, list: [["stX", "x", 1, 2], ["stY", "y", 1, 2], ["stZ", "z", -1, 1]].filter(([id]) => field(id)) };
    // (Mar: "are you going to add handles to vise stock?") a bar lying in a vise (as
    // project.js lyingBar has it): its far end (its length), the side of its section away from
    // where it sits (its low Y side at 0, its top at Z0), each moving alone
    const height = st.shape === "cylinder" || st.radius != null ? "stDia" : field("stSide") ? "stSide" : field("stH") ? "stH" : field("stAf") ? "stAf" : null;
    if (vise) {
      const along = s.holding?.along || "x";
      const [len, wide, high] = along === "y" ? [["y", 1], ["x", 1], ["z", -1]] : along === "z" ? [["z", -1], ["x", 1], ["y", 1]] : [["x", 1], ["y", 1], ["z", -1]];
      const list = [["stLen", len[0], len[1], 1]];
      if (height) list.push([height, high[0], high[1], 1]);
      if (field("stW")) list.push(["stW", wide[0], wide[1], 1]);
      return { box, list: list.filter(([id]) => field(id)) };
    }
    const list = [["stLen", "x", -1, 1]];
    if (height) list.push([height, "z", 1, 2]);
    if (field("stW")) list.push(["stW", "y", 1, 2]);
    return { box, list: list.filter(([id]) => field(id)) };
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

  function make() {
    const v = state.three, T = v.THREE;
    const root = new T.Group();
    root.name = "stockHandles";
    g.handles = ["x", "y", "z"].map((ax) => {
      const h = handle(COLOR[ax], new T.Vector3(ax === "x" ? 1 : 0, ax === "y" ? 1 : 0, ax === "z" ? 1 : 0));
      root.add(h);
      return h;
    });
    root.traverse((o) => {
      o.renderOrder = 890;
      o.userData.guide = true;
    });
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

  function scale() {
    const v = state.three;
    const h = v.renderer.domElement.clientHeight || 1;
    const w = new v.THREE.Vector3();
    for (const a of g.handles) {
      if (!a.visible) continue;
      a.getWorldPosition(w);
      const d = v.camera.position.distanceTo(w);
      const mm = v.camera.isPerspectiveCamera ? (2 * d * Math.tan((v.camera.fov * Math.PI) / 360)) / h : (v.camera.top - v.camera.bottom) / v.camera.zoom / h;
      a.scale.setScalar(8 * mm);
      a.updateMatrixWorld(true);
    }
  }

  /** Each handle on its face of the stock's box: the face it moves, at its middle. */
  function place(c) {
    const { min, max } = c.box;
    const mid = [0, 1, 2].map((k) => (min.getComponent(k) + max.getComponent(k)) / 2);
    for (const h of g.handles) h.visible = false;
    for (const [id, ax, sign, k] of c.list) {
      const h = g.handles["xyz".indexOf(ax)];
      const i = "xyz".indexOf(ax);
      const p = [...mid];
      p[i] = sign > 0 ? max.getComponent(i) : min.getComponent(i);
      h.position.set(...p);
      Object.assign(h.userData, { id, ax, sign, k });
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
    const picks = g.handles.filter((h) => h.visible).map((h) => h.userData.pick);
    const hit = g.ray.intersectObjects(picks, false)[0];
    if (!hit) return;
    const v = state.three, T = v.THREE;
    const h = hit.object.parent;
    const { id, ax, sign, k } = h.userData;
    const el = document.getElementById(id);
    const from = +el?.value;
    if (!el || !Number.isFinite(from)) return;
    const p = new T.Vector3();
    h.getWorldPosition(p);
    const d = new T.Vector3(ax === "x" ? sign : 0, ax === "y" ? sign : 0, ax === "z" ? sign : 0);
    const t0 = along(ev, p, d);
    if (t0 == null) return;
    ev.stopImmediatePropagation();
    ev.preventDefault();
    v.renderer.domElement.setPointerCapture?.(ev.pointerId);
    v.controls.enabled = false;
    g.drag = { id, el, from, from0: from, was: el.value, p, d, t0, k, value: null, fine: ev.shiftKey, at: t0 };
    g.dragged = false;
  }

  function move(ev) {
    const dr = g.drag;
    if (!dr) return;
    const t = along(ev, dr.p, dr.d);
    if (t == null) return;
    g.dragged = true;
    const value = stockDragSize(dr, t, ev.shiftKey);
    if (value !== dr.value) {
      dr.value = value;
      // (the field follows, live: the stock drawn from it at once, nothing applied yet)
      const el = document.getElementById(dr.id) || dr.el;
      dr.el = el;
      el.value = String(value);
      el.closest(".scrub")?.classList.remove("at-default");
      el.dispatchEvent(new CustomEvent("scrubstep", { bubbles: true }));
    }
    const v = state.three;
    // (the readout beside the face where the snapped size puts it)
    const at = dr.p.clone().addScaledVector(dr.d, (value - dr.from0) / dr.k).project(v.camera);
    const r = v.renderer.domElement.getBoundingClientRect();
    g.readout.style.left = `${((at.x + 1) / 2) * r.width + 16}px`;
    g.readout.style.top = `${((1 - at.y) / 2) * r.height - 26}px`;
    g.readout.textContent = `${document.querySelector(`label:has(#${dr.id})`)?.firstChild?.textContent.trim() || dr.id} ${value} mm`;
    g.readout.classList.remove("hidden");
  }

  function up() {
    const dr = g.drag;
    if (!dr) return;
    g.drag = null;
    g.readout.classList.add("hidden");
    state.three.controls.enabled = true;
    const el = document.getElementById(dr.id) || dr.el;
    if (dr.value != null && String(dr.value) !== dr.was) {
      // (as typed: the pane applies it, one edit)
      el.dispatchEvent(new Event("input", { bubbles: true }));
      el.dispatchEvent(new Event("change", { bubbles: true }));
    } else {
      el.value = dr.was;
      window.__marcam.previewEnd?.();
    }
    refresh();
  }

  /** (tests) Where a size's handle is on the screen (its field's id), or null. */
  function screenOf(id) {
    if (!g.root?.visible) return null;
    const h = g.handles.find((x) => x.visible && x.userData.id === id);
    if (!h) return null;
    const v = state.three;
    const q = new v.THREE.Vector3();
    h.getWorldPosition(q);
    q.project(v.camera);
    const r = v.renderer.domElement.getBoundingClientRect();
    return [r.left + ((q.x + 1) / 2) * r.width, r.top + ((1 - q.y) / 2) * r.height];
  }

  return { refresh, screenOf, state: g };
}
