// Unit tests of web/project.js's pure parts: STL reading (binary, ASCII, errors), placement
// and stock sizing, and the project file format.   node web/tests/project.test.mjs
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { asciiToBinary, encodeStl, fromBase64, meshFileOf, migrateOperations, parseStl, placePart, projectFile, readProjectFile, readPart } from "../project.js";
import { isAsciiStl, parseAsciiStl } from "../stl.js";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const knob = new Uint8Array(readFileSync(join(root, "examples", "knob", "knob.stl")));

// binary: the knob's 10080 triangles, and re-encoding gives the same triangles back
const { tris, ascii } = parseStl(knob);
assert.equal(ascii, false);
assert.equal(tris.length, 9 * 10080);
assert.deepEqual(parseStl(encodeStl(tris)).tris, tris);

// ASCII: the same triangles written as text
let text = "solid x\n";
for (let t = 0; t < 10080; t++) {
  text += "facet normal 0 0 0\nouter loop\n";
  for (let k = 0; k < 3; k++) text += `vertex ${tris[9 * t + 3 * k]} ${tris[9 * t + 3 * k + 1]} ${tris[9 * t + 3 * k + 2]}\n`;
  text += "endloop\nendfacet\n";
}
const a = parseStl(new TextEncoder().encode(text + "endsolid x\n"));
assert.equal(a.ascii, true);
assert.deepEqual(a.tris, tris);

// errors
assert.throws(() => parseStl(new TextEncoder().encode("hello")), /not an STL file/);
assert.throws(() => parseStl(new TextEncoder().encode("solid empty\nendsolid\n")), /no complete triangles/);
assert.throws(() => parseStl(new TextEncoder().encode("solid b\n facet normal 0 0 1\n  outer loop\n   vertex 0 0 0\n   vertex 1 0 x\n")), /^Error: line 5: a vertex that is not three numbers/);

// (Mar: an impeller's ASCII STL, 147 MB, froze the page) a big one, as OpenSCAD writes it
// (CRLF here), read a piece at a time: the same triangles as the binary file; its share read
// said as it goes, up to all of it; about 100 MB a second (here at least 15)
{
  const reps = 16, nt = 10080 * reps;
  const lines = [];
  for (let r = 0; r < reps; r++)
    for (let t = 0; t < 10080; t++) {
      const v = (k) => tris[9 * t + k].toPrecision(15);
      lines.push(`  facet normal 0 0 1\r\n    outer loop\r\n      vertex ${v(0)} ${v(1)} ${v(2)}\r\n      vertex ${v(3)} ${v(4)} ${v(5)}\r\n      vertex ${v(6)} ${v(7)} ${v(8)}\r\n    endloop\r\n  endfacet\r\n`);
    }
  const big = new TextEncoder().encode(`solid OpenSCAD_Model\r\n${lines.join("")}endsolid OpenSCAD_Model\r\n`);
  assert.ok(big.length > 30e6 && isAsciiStl(big), `${big.length} bytes`);
  const said = [];
  const t0 = performance.now();
  const got = parseAsciiStl(big, (f) => said.push(f));
  const s = (performance.now() - t0) / 1000;
  assert.equal(got.length, 9 * nt);
  for (let r = 0; r < reps; r += 5) assert.deepEqual(got.subarray(9 * 10080 * r, 9 * 10080 * (r + 1)), tris);
  assert.ok(said.length >= 5 && said.every((f, i) => f > (said[i - 1] ?? 0)) && said[said.length - 1] === 1, JSON.stringify(said));
  assert.ok(big.length / 1e6 / s > 15, `${(big.length / 1e6 / s).toFixed(0)} MB/s`);
  // as the page keeps it: a binary STL (here without workers: read in place), then read as a part
  const bin = await asciiToBinary(big, "big.stl");
  assert.equal(isAsciiStl(bin), false);
  assert.equal(bin.length, 84 + 50 * nt);
  const part = await readPart(big, "big.stl");
  assert.equal(part.ascii, true);
  assert.deepEqual(part.tris, got);
}
assert.deepEqual([...fromBase64(Buffer.from([0, 1, 200, 255]).toString("base64"))], [0, 1, 200, 255]);

// rotary: front at X0, centred, bar R10.5 x 37 (the engine's rule)
const r = placePart(tris, { holding: "rotary", axis: "x" });
assert.deepEqual(r.stock, { shape: "cylinder", radius: 10.5, length: 37 });
assert.ok(Math.abs(r.translate[0]) < 1e-6 && r.axis === "x");
assert.deepEqual(r.size.map((v) => +v.toFixed(2)), [21.7, 20, 20]);
// the same part modelled along Z comes out the same
const z = new Float32Array(tris.length);
for (let i = 0; i < tris.length; i += 3) [z[i], z[i + 1], z[i + 2]] = [tris[i + 1], tris[i + 2], tris[i]];
const rz = placePart(z, { holding: "rotary", axis: "z" });
assert.deepEqual(rz.stock, r.stock);
assert.equal(rz.axis, "z");

