// (EVALUATION, branch eval/matleft-surface-bake: not merged) Material left and the scallop height baked on
// the part's surface once per toolpath change, and drawn as colour on the part while the view moves; the
// view at rest stays the exact picture, a ray a pixel (exact.js), never this.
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

import { CAST, castTarget, FINISH_BINS, FINISH_COLORS, FINISH_UNCUT_COLOR, FINISH_UNCUT, FINISH_WINDOW } from "./exact.js";
import { overcut } from "../colors.js";

/** How far above the part a sample's ray starts (mm): surface_finish.rs's START. Stock there already is
 *  stock that stands away from the part. */
export const START = 0.5;
/** How far a ray goes (mm, from its start): START to the part and as deep again under it and more. */
export const REACH = 1.5;
/** The sheet of rays (texels) and a tile of it. */
const SW = 1024, SH = 512, TILE = 128;
/** The samples' spacings, coarse to fine (mm), and the spacing where a triangle's corners disagree. */
export const LEFT_H = [0.4, 0.2, 0.1];
export const REFINE_H = 0.05;
/** Corners disagree: their material left this far apart (mm), or of different kinds. */
export const DISAGREE = 0.03;
/** The scallop's sites' spacings (mm): 404 rays a site. */
export const FINISH_H = [0.8, 0.4, 0.2];
/** The rays' spacing along a site's line (mm): surface_finish.rs's default step. */
export const FINISH_STEP = 0.02;
/** A fall or rise under this is noise; a flat run this long ends a hill (surface_finish.rs). */
const HILL_TOL = 0.0002, FLAT_RUN = 5;
/** The most samples the finer look where corners disagree may take. */
const REFINE_MOST = 1.5e6;
/** The most samples a level may have: a coarser spacing is taken past it. */
const MOST_SAMPLES = 4e6;
/** A batch on the GPU: about this long (ms). */
const BATCH_MS = 30;
/** A ray's work in a tile's draw, cast and resumed (exWorkMax). */
const CAST_WORK = 4000, RESUME_WORK = 2000;
/** The page's own work a tick (ms). */
const SLICE_MS = 6;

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
    this.uniforms = { ...ex.uniforms, exBakeOrg: { value: this.orgTex }, exBakeDir: { value: this.dirTex }, exBakeReach: { value: REACH } };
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
    // (a point's distance to the part and no ray: the stock's mesh's vertices)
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
  bkOut = vec4(0.0, 0.0, 0.0, 1.0);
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
    this.fit = 4; // a resumed batch's tile draws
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
  tick(renderer, ms) {
    const { ex, rt, src } = this, u = ex.uniforms, cols = SW / TILE;
    if (ms != null) {
      this.stats.longestMs = Math.max(this.stats.longestMs, ms);
      const adapt = (n) => (ms > 2 * BATCH_MS ? Math.max(1, n >> 1) : ms < 0.7 * BATCH_MS ? Math.min(32, n * 2) : n);
      if (this.kind === "cast") {
        if (ms > 4 * BATCH_MS && this.tiles === 1) this.work = Math.max(1 / 16, this.work / 2);
        this.tiles = adapt(this.tiles);
      } else if (this.kind === "resume") this.fit = adapt(this.fit);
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
    // (more than fit: on from where the last batch ended; all fitting: passes over them)
    const from = live.findIndex((k) => k > (this.lastTile ?? -1));
    const order = from > 0 ? [...live.slice(from), ...live.slice(0, from)] : live;
    const todo = order.slice(0, this.fit);
    this.lastTile = todo[todo.length - 1];
    const passes = live.length <= this.fit ? Math.max(1, Math.min(16, Math.floor(this.fit / live.length))) : 1;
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

const hexRgb = (h) => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16) / 255);
const vec3 = (c) => `vec3(${c.map((x) => x.toFixed(5)).join(", ")})`;

