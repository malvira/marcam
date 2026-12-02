// Planning time with and without the moves streamed to the page (stream: true), from scratch
// (cache: false), alternated, N times each.   node web/tests/zz_stream_timing.mjs <example|file> [N]
import { existsSync } from "node:fs";
import { resolve } from "node:path";
import { startApp, waitFor } from "./harness.mjs";
const project = process.argv[2] || "knob";
const N = +(process.argv[3] || 3);
const app = await startApp();
const { js, S } = app;
try {
  if (existsSync(project)) {
    const doc = await S("DOM.getDocument");
    const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
    await S("DOM.setFileInputFiles", { files: [resolve(project)], nodeId });
  } else await js(`document.getElementById('example').value = '${project}'; document.getElementById('loadExample').click(); true`);
  await waitFor(() => js("document.body.dataset.state === 'done' && !!window.__marcam.state.result && window.__marcam.planIdle?.() !== false"), "planned", 900000);
  const r = await js(`(async () => {
    const M = window.__marcam, st = M.state;
    const job = M.effective ? M.effective(JSON.parse(document.getElementById('job').value)) : JSON.parse(document.getElementById('job').value);
    const { machine, libraries } = M.planArgs();
    const out = { off: [], on: [], batches: [] };
    for (let k = 0; k < ${N}; k++) for (const stream of [false, true]) {
      let n = 0;
      const t0 = performance.now();
      const res = await M.engine("planAndPost", job, machine, st.mesh, { max_points: 150000, libraries, setup: st.tree?.setup, export_toolpaths: true, cache: false, stream });
      const ms = Math.round(performance.now() - t0);
      out[stream ? "on" : "off"].push(ms);
      if (res.result?.error) out.error = res.result.error;
    }
    return out;
  })()`);
  const med = (a) => [...a].sort((x, y) => x - y)[a.length >> 1];
  console.log(JSON.stringify({ project, ...r, medianOff: med(r.off), medianOn: med(r.on) }));
} finally {
  await app.close?.();
  process.exit(0);
}
