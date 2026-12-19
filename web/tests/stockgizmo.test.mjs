// The stock's size handles' snaps (web/stockgizmo.js stockDragSize): 0.1 mm steps, Shift fine
// (0.01 mm, a tenth of the travel), no jump when Shift is pressed or let go mid-drag. No browser.
import assert from "node:assert/strict";
import { ringAngle, stockDragAngle, stockDragPosition, stockDragSize, unwrap } from "../stockgizmo.js";
import { applyStockField, stockHandleKinds, stockHandleMode } from "../stockpane.js";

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

// ---- (Mar: handles to translate and rotate the stock) positions and angles
const tr = (from, t0 = 0) => ({ from, t0, k: 1, value: null, fine: false, at: t0 });
const pos = (dr, at, fine = false) => (dr.value = stockDragPosition(dr, at, fine));
const ang = (dr, at, fine = false) => (dr.value = stockDragAngle(dr, at, fine));

t("a position snaps to 0.1 mm and may go negative; Shift 0.01 mm, a tenth of the travel", () => {
  const dr = tr(25.02);
  assert.equal(pos(dr, 0.01), 25);
  assert.equal(pos(dr, -40.26), -15.2);
  const f = tr(10);
  f.fine = true;
  assert.equal(pos(f, 1.37, true), 10.14);
});

t("a position: Shift mid-drag does not jump", () => {
  const dr = tr(0);
  assert.equal(pos(dr, 3.04), 3);
  assert.equal(pos(dr, 3.04, true), 3);
  assert.equal(pos(dr, 4.04, true), 3.1);
});

t("a turn snaps to 1 degree; Shift 0.1 degree and a tenth of the travel, no jump", () => {
  const dr = tr(0, 40);
  assert.equal(ang(dr, 40.4), 0);
  assert.equal(ang(dr, 52.6), 13);
  assert.equal(ang(dr, 52.6, true), 13);
  assert.equal(ang(dr, 62.6, true), 14);
  assert.equal(ang(dr, 65.5, true), 14.3);
  assert.equal(ang(dr, 65.5, false), 14);
});

t("a turn from a field off the grid lands on the grid; negative turns allowed", () => {
  const dr = tr(0.4, 10);
  assert.equal(ang(dr, -5.2), -15);
});

t("the pointer's angle about an axis: X from +Y to +Z, Y from +Z to +X, Z from +X to +Y", () => {
  // a ray straight down each axis onto the plane through c
  const near = (a, b) => assert.ok(Math.abs(a - b) < 1e-9, `${a} vs ${b}`);
  near(ringAngle([0, 5, 0], [1, 0, 0], [0, 0, 0], 0), 0);
  near(ringAngle([0, 0, 5], [1, 0, 0], [0, 0, 0], 0), 90);
  near(ringAngle([0, 0, 5], [0, 1, 0], [0, 0, 0], 1), 0);
  near(ringAngle([5, 0, 0], [0, 1, 0], [0, 0, 0], 1), 90);
  near(ringAngle([5, 0, 0], [0, 0, 1], [0, 0, 0], 2), 0);
  near(ringAngle([0, 5, 0], [0, 0, 1], [0, 0, 0], 2), 90);
  // off the axis, about a centre
  near(ringAngle([3, 4, 7], [1, 0, 0], [3, 4, 4], 0), 90);
  assert.equal(ringAngle([0, 0, 0], [0, 1, 0], [0, 0, 0], 0), null);
});

t("a turn goes on past 180 degrees (unwrap)", () => {
  assert.equal(unwrap(170, -175), 185);
  assert.equal(unwrap(-170, 175), -185);
  assert.equal(unwrap(10, 20), 20);
});

const box = { shape: "box", min: [-20, -10, -15], max: [20, 10, 0] };
const doc = (stock, kind = "vise") => ({ setups: [{ id: "s1", name: "S1", kind, stock }], models: [] });
const mid = (st) => [(st.min[0] + st.max[0]) / 2, (st.min[1] + st.max[1]) / 2, st.max[2]];

t("a block's Position fields move it whole: the size and the other axes stay", () => {
  const d = doc({ ...box, min: [...box.min], max: [...box.max] });
  const s = d.setups[0];
  assert.ok(applyStockField(d, s, "stPX", "12.5", null));
  assert.deepEqual([s.stock.min[0], s.stock.max[0]], [-7.5, 32.5]);
  assert.deepEqual([s.stock.min[1], s.stock.max[1], s.stock.min[2], s.stock.max[2]], [-10, 10, -15, 0]);
  assert.ok(applyStockField(d, s, "stPY", "-3", null));
  assert.deepEqual([s.stock.min[1], s.stock.max[1]], [-13, 7]);
  assert.ok(applyStockField(d, s, "stPZ", "4", null));
  assert.deepEqual([s.stock.min[2], s.stock.max[2]], [-11, 4]);
  assert.deepEqual(mid(s.stock), [12.5, -3, 4]);
  assert.equal(applyStockField(d, s, "stPX", "", null), null);
});

t("a block moved, then sized: it grows about its new middle; the top stays", () => {
  const d = doc({ ...box, min: [...box.min], max: [...box.max] });
  const s = d.setups[0];
  applyStockField(d, s, "stPX", "100", null);
  applyStockField(d, s, "stX", "60", null);
  assert.deepEqual([s.stock.min[0], s.stock.max[0]], [70, 130]);
});

t("which handles a stock has: a block moves and sizes, a square bar sizes and turns, a round one only sizes", () => {
  assert.deepEqual(stockHandleKinds(doc(box), doc(box).setups[0]), ["size", "move"]);
  const sq = doc({ shape: "square", side: 20, length: 50, angle: 0 }, "rotary");
  assert.deepEqual(stockHandleKinds(sq, sq.setups[0]), ["size", "turn"]);
  const rd = doc({ shape: "cylinder", radius: 10, length: 50 }, "rotary");
  assert.deepEqual(stockHandleKinds(rd, rd.setups[0]), ["size"]);
  const file = doc({ shape: "file", file: "a.stl" }, "vise");
  assert.deepEqual(stockHandleKinds(file, file.setups[0]), ["move"]);
  assert.equal(stockHandleMode(sq, sq.setups[0], "move"), "size");
  assert.equal(stockHandleMode(sq, sq.setups[0], "turn"), "turn");
  assert.equal(stockHandleMode(doc(box), doc(box).setups[0], "move"), "move");
});

t("a square bar's Turned field turns it (the Rotation ring writes it)", () => {
  const d = doc({ shape: "square", side: 20, length: 50, angle: 0 }, "rotary");
  assert.ok(applyStockField(d, d.setups[0], "stAngle", "37", null));
  assert.equal(d.setups[0].stock.angle, 37);
});

console.log(`${n} stock handle snap checks passed`);
