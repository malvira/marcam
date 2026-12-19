// The tool list's edits (web/toolorder.js): reordering renumbers the tools and the operations
// follow; removing refuses a tool an operation uses, else renumbers the rest. No browser.
import assert from "node:assert/strict";
import { reorderTools, removeTool, usersOf } from "../toolorder.js";

let n = 0;
const t = (name, f) => {
  f();
  n++;
  console.log(`ok ${name}`);
};
const mk = () => ({
  tools: [{ number: 1 }, { number: 2 }, { number: 3 }, { number: 5 }],
  unindexed: [5],
  setups: [
    { id: "s1", tools: [1, 2, 3], operations: [{ id: "op-1", tool: 1 }, { id: "op-2", tool: 3, rest_tool: 2 }] },
    { id: "s2", tools: [2, 5], operations: [{ id: "op-3", tool: 2 }] },
  ],
});

t("reorder: tools swap numbers, operations in every setup and rest tools follow", () => {
  const d = mk();
  reorderTools(d, d.setups[0], [3, 1, 2]);
  assert.deepEqual(d.tools.map((x) => x.number), [2, 3, 1, 5]);
  assert.equal(d.setups[0].operations[0].tool, 2);
  assert.equal(d.setups[0].operations[1].tool, 1);
  assert.equal(d.setups[0].operations[1].rest_tool, 3);
  assert.equal(d.setups[1].operations[0].tool, 3, "an operation of another setup follows its tool");
  assert.deepEqual(d.setups[0].tools, [1, 2, 3]);
  assert.deepEqual(d.setups[1].tools, [3, 5]);
  assert.deepEqual(d.unindexed, [5]);
});
t("reorder: the same order changes nothing; a wrong list throws", () => {
  const d = mk();
  assert.equal(reorderTools(d, d.setups[0], [1, 2, 3]).size, 0);
  assert.throws(() => reorderTools(d, d.setups[0], [1, 2]));
});
t("reorder: unindexed follows its tool", () => {
  const d = mk();
  reorderTools(d, d.setups[1], [5, 2]);
  assert.deepEqual(d.unindexed, [2]);
});
t("remove: refused while an operation uses the tool (tool or rest tool)", () => {
  const d = mk();
  assert.match(removeTool(d, d.setups[0], 3).error, /op-2/);
  assert.match(removeTool(d, d.setups[0], 2).error, /op-2/);
  assert.equal(d.tools.length, 4);
  assert.deepEqual(usersOf(d, 1), ["s1 / op-1"]);
});
t("remove: an unused tool leaves, the ones above move down", () => {
  const d = mk();
  d.setups[0].operations = [{ id: "op-1", tool: 1 }];
  const r = removeTool(d, d.setups[0], 3);
  assert.equal(r.error, undefined);
  assert.deepEqual(d.tools.map((x) => x.number), [1, 2, 4]);
  assert.deepEqual(d.setups[1].tools, [2, 4]);
  assert.deepEqual(d.unindexed, [4]);
});
t("remove: a tool another setup lists stays in the project", () => {
  const d = mk();
  d.setups[1].operations = [];
  d.setups[0].operations = [{ id: "op-1", tool: 1 }];
  removeTool(d, d.setups[0], 2);
  assert.deepEqual(d.tools.map((x) => x.number), [1, 2, 3, 5]);
  assert.deepEqual(d.setups[0].tools, [1, 3]);
});
t("remove: another setup's operation using a tool listed here does not block taking it out here", () => {
  const d = mk();
  d.setups[0].operations = [{ id: "op-1", tool: 1 }];
  d.setups[1].operations = [{ id: "op-3", tool: 3 }];
  assert.equal(removeTool(d, d.setups[0], 3).error, undefined);
  assert.equal(d.tools.length, 4);
  assert.deepEqual(d.setups[0].tools, [1, 2]);
});
t("the finish test's tool follows a reorder and blocks its removal", () => {
  const d = mk();
  d.finish_test = { tool: 3 };
  d.setups[0].operations = [{ id: "op-1", tool: 1 }];
  d.setups[1].tools = [5];
  assert.match(removeTool(d, d.setups[0], 3).error, /finish test/);
  reorderTools(d, d.setups[0], [3, 1, 2]);
  assert.equal(d.finish_test.tool, 1);
});
t("remove: dangling numbers above the removed one shift too, no collision", () => {
  const d = { tools: [{ number: 1 }, { number: 2 }, { number: 4 }], setups: [
    { id: "a", tools: [2], operations: [] }, { id: "b", tools: [1, 4], operations: [{ id: "x", tool: 3 }] }] };
  removeTool(d, d.setups[0], 2);
  assert.deepEqual(d.tools.map((x) => x.number), [1, 3]);
  assert.equal(d.setups[1].operations[0].tool, 2, "the dangling T3 became T2, T4 became T3");
});
console.log(`${n} passed`);
