// Picking finer than faces, without a browser: the page's painted ids read by the engine and the
// other way, the engine's neighbours and patches, and a finishing limited to what is picked.
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";
import { load } from "../../crates/marcam-wasm/js/marcam.js";
import { decodePainted, encodePainted } from "../surfacepick.js";

let bad = 0;
const check = (name, ok, detail = "") => {
  console.log(`${ok ? "PASS" : "FAIL"}  ${name}${detail ? `  (${detail})` : ""}`);
  if (!ok) bad++;
};
for (const on of [[1, 1, 0, 1, 0], [0, 0, 0], [1], Array.from({ length: 1000 }, (_, k) => +(k % 7 < 3))]) {
  const a = Uint8Array.from(on);
  const id = encodePainted(a);
  const b = decodePainted(id, a.length);
  check(`painted ids: ${a.length} triangles there and back`, !!b && a.every((v, k) => v === b[k]), id.slice(0, 40));
}
check("another part's painted id is refused", decodePainted(encodePainted(Uint8Array.of(1, 0)), 3) === null);
// the engine's: the page's triangles, neighbours and patches; a finishing limited to one patch
const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const cam = await load(readFileSync(join(root, "web", "pkg", "marcam.wasm")));
const mesh = readFileSync(join(root, "tests", "fixtures", "finned_hub.stl"));
const doc = (ids) => JSON.stringify({
  schema_version: "0.2", name: "t",
  models: [{ id: "part", name: "hub", kind: "mesh", file: "finned_hub.stl", axis: "x", translate: [-34, 0, 0] }],
  tools: [{ number: 1, description: "2 ball", kind: "ball", diameter: 2, flute_length: 30 }],
  setups: [{
    id: "setup1", name: "s", machine: "makera-z1-4axis", kind: "rotary", clearance: 3, part: ["part"], spindle_rpm: 12000,
    stock: { shape: "cylinder", radius: 13, length: 60 },
    operations: [{ id: "op1", type: "rotary_parallel", tool: 1, pattern: "line", x_range: [-34, -4], a_range: [0, 360], stepover_mm: 0.8, sample_mm: 0.25, sample_deg: 2, feed: 375, plunge_feed: 60, ...(ids ? { geometry: [{ kind: "faces", model: "part", ids }] } : {}) }],
    outputs: [{ name: "o", title: "o", operations: ["op1"] }],
  }],
});
const buf = (b, T) => { const u = Buffer.from(b, "base64"); return new T(u.buffer.slice(u.byteOffset, u.byteOffset + u.byteLength)); };
const regions = cam.faceRegions(doc(), JSON.stringify({ model: "part", setup: "setup1" }), mesh);
const got = cam.surfacePatches(doc(), { model: "part", setup: "setup1", edge: 15, spread: 90 }, mesh);
check("the engine answers", !regions.error && !got.error, regions.error || got.error);
const n = buf(regions.triangles, Float32Array).length / 9;
const next = buf(got.next, Int32Array), turn = buf(got.turn, Float32Array), of = buf(got.patch_of, Uint32Array);
check("as many neighbours, turns and patches as the page has triangles", next.length === 3 * n && turn.length === 3 * n && of.length === n, `${n} triangles, ${got.patches} patches`);
check("neighbours are each other's", next.every((j, e) => j < 0 || [0, 1, 2].some((q) => next[3 * j + q] === Math.floor(e / 3))));
const fine = cam.surfacePatches(doc(), { model: "part", setup: "setup1", edge: 15, spread: 20 }, mesh);
check("a smaller patch angle, more patches", fine.patches > got.patches, `${got.patches}, ${fine.patches}`);
const lines = (d) => { const r = cam.planAndPost(d, "makera-z1-4axis", mesh, {}); if (r.error) throw new Error(r.error); return r.programs[0].lines; };
const whole = lines(doc());
const size = new Map();
for (const p of of) size.set(p, (size.get(p) || 0) + 1);
const big = [...size].sort((a, b) => b[1] - a[1])[0][0];
const one = lines(doc([encodePainted(Uint8Array.from(of, (p) => +(p === big)))]));
check("a finishing limited to one patch picked: cuts, and fewer than the whole", one > 30 && one < 0.7 * whole, `${one} of ${whole} lines`);
let said = "";
try {
  lines(doc([encodePainted(Uint8Array.of(1, 0, 1))]));
} catch (e) {
  said = e.message;
}
check("a painted surface of another part is said so", /paint it again/.test(said), said);
console.log(bad ? `${bad} FAILED` : "ALL PASS");
process.exit(bad ? 1 : 0);
