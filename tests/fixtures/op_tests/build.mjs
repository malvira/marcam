// Builds the op test parts' .marcam projects in the web app, as a person does: a new project, the
// part's STL imported, the setup's type and stock chosen, each operation added from the list with a
// tool from the library and its feature clicked on the part in the 3D view (no coordinates typed;
// a few fields typed in the operation's form, as a person types them), then saved.
//
//   node tests/fixtures/op_tests/build.mjs --url http://127.0.0.1:8060/web/ --out <dir> [part ...]
//
// Writes <out>/<part>.marcam, screenshots <out>/shots/<part>_*.png and <out>/<part>.log.json (each
// step: what was picked, the form, each program's summary). Run under the PC test lock.
import { spawn } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync, copyFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { findBrowser, freePort, httpGet, newOpsRun, sleep, waitFor } from "../../../web/tests/harness.mjs";
import { glFlags, gpuGuard, onGpu } from "../../../web/tests/gpu_guard.mjs";
import { RECIPES } from "./recipes.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const arg = (k, d) => { const i = process.argv.indexOf(k); return i > 0 ? process.argv[i + 1] : d; };
const url0 = arg("--url", "http://127.0.0.1:8060/web/");
const out = arg("--out", join(tmpdir(), "op-tests-out"));
const only = process.argv.slice(2).filter((a, i, all) => !a.startsWith("--") && !all[i - 1]?.startsWith("--"));
mkdirSync(join(out, "shots"), { recursive: true });

// ---- the browser (headless Chrome over CDP; software GL unless MARCAM_E2E_GPU)
const children = [];
process.on("exit", () => children.forEach((c) => { try { c.kill(); } catch {} }));
for (const sig of ["SIGTERM", "SIGINT"]) process.on(sig, () => process.exit(143));
const profile = mkdtempSync(join(tmpdir(), "marcam-optests-"));
const dport = await freePort();
await gpuGuard();
children.push(onGpu(spawn(findBrowser(), ["--headless=new", "--disable-blink-features=FileSystemAccessLocal", `--remote-debugging-port=${dport}`, `--user-data-dir=${profile}`, "--no-first-run", "--no-default-browser-check", "--disable-background-timer-throttling", "--disable-renderer-backgrounding", "--disable-backgrounding-occluded-windows", ...glFlags(), "about:blank"], { stdio: "ignore" })));
const version = await waitFor(async () => { try { return (await httpGet(`http://127.0.0.1:${dport}/json/version`)).json(); } catch { return null; } }, "the browser", 20000);
const ws = new WebSocket(version.webSocketDebuggerUrl);
await new Promise((r) => ws.addEventListener("open", r, { once: true }));
let n = 0;
const waiters = new Map();
const events = [];
ws.addEventListener("message", (ev) => {
  const msg = JSON.parse(ev.data);
  if (msg.id && waiters.has(msg.id)) {
    const w = waiters.get(msg.id);
    waiters.delete(msg.id);
    msg.error ? w.reject(new Error(msg.error.message)) : w.resolve(msg.result);
  } else if (msg.method) {
    events.push(msg);
    if (msg.method === "Page.javascriptDialogOpening") ws.send(JSON.stringify({ id: ++n, method: "Page.handleJavaScriptDialog", params: { accept: true, promptText: msg.params.defaultPrompt ?? "" }, ...(msg.sessionId ? { sessionId: msg.sessionId } : {}) }));
  }
});
const B = (method, params = {}, sessionId) => new Promise((resolve, reject) => {
  const id = ++n;
  waiters.set(id, { resolve, reject });
  ws.send(JSON.stringify({ id, method, params, ...(sessionId ? { sessionId } : {}) }));
});
const { targetId } = await B("Target.createTarget", { url: "about:blank" });
const { sessionId } = await B("Target.attachToTarget", { targetId, flatten: true });
const S = (m, p) => B(m, p, sessionId);
await S("Page.enable");
await S("Runtime.enable");
await S("DOM.enable");
await S("Emulation.setDeviceMetricsOverride", { width: 1600, height: 1000, deviceScaleFactor: 1, mobile: false });
const read = async (expr) => {
  const r = await S("Runtime.evaluate", { expression: expr, awaitPromise: true, returnByValue: true });
  if (r.exceptionDetails) throw new Error(`${r.exceptionDetails.exception?.description || r.exceptionDetails.text} in: ${expr.slice(0, 200)}`);
  return r.result.value;
};
const url = newOpsRun(url0);