/** The bake of one exact stock: its levels made a tick at a time (`step`), its meshes in `group`. */
export class SurfaceBake {
  constructor(THREE, ex) {
    this.THREE = THREE;
    this.ex = ex;
    this.part = ex.part;
    this.group = new THREE.Group();
    this.group.visible = false;
    this.group.userData.surfaceBake = true;
    this.t0 = performance.now();
    this.log = [];
    this.leftTodo = [...(opts()?.leftH || LEFT_H).map((h) => ({ kind: "left", h })), { kind: "refine", h: opts()?.refineH ?? REFINE_H }];
    this.finTodo = (opts()?.finishH || FINISH_H).map((h) => ({ kind: "finish", h }));
    this.leftDone = 0;
    this.finDone = 0;
    this.cut = ex.uniforms.exCut.value;
    const mat = (fin) => {
      const m = new THREE.MeshStandardMaterial({ roughness: 0.55, metalness: 0.15 });
      if (fin) m.defines = { BK_FIN: 1 };
      m.onBeforeCompile = (sh) => {
        sh.uniforms.exOps = ex.uniforms.exOps;
        sh.uniforms.bkLo = ex.uniforms.exLeftLo;
        sh.uniforms.bkHi = ex.uniforms.exLeftHi;
        sh.vertexShader =
          "attribute float aD;\nattribute vec4 aK;\nvarying float vD;\nvarying vec3 vK;\n#ifdef BK_FIN\nattribute float aF;\nattribute vec2 aG;\nvarying vec3 vF;\n#endif\n" +
          sh.vertexShader.replace("void main() {", "void main() {\n\tvD = aD;\n\tvK = aK.xyz;\n#ifdef BK_FIN\n\tvF = vec3(aF, aG);\n#endif");
        sh.fragmentShader =
          `uniform highp sampler2D exOps;
uniform float bkLo;
uniform float bkHi;
varying float vD;
varying vec3 vK;
#ifdef BK_FIN
varying vec3 vF;
#endif
vec3 bkRamp(float t) {
  t = clamp(t, 0.0, 1.0);
  vec3 s0 = vec3(40.0, 60.0, 200.0) / 255.0, s1 = vec3(30.0, 190.0, 210.0) / 255.0, s2 = vec3(240.0, 210.0, 40.0) / 255.0, s3 = vec3(210.0, 40.0, 40.0) / 255.0;
  float f = t * 3.0;
  if (f < 1.0) return mix(s0, s1, f);
  if (f < 2.0) return mix(s1, s2, f - 1.0);
  return mix(s2, s3, f - 2.0);
}
` +
          sh.fragmentShader.replace(
            "#include <color_fragment>",
            `#include <color_fragment>
	// (no stock within reach of the part here: nothing drawn, as the exact picture has nothing there)
	if (vK.x > 0.5) discard;
	vec3 bkC = bkRamp((vD - bkLo) / max(1e-6, bkHi - bkLo));
	if (vK.y > 0.5) bkC = vec3(1.0, 0.0, 1.0);
	else if (vK.z > 0.5) bkC = texelFetch(exOps, ivec2(0, 0), 0).rgb;
#ifdef BK_FIN
	else if (vF.z > 0.5) {
		if (vF.y > 0.5) bkC = ${vec3(hexRgb(FINISH_UNCUT_COLOR))};
		else {
			bkC = ${vec3(hexRgb(FINISH_COLORS[5]))};
			${[4, 3, 2, 1, 0].map((i) => `if (vF.x <= ${FINISH_BINS[i].toFixed(4)}) bkC = ${vec3(hexRgb(FINISH_COLORS[i]))};`).join("\n\t\t\t")}
		}
	}
#endif
	diffuseColor.rgb = bkC;`,
          );
      };
      m.customProgramCacheKey = () => `marcam-surface-bake${fin ? "-fin" : ""}`;
      return m;
    };
    this.matLeft = mat(false);
    this.matFin = mat(true);
    this.leftMesh = null;
    this.refineMesh = null;
    this.finMesh = null;
    this.compiled = { left: false, fin: false };
  }

