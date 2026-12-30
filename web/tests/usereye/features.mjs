// usereye: the smaller features, each a short section: tool sequence, font text, ... v-carve inlays.
// Run by web/tests/usereye.mjs, in its order (after the views before it); the harness (the browser,
// check, shot, want, SECTION_S, the options) is ./common.mjs. The helpers it takes from the views
// before it come in `shared`.

import { join } from "node:path";
import { sleep, waitFor } from "../harness.mjs";
import { RESULT_TEXT, S, SLACK, SUMMARY_LINES, VISIBLE, appUp, check, clean, click, projectOpened, read, shot, testsDir, type, url, want } from "./common.mjs";

export default async function (shared) {
  const { opened, settled } = shared;
  // ---------------------------------------------------------------- tool sequence
  // (survey item 26) its before/after project opened as a person opens it: the after setup
  // (the 6 mm, then the 3.175 as rest roughing, as the wizard chose) plans clean
  if (want("tool sequence")) {
    const file = join(testsDir, "..", "..", "tests", "fixtures", "tool_sequence", "tool_sequence_before_after.marcam");
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    const doc = await S("DOM.getDocument");
    const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
    await S("DOM.setFileInputFiles", { files: [file], nodeId });
    await projectOpened();
    await opened();
    await click(`#tree .tree-setup[data-setup="after"] [data-act=setup]`);
    await waitFor(() => read("!!document.querySelector('#tree .tree-op[data-op=arough_2]')"), "the after setup's rest roughing", 60000 * SLACK);
    await click("#tree .tree-op[data-op=arough_2] .tree-label");
    await waitFor(() => read("window.__marcam.planIdle() && document.body.dataset.state !== 'busy'"), "planned", 300000 * SLACK).catch(() => {});
    await settled();
    const res = await read(`(() => { const vis = ${VISIBLE}; const t = ${SUMMARY_LINES}; return { tabs: [...document.querySelectorAll('#tabs button')].filter((b) => vis(b)).map((b) => b.textContent), red: t.filter((x) => /GOUGE/.test(x)).slice(0, 2), error: vis(document.getElementById('error')) ? document.getElementById('error').textContent : '' }; })()`);
    await shot("tool_sequence_after");
    check("tool sequence: the 6 mm then the 3.175 as rest planned clean", res.tabs.length >= 1 && res.tabs.every((x) => /OK/.test(x)) && !res.red.length && !res.error, JSON.stringify(res));
    await clean("tool sequence");
  }
  // ---------------------------------------------------------------- font text
  // (survey item 44) its before/after project opened as a person opens it: the after setup
  // (the plaque V-carved from DejaVu Sans's outlines) plans clean
  if (want("font text")) {
    const file = join(testsDir, "..", "..", "tests", "fixtures", "font_text", "font_text_before_after.marcam");
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    const doc = await S("DOM.getDocument");
    const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
    await S("DOM.setFileInputFiles", { files: [file], nodeId });
    await projectOpened();
    await opened();
    await click(`#tree .tree-setup[data-setup="after"] [data-act=setup]`);
    await waitFor(() => read("!!document.querySelector('#tree .tree-op[data-op=after1]')"), "the after setup's V-carve", 60000 * SLACK);
    await click("#tree .tree-op[data-op=after1] .tree-label");
    await waitFor(() => read("window.__marcam.planIdle() && document.body.dataset.state !== 'busy'"), "planned", 300000 * SLACK).catch(() => {});
    await settled();
    const res = await read(`(() => { const vis = ${VISIBLE}; const t = ${SUMMARY_LINES}; return { tabs: [...document.querySelectorAll('#tabs button')].filter((b) => vis(b)).map((b) => b.textContent), red: t.filter((x) => /GOUGE/.test(x)).slice(0, 2), error: vis(document.getElementById('error')) ? document.getElementById('error').textContent : '' }; })()`);
    await shot("font_text_after");
    check("font text: the plaque in DejaVu Sans planned clean", res.tabs.length >= 1 && res.tabs.every((x) => /OK/.test(x)) && !res.red.length && !res.error, JSON.stringify(res));
    await clean("font text");
  }
  // ---------------------------------------------------------------- more features
  // (survey item 44) its before/after project opened as a person opens it: the after setups
  // (features = "more": the slot, step, counterbore and side hole picked) plan clean
  if (want("more features")) {
    const file = join(testsDir, "..", "..", "tests", "fixtures", "more_features", "more_features_before_after.marcam");
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    const doc = await S("DOM.getDocument");
    const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
    await S("DOM.setFileInputFiles", { files: [file], nodeId });
    await projectOpened(3);
    await opened();
    const res = [];
    for (const [setup, op] of [["after", "after4"], ["iafter", "iafter2"]]) {
      await click(`#tree .tree-setup[data-setup="${setup}"] [data-act=setup]`);
      await waitFor(() => read(`!!document.querySelector('#tree .tree-op[data-op=${op}]')`), `the ${setup} setup's operation`, 60000 * SLACK);
      await click(`#tree .tree-op[data-op=${op}] .tree-label`);
      await waitFor(() => read("window.__marcam.planIdle() && document.body.dataset.state !== 'busy'"), "planned", 300000 * SLACK).catch(() => {});
      await settled();
      res.push(await read(`(() => { const vis = ${VISIBLE}; const t = ${SUMMARY_LINES}; return { tabs: [...document.querySelectorAll('#tabs button')].filter((b) => vis(b)).map((b) => b.textContent), red: t.filter((x) => /GOUGE/.test(x)).slice(0, 2), error: vis(document.getElementById('error')) ? document.getElementById('error').textContent : '' }; })()`));
      await shot(`more_features_${setup}`);
    }
    check("more features: the after setups (block, shaft) planned clean", res.every((r) => r.tabs.length >= 1 && r.tabs.every((x) => /OK/.test(x)) && !r.red.length && !r.error), JSON.stringify(res));
    await clean("more features");
  }
  // ---------------------------------------------------------------- changer fit
  // (survey item 44) its before/after project opened as a person opens it: the after setup,
  // eight tools fitted into the Carvera's 6 slots, plans with no machine error
  if (want("changer fit")) {
    const file = join(testsDir, "..", "..", "tests", "fixtures", "changer_fit", "changer_fit_before_after.marcam");
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    const doc = await S("DOM.getDocument");
    const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
    await S("DOM.setFileInputFiles", { files: [file], nodeId });
    await projectOpened();
    await opened();
    await click(`#tree .tree-setup[data-setup="after"] [data-act=setup]`);
    await waitFor(() => read("!!document.querySelector('#tree .tree-op[data-op=after9]')"), "the after setup's operations", 60000 * SLACK);
    await click("#tree .tree-op[data-op=after9] .tree-label");
    await waitFor(() => read("window.__marcam.planIdle() && document.body.dataset.state !== 'busy'"), "planned", 300000 * SLACK).catch(() => {});
    await settled();
    const res = await read(`(() => { const vis = ${VISIBLE}; const t = ${SUMMARY_LINES}; return { tabs: [...document.querySelectorAll('#tabs button')].filter((b) => vis(b)).map((b) => b.textContent), red: t.filter((x) => /GOUGE/.test(x)).slice(0, 2), slots: /the tool changer has slots/.test(document.body.innerText), error: vis(document.getElementById('error')) ? document.getElementById('error').textContent : '' }; })()`);
    await shot("changer_fit_after");
    check("changer fit: the after setup planned clean, no slot error", !res.slots && res.tabs.length >= 1 && res.tabs.every((x) => /OK/.test(x)) && !res.red.length && !res.error, JSON.stringify(res));
    await clean("changer fit");
  }
  // ---------------------------------------------------------------- arcs at one A
  // (survey item 26) its before/after project opened as a person opens it: the after setup's
  // rotary finish, Arc fit set, plans clean
  if (want("arcs at one A")) {
    const file = join(testsDir, "..", "..", "tests", "fixtures", "rotary_arcs", "arcs_before_after.marcam");
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    const doc = await S("DOM.getDocument");
    const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
    await S("DOM.setFileInputFiles", { files: [file], nodeId });
    await projectOpened();
    await opened();
    await click(`#tree .tree-setup[data-setup="after"] [data-act=setup]`);
    await waitFor(() => read("!!document.querySelector('#tree .tree-op[data-op=after1]')"), "the after setup's operation", 60000 * SLACK);
    await click("#tree .tree-op[data-op=after1] .tree-label");
    await waitFor(() => read("window.__marcam.planIdle() && document.body.dataset.state !== 'busy'"), "planned", 300000 * SLACK).catch(() => {});
    await settled();
    const res = await read(`(() => { const vis = ${VISIBLE}; const f = document.querySelector('#opForm [name=arc_fit]'); const t = ${SUMMARY_LINES}; return { tabs: [...document.querySelectorAll('#tabs button')].filter((b) => vis(b)).map((b) => b.textContent), red: t.filter((x) => /GOUGE/.test(x)).slice(0, 2), error: vis(document.getElementById('error')) ? document.getElementById('error').textContent : '', form: f ? f.checked : null }; })()`);
    await shot("arcs_after");
    check("arcs at one A: the after finish planned clean, Arc fit set", res.form === true && res.tabs.length >= 1 && res.tabs.every((x) => /OK/.test(x)) && !res.red.length && !res.error, JSON.stringify(res));
    await clean("arcs at one A");
  }
  // ---------------------------------------------------------------- g-code operation
  // (survey item 50) its before/after project opened as a person opens it: the after setup's
  // M0-only custom operation plans with no error (it was refused: no feed moves)
  if (want("g-code operation")) {
    const file = join(testsDir, "..", "..", "tests", "fixtures", "gcodeop", "gcode_before_after.marcam");
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    const doc = await S("DOM.getDocument");
    const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
    await S("DOM.setFileInputFiles", { files: [file], nodeId });
    await projectOpened();
    await opened();
    await click(`#tree .tree-setup[data-setup="after"] [data-act=setup]`);
    await waitFor(() => read("!!document.querySelector('#tree .tree-op[data-op=after3]')"), "the after setup's operation", 60000 * SLACK);
    await click("#tree .tree-op[data-op=after3] .tree-label");
    await waitFor(() => read("window.__marcam.planIdle() && document.body.dataset.state !== 'busy'"), "planned", 300000 * SLACK).catch(() => {});
    await settled();
    const res = await read(`(() => { const vis = ${VISIBLE}; const op = JSON.parse(document.getElementById('job').value).setups.flatMap((s) => s.operations).find((o) => o.id === 'after3'); const t = document.getElementById('tree').textContent; return { tabs: [...document.querySelectorAll('#tabs button')].filter((b) => vis(b)).map((b) => b.textContent), error: vis(document.getElementById('error')) ? document.getElementById('error').textContent : '', g: op ? op.gcode : null, refused: /no feed moves/.test(t + (vis(document.getElementById('error')) ? document.getElementById('error').textContent : '')) }; })()`);
    await shot("gcode_after");
    check("g-code operation: the M0-only operation planned, not refused", res.tabs.length >= 1 && !res.error && !res.refused && /M0/.test(res.g || ""), JSON.stringify(res));
    await clean("g-code operation");
  }
  // ---------------------------------------------------------------- rotary seam
  // (survey item 17) its before/after project opened as a person opens it: the after's rotary
  // pocket has its seam on the part, the project plans clean
  if (want("rotary seam")) {
    const file = join(testsDir, "..", "..", "tests", "fixtures", "rotary_seam", "seam_before_after.marcam");
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    const doc = await S("DOM.getDocument");
    const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
    await S("DOM.setFileInputFiles", { files: [file], nodeId });
    await projectOpened();
    await opened();
    // (the after setup starts folded: opened as a person does, a click on it)
    await click(`#tree .tree-setup[data-setup="after"] [data-act=setup]`);
    await waitFor(() => read("!!document.querySelector('#tree .tree-op[data-op=after1]')"), "the after setup's rotary pocket", 60000 * SLACK);
    await click("#tree .tree-op[data-op=after1] .tree-label");
    await waitFor(() => read("window.__marcam.planIdle() && document.body.dataset.state !== 'busy'"), "planned", 240000 * SLACK).catch(() => {});
    await settled();
    const form = await read("(() => { const f = document.getElementById('opForm'); return { seam: f?.elements['seam']?.value ?? null }; })()");
    const res = await read(`(() => { const vis = ${VISIBLE}; const t = ${SUMMARY_LINES}; return { tabs: [...document.querySelectorAll('#tabs button')].filter((b) => vis(b)).map((b) => b.textContent), red: t.filter((x) => /GOUGE/.test(x)).slice(0, 2), error: vis(document.getElementById('error')) ? document.getElementById('error').textContent : '' }; })()`);
    await shot("seam_after");
    check("rotary seam: the after's rotary pocket with its seam on the part, the project planned clean",
      form.seam === "part" && res.tabs.length >= 1 && res.tabs.every((x) => /OK/.test(x)) && !res.red.length && !res.error, JSON.stringify({ form, res }));
    await clean("rotary seam");
  }
  // ---------------------------------------------------------------- picked by contact
  // (survey item 2) its before/after project opened as a person opens it: the after setup's
  // rotary finish on the painted pad top, On faces by contact, plans clean
  if (want("picked by contact")) {
    const file = join(testsDir, "..", "..", "tests", "fixtures", "picked_contact", "contact_before_after.marcam");
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    const doc = await S("DOM.getDocument");
    const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
    await S("DOM.setFileInputFiles", { files: [file], nodeId });
    await projectOpened();
    await opened();
    await click(`#tree .tree-setup[data-setup="after"] [data-act=setup]`);
    await waitFor(() => read("!!document.querySelector('#tree .tree-op[data-op=after1]')"), "the after setup's operation", 60000 * SLACK);
    await click("#tree .tree-op[data-op=after1] .tree-label");
    await waitFor(() => read("window.__marcam.planIdle() && document.body.dataset.state !== 'busy'"), "planned", 300000 * SLACK).catch(() => {});
    await settled();
    const res = await read(`(() => { const vis = ${VISIBLE}; const f = document.querySelector('#opForm [name=on_faces_by]'); const t = ${SUMMARY_LINES}; return { tabs: [...document.querySelectorAll('#tabs button')].filter((b) => vis(b)).map((b) => b.textContent), red: t.filter((x) => /GOUGE/.test(x)).slice(0, 2), error: vis(document.getElementById('error')) ? document.getElementById('error').textContent : '', form: f ? f.value : null }; })()`);
    await shot("picked_contact_after");
    check("picked by contact: the after finish planned clean, On faces by contact", res.form === "contact" && res.tabs.length >= 1 && !res.red.length && !res.error, JSON.stringify(res));
    await clean("picked by contact");
  }
  // ---------------------------------------------------------------- rolling ball fillet
  // (survey item 8) its before/after project opened as a person opens it: it plans clean, the
  // after's fillet_find rolling_ball
  if (want("rolling ball fillet")) {
    const file = join(testsDir, "..", "..", "tests", "fixtures", "filleted_hub", "fillet_before_after.marcam");
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    const doc = await S("DOM.getDocument");
    const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
    await S("DOM.setFileInputFiles", { files: [file], nodeId });
    await waitFor(() => read("!!document.querySelector('#tree .tree-op[data-op=op2]')"), "the project opened", 120000 * SLACK);
    await opened();
    await click("#tree .tree-op[data-op=op2] .tree-label");
    await waitFor(() => read("window.__marcam.planIdle() && document.body.dataset.state !== 'busy'"), "planned", 600000 * SLACK).catch(() => {});
    await settled();
    const res = await read(`(() => { const vis = ${VISIBLE}; const op = JSON.parse(document.getElementById('job').value).setups.flatMap((s) => s.operations).find((o) => o.id === 'op2'); return { tabs: [...document.querySelectorAll('#tabs button')].filter((b) => vis(b)).map((b) => b.textContent), error: vis(document.getElementById('error')) ? document.getElementById('error').textContent : '', v: op ? op.fillet_find : null }; })()`);
    await shot("survey8_after");
    check("rolling ball fillet: the project planned, both programs, the after's fillet_find rolling_ball", res.tabs.length >= 1 && res.tabs.every((x) => /OK/.test(x)) && !res.error && res.v === "rolling_ball", JSON.stringify(res));
    await clean("rolling ball fillet");
  }
  // ---------------------------------------------------------------- short tour
  // (survey item 7) its before/after project opened as a person opens it: it plans clean, the
  // after's order tour
  if (want("short tour")) {
    const file = join(testsDir, "..", "..", "tests", "fixtures", "studded_bar", "order_before_after.marcam");
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    const doc = await S("DOM.getDocument");
    const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
    await S("DOM.setFileInputFiles", { files: [file], nodeId });
    await waitFor(() => read("!!document.querySelector('#tree .tree-op[data-op=op2]')"), "the project opened", 120000 * SLACK);
    await opened();
    await click("#tree .tree-op[data-op=op2] .tree-label");
    await waitFor(() => read("window.__marcam.planIdle() && document.body.dataset.state !== 'busy'"), "planned", 600000 * SLACK).catch(() => {});
    await settled();
    const res = await read(`(() => { const vis = ${VISIBLE}; const op = JSON.parse(document.getElementById('job').value).setups.flatMap((s) => s.operations).find((o) => o.id === 'op2'); return { tabs: [...document.querySelectorAll('#tabs button')].filter((b) => vis(b)).map((b) => b.textContent), error: vis(document.getElementById('error')) ? document.getElementById('error').textContent : '', v: op ? op.order : null }; })()`);
    await shot("survey7_after");
    check("short tour: the project planned, both programs, the after's order tour", res.tabs.length >= 1 && res.tabs.every((x) => /OK/.test(x)) && !res.error && res.v === "tour", JSON.stringify(res));
    await clean("short tour");
  }
  // ---------------------------------------------------------------- 3D chamfer
  // (survey item 42) its before/after project opened as a person opens it: the after chamfer's
  // edges "part" as set, the project plans clean
  if (want("3D chamfer")) {
    const file = join(testsDir, "..", "..", "tests", "fixtures", "deburr3d", "deburr3d_before_after.marcam");
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    const doc = await S("DOM.getDocument");
    const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
    await S("DOM.setFileInputFiles", { files: [file], nodeId });
    await projectOpened();
    await opened();
    // (the after setup may start folded: opened as a person does, a click on it)
    // (below the fold of a long tree, the setup scrolled to first, as a person scrolls to it)
    await read(`document.querySelector('#tree .tree-setup[data-setup="after"] [data-act=setup]')?.scrollIntoView({ block: "center" }) ?? true`);
    await sleep(200);
    await click(`#tree .tree-setup[data-setup="after"] [data-act=setup]`);
    await waitFor(() => read("!!document.querySelector('#tree .tree-op[data-op=after1]')"), "the after setup's operation", 60000 * SLACK);
    // (the tree settled after the setup opened, the op scrolled to, and clicked again if its form
    // did not open: a click while the tree redraws lands on what was there)
    await settled();
    const opCss = "#tree .tree-op[data-op=after1] .tree-label";
    await read(`document.querySelector('${opCss}')?.scrollIntoView({ block: "center" }) ?? true`);
    await sleep(300);
    await click(opCss);
    if (!(await waitFor(() => read("!!document.getElementById('opForm')"), "the op's form", 20000 * SLACK).catch(() => false))) await click(opCss);
    await waitFor(() => read("window.__marcam.planIdle() && document.body.dataset.state !== 'busy'"), "planned", 240000 * SLACK).catch(() => {});
    await settled();
    const form = await read("(() => { const f = document.getElementById('opForm'); return { edges: f?.elements['edges']?.value ?? null }; })()");
    const res = await read(`(() => { const vis = ${VISIBLE}; return { tabs: [...document.querySelectorAll('#tabs button')].filter((b) => vis(b)).map((b) => b.textContent), error: vis(document.getElementById('error')) ? document.getElementById('error').textContent : '' }; })()`);
    await shot("deburr3d_after");
    check("3D chamfer: the after chamfer's edges \"part\" as set, the project planned",
      form.edges === "part" && res.tabs.length >= 1 && res.tabs.every((x) => /OK/.test(x)) && !res.error, JSON.stringify({ form, res }));
    await clean("3D chamfer");
  }
  // ---------------------------------------------------------------- descents by stock
  // (survey item 45) its before/after project opened as a person opens it: the pocket's rest
  // finish has Descents: stock, the project plans clean
  if (want("descents by stock")) {
    const file = join(testsDir, "..", "..", "tests", "fixtures", "descents", "descents_before_after.marcam");
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    const doc = await S("DOM.getDocument");
    const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
    await S("DOM.setFileInputFiles", { files: [file], nodeId });
    await projectOpened();
    await opened();
    // (its setup may start folded: opened as a person does, a click on it)
    // (below the fold of a long tree, the setup scrolled to first, as a person scrolls to it)
    await read(`document.querySelector('#tree .tree-setup[data-setup="pocket_after"] [data-act=setup]')?.scrollIntoView({ block: "center" }) ?? true`);
    await sleep(200);
    await click(`#tree .tree-setup[data-setup="pocket_after"] [data-act=setup]`);
    await waitFor(() => read("!!document.querySelector('#tree .tree-op[data-op=pocket_after2]')"), "the pocket_after setup's operation", 60000 * SLACK);
    // (the tree settled after the setup opened, the op scrolled to, and clicked again if its form
    // did not open: a click while the tree redraws lands on what was there)
    await settled();
    const opCss = "#tree .tree-op[data-op=pocket_after2] .tree-label";
    await read(`document.querySelector('${opCss}')?.scrollIntoView({ block: "center" }) ?? true`);
    await sleep(300);
    await click(opCss);
    if (!(await waitFor(() => read("!!document.getElementById('opForm')"), "the op's form", 20000 * SLACK).catch(() => false))) await click(opCss);
    await waitFor(() => read("window.__marcam.planIdle() && document.body.dataset.state !== 'busy'"), "planned", 240000 * SLACK).catch(() => {});
    await settled();
    const form = await read("(() => { const f = document.getElementById('opForm'); return { d: f?.elements['descents']?.value ?? null }; })()");
    const res = await read(`(() => { const vis = ${VISIBLE}; const t = ${SUMMARY_LINES}; return { tabs: [...document.querySelectorAll('#tabs button')].filter((b) => vis(b)).map((b) => b.textContent), red: t.filter((x) => /GOUGE/.test(x)).slice(0, 2), error: vis(document.getElementById('error')) ? document.getElementById('error').textContent : '' }; })()`);
    await shot("descents_pocket_after");
    check("descents by stock: the pocket's rest finish with descents by the stock, the project planned clean",
      form.d === "stock" && res.tabs.length >= 1 && res.tabs.every((x) => /OK/.test(x)) && !res.red.length && !res.error, JSON.stringify({ form, res }));
    await clean("descents by stock");
  }
  // ---------------------------------------------------------------- flank cut
  // (survey item 26) its before/after project opened as a person opens it: the after setup
  // (the blades cut with the side of a flat end mill) plans clean, its Flank cut field on
  if (want("flank cut")) {
    const file = join(testsDir, "..", "..", "tests", "fixtures", "ruled_blades", "ruled_blades_before_after.marcam");
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    const doc = await S("DOM.getDocument");
    const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
    await S("DOM.setFileInputFiles", { files: [file], nodeId });
    await projectOpened();
    await opened();
    await click(`#tree .tree-setup[data-setup="after"] [data-act=setup]`);
    await waitFor(() => read("!!document.querySelector('#tree .tree-op[data-op=after1]')"), "the after setup's flank cut", 60000 * SLACK);
    await click("#tree .tree-op[data-op=after1] .tree-label");
    await waitFor(() => read("window.__marcam.planIdle() && document.body.dataset.state !== 'busy'"), "planned", 300000 * SLACK).catch(() => {});
    await settled();
    const res = await read(`(() => { const vis = ${VISIBLE}; const t = ${SUMMARY_LINES}; const f = document.querySelector('#opForm [name=flank]'); return { flank: f ? f.checked : null, tabs: [...document.querySelectorAll('#tabs button')].filter((b) => vis(b)).map((b) => b.textContent), red: t.filter((x) => /GOUGE/.test(x)).slice(0, 2), error: vis(document.getElementById('error')) ? document.getElementById('error').textContent : '' }; })()`);
    await shot("flank_cut_after");
    check("flank cut: the blades flank-cut, planned clean", res.flank === true && res.tabs.length >= 1 && res.tabs.every((x) => /OK/.test(x)) && !res.red.length && !res.error, JSON.stringify(res));
    await clean("flank cut");
  }
  // ---------------------------------------------------------------- feed from engagement
  // (survey item 15) its before/after project opened as a person opens it: both setups plan
  if (want("feed from engagement")) {
    const file = join(testsDir, "..", "..", "tests", "fixtures", "feedsched", "feedsched_before_after.marcam");
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    const doc = await S("DOM.getDocument");
    const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
    await S("DOM.setFileInputFiles", { files: [file], nodeId });
    await projectOpened();
    await opened();
    // (it opens on its first setup: the op's own setup made the active one)
    for (const sid of JSON.parse(await read("JSON.stringify([...document.querySelectorAll('#tree .tree-setup[data-setup]')].map((e) => e.dataset.setup))"))) {
      if (await read("!!document.querySelector('#tree .tree-op[data-op=after1]')")) break;
      await click(`#tree .tree-setup[data-setup="${sid}"] [data-act=setup]`);
      await sleep(1500);
    }
    await waitFor(() => read("!!document.querySelector('#tree .tree-op[data-op=after1]')"), "the after setup's operation", 60000 * SLACK);
    await click("#tree .tree-op[data-op=after1] .tree-label");
    await waitFor(() => read("window.__marcam.planIdle() && document.body.dataset.state !== 'busy'"), "planned", 240000 * SLACK).catch(() => {});
    await settled();
    const res = await read(`(() => { const vis = ${VISIBLE}; return { tabs: [...document.querySelectorAll('#tabs button')].filter((b) => vis(b)).map((b) => b.textContent), error: vis(document.getElementById('error')) ? document.getElementById('error').textContent : '' }; })()`);
    await shot("feedsched_after");
    check("feed from engagement: the project planned", res.tabs.length >= 1 && res.tabs.every((x) => /OK/.test(x)) && !res.error, JSON.stringify(res));
    await clean("feed from engagement");
  }
  // ---------------------------------------------------------------- short links
  // (survey item 16) its before/after project opened as a person opens it: both setups plan
  if (want("short links")) {
    const file = join(testsDir, "..", "..", "tests", "fixtures", "links", "links_before_after.marcam");
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    const doc = await S("DOM.getDocument");
    const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
    await S("DOM.setFileInputFiles", { files: [file], nodeId });
    await projectOpened();
    await opened();
    // (the after setup may start folded: opened as a person does, a click on it)
    // (below the fold of a long tree, the setup scrolled to first, as a person scrolls to it)
    await read(`document.querySelector('#tree .tree-setup[data-setup="after"] [data-act=setup]')?.scrollIntoView({ block: "center" }) ?? true`);
    await sleep(200);
    await click(`#tree .tree-setup[data-setup="after"] [data-act=setup]`);
    await waitFor(() => read("!!document.querySelector('#tree .tree-op[data-op=after1]')"), "the after setup's operation", 60000 * SLACK);
    await click("#tree .tree-op[data-op=after1] .tree-label");
    await waitFor(() => read("window.__marcam.planIdle() && document.body.dataset.state !== 'busy'"), "planned", 240000 * SLACK).catch(() => {});
    await settled();
    const res = await read(`(() => { const vis = ${VISIBLE}; return { tabs: [...document.querySelectorAll('#tabs button')].filter((b) => vis(b)).map((b) => b.textContent), error: vis(document.getElementById('error')) ? document.getElementById('error').textContent : '' }; })()`);
    await shot("links_after");
    check("short links: the project planned", res.tabs.length >= 1 && res.tabs.every((x) => /OK/.test(x)) && !res.error, JSON.stringify(res));
    await clean("short links");
  }
  // ---------------------------------------------------------------- rest levels
  // (survey item 26) its before/after project opened as a person opens it: the after setup's
  // 3D roughing, Rest levels 0.5 mm, plans clean
  if (want("rest levels")) {
    const file = join(testsDir, "..", "..", "tests", "fixtures", "rest_levels", "rest_levels_before_after.marcam");
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    const doc = await S("DOM.getDocument");
    const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
    await S("DOM.setFileInputFiles", { files: [file], nodeId });
    await projectOpened();
    await opened();
    await click(`#tree .tree-setup[data-setup="after"] [data-act=setup]`);
    await waitFor(() => read("!!document.querySelector('#tree .tree-op[data-op=after1]')"), "the after setup's operation", 60000 * SLACK);
    await click("#tree .tree-op[data-op=after1] .tree-label");
    await waitFor(() => read("window.__marcam.planIdle() && document.body.dataset.state !== 'busy'"), "planned", 600000 * SLACK).catch(() => {});
    await settled();
    const res = await read(`(() => { const vis = ${VISIBLE}; const f = document.querySelector('#opForm [name=rest_step]'); const t = ${SUMMARY_LINES}; return { tabs: [...document.querySelectorAll('#tabs button')].filter((b) => vis(b)).map((b) => b.textContent), red: t.filter((x) => /GOUGE/.test(x)).slice(0, 2), error: vis(document.getElementById('error')) ? document.getElementById('error').textContent : '', form: f ? f.value : null }; })()`);
    await shot("rest_levels_after");
    check("rest levels: the after 3D roughing planned clean, Rest levels 0.5 mm", Number(res.form) === 0.5 && res.tabs.length >= 1 && res.tabs.every((x) => /OK/.test(x)) && !res.red.length && !res.error, JSON.stringify(res));
    await clean("rest levels");
  }
  // ---------------------------------------------------------------- steep shallow split
  // (survey item 21) its before/after project opened as a person opens it: both setups plan
  if (want("steep shallow split")) {
    const file = join(testsDir, "..", "..", "tests", "fixtures", "steep", "steep_before_after.marcam");
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    const doc = await S("DOM.getDocument");
    const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
    await S("DOM.setFileInputFiles", { files: [file], nodeId });
    await projectOpened();
    await opened();
    // (its setup may start folded: opened as a person does, a click on it)
    await click(`#tree .tree-setup[data-setup="after"] [data-act=setup]`);
    await waitFor(() => read("!!document.querySelector('#tree .tree-op[data-op=araster]')"), "the after setup's operation", 60000 * SLACK);
    await click("#tree .tree-op[data-op=araster] .tree-label");
    await waitFor(() => read("window.__marcam.planIdle() && document.body.dataset.state !== 'busy'"), "planned", 240000 * SLACK).catch(() => {});
    await settled();
    const res = await read(`(() => { const vis = ${VISIBLE}; return { tabs: [...document.querySelectorAll('#tabs button')].filter((b) => vis(b)).map((b) => b.textContent), error: vis(document.getElementById('error')) ? document.getElementById('error').textContent : '' }; })()`);
    await shot("steep_after");
    check("steep shallow split: the project planned", res.tabs.length >= 1 && res.tabs.every((x) => /OK/.test(x)) && !res.error, JSON.stringify(res));
    await clean("steep shallow split");
  }
  // ---------------------------------------------------------------- waterline scallop
  // (survey item 30) its before/after project opened as a person opens it: the after setup's
  // waterline shows its Scallop as set, both setups plan clean
  if (want("waterline scallop")) {
    const file = join(testsDir, "..", "..", "tests", "fixtures", "cusp_dome", "cusp_levels_before_after.marcam");
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    const doc = await S("DOM.getDocument");
    const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
    await S("DOM.setFileInputFiles", { files: [file], nodeId });
    await projectOpened();
    await opened();
    // (its setup may start folded: opened as a person does, a click on it)
    await click(`#tree .tree-setup[data-setup="after"] [data-act=setup]`);
    await waitFor(() => read("!!document.querySelector('#tree .tree-op[data-op=after2]')"), "the after setup's operation", 60000 * SLACK);
    await click("#tree .tree-op[data-op=after2] .tree-label");
    await waitFor(() => read("window.__marcam.planIdle() && document.body.dataset.state !== 'busy'"), "planned", 600000 * SLACK).catch(() => {});
    await settled();
    const form = await read(`(() => { const f = document.getElementById('opForm'); if (!f) return null; const v = (n) => f.elements[n]?.value ?? null; return { scallop: v('scallop'), step_down: v('step_down') }; })()`);
    const res = await read(`(() => { const vis = ${VISIBLE}; const t = ${SUMMARY_LINES}; return { tabs: [...document.querySelectorAll('#tabs button')].filter((b) => vis(b)).map((b) => b.textContent), red: t.filter((x) => /GOUGE/.test(x)).slice(0, 2), error: vis(document.getElementById('error')) ? document.getElementById('error').textContent : '' }; })()`);
    await shot("cusp_levels_after");
    check("waterline scallop: the after waterline's Scallop 0.004 and step-down 1 as set, the project planned clean",
      !!form && +form.scallop === 0.004 && +form.step_down === 1 && res.tabs.length >= 1 && res.tabs.every((x) => /OK/.test(x)) && !res.red.length && !res.error, JSON.stringify({ form, res }));
    await clean("waterline scallop");
  }
  // ---------------------------------------------------------------- flat areas
  // (survey item 29) its before/after project opened as a person opens it: the after setup's
  // waterline shows Flat levels and Flat finish set, both setups plan clean
  if (want("flat areas")) {
    const file = join(testsDir, "..", "..", "tests", "fixtures", "flats", "flats_before_after.marcam");
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    const doc = await S("DOM.getDocument");
    const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
    await S("DOM.setFileInputFiles", { files: [file], nodeId });
    await projectOpened();
    await opened();
    // (it opens on its first setup: the op's own setup made the active one)
    for (const sid of JSON.parse(await read("JSON.stringify([...document.querySelectorAll('#tree .tree-setup[data-setup]')].map((e) => e.dataset.setup))"))) {
      if (await read("!!document.querySelector('#tree .tree-op[data-op=after2]')")) break;
      await click(`#tree .tree-setup[data-setup="${sid}"] [data-act=setup]`);
      await sleep(1500);
    }
    await waitFor(() => read("!!document.querySelector('#tree .tree-op[data-op=after2]')"), "the after setup's operation", 60000 * SLACK);
    await click("#tree .tree-op[data-op=after2] .tree-label");
    await waitFor(() => read("window.__marcam.planIdle() && document.body.dataset.state !== 'busy'"), "planned", 600000 * SLACK).catch(() => {});
    await settled();
    const form = await read(`(() => { const f = document.getElementById('opForm'); if (!f) return null; const v = (n) => { const e = f.elements[n]; return e ? (e.type === 'checkbox' ? e.checked : e.value) : null; }; return { flat_levels: v('flat_levels'), flat_finish: v('flat_finish') }; })()`);
    const res = await read(`(() => { const vis = ${VISIBLE}; const t = ${SUMMARY_LINES}; return { tabs: [...document.querySelectorAll('#tabs button')].filter((b) => vis(b)).map((b) => b.textContent), red: t.filter((x) => /GOUGE/.test(x)).slice(0, 2), error: vis(document.getElementById('error')) ? document.getElementById('error').textContent : '' }; })()`);
    await shot("flats_after");
    check("flat areas: the after waterline's Flat levels and Flat finish set, the project planned clean",
      !!form && form.flat_levels === true && form.flat_finish === true && res.tabs.length >= 1 && res.tabs.every((x) => /OK/.test(x)) && !res.red.length && !res.error, JSON.stringify({ form, res }));
    await clean("flat areas");
  }
  // ---------------------------------------------------------------- skip flats
  // (survey item 29, Kiri:Moto's skip flats) its before/after project opened as a person opens it:
  // the after setup's parallel finish plans clean with Skip flats set
  if (want("skip flats")) {
    const file = join(testsDir, "..", "..", "tests", "fixtures", "flats", "skipflats_before_after.marcam");
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    const doc = await S("DOM.getDocument");
    const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
    await S("DOM.setFileInputFiles", { files: [file], nodeId });
    await projectOpened();
    await opened();
    await click(`#tree .tree-setup[data-setup="after"] [data-act=setup]`);
    await waitFor(() => read("!!document.querySelector('#tree .tree-op[data-op=after3]')"), "the after setup's operation", 60000 * SLACK);
    await click("#tree .tree-op[data-op=after3] .tree-label");
    await waitFor(() => read("window.__marcam.planIdle() && document.body.dataset.state !== 'busy'"), "planned", 600000 * SLACK).catch(() => {});
    await settled();
    const res = await read(`(() => { const vis = ${VISIBLE}; const f = document.querySelector('#opForm [name=skip_flats]'); const t = ${SUMMARY_LINES}; return { tabs: [...document.querySelectorAll('#tabs button')].filter((b) => vis(b)).map((b) => b.textContent), red: t.filter((x) => /GOUGE/.test(x)).slice(0, 2), error: vis(document.getElementById('error')) ? document.getElementById('error').textContent : '', form: f ? f.checked : null }; })()`);
    await shot("skipflats_after");
    check("skip flats: the after parallel finish planned clean, Skip flats set", res.form === true && res.tabs.length >= 1 && !res.red.length && !res.error, JSON.stringify(res));
    await clean("skip flats");
  }
  // ---------------------------------------------------------------- coastline links
  // (survey item 47) its before/after project opened as a person opens it: the after setup plans
  // clean with Links coast
  if (want("coastline links")) {
    const file = join(testsDir, "..", "..", "tests", "fixtures", "coast", "coast_before_after.marcam");
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    const doc = await S("DOM.getDocument");
    const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
    await S("DOM.setFileInputFiles", { files: [file], nodeId });
    await projectOpened();
    await opened();
    await click(`#tree .tree-setup[data-setup="after"] [data-act=setup]`);
    await waitFor(() => read("!!document.querySelector('#tree .tree-op[data-op=after1]')"), "the after setup's operation", 60000 * SLACK);
    await click("#tree .tree-op[data-op=after1] .tree-label");
    await waitFor(() => read("window.__marcam.planIdle() && document.body.dataset.state !== 'busy'"), "planned", 600000 * SLACK).catch(() => {});
    await settled();
    const res = await read(`(() => { const vis = ${VISIBLE}; const op = JSON.parse(document.getElementById('job').value).setups.flatMap((s) => s.operations).find((o) => o.id === 'after1'); const f = document.querySelector('#opForm [name=links]'); return { tabs: [...document.querySelectorAll('#tabs button')].filter((b) => vis(b)).map((b) => b.textContent), error: vis(document.getElementById('error')) ? document.getElementById('error').textContent : '', v: op ? op.links : null, form: f ? f.value : null }; })()`);
    await shot("coast_after");
    check("coastline links: the after setup planned, Links coast in its form", res.tabs.length >= 1 && !res.error && res.v === "coast" && res.form === "coast", JSON.stringify(res));
    await clean("coastline links");
  }
  // ---------------------------------------------------------------- corner arcs
  // (survey item 26) its before/after project opened as a person opens it: the after setup's
  // contour, Corners set to Round, plans clean
  if (want("corner arcs")) {
    const file = join(testsDir, "..", "..", "tests", "fixtures", "corner_arcs", "corner_arcs_before_after.marcam");
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    const doc = await S("DOM.getDocument");
    const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
    await S("DOM.setFileInputFiles", { files: [file], nodeId });
    await projectOpened();
    await opened();
    await click(`#tree .tree-setup[data-setup="after"] [data-act=setup]`);
    await waitFor(() => read("!!document.querySelector('#tree .tree-op[data-op=after2]')"), "the after setup's operations", 60000 * SLACK);
    await click("#tree .tree-op[data-op=after2] .tree-label");
    await waitFor(() => read("window.__marcam.planIdle() && document.body.dataset.state !== 'busy'"), "planned", 600000 * SLACK).catch(() => {});
    await settled();
    const res = await read(`(() => { const vis = ${VISIBLE}; const f = document.querySelector('#opForm [name=corners]'); const t = ${SUMMARY_LINES}; return { tabs: [...document.querySelectorAll('#tabs button')].filter((b) => vis(b)).map((b) => b.textContent), red: t.filter((x) => /GOUGE/.test(x)).slice(0, 2), error: vis(document.getElementById('error')) ? document.getElementById('error').textContent : '', form: f ? f.value : null }; })()`);
    await shot("corner_arcs_after");
    check("corner arcs: the after contour planned clean, Corners set to Round", res.form === "round" && res.tabs.length >= 1 && res.tabs.every((x) => /OK/.test(x)) && !res.red.length && !res.error, JSON.stringify(res));
    await clean("corner arcs");
  }
  // ---------------------------------------------------------------- thin walls
  // (survey item 44) its before/after project opened as a person opens it: the after setup's
  // contour, Order set to Level, plans clean
  if (want("thin walls")) {
    const file = join(testsDir, "..", "..", "tests", "fixtures", "thin_walls", "thin_walls_before_after.marcam");
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    const doc = await S("DOM.getDocument");
    const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
    await S("DOM.setFileInputFiles", { files: [file], nodeId });
    await projectOpened();
    await click(`#tree .tree-setup[data-setup="after"] [data-act=setup]`);
    await waitFor(() => read("!!document.querySelector('#tree .tree-op[data-op=after1]')"), "the after setup's operation", 60000 * SLACK);
    await click("#tree .tree-op[data-op=after1] .tree-label");
    await waitFor(() => read("window.__marcam.planIdle() && document.body.dataset.state !== 'busy'"), "planned", 300000 * SLACK).catch(() => {});
    await settled();
    const res = await read(`(() => { const vis = ${VISIBLE}; const f = document.querySelector('#opForm [name=order]'); const t = ${SUMMARY_LINES}; return { tabs: [...document.querySelectorAll('#tabs button')].filter((b) => vis(b)).map((b) => b.textContent), red: t.filter((x) => /GOUGE/.test(x)).slice(0, 2), error: vis(document.getElementById('error')) ? document.getElementById('error').textContent : '', form: f ? f.value : null }; })()`);
    await shot("thin_walls_after");
    check("thin walls: the after contour planned clean, Order set to Level", res.form === "level" && res.tabs.length >= 1 && res.tabs.every((x) => /OK/.test(x)) && !res.red.length && !res.error, JSON.stringify(res));
    await clean("thin walls");
  }
  // ---------------------------------------------------------------- workholding
  // (survey item 31) its before/after project opened as a person opens it: the setup with no
  // tabs says the part is cut loose; the after setup's tabs are placed auto, no such warning
  if (want("workholding")) {
    const file = join(testsDir, "..", "..", "tests", "fixtures", "holding", "holding_before_after.marcam");
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    const doc = await S("DOM.getDocument");
    const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
    await S("DOM.setFileInputFiles", { files: [file], nodeId });
    await projectOpened();
    // (the after setup may start folded: opened as a person does, a click on it)
    // (below the fold of a long tree, the setup scrolled to first, as a person scrolls to it)
    await read(`document.querySelector('#tree .tree-setup[data-setup="after"] [data-act=setup]')?.scrollIntoView({ block: "center" }) ?? true`);
    await sleep(200);
    await click(`#tree .tree-setup[data-setup="after"] [data-act=setup]`);
    await waitFor(() => read("!!document.querySelector('#tree .tree-op[data-op=after1]')"), "the after setup's operation", 60000 * SLACK);
    const said = async (op, setup) => {
      // (each op's setup opened first, scrolled to as a person scrolls, and the op too)
      const into = (css) => read(`document.querySelector('${css}')?.scrollIntoView({ block: "center" }) ?? true`);
      await into(`#tree .tree-setup[data-setup="${setup}"] [data-act=setup]`);
      await sleep(200);
      await click(`#tree .tree-setup[data-setup="${setup}"] [data-act=setup]`);
      await waitFor(() => read(`!!document.querySelector('#tree .tree-op[data-op=${op}]')`), `the ${setup} setup's operation`, 60000 * SLACK);
      await into(`#tree .tree-op[data-op=${op}] .tree-label`);
      await sleep(200);
      await click(`#tree .tree-op[data-op=${op}] .tree-label`);
      await waitFor(() => read("window.__marcam.planIdle() && document.body.dataset.state !== 'busy'"), "planned", 240000 * SLACK).catch(() => {});
      await settled();
      // (the jaw warning is in the bar under the views since Mar 2026-12-16, not in the summary:
      // read the summary's lines with the bar's as one text, as the other sections do)
      return read(RESULT_TEXT);
    };
    const loose = await said("loose1", "loose");
    await shot("holding_loose");
    const after = await said("after1", "after");
    const form = await read("document.getElementById('opForm')?.elements['tab_place']?.value ?? null");
    await shot("holding_after");
    check("workholding: no tabs said to be cut loose; the after contour's tabs auto, nothing said loose",
      /free of what the jaws hold/.test(loose) && !/free of what the jaws hold/.test(after) && form === "auto", JSON.stringify({ loose: (loose.match(/[^.]*free of what the jaws hold[^.]*/) || [""])[0], form }));
    await clean("workholding");
  }
  // ---------------------------------------------------------------- slot feed
  // (survey item 48) its before/after project opened as a person opens it: the after setup plans
  // clean, its contour with Ramp and Slot feed in its form
  if (want("slot feed")) {
    const file = join(testsDir, "..", "..", "tests", "fixtures", "slotfeed", "slot_before_after.marcam");
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    const doc = await S("DOM.getDocument");
    const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
    await S("DOM.setFileInputFiles", { files: [file], nodeId });
    await projectOpened(2);
    await click(`#tree .tree-setup[data-setup="after"] [data-act=setup]`);
    await waitFor(() => read("!!document.querySelector('#tree .tree-op[data-op=after2]')"), "the after setup's operation", 60000 * SLACK);
    await read(`document.querySelector('#tree .tree-op[data-op=after2]')?.scrollIntoView({ block: "center" }) ?? true`);
    await sleep(200);
    await click("#tree .tree-op[data-op=after2] .tree-label");
    await waitFor(() => read("window.__marcam.planIdle() && document.body.dataset.state !== 'busy'"), "planned", 300000 * SLACK).catch(() => {});
    await settled();
    // (the contour's own form, not the pocket's: both have Slot feed; only the contour has Spiral)
    await waitFor(() => read("!!document.querySelector('#tree form input[name=spiral]')"), "the after contour's form", 30000 * SLACK).catch(() => {});
    const res = await read(`(() => { const vis = ${VISIBLE}; const op = JSON.parse(document.getElementById('job').value).setups.flatMap((s) => s.operations).find((o) => o.id === 'after2'); const r = document.querySelector('#tree form input[name=spiral]') || document.querySelector('#opForm [name=spiral]'); const f = document.querySelector('#opForm [name=slot_feed]'); return { tabs: [...document.querySelectorAll('#tabs button')].filter((b) => vis(b)).map((b) => b.textContent), error: vis(document.getElementById('error')) ? document.getElementById('error').textContent : '', op: op ? [op.spiral, op.slot_feed] : null, form: [r ? r.checked : null, f ? f.value : null] }; })()`);
    await shot("slot_after");
    check("slot feed: the after contour planned, Spiral on and Slot feed 0.6 in its form", res.tabs.length >= 1 && !res.error && res.op && res.op[0] === true && res.op[1] === 0.6 && res.form[0] === true && Number(res.form[1]) === 0.6, JSON.stringify(res));
    await clean("slot feed");
  }
  // ---------------------------------------------------------------- corner rest
  // (survey item 33) its before/after project opened as a person opens it: the after rest finish
  // shows its passes along the corners, the project plans clean
  if (want("corner rest")) {
    const file = join(testsDir, "..", "..", "tests", "fixtures", "corner_rest", "corner_rest_before_after.marcam");
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    const doc = await S("DOM.getDocument");
    const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
    await S("DOM.setFileInputFiles", { files: [file], nodeId });
    await projectOpened();
    // (it opens on its first setup: the op's own setup made the active one)
    for (const sid of JSON.parse(await read("JSON.stringify([...document.querySelectorAll('#tree .tree-setup[data-setup]')].map((e) => e.dataset.setup))"))) {
      if (await read("!!document.querySelector('#tree .tree-op[data-op=after2]')")) break;
      await click(`#tree .tree-setup[data-setup="${sid}"] [data-act=setup]`);
      await sleep(1500);
    }
    await waitFor(() => read("!!document.querySelector('#tree .tree-op[data-op=after2]')"), "the after setup's operation", 60000 * SLACK);
    await click("#tree .tree-op[data-op=after2] .tree-label");
    await waitFor(() => read("window.__marcam.planIdle() && document.body.dataset.state !== 'busy'"), "planned", 600000 * SLACK).catch(() => {});
    await settled();
    const mode = await read("document.getElementById('opForm')?.elements['rest_mode']?.value ?? null");
    const res = await read(`(() => { const vis = ${VISIBLE}; const t = ${SUMMARY_LINES}; return { tabs: [...document.querySelectorAll('#tabs button')].filter((b) => vis(b)).map((b) => b.textContent), red: t.filter((x) => /GOUGE/.test(x)).slice(0, 2), error: vis(document.getElementById('error')) ? document.getElementById('error').textContent : '' }; })()`);
    await shot("corner_rest_after");
    check("corner rest: the after rest finish's passes along the corners, the project planned clean",
      mode === "corner" && res.tabs.length >= 1 && res.tabs.every((x) => /OK/.test(x)) && !res.red.length && !res.error, JSON.stringify({ mode, res }));
    await clean("corner rest");
  }
  // ---------------------------------------------------------------- contour walls
  // (survey item 28) its before/after project opened as a person opens it: the after setup's
  // contour shows its new fields as set (ramp, XY passes, finishing and spring pass, overlap,
  // tab ramp), plans clean with no plunge into the stock, the open groove traced
  if (want("contour walls")) {
    const file = join(testsDir, "..", "..", "tests", "fixtures", "contour_walls", "contour_walls_before_after.marcam");
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    const doc = await S("DOM.getDocument");
    const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
    await S("DOM.setFileInputFiles", { files: [file], nodeId });
    await projectOpened();
    // (its setup may start folded: opened as a person does, a click on it)
    // (below the fold of a long tree, the setup scrolled to first, as a person scrolls to it)
    await read(`document.querySelector('#tree .tree-setup[data-setup="after"] [data-act=setup]')?.scrollIntoView({ block: "center" }) ?? true`);
    await sleep(200);
    await click(`#tree .tree-setup[data-setup="after"] [data-act=setup]`);
    await waitFor(() => read("!!document.querySelector('#tree .tree-op[data-op=after2]')"), "the after setup's operation", 60000 * SLACK);
    await click("#tree .tree-op[data-op=after2] .tree-label");
    await waitFor(() => read("window.__marcam.planIdle() && document.body.dataset.state !== 'busy'"), "planned", 240000 * SLACK).catch(() => {});
    await settled();
    const form = await read(`(() => { const f = document.getElementById('opForm'); if (!f) return null; const v = (n) => { const e = f.elements[n]; return e ? (e.type === 'checkbox' ? e.checked : e.value) : null; }; return { ramp: v('ramp'), xy_passes: v('xy_passes'), finish_pass: v('finish_pass'), spring_pass: v('spring_pass'), lead_overlap: v('lead_overlap'), tab_ramp: v('tab_ramp'), open: v('open') }; })()`);
    const tabAt = await read("(() => { const st = window.__marcam.state; return (st.result?.programs || []).findIndex((p) => (p.toolpath?.ops || []).some((o) => o.id === 'after2')); })()");
    if (tabAt >= 0) await click(`#tabs button:nth-child(${tabAt + 1})`);
    await settled();
    // straight-down feeds below the top in the after program's G-code (the two at the full
    // depth come down in the slot already cut)
    const plunges = await read(`(() => { const p = (window.__marcam.state.result?.programs || [])[${tabAt}]; const g = (p?.gcode || '').split(String.fromCharCode(10)); let x = null, y = null, z = null, n = 0; for (const l of g) { const c = l.split('(')[0]; const m = /^G([0-3])\\b/.exec(c); const gx = c.match(/X(-?[0-9.]+)/), gy = c.match(/Y(-?[0-9.]+)/), gz = c.match(/Z(-?[0-9.]+)/); const nx = gx ? +gx[1] : x, ny = gy ? +gy[1] : y, nz = gz ? +gz[1] : z; if (m && m[1] === '1' && z !== null && nz < z - 1e-6 && nz < -0.01 && nx === x && ny === y) n++; if (m) { x = nx; y = ny; z = nz; } } return n; })()`);
    const res = await read(`(() => { const vis = ${VISIBLE}; const t = ${SUMMARY_LINES}; return { tabs: [...document.querySelectorAll('#tabs button')].filter((b) => vis(b)).map((b) => b.textContent), verifier: t.filter((x) => /^Verifier/.test(x)).sort((a, b) => a.length - b.length)[0] || '', gouge: t.filter((x) => /^Gouge check/.test(x)).sort((a, b) => a.length - b.length)[0] || '', red: t.filter((x) => /GOUGE/.test(x)).slice(0, 2), error: vis(document.getElementById('error')) ? document.getElementById('error').textContent : '' }; })()`);
    await shot("contour_walls_after");
    check("contour walls: the after contour's fields as set (ramp 3, 2 XY passes, finishing 0.2, spring pass, overlap 1, tab ramp 30), planned clean, at most the 2 descents in the cut slot",
      !!form && +form.ramp === 3 && +form.xy_passes === 2 && +form.finish_pass === 0.2 && form.spring_pass === true && +form.lead_overlap === 1 && +form.tab_ramp === 30 && form.open === false && plunges <= 2 && res.tabs.every((x) => /OK/.test(x)) && (!res.verifier || /0 issues/.test(res.verifier)) && !res.red.length && !res.error, JSON.stringify({ form, plunges, res }));
    await clean("contour walls");
  }
  // ---------------------------------------------------------------- a contour that clears the rest
  // (Mar, 2026-12-30: "cut out a box in stock but to clear the rest on the perimeter not just
  // follow the contour") a box in a larger block, its contour as it was; Clear width typed, then
  // Clear the rest ticked: planned again by itself each time, the path further out each time, the
  // simulated stock gone there and the box standing, clean; both off again, the first G-code again
  if (want("a contour that clears the rest")) {
    const file = join(testsDir, "..", "..", "tests", "fixtures", "contour_clear", "contour_clear.marcam");
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    const doc = await S("DOM.getDocument");
    const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
    await S("DOM.setFileInputFiles", { files: [file], nodeId });
    // (one setup, as the page's start example has: known by its operation's name)
    await waitFor(() => read("/Round the box/.test(document.querySelector('#tree .tree-op[data-op=op1]')?.textContent || '')"), "the contour in the tree", 60000 * SLACK);
    await projectOpened(0);
    await click("#tree .tree-op[data-op=op1] .tree-label");
    await waitFor(() => read("!!document.querySelector('#opForm [name=clear_rest]')"), "Clear the rest in the form", 60000 * SLACK);
    const planned = async () => {
      await sleep(1500);
      await waitFor(() => read("window.__marcam.planIdle() && document.body.dataset.state !== 'busy'"), "planned", 240000 * SLACK).catch(() => {});
      await settled();
    };
    const toggle = async (k, on) => {
      if ((await read(`document.querySelector('#viewToggles button[data-v=${k}]')?.getAttribute('aria-pressed') === 'true'`)) !== on) await click(`#viewToggles button[data-v=${k}]`);
    };
    // the G-code: how far its cuts below the top go in X and Y, and what the results say
    const state = () => read(`(() => { const vis = ${VISIBLE}; const t = ${SUMMARY_LINES}; const st = window.__marcam.state; const s = st.tree.doc.setups.find((x) => x.id === st.tree.setup); const op = s.operations.find((o) => o.id === 'op1'); const g = st.result?.programs?.[0]?.gcode || ''; let x = null, y = null, z = null; const box = [1e9, 1e9, -1e9, -1e9]; for (const l of g.split(String.fromCharCode(10))) { const c = l.split('(')[0]; const v = (a) => { const m = c.match(new RegExp(a + '(-?[0-9.]+)')); return m ? +m[1] : null; }; x = v('X') ?? x; y = v('Y') ?? y; z = v('Z') ?? z; if (/^G[123] /.test(c) && z < -0.01) { box[0] = Math.min(box[0], x); box[1] = Math.min(box[1], y); box[2] = Math.max(box[2], x); box[3] = Math.max(box[3], y); } } const f = document.getElementById('opForm').elements; const lines = (re) => t.filter((q) => re.test(q)).sort((a, b) => a.length - b.length)[0] || ''; return { width: op.clear_width ?? 0, rest: !!op.clear_rest, form: [f.clear_width?.value, f.clear_rest?.checked], shown: [vis(f.clear_width), vis(f.clear_rest)], box, gcode: g, tabs: [...document.querySelectorAll('#tabs button')].filter((b) => vis(b)).map((b) => b.textContent), verifier: lines(/^Verifier/), gouge: lines(/^Gouge check/), sim: lines(/^Simulated stock/), red: t.filter((q) => /GOUGE/.test(q)).slice(0, 2), error: vis(document.getElementById('error')) ? document.getElementById('error').textContent : '' }; })()`);
    // a picture of its paths and one of the simulated stock
    const look = async (name) => {
      await read("window.__marcam.setView('iso', {})");
      await toggle("stock", false);
      await sleep(1500);
      await shot(`contour_clear_${name}_paths`);
      await toggle("stock", true);
      await settled();
      await waitFor(() => read("document.body.dataset.state !== 'busy'"), "simulated", 120000 * SLACK).catch(() => {});
      await sleep(4000);
      await shot(`contour_clear_${name}_stock`);
      await toggle("stock", false);
    };
    const tell = (s) => JSON.stringify({ ...s, gcode: s.gcode.length });
    const good = (s) => s.gcode.length > 100 && s.tabs.length >= 1 && s.tabs.every((x) => /OK/.test(x)) && (!s.verifier || /0 issues/.test(s.verifier)) && (!s.gouge || /deepest 0\.0+ mm/.test(s.gouge)) && /deepest gouge 0\.000 mm; 0 rapid\(s\) through stock/.test(s.sim) && !s.red.length && !s.error;
    await planned();
    await look("plain");
    const plain = await state();
    check("a contour that clears the rest: Clear width (0) and Clear the rest (off) shown in the 2D contour's form without unfolding More; its path the box's own, 3 mm out",
      good(plain) && plain.shown.every(Boolean) && +plain.form[0] === 0 && plain.form[1] === false && plain.box[0] > 13 && plain.box[2] < 67, tell(plain));
    // Clear width typed as a person types it
    await read("document.querySelector('#opForm [name=clear_width]').scrollIntoView({ block: 'center' }), true");
    await click("#opForm [name=clear_width]");
    await read("document.querySelector('#opForm [name=clear_width]').select(), true");
    for (const ch of "10") await type(ch);
    await read("document.activeElement.blur(), true");
    await planned();
    await look("width_10");
    const wide = await state();
    // (the box at X20 to X60, Y17.5 to Y42.5: 10 mm out less the tool's radius)
    check("Clear width 10 typed: planned again by itself, the tool out to 7 mm from the box all round and no further, clean",
      good(wide) && wide.width === 10 && !wide.rest && [13, 10.5, 67, 49.5].every((v, k) => Math.abs(wide.box[k] - v) < 0.1), tell(wide));
    await read("document.querySelector('#opForm [name=clear_rest]').scrollIntoView({ block: 'center' }), true");
    await click("#opForm [name=clear_rest]");
    await planned();
    await look("rest");
    const rest = await state();
    // (the block X0 to X80, Y0 to Y60: within the tool's radius of every edge)
    check("Clear the rest ticked: planned again by itself, the tool out to all four edges of the block, clean",
      good(rest) && rest.rest && rest.width === 10 && rest.box[0] < 3 && rest.box[1] < 3 && rest.box[2] > 77 && rest.box[3] > 57, tell(rest));
    // both off again: the first G-code, to the letter
    await click("#opForm [name=clear_rest]");
    await planned();
    await click("#opForm [name=clear_width]");
    await read("document.querySelector('#opForm [name=clear_width]').select(), true");
    await type("0");
    await read("document.activeElement.blur(), true");
    await planned();
    const off = await state();
    check("both off again: the plain contour's G-code to the letter", off.gcode === plain.gcode && !off.rest && !off.width, tell(off));
    await clean("a contour that clears the rest");
  }
  // ---------------------------------------------------------------- rest pocket
  // (survey item 43) its before/after project opened as a person opens it: the rest pocket's
  // rest tool as set, the project plans clean
  if (want("rest pocket")) {
    const file = join(testsDir, "..", "..", "tests", "fixtures", "rest2d", "rest2d_before_after.marcam");
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    const doc = await S("DOM.getDocument");
    const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
    await S("DOM.setFileInputFiles", { files: [file], nodeId });
    await projectOpened();
    // (the after setup may start folded: opened as a person does, a click on it)
    // (below the fold of a long tree, the setup scrolled to first, as a person scrolls to it)
    await read(`document.querySelector('#tree .tree-setup[data-setup="after"] [data-act=setup]')?.scrollIntoView({ block: "center" }) ?? true`);
    await sleep(200);
    await click(`#tree .tree-setup[data-setup="after"] [data-act=setup]`);
    await waitFor(() => read("!!document.querySelector('#tree .tree-op[data-op=after1]')"), "the after setup's operation", 60000 * SLACK);
    // (the tree settled after the setup opened, the op scrolled to, and clicked again if its form
    // did not open: a click while the tree redraws lands on what was there)
    await settled();
    const opCss = "#tree .tree-op[data-op=after1] .tree-label";
    await read(`document.querySelector('${opCss}')?.scrollIntoView({ block: "center" }) ?? true`);
    await sleep(300);
    await click(opCss);
    if (!(await waitFor(() => read("!!document.getElementById('opForm')"), "the op's form", 20000 * SLACK).catch(() => false))) await click(opCss);
    await waitFor(() => read("window.__marcam.planIdle() && document.body.dataset.state !== 'busy'"), "planned", 240000 * SLACK).catch(() => {});
    await settled();
    const form = await read("(() => { const f = document.getElementById('opForm'); return { rest: f?.elements['rest_tool']?.value ?? null }; })()");
    const res = await read(`(() => { const vis = ${VISIBLE}; const t = ${SUMMARY_LINES}; return { tabs: [...document.querySelectorAll('#tabs button')].filter((b) => vis(b)).map((b) => b.textContent), red: t.filter((x) => /GOUGE/.test(x)).slice(0, 2), error: vis(document.getElementById('error')) ? document.getElementById('error').textContent : '' }; })()`);
    await shot("rest2d_after");
    check("rest pocket: the after pocket's rest tool 1 as set, the project planned clean",
      +form.rest === 1 && res.tabs.length >= 1 && res.tabs.every((x) => /OK/.test(x)) && !res.red.length && !res.error, JSON.stringify({ form, res }));
    await clean("rest pocket");
  }
  // ---------------------------------------------------------------- hole order
  // (survey item 34) its before/after project opened as a person opens it: the after drill's
  // order and chip break as set, the project plans clean
  if (want("hole order")) {
    const file = join(testsDir, "..", "..", "tests", "fixtures", "holes", "holes_before_after.marcam");
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    const doc = await S("DOM.getDocument");
    const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
    await S("DOM.setFileInputFiles", { files: [file], nodeId });
    await projectOpened();
    // (the after setup may start folded: opened as a person does, a click on it)
    // (below the fold of a long tree, the setup scrolled to first, as a person scrolls to it)
    await read(`document.querySelector('#tree .tree-setup[data-setup="after"] [data-act=setup]')?.scrollIntoView({ block: "center" }) ?? true`);
    await sleep(200);
    await click(`#tree .tree-setup[data-setup="after"] [data-act=setup]`);
    await waitFor(() => read("!!document.querySelector('#tree .tree-op[data-op=after1]')"), "the after setup's operation", 60000 * SLACK);
    // (the tree settled after the setup opened, the op scrolled to, and clicked again if its form
    // did not open: a click while the tree redraws lands on what was there)
    await settled();
    const opCss = "#tree .tree-op[data-op=after1] .tree-label";
    await read(`document.querySelector('${opCss}')?.scrollIntoView({ block: "center" }) ?? true`);
    await sleep(300);
    await click(opCss);
    if (!(await waitFor(() => read("!!document.getElementById('opForm')"), "the op's form", 20000 * SLACK).catch(() => false))) await click(opCss);
    await waitFor(() => read("window.__marcam.planIdle() && document.body.dataset.state !== 'busy'"), "planned", 240000 * SLACK).catch(() => {});
    await settled();
    const form = await read("(() => { const f = document.getElementById('opForm'); return { order: f?.elements['order']?.value ?? null, chip: f?.elements['chip_break']?.value ?? null }; })()");
    const res = await read(`(() => { const vis = ${VISIBLE}; const t = ${SUMMARY_LINES}; return { tabs: [...document.querySelectorAll('#tabs button')].filter((b) => vis(b)).map((b) => b.textContent), red: t.filter((x) => /GOUGE/.test(x)).slice(0, 2), error: vis(document.getElementById('error')) ? document.getElementById('error').textContent : '' }; })()`);
    await shot("holes_after");
    check("hole order: the after drill's shortest order and 0.3 chip break as set, the project planned clean",
      form.order === "shortest" && +form.chip === 0.3 && res.tabs.length >= 1 && res.tabs.every((x) => /OK/.test(x)) && !res.red.length && !res.error, JSON.stringify({ form, res }));
    await clean("hole order");
  }
  // ---------------------------------------------------------------- projected engrave
  // (survey item 44) its before/after project opened as a person opens it: the after setup
  // (the text projected onto the arch) plans clean, its Project field on
  if (want("projected engrave")) {
    const file = join(testsDir, "..", "..", "tests", "fixtures", "projected_engrave", "projected_engrave_before_after.marcam");
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    const doc = await S("DOM.getDocument");
    const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
    await S("DOM.setFileInputFiles", { files: [file], nodeId });
    await projectOpened();
    await click(`#tree .tree-setup[data-setup="after"] [data-act=setup]`);
    await waitFor(() => read("!!document.querySelector('#tree .tree-op[data-op=after1]')"), "the after setup's engraving", 60000 * SLACK);
    await click("#tree .tree-op[data-op=after1] .tree-label");
    await waitFor(() => read("window.__marcam.planIdle() && document.body.dataset.state !== 'busy'"), "planned", 300000 * SLACK).catch(() => {});
    await settled();
    const res = await read(`(() => { const vis = ${VISIBLE}; const t = ${SUMMARY_LINES}; const f = document.querySelector('#opForm [name=project]'); return { project: f ? f.checked : null, tabs: [...document.querySelectorAll('#tabs button')].filter((b) => vis(b)).map((b) => b.textContent), red: t.filter((x) => /GOUGE/.test(x)).slice(0, 2), error: vis(document.getElementById('error')) ? document.getElementById('error').textContent : '' }; })()`);
    await shot("projected_engrave_after");
    check("projected engrave: the text on the arch planned clean", res.project === true && res.tabs.length >= 1 && res.tabs.every((x) => /OK/.test(x)) && !res.red.length && !res.error, JSON.stringify(res));
    await clean("projected engrave");
  }
  // ---------------------------------------------------------------- trochoidal slots
  // (survey item 18) its before/after project opened as a person opens it: the after's adaptive
  // pocket has trochoidal slots, the project plans clean
  if (want("trochoidal slots")) {
    const file = join(testsDir, "..", "..", "tests", "fixtures", "narrow", "narrow_before_after.marcam");
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    const doc = await S("DOM.getDocument");
    const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
    await S("DOM.setFileInputFiles", { files: [file], nodeId });
    await projectOpened();
    // (the after setup may start folded: opened as a person does, a click on it)
    // (below the fold of a long tree, the setup scrolled to first, as a person scrolls to it)
    await read(`document.querySelector('#tree .tree-setup[data-setup="after"] [data-act=setup]')?.scrollIntoView({ block: "center" }) ?? true`);
    await sleep(200);
    await click(`#tree .tree-setup[data-setup="after"] [data-act=setup]`);
    await waitFor(() => read("!!document.querySelector('#tree .tree-op[data-op=after1]')"), "the after setup's operation", 60000 * SLACK);
    await click("#tree .tree-op[data-op=after1] .tree-label");
    await waitFor(() => read("window.__marcam.planIdle() && document.body.dataset.state !== 'busy'"), "planned", 240000 * SLACK).catch(() => {});
    await settled();
    const form = await read("(() => { const f = document.getElementById('opForm'); return { slots: f?.elements['slots']?.value ?? null }; })()");
    const res = await read(`(() => { const vis = ${VISIBLE}; const t = ${SUMMARY_LINES}; return { tabs: [...document.querySelectorAll('#tabs button')].filter((b) => vis(b)).map((b) => b.textContent), red: t.filter((x) => /GOUGE/.test(x)).slice(0, 2), error: vis(document.getElementById('error')) ? document.getElementById('error').textContent : '' }; })()`);
    await shot("narrow_after");
    check("trochoidal slots: the after's adaptive pocket with trochoidal slots, the project planned clean",
      form.slots === "trochoidal" && res.tabs.length >= 1 && res.tabs.every((x) => /OK/.test(x)) && !res.red.length && !res.error, JSON.stringify({ form, res }));
    await clean("trochoidal slots");
  }
  // ---------------------------------------------------------------- feature layer
  // (survey item 44, machining features) its before/after project opened as a person opens it:
  // the after setup's operations (on one feature, a key the app does not show) plan clean
  if (want("feature layer")) {
    const file = join(testsDir, "..", "..", "tests", "fixtures", "feature_layer", "feature_layer_before_after.marcam");
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    const doc = await S("DOM.getDocument");
    const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
    await S("DOM.setFileInputFiles", { files: [file], nodeId });
    await projectOpened();
    await click(`#tree .tree-setup[data-setup="after"] [data-act=setup]`);
    await waitFor(() => read("!!document.querySelector('#tree .tree-op[data-op=after1]')"), "the after setup's spotting", 60000 * SLACK);
    await click("#tree .tree-op[data-op=after1] .tree-label");
    await waitFor(() => read("window.__marcam.planIdle() && document.body.dataset.state !== 'busy'"), "planned", 300000 * SLACK).catch(() => {});
    await settled();
    const res = await read(`(() => { const vis = ${VISIBLE}; const t = ${SUMMARY_LINES}; return { tabs: [...document.querySelectorAll('#tabs button')].filter((b) => vis(b)).map((b) => b.textContent), red: t.filter((x) => /GOUGE/.test(x)).slice(0, 2), error: vis(document.getElementById('error')) ? document.getElementById('error').textContent : '' }; })()`);
    await shot("feature_layer_after");
    check("feature layer: the operations on a feature planned clean", res.tabs.length >= 1 && res.tabs.every((x) => /OK/.test(x)) && !res.red.length && !res.error, JSON.stringify(res));
    await clean("feature layer");
  }
  // ---------------------------------------------------------------- round finishing
  // (survey item 37) its before/after project opened as a person opens it: the radial
  // finish's pattern as set, every setup plans clean
  if (want("round finishing")) {
    const file = join(testsDir, "..", "..", "tests", "fixtures", "round_finish", "round_finish_before_after.marcam");
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    const doc = await S("DOM.getDocument");
    const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
    await S("DOM.setFileInputFiles", { files: [file], nodeId });
    await projectOpened();
    // (its setup may start folded: opened as a person does, a click on it)
    // (below the fold of a long tree, the setup scrolled to first, as a person scrolls to it)
    await read(`document.querySelector('#tree .tree-setup[data-setup="radial"] [data-act=setup]')?.scrollIntoView({ block: "center" }) ?? true`);
    await sleep(200);
    await click(`#tree .tree-setup[data-setup="radial"] [data-act=setup]`);
    await waitFor(() => read("!!document.querySelector('#tree .tree-op[data-op=radial1]')"), "the radial setup's operation", 60000 * SLACK);
    // (the tree settled after the setup opened, the op scrolled to, and clicked again if its form
    // did not open: a click while the tree redraws lands on what was there)
    await settled();
    const opCss = "#tree .tree-op[data-op=radial1] .tree-label";
    await read(`document.querySelector('${opCss}')?.scrollIntoView({ block: "center" }) ?? true`);
    await sleep(300);
    await click(opCss);
    if (!(await waitFor(() => read("!!document.getElementById('opForm')"), "the op's form", 20000 * SLACK).catch(() => false))) await click(opCss);
    await waitFor(() => read("window.__marcam.planIdle() && document.body.dataset.state !== 'busy'"), "planned", 240000 * SLACK).catch(() => {});
    await settled();
    const form = await read("(() => { const f = document.getElementById('opForm'); return { pattern: f?.elements['pattern']?.value ?? null }; })()");
    const res = await read(`(() => { const vis = ${VISIBLE}; const t = ${SUMMARY_LINES}; return { tabs: [...document.querySelectorAll('#tabs button')].filter((b) => vis(b)).map((b) => b.textContent), red: t.filter((x) => /GOUGE/.test(x)).slice(0, 2), error: vis(document.getElementById('error')) ? document.getElementById('error').textContent : '' }; })()`);
    await shot("round_finish_radial");
    check("round finishing: the radial finish's pattern as set, the project planned clean",
      form.pattern === "radial" && res.tabs.length >= 1 && res.tabs.every((x) => /OK/.test(x)) && !res.red.length && !res.error, JSON.stringify({ form, res }));
    await clean("round finishing");
  }
  // ---------------------------------------------------------------- bull nose
  // (survey item 41) its before/after project opened as a person opens it: both setups plan
  if (want("bull nose")) {
    const file = join(testsDir, "..", "..", "tests", "fixtures", "bullnose", "bullnose_before_after.marcam");
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    const doc = await S("DOM.getDocument");
    const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
    await S("DOM.setFileInputFiles", { files: [file], nodeId });
    await projectOpened();
    // (it opens on its first setup: the op's own setup made the active one)
    for (const sid of JSON.parse(await read("JSON.stringify([...document.querySelectorAll('#tree .tree-setup[data-setup]')].map((e) => e.dataset.setup))"))) {
      if (await read("!!document.querySelector('#tree .tree-op[data-op=after1]')")) break;
      await click(`#tree .tree-setup[data-setup="${sid}"] [data-act=setup]`);
      await sleep(1500);
    }
    await waitFor(() => read("!!document.querySelector('#tree .tree-op[data-op=after1]')"), "the after setup's operation", 60000 * SLACK);
    await click("#tree .tree-op[data-op=after1] .tree-label");
    await waitFor(() => read("window.__marcam.planIdle() && document.body.dataset.state !== 'busy'"), "planned", 240000 * SLACK).catch(() => {});
    await settled();
    const res = await read(`(() => { const vis = ${VISIBLE}; return { tabs: [...document.querySelectorAll('#tabs button')].filter((b) => vis(b)).map((b) => b.textContent), error: vis(document.getElementById('error')) ? document.getElementById('error').textContent : '' }; })()`);
    await shot("bullnose_after");
    check("bull nose: the project planned", res.tabs.length >= 1 && res.tabs.every((x) => /OK/.test(x)) && !res.error, JSON.stringify(res));
    await clean("bull nose");
  }
  // ---------------------------------------------------------------- corner reliefs
  // (survey item 49) its before/after project opened as a person opens it: the after setup plans
  // with no error, Corner relief dogbone in the pocket's form
  if (want("corner reliefs")) {
    const file = join(testsDir, "..", "..", "tests", "fixtures", "corners", "corner_before_after.marcam");
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    const doc = await S("DOM.getDocument");
    const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
    await S("DOM.setFileInputFiles", { files: [file], nodeId });
    await projectOpened(2);
    await click(`#tree .tree-setup[data-setup="after"] [data-act=setup]`);
    await waitFor(() => read("!!document.querySelector('#tree .tree-op[data-op=after1]')"), "the after setup's operation", 60000 * SLACK);
    await click("#tree .tree-op[data-op=after1] .tree-label");
    await waitFor(() => read("window.__marcam.planIdle() && document.body.dataset.state !== 'busy'"), "planned", 300000 * SLACK).catch(() => {});
    await settled();
    const res = await read(`(() => { const vis = ${VISIBLE}; const op = JSON.parse(document.getElementById('job').value).setups.flatMap((s) => s.operations).find((o) => o.id === 'after1'); const f = document.querySelector('#opForm [name=corner_relief]'); return { tabs: [...document.querySelectorAll('#tabs button')].filter((b) => vis(b)).map((b) => b.textContent), error: vis(document.getElementById('error')) ? document.getElementById('error').textContent : '', v: op ? op.corner_relief : null, form: f ? f.value : null }; })()`);
    await shot("corner_after");
    check("corner reliefs: the after pocket planned with no error, Corner relief dogbone in its form", res.tabs.length >= 1 && !res.error && res.v === "dogbone" && res.form === "dogbone", JSON.stringify(res));
    await clean("corner reliefs");
  }
  // ---------------------------------------------------------------- v-carve inlays
  // (survey item 32) its before/after project opened as a person opens it: the offset pocket and
  // the male plug show their fields as set, all three setups plan clean
  if (want("v-carve inlays")) {
    const file = join(testsDir, "..", "..", "tests", "fixtures", "vcarve_inlay", "vcarve_inlay_before_after.marcam");
    await S("Page.navigate", { url });
    await appUp();
    await sleep(1000);
    await read("(() => { window.confirm = () => true; return true; })()");
    const doc = await S("DOM.getDocument");
    const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
    await S("DOM.setFileInputFiles", { files: [file], nodeId });
    await projectOpened();
    // (its setup may start folded: opened as a person does, a click on it)
    // (below the fold of a long tree, the setup scrolled to first, as a person scrolls to it)
    await read(`document.querySelector('#tree .tree-setup[data-setup="plug"] [data-act=setup]')?.scrollIntoView({ block: "center" }) ?? true`);
    await sleep(200);
    await click(`#tree .tree-setup[data-setup="plug"] [data-act=setup]`);
    await waitFor(() => read("!!document.querySelector('#tree .tree-op[data-op=plug1]')"), "the plug setup's operation", 60000 * SLACK);
    const fields = async (op, setup) => {
      // (each op's setup opened first, scrolled to as a person scrolls, and the op too)
      const into = (css) => read(`document.querySelector('${css}')?.scrollIntoView({ block: "center" }) ?? true`);
      await into(`#tree .tree-setup[data-setup="${setup}"] [data-act=setup]`);
      await sleep(200);
      await click(`#tree .tree-setup[data-setup="${setup}"] [data-act=setup]`);
      await waitFor(() => read(`!!document.querySelector('#tree .tree-op[data-op=${op}]')`), `the ${setup} setup's operation`, 60000 * SLACK);
      await into(`#tree .tree-op[data-op=${op}] .tree-label`);
      await sleep(200);
      await click(`#tree .tree-op[data-op=${op}] .tree-label`);
      await waitFor(() => read("window.__marcam.planIdle() && document.body.dataset.state !== 'busy'"), "planned", 240000 * SLACK).catch(() => {});
      await settled();
      return read("(() => { const f = document.getElementById('opForm'); const v = (n) => f?.elements[n]?.value ?? null; return { pattern: v('vcarve_pattern'), inlay: v('inlay'), start: v('start_depth'), gap: v('glue_gap') }; })()");
    };
    const after = await fields("after1", "after");
    await shot("vcarve_offset_after");
    const plug = await fields("plug1", "plug");
    await shot("vcarve_male_plug");
    const res = await read(`(() => { const vis = ${VISIBLE}; const t = ${SUMMARY_LINES}; return { tabs: [...document.querySelectorAll('#tabs button')].filter((b) => vis(b)).map((b) => b.textContent), red: t.filter((x) => /GOUGE/.test(x)).slice(0, 2), error: vis(document.getElementById('error')) ? document.getElementById('error').textContent : '' }; })()`);
    check("v-carve inlays: the offset pocket and the male plug's fields as set, the project planned clean",
      after.pattern === "offset" && plug.inlay === "male" && +plug.start === 0.3 && +plug.gap === 0.1 && res.tabs.length >= 1 && res.tabs.every((x) => /OK/.test(x)) && !res.red.length && !res.error, JSON.stringify({ after, plug, res }));
    await clean("v-carve inlays");
  }
}
