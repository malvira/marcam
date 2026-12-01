// Unit tests of web/scad.js's pure parts.   node web/tests/scad.test.mjs
import assert from "node:assert/strict";
import { changedValues, fromSidecar, hasPreview, previewText, isScad, parseField, readParams, renderArgs, saidOf, scadLiteral, sidecar } from "../scad.js";

assert.ok(isScad("a.SCAD") && !isScad("a.stl"));
assert.equal(scadLiteral([1, -2.5, true, 'a"b\\c\n']), '[1,-2.5,true,"a\\"b\\\\c\\n"]');
assert.throws(() => scadLiteral(NaN));

// OpenSCAD's own list of a file's Customizer variables (--export-format=param)
const params = readParams(JSON.stringify({
  parameters: [
    { group: "Sizes", initial: 10, max: 20, min: 5, name: "w", step: 0.5, type: "number", caption: "Width" },
    { initial: "hi", name: "label", maxLength: 8, type: "string" },
    { group: "Sizes", initial: [1, 2, 3], name: "at", step: 1, type: "number" },
    { group: "Sizes", initial: true, name: "lid", type: "boolean" },
    { group: "Sizes", initial: 2, name: "n", type: "number", options: [{ name: "One", value: 1 }, { name: "Two", value: 2 }] },
  ],
}));
assert.deepEqual(params.map((p) => p.group), ["Sizes", "Parameters", "Sizes", "Sizes", "Sizes"]);
const [w, label, v3, lid] = params;
assert.equal(parseField(w, "12.5"), 12.5);
for (const t of ["", "-", "abc", "4", "21"]) assert.equal(parseField(w, t), undefined, t);
assert.deepEqual(parseField(v3, ["1", "0", "-2"]), [1, 0, -2]);
assert.equal(parseField(v3, ["1", "", "3"]), undefined);
assert.equal(parseField(lid, false), false);
assert.equal(parseField(label, "8"), "8");

// only what differs from the file is given to OpenSCAD, and only its own variables
assert.deepEqual(changedValues(params, { w: 10, at: [1, 2, 4], other: 1, lid: false }), { at: [1, 2, 4], lid: false });
const args = renderArgs(params, { at: [1, 2, 4], label: "a b" });
assert.deepEqual(args.slice(-4), ["-D", 'label="a b"', "-D", "at=[1,2,4]"]);
// (the quick look: $preview from the first line, the file's line numbers kept)
assert.equal(previewText("c = $preview;"), "$preview=true; c = $preview;");
assert.ok(hasPreview("if ($preview) x();") && !hasPreview("preview = 1;"));
assert.deepEqual(saidOf(["ECHO: 1", "WARNING: x", "Vertices: 8", "ERROR: y"]), ["WARNING: x", "ERROR: y"]);

// what a project keeps beside the STL, read back
const scad = { file: "My part.scad", text: "w = 10; // é\ncube(w);", params, values: { w: 12, n: 2 } };
const files = sidecar("my-part.stl", scad);
assert.deepEqual(files.map((f) => f.name), ["my-part.scad", "my-part.scad.json"]);
assert.deepEqual(fromSidecar("my-part.stl", files), { ...scad, values: { w: 12 }, log: [] });
assert.equal(fromSidecar("other.stl", files), null);
assert.equal(fromSidecar("my-part.stl", [files[0], { name: files[1].name, bytes: new TextEncoder().encode("{") }]), null);
console.log("scad.js: ok");
