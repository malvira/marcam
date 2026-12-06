// (Mar #30) The scale handle: a stem along X, Y and Z (red, green, blue) with a cube at its end,
// and a cube in the middle. A stem's cube dragged out or in scales the part along that axis (the
// pointer's distance along it from the middle, against where it was taken); the middle cube
// scales it alike along all three (right or up: bigger). 1% steps, Shift: 0.1%; the percent
// beside the pointer; on release one edit (the caller's).

const COLORS = [0xff3b3b, 0x3bd16f, 0x3b8bff];
const MID = 0xffd23c;
const DEG = Math.PI / 180;
/** The stems' length on the screen (px), and the cubes' size. */
const STEM_PX = 90;
const CUBE = 0.13;
/** The middle cube: this many pixels of drag double the part. */
const DOUBLE_PX = 160;

/**
 * The handle for view `v` (its THREE, camera, renderer, controls). `begin(k)` when a cube is
 * taken (k: 0 X, 1 Y, 2 Z, 3 all; false: not now), `change(k, f)` as it is dragged (f: the factor
 * from where it was), `end(k, f)` on release; `readout` the element the percent is written in,
 * `from(k)` the scale there was along k (1: as in the file; the percent shown is of that).
 */
export function makeScaler(v, { begin, change, end, readout, from = () => 1, busy = () => false }) {
  const THREE = v.THREE;
  const root = new THREE.Group();
  root.name = "scaler";
  root.renderOrder = 999;
  const mat = (color, opacity = 1) => new THREE.MeshBasicMaterial({ color, depthTest: false, depthWrite: false, transparent: true, opacity });
  const dirs = [new THREE.Vector3(1, 0, 0), new THREE.Vector3(0, 1, 0), new THREE.Vector3(0, 0, 1)];
  const handles = dirs.map((d, k) => {
    const g = new THREE.Group();
    const stem = new THREE.Line(new THREE.BufferGeometry().setFromPoints([new THREE.Vector3(), d.clone()]), new THREE.LineBasicMaterial({ color: COLORS[k], depthTest: false, depthWrite: false, transparent: true }));
    const cube = new THREE.Mesh(new THREE.BoxGeometry(CUBE, CUBE, CUBE), mat(COLORS[k]));
    cube.position.copy(d);
    // what the pointer takes: a bigger box round the cube, and the stem's outer half (not drawn)
    const pick = new THREE.Mesh(new THREE.BoxGeometry(...d.toArray().map((c) => (c ? 0.6 : 0.26))), new THREE.MeshBasicMaterial({ visible: false }));
    pick.position.copy(d).multiplyScalar(0.8);
    pick.userData.axis = k;
    g.add(stem, cube, pick);
    for (const o of [stem, cube]) o.renderOrder = 999;
    root.add(g);
    return { g, cube, pick, stem };
  });
  const mid = new THREE.Mesh(new THREE.BoxGeometry(CUBE * 1.3, CUBE * 1.3, CUBE * 1.3), mat(MID));
  mid.renderOrder = 999;
  const midPick = new THREE.Mesh(new THREE.BoxGeometry(0.3, 0.3, 0.3), new THREE.MeshBasicMaterial({ visible: false }));
  midPick.userData.axis = 3;
  root.add(mid, midPick);

  /** World units per screen pixel where the handle is. */
  function unitPerPx() {
    const cam = v.camera;
    const h = v.renderer.domElement.clientHeight || 1;
    if (cam.isOrthographicCamera) return (cam.top - cam.bottom) / cam.zoom / h;
    const d = cam.position.distanceTo(root.getWorldPosition(new THREE.Vector3()));
    return (2 * Math.tan((cam.fov * DEG) / 2) * d) / h;
  }
  const resize = () => root.scale.setScalar(STEM_PX * unitPerPx());

  let drag = null;
  const api = {
    root,
    visible: false,
    enabled: false,
    dragging: false,
    /** (each frame) where the handle is. While a stem is dragged, its cube goes with the pointer. */
    sync(position) {
      root.position.copy(position);
      root.visible = api.visible;
      handles.forEach((h, k) => {
        h.g.visible = !api.dragging || drag?.k === k || drag?.k === 3;
        const f = drag && (drag.k === k || drag.k === 3) ? drag.f : 1;
        h.cube.position.copy(dirs[k]).multiplyScalar(Math.max(0.15, Math.min(4, f)));
        h.stem.geometry.setFromPoints([new THREE.Vector3(), h.cube.position.clone()]);
      });
      resize();
      root.updateMatrixWorld(true);
    },
    /** (tests) Where cube `k` (0 X, 1 Y, 2 Z, 3 the middle) is on the screen; `rf`: that far
     *  along its stem instead (a point the pointer can be taken to). */
    screenAt(k, rf = 1) {
      if (!api.visible) return null;
      resize();
      root.updateMatrixWorld(true);
      const p = (k === 3 ? new THREE.Vector3() : dirs[k].clone().multiplyScalar(rf)).applyMatrix4(root.matrixWorld);
      const q = p.project(v.camera);
      const r = v.renderer.domElement.getBoundingClientRect();
      return [r.left + ((q.x + 1) / 2) * r.width, r.top + ((1 - q.y) / 2) * r.height];
    },
  };

  const ray = new THREE.Raycaster();
  function rayAt(ev) {
    const r = v.renderer.domElement.getBoundingClientRect();
    ray.setFromCamera(new THREE.Vector2(((ev.clientX - r.left) / r.width) * 2 - 1, -((ev.clientY - r.top) / r.height) * 2 + 1), v.camera);
    return ray;
  }
  /** How far along axis k from the middle the pointer is (world units; the point of the axis
   *  nearest the pointer's ray), or null looked along it. */
  function along(ev, k) {
    const rr = rayAt(ev).ray;
    const p = root.position, d = dirs[k];
    const w = p.clone().sub(rr.origin);
    const b = d.dot(rr.direction), q = 1 - b * b;
    if (q < 1e-4) return null;
    return (b * rr.direction.dot(w) - d.dot(w)) / q;
  }
  const snap = (f, fine) => Math.max(0.01, fine ? Math.round(f * 1000) / 1000 : Math.round(f * 100) / 100);
  const pc = (x) => `${+(x * 100).toFixed(2)}%`;

  const el = v.renderer.domElement;
  el.addEventListener(
    "pointerdown",
    (ev) => {
      if (!api.visible || !api.enabled || ev.button !== 0) return;
      root.updateMatrixWorld(true);
      const hits = rayAt(ev).intersectObjects([midPick, ...handles.filter((h) => h.g.visible).map((h) => h.pick)], false);
      if (!hits.length || busy()) return;
      // (the middle first: the stems start there)
      const k = hits.some((h) => h.object === midPick) ? 3 : hits[0].object.userData.axis;
      const t0 = k === 3 ? 1 : along(ev, k);
      if (k !== 3 && (t0 == null || Math.abs(t0) < 1e-9)) return;
      if (begin(k) === false) return;
      ev.stopImmediatePropagation();
      ev.preventDefault();
      el.setPointerCapture?.(ev.pointerId);
      drag = { k, t0, x0: ev.clientX, y0: ev.clientY, f: 1, len: STEM_PX * unitPerPx() };
      api.dragging = true;
      v.controls.enabled = false;
      api.sync(root.position);
    },
    true,
  );
  el.addEventListener("pointermove", (ev) => {
    if (!drag) return;
    let f;
    if (drag.k === 3) f = Math.pow(2, (ev.clientX - drag.x0 - (ev.clientY - drag.y0)) / DOUBLE_PX);
    else {
      const t = along(ev, drag.k);
      if (t == null) return;
      f = t / drag.t0;
    }
    f = snap(f, ev.shiftKey);
    drag.f = f;
    const now = drag.k === 3 ? [0, 1, 2].map((i) => from(i) * f) : [from(drag.k) * f];
    readout.textContent = drag.k === 3 ? (now.every((x) => x === now[0]) ? pc(now[0]) : `×${f}`) : `${"XYZ"[drag.k]} ${pc(now[0])}`;
    const r = el.getBoundingClientRect();
    readout.style.left = `${ev.clientX - r.left + 16}px`;
    readout.style.top = `${ev.clientY - r.top - 30}px`;
    readout.classList.remove("hidden");
    change(drag.k, f);
    api.sync(root.position);
    window.__marcam?.kickView?.();
  });
  const stop = (ev) => {
    if (!drag) return;
    const { k, f } = drag;
    drag = null;
    api.dragging = false;
    v.controls.enabled = true;
    el.releasePointerCapture?.(ev.pointerId);
    readout.classList.add("hidden");
    api.sync(root.position);
    end(k, f);
  };
  el.addEventListener("pointerup", stop);
  el.addEventListener("pointercancel", stop);
  return api;
}
