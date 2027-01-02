// Project workflow for the web app: New (a setup dialog: name, machine, setup type, part,
// stock), Open (also drag-and-drop), Save / Save as (one .marcam.json file with the part mesh
// embedded), Import STL (binary or ASCII, mm or inch, through the same dialog), editing a
// setup (its type, machine, stock, origin, holding: converting it when the type changes),
// adding a setup, unsaved-changes tracking and warnings, and an undo for setup changes.

import { setupDialog } from "./setupdialog.js";
import { handled, mergeDefaults, scaleTyped, SCALED_FIELDS, typedBlockCoords, BLOCK_ERROR } from "./opkeep.js";
import { applyDefault } from "./fixturepresets.js";
import { revolveProfile } from "./meshes.js";
import { encodeStl, isAsciiStl, parseAsciiStl } from "./stl.js";

export { encodeStl };

/** Bytes of base64 text `b64`. (Not Uint8Array.from with a function: a call a byte, seconds
 *  for a big part file.) */
export function fromBase64(b64) {
  const s = atob(b64);
  const out = new Uint8Array(s.length);
  for (let i = 0; i < s.length; i++) out[i] = s.charCodeAt(i);
  return out;
}

/** Part files larger than this: how long reading one has taken said as it goes. */
const BIG_PART = 8 << 20;

/** The file format Save writes: the project, and the mesh bytes it names, in one file. */
export const FILE_FORMAT = "marcam-project";
/** Project files saved before the rename (4cam -> marcam, `.4cam.json`) open too. */
export const LEGACY_FILE_FORMATS = ["4cam-project"];

/** A text as a file name: no characters Windows refuses, spaces as _. */
const fileName = (x) => String(x).replace(/[<>:"/\\|?*\u0000-\u001f]/g, "_").replace(/\s+/g, "_").replace(/[._]+$/, "");
/** The operation's part of a default file name: its name, or with none its type's title less its
 *  qualifier ("Facing (3-axis)" -> "Facing"). */
export const opFileName = (op, title) => fileName(op.name || String(title(op)).replace(/\s*\([^)]*\)$/, ""));

/** (Mar, 2026-12-07: "NC export names should default to the name of the operation with an
 *  appended number if not a unique name. They should be prepended with index for the order of the
 *  NC files. The middle feild should be the T# index. so like 1-T1-Facing"; and yes, programs and
 *  Save G-code too) A new NC file's name: `place` (its order among its kind of files), its tools
 *  (T1, or T1+T2 when its operations `ops` use several, in their order) and its first operation's
 *  name (`title(op)` when it has none), made a file name (no characters Windows refuses, spaces as
 *  _), with -2, -3... when one of the names `taken` already has that operation's name. A name typed
 *  later is kept as typed. */
export function ncName(place, ops, taken, title, fallback) {
  const tools = [...new Set(ops.map((o) => o.tool).filter((n) => n != null))];
  const head = `${place}-${tools.length ? tools.map((n) => `T${n}`).join("+") : "T"}`;
  const base = (ops[0] ? opFileName(ops[0], title) : fileName(fallback)) || fallback;
  // (the operation-name part of the names already there: "1-T1-Facing" -> "Facing")
  const names = new Set(taken);
  const parts = new Set(taken.map((n) => /^\d+-T[^-]*-(.+)$/.exec(n)?.[1]).filter(Boolean));
  let tail = base;
  for (let k = 2; parts.has(tail) || names.has(`${head}-${tail}`); k++) tail = `${base}-${k}`;
  return `${head}-${tail}`;
}

/** A new program's name (the file Save G-code writes): ncName, its place among all the
 *  project's programs (they are written side by side, so named apart across setups). */
export function programName(doc, ops, title) {
  const all = doc.setups.flatMap((x) => x.outputs || []);
  return ncName(all.length + 1, ops, all.map((o) => o.name), title, "program");
}

/** The setup types, as the dialog and the tree name them. */
export const KINDS = {
  rotary: "Rotary 4th axis",
  indexed: "Indexed 3+1",
  vise: "3-axis vise",
};


// ------------------------------------------------------------------ STL

/** Triangles of an STL file (binary or ASCII), as 9 floats each. Throws on anything else. */
export function parseStl(bytes) {
  const b = bytes instanceof Uint8Array ? bytes : new Uint8Array(bytes);
  if (b.length >= 84) {
    const dv = new DataView(b.buffer, b.byteOffset, b.byteLength);
    const n = dv.getUint32(80, true);
    if (n > 0 && 84 + 50 * n === b.length) {
      const tris = new Float32Array(9 * n);
      for (let t = 0; t < n; t++) for (let k = 0; k < 9; k++) tris[9 * t + k] = dv.getFloat32(84 + 50 * t + 12 + 4 * k, true);
      return { tris, ascii: false };
    }
  }
  if (isAsciiStl(b)) return { tris: parseAsciiStl(b), ascii: true };
  throw new Error("not an STL file: neither a binary STL (its size does not match its triangle count) nor an ASCII one (it does not start with \"solid\")");
}

/**
 * ASCII STL `bytes` as a binary STL, read in a worker (stl-worker.js): a 140 MB file takes
 * seconds there, and the page goes on meanwhile. `progress(f)`: the share read so far (0..1).
 * Without workers (node), read here.
 */
export function asciiToBinary(bytes, name = "", progress) {
  if (typeof Worker === "undefined") return Promise.resolve(encodeStl(parseAsciiStl(bytes, progress), `marcam: ${name || "part"}`));
  const w = new Worker(new URL("./stl-worker.js", import.meta.url), { type: "module" });
  return new Promise((resolve, reject) => {
    w.onerror = (e) => reject(new Error(e.message || "the STL reader could not be started"));
    w.onmessage = ({ data }) => {
      if (data.progress !== undefined) return progress?.(data.progress);
      if (data.error) reject(new Error(data.error));
      else resolve(data.stl);
    };
    // (a copy: the caller keeps its bytes)
    w.postMessage({ bytes, name });
  }).finally(() => w.terminate());
}

/** `bytes` as the page keeps a part file: an ASCII STL as a binary one (asciiToBinary); anything
 *  else as it is. */
export async function binaryPartFile(bytes, name, progress) {
  return bytes && isAsciiStl(bytes) ? asciiToBinary(bytes, name, progress) : bytes;
}

/**
 * A part file's triangles: an STL as it is, a STEP (.step/.stp) through the STEP module (fetched
 * the first time one is opened). A STEP also gives `step`: its own bytes (kept: the project saves
 * the STEP), the STL with its faces numbered (what the engine reads), and what was in it.
 */
export async function readPart(bytes, name = "", progress) {
  const b = bytes instanceof Uint8Array ? bytes : new Uint8Array(bytes);
  // (an ASCII STL: read in a worker, the page never held up by it)
  if (!/\.(scad|step|stp|sc|solidcraft|solvecraft)$/i.test(name) && isAsciiStl(b)) return { ...parseStl(await asciiToBinary(b, name, progress)), ascii: true };
  // (a SolidCraft design: built at its own values, the STL with its faces numbered as a STEP's;
  // `sc` keeps the design, its parameters and values, `scStl` the STL)
  if (/\.(sc|solidcraft|solvecraft|json)$/i.test(name)) {
    const { isSolidCraft, openSolidCraft } = await import("./solidcraft.js");
    if (isSolidCraft(b, name)) {
      const { stl, ...sc } = await openSolidCraft(b, name);
      return { ...parseStl(stl), ascii: false, sc, scStl: stl };
    }
  }
  // (an OpenSCAD part: run, the STL it makes; `scad` keeps its text, variables and values)
  if (/\.scad$/i.test(name)) {
    const { openScad } = await import("./scad.js");
    const { stl, ...scad } = await openScad(b, name);
    return { ...parseStl(stl), ascii: false, scad };
  }
  // (the module's import failed: marked as the module's failure, `stepModule`, not the file's)
  const { isStep, stepToStl } = await import("./step.js").catch((e) => {
    throw Object.assign(e instanceof Error ? e : new Error(String(e)), { stepModule: true });
  });
  if (!isStep(b, name)) return parseStl(b);
  const r = await stepToStl(b);
  return { ...parseStl(r.stl), ascii: false, step: { bytes: b, stl: r.stl, bodies: r.bodies, faces: r.faces, names: r.names, warnings: r.warnings } };
}

/** "binary STL, 1234 triangles" / "STEP, 2 bodies, 9 faces, 1234 triangles" */
export function partSummary(parsed) {
  const n = parsed.tris.length / 9;
  if (parsed.scad) return `OpenSCAD, ${parsed.scad.params.length} variables, ${n} triangles`;
  if (parsed.sc) {
    const k = parsed.sc.params.filter((p) => p.source === "user" || p.source === "other").length, b = parsed.sc.built?.bodies ?? 0;
    return `SolidCraft, ${k} parameter${k === 1 ? "" : "s"}, ${b} bod${b === 1 ? "y" : "ies"}, ${parsed.sc.built?.faces ?? 0} faces, ${n} triangles`;
  }
  if (parsed.step) return `STEP, ${parsed.step.bodies} bod${parsed.step.bodies === 1 ? "y" : "ies"}, ${parsed.step.faces} faces, ${n} triangles`;
  return `${parsed.ascii ? "ASCII" : "binary"} STL, ${n} triangles`;
}

/** The STL the engine reads for a part read by readPart: a STEP's or a SolidCraft design's with
 *  its faces numbered, else its triangles as a binary STL. */
export const partStl = (part, name) => (part.step ? part.step.stl : part.scStl ? part.scStl : encodeStl(part.tris, `marcam: ${name}`));
/** What a part file made from a source keeps beside its bytes (an OpenSCAD or SolidCraft part's). */
export const sourceExtra = (part) => (part?.scad ? { scad: part.scad } : part?.sc ? { sc: part.sc } : {});

/** The engine's rotation (MeshSource.rotate): degrees about X, then Y, then Z; quarter turns
 *  exact (as the engine's). Returns a function of a point; null for none. */
export function rotation(rot) {
  if (!rot || rot.every((v) => !v)) return null;
  const sc = (deg) => {
    const q = deg / 90;
    if (Number.isInteger(q)) return [[0, 1], [1, 0], [0, -1], [-1, 0]][((q % 4) + 4) % 4];
    const r = (deg * Math.PI) / 180;
    return [Math.sin(r), Math.cos(r)];
  };
  const [[sx, cx], [sy, cy], [sz, cz]] = rot.map(sc);
  return (p) => {
    let q = [p[0], cx * p[1] - sx * p[2], sx * p[1] + cx * p[2]];
    q = [cy * q[0] + sy * q[2], q[1], -sy * q[0] + cy * q[2]];
    return [cz * q[0] - sz * q[1], sz * q[0] + cz * q[1], q[2]];
  };
}

/** The part's largest flat faces (after the axis mapping): their outward normals, the
 *  biggest first, for laying the part down on one (up to `n`). */
export function flatFaces(tris, axis, n = 6) {
  const by = new Map();
  for (let i = 0; i + 8 < tris.length; i += 9) {
    const a = mapAxis([tris[i], tris[i + 1], tris[i + 2]], axis);
    const b = mapAxis([tris[i + 3], tris[i + 4], tris[i + 5]], axis);
    const c = mapAxis([tris[i + 6], tris[i + 7], tris[i + 8]], axis);
    const u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]], v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
    const nn = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
    const l = Math.hypot(...nn);
    if (l < 1e-12) continue;
    const k = nn.map((x) => Math.round((x / l) * 200) / 200);
    const key = k.join(",");
    const e = by.get(key) || { n: k, area: 0 };
    e.area += l / 2;
    by.set(key, e);
  }
  return [...by.values()].sort((p, q) => q.area - p.area).slice(0, n).map((e) => {
    const l = Math.hypot(...e.n);
    return e.n.map((x) => x / l);
  });
}

/** The rotation [x, y, 0] (degrees) that turns the outward normal `nrm` straight down (the
 *  face it belongs to on the table or the vise's floor); near quarter turns made exact. */
export function layFlat(nrm) {
  const [nx, ny, nz] = nrm;
  const a = Math.atan2(ny, nz);
  const w = Math.hypot(ny, nz);
  const b = Math.PI - Math.atan2(nx, w);
  const snap = (r) => {
    let d = (r * 180) / Math.PI;
    d = ((d % 360) + 540) % 360 - 180;
    const q = Math.round(d / 90) * 90;
    return Math.abs(d - q) < 1e-4 ? (q === -180 ? 180 : q) : Math.round(d * 1e4) / 1e4;
  };
  return [snap(a), snap(b), 0];
}

/** The engine's axis mapping (MeshSource.axis): the mesh axis that becomes X. */
export function mapAxis(p, axis) {
  if (axis === "y") return [p[1], p[2], p[0]];
  if (axis === "z") return [p[2], p[0], p[1]];
  return [p[0], p[1], p[2]];
}

/** How a part turns about its X (after `mapAxis(p, axis)`): round about an axis along X through
 *  its volume's centroid (Infinity), the same every k-th of a turn about it (k from 2 to 24, the
 *  most that holds: an impeller's blades), or not (0), as the engine's Mesh::turning_axis
 *  judges. `tris`: flat xyz, three points a triangle. */
function turnsAbout(tris, axis) {
  return turning(tris, (p) => mapAxis(p, axis)).k;
}

/** How the part turns about an axis along X once `map`ped (its turns `k` as [`turnsAbout`]), and
 *  where that axis is across X (`at`: its Y, Z, through its volume's centroid; null where it does
 *  not turn), as the engine's Mesh::turning_axis. */
function turning(tris, map) {
  const n = Math.floor(tris.length / 9);
  const none = { k: 0, at: null };
  if (!n) return none;
  const P = (i) => map([tris[3 * i], tris[3 * i + 1], tris[3 * i + 2]]);
  let v = 0, cy = 0, cz = 0;
  const lo = [Infinity, Infinity, Infinity], hi = [-Infinity, -Infinity, -Infinity];
  for (let t = 0; t < n; t++) {
    const [a, b, c] = [P(3 * t), P(3 * t + 1), P(3 * t + 2)];
    for (const q of [a, b, c]) for (let k = 0; k < 3; k++) (lo[k] = Math.min(lo[k], q[k])), (hi[k] = Math.max(hi[k], q[k]));
    const d = a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0]) + a[2] * (b[0] * c[1] - b[1] * c[0]);
    v += d;
    cy += d * (a[1] + b[1] + c[1]);
    cz += d * (a[2] + b[2] + c[2]);
  }
  const size = Math.max(hi[1] - lo[1], hi[2] - lo[2], 1e-9);
  if (Math.abs(v) < 1e-9 * size ** 3) return none;
  cy /= 4 * v;
  cz /= 4 * v;
  const BINS = 360;
  const outer = new Array(BINS).fill(NaN);
  for (let i = 0; i < 3 * n; i++) {
    const q = P(i);
    const [y, z] = [q[1] - cy, q[2] - cz];
    const r = Math.hypot(y, z);
    if (r < 1e-3 * size) continue;
    const k = Math.min(BINS - 1, Math.floor((((Math.atan2(z, y) * 180) / Math.PI) + 360) % 360));
    if (Number.isNaN(outer[k]) || outer[k] < r) outer[k] = r;
  }
  if (outer.every(Number.isNaN)) return none;
  const known = outer.slice();
  const near = (k, step) => {
    for (let o = 1; o < BINS; o++) {
      const r = known[(k + step * o) % BINS];
      if (!Number.isNaN(r)) return r;
    }
    return 0;
  };
  for (let k = 0; k < BINS; k++) if (Number.isNaN(known[k])) outer[k] = Math.max(near(k, 1), near(k, BINS - 1));
  const big = Math.max(...outer), small = Math.min(...outer), tol = 0.03 * big;
  if (big - small <= tol) return { k: Infinity, at: [cy, cz] };
  for (let k = 24; k >= 2; k--) {
    const shift = Math.round(BINS / k);
    const d = outer.map((r, i) => {
      const j = (i + shift) % BINS;
      const w = [outer[(j + BINS - 1) % BINS], outer[j], outer[(j + 1) % BINS]];
      return Math.max(Math.min(...w) - r, r - Math.max(...w), 0);
    });
    const mean = d.reduce((x, y) => x + y, 0) / BINS;
    d.sort((x, y) => x - y);
    if (mean <= 0.5 * tol && d[Math.floor(0.95 * BINS)] <= tol) return { k, at: [cy, cz] };
  }
  return none;
}

/** Where a part that does not turn about X (a flat on one side, a hole off the axis) is round
 *  about: the centre of the circle its outline across X follows, where it reaches out (a flat
 *  or a pocket in the side falls inside that circle, and is left out of it), or null where its
 *  outline is not round enough for one (at most half of it within 0.2% of the circle). (op test
 *  parts: op_sculpt, a flat on one side, was put on by its box's middle, 0.25 mm off its axis.)
 *  `map` and the bounds `lo`, `hi` as `turning`'s. */
function roundAbout(tris, map, lo, hi) {
  const BINS = 360;
  const [y0, z0] = [(lo[1] + hi[1]) / 2, (lo[2] + hi[2]) / 2];
  const far = new Array(BINS).fill(null);
  for (let i = 0; i < tris.length / 3; i++) {
    const q = map([tris[3 * i], tris[3 * i + 1], tris[3 * i + 2]]);
    const [y, z] = [q[1] - y0, q[2] - z0];
    const r = Math.hypot(y, z);
    const k = Math.min(BINS - 1, Math.floor((((Math.atan2(z, y) * 180) / Math.PI) + 360) % 360));
    if (!far[k] || far[k][2] < r) far[k] = [y, z, r];
  }
  let pts = far.filter(Boolean);
  if (pts.length < BINS / 4) return null;
  // (Kasa's fit: the circle through them in the least squares; then again on those not inside it)
  const fit = (ps) => {
    let [sx, sy, sxx, syy, sxy, sxz, syz, sz] = [0, 0, 0, 0, 0, 0, 0, 0];
    for (const [x, y] of ps) {
      const z = x * x + y * y;
      sx += x; sy += y; sxx += x * x; syy += y * y; sxy += x * y; sxz += x * z; syz += y * z; sz += z;
    }
    const n = ps.length;
    // [sxx sxy sx; sxy syy sy; sx sy n] [a b c] = [sxz syz sz]: x^2 + y^2 = a x + b y + c
    const m = [[sxx, sxy, sx, sxz], [sxy, syy, sy, syz], [sx, sy, n, sz]];
    for (let c = 0; c < 3; c++) {
      let piv = c;
      for (let r = c + 1; r < 3; r++) if (Math.abs(m[r][c]) > Math.abs(m[piv][c])) piv = r;
      [m[c], m[piv]] = [m[piv], m[c]];
      if (Math.abs(m[c][c]) < 1e-12) return null;
      for (let r = 0; r < 3; r++) {
        if (r === c) continue;
        const f = m[r][c] / m[c][c];
        for (let k = c; k < 4; k++) m[r][k] -= f * m[c][k];
      }
    }
    const [a, b, c] = [m[0][3] / m[0][0], m[1][3] / m[1][1], m[2][3] / m[2][2]];
    const cx = a / 2, cy = b / 2;
    return { cx, cy, r: Math.sqrt(Math.max(0, c + cx * cx + cy * cy)) };
  };
  let c = fit(pts);
  const all = pts;
  for (let it = 0; it < 12 && c; it++) {
    const tol = 0.002 * c.r;
    const keep = all.filter(([x, y]) => Math.hypot(x - c.cx, y - c.cy) >= c.r - tol);
    if (keep.length < 3) return null;
    const next = fit(keep);
    if (!next) return null;
    const moved = Math.hypot(next.cx - c.cx, next.cy - c.cy) + Math.abs(next.r - c.r);
    (c = next), (pts = keep);
    if (moved < 1e-9 * Math.max(1, c.r)) break;
  }
  if (!c) return null;
  const tol = 0.002 * c.r;
  const on = all.filter(([x, y]) => Math.abs(Math.hypot(x - c.cx, y - c.cy) - c.r) <= tol).length;
  const out = all.some(([x, y]) => Math.hypot(x - c.cx, y - c.cy) > c.r + tol);
  return on >= all.length / 2 && !out ? [y0 + c.cx, z0 + c.cy] : null;
}

/** The model axis to put along the bar on the 4th axis: X, unless the part clearly turns about
 *  another (the same every k-th of a turn, k 3 or more, or round, and more than about X) and not
 *  about X (not round about it, half a turn at most: a flat star turns half a turn about an axis
 *  across it too). A part made along X stays so; one made along Z, as Mar's impeller from
 *  OpenSCAD (put on across the bar, turned by hand), goes on along Z. */
