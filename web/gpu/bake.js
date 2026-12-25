// (EVALUATION, branch eval/matleft-surface-bake: not merged) Material left and the scallop height measured once
// per toolpath change and drawn as colour ON THE STOCK'S OWN MESH (gpu/exactmesh.js) while the view moves; the
// view at rest stays the exact picture, a ray a pixel (exact.js), never this.
//
// The shape drawn is the stock's, never the part's: what the tools cut into the part by intent (a knurl's
// grooves, an engraving), stock left standing, a step, are all there, as in the exact picture. (The first
// version drew the colours on the part's surface: a knurled knob came out a smooth cone.)
//
// Material left: each vertex of the stock's mesh has its distance to the part measured, as the cast measures
// it at a pixel's hit point (CAST's EX_BAKE_POINT variant: a point a texel of a sheet of 1024 x 512).
//
// The scallop: sites on the part's surface (its triangles cut up to FINISH_H mm, gathered by cell), at each
// surface_finish.rs's four lines of rays (window 1 mm, step 0.02 mm) cast by the exact view's own program (its
// EX_BAKE variant: the ray read from two textures), their material left read back and walked as
// surface_finish.rs's `prominence` does (ported here). Each vertex of the stock's mesh then takes the sites'
// values round it, weighted by how near they are (never one site's value over a whole cell), those of faces
// turned another way left out (the other side of a thin blade). Fourth version: the sites of the finest spacing
// are measured in two parts, one in each cell of FINISH_FIRST mm first, and the mesh is coloured from those (blended
// over their own, wider spacing) while the rest are measured, then again from all of them. Before the first part
// is whole the view moving is main's (rays).
//
// A sample is a point of the part's surface (its triangles cut up to about `h` mm) and one ray: from
// START mm above it, along its face's normal, into the stock (the bar less the tools' swept volumes), as
// crates/marcam-core/src/surface_finish.rs casts its sites' rays. The rays are cast by the exact view's
// own program (CAST in exact.js, its EX_BAKE variant: the ray read from two textures, origin and
// direction, instead of worked out from a pixel), in 128 x 128 tiles of a sheet of 1024 x 512 rays, each
// ray a bounded amount of work a draw and resumed until it is done, one batch on the GPU at a time (the
// exact stock's own fence). Coarse first, then finer; then finer again in the triangles whose corners
// disagree. The scallop: each site's four lines of rays (window 1 mm, step 0.02 mm), their material left
// read back and walked as surface_finish.rs's `prominence` does (ported here).
//
// Made for one ExactStock (one toolpath version: a replan makes a new stock, and a new bake with it).

import { CAST, castTarget, FINISH_UNCUT, FINISH_WINDOW } from "./exact.js";
import { overcut } from "../colors.js";

/** How far above the part a sample's ray starts (mm): surface_finish.rs's START. Stock there already is
 *  stock that stands away from the part. */
export const START = 0.5;
/** How far a ray goes (mm, from its start): START to the part and as deep again under it and more. */
export const REACH = 1.5;
/** The sheet of rays (texels) and a tile of it. */
const SW = 1024, SH = 512, TILE = 128;
/** The scallop's sites' spacing (mm): 404 rays a site. One level, the finest: a coarser one shown meanwhile was a
 *  patchwork of blocks (one site's scallop over 0.8 mm of a surface whose scallop changes every 0.2). */
export const FINISH_H = 0.2;
/** A vertex of the stock's mesh takes the sites within this many spacings of it (along the part's surface). */
const BLEND = 1.5;
/** ... and within this far above or under the site's face (mm): the rays' own reach, START and half as deep. */
const BLEND_OFF = 0.75;
/** Where sites cut and uncut are both round a vertex of the stock's mesh: the vertex is uncut when it stands more
 *  than `over` mm from the part itself and `share` of the measured sites' weight round it is uncut; else it is
 *  cut. `lift`: stock standing at such a border is coloured by its height where that is more than the cut sites'
 *  scallop. (`__marcam.surfaceBake = { border }`, for the tests: another such, or "v2", the second version's: by
 *  the greater weight alone, an uncut vertex's scallop 0.) */
const BORDER = { share: 0.5, over: FINISH_UNCUT, lift: false };
/** Stock this far from the part or more (mm) is uncut to the Surface finish (the old bake's and the legend's). */
const FAR = 0.45;
/** The rays' spacing along a site's line (mm): surface_finish.rs's default step. */
export const FINISH_STEP = 0.02;
/** A fall or rise under this is noise; a flat run this long ends a hill (surface_finish.rs). */
const HILL_TOL = 0.0002, FLAT_RUN = 5;
/** The most samples a level may have: a coarser spacing is taken past it. */
const MOST_SAMPLES = 4e6;
/** The scallop's first level (fourth version; off since Mar's word on it, 2026-12-25: "id rather see nothing but
 *  have an indication that something was generating in the background"): one site in each cell of this many mm is
 *  measured first, and the mesh coloured from those (blended over BLEND of THIS spacing), before the rest are
 *  measured: about two fifths of the rays with 0.3 (0.4: three tenths). They are sites of the finest level itself,
 *  measured once. 0: none, nothing drawn before all are measured. docs/gpu.md, "Fourth version". */
export const FINISH_FIRST = 0;
/** ... as the page's address has it (`?bakefirst=0.3`, `?bakefirst=0.4`), for comparing it without the console. */
const firstAsked = () => {
  const q = globalThis.location?.search?.match(/[?&]bakefirst=([\d.]+)/)?.[1];
  return q == null ? null : Number(q);
};
/** Whether the mesh is drawn in the bake's colours before it is the finest there will be (its first grids, each
 *  measured as it comes: the third and fourth versions' way). Off: nothing of the bake is drawn until the mesh has
 *  its last grid and all of it is measured. `?bakeearly=1` in the address, or `__marcam.surfaceBake = { early: true }`. */
const early = () => opts()?.early ?? /[?&]bakeearly=1\b/.test(globalThis.location?.search || "");
/** A batch on the GPU: about this long (ms); and while the view rests with its picture whole (nothing else
 *  wants the GPU, and a frame is only the page's own). */
const BATCH_MS = 30, BATCH_CALM_MS = 100;
/** A ray's work in a tile's draw, cast and resumed (exWorkMax). The cast's is short (fourth version; it was 4000):
 *  a tile's draw takes as long as its longest rays, the rays done within it waiting on them, and a resumed draw
 *  is of the rays still stopped only. Measured on the knob's 16 M rays: the GPU's time 23 s with 4000, 18 s
 *  with 500 (29 s with 32000). */
const CAST_WORK = 500, RESUME_WORK = 4000;
/** The page's own work a tick (ms); and while the view rests with its picture whole. */
const SLICE_MS = 6, SLICE_CALM_MS = 20;

/** A bake that makes nothing for this long while it is wanted (ms: no batch put on the GPU, no sheet read, no task
 *  done, the stock's mesh not grown either) has failed: its ring goes, the view is main's (the exact picture). */
const STALL_MS = 60000;

const opts = () => globalThis.__marcam?.surfaceBake;
/** Whether the bake is on (this branch: on unless `__marcam.surfaceBake === false`). */
export const bakeOn = () => opts() !== false;

/** A cast sample's point's w: [kind, d]. Kind 0: nothing (no stock within reach), 1: stock, its distance to
 *  the part d mm, 2: stock at the ray's start (it stands START or more over the part), 3: overcut, 4: not
 *  measured (past the part's ends), 5: a ray still stopped. */
export function decodeW(w) {
  if (!(w > 0.5)) return [0, 0];
  if (w > 2.75) return [5, 0];
  const base = w < 1.125 ? 1 : w < 1.3125 ? 1.25 : w < 1.5 ? 1.375 : 2;
  const d = (w - base) * 512;
  if (d >= 14.5) return [4, d];
  if (d >= 14.125) return [3, 0];
  return [base === 2 ? 2 : 1, d];
}

