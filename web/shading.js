// A part's shading in the 3D view, without three.js (the engine's worker works it out off the
// main thread; tested in Node: web/tests/shading.test.mjs).

/**
 * Corner normals for a triangle soup (flattened xyz, three corners a triangle) that shade a
 * smooth surface smoothly and keep its edges sharp: each corner gets the angle-weighted mean
 * of the normals of the triangles round the same point that turn less than `creaseDeg` from
 * its own; past that (a real edge, or a triangle wound the other way) they stay apart.
 *
 * (Mar's impeller: the part was drawn flat, one normal a triangle. The long thin triangles an
 * OpenSCAD trim leaves on a curved blade, and the crumpled ones of the display thinning, each
 * turn a little from the next: thin light and dark stripes fanned across the blades.)
 * Worked in float64; a triangle of no area adds nothing and gets its neighbours' normal.
 */
export function creasedNormals(tris, creaseDeg = 30) {
  const nt = Math.floor(tris.length / 9);
  const cos = Math.cos((creaseDeg * Math.PI) / 180);
  // the triangles' unit normals (0 for one of no area), and each corner's angle
  const fn = new Float64Array(nt * 3), ang = new Float64Array(nt * 3);
  for (let t = 0; t < nt; t++) {
    const o = 9 * t;
    const ax = tris[o], ay = tris[o + 1], az = tris[o + 2];
    const ux = tris[o + 3] - ax, uy = tris[o + 4] - ay, uz = tris[o + 5] - az;
    const vx = tris[o + 6] - ax, vy = tris[o + 7] - ay, vz = tris[o + 8] - az;
    const wx = tris[o + 6] - tris[o + 3], wy = tris[o + 7] - tris[o + 4], wz = tris[o + 8] - tris[o + 5];
    const nx = uy * vz - uz * vy, ny = uz * vx - ux * vz, nz = ux * vy - uy * vx;
    const l = Math.hypot(nx, ny, nz);
    if (l > 0) {
      fn[3 * t] = nx / l;
      fn[3 * t + 1] = ny / l;
      fn[3 * t + 2] = nz / l;
    }
    const lu = Math.hypot(ux, uy, uz), lv = Math.hypot(vx, vy, vz), lw = Math.hypot(wx, wy, wz);
    const at = (d, p, q) => (p > 0 && q > 0 ? Math.acos(Math.max(-1, Math.min(1, d / (p * q)))) : 0);
    ang[3 * t] = at(ux * vx + uy * vy + uz * vz, lu, lv);
    ang[3 * t + 1] = at(-ux * wx - uy * wy - uz * wz, lu, lw);
    ang[3 * t + 2] = Math.max(0, Math.PI - ang[3 * t] - ang[3 * t + 1]);
  }
  // the corners at one point, by their exact coordinates (one mesh's vertices repeat bit for
  // bit): an open-addressed table of the float32 bits, the corners of a point chained
  const nc = nt * 3;
  const f32 = tris instanceof Float32Array ? tris : Float32Array.from(tris);
  const bits = new Uint32Array(f32.buffer, f32.byteOffset, nc * 3);
  let size = 1;
  while (size < nc * 2) size <<= 1;
  const slot = new Int32Array(size).fill(-1), next = new Int32Array(nc).fill(-1), head = new Int32Array(nc);
  for (let c = 0; c < nc; c++) {
    const x = bits[3 * c], y = bits[3 * c + 1], z = bits[3 * c + 2];
    let h = (Math.imul(x, 0x9e3779b1) ^ Math.imul(y, 0x85ebca77) ^ Math.imul(z, 0xc2b2ae3d)) >>> 0;
    for (;;) {
      h &= size - 1;
      const s = slot[h];
      if (s < 0) {
        slot[h] = c;
        head[c] = c;
        break;
      }
      if (bits[3 * s] === x && bits[3 * s + 1] === y && bits[3 * s + 2] === z) {
        head[c] = s;
        next[c] = next[s];
        next[s] = c;
        break;
      }
      h++;
    }
  }
  const out = new Float32Array(nc * 3);
  for (let c = 0; c < nc; c++) {
    const t = (c / 3) | 0;
    const ox = fn[3 * t], oy = fn[3 * t + 1], oz = fn[3 * t + 2];
    const own = ox !== 0 || oy !== 0 || oz !== 0;
    let sx = 0, sy = 0, sz = 0;
    for (let d = head[c]; d >= 0; d = next[d]) {
      const u = (d / 3) | 0;
      const px = fn[3 * u], py = fn[3 * u + 1], pz = fn[3 * u + 2];
      if (own && ox * px + oy * py + oz * pz < cos) continue;
      sx += ang[d] * px;
      sy += ang[d] * py;
      sz += ang[d] * pz;
    }
    let l = Math.hypot(sx, sy, sz);
    if (!(l > 0)) [sx, sy, sz, l] = [ox, oy, oz, 1];
    out[3 * c] = sx / l;
    out[3 * c + 1] = sy / l;
    out[3 * c + 2] = sz / l;
  }
  return out;
}
