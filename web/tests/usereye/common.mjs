// usereye's harness (web/tests/usereye.mjs runs it, then its views in web/tests/usereye/, in order):
// the browser and the page (start), the options (--only, --fast, --url, MARCAM_USEREYE_SHARD,
// MARCAM_USEREYE_SECTIONS, MARCAM_USEREYE_AFTER), the sections' times (SECTION_S) and IN_FAST, want(),
// check() and shot(), the parts made here (STLs, zips) and the helpers that read and drive the page.
// Loaded once: its browser is the one every view drives.

import { spawn, spawnSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { crc32, inflateRawSync, inflateSync } from "node:zlib";
import { capWait, findBrowser, freePort, httpGet, newOpsRun, sleep, startApp, waitFor } from "../harness.mjs";
import { loadExample } from "../example.mjs";
import { curvedPocketsStl, floorAt, roundedFloorAt, roundedRimTriangles } from "../curved_pockets.mjs";
import { finishedPartStl } from "../finished_part.mjs";
import { barPart, flatBarPart, steepPart, draftedPart, openPart, stepPart, stl, throughPart, turnedPart } from "../open_pockets.mjs";
import { glFlags, gpuGuard, onGpu, softwareGl } from "../gpu_guard.mjs";
import { bladeEndsProject } from "../blade_ends.mjs";

softwareGl();

export const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..", "..");
/** web/tests (what the sections' paths start from, as when they were all in web/tests/usereye.mjs). */
export const testsDir = join(root, "web", "tests");
export const shots = join(root, "web", "tests", "screenshots", "usereye");
mkdirSync(shots, { recursive: true });
export const arg = (k) => {
  const i = process.argv.indexOf(k);
  return i > 0 ? process.argv[i + 1] : null;
};

// ---------------------------------------------------------------- PNG pixels
export function png(buf) {
  let p = 8, w = 0, h = 0, ct = 0;
  const idat = [];
  while (p < buf.length) {
    const len = buf.readUInt32BE(p);
    const type = buf.toString("ascii", p + 4, p + 8);
    const data = buf.subarray(p + 8, p + 8 + len);
    if (type === "IHDR") {
      w = data.readUInt32BE(0);
      h = data.readUInt32BE(4);
      ct = data[9];
    } else if (type === "IDAT") idat.push(data);
    p += 12 + len;
  }
  const bpp = ct === 6 ? 4 : 3;
  const raw = inflateSync(Buffer.concat(idat));
  const out = Buffer.alloc(w * h * bpp);
  const stride = w * bpp;
  for (let y = 0; y < h; y++) {
    const f = raw[y * (stride + 1)];
    const row = raw.subarray(y * (stride + 1) + 1, (y + 1) * (stride + 1));
    for (let x = 0; x < stride; x++) {
      const a = x >= bpp ? out[y * stride + x - bpp] : 0;
      const b = y > 0 ? out[(y - 1) * stride + x] : 0;
      const c = x >= bpp && y > 0 ? out[(y - 1) * stride + x - bpp] : 0;
      let v = row[x];
      if (f === 1) v += a;
      else if (f === 2) v += b;
      else if (f === 3) v += (a + b) >> 1;
      else if (f === 4) {
        const pp = a + b - c, pa = Math.abs(pp - a), pb = Math.abs(pp - b), pc = Math.abs(pp - c);
        v += pa <= pb && pa <= pc ? a : pb <= pc ? b : c;
      }
      out[y * stride + x] = v & 255;
    }
  }
  return { w, h, bpp, px: out, at: (x, y) => [out[(y * w + x) * bpp], out[(y * w + x) * bpp + 1], out[(y * w + x) * bpp + 2]] };
}

// ---------------------------------------------------------------- the page
export async function start() {
  const children = [];
  const cleanup = () => children.forEach((c) => { try { c.kill(); } catch {} });
  process.on("exit", cleanup);
  let url = arg("--url");
  if (!url) {
    // served as :8000 is served (the same server: its caching headers too, and cross-origin
    // isolated, so plans are shared by the workers in step as there)
    const port = await freePort();
    children.push(spawn(process.platform === "win32" ? "python" : "python3", [join(root, "scripts", "serve.py"), String(port), root, "--isolated"], { stdio: "ignore" }));
    url = `http://127.0.0.1:${port}/web/`;
    // (node:http, its body read: Node's fetch left a body unread and undici asserted on
    // Windows CI, `assert(!this.paused)`, after e2e had passed)
    await waitFor(async () => { try { return (await httpGet(url)).ok; } catch { return false; } }, "the server", 15000);
  }
  // (operations added planned at once, as before Mar's "new ops should start paused": the
  // sections of other things; "operations paused" opens the app as it is, see appAsIs)
  url = newOpsRun(url);
  const profile = mkdtempSync(join(tmpdir(), "marcam-eye-"));
  const dport = await freePort();
  // (the File System Access API off: a page can't drive the file chooser it opens, Chrome
  // headless cancels it at once; NC exports then download their files, as in Firefox)
  await gpuGuard();
  children.push(onGpu(spawn(findBrowser(), ["--headless=new", "--disable-blink-features=FileSystemAccessLocal", `--remote-debugging-port=${dport}`, `--user-data-dir=${profile}`, "--no-first-run", "--no-default-browser-check", "--disable-background-timer-throttling", "--disable-renderer-backgrounding", "--disable-backgrounding-occluded-windows", ...glFlags(), "about:blank"], { stdio: "ignore" })));
  const version = await waitFor(async () => { try { return (await httpGet(`http://127.0.0.1:${dport}/json/version`)).json(); } catch { return null; } }, "the browser", 20000);
  const ws = new WebSocket(version.webSocketDebuggerUrl);
  await new Promise((r) => ws.addEventListener("open", r, { once: true }));
  let n = 0;
  const waiters = new Map();
  const events = [];
  ws.addEventListener("message", (ev) => {
    const msg = JSON.parse(ev.data);
    if (msg.id && waiters.has(msg.id)) {
      const w = waiters.get(msg.id);
      waiters.delete(msg.id);
      msg.error ? w.reject(new Error(msg.error.message)) : w.resolve(msg.result);
    } else if (msg.method) {
      events.push(msg);
      // (a page's own question: leaving with unsaved changes, a confirm, Save's file name) answered
      // OK, as a person clicks it (a prompt's text as it offers it); left open, the page waits on it and every later step hangs
      if (msg.method === "Page.javascriptDialogOpening") ws.send(JSON.stringify({ id: ++n, method: "Page.handleJavaScriptDialog", params: { accept: true, promptText: msg.params.defaultPrompt ?? "" }, ...(msg.sessionId ? { sessionId: msg.sessionId } : {}) }));
    }
  });
  const send = (method, params = {}, sessionId) => new Promise((resolve, reject) => {
    const id = ++n;
    waiters.set(id, { resolve, reject });
    ws.send(JSON.stringify({ id, method, params, ...(sessionId ? { sessionId } : {}) }));
  });
  const { targetId } = await send("Target.createTarget", { url: "about:blank" });
  const { sessionId } = await send("Target.attachToTarget", { targetId, flatten: true });
  const S = (m, p) => send(m, p, sessionId);
  await S("Page.enable");
  await S("Runtime.enable");
  await S("DOM.enable");
  await S("Emulation.setDeviceMetricsOverride", { width: 1400, height: 900, deviceScaleFactor: 1, mobile: false });
  // (--dark, --light: the page as it looks with the system set to dark or light; neither: as the
  // machine's own setting)
  for (const scheme of ["dark", "light"]) if (process.argv.includes(`--${scheme}`)) await S("Emulation.setEmulatedMedia", { features: [{ name: "prefers-color-scheme", value: scheme }] });
  await S("Page.setInterceptFileChooserDialog", { enabled: true });
  // reading the page: where visible things are, and what they say (never the app's variables)
  const read = async (expr) => {
    const r = await S("Runtime.evaluate", { expression: expr, awaitPromise: true, returnByValue: true });
    // (what was evaluated said: CI showed "reading 'value'" and nothing of where)
    if (r.exceptionDetails) throw new Error(`${r.exceptionDetails.exception?.description || r.exceptionDetails.text} in: ${expr.slice(0, 300)}`);
    return r.result.value;
  };
  await S("Page.navigate", { url });
  return { S, B: send, read, events, url };
}

/** A part like an impeller (a hub along X, three blades out to radius 18), as binary STL
 *  (about 24,000 triangles). */
/** A 5-blade star made along Z, short and wide as Mar's impeller from OpenSCAD (10 long, points 8
 *  out, notches 4), its axis at (dx, dy): its box's middle off that axis (five points: the box
 *  lopsided). */
export function starStl(dy, dz) {
  const pts = [];
  for (let i = 0; i < 10; i++) {
    const a = (2 * Math.PI * i) / 10;
    const r = i % 2 === 0 ? 8 : 4;
    pts.push([r * Math.cos(a) + dy, r * Math.sin(a) + dz]);
  }
  const tris = [];
  const P = (z, q) => [q[0], q[1], z];
  for (let i = 0; i < 10; i++) {
    const [a, b] = [pts[i], pts[(i + 1) % 10]];
    tris.push([P(0, a), P(-10, b), P(0, b)], [P(0, a), P(-10, a), P(-10, b)]);
  }
  // the ends: fans round each end's middle (the axis), outward
  const mid = [dy, dz];
  for (let i = 0; i < 10; i++) {
    const [a, b] = [pts[i], pts[(i + 1) % 10]];
    tris.push([P(0, mid), P(0, a), P(0, b)], [P(-10, mid), P(-10, b), P(-10, a)]);
  }
  const buf = Buffer.alloc(84 + 50 * tris.length);
  buf.write("marcam test: a five-blade star", 0);
  buf.writeUInt32LE(tris.length, 80);
  tris.forEach((tr, k) => tr.forEach((v, j) => v.forEach((x, i) => buf.writeFloatLE(x, 84 + 50 * k + 12 + 12 * j + 4 * i))));
  return buf;
}

/** A bar of radius 7 along X (X -20..0) with a flat 0.5 mm deep on its +Y side (op test parts'
 *  op_sculpt, one flat), its axis at (dy, dz): binary STL. */
export function flatBarStl(dy, dz) {
  const ring = [];
  for (let k = 0; k < 128; k++) {
    const t = (k / 128) * 2 * Math.PI;
    let [y, z] = [7 * Math.cos(t), 7 * Math.sin(t)];
    if (y > 6.5) [y, z] = [6.5, Math.sign(z) * Math.min(Math.abs(z), Math.sqrt(49 - 6.5 * 6.5))];
    ring.push([dy + y, dz + z]);
  }
  const tris = [];
  const P = (x, q) => [x, q[0], q[1]];
  const mid = [dy, dz];
  for (let k = 0; k < 128; k++) {
    const [a, b] = [ring[k], ring[(k + 1) % 128]];
    tris.push([P(-20, a), P(0, a), P(0, b)], [P(-20, a), P(0, b), P(-20, b)], [P(0, mid), P(0, a), P(0, b)], [P(-20, mid), P(-20, b), P(-20, a)]);
  }
  const buf = Buffer.alloc(84 + 50 * tris.length);
  buf.write("marcam test: a bar with a flat", 0);
  buf.writeUInt32LE(tris.length, 80);
  tris.forEach((tr, k) => tr.forEach((v, j) => v.forEach((x, i) => buf.writeFloatLE(x, 84 + 50 * k + 12 + 12 * j + 4 * i))));
  return buf;
}

/** A binary STL's triangles each cut in four `times` times over (the same shape, 4^times as
 *  many triangles: a model as finely made as one from OpenSCAD). */
/** Binary STL `bytes` written as OpenSCAD writes an ASCII STL (its numbers in full). */
export function asciiStl(bytes) {
  const n = bytes.readUInt32LE(80);
  const f = (v) => v.toPrecision(15);
  const parts = ["solid OpenSCAD_Model\n"];
  for (let t = 0; t < n; t++) {
    const o = 84 + 50 * t;
    const g = (k) => f(bytes.readFloatLE(o + 4 * k));
    parts.push(`  facet normal ${g(0)} ${g(1)} ${g(2)}\n    outer loop\n      vertex ${g(3)} ${g(4)} ${g(5)}\n      vertex ${g(6)} ${g(7)} ${g(8)}\n      vertex ${g(9)} ${g(10)} ${g(11)}\n    endloop\n  endfacet\n`);
  }
  parts.push("endsolid OpenSCAD_Model\n");
  return Buffer.from(parts.join(""));
}

/** A zip of `[name, bytes]` files, stored (not compressed). */
/** A zip's files by name (stored or deflated), as the app's File > Save writes them. */
export function zipEntries(buf) {
  const out = new Map();
  for (let at = 0; at + 30 <= buf.length && buf.readUInt32LE(at) === 0x04034b50; ) {
    const flags = buf.readUInt16LE(at + 6), method = buf.readUInt16LE(at + 8);
    let size = buf.readUInt32LE(at + 18);
    const n = buf.readUInt16LE(at + 26), x = buf.readUInt16LE(at + 28);
    const name = buf.subarray(at + 30, at + 30 + n).toString("utf8"), from = at + 30 + n + x;
    // (sizes after the data: from the central directory)
    if (flags & 8) {
      const end = buf.lastIndexOf(Buffer.from([0x50, 0x4b, 0x05, 0x06]));
      for (let c = buf.readUInt32LE(end + 16); buf.readUInt32LE(c) === 0x02014b50; c += 46 + buf.readUInt16LE(c + 28) + buf.readUInt16LE(c + 30) + buf.readUInt16LE(c + 32))
        if (buf.readUInt32LE(c + 42) === at) size = buf.readUInt32LE(c + 20);
    }
    const data = buf.subarray(from, from + size);
    out.set(name, method === 8 ? inflateRawSync(data) : Buffer.from(data));
    at = from + size + (flags & 8 ? (buf.readUInt32LE(from + size) === 0x08074b50 ? 16 : 12) : 0);
  }
  return out;
}
export function storedZip(files) {
  const chunks = [], dir = [];
  let at = 0;
  for (const [name, data] of files) {
    const nm = Buffer.from(name), crc = crc32(data);
    const h = Buffer.alloc(30);
    h.writeUInt32LE(0x04034b50, 0); h.writeUInt16LE(20, 4); h.writeUInt32LE(crc, 14); h.writeUInt32LE(data.length, 18); h.writeUInt32LE(data.length, 22); h.writeUInt16LE(nm.length, 26);
    const c = Buffer.alloc(46);
    c.writeUInt32LE(0x02014b50, 0); c.writeUInt16LE(20, 4); c.writeUInt16LE(20, 6); c.writeUInt32LE(crc, 16); c.writeUInt32LE(data.length, 20); c.writeUInt32LE(data.length, 24); c.writeUInt16LE(nm.length, 28); c.writeUInt32LE(at, 42);
    chunks.push(h, nm, data);
    dir.push(c, nm);
    at += 30 + nm.length + data.length;
  }
  const size = dir.reduce((a, b) => a + b.length, 0);
  const e = Buffer.alloc(22);
  e.writeUInt32LE(0x06054b50, 0); e.writeUInt16LE(files.length, 8); e.writeUInt16LE(files.length, 10); e.writeUInt32LE(size, 12); e.writeUInt32LE(at, 16);
  return Buffer.concat([...chunks, ...dir, e]);
}

export function denserStl(bytes, times) {
  let tris = [];
  const n = bytes.readUInt32LE(80);
  for (let k = 0; k < n; k++) {
    const o = 84 + 50 * k + 12;
    tris.push([0, 1, 2].map((v) => [0, 1, 2].map((i) => bytes.readFloatLE(o + 12 * v + 4 * i))));
  }
  const mid = (a, b) => [0, 1, 2].map((i) => (a[i] + b[i]) / 2);
  for (let t = 0; t < times; t++) {
    const out = [];
    for (const [a, b, c] of tris) {
      const [ab, bc, ca] = [mid(a, b), mid(b, c), mid(c, a)];
      out.push([a, ab, ca], [ab, b, bc], [ca, bc, c], [ab, bc, ca]);
    }
    tris = out;
  }
  const buf = Buffer.alloc(84 + 50 * tris.length);
  buf.write("marcam test: a dense model", 0);
  buf.writeUInt32LE(tris.length, 80);
  tris.forEach((tr, k) => tr.forEach((v, j) => v.forEach((x, i) => buf.writeFloatLE(x, 84 + 50 * k + 12 + 12 * j + 4 * i))));
  return buf;
}

export function bladesStl() {
  const tris = [];
  const quad = (a, b, c, d) => tris.push([a, b, c], [a, c, d]);
  // (a hub of 4000 sides: over 20,000 triangles, as big a file as the page shares the angle
  // search out for)
  const n = 4000;
  const rp = (k, r, x) => {
    const t = (k / n) * 2 * Math.PI;
    return [x, r * Math.cos(t), r * Math.sin(t)];
  };
  for (let k = 0; k < n; k++) {
    quad(rp(k, 6, -30), rp(k + 1, 6, -30), rp(k + 1, 6, 0), rp(k, 6, 0));
    quad([-30, 0, 0], rp(k + 1, 6, -30), rp(k, 6, -30), [-30, 0, 0]);
    quad([0, 0, 0], rp(k, 6, 0), rp(k + 1, 6, 0), [0, 0, 0]);
  }
  for (let b = 0; b < 3; b++) {
    const t = (b / 3) * 2 * Math.PI;
    const [c, s] = [Math.cos(t), Math.sin(t)];
    const at = (x, r, w) => [x, r * c - w * s, r * s + w * c];
    const [x0, x1, r0, r1, w] = [-28, -2, 5, 18, 1.5];
    const P = [[x0, r0, -w], [x1, r0, -w], [x1, r1, -w], [x0, r1, -w], [x0, r0, w], [x1, r0, w], [x1, r1, w], [x0, r1, w]].map(([x, r, ww]) => at(x, r, ww));
    for (const f of [[0, 3, 2, 1], [4, 5, 6, 7], [0, 1, 5, 4], [2, 3, 7, 6], [1, 2, 6, 5], [0, 4, 7, 3]]) quad(P[f[0]], P[f[1]], P[f[2]], P[f[3]]);
  }
  const buf = Buffer.alloc(84 + 50 * tris.length);
  buf.writeUInt32LE(tris.length, 80);
  tris.forEach((t, i) => t.forEach((p, j) => p.forEach((v, k) => buf.writeFloatLE(v, 84 + 50 * i + 12 + 12 * j + 4 * k))));
  return buf;
}

// the fast suite (scripts/check.sh --fast) runs the core path only: a new project, a part put in
// the vise, an operation edited live, the playback, NC exports. The rest is the full suite's.
//   --fast              the core path, and the sections in IN_FAST (the warnings and errors bar)
//   --only "<words>"    the core path and the sections whose heading has those words (a new
//                       feature's own section, before it is merged)
export const ONLY = arg("--only")?.toLowerCase();
// MARCAM_USEREYE_SHARD=k/n: the whole run in n runs. Each section (by its heading) in one of them, balanced
// by its time (SECTION_S below), the core path in each, what comes before the sections in the first.
export const SHARD = /^([0-9]+)\/([0-9]+)$/.exec(process.env.MARCAM_USEREYE_SHARD || "")?.slice(1).map(Number) ?? null;
// (scripts/retry.mjs, a failed section run again by itself) MARCAM_USEREYE_SECTIONS: a JSON list of
// headings, exactly: the core path and those sections. MARCAM_USEREYE_AFTER=<heading>: the sections the
// run would do after that one (the rest of a run that stopped in it), without what comes before them.
export const SECTIONS = process.env.MARCAM_USEREYE_SECTIONS ? JSON.parse(process.env.MARCAM_USEREYE_SECTIONS) : null;
export const AFTER = process.env.MARCAM_USEREYE_AFTER || null;
export const ALL = !process.env.MARCAM_USEREYE_FAST && !process.argv.includes("--fast") && !ONLY && !SECTIONS;
export const FAST = !ALL || !!AFTER || (!!SHARD && SHARD[0] !== 1);
export const wanted = [];
// (MARCAM_USEREYE_SHARD) each section's time on GitHub's runners, [Ubuntu, Windows] seconds (full-20,
// 2026-12-04, from the sections' starts in its logs). The sections are dealt to the n runs by them, the
// longest first, each to the run where the larger of its Ubuntu and Windows loads (each against its own
// average) stays smallest: Ubuntu's gate, and Windows' monitor not left far behind ("finish test and its
// profile" takes 9 min on Ubuntu, 45 on Windows). The first run also does what comes before the sections
// (about [400, 600] s). A section not in the list goes by a hash of its heading. Mar's impeller
// (fixtures-local, the PC) makes three of them longer there; on GitHub they skip.
export const SECTION_S = {
  "finish test and its profile": [546, 2672], "finish slider": [432, 945], "every pick removed": [304, 365],
  "moved, the stock changed": [263, 321], "bar finish test and its grades": [218, 528],
  "adaptive finishing": [203, 888], "finish test on the plate of its .scad": [183, 404],
  "the view's paths and setups": [166, 179], "a setup's work zero (WCS)": [164, 198],
  "picks on cells alike": [153, 343], "adaptive finish on the 4th axis": [125, 207],
  "the cut piece carried on": [122, 144], "the playback's part and stock outline": [116, 572],
  "indexed roughing, timed": [105, 222], "a dense model, typed in": [82, 242],
  "pockets on the 4th axis, indexed": [79, 86], "rest roughing on the 4th axis": [77, 83],
  "picking finer than faces": [76, 83], "facing to the stock's edge": [75, 116],
  "pockets that go through": [75, 81], "rotary pocket roughing (4-axis simultaneous)": [72, 104],
  "playback: one clock": [70, 102], "pockets of any floor": [65, 78],
  "3D roughing: no rapid through stock": [63, 134], "a rim pocket on a faced bar, indexed": [63, 66],
  "a pocket with a rounded rim": [62, 83], "rotary flowline (4-axis simultaneous)": [60, 65],
  "pockets open on drafted sides": [59, 63], "flowline on picked faces": [59, 63],
  "a new 4th-axis setup and a slow .scad": [58, 70], "pockets open at the side": [58, 63],
  "picks on a 3D roughing and a waterline": [56, 57], "one background simulation per edit": [55, 79],
  "an overloaded operation": [51, 56], "why an operation is not added": [49, 114],
  "rotary parallel (4-axis simultaneous)": [49, 51], "operations paused": [48, 53],
  "a new vise setup's default zero": [48, 53], "each part file its own bytes": [30, 40], "a STEP part kept beside another, saved and opened": [40, 50], "a STEP part in inches, saved and opened": [30, 40], "a setup's STEP that can't be read": [30, 40], "an odd count centred": [47, 49], "a part with a flat centred": [10, 15],
  "a picked entry hovered lights it on the part": [45, 51], "finishes beside steep walls": [44, 45],
  "a wall on the simulation's cells": [44, 45], "a setup's material and G-code output": [43, 52],
  "the stock at rest, untouched": [41, 58], "a pocket over a step": [41, 45],
  "a flat pocket on a bar, indexed": [41, 44], "a tool's reach on the stock as cut": [41, 0],
  "sharp with an operation selected": [40, 83], "under an overhang": [40, 44],
  "rotary deburr (4-axis simultaneous)": [39, 49], "rotary wall finishing (4-axis simultaneous)": [38, 51],
  "a custom toolpath": [38, 46], "a rapid into the stock counted": [40, 50], "a download with a rapid into the stock": [50, 60], "import nc": [38, 46], "a custom program's unsupported G code": [15, 20], "tree rows: the whole row": [38, 45],
  "Makera's tools in the library": [37, 42], "the playback in 3D": [33, 65],
  "the stock without a click": [30, 186], "a big ASCII STL": [60, 90], "a project it cannot read": [10, 15], "toolpaths drawn as they are planned": [25, 34],
  "the holder check's near miss": [22, 69], "knurl: diamond or straight": [19, 37],
  "Alt+Up after a click": [11, 17], "a tapered ball on the 4th axis": [9, 10], "sharp in the vise": [8, 14],
  "the stock follows its handles": [90, 140], "the view dragged while it plays": [8, 11], "New while an example loads": [7, 8], "the engine after a panic": [20, 30], "a project opened as the one before is planned": [30, 45], "the setup list steady": [40, 60], "NC export packs": [110, 160], "export all NC": [110, 160], "a rest roughing's export": [25, 35], "G-code saved is current": [30, 45], "each setup's own machine": [30, 45], "a rest pocket after an edited one": [25, 35], "NC exports dragged into another order": [120, 170], "an engine worker that cannot be started": [110, 125], "names with markup": [30, 45], "the app with every other server blocked": [15, 25], "the app starts with a blank project": [35, 60], "a file given before the app is ready": [240, 450], "a .scad dropped on the page": [20, 40], "a stock from a file, the part with no file": [40, 80], "a relief waited for, the project changed meanwhile": [60, 90], "a relief typed by hand, in inches": [40, 60], "the part replaced, its stock from a file": [120, 240], "the picks kept, the setups with parts of their own": [80, 160], "a changed part imported under its old name": [40, 90],
  "rotary adaptive finish across its slider at 0": [0, 0], "rotary adaptive finish across its slider at 0.4": [0, 0],
  "rotary adaptive finish across its slider at 0.6": [0, 0], "rotary adaptive finish across its slider at 1": [0, 0], "the pockets of a STEP part": [0, 0],
  "flowline tip lands and end faces": [40, 50],
  "a contour that clears the rest": [60, 90],
  "two-sided tolerance round a square bar": [25, 35],
  "cut direction on twisted blades": [65, 80],
  "the impeller's material left turned on": [0, 0],
  "the impeller's material left": [0, 0],
  "an overcut in fuchsia": [0, 0],
  "material left in the vise": [0, 0],
  "the surface finish view": [0, 0],
  "an open relief in the vise": [0, 0],
  "the view's grid": [40, 60],
};
export let shardPlan = null;
export const shardOf = (heading) => {
  if (!shardPlan) {
    const n = SHARD[1];
    const pre = [400, 600];
    const all = Object.entries(SECTION_S);
    const avg = [0, 1].map((o) => (pre[o] + all.reduce((t, [, c]) => t + c[o], 0)) / n);
    const load = Array.from({ length: n }, (_, k) => (k === 0 ? [...pre] : [0, 0]));
    const size = (c) => Math.max(c[0] / avg[0], c[1] / avg[1]);
    shardPlan = new Map();
    let zero = 0;
    for (const [h, c] of all.sort((x, y) => size(y[1]) - size(x[1]))) {
      let k = 0;
      for (let j = 1; j < n; j++) if (size([load[j][0] + c[0], load[j][1] + c[1]]) < size([load[k][0] + c[0], load[k][1] + c[1]]) - 1e-9) k = j;
      // (sections CI skips, Mar's own parts beside the checkout, cost nothing there: dealt to the
      // shards in turn, not all to one; the PC runs them, an impeller's an hour together)
      if (!c[0] && !c[1]) k = zero++ % n;
      shardPlan.set(h, k);
      load[k] = [load[k][0] + c[0], load[k][1] + c[1]];
    }
  }
  if (shardPlan.has(heading)) return shardPlan.get(heading);
  let h = 0;
  for (const c of heading) h = (h * 31 + c.charCodeAt(0)) >>> 0;
  return h % SHARD[1];
};
// (AFTER: false until that heading has been passed; "at" while its own blocks come)
// (the sections the fast suite runs too, after the core path: the warnings and errors bar holds
// every warning and error, so a page that cannot show them is broken; Mar, 2026-12-16)
export const IN_FAST = ["the warnings and errors bar"];
export let passed = AFTER ? false : true;
export const want = (heading) => {
  if (passed !== true) {
    if (heading === AFTER) {
      passed = "at";
      return false;
    }
    if (passed === false) return false;
    passed = true;
  }
  const on = SECTIONS ? SECTIONS.includes(heading) : SHARD ? shardOf(heading) === SHARD[0] - 1 : ALL || (!!ONLY && heading.toLowerCase().includes(ONLY)) || (process.argv.includes("--fast") && IN_FAST.includes(heading));
  if (on) wanted.push(heading);
  // (its checks' times by section: web/tests/timings.mjs; the section said, for scripts/retry.mjs)
  if (on) globalThis.__timingSection?.(heading);
  if (on) console.log(`--- section: ${heading}`);
  return on;
};
// (the SolidCraft sections need web/pkg/marcam_sc.wasm, which only scripts/build-step-wasm.sh makes: on GitHub, where
// the browser shards run the build job's engine, they skip with a note (the step job runs them with the module);
// anywhere else a missing module is a failure, so a gate on the PC never passes without them)
export const solidcraftSection = (heading) => {
  if (!want(heading)) return false;
  if (existsSync(join(root, "web", "pkg", "marcam_sc.wasm"))) return true;
  if (process.env.GITHUB_ACTIONS) console.log("      (skipped on CI: the SolidCraft module is not built in this job: the step job runs it)");
  else check(`${heading}: the SolidCraft module is there`, false, "web/pkg/marcam_sc.wasm is missing: build it: scripts/build-step-wasm.sh");
  return false;
};
export const SLACK = Number(process.env.MARCAM_PERF_SLACK || 1);
/** Why the sharp (exact) stock is not drawn here: "" where it is. Told by what draws: the app says it skipped it only
 *  once it has been asked for, and read before that it was waited for and judged where there is none. */
export const softDrawn = () => read("window.__marcam.machining.state.exactSkipped || (() => { const gl = window.__marcam.state.three?.renderer.getContext(); if (!gl) return ''; const e = gl.getExtension('WEBGL_debug_renderer_info'); return /swiftshader|llvmpipe|softpipe|basic render/i.test(String(gl.getParameter(e ? e.UNMASKED_RENDERER_WEBGL : gl.RENDERER))) ? 'software GL' : ''; })()");
// (the playback keeps its own view toggles, remembered in this browser, Mar 2026-12-11: the Simulated stock one
// pressed in the planning view says nothing of the playback's, which an earlier section may have left off) the
// stock on in the view as it is now, the playback's once it is open: the playback then simulates the stock along
export const stockToggleOn = async () => {
  if (!(await read("[...document.querySelectorAll('.view-toggles button')].find((b) => /Simulated stock/.test(b.title))?.getAttribute('aria-pressed') === 'true'"))) await click(".view-toggles button[title^='Simulated stock']");
};
export const { S, B, read, events, url } = await start();
/** The app up after a navigation (its engine answered: version, profiles; a blank project begun);
 *  if not in 2 minutes, what it was waiting on said before failing: its engine calls not
 *  answered, the page's console and exceptions since, its workers, the wasm and worker fetches
 *  and the memory (a fresh load once sat at "Loading engine..." on :8000). */
export let appLoads = 0;
export const appUp = async () => {
  const from = events.length;
  const ok = await waitFor(() => read("!!document.getElementById('status') && !/Loading engine/i.test(document.getElementById('status').textContent) && document.body.dataset.state !== 'busy'"), "the app", 120000).then(() => true, () => false);
  if (ok) {
    // (what builds up over a long run, said at each load: the browser's workers and pages, the
    // page's heap)
    appLoads++;
    const t = await S("Target.getTargets").then((r) => r.targetInfos).catch(() => []);
    const heap = await read("performance.memory ? Math.round(performance.memory.usedJSHeapSize / 1e6) : -1").catch(() => -1);
    console.log(`      (load ${appLoads}: ${t.filter((x) => /worker/.test(x.type)).length} workers, ${t.filter((x) => x.type === "page").length} pages, heap ${heap} MB)`);
    return;
  }
  const page = await read(`JSON.stringify({ status: document.getElementById('status')?.textContent, state: document.body.dataset.state, inFlight: window.__marcam?.inFlight?.() ?? 'no __marcam', mem: performance.memory ? Math.round(performance.memory.usedJSHeapSize / 1e6) + ' MB' : null, res: performance.getEntriesByType('resource').filter((e) => /wasm|worker|marcam\.js/.test(e.name)).map((e) => [e.name.split('/').pop(), Math.round(e.startTime), Math.round(e.responseEnd), e.transferSize]) })`).catch((e) => `read failed: ${e.message}`);
  const said = events.slice(from).filter((e) => /consoleAPICalled|exceptionThrown|Inspector\.|crash/i.test(e.method || "")).slice(-20).map((e) => e.method === "Runtime.consoleAPICalled" ? `${e.params.type}: ${(e.params.args || []).map((a) => a.value ?? a.description).join(" ").slice(0, 300)}` : e.method === "Runtime.exceptionThrown" ? `exception: ${e.params.exceptionDetails?.exception?.description?.slice(0, 300) || e.params.exceptionDetails?.text}` : e.method);
  const targets = await S("Target.getTargets").then((r) => r.targetInfos.map((t) => `${t.type}:${t.url.split('/').pop()}`)).catch(() => []);
  console.log(`      (the app not up in 2 min: ${page}; console: ${JSON.stringify(said)}; targets: ${JSON.stringify(targets)})`);
  throw new Error("timed out waiting for the app (false)");
};
/** The same, with the knob example loaded: for the sections that work on it (the app starts with a blank project). */
export const knobUp = async () => {
  await appUp();
  await loadExample(read, "knob");
};
/** The app's address as a person has it: without the tests' knob that plans a new operation at
 *  once (`testNewOpsRun`, harness.mjs), the rest of its query kept (`testNoSW`: no service worker
 *  between the test and the app). */
export const appAsIs = (u) => u.replace(/([?&])testNewOpsRun=1(&|$)/, (_, lead, rest) => (rest ? lead : ""));
export const fails = [];
export let step = 0;
/** The next screenshot's number (for the views that take their own). */
export const nextStep = () => ++step;
export const shot = async (name) => {
  const { data } = await S("Page.captureScreenshot", { format: "png" });
  const buf = Buffer.from(data, "base64");
  writeFileSync(join(shots, `${String(++step).padStart(2, "0")}_${name}.png`), buf);
  return png(buf);
};
export const check = (name, ok, detail = "") => {
  console.log(`${ok ? "PASS" : "FAIL"}  ${name}${detail ? `  (${detail})` : ""}`);
  if (!ok) fails.push(name);
};

// ---- visible things, by what a person sees
export const VISIBLE = `(e) => { if (!e) return false; if (e.checkVisibility && !e.checkVisibility({ contentVisibilityAuto: true, opacityProperty: true, visibilityProperty: true })) return false; const r = e.getBoundingClientRect(); if (r.width < 2 || r.height < 2) return false; const s = getComputedStyle(e); if (s.visibility === 'hidden' || s.display === 'none' || +s.opacity === 0) return false; const x = r.left + r.width / 2, y = r.top + r.height / 2, on = x >= 0 && x < innerWidth && y >= 0 && y < innerHeight, x0 = Math.max(0, r.left), x1 = Math.min(innerWidth, r.right), y0 = Math.max(0, r.top), y1 = Math.min(innerHeight, r.bottom); if (x1 - x0 < 1 || y1 - y0 < 1) return false; const cx = on ? x : Math.min(innerWidth - 1, (x0 + x1) / 2), cy = on ? y : Math.min(innerHeight - 1, (y0 + y1) / 2); const c = document.elementFromPoint(cx, cy); return !!c && (c === e || e.contains(c) || (on && c.contains(e))); }`;
// (the warnings and errors went to the bar under the views, Mar 2026-12-16) the summary's visible
// lines and the bar's, read as a person reads them with the bar unfolded, then left as it was
export const SUMMARY_LINES = `(() => { const v = ${VISIBLE}; const d = document.getElementById('issues'); const was = d ? d.open : false; if (d) d.open = true; const box = (e) => { const r = e.getBoundingClientRect(); return r.width >= 2 && r.height >= 2; }; const t = [...document.querySelectorAll('#summary *')].filter((e) => v(e)).concat([...document.querySelectorAll('#issuesList *')].filter(box)).map((e) => e.textContent.trim()); if (d) d.open = was; return t; })()`;
// (the same, as one text: the summary's and, unfolded, the bar's, one line per line a person reads; its
// folded boxes their headline alone, as they were in the summary)
export const RESULT_TEXT = `(() => { const d = document.getElementById('issues'); const was = d ? d.open : false; if (d) d.open = true; const t = document.getElementById('summary').innerText + (d && !d.classList.contains('hidden') ? String.fromCharCode(10) + document.getElementById('issuesList').innerText : ''); if (d) d.open = was; return t; })()`;
/** The centre of the visible element (`css` selector, its text matching `text`). */
export const where = (css, text) => read(`(() => { const vis = ${VISIBLE}; const re = ${text ? `new RegExp(${JSON.stringify(text)}, 'i')` : "null"}; for (const e of document.querySelectorAll(${JSON.stringify(css)})) { if (re && !re.test(e.textContent.trim() || e.value || e.title || '')) continue; if (e.getBoundingClientRect().width < 2) continue; e.scrollIntoView({ block: 'nearest' }); if (!vis(e)) continue; const r = e.getBoundingClientRect(); const x = r.left + r.width / 2, y = r.top + r.height / 2; if (x >= 0 && x < innerWidth && y >= 0 && y < innerHeight) return [x, y]; return [Math.min(innerWidth - 1, (Math.max(0, r.left) + Math.min(innerWidth, r.right)) / 2), Math.min(innerHeight - 1, (Math.max(0, r.top) + Math.min(innerHeight, r.bottom)) / 2)]; } return null; })()`);
export const click = async (css, text) => {
  const p = await where(css, text);
  if (!p) throw new Error(`nothing visible to click: ${css} ${text ?? ""}`);
  await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: p[0], y: p[1] });
  await S("Input.dispatchMouseEvent", { type: "mousePressed", x: p[0], y: p[1], button: "left", clickCount: 1 });
  await S("Input.dispatchMouseEvent", { type: "mouseReleased", x: p[0], y: p[1], button: "left", clickCount: 1 });
  return p;
};
/** A project just opened: more than `n` setups in its tree, the page not busy, and the shown setup's
 *  "Detected:" line in (the app says "Opened" after it). The page can say done before that, when the
 *  plan of the project before ends while this one is read; the line then came in between a click's
 *  aim and its press, the setups under it moved 21 px, and the click hit nothing (full-55, Windows).
 *  (more setups than the page's start example has, one: else that one passes for the project) */
