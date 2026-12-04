// Per-check timing of the test harnesses (Mar: the full suite's slowest tests, the PC against GitHub).
//
// Loaded into every node run of scripts/check.sh (NODE_OPTIONS=--import, see there), or imported. It
// watches the harnesses' own lines: each "PASS  name" or "FAIL  name" is a check, its time the time
// since the check before it (or since the run, or its section, began). A harness says where a section
// begins with `globalThis.__timingSection?.(name)` (usereye's sections). At exit, the checks go to
// <MARCAM_TIMINGS_DIR, default timings/ in the checkout>/<script>[-<shard>].json:
//   { script, shard, started, ms, checks: [{ name, section, ms, pass }] }
// Nothing is written by a run without checks (the build's own scripts).
import { mkdirSync, writeFileSync } from "node:fs";
import { basename, dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const t0 = performance.now();
const started = new Date().toISOString();
let last = t0;
let section = "";
const checks = [];
const line = /^(PASS|FAIL) {2}(.*?)(?: {2}\(.*)?$/s;

globalThis.__timingSection = (name) => {
  section = String(name);
  last = performance.now();
};
const log = console.log;
console.log = (...a) => {
  const m = typeof a[0] === "string" && a.length === 1 ? line.exec(a[0]) : null;
  if (m) {
    const now = performance.now();
    checks.push({ name: m[2].trim().slice(0, 300), section, ms: Math.round(now - last), pass: m[1] === "PASS" });
    last = now;
  }
  return log.apply(console, a);
};
process.on("exit", () => {
  if (!checks.length) return;
  try {
    const dir = process.env.MARCAM_TIMINGS_DIR || join(root, "timings");
    mkdirSync(dir, { recursive: true });
    const script = basename(process.argv[1] || "node", ".mjs");
    const shard = (process.env.MARCAM_USEREYE_SHARD || process.env.MARCAM_STRESS_SHARD || "").replace("/", "of");
    const only = (process.argv.includes("--only") ? process.argv[process.argv.indexOf("--only") + 1] : "") || "";
    // (scripts/retry.mjs's runs again, by itself, and the rest of a run that stopped: files of their own)
    const again = process.env.MARCAM_RETRY ? `retry${process.pid}` : process.env.MARCAM_USEREYE_AFTER ? `after${process.pid}` : "";
    const tag = [script, shard, only.replace(/\W+/g, "_").slice(0, 40), process.argv.includes("--fast") ? "fast" : "", again].filter(Boolean).join("-");
    writeFileSync(join(dir, `${tag}.json`), JSON.stringify({ script, shard: shard || null, only: only || null, retry: !!process.env.MARCAM_RETRY, started, ms: Math.round(performance.now() - t0), checks }, null, 1));
  } catch (e) {
    log(`(timings not written: ${e.message})`);
  }
});
