// Material left's slowest rays finished on the CPU (on by default, Mar 2026-12-24; off: `?cputail=0` in the page's
// address, or `globalThis.__marcam.exactCpuTail = false`; by itself only with 4 workers or more).
//
// After `after` resume rounds, when the rays still stopped number `max` or fewer, their pixels are read
// back, each one's ray is cast to the end by the engine (exact.rs, WebAssembly, in `workers` workers of
// their own: `exact_cast`), and the answer is written into the picture's targets in the form of a
// stopped ray's kept march (its piece, its colour piece, t and normal; the walk done), so the next
// resume round finishes it in one step of no work and draws it as any (the material left's distance
// to the part, the colour, the depth: the GPU's own, never the CPU's). A ray the CPU finds leaving the
// bar is written as nothing (w 0), as the GPU writes one.
//
//   globalThis.__marcam.exactCpuTail = false | true | { early: 400, hedge: 150, after: 1, max: 1200, workers: min(8, cores / 2), chunk: 12, ahead: 2, timeout: 3000 }
//
// Each worker has `ahead` chunks out, one being cast and the next queued in the worker: with one, it sat idle after each
// until the page's main thread, busy with the GPU's rounds, took its answer and sent the next (about 21 ms a chunk of 20 ms
// of work). A cast stopped (or done) has its queued chunks dropped in the worker before they begin (`castStop`,
// `CastTurns`), and a call of the mesh's that has come meanwhile goes before the next chunk.
// The workers are the mesh's (`mesh0` ...: one pool, one budget; a worker answers one call at a time, so a cast
// waits for the mesh chunk it is behind). The GPU's rounds go on while they cast, so the picture never waits for
// them: the answers are written, for the rays still stopped, at the first round's start after they come; a cast not
// back after `timeout`, or with the picture whole first, is stopped and dropped. Each holds the scene
// a second time, for casting (and its empty-cell grid).
//
// Left undone (the pure GPU's way goes on): the camera inside the stock (the near plane cuts it), a
// worker that fails, more live rays than `max`.

/** The mesh's workers' number too (machining.js): the same pool, one budget for both. */
export const poolSize = () => Math.max(1, Math.min(8, Math.floor((navigator.hardwareConcurrency || 2) / 2)));
export const tailOpts = () => {
  // (on unless the page's address says `cputail=0` (or off, false); the flag, when set, decides)
  const q = globalThis.location?.search?.match(/[?&]cputail=(\w+)/)?.[1];
  // (by itself only with 4 workers or more, 8 threads: measured with 4 and 8; fewer could take longer than the GPU's own rounds)
  const o = globalThis.__marcam?.exactCpuTail ?? (!(q === "0" || q === "off" || q === "false") && poolSize() >= 4);
  // (3 s at most for the CPU: its cast takes about half a second; the pure GPU's whole settle is about 6 s on a heavy part)
  return o ? { after: 1, max: 1200, workers: poolSize(), chunk: 12, ahead: 2, timeout: 3000, warmTimeout: 15000, early: 400, ...(o === true ? {} : o) } : null;
};

/** The pixels of `rt`'s second target (the points) in `rects` ([x, y, w, h] each) whose w says stopped. */
function livePixels(renderer, rt, rects) {
  const gl = renderer.getContext();
  const pv = gl.getParameter(gl.READ_FRAMEBUFFER_BINDING);
  gl.bindFramebuffer(gl.READ_FRAMEBUFFER, renderer.properties.get(rt).__webglFramebuffer);
  gl.readBuffer(gl.COLOR_ATTACHMENT1);
  const out = [];
  for (const [x, y, w, h] of rects) {
    const px = new Float32Array(w * h * 4);
    gl.readPixels(x, y, w, h, gl.RGBA, gl.FLOAT, px);
    for (let k = 0; k < w * h; k++) if (px[4 * k + 3] > 2.75) out.push([x + (k % w), y + Math.floor(k / w)]);
  }
  gl.readBuffer(gl.COLOR_ATTACHMENT0);
  gl.bindFramebuffer(gl.READ_FRAMEBUFFER, pv);
  return out;
}