// ---- what a person does
const VISIBLE = `(e) => { if (!e) return false; const r = e.getBoundingClientRect(); if (r.width < 2 || r.height < 2) return false; const s = getComputedStyle(e); if (s.visibility === 'hidden' || s.display === 'none' || +s.opacity === 0) return false; const c = document.elementFromPoint(Math.min(innerWidth - 1, Math.max(0, r.left + r.width / 2)), Math.min(innerHeight - 1, Math.max(0, r.top + r.height / 2))); return !!c && (c === e || e.contains(c) || c.contains(e)); }`;
const where = (css, text) => read(`(() => { const vis = ${VISIBLE}; const re = ${text ? `new RegExp(${JSON.stringify(text)}, 'i')` : "null"}; for (const e of document.querySelectorAll(${JSON.stringify(css)})) { if (re && !re.test(e.textContent.trim() || e.value || e.title || '')) continue; if (e.getBoundingClientRect().width < 2) continue; e.scrollIntoView({ block: 'nearest' }); if (!vis(e)) continue; const r = e.getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2]; } return null; })()`);
const clickAt = async (p) => {
  await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: p[0], y: p[1] });
  await S("Input.dispatchMouseEvent", { type: "mousePressed", x: p[0], y: p[1], button: "left", clickCount: 1 });
  await S("Input.dispatchMouseEvent", { type: "mouseReleased", x: p[0], y: p[1], button: "left", clickCount: 1 });
};
const click = async (css, text) => {
  const p = await where(css, text);
  if (!p) throw new Error(`nothing visible to click: ${css} ${text ?? ""}`);
  await clickAt(p);
  return p;
};
const key = async (k, mods = 0, code = 0) => {
  await S("Input.dispatchKeyEvent", { type: "keyDown", key: k, modifiers: mods, windowsVirtualKeyCode: code || (k.length === 1 ? k.toUpperCase().charCodeAt(0) : 0) });
  await S("Input.dispatchKeyEvent", { type: "keyUp", key: k, modifiers: mods });
};
const typeText = async (text) => {
  for (const ch of text) {
    await S("Input.dispatchKeyEvent", { type: "keyDown", key: ch, text: ch, windowsVirtualKeyCode: ch === "." ? 190 : ch === "-" ? 189 : ch.toUpperCase().charCodeAt(0) });
    await S("Input.dispatchKeyEvent", { type: "keyUp", key: ch });
  }
};
const tab = async () => {
  await S("Input.dispatchKeyEvent", { type: "keyDown", key: "Tab", code: "Tab", windowsVirtualKeyCode: 9 });
  await S("Input.dispatchKeyEvent", { type: "keyUp", key: "Tab", code: "Tab", windowsVirtualKeyCode: 9 });
};
/** Field `css` clicked, its text replaced by `text`, Tab out. */
const typeInto = async (css, text) => {
  await click(css);
  await key("a", 2);
  // (nothing to type: what is there deleted, as a person clears a field; typing nothing left
  // the selected text in place, so a field "cleared" kept its value: op test bugs 13 and 7's
  // empty top were that)
  if (String(text) === "") await key("Delete", 0, 46);
  await typeText(String(text));
  await tab();
};
const choose = (id, pred) => read(`(() => { const s = document.getElementById('${id}') || document.querySelector('${id}'); const o = [...s.options].find(${pred}); if (!o) return null; s.value = o.value; s.dispatchEvent(new Event('change', { bubbles: true })); return o.textContent.trim(); })()`);
const settled = async (ms = 1500) => {
  for (let i = 0; i < 6; i++) {
    await waitFor(() => read("document.body.dataset.state !== 'busy'"), "the app at rest", 600000).catch(() => {});
    await sleep(ms);
    if (await read("document.body.dataset.state !== 'busy'")) return;
  }
};
const planned = async (ms = 900000) => {
  await settled();
  await waitFor(() => read("document.body.dataset.state !== 'busy' && [...document.querySelectorAll('#tree .tree-op:not(.off) .op-state')].every((e) => ['planned', 'error'].includes(e.dataset.state) || e.dataset.state == null)"), "planned", ms).catch(() => {});
  await settled();
};
const still = () => waitFor(async () => { const a = await read("window.__marcam.state.three.camera.position.toArray().map((x) => x.toFixed(3)).join()"); await sleep(250); return a === (await read("window.__marcam.state.three.camera.position.toArray().map((x) => x.toFixed(3)).join()")); }, "the view still", 20000).catch(() => {});
let step = 0, part = "";
const shot = async (name) => {
  const { data } = await S("Page.captureScreenshot", { format: "png" });
  const f = join(out, "shots", `${part}_${String(++step).padStart(2, "0")}_${name}.png`);
  writeFileSync(f, Buffer.from(data, "base64"));
  return f;
};
const job = () => read("JSON.parse(document.getElementById('job').value)");
/** Where on the screen a click picks the pickable `pred` (on t.pick.list) finds, or null. */
const faceAt = (pred) => `(() => { const t = window.__marcam.state.tree, v = window.__marcam.state.three; const target = t.pick?.list.find(${pred}); if (!target) return null; const want = new Set(target.faces); const tri = t.regions.tri; const el = v.renderer.domElement, rc = el.getBoundingClientRect(); const ray = new v.THREE.Raycaster(); for (let k = 0; k < t.regions.of.length; k++) { if (!want.has(t.regions.list[t.regions.of[k]].id)) continue; for (const w of [[1/3, 1/3, 1/3], [0.8, 0.1, 0.1], [0.1, 0.8, 0.1], [0.1, 0.1, 0.8]]) { const c = new v.THREE.Vector3(...[0, 1, 2].map((d) => w[0] * tri[9*k+d] + w[1] * tri[9*k+3+d] + w[2] * tri[9*k+6+d])); const p = c.clone().project(v.camera); if (Math.abs(p.x) > 0.9 || Math.abs(p.y) > 0.9) continue; const sx = ((p.x + 1) / 2) * rc.width, sy = ((1 - p.y) / 2) * rc.height; const on = (dx, dy) => { ray.setFromCamera(new v.THREE.Vector2(((sx + dx) / rc.width) * 2 - 1, -((sy + dy) / rc.height) * 2 + 1), v.camera); const h = ray.intersectObject(t.pickMesh)[0]; return h && want.has(t.regions.list[t.regions.of[h.faceIndex]].id) ? h : null; }; const hit = on(0, 0); if (!hit || hit.point.distanceTo(c) > 0.05) continue; if (![[3, 0], [-3, 0], [0, 3], [0, -3]].every(([dx, dy]) => on(dx, dy))) continue; return [Math.round(rc.left + sx), Math.round(rc.top + sy)]; } } return null; })()`;
// (an edge, Trace's: a point beside it on one of its faces, where a click picks that edge, the
// nearest to it there)
const edgeAt = (pred) => `(() => { const t = window.__marcam.state.tree, v = window.__marcam.state.three; const target = t.pick?.list.find(${pred}); if (!target?.data?.path3) return null; const want = new Set(target.faces); const el = v.renderer.domElement, rc = el.getBoundingClientRect(); const ray = new v.THREE.Raycaster(); const l = target.data.path3; for (let k = 0; k + 1 < l.length; k++) { const m = [0, 1, 2].map((d) => (l[k][d] + l[k + 1][d]) / 2); for (const o of [[0.4, 0, 0], [-0.4, 0, 0], [0, 0.4, 0], [0, -0.4, 0], [0, 0, 0.4], [0, 0, -0.4]]) { const c = t.pickMesh.localToWorld(new v.THREE.Vector3(m[0] + o[0], m[1] + o[1], m[2] + o[2])); const p = c.clone().project(v.camera); if (Math.abs(p.x) > 0.9 || Math.abs(p.y) > 0.9) continue; ray.setFromCamera(new v.THREE.Vector2(p.x, p.y), v.camera); const h = ray.intersectObject(t.pickMesh)[0]; if (!h) continue; if (!want.has(t.regions.list[t.regions.of[h.faceIndex]].id)) continue; const q = t.pickMesh.worldToLocal(h.point.clone()); if (Math.hypot(q.x - m[0], q.y - m[1], q.z - m[2]) > 0.8) continue; return [Math.round(rc.left + ((p.x + 1) / 2) * rc.width), Math.round(rc.top + ((1 - p.y) / 2) * rc.height)]; } } return null; })()`;
const aimAt = (pred) => `(${edgeAt(pred)}) || (${faceAt(pred)})`;
const pickList = () => read("(window.__marcam.state.tree.pick?.list || []).map((x) => ({ id: x.id, kind: x.kind, label: x.label }))");
const pickedNow = () => read("(() => { const t = window.__marcam.state.tree; return [...(t.pick?.sel || [])].map((id) => t.pick.list.find((x) => x.id === id)?.label).join(' | '); })()");
const VIEWS = ["iso", "top", "front", "back", "left", "right", "bottom"];
// (the app's setView knows iso, front and back only: the others were the iso view again, so a face
// seen only from under the part, the A180 flat of op_sculpt, was "seen from no view") the camera
// put where a person orbits it to, round the part's middle
const turnTo = (v) => `(() => { const t = window.__marcam.state.three; if (!t?.bounds) return false; const { xmin, xmax, R } = t.bounds; const cx = (xmin + xmax) / 2, d = Math.max(xmax - xmin, 2 * R) * 1.6; const at = { top: [cx, -0.01 * d, d], bottom: [cx, -0.01 * d, -d], left: [cx, -d, 0.3 * R], right: [cx, d, 0.3 * R] }[${JSON.stringify(v)}]; if (!at) return window.__marcam.setView(${JSON.stringify(v)}, {}); t.camera.position.set(...at); t.controls.target.set(cx, 0, 0); t.controls.update(); t.renderer.render(t.scene, t.camera); return true; })()`;

