// The part of the full suite that needs a hardware GPU, which CI's runners do not have: run on the PC
// against one commit, its result kept with the commit.
//
//   node scripts/gpu-part.mjs                 the commit checked out here (built: scripts/build-wasm.sh)
//   node scripts/gpu-part.mjs --status <ref>  what was recorded for a commit (exit 0: passed)
//
// The checkout must be clean and its engine built from it: the result is that commit's. Results are
// lines of gpu-part.jsonl, beside the main clone (MARCAM_GPU_RESULTS: another file). Browser GPU tests
// take web/tests/gpu_guard.mjs's lock and stop on a driver reset (exit 86). A check that skipped, or that
// did not say it passed, is a failure here: there is nothing to skip on the PC.
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { appendFileSync, existsSync, readFileSync, statSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const git = (...a) => {
  const r = spawnSync("git", ["-C", root, ...a], { encoding: "utf8" });
  if (r.status !== 0) throw new Error(`git ${a.join(" ")}: ${r.stderr.trim()}`);
  return r.stdout.trim();
};
const file = process.env.MARCAM_GPU_RESULTS || join(resolve(root, git("rev-parse", "--git-common-dir")), "..", "..", "gpu-part.jsonl");
const at = process.argv.indexOf("--status");
if (at > 0) {
  const commit = git("rev-parse", `${process.argv[at + 1] || "HEAD"}^{commit}`);
  const last = existsSync(file) ? readFileSync(file, "utf8").split("\n").filter(Boolean).map((l) => JSON.parse(l)).filter((x) => x.commit === commit).pop() : null;
  console.log(last ? `${commit.slice(0, 7)}: ${last.ok ? "passed" : "FAILED"} at ${last.at} (${last.checks.map((c) => `${c.name}: ${c.result}`).join("; ")})` : `${commit.slice(0, 7)}: the GPU part has not been run on it`);
  process.exit(last?.ok ? 0 : 1);
}

const CHECKS = [["the exact stock, the same however drawn", ["web/tests/exact_same.mjs", "--project", "knob_indexed"]]];
// (no environment of CI's or of the software GL suites)
const env = { ...process.env };
for (const k of ["MARCAM_E2E_SOFTWARE_GL", "MARCAM_PERF_SLACK", "MARCAM_GPU_LOCKED"]) delete env[k];
const dirty = git("status", "--porcelain");
if (dirty) {
  console.log(`not a clean checkout, so not one commit's result:\n${dirty.split("\n").slice(0, 10).join("\n")}`);
  process.exit(2);
}
const commit = git("rev-parse", "HEAD");
const wasm = join(root, "web", "pkg", "marcam.wasm");
if (!existsSync(wasm)) {
  console.log("web/pkg/marcam.wasm is not built: sh scripts/build-wasm.sh");
  process.exit(2);
}
const checks = [];
for (const [name, args] of CHECKS) {
  const t0 = Date.now();
  const r = spawnSync(process.execPath, args, { cwd: root, env, encoding: "utf8", maxBuffer: 1 << 26 });
  const out = `${r.stdout || ""}${r.stderr || ""}`;
  console.log(out.trimEnd());
  const result = r.status === 86 ? "the GPU was reset" : /^SKIP\b/m.test(out) ? "skipped" : r.status === 0 && /^ALL PASS$/m.test(out) ? "passed" : `failed (exit ${r.status})`;
  checks.push({ name, result, seconds: Math.round((Date.now() - t0) / 1000), failures: out.split("\n").filter((l) => /^(\d+ s )?FAIL\b/.test(l)).slice(0, 10).map((l) => l.slice(0, 300)) });
  if (r.status === 86) break;
}
// (the checkout as it was: nothing changed under the run)
const same = git("rev-parse", "HEAD") === commit && git("status", "--porcelain") === "";
const ok = same && checks.length === CHECKS.length && checks.every((c) => c.result === "passed");
const line = { commit, at: new Date().toISOString(), ok, engine: { sha256: createHash("sha256").update(readFileSync(wasm)).digest("hex").slice(0, 16), built: statSync(wasm).mtime.toISOString() }, ...(same ? {} : { changed: "the checkout changed during the run" }), checks };
appendFileSync(file, JSON.stringify(line) + "\n");
console.log(`GPU PART ${ok ? "PASSED" : "FAILED"} for ${commit.slice(0, 7)} (${checks.map((c) => `${c.name}: ${c.result}`).join("; ")}); recorded in ${file}`);
process.exit(checks.some((c) => c.result === "the GPU was reset") ? 86 : ok ? 0 : 1);
