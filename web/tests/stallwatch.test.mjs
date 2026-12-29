// The full run's stall watch (scripts/stall-watch.mjs): a frozen command (quiet, no log growing, no
// CPU) is stopped with all it started (a shell, its child and the child's own child); one quiet but
// busy on the CPU, or quiet but writing its shard's log, is left to finish; one under a clock that jumps
// (the PC asleep) is stopped; one that ends in time is left alone.
import { mkdtempSync, readFileSync, existsSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { runWatched, treeCpu } from "../../scripts/stall-watch.mjs";

let bad = 0;
const check = (name, ok, detail = "") => {
  console.log(`${ok ? "PASS" : "FAIL"}  ${name}${detail ? `  (${detail})` : ""}`);
  if (!ok) bad++;
};
const alive = (pid) => {
  try {
    process.kill(pid, 0);
    return true;
  } catch {
    return false;
  }
};
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
// (quiet after 2 s; the CPU read then and 0.5 s later: on Windows a read takes seconds itself. 0.1 s of
// it is busy: half a second of it in the 0.5 to 0.75 s between asked for most of a core, and a busy
// machine gave 0.4; the frozen command uses none)
const quick = { stallMs: 2000, tickMs: 250, cpuEveryMs: 500, cpuMin: 0.1 };
const node = process.execPath.replace(/\\/g, "/");
const js = (code) => `"${node}" -e "${code.replace(/"/g, '\\"')}"`;

// 1. frozen: sh, then node, then node's own child, each writing its pid and waiting a minute, idle
const dir = mkdtempSync(join(tmpdir(), "marcam-stall-"));
const d = dir.replace(/\\/g, "/");
const child = `const fs=require('fs');fs.writeFileSync(process.argv[1]+'/grandchild',String(process.pid));setTimeout(()=>{},60000)`;
const parent = `const fs=require('fs');fs.writeFileSync(process.argv[1]+'/child',String(process.pid));require('child_process').spawn(process.execPath,['-e',${JSON.stringify(child)},process.argv[1]],{stdio:'ignore'});setTimeout(()=>{},60000)`;
// 2. (beside it) quiet but busy: a shell whose child works the CPU for 25 s, printing nothing. It notes
// its own CPU time about every 0.1 s ("when seconds", in a file the watch does not look at), and each
// figure the watch reads for it is noted with when its reading began and ended
const own = `const fs=require('fs');const e=Date.now()+25000;let at=0;while(Date.now()<e){if(Date.now()>=at){at=Date.now()+100;const u=process.cpuUsage();fs.appendFileSync(process.argv[1]+'/own',Date.now()+' '+(u.user+u.system)/1e6+' ')}}`;
const reads = [];
const cpu = async (pid) => {
  const from = Date.now();
  const m = await treeCpu(pid);
  reads.push({ from, to: Date.now(), cpu: [...m.values()].reduce((a, b) => a + b, 0) });
  return m;
};
let t0 = Date.now();
const [frozen, [busy, busyMs]] = await Promise.all([
  runWatched("sh", ["-c", `${js(parent)} "${d}" & sleep 60 & wait`], {}, null, quick).then((r) => ((r.ms = Date.now() - t0), r)),
  runWatched("sh", ["-c", `${js(own)} "${d}"; echo done`], {}, null, { ...quick, cpu }).then((r) => [r, Date.now() - t0]),
]);
const took = frozen.ms;
await wait(1000);
const pids = ["child", "grandchild"].map((f) => (existsSync(join(dir, f)) ? +readFileSync(join(dir, f), "utf8") : 0));
check("a frozen command (quiet, no log growing, no CPU) is stopped", /^no output, no log growing/.test(frozen.stalled ?? "") && took < 60000, `${frozen.stalled}; ${took} ms`);
check("with all it started: its child and the child's child", pids.every((p) => p > 0 && !alive(p)), JSON.stringify(pids.map((p) => [p, p > 0 && alive(p)])));

check("a quiet command busy on the CPU is left to finish", busy.stalled === null && busy.code === 0 && busyMs >= 24000, JSON.stringify({ ...busy, ms: busyMs }));

// (what the watch counts is the CPU the command used, by its own count in the same run, however little of
// a core a busy machine gives it: no less than it had used as the reading began, no more than as it ended
// and what its shell used, 0.1 and 0.5 s allowed; on Windows a reading takes seconds, and one that ends
// after the command is left out)
const notes = existsSync(join(dir, "own")) ? readFileSync(join(dir, "own"), "utf8").trim().split(" ").map(Number) : [];
const at = notes.flatMap((x, k) => (k % 2 ? [] : [{ t: x, cpu: notes[k + 1] }]));
const compared = reads.map((x) => ({ read: x.cpu, least: at.findLast((y) => y.t <= x.from)?.cpu, most: at.find((y) => y.t >= x.to)?.cpu })).filter((x) => x.least != null && x.most != null);
check("the CPU it reads for a command is what the command itself counts", compared.length >= 1 && compared.every((x) => x.read >= x.least - 0.1 && x.read <= x.most + 0.5), JSON.stringify(compared));

// 3. quiet but its shard's log growing, little CPU: left to finish
const logs = mkdtempSync(join(tmpdir(), "marcam-stall-logs-"));
const f = join(logs, "1.out").replace(/\\/g, "/");
const grow = await runWatched(process.execPath, ["-e", `const fs=require('fs');let n=0;const i=setInterval(()=>{fs.appendFileSync(${JSON.stringify(f)},'.');if(++n===40){clearInterval(i)}},200)`], {}, null, { ...quick, watch: [logs], cpuMin: 50 });
check("a quiet command whose shard log grows is left to finish", grow.stalled === null && grow.code === 0, JSON.stringify(grow));

// 4. the PC asleep: output all along, but the clock jumps 5 minutes after a second
let jump = 0;
setTimeout(() => (jump = 5 * 60000), 1000);
t0 = Date.now();
const slept = await runWatched(process.execPath, ["-e", "setInterval(()=>console.log('.'),100);setTimeout(()=>{},60000)"], {}, null, { stallMs: 60000, tickMs: 250, now: () => Date.now() + jump });
check("a command the PC slept under is stopped", /^the PC slept/.test(slept.stalled ?? "") && Date.now() - t0 < 60000, `${slept.stalled}; ${Date.now() - t0} ms`);

// 5. quiet, but done in time: left alone, its exit code kept
let said = "";
const fine = await runWatched(process.execPath, ["-e", "setTimeout(()=>{console.log('done');process.exit(3)},800)"], {}, (b) => (said += b), { stallMs: 3000, tickMs: 250 });
check("a command that ends in time is left alone", fine.stalled === null && fine.code === 3 && said.includes("done"), JSON.stringify(fine));

console.log(bad ? `${bad} failed` : "all passed");
process.exit(bad ? 1 : 0);
