// What scripts/serve.py serves, without a browser: never a dot path (.git) or a folder's listing;
// from a marcam checkout only the app, its examples and the browser tests' fixtures; any other
// folder whole, but for those. (Its headers for the installable app: pwa.test.mjs.)
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { request } from "node:http";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { freePort, root, waitFor } from "./harness.mjs";

let n = 0;
const t = async (name, f) => {
  await f();
  n++;
  console.log(`ok ${name}`);
};
const py = process.platform === "win32" ? "python" : "python3";
const children = [];
process.on("exit", () => children.forEach((c) => c.kill()));
/** serve.py on `dir`: `http(path, method)` -> {status, headers, body}. The path goes out as
 *  written (node:http does not tidy `..` away, as a browser's address bar would). */
const serve = async (dir) => {
  const port = await freePort();
  children.push(spawn(py, [join(root, "scripts", "serve.py"), String(port), dir], { stdio: "ignore" }));
  const http = (path, method = "GET") => new Promise((resolve, reject) => {
    request({ host: "127.0.0.1", port, path, method }, (r) => {
      const chunks = [];
      r.on("data", (c) => chunks.push(c));
      r.on("end", () => resolve({ status: r.statusCode, headers: r.headers, body: Buffer.concat(chunks) }));
    }).on("error", reject).end();
  });
  await waitFor(() => http("/nothing-here").then((r) => r.status === 404, () => false), "serve.py", 15000);
  return http;
};

// a folder laid out as a checkout, with a .git of its own to ask for (the real checkout's .git is
// a file in a worktree and a folder in a clone; nothing is read from it here)
const dir = mkdtempSync(join(tmpdir(), "marcam-serve-"));
const put = (rel, text) => {
  mkdirSync(join(dir, rel, ".."), { recursive: true });
  writeFileSync(join(dir, rel), text);
};
put(".git/config", "[remote \"origin\"]\n\turl = SECRET\n");
put(".github/workflows/x.yml", "SECRET");
put(".env", "SECRET");
put("web/index.html", "<!doctype html><title>app</title>");
put("web/app.js", "export const app = 1;");
put("web/.hidden/x.js", "SECRET");
put("web/pkg/marcam.wasm", "wasm");
put("web/tests/fixtures/a.json", "{}");
put("web/tests/screenshots/usereye/01.png", "png");
put("examples/knob/knob.marcam.toml", "name = 'knob'");
put("tests/fixtures/near_miss.marcam.toml", "name = 'near'");
put("tests/local/mars-part.stl", "SECRET");
put("tests/golden/a.nc", "SECRET");
put("target/release/marcam", "SECRET");
put("crates/marcam-core/src/lib.rs", "SECRET");
put("scripts/serve.py", "SECRET");
put("Cargo.toml", "SECRET");
put("README.md", "SECRET");
const other = mkdtempSync(join(tmpdir(), "marcam-serve-other-"));
writeFileSync(join(other, "marcam-ca.crt"), "CERT");
mkdirSync(join(other, "sub"));
writeFileSync(join(other, "sub", "a.txt"), "A");
mkdirSync(join(other, ".ssh"));
writeFileSync(join(other, ".ssh", "id"), "SECRET");
writeFileSync(join(other, ".secret"), "SECRET");

