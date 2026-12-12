// (Mar) The parting's handles in the 3D view, shown while a parting is selected: its line (a ring
// round the bar) with the groove's width on the side it goes, an arrow along X to slide it, held
// at the part's ends (marked), and one along the radius for how deep it goes (the neck). As they
// are dragged the form's fields follow, so the operation applies and plans as when they are typed.
// (Mar 2026-12-08) A third, amber, for where the cut starts (its top: the material's radius at
// the groove), with a ring there: dragged out to the bar's surface it goes back to the stock's
// (the field emptied).

const r2 = (x) => Math.round(x * 100) / 100;
const SNAP = 0.6; // (mm: held at a part's end within this)
const NECK = 0.2; // (mm: the thinnest neck left, never right through)

export function partingHandles({ state, opInfo, $ }) {
  const g = { root: null, drag: null };

  /** The parting on screen: what its form says now (typed, not applied yet), else the project. */
  function current() {
    const v = state.three;
    if (!v || v.failed || state.machining?.expanded || document.body.dataset.playback === "open") return null;
    const info = opInfo();
    if (!info || info.op.type !== "parting") return null;
    const f = $("opForm");
    const num = (name, d) => {
      const t = f?.elements[name]?.value?.trim();
      return t && Number.isFinite(+t) ? +t : d;
    };
    const x = num("x", info.op.x);
    if (!Number.isFinite(x)) return null;
    const topSet = num("top", info.op.top ?? null);
    const top = Math.min(topSet ?? info.radius, info.radius);
    const width = Math.max(num("width", info.op.width || 0), info.diameter || 1);
    const side = f?.elements.side?.value || info.op.side || "left";
    // (right through: down to the axis)
    const through = f?.elements.through ? f.elements.through.checked : !!info.op.through;
    const stop = through ? 0 : Math.max(0, num("stop_radius", info.op.stop_radius ?? 0));
    const lo = side === "left" ? x - width : side === "right" ? x : x - width / 2;
    return { x, top, topSet: topSet != null && topSet < info.radius, width, side, stop, through, lo, hi: lo + width, radius: info.radius };
  }

  /** The part's ends along X, as it is drawn. */
  function ends() {
    const v = state.three;
    const b = new v.THREE.Box3();
    for (const o of v.groups.part.children) if (!o.userData.guide) b.expandByObject(o);
    return b.isEmpty() ? [] : [r2(b.min.x), r2(b.max.x)];
  }

  function make() {
    const v = state.three, T = v.THREE;
    const root = new T.Group();
    root.name = "partingHandles";
    const mat = (color, opacity = 1) => new T.MeshBasicMaterial({ color, transparent: true, opacity, depthTest: false, side: T.DoubleSide });
    const line = (color, opacity) => new T.LineLoop(new T.BufferGeometry().setFromPoints(Array.from({ length: 96 }, (_, i) => new T.Vector3(0, Math.cos((i * Math.PI) / 48), Math.sin((i * Math.PI) / 48)))), new T.LineBasicMaterial({ color, transparent: true, opacity, depthTest: false }));
    g.ring = line(0xff5a3c, 1); // the line
    g.neck = line(0xff5a3c, 0.9); // how deep
    g.start = line(0xd59a1c, 0.95); // where the cut starts
    g.band = new T.Mesh(new T.CylinderGeometry(1, 1, 1, 96, 1, true), mat(0xff5a3c, 0.28)); // the groove
    g.band.rotation.z = Math.PI / 2;
    g.bandBox = new T.Group();
    g.bandBox.add(g.band);
    g.floor = new T.Mesh(new T.CylinderGeometry(1, 1, 1, 64, 1, true), mat(0xff5a3c, 0.5));
    g.floor.rotation.z = Math.PI / 2;
    g.floorBox = new T.Group();
    g.floorBox.add(g.floor);
    g.marks = [line(0x35c46a, 0.9), line(0x35c46a, 0.9)]; // the part's ends
    const arrow = (color, dirs) => {
      const a = new T.Group();
      for (const d of dirs) {
        const c = new T.Mesh(new T.ConeGeometry(0.5, 1.4, 20), mat(color));
        c.position.copy(d).multiplyScalar(1.25);
        c.quaternion.setFromUnitVectors(new T.Vector3(0, 1, 0), d);
        a.add(c);
      }
      a.add(new T.Mesh(new T.SphereGeometry(0.45, 20, 12), mat(0xffffff)));
      const pick = new T.Mesh(new T.SphereGeometry(2.1, 12, 8), new T.MeshBasicMaterial({ transparent: true, opacity: 0, depthWrite: false, depthTest: false }));
      a.add(pick);
      a.userData.pick = pick;
      return a;
    };
    g.ax = arrow(0xff5a3c, [new T.Vector3(1, 0, 0), new T.Vector3(-1, 0, 0)]);
    g.ar = arrow(0x3c8cff, [new T.Vector3(0, 0, 1), new T.Vector3(0, 0, -1)]);
    g.at = arrow(0xd59a1c, [new T.Vector3(0, 0, 1), new T.Vector3(0, 0, -1)]);
    root.add(g.at, g.start, g.ring, g.neck, g.bandBox, g.floorBox, ...g.marks, g.ax, g.ar);
    root.traverse((o) => {
      o.renderOrder = 900;
      o.userData.guide = true;
    });
    // (one of the view's groups, as every other thing drawn in it)
    v.groups.partingHandle = root;
    v.scene.add(root);
    g.root = root;
    g.readout = document.createElement("div");
    g.readout.className = "handle-readout hidden";
    g.readout.id = "partingReadout";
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
    for (const a of [g.ax, g.ar, g.at]) {
      const d = v.camera.position.distanceTo(a.position);
      const mm = v.camera.isPerspectiveCamera ? (2 * d * Math.tan((v.camera.fov * Math.PI) / 360)) / h : (v.camera.top - v.camera.bottom) / v.camera.zoom / h;
      a.scale.setScalar(9 * mm);
      a.updateMatrixWorld(true);
    }
  }

  function place(c) {
    const R = c.radius;
    g.ring.position.x = c.x;
    g.ring.scale.set(1, R * 1.04, R * 1.04);
    const stop = Math.max(c.stop, 0.02);
    g.neck.position.x = (c.lo + c.hi) / 2;
    g.neck.scale.set(1, stop, stop);
    g.bandBox.position.x = (c.lo + c.hi) / 2;
    g.bandBox.scale.set(c.width, Math.max(c.top, 0.02) * 1.02, Math.max(c.top, 0.02) * 1.02);
    g.start.position.x = (c.lo + c.hi) / 2;
    g.start.scale.set(1, Math.max(c.top, 0.02), Math.max(c.top, 0.02));
    g.floorBox.position.x = (c.lo + c.hi) / 2;
    g.floorBox.scale.set(c.width, stop, stop);
    const e = ends();
    g.marks.forEach((m, i) => {
      m.visible = e[i] != null;
      if (m.visible) {
        m.position.x = e[i];
        m.scale.set(1, R * 1.1, R * 1.1);
      }
    });
    g.ax.position.set(c.x, 0, R * 1.3);
    g.ar.position.set((c.lo + c.hi) / 2, 0, Math.max(stop, 0.01));
    // (the start on the other side of the bar from the depth's: the two apart however close)
    g.at.position.set((c.lo + c.hi) / 2, 0, -Math.max(c.top, 0.01));
    // (right through: no depth to drag, the neck ring gone)
    g.ar.visible = !c.through;
    g.neck.visible = !c.through;
    g.now = c;
    scale();
    window.__marcam.kickView?.();
  }

  function refresh() {
    const c = current();
    if (!c) {
      if (g.root) {
        if (g.root.visible) window.__marcam.kickView?.();
        g.root.visible = false;
      }
      return;
    }
    if (!g.root) make();
    else if (!g.root.parent) {
      // (dropped with the last project: back in the view)
      state.three.scene.add(g.root);
      state.three.groups.partingHandle = g.root;
    }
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
    // (looked along it: no telling)
    if (k < 1e-4) return null;
    return (b * ray.direction.dot(w) - d.dot(w)) / k;
  }

  function down(ev) {
    if (!g.root?.visible || ev.button !== 0) return;
    rayAt(ev);
    const hit = g.ray.intersectObjects([g.ax, g.ar, g.at].filter((a) => a.visible).map((a) => a.userData.pick), false)[0];
    if (!hit) return;
    const v = state.three, T = v.THREE;
    const k = hit.object === g.ax.userData.pick ? "x" : hit.object === g.at.userData.pick ? "top" : "stop_radius";
    const a = k === "x" ? g.ax : k === "top" ? g.at : g.ar;
    // (the start's handle under the bar: out is down)
    const p = a.position.clone(), d = k === "x" ? new T.Vector3(1, 0, 0) : new T.Vector3(0, 0, k === "top" ? -1 : 1);
    const t0 = along(ev, p, d);
    if (t0 == null) return;
    ev.stopImmediatePropagation();
    ev.preventDefault();
    v.renderer.domElement.setPointerCapture?.(ev.pointerId);
    v.controls.enabled = false;
    g.drag = { k, p, d, t0, from: k === "x" ? g.now.x : k === "top" ? g.now.top : g.now.stop };
    g.dragged = false;
  }

  /** The form's field set as typed: it applies (and plans) by itself. */
  function write(k, value, done) {
    const f = $("opForm");
    const el = f?.elements[k];
    if (!el) return;
    const text = String(value);
    if (el.value !== text) {
      el.value = text;
      el.dispatchEvent(new Event("input", { bubbles: true }));
    }
    if (done) el.dispatchEvent(new Event("change", { bubbles: true }));
  }

  function move(ev) {
    const dr = g.drag;
    if (!dr) return;
    const t = along(ev, dr.p, dr.d);
    if (t == null) return;
    g.dragged = true;
    let value = Math.round((dr.from + t - dr.t0) * 10) / 10, at = "";
    if (dr.k === "x") {
      const e = ends();
      const i = e.findIndex((q) => Math.abs(q - (dr.from + t - dr.t0)) < SNAP);
      if (i >= 0) (value = e[i]), (at = i === 0 ? " · the part's back" : " · the part's front");
    } else if (dr.k === "top") {
      // (out to the bar's surface: the stock's, the field emptied; never below the depth's)
      const floor = g.now.through ? 0.1 : g.now.stop + 0.1;
      value = Math.max(value, Math.round(floor * 10) / 10);
      if (value >= g.now.radius - 0.05) (value = ""), (at = " · the stock's surface");
    } else value = Math.min(Math.max(value, NECK), Math.round((g.now.top - 0.1) * 10) / 10);
    dr.value = value;
    write(dr.k, value, false);
    const c = current();
    if (c) place(c);
    const v = state.three;
    const q = (dr.k === "x" ? g.ax : dr.k === "top" ? g.at : g.ar).position.clone().project(v.camera);
    const r = v.renderer.domElement.getBoundingClientRect();
    g.readout.style.left = `${((q.x + 1) / 2) * r.width + 16}px`;
    g.readout.style.top = `${((1 - q.y) / 2) * r.height - 26}px`;
    g.readout.textContent = dr.k === "x" ? `X ${value.toFixed(2)}${at}` : dr.k === "top" ? (value === "" ? `starts at r ${g.now.radius.toFixed(2)}${at}` : `starts at r ${value.toFixed(2)} (Ø${(2 * value).toFixed(2)})`) : `down to r ${value.toFixed(2)} (Ø${(2 * value).toFixed(2)} neck)`;
    g.readout.classList.remove("hidden");
  }

  function up() {
    const dr = g.drag;
    if (!dr) return;
    g.drag = null;
    g.readout.classList.add("hidden");
    state.three.controls.enabled = true;
    if (dr.value != null) write(dr.k, dr.value, true);
  }

  // (typed, or the side chosen: the handles follow at once)
  document.addEventListener("input", (ev) => ev.target.closest?.("#opForm") && refresh());
  document.addEventListener("change", (ev) => ev.target.closest?.("#opForm") && setTimeout(refresh, 0));

  /** (tests) Where a handle is on the screen: "x", "stop_radius" or "top". */
  function screenOf(k) {
    if (!g.root?.visible) return null;
    const v = state.three;
    const q = (k === "x" ? g.ax : k === "top" ? g.at : g.ar).position.clone().project(v.camera);
    const r = v.renderer.domElement.getBoundingClientRect();
    return [r.left + ((q.x + 1) / 2) * r.width, r.top + ((1 - q.y) / 2) * r.height];
  }

  /** (a new project: nothing of the last one left) out of the view, the memory its shapes had
   * there freed; put back when next shown. */
  function drop() {
    if (!g.root) return;
    g.drag = null;
    g.root.visible = false;
    g.readout?.classList.add("hidden");
    state.three.scene.remove(g.root);
    delete state.three.groups.partingHandle;
    g.root.traverse((o) => o.geometry?.dispose());
  }

  return { refresh, screenOf, drop, state: g };
}
