// The PC's GPU kept safe from the tests (Windows; three bluescreens, 0x119, each after a burst of
// the NVIDIA driver's event 153, a draw that took too long and was reset):
// - one test on the GPU at a time on the whole machine, whatever checkout it is in: the lock is
//   a local port (taken in one step, given back by Windows when its process ends, however);
// - a new event 153 while a test runs: its browser killed at once, the test ended (exit 86),
//   and scripts/check.sh stops there.
// On Linux (chug) the same lock, without the watch for resets (Windows' events), and the GPUs shared with
// an llm-server: llm_share.mjs. The lock is taken, the browsers of tests that are gone closed (test_browsers.mjs),
// the GPU the browser draws on looked up (browser_gpu.mjs), its free memory looked at, then its idle awaited.
// A test in software GL (MARCAM_E2E_SOFTWARE_GL) touches no GPU: neither applies to it.
import { execFile, spawn, spawnSync } from "node:child_process";
import { connect, createServer } from "node:net";
import { NOT_MEASURED_EXIT, llmElsewhere, llmOverlapped, llmSilent, vramShort, waitForLlm, watchLlm } from "./llm_share.mjs";
import { browserGpu } from "./browser_gpu.mjs";
import { closeLeftovers, endOnSignals } from "./test_browsers.mjs";

export const GPU_EXIT = 86;
const PORT = 47153;
const guarded = () => ["win32", "linux"].includes(process.platform) && !process.env.MARCAM_E2E_SOFTWARE_GL && !process.env.MARCAM_E2E_WARP && !process.env.MARCAM_GPU_LOCKED;

/** The suites that check no frame times run in software GL: MARCAM_E2E_GPU=1 for the GPU. Their
 *  time limits are then CI's, which has no GPU either. */
export function softwareGl() {
  if (process.env.MARCAM_E2E_GPU) return;
  process.env.MARCAM_E2E_SOFTWARE_GL ||= "1";
  process.env.MARCAM_PERF_SLACK ||= "16";
}
/** Chrome's flags for the GL asked for. */
// (MARCAM_E2E_WARP: D3D11 on the CPU (WARP), no GPU touched; ANGLE's HLSL as on the GPU's D3D11, for
// FXC's work measured offline: exact_compile.mjs --hlsl)
// (Linux, the GPU asked for: Chrome blocklists NVIDIA's Vulkan there and falls back to llvmpipe (headless: "WebGL
// context could not be created"), so the blocklist is ignored and ANGLE goes through Vulkan, WebGL and WebGPU both on
// the GPU. chug, 2x NVIDIA, driver 620)
const LINUX_GPU = ["--enable-gpu", "--enable-unsafe-webgpu", "--ignore-gpu-blocklist", "--use-angle=vulkan", "--enable-features=Vulkan"];
export const glFlags = () => (process.env.MARCAM_E2E_SOFTWARE_GL ? ["--use-angle=swiftshader", "--enable-unsafe-swiftshader", "--disable-gpu"] : process.env.MARCAM_E2E_WARP ? ["--use-angle=d3d11-warp"] : process.platform === "linux" ? LINUX_GPU : []);

const QUERY = "/q:*[System[Provider[@Name='nvlddmkm'] and (EventID=153)]]";
/** The newest event 153's record number (0: none; null: the log could not be read). */
const newest = () => new Promise((resolve) => {
  execFile("wevtutil", ["qe", "System", QUERY, "/c:1", "/rd:true", "/f:xml"], { timeout: 10000, windowsHide: true }, (err, out) => {
    if (err) return resolve(null);
    const m = /<EventRecordID>([0-9]+)</.exec(out);
    resolve(m ? Number(m[1]) : 0);
  });
});
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const watched = [];
/** A process on the GPU: killed, with its children, on a new event. */
export const onGpu = (child) => (watched.push(child), child);

let begun = null;
let lock = null;
/** Before a browser (or another program) starts on the GPU: the lock, then the watch. `native`: a program that is
 *  no browser, whose GPU is not looked up (MARCAM_GPU_INDEX says it, 0 by default). */
