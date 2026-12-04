// The full suite's Rust tests in shards (CI: the engine part as jobs engine-1..n, MARCAM_RUST_SHARD=k/n;
// Mar, 2026-12-04: the engine job, 64 min on Ubuntu, was the slowest gating job). Every test target of the
// default members runs in exactly one shard, through scripts/cargo-test-timed.mjs (its times, its one
// automatic retry), one invocation per package (`--test` names a target of each package given):
//   shard 1: marcam-cli, marcam-fixtures, marcam-capi, marcam-core's unit tests and doc tests (the job that
//            also runs the engine part's other steps: lints, GPU, SolidCraft, C ABI, ...)
//   shards 2..n: marcam-core's integration tests (crates/marcam-core/tests/*.rs) and marcam-wasm, longest
//            first to the least loaded shard, by the seconds below (the PC's full run of a79007b, a test
//            binary's slowest test or its tests' sum over 4 threads; a file not listed: 30 s)
//   node scripts/rust-shard.mjs <k>/<n> [--list]      (--list: what shard k runs, nothing run)
import { spawnSync } from "node:child_process";
import { readdirSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const COST = {
  rough_edge: 361, left3d: 290, collision: 261, indexed_rough: 179, plan_cache: 174,
  rotary_adaptive_finish: 170, bar_pocket: 145, pocket_open: 129, stock_shapes: 122, tapered: 97,
  finish_test: 95, adaptive_finish: 94, rotary_pocket: 83, rough_rapids: 79, steep_rotary: 71,
  project_toml: 56, smoothing: 53, exact_mesh: 51, steep_finish: 45, pocket_floor: 41, faces: 40,
  bites: 32, rapid_voxels: 28, indexed: 27, sim: 26, flowline_sides: 25, leads: 23, rotary_offset: 19,
  timing: 17, x_range: 16, passes: 14, parting: 13, finish: 11, adaptive: 10, exact_block: 9, relief: 9,
  resolution: 8, engrave: 7, work_progress: 7, carry: 6,
  // (marcam-wasm, all its targets: fuzz.rs's fuzz_plan_and_simulate alone 491 s)
  "marcam-wasm": 520,
};
// (5 s or less on the PC)
const SMALL = new Set(`
  bar_axis bore boundary_offset bundle contour_tabs controller_time custom cutting_data edges exact_grid
  export finish_slider golden gouge25d in_process jaws kinematics leave leave_rotary makera_downloads
  orient pickables picks_moved pocket post_options profile_input ramp rapids_3d rest rotary_deburr
  rotary_feed rotary_flowline rotary_parallel setup_kind surface_pick three_axis tool_numbers wall_cells
  waterline wcs
`.split(/s+/).filter(Boolean));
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
  // (a file not timed yet, new since: UNKNOWN)
  const files = readdirSync(join(root, "crates/marcam-core/tests")).filter((f) => f.endsWith(".rs")).map((f) => f.slice(0, -3));
  const units = [...files.map((f) => [f, COST[f] ?? (SMALL.has(f) ? 5 : UNKNOWN)]), ["marcam-wasm", COST["marcam-wasm"]]];
  // (ties by name, so that every shard computes the same split)
  units.sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0]));
  const load = Array(n - 1).fill(0);
  const mine = [];
  for (const [u, c] of units) {
    const s = load.indexOf(Math.min(...load));
    load[s] += c;
    if (s === k - 2) mine.push(u);
  }
  console.log(`(shard ${k}/${n}: about ${load[k - 2]} s of tests on the PC; shards 2..${n}: ${load.join(", ")} s)`);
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