export function barAxisOf(tris) {
  if (!tris?.length) return "x";
  const kx = turnsAbout(tris, "x");
  if (kx === Infinity || kx > 2) return "x";
  let best = "x", order = kx;
  for (const ax of ["z", "y"]) {
    const k = turnsAbout(tris, ax);
    if (k >= 3 && k > order) (best = ax), (order = k);
  }
  return best;
}

const ceilHalf = (x) => Math.ceil(x * 2) / 2;
const r3 = (x) => Math.round(x * 1000) / 1000;
/** A relief's image settings as the engine reads them (`ImageRelief` in crates/marcam-core/src/relief.rs:
 *  base 0, invert and wrap false, max_pixels 300 when left out), in one order: two models of one image
 *  file are the same relief when these are equal (one typed by hand with only its sizes, or its keys in
 *  another order, too). */
export const reliefSettings = (im) => (im ? JSON.stringify(Object.entries({ base: 0, invert: false, wrap: false, max_pixels: 300, ...im }).sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0))) : null);
/** File in inches on a relief from an image: the image's width, height, depth and base `k` times
 *  bigger on model `m` and every model of its file that reads the same relief (`reliefSettings`), as an
 *  STL's file written again is for every model that reads it; each keeps its own keys. */
export function scaleReliefs(models, m, k) {
  const same = reliefSettings(m.image);
  for (const x of models) {
    const im = x.image;
    if (x.kind !== "mesh" || x.file !== m.file || !im || reliefSettings(im) !== same) continue;
    x.image = { ...im, width: r3(im.width * k), height: r3(im.height * k), depth: r3(im.depth * k), ...(im.base != null ? { base: r3(im.base * k) } : {}) };
  }
}

/** The engine's axis mapping that makes `up` (x, y or z) the vise's Z. */
export const UP_AXIS = { z: "x", y: "z", x: "y" };

/** The stock shapes: a block in a vise, bars on the rotary axis. */
export const STOCK_SHAPES = {
  block: "Plate / block",
  round: "Round bar",
  square: "Square bar",
  rect: "Rectangular bar",
  hex: "Hex bar",
};

/** A bar section's corners and flats: { kind, sides | width/height, angle } -> radius at phi
 *  (from +Y towards +Z, as the engine's Section). */
export function sectionRadius(shape, d, phi) {
  const a = ((d.angle || 0) * Math.PI) / 180;
  if (shape === "rect") {
    const p = phi - a;
    const c = Math.abs(Math.cos(p)), s = Math.abs(Math.sin(p));
    return Math.min(c > 1e-12 ? d.width / 2 / c : Infinity, s > 1e-12 ? d.height / 2 / s : Infinity);
  }
  if (shape === "square" || shape === "hex") {
    const n = shape === "square" ? 4 : 6;
    const af = shape === "square" ? d.side : d.across_flats;
    const step = (2 * Math.PI) / n;
    let x = (((phi - Math.PI / 2 - a) % step) + step) % step;
    if (x > step / 2) x -= step;
    return af / 2 / Math.cos(x);
  }
  return d.radius;
}

/** The smallest bar of `shape` (turned by `angle`) round the part's section points (y, z about
 *  the axis), `margin` beyond it; sizes rounded up to 0.5 mm. */
export function fitBar(shape, pts, margin, angle) {
  const a = ((angle || 0) * Math.PI) / 180;
  if (shape === "round") {
    let r = 0;
    for (const [y, z] of pts) r = Math.max(r, Math.hypot(y, z));
    return { radius: ceilHalf(r + margin - 1e-4) };
  }
  if (shape === "rect") {
    let w = 0, h = 0;
    const c = Math.cos(a), sn = Math.sin(a);
    for (const [y, z] of pts) {
      w = Math.max(w, Math.abs(y * c + z * sn));
      h = Math.max(h, Math.abs(-y * sn + z * c));
    }
    return { width: ceilHalf(2 * (w + margin) - 1e-4), height: ceilHalf(2 * (h + margin) - 1e-4), angle: angle || 0 };
  }
  const n = shape === "square" ? 4 : 6;
  let apo = 0;
  for (let k = 0; k < n; k++) {
    const phi = Math.PI / 2 + a + (k * 2 * Math.PI) / n;
    const ny = Math.cos(phi), nz = Math.sin(phi);
    for (const [y, z] of pts) apo = Math.max(apo, y * ny + z * nz);
  }
  const af = ceilHalf(2 * (apo + margin) - 1e-4);
  return shape === "square" ? { side: af, angle: angle || 0 } : { across_flats: af, angle: angle || 0 };
}

/** A bar in a vise along `along` (x, y, or z: standing up; as the engine's
 *  Stock::lying_along): the block round it (X and Y from 0, its top at Z0) and where its axis
 *  is across it (along X: [Y, Z]; along Y: [X, Z]; standing: [X, Y]). */
export function lyingBar(st, along) {
  const b = lyingBarX(st);
  const w = b.box.max[1], h = -b.box.min[2];
  if (along === "y") return { axis: b.axis, box: { min: [0, 0, -h], max: [w, st.length, 0] }, along };
  if (along === "z") return { axis: [b.axis[0], h + b.axis[1]], box: { min: [0, 0, -st.length], max: [w, h, 0] }, along };
  return b;
}

/** A bar lying in a vise along X (as the engine's Stock::lying): its outline's extents and
 *  where its axis is (Y, Z) with its low Y side at 0 and its top at Z0. */
function lyingBarX(st) {
  const sp = stockSpecOf(st);
  let y0 = Infinity, y1 = -Infinity, z0 = Infinity, z1 = -Infinity;
  for (let k = 0; k < 1440; k++) {
    const phi = (k * 2 * Math.PI) / 1440;
    const r = sp.shape === "round" ? st.radius : sectionRadius(sp.shape, sp.dims, phi);
    const y = r * Math.cos(phi), z = r * Math.sin(phi);
    y0 = Math.min(y0, y);
    y1 = Math.max(y1, y);
    z0 = Math.min(z0, z);
    z1 = Math.max(z1, z);
  }
  return { axis: [-y0, -z1], box: { min: [0, 0, z0 - z1], max: [st.length, y1 - y0, 0] } };
}

/** The depth a vise's jaws grip (mm up from the stock's bottom): the setup's own, else 3 mm or
 *  a third of a block's height (the smaller), 40% of a bar's (as the engine's default). */
export function jawGrip(s) {
  const st = s?.stock;
  if (!st) return 0;
  if (s.holding?.jaws != null) return s.holding.jaws;
  if (st.shape === "box") return Math.min(3, (st.max[2] - st.min[2]) / 3);
  const b = lyingBar(st, s.holding?.along).box;
  const h = b.max[2] - b.min[2];
  // (standing up: as a block's)
  return s.holding?.along === "z" ? Math.min(3, h / 3) : 0.4 * h;
}

/** The project's stock for a given stock spec (no part to place: a block's sizes, a bar's). */
export function stockOfSpec(kind, spec) {
  if (spec.dims) {
    if (kind === "vise" || spec.shape === "block") return { shape: "box", min: [0, 0, -spec.dims.z], max: [spec.dims.x, spec.dims.y, 0] };
    return barStock(spec.shape, spec.dims, spec.length);
  }
  // (the older explicit sizes)
  return kind === "vise" ? { shape: "box", min: [0, 0, -spec.bz], max: [spec.bx, spec.by, 0] } : { shape: "cylinder", radius: spec.dia / 2, length: spec.len };
}

/** The project's stock for a bar of `shape` with `dims` and `length`. */
function barStock(shape, dims, length) {
  if (shape === "square") return { shape: "square", side: dims.side, length, angle: dims.angle || 0 };
  if (shape === "rect") return { shape: "rect", width: dims.width, height: dims.height, length, angle: dims.angle || 0 };
  if (shape === "hex") return { shape: "hex", across_flats: dims.across_flats, length, angle: dims.angle || 0 };
  return { shape: "cylinder", radius: dims.radius, length };
}

/** A bar's radius at its corners (a block: its height above the bottom). */
export function stockRadius(st) {
  if (!st) return 0;
  if (st.shape === "box") return st.max[2] - st.min[2];
  if (st.shape === "square") return (st.side / 2) * Math.SQRT2;
  if (st.shape === "rect") return Math.hypot(st.width / 2, st.height / 2);
  if (st.shape === "hex") return st.across_flats / Math.sqrt(3);
  // (a file's: its box's corner about X)
  if (st.shape === "file") return st.min && st.max ? Math.hypot(Math.max(Math.abs(st.min[1]), Math.abs(st.max[1])), Math.max(Math.abs(st.min[2]), Math.abs(st.max[2]))) : 0;
  return st.radius ?? 0;
}

/** The stock in a few words ("hex bar 22 mm across flats x 40 mm", "block 60 x 40 x 10 mm"). */
export function describeStock(st, chuck) {
  if (!st) return "stock from the previous setup";
  const f = (v) => +(+v).toFixed(3);
  const turned = st.angle ? ` turned ${f(st.angle)}°` : "";
  const len = st.length != null ? ` x ${f(st.length)} mm${chuck ? ` (${f(chuck)} in the chuck)` : ""}` : "";
  switch (st.shape) {
    case "box": return `block ${f(st.max[0] - st.min[0])} x ${f(st.max[1] - st.min[1])} x ${f(st.max[2] - st.min[2])} mm`;
    case "square": return `square bar ${f(st.side)} mm${turned}${len}`;
    case "rect": return `bar ${f(st.width)} x ${f(st.height)} mm${turned}${len}`;
    case "hex": return `hex bar ${f(st.across_flats)} mm across flats${turned}${len}`;
    case "file": {
      const size = st.min && st.max && st.max.some((v, k) => v !== st.min[k]) ? `, ${[0, 1, 2].map((k) => f(st.max[k] - st.min[k])).join(" x ")} mm` : "";
      return `stock from ${st.file || "a file"}${size}`;
    }
    case "from_previous": {
      const turn = { x180: ", turned over front to back", y180: ", turned over left to right", z180: ", turned end for end" }[st.turn] ?? "";
      const moved = st.offset?.some((v) => v) ? `, moved ${st.offset.map(f).join(", ")} mm` : "";
      return `stock from the previous setup${turn}${moved}`;
    }
    default: return st.radius ? `bar Ø${f(2 * st.radius)}${len}` : "stock from the previous setup";
  }
}

/** The stock's shape name (as the dialog's picker) and sizes, from the project's stock. */
export function stockSpecOf(stock) {
  if (!stock) return null;
  switch (stock.shape) {
    case "box":
      return { shape: "block", dims: { x: r3(stock.max[0] - stock.min[0]), y: r3(stock.max[1] - stock.min[1]), z: r3(stock.max[2] - stock.min[2]) } };
    case "square":
      return { shape: "square", dims: { side: stock.side, angle: stock.angle || 0 }, length: stock.length };
    case "rect":
      return { shape: "rect", dims: { width: stock.width, height: stock.height, angle: stock.angle || 0 }, length: stock.length };
    case "hex":
      return { shape: "hex", dims: { across_flats: stock.across_flats, angle: stock.angle || 0 }, length: stock.length };
    default:
      return { shape: "round", dims: { radius: stock.radius }, length: stock.length };
  }
}

/**
 * Where a part goes and the stock round it, for a setup `kind` (or the older `holding`).
 * - Bar ("rotary", "indexed"): `axis` (x, y or z) is the mesh axis turned onto X; the part is
 *   centred on it with its front (largest X) at X0 plus `origin`.
 * - Vise: `up` is the mesh axis that points up; the part's top `origin` (default 0.5 mm) below
 *   the block's top (Z0).
 * - `stock`: { shape: block | round | square | rect | hex, mode: "fit" | "given", ... }.
 *   Fit: a bar of the shape (turned by `angle`) `margin` (default 0.5 mm) round the part, its
 *   length the part's + `chuck` (default 12 mm) + 3 mm; a block `margins` { xl, xh, yl, yh }
 *   (default `margin`, 2 mm) beside the part and `bottom` (default 2 mm) below it. Given: the sizes in
 *   `dims` ({ radius } | { side } | { width, height } | { across_flats }, with `angle`;
 *   a block { x, y, z } with the part `at` [x, y] from its corner, else centred) and `length`.
 * - `explicit` (older): { dia, len } for a bar, { bx, by, bz } for a block.
 * - `scale`: the model's own (X, Y, Z after the axis mapping, Mar #30), as the engine scales it.
 * Returns { axis, translate, stock, size } (size: the part's X, Y, Z extent after placing).
 */
export function placePart(tris, opts = {}) {
  const kind = opts.kind ?? (opts.holding === "vise" ? "vise" : "rotary");
  const vise = kind === "vise";
  const ax = vise ? UP_AXIS[opts.up ?? opts.axis ?? "z"] : opts.axis ?? "x";
  // (the part's orientation: after the axis mapping, as the engine turns it)
  const rot = rotation(opts.rotate);
  // (Mar #30: the part scaled, as the engine scales it: after the axis mapping, before the turn)
  const sc = Array.isArray(opts.scale) && opts.scale.some((v) => v !== 1) ? opts.scale : null;
  const scaled = sc ? (p) => ((q) => [q[0] * sc[0], q[1] * sc[1], q[2] * sc[2]])(mapAxis(p, ax)) : (p) => mapAxis(p, ax);
  const map = rot ? (p) => rot(scaled(p)) : scaled;
  const lo = [Infinity, Infinity, Infinity], hi = [-Infinity, -Infinity, -Infinity];
  for (let i = 0; i < tris.length; i += 3) {
    const q = map([tris[i], tris[i + 1], tris[i + 2]]);
    for (let k = 0; k < 3; k++) {
      lo[k] = Math.min(lo[k], q[k]);
      hi[k] = Math.max(hi[k], q[k]);
    }
  }
  const size = [0, 1, 2].map((k) => hi[k] - lo[k]);
  // (the older explicit sizes, as a given stock)
  let spec = opts.stock;
  if (!spec && opts.explicit) {
    const ex = opts.explicit;
    spec = vise ? { shape: "block", mode: "given", dims: { x: ex.bx, y: ex.by, z: ex.bz } } : { shape: "round", mode: "given", dims: { radius: ex.dia / 2 }, length: ex.len };
  }
  if (vise && spec?.shape && spec.shape !== "block" && (opts.along === "y" || opts.along === "z")) {
    // (Mar) a bar along Y, or standing up: the part centred in its section; along Y between
    // its ends (the margin each side), standing its top `origin` below the bar's top
    const y = opts.along === "y";
    // the section's two directions (its Y, its Z) and the length's, in the setup's axes
    const [su, sv, sl] = y ? [0, 2, 1] : [0, 1, 2];
    const cu = (lo[su] + hi[su]) / 2, cv = (lo[sv] + hi[sv]) / 2;
    const mx = spec.margins?.xl ?? 2;
    const top = opts.origin ?? 0.5;
    let dims, length;
    if (spec.mode === "given") {
      dims = spec.dims;
      length = spec.length;
    } else {
      const pts = [];
      const step = Math.max(1, Math.floor(tris.length / 3 / 200000));
      for (let i = 0; i < tris.length; i += 3 * step) {
        const q = map([tris[i], tris[i + 1], tris[i + 2]]);
        pts.push([q[su] - cu, q[sv] - cv]);
      }
      dims = fitBar(spec.shape, pts, spec.margin ?? opts.margin ?? 0.5, spec.dims?.angle ?? 0);
      length = Math.ceil(size[sl] + (y ? 2 * mx : top + (spec.margins?.bottom ?? 2)));
    }
    const stock = barStock(spec.shape, dims, length);
    const { axis } = lyingBar(stock, opts.along);
    const translate = y
      ? [axis[0] - cu, Math.max(0, (length - size[1]) / 2) - lo[1], axis[1] - cv]
      : [axis[0] - cu, axis[1] - cv, -top - hi[2]];
    return { axis: ax, translate, stock, size };
  }
  if (vise && spec?.shape && spec.shape !== "block") {
    // a bar lying along X: the part centred in its section, its front at the bar's end plus
    // the X margin
    const cy = (lo[1] + hi[1]) / 2, cz = (lo[2] + hi[2]) / 2;
    const mx = spec.margins?.xl ?? 2;
    let dims, length;
    if (spec.mode === "given") {
      dims = spec.dims;
      length = spec.length;
    } else {
      const pts = [];
      const step = Math.max(1, Math.floor(tris.length / 3 / 200000));
      for (let i = 0; i < tris.length; i += 3 * step) {
        const q = map([tris[i], tris[i + 1], tris[i + 2]]);
        pts.push([q[1] - cy, q[2] - cz]);
      }
      dims = fitBar(spec.shape, pts, spec.margin ?? opts.margin ?? 0.5, spec.dims?.angle ?? 0);
      length = Math.ceil(size[0] + 2 * mx);
    }
    const stock = barStock(spec.shape, dims, length);
    const { axis } = lyingBar(stock);
    const translate = [Math.max(0, (length - size[0]) / 2) - lo[0], axis[0] - cy, axis[1] - cz];
    return { axis: ax, translate, stock, size };
  }
  if (vise) {
    const top = opts.origin ?? 0.5;
    if (spec?.mode === "given") {
      const d = spec.dims;
      const at = spec.at && spec.at.every((v) => Number.isFinite(v)) ? spec.at : [(d.x - size[0]) / 2, (d.y - size[1]) / 2];
      const translate = [at[0] - lo[0], at[1] - lo[1], -top - hi[2]];
      return { axis: ax, translate, stock: { shape: "box", min: [0, 0, -d.z], max: [d.x, d.y, 0] }, size };
    }
    const side = opts.margin ?? 2;
    const mg = { xl: side, xh: side, yl: side, yh: side, bottom: 2 };
    for (const [k, v] of Object.entries(spec?.margins || {})) if (Number.isFinite(v)) mg[k] = v;
    const translate = [mg.xl - lo[0], mg.yl - lo[1], -top - hi[2]];
    const stock = { shape: "box", min: [0, 0, r3(-(size[2] + top + mg.bottom))], max: [r3(size[0] + mg.xl + mg.xh), r3(size[1] + mg.yl + mg.yh), 0] };
    return { axis: ax, translate, stock, size };
  }
  // (Mar's impeller: put on by its box's middle, its hub 0.57 mm off the axis) on the axis where it
  // turns about, round or the same every k-th of a turn; else where its outline is round about
  // (a flat on one side); else by its box's middle
  const turns = turning(tris, map).at ?? roundAbout(tris, map, lo, hi);
  const [cy, cz] = turns ?? [(lo[1] + hi[1]) / 2, (lo[2] + hi[2]) / 2];
  const shift = opts.origin ?? 0;
  const translate = [-hi[0] + shift, -cy, -cz];
  const shape = spec?.shape && spec.shape !== "block" ? spec.shape : "round";
  const chuck = spec?.chuck ?? 12;
  let dims, length;
  if (spec?.mode === "given") {
    dims = spec.dims;
    length = spec.length;
  } else {
    // the part's section about the axis (every vertex, thinned on a large mesh)
    const pts = [];
    const step = Math.max(1, Math.floor(tris.length / 3 / 200000));
    for (let i = 0; i < tris.length; i += 3 * step) {
      const q = map([tris[i], tris[i + 1], tris[i + 2]]);
      pts.push([q[1] - cy, q[2] - cz]);
    }
    dims = fitBar(shape, pts, spec?.margin ?? opts.margin ?? 0.5, spec?.dims?.angle ?? spec?.angle ?? 0);
    // the older default (the part + 15 mm) unless a chuck length is given
    length = spec?.chuck != null ? Math.ceil(size[0] + chuck + 3 + Math.max(0, shift)) : Math.ceil(size[0] + 15 + Math.max(0, shift));
  }
  return { axis: ax, rotate: opts.rotate, translate, stock: barStock(shape, dims, length), size, chuck: spec?.chuck };
}

/** Setup `s`'s work zero back to its own (its register and its G-code options kept). */
export function dropZero(s) {
  if (!s.post) return;
  delete s.post.zero;
  delete s.post.origin;
  if (!Object.keys(s.post).length) delete s.post;
}

/** A new vise setup's work zero (Mar): the stock's top face, its lower left corner; as the engine's
 *  WorkZero::vise_default. (The 4th axis's stays at the bar's front, on the rotation axis.) */
export const VISE_ZERO = { on: "stock", at: ["min", "min", "max"] };

/** The setup's kind: its own, else from its stock (a block: vise; a bar: rotary). */
export function kindOf(setup) {
  return setup?.kind ?? (setup?.stock?.shape === "box" ? "vise" : "rotary");
}

/**
 * Whether an operation type (from opTypes) fits a setup kind, as the engine's
 * ops::fits_setup: rotary takes what turns the part (and engrave/V-carve, wrapped), indexed the
 * 3-axis types (at fixed A angles), vise everything that needs no rotary axis. A bar without a
 * kind takes everything (older projects mix rotary and indexed operations).
 */
