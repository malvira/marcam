// Regenerates every image and GIF under docs/media from the real app, so the README's pictures
// can be refreshed at each stable release (docs/release.md, "Refreshing the media").
//
//   node scripts/media.mjs                      every capture but the --exact ones, written to docs/media
//   node scripts/media.mjs --only knob,flowline the captures whose name contains one of those words
//   node scripts/media.mjs --exact             adds the captures that need the sharp GPU views (the Material left overcut and Surface
//                                               finish); needs about 1 GB of free GPU memory. The others are drawn in software GL
//                                               (Material left as tiles), so they never depend on the GPU being free
//   node scripts/media.mjs --list               the captures, and the files each writes
//   node scripts/media.mjs --out <dir>          write somewhere else (to look before replacing)
//   node scripts/media.mjs --url <app url>      an app already served (a port other than 8000/8001
//                                               is yours; never use it on a server that is Mar's)
//
// It drives the app the way web/tests/usereye.mjs does: web/tests/harness.mjs starts a static
// server on a free port for this checkout and a headless Chrome over the DevTools protocol, the
// GPU asked for (MARCAM_E2E_GPU=1 is set here: Material left's and Surface finish's exact views
// need it), so run it inside chug's test lock, on a checkout whose engine is built:
//
//   sh scripts/build-wasm.sh
//   bash ~/ClaudeCode/pc-test-lock/pc-test-lock.sh media -- node scripts/media.mjs
//
// It needs ffmpeg (GIFs, and PNGs squeezed to a 256-colour palette). Every part shown is a public
// one that is in this repository (examples/, tests/fixtures/); nothing from fixtures-local or any
// other project of Mar's. Files stay small: PNGs a few hundred KB, GIFs under 3 MB each.
import { spawnSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, renameSync, rmSync, statSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
process.env.MARCAM_E2E_GPU ||= "1";
// (the GPU's free memory: the check for the timing tests, which these pictures are not)
process.env.MARCAM_GPU_FREE_MB ||= "256";
const { startApp, sleep, waitFor, root } = await import("../web/tests/harness.mjs");

const argv = process.argv.slice(2);
const arg = (k) => (argv.includes(k) ? argv[argv.indexOf(k) + 1] : null);
const OUT = arg("--out") || join(root, "docs", "media");
const ONLY = (arg("--only") || "").split(",").filter(Boolean);
const URL_ = arg("--url");
const EXACT = argv.includes("--exact");
const SCALE = Number(arg("--scale") || 1); // the page's pixel ratio for the PNGs
const GIF_SCALE = 1;
// (the page's pixel ratio is set once, before any page is opened: changing it later blanks the 3D canvas)
const FIX = (p) => join(root, "tests", "fixtures", p);
const OPT = (p) => join(root, "tests", "fixtures", "op_tests", p);

if (spawnSync("ffmpeg", ["-version"], { stdio: "ignore" }).status !== 0) {
  console.error("media.mjs needs ffmpeg on the PATH");
  process.exit(2);
}
mkdirSync(OUT, { recursive: true });
const tmp = mkdtempSync(join(tmpdir(), "marcam-media-"));
process.on("exit", () => { try { rmSync(tmp, { recursive: true, force: true }); } catch {} });

// ------------------------------------------------------------------ the app, driven
let app = null;
const js = (e) => app.js(e);
const kb = (n) => `${Math.round(statSync(n).size / 1024)} KB`;

/** A fresh page, then the project file opened through the page's file chooser as a person opens
 *  one (File > Open), planned. */
async function freshPage() {
  // (the view's toggles and the tool library are kept in the browser: every capture starts from a clean one)
  await app.open();
  await js("(() => { localStorage.clear(); sessionStorage.clear(); return true; })()");
  await app.open();
}
async function openFile(file, { settleMs = 1500 } = {}) {
  await freshPage();
  await sleep(500);
  await js("(() => { window.confirm = () => true; return true; })()");
  const doc = await app.S("DOM.getDocument");
  const { nodeId } = await app.S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
  await app.S("DOM.setFileInputFiles", { files: [file], nodeId });
  await sleep(3000);
  await planned();
  await sleep(settleMs);
}
/** One of the page's own examples (the dropdown beside File and Load). */
async function loadExample(name) {
  await freshPage();
  await sleep(500);
  await js(`(() => { const s = document.getElementById('example'); s.value = '${name}'; s.dispatchEvent(new Event('change', { bubbles: true })); document.getElementById('loadExample').click(); return true; })()`);
  await sleep(3000);
  await planned();
  await sleep(1000);
}
const planned = () => waitFor(() => js("document.body.dataset.state === 'done' && window.__marcam.planIdle() && !!window.__marcam.state.result"), "the project planned", 900000).catch(() => {});
const simulated = () => waitFor(() => js("/Simulated stock:/.test(document.getElementById('summary').textContent) && !/not simulated yet/.test(document.getElementById('summary').textContent)"), "the stock simulated", 600000).catch(() => {});
/** The exact picture (mode 1: Material left and Surface finish) whole. */
const exactWhole = (mode = 1) => softSkipped().then((soft) => soft ? sleep(5000).then(() => false) : exactWhole1(mode));
const exactWhole1 = (mode = 1) => waitFor(() => js(`(() => { const m = window.__marcam.machining.state; return m.exact?.uniforms.exLeftMode.value === ${mode} && !!m.exact.complete && m.exact.quad.visible; })()`), "the exact picture whole", 180000).then(() => true, () => false);
/** In software GL the sharp (exact) pictures are not made: the stock is drawn as tiles. */
const softSkipped = () => js("!!window.__marcam.machining.state.exactSkipped || (() => { const gl = window.__marcam.state.three?.renderer.getContext(); const e = gl && gl.getExtension('WEBGL_debug_renderer_info'); return !!e && /swiftshader|llvmpipe|software/i.test(gl.getParameter(e.UNMASKED_RENDERER_WEBGL)); })()");
/** The view's toggles: pressed or not, by the words in their title. */
async function toggle(title, on = true) {
  const now = await js(`(() => { const b = [...document.querySelectorAll('.view-toggles button')].find((b) => /${title}/.test(b.title)); return b ? b.getAttribute('aria-pressed') === 'true' : null; })()`);
  if (now === null) throw new Error(`no view toggle "${title}"`);
  if (now !== on) await js(`(() => { [...document.querySelectorAll('.view-toggles button')].find((b) => /${title}/.test(b.title)).click(); return true; })()`);
  await sleep(300);
}
async function pathsOff() {
  for (let i = 0; i < 3 && (await js("window.__marcam.machining.state.view.paths")) !== "off"; i++) { await js("document.querySelector('.view-toggles button[data-v=paths]').click()"); await sleep(300); }
}
async function centre(sel, re) {
  return js(`(() => { const els = [...document.querySelectorAll(${JSON.stringify(sel)})].filter((e) => ${re ? `new RegExp(${JSON.stringify(re)}).test(e.textContent)` : "true"}); const e = els[0]; if (!e) return null; e.scrollIntoView({ block: 'nearest' }); const r = e.getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2]; })()`);
}
/** A real mouse click at the middle of an element. */
async function click(sel, re) {
  const p = await centre(sel, re);
  if (!p) throw new Error(`nothing to click: ${sel} ${re || ""}`);
  for (const type of ["mouseMoved", "mousePressed", "mouseReleased"]) await app.S("Input.dispatchMouseEvent", { type, x: p[0], y: p[1], button: "left", buttons: type === "mousePressed" ? 1 : 0, clickCount: 1 });
  await sleep(500);
}
/** Select an operation in the tree by words in its row. */
const selectOp = (re) => click("#tree .tree-op .tree-label", re);
const view = () => js("(() => { const r = document.getElementById('view3d').getBoundingClientRect(); return { x: r.left, y: r.top, width: r.width, height: r.height }; })()");
/** The camera: looking at `target` (work coordinates, mm) from `eye` offset, or the view's own fit. */
async function look(target, eye) {
  await js(`(() => { const v = window.__marcam.state.three, T = v.THREE, w = v.groups.work; const at = w.localToWorld(new T.Vector3(${target.join(",")})); const e = w.localToWorld(new T.Vector3(${eye.join(",")})); v.controls.target.copy(at); v.camera.position.copy(e); v.camera.updateMatrixWorld(); v.controls.update?.(); return true; })()`);
  await sleep(600);
}
/** The camera brought in on the free end of the bar (where the part is): its target at `x` of the way along the work (0 to 1), the distance scaled by `f`. */
async function headOn(x = 0.82, f = 0.55) {
  await js(`(() => { const v = window.__marcam.state.three, T = v.THREE, w = v.groups.work; const b = new T.Box3().setFromObject(w); const c = b.getCenter(new T.Vector3()); const t = c.clone(); t.x = b.min.x + (b.max.x - b.min.x) * ${x}; const d = v.camera.position.clone().sub(v.controls.target).multiplyScalar(${f}); v.controls.target.copy(t); v.camera.position.copy(t.clone().add(d)); v.camera.updateMatrixWorld(); v.controls.update?.(); return true; })()`);
  await sleep(600);
}
const hideTriad = () => js("(() => { const o = window.__marcam.state.three.scene.getObjectByName('wcsTriad'); if (o) Object.defineProperty(o, 'visible', { get: () => false, set() {}, configurable: true }); return !!o; })()");
/** The playback open, `frac` of the way through (0 to 1), the tool shown or not. */
let TF = 0;
async function playbackAt(frac) {
  await js("(() => { const b = document.getElementById('simPlay'); if (/Pause/.test(b.textContent)) b.click(); const s = document.getElementById('simScrub'); s.value = Math.round(s.max * " + frac + "); s.dispatchEvent(new Event('input', { bubbles: true })); return true; })()");
  await sleep(300);
  await drawn();
}
/** The 3D canvas holds a picture (a blank one is a 15 KB PNG) and the stock is not being simulated along the playback. */
const drawn = () => waitFor(() => js("(() => { const v = window.__marcam.state.three; return v.renderer.domElement.toDataURL('image/png').length > 22000 && !/Simulating the stock along|no stock/.test(document.getElementById('simLabel').textContent); })()"), "the view drawn", 20000).then(() => sleep(250), async () => {
  console.log("  (view not drawn in 20 s: " + (await js("JSON.stringify([document.getElementById('view3d').querySelector('canvas').toDataURL('image/png').length, document.getElementById('simLabel').textContent.slice(0, 120)])")) + ")");
});
const alongDone = () => waitFor(() => js("!/Simulating the stock along/.test(document.getElementById('simLabel').textContent)"), "the stock simulated along the playback", 300000).catch(() => {});
async function openPlayback() {
  const open = await js("!document.getElementById('simControls').classList.contains('hidden')");
  if (!open) await js("[...document.querySelectorAll('.view-toggles button')].find((b) => /Play the toolpaths/.test(b.title)).click()");
  await sleep(800);
}

// ------------------------------------------------------------------ writing files
/** PNG bytes from the page, `clip` a rect (CSS px) or the whole page, at SCALE; squeezed to 256 colours. */
async function png(name, clip) {
  const full = clip || { x: 0, y: 0, width: 1400, height: 900 };
  const { data } = await app.S("Page.captureScreenshot", { format: "png", clip: { ...full, scale: 1 } });
  const raw = join(tmp, `${name}.raw.png`);
  writeFileSync(raw, Buffer.from(data, "base64"));
  const dst = join(OUT, `${name}.png`);
  const q = spawnSync("ffmpeg", ["-v", "error", "-y", "-i", raw, "-vf", "split[a][b];[a]palettegen=max_colors=200:stats_mode=diff[p];[b][p]paletteuse=dither=bayer:bayer_scale=4", dst]);
  if (q.status !== 0) { renameSync(raw, dst); }
  console.log(`  ${name}.png ${kb(dst)}`);
  return dst;
}
const viewPng = async (name) => png(name, await view());
/** A GIF from frames: `grab(i)` puts the app at frame i and returns; each frame is the view at GIF_SCALE. */
async function gif(name, n, grab, { fps = 12, width = 560 } = {}) {
  const dir = mkdtempSync(join(tmp, `${name}-`));
  const v = await view();
  await sleep(1000);
  for (let i = 0; i < n; i++) {
    await grab(i, n);
    const { data } = await app.S("Page.captureScreenshot", { format: "png", clip: { ...v, scale: GIF_SCALE } });
    writeFileSync(join(dir, `f${String(i).padStart(4, "0")}.png`), Buffer.from(data, "base64"));
  }
  const dst = join(OUT, `${name}.gif`);
  const q = spawnSync("ffmpeg", ["-v", "error", "-y", "-framerate", String(fps), "-i", join(dir, "f%04d.png"), "-vf", `scale=${width}:-1:flags=lanczos,split[a][b];[a]palettegen=max_colors=128:stats_mode=diff[p];[b][p]paletteuse=dither=bayer:bayer_scale=5`, "-loop", "0", dst]);
  if (q.status !== 0) throw new Error(`ffmpeg: ${q.stderr}`);
  console.log(`  ${name}.gif ${kb(dst)} (${n} frames)`);
  if (statSync(dst).size > 3 * 1024 * 1024) console.log(`  WARNING: ${name}.gif is over 3 MB`);
  return dst;
}

/** Where each operation starts in the playback, as shares of the scrubber (0 to 1): the next-operation button pressed from the start. */
async function opStarts() {
  await playbackAt(0);
  const max = Number(await js("document.getElementById('simScrub').max"));
  const out = [0];
  for (let i = 0; i < 40; i++) {
    await js("document.getElementById('simNextOp').click()");
    await sleep(700);
    const v = Number(await js("document.getElementById('simScrub').value")) / max;
    if (v <= out[out.length - 1] + 1e-6) break;
    out.push(v);
  }
  return out;
}

/** Every operation row of the tree, for a failure message. */
const opNames = () => js("[...document.querySelectorAll('#tree .tree-op .tree-label')].map((e) => e.textContent.trim().replace(/\\s+/g, ' '))");
/** Select an operation by words in its row (its handles and picks then show in the view). */
async function pickOp(re) {
  try { await selectOp(re); } catch (e) { throw new Error(`${e.message}; the rows are ${JSON.stringify(await opNames())}`); }
  await sleep(1500);
}
const exactFinishWhole = () => softSkipped().then((soft) => soft ? sleep(5000).then(() => false) : exactFinishWhole1());
const exactFinishWhole1 = () => waitFor(() => js("(() => { const m = window.__marcam.machining.state; return m.exact?.uniforms.exLeftMode.value === 1 && m.exact.quadMat.uniforms.uFinish.value === 1 && !!m.exact.complete && m.exact.quad.visible; })()"), "the surface finish picture whole", 180000).then(() => true, () => false);

// ------------------------------------------------------------------ the captures
// Each: a name, the files it writes, and what it does; the README says what each one shows.
const CAPTURES = [
  {
    name: "knob", gl: "soft", files: ["app-knob.png", "knob-3d-stock.png", "knob-knurl.gif"],
    about: "the knurled knob: the whole app, the stock at the end of its programs, the knurl cut in playback",
    async run() {
      await loadExample("knob");
      await toggle("Simulated stock");
      await pathsOff();
      await simulated();
      await openPlayback();
      await playbackAt(1);
      await alongDone();
      await hideTriad();
      await sleep(800);
      await png("app-knob");
      await toggle("The tool", false);
      await headOn(0.8, 0.55);
      await sleep(600);
      await viewPng("knob-3d-stock");
      // the knurl: the operation after turning, from its start to its end
      const st = await opStarts();
      const [from, to] = [st[1] ?? 0.6, st[2] ?? 0.99];
      console.log(`  operations start at ${st.map((x) => x.toFixed(3)).join(", ")}`);
      await gif("knob-knurl", 40, async (i, n) => { await playbackAt(from + ((to - from) * i) / (n - 1)); });
    },
  },
  {
    name: "impeller-playback", gl: "soft", files: ["impeller-playback.png", "impeller-playback.gif"],
    about: "an impeller from a bar (the op test impeller): the playback of its six operations, from the bar to the finished part",
    async run() {
      await openFile(OPT("op_impeller.marcam"));
      await toggle("Simulated stock");
      await pathsOff();
      await simulated();
      await hideTriad();
      await openPlayback();
      await playbackAt(1);
      await alongDone();
      await toggle("The tool", false);
      await headOn(0.8, 0.55);
      await sleep(800);
      await viewPng("impeller-playback");
      await gif("impeller-playback", 60, async (i, n) => { await playbackAt(i / (n - 1)); });
    },
  },
  {
    name: "impeller-matleft", gl: EXACT ? "gpu" : "soft", files: ["impeller-3d-stock.png"],
    about: "the impeller at rest after its operations, Material left: the stock coloured by how much is left over the part (exact view, GPU)",
    async run() {
      await openFile(OPT("op_impeller.marcam"));
      await toggle("Simulated stock");
      await pathsOff();
      await simulated();
      await hideTriad();
      await toggle("Material left");
      await exactWhole(1);
      await headOn(0.8, 0.55);
      await exactWhole(1);
      await sleep(800);
      await viewPng("impeller-3d-stock");
    },
  },
  {
    name: "matleft-overcut", exactOnly: true, gl: "gpu", files: ["matleft-overcut.png"],
    about: "Material left on the knob with a toolpath driven 0.5 mm into the part: the overcut in solid fuchsia, and the colour bar",
    async run() {
      process.env.MEDIA_DEBUG && console.log("    step 1");
      await loadExample("knob");
      process.env.MEDIA_DEBUG && console.log("    step 2");
      await toggle("Simulated stock");
      process.env.MEDIA_DEBUG && console.log("    step 3");
      await pathsOff();
      process.env.MEDIA_DEBUG && console.log("    step 4");
      await simulated();
      process.env.MEDIA_DEBUG && console.log("    step 5");
      await hideTriad();
      // a custom toolpath into the part on the profile's longest level stretch, as usereye's "an overcut in fuchsia" makes it
      process.env.MEDIA_DEBUG && console.log("    step 6");
      await planned();
      await waitFor(() => js("(window.__marcam.state.result?.profile?.points?.length || 0) > 1"), "the profile", 60000);
      let plan = await js(`(async () => { const M = window.__marcam; const d = M.state.tree.doc; const s = d.setups[0], s0 = s.id; const prof = M.state.result?.profile?.points || []; const xs = prof.map((q) => q[0]); let xm = Math.min(...xs) + 0.35 * (Math.max(...xs) - Math.min(...xs)), R = 0, best = 0; for (let i = 1; i < prof.length; i++) { const [xa, ra] = prof[i - 1], [xb, rb] = prof[i]; if (Math.abs(ra - rb) < 1e-6 && Math.abs(xb - xa) > best) { best = Math.abs(xb - xa); xm = (xa + xb) / 2; R = ra; } } const z = R - 0.5, up = R + 3; await M.tree.edit((dd) => { const ss = dd.setups.find((x) => x.id === s0); ss.operations.push({ id: 'opOver', type: 'custom', tool: ss.operations[0].tool, feed: 300, plunge_feed: 100, moves: [{ rapid: true, x: xm, z: up + 5, a: 0 }, { rapid: true, x: xm, z: up, a: 0 }, { x: xm, z, f: 100 }, { a: 60, f: 300 }, { z: up }] }); const out = ss.outputs?.[0]; if (out && !out.operations.includes('opOver')) out.operations.push('opOver'); return 'an overcut on purpose'; }); window.__plan = JSON.stringify({ xm, z }); return window.__plan; })()`);
      await waitFor(() => js("!!window.__plan"), "the custom op added", 60000);
      plan = JSON.parse(await js("String(window.__plan)"));
      await sleep(1500);
      process.env.MEDIA_DEBUG && console.log("    step 7");
      await planned();
      process.env.MEDIA_DEBUG && console.log("    step 8");
      await toggle("Material left");
      process.env.MEDIA_DEBUG && console.log("    step 9");
      await waitFor(() => js("!/not simulated yet/.test(document.getElementById('summary').textContent)"), "simulated again", 300000).catch(() => {});
      process.env.MEDIA_DEBUG && console.log("    step 10");
      await exactWhole(1);
      process.env.MEDIA_DEBUG && console.log("    step 11");
      if (!plan || plan.xm == null) throw new Error("no profile points: " + await js("(() => { const M = window.__marcam; const d = M.state.tree.doc; return JSON.stringify({ r: Object.keys(M.state.result || {}), m: (d.models || []).map((x) => x.kind), p: Object.keys(d.part || {}), ps: JSON.stringify((M.state.result?.profile?.points || []).slice(0, 3)), n: M.state.result?.profile?.points?.length }); })()"));
      await look([plan.xm, plan.z, 0], [plan.xm + 8, 18, 26]);
      process.env.MEDIA_DEBUG && console.log("    step 12");
      await exactWhole(1);
      await sleep(800);
      process.env.MEDIA_DEBUG && console.log("    step 13");
      await viewPng("matleft-overcut");
    },
  },
  {
    name: "surface-finish", exactOnly: true, gl: "gpu", files: ["surface-finish.png"],
    about: "the Surface finish view: the plate example's stock coloured by the scallop its finishing toolpaths leave, with its legend",
    async run() {
      await loadExample("plate");
      await toggle("Simulated stock");
      await pathsOff();
      await simulated();
      await hideTriad();
      await toggle("Surface finish");
      await exactFinishWhole();
      await hideTriad();
      await sleep(1000);
      await viewPng("surface-finish");
    },
  },
  {
    name: "flowline", gl: "soft", files: ["flowline-blade-sides.png", "range-handles.png"],
    about: "rotary flowline on the impeller's blade sides (the tool turned to face the walls), and the range handles of the selected operation",
    async run() {
      await openFile(OPT("op_impeller.marcam"));
      await toggle("Simulated stock", false);
      await toggle("Only the selected", true);
      await pickOp("flowline");
      await sleep(1500);
      await viewPng("flowline-blade-sides");
      await pickOp("roughing");
      await sleep(1500);
      await viewPng("range-handles");
    },
  },
  {
    name: "facing", gl: "soft", files: ["facing-handles.png", "app-3axis.png"],
    about: "3-axis in a vise (op test block): a facing's area handles in the view, and the whole app with the setup's operations",
    async run() {
      await openFile(OPT("op_block.marcam"));
      await toggle("Simulated stock", false);
      await toggle("Only the selected", true);
      await pickOp("Facing");
      await viewPng("facing-handles");
      await png("app-3axis");
    },
  },
  {
    name: "threads", gl: "soft", files: ["thread-milling.png"],
    about: "thread milling: the helices round a picked boss and in a picked hole (op test block)",
    async run() {
      await openFile(OPT("op_block.marcam"));
      await toggle("Simulated stock", false);
      await toggle("Only the selected", true);
      // (every toolpath of the block at once hides the two helices: only the thread operations are left on, none
      // selected, so both are drawn in their colour, and the camera is brought in on them)
      await js(`(async () => { const M = window.__marcam; await M.tree.edit((d) => { for (const s of d.setups) for (const o of s.operations) if (o.type !== 'thread_mill') o.enabled = false; return 'only the threads'; }); window.__threads = true; return true; })()`);
      await waitFor(() => js("!!window.__threads"), "the other operations switched off", 60000);
      await sleep(1500);
      await planned();
      await sleep(1500);
      await hideTriad();
      const box = await js(`(() => { const M = window.__marcam, m = M.machining.state, v = M.state.three, T = v.THREE; const line = m.paths?.cut?.[0]; if (!line) return null; line.geometry.computeBoundingBox(); line.updateMatrixWorld(true); const b = line.geometry.boundingBox.clone().applyMatrix4(line.matrixWorld); const c = b.getCenter(new T.Vector3()), size = b.getSize(new T.Vector3()).length(); const d = v.camera.position.clone().sub(v.controls.target).normalize().multiplyScalar(size * 1.15); v.controls.target.copy(c); v.camera.position.copy(c.clone().add(d)); v.camera.updateMatrixWorld(); v.controls.update?.(); return JSON.stringify({ c: c.toArray(), size, segs: m.session?.segments }); })()`);
      if (!box) throw new Error("no thread toolpaths to look at");
      console.log(`  the threads: ${box}`);
      await sleep(1500);
      await viewPng("thread-milling");
    },
  },
  {
    name: "probe", gl: "soft", files: ["probe-feature-zero.png"],
    about: "a probe feature (a bore the operator probes to set the work zero), its handles and the work zero's triad on its centre",
    async run() {
      await openFile(FIX("probe_feature/probe_feature.marcam.toml"));
      await toggle("Simulated stock", false);
      await pickOp("[Pp]robe");
      await viewPng("probe-feature-zero");
    },
  },
  {
    name: "contour", gl: "soft", files: ["contour-picked-walls.png"],
    about: "a contour on picked walls: traced with the side of the mill from the stock's top down to each wall's foot",
    async run() {
      await openFile(FIX("contour_walls/contour_walls_before_after.marcam"));
      await toggle("Simulated stock", false);
      await toggle("Only the selected", true);
      await pickOp("Cut out");
      await viewPng("contour-picked-walls");
    },
  },
  {
    name: "warnings", gl: "soft", files: ["warnings-list.png"],
    about: "the warnings and errors bar, opened: each entry with a place the playback jumps to",
    async run() {
      await openFile(FIX("warnings_bar.marcam.toml"));
      await js("(() => { const d = document.getElementById('issues'); d.open = true; return true; })()");
      await sleep(1200);
      const r = await js("(() => { const v = document.getElementById('view3d').getBoundingClientRect(), i = document.getElementById('issues').getBoundingClientRect(); return { x: v.left, y: v.top, width: v.width, height: i.bottom - v.top }; })()");
      await png("warnings-list", r);
    },
  },
  {
    name: "finishtest", gl: "soft", files: ["finish-test-chart.png"],
    about: "the finish test's chart: which dome and dish got which scallop and feed",
    async run() {
      await freshPage();
      await sleep(800);
      await js("(() => { window.confirm = () => true; document.getElementById('menuFinishTest').click(); return true; })()");
      await sleep(1500);
      // (a material is required; the plate "as before" needs no OpenSCAD module)
      await js("(() => { const f = document.getElementById('finishWizardForm'); const set = (n, v) => { f.elements[n].value = v; f.elements[n].dispatchEvent(new Event('input', { bubbles: true })); f.elements[n].dispatchEvent(new Event('change', { bubbles: true })); }; set('material', 'aluminium'); set('plate', 'own'); return true; })()");
      await sleep(1200);
      await js("document.getElementById('ftCreate').click()");
      await waitFor(() => js("!!document.getElementById('finishLayout')?.open"), "the layout dialog", 120000);
      await sleep(800);
      const r = await js("(() => { const e = document.getElementById('finishLayout').getBoundingClientRect(); return { x: e.left, y: e.top, width: e.width, height: e.height }; })()");
      await png("finish-test-chart", r);
    },
  },
];

const WANT = (c) => (!c.exactOnly || EXACT) && (!ONLY.length || ONLY.some((w) => c.name.includes(w)));
if (argv.includes("--list")) {
  for (const c of CAPTURES) console.log(`${c.name.padEnd(14)} ${c.files.join(", ")}\n${" ".repeat(15)}${c.about}`);
  process.exit(0);
}
console.log(`media: writing to ${OUT}`);
// (the GPU is shared with an llm-server and may have little memory free: a page on it can lose its WebGL context
// under load, so what does not need the exact view is drawn in software GL; Material left and Surface finish need the GPU)
let failed = 0;
for (const gl of ["soft", "gpu"]) {
  const list = CAPTURES.filter((c) => (c.gl || "gpu") === gl && WANT(c));
  if (!list.length) continue;
  if (gl === "soft") process.env.MARCAM_E2E_SOFTWARE_GL = "1";
  else delete process.env.MARCAM_E2E_SOFTWARE_GL;
  app = await startApp(URL_ ? { url: URL_ } : {});
  await app.S("Emulation.setDeviceMetricsOverride", { width: 1400, height: 900, deviceScaleFactor: SCALE, mobile: false });
  // (the light theme whatever the host's own is: a headless Chrome on the GPU takes Windows' dark one)
  await app.S("Emulation.setEmulatedMedia", { features: [{ name: "prefers-color-scheme", value: "light" }] });
  for (const c of list) {
    console.log(`${c.name} (${gl === "soft" ? "software GL" : "GPU"}): ${c.about}`);
    for (let attempt = 1; attempt <= 2; attempt++) {
      try { await c.run(); break; } catch (e) {
        console.log(`  FAILED (attempt ${attempt}): ${e.message}`);
        if (attempt === 2) failed++;
      }
    }
  }
  await app.close();
}
console.log(failed ? `${failed} capture(s) failed` : "done");
process.exit(failed ? 1 : 0);