export const projectOpened = async (n = 1) => {
  await waitFor(() => read(`document.querySelectorAll('#tree .tree-setup[data-setup]').length > ${n} && document.body.dataset.state !== 'busy'`), "the project opened", 120000 * SLACK);
  // (drawn again meanwhile, its line is looked for again)
  await waitFor(() => read("(async () => { const t = window.__marcam.tree; const d = t.detecting(); if (await Promise.race([d, new Promise((r) => setTimeout(r, 5000, 'late'))]) === 'late') return false; return d === t.detecting(); })()"), "the opened project's Detected: line", 60000 * SLACK);
};
/** The warnings and errors bar under the views unfolded, by a click on it as a person does. */
export const openIssues = async () => {
  await waitFor(() => read("!document.getElementById('issues').classList.contains('hidden')"), "the warnings and errors bar", 300000 * SLACK).catch(() => {});
  if (!(await read("!!document.getElementById('issues')?.open"))) await click("#issues > summary");
};
export const drag = async (from, to, steps = 12) => {
  await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: from[0], y: from[1] });
  await sleep(50);
  await S("Input.dispatchMouseEvent", { type: "mousePressed", x: from[0], y: from[1], button: "left", clickCount: 1 });
  for (let i = 1; i <= steps; i++) await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: from[0] + ((to[0] - from[0]) * i) / steps, y: from[1] + ((to[1] - from[1]) * i) / steps, button: "left", buttons: 1 });
  const mid = await read("document.getElementById('handleReadout') && getComputedStyle(document.getElementById('handleReadout')).display !== 'none' && !document.getElementById('handleReadout').classList.contains('hidden') ? document.getElementById('handleReadout').textContent : ''");
  await S("Input.dispatchMouseEvent", { type: "mouseReleased", x: to[0], y: to[1], button: "left", clickCount: 1 });
  return mid;
};
export const key = async (k, mods = 0) => {
  await S("Input.dispatchKeyEvent", { type: "keyDown", key: k, modifiers: mods, windowsVirtualKeyCode: k.length === 1 ? k.toUpperCase().charCodeAt(0) : 0 });
  await S("Input.dispatchKeyEvent", { type: "keyUp", key: k, modifiers: mods });
};
export const type = async (ch) => {
  // (a full stop's key code is 190: its character code, 46, is the Delete key's)
  await S("Input.dispatchKeyEvent", { type: "keyDown", key: ch, text: ch, windowsVirtualKeyCode: ch === "." ? 190 : ch === "-" ? 189 : ch.charCodeAt(0) });
  await S("Input.dispatchKeyEvent", { type: "keyUp", key: ch });
};
/** Where on the screen a click picks the pickable `pred` finds (its faces, not hidden), or null. */
export const faceAt = (pred) => `(() => { const t = window.__marcam.state.tree, v = window.__marcam.state.three; const target = t.pick?.list.find(${pred}); if (!target) return null; const want = new Set(target.faces); const tri = t.regions.tri; const el = v.renderer.domElement, rc = el.getBoundingClientRect(); const ray = new v.THREE.Raycaster(); for (let k = 0; k < t.regions.of.length; k++) { if (!want.has(t.regions.list[t.regions.of[k]].id)) continue; for (const w of [[1/3, 1/3, 1/3], [0.8, 0.1, 0.1], [0.1, 0.8, 0.1], [0.1, 0.1, 0.8]]) { const c = new v.THREE.Vector3(...[0, 1, 2].map((d) => w[0] * tri[9*k+d] + w[1] * tri[9*k+3+d] + w[2] * tri[9*k+6+d])); const p = c.clone().project(v.camera); if (Math.abs(p.x) > 0.9 || Math.abs(p.y) > 0.9) continue; const sx = ((p.x + 1) / 2) * rc.width, sy = ((1 - p.y) / 2) * rc.height; const on = (dx, dy) => { ray.setFromCamera(new v.THREE.Vector2(((sx + dx) / rc.width) * 2 - 1, -((sy + dy) / rc.height) * 2 + 1), v.camera); const h = ray.intersectObject(t.pickMesh)[0]; return h && want.has(t.regions.list[t.regions.of[h.faceIndex]].id) ? h : null; }; const hit = on(0, 0); if (!hit || hit.point.distanceTo(c) > 0.05) continue; if (![[3, 0], [-3, 0], [0, 3], [0, -3]].every(([dx, dy]) => on(dx, dy))) continue; return [Math.round(rc.left + sx), Math.round(rc.top + sy)]; } } return null; })()`;
/** The finish test wizard's plate "as before" (its own 10 mm domes), for the checks made on it. */
export const oldPlate = () => read("(() => { const s = document.querySelector('#finishWizard [name=plate]'); if (s) { s.value = 'own'; s.dispatchEvent(new Event('change', { bubbles: true })); } return true; })()");
export const viewRect = () => read("(() => { const r = document.getElementById('view3d').getBoundingClientRect(); return [r.left, r.top, r.width, r.height].map(Math.round); })()");
/** The negative checks, at every step: no dialog up, no Generate card, no red error. */
export const clean = async (what) => {
  const s = await read(`(() => { const vis = ${VISIBLE}; return { dialog: [...document.querySelectorAll('dialog')].some((d) => d.open && !d.classList.contains('embedded') && vis(d)), generate: [...document.querySelectorAll('button')].some((b) => /^Generate$/.test(b.textContent.trim()) && vis(b)) || (vis(document.getElementById('emptyState')) && /\\bGenerate\\b/.test(document.getElementById('emptyState').textContent)), error: vis(document.getElementById('error')) ? document.getElementById('error').textContent.trim() : '' }; })()`);
  check(`${what}: no dialog, no Generate card, no red error`, !s.dialog && !s.generate && !s.error, JSON.stringify(s));
  // (the view's Simulated stock turned off again if a case turned it on: it is remembered, and
  // a project loaded with it on is simulated by itself, its stock then standing in for the
  // part and the paths the cases after look at)
  await read("(() => { const b = [...document.querySelectorAll('.view-toggles button')].find((b) => /Simulated stock/.test(b.title)); if (b && b.getAttribute('aria-pressed') === 'true') b.click(); return true; })()");
};
/** The visible 3D views (canvases of the view's size), and whether the one at its centre is
 *  what is under the pointer there. */