// (op test parts: op_sculpt, a flat on one side, put on by its box's middle 0.25 mm off its axis) a
// bar r7 along X with a flat at Y 6.5, its axis at Y 3, Z -2: on that axis
{
  const ring = [];
  for (let k = 0; k < 128; k++) {
    const t = (k / 128) * 2 * Math.PI;
    let [y, z] = [7 * Math.cos(t), 7 * Math.sin(t)];
    if (y > 6.5) [y, z] = [6.5, Math.sign(z) * Math.min(Math.abs(z), Math.sqrt(49 - 6.5 * 6.5))];
    ring.push([3 + y, -2 + z]);
  }
  const t = [];
  const tri = (...ps) => ps.forEach((p) => t.push(...p));
  for (let k = 0; k < ring.length; k++) {
    const [a, b] = [ring[k], ring[(k + 1) % ring.length]];
    tri([-20, ...a], [0, ...a], [0, ...b]);
    tri([-20, ...a], [0, ...b], [-20, ...b]);
    tri([0, 3, -2], [0, ...a], [0, ...b]);
    tri([-20, 3, -2], [-20, ...b], [-20, ...a]);
  }
  const f = placePart(new Float32Array(t), { holding: "rotary", axis: "x" });
  assert.ok(Math.abs(f.translate[1] + 3) < 1e-3 && Math.abs(f.translate[2] - 2) < 1e-3, JSON.stringify(f.translate));
  // a square bar: not round, by its box's middle as before
  const sq = [];
  const c = [[1, 1], [5, 1], [5, 9], [1, 9]];
  for (let k = 0; k < 4; k++) {
    const [a, b] = [c[k], c[(k + 1) % 4]];
    sq.push(-20, ...a, 0, ...a, 0, ...b, -20, ...a, 0, ...b, -20, ...b);
  }
  const g = placePart(new Float32Array(sq), { holding: "rotary", axis: "x" });
  assert.ok(Math.abs(g.translate[1] + 3) < 1e-9 && Math.abs(g.translate[2] + 5) < 1e-9, JSON.stringify(g.translate));
}

// vise: Z up, 2 mm in from the corner, top 0.5 mm under Z0, block 2 mm under the part
const v = placePart(tris, { holding: "vise", up: "z" });
assert.equal(v.axis, "x");
assert.deepEqual(v.stock.max.map((x) => +x.toFixed(2)), [25.7, 24, 0]);
assert.equal(+v.stock.min[2].toFixed(2), -22.5);
assert.equal(placePart(tris, { holding: "vise", up: "y" }).axis, "z");

// the project file: one JSON, the mesh embedded, read back whole; plain projects/jobs too
const project = { schema_version: "0.2", name: "k", models: [{ id: "part", kind: "mesh", file: "knob.stl" }], tools: [], setups: [{ id: "s", part: ["part"], operations: [], outputs: [] }] };
const f = projectFile(project, knob, "knob.stl");
const back = readProjectFile(JSON.stringify(f));
assert.deepEqual(back.project, project);
assert.deepEqual(back.mesh, knob);
assert.equal(back.meshName, "knob.stl");
assert.equal(meshFileOf(project), "knob.stl");
assert.equal(readProjectFile(JSON.stringify(project)).mesh, null);
// a project saved before the rename (4cam -> marcam: "4cam-project", .4cam.json) opens too
assert.equal(f.format, "marcam-project");
const old4cam = readProjectFile(JSON.stringify({ ...f, format: "4cam-project" }));
assert.deepEqual(old4cam.project, project);
assert.deepEqual(old4cam.mesh, knob);
assert.equal(meshFileOf({ schema_version: "0.1", part: { mesh: { file: "a.stl" } } }), "a.stl");
assert.throws(() => readProjectFile("{ nope"), /not JSON/);
assert.throws(() => readProjectFile('{"hello": 1}'), /not a marcam project/);
console.log("project.js OK");

// setup kinds: margins, explicit stock, the origin, and which operation types fit
{
  const { fitsKind, kindOf, STARTERS } = await import("../project.js");
  const r = placePart(tris, { kind: "indexed", axis: "x", margin: 2 });
  assert.equal(r.stock.radius, 12);
  const ex = placePart(tris, { kind: "rotary", axis: "x", explicit: { dia: 30, len: 60 }, origin: 1 });
  assert.deepEqual(ex.stock, { shape: "cylinder", radius: 15, length: 60 });
  assert.ok(Math.abs(ex.translate[0] - 1) < 1e-6, "front at X0 + 1");
  const box = placePart(tris, { kind: "vise", up: "z", explicit: { bx: 40, by: 30, bz: 25 }, origin: 1 });
  assert.deepEqual(box.stock, { shape: "box", min: [0, 0, -25], max: [40, 30, 0] });
  assert.equal(kindOf({ stock: { shape: "box" } }), "vise");
  assert.equal(kindOf({ kind: "indexed", stock: { shape: "cylinder" } }), "indexed");
  const t = (needs) => ({ machine_needs: needs });
  assert.ok(fitsKind(t(["rotary_a"]), "rotary") && !fitsKind(t(["xyz"]), "rotary") && fitsKind(t(["xyz"]), "rotary", false));
  assert.ok(fitsKind(t(["xyz"]), "indexed") && !fitsKind(t([]), "indexed"));
  assert.ok(fitsKind(t([]), "vise") && !fitsKind(t(["rotary_a"]), "vise"));
  assert.deepEqual(STARTERS.indexed.map((s) => s[2]), [0, 180, 0, 180]);
  console.log("setup kinds OK");
}