/** The rays of `pixels` as the shader works them out (exact.js, `ndc` to `d`), and each one's `tb`. */
function raysOf(u, pixels) {
  const vp = u.exViewport, F = u.exRayF, X = u.exRayX, Y = u.exRayY, C = u.exCam, M = u.exMid;
  const ortho = u.exOrtho > 0.5;
  const rays = new Array(6 * pixels.length), tb = new Array(pixels.length);
  pixels.forEach(([px, py], i) => {
    const nx = ((px + 0.5 - vp.x) / vp.z) * 2 - 1, ny = ((py + 0.5 - vp.y) / vp.w) * 2 - 1;
    let o = [C.x, C.y, C.z];
    let d = [F.x, F.y, F.z];
    if (ortho) o = [C.x + nx * X.x + ny * Y.x, C.y + nx * X.y + ny * Y.y, C.z + nx * X.z + ny * Y.z];
    else d = [F.x + nx * X.x + ny * Y.x, F.y + nx * X.y + ny * Y.y, F.z + nx * X.z + ny * Y.z];
    const l = Math.hypot(...d);
    d = d.map((v) => v / l);
    tb[i] = (M.x - o[0]) * d[0] + (M.y - o[1]) * d[1] + (M.z - o[2]) * d[2];
    for (let k = 0; k < 3; k++) (rays[6 * i + k] = o[k]), (rays[6 * i + 3 + k] = d[k]);
  });
  return { rays, tb };
}

/** The uniforms the last resume draw of the job used (its pose), copied: the mesh's other draws change them. */
export const snapView = (u) => ({ exViewport: u.exViewport.value.clone(), exRayF: u.exRayF.value.clone(), exRayX: u.exRayX.value.clone(), exRayY: u.exRayY.value.clone(), exCam: u.exCam.value.clone(), exMid: u.exMid.value.clone(), exOrtho: u.exOrtho.value });

const inside = (u, stock) => {
  if (u.exOrtho > 0.5) return true; // (the orthographic near plane is far behind the camera: left to the GPU)
  const C = u.exCam, { lo, hi } = stock, m = 1;
  return C.x > lo[0] - m && C.x < hi[0] + m && C.y > lo[1] - m && C.y < hi[1] + m && C.z > lo[2] - m && C.z < hi[2] + m;
};

/** Writes `v` (4 floats) at pixel (x, y) of `tex`'s GL texture. */
function put(gl, tex, x, y, v) {
  gl.bindTexture(gl.TEXTURE_2D, tex);
  gl.texSubImage2D(gl.TEXTURE_2D, 0, x, y, 1, 1, gl.RGBA, gl.FLOAT, new Float32Array(v));
}

/** (in the worker, worker.js) The turns of the casts queued there: each begins in a task of its own, after the messages that
 *  came while the one before ran, so that a stop, or a call of the mesh's, is not held behind them. */
export class CastTurns {
  constructor() {
    this.stopped = 0;
    this.last = Promise.resolve();
  }

  /** The casts up to number `job` are not wanted any more. */
  stop(job) {
    this.stopped = Math.max(this.stopped, job);
  }

  /** A call of cast `job`: resolves at its turn, with whether it is still wanted. What it does then, it does at once (no
   *  await), so the next one's turn is asked for only after it. */
  turn(job) {
    const { port1, port2 } = (this.hop ||= new MessageChannel());
    const task = () => new Promise((go) => {
      port1.onmessage = go;
      port2.postMessage(0);
    });
    return (this.last = this.last.then(task).then(() => job > this.stopped));
  }
}

