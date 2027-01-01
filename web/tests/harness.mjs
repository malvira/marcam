// A headless Chrome/Edge/Chromium on the web app, over the DevTools protocol with Node's own
// WebSocket (no npm packages): serves the repository, opens the app, evaluates in the page,
// takes screenshots and collects page errors and network requests.
import { spawn, spawnSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import { createServer } from "node:net";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { get as nodeHttpGet } from "node:http";
import { loadExample } from "./example.mjs";
import { glFlags, gpuGuard, onGpu } from "./gpu_guard.mjs";
// a GET over node:http, the body read to its end (Node's fetch has crashed on Windows CI in
// undici, `assert(!this.paused)`, on a response whose body was left unread)
export function httpGet(u) {
  return new Promise((resolve, reject) => {
    const q = nodeHttpGet(u, (r) => {
      let body = "";
      r.setEncoding("utf8");
      r.on("data", (c) => (body += c));
      r.on("end", () => resolve({ ok: r.statusCode >= 200 && r.statusCode < 300, json: () => JSON.parse(body) }));
      r.on("error", reject);
    });
    q.on("error", reject);
    q.setTimeout(5000, () => q.destroy(new Error("timeout")));
  });
}
const httpOk = (u) => (u.startsWith("http:") ? httpGet(u) : fetch(u).then(async (r) => (await r.arrayBuffer(), r))).then((r) => r.ok);


export const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
export const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
// (Windows, Node 22: Chrome gone with the DevTools socket open can trip an assertion inside
// undici's WebSocket; once closing, that one is not a test failure)
let closing = false;
process.on("uncaughtException", (e) => {
  if (closing && e?.code === "ERR_ASSERTION" && /undici/.test(e.stack || "")) return;
  console.error(e);
  process.exit(1);
});

/** (Mar, 2026-12-04) No wait of a browser test goes on past 5 minutes, however it is scaled
 *  (MARCAM_PERF_SLACK): a wait asked for longer gives up there, saying what it waited on. */
export const WAIT_CAP_MS = 300000;
export const capWait = (ms) => Math.min(ms, WAIT_CAP_MS);
/** Says, when a wait asked for longer than the cap gave up at it, what it waited on. */
export const sayCapped = (what, ms) => console.log(`      (gave up waiting for ${what} at the 5-minute cap; asked for ${Math.round(ms / 1000)} s)`);

export async function waitFor(fn, what, timeoutMs = 30000) {
  const t0 = Date.now();
  let last;
  const cap = capWait(timeoutMs);
  while (Date.now() - t0 < cap) {
    try { last = await fn(); if (last) return last; } catch (e) { last = e; }
    await sleep(150);
  }
  if (timeoutMs > cap) sayCapped(what, timeoutMs);
  throw new Error(`timed out waiting for ${what} after ${Math.round(cap / 1000)} s${timeoutMs > cap ? " (the 5-minute cap)" : ""} (${last})`);
}

/** A free port for a test's own server: never 8000, which serves the deployed build to Mar at all
 *  times (only the check after a deploy goes there, by --url). */
export async function freePort() {
  for (;;) {
    const p = await new Promise((resolve) => {
      const s = createServer();
      s.listen(0, "127.0.0.1", () => { const p = s.address().port; s.close(() => resolve(p)); });
    });
    if (p !== 8000 && p !== 8001) return p;
  }
}

export function findBrowser() {
  const cands = process.platform === "win32"
    ? ["C:/Program Files/Google/Chrome/Application/chrome.exe", "C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe", "C:/Program Files/Microsoft/Edge/Application/msedge.exe"]
    : ["/usr/bin/google-chrome", "/usr/bin/chromium", "/usr/bin/chromium-browser", "/opt/pw-browsers/chromium", "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"];
  const found = cands.find((p) => existsSync(p));
  if (!found) throw new Error("no Chrome/Edge/Chromium found");
  return found;
}

// what the browser logs on its own (a favicon), not the app
const EXPECTED_CONSOLE = [/favicon/i, /net::ERR_/, /Failed to load resource/];

/** Start the server and the browser, open the app; resolves when its engine is ready.
 *  `opts.root`: serve another checkout (default this one). */
/** Why the served engine (web/pkg) is not this checkout's, or null: its wrapper not the source's,
 *  or its wasm older than an engine source (a test once ran a stale wrapper, the feature it
 *  tested not reaching the engine). MARCAM_STALE_PKG_OK=1 to run anyway. */
export function stalePkg(dir = root) {
  const pkg = join(dir, "web", "pkg");
  if (!existsSync(join(pkg, "marcam.wasm"))) return "web/pkg/marcam.wasm is missing: sh scripts/build-wasm.sh";
  const js = join(dir, "crates", "marcam-wasm", "js", "marcam.js");
  if (existsSync(js) && (!existsSync(join(pkg, "marcam.js")) || !readFileSync(js).equals(readFileSync(join(pkg, "marcam.js"))))) return "web/pkg/marcam.js is not crates/marcam-wasm/js/marcam.js: sh scripts/build-wasm.sh";
  const built = statSync(join(pkg, "marcam.wasm")).mtimeMs;
  const newer = [];
  const walk = (d) => {
    for (const e of readdirSync(d, { withFileTypes: true })) {
      const f = join(d, e.name);
      if (e.isDirectory()) walk(f);
      else if (/\.rs$/.test(e.name) && statSync(f).mtimeMs > built + 1000) newer.push(f.slice(dir.length + 1));
    }
  };
  for (const c of ["marcam-core", "marcam-wasm"]) if (existsSync(join(dir, "crates", c, "src"))) walk(join(dir, "crates", c, "src"));
  return newer.length ? `web/pkg/marcam.wasm is older than ${newer.slice(0, 3).join(", ")}${newer.length > 3 ? ` and ${newer.length - 3} more` : ""}: sh scripts/build-wasm.sh` : null;
}
/** The app's address with new operations planned at once (`testNewOpsRun`): in the app an
 *  operation added starts paused (Mar), planned once its pause mark is clicked; the tests of
 *  other things add operations and look at their toolpaths. usereye's "operations paused"
 *  section checks the app as it is. */
export const newOpsRun = (url) => (/[?&]testNewOpsRun\b/.test(url) ? url : url + (url.includes("?") ? "&" : "?") + "testNewOpsRun=1&testNoSW=1");

/** `opts.example`: the example each opening of the page loads, "knob" when not given, which most of these tests work
 *  on or start from; null: the page as it starts, a blank project. */
export async function startApp(opts = {}) {
  const serveRoot = opts.root || root;
  // (served here: the engine must be this checkout's; one already served, its own deploy)
  const stale = !opts.url && !process.env.MARCAM_STALE_PKG_OK ? stalePkg(serveRoot) : null;
  if (stale) throw new Error(`the engine served is not this checkout's: ${stale}`);
  const children = [];
  const cleanup = () => children.forEach((c) => { try { c.kill(); } catch {} });
  process.on("exit", cleanup);
  // (`opts.url`: one already served, as after a deploy)
  let url = opts.url;
  if (!url) {
    const port = await freePort();
    // (scripts/serve.py, as :8000 is served: Python's own http.server queues 5 connections, and on Windows a burst past
    // them can be refused: a script lost, the page left at "Loading engine..." (probably what full-48 met on Windows))
    children.push(spawn(process.platform === "win32" ? "python" : "python3", [join(root, "scripts", "serve.py"), String(port), serveRoot], { stdio: "ignore" }));
    url = `http://127.0.0.1:${port}/web/`;
  }
  await waitFor(() => httpOk(url), "the web server", 15000);
  // (`opts.serviceWorker`: the page as a person has it, the worker registered: pwa_eye.mjs)
  if (!opts.serviceWorker) url = newOpsRun(url);
  // (`opts.profile`: a browser profile kept, as a person's is: its GPU program cache too)
  const profile = opts.profile || mkdtempSync(join(tmpdir(), "marcam-web-"));
  const dport = await freePort();
  await gpuGuard();
  children.push(onGpu(spawn(findBrowser(), [
    "--headless=new", `--remote-debugging-port=${dport}`, `--user-data-dir=${profile}`, "--no-first-run", "--no-default-browser-check",
    "--disable-extensions", "--window-size=1400,900",
    // (MARCAM_BROWSER_ARGS: more browser flags, space separated, e.g. to trust a local CA for an https test)
    ...glFlags(), ...(process.env.MARCAM_BROWSER_ARGS ? process.env.MARCAM_BROWSER_ARGS.split(" ") : []), "about:blank",
  ], { stdio: "ignore" })));
  const version = await waitFor(() => httpGet(`http://127.0.0.1:${dport}/json/version`).then((r) => r.json()), "the browser", 20000);
  const ws = new WebSocket(version.webSocketDebuggerUrl);
  await new Promise((res, rej) => { ws.onopen = res; ws.onerror = () => rej(new Error("CDP connect failed")); });
  let id = 0;
  const waiters = new Map();
  const events = [];
  const send = (method, params = {}, sessionId) => {
    const n = ++id;
    ws.send(JSON.stringify({ id: n, method, params, sessionId }));
    return new Promise((resolve, reject) => waiters.set(n, { resolve, reject }));
  };
  ws.onmessage = (m) => {
    const msg = JSON.parse(m.data);
    // page dialogs (confirm, prompt): OK
    if (msg.method === "Page.javascriptDialogOpening") send("Page.handleJavaScriptDialog", { accept: true, promptText: msg.params.defaultPrompt ?? "" }, msg.sessionId);
    if (msg.id && waiters.has(msg.id)) {
      const { resolve, reject } = waiters.get(msg.id);
      waiters.delete(msg.id);
      msg.error ? reject(new Error(msg.error.message)) : resolve(msg.result);
    } else if (msg.method) events.push(msg);
  };
  const { targetId } = await send("Target.createTarget", { url: "about:blank" });
  const { sessionId } = await send("Target.attachToTarget", { targetId, flatten: true });
  const S = (m, p) => send(m, p, sessionId);
  await S("Page.enable");
  await S("Runtime.enable");
  await S("Network.enable");
  await S("Emulation.setDeviceMetricsOverride", { width: 1400, height: 900, deviceScaleFactor: 1, mobile: false });
  const js = async (expr) => {
    const r = await S("Runtime.evaluate", { expression: expr, awaitPromise: true, returnByValue: true, replMode: true });
    if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description || r.exceptionDetails.text);
    return r.result.value;
  };
  const shots = join(root, "web", "tests", "screenshots");
  mkdirSync(shots, { recursive: true });
  const app = {
    url, S, js, events,
    async shot(name) {
      const { data } = await S("Page.captureScreenshot", { format: "png" });
      writeFileSync(join(shots, `${name}.png`), Buffer.from(data, "base64"));
    },
    /** Page errors since event `from`: uncaught exceptions and console.error. */
    pageErrors(from = 0) {
      return events.slice(from).flatMap((e) => {
        if (e.method === "Runtime.exceptionThrown") return [e.params.exceptionDetails.exception?.description || e.params.exceptionDetails.text];
        if (e.method === "Runtime.consoleAPICalled" && e.params.type === "error") {
          const t = e.params.args.map((a) => a.value ?? a.description ?? "").join(" ");
          return EXPECTED_CONSOLE.some((r) => r.test(t)) ? [] : [t];
        }
        return [];
      });
    },
    /** URLs requested since event `from`. */
    requests(from = 0) {
      return events.slice(from).filter((e) => e.method === "Network.requestWillBeSent").map((e) => e.params.request.url);
    },
    async settle(ms = 250) {
      await waitFor(() => js("document.body.dataset.state !== 'busy' && !!window.__marcam.state.registry"), "the app to settle", 240000);
      await sleep(ms);
    },
    async open() {
      await S("Page.navigate", { url });
      // ready, or (live updating plans the example) done planning it
      try {
        if (opts.example !== null) await loadExample(js, opts.example ?? "knob");
        await waitFor(() => js("['ready', 'done'].includes(document.body.dataset.state) && window.__marcam.planIdle?.() !== false"), "the engine", 120000);
      } catch (e) {
        const why = await js("JSON.stringify({ state: document.body.dataset.state, status: document.getElementById('status')?.textContent, error: document.getElementById('error')?.textContent, idle: window.__marcam?.planIdle?.() })").catch((x) => x.message);
        throw new Error(`${e.message}: ${why} ${app.pageErrors().join(" | ").slice(0, 600)}`);
      }
    },
    async close() {
      // (closed in order: the browser asked, our socket closed, then whatever is left killed)
      closing = true;
      try { await Promise.race([send("Browser.close"), sleep(2000)]); } catch {}
      try { ws.onmessage = null; ws.close(); } catch {}
      await sleep(300);
      cleanup();
      await sleep(300);
      if (!opts.profile) try { rmSync(profile, { recursive: true, force: true }); } catch {}
    },
  };
  await app.open();
  return app;
}

