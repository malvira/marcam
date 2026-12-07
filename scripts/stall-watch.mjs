// A command watched for a stall: no output for `stallMs`, or the machine asleep under it (the clock
// jumped more than `sleptMs` between two ticks `tickMs` apart). A stalled command is stopped with all it
// started. Used by scripts/pc-full.mjs (12-07: the PC slept six minutes into the full run's stress part,
// and on waking its six shards sat idle for two hours, their browsers' connections gone).
import { spawn, spawnSync } from "node:child_process";

/** Stop a process and everything it started. msys's sh does not leave Windows' parent links to its
 * children, so on Windows its process group is read from msys's /proc, and each is taken down with its
 * own native children (taskkill /T); elsewhere its process group (started detached). */
export function killTree(pid) {
  if (process.platform !== "win32") {
    try {
      process.kill(-pid, "SIGKILL");
    } catch {
      try {
        process.kill(pid, "SIGKILL");
      } catch {}
    }
    return;
  }
  const group = spawnSync("bash", ["-c", `for d in /proc/[0-9]*; do [ "$(cat $d/winpid 2>/dev/null)" = "${pid}" ] && { g=$(cat $d/pgid); for e in /proc/[0-9]*; do [ "$(cat $e/pgid 2>/dev/null)" = "$g" ] && cat $e/winpid; done; }; done`], { encoding: "utf8" });
  const pids = new Set([String(pid), ...(group.stdout || "").split(/\s+/).filter(Boolean)]);
  for (const p of pids) spawnSync("taskkill", ["/T", "/F", "/PID", p], { stdio: "ignore" });
}

/** Run `cmd args` with `opts` (spawn's), `onData(chunk)` for its output; resolves to
 * `{ code, stalled }`, `stalled` the reason it was stopped (null when it was not). */
export function runWatched(cmd, args, opts, onData, { stallMs = 45 * 60000, tickMs = 30000, sleptMs = 120000, now = Date.now } = {}) {
  return new Promise((done) => {
    let stalled = null;
    let last = now();
    let tick = now();
    // (POSIX: a group of its own, so that the whole tree can be stopped)
    const c = spawn(cmd, args, { ...opts, detached: process.platform !== "win32" });
    for (const s of [c.stdout, c.stderr]) s?.on("data", (d) => ((last = now()), onData?.(d)));
    const watch = setInterval(() => {
      const t = now();
      const why = t - tick > sleptMs ? `the PC slept (${((t - tick) / 60000).toFixed(1)} min)` : t - last > stallMs ? `no output for ${((t - last) / 60000).toFixed(1)} min` : null;
      tick = t;
      if (why && !stalled) {
        stalled = why;
        onData?.(`\n--- STALLED (${why}): stopped\n`);
        killTree(c.pid);
      }
    }, tickMs);
    c.on("error", (e) => (clearInterval(watch), done({ code: -1, stalled, error: e.message })));
    c.on("close", (code) => (clearInterval(watch), done({ code, stalled })));
  });
}