  /** Whether there is something of it to draw: with `finish`, of the scallop. */
  ready(finish) {
    return finish ? !!this.finMesh && this.compiled.fin : !!this.leftMesh && this.compiled.left;
  }

  /** Which of its meshes are drawn: the scallop's, or material left's. */
  show(finish) {
    const fin = !!finish && !!this.finMesh;
    if (this.finMesh) this.finMesh.visible = fin;
    if (this.leftMesh) this.leftMesh.visible = !fin;
    if (this.refineMesh) this.refineMesh.visible = !fin;
  }

  /** Whether all that is wanted of it is made. */
  get done() {
    return !this.task && !this.extra && !this.leftTodo.length && (!this.wantFinish || !this.finTodo.length) && !this.farPending().length;
  }

  /** The next level to make: the coarsest material left first; with the scallop wanted, its levels in turn
   *  with material left's, a level behind. */
  nextTask() {
    if (this.extra) {
      const t = this.extra;
      this.extra = null;
      return t;
    }
    if (this.leftDone > 0 && this.farPending().length) return { kind: "far", h: this.xm.h };
    if (this.wantFinish && this.finTodo.length && this.leftDone > 0 && (this.finDone < this.leftDone || !this.leftTodo.length)) return this.finTodo.shift();
    return this.leftTodo.shift() || null;
  }

