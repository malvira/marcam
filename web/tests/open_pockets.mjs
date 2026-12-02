// Parts with pockets that are not closed all round or below, as binary STLs: made of upright columns
// on a grid, each column's top a height over (x, y), or nothing (through). Z0 is the top.

const FOOT = -14;

/** Lines from a to b every `step`, with `also` among them. */
const lines = (a, b, step, also = []) => {
  const n = Math.round((b - a) / step);
  const v = [...Array.from({ length: n + 1 }, (_, k) => a + ((b - a) * k) / n), ...also].sort((p, q) => p - q);
  return v.filter((x, k) => !k || x - v[k - 1] > 1e-6);
};

/** The triangles of the part between the lines xs and ys; `top(x, y)`: the column there, a function
 *  of (x, y), or null. Closed: walls are split where others end on them. */
function columns(xs, ys, top) {
  const nx = xs.length - 1, ny = ys.length - 1;
  const cell = (i, j) => (i < 0 || j < 0 || i >= nx || j >= ny ? null : top((xs[i] + xs[i + 1]) / 2, (ys[j] + ys[j + 1]) / 2));
  const node = (a, b) => {
    const v = [FOOT];
    for (const [di, dj] of [[-1, -1], [0, -1], [-1, 0], [0, 0]]) {
      const f = cell(a + di, b + dj);
      if (f) v.push(f(xs[a], ys[b]));
    }
    v.sort((p, q) => p - q);
    return v.filter((z, k) => !k || z - v[k - 1] > 1e-9);
  };
  const T = [];
  const same = (p, q) => p.every((v, i) => v === q[i]);
  const add = (a, b, c) => !same(a, b) && !same(b, c) && !same(c, a) && T.push([a, b, c]);
  for (let i = 0; i < nx; i++)
    for (let j = 0; j < ny; j++) {
      const f = cell(i, j);
      if (!f) continue;
      const p = (a, b) => [xs[a], ys[b], f(xs[a], ys[b])], q = (a, b) => [xs[a], ys[b], FOOT];
      add(p(i, j), p(i + 1, j), p(i + 1, j + 1));
      add(p(i, j), p(i + 1, j + 1), p(i, j + 1));
      add(q(i, j), q(i + 1, j + 1), q(i + 1, j));
      add(q(i, j), q(i, j + 1), q(i + 1, j + 1));
      for (const [o, a, b] of [
        [cell(i, j - 1), [i, j], [i + 1, j]],
        [cell(i + 1, j), [i + 1, j], [i + 1, j + 1]],
        [cell(i, j + 1), [i + 1, j + 1], [i, j + 1]],
        [cell(i - 1, j), [i, j + 1], [i, j]],
      ]) {
        const mine = ([c, d]) => f(xs[c], ys[d]), other = ([c, d]) => (o ? o(xs[c], ys[d]) : FOOT);
        if (mine(a) <= other(a) + 1e-9 && mine(b) <= other(b) + 1e-9) continue;
        const chain = (c) => node(...c).filter((z) => z >= other(c) - 1e-9 && z <= mine(c) + 1e-9).map((z) => [xs[c[0]], ys[c[1]], z]);
        const l = chain(a), r = chain(b);
        let u = 0, v = 0;
        while (u + 1 < l.length || v + 1 < r.length) {
          if (v + 1 < r.length && (u + 1 >= l.length || r[v + 1][2] <= l[u + 1][2])) add(l[u], r[v], r[++v]);
          else add(l[u], r[v], l[++u]);
        }
      }
    }
  return T;
}

const flat = (z) => () => z;

/** A part: its lines, its columns, and its height at a point (-Infinity: nothing there). */
const part = (xs, ys, top) => ({
  triangles: () => columns(xs, ys, top),
  height: (x, y) => {
    if (x < xs[0] || x > xs[xs.length - 1] || y < ys[0] || y > ys[ys.length - 1]) return -Infinity;
    const f = top(x, y);
    return f ? f(x, y) : -Infinity;
  },
});

/** A 100 x 50 block: a slot 12 wide along Y, 25 from the left, open at both ends, its bottom round
 *  with 1 mm upright walls; a notch 20 long and 14 wide in the right side, flat, 5 deep. */
export const openPart = part(lines(-31, -19, 0.25, [-50, 30, 50]), [-25, -7, 7, 25], (x, y) =>
  Math.abs(x + 25) < 6 ? (u) => -1 - 0.7 * Math.sqrt(Math.max(0, 36 - (u + 25) ** 2)) : x > 30 && Math.abs(y) < 7 ? flat(-5) : flat(0),
);

