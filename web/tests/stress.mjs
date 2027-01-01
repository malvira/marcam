// Stateful browser tests of the web app (Mar: "hand-editing operations is buggy"): scripted
// scenarios and a seeded random "monkey", both driving the real UI and checking the same
// invariants after every action.
//
//   node web/tests/stress.mjs                       (the scenarios and the CI seeds)
//   node web/tests/stress.mjs --seeds 1,2,3 --steps 60
//   node web/tests/stress.mjs --random 20 --steps 120   (20 fresh seeds: a longer local run)
//   node web/tests/stress.mjs --only monkey|scenarios
//   node web/tests/stress.mjs --only scenarios --match "replace the model"
//
// A failure prints the seed and the actions so far: `--seeds <seed> --steps <n>` replays it.
// A page call not answered in 5 minutes, or a scenario still going after 45, is a failure of its own: it says what
// was being done and why (a busy page, a dead one, a lost browser, an engine call that never comes back), takes a
// picture where the page can still give one, and the next scenario gets a fresh page (pagecalls.mjs).
//   MARCAM_STRESS_HANG=busy|engine|crash|gone MARCAM_STRESS_CALL_CAP_MS=20000 node web/tests/stress.mjs --only scenarios --match "then undone"
// makes the first scenario hang that way, to see it caught.
// Needs web/pkg (scripts/build-wasm.*) and Chrome, Edge or Chromium, like e2e.mjs.
import { spawn } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { createServer } from "node:net";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { get as nodeHttpGet } from "node:http";
import { glFlags, gpuGuard, onGpu, softwareGl } from "./gpu_guard.mjs";
import { loadExample } from "./example.mjs";
import { pageCalls } from "./pagecalls.mjs";
// (see harness.newOpsRun: operations added planned at once)
const newOpsRun = (u) => (/[?&]testNewOpsRun\b/.test(u) ? u : u + (u.includes("?") ? "&" : "?") + "testNewOpsRun=1&testNoSW=1");

softwareGl();
// a GET over node:http, the body read to its end (Node's fetch has crashed on Windows CI in
// undici, `assert(!this.paused)`, on a response whose body was left unread)
function httpGet(u) {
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


const here = dirname(fileURLToPath(import.meta.url));
const root = join(here, "..", "..");
const shots = join(here, "screenshots");
mkdirSync(shots, { recursive: true });

const arg = (name, dflt) => (process.argv.includes(name) ? process.argv[process.argv.indexOf(name) + 1] : dflt);
// CI: these seeds, this many actions each
const CI_SEEDS = [1, 2, 3, 4, 5, 6];
let seeds = arg("--seeds", null)?.split(",").map(Number) || CI_SEEDS;
if (arg("--random", null)) seeds = Array.from({ length: Number(arg("--random")) }, () => Math.floor(Math.random() * 1e9));
const STEPS = Number(arg("--steps", 40));
const ONLY = arg("--only", "");
// --match <text>: only the scenarios whose name has it
const MATCH = arg("--match", "");
// MARCAM_STRESS_SHARD=k/n: the scenarios and the seeds in n runs, each in one of them, balanced by how
// long each takes (CI runs 4 shards a side, each a job): the longest first, each to the run with the least
// so far. The heavy ones ("every example" per example, the imported STLs) are spread evenly that way.
const SHARD = /^([0-9]+)\/([0-9]+)$/.exec(process.env.MARCAM_STRESS_SHARD || "")?.slice(1).map(Number) ?? null;
/** About how long an item takes, in PC seconds (full runs' timings, 2026-12-03/04, rounded). */
const cost = (name) => (/^scenario: imported STLs/.test(name) ? 800 : /^scenario: every example/.test(name) ? 500 : /^monkey seed/.test(name) ? 100 : /enable\/disable|engine slow/.test(name) ? 90 : 30);
let shardOf = null;
/** The shard of each of `names` (all this run would do, unsharded): the longest first, to the least loaded. */
function planShards(names) {
  const load = Array(SHARD[1]).fill(0);
  shardOf = new Map();
  for (const n of [...names].sort((a, b) => cost(b) - cost(a) || names.indexOf(a) - names.indexOf(b))) {
    const k = load.indexOf(Math.min(...load));
    shardOf.set(n, k);
    load[k] += cost(n);
  }
}
const mine = (name) => !SHARD || shardOf.get(name) === SHARD[0] - 1;

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
function freePort() {
  return new Promise((resolve) => {
    const s = createServer();
    s.listen(0, "127.0.0.1", () => { const p = s.address().port; s.close(() => resolve(p)); });
  });
}
// (Mar, 2026-12-04) no wait past 5 minutes, however scaled: given up there, saying what it waited on
const WAIT_CAP_MS = 300000;
// a page call's own limit, and a whole scenario's or seed's (the longest, the imported STLs, takes under 30 min on
// GitHub's Windows)
const CALL_CAP_MS = Number(process.env.MARCAM_STRESS_CALL_CAP_MS || WAIT_CAP_MS);
const SCENARIO_CAP_MS = Number(process.env.MARCAM_STRESS_SCENARIO_CAP_MS || 45 * 60000);
async function waitFor(fn, what, timeoutMs = 30000) {
  const t0 = Date.now();
  let last;
  const cap = Math.min(timeoutMs, WAIT_CAP_MS);
  while (Date.now() - t0 < cap) {
    if (page?.lost) throw page.lost;
    try { last = await fn(); if (last) return last; } catch (e) { last = e; }
    await sleep(150);
  }
  if (timeoutMs > cap) console.log(`      (gave up waiting for ${what} at the 5-minute cap; asked for ${Math.round(timeoutMs / 1000)} s)`);
  throw new Error(`timed out waiting for ${what} after ${Math.round(cap / 1000)} s${timeoutMs > cap ? " (the 5-minute cap)" : ""} (${last})`);
}
function findBrowser() {
  const cands = process.platform === "win32"
    ? ["C:/Program Files/Google/Chrome/Application/chrome.exe", "C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe", "C:/Program Files/Microsoft/Edge/Application/msedge.exe"]
    : ["/usr/bin/google-chrome", "/usr/bin/chromium", "/usr/bin/chromium-browser", "/opt/pw-browsers/chromium", "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"];
  const found = cands.find((p) => existsSync(p));
  if (!found) throw new Error("no Chrome/Edge/Chromium found");
  return found;
}

// ------------------------------------------------------------------ browser
const children = [];
const cleanup = () => children.forEach((c) => { try { c.kill(); } catch {} });
process.on("exit", cleanup);
// (Windows, Node 22: Chrome gone with the DevTools socket open can trip an assertion inside
// undici's WebSocket; once closing, that one is not a test failure)
let closing = false;
let page = null;
process.on("uncaughtException", (e) => {
  // (while the tests run: the browser is gone, and the scenario fails for it by its name)
  if ((closing || page) && e?.code === "ERR_ASSERTION" && /undici/.test(e.stack || "")) return void (closing || page.broken());
  console.error(e);
  process.exit(1);
});
const port = await freePort();
// (scripts/serve.py, as :8000 is served: Python's own http.server queues 5 connections, and on Windows a burst past
// them can be refused: a script lost, the page left at "Loading engine..." (probably what full-48 met on Windows))
const py = spawn(process.platform === "win32" ? "python" : "python3", [join(root, "scripts", "serve.py"), String(port), root], { stdio: "ignore" });
children.push(py);
const url = newOpsRun(`http://127.0.0.1:${port}/web/`);
await waitFor(() => httpOk(url), "the web server", 15000);
const profile = mkdtempSync(join(tmpdir(), "marcam-stress-"));
const dport = await freePort();
await gpuGuard();
const browser = spawn(findBrowser(), [
  "--headless=new", `--remote-debugging-port=${dport}`, `--user-data-dir=${profile}`, "--no-first-run", "--no-default-browser-check",
  "--disable-extensions", "--window-size=1400,900",
  ...glFlags(), "about:blank",
], { stdio: "ignore" });
children.push(onGpu(browser));
const version = await waitFor(() => httpGet(`http://127.0.0.1:${dport}/json/version`).then((r) => r.json()), "the browser", 20000);
const ws = new WebSocket(version.webSocketDebuggerUrl);
await new Promise((res, rej) => { ws.onopen = res; ws.onerror = () => rej(new Error("CDP connect failed")); });
const events = [];
const dialogs = [];
let ended = null;
browser.on("exit", (code, signal) => (ended = `its process ended: ${signal ?? `exit ${code}`}`));
// (what the page is at, for a call not answered)
const PAGE_STATE = "JSON.stringify({ state: document.body?.dataset.state, status: document.getElementById('status')?.textContent.slice(0, 200), error: document.getElementById('error')?.textContent.slice(0, 200), engineCallsWaiting: window.__marcam?.inFlight?.(), engineStops: window.__marcam?.traps, workerErrors: window.__marcam?.workerErrors })";
page = pageCalls(ws, {
  capMs: CALL_CAP_MS, state: PAGE_STATE, exited: () => ended,
  onEvent(msg) {
    events.push(msg);
    if (msg.method !== "Page.javascriptDialogOpening") return;
    dialogs.push(msg.params.message);
    page.send("Page.handleJavaScriptDialog", { accept: true, promptText: msg.params.defaultPrompt ?? "" }, msg.sessionId).catch(() => {});
  },
});
const send = page.send;
let targetId = null, sessionId = null;
const S = (m, p) => send(m, p, sessionId);
/** A fresh page (the one before closed), not yet at the app. */
async function newPage() {
  const old = targetId;
  ({ targetId } = await send("Target.createTarget", { url: "about:blank" }));
  if (old) await page.ask("Target.closeTarget", { targetId: old });
  ({ sessionId } = await send("Target.attachToTarget", { targetId, flatten: true }));
  page.attach(sessionId);
  await S("Inspector.enable");
  await S("Page.enable");
  await S("Runtime.enable");
  await S("Emulation.setDeviceMetricsOverride", { width: 1400, height: 900, deviceScaleFactor: 1, mobile: false });
}
/** The app opened in the page, its engine up. */
async function openApp() {
  await S("Page.navigate", { url });
  await waitFor(() => js("document.body.dataset.state === 'ready'"), "the engine", 60000);
  // (the app starts with a blank project: the knob, which a scenario or the monkey starts from)
  await loadExample(js, "knob");
  // (written with an import's starter operations: asked for, as a caller may; Mar: the app
  // itself starts a new project with none)
  await js("localStorage.setItem('marcam.starters', '1'); window.__marcam.project.settings.starters = true; true");
}
await newPage();

async function js(expr) {
  const r = await S("Runtime.evaluate", { expression: expr, awaitPromise: true, returnByValue: true, replMode: true });
  if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description || r.exceptionDetails.text);
  return r.result.value;
}
async function shot(name) {
  // (also of a page given up: none when it cannot give one)
  const r = await page.ask("Page.captureScreenshot", { format: "png" }, sessionId, 60000);
  if (r) writeFileSync(join(shots, `${name}.png`), Buffer.from(r.data, "base64"));
  else console.log(`      (no picture: the page gives none)`);
}
// page errors since `from` (uncaught exceptions and console.error)
const EXPECTED_CONSOLE = [/favicon/i, /net::ERR_/, /Failed to load resource/];
function pageErrors(from = 0) {
  return events.slice(from).flatMap((e) => {
    if (e.method === "Runtime.exceptionThrown") return [e.params.exceptionDetails.exception?.description || e.params.exceptionDetails.text];
    if (e.method === "Runtime.consoleAPICalled" && e.params.type === "error") {
      const t = e.params.args.map((a) => a.value ?? a.description ?? "").join(" ");
      return EXPECTED_CONSOLE.some((r) => r.test(t)) ? [] : [t];
    }
    return [];
  });
}