export const gpuGuard = (opts) => (begun ||= begin(opts));
async function begin({ native = false } = {}) {
  if (process.platform === "linux") endOnSignals();
  if (!guarded()) return void (await closeLeftovers());
  const who = `${process.pid}: ${process.argv.slice(1).join(" ")} (${process.cwd()})`;
  for (let i = 0; ; i++) {
    const taken = await new Promise((resolve, reject) => {
      const s = createServer((c) => {
        c.on("error", () => {});
        c.end(who);
      });
      s.once("error", (e) => (e.code === "EADDRINUSE" ? resolve(null) : reject(e)));
      s.listen({ port: PORT, host: "127.0.0.1", exclusive: true }, () => resolve(s));
    });
    if (taken) {
      lock = taken;
      taken.unref();
      break;
    }
    if (i % 15 === 0) {
      const holder = await new Promise((resolve) => {
        let t = "";
        const c = connect(PORT, "127.0.0.1");
        c.setTimeout(2000, () => c.destroy());
        c.on("data", (d) => (t += d)).on("error", () => {}).on("close", () => resolve(t || "?"));
      });
      console.log(`      (waiting for the GPU: in use by ${holder})`);
    }
    await sleep(2000);
  }
  if (process.platform === "linux") return share(native);
  const from = await newest();
  if (from === null) {
    console.log("FAIL  the driver's events can't be read (wevtutil): no GPU test without them");
    process.exit(GPU_EXIT);
  }
  let busy = false;
  let unread = 0;
  setInterval(async () => {
    if (busy) return;
    busy = true;
    const now = await newest();
    busy = false;
    unread = now === null ? unread + 1 : 0;
    if (unread < 5 && (now === null || now === from)) return;
    for (const c of watched) if (c.pid) spawnSync("taskkill", ["/PID", String(c.pid), "/T", "/F"], { stdio: "ignore", windowsHide: true });
    console.log(unread >= 5 ? "FAIL  the driver's events can't be read any more: stopped" : `FAIL  the GPU driver reset (nvlddmkm event 153, record ${now}): stopped, the browser killed`);
    process.exit(GPU_EXIT);
  }, 1000).unref();
}

async function share(native) {
  await closeLeftovers();
  // (everything after goes by MARCAM_GPU_INDEX: the memory, which llm-server counts, a run made again)
  if (!native && !process.env.MARCAM_GPU_INDEX) {
    const { gpu, why } = await browserGpu({ flags: [...glFlags(), ...(process.env.MARCAM_BROWSER_ARGS || "").split(" ").filter(Boolean)] });
    if (gpu !== null) process.env.MARCAM_GPU_INDEX = String(gpu);
    else if (why) console.log(`      (which GPU the browser draws on can't be told, ${why}: GPU 0 is taken for it, MARCAM_GPU_INDEX to say another)`);
  }
  const short = await vramShort();
  if (short) {
    console.log(`FAIL  ${short}`);
    process.exit(1);
  }
  await watchLlm({ already: (await waitForLlm()) === "busy" });
}

/** A timing test's end, its browser closed: `fails` (what broke a budget) and `errors` (what went wrong otherwise)
 *  judged. Failures measured while the
 *  llm-server generated, or while it could not be asked whether it did, say nothing about the app: the test is
 *  run again, twice at most, then said as not measured (exit 87). A pass beside it is a pass: it only slows.
 *  An error is let off only beside a server seen generating (a wait may have run out for it), never for one
 *  that could not be read; and that one still silent, no other run is made: it would end the same. */
export async function endTiming(fails, errors = []) {
  const beside = await llmOverlapped();
  const unread = beside === "unreadable";
  for (const o of await llmElsewhere()) console.log(`      (an llm-server on another GPU generated during this run, ${o}: the times are judged)`);
  if (unread && errors.length) {
    for (const f of fails) console.log(`      not judged, the llm-server could not be read: ${f}`);
    for (const f of errors) console.log(`FAIL  ${f}`);
    process.exit(1);
  }
  fails = [...fails, ...errors];
  if (!fails.length || !beside) {
    if (unread) console.log("      (the llm-server could not be read during this run: whether it slowed the times above is not known)");
    else if (beside) console.log("      (the llm-server generated during this run: the times above are slower than the app's own)");
    for (const f of fails) console.log(`FAIL  ${f}`);
    process.exit(fails.length ? 1 : 0);
  }
  for (const f of fails) console.log(`      not judged, ${unread ? "the llm-server could not be read" : "the llm-server was generating"}: ${f}`);
  const again = Number(process.env.MARCAM_LLM_AGAIN || 0);
  if (again >= 2 || (unread && llmSilent())) {
    console.log(unread ? "NOT MEASURED  the llm-server could not be read, so nobody knows whether it generated: look at its address (MARCAM_LLM_URL, ~/.config/marcam/llm-url), then run it again" : "NOT MEASURED  the llm-server generated during each of 3 runs: run it again when it is idle");
    process.exit(NOT_MEASURED_EXIT);
  }
  console.log(`      (run again, ${again + 1} of 2)`);
  // (the lock given back: the new run takes its own)
  if (lock) await new Promise((r) => lock.close(r));
  const child = spawn(process.execPath, [...process.execArgv, ...process.argv.slice(1)], { stdio: "inherit", env: { ...process.env, MARCAM_LLM_AGAIN: String(again + 1) } });
  child.on("error", (e) => {
    console.log(`FAIL  ${e.message}`);
    process.exit(1);
  });
  child.on("exit", (code) => process.exit(code ?? 1));
}
