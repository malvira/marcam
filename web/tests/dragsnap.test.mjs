// The handles' snap rule (web/dragsnap.js dragSnap), as the operations' limit handles use it (a
// facing's X and Y area and depth among them): 0.1 mm steps, Shift fine (0.01 mm, a tenth of the
// travel), no jump when Shift is pressed or let go mid-drag; a depth dragged by its bottom. The same
// cases as the stock's size handles' (web/tests/stockgizmo.test.mjs: stockDragSize is this rule). No browser.
import assert from "node:assert/strict";
import { dragSnap } from "../dragsnap.js";

let n = 0;
const t = (name, f) => {
  f();
  n++;
  console.log(`ok ${name}`);
};
const drag = (from, k = 1, t0 = 0) => ({ from, t0, k, value: null, fine: false, at: t0 });
const step = (dr, at, fine = false, min) => (dr.value = dragSnap(dr, at, fine, min));
const tenth = (x) => Math.abs(x * 10 - Math.round(x * 10)) < 1e-9;
const hundredth = (x) => Math.abs(x * 100 - Math.round(x * 100)) < 1e-9;

t("snaps the value, not the travel: a value off the grid lands on a 0.1 multiple", () => {
  const dr = drag(50.37);
  assert.equal(step(dr, 0.01), 50.4);
  assert.equal(step(dr, 1.234), 51.6);
  for (let i = 0; i < 200; i++) assert.ok(tenth(step(dr, i * 0.0731)), `${dr.value}`);
});

t("negative coordinates (an area's X start left of zero) snap the same, never -0", () => {
  const dr = drag(-3.33);
  assert.equal(step(dr, 0.02), -3.3);
  assert.equal(step(dr, -2.71), -6);
  assert.ok(Object.is(step(dr, 3.33), 0));
});

t("a depth dragged by its bottom: k = -1, down grows it; never below its min", () => {
  const dr = drag(1, -1);
  assert.equal(step(dr, -0.43, false, 0.01), 1.4);
  assert.equal(step(dr, 2, false, 0.01), 0.01);
});

t("Shift: 0.01 mm steps and a tenth of the travel", () => {
  const dr = drag(50, 1, 0);
  dr.fine = true;
  assert.equal(step(dr, 1, true), 50.1);
  assert.equal(step(dr, 1.37, true), 50.14);
  for (let i = 0; i < 200; i++) assert.ok(hundredth(step(dr, i * 0.0731, true)), `${dr.value}`);
  const c = drag(50);
  assert.equal(step(c, 1.37), 51.4);
});

t("Shift pressed mid-drag: no jump, the drag goes on from the value shown", () => {
  const dr = drag(50);
  assert.equal(step(dr, 3.04), 53);
  assert.equal(step(dr, 3.04, true), 53);
  assert.equal(step(dr, 4.04, true), 53.1);
  assert.equal(step(dr, 4.27, true), 53.12);
});

t("Shift let go mid-drag: back to 0.1 mm from the fine value, no jump past the nearest step", () => {
  const dr = drag(50);
  step(dr, 2);
  step(dr, 3.27, true);
  assert.equal(dr.value, 52.13);
  const v = step(dr, 3.27, false);
  assert.ok(Math.abs(v - 52.13) <= 0.05 + 1e-9 && tenth(v), `${v}`);
  assert.equal(step(dr, 4.27), 53.1);
});

t("the value shown set by the caller (a snap of its own, a part's end) is where Shift starts from", () => {
  const dr = drag(10);
  step(dr, 2.04);
  dr.value = 12.35; // (held at an end by the caller)
  assert.equal(step(dr, 2.04, true), 12.35);
  assert.equal(step(dr, 3.04, true), 12.45);
});

t("raw: the value unsnapped", () => {
  const dr = drag(5);
  step(dr, 0.234);
  assert.ok(Math.abs(dr.raw - 5.234) < 1e-12);
});

console.log(`${n} handle snap checks passed`);
