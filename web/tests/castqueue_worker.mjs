// castqueue.test.mjs's worker: the app's own worker.js in a Node worker thread, its engine made up (a chunk is cast in
// `ms`, set by the test's `set` call). Each call is told of as it begins ({ begun }) and each castStop as it comes.
import { register } from "node:module";
import { parentPort } from "node:worker_threads";

const engine = `
const hold = (ms) => { for (const end = performance.now() + ms; performance.now() < end; ); };
let ms = 1, fail = false;
export const load = async () => ({
  set: (o) => ({ ms, fail } = { ms, fail, ...o }),
  exactCast: (o) => {
    self.postMessage({ begun: "cast", job: o.job, ray: o.rays[0] });
    hold(ms);
    return fail ? { error: "broken" } : { hits: new Array((o.rays.length / 6) * 8).fill(1), ms };
  },
  exactMesh: (o) => {
    self.postMessage({ begun: "mesh" });
    hold(o.ms || 1);
    return {};
  },
});`;
const hook = `
export const resolve = (s, c, next) => (s === "./pkg/marcam.js" ? { url: ${JSON.stringify("data:text/javascript," + encodeURIComponent(engine))}, shortCircuit: true } : next(s, c));`;
register("data:text/javascript," + encodeURIComponent(hook));
globalThis.self = globalThis;
// (a browser gives each message a task of its own, in the order they came; Node empties a port in one go, messages sent meanwhile
// and all, before it looks at the next port: a channel to the worker itself is made of setImmediate, a turn of the loop each)
globalThis.MessageChannel = class {
  port1 = { onmessage: null };
  port2 = { postMessage: (data) => setImmediate(() => this.port1.onmessage?.({ data })) };
};
self.postMessage = (m, t) => parentPort.postMessage(m, t);
await import("../worker.js");
parentPort.on("message", (data) => {
  if (data.cmd === "castStop") self.postMessage({ begun: "stop" });
  self.onmessage({ data });
});
