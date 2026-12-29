// The browsers earlier tests left behind (test_browsers.mjs) and the GPU a test browser draws on (browser_gpu.mjs):
// no browser, no GPU. A copy of a small program under the name "chrome" stands in for the browser.
//   node web/tests/test_browsers.test.mjs
import { spawn } from "node:child_process";
import { chmodSync, copyFileSync, mkdirSync, mkdtempSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { gpuOf } from "./browser_gpu.mjs";
import { leftovers, readProc } from "./test_browsers.mjs";

let failed = 0;
const check = (name, ok, detail = "") => {
  if (!ok) failed++;
  console.log(`${ok ? "ok  " : "FAIL"}  ${name}${ok ? "" : `  (${detail})`}`);
};
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

// ---- which of the processes are leftovers
const args = (profile, more = []) => ["/opt/google/chrome/chrome", "--headless=new", "--remote-debugging-port=45479", `--user-data-dir=${profile}`, ...more, "about:blank"];
const proc = (o) => ({ pid: 100, ppid: 50, state: "S", start: "1", uid: 7, comm: "chrome", exe: "chrome", args: args("/tmp/marcam-web-AbC123"), ...o });
const systemd = proc({ pid: 50, ppid: 1, comm: "systemd", exe: "systemd", args: ["systemd", "--user"] });
const node = proc({ pid: 60, ppid: 1, comm: "node", exe: "node", args: ["node", "e2e.mjs"] });
const found = (p) => leftovers([systemd, node, p], { tmp: "/tmp", uid: 7 }).length === 1;
check("its test gone: a leftover", found(proc()));
check("given to init itself: a leftover", found(proc({ ppid: 1 })));
check("its test the first process of a container: not", leftovers([proc({ pid: 1, ppid: 0, comm: "node", exe: "node" }), proc({ ppid: 1 })], { tmp: "/tmp", uid: 7 }).length === 0);
check("its test still running: not", !found(proc({ ppid: 60 })));
check("the GPU lookup's own, left: a leftover", found(proc({ args: ["/opt/google/chrome/chrome", "--headless=new", "--dump-dom", "--user-data-dir=/tmp/marcam-gpu-AbC123"] })));
check("a person's browser: not", !found(proc({ args: ["/opt/google/chrome/chrome"] })) && !found(proc({ args: ["/opt/google/chrome/chrome", "--user-data-dir=/home/x/.config/google-chrome", "--remote-debugging-port=9222"] })));
check("with a window, on a test's profile: not", !found(proc({ args: args("/tmp/marcam-web-AbC123").filter((a) => !a.startsWith("--headless")) })));
check("a headless browser of something else: not", !found(proc({ args: args("/tmp/playwright-x") })) && !found(proc({ args: args("/home/x/marcam-profile") })) && !found(proc({ args: args("/tmp/marcam-x/profile") })));
check("another user's: not", !found(proc({ uid: 8 })));
check("a helper of it: not by itself", !found(proc({ args: args("/tmp/marcam-web-AbC123", ["--type=renderer"]) })));
check("another program with such a line: not", !found(proc({ exe: "node" })));
check("already ended: not", !found(proc({ state: "Z" })));

// ---- which GPU
const cards = "0, 0x220810DE\n1, 0x2C0210DE\n";
const angle = (name, id) => `ANGLE (NVIDIA, Vulkan 1.4.357 (NVIDIA NVIDIA GeForce ${name} (${id})), NVIDIA-620.70.10)`;
check("the card WebGL names, by its device number", gpuOf(angle("RTX 5080", "0x00002C02"), cards) === 1 && gpuOf(angle("RTX 3080 Ti", "0x00002208"), cards) === 0);
check("software GL, no name, a card unknown, two alike: not told", [["ANGLE (Google, Vulkan 1.3.0 (SwiftShader Device (Subzero) (0x0000C0DE)), SwiftShader driver)", cards], ["", cards], [angle("RTX 4090", "0x00002684"), cards], [angle("RTX 5080", "0x00002C02"), "0, 0x2C0210DE\n1, 0x2C0210DE\n"]].every(([r, c]) => gpuOf(r, c) === null));

// ---- for real, with a stand-in browser, in a temp folder of its own
if (process.platform === "linux") {
  const dir = realpathSync(mkdtempSync(join(tmpdir(), "marcam-left-")));
  const chrome = join(dir, "chrome");
  copyFileSync(process.execPath, chrome);
  chmodSync(chrome, 0o755);
  // (deaf: does not end when asked to)
  writeFileSync(join(dir, "b.cjs"), `if (process.argv.includes("deaf")) process.on("SIGTERM", () => {}); console.log("up"); setInterval(() => {}, 1000);`);
  const guard = pathToFileURL(join(dirname(fileURLToPath(import.meta.url)), "gpu_guard.mjs")).href;
  // (as a suite does: the guard, then its browser, closed as it exits)
  writeFileSync(join(dir, "suite.mjs"), `import { spawn } from "node:child_process";
import { gpuGuard } from ${JSON.stringify(guard)};
await gpuGuard();
if (process.argv[2] === "sweep") process.exit(0);
const c = spawn(${JSON.stringify(chrome)}, [${JSON.stringify(join(dir, "b.cjs"))}, "--headless=new", "--remote-debugging-port=1", "--user-data-dir=" + process.argv[2], ...process.argv.slice(3)], { stdio: ["ignore", "pipe", "ignore"] });
process.on("exit", () => c.kill());
c.stdout.once("data", () => console.log("BROWSER " + c.pid));
`);
  const env = { ...process.env, TMPDIR: dir, MARCAM_E2E_SOFTWARE_GL: "1" };
  const started = [];
  const suite = (...a) => new Promise((resolve, reject) => {
    const child = spawn(process.execPath, [join(dir, "suite.mjs"), ...a], { env, stdio: ["ignore", "pipe", "inherit"] });
    const s = { child, out: "", gone: new Promise((r) => child.on("exit", (code, sig) => r(code ?? sig))) };
    const give = () => {
      const pid = Number(/^BROWSER (\d+)$/m.exec(s.out)?.[1]);
      if (pid && !s.pid) started.push([(s.pid = pid), readProc(pid)?.start]);
      if (pid || a[0] === "sweep") resolve(s);
    };
    child.stdout.on("data", (d) => ((s.out += d), give()));
    child.on("exit", () => (give(), reject(new Error(`the suite ended: ${s.out}`))));
  });
  const alive = (pid) => { const p = readProc(pid); return !!p && p.state !== "Z"; };
  const ends = async (pid, ms = 3000) => { for (const t = Date.now(); alive(pid) && Date.now() - t < ms;) await sleep(50); return !alive(pid); };
  try {
    mkdirSync(join(dir, "other"));
    const dead = await suite(join(dir, "marcam-web-1"));
    const deaf = await suite(join(dir, "marcam-e2e-2"), "deaf");
    const other = await suite(join(dir, "other", "profile"));
    const running = await suite(join(dir, "marcam-eye-3"));
    for (const s of [dead, deaf, other]) {
      s.child.kill("SIGKILL");
      await s.gone;
    }
    await sleep(200);
    check("a test killed outright leaves its browser", alive(dead.pid) && alive(deaf.pid) && alive(other.pid));
    const sweep = await suite("sweep");
    await sweep.gone;
    check("the next test closes it, and says so", !alive(dead.pid) && sweep.out.includes(`closed: ${dead.pid}, ${join(dir, "marcam-web-1")}`), sweep.out);
    check("one that does not end when asked is killed", await ends(deaf.pid));
    check("one on another profile is left alone", alive(other.pid) && !sweep.out.includes(String(other.pid)));
    check("a running test's is left alone", alive(running.pid) && running.child.exitCode === null);
    for (const [sig, code] of [["SIGTERM", 143], ["SIGINT", 130], ["SIGHUP", 129]]) {
      const s = sig === "SIGTERM" ? running : await suite(join(dir, "marcam-web-4"));
      s.child.kill(sig);
      check(`a test ended by ${sig} closes its browser itself`, (await s.gone) === code && (await ends(s.pid)));
    }
  } finally {
    // (only those started here, the same processes still)
    for (const [pid, start] of started) if (start && readProc(pid)?.start === start) try { process.kill(pid, "SIGKILL"); } catch {}
    await sleep(100);
    rmSync(dir, { recursive: true, force: true });
  }
}
console.log(failed ? `${failed} FAILED` : "ALL PASS");
process.exit(failed ? 1 : 0);
