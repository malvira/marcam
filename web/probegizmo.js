// (Mar, probe features) A probe feature's place and size as handles in the 3D view, shown while its
// operation is selected: its outline drawn at the stock's top (a bore's circle, a pocket's
// rectangle, a boss's post and the ring cleared round it), a white handle on its centre that
// drags it across the stock (X and Y), and a handle at its +X side (its diameter or width) and,
// for a pocket, one at its +Y side (its height). Nothing is placed for the user: they put it where
// the probe is to go. As one is dragged its fields in the form follow; the form is not applied under
// it (the body's class "handle-dragging", as the operations' limit handles do), so a drag is one
// edit and one plan, on release. Lengths snap as the other handles do (dragsnap.js): 0.1 mm,
// Shift held 0.01 mm and a tenth of the travel.
// (Mar: "snap position the feature on center to one of the axes of the part") dragging the centre,
// each of X and Y snaps to the middle of the part's box (the stock's, with no part in the setup) when
// it comes within 1 mm of it; faint lines across the stock at those middles are drawn while it is
// dragged, the one snapped to brighter, and the readout says "part centre" (or "stock centre").
// Shift (fine adjust) leaves it off.

import { dragSnap } from "./dragsnap.js";

const WHITE = 0xffffff, X = 0xff5a3c, Y = 0x35c46a, EDGE = 0xffd37a;
const r2 = (x) => Math.round(x * 100) / 100;
const SNAP_MM = 1;
const DEG = Math.PI / 180;
// (Mar: "build the 4th axis probe pocket", indexed, X and A zero) on a bar (a rotary setup) the feature
// is indexed to an A angle: its centre handle rides on the bar, sliding along X and, dragged round
// it, setting the A angle (1 degree steps, Shift 0.1; X snaps to the part's middle within 1 mm,
// A to a quarter turn within 2 degrees); the outline and the size handles stand on the bar where
// the tool comes down on it (the whole set turned to the angle about the axis).
const isBox = (s) => s?.stock?.shape === "box" || s?.kind === "vise" || s?.holding?.kind === "vise";

