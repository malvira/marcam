// NC exports the engine does not hand out, whoever asks (the app, the MCP server, a program of
// yours): one with an operation in error, which has no toolpath. With the engine (web/pkg):
// node web/tests/exportrefused.test.mjs
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { load } from "../pkg/marcam.js";

const at = (p) => new URL(`../../${p}`, import.meta.url);
const cam = await load(readFileSync(at("web/pkg/marcam.wasm")));
const doc = cam.checkProject(readFileSync(at("tests/fixtures/rest_facing/rest_facing.marcam.toml"), "utf8")).project;
const s = doc.setups[0], ids = s.outputs.flatMap((o) => o.operations), last = ids.at(-1);
s.exports = [{ name: "all", operations: ids }, { name: "first", operations: [ids[0]] }];
const exportsOf = (d) => {
  const r = cam.planAndPost(JSON.stringify(d), "", null, { setup: s.id, max_points: 1000 });
  assert.ok(!r.error, r.error);
  return r.exports;
};
const change = (f) => {
  const d = structuredClone(doc);
  f(d.setups[0].operations.find((o) => o.id === last));
  return d;
};

const whole = exportsOf(doc);
assert.ok(whole.every((e) => !e.refused && e.fingerprint && e.gcode));
console.log("ok all operations planned: both written");

const broken = change((o) => (o.error = "its picked face is gone"));
const [all, first] = exportsOf(broken);
assert.match(all.refused ?? "", new RegExp(`^Not written: ${last} is not planned \\(its picked face is gone\\)`));
assert.ok(!all.gcode && !all.fingerprint && all.lines === 0);
console.log("ok an operation in error: its export has no G-code, and says which and why");
assert.equal(first.gcode, whole[1].gcode);
assert.equal(first.refused, null);
console.log("ok the export without it is written, as before");

// (posted again without planning, as when an export is renamed)
const again = cam.postExports(JSON.stringify(broken), { setup: s.id });
assert.match(again.exports[0].refused ?? "", /is not planned/);
console.log("ok posted again from the last plan: the same");

const noTool = exportsOf(change((o) => (o.tool = 99)))[0];
assert.match(noTool.refused ?? "", new RegExp(`${last} is not planned \\(its tool T99 is not in the project\\)`));
console.log("ok an operation whose tool is gone: refused too");

// (machine safety) a refused export cut nothing: one after it that counts on its cuts is refused too
const needs = structuredClone(broken);
const n = needs.setups[0];
n.operations.push({ ...structuredClone(doc.setups[0].operations.find((o) => o.id === last)), id: "last2" });
n.outputs.at(-1).operations.push("last2");
n.exports = [{ name: "a", operations: [ids[0], last] }, { name: "b", operations: ["last2"] }];
const [na, nb] = exportsOf(needs);
assert.ok(na.refused);
assert.match(nb.refused ?? "", new RegExp(`last2 skips what ${ids[0]} cleared`));
n.operations.find((o) => o.id === last).enabled = false;
assert.ok(exportsOf(needs).every((e) => !e.refused && e.gcode));
console.log("ok an export after a refused one that counts on its cuts: refused; written once that one is");

const off = exportsOf(change((o) => (o.enabled = false)))[0];
assert.ok(!off.refused && off.gcode && off.missing.join() === last);
const offBroken = exportsOf(change((o) => Object.assign(o, { enabled: false, error: "its picked face is gone" })))[0];
assert.equal(offBroken.gcode, off.gcode);
console.log("ok an operation turned off is left out on purpose: written without it");
console.log("7 refused export tests passed");
