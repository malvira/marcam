// What the full suite (CI, scripts/check.sh without --fast) found, from GitHub's public API: its last
// finished run (the nightly on main, or a tag full-*), each job, the checks that failed.
//
//   node scripts/full-suite.mjs            (exit 1 when a gating job is red)
//   node scripts/full-suite.mjs --run <id>
//
// Gating and monitor jobs (Mar, 2026-12-04): what gates a stable (:8001) is every Ubuntu job (engine,
// e2e, usereye, stress), STEP import and the Windows engine (with the GPU part on the PC,
// scripts/gpu-part.mjs). Windows' e2e, usereye and stress run on as monitors: their reds are listed for
// the fix queue, and do not make this exit 1.
// Flaky checks (Mar, 2026-12-04): a check that failed once and passed when run again by itself
// (scripts/retry.mjs) leaves its job green; they are listed, for the fix queue.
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

const at = process.argv.indexOf("--run");
const run = at > 0
  ? await api(`actions/runs/${process.argv[at + 1]}`)
  : (await api("actions/workflows/ci.yml/runs?status=completed&per_page=10")).workflow_runs.find((r) => r.conclusion !== "cancelled" && r.conclusion !== "skipped");
if (!run) {
  console.log("no finished full run");
  process.exit(2);
}
console.log(`full suite, run ${run.id} of ${run.head_sha.slice(0, 7)} (${run.head_branch}, ${run.event}, ${run.created_at}): ${run.conclusion ?? run.status}`);

// (each job's annotations, only those that have some by the check suite's counts; a finished job's kept
// in the temp folder, so that sweeps stay within the API's 60 calls an hour without a token)
const counts = new Map((await api(`check-suites/${run.check_suite_id}/check-runs?per_page=100`)).check_runs.map((c) => [c.id, c.output?.annotations_count ?? 1]));
const cache = join(tmpdir(), "marcam-full-suite");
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
/** The lines of a job's annotations titled `title` that match `keep` (the workflow writes the log's end there). */
const said = async (job, title, keep) => {
  const lines = new Set();
  for (const a of (await annotations(job)).filter((a) => title.test(a.title || "")))
    for (const l of a.message.split("\n")) if (keep.test(l)) lines.add(l.trim());
  return [...lines];
};

const jobs = (await api(`actions/runs/${run.id}/jobs?per_page=100`)).jobs;
const mins = (job) => (job.started_at && job.completed_at ? `, ${Math.round((Date.parse(job.completed_at) - Date.parse(job.started_at)) / 60000)} min` : "");
const red = { gating: [], monitor: [] };
const flaky = [];
for (const job of jobs) {
  const kind = gating(job.name) ? "gating" : "monitor";
  console.log(`  ${job.name} [${kind}]: ${job.conclusion ?? job.status}${mins(job)}`);
  for (const l of await said(job, /^flaky checks$/, /^FLAKY/)) flaky.push(`${job.name}: ${l.replace(/^FLAKY\s+/, "")}`);
  if (job.conclusion === "success" || job.conclusion === "skipped" || job.conclusion == null) continue;
  red[kind].push({ job: job.name, lines: await said(job, /failed$/, /^(FAIL|CHECK FAILED|FULL SUITE FAILED|[A-Za-z]*Error)|panicked at|^error/) });
}
for (const kind of ["gating", "monitor"]) {
  console.log(`\n${kind} reds: ${red[kind].length ? "" : "none"}`);
  for (const { job, lines } of red[kind]) {
    console.log(`  ${job}`);
    for (const l of lines) console.log(`    - ${l.slice(0, 200)}`);
    if (!lines.length) console.log("    (no reason in its annotations: timed out or cancelled?)");
  }
}
console.log(`\nflaky (failed once, passed when run again by itself; for the fix queue): ${flaky.length ? "" : "none"}`);
for (const l of flaky) console.log(`  - ${l.slice(0, 220)}`);
const unfinished = jobs.some((j) => j.conclusion == null);
if (unfinished) console.log("\n(the run is not over: jobs still running)");
process.exit(red.gating.length ? 1 : unfinished ? 3 : 0);
