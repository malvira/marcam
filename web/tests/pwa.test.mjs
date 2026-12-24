// The installable app, without a browser: the manifest and its icons, the page's links, the
// service worker's shell list against the files, and scripts/serve.py's headers for them.
// (pwa_eye.mjs: the same in a browser, installability, offline start, never-stale.)
import assert from "node:assert/strict";
import { spawn, spawnSync } from "node:child_process";
import { existsSync, readFileSync, readdirSync } from "node:fs";
import { get } from "node:http";
import { request as httpsRequest } from "node:https";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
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
    // (three.js, in the checkout: every script of it, wherever it is under vendor/)
    ...readdirSync(join(web, "vendor"), { recursive: true }).map((f) => `vendor/${String(f).replace(/\\/g, "/")}`).filter((f) => f.endsWith(".js")),
  ];
  for (const f of files) assert.ok(list.includes(f), `${f} is not in sw.js's SHELL`);
  for (const f of list) if (f !== "./" && !f.startsWith("pkg/")) assert.ok(existsSync(join(web, f)), `${f} in SHELL does not exist`);
  assert.ok(list.includes("index.html") && list.includes("app.js"));
  assert.match(sw, /cache: "no-cache"/, "network first, revalidated");
});

await t("the page asks no other server for anything: three.js 0.160.0 is in the checkout, with its licence", () => {
  const h = read("index.html");
  const map = JSON.parse(h.match(/<script type="importmap">([\s\S]*?)<\/script>/)[1]).imports;
  assert.deepEqual(Object.keys(map).sort(), ["three", "three/addons/"]);
  for (const [name, to] of Object.entries(map)) {
    assert.match(to, /^\.\/vendor\/three-0\.160\.0\//, `${name} is ${to}`);
    assert.ok(existsSync(join(web, to)), `${to} does not exist`);
  }
  const three = read("vendor/three-0.160.0/build/three.module.js");
  assert.match(three, /^const REVISION = '160';$/m);
  assert.match(three, /SPDX-License-Identifier: MIT/);
  assert.match(read("vendor/three-0.160.0/LICENSE"), /^The MIT License/);
  // every module the app imports from three.js is there, and they import nothing but "three"
  const asked = new Set();
  for (const f of readdirSync(web).filter((f) => f.endsWith(".js"))) for (const m of read(f).matchAll(/import\(?\s*(?:[^"'()]*?from\s*)?["'](three[^"']*)["']/g)) asked.add(m[1]);
  assert.ok(asked.has("three") && asked.size >= 3, [...asked].join(" "));
  for (const a of asked) {
    const file = a === "three" ? map.three : a.replace("three/addons/", map["three/addons/"]);
    assert.ok(existsSync(join(web, file)), `${a}: ${file} does not exist`);
    if (a !== "three") for (const m of read(file).matchAll(/from\s*["']([^"']+)["']/g)) assert.equal(m[1], "three", `${file} imports ${m[1]}`);
  }
  // no script, style, font or fetch of the page names another server
  assert.doesNotMatch(h, /(?:src|href)="(?:https?:)?\/\//, "index.html loads from another server");
  for (const f of [...readdirSync(web).filter((f) => /\.(js|css)$/.test(f)), ...readdirSync(join(web, "gpu")).map((f) => `gpu/${f}`)]) {
    const text = read(f);
    assert.doesNotMatch(text, /(?:import\s*\(?|from|fetch\(|importScripts\(|new Worker\(|url\()\s*["'`]https?:\/\//, `${f} loads from another server`);
    assert.doesNotMatch(text, /jsdelivr|unpkg|cdnjs/, `${f} names a CDN`);
  }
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
  // --cert/--key: the same server over TLS (a throwaway certificate made here, trusted as `ca`)
  const dir = mkdtempSync(join(tmpdir(), "marcam-tls-"));
  const ssl = spawnSync("openssl", ["req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "1", "-subj", "/CN=localhost", "-addext", "subjectAltName=DNS:localhost,IP:127.0.0.1", "-keyout", join(dir, "k.pem"), "-out", join(dir, "c.pem")], { stdio: "ignore" });
  if (ssl.status !== 0) console.log("skip TLS test: no openssl");
  else {
    const sport = await freePort();
    const tls = spawn(process.platform === "win32" ? "python" : "python3", [join(root, "scripts", "serve.py"), String(sport), root, "--isolated", "--cert", join(dir, "c.pem"), "--key", join(dir, "k.pem")], { stdio: "ignore" });
    process.on("exit", () => tls.kill());
    try {
      const https = (path) => new Promise((resolve, reject) => {
        httpsRequest({ host: "127.0.0.1", servername: "localhost", port: sport, path, ca: readFileSync(join(dir, "c.pem")) }, (r) => {
          let body = "";
          r.setEncoding("utf8");
          r.on("data", (c) => (body += c));
          r.on("end", () => resolve({ status: r.statusCode, headers: r.headers, body }));
        }).on("error", reject).end();
      });
      await waitFor(() => https("/web/").then((r) => r.status === 200, () => false), "serve.py over TLS", 15000);
      await t("serve.py --cert --key: the app, the stamped worker and the manifest over https, isolated", async () => {
        const s = await https("/web/sw.js");
        assert.equal(s.status, 200);
        assert.match(s.body, /^const BUILD = "(?!__BUILD__)[\w.+-]+";/m);
        assert.equal(s.headers["cross-origin-embedder-policy"], "require-corp");
        assert.match((await https("/web/manifest.webmanifest")).headers["content-type"], /^application\/manifest\+json/);
      });
      await t("serve.py: --cert without --key is refused", () => {
        const r = spawnSync(process.platform === "win32" ? "python" : "python3", [join(root, "scripts", "serve.py"), "0", root, "--cert", join(dir, "c.pem")], { encoding: "utf8" });
        assert.notEqual(r.status, 0);
        assert.match(r.stderr, /--cert and --key go together/);
      });
    } finally {
      tls.kill();
      rmSync(dir, { recursive: true, force: true });
    }
  }
} finally {
  srv.kill();
}
console.log(`${n} passed`);
process.exit(0);
