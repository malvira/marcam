// The whole full suite on the PC, on one commit: CI's parts (engine, e2e, usereye, stress, STEP import) as
// CI runs them, and the GPU part (scripts/gpu-part.mjs).
//
//   node scripts/pc-full.mjs <commit>            every part, then the result
//   node scripts/pc-full.mjs <commit> --parts e2e,gpu
//   node scripts/pc-full.mjs --status <commit>   exit 0: every part passed on that commit
//
// It checks the commit out in a worktree of its own (marcam-full beside the main clone, or
// MARCAM_FULL_TREE), clean, and runs the commit's own scripts and tests there.
//
// (Mar, 2026-12-07: "you should be running shards on the PC and trying to fully utilize it") The whole
// run is one hold of the PC's test lock (MARCAM_TEST_LOCK, else pc-test-lock/pc-test-lock.sh beside
// the main clone): it takes it, then runs inside it. In it the engine part runs beside the others, in a
// tree of its own (marcam-full-engine, or MARCAM_FULL_ENGINE_TREE), at normal priority on every core
// (Mar, 2026-12-03); STEP first, then e2e beside usereye, then stress, the browser parts' shards several
// at once (MARCAM_PARALLEL, else from the PC's threads and memory: scripts/check.sh's `shards`), each
// with its own browser, port and profile; the GPU part last, alone (no browser beside it: the 0x119
// bluescreens, docs/gpu.md). A part stalled (silent for MARCAM_FULL_STALL_MIN minutes, or the PC slept
// under it) is stopped and run again once. Results are lines of pc-full.jsonl beside the main clone, one a part: the
// commit, the engine's hash, the machine, the seconds of its steps, its wall time, what failed. A
// commit has passed when the last result of each part on it passed, all on the same engine.
import { spawn, spawnSync } from "node:child_process";
import { runWatched } from "./stall-watch.mjs";
import { createHash } from "node:crypto";
import { appendFileSync, createWriteStream, existsSync, mkdirSync, readFileSync, renameSync } from "node:fs";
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
const lock = process.env.MARCAM_TEST_LOCK || join(beside, "pc-test-lock", "pc-test-lock.sh").replaceAll("\\", "/");
if (!existsSync(lock)) {
  console.log(`no test lock at ${lock}`);
  process.exit(2);
}
// (the whole run in one hold: this script again, inside it)
if (!process.env.MARCAM_FULL_HELD) {
  const r = spawnSync("bash", [lock, "full-suite", "--", process.execPath, fileURLToPath(import.meta.url), ...argv], { stdio: "inherit", env: { ...process.env, MARCAM_FULL_HELD: "1" } });
  process.exit(r.status ?? 1);
}
// (browsers at once: one a 5 threads and 8 GB; 6 on the i9-13900K's 32 threads and 64 GB, where the 6
// stress shards together kept its CPU at about 90%)
// (Windows, nobody at the PC, 12-07 09:32: Windows gave the run's processes EcoQoS, parked on the
// E-cores and clocked down, and the whole run went at a third of its speed with the CPU half idle; the
// evening's run, Mar at the PC, was not. scripts/win-full-speed.ps1 takes every test process out of
// power throttling and raises it to above normal, for as long as this run lives: the power plan is
// left as it is)
if (process.platform === "win32" && !process.env.MARCAM_FULL_THROTTLED) {
  const here = dirname(fileURLToPath(import.meta.url));
  spawn("powershell", ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", join(here, "win-full-speed.ps1"), "-RootPid", String(process.pid)], { stdio: "ignore" }).unref();
  process.env.MARCAM_FULL_SPEED = "1";
}
const PAR = +process.env.MARCAM_PARALLEL || Math.max(1, Math.min(8, Math.floor(cpus().length / 5), Math.floor(totalmem() / 2 ** 30 / 8)));
const tree = process.env.MARCAM_FULL_TREE || join(beside, "marcam-full");
const etree = process.env.MARCAM_FULL_ENGINE_TREE || join(beside, "marcam-full-engine");
const treeOf = (part) => (part === "engine" ? etree : tree);
/** A tree clean, but for the suites' own pictures, which are tracked and drawn again by every run. */
const clean = (t = tree) => {
  git(t, "checkout", "--", "web/tests/screenshots");
  return git(t, "status", "--porcelain");
};
for (const t of new Set(parts.map(treeOf))) {
  if (!existsSync(t)) git(here, "worktree", "add", "--detach", t, commit);
  const dirty = clean(t);
  if (dirty) {
    console.log(`${t} is not clean:\n${dirty}`);
    process.exit(2);
  }
  git(t, "checkout", "--detach", commit);
}
const logs = join(beside, "pc-full-logs", commit.slice(0, 7));
mkdirSync(logs, { recursive: true });
// (as CI runs them: software GL, its slack; STEP and the GPU part are parts of their own)
const CI = { MARCAM_E2E_SOFTWARE_GL: "1", MARCAM_PERF_SLACK: "16", MARCAM_SKIP_STEP: "1", MARCAM_PARALLEL: String(PAR) };
const bare = { ...process.env };
for (const k of ["MARCAM_E2E_SOFTWARE_GL", "MARCAM_E2E_GPU", "MARCAM_PERF_SLACK", "MARCAM_GPU_LOCKED", "MARCAM_PART", "MARCAM_USEREYE_SHARD", "MARCAM_STRESS_SHARD", "MARCAM_USEREYE_FAST", "MARCAM_E2E_FAST", "MARCAM_TEST_LOCK", "MARCAM_PARALLEL", "MARCAM_FULL_HELD"]) delete bare[k];
const TIMED = 's=$(date +%s); "$@"; r=$?; echo "--- ran $(( $(date +%s) - s )) s"; exit $r';
const timed = (...cmd) => ["sh", ["-c", TIMED, "sh", ...cmd]];
const COMMAND = {
  step: timed("sh", "scripts/check-step.sh"),
  gpu: timed("node", "scripts/gpu-part.mjs"),
};
const ENV = { step: { MARCAM_E2E_SOFTWARE_GL: "1", MARCAM_PERF_SLACK: "16" }, gpu: {} };
// (12-07: the PC slept at 14:47 UTC six minutes into the stress part, and on waking its six shards
// sat idle for two hours, their browsers' connections gone, 1 s of CPU between them, the run waiting
// on them.) A part is alive while it prints, while one of its shards' logs grows (check.sh writes them
// as they go to pc-full-logs/<commit>/shards/<part>/<k>.out, MARCAM_SHARD_LOGS), or while its process
// tree uses CPU. One that has done none of these for MARCAM_FULL_STALL_MIN minutes (default 20), or
// that was running when the PC slept, is stopped, its whole tree (scripts/stall-watch.mjs), and run
// again once; a second stall fails it. The stopped run's log is kept as <part>.stalled-<n>.log.
const STALL_MS = (+process.env.MARCAM_FULL_STALL_MIN || 20) * 60000;
function run(part, attempt = 1) {
  const [cmd, args] = COMMAND[part] ?? ["sh", ["scripts/check.sh"]];
  const env = { ...bare, ...(ENV[part] ?? { ...CI, MARCAM_PART: part }) };
  // (each check's and test's time, kept with the logs: scripts/timing-report.mjs)
  env.MARCAM_TIMINGS_DIR = join(logs, "timings", part);
  env.MARCAM_SHARD_LOGS = join(logs, "shards");
  const name = join(logs, `${part}.log`);
  const log = createWriteStream(name);
  let out = "";
  return runWatched(cmd, args, { cwd: treeOf(part), env }, (d) => ((out += d), log.write(d)), { stallMs: STALL_MS, watch: [join(logs, "shards", part)] }).then(
    ({ code, stalled, error }) =>
      new Promise((done) =>
        log.end(() => {
          if (stalled) renameSync(name, join(logs, `${part}.stalled-${attempt}.log`));
          done({ code, out: out + (error ?? ""), stalled });
        }),
      ),
  );
}
function want_engine() {
  return parts.includes("engine");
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
if (want_engine()) spawnSync("cp", ["-r", join(tree, "web", "pkg", "."), join(etree, "web", "pkg")], { encoding: "utf8" });
console.log(`${commit.slice(0, 7)} in ${tree}${want_engine() ? ` (the engine part in ${etree})` : ""}, engine ${engineOf()}, ${PAR} browsers at once; logs in ${logs}`);
/** One part: run, read, its line written; its exit code. */
async function one(part) {
  const t0 = Date.now();
  console.log(`${new Date().toISOString()} ${part}...`);
  let { code, out, stalled } = await run(part);
  const restarted = stalled;
  if (stalled) {
    console.log(`${new Date().toISOString()} ${part}: STALLED (${stalled}), stopped; running it again`);
    clean(treeOf(part));
    ({ code, out, stalled } = await run(part, 2));
    // (stalled twice: failed, and said so)
    if (stalled) out += `\nFAIL  ${part} stalled twice (${stalled})\n`;
  }
  const left = clean(treeOf(part));
  const moved = git(treeOf(part), "rev-parse", "HEAD") !== commit || left !== "";
  const steps = [];
  let name = null;
  for (const l of out.split(/\r?\n/)) {
    const ran = /^--- ran (\d+) s$/.exec(l);
    if (ran) steps.push({ name: name ?? part, seconds: +ran[1] });
    // (a step without the lock says its own time)
    const timed = /^(?:--- (.*): ok, (\d+) s|CHECK FAILED {2}(.*) \((\d+) s\))$/.exec(l);
    if (timed) steps.push({ name: timed[1] ?? timed[3], seconds: +(timed[2] ?? timed[4]) });
    else if (l.startsWith("--- ") && !/: ok, \d+ s$/.test(l)) name = l.slice(4);
  }
  const failed = [...new Set(out.split(/\r?\n/).filter((l) => /^(FAIL\b|\d+ s FAIL\b|CHECK FAILED|GPU DRIVER RESET|GPU PART FAILED)|panicked at/.test(l)).map((l) => l.trim().slice(0, 300)))].slice(0, 40);
  const ok = code === 0 && !moved;
  const seconds = steps.reduce((n, s) => n + s.seconds, 0);
  const line = {
    commit, part, ok, at: new Date().toISOString(), seconds, wall: Math.round((Date.now() - t0) / 1000), parallel: PAR, waited: Math.max(0, Math.round((Date.now() - t0) / 1000) - seconds), engine: engineOf(),
    machine: { cpu: cpus()[0].model.trim(), threads: cpus().length, memory: Math.round(totalmem() / 2 ** 30) }, exit: code, ...(restarted ? { restarted } : {}), ...(moved ? { changed: left || "HEAD moved" } : {}), steps, failed,
  };
  appendFileSync(file, JSON.stringify(line) + "\n");
  console.log(`${line.at} ${part}: ${ok ? "passed" : "FAILED"}, ${Math.round(seconds / 60)} min (${Math.round(line.wall / 60)} min wall)${failed.length ? `\n  ${failed.slice(0, 10).join("\n  ")}` : ""}`);
  return code;
}
// (the engine beside the rest; STEP, then e2e beside usereye, then stress; the GPU part alone at the end)
const want = new Set(parts);
const go = (p) => (want.has(p) ? one(p) : Promise.resolve(0));
const started = Date.now();
const engine = go("engine");
let reset = false;
for (const group of [["step"], ["e2e", "usereye"], ["stress"]]) {
  // (86: the GPU driver reset under a test: nothing more runs)
  if ((await Promise.all(group.map(go))).includes(86)) {
    reset = true;
    break;
  }
}
if ((await engine) === 86) reset = true;
if (!reset) await go("gpu");
console.log(`the run: ${Math.round((Date.now() - started) / 60000)} min wall, ${PAR} browsers at once`);
process.exit(say(commit) ? 0 : 1);
