// What the full suite (CI, scripts/check.sh without --fast) found, from GitHub's public API: its last
// finished run (the nightly on main, or a tag full-*), each job, the checks that failed.
//
//   node scripts/full-suite.mjs            (exit 1 when a gating job is red, not pre-existing)
//   node scripts/full-suite.mjs --run <id>
//
// Gating and monitor jobs (Mar, 2026-12-04): what gates a stable (:8001) is every Ubuntu job (engine,
// e2e, usereye, stress), STEP import and the Windows engine (with the GPU part on the PC,
// scripts/gpu-part.mjs). Windows' e2e, usereye and stress run on as monitors: their reds are listed for
// the fix queue, and do not make this exit 1.
// Flaky checks (Mar, 2026-12-04): a check that failed once and passed when run again by itself
// (scripts/retry.mjs) leaves its job green; they are listed, for the fix queue.
// Pre-existing reds (Mar, 2026-12-04): a gating job whose failures were all red on the current stable too
// (the latest stable-v* tag's commit, its last full run, the same OS) does not block the next stable; it is
// listed as pre-existing, for the fix queue.
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const repo = "malvira/marcam";
const api = async (p) => {
  const headers = { accept: "application/vnd.github+json" };
  if (process.env.GITHUB_TOKEN) headers.authorization = `Bearer ${process.env.GITHUB_TOKEN}`;
  const r = await fetch(`https://api.github.com/repos/${repo}/${p}`, { headers });
  if (!r.ok) throw new Error(`${p}: HTTP ${r.status}`);
  return r.json();
};
/** Whether a job's red blocks a stable: every job but Windows' browser ones (e2e, usereye, stress). */
const gating = (job) => !/windows/i.test(job) || !/\b(e2e|usereye|stress)\b/.test(job);
const os = (job) => (/windows/i.test(job) ? "windows" : "ubuntu");

const at = process.argv.indexOf("--run");
const run = at > 0
  ? await api(`actions/runs/${process.argv[at + 1]}`)
  : (await api("actions/workflows/ci.yml/runs?status=completed&per_page=10")).workflow_runs.find((r) => r.conclusion !== "cancelled" && r.conclusion !== "skipped");
if (!run) {
  console.log("no finished full run");
  process.exit(2);
}
console.log(`full suite, run ${run.id} of ${run.head_sha.slice(0, 7)} (${run.head_branch}, ${run.event}, ${run.created_at}): ${run.conclusion ?? run.status}`);

const cache = join(tmpdir(), "marcam-full-suite");
/** A run's jobs, each with its failure lines (red jobs) and its FLAKY lines, from their annotations: only
 *  the jobs that have some, by the check suite's counts; a finished job's kept in the temp folder, so that
 *  sweeps stay within the API's 60 calls an hour without a token. */
async function jobsOf(run) {
  const counts = new Map((await api(`check-suites/${run.check_suite_id}/check-runs?per_page=100`)).check_runs.map((c) => [c.id, c.output?.annotations_count ?? 1]));
  const annotations = async (job) => {
    if (counts.get(job.id) === 0) return [];
    const f = join(cache, `${job.id}.json`);
    if (job.conclusion != null && existsSync(f)) return JSON.parse(readFileSync(f, "utf8"));
    const notes = await api(`check-runs/${job.id}/annotations?per_page=100`);
    if (job.conclusion != null) {
      mkdirSync(cache, { recursive: true });
      writeFileSync(f, JSON.stringify(notes));
    }
    return notes;
  };
  // (the lines of the annotations titled `title` that match `keep`: the workflow writes the log's end there)
  const said = async (job, title, keep) => {
    const lines = new Set();
    for (const a of (await annotations(job)).filter((a) => title.test(a.title || "")))
      for (const l of a.message.split("\n")) if (keep.test(l)) lines.add(l.trim());
    return [...lines];
  };
  const out = [];
  for (const job of (await api(`actions/runs/${run.id}/jobs?per_page=100`)).jobs) {
    // (red by the checks' own steps, not by a step that only reports: full-20's jobs went red on the
    // flaky report's exit code with every check passed; a job cancelled or timed out is red)
    const report = (s) => /^(report |keep |knob timing)/.test(s.name);
    const red = job.conclusion != null && job.conclusion !== "success" && job.conclusion !== "skipped" &&
      (job.conclusion !== "failure" || (job.steps || []).some((s) => s.conclusion === "failure" && !report(s)));
    out.push({
      job,
      red,
      flaky: await said(job, /^flaky checks$/, /^FLAKY/),
      lines: red ? await said(job, /failed$/, /^(FAIL|CHECK FAILED|FULL SUITE FAILED|[A-Za-z]*Error)|panicked at|^error/) : [],
    });
  }
  return out;
}
/** What a failure line names, the same from run to run: a check's name without its details, a panic's
 *  place without the thread's number; numbers as #. Summaries (a step failed, the suite failed) name none. */
