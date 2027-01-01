// usereye: a setup's details: its work zero (WCS), material and G-code output, a new 4th-axis setup
// with a slow .scad, SolidCraft parts, a new vise setup's default zero, the plaque's setup form (a
// relief from an image) and its Fit to part, + Add setup, File in inches and Import model, and a setup made
// independent while its relief is made; File in inches with a relief typed by hand.
// Run by web/tests/usereye.mjs, in its order (after the views before it); the harness (the browser,
// check, shot, want, SECTION_S, the options) is ./common.mjs. The helpers it takes from the views
// before it come in `shared`.

import { existsSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { loadExample } from "../example.mjs";
import { capWait, sleep, waitFor } from "../harness.mjs";
import { B, S, SLACK, VISIBLE, appUp, check, clean, click, events, key, partDrawn, read, root, shot,
  solidcraftSection, storedZip, type, url, viewRect, want, where, zipEntries } from "./common.mjs";

export default async function (shared) {
  const { settled, typeInto } = shared;
  // ---------------------------------------------------------------- the work zero (WCS)
  // (Mar: "need a way to pick / edit the WCS for a setup") the setup's name clicked: its work
  // zero in its details, its triad in the view; Pick, the dots of the stock and the part, a hole;
  // the triad goes there and the G-code's numbers are from there (the saved .nc file's); an
  // offset and the register typed; it follows the stock; on the 4th axis only along X
  if (want("a setup's work zero (WCS)")) {
    const dl = mkdtempSync(join(tmpdir(), "marcam-wcs-"));
    await B("Browser.setDownloadBehavior", { behavior: "allow", downloadPath: dl });
    const open = async () => {
      await S("Page.navigate", { url });
      await appUp();
      await sleep(1000);
      await read("(() => { window.confirm = () => true; return true; })()");
    };
    const planned = async () => {
      await settled();
      await waitFor(() => read("document.body.dataset.state !== 'busy' && document.querySelectorAll('#tree .op-state').length > 0 && [...document.querySelectorAll('#tree .tree-op:not(.off) .op-state')].every((e) => !/pending|planning/.test(e.dataset.state))"), "planned", 240000 * SLACK).catch(() => {});
      await settled();
    };
    /** The program's G-code, as a person gets it: Download .nc. */
    const gcode = async () => {
      for (const f of readdirSync(dl)) rmSync(join(dl, f), { force: true });
      await click("#download");
      const f = await waitFor(() => readdirSync(dl).find((x) => x.endsWith(".nc")), "the .nc file", 30000);
      await sleep(400);
      return readFileSync(join(dl, f), "utf8");
    };
    const xyz = (g) => g.split("\n").filter((l) => !/^[(;]/.test(l)).flatMap((l) => [...l.replace(/\([^)]*\)/g, "").matchAll(/\b([XYZ])(-?[\d.]+)/g)].map((m) => [m[1], +m[2]]));
    /** How far every X, Y and Z word of `b` is from `a`'s: the same for all of an axis, or null. */
    const shiftOf = (a, b) => {
      const [p, q] = [xyz(a), xyz(b)];
      if (p.length !== q.length || !p.length) return null;
      const out = {};
      for (let i = 0; i < p.length; i++) {
        if (p[i][0] !== q[i][0]) return null;
        const d = p[i][1] - q[i][1];
        if (out[p[i][0]] === undefined) out[p[i][0]] = d;
        else if (Math.abs(out[p[i][0]] - d) > 0.0021) return null;
      }
      return ["X", "Y", "Z"].map((k) => Math.round((out[k] ?? 0) * 100) / 100);
    };
    const move = (x, y) => S("Input.dispatchMouseEvent", { type: "mouseMoved", x, y, buttons: 0 });
    const press = async (x, y) => {
      await S("Input.dispatchMouseEvent", { type: "mousePressed", x, y, button: "left", clickCount: 1 });
      await S("Input.dispatchMouseEvent", { type: "mouseReleased", x, y, button: "left", clickCount: 1 });
    };
    /** Pixels of one colour in the view: how many, and their middle. */
    const coloured = (img, [x0, y0, w, h], of) => {
      let n = 0, sx = 0, sy = 0;
      const pts = [];
      for (let y = y0; y < y0 + h; y++)
        for (let x = x0; x < x0 + w; x++)
          if (of(...img.at(x, y))) {
            n++;
            sx += x;
            sy += y;
            pts.push([x, y]);
          }
      return { n, at: n ? [Math.round(sx / n), Math.round(sy / n)] : null, pts };
    };
    // the triad's three arms (drawn over everything, their own colours)
    const near = (r, g, b) => (p, q, s) => Math.abs(p - r) < 14 && Math.abs(q - g) < 14 && Math.abs(s - b) < 14;
    const ARMS = [near(0xe5, 0x48, 0x4d), near(0x46, 0xa7, 0x58), near(0x3e, 0x8f, 0xff)];
    const triad = async (name) => {
      const img = await shot(name);
      const r = await viewRect();
      const arms = ARMS.map((f) => coloured(img, r, f));
      return { n: arms.map((a) => a.n), at: arms.every((a) => a.n > 15) ? [0, 1].map((k) => Math.round(arms.reduce((s, a) => s + a.at[k], 0) / 3)) : null };
    };
    /** The dots of one colour: their middles. */
    const dots = async (name, of) => {
      const img = await shot(name);
      const { pts } = coloured(img, await viewRect(), of);
      const out = [];
      for (const p of pts) {
        const d = out.find((c) => Math.hypot(c.x - p[0], c.y - p[1]) < 9);
        if (d) (d.n++, (d.x += (p[0] - d.x) / d.n), (d.y += (p[1] - d.y) / d.n));
        else out.push({ x: p[0], y: p[1], n: 1 });
      }
      return out.filter((d) => d.n >= 12).map((d) => [Math.round(d.x), Math.round(d.y)]);
    };
    const orange = (r, g, b) => r > 235 && g > 150 && g < 200 && b < 70;
    const teal = (r, g, b) => r < 80 && g > 190 && b > 165 && b < 215;
    const chip = () => read("(() => { const e = document.getElementById('wcsChip'); return e && !e.classList.contains('hidden') ? e.textContent : ''; })()");
    /** The dots hovered one after another until one says `re`; where it is. */
    const find = async (list, re) => {
      for (const [x, y] of list) {
        await move(x - 1, y);
        await move(x, y);
        await sleep(120);
        if (re.test(await chip())) return [x, y];
      }
      return null;
    };
    const camera = () => read("JSON.stringify([window.__marcam.state.three.camera.position.toArray(), window.__marcam.state.three.controls.target.toArray()])");
    const note = () => read("document.getElementById('wcsNote')?.textContent || ''");
    const pane = () => read("(() => { const z = document.getElementById('wcsZero'); return z ? { at: z.selectedOptions[0]?.textContent, points: z.options.length, fields: [...document.querySelectorAll('#wcsPane input')].map((e) => e.getAttribute('aria-label').slice(-1) + e.value).join(' '), reg: document.getElementById('wcsReg').value } : null; })()");
    const openSetup = async () => {
      await click("#tree .tree-setup.active [data-act=setup]");
      await waitFor(() => read("!!document.getElementById('wcsPane')"), "the setup's details", 30000);
      await read("(() => { document.getElementById('wcsPane').scrollIntoView({ block: 'center' }); return true; })()");
      await waitFor(() => read("document.getElementById('wcsZero')?.options.length > 3"), "the points of the stock and the part", 60000);
      await sleep(800);
    };
    const typeIn = async (css, text) => {
      const p = await where(css);
      await S("Input.dispatchMouseEvent", { type: "mousePressed", x: p[0], y: p[1], button: "left", clickCount: 1 });
      await S("Input.dispatchMouseEvent", { type: "mouseReleased", x: p[0], y: p[1], button: "left", clickCount: 1 });
      await key("a", 2);
      for (const c of text) await type(c);
    };
    await open();
    {
      const fx = join(root, "tests", "fixtures", "picking");
      const file = join(mkdtempSync(join(tmpdir(), "marcam-wcs-")), "bracket.marcam.json");
      const project = JSON.parse(readFileSync(join(fx, "bracket.project.json"), "utf8"));
      // (a block wider than the part: the stock's and the part's points apart)
      Object.assign(project.setups[0].stock, { min: [0, 0, -14], max: [64, 44, 0] });
      writeFileSync(file, JSON.stringify({ format: "marcam-project", version: 1, project, meshes: { "bracket.stl": readFileSync(join(fx, "bracket.stl")).toString("base64") } }));
      const doc = await S("DOM.getDocument");
      const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
      await S("DOM.setFileInputFiles", { files: [file], nodeId });
    }
    await waitFor(() => where("#detected .detected-btn", "^Drill 4"), "the detected holes", 60000);
    await click("#detected .detected-btn", "^Drill 4");
    await waitFor(() => read("document.querySelectorAll('#pickChips .pick-chip').length === 4"), "the holes' entries", 60000);
    await planned();
    const g0 = await gcode();
    await openSetup();
    const p0 = await pane();
    const t0 = await triad("wcs_pane");
    // (the view at rest first: for ~110 frames after a project is framed, each frame's update of the camera still
    // rounds its place a little, ~1e-12 mm in all, and the checks below compare it exactly)
    await read("(() => { const v = window.__marcam.state.three, w = (window.__still = { at: '', n: 0 }); const f = () => { const s = [...v.camera.position.toArray(), ...v.controls.target.toArray()].join(); w.n = s === w.at ? w.n + 1 : 0; w.at = s; if (w.n < 60) requestAnimationFrame(f); }; f(); return true; })()");
    await waitFor(() => read("window.__still.n >= 60"), "the view at rest", 60000 * SLACK);
    const cam0 = await camera();
    const usable = await where("#wcsPick");
    check("the setup's details have its work zero: the setup's own (an older project's), the points of the stock and the part in a list, offsets X Y Z at 0, the register, Pick", !!usable && /^Setup zero$/.test(p0.at) && p0.points > 20 && p0.fields === "X0 Y0 Z0" && p0.reg === "", JSON.stringify(p0));
    check("its triad is in the view", !!t0.at, JSON.stringify(t0));
    // picked on the stock: its top centre
    await click("#wcsPick");
    await waitFor(() => read("document.getElementById('wcsPick')?.getAttribute('aria-pressed') === 'true'"), "picking the work zero", 60000);
    await sleep(700);
    const stockDots = await dots("wcs_dots", orange);
    const partDots = await dots("wcs_dots", teal);
    check("Pick: the stock's and the part's points are dots in the view", stockDots.length >= 8 && partDots.length >= 5, `${stockDots.length} of the stock, ${partDots.length} of the part`);
    const top = await find(stockDots, /^Stock top, centre$/);
    await shot("wcs_hover_stock_top");
    check("a dot under the pointer says what it is", !!top, top ? "Stock top, centre" : "not found");
    if (top) await press(...top);
    await planned();
    const p1 = await pane();
    const t1 = await triad("wcs_stock_top");
    const n1 = await note();
    const g1 = await gcode();
    const s1 = shiftOf(g0, g1);
    check("picked: the list says it, the triad moved there, the camera did not", /^Stock top, centre$/.test(p1.at) && t1.at && Math.hypot(t1.at[0] - t0.at[0], t1.at[1] - t0.at[1]) > 40 && (await camera()) === cam0, JSON.stringify({ p1, t0: t0.at, t1: t1.at, n1 }));
    check("picked: the G-code's numbers are from there (X 32 and Y 22 less, Z the same), said in it", JSON.stringify(s1) === "[32,22,0]" && /\(Zero: stock top, centre, X32\.000 Y22\.000 Z0\.000/.test(g1), JSON.stringify(s1));
    await clean("the work zero on the stock's top centre");
    // a hole of the part: its axis
    await click("#wcsPick");
    await waitFor(() => read("document.getElementById('wcsPick')?.getAttribute('aria-pressed') === 'true'"), "picking the work zero again", 60000);
    await sleep(600);
    const [vx, vy, vw, vh] = await viewRect();
    let hole = null;
    for (let y = Math.round(vy + vh * 0.2); y < vy + vh * 0.85 && !hole; y += 6)
      for (let x = Math.round(vx + vw * 0.15); x < vx + vw * 0.85; x += 6) {
        await move(x, y);
        await sleep(16);
        if (/^Hole axis/.test(await chip())) {
          // (well on it, not on its edge)
          const on = [];
          for (const dx of [0, 3, 6]) {
            await move(x + dx, y);
            await sleep(150);
            on.push(/^Hole axis/.test(await chip()));
          }
          if (on.every((v) => v)) {
            hole = [x + 3, y, await chip()];
            break;
          }
        }
      }
    await shot("wcs_hover_hole");
    check("a hole's wall under the pointer gives its axis", !!hole, JSON.stringify(hole));
    if (hole) await press(hole[0], hole[1]);
    await planned();
    const p2 = await pane();
    const t2 = await triad("wcs_hole");
    const g2 = await gcode();
    const s2 = shiftOf(g0, g2);
    const at = /\(Zero: hole axis[^)]*X(-?[\d.]+) Y(-?[\d.]+) Z(-?[\d.]+)/.exec(g2)?.slice(1).map(Number);
    check("a hole picked: the zero is its axis, the G-code from there (a drilled hole now at X0 Y0)", /^Hole axis/.test(p2.at) && !!s2 && !!at && s2.every((v, k) => Math.abs(v - at[k]) < 0.011) && /X-?0\.000 Y-?0\.000/.test(g2), JSON.stringify({ at: p2.at, s2, zero: at, triad: t2.at }));
    // an offset typed, and the register
    await typeIn("#wcsZ", "2.5");
    await planned();
    const p3 = await pane();
    const g3 = await gcode();
    const s3 = shiftOf(g2, g3);
    check("an offset typed in Z: kept as typed, the G-code from there, nothing pressed", /Z2\.5$/.test(p3.fields) && JSON.stringify(s3) === "[0,0,2.5]", JSON.stringify({ p3, s3 }));
    await read("(() => { const s = document.getElementById('wcsReg'); s.value = 'G55'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await planned();
    const g4 = await gcode();
    await triad("wcs_g55");
    check("the register chosen: G55 in the G-code", /^G55$/m.test(g4) && !/^G55$/m.test(g3) && (await camera()) === cam0);
    // Undo brings the register back; the pick left with Escape
    await click("#wcsPick");
    await waitFor(() => read("document.getElementById('wcsPick')?.getAttribute('aria-pressed') === 'true'"), "picking the work zero", 60000);
    await key("Escape");
    await sleep(300);
    const left = await dots("wcs_escape", teal);
    check("Escape leaves the pick, nothing changed", (await read("document.getElementById('wcsPick').getAttribute('aria-pressed')")) === "false" && left.length === 0 && /^Hole axis/.test((await pane()).at), `${left.length} dots`);
    // it follows the stock: the stock's top centre again, the block made longer
    await read("(() => { const z = document.getElementById('wcsZero'); z.value = [...z.options].find((o) => /^Stock top, X\\+ Y- corner$/.test(o.textContent)).value; z.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await planned();
    const n5 = await note();
    const p5 = await pane();
    await read("(() => { document.getElementById('stX').scrollIntoView({ block: 'center' }); return true; })()");
    await typeIn("#stX", "70");
    await planned();
    await read("(() => { document.getElementById('wcsPane').scrollIntoView({ block: 'center' }); return true; })()");
    await sleep(1500);
    const n6 = await note();
    const t6 = await triad("wcs_follows_stock");
    const g6 = await gcode();
    check("a choice from the list takes the typed offset off; the zero follows the stock made longer", p5.fields === "X0 Y0 Z0" && /At X64 Y0 Z0/.test(n5) && /At X67 Y0 Z0/.test(n6) && /Zero: stock top, X\+ Y- corner, X67\.000/.test(g6) && !!t6.at, JSON.stringify({ n5, n6, p5 }));
    await clean("the work zero following the stock");
    // the 4th axis: X only
    await read("(() => { const s = document.getElementById('example'); s.value = 'knob'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#loadExample");
    await waitFor(() => read("document.querySelectorAll('#tree .tree-op').length === 3"), "the knob", 60000);
    await planned();
    const k0 = await gcode();
    await openSetup();
    const q0 = await pane();
    await click("#wcsPick");
    await waitFor(() => read("document.getElementById('wcsPick')?.getAttribute('aria-pressed') === 'true'"), "picking on the 4th axis", 60000);
    await sleep(700);
    const barDots = await dots("wcs_rotary_dots", orange);
    const back = await find(barDots, /^Bar back$/);
    const said = await note();
    if (back) await press(...back);
    await planned();
    const q1 = await pane();
    const n7 = await note();
    const k1 = await gcode();
    const s7 = shiftOf(k0, k1);
    const t7 = await triad("wcs_rotary_back");
    check("on the 4th axis: an X offset only, the bar's ends to pick, the zero on the rotation axis (said); the G-code moved along X only", q0.fields === "X0" && !!back && /on the axis/.test(said) && /^Bar back$/.test(q1.at) && /Y0 Z0 on the rotation axis/.test(n7) && s7 && s7[0] < -5 && s7[1] === 0 && s7[2] === 0 && /Zero: bar back/.test(k1) && !!t7.at, JSON.stringify({ q0, q1, said, n7, s7 }));
    await clean("the work zero on the 4th axis");
  }
  // ---------------------------------------------------------------- material and G-code output
  // (Mar: "yes show the things hidden by the css bug") the setup's details have its material and
  // its G-code output: typed and ticked there, kept, and in the saved .nc file
  if (want("a setup's material and G-code output")) {
    const dl = mkdtempSync(join(tmpdir(), "marcam-opts-"));
    await B("Browser.setDownloadBehavior", { behavior: "allow", downloadPath: dl });
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; const s = document.getElementById('example'); s.value = 'plate'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#loadExample");
    await waitFor(() => read("document.querySelectorAll('#tree .tree-op').length >= 4"), "the plate", 60000);
    const planned = async () => {
      await settled();
      await waitFor(() => read("document.body.dataset.state !== 'busy' && [...document.querySelectorAll('#tree .tree-op:not(.off) .op-state')].every((e) => !/pending|planning/.test(e.dataset.state))"), "planned", 240000 * SLACK).catch(() => {});
      await settled();
    };
    const gcode = async () => {
      for (const f of readdirSync(dl)) rmSync(join(dl, f), { force: true });
      await click("#download");
      const f = await waitFor(() => readdirSync(dl).find((x) => x.endsWith(".nc")), "the .nc file", 30000);
      await sleep(400);
      return readFileSync(join(dl, f), "utf8").trim().split("\n");
    };
    const show = async (css) => {
      await read(`(() => { document.querySelector(${JSON.stringify(css)})?.scrollIntoView({ block: 'center' }); return true; })()`);
      await sleep(250);
    };
    const openSetup = async () => {
      await click("#tree .tree-setup.active [data-act=setup]");
      await waitFor(() => read("!!document.getElementById('setupOptions')"), "the setup's details", 30000);
      await show("#setupOptions");
    };
    const fields = () => read("(() => { const v = (id) => document.getElementById(id); return v('sdHeader') ? { open: v('sdPostBox').open, material: v('sdMaterial').value, header: v('sdHeader').value, footer: v('sdFooter').value, nums: v('sdLineNums').checked, quiet: v('sdNoComments').checked } : null; })()");
    const types = async (text) => {
      for (const c of text) await type(c);
    };
    await planned();
    const g0 = await gcode();
    await openSetup();
    check("the setup's details show its material and G-code output", !!(await where("#sdMaterial")) && !!(await where("#sdPostBox > summary", "G-code output")), JSON.stringify(await fields()));
    await click("#sdPostBox > summary");
    await sleep(300);
    await show("#sdFooter");
    const seen = [];
    for (const id of ["#sdLineNums", "#sdNoComments", "#sdHeader", "#sdFooter"]) seen.push(!!(await where(id)));
    await shot("setup_gcode_output");
    check("G-code output opened: number the lines, no comments, start lines, end lines", seen.every(Boolean), seen.join());
    // typed in one, then at once in the other, with no wait: nothing of either lost
    await click("#sdHeader");
    await types("M8");
    await click("#sdFooter");
    await types("M9");
    await planned();
    await show("#sdLineNums");
    await click("#sdLineNums");
    await planned();
    const f1 = await fields();
    const g1 = await gcode();
    check("typed and ticked: kept, the box still open, M8, M9 and N10, N20 in the G-code", f1.open && f1.header === "M8" && f1.footer === "M9" && f1.nums && g1.every((l, i) => l.startsWith(`N${10 * (i + 1)} `)) && g1.some((l) => / M8$/.test(l)) && g1.some((l) => / M9$/.test(l)) && !g0.some((l) => /^N10 /.test(l)), JSON.stringify({ f1, head: g1.slice(0, 3) }));
    await show("#sdNoComments");
    await click("#sdNoComments");
    await planned();
    const g2 = await gcode();
    check("no comments: none in the G-code", g0.some((l) => /^\(/.test(l)) && !g2.some((l) => /\(/.test(l)), g2.slice(0, 3).join(" | "));
    // the material, typed
    await show("#sdMaterial");
    await click("#sdMaterial");
    await types("aluminium");
    await planned();
    const f3 = await fields();
    await shot("setup_material");
    // the setup's name changed after: the material and the rest not put back
    await read("(() => { document.getElementById('sdName').scrollIntoView({ block: 'center' }); return true; })()");
    await sleep(300);
    await click("#sdName");
    await key("End");
    await types("2");
    await key("Tab");
    await read("(() => { document.activeElement?.blur(); return true; })()");
    await planned();
    const name = await read("document.querySelector('#tree .tree-setup.active [data-act=setup]')?.textContent || ''");
    // an operation selected and the setup again: as they were
    await click("#tree .tree-setup.active .tree-op .tree-label");
    await sleep(1500);
    await openSetup();
    const f4 = await fields();
    check("a material typed and the setup renamed: all of it as typed, after an operation was selected too", f3.material === "aluminium" && /2/.test(name) && f4.material === "aluminium" && f4.header === "M8" && f4.footer === "M9" && f4.nums && f4.quiet && f4.open, JSON.stringify({ f3, f4, name }));
    await clean("material and G-code output");
  }
  // ---------------------------------------------------------------- a new 4th axis and a slow .scad
  // (Mar: "loading a scad part or the 4th axis setups are bugged. Stock doesn't show up and scad part
  // doesn't load") that person's view: the stock's outline off, the simulated stock and the chuck on;
  // a new project, a 4th-axis setup: its bar is there; a .scad that takes a while (as
  // impeller_param-small.scad): a clock meanwhile, what is edited meanwhile kept, the part there
  if (want("a new 4th-axis setup and a slow .scad")) {
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    const pick = (id, v) => read(`(() => { const s = document.getElementById('${id}'); s.value = '${v}'; s.dispatchEvent(new Event('change', { bubbles: true })); return s.value; })()`);
    const toggle = async (re, on) => {
      const is = () => read(`(() => { const b = [...document.querySelectorAll('.view-toggles button')].find((b) => /${re}/.test(b.title)); return b ? b.getAttribute('aria-pressed') === 'true' : null; })()`);
      if ((await is()) !== on) await click(".view-toggles button[title*='" + re + "']");
      await sleep(400);
      return is();
    };
    /** Pixels that are not the empty view's, less the view cube's corner and the toggles' row. */
    const drawn = async (name) => {
      const img = await shot(name);
      const [x0, y0, w, h] = await viewRect();
      let n = 0;
      for (let y = y0 + 60; y < y0 + h - 4; y++)
        for (let x = x0 + 4; x < x0 + w - 130; x++) {
          const [r, g, b] = img.at(x, y);
          if (r + g + b > 60) n++;
        }
      return n;
    };
    const fresh = async (kind) => {
      await click("#menuFile > summary");
      await sleep(200);
      await click("#projectNew");
      await settled();
      await pick("treeAddKind", kind);
      await click("#treeAddSetup");
      await settled();
      await click("#tree .tree-setup.active [data-act=stock]");
      await sleep(1200);
    };
    const t = [await toggle("The stock as the setup starts", false), await toggle("Simulated stock", true)];
    for (const kind of ["vise", "rotary"]) {
      await fresh(kind);
      if (kind === "rotary") {
        t.push(await toggle("The chuck", true));
        await drawn("scad_rotary_chuck");
        await toggle("The chuck", false);
      }
      const n = await drawn(`scad_${kind}_stock`);
      check(`a new ${kind === "vise" ? "vise" : "4th-axis"} setup: its stock is in the view, the outline toggle off or not`, n > 4000, `${n} pixels; toggles ${t.join()}`);
    }
    const p1 = await where("#stDia");
    check("the 4th-axis setup's Stock pane has its diameter", !!p1);
    // the .scad, on the Part line, through the file chooser
    const scad = join(mkdtempSync(join(tmpdir(), "marcam-scad-")), "slow_part.scad");
    writeFileSync(scad, "// each disc works its points out again, as the impeller does its blades\nn = 2600; // steps\nd = 20;\nfunction f(a, k) = k <= 0 ? a : f(a + sin(a * 7 + k) * 0.001, k - 1);\nmodule disc(z) { pts = [for (i = [0:n-1]) let(a = 360 * i / n, r = d / 2 + f(a, 60) * 0.00001) [r * cos(a), r * sin(a)]]; translate([0, 0, z]) linear_extrude(2.01) polygon(pts); }\nfor (k = [0:4]) disc(2 * k);\n");
    await click("#tree .tree-setup.active [data-act=part]");
    await sleep(800);
    const at = events.length;
    const chooser = waitFor(() => events.slice(at).find((x) => x.method === "Page.fileChooserOpened"), "the file chooser", 20000);
    await click("#ptReplace");
    await S("DOM.setFileInputFiles", { files: [scad], backendNodeId: (await chooser).params.backendNodeId });
    const seen = [];
    let edited = false;
    const t0 = Date.now();
    const part = () => read("document.querySelector('#tree .tree-setup.active [data-act=part]')?.textContent || ''");
    while (Date.now() - t0 < capWait(240000 * SLACK)) {
      const s = await read("document.getElementById('status').textContent");
      if (s !== seen[seen.length - 1]) seen.push(s);
      // edited while it is made: the bar 30 across
      if (!edited && Date.now() - t0 > 2500) {
        edited = true;
        await click("#tree .tree-setup.active [data-act=stock]");
        await sleep(500);
        const q = await where("#stDia");
        if (q) {
          await click("#stDia");
          await key("a", 2);
          for (const c of "30") await type(c);
          await key("Tab");
        }
        await sleep(600);
        await shot("scad_rendering");
      }
      if (/slow_part/.test(await part())) break;
      await sleep(300);
    }
    const took = Date.now() - t0;
    await settled();
    const none = await read("document.getElementById('error').textContent");
    if (/not available here/.test(none)) console.log("SKIP  a slow .scad: OpenSCAD is not here (scripts/get-openscad.sh)");
    else {
      check("a .scad that takes a while: loaded, and a running clock said meanwhile", /slow_part/.test(await part()) && seen.some((s) => /^Rendering slow_part\.scad \(OpenSCAD\)\.\.\. \d+ s$/.test(s)), JSON.stringify({ took, seen: seen.slice(0, 8), part: await part(), none }));
      await click("#tree .tree-setup.active [data-act=stock]");
      await sleep(800);
      const dia = await read("document.getElementById('stDia')?.value");
      check("what was edited while it was made is kept (the bar 30 across)", edited && dia === "30", `${dia}`);
      await click("#tree .tree-setup.active [data-act=part]");
      await sleep(1500);
      const box = await partDrawn();
      await shot("scad_loaded");
      check("the part is in the view", !!box && box.w > 30 && box.h > 30, JSON.stringify(box));
      // the same file in a new project: at once
      await fresh("rotary");
      await click("#tree .tree-setup.active [data-act=part]");
      await sleep(800);
      const at2 = events.length;
      const again = waitFor(() => events.slice(at2).find((x) => x.method === "Page.fileChooserOpened"), "the file chooser", 20000);
      await click("#ptReplace");
      const t1 = Date.now();
      await S("DOM.setFileInputFiles", { files: [scad], backendNodeId: (await again).params.backendNodeId });
      await waitFor(async () => /slow_part/.test(await part()), "the part again", 240000 * SLACK).catch(() => {});
      const took2 = Date.now() - t1;
      check("the same file opened again: kept, not made again", /slow_part/.test(await part()) && took2 < Math.max(2500, 0.6 * took), `${took} then ${took2} ms`);
    }
    await toggle("The stock as the setup starts", true);
    await toggle("Simulated stock", false);
    await clean("a new 4th-axis setup and a slow .scad");
  }
  // ---------------------------------------------------------------- a SolidCraft part and its parameters
  // (Mar, 2026-12-13: "use solidcraft models with parametric entry natively, similar to the openscad
  // part import") the bracket design as a project (tests/fixtures/solidcraft: a pocket picked, as
  // marcam-step writes it): its parameters in the Part pane, favourites first, the model's own
  // dimensions closed; a value typed and one scrubbed build the part again and replan, the pocket
  // still picked (by its faces' names); a value SolidCraft cannot take said in red, the part as it
  // was; saved, the design beside the part and only the changed values kept; reopened, as saved
  if (solidcraftSection("a SolidCraft part and its parameters")) {
    const dl = mkdtempSync(join(tmpdir(), "marcam-sc-"));
    const fx = join(root, "tests", "fixtures", "solidcraft");
    // (beside, not in the downloads: saved, it keeps the name it was opened with)
    const bundle = join(mkdtempSync(join(tmpdir(), "marcam-sc-in-")), "bracket_in.marcam");
    writeFileSync(bundle, storedZip([
      ["project.toml", readFileSync(join(fx, "bracket.marcam.toml"))],
      ["bracket.sc", readFileSync(join(fx, "bracket.sc"))],
    ]));
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    const give = async (selector, file) => {
      const doc = await S("DOM.getDocument");
      const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector });
      await S("DOM.setFileInputFiles", { files: [file], nodeId });
    };
    const planned = async () => {
      await settled();
      await waitFor(() => read("document.body.dataset.state !== 'busy' && !/Rebuilding/.test(document.getElementById('scStatus')?.textContent || '')"), "planned", 240000 * SLACK).catch(() => {});
      await settled();
    };
    /** The part's box (engine), the pocket operation's error, the G-code's deepest cut. */
    const state = () => read(`(async () => { const M = window.__marcam; const d = JSON.parse(document.getElementById('job').value); const s = d.setups[0]; const [lo, hi] = (await M.engine('meshTriangles', d, { setup: s.id }, M.state.mesh)).result.bounds; const op = s.operations.find((o) => o.id === 'op1'); const g = (M.state.result?.programs || []).map((p) => p.gcode || '').join(String.fromCharCode(10)); let z = Infinity; for (const l of g.split(String.fromCharCode(10))) { if (!/^G0?1\\b/.test(l)) continue; const m = /Z(-?[0-9.]+)/.exec(l); if (m) z = Math.min(z, +m[1]); } const pick = op?.picks?.[0]; return { size: [0, 1, 2].map((i) => +(hi[i] - lo[i]).toFixed(3)), error: op?.error || null, depth: pick?.data?.depth ?? null, names: pick?.names?.length || 0, deepest: z === Infinity ? null : +z.toFixed(3), lines: g.split(String.fromCharCode(10)).length, model: d.models[0] }; })()`);
    const pane = () => read(`(() => { const vis = ${VISIBLE}; const box = document.getElementById('scFields'); if (!box || !vis(box)) return null; const f = [...box.querySelectorAll(':scope > label.sc-param')].map((l) => { const i = l.querySelector('input'); return { name: l.querySelector('.sc-name').textContent, value: i.value, scrub: i.dataset.scrub || null, type: i.type, bad: i.classList.contains('bad'), tip: l.title }; }); const st = document.getElementById('scStatus'); return { fields: f, status: st.textContent, red: !!st.querySelector('.scad-bad'), dims: document.getElementById('scDims')?.querySelector('summary').textContent || null, dimsOpen: !!document.getElementById('scDims')?.open, config: document.getElementById('scConfig')?.value ?? null, edited: document.getElementById('scEdited')?.textContent || '' }; })()`);
    const fieldAt = (name) => read(`(() => { for (const l of document.querySelectorAll('#scFields label.sc-param')) { if (l.querySelector('.sc-name').textContent !== ${JSON.stringify(name)}) continue; const e = l.querySelector('input'); e.scrollIntoView({ block: 'center' }); const r = e.getBoundingClientRect(); return [Math.round(r.left + r.width / 2), Math.round(r.top + r.height / 2)]; } return null; })()`);
    const typeIn = async (name, text) => {
      const at = await fieldAt(name);
      if (!at) return false;
      await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: at[0], y: at[1] });
      await S("Input.dispatchMouseEvent", { type: "mousePressed", x: at[0], y: at[1], button: "left", clickCount: 1 });
      await S("Input.dispatchMouseEvent", { type: "mouseReleased", x: at[0], y: at[1], button: "left", clickCount: 1 });
      await sleep(150);
      await key("a", 2);
      for (const c of text) await type(c);
      await key("Tab");
      return true;
    };
    // (the Part pane itself, #partPane, says the part is in focus: its Part line clicked only when it is not up, once, so a
    // dropped click fails loudly; a click on it when it is up closes it)
    const partPane = async () => {
      if (!(await read("!!document.getElementById('partPane')"))) await click("#tree .tree-setup.active [data-act=part]");
      await waitFor(() => pane(), "the Part pane's parameters", 60000 * SLACK);
      await sleep(500);
    };
    // opened: the design built at the project's values, its parameters shown
    await give("#projectOpenFile", bundle);
    await waitFor(async () => /^Opened/.test(await read("document.getElementById('status').textContent")) && (await partDrawn()), "the bracket opened", 180000 * SLACK).catch(() => {});
    await planned();
    await partPane();
    const p0 = await pane();
    const s0 = await state();
    await shot("solidcraft_part_pane");
    check("a SolidCraft design opened: its part drawn, 80 x 40 x 38, the pocket planned", !!(await partDrawn()) && JSON.stringify(s0.size) === "[80,40,38]" && !s0.error && s0.deepest != null && Math.abs(s0.deepest - 5) < 0.05, JSON.stringify(s0));
    check("its Part pane: \"SolidCraft, 9 parameters, 1 body, 17 faces\"", p0?.status === "SolidCraft, 9 parameters, 1 body, 17 faces", JSON.stringify(p0?.status));
    check("its parameters: favourites first (width, height), then the rest in the design's order; the text one a text box; comments as tooltips",
      !!p0 && p0.fields.map((f) => f.name).join() === "width,height,depth,thickness,hole_d,hole_count,fillet_r,pocket_depth,label" && p0.fields.find((f) => f.name === "label")?.type === "text" && !p0.fields.find((f) => f.name === "label")?.scrub && p0.fields.find((f) => f.name === "width")?.scrub === "expr" && /Plate|along|length|width/i.test(p0.fields.find((f) => f.name === "width")?.tip || ""),
      JSON.stringify(p0?.fields.map((f) => [f.name, f.value, f.type, f.scrub])));
    check("the model's own dimensions behind \"Model dimensions (n)\", closed; its configuration row shown", !!p0 && /^Model dimensions \(\d+\)$/.test(p0.dims || "") && !p0.dimsOpen && p0.config === "Standard", JSON.stringify({ dims: p0?.dims, open: p0?.dimsOpen, config: p0?.config }));
    // typed: the pocket 5 deep; the part built again, the pocket still picked, planned deeper
    await typeIn("pocket_depth", "5");
    await sleep(800);
    await planned();
    const s1 = await state(), p1 = await pane();
    await shot("solidcraft_typed");
    check("pocket_depth typed 5: the part built again and replanned, the pocket still picked (by its faces' names), cut 2 mm deeper",
      !s1.error && s1.depth === 5 && s1.names === 5 && s1.deepest != null && Math.abs(s1.deepest - 3) < 0.05 && p1?.fields.find((f) => f.name === "pocket_depth")?.value === "5" && p1?.edited === "(edited)",
      JSON.stringify({ s1, field: p1?.fields.find((f) => f.name === "pocket_depth"), edited: p1?.edited }));
    // scrubbed: width dragged 60 px right, built again only once let go
    const w = await fieldAt("width");
    let mid = null;
    if (w) {
      await read("(() => { window.__scBuilds = 0; const M = window.__marcam; const was = M.project.setSc; M.project.setSc = (...a) => (window.__scBuilds++, was(...a)); return true; })()");
      await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: w[0], y: w[1] });
      await S("Input.dispatchMouseEvent", { type: "mousePressed", x: w[0], y: w[1], button: "left", clickCount: 1 });
      for (let i = 1; i <= 15; i++) await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: w[0] + i * 4, y: w[1], button: "left", buttons: 1 });
      await sleep(1200);
      mid = await read("({ value: [...document.querySelectorAll('#scFields label.sc-param')].find((l) => l.querySelector('.sc-name').textContent === 'width').querySelector('input').value, builds: window.__scBuilds, dragging: !!document.querySelector('#scFields .scrub.scrubbing') })");
      await S("Input.dispatchMouseEvent", { type: "mouseReleased", x: w[0] + 60, y: w[1], button: "left", clickCount: 1 });
      await sleep(1500);
      await planned();
    }
    const s2 = await state(), p2 = await pane();
    const width = +(p2?.fields.find((f) => f.name === "width")?.value ?? NaN);
    await shot("solidcraft_scrubbed");
    check("width scrubbed: nothing built while dragged; let go, the part built at the new width and replanned, the pocket still picked",
      !!mid && mid.dragging && mid.builds === 0 && +mid.value > 80 && width === +mid.value && Math.abs(s2.size[0] - width) < 0.01 && !s2.error && s2.lines > 10,
      JSON.stringify({ mid, width, s2: { size: s2.size, error: s2.error, lines: s2.lines } }));
    // a value SolidCraft cannot take: said in red, the part as it was
    await typeIn("height", "abc");
    await sleep(800);
    await planned();
    const s3 = await state(), p3 = await pane();
    await shot("solidcraft_bad_value");
    check("height typed \"abc\": SolidCraft's reason in red, the part and its toolpaths as they were", !!p3?.red && /as it was/.test(p3.status) && JSON.stringify(s3.size) === JSON.stringify(s2.size) && s3.lines === s2.lines, JSON.stringify({ status: p3?.status, red: p3?.red, size: s3.size, lines: [s2.lines, s3.lines] }));
    await typeIn("height", "30");
    await sleep(800);
    await planned();
    const s4 = await state(), p4 = await pane();
    check("then 30 typed: built, the red line gone", !p4?.red && /^SolidCraft, /.test(p4?.status || "") && Math.abs(s4.size[2] - 38) < 0.01 && !s4.error, JSON.stringify({ status: p4?.status, size: s4.size }));
    // saved: the part, the design beside it, only the values changed kept in the project
    await B("Browser.setDownloadBehavior", { behavior: "allow", downloadPath: dl });
    await click("#menuFile > summary");
    await sleep(200);
    await click("#projectSave");
    let saved = [];
    const t0 = Date.now();
    while (Date.now() - t0 < 20000 && !(saved = readdirSync(dl).filter((f) => /\.marcam$/.test(f))).length) await sleep(200);
    await B("Browser.setDownloadBehavior", { behavior: "default" });
    const entries = saved.length ? zipEntries(readFileSync(join(dl, saved[0]))) : new Map();
    const toml = entries.get("project.toml")?.toString("utf8") || "";
    check("saved: the .marcam keeps the part's STL, the design beside it and the values changed (pocket_depth, width)",
      entries.has("bracket.stl") && entries.has("bracket.sc") && /\[models\.solidcraft\]/.test(toml) && /pocket_depth = "5"/.test(toml) && new RegExp(`width = "${width}"`).test(toml) && !/depth = "40/.test(toml),
      JSON.stringify({ saved, entries: [...entries.keys()], solidcraft: /\[models\.solidcraft\][^[]*/.exec(toml)?.[0] }));
    // reopened: the same part, the same values
    await click("#menuFile > summary");
    await sleep(200);
    await click("#projectNew");
    await settled();
    if (saved.length) await give("#projectOpenFile", join(dl, saved[0]));
    await waitFor(async () => /^Opened/.test(await read("document.getElementById('status').textContent")) && (await partDrawn()), "the saved bracket opened", 180000 * SLACK).catch(() => {});
    await planned();
    await partPane();
    const s5 = await state(), p5 = await pane();
    await shot("solidcraft_reopened");
    check("reopened: the part as saved, its fields with the values typed and scrubbed, the pocket planned as before",
      JSON.stringify(s5.size) === JSON.stringify(s4.size) && p5?.fields.find((f) => f.name === "pocket_depth")?.value === "5" && +p5?.fields.find((f) => f.name === "width")?.value === width && !s5.error && s5.deepest === s4.deepest,
      JSON.stringify({ s5: { size: s5.size, error: s5.error, deepest: s5.deepest }, s4: { size: s4.size, deepest: s4.deepest }, fields: p5?.fields.map((f) => [f.name, f.value]) }));
    await clean("a SolidCraft part and its parameters");
  }
  // ---------------------------------------------------------------- a new project, then a SolidCraft part
  // (Mar, 2026-12-18: "this build isn't working at all. I can't make a new project") the page up and
  // File > New project clicked as a person does (the engine loaded, no red error, an empty project);
  // then a SolidCraft design brought in each way: the file chooser (Import), a drop on the page, a
  // second one dropped over it (Replace model), and the Replace model menu
  if (solidcraftSection("a new project, then a SolidCraft part")) {
    const fx = join(root, "tests", "fixtures", "solidcraft");
    const scFile = join(fx, "bracket.sc");
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    const give = async (selector, file) => {
      const doc = await S("DOM.getDocument");
      const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector });
      await S("DOM.setFileInputFiles", { files: [file], nodeId });
    };
    const dropSc = (name) => read(`(async () => { const b = await (await fetch('/tests/fixtures/solidcraft/bracket.sc')).arrayBuffer(); const dt = new DataTransfer(); dt.items.add(new File([b], ${JSON.stringify(name)})); document.dispatchEvent(new DragEvent('drop', { dataTransfer: dt, bubbles: true, cancelable: true })); return true; })()`);
    const ready = async (what) => {
      await waitFor(async () => (await partDrawn()) && (await read("document.body.dataset.state !== 'busy' && !/Rebuilding|Reading/.test(document.getElementById('status').textContent + document.getElementById('scStatus')?.textContent)")), what, 240000 * SLACK).catch(() => {});
      await settled();
    };
    const red = () => read("(() => { const e = document.getElementById('errors') || document.querySelector('.error'); return e && e.offsetParent !== null ? e.textContent.slice(0, 200) : null; })()");
    const info = () => read("JSON.stringify({ status: document.getElementById('status').textContent, name: document.getElementById('projectName').textContent, setups: document.querySelectorAll('#tree .tree-setup').length, title: document.title })").then((x) => JSON.parse(x));
    // the first thing a person does: File > New project
    await click("#menuFile > summary");
    await sleep(200);
    await click("#projectNew");
    await settled();
    const n0 = await info();
    await shot("new_project_clicked");
    check("File > New project (the engine loaded): an empty, untitled project, no setups, no red error", /New project/.test(n0.status) && n0.name === "untitled" && n0.setups === 0 && !(await red()), JSON.stringify(n0));
    // a SolidCraft design imported through the file chooser, into the new project
    await give("#importStlFile", scFile);
    await ready("the SolidCraft design imported");
    const n1 = await info();
    const part1 = await partDrawn();
    check("a .sc imported as the part of a new project: the part drawn, a setup made, no red error", !!part1 && n1.setups >= 1 && !(await red()), JSON.stringify(n1));
    // a New project, and a .sc dropped on the empty page
    await click("#menuFile > summary");
    await sleep(200);
    await click("#projectNew");
    await settled();
    await dropSc("dropped.sc");
    await ready("the dropped SolidCraft design");
    const n2 = await info();
    check("a .sc dropped on a new project: the part drawn, a setup made, no red error", !!(await partDrawn()) && n2.setups >= 1 && !(await red()), JSON.stringify(n2));
    // another dropped on a project that has a setup: the part replaced, the setup kept
    await dropSc("replacement.sc");
    await ready("the dropped replacement");
    const n3 = await info();
    check("a .sc dropped on a project with a setup replaces its part: still drawn, the setup kept, no red error", !!(await partDrawn()) && n3.setups === n2.setups && !(await red()), JSON.stringify({ n2, n3 }));
    // File > Replace model with a .sc
    await give("#replaceModelFile", scFile);
    await ready("Replace model with a SolidCraft design");
    const n4 = await info();
    check("File > Replace model with a .sc: the part drawn, the setup kept, no red error", !!(await partDrawn()) && n4.setups === n2.setups && !(await red()), JSON.stringify(n4));
    await clean("a new project, then a SolidCraft part");
  }
  // ---------------------------------------------------------------- a new vise setup's work zero
  // (Mar: "WCS should default to lower left top face corner of stock") New project, + Add setup: its
  // work zero there, said in the pane, the triad on it, the G-code from it; it follows the stock;
  // the 4th axis's is the bar's front, and made a vise again it is the corner again
  if (want("a new vise setup's default zero")) {
    const dl = mkdtempSync(join(tmpdir(), "marcam-zero-"));
    await B("Browser.setDownloadBehavior", { behavior: "allow", downloadPath: dl });
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    await click("#menuFile > summary");
    await sleep(200);
    await click("#projectNew");
    await settled();
    const pick = (id, v) => read(`(() => { const s = document.getElementById('${id}'); s.value = '${v}'; s.dispatchEvent(new Event('change', { bubbles: true })); return s.value; })()`);
    const planned = async () => {
      await settled();
      await waitFor(() => read("document.body.dataset.state !== 'busy' && [...document.querySelectorAll('#tree .tree-op:not(.off) .op-state')].every((e) => !/pending|planning/.test(e.dataset.state))"), "planned", 240000 * SLACK).catch(() => {});
      await settled();
    };
    const gcode = async () => {
      for (const f of readdirSync(dl)) rmSync(join(dl, f), { force: true });
      await click("#download");
      const f = await waitFor(() => readdirSync(dl).find((x) => x.endsWith(".nc")), "the .nc file", 30000);
      await sleep(400);
      return readFileSync(join(dl, f), "utf8");
    };
    const words = (g, k) => g.split("\n").filter((l) => /^G[01] /.test(l)).flatMap((l) => [...l.matchAll(new RegExp(`\\b${k}(-?[\\d.]+)`, "g"))].map((m) => +m[1]));
    const mid = (a) => Math.round(50 * (Math.min(...a) + Math.max(...a))) / 100;
    const openSetup = async () => {
      await click("#tree .tree-setup.active [data-act=setup]");
      await waitFor(() => read("!!document.getElementById('wcsPane')"), "the setup's details", 30000);
      await waitFor(() => read("document.getElementById('wcsZero').options.length > (document.querySelectorAll('#wcsPane input').length === 1 ? 1 : 3)"), "the points", 60000);
      await read("(() => { document.getElementById('wcsPane').scrollIntoView({ block: 'center' }); return true; })()");
      await sleep(1200);
    };
    const pane = () => read("({ at: document.getElementById('wcsZero').selectedOptions[0]?.textContent, note: document.getElementById('wcsNote').textContent, fields: document.querySelectorAll('#wcsPane input').length })");
    /** Whether the triad's ball (the white pixels its three arms meet at) is on the dot that says
     *  `re`: the pointer put on it, Pick on. */
    const onDot = async (re, name) => {
      await click("#wcsPick");
      await waitFor(() => read("document.getElementById('wcsPick').getAttribute('aria-pressed') === 'true'"), "picking the work zero", 60000);
      await sleep(800);
      const [x0, y0, w, h] = await viewRect();
      const img = await shot(name);
      const near = (p, c) => p.every((v, i) => Math.abs(v - c[i]) < 14);
      const arms = [[0xe5, 0x48, 0x4d], [0x46, 0xa7, 0x58], [0x3e, 0x8f, 0xff]].map((c) => {
        const pts = [];
        for (let y = y0; y < y0 + h; y++) for (let x = x0; x < x0 + w; x++) if (near(img.at(x, y), c)) pts.push([x, y]);
        return pts;
      });
      let sx = 0, sy = 0, n = 0;
      if (arms.every((a) => a.length > 10))
        for (let y = y0; y < y0 + h; y++)
          for (let x = x0; x < x0 + w; x++)
            if (img.at(x, y).every((v) => v > 232) && arms.every((a) => a.some(([p, q]) => Math.hypot(p - x, q - y) < 14))) (sx += x), (sy += y), n++;
      let says = "";
      if (n) {
        await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: Math.round(sx / n) - 1, y: Math.round(sy / n), buttons: 0 });
        await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: Math.round(sx / n), y: Math.round(sy / n), buttons: 0 });
        await sleep(300);
        says = await read("(() => { const e = document.getElementById('wcsChip'); return e && !e.classList.contains('hidden') ? e.textContent : ''; })()");
      }
      await key("Escape");
      await sleep(400);
      return { n, says, ok: re.test(says) };
    };
    await pick("treeAddKind", "vise");
    await click("#treeAddSetup");
    await settled();
    await pick("treeAddType", "face");
    await click("#treeAdd");
    const lib = await waitFor(() => where("dialog[open] .tp-row"), "the library", 4000).catch(() => null);
    if (lib) await click("dialog[open] .tp-row");
    await planned();
    const g0 = await gcode();
    await openSetup();
    const p0 = await pane();
    const d0 = await onDot(/^Stock top, X- Y- corner$/, "zero_default");
    check("a new vise setup: its work zero is the lower left corner of the stock's top face, said in its details", /^Stock top, lower left corner \(default\)$/.test(p0.at) && /lower left corner \(X-, Y-\) of the stock's top face/.test(p0.note), JSON.stringify(p0));
    check("the triad is on that corner", d0.ok, JSON.stringify(d0));
    const c0 = { x: mid(words(g0, "X")), y: mid(words(g0, "Y")), z: Math.min(...words(g0, "Z")) };
    check("the G-code is from it: the facing about X30 Y20 of the 60 x 40 plate, at its top; said in it", /\(Zero: stock top, X- Y- corner, X0\.000 Y0\.000 Z0\.000/.test(g0) && Math.abs(c0.x - 30) < 4 && Math.abs(c0.y - 20) < 6 && c0.z <= 0 && c0.z > -3, JSON.stringify(c0));
    // the stock resized: the corner, not the place it was
    await read("(() => { document.getElementById('stX').scrollIntoView({ block: 'center' }); return true; })()");
    await sleep(300);
    const at = await where("#stX");
    await S("Input.dispatchMouseEvent", { type: "mousePressed", x: at[0], y: at[1], button: "left", clickCount: 1 });
    await S("Input.dispatchMouseEvent", { type: "mouseReleased", x: at[0], y: at[1], button: "left", clickCount: 1 });
    await key("a", 2);
    for (const c of "80") await type(c);
    await planned();
    const g1 = await gcode();
    await openSetup();
    const p1 = await pane();
    const d1 = await onDot(/^Stock top, X- Y- corner$/, "zero_stock_resized");
    check("the stock made longer: still its corner, the triad and the G-code with it", p1.at === p0.at && p1.note === p0.note && d1.ok && /\(Zero: stock top, X- Y- corner, X-10\.000 Y0\.000 Z0\.000/.test(g1), JSON.stringify({ p1, d1, head: g1.split("\n").slice(0, 4) }));
    // the 4th axis, and back
    await read("(() => { document.getElementById('setupType').scrollIntoView({ block: 'center' }); return true; })()");
    await sleep(300);
    await click("#setupType [data-setkind=rotary]");
    await planned();
    await openSetup();
    const p2 = await pane();
    await shot("zero_rotary");
    check("made a 4th-axis setup: the bar's front, on the rotation axis (said), X only", /^Bar front \(default\)$/.test(p2.at) && /Y0 Z0 stay on the rotation axis/.test(p2.note) && p2.fields === 1, JSON.stringify(p2));
    await read("(() => { document.getElementById('setupType').scrollIntoView({ block: 'center' }); return true; })()");
    await sleep(300);
    await click("#setupType [data-setkind=vise]");
    await planned();
    await openSetup();
    const p3 = await pane();
    check("made a vise again: the stock's corner again", p3.at === p0.at, JSON.stringify(p3));
    // another setup, carrying on from it
    await pick("treeAddKind", "vise");
    await read("(() => { document.getElementById('treeAddSetup').scrollIntoView({ block: 'center' }); return true; })()");
    await sleep(300);
    await click("#treeAddSetup");
    await planned();
    await openSetup();
    const p4 = await pane();
    check("+ Add setup, continuing from the one before: its stock's corner too", p4.at === p0.at, JSON.stringify(p4));
    await clean("a new vise setup's work zero");
  }
  // ---------------------------------------------------------------- a relief from an image
  // (2026-12-27, seen on :8000) the plaque example loaded after the knob: its part, plaque.png, read
  // as an STL said "not an STL file" in red, and its setup's form was never made: the knob's Rotary
  // setup form stayed open under the page, full width, at any window size. Now its Vise setup's
  // form is in its details, the relief's size said, and a change typed in it applies. The relief is
  // made by the engine, so the form waits for it: what happens meanwhile is driven with the engine's
  // meshTriangles held (`callBusy`, a few seconds), so each race is hit every time (each waits until the form is waiting before the next step).
  if (want("the plaque's setup form, a relief from an image")) {
    const form = () => read(`(() => { const vis = ${VISIBLE}; const d = document.getElementById('setupDialog'); const e = document.getElementById('error'); return { error: vis(e) ? e.textContent.trim() : '', open: d.open, inDetails: !!document.getElementById('setupHost')?.contains(d), hidden: getComputedStyle(d).visibility === 'hidden', name: document.getElementById('sdName').value, kind: d.querySelector('input[name=sdKind]:checked')?.value, info: document.getElementById('sdInfo').textContent }; })()`);
    // the part of setup `sid` as the engine places it (its box), the setup's stock and model
    const placed = (sid) => read(`(async () => { const M = window.__marcam; const doc = JSON.parse(document.getElementById('job').value); const s = doc.setups.find((x) => x.id === ${JSON.stringify(sid)}); const r = (await M.engine('meshTriangles', doc, { setup: s.id, max_triangles: 1 }, M.meshesWith())).result; const m = doc.models.find((x) => s.part.includes(x.id) && x.kind === 'mesh'); return { b: r.bounds.map((p) => p.map((v) => Math.round(v * 1000) / 1000)), stock: s.stock, file: m.file, image: !!m.image, translate: m.translate }; })()`);
    const planned = async () => {
      await settled();
      await waitFor(() => read("document.body.dataset.state !== 'busy' && [...document.querySelectorAll('#tree .tree-op:not(.off) .op-state')].every((e) => !/pending|planning/.test(e.dataset.state))"), "planned", 240000 * SLACK).catch(() => {});
      await settled();
    };
    const typeTop = (v) => read(`(() => { const o = document.getElementById('sdOrigin'); o.value = ${JSON.stringify(v)}; o.dispatchEvent(new Event('input', { bubbles: true })); o.dispatchEvent(new Event('change', { bubbles: true })); return true; })()`);
    const fresh = async () => {
      await S("Page.navigate", { url });
      await appUp();
      await sleep(1000);
      await read("(() => { window.confirm = () => true; return true; })()");
      // (the knob first, its setup's form in its details: the one that was left behind; the app starts with a
      // blank project)
      await loadExample(read, "knob");
      await waitFor(() => read("!!document.querySelector('#setupHost #setupDialog[open]')"), "the knob's setup form", 60000 * SLACK);
    };
    const pickExample = (ex) => `(() => { const s = document.getElementById('example'); s.value = '${ex}'; s.dispatchEvent(new Event('change', { bubbles: true })); document.getElementById('loadExample').click(); return true; })()`;
    await fresh();
    await read(pickExample("plaque"));
    await waitFor(() => read("/plaque\\.png/.test(document.getElementById('meshInfo').textContent) && document.querySelectorAll('#tree .tree-op').length >= 3"), "the plaque", 60000 * SLACK);
    await planned();
    const f0 = await form();
    await read("(() => { document.getElementById('setupHost').scrollIntoView({ block: 'center' }); return true; })()");
    await sleep(300);
    await shot("plaque_setup_form");
    check("the plaque loaded: no red error; its Vise setup's form in its details (not the knob's Rotary setup's under the page), the relief's size said", !f0.error && f0.open && f0.inDetails && !f0.hidden && f0.name === "Vise, relief face" && f0.kind === "vise" && /^Part 79\.33 x 59\.33 x 3\.00 mm/.test(f0.info), JSON.stringify(f0));
    // a change typed in the form applies: the relief placed again, its top 1 mm below Z0, in its stock
    await typeTop("1");
    await sleep(1500);
    await planned();
    const f1 = await form();
    const p1 = await placed("vise1");
    const [lo1, hi1] = p1.b;
    const inStock = (p) => p.stock.shape === "box" && [0, 1, 2].every((k) => p.b[0][k] >= p.stock.min[k] - 1e-3 && p.b[1][k] <= p.stock.max[k] + 1e-3);
    const info1 = await read("document.getElementById('meshInfo').textContent");
    check("Top below Z0 typed as 1 in the plaque's form: applied, no red error; the relief placed with its top at Z-1, 79.33 x 59.33 x 3, inside its stock; the part's line names plaque.png with its size", /^plaque\.png \(example\): 79\.33 x 59\.33 x 3\.00 mm/.test(info1) && !f1.error && p1.image && Math.abs(hi1[2] + 1) < 0.01 && Math.abs(hi1[0] - lo1[0] - 79.333) < 0.01 && Math.abs(hi1[1] - lo1[1] - 59.333) < 0.01 && Math.abs(hi1[2] - lo1[2] - 3) < 0.01 && inStock(p1), JSON.stringify({ info1, f1, p1 }));
    await clean("the plaque's setup form");

    // the plaque loaded straight after the plate (both name their setup vise1): its own form, not
    // the plate's left open for a setup of the same name
    await fresh();
    const plateWas = await (async () => {
      await read(pickExample("plate"));
      await waitFor(() => read("/dome\\.stl/.test(document.getElementById('meshInfo').textContent) && !!document.querySelector('#setupHost #setupDialog[open]')"), "the plate", 60000 * SLACK);
      await planned();
      return placed("vise1");
    })();
    await read(pickExample("plaque"));
    await waitFor(() => read("/plaque\\.png/.test(document.getElementById('meshInfo').textContent)"), "the plaque", 60000 * SLACK);
    await planned();
    const g1 = await form();
    check("the plaque loaded after the plate (both have a setup vise1): the plaque's own form, not the plate's", !g1.error && g1.open && g1.inDetails && !g1.hidden && g1.name === "Vise, relief face" && /^Part 79\.33 x 59\.33 x 3\.00 mm/.test(g1.info), JSON.stringify(g1));
    // the plate loaded (its project file read by the engine, held 3 s: the load's window): the
    // plaque's form, moved out of the tree as it is drawn again, is not shown under the page
    // meanwhile; a change typed into it then (as into what is on the screen) is not applied, to
    // the plaque or to the plate (both have a vise1)
    await read("(() => { window.__marcam.callBusy.checkProject = 3000; return true; })()");
    await read(pickExample("plate"));
    await sleep(600);
    const during = await read("(() => { const d = document.getElementById('setupDialog'); const cs = getComputedStyle(d); return { open: d.open, outside: !document.getElementById('tree').contains(d), shown: d.open && cs.display !== 'none' && cs.visibility !== 'hidden', name: document.getElementById('sdName').value, meshInfo: document.getElementById('meshInfo').textContent }; })()");
    // (typed once the plate's project is in, its tree still reading it: the plaque's form, applied
    // then, would land on the plate's vise1)
    await waitFor(() => read("/dome\\.stl/.test(document.getElementById('meshInfo').textContent)"), "the plate's project in", 30000 * SLACK);
    const typedAt = await read("(() => ({ meshInfo: document.getElementById('meshInfo').textContent, form: document.getElementById('sdName').value, tree: document.getElementById('tree').contains(document.getElementById('setupDialog')) }))()");
    await typeTop("2");
    await sleep(3500);
    await read("(() => { window.__marcam.callBusy.checkProject = 0; return true; })()");
    await waitFor(() => read("/dome\\.stl/.test(document.getElementById('meshInfo').textContent) && document.getElementById('sdName').value === 'Vise, top side'"), "the plate after the typed change", 60000 * SLACK).catch(() => {});
    await planned();
    const g2 = await form();
    const q2 = await placed("vise1").catch((e) => ({ error: e.message }));
    check("the plate loading: the plaque's form not shown under the page; a change typed into it then not applied (the plate's part and stock as loaded, its own form), no red error", !(during.outside && during.shown) && !g2.error && g2.open && g2.inDetails && !g2.hidden && g2.name === "Vise, top side" && JSON.stringify(q2) === JSON.stringify(plateWas), JSON.stringify({ during, typedAt, g2, q2, plateWas }));
    // the plate loaded while the plaque's relief is still being made (the knob's form open
    // before): the plate's own form, and nothing of the plaque's written onto the plate
    await read(pickExample("knob"));
    await waitFor(() => read("/^Rotary/.test(document.getElementById('sdName').value) && !!document.querySelector('#setupHost #setupDialog[open]')"), "the knob", 60000 * SLACK);
    await planned();
    await read("(() => { window.__marcam.callBusy.meshTriangles = 4000; return true; })()");
    await read(pickExample("plaque"));
    // (the plaque's setup in its details, its form waiting for the relief: the race is on)
    await waitFor(() => read("/plaque\\.png/.test(document.getElementById('meshInfo').textContent) && window.__marcam.state.tree.setup === 'vise1' && !!document.getElementById('setupHost')?.contains(document.getElementById('setupDialog')) && window.__marcam.project.dialog.held"), "the plaque's form waiting for its relief", 60000 * SLACK);
    await read(pickExample("plate"));
    await waitFor(() => read("/dome\\.stl/.test(document.getElementById('meshInfo').textContent)"), "the plate again", 60000 * SLACK);
    await sleep(6000);
    await read("(() => { window.__marcam.callBusy.meshTriangles = 0; return true; })()");
    await planned();
    const f2 = await form();
    const p2 = await placed("vise1");
    check("the plate loaded while the plaque's relief was made: the plate's own form (Vise, top side, the dome's size), shown, no red error, the plate's part and stock as loaded", !f2.error && f2.open && f2.inDetails && !f2.hidden && f2.name === "Vise, top side" && /^Part 12\.00 x 12\.00 x 4\.00 mm/.test(f2.info) && JSON.stringify(p2) === JSON.stringify(plateWas), JSON.stringify({ f2, p2, plateWas }));
    await clean("the plate after the plaque");

    // two setups, the plate's dome first and the plaque's relief second (a bundle, as File > Save
    // writes it): one setup's form while the other's relief is made; then the relief as the plate
    // setup's part (another setup's, chosen in its form)
    const docs = {};
    for (const ex of ["plate", "plaque"]) {
      await read(pickExample(ex));
      await waitFor(() => read(`/${ex === "plate" ? "dome\\.stl" : "plaque\\.png"}/.test(document.getElementById('meshInfo').textContent)`), ex, 60000 * SLACK);
      await settled();
      docs[ex] = JSON.parse(await read("document.getElementById('job').value"));
    }
    const plateSetup = { ...docs.plate.setups[0], id: "dome1", name: "Dome", operations: [], outputs: [] };
    const reliefSetup = { ...docs.plaque.setups[0], id: "relief1", name: "Relief", operations: [], outputs: [] };
    const two = { ...docs.plate, name: "dome and relief", models: [...docs.plate.models, ...docs.plaque.models], setups: [plateSetup, reliefSetup] };
    const dir = mkdtempSync(join(tmpdir(), "marcam-relief-"));
    const bundle = (name, project) => {
      const file = join(dir, name);
      writeFileSync(file, storedZip([
        ["two.project.json", Buffer.from(JSON.stringify(project))],
        ["dome.stl", readFileSync(join(root, "examples", "plate", "dome.stl"))],
        ["plaque.png", readFileSync(join(root, "examples", "plaque", "plaque.png"))],
      ]));
      return file;
    };
    const openTwo = async (file, first, inPlace, before) => {
      if (!inPlace) await fresh();
      await before?.();
      const doc = await S("DOM.getDocument");
      const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
      await S("DOM.setFileInputFiles", { files: [file], nodeId });
      await waitFor(() => read(`document.querySelectorAll('#tree .tree-setup[data-setup]').length === 2 && document.getElementById('sdName').value === '${first}' && !!document.querySelector('#setupHost #setupDialog[open]')`), `the two setups, the form of ${first}`, 60000 * SLACK);
      await settled();
    };
    const setupClick = (sid) => `document.querySelector('#tree .tree-setup[data-setup="${sid}"] [data-act=setup]').click()`;
    // opened with the engine's meshTriangles held 8 s: the dome's setup (an STL) shows its form at
    // once, not after the relief of the other setup's part is made; then the relief's setup
    // clicked, and the dome's clicked back before the relief is made
    let t0 = 0;
    await openTwo(bundle("dome_and_relief.marcam", two), "Dome", false, async () => {
      await read("(() => { window.__marcam.callBusy.meshTriangles = 8000; return true; })()");
      t0 = Date.now();
    });
    const domeIn = Date.now() - t0;
    await read(`(() => { ${setupClick("relief1")}; return true; })()`);
    await waitFor(() => read("window.__marcam.state.tree.setup === 'relief1'"), "the relief's setup", 10000);
    await sleep(300);
    await read(`(() => { ${setupClick("dome1")}; return true; })()`);
    const backIn = Date.now() - t0;
    await sleep(Math.max(0, 9000 - backIn));
    await read("(() => { window.__marcam.callBusy.meshTriangles = 0; return true; })()");
    await settled();
    check("a project opened with a relief being made: the dome's setup (an STL) shows its form at once (before the relief, held 8 s, is made)", domeIn < 7000, JSON.stringify({ domeIn }));
    const f3 = await form();
    const seen3 = await read(`(() => { const vis = ${VISIBLE}; const n = document.getElementById('sdName'); n.scrollIntoView({ block: 'center' }); return vis(n); })()`);
    check("the relief's setup clicked, then the dome's before the relief was made: the dome's form shown (not left out of sight), no red error", backIn < 8000 && !f3.error && f3.open && f3.inDetails && !f3.hidden && seen3 && f3.name === "Dome", JSON.stringify({ backIn, f3, seen3 }));
    // and the relief's setup's own form, once made
    await read(`(() => { ${setupClick("relief1")}; return true; })()`);
    await waitFor(() => read("document.getElementById('sdName').value === 'Relief'"), "the relief's form", 30000 * SLACK);
    await settled();
    const f4 = await form();
    check("the relief's setup clicked: its own form, the relief's size said, shown", !f4.error && f4.open && f4.inDetails && !f4.hidden && /^Part 79\.33 x 59\.33 x 3\.00 mm/.test(f4.info), JSON.stringify(f4));
    // the dome's setup takes the relief setup's part (chosen in its form), then a Top typed: applied
    // (the relief's setup and model first here: the project's own part file is the image; a setup that
    // holds the project's own part given another's is a fix of its own, STL or image)
    await openTwo(bundle("relief_and_dome.marcam", { ...two, models: [...docs.plaque.models, ...docs.plate.models], setups: [reliefSetup, plateSetup] }), "Relief", true);
    await read(`(() => { ${setupClick("dome1")}; return true; })()`);
    await waitFor(() => read("document.getElementById('sdName').value === 'Dome' && [...document.getElementById('sdModel').options].some((o) => o.value === 'setup:relief1')"), "the dome's form, the relief's part to choose", 30000 * SLACK);
    // first a Top typed for the dome (an STL) in this project whose first part file is the image
    await typeTop("1");
    await sleep(1500);
    await settled();
    const f6 = await form();
    const p6 = await placed("dome1");
    const info6 = await read("document.getElementById('meshInfo').textContent");
    check("the dome's setup (an STL) in a project whose first part is an image: Top typed as 1 applied, no red error, the dome placed 12 x 12 x 4, its top at Z-1; the part's line names dome.stl with its size", /^dome\.stl: 12\.00 x 12\.00 x 4\.00 mm/.test(info6) && !f6.error && !p6.image && Math.abs(p6.b[1][0] - p6.b[0][0] - 12) < 0.01 && Math.abs(p6.b[1][2] - p6.b[0][2] - 4) < 0.01 && Math.abs(p6.b[1][2] + 1) < 0.01 && !/Changing the setup/.test(await read("document.getElementById('status').textContent")), JSON.stringify({ info6, f6, p6 }));
    await waitFor(() => read("document.getElementById('sdName').value === 'Dome' && [...document.getElementById('sdModel').options].some((o) => o.value === 'setup:relief1')"), "the dome's form again", 30000 * SLACK);
    await read("(() => { const s = document.getElementById('sdModel'); s.value = 'setup:relief1'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await sleep(300);
    await typeTop("1");
    await sleep(1500);
    await settled();
    await waitFor(() => read("(() => { const d = JSON.parse(document.getElementById('job').value); const s = d.setups.find((x) => x.id === 'dome1'); return d.models.some((m) => s.part.includes(m.id) && m.file === 'plaque.png'); })()"), "the dome's setup on the relief", 30000 * SLACK).catch(() => {});
    await settled();
    const f5 = await form();
    const p5 = await placed("dome1");
    const [lo5, hi5] = p5.b;
    check("the dome's setup given the relief setup's part in its form: applied with its image (not read as an STL), no red error; the relief placed 79.33 x 59.33 x 3, its top at Z-1", !f5.error && p5.file === "plaque.png" && p5.image && Math.abs(hi5[0] - lo5[0] - 79.333) < 0.01 && Math.abs(hi5[1] - lo5[1] - 59.333) < 0.01 && Math.abs(hi5[2] - lo5[2] - 3) < 0.01 && Math.abs(hi5[2] + 1) < 0.01, JSON.stringify({ f5, p5 }));
    await clean("a relief's setup form, two setups");
  }

  // (2026-12-28) in a project whose part is a relief from an image (the plaque: plaque.png), Fit to
  // part, + Add setup, a setup made independent, File in inches and Import model each read the image
  // as an STL: nothing happened (Fit, Add setup, independent: "not an STL file" in the console),
  // "Scale the part: not an STL file" in red, an import adding to the part stayed on "Importing...",
  // and one replacing it kept the image settings on the STL. Now each takes the relief as the engine
  // makes it (an STL part as before).
  if (want("a relief from an image: fit, add setup, inches, import")) {
    const errOf = () => read(`(() => { const vis = ${VISIBLE}; const e = document.getElementById('error'); return vis(e) ? e.textContent.trim() : ''; })()`);
    const job = async () => JSON.parse(await read("document.getElementById('job').value"));
    // the part of setup `sid` as the engine places it (its box), the setup's stock and model
    const placed = (sid) => read(`(async () => { const M = window.__marcam; const doc = JSON.parse(document.getElementById('job').value); const s = doc.setups.find((x) => x.id === ${JSON.stringify(sid)}); const r = (await M.engine('meshTriangles', doc, { setup: s.id, max_triangles: 1 }, M.meshesWith())).result; const m = doc.models.find((x) => s.part.includes(x.id) && x.kind === 'mesh'); return { b: r.bounds.map((p) => p.map((v) => Math.round(v * 1000) / 1000)), stock: s.stock, file: m?.file, image: m?.image ?? null }; })()`);
    const size = (p) => [0, 1, 2].map((k) => +(p.b[1][k] - p.b[0][k]).toFixed(2));
    const inBox = (p) => p.stock.shape === "box" && [0, 1, 2].every((k) => p.b[0][k] >= p.stock.min[k] - 1e-3 && p.b[1][k] <= p.stock.max[k] + 1e-3);
    const planned = async () => {
      await settled();
      await waitFor(() => read("document.body.dataset.state !== 'busy' && [...document.querySelectorAll('#tree .tree-op:not(.off) .op-state')].every((e) => !/pending|planning/.test(e.dataset.state))"), "planned", 240000 * SLACK).catch(() => {});
      await settled();
    };
    const plaque = async (confirm = true) => {
      await S("Page.navigate", { url });
      await appUp();
      await sleep(1000);
      await read(`(() => { window.confirm = () => ${confirm}; const s = document.getElementById('example'); s.value = 'plaque'; s.dispatchEvent(new Event('change', { bubbles: true })); document.getElementById('loadExample').click(); return true; })()`);
      await waitFor(() => read("/plaque\\.png/.test(document.getElementById('meshInfo').textContent) && document.querySelectorAll('#tree .tree-op').length >= 3"), "the plaque", 60000 * SLACK);
      await planned();
      // (its setup's form made: the relief read once)
      await waitFor(() => read("/^Part 79\\.33/.test(document.getElementById('sdInfo')?.textContent || '')"), "the plaque's setup form", 60000 * SLACK).catch(() => {});
    };
    const pane = async (act) => {
      await waitFor(() => where(`#tree .tree-setup.active [data-act=${act}]`), "the setup row", 60000 * SLACK);
      await click(`#tree .tree-setup.active [data-act=${act}]`);
      await settled();
    };
    // (each action is quick once the relief is made, which loading the plaque did: a wait for one
    // that failed is not stretched by SLACK)
    const QUICK = 45000;
    const importStl = async (file) => {
      const doc = await S("DOM.getDocument");
      const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#importStlFile" });
      await S("DOM.setFileInputFiles", { files: [file], nodeId });
    };

    // Fit to part, in the relief's Stock: the 90 x 90 x 15 block fitted round the relief (2 mm round it)
    await plaque();
    await pane("stock");
    await waitFor(() => where("#stFit"), "Fit to part", 30000);
    await click("#stFit");
    await sleep(1500);
    await planned();
    const p1 = await placed("vise1");
    const st1 = [0, 1, 2].map((k) => +(p1.stock.max[k] - p1.stock.min[k]).toFixed(2));
    const e1 = await errOf();
    check("the plaque's Fit to part: the stock fitted round the relief (83.33 x 63.33, the relief inside it), no red error", !e1 && Math.abs(st1[0] - 83.33) < 0.02 && Math.abs(st1[1] - 63.33) < 0.02 && inBox(p1) && p1.image, JSON.stringify({ st1, p1, e1 }));

    // + Add setup (3-axis, independent): a second setup on the relief, its own block round it
    // (independent: a setup continuing from the plaque's starts from its cut result, slow to make
    // in software GL and beside the point here)
    await read("(() => { const k = document.getElementById('treeAddKind'); k.value = 'vise'; const f = document.getElementById('treeAddFrom'); if (f) f.value = 'own'; return true; })()");
    await click("#treeAddSetup");
    await waitFor(() => read("JSON.parse(document.getElementById('job').value).setups.length === 2"), "the second setup", QUICK).catch(() => {});
    await planned();
    const d2 = await job();
    const e2 = await errOf();
    const s2 = d2.setups[1];
    const p2 = s2 ? await placed(s2.id).catch((e) => ({ err: String(e) })) : null;
    check("the plaque's + Add setup (independent): a second setup, its part the relief (with its image) inside its own block, no red error", !e2 && d2.setups.length === 2 && s2.stock?.shape === "box" && p2?.file === "plaque.png" && !!p2?.image && Math.abs(size(p2)[0] - 79.33) < 0.02 && inBox(p2), JSON.stringify({ e2, setups: d2.setups.map((s) => [s.id, s.stock, s.part]), p2 }));

    await shot("plaque_fit_add");
    await clean("a relief from an image: fit, add setup");

    // a second setup continuing from the relief's (written into the plaque's project as an edit, as
    // a project file may hold it; not by + Add setup), made independent: its own block, fitted round
    // its own part (the relief, taken from the setup before)
    await plaque();
    // (the plaque's operations off: the setup's start, the plaque's cut result, is then its block)
    await read(`(async () => { await window.__marcam.tree.edit((doc) => { for (const o of doc.setups[0].operations) o.enabled = false; doc.setups.push({ id: "setup2", name: "Setup 2", kind: "vise", stock: { shape: "from_previous" }, holding: { kind: "vise" }, clearance: 3, part: [], spindle_rpm: 12000, operations: [], outputs: [] }); return "a second setup"; }); return true; })()`);
    await waitFor(() => read("document.querySelectorAll('#tree .tree-setup[data-setup]').length === 2"), "the two setups", QUICK);
    await settled();
    await read(`(() => { document.querySelector('#tree .tree-setup[data-setup="setup2"] [data-act=setup]').click(); return true; })()`);
    await waitFor(() => read("window.__marcam.state.tree.setup === 'setup2'"), "the second setup", 10000);
    await settled();
    // (Starts, in the setup's details)
    await waitFor(() => where("#stSource"), "where it starts", 30000);
    await read("(() => { const s = document.getElementById('stSource'); s.value = 'own'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await waitFor(async () => (await job()).setups[1].stock?.shape !== "from_previous", "independent", QUICK).catch(() => {});
    await settled();
    const p3 = await placed("setup2").catch((e) => ({ err: String(e) }));
    const e3 = await errOf();
    const st3 = p3.stock?.shape === "box" ? [0, 1, 2].map((k) => +(p3.stock.max[k] - p3.stock.min[k]).toFixed(2)) : null;
    check("a second setup on the relief made independent: its own block fitted round the relief (83.33 x 63.33, the relief inside it), no red error", !e3 && !p3.err && p3.file === "plaque.png" && !!p3.image && Math.abs(st3?.[0] - 83.33) < 0.02 && Math.abs(st3?.[1] - 63.33) < 0.02 && inBox(p3), JSON.stringify({ e3, p3, st3 }));
    await shot("plaque_independent");
    await clean("a relief from an image: a setup made independent");

    // File in inches (x25.4): the relief 25.4 times bigger, from the same image; with a second setup
    // added on the relief (its model a copy, the same file and image), as an STL's file written again
    // makes every setup's part bigger, both are (one model alone made bigger, the other not, was a
    // part 25.4 times smaller in setup 2 than an STL's)
    const widths = async () => (await job()).models.filter((m) => m.file === "plaque.png").map((m) => [m.id, m.image?.width]);
    await plaque();
    await read("(() => { const k = document.getElementById('treeAddKind'); k.value = 'vise'; const f = document.getElementById('treeAddFrom'); if (f) f.value = 'own'; return true; })()");
    await click("#treeAddSetup");
    await waitFor(() => read("JSON.parse(document.getElementById('job').value).setups.length === 2"), "the second setup", QUICK).catch(() => {});
    await settled();
    await read(`(() => { document.querySelector('#tree .tree-setup[data-setup="vise1"] [data-act=setup]').click(); return true; })()`);
    await waitFor(() => read("window.__marcam.state.tree.setup === 'vise1'"), "the plaque's setup", 10000).catch(() => {});
    await settled();
    await pane("part");
    await waitFor(() => where("#ptInch"), "the Part pane", 30000);
    const w0 = await widths();
    await click("#ptInch");
    await waitFor(async () => (await job()).models[0].image?.width > 100 || !!(await errOf()), "the part scaled", QUICK).catch(() => {});
    await planned();
    const p4 = await placed("vise1");
    const e4 = await errOf();
    const z4 = size(p4);
    // (a plan of the 2 m relief may say an operation is set too fine for it: the plaque's own, kept)
    check("the plaque's File in inches: the relief 25.4 times bigger (2015.07 x 1507.07 x 76.2 mm), still from plaque.png, no error but the plan's", !/Scale the part|not an STL/.test(e4) && p4.file === "plaque.png" && p4.image?.width === 2032 && p4.image?.height === 1524 && Math.abs(z4[0] - 2015.07) < 0.05 && Math.abs(z4[1] - 1507.07) < 0.05 && Math.abs(z4[2] - 76.2) < 0.01, JSON.stringify({ e4, z4, p4 }));
    const w1 = await widths();
    const q4 = await placed("setup2").catch((e) => ({ err: String(e) }));
    check("the plaque's File in inches with a second setup on the relief: both setups' relief 25.4 times bigger (each model of plaque.png 2032 wide; setup 2's placed 2015.07 x 1507.07 x 76.2), as an STL's would be", w0.length === 2 && w0.every(([, w]) => w === 80) && w1.length === 2 && w1.every(([, w]) => w === 2032) && !q4.err && Math.abs(size(q4)[0] - 2015.07) < 0.05 && Math.abs(size(q4)[2] - 76.2) < 0.01, JSON.stringify({ w0, w1, q4 }));
    await key("z", 2);
    await sleep(2500);
    await settled();
    const p4u = await placed("vise1");
    const w2 = await widths();
    check("the plaque's File in inches undone (Ctrl+Z): the relief as before (79.33 x 59.33 x 3), in both setups", p4u.image?.width === 80 && Math.abs(size(p4u)[0] - 79.33) < 0.02 && Math.abs(size(p4u)[2] - 3) < 0.01 && w2.length === 2 && w2.every(([, w]) => w === 80), JSON.stringify({ p4u, w2 }));
    await key("y", 2);
    await sleep(2500);
    await settled();
    const p4r = await placed("vise1");
    const q4r = await placed("setup2").catch((e) => ({ err: String(e) }));
    const w3 = await widths();
    check("the plaque's File in inches redone (Ctrl+Y): both setups' relief 25.4 times bigger again", w3.length === 2 && w3.every(([, w]) => w === 2032) && Math.abs(size(p4r)[0] - 2015.07) < 0.05 && !q4r.err && Math.abs(size(q4r)[0] - 2015.07) < 0.05, JSON.stringify({ w3, p4r, q4r }));
    // (undone again for the checks of the page after it: the plan's own error on the 2 m relief gone)
    await key("z", 2);
    await sleep(2500);
    await settled();
    await clean("a relief from an image: File in inches");

    // Import model into the plaque, Cancel to the question: the dome added to the relief (one STL of
    // both: the relief's triangles as the engine made them and the dome's, the part as tall as the dome)
    const domeFile = join(root, "examples", "plate", "dome.stl");
    const domeTris = readFileSync(domeFile).readUInt32LE(80);
    await plaque(false);
    const reliefTris = await read("(async () => { const d = JSON.parse(document.getElementById('job').value); const m = d.models.find((x) => x.file === 'plaque.png'); return (await window.__marcam.project.modelTris(d, m)).length / 9; })()");
    await importStl(domeFile);
    await waitFor(async () => (await job()).models.some((m) => m.file === "dome.stl") || !!(await errOf()), "the import", QUICK).catch(() => {});
    await planned();
    const d5 = await job();
    const p5 = await placed("vise1");
    const e5 = await errOf();
    const status5 = await read("document.getElementById('status').textContent");
    const merged5 = await read("(() => { const b = window.__marcam.meshFor('dome.stl'); return b ? new DataView(b.buffer, b.byteOffset, b.byteLength).getUint32(80, true) : 0; })()");
    check("Import model into the plaque, added to the part (Cancel): one STL of the relief and the dome (the relief's triangles and the dome's, 79.33 x 59.33 by the relief, 4 high by the dome), no image settings, no red error, not left importing", !e5 && !/Importing/.test(status5) && d5.models.filter((m) => m.kind === "mesh").every((m) => m.file === "dome.stl" && !m.image) && !p5.image && reliefTris > 0 && merged5 === reliefTris + domeTris && Math.abs(size(p5)[0] - 79.33) < 0.02 && Math.abs(size(p5)[1] - 59.33) < 0.02 && Math.abs(size(p5)[2] - 4) < 0.01, JSON.stringify({ e5, status5, reliefTris, domeTris, merged5, models: d5.models, p5 }));
    await clean("a relief from an image: import, added to it");

    // Import model into the plaque, OK: the dome in place of the relief, planned
    await plaque(true);
    await importStl(domeFile);
    await waitFor(async () => (await job()).models.some((m) => m.file === "dome.stl") || !!(await errOf()), "the import", QUICK).catch(() => {});
    await planned();
    const d6 = await job();
    const p6 = await placed("vise1").catch((e) => ({ err: String(e) }));
    const e6 = await errOf();
    check("Import model into the plaque, in place of it (OK): the dome (12 x 12 x 4) as the part, no image settings left on it, planned, no red error", !e6 && !p6.err && d6.models.filter((m) => m.kind === "mesh").every((m) => m.file === "dome.stl" && !m.image) && Math.abs(size(p6)[0] - 12) < 0.02 && Math.abs(size(p6)[2] - 4) < 0.01, JSON.stringify({ e6, models: d6.models, p6 }));
    await clean("a relief from an image: import in place of it");
  }

  // (2026-12-29) a second setup on the plaque switched by its Starts to independent while the relief it is
  // fitted round was still being made, another edit of the person's landing meanwhile (an NC export
  // written, a rename): the switch was dropped, silently (the select back on "continues", no word).
  // Now it is made again on the project as it is then, as the setup's form is. The relief's making is
  // held by the page's `callBusy` knob (the worker holds the call before it runs), the other edit made
  // while it waits (the check says it landed while the relief was still being made, else it proves nothing)
  if (want("a relief waited for, the project changed meanwhile")) {
    const job = async () => JSON.parse(await read("document.getElementById('job').value"));
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    // (the page's own confirm put back at the end)
    await read("(() => { window.__confirm0 = window.confirm; window.confirm = () => true; const s = document.getElementById('example'); s.value = 'plaque'; s.dispatchEvent(new Event('change', { bubbles: true })); document.getElementById('loadExample').click(); return true; })()");
    await waitFor(() => read("/plaque\\.png/.test(document.getElementById('meshInfo').textContent) && document.querySelectorAll('#tree .tree-op').length >= 3"), "the plaque", 60000 * SLACK);
    await settled();
    // (the plaque's operations off, a second setup continuing from it, as a project file may hold it)
    await read(`(async () => { await window.__marcam.tree.edit((doc) => { for (const o of doc.setups[0].operations) o.enabled = false; doc.setups.push({ id: "setup2", name: "Setup 2", kind: "vise", stock: { shape: "from_previous" }, holding: { kind: "vise" }, clearance: 3, part: [], spindle_rpm: 12000, operations: [], outputs: [] }); return "a second setup"; }); return true; })()`);
    await waitFor(() => read("document.querySelectorAll('#tree .tree-setup[data-setup]').length === 2"), "the two setups", 45000);
    await settled();
    await read(`(() => { document.querySelector('#tree .tree-setup[data-setup="setup2"] [data-act=setup]').click(); return true; })()`);
    await waitFor(() => read("window.__marcam.state.tree.setup === 'setup2'"), "the second setup", 10000);
    await settled();
    await waitFor(() => where("#stSource"), "where it starts", 30000);
    // the relief made anew (3.5 deep, not made before) and its making held 12 s
    await read("(() => { window.__marcam.callBusy.meshTriangles = 12000; return true; })()");
    await read(`(async () => { await window.__marcam.tree.edit((doc) => { doc.models[0].image.depth = 3.5; return "deeper"; }); return true; })()`);
    await sleep(2000);
    await waitFor(() => where("#stSource"), "where it starts", 30000);
    // Starts: independent, in the setup's details
    await read("(() => { const s = document.getElementById('stSource'); s.value = 'own'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await waitFor(() => read("window.__marcam.inFlight().some((p) => p.cmd === 'meshTriangles')"), "the relief being made", 20000).catch(() => {});
    await sleep(1500);
    // the person's other edit, while the relief is still being made: setup 1 renamed
    const during = await read(`(async () => { const M = window.__marcam; M.callBusy.meshTriangles = 0; const was = M.inFlight().some((p) => p.cmd === 'meshTriangles'); await M.tree.edit((doc) => { doc.setups[0].name = "Plaque face"; return "renamed"; }); return { was, still: M.inFlight().some((p) => p.cmd === 'meshTriangles') }; })()`);
    await waitFor(() => read("!window.__marcam.inFlight().some((p) => p.cmd === 'meshTriangles')"), "the relief made", 60000 * SLACK).catch(() => {});
    await waitFor(async () => (await job()).setups[1].stock?.shape !== "from_previous", "independent", 30000).catch(() => {});
    await settled();
    const d = await job();
    const s2 = d.setups[1];
    const box = s2.stock?.shape === "box" ? [0, 1, 2].map((k) => +(s2.stock.max[k] - s2.stock.min[k]).toFixed(2)) : null;
    const sel = await read("document.getElementById('stSource')?.value ?? null");
    const err = await read(`(() => { const vis = ${VISIBLE}; const e = document.getElementById('error'); return vis(e) ? e.textContent.trim() : ''; })()`);
    check("the plaque's setup 2 made independent while its relief was being made, setup 1 renamed meanwhile: both kept (its own block fitted round the 3.5 deep relief, 83.33 x 63.33; Starts says independent; the rename in), no red error", during.was && during.still && !err && box && Math.abs(box[0] - 83.33) < 0.02 && Math.abs(box[1] - 63.33) < 0.02 && sel === "own" && d.setups[0].name === "Plaque face" && d.models.some((m) => m.id === s2.part[0] && m.image?.depth === 3.5), JSON.stringify({ during, box, sel, err, s2, name1: d.setups[0].name }));
    await shot("plaque_relief_wait");
    await read("(() => { window.__marcam.callBusy.meshTriangles = 0; window.confirm = window.__confirm0; return true; })()");
    await clean("a relief waited for, the project changed meanwhile");
  }

  // (2026-12-29) File in inches on the plaque with a second setup whose model of plaque.png was typed by
  // hand in the project's JSON with only its sizes, in another order (the engine fills in invert, wrap
  // and max_pixels: the same relief): only the plaque's own relief was made bigger, setup 2's stayed
  // 80 wide (the models were matched by their JSON text). Now both are, each keeping its own keys
  if (want("a relief typed by hand, in inches")) {
    const job = async () => JSON.parse(await read("document.getElementById('job').value"));
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    // (the page's own confirm put back at the end)
    await read("(() => { window.__confirm0 = window.confirm; window.confirm = () => true; const s = document.getElementById('example'); s.value = 'plaque'; s.dispatchEvent(new Event('change', { bubbles: true })); document.getElementById('loadExample').click(); return true; })()");
    await waitFor(() => read("/plaque\\.png/.test(document.getElementById('meshInfo').textContent) && document.querySelectorAll('#tree .tree-op').length >= 3"), "the plaque", 60000 * SLACK);
    await settled();
    // typed into the project's JSON: the plaque's operations off (a 2 m relief is slow to plan and beside
    // the point), a second setup on plaque.png, its image only its sizes
    await read(`(() => { const t = document.getElementById('job'); const j = JSON.parse(t.value); for (const o of j.setups[0].operations) o.enabled = false; const im = j.models.find((m) => m.file === 'plaque.png').image; j.models.push({ id: 'typed_part', kind: 'mesh', file: 'plaque.png', image: { height: im.height, width: im.width, depth: im.depth, base: im.base } }); j.setups.push({ id: 'setup2', name: 'Setup 2', kind: 'vise', stock: { shape: 'box', min: [-50, -50, -20], max: [50, 50, 0] }, holding: { kind: 'vise' }, clearance: 3, part: ['typed_part'], spindle_rpm: 12000, operations: [], outputs: [] }); t.value = JSON.stringify(j, null, 2); t.dispatchEvent(new Event('input', { bubbles: true })); t.dispatchEvent(new Event('change', { bubbles: true })); return true; })()`);
    await waitFor(() => read("document.querySelectorAll('#tree .tree-setup[data-setup]').length === 2"), "the two setups", 45000);
    await settled();
    const typed0 = (await job()).models.find((m) => m.id === "typed_part")?.image;
    await read(`(() => { document.querySelector('#tree .tree-setup[data-setup="vise1"] [data-act=setup]').click(); return true; })()`);
    await waitFor(() => read("window.__marcam.state.tree.setup === 'vise1'"), "the plaque's setup", 10000).catch(() => {});
    await settled();
    await waitFor(() => where("#tree .tree-setup.active [data-act=part]"), "the setup row", 60000 * SLACK);
    await click("#tree .tree-setup.active [data-act=part]");
    await settled();
    // File in inches, in the plaque's Part
    await waitFor(() => where("#ptInch"), "the Part pane", 30000);
    await click("#ptInch");
    await waitFor(async () => (await job()).models[0].image?.width > 100, "the part scaled", 45000).catch(() => {});
    await settled();
    const d = await job();
    const own = d.models.find((m) => m.id !== "typed_part" && m.file === "plaque.png")?.image;
    const typed = d.models.find((m) => m.id === "typed_part")?.image;
    const err = await read(`(() => { const vis = ${VISIBLE}; const e = document.getElementById('error'); return vis(e) ? e.textContent.trim() : ''; })()`);
    check("the plaque's File in inches, a second setup's model of plaque.png typed by hand with only its sizes: both reliefs 25.4 times bigger (2032 x 1524 x 76.2, base -101.6), the typed one keeping its own keys, no red error", !err && typed0?.width === 80 && Object.keys(typed0).length === 4 && own?.width === 2032 && JSON.stringify(typed) === JSON.stringify({ height: 1524, width: 2032, depth: 76.2, base: -101.6 }), JSON.stringify({ err, typed0, own, typed }));
    await shot("plaque_typed_inches");
    await read("(() => { window.confirm = window.__confirm0; return true; })()");
    await clean("a relief typed by hand, in inches");
  }

  // ---------------------------------------------------------------- each part file its own bytes
  // (Save wrote the first part's bytes as dome.stl and lost the dome; the plan and the G-code of the dome's setup were
  // the first part's) a bundle with an STL as its first part (vise1) and the dome as setup2's own: vise1 given setup2's
  // part in its form, an edit then undone (the page's part files given the engine again): setup2's part is still the
  // dome, and a Save keeps dome.stl's bytes
  if (want("each part file its own bytes")) {
    const dl = mkdtempSync(join(tmpdir(), "marcam-partfiles-"));
    await B("Browser.setDownloadBehavior", { behavior: "allow", downloadPath: dl });
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; const s = document.getElementById('example'); s.value = 'plate'; s.dispatchEvent(new Event('change', { bubbles: true })); document.getElementById('loadExample').click(); return true; })()");
    await waitFor(() => read("/dome\\.stl/.test(document.getElementById('meshInfo').textContent) && document.querySelectorAll('#tree .tree-op').length >= 1"), "the plate", 60000 * SLACK);
    await settled();
    const plate = JSON.parse(await read("document.getElementById('job').value"));
    // (a 10 x 10 x 2 block, as a binary STL: not the dome's 12 x 12 x 4)
    const block = (() => {
      const v = [[0, 0, 0], [10, 0, 0], [10, 10, 0], [0, 10, 0], [0, 0, 2], [10, 0, 2], [10, 10, 2], [0, 10, 2]];
      const f = [[0, 2, 1], [0, 3, 2], [4, 5, 6], [4, 6, 7], [0, 1, 5], [0, 5, 4], [1, 2, 6], [1, 6, 5], [2, 3, 7], [2, 7, 6], [3, 0, 4], [3, 4, 7]];
      const b = Buffer.alloc(84 + 50 * f.length);
      b.writeUInt32LE(f.length, 80);
      f.forEach((t, i) => t.forEach((k, j) => v[k].forEach((x, c) => b.writeFloatLE(x - (c < 2 ? 5 : 0), 84 + 50 * i + 12 + 12 * j + 4 * c))));
      return b;
    })();
    const dome = readFileSync(join(root, "examples", "plate", "dome.stl"));
    const m0 = plate.models.find((m) => m.kind === "mesh");
    const project = {
      ...plate,
      name: "block and dome",
      models: [{ ...m0, id: "part", name: "block.stl", file: "block.stl" }, { ...m0, id: "setup2_part" }],
      setups: [{ ...plate.setups[0], id: "vise1", name: "Block", part: ["part"], operations: [], outputs: [] }, { ...plate.setups[0], id: "setup2", name: "Dome", part: ["setup2_part"], operations: [], outputs: [] }],
    };
    const file = join(mkdtempSync(join(tmpdir(), "marcam-partfiles-in-")), "block_and_dome.marcam");
    writeFileSync(file, storedZip([["block_and_dome.project.json", Buffer.from(JSON.stringify(project))], ["block.stl", block], ["dome.stl", dome]]));
    const doc = await S("DOM.getDocument");
    const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
    await S("DOM.setFileInputFiles", { files: [file], nodeId });
    await waitFor(() => read("document.querySelectorAll('#tree .tree-setup[data-setup]').length === 2 && /block\\.stl/.test(document.getElementById('meshInfo').textContent)"), "the block and the dome", 60000 * SLACK);
    await settled();
    /** Setup `sid`'s part as the engine places it, its size (sorted, mm). */
    const size = (sid) => read(`(async () => { const M = window.__marcam; const doc = JSON.parse(document.getElementById('job').value); const b = (await M.engine('meshTriangles', doc, { setup: '${sid}', max_triangles: 1 }, M.meshesWith())).result.bounds; return [0, 1, 2].map((k) => Math.round((b[1][k] - b[0][k]) * 100) / 100).sort((p, q) => p - q).join(' x '); })()`);
    const opened = [await size("vise1"), await size("setup2")];
    check("a bundle opened, a block (STL) as vise1's part and the dome as setup2's: each placed with its own size", opened[0] === "2 x 10 x 10" && opened[1] === "4 x 12 x 12", JSON.stringify(opened));
    // vise1's form: its part as setup2's
    await read(`(() => { document.querySelector('#tree .tree-setup[data-setup="vise1"] [data-act=setup]').click(); return true; })()`);
    await waitFor(() => read("document.getElementById('sdName').value === 'Block' && [...document.getElementById('sdModel').options].some((o) => o.value === 'setup:setup2')"), "vise1's form, setup2's part to choose", 30000 * SLACK);
    await read("(() => { const s = document.getElementById('sdModel'); s.value = 'setup:setup2'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await sleep(300);
    await read("(() => { const o = document.getElementById('sdOrigin'); o.value = '1'; o.dispatchEvent(new Event('input', { bubbles: true })); o.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await waitFor(() => read("(() => { const d = JSON.parse(document.getElementById('job').value); return d.models.find((m) => d.setups[0].part.includes(m.id))?.file === 'dome.stl'; })()"), "vise1 on setup2's part", 30000 * SLACK).catch(() => {});
    await settled();
    // an edit (the project's name, typed in its JSON) and Edit > Undo: the page's part files given the engine again
    await read("(() => { const t = document.getElementById('job'); const j = JSON.parse(t.value); j.name = 'block and dome, edited'; t.value = JSON.stringify(j, null, 2); t.dispatchEvent(new Event('input', { bubbles: true })); return true; })()");
    await sleep(1500);
    await read("document.getElementById('menuUndo').click(); true");
    await waitFor(() => read("JSON.parse(document.getElementById('job').value).name === 'block and dome'"), "the edit undone", 30000 * SLACK).catch(() => {});
    await settled();
    const after = { vise1: await size("vise1"), setup2: await size("setup2"), info: await read("document.getElementById('meshInfo').textContent"), error: await read("document.getElementById('error').textContent.trim()") };
    await shot("part_files_own_bytes");
    check("vise1 given setup2's part in its form, an edit undone: both setups placed on the dome (12 x 12 x 4), not the block; no red error", after.vise1 === "4 x 12 x 12" && after.setup2 === "4 x 12 x 12" && !after.error, JSON.stringify(after));
    // Save: the bundle's dome.stl is the dome's bytes (read back by the engine)
    for (const f of readdirSync(dl)) rmSync(join(dl, f), { force: true });
    await read("(() => { window.prompt = () => 'block_and_dome_saved.marcam'; document.getElementById('projectSave').click(); return true; })()");
    const saved = await waitFor(() => readdirSync(dl).find((x) => /\.marcam$/.test(x)), "the saved project", 60000);
    await sleep(500);
    const back = await read(`(async () => { const b = Uint8Array.from(atob("${readFileSync(join(dl, saved)).toString("base64")}"), (c) => c.charCodeAt(0)); const { result } = await window.__marcam.engine("bundleRead", b); return result.files.filter((f) => /\.stl$/.test(f.name)).map((f) => [f.name, f.bytes]); })()`);
    const domeSaved = back.find(([n]) => n === "dome.stl")?.[1];
    check("Save after that: the bundle's dome.stl is the dome's own bytes (not the block's), once", domeSaved === dome.toString("base64") && back.filter(([n]) => n === "dome.stl").length === 1, JSON.stringify(back.map(([n, b]) => [n, b.length])));
    await clean("each part file its own bytes");
  }

  // ---------------------------------------------------------------- a STEP part kept beside another, saved and opened
  // (opened again, red "box.step: not a STEP file (no ISO-10303-21 header)": a STEP first part kept beside the dome was
  // saved as its STL under its .step name) a bundle with a STEP as vise1's and setup3's part and the dome as setup2's:
  // vise1 given setup2's part, saved, opened; vise1 given setup3's (the STEP), saved, opened: read as the STEP it is
  if (want("a STEP part kept beside another, saved and opened") && existsSync(join(root, "web", "pkg", "marcam_step.wasm"))) {
    const dl = mkdtempSync(join(tmpdir(), "marcam-steppart-"));
    await B("Browser.setDownloadBehavior", { behavior: "allow", downloadPath: dl });
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; const s = document.getElementById('example'); s.value = 'plate'; s.dispatchEvent(new Event('change', { bubbles: true })); document.getElementById('loadExample').click(); return true; })()");
    await waitFor(() => read("/dome\\.stl/.test(document.getElementById('meshInfo').textContent) && document.querySelectorAll('#tree .tree-op').length >= 1"), "the plate", 60000 * SLACK);
    await settled();
    const plate = JSON.parse(await read("document.getElementById('job').value"));
    const m0 = plate.models.find((m) => m.kind === "mesh"), s0 = plate.setups[0];
    const project = {
      ...plate, name: "step and dome",
      models: [{ ...m0, id: "part", name: "box.step", file: "box.step" }, { ...m0, id: "setup2_part" }, { ...m0, id: "setup3_part", name: "box.step", file: "box.step" }],
      setups: [["vise1", "Box"], ["setup2", "Dome"], ["setup3", "Box again"]].map(([id, name], k) => ({ ...s0, id, name, part: [["part", "setup2_part", "setup3_part"][k]], operations: [], outputs: [] })),
    };
    const file = join(mkdtempSync(join(tmpdir(), "marcam-steppart-in-")), "step_and_dome.marcam");
    writeFileSync(file, storedZip([["step_and_dome.project.json", Buffer.from(JSON.stringify(project))], ["box.step", readFileSync(join(root, "tests", "fixtures", "step", "box_with_hole.step"))], ["dome.stl", readFileSync(join(root, "examples", "plate", "dome.stl"))]]));
    const openIt = async (path, what) => {
      const doc = await S("DOM.getDocument");
      const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
      await S("DOM.setFileInputFiles", { files: [path], nodeId });
      await waitFor(() => read("document.querySelectorAll('#tree .tree-setup[data-setup]').length === 3 && /^Open/.test(document.getElementById('status').textContent) && document.body.dataset.state !== 'busy'"), what, 60000 * SLACK).catch(() => {});
      await settled();
    };
    // vise1's form: its part as `other`'s
    const asSetup = async (other) => {
      await read(`(() => { document.querySelector('#tree .tree-setup[data-setup="vise1"] [data-act=setup]').click(); return true; })()`);
      await waitFor(() => read(`document.getElementById('setupDialog').open && [...document.getElementById('sdModel').options].some((o) => o.value === 'setup:${other}')`), "vise1's form", 30000 * SLACK);
      await read(`(() => { const s = document.getElementById('sdModel'); s.value = 'setup:${other}'; s.dispatchEvent(new Event('change', { bubbles: true })); document.getElementById('sdOk').click(); return true; })()`);
      await settled();
    };
    /** File > Save: the saved file, and the first characters of its box.step (a STEP's "ISO-10303-21"). */
    const saveIt = async (name) => {
      for (const f of readdirSync(dl)) rmSync(join(dl, f), { force: true });
      await read(`(() => { window.prompt = () => '${name}'; document.getElementById('projectSave').click(); return true; })()`);
      const saved = await waitFor(() => readdirSync(dl).find((x) => /\.marcam$/.test(x)), "the saved project", 60000);
      await sleep(500);
      const path = join(dl, saved);
      const head = zipEntries(readFileSync(path)).get("box.step")?.subarray(0, 12).toString("latin1") ?? null;
      return { path, head };
    };
    const look = () => read("({ error: document.getElementById('error').textContent.trim(), info: document.getElementById('meshInfo').textContent.trim().slice(0, 80), file: window.__marcam.state.meshFile })");
    await openIt(file, "the STEP and the dome");
    const opened = await look();
    await asSetup("setup2");
    const save1 = await saveIt("step_beside_dome.marcam");
    const kept = join(mkdtempSync(join(tmpdir(), "marcam-steppart-1-")), "step_beside_dome.marcam");
    writeFileSync(kept, readFileSync(save1.path));
    await openIt(kept, "saved with the STEP beside the dome");
    const reopened = await look();
    await asSetup("setup3");
    const save2 = await saveIt("step_first_again.marcam");
    await openIt(save2.path, "saved with the STEP first again");
    const again = await look();
    await shot("step_part_kept_beside");
    check("a STEP first part kept beside the dome (vise1 given the dome), saved and opened: box.step saved as the STEP it is, no red error",
      !opened.error && save1.head === "ISO-10303-21" && !reopened.error && reopened.file === "dome.stl", JSON.stringify({ opened, save1: save1.head, reopened }));
    check("then vise1 given setup3's part (the STEP again), saved and opened: read as a STEP, no red \"not a STEP file\"",
      save2.head === "ISO-10303-21" && !again.error && again.file === "box.step" && /STEP/.test(again.info), JSON.stringify({ save2: save2.head, again }));
    await clean("a STEP part kept beside another, saved and opened");
  }

  // ---------------------------------------------------------------- a STEP part in inches, saved and opened
  // (opened again, the part was back at its old size: Save wrote the STEP it was read from, not the part scaled) a bundle
  // with a STEP as its part: the Part pane's File in inches (x25.4), saved and opened: still 25.4 times its size
  if (want("a STEP part in inches, saved and opened") && existsSync(join(root, "web", "pkg", "marcam_step.wasm"))) {
    const dl = mkdtempSync(join(tmpdir(), "marcam-stepinch-"));
    await B("Browser.setDownloadBehavior", { behavior: "allow", downloadPath: dl });
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; const s = document.getElementById('example'); s.value = 'plate'; s.dispatchEvent(new Event('change', { bubbles: true })); document.getElementById('loadExample').click(); return true; })()");
    await waitFor(() => read("/dome\\.stl/.test(document.getElementById('meshInfo').textContent) && document.querySelectorAll('#tree .tree-op').length >= 1"), "the plate", 60000 * SLACK);
    await settled();
    const plate = JSON.parse(await read("document.getElementById('job').value"));
    const m0 = plate.models.find((m) => m.kind === "mesh");
    const project = { ...plate, name: "step in inches", models: [{ ...m0, id: "part", name: "box.step", file: "box.step" }], setups: [{ ...plate.setups[0], id: "vise1", name: "Box", part: ["part"], operations: [], outputs: [] }] };
    const file = join(mkdtempSync(join(tmpdir(), "marcam-stepinch-in-")), "step_in_inches.marcam");
    writeFileSync(file, storedZip([["step_in_inches.project.json", Buffer.from(JSON.stringify(project))], ["box.step", readFileSync(join(root, "tests", "fixtures", "step", "box_with_hole.step"))]]));
    const openIt = async (path, what) => {
      const doc = await S("DOM.getDocument");
      const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
      await S("DOM.setFileInputFiles", { files: [path], nodeId });
      await waitFor(() => read("JSON.parse(document.getElementById('job').value).name === 'step in inches' && /^Open/.test(document.getElementById('status').textContent) && document.body.dataset.state !== 'busy'"), what, 60000 * SLACK).catch(() => {});
      await settled();
    };
    /** vise1's part as the engine places it, its size (sorted, mm). */
    const size = () => read("(async () => { const M = window.__marcam; const doc = JSON.parse(document.getElementById('job').value); const b = (await M.engine('meshTriangles', doc, { setup: 'vise1', max_triangles: 1 }, M.meshesWith())).result.bounds; return [0, 1, 2].map((k) => Math.round((b[1][k] - b[0][k]) * 100) / 100).sort((p, q) => p - q).join(' x '); })()");
    await openIt(file, "the STEP part");
    const before = await size();
    // the Part pane: File in inches
    await waitFor(() => where("#tree .tree-setup.active [data-act=part]"), "the setup row", 60000 * SLACK);
    await click("#tree .tree-setup.active [data-act=part]");
    await waitFor(() => where("#ptInch"), "the Part pane", 30000 * SLACK);
    await click("#ptInch");
    await waitFor(async () => (await size()) !== before, "the part in inches", 120000 * SLACK).catch(() => {});
    await settled();
    const inches = await size();
    for (const f of readdirSync(dl)) rmSync(join(dl, f), { force: true });
    await read("(() => { window.prompt = () => 'step_in_inches_saved.marcam'; document.getElementById('projectSave').click(); return true; })()");
    const saved = await waitFor(() => readdirSync(dl).find((x) => /\.marcam$/.test(x)), "the saved project", 60000);
    await sleep(500);
    const kept = join(mkdtempSync(join(tmpdir(), "marcam-stepinch-1-")), "step_in_inches_saved.marcam");
    writeFileSync(kept, readFileSync(join(dl, saved)));
    await openIt(kept, "the STEP part saved in inches");
    const opened = { size: await size(), error: await read("document.getElementById('error').textContent.trim()") };
    await shot("step_part_in_inches");
    const times = (a, b, k) => a.split(" x ").every((v, i) => Math.abs(k * v - b.split(" x ")[i]) < 0.05);
    check("a STEP part in inches (File in inches, x25.4), saved and opened: still 25.4 times its size, no red error",
      times(before, inches, 25.4) && opened.size === inches && !opened.error, JSON.stringify({ before, inches, opened }));
    await clean("a STEP part in inches, saved and opened");
  }

  // ---------------------------------------------------------------- a setup's STEP that can't be read
  // (Mar, 2026-12-29: "Show a red error when a setup's STEP file can't be read") a bundle whose setup2's own part is a
  // STEP the reader cannot read (an ISO-10303-21 header, then cut short) opened through File > Open: before, nothing
  // was said (its bytes went to the engine as they were); now the red line names the setup and the file. The same
  // bundle with a STEP that reads: no red line. The bad file replaced by a good one (setup2's Part line, Replace
  // model...): the red line gone. Then the bad STEP chosen on the Part line: the same red line, naming setup2.
  if (want("a setup's STEP that can't be read") && existsSync(join(root, "web", "pkg", "marcam_step.wasm"))) {
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.__confirmWas = window.confirm; window.confirm = () => true; return true; })()");
    await read("(() => { const s = document.getElementById('example'); s.value = 'plate'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#loadExample");
    await waitFor(() => read("/dome\\.stl/.test(document.getElementById('meshInfo').textContent) && document.querySelectorAll('#tree .tree-op').length >= 1"), "the plate", 60000 * SLACK);
    await settled();
    const plate = JSON.parse(await read("document.getElementById('job').value"));
    const m0 = plate.models.find((m) => m.kind === "mesh"), s0 = plate.setups[0];
    const goodStep = readFileSync(join(root, "tests", "fixtures", "step", "box_with_hole.step"));
    // (a STEP's header, then cut short in its DATA section)
    const badStep = Buffer.from("ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('cut short'),'2;1');\nFILE_NAME('bad.step','',(''),(''),'','','');\nFILE_SCHEMA(('AUTOMOTIVE_DESIGN'));\nENDSEC;\nDATA;\n#1=CARTESIAN_POINT('',(0.,0.,\n");
    const bundle = (name, step) => {
      const project = {
        ...plate, name: name.replace(/\.marcam$/, ""),
        models: [{ ...m0, id: "part" }, { ...m0, id: "setup2_part", name: "bad.step", file: "bad.step" }],
        setups: [["vise1", "Dome", "part"], ["setup2", "Setup 2", "setup2_part"]].map(([id, n, m]) => ({ ...s0, id, name: n, part: [m], operations: [], outputs: [] })),
      };
      const file = join(mkdtempSync(join(tmpdir(), "marcam-steperr-")), name);
      writeFileSync(file, storedZip([["a_setups_step.project.json", Buffer.from(JSON.stringify(project))], ["dome.stl", readFileSync(join(root, "examples", "plate", "dome.stl"))], ["bad.step", step]]));
      return file;
    };
    // (each bundle its own project name, from its file's: the open waited for is this one, by the name in the top bar,
    // not the last one's; a timeout fails the section)
    const openIt = async (path, what) => {
      const doc = await S("DOM.getDocument");
      const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
      await S("DOM.setFileInputFiles", { files: [path], nodeId });
      const name = path.replace(/^.*[\\/]/, "").replace(/\.marcam$/, "");
      await waitFor(() => read(`document.getElementById('projectName').textContent.trim() === ${JSON.stringify(name)} && document.querySelectorAll('#tree .tree-setup[data-setup]').length === 2 && /^Open/.test(document.getElementById('status').textContent) && document.body.dataset.state !== 'busy'`), what, 60000 * SLACK);
      await settled();
    };
    // the red line as a person sees it: on the screen, what is there under it
    const redLine = () => read(`(() => { const vis = ${VISIBLE}; const e = document.getElementById('error'); return vis(e) ? e.textContent.trim() : ''; })()`);
    const chooseOnPartLine = async (path) => {
      // (setup2 made the setup worked on by a click on its name, then its Part line)
      if (!(await read("!!document.querySelector('#tree .tree-setup.active[data-setup=\"setup2\"]')"))) {
        await click('#tree .tree-setup[data-setup="setup2"] [data-act=setup]');
        await waitFor(() => where('#tree .tree-setup.active[data-setup="setup2"] [data-act=part]'), "setup2 the setup worked on", 30000 * SLACK);
      }
      await click('#tree .tree-setup.active[data-setup="setup2"] [data-act=part]');
      await waitFor(() => where("#ptReplace"), "setup2's Part pane", 30000 * SLACK);
      const chooser = new Promise((resolve) => {
        const t0 = events.length;
        const tick = setInterval(() => {
          const e = events.slice(t0).find((x) => x.method === "Page.fileChooserOpened");
          if (e) {
            clearInterval(tick);
            resolve(e.params);
          }
        }, 50);
      });
      await click("#ptReplace");
      const fc = await Promise.race([chooser, sleep(10000).then(() => null)]);
      if (!fc) throw new Error("no file chooser opened by setup2's Part line");
      await S("DOM.setFileInputFiles", { files: [path], backendNodeId: fc.backendNodeId });
      await sleep(1500);
      await settled();
    };
    const said = /^Setup 2 \(setup2\): bad\.step can't be read as a STEP file: \S/;
    // a STEP that reads: no red line
    await openIt(bundle("a_setups_good_step.marcam", goodStep), "the bundle with a STEP that reads");
    const good = await redLine();
    check("a setup's own STEP that reads, opened: no red line", !good, good);
    // the STEP cut short: the red line names the setup and the file
    await openIt(bundle("a_setups_bad_step.marcam", badStep), "the bundle with a STEP cut short");
    const bad = await redLine();
    await shot("step_setup_unreadable");
    check("a setup's own STEP that can't be read, opened: the red line \"Setup 2 (setup2): bad.step can't be read as a STEP file: ...\"", said.test(bad), bad);
    // replaced by one that reads (setup2's Part line, Replace model...): the red line gone
    const goodFile = join(mkdtempSync(join(tmpdir(), "marcam-steperr-good-")), "box.step");
    writeFileSync(goodFile, goodStep);
    await chooseOnPartLine(goodFile);
    const replaced = await redLine();
    const partLine = await read("document.querySelector('#tree .tree-setup[data-setup=\"setup2\"] [data-act=part]')?.textContent.trim() || ''");
    check("then setup2's part replaced by a STEP that reads (its Part line, Replace model...): the red line gone, the Part line names box", !replaced && /box/i.test(partLine), JSON.stringify({ replaced, partLine }));
    // the STEP cut short chosen on the Part line: the same red line
    const badFile = join(mkdtempSync(join(tmpdir(), "marcam-steperr-bad-")), "bad.step");
    writeFileSync(badFile, badStep);
    await chooseOnPartLine(badFile);
    const chosen = await redLine();
    check("a STEP that can't be read chosen on setup2's Part line: the red line names the setup and the file", said.test(chosen), chosen);
    // another project opened: the red line gone
    await openIt(bundle("a_setups_good_step_again.marcam", goodStep), "the bundle with a STEP that reads, again");
    const after = await redLine();
    check("another project opened after: the red line gone", !after, after);
    await read("(() => { if (window.__confirmWas) window.confirm = window.__confirmWas; delete window.__confirmWas; return true; })()");
    await clean("a setup's STEP that can't be read");
  }
  // ---------------------------------------------------------------- each setup's own machine
  // (Mar's project thread, 2027-01-02) tests/fixtures/two_machines: the first setup on the Makera Z1,
  // the second on LinuxCNC. Each one's file, from the real ⤓, is the engine's G-code for that setup's
  // own machine (the second's was posted for the first's); one chosen in the list is for the setup
  // shown only, and a project opened after starts with its own
  if (want("each setup's own machine")) {
    const file = join(root, "tests", "fixtures", "two_machines.marcam.toml");
    const { load } = await import("../../pkg/marcam.js");
    const cam = await load(readFileSync(join(root, "web", "pkg", "marcam.wasm")));
    const project = cam.checkProject(readFileSync(file, "utf8")).project;
    const byEngine = (setup, machine) => cam.planAndPost(JSON.stringify(project), machine, null, { setup, max_points: 1000 }).exports[0].gcode;
    const Z1 = "makera-z1-4axis", LINUXCNC = "linuxcnc-4axis";
    const dl = mkdtempSync(join(tmpdir(), "marcam-machines-"));
    await B("Browser.setDownloadBehavior", { behavior: "allow", downloadPath: dl });
    const openIt = async () => {
      await S("Page.navigate", { url });
      await appUp();
      await sleep(1000);
      await read("(() => { window.confirm = () => true; return true; })()");
      const doc = await S("DOM.getDocument");
      const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
      await S("DOM.setFileInputFiles", { files: [file], nodeId });
      await waitFor(() => read("document.querySelectorAll('#treeExports .tree-exp').length === 2"), "the project opened", 30000 * SLACK);
      await settled();
    };
    const show = async (id) => {
      await click(`#tree .tree-setup[data-setup="${id}"] > .tree-setuphead .tree-label`);
      await waitFor(() => read(`window.__marcam.state.result?.setupId === '${id}' && window.__marcam.planIdle()`), `setup ${id} planned`, 60000 * SLACK);
      await settled();
    };
    const listed = () => read("document.getElementById('machine').value");
    const choose = async (v) => {
      await read(`(() => { const m = document.getElementById('machine'); m.value = '${v}'; m.dispatchEvent(new Event('change', { bubbles: true })); return true; })()`);
      await sleep(1000);
      await settled();
      await read("document.getElementById('generate').click()");
      await sleep(500);
      await settled();
    };
    /** The setup shown's 1-T1-Pocket, written by its ⤓. */
    const written = async () => {
      for (const f of readdirSync(dl)) rmSync(join(dl, f), { force: true });
      await click("#treeExports .tree-exp[data-export='1-T1-Pocket'] button[data-act=writeexp]");
      const f = await waitFor(() => readdirSync(dl).find((x) => x.endsWith(".nc")), "the .nc file", 30000 * SLACK);
      await sleep(400);
      return readFileSync(join(dl, f), "utf8");
    };
    const top = byEngine("vise1", Z1), flip = byEngine("vise2", LINUXCNC);
    check("each setup's machine: the two machines' G-code is not the same (what this looks at)", flip !== byEngine("vise2", Z1) && top !== byEngine("vise1", LINUXCNC));
    await openIt();
    const a = [await listed(), (await written()) === top];
    check("each setup's machine: the first setup's file is the Makera Z1's", a[0] === Z1 && a[1], JSON.stringify(a));
    await show("vise2");
    const b = [await listed(), (await written()) === flip, await read("window.__marcam.state.result.machine")];
    await shot("setup_machine_second");
    check("each setup's machine: the second setup's file is LinuxCNC's, and the list shows it", b[0] === LINUXCNC && b[1], JSON.stringify(b));
    // Export all NC, the second setup never shown since the project was opened
    await openIt();
    for (const f of readdirSync(dl)) rmSync(join(dl, f), { force: true });
    await click("#exportAll");
    const all = await waitFor(() => readdirSync(dl).find((x) => x.endsWith(".zip")), "the zip", 60000 * SLACK);
    await sleep(500);
    const zip = zipEntries(readFileSync(join(dl, all)));
    await read("(() => { const d = document.getElementById('exportReport'); if (d?.open) d.close(); return true; })()");
    const same = { top: zip.get("Top_side/1-T1-Pocket.nc")?.toString("utf8") === top, flip: zip.get("Flip/1-T1-Pocket.nc")?.toString("utf8") === flip };
    check("each setup's machine: Export all NC writes each setup's files for its own", same.top && same.flip, JSON.stringify({ same, files: [...zip.keys()] }));
    await show("vise2");
    // custom JSON (the Z1's, to begin with) chosen for the second: that one's only
    await choose("custom");
    const c = [await listed(), (await written()) === byEngine("vise2", Z1)];
    await show("vise1");
    const d = [await listed(), (await written()) === top];
    await show("vise2");
    const e = [await listed(), (await written()) === byEngine("vise2", Z1)];
    check("each setup's machine: a custom one chosen for the second setup is used for it, kept while the first is shown, and not used for the first",
      c[0] === "custom" && c[1] && d[0] === Z1 && d[1] && e[0] === "custom" && e[1], JSON.stringify({ c, d, e }));
    // the first changed to LinuxCNC in the list: its file, and its setup in the project, not the second's
    await show("vise1");
    await choose(LINUXCNC);
    const f = [await listed(), (await written()) === byEngine("vise1", LINUXCNC), await read("JSON.parse(document.getElementById('job').value).setups.map((s) => s.machine).join()")];
    check("each setup's machine: another chosen in the list for the first: its file is for it", f[0] === LINUXCNC && f[1] && f[2] === `${LINUXCNC},${LINUXCNC}`, JSON.stringify(f));
    // neither setup names one: each keeps the one chosen for it
    await openIt();
    await read("(() => { const t = document.getElementById('job'), j = JSON.parse(t.value); for (const s of j.setups) delete s.machine; t.value = JSON.stringify(j, null, 2); t.dispatchEvent(new Event('input', { bubbles: true })); return true; })()");
    await sleep(1500);
    await settled();
    await show("vise2");
    await choose(LINUXCNC);
    const h = [(await written()) === flip];
    await show("vise1");
    h.push(await listed(), (await written()) === top);
    check("each setup's machine: none named in the project: LinuxCNC chosen for the second leaves the first on the Makera Z1", h[0] && h[1] === Z1 && h[2], JSON.stringify(h));
    await openIt();
    await show("vise2");
    const g = [await listed(), (await written()) === flip];
    check("each setup's machine: opened again, each its own", g[0] === LINUXCNC && g[1], JSON.stringify(g));
    await clean("each setup's own machine");
    await B("Browser.setDownloadBehavior", { behavior: "default" });
    rmSync(dl, { recursive: true, force: true });
  }
  // ---------------------------------------------------------------- G-code saved is of the project as it is
  // (2027-01-02) with Update automatically off, or after a plan that failed, an export's ⤓ and Download
  // .nc saved the G-code of the project before its last change, and the export said in sync.
  // tests/fixtures/two_machines, its first setup: a feed typed, each saved at once; then an edit that
  // cannot be planned: nothing saved, and why
  if (want("G-code saved is current")) {
    const dl = mkdtempSync(join(tmpdir(), "marcam-current-"));
    await B("Browser.setDownloadBehavior", { behavior: "allow", downloadPath: dl });
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    const doc = await S("DOM.getDocument");
    const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
    await S("DOM.setFileInputFiles", { files: [join(root, "tests", "fixtures", "two_machines.marcam.toml")], nodeId });
    await waitFor(() => read("document.querySelectorAll('#treeExports .tree-exp').length === 2"), "the project opened", 30000 * SLACK);
    await settled();
    const error = () => read("document.getElementById('error').textContent");
    const line = () => read("document.querySelector(\"#treeExports .tree-exp[data-export='1-T1-Pocket'] .exp-state\").textContent");
    const auto = (on) => read(`(() => { const a = document.getElementById('autoGen'); a.checked = ${on}; a.dispatchEvent(new Event('change', { bubbles: true })); return true; })()`);
    /** The file `button` saves, or null when it says why not. */
    const saved = async (button) => {
      for (const f of readdirSync(dl)) rmSync(join(dl, f), { force: true });
      await read("document.getElementById('error').textContent = ''");
      await click(button);
      const f = await waitFor(async () => readdirSync(dl).find((x) => x.endsWith(".nc")) || ((await error()) ? "error" : null), "a file, or why not", 60000 * SLACK);
      await sleep(600);
      const at = readdirSync(dl).find((x) => x.endsWith(".nc"));
      await settled();
      return f === "error" && !at ? null : readFileSync(join(dl, at), "utf8");
    };
    const EXPORT = "#treeExports .tree-exp[data-export='1-T1-Pocket'] button[data-act=writeexp]";
    const feed = async (v) => {
      // (a click on the one already open closes it)
      if (!(await read("!!document.querySelector('#opForm [name=feed]')?.offsetParent"))) await click("#tree .tree-op[data-op='pocket1'] .tree-label");
      await sleep(500);
      await typeInto("#opForm [name=feed]", String(v));
      await sleep(1000);
    };
    const has = (g, v) => !!g && new RegExp(`F${v}\\b`).test(g);
    const g0 = await saved(EXPORT);
    check("G-code saved is current: as opened: its own feed, in sync", has(g0, 300) && /✓ in sync/.test(await line()), await line());
    await auto(false);
    await feed(333);
    const l1 = await line();
    const g1 = await saved(EXPORT);
    const l2 = await line();
    check("G-code saved is current: Update automatically off, the feed changed: the export's line says out of sync", /⚠ out of sync/.test(l1), l1);
    check("G-code saved is current: its ⤓ plans it first: the file has the new feed, and is in sync", has(g1, 333) && !has(g1, 300) && /✓ in sync/.test(l2), JSON.stringify([has(g1, 333), has(g1, 300), l2]));
    await feed(344);
    const g2 = await saved("#download");
    check("G-code saved is current: Download .nc too", has(g2, 344) && !has(g2, 333), JSON.stringify([has(g2, 344), has(g2, 333)]));
    await saved(EXPORT);
    // an operation of it turned off: no longer what was written
    const off = (on) => read(`(() => { const t = document.getElementById('job'), j = JSON.parse(t.value); j.setups[0].operations.find((o) => o.id === 'pocket1').enabled = ${on}; t.value = JSON.stringify(j, null, 2); t.dispatchEvent(new Event('input', { bubbles: true })); return true; })()`);
    await off(false);
    await waitFor(async () => /out of sync|nothing/.test(await line()), "the line after it is turned off", 15000 * SLACK).catch(() => {});
    const l5 = await line();
    await off(true);
    await sleep(1500);
    check("G-code saved is current: its operation turned off: no longer in sync", /⚠ out of sync|nothing to write/.test(l5), l5);
    // the second of two G-code files shown, the feed changed: that one is saved
    await read("(() => { const t = document.getElementById('job'), j = JSON.parse(t.value), s = j.setups[0]; s.outputs = [{ name: 'one', title: 'one', operations: ['pocket1'] }, { name: 'two', title: 'two', operations: ['face1'] }]; t.value = JSON.stringify(j, null, 2); t.dispatchEvent(new Event('input', { bubbles: true })); return true; })()");
    await sleep(1500);
    await read("document.getElementById('generate').click()");
    await waitFor(() => read("window.__marcam.planIdle() && window.__marcam.state.result?.programs.length === 2"), "the two files", 60000 * SLACK);
    await settled();
    await click("#tabs button", "two");
    await sleep(300);
    await read("(() => { const t = document.getElementById('job'), j = JSON.parse(t.value); j.setups[0].operations.find((o) => o.id === 'face1').feed = 355; t.value = JSON.stringify(j, null, 2); t.dispatchEvent(new Event('input', { bubbles: true })); return true; })()");
    await sleep(1000);
    const g5 = await saved("#download");
    check("G-code saved is current: Download .nc with the second file shown saves the second, as it is now", /^\(two\)/.test(g5 || "") && has(g5, 355), (g5 || "").slice(0, 60));
    await auto(true);
    // an edit that cannot be planned (both in one file: the facing's stock is then what the pocket leaves)
    await read("(() => { const t = document.getElementById('job'), j = JSON.parse(t.value); j.setups[0].outputs = [{ name: 'one', title: 'one', operations: ['pocket1', 'face1'] }]; j.setups[0].operations.find((o) => o.id === 'pocket1').step_down = -1; t.value = JSON.stringify(j, null, 2); t.dispatchEvent(new Event('input', { bubbles: true })); return true; })()");
    await waitFor(() => read("!!window.__marcam.state.planError && window.__marcam.planIdle()"), "the plan failed", 60000 * SLACK);
    await sleep(500);
    const l3 = await line();
    const g3 = await saved(EXPORT), why3 = await error();
    const g4 = await saved("#download"), why4 = await error();
    await shot("saved_current_failed");
    check("G-code saved is current: a plan that failed: the line says out of sync; neither button saves the G-code from before, each says why",
      /⚠ out of sync/.test(l3) && g3 === null && g4 === null && /could not be planned/.test(why3) && /could not be planned/.test(why4), JSON.stringify([l3, why3, why4, !!g3, !!g4]));
    // (Chrome empties a file chosen as its chooser closes: not opened for one that will not be written)
    await read("(() => { window.__asked = 0; window.__was = window.showSaveFilePicker; window.showSaveFilePicker = async () => { window.__asked++; throw new DOMException('no', 'AbortError'); }; return true; })()");
    await click(EXPORT);
    await sleep(1500);
    const asked = await read("window.__asked");
    await read("(() => { window.showSaveFilePicker = window.__was; return true; })()");
    check("G-code saved is current: no file is asked for when it is known that nothing will be written", asked === 0 && /could not be planned/.test(await error()), `${asked}; ${await error()}`);
    // the edit put right: planned, and saved again
    await read("(() => { const t = document.getElementById('job'), j = JSON.parse(t.value); j.setups[0].operations.find((o) => o.id === 'pocket1').step_down = 1; t.value = JSON.stringify(j, null, 2); t.dispatchEvent(new Event('input', { bubbles: true })); return true; })()");
    await sleep(1500);
    await settled();
    const g6 = await saved(EXPORT);
    check("G-code saved is current: the edit put right: written again, in sync", has(g6, 344) && /✓ in sync/.test(await line()), JSON.stringify([!!g6, await line(), await error()]));
    await clean("G-code saved is current");
    await B("Browser.setDownloadBehavior", { behavior: "default" });
    rmSync(dl, { recursive: true, force: true });
  }
}
