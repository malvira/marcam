// Open each .marcam bundle in the web app (read-only), wait for it to plan, record each op's
// badge and each program tab's summary lines, and take screenshots.
import { startApp, waitFor } from "file:///<work>/marcam-skill/web/tests/harness.mjs";
import { writeFileSync, copyFileSync, readdirSync } from "node:fs";
import { join } from "node:path";
const url = process.argv[2];
const files = process.argv.slice(3);
const out = "<work>/skill-trial/web";
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const app = await startApp({ url });
const { S, js } = app;
const report = [];
const VIS = "((e) => !!e && !!(e.offsetWidth || e.offsetHeight || e.getClientRects().length))";
for (const f of files) {
  const name = f.split(/[\/]/).pop().replace(/\.marcam$/, "");
  const doc = await S("DOM.getDocument");
  const { nodeId } = await S("DOM.querySelector", { nodeId: doc.root.nodeId, selector: "#projectOpenFile" });
  await S("DOM.setFileInputFiles", { files: [f], nodeId });
  await waitFor(() => js(`document.title.includes(${JSON.stringify(name)})`), "the title", 60000).catch(() => {});
  await sleep(2000);
  await app.settle(1000);
  // every op planned (wait up to 10 min)
  const t0 = Date.now();
  let badges = [];
  while (Date.now() - t0 < 240000) {
    badges = await js("[...document.querySelectorAll('#tree .tree-op')].map((e) => ({ op: e.dataset.op, text: e.textContent.replace(/\s+/g, ' ').trim().slice(0, 60), state: e.querySelector('.op-state')?.dataset.state || 'none' }))");
    if (badges.length && badges.every((b) => b.state === "planned") && await js("document.body.dataset.state !== 'busy'")) break;
    await sleep(2000);
  }
  await sleep(3000);
  const tabs = await js(`[...document.querySelectorAll('#tabs button')].filter(${VIS}).map((b) => b.textContent.trim())`);
  const progs = [];
  for (let i = 0; i < tabs.length; i++) {
    await js(`[...document.querySelectorAll('#tabs button')].filter(${VIS})[${i}].click()`);
    await sleep(1500);
    const lines = await js(`[...new Set([...document.querySelectorAll('#summary *')].filter(${VIS}).filter((e) => !e.children.length).map((e) => e.textContent.trim()).filter((x) => x))]`);
    progs.push({ tab: tabs[i], lines });
    await app.shot(`skill_${name}_tab${i + 1}`);
  }
  // the stock simulated: Play, until the results say it
  await js("(() => { const b = document.querySelector('button[data-v=stock]'); if (b && b.dataset.state !== 'on') b.click(); return true; })()");
  await waitFor(() => js(`!![...document.querySelectorAll('#summary *')].find((e) => /^Simulated stock/.test(e.textContent.trim()) && !/not simulated yet/.test(e.textContent))`), "the simulated stock", 240000).catch(() => {});
  await sleep(3000);
  for (let i = 0; i < tabs.length; i++) {
    await js(`[...document.querySelectorAll('#tabs button')].filter(${VIS})[${i}].click()`);
    await sleep(1500);
    progs[i].sim = await js(`[...new Set([...document.querySelectorAll('#summary *')].filter(${VIS}).filter((e) => !e.children.length).map((e) => e.textContent.trim()).filter((x) => x))]`);
    await app.shot(`skill_${name}_sim_tab${i + 1}`);
  }
  const error = await js(`(() => { const e = document.getElementById('error'); return ${VIS}(e) ? e.textContent.trim() : ''; })()`);
  const release = await js(`(document.getElementById('release') || document.querySelector('[id*=version]'))?.textContent || ''`).catch(() => "");
  report.push({ file: name, badges, tabs, progs, error, release, errors: app.pageErrors() });
  await app.shot(`skill_${name}`);
}
writeFileSync(join(out, "report.json"), JSON.stringify(report, null, 1));
const shots = "<work>/marcam-skill/web/tests/screenshots";
for (const s of readdirSync(shots).filter((x) => x.startsWith("skill_"))) copyFileSync(join(shots, s), join(out, s));
for (const r of report) {
  console.log(`== ${r.file}  error: ${r.error || "none"}  release: ${r.release}`);
  for (const b of r.badges) console.log(`  op ${b.op}: ${b.state}  ${b.text}`);
  for (const p of r.progs) console.log(`  tab ${p.tab}: ${(p.sim || p.lines).filter((x) => /Verifier|Gouge|gouge|older|jaw|issue|Simulated|left|Material/.test(x)).join(" | ").slice(0, 700)}`);
  if (r.errors.length) console.log("  page errors:", r.errors.slice(0, 3).join(" | ").slice(0, 400));
}
await app.close();
process.exit(0);
