// Scrub fields' step maths and typed values (web/scrub.js): no browser.
import assert from "node:assert/strict";
import { decimalsOf, fineStep, nextValue, parseTyped, plain } from "../scrub.js";

let n = 0;
const t = (name, f) => {
  f();
  n++;
  console.log(`ok ${name}`);
};

t("fine step: a tenth of the value's power of ten", () => {
  assert.equal(fineStep(0.4), 0.01);
  assert.equal(fineStep(1200), 100);
  assert.equal(fineStep(3.175), 0.1);
  assert.equal(fineStep(10), 1);
  assert.equal(fineStep(-0.5), 0.01);
});

t("at 0: a tenth of its typical size's, else 1 mm / 100 for feeds", () => {
  assert.equal(fineStep(0, { unit: "mm" }), 0.1);
  assert.equal(fineStep(0, { unit: "deg" }), 0.1);
  assert.equal(fineStep(0, { unit: "mm/min" }), 10);
  assert.equal(fineStep(0, { unit: "mm", typical: 0.1 }), 0.01);
});

t("whole numbers: step 1, Ctrl steps 10, no decimals", () => {
  assert.equal(fineStep(37, { int: true }), 1);
  assert.equal(nextValue(37, 1, { step: 1, int: true }), 38);
  assert.equal(nextValue(37, 1, { step: 1, int: true, mode: "coarse" }), 40);
  assert.equal(nextValue(40, 1, { step: 1, int: true, mode: "coarse" }), 50);
  assert.equal(nextValue(37, -1, { step: 1, int: true, mode: "coarse" }), 30);
  assert.equal(nextValue(37, 1, { step: 1, int: true, mode: "finer" }), 38);
});

t("fine steps, with no float dust", () => {
  assert.equal(nextValue(0.4, 1, { step: 0.01 }), 0.41);
  assert.equal(nextValue(0.4, -1, { step: 0.01 }), 0.39);
  assert.equal(nextValue(0.1, 1, { step: 0.01 }), 0.11);
  assert.equal(nextValue(1200, 1, { step: 100 }), 1300);
  assert.equal(nextValue(-0.5, 1, { step: 0.01 }), -0.49);
  assert.equal(nextValue(0, 1, { step: 0.1 }), 0.1);
});

t("Ctrl: whole steps snapped to that grid", () => {
  assert.equal(nextValue(0.4, 1, { step: 0.01, mode: "coarse" }), 0.5);
  assert.equal(nextValue(0.43, 1, { step: 0.01, mode: "coarse" }), 0.5);
  assert.equal(nextValue(0.43, -1, { step: 0.01, mode: "coarse" }), 0.4);
  assert.equal(nextValue(1250, 1, { step: 100, mode: "coarse" }), 2000);
  assert.equal(nextValue(-0.5, -1, { step: 0.01, mode: "coarse" }), -0.6);
});

t("Shift: ten times finer", () => {
  assert.equal(nextValue(0.4, 1, { step: 0.01, mode: "finer" }), 0.401);
  assert.equal(nextValue(1200, -1, { step: 100, mode: "finer" }), 1190);
});

t("limits: kept between min and max", () => {
  assert.equal(nextValue(0.005, -1, { step: 0.01, min: 0 }), 0);
  assert.equal(nextValue(89.95, 1, { step: 0.1, max: 90 }), 90);
  assert.equal(nextValue(90, 1, { step: 1, max: 90, mode: "coarse" }), 90);
  assert.equal(nextValue(1, -1, { step: 1, int: true, min: 1 }), 1);
});

t("decimals of a step", () => {
  assert.equal(decimalsOf(0.01), 2);
  assert.equal(decimalsOf(0.001), 3);
  assert.equal(decimalsOf(1), 0);
  assert.equal(decimalsOf(100), 0);
});

t("typed: inches into a mm field", () => {
  assert.deepEqual(parseTyped("2in", { unit: "mm" }), { value: 50.8 });
  assert.deepEqual(parseTyped('2"', { unit: "mm" }), { value: 50.8 });
  assert.deepEqual(parseTyped("1/8 in", { unit: "mm" }), { value: 3.175 });
  assert.deepEqual(parseTyped("1 1/2 inch", { unit: "mm" }), { value: 38.1 });
  assert.deepEqual(parseTyped("3.5", { unit: "mm" }), { value: 3.5 });
  assert.deepEqual(parseTyped("3.5 mm", { unit: "mm" }), { value: 3.5 });
  assert.deepEqual(parseTyped("-.25", { unit: "mm" }), { value: -0.25 });
  assert.deepEqual(parseTyped("25.4mm", { unit: "in" }), { value: 1 });
});

t("typed: empty is Auto (or the default)", () => {
  assert.deepEqual(parseTyped("  ", { unit: "mm" }), { empty: true });
});

t("typed: out of range or unreadable, with the reason (never clamped)", () => {
  assert.deepEqual(parseTyped("95", { unit: "deg", max: 90 }), { error: "Highest is 90" });
  assert.deepEqual(parseTyped("-1", { unit: "mm", min: 0 }), { error: "Lowest is 0" });
  assert.match(parseTyped("abc", { unit: "mm" }).error, /^Type a number/);
  assert.match(parseTyped("2in", { unit: "deg" }).error, /in degrees/);
  assert.deepEqual(parseTyped("2.5", { int: true }), { error: "Whole numbers only" });
  assert.deepEqual(parseTyped("1/0 in", { unit: "mm" }), { error: "Can't divide by 0" });
});

t("plain numbers pass as they are typed", () => {
  assert.ok(plain("3.5"));
  assert.ok(plain("-0.2"));
  assert.ok(!plain("2in"));
  assert.ok(!plain("1/8"));
});

console.log(`scrub fields: ${n} passed`);