let casts = 0;
export class CpuTail {
  constructor(ex, engineOn) {
    this.ex = ex;
    this.engineOn = engineOn;
    this.key = `tail${Math.random().toString(36).slice(2)}`;
    this.sent = new Set();
    this.log = (globalThis.__marcam ||= {}).exactTailLog ||= [];
  }

  /** A worker's answer to `opts`, the scene sent to it first, once. */
  async ask(w, opts) {
    const { stock, tools, pieces } = this.ex.data;
    const bytes = () => new Uint8Array(pieces.buffer.slice(pieces.byteOffset, pieces.byteOffset + pieces.byteLength));
    const o = { key: this.key, ...opts };
    if (!this.sent.has(w)) {
      this.sent.add(w);
      return (await this.engineOn(w, "exactCast", { ...o, stock, tools }, bytes())).result;
    }
    const { result } = await this.engineOn(w, "exactCast", o, new Uint8Array(0));
    if (result.missing) return (await this.engineOn(w, "exactCast", { ...o, stock, tools }, bytes())).result;
    return result;
  }

  /** The workers given the scene (and its grid made) while the GPU's rounds go on. Tried twice at most; `warmed` once all have it. */
  warm(opts) {
    if (this.warming || (this.warmTries || 0) >= 2) return this.warming;
    this.warmTries = (this.warmTries || 0) + 1;
    const t0 = performance.now();
    const all = Promise.all(Array.from({ length: opts.workers }, (_, i) => this.ask(`mesh${i}`, { cut: 0, rays: [] })));
    const limit = new Promise((_, no) => setTimeout(() => no(new Error("warm-up timed out")), opts.warmTimeout ?? opts.timeout));
    this.warming = Promise.race([all, limit]).then(
      () => ((this.warmMs = performance.now() - t0), (this.warmed = true)),
      () => { this.warming = null; this.sent.clear(); },
    );
    return this.warming;
  }

  /** The cast of `ab` (as given to `cast`) not wanted any more: no chunk of it is sent, and those queued in the workers are
   *  dropped there. */
  stop(ab) {
    if (!ab || ab.stop) return;
    ab.stop = true;
    ab.drop?.();
  }

  /** Whether to hand over now (rays stopped at the start of a round, their tiles `rects`): the pixels, or null. */
  take(renderer, rt, rects, opts, snap) {
    // (the workers not given the scene yet: the GPU's rounds go on, never waited for it)
    if (!this.warmed || inside(snap, this.ex.data.stock)) return null;
    const t0 = performance.now();
    const pixels = livePixels(renderer, rt, rects);
    this.readMs = performance.now() - t0;
    this.lastLive = pixels.length;
    return pixels.length && pixels.length <= opts.max ? pixels : null;
  }