/** The part's normal the cast packed above the operation (exPackN), or null (code 0). */
export function decodeN(nw) {
  const code = Math.floor(nw / 16384);
  if (code <= 0) return null;
  const ex = (Math.floor(code / 32) / 31) * 2 - 1, ey = ((code % 32) / 31) * 2 - 1;
  let x = ex, y = ey;
  const z = 1 - Math.abs(ex) - Math.abs(ey);
  if (z < 0) {
    x = (1 - Math.abs(ey)) * (ex >= 0 ? 1 : -1);
    y = (1 - Math.abs(ex)) * (ey >= 0 ? 1 : -1);
  }
  const l = Math.hypot(x, y, z) || 1;
  return [x / l, y / l, z / l];
}

/** surface_finish.rs's hill_walk: from `start` outward by `step`. */
function hillWalk(line, start, step) {
  const v0 = line[start];
  let i = start, top = v0, low = v0, downFirst = false, n = 0, first = true, down = false, at = v0, flat = 0;
  for (;;) {
    const j = i + step;
    if (j < 0 || j >= line.length) break;
    const v = line[j];
    i = j;
    n++;
    if (first && Math.abs(v - v0) > HILL_TOL) {
      first = false;
      downFirst = v < v0;
    }
    if (!down) {
      if (v > at + HILL_TOL) {
        if (flat >= FLAT_RUN) break;
        at = v;
        flat = 0;
      } else if (v >= at - HILL_TOL) flat++;
      else flat = 0;
      top = Math.max(top, v);
      low = v;
      down = v < top - HILL_TOL;
    } else if (v > low + HILL_TOL) break;
    else low = Math.min(low, v);
  }
  return { top, low, downFirst, n };
}

/** surface_finish.rs's prominence: [the scallop along one line, the valley under the site]. */
export function prominence(line, centre, hasCentre, edgeBefore, edgeAfter) {
  const n = line.length;
  if (n === 0) return [0, Infinity];
  const c = Math.min(centre, n);
  let before = Infinity, after = Infinity;
  for (let i = 0; i < c; i++) before = Math.min(before, line[i]);
  for (let i = c; i < n; i++) after = Math.min(after, line[i]);
  const base = hasCentre ? Math.max(Math.min(before, line[Math.min(c, n - 1)]), after) : c === 0 ? after : c === n ? before : Math.max(before, after);
  const right = c < n ? [line[c], hillWalk(line, c, 1)] : null;
  const lf = hasCentre ? c : c - 1;
  const left = lf >= 0 && lf < n ? [line[lf], hillWalk(line, lf, -1)] : null;
  const side = ([v0, w]) => Math.max(0, w.top - Math.max(v0, w.low));
  const valley = [left, right].every((s) => !s || !s[1].downFirst);
  const lw = !!left && left[1].n > 0 && !edgeBefore, rw = !!right && right[1].n > 0 && !edgeAfter;
  let h = 0;
  if (left && right) {
    if (valley) h = lw && !rw ? side(left) : !lw && rw ? side(right) : Math.min(side(left), side(right));
    else h = Math.max(0, Math.max(left[1].top, right[1].top) - Math.max(left[1].low, right[1].low));
  } else if (left || right) {
    const x = left || right;
    h = Math.max(0, x[1].top - x[1].low);
  }
  return [h, base];
}

/** The part's triangles (`tris`: 12 floats each, three corners of four; `pick`: only these) cut up into
 *  samples about `h` mm apart: a generator (it yields now and then, the page's own work in slices) that
 *  returns { pos, fn (each sample's face normal, outward: times `sign`), index, n, area }. A triangle
 *  is cut in rows along its longest edge, each row's points `h` apart at most, so a sliver takes no more
 *  samples than its length. Triangles are wound outward (flipped where sign is -1). */
export function* subdivide(tris, sign, h, pick = null) {
  const T = pick ? pick.length : Math.floor(tris.length / 12);
  // (two passes: counted, then filled)
  let nv = 0, nt = 0, area = 0;
  const plan = new Int32Array(T * 2); // rows, corner to start at (-1: skipped)
  const P = [0, 0, 0, 0, 0, 0, 0, 0, 0];
  const load = (ti) => {
    const o = 12 * ti;
    for (let c = 0; c < 3; c++) for (let k = 0; k < 3; k++) P[3 * c + k] = tris[o + 4 * c + k];
  };
  const len = (a, b) => Math.hypot(P[3 * b] - P[3 * a], P[3 * b + 1] - P[3 * a + 1], P[3 * b + 2] - P[3 * a + 2]);
  for (let i = 0; i < T; i++) {
    load(pick ? pick[i] : i);
    const l = [len(0, 1), len(1, 2), len(2, 0)];
    const a0 = l[0] >= l[1] && l[0] >= l[2] ? 0 : l[1] >= l[2] ? 1 : 2;
    const ux = P[3] - P[0], uy = P[4] - P[1], uz = P[5] - P[2], vx = P[6] - P[0], vy = P[7] - P[1], vz = P[8] - P[2];
    const ar = 0.5 * Math.hypot(uy * vz - uz * vy, uz * vx - ux * vz, ux * vy - uy * vx);
    if (!(ar > 1e-12) || !(l[a0] > 1e-9)) {
      plan[2 * i + 1] = -1;
      continue;
    }
    area += ar;
    const m = Math.max(1, Math.ceil((2 * ar) / l[a0] / h));
    plan[2 * i] = m;
    plan[2 * i + 1] = a0;
    let prev = -1;
    for (let j = 0; j <= m; j++) {
      const nj = j === m ? 0 : Math.max(1, Math.ceil((l[a0] * (1 - j / m)) / h));
      nv += nj + 1;
      if (prev >= 0) nt += prev + nj;
      prev = nj;
    }
    if ((i & 4095) === 4095) yield;
  }
  const pos = new Float32Array(nv * 3), fn = new Float32Array(nv * 3), index = new Uint32Array(nt * 3);
  let v = 0, t = 0;
  for (let i = 0; i < T; i++) {
    const a0 = plan[2 * i + 1], m = plan[2 * i];
    if (a0 < 0) continue;
    load(pick ? pick[i] : i);
    const A = 3 * a0, B = 3 * ((a0 + 1) % 3), C = 3 * ((a0 + 2) % 3);
    const base = Math.hypot(P[B] - P[A], P[B + 1] - P[A + 1], P[B + 2] - P[A + 2]);
    const ux = P[B] - P[A], uy = P[B + 1] - P[A + 1], uz = P[B + 2] - P[A + 2], vx = P[C] - P[A], vy = P[C + 1] - P[A + 1], vz = P[C + 2] - P[A + 2];
    let nx = uy * vz - uz * vy, ny = uz * vx - ux * vz, nz = ux * vy - uy * vx;
    const nl = sign / Math.hypot(nx, ny, nz);
    nx *= nl;
    ny *= nl;
    nz *= nl;
    let rowAt = -1, rowN = -1;
    for (let j = 0; j <= m; j++) {
      const s = j / m;
      const nj = j === m ? 0 : Math.max(1, Math.ceil((base * (1 - s)) / h));
      const at = v;
      for (let q = 0; q <= nj; q++) {
        const f = nj ? q / nj : 0;
        // (the row's ends on the two short edges, a point a share of the way between them)
        for (let k = 0; k < 3; k++) {
          const p0 = P[A + k] + s * (P[C + k] - P[A + k]), p1 = P[B + k] + s * (P[C + k] - P[B + k]);
          pos[3 * v + k] = p0 + f * (p1 - p0);
        }
        fn[3 * v] = nx;
        fn[3 * v + 1] = ny;
        fn[3 * v + 2] = nz;
        v++;
      }
      if (rowAt >= 0) {
        // (the two rows stitched: whichever's next point is nearer along the row)
        let a = 0, b = 0;
        const na = rowN, nb = nj;
        while (a < na || b < nb) {
          let i0, i1, i2;
          if (b >= nb || (a < na && (a + 1) * nb <= (b + 1) * na)) {
            i0 = rowAt + a;
            i1 = rowAt + a + 1;
            i2 = at + b;
            a++;
          } else {
            i0 = rowAt + a;
            i1 = at + b + 1;
            i2 = at + b;
            b++;
          }
          index[t++] = i0;
          index[t++] = sign < 0 ? i2 : i1;
          index[t++] = sign < 0 ? i1 : i2;
        }
      }
      rowAt = at;
      rowN = nj;
    }
    if ((i & 1023) === 1023) yield;
  }
  return { pos, fn, index: t === index.length ? index : index.slice(0, t), n: v, area };
}

