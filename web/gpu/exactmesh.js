// The exact stock (exact.js) as triangles, drawn while the view moves: made of the same pieces by the
// engine (exact_mesh.rs) in workers of its own, a chunk at a time, coarse first and finer as it goes,
// and drawn by the GPU as any mesh is. The view at rest is the exact one, a ray a pixel.

/** How far off the exact surface the mesh of an `h` mm grid is (mm; 99 points of 100 are nearer). */
export const meshOff = (h) => 0.3 * h * h;
/** The most of that on the screen for the mesh to be shown (pixels). */
export const MOST_PX = 1.5;
/** The most triangles, and the longest a finer one may be expected to take (ms). */
const MOST_TRIS = 3e6, MOST_MS = 90000;

const floats = (b) => new Float32Array(b.buffer, b.byteOffset, b.byteLength >> 2);

export class ExactMesh {
  /** `data`: exactJob's result's stock, tools, pieces (f32); `ops`: the uniform with the operations'
   *  colours; `engineOn(worker, cmd, ...)`; `workers`: their names; `idle()`: whether they may work
   *  (nothing is being planned); `shown(group)`: told of each finer one put in the view. */
  constructor(THREE, { stock, tools, pieces }, ops, engineOn, workers, { idle = () => true, shown = () => {} } = {}) {
    this.THREE = THREE;
    this.idle = idle;
    this.shown = shown;
    this.data = { stock, tools, pieces };
    this.engineOn = engineOn;
    this.workers = workers;
    this.key = `mesh${ExactMesh.next++}`;
    this.group = new THREE.Group();
    this.group.visible = false;
    this.cut = null; // the segments' count the mesh shown is cut up to
    this.h = null; // its grid
    this.run = 0;
    this.log = []; // (each level: its grid, how long it took, its size; for the tests)
    const m = (this.material = new THREE.MeshStandardMaterial({ roughness: 0.55, metalness: 0.15 }));
    m.onBeforeCompile = (sh) => {
      sh.uniforms.exOps = ops;
      sh.vertexShader = "attribute float aOp;\nflat varying float vOp;\n" + sh.vertexShader.replace("void main() {", "void main() {\n\tvOp = aOp;");
      sh.fragmentShader = "uniform highp sampler2D exOps;\nflat varying float vOp;\n" + sh.fragmentShader.replace("#include <color_fragment>", "#include <color_fragment>\n\tdiffuseColor.rgb = texelFetch(exOps, ivec2(int(vOp + 0.5), 0), 0).rgb;");
    };
    m.customProgramCacheKey = () => "marcam-exact-mesh";
  }

  /** Make it, cut up to `cut` segments (those of a setup before counted in): each finer one shown as
   *  it is done. Nothing while that one is being made, or is. */
  async build(cut) {
    if (this.wanted === cut) return;
    this.wanted = cut;
    const run = ++this.run;
    const { lo, hi } = this.data.stock;
    const size = Math.max(...[0, 1, 2].map((k) => hi[k] - lo[k]));
    let h = Math.max(0.4, size / 300);
    let last = null;
    const LEVELS = 3;
    for (let level = 0; level < LEVELS; level++, h /= 2) {
      if (last && (4 * last.triangles > MOST_TRIS || 4 * last.ms > MOST_MS)) break;
      const t0 = performance.now();
      const r = await this.level(cut, h, run, level === LEVELS - 1).catch((e) => {
        if (run === this.run) console.warn("exact stock, mesh:", e.message);
        return null;
      });
      if (!r || run !== this.run) return;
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
    const first = await this.ask(workers[0], { ...opts, from: 0, to: 0 });
    if (run !== this.run) return null;
    const n = first.chunks;
    const made = [];
    let next = 0, triangles = 0, vertices = 0, bytes = 0;
    const batch = Math.max(1, Math.min(8, Math.ceil(n / (12 * workers.length))));
    await Promise.all(
      workers.map(async (w) => {
        while (next < n && run === this.run) {
          if (!this.idle()) {
            await new Promise((z) => setTimeout(z, 250));
            continue;
          }
          const from = next, to = Math.min(n, from + batch);
          next = to;
          const r = await this.ask(w, { ...opts, from, to });
          if (run !== this.run) return;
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
    return { chunks: n, triangles, vertices, bytes, showMs: performance.now() - t1 };
  }

  /** A worker's chunks; the scene's pieces sent to it first, once. */
  async ask(w, opts) {
    this.sent ||= new Set();
    const { stock, tools, pieces } = this.data;
    const bytes = () => new Uint8Array(pieces.buffer.slice(pieces.byteOffset, pieces.byteOffset + pieces.byteLength));
    if (!this.sent.has(w)) {
      this.sent.add(w);
      return (await this.engineOn(w, "exactMesh", { ...opts, stock, tools }, bytes())).result;
    }
    const { result } = await this.engineOn(w, "exactMesh", opts, new Uint8Array(0));
    // (another project's scene took its place there, or the worker is a new one)
    if (result.missing) return (await this.engineOn(w, "exactMesh", { ...opts, stock, tools }, bytes())).result;
    return result;
  }

  /** The geometry of a worker's chunks, one behind the other. */
  geometry(r) {
    const { THREE } = this;
    const pos = floats(r.pos);
    const nrm = new Int8Array(r.nrm.buffer, r.nrm.byteOffset, r.nrm.byteLength);
    const op = new Uint16Array(r.op.buffer, r.op.byteOffset, r.op.byteLength >> 1);
    const i32 = new Uint32Array(r.idx.buffer, r.idx.byteOffset, r.idx.byteLength >> 2);
    const g = new THREE.BufferGeometry();
    g.setAttribute("position", new THREE.BufferAttribute(pos, 3));
    g.setAttribute("normal", new THREE.BufferAttribute(nrm, 4, true));
    g.setAttribute("aOp", new THREE.BufferAttribute(op, 1));
    g.setIndex(new THREE.BufferAttribute(pos.length / 3 < 65536 ? Uint16Array.from(i32) : i32, 1));
    // (kept on the GPU alone, once there)
    for (const a of [...Object.values(g.attributes), g.index])
      a.onUpload(function () {
        this.array = null;
      });
    const { lo, hi } = r;
    const box = (g.boundingBox = new THREE.Box3(new THREE.Vector3(...lo), new THREE.Vector3(...hi)));
    g.boundingSphere = box.getBoundingSphere(new THREE.Sphere());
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
    this.group.parent?.remove(this.group);
    this.clear();
    this.material.dispose();
  }
}
ExactMesh.next = 1;
