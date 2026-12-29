// The GPU a test browser draws on, on Linux. With two of them Chrome chooses, by itself and not always the same
// one: on chug the RTX 3080 Ti in December 2026, the RTX 5080 later that month.
import { execFile, spawn } from "node:child_process";
import { existsSync, mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { allProcs } from "./test_browsers.mjs";

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
// (as the suites' findBrowser)
const CHROMES = ["/usr/bin/google-chrome", "/usr/bin/chromium", "/usr/bin/chromium-browser", "/opt/pw-browsers/chromium"];
const smi = (args) => new Promise((resolve) => execFile("nvidia-smi", args, { timeout: 10000 }, (err, out) => resolve(err ? "" : out)));

/** nvidia-smi's index of the card WebGL's `renderer` names, or null. It ends in the card's PCI device number,
 *  "ANGLE (NVIDIA, Vulkan 1.4.357 (NVIDIA NVIDIA GeForce RTX 5080 (0x00002C02)), NVIDIA-620.70.10)"; `cards` is
 *  `nvidia-smi --query-gpu=index,pci.device_id --format=csv,noheader`'s, "1, 0x2C0210DE" (device, then maker). Two
 *  cards of one model can't be told apart: null. */
export function gpuOf(renderer, cards) {
  const id = /\(0x0*([0-9a-f]{1,4})\)/i.exec(renderer)?.[1].padStart(4, "0").toLowerCase();
  const of = cards.split("\n").map((l) => /^\s*(\d+),\s*0x([0-9a-f]{4})10de\s*$/i.exec(l)).filter((m) => m && m[2].toLowerCase() === id);
  return of.length === 1 ? Number(of[0][1]) : null;
}

// (it draws nothing and takes some 20 MB: a card can be nearly full of a server's model)
const PAGE = `data:text/html,<body><script>const g=document.createElement("canvas").getContext("webgl2"),x=g&&g.getExtension("WEBGL_debug_renderer_info");document.body.textContent="RENDERER["+(g?g.getParameter(x?x.UNMASKED_RENDERER_WEBGL:g.RENDERER):"no WebGL")+"]"</script>`;

/** What WebGL says it draws on in a browser started with `flags`, one opened for a moment and closed: {renderer}, or
 *  {why}. */
export async function browserRenderer({ browser = CHROMES.find((p) => existsSync(p)), flags, waitMs = 20000 }) {
  if (!browser) return { why: "no browser found" };
  const profile = mkdtempSync(join(tmpdir(), "marcam-gpu-"));
  const child = spawn(browser, ["--headless=new", "--dump-dom", `--user-data-dir=${profile}`, "--no-first-run", "--no-default-browser-check", "--disable-extensions", ...flags, PAGE], { stdio: ["ignore", "pipe", "ignore"] });
  const kill = () => { try { child.kill("SIGKILL"); } catch {} };
  process.on("exit", kill);
  let out = "", timer;
  child.stdout.on("data", (d) => (out += d));
  // (it ends by itself once it has written the page)
  const why = await Promise.race([
    new Promise((r) => child.on("error", (e) => r(e.message))),
    new Promise((r) => child.on("close", (code) => r(`the browser ended (${code}) without saying`))),
    new Promise((r) => (timer = setTimeout(r, waitMs, `the browser said nothing in ${waitMs / 1000} s`))),
  ]);
  clearTimeout(timer);
  kill();
  process.off("exit", kill);
  // (its helpers end after it, and write in the profile until then)
  for (let i = 0; i < 30 && allProcs().some((p) => p.args.some((a) => a.includes(profile))); i++) await sleep(100);
  try { rmSync(profile, { recursive: true, force: true, maxRetries: 5, retryDelay: 100 }); } catch {}
  const renderer = /RENDERER\[(.*?)\]/s.exec(out)?.[1];
  return renderer ? { renderer } : { why };
}

/** The GPU a test browser started with `flags` draws on: {gpu: nvidia-smi's index}, or {gpu: null, why}. One GPU
 *  alone needs no look. */
export async function browserGpu(opts) {
  const cards = await smi(["--query-gpu=index,pci.device_id", "--format=csv,noheader"]);
  const lines = cards.split("\n").filter((l) => l.trim());
  if (!lines.length) return { gpu: null };
  if (lines.length === 1) return { gpu: parseInt(lines[0], 10) };
  const { renderer, why } = await browserRenderer(opts);
  if (!renderer) return { gpu: null, why };
  const gpu = gpuOf(renderer, cards);
  return gpu === null ? { gpu, why: `it draws on "${renderer}"` } : { gpu };
}
