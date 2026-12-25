// The exact stock (exact.js) as triangles, drawn while the view moves: made of the same pieces by the
// engine (exact_mesh.rs) in workers of its own, a chunk at a time, coarse first and finer as it goes,
// and drawn by the GPU as any mesh is. The view at rest is the exact one, a ray a pixel. While the
// playback plays or is scrubbed, two meshes are kept (exact_patch.rs, a share of their chunks in each
// worker), on the finest grid and on one twice as coarse: only the chunks the new moves cut into are
// made again, of the finest as long as it keeps up with the playhead, of the other one else.

import { FINISH_BINS, FINISH_COLORS, FINISH_UNCUT_COLOR } from "./exact.js";

/** How far off the exact surface the mesh of an `h` mm grid is (mm; 99 points of 100 are nearer). */
export const meshOff = (h) => 0.3 * h * h;
/** The most of that on the screen for the mesh to be shown (pixels). */
export const MOST_PX = 1.5;
/** The most triangles, and the longest a finer one may be expected to take (ms). */
const MOST_TRIS = 3e6, MOST_MS = 90000;
/** The longest the finest mesh kept may take to follow the playhead, else the other does (ms). */
const SOON_MS = 90;

/** The longest a share's chunks are made for before the page may draw or answer (ms): a task over 50 is a
 *  long one (perf.mjs). */
const SLICE_MS = 8;

/** A legend colour ("#rrggbb") as GLSL. */
const glsl = (h) => `vec3(${[1, 3, 5].map((i) => (parseInt(h.slice(i, i + 2), 16) / 255).toFixed(5)).join(", ")})`;
const floats = (b) => new Float32Array(b.buffer, b.byteOffset, b.byteLength >> 2);