  /** A tick of it: some of the page's own work, or a batch put on the GPU when it is free. Whether there is
   *  more to do. `hooks.compile(object)`: a mesh's program built ahead (a promise). */
  step(renderer, now, finish, hooks = {}) {
    if (finish) this.wantFinish = true;
    if (this.failed || renderer.getContext().isContextLost()) return false;
    try {
      return this.stepIn(renderer, now, hooks);
    } catch (e) {
      console.warn("surface bake:", e.message);
      this.failed = e.message;
      return false;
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
    if (t.gen) {
      const until = performance.now() + SLICE_MS;
      const c0 = performance.now();
      for (;;) {
        const r = t.gen.next();
        if (r.done) {
          t.gen = null;
          this.sampled(t, r.value);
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
    if (!ex.gpuDone(renderer, now)) return true;
    const ms = this.mine ? ex.bakeMs : null;
    this.mine = false;
    const b = this.baker;
    if (!t.sheet) {
      const n = t.point ? t.rays : Math.min(t.per * Math.floor((SW * SH) / t.per), t.rays - t.from);
      const c0 = performance.now();
      t.fill(b.org, b.dir, t.from, n);
      t.cpuMs += performance.now() - c0;
      b.start(n, !!t.point);
      t.sheet = n;
    }
    if (b.tick(renderer, ms)) {
      const c0 = performance.now();
      const res = b.read(renderer);
      t.readMs += performance.now() - c0;
      const c1 = performance.now();
      t.take(res, t.from, t.sheet);
      t.cpuMs += performance.now() - c1;
      t.from += t.sheet;
      t.sheet = 0;
      if (t.from >= t.rays) this.finish(t, hooks);
      return true;
    }
    ex.fenced(renderer, now, "bake");
    this.mine = true;
    return true;
  }

  /** The stock's mesh's chunks (gpu/exactmesh.js, `xm`, set by whoever owns both) whose vertices' distances to
   *  the part are not measured yet. */
  farPending() {
    const out = [];
    for (const c of this.xm?.group.children || []) if (c.geometry?.userData.farPos && c.geometry.userData.farPos.length / 3 <= SW * SH) out.push(c.geometry);
    return out;
  }

  /** For the tests: these sites (points on the part and outward unit normals, three floats each) measured
   *  as a scallop level's are, whatever is being made put off behind them: resolves to { F: (scallop mm,
   *  uncut, seen) a site, LH: (the least and most left over its lines), d and kind: its own ray's }. */
  measure(pos, fn) {
    return new Promise((resolve) => (this.extra = { kind: "finish", h: 0, custom: { pos, fn, n: pos.length / 3, index: new Uint32Array(0), area: 0 }, resolve }));
  }

  /** A level begun: its samples made in slices. */
  begin(t) {
    if (!t) return null;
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
      // (as many chunks as a sheet holds: each vertex a point, its distance to the part read back into aLeft)
      const list = [];
      let n = 0;
      for (const g of this.farPending()) {
        const k = g.userData.farPos.length / 3;
        if (n + k > SW * SH) break;
        list.push([g, n, k]);
        n += k;
      }
      Object.assign(t, { per: SW * SH, rays: n, samples: n, point: true, chunks: list.length });
      t.fill = (org) => {
        for (const [g, at, k] of list) {
          const p = g.userData.farPos;
          for (let i = 0; i < k; i++) {
            org[4 * (at + i)] = p[3 * i];
            org[4 * (at + i) + 1] = p[3 * i + 1];
            org[4 * (at + i) + 2] = p[3 * i + 2];
            org[4 * (at + i) + 3] = 1;
          }
        }
      };
      t.take = (res) => {
        for (const [g, at, k] of list) {
          const d = new Float32Array(k);
          for (let i = 0; i < k; i++) {
            const [kd, dd] = decodeW(res[1][4 * (at + i) + 3]);
            d[i] = kd === 4 ? 15 : dd;
          }
          delete g.userData.farPos;
          g.setAttribute("aLeft", new this.THREE.BufferAttribute(d, 1));
        }
      };
      return t;
    }
    if (t.kind === "refine") {
      const pick = this.disagree();
      if (!pick) {
        t.skip = true;
        t.skipped = this.refineOver ? "too many disagree" : "nothing to refine";
        return t;
      }
      t.picked = pick.tris.length / 12;
      t.base = pick.keep;
      t.gen = sites(pick.tris, 1, t.h, t.h / 2);
      return t;
    }
    // (material left: a site a cell of half the spacing; the scallop, 404 rays a site: a cell of the spacing)
    t.gen = sites(tris, sign, t.h, t.kind === "finish" ? t.h : t.h / 2);
    return t;
  }

  /** The finest level's triangles whose corners disagree: as triangles to cut up finer, and the index of
   *  the rest. Null: none, or too many. */
  disagree() {
    const L = this.left;
    if (!L) return null;
    const { index, d, kind, pos } = L, T = index.length / 3;
    let tol = opts()?.disagree ?? DISAGREE;
    const bad = new Uint8Array(T), hr = opts()?.refineH ?? REFINE_H;
    let n = 0, est = 0;
    // (about how many samples a triangle cut up at the finer spacing takes)
    const cost = (a, b, c) => {
      const e = (i, j) => Math.hypot(pos[3 * i] - pos[3 * j], pos[3 * i + 1] - pos[3 * j + 1], pos[3 * i + 2] - pos[3 * j + 2]);
      const x = e(a, b), y = e(b, c), z = e(c, a), p = 0.5 * (x + y + z);
      return 3 + (2 * p) / hr + (2 * Math.sqrt(Math.max(0, p * (p - x) * (p - y) * (p - z)))) / (hr * hr);
    };
    // (as many as REFINE_MOST samples pay for: more disagreeing, those that disagree most)
    for (let tries = 0; tries < 6; tries++, tol *= 2) {
      n = 0;
      est = 0;
      for (let i = 0; i < T; i++) {
        const a = index[3 * i], b = index[3 * i + 1], c = index[3 * i + 2];
        const ka = kind[a], kb = kind[b], kc = kind[c];
        let x = ka !== kb || kb !== kc;
        // (stock at the rays' starts: one kind with stock under them, no finer look wanted between them)
        if (!x && ka === 1) x = Math.max(d[a], d[b], d[c]) - Math.min(d[a], d[b], d[c]) > tol;
        bad[i] = x ? 1 : 0;
        if (x) {
          n++;
          est += cost(a, b, c);
        }
      }
      if (est <= REFINE_MOST) break;
    }
    this.refineTol = tol;
    this.refineOver = est > REFINE_MOST;
    if (!n || est > REFINE_MOST) return null;
    const tris = new Float32Array(n * 12), keep = new Uint32Array((T - n) * 3);
    let o = 0, q = 0;
    for (let i = 0; i < T; i++) {
      if (!bad[i]) {
        keep[q++] = index[3 * i];
        keep[q++] = index[3 * i + 1];
        keep[q++] = index[3 * i + 2];
        continue;
      }
      for (let c = 0; c < 3; c++) {
        const v = index[3 * i + c];
        tris[o++] = pos[3 * v];
        tris[o++] = pos[3 * v + 1];
        tris[o++] = pos[3 * v + 2];
        tris[o++] = 0;
      }
    }
    return { tris, keep };
  }

  /** A level's samples made: its rays, and what is taken from them. */
  sampled(t, { sub, cl }) {
    t.sub = sub;
    t.map = cl.map;
    t.verts = sub.n;
    // (from here on the sites: one ray, or one scallop's lines of them, each)
    const N = cl.n, { pos, fn } = cl;
    if (N > MOST_SAMPLES || N === 0) {
      t.skip = true;
      t.skipped = N ? "too many samples" : "no samples";
      return;
    }
    t.samples = N;
    const d = (t.d = new Float32Array(N)), kind = (t.kind8 = new Uint8Array(N)), K = (t.K = new Float32Array(3 * N)), nrm = (t.nrm = new Float32Array(3 * N));
    const one = (res, r, s) => {
      // (ray r of the sheet is sample s's own: its kind, its distance, the stock's normal there)
      const [k, dd] = decodeW(res[1][4 * r + 3]);
      kind[s] = k;
      d[s] = k === 1 || k === 2 ? dd : 0;
      K[3 * s] = k === 0 || k === 5 ? 1 : 0;
      K[3 * s + 1] = k === 3 ? 1 : 0;
      K[3 * s + 2] = k === 4 ? 1 : 0;
      const hit = k >= 1 && k <= 4;
      for (let c = 0; c < 3; c++) nrm[3 * s + c] = hit ? res[2][4 * r + c] : fn[3 * s + c];
    };
    if (t.kind !== "finish") {
      t.per = 1;
      t.rays = N;
      t.fill = (org, dir, from, n) => {
        for (let i = 0; i < n; i++) {
          const s = from + i;
          for (let c = 0; c < 3; c++) {
            org[4 * i + c] = pos[3 * s + c] + START * fn[3 * s + c];
            dir[4 * i + c] = -fn[3 * s + c];
          }
          org[4 * i + 3] = 1;
        }
      };
      t.take = (res, from, n) => {
        for (let i = 0; i < n; i++) one(res, i, from + i);
      };
      return;
    }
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

  /** A level done: its mesh in the group in place of the coarser one. */
  finish(t, hooks) {
    const THREE = this.THREE;
    this.task = null;
    const entry = { kind: t.kind, h: t.h, samples: t.samples || 0, verts: t.verts || 0, rays: t.rays || 0, ms: Math.round(performance.now() - t.at), cpuMs: Math.round(t.cpuMs), readMs: Math.round(t.readMs), sinceStart: Math.round(performance.now() - this.t0), skipped: t.skip ? t.skipped || "nothing to refine" : undefined };
    this.log.push(entry);
    if (t.kind === "far") {
      entry.chunks = t.chunks;
      hooks.kick?.();
      return;
    }
    if (t.kind === "finish") this.finDone++;
    else this.leftDone++;
    if (t.custom) {
      this.finDone--;
      t.resolve({ F: t.F, LH: t.LH, d: t.d, kind: t.kind8, ms: entry.ms });
      return;
    }
    if (t.skip) return;
    const { sub, map } = t;
    // (each sample of the mesh drawn takes its site's values; packed small: 24 bytes a vertex, 32 with the scallop)
    const V = sub.n, vd = new Float32Array(V), vkind = new Uint8Array(V), vn = new Int8Array(4 * V), vk = new Uint8Array(4 * V);
    const vf = t.kind === "finish" ? new Float32Array(V) : null, vg = vf ? new Uint8Array(2 * V) : null;
    for (let v = 0; v < V; v++) {
      const q = map ? map[v] : v;
      vd[v] = t.d[q];
      vkind[v] = t.kind8[q];
      for (let c = 0; c < 3; c++) {
        // (lit by the part's own face: the stock's normal there, a sample every 0.1 mm of a knurl or of a
        // finish's cusps, lit the part in speckles)
        vn[4 * v + c] = Math.round(127 * sub.fn[3 * v + c]);
        vk[4 * v + c] = t.K[3 * q + c] ? 255 : 0;
      }
      if (vf) {
        vf[v] = t.F[3 * q];
        vg[2 * v] = t.F[3 * q + 1] ? 255 : 0;
        vg[2 * v + 1] = t.F[3 * q + 2] ? 255 : 0;
      }
    }
    const g = new THREE.BufferGeometry();
    g.setAttribute("position", new THREE.BufferAttribute(sub.pos, 3));
    g.setAttribute("normal", new THREE.BufferAttribute(vn, 4, true));
    g.setAttribute("aD", new THREE.BufferAttribute(vd, 1));
    g.setAttribute("aK", new THREE.BufferAttribute(vk, 4, true));
    if (vf) {
      g.setAttribute("aF", new THREE.BufferAttribute(vf, 1));
      g.setAttribute("aG", new THREE.BufferAttribute(vg, 2, true));
    }
    g.setIndex(new THREE.BufferAttribute(sub.index, 1));
    entry.triangles = sub.index.length / 3;
    entry.area = +sub.area.toFixed(1);
    const mesh = new THREE.Mesh(g, t.kind === "finish" ? this.matFin : this.matLeft);
    mesh.userData.surfaceBake = t.kind;
    mesh.frustumCulled = false;
    const level = { h: t.h, pos: sub.pos, index: sub.index, d: vd, kind: vkind, sites: { n: t.samples, d: t.d, kind: t.kind8, F: t.F, LH: t.LH } };
    const swap = (key, was) => {
      if (was) {
        this.group.remove(was);
        was.geometry.dispose();
      }
      this[key] = mesh;
      this.group.add(mesh);
    };
    if (t.kind === "left") {
      swap("leftMesh", this.leftMesh);
      this.left = level;
    } else if (t.kind === "refine") {
      swap("refineMesh", this.refineMesh);
      this.refined = level;
      // (the triangles cut up finer drawn no more by the level they came from)
      this.leftMesh.geometry.setIndex(new THREE.BufferAttribute(t.base, 1));
      entry.picked = t.picked;
      entry.tol = this.refineTol;
    } else {
      swap("finMesh", this.finMesh);
      this.fin = level;
    }
    this.show(this.shownFinish);
    const key = t.kind === "finish" ? "fin" : "left";
    if (!this.compiled[key]) {
      const done = () => {
        this.compiled[key] = true;
        entry.shownAt = Math.round(performance.now() - this.t0);
        hooks.kick?.();
      };
      Promise.resolve(hooks.compile?.(mesh)).then(done, done);
    } else {
      // (its buffers on the GPU before it is drawn in the view)
      hooks.compile?.(mesh);
      entry.shownAt = entry.sinceStart;
    }
  }

  dispose() {
    this.group.removeFromParent();
    for (const m of [this.leftMesh, this.refineMesh, this.finMesh]) m?.geometry.dispose();
    this.matLeft.dispose();
    this.matFin.dispose();
    const b = this.baker;
    this.failed ||= "disposed";
    if (b) {
      if (this.building) this.building.then(() => b.dispose(), () => b.dispose());
      else b.dispose();
    }
  }
}
