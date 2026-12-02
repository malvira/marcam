// The slowest tests of a full run, and the PC against GitHub (Mar): reads the timings that
// scripts/check.sh leaves (web/tests/timings.mjs, scripts/cargo-test-timed.mjs, sections.jsonl), from
// a PC full run (pc-full-logs/<commit>/timings) and from GitHub's check-* artifacts (downloaded and
// unpacked into one folder), and prints the slowest checks with both times and their ratio, then
// the steps' totals.
//   node scripts/timing-report.mjs --pc <folder> [--gh <folder>] [--top 40] [--json out.json]
// Either side alone works; the ratio needs both.
import { existsSync, readdirSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const argv = process.argv.slice(2);
const opt = (k) => (argv.includes(k) ? argv[argv.indexOf(k) + 1] : null);
const top = Number(opt("--top") || 40);

/** Every file under `dir` (recursively) whose name matches `re`. */
function files(dir, re, out = []) {
  if (!dir || !existsSync(dir)) return out;
  for (const e of readdirSync(dir)) {
    const f = join(dir, e);
    if (statSync(f).isDirectory()) files(f, re, out);
    else if (re.test(e)) out.push(f);
  }
  return out;
}
/** A side's checks (key: script / section / name, ms summed over runs of it) and steps' totals. */
function read(dir) {
  const checks = new Map();
  for (const f of files(dir, /\.json$/)) {
    let j;
    try {
      j = JSON.parse(readFileSync(f, "utf8"));
    } catch {
      continue;
    }
    for (const c of j.checks || []) {
      const key = `${j.script.replace(/-\d+of\d+$/, "")} | ${c.section || ""} | ${c.name}`;
      const x = checks.get(key) || { script: j.script, section: c.section || "", name: c.name, ms: 0, fails: 0 };
      x.ms += c.ms;
      if (!c.pass) x.fails++;
      checks.set(key, x);
    }
  }
  const steps = new Map();
  for (const f of files(dir, /^sections\.jsonl$/)) {
    for (const l of readFileSync(f, "utf8").split("\n").filter(Boolean)) {
      try {
        const s = JSON.parse(l);
        const name = s.name.replace(/ \d+\/\d+$/, "");
        steps.set(name, (steps.get(name) || 0) + s.s);
      } catch {}
    }
  }
  return { checks, steps };
}
const pc = read(opt("--pc"));
const gh = read(opt("--gh"));
const keys = [...new Set([...pc.checks.keys(), ...gh.checks.keys()])];
const rows = keys.map((k) => {
  const a = pc.checks.get(k), b = gh.checks.get(k);
  const x = a || b;
  return { script: x.script, section: x.section, name: x.name, pc: a ? a.ms / 1000 : null, gh: b ? b.ms / 1000 : null, ratio: a && b && a.ms > 0 ? b.ms / a.ms : null, fails: (a?.fails || 0) + (b?.fails || 0) };
});
rows.sort((p, q) => Math.max(q.pc ?? 0, q.gh ?? 0) - Math.max(p.pc ?? 0, p.gh ?? 0));
const s = (v) => (v == null ? "-" : v.toFixed(1));
const cut = (t, n) => (t.length > n ? t.slice(0, n - 1) + "…" : t);
console.log(`The ${Math.min(top, rows.length)} slowest of ${rows.length} checks (seconds; GitHub / PC)`);
console.log(`${"PC".padStart(8)} ${"GitHub".padStart(8)} ${"ratio".padStart(6)}  test`);
for (const r of rows.slice(0, top)) console.log(`${s(r.pc).padStart(8)} ${s(r.gh).padStart(8)} ${(r.ratio == null ? "-" : r.ratio.toFixed(2)).padStart(6)}  ${cut(`${r.script}${r.section ? ` › ${r.section}` : ""} › ${r.name}`, 140)}${r.fails ? `  (failed ${r.fails})` : ""}`);
const stepNames = [...new Set([...pc.steps.keys(), ...gh.steps.keys()])].sort((p, q) => Math.max(gh.steps.get(q) ?? 0, pc.steps.get(q) ?? 0) - Math.max(gh.steps.get(p) ?? 0, pc.steps.get(p) ?? 0));
if (stepNames.length) {
  console.log(`\nSteps (check.sh), seconds`);
  console.log(`${"PC".padStart(8)} ${"GitHub".padStart(8)} ${"ratio".padStart(6)}  step`);
  for (const n of stepNames) {
    const a = pc.steps.get(n), b = gh.steps.get(n);
    console.log(`${(a ?? "-").toString().padStart(8)} ${(b ?? "-").toString().padStart(8)} ${(a && b ? (b / a).toFixed(2) : "-").padStart(6)}  ${n}`);
  }
}
if (opt("--json")) writeFileSync(opt("--json"), JSON.stringify({ checks: rows, steps: stepNames.map((n) => ({ name: n, pc: pc.steps.get(n) ?? null, gh: gh.steps.get(n) ?? null })) }, null, 1));
