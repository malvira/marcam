// marcam's service worker: the app shell and its engine kept for an offline start.
//
// Never stale: every same-origin GET goes to the network first, asking the server to revalidate
// (`cache: "no-cache"`, whatever the server's own caching headers say), and the answer replaces
// the kept copy. The kept copy is used only when the network fails. A deploy is therefore seen at
// the next load, and the cache is only a fallback. The cache is named for the release
// (scripts/serve.py puts `git describe` in BUILD); when the release changes, the new worker
// installs a cache of its own and the old ones are deleted. Servers that do not stamp BUILD get
// one cache, "marcam-dev", kept fresh the same way.
//
// Not kept: other methods, range requests, the release's own version.txt, other origins except
// the three.js build from jsDelivr (a versioned URL: kept as it is, used before the network).
const BUILD = "__BUILD__"; // replaced by scripts/serve.py
const CACHE = "marcam-" + (BUILD.startsWith("__") ? "dev" : BUILD);
const CDN = "https://cdn.jsdelivr.net/";

// the shell: what a start needs. Optional files (the engine, built, not in git) may be missing.
// web/tests/pwa.test.mjs checks that every web/*.js, the CSS, fonts and gpu files are listed.
const SHELL = [
  "./", "index.html", "style.css", "manifest.webmanifest", "app.js", "pwa.js",
  "aheadpool.js", "colors.js", "dragsnap.js", "exports.js", "feeds.js", "finishtest.js", "fixturepresets.js",
  "follow.js", "handles.js", "machining.js", "meshes.js", "opkeep.js", "partgizmo.js", "pickhighlight.js",
  "probegizmo.js", "project.js", "protractor.js", "rangegizmo.js", "scad-worker.js", "scad.js", "scalegizmo.js",
  "scrub.js", "segmented.js", "setupdialog.js", "setupoptions.js", "setuptabs.js", "shading.js",
  "solidcraft-worker.js", "solidcraft.js", "splitters.js", "step.js", "stl-worker.js", "stl.js", "stockgizmo.js",
  "stockpane.js", "surfacepick.js", "tooldialog.js", "toolorder.js", "tree.js", "uiscale.js", "viewcube.js",
  "wcs.js", "worker.js",
  "gpu/exact.js", "gpu/exactmesh.js", "gpu/exacttail.js", "gpu/gpusim.js", "gpu/stamp.wgsl",
  "fonts/IBMPlexMono-Regular.ttf", "fonts/IBMPlexSans-Variable.ttf",
  "icons/icon.svg", "icons/icon-192.png", "icons/icon-512.png", "icons/maskable-512.png", "icons/apple-touch-icon.png",
  "pkg/marcam.js", "pkg/marcam.wasm",
];
const REQUIRED = ["index.html", "app.js"];

self.addEventListener("install", (event) => {
  event.waitUntil((async () => {
    const cache = await caches.open(CACHE);
    const got = await Promise.all(SHELL.map(async (u) => {
      try {
        const r = await fetch(new Request(u, { cache: "no-cache" }));
        if (!r.ok) return false;
        await cache.put(new Request(u), r);
        return true;
      } catch { return false; }
    }));
    // (a shell that could not be fetched: this worker does not take over; the page tries again later)
    if (REQUIRED.some((u) => !got[SHELL.indexOf(u)])) throw new Error("the app shell could not be fetched");
    await self.skipWaiting();
  })());
});

self.addEventListener("activate", (event) => {
  event.waitUntil((async () => {
    for (const k of await caches.keys()) if (k.startsWith("marcam-") && k !== CACHE) await caches.delete(k);
    await self.clients.claim();
  })());
});

const keep = async (req, res) => {
  try {
    if (res.ok && res.status === 200 && res.type !== "opaque") await (await caches.open(CACHE)).put(req, res.clone());
  } catch {}
  return res;
};

self.addEventListener("fetch", (event) => {
  const req = event.request;
  if (req.method !== "GET" || req.headers.has("range")) return;
  const url = new URL(req.url);
  if (url.origin === self.location.origin) {
    if (url.pathname.endsWith("/version.txt")) return;
    event.respondWith((async () => {
      try {
        return await keep(req, await fetch(req, { cache: "no-cache" }));
      } catch (e) {
        const cache = await caches.open(CACHE);
        // (a start with a query, ?testNewOpsRun, finds the page that was kept)
        const hit = (await cache.match(req)) || (req.mode === "navigate" ? await cache.match("index.html", { ignoreSearch: true }) : null);
        if (hit) return hit;
        throw e;
      }
    })());
  } else if (req.url.startsWith(CDN)) {
    event.respondWith((async () => {
      const cache = await caches.open(CACHE);
      return (await cache.match(req)) || keep(req, await fetch(req));
    })());
  }
});
