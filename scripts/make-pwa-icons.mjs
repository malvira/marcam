// Draws web/icons/*.png from web/icons/icon.svg and maskable.svg with the headless browser the
// tests use (no npm packages). Run it after changing an SVG, and commit the PNGs:
//   node scripts/make-pwa-icons.mjs
import { spawnSync } from "node:child_process";
import { mkdtempSync, readFileSync, renameSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { findBrowser, root } from "../web/tests/harness.mjs";

const dir = join(root, "web", "icons");
const jobs = [
  ["icon.svg", "icon-192.png", 192],
  ["icon.svg", "icon-512.png", 512],
  ["maskable.svg", "maskable-512.png", 512],
  ["maskable.svg", "apple-touch-icon.png", 180], // iOS rounds the corners itself: full bleed
];
const tmp = mkdtempSync(join(tmpdir(), "marcam-icons-"));
for (const [src, out, size] of jobs) {
  const svg = readFileSync(join(dir, src), "utf8").replace("<svg ", `<svg width="${size}" height="${size}" `);
  const page = join(tmp, `${out}.html`);
  writeFileSync(page, `<!doctype html><style>html,body{margin:0;background:transparent}svg{display:block}</style>${svg}`);
  const png = join(tmp, out);
  const r = spawnSync(findBrowser(), ["--headless=new", "--no-sandbox", "--disable-gpu", "--hide-scrollbars", "--default-background-color=00000000", `--window-size=${size},${size}`, `--screenshot=${png}`, `file:///${page.replace(/\\/g, "/")}`], { encoding: "utf8" });
  if (r.status !== 0) throw new Error(`${out}: ${r.stderr}`);
  renameSync(png, join(dir, out));
  console.log(`${out} ${size}x${size}`);
}
rmSync(tmp, { recursive: true, force: true });
