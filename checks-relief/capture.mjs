// Scratch: Material left at rest and Surface finish, raw PNGs (no palette), one part a run.
//   WT=<worktree whose web/tests/harness.mjs to use> MARCAM_E2E_GPU=1 node capture.mjs --url http://127.0.0.1:8058/web/ --out <dir> --part knob|opimp|plaque [--tag a]
import { writeFileSync, mkdirSync } from "node:fs";
import { join } from "node:path";
import { pathToFileURL } from "node:url";
process.env.MARCAM_E2E_GPU ||= "1";
process.env.MARCAM_GPU_FREE_MB ||= "400";
const WT = process.env.WT;
const { startApp, sleep, waitFor } = await import(pathToFileURL(join(WT, "web/tests/harness.mjs")).href);
const argv = process.argv.slice(2);
const arg = (k, d) => (argv.includes(k) ? argv[argv.indexOf(k) + 1] : d);
const URL_ = arg("--url");
const OUT = arg("--out");
const PART = arg("--part");
const TAG = arg("--tag", "a");
mkdirSync(OUT, { recursive: true });
const PARTS = {
  knob: { example: "knob" },
  plaque: { example: "plaque" },
  opimp: { file: join(WT, "tests/fixtures/op_tests/op_impeller.marcam") },
};
const P = PARTS[PART];
const app = await startApp({ url: URL_ });
const js = (e) => app.js(e);
const T0 = Date.now();
const say = (w) => console.log(`[${((Date.now() - T0) / 1000).toFixed(0)} s] ${PART} ${w}`);
const info = { part: PART, url: URL_ };
let rc = 0;
try {
  await app.S("Emulation.setDeviceMetricsOverride", { width: 1400, height: 900, deviceScaleFactor: 1, mobile: false });
  await app.S("Emulation.setEmulatedMedia", { features: [{ name: "prefers-color-scheme", value: "light" }] });
  await app.open();
  await js("(() => { localStorage.clear(); sessionStorage.clear(); return true; })()");
  await app.open();
  await sleep(500);
  await js("(() => { window.confirm = () => true; return true; })()");
  const planned = () => waitFor(() => js("document.body.dataset.state === 'done' && window.__marcam.planIdle() && !!window.__marcam.state.result"), "planned", 900000);
  if (P.example) {
    await js(`(() => { const s = document.getElementById('example'); s.value = '${P.example}'; s.dispatchEvent(new Event('change', { bubbles: true })); document.getElementById('loadExample').click(); return true; })()`);
  } else {
    const doc = await app.S("DOM.getDocument");
    const { nodeId } = await app.S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
    await app.S("DOM.setFileInputFiles", { files: [P.file], nodeId });
  }
  await sleep(3000);
  await planned();
  say("planned");
  await sleep(1000);
  const toggle = async (title, on = true) => {
    const now = await js(`(() => { const b = [...document.querySelectorAll('.view-toggles button')].find((b) => /${title}/.test(b.title)); return b ? b.getAttribute('aria-pressed') === 'true' : null; })()`);
    if (now === null) throw new Error(`no view toggle "${title}"`);
    if (now !== on) await js(`(() => { [...document.querySelectorAll('.view-toggles button')].find((b) => /${title}/.test(b.title)).click(); return true; })()`);
    await sleep(300);
  };
  await toggle("Simulated stock");
  for (let i = 0; i < 3 && (await js("window.__marcam.machining.state.view.paths")) !== "off"; i++) { await js("document.querySelector('.view-toggles button[data-v=paths]').click()"); await sleep(300); }
  await waitFor(() => js("/Simulated stock:/.test(document.getElementById('summary').textContent) && !/not simulated yet/.test(document.getElementById('summary').textContent)"), "simulated", 600000).catch(() => {});
  say("simulated");
  await js("(() => { const o = window.__marcam.state.three.scene.getObjectByName('wcsTriad'); if (o) Object.defineProperty(o, 'visible', { get: () => false, set() {}, configurable: true }); return !!o; })()");
  const view = () => js("(() => { const r = document.getElementById('view3d').getBoundingClientRect(); return { x: r.left, y: r.top, width: r.width, height: r.height }; })()");
  const shot = async (name) => {
    const v = await view();
    const { data } = await app.S("Page.captureScreenshot", { format: "png", clip: { ...v, scale: 1 } });
    const f = join(OUT, `${PART}-${name}-${TAG}.png`);
    writeFileSync(f, Buffer.from(data, "base64"));
    say(`wrote ${f}`);
  };
  const whole = (finish) => waitFor(() => js(`(() => { const m = window.__marcam.machining.state; return m.exact?.uniforms.exLeftMode.value === 1 && ${finish ? "m.exact.quadMat.uniforms.uFinish.value === 1 &&" : ""} !!m.exact.complete && !m.busy && m.exact.quad.visible; })()`), "exact whole", 600000);
  const soft = await js("!!window.__marcam.machining.state.exactSkipped");
  if (soft) throw new Error("exact view skipped (software GL?)");
  await toggle("Material left");
  await whole(false);
  await sleep(2500);
  await whole(false);
  info.camera = JSON.parse(await js("(() => { const v = window.__marcam.state.three; return JSON.stringify({ pos: v.camera.position.toArray(), target: v.controls.target.toArray(), fov: v.camera.fov }); })()"));
  info.partSign = await js("window.__marcam.machining.state.exact.uniforms.exPartSign?.value");
  info.renderer = await js("(() => { const gl = window.__marcam.state.three.renderer.getContext(); const e = gl.getExtension('WEBGL_debug_renderer_info'); return e ? gl.getParameter(e.UNMASKED_RENDERER_WEBGL) : '?'; })()");
  info.tailLog = JSON.parse(await js("JSON.stringify(window.__marcam.exactTailLog || [])"));
  info.summary = await js("document.getElementById('summary').textContent.slice(0, 600)");
  await shot("matleft");
  await toggle("Surface finish");
  await whole(true);
  await sleep(2500);
  await whole(true);
  info.finishLegend = await js("(() => { const e = document.querySelector('[aria-label^=\"Surface finish\"]'); return e ? e.textContent.slice(0, 300) : null; })()");
  await shot("finish");
  info.errors = app.pageErrors?.();
} catch (e) {
  info.error = String(e.message || e);
  rc = 1;
  say("ERROR " + info.error);
}
writeFileSync(join(OUT, `${PART}-${TAG}.json`), JSON.stringify(info, null, 1));
await app.close();
process.exit(rc);