/** The samples (`sub`, subdivide's) gathered into sites: those in one cell of `cell` mm whose faces' normals
 *  are within about 25 degrees of each other share one site (the first of them met: its point, its normal),
 *  so a part made of triangles far smaller than the spacing asked for takes no more rays than its area
 *  does (Mar's impeller: 355,710 triangles, 0.002 mm2 each). A generator, as subdivide; returns { n, pos,
 *  fn, map } (map: each sample's site). */
export function* cluster(sub, cell) {
  const { pos, fn, n } = sub;
  const map = new Uint32Array(n), table = new Map(), next = [], sp = [], sn = [], inv = 1 / cell;
  let m = 0;
  for (let v = 0; v < n; v++) {
    const x = pos[3 * v], y = pos[3 * v + 1], z = pos[3 * v + 2], nx = fn[3 * v], ny = fn[3 * v + 1], nz = fn[3 * v + 2];
    const ix = Math.floor(x * inv), iy = Math.floor(y * inv), iz = Math.floor(z * inv);
    const key = Math.imul(ix, 73856093) ^ Math.imul(iy, 19349663) ^ Math.imul(iz, 83492791);
    const first = table.get(key) ?? -1;
    let found = -1;
    for (let q = first; q >= 0; q = next[q]) {
      if (sn[3 * q] * nx + sn[3 * q + 1] * ny + sn[3 * q + 2] * nz < 0.9) continue;
      if (Math.floor(sp[3 * q] * inv) !== ix || Math.floor(sp[3 * q + 1] * inv) !== iy || Math.floor(sp[3 * q + 2] * inv) !== iz) continue;
      found = q;
      break;
    }
    if (found < 0) {
      found = m++;
      sp.push(x, y, z);
      sn.push(nx, ny, nz);
      next.push(first);
      table.set(key, found);
    }
    map[v] = found;
    if ((v & 16383) === 16383) yield;
  }
  return { n: m, pos: Float32Array.from(sp), fn: Float32Array.from(sn), map };
}

/** The sites (`n` of them: points and normals, three floats each) put in the order they are measured in: first one
 *  of each cell of `cell` mm (the first met there whose normal is within about 25 degrees: as `cluster` gathers
 *  samples), then the rest. Returns { order, first }: the sites' old indices in the new order, and how many are
 *  the first level's. */
export function firstOf(pos, fn, n, cell) {
  const inv = 1 / cell, table = new Map(), next = new Int32Array(n).fill(-1), reps = [], rest = [];
  for (let q = 0; q < n; q++) {
    const ix = Math.floor(pos[3 * q] * inv), iy = Math.floor(pos[3 * q + 1] * inv), iz = Math.floor(pos[3 * q + 2] * inv);
    const key = Math.imul(ix, 73856093) ^ Math.imul(iy, 19349663) ^ Math.imul(iz, 83492791);
    const head = table.get(key) ?? -1;
    let found = false;
    for (let r = head; r >= 0 && !found; r = next[r]) {
      if (fn[3 * r] * fn[3 * q] + fn[3 * r + 1] * fn[3 * q + 1] + fn[3 * r + 2] * fn[3 * q + 2] < 0.9) continue;
      found = Math.floor(pos[3 * r] * inv) === ix && Math.floor(pos[3 * r + 1] * inv) === iy && Math.floor(pos[3 * r + 2] * inv) === iz;
    }
    if (found) rest.push(q);
    else {
      next[q] = head;
      table.set(key, q);
      reps.push(q);
    }
  }
  return { order: Uint32Array.from([...reps, ...rest]), first: reps.length };
}

/** The rays of a sheet cast to their ends on the GPU: see the top of this file. */
class RayBaker {
  constructor(THREE, ex) {
    this.THREE = THREE;
    this.ex = ex;
    const tex = (a) => {
      const t = new THREE.DataTexture(a, SW, SH, THREE.RGBAFormat, THREE.FloatType);
      t.minFilter = t.magFilter = THREE.NearestFilter;
      t.generateMipmaps = false;
      return t;
    };
    this.org = new Float32Array(SW * SH * 4);
    this.dir = new Float32Array(SW * SH * 4);
    this.orgTex = tex(this.org);
    this.dirTex = tex(this.dir);
    this.uniforms = { ...ex.uniforms, exBakeOrg: { value: this.orgTex }, exBakeDir: { value: this.dirTex }, exBakeReach: { value: REACH }, exBakeLate: { value: 1 } };
    this.mat = new THREE.ShaderMaterial({
      glslVersion: THREE.GLSL3,
      uniforms: this.uniforms,
      defines: { EX_HOLES: 1, EX_BAKE: 1 },
      depthTest: true,
      depthFunc: THREE.EqualDepth,
      depthWrite: false,
      vertexShader: "void main() { gl_Position = vec4(position.xy, 1.0, 1.0); }",
      // (a ray done: its distance from its start, its operation; one stopped: its march's state, as the cast keeps it)
      fragmentShader: `${CAST}
layout(location = 0) out highp vec4 bkOut;
void main() {
  exactCast();
  bkOut = exStopped ? exStateC : vec4(exT, exOp, 0.0, 1.0);
  exPosOut = exPosV;
  exNrmOut = exNrmV;
}`,
    });
    const quad = (m) => {
      const q = new THREE.Mesh(new THREE.PlaneGeometry(2, 2), m);
      q.frustumCulled = false;
      const sc = new THREE.Scene();
      sc.add(q);
      return sc;
    };
    this.scene = quad(this.mat);
    // (a point's distance to the part, with its sign, and no ray: the stock's mesh's vertices)
    this.matPoint = new THREE.ShaderMaterial({
      glslVersion: THREE.GLSL3,
      uniforms: this.uniforms,
      defines: { EX_BAKE: 1, EX_BAKE_POINT: 1 },
      depthTest: false,
      depthWrite: false,
      vertexShader: "void main() { gl_Position = vec4(position.xy, 1.0, 1.0); }",
      fragmentShader: `${CAST}
layout(location = 0) out highp vec4 bkOut;
void main() {
  exactCast();
  bkOut = vec4(exT, 0.0, 0.0, 1.0);
  exPosOut = exPosV;
  exNrmOut = exNrmV;
}`,
    });
    this.pointScene = quad(this.matPoint);
    this.cam = new THREE.Camera();
    this.rt = castTarget(THREE, SW, SH);
    this.src = castTarget(THREE, SW, SH);
    // (how many rays of each tile are still stopped: a pixel a tile, read back)
    this.countMat = new THREE.ShaderMaterial({
      glslVersion: THREE.GLSL3,
      uniforms: { tP: { value: null }, uT: { value: TILE } },
      depthTest: false,
      depthWrite: false,
      vertexShader: "void main() { gl_Position = vec4(position.xy, 0.0, 1.0); }",
      fragmentShader: `uniform highp sampler2D tP;
uniform int uT;
layout(location = 0) out highp vec4 cOut;
void main() {
  ivec2 tile = ivec2(gl_FragCoord.xy) * uT;
  float c = 0.0;
  for (int j = 0; j < uT; j++)
    for (int i = 0; i < uT; i++)
      if (texelFetch(tP, tile + ivec2(i, j), 0).w > 2.75) c += 1.0;
  cOut = vec4(c);
}`,
    });
    this.countScene = quad(this.countMat);
    this.countRt = new THREE.WebGLRenderTarget(SW / TILE, SH / TILE, { type: THREE.FloatType, depthBuffer: false });
    this.countRt.texture.minFilter = this.countRt.texture.magFilter = THREE.NearestFilter;
    this.countBuf = new Float32Array((SW / TILE) * (SH / TILE) * 4);
    this.tiles = 4; // a cast batch's
    this.rate = 0; // a resumed ray's pass, ms
    this.work = 1; // the rays' work scaled (1/16 to 1)
    this.stats = { draws: 0, batches: 0, longestMs: 0, rounds: 0 };
  }