// Fit to part moves the part along the bar: the operations' X ranges go with it (an impeller put
// back in its bar from 71.6 mm off, its ranges left out there)
{
  globalThis.window ??= globalThis;
  globalThis.document ??= { getElementById: () => null, addEventListener() {} };
  const { applyPartField, fitStock } = await import("../stockpane.js");
  const tri = (a, b, c) => [...a, ...b, ...c];
  const tris = new Float32Array([...tri([-10, 10, 0], [0, 10, 0], [0, -10, 5]), ...tri([-10, 0, 10], [0, 0, -10], [-10, -10, 0])]);
  const s = { id: "s", kind: "rotary", part: ["p"], stock: { shape: "cylinder", radius: 12.5, length: 60 }, holding: { kind: "rotary_chuck" }, operations: [{ x_range: [0, -10] }, { type: "parting", x: -10 }, { x_range: [-2, 0] }] };
  const doc = { setups: [s], models: [{ id: "p", kind: "mesh", axis: "x", translate: [0, 0, 0] }] };
  applyPartField(doc, s, "ptTX", "71.6");
  assert.deepEqual(s.operations[0].x_range, [71.6, 61.6]);
  fitStock(doc, s, tris, 0.5);
  const t = doc.models[0].translate[0];
  assert.ok(Math.abs(t) < 5, `fitted at ${t}`);
  assert.deepEqual(s.operations[0].x_range, [t, t - 10]);
  assert.deepEqual(s.operations[2].x_range, [t - 2, t]);
  // a parting's groove, a knurl's ends, holes and outlines too; a custom toolpath's G-code not
  s.operations = [{ type: "parting", x: t - 10 }, { type: "helical_knurl", body_back: [t - 8, 9], body_front: [t - 1, 9] }, { type: "drill", points: [[t - 3, 1]] }, { type: "contour", path: [[t, 0], [t - 2, 0], [t, 3]] }, { type: "pocket", rect: [t - 4, -1, t - 2, 1], paths: [[[t, 0], [t - 1, 1]]] }, { type: "custom", x_range: [0, 1] }];
  applyPartField(doc, s, "ptTX", String(t - 2));
  const u = Math.round((t - 2) * 1000) / 1000;
  assert.equal(s.operations[0].x, u - 10);
  assert.deepEqual([s.operations[1].body_back, s.operations[1].body_front], [[u - 8, 9], [u - 1, 9]]);
  assert.deepEqual(s.operations[2].points, [[u - 3, 1]]);
  assert.deepEqual(s.operations[3].path, [[u, 0], [u - 2, 0], [u, 3]]);
  assert.deepEqual([s.operations[4].rect, s.operations[4].paths], [[u - 4, -1, u - 2, 1], [[[u, 0], [u - 1, 1]]]]);
  assert.deepEqual(s.operations[5].x_range, [0, 1]);
  console.log("what is placed on the part follows it OK");
}

// a Rotary finish is read as a Rotary parallel, every field kept: "along" a "line", "around" a
// "spiral" (the engine's job::migrate_operation, project_file::migrate_operations,
// tests/rotary/finish_migration.rs: the same inputs); in setups and in a 0.1 job's programs
{
  const ops = () => [
    { type: "rotary_finish", pattern: "along", tool: 3 },
    { type: "rotary_finish", pattern: "line" },
    { type: "rotary_finish", pattern: "spiral" },
    { type: "rotary_finish", pattern: "around", stepover_deg: 3, y_offset: 0.4 },
    { type: "rotary_finish", pattern: "circular" },
    { type: "rotary_parallel", pattern: "around" },
  ];
  const want = [["rotary_parallel", "line"], ["rotary_parallel", "line"], ["rotary_parallel", "spiral"], ["rotary_parallel", "spiral"], ["rotary_parallel", "circular"], ["rotary_parallel", "around"]];
  for (const doc of [{ setups: [{ operations: ops() }] }, { programs: [{ operations: ops() }] }]) {
    migrateOperations(doc);
    const got = (doc.setups || doc.programs)[0].operations;
    assert.deepEqual(got.map((o) => [o.type, o.pattern]), want);
    assert.equal(got[0].tool, 3, "its other fields kept");
    assert.deepEqual([got[3].stepover_deg, got[3].y_offset], [3, 0.4]);
  }
  assert.deepEqual(migrateOperations({}), {});
  console.log("a retired Rotary finish is migrated OK");
}

