// (Mar: the finish test's operations all to be picked again after the stock was resized and the
// part turned) the operations with coordinates of their own (typed, or a finish test's cells: a box
// in X and Y, points, outlines), no picks, follow the part in a vise when it is moved or turned about
// Z; turned about X or Y, what was a box seen from above is not one any more: they are put in
// error, saying so, never guessed. (Picked operations: the engine's picksMoved, see app.js.)
import { apply, matOf, mul } from "./handles.js";
import { kindOf } from "./project.js";
import { handled } from "./opkeep.js";
import { carriedFrom, meshModelOf } from "./stockpane.js";

const r3 = (x) => Math.round(x * 1000) / 1000;
const T = (m) => [0, 1, 2].map((i) => [0, 1, 2].map((j) => m[j][i]));

/** Where setup `s`'s part is in `doc`: its rotation matrix and translation (null: no model of
 *  its own, a carried piece). */
function placement(doc, s) {
  if (carriedFrom(doc, s)) return null;
  const m = meshModelOf(doc, s);
  if (!m) return null;
  return { R: matOf(m.rotate), t: m.translate || [0, 0, 0] };
}

/** In a vise: setup `s`'s operations without picks moved with its part from `before` to how it
 *  is in `after` (changed in place). Returns how many were put in error. */
export function carryTyped(before, after, s) {
  if (kindOf(s) !== "vise") return 0;
  const b = before.setups.find((x) => x.id === s.id);
  const p0 = placement(before, b), p1 = placement(after, s);
  if (!p0 || !p1) return 0;
  // (Mar #30: the part scaled about its middle: the operations' own coordinates stay where they
  // are, on the stock; picked ones are found again on it)
  if (JSON.stringify(meshModelOf(before, b)?.scale ?? null) !== JSON.stringify(meshModelOf(after, s)?.scale ?? null)) return 0;
  // x_after = D (x_before - t0) + t1, D = R1 R0^T
  const D = mul(p1.R, T(p0.R));
  const at = (q) => {
    const v = apply(D, [q[0] - p0.t[0], q[1] - p0.t[1], (q[2] ?? 0) - p0.t[2]]);
    return [v[0] + p1.t[0], v[1] + p1.t[1], v[2] + p1.t[2]];
  };
  const still = D.every((row, i) => row.every((v, j) => Math.abs(v - (i === j ? 1 : 0)) < 1e-9));
  // (turned about Z only, or not at all: Z stays Z)
  const flat = Math.abs(D[2][2] - 1) < 1e-9;
  let errors = 0;
  for (const o of s.operations || []) {
    if (o.type === "custom" || o.type === "import_nc") continue;
    // (picked: its points and outlines the engine works out again from the picks; its X and Y
    // ranges, its box, move here. Mar's finish test after Fit to part: each cell's box left where
    // the block had been, its faces out of it, "the area is smaller than the tool")
    const picked = Array.isArray(o.picks) && o.picks.length > 0;
    // (a re-made setup, see applySetup: the fields it worked out again or scaled are where the part is now already)
    const done = handled.get(o) || new Set();
    const K = (k) => Array.isArray(o[k]) && !done.has(k);
    const has = (picked ? ["x_range", "y_range"] : ["x_range", "y_range", "points", "holes", "path", "paths", "rect"]).some(K);
    if (!has) continue;
    if (still && at([0, 0, 0]).every((v) => Math.abs(v) < 1e-9)) continue;
    if (!flat && picked) {
      // (turned about X or Y: the picks say where it cuts, its box the whole block)
      const st = s.stock;
      if (st?.shape === "box" && K("x_range") && K("y_range")) {
        o.x_range = [st.min[0], st.max[0]];
        o.y_range = [st.min[1], st.max[1]];
      }
      continue;
    }
    if (!flat) {
      o.error = "Its coordinates (X and Y ranges, points or outline) cannot follow the part turned about X or Y: set them again, or pick what it works on";
      errors++;
      continue;
    }
    const xy = (q) => (Array.isArray(q) && q.length >= 2 && q.every((v) => typeof v === "number") ? (([x, y]) => [r3(x), r3(y), ...q.slice(2)])(at([q[0], q[1], 0])) : q);
    const list = (a) => (Array.isArray(a) ? a.map(xy) : a);
    if (K("x_range") && K("y_range") && o.x_range.length === 2 && o.y_range.length === 2) {
      // (a box: its corners where they are now, and the box round them)
      const c = [[o.x_range[0], o.y_range[0]], [o.x_range[1], o.y_range[0]], [o.x_range[0], o.y_range[1]], [o.x_range[1], o.y_range[1]]].map((q) => at([q[0], q[1], 0]));
      o.x_range = [r3(Math.min(...c.map((q) => q[0]))), r3(Math.max(...c.map((q) => q[0])))];
      o.y_range = [r3(Math.min(...c.map((q) => q[1]))), r3(Math.max(...c.map((q) => q[1])))];
    } else if (K("x_range") || K("y_range")) {
      // (a range on one axis only: moved along it when the turn keeps the axes; else in error)
      const keeps = Math.abs(Math.abs(D[0][0]) - 1) < 1e-9;
      if (!keeps) {
        o.error = "Its X or Y range cannot follow the part turned a quarter turn: set it again";
        errors++;
        continue;
      }
      const o0 = at([0, 0, 0]);
      if (K("x_range")) o.x_range = o.x_range.map((v) => r3(D[0][0] * v + o0[0])).sort((a, b) => a - b);
      if (K("y_range")) o.y_range = o.y_range.map((v) => r3(D[1][1] * v + o0[1])).sort((a, b) => a - b);
    }
    if (picked) continue;
    for (const k of ["points", "holes", "path"]) if (K(k)) o[k] = list(o[k]);
    if (K("paths")) o.paths = o.paths.map(list);
    if (K("rect") && o.rect.length === 4) {
      const a = at([o.rect[0], o.rect[1], 0]), b2 = at([o.rect[2], o.rect[3], 0]);
      o.rect = [r3(Math.min(a[0], b2[0])), r3(Math.min(a[1], b2[1])), r3(Math.max(a[0], b2[0])), r3(Math.max(a[1], b2[1]))];
    }
  }
  return errors;
}
