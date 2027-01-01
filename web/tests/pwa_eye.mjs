// The installable app in a real browser (see web/pwa.js, web/sw.js, docs/release.md "PWA"):
//  1. the app served the way :8000 is (scripts/serve.py --isolated): the manifest read by the
//     browser with no installability error, the worker registered at /web/ and active, the
//     shell and the engine kept in a cache named for the release;
//  2. the server stopped and the page started again: the app comes up from the kept copy, the
//     engine runs, no page error;
//  3. a small site under git, served the same way: a deploy (a new file, a new tag) is seen at the
//     next load at once (never the kept copy), the new worker replaces the old cache, and the
//     new copy is what an offline start shows.
//   node web/tests/pwa_eye.mjs
//   node web/tests/pwa_eye.mjs --url http://127.0.0.1:8000/web/   (after a deploy: part 1 only; the
//     server is never stopped)
import { spawn, spawnSync } from "node:child_process";
import { copyFileSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { freePort, httpGet, root, sleep, startApp, waitFor } from "./harness.mjs";

const fails = [];
const check = (name, ok, detail = "") => {
  console.log(`${ok ? "PASS" : "FAIL"}  ${name}${detail ? `  (${detail})` : ""}`);
  if (!ok) fails.push(name);
};
const py = process.platform === "win32" ? "python" : "python3";
const servers = [];
const serve = async (dir) => {
  const port = await freePort();
  const c = spawn(py, [join(root, "scripts", "serve.py"), String(port), dir, "--isolated"], { stdio: "ignore" });
  servers.push(c);
  await waitFor(() => httpGet(`http://127.0.0.1:${port}/web/`).then((r) => r.ok), "serve.py", 15000);
  return { port, stop: () => new Promise((res) => { c.once("exit", res); c.kill(); setTimeout(res, 3000); }) };
};
process.on("exit", () => servers.forEach((c) => { try { c.kill(); } catch {} }));

const tmp = mkdtempSync(join(tmpdir(), "marcam-pwa-"));
let app;
try {
  // ---------------------------------------------------------------- 1. the app
  const given = process.argv.includes("--url") ? process.argv[process.argv.indexOf("--url") + 1] : null;
  let s = given ? null : await serve(root);
  const url = given || `http://127.0.0.1:${s.port}/web/`;
  app = await startApp({ url, serviceWorker: true, example: null });
  const { S } = app;
  // (not the harness's js(): its replMode hands back a promise, not what it resolves to)
  const js = async (expr) => {
    const r = await S("Runtime.evaluate", { expression: expr, awaitPromise: true, returnByValue: true });
    if (r.exceptionDetails) throw new Error(`${r.exceptionDetails.exception?.description || r.exceptionDetails.text} in: ${expr.slice(0, 200)}`);
    return r.result.value;
  };
  const reg = () => js("(async () => { const r = await navigator.serviceWorker.getRegistration(); return r ? { scope: r.scope, state: r.active?.state } : null; })()");
  await waitFor(async () => (await reg())?.state === "activated", "the worker to be active", 60000);
  const r = await reg();
  check("the worker is registered at /web/ and active", r.scope === url && r.state === "activated", JSON.stringify(r));
  const vtxt = (await js("fetch('./version.txt', { cache: 'no-store' }).then((r) => r.text())")).trim();
  const keys = await js("caches.keys()");
  check("one cache, named for the release", keys.length === 1 && keys[0] === `marcam-${vtxt.replace(/[^\w.+-]/g, "")}`, `${keys} vs ${vtxt}`);
  for (const f of ["index.html", "app.js", "worker.js", "style.css", "pkg/marcam.js", "pkg/marcam.wasm", "gpu/exact.js", "icons/icon-192.png"]) {
    check(`kept: ${f}`, await js(`caches.open(${JSON.stringify(keys[0])}).then((c) => c.match(${JSON.stringify(f)})).then((m) => !!m && m.ok)`));
  }
  const man = await S("Page.getAppManifest");
  check("the browser reads the manifest, no error", /manifest\.webmanifest$/.test(man.url) && !(man.errors || []).length, JSON.stringify(man.errors || []));
  const mj = JSON.parse(man.data);
  check("name, standalone, start_url inside the scope", mj.name === "marcam" && mj.display === "standalone" && mj.start_url === "./");
  const inst = await S("Page.getInstallabilityErrors");
  check("installable: no installability errors", !(inst.installabilityErrors || []).length, JSON.stringify(inst.installabilityErrors));
  check("no install button on the page", !(await js("[...document.querySelectorAll('button,a,summary')].some((e) => /install/i.test(e.textContent))")));

  // the page under the worker, once: three.js and the examples kept too
  await app.S("Page.navigate", { url });
  await waitFor(() => js("!!navigator.serviceWorker.controller && ['ready','done'].includes(document.body.dataset.state)"), "the page under the worker", 120000);
  check("the reloaded page is controlled by the worker", true);
  // (the address the installed app opens, its start_url)
  await waitFor(() => js("document.getElementById('status').textContent === 'Ready'"), "the start to end", 30000).catch(() => {});
  const start = await js("JSON.stringify({ title: document.title, setups: document.querySelectorAll('#tree .tree-setup').length, empty: !!document.getElementById('emptyState'), error: document.getElementById('error').textContent })");
  check("it starts with a blank project", start === JSON.stringify({ title: "untitled - marcam", setups: 0, empty: true, error: "" }), start);
  await sleep(1500);
  // (three.js is in the checkout, web/vendor/: part of the shell, from this server like the rest)
  const kept = JSON.parse(await js(`caches.open(${JSON.stringify(keys[0])}).then((c) => c.keys()).then((k) => JSON.stringify({ three: k.filter((r) => /\\/vendor\\/three-0\\.160\\.0\\/build\\/three\\.module\\.js$/.test(r.url)).length, other: k.filter((r) => new URL(r.url).origin !== location.origin).map((r) => r.url) }))`));
  check("three.js kept with the shell, from this server; nothing kept from any other", kept.three === 1 && !kept.other.length, JSON.stringify(kept));

  if (given) throw null; // (a deployed server: parts 2 and 3 need one of our own)
  // ---------------------------------------------------------------- 2. offline start
  await s.stop();
  const e0 = app.events.length;
  await app.S("Page.navigate", { url });
  let up = false;
  try {
    await waitFor(() => js("['ready','done'].includes(document.body.dataset.state) && window.__marcam.planIdle?.() !== false"), "the app offline", 120000);
    up = true;
  } catch (e) {
    console.log("   " + e.message);
  }
  check("offline: the app starts from the kept copy and its engine runs", up);
  const title = await js("document.title + ' | ' + !!document.querySelector('#projectBar') + ' | ' + !!window.__marcam.state.three");
  check("offline: the page, its menus and the 3D view are there", /marcam \| true \| true$/.test(title), title);
  const errs = app.pageErrors(e0).filter((x) => !/Failed to load resource|ERR_CONNECTION_REFUSED|version\.txt/i.test(x));
  check("offline: no page error", errs.length === 0, errs.join(" | ").slice(0, 300));
  await app.shot("pwa_offline");
  s = await serve(root); // (a new port: the page's origin is the old one; only the next part needs a server)

  // ---------------------------------------------------------------- 3. a deploy
  const site = join(tmp, "site");
  mkdirSync(join(site, "web"), { recursive: true });
  copyFileSync(join(root, "web", "sw.js"), join(site, "web", "sw.js"));
  writeFileSync(join(site, "web", "index.html"), `<!doctype html><title>x</title><script>navigator.serviceWorker.register("./sw.js", { scope: "./", updateViaCache: "none" });</script><script src="app.js"></script>`);
  const git = (...a) => { const r = spawnSync("git", ["-c", "user.name=t", "-c", "user.email=t@t", ...a], { cwd: site, encoding: "utf8" }); if (r.status) throw new Error(r.stderr); };
  const deploy = (word, tag) => { writeFileSync(join(site, "web", "app.js"), `document.title = ${JSON.stringify(word)};`); git("add", "-A"); git("commit", "-m", word); git("tag", tag); };
  git("init", "-q");
  deploy("one", "v1.0.0");
  const m = await serve(site);
  const murl = `http://127.0.0.1:${m.port}/web/`;
  await app.S("Page.navigate", { url: murl });
  await waitFor(() => js("navigator.serviceWorker.getRegistration().then((r) => r?.active?.state === 'activated')"), "the mini worker", 30000);
  check("the site's first release: cache marcam-v1.0.0 and title one", (await js("caches.keys()")).join() === "marcam-v1.0.0" && (await js("document.title")) === "one", (await js("caches.keys()")).join());
  deploy("two", "v1.1.0");
  await sleep(5600); // (serve.py asks git again at most every 5 s)
  await app.S("Page.navigate", { url: murl });
  await waitFor(() => js("document.readyState === 'complete'"), "the page", 15000);
  check("after a deploy the next load shows the new file at once (the old copy is only a fallback)", (await js("document.title")) === "two", await js("document.title"));
  await js("navigator.serviceWorker.getRegistration().then((r) => r.update())");
  await waitFor(async () => (await js("caches.keys()")).join() === "marcam-v1.1.0", "the new release's cache to replace the old", 30000).catch(() => {});
  check("the new worker has a cache of its own and the old one is deleted", (await js("caches.keys()")).join() === "marcam-v1.1.0", (await js("caches.keys()")).join());
  await m.stop();
  await app.S("Page.navigate", { url: murl });
  await waitFor(() => js("document.readyState === 'complete' && document.title !== ''"), "the offline page", 15000).catch(() => {});
  check("offline after the deploy: the new copy, not the old", (await js("document.title")) === "two", await js("document.title"));
} catch (e) {
  if (e) check("the run", false, e.stack || e.message);
} finally {
  try { await app?.close(); } catch {}
  servers.forEach((c) => { try { c.kill(); } catch {} });
  try { rmSync(tmp, { recursive: true, force: true }); } catch {}
}
console.log(fails.length ? `${fails.length} FAILED` : "PWA checks passed");
process.exit(fails.length ? 1 : 0);
