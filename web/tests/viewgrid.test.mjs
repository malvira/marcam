// The 3D view's grid (web/viewgrid.js): its steps and numbers, and that what it says is where it is. No
// browser (the page's own check is usereye's "the view's grid").
import assert from "node:assert/strict";
import { MIN_PX, axisNumbers, gridHomography, gridPlane, gridProject, gridStep, gridText, invert3, lineRange, numberLines } from "../viewgrid.js";

let n = 0;
const t = (name, f) => {
  f();
  n++;
  console.log(`ok ${name}`);
};
const near = (a, b, eps = 1e-6) => assert.ok(Math.abs(a - b) <= eps, `${a} is not ${b}`);

const W = 1000, H = 700;
const cross = (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
const dot = (a, b) => a.reduce((s, x, i) => s + x * b[i], 0);
const unit = (a) => a.map((x) => x / Math.hypot(...a));
/** projection x view, column by column as three.js has it: looking from `eye` at `to`; `fov` (degrees)
 *  for a perspective, else `tall` mm from top to bottom. */
function camera(eye, to, { fov, tall, up = [0, 0, 1] }) {
  const z = unit(eye.map((x, i) => x - to[i])), x = unit(cross(up, z)), y = cross(z, x);
  const V = [[...x, -dot(x, eye)], [...y, -dot(y, eye)], [...z, -dot(z, eye)], [0, 0, 0, 1]];
  const a = W / H, [zn, zf] = [0.1, 2000];
  const f = fov ? 1 / Math.tan((fov * Math.PI) / 360) : 2 / tall;
  const P = fov
    ? [[f / a, 0, 0, 0], [0, f, 0, 0], [0, 0, -(zf + zn) / (zf - zn), (-2 * zf * zn) / (zf - zn)], [0, 0, -1, 0]]
    : [[f / a, 0, 0, 0], [0, f, 0, 0], [0, 0, -2 / (zf - zn), -(zf + zn) / (zf - zn)], [0, 0, 0, 1]];
  const M = P.map((r) => [0, 1, 2, 3].map((c) => r.reduce((s, v, k) => s + v * V[k][c], 0)));
  return [0, 1, 2, 3].flatMap((c) => M.map((r) => r[c]));
}
const BOX = [46, 22, W - 46, H - 78];
const width = (s) => 6.5 * s.length;

t("the step: the smallest decade 8 px or more apart, at every zoom", () => {
  assert.equal(gridStep(0.1), 1);
  assert.equal(gridStep(0.125), 1);
  assert.equal(gridStep(0.126), 10);
  assert.equal(gridStep(0.01), 0.1);
  for (let mm = 1e-4; mm < 50; mm *= 1.07) {
    const px = gridStep(mm) / mm;
    assert.ok(px >= MIN_PX - 1e-6 && px < 10 * MIN_PX + 1e-6, `${mm} mm a px: ${px} px`);
  }
});

t("numbers as written: the decimals of their step, no zeros after, no -0", () => {
  assert.equal(gridText(0.30000000000000004, 0.1), "0.3");
  assert.equal(gridText(-0, 1), "0");
  assert.equal(gridText(-1e-12, 0.1), "0");
  assert.equal(gridText(100, 10), "100");
  assert.equal(gridText(1, 0.5), "1");
  assert.equal(gridText(-12.25, 0.05), "-12.25");
});

t("the plane: flat under the work in perspective, facing the view in a face view, from the work zero", () => {
  const zero = [5, 6, 7];
  assert.deepEqual(gridPlane(false, [0, 1, -0.1], zero, -14), { iu: 0, iv: 1, n: 2, origin: [5, 6, -14] });
  assert.deepEqual(gridPlane(true, [0, 1e-4, -1], zero, -14), { iu: 0, iv: 1, n: 2, origin: zero });
  assert.deepEqual(gridPlane(true, [0, 1, 0], zero, -14), { iu: 0, iv: 2, n: 1, origin: zero });
  assert.deepEqual(gridPlane(true, [-1, 0, 0], zero, -14), { iu: 1, iv: 2, n: 0, origin: zero });
  assert.deepEqual(zero, [5, 6, 7]);
});

t("the plane to the screen and back, in both projections", () => {
  const at = [20, 10, -14];
  for (const m of [camera([10, -70, 60], [30, 20, -5], { fov: 40 }), camera([30, 20, 90], [30, 20, 0], { tall: 50, up: [0, 1, 0] })]) {
    const Hm = gridHomography(m, { iu: 0, iv: 1 }, at, W, H);
    const inv = invert3(Hm);
    for (const [u, v] of [[0, 0], [12, -3], [-30, 25]]) {
      const p = [at[0] + u, at[1] + v, at[2], 1];
      const c = [0, 1, 3].map((r) => dot([0, 1, 2, 3].map((k) => m[r + 4 * k]), p));
      const [x, y] = gridProject(Hm, u, v);
      near(x, ((c[0] / c[2] + 1) * W) / 2);
      near(y, ((1 - c[1] / c[2]) * H) / 2);
      const q = inv.map((r) => dot(r, [x, y, 1]));
      near(q[0] / q[2], u);
      near(q[1] / q[2], v);
    }
  }
  assert.equal(invert3([[1, 2, 3], [2, 4, 6], [0, 0, 1]]), null);
});

t("the part of a line in the view: its ends on the view's edge, never behind the camera", () => {
  const Hm = gridHomography(camera([10, -70, 20], [30, 20, -5], { fov: 40 }), { iu: 0, iv: 1 }, [30, 20, -14], W, H);
  let found = 0;
  for (const along of [0, 1]) for (let c = -200; c <= 200; c += 10) {
    const r = lineRange(Hm, along, c, BOX, 400);
    if (!r) continue;
    found++;
    for (const q of r) {
      const [x, y, w] = along ? gridProject(Hm, c, q) : gridProject(Hm, q, c);
      assert.ok(w > 0 && w <= 400 + 1e-6);
      assert.ok(x >= BOX[0] - 1e-3 && x <= BOX[2] + 1e-3 && y >= BOX[1] - 1e-3 && y <= BOX[3] + 1e-3, `${x}, ${y}`);
    }
  }
  assert.ok(found > 20);
  // (edge on: no line of it)
  assert.equal(lineRange([[1, 0, 0], [0, 0, 900], [0, 0, 1]], 0, 0, BOX), null);
});

t("numbers at their places, round, none over another, at every zoom and in both projections", () => {
  let most = 0;
  for (const fov of [40, 0]) for (let d = 400; d > 0.2; d *= 0.83) {
    const to = [30, 20, -14], zero = [3.7, -2.2];
    const m = fov ? camera([30 - 0.3 * d, 20 - 0.8 * d, -14 + 0.6 * d], to, { fov }) : camera([30, 20, 300], to, { tall: d, up: [0, 1, 0] });
    const Hm = gridHomography(m, { iu: 0, iv: 1 }, to, W, H);
    for (const along of [0, 1]) {
      const origin = zero[along] - to[along];
      const list = axisNumbers(Hm, along, 0, origin, BOX, fov ? 8 * d : Infinity, width);
      assert.ok(list.length >= 2, `${list.length} numbers at ${d} mm`);
      most = Math.max(most, list.length);
      for (const q of list) {
        const [x, y] = along ? gridProject(Hm, 0, origin + q.value) : gridProject(Hm, origin + q.value, 0);
        near(x, q.x, 1e-3);
        near(y, q.y, 1e-3);
        near(Number(q.text), q.value, 1e-9);
        assert.match(String(q.step.toExponential()), /^[15](\.0*)?e/);
      }
      for (const [i, a] of list.entries()) for (const b of list.slice(i + 1)) {
        const apart = Math.abs(a.x - b.x) >= (width(a.text) + width(b.text)) / 2 || Math.abs(a.y - b.y) >= 12;
        assert.ok(apart, `${a.text} over ${b.text} at ${d} mm`);
      }
    }
  }
  assert.ok(most < 60, `${most}`);
});

t("zooming in keeps the numbers there and adds finer ones between them", () => {
  const at = (tall) => axisNumbers(gridHomography(camera([0, 0, 300], [0, 0, 0], { tall, up: [0, 1, 0] }), { iu: 0, iv: 1 }, [0, 0, 0], W, H), 0, 0, 0, BOX, Infinity, width);
  const far = at(100), close = at(20);
  const inClose = new Set(close.map((q) => q.value));
  const reach = Math.max(...close.map((q) => q.value));
  for (const q of far) if (Math.abs(q.value) <= reach) assert.ok(inClose.has(q.value), `${q.text} gone`);
  assert.ok(Math.min(...close.map((q) => q.step)) < Math.min(...far.map((q) => q.step)));
});

t("the numbers stand beside the work, and at the view's edge when that is off it", () => {
  const Hm = (tall) => gridHomography(camera([0, 0, 300], [0, 0, 0], { tall, up: [0, 1, 0] }), { iu: 0, iv: 1 }, [0, 0, 0], W, H);
  const [x, y] = numberLines(Hm(100), [-30, -20], [30, 20], [-1, -1], BOX, Infinity);
  assert.deepEqual([x.c, x.pinned, y.c, y.pinned], [-20, false, -30, false]);
  const other = numberLines(Hm(100), [-30, -20], [30, 20], [1, 1], BOX, Infinity);
  assert.deepEqual(other.map((l) => l.c), [20, 30]);
  const [px, py] = numberLines(Hm(10), [-30, -20], [30, 20], [-1, -1], BOX, Infinity);
  assert.ok(px.pinned && py.pinned);
  near(gridProject(Hm(10), 0, px.c)[1], BOX[3], 1e-2);
  near(gridProject(Hm(10), py.c, 0)[0], BOX[0], 1e-2);
  // (and there are numbers on them, however the rounding falls)
  for (let tall = 0.3; tall < 30; tall *= 1.013) for (const l of numberLines(Hm(tall), [-30, -20], [30, 20], [-1, -1], BOX, Infinity)) assert.ok(lineRange(Hm(tall), l.along, l.c, BOX), `${l.along} at ${tall}`);
});

console.log(`${n} passed`);
