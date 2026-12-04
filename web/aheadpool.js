// (Mar: "more cores") one plan shared by several workers, each its own engine, in step
// (marcam::prefetch::Pool): the planner and its helpers all plan the same project; at each set
// of pieces asked ahead every one asks its share, posts its answers to the page and waits; the
// page hands every one all the answers (through a SharedArrayBuffer, the waiting worker can
// read no message) and each plans on. Needs the page cross-origin isolated (SharedArrayBuffer).
//
// The same code in the browser and in Node (perf-assessment's measurements).

/** Bytes handed over at a time. */
const CHUNK = 4 << 20;
/** The header: [0] state (0 empty, 1 a chunk ready), [1] the chunk's length, [2] all the
 *  answers' length. */
const HEAD = 16;

/** A worker's mailbox: made by the page, handed to the worker with each pooled call. */
export function mailbox() {
  return new SharedArrayBuffer(HEAD + CHUNK);
}

/** (in the worker) `mine` (this engine's answers of `stage`) posted with `post`, then every
 *  engine's read from `box` as the page writes them: the engine's `onAhead`. */
export function waitForAll(box, stage, mine, post) {
  const ctl = new Int32Array(box, 0, HEAD / 4);
  const data = new Uint8Array(box, HEAD);
  post({ stage, bytes: mine });
  let all = null;
  let got = 0;
  for (;;) {
    Atomics.wait(ctl, 0, 0);
    const n = ctl[1];
    const total = ctl[2];
    all ||= new Uint8Array(total);
    all.set(data.subarray(0, n), got);
    got += n;
    Atomics.store(ctl, 0, 0);
    Atomics.notify(ctl, 0);
    if (got >= total) return all;
  }
}

/** (on the page) `bytes` written into `box` a chunk at a time, each once the worker has read
 *  the one before. */
async function hand(box, bytes) {
  const ctl = new Int32Array(box, 0, HEAD / 4);
  const data = new Uint8Array(box, HEAD);
  let at = 0;
  do {
    while (Atomics.load(ctl, 0) !== 0) {
      const w = Atomics.waitAsync(ctl, 0, 1);
      if (w.async) await w.value;
    }
    const n = Math.min(CHUNK, bytes.length - at);
    data.set(bytes.subarray(at, at + n));
    ctl[1] = n;
    ctl[2] = bytes.length;
    at += n;
    Atomics.store(ctl, 0, 1);
    Atomics.notify(ctl, 0);
  } while (at < bytes.length);
}

/** One plan in step: `n` engines, 0 the planner. Each engine's set of answers given with
 *  [`StepPlan.arrived`] (its mailbox at hand); [`StepPlan.done`] when its call returns.
 *
 *  Who waits for whom: the planner's peers (at first every helper) are waited for at each set
 *  the planner reaches; a helper that reaches another set (its plans kept from before differ:
 *  out of step) stops being a peer, and like any helper not a peer is handed only its own
 *  answers at once. With the planner done, every helper is. No one waits on a worker that will
 *  not come: the planner moves on once each peer has reached the planner's set or ended. */
export class StepPlan {
  constructor(boxes) {
    this.boxes = boxes;
    this.n = boxes.length;
    this.peers = new Set(boxes.map((_, i) => i).slice(1));
    this.waiting = new Map(); // engine -> {stage, bytes}
    this.ended = new Set();
    this.stats = { sets: 0, inStep: 0, alone: 0, bytes: 0, waitedMs: 0 };
    this.since = null;
  }

  arrived(i, stage, bytes) {
    this.waiting.set(i, { stage, bytes });
    if (i === 0) this.since = performance.now();
    this.settle();
  }

  done(i) {
    this.ended.add(i);
    this.waiting.delete(i);
    this.peers.delete(i);
    this.settle();
  }

  /** Every engine waiting: ended. */
  end() {
    for (let i = 0; i < this.n; i++) this.done(i);
  }

  release(group) {
    const parts = group.map((i) => this.waiting.get(i).bytes);
    const all = new Uint8Array(parts.reduce((k, p) => k + p.length, 0));
    let o = 0;
    for (const p of parts) (all.set(p, o), (o += p.length));
    for (const i of group) {
      this.waiting.delete(i);
      hand(this.boxes[i], all);
    }
    return all;
  }

  settle() {
    const planner = this.waiting.get(0);
    for (const [i, w] of [...this.waiting]) {
      if (i === 0) continue;
      if (!this.peers.has(i)) {
        this.stats.alone++;
        this.release([i]);
      } else if (planner && w.stage !== planner.stage) {
        // (out of step: no longer waited for)
        this.peers.delete(i);
        this.stats.alone++;
        this.release([i]);
      } else if (!planner && this.ended.has(0)) {
        this.release([i]);
      }
    }
    if (!planner) return;
    for (const p of this.peers) if (!this.waiting.has(p)) return;
    const group = [0, ...this.peers];
    this.stats.sets++;
    this.stats.inStep += this.peers.size;
    this.stats.waitedMs += performance.now() - this.since;
    this.stats.bytes += this.release(group).length;
  }
}
