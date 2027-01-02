// Packs of NC exports (web/packs.js): what each is planned as, its edits, and what the engine
// (web/pkg) plans, posts and finds for it. No browser.
//   node web/tests/packs.test.mjs
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { load } from "../pkg/marcam.js";
import { addPack, carryPack, deletePack, FIRST, hasPack, inPackOrder, packsOf, packView, renamePack, setupOfPack } from "../packs.js";

let n = 0;
const t = (name, f) => {
  f();
  n++;
  console.log(`ok ${name}`);
};
const mk = (exports, more = {}) => ({
  id: "s1",
  operations: ["a", "b", "c", "d"].map((id) => ({ id })),
  outputs: [{ name: "one", title: "One", reset_a: false, operations: ["a", "b"] }, { name: "two", title: "Two", reset_a: true, notes: ["hold it"], operations: ["c", "d"] }],
  exports: exports.map(([name, ...operations]) => ({ name, operations })),
  ...more,
});
const order = (s) => s.outputs.map((o) => `${o.name}:${o.operations.join("")}`).join(" ");
const pack = (id, name, ...exports) => ({ id, name, exports: exports.map(([x, ...operations]) => ({ name: x, operations })) });

t("one pack in the operation list's order: the very setup, untouched", () => {
  for (const s of [mk([]), mk([["1", "a"], ["2", "b", "c"]]), mk([["1", "d", "c"]]), mk([["all", "a", "b", "c", "d"], ["again", "b"]])]) assert.equal(setupOfPack(s, FIRST), s);
  const doc = { schema_version: "0.2", setups: [mk([["1", "a"]])] };
  assert.equal(inPackOrder(doc, "s1"), doc);
});

t("the first pack's exports in another order: planned so, a program each; what no export holds comes after", () => {
  const s = mk([["1", "c"], ["2", "a"]]);
  const was = structuredClone(s);
  const p = setupOfPack(s, FIRST, new Set(["one", "two"]));
  assert.equal(order(p), "1:c 2:a one:b two:d");
  assert.deepEqual(p.outputs[0], { name: "1", title: "1", notes: ["hold it"], reset_a: true, operations: ["c"] });
  assert.deepEqual(s, was, "the project is not changed");
  assert.equal(setupOfPack(p, FIRST), p, "done twice, the same");
});

t("an export's operations stay in the list's order, whatever order it names them in", () => {
  assert.equal(order(setupOfPack(mk([["1", "d", "c"], ["2", "b", "a"]]), FIRST)), "1:cd 2:ab");
});

t("an operation in two exports is planned where it comes first; no order fits both: the list's", () => {
  assert.equal(order(setupOfPack(mk([["1", "c"], ["2", "a"], ["3", "c", "d"]]), FIRST)), "1:c 2:a 3:d one:b");
  const s = mk([["1", "c"], ["2", "a", "c"]]);
  assert.equal(setupOfPack(s, FIRST), s);
});

t("two packs: each of its own operations only, in its own order, its exports as the setup's", () => {
  const s = mk([["1", "a"], ["2", "c"]], { packs: [pack("p2", "Other", ["1", "c"], ["2", "b"])], carry_pack: "p2", pack_name: "Main" });
  const one = setupOfPack(s, FIRST), two = setupOfPack(s, "p2");
  assert.equal(order(one), "one:a two:cd", "b is only in the other pack; d in none");
  assert.equal(order(two), "1:c 2:b two:d");
  assert.deepEqual(two.operations.map((o) => o.id), ["b", "c", "d"]);
  assert.deepEqual(two.exports, s.packs[0].exports);
  for (const p of [one, two]) assert.ok(!("packs" in p) && !("carry_pack" in p) && !("pack_name" in p));
  assert.deepEqual(setupOfPack(s, "gone"), one, "a pack that is not there: the first");
});

t("several packs: what no export holds runs after the pack's files, wherever it is in the list", () => {
  const s = mk([["1", "b"], ["2", "d"]], { packs: [pack("p2", "Other", ["1", "d"])] });
  assert.equal(order(setupOfPack(s, FIRST, new Set(["one", "two"]))), "one:b two:d one-2:a two-2:c");
  const files = (x) => order(setupOfPack(x, FIRST, new Set(["one", "two"]), true));
  assert.equal(files(s), "one:b two:d");
  s.packs[0].exports.push({ name: "2", operations: ["a"] });
  assert.equal(files(s), "one:b two:d", "another pack's edit leaves the stock carried on as it was");
  assert.ok(order(setupOfPack(s, FIRST, new Set(["one", "two"]))).startsWith("one:b two:d"));
});