// (each part file its own bytes) the project's first part's file changes with an edit of the setup that holds it: given
// another setup's part (the setup form, the Part pane), no model, or deleted. The page's part follows the file the
// project now names first (mainPartFollows, as each write does), and the part files the engine is given and a .marcam
// saves (partFiles) give dome.stl the dome's bytes, never the first part's (Save wrote the first part's bytes as
// dome.stl and lost the dome; the engine planned the other setups on the first part)
{
  const P = await import("../project.js");
  const { applyPartField } = await import("../stockpane.js");
  assert.equal(typeof P.partFiles, "function", "partFiles: the part files, each name with its own bytes");
  assert.equal(typeof P.mainPartFollows, "function", "mainPartFollows: the page's part follows the project's first part file");
  assert.equal(typeof P.withMainPart, "function", "withMainPart: the main part's file not a setup's own as well");
  assert.equal(typeof P.freePartName, "function", "freePartName: a replaced model's file named apart from the others");
  const MAIN = new Uint8Array([1, 1, 1, 1]), DOME = new Uint8Array([2, 2, 2]), OTHER = new Uint8Array([3, 3]);
  const used = (doc) => {
    const ids = new Set(doc.setups.flatMap((x) => x.part));
    doc.models = doc.models.filter((x) => ids.has(x.id));
  };
  const edits = {
    // (project.js editSetup, model "setup": its own model takes the other's file)
    "setup form: as setup2": (doc) => {
      const own = doc.models[0];
      own.file = doc.models[1].file;
      delete own.image;
    },
    "Part pane: as setup2": (doc) => applyPartField(doc, doc.setups[0], "ptModel", "setup:setup2"),
    "no model": (doc) => applyPartField(doc, doc.setups[0], "ptModel", "none"),
    // (tree.js: the setup deleted, the models nothing uses with it)
    "setup deleted": (doc) => {
      doc.setups.splice(0, 1);
      used(doc);
    },
  };
  const lookup = (files, name) => files.find((f) => f.name === name)?.bytes; // the engine: the first of that name
  for (const [file, image] of [["plaque.stl", null], ["plaque.png", { width: 80 }]]) {
    const base = () => ({
      schema_version: "0.2",
      models: [{ id: "relief", kind: "mesh", file, ...(image ? { image } : {}) }, { id: "setup2_part", kind: "mesh", file: "dome.stl" }],
      setups: [{ id: "vise1", part: ["relief"], operations: [] }, { id: "setup2", part: ["setup2_part"], operations: [] }],
    });
    const page = () => ({ mesh: MAIN, meshFile: file, meshName: `${file} (in the project)`, meshSource: null, extraMeshes: new Map([["dome.stl", { bytes: DOME, name: "dome.stl" }]]) });
    // as opened: each its own
    assert.equal(P.mainPartFollows(base(), page()), null);
    for (const saved of [false, true]) {
      assert.equal(lookup(P.partFiles(base(), page(), { saved }), file), MAIN);
      assert.equal(lookup(P.partFiles(base(), page(), { saved }), "dome.stl"), DOME);
    }
    for (const [what, edit] of Object.entries(edits)) {
      const doc = base();
      edit(doc);
      assert.equal(P.meshFileOf(doc), "dome.stl", `${file}, ${what}: the first part file is the dome's now`);
      const st0 = page();
      const st = P.mainPartFollows(doc, st0) ?? st0;
      assert.equal(st.meshFile, "dome.stl", `${file}, ${what}: the page's part is the dome`);
      assert.equal(st.mesh, DOME, `${file}, ${what}: the page's part is the dome's bytes`);
      assert.equal(st.meshName, "dome.stl", `${file}, ${what}: the Part line names the dome`);
      for (const saved of [false, true]) {
        const files = P.partFiles(doc, st, { saved });
        const at = `${file}, ${what}, ${saved ? "saved" : "the engine's"}`;
        assert.equal(lookup(files, "dome.stl"), DOME, `${at}: dome.stl is the dome`);
        // (the Part pane leaves vise1's old model in the project, unused: its file keeps its bytes)
        assert.ok(files.every((f) => f.bytes !== MAIN || f.name === file), `${at}: the first part's bytes under its own name only`);
        assert.equal(new Set(files.map((f) => f.name)).size, files.length, `${at}: each name once`);
      }
      // (Undo: the page and the project as they were)
      assert.equal(lookup(P.partFiles(base(), st0), file), MAIN);
      assert.equal(lookup(P.partFiles(base(), st0), "dome.stl"), DOME);
    }
    // the first part still another setup's: kept, under its own name, beside the dome made the page's part
    const doc = base();
    doc.models.push({ id: "setup3_part", kind: "mesh", file });
    doc.setups.push({ id: "setup3", part: ["setup3_part"], operations: [] });
    edits["setup form: as setup2"](doc);
    const st = P.mainPartFollows(doc, page());
    assert.equal(st.mesh, DOME);
    for (const saved of [false, true]) {
      assert.equal(lookup(P.partFiles(doc, st, { saved }), file), MAIN, `${file}: still setup3's, kept`);
      assert.equal(lookup(P.partFiles(doc, st, { saved }), "dome.stl"), DOME);
    }
    // and given back once vise1 has it again
    const back = base();
    const st2 = P.mainPartFollows(back, st);
    assert.equal(st2.mesh, MAIN);
    assert.equal(lookup(P.partFiles(back, st2), "dome.stl"), DOME);
  }
  // a saved project: only the files it names; the main part as it came (a STEP's own bytes), the setups' own as their
  // STLs, but a STEP main part kept beside the new one as its STEP's own bytes (an opened project reads a STEP among the
  // setups' own as a STEP, and gives the engine its STL)
  {
    const doc = { schema_version: "0.2", models: [{ id: "a", kind: "mesh", file: "a.step" }, { id: "b", kind: "mesh", file: "b.stl" }], setups: [{ id: "s1", part: ["a"] }, { id: "s2", part: ["b"] }] };
    const st = { mesh: MAIN, meshFile: "a.step", meshName: "a.step", meshSource: { name: "a.step", bytes: OTHER }, extraMeshes: new Map([["b.stl", { bytes: DOME }], ["gone.stl", { bytes: new Uint8Array([9]) }]]) };
    assert.deepEqual(P.partFiles(doc, st, { saved: true }).map((f) => [f.name, f.bytes]), [["a.step", OTHER], ["b.stl", DOME]]);
    assert.deepEqual(P.partFiles(doc, st).map((f) => f.name), ["a.step", "b.stl", "gone.stl"]);
    // (the STEP's setup given b's part, its model left: a.step a setup's own, the engine given its STL, saved as its STEP's
    // own bytes: saved as its STL under its .step name, it was read as a STEP once made the main part again, "not a STEP
    // file"; made the main part again, its STEP's own bytes saved again)
    doc.setups[0].part = ["b"];
    const kept = P.mainPartFollows(doc, st);
    assert.deepEqual([kept.mesh, kept.meshFile, kept.meshSource], [DOME, "b.stl", null]);
    assert.deepEqual(P.partFiles(doc, kept, { saved: true }).map((f) => [f.name, f.bytes]), [["b.stl", DOME], ["a.step", OTHER]], "a.step saved as the STEP it is");
    assert.equal(lookup(P.partFiles(doc, kept), "a.step"), MAIN, "the engine given its STL");
    // (a.step, a setup's own, scaled: its scaled STL saved, not the STEP it was read from at its old size)
    const SCALED = new Uint8Array([4, 4, 4, 4]);
    assert.equal(typeof P.scaledExtra, "function", "scaledExtra: a setup's own part scaled");
    const scaled = { ...kept, extraMeshes: new Map(kept.extraMeshes).set("a.step", P.scaledExtra(kept.extraMeshes.get("a.step"), SCALED)) };
    assert.equal(lookup(P.partFiles(doc, scaled, { saved: true }), "a.step"), SCALED, "a.step scaled: its scaled STL saved");
    assert.equal(lookup(P.partFiles(doc, scaled), "a.step"), SCALED);
    // (an OpenSCAD part keeps its design when scaled)
    assert.deepEqual(P.scaledExtra({ bytes: MAIN, name: "p.stl", scad: { text: "x" } }, SCALED), { bytes: SCALED, name: "p.stl", scad: { text: "x" } });
    // (the STEP main part scaled: its scaled STL saved, not the STEP's own bytes at its old size)
    assert.equal(typeof P.scaledSource, "function", "scaledSource: the main part's source once it is scaled");
    const big = { ...st, mesh: SCALED, meshSource: P.scaledSource(st.meshSource, SCALED) };
    assert.equal(lookup(P.partFiles(doc, big, { saved: true }), "a.step"), SCALED, "the STEP main part scaled: its scaled STL saved");
    assert.deepEqual(P.scaledSource({ name: "p.scad", bytes: MAIN, scad: { text: "x" } }, SCALED), { name: "p.scad", bytes: SCALED, scad: { text: "x" } }, "an OpenSCAD part keeps its design");
    assert.equal(P.scaledSource(null, SCALED), null);
    doc.setups[0].part = ["a"];
    const again = P.mainPartFollows(doc, kept);
    assert.deepEqual([again.mesh, again.meshFile, again.meshSource?.bytes], [MAIN, "a.step", OTHER]);
    assert.deepEqual(P.partFiles(doc, again, { saved: true }).map((f) => [f.name, f.bytes]), [["a.step", OTHER], ["b.stl", DOME]]);
    // (its model gone too: kept in the page, not saved)
    doc.setups[0].part = ["b"];
    used(doc);
    const unnamed = P.mainPartFollows(doc, st);
    assert.deepEqual([...unnamed.extraMeshes.keys()].sort(), ["a.step", "gone.stl"]);
    assert.deepEqual(P.partFiles(doc, unnamed, { saved: true }).map((f) => [f.name, f.bytes]), [["b.stl", DOME]]);
  }
  // (a model cut and pasted back in the JSON: two writes) the main part's bytes are there again, under its name
  {
    const doc = { schema_version: "0.2", models: [{ id: "relief", kind: "mesh", file: "plaque.stl" }, { id: "d", kind: "mesh", file: "dome.stl" }], setups: [{ id: "vise1", part: ["relief"] }, { id: "setup2", part: ["d"] }] };
    const st0 = { mesh: MAIN, meshFile: "plaque.stl", meshName: "plaque.stl", meshSource: null, extraMeshes: new Map([["dome.stl", { bytes: DOME, name: "dome.stl" }]]) };
    const cut = structuredClone(doc);
    cut.models.shift();
    cut.setups[0].part = [];
    const st1 = P.mainPartFollows(cut, st0);
    assert.equal(st1.mesh, DOME);
    const st2 = P.mainPartFollows(doc, st1);
    assert.deepEqual([st2.mesh, st2.meshFile], [MAIN, "plaque.stl"]);
    assert.equal(lookup(P.partFiles(doc, st2, { saved: true }), "dome.stl"), DOME);
  }
  // (setup 1 given setup 2's part, then a revised part.stl imported: the old part.stl, kept beside the dome, is not read
  // in place of the new one) the main part's bytes win for its file: the form, the stock fit, a setup added, a scale
  // (meshFor, partBytesOf) and the files given the engine and saved
  {
    const NEW = new Uint8Array([7, 7, 7, 7, 7]);
    const doc = { schema_version: "0.2", models: [{ id: "relief", kind: "mesh", file: "part.stl" }, { id: "d", kind: "mesh", file: "dome.stl" }], setups: [{ id: "vise1", part: ["relief"] }, { id: "setup2", part: ["d"] }] };
    const st0 = { mesh: MAIN, meshFile: "part.stl", meshName: "part.stl", meshSource: null, extraMeshes: new Map([["dome.stl", { bytes: DOME, name: "dome.stl" }]]) };
    const swapped = structuredClone(doc);
    edits["setup form: as setup2"](swapped);
    const st1 = P.mainPartFollows(swapped, st0);
    assert.equal(st1.extraMeshes.get("part.stl")?.bytes, MAIN, "the old part kept beside the dome");
    // (the import: every mesh model on the new file, part.stl, its bytes the page's part)
    const imported = structuredClone(swapped);
    for (const m of imported.models) m.file = "part.stl";
    const st2 = { ...st1, mesh: NEW, meshFile: "part.stl", meshName: "part.stl", extraMeshes: P.withMainPart(st1.extraMeshes, "part.stl") };
    assert.ok(!st2.extraMeshes.has("part.stl"), "the old copy gone");
    assert.equal(P.mainPartFollows(imported, st2), null);
    for (const st of [st2, { ...st2, extraMeshes: st1.extraMeshes }]) {
      assert.equal(P.isExtra(st, "part.stl"), false);
      assert.equal(P.partBytesOf(st, "part.stl"), NEW, "the new part read for its file");
      for (const saved of [false, true]) assert.equal(lookup(P.partFiles(imported, st, { saved }), "part.stl"), NEW);
    }
    assert.equal(P.withMainPart(st2.extraMeshes, "part.stl"), st2.extraMeshes, "nothing to take: the same Map");
  }
  // Replace model's new file: a name no other part file has (Bracket.STL for setup 2 while setup 1 is on bracket.stl:
  // bracket_2.stl), its own model's file free to take again
  {
    const doc = { schema_version: "0.2", models: [{ id: "part", kind: "mesh", file: "bracket.stl" }, { id: "s2", kind: "mesh", file: "dome.stl" }], setups: [{ id: "vise1", part: ["part"] }, { id: "setup2", part: ["s2"] }] };
    const extras = new Map([["dome.stl", { bytes: DOME }], ["bracket_2.stl", { bytes: OTHER }]]);
    assert.equal(P.freePartName("bracket", "stl", doc, extras, doc.models[1]), "bracket_3.stl");
    assert.equal(P.freePartName("dome", "stl", doc, extras, doc.models[1]), "dome.stl", "its own file");
    assert.equal(P.freePartName("dome", "stl", doc, extras, doc.models[0]), "dome_2.stl", "another setup's file");
    assert.equal(P.freePartName("bracket", "stl", doc, new Map(), doc.models[0]), "bracket.stl");
    assert.equal(P.freePartName("bracket", "step", doc, extras, null), "bracket.step");
    // (a STEP for setup 2, beside the main part: its STL kept, under an .stl name; for the main part itself, .step)
    const st = { mesh: MAIN, meshFile: "bracket.stl", extraMeshes: extras };
    assert.equal(P.replacementName("bracket", true, doc, st, doc.models[1]), "bracket_3.stl");
    assert.equal(P.replacementName("plate", true, doc, st, doc.models[1]), "plate.stl");
    assert.equal(P.replacementName("plate", true, doc, st, doc.models[0]), "plate.step");
    assert.equal(P.replacementName("plate", true, doc, { mesh: null, meshFile: null, extraMeshes: new Map() }, null), "plate.step");
  }
  // a part file is read as a STEP by what it holds (the main part, a setup's own, as the engine's mesh::is_step): its
  // header found after up to 256 bytes of blank lines, as the engine finds it (a STEP read as an STL: "not an STL file")
  {
    const { isStep } = await import("../step.js");
    const enc = (t) => new TextEncoder().encode(t);
    assert.equal(isStep(enc("ISO-10303-21;\nHEADER;")), true);
    assert.equal(isStep(enc(`${"\n".repeat(100)}ISO-10303-21;\nHEADER;`)), true, "after 100 blank lines");
    assert.equal(isStep(enc(`${" ".repeat(240)}ISO-10303-21;`)), true, "after 240 spaces");
    assert.equal(isStep(enc(`${" ".repeat(300)}ISO-10303-21;`)), false, "past 256 bytes, as the engine");
    assert.equal(isStep(MAIN), false);
    assert.equal(isStep(MAIN, "a.step"), true, "by its name when asked");
  }
  // the legacy Attach mesh input (`#mesh`) with no main part in the page: a project opened without its part.stl (vise1's
  // and setup2's), vise1 then given knob.stl in its form (a setup's own): the file attached fills part.stl, never
  // knob.stl (it took knob.stl's name, and setMesh dropped the knob's own bytes: vise1 planned on the attached part)
  {
    assert.equal(typeof P.attachedPartName, "function", "attachedPartName: the file the Attach mesh input fills");
    const doc = { schema_version: "0.2", models: [{ id: "part", kind: "mesh", file: "knob.stl" }, { id: "s2", kind: "mesh", file: "part.stl" }], setups: [{ id: "vise1", part: ["part"] }, { id: "setup2", part: ["s2"] }] };
    const st = { mesh: null, meshFile: null, extraMeshes: new Map([["knob.stl", { bytes: DOME }]]) };
    assert.equal(P.meshFileOf(doc), "knob.stl");
    assert.equal(P.attachedPartName(doc, st, "dome.stl"), "part.stl", "the file the project names and the page has not");
    // (each named file in the page: a name of its own, never a setup's)
    doc.models[1].file = "knob.stl";
    assert.equal(P.attachedPartName(doc, st, "knob.stl"), "knob_2.stl");
    assert.equal(P.attachedPartName(doc, st, "Dome.STL"), "dome.stl");
    // (as before: the project's first part file, not in the page)
    assert.equal(P.attachedPartName(doc, { ...st, extraMeshes: new Map() }, "dome.stl"), "knob.stl");
    // (a STEP in a file of its own: .step, saved as the STEP it is, as Replace model names it)
    assert.equal(P.attachedPartName(doc, st, "Box.STEP"), "box.step");
    assert.equal(P.attachedPartName({ schema_version: "0.2", models: [], setups: [{ id: "vise1", part: [] }] }, { mesh: null, meshFile: null, extraMeshes: new Map() }, "box.stp"), "box.step");
    // (a missing file only a model no setup uses names: not the one filled)
    const orphan = { schema_version: "0.2", models: [{ id: "old", kind: "mesh", file: "old.stl" }, { id: "part", kind: "mesh", file: "knob.stl" }, { id: "s2", kind: "mesh", file: "part.stl" }], setups: [{ id: "vise1", part: ["part"] }, { id: "setup2", part: ["s2"] }] };
    assert.equal(P.attachedPartName(orphan, st, "dome.stl"), "part.stl", "the file setup2 uses, not the orphan model's");
  }
  console.log("each part file keeps its own bytes OK");
}