const log = [];
const note = (x) => { log.push(x); console.log(typeof x === "string" ? x : JSON.stringify(x)); };

const app = {
  read, click, clickAt, typeInto, choose, settled, planned, shot, job, still, sleep, where, S, note,
  /** A new project with `stl` imported, as the setup's part. */
  async newProject(stl) {
    await S("Page.navigate", { url });
    await waitFor(() => read("!!document.getElementById('status') && !/Loading engine/i.test(document.getElementById('status').textContent) && document.body.dataset.state !== 'busy'"), "the app", 120000);
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    await click("#menuFile > summary");
    await sleep(200);
    await click("#projectNew");
    await settled();
    const doc = await S("DOM.getDocument");
    const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#importStlFile" });
    await S("DOM.setFileInputFiles", { files: [stl], nodeId });
    await settled(2500);
  },
  /** The active setup's type (its card in its details). */
  async setupKind(kind) {
    await click("#tree .tree-setup.active [data-act=setup]");
    await settled();
    if (await where(`#treeDetails [data-setkind=${kind}]`)) {
      await click(`#treeDetails [data-setkind=${kind}]`);
      await settled();
    } else note(`no ${kind} card`);
  },
  /** The stock pane: `type` (block, round, ...), fields typed by their ids, Fit to part with `margin`. */
  async stock({ type, fit, margin, fields = {} } = {}) {
    await click("#tree .tree-setup.active [data-act=stock]");
    await settled();
    if (type) { await choose("stType", `(o) => o.value === ${JSON.stringify(type)}`); await settled(); }
    if (margin != null) await typeInto("#stMargin", margin);
    if (fit) { await click("#stFit"); await settled(); }
    for (const [id, v] of Object.entries(fields)) { await typeInto(`#${id}`, v); await settled(); }
  },
  /** A new setup of `kind` ('vise' | 'rotary') starting from the one before (its cut result). */
  async addSetup(kind) {
    await choose("treeAddKind", `(o) => o.value === ${JSON.stringify(kind)}`);
    await click("#treeAddSetup");
    await settled();
  },
  /** An operation of type `title` (the list's text) added; `tool`: a regex on the library's rows
   *  or on the form's tool list. */
  async addOp(title, tool) {
    const got = await choose("treeAddType", `(o) => o.textContent.trim() === ${JSON.stringify(title)}`);
    if (!got) throw new Error(`no operation "${title}" in the list: ${await read("[...document.getElementById('treeAddType').options].map((o) => o.textContent.trim()).join(' | ')")}`);
    await click("#treeAdd");
    const lib = tool ? await waitFor(() => where("dialog[open] .tp-row", tool), "the library", 5000).catch(() => null) : null;
    if (lib) await click("dialog[open] .tp-row", tool);
    await waitFor(() => read("!!document.getElementById('opForm')"), `the ${title} form`, 60000);
    await settled();
    if (tool) await app.useTool(tool);
  },
  /** The selected operation's tool: from its list, or added from the library. */
  async useTool(name) {
    const re = new RegExp(name, "i");
    const cur = await read("document.querySelector('#opForm [name=tool]')?.selectedOptions[0]?.textContent || ''");
    if (re.test(cur)) return;
    const opt = await read(`(() => { const s = document.querySelector('#opForm [name=tool]'); const o = [...s.options].find((o) => new RegExp(${JSON.stringify(name)}, 'i').test(o.textContent)); if (!o) return null; s.value = o.value; s.dispatchEvent(new Event('change', { bubbles: true })); return o.textContent; })()`);
    if (!opt) {
      await read("(() => { const s = document.querySelector('#opForm [name=tool]'); s.value = '__add'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
      await waitFor(() => where("dialog[open] .tp-row", name), "the library", 15000).catch(() => null);
      await click("dialog[open] .tp-row", name);
    }
    await settled();
    const now = await read("document.querySelector('#opForm [name=tool]')?.selectedOptions[0]?.textContent || ''");
    if (!re.test(now)) note(`tool not taken: wanted ${name}, form has ${now}`);
  },
  /** The pickable `pred` (a JS predicate over the pick list's entries, as a string) clicked on the
   *  part, the view turned through the standard views until it is seen. Returns its label. */
  async pick(pred, what = pred) {
    await waitFor(() => read("!!window.__marcam.state.tree.pickMesh && !!window.__marcam.state.tree.pick?.list?.length"), `${what}: picking`, 180000).catch(() => {});
    await settled();
    await still();
    const exists = await read(`!!(window.__marcam.state.tree.pick?.list || []).find(${pred})`);
    if (!exists) {
      note({ pick: what, error: "not in the pick list", list: (await pickList()).map((x) => `${x.kind}: ${x.label}`) });
      return null;
    }
    const before = await pickedNow();
    let at = await read(aimAt(pred));
    for (const v of VIEWS) {
      if (at) break;
      await read(turnTo(v));
      await sleep(400);
      await still();
      at = await read(aimAt(pred));
    }
    if (!at) { note({ pick: what, error: "not seen from any view" }); return null; }
    await clickAt(at);
    await sleep(1200);
    let now = await pickedNow();
    // (a slow pick shows late: a second click before it does would take it off again)
    for (let i = 0; i < 8 && now === before; i++) {
      await sleep(1000);
      now = await pickedNow();
    }
    if (now === before) {
      await settled();
      await still();
      at = await read(aimAt(pred));
      if (at) { await clickAt(at); await sleep(1200); }
      now = await pickedNow();
    }
    await settled();
    note({ pick: what, picked: now });
    return now;
  },
  /** Fields of the selected operation typed (its form's names), each Tab'd out, as a person does. */
  async fields(values) {
    for (const [name, v] of Object.entries(values)) {
      const kind = await read(`(() => { const e = document.getElementById('opForm')?.elements[${JSON.stringify(name)}]; if (!e) return null; if (e.type === 'checkbox') return 'checkbox'; if (e.tagName === 'SELECT') return 'select'; return 'text'; })()`);
      if (!kind) {
        // (under More)
        await read("(() => { for (const d of document.querySelectorAll('#treeDetails details.op-more')) d.open = true; return true; })()");
      }
      const k2 = kind || (await read(`(() => { const e = document.getElementById('opForm')?.elements[${JSON.stringify(name)}]; if (!e) return null; return e.type === 'checkbox' ? 'checkbox' : e.tagName === 'SELECT' ? 'select' : 'text'; })()`));
      if (!k2) { note({ field: name, error: "no such field" }); continue; }
      const css = `#opForm [name="${name}"]`;
      if (k2 === "checkbox") {
        const on = await read(`document.querySelector(${JSON.stringify(css)}).checked`);
        if (on !== !!v) await click(css);
      } else if (k2 === "select") {
        await choose(css, `(o) => o.value === ${JSON.stringify(String(v))} || o.textContent.trim() === ${JSON.stringify(String(v))}`);
      } else {
        // (folded away under More: opened first, as a person opens it)
        if (!(await where(css))) await read("(() => { for (const d of document.querySelectorAll('#treeDetails details')) d.open = true; return true; })()");
        if (await where(css)) await typeInto(css, v);
        else {
          note({ field: name, note: "not shown on the page; its value set in its field directly" });
          await read(`(() => { const e = document.querySelector(${JSON.stringify(css)}); e.value = ${JSON.stringify(String(v))}; e.dispatchEvent(new Event('input', { bubbles: true })); e.dispatchEvent(new Event('change', { bubbles: true })); return true; })()`);
        }
      }
      await settled();
    }
  },
  /** The selected operation's form, name: value. */
  form: () => read("(() => { const f = document.getElementById('opForm'); if (!f) return null; const o = {}; for (const e of f.elements) if (e.name) o[e.name] = e.type === 'checkbox' ? e.checked : e.value; return o; })()"),
  /** Each program tab's summary lines. */
  async summary() {
    const lines = {};
    for (const t of await read("[...document.querySelectorAll('#tabs button')].map((b) => b.textContent.trim())")) {
      await click("#tabs button", `^${t.replace(/[^A-Za-z0-9]/g, ".")}$`).catch(() => {});
      await sleep(600);
      lines[t] = await read("document.getElementById('summary').innerText.split(String.fromCharCode(10)).filter((l) => l.trim())");
    }
    return lines;
  },
  /** The operations of the active setup with their state badge and any amber/red reason. */
  ops: () => read("[...document.querySelectorAll('#tree .tree-setup.active .tree-op')].map((e) => ({ label: e.querySelector('.tree-label')?.textContent.trim(), state: e.querySelector('.op-state')?.dataset.state, why: e.title || '' }))"),
  error: () => read(`(() => { const vis = ${VISIBLE}; const e = document.getElementById('error'); return vis(e) ? e.textContent.trim() : ''; })()`),
  async save(name) {
    const dl = mkdtempSync(join(tmpdir(), "marcam-optests-dl-"));
    await B("Browser.setDownloadBehavior", { behavior: "allow", downloadPath: dl });
    await click("#menuFile > summary");
    await sleep(200);
    await click("#projectSave");
    const f = await waitFor(() => readdirSync(dl).find((x) => /\.marcam$/.test(x)), "the .marcam file", 60000).catch(() => null);
    await sleep(800);
    await B("Browser.setDownloadBehavior", { behavior: "default" });
    if (f) copyFileSync(join(dl, f), join(out, name));
    note({ saved: f ? join(out, name) : null });
    return !!f;
  },
  /** The simulated stock turned on (the stock button above the view) and played to the end. */
  async simulate() {
    // (the stock button in the view's corner; its state kept in #simStock)
    if (!(await read("document.getElementById('simStock').checked"))) await click("#view3d button", "^Simulated stock");
    await settled(3000);
    await waitFor(() => read("!(window.__marcam.state.sim?.busy)"), "the simulation", 600000).catch(() => {});
    await settled(3000);
  },
  view: async (v) => { await read(`window.__marcam.setView(${JSON.stringify(v)}, {})`); await sleep(500); await still(); },
};

for (const [name, recipe] of Object.entries(RECIPES)) {
  if (only.length && !only.includes(name)) continue;
  part = name; step = 0; log.length = 0;
  const t0 = Date.now();
  try {
    await recipe(app, { here, out });
  } catch (e) {
    note({ error: e.message, stack: e.stack?.split("\n").slice(0, 4).join(" | ") });
    await shot("error").catch(() => {});
    note({ ops: await app.ops().catch(() => null), job: await job().catch(() => null) });
  }
  note({ part: name, seconds: Math.round((Date.now() - t0) / 1000) });
  writeFileSync(join(out, `${name}.log.json`), JSON.stringify(log, null, 1));
}
try { await Promise.race([B("Browser.close"), sleep(2000)]); } catch {}
process.exit(0);