t("an edit to one pack changes nothing another is planned from", () => {
  const s = mk([["1", "a"], ["2", "c"]], { packs: [pack("p2", "Other", ["1", "c"], ["2", "b"])] });
  const was = JSON.stringify(setupOfPack(s, FIRST));
  s.packs[0].exports.reverse();
  s.packs[0].exports[0].name = "x";
  assert.equal(JSON.stringify(setupOfPack(s, FIRST)), was);
});

t("the project: the setup shown by its shown pack, the others by the one that carries on; names never used twice", () => {
  const a = mk([["two", "b"], ["x", "a"]], { carry_pack: "p2", packs: [pack("p2", "Other", ["y", "d"])] });
  const b = { ...mk([["x", "b"], ["y", "a"]]), id: "s2", outputs: [{ name: "three", title: "", operations: ["a", "b"] }] };
  const doc = { schema_version: "0.2", setups: [a, b] };
  assert.equal(order(inPackOrder(doc, "s1").setups[0]), "two-2:b x:a two:c");
  const d = inPackOrder(doc, "s2");
  assert.equal(order(d.setups[0]), "two:d", "carried on: what its files cut, not c, which is in no export");
  const names = inPackOrder(doc, "s1").setups.flatMap((s) => s.outputs.map((o) => o.name));
  assert.equal(new Set(names).size, names.length);
});

t("a copy: another name and id, none of its files written; its exports edited alone", () => {
  const s = mk([["1", "a"]]);
  Object.assign(s.exports[0], { posted: "f", posted_at: "t", posted_as: "0", given_name: "1" });
  assert.equal(addPack(s), "pack2");
  assert.equal(addPack(s, "pack2"), "pack3");
  assert.deepEqual(packsOf(s).map((p) => p.name), ["Pack 1", "Pack 2", "Pack 3"]);
  assert.deepEqual(s.packs[0].exports, [{ name: "1", operations: ["a"], given_name: "1" }]);
  const v = packView(s, "pack2");
  v.exports[0].operations.push("b");
  v.exports = [...v.exports, { name: "2", operations: [] }];
  assert.deepEqual([s.exports.length, s.exports[0].operations.length, s.packs[0].exports.length, s.packs[1].exports.length], [1, 1, 2, 1]);
  assert.equal(packView(s, FIRST), s);
});

t("renamed: not to nothing, nor to another's name", () => {
  const s = mk([]);
  addPack(s);
  assert.ok(renamePack(s, FIRST, " Steel ") && renamePack(s, "pack2", "Brass"));
  assert.deepEqual(packsOf(s).map((p) => p.name), ["Steel", "Brass"]);
  assert.ok(!renamePack(s, "pack2", "steel") && !renamePack(s, "pack2", "  "));
});

t("deleted: the first's place taken by the next; the one left is a setup as before there were packs", () => {
  const s = mk([["1", "a"]], { packs: [pack("p2", "Two", ["9", "b"]), pack("p3", "Three")], carry_pack: "p2" });
  assert.equal(carryPack(s), "p2");
  deletePack(s, FIRST);
  assert.deepEqual([s.exports[0].name, s.pack_name, carryPack(s), hasPack(s, "p2")], ["9", "Two", FIRST, false]);
  s.carry_pack = "p3";
  deletePack(s, "p3");
  assert.ok(!("packs" in s) && !("carry_pack" in s) && !("pack_name" in s));
  deletePack(s, FIRST);
  assert.equal(s.exports.length, 1, "the last is not deleted");
});

// ---- planned by the engine
const at = (p) => new URL(p, import.meta.url);
const cam = await load(readFileSync(at("../pkg/marcam.wasm")));
const open = (name) => cam.checkProject(readFileSync(at(`../../tests/fixtures/${name}`), "utf8")).project;
/** What setup `setup` of `doc` is planned to: its files' G-code, its exports', holder hits. */
function planned(doc, setup) {
  const r = cam.planAndPost(JSON.stringify(doc), "", null, { setup, max_points: 1000 });
  assert.equal(r.error, undefined);
  const sim = cam.simulate(JSON.stringify(doc), { setup }, null);
  assert.equal(sim.error, undefined);
  return {
    files: Object.fromEntries(r.programs.map((p) => [p.name, p.gcode])),
    exports: Object.fromEntries(r.exports.map((e) => [e.name, e.gcode])),
    hits: Object.fromEntries(r.programs.filter((p) => p.collisions?.count).map((p) => [p.name, p.collisions.collisions[0].contact])),
    left: sim.stocks.map((x) => x.collisions?.count ?? 0),
  };
}