try {
  const http = await serve(dir);
  const refused = async (path, method) => {
    const r = await http(path, method);
    assert.equal(r.status, 404, `${method || "GET"} ${path} is ${r.status}`);
    assert.ok(!r.body.includes("SECRET"), `${path} answered with the file`);
  };
  await t("a checkout: the app, its engine, its examples and the tests' fixtures are served", async () => {
    for (const [path, text] of [["/web/", "<title>app</title>"], ["/web/index.html", "<title>app</title>"], ["/web/app.js", "export const app"], ["/web/app.js?v=2", "export const app"], ["/web/pkg/marcam.wasm", "wasm"], ["/web/tests/fixtures/a.json", "{}"], ["/web/tests/screenshots/usereye/01.png", "png"], ["/examples/knob/knob.marcam.toml", "knob"], ["/tests/fixtures/near_miss.marcam.toml", "near"], ["/web/../web/app.js", "export const app"]]) {
      const r = await http(path);
      // (`..` is a dot path: refused even where it would end inside web/)
      if (path.includes("..")) assert.equal(r.status, 404, path);
      else {
        assert.equal(r.status, 200, `${path} is ${r.status}`);
        assert.ok(r.body.includes(text), path);
        assert.equal(r.headers["cache-control"], "no-cache");
      }
    }
    assert.equal((await http("/web/app.js", "HEAD")).status, 200);
    assert.equal((await http("/web/version.txt")).status, 200);
    assert.match((await http("/web/pkg/marcam.wasm")).headers["content-type"], /^application\/wasm/);
  });
  await t("a checkout: GET /.git/config is 404, and every other dot path, however it is spelt", async () => {
    for (const path of ["/.git/config", "/.git/", "/.git", "/.git/HEAD", "/.github/workflows/x.yml", "/.env", "/web/.hidden/x.js", "/%2egit/config", "/%2Egit/config", "/.git%2fconfig", "/web/../.git/config", "/web/%2e%2e/.git/config", "/web/..%2f.git/config", "//.git/config", "/./.git/config", "/.git/config?x=1", "/web\\..\\.git\\config", "/examples/../.env"]) await refused(path);
    await refused("/.git/config", "HEAD");
  });
  await t("a checkout: nothing the app does not need: its sources, its build, the other tests, Mar's own parts", async () => {
    for (const path of ["/Cargo.toml", "/README.md", "/crates/marcam-core/src/lib.rs", "/scripts/serve.py", "/target/release/marcam", "/tests/local/mars-part.stl", "/tests/golden/a.nc", "/tests/", "/webx/app.js", "/web/../Cargo.toml", "/examples/../Cargo.toml"]) await refused(path);
    await refused("/Cargo.toml", "HEAD");
  });
  await t("a checkout: no folder's listing; / goes to the app", async () => {
    for (const path of ["/examples/", "/examples/knob/", "/tests/fixtures/", "/web/pkg/", "/web/tests/"]) await refused(path);
    const r = await http("/");
    assert.equal(r.status, 302);
    assert.equal(r.headers.location, "/web/");
    assert.equal((await http("/?x=1")).status, 302);
  });
  const plain = await serve(other);
  await t("any other folder (the LAN's root certificate): its files, but no dot path and no listing", async () => {
    const r = await plain("/marcam-ca.crt");
    assert.equal(r.status, 200);
    assert.equal(String(r.body), "CERT");
    assert.equal(String((await plain("/sub/a.txt")).body), "A");
    for (const path of ["/", "/sub/", "/.ssh/id", "/.secret", "/sub/../.secret", "/%2essh/id"]) {
      const x = await plain(path);
      assert.equal(x.status, 404, `${path} is ${x.status}`);
      assert.ok(!x.body.includes("SECRET"));
    }
  });
  // this checkout itself: what the app's own pages name is there to be served
  const real = await serve(root);
  await t("this checkout: the page, a script, an example and a fixture answer; its .git does not", async () => {
    for (const path of ["/web/", "/web/app.js", "/web/style.css", "/web/worker.js", "/web/sw.js", "/web/manifest.webmanifest", "/examples/knob/knob.marcam.toml", "/tests/fixtures/near_miss.marcam.toml"]) assert.equal((await real(path)).status, 200, path);
    assert.ok(existsSync(join(root, ".git")));
    for (const path of ["/.git", "/.git/config", "/.git/HEAD", "/.gitignore", "/.github/workflows/fast.yml", "/Cargo.toml", "/scripts/serve.py", "/crates/marcam-core/src/lib.rs"]) assert.equal((await real(path)).status, 404, path);
    // (every file the page's own markup names is under web/: nothing it loads was cut off)
    const html = readFileSync(join(root, "web", "index.html"), "utf8");
    for (const m of html.matchAll(/(?:src|href)="([^"#:]+)"/g)) assert.ok(!m[1].startsWith("..") && !m[1].startsWith("/"), `index.html names ${m[1]}`);
  });
} finally {
  children.forEach((c) => c.kill());
  rmSync(dir, { recursive: true, force: true });
  rmSync(other, { recursive: true, force: true });
}
console.log(`${n} passed`);
process.exit(0);
