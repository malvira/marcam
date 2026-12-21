// One automatic retry for the full suite's browser harnesses (Mar, 2026-12-04): a check that fails is
// run again once, by itself. If it passes then, it is said as `FLAKY  <name>` (not FAIL), and the step
// passes; scripts/full-suite.mjs lists the flaky checks so that a fix gets queued. If it fails again it
// is red as before. Nothing is skipped or switched off.
//
//   node scripts/retry.mjs <harness.mjs> [its arguments...]     (scripts/check.sh's full suite)
//
// The first run's output goes through as it comes, its `FAIL  x` lines said as `failed once  x` (they
// are not the verdict yet). Then each failure is run again by itself, in a fresh process, its output as
// it comes:
//   usereye.mjs    its section (MARCAM_USEREYE_SECTIONS); a run that stopped in a section: that
//                  section by itself, and the sections after it (MARCAM_USEREYE_AFTER) as a first run
//                  of their own (with their own retry); a check of the core path: the whole run
//   stress.mjs     the scenario (--only scenarios --match), or the monkey's seed (--only monkey --seeds)
//   viewmonkey.mjs the seed (--seed)
//   simfuzz.mjs    the seed (--seed, --cases 1)
//   any other      the whole harness (e2e.mjs has no smaller part)
// A run that exited non-zero with no FAIL line (a crash) is run again whole. Exit 86 (the GPU driver
// reset, web/tests/gpu_guard.mjs) is never retried. MARCAM_NO_RETRY=1 (the fast suite): none.
import { spawn } from "node:child_process";
import { basename } from "node:path";

const [script, ...args] = process.argv.slice(2);
if (!script) {
  console.log("usage: node scripts/retry.mjs <harness.mjs> [arguments...]");
  process.exit(2);
}
const name = basename(script, ".mjs");
const SHARDS = ["MARCAM_USEREYE_SHARD", "MARCAM_STRESS_SHARD"];

/** Runs node <script> <args>; each line to `line` (which may change it) and printed; resolves the exit code. */
function run(a, env, line = (l) => l) {
  return new Promise((resolve) => {
    const child = spawn(process.execPath, [script, ...a], { env, stdio: ["ignore", "pipe", "pipe"] });
    for (const [stream, out] of [[child.stdout, process.stdout], [child.stderr, process.stderr]]) {
      let buf = "";
      stream.setEncoding("utf8");
      const flush = (l) => out.write(line(l.replace(/\r$/, "")) + "\n");
      stream.on("data", (d) => {
        buf += d;
        let i;
        while ((i = buf.indexOf("\n")) >= 0) {
          flush(buf.slice(0, i));
          buf = buf.slice(i + 1);
        }
      });
      stream.on("end", () => buf && flush(buf));
    }
    child.on("close", (code, signal) => resolve(code ?? (signal ? 1 : 0)));
  });
}
/** Drops `--flag value` pairs (and lone flags in `lone`) from an argument list. */
const without = (a, flags, lone = []) => {
  const out = [];
  for (let i = 0; i < a.length; i++) {
    if (flags.includes(a[i])) i++;
    else if (!lone.includes(a[i])) out.push(a[i]);
  }
  return out;
};
const argOf = (k) => (args.includes(k) ? args[args.indexOf(k) + 1] : null);

if (process.env.MARCAM_NO_RETRY) {
  process.exit(await run(args, process.env));
}

