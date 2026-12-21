// How a re-made setup treats a kept operation (web/opkeep.js): only the fields still at the old
// default take the new one; typed values stay; File in inches scales typed positions and part
// lengths (not the tool's or the cut's). No browser.
import assert from "node:assert/strict";
import { close, mergeDefaults, scaleTyped, typedBlockCoords } from "../opkeep.js";

let n = 0;
const t = (name, f) => {
  f();
  n++;
  console.log(`ok ${name}`);
};

t("close: numbers within 1e-9 relative, lists and objects field by field", () => {
  assert.ok(close(1, 1 + 1e-12));
  assert.ok(!close(1, 1.001));
  assert.ok(close([1, [2, 3]], [1, [2, 3 + 1e-12]]));
  assert.ok(!close([1, 2], [1, 2, 3]));
  assert.ok(close({ a: 1 }, { a: 1 }));
  assert.ok(!close("a", "b"));
});

t("untouched defaults follow the new size; typed, picked and non-default fields stay", () => {
  const oldDef = { top: 0, depth: 3, stepover: 0.5, rect: [0, 0, 10, 10], x_range: [0, 50] };
  const newDef = { top: 4, depth: 5, stepover: 0.5, rect: [1, 1, 11, 11], x_range: [0, 60], pocket_extra: 1 };
  const op = { id: "op1", type: "pocket", top: -5, depth: 3, stepover: 0.5, rect: [2, 2, 4, 4], x_range: [0, 50], feed: 123 };
  const { op: m, taken } = mergeDefaults(op, oldDef, newDef);
  assert.equal(m.top, -5, "a pick-set top stays");
  assert.equal(m.depth, 5, "an untouched depth follows");
  assert.deepEqual(m.rect, [2, 2, 4, 4], "a typed rect stays");
  assert.deepEqual(m.x_range, [0, 60], "an untouched range follows");
  assert.equal(m.feed, 123, "a field that is no default stays");
  assert.equal(m.pocket_extra, 1, "a field the operation lacks is given");
  assert.deepEqual([...taken].sort(), ["depth", "pocket_extra", "stepover", "x_range"]);
});

t("a field only the old defaults had goes with it when untouched, stays when typed", () => {
  const oldDef = { bottom: -6, step_down: 1 };
  const newDef = { step_down: 1 };
  const a = mergeDefaults({ bottom: -6, step_down: 1 }, oldDef, newDef);
  assert.ok(!("bottom" in a.op) && a.taken.has("bottom"));
  const b = mergeDefaults({ bottom: -2, step_down: 1 }, oldDef, newDef);
  assert.equal(b.op.bottom, -2);
});

t("a typed drill depth stays when the block's height changes", () => {
  const { op } = mergeDefaults({ type: "drill", depth: 6 }, { depth: 5 }, { depth: 7.5 });
  assert.equal(op.depth, 6);
});

t("scaleTyped: positions through the part's frame, the part's lengths times k, the tool's values not", () => {
  const k = 25.4;
  const op = { type: "pocket", rect: [2, 3, 4, 7], depth: 3, top: -2, stepover: 0.5, step_down: 1, points: [[1, 1]], x_range: [0, 10], a_range: [0, 180] };
  const done = scaleTyped(op, new Set(["top"]), k, [1, 2, 0], [5, 6, 0]);
  assert.deepEqual(op.rect, [k * 1 + 5, k * 1 + 6, k * 3 + 5, k * 5 + 6].map((v) => Math.round(v * 1e6) / 1e6));
  assert.equal(op.depth, 76.2);
  assert.equal(op.top, -2, "a taken (fresh) field is left");
  assert.equal(op.stepover, 0.5);
  assert.equal(op.step_down, 1);
  assert.deepEqual(op.a_range, [0, 180]);
  assert.deepEqual(op.x_range, [k * -1 + 5, k * 9 + 5].map((v) => Math.round(v * 1e6) / 1e6));
  assert.deepEqual(op.points, [[5, Math.round((6 - k) * 1e6) / 1e6]]);
  assert.ok(done.has("rect") && done.has("depth") && !done.has("stepover"));
});

t("scaleTyped: holes' diameter, a radial edge, a bar's parting top", () => {
  const op = { type: "chamfer", holes: [[1, 1, 4]] };
  scaleTyped(op, new Set(), 2, [0, 0, 0], [0, 0, 0]);
  assert.deepEqual(op.holes, [[2, 2, 8]]);
  const p = { type: "parting", x: 10, top: 5, stop_radius: 1 };
  scaleTyped(p, new Set(), 2, [3, 0, 0], [0, 0, 7], true);
  assert.deepEqual([p.x, p.top, p.stop_radius], [14, 10, 2]);
  const f = { type: "flank_chamfer", edge: [10, 4] };
  scaleTyped(f, new Set(), 2, [1, 0, 0], [0, 0, 0], true);
  assert.deepEqual(f.edge, [18, 8]);
});

t("typedBlockCoords: typed positions only, none for a picked or fresh field", () => {
  assert.deepEqual(typedBlockCoords({ points: [[1, 1]], rect: [0, 0, 1, 1] }, new Set(["rect"])), ["points"]);
  assert.deepEqual(typedBlockCoords({ points: [[1, 1]], picks: [{}] }, new Set()), []);
});

t("scaleTyped: a depth scales where it is a feature's length (pocket), not where it is a cut amount (face, engrave, deburr, trace)", () => {
  const k = 25.4, z = [0, 0, 0];
  const pocket = { type: "pocket", depth: 3 };
  scaleTyped(pocket, new Set(), k, z, z);
  assert.equal(pocket.depth, 76.2);
  for (const type of ["drill", "bore", "thread_mill", "contour", "probe_feature"]) {
    const o = { type, depth: 2 };
    scaleTyped(o, new Set(), k, z, z);
    assert.equal(o.depth, 50.8, type);
  }
  for (const type of ["face", "engrave", "rotary_deburr", "trace", "vcarve"]) {
    const o = { type, depth: 0.5, max_depth: 1 };
    scaleTyped(o, new Set(), k, z, z);
    assert.equal(o.depth, 0.5, type);
    assert.equal(o.max_depth, 1, type);
  }
});

t("scaleTyped: min_radius, a trace's Z, picked regions; not wall_height", () => {
  const f = { type: "rotary_flowline", min_radius: 2, wall_height: 1 };
  scaleTyped(f, new Set(), 2, [0, 0, 0], [0, 0, 0], true);
  assert.deepEqual([f.min_radius, f.wall_height], [4, 1]);
  const tr = { type: "trace", paths: [[[1, 2, -3]]] };
  scaleTyped(tr, new Set(), 2, [0, 0, 0], [1, 1, 1]);
  assert.deepEqual(tr.paths, [[[3, 5, -5]]]);
  const p = { type: "pocket", regions: [{ paths: [[[1, 1], [2, 2]]], top: -1, depth: 3, follow_floor: true }] };
  scaleTyped(p, new Set(), 2, [0, 0, 0], [0, 0, 0]);
  assert.deepEqual(p.regions, [{ paths: [[[2, 2], [4, 4]]], top: -2, depth: 6, follow_floor: true }]);
});

console.log(`${n} passed`);
