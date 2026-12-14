// A command watched for a stall. It is alive while it prints, while a file in one of `watch` (its
// shards' logs) grows, or while its process tree uses CPU; when it has done none of these for
// `stallMs`, or the machine slept under it (the clock jumped more than `sleptMs` between two ticks
// `tickMs` apart), it is stopped with all it started. Used by scripts/pc-full.mjs (12-07: the PC slept
// six minutes into the full run's stress part, and on waking its six shards sat idle for two hours,
// their browsers' connections gone: 1 s of CPU between them).
import { execFile, spawn, spawnSync } from "node:child_process";
import { existsSync, readdirSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";

/** msys's process group of a Windows process (msys's sh leaves no Windows parent links to its
 * children): the Windows pids in it, read from msys's /proc. */
const GROUP = (pid) => `for d in /proc/[0-9]*; do [ "$(cat $d/winpid 2>/dev/null)" = "${pid}" ] && { g=$(cat $d/pgid); for e in /proc/[0-9]*; do [ "$(cat $e/pgid 2>/dev/null)" = "$g" ] && cat $e/winpid; done; }; done`;
const pidSet = (pid, text) => new Set([String(pid), ...(text || "").split(/\s+/).filter(Boolean)]);
function msysGroup(pid) {
  return pidSet(pid, spawnSync("bash", ["-c", GROUP(pid)], { encoding: "utf8" }).stdout);
}
/** A command's output, without holding the event loop (a read of the CPU takes seconds on Windows). */
const run = (cmd, args) => new Promise((done) => execFile(cmd, args, { encoding: "utf8", maxBuffer: 1 << 24, windowsHide: true }, (e, out) => done(out || "")));

/** Stop a process and everything it started: on Windows its msys process group, each with its own
 * native children (taskkill /T); elsewhere its process group (started detached). */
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
  // (a fast gate on the PC under load, 2026-12-13: the frozen command's grandchild still alive when
  // looked at after it. taskkill /F only starts a process's end, and its /T walks the tree as it is
  // then: a child ending under it may leave its own child out) every process of the tree, found first,
  // looked at until each has ended, any still there stopped again; 15 s at most
  // (12-14, the survey thread's gate under load, after that: the grandchild still alive, never in that
  // first look: a child still starting when the stall was called started its own child after it, past
  // taskkill's walk too) the tree looked at again each round, by the parent links of all it ever held
  // (Windows keeps a dead parent's id on its children), until a fresh look finds none of it left
  const roots = [...msysGroup(pid)];
  const all = new Set(roots);
  for (const p of roots) spawnSync("taskkill", ["/T", "/F", "/PID", p], { stdio: "ignore" });
  const until = Date.now() + 15000;
  for (;;) {
    for (const p of descendants([...all])) all.add(p);
    const left = [...all].filter(alive);
    if (!left.length || Date.now() > until) return;
    for (const p of left) spawnSync("taskkill", ["/T", "/F", "/PID", p], { stdio: "ignore" });
    sleepSync(200);
  }
}
const alive = (p) => {
  try {
    process.kill(+p, 0);
    return true;
  } catch {
    return false;
  }
};
const sleepSync = (ms) => Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, ms);
/** (Windows) the processes started under `roots`, at any depth, by their parent links. */
function descendants(roots) {
  const ps = `Get-CimInstance Win32_Process -Property ProcessId,ParentProcessId | ForEach-Object { "$($_.ProcessId) $($_.ParentProcessId)" }`;
  const kids = new Map();
  for (const l of (spawnSync("powershell", ["-NoProfile", "-Command", ps], { encoding: "utf8", windowsHide: true }).stdout || "").split(/\r?\n/)) {
    const m = /^(\d+) (\d+)/.exec(l.trim());
    if (m && m[1] !== m[2]) (kids.get(m[2]) || kids.set(m[2], []).get(m[2])).push(m[1]);
  }
  const out = [];
  const todo = [...roots];
  const seen = new Set(todo);
  while (todo.length) for (const c of kids.get(todo.pop()) || []) if (!seen.has(c)) (seen.add(c), out.push(c), todo.push(c));
  return out;
}

