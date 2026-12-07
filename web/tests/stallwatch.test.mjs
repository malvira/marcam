// The full run's stall watch (scripts/stall-watch.mjs): a command silent too long is stopped with all it
// started (a shell, its child and the child's own child); one under a clock that jumps (the PC asleep)
// is stopped too; a command that ends in time is left alone.
import { mkdtempSync, readFileSync, existsSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { runWatched } from "../../scripts/stall-watch.mjs";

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

// 1. silent: sh, then node, then node's own child, each writing its pid and waiting a minute
const dir = mkdtempSync(join(tmpdir(), "marcam-stall-"));
const node = process.execPath.replace(/\\/g, "/");
const child = `const fs=require('fs');fs.writeFileSync(process.argv[1]+'/grandchild',String(process.pid));setTimeout(()=>{},60000)`;
const parent = `const fs=require('fs');fs.writeFileSync(process.argv[1]+'/child',String(process.pid));require('child_process').spawn(process.execPath,['-e',${JSON.stringify(child)},process.argv[1]],{stdio:'ignore'});setTimeout(()=>{},60000)`;
const d = dir.replace(/\\/g, "/");
let t0 = Date.now();
const silent = await runWatched("sh", ["-c", `"${node}" -e "${parent.replace(/"/g, '\\"')}" "${d}" & sleep 60 & wait`], {}, null, { stallMs: 2500, tickMs: 250 });
const took = Date.now() - t0;
await wait(1000);
const pids = ["child", "grandchild"].map((f) => (existsSync(join(dir, f)) ? +readFileSync(join(dir, f), "utf8") : 0));
check("a command silent too long is stopped", /^no output for/.test(silent.stalled ?? "") && took < 60000, `${silent.stalled}; ${took} ms`);
check("with all it started: its child and the child's child", pids.every((p) => p > 0 && !alive(p)), JSON.stringify(pids.map((p) => [p, p > 0 && alive(p)])));

// 2. the PC asleep: output all along, but the clock jumps 5 minutes after a second
let jump = 0;
const start = Date.now();
setTimeout(() => (jump = 5 * 60000), 1000);
t0 = Date.now();
const slept = await runWatched(process.execPath, ["-e", "setInterval(()=>console.log('.'),100);setTimeout(()=>{},60000)"], {}, null, { stallMs: 60000, tickMs: 250, now: () => Date.now() + jump });
check("a command the PC slept under is stopped", /^the PC slept/.test(slept.stalled ?? "") && Date.now() - t0 < 60000, `${slept.stalled}; ${Date.now() - start} ms`);

// 3. quiet, but done in time: left alone, its exit code kept
let said = "";
const fine = await runWatched(process.execPath, ["-e", "setTimeout(()=>{console.log('done');process.exit(3)},800)"], {}, (b) => (said += b), { stallMs: 3000, tickMs: 250 });
check("a command that ends in time is left alone", fine.stalled === null && fine.code === 3 && said.includes("done"), JSON.stringify(fine));

console.log(bad ? `${bad} failed` : "all passed");
process.exit(bad ? 1 : 0);
