// The picked feature whose entry is hovered in an operation's settings, lit on the part in the
// 3D view: its faces, or (an edge) the edge itself, amber where it is seen and fainter through
// whatever is in front of it. Nothing else in the view changes: no camera, no other colours.
const AMBER = 0xf59e0b;
/** The kinds that are an edge, not faces. */
const EDGES = ["edge_loop", "circular_edge", "edge_chain"];

/** An edge's points, closed, in the frame the features were found in (Z up, turned to the
 *  operation's index; rotary: X along the axis). */
function edgePoints(x) {
  if (x.kind === "edge_loop") return x.data.path.map(([a, b]) => [a, b, x.data.z]);
  // (an edge at any heights, open or round: its own points, closed when it goes round)
  if (x.kind === "edge_chain") return x.data.closed ? [...x.data.path3, x.data.path3[0]] : x.data.path3;
  return Array.from({ length: 97 }, (_, k) => [x.data.x, x.data.r * Math.cos((k * Math.PI) / 48), x.data.r * Math.sin((k * Math.PI) / 48)]);
}

/** A tube along the points: a drawn line is one pixel wide whatever is asked for. */
function tube(THREE, pts, r) {
  const at = pts.map((p) => new THREE.Vector3(...p)).filter((p, i, l) => !i || p.distanceTo(l[i - 1]) > 1e-6);
  const pos = [], normal = [], up = new THREE.Vector3(0, 0, 1);
  const add = (g) => {
    const flat = g.toNonIndexed();
    pos.push(...flat.attributes.position.array);
    normal.push(...flat.attributes.normal.array);
    g.dispose();
    flat.dispose();
  };
  for (let i = 1; i < at.length; i++) {
    const d = at[i].clone().sub(at[i - 1]);
    const len = d.length();
    // (a little over its end, so corners have no gap)
    const g = new THREE.CylinderGeometry(r, r, len + r, 8, 1);
    g.rotateX(Math.PI / 2);
    g.applyQuaternion(new THREE.Quaternion().setFromUnitVectors(up, d.divideScalar(len)));
    g.translate(...at[i].clone().add(at[i - 1]).multiplyScalar(0.5).toArray());
    add(g);
  }
  const out = new THREE.BufferGeometry();
  out.setAttribute("position", new THREE.Float32BufferAttribute(pos, 3));
  out.setAttribute("normal", new THREE.Float32BufferAttribute(normal, 3));
  return out;
}

/** The faces' triangles (`part`: those of them that are the feature's, when not all). */
function facesOf(THREE, regions, ids, part) {
  const want = new Set(ids);
  const on = regions.list.map((r) => want.has(r.id));
  const pos = [];
  for (let k = 0; k < regions.of.length; k++) if (on[regions.of[k]] && (!part || part[k])) for (let q = 0; q < 9; q++) pos.push(regions.tri[9 * k + q]);
  const out = new THREE.BufferGeometry();
  out.setAttribute("position", new THREE.Float32BufferAttribute(pos, 3));
  out.computeVertexNormals();
  return out;
}

/**
 * Feature `x` lit in the scene of `v` (the 3D view), its faces from `regions` ({list, of, tri}),
 * found with the part turned to `indexA` degrees about X: returns what puts it out again.
 */
export function lightUp(v, x, regions, indexA = 0) {
  const { THREE } = v;
  const edge = EDGES.includes(x.kind);
  const box = new THREE.Box3().setFromArray(regions.tri);
  const g = edge ? tube(THREE, edgePoints(x), Math.max(0.05, box.getSize(new THREE.Vector3()).length() * 0.004)) : facesOf(THREE, regions, x.faces, x.on);
  const grp = new THREE.Group();
  // (just over the faces it lies on)
  const solid = new THREE.MeshLambertMaterial({ color: AMBER, emissive: AMBER, emissiveIntensity: 0.45, side: THREE.DoubleSide, polygonOffset: true, polygonOffsetFactor: -2, polygonOffsetUnits: -2 });
  // what is behind something: seen through it
  const through = new THREE.MeshBasicMaterial({ color: AMBER, transparent: true, opacity: 0.4, depthFunc: THREE.GreaterDepth, depthWrite: false, side: THREE.DoubleSide, forceSinglePass: true });
  for (const [m, order] of [[through, 6], [solid, 7]]) {
    const o = new THREE.Mesh(g, m);
    o.renderOrder = order;
    grp.add(o);
  }
  if (edge) grp.rotation.x = (-indexA * Math.PI) / 180;
  grp.userData.lit = x.id;
  v.scene.add(grp);
  return () => {
    v.scene.remove(grp);
    g.dispose();
    solid.dispose();
    through.dispose();
  };
}
