// The exact stock's programs, how long the GPU's driver takes over each (the load hold, docs/gpu.md):
//   node web/tests/exact_compile.mjs [variant ...]   each variant's build and first draws, one
//     after the other, in a fresh browser (exact_compile_page.js: full, holes, stretch, ...)
//   node web/tests/exact_compile.mjs --profile <dir> [--runs 2]   the page opened again and again
//     in one kept profile, as a person's browser is: the stand-in's build and first draws each time
//     (the GPU program cache: the hold at the first load only?)
import { startApp } from "./harness.mjs";
import { mkdirSync, mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const argv = process.argv.slice(2);
const opt = (k) => (argv.includes(k) ? argv[argv.indexOf(k) + 1] : null);
const ready = "await new Promise((r) => { const t = setInterval(() => { if (window.__marcam?.state?.three?.renderer) { clearInterval(t); r(true); } }, 100); })";
let ok = true;
if (argv.includes("--page")) {
  // (a probe page's run(), its result printed)
  const app = await startApp();
  try {
    await app.js(ready);
    console.log(await app.js(`await (await import('./tests/${opt("--page")}')).run()`));
  } catch (e) {
    ok = false;
    console.log("error", e.message, app.pageErrors().join(" | ").slice(0, 2000));
  } finally {
    await app.close();
  }
} else if (argv.includes("--hlsl")) {
  // (the stand-in's fragment programs as ANGLE gives them to D3D11's FXC, each to <dir>/<n>.hlsl:
  // run with MARCAM_E2E_WARP=1, no GPU; then scripts/fxc_time.py on each, FXC's time on the CPU)
  const dir = opt("--hlsl");
  mkdirSync(dir, { recursive: true });
  const app = await startApp();
  try {
    await app.js(ready);
    const out = JSON.parse(await app.js(`await (async () => {
      const { ExactStock } = await import('./gpu/exact.js');
      const v = window.__marcam.state.three, gl = v.renderer.getContext(), x = gl.getExtension('WEBGL_debug_shaders');
      const got = [], compile = gl.compileShader.bind(gl);
      gl.compileShader = (sh) => { compile(sh); if (gl.getShaderParameter(sh, gl.SHADER_TYPE) === gl.FRAGMENT_SHADER) { const src = gl.getShaderSource(sh); if (/exactCast|EX_REUSE_ONLY|EX_HOLES/.test(src)) got.push({ kind: /#define EX_HOLES/.test(src) ? 'holes' : /#define EX_REUSE_ONLY/.test(src) ? 'reuse' : 'cast', hlsl: x.getTranslatedShaderSource(sh) }); } };
      await ExactStock.prewarm(v.THREE, v.renderer, v.camera, v.scene);
      gl.compileShader = compile;
      return JSON.stringify({ gl: gl.getParameter(gl.getExtension('WEBGL_debug_renderer_info').UNMASKED_RENDERER_WEBGL), got });
    })()`));
    console.log("renderer:", out.gl);
    for (const g of out.got) {
      writeFileSync(join(dir, `${g.kind}.hlsl`), g.hlsl);
      console.log(g.kind, g.hlsl.length);
    }
  } catch (e) {
    ok = false;
    console.log("error", e.message, app.pageErrors().join(" | ").slice(0, 2000));
  } finally {
    await app.close();
  }
} else if (argv.includes("--profile")) {
  const profile = opt("--profile") === "new" ? mkdtempSync(join(tmpdir(), "marcam-kept-")) : opt("--profile");
  for (let run = 1; run <= Number(opt("--runs") || 2); run++) {
    const app = await startApp({ profile });
    try {
      await app.js(ready);
      // (the stand-in built and drawn, as the playback's opening does: waited for, then its logs)
      const out = await app.js(`await (async () => { const { ExactStock } = await import('./gpu/exact.js'); const v = window.__marcam.state.three; let err = null; const t = performance.now(); try { await ExactStock.prewarm(v.THREE, v.renderer, v.camera, v.scene); } catch (e) { err = String(e && e.stack || e).slice(0, 400); } return { ms: Math.round(performance.now() - t), err, webgl2: v.renderer.capabilities.isWebGL2, gl: (() => { const g = v.renderer.getContext(), x = g.getExtension('WEBGL_debug_renderer_info'); return x ? g.getParameter(x.UNMASKED_RENDERER_WEBGL) : ''; })(), build: window.__marcam.exactBuildLog || globalThis.__marcam?.exactBuildLog || null, warm: window.__marcam.exactWarmLog || null }; })().then((x) => JSON.stringify(x), (e) => JSON.stringify({ fatal: String(e && e.stack || e).slice(0, 500) }))`);
      console.log(`run ${run}`, typeof out === "string" ? out : JSON.stringify(out));
    } catch (e) {
      ok = false;
      console.log("error", e.message);
    } finally {
      await app.close();
    }
  }
} else {
  const names = argv.length ? argv : ["full", "holes", "stretch", "leftAt", "all"];
  const app = await startApp();
  try {
    await app.js(ready);
    const out = await app.js(`await (await import('./tests/exact_compile_page.js')).run(${JSON.stringify(names)})`);
    for (const [k, r] of Object.entries(out)) console.log(k.padEnd(14), JSON.stringify(r));
    const errs = app.pageErrors();
    if (errs.length) console.log("page errors:", errs.join(" | ").slice(0, 3000));
  } catch (e) {
    ok = false;
    console.log("error", e.message, app.pageErrors().join(" | ").slice(0, 2000));
  } finally {
    await app.close();
  }
}
process.exit(ok ? 0 : 1);