// ---- the first run
const fails = [];
let section = null;
const first = await run(args, process.env, (l) => {
  const sec = /^--- section: (.*)$/.exec(l);
  if (sec) section = sec[1];
  if (/^FAIL /.test(l)) {
    fails.push({ line: l, check: l.replace(/^FAIL\s+/, "").split(/ {2}\(/)[0].trim(), section });
    return `failed once  ${l.replace(/^FAIL\s+/, "")}`;
  }
  return l;
});
if (first === 0 && !fails.length) process.exit(0);
if (first === 86) {
  for (const f of fails) console.log(f.line);
  process.exit(86);
}
// (87: a timing test the llm-server kept from being judged, run again already: web/tests/gpu_guard.mjs)
if (first === 87) process.exit(87);

// ---- what is run again: [{ what, args, env, fails, raw }] (raw: a first run of its own, through this script)
const units = [];
const fresh = () => {
  const env = { ...process.env, MARCAM_RETRY: "1" };
  for (const k of [...SHARDS, "MARCAM_USEREYE_AFTER"]) delete env[k];
  return env;
};
const whole = (why) => units.push({ what: `${name} (${why})`, args, env: { ...process.env, MARCAM_RETRY: "1" }, fails });
if (!fails.length) whole(`exited ${first} with no FAIL line`);
else if (name === "usereye") {
  const base = without(args, ["--only"], ["--fast"]);
  if (fails.some((f) => !f.section)) whole("a check of its core path");
  else {
    const bySection = new Map();
    for (const f of fails) bySection.set(f.section, [...(bySection.get(f.section) || []), f]);
    for (const [s, fs] of bySection) units.push({ what: s, args: base, env: { ...fresh(), MARCAM_USEREYE_SECTIONS: JSON.stringify([s]) }, fails: fs });
    // (stopped in a section: the ones after it had not run)
    const stopped = fails.find((f) => /^the path could be followed/.test(f.check));
    if (stopped) units.push({ what: `the sections after "${stopped.section}"`, args, env: { ...process.env, MARCAM_USEREYE_AFTER: stopped.section }, fails: [], raw: true });
  }
} else if (name === "stress") {
  const steps = argOf("--steps");
  for (const f of fails) {
    const sc = /^scenario: (.*)$/.exec(f.check);
    const seed = /^monkey seed (\d+)$/.exec(f.check);
    if (sc) units.push({ what: f.check, args: ["--only", "scenarios", "--match", sc[1]], env: fresh(), fails: [f] });
    else if (seed) units.push({ what: f.check, args: ["--only", "monkey", "--seeds", seed[1], ...(steps ? ["--steps", steps] : [])], env: fresh(), fails: [f] });
  }
  if (units.length !== fails.length) {
    units.length = 0;
    whole("a failure outside its scenarios and seeds");
  }
} else if (name === "viewmonkey" || name === "simfuzz") {
  const seeds = new Map();
  for (const f of fails) {
    const m = /^seed (\d+)/.exec(f.check);
    if (!m) {
      seeds.clear();
      break;
    }
    seeds.set(m[1], [...(seeds.get(m[1]) || []), f]);
  }
  if (!seeds.size) whole("a failure outside its seeds");
  else
    for (const [seed, fs] of seeds) {
      const a = name === "viewmonkey"
        ? [...without(args, ["--seeds", "--seed"]), "--seed", seed]
        : [...without(args, ["--seed", "--cases"]), "--seed", seed, "--cases", "1"];
      units.push({ what: `seed ${seed}`, args: a, env: fresh(), fails: fs });
    }
} else whole("no smaller part to run");

// ---- each again, by itself
let red = false;
for (const u of units) {
  if (u.raw) {
    console.log(`\n--- ${name}: ${u.what}, a run of its own (stopped before them)`);
    const code = await new Promise((resolve) => {
      const child = spawn(process.execPath, [process.argv[1], script, ...u.args], { env: u.env, stdio: "inherit" });
      child.on("close", (c) => resolve(c ?? 1));
    });
    if (code !== 0) red = true;
    continue;
  }
  console.log(`\n--- ${name}: retry of ${u.what}, by itself`);
  let again = false;
  const code = await run(u.args, u.env, (l) => {
    if (/^FAIL /.test(l)) again = true;
    return l;
  });
  if (code === 86) process.exit(86);
  if (code === 0 && !again) for (const f of u.fails.length ? u.fails : [{ check: u.what }]) console.log(`FLAKY  ${name}: ${f.check}`);
  else {
    red = true;
    console.log(`--- ${name}: ${u.what} failed again`);
  }
}
process.exit(red ? 1 : 0);
