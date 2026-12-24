// The installable app, without a browser: the manifest and its icons, the page's links, the
// service worker's shell list against the files, and scripts/serve.py's headers for them.
// (pwa_eye.mjs: the same in a browser, installability, offline start, never-stale.)
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { existsSync, readFileSync, readdirSync } from "node:fs";
import { get } from "node:http";
import { join } from "node:path";
import { freePort, root, waitFor } from "./harness.mjs";

let n = 0;
const t = async (name, f) => {
  await f();
  n++;
  console.log(`ok ${name}`);
};
const web = join(root, "web");
const read = (f) => readFileSync(join(web, f), "utf8");

await t("manifest: standalone, scoped to the app, a 192, a 512 and a maskable icon that exist at their size", () => {
  const m = JSON.parse(read("manifest.webmanifest"));
  assert.equal(m.name, "marcam");
  assert.equal(m.display, "standalone");
  assert.equal(m.start_url, "./");
  assert.equal(m.scope, "./");
  assert.match(m.theme_color, /^#[0-9a-f]{6}$/i);
  assert.match(m.background_color, /^#[0-9a-f]{6}$/i);
  const png = (src) => {
    const b = readFileSync(join(web, src));
    assert.equal(b.toString("latin1", 1, 4), "PNG", src);
    return `${b.readUInt32BE(16)}x${b.readUInt32BE(20)}`;
  };
  const has = (size, purpose) => m.icons.some((i) => i.sizes === size && i.purpose === purpose && i.type === "image/png" && png(i.src) === size);
  assert.ok(has("192x192", "any"), "192 any");
  assert.ok(has("512x512", "any"), "512 any");
  assert.ok(has("512x512", "maskable"), "512 maskable");
  assert.equal(png("icons/apple-touch-icon.png"), "180x180");
});

await t("the page links the manifest, the theme colour, the touch icon and registers the worker; the worker is not in the UI", () => {
  const h = read("index.html");
  assert.match(h, /<link rel="manifest" href="manifest\.webmanifest">/);
  assert.match(h, /<meta name="theme-color"/);
  assert.match(h, /<link rel="apple-touch-icon" href="icons\/apple-touch-icon\.png">/);
  assert.match(h, /<script type="module" src="pwa\.js"><\/script>/);
  assert.doesNotMatch(h, /install/i, "no install button");
  const p = read("pwa.js");
  assert.match(p, /register\("\.\/sw\.js", \{ scope: "\.\/"/);
  assert.match(p, /testNoSW/);
});

await t("the worker's shell lists every script, style, font and shader of the app, and each listed file exists (pkg/ is built)", () => {
  const sw = read("sw.js");
  const list = JSON.parse(sw.match(/const SHELL = (\[[\s\S]*?\]);/)[1].replace(/\/\/.*$/gm, "").replace(/,\s*\]/, "]"));
  const files = [
    ...readdirSync(web).filter((f) => /\.(js|css)$/.test(f) && f !== "sw.js"),
    ...readdirSync(join(web, "gpu")).map((f) => `gpu/${f}`),
    ...readdirSync(join(web, "fonts")).filter((f) => f.endsWith(".ttf")).map((f) => `fonts/${f}`),
  ];
  for (const f of files) assert.ok(list.includes(f), `${f} is not in sw.js's SHELL`);
  for (const f of list) if (f !== "./" && !f.startsWith("pkg/")) assert.ok(existsSync(join(web, f)), `${f} in SHELL does not exist`);
  assert.ok(list.includes("index.html") && list.includes("app.js"));
  assert.match(sw, /cache: "no-cache"/, "network first, revalidated");
});

const port = await freePort();
const srv = spawn(process.platform === "win32" ? "python" : "python3", [join(root, "scripts", "serve.py"), String(port), root, "--isolated"], { stdio: "ignore" });
process.on("exit", () => srv.kill());
const http = (path) => new Promise((resolve, reject) => {
  get({ host: "127.0.0.1", port, path }, (r) => {
    let body = "";
    r.setEncoding("utf8");
    r.on("data", (c) => (body += c));
    r.on("end", () => resolve({ status: r.statusCode, headers: r.headers, body }));
  }).on("error", reject);
});
await waitFor(() => http("/web/").then((r) => r.status === 200), "serve.py", 15000);
try {
  await t("serve.py: manifest as application/manifest+json, worker as JavaScript stamped with the release, all no-cache", async () => {
    const m = await http("/web/manifest.webmanifest");
    assert.equal(m.status, 200);
    assert.match(m.headers["content-type"], /^application\/manifest\+json/);
    assert.equal(m.headers["cache-control"], "no-cache");
    const s = await http("/web/sw.js");
    assert.equal(s.status, 200);
    assert.match(s.headers["content-type"], /^text\/javascript/);
    assert.equal(s.headers["cache-control"], "no-cache");
    assert.match(s.body, /^const BUILD = "(?!__BUILD__)[\w.+-]+";/m, "BUILD stamped");
    assert.equal(s.headers["cross-origin-embedder-policy"], "require-corp", "the worker is served isolated too");
    const v = (await http("/web/version.txt")).body.trim();
    assert.ok(s.body.includes(`"${v}"`), `BUILD is ${v}`);
  });
} finally {
  srv.kill();
}
console.log(`${n} passed`);
process.exit(0);