  /** Its program built ahead (not waited for by the page): resolves when it may be drawn. */
  compile(renderer) {
    const prev = renderer.getRenderTarget();
    renderer.setRenderTarget(this.rt);
    const p = Promise.all([renderer.compileAsync(this.scene, this.cam), renderer.compileAsync(this.pointScene, this.cam)]);
    renderer.setRenderTarget(prev);
    return p;
  }

  /** `n` rays put in the sheet (their origins and directions already in `org` and `dir`, four floats each). */
  start(n, point = false) {
    this.n = n;
    this.point = point;
    this.org.fill(0, 4 * n);
    this.orgTex.needsUpdate = true;
    this.dirTex.needsUpdate = true;
    this.rows = Math.ceil(Math.ceil(n / SW) / TILE);
    this.cursor = 0;
    this.phase = "cast";
    this.kind = null;
  }

  /** A batch put on the GPU (`ms`: how long the last one of this sheet took, null: not known). True: the
   *  sheet is done, nothing put on. */
  tick(renderer, ms, aim = BATCH_MS) {
    const { ex, rt, src } = this, u = ex.uniforms, cols = SW / TILE;
    if (ms != null) {
      this.stats.longestMs = Math.max(this.stats.longestMs, ms);
      // (a batch far over is cut down by as much at once, not halved a batch at a time: each such is a frame held)
      const adapt = (n, most) => (ms > 1.5 * aim ? Math.max(1, Math.min(n >> 1, Math.floor((n * aim) / ms))) : ms < 0.7 * aim ? Math.min(most, n * 2) : n);
      if (this.kind === "cast") {
        if (ms > 4 * aim && this.tiles === 1) this.work = Math.max(1 / 16, this.work / 2);
        this.tiles = adapt(this.tiles, 32);
      } else if (this.kind === "resume" && this.sent > 0) {
        // (what a stopped ray's resumed draw costs, as it has gone lately: ms a ray a pass)
        const r = ms / this.sent;
        this.rate = this.rate ? 0.5 * (this.rate + r) : r;
      }
    }
    const pr = renderer.getRenderTarget(), auto = renderer.autoClear;
    const cc = renderer.getClearColor(this.cc || (this.cc = new this.THREE.Color())), ca = renderer.getClearAlpha();
    const was = [u.exReuse.value, u.exGridOn.value, u.exIdentity.value, u.exCut.value, u.exWorkMax.value, u.exResume.value, u.exResumeState.value, u.exResumeNrm.value, u.exResumePos.value];
    const back = () => {
      [u.exReuse.value, u.exGridOn.value, u.exIdentity.value, u.exCut.value, u.exWorkMax.value, u.exResume.value, u.exResumeState.value, u.exResumeNrm.value, u.exResumePos.value] = was;
      rt.scissorTest = false;
      renderer.autoClear = auto;
      renderer.setRenderTarget(pr);
      renderer.setClearColor(cc, ca);
    };
    renderer.autoClear = false;
    u.exReuse.value = 0;
    u.exGridOn.value = ex.grid && !globalThis.__marcam?.exactNoGrid && opts()?.grid !== false ? 1 : 0;
    u.exIdentity.value = 0;
    u.exCut.value = this.cut;
    // (`__marcam.surfaceBake = { lateColour: false }`, for the tests: every ray's operation looked for, as before)
    this.uniforms.exBakeLate.value = opts()?.lateColour === false ? 0 : 1;
    const tile = (k) => [(k % cols) * TILE, Math.floor(k / cols) * TILE, TILE, TILE];
    const draw = (list) => {
      rt.scissorTest = true;
      for (const k of list) {
        rt.scissor.set(...tile(k));
        renderer.setRenderTarget(rt);
        renderer.render(this.point ? this.pointScene : this.scene, this.cam);
        this.stats.draws++;
      }
      rt.scissorTest = false;
    };
    const total = cols * this.rows;
    if (this.phase === "cast") {
      if (this.cursor === 0) {
        rt.scissorTest = false;
        renderer.setRenderTarget(rt);
        renderer.setClearColor(0x000000, 0);
        renderer.clear(true, true, false);
      }
      u.exResume.value = 0;
      u.exWorkMax.value = Math.max(1, Math.round((opts()?.castWork ?? CAST_WORK) * this.work));
      const list = [];
      for (let i = 0; i < this.tiles && this.cursor < total; i++) list.push(this.cursor++);
      draw(list);
      if (this.cursor >= total) this.phase = "resume";
      this.kind = "cast";
      this.stats.batches++;
      back();
      return false;
    }
    // the rays stopped, resumed: copied, the done marked, the tiles that have any found and drawn on
    this.copyMark(renderer);
    this.countMat.uniforms.tP.value = src.texture[1];
    renderer.setRenderTarget(this.countRt);
    renderer.render(this.countScene, this.cam);
    renderer.readRenderTargetPixels(this.countRt, 0, 0, cols, SH / TILE, this.countBuf);
    const live = [];
    let left = 0;
    for (let k = 0; k < total; k++) {
      if (this.countBuf[4 * k] > 0) live.push(k);
      left += this.countBuf[4 * k];
    }
    this.live = left;
    if (!live.length) {
      back();
      return true;
    }
    this.stats.rounds++;
    u.exResume.value = 1;
    u.exWorkMax.value = Math.max(1, Math.round((opts()?.resumeWork ?? RESUME_WORK) * this.work));
    u.exResumeState.value = src.texture[0];
    u.exResumeNrm.value = src.texture[2];
    u.exResumePos.value = src.texture[1];
    // (as many of the stopped rays as the batch's time allows at what one has cost lately: on from the tile where
    // the last batch ended; all of them: as many passes over them as fit, the done marked between. Fourth version:
    // a pass a frame it left the GPU idle most of each frame while a sheet's last rays were resumed, 140 rounds a
    // sheet on the impeller. Not yet known what one costs: four tiles, once)
    const from = live.findIndex((k) => k > (this.lastTile ?? -1));
    const order = from > 0 ? [...live.slice(from), ...live.slice(0, from)] : live;
    const most = this.rate ? aim / this.rate : 0;
    let todo = order, passes = 1, rays = left;
    if (!this.rate) todo = order.slice(0, 4);
    else if (left > most) {
      todo = [];
      rays = 0;
      for (const k of order) {
        if (todo.length && rays + this.countBuf[4 * k] > most) break;
        todo.push(k);
        rays += this.countBuf[4 * k];
      }
    } else passes = Math.max(1, Math.min(64, Math.floor(most / left)));
    if (todo !== order) {
      rays = 0;
      for (const k of todo) rays += this.countBuf[4 * k];
    }
    this.lastTile = todo[todo.length - 1];
    this.sent = rays * passes;
    for (let p = 0; p < passes; p++) {
      if (p > 0) this.copyMark(renderer);
      draw(todo);
    }
    this.kind = "resume";
    this.stats.batches++;
    back();
    return false;
  }

  /** The sheet copied to `src` (a resumed ray reads its march there), the rays done marked nearer in the
   *  sheet's depth: the exact stock's own two passes. */
  copyMark(renderer) {
    const { ex, rt, src } = this;
    rt.scissorTest = false;
    src.scissorTest = false;
    const c = ex.resumeCopy.m.uniforms;
    [c.tC.value, c.tP.value, c.tN.value] = rt.texture;
    renderer.setRenderTarget(src);
    renderer.render(ex.resumeCopy.sc, this.cam);
    ex.resumeMark.m.uniforms.tP.value = src.texture[1];
    renderer.setRenderTarget(rt);
    renderer.render(ex.resumeMark.sc, this.cam);
  }

