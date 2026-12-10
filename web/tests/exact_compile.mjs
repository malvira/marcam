// The exact stock's programs, how long the GPU's driver takes over each (the load hold, docs/gpu.md):
//   node web/tests/exact_compile.mjs [variant ...]   each variant's build and first draws, one
//     after the other, in a fresh browser (exact_compile_page.js: full, holes, stretch, ...)
//   node web/tests/exact_compile.mjs --profile <dir> [--runs 2]   the page opened again and again
//     in one kept profile, as a person's browser is: the stand-in's build and first draws each time
//     (the GPU program cache: the hold at the first load only?)
import { startApp } from "./harness.mjs";
import { mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const argv = process.argv.slice(2);
const opt = (k) => (argv.includes(k) ? argv[argv.indexOf(k) + 1] : null);
const ready = "new Promise((r) => { const t = setInterval(() => { if (window.__marcam?.state?.three?.renderer) { clearInterval(t); r(true); } }, 100); })";
let ok = true;
if (argv.includes("--profile")) {
  const profile = opt("--profile") === "new" ? mkdtempSync(join(tmpdir(), "marcam-kept-")) : opt("--profile");
  for (let run = 1; run <= Number(opt("--runs") || 2); run++) {
    const app = await startApp({ profile });
    try {
      await app.js(ready);
      // (the stand-in built and drawn, as the playback's opening does: waited for, then its logs)
      const out = await app.js(`(async () => { const { ExactStock } = await import('./gpu/exact.js'); const v = window.__marcam.state.three; let err = null; const t = performance.now(); try { await ExactStock.prewarm(v.THREE, v.renderer, v.camera, v.scene); } catch (e) { err = String(e && e.stack || e).slice(0, 400); } return { ms: Math.round(performance.now() - t), err, webgl2: v.renderer.capabilities.isWebGL2, gl: (() => { const g = v.renderer.getContext(), x = g.getExtension('WEBGL_debug_renderer_info'); return x ? g.getParameter(x.UNMASKED_RENDERER_WEBGL) : ''; })(), build: window.__marcam.exactBuildLog || globalThis.__marcam?.exactBuildLog || null, warm: window.__marcam.exactWarmLog || null }; })()`);
      console.log(`run ${run}`, JSON.stringify(out));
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
