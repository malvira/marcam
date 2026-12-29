// The GPUs shared with the llm-server (llm_share.mjs, gpu_guard.mjs), against a stand-in server: no browser,
// no GPU, no llm-server.
//   node web/tests/llm_share.test.mjs
import { spawn } from "node:child_process";
import { mkdirSync, mkdtempSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { llmElsewhere, llmOverlapped, llmServers, vramShort, waitForLlm, watchLlm } from "./llm_share.mjs";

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

state.code = 501;
await llmOverlapped();
state.code = 200;
check("one seen generating stays so, whatever is read after", (await llmOverlapped()) === true);
await watchLlm({ url, everyMs: 10000 });
state.code = 501;
await llmOverlapped();
state.code = 200;
check("watched, one look failed: not known, not no", (await llmOverlapped()) === "unreadable");

// ---- several servers, the GPU each is on
const set = JSON.stringify(llmServers("# chug\n http://a:1/ gpu=0 # the 3080 Ti\n\nhttp://b:2 gpu=1", 0));
check("the setting's lines", set === JSON.stringify([{ url: "http://a:1", gpu: 0, counts: true }, { url: "http://b:2", gpu: 1, counts: false }]), set);
check("one address alone, as before: it counts on any GPU", JSON.stringify(llmServers("http://a:1/\n", 1)) === '[{"url":"http://a:1","gpu":null,"counts":true}]');
check("between commas, the test on the other GPU", llmServers("http://a:1 gpu=0, http://b:2 gpu=1", 1).map((s) => s.counts).join() === "false,true");
check("off, or nothing: none", !llmServers("off\nhttp://a:1", 0).length && !llmServers("", 0).length);

let odd = "";
try { llmServers("http://a:1 gpu=0,1", 0); } catch (e) { odd = e.message; }
check("a line that is no address: said", /not an llm-server's address.*: 1$/.test(odd), odd);

// (a llama.cpp router: /slots only with a loaded model's name; an unloaded one asked for without autoload=false is loaded)
const rt = { loaded: "q", status: "loaded", busy: false, task: undefined, asked: [], loads: 0 };
const router = createServer((q, r) => {
  const u = new URL(q.url, "http://x");
  rt.asked.push(`${q.method} ${q.url}`);
  const say = (code, o) => (r.writeHead(code, { "content-type": "application/json" }), r.end(JSON.stringify(o)));
  if (u.pathname === "/models") return say(200, { data: ["m", "q"].map((id) => ({ id, status: { value: id === rt.loaded ? rt.status : "unloaded" } })) });
  const model = u.searchParams.get("model");
  if (u.pathname !== "/slots" || !model) return say(400, { error: { message: "model name is missing from the request" } });
  if (model !== rt.loaded || rt.status !== "loaded") {
    if (u.searchParams.get("autoload") !== "false") rt.loads++;
    return say(400, { error: { message: "model is not loaded" } });
  }
  say(200, [{ id: 0, is_processing: rt.busy, id_task: rt.task }]);
});
await new Promise((r) => router.listen(0, "127.0.0.1", r));
const routerUrl = `http://127.0.0.1:${router.address().port}`;
check("a router: idle", (await waitForLlm({ ...quick, url: routerUrl })) === "idle");
rt.busy = true;
check("a router: its loaded model busy", (await waitForLlm({ ...quick, url: routerUrl, waitS: 0.3 })) === "busy");
rt.busy = false;
await watchLlm({ url: routerUrl, everyMs: 10000 });
check("a router watched, nothing generated", (await llmOverlapped()) === false);
rt.task = 1;
check("a router watched, its first job seen by its number", (await llmOverlapped()) === true);
rt.status = "loading";
check("a router loading a model is busy", (await waitForLlm({ ...quick, url: routerUrl, waitS: 0.3 })) === "busy");
rt.status = "unloaded";
check("a router with no model loaded is idle", (await waitForLlm({ ...quick, url: routerUrl })) === "idle");
await watchLlm({ url: routerUrl, everyMs: 10000 });
rt.status = "loaded";
check("a router watched, a model loaded meanwhile", (await llmOverlapped()) === true);
check("a router is only read, and never made to load", rt.loads === 0 && rt.asked.every((a) => a.startsWith("GET ")), JSON.stringify(rt));

// (Basalt: no job numbers; an idle slot keeps what its last job left)
const bs = { busy: false, ctx: 100 };
const basalt = createServer((q, r) => r.end(JSON.stringify([{ id: 0, is_processing: bs.busy, generated: 0, ctx_used: bs.ctx, drafts_offered: 9, drafts_accepted: 4 }])));
await new Promise((r) => basalt.listen(0, "127.0.0.1", r));
const basaltUrl = `http://127.0.0.1:${basalt.address().port}`;
await watchLlm({ url: basaltUrl, everyMs: 10000 });
check("no job numbers: nothing generated", (await llmOverlapped()) === false);
bs.ctx = 250;
check("no job numbers: a short job seen by what it left", (await llmOverlapped()) === true);

const both = `${routerUrl} gpu=0\n${basaltUrl} gpu=1`;
bs.busy = true;
check("one busy on the other GPU: not waited for", (await waitForLlm({ ...quick, url: both })) === "idle");
await watchLlm({ url: both, everyMs: 10000 });
check("one generating on the other GPU: judged, and said", (await llmOverlapped()) === false && (await llmElsewhere()).join() === `${basaltUrl}, GPU 1`, (await llmElsewhere()).join());
bs.busy = false;
const dead = "http://127.0.0.1:9";
rt.busy = true;
setTimeout(() => (rt.busy = false), 500);
const heard = [];
t0 = Date.now();
check("one can't be read: said, the other waited for all the same", (await waitForLlm({ ...quick, url: `${dead}\n${routerUrl}`, say: (l) => heard.push(l) })) === "unreadable" && Date.now() - t0 >= 650 && heard.filter((l) => l.includes("can't be read") && l.includes(dead)).length === 1, JSON.stringify(heard));
await watchLlm({ url: `${dead} gpu=1\n${routerUrl} gpu=0`, everyMs: 10000 });
check("one on the other GPU can't be read: judged", (await llmOverlapped()) === false);
// (one that takes the connection and never answers, on the other GPU)
const mute = createServer(() => {});
await new Promise((r) => mute.listen(0, "127.0.0.1", r));
t0 = Date.now();
await watchLlm({ url: `http://127.0.0.1:${mute.address().port} gpu=1\n${routerUrl} gpu=0`, everyMs: 50 });
rt.asked = [];
await sleep(1000);
check("one that hangs holds no other's watch up", (await llmOverlapped()) === false && Date.now() - t0 < 2900 && rt.asked.length > 4, `${Date.now() - t0} ms, ${rt.asked.length} asked`);
await watchLlm({ url: "" });
mute.closeAllConnections();
mute.close();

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
await endTiming(process.argv[2] === "bad" ? ["a frame too long"] : [], process.argv[2] === "broken" ? ["the page threw"] : []);
`);
const env = { ...process.env, MARCAM_LLM_URL: url, MARCAM_LLM_IDLE_S: "0", MARCAM_LLM_WAIT_S: "0", MARCAM_GPU_FREE_MB: "0", MARCAM_GPU_INDEX: "0", TMPDIR: dir };
// (the GPU said, so none is looked up with a browser; a temp folder of its own, so no other test's leftovers are met)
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
  r = await run("bad", { MARCAM_LLM_URL: dead });
  check("a broken budget, the server not to be read: not measured (87) at once, said why, no FAIL line", r.code === 87 && r.runs === 1 && /^NOT MEASURED  the llm-server could not be read/m.test(r.out) && !/^FAIL/m.test(r.out), JSON.stringify(r));
  r = await run("broken", { MARCAM_LLM_URL: dead });
  check("an error, not a budget, with the server not to be read: a FAIL", r.code === 1 && r.runs === 1 && /^FAIL  the page threw/m.test(r.out), JSON.stringify(r));
  r = await run("good", { MARCAM_LLM_URL: dead });
  check("a pass with the server not to be read is a pass, said", r.code === 0 && r.runs === 1 && /could not be read during this run/.test(r.out), JSON.stringify(r));
  // (the settings file: two servers, the busy one on the other GPU)
  mkdirSync(join(dir, ".config", "marcam"), { recursive: true });
  writeFileSync(join(dir, ".config", "marcam", "llm-url"), `# two\n${url} gpu=0\n${basaltUrl} gpu=1\n`);
  bs.busy = true;
  r = await run("bad", { HOME: dir, MARCAM_LLM_URL: undefined, MARCAM_GPU_INDEX: "0" });
  check("the file's two servers, the other GPU's busy: a broken budget is a FAIL, and said", r.code === 1 && r.runs === 1 && /another GPU generated during this run/.test(r.out), JSON.stringify(r));
  r = await run("bad", { HOME: dir, MARCAM_LLM_URL: undefined, MARCAM_GPU_INDEX: "1" });
  check("the file's two servers, the test on the busy one's GPU: not measured", r.code === 87 && r.runs === 3, JSON.stringify(r));
  bs.busy = false;
  r = await run("good", { MARCAM_GPU_FREE_MB: "99999999", PATH: `${dir}:${process.env.PATH}` });
  // (a machine without nvidia-smi has nothing to look at)
  check("too little memory stops it before it runs, or there is no nvidia-smi", (r.code === 1 && r.runs === 0 && /^FAIL  not enough free memory on GPU 0/m.test(r.out)) || (r.code === 0 && r.runs === 1), JSON.stringify(r));
  t0 = Date.now();
  const two = await Promise.all([run("good"), run("good")]);
  check("two at once take turns", two.every((x) => x.code === 0) && two.some((x) => /waiting for the GPU: in use by/.test(x.out)), JSON.stringify(two));
}
server.close();
router.close();
basalt.close();
console.log(failed ? `${failed} FAILED` : "ALL PASS");
process.exit(failed ? 1 : 0);
