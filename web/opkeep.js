// (Mar, 2026-12-21: "Only untouched defaults re-derive: typed, dragged and picked values stay; fields
// you never changed follow the new size; File in inches also scales typed coordinates by 25.4")
// How a setup made again (File in inches, a Setup details edit, an imported part, a new setup) treats
// the operations it keeps: pure functions, no page needed (see web/tests/opkeep.test.mjs).

/** Fields applySetup worked out again or scaled, by operation: carryTyped (follow.js) leaves them
 *  alone, they are already where the part is now. */
export const handled = new WeakMap();

/** `a` and `b` the same value: numbers within a relative 1e-9 (as the engine's set_material's
 *  `close`), arrays and objects field by field, anything else equal. */
export function close(a, b) {
  if (typeof a === "number" && typeof b === "number") return Math.abs(a - b) <= 1e-9 * Math.max(Math.abs(a), 1);
  if (Array.isArray(a) || Array.isArray(b)) return Array.isArray(a) && Array.isArray(b) && a.length === b.length && a.every((v, i) => close(v, b[i]));
  if (a && b && typeof a === "object" && typeof b === "object") {
    const ka = Object.keys(a), kb = Object.keys(b);
    return ka.length === kb.length && ka.every((k) => k in b && close(a[k], b[k]));
  }
  return a === b;
}

/**
 * `op` with its untouched defaults worked out again: every field the engine's defaults give where
 * the operation still has the old default's value takes the new default; every other field (typed,
 * dragged, picked, or not a default at all) stays. Fields the operation lacks are given. Returns
 * { op, taken } (taken: the fields that took the new default).
 */
export function mergeDefaults(op, oldDef, newDef) {
  const out = { ...newDef, ...op };
  const taken = new Set();
  for (const [k, v] of Object.entries(newDef)) {
    if (k === "tool") continue;
    if (!(k in op)) {
      taken.add(k);
      continue;
    }
    if (oldDef && k in oldDef && close(op[k], oldDef[k])) {
      out[k] = v;
      taken.add(k);
    }
  }
  // (a field the old defaults had and the new ones do not (the engine adds some only when they matter, an outline's bottom when the tool
  // reaches past the block): still the old default, it goes with it)
  for (const [f, v] of Object.entries(oldDef || {})) {
    if (f !== "tool" && !(f in newDef) && f in op && close(op[f], v)) {
      delete out[f];
      taken.add(f);
    }
  }
  return { op: out, taken };
}

/** The fields that are a position on the block (typed for a block in a vise, they mean nothing on
 *  a bar): put in error when kept across a vise <-> rotary change. */
export const BLOCK_COORDS = ["top", "floor", "bottom", "points", "holes", "path", "paths", "rect", "y_range", "text_at", "x", "y"];

/** The kept operation's typed block coordinates (not taken from the new defaults), or []. */
export function typedBlockCoords(op, taken) {
  if (Array.isArray(op.picks) && op.picks.length) return [];
  return BLOCK_COORDS.filter((k) => k in op && !taken.has(k));
}

export const BLOCK_ERROR = "Its coordinates (points, outline, rectangle, Y range or Z levels) were typed for the other kind of setup (a block in a vise, or a bar) and mean nothing here: set them again, or pick what it works on";

// ---- File in inches (or any scale): what is scaled, and how
// Positions (mapped through the part's frame: a point on the part stays on it): X, Y, Z of the
// world. Lengths of the part's own features (x k). Not scaled: what belongs to the tool, the cut or
// the machine (stepover, step down, feeds, pitch, leave, lead-ins, ramps, passes, counts, tab
// widths, chamfer and groove widths, angles, a_range).
const X_FIELDS = ["x", "x_start", "x_end"];
const Y_FIELDS = ["y"];
const Z_FIELDS = ["top", "floor", "bottom"];
const LENGTHS = ["text_height", "stop_radius", "diameter", "height", "min_radius"];
// (depth is a feature's length in these: a pocket's, a hole's, a contour's; in a face, an engraving, a deburr or a trace it is how much is
// taken off, a cut amount, and stays)
const DEPTH_TYPES = new Set(["pocket", "drill", "bore", "thread_mill", "contour", "probe_feature"]);
const AXIAL_RADIAL = ["body_back", "body_front", "edge"];
const RADIAL_TOP = new Set(["parting", "engrave", "vcarve"]);
/** Every field scaleTyped may change. */
export const SCALED_FIELDS = ["x_range", "y_range", ...X_FIELDS, ...Y_FIELDS, ...Z_FIELDS, ...LENGTHS, "points", "path", "text_at", "paths", "holes", "rect", ...AXIAL_RADIAL, "width", "regions", "depth"];

