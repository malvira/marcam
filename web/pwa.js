// Installable app: registers the service worker (web/sw.js) that keeps the app shell for an
// offline start. No UI: the browser's own install prompt is the only way in. Skipped on a page
// that is not a secure context (http on a LAN address), under automation, and with
// ?testNoSW (the tests' pages: a worker in between would change what they time and count).
if ("serviceWorker" in navigator && isSecureContext && !navigator.webdriver && !new URLSearchParams(location.search).has("testNoSW")) {
  addEventListener("load", () => {
    // (after the page's own start: nothing of the app waits for it)
    setTimeout(() => navigator.serviceWorker.register("./sw.js", { scope: "./", updateViaCache: "none" }).catch(() => {}), 1000);
  });
}
