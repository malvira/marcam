// The part's normal the cast packs into its normal texture's w (exact.js exPackN / exFinPartN), as the
// same arithmetic in JS: exact in a float, within 8 degrees, never code 0, the operation kept; and the
// finish pass's rule for a pixel whose nearest part is another face than its stock's. node web/tests/finish_pack.mjs
const f32 = Math.fround;
const pack = (n) => {
  const s = Math.abs(n[0]) + Math.abs(n[1]) + Math.abs(n[2]);
  let ex = n[0] / s, ey = n[1] / s;
  if (n[2] < 0) { const a = (1 - Math.abs(ey)) * (ex >= 0 ? 1 : -1), b = (1 - Math.abs(ex)) * (ey >= 0 ? 1 : -1); ex = a; ey = b; }
  const qx = Math.floor((ex * 0.5 + 0.5) * 31 + 0.5), qy = Math.floor((ey * 0.5 + 0.5) * 31 + 0.5);
  return Math.max(qx * 32 + qy, 1) * 16384;
};
const unpack = (w) => {
  const c = Math.floor(w / 16384);
  if (c < 0.5) return [0, 0, 0];
  const ex = Math.floor(c / 32) / 31 * 2 - 1, ey = (c % 32) / 31 * 2 - 1;
  let nx = ex, ny = ey; const nz = 1 - Math.abs(ex) - Math.abs(ey);
  if (nz < 0) { nx = (1 - Math.abs(ey)) * (ex >= 0 ? 1 : -1); ny = (1 - Math.abs(ex)) * (ey >= 0 ? 1 : -1); }
  const l = Math.hypot(nx, ny, nz); return [nx / l, ny / l, nz / l];
};
const dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
let bad = 0, worst = 0, seed = 12345;
const rnd = () => ((seed = (seed * 1103515245 + 12345) & 0x7fffffff) / 0x7fffffff);
for (let i = 0; i < 200000; i++) {
  const v = [rnd() * 2 - 1, rnd() * 2 - 1, rnd() * 2 - 1], l = Math.hypot(...v);
  if (l < 0.1) continue;
  const n = v.map((x) => x / l), op = Math.floor(rnd() * 16384);
  const w = pack(n) + op;
  if (f32(w) !== w || w >= 2 ** 24 || w % 16384 !== op || Math.floor(w / 16384) < 1) bad++;
  const ang = Math.acos(Math.min(1, dot(unpack(w), n))) * 180 / Math.PI;
  worst = Math.max(worst, ang);
}
console.log(`pack: ${bad} bad of 200000, worst angle ${worst.toFixed(2)} degrees`);
let fail = bad > 0 || worst > 8;
// (the finish rule for a pixel: nearest part another face than its stock's)
const rule = (p0, n0, d0) => (dot(p0, n0) < 0.5 ? (d0 >= 0.1 ? "uncut" : "unmeasured") : "line");
const cases = [
  ["riser of a terrace cut by a flat tool: stock horizontal, nearest part the floor, 0.003 left", [0, 0, 1], [1, 0, 0], 0.003, "unmeasured"],
  ["rest beside a wall: nearest the wall, 0.33 left", [1, 0, 0], [0, 1, 0], 0.33, "uncut"],
  ["a cut flat: nearest part its own face", [0, 0, 1], [0, 0.1, 0.995], 0.004, "line"],
  ["a coarse cusp's flank, 32 degrees off", [0, 0, 1], [0.53, 0, 0.85], 0.2, "line"],
];
for (const [what, p0, n0, d0, want] of cases) {
  const got = rule(p0, n0, d0);
  if (got !== want) { fail = true; console.log("FAIL", what, got); } else console.log("ok  ", what);
}
process.exit(fail ? 1 : 0);
