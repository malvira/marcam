// The whole full suite on the PC, on one commit: CI's parts (engine, e2e, usereye, stress, STEP import) as
// CI runs them, and the GPU part (scripts/gpu-part.mjs).
//
//   node scripts/pc-full.mjs <commit>            every part, then the result
//   node scripts/pc-full.mjs <commit> --parts e2e,gpu
//   node scripts/pc-full.mjs --status <commit>   exit 0: every part passed on that commit
//
// It checks the commit out in a worktree of its own (marcam-full beside the main clone, or
// MARCAM_FULL_TREE), clean, and runs the commit's own scripts and tests there. Each step takes the PC's
// test lock by itself (MARCAM_TEST_LOCK, else pc-test-lock/pc-test-lock.sh beside the main clone), so
// other threads get turns. Not the engine part's: it drives no browser (its GPU crate's tests take
// gpu_guard.mjs's lock), so start it on its own, in a tree of its own (MARCAM_FULL_TREE), at the same
// time as the others, at normal priority on every core (Mar, 2026-12-03: on the E-cores at below normal
// it took 19 minutes to build the GPU crate's tests that take 1.5 minutes so). Results are lines of pc-full.jsonl beside the main clone, one a part: the
// commit, the engine's hash, the machine, the seconds (without the waits for the lock), what failed. A
// commit has passed when the last result of each part on it passed, all on the same engine.
import { spawn, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { appendFileSync, createWriteStream, existsSync, mkdirSync, readFileSync } from "node:fs";
import { cpus, totalmem } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const here = join(dirname(fileURLToPath(import.meta.url)), "..");
const git = (dir, ...a) => {
  const r = spawnSync("git", ["-C", dir, ...a], { encoding: "utf8" });
  if (r.status !== 0) throw new Error(`git ${a.join(" ")}: ${r.stderr.trim()}`);
  return r.stdout.trim();
};
const beside = join(resolve(here, git(here, "rev-parse", "--git-common-dir")), "..", "..");
const file = process.env.MARCAM_PC_FULL_RESULTS || join(beside, "pc-full.jsonl");
const PARTS = ["engine", "step", "e2e", "usereye", "stress", "gpu"];
const argv = process.argv.slice(2);
const opt = (k) => (argv.includes(k) ? argv[argv.indexOf(k) + 1] : null);
const commitOf = (ref) => git(here, "rev-parse", `${ref || "HEAD"}^{commit}`);
const lines = () => (existsSync(file) ? readFileSync(file, "utf8").split("\n").filter(Boolean).map((l) => JSON.parse(l)) : []);
/** The last result of each part on a commit, and whether it passed as a whole. */
function status(commit) {
  const of = lines().filter((x) => x.commit === commit);
  const last = PARTS.map((p) => of.filter((x) => x.part === p).pop());
  return { last, ok: last.every((x) => x?.ok) && new Set(last.filter(Boolean).map((x) => x.engine)).size === 1 };
}
function say(commit) {
  const { last, ok } = status(commit);
  PARTS.forEach((p, i) => console.log(`  ${p}: ${last[i] ? `${last[i].ok ? "passed" : "FAILED"}, ${Math.round(last[i].seconds / 60)} min (${last[i].at})${last[i].failed.length ? `\n    ${last[i].failed.join("\n    ")}` : ""}` : "not run"}`));
  console.log(`PC FULL SUITE ${ok ? "PASSED" : "NOT PASSED"} for ${commit.slice(0, 7)}`);
  return ok;
}
if (argv.includes("--status")) process.exit(say(commitOf(opt("--status"))) ? 0 : 1);

const commit = commitOf(argv.find((a, i) => !a.startsWith("--") && argv[i - 1] !== "--parts"));
const parts = opt("--parts")?.split(",") ?? PARTS;
for (const p of parts) if (!PARTS.includes(p)) throw new Error(`no part "${p}" (${PARTS.join(", ")})`);
const tree = process.env.MARCAM_FULL_TREE || join(beside, "marcam-full");
if (!existsSync(tree)) git(here, "worktree", "add", "--detach", tree, commit);
/** The tree clean, but for the suites' own pictures, which are tracked and drawn again by every run. */
const clean = () => {
  git(tree, "checkout", "--", "web/tests/screenshots");
  return git(tree, "status", "--porcelain");
};
const dirty = clean();
if (dirty) {
  console.log(`${tree} is not clean:\n${dirty}`);
  process.exit(2);
}
git(tree, "checkout", "--detach", commit);
const lock = process.env.MARCAM_TEST_LOCK || join(beside, "pc-test-lock", "pc-test-lock.sh").replaceAll("\\", "/");
if (!existsSync(lock)) {
  console.log(`no test lock at ${lock}`);
  process.exit(2);
}
const logs = join(beside, "pc-full-logs", commit.slice(0, 7));
mkdirSync(logs, { recursive: true });
// (as CI runs them: software GL, its slack; STEP and the GPU part are parts of their own)
const CI = { MARCAM_E2E_SOFTWARE_GL: "1", MARCAM_PERF_SLACK: "16", MARCAM_SKIP_STEP: "1", MARCAM_TEST_LOCK: lock };
const bare = { ...process.env };
for (const k of ["MARCAM_E2E_SOFTWARE_GL", "MARCAM_E2E_GPU", "MARCAM_PERF_SLACK", "MARCAM_GPU_LOCKED", "MARCAM_PART", "MARCAM_USEREYE_SHARD", "MARCAM_STRESS_SHARD", "MARCAM_USEREYE_FAST", "MARCAM_E2E_FAST"]) delete bare[k];
const TIMED = 's=$(date +%s); "$@"; r=$?; echo "--- ran $(( $(date +%s) - s )) s"; exit $r';
const locked = (...cmd) => ["bash", [lock, "full-suite", "--", "sh", "-c", TIMED, "sh", ...cmd]];
const COMMAND = {
  step: locked("sh", "scripts/check-step.sh"),
  gpu: locked("node", "scripts/gpu-part.mjs"),
};
const ENV = { step: { MARCAM_E2E_SOFTWARE_GL: "1", MARCAM_PERF_SLACK: "16" }, gpu: {} };
function run(part) {
  const [cmd, args] = COMMAND[part] ?? ["sh", ["scripts/check.sh"]];
  const env = { ...bare, ...(ENV[part] ?? { ...CI, MARCAM_PART: part }) };
  if (part === "engine") delete env.MARCAM_TEST_LOCK;
  // (each check's and test's time, kept with the logs: scripts/timing-report.mjs)
  env.MARCAM_TIMINGS_DIR = join(logs, "timings", part);
  const log = createWriteStream(join(logs, `${part}.log`));
  return new Promise((done) => {
    let out = "";
    const c = spawn(cmd, args, { cwd: tree, env });
    for (const s of [c.stdout, c.stderr]) s.on("data", (d) => ((out += d), log.write(d)));
    c.on("error", (e) => done({ code: -1, out: out + e.message }));
    c.on("close", (code) => log.end(() => done({ code, out })));
  });
}
const engineOf = () => {
  const w = join(tree, "web", "pkg", "marcam.wasm");
  return existsSync(w) ? createHash("sha256").update(readFileSync(w)).digest("hex").slice(0, 16) : null;
};
// (the engine of this commit before any part, so that every part says the same one)
const build = spawnSync("sh", ["scripts/build-wasm.sh"], { cwd: tree, env: bare, encoding: "utf8", maxBuffer: 1 << 26 });
if (build.status !== 0) {
  console.log(`the engine was not built: ${(build.stderr || "").slice(-400)}`);
  process.exit(2);
}
if (!existsSync(join(tree, "web", "pkg", "openscad", "openscad.wasm"))) {
  console.log("web/pkg/openscad is not in the tree, and the .scad checks need it: sh scripts/get-openscad.sh there");
  process.exit(2);
}
console.log(`${commit.slice(0, 7)} in ${tree}, engine ${engineOf()}; logs in ${logs}`);
for (const part of parts) {
  const t0 = Date.now();
  console.log(`${new Date().toISOString()} ${part}...`);
  const { code, out } = await run(part);
  const left = clean();
  const moved = git(tree, "rev-parse", "HEAD") !== commit || left !== "";
  const steps = [];
  let name = null;
  for (const l of out.split(/\r?\n/)) {
    const ran = /^--- ran (\d+) s$/.exec(l);
    if (ran) steps.push({ name: name ?? part, seconds: +ran[1] });
    // (a step without the lock says its own time)
    const timed = part === "engine" && /^(?:--- (.*): ok, (\d+) s|CHECK FAILED {2}(.*) \((\d+) s\))$/.exec(l);
    if (timed) steps.push({ name: timed[1] ?? timed[3], seconds: +(timed[2] ?? timed[4]) });
    else if (l.startsWith("--- ") && !/: ok, \d+ s$/.test(l)) name = l.slice(4);
  }
  const failed = [...new Set(out.split(/\r?\n/).filter((l) => /^(FAIL\b|\d+ s FAIL\b|CHECK FAILED|GPU DRIVER RESET|GPU PART FAILED)|panicked at/.test(l)).map((l) => l.trim().slice(0, 300)))].slice(0, 40);
  const ok = code === 0 && !moved;
  const seconds = steps.reduce((n, s) => n + s.seconds, 0);
  const line = {
    commit, part, ok, at: new Date().toISOString(), seconds, waited: Math.max(0, Math.round((Date.now() - t0) / 1000) - seconds), engine: engineOf(),
    machine: { cpu: cpus()[0].model.trim(), threads: cpus().length, memory: Math.round(totalmem() / 2 ** 30) }, exit: code, ...(moved ? { changed: left || "HEAD moved" } : {}), steps, failed,
  };
  appendFileSync(file, JSON.stringify(line) + "\n");
  console.log(`${line.at} ${part}: ${ok ? "passed" : "FAILED"}, ${Math.round(seconds / 60)} min (${Math.round(line.waited / 60)} min more, mostly waiting for the lock)${failed.length ? `\n  ${failed.slice(0, 10).join("\n  ")}` : ""}`);
  if (code === 86) break;
}
process.exit(say(commit) ? 0 : 1);