const busy = () => js("document.body.dataset.state === 'busy' || !!window.__marcam.state.three?.drawing");
const app_settle = () => settle(400);
async function settle(ms = 250) {
  await waitFor(async () => !(await busy()) && (await js("!!window.__marcam.state.registry")), "the app to settle", 240000);
  await sleep(ms);
}

// ------------------------------------------------------------------ invariants
// Everything that must hold whatever was done: the project text parses and the engine finds no
// problem in it; the tree shows the project's operations in its files' order, each once; the
// editor shows the selected operation's own type and only that type's fields; a new operation
// (draft) is what is selected; picking offers only what the operation takes; Generate is
// enabled exactly when there is something to plan; the part is drawn; no page errors.
const INVARIANTS = `(async () => {
  const m = window.__marcam, st = m.state, t = st.tree, bad = [];
  let doc;
  // (an operation being added, its defaults waiting behind a plan: it has no form yet)
  for (let i = 0; t.adding && i < 600; i++) await new Promise((r) => setTimeout(r, 100));
  // (the check waits in the engine behind a plan, and an edit applied meanwhile is not in the
  // text read before it: the page judged against the project as it was. Read again until the
  // text checked is the text there)
  for (let i = 0; i < 20; i++) {
    const text = document.getElementById('job').value, found = [];
    try { doc = JSON.parse(text); } catch (e) { return ['the project text does not parse: ' + e.message]; }
    if (doc.schema_version !== '0.2') return bad;
    try {
      const { result } = await m.engine('checkProject', doc);
      if (result.problems.length) found.push('project problems: ' + result.problems.join('; '));
    } catch (e) { found.push('checkProject failed: ' + e.message); }
    if (document.getElementById('job').value !== text) continue;
    bad.push(...found);
    break;
  }
  if (!t.doc) return bad.concat(['the tree has no project']);
  if (JSON.stringify(t.doc.setups.map((s) => s.id)) !== JSON.stringify(doc.setups.map((s) => s.id))) bad.push('the tree setups differ from the project');
  const s = doc.setups.find((x) => x.id === t.setup);
  if (doc.setups.length && !s) bad.push('the tree shows a setup the project does not have: ' + t.setup);
  if (s) {
    const rows = [...document.querySelectorAll('#tree .tree-op')].map((r) => r.dataset.op);
    const want = s.outputs.flatMap((o) => o.operations);
    if (JSON.stringify(rows) !== JSON.stringify(want)) bad.push('tree rows ' + rows + ' vs outputs ' + want + ' (engine calls waiting: ' + JSON.stringify(m.inFlight?.() ?? []) + ')');
    const ids = s.operations.map((o) => o.id);
    if (new Set(want).size !== want.length) bad.push('an operation is in two files');
    for (const id of ids) if (!want.includes(id)) bad.push(id + ' is in no file');
    for (const id of want) if (!ids.includes(id)) bad.push(id + ' in a file but not an operation');
    for (const r of document.querySelectorAll('#tree .tree-op')) {
      const op = s.operations.find((o) => o.id === r.dataset.op);
      const en = r.querySelector('[data-act="enable"]');
      if (op && en && en.checked !== (op.enabled !== false)) bad.push(op.id + ': enable box out of step');
    }
  }
  // the editor
  const form = document.getElementById('opForm');
  if (t.draft && t.selected !== t.draft.op.id) bad.push('a new operation (' + t.draft.op.id + ') is open but ' + t.selected + ' is selected');
  if (t.selected) {
    const op = t.draft && t.draft.op.id === t.selected ? t.draft.op : t.retype && t.retype.op.id === t.selected ? t.retype.op : s?.operations.find((o) => o.id === t.selected);
    if (!op) bad.push('the selected operation ' + t.selected + ' does not exist (setup ' + t.setup + ': ' + (s?.operations.map((o) => o.id).join(',') ?? 'none') + '; draft ' + (t.draft?.op.id ?? '-') + '; status ' + document.getElementById('status').textContent + '; editor ' + (() => { try { return JSON.parse(document.getElementById('job').value).setups.find((x) => x.id === t.setup).operations.map((o) => o.id).join(','); } catch (e) { return e.message; } })() + '; errors ' + (document.getElementById('opErrors')?.textContent || '') + ')');
    else if (!form) bad.push('no editor for the selected ' + t.selected);
    else {
      const ty = t.types.find((x) => x.kind === op.type);
      if (!ty) bad.push('unknown type ' + op.type);
      const sel = form.elements.__type;
      if (!sel || sel.value !== op.type) bad.push('the editor type ' + (sel && sel.value) + ' is not the operation type ' + op.type);
      if (ty) {
        const names = new Set(ty.params.map((p) => p.name));
        for (const el of form.elements) if (el.name && !el.name.startsWith('__') && !names.has(el.name)) bad.push('the editor shows ' + el.name + ', not a field of ' + op.type);
        if (names.has('tool') && !form.elements.tool) bad.push('no tool field');
      }
    }
  } else if (form) bad.push('an editor with nothing selected');
  // picking
  if (t.picking) {
    const op = t.selected && (t.draft?.op.id === t.selected ? t.draft.op : t.retype?.op.id === t.selected ? t.retype.op : s?.operations.find((o) => o.id === t.selected));
    const ty = op && t.types.find((x) => x.kind === op.type);
    const kinds = ty?.picks?.length ? ty.picks : ['cylindrical_band', 'revolved_band', 'surface'];
    if (!t.pick || !t.pickMesh) bad.push('picking without a picker');
    else {
      if (JSON.stringify(t.pick.mode.kinds) !== JSON.stringify(kinds)) bad.push('the picker takes ' + t.pick.mode.kinds + ' but ' + (op && op.type) + ' takes ' + kinds);
      for (const x of t.pick.list) if (!kinds.includes(x.kind)) bad.push('offered a ' + x.kind + ' for ' + (op && op.type));
      for (const id of t.pick.sel) if (!t.pick.list.some((x) => x.id === id)) bad.push('picked ' + id + ', which is not offered');
    }
  } else if (t.pickMesh) bad.push('the pick highlight stayed after picking ended');
  // Generate: enabled exactly when there is an enabled operation (not while busy)
  if (document.body.dataset.state !== 'busy' && st.registry) {
    const ops = doc.setups.some((x) => x.operations.some((o) => o.enabled !== false && !o.error && (doc.tools || []).some((t) => t.number === o.tool)));
    if (document.getElementById('generate').disabled === ops) bad.push('Generate ' + (ops ? 'disabled with operations' : 'enabled with none') + ' (status ' + document.getElementById('status').textContent + '; engine calls waiting: ' + JSON.stringify(m.inFlight?.() ?? []) + ')');
  }
  if (st.stale && !st.result) bad.push('out of date without results');
  // the part is drawn (a mesh part needs its mesh)
  const v = st.three;
  if (v && !v.failed && doc.models?.length && (doc.models.some((x) => x.kind !== 'mesh') || st.mesh)) {
    if (!v.groups.part.children.length && !t.pickMesh && !v.drawing) bad.push('the part is not drawn');
  }
  return bad;
})()`;

