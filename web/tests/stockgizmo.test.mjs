// The stock's size handles' snaps (web/stockgizmo.js stockDragSize): 0.1 mm steps, Shift fine
// (0.01 mm, a tenth of the travel), no jump when Shift is pressed or let go mid-drag. No browser.
import assert from "node:assert/strict";
import { stockDragSize } from "../stockgizmo.js";

let n = 0;
const t = (name, f) => {
  f();
  n++;
  console.log(`ok ${name}`);
};
const drag = (from, k = 1, t0 = 0) => ({ from, t0, k, value: null, fine: false, at: t0 });
const step = (dr, at, fine = false) => (dr.value = stockDragSize(dr, at, fine));
const tenth = (x) => Math.abs(x * 10 - Math.round(x * 10)) < 1e-9;
const hundredth = (x) => Math.abs(x * 100 - Math.round(x * 100)) < 1e-9;

t("snaps the size, not the travel: a size off the grid lands on a 0.1 multiple", () => {
  const dr = drag(50.37);
  assert.equal(step(dr, 0.01), 50.4);
  assert.equal(step(dr, 1.234), 51.6);
  for (let i = 0; i < 200; i++) assert.ok(tenth(step(dr, i * 0.0731)), `${dr.value}`);
});

t("a block grows about its middle: k = 2, the face's travel counts twice", () => {
  const dr = drag(100, 2);
  assert.equal(step(dr, 2.52), 105);
  assert.equal(step(dr, -0.26), 99.5);
});

t("never below 0.1", () => {
  const dr = drag(3, 1);
  assert.equal(step(dr, -50), 0.1);
  assert.equal(step(dr, -50, true), 0.1);
});

t("Shift: 0.01 mm steps and a tenth of the travel", () => {
  const dr = drag(50, 1, 0);
  dr.fine = true;
  assert.equal(step(dr, 1, true), 50.1);
  assert.equal(step(dr, 1.37, true), 50.14);
  for (let i = 0; i < 200; i++) assert.ok(hundredth(step(dr, i * 0.0731, true)), `${dr.value}`);
  // the same travel without Shift goes ten times as far
  const c = drag(50);
  assert.equal(step(c, 1.37), 51.4);
});

t("Shift pressed mid-drag: no jump, the drag goes on from the size shown", () => {
  const dr = drag(50);
  assert.equal(step(dr, 3.04), 53);
  // pressed: the same pointer place gives the same size
  assert.equal(step(dr, 3.04, true), 53);
  // then 1 mm more travel is 0.1 mm
  assert.equal(step(dr, 4.04, true), 53.1);
  assert.equal(step(dr, 4.27, true), 53.12);
});

t("Shift pressed between two moves: the travel after the last move is fine", () => {
  const dr = drag(50);
  assert.equal(step(dr, 3), 53);
  assert.equal(step(dr, 4, true), 53.1);
});

t("Shift let go mid-drag: back to 0.1 mm from the fine size, no jump past the nearest step", () => {
  const dr = drag(50);
  step(dr, 2);
  step(dr, 3.27, true); // 52.13
  assert.equal(dr.value, 52.13);
  const v = step(dr, 3.27, false);
  assert.ok(Math.abs(v - 52.13) <= 0.05 + 1e-9 && tenth(v), `${v}`);
  assert.equal(step(dr, 4.27), 53.1);
});

console.log(`${n} stock handle snap checks passed`);
