// An operation added to a planned project: time until the new results are ready, and what the
// plan cache did (planned vs reused).   node web/tests/op_add_time.mjs --project <file|example>
import { existsSync } from "node:fs";
import { resolve } from "node:path";
import { sleep, startApp, waitFor } from "./harness.mjs";
const arg = (k, d) => (process.argv.includes(k) ? process.argv[process.argv.indexOf(k) + 1] : d);
const project = arg("--project", "knob");
const app = await startApp();
const { js, S } = app;
const out = { project };
try {
  const t0 = Date.now();
  if (existsSync(project)) {
    const doc = await S("DOM.getDocument");
    const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
    await S("DOM.setFileInputFiles", { files: [resolve(project)], nodeId });
  } else {
    await js(`document.getElementById('example').value = '${project}'; document.getElementById('loadExample').click(); true`);
  }
  await waitFor(() => js("document.body.dataset.state === 'done' && !!window.__marcam.state.result && window.__marcam.planIdle?.() !== false"), "planned", 900000);
  out.firstPlanMs = Date.now() - t0;
  out.before = await js("JSON.stringify(window.__marcam.state.result.plan_cache)");
  await sleep(2000);
  out.kind = await js(`(() => { const s = document.getElementById('treeAddType'); const o = [...s.options].find((o) => o.value === '${arg("--kind", "rotary_parallel")}') || s.options[0]; s.value = o.value; s.dispatchEvent(new Event('change', { bubbles: true })); window.__resBefore = window.__marcam.state.result; return o.value; })()`);
  const t1 = Date.now();
  await js("document.getElementById('treeAdd').click(); true");
  // (--tool <regex>: the new operation's tool changed to the first matching, as a person does
  // in its form, when the default tool cannot do it on this part)
  if (arg("--tool", null)) {
    await waitFor(() => js("!!document.getElementById('opForm')?.elements.tool"), "the op's form", 60000);
    out.tool = await js(`(() => { const t = document.getElementById('opForm').elements.tool; const o = [...t.options].find((o) => new RegExp(${JSON.stringify(arg("--tool", ""))}, 'i').test(o.textContent)); if (!o) return 'none of ' + [...t.options].map((o) => o.textContent).join(' | '); t.value = o.value; t.dispatchEvent(new Event('change', { bubbles: true })); return o.textContent; })()`);
  }
  const ok = await waitFor(() => js("document.body.dataset.state === 'done' && window.__marcam.state.result !== window.__resBefore && window.__marcam.state.result?.plan_cache != null"), "added and planned", +arg("--wait", 900000)).then(() => true, () => false);
  if (!ok) {
    out.stuck = await js("JSON.stringify({ status: document.getElementById('status').textContent, state: document.body.dataset.state, dialog: document.querySelector('dialog[open]')?.textContent.slice(0, 200) || null, pick: document.getElementById('pickNone')?.textContent || null, error: document.getElementById('error').textContent, same: window.__marcam.state.result === window.__resBefore, inFlight: window.__marcam.inFlight() })");
    const { data } = await S("Page.captureScreenshot", { format: "png" });
    (await import("node:fs")).writeFileSync(arg("--shot", "op_add_stuck.png"), Buffer.from(data, "base64"));
    throw new Error("not planned");
  }
  out.addReadyMs = Date.now() - t1;
  out.after = await js("JSON.stringify(window.__marcam.state.result.plan_cache)");
  out.errors = app.pageErrors();
} catch (e) { out.error = e.message; } finally { console.log(JSON.stringify(out)); await app.close(); process.exit(0); }