/** A 100 x 50 block stepped 3 down to the right of its middle: a pocket 24 x 20 over the step, its
 *  floor falling to the right, 6 to 8 deep. */
export const stepPart = part([-50, -12, 0, 12, 50], [-25, -10, 10, 25], (x, y) => (Math.abs(x) < 12 && Math.abs(y) < 10 ? (u) => -7 - u / 12 : flat(x > 0 ? -3 : 0)));

/** A 100 x 50 block: on the left a pocket 24 x 20, its floor sloped, 5 to 7 deep, an opening 8 square
 *  through its floor; on the right one 20 x 16 straight through, with a ledge 4 down at its left. */
export const throughPart = part([-50, -37, -29, -21, -13, 15, 21, 35, 50], [-25, -10, -8, -4, 4, 8, 10, 25], (x, y) => {
  if (Math.abs(x + 25) < 4 && Math.abs(y) < 4) return null;
  if (Math.abs(x + 25) < 12 && Math.abs(y) < 10) return (u) => -6 - (u + 25) / 12;
  if (x > 15 && x < 35 && Math.abs(y) < 8) return x < 21 ? flat(-4) : null;
  return flat(0);
});

/** Part `p` with its outer sides (X ±sx, Y ±sy) drafted `deg`, wider below. */
const drafted = (p, sx, sy, deg) => {
  const k = Math.tan((deg * Math.PI) / 180);
  const out = (v, s, z) => (Math.abs(Math.abs(v) - s) < 1e-9 ? v - Math.sign(v) * z * k : v);
  return {
    triangles: () => p.triangles().map((t) => t.map(([x, y, z]) => [out(x, sx, z), out(y, sy, z), z])),
    height: (x, y) => {
      const past = Math.max(0, Math.abs(x) - sx, Math.abs(y) - sy);
      const z = p.height(Math.max(-sx, Math.min(sx, x)), Math.max(-sy, Math.min(sy, y)));
      const h = past ? Math.min(z, -past / k) : z;
      return h >= FOOT ? h : -Infinity;
    },
  };
};

/** The open slot and notch's block with its sides drafted 8 degrees. */
export const draftedPart = drafted(openPart, 50, 25, 8);

/** Part `p` turned `deg` about X, its middle (`z` below its top) on the axis. */
export const turnedPart = (p, z, deg) => {
  const s = Math.sin((deg * Math.PI) / 180), c = Math.cos((deg * Math.PI) / 180);
  return { triangles: () => p.triangles().map((t) => t.map(([x, y, w]) => [x, c * y - s * (w + z), s * y + c * (w + z)])) };
};

/** A bar's block for the 4th axis, 60 x 24 x 14: a slot 8 wide across it, open at both sides, its bottom
 *  sloped 4 to 5 deep; a pocket 14 x 12, its floor sloped 3 to 5; an opening 8 x 10 through. */
export const barPart = part([-30, -24, -16, -8, 6, 14, 22, 30], [-12, -6, -5, 5, 6, 12], (x, y) =>
  x > -24 && x < -16 ? (u) => -4 - (u + 24) / 8 : x > -8 && x < 6 && Math.abs(y) < 6 ? (u) => -3 - (u + 8) / 7 : x > 14 && x < 22 && Math.abs(y) < 5 ? null : flat(0),
);

/** The same block with one flat pocket, 14 x 12, 5 deep. */
export const flatBarPart = part([-30, -8, 6, 30], [-12, -6, 6, 12], (x, y) => flat(x > -8 && x < 6 && Math.abs(y) < 6 ? -5 : 0));

/** The same with the pocket 14.1 x 12: its walls off the simulation's cell centres (on one, a cell reads
 *  the wall's top where a tool beside the wall cuts it). */
export const steepPart = part([-30, -8, 6.1, 30], [-12, -6, 6, 12], (x, y) => flat(x > -8 && x < 6.1 && Math.abs(y) < 6 ? -5 : 0));

/** As a binary STL (a Buffer). */
export function stl(p) {
  const T = p.triangles();
  const buf = Buffer.alloc(84 + 50 * T.length);
  buf.write("marcam test: open pockets", 0, "ascii");
  buf.writeUInt32LE(T.length, 80);
  let o = 84;
  for (const t of T) {
    o += 12; // (normals: worked out on reading)
    for (const q of t) for (const v of q) (buf.writeFloatLE(v, o), (o += 4));
    o += 2;
  }
  return buf;
}