  /** The sheet's rays as cast: [t and operation, point and w, normal and its w], four floats a ray. */
  read(renderer) {
    const gl = renderer.getContext(), h = Math.ceil(this.n / SW);
    const pv = gl.getParameter(gl.READ_FRAMEBUFFER_BINDING);
    gl.bindFramebuffer(gl.READ_FRAMEBUFFER, renderer.properties.get(this.src).__webglFramebuffer);
    const out = [];
    for (let k = 0; k < 3; k++) {
      gl.readBuffer(gl.COLOR_ATTACHMENT0 + k);
      const px = new Float32Array(SW * h * 4);
      gl.readPixels(0, 0, SW, h, gl.RGBA, gl.FLOAT, px);
      out.push(px);
    }
    gl.readBuffer(gl.COLOR_ATTACHMENT0);
    gl.bindFramebuffer(gl.READ_FRAMEBUFFER, pv);
    return out;
  }

  dispose() {
    for (const x of [this.orgTex, this.dirTex, this.mat, this.matPoint, this.countMat, this.rt, this.src, this.countRt]) x.dispose();
    this.pointScene.children[0].geometry.dispose();
    this.scene.children[0].geometry.dispose();
    this.countScene.children[0].geometry.dispose();
  }
}

/** The bake of one exact stock: made a tick at a time (`step`), its values put on the stock's mesh's chunks
 *  (`xm`, gpu/exactmesh.js, set by whoever owns both) as vertex attributes. */
export class SurfaceBake {
  constructor(THREE, ex) {
    this.THREE = THREE;
    this.ex = ex;
    this.part = ex.part;
    this.xm = null;
    this.t0 = performance.now();
    this.log = [];
    this.finTodo = [{ kind: "finish", h: opts()?.finishH ?? FINISH_H }];
    this.cut = ex.uniforms.exCut.value;
    // (the scallop's sites, once measured: { id, h, n, pos, fn, F } and a table of them by cell)
    this.sites = null;
  }

  /** The stock's mesh's chunks, for the stock as this bake has it cut. */
  chunks() {
    const xm = this.xm;
    return xm && xm.cut === this.cut ? xm.group.children : [];
  }

  /** Whether the stock's mesh may be drawn in material left's colours, or with `finish` the scallop's: every
   *  chunk of it has its values (a chunk without would be drawn in the wrong colour), the scallop's from sites
   *  all measured. */
  ready(finish) {
    const ch = this.chunks();
    if (!ch.length || (finish && !this.sites)) return false;
    // (the mesh's last grid only: `early`)
    if (!early() && this.xm.done !== this.xm.run) return false;
    for (const c of ch) {
      const g = c.geometry;
      // (the scallop: coloured from the sites as they were told last or before, the first level's or all of them: each is
      // a whole colouring, and a chunk of the one beside a chunk of the other, while the mesh is coloured again, is
      // drawn. `finOf` 0 or none: never coloured)
      if (!g.attributes.aLeft || (finish && !(g.userData.finOf > 0))) return false;
    }
    return true;
  }

  /** The chunks still to be measured ("far": their vertices' distances to the part) or coloured ("paint": their
   *  vertices' scallop, from the sites). */
  pending(kind) {
    const out = [];
    for (const c of this.chunks()) {
      const g = c.geometry;
      if (!g.userData.baked) continue;
      if (kind === "far" ? !g.attributes.aLeft : !!this.sites && !!g.attributes.aLeft && g.userData.finOf !== this.sites.id) out.push(c);
    }
    return out;
  }

  /** Whether all that is wanted of it, of the mesh as it is now, is made. */
  get done() {
    return !this.task && !this.held && !this.extra && !this.pending("far").length && (!this.wantFinish || (!this.finTodo.length && !this.pending("paint").length));
  }

  /** ... and the mesh itself has its finest level (for the tests' timings). */
  get whole() {
    const xm = this.xm;
    return this.done && !!xm && xm.done === xm.run && (this.ready(!!this.wantFinish) || !!this.failed);
  }

  /** How much of what Material left's colours need is made, or with `finish` the scallop's, 0 to 1, for the view's
   *  progress ring: the stock's mesh's grids (a quarter, a quarter and a half of it: about what the three take), and
   *  for the finish the scallop's sites' rays as well (four fifths of the whole: they take longest). 1: all of it
   *  is there to draw, or it failed. */
  progress(finish) {
    const xm = this.xm;
    if (this.failed || (xm && xm.failed === xm.run)) return 1;
    const last = !!xm && xm.wanted === this.cut && xm.done === xm.run;
    if (finish ? this.whole && !!this.wantFinish : last && this.ready(false)) return 1;
    let mesh = 0;
    if (last) mesh = 1;
    else if (xm?.prog && xm.wanted === this.cut) mesh = [0, 0.25, 0.5][xm.prog.level] + [0.25, 0.25, 0.5][xm.prog.level] * Math.min(1, xm.prog.f);
    if (!finish) return Math.min(0.99, mesh);
    const t = this.task?.kind === "finish" && !this.task.custom ? this.task : this.held;
    const sites = !this.finTodo.length && !t ? 1 : t?.samples && t.per ? Math.min(1, (t.from || 0) / (t.samples * t.per)) : 0;
    return Math.min(0.99, 0.2 * mesh + 0.8 * sites);
  }

  /** The next thing to make: the mesh's vertices' distances first (Material left), then the scallop's sites, then
   *  the mesh's vertices' scallop from them. */
  nextTask() {
    if (this.extra) {
      const t = this.extra;
      this.extra = null;
      return t;
    }
    if (this.pending("far").length) return { kind: "far", h: this.xm.h };
    // (the mesh coloured from the sites there are before more are measured: `between`)
    if (this.wantFinish && this.pending("paint").length) return { kind: "paint", h: this.xm.h };
    if (this.held) {
      const t = this.held;
      this.held = null;
      return t;
    }
    if (this.wantFinish && this.finTodo.length) return this.finTodo.shift();
    return null;
  }

  /** A tick of it: some of the page's own work, or a batch put on the GPU when it is free. Whether there is
   *  more to do. `hooks.warm(mesh)`: a chunk's new buffers put on the GPU before it is next drawn; `hooks.kick()`. */
  step(renderer, now, finish, hooks = {}) {
    if (finish) this.wantFinish = true;
    if (this.failed) return false;
    // (the WebGL context lost: what is on the GPU is gone, the bake with it. Failed, not left waiting: its ring would
    // stand at its last percent for ever)
    if (renderer.getContext().isContextLost()) {
      this.failed = "the WebGL context was lost";
      return false;
    }
    // (`__marcam.surfaceBake = { failAt: "cast" | "timeout", failAfter: ms }`, for the tests: the bake made to fail
    // (thrown, as a GPU error is) or to stand still (nothing more made: the watch below fails it), `failAfter` after it began)
    const fa = opts()?.failAt;
    if (fa && performance.now() - this.t0 > (opts()?.failAfter ?? 2000)) {
      if (fa === "timeout") return true;
      this.failed = "made to fail (a test's)";
      return false;
    }
    try {
      return this.stepIn(renderer, now, hooks);
    } catch (e) {
      console.warn("surface bake:", e.message);
      this.failed = e.message;
      return false;
    }
  }