export const views = () => read(`(() => { const vis = ${VISIBLE}; const host = document.getElementById('view3d'); const cs = [...host.querySelectorAll('canvas')].filter((c) => c.getBoundingClientRect().width > 200 && vis(c)); const r = host.getBoundingClientRect(); const top = document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2); return { n: cs.length, top: top?.tagName }; })()`);
/** Pixels of the handles' colours in the view: red, green, blue (pure, bright). */
export function handleColours(img, [x0, y0, w, h]) {
  const n = { red: 0, green: 0, blue: 0 };
  const pts = { red: [], green: [], blue: [] };
  for (let y = y0; y < y0 + h; y += 1)
    for (let x = x0; x < x0 + w; x += 1) {
      const [r, g, b] = img.at(x, y);
      const k = r > 200 && g < 70 && b < 70 ? "red" : g > 200 && r < 90 && b < 90 ? "green" : b > 200 && r < 70 && g < 90 ? "blue" : null;
      if (k) {
        n[k]++;
        if (pts[k].length < 4000) pts[k].push([x, y]);
      }
    }
  return { n, pts };
}
/** The centroid of the part's colour (#c8ccd2, lit: greys) in the view. */
/** Where the part is drawn on the screen: its drawn meshes' box (the part's group, or the
 *  playback's copy of it) projected by the camera, `{cx, w, h}` in page pixels; null when
 *  none is drawn. (CI's software GL: grey pixels matched the stock and the panes as well,
 *  a drag of 60 px read as 2) */
