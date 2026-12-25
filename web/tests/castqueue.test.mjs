// The CPU hand-off's queue (gpu/exacttail.js) in the app's own worker.js, in Node's worker threads (castqueue_worker.mjs: no
// GPU, the engine made up): two chunks out to a worker at most, every ray answered; a cast stopped has its queued chunks
// dropped in the workers before they begin; a call of the mesh's goes before the next queued chunk; a held worker's chunks
// are done by another, and none a second time for having waited its turn; an error ends the cast.
import { Worker } from "node:worker_threads";
import { CpuTail, tailOpts } from "../gpu/exacttail.js";

let bad = 0;
const check = (name, ok, detail = "") => {
  console.log(`${ok ? "PASS" : "FAIL"}  ${name}${detail ? `  (${detail})` : ""}`);
  if (!ok) bad++;
};
const sleep = (ms) => new Promise((z) => setTimeout(z, ms));
const within = (p, ms) => Promise.race([p, sleep(ms).then(() => null)]);

/** `n` workers, a chunk cast in `ms`. `log`: [worker, "cast" | "mesh" | "stop"] as each begins; `on(what)`: called then; `most`:
 *  the most casts out to one worker at once. */
async function pool(n, ms) {
  const P = { log: [], on: () => {}, out: {}, most: 0, sent: 0 };
  const ws = {}, wait = new Map();
  let id = 0;
  const start = (w) => {
    const k = (ws[w] = new Worker(new URL("./castqueue_worker.mjs", import.meta.url)));
    k.on("message", (d) => {
      if (d.begun) return P.log.push([w, d.begun]), P.on(d.begun, w);
      const go = wait.get(d.id);
      wait.delete(d.id);
      d.ok ? go[0]({ result: d.result }) : go[1](new Error(d.error));
    });
    return k;
  };
  P.engineOn = (w, cmd, ...args) => {
    const cast = cmd === "exactCast" ? 1 : 0;
    P.sent += cast;
    P.most = Math.max(P.most, (P.out[w] = (P.out[w] || 0) + cast));
    return new Promise((...go) => {
      wait.set(++id, go);
      (ws[w] ||= start(w)).postMessage({ id, cmd, args });
    }).finally(() => (P.out[w] -= cast));
  };
  P.tail = new CpuTail({ data: { stock: {}, tools: [], pieces: new Float32Array(4) } }, P.engineOn);
  P.names = Array.from({ length: n }, (_, i) => `mesh${i}`);
  P.set = (o, names = P.names) => Promise.all(names.map((w) => P.engineOn(w, "set", o)));
  P.count = (what, w) => P.log.filter((l) => l[1] === what && (!w || l[0] === w)).length;
  /** Resolves as the `k`th `what` begins. */
  P.when = (what, k = 1) => new Promise((go) => { P.on = () => P.count(what) >= k && go(); });
  P.end = () => Promise.all(Object.values(ws).map((k) => k.terminate()));
  // (started, and given the scene, as `warm` does)
  await P.set({ ms });
  for (const w of P.names) P.tail.sent.add(w);
  return P;
}
const V = (x, y, z) => ({ x, y, z });
const u = { exViewport: { x: 0, y: 0, z: 10, w: 10 }, exRayF: V(0, 0, 1), exRayX: V(1, 0, 0), exRayY: V(0, 1, 0), exCam: V(0, 0, 0), exMid: V(0, 0, 5), exOrtho: 1 };
const pixels = (chunks) => Array.from({ length: 12 * chunks }, (_, i) => [i, 0]);
const whole = (r, chunks) => r?.hits.length === 12 * chunks && r.hits.every((h) => h?.length === 8);

globalThis.__marcam = { exactCpuTail: true };
const def = tailOpts();
check("the setting: 12 rays a chunk, one queued behind the one being cast", def.chunk === 12 && def.ahead === 2, `chunk ${def.chunk}, ahead ${def.ahead}`);
const cast = (P, chunks, o, ab = {}) => P.tail.cast(pixels(chunks), 9, { ...def, workers: P.names.length, hedge: 1e9, timeout: 20000, ...o }, u, ab);

{
  const P = await pool(4, 5);
  const r = await within(cast(P, 60), 15000);
  check("every ray answered", whole(r, 60));
  check("two chunks out to a worker, never more", P.most === 2, `${P.most}`);
  check("each chunk cast once", P.count("cast") === 60, `${P.count("cast")}`);
  P.sent = 0;
  const few = await within(cast(P, 38 / 12), 15000);
  check("few rays: spread over all the workers, not 12 to the first ones", whole(few, 38 / 12) && P.sent === 8, `38 rays, ${P.sent} chunks`);
  await P.end();
}
{
  // (stopped as a chunk begins, 150 ms before the next would)
  const P = await pool(1, 150), ab = {};
  const second = P.when("cast", 2);
  cast(P, 20, {}, ab);
  await second;
  P.tail.stop(ab);
  await sleep(600);
  check("a cast stopped: the chunk queued in the worker is never begun", P.count("cast") === 2, `${P.count("cast")} begun, stopped as the second did`);
  const r = await within(cast(P, 3), 15000);
  check("the next cast is not stopped with it", whole(r, 3));
  await P.end();
}
{
  const P = await pool(1, 150), ab = {};
  const first = P.when("cast");
  cast(P, 20, {}, ab);
  await first;
  await P.engineOn("mesh0", "exactMesh", {});
  const order = P.log.map((l) => l[1]).join(" ");
  check("a mesh call sent while a chunk is cast goes before the queued one", order.startsWith("cast mesh"), order);
  P.tail.stop(ab);
  await P.end();
}
{
  // (worker 0 at a long mesh job: its two chunks done by worker 1)
  const P = await pool(2, 5);
  const held = P.engineOn("mesh0", "exactMesh", { ms: 1500 });
  const r = await within(cast(P, 20, { hedge: 50 }), 1300);
  check("a held worker's chunks are done by another", whole(r, 20));
  await held;
  await sleep(300);
  check("and never begun in the held one once it is free", P.count("cast", "mesh0") === 0, `${P.count("cast", "mesh0")}`);
  await P.end();
}
{
  const P = await pool(1, 200);
  await within(cast(P, 2, { hedge: 20 }), 15000);
  check("a worker never casts its own chunk a second time", P.sent === 2, `${P.sent} sent`);
  await P.end();
}
{
  // (five rays, three chunks of two, two workers: the third begins 200 ms after it is sent, done at 400)
  const P = await pool(2, 200);
  await within(cast(P, 5 / 12, { hedge: 300 }), 15000);
  check("a chunk that waited its turn is not taken for a held one", P.sent === 3, `${P.sent} sent`);
  await P.end();
}
{
  const P = await pool(4, 400);
  await P.set({ fail: true, ms: 20 }, ["mesh1"]);
  const e = await within(cast(P, 60).then(() => "done", (x) => x.message), 15000);
  check("a worker's error ends the cast", /broken$/.test(e), `${e}`);
  // (the failed one's own next chunk may begin before the page has heard of it; the others at their first, or yet to begin it)
  const each = () => ["mesh0", "mesh2", "mesh3"].map((w) => P.count("cast", w));
  await sleep(1000);
  check("nothing queued in the others is begun after it", each().every((k) => k <= 1), `${each()}`);
  check("each worker told once", P.count("stop") <= 4 && P.count("stop") >= 3, `${P.count("stop")}`);
  await P.end();
}
console.log(bad ? `${bad} failed` : "all passed");
process.exit(bad ? 1 : 0);
