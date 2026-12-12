// The part's shading (web/shading.js): node web/tests/shading.test.mjs
import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { creasedNormals } from "../shading.js";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
let n = 0;
function ok(name, cond, detail) {
  assert.ok(cond, `${name}: ${detail}`);
  console.log(`PASS  ${name}  (${detail})`);
  n++;
}
const deg = (a, b) => (Math.acos(Math.max(-1, Math.min(1, a[0] * b[0] + a[1] * b[1] + a[2] * b[2]))) * 180) / Math.PI;
const corner = (N, c) => [N[3 * c], N[3 * c + 1], N[3 * c + 2]];
function faceNormal(T, t) {
  const o = 9 * t;
  const u = [T[o + 3] - T[o], T[o + 4] - T[o + 1], T[o + 5] - T[o + 2]], v = [T[o + 6] - T[o], T[o + 7] - T[o + 1], T[o + 8] - T[o + 2]];
  const c = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
  const l = Math.hypot(...c);
  return c.map((x) => x / l);
}

// 1. a cylinder's side (r 10, h 2) cut as an OpenSCAD trim leaves it: a fan of long thin
// triangles from one point on the top rim to 60 points along the bottom rim, and the next
// fan beside it (Mar's impeller: the fans striped light and dark, drawn flat)
{
  const r = 10, h = 2, k = 60, span = Math.PI / 6;
  const p = (a, z) => [r * Math.cos(a), r * Math.sin(a), z];
  const tris = [];
  for (let f = 0; f < 2; f++) {
    const a0 = f * span, top = p(a0 + span / 2, h);
    for (let i = 0; i < k; i++) tris.push(...p(a0 + (span * i) / k, 0), ...p(a0 + (span * (i + 1)) / k, 0), ...top);
    // (the top rim's own triangles each side of the fan's apex, closing the strip)
    tris.push(...p(a0, 0), ...top, ...p(a0, h), ...p(a0 + span, 0), ...p(a0 + span, h), ...top);
  }
  const T = new Float32Array(tris);
  const N = creasedNormals(T, 30);
  // (along the rim, where the fan's slivers meet: drawn flat, each a step from the next;
  // now no step, and the shading turns smoothly along the fan)
  let flatStep = 0, step = 0;
  for (let i = 1; i < k; i++) {
    flatStep = Math.max(flatStep, deg(faceNormal(T, i - 1), faceNormal(T, i)));
    step = Math.max(step, deg(corner(N, 3 * (i - 1) + 1), corner(N, 3 * i)));
  }
  ok("neighbouring slivers of a fan share their normals", step < 0.05 && flatStep > 0.5, `at most ${step.toFixed(3)} deg apart where they meet, float32 (drawn flat: ${flatStep.toFixed(2)} deg)`);
  let worst = 0;
  for (let c = 0; c < N.length / 3; c++) worst = Math.max(worst, deg(corner(N, c), faceNormal(T, (c / 3) | 0)));
  ok("a corner's normal stays near its triangle's", worst < 30, `at most ${worst.toFixed(2)} deg`);
}

// 2. a cube: its edges stay sharp (each face flat, its own normal at every corner)
{
  const q = (a, b, c, d) => [...a, ...b, ...c, ...a, ...c, ...d];
  const P = (x, y, z) => [x, y, z];
  const T = new Float32Array([
    ...q(P(0, 0, 0), P(0, 1, 0), P(1, 1, 0), P(1, 0, 0)),
    ...q(P(0, 0, 1), P(1, 0, 1), P(1, 1, 1), P(0, 1, 1)),
    ...q(P(0, 0, 0), P(1, 0, 0), P(1, 0, 1), P(0, 0, 1)),
    ...q(P(0, 1, 0), P(0, 1, 1), P(1, 1, 1), P(1, 1, 0)),
    ...q(P(0, 0, 0), P(0, 0, 1), P(0, 1, 1), P(0, 1, 0)),
    ...q(P(1, 0, 0), P(1, 1, 0), P(1, 1, 1), P(1, 0, 1)),
  ]);
  const N = creasedNormals(T, 30);
  let worst = 0;
  for (let c = 0; c < T.length / 3; c++) worst = Math.max(worst, deg(corner(N, c), faceNormal(T, (c / 3) | 0)));
  ok("a cube's edges stay sharp", worst < 0.05, `every corner within ${worst.toFixed(3)} deg of its face`);
}

// 3. a triangle of no area among others: no NaN, it takes its neighbours' normal
{
  const T = new Float32Array([0, 0, 0, 1, 0, 0, 0, 1, 0, 1, 0, 0, 1, 1, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 2, 0, 0]);
  const N = creasedNormals(T, 30);
  ok("a triangle of no area is shaded as its neighbours", N.every(Number.isFinite) && Math.abs(N[2] - 1) < 1e-6, `normals finite, its first corner (${[...N.subarray(18, 21)].map((x) => x.toFixed(3))})`);
}

// 4. Mar's impeller (when its STL is here, beside the checkout): where neighbouring triangles
// meet on a smooth surface the shading has (almost) no step: drawn flat, tens of thousands stepped
// past 3 deg; a few hundred are left where a point has triangles each side of a crease
{
  const file = join(root, "..", "fixtures-local", "impeller-small.stl");
  if (!existsSync(file)) console.log("SKIP  the impeller's shading (fixtures-local/impeller-small.stl absent)");
  else {
    const b = readFileSync(file);
    const nt = b.readUInt32LE(80);
    const T = new Float32Array(nt * 9);
    for (let i = 0; i < nt; i++) for (let k = 0; k < 9; k++) T[9 * i + k] = b.readFloatLE(84 + 50 * i + 12 + 4 * k);
    const t0 = performance.now();
    const N = creasedNormals(T, 30);
    const ms = performance.now() - t0;
    // each edge's two triangles: the step in shading across it, flat and smooth, where the
    // surface turns less than the crease
    const at = new Map();
    const key = (c) => `${T[3 * c]},${T[3 * c + 1]},${T[3 * c + 2]}`;
    let flatSteps = 0, smoothSteps = 0;
    for (let t = 0; t < nt; t++)
      for (let e = 0; e < 3; e++) {
        const c0 = 3 * t + e, c1 = 3 * t + ((e + 1) % 3);
        const [k0, k1] = [key(c0), key(c1)];
        const k = k0 < k1 ? `${k0}|${k1}` : `${k1}|${k0}`;
        const other = at.get(k);
        if (other === undefined) {
          at.set(k, [t, c0, c1]);
          continue;
        }
        at.delete(k);
        const [u, d0, d1] = other;
        const turn = deg(faceNormal(T, t), faceNormal(T, u));
        if (turn >= 30) continue;
        if (turn > 3) flatSteps++;
        // (the same points' normals on the two sides)
        const same0 = key(d0) === k0 ? d0 : d1, same1 = same0 === d0 ? d1 : d0;
        if (Math.max(deg(corner(N, c0), corner(N, same0)), deg(corner(N, c1), corner(N, same1))) > 3) smoothSteps++;
      }
    ok("the impeller's blades shade without stripes", smoothSteps * 20 < flatSteps && flatSteps > 1000, `${smoothSteps} edges step past 3 deg (flat: ${flatSteps}); ${nt} triangles in ${ms.toFixed(0)} ms`);
  }
}

console.log(`\n${n} shading checks passed`);