/**
 * The typed fields of `op` (those not in `taken`) scaled by `k`: positions where the same place on
 * the part is now (world = k * (world - t0) + t1, t0 and t1 the part's translation before and
 * after), the part's own lengths times k. On a bar (`radial`) the radius of a parting, engraving
 * or vcarving surface (top) is a length. Changed in place; returns the fields changed.
 */
export function scaleTyped(op, taken, k, t0, t1, radial = false) {
  const X = (v) => k * (v - t0[0]) + t1[0];
  const Y = (v) => k * (v - t0[1]) + t1[1];
  const Z = (v) => k * (v - t0[2]) + t1[2];
  const num = (v) => typeof v === "number";
  const done = new Set();
  const set = (f, v) => {
    op[f] = v;
    done.add(f);
  };
  // (a trace's points carry their Z: [x, y, z])
  const pt = (q) => (op.type === "trace" && Array.isArray(q) && q.length >= 3 && q.every(num) ? [X(q[0]), Y(q[1]), Z(q[2]), ...q.slice(3)] : pt2(q));
  const pt2 = (q) => (Array.isArray(q) && q.length >= 2 && num(q[0]) && num(q[1]) ? [X(q[0]), Y(q[1]), ...q.slice(2)] : q);
  const ok = (f) => f in op && !taken.has(f) && op[f] != null;
  if (ok("x_range") && Array.isArray(op.x_range)) set("x_range", op.x_range.map((v) => (num(v) ? X(v) : v)));
  if (ok("y_range") && Array.isArray(op.y_range)) set("y_range", op.y_range.map((v) => (num(v) ? Y(v) : v)));
  for (const f of X_FIELDS) if (ok(f) && num(op[f])) set(f, X(op[f]));
  for (const f of Y_FIELDS) if (ok(f) && num(op[f])) set(f, Y(op[f]));
  for (const f of Z_FIELDS) if (ok(f) && num(op[f])) set(f, f === "top" && radial && RADIAL_TOP.has(op.type) ? k * op[f] : Z(op[f]));
  if (DEPTH_TYPES.has(op.type) && ok("depth") && num(op.depth)) set("depth", k * op.depth);
  // (picked features worked in turn: each its outline, top and depth)
  if (ok("regions") && Array.isArray(op.regions))
    set("regions", op.regions.map((r) => (r && typeof r === "object" ? { ...r, ...(Array.isArray(r.paths) ? { paths: r.paths.map((p) => (Array.isArray(p) ? p.map(pt) : p)) } : {}), ...(Array.isArray(r.path) ? { path: r.path.map(pt) } : {}), ...(num(r.top) ? { top: Z(r.top) } : {}), ...(num(r.depth) ? { depth: k * r.depth } : {}) } : r)));
  for (const f of LENGTHS) if (ok(f) && num(op[f])) set(f, k * op[f]);
  if (op.type === "probe_feature" && ok("width") && num(op.width)) set("width", k * op.width);
  if (ok("text_at") && Array.isArray(op.text_at)) set("text_at", pt(op.text_at));
  for (const f of ["points", "path"]) if (ok(f) && Array.isArray(op[f])) set(f, op[f].map(pt));
  if (ok("paths") && Array.isArray(op.paths)) set("paths", op.paths.map((p) => (Array.isArray(p) ? p.map(pt) : p)));
  // (holes: [x, y, diameter])
  if (ok("holes") && Array.isArray(op.holes)) set("holes", op.holes.map((q) => (Array.isArray(q) && q.length >= 3 && q.every(num) ? [X(q[0]), Y(q[1]), k * q[2]] : pt(q))));
  if (ok("rect") && Array.isArray(op.rect) && op.rect.length === 4 && op.rect.every(num)) set("rect", [X(op.rect[0]), Y(op.rect[1]), X(op.rect[2]), Y(op.rect[3])]);
  for (const f of AXIAL_RADIAL) if (ok(f) && Array.isArray(op[f]) && op[f].length === 2 && op[f].every(num)) set(f, [X(op[f][0]), k * op[f][1]]);
  // (rounded as the engine's defaults are: no 1e-14 tails)
  const r = (v) => (typeof v === "number" ? Math.round(v * 1e6) / 1e6 : Array.isArray(v) ? v.map(r) : v);
  for (const f of done) op[f] = r(op[f]);
  return done;
}
