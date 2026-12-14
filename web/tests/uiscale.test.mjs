// View > Text size (web/uiscale.js): its steps, the keys, what is remembered. No browser (the
// page's own check is usereye's "text size" section).
import assert from "node:assert/strict";
import { KEY, STEPS, keyAction, label, snap, stepFrom, stored } from "../uiscale.js";

let n = 0;
const t = (name, f) => {
  f();
  n++;
  console.log(`ok ${name}`);
};

t("steps: 90% to 150%, 100% among them", () => {
  assert.deepEqual(STEPS, [0.9, 1, 1.1, 1.25, 1.4, 1.5]);
  assert.equal(label(1.25), "125%");
  assert.equal(label(1), "100%");
});

t("a value read back goes to the nearest step; nonsense is 100%", () => {
  assert.equal(snap("1.25"), 1.25);
  assert.equal(snap(1.3), 1.25);
  assert.equal(snap(7), 1.5);
  assert.equal(snap(0.2), 0.9);
  assert.equal(snap("x"), 1);
  assert.equal(snap(""), 1);
  assert.equal(snap(-1), 1);
});

t("one step up and down, held at the ends", () => {
  assert.equal(stepFrom(1, 1), 1.1);
  assert.equal(stepFrom(1.1, 1), 1.25);
  assert.equal(stepFrom(1, -1), 0.9);
  assert.equal(stepFrom(0.9, -1), 0.9);
  assert.equal(stepFrom(1.5, 1), 1.5);
});

t("keys: Ctrl+Shift+= / - / 0 by the key's place; plain Ctrl+= stays the browser's zoom", () => {
  const ev = (code, o = {}) => ({ code, ctrlKey: true, shiftKey: true, altKey: false, metaKey: false, ...o });
  assert.equal(keyAction(ev("Equal")), 1);
  assert.equal(keyAction(ev("NumpadAdd")), 1);
  assert.equal(keyAction(ev("Minus")), -1);
  assert.equal(keyAction(ev("Digit0")), 0);
  assert.equal(keyAction(ev("Equal", { shiftKey: false })), null);
  assert.equal(keyAction(ev("Minus", { shiftKey: false })), null);
  assert.equal(keyAction(ev("Equal", { altKey: true })), null);
  assert.equal(keyAction(ev("Equal", { ctrlKey: false, metaKey: true })), 1);
  assert.equal(keyAction(ev("KeyZ")), null);
});

t("remembered under marcam.uiScale; none, or storage blocked, is 100%", () => {
  const m = new Map();
  const st = { getItem: (k) => (m.has(k) ? m.get(k) : null) };
  assert.equal(stored(st), 1);
  m.set(KEY, "1.4");
  assert.equal(stored(st), 1.4);
  assert.equal(stored({ getItem: () => { throw new Error("blocked"); } }), 1);
});

console.log(`${n} passed`);