// (2026-12-29) File in inches on a relief from an image makes every model of that file reading the same
// relief bigger: also one typed by hand with only its sizes, or its keys in another order (the engine
// fills in base 0, invert and wrap false, max_pixels 300: crates/marcam-core/src/relief.rs). It was
// matched by its JSON text, and left as it was. Another relief of the file, or another file, is not
// made bigger; each model keeps its own keys.
{
  const P = await import("../project.js");
  assert.equal(typeof P.scaleReliefs, "function", "scaleReliefs: File in inches on a relief's models");
  const full = { width: 80, height: 60, depth: 3, base: -4, invert: false, wrap: false, max_pixels: 300 };
  const models = [
    { id: "relief", kind: "mesh", file: "p.png", image: { ...full } },
    { id: "typed", kind: "mesh", file: "p.png", image: { depth: 3, height: 60, width: 80, base: -4 } },
    { id: "deeper", kind: "mesh", file: "p.png", image: { ...full, depth: 2 } },
    { id: "finer", kind: "mesh", file: "p.png", image: { ...full, max_pixels: 600 } },
    { id: "inverted", kind: "mesh", file: "p.png", image: { width: 80, height: 60, depth: 3, base: -4, invert: true } },
    { id: "other", kind: "mesh", file: "q.png", image: { ...full } },
    { id: "stl", kind: "mesh", file: "p.png" },
  ];
  const before = structuredClone(models);
  P.scaleReliefs(models, models[0], 25.4);
  assert.deepEqual(models[0].image, { ...full, width: 2032, height: 1524, depth: 76.2, base: -101.6 });
  assert.deepEqual(models[1].image, { depth: 76.2, height: 1524, width: 2032, base: -101.6 }, "typed by hand: made bigger, its own keys");
  assert.deepEqual(Object.keys(models[1].image), ["depth", "height", "width", "base"]);
  for (let i = 2; i < models.length; i++) assert.deepEqual(models[i], before[i], models[i].id);
  // (base left out is base 0; invert and wrap false said or not)
  const bare = [{ id: "a", kind: "mesh", file: "p.png", image: { width: 10, height: 8, depth: 1, base: 0, wrap: false } }, { id: "b", kind: "mesh", file: "p.png", image: { width: 10, height: 8, depth: 1, invert: false } }];
  P.scaleReliefs(bare, bare[0], 2);
  assert.deepEqual(bare[0].image, { width: 20, height: 16, depth: 2, base: 0, wrap: false });
  assert.deepEqual(bare[1].image, { width: 20, height: 16, depth: 2, invert: false });
  console.log("File in inches: every model of the same relief OK");
}

