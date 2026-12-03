// OpenSCAD parts as a person sees them (the user-eye way: real clicks and typing, what is on
// the screen): a .scad imported, its variables as fields, one typed and the part on the screen
// made again with nothing pressed, the field keeping its focus and the camera where it was; a
// broken value said and the part kept; Undo; saved, opened again, the values and variables back.
//
//   node web/tests/scad_eye.mjs [--url http://127.0.0.1:8000/web/]
//
// Needs web/pkg/openscad (scripts/get-openscad.sh); says so and skips without it.
import { existsSync, mkdtempSync, readdirSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { root, sleep, startApp, waitFor } from "./harness.mjs";
import { softwareGl } from "./gpu_guard.mjs";

softwareGl();

const at = process.argv.indexOf("--url");
const url = at > 0 ? process.argv[at + 1] : null;
if (!url && !existsSync(join(root, "web", "pkg", "openscad", "openscad.wasm"))) {
  console.log("SKIP  OpenSCAD parts: web/pkg/openscad is not here (scripts/get-openscad.sh)");
  process.exit(0);
}
const SCAD = join(root, "tests", "fixtures", "ballnose_dome_grid.scad");
const app = await startApp({ url });
const { S, js } = app;
const fails = [];
const check = (name, ok, detail = "") => {
  console.log(`${ok ? "PASS" : "FAIL"}  ${name}${detail ? `  (${detail})` : ""}`);
  if (!ok) fails.push(name);
};
const mouse = (type, x, y, extra = {}) => S("Input.dispatchMouseEvent", { type, x, y, button: "left", clickCount: 1, ...extra });
const where = (css) => js(`(() => { const e = document.querySelector(${JSON.stringify(css)}); if (!e) return null; e.scrollIntoView({ block: 'nearest' }); const r = e.getBoundingClientRect(); const x = r.left + r.width / 2, y = r.top + r.height / 2; const o = document.elementFromPoint(x, y); return r.width > 1 && o && (e === o || e.contains(o) || o.contains(e)) ? [x, y] : null; })()`);
const click = async (css) => {
  const p = await waitFor(() => where(css), css, 20000);
  await mouse("mousePressed", ...p);
  await mouse("mouseReleased", ...p);
};
const key = async (k, code, vk, modifiers = 0) => {
  await S("Input.dispatchKeyEvent", { type: "keyDown", key: k, code, windowsVirtualKeyCode: vk, modifiers });
  await S("Input.dispatchKeyEvent", { type: "keyUp", key: k, code, windowsVirtualKeyCode: vk, modifiers });
};
const typeIn = async (css, text) => {
  await click(css);
  await key("a", "KeyA", 65, 2);
  for (const ch of text) await S("Input.insertText", { text: ch });
};
const setFile = async (css, file) => {
  const doc = await S("DOM.getDocument");
  const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: css });
  await S("DOM.setFileInputFiles", { files: [file], nodeId });
};
const error = () => js("document.getElementById('error').classList.contains('hidden') ? '' : document.getElementById('error').textContent");
const size = () => js("document.getElementById('meshInfo').textContent");
const status = () => js("document.getElementById('scadStatus')?.textContent.trim() ?? null");
const rendered = () => waitFor(async () => (await status()) !== "Rendering..." && (await js("document.body.dataset.state !== 'busy' && window.__marcam.planIdle()")), "rendered and planned", 240000);
const drawn = () => js("(() => { const v = window.__marcam.state.three; const b = new v.THREE.Box3(); for (const o of v.groups.part.children) { o.geometry?.computeBoundingBox(); if (o.geometry?.boundingBox) b.union(o.geometry.boundingBox); } return [0, 1, 2].map((k) => +(b.max.getComponent(k) - b.min.getComponent(k)).toFixed(2)); })()");
const camera = () => js("JSON.stringify(window.__marcam.state.three.camera.matrixWorld.elements.map((v) => +v.toFixed(4)))");
// the field of variable `name`
const field = (name) => js(`(() => { for (const l of document.querySelectorAll('#scadFields label')) if (l.firstChild.textContent.trim() === ${JSON.stringify(name)}) return '#' + l.querySelector('[data-scad]').id; return null; })()`);
const same = (a, b, eps = 0.02) => a.every((v, k) => Math.abs(v - b[k]) < eps);

