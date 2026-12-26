// OpenSCAD parts as a person sees them (the user-eye way: real clicks and typing, what is on
// the screen): a .scad imported, its variables as fields, one typed and the part on the screen
// made again with nothing pressed, the field keeping its focus and the camera where it was; a
// broken value said and the part kept; Undo; saved, opened again, the values and variables back.
// A .scad with Windows (CRLF) line ends: its Variables as the desktop OpenSCAD's Customizer lists
// them, the same as an LF copy's, in the light and the dark look (screenshots scad_crlf_*.png).
//
//   node web/tests/scad_eye.mjs [--url http://127.0.0.1:8000/web/]
//
// Needs web/pkg/openscad (scripts/get-openscad.sh); says so and skips without it.
import { existsSync, mkdtempSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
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
  // (the field is read 400 ms after the last key, tree.js paneLater: on a busy machine the mark
  // came 0.8 to 0.9 s after it, and a fixed 0.9 s wait could end before it was marked) once
  // it is marked, or after 15 s unmarked, and then a little longer, for a render wrongly begun
  await waitFor(() => js(`document.querySelector('${wall}').classList.contains('bad')`), "the half typed value marked", 15000).catch(() => {});
  await sleep(600);
  // (nothing run: a render begun says so in OpenSCAD's line at once, done or not)
  const marked = await js(`document.querySelector('${wall}').classList.contains('bad')`);
  check("a half typed value: marked, nothing run, the part as it was", marked && (await status()) === "" && same(await drawn(), [106, 64, 18]), `marked ${marked}, OpenSCAD's line "${await status()}", ${(await drawn()).join(" x ")}, the field holds ${await js(`JSON.stringify(document.querySelector('${wall}').value)`)}, typing in ${await js("document.activeElement?.id || document.activeElement?.tagName")}`);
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
  // a render landing leaves every field where it is: the Detected line above them went empty until
  // the new part's features were found, 0.5 to 1.5 s, and a click then landed a field too high
  const rowOf = `document.querySelector('${wall}').getBoundingClientRect().top - document.getElementById('tree').getBoundingClientRect().top`;
  const line0 = await js("document.getElementById('detected').textContent.trim()");
  await typeIn(fl, "14");
  await js(`(() => { const at = ${rowOf}; window.__moved = 0; window.__greyed = 0; const go = () => { window.__moved = Math.max(window.__moved, Math.abs(${rowOf} - at)); if (document.querySelector('#detected button:disabled')) window.__greyed++; window.__raf = requestAnimationFrame(go); }; go(); return 1; })()`);
  await waitFor(async () => same(await drawn(), [106, 64, 20]), "floor_t 14", 120000).catch(() => {});
  await rendered();
  await js("window.__marcam.tree.detecting()");
  await sleep(1000);
  const line1 = await js("(cancelAnimationFrame(window.__raf), document.getElementById('detected').textContent.trim())");
  const moved = await js("window.__moved");
  // (3 px: "Rendering..." in OpenSCAD's line is a pixel or two taller than the line empty)
  check("a render landing moves no field: the Detected line stays, greyed, until the new one is known", !!line0 && !!line1 && moved <= 3 && (await js("window.__greyed")) > 0 && !(await js("!!document.querySelector('#detected button:disabled')")), `moved ${moved.toFixed(1)} px, "${line0.slice(0, 60)}" then "${line1.slice(0, 60)}", greyed ${await js("window.__greyed")} frames`);
  // a value half typed while the part is made again: the pane drawn anew as it lands, the field
  // still holds what was typed, still marked
  await typeIn(fl, "13");
  await waitFor(async () => (await status()) === "Rendering...", "the render of floor_t 13", 5000).catch(() => {});
  await typeIn(wall, "abc");
  await js(`(window.__typedIn = document.querySelector('${wall}'), 1)`);
  await waitFor(async () => same(await drawn(), [106, 64, 19]), "floor_t 13", 120000).catch(() => {});
  await rendered();
  await waitFor(() => js(`document.querySelector('${wall}').classList.contains('bad')`), "still marked", 15000).catch(() => {});
  const left = await js(`(() => { const e = document.querySelector('${wall}'); return { v: e.value, bad: e.classList.contains('bad'), focused: document.activeElement === e, anew: e !== window.__typedIn }; })()`);
  check("half typed as a render lands: the field drawn anew holds it, marked, the caret in it", left.v === "abc" && left.bad && left.focused && left.anew, JSON.stringify(left));
  // (the value it has typed again, and the pane drawn anew before it is read)
  await typeIn(wall, "8");
  await js("(window.__marcam.tree.renderEyes(), 1)");
  await waitFor(() => js(`!document.querySelector('${wall}').classList.contains('bad')`), "the mark gone", 15000).catch(() => {});
  check("typed right as the pane is drawn anew: the mark gone", await js(`(() => { const e = document.querySelector('${wall}'); return e.value === '8' && !e.classList.contains('bad'); })()`));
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

  // (Mar, 2026-12-14: "the scoop options are not showing up correctly") a CRLF .scad: every
  // variable before [Hidden], in its group, the comment above it as its caption, its value
  const CRLF = join(root, "tests", "fixtures", "scad_crlf", "UltraLightGridfinityBins.scad");
  const crlfText = readFileSync(CRLF, "utf8");
  const expected = [];
  {
    let group = null, said = "";
    for (const line of crlfText.split(/\r?\n/)) {
      if (/\[Hidden\]/.test(line)) break;
      const g = line.match(/^\/\*\s*\[(.+?)\]\s*\*\/$/);
      const v = line.match(/^(\w+)\s*=\s*([^;]+);/);
      if (g) expected.push(["group", (group = g[1])]);
      else if (v) {
        const raw = v[2].trim();
        expected.push(["var", v[1], raw.startsWith('"') ? JSON.parse(raw) : raw === "true" || raw === "false" ? raw : String(+raw)]);
        if (said) expected.push(["caption", said]);
      }
      said = /^\/\/ /.test(line) ? line.slice(3).trim() : "";
    }
  }
  const rows = () => js(`JSON.stringify([...document.querySelectorAll('#scadFields > .scad-group, #scadFields > label, #scadFields > .scad-cap')].map((e) => {
    if (e.classList.contains('scad-group')) return ['group', e.textContent.trim()];
    if (e.classList.contains('scad-cap')) return ['caption', e.textContent.trim()];
    const f = e.querySelector('[data-scad]');
    const v = f.tagName === 'SELECT' ? f.selectedOptions[0].textContent : f.type === 'checkbox' ? String(f.checked) : f.value;
    return ['var', e.firstChild.textContent.trim(), v];
  }))`).then(JSON.parse);
  const variables = async (file, name) => {
    await app.open();
    await js("(window.confirm = () => true, 1)");
    await click("#menuFile > summary");
    await sleep(200);
    await click("#projectNew");
    await app.settle(800);
    await setFile("#importStlFile", file);
    await waitFor(() => js(`/${name}/i.test(document.querySelector('#tree .tree-setup.active [data-act=part]')?.textContent || '')`), `${name} as the part`, 180000);
    await app.settle();
    await click("#tree .tree-setup.active [data-act=part]");
    await app.settle();
    await waitFor(() => js("document.querySelectorAll('#scadFields label').length > 0"), "its Variables", 60000);
    return rows();
  };
  const got = await variables(CRLF, "UltraLight");
  const crlfNames = expected.filter((e) => e[0] === "var").map((e) => e[1]);
  check(`a CRLF .scad: all ${crlfNames.length} variables before [Hidden] listed, in its order`, got.filter((e) => e[0] === "var").map((e) => e[1]).join() === crlfNames.join(), got.filter((e) => e[0] === "var").map((e) => e[1]).join());
  const firstOff = expected.findIndex((e, k) => JSON.stringify(e) !== JSON.stringify(got[k]));
  check("its groups, the comment above each as its caption and its values as in the file", firstOff < 0 && got.length === expected.length, firstOff < 0 ? `${got.length} rows` : `row ${firstOff}: ${JSON.stringify(got[firstOff])}, the file has ${JSON.stringify(expected[firstOff])}`);
  check("its Scoop group: Scoops off, Scoop_Radius 15", JSON.stringify(got.slice(-5)) === JSON.stringify([["group", "Scoop"], ["var", "Scoops", "false"], ["caption", "Scoop on the front of the bin"], ["var", "Scoop_Radius", "15"], ["caption", "Radius of the scoop (0.0 = no scoop, Recommended: 15.0 mm, Min.: 0.0 mm, Max.: 42.0 mm)"]]), JSON.stringify(got.slice(-5)));
  check("Label_Position: a list of Full, Left, Center, Right", (await js(`(() => { for (const l of document.querySelectorAll('#scadFields label')) if (l.firstChild.textContent.trim() === 'Label_Position') { const s = l.querySelector('select'); return s && [...s.options].map((o) => o.textContent).join(); } return null; })()`)) === "Full,Left,Center,Right");
  const end = "document.querySelector('#scadFields > :last-child').scrollIntoView({ block: 'end' })";
  const start = "document.getElementById('scadFields').scrollIntoView({ block: 'start' })";
  // (the browser's own scheme may be either: light set before the light look)
  const look = "getComputedStyle(document.getElementById('scadFields')).color + ' on ' + getComputedStyle(document.body).backgroundColor";
  await S("Emulation.setEmulatedMedia", { features: [{ name: "prefers-color-scheme", value: "light" }] });
  await app.settle(400);
  await js(start);
  await app.shot("scad_crlf_light");
  await js(end);
  await app.shot("scad_crlf_light_end");
  const lightBg = await js(look);
  await S("Emulation.setEmulatedMedia", { features: [{ name: "prefers-color-scheme", value: "dark" }] });
  await app.settle(400);
  await js(start);
  await app.shot("scad_crlf_dark");
  await js(end);
  await app.shot("scad_crlf_dark_end");
  const darkBg = await js(look);
  check("the light and the dark look shot (two looks)", lightBg !== darkBg, `${lightBg} / ${darkBg}`);
  await S("Emulation.setEmulatedMedia", { features: [{ name: "prefers-color-scheme", value: "light" }] });
  const lfDir = mkdtempSync(join(tmpdir(), "marcam-scad-lf-"));
  const LF = join(lfDir, "UltraLightGridfinityBins.scad");
  writeFileSync(LF, crlfText.replace(/\r\n/g, "\n"));
  const gotLf = await variables(LF, "UltraLight");
  check("an LF copy: the same Variables", JSON.stringify(gotLf) === JSON.stringify(got), `${gotLf.length} rows against ${got.length}`);
  // (a project saved before the fix keeps the list it had: a CRLF one listed again when it opens)
  const again = await js(`const m = await import('./scad.js'); const r = await m.relisted({ file: 'b.scad', text: ${JSON.stringify(crlfText)}, params: [{ name: 'Grids_X' }], values: { Scoops: true, gone: 1 } }); JSON.stringify([r.params.map((p) => p.name).join(), r.values]);`).then((v) => (typeof v === "string" ? JSON.parse(v) : [String(v), v]));
  check("a CRLF .scad read back from a project: listed again, its values kept", again[0] === crlfNames.join() && JSON.stringify(again[1]) === '{"Scoops":true}', JSON.stringify(again));
  const errs = app.pageErrors();
  check("no page errors", !errs.length, errs.slice(0, 3).join(" | "));
} catch (e) {
  check(`ran to its end: ${e.message}`, false, await error().catch(() => ""));
  await app.shot("scad_failure").catch(() => {});
}
await app.close();
console.log(fails.length ? `${fails.length} FAILED` : "OpenSCAD parts: all passed");
process.exit(fails.length ? 1 : 0);
