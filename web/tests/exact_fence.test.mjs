// The exact stock's moving frames never put more on the GPU than one batch (no GPU here: a fake
// one, whose fences are done when its time is): bands over frames, the next only when the last is
// done, fewer rows when they take long, the stale ones dropped, and frames keep coming.
import { ExactStock } from "../gpu/exact.js";

let bad = 0;
const check = (name, ok, detail = "") => {
  console.log(`${ok ? "PASS" : "FAIL"}  ${name}${detail ? `  (${detail})` : ""}`);
  if (!ok) bad++;
};

/** A view of 600 rows, `cost(row)` ms each on the GPU; the camera turning while `turns(frame)`. */
function run(cost, frames, turns) {
  let now = 1000, busyUntil = 0;
  const log = { outstanding: 0, most: 0, draws: [], shown: [], begun: 0, waited: 0 };
  const gl = {
    SYNC_STATUS: 1, SIGNALED: 2, SYNC_GPU_COMMANDS_COMPLETE: 3,
    fenceSync: () => { log.outstanding++; log.most = Math.max(log.most, log.outstanding); return { at: busyUntil }; },
    getSyncParameter: (f) => (now >= f.at ? 2 : 0),
    deleteSync: () => { log.outstanding--; },
    flush() {},
    clientWaitSync: () => { log.waited++; },
  };
  const renderer = { getContext: () => gl, getDrawingBufferSize: () => ({ x: 800, y: 600, clone: () => ({ x: 800, y: 600 }) }), getRenderTarget: () => null, setRenderTarget() {}, autoClear: true };
  const V = () => ({ clone: V, copy() {}, value: 0 });
  const m = (e) => ({ elements: e, clone: () => m(e), copy() {} });
  const cam = { matrixWorld: m([0]), matrixWorldInverse: m([0]), projectionMatrix: m([1]), updateMatrixWorld() {} };
  const work = { matrixWorld: m([1]), updateWorldMatrix() {} };
  const ex = Object.create(ExactStock.prototype);
  const q = (value) => ({ value });
  Object.assign(ex, {
    uniforms: { exLeftR: q(2), exCut: q(10), exReuse: q(0), exBgOn: q(0), exDirtyLo: q(V()), exDirtyHi: q(V()), exReuseColor: q(0), exReuseDepth: q(0), exReusePos: q(0), exMVP: q({ copy() {} }), exWorkMax: q(20000) },
    mesh: { matrix: m([1]), matrixWorld: m([1]) }, splatRt: { texture: [0, 0], depthTexture: 0 }, prev: { cut: 10, rt: { width: 800, height: 600 } }, prevExact: true, segBoxes: null, THREE: { Vector2: class {} }, _size: {},
    lights() {}, relight() {}, withPose: (c, f) => f(), movesBox: () => [[1, 1, 1], [-1, -1, -1]], screenShare: () => 0, setDirty() {}, barRect: () => [0, 0, 800, 600], runJob() { throw new Error("no job asked for"); },
    castHoles(r, c, rt, size, points, y0, y1) {
      let ms = 0;
      for (let y = y0; y < y1; y++) ms += cost(y);
      busyUntil = Math.max(busyUntil, now) + ms;
      log.draws.push(ms);
    },
    show() { log.shown.push(now); this.prev = { cut: 10, rt: { width: 800, height: 600 } }; },
    reproject() {
      log.begun++;
      this.mv = { vals: this.vals, at: now, rt: {}, cut: 10, y0: 0, y1: 600, y: 0, bgOn: 0, mvp: {}, size: { x: 800, y: 600 }, dirty: [V(), V()], pose: {} };
      this.moveBands(renderer, cam, now);
    },
  });
  ex.vals = [0, 1, 1];
  ex.fixed = "800,600,2";
  const real = performance.now;
  performance.now = () => now;
  let still = 0;
  try {
    for (let f = 0; f < frames; f++) {
      if (turns(f)) cam.matrixWorld = m([f + 1]);
      // (the moving frame's stopped rays resumed before it is shown: exact_same and usereye's, on a
      // real GPU; here the bands' batches only)
      globalThis.__marcam = { exactNoRefine: true, exactMoveWork: 0 };
      ex.step(renderer, cam, {}, work);
      if (!turns(f)) still++;
      now += 1000 / 60;
    }
  } finally {
    performance.now = real;
  }
  return { ...log, ex, still };
}

const turning = () => true;
// cheap: a frame each tick or two
let r = run(() => 0.005, 240, turning);
check("cheap pixels: one batch at a time, a frame shown at least every third tick", r.most === 1 && r.shown.length >= 80, `${r.shown.length} of 240`);
// dear: 1.5 ms a row, 0.9 s a frame
r = run(() => 1.5, 1200, turning);
check("dear pixels: never more than one batch on the GPU", r.most === 1 && r.waited === 0, JSON.stringify({ most: r.most }));
const late = r.draws.slice(20);
check("a batch settles to a few frames' time", Math.max(...late) < 110, `most ${Math.max(...late).toFixed(0)} ms, the first ${r.draws[0]} ms`);
check("turning all the while, frames keep coming", r.shown.length >= 8, `${r.shown.length} in 20 s, ${r.ex.dropped || 0} dropped`);
// far dearer in the middle (the stock): the rows grown over the background come down
r = run((y) => (y > 250 && y < 350 ? 8 : 0.001), 1200, turning);
check("rows far dearer in one place: one batch, the worst under three tenths of a second, frames still coming", r.most === 1 && Math.max(...r.draws) < 300 && r.shown.length >= 5, JSON.stringify({ worst: Math.round(Math.max(...r.draws)), shown: r.shown.length }));
// stopped: the frame in flight ends, one for where the view stopped follows, and no more
r = run(() => 0.3, 400, (f) => f < 60);
const begun = r.begun;
check("come to rest: the last frame is of where it stopped, then none more", !r.ex.mv && !r.ex.moveAgain && r.most === 1 && begun < 90, JSON.stringify({ begun, shown: r.shown.length }));
console.log(bad ? `${bad} FAILED` : "ALL PASS");
process.exit(bad ? 1 : 0);
