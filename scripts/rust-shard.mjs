// The full suite's Rust tests in shards (CI: the engine part as jobs engine-1..n, MARCAM_RUST_SHARD=k/n;
// Mar, 2026-12-04: the engine job, 64 min on Ubuntu, was the slowest gating job). Every test target of the
// default members runs in exactly one shard, through scripts/cargo-test-timed.mjs (its times, its one
// automatic retry), one invocation per package (`--test` names a target of each package given):
//   shard 1: marcam-cli, marcam-fixtures, marcam-capi, marcam-core's unit tests and doc tests (the job that
//            also runs the engine part's other steps: lints, GPU, SolidCraft, C ABI, ...)
//   shards 2..n: marcam-core's integration tests and marcam-wasm, longest first to the least loaded
//            shard, by the seconds below. A test target of marcam-core is a binary of several files
//            (crates/marcam-core/tests/<name>/main.rs: fast, rotary, vise, project, survey, phase_hook)
//            or a file of its own (crates/marcam-core/tests/<name>.rs); one not listed: 30 s
//   node scripts/rust-shard.mjs <k>/<n> [--list]      (--list: what shard k runs, nothing run)
import { spawnSync } from "node:child_process";
import { existsSync, readdirSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
// (seconds: chug's run of all six on 0099c037's tests, 2026-12-24, 8 test threads beside other work; a
// binary's tests' sum over 4 threads, or its slowest test where that is longer)
const COST = {
  vise: 506, rotary: 406, project: 381, fast: 184, survey: 106, phase_hook: 18,
  // (marcam-wasm, all its targets: fuzz.rs's fuzz_plan_and_simulate alone 491 s on the PC)
  "marcam-wasm": 520,
};
const UNKNOWN = 30;

const spec = /^(\d+)\/(\d+)$/.exec(process.argv[2] || "");
if (!spec || +spec[1] < 1 || +spec[1] > +spec[2] || +spec[2] < 2) {
  console.error("usage: node scripts/rust-shard.mjs <k>/<n> [--list]   (n >= 2, 1 <= k <= n)");
  process.exit(2);
}
const [k, n] = [+spec[1], +spec[2]];

/** Shard k's cargo invocations: [label, cargo test arguments]. */
function plan() {
  if (k === 1)
    return [
      ["all-1-crates", ["--no-fail-fast", "-p", "marcam-cli", "-p", "marcam-fixtures", "-p", "marcam-capi"]],
      ["all-1-core-unit", ["--no-fail-fast", "-p", "marcam-core", "--lib"]],
      ["all-1-core-doc", ["--no-fail-fast", "-p", "marcam-core", "--doc"]],
    ];
  // (the test targets as cargo finds them: <name>.rs, or <name>/main.rs; one not timed yet, new since: UNKNOWN)
  const tests = join(root, "crates/marcam-core/tests");
  const targets = readdirSync(tests)
    .map((f) => (f.endsWith(".rs") ? f.slice(0, -3) : existsSync(join(tests, f, "main.rs")) ? f : ""))
    .filter(Boolean);
  const units = [...targets.map((t) => [t, COST[t] ?? UNKNOWN]), ["marcam-wasm", COST["marcam-wasm"]]];
  // (ties by name, so that every shard computes the same split)
  units.sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0]));
  const load = Array(n - 1).fill(0);
  const mine = [];
  for (const [u, c] of units) {
    const s = load.indexOf(Math.min(...load));
    load[s] += c;
    if (s === k - 2) mine.push(u);
  }
  console.log(`(shard ${k}/${n}: about ${load[k - 2]} s of tests; shards 2..${n}: ${load.join(", ")} s)`);
  const out = [];
  const core = mine.filter((u) => u !== "marcam-wasm").sort();
  if (core.length) out.push([`all-${k}-core`, ["--no-fail-fast", "-p", "marcam-core", ...core.flatMap((t) => ["--test", t])]]);
  if (mine.includes("marcam-wasm")) out.push([`all-${k}-wasm`, ["--no-fail-fast", "-p", "marcam-wasm"]]);
  return out;
}

const runs = plan();
if (process.argv.includes("--list")) {
  for (const [label, args] of runs) console.log(`${label}: cargo test ${args.join(" ")}`);
  process.exit(0);
}
let red = 0;
for (const [label, args] of runs) {
  console.log(`--- cargo test ${args.join(" ")}`);
  const r = spawnSync(process.execPath, [join(root, "scripts/cargo-test-timed.mjs"), label, ...args], { stdio: "inherit", cwd: root });
  if (r.status !== 0) {
    console.log(`(${label}: exit ${r.status ?? r.signal})`);
    red = r.status || 1;
  }
}
process.exit(red);