export function fitsKind(type, kind, explicit = true) {
  if (!explicit && kind === "rotary") return true;
  if (kind === "rotary") return !type.machine_needs.includes("xyz");
  if (kind === "indexed") return type.machine_needs.includes("xyz");
  if (kind === "vise") return !type.machine_needs.includes("rotary_a");
  return true;
}

/** Whether operation `op` (of `type`) fits a setup kind: as [`fitsKind`], and (Mar's impeller,
 *  as the engine's ops::indexed_on_rotary) 3D roughing at several A angles in turn on the 4th
 *  axis. */
export function fitsOp(op, type, kind) {
  if (kind === "rotary" && op.type === "rough3d" && (op.index_count > 0 || op.indexes?.length)) return true;
  return fitsKind(type, kind);
}

/**
 * A project or job document with its retired operation forms read as the engine reads them
 * (`job::migrate_operation`, `project_file::migrate_operations`; the engine does the same for TOML,
 * bundles and everything it plans): a Rotary finish is a Rotary parallel, the same G-code, every
 * field kept; its pattern "along" is "line", "around" is "spiral" (the others as they were). In place.
 */
export function migrateOperations(doc) {
  for (const key of ["setups", "programs"]) {
    for (const x of Array.isArray(doc?.[key]) ? doc[key] : []) {
      for (const op of Array.isArray(x?.operations) ? x.operations : []) {
        if (op?.type === "rotary_finish") {
          op.type = "rotary_parallel";
          if (op.pattern === "along") op.pattern = "line";
          else if (op.pattern === "around") op.pattern = "spiral";
        }
      }
    }
  }
  return doc;
}

/** The operations a new setup of each kind starts with: [type, tool, A, output]. */
export const STARTERS = {
  rotary: [["rotary_rough", 1, null, "rough"], ["rotary_parallel", 2, null, "finish"]],
  indexed: [["rough3d", 1, 0, "rough"], ["rough3d", 1, 180, "rough"], ["raster3d", 2, 0, "finish"], ["raster3d", 2, 180, "finish"]],
  vise: [["rough3d", 1, null, "rough"], ["raster3d", 2, null, "finish"]],
};

// ------------------------------------------------------------------ files

function b64(bytes) {
  let s = "";
  for (let i = 0; i < bytes.length; i += 0x8000) s += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  return btoa(s);
}
function unb64(s) {
  const bin = atob(s);
  const out = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
  return out;
}

/** The saved file: the project and the mesh it names, embedded. */
export function projectFile(project, mesh, meshName, view) {
  const file = { format: FILE_FORMAT, version: 1, project };
  if (mesh) file.meshes = { [meshName]: b64(mesh) };
  // how it was shown (view only: which toolpaths were hidden)
  if (view?.hidden?.length) file.view = { hidden: view.hidden };
  return file;
}

/** Read a saved file, a 0.2 project or a 0.1 job: { project, mesh, meshName }. */
export function readProjectFile(text) {
  let obj;
  try {
    obj = JSON.parse(text);
  } catch (e) {
    throw new Error(`not a marcam project: the file is not JSON (${e.message})`);
  }
  if (obj && (obj.format === FILE_FORMAT || LEGACY_FILE_FORMATS.includes(obj.format))) {
    const [name, data] = Object.entries(obj.meshes || {})[0] || [];
    return { project: obj.project, mesh: data ? unb64(data) : null, meshName: name || "", view: obj.view || null };
  }
  if (obj && (obj.schema_version || obj.setups || obj.programs)) return { project: obj, mesh: null, meshName: "" };
  throw new Error("not a marcam project: no project, setups or programs in the file");
}

/** The mesh file a project names (its part's mesh model, or a 0.1 job's part.mesh). */
export function meshFileOf(project) {
  const m = project?.models?.find((x) => x.kind === "mesh" && (project.setups || []).some((s) => (s.part || []).includes(x.id)));
  return m?.file ?? project?.part?.mesh?.file ?? null;
}

/** The part files the project names, besides the main one (`file` of a mesh model, or a setup's stock from a file). */
const namedFiles = (project) => new Set([...(project?.models || []).filter((m) => m.kind === "mesh" && m.file).map((m) => m.file), ...(project?.setups || []).filter((s) => s.stock?.shape === "file" && s.stock.file).map((s) => s.stock.file)]);

/** The part files as the page holds them, each name with its own bytes: [{ name, bytes, scad, sc }]. `st`: the main part
 *  file (`mesh`, an STL, under `meshFile`, made from `meshSource` when it came from a STEP or a design) and the setups'
 *  own (`extraMeshes`: name -> { bytes, scad, sc, source }, their STLs; `source`, a STEP's own bytes: a STEP main part
 *  kept beside the new one, see mainPartFollows, or a STEP opened as a setup's own). For the engine (`saved` false):
 *  every file, as STLs. For a saved project (`saved`): the files the project names, the main one always, each as it
 *  came (a STEP's own bytes, read as a STEP again when opened), the setups' others as their STLs. */
export function partFiles(project, st, { saved = false } = {}) {
  const out = [];
  const main = st.mesh ? st.meshFile || meshFileOf(project) || (saved && st.meshName?.split(" ")[0]) || "part.stl" : null;
  if (main) {
    const src = st.meshSource?.name === main ? st.meshSource : null;
    out.push({ name: main, bytes: saved && src ? src.bytes : st.mesh, scad: src?.scad, sc: src?.sc });
  }
  const used = saved ? namedFiles(project) : null;
  for (const [name, e] of st.extraMeshes || []) {
    if (name === main || !e?.bytes || (used && !used.has(name))) continue;
    out.push({ name, bytes: saved && e.source ? e.source : e.bytes, scad: e.scad, sc: e.sc });
  }
  return out;
}

/** The page's part files once `project` is written, when its main part file (meshFileOf) is no longer the one the page
 *  holds as its main part (`st.meshFile`), as a setup given another's part, no model or deleted leaves it: that file's
 *  bytes made the main part, the old main part's kept beside them under its own name (named again by a later edit, as a
 *  model cut and pasted back in the JSON, it is there; a saved project leaves out the files it does not name). Null
 *  when nothing changes. `st`: { mesh, meshFile, meshName, meshSource, extraMeshes }. */
export function mainPartFollows(project, st) {
  const want = meshFileOf(project);
  if (!st.mesh || !want || want === st.meshFile) return null;
  const e = st.extraMeshes?.get(want);
  const keepOld = !!st.meshFile;
  // (no bytes of its own: the main file renamed, its bytes under the new name, unless the old name is still used)
  if (!e) return st.meshFile && namedFiles(project).has(st.meshFile) ? null : { mesh: st.mesh, meshFile: want, meshName: st.meshName, meshSource: st.meshSource?.name === st.meshFile ? { ...st.meshSource, name: want } : st.meshSource, extraMeshes: st.extraMeshes };
  const extraMeshes = new Map(st.extraMeshes);
  extraMeshes.delete(want);
  if (keepOld) {
    const src = st.meshSource?.name === st.meshFile ? st.meshSource : null;
    extraMeshes.set(st.meshFile, { bytes: st.mesh, name: st.meshName, ...(src?.scad ? { scad: src.scad } : src?.sc ? { sc: src.sc } : src ? { source: src.bytes } : {}) });
  }
  const meshSource = e.scad ? { name: want, bytes: e.bytes, scad: e.scad } : e.sc ? { name: want, bytes: e.bytes, sc: e.sc } : e.source ? { name: want, bytes: e.source } : null;
  return { mesh: e.bytes, meshFile: want, meshName: e.name ?? want, meshSource, extraMeshes };
}

/** Whether part file `file` is a setup's own (`st.extraMeshes`), not the page's main part (`st.meshFile`): the main
 *  part's bytes win, as in partFiles. */
export const isExtra = (st, file) => !!file && file !== st.meshFile && !!st.extraMeshes?.has(file);
/** The bytes of part file `file` (an STL): a setup's own, else the page's main part. */
export const partBytesOf = (st, file) => (isExtra(st, file) && st.extraMeshes.get(file).bytes) || st.mesh;

/** A setup's own part file (`e`, an extraMeshes entry) once its STL is `bytes`, scaled: without the STEP it was read
 *  from (`source`, which partFiles would save in place of the scaled part). */
export function scaledExtra(e, bytes) {
  const { source, ...rest } = e;
  return { ...rest, bytes };
}

/** The page's main part's source (`src`, state.meshSource) once its STL is `bytes`, scaled: a design's (OpenSCAD,
 *  SolidCraft) with the scaled STL, as partFiles saves it; none for a STEP (its own bytes, which would be saved in place
 *  of the scaled part, are the part at its old size). */
export const scaledSource = (src, bytes) => (src?.scad || src?.sc ? { ...src, bytes } : null);

/** The setups' own part files once `file` is the page's main part: without an entry of that name (an older copy kept
 *  by mainPartFollows); the same Map when it has none. */
export function withMainPart(extraMeshes, file) {
  if (!file || !extraMeshes?.has(file)) return extraMeshes;
  const out = new Map(extraMeshes);
  out.delete(file);
  return out;
}

/** A free name for a setup's new part file, `stem.ext` or `stem_2.ext`, ...: none of the part files `project` names (but
 *  `replaced`'s own, the model it is for) nor a file the page holds (`extraMeshes`, but `replaced`'s file). */
export function freePartName(stem, ext, project, extraMeshes, replaced = null) {
  const taken = new Set([
    ...(project?.models || []).filter((m) => m.kind === "mesh" && m.file && m.id !== replaced?.id).map((m) => m.file),
    ...(project?.setups || []).filter((s) => s.stock?.shape === "file" && s.stock.file).map((s) => s.stock.file),
    ...[...(extraMeshes?.keys() || [])].filter((n) => n !== replaced?.file),
  ]);
  let name = `${stem}.${ext}`;
  for (let k = 2; taken.has(name); k++) name = `${stem}_${k}.${ext}`;
  return name;
}

/** The part file a part attached by the legacy Attach mesh input (`#mesh`, `fileName`) is put in when the page has no
 *  main part (`st.mesh`): the first part file a setup of `project` uses that the page holds no bytes for (an opened
 *  project's part file it did not have), never a setup's own (`st.extraMeshes`: its bytes are that setup's part) nor a
 *  file only a model no setup uses names; else a name no part file has (freePartName; `.step` for a STEP, saved as it
 *  came, as replacementName). */
export function attachedPartName(project, st, fileName) {
  const used = (project?.setups || []).flatMap((s) => (project.models || []).filter((m) => m.kind === "mesh" && m.file && s.part?.includes(m.id)).map((m) => m.file));
  const missing = [meshFileOf(project), ...used].find((f) => f && used.includes(f) && !st.extraMeshes?.has(f));
  return missing ?? freePartName(slug(fileName), /\.(step|stp)$/i.test(fileName) ? "step" : "stl", project, st.extraMeshes);
}

/** The file name for the part that replaces model `replaced` (null: a setup's profile) of `project`, from `stem`: free
 *  (freePartName); a STEP's `.step` only when it becomes the page's main part (`st`), which is saved as it came, else
 *  `.stl`: beside the main part its STL is kept and saved (putPart). */
export function replacementName(stem, step, project, st, replaced = null) {
  const besides = (project?.models || []).some((x) => x.kind === "mesh" && x.id !== replaced?.id && x.file === st.meshFile) || (project?.setups || []).some((x) => x.stock?.shape === "file" && x.stock.file === st.meshFile);
  const toMain = !st.mesh || !st.meshFile || !besides;
  return freePartName(stem, step && toMain ? "step" : "stl", project, st.extraMeshes, replaced);
}

/** A setup as a message names it: its name and its id ("Setup 2 (setup2)"), its id alone when it has no other name. */
export const setupLabel = (s) => (s.name && s.name !== s.id ? `${s.name} (${s.id})` : s.id);

/** The setups of `project` whose part (a mesh model's file) or stock is the file `file`. */
export const setupsUsing = (project, file) =>
  (project?.setups || []).filter((s) => (s.stock?.shape === "file" && s.stock.file === file) || (project.models || []).some((m) => m.kind === "mesh" && m.file === file && s.part?.includes(m.id)));

/** (Mar, 2026-12-29) The red line for a setup's STEP file `file` the STEP reader could not read (`reason`, what it
 *  said): "Setup 2 (setup2): dome.step can't be read as a STEP file: ...", the setups that use it named. */
export function stepReadError(setups, file, reason) {
  const who = (setups || []).map(setupLabel).join(", ");
  return `${who ? `${who}: ` : ""}${file} can't be read as a STEP file: ${reason}`;
}

const slug = (s) => (String(s).toLowerCase().replace(/\.[a-z0-9]+$/, "").replace(/[^a-z0-9]+/g, "_").replace(/^_+|_+$/g, "") || "part");

// ------------------------------------------------------------------ the workflow

