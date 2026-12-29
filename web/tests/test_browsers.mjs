// The browsers earlier test runs left behind, on Linux: found and closed before a new one is started. A test
// killed outright closes nothing, and its browser stays, with its GPU memory.
import { readFileSync, readdirSync, readlinkSync, statSync } from "node:fs";
import { tmpdir } from "node:os";
// (Linux only: its paths, wherever the unit test runs)
import { basename, join, sep } from "node:path/posix";

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const BROWSERS = ["chrome", "chromium", "chromium-browser", "msedge"];
// (what a test's parent is once it is gone: init, or the user's systemd)
const INITS = ["systemd", "init"];

/** A process as /proc shows it, or null (gone). `start` tells it from a later one with its number. */
export function readProc(pid) {
  try {
    const stat = readFileSync(`/proc/${pid}/stat`, "utf8");
    // (the name is in brackets and may hold spaces: the fields are counted from after it)
    const rest = stat.slice(stat.lastIndexOf(")") + 2).split(" ");
    return {
      pid: Number(pid),
      state: rest[0],
      ppid: Number(rest[1]),
      start: rest[19],
      uid: statSync(`/proc/${pid}`).uid,
      comm: readFileSync(`/proc/${pid}/comm`, "utf8").trim(),
      // (Chrome writes its line anew, with spaces between)
      args: readFileSync(`/proc/${pid}/cmdline`, "utf8").split(/[\0 ]+/).filter(Boolean),
      exe: (() => { try { return basename(readlinkSync(`/proc/${pid}/exe`)).replace(/ \(deleted\)$/, ""); } catch { return ""; } })(),
    };
  } catch {
    return null;
  }
}
export const allProcs = () => readdirSync("/proc").filter((d) => /^\d+$/.test(d)).map(readProc).filter(Boolean);

/** Those of `procs` that a test started and left: a headless browser on a debugging port (or browser_gpu.mjs's, which
 *  writes its page out), its profile one of the tests' own (marcam-* in the temp folder `tmp`), and the test that started it gone. A person's browser is
 *  none of these, and the browser of a test still running has that test for its parent. */
export function leftovers(procs, { tmp = tmpdir(), uid = process.getuid?.() } = {}) {
  const byPid = new Map(procs.map((p) => [p.pid, p]));
  const mine = `--user-data-dir=${join(tmp, "marcam-")}`;
  return procs.filter((p) => {
    if (p.uid !== uid || p.state === "Z" || !BROWSERS.includes(p.exe)) return false;
    // (its helpers, --type=..., go with it)
    if (p.args.some((a) => a.startsWith("--type="))) return false;
    if (!p.args.some((a) => /^--headless(=|$)/.test(a)) || !p.args.some((a) => a.startsWith("--remote-debugging-port=") || a === "--dump-dom")) return false;
    if (!p.args.some((a) => a.startsWith(mine) && !a.slice(mine.length).includes(sep))) return false;
    const parent = byPid.get(p.ppid);
    // (a container's first process may be a test itself)
    return parent ? INITS.includes(parent.comm) || (p.ppid === 1 && parent.exe !== "node") : p.ppid === 1;
  });
}

/** Closes them: asked to end, killed if still there after `graceMs`. Their number. (Seen twice, `settleMs` apart:
 *  a browser its test has just closed is without it for a moment too, on its way out.) */
export async function closeLeftovers({ settleMs = 1000, graceMs = 5000, say = console.log } = {}) {
  if (process.platform !== "linux") return 0;
  const first = leftovers(allProcs());
  if (!first.length) return 0;
  await sleep(settleMs);
  const left = leftovers(allProcs()).filter((p) => first.some((f) => f.pid === p.pid && f.start === p.start));
  // (looked at again just before: never another process that got its number)
  const same = (p) => {
    const now = readProc(p.pid);
    return !!now && now.start === p.start && now.state !== "Z";
  };
  const end = (p, sig) => { if (same(p)) try { process.kill(p.pid, sig); } catch {} };
  for (const p of left) {
    say(`      (a browser left by an earlier test closed: ${p.pid}, ${p.args.find((a) => a.startsWith("--user-data-dir=")).slice(16)})`);
    end(p, "SIGTERM");
  }
  const t0 = Date.now();
  while (left.some(same) && Date.now() - t0 < graceMs) await sleep(100);
  for (const p of left) end(p, "SIGKILL");
  return left.length;
}

/** A test stopped by a signal ends through its "exit" handlers, which close its browser and server: Node by
 *  itself runs none of them then. (SIGKILL can't be caught: closeLeftovers, at the next test.) */
export function endOnSignals() {
  for (const [sig, n] of [["SIGHUP", 1], ["SIGINT", 2], ["SIGTERM", 15]]) if (!process.listenerCount(sig)) process.on(sig, () => process.exit(128 + n));
}