const key = (l) => {
  if (/^(CHECK FAILED|FULL SUITE FAILED)|^error: (\d+ targets? failed|test failed)/.test(l)) return null;
  const k = /^FAIL\s/.test(l) ? l.replace(/^FAIL\s+/, "").split(/ {2}\(/)[0] : l.replace(/\(\d+\)/g, "");
  return k.replace(/\d+(\.\d+)?/g, "#").trim();
};
const keys = (lines) => lines.map(key).filter(Boolean);

const jobs = await jobsOf(run);

// ---- the current stable's full run (R5): its failures, by OS
let stable = null;
try {
  const refs = await api("git/matching-refs/tags/stable-v");
  const newest = refs
    .map((r) => ({ r, n: (/stable-v(\d+)\.(\d+)\.(\d+)$/.exec(r.ref) || []).slice(1).map(Number) }))
    .filter((x) => x.n.length === 3)
    .sort((a, b) => b.n[0] - a.n[0] || b.n[1] - a.n[1] || b.n[2] - a.n[2])[0];
  if (newest) {
    let sha = newest.r.object.sha;
    if (newest.r.object.type === "tag") sha = (await api(`git/tags/${sha}`)).object.sha;
    const name = newest.r.ref.replace("refs/tags/", "");
    const sr = (await api(`actions/workflows/ci.yml/runs?head_sha=${sha}&status=completed&per_page=20`)).workflow_runs.find((r) => r.conclusion !== "cancelled" && r.conclusion !== "skipped");
    if (!sr) console.log(`(no finished full run of ${name}, ${sha.slice(0, 7)}: no red is marked pre-existing)`);
    else if (sr.id === run.id) stable = { name, run: sr, red: { ubuntu: new Set(), windows: new Set() } };
    else {
      stable = { name, run: sr, red: { ubuntu: new Set(), windows: new Set() } };
      for (const j of await jobsOf(sr)) for (const k of keys(j.lines)) stable.red[os(j.job.name)].add(k);
    }
  }
} catch (e) {
  console.log(`(the stable's run not read: ${e.message}; no red is marked pre-existing)`);
}
if (stable) console.log(`(the current stable: ${stable.name}, full run ${stable.run.id}${stable.run.id === run.id ? ", this one" : ""})`);

const mins = (job) => (job.started_at && job.completed_at ? `, ${Math.round((Date.parse(job.completed_at) - Date.parse(job.started_at)) / 60000)} min` : "");
const red = { gating: [], "pre-existing": [], monitor: [] };
const flaky = [];
for (const { job, red: isRed, flaky: fl, lines } of jobs) {
  const kind = gating(job.name) ? "gating" : "monitor";
  const state = job.conclusion === "failure" && !isRed ? "checks passed (a report step failed)" : job.conclusion ?? job.status;
  console.log(`  ${job.name} [${kind}]: ${state}${mins(job)}`);
  for (const l of fl) flaky.push(`${job.name}: ${l.replace(/^FLAKY\s+/, "")}`);
  if (!isRed) continue;
  // (pre-existing: it names its failures, and every one was red on the stable too, on the same OS)
  const ks = keys(lines);
  const pre = kind === "gating" && stable && stable.run.id !== run.id && ks.length > 0 && ks.every((k) => stable.red[os(job.name)].has(k));
  red[pre ? "pre-existing" : kind].push({ job: job.name, lines });
}
const titles = { gating: "gating reds", "pre-existing": `pre-existing reds (gating jobs, every failure red on ${stable?.name ?? "the stable"} too: not blocking)`, monitor: "monitor reds (not blocking)" };
for (const kind of ["gating", "pre-existing", "monitor"]) {
  console.log(`\n${titles[kind]}: ${red[kind].length ? "" : "none"}`);
  for (const { job, lines } of red[kind]) {
    console.log(`  ${job}`);
    for (const l of lines) console.log(`    - ${l.slice(0, 200)}`);
    if (!lines.length) console.log("    (no reason in its annotations: timed out or cancelled?)");
  }
}
console.log(`\nflaky (failed once, passed when run again by itself; for the fix queue): ${flaky.length ? "" : "none"}`);
for (const l of flaky) console.log(`  - ${l.slice(0, 220)}`);
const unfinished = jobs.some((j) => j.job.conclusion == null);
if (unfinished) console.log("\n(the run is not over: jobs still running)");
process.exit(red.gating.length ? 1 : unfinished ? 3 : 0);