t("the project keeps its packs through the engine's check", () => {
  const s = open("export_packs.marcam.toml").setups[0];
  assert.deepEqual(packsOf(s).map((p) => [p.name, p.exports.length]), [["Faced first", 2], ["Pocket first", 3]]);
  s.carry_pack = "pack2";
  const again = cam.checkProject(JSON.stringify({ ...open("export_packs.marcam.toml"), setups: [s] })).project.setups[0];
  assert.deepEqual([again.packs, again.pack_name, again.carry_pack], [s.packs, "Faced first", "pack2"]);
  const plain = cam.checkProject(JSON.stringify(open("export_all.marcam.toml"))).project.setups[0];
  assert.ok(!("packs" in plain) && !("pack_name" in plain) && !("carry_pack" in plain), "one pack: nothing of packs in the project");
});

t("exports in the operation list's order: the G-code byte for byte as without packs; a copy of the pack too", () => {
  const doc = open("export_all.marcam.toml");
  for (const { id } of doc.setups) {
    const was = planned(doc, id);
    assert.equal(inPackOrder(doc, id).setups.find((s) => s.id === id), doc.setups.find((s) => s.id === id));
    // (its slot is in no export: with a second pack it runs after the files)
    if (id === "vise2") continue;
    const two = structuredClone(doc);
    const copy = addPack(two.setups.find((s) => s.id === id));
    for (const p of [FIRST, copy]) {
      const now = planned(inPackOrder(two, id, p), id);
      assert.deepEqual([now.files, now.exports], [was.files, was.exports]);
    }
  }
});

t("the first pack's exports dragged into another order: what is cut and what crashes follow", () => {
  const doc = open("export_packs.marcam.toml");
  const s = doc.setups[0];
  delete s.packs;
  delete s.pack_name;
  const before = planned(inPackOrder(doc, "vise1"), "vise1");
  assert.deepEqual(before.hits, {}, "faced first: the short tool's holder is clear");
  s.exports.reverse();
  const after = planned(inPackOrder(doc, "vise1"), "vise1");
  assert.deepEqual(after.hits, { "2-T2-Pocket": "holder" }, "the pocket first: its holder goes into the stock");
  assert.ok(after.left[0] > 0, "the simulation says so too");
});

t("two packs of the same operations: each its own order, stock and crashes", () => {
  const doc = open("export_packs.marcam.toml");
  const one = planned(inPackOrder(doc, "vise1", FIRST), "vise1"), two = planned(inPackOrder(doc, "vise1", "pack2"), "vise1");
  assert.deepEqual([one.hits, two.hits], [{}, { "1-T2-Pocket": "holder" }]);
  assert.deepEqual(Object.keys(one.exports), ["1-T1-Facing", "2-T2-Pocket"]);
  assert.deepEqual(Object.keys(two.exports), ["1-T2-Pocket", "2-T1-Facing", "3-T1-Ledge"]);
});

t("the next setup starts with what the pack that carries on leaves", () => {
  const doc = open("export_packs.marcam.toml");
  const from = (id) => (doc.setups[0].carry_pack = id, planned(inPackOrder(doc, "vise2"), "vise2").exports["1-T1-Ledge"]);
  const first = from(FIRST), second = from("pack2");
  assert.notEqual(first, second);
  assert.ok(first && second);
});

t("a pack with nothing in it carries on the stock as it came", () => {
  const doc = open("export_packs.marcam.toml");
  doc.setups[0].packs[0].exports = [];
  doc.setups[0].carry_pack = "pack2";
  assert.equal(inPackOrder(doc, "vise2").setups[0].operations.length, 0);
  assert.ok(planned(inPackOrder(doc, "vise2"), "vise2").exports["1-T1-Ledge"]);
});