// (Mar, 2026-12-29: "Show a red error when a setup's STEP file can't be read") the red line for a setup's own STEP that
// the reader could not read names the setups that use it, by name and id, and the file, with the reader's reason
{
  const P = await import("../project.js");
  assert.equal(typeof P.stepReadError, "function", "stepReadError: the red line for a setup's STEP not read");
  const project = {
    models: [{ id: "part", kind: "mesh", file: "dome.stl" }, { id: "p2", kind: "mesh", file: "bad.step" }, { id: "prof", kind: "profile" }],
    setups: [
      { id: "vise1", name: "Vise", part: ["part"] },
      { id: "setup2", name: "Setup 2", part: ["p2"] },
      { id: "setup3", part: ["p2"] },
      { id: "setup4", name: "Stocked", part: ["prof"], stock: { shape: "file", file: "bad.step" } },
    ],
  };
  assert.deepEqual(P.setupsUsing(project, "bad.step").map((s) => s.id), ["setup2", "setup3", "setup4"]);
  assert.deepEqual(P.setupsUsing(project, "dome.stl").map((s) => s.id), ["vise1"]);
  assert.deepEqual(P.setupsUsing(project, "none.step"), []);
  assert.equal(P.setupLabel({ id: "setup2", name: "Setup 2" }), "Setup 2 (setup2)");
  assert.equal(P.setupLabel({ id: "setup3" }), "setup3", "no name: its id alone");
  assert.equal(P.setupLabel({ id: "setup3", name: "setup3" }), "setup3", "its name its id: said once");
  assert.equal(P.stepReadError([project.setups[1]], "bad.step", "no DATA section"), "Setup 2 (setup2): bad.step can't be read as a STEP file: no DATA section");
  assert.equal(P.stepReadError(P.setupsUsing(project, "bad.step"), "bad.step", "x"), "Setup 2 (setup2), setup3, Stocked (setup4): bad.step can't be read as a STEP file: x");
  assert.equal(P.stepReadError([], "bad.step", "x"), "bad.step can't be read as a STEP file: x", "no setup uses it: the file alone");
  console.log("a setup's STEP not read: its red line OK");
}

// (a setup's STEP not read, its red line) the STEP module not loaded is the module's failure, not the file's: readPart's
// error is marked `stepModule`, and the page then says nothing on open and the old "name: reason" on Replace model
{
  const P = await import("../project.js");
  const hadWindow = "window" in globalThis, wasWindow = globalThis.window, wasFetch = globalThis.fetch;
  globalThis.window ??= globalThis;
  globalThis.fetch = async () => ({ ok: false, status: 404 });
  try {
    const bytes = new TextEncoder().encode("ISO-10303-21;\nHEADER;\nENDSEC;\nDATA;\n#1=CARTESIAN_POINT('',(0.,0.,\n");
    await assert.rejects(P.readPart(bytes, "bad.step"), (e) => e.stepModule === true && /STEP module is not available \(404\)/.test(e.message), "the module missing: marked as the module's");
    const { moduleFailed } = await import("../step.js");
    assert.equal(moduleFailed(new Error("x")).stepModule, true);
    assert.equal(moduleFailed("y").message, "y");
  } finally {
    globalThis.fetch = wasFetch;
    if (hadWindow) globalThis.window = wasWindow;
    else delete globalThis.window;
  }
  console.log("a setup's STEP not read: the STEP module's own failure marked OK");
}