export class ExactMesh {
  /** `data`: exactJob's result's stock, tools, pieces (f32); `ops`: the uniform with the operations'
   *  colours; `engineOn(worker, cmd, ...)`; `workers`: their names; `idle()`: whether they may work
   *  (nothing is being planned); `shown(group)`: told of each finer one put in the view; `warm(mesh)`: (maybe async) a
   *  chunk's mesh put on the GPU before it is in the view, so that the frame it first appears in has nothing
   *  to upload. */
  constructor(THREE, { stock, tools, pieces }, ops, engineOn, workers, { idle = () => true, shown = () => {}, warm = () => {} } = {}) {
    this.THREE = THREE;
    this.idle = idle;
    this.shown = shown;
    this.warm = warm;
    this.data = { stock, tools, pieces };
    // (`jobs`: the workers' jobs not yet answered, when each began; `heldMs()`: how long the oldest has been out.
    // The CPU hand-off of the picture (exacttail.js) keeps off workers a long job holds)
    this.jobs = new Set();
    this.engineOn = (...a) => {
      const j = { at: performance.now() };
      this.jobs.add(j);
      return Promise.resolve(engineOn(...a)).finally(() => this.jobs.delete(j));
    };
    this.workers = workers;
    this.key = `mesh${ExactMesh.next++}`;
    this.group = new THREE.Group();
    this.group.visible = false;
    this.patch = new THREE.Group(); // (those kept for the playback)
    this.patch.visible = false;
    const { lo, hi } = stock;
    this.coarse = Math.max(0.4, Math.max(...[0, 1, 2].map((k) => hi[k] - lo[k])) / 300);
    // (grid, what it is cut up to, its chunks' meshes, ms a move as it has gone lately)
    const kept = (h, snaps) => {
      const g = new THREE.Group();
      this.patch.add(g);
      return { h, snaps, group: g, cut: null, meshes: null, perMove: 1, starts: [], batches: 0, chunks: 0, ms: [], bytes: 0 };
    };
    this.fine = kept(this.coarse / 4, 6);
    this.quick = kept(this.coarse / 2, 24);
    this.cut = null; // the segments' count the mesh shown is cut up to
    this.h = null; // its grid
    this.run = 0;
    this.log = []; // (each level: its grid, how long it took, its size; for the tests)
    const m = (this.material = new THREE.MeshStandardMaterial({ roughness: 0.55, metalness: 0.15 }));
    // (EVALUATION, the surface bake, gpu/bake.js: `bake`, set by whoever made this before its first draw, { on, lo,
    // hi } uniforms. on 1: the mesh in material left's colours, each vertex's distance to the part in aLeft (aLK:
    // overcut, past the part's ends), measured by the bake; on 3: plain, the uncut stock's colour (the bake not made
    // yet: nothing of the view's colours until they are, Mar 2026-12-25); on 2: in the Surface finish's, each vertex's scallop in
    // aF (aG: uncut, measured; not measured: material left's colour, as the exact picture's). The stock's own
    // shape whatever it is coloured by: a knurl's grooves, stock left standing, a step. Drawn so only once every
    // chunk has its values: see SurfaceBake.ready)
    this.bake = null;
    m.onBeforeCompile = (sh) => {
      sh.uniforms.exOps = ops;
      sh.vertexShader = "attribute float aOp;\nflat varying float vOp;\n" + sh.vertexShader.replace("void main() {", "void main() {\n\tvOp = aOp;");
      sh.fragmentShader = "uniform highp sampler2D exOps;\nflat varying float vOp;\n" + sh.fragmentShader.replace("#include <color_fragment>", "#include <color_fragment>\n\tdiffuseColor.rgb = texelFetch(exOps, ivec2(int(vOp + 0.5), 0), 0).rgb;");
      const bake = this.bake;
      if (!bake) return;
      Object.assign(sh.uniforms, { exBaked: bake.on, exBakedLo: bake.lo, exBakedHi: bake.hi });
      sh.vertexShader =
        "attribute float aLeft;\nattribute vec2 aLK;\nattribute float aF;\nattribute vec2 aG;\nvarying float vLeft;\nvarying vec2 vLK;\nvarying float vF;\nvarying vec2 vG;\n" +
        sh.vertexShader.replace("void main() {", "void main() {\n\tvLeft = aLeft;\n\tvLK = aLK;\n\tvF = aF;\n\tvG = aG;");
      sh.fragmentShader =
        "uniform int exBaked;\nuniform float exBakedLo;\nuniform float exBakedHi;\nvarying float vLeft;\nvarying vec2 vLK;\nvarying float vF;\nvarying vec2 vG;\n" +
        // (after the operation's colour is set, which it replaces: put before it, the first version's stock that
        // stands away came out in the operations' colours)
        sh.fragmentShader.replace(
          "texelFetch(exOps, ivec2(int(vOp + 0.5), 0), 0).rgb;",
          `texelFetch(exOps, ivec2(int(vOp + 0.5), 0), 0).rgb;
	if (exBaked > 0) {
		float ft = clamp((vLeft - exBakedLo) / max(1e-6, exBakedHi - exBakedLo), 0.0, 1.0) * 3.0;
		vec3 f0 = vec3(40.0, 60.0, 200.0) / 255.0, f1 = vec3(30.0, 190.0, 210.0) / 255.0, f2 = vec3(240.0, 210.0, 40.0) / 255.0, f3 = vec3(210.0, 40.0, 40.0) / 255.0;
		vec3 bc = ft < 1.0 ? mix(f0, f1, ft) : ft < 2.0 ? mix(f1, f2, ft - 1.0) : mix(f2, f3, ft - 2.0);
		if (vLK.y > 0.5) bc = texelFetch(exOps, ivec2(0, 0), 0).rgb;
		else if (vLK.x > 0.5) bc = vec3(1.0, 0.0, 1.0);
		else if (exBaked == 2 && vG.y > 0.5) {
			if (vG.x > 0.5) bc = ${glsl(FINISH_UNCUT_COLOR)};
			else {
				bc = ${glsl(FINISH_COLORS[5])};
				${[4, 3, 2, 1, 0].map((i) => `if (vF <= ${FINISH_BINS[i].toFixed(4)}) bc = ${glsl(FINISH_COLORS[i])};`).join("\n\t\t\t\t")}
			}
		}
		// (3: the bake of the view that is on not made yet: the stock in its plain colour, the uncut stock's)
		if (exBaked == 3) bc = texelFetch(exOps, ivec2(0, 0), 0).rgb;
		diffuseColor.rgb = bc;
	}`,
        );
    };
    m.customProgramCacheKey = () => (this.bake ? "marcam-exact-mesh-baked" : "marcam-exact-mesh");
  }