  /** Called each frame while the bake is wanted and not made, whether it is stepped or not: a bake that has made
   *  nothing for STALL_MS (`__marcam.surfaceBake = { stallMs }`) is failed, so that its ring goes and the view is
   *  main's, never a ring standing for ever. Not counted while it is not watched (the view off, a plan running), nor
   *  while the exact picture, which goes first, is being made. */
  watch(now) {
    if (this.failed) return;
    const xm = this.xm, t = this.task || this.held, bs = this.baker?.stats, ej = this.ex.job;
    // (the exact picture's job as well: the bake waits its turn while that is made, and on the mesh, which is begun
    // only once that is whole)
    const sig = [ej ? (ej.cursor ?? 0) + ":" + (ej.resume?.rounds ?? -1) + ":" + (ej.resume?.at ?? -1) : this.ex.complete ? "c" : "-",this.log.length, bs?.draws ?? 0, bs?.batches ?? 0, t?.from ?? -1, Math.round(t?.cpuMs ?? 0), t?.sheet ?? 0, xm?.done ?? 0, xm?.run ?? 0, xm?.prog?.level ?? -1, xm?.prog?.f ?? 0, xm?.group.children.length ?? 0, this.building ? 1 : 0].join();
    if (sig !== this.sig || now - (this.watchedAt ?? -1e9) > 1000) {
      this.sig = sig;
      this.sigAt = now;
    }
    this.watchedAt = now;
    const most = opts()?.stallMs ?? STALL_MS;
    if (now - this.sigAt > most) {
      this.failed = `timed out: nothing made for ${Math.round(most / 1000)} s`;
      console.warn("surface bake:", this.failed);
    }
  }

  stepIn(renderer, now, hooks) {
    const { ex } = this;
    if (!this.baker) {
      this.baker = new RayBaker(this.THREE, ex);
      this.baker.cut = this.cut;
      this.building = this.baker.compile(renderer).then(() => (this.building = null), (e) => (this.failed = String(e?.message || e)));
      return true;
    }
    if (this.building) return true;
    const t = (this.task ||= this.begin(this.nextTask()));
    if (!t) return false;
    const calm = !!hooks.calm?.() && opts()?.calm !== false;
    if (t.gen) {
      const until = performance.now() + (calm ? SLICE_CALM_MS : SLICE_MS);
      const c0 = performance.now();
      for (;;) {
        const r = t.gen.next();
        if (r.done) {
          t.gen = null;
          if (t.kind === "paint") this.finish(t, hooks);
          else this.sampled(t, r.value);
          break;
        }
        if (performance.now() > until) break;
      }
      t.cpuMs += performance.now() - c0;
      return true;
    }
    if (t.skip) {
      this.finish(t, hooks);
      return true;
    }
    const pf = (t.prof ||= { waits: 0, cast: 0, castMs: 0, resume: 0, resumeMs: 0 });
    if (!ex.gpuDone(renderer, now)) {
      pf.waits++;
      return true;
    }
    // (its time not known to the view's fence, not polled for 100 ms: the batch itself held the page's frame that
    // long, as a cast of a whole sheet's tiles did, 0.3 to 0.6 s each: counted from when it was put on)
    let ms = this.mine ? ex.bakeMs : null;
    if (this.mine && ms == null && this.sentAt != null) ms = Math.max(1, performance.now() - this.sentAt - 17);
    const b = this.baker;
    if (this.mine) {
      if (b.kind === "cast") pf.castMs += ms ?? 0;
      else pf.resumeMs += ms ?? 0;
      if (b.kind === "cast") pf.cast++;
      else pf.resume++;
    }
    this.mine = false;
    if (!t.sheet) {
      let n = t.point ? t.rays : Math.min(t.per * Math.floor((SW * SH) / t.per), t.rays - t.from);
      // (a sheet ends where the first level's sites do)
      if (t.first && t.from < t.first * t.per) n = Math.min(n, t.first * t.per - t.from);
      const c0 = performance.now();
      t.fill(b.org, b.dir, t.from, n);
      t.cpuMs += performance.now() - c0;
      b.start(n, !!t.point);
      t.sheet = n;
    }
    const done = b.tick(renderer, ms, calm ? BATCH_CALM_MS : BATCH_MS);
    if (done) {
      const c0 = performance.now();
      const res = b.read(renderer);
      t.readMs += performance.now() - c0;
      const c1 = performance.now();
      t.take(res, t.from, t.sheet);
      t.cpuMs += performance.now() - c1;
      t.from += t.sheet;
      t.sheet = 0;
      if (t.from >= t.rays) this.finish(t, hooks);
      else this.between(t, hooks);
      return true;
    }
    ex.fenced(renderer, now, "bake");
    this.mine = true;
    this.sentAt = performance.now();
    return true;
  }

  /** For the tests: these sites (points on the part and outward unit normals, three floats each) measured
   *  as the scallop's are, whatever is being made put off behind them: resolves to { F: (scallop mm,
   *  uncut, seen) a site, LH: (the least and most left over its lines), d and kind: its own ray's }. */
  measure(pos, fn) {
    return new Promise((resolve) => (this.extra = { kind: "finish", h: 0, custom: { pos, fn, n: pos.length / 3, index: new Uint32Array(0), area: 0 }, resolve }));
  }

  /** Between two sheets of the scallop's sites. The first level's sites all measured: told of (`tell`), for the mesh
   *  to be coloured from them. And the task set aside for whatever else waits, which the moving view is drawn from
   *  meanwhile: a finer mesh's vertices to measure, the mesh to colour (third version: these waited for the last
   *  site, two minutes on the impeller). */
  between(t, hooks) {
    if (t.kind !== "finish" || t.custom) return;
    if (t.first && !t.told && t.from >= t.first * t.per) {
      t.told = true;
      this.tell(t, t.first, t.firstH);
      this.log.push({ kind: "first", h: t.firstH, samples: t.first, verts: 0, rays: t.from, ms: Math.round(performance.now() - t.at), cpuMs: Math.round(t.cpuMs), readMs: Math.round(t.readMs), sinceStart: Math.round(performance.now() - this.t0) });
      hooks.kick?.();
    }
    if (this.extra || this.pending("far").length || this.pending("paint").length) {
      this.held = t;
      this.task = null;
    }
  }

  /** The scallop's sites as measured so far, the first `n` of the task's (all of them, or the first level's, `h` mm
   *  apart), by cell, a cell the blend's reach: a vertex looks in the 27 round it. */
  tell(t, n, h) {
    this.table({ pos: t.sitePos, fn: t.siteFn, F: t.F, LH: t.LH, d: t.d, kind: t.kind8, all: t.samples }, n, h, null);
  }

  /** `this.sites` made of `src`'s arrays: its first `n` sites, or those in `list`, `h` mm apart. */
  table(src, n, h, list) {
    const { pos } = src, inv = 1 / (BLEND * h), N = src.all;
    let size = 1024;
    while (size < 2 * n) size *= 2;
    const head = new Int32Array(size).fill(-1), next = new Int32Array(N), cell = new Int32Array(3 * N);
    for (let i = 0; i < n; i++) {
      const q = list ? list[i] : i;
      const cx = (cell[3 * q] = Math.floor(pos[3 * q] * inv)), cy = (cell[3 * q + 1] = Math.floor(pos[3 * q + 1] * inv)), cz = (cell[3 * q + 2] = Math.floor(pos[3 * q + 2] * inv));
      const k = (Math.imul(cx, 73856093) ^ Math.imul(cy, 19349663) ^ Math.imul(cz, 83492791)) & (size - 1);
      next[q] = head[k];
      head[k] = q;
    }
    this.sites = { ...src, id: (this.sites?.id || 0) + 1, h, n, head, next, cell };
  }

  /** For the tests, once all the sites are measured: the mesh coloured again from one site in each cell of `cell` mm
   *  alone, as a first level of that spacing is (0: from all of them, as it is at the end). */
  again(cell) {
    const S = this.sites;
    if (!S || this.task || this.held) return false;
    this.full ||= { h: S.h, n: S.all };
    if (!(cell > 0)) this.table(S, this.full.n, this.full.h, null);
    else {
      const { order, first } = firstOf(S.pos, S.fn, S.all, cell);
      this.table(S, first, cell, order);
    }
    for (const c of this.chunks()) c.geometry.userData.finOf = 0;
    return this.sites.n;
  }

