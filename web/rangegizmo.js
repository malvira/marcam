// (Mar) An operation's limits as handles in the 3D view, shown while it is selected (as the
// parting's are, see partgizmo.js): the region it works in drawn faint, and a handle for each of
// its X range's ends, its Y range's, its A range's, its floor (lowest Z) on a vise and the radius
// its tip stays above on the 4th axis. As one is dragged its field under "Advanced: coordinates
// typed by hand" follows, so the operation applies and plans as when the numbers are typed.
// Lengths snap to 0.1 mm (X held at the part's ends within 0.6 mm), angles to 1°. A range is kept
// in the order it was written (a [front, back] range stays front first).
//
// On the 4th axis, X is along the bar and A round it (as the paths are drawn: A 0 on top, 90
// towards +Y); a 3+1 operation's X and Y ranges and floor are in the frame turned to its A.

const r1 = (x) => Math.round(x * 10) / 10;
const r2 = (x) => Math.round(x * 100) / 100;
const DEG = Math.PI / 180;
const SNAP = 0.6; // (mm: X held at a part's end within this)
/** The limits a handle can set, in the order they are looked for. */
export const RANGE_KEYS = ["x_range", "y_range", "a_range", "floor", "min_radius"];
const COLOR = { x: 0xff5a3c, y: 0x35c46a, z: 0x3c8cff, a: 0xd59a1c, region: 0xffd37a };