// (v17.2.x: a pocket, a bore, a contour set down in the stock reads what the files before it cut; on a
// block and on a bar) Each in its own program, in a pack after the clearing and in one before it
const cutters = [{ number: 1, description: "3.175 flat", kind: "flat", diameter: 3.175, flute_length: 12 }];
const feeds = { tool: 1, feed: 300, plunge_feed: 60 };
const setDown = (top, x, y, index_a) => [
  { type: "pocket", rect: [x - 6, y - 4, x + 6, y + 4], depth: 2, step_down: 1, stepover: 0.4 },
  { type: "bore", points: [[x, y]], diameter: 8, depth: 2, helix_pitch: 0.5 },
  { type: "drill", points: [[x, y]], depth: 2, peck: 1, retract: 1 },
  { type: "contour", path: [[x - 6, y - 4], [x + 6, y - 4], [x + 6, y + 4], [x - 6, y + 4], [x - 6, y - 4]], side: "inside", depth: 2, step_down: 1 },
].map((o) => ({ id: "down", index_a, top, ...feeds, ...o }));
const holders = {
  block: { kind: "vise", stock: { shape: "box", min: [0, 0, -20], max: [60, 40, 0] }, holding: { kind: "vise", tailstock: false } },
  bar: { kind: "rotary", stock: { shape: "cylinder", radius: 12.5, length: 40 }, holding: { kind: "rotary_chuck", tailstock: false, chuck: 8 } },
};
const clearing = {
  block: { id: "clear", type: "face", index_a: 0, depth: 4, step_down: 1, stepover: 0.5, ...feeds },
  bar: { id: "clear", type: "pocket", index_a: 60, rect: [-32, -9, -2, 9], depth: 4, step_down: 1, stepover: 0.4, ...feeds },
};
const project = (where, op, packs) => cam.checkProject(JSON.stringify({
  schema_version: "0.2", name: "down", models: [], tools: cutters,
  setups: [{
    id: "s", machine: "makera-z1-4axis", clearance: 3, part: [], spindle_rpm: 12000, ...holders[where],
    operations: [clearing[where], op], outputs: ["clear", "down"].map((id) => ({ name: id, title: id, operations: [id] })), exports: [], ...packs,
  }],
})).project;
const exportsOf = (doc, pack) => {
  const r = cam.planAndPost(JSON.stringify(inPackOrder(doc, "s", pack)), "", null, { setup: "s", max_points: 1000 });
  assert.equal(r.error, undefined);
  return Object.fromEntries(r.exports.map((e) => [e.name, e]));
};
/** Lines of an export that cut. */
const feedsIn = (e) => e.gcode.split("\n").filter((l) => /^G[123]\b/.test(l)).length;

for (const where of ["block", "bar"]) {
  t(`set down in a ${where}'s stock: each pack by what its own files cut before`, () => {
    for (const op of where === "block" ? setDown(-4, 30, 20, 0) : setDown(8.5, -17, 0, 60)) {
      const after = [["1", "clear"], ["2", "down"]], first = [["1", "down"], ["2", "clear"]];
      const alone = pack("p3", "Alone", ["1", "down"]), list = ([...e]) => e.map(([name, ...operations]) => ({ name, operations }));
      const doc = project(where, op, { exports: list(after), packs: [pack("p2", "First", ...first), alone] });
      const a = exportsOf(doc, FIRST), b = exportsOf(doc, "p2"), c = exportsOf(doc, "p3");
      for (const [k, e] of Object.entries({ a2: a["2"], b1: b["1"], c1: c["1"] })) assert.ok(!e.refused && e.gcode, `${op.type} ${k}: ${JSON.stringify(e.refused)}`);
      // what stands above it is cut away where no file of the pack has: the same with no such file
      assert.equal(b["1"].gcode, c["1"].gcode, `${op.type}: first is as alone`);
      if (op.type !== "drill") assert.ok(feedsIn(b["1"]) > feedsIn(a["2"]), `${op.type}: ${feedsIn(b["1"])} lines through the stock, ${feedsIn(a["2"])} from its top`);
      assert.notEqual(a["2"].gcode, b["1"].gcode, op.type);
      // one pack alone, the clearing in none of its files: not written
      const bare = exportsOf(project(where, op, { exports: list([["1", "down"]]) }), FIRST)["1"];
      assert.ok(bare.refused && !bare.gcode, `${op.type}: refused without the clearing`);
      // and planned again from a pack shown before is as planned anew
      assert.equal(exportsOf(doc, FIRST)["2"].gcode, a["2"].gcode);
    }
  });
}

console.log(`${n} pack tests passed`);