export function setupProject(ctx) {
  const { $, engine, state, readJob, writeJob, setMesh, showError, setStatus, generate, refreshAll, clearResults, resetProject, machineArg, currentMachine } = ctx;
  const p = { name: "untitled", dirty: false, fileName: null, pending: null, toolpaths: false };
  /** (Mar #29) File > Include toolpaths: this project's choice (off for a new one; an opened
   *  file's as it was saved), shown by the box. */
  const showToolpathsBox = () => {
    if ($("saveToolpaths")) $("saveToolpaths").checked = p.toolpaths;
  };
  state.project = p;
  const dialog = setupDialog({ $, state, parseStl, readPart, partSummary, placePart, kindOf, KINDS, stockSpecOf, lyingBar, flatFaces, layFlat, UP_AXIS, rotation, barAxisOf });

  function show() {
    $("projectName").textContent = p.name;
    $("projectDirty").classList.toggle("hidden", !p.dirty);
    $("projectDirty").title = p.dirty ? "unsaved changes" : "";
    document.title = `${p.dirty ? "* " : ""}${p.name} - marcam`;
  }
  /** Something in the project changed: unsaved, and (unless `stale: false`, a colour or a
   *  name) any results are out of date. Nothing is planned here (see auto-regenerate). */
  function changed({ stale = true, typing = false, written = false } = {}) {
    if (!h.restoring) mainPartFollow();
    record({ typing, written });
    p.dirty = true;
    show();
    if (stale) ctx.markStale();
    // (the walkthrough: the part's line said 34 x 34 x 62.5 after the block was typed to 30
    // x 30 x 62) the part's placement said again as it is
    try {
      const doc = readJob();
      const s0 = doc.setups?.find((s) => s.id === state.tree?.setup) ?? doc.setups?.[0];
      if (state.mesh && s0 && doc.models) {
        const place = placeInfo(doc, s0);
        $("meshInfo").textContent = `${partLabel(doc, s0)}${place ? `: ${place}` : ""}`;
      }
    } catch {}
  }
  function clean(name) {
    if (name) p.name = name;
    p.dirty = false;
    show();
  }
  /** Ask before throwing away unsaved changes; true to go on. */
  function mayDiscard(what) {
    return !p.dirty || window.confirm(`"${p.name}" has unsaved changes. ${what} anyway and lose them?`);
  }
  const engineMachine = () => (typeof machineArg() === "string" && machineArg() !== "custom" ? machineArg() : null);

  // ------------------------------------------------------------ undo and redo
  // Every edit of the project (its text, and the part's mesh with it) is kept: Edit > Undo
  // (Ctrl+Z) goes back one, Redo (Ctrl+Shift+Z, Ctrl+Y) forward again. A snapshot is taken
  // as each change lands (typing in the JSON within a second is one step); what the view
  // shows (the eyes, the camera, a selection) is not an edit. Opening or starting a project
  // forgets the history.
  const TYPING_MS = 1000;
  const esc = (t) => String(t ?? "").replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
  const h = { undo: [], redo: [], cur: null, loading: true, restoring: false, typingAt: 0, label: null };
  const snap = () => ({ text: $("job").value, mesh: state.mesh, meshName: state.meshName, meshSource: state.meshSource, meshFile: state.meshFile, extras: new Map(state.extraMeshes) });
  state.history = h;
  /** A project opened, made or reset: no history, this is where it starts. */
  function resetHistory() {
    Object.assign(h, { undo: [], redo: [], cur: snap(), loading: true, typingAt: 0, label: null });
    // (where it starts: what undoing everything comes back to)
    h.base = h.cur;
    renderHistory();
  }
  /** The mesh set while a project is being opened is part of where the history starts. */
  function meshSet() {
    if (h.loading && !h.restoring && h.cur) Object.assign(h.cur, { mesh: state.mesh, meshName: state.meshName, meshSource: state.meshSource, meshFile: state.meshFile, extras: new Map(state.extraMeshes) });
  }
  /** The project just written names another main part file than the page's part (a setup given another's part, no
   *  model, or deleted): that file's bytes made the page's part, each file keeping its own (see mainPartFollows). */
  function mainPartFollow() {
    let doc;
    try {
      doc = readJob();
    } catch {
      return;
    }
    const next = mainPartFollows(doc, state);
    if (!next) return;
    // (the snapshot before the edit keeps the part as it was, for Undo)
    checkpoint();
    state.extraMeshes = next.extraMeshes;
    setMesh(next.mesh, next.meshName, next.meshSource, next.meshFile);
  }
  /** An edit is about to change the mesh (before the text): the snapshot keeps the old one. */
  function checkpoint() {
    h.loading = false;
  }
  function record({ typing = false, written = false } = {}) {
    if (h.restoring) return;
    if (!h.cur) h.cur = snap();
    h.loading = false;
    const now = snap();
    if (now.text === h.cur.text && now.mesh === h.cur.mesh) {
      // (nothing changed: the name was for nothing)
      h.label = null;
      return;
    }
    if (!written) ctx.keepError("");
    const t = performance.now();
    const merge = typing && h.typingAt && t - h.typingAt < TYPING_MS && h.undo.length && !h.redo.length;
    if (!merge) h.undo.push({ ...h.cur, label: h.label || (typing ? "Edited the JSON." : "") });
    h.label = null;
    h.typingAt = typing ? t : 0;
    h.redo = [];
    h.cur = now;
    renderHistory();
  }
  /** Name the change just made (or about to be): `job` is the project text from before it. */
  function keepUndo(label, job) {
    h.loading = false;
    const top = h.undo[h.undo.length - 1];
    if (job === h.cur?.text) h.label = label;
    else if (top && top.text === job) top.label = label;
    else {
      h.undo.push({ ...h.cur, text: job, label });
      h.redo = [];
    }
    $("undoBar").innerHTML = `${esc(label)} <button type="button" id="undoSetup">Undo</button>`;
    $("undoBar").classList.remove("hidden");
    renderHistory();
  }
  /** Name the edit about to be written (Edit > Undo says it). */
  function nameEdit(label) {
    h.label = label;
    // (the banner names the last edit, the one its Undo takes back: it said "Setup 2 added"
    // after the piece had been turned)
    if (label && !$("undoBar").classList.contains("hidden")) $("undoBar").innerHTML = `${esc(label)} <button type="button" id="undoSetup">Undo</button>`;
  }
  function dropUndo() {
    $("undoBar").classList.add("hidden");
  }
  function renderHistory() {
    const u = h.undo[h.undo.length - 1];
    const r = h.redo[h.redo.length - 1];
    const set = (id, on, what) => {
      const b = $(id);
      if (!b) return;
      b.disabled = !on;
      b.title = on ? what : "Nothing to " + id.slice(4).toLowerCase();
    };
    set("menuUndo", !!u, `Undo${u?.label ? `: ${u.label}` : " the last edit"} (Ctrl+Z)`);
    set("menuRedo", !!r, `Redo${r?.label ? `: ${r.label}` : " the edit undone"} (Ctrl+Shift+Z)`);
  }
  /** The project as it was in `e` (text and mesh), without recording it as an edit. */
  async function restore(e) {
    ctx.keepError("");
    h.restoring = true;
    try {
      $("job").value = e.text;
      state.extraMeshes = new Map(e.extras || []);
      setMesh(e.mesh, e.meshName, e.meshSource, e.meshFile);
      changed();
    } finally {
      h.restoring = false;
    }
    h.cur = snap();
    h.typingAt = 0;
    renderHistory();
    await refreshAll();
  }
  async function step(from, to, verb) {
    // (an edit not seen yet, such as typing: kept first)
    if (h.cur && $("job").value !== h.cur.text) record();
    const e = from.pop();
    if (!e) return false;
    to.push({ ...h.cur, label: e.label });
    dropUndo();
    await restore(e);
    const auto = $("autoGen")?.checked;
    // (on a slow machine the plan it set off may be under way by now: its status stays, or the page
    // said it was ready while it planned)
    if (!state.planning) setStatus(`${verb}${e.label ? `: ${e.label}` : "."}${auto ? "" : " Generate to see it again."}`, "ready");
    return true;
  }
  /** Back one edit (false: nothing to undo). */
  const undo = () => step(h.undo, h.redo, "Undone");
  /** Forward one undone edit. */
  const redo = () => step(h.redo, h.undo, "Redone");

  // ------------------------------------------------------------ new, open, save
  async function newProject() {
    if (!mayDiscard("Start a new project")) return false;
    // (Mar: no modal) a new, empty project at once: its name and setups made in the tree
    const cfg = await dialog.open("new", { name: "untitled", machine: currentMachine()?.id, kind: p.pending?.kind ?? "rotary" }, { auto: true });
    if (cfg?.error) showError(`New project: ${cfg.error}`);
    if (!cfg || cfg.error) return false;
    const reset = resetProject("No setups yet.", ["add"]);
    const epoch = state.epoch;
    await reset;
    // (another project begun meanwhile: that one stays)
    if (epoch !== state.epoch) return false;
    setStatus("New project", "ready");
    if (cfg.machine) ctx.selectMachine(cfg.machine);
    const doc = { schema_version: "0.2", name: cfg.name || "untitled", models: [], tools: [], setups: [] };
    writeJob(doc, { load: true });
    p.fileName = null;
    p.toolpaths = false;
    showToolpathsBox();
    p.pending = cfg;
    clean(doc.name);
    await refreshAll();
    if (cfg.file) await importParsed(cfg);
    return true;
  }

  /** A bundle (.marcam): its project.toml, the part file it names, its view (view.json). */
  async function openBundle(bytes, fileName) {
    const { result } = await engine("bundleRead", bytes);
    const un = fromBase64;
    const wanted = meshFileOf(result.project);
    // (a stock's file is not the part)
    const stocks = new Set((result.project.setups || []).filter((s) => s.stock?.shape === "file").map((s) => s.stock.file));
    const part = result.files.find((f) => f.name === wanted) ?? result.files.find((f) => /\.(stl|3mf|step|stp|png|pgm)$/i.test(f.name) && !stocks.has(f.name));
    const viewFile = result.files.find((f) => f.name === "view.json");
    // (Mar #29) its operations' toolpaths, saved with it: taken only from this very engine
    const pathsFile = result.files.find((f) => f.name === "toolpaths.json");
    let toolpaths = null;
    if (pathsFile) {
      try {
        const t = JSON.parse(new TextDecoder().decode(un(pathsFile.bytes)));
        if (t?.engine && t.engine === (await window.__marcam.engineId?.()) && Array.isArray(t.ops)) toolpaths = t.ops;
      } catch {}
    }
    let view = null;
    try {
      view = viewFile ? JSON.parse(new TextDecoder().decode(un(viewFile.bytes))) : null;
    } catch {}
    // the setups' own part files, besides the project's
    const others = new Set((result.project.models || []).filter((m) => m.kind === "mesh" && m.file && m.file !== part?.name).map((m) => m.file));
    // (and the setups' stocks from files)
    for (const s of result.project.setups || []) if (s.stock?.shape === "file" && s.stock.file) others.add(s.stock.file);
    // (an ASCII STL among them: read as a binary one, in a worker; how long so far said)
    const ascii = [part, ...result.files.filter((f) => others.has(f.name))].filter(Boolean);
    const conv = new Map();
    for (const f of ascii) {
      const b = un(f.bytes);
      if (!isAsciiStl(b)) continue;
      const t0 = performance.now();
      const tell = () => {
        const s = Math.round((performance.now() - t0) / 1000);
        setStatus(`Reading ${f.name}...${s >= 2 ? ` ${s >= 60 ? `${Math.floor(s / 60)} min ` : ""}${s % 60} s` : ""}`, "busy");
      };
      tell();
      const tick = setInterval(tell, 1000);
      try {
        conv.set(f.name, await asciiToBinary(b, f.name));
      } finally {
        clearInterval(tick);
      }
    }
    const fileBytes = (f) => conv.get(f.name) ?? un(f.bytes);
    // (an OpenSCAD part: its .scad and values beside its STL)
    const { fromSidecar, relisted } = await import("./scad.js");
    const beside = result.files.filter((f) => /\.scad(\.json)?$/i.test(f.name)).map((f) => ({ name: f.name, bytes: un(f.bytes) }));
    // (a CRLF .scad saved with the list the WebAssembly OpenSCAD gave it before scadSource: listed again)
    const scadOf = (name) => relisted(fromSidecar(name, beside));
    // (a SolidCraft part: its design and what was asked of it beside its STL)
    const sc = await import("./solidcraft.js");
    const all = result.files.map((f) => ({ name: f.name, bytes: un(f.bytes) }));
    const scOf = (name) => sc.fromSidecar(name, all);
    const extras = [];
    // (a setup's own STEP not read: said in red once the project is open, as opening it clears the error line)
    const stepErrors = [];
    const { isStep } = await import("./step.js");
    for (const f of result.files.filter((f) => others.has(f.name))) {
      const scad = await scadOf(f.name), d = scad ? null : scOf(f.name);
      const bytes = fileBytes(f);
      // (a STEP, as a STEP main part kept beside the new one is saved: its STL, its own bytes kept to save again; read as
      // a STEP by what it holds, not its name: one saved as its STL under its .step name is that STL)
      if (isStep(bytes)) {
        try {
          setStatus(`Reading ${f.name} (STEP)...`, "busy");
          const step = (await readPart(bytes, f.name)).step;
          extras.push([f.name, { bytes: step.stl, name: f.name, source: bytes }]);
          continue;
        } catch (e) {
          // (not read: given the engine as it is, as before; said when a setup uses it and the file is at fault, not the
          // STEP module, `stepModule`)
          const who = setupsUsing(result.project, f.name);
          if (who.length && !e.stepModule) stepErrors.push(stepReadError(who, f.name, e.message));
        }
      }
      extras.push([f.name, { bytes, name: f.name, ...(scad ? { scad } : d ? { sc: d } : {}) }]);
    }
    await openParsed({ project: result.project, mesh: part ? fileBytes(part) : null, meshName: part?.name || "", view, extras, scad: part && (await scadOf(part.name)), sc: part && scOf(part.name), toolpaths, stepErrors }, fileName);
  }

  async function openText(text, fileName) {
    // TOML (a project as marcam writes it) or JSON (a .marcam.json, a project or a job)
    const t = text.replace(/^\uFEFF/, "").trimStart();
    if (!t.startsWith("{")) {
      const project = await window.__marcam.parseProjectText(text);
      return openParsed({ project, mesh: null, meshName: "", view: null }, fileName);
    }
    return openParsed(readProjectFile(text), fileName);
  }

  async function openParsed({ project, mesh, meshName, view, extras, scad, sc, toolpaths, stepErrors = [] }, fileName) {
    migrateOperations(project);
    const name = project.name || slug(fileName || "project");
    const reset = resetProject("");
    const epoch = state.epoch;
    await reset;
    if (epoch !== state.epoch) return;
    // (what the project before said meanwhile, a simulation of it cancelled: this one is still opening)
    if (state.opening) setStatus(`Opening ${fileName || name}...`, "busy");
    // (Mar #29) saved with its toolpaths: those the planner is given before its first plan (the
    // operations nothing changed for show done at once), and the operations paused then paused
    // again; the box as the file was saved
    p.toolpaths = view?.toolpaths === true;
    showToolpathsBox();
    if (p.toolpaths && Array.isArray(view?.paused)) window.__marcam.setPaused?.(view.paused);
    if (toolpaths?.length) window.__marcam.seedToolpaths?.(toolpaths);
    if (extras?.length) state.extraMeshes = new Map(extras);
    // (a part file that is a SolidCraft design itself, as the command line writes them: built at
    // the values the project keeps, and kept as the page keeps an imported design, its STL with
    // the design beside it)
    const designs = (project.models || []).filter((m) => m.kind === "mesh" && /\.(sc|solidcraft|solvecraft)$/i.test(m.file || ""));
    if (designs.length) {
      const scm = await import("./solidcraft.js");
      const taken = new Set([...(project.models || []).map((m) => m.file), ...state.extraMeshes.keys()]);
      for (const m of designs) {
        const own = mesh && m.file === meshName;
        const bytes = own ? mesh : state.extraMeshes.get(m.file)?.bytes;
        if (!bytes) continue;
        try {
          setStatus(`Reading ${m.file} (SolidCraft)...`, "busy");
          const { stl, ...d } = await scm.openSolidCraft(bytes, m.file, m.solidcraft || null);
          if (epoch !== state.epoch) return;
          const file = scm.stlNameFor(m.file, taken);
          taken.add(file);
          const was = m.file;
          for (const s of project.setups || []) if (s.stock?.shape === "file" && s.stock.file === was) s.stock.file = file;
          m.file = file;
          m.solidcraft = scm.projectEntry(file, d);
          if (own) {
            mesh = stl;
            meshName = file;
            sc = d;
          } else {
            const e = state.extraMeshes.get(was) || {};
            state.extraMeshes = new Map(state.extraMeshes).set(file, { ...e, bytes: stl, name: was, sc: d });
          }
        } catch (e) {
          showError(`${m.file}: ${e.message}`);
        }
      }
    }
    writeJob(project, { load: true });
    const wanted = meshFileOf(project);
    // a STEP part: converted again (the same faces, the same ids)
    let part = null;
    if (mesh) {
      try {
        const { isStep } = await import("./step.js");
        // (by what it holds, as the engine reads a part: a STEP kept as its STL beside another main part and saved under
        // its .step name is that STL)
        if (isStep(mesh)) {
          setStatus(`Reading ${meshName} (STEP)...`, "busy");
          part = await readPart(mesh, meshName);
        }
      } catch (e) {
        showError(`${meshName}: ${e.message}`);
      }
    }
    if (epoch !== state.epoch) return;
    // (a setup's own STEP the reader could not read, openBundle: said now the reset is done, after what the open
    // itself said; `withStep`, an error the open stops at, then the same)
    const withStep = (msg) => [msg, ...stepErrors].filter(Boolean).join("; ");
    if (stepErrors.length) showError(withStep($("error").textContent));
    if (part?.step) setMesh(part.step.stl, `${meshName} (in the project; ${partSummary(part)})`, { name: meshName, bytes: mesh });
    else setMesh(mesh, mesh ? `${meshName} (in the project)` : "", scad ? { name: meshName, bytes: mesh, scad } : sc ? { name: meshName, bytes: mesh, sc } : null);
    p.fileName = fileName || null;
    p.pending = null;
    clean(name);
    const sm = project.machine ?? project.setups?.[0]?.machine;
    if (sm) ctx.selectMachine(sm);
    // (a project the engine cannot read, a tool entry it does not know, opened as if it were fine:
    // the tree said why, the page "Opened", Generate offered) what is wrong said, as the CLI says
    // it, and nothing offered to plan
    let bad = null;
    try {
      await engine("checkProject", project);
    } catch (e) {
      bad = e.message;
    }
    if (epoch !== state.epoch) return;
    if (bad) {
      clearResults("");
      await refreshAll();
      setStatus("Open failed", "error");
      showError(withStep(`${fileName || name}: ${bad}`));
      return;
    }
    if (wanted && !mesh) {
      clearResults("");
      await refreshAll();
      setStatus("Opened", "ready");
      showError(withStep(`This project uses the mesh "${wanted}", which is not in the file: import it (Import STL) to plan.`));
      return;
    }
    // what was hidden: the file's view, else this browser's memory of the project
    let hidden = view?.hidden;
    if (!hidden) {
      try {
        hidden = JSON.parse(localStorage.getItem(window.__marcam.hiddenStoreKey()) || "null");
      } catch {
        hidden = null;
      }
    }
    window.__marcam.setHidden(hidden || [], { persist: !!view });
    // opened, not planned: Generate when ready (it can take a while)
    clearResults(`Opened ${name}. Generate to plan its toolpaths.`, ["generate"]);
    await refreshAll();
    // (Mar, 2026-12-15: the tree steady) its setup's Detected: line in before it says Opened: it
    // came in 50 ms after, and moved the setups below 21 px under a click
    await window.__marcam.tree?.detecting?.();
    if (epoch !== state.epoch) return;
    // (its plan begun meanwhile, the tree slow to fill: the page said "Opened", ready, while it
    // planned, and Generate stayed disabled under it)
    if (!state.planning) setStatus(`Opened ${name}`, "ready");
  }

  async function openFile(file) {
    if (!mayDiscard("Open another project")) return;
    showError("");
    setStatus(`Opening ${file.name}...`, "busy");
    // (the project before's plan says nothing meanwhile: see planStatus)
    const opening = (state.opening = { over: state.projectNo });
    try {
      const bytes = new Uint8Array(await file.arrayBuffer());
      // a bundle: a zip (project.toml and its part files)
      if (bytes[0] === 0x50 && bytes[1] === 0x4b) await openBundle(bytes, file.name);
      else await openText(new TextDecoder().decode(bytes), file.name);
    } catch (e) {
      showError(`${file.name}: ${e.message}`);
      setStatus("Open failed", "error");
    } finally {
      if (state.opening === opening) state.opening = null;
    }
  }

  async function save(asNew) {
    showError("");
    let project;
    try {
      project = readJob();
    } catch (e) {
      return showError(e.message);
    }
    let name = p.name;
    if (asNew || !p.fileName) {
      const asked = window.prompt("Save the project as:", p.fileName && /\.marcam$/i.test(p.fileName) ? p.fileName : `${slug(p.name)}.marcam`);
      if (!asked) return;
      // one file: the project (TOML) and its part, zipped (.marcam)
      p.fileName = /\.marcam$/i.test(asked) ? asked : `${asked.replace(/(\.marcam)?\.(json|toml)$/i, "")}.marcam`;
      name = p.fileName.replace(/\.marcam$/i, "");
      if (project.schema_version === "0.2") project.name = name;
      writeJob(project, { load: true });
    }
    const src = state.meshSource && state.meshSource.name === (state.meshFile ?? meshFileOf(project)) ? state.meshSource : null;
    // (a SolidCraft part: its entry names the design beside it and the values asked of it; older
    // versions read the STL and leave the key alone)
    const { projectEntry } = await import("./solidcraft.js");
    for (const m of project.models || []) {
      const d = m.kind === "mesh" && (src?.name === m.file ? src.sc : state.extraMeshes.get(m.file)?.sc);
      if (d) m.solidcraft = projectEntry(m.file, d);
    }
    const files = [];
    const { sidecar } = await import("./scad.js");
    const scSide = (await import("./solidcraft.js")).sidecar;
    // (the part file, and the setups' own part files and their stocks' files: each under its own name)
    for (const f of partFiles(project, state, { saved: true })) {
      files.push({ name: f.name, bytes: f.bytes });
      if (f.scad) files.push(...sidecar(f.name, f.scad));
      if (f.sc) files.push(...scSide(f.name, f.sc));
    }
    // which toolpaths are hidden (the view): beside the project; (Mar #29) and whether it is saved
    // with its toolpaths, and then each operation's as planned last (toolpaths.json, with the
    // engine that planned them) and the operations paused
    const viewOf = {
      ...(state.hidden?.size ? { hidden: [...state.hidden] } : {}),
      ...(p.toolpaths ? { toolpaths: true, paused: window.__marcam.pausedKeys?.() || [] } : {}),
    };
    if (Object.keys(viewOf).length) files.push({ name: "view.json", bytes: new TextEncoder().encode(JSON.stringify(viewOf)) });
    if (p.toolpaths) {
      const engineId = await window.__marcam.engineId?.();
      if (engineId) files.push({ name: "toolpaths.json", bytes: new TextEncoder().encode(`{"engine":${JSON.stringify(engineId)},"ops":${window.__marcam.keptToolpaths()}}`) });
    }
    let zip;
    try {
      zip = (await engine("bundleWrite", project, files)).result.bytes;
    } catch (e) {
      return showError(`Save: ${e.message}`);
    }
    const blob = new Blob([Uint8Array.from(atob(zip), (c) => c.charCodeAt(0))], { type: "application/zip" });
    const a = document.createElement("a");
    a.href = URL.createObjectURL(blob);
    a.download = p.fileName;
    document.body.appendChild(a);
    a.click();
    a.remove();
    setTimeout(() => URL.revokeObjectURL(a.href), 60000);
    clean(name);
    setStatus(`Saved ${p.fileName}`, "ready");
  }

  // ------------------------------------------------------------ setups
  /** The tools starter operations use: T1 flat and T2 ball, added when missing. */
  function ensureTools(doc, stock) {
    const reach = stockRadius(stock);
    const flute = Math.max(12, Math.ceil(reach + 1));
    doc.tools = doc.tools || [];
    // the starter tools (marcam's own, by their description) follow the stock's depth, so the
    // holder clears it; tools the user defined are left alone (the holder check reports them)
    for (const t of doc.tools) {
      const m = /^3\.175 mm (flat|ball) end mill, \d+ mm flute$/.exec(t.description ?? "");
      if (m && t.kind === m[1] && t.flute_length !== flute) {
        t.flute_length = flute;
        t.description = `3.175 mm ${m[1]} end mill, ${flute} mm flute`;
      }
    }
    if (!doc.tools.some((t) => t.number === 1))
      doc.tools.push({ number: 1, description: `3.175 mm flat end mill, ${flute} mm flute`, kind: "flat", diameter: 3.175, flute_length: flute });
    if (!doc.tools.some((t) => t.number === 2))
      doc.tools.push({ number: 2, description: `3.175 mm ball end mill, ${flute} mm flute`, kind: "ball", diameter: 3.175, flute_length: flute });
  }

  const nextOpId = (doc) => {
    const used = new Set(doc.setups.flatMap((s) => s.operations.map((o) => o.id)));
    for (let k = 1; ; k++) if (!used.has(`op${k}`)) return `op${k}`;
  };

  /** Starter operations are added only when asked for (Mar: a new project starts with none;
   *  the person adds them): `settings.starters`, or "marcam.starters" = "1" in the browser's
   *  storage (the tests that import parts and plan them ask for them that way). */
  const settings = {
    starters: (() => { try { return localStorage.getItem("marcam.starters") === "1"; } catch { return false; } })(),
  };

  /** A setup's starter operations (roughing, then finishing), every field from the engine. */
  async function addStarters(doc, s, mesh = state.mesh) {
    const outs = {};
    const added = [];
    // (a setup with no model, or none of the kind a type works from: not that type)
    const types = state.tree?.types?.length ? state.tree.types : (await engine("opTypes")).result;
    const has = (k) => s.part.some((id) => doc.models.find((x) => x.id === id)?.kind === k);
    const fits = (type) => {
      const g = types.find((t) => t.kind === type)?.geometry || [];
      const need = g.filter((k) => k === "mesh" || k === "profile");
      return !need.length || need.some(has);
    };
    for (const [type, tool, a] of STARTERS[kindOf(s)].map((x) => x.slice(0, 3)).filter(([type]) => fits(type))) {
      const what = STARTERS[kindOf(s)].find((x) => x[0] === type)[3];
      // (a rotary setup's finish: the engine says which, by the tool: a flat one Rotary parallel's
      // Spiral, any other its Line)
      const ask = type === "rotary_parallel" && kindOf(s) === "rotary" ? "starter_finish" : type;
      const { result } = await engine("opDefaults", doc, { type: ask, setup: s.id, tool, machine: engineMachine() }, mesh);
      const op = { id: nextOpId(doc), ...result };
      if (a !== null) {
        op.index_a = a;
        op.name = `${type === "rough3d" ? "Rough" : "Finish"} at A${a}`;
      }
      s.operations.push(op);
      added.push(`${op.id} (${op.type}${a !== null ? ` at A${a}` : ""})`);
      if (!outs[what]) {
        outs[what] = { name: programName(doc, [op], (o) => types.find((x) => x.kind === o.type)?.title || o.type), title: `${doc.name}: ${what}`, operations: [] };
        s.outputs.push(outs[what]);
      }
      outs[what].operations.push(op.id);
    }
    return added;
  }

  /** The mesh model a setup uses, its own: one shared with another setup is copied first. */
  function ownModel(doc, s) {
    const id = s.part.find((m) => doc.models.find((x) => x.id === m)?.kind === "mesh");
    if (!id) return null;
    const shared = doc.setups.some((o) => o !== s && o.part.includes(id));
    if (!shared) return doc.models.find((x) => x.id === id);
    const copy = { ...doc.models.find((x) => x.id === id), id: `${s.id}_part` };
    doc.models = doc.models.filter((x) => x.id !== copy.id).concat(copy);
    s.part = s.part.map((m) => (m === id ? copy.id : m));
    return copy;
  }

  /** Setup `s`'s stock from a file left where it is (its `min` and `max`) once its part is another one: the file is
   *  placed by the part (as in its file, or on it), so its offset takes up what the part's place moved it by. `mesh`:
   *  the part files as the engine is given them. */
  async function stockStays(doc, s, mesh) {
    const st = s.stock;
    if (!st.min || !st.max || st.max.every((v, k) => v === st.min[k])) return;
    try {
      const { result } = await engine("carriedMesh", { ...doc, setups: [{ ...s, operations: [], outputs: [] }] }, { setup: s.id, bounds_only: true }, mesh);
      const by = st.min.map((v, k) => r3(v - result.bounds[0][k]));
      if (by.every((v) => !v)) return;
      const offset = by.map((v, k) => r3(v + (st.offset?.[k] ?? 0)));
      if (offset.some((v) => v)) st.offset = offset;
      else delete st.offset;
    } catch (e) {
      console.warn(`the stock's place from ${st.file}: ${e.message}`);
    }
  }

  /**
   * Apply a setup configuration from the dialog to setup `s`: kind, machine, holding, the
   * part placed again and the stock sized (when there is a mesh), the operations that do not
   * fit the kind removed and the rest given the engine's defaults for it again, starters added
   * when none are left. Returns { removed, added, recomputed }.
   *
   * (Mar, 2026-12-21: "Only untouched defaults re-derive") A kept operation keeps every value it has
   * but the ones still at the engine's old default (for the old part and setup), which take the new
   * default; a part scaled (`opts.scale`) scales its typed positions and lengths too (opkeep.js).
   * `opts`: oldDoc (the project before; default the editor's), newPart (another part: the picks' faces are not asked for), mesh (the part now; default the page's), scale.
   */
  async function applySetup(doc, s, cfg, tris, opts = {}) {
    const kind = cfg.kind;
    const was = kindOf(s);
    const oldDoc = opts.oldDoc ?? (() => {
      try {
        const d = JSON.parse($("job").value);
        if (d?.schema_version === "0.2" && d.setups?.some((x) => x.id === s.id)) return d;
      } catch {}
      return structuredClone(doc);
    })();
    const oldSetup = oldDoc.setups?.find((x) => x.id === s.id);
    const oldMachine = oldSetup?.machine || machineArg();
    const oldModel = oldDoc.models?.find((x) => oldSetup?.part?.includes(x.id) && x.kind === "mesh");
    // (the page's part is still the old one while the new one is only given to the engine, see `mesh`)
    const oldMesh = state.mesh;
    s.kind = kind;
    // the material first: the operations' defaults below are for it
    if ("material" in cfg) {
      if (cfg.material) s.material = cfg.material;
      else delete s.material;
    }
    if (cfg.machine) s.machine = cfg.machine;
    if (cfg.setupName) s.name = cfg.setupName;
    // (a block made a bar, or back, or a new setup's first type: its work zero was the other's, on
    // it or off the axis; a vise's is the default corner)
    if ((was === "vise") !== (kind === "vise")) {
      dropZero(s);
      if (kind === "vise") s.post = { ...s.post, zero: structuredClone(VISE_ZERO) };
    }
    const held = s.holding;
    // (a new vise: the Z1's, its jaws clamping left to right, the fixed one on the left; one that
    // was a vise keeps how its jaws stand: a setup saved before orientations has none written and
    // keeps them at the Y faces)
    const orientation = held?.kind === "vise" ? held.orientation : "x_left";
    s.holding = { kind: kind === "vise" ? "vise" : "rotary_chuck", tailstock: kind !== "vise" && !!cfg.tailstock, ...(kind === "vise" && orientation ? { orientation } : {}) };
    // (Mar: fixture defaults) a new setup, or one made another type: its fixture's default preset
    // (kept in this browser), when there is one
    if (!held || (held.kind === "vise") !== (kind === "vise")) applyDefault(kind === "vise" ? "vise" : s.holding.tailstock ? "chuck_tailstock" : "chuck", s.holding);
    const model = ownModel(doc, s);
    let warn = "";
    if (cfg.keep && s.stock && s.stock.shape !== "from_previous" && model && tris) {
      // (Mar: "importing a model shouldn't change the stock") the stock and how it is held
      // stay as they are; the part goes in it, placed as Center/Top flush would place it
      // (a stock from a file: by its box, a block's in the vise, a bar's from its front end on the 4th axis)
      const file = s.stock.shape === "file" ? s.stock : null;
      const [bl, bh] = [file?.min ?? [0, 0, 0], file?.max ?? [0, 0, 0]];
      const st = !file ? s.stock : kind === "vise" ? { shape: "box", min: bl, max: bh } : { shape: "cylinder", radius: stockRadius(file), length: bh[0] - bl[0] };
      const at0 = { kind, axis: cfg.axis, up: cfg.axis, along: held?.along, stock: { ...stockSpecOf(st), mode: "given" }, rotate: cfg.rotate, scale: model.scale };
      let place = placePart(tris, at0);
      // (a block only just taller than the part: its top flush rather than through the bottom)
      if (st.shape === "box" && place.size[2] + 0.5 > st.max[2] - st.min[2]) place = placePart(tris, { ...at0, origin: Math.max(0, st.max[2] - st.min[2] - place.size[2]) });
      model.axis = place.axis;
      if (cfg.rotate?.some((v) => v)) model.rotate = cfg.rotate.map((v) => Math.round(v * 1e4) / 1e4);
      else delete model.rotate;
      // (a block where it is: the placement was against one at the origin)
      const at = st.shape === "box" ? [st.min[0], st.min[1], st.max[2]] : [file ? bh[0] : 0, 0, 0];
      model.translate = place.translate.map((v, k) => r3(v + at[k]));
      if (file) await stockStays(doc, s, opts.mesh ?? state.mesh);
      // (the engine turns a stock's file as its part's is: a part drawn along another axis turns the stock too)
      const way = (m) => JSON.stringify([m?.axis ?? "x", (m?.rotate ?? [0, 0, 0]).map((v) => ((v % 360) + 360) % 360)]);
      if (file && way(oldModel) !== way(model)) warn = `the stock from ${file.name || file.file} is turned with its part, and this part is drawn another way than the one before: check the stock`;
      if (held && (held.kind === "vise") === (kind === "vise")) s.holding = { ...held, tailstock: s.holding.tailstock };
      const sz = place.size;
      const big = file ? file.min && file.max && !file.max.every((v, k) => v === file.min[k]) && sz.some((v, k) => v > bh[k] - bl[k] + 1e-6) : st.shape === "box"
        ? sz[0] > st.max[0] - st.min[0] + 1e-6 || sz[1] > st.max[1] - st.min[1] + 1e-6 || sz[2] > st.max[2] - st.min[2] + 1e-6
        : (st.length != null && sz[0] > st.length + 1e-6) || Math.max(sz[1], sz[2]) / 2 > stockRadius(st) + 1e-6;
      if (big) warn = `${warn ? `${warn}; ` : ""}the part (${sz.map((v) => +v.toFixed(2)).join(" x ")} mm) is bigger than the stock (${describeStock(s.stock)}): Fit to part in its Stock makes the stock fit it`;
    } else if (cfg.carry) {
      // what the setup before left: the engine turns the part and the stock together
      s.stock = { shape: "from_previous" };
      // (another setup than the one just before: named; the one just before is the default)
      const at = doc.setups.indexOf(s);
      if (cfg.carry.from && at > 0 && cfg.carry.from !== doc.setups[at - 1].id) s.stock.from = cfg.carry.from;
      if (cfg.carry.turn && cfg.carry.turn !== "none") s.stock.turn = cfg.carry.turn;
      if (cfg.carry.offset?.some((v) => v)) s.stock.offset = cfg.carry.offset.map(r3);
      // (Mar) turned any way: the cut result goes on as a mesh
      if (cfg.carry.rotate?.some((v) => v)) s.stock.rotate = cfg.carry.rotate.map((v) => Math.round(v * 1e4) / 1e4);
      // the starter tools, for the stock it started from (the first setup back with its own)
      let k = doc.setups.indexOf(s) - 1;
      while (k > 0 && doc.setups[k].stock?.shape === "from_previous") k--;
      if (k >= 0) ensureTools(doc, doc.setups[k].stock);
    } else if (model && tris) {
      const place = placePart(tris, { kind, axis: cfg.axis, up: cfg.axis, margin: cfg.margin, explicit: cfg.stock ? undefined : cfg.explicit, stock: cfg.stock, origin: cfg.origin, rotate: cfg.rotate, scale: model.scale });
      model.axis = place.axis;
      // the part's orientation (Mar): none, unless turned
      if (cfg.rotate?.some((v) => v)) model.rotate = cfg.rotate.map((v) => Math.round(v * 1e4) / 1e4);
      else delete model.rotate;
      model.translate = place.translate.map(r3);
      s.stock = place.stock;
      ensureTools(doc, place.stock);
    } else if (cfg.explicit) {
      s.stock = stockOfSpec(kind, cfg.explicit);
    }
    // the length of a bar held in the chuck; the depth the vise's jaws grip
    if (kind !== "vise" && cfg.stock?.chuck > 0) s.holding.chuck = r3(cfg.stock.chuck);
    if (kind === "vise" && cfg.jaws != null) s.holding.jaws = r3(cfg.jaws);
    // operations: keep what fits, with its defaults for the new part and kind
    const types = state.tree?.types?.length ? state.tree.types : (await engine("opTypes")).result;
    const removed = [], recomputed = [];
    const keep = [];
    const hasProfile = s.part.some((id) => doc.models.find((x) => x.id === id)?.kind === "profile");
    for (const op of s.operations) {
      const ty = types.find((t) => t.kind === op.type);
      if (!ty || !fitsOp(op, ty, kind)) {
        removed.push(`${op.id} (${op.type})`);
        continue;
      }
      // turning works from a revolved profile only
      if (!hasProfile && ty.geometry.length === 1 && ty.geometry[0] === "profile") {
        removed.push(`${op.id} (${op.type}: needs a revolved profile, and the part is a mesh)`);
        continue;
      }
      keep.push(op);
    }
    s.operations = keep;
    // (the output files name only what is left: the defaults below read the project, and an
    // output naming a removed operation made every later one fail, Mar's knob replaced)
    const left = new Set(keep.map((o) => o.id));
    for (const o of s.outputs) o.operations = o.operations.filter((id) => left.has(id));
    const next = [...s.operations];
    const mesh = opts.mesh ?? state.mesh;
    const newMachine = cfg.machine || machineArg();
    // (the old part's frame and the new one's, for a scaled part's typed positions)
    const t0 = oldModel?.translate || [0, 0, 0], t1 = model?.translate || [0, 0, 0];
    // (the part another file, scaled or put somewhere else: the old pick's face ids do not read the same on it, so the old
    // and the new defaults are both asked without them, and compare like for like)
    const placed = (m) => JSON.stringify([m?.translate, m?.rotate, m?.axis, m?.scale]);
    const noGeometry = !!opts.newPart || (opts.scale && opts.scale !== 1) || placed(oldModel) !== placed(model);
    const kindChanged = (was === "vise") !== (kind === "vise");
    // (the same type, tool, picks and pattern ask the same: once; a copy each, the operations change theirs)
    const memo = new Map();
    const ask = (which, d, machine, m, o, geometry) => {
      const key = JSON.stringify([which, o.type, o.tool, geometry, o.type === "rotary_parallel" && o.pattern === "line"]);
      if (!memo.has(key)) memo.set(key, engine("opDefaults", d, { type: o.type, setup: s.id, tool: o.tool, geometry, machine, ...(o.type === "rotary_parallel" && o.pattern === "line" ? { pattern: "line" } : {}) }, m).then((r) => r.result));
      return memo.get(key).then((r) => structuredClone(r));
    };
    // (with the pick's faces, as the editor asks; a pick that does not read on the part: without. A new part (an
    // import, another file or setup's part): the old pick's faces mean nothing on it, so without, for both)
    const both = async (which, d, machine, m, o) => {
      const g = noGeometry ? [] : o.geometry || [];
      if (!g.length) return ask(which, d, machine, m, o, []);
      try {
        return await ask(which, d, machine, m, o, g);
      } catch {
        return ask(which, d, machine, m, o, []);
      }
    };
    for (const [i, op] of [...s.operations.entries()]) {
      try {
        // (the old defaults for the operation as it was: its own tool and picks in the old project)
        const oldOp = oldSetup?.operations?.find((x) => x.id === op.id) ?? op;
        const [oldDef, result] = await Promise.all([
          oldSetup ? both("old", oldDoc, oldMachine, oldMesh, oldOp).catch(() => null) : null,
          both("new", doc, newMachine, mesh, op),
        ]);
        const a = kind === "vise" ? 0 : op.index_a;
        // (Mar, 2026-12-21, "only untouched defaults re-derive": what the person typed, dragged or
        // picked stays; what is still the old default follows the new size, see opkeep.js)
        const { op: kept, taken } = mergeDefaults(op, oldDef, result);
        let scaled = new Set();
        if (opts.scale && opts.scale !== 1) scaled = scaleTyped(kept, taken, opts.scale, t0, t1, kind !== "vise");
        // (a block's coordinates typed in a vise mean nothing on a bar, nor a bar's on a block)
        if (kindChanged && !opts.scale && oldDef) {
          const bad = typedBlockCoords(kept, taken);
          if (bad.length) kept.error = BLOCK_ERROR;
        }
        next[i] = { ...kept, id: op.id, enabled: op.enabled, ...(op.name ? { name: op.name } : {}), ...(op.color ? { color: op.color } : {}), ...(a !== undefined && result.index_a !== undefined ? { index_a: a } : {}) };
        // (follow.js moves typed coordinates with the part: not these, already where it is now)
        handled.set(next[i], new Set([...taken, ...scaled, ...(opts.newPart ? SCALED_FIELDS : [])]));
        recomputed.push(op.id);
      } catch (e) {
        removed.push(`${op.id} (${op.type}: ${e.message})`);
        next[i] = null;
      }
    }
    s.operations = next.filter(Boolean);
    const ids = new Set(s.operations.map((o) => o.id));
    for (const o of s.outputs) o.operations = o.operations.filter((id) => ids.has(id));
    s.outputs = s.outputs.filter((o) => o.operations.length);
    const added = s.operations.length || !settings.starters ? [] : await addStarters(doc, s, mesh);
    return { removed, added, recomputed, ...(warn ? { warn } : {}) };
  }

  /** The parsed STL of the dialog's file, in mm, or (no file) the project's mesh. */
  function trisOf(cfg) {
    if (cfg.tris) return cfg.units === "inch" && !cfg.step ? cfg.tris.map((v) => v * 25.4) : cfg.tris;
    return state.mesh ? parseStl(state.mesh).tris : null;
  }

  /** A new part from the dialog (its file already parsed): into a project without a setup,
   *  one is made; otherwise the dialog's setup is converted round it. */
  async function importParsed(cfg) {
    setStatus(`Importing ${cfg.file.name}...`, "busy");
    let tris = trisOf(cfg);
    let doc;
    try {
      doc = readJob();
    } catch {
      doc = { schema_version: "0.2", name: "untitled", models: [], tools: [], setups: [] };
    }
    // (the engine is asked below, and the project written from what it answers: changed meanwhile, nothing is written)
    const sig0 = projectSig(), gen0 = state.tree?.gen;
    if (doc.schema_version !== "0.2") doc = (await engine("checkProject", doc)).result.project;
    // (Mar: "importing a model shouldn't change the stock") a project with a setup keeps it,
    // its stock as it is; only one without a setup is made round the part
    const fresh = !doc.setups?.length;
    const noOps = !doc.setups?.some((s) => s.operations.length);
    if (state.mesh && meshFileOf(doc) && !noOps && !window.confirm(`Replace the part with ${cfg.file.name}? (OK: replace it; Cancel: add ${cfg.file.name} to the part)`)) {
      // (the part as read: an STL's, or a relief from an image as the engine makes it)
      const main = doc.models.find((x) => x.kind === "mesh" && x.file === (state.meshFile ?? meshFileOf(doc)));
      const old = main ? await modelTris(doc, main) : parseStl(state.mesh).tris;
      const both = new Float32Array(old.length + tris.length);
      both.set(old);
      both.set(tris, old.length);
      tris = both;
    }
    // a STEP on its own: the engine reads the STL with its faces numbered, the project keeps the
    // STEP itself (merged with another part, its triangles alone)
    const step = cfg.step && tris === cfg.tris ? cfg.step : null;
    const scad = cfg.scad && tris === cfg.tris ? cfg.scad : null;
    const sc = cfg.sc && tris === cfg.tris ? cfg.sc : null;
    let meshFile = `${slug(cfg.file.name)}.${step ? "step" : "stl"}`;
    // (a stock's file of the same name is another file: the part's bytes took its place, and the part was its own stock)
    for (let k = 2; doc.setups?.some((s) => s.stock?.shape === "file" && s.stock.file === meshFile); k++) meshFile = `${slug(cfg.file.name)}_${k}.${step ? "step" : "stl"}`;
    const bytes = step ? step.stl : sc && cfg.scStl ? cfg.scStl : encodeStl(tris, `marcam: ${cfg.file.name}`);
    const what = step || scad || sc ? partSummary({ tris, step, scad, sc }) : `${cfg.ascii ? "ASCII" : "binary"} STL${cfg.units === "inch" ? ", inch" : ""}, ${tris.length / 9} triangles`;
    // (the new part is given to the engine, and put in place once the project is written: changed meanwhile, the part
    // stays as it is)
    // (under its own name, beside the page's: with a stock from a file, or setups with parts of their own, the files are
    // given by name, and the new part under the old one's was not found; every operation was removed)
    const mesh = window.__marcam.meshesWith({ files: { [meshFile]: bytes } });
    const name0 = p.name;
    let report;
    if (fresh) {
      const name = doc.name && doc.name !== "untitled" ? doc.name : cfg.name && cfg.name !== "untitled" ? cfg.name : slug(cfg.file.name);
      doc = {
        schema_version: "0.2",
        name,
        models: [{ id: "part", name: cfg.file.name, kind: "mesh", file: meshFile, axis: "x", translate: [0, 0, 0] }],
        tools: [],
        setups: [{ id: "setup1", name: KINDS[cfg.kind], stock: { shape: "cylinder", radius: 1, length: 1 }, clearance: 3, part: ["part"], spindle_rpm: 12000, operations: [], outputs: [] }],
      };
      p.name = name;
      report = await applySetup(doc, doc.setups[0], cfg, tris, { mesh });
    } else {
      // the new part for every mesh model; the dialog's setup converted, the others re-placed
      for (const m of doc.models) {
        if (m.kind !== "mesh") continue;
        Object.assign(m, { name: cfg.file.name, file: meshFile });
        // (a relief's image settings are not the new STL's: kept, the engine read the STL as an image)
        delete m.image;
      }
      if (!doc.models.some((m) => m.kind === "mesh")) {
        doc.models = doc.models.filter((m) => m.kind !== "profile").concat({ id: "part", name: cfg.file.name, kind: "mesh", file: meshFile, axis: "x", translate: [0, 0, 0] });
        for (const s of doc.setups) s.part = ["part"];
      }
      if (!doc.name || doc.name === "untitled") doc.name = p.name = cfg.name && cfg.name !== "untitled" ? cfg.name : slug(cfg.file.name);
      const active = doc.setups.find((s) => s.id === state.tree?.setup) ?? doc.setups[0];
      report = await applySetup(doc, active, { ...cfg, keep: true }, tris, { newPart: true, mesh });
      for (const s of doc.setups.filter((x) => x !== active)) {
        const carry = s.stock?.shape === "from_previous" ? { carry: { from: s.stock.from, turn: s.stock.turn, offset: s.stock.offset, rotate: s.stock.rotate } } : {};
        const r = await applySetup(doc, s, { kind: kindOf(s), machine: s.machine, axis: kindOf(s) === "vise" ? "z" : "x", tailstock: s.holding?.tailstock, keep: true, ...carry }, tris, { newPart: true, mesh });
        if (r.warn) report.warn = `${report.warn ? `${report.warn}; ` : ""}${s.name || s.id}: ${r.warn}`;
        // (what the other setups lost or were given, by their names)
        for (const k of ["removed", "added"]) report[k].push(...r[k].map((x) => `${s.name || s.id}: ${x}`));
      }
    }
    // (the picks found again on the new part, before the check)
    let old = null;
    try {
      old = state.mesh && parseStl(state.mesh).tris;
    } catch {
      // (a relief's image: no triangles of its own)
    }
    // (no part file in the page: the one that was missing, given)
    const imported = { same: !state.mesh || (old?.length === tris.length && old.every((v, k) => v === tris[k])) };
    doc = (await window.__marcam.picksFollow?.(doc, mesh, null, imported)) ?? doc;
    // (changed meanwhile: the part and the name as they were, nothing written)
    if (refuseIfChanged("Import", sig0, gen0)) {
      p.name = name0;
      return false;
    }
    checkpoint();
    setMesh(bytes, `${cfg.file.name} (${what})`, step ? { name: meshFile, bytes: step.bytes } : scad ? { name: meshFile, bytes, scad } : sc ? { name: meshFile, bytes, sc } : null, meshFile);
    // an import is a request for toolpaths: planned once
    await commitSetupChange(doc, report, null, true, true);
    return true;
  }

  const RETRY = Symbol("ask the engine again");
  // (the project as a person made it: its text, whatever its layout)
  const projectSig = () => {
    try {
      return JSON.stringify(JSON.parse($("job").value));
    } catch {
      return $("job").value;
    }
  };
  const RACED = "the project was changed while the engine answered; nothing was done, try again";
  /** Said when the project is not the one a change began with (`sig0`, `gen0`: `projectSig()` and the tree's `gen`
   *  then): true, and the reason shown; the caller writes nothing. */
  function refuseIfChanged(what, sig0, gen0) {
    if (gen0 === state.tree?.gen && projectSig() === sig0) return false;
    setStatus(`${what}: not done`, "error");
    showError(`${what}: ${RACED}`);
    return true;
  }
  /**
   * A change to the project that asks the engine (opDefaults and the like) before it writes. `build(doc)` is given
   * the project as it is now, a copy to change, and returns what it made (`RETRY`: ask again; null: nothing to
   * do); the caller writes it only if the project is still what it was when it began. An edit made meanwhile (a
   * rename, an undo, a plan ending and replacing the project: while a plan holds the engine the questions
   * wait behind it) is then in the project, not in what `build` changed, and writing that over it lost the
   * edit: `build` is run again on the project as it is then, a few times. Another project opened meanwhile
   * (the tree's `gen`: `state.epoch` moves when an edit drops a plan too) gives null. The operations' picks
   * are found again where the part is (`picksFollow`, another wait for the engine) before the check, not after.
   * Returns { doc, got, before } (`before`: the project's text as `doc` was read, for Undo).
   */
  async function whileProjectHolds(build) {
    for (let n = 0; n < 3; n++) {
      const gen = state.tree?.gen, was = projectSig(), before = $("job").value;
      let doc = readJob();
      if (doc.schema_version !== "0.2") doc = (await engine("checkProject", doc)).result.project;
      const got = await build(doc);
      if (gen !== state.tree?.gen) return null;
      if (got === RETRY) continue;
      // (a replaced model's project is the engine's answer, not `doc`)
      const made = got?.result?.project ?? doc;
      // (on the part the project has now, which is not in the page yet: `got.mesh`)
      const followed = got ? ((await window.__marcam.picksFollow?.(made, got.follow ?? got.mesh, got.renamed)) ?? made) : made;
      if (gen !== state.tree?.gen) return null;
      if (projectSig() === was) return { doc: followed, got, before };
    }
    throw Object.assign(new Error(RACED), { raced: true });
  }

  /** Write a changed project and regenerate; say what the change removed or added. `followed`: its picks were found
   *  again already (`whileProjectHolds` does it before it checks the project is the one it began with). */
  async function commitSetupChange(doc, report, undoOf, planNow = false, followed = false) {
    // (the part moved or turned: its operations' picks where it is now)
    if (!followed) doc = (await window.__marcam.picksFollow?.(doc)) ?? doc;
    writeJob(doc);
    const notes = [];
    if (report?.removed?.length) notes.push(`removed (they do not fit this setup): ${report.removed.join(", ")}`);
    if (report?.added?.length) notes.push(`added: ${report.added.join(", ")}`);
    if (report?.warn) notes.push(report.warn);
    const said = notes.length ? `Setup changed: ${notes.join("; ")}` : "";
    // (an operation removed is said until the next change: the plan this one sets off cleared it, unless it came first)
    const kept = !!report?.removed?.length;
    if (kept) ctx.keepError(said);
    if (undoOf) keepUndo(undoOf.label, undoOf.job);
    const s0 = doc.setups.find((s) => s.id === state.tree?.setup) ?? doc.setups[0];
    const place = state.mesh && s0 ? placeInfo(doc, s0) : "";
    $("meshInfo").textContent = `${partLabel(doc, s0)}${place ? `: ${place}` : ""}`;
    if (planNow && doc.setups.some((s) => s.operations.some((o) => o.enabled !== false))) {
      clearResults("");
      await refreshAll();
      await generate();
    } else if (planNow) {
      // (nothing to plan yet: the person adds the operations)
      clearResults("");
      await refreshAll();
      setStatus("Add operations in the project tree, then Generate", "ready");
    } else {
      // (Mar: no Generate) planned again by itself, as any edit is (none to plan: a quiet
      // hint to add one)
      await refreshAll();
      ctx.markStale();
      setStatus("Setup changed", "ready");
    }
    if (said && !kept) showError(said);
  }

  /** The name the part's line gives setup `s`'s part, beside placeInfo's size: the project's
   *  part file's (as before), or the setup's own file's when it has another (its size is that
   *  file's). */
  function partLabel(doc, s) {
    const m = s && doc.models?.find((x) => s.part?.includes(x.id) && x.kind === "mesh");
    if (!m || m.file === (state.meshFile ?? meshFileOf(doc))) return state.meshName;
    return state.extraMeshes.get(m.file)?.name ?? m.file;
  }

  /** "21.70 x 20.00 x 20.00 mm, on the rotary axis ..." for a setup's placed part. */
  function placeInfo(doc, s) {
    const m = doc.models.find((x) => s.part.includes(x.id) && x.kind === "mesh");
    if (!m || !state.mesh) return "";
    // (its own part file: an STL's, or a relief from an image as the engine made it for the
    // setup's form; the project's first part file may be an image)
    const tris = modelTrisNow(m);
    if (!tris) return "";
    const lo = [Infinity, Infinity, Infinity], hi = [-Infinity, -Infinity, -Infinity];
    for (let i = 0; i < tris.length; i += 3) {
      const q = mapAxis([tris[i], tris[i + 1], tris[i + 2]], m.axis ?? "x");
      for (let k = 0; k < 3; k++) {
        lo[k] = Math.min(lo[k], q[k]);
        hi[k] = Math.max(hi[k], q[k]);
      }
    }
    const size = [0, 1, 2].map((k) => (hi[k] - lo[k]).toFixed(2)).join(" x ");
    const st = s.stock;
    const kind = kindOf(s);
    const where = kind === "vise" ? `in the vise (${KINDS.vise}), ${describeStock(st)}${st.shape !== "box" ? " lying along X" : ""}` : `on the rotary axis (${KINDS[kind]}, front at X0), ${describeStock(st)}`;
    return `${size} mm, ${where}`;
  }

  /** Import STL: the setup dialog (its type pre-selected from the current setup), then in. */
  async function importMesh(file) {
    showError("");
    let parsed;
    try {
      parsed = await readShown(file);
      if (!parsed) return false;
    } catch (e) {
      showError(`${file.name}: ${e.message}`);
      setStatus("Import failed", "error");
      return false;
    }
    let s = null;
    try {
      const doc = readJob();
      s = doc.setups?.find((x) => x.id === state.tree?.setup) ?? doc.setups?.[0] ?? null;
    } catch {}
    const preset = s
      ? { kind: kindOf(s), machine: s.machine ?? currentMachine()?.id, setupName: s.name, tailstock: s.holding?.tailstock }
      : { kind: p.pending?.kind ?? "rotary", machine: p.pending?.machine ?? currentMachine()?.id, margin: p.pending?.margin, explicit: p.pending?.explicit, units: p.pending?.units };
    // (Mar: no modal) placed at once with the setup's (or the usual) defaults; its type,
    // stock and placement are changed in the tree's Setup, Stock and Part
    const cfg = await dialog.open("import", { ...preset, file, parsed }, { auto: true });
    if (cfg?.error) {
      showError(`${file.name}: ${cfg.error}`);
      setStatus("Import failed", "error");
      return false;
    }
    if (!cfg) {
      setStatus("Import cancelled", "ready");
      return false;
    }
    if (cfg.machine) ctx.selectMachine(cfg.machine);
    await importParsed(cfg);
    return true;
  }

  /**
   * Replace the part's model with a new STL or STEP: its placement, the setups, tools and
   * operations stay; every operation's picked features are found again on it (the engine);
   * those not found are put in error (kept, not planned) and named. Undo brings the old model
   * back. Then the toolpaths are planned again.
   */
  /** `file` read as a part; an OpenSCAD one can take minutes: how long so far said meanwhile. Null when
   *  another project was begun, or another part chosen, before it was done. */
  let reading = 0;
  async function readShown(file) {
    const mine = ++reading, gen = state.tree?.gen, scad = /\.scad$/i.test(file.name), t0 = performance.now();
    const design = /\.(sc|solidcraft|solvecraft)$/i.test(file.name);
    const said = () => {
      const s = Math.round((performance.now() - t0) / 1000);
      return `${scad ? "Rendering" : "Reading"} ${file.name}${scad ? " (OpenSCAD)" : ""}...${s >= 2 ? ` ${s >= 60 ? `${Math.floor(s / 60)} min ` : ""}${s % 60} s` : ""}`;
    };
    const tell = () => setStatus(said(), "busy");
    tell();
    // (and a big file: an ASCII STL of 140 MB takes seconds, read in a worker)
    const tick = scad || design || file.size > BIG_PART ? setInterval(() => mine === reading && gen === state.tree?.gen && (/^(Rendering|Reading) /.test($("status").textContent) || document.body.dataset.state !== "busy") && tell(), 1000) : 0;
    try {
      const part = await readPart(new Uint8Array(await file.arrayBuffer()), file.name);
      return mine === reading && gen === state.tree?.gen ? part : null;
    } catch (e) {
      if (mine !== reading || gen !== state.tree?.gen) return null;
      throw e;
    } finally {
      clearInterval(tick);
    }
  }
  /**
   * (Mar: "need a way to have stock be defined by a mesh or an openscad") File `f` (an STL, a
   * 3MF, or a .scad rendered as a part's is) as setup `id`'s stock: kept beside the part files,
   * the stock made it (placed, turned and moved as before when it was a file's already); its
   * box found by the engine as the project is written. Undo takes it back.
   */
  async function importStockFile(id, f) {
    showError("");
    const is3mf = /\.3mf$/i.test(f.name);
    let part = null, bytes;
    try {
      if (is3mf) bytes = new Uint8Array(await f.arrayBuffer());
      else {
        part = await readShown(f);
        if (!part) return;
        bytes = partStl(part, f.name);
      }
    } catch (e) {
      setStatus("Import failed", "error");
      return showError(`${f.name}: ${e.message}`);
    }
    let doc;
    try {
      doc = readJob();
    } catch (e) {
      return showError(e.message);
    }
    if (doc.schema_version !== "0.2") doc = (await engine("checkProject", doc)).result.project;
    const s = doc.setups.find((x) => x.id === id);
    if (!s) return;
    const before = $("job").value;
    const was = s.stock?.shape === "file" ? s.stock : null;
    const taken = new Set([...doc.models.map((x) => x.file), ...state.extraMeshes.keys(), ...doc.setups.map((x) => x.stock?.file).filter(Boolean)]);
    const base = `stock_${slug(f.name)}`, ext = is3mf ? "3mf" : "stl";
    let name = `${base}.${ext}`;
    for (let k = 2; taken.has(name) && name !== was?.file; k++) name = `${base}_${k}.${ext}`;
    checkpoint();
    state.extraMeshes = new Map(state.extraMeshes).set(name, { bytes, name: f.name, ...sourceExtra(part) });
    state.meshesGen++;
    if (!s.kind) s.kind = kindOf(s);
    s.stock = { shape: "file", file: name, name: f.name, ...(was?.place ? { place: was.place } : {}), ...(was?.turn ? { turn: was.turn } : {}), ...(was?.offset ? { offset: was.offset } : {}), min: [0, 0, 0], max: [0, 0, 0] };
    await commitSetupChange(doc, null, { label: `Setup "${s.name || s.id}": its stock from ${f.name}.`, job: before });
  }
  /** A replaced model's new part file `name` (its STL `bytes`, read from `shown`) put in the page: the page's part, or
   *  beside it while the project (`doc`, as it is written next) still names the page's part file (another setup's
   *  part: each file keeps its own bytes, see mainPartFollows). */
  function putPart(doc, part, name, bytes, shown) {
    const used = (doc?.models || []).some((m) => m.kind === "mesh" && m.file === state.meshFile) || (doc?.setups || []).some((s) => s.stock?.shape === "file" && s.stock.file === state.meshFile);
    if (!state.mesh || !state.meshFile || state.meshFile === name || !used) return setMesh(bytes, `${shown} (${partSummary(part)})`, sourceOf(part, name, bytes), name);
    state.extraMeshes = new Map(state.extraMeshes).set(name, { bytes, name: shown, ...sourceExtra(part) });
    state.meshesGen++;
  }
  const sourceOf = (part, name, bytes) => (part.step ? { name, bytes: part.step.bytes } : part.scad ? { name, bytes, scad: part.scad } : part.sc ? { name, bytes, sc: part.sc } : null);
  async function replaceModel(file) {
    showError("");
    const hereId = state.tree?.setup;
    let part;
    try {
      part = await readShown(file);
    } catch (e) {
      setStatus("Replace failed", "error");
      // (a STEP the reader could not read: the setup it was chosen for named, as when a project with it is opened)
      let msg = `${file.name}: ${e.message}`;
      if (!e.stepModule) try {
        const { isStep } = await import("./step.js");
        if (isStep(new Uint8Array(await file.slice(0, 256).arrayBuffer()), file.name)) {
          const doc = readJob();
          const here = doc.setups?.find((x) => x.id === hereId) ?? doc.setups?.[0];
          msg = stepReadError(here ? [here] : [], file.name, e.message);
        }
      } catch {}
      return showError(msg);
    }
    if (!part) return;
    // (its name: one no other part file has, as the project is when the engine is asked)
    let name = `${slug(file.name)}.${part.step ? "step" : "stl"}`;
    const bytes = partStl(part, file.name);
    // (the project as it is now: an OpenSCAD part can take minutes, what was edited meanwhile stays; and what is
    // edited while the engine answers: it is asked again on the project as it is then)
    let done;
    try {
      done = await whileProjectHolds(async (doc) => {
        const wanted = meshFileOf(doc);
        // (the setup worked on's own part first)
        const here = doc.setups.find((x) => x.id === hereId) ?? doc.setups[0];
        const model = doc.models?.find((m) => m.kind === "mesh" && here?.part?.includes(m.id)) ?? doc.models?.find((m) => m.kind === "mesh" && m.file === wanted) ?? doc.models?.find((m) => m.kind === "mesh");
        name = replacementName(slug(file.name), !!part.step, doc, state, model);
        // (the part as the engine is given it, under the name the project written then has for it, beside the page's part
        // files, which are changed once the project is written)
        const mesh = window.__marcam.meshesWith({ files: { [name]: bytes } });
        if (!model && here) {
          // (Mar: "the replace model button doesn't work" on the knurled knob: its part is a
          // revolved profile, not a mesh) the file becomes the setup's part: a mesh model in the
          // profile's place, placed on the setup as an import is (its stock fitted round it); the
          // operations that need the profile say so. Undo brings the profile back.
          const before = JSON.stringify(doc, null, 2);
          const taken = new Set(doc.models.map((x) => x.id));
          let id = "part";
          for (let k = 2; taken.has(id); k++) id = `part${k}`;
          const kind = kindOf(here);
          doc.models.push({ id, name: file.name, kind: "mesh", file: name, axis: "x", translate: [0, 0, 0] });
          const was = here.part || [];
          here.part = [id];
          // (a profile no setup uses any more: gone with the edit)
          const used = new Set(doc.setups.flatMap((x) => x.part || []));
          doc.models = doc.models.filter((x) => used.has(x.id) || !was.includes(x.id));
          // (its machine as it is: the one chosen, when the setup names none; the engine is given the new part, which
          // is put in place once the project is written)
          const report = await applySetup(doc, here, { kind, axis: kind === "vise" ? "z" : "x", tailstock: here.holding?.tailstock, rotate: [0, 0, 0], machine: here.machine || engineMachine() || undefined, keep: true }, part.tris, { mesh, newPart: true });
          return { profile: { report, here, was, before }, mesh };
        }
        if (!model) return { none: true };
        try {
          // (a SolidCraft design: picks that kept their faces' names found by them first)
          const names = part.sc?.built ? { face_names: part.sc.built.face_names, inferred: part.sc.built.inferred } : undefined;
          const was = JSON.stringify(doc, null, 2);
          return { result: (await engine("replaceModel", doc, { model: model.id, file: name, ...(names ? { names } : {}) }, bytes)).result, was, mesh };
        } catch (e) {
          throw Object.assign(e, { replaceFailed: true });
        }
      });
    } catch (e) {
      const mine = e.replaceFailed || e.raced;
      if (mine) setStatus("Replace failed", "error");
      return showError(mine ? `Replace model: ${e.message}` : e.message);
    }
    // (another project opened meanwhile: nothing to write)
    if (!done) return setStatus("Replace failed: another project was opened meanwhile", "ready");
    const doc = done.doc, got = done.got;
    if (got.profile) {
      const { report, here, was, before } = got.profile;
      putPart(doc, part, name, bytes, file.name);
      await commitSetupChange(doc, report, { label: `Setup "${here.name || here.id}": its part is ${file.name}${was.length ? " (was its revolved profile)" : ""}.`, job: before }, false, true);
      setStatus(`Replaced the model with ${file.name}.`, "done");
      return { project: doc, operations: [] };
    }
    if (got.none) return showError("Replace model: the project has no setup (import a part instead)");
    const result = got.result;
    // undo: the project and the model as they were
    keepUndo(`Replaced the model with ${file.name}.`, got.was);
    putPart(doc, part, name, bytes, file.name);
    const bad = result.operations.filter((o) => !o.ok);
    const found = result.operations.length - bad.length;
    await commitSetupChange(doc, null, null, true, true);
    const msg = `Replaced the model with ${file.name}: ${found} operation(s) found their picks again${bad.length ? `; ${bad.length} not planned until picked again: ${bad.map((o) => `${o.op} (${o.error})`).join("; ")}` : ""}.`;
    if (bad.length) showError(msg);
    else setStatus(msg, "done");
    return result;
  }

  /** The newest hostSetup's number: a form being made for an older one (its part's relief
   *  still being made) is not opened, and does not close the form. */
  let hostTicket = 0;
  /** Edit a setup: type, machine, stock, origin, holding. A new type converts the setup. */
  /** The setup's settings in the details below the tree (`host`): the form put back as it was
   *  when it is already open there for that setup, else opened there anew. */
  function hostSetup(host, id, focus) {
    const ticket = ++hostTicket;
    // (Add setup's dialog is up: the details wait, not taking the form from it; CI caught
    // the setup's own details reopening it as an edit of the first setup)
    if (!host) return dialog.park();
    if (dialog.embeddedFor(id)) return dialog.reattach(host, focus);
    // (the form open for another setup, or the project's before, is not left under the page
    // while this one's is made: the plaque example, loaded, showed the knob's Rotary setup form
    // there, full width) held out of sight in the details; not made, it is closed
    dialog.hold(host);
    editSetup(id, { host, ticket })
      .catch((e) => showError(e.message))
      .finally(() => {
        if (ticket === hostTicket && dialog.held) dialog.park();
      });
  }

  /** The reliefs made from images, as read (not placed): part file's bytes -> (file and image
   *  settings -> { promise, tris once made }). The promise is kept: asked again meanwhile (the
   *  tree drawn again), the engine is not asked again. */
  const reliefs = new WeakMap();
  const reliefKey = (m) => JSON.stringify([m.file, m.image]);
  /** Model `m`'s part as read from its file, not placed (9 floats a triangle), or null with no
   *  file: an STL's triangles, or (a model with `image`: its file is a PNG or PGM) a promise of
   *  the relief the engine makes from the image. (Reading the plaque's image as an STL said "not
   *  an STL file" and left its setup's form unmade.) */
  function modelTris(doc, m) {
    const bytes = m && window.__marcam.meshFor(m.file);
    if (!bytes) return null;
    if (!m.image) return parseStl(bytes).tris;
    const key = reliefKey(m);
    let per = reliefs.get(bytes);
    if (!per) reliefs.set(bytes, (per = new Map()));
    let e = per.get(key);
    if (!e) {
      const s = doc.setups.find((x) => x.part?.includes(m.id)) ?? doc.setups[0];
      if (!s) return null;
      // the model alone, as in its file, in a plain vise setup of its own (not a setup that
      // carries the part on, turned and moved with its stock)
      const asRead = { ...m, axis: "x" };
      for (const k of ["rotate", "scale", "turn", "translate"]) delete asRead[k];
      const plain = { ...s, id: "as-read", kind: "vise", part: [m.id], stock: { shape: "box", min: [-1, -1, -1], max: [1, 1, 0] }, holding: { kind: "vise" }, operations: [], outputs: [] };
      const d = { ...doc, models: [asRead], setups: [plain] };
      e = { tris: null };
      e.promise = engine("meshTriangles", d, { setup: plain.id, max_triangles: 1e9 }, window.__marcam.meshesWith()).then(
        ({ result }) => (e.tris = result.triangles),
        (err) => {
          per.delete(key);
          throw err;
        },
      );
      per.set(key, e);
    }
    return e.promise;
  }
  /** modelTris with no wait: an STL's, or an image's relief once made (else null). */
  const modelTrisNow = (m) => {
    const bytes = m && window.__marcam.meshFor(m.file);
    if (!bytes) return null;
    return m.image ? reliefs.get(bytes)?.get(reliefKey(m))?.tris ?? null : parseStl(bytes).tris;
  };
  const CHANGED = Symbol("the project changed while the relief was made");
  /** modelTris for a change to write: an STL's or a relief made before at once; a relief waited
   *  for, CHANGED when the project changed meanwhile (an edit or an Undo then, not written over:
   *  its caller makes the change again on the project as it is then). */
  async function trisFor(doc, m) {
    const now = modelTrisNow(m);
    if (now || !m?.image) return now;
    const sig = projectSig(), no = state.projectNo;
    const tris = await modelTris(doc, m);
    return projectSig() === sig && state.projectNo === no ? tris : CHANGED;
  }

  /** (Mar: "put that cut stock into a 4 axis setup") a bar the setup before held standing up
   *  (or along Y) in the vise goes on the 4th axis along its own axis, the end cut in the vise
   *  to the front: `cfg.carry` turned so, unless it is turned already (Stock > More shows it;
   *  the handles turn it any other way). `before`: the setup it continues from, by default. */
  function turnOntoAxis(doc, cfg, before) {
    if (!(cfg.carry && cfg.kind === "rotary" && !cfg.carry.rotate?.some((v) => v) && (!cfg.carry.turn || cfg.carry.turn === "none"))) return;
    const src = doc.setups.find((x) => x.id === cfg.carry.from) ?? before;
    const vise = src && (src.kind === "vise" || src.holding?.kind === "vise");
    const bar = src && ["cylinder", "square", "hex", "rect"].includes(src.stock?.shape);
    const along = src?.holding?.along;
    if (vise && bar && along === "z") cfg.carry = { ...cfg.carry, rotate: [0, 90, 0] };
    else if (vise && bar && along === "y") cfg.carry = { ...cfg.carry, rotate: [0, 0, -90] };
  }

  /** Setup `id`'s material set in `doc` (the cutting values not typed over follow): { project,
   *  changed }, and what is said of it once it is in. */
  const materialFor = async (doc, id, material) => (await engine("setMaterial", doc, { setup: id, material, machine: engineMachine() })).result;
  const saidMaterial = (material, n) => n && setStatus(`Material ${material ?? "not set"}: ${n} cutting value${n > 1 ? "s" : ""} updated (typed ones kept)`, "ready");

  async function editSetup(id, opts = {}) {
    let doc;
    try {
      doc = readJob();
    } catch (e) {
      return showError(e.message);
    }
    // (made for the details: a newer form asked for there meanwhile, this one is not made)
    const superseded = () => opts.ticket != null && opts.ticket !== hostTicket;
    if (doc.schema_version !== "0.2") {
      doc = (await engine("checkProject", doc)).result.project;
      if (superseded()) return false;
    }
    let s = doc.setups.find((x) => x.id === (id ?? state.tree?.setup)) ?? doc.setups[0];
    if (!s) return showError("No setup yet: import an STL first.");
    let m = doc.models.find((x) => s.part.includes(x.id) && x.kind === "mesh");
    // a revolved profile: its surface for the dialog's preview and Fit (not placed again)
    const prof = !m ? doc.models.find((x) => s.part.includes(x.id) && x.kind === "profile") : null;
    let previewTris = null;
    if (prof?.points?.length > 1) {
      const rm = revolveProfile(prof.points, 72);
      previewTris = new Float32Array(rm.indices.length * 3);
      rm.indices.forEach((v, i) => previewTris.set(rm.positions.subarray(3 * v, 3 * v + 3), 3 * i));
    }
    const kind = kindOf(s);
    const axis = kind === "vise" ? Object.entries(UP_AXIS).find(([, v]) => v === (m?.axis ?? "x"))?.[0] ?? "z" : m?.axis ?? "x";
    // the reliefs of the other setups' parts it may take, begun (not waited for; an STL's are
    // read when taken)
    for (const om of doc.models) if (om !== m && om.image && om.kind === "mesh") modelTris(doc, om)?.catch?.(() => {});
    // the part's triangles: an STL's at once, as before; a relief from an image made by the engine
    let ownTris;
    if (m?.image) {
      const sig = projectSig(), projectNo = state.projectNo;
      ownTris = await modelTris(doc, m);
      if (superseded()) return false;
      // (the project changed meanwhile, another opened or an edit: made again from it as it is;
      // the plate loaded after the plaque has a setup vise1 too)
      if (projectSig() !== sig || state.projectNo !== projectNo) return (opts.tries ?? 0) < 5 ? editSetup(id, { ...opts, tries: (opts.tries ?? 0) + 1 }) : false;
    } else ownTris = modelTrisNow(m);
    if (opts.host && !opts.host.isConnected) {
      // (the details drawn again meanwhile: into their new place, if it is this setup's)
      const again = document.getElementById("setupHost");
      if (!again || state.tree?.setup !== s.id) return false;
      opts = { ...opts, host: again };
    }
    const formNo = state.projectNo;
    const cfg = await dialog.open("edit", {
      kind, machine: s.machine ?? currentMachine()?.id, setupName: s.name, axis, tailstock: !!s.holding?.tailstock, material: s.material,
      stock: s.stock, chuck: s.holding?.chuck, jaws: s.holding?.jaws, hasMesh: !!(m && window.__marcam.meshFor(m.file)), tris: ownTris, previewTris, post: s.post,
      canCarry: doc.setups.indexOf(s) > 0, setupId: s.id, projectNo: formNo, rotate: s.stock?.shape === "from_previous" ? s.stock.rotate : m?.rotate, scale: s.stock?.shape === "from_previous" ? undefined : m?.scale,
      // (a setup with no part at all: no model, so any type fits it, a vise too)
      ...(!m && !s.part?.length ? { modelDefault: "none" } : {}),
      // (Mar) this setup's part: its own, another setup's, or another file
      modelChoices: m ? [{ value: "own", label: `its own: ${m.file}` }]
        .concat(doc.setups.filter((o) => o !== s).map((o) => [o, doc.models.find((x) => o.part.includes(x.id) && x.kind === "mesh")]).filter(([, om]) => om && om.file !== m.file && window.__marcam.meshFor(om.file)).map(([o, om]) => ({ value: `setup:${o.id}`, label: `as ${o.name || o.id}: ${om.file}` })))
        .concat([{ value: "none", label: "no model" }, { value: "file", label: "another file..." }]) : [],
      trisOf: (id) => {
        const o = doc.setups.find((x) => x.id === id);
        return modelTrisNow(o && doc.models.find((x) => o.part.includes(x.id) && x.kind === "mesh"));
      },
      carrySources: doc.setups.slice(0, doc.setups.indexOf(s)).map((x) => ({ id: x.id, name: x.name || x.id })),
    }, { host: opts.host });
    if (!cfg) return false;
    // (applied after another project began loading, its form out of sight: not written onto
    // that project, or the one before over it)
    if (formNo !== state.projectNo) return false;
    // (the form stays open while the panes beside it are edited: those edits, its stock and work
    // zero, are in the project by now, not in what it was opened with)
    try {
      const now = readJob();
      const s1 = now.schema_version === "0.2" && now.setups.find((x) => x.id === s.id);
      if (s1) {
        doc = now;
        s = s1;
        m = doc.models.find((x) => s.part.includes(x.id) && x.kind === "mesh");
      }
    } catch {}
    // (the engine is asked below, and the project written from what it answers: changed meanwhile, nothing is written)
    const sig0 = projectSig(), gen0 = state.tree?.gen;
    cfg.material = s.material ?? null;
    // nothing about the placement changed (only the name): the operations keep their values
    const machine0 = s.machine ?? currentMachine()?.id;
    if (cfg.kind === kind && cfg.axis === axis && !!cfg.tailstock === !!s.holding?.tailstock && !cfg.stockChanged && !cfg.explicit && !cfg.edited?.length && (cfg.machine ?? null) === (machine0 ?? null)) {
      const before = $("job").value;
      const s1 = doc.setups.find((x) => x.id === s.id);
      if (cfg.setupName) s1.name = cfg.setupName;
      // the jaws' grip (nothing moves: the warnings change)
      if (kind === "vise") {
        if (cfg.jaws != null) s1.holding = { ...s1.holding, jaws: r3(cfg.jaws) };
        else if (s1.holding) delete s1.holding.jaws;
      }
      await commitSetupChange(doc, { removed: [], added: [] }, { label: `Setup "${s1.name || s1.id}": renamed.`, job: before });
      return { removed: [], added: [], recomputed: [], material: [] };
    }
    setStatus(`Changing the setup to ${KINDS[cfg.kind]}...`, "busy");
    const before = $("job").value;
    const probe = structuredClone(doc);
    const ps = probe.setups.find((x) => x.id === s.id);
    const types = state.tree?.types?.length ? state.tree.types : (await engine("opTypes")).result;
    const going = ps.operations.filter((op) => !fitsOp(op, types.find((t) => t.kind === op.type) ?? { machine_needs: [] }, cfg.kind)).map((op) => `${op.id} (${op.type})`);
    if (going.length && !window.confirm(`Changing "${s.name || s.id}" to ${KINDS[cfg.kind]} removes ${going.join(", ")}: they do not fit that setup.${settings.starters ? " Starter operations are added if none are left." : ""} Go on? (You can undo it.)`)) {
      setStatus("Setup unchanged", "ready");
      return false;
    }
    // this setup's part: its own (from its file), another setup's, or a new file (its picks
    // found again on it; only this setup's operations)
    let tris = m?.image ? await modelTris(doc, m) : modelTrisNow(m);
    let found = null, addedExtra = null;
    if (cfg.model?.kind === "none") {
      // (Mar) no model: its stock and its operations on the stock only
      const s1 = doc.setups.find((x) => x.id === s.id);
      s1.part = [];
      const used = new Set(doc.setups.flatMap((x) => x.part || []));
      doc.models = doc.models.filter((x) => used.has(x.id));
      tris = null;
    } else if (cfg.model?.kind === "setup") {
      const o = doc.setups.find((x) => x.id === cfg.model.id);
      const om = o && doc.models.find((x) => o.part.includes(x.id) && x.kind === "mesh");
      if (om) {
        const own = ownModel(doc, doc.setups.find((x) => x.id === s.id));
        own.file = om.file;
        // (a relief from an image: its image settings go with it)
        if (om.image) own.image = structuredClone(om.image);
        else delete own.image;
        tris = om.image ? await modelTris(doc, om) : modelTrisNow(om);
      }
    } else if (cfg.model?.kind === "file") {
      const part = cfg.model.parsed;
      const taken = new Set([...doc.models.map((x) => x.file), ...state.extraMeshes.keys()]);
      let name = `${slug(cfg.model.file.name)}.stl`;
      for (let k = 2; taken.has(name); k++) name = `${slug(cfg.model.file.name)}_${k}.stl`;
      const bytes = partStl(part, cfg.model.file.name);
      const own = ownModel(doc, doc.setups.find((x) => x.id === s.id));
      const { result } = await engine("replaceModel", doc, { model: own.id, file: name }, bytes);
      doc = result.project;
      state.extraMeshes.set(name, { bytes, name: cfg.model.file.name, ...sourceExtra(part) });
      state.meshesGen++;
      addedExtra = name;
      tris = part.tris;
      found = result.operations;
    }
    // (Mar: "it's all confused": a vise setup continuing, made a 4th-axis one, kept the bar
    // standing across the axis) made a 4th-axis setup: turned onto the axis, as when added so
    if (cfg.kind === "rotary" && (s.kind || "rotary") !== "rotary") turnOntoAxis(doc, cfg, doc.setups[doc.setups.findIndex((x) => x.id === s.id) - 1]);
    const report = await applySetup(doc, doc.setups.find((x) => x.id === s.id), cfg, tris, { newPart: cfg.model?.kind === "file" || cfg.model?.kind === "setup" });
    // (the walkthrough: "Rotary 4th axis" stayed the name of a setup made a vise) a name that
    // was only its type's follows the type
    const named = doc.setups.find((x) => x.id === s.id);
    if (named && Object.values(KINDS).includes(named.name) && cfg.kind && KINDS[cfg.kind]) named.name = KINDS[cfg.kind];
    if (refuseIfChanged("Change the setup", sig0, gen0)) {
      // (the file chosen for its part is not in the project: not kept)
      if (addedExtra) {
        state.extraMeshes.delete(addedExtra);
        state.meshesGen++;
      }
      return false;
    }
    await commitSetupChange(doc, report, { label: `Setup "${s.name || s.id}" changed to ${KINDS[cfg.kind]}.`, job: before });
    if (cfg.machine) ctx.selectMachine(cfg.machine);
    const bad = (found || []).filter((o) => !o.ok);
    if (bad.length) showError(`The new part: ${bad.length} operation(s) not planned until picked again: ${bad.map((o) => `${o.op} (${o.error})`).join("; ")}`);
    return report;
  }

  /** Add a setup: the dialog's type, the same part, its own placement and starters. */
  async function addSetup(opts = {}) {
    const no = state.projectNo;
    // (the project changed while a relief was made, another edit of the person's landing: made again
    // on the project as it is then, as the setup's form is; another project opened: not added to it)
    const again = () => (state.projectNo === no && (opts.tries ?? 0) < 5 ? addSetup({ ...opts, tries: (opts.tries ?? 0) + 1 }) : false);
    let doc;
    try {
      doc = readJob();
    } catch (e) {
      return showError(e.message);
    }
    if (doc.schema_version !== "0.2") doc = (await engine("checkProject", doc)).result.project;
    // (Mar) its model: the part's mesh, another setup's, a new file, or none
    const meshModel = doc.models.find((x) => x.kind === "mesh" && window.__marcam.meshFor(x.file));
    const meshOf = (o) => doc.models.find((x) => o.part.includes(x.id) && x.kind === "mesh" && window.__marcam.meshFor(x.file));
    const others = doc.setups.map((o) => [o, meshOf(o)]).filter(([, om]) => om && om.file !== meshModel?.file);
    const seen = new Set();
    const modelChoices = (meshModel ? [{ value: "own", label: `the part: ${meshModel.file}` }] : [])
      .concat(others.filter(([, om]) => !seen.has(om.file) && seen.add(om.file)).map(([o, om]) => ({ value: `setup:${o.id}`, label: `as ${o.name || o.id}: ${om.file}` })))
      .concat([{ value: "none", label: "no model" }, { value: "file", label: "another file..." }]);
    let n = doc.setups.length + 1;
    while (doc.setups.some((s) => s.id === `setup${n}`)) n++;
    // (each part as read: an STL's at once, a relief from an image as the engine makes it; the
    // plaque's image read as an STL threw "not an STL file", and no setup was added)
    for (const [, om] of others) if (om.image) modelTris(doc, om)?.catch?.(() => {});
    const meshTris = await trisFor(doc, meshModel);
    if (meshTris === CHANGED) return again();
    const cfg = await dialog.open("add", { kind: opts.kind || "vise", machine: currentMachine()?.id, setupName: `Setup ${n}`, hasMesh: !!meshModel, tris: meshTris, canCarry: doc.setups.length > 0 && !opts.independent,
      // (no model, nothing before it: a plate, or a bar on the 4th axis, of a usual size)
      ...(!meshModel && (!doc.setups.length || opts.independent) ? { stockSpec: (opts.kind || "vise") === "vise" ? { shape: "block", mode: "given", dims: { x: 60, y: 40, z: 20 } } : { shape: "round", mode: "given", dims: { radius: 12.5 }, length: 60 } } : {}),
      modelChoices,
      trisOf: (id) => {
        const o = doc.setups.find((x) => x.id === id);
        return modelTrisNow(o && meshOf(o));
      },
      carrySources: doc.setups.map((x) => ({ id: x.id, name: x.name || x.id })) }, { auto: true });
    // (Mar: no modal) made at once: what the setup before left as its stock (when there is
    // one), its Stock selected to change it
    if (!cfg || cfg.error) {
      if (cfg?.error) showError(`Add setup: ${cfg.error}`);
      return false;
    }
    const chosen = cfg.model?.kind === "setup" ? meshOf(doc.setups.find((x) => x.id === cfg.model.id)) : null;
    const chosenTris = await trisFor(doc, chosen);
    if (chosenTris === CHANGED) return again();
    setStatus(`Adding a ${KINDS[cfg.kind]} setup...`, "busy");
    const before = $("job").value;
    let model = null, tris = null;
    if (cfg.model?.kind === "setup") {
      model = { ...chosen, id: `setup${n}_part` };
      tris = chosenTris;
    } else if (cfg.model?.kind === "file") {
      const part = cfg.model.parsed;
      const taken = new Set([...doc.models.map((x) => x.file), ...state.extraMeshes.keys()]);
      let name = `${slug(cfg.model.file.name)}.stl`;
      for (let k = 2; taken.has(name); k++) name = `${slug(cfg.model.file.name)}_${k}.stl`;
      const bytes = partStl(part, cfg.model.file.name);
      state.extraMeshes.set(name, { bytes, name: cfg.model.file.name, ...sourceExtra(part) });
      state.meshesGen++;
      model = { id: `setup${n}_part`, name: cfg.model.file.name, kind: "mesh", file: name };
      tris = part.tris;
    } else if (cfg.model?.kind !== "none" && meshModel) {
      model = { ...meshModel, id: `setup${n}_part` };
      tris = meshTris;
    }
    if (model) doc.models.push(model);
    const s = { id: `setup${n}`, name: cfg.setupName || KINDS[cfg.kind], stock: { shape: "cylinder", radius: 1, length: 1 }, clearance: 3, part: model ? [model.id] : [], spindle_rpm: 12000, operations: [], outputs: [] };
    doc.setups.push(s);
    // (Mar: "put that cut stock into a 4 axis setup") a bar the setup before held standing up
    // (or along Y) in the vise goes on the 4th axis along its own axis, the end cut in the vise
    // to the front: turned so (Stock > More shows it; the handles turn it any other way)
    turnOntoAxis(doc, cfg, doc.setups[doc.setups.length - 2]);
    const report = await applySetup(doc, s, cfg, tris);
    // (the new setup's Stock shown, its handles in the view)
    if (state.tree) Object.assign(state.tree, { setup: s.id, focus: "stock", selected: null });
    await commitSetupChange(doc, report, { label: `Setup "${s.name}" added.`, job: before });
    if (cfg.machine) ctx.selectMachine(cfg.machine);
    return report;
  }

  // ------------------------------------------------------------ wiring
  // (each way in waits for the page's own start, which clears the project: `whenReady` in app.js)
  const whenReady = (act) => window.__marcam.whenReady(act);
  $("projectNew").addEventListener("click", () => whenReady(() => newProject()));
  $("projectOpen").addEventListener("click", () => $("projectOpenFile").click());
  $("projectOpenFile").addEventListener("change", async () => {
    const f = $("projectOpenFile").files[0];
    $("projectOpenFile").value = "";
    if (f) await whenReady(() => openFile(f));
  });
  $("projectSave").addEventListener("click", () => save(false));
  $("projectSaveAs").addEventListener("click", () => save(true));
  $("saveToolpaths")?.addEventListener("change", () => {
    p.toolpaths = $("saveToolpaths").checked;
  });
  $("importStlFile").addEventListener("change", async () => {
    const f = $("importStlFile").files[0];
    $("importStlFile").value = "";
    if (f) await whenReady(() => importMesh(f));
  });
  $("undoBar").addEventListener("click", (ev) => {
    if (ev.target.id === "undoSetup") undo();
  });
  // drop a mesh to import it, or a project to open it, anywhere on the page
  document.addEventListener("dragover", (ev) => {
    if (ev.dataTransfer?.types?.includes("Files")) {
      ev.preventDefault();
      document.body.classList.add("dropping");
    }
  });
  document.addEventListener("dragleave", (ev) => {
    if (!ev.relatedTarget) document.body.classList.remove("dropping");
  });
  document.addEventListener("drop", (ev) => {
    const f = ev.dataTransfer?.files?.[0];
    document.body.classList.remove("dropping");
    if (!f) return;
    ev.preventDefault();
    whenReady(() => dropped(f));
  });
  async function dropped(f) {
    // (Mar) a part dropped on the page: the selected setup's part, or a new setup when there
    // is none
    if (/\.(stl|step|stp|scad|sc|solidcraft|solvecraft)$/i.test(f.name) || (/\.json$/i.test(f.name) && (await import("./solidcraft.js")).isSolidCraft(new Uint8Array(await f.slice(0, 4096).arrayBuffer()), f.name))) {
      let has = false;
      try {
        has = !!readJob().setups?.length;
      } catch {}
      if (has) await replaceModel(f);
      else await importMesh(f);
    }
    else if (/\.(marcam|toml|json)$/i.test(f.name)) await openFile(f);
    else showError(`${f.name}: drop an .stl, a .step, a .scad or a SolidCraft design (.sc) to import it, or a .marcam (or .marcam.toml, .json) project to open it`);
  }
  window.addEventListener("beforeunload", (ev) => {
    if (p.dirty) {
      ev.preventDefault();
      ev.returnValue = "";
    }
  });
  show();

  $("replaceModelFile").addEventListener("change", async (ev) => {
    const f = ev.target.files?.[0];
    ev.target.value = "";
    if (f) await whenReady(() => replaceModel(f));
  });
  $("stockFile").addEventListener("change", async (ev) => {
    const f = ev.target.files?.[0];
    ev.target.value = "";
    if (f) await whenReady(() => state.tree?.setup && importStockFile(state.tree.setup, f));
  });

  /**
   * (Mar: no import dialog) The part of setup `id` scaled by `k` (an inch file: 25.4): its
   * mesh file written again at that scale, its stock fitted round it again. Undo brings it
   * back.
   */
  async function scalePart(id, k) {
    let done;
    try {
      // (what the engine is asked is about the part scaled, which is put in place only once the project is
      // written: an undo or another edit meanwhile finds the part as it was, and the question is asked again)
      done = await whileProjectHolds(async (doc) => {
        const s = doc.setups.find((x) => x.id === id);
        const m = s && doc.models.find((x) => s.part.includes(x.id) && x.kind === "mesh");
        const bytes = m && window.__marcam.meshFor(m.file);
        if (!bytes) return null;
        if (m.image) {
          // (a relief from an image: its image's sizes made k times bigger, the image file as it is;
          // read as an STL it said "not an STL file")
          const tris = (await modelTris(doc, m)).map((v) => v * k);
          // (every model of that file and relief made bigger, as an STL's file written again is for every
          // model that reads it: a setup added on the relief copies its model; one typed by hand with only
          // its sizes is the same relief, and was left as it was)
          scaleReliefs(doc.models, m, k);
          m.translate = (m.translate || [0, 0, 0]).map((v) => r3(v * k));
          const mesh = window.__marcam.meshesWith();
          const report = await applySetup(doc, s, { kind: kindOf(s), axis: kindOf(s) === "vise" ? Object.entries(UP_AXIS).find(([, v]) => v === (m.axis ?? "x"))?.[0] ?? "z" : m.axis ?? "x", tailstock: s.holding?.tailstock, rotate: m.rotate, machine: s.machine }, tris, { mesh, scale: k });
          return window.__marcam.meshFor(m.file) === bytes ? { report, file: m.file, out: null, mesh } : RETRY;
        }
        const tris = parseStl(bytes).tris.map((v) => v * k);
        const out = encodeStl(tris, `marcam: ${m.file} x${k}`);
        m.translate = (m.translate || [0, 0, 0]).map((v) => r3(v * k));
        // (what the new size could not keep is named, as any re-made setup does)
        // (the page's part, or the setup's own, in place of which the engine is given the scaled one)
        const over = isExtra(state, m.file) ? { files: { [m.file]: out } } : { main: out };
        const mesh = window.__marcam.meshesWith(over);
        // (the picks are found among the features of the part as it was, and then the same faces of the scaled one: the part
        // as it was is given beside it, under another name)
        const follow = window.__marcam.meshesWith({ ...over, files: { ...over.files, [window.__marcam.BEFORE + m.file]: bytes } });
        const report = await applySetup(doc, s, { kind: kindOf(s), axis: kindOf(s) === "vise" ? Object.entries(UP_AXIS).find(([, v]) => v === (m.axis ?? "x"))?.[0] ?? "z" : m.axis ?? "x", tailstock: s.holding?.tailstock, rotate: m.rotate, machine: s.machine }, tris, { mesh, scale: k });
        // (its file put back by an undo meanwhile: asked about that one)
        return window.__marcam.meshFor(m.file) === bytes ? { report, file: m.file, out, mesh, follow, renamed: [m.file] } : RETRY;
      });
    } catch (e) {
      setStatus("The part was not scaled", "error");
      return showError(`Scale the part: ${e.message}`);
    }
    // (another project opened meanwhile: nothing to write)
    if (!done) return setStatus("The part was not scaled: another project was opened meanwhile", "ready");
    if (!done.got) return setStatus("The part was not scaled: it or its setup is gone", "error");
    const { report, file, out } = done.got;
    const s = done.doc.setups.find((x) => x.id === id);
    // (the part's file changes with the edit: the snapshot before keeps the old one, for Undo)
    checkpoint();
    const undoOf = { label: `Setup "${s.name || s.id}": its part ${k > 1 ? "in inches (x25.4)" : `scaled x${+k.toFixed(4)}`}.`, job: done.before };
    // (a relief from an image: its image file as it is, only the project changed)
    if (!out) return commitSetupChange(done.doc, report, undoOf, false, true);

    // (the part's file: the project's own, or a setup's own)
    if (isExtra(state, file)) {
      state.extraMeshes.set(file, scaledExtra(state.extraMeshes.get(file), out));
      state.meshesGen++;
    } else {
      ctx.setMesh(out, state.meshName, scaledSource(state.meshSource, out), state.meshFile);
    }
    await commitSetupChange(done.doc, report, undoOf, false, true);
  }

  // ------------------------------------------------------------ OpenSCAD parts (scad.js)
  /** What part file `file` was made from, when that is a .scad: { file, text, params, values,
   *  log }, else null. */
  function scadOf(file) {
    if (!file) return null;
    if (isExtra(state, file)) return state.extraMeshes.get(file).scad || null;
    return state.meshSource?.name === file ? state.meshSource.scad || null : null;
  }
  /** The renders going on, by part file: { values (as asked for), ctl, t0, error, said }. */
  const scadRuns = new Map();
  const scadState = (file) => {
    const run = scadRuns.get(file);
    return run && run.scad === scadOf(file) ? run : null;
  };
  const scadShown = () => window.__marcam.tree?.scadState?.();
  /** The variables of part `file` as asked for: what the fields show. */
  function scadValues(file) {
    const scad = scadOf(file), run = scadRuns.get(file);
    return run && run.scad === scad ? { ...scad.values, ...run.values } : scad?.values || {};
  }

  /**
   * A variable of an OpenSCAD part changed: the part made again in the background (the latest
   * values win: a run they overtake is stopped) and put in place of the old one, which stays
   * until then, as Replace model does (placement, setups and operations kept, picks found
   * again). A $preview look comes first when the file has one, drawn only.
   */
  async function setScad(file, name, value) {
    const scad = scadOf(file);
    if (!scad) return;
    const values = { ...scadValues(file), [name]: value };
    const old = scadRuns.get(file);
    old?.ctl?.abort(new Error("superseded"));
    const { scadToStl, hasPreview, changedValues, saidOf } = await import("./scad.js");
    // (put back to what the part is: nothing to make)
    if (JSON.stringify(changedValues(scad.params, values)) === JSON.stringify(changedValues(scad.params, scad.values))) {
      scadRuns.delete(file);
      if (state.partLook?.file === file) {
        state.partLook = null;
        window.__marcam.drawModel?.();
      }
      return scadShown();
    }
    const run = { scad, values, ctl: new AbortController(), t0: performance.now(), error: "", said: [] };
    scadRuns.set(file, run);
    scadShown();
    const mine = () => scadRuns.get(file) === run && scadOf(file) === scad;
    try {
      const opts = { signal: run.ctl.signal };
      // (beside the part itself, not before it: a look as slow as the part costs no wait; one
      // that fails is no loss)
      let made = false;
      if (hasPreview(scad.text))
        scadToStl(scad.text, scad.params, values, { ...opts, preview: true }).then((look) => {
          if (made || !mine()) return;
          state.partLook = { file, bytes: look.stl };
          window.__marcam.drawModel?.();
        }, () => {});
      const r = await scadToStl(scad.text, scad.params, values, opts);
      made = true;
      if (!mine()) return;
      let doc = readJob();
      if (doc.schema_version !== "0.2") doc = (await engine("checkProject", doc)).result.project;
      const m = doc.models?.find((x) => x.kind === "mesh" && x.file === file);
      // (a stock's file: made again, its values in its name, so Undo and the planning see it; its
      // box found again as the project is written)
      const stocks = doc.setups?.filter((x) => x.stock?.shape === "file" && x.stock.file === file) || [];
      if (!m && stocks.length) {
        const bytes = encodeStl(parseStl(r.stl).tris, `marcam: ${scad.file}`);
        const next = { ...scad, values: changedValues(scad.params, values), log: saidOf(r.log) };
        const set = Object.entries(next.values).map(([k, v]) => `${k}=${JSON.stringify(v)}`).join(", ");
        const before = $("job").value;
        for (const x of stocks) x.stock.name = set ? `${scad.file} (${set})` : scad.file;
        scadRuns.delete(file);
        state.partLook = null;
        checkpoint();
        state.extraMeshes = new Map(state.extraMeshes).set(file, { ...state.extraMeshes.get(file), bytes, scad: next });
        state.meshesGen++;
        await commitSetupChange(doc, null, { label: `${scad.file}: ${name} = ${JSON.stringify(value)}.`, job: before });
        scadShown();
        return;
      }
      if (!m) return;
      const bytes = encodeStl(parseStl(r.stl).tris, `marcam: ${scad.file}`);
      const { result } = await engine("replaceModel", doc, { model: m.id, file }, bytes);
      if (!mine()) return;
      // (edited meanwhile: its picks are found again on the project as it is now)
      const now = readJob();
      const project = JSON.stringify(now) === JSON.stringify(doc) ? result.project : (await engine("replaceModel", now, { model: m.id, file }, bytes)).result.project;
      if (!mine()) return;
      // (the values in the model's name: the project's text tells one part from the other, so
      // Undo and the planning see the change)
      const set = Object.entries(changedValues(scad.params, values)).map(([k, v]) => `${k}=${JSON.stringify(v)}`).join(", ");
      for (const x of project.models) if (x.file === file) x.name = set ? `${scad.file} (${set})` : scad.file;
      const next = { ...scad, values: changedValues(scad.params, values), log: saidOf(r.log) };
      scadRuns.delete(file);
      state.partLook = null;
      checkpoint();
      if (isExtra(state, file)) {
        state.extraMeshes = new Map(state.extraMeshes).set(file, { ...state.extraMeshes.get(file), bytes, scad: next });
        state.meshesGen++;
      } else setMesh(bytes, `${scad.file} (${partSummary({ tris: parseStl(bytes).tris, scad: next })})`, { name: file, bytes, scad: next }, file);
      const bad = result.operations.filter((o) => !o.ok);
      nameEdit(`${scad.file}: ${name} = ${JSON.stringify(value)}.`);
      await commitSetupChange(project, bad.length ? { warn: `not planned until picked again: ${bad.map((o) => `${o.op} (${o.error})`).join("; ")}` } : null, null);
      scadShown();
    } catch (e) {
      if (!mine() || run.ctl.signal.aborted) return;
      // (the part as it was stays; the fields keep what was asked for)
      run.error = e.message || String(e);
      run.ctl.abort(e);
      state.partLook = null;
      window.__marcam.drawModel?.();
      scadShown();
    } finally {
      // (undone or opened over meanwhile: nothing left of it)
      // (a look still being made is stopped)
      run.ctl?.abort(new Error("done"));
      if (scadRuns.get(file) === run && !run.error) {
        scadRuns.delete(file);
        if (state.partLook?.file === file) {
          state.partLook = null;
          window.__marcam.drawModel?.();
        }
        scadShown();
      }
    }
  }

  // ------------------------------------------------------------ SolidCraft parts (solidcraft.js)
  /** What part file `file` was built from, when that is a SolidCraft design: { file, bytes,
   *  params, configurations, configuration, values, built }, else null. */
  function scOf(file) {
    if (!file) return null;
    if (isExtra(state, file)) return state.extraMeshes.get(file).sc || null;
    return state.meshSource?.name === file ? state.meshSource.sc || null : null;
  }
  /** The builds going on, by part file: { sc, values, configuration, t0, error }. */
  const scRuns = new Map();
  const scState = (file) => {
    const run = scRuns.get(file);
    return run && run.sc === scOf(file) ? run : null;
  };
  const scShown = () => window.__marcam.tree?.scState?.();
  /** Part `file`'s values and configuration row as asked for: what the fields show. */
  function scAsked(file) {
    const sc = scOf(file), run = scRuns.get(file);
    if (run && run.sc === sc) return { values: run.values, configuration: run.configuration };
    return { values: sc?.values || {}, configuration: sc?.configuration ?? null };
  }

  /**
   * A parameter of a SolidCraft part changed (`change`: { name, value } typed or scrubbed; {
   * configuration } a row picked, its values taken; { reset: true } the file's own values): the
   * part built again in the background (the latest values win) and put in place of the old one,
   * which stays until then, as Replace model does: placement, setups and operations kept, picks
   * found again (by their faces' SolidCraft names first). A value SolidCraft cannot build is said
   * in red; the part stays as it was.
   */
  async function setSc(file, change) {
    const sc = scOf(file);
    if (!sc) return;
    const asked = scAsked(file);
    let values = { ...asked.values }, configuration = asked.configuration;
    if (change.reset) {
      values = {};
      configuration = sc.active && sc.configurations.some((c) => c.name === sc.active) ? sc.active : null;
    } else if ("configuration" in change) {
      configuration = change.configuration || null;
      // (a row's values are its own: what was typed over the last row goes)
      values = {};
    } else values[change.name] = change.value;
    const mod = await import("./solidcraft.js");
    // (a row picked: its values shown in the fields)
    const row = configuration && sc.configurations.find((c) => c.name === configuration);
    const base = row ? { ...row.values } : {};
    const shownValues = change.reset || "configuration" in change ? base : values;
    const label = change.reset ? `${sc.file}: values reset.` : "configuration" in change ? `${sc.file}: configuration ${configuration ?? "none"}.` : `${sc.file}: ${change.name} = ${change.value}.`;
    const same = JSON.stringify(mod.changedValues(sc.params, shownValues)) === JSON.stringify(mod.changedValues(sc.params, sc.values)) && configuration === (sc.configuration ?? null);
    if (same) {
      scRuns.delete(file);
      return scShown();
    }
    const run = { sc, values: shownValues, configuration, t0: performance.now(), error: "", detail: null };
    scRuns.set(file, run);
    scShown();
    const mine = () => scRuns.get(file) === run && scOf(file) === sc;
    try {
      const r = await mod.scBuild(sc, shownValues, { configuration });
      if (!mine()) return;
      const next = { ...sc, values: mod.changedValues(sc.params, shownValues), configuration, built: mod.slim(r.info) };
      const bytes = r.stl;
      const names = { face_names: r.info.face_names, inferred: r.info.inferred };
      let doc = readJob();
      if (doc.schema_version !== "0.2") doc = (await engine("checkProject", doc)).result.project;
      const set = Object.entries(next.values).map(([k, v]) => `${k}=${v}`).concat(configuration ? [`[${configuration}]`] : []).join(", ");
      const named = set ? `${sc.file} (${set})` : sc.file;
      const m = doc.models?.find((x) => x.kind === "mesh" && x.file === file);
      const stocks = doc.setups?.filter((x) => x.stock?.shape === "file" && x.stock.file === file) || [];
      if (!m && stocks.length) {
        const before = $("job").value;
        for (const x of stocks) x.stock.name = named;
        scRuns.delete(file);
        checkpoint();
        state.extraMeshes = new Map(state.extraMeshes).set(file, { ...state.extraMeshes.get(file), bytes, sc: next });
        state.meshesGen++;
        await commitSetupChange(doc, null, { label, job: before });
        scShown();
        return;
      }
      if (!m) return;
      const { result } = await engine("replaceModel", doc, { model: m.id, file, names }, bytes);
      if (!mine()) return;
      // (edited meanwhile: its picks are found again on the project as it is now)
      const now = readJob();
      const res = JSON.stringify(now) === JSON.stringify(doc) ? result : (await engine("replaceModel", now, { model: m.id, file, names }, bytes)).result;
      if (!mine()) return;
      const project = res.project;
      // (the values in the model's name: the project's text tells one part from the other, so
      // Undo and the planning see the change)
      for (const x of project.models) if (x.file === file) {
        x.name = named;
        x.solidcraft = mod.projectEntry(file, next);
      }
      scRuns.delete(file);
      checkpoint();
      if (isExtra(state, file)) {
        state.extraMeshes = new Map(state.extraMeshes).set(file, { ...state.extraMeshes.get(file), bytes, sc: next });
        state.meshesGen++;
      } else setMesh(bytes, `${sc.file} (${partSummary({ tris: parseStl(bytes).tris, sc: next })})`, { name: file, bytes, sc: next }, file);
      const bad = res.operations.filter((o) => !o.ok);
      const byShape = res.operations.filter((o) => o.ok && o.by_shape?.length);
      nameEdit(label);
      const warn = [
        bad.length ? `not planned until picked again: ${bad.map((o) => `${o.op} (${o.error})`).join("; ")}` : "",
        byShape.length ? `found again by shape (their faces' names are gone): ${byShape.map((o) => `${o.op} (${o.by_shape.join(", ")})`).join("; ")}` : "",
      ].filter(Boolean).join("; ");
      await commitSetupChange(project, warn ? { warn } : null, null);
      scShown();
    } catch (e) {
      if (!mine() || e.message === "superseded") return;
      // (the part as it was stays; the fields keep what was asked for)
      run.error = e.message || String(e);
      run.detail = e.detail || null;
      scShown();
    } finally {
      if (scRuns.get(file) === run && !run.error) {
        scRuns.delete(file);
        scShown();
      }
    }
  }

  /** (Mar) Setup `id` continuing from the setup before (`carry`: its cut result, the part with
   *  it) or independent (`own`: its own stock fitted round its own part where it now sits).
   *  One edit; planned again. */
  async function setSource(id, how, tries = 0) {
    const no = state.projectNo;
    let doc;
    try {
      doc = readJob();
    } catch (e) {
      return showError(e.message);
    }
    if (doc.schema_version !== "0.2") doc = (await engine("checkProject", doc)).result.project;
    const s = doc.setups.find((x) => x.id === id);
    const at = doc.setups.indexOf(s);
    if (!s || at < 1) return;
    const before = $("job").value;
    if (how === "carry") {
      if (s.stock?.shape === "from_previous") return;
      s.stock = { shape: "from_previous" };
    } else {
      if (s.stock?.shape !== "from_previous") return;
      // its own part: the model it had (or the setup before's), placed as it is drawn now
      let m = doc.models.find((x) => s.part.includes(x.id) && x.kind === "mesh");
      if (!m) {
        const pm = doc.models.find((x) => doc.setups[at - 1].part.includes(x.id) && x.kind === "mesh");
        if (pm) {
          m = { ...structuredClone(pm), id: `${s.id}_part` };
          doc.models = doc.models.filter((x) => x.id !== m.id).concat(m);
          s.part = [m.id];
        }
      }
      const bytes = m && window.__marcam.meshFor(m.file);
      const kind = kindOf(s) === "vise" || s.kind === "vise" ? "vise" : "rotary";
      s.stock = kind === "vise" ? { shape: "box", min: [0, 0, -20], max: [60, 40, 0] } : { shape: "cylinder", radius: 12.5, length: 60 };
      if (bytes) {
        const { fitStock } = await import("./stockpane.js");
        // (an STL's triangles, or a relief from an image as the engine makes it)
        const tris = await trisFor(doc, m);
        // (the project changed while the relief was made, another edit of the person's landing: made
        // again on the project as it is then, as the setup's form is; another project opened: not.
        // It was dropped, the select back on "continues" with no word)
        if (tris === CHANGED) return state.projectNo === no && tries < 5 ? setSource(id, how, tries + 1) : undefined;
        fitStock(doc, s, tris, kind === "vise" ? 2 : 0.5);
      }
    }
    await commitSetupChange(doc, { removed: [], added: [] }, { label: `Setup "${s.name || s.id}": ${how === "carry" ? "continues from the setup before" : "independent"}.`, job: before });
  }

  return { changed, clean, mayDiscard, newProject, openParsed, openText, openBundle, openFile, save, importMesh, replaceModel, importStockFile, scadOf, scadState, scadValues, setScad, scOf, scState, scAsked, setSc, editSetup, materialFor, saidMaterial, hostSetup, hideSetupForm: () => dialog.hide(), addSetup, scalePart, modelTris, setSource, undo, redo, dropUndo, keepUndo, nameEdit, resetHistory, meshSet, history: h, dialog, state: p, settings };
}