try {
  await js("(window.confirm = () => true, 1)");
  await click("#menuFile > summary");
  await sleep(200);
  await click("#projectNew");
  await app.settle(800);
  await setFile("#importStlFile", SCAD);
  await waitFor(() => js("/dome/.test(document.querySelector('#tree .tree-setup.active [data-act=part]')?.textContent || '')"), "the .scad as the part", 120000);
  await app.settle();
  check("a .scad imported: its part in the tree, no error", !(await error()), await error());
  await click("#tree .tree-setup.active [data-act=setup]");
  await app.settle();
  if (await where("#treeDetails [data-setkind=vise]")) {
    await click("#treeDetails [data-setkind=vise]");
    await app.settle(1200);
  }
  await click("#tree .tree-setup.active [data-act=part]");
  await app.settle();
  const names = await js("[...document.querySelectorAll('#scadFields label')].map((l) => l.firstChild.textContent.trim())");
  check("every Customizer variable is a field of the Part", names.join() === "dome_d,count_x,count_y,spacing,depth_offset,margin,wall,floor_t,pocket_r,$fn", names.join());
  const d0 = await drawn();
  check("the part on the screen is the .scad's (78 x 64 x 11)", same(d0, [78, 64, 11]), d0.join(" x "));
  await app.shot("scad_fields");
  // the project drawn, the camera turned by hand, then a variable typed
  const box = await js("(() => { const r = window.__marcam.state.three.renderer.domElement.getBoundingClientRect(); return [r.left + r.width * 0.12, r.top + r.height * 0.85]; })()");
  await mouse("mousePressed", ...box, { buttons: 1 });
  for (let k = 1; k <= 6; k++) await mouse("mouseMoved", box[0] + 12 * k, box[1] + 5 * k, { buttons: 1 });
  await mouse("mouseReleased", box[0] + 72, box[1] + 30);
  await sleep(1500);
  const cam = await camera();
  const cx = await field("count_x");
  // the part is never off the screen, and its fields are never drawn empty, while it renders
  await js("(() => { window.__gaps = 0; const t = () => { const g = window.__marcam.state.three.groups.part; if (!g.children.length) window.__gaps++; window.__raf = requestAnimationFrame(t); }; t(); return 1; })()");
  await typeIn(cx, "6");
  await waitFor(async () => (await status()) === "Rendering...", "the render said", 5000).then(() => check("the render is said while it runs", true), () => check("the render is said while it runs", false));
  await waitFor(async () => same(await drawn(), [106, 64, 11]), "the part with 6 domes along X", 120000).catch(() => {});
  const d1 = await drawn();
  check("count_x typed: the part on the screen made again, nothing pressed (106 x 64 x 11)", same(d1, [106, 64, 11]), d1.join(" x "));
  await rendered();
  const gaps = await js("(cancelAnimationFrame(window.__raf), window.__gaps)");
  check("no flicker: the old part stayed until the new one", gaps === 0, `${gaps} frames without it`);
  check("the field keeps its focus and what was typed", await js(`document.activeElement?.id === ${JSON.stringify(cx.slice(1))} && document.activeElement.value === '6'`));
  check("the camera did not move", (await camera()) === cam);
  check("no error, and OpenSCAD's line is quiet", !(await error()) && (await status()) === "", `${await error()} ${await status()}`);
  await app.shot("scad_six");
  // (typed fast, twice: the last one wins)
  const fl = await field("floor_t");
  await typeIn(fl, "9");
  await sleep(450);
  await typeIn(fl, "12");
  await rendered();
  await waitFor(async () => same(await drawn(), [106, 64, 18]), "the last value", 60000).catch(() => {});
  check("typed again while it renders: the last value wins (18 high)", same(await drawn(), [106, 64, 18]), (await drawn()).join(" x "));
  // a value that makes nothing: said, the part kept, the field as typed
  const wall = await field("wall");
  await typeIn(wall, "abc");
  await sleep(900);
  check("a half typed value: marked, nothing run, the part as it was", (await js(`document.querySelector('${wall}').classList.contains('bad')`)) && same(await drawn(), [106, 64, 18]));
  const dome = await field("dome_d");
  await typeIn(wall, "8");
  await typeIn(dome, "-100");
  await waitFor(async () => /part is as it was/.test((await status()) || ""), "the failure said", 60000).catch(() => {});
  check("a value OpenSCAD cannot make: said by the fields, the part kept", /part is as it was/.test((await status()) || "") && same(await drawn(), [106, 64, 18]), `${await status()} ${(await drawn()).join(" x ")}`);
  await typeIn(dome, "10");
  await waitFor(async () => (await status()) === "", "the line quiet", 60000).catch(() => {});
  await rendered();
  check("put right: the line quiet again", (await status()) === "" && same(await drawn(), [106, 64, 18]), `${await status()}`);
  // Undo, twice (count_x's and floor_t's edits)
  await js("(document.activeElement?.blur?.(), 1)");
  await key("z", "KeyZ", 90, 2);
  await app.settle(600);
  await waitFor(async () => same(await drawn(), [106, 64, 11]) || same(await drawn(), [106, 64, 15]), "undone", 30000).catch(() => {});
  check("Ctrl+Z: the part and its field back", [11, 15].includes((await drawn())[2]) && (await js(`document.querySelector('${fl}').value`)) !== "12", `${(await drawn()).join(" x ")}, floor_t ${await js(`document.querySelector('${fl}').value`)}`);
  // saved and opened again
  const dir = mkdtempSync(join(tmpdir(), "marcam-scad-"));
  await S("Page.setDownloadBehavior", { behavior: "allow", downloadPath: dir });
  await js("(window.prompt = () => 'domes.marcam', 1)");
  await js("window.__marcam.project.save(true)");
  await waitFor(() => readdirSync(dir).includes("domes.marcam"), "the project saved", 20000);
  const before = await drawn();
  await app.open();
  await js("(window.confirm = () => true, 1)");
  await setFile("#projectOpenFile", join(dir, "domes.marcam"));
  await waitFor(() => js("/dome/.test(document.querySelector('#tree .tree-setup.active [data-act=part]')?.textContent || '')"), "the project opened", 60000);
  await app.settle(800);
  await click("#tree .tree-setup.active [data-act=part]");
  await app.settle();
  const back = await field("count_x");
  check("saved and opened again: the variables are there, as set", !!back && (await js(`document.querySelector('${back}').value`)) === "6" && same(await drawn(), before), `${back}, ${(await drawn()).join(" x ")}`);
  // (full-16 and full-18, Windows: the 2 typed here went into count_x, the field above, 50 x 64 x
  // 11) the Part pane as the click was aimed and as it came: count_y's place, the OpenSCAD line's
  // and the size line's text and height, a render going on, what was under the press and focused
  // after it, and the two fields' values after the typing: said, for the run that fails
  const cy = await field("count_y");
  const pane = `(() => { const e = document.querySelector(${JSON.stringify(cy)}), st = document.getElementById('scadStatus'), sz = document.getElementById('ptSize'); const r = e?.getBoundingClientRect(); const h = (x) => x ? +x.getBoundingClientRect().height.toFixed(1) : null;
    return { rect: r ? [r.left, r.top, r.width, r.height].map((v) => +v.toFixed(1)) : null, status: st?.textContent.slice(0, 160) ?? null, statusH: h(st), size: sz?.textContent.slice(0, 80) ?? null, sizeH: h(sz), rendering: st?.textContent.trim() === 'Rendering...', state: document.body.dataset.state, idle: window.__marcam.planIdle() }; })()`;
  await js(`(() => { window.__atPress = null; document.addEventListener('mousedown', (ev) => { window.__atPress = { ...${pane}, under: ev.target.id || ev.target.tagName, x: ev.clientX, y: ev.clientY }; }, { capture: true, once: true }); return 1; })()`);
  const aim = await waitFor(() => where(cy), cy, 20000);
  const atAim = await js(`JSON.stringify(${pane})`).then(JSON.parse);
  await mouse("mousePressed", ...aim);
  await mouse("mouseReleased", ...aim);
  const focused = await js("document.activeElement?.id || document.activeElement?.tagName || null");
  await key("a", "KeyA", 65, 2);
  await S("Input.insertText", { text: "2" });
  await sleep(200);
  const after = await js(`JSON.stringify({ count_x: document.querySelector(${JSON.stringify(back)})?.value, count_y: document.querySelector(${JSON.stringify(cy)})?.value })`).then(JSON.parse);
  const atPress = await js("JSON.stringify(window.__atPress)").then(JSON.parse);
  console.log(`      (count_y typed after opening: ${JSON.stringify({ field: cy, aim, atAim, atPress, focused, after })})`);
  await waitFor(async () => same(await drawn(), [106, 50, before[2]]), "made again after opening", 60000).catch(() => {});
  check("and still live (count_y 2: 50 wide)", same(await drawn(), [106, 50, before[2]]), (await drawn()).join(" x "));
  const errs = app.pageErrors();
  check("no page errors", !errs.length, errs.slice(0, 3).join(" | "));
} catch (e) {
  check(`ran to its end: ${e.message}`, false, await error().catch(() => ""));
  await app.shot("scad_failure").catch(() => {});
}
await app.close();
console.log(fails.length ? `${fails.length} FAILED` : "OpenSCAD parts: all passed");
process.exit(fails.length ? 1 : 0);