  /** Make it, cut up to `cut` segments (those of a setup before counted in): each finer one shown as
   *  it is done. Nothing while that one is being made, or is. */
  async build(cut) {
    if (this.wanted === cut) return;
    this.wanted = cut;
    const run = ++this.run;
    let h = this.coarse;
    let last = null;
    const LEVELS = 3;
    for (let level = 0; level < LEVELS; level++, h /= 2) {
      // (`__marcam.exactMeshMostMs`, for the tests: a machine busy with other work stops at the first grid else)
      if (last && (4 * last.triangles > MOST_TRIS || 4 * last.ms > (globalThis.__marcam?.exactMeshMostMs ?? MOST_MS))) break;
      const t0 = performance.now();
      // (for the surface bake's progress ring, gpu/bake.js: the grid being made, and how much of it)
      this.prog = { level, f: 0 };
      const r = await this.level(cut, h, run, level === LEVELS - 1).catch((e) => {
        if (run === this.run) console.warn("exact stock, mesh:", e.message);
        return null;
      });
      if (run !== this.run) return;
      // (a grid that failed: the one before it is the last there will be; none before it: `failed`, for the
      // surface bake's progress ring, which would wait for ever else)
      if (!r) {
        if (!last) this.failed = run;
        break;
      }
      last = { cut, h, ms: performance.now() - t0, ...r };
      this.log.push(last);
    }
    this.done = run;
  }

  /** A whole grid's mesh, and into the view. */
  async level(cut, h, run, foils) {
    const { engineOn, workers } = this;
    // (what is thinner than the grid on a finer one, in the last alone)
    const opts = { key: this.key, cut, h, foils };
    // (how many chunks there are: any worker's)
    // (asked of every worker at once: each makes its scene of the pieces at its first ask, and one after the other
    // the first worker's was waited for before the rest began theirs)
    const t0 = performance.now();
    const [first] = await Promise.all(workers.map((w) => this.ask(w, { ...opts, from: 0, to: 0 })));
    const askMs = performance.now() - t0;
    if (run !== this.run) return null;
    const n = first.chunks;
    const made = [];
    let next = 0, triangles = 0, vertices = 0, bytes = 0;
    await Promise.all(
      workers.map(async (w) => {
        // (as many at once as take about a seventh of a second: a playback is not kept waiting)
        let batch = 1;
        while (next < n && run === this.run) {
          if (!this.idle()) {
            await new Promise((z) => setTimeout(z, 250));
            continue;
          }
          const from = next, to = Math.min(n, from + batch);
          next = to;
          const t1 = performance.now();
          const r = await this.ask(w, { ...opts, from, to });
          batch = Math.max(1, Math.min(4, 2 * batch, Math.floor(((to - from) * 150) / Math.max(1, performance.now() - t1))));
          if (run !== this.run) return;
          if (this.prog) this.prog.f = Math.max(this.prog.f, to / n);
          const g = r.count ? this.geometry(r) : null;
          if (!g) continue;
          made.push(g);
          triangles += g.index.count / 3;
          vertices += g.attributes.position.count;
          for (const a of [...Object.values(g.attributes), g.index]) bytes += a.array.byteLength;
        }
      }),
    );
    if (run !== this.run) {
      for (const g of made) g.dispose();
      return null;
    }
    const t1 = performance.now();
    this.clear();
    for (const g of made) {
      const mesh = new this.THREE.Mesh(g, this.material);
      mesh.userData.exactMesh = true;
      this.group.add(mesh);
    }
    this.cut = cut;
    this.h = h;
    this.shown(this.group);
    return { chunks: n, triangles, vertices, bytes, askMs, showMs: performance.now() - t1 };
  }

  /** Whether any of it is in the view. */
  get seen() {
    return this.group.visible || this.patch.visible;
  }

  /** Of the two kept, the one nearest the playhead (the finest, as near). */
  get on() {
    const { fine, quick, patchWant: w } = this;
    if (fine.cut == null || quick.cut == null) return fine.cut == null ? quick : fine;
    return Math.abs(fine.cut - w) <= Math.abs(quick.cut - w) ? fine : quick;
  }
  get patchCut() {
    return this.on.cut;
  }
  get patchH() {
    return this.on.h;
  }

  /** The finer one given up while it is being made: its workers have the playback to follow. */
  hold() {
    if (this.wanted == null || this.done === this.run) return;
    this.run++;
    this.wanted = null;
  }

