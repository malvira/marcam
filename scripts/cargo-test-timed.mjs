// `cargo test` with each test's time kept (Mar: the full suite's slowest tests, the PC against
// GitHub): libtest's own JSON report (--format json --report-time, allowed on stable through
// RUSTC_BOOTSTRAP=1 for the test binaries only), read as it comes and printed as cargo would ("test
// name ... ok"), a failing test's output in full; the times to <MARCAM_TIMINGS_DIR, default
// timings/>/rust-<label>.json: { label, ms, checks: [{ name, section (the test binary), ms, pass }] }.
// Exits as cargo did, but for a test that failed once and passed by itself (below).
//   node scripts/cargo-test-timed.mjs <label> <cargo test arguments...> [-- <test binary arguments>]
//
// One automatic retry (Mar, 2026-12-04): each failed test is run once more, by itself (its test target
// alone, --exact). Passed then: `FLAKY  <name>`, and not a failure; failed again: red as before.
// MARCAM_NO_RETRY=1 (the fast suite): none.
import { spawn } from "node:child_process";
import { mkdirSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const [label, ...rest] = process.argv.slice(2);
const dash = rest.indexOf("--");
const cargoArgs = dash < 0 ? rest : rest.slice(0, dash);
const binArgs = dash < 0 ? [] : rest.slice(dash + 1);
const t0 = performance.now();
const checks = [];
const failed = [];
let binary = "";
let counts = { passed: 0, failed: 0, ignored: 0 };
// (what a retry cannot mend: a build that failed, a test binary that ended without its results)
let broken = "";
const running = new Set();

const lines = (stream, on) => {
  let buf = "";
  stream.setEncoding("utf8");
  stream.on("data", (d) => {
    buf += d;
    let i;
    while ((i = buf.indexOf("\n")) >= 0) {
      on(buf.slice(0, i).replace(/\r$/, ""));
      buf = buf.slice(i + 1);
    }
  });
  stream.on("end", () => buf && on(buf));
};
/** One `cargo test`, libtest's JSON events to `on`; cargo's own lines (compiling, "Running tests/x.rs
 *  (...)") as they are, the test binary being run kept in `binary`. Resolves cargo's exit code. */
function cargoTest(cargoArgs, binArgs, on) {
  return new Promise((resolve) => {
    const child = spawn("cargo", ["test", ...cargoArgs, "--", ...binArgs, "-Z", "unstable-options", "--format", "json", "--report-time"], {
      cwd: root,
      env: { ...process.env, RUSTC_BOOTSTRAP: "1" },
      stdio: ["ignore", "pipe", "pipe"],
    });
    lines(child.stderr, (l) => {
      const m = /^\s*Running (?:unittests )?(\S+)/.exec(l);
      if (m) binary = m[1].replaceAll("\\", "/");
      if (/could not compile|^error\[E\d+\]|^error: (failed to|could not|no )/.test(l)) broken ||= l;
      process.stderr.write(l + "\n");
    });
    lines(child.stdout, (l) => {
      let e;
      try {
        e = JSON.parse(l);
      } catch {
        // (a test's own print outside the report: as it is)
        process.stdout.write(l + "\n");
        return;
      }
      on(e);
    });
    child.on("close", (code) => resolve(code ?? 1));
  });
}

const code = await cargoTest(cargoArgs, binArgs, (e) => {
  if (e.type === "suite" && e.event === "started") {
    process.stdout.write(`\nrunning ${e.test_count} tests (${binary})\n`);
  } else if (e.type === "suite" && e.event !== "started") {
    process.stdout.write(`test result: ${e.event}. ${e.passed} passed; ${e.failed} failed; ${e.ignored} ignored; finished in ${(e.exec_time ?? 0).toFixed(2)}s\n`);
  } else if (e.type === "test" && e.event === "started") {
    running.add(`${binary} ${e.name}`);
  } else if (e.type === "test" && e.event === "timeout") {
    // (libtest's note on a test running over 60 s: not its result, which comes later)
    process.stdout.write(`test ${e.name} has been running for over 60 seconds\n`);
  } else if (e.type === "test" && e.event !== "started") {
    running.delete(`${binary} ${e.name}`);
    const ms = Math.round((e.exec_time ?? 0) * 1000);
    const pass = e.event === "ok";
    if (e.event === "ignored") counts.ignored++;
    else {
      checks.push({ name: e.name, section: binary, ms, pass });
      counts[pass ? "passed" : "failed"]++;
    }
    process.stdout.write(`test ${e.name} ... ${e.event}${e.event === "ignored" ? "" : ` (${(ms / 1000).toFixed(2)} s)`}\n`);
    if (!pass && e.event !== "ignored") failed.push({ name: e.name, binary, stdout: e.stdout || "" });
  }
});
for (const f of failed) process.stdout.write(`\n---- ${f.name} (${f.binary}) ----\n${f.stdout}\n`);
if (failed.length) process.stdout.write(`\nfailures:\n${failed.map((f) => `    ${f.name}`).join("\n")}\n`);

let red = code !== 0;
if (running.size) broken ||= `ended without a result: ${[...running].slice(0, 5).join(", ")}`;
if (failed.length && !process.env.MARCAM_NO_RETRY) {
  // (the arguments without their choice of targets: the failed test's own target instead)
  const base = [];
  for (let i = 0; i < cargoArgs.length; i++) {
    if (["--test", "--bin", "--example", "--bench"].includes(cargoArgs[i])) i++;
    else if (!["--lib", "--bins", "--tests", "--doc", "--examples", "--benches", "--all-targets"].includes(cargoArgs[i])) base.push(cargoArgs[i]);
  }
  const still = [];
  for (const f of failed) {
    // (a test target is tests/<name>.rs or, a binary of several files, tests/<name>/main.rs)
    const t = /^tests\/([^/]+)(?:\/main)?\.rs$/.exec(f.binary)?.[1];
    const b = /^src\/bin\/(.+)\.rs$/.exec(f.binary)?.[1];
    const target = t ? ["--test", t] : b ? ["--bin", b] : /^src\/main\.rs$/.test(f.binary) ? ["--bins"] : ["--lib"];
    process.stdout.write(`\n--- retry of ${f.name} (${f.binary}), by itself\n`);
    let ok = false;
    let bad = false;
    const again = await cargoTest([...base, ...target], [...binArgs.filter((a) => a !== "--include-ignored" && a !== "--ignored"), "--exact", f.name], (e) => {
      if (e.type !== "test" || e.name !== f.name || e.event === "started" || e.event === "timeout") return;
      process.stdout.write(`test ${e.name} ... ${e.event} (${(e.exec_time ?? 0).toFixed(2)} s)\n`);
      if (e.event === "ok") ok = true;
      else {
        bad = true;
        if (e.stdout) process.stdout.write(e.stdout + "\n");
      }
    });
    if (again === 0 && ok && !bad) process.stdout.write(`FLAKY  ${f.name} (${f.binary}): failed once, passed by itself\n`);
    else still.push(f);
  }
  if (still.length) process.stdout.write(`\nfailed again:\n${still.map((f) => `    ${f.name}`).join("\n")}\n`);
  // (red: a test failed again; cargo's exit code says only that tests failed, they are all accounted for)
  red = still.length > 0 || !!broken;
  if (broken) process.stdout.write(`\nnot mended by a retry: ${broken}\n`);
}
try {
  const dir = process.env.MARCAM_TIMINGS_DIR || join(root, "timings");
  mkdirSync(dir, { recursive: true });
  writeFileSync(join(dir, `rust-${label}.json`), JSON.stringify({ script: `rust-${label}`, started: new Date(Date.now() - (performance.now() - t0)).toISOString(), ms: Math.round(performance.now() - t0), counts, checks }, null, 1));
} catch (e) {
  process.stdout.write(`(timings not written: ${e.message})\n`);
}
process.exit(red ? code || 1 : 0);
