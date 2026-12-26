// usereye: the finish test: on a bar, its profile, on a .scad's plate, a flat bigger than the ball;
// picks on cells alike.
// Run by web/tests/usereye.mjs, in its order (after the views before it); the harness (the browser,
// check, shot, want, SECTION_S, the options) is ./common.mjs. The helpers it takes from the views
// before it come in `shared`.

import { join } from "node:path";
import { sleep, waitFor } from "../harness.mjs";
import { RESULT_TEXT, S, SLACK, VISIBLE, check, clean, click, faceAt, key, oldPlate, read, root, shot, type, url,
  want, where } from "./common.mjs";

export default async function (shared) {
  const { settled } = shared;
  // ---------------------------------------------------------------- finish test and its profile
  // Mar's calibration: Tools > Finish test makes the test block's project for a tool and a
  // material, its layout shown; Tools > Finish test grades takes the grades (a number fills a
  // dome, the exceptions changed), shows the profile and saves it with the tool in the library;
  // adaptive finishing in that material then has the calibrated grades on its slider, solid,
  // and says what the profile gives; the profile is in the tool's form, after a reload too
  // (Mar: "add the grading step") the same on a bar on the 4th axis: made from the wizard, its
  // layout, its grades, the profile kept beside the block's and used by rotary adaptive finishing
  if (want("bar finish test and its grades")) {
    await S("Page.navigate", { url });
    await waitFor(() => read("!!document.getElementById('status') && !/Loading engine/i.test(document.getElementById('status').textContent) && document.body.dataset.state !== 'busy'"), "the app", 120000 * SLACK);
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    const planned = async () => {
      await settled();
      await waitFor(() => read("document.body.dataset.state !== 'busy' && document.querySelectorAll('#tree .op-state').length > 0 && [...document.querySelectorAll('#tree .tree-op:not(.off) .op-state')].every((e) => e.dataset.state === 'planned')"), "planned", 300000 * SLACK).catch(() => {});
      await settled();
    };
    const menu = async (name) => {
      await click("#menuTools > summary");
      await sleep(250);
      await click("#menuTools button", name);
      await sleep(500);
    };
    await menu("^Finish test\\.\\.\\.$");
    const pick = (n, re) => read(`(() => { const s = document.querySelector('#finishWizard [name=${n}]'); const o = [...s.options].find((o) => ${re}.test(o.textContent)); s.value = o.value; s.dispatchEvent(new Event('change', { bubbles: true })); return o.textContent; })()`);
    const shown = (id) => read(`(() => { const vis = ${VISIBLE}; return vis(document.getElementById('${id}')); })()`);
    const before = await shown("ftBar");
    await pick("ball", "/Ball nose for metal 3\\.175|Ball.*metal.*3\\.175/i");
    await click("#finishWizard [name=material]");
    for (const ch of "aluminium") await type(ch);
    await key("Tab");
    await sleep(1500);
    await pick("on", "/bar on the 4th axis/");
    await sleep(200);
    await shot("finish_bar_wizard");
    check("finish test on a bar: chosen in the wizard, its diameter asked then only", !before && (await shown("ftBar")) && (await read("document.querySelector('#finishWizard [name=bar]').value")) === "25.4");
    // a bar too thin: refused, with one that fits
    const diameter = async (v) => {
      await click("#finishWizard [name=bar]");
      await key("a", 2);
      for (const ch of v) await type(ch);
      await key("Tab");
    };
    await diameter("16");
    await click("#ftCreate");
    await sleep(2500);
    const refused = await read("document.getElementById('ftError').classList.contains('hidden') ? '' : document.getElementById('ftError').textContent");
    check("finish test on a bar: one too thin is refused, with the diameter that fits", /4 domes do not fit round a 16 mm bar; [0-9.]+ mm or more/.test(refused), refused);
    await diameter("25.4");
    await click("#ftCreate");
    await waitFor(() => where("#finishLayout h3", "layout"), "the layout", 60000).catch(() => {});
    await sleep(600);
    const layout = await read("(() => { const d = document.getElementById('finishLayout'); return { open: d.open, text: [...d.querySelectorAll('svg text')].map((e) => e.textContent), said: d.innerText }; })()");
    await shot("finish_bar_layout");
    check("finish test on a bar: its layout names every dome and dish by its A, with its scallop and feed, and where the notch is", layout.open && ["Dome 1 (A0)", "Dome 4 (A270)", "Dish 2 (A90)", "notch"].every((x) => layout.text.includes(x)) && layout.text.filter((x) => /^130% \(650\)$/.test(x)).length === 4 && /notch in the collar/.test(layout.said), JSON.stringify(layout).slice(0, 700));
    await click("#finishLayout button", "^Close$");
    await planned();
    const made = await read("({ ops: [...document.querySelectorAll('#tree .tree-op .tree-label')].map((e) => e.textContent.trim().replace(/\\s+/g, ' ')), files: [...document.querySelectorAll('#tabs button')].map((b) => b.textContent) })");
    await shot("finish_bar_project");
    check("finish test on a bar: roughed, then four domes and four dishes, in two files", made.ops.length === 9 && made.ops.some((x) => /Dome 1 \(A0\): 0\.004 mm, 100%/.test(x)) && made.ops.some((x) => /Dish 4 \(A270\): 0\.01 mm, 130%/.test(x)) && made.files.length === 2, JSON.stringify(made).slice(0, 700));
    const lines = [];
    for (const t of made.files) {
      await click("#tabs button", `^${t.replace(/[^A-Za-z0-9]/g, ".")}$`);
      await sleep(800);
      lines.push(...(await read(`${RESULT_TEXT}.split(String.fromCharCode(10)).filter((l) => /^Verifier|GOUGE:|Machine limits/.test(l))`)));
    }
    check("finish test on a bar: planned clean in both files", lines.filter((l) => /^Verifier: 0 issues/.test(l)).length === 2 && !lines.some((l) => /GOUGE:/.test(l)), lines.join(" | "));
    await menu("^Finish test grades");
    for (let k = 0; k < 8; k++) {
      await click(`#finishGrades [data-all="${k}"][data-g="${[5, 4][k % 2] - (k % 4 >= 2 ? 1 : 0) - (k >= 4 ? 1 : 0)}"]`);
      await sleep(60);
    }
    await sleep(700);
    const names = await read("[...document.querySelectorAll('#finishGrades .fg-dome strong')].map((e) => e.textContent)");
    const prof = await read("document.getElementById('fgProfile').innerText");
    await shot("finish_bar_grades");
    check("finish test grades on a bar: a card for every dome and dish by its A; the profile they give", names.length === 8 && names[0] === "Dome 1 (A0)" && names[7] === "Dish 4 (A270)" && /8 of 8 domes and dishes graded/.test(prof) && /grades: 5, 4/.test(prof), JSON.stringify({ names, prof }));
    await click("#fgSave");
    await sleep(800);
    const saved = await read("document.getElementById('fgSaved')?.textContent || document.getElementById('fgError').textContent");
    check("finish test grades on a bar: saved to the tool library for the 4th axis", /^Saved: .*aluminium, on the 4th axis/i.test(saved), saved);
    // (a block's profile saved in the same material: beside it, not over it)
    const kept = await read("(() => { const l = JSON.parse(localStorage.getItem('marcam.libraries') || '[]'); return l.flatMap((x) => x.tools || []).flatMap((t) => (t.finish || []).map((p) => [p.material, !!p.test.bar])); })()");
    check("finish test grades on a bar: the profile is the bar's own", kept.filter((x) => x[1]).length === 1, JSON.stringify(kept));
    await click("#finishGrades button", "^Close$");
    // (Mar's #3) the chart, which dome and dish got which scallop and feed: from Tools > Finish test
    // chart, and from "Show chart" at the top of the grades
    const chart = () => read("(() => { const d = document.getElementById('finishLayout'); return { open: !!d?.open, cells: d ? d.querySelectorAll('.finish-layout svg text').length : 0, head: d?.querySelector('.small')?.textContent.slice(0, 80) || '' }; })()");
    await menu("^Finish test chart");
    const fromMenu = await chart();
    await shot("finish_chart_menu");
    if (fromMenu.open) await click("#finishLayout button", "^Close$");
    await menu("^Finish test grades");
    const link = await where("#finishGrades a#fgChart", "^Show chart$");
    if (link) await click("#finishGrades a#fgChart");
    await sleep(400);
    const fromLink = await chart();
    if (fromLink.open) await click("#finishLayout button", "^Close$");
    await click("#finishGrades button", "^Close$");
    check("the finish test's chart from Tools > Finish test chart and from Show chart in its grades", fromMenu.open && fromMenu.cells > 8 && /aluminium/.test(fromMenu.head) && !!link && fromLink.open && fromLink.cells === fromMenu.cells, JSON.stringify({ fromMenu, link: !!link, fromLink }));
    await planned();
    await read("(() => { const s = document.getElementById('treeAddType'); const o = [...s.options].find((o) => o.textContent.trim() === 'Rotary adaptive finishing (surface finish)'); s.value = o.value; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#treeAdd");
    await waitFor(() => read("document.querySelectorAll('#tree .tree-op').length === 10"), "added", 60000).catch(() => {});
    await planned();
    const info = () => read("document.querySelector('#opForm [data-slider-info]')?.textContent || ''");
    await waitFor(async () => /profile: aluminium, 4th axis/i.test(await info()), "the profile's slider", 60000 * SLACK).catch(() => {});
    await shot("finish_bar_calibrated");
    const said = await info();
    check("rotary adaptive finishing takes the bar's profile: grade, scallop, stepover and feed said on its slider", /^grade [345].* · scallop [0-9.]+ mm · stepover [0-9.]+ mm · feed [0-9]+ mm\/min · profile: aluminium, 4th axis/i.test(said) && !(await read("!!document.querySelector('#opForm .slider-ticks.estimate')")), said);
    await clean("bar finish test");
  }
  if (want("finish test and its profile")) {
    const open = async () => {
      await S("Page.navigate", { url });
      await waitFor(() => read("!!document.getElementById('status') && !/Loading engine/i.test(document.getElementById('status').textContent) && document.body.dataset.state !== 'busy'"), "the app", 120000 * SLACK);
      await sleep(1000);
      await read("(() => { window.confirm = () => true; return true; })()");
    };
    const planned = async () => {
      await settled();
      await waitFor(() => read("document.body.dataset.state !== 'busy' && document.querySelectorAll('#tree .op-state').length > 0 && [...document.querySelectorAll('#tree .tree-op:not(.off) .op-state')].every((e) => e.dataset.state === 'planned')"), "planned", 240000 * SLACK).catch(() => {});
      await settled();
    };
    const menu = async (name) => {
      await click("#menuTools > summary");
      await sleep(250);
      await click("#menuTools button", name);
      await sleep(500);
    };
    await open();
    await menu("^Finish test\\.\\.\\.$");
    check("finish test: its wizard opens from the Tools menu", !!(await where("#finishWizard h3", "^Finish test$")));
    const ballOpt = await read("(() => { const s = document.querySelector('#finishWizard [name=ball]'); const o = [...s.options].find((o) => /Ball nose for metal 3\\.175|Ball.*metal.*3\\.175/i.test(o.textContent)) || [...s.options].find((o) => /3\\.175/.test(o.textContent)); s.value = o.value; s.dispatchEvent(new Event('change', { bubbles: true })); return o.textContent; })()");
    await click("#finishWizard [name=material]");
    for (const ch of "aluminium") await type(ch);
    await key("Tab");
    await sleep(1500);
    await shot("finish_wizard");
    const feedNote = await read("document.getElementById('ftFeedNote').textContent");
    const feed0 = await read("[document.querySelector('#finishWizard [name=feed]').value, document.querySelector('#finishWizard [name=rpm]').value].join(' @ ')");
    check("finish test: 100% is Makera's feed for the tool in the material, at Makera's speed", feed0 === "500 @ 12000" && /^Makera's for this tool in aluminium: 500 mm\/min at 12000 rpm/.test(feedNote), `${ballOpt}; ${feed0}; ${feedNote}`);
    const flat0 = await read("document.querySelector('#finishWizard [name=flat]').selectedOptions[0].textContent");
    check("finish test: roughed with a flat no bigger than the ball", /3\.175/.test(flat0), flat0);
    // (a flat bigger than the ball is taken since #2, v1.1.13: "finish test with a flat bigger than the
    // ball" makes one) what the wizard still refuses: a scallop of 0, said why, the wizard left open to
    // put it right; then back
    // (the checks below on the plate as before; the .scad's plate has a section of its own)
    await oldPlate();
    const scallops0 = await read("document.querySelector('#finishWizard [name=scallops]').value");
    await read("(() => { const e = document.querySelector('#finishWizard [name=scallops]'); e.value = '0, 0.01'; e.dispatchEvent(new Event('input', { bubbles: true })); return true; })()");
    await click("#ftCreate");
    await sleep(1500);
    const refused = await read("document.getElementById('ftError').classList.contains('hidden') ? '' : document.getElementById('ftError').textContent");
    check("finish test: a scallop of 0 is refused, with why, the wizard left open", /^Scallops and feeds: numbers over 0/.test(refused) && (await read("document.getElementById('finishWizard').open")) && !(await where("#finishLayout h3", "layout")), refused);
    await read(`(() => { const e = document.querySelector('#finishWizard [name=scallops]'); e.value = ${JSON.stringify(scallops0)}; e.dispatchEvent(new Event('input', { bubbles: true })); return true; })()`);
    // a material Makera has nothing for: calculated, and said so; then back
    const material = async (m) => {
      await click("#finishWizard [name=material]");
      await key("a", 2);
      for (const ch of m) await type(ch);
      await key("Tab");
      await sleep(1500);
      return read("document.getElementById('ftFeedNote').textContent");
    };
    const none = await material("titanium");
    const back = await material("aluminium");
    check("finish test: a material Makera has no feed for is said, the feed calculated", /^Makera has no feed for this tool in titanium: [0-9.]+ mm\/min calculated/.test(none) && /^Makera's for this tool in aluminium: 500/.test(back) && (await read("document.querySelector('#finishWizard [name=feed]').value")) === "500", `${none}; ${back}`);
    await click("#ftCreate");
    await waitFor(() => where("#finishLayout h3", "layout"), "the layout", 60000).catch(() => {});
    await sleep(600);
    const layout = await read("(() => { const d = document.getElementById('finishLayout'); return { open: d.open, text: [...d.querySelectorAll('svg text')].map((e) => e.textContent), said: d.innerText, sheet: !!d.querySelector('#flPrint') }; })()");
    await shot("finish_layout");
    check("finish test: its layout shows every dome and dish with its scallop and feed, the step that says which way round, how they are cut",
      layout.open && layout.text.filter((x) => /^Dome [12],[12]$/.test(x)).length === 4 && layout.text.filter((x) => /^Dish [12],[12]$/.test(x)).length === 4 && layout.text.filter((x) => /^0\.004 mm$/.test(x)).length === 4 && layout.text.filter((x) => /^0\.01 mm$/.test(x)).length === 4 && layout.text.filter((x) => /^130% \(650\)$/.test(x)).length === 4 && layout.text.some((x) => /Domes \(standing\)/.test(x)) && layout.text.some((x) => /Dishes \(cut in\)/.test(x)) && /cut by adaptive finishing as it comes, at its own scallop and feed/.test(layout.said) && layout.text.some((x) => /front left/.test(x)) && layout.sheet, JSON.stringify(layout).slice(0, 700));
    await click("#finishLayout button", "^Close$");
    await planned();
    const made = await read("({ ops: [...document.querySelectorAll('#tree .tree-op .tree-label')].map((e) => e.textContent.trim().replace(/\\s+/g, ' ')), files: [...document.querySelectorAll('#tabs button')].map((b) => b.textContent) })");
    await shot("finish_project");
    check("finish test: the project faces, roughs and finishes four domes and four dishes, each named by its settings, in two files",
      made.ops.length === 10 && made.ops.some((x) => /Face the top/.test(x)) && made.ops.some((x) => /Dome 1,1: 0\.004 mm, 100%/.test(x)) && made.ops.some((x) => /Dish 2,2: 0\.01 mm, 130%/.test(x)) && made.files.length === 2, JSON.stringify(made).slice(0, 900));
    const lines = [];
    for (const t of made.files) {
      await click("#tabs button", `^${t.replace(/[^A-Za-z0-9]/g, ".")}$`);
      await sleep(800);
      lines.push(...(await read(`${RESULT_TEXT}.split(String.fromCharCode(10)).filter((l) => /^Verifier|GOUGE:|Machine limits/.test(l))`)));
    }
    check("finish test: planned clean in both files", lines.filter((l) => /^Verifier: 0 issues/.test(l)).length === 2 && !lines.some((l) => /GOUGE:/.test(l)), lines.join(" | "));
    // (Mar: "X -90°: tool library "my-tools" is not loaded") its part turned by the Part's buttons, as
    // a person does: turned, no error, planned again; then back
    if (!process.env.MARCAM_FT_SKIP_NEW) {
      // (each step undone as a person does, Ctrl+Z until the project is as it was: counted, one too
      // many took back the material the finish test's profile is for)
      const jobNow = () => read("document.getElementById('job').value");
      const undoTo = async (text, what) => {
        await read("document.activeElement?.blur?.(); true");
        for (let k = 0; k < 15 && (await jobNow()) !== text; k++) {
          await key("z", 2);
          await sleep(400);
        }
        check(`finish test: ${what} undone, the project as it was`, (await jobNow()) === text);
        await planned();
      };
      const asMade = await jobNow();
      const lib = await read("JSON.stringify(window.__marcam.state.tree.doc.tools.map((x) => x.library ?? 'inline'))");
      await click("#tree .tree-setup.active [data-act=part]");
      await sleep(600);
      // (where the part is, as its pane says: 0° after the turns puts it back there)
      const sizeNow = () => read("document.getElementById('ptSize')?.textContent || ''");
      await waitFor(async () => /^Size [0-9]/.test(await sizeNow()), "the part's size", 60000).catch(() => {});
      const placed = await sizeNow();
      const turned = [];
      const rotNow = "JSON.stringify(window.__marcam.state.tree.doc.models.find((m) => m.kind === 'mesh')?.rotate ?? null)";
      for (const a of ["X", "Y", "Z"]) {
        const was = await read(rotNow);
        await click(`#tree [data-preset=turn][data-axis=${a}][data-deg="-90"], [data-preset=turn][data-axis=${a}][data-deg="-90"]`);
        // (the engine asked where the part is first: on a slow PC a while)
        await waitFor(async () => (await read(rotNow)) !== was || !(await read("document.getElementById('error').classList.contains('hidden')")), `turned about ${a}`, 60000 * SLACK).catch(() => {});
        await sleep(500);
        const err = await read("document.getElementById('error').classList.contains('hidden') ? '' : document.getElementById('error').textContent");
        const rot = await read("JSON.stringify(window.__marcam.state.tree.doc.models.find((m) => m.kind === 'mesh')?.rotate ?? null)");
        turned.push({ a, err, rot });
      }
      // (turned, its cells may cut nothing now, or (turned about X or Y) their boxes cannot follow:
      // planned all the same, said so on their badges)
      await waitFor(() => read("document.body.dataset.state !== 'busy' && window.__marcam.planIdle() && [...document.querySelectorAll('#tree .tree-op:not(.off) .op-state')].every((e) => ['planned', 'empty', 'error'].includes(e.dataset.state))"), "planned turned", 300000 * SLACK).catch(() => {});
      const state = await read("[...document.querySelectorAll('#tree .tree-op:not(.off) .op-state')].map((e) => e.dataset.state).join(',')");
      check("finish test: its part turned by X, Y and Z -90°: no error, turned each time, planned again", turned.every((x) => !x.err && x.rot && x.rot !== "null") && new Set(turned.map((x) => x.rot)).size === 3 && /^((planned|empty|error),)*(planned|empty|error)$/.test(state), JSON.stringify({ lib, turned, state }));
      // (a person clicking the three quickly, the first turn still in flight: none lost) back to 0°,
      // X, Y and Z -90° one after the other at once: the same turn as one at a time
      const slow = await read(rotNow);
      await click("[data-preset=unturn]");
      await waitFor(async () => (await read(rotNow)) === "null", "unturned", 60000 * SLACK).catch(() => {});
      // (full-16, Ubuntu, its log: X's press came 0.3 s after 0° was clicked and hit no button: the tree
      // had 0° in hand, but the project had not, and the pane was drawn again after, its buttons moved;
      // the X turn never clicked) 0° in the project and the tree drawn from it before the three clicks
      await waitFor(() => read("(JSON.parse(document.getElementById('job').value).models.find((m) => m.kind === 'mesh')?.rotate ?? null) === null && document.body.dataset.state !== 'busy'"), "0° in the project", 60000 * SLACK).catch(() => {});
      await settled();
      // (full-14 and full-15, Ubuntu: Y's turn lost, not seen on the PC) what the page saw of the three
      // clicks and when the project turned, said if they are lost: the presses, releases and clicks
      // (on which button, still in the page or drawn again), and the rotation as it changed
      await read(`(() => { const L = (window.__turnLog = []), t0 = performance.now(); const at = (ev) => { const b = ev.target?.closest?.('[data-preset]'); L.push([Math.round(performance.now() - t0), ev.type, b ? b.dataset.preset + (b.dataset.axis || '') + (b.dataset.deg || '') : (ev.target?.id || ev.target?.tagName || '?'), b ? b.isConnected : null]); }; for (const k of ['pointerdown', 'pointerup', 'click']) document.addEventListener(k, at, true); let last = ''; window.__turnLogTimer = setInterval(() => { let r = ''; try { r = JSON.stringify(JSON.parse(document.getElementById('job').value).models.find((m) => m.kind === 'mesh')?.rotate ?? null); } catch {} if (r !== last) { last = r; L.push([Math.round(performance.now() - t0), 'rotate', r]); } }, 50); return true; })()`);
      const clicked = [];
      for (const a of ["X", "Y", "Z"]) clicked.push(await click(`#tree [data-preset=turn][data-axis=${a}][data-deg="-90"], [data-preset=turn][data-axis=${a}][data-deg="-90"]`));
      await waitFor(async () => (await read(rotNow)) === slow, "the three turns", 90000 * SLACK).catch(() => {});
      await sleep(1500);
      const fast = await read(rotNow);
      const turnLog = await read("(() => { clearInterval(window.__turnLogTimer); return JSON.stringify(window.__turnLog); })()");
      if (fast !== slow) console.log(`      (the three clicks at ${JSON.stringify(clicked)}; what the page saw: ${turnLog.slice(0, 2500)})`);
      check("finish test: X, Y and Z -90° clicked at once: none lost, the same turn as one at a time", fast === slow && slow !== "null", JSON.stringify({ slow, fast }));
      // (back as it was: every turn undone, as a person does; 0° takes the turn away but leaves the
      // part where the turns about its middle moved it)
      await read("document.activeElement?.blur?.(); true");
      // 0°: not turned, and where it was before the turns (they turned it about its middle)
      // (the project brought back from the engine again and again while 0° asks the engine where
      // the part is, as the end of a plan does: 0° and the part's place must not be lost to it)
      await read(`(() => { const T = window.__marcam.tree; const end = Date.now() + ${60000 * SLACK}; window.__refreshStorm = setInterval(() => { let r = null; try { r = JSON.parse(document.getElementById('job').value).models.find((m) => m.kind === 'mesh')?.rotate ?? null; } catch {} if (r === null || Date.now() > end) clearInterval(window.__refreshStorm); else T.refresh?.(); }, 5); return true; })()`);
      await click("[data-preset=unturn]");
      await waitFor(async () => (await read(rotNow)) === "null", "unturned", 60000 * SLACK).catch(() => {});
      await waitFor(async () => (await sizeNow()) === placed, "its place shown", 30000).catch(() => {});
      await read("clearInterval(window.__refreshStorm); true");
      const back = await sizeNow();
      check("finish test: 0° after the turns: the part back where it was, not moved by the turns", back === placed && (await read(rotNow)) === "null", JSON.stringify({ placed, back, rot: await read(rotNow) }));
      await undoTo(asMade, "the turns");
      // (and its model replaced, by the Part's Replace model...: the same error) then undone
      const doc = await S("DOM.getDocument");
      const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#replaceModelFile" });
      await S("DOM.setFileInputFiles", { files: [join(root, "examples", "plate", "dome.stl")], nodeId });
      await settled();
      const line = await read("document.querySelector('#tree .tree-setup.active [data-act=part]')?.textContent || ''");
      const err = await read("document.getElementById('error').classList.contains('hidden') ? '' : document.getElementById('error').textContent");
      check("finish test: its model replaced by Replace model...: the Part line names the new file, no error", /dome/.test(line) && !err, `${line.trim()}; ${err}`);
      await undoTo(asMade, "Replace model");
      // (Mar: dome cells planned in "0 s" with a green tick) a cell's X range typed off the block:
      // planned, it cuts nothing, and its badge says so instead of the tick; then undone
      await click("#tree .tree-op .tree-label", "Dome 1,1");
      await sleep(600);
      // (the form refuses a range off the block, as it should: the project's range set as a saved
      // project could have it, the old plate's cell on a new one)
      await read("(async () => { await window.__marcam.tree.edit((doc) => { doc.setups[0].operations.find((o) => /Dome 1,1/.test(o.name)).x_range = [200, 210]; return 'Dome 1,1 off the block'; }); return true; })()");
      await sleep(1500);
      await waitFor(() => read("document.body.dataset.state !== 'busy' && window.__marcam.planIdle()"), "planned again", 300000 * SLACK).catch(() => {});
      await settled();
      const badge = await read("JSON.stringify([...document.querySelectorAll('#tree .tree-op')].filter((e) => /Dome 1,1/.test(e.textContent)).map((e) => { const b = e.querySelector('.op-state'); return { state: b?.dataset.state, mark: b?.textContent, title: b?.title }; }))").then(JSON.parse);
      const others = await read("[...document.querySelectorAll('#tree .tree-op:not(.off)')].filter((e) => !/Dome 1,1/.test(e.textContent)).map((e) => e.querySelector('.op-state')?.dataset.state).join(',')");
      const ranged = await read("JSON.stringify(window.__marcam.state.tree.doc.setups[0].operations.find((o) => /Dome 1,1/.test(o.name))?.x_range)");
      check("finish test: a cell that cuts nothing (its X range off the block) is not ticked: its badge says it cuts nothing; the others ticked", badge.length === 1 && badge[0].state === "empty" && badge[0].mark === "⚠" && /cuts nothing/.test(badge[0].title) && /^(planned,)*planned$/.test(others), JSON.stringify({ ranged, badge, others }));
      // (Mar: a dome picked on a new plate, its operation still boxed in the old ranges, cut
      // nothing) the domes picked on the part: its box opened to the whole block, it cuts again
      await read("document.activeElement?.blur?.(); true");
      await waitFor(() => read("!!window.__marcam.state.tree.pickMesh && !!window.__marcam.state.tree.pick?.list?.length"), "picking", 60000).catch(() => {});
      await settled();
      const domes = "(x) => x.kind === 'surface' && x.data?.z?.[0] === -6 && x.data?.z?.[1] === -1";
      let at = await read(faceAt(domes));
      if (!at) {
        await read("window.__marcam.setView('iso', {})");
        await sleep(1000);
        at = await read(faceAt(domes));
      }
      if (at) {
        await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: at[0], y: at[1] });
        await S("Input.dispatchMouseEvent", { type: "mousePressed", x: at[0], y: at[1], button: "left", clickCount: 1 });
        await S("Input.dispatchMouseEvent", { type: "mouseReleased", x: at[0], y: at[1], button: "left", clickCount: 1 });
        await sleep(1500);
      }
      await waitFor(() => read("document.body.dataset.state !== 'busy' && window.__marcam.planIdle()"), "planned after the pick", 300000 * SLACK).catch(() => {});
      await settled();
      const picked = await read("JSON.stringify((() => { const st = window.__marcam.state; const op = st.tree.doc.setups[0].operations.find((o) => /Dome 1,1/.test(o.name)); const b = [...document.querySelectorAll('#tree .tree-op')].find((e) => /Dome 1,1/.test(e.textContent))?.querySelector('.op-state'); return { x: op.x_range, y: op.y_range, faces: (op.geometry || []).find((g) => g.kind === 'faces')?.ids?.length || 0, state: b?.dataset.state, stock: st.tree.doc.setups[0].stock }; })())").then(JSON.parse);
      check("finish test: the domes picked on a cell boxed off the block: its X and Y ranges open to the whole block, it cuts (ticked)", !!at && picked.faces > 0 && picked.x[0] === picked.stock.min[0] && picked.x[1] === picked.stock.max[0] && picked.y[0] === picked.stock.min[1] && picked.state === "planned", JSON.stringify({ at, ...picked }));
      await undoTo(asMade, "the range and the pick");
    }
    // the grades
    await menu("^Finish test grades");
    check("finish test grades: the scale said, the domes and the dishes as the block lies, a dish with its own zones", !!(await where("#finishGrades h3", "grades")) && /no lines visible/.test(await read("document.querySelector('#finishGrades .fg-scale').innerText")) && /felt with a fingernail/.test(await read("document.querySelector('#finishGrades .fg-scale').innerText")) && (await read("[document.querySelectorAll('#finishGrades .fg-dome').length, document.querySelectorAll('#finishGrades .fg-dome.dish').length].join()")) === "8,4" && /Rim[^]*Sides[^]*Bottom/.test(await read("document.querySelector('#finishGrades .fg-dome.dish').innerText")) && (await read("document.getElementById('fgSave').disabled")) === true);
    for (let k = 0; k < 8; k++) {
      // (the dishes one worse than the domes)
      const g = [5, 4][k % 2] - (k % 4 >= 2 ? 1 : 0) - (k >= 4 ? 1 : 0);
      await click(`#finishGrades [data-all="${k}"][data-g="${g}"]`);
      await sleep(60);
    }
    const one = await read("[...document.querySelectorAll('#finishGrades select[data-dome=\"2\"]')].map((s) => s.value).join('')");
    check("finish test grades: one tap fills a dome's four zones", one === "4444", one);
    // an exception: dome 1,2's side flanks one worse
    const changeTo = async (zone, v) => {
      const p = await where(`#finishGrades select[data-dome="2"][data-zone="${zone}"]`);
      await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: p[0], y: p[1] });
      await read(`(() => { const s = document.querySelector('#finishGrades select[data-dome="2"][data-zone="${zone}"]'); s.value = '${v}'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()`);
      await sleep(700);
    };
    await changeTo("sides", "3");
    const two = await read("[...document.querySelectorAll('#finishGrades select[data-dome=\"2\"]')].map((s) => s.value).join('')");
    const prof = await read("document.getElementById('fgProfile').innerText");
    await shot("finish_grades");
    check("finish test grades: an exception changes its zone only; the profile they give is shown", two === "4344" && /8 of 8 domes and dishes graded/.test(prof) && /grades: 5, 4/.test(prof) && /In hollows: 4, 3/.test(prof) && /in hollows \(dishes\)/.test(prof) && /Scallop factor/.test(prof), `${two}; ${prof}`);
    await click("#fgSave");
    await sleep(800);
    const saved = await read("document.getElementById('fgSaved')?.textContent || document.getElementById('fgError').textContent");
    check("finish test grades: saved to the tool library", /^Saved: .*aluminium/i.test(saved), saved);
    await click("#finishGrades button", "^Close$");
    await planned();
    // (the grades are in the project: there when opened again)
    await menu("^Finish test grades");
    const again = await read("[...document.querySelectorAll('#finishGrades select[data-dome=\"2\"]')].map((s) => s.value).join('')");
    check("finish test grades: kept in the project", again === "4344", again);
    await click("#finishGrades button", "^Close$");
    await sleep(400);
    // adaptive finishing in that material
    await read("(() => { const s = document.getElementById('treeAddType'); const o = [...s.options].find((o) => o.textContent.trim() === 'Adaptive finishing (surface finish)'); s.value = o.value; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#treeAdd");
    await waitFor(() => read("document.querySelectorAll('#tree .tree-op').length === 11"), "added", 60000).catch(() => {});
    await planned();
    const slider = () => read(`(() => { const vis = ${VISIBLE}; const f = document.getElementById('opForm'); const el = f?.querySelector('[data-slider]'); el?.scrollIntoView({ block: 'center' }); const w = el?.closest('.slider-field'); const r = el?.getBoundingClientRect(); const ticks = [...(w?.querySelectorAll('.slider-ticks span') || [])]; return { shown: !!el && vis(el), value: el ? +el.value : null, rect: r ? [r.left, r.top, r.width, r.height] : null, ticks: ticks.map((e) => e.textContent.trim()), lefts: ticks.map((e) => e.style.left), estimate: !!w?.querySelector('.slider-ticks.estimate'), info: w?.querySelector('[data-slider-info]')?.textContent || '', feed: f?.querySelector('[name=feed]')?.value }; })()`);
    await waitFor(async () => /profile: aluminium/i.test((await slider()).info), "the profile's slider", 60000 * SLACK).catch(() => {});
    const s0 = await slider();
    await shot("finish_calibrated");
    check("adaptive finishing with the profile: the calibrated grades on its slider, solid, not where the estimates are; grade, scallop, stepover and feed said", s0.shown && !s0.estimate && s0.ticks[0] === "5" && s0.ticks.length >= 2 && new Set(s0.lefts).size === s0.lefts.length && s0.lefts[1] !== "39.80%" && /^grade [345]( \(hollows [34]\))? · scallop [0-9.]+ mm · stepover [0-9.]+ mm · feed [0-9]+ mm\/min · profile: aluminium/i.test(s0.info), JSON.stringify(s0));
    // dragged: what it says follows, the feed typed stays
    const f = s0;
    const at = (x) => [f.rect[0] + 8 + (f.rect[2] - 16) * x, f.rect[1] + f.rect[3] / 2];
    await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: at(f.value)[0], y: at(0)[1] });
    await S("Input.dispatchMouseEvent", { type: "mousePressed", x: at(f.value)[0], y: at(0)[1], button: "left", clickCount: 1 });
    for (let i = 1; i <= 10; i++) {
      await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: at(f.value)[0] + ((at(1)[0] - at(f.value)[0]) * i) / 10, y: at(0)[1], button: "left", buttons: 1 });
      await sleep(80);
    }
    await S("Input.dispatchMouseEvent", { type: "mouseReleased", x: at(1)[0], y: at(0)[1], button: "left", clickCount: 1 });
    await planned();
    const s1 = await slider();
    // (and back to the best end: the dishes were graded one worse, said for hollows)
    await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: at(1)[0], y: at(0)[1] });
    await S("Input.dispatchMouseEvent", { type: "mousePressed", x: at(1)[0], y: at(0)[1], button: "left", clickCount: 1 });
    for (let i = 1; i <= 10; i++) {
      await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: at(1)[0] + ((at(0)[0] - at(1)[0]) * i) / 10, y: at(0)[1], button: "left", buttons: 1 });
      await sleep(80);
    }
    const s2 = await slider();
    for (let i = 1; i <= 10; i++) {
      await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: at(0)[0] + ((at(1)[0] - at(0)[0]) * i) / 10, y: at(0)[1], button: "left", buttons: 1 });
      await sleep(80);
    }
    await S("Input.dispatchMouseEvent", { type: "mouseReleased", x: at(1)[0], y: at(0)[1], button: "left", clickCount: 1 });
    await planned();
    check("adaptive finishing with the profile: at Best finish grade 5, the hollows' own grade said (the dishes were graded worse)", /^grade 5 \(hollows 4\) /.test(s2.info), s2.info);
    const gc = await read("(window.__marcam.state.result?.programs || []).map((p) => p.gcode || '').join('').match(/finish profile: [a-z]+/i)?.[0] || ''");
    check("adaptive finishing with the profile: at Fastest the last grade, the G-code says the profile, the feed field as it was", /^grade [34] /.test(s1.info) && s1.info.startsWith(`grade ${s0.ticks[s0.ticks.length - 1]}`) && /finish profile: aluminium/i.test(gc) && s1.feed === s0.feed, JSON.stringify({ s1, gc }));
    // (Mar: the slider on the other finishing operations) the profile on theirs too
    await read("(() => { const s = document.getElementById('treeAddType'); const o = [...s.options].find((o) => o.textContent.trim() === '3D waterline finishing'); s.value = o.value; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#treeAdd");
    await waitFor(() => read("document.querySelectorAll('#tree .tree-op').length === 12"), "added", 60000).catch(() => {});
    await planned();
    // (added with the project's first tool that can: the ball)
    await read("(() => { const s = document.querySelector('#opForm [name=tool]'); const o = [...s.options].find((o) => /ball/i.test(o.textContent)); if (o.selected) return false; s.value = o.value; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await planned();
    await planned();
    const s3 = await slider();
    const mid = (x) => [s3.rect[0] + 8 + (s3.rect[2] - 16) * x, s3.rect[1] + s3.rect[3] / 2];
    await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: mid(s3.value)[0], y: mid(0)[1] });
    await S("Input.dispatchMouseEvent", { type: "mousePressed", x: mid(s3.value)[0], y: mid(0)[1], button: "left", clickCount: 1 });
    for (let i = 1; i <= 10; i++) {
      await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: mid(s3.value)[0] + ((mid(0.5)[0] - mid(s3.value)[0]) * i) / 10, y: mid(0)[1], button: "left", buttons: 1 });
      await sleep(80);
    }
    await S("Input.dispatchMouseEvent", { type: "mouseReleased", x: mid(0.5)[0], y: mid(0)[1], button: "left", clickCount: 1 });
    await planned();
    const s4 = await slider();
    await shot("finish_calibrated_waterline");
    check("3D waterline finishing with the profile: its grades on the slider, solid; dragged, the grade, scallop, step down and feed it gives", !s4.estimate && s4.ticks.join() === s0.ticks.join() && /^grade [345]( \(hollows [34]\))? · scallop [0-9.]+ mm · step down [0-9.]+ mm · feed [0-9]+ mm\/min · profile: aluminium/i.test(s4.info), JSON.stringify({ s3, s4 }));
    // (Mar: "fix the default setting to be reasonable") a parallel finish added after the roughing:
    // the whole depth in one level, not Makera's 0.2 mm a pass for the ball in aluminium
    await read("(() => { const s = document.getElementById('treeAddType'); const o = [...s.options].find((o) => o.textContent.trim() === '3D parallel finishing'); s.value = o.value; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await click("#treeAdd");
    await waitFor(() => read("document.querySelectorAll('#tree .tree-op').length === 13"), "added", 60000).catch(() => {});
    await planned();
    // (with the ball: Makera's raster data for it)
    await read("(() => { const s = document.querySelector('#opForm [name=tool]'); const o = [...s.options].find((o) => /ball/i.test(o.textContent)); if (o.selected) return false; s.value = o.value; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
    await planned();
    const level = await read("(() => { const f = document.getElementById('opForm'); return { title: f?.querySelector('.tree-outname')?.textContent || '', tool: f?.querySelector('[name=tool]')?.selectedOptions[0]?.textContent || '', depth: f?.querySelector('[name=step_down]')?.value, info: document.getElementById('rasterInfo')?.textContent || '' }; })()");
    await shot("finish_parallel_one_level");
    check("3D parallel finishing added after the roughing, with the tool's cutting data: the whole depth in one level", /3D parallel/.test(level.title) && +level.depth > 2 && /up to 1 level$/.test(level.info), JSON.stringify(level));
    await clean("finish test");
    // the tool library's form, after a reload
    await open();
    await click("#tree .tree-lib .tree-label, #tree [data-act=library]");
    // (fde21d4's full run, 6 browsers at once: this check failed with nothing to say, its list read
    // empty; alone it passed. The library's table and the tool's form are waited for, not slept on,
    // and a failure says what was on the screen.)
    const rowOf = "[...document.querySelectorAll('#toolTable tr')].findIndex((r) => " + JSON.stringify(ballOpt) + " === r.querySelector('td')?.textContent)";
    await waitFor(async () => (await read(rowOf)) >= 0, "the ball in the library's table", 30000).catch(() => {});
    const row = await read(rowOf);
    await click(`#toolTable tr:nth-child(${row + 1}) [data-edit]`);
    const formOf = "(() => { const e = document.getElementById('tfFinishList'); if (!e) return null; e.scrollIntoView({ block: 'center' }); return e.innerText; })()";
    await waitFor(async () => /aluminium/i.test((await read(formOf)) || ""), "the tool's finish profiles", 30000).catch(() => {});
    const inForm = (await read(formOf)) ?? "";
    const grades = await where("#tfFinishList button", "Grades");
    await shot("finish_library");
    const saw = await read(`(() => { const f = document.getElementById('tfFinishList'); const t = [...document.querySelectorAll('#toolTable tr')]; return { row: ${row}, rows: t.length, ball: ${JSON.stringify(ballOpt)}, names: t.slice(0, 8).map((r) => r.querySelector('td')?.textContent || ''), form: !!f, shown: !!f && f.getBoundingClientRect().width > 0, list: f ? f.innerText.slice(0, 300) : null, buttons: f ? [...f.querySelectorAll('button')].map((b) => b.textContent.trim()) : [], title: document.querySelector('#toolForm h3, #toolForm legend, .tool-form-title')?.textContent || '' }; })()`);
    const ok = /aluminium/i.test(inForm) && /grades 5, 4/.test(inForm) && !!grades;
    check("finish test: the profile in the tool's form in the library, after a reload, with Grades to see them again", ok, ok ? inForm : JSON.stringify({ ...saw, grades: !!grades }));
  }

  // (Mar: the finish test on 3.2 mm stock with a 2 mm ball, its domes and dishes each in a cell of
  // their own) the wizard's plate made from finish_test_plate.scad at the stock typed: the stock its
  // box, nothing to face, each dome's and dish's operation a pick of its own cell, each cutting there
  if (want("finish test on the plate of its .scad")) {
    await S("Page.navigate", { url });
    await waitFor(() => read("!!document.getElementById('status') && !/Loading engine/i.test(document.getElementById('status').textContent) && document.body.dataset.state !== 'busy'"), "the app", 120000 * SLACK);
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    await click("#menuTools > summary");
    await sleep(250);
    await click("#menuTools button", "^Finish test\\.\\.\\.$");
    await sleep(500);
    const pick = (name, re) => read(`(() => { const s = document.querySelector('#finishWizard [name=${name}]'); const o = [...s.options].find((o) => ${re}.test(o.textContent)); if (!o) return ''; s.value = o.value; s.dispatchEvent(new Event('change', { bubbles: true })); return o.textContent; })()`);
    const ball = await pick("ball", "/metal 2 x 6/i");
    await click("#finishWizard [name=material]");
    for (const ch of "aluminium") await type(ch);
    await key("Tab");
    await sleep(1500);
    const flat = await pick("flat", "/Spiral O Metal 2 x/i");
    const plate = await read("(() => { const vis = (e) => !!e && !e.closest('.hidden'); return { made: document.querySelector('#finishWizard [name=plate]').value, fields: [...document.querySelectorAll('#ftScad input')].filter(vis).map((e) => e.name), scad: !!document.querySelector('#ftScad a[download]') }; })()");
    check("finish test: its wizard makes the plate of its .scad at first, its sizes asked, the .scad offered", plate.made === "scad" && plate.fields.includes("block_h") && plate.fields.includes("dome_d") && plate.scad, JSON.stringify(plate));
    await click("#finishWizard [name=block_h]");
    await key("a", 2);
    for (const ch of "3.2") await type(ch);
    await key("Tab");
    await click("#ftCreate");
    await waitFor(() => where("#finishLayout h3", "layout"), "the layout", 300000 * SLACK).catch(() => {});
    await sleep(600);
    const err0 = await read("document.getElementById('ftError')?.classList.contains('hidden') === false ? document.getElementById('ftError').textContent : ''");
    if (await where("#finishLayout button", "^Close$")) await click("#finishLayout button", "^Close$");
    await waitFor(() => read("document.body.dataset.state !== 'busy' && window.__marcam.planIdle() && !!window.__marcam.state.result && [...document.querySelectorAll('#tree .tree-op:not(.off) .op-state')].every((e) => ['planned', 'empty', 'error'].includes(e.dataset.state))"), "planned", 600000 * SLACK).catch(() => {});
    await settled();
    await shot("finish_scad_plate");
    const made = await read(`JSON.stringify((() => {
      const st = window.__marcam.state, s = st.tree.doc.setups[0];
      const times = {};
      for (const p of st.result?.programs || []) for (const o of p.time?.ops || []) times[o.id] = Math.round(o.seconds);
      // each operation's moves: the middle of their X Y box
      const mid = {};
      for (const p of st.result?.programs || []) {
        const ops = (p.toolpath?.ops || []).filter((o) => o.start != null).sort((a, b) => a.start - b.start);
        ops.forEach((o, k) => {
          const end = k + 1 < ops.length ? ops[k + 1].start : p.toolpath.points.length / 4;
          let x0 = Infinity, x1 = -Infinity, y0 = Infinity, y1 = -Infinity;
          for (let i = o.start; i < end; i++) { const x = p.toolpath.points[4 * i], y = p.toolpath.points[4 * i + 1]; x0 = Math.min(x0, x); x1 = Math.max(x1, x); y0 = Math.min(y0, y); y1 = Math.max(y1, y); }
          mid[o.id] = [+((x0 + x1) / 2).toFixed(1), +((y0 + y1) / 2).toFixed(1)];
        });
      }
      const states = Object.fromEntries([...document.querySelectorAll('#tree .tree-op')].map((e) => [e.dataset.op, e.querySelector('.op-state')?.dataset.state]));
      return { stock: s.stock, part: st.tree.doc.models[0]?.file, ops: s.operations.map((o) => ({ id: o.id, name: o.name, picks: o.picks?.length ?? null, faces: (o.geometry || []).find((g) => g.kind === 'faces')?.ids?.length ?? 0, s: times[o.id] ?? null, at: mid[o.id] ?? null, state: states[o.id] })) };
    })())`).then(JSON.parse);
    const cells = made.ops.filter((o) => /^(Dome|Dish) /.test(o.name));
    const apart = cells.every((a, i) => cells.every((b, k) => k <= i || !a.at || !b.at || Math.hypot(a.at[0] - b.at[0], a.at[1] - b.at[1]) > 5));
    const st = made.stock;
    check("finish test on the plate of its .scad (2 mm ball, 3.2 mm stock): the stock its box, flush, nothing to face; each dome and dish picked on its own cell, planned with its time, cutting there",
      !err0 && /2 x 6/.test(ball) && /2 x/.test(flat) && st.max[2] === 0 && Math.abs(st.min[2] + 3.2) < 1e-6 && !made.ops.some((o) => /Face/.test(o.name)) && cells.length === 8 &&
      cells.every((o) => o.picks === 1 && o.faces > 0 && o.s > 0 && o.state === "planned") && apart,
      JSON.stringify({ err0, ball, flat, ...made }));
    // (Mar: "the roughing op should default to an adaptive rough with each pocket picked as a
    // geometry") its roughing: adaptive, its geometry the plate's pockets, each picked, listed in its form
    await click("#tree .tree-op .tree-label", "^Rough the pockets");
    await waitFor(() => where("#geometryList .geom-row"), "the roughing's geometry list", 30000).catch(() => {});
    const rough = await read("(() => { const s = window.__marcam.state.tree.doc.setups[0]; const o = s.operations.find((x) => /^Rough the pockets/.test(x.name || '')); return { pattern: o?.pattern, picks: o?.picks?.length ?? 0, faces: (o?.geometry || []).find((g) => g.kind === 'faces')?.ids?.length ?? 0, rows: [...document.querySelectorAll('#geometryList .geom-row')].map((e) => e.textContent.trim().slice(0, 40)), state: document.querySelector('#tree .tree-op.sel .op-state, #tree .tree-op .op-state')?.dataset.state }; })()");
    check("finish test on the plate of its .scad: its roughing an adaptive rough, each pocket picked as its geometry (listed in its form)",
      rough.pattern === "adaptive" && rough.picks >= 8 && rough.faces >= 8 && rough.rows.filter((r) => /^Pocket/.test(r)).length >= 8, JSON.stringify(rough));
    console.log(`      (the plate rendered in the page: ${JSON.stringify(await read("JSON.stringify(window.__marcam.finishPlate || null)"))})`);
    // (Mar: "a way to figure out the overall bounding box for a part") its Part pane says its size
    await click("#tree .tree-setup.active [data-act=part]");
    await waitFor(() => read("/^Size [0-9]/.test(document.getElementById('ptSize')?.textContent || '')"), "the part's size", 60000).catch(() => {});
    const size = await read("document.getElementById('ptSize')?.textContent || ''");
    check("the Part pane says the part's size as placed, and where it is", /^Size 63\.8 x 34\.9 x 3\.2 mm: X -31\.9 to 31\.9, Y -17\.45 to 17\.45, Z -3\.2 to 0$/.test(size), size);
    // Fit to part with Margin 0: the block the part's size, flush top and bottom
    await click("#tree .tree-setup.active [data-act=stock]");
    await settled();
    // (Margin is under the pane's More: opened as a person opens it)
    if (await read("(() => { const d = document.getElementById('stMargin')?.closest('details'); return !!d && !d.open; })()")) {
      await read("document.getElementById('stMargin')?.closest('details')?.scrollIntoView({ block: 'center' }), true");
      await click("#stMore > summary, #stockPane details > summary");
      await sleep(400);
    }
    // (typed as a person does; the pane drawn again meanwhile: typed again)
    for (let k = 0; k < 3 && (await read("document.getElementById('stMargin')?.value")) !== "0"; k++) {
      await click("#stMargin");
      await key("a", 2);
      await type("0");
      await sleep(400);
    }
    const typedMargin = await read("document.getElementById('stMargin')?.value");
    // (full-17: after Fit, the page said done and idle while the picks were found again where
    // the part is now, the edit not yet in the project; what was read then was the plan
    // before's) from the click until its plan is in, never idle with an edit not written: looked
    // at every 20 ms in the page
    await read(`(() => {
      const P = (window.__fitGap = { idle: [], looks: 0, stop: false });
      const r0 = window.__marcam.state.result;
      const tick = () => {
        if (P.stop) return;
        P.looks++;
        const st = window.__marcam.state;
        if (document.body.dataset.state !== 'busy' && window.__marcam.planIdle() && st.result === r0) {
          let job = null;
          try { job = JSON.stringify(JSON.parse(document.getElementById('job').value)); } catch {}
          if (st.tree?.doc && job !== JSON.stringify(st.tree.doc) && P.idle.length < 5) P.idle.push({ ms: Math.round(performance.now()), status: document.getElementById('status').textContent.slice(0, 80) });
        }
        setTimeout(tick, 20);
      };
      tick();
      return true;
    })()`);
    await click("#stFit");
    await waitFor(() => read("document.body.dataset.state !== 'busy'"), "fitted", 120000).catch(() => {});
    await sleep(800);
    const fit = await read("JSON.stringify(window.__marcam.state.tree.doc.setups[0].stock)").then(JSON.parse);
    const sz = (k) => +(fit.max[k] - fit.min[k]).toFixed(3);
    check("Fit to part with Margin 0: the block exactly the part's size, flush top and bottom", sz(0) === 63.8 && sz(1) === 34.9 && sz(2) === 3.2, JSON.stringify({ typedMargin, fit }));
    // (Mar: every operation to be picked again after the stock was resized and the part turned) its
    // cells follow: after Fit (the part moved into the new block), then turned about Z, each dome's
    // and dish's operation still picked, planned, cutting its own cell where it is now
    const cellsCut = async () => {
      await waitFor(() => read("document.body.dataset.state !== 'busy' && window.__marcam.planIdle() && !!window.__marcam.state.result"), "planned", 600000 * SLACK).catch(() => {});
      await settled();
      return read(`JSON.stringify((() => {
        const st = window.__marcam.state, s = st.tree.doc.setups[0];
        const mid = {};
        for (const p of st.result?.programs || []) {
          const ops = (p.toolpath?.ops || []).filter((o) => o.start != null).sort((a, b) => a.start - b.start);
          ops.forEach((o, k) => {
            const end = k + 1 < ops.length ? ops[k + 1].start : p.toolpath.points.length / 4;
            if (end <= o.start) return;
            let x0 = Infinity, x1 = -Infinity, y0 = Infinity, y1 = -Infinity;
            for (let i = o.start; i < end; i++) { const x = p.toolpath.points[4 * i], y = p.toolpath.points[4 * i + 1]; x0 = Math.min(x0, x); x1 = Math.max(x1, x); y0 = Math.min(y0, y); y1 = Math.max(y1, y); }
            mid[o.id] = [+((x0 + x1) / 2).toFixed(1), +((y0 + y1) / 2).toFixed(1)];
          });
        }
        const states = Object.fromEntries([...document.querySelectorAll('#tree .tree-op')].map((e) => [e.dataset.op, e.querySelector('.op-state')?.dataset.state]));
        return s.operations.filter((o) => /^(Dome|Dish) /.test(o.name)).map((o) => ({ name: o.name.slice(0, 8), picks: o.picks?.length ?? null, error: o.error || null, at: mid[o.id] ?? null, state: states[o.id] }));
      })())`).then(JSON.parse);
    };
    const followed = (cs) => cs.length === 8 && cs.every((o) => o.picks === 1 && !o.error && o.at && o.state === "planned") && cs.every((a, i) => cs.every((b, k) => k <= i || Math.hypot(a.at[0] - b.at[0], a.at[1] - b.at[1]) > 5));
    const afterFit = await cellsCut();
    const gap = await read("(() => { const P = window.__fitGap; P.stop = true; return JSON.stringify({ idle: P.idle, looks: P.looks }); })()").then(JSON.parse);
    check("finish test's plate: from Fit to part until its plan is in, the page busy, never idle with the edit not yet in the project", gap.looks > 0 && !gap.idle.length, JSON.stringify(gap));
    check("finish test's plate: after Fit to part moved it, each cell's operation still picked and cutting its own cell", followed(afterFit), JSON.stringify(afterFit));
    await click("#tree .tree-setup.active [data-act=part]");
    await settled();
    await click("[data-preset=turn][data-axis=Z][data-deg=\"-90\"]");
    await waitFor(() => read("!!window.__marcam.state.tree.doc.models.find((m) => m.kind === 'mesh')?.rotate"), "turned", 60000 * SLACK).catch(() => {});
    // (turned, the plate no longer lies in its block: fitted again, Margin 0, as a person does)
    await waitFor(() => read("document.body.dataset.state !== 'busy'"), "turned", 120000).catch(() => {});
    await click("#tree .tree-setup.active [data-act=stock]");
    await settled();
    if (await read("(() => { const d = document.getElementById('stMargin')?.closest('details'); return !!d && !d.open; })()")) {
      await click("#stMore > summary, #stockPane details > summary");
      await sleep(400);
    }
    await click("#stFit");
    await sleep(800);
    const afterTurn = await cellsCut();
    const turnedBlock = await read("JSON.stringify(window.__marcam.state.tree.doc.setups[0].stock)").then(JSON.parse);
    check("finish test's plate: turned -90° about Z and fitted again, each cell's operation still picked and cutting its own cell", followed(afterTurn) && Math.abs(turnedBlock.max[0] - turnedBlock.min[0] - 34.9) < 0.01, JSON.stringify({ afterTurn, turnedBlock }));
    await clean("the finish test on the plate of its .scad");
  }

  // (Mar: on the finish test's plate one dome picked four at once, and × and Clear all did not
  // take them away) cells alike (the plate of the .scad, no spread: mirror twins): a click on one
  // picks that one only; × takes it away; Clear all clears them
  // (Mar: "finish test: the 3.175 mm flat is too big for the plate's cells: rough with a flat no bigger
  // than the ball (2.000 mm)") the plate of its .scad, the 2 mm ball tested, roughed with the 3.175 mm
  // Spiral O: made, the ball roughing what the flat left before the domes and dishes, and the stock
  // simulated as clean as after a flat that fits (Spiral O 2 x 8)
  if (want("finish test with a flat bigger than the ball")) {
    const makeTest = async (flatRe) => {
      await S("Page.navigate", { url });
      await waitFor(() => read("!!document.getElementById('status') && !/Loading engine/i.test(document.getElementById('status').textContent) && document.body.dataset.state !== 'busy'"), "the app", 120000 * SLACK);
      await sleep(1000);
      await read("(() => { window.confirm = () => true; return true; })()");
      await click("#menuTools > summary");
      await sleep(250);
      await click("#menuTools button", "^Finish test\.\.\.$");
      await sleep(500);
      const pick = (name, re) => read(`(() => { const s = document.querySelector('#finishWizard [name=${name}]'); const o = [...s.options].find((o) => ${re}.test(o.textContent)); if (!o) return ''; s.value = o.value; s.dispatchEvent(new Event('change', { bubbles: true })); return o.textContent; })()`);
      const ball = await pick("ball", "/metal 2 x 6/i");
      await click("#finishWizard [name=material]");
      for (const ch of "aluminium") await type(ch);
      await key("Tab");
      await sleep(1500);
      const flat = await pick("flat", flatRe);
      await click("#finishWizard [name=block_h]");
      await key("a", 2);
      for (const ch of "3.2") await type(ch);
      await key("Tab");
      await click("#ftCreate");
      // (the wizard's line says "Making the plate..." while OpenSCAD renders it: not a refusal)
      const refused = "(() => { const e = document.getElementById('ftError'); return e && !e.classList.contains('hidden') && !/^Making the plate/.test(e.textContent) ? e.textContent : ''; })()";
      await waitFor(() => where("#finishLayout h3", "layout").then((x) => x || read(refused)), "the layout", 300000 * SLACK).catch(() => {});
      await sleep(600);
      const err = await read(refused);
      if (err) return { ball, flat, err };
      if (await where("#finishLayout button", "^Close$")) await click("#finishLayout button", "^Close$");
      await waitFor(() => read("document.body.dataset.state !== 'busy' && window.__marcam.planIdle() && !!window.__marcam.state.result && [...document.querySelectorAll('#tree .tree-op:not(.off) .op-state')].every((e) => ['planned', 'empty', 'error'].includes(e.dataset.state))"), "planned", 900000 * SLACK).catch(() => {});
      await settled();
      const ops = await read("[...document.querySelectorAll('#tree .tree-op')].map((e) => [e.querySelector('.tree-label')?.textContent.trim().replace(/\s+/g, ' ').slice(0, 60), e.querySelector('.op-state')?.dataset.state])");
      // the stock simulated (its toggle), the summary's material left read off the screen, on the
      // domes' file: the stock as the whole job leaves it (the first file's is the roughing's)
      await click("#tabs button", "finish_test_2");
      await sleep(800);
      const verified = await read("document.querySelector('#issuesList .issues')?.textContent.trim() || ''");
      if ((await read("document.querySelector('#viewToggles button[data-v=stock]')?.getAttribute('aria-pressed')")) !== "true") await click("#viewToggles button[data-v=stock]");
      let said = "";
      const t0 = Date.now();
      while (Date.now() - t0 < 900000 * SLACK && !/material left max [0-9.]+ mm, mean [0-9.]+ mm/.test((said = await read("[...document.querySelectorAll('#summary *')].map((e) => e.textContent).find((t) => /^Simulated stock/.test(t)) || ''")))) await sleep(2000);
      await shot(`finish_big_flat_${/3\.175/.test(flat) ? "3175" : "2"}`);
      await click("#viewToggles button[data-v=stock]");
      const m = /material left max ([0-9.]+) mm, mean ([0-9.]+) mm/.exec(said);
      return { ball, flat, err, ops, verified, said, max: m ? +m[1] : null, mean: m ? +m[2] : null };
    };
    const big = await makeTest("/Spiral O Metal 3\.175 x 12/i");
    const fits = await makeTest("/Spiral O Metal 2 x 8/i");
    const rest = (big.ops || []).find(([l]) => /Rough what the flat left/.test(l || ""));
    check("finish test on the .scad plate, the 2 mm ball roughed with the 3.175 mm Spiral O: made (no refusal), the ball roughing what the flat left, every operation planned, the domes' file with no verifier issue",
      !big.err && /3\.175/.test(big.flat) && /2 x 6/.test(big.ball) && !!rest && /T2/.test(rest[0]) && big.ops.every(([, s]) => s === "planned") && /^Verifier: 0 issues/.test(big.verified), JSON.stringify(big).slice(0, 1500));
    check("finish test with the 3.175 mm flat: the stock simulated as clean as with a flat that fits (material left within 0.05 mm of the 2 mm flat's)",
      big.max != null && fits.max != null && big.max <= fits.max + 0.05 && big.mean <= fits.mean + 0.02, JSON.stringify({ big: [big.said, big.max, big.mean], fits: [fits.err, fits.said, fits.max, fits.mean] }));
    await clean("finish test with a flat bigger than the ball");
  }
  if (want("picks on cells alike")) {
    await S("Page.navigate", { url });
    await waitFor(() => read("!!document.getElementById('status') && !/Loading engine/i.test(document.getElementById('status').textContent) && document.body.dataset.state !== 'busy'"), "the app", 120000 * SLACK);
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    await read(`(async () => {
      const scad = await import('./scad.js');
      const text = await (await fetch('../tests/fixtures/dome_grid/ballnose_plate_2x2.scad')).text();
      const sp = await scad.scadParams(text);
      const out = await scad.scadToStl(text, sp, { fillet_r: 1, count_x: 2, count_y: 2, cell_walls: true, cell_spread: 0 });
      const libs = JSON.parse(localStorage.getItem('marcam.libraries') || '[]');
      const params = { ball: { library: 'my-tools', tool: 'ball-metal-2x6' }, flat: { library: 'my-tools', tool: 'spiral-o-metal-2x8' }, material: 'aluminium', rpm: 12000, feed: 500, scallops: [0.004, 0.01], feeds: [1, 1.3], over: 0, dome_d: 4 };
      const { result } = await window.__marcam.engine('wizardFinishTest', { params, machine: null, libraries: libs }, out.stl);
      await window.__marcam.project.openParsed({ project: result.project, mesh: out.stl, meshName: result.file, view: null }, null);
      return true;
    })()`);
    await waitFor(() => read("document.body.dataset.state !== 'busy' && window.__marcam.planIdle() && !!window.__marcam.state.result"), "planned", 600000 * SLACK).catch(() => {});
    await settled();
    const sel = () => read("JSON.stringify((() => { const t = window.__marcam.state.tree; return { sel: t.pick ? [...t.pick.sel] : null, geom: [...document.querySelectorAll('#geometryList .geom-row')].length }; })())").then(JSON.parse);
    await click("#tree .tree-op .tree-label", "Dome 2,1");
    await waitFor(() => read("!!window.__marcam.state.tree.pickMesh && !!window.__marcam.state.tree.pick?.list?.length"), "picking", 60000).catch(() => {});
    await settled();
    const before = await sel();
    // a cell alike its mirror twin: the first dome's surface, clicked from the top
    await read("window.__marcam.setView('top', {})");
    await sleep(1000);
    // (one inside a cell, seen from the top: a dome's or a dish's, not the block's sides)
    const candidates = await read("(() => { const l = window.__marcam.state.tree.pick.list; const sel = window.__marcam.state.tree.pick.sel; const twin = (x) => l.some((y) => y !== x && y.kind === x.kind && y.label === x.label); return l.filter((x) => x.kind === 'surface' && twin(x) && !sel.has(x.id) && x.data.z[1] < -0.05 && x.data.z[0] > -3).map((x) => x.id); })()");
    let target = "", at = null;
    for (const id of candidates) {
      at = await read(faceAt(`(x) => x.id === ${JSON.stringify(id)}`));
      if (at) {
        target = id;
        break;
      }
    }
    if (at) {
      await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: at[0], y: at[1] });
      await S("Input.dispatchMouseEvent", { type: "mousePressed", x: at[0], y: at[1], button: "left", clickCount: 1 });
      await S("Input.dispatchMouseEvent", { type: "mouseReleased", x: at[0], y: at[1], button: "left", clickCount: 1 });
    }
    await sleep(2500);
    await settled();
    const after = await sel();
    const added = (after.sel || []).filter((id) => !(before.sel || []).includes(id));
    check("cells alike: a click on one surface picks that one only, not its twins", !!at && added.length === 1 && added[0] === target, JSON.stringify({ target, at, before: before.sel, after: after.sel }));
    // × on its chip: gone, nothing else changed
    await click(`#pickChips [data-unpick="${target}"]`);
    await sleep(2000);
    await settled();
    const unpicked = await sel();
    check("cells alike: × on the pick takes that one away, the others as they were", JSON.stringify(unpicked.sel) === JSON.stringify(before.sel), JSON.stringify({ before: before.sel, now: unpicked.sel }));
    // Clear: every pick gone, and not back when the operation is shown again
    await click("#clearFaces");
    await sleep(2000);
    await settled();
    await click("#tree .tree-op .tree-label", "Dome 1,1");
    await sleep(1500);
    await click("#tree .tree-op .tree-label", "Dome 2,1");
    await waitFor(() => read("!!window.__marcam.state.tree.pick?.list?.length"), "picking", 60000).catch(() => {});
    await settled();
    const cleared = await read("JSON.stringify((() => { const t = window.__marcam.state.tree; const op = t.doc.setups[0].operations.find((o) => /Dome 2,1/.test(o.name)); return { sel: t.pick ? [...t.pick.sel] : null, picks: op.picks ?? null, faces: (op.geometry || []).filter((g) => g.kind === 'faces').length }; })())").then(JSON.parse);
    check("cells alike: Clear clears every pick, and they do not come back when the operation is shown again", (cleared.sel || []).length === 0 && !(cleared.picks || []).length && cleared.faces === 0, JSON.stringify(cleared));
    await shot("picks_alike");
    await clean("picks on cells alike");
  }
}
