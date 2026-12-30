// NC exports put in another order (web/exports.js): the default names take the number of their
// place, the person's names stay, and a file written under the old number is said to be so.
// No browser.   node web/tests/exports.test.mjs
import assert from "node:assert/strict";
import { defaultNamed, exportsKey, exportStatus, reorderExports } from "../exports.js";

let n = 0;
const t = (name, f) => {
  f();
  n++;
  console.log(`ok ${name}`);
};
const title = (o) => ({ face: "Facing (3-axis)", pocket: "Pocket", drill: "Drill" })[o.type];
const mk = (...exports) => ({
  operations: [
    { id: "op1", type: "face", tool: 1 },
    { id: "op2", type: "pocket", tool: 2, name: "Deep pocket" },
    { id: "op3", type: "drill", tool: 3 },
  ],
  exports,
});
const given = (name, op, more = {}) => ({ name, operations: [op], given_name: name, ...more });
const three = () => mk(given("1-T1-Facing", "op1"), given("2-T2-Deep_pocket", "op2"), given("3-T3-Drill", "op3"));
const names = (s) => s.exports.map((e) => e.name);

t("the last put first: every default name takes the number of its place", () => {
  const s = three();
  const renamed = reorderExports(s, "3-T3-Drill", "1-T1-Facing", false, title);
  assert.deepEqual(names(s), ["1-T3-Drill", "2-T1-Facing", "3-T2-Deep_pocket"]);
  assert.deepEqual(renamed, [["3-T3-Drill", "1-T3-Drill"], ["1-T1-Facing", "2-T1-Facing"], ["2-T2-Deep_pocket", "3-T2-Deep_pocket"]]);
  assert.deepEqual(s.exports.map((e) => e.operations[0]), ["op3", "op1", "op2"]);
  assert.ok(s.exports.every((e) => e.given_name === e.name));
  // and back: as it was
  reorderExports(s, "1-T3-Drill", "3-T2-Deep_pocket", true, title);
  assert.deepEqual(s, three());
});

t("dropped where it is already, on itself, or on none: nothing changes", () => {
  const s = three();
  assert.equal(reorderExports(s, "1-T1-Facing", "2-T2-Deep_pocket", false, title), null);
  assert.equal(reorderExports(s, "2-T2-Deep_pocket", "1-T1-Facing", true, title), null);
  assert.equal(reorderExports(s, "1-T1-Facing", "1-T1-Facing", true, title), null);
  assert.equal(reorderExports(s, "1-T1-Facing", "gone", true, title), null);
  assert.equal(reorderExports(s, "gone", "1-T1-Facing", true, title), null);
  assert.deepEqual(s, three());
});

t("a name the person typed stays, also one made like a default", () => {
  const s = mk(given("1-T1-Facing", "op1"), { name: "9-T2-Deep_pocket", operations: ["op2"], given_name: "2-T2-Deep_pocket" }, { name: "holes", operations: ["op3"] });
  assert.deepEqual(reorderExports(s, "holes", "1-T1-Facing", false, title), [["1-T1-Facing", "2-T1-Facing"]]);
  assert.deepEqual(names(s), ["holes", "2-T1-Facing", "9-T2-Deep_pocket"]);
  // only typed names: moved, none renamed
  const u = mk({ name: "a", operations: ["op1"] }, { name: "b", operations: ["op2"] });
  assert.deepEqual(reorderExports(u, "b", "a", false, title), []);
  assert.deepEqual(names(u), ["b", "a"]);
});

t("an older project's export: a default name is told by its operations' names", () => {
  const { operations } = mk();
  const is = (name, ...ids) => defaultNamed({ name, operations: ids }, ids.map((id) => operations.find((o) => o.id === id)), title);
  assert.ok(is("1-T1-Facing", "op1"));
  assert.ok(is("2-T1+T2-Facing-2", "op1", "op2"));
  assert.ok(is("4-T2-Deep_pocket", "op1", "op2"));
  assert.ok(!is("1-T1-rough", "op1"));
  assert.ok(!is("1-T1-Facing-old", "op1"));
  assert.ok(!is("1-facing-alone", "op1"));
  assert.ok(!is("Facing", "op1"));
});

t("numbers left with a gap by a deleted export are closed", () => {
  const s = mk(given("2-T2-Deep_pocket", "op2"), given("4-T3-Drill", "op3"));
  reorderExports(s, "4-T3-Drill", "2-T2-Deep_pocket", false, title);
  assert.deepEqual(names(s), ["1-T3-Drill", "2-T2-Deep_pocket"]);
});

t("never a name another export has", () => {
  const s = mk(given("1-T1-Facing", "op1"), { name: "2-T1-Facing", operations: ["op2"], given_name: "x" }, given("3-T3-Drill", "op3"));
  reorderExports(s, "3-T3-Drill", "1-T1-Facing", false, title);
  assert.deepEqual(names(s), ["1-T3-Drill", "2-T1-Facing-2", "2-T1-Facing"]);
});

t("a file written under the old number: out of sync, its old name said; back at its place, in sync", () => {
  const s = mk(given("1-T1-Facing", "op1", { posted: "aa", posted_at: "2026-12-30T10:00:00Z" }), given("2-T2-Deep_pocket", "op2"), given("3-T3-Drill", "op3"));
  reorderExports(s, "1-T1-Facing", "2-T2-Deep_pocket", true, title);
  const e = s.exports[1];
  assert.equal(e.posted_as, "1-T1-Facing");
  assert.ok(!("posted_as" in s.exports[0]), "one never written has no file");
  for (const res of [null, { fingerprint: "bb", lines: 5 }]) {
    const st = exportStatus(e, res);
    assert.equal(st.kind, "stale");
    assert.match(st.long, /under its old number, as 1-T1-Facing\. Write it again as 2-T1-Facing\./);
    assert.doesNotMatch(st.long, /toolpaths changed/);
  }
  assert.equal(exportStatus(e, { refused: "Not written: why" }).long, "Not written: why");
  // moved on: still the name it was written under
  reorderExports(s, "2-T1-Facing", "3-T3-Drill", true, title);
  assert.equal(s.exports[2].posted_as, "1-T1-Facing");
  // back
  reorderExports(s, "3-T1-Facing", s.exports[0].name, false, title);
  assert.equal(s.exports[0].name, "1-T1-Facing");
  assert.ok(!("posted_as" in s.exports[0]));
  assert.equal(exportStatus(s.exports[0], { fingerprint: "aa", lines: 5 }).kind, "ok");
});

t("what the exports are posted from: their order counts, what was written does not", () => {
  const s = three();
  const k = exportsKey(s);
  s.exports[0].posted = "aa";
  assert.equal(exportsKey(s), k);
  s.exports.reverse();
  assert.notEqual(exportsKey(s), k);
  assert.equal(exportsKey(null), exportsKey({}));
});

console.log(`${n} export tests passed`);