/** How many times Windows reset the GPU (the NVIDIA driver's "Restarting TDR", event 153 in
 *  the System log) since `since` (a Date): a test that drives the GPU hard stops on any (a
 *  whole-view draw that ran a second long reset the GPU again and again, then the PC). 0 off
 *  Windows. */
export function gpuResets(since) {
  if (process.platform !== "win32") return 0;
  const iso = since.toISOString();
  const r = spawnSync("powershell", ["-NoProfile", "-Command", `(Get-WinEvent -FilterHashtable @{LogName='System'; ProviderName='nvlddmkm'; Id=153; StartTime=[datetime]'${iso}'} -ErrorAction SilentlyContinue | Measure-Object).Count`], { encoding: "utf8" });
  return Number((r.stdout || "0").trim()) || 0;
}

/** A binary STL's triangles each cut in four `times` times over (the same shape, 4^times as
 *  many triangles: a model as finely made as one from OpenSCAD). */
export function denserStl(bytes, times) {
  let tris = [];
  const n = bytes.readUInt32LE(80);
  for (let k = 0; k < n; k++) {
    const o = 84 + 50 * k + 12;
    tris.push([0, 1, 2].map((v) => [0, 1, 2].map((i) => bytes.readFloatLE(o + 12 * v + 4 * i))));
  }
  const mid = (a, b) => [0, 1, 2].map((i) => (a[i] + b[i]) / 2);
  for (let t = 0; t < times; t++) {
    const out = [];
    for (const [a, b, c] of tris) {
      const [ab, bc, ca] = [mid(a, b), mid(b, c), mid(c, a)];
      out.push([a, ab, ca], [ab, b, bc], [ca, bc, c], [ab, bc, ca]);
    }
    tris = out;
  }
  const buf = Buffer.alloc(84 + 50 * tris.length);
  buf.write("marcam test: a dense model", 0);
  buf.writeUInt32LE(tris.length, 80);
  tris.forEach((tr, k) => tr.forEach((v, j) => v.forEach((x, i) => buf.writeFloatLE(x, 84 + 50 * k + 12 + 12 * j + 4 * i))));
  return buf;
}