export function rangeHandles({ state, rangeInfo, $ }) {
  const g = { root: null, drag: null, handles: [] };

  /** A form field's numbers as typed (whole), else null. */
  function typed(name, n) {
    const el = $("opForm")?.elements[name];
    if (!el) return undefined;
    const t = el.value.trim();
    if (!t) return null;
    const nums = t.split(/[,\s]+/).filter(Boolean).map(Number);
    if (nums.some((v) => !Number.isFinite(v)) || nums.length !== n) return undefined;
    return n === 1 ? nums[0] : nums;
  }
  /** The field typed, else the operation's value, else null (unset: all of it). */
  function value(info, name, n) {
    const t = typed(name, n);
    if (t !== undefined) return t;
    const v = info.op[name];
    if (n === 1) return Number.isFinite(v) ? v : null;
    return Array.isArray(v) && v.length === n && v.every(Number.isFinite) ? [...v] : null;
  }

  /** The part's (or failing it the stock's) box as drawn. */
  function boxOf(group) {
    const v = state.three;
    const b = new v.THREE.Box3();
    for (const o of group?.children || []) if (!o.userData.guide && o.visible !== false) b.expandByObject(o);
    return b.isEmpty() ? null : b;
  }

  /** What is on screen: the operation's limits (typed, not applied yet, or the project's). */
  function current() {
    const v = state.three;
    if (!v || v.failed || state.machining?.expanded || document.body.dataset.playback === "open") return null;
    const info = rangeInfo();
    if (!info) return null;
    const part = boxOf(v.groups.part), stock = boxOf(v.groups.stock) || part;
    if (!stock) return null;
    const has = new Set(info.keys);
    const rotary = !info.box;
    const R = rotary ? info.radius || Math.max(stock.max.y, -stock.min.y, stock.max.z, -stock.min.z) : 0;
    const pb = part || stock;
    // (3+1 on the bar: its box in the frame turned to its A)
    const three = has.has("y_range") || has.has("floor");
    const c = { rotary, three, has, R, index: rotary && three ? info.index || 0 : 0, ends: part ? [r2(part.min.x), r2(part.max.x)] : [] };
    c.x = value(info, "x_range", 2);
    c.xSet = !!c.x;
    if (!c.x) c.x = [r2(pb.min.x), r2(pb.max.x)];
    if (has.has("y_range")) {
      c.y = value(info, "y_range", 2);
      c.ySet = !!c.y;
      if (!c.y) c.y = rotary ? [-r2(R), r2(R)] : [r2(pb.min.y), r2(pb.max.y)];
    }
    if (has.has("a_range")) {
      c.a = value(info, "a_range", 2) || [0, 360];
    }
    if (has.has("floor")) {
      c.floor = value(info, "floor", 1);
      if (c.floor == null) c.floor = rotary ? 0 : r2(pb.min.z);
    }
    if (has.has("min_radius")) c.minR = Math.max(0, value(info, "min_radius", 1) ?? 0);
    c.top = rotary ? R : stock.max.z;
    c.yBox = rotary ? [-R, R] : [stock.min.y, stock.max.y];
    return c;
  }

  // ------------------------------------------------------------------ drawing

  function mat(color, opacity = 1) {
    const T = state.three.THREE;
    return new T.MeshBasicMaterial({ color, transparent: true, opacity, depthTest: false, depthWrite: false, side: T.DoubleSide });
  }
  function lineMat(color, opacity = 1) {
    const T = state.three.THREE;
    return new T.LineBasicMaterial({ color, transparent: true, opacity, depthTest: false, depthWrite: false });
  }

  /** A handle: a white ball with two cones along `dir` (or round, for an angle), and a bigger
   *  sphere, not drawn, to catch the pointer. */
  function handle(color, dirs) {
    const T = state.three.THREE;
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
  }

  function make() {
    const v = state.three, T = v.THREE;
    const root = new T.Group();
    root.name = "rangeHandles";
    // the 4th axis's region: a shell at the bar's radius over the X and A ranges, its edges,
    // and the radius the tip stays above
    g.shell = new T.Mesh(new T.BufferGeometry(), mat(COLOR.region, 0.1));
    g.shellEdges = new T.LineSegments(new T.BufferGeometry(), lineMat(COLOR.region, 0.85));
    g.minShell = new T.Mesh(new T.BufferGeometry(), mat(COLOR.z, 0.16));
    g.minEdges = new T.LineSegments(new T.BufferGeometry(), lineMat(COLOR.z, 0.8));
    // the box (a vise, or 3+1 on the bar turned to its A): its faces faint, its edges
    g.box = new T.Group();
    g.boxFaces = new T.Mesh(new T.BoxGeometry(1, 1, 1), mat(COLOR.region, 0.07));
    g.boxEdges = new T.LineSegments(new T.EdgesGeometry(new T.BoxGeometry(1, 1, 1)), lineMat(COLOR.region, 0.85));
    g.floorFace = new T.Mesh(new T.PlaneGeometry(1, 1), mat(COLOR.z, 0.16));
    g.box.add(g.boxFaces, g.boxEdges, g.floorFace);
    const X = new T.Vector3(1, 0, 0), Y = new T.Vector3(0, 1, 0), Z = new T.Vector3(0, 0, 1);
    const both = (d) => [d.clone(), d.clone().negate()];
    g.handles = [];
    const add = (key, i, color, dirs, inBox) => {
      const h = handle(color, dirs);
      h.userData.key = key;
      h.userData.i = i;
      (inBox ? g.box : root).add(h);
      g.handles.push(h);
      return h;
    };
    // (the X ends: in the box on a vise and 3+1, round the bar otherwise)
    g.hx = [add("x_range", 0, COLOR.x, both(X), false), add("x_range", 1, COLOR.x, both(X), false)];
    g.hy = [add("y_range", 0, COLOR.y, both(Y), true), add("y_range", 1, COLOR.y, both(Y), true)];
    g.hf = add("floor", 0, COLOR.z, both(Z), true);
    // (an A end: its cones round the bar, set as it is placed)
    g.ha = [add("a_range", 0, COLOR.a, both(Y), false), add("a_range", 1, COLOR.a, both(Y), false)];
    g.hr = add("min_radius", 0, COLOR.z, both(Z), false);
    root.add(g.shell, g.shellEdges, g.minShell, g.minEdges, g.box);
    root.traverse((o) => {
      o.renderOrder = 890;
      o.userData.guide = true;
    });
    v.scene.add(root);
    g.root = root;
    g.readout = document.createElement("div");
    g.readout.className = "handle-readout hidden";
    g.readout.id = "rangeReadout";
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

  /** A point round the bar: X, radius, A (degrees; A 0 on top, 90 towards +Y), as the paths. */
  const onBar = (x, r, aDeg) => [x, r * Math.sin(aDeg * DEG), r * Math.cos(aDeg * DEG)];

  /** The shell over [x0, x1] x [a0, a1] at radius r, and its edges (the ends' arcs and the A
   *  ends' lines; a whole turn: the arcs only). */
  function shell(mesh, edges, x0, x1, a0, a1, r) {
    const T = state.three.THREE;
    const lo = Math.min(a0, a1), hi = Math.max(a0, a1);
    const whole = hi - lo >= 359.999;
    const n = Math.max(8, Math.ceil((hi - lo) / 4));
    const pos = [], idx = [], seg = [];
    for (let k = 0; k <= n; k++) {
      const a = lo + ((hi - lo) * k) / n;
      pos.push(...onBar(x0, r, a), ...onBar(x1, r, a));
      if (k < n) {
        const b = 2 * k;
        idx.push(b, b + 1, b + 3, b, b + 3, b + 2);
        seg.push(...onBar(x0, r, a), ...onBar(x0, r, lo + ((hi - lo) * (k + 1)) / n), ...onBar(x1, r, a), ...onBar(x1, r, lo + ((hi - lo) * (k + 1)) / n));
      }
    }
    if (!whole) for (const a of [lo, hi]) seg.push(...onBar(x0, r, a), ...onBar(x1, r, a), ...onBar(x0, 0, a), ...onBar(x0, r, a), ...onBar(x1, 0, a), ...onBar(x1, r, a));
    mesh.geometry.dispose();
    const geo = new T.BufferGeometry();
    geo.setAttribute("position", new T.Float32BufferAttribute(pos, 3));
    geo.setIndex(idx);
    mesh.geometry = geo;
    edges.geometry.dispose();
    edges.geometry = new T.BufferGeometry().setAttribute("position", new T.Float32BufferAttribute(seg, 3));
  }

  /** An A end's handle: on its line at radius r, its cones along the turn there. */
  function placeA(h, x, r, aDeg) {
    const T = state.three.THREE;
    h.position.set(...onBar(x, r, aDeg));
    // (the turn's direction at A: d/dA of (sin A, cos A))
    const t = new T.Vector3(0, Math.cos(aDeg * DEG), -Math.sin(aDeg * DEG));
    h.quaternion.setFromUnitVectors(new T.Vector3(0, 1, 0), t);
  }

  function place(c) {
    const T = state.three.THREE;
    const [x0, x1] = c.x;
    const xlo = Math.min(x0, x1), xhi = Math.max(x0, x1), xm = (xlo + xhi) / 2;
    const box = !c.rotary || c.three;
    // the region
    g.shell.visible = g.shellEdges.visible = !box;
    g.box.visible = box;
    g.minShell.visible = g.minEdges.visible = c.rotary && c.has.has("min_radius") && c.minR > 0.01;
    for (const h of g.hy) h.visible = c.has.has("y_range");
    g.hf.visible = c.has.has("floor");
    for (const h of g.ha) h.visible = c.rotary && c.has.has("a_range");
    g.hr.visible = c.rotary && c.has.has("min_radius");
    const a = c.a || [0, 360];
    // (the handles round the bar: on top when the A range takes it in, else at its middle)
    const lo = Math.min(a[0], a[1]), hi = Math.max(a[0], a[1]);
    const am = !c.a || hi - lo >= 359.999 || Math.floor(hi / 360) * 360 >= lo ? 0 : (a[0] + a[1]) / 2;
    if (box) {
      const yb = c.y || c.yBox;
      const ylo = Math.min(...yb), yhi = Math.max(...yb);
      const zlo = c.has.has("floor") ? c.floor : c.rotary ? -c.R : c.top - 1;
      const ztop = Math.max(c.top, zlo + 0.01);
      g.box.rotation.set(-c.index * DEG, 0, 0);
      g.boxFaces.position.set(xm, (ylo + yhi) / 2, (zlo + ztop) / 2);
      g.boxFaces.scale.set(Math.max(xhi - xlo, 0.01), Math.max(yhi - ylo, 0.01), Math.max(ztop - zlo, 0.01));
      g.boxEdges.position.copy(g.boxFaces.position);
      g.boxEdges.scale.copy(g.boxFaces.scale);
      g.floorFace.visible = c.has.has("floor");
      g.floorFace.position.set(xm, (ylo + yhi) / 2, zlo);
      g.floorFace.scale.set(Math.max(xhi - xlo, 0.01), Math.max(yhi - ylo, 0.01), 1);
      g.box.updateMatrixWorld(true);
      // (X's handles in the box's frame, on its top)
      const ym = (ylo + yhi) / 2;
      g.hx.forEach((h, i) => {
        h.position.set(c.x[i], ym, ztop).applyMatrix4(g.box.matrixWorld);
        h.quaternion.identity();
      });
      g.hy.forEach((h, i) => h.position.set(xm, c.y ? c.y[i] : yb[i], ztop));
      g.hf.position.set(xm, ylo, zlo);
    } else {
      const R = c.R * 1.02;
      shell(g.shell, g.shellEdges, xlo, xhi, a[0], a[1], R);
      g.hx.forEach((h, i) => {
        h.position.set(...onBar(c.x[i], c.R * 1.3, am));
        h.quaternion.identity();
      });
      if (c.has.has("a_range")) g.ha.forEach((h, i) => placeA(h, xm, c.R * 1.18, a[i]));
      if (c.has.has("min_radius")) {
        if (g.minShell.visible) shell(g.minShell, g.minEdges, xlo, xhi, a[0], a[1], c.minR);
        g.hr.position.set(...onBar(xlo + (xhi - xlo) * 0.25, Math.max(c.minR, 0.01), am));
        g.hr.quaternion.setFromUnitVectors(new T.Vector3(0, 0, 1), new T.Vector3(...onBar(0, 1, am)));
      }
    }
    c.am = am;
    g.now = c;
    scale();
    window.__marcam.kickView?.();
  }

  function refresh() {
    // (a drag sets its own handles; the form drawn again under it changes nothing)
    if (g.drag) return;
    const c = current();
    if (!c) {
      if (g.root) {
        if (g.root.visible) window.__marcam.kickView?.();
        g.root.visible = false;
      }
      return;
    }
    if (!g.root) make();
    g.root.visible = true;
    place(c);
  }

  // ------------------------------------------------------------------ dragging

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

  /** The angle (degrees, as A) round the bar the pointer is at, in the plane across it at x;
   *  null when that plane is seen edge on. */
  function angleAt(ev, x) {
    const ray = rayAt(ev);
    if (Math.abs(ray.direction.x) < 0.15) return null;
    const t = (x - ray.origin.x) / ray.direction.x;
    const y = ray.origin.y + t * ray.direction.y, z = ray.origin.z + t * ray.direction.z;
    return Math.atan2(y, z) / DEG;
  }

  function down(ev) {
    if (!g.root?.visible || ev.button !== 0) return;
    rayAt(ev);
    const picks = g.handles.filter((h) => h.visible && h.parent.visible).map((h) => h.userData.pick);
    const hits = g.ray.intersectObjects(picks, false);
    if (!hits.length) return;
    const v = state.three, T = v.THREE;
    const hs = hits.map((x) => x.object.parent);
    const h = hs[0];
    const { key, i } = h.userData;
    const c = g.now;
    const p = new T.Vector3();
    h.getWorldPosition(p);
    const dr = { key, i, p, h };
    if (key === "a_range") {
      // (a whole turn: both ends at one place, which one goes by the way it is dragged)
      dr.both = hs.filter((x) => x.userData.key === "a_range").length > 1 || Math.abs(c.a[1] - c.a[0]) >= 359.999;
      dr.from = [...c.a];
      dr.x = p.x;
      dr.r = Math.hypot(p.y, p.z);
      dr.last = angleAt(ev, p.x);
      dr.turned = 0;
      // (seen edge on: along the turn at the handle)
      dr.d = new T.Vector3(0, Math.cos(c.a[i] * DEG), -Math.sin(c.a[i] * DEG));
      dr.t0 = along(ev, p, dr.d);
    } else {
      const local = key === "x_range" ? new T.Vector3(1, 0, 0) : key === "y_range" ? new T.Vector3(0, 1, 0) : new T.Vector3(0, 0, 1);
      // (the box turned to a 3+1 operation's A: its Y and Z turned with it; the bar's radius
      // handle points out from the axis)
      if (key === "min_radius") local.set(...onBar(0, 1, c.am));
      else if (h.parent === g.box) local.applyQuaternion(g.box.quaternion);
      dr.d = local;
      dr.t0 = along(ev, p, local);
      if (dr.t0 == null) return;
      dr.from = key === "x_range" ? c.x[i] : key === "y_range" ? c.y[i] : key === "floor" ? c.floor : c.minR;
    }
    ev.stopImmediatePropagation();
    ev.preventDefault();
    v.renderer.domElement.setPointerCapture?.(ev.pointerId);
    v.controls.enabled = false;
    g.drag = dr;
    g.dragged = false;
  }

  /** The form's field set as typed: it applies (and plans) by itself. */
  function write(k, value, done) {
    const f = $("opForm");
    const el = f?.elements[k];
    if (!el) return;
    const text = Array.isArray(value) ? value.join(", ") : String(value);
    if (el.value !== text) {
      el.value = text;
      el.dispatchEvent(new Event("input", { bubbles: true }));
    }
    if (done) el.dispatchEvent(new Event("change", { bubbles: true }));
  }

  const fmt = (x) => String(+x.toFixed(2));

  function move(ev) {
    const dr = g.drag;
    if (!dr) return;
    const c = g.now;
    let value, text;
    if (dr.key === "a_range") {
      let delta;
      const now = angleAt(ev, dr.x);
      if (now != null && dr.last != null) {
        let s = now - dr.last;
        s -= 360 * Math.round(s / 360);
        dr.turned += s;
        dr.last = now;
        delta = dr.turned;
      } else {
        const t = along(ev, dr.p, dr.d);
        if (t == null || dr.t0 == null) return;
        delta = (t - dr.t0) / dr.r / DEG;
        dr.last = null;
      }
      if (Math.abs(delta) < 0.5 && !g.dragged) return;
      // (a whole turn: dragged the way A grows, its start moves; the other way, its end)
      let i = dr.i;
      if (dr.both) {
        const lo = dr.from[0] <= dr.from[1] ? 0 : 1;
        i = delta >= 0 ? lo : 1 - lo;
      }
      const a = [...dr.from];
      a[i] = Math.round(dr.from[i] + delta);
      // (never past the other end, nor more than a turn from it)
      const other = a[1 - i], below = dr.from[i] < other;
      a[i] = below ? Math.min(Math.max(a[i], other - 360), other - 1) : Math.max(Math.min(a[i], other + 360), other + 1);
      value = a;
      dr.i = i;
      text = `A ${i === 0 ? "from" : "to"} ${a[i]}° · ${a[0]}° to ${a[1]}° (${Math.abs(a[1] - a[0])}°)`;
    } else {
      const t = along(ev, dr.p, dr.d);
      if (t == null) return;
      const raw = dr.from + t - dr.t0;
      let v = r1(raw), at = "";
      if (dr.key === "x_range") {
        const k = c.ends.findIndex((q) => Math.abs(q - raw) < SNAP);
        if (k >= 0) (v = c.ends[k]), (at = k === 0 ? " · the part's back" : " · the part's front");
        value = [...c.x];
        value[dr.i] = v;
        text = `X ${dr.i === 0 ? "start" : "end"} ${fmt(v)}${at} · ${fmt(value[0])} to ${fmt(value[1])}`;
      } else if (dr.key === "y_range") {
        value = [...c.y];
        value[dr.i] = v;
        text = `Y ${dr.i === 0 ? "start" : "end"} ${fmt(v)} · ${fmt(value[0])} to ${fmt(value[1])}`;
      } else if (dr.key === "floor") {
        value = Math.min(v, r1(c.top));
        text = `floor Z ${fmt(value)}`;
      } else {
        value = Math.max(0, Math.min(v, r1(c.R)));
        text = `tip above r ${fmt(value)} (Ø${fmt(2 * value)})`;
      }
    }
    g.dragged = true;
    dr.value = value;
    write(dr.key, value, false);
    const cur = current();
    if (cur) place(cur);
    const v = state.three;
    const q = new v.THREE.Vector3();
    dr.h.getWorldPosition(q);
    q.project(v.camera);
    const r = v.renderer.domElement.getBoundingClientRect();
    g.readout.style.left = `${((q.x + 1) / 2) * r.width + 16}px`;
    g.readout.style.top = `${((1 - q.y) / 2) * r.height - 26}px`;
    g.readout.textContent = text;
    g.readout.classList.remove("hidden");
  }

  function up() {
    const dr = g.drag;
    if (!dr) return;
    g.drag = null;
    g.readout.classList.add("hidden");
    state.three.controls.enabled = true;
    if (dr.value != null) write(dr.key, dr.value, true);
    refresh();
  }

  // (typed: the handles follow at once)
  document.addEventListener("input", (ev) => ev.target.closest?.("#opForm") && refresh());
  document.addEventListener("change", (ev) => ev.target.closest?.("#opForm") && setTimeout(refresh, 0));

  /** (tests) Where a handle is on the screen: its key and end (0, 1). */
  function screenOf(key, i = 0) {
    if (!g.root?.visible) return null;
    const h = g.handles.find((x) => x.userData.key === key && x.userData.i === i);
    if (!h?.visible) return null;
    const v = state.three;
    const q = new v.THREE.Vector3();
    h.getWorldPosition(q);
    q.project(v.camera);
    const r = v.renderer.domElement.getBoundingClientRect();
    return [r.left + ((q.x + 1) / 2) * r.width, r.top + ((1 - q.y) / 2) * r.height];
  }

  return { refresh, screenOf, state: g };
}