// results of the last Generate: as a fresh plan of the saved project gives, with times shown
const RESULT_CHECK = `(async () => {
  const m = window.__marcam, st = m.state, bad = [];
  if (!st.result || st.stale) return bad;
  const job = JSON.parse(document.getElementById('job').value);
  const a = m.planArgs();
  let fresh;
  try {
    ({ result: fresh } = await m.engine('planAndPost', job, a.machine, st.mesh, { max_points: 150000, libraries: a.libraries, setup: job.schema_version === '0.2' ? st.tree?.setup : undefined, cache: false }));
  } catch (e) { return ['a fresh plan of the project fails: ' + e.message]; }
  const g = (r) => r.programs.map((p) => p.name + '\\n' + p.gcode);
  const x = g(st.result), y = g(fresh);
  if (x.length !== y.length) bad.push('programs ' + x.length + ' vs a fresh plan ' + y.length);
  else x.forEach((s, i) => { if (s !== y[i]) bad.push('program ' + st.result.programs[i].name + ' differs from a fresh plan'); });
  for (const p of st.result.programs) if (!(p.time?.total_s > 0)) bad.push(p.name + ': no time estimate');
  const est = document.getElementById('timeEst');
  if (!est || !est.checkVisibility()) bad.push('no estimated time shown');
  return bad;
})()`;

// ------------------------------------------------------------------ actions
// Each returns a short description for the log, or null when it does not apply now.
const EXAMPLES = ["knob", "knob_finish", "plate", "plaque", "ring", "knob_indexed"];
const STLS = [["knob.stl", "examples/knob/knob.stl"], ["bracket.stl", "tests/fixtures/picking/bracket.stl"], ["oval_grip.stl", "tests/fixtures/picking/oval_grip.stl"]];
// what a model can be replaced with (the one-oval grip: a part whose pocket is gone)
const REPLACEMENTS = [...STLS, ["oval_grip_one_oval.stl", "tests/fixtures/picking/oval_grip_one_oval.stl"]];
const b64 = (p) => readFileSync(join(root, p)).toString("base64");

