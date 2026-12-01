// What the full suite (CI, scripts/check.sh without --fast) found on main, from GitHub's public
// API: its last finished run, each job, the checks that failed.
//
//   node scripts/full-suite.mjs            (exit 1 when something is red)
//   node scripts/full-suite.mjs --run <id>
const repo = "malvira/marcam";
const api = async (p) => {
  const r = await fetch(`https://api.github.com/repos/${repo}/${p}`, { headers: { accept: "application/vnd.github+json" } });
  if (!r.ok) throw new Error(`${p}: HTTP ${r.status}`);
  return r.json();
};
const at = process.argv.indexOf("--run");
const run = at > 0
  ? await api(`actions/runs/${process.argv[at + 1]}`)
  : (await api("actions/workflows/ci.yml/runs?branch=main&status=completed&per_page=10")).workflow_runs.find((r) => r.conclusion !== "cancelled" && r.conclusion !== "skipped");
if (!run) {
  console.log("no finished full run on main");
  process.exit(2);
}
console.log(`full suite, run ${run.id} of ${run.head_sha.slice(0, 7)} (${run.created_at}): ${run.conclusion}`);
for (const job of (await api(`actions/runs/${run.id}/jobs`)).jobs) {
  console.log(`  ${job.name}: ${job.conclusion}`);
  if (job.conclusion === "success") continue;
  const notes = (await api(`check-runs/${job.id}/annotations`)).filter((a) => /failed$/.test(a.title || ""));
  const lines = new Set();
  for (const a of notes)
    for (const l of a.message.split("\n")) if (/^(FAIL|CHECK FAILED|FULL SUITE FAILED|[A-Za-z]*Error)|panicked at|^error/.test(l)) lines.add(l.trim());
  for (const l of lines) console.log(`    - ${l.slice(0, 200)}`);
  if (!lines.size) console.log("    (no reason in its annotations: timed out or cancelled?)");
}
process.exit(run.conclusion === "success" ? 0 : 1);
