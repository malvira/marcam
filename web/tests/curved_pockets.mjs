// A part for picking pockets whose floor is not flat, as a binary STL: a 100 x 50 block 14 thick,
// its top at Z0. On the left a 24 mm square pocket 6 deep (corners of 5), its floor filleted 3
// all round; on the right a round one 30 mm across, 6 deep at its wall, its floor a dome 3 high.
// One closed, outward-facing surface.

const N = 96, HALF = 25, DEEP = 14;

/** How far inside a rounded square a point is. */
const inSquare = (x, y, half, corner) => {
  const a = Math.abs(x) - (half - corner), b = Math.abs(y) - (half - corner);
  return corner - Math.hypot(Math.max(a, 0), Math.max(b, 0)) - Math.min(Math.max(a, b), 0);
};
const angle = (k) => (2 * Math.PI * k) / N;
/** The points `inset` inside it, at N equal angles. */
const square = (half, corner, inset) =>
  Array.from({ length: N }, (_, k) => {
    let lo = 0, hi = 2 * half;
    for (let i = 0; i < 60; i++) {
      const m = (lo + hi) / 2;
      if (inSquare(m * Math.cos(angle(k)), m * Math.sin(angle(k)), half, corner) > inset) lo = m;
      else hi = m;
    }
    return [lo * Math.cos(angle(k)), lo * Math.sin(angle(k))];
  });
const circle = (r) => Array.from({ length: N }, (_, k) => [r * Math.cos(angle(k)), r * Math.sin(angle(k))]);
const at = (p, z) => p.map(([x, y]) => [x, y, z]);

/** The pockets' rings, down from the rim. */
const filleted = () => {
  const rings = [at(square(12, 5, 0), 0)];
  for (let k = 0; k <= 24; k++) {
    const a = (k * 3.75 * Math.PI) / 180;
    rings.push(at(square(12, 5, 3 * (1 - Math.cos(a))), -6 + 3 * (1 - Math.sin(a))));
  }
  return rings;
};
const domed = () => {
  const rings = [at(circle(15), 0)];
  for (let k = 0; k <= 40; k++) {
    const r = 15 - 0.37 * k;
    rings.push(at(circle(r), -6 + 3 * (1 - (r / 15) ** 2)));
  }
  return rings;
};
/** The part's own height at a point over the block (for a test to compare the cut with). */
export function floorAt(x, y) {
  if (x < 0) {
    const s = inSquare(x + HALF, y, 12, 5);
    if (s <= 0) return 0;
    return s >= 3 ? -6 : -6 + 3 - Math.sqrt(Math.max(0, 9 - (3 - s) ** 2));
  }
  const r = Math.hypot(x - HALF, y);
  return r >= 15 ? 0 : -6 + 3 * (1 - (r / 15) ** 2);
}

export const curvedPocketsTriangles = () => block([[-HALF, filleted(), [1, 2, 3]], [HALF, domed(), [0, 1, 3]]]);

/** Blocks 50 square side by side: each its middle's X, its pocket's rings, its outer sides. */
function block(parts) {
  const T = [];
  for (const [x0, rings, out] of parts) {
    const tri = (...q) => T.push(q.map(([x, y, z]) => [x + x0, y, z]));
    const edge = (z) =>
      Array.from({ length: N }, (_, k) => {
        const c = Math.cos(angle(k)), s = Math.sin(angle(k)), f = HALF / Math.max(Math.abs(c), Math.abs(s));
        return [f * c, f * s, z];
      });
    const band = (a, b, side) => {
      for (let k = 0; k < N; k++) {
        const l = (k + 1) % N;
        // (the block's sides: not the one between the two halves)
        if (side && !out.includes(Math.floor(((k + N / 8) % N) / (N / 4)))) continue;
        tri(a[k], a[l], b[l]);
        tri(a[k], b[l], b[k]);
      }
    };
    const top = edge(0), foot = edge(-DEEP);
    band(foot, top, true);
    band(top, rings[0]);
    for (let k = 1; k < rings.length; k++) band(rings[k - 1], rings[k]);
    const last = rings[rings.length - 1];
    for (let k = 0; k < N; k++) {
      const l = (k + 1) % N;
      tri(last[k], last[l], [0, 0, last[0][2]]);
      tri(foot[l], foot[k], [0, 0, -DEEP]);
    }
  }
  return T.filter(([a, b, c]) => [[a, b], [b, c], [c, a]].every(([p, q]) => Math.hypot(...p.map((v, i) => v - q[i])) > 1e-9));
}

/** A 50 mm square block, a pocket 28 across at its rim, rounded 2, filleted 3 at its floor, 6 deep. */
export function roundedRimTriangles() {
  const rings = [at(square(14, 7, 0), 0)];
  for (let k = 1; k <= 24; k++) {
    const a = (k * 3.75 * Math.PI) / 180;
    rings.push(at(square(14, 7, 2 * Math.sin(a)), -2 + 2 * Math.cos(a)));
  }
  for (let k = 0; k <= 24; k++) {
    const a = (k * 3.75 * Math.PI) / 180;
    rings.push(at(square(14, 7, 2 + 3 * (1 - Math.cos(a))), -6 + 3 * (1 - Math.sin(a))));
  }
  return block([[0, rings, [0, 1, 2, 3]]]);
}
export function roundedFloorAt(x, y) {
  const s = inSquare(x, y, 14, 7);
  if (s <= 0) return 0;
  if (s < 2) return -2 + Math.sqrt(4 - s * s);
  return s >= 5 ? -6 : -6 + 3 - Math.sqrt(Math.max(0, 9 - (5 - s) ** 2));
}

/** As a binary STL (a Buffer). */
export function curvedPocketsStl(T = curvedPocketsTriangles()) {
  const buf = Buffer.alloc(84 + 50 * T.length);
  buf.write("marcam test: pockets with curved floors", 0, "ascii");
  buf.writeUInt32LE(T.length, 80);
  let o = 84;
  for (const t of T) {
    o += 12; // (normals: worked out on reading)
    for (const q of t) for (const v of q) (buf.writeFloatLE(v, o), (o += 4));
    o += 2;
  }
  return buf;
}
