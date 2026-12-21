// The GPUs shared with the llm-server (llm_share.mjs, gpu_guard.mjs), against a stand-in server: no browser,
// no GPU, no llm-server.
//   node web/tests/llm_share.test.mjs
import { spawn } from "node:child_process";
import { mkdtempSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { llmOverlapped, vramShort, waitForLlm, watchLlm } from "./llm_share.mjs";

let failed = 0;
const check = (name, ok, detail = "") => {
  if (!ok) failed++;
  console.log(`${ok ? "ok  " : "FAIL"}  ${name}${ok ? "" : `  (${detail})`}`);
};
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const state = { busy: false, task: 1, code: 200 };
const server = createServer((q, r) => {
  r.writeHead(q.url === "/slots" ? state.code : 404, { "content-type": "application/json" });
  r.end(JSON.stringify([{ id: 0, is_processing: state.busy, id_task: state.task }, { id: 1, is_processing: false, id_task: 7 }]));
});
await new Promise((r) => server.listen(0, "127.0.0.1", r));
const url = `http://127.0.0.1:${server.address().port}`;
const quick = { url, idleS: 0.2, waitS: 3, everyMs: 30, say: () => {} };

check("no server set: nothing waited for", (await waitForLlm({ ...quick, url: "" })) === "none");
check("idle: goes on", (await waitForLlm(quick)) === "idle");
state.busy = true;
setTimeout(() => (state.busy = false), 500);
let t0 = Date.now();
check("busy, then idle: waited for", (await waitForLlm(quick)) === "idle" && Date.now() - t0 >= 650, `${Date.now() - t0} ms`);
// (a job begun and ended between two looks: only its number shows it)
const tick = setInterval(() => state.task++, 60);
check("short jobs one after another are not idle", (await waitForLlm({ ...quick, waitS: 0.8 })) === "busy");
clearInterval(tick);
state.busy = true;
check("busy past the limit: goes on, said", (await waitForLlm({ ...quick, waitS: 0.3 })) === "busy");
state.busy = false;
state.code = 501;
check("a page that can't be read: goes on", (await waitForLlm(quick)) === "unreadable");
state.code = 200;

await watchLlm({ url, everyMs: 30 });
await sleep(100);
check("watched, nothing generated", (await llmOverlapped()) === false);
state.task++;
check("watched, a short job seen by its number", (await llmOverlapped()) === true);

check("enough memory", (await vramShort({ free: async () => 2000, need: 1024 })) === null);
let mb = 500;
check("memory given back a moment later", (await vramShort({ free: async () => (mb += 300), need: 1024, everyMs: 1 })) === null);
check("too little memory: said", /500 MiB free, 1024 wanted/.test(await vramShort({ free: async () => 500, need: 1024, tries: 2, everyMs: 1 })));
check("no nvidia-smi: not looked at", (await vramShort({ free: async () => null })) === null);

// a timing test's end, in a process of its own
const dir = mkdtempSync(join(tmpdir(), "marcam-llm-"));
const guard = pathToFileURL(join(dirname(fileURLToPath(import.meta.url)), "gpu_guard.mjs")).href;
writeFileSync(join(dir, "t.mjs"), `import { gpuGuard, endTiming } from ${JSON.stringify(guard)};
await gpuGuard();
console.log("RUN");
await new Promise((r) => setTimeout(r, 300));
await endTiming(process.argv[2] === "bad" ? ["a frame too long"] : []);
`);
const env = { ...process.env, MARCAM_LLM_URL: url, MARCAM_LLM_IDLE_S: "0", MARCAM_LLM_WAIT_S: "0", MARCAM_GPU_FREE_MB: "0" };
for (const k of ["MARCAM_E2E_SOFTWARE_GL", "MARCAM_E2E_WARP", "MARCAM_GPU_LOCKED", "MARCAM_LLM_AGAIN"]) delete env[k];
const run = (kind, more = {}) => new Promise((resolve) => {
  const c = spawn(process.execPath, [join(dir, "t.mjs"), kind], { env: { ...env, ...more }, stdio: ["ignore", "pipe", "inherit"] });
  let out = "";
  c.stdout.on("data", (d) => (out += d));
  c.on("exit", (code) => resolve({ code, out, runs: (out.match(/^RUN$/gm) || []).length }));
});
if (process.platform === "linux") {
  let r = await run("bad");
  check("a broken budget, the server idle: FAIL", r.code === 1 && r.runs === 1 && /^FAIL  a frame too long/m.test(r.out), JSON.stringify(r));
  state.busy = true;
  r = await run("bad");
  check("a broken budget beside it: 3 runs, then not measured (87), no FAIL line", r.code === 87 && r.runs === 3 && /^NOT MEASURED/m.test(r.out) && !/^FAIL/m.test(r.out), JSON.stringify(r));
  r = await run("good");
  check("a pass beside it is a pass", r.code === 0 && r.runs === 1, JSON.stringify(r));
  state.busy = false;
  r = await run("good", { MARCAM_GPU_FREE_MB: "99999999", PATH: `${dir}:${process.env.PATH}` });
  // (a machine without nvidia-smi has nothing to look at)
  check("too little memory stops it before it runs, or there is no nvidia-smi", (r.code === 1 && r.runs === 0 && /^FAIL  not enough free GPU memory/m.test(r.out)) || (r.code === 0 && r.runs === 1), JSON.stringify(r));
  t0 = Date.now();
  const two = await Promise.all([run("good"), run("good")]);
  check("two at once take turns", two.every((x) => x.code === 0) && two.some((x) => /waiting for the GPU: in use by/.test(x.out)), JSON.stringify(two));
}
server.close();
console.log(failed ? `${failed} FAILED` : "ALL PASS");
process.exit(failed ? 1 : 0);