const A = {
  async loadExample(r) {
    const ex = r.pick(EXAMPLES);
    await js(`document.getElementById('example').value = '${ex}'; document.getElementById('loadExample').click(); true`);
    await settle(400);
    return `load example ${ex}`;
  },
  async importStl(r, which, kind) {
    const [name, path] = which ? STLS.find((x) => x[0] === which) : r.pick(STLS);
    kind = kind || r.pick(name === "knob.stl" ? ["rotary", "indexed", "vise"] : ["vise", "indexed"]);
    await js(`await window.__marcam.project.openText(${JSON.stringify(JSON.stringify({ format: "marcam-project", version: 1, project: { schema_version: "0.2", name: "monkey", models: [], tools: [], setups: [] } }))}, "monkey.marcam.json").then(() => true)`);
    await settle();
    await js(`(() => { const dt = new DataTransfer(); dt.items.add(new File([Uint8Array.from(atob("${b64(path)}"), (c) => c.charCodeAt(0))], "${name}")); const i = document.getElementById('importStlFile'); i.files = dt.files; i.dispatchEvent(new Event('change', { bubbles: true })); return true; })()`);
    // (Mar: no setup dialogs) placed at once on the 4th axis; its type then in its Setup
    // (full-16, the PC, the diagnostic below: the import done, its one setup in the project, the page
    // busy with the starter operations' first plan, 55-69 s in under three suites at once; the 60 s
    // wait had held the import and that plan together) the import first, then its plan, as the other
    // waits for the app are
    await waitFor(() => js("(() => { try { return JSON.parse(document.getElementById('job').value).setups?.length === 1; } catch { return false; } })()"), "the STL in the project", 60000).catch(() => {});
    await waitFor(() => js("(() => { try { return JSON.parse(document.getElementById('job').value).setups?.length === 1 && document.body.dataset.state !== 'busy'; } catch { return false; } })()"), "the STL imported", 240000).catch(async (e) => {
      // (full-14 and full-15, the PC: this wait ran out now and then, on a busy machine and an idle one,
      // and 20 runs since did not show it) what the page was doing, three times 5 s apart (moving on or
      // stuck), its picture and its console: said, then failed as before
      const from = events.length;
      for (let q = 0; q < 3; q++) {
        console.log(`      (the STL import waited for, ${q * 5} s after: ${await js("JSON.stringify((() => { let d; try { d = JSON.parse(document.getElementById('job').value); } catch (x) { d = { bad: x.message }; } return { setups: d.setups?.length, models: d.models?.length, bad: d.bad, state: document.body.dataset.state, status: document.getElementById('status').textContent.slice(0, 200), error: document.getElementById('error').textContent.slice(0, 300), dialogs: [...document.querySelectorAll('dialog[open]')].map((x) => x.id), file: document.getElementById('importStlFile')?.files?.length, mesh: window.__marcam.state.meshName, inFlight: window.__marcam.inFlight?.(), progress: window.__marcam.planProgress, calls: window.__marcam.calls }; })())").catch((x) => x.message)})`);
        if (q < 2) await sleep(5000);
      }
      await shot(`stl_import_waited_${Date.now()}`).catch(() => {});
      const said = events.filter((ev) => ev.method === "Runtime.consoleAPICalled" || ev.method === "Runtime.exceptionThrown").slice(-30).map((ev) => ev.method === "Runtime.exceptionThrown" ? `exception: ${ev.params.exceptionDetails.exception?.description || ev.params.exceptionDetails.text}` : `${ev.params.type}: ${ev.params.args.map((x) => x.value ?? x.description ?? "").join(" ")}`.slice(0, 300));
      console.log(`      (its console, the last ${said.length} lines: ${JSON.stringify(said).slice(0, 3000)}; since: ${events.length - from} events)`);
      throw e;
    });
    await settle(600);
    if (kind !== "rotary") {
      await js("document.querySelector('#tree .tree-setup.active [data-act=setup]').click(); true");
      await waitFor(() => js("!!document.querySelector('#setupHost #setupDialog[open]')"), "the setup's form in its details", 30000);
      await js(`(() => { const b = document.querySelector('#setupHost .sd-kind[data-kind="${kind}"]'); if (b) b.click(); return true; })()`);
      await waitFor(() => js(`JSON.parse(document.getElementById('job').value).setups[0].kind === '${kind}' && document.body.dataset.state !== 'busy'`), `the setup a ${kind}`, 60000);
      await settle(600);
    }
    return `import ${name} as ${kind}`;
  },
  async addOp(r, type) {
    const types = await js("[...document.querySelectorAll('#treeAddType option')].map((o) => o.value)");
    if (!types.length) return null;
    type = type || r.pick(types);
    if (!types.includes(type)) return null;
    await js(`document.getElementById('treeAddType').value = '${type}'; document.getElementById('treeAdd').click(); true`);
    // (Mar: no Apply) a whole one is in the project at once; one not complete yet waits
    await waitFor(() => js(`(() => { const t = window.__marcam.state.tree; const op = t.draft?.op.id === t.selected ? t.draft.op : t.doc?.setups.find((x) => x.id === t.setup)?.operations.find((o) => o.id === t.selected); return op?.type === '${type}' && !!document.getElementById('opForm'); })()`), `a new ${type}`, 15000).catch(() => {});
    await sleep(200);
    return `add ${type}`;
  },
  async apply() {
    // (Enter in the form: it applies as it is changed, this applies it at once)
    if (!(await js("!!document.getElementById('opForm')"))) return null;
    const before = await js("document.getElementById('job').value");
    const what = await js("(() => { const t = window.__marcam.state.tree; return (t.draft?.op.id === t.selected ? 'new ' : t.retype ? 'retyped ' : '') + t.selected; })()");
    await js("document.getElementById('opForm').requestSubmit(); true");
    await sleep(300);
    // a new operation: until it is in the project or refused (its check can wait in the
    // engine behind a live update)
    // (Mar's picking rule) a new one that needs a pick, with none: not applied, nothing to wait for
    if (what.startsWith("new ") && (await js("!!document.getElementById('pickNone') && !window.__marcam.state.tree.picking"))) return `apply ${what} (it waits for a pick)`;
    if (what.startsWith("new ")) {
      const id = what.slice(4);
      await waitFor(() => js(`(() => { const e = document.getElementById('opErrors'); if (e && !e.classList.contains('hidden') && e.textContent) return true; try { return JSON.parse(document.getElementById('job').value).setups.some((s) => s.operations.some((o) => o.id === '${id}')); } catch { return false; } })()`), `${id} applied`, 60000).catch(() => {});
    }
    await waitFor(async () => (await js("document.getElementById('job').value")) !== before || (await js("!document.getElementById('opErrors')?.classList.contains('hidden') || !window.__marcam.state.tree.draft")), "Apply", 15000).catch(() => {});
    await settle(200);
    const err = await js("(() => { const e = document.getElementById('opErrors'); return e && !e.classList.contains('hidden') ? e.textContent : ''; })()");
    return `apply ${what}${err ? ` (refused: ${err.slice(0, 120)})` : ""}`;
  },
  async changeType(r, type) {
    const opts = await js("[...(document.getElementById('opForm')?.elements.__type?.options || [])].map((o) => o.value)");
    if (!opts.length) return null;
    const cur = await js("document.getElementById('opForm').elements.__type.value");
    type = type || r.pick(opts.filter((x) => x !== cur));
    if (!type) return null;
    await js(`(() => { const s = document.getElementById('opForm').elements.__type; s.value = '${type}'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()`);
    // (a preset, "rough3d:indexed": the editor shows its type) the operation's own type: the
    // field has what was just put in it, while the new type's defaults wait behind a plan
    await waitFor(() => js(`(() => { const t = window.__marcam.state.tree; const op = t.draft?.op.id === t.selected ? t.draft.op : t.retype?.op.id === t.selected ? t.retype.op : t.doc?.setups.find((x) => x.id === t.setup)?.operations.find((o) => o.id === t.selected); return op?.type === '${type.split(":")[0]}' && document.getElementById('opForm')?.elements.__type?.value === op.type || /^Cannot change to/.test(document.getElementById('typeNote')?.textContent || ''); })()`), `the editor as ${type}`, 60000).catch(() => {});
    await sleep(200);
    return `change type ${cur} -> ${type}`;
  },
  async editParam(r) {
    const fields = await js(`[...(document.getElementById('opForm')?.elements || [])].filter((e) => e.name && !e.name.startsWith('__') && e.tagName === 'INPUT' && e.type !== 'checkbox' && e.value !== '' && !isNaN(Number(e.value))).map((e) => e.name)`);
    if (!fields.length) return null;
    const f = r.pick(fields);
    const v = await js(`Number(document.getElementById('opForm').elements['${f}'].value)`);
    const nv = Math.round(v * r.pick([0.5, 0.8, 1.25, 1.5, 2]) * 1000) / 1000 || 0.5;
    await js(`(() => { const e = document.getElementById('opForm').elements['${f}']; e.value = '${nv}'; e.dispatchEvent(new Event('input', { bubbles: true })); e.dispatchEvent(new Event('change', { bubbles: true })); return true; })()`);
    await sleep(150);
    return `set ${f} ${v} -> ${nv}`;
  },
  async addLibraryTool(r) {
    if (!(await js("!!document.getElementById('opForm')?.elements.tool"))) return null;
    await js("(() => { const e = document.getElementById('opForm').elements.tool; e.value = '__add'; e.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    const open = await waitFor(() => js("document.getElementById('toolPick').open"), "the tool library", 10000).then(() => true, () => false);
    if (!open) return "add a library tool (no dialog)";
    const n = await js("document.querySelectorAll('#tpList .tp-row').length");
    if (!n) {
      await js("document.getElementById('toolPick').close(); true");
      await sleep(200);
      return "add a library tool (none of its type)";
    }
    const k = r.int(n);
    await js(`document.querySelectorAll('#tpList .tp-row')[${k}].click(); true`);
    await sleep(300);
    await settle(200);
    return `add library tool #${k}`;
  },
  async changeTool(r) {
    const opts = await js("[...(document.getElementById('opForm')?.elements.tool?.options || [])].map((o) => o.value)");
    if (opts.length < 2) return null;
    const v = r.pick(opts);
    await js(`(() => { const e = document.getElementById('opForm').elements.tool; e.value = '${v}'; e.dispatchEvent(new Event('change', { bubbles: true })); return true; })()`);
    await sleep(300);
    await settle(100);
    return `tool ${v}`;
  },
  async pick(r) {
    // (live picking: on while an operation that takes picks is selected)
    const ok = await waitFor(() => js("!!window.__marcam.state.tree.pickMesh && !!window.__marcam.state.tree.pick"), "picking", 3000).then(() => true, () => false);
    if (!ok) return "pick (no picker)";
    await sleep(200);
    const n = await js("window.__marcam.state.tree.pick.list.length");
    let what = "nothing to pick";
    if (n) {
      const k = r.int(n);
      // a canvas point on one of its faces
      const at = await js(`(() => { const v = window.__marcam.state.three, t = window.__marcam.state.tree; const target = t.pick.list[${k}];
        const want = new Set(target.faces); const el = v.renderer.domElement; const tri = t.regions.tri; const ray = new v.THREE.Raycaster();
        for (let q = 0; q < t.regions.of.length; q++) { if (!want.has(t.regions.list[t.regions.of[q]].id)) continue;
          const c = new v.THREE.Vector3(...[0, 1, 2].map((d) => (tri[9*q+d] + tri[9*q+3+d] + tri[9*q+6+d]) / 3)).project(v.camera);
          if (Math.abs(c.x) > 0.95 || Math.abs(c.y) > 0.95) continue;
          ray.setFromCamera(new v.THREE.Vector2(c.x, c.y), v.camera); const hit = ray.intersectObject(t.pickMesh)[0];
          if (hit && want.has(t.regions.list[t.regions.of[hit.faceIndex]].id)) return [(c.x + 1) / 2 * el.clientWidth, (1 - c.y) / 2 * el.clientHeight, target.label]; }
        return null; })()`);
      if (at) {
        await js(`await window.__marcam.tree.pickAt(${at[0]}, ${at[1]}).then(() => true)`);
        what = at[2];
      } else what = "a feature out of view";
    }
    await sleep(200);
    const invPicking = await js(`await ${INVARIANTS}`);
    // (no Done picking: each pick is an edit of its own; picking stays on)
    await sleep(300);
    return { log: `pick ${what}`, extra: invPicking };
  },
  async ungeom(r) {
    const n = await js("document.querySelectorAll('#geometryList [data-ungeom]').length");
    if (!n) return null;
    const k = r.int(n + 1);
    if (k === n) await js("document.getElementById('geomClear').click(); true");
    else await js(`document.querySelectorAll('#geometryList [data-ungeom]')[${k}].click(); true`);
    await sleep(300);
    await settle(200);
    return k === n ? "clear the picks" : `remove pick ${k}`;
  },
  async select(r) {
    const ids = await js("[...document.querySelectorAll('#tree .tree-op')].map((x) => x.dataset.op)");
    if (!ids.length) return null;
    const id = r.pick(ids);
    await js(`document.querySelector('#tree .tree-op[data-op="${id}"] [data-act="select"]').click(); true`);
    await sleep(200);
    return `select ${id}`;
  },
  async move(r) {
    const ids = await js("[...document.querySelectorAll('#tree .tree-op')].map((x) => x.dataset.op)");
    if (ids.length < 2) return null;
    const [a, b] = [r.pick(ids), r.pick(ids)];
    if (a === b) return null;
    const after = r.int(2) === 1;
    await js(`await window.__marcam.tree.moveOp('${a}', '${b}', ${after}).then(() => true)`);
    await settle(100);
    return `move ${a} ${after ? "after" : "before"} ${b}`;
  },
  async nudge(r) {
    const sel = await js("window.__marcam.state.tree.selected");
    if (!sel || !(await js(`!!document.querySelector('#tree .tree-op[data-op="${sel}"]')`))) return null;
    const up = r.int(2) === 1;
    await js(`(() => { document.getElementById('tree').dispatchEvent(new KeyboardEvent('keydown', { key: '${up ? "ArrowUp" : "ArrowDown"}', altKey: true, bubbles: true })); return true; })()`);
    await sleep(300);
    await settle(100);
    return `Alt+${up ? "Up" : "Down"} ${sel}`;
  },
  async rowAct(r, act) {
    const ids = await js(`[...document.querySelectorAll('#tree .tree-op')].filter((x) => { const b = x.querySelector('[data-act="${act}"]'); return b && !b.disabled; }).map((x) => x.dataset.op)`);
    if (!ids.length) return null;
    const id = r.pick(ids);
    await js(`document.querySelector('#tree .tree-op[data-op="${id}"] [data-act="${act}"]').click(); true`);
    await sleep(300);
    await settle(100);
    return `${act} ${id}`;
  },
  async replaceModel(r, which) {
    // a project with a mesh model only
    if (!(await js("(() => { try { return JSON.parse(document.getElementById('job').value).models?.some((m) => m.kind === 'mesh') && !!window.__marcam.state.mesh; } catch { return false; } })()"))) return null;
    const [name, path] = which ? REPLACEMENTS.find((x) => x[0] === which) : r.pick(REPLACEMENTS);
    await js(`(() => { const dt = new DataTransfer(); dt.items.add(new File([Uint8Array.from(atob("${b64(path)}"), (c) => c.charCodeAt(0))], "${name}")); const i = document.getElementById('replaceModelFile'); i.files = dt.files; i.dispatchEvent(new Event('change', { bubbles: true })); return true; })()`);
    await sleep(400);
    await settle(400);
    // whatever is in error is marked in the tree, and nothing in error is planned
    const st = await js(`(() => { const d = JSON.parse(document.getElementById('job').value), s = d.setups.find((x) => x.id === window.__marcam.state.tree.setup) || d.setups[0];
      const errs = s.operations.filter((o) => o.error).map((o) => o.id);
      const marked = [...document.querySelectorAll('#tree .tree-op')].filter((x) => x.querySelector('.op-error')).map((x) => x.dataset.op);
      return { errs, marked, file: d.models.find((m) => m.kind === 'mesh')?.file }; })()`);
    const extra = [];
    if (JSON.stringify(st.errs) !== JSON.stringify(st.marked)) extra.push(`operations in error ${st.errs} but marked ${st.marked}`);
    return { log: `replace the model with ${name}${st.errs.length ? ` (in error: ${st.errs.join(", ")})` : ""}`, extra };
  },
  async cancel() {
    if (!(await js("!!document.getElementById('cancelDraft')"))) return null;
    await js("document.getElementById('cancelDraft').click(); true");
    await sleep(200);
    return "cancel";
  },
  async undo() {
    if (!(await js("!!document.getElementById('undoSetup') && !document.getElementById('undoBar').classList.contains('hidden')"))) return null;
    await js("document.getElementById('undoSetup').click(); true");
    await settle(400);
    return "undo";
  },
  // Edit > Undo / Redo by their keys (on the page, not in a field)
  async histUndo() {
    if (!(await js("window.__marcam.state.history.undo.length > 0 && !document.querySelector('dialog[open]:not(.embedded)')"))) return null;
    await js("document.body.dispatchEvent(new KeyboardEvent('keydown', { key: 'z', ctrlKey: true, bubbles: true })); true");
    await settle(400);
    return "Ctrl+Z";
  },
  async histRedo() {
    if (!(await js("window.__marcam.state.history.redo.length > 0 && !document.querySelector('dialog[open]:not(.embedded)')"))) return null;
    await js("document.body.dispatchEvent(new KeyboardEvent('keydown', { key: 'z', ctrlKey: true, shiftKey: true, bubbles: true })); true");
    await settle(400);
    return "Ctrl+Shift+Z";
  },
  /** Undo everything: the project as it was opened (its text and its mesh); redo
   *  everything: the newest project the history holds. */
  async historyRoundTrip() {
    const r = await js(`await (async () => {
      const pr = window.__marcam.project, h = window.__marcam.state.history, st = window.__marcam.state;
      // (redone first, what is still to redo: the newest state the history holds)
      while (await pr.redo());
      const final = { text: document.getElementById('job').value, mesh: st.mesh };
      let n = 0, m = 0;
      while (await pr.undo()) n++;
      const back = { text: document.getElementById('job').value === h.base.text, mesh: st.mesh === h.base.mesh };
      while (await pr.redo()) m++;
      const fwd = { text: document.getElementById('job').value === final.text, mesh: st.mesh === final.mesh };
      return { n, m, back, fwd };
    })()`);
    await settle(400);
    const extra = [];
    if (!r.back.text || !r.back.mesh) extra.push(`undo all (${r.n}): not the project as opened (text ${r.back.text}, mesh ${r.back.mesh})`);
    if (!r.fwd.text || !r.fwd.mesh) extra.push(`redo all (${r.m}): not the final project (text ${r.fwd.text}, mesh ${r.fwd.mesh})`);
    if (r.n !== r.m) extra.push(`${r.n} undone but ${r.m} redone`);
    return { log: `undo all (${r.n}), redo all (${r.m})`, extra };
  },
  async generate() {
    // (disabled while an update after the edits plans: waited for, a while)
    await waitFor(() => js("!document.getElementById('generate').disabled || document.body.dataset.state !== 'busy'"), "Replan all", 120000).catch(() => {});
    if (await js("document.getElementById('generate').disabled")) return null;
    await js("document.getElementById('generate').click(); true");
    await sleep(300);
    await settle(200);
    const err = await js("document.body.dataset.state === 'error' ? document.getElementById('error').textContent : ''");
    return { log: `generate${err ? ` (failed: ${err.slice(0, 150)})` : ""}`, extra: err ? [] : await js(`await ${RESULT_CHECK}`) };
  },
  async saveReopen() {
    // (the project saved is the one compared: read once. Read apart, an operation being added
    // landed between the two reads, on a slow runner, and the file had it but "before" not)
    const text = await js(`JSON.stringify((() => { const st = window.__marcam.state; const project = JSON.parse(document.getElementById('job').value);
      const meshes = {}; const mf = project.models?.find((m) => m.kind === 'mesh')?.file;
      if (mf && st.mesh) { let bin = ''; for (let i = 0; i < st.mesh.length; i += 8192) bin += String.fromCharCode(...st.mesh.subarray(i, i + 8192)); meshes[mf] = btoa(bin); }
      return { format: 'marcam-project', version: 1, project, meshes, view: { hidden: [...st.hidden] } }; })())`);
    const before = JSON.stringify(JSON.parse(text).project);
    await js(`await window.__marcam.project.openText(${JSON.stringify(text)}, "reopened.marcam.json").then(() => true)`);
    await settle(400);
    const after = await js("document.getElementById('job').value");
    const same = JSON.stringify(JSON.parse(before)) === JSON.stringify(JSON.parse(after));
    // (what differs: each setup's operations, and the top-level fields changed)
    const diff = () => {
      const a = JSON.parse(before), b = JSON.parse(after);
      const ops = (d) => (d.setups || []).map((s) => `${s.id}:${s.operations.map((o) => o.id).join(",")}`).join(" ");
      const keys = [...new Set([...Object.keys(a), ...Object.keys(b)])].filter((k) => JSON.stringify(a[k]) !== JSON.stringify(b[k]));
      return `saved ${a.name} ${ops(a)}, reopened ${b.name} ${ops(b)}; fields changed: ${keys.join(",")}`;
    };
    return { log: "save and reopen", extra: same ? [] : [`the reopened project differs from the saved one (${diff()})`] };
  },
};

// (what is being done, for a call not answered: the action and what it was given)
let doing = "";
for (const [name, f] of Object.entries(A))
  A[name] = (...a) => {
    doing = [name, ...a.filter((x) => typeof x === "string")].join(" ");
    if (process.env.MARCAM_STRESS_TRACE) console.log(`      ${new Date().toTimeString().slice(0, 8)} ... ${doing}`);
    return f(...a);
  };

// the monkey's choice of action, weighted
const WEIGHTS = [
  ["loadExample", 3], ["importStl", 2], ["addOp", 8], ["apply", 8], ["changeType", 6], ["editParam", 6], ["changeTool", 3], ["addLibraryTool", 1],
  ["pick", 5], ["ungeom", 2], ["select", 6], ["move", 2], ["nudge", 2], ["enable", 3], ["eye", 2], ["delete", 3], ["cancel", 2], ["undo", 1], ["histUndo", 3], ["histRedo", 2],
  ["generate", 4], ["saveReopen", 2], ["replaceModel", 2],
];
function rng(seed) {
  let a = seed >>> 0;
  const next = () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
  return { next, int: (n) => Math.floor(next() * n), pick: (xs) => xs[Math.floor(next() * xs.length)] };
}
async function act(name, r, ...args) {
  if (["enable", "eye", "delete"].includes(name)) return A.rowAct(r, name);
  return A[name](r, ...args);
}

/** Run actions, checking the invariants after each; throws with the log on a failure. */
async function run(label, steps, strict = false) {
  const log = [];
  const fail = (m) => Object.assign(new Error(m), { log });
  // (past its time: every call of it fails from then on, so it ends)
  let over = false, n = 0;
  const timer = setTimeout(async () => {
    const at = await page.look();
    if (!over) page.giveUp(`still going after ${Math.round(SCENARIO_CAP_MS / 60000)} min: ${at}`);
  }, SCENARIO_CAP_MS);
  try {
    for (const step of steps) {
      const mark = events.length;
      doing = "";
      n++;
      let out;
      try {
        out = await step();
      } catch (e) {
        if (page.lost) throw e;
        throw fail(`${label}: ${e.message}`);
      }
      // (given up within the step, its error let pass there)
      if (page.lost) throw page.lost;
      if (out == null) {
        // a scenario's steps must all happen; the monkey's may not apply
        if (strict) throw fail(`${label}: step ${log.length + 1} could not be done`);
        continue;
      }
      const { log: line, extra = [] } = typeof out === "string" ? { log: out } : out;
      log.push(line);
      // (MARCAM_STRESS_TRACE: each action as it begins, each step as it is done, and when)
      if (process.env.MARCAM_STRESS_TRACE) console.log(`      ${new Date().toTimeString().slice(0, 8)} ${line}`);
      await sleep(100);
      doing = `the checks after "${line}"`;
      const bad = [...extra, ...(await js(`await ${INVARIANTS}`)), ...pageErrors(mark).map((e) => `page error: ${e.slice(0, 300)}`)];
      if (bad.length) throw fail(`${label}, after "${line}":\n  ${bad.join("\n  ")}`);
    }
    return log;
  } catch (e) {
    if (page.lost) throw fail(`${label}: given up in step ${n}${doing ? `, at ${doing}` : ""}: ${page.lost.message}`);
    throw e.log ? e : fail(`${label}: ${e.message}`);
  } finally {
    over = true;
    clearTimeout(timer);
  }
}
/** After a failure, its picture taken: a page given up is replaced by a fresh one. (A browser gone fails here: the
 *  run ends.) */
async function freshIfLost() {
  if (!page.lost) return false;
  page.reset();
  await newPage();
  await openApp();
  return true;
}
// (MARCAM_STRESS_HANG: a hang made, see the top)
const HANGS = {
  busy: () => js("for (;;);"),
  engine: () => js("await new Promise(() => {})"),
  crash: () => S("Page.crash"),
  gone: () => (browser.kill("SIGKILL"), js("await new Promise(() => {})")),
};
let hang = HANGS[process.env.MARCAM_STRESS_HANG];

// ------------------------------------------------------------------ scenarios
const results = [];
function report(name, ok, detail = "") {
  results.push({ name, ok });
  console.log(`${ok ? "PASS" : "FAIL"}  ${name}${detail ? `  (${detail.replaceAll("\n", " | ")})` : ""}`);
}
const r0 = rng(0);
const SCENARIOS = {
  // Mar's: a new Bore turned into a 3D finish before Apply: the picker takes faces
  "a new bore changed to 3D finishing before Apply picks faces, not holes": () => [
    () => A.importStl(r0, "bracket.stl", "vise"),
    () => A.addOp(r0, "bore"),
    () => A.changeType(r0, "raster3d"),
    async () => {
      const r = await A.pick(rng(7));
      const s = await js("({ type: document.getElementById('opForm').elements.__type.value, notes: document.getElementById('pickNotes')?.textContent || '' })");
      return { log: r.log, extra: [...r.extra, ...(/not a hole/.test(s.notes) ? ["the picker still wants holes"] : []), ...(s.type !== "raster3d" ? [`type ${s.type}`] : [])] };
    },
    () => A.apply(),
    () => A.generate(),
  ],
  // the same through the Add box: a bore open and picking, then a 3D finish added instead
  "a new bore being picked for, replaced by a new 3D finish: the picker follows": () => [
    () => A.importStl(r0, "bracket.stl", "vise"),
    () => A.addOp(r0, "bore"),
    async () => {
      await waitFor(() => js("!!window.__marcam.state.tree.pickMesh"), "picking for the bore", 30000);
      return "start picking for the bore";
    },
    () => A.addOp(r0, "raster3d"),
    () => A.pick(rng(5)),
    () => A.apply(),
  ],
  // monkey seed 214319562: enabling an operation whose type change is pending
  "enable/disable an operation while its type change is pending": () => [
    () => A.importStl(r0, "knob.stl", "vise"),
    () => A.addOp(r0, "contour"),
    () => A.apply(),
    async () => {
      const id = await js("document.querySelector('#tree .tree-op:last-child')?.dataset.op || [...document.querySelectorAll('#tree .tree-op')].pop().dataset.op");
      if ((await js("window.__marcam.state.tree.selected")) !== id) await A.select({ pick: () => id });
      return `select ${id}`;
    },
    () => A.changeType(r0, "bore"),
    () => A.rowAct({ pick: (xs) => xs[xs.length - 1] }, "enable"),
    () => A.rowAct({ pick: (xs) => xs[xs.length - 1] }, "enable"),
    () => A.apply(),
  ],
  // monkey seed 775709100: a new operation still being made when the project is reopened
  "a new operation still being made when another project opens is dropped": () => [
    () => A.loadExample({ pick: () => "knob" }),
    async () => {
      // Add, and at once open the project again (no waiting for the engine's defaults)
      await js("document.getElementById('treeAddType').value = 'rotary_parallel'; document.getElementById('treeAdd').click(); true");
      const r = await A.saveReopen();
      const draft = await js("!!window.__marcam.state.tree.draft");
      return { log: "add, reopen at once", extra: [...r.extra, ...(draft ? ["the new operation came into the reopened project"] : [])] };
    },
    () => A.addOp(r0, "bore"),
    () => A.apply(),
  ],
  // Mar: replace the model; operations whose picked feature is gone are in error, left out
  "replace the model: a pocket whose oval is gone is in error and left out; undo; picked again": () => [
    () => A.importStl(r0, "oval_grip.stl", "vise"),
    async () => {
      // a pocket on the right oval (detected), facing on the left one
      // the detected pocket whose outline is on the right (X > 30)
      await js(`await (async () => { const st = window.__marcam.state; const d = JSON.parse(document.getElementById('job').value);
        const { result } = await window.__marcam.engine('pickables', d, { setup: d.setups[0].id }, st.mesh);
        const right = result.pickables.find((x) => x.kind === 'pocket' && x.data.outline[0][0] > 30);
        const b = [...document.querySelectorAll('#detected .detected-btn')].find((x) => (x.dataset.ids || '').split(',').includes(right.id));
        b.click(); return true; })()`);
      // (its defaults and its pick come from the engine: there when they have come)
      await waitFor(() => js("JSON.parse(document.getElementById('job').value).setups[0].operations.some((o) => o.type === 'pocket' && o.picks?.length)"), "the pocket in the project", 60000);
      await app_settle();
      return "pocket the right oval";
    },
    () => A.generate(),
    async () => {
      const r = await A.replaceModel(r0, "oval_grip_one_oval.stl");
      const s = await js("(() => { const d = JSON.parse(document.getElementById('job').value); return { errs: d.setups[0].operations.filter((o) => o.error).length, n: d.setups[0].operations.length }; })()");
      return { log: r.log, extra: [...r.extra, ...(s.errs === 1 ? [] : [`${s.errs} operations in error, wanted 1 (the pocket)`])] };
    },
    () => A.generate(),
    () => A.undo(),
    async () => {
      const errs = await js("JSON.parse(document.getElementById('job').value).setups[0].operations.filter((o) => o.error).length");
      return { log: "after undo", extra: errs ? [`${errs} still in error after undo`] : [] };
    },
    () => A.replaceModel(r0, "oval_grip_one_oval.stl"),
    () => A.saveReopen(),
    async () => {
      const errs = await js("JSON.parse(document.getElementById('job').value).setups[0].operations.filter((o) => o.error).length");
      return { log: "reopened", extra: errs === 1 ? [] : [`${errs} in error after reopening, wanted 1`] };
    },
    () => A.replaceModel(r0, "oval_grip.stl"),
    async () => {
      const errs = await js("JSON.parse(document.getElementById('job').value).setups[0].operations.filter((o) => o.error).length");
      return { log: "the original part again", extra: errs ? [`${errs} still in error on the original part`] : [] };
    },
    () => A.generate(),
  ],
  // monkey seed 1: the plaque (a relief from an image) replaced by an STL was not drawn
  "the plaque's relief replaced by an STL is drawn and plans": () => [
    () => A.loadExample({ pick: () => "plaque" }),
    () => A.replaceModel(r0, "oval_grip_one_oval.stl"),
    () => A.generate(),
  ],
  // (forms apply as they change, no Cancel: Undo is the way back)
  "an applied operation's type changed, then undone: the old one is back": () => [
    () => A.importStl(r0, "bracket.stl", "vise"),
    () => A.select({ pick: (xs) => xs[0] }),
    async () => {
      const before = await js("document.getElementById('job').value");
      await A.changeType(r0, "contour");
      await settle(400);
      const changed = await js("document.getElementById('job').value");
      await A.histUndo();
      const after = await js("document.getElementById('job').value");
      const t = await js("document.getElementById('opForm')?.elements.__type?.value || ''");
      return { log: "retype then undo", extra: changed !== before && before === after && t !== "contour" ? [] : [`undo did not restore the operation (changed ${changed !== before}, restored ${before === after}, form ${t})`] };
    },
  ],
  "an applied operation's type changed and applied: picks it cannot take are cleared": () => [
    () => A.importStl(r0, "bracket.stl", "vise"),
    async () => {
      // the detected holes start a drilling
      await js("document.querySelector('#detected .detected-btn')?.click(); true");
      await settle(500);
      return "drill the detected holes";
    },
    async () => {
      await A.changeType(r0, "pocket");
      const note = await js("document.getElementById('typeNote')?.textContent || ''");
      return { log: "drill -> pocket", extra: /points/.test(note) ? [] : [`no note about the cleared points: ${note}`] };
    },
    () => A.apply(),
    async () => {
      const op = await js("JSON.parse(document.getElementById('job').value).setups[0].operations.find((o) => o.type === 'pocket')");
      return { log: "check the pocket", extra: op && op.points === undefined ? [] : [`pocket ${JSON.stringify(op)}`] };
    },
    () => A.generate(),
  ],
  // (the monkey, on a slow runner: Undo's refresh ended after the plan it set off had begun, and it
  // said "ready" over it) every message to a worker 0.7 s late
  "Undo with the engine slow: the page is not said to be ready while it plans": () => [
    () => A.importStl(r0, "bracket.stl", "vise"),
    () => A.addOp(r0, "face"),
    () => A.addOp(r0, "raster3d"),
    async () => {
      await settle(800);
      await js("(() => { const pm = Worker.prototype.postMessage; window.__pm = pm; Worker.prototype.postMessage = function (...a) { setTimeout(() => pm.apply(this, a), 700); }; return true; })()");
      try {
        const bad = [];
        await js("(() => { window.__wrong = 0; window.__planned = 0; window.__said = null; const f = () => { if (window.__marcam.state.planning) { window.__planned++; if (document.body.dataset.state !== 'busy') { window.__wrong++; window.__said ||= document.getElementById('status').textContent; } } window.__raf = requestAnimationFrame(f); }; f(); return true; })()");
        await js("document.body.dispatchEvent(new KeyboardEvent('keydown', { key: 'z', ctrlKey: true, bubbles: true })); true");
        await sleep(4000);
        await settle(800);
        const r = await js("(cancelAnimationFrame(window.__raf), { wrong: window.__wrong, planned: window.__planned, said: window.__said })");
        if (!r.planned) bad.push("nothing was planned after the undo: nothing checked");
        if (r.wrong) bad.push(`said to be ready or done in ${r.wrong} of ${r.planned} frames while it planned (first: ${r.said})`);
        return { log: `undo, the engine slow (${JSON.stringify(r)})`, extra: bad };
      } finally {
        await js("Worker.prototype.postMessage = window.__pm; true");
        await settle(1500);
      }
    },
  ],
  // (the plan before landing while a newer one had begun, its refresh of the tree slow: it said it was
  // done over the newer one's "Updating") the tree's refresh after a plan 2.5 s long, Redo within it
  "an edit while the plan before it lands: the page is not said to be done while it plans": () => [
    () => A.importStl(r0, "bracket.stl", "vise"),
    () => A.addOp(r0, "face"),
    () => A.addOp(r0, "raster3d"),
    async () => {
      await settle(800);
      const key = (shift) => js(`document.body.dispatchEvent(new KeyboardEvent('keydown', { key: '${shift ? "Z" : "z"}', ctrlKey: true, shiftKey: ${shift}, bubbles: true })); true`);
      await js("(() => { const t = window.__marcam.tree, r = t.refresh; window.__refresh = r; t.refresh = async function (...a) { const x = await r.apply(this, a); await new Promise((k) => setTimeout(k, 2500)); return x; }; window.__was = window.__marcam.state.result; return true; })()");
      try {
        const bad = [];
        await key(false);
        let landed = false;
        for (let k = 0; k < 400 && !landed; k++) landed = (await js("window.__marcam.state.result !== window.__was && !!window.__marcam.state.planning")) || (await sleep(50), false);
        if (!landed) bad.push("the plan after the undo never landed: nothing checked");
        await js("(() => { window.__wrong = 0; window.__planned = 0; window.__said = null; const f = () => { if (window.__marcam.state.planning) { window.__planned++; if (document.body.dataset.state !== 'busy') { window.__wrong++; window.__said ||= document.getElementById('status').textContent; } } window.__raf = requestAnimationFrame(f); }; f(); return true; })()");
        await key(true);
        await sleep(4000);
        await settle(800);
        const r = await js("(cancelAnimationFrame(window.__raf), { wrong: window.__wrong, planned: window.__planned, said: window.__said })");
        if (!r.planned) bad.push("nothing was planned after the redo: nothing checked");
        if (r.wrong) bad.push(`said to be ready or done in ${r.wrong} of ${r.planned} frames while it planned (first: ${r.said})`);
        return { log: `undo, redo as its plan lands (${JSON.stringify(r)})`, extra: bad };
      } finally {
        await js("window.__marcam.tree.refresh = window.__refresh; true");
        await settle(1500);
      }
    },
  ],
  // (New during a long plan: the new project's tree came when the old plan was done)
  "a new project during a long plan: there at once, the old plan stopped": () => [
    () => A.importStl(r0, "bracket.stl", "vise"),
    () => A.addOp(r0, "raster3d"),
    async () => {
      await settle(800);
      await js("(() => { const t = window.__marcam.state.tree; window.__marcam.tree.edit((d) => { const s = d.setups[0], o = s.operations.find((x) => x.id === t.selected), out = s.outputs.find((x) => x.operations.includes(o.id)); o.stepover = 0.004; for (let k = 1; k < 10; k++) { const id = 'fine' + k; s.operations.push({ ...structuredClone(o), id, angle: 7 * k }); out.operations.push(id); } return 'ten very fine passes'; }); return true; })()");
      await js("window.confirm = () => true; true");
      const planning = () => js("window.__marcam.inFlight().find((c) => c.cmd === 'planAndPost')?.s ?? -1");
      await waitFor(async () => (await planning()) > 1, "the long plan under way", 60000);
      const t0 = Date.now();
      await js("document.getElementById('projectNew').click(); true");
      await waitFor(() => js("!!document.getElementById('treeAddKind') && JSON.parse(document.getElementById('job').value).setups.length === 0"), "the new project in the tree", 240000);
      const ms = Date.now() - t0, still = await planning();
      console.log(`      (the new project in the tree after ${ms} ms; the old plan ${still >= 0 ? "still running" : "stopped"})`);
      const bad = [];
      if (still >= 0) bad.push("the old project's plan still runs");
      // (the ten passes take longer than this; a fresh engine, a second or two, more on a CI runner)
      if (ms > 10000) bad.push(`the new project came after ${ms} ms`);
      // and it works: a setup added, nothing of the old plan comes back
      await js("document.getElementById('treeAddSetup').click(); true");
      await waitFor(() => js("JSON.parse(document.getElementById('job').value).setups.length === 1"), "a setup in it", 60000);
      await settle(1500);
      if (await js("!!window.__marcam.state.result?.programs?.length")) bad.push("the old plan's results came back");
      return { log: `new project during a plan (${ms} ms)`, extra: bad };
    },
  ],
  // (a slow runner: the engine behind a plan) what is asked for while it answers is not lost:
  // every message to a worker 0.7 s late
  "an engine slow to answer: types picked one after the other, operations added one after the other": () => [
    () => A.importStl(r0, "bracket.stl", "vise"),
    () => A.addOp(r0, "face"),
    async () => {
      await settle(800);
      await js("(() => { const pm = Worker.prototype.postMessage; window.__pm = pm; Worker.prototype.postMessage = function (...a) { setTimeout(() => pm.apply(this, a), 700); }; return true; })()");
      try {
        const pick = (type) => js(`(() => { const s = document.getElementById('opForm').elements.__type; s.value = '${type}'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()`);
        const at = () => js("(() => { const t = window.__marcam.state.tree; const op = JSON.parse(document.getElementById('job').value).setups[0].operations.find((o) => o.id === t.selected); return [op?.type, document.getElementById('opForm')?.elements.__type?.value, t.retype?.op.type || '-'].join(); })()");
        const bad = [];
        // (the last one picked is what it becomes: picked before the one before has its
        // defaults, and while the one before is being checked)
        for (const [first, wait, last] of [["raster3d", 250, "waterline"], ["raster3d", 1100, "waterline"], ["face", 1100, "waterline"], ["face", 250, "waterline"]]) {
          await pick(first);
          await sleep(wait);
          await pick(last);
          const ok = await waitFor(async () => (await at()) === `${last},${last},-`, `the operation a ${last}`, 30000).then(() => true, () => false);
          await settle(2500);
          if (!ok || (await at()) !== `${last},${last},-`) bad.push(`${first}, ${wait} ms later ${last}: project, form, pending ${await at()}`);
        }
        const n0 = await js("JSON.parse(document.getElementById('job').value).setups[0].operations.length");
        const add = (type) => js(`document.getElementById('treeAddType').value = '${type}'; document.getElementById('treeAdd').click(); true`);
        await add("raster3d");
        await waitFor(() => js("window.__marcam.state.tree.draft?.op.type === 'raster3d'"), "the new raster3d's form", 30000);
        await add("waterline");
        const types = () => js("(() => { const o = JSON.parse(document.getElementById('job').value).setups[0].operations; return [new Set(o.map((x) => x.id)).size, ...o.map((x) => x.type)].join(); })()");
        const want = `${n0 + 2},`;
        const both = await waitFor(async () => { const x = await types(); return x.startsWith(want) && /raster3d,waterline$/.test(x); }, "both in the project", 60000).then(() => true, () => false);
        if (!both) bad.push(`raster3d then waterline added at once: ${await types()}, wanted ${n0 + 2} with both; ${await js("document.getElementById('addWhy')?.textContent || ''")}`);
        // (a number typed in the Stock pane, drawn again between its last digit and the moment it
        // applies: the whole number is the project's, not its first digit)
        await js("document.querySelector('#tree .tree-setup.active [data-act=stock]').click(); true");
        await waitFor(() => js("!!document.getElementById('stX')"), "the stock's size", 30000);
        await settle(1500);
        for (const [k, gap] of [500, 600, 700, 750, 800, 850, 900].entries()) {
          const want = 61 + k;
          await js(`await (async () => { const type = (v) => { const e = document.getElementById('stX'); e.focus(); e.value = v; e.dispatchEvent(new Event('input', { bubbles: true })); }; type('6'); await new Promise((r) => setTimeout(r, ${gap})); type('${want}'); return true; })()`);
          const got = () => js("(() => { const b = JSON.parse(document.getElementById('job').value).setups[0].stock; return Math.round((b.max[0] - b.min[0]) * 1000) / 1000; })()");
          await waitFor(async () => (await got()) === want, "the size typed", 6000).catch(() => {});
          if ((await got()) !== want) bad.push(`stock X typed ${want} (${gap} ms between): ${await got()} in the project, the field says ${await js("document.getElementById('stX')?.value")}`);
          await settle(1200);
        }
        return { log: "types and operations, one after the other, the engine slow", extra: bad };
      } finally {
        await js("Worker.prototype.postMessage = window.__pm; true");
        await settle(1500);
      }
    },
    () => A.generate(),
  ],
  "switching to another operation with a new one open drops the new one, Apply edits the selected": () => [
    () => A.loadExample(rng(3)),
    () => A.addOp(r0, "raster3d"),
    () => A.select({ pick: (xs) => xs[0] }),
    async () => {
      const n0 = await js("JSON.parse(document.getElementById('job').value).setups[0].operations.length");
      await A.apply();
      const n1 = await js("JSON.parse(document.getElementById('job').value).setups[0].operations.length");
      return { log: "apply the selected", extra: n1 === n0 ? [] : [`operations ${n0} -> ${n1}: the dropped new one came in`] };
    },
  ],
  "deleting the operation being edited, changing the setup mid-edit": () => [
    () => A.loadExample({ pick: () => "knob_indexed" }),
    () => A.select({ pick: (xs) => xs[0] }),
    () => A.changeType(r0),
    () => A.rowAct({ pick: (xs) => xs[0] }, "delete"),
    () => A.addOp(r0),
    async () => {
      const n = await js("document.querySelectorAll('#treeSetup option').length");
      if (n < 2) return "one setup";
      await js("(() => { const s = document.getElementById('treeSetup'); s.value = s.options[1].value; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
      await sleep(300);
      return "other setup mid-edit";
    },
    () => A.generate(),
  ],
  // (each example a scenario of its own: on the PC each in a hold of the test lock, all of them
  // together held it past its 30 minutes)
  ...Object.fromEntries(EXAMPLES.map((ex) => [`every example (${ex}): add every type, generate, save and reopen`, () => [
      () => A.loadExample({ pick: () => ex }),
      async () => {
        const types = await js("[...document.querySelectorAll('#treeAddType option')].map((o) => o.value)");
        const bad = [];
        for (const ty of types) {
          await A.addOp(r0, ty);
          const msg = await A.apply();
          if (/refused/.test(msg)) bad.push(`${ex}: a new ${ty} with its defaults is refused: ${msg}`);
          const inv = await js(`await ${INVARIANTS}`);
          if (inv.length) bad.push(`${ex} + ${ty}: ${inv.join("; ")}`);
        }
        return { log: `${ex}: added ${types.length} types`, extra: bad };
      },
      () => A.generate(),
      () => A.saveReopen(),
    ]])),
  "imported STLs: every type before and after Apply, picks, generate": () =>
    STLS.flatMap(([name]) => [
      () => A.importStl(r0, name, name === "knob.stl" ? "rotary" : "vise"),
      async () => {
        const types = await js("[...document.querySelectorAll('#treeAddType option')].map((o) => o.value)");
        const bad = [];
        for (const ty of types) {
          await A.addOp(r0, ty);
          // before Apply: to the next type and back
          // (an Add list entry may be a type's preset, "rough3d:indexed": its type in the form)
          const other = types[(types.indexOf(ty) + 1) % types.length];
          await A.changeType(r0, other);
          await A.changeType(r0, ty);
          const inv = await js(`await ${INVARIANTS}`);
          if (inv.length) bad.push(`${name} ${ty}<->${other}: ${inv.join("; ")}`);
          if (process.env.MARCAM_STRESS_TRACE) console.log(`      ${new Date().toTimeString().slice(0, 8)} ${name} ${ty}<->${other}`);
          const msg = await A.apply();
          if (/refused/.test(msg)) bad.push(`${name}: ${ty} refused after a round trip of types: ${msg}`);
        }
        return { log: `${name}: ${types.length} types round-tripped`, extra: bad };
      },
      async () => {
        // the first operation selected (a click on a selected one would unselect it)
        const id = await js("document.querySelector('#tree .tree-op')?.dataset.op || ''");
        if (!id) return null;
        if ((await js("window.__marcam.state.tree.selected")) !== id) await A.select({ pick: () => id });
        return `select ${id}`;
      },
      () => A.pick(rng(11)),
      () => A.generate(),
    ]),
};

// ------------------------------------------------------------------ run
let failed = false;
try {
  await openApp();
  if (SHARD) planShards([...(ONLY !== "monkey" ? Object.keys(SCENARIOS).filter((n) => n.includes(MATCH)).map((n) => `scenario: ${n}`) : []), ...(ONLY !== "scenarios" ? seeds.map((s) => `monkey seed ${s}`) : [])]);
  if (ONLY !== "monkey") {
    for (const [name, steps] of Object.entries(SCENARIOS).filter(([n]) => n.includes(MATCH))) {
      if (!mine(`scenario: ${name}`)) continue;
      try {
        const h = hang;
        hang = null;
        const made = h ? [async () => ((doing = "a hang made"), await h(), "a hang made")] : [];
        const log = await run(name, [...made, ...steps()], true);
        report(`scenario: ${name}`, true, `${log.length} steps`);
      } catch (e) {
        failed = true;
        report(`scenario: ${name}`, false, e.message);
        console.log(`  steps: ${(e.log || []).join(" | ")}`);
        await shot(`stress_fail_${name.replace(/\W+/g, "_").slice(0, 40)}`);
        await freshIfLost();
      }
    }
  }
  if (ONLY !== "scenarios") {
    const table = WEIGHTS.flatMap(([n, w]) => Array(w).fill(n));
    for (const seed of seeds) {
      if (!mine(`monkey seed ${seed}`)) continue;
      const r = rng(seed);
      const steps = [() => A.loadExample(r)];
      for (let k = 0; k < STEPS; k++) steps.push(() => act(r.pick(table), r));
      // the history: undo all gives the project as opened, redo all the final one
      steps.push(() => A.historyRoundTrip());
      try {
        const log = await run(`monkey seed ${seed}`, steps);
        report(`monkey seed ${seed}`, true, `${log.length} actions`);
      } catch (e) {
        failed = true;
        report(`monkey seed ${seed}`, false, e.message);
        console.log(`  replay: node web/tests/stress.mjs --only monkey --seeds ${seed} --steps ${STEPS}`);
        console.log(`  actions: ${(e.log || []).map((x, i) => `${i + 1}. ${x}`).join("\n           ")}`);
        await shot(`stress_fail_seed_${seed}`);
        // a fresh page for the next seed
        if (!(await freshIfLost())) await openApp();
      }
    }
  }
} catch (e) {
  failed = true;
  console.log(`FAIL  ${e.message}`);
} finally {
  // (closed in order: the browser asked, our socket closed, then whatever is left killed)
  closing = true;
  try { await Promise.race([send("Browser.close"), sleep(2000)]); } catch {}
  try { ws.onmessage = null; ws.close(); } catch {}
  await sleep(300);
  cleanup();
  await sleep(300);
  try { rmSync(profile, { recursive: true, force: true }); } catch {}
}
const bad = results.filter((x) => !x.ok).length;
console.log(`\n${results.length - bad}/${results.length} passed`);
process.exit(failed || bad ? 1 : 0);