  /** How long the oldest job on the workers has been out, ms (0 when none). */
  heldMs() {
    let at = Infinity;
    for (const j of this.jobs) at = Math.min(at, j.at);
    return at === Infinity ? 0 : performance.now() - at;
  }

  /** Those kept moved to `cut`, as soon as they are where they were last asked to be. `running`: more to
   *  come. */
  async follow(cut, running = false) {
    this.patchWant = cut;
    this.running = running;
    if (this.following || this.gone) return;
    this.following = true;
    try {
      while (!this.gone) {
        const { fine, quick, patchWant: want } = this;
        if (fine.cut === want && quick.cut != null) break;
        // (where each goes on from: where it is, or a snapshot nearer)
        const near = (k) => Math.max(this.base, k.cut != null && k.cut <= want ? k.cut : this.base, ...k.starts.filter((c) => c <= want));
        const from = near(fine);
        // (how long the finest would take there; not made yet, the playback running: in between)
        const soon = fine.cut != null && (want - from) * fine.perMove <= SOON_MS;
        if (quick.cut !== want && !(soon && quick.cut != null)) {
          // (a share of the program at a time: where the playhead has gone meanwhile comes first)
          await this.patchTo(quick, Math.min(want, near(quick) + this.share));
          continue;
        }
        if (fine.cut == null && !this.allPrepared && !this.running) break;
        await this.patchTo(fine, soon ? want : Math.min(want, from + Math.max(100, Math.round((0.5 * SOON_MS) / fine.perMove))));
      }
    } catch (e) {
      console.warn("exact stock, mesh kept:", e.message);
      this.patchFailed = true;
    } finally {
      this.following = false;
    }
  }

  /** One of them told of as it is cut up to `cut`. */
  async patchTo(k, cut) {
    const t0 = performance.now();
    const of = this.workers.length;
    // (what a share told that is not in the view is lost: all of it asked for again)
    const parts = await Promise.all(
      this.workers.map((w, share) => this.ask(w, { key: this.key, h: k.h, share, of, to: cut, all: !k.meshes }, "exactPatch")),
    );
    if (this.gone) return;
    let chunks = 0;
    for (const [share, r] of parts.entries()) chunks += await this.take(k, share, r);
    if (this.gone) return;
    const ms = performance.now() - t0;
    const moves = k.cut == null || cut < k.cut ? 0 : cut - k.cut;
    // (a few moves' time is the asking's and a chunk's, not theirs)
    if (moves >= 50) k.perMove += 0.5 * (ms / moves - k.perMove);
    const first = k.cut == null;
    k.cut = cut;
    k.asked = t0; // (when: the playhead as it was then)
    k.batches++;
    k.chunks += chunks;
    k.ms.push(ms);
    if (k.ms.length > 400) k.ms.shift();
    this.refined = null;
    this.which();
    this.put?.(cut);
    if (first) this.shown(this.patch);
  }

  /** The finest one's chunks with a foil in them (thinner than the grid there) on a finer grid, one after
   *  the other in each worker, the playback stopped at `cut`: given up as soon as it is not. */
  async refine(cut) {
    if (this.refining || this.refined === cut || this.patchFailed) return;
    this.refining = true;
    const still = () => !this.gone && !this.following && !this.running && this.fine.cut === cut && this.patchWant === cut;
    const of = this.workers.length;
    const all = await Promise.all(
      this.workers.map(async (w, share) => {
        while (still()) {
          if (!this.idle()) {
            await new Promise((z) => setTimeout(z, 250));
            continue;
          }
          const r = await this.ask(w, { key: this.key, h: this.fine.h, share, of, refine: true }, "exactPatch");
          if (this.gone || r.fresh) return false;
          if (r.chunks.length) {
            await this.take(this.fine, share, r);
            this.put?.(cut);
          }
          if (!r.left) return still();
        }
        return false;
      }),
    ).catch((e) => console.warn("exact stock, mesh kept:", e.message));
    this.refining = false;
    if (all?.every((x) => x) && still()) this.refined = cut;
  }

