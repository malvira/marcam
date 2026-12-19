// (Mar: "changing stock size with handles should have snaps, maybe 0.1mm and shift goes to fine
// adjust") The one snap rule for a length dragged with a handle in the 3D view: the value snaps to
// 0.1 mm; Shift held, to 0.01 mm with the pointer's travel counted a tenth as far. Snapped on the
// value, not the travel, and started again from where it is when Shift goes down or up, so it
// never jumps. Used by the operations' limit handles (rangegizmo.js: a facing's X and Y area and
// depth among them) and the stock's size handles (stockgizmo.js stockDragSize, never below 0.1).

export const STEP = 0.1;
export const FINE_STEP = 0.01;
export const FINE_TRAVEL = 0.1;

const r2 = (x) => Math.round(x * 100) / 100;

/** The value a handle's drag gives. `dr` is the drag: `from` the value where the pointer was at
 *  `t0` along the handle's line, `k` how much the value grows per mm the handle moves (1; -1 for a
 *  depth dragged by its bottom; 2 for a size growing about its middle). `t` is where the pointer
 *  is now along the line, `fine` whether Shift is held. When `fine` changes the drag starts again
 *  from where it is (`dr.at`, the last pointer place, and `dr.value`, the value shown), so the
 *  value never jumps: `dr` is updated (at, fine, raw, and on a change from and t0). `min`: never
 *  below it. `step` and `fineStep`: the grid (mm; a turn: degrees, 1 and 0.1, see stockgizmo.js stockDragAngle). Sets `dr.raw`, the value unsnapped (for snaps of a handle's own, as a part's end). */
export function dragSnap(dr, t, fine, min = -Infinity, step = STEP, fineStep = FINE_STEP) {
  if (dr.fine != null && dr.fine !== fine) {
    dr.from = dr.value ?? dr.from;
    dr.t0 = dr.at ?? dr.t0;
  }
  dr.fine = fine;
  dr.at = t;
  const q = fine ? fineStep : step;
  const raw = dr.from + (dr.k ?? 1) * (t - dr.t0) * (fine ? FINE_TRAVEL : 1);
  dr.raw = raw;
  const v = r2(Math.max(min, Math.round(raw / q) * q));
  return v === 0 ? 0 : v;
}