  /** A task begun (one set aside by `between`: gone on with). */
  begin(t) {
    if (!t) return null;
    if (t.begun) return t;
    t.begun = true;
    Object.assign(t, { at: performance.now(), cpuMs: 0, readMs: 0, from: 0, sheet: 0 });
    const { tris, sign } = this.part;
    const sites = function* (tr, sg, h, cell) {
      const sub = yield* subdivide(tr, sg, h);
      return { sub, cl: yield* cluster(sub, cell) };
    };
    if (t.custom) {
      this.sampled(t, { sub: t.custom, cl: { ...t.custom, map: null } });
      return t;
    }
    if (t.kind === "far") {
      // (as many vertices as a sheet holds, of as many chunks: each a point, its distance to the part read back)
      const list = [];
      let n = 0;
      for (const mesh of this.pending("far")) {
        const b = mesh.geometry.userData.baked, total = b.pos.length / 3;
        b.d ||= new Float32Array(total);
        b.lk ||= new Uint8Array(2 * total);
        b.at ||= 0;
        const k = Math.min(total - b.at, SW * SH - n);
        if (!total) {
          mesh.geometry.setAttribute("aLeft", new this.THREE.BufferAttribute(b.d, 1));
          continue;
        }
        if (k <= 0) break;
        list.push([mesh, n, b.at, k]);
        n += k;
      }
      Object.assign(t, { per: SW * SH, rays: n, samples: n, point: true, chunks: list.length, made: [] });
      t.fill = (org) => {
        for (const [mesh, at, from, k] of list) {
          const p = mesh.geometry.userData.baked.pos;
          for (let i = 0; i < k; i++) {
            org[4 * (at + i)] = p[3 * (from + i)];
            org[4 * (at + i) + 1] = p[3 * (from + i) + 1];
            org[4 * (at + i) + 2] = p[3 * (from + i) + 2];
            org[4 * (at + i) + 3] = 1;
          }
        }
      };
      // (overcut: more than the tolerance inside the part, where the operation that cut there is not one whose cuts
      // into the part are intended, a knurl's, an engraving's: the cast's own rule)
      const tol = this.ex.uniforms.exOvercut?.value ?? overcut.mm, intended = this.ex.intended;
      t.take = (res) => {
        for (const [mesh, at, from, k] of list) {
          const g = mesh.geometry, b = g.userData.baked;
          for (let i = 0; i < k; i++) {
            const s = res[0][4 * (at + i)], v = from + i;
            if (s >= 14.5) b.lk[2 * v + 1] = 255;
            else if (s < -tol && !intended?.has(b.op[v])) b.lk[2 * v] = 255;
            else b.d[v] = Math.max(0, s);
          }
          b.at = from + k;
          if (b.at < b.pos.length / 3) continue;
          g.setAttribute("aLeft", new this.THREE.BufferAttribute(b.d, 1));
          g.setAttribute("aLK", new this.THREE.BufferAttribute(b.lk, 2, true));
          t.made.push(mesh);
        }
      };
      return t;
    }
    if (t.kind === "paint") {
      t.made = [];
      t.list = this.pending("paint");
      t.verts = 0;
      t.gen = this.paint(t);
      return t;
    }
    // (the scallop, 404 rays a site: a site a cell of the spacing)
    t.gen = sites(tris, sign, t.h, t.h);
    return t;
  }

  /** The chunks' vertices given the scallop of the sites round them (a generator: the page's own work, in slices).
   *  A vertex takes every site within BLEND spacings of it along the site's face and BLEND_OFF above or under it,
   *  whose face is turned as the stock is there (not the other side of a thin wall), each weighted by how near it
   *  is: the cut ones' mean; uncut where all of them are, and at a border between the two by the vertex's own
   *  distance to the part and the site nearest it (never by the weights: a grey smear over the border); none measured: left to material
   *  left's colour, as the exact picture leaves what is not on the part. */
  *paint(t) {
    const border = opts()?.border ?? BORDER, rule = border === "v2" ? "v2" : "", B = rule ? BORDER : border;
    const S = this.sites, R = BLEND * S.h, R2 = R * R, inv = 1 / R, { head, next, cell, pos: sp, fn: sn, F } = S, mask = head.length - 1;
    for (const mesh of t.list) {
      const g = mesh.geometry, b = g.userData.baked, { pos, nrm, d, lk } = b, V = pos.length / 3;
      const f = new Float32Array(V), gg = new Uint8Array(2 * V);
      for (let v = 0; v < V; v++) {
        if ((v & 511) === 511) yield;
        if (lk[2 * v + 1]) continue;
        if (d[v] >= FAR) {
          gg[2 * v] = gg[2 * v + 1] = 255;
          continue;
        }
        const x = pos[3 * v], y = pos[3 * v + 1], z = pos[3 * v + 2], nx = nrm[4 * v], ny = nrm[4 * v + 1], nz = nrm[4 * v + 2];
        const ix = Math.floor(x * inv), iy = Math.floor(y * inv), iz = Math.floor(z * inv);
        let W = 0, seen = 0, un = 0, wm = 0, hs = 0;
        for (let cz = iz - 1; cz <= iz + 1; cz++)
          for (let cy = iy - 1; cy <= iy + 1; cy++)
            for (let cx = ix - 1; cx <= ix + 1; cx++)
              for (let q = head[(Math.imul(cx, 73856093) ^ Math.imul(cy, 19349663) ^ Math.imul(cz, 83492791)) & mask]; q >= 0; q = next[q]) {
                if (cell[3 * q] !== cx || cell[3 * q + 1] !== cy || cell[3 * q + 2] !== cz) continue;
                const ax = x - sp[3 * q], ay = y - sp[3 * q + 1], az = z - sp[3 * q + 2], qx = sn[3 * q], qy = sn[3 * q + 1], qz = sn[3 * q + 2];
                const dn = ax * qx + ay * qy + az * qz;
                if (dn > BLEND_OFF || dn < -BLEND_OFF) continue;
                const dt2 = ax * ax + ay * ay + az * az - dn * dn;
                if (dt2 >= R2 || qx * nx + qy * ny + qz * nz < 38) continue; // (38 of 127: within about 72 degrees)
                const w = (1 - dt2 / R2) * (1 - dt2 / R2);
                W += w;
                if (F[3 * q + 2] > 0.5) {
                  seen += w;
                  if (F[3 * q + 1] > 0.5) un += w;
                  else {
                    wm += w;
                    hs += w * F[3 * q];
                  }
                }
              }
        if (!(seen > 0) || seen < 0.5 * W) {
          // (not measured: material left's colour; the cut sites' scallop kept all the same, for the triangle that
          // crosses to a measured corner, or a 0 here would run its scallop down to the smoothest bin on the way)
          if (wm > 0 && rule !== "v2") f[v] = hs / wm;
          // (`bare`, for the tests: stock no site speaks for, uncut where 0.1 mm or more of it is left)
          if (B.bare && rule !== "v2" && d[v] >= FINISH_UNCUT) gg[2 * v] = gg[2 * v + 1] = 255;
          continue;
        }
        gg[2 * v + 1] = 255;
        const mean = wm > 0 ? hs / wm : 0;
        // (cut or uncut where sites of both kinds are round the vertex: see BORDER)
        const uncut = rule === "v2" ? un > wm : wm > 0 ? un > 0 && un >= B.share * seen && d[v] > B.over : un > 0;
        if (uncut) gg[2 * v] = 255;
        if (rule === "v2") f[v] = uncut ? 0 : mean;
        // (an uncut corner's scallop: the cut sites' round it, for the triangle that crosses the border; and with
        // `lift`, stock standing at a border coloured by its height where that is more)
        else f[v] = B.lift && un > 0 ? Math.max(mean, d[v]) : mean;
      }
      t.verts += V;
      g.setAttribute("aF", new this.THREE.BufferAttribute(f, 1));
      g.setAttribute("aG", new this.THREE.BufferAttribute(gg, 2, true));
      g.userData.finOf = S.id;
      t.made.push(mesh);
      yield;
    }
  }