  /** A share's chunks told of, in the place of those it told before: how many. A chunk at a time, each put
   *  on the GPU (`warm`) before it is in the view, the page let draw after every SLICE_MS of that: a share
   *  made whole in one task was 60 to 80 ms (and its first frame as long again in the upload). */
  take(k, share, r) {
    // (one at a time, each answer whole: a refine's chunks are never cut short, its worker counts them as given, and never land over a later patch's)
    const run = (this.takes = (this.takes || Promise.resolve()).then(() => this.takeNow(k, share, r)));
    this.takes = run.catch(() => {});
    return run;
  }

  async takeNow(k, share, r) {
    const made = (k.meshes ||= new Map());
    // (a fresh answer: this share's earlier chunks all given up, but only once the new ones are in, so that
    // the stock is never seen with a hole while they are made)
    const stale = r.fresh ? [...made].filter(([, mesh]) => mesh.userData.share === share) : [];
    if (r.fresh) k.starts = [];
    const pos = floats(r.pos);
    const nrm = new Int8Array(r.nrm.buffer, r.nrm.byteOffset, r.nrm.byteLength);
    const op = new Uint16Array(r.op.buffer, r.op.byteOffset, r.op.byteLength >> 1);
    const idx = new Uint32Array(r.idx.buffer, r.idx.byteOffset, r.idx.byteLength >> 2);
    let v = 0, i = 0, t0 = performance.now();
    for (const [n, c] of r.chunks.entries()) {
      const nv = r.counts[2 * n], ni = r.counts[2 * n + 1];
      if (this.gone) return 0;
      if (ni) {
        const g = this.buffers(pos.slice(3 * v, 3 * (v + nv)), nrm.slice(4 * v, 4 * (v + nv)), op.slice(v, v + nv), idx.subarray(i, i + ni));
        g.computeBoundingSphere();
        this.handOver(g);
        const mesh = new this.THREE.Mesh(g, this.material);
        mesh.userData.exactMesh = true;
        mesh.userData.share = share;
        await this.warm(mesh, () => !this.gone);
        if (this.gone) {
          g.dispose();
          return 0;
        }
        // (the old one given up and the new one in its place with nothing between)
        const was = made.get(c);
        if (was) this.drop(k, c, was);
        k.group.add(mesh);
        made.set(c, mesh);
      } else {
        const was = made.get(c);
        if (was) this.drop(k, c, was);
      }
      v += nv;
      i += ni;
      if (performance.now() - t0 > SLICE_MS) {
        await new Promise((z) => setTimeout(z, 0));
        t0 = performance.now();
      }
    }
    for (const [c, mesh] of stale) if (made.get(c) === mesh) this.drop(k, c, mesh);
    return r.chunks.length;
  }

  /** The one of them to be seen. */
  which() {
    for (const k of [this.fine, this.quick]) k.group.visible = k === this.on;
  }

  drop(k, c, mesh) {
    k.group.remove(mesh);
    mesh.geometry.dispose();
    k.meshes.delete(c);
  }

  /** Those kept made ready: at the playhead, and their snapshots up to `end`, a short step at a time when
   *  nothing else is asked of the workers. */
  async prepare(cut, from, end, running = false) {
    if (this.preparing || this.gone) return;
    this.preparing = true;
    this.base = from;
    this.share = Math.max(1, Math.ceil((end - from) / 24));
    const t0 = performance.now();
    await this.follow(cut, running);
    for (const k of [this.quick, this.fine]) {
      const STEPS = 48, each = Math.max(1, Math.round(STEPS / k.snaps));
      const t1 = performance.now();
      let busy = 0;
      for (let n = 1; n < STEPS && !this.gone && !this.patchFailed; n++) {
        while (!this.gone && (this.following || this.running || !this.idle())) await new Promise((z) => setTimeout(z, 50));
        const snap = Math.floor(from + ((end - from) * n) / STEPS);
        const of = this.workers.length, t2 = performance.now();
        // (one kept of so many: the next in the place of the last)
        const r = await Promise.all(this.workers.map((w, share) => this.ask(w, { key: this.key, h: k.h, share, of, snap, over: n % each !== 1 % each }, "exactPatch"))).catch((e) => console.warn("exact stock, mesh kept:", e.message));
        if (!r) break;
        busy += performance.now() - t2;
        k.bytes = r.reduce((s, q) => s + q.bytes, 0);
        if (n % each === 0) k.starts.push(snap);
      }
      k.perMove = busy / Math.max(1, end - from);
      k.readyMs = performance.now() - t1;
      if (k === this.quick) this.prepared = performance.now() - t0;
    }
    this.allPrepared = performance.now() - t0;
    // (the finest to the playhead)
    if (!this.gone && !this.patchFailed) this.follow(this.patchWant, this.running);
  }

