// Export all NC (web/exportall.js): where each setup's files go, what is not written and why, and the
// zip they are downloaded in. No browser.   node web/tests/exportall.test.mjs
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { exportPlaces, whyNot, zipParts } from "../exportall.js";

let n = 0;
const t = (name, f) => {
  f();
  n++;
  console.log(`ok ${name}`);
};
const setup = (id, name, ...exports) => ({ id, name, operations: [], exports: exports.map((x) => ({ name: x, operations: [] })) });
const paths = (doc) => [...exportPlaces(doc).values()].flatMap((m) => [...m.values()].map((x) => x.path));

t("one setup: its exports' own names, in no folder", () => {
  assert.deepEqual(paths({ setups: [setup("s1", "Top", "1-T1-Facing", "holes")] }), ["1-T1-Facing.nc", "holes.nc"]);
});

t("several setups: a folder each, so the same name in two of them is two files", () => {
  assert.deepEqual(paths({ setups: [setup("s1", "Top side", "1-T1-Facing"), setup("s2", "Flip", "1-T1-Facing")] }), ["Top_side/1-T1-Facing.nc", "Flip/1-T1-Facing.nc"]);
});

t("setups named alike, by case only, by what a file name cannot hold, or not at all: folders apart", () => {
  assert.deepEqual(paths({ setups: [setup("s1", "Top", "a"), setup("s2", "TOP", "a"), setup("s3", "Top", "a"), setup("s4", "a/b", "a"), setup("s5", "a:b", "a"), setup("s6", "..", "a"), setup("s7", undefined, "a")] }),
    ["Top/a.nc", "TOP-2/a.nc", "Top-3/a.nc", "a_b/a.nc", "a_b-2/a.nc", "s6/a.nc", "s7/a.nc"]);
});

t("two exports of a setup that differ only in case: two files, never a third one's name", () => {
  assert.deepEqual(paths({ setups: [setup("s1", "Top", "Holes", "holes", "holes-2")] }), ["Holes.nc", "holes-3.nc", "holes-2.nc"]);
});

const s = { operations: [{ id: "a" }, { id: "b", error: "its faces are gone" }, { id: "c", enabled: false }] };
const good = { fingerprint: "x", lines: 3, missing: [] };
t("written: a whole one, and one with an operation turned off", () => {
  assert.equal(whyNot(s, {}, good), null);
  assert.equal(whyNot(s, {}, { ...good, missing: ["c"] }), null);
});
t("not written, and why: paused, refused, an operation in error, nothing planned", () => {
  assert.match(whyNot(s, {}, good, ["a"]), /^a is paused/);
  assert.match(whyNot(s, {}, good, ["a", "b"]), /^a, b are paused/);
  assert.equal(whyNot(s, {}, { refused: "Not written: face1 skips what pocket1 cleared" }), "face1 skips what pocket1 cleared");
  assert.equal(whyNot(s, {}, { ...good, missing: ["b", "c"] }), "b is not planned (its faces are gone).");
  assert.match(whyNot(s, {}, { fingerprint: null, missing: ["c"] }), /^nothing to write/);
  assert.match(whyNot(s, {}, undefined), /^nothing to write/);
});

t("the zip: another program (Python's zipfile) reads every file back byte for byte", () => {
  const files = [{ path: "Top_side/1-T1-Facing.nc", text: "(1-T1-Facing)\nG0 X1\n" }, { path: "Flip/1-T1-Facing.nc", text: "(ø 3 mm)\r\nG1 Y2\r\n" }, { path: "é/vide.nc", text: "" }];
  const dir = mkdtempSync(join(tmpdir(), "marcam-zip-"));
  try {
    const f = join(dir, "a.zip");
    writeFileSync(f, Buffer.concat(zipParts(files, new Date(2027, 0, 1, 12, 30, 20))));
    const py = "import sys,zipfile,json\nz=zipfile.ZipFile(sys.argv[1])\nassert z.testzip() is None\nprint(json.dumps([[i.filename,z.read(i).hex(),list(i.date_time)] for i in z.infolist()]))";
    const r = spawnSync(process.platform === "win32" ? "python" : "python3", ["-c", py, f], { encoding: "utf8" });
    assert.equal(r.status, 0, r.stderr);
    assert.deepEqual(JSON.parse(r.stdout), files.map((x) => [x.path, Buffer.from(x.text).toString("hex"), [2027, 1, 1, 12, 30, 20]]));
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

console.log(`${n} export all tests passed`);