  /** The scallop's sites made: their rays, and what is taken from them. */
  sampled(t, { sub, cl }) {
    t.verts = sub.n;
    // (from here on the sites: one ray, or one scallop's lines of them, each)
    const N = cl.n;
    let { pos, fn } = cl;
    // (the first level's sites first: FINISH_FIRST. Not where they would be most of them, nor for the tests' own sites)
    const firstH = t.custom ? 0 : (opts()?.finishFirst ?? firstAsked() ?? FINISH_FIRST);
    if (firstH > t.h && N <= MOST_SAMPLES) {
      const { order, first } = firstOf(pos, fn, N, firstH);
      if (first < 0.6 * N) {
        const p2 = new Float32Array(3 * N), n2 = new Float32Array(3 * N);
        for (let i = 0; i < N; i++)
          for (let c = 0; c < 3; c++) {
            p2[3 * i + c] = pos[3 * order[i] + c];
            n2[3 * i + c] = fn[3 * order[i] + c];
          }
        pos = p2;
        fn = n2;
        t.first = first;
        t.firstH = firstH;
      }
    }
    t.sitePos = pos;
    t.siteFn = fn;
    if (N > MOST_SAMPLES || N === 0) {
      t.skip = true;
      t.skipped = N ? "too many samples" : "no samples";
      return;
    }
    t.samples = N;
    const d = (t.d = new Float32Array(N)), kind = (t.kind8 = new Uint8Array(N));
    const one = (res, r, s) => {
      // (ray r of the sheet is sample s's own: its kind, its distance)
      const [k, dd] = decodeW(res[1][4 * r + 3]);
      kind[s] = k;
      d[s] = k === 1 || k === 2 ? dd : 0;
    };
    // the scallop: four lines of rays a site, 45 degrees apart in its tangent plane (surface_finish.rs)
    const step = opts()?.finishStep ?? FINISH_STEP, m = Math.max(1, Math.round(FINISH_WINDOW / step)), L = 2 * m + 1;
    t.per = 4 * L;
    t.rays = N * t.per;
    const F = (t.F = new Float32Array(3 * N)), LH = (t.LH = new Float32Array(2 * N));
    const dirs = new Float64Array(12);
    const axes = (s) => {
      const nx = fn[3 * s], ny = fn[3 * s + 1], nz = fn[3 * s + 2];
      // (across X first: cross(n, X), else cross(n, Y))
      let ux = 0, uy = nz, uz = -ny;
      let l = Math.hypot(ux, uy, uz);
      if (!(l > 1e-12)) {
        ux = -nz;
        uy = 0;
        uz = nx;
        l = Math.hypot(ux, uy, uz) || 1;
      }
      ux /= l;
      uy /= l;
      uz /= l;
      const vx = ny * uz - nz * uy, vy = nz * ux - nx * uz, vz = nx * uy - ny * ux, h = Math.SQRT1_2;
      dirs.set([ux, uy, uz, vx, vy, vz, (ux + vx) * h, (uy + vy) * h, (uz + vz) * h, (ux - vx) * h, (uy - vy) * h, (uz - vz) * h]);
    };
    t.fill = (org, dir, from, n) => {
      let i = 0;
      for (let s = from / t.per; i < n; s++) {
        axes(s);
        for (let li = 0; li < 4; li++)
          for (let k = -m; k <= m; k++, i++) {
            for (let c = 0; c < 3; c++) {
              org[4 * i + c] = pos[3 * s + c] + dirs[3 * li + c] * k * step + START * fn[3 * s + c];
              dir[4 * i + c] = -fn[3 * s + c];
            }
            org[4 * i + 3] = 1;
          }
      }
    };
    const tol = overcut.mm, line = [];
    t.take = (res, from, n) => {
      for (let s0 = 0; s0 < n / t.per; s0++) {
        const s = from / t.per + s0;
        const nx = fn[3 * s], ny = fn[3 * s + 1], nz = fn[3 * s + 2];
        let seen = 0, scallop = 0, base = Infinity, lo = Infinity, hi = -Infinity;
        for (let li = 0; li < 4; li++) {
          line.length = 0;
          let centre = 0, hasCentre = false, lseen = 0, edgeBefore = false, edgeAfter = false, llo = Infinity, lhi = -Infinity;
          for (let k = -m; k <= m; k++) {
            if (k === 0) centre = line.length;
            const r = s0 * t.per + li * L + (k + m);
            const [kd, dd] = decodeW(res[1][4 * r + 3]);
            if (kd === 0 || kd === 5) continue;
            if (kd === 2 || kd === 4) {
              // (a ray that starts in stock, or meets stock too far off the part for the cast to measure it:
              // a high plateau, never a valley; surface_finish.rs calls such a site uncut, as this does)
              hasCentre ||= k === 0;
              line.push(START);
              lseen++;
              continue;
            }
            const pn = decodeN(res[2][4 * r + 3]);
            if (!pn) continue;
            let l = kd === 3 ? -tol : dd;
            // (another face's, across an edge: the line ends there; the site's own sample is its own)
            if (pn[0] * nx + pn[1] * ny + pn[2] * nz < 0.5) {
              if (k === 0) l = START - res[0][4 * r];
              else if (k < 0) {
                line.length = 0;
                lseen = 0;
                llo = Infinity;
                lhi = -Infinity;
                edgeBefore = true;
                hasCentre = false;
                continue;
              } else {
                edgeAfter = true;
                break;
              }
            }
            lseen++;
            hasCentre ||= k === 0;
            if (l > START) {
              line.push(START);
              continue;
            }
            // (an overcut sample: past the tolerance, however far; the cast keeps no more of it)
            llo = Math.min(llo, kd === 3 ? -2 * tol : l);
            lhi = Math.max(lhi, l);
            line.push(Math.max(l, -tol));
          }
          lo = Math.min(lo, llo);
          hi = Math.max(hi, lhi);
          seen += lseen;
          const [p, b] = prominence(line, centre, hasCentre, edgeBefore, edgeAfter);
          scallop = Math.max(scallop, p);
          base = Math.min(base, b);
        }
        const uncut = seen > 0 && base > FINISH_UNCUT;
        F[3 * s] = seen > 0 && !uncut ? scallop : 0;
        F[3 * s + 1] = uncut ? 1 : 0;
        F[3 * s + 2] = seen > 0 ? 1 : 0;
        LH[2 * s] = seen > 0 ? (lo > hi ? START : lo) : NaN;
        LH[2 * s + 1] = seen > 0 ? (lo > hi ? START : hi) : NaN;
        // (the site's own ray, the first line's middle one: its material left, for where no scallop is measured)
        one(res, s0 * t.per + m, s);
      }
    };
  }

  /** A task done. */
  finish(t, hooks) {
    this.task = null;
    const entry = { kind: t.kind, h: t.h, samples: t.samples || 0, verts: t.verts || 0, rays: t.rays || 0, ms: Math.round(performance.now() - t.at), cpuMs: Math.round(t.cpuMs), readMs: Math.round(t.readMs), prof: t.prof && { ...t.prof, castMs: Math.round(t.prof.castMs), resumeMs: Math.round(t.prof.resumeMs) }, sinceStart: Math.round(performance.now() - this.t0), skipped: t.skip ? t.skipped || "nothing" : undefined };
    this.log.push(entry);
    if (t.kind === "far" || t.kind === "paint") {
      entry.chunks = t.made.length;
      // (their new buffers on the GPU before the view next draws them)
      for (const mesh of t.made) if (mesh.parent) hooks.warm?.(mesh);
      if (this.ready(t.kind === "paint")) entry.shownAt = entry.sinceStart;
      hooks.kick?.();
      return;
    }
    if (t.custom) {
      t.resolve({ F: t.F, LH: t.LH, d: t.d, kind: t.kind8, ms: entry.ms });
      return;
    }
    if (t.skip) return;
    this.tell(t, t.samples, t.h);
    hooks.kick?.();
  }

  dispose() {
    const b = this.baker;
    this.failed ||= "disposed";
    if (b) {
      if (this.building) this.building.then(() => b.dispose(), () => b.dispose());
      else b.dispose();
    }
  }
}