  /** Whether the finest kept is there (nothing to follow). */
  caughtUp(cut) {
    return !!this.patchFailed || (!!this.allPrepared && this.fine.cut === cut);
  }

  /** Whether those kept may stand for the exact stock where a millimetre is `ppm` pixels: as the playback
   *  runs, as the other mesh; stopped, unless there is nothing else (`only`), only where 99 points of 100 are within a pixel until they have the
   *  finer grid where the stock is thin (see refine: further off on a knurl than `meshOff`). */
  patchFits(ppm, only = false) {
    if (this.patchCut == null || this.patchFailed) return false;
    return only || this.running || this.refined === this.patchCut ? meshOff(this.patchH) * ppm <= MOST_PX : 2.4 * this.patchH ** 2 * ppm <= 1;
  }

  /** A worker's chunks; the scene's pieces sent to it first, once. */
  async ask(w, opts, cmd = "exactMesh") {
    this.sent ||= new Set();
    const { stock, tools, pieces } = this.data;
    const bytes = () => new Uint8Array(pieces.buffer.slice(pieces.byteOffset, pieces.byteOffset + pieces.byteLength));
    if (!this.sent.has(w)) {
      this.sent.add(w);
      return (await this.engineOn(w, cmd, { ...opts, stock, tools }, bytes())).result;
    }
    const { result } = await this.engineOn(w, cmd, opts, new Uint8Array(0));
    // (another project's scene took its place there, or the worker is a new one)
    if (result.missing) return (await this.engineOn(w, cmd, { ...opts, stock, tools }, bytes())).result;
    return result;
  }

  /** The geometry of a worker's chunks, one behind the other. */
  geometry(r) {
    const { THREE } = this;
    const pos = floats(r.pos);
    const nrm = new Int8Array(r.nrm.buffer, r.nrm.byteOffset, r.nrm.byteLength);
    const op = new Uint16Array(r.op.buffer, r.op.byteOffset, r.op.byteLength >> 1);
    const g = this.buffers(pos, nrm, op, new Uint32Array(r.idx.buffer, r.idx.byteOffset, r.idx.byteLength >> 2));
    // (kept for the surface bake, which measures at them: the attributes' own arrays go once on the GPU)
    if (this.bake) g.userData.baked = { pos, nrm, op };
    const { lo, hi } = r;
    const box = (g.boundingBox = new THREE.Box3(new THREE.Vector3(...lo), new THREE.Vector3(...hi)));
    g.boundingSphere = box.getBoundingSphere(new THREE.Sphere());
    this.handOver(g);
    return g;
  }

  /** Its arrays kept on the GPU alone, once there. */
  handOver(g) {
    for (const a of [...Object.values(g.attributes), g.index])
      a.onUpload(function () {
        this.array = null;
      });
  }

  buffers(pos, nrm, op, i32) {
    const { THREE } = this;
    const g = new THREE.BufferGeometry();
    g.setAttribute("position", new THREE.BufferAttribute(pos, 3));
    g.setAttribute("normal", new THREE.BufferAttribute(nrm, 4, true));
    g.setAttribute("aOp", new THREE.BufferAttribute(op, 1));
    g.setIndex(new THREE.BufferAttribute(pos.length / 3 < 65536 ? Uint16Array.from(i32) : i32, 1));
    return g;
  }

  /** Whether it may stand for the exact stock, cut up to `cut`, where a millimetre is `ppm` pixels. */
  fits(cut, ppm) {
    return this.cut === cut && this.group.children.length > 0 && meshOff(this.h) * ppm <= MOST_PX;
  }

  clear() {
    for (const c of [...this.group.children]) {
      this.group.remove(c);
      c.geometry.dispose();
    }
  }

  dispose() {
    this.run++;
    this.gone = true;
    this.group.parent?.remove(this.group);
    this.patch.parent?.remove(this.patch);
    this.clear();
    for (const k of [this.fine, this.quick]) for (const [c, mesh] of k.meshes || []) this.drop(k, c, mesh);
    this.material.dispose();
  }
}
ExactMesh.next = 1;
