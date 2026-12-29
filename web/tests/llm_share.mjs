// The GPUs shared with llm-servers (llama.cpp's, its router, Basalt) on the same machine: a GPU test waits
// until the one on its GPU is idle, and frame times measured while it generated, or while it could not be
// asked, are not judged. The servers know nothing of the tests: a prompt sent during one still slows both, so
// they are watched for as long as the test runs.
//
// Their addresses: MARCAM_LLM_URL, else ~/.config/marcam/llm-url, one to a line (or between commas), each
// with the GPU it is on if there are several, by nvidia-smi's index ("off" or neither: no server, nothing
// here applies):
//   http://host:8082 gpu=0
//   http://host:8081 gpu=1
// One on another GPU than the test's (MARCAM_GPU_INDEX) is only watched: not waited for, never a reason not to
// judge, but said. One with no gpu= counts for every test. Only /slots (and a router's /models) is read:
// nothing is sent, no model is ever loaded or unloaded.
//   MARCAM_LLM_WAIT_S   how long to wait for it to go idle (600), then the test runs all the same
//   MARCAM_LLM_IDLE_S   how long it must have been idle (5)
//   MARCAM_GPU_FREE_MB  free VRAM asked for before a test (1024), on the GPU MARCAM_GPU_INDEX (not set:
//                       the one the test browser draws on, looked up by gpu_guard.mjs)
import { execFile } from "node:child_process";
import { readFileSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";

/** The exit code of a timing test that could not be judged: not a pass, not a failure. */
export const NOT_MEASURED_EXIT = 87;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const num = (name, dflt) => (process.env[name] ? Number(process.env[name]) : dflt);

/** The servers as they are set (see above), "" for none. */
export function llmUrl() {
  if (process.env.MARCAM_LLM_URL !== undefined) return process.env.MARCAM_LLM_URL;
  try {
    return readFileSync(join(homedir(), ".config", "marcam", "llm-url"), "utf8");
  } catch {
    return "";
  }
}
/** [{url, gpu (null: not said), counts (on the test's GPU, or not said)}] of a setting. */
export function llmServers(setting = llmUrl(), testGpu = num("MARCAM_GPU_INDEX", 0)) {
  const lines = setting
    .split(/[\n,]/)
    .map((l) => l.replace(/(^|\s)#.*/, "").trim())
    .filter(Boolean);
  if (lines[0] === "off") return [];
  return lines.map((l) => {
    const m = /^(https?:\/\/\S+?)\/*(?:\s+gpu=(\d+))?$/.exec(l);
    if (!m) throw new Error(`not an llm-server's address, "http://host:port" or "http://host:port gpu=<n>" (MARCAM_LLM_URL, ~/.config/marcam/llm-url): ${l}`);
    const gpu = m[2] === undefined ? null : Number(m[2]);
    return { url: m[1], gpu, counts: gpu === null || gpu === testGpu };
  });
}

const get = (url) => fetch(url, { signal: AbortSignal.timeout(3000) });
/** What tells one job from the next in an idle slot: llama.cpp's task number, or (Basalt, which gives none)
 *  what its last job left behind. */
const lastJob = (s) => s.id_task ?? [s.ctx_used, s.drafts_offered, s.drafts_accepted].join("/");
const slotsOf = (slots, name = "") => (Array.isArray(slots) ? { busy: slots.some((s) => s.is_processing), tasks: slots.map((s) => `${name}${s.id}:${lastJob(s)}`).join(" ") } : null);
async function askSlots(url) {
  const r = await get(`${url}/slots`);
  if (r.ok) return slotsOf(await r.json());
  // (a router, which asks for the model's name: the loaded ones' slots. autoload=false: never loaded by asking)
  if (r.status !== 400) return null;
  const m = await get(`${url}/models`);
  if (!m.ok) return null;
  const models = (await m.json()).data;
  if (!Array.isArray(models) || !models.length || models.some((x) => !x.status?.value)) return null;
  const all = { busy: models.some((x) => x.status.value === "loading"), tasks: "" };
  for (const { id } of models.filter((x) => x.status.value === "loaded")) {
    const q = await get(`${url}/slots?autoload=false&model=${encodeURIComponent(id)}`);
    const one = q.ok ? slotsOf(await q.json(), `${id}/`) : null;
    if (!one) return null;
    all.busy ||= one.busy;
    all.tasks += `${one.tasks} `;
  }
  return all;
}
/** Its slots: {busy, tasks} (tasks: the last job of each, so that a short one between two looks shows), or
 *  null when they can't be read (asked twice: a router's model can go between its two pages). */
export async function llmSlots(url) {
  for (let i = 0; i < 2; i++) {
    if (i) await sleep(100);
    const s = await askSlots(url).catch(() => null);
    if (s) return s;
  }
  return null;
}

/** Waits until those that count have been idle for a while: "idle", "busy" (the limit passed), "unreadable"
 *  (one of them; the others are waited for all the same) or "none". */
export async function waitForLlm({ url = llmUrl(), waitS = num("MARCAM_LLM_WAIT_S", 600), idleS = num("MARCAM_LLM_IDLE_S", 5), everyMs = 1000, say = console.log } = {}) {
  let servers = llmServers(url).filter((s) => s.counts).map((s) => ({ ...s, tasks: null, unread: 0 }));
  if (!servers.length) return "none";
  const t0 = Date.now();
  let since = 0, said = 0, blind = false;
  for (;;) {
    const looks = await Promise.all(servers.map((s) => llmSlots(s.url)));
    const now = Date.now();
    let idle = true, busy = null, working = false;
    servers.forEach((s, i) => {
      const l = looks[i];
      if (!l) {
        idle = false;
        if (++s.unread >= 3) say(`      (the llm-server's /slots can't be read, ${s.url}: not waited for, and a broken budget will not be judged)`);
        return;
      }
      s.unread = 0;
      if (l.busy) busy = s;
      if (l.busy || (s.tasks !== null && l.tasks !== s.tasks)) {
        idle = false;
        working = true;
      }
      s.tasks = l.tasks;
    });
    if (servers.some((s) => s.unread >= 3)) {
      blind = true;
      servers = servers.filter((s) => s.unread < 3);
      if (!servers.length) return "unreadable";
    }
    if (idle) since ||= now;
    else since = 0;
    if (since && now - since >= idleS * 1000) return blind ? "unreadable" : "idle";
    if (now - t0 >= waitS * 1000) {
      const mute = servers.find((s) => s.unread);
      if (mute && !working) {
        say(`      (the llm-server's /slots can't be read, ${mute.url}: the test runs without knowing)`);
        return "unreadable";
      }
      say(`      (the llm-server is still busy after ${waitS} s: the test runs beside it, slower)`);
      return "busy";
    }
    if (busy && now - said > 30000) {
      said = now;
      say(`      (waiting for the llm-server to go idle, ${busy.url}, ${Math.round((now - t0) / 1000)} s of ${waitS} at most)`);
    }
    await sleep(everyMs);
  }
}

let watch = null;
/** From here on: whether they generated anything. `already`: one that counts was busy when the test began. */
export async function watchLlm({ url = llmUrl(), already = false, everyMs = 1000 } = {}) {
  clearInterval(watch?.timer);
  watch = null;
  const servers = llmServers(url).map((s) => ({ ...s, overlapped: already && s.counts, unread: false, silent: false, tasks: null }));
  if (!servers.length) return;
  const w = (watch = { servers });
  const one = async (s) => {
    const l = await llmSlots(s.url);
    s.silent = !l;
    if (!l) return void (s.unread = true);
    if (l.busy || (s.tasks !== null && l.tasks !== s.tasks)) s.overlapped = true;
    s.tasks = l.tasks;
  };
  // (one look at a time at each, an answer that came late would look like a new job; and each by itself, one
  // that hangs keeps no other from being looked at)
  const look = (s) => {
    s.under = (s.under || 0) + 1;
    return (s.last = (s.last || Promise.resolve()).then(() => one(s)).finally(() => s.under--));
  };
  w.look = (counts = true) => Promise.all(servers.filter((s) => s.counts === counts).map(look));
  w.look(false);
  await w.look();
  w.timer = setInterval(() => servers.forEach((s) => s.under || look(s)), everyMs);
  w.timer.unref();
}
/** Whether one that counts generated anything since the test began (looked at once more, now): true, false, or
 *  "unreadable" when one could not be read at some look and none was seen generating: then nobody knows, and
 *  it is not "no". */
export async function llmOverlapped() {
  if (!watch) return false;
  await watch.look();
  const mine = watch.servers.filter((s) => s.counts);
  return mine.some((s) => s.overlapped) || (mine.some((s) => s.unread) && "unreadable");
}
/** Whether one that counts did not answer when it was last asked. */
export const llmSilent = () => !!watch?.servers.some((s) => s.counts && s.silent);
/** The servers on other GPUs that generated since the test began, by address (not a reason not to judge). */
export async function llmElsewhere() {
  await watch?.look(false);
  return (watch?.servers || []).filter((s) => !s.counts && s.overlapped).map((s) => `${s.url}, GPU ${s.gpu}`);
}

/** Free VRAM in MiB on the GPU the tests draw on, or null (no nvidia-smi). */
const freeVram = () => new Promise((resolve) => {
  execFile("nvidia-smi", ["--query-gpu=memory.free", "--format=csv,noheader,nounits", "-i", String(num("MARCAM_GPU_INDEX", 0))], { timeout: 10000 }, (err, out) => {
    const n = err ? NaN : parseInt(out, 10);
    resolve(Number.isFinite(n) ? n : null);
  });
});
/** Null when there is room, else what to say. (A test just ended gives its memory back a moment later.) */
export async function vramShort({ free = freeVram, need = num("MARCAM_GPU_FREE_MB", 1024), tries = 10, everyMs = 1000 } = {}) {
  let mb = null;
  for (let i = 0; i < tries; i++) {
    if (i) await sleep(everyMs);
    mb = await free();
    if (mb === null || mb >= need) return null;
  }
  return `not enough free memory on GPU ${num("MARCAM_GPU_INDEX", 0)}: ${mb} MiB free, ${need} wanted (MARCAM_GPU_FREE_MB); the llm-server's model or another program holds the rest`;
}