export function probeHandles({ state, $ }) {
  const g = { root: null, drag: null, handles: {}, now: null, outline: null, key: "" };

  /** The selected probe feature as the form has it, or null. */
  function current() {
    const t = state.tree, v = state.three;
    if (!t?.doc || !v || v.failed || !t.selected || t.picking) return null;
    const f = $("opForm");
    if (!f || !f.elements.shape || !f.elements.width || !f.elements.x || !f.elements.y) return null;
    if (document.body.dataset.playback === "open") return null;
    const num = (k, d) => {
      const n = parseFloat(f.elements[k]?.value);
      return Number.isFinite(n) ? n : d;
    };
    const s = t.doc.setups?.find((x) => x.id === t.setup);
    const box = boxOf(v.groups.stock);
    if (!s) return null;
    const bar = !isBox(s) && !!f.elements.index_a;
    // (a bar: its radius is the top the tool comes down to)
    const R = bar && box ? Math.max(box.max.y, box.max.z) : 0;
    const top = (() => {
      const n = parseFloat(f.elements.top?.value);
      return Number.isFinite(n) ? n : bar ? R : box ? box.max.z : 0;
    })();
    return { shape: f.elements.shape.value || "bore", x: num("x", 0), y: num("y", 0), width: num("width", 6), height: num("height", 10), ring: num("ring", 6), top, bar, R, index: bar ? num("index_a", 0) : 0 };
  }

  function boxOf(group) {
    const T = state.three.THREE;
    const b = new T.Box3();
    group?.traverse((o) => {
      if ((o.isMesh || o.isLineSegments) && !o.userData.guide && o.geometry) b.expandByObject(o);
    });
    return b.isEmpty() ? null : b;
  }

  const mat = (color, opacity = 1) => new (state.three.THREE.MeshBasicMaterial)({ color, transparent: true, opacity, depthTest: false, depthWrite: false, side: state.three.THREE.DoubleSide });

  /** A handle: a ball with a cone each way along `d` (none: a ball alone), and a bigger invisible sphere to catch the pointer. */
  function handle(color, d) {
    const T = state.three.THREE;
    const a = new T.Group();
    if (d) {
      for (const s of [1, -1]) {
        const c = new T.Mesh(new T.ConeGeometry(0.5, 1.4, 20), mat(color));
        const dd = d.clone().multiplyScalar(s);
        c.position.copy(dd).multiplyScalar(1.25);
        c.quaternion.setFromUnitVectors(new T.Vector3(0, 1, 0), dd);
        a.add(c);
      }
    }
    a.add(new T.Mesh(new T.SphereGeometry(0.45, 20, 12), mat(WHITE)));
    const pick = new T.Mesh(new T.SphereGeometry(2.1, 12, 8), new T.MeshBasicMaterial({ transparent: true, opacity: 0, depthWrite: false, depthTest: false }));
    a.add(pick);
    a.userData.pick = pick;
    return a;
  }

  function make() {
    const v = state.three, T = v.THREE;
    const root = new T.Group();
    root.name = "probeHandles";
    g.handles = {
      centre: handle(WHITE, null),
      width: handle(X, new T.Vector3(1, 0, 0)),
      height: handle(Y, new T.Vector3(0, 1, 0)),
    };
    for (const [k, h] of Object.entries(g.handles)) {
      h.userData.key = k;
      root.add(h);
    }
    g.outline = new T.Group();
    root.add(g.outline);
    root.traverse((o) => {
      o.renderOrder = 890;
      o.userData.guide = true;
    });
    // (one of the view's groups, as every other thing drawn in it)
    v.groups.probeHandles = root;
    v.scene.add(root);
    g.root = root;
    g.readout = document.createElement("div");
    g.readout.className = "handle-readout hidden";
    g.readout.id = "probeReadout";
    $("view3d").appendChild(g.readout);
    g.ray = new T.Raycaster();
    const el = v.renderer.domElement;
    el.addEventListener("pointerdown", down, true);
    el.addEventListener("pointermove", move);
    el.addEventListener("pointerup", up);
    el.addEventListener("pointercancel", up);
    $("view3d").addEventListener(
      "click",
      (ev) => {
        if (!g.dragged) return;
        g.dragged = false;
        ev.stopImmediatePropagation();
      },
      true,
    );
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
    for (const a of Object.values(g.handles)) {
      if (!a.visible) continue;
      a.getWorldPosition(w);
      const d = v.camera.position.distanceTo(w);
      const mm = v.camera.isPerspectiveCamera ? (2 * d * Math.tan((v.camera.fov * Math.PI) / 360)) / h : (v.camera.top - v.camera.bottom) / v.camera.zoom / h;
      a.scale.setScalar(8 * mm);
      a.updateMatrixWorld(true);
    }
  }

  /** The outline lines: a circle of radius r (or a rectangle) about the centre, at the top. */
  function line(points, color) {
    const T = state.three.THREE;
    const geo = new T.BufferGeometry().setFromPoints(points);
    const l = new T.LineLoop(geo, new T.LineBasicMaterial({ color, transparent: true, opacity: 0.9, depthTest: false, depthWrite: false }));
    l.renderOrder = 889;
    l.userData.guide = true;
    return l;
  }
  const circle = (c, r, z) => Array.from({ length: 72 }, (_, k) => new (state.three.THREE.Vector3)(c.x + r * Math.cos((k * Math.PI) / 36), c.y + r * Math.sin((k * Math.PI) / 36), z));

  function draw(c) {
    const T = state.three.THREE;
    const key = JSON.stringify(c);
    if (key !== g.key) {
      g.key = key;
      for (const o of [...g.outline.children]) {
        g.outline.remove(o);
        o.geometry.dispose();
        o.material.dispose();
      }
      const z = c.top + 0.05;
      if (c.shape === "pocket") {
        const [hw, hh] = [c.width / 2, c.height / 2];
        g.outline.add(line([new T.Vector3(c.x - hw, c.y - hh, z), new T.Vector3(c.x + hw, c.y - hh, z), new T.Vector3(c.x + hw, c.y + hh, z), new T.Vector3(c.x - hw, c.y + hh, z)], EDGE));
      } else {
        g.outline.add(line(circle(c, c.width / 2, z), EDGE));
        if (c.shape === "boss") g.outline.add(line(circle(c, c.width / 2 + c.ring, z), 0x8a7a4a));
      }
    }
    const z = c.top;
    // (a bar: the set turned to the A angle about the axis)
    g.root.rotation.set(c.bar ? -c.index * DEG : 0, 0, 0);
    g.root.updateMatrixWorld(true);
    g.handles.centre.position.set(c.x, c.y, z);
    g.handles.width.position.set(c.x + c.width / 2, c.y, z);
    g.handles.height.position.set(c.x, c.y + c.height / 2, z);
    g.handles.height.visible = c.shape === "pocket";
    g.handles.centre.visible = g.handles.width.visible = true;
    window.__marcam.kickView?.();
  }

  function refresh() {
    if (g.drag) return;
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
    draw(c);
  }

  function rayAt(ev) {
    const v = state.three;
    const r = v.renderer.domElement.getBoundingClientRect();
    g.ray.setFromCamera(new v.THREE.Vector2(((ev.clientX - r.left) / r.width) * 2 - 1, 1 - ((ev.clientY - r.top) / r.height) * 2), v.camera);
    return g.ray.ray;
  }

  /** How far along the line p + t d the pointer is. */
  function along(ev, p, d) {
    const ray = rayAt(ev);
    const w = p.clone().sub(ray.origin);
    const b = d.dot(ray.direction), k = 1 - b * b;
    if (k < 1e-4) return null;
    return (b * ray.direction.dot(w) - d.dot(w)) / k;
  }

  /** Where the pointer's ray meets the horizontal plane at `z` (x, y), or null. */
  function onPlane(ev, z) {
    const ray = rayAt(ev);
    if (Math.abs(ray.direction.z) < 1e-4) return null;
    const t = (z - ray.origin.z) / ray.direction.z;
    return t > 0 ? [ray.origin.x + t * ray.direction.x, ray.origin.y + t * ray.direction.y] : null;
  }

  function write(k, value, done) {
    const el = $("opForm")?.elements[k];
    if (!el) return;
    const text = String(value);
    if (el.value !== text) {
      el.value = text;
      el.dispatchEvent(new Event("input", { bubbles: true }));
    }
    if (done) el.dispatchEvent(new Event("change", { bubbles: true }));
  }

  /** Where the pointer's ray meets the bar's surface (radius R about the X axis): [x, A degrees], or null. */
  function onBar(ev, R) {
    const ray = rayAt(ev);
    const { origin: o, direction: d } = ray;
    const a = d.y * d.y + d.z * d.z;
    if (a < 1e-9) return null;
    const b = 2 * (o.y * d.y + o.z * d.z), c = o.y * o.y + o.z * o.z - R * R;
    const disc = b * b - 4 * a * c;
    if (disc < 0) return null;
    const t = (-b - Math.sqrt(disc)) / (2 * a);
    if (t < 0) return null;
    const y = o.y + t * d.y, z = o.z + t * d.z;
    return [o.x + t * d.x, Math.atan2(y, z) / DEG];
  }

  /** The middle of the part's box (the stock's with no part): { x, y, z0, z1, of }, or null. */
  function middle() {
    const v = state.three;
    const part = boxOf(v.groups.part), stock = boxOf(v.groups.stock);
    const b = part || stock;
    if (!b) return null;
    return { x: r2((b.min.x + b.max.x) / 2), y: r2((b.min.y + b.max.y) / 2), box: stock || b, of: part ? "part" : "stock" };
  }

  /** The faint lines across the stock at the middle (the snapped one lit), made as a drag starts. */
  function guides(m, lit) {
    const T = state.three.THREE;
    if (!g.guides) {
      g.guides = new T.Group();
      g.root.add(g.guides);
    }
    for (const o of [...g.guides.children]) {
      g.guides.remove(o);
      o.geometry.dispose();
      o.material.dispose();
    }
    if (!m) return;
    const z = (g.now?.top ?? m.box.max.z) + 0.1;
    const { min, max } = m.box;
    const mk = (a, b, on) => {
      const l = new T.Line(new T.BufferGeometry().setFromPoints([a, b]), new T.LineBasicMaterial({ color: on ? 0xffffff : 0x8aa0c8, transparent: true, opacity: on ? 1 : 0.55, depthTest: false, depthWrite: false }));
      l.renderOrder = 888;
      l.userData.guide = true;
      g.guides.add(l);
    };
    if (g.now?.bar) {
      // (a bar: a ring round it at the middle X)
      const R = g.now.R + 0.1;
      const ring = Array.from({ length: 73 }, (_, k) => new T.Vector3(m.x, R * Math.sin(k * 5 * DEG), R * Math.cos(k * 5 * DEG)));
      const l = new T.Line(new T.BufferGeometry().setFromPoints(ring), new T.LineBasicMaterial({ color: lit.x ? 0xffffff : 0x8aa0c8, transparent: true, opacity: lit.x ? 1 : 0.55, depthTest: false, depthWrite: false }));
      l.renderOrder = 888;
      l.userData.guide = true;
      g.guides.add(l);
      window.__marcam.kickView?.();
      return;
    }
    mk(new T.Vector3(m.x, min.y - 4, z), new T.Vector3(m.x, max.y + 4, z), lit.x);
    mk(new T.Vector3(min.x - 4, m.y, z), new T.Vector3(max.x + 4, m.y, z), lit.y);
    window.__marcam.kickView?.();
  }

  function down(ev) {
    if (!g.root?.visible || ev.button !== 0) return;
    rayAt(ev);
    const picks = Object.values(g.handles).filter((h) => h.visible).map((h) => h.userData.pick);
    const hit = g.ray.intersectObjects(picks, false)[0];
    const c = g.now;
    if (!hit || !c) return;
    const v = state.three, T = v.THREE;
    const key = hit.object.parent.userData.key;
    ev.stopImmediatePropagation();
    ev.preventDefault();
    v.renderer.domElement.setPointerCapture?.(ev.pointerId);
    v.controls.enabled = false;
    document.body.classList.add("handle-dragging");
    g.dragged = false;
    const fine = ev.shiftKey;
    if (key === "centre" && c.bar) {
      const p0 = onBar(ev, c.R);
      if (!p0) return up();
      g.drag = { key, c, bar: true, mid: middle(), dx: { from: c.x, t0: p0[0], k: 1, fine }, da: { from: c.index, t0: p0[1], k: 1, fine }, last: p0[1], was: { x: c.x, index_a: c.index }, now: {} };
    } else if (key === "centre") {
      const p0 = onPlane(ev, c.top);
      if (!p0) return up();
      g.drag = { key, c, mid: middle(), dx: { from: c.x, t0: p0[0], k: 1, fine }, dy: { from: c.y, t0: p0[1], k: 1, fine }, was: { x: c.x, y: c.y }, now: {} };
    } else {
      const d = new T.Vector3(key === "width" ? 1 : 0, key === "height" ? 1 : 0, 0).applyQuaternion(g.root.quaternion);
      const p = new T.Vector3();
      g.handles[key].getWorldPosition(p);
      const t0 = along(ev, p, d);
      if (t0 == null) return up();
      const from = key === "width" ? c.width : c.height;
      g.drag = { key, c, p, d, dr: { from, t0, k: 2, fine, at: t0 }, was: { [key]: from }, now: {} };
    }
  }

  function move(ev) {
    const dr = g.drag;
    if (!dr) return;
    const v = state.three;
    let text;
    if (dr.bar) {
      const p = onBar(ev, dr.c.R);
      if (!p) return;
      // (the angle kept continuous across the seam at 180)
      let th = p[1];
      while (th - dr.last > 180) th -= 360;
      while (th - dr.last < -180) th += 360;
      dr.last = th;
      let x = r2(dragSnap(dr.dx, p[0], ev.shiftKey));
      let a = r2(dragSnap(dr.da, th, ev.shiftKey, -Infinity, 1, 0.1));
      const m = dr.mid;
      const lit = { x: !!m && !ev.shiftKey && Math.abs(x - m.x) < SNAP_MM, y: false };
      if (lit.x) x = m.x;
      const q = Math.round(a / 90) * 90;
      const quarter = !ev.shiftKey && Math.abs(a - q) < 2;
      if (quarter) a = q;
      guides(m, lit);
      dr.now = { x, index_a: a };
      write("x", x);
      write("index_a", a);
      Object.assign(dr.c, { x, index: a });
      text = `X ${x}${lit.x ? ` (${m.of} centre)` : ""}  A ${a}\u00b0`;
    } else if (dr.key === "centre") {
      const p = onPlane(ev, dr.c.top);
      if (!p) return;
      let x = r2(dragSnap(dr.dx, p[0], ev.shiftKey)), y = r2(dragSnap(dr.dy, p[1], ev.shiftKey));
      // (on the part's middle lines: snapped, unless Shift is held for fine adjust)
      const m = dr.mid;
      const lit = { x: !!m && !ev.shiftKey && Math.abs(x - m.x) < SNAP_MM, y: !!m && !ev.shiftKey && Math.abs(y - m.y) < SNAP_MM };
      if (lit.x) x = m.x;
      if (lit.y) y = m.y;
      guides(m, lit);
      dr.now = { x, y };
      write("x", x);
      write("y", y);
      Object.assign(dr.c, { x, y });
      text = `X ${x}${lit.x ? ` (${m.of} centre)` : ""}  Y ${y}${lit.y ? ` (${m.of} centre)` : ""}`;
    } else {
      const t = along(ev, dr.p, dr.d);
      if (t == null) return;
      const value = r2(dragSnap(dr.dr, t, ev.shiftKey, 0.1));
      dr.now = { [dr.key]: value };
      write(dr.key, value);
      dr.c[dr.key] = value;
      text = `${dr.key === "width" ? (dr.c.shape === "pocket" ? "width" : "diameter") : "height"} ${value} mm`;
    }
    g.dragged = true;
    draw(dr.c);
    g.readout.textContent = text;
    const q = new v.THREE.Vector3();
    g.handles[dr.key].getWorldPosition(q);
    q.project(v.camera);
    const r = v.renderer.domElement.getBoundingClientRect();
    g.readout.style.left = `${((q.x + 1) / 2) * r.width + 16}px`;
    g.readout.style.top = `${((1 - q.y) / 2) * r.height - 26}px`;
    g.readout.classList.remove("hidden");
  }

  function up() {
    const dr = g.drag;
    document.body.classList.remove("handle-dragging");
    state.three.controls.enabled = true;
    g.readout?.classList.add("hidden");
    if (g.guides) guides(null);
    if (!dr) return;
    g.drag = null;
    const keys = Object.keys(dr.now);
    if (keys.length) {
      // (as typed: one edit, planned once)
      keys.forEach((k, i) => write(k, dr.now[k], i === keys.length - 1));
    }
    refresh();
  }

  /** (tests) Where a handle ("centre", "width", "height") is on the screen, or null. */
  function screenOf(key) {
    const h = g.root?.visible && g.handles[key];
    if (!h || !h.visible) return null;
    const v = state.three;
    const q = new v.THREE.Vector3();
    h.getWorldPosition(q);
    q.project(v.camera);
    const r = v.renderer.domElement.getBoundingClientRect();
    return [r.left + ((q.x + 1) / 2) * r.width, r.top + ((1 - q.y) / 2) * r.height];
  }

  return { refresh, screenOf, state: g };
}
