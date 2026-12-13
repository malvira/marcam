// Unit tests of web/solidcraft.js's pure parts, and of the SolidCraft module itself
// (web/pkg/marcam_sc.wasm, when it is built: scripts/build-step-wasm.sh), driven as its worker
// drives it.   node web/tests/solidcraft.test.mjs
import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { changedValues, fromSidecar, groupParams, isSolidCraft, namesOf, overrides, projectEntry, quoted, shown, sidecar, slim, stlNameFor, summary } from "../solidcraft.js";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const enc = new TextEncoder();

// which files are designs: by name, or JSON that says so (a .sc is a zip, as a 3MF is)
assert.ok(isSolidCraft(null, "Bracket.SC") && isSolidCraft(null, "a.solidcraft"));
assert.ok(isSolidCraft(enc.encode('{"format": "solidcraft/4", "x": 1}'), "a.json"));
assert.ok(!isSolidCraft(enc.encode('{"operations": []}'), "project.json"));
assert.ok(!isSolidCraft(enc.encode("PK\x03\x04"), "part.3mf"));

const P = (name, o) => ({ name, expression: "", kind: "length", value: null, display_unit: "mm", source: "user", comment: "", favourite: false, ...o });
const params = [
  P("width", { expression: "80 mm", value: 80, favourite: true, comment: "Plate length along X" }),
  P("depth", { expression: "40 mm", value: 40 }),
  P("half", { expression: "width / 2", value: 40 }),
  P("n", { expression: "3", kind: "number", value: 3, display_unit: "" }),
  P("label", { expression: '"BRKT-1"', kind: "text", text: "BRKT-1", display_unit: "text" }),
  P("d1", { expression: "width", value: 80, source: "feature" }),
  P("d2", { expression: "10 mm", value: 10, source: "sketch", favourite: true }),
];

// favourites first, then the rest in the design's order; the model's own dimensions apart
const g = groupParams(params);
assert.deepEqual(g.favourites.map((p) => p.name), ["width"]);
assert.deepEqual(g.rest.map((p) => p.name), ["depth", "half", "n", "label"]);
assert.deepEqual(g.dims.map((p) => p.name), ["d1", "d2"]);
assert.deepEqual(g.favDims.map((p) => p.name), ["d2"]);

// a field shows a plain number in its unit, or the expression; a text without its quotes
assert.equal(shown(params[0]), "80");
assert.equal(shown(params[2]), "width / 2");
assert.equal(shown(params[3]), "3");
assert.equal(shown(params[4]), "BRKT-1");
assert.equal(shown(params[0], { width: "90" }), "90");

// only what differs from the file's own is asked for (and kept); texts quoted for SolidCraft
assert.deepEqual(changedValues(params, { width: "80", depth: "45", half: "width / 2", n: " 4 ", other: "1", label: "BRKT-1" }), { depth: "45", n: "4" });
assert.deepEqual(changedValues(params, { width: "80 mm", half: "width / 3" }), { half: "width / 3" });
assert.deepEqual(overrides(params, { label: 'A "b"', width: "100" }), { width: "100", label: '"A \\"b\\""' });
assert.equal(quoted("x"), '"x"');

// the status line
const built = { bodies: 1, faces: 17, names: ["Bracket"], face_names: ["Bracket/F1:-y", "Bracket/F4:-z"], inferred: [false, false], failures: [] };
assert.equal(summary({ params, built }), "SolidCraft, 5 parameters, 1 body, 17 faces");

// a pick's faces by their SolidCraft names
assert.deepEqual(namesOf(built, ["s2", "s1"]), ["Bracket/F4:-z", "Bracket/F1:-y"]);
assert.equal(namesOf(built, ["s9"]), null);
assert.equal(namesOf(null, ["s1"]), null);
assert.deepEqual(slim({ ...built, params, triangles: 9 }), built);

// what a project keeps: the part entry's key, and the files beside the STL, read back
const bytes = enc.encode("design bytes");
const sc = { file: "My bracket.sc", bytes, hash: "ab", params, configurations: [{ name: "Long", values: { width: "100 mm" }, suppress: {} }], configuration: "Long", values: { width: "90", depth: "40" }, built };
assert.deepEqual(projectEntry("bracket.stl", sc), { file: "bracket.sc", values: { width: "90" }, configuration: "Long" });
const files = sidecar("bracket.stl", sc);
assert.deepEqual(files.map((f) => f.name), ["bracket.sc", "bracket.sc.json"]);
const back = fromSidecar("bracket.stl", files);
assert.equal(back.file, "My bracket.sc");
assert.deepEqual(back.values, { width: "90" });
assert.equal(back.configuration, "Long");
assert.deepEqual(back.built.face_names, built.face_names);
assert.equal(back.bytes, bytes);
assert.equal(fromSidecar("other.stl", files), null);
assert.equal(fromSidecar("bracket.stl", files.slice(1)), null, "the design itself missing");
assert.deepEqual(sidecar("p.stl", { ...sc, file: "d.json" })[0].name, "p.solidcraft.json");
// the reset goes back to the file's own row: kept beside the part too
assert.equal(fromSidecar("bracket.stl", sidecar("bracket.stl", { ...sc, active: "Long" })).active, "Long");
// a project's part file that is a design itself (the command line's): its STL's name in the page
assert.equal(stlNameFor("bracket.sc"), "bracket.stl");
assert.equal(stlNameFor("parts/b.solidcraft.json", new Set(["parts/b.stl"])), "parts/b_2.stl");

