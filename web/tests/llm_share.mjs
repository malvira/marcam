// The GPUs shared with an llm-server (llama.cpp's) on the same machine: a GPU test waits until it is
// idle, and frame times measured while it generated are not judged. The server knows nothing of the
// tests: a prompt sent during one still slows both, so it is watched for as long as the test runs.
//
// Its address: MARCAM_LLM_URL, else the first line of ~/.config/marcam/llm-url ("off" or neither: no
// server, nothing here applies). Its /slots page is read, nothing is ever sent to it.
//   MARCAM_LLM_WAIT_S   how long to wait for it to go idle (600), then the test runs all the same
//   MARCAM_LLM_IDLE_S   how long it must have been idle (5)
//   MARCAM_GPU_FREE_MB  free VRAM asked for before a test (1024), on the GPU MARCAM_GPU_INDEX (0)
import { execFile } from "node:child_process";
import { readFileSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";

/** The exit code of a timing test that could not be judged: not a pass, not a failure. */
export const NOT_MEASURED_EXIT = 87;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const num = (name, dflt) => (process.env[name] ? Number(process.env[name]) : dflt);

export function llmUrl() {
  let u = process.env.MARCAM_LLM_URL;
  if (u === undefined) {
    try {
      u = readFileSync(join(homedir(), ".config", "marcam", "llm-url"), "utf8").split("\n")[0];
    } catch {
      u = "";
    }
  }
  u = u.trim().replace(/\/+$/, "");
  return u === "off" ? "" : u;
}

/** Its slots: {busy, tasks} (tasks: the last task of each, so that a short one between two looks shows), or
 *  null when they can't be read. */
export async function llmSlots(url) {
  try {
    const r = await fetch(`${url}/slots`, { signal: AbortSignal.timeout(3000) });
    if (!r.ok) return null;
    const slots = await r.json();
    if (!Array.isArray(slots)) return null;
    return { busy: slots.some((s) => s.is_processing), tasks: slots.map((s) => `${s.id}:${s.id_task}`).join(" ") };
  } catch {
    return null;
  }
}

/** Waits until it has been idle for a while: "idle", "busy" (the limit passed), "unreadable" or "none". */
export async function waitForLlm({ url = llmUrl(), waitS = num("MARCAM_LLM_WAIT_S", 600), idleS = num("MARCAM_LLM_IDLE_S", 5), everyMs = 1000, say = console.log } = {}) {
  if (!url) return "none";
  const t0 = Date.now();
  let since = 0, tasks = null, unread = 0, said = 0;
  for (;;) {
    const s = await llmSlots(url);
    const now = Date.now();
    if (!s) {
      since = 0;
      if (++unread >= 3) {
        say(`      (the llm-server's /slots can't be read: the test runs without waiting for it)`);
        return "unreadable";
      }
    } else {
      unread = 0;
      if (s.busy || (tasks !== null && s.tasks !== tasks)) since = 0;
      else since ||= now;
      tasks = s.tasks;
      if (since && now - since >= idleS * 1000) return "idle";
    }
    if (now - t0 >= waitS * 1000) {
      say(`      (the llm-server is still busy after ${waitS} s: the test runs beside it, slower)`);
      return "busy";
    }
    if (s?.busy && now - said > 30000) {
      said = now;
      say(`      (waiting for the llm-server to go idle, ${Math.round((now - t0) / 1000)} s of ${waitS} at most)`);
    }
    await sleep(everyMs);
  }
}

let watch = null;
/** From here on: whether it generated anything. `already`: it was busy when the test began. */
export async function watchLlm({ url = llmUrl(), already = false, everyMs = 1000 } = {}) {
  if (!url) return;
  const w = (watch = { url, overlapped: already, unread: false, tasks: null });
  w.look = async () => {
    const s = await llmSlots(url);
    if (!s) return void (w.unread = true);
    if (s.busy || (w.tasks !== null && s.tasks !== w.tasks)) w.overlapped = true;
    w.tasks = s.tasks;
  };
  await w.look();
  w.timer = setInterval(w.look, everyMs);
  w.timer.unref();
}
/** Whether the llm-server generated anything since the test began (looked at once more, now). */
export async function llmOverlapped() {
  if (!watch) return false;
  await watch.look();
  return watch.overlapped;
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
  return `not enough free GPU memory: ${mb} MiB free, ${need} wanted (MARCAM_GPU_FREE_MB); the llm-server's model or another program holds the rest`;
}