  /** The pixels' rays cast on the workers, chunk by chunk as each is free; resolves with the entry for the log. */
  async cast(pixels, cut, opts, u, ab = {}) {
    const t0 = performance.now();
    const { rays, tb } = raysOf(u, pixels);
    const t1 = performance.now();
    const hits = new Array(pixels.length);
    // (chunks: 0 waiting, 1 on a worker, 2 answered. A worker the mesh holds keeps its chunk until the mesh job is
    // done: a worker with nothing left does such a chunk too, so one that answers first counts, the rest dropped)
    // (few rays: fewer a chunk, so that every worker has some)
    const size = Math.min(opts.chunk, Math.ceil(pixels.length / (opts.workers * opts.ahead)));
    const n = Math.ceil(pixels.length / size);
    const st = new Array(n).fill(0), since = new Array(n).fill(0), tries = new Array(n).fill(0), by = new Array(n).fill(-1);
    let left = n, failed = null;
    // (no loop outlives the wait for it: a worker that died never answers, and its chunk, tried twice, is never free again)
    const dead = t1 + (opts.timeout ?? 15000) + 1000;
    const per = [];
    // (the calls out to each worker; those left as the cast ends are dropped in it before they begin)
    const job = ++casts, out = new Array(opts.workers).fill(0);
    ab.drop = () => out.forEach((k, i) => k && this.engineOn(`mesh${i}`, "castStop", job).catch(() => {}));
    await new Promise((resolve, reject) => {
      const work = async (i) => {
        let ms = 0, cnt = 0;
        while (left > 0 && !ab.stop && !failed && performance.now() < dead) {
          let c = st.indexOf(0);
          if (c < 0) {
            const now = performance.now();
            c = st.findIndex((x, k) => x === 1 && by[k] !== i && tries[k] < 2 && now - since[k] > (opts.hedge ?? 150));
            if (c < 0) {
              await new Promise((z) => setTimeout(z, 10));
              continue;
            }
          }
          st[c] = 1;
          tries[c]++;
          by[c] = i;
          out[i]++;
          since[c] = performance.now();
          const from = c * size, to = Math.min(pixels.length, from + size);
          let r;
          try {
            r = await this.ask(`mesh${i}`, { job, cut, rays: rays.slice(6 * from, 6 * to) });
          } catch (e) {
            r = { error: String(e) };
          }
          out[i]--;
          if (ab.stop || failed) break;
          // (the worker is at its next chunk only now: the time that one waited behind this is not held against it)
          for (let k = 0; k < n; k++) if (st[k] === 1 && by[k] === i) since[k] = performance.now();
          if (st[c] === 2) continue;
          if (r.error || !r.hits) {
            failed = failed || new Error(r.error || "no answer");
            ab.drop();
            reject(failed);
            return;
          }
          st[c] = 2;
          left--;
          ms += r.ms;
          cnt += to - from;
          ab.done = (ab.done || 0) + 1;
          for (let k = from; k < to; k++) hits[k] = Array.from(r.hits.slice(8 * (k - from), 8 * (k - from) + 8));
          if (!left) {
            ab.drop();
            resolve();
          }
        }
        per.push([cnt, Math.round(ms)]);
      };
      for (let a = 0; a < opts.ahead; a++) for (let i = 0; i < opts.workers; i++) work(i);
    });
    return { hits, tb, castMs: performance.now() - t1, prepMs: t1 - t0, per: per.slice() };
  }

  /** Which of `pixels` are still stopped in `rt` (their tiles `rects`): the keys "x,y" of those. */
  still(renderer, rt, rects, pixels) {
    const live = new Set(livePixels(renderer, rt, rects).map(([x, y]) => `${x},${y}`));
    return new Set(pixels.map(([x, y]) => `${x},${y}`).filter((k) => live.has(k)));
  }

  /** The answers written into `rt`'s targets as stopped rays' kept marches (see the header); with `only`, those
   *  pixels alone. */
  write(renderer, rt, pixels, { hits, tb }, only = null) {
    const gl = renderer.getContext();
    const was = gl.getParameter(gl.TEXTURE_BINDING_2D);
    const tex = rt.texture.map((t) => renderer.properties.get(t).__webglTexture);
    let miss = 0;
    pixels.forEach(([x, y], i) => {
      if (only && !only.has(`${x},${y}`)) return;
      const h = hits[i];
      if (!h[0]) {
        // (out of the bar: nothing, as a ray the GPU found leaving it is written)
        miss++;
        put(gl, tex[0], x, y, [0, 0, 0, 1]);
        put(gl, tex[1], x, y, [0, 0, 0, 0]);
        put(gl, tex[2], x, y, [0, 0, 0, 0]);
        return;
      }
      const piece = h[2], colour = h[3] >= 0 ? h[3] : piece;
      put(gl, tex[0], x, y, [piece, 2, colour >= 0 ? 4 + colour : 0, 1]);
      put(gl, tex[1], x, y, [-1, 0, 0, 3]);
      put(gl, tex[2], x, y, [h[4], h[5], h[6], h[1] - tb[i]]);
    });
    gl.bindTexture(gl.TEXTURE_2D, was);
    renderer.state.reset();
    return miss;
  }
}