/** CPU seconds used so far by each process of the tree under `pid`: a promise of Map pid -> seconds. */
export async function treeCpu(pid) {
  const out = new Map();
  if (process.platform === "win32") {
    const roots = [...pidSet(pid, await run("bash", ["-c", GROUP(pid)]))].join(",");
    const ps = `$all = Get-CimInstance Win32_Process -Property ProcessId,ParentProcessId,KernelModeTime,UserModeTime; $kids = @{}; foreach ($p in $all) { $k = [int]$p.ParentProcessId; if (-not $kids[$k]) { $kids[$k] = @() }; $kids[$k] += $p }; $byId = @{}; foreach ($p in $all) { $byId[[int]$p.ProcessId] = $p }; $todo = [System.Collections.Queue]::new(); foreach ($r in @(${roots})) { $todo.Enqueue([int]$r) }; $seen = @{}; while ($todo.Count) { $i = $todo.Dequeue(); if ($seen[$i]) { continue }; $seen[$i] = 1; $p = $byId[$i]; if ($p) { "$i $(([double]$p.KernelModeTime + [double]$p.UserModeTime) / 1e7)" }; foreach ($c in @($kids[$i])) { if ($c) { $todo.Enqueue([int]$c.ProcessId) } } }`;
    for (const l of (await run("powershell", ["-NoProfile", "-Command", ps])).split(/\r?\n/)) {
      const m = /^(\d+) ([0-9.]+)/.exec(l.trim());
      if (m) out.set(m[1], +m[2]);
    }
    return out;
  }
  // (its process group, started detached: what it started that did not leave it). Linux: from /proc, in
  // clock ticks (ps says whole seconds only: a short read saw none, full-25)
  if (existsSync("/proc/self/stat")) {
    for (const d of readdirSync("/proc").filter((x) => /^\d+$/.test(x))) {
      let st;
      try {
        st = readFileSync(`/proc/${d}/stat`, "utf8");
      } catch {
        continue;
      }
      // (after the name in brackets: state, ppid, pgrp, ... utime and stime the 12th and 13th)
      const f = st.slice(st.lastIndexOf(")") + 2).split(" ");
      if (+f[2] === pid) out.set(d, (+f[11] + +f[12]) / 100);
    }
    return out;
  }
  for (const l of (await run("ps", ["-eo", "pid=,pgid=,time="])).split("\n")) {
    const m = /^\s*(\d+)\s+(\d+)\s+(?:(\d+)-)?(\d+):(\d+):(\d+)/.exec(l);
    if (m && +m[2] === pid) out.set(m[1], (+m[3] || 0) * 86400 + +m[4] * 3600 + +m[5] * 60 + +m[6]);
  }
  return out;
}

/** The newest change of the files in `dirs` (their sizes and times together): a string. */
function filesState(dirs) {
  const seen = [];
  const walk = (d) => {
    if (!existsSync(d)) return;
    for (const e of readdirSync(d, { withFileTypes: true })) {
      const f = join(d, e.name);
      if (e.isDirectory()) walk(f);
      else {
        try {
          const s = statSync(f);
          seen.push(`${f}:${s.size}:${s.mtimeMs}`);
        } catch {}
      }
    }
  };
  for (const d of dirs) walk(d);
  return seen.sort().join("|");
}

/** Run `cmd args` with `opts` (spawn's), `onData(chunk)` for its output; resolves to
 * `{ code, stalled }`, `stalled` the reason it was stopped (null when it was not). Once it has been
 * quiet (no output, no file in `watch` changed) for `stallMs`, its tree's CPU is read, and again
 * `cpuEveryMs` later: `cpuMin` seconds used between is alive, less is a stall. */
export function runWatched(cmd, args, opts, onData, { stallMs = 20 * 60000, tickMs = 30000, sleptMs = 120000, watch = [], cpuEveryMs = 2 * 60000, cpuMin = 2, cpu = treeCpu, now = Date.now } = {}) {
  return new Promise((done) => {
    let stalled = null;
    let busy = now();
    let tick = now();
    let files = filesState(watch);
    let lastCpu = null;
    let cpuAt = now();
    let reading = false;
    // (POSIX: a group of its own, so that the whole tree can be stopped and its CPU read)
    const c = spawn(cmd, args, { ...opts, detached: process.platform !== "win32" });
    for (const s of [c.stdout, c.stderr]) s?.on("data", (d) => ((busy = now()), (lastCpu = null), onData?.(d)));
    const watcher = setInterval(() => {
      const t = now();
      const gap = t - tick;
      tick = t;
      if (stalled) return;
      if (gap > sleptMs) return stop(`the PC slept (${(gap / 60000).toFixed(1)} min)`);
      const f = filesState(watch);
      if (f !== files) ((files = f), (busy = t), (lastCpu = null));
      if (t - busy < stallMs) return;
      // (quiet for stallMs: its CPU over the next cpuEveryMs decides; any use of cpuMin seconds or
      // more, the processes that ended counted for what they had used, is alive. Read in the
      // background, one read at a time.)
      if (reading) return;
      if (!lastCpu) {
        reading = true;
        return void cpu(c.pid).then((m) => ((lastCpu = m), (cpuAt = now()), (reading = false)));
      }
      if (t - cpuAt < cpuEveryMs) return;
      reading = true;
      const base = lastCpu;
      cpu(c.pid).then((m) => {
        reading = false;
        if (stalled || lastCpu !== base) return;
        let used = 0;
        for (const [p, sec] of m) used += Math.max(0, sec - (base.get(p) ?? 0));
        const at = now();
        if (used >= cpuMin) return void ((busy = at), (lastCpu = null));
        stop(`no output, no log growing and ${used.toFixed(1)} s of CPU in ${((at - cpuAt) / 60000).toFixed(1)} min, quiet for ${((at - busy) / 60000).toFixed(1)} min`);
      });
    }, tickMs);
    function stop(why) {
      stalled = why;
      onData?.(`\n--- STALLED (${why}): stopped\n`);
      killTree(c.pid);
    }
    c.on("error", (e) => (clearInterval(watcher), done({ code: -1, stalled, error: e.message })));
    c.on("close", (code) => (clearInterval(watcher), done({ code, stalled })));
  });
}
