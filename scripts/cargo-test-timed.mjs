// `cargo test` with each test's time kept (Mar: the full suite's slowest tests, the PC against
// GitHub): libtest's own JSON report (--format json --report-time, allowed on stable through
// RUSTC_BOOTSTRAP=1 for the test binaries only), read as it comes and printed as cargo would ("test
// name ... ok"), a failing test's output in full; the times to <MARCAM_TIMINGS_DIR, default
// timings/>/rust-<label>.json: { label, ms, checks: [{ name, section (the test binary), ms, pass }] }.
// Exits as cargo did.
//   node scripts/cargo-test-timed.mjs <label> <cargo test arguments...> [-- <test binary arguments>]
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

const child = spawn("cargo", ["test", ...cargoArgs, "--", ...binArgs, "-Z", "unstable-options", "--format", "json", "--report-time"], {
  cwd: root,
  env: { ...process.env, RUSTC_BOOTSTRAP: "1" },
  stdio: ["ignore", "pipe", "pipe"],
});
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
// cargo's own lines (compiling, "Running tests/x.rs (...)"): as they are; the test binary being run
lines(child.stderr, (l) => {
  const m = /^\s*Running (?:unittests )?(\S+)/.exec(l);
  if (m) binary = m[1].replaceAll("\\", "/");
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
  if (e.type === "suite" && e.event === "started") {
    process.stdout.write(`\nrunning ${e.test_count} tests (${binary})\n`);
  } else if (e.type === "suite" && e.event !== "started") {
    process.stdout.write(`test result: ${e.event}. ${e.passed} passed; ${e.failed} failed; ${e.ignored} ignored; finished in ${(e.exec_time ?? 0).toFixed(2)}s\n`);
  } else if (e.type === "test" && e.event === "timeout") {
    // (libtest's note on a test running over 60 s: not its result, which comes later)
    process.stdout.write(`test ${e.name} has been running for over 60 seconds
`);
  } else if (e.type === "test" && e.event !== "started") {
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
child.on("close", (code) => {
  for (const f of failed) process.stdout.write(`\n---- ${f.name} (${f.binary}) ----\n${f.stdout}\n`);
  if (failed.length) process.stdout.write(`\nfailures:\n${failed.map((f) => `    ${f.name}`).join("\n")}\n`);
  try {
    const dir = process.env.MARCAM_TIMINGS_DIR || join(root, "timings");
    mkdirSync(dir, { recursive: true });
    writeFileSync(join(dir, `rust-${label}.json`), JSON.stringify({ script: `rust-${label}`, started: new Date(Date.now() - (performance.now() - t0)).toISOString(), ms: Math.round(performance.now() - t0), counts, checks }, null, 1));
  } catch (e) {
    process.stdout.write(`(timings not written: ${e.message})\n`);
  }
  process.exit(code ?? 1);
});