export const partDrawn = () => read(`(() => { const v = window.__marcam.state.three; const T = v.THREE; const shown = (o) => { for (let x = o; x; x = x.parent) { if (!x.visible) return false; if (x === v.scene) return true; } return false; }; const box = new T.Box3(); const add = (root) => root?.traverse((o) => { if ((o.isMesh) && shown(o) && o.geometry?.attributes?.position?.count) { o.updateMatrixWorld(true); if (!o.geometry.boundingBox) o.geometry.computeBoundingBox(); box.union(o.geometry.boundingBox.clone().applyMatrix4(o.matrixWorld)); } }); add(v.groups.part); v.groups.work?.children.forEach((c) => c.userData.shared && add(c)); if (box.isEmpty()) return null; const el = v.renderer.domElement, rc = el.getBoundingClientRect(); let lo = [Infinity, Infinity], hi = [-Infinity, -Infinity]; for (const x of [box.min.x, box.max.x]) for (const y of [box.min.y, box.max.y]) for (const z of [box.min.z, box.max.z]) { const p = new T.Vector3(x, y, z).project(v.camera); const sx = rc.left + ((p.x + 1) / 2) * rc.width, sy = rc.top + ((1 - p.y) / 2) * rc.height; lo = [Math.min(lo[0], sx), Math.min(lo[1], sy)]; hi = [Math.max(hi[0], sx), Math.max(hi[1], sy)]; } return { cx: (lo[0] + hi[0]) / 2, cy: (lo[1] + hi[1]) / 2, w: Math.round(hi[0] - lo[0]), h: Math.round(hi[1] - lo[1]) }; })()`);
