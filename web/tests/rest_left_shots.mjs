// The stock at rest after planning (nothing clicked on the view), then Material left pressed on
// the view's toolbar: full-window shots with the toolbar.  --project --out --name --camera
import { existsSync, writeFileSync, mkdirSync } from "node:fs";
import { resolve, join } from "node:path";
import { sleep, startApp, waitFor } from "./harness.mjs";
const arg = (k, d) => (process.argv.includes(k) ? process.argv[process.argv.indexOf(k) + 1] : d);
const project = arg("--project", "knob"), out = resolve(arg("--out", ".")), name = arg("--name", "rest");
mkdirSync(out, { recursive: true });
const app = await startApp();
const { js, S } = app;
const snap = async (f) => { const { data } = await S("Page.captureScreenshot", { format: "png" }); writeFileSync(join(out, f), Buffer.from(data, "base64")); };
const press = async (sel) => { const p = await js(`(() => { const b = document.querySelector(${JSON.stringify(sel)}); const r = b.getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2]; })()`); for (const type of ["mouseMoved", "mousePressed", "mouseReleased"]) await S("Input.dispatchMouseEvent", { type, x: p[0], y: p[1], button: "left", clickCount: 1 }); };
const res = { project };
try {
  if (!(await js("window.__marcam.state.machining.view.stock"))) await press(".view-toggles button[data-v=stock]");
  if (existsSync(project)) {
    const doc = await S("DOM.getDocument");
    const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
    await S("DOM.setFileInputFiles", { files: [resolve(project)], nodeId });
  } else await js(`document.getElementById('example').value = '${project}'; document.getElementById('loadExample').click(); true`);
  await waitFor(() => js("document.body.dataset.state === 'done' && !!window.__marcam.state.result && window.__marcam.planIdle?.() !== false"), "planned", 900000);
  const cam = arg("--camera", null);
  if (cam) { const [px, py, pz, tx, ty, tz] = cam.split(",").map(Number); await js(`(() => { const v = window.__marcam.state.three; v.camera.position.set(${px}, ${py}, ${pz}); v.controls.target.set(${tx}, ${ty}, ${tz}); v.controls.update(); return true; })()`); }
  const done = () => waitFor(() => js("(() => { const m = window.__marcam.machining.state; return !m.expanded && !!m.exact?.complete && !!m.exact.quad.visible; })()"), "the exact stock", 300000);
  await done(); await sleep(500);
  await snap(`${name}_rest_paths.png`);
  for (let i = 0; i < 3 && (await js("window.__marcam.state.machining.view.paths")) !== "off"; i++) { await press(".view-toggles button[data-v=paths]"); await sleep(300); }
  await done(); await sleep(500);
  await snap(`${name}_rest.png`);
  await press(".view-toggles button[data-v=left]");
  await waitFor(() => js("(() => { const m = window.__marcam.machining.state; return m.exact?.uniforms.exLeftMode.value === 1 && !!m.exact.complete; })()"), "material left", 120000);
  await sleep(500);
  await snap(`${name}_material_left.png`);
  await press(".view-toggles button[data-v=left]");
  await sleep(300);
  for (let i = 0; i < 3 && (await js("window.__marcam.state.machining.view.paths")) !== "all"; i++) { await press(".view-toggles button[data-v=paths]"); await sleep(300); }
  res.ok = true;
} catch (e) { res.error = e.message; } finally { console.log(JSON.stringify(res)); await app.close(); process.exit(0); }
