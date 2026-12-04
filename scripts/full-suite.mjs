// What the full suite (CI, scripts/check.sh without --fast) found on main, from GitHub's public
// API: its last finished run, each job, the checks that failed.
//
//   node scripts/full-suite.mjs            (exit 1 when a gating job is red)
//   node scripts/full-suite.mjs --run <id>
//
// Gating and monitor jobs (Mar, 2026-12-04): what gates a stable (:8001) is every Ubuntu job (engine,
// e2e, usereye, stress), STEP import and the Windows engine (with the GPU part on the PC,
// scripts/gpu-part.mjs). Windows' e2e, usereye and stress run on as monitors: their reds are listed for
// the fix queue, and do not make this exit 1.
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
  : (await api("actions/workflows/ci.yml/runs?branch=main&status=completed&per_page=10")).workflow_runs.find((r) => r.conclusion !== "cancelled" && r.conclusion !== "skipped");
if (!run) {
  console.log("no finished full run on main");
  process.exit(2);
}
console.log(`full suite, run ${run.id} of ${run.head_sha.slice(0, 7)} (${run.created_at}): ${run.conclusion ?? run.status}`);
const jobs = (await api(`actions/runs/${run.id}/jobs?per_page=100`)).jobs;
/** The failure lines of a red job, from its annotations (the workflow writes the log's end there). */
const reasons = async (job) => {
  const notes = (await api(`check-runs/${job.id}/annotations`)).filter((a) => /failed$/.test(a.title || ""));
  const lines = new Set();
  for (const a of notes)
    for (const l of a.message.split("\n")) if (/^(FAIL|CHECK FAILED|FULL SUITE FAILED|[A-Za-z]*Error)|panicked at|^error/.test(l)) lines.add(l.trim());
  return [...lines];
};
const mins = (job) => (job.started_at && job.completed_at ? `, ${Math.round((Date.parse(job.completed_at) - Date.parse(job.started_at)) / 60000)} min` : "");
const red = { gating: [], monitor: [] };
for (const job of jobs) {
  const kind = gating(job.name) ? "gating" : "monitor";
  console.log(`  ${job.name} [${kind}]: ${job.conclusion ?? job.status}${mins(job)}`);
  if (job.conclusion === "success" || job.conclusion === "skipped" || job.conclusion == null) continue;
  const lines = await reasons(job);
  red[kind].push({ job: job.name, lines });
}
for (const kind of ["gating", "monitor"]) {
  console.log(`\n${kind} reds: ${red[kind].length ? "" : "none"}`);
  for (const { job, lines } of red[kind]) {
    console.log(`  ${job}`);
    for (const l of lines) console.log(`    - ${l.slice(0, 200)}`);
    if (!lines.length) console.log("    (no reason in its annotations: timed out or cancelled?)");
  }
}
const unfinished = jobs.some((j) => j.conclusion == null);
if (unfinished) console.log("\n(the run is not over: jobs still running)");
process.exit(red.gating.length ? 1 : unfinished ? 3 : 0);