// ---------------------------------------------------------------- the module
const wasm = join(root, "web", "pkg", "marcam_sc.wasm");
if (!existsSync(wasm)) {
  console.log("solidcraft.test.mjs: pure parts passed; web/pkg/marcam_sc.wasm not built, the module skipped");
  process.exit(0);
}
const module = await WebAssembly.compile(readFileSync(wasm));
assert.deepEqual(WebAssembly.Module.imports(module), [], "the SolidCraft module imports nothing");
const x = (await WebAssembly.instantiate(module, {})).exports;
const dec = new TextDecoder();
const put = (b) => {
  const p = x.ms_alloc(b.length);
  new Uint8Array(x.memory.buffer, p, b.length).set(b);
  return p;
};
const result = () => JSON.parse(dec.decode(new Uint8Array(x.memory.buffer, x.ms_result_ptr(), x.ms_result_len())));
const call = (f, b) => {
  const p = put(b);
  try {
    return [f(p, b.length), result()];
  } finally {
    x.ms_free(p, b.length);
  }
};
const seed = crypto.getRandomValues(new Uint8Array(32));
const sp = put(seed);
x.ms_seed(sp, seed.length, Date.now());
x.ms_free(sp, seed.length);

const design = readFileSync(join(root, "tests", "fixtures", "solidcraft", "bracket.sc"));
let [ok, info] = call(x.ms_sc_open, design);
assert.equal(ok, 1, JSON.stringify(info));
assert.equal(info.name, "bracket");
assert.deepEqual(groupParams(info.params).favourites.map((p) => p.name), ["width", "height"]);
assert.equal(info.active, "Standard");
const build = (req) => {
  const [ok, info] = call(x.ms_sc_build, enc.encode(JSON.stringify(req)));
  const stl = ok ? new Uint8Array(x.memory.buffer, x.ms_stl_ptr(), x.ms_stl_len()).slice() : null;
  return { ok, info, stl };
};
const tris = (stl) => new DataView(stl.buffer).getUint32(80, true);
const maxX = (stl) => {
  const v = new DataView(stl.buffer);
  let m = -Infinity;
  for (let i = 0, n = tris(stl); i < n; i++) for (let k = 0; k < 3; k++) m = Math.max(m, v.getFloat32(84 + i * 50 + 12 + k * 12, true));
  return m;
};
const a = build({ overrides: {}, chord: 0.01 });
assert.equal(a.ok, 1, JSON.stringify(a.info));
assert.equal(tris(a.stl), a.info.triangles);
assert.ok(Math.abs(maxX(a.stl) - 80) < 1e-4);
// the faces in the facets' attribute words, as a STEP part's
assert.equal(dec.decode(a.stl.subarray(0, 17)), "marcam STEP faces");
const b = build({ overrides: { width: "100", pocket_depth: "5 mm" }, chord: 0.01 });
assert.ok(Math.abs(maxX(b.stl) - 100) < 1e-4);
assert.deepEqual(b.info.face_names, a.info.face_names, "the faces keep their names through a change");
const c = build({ overrides: {}, configuration: "Long arm" });
assert.ok(Math.abs(maxX(c.stl) - 100) < 1e-4);
assert.ok(c.info.faces < a.info.faces, "the pocket suppressed");
// a value the design cannot take: a typed error, the design as it was
const bad = build({ overrides: { nope: "3" } });
assert.equal(bad.ok, 0);
assert.equal(bad.info.detail.kind, "unknown_parameter");
assert.equal(bad.info.detail.parameter, "nope");
assert.equal(build({ overrides: { width: "abc" } }).info.detail.kind, "overrides");
const again = build({ overrides: {} });
assert.equal(again.info.triangles, a.info.triangles);
// not a design
assert.equal(call(x.ms_sc_open, enc.encode("solid x\nendsolid x\n"))[0], 0);
console.log("solidcraft.test.mjs: all passed");
