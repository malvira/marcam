// (Mar: "the tool list needs a remove button per tool and drag-and-drop reordering; reordering
// renumbers the tool index") Pure edits of a project's tool numbers, no browser: the operations,
// the setups' tool lists and the unindexed list follow their tool to its new T number.

/** Every tool number an operation refers to: its tool and its rest-machining tool. */
const OPS = (doc) => (doc.setups || []).flatMap((s) => s.operations || []);

/** Apply `map` (old number -> new number) everywhere the project refers to a tool number. */
export function renumber(doc, map) {
  const to = (n) => (map.has(n) ? map.get(n) : n);
  for (const t of doc.tools || []) t.number = to(t.number);
  for (const o of OPS(doc)) {
    if (o.tool != null) o.tool = to(o.tool);
    if (o.rest_tool) o.rest_tool = to(o.rest_tool);
  }
  for (const s of doc.setups || []) if (s.tools) s.tools = [...new Set(s.tools.map(to))].sort((a, b) => a - b);
  if (doc.unindexed) doc.unindexed = doc.unindexed.map(to);
  if (doc.finish_test?.tool != null) doc.finish_test.tool = to(doc.finish_test.tool);
  return doc;
}

/** The numbers of setup `s`'s tools: those it lists and those its operations use, ascending. */
export function setupToolNumbers(s) {
  const ns = new Set([...(s.tools || []), ...(s.operations || []).map((o) => o.tool).filter((n) => n != null)]);
  return [...ns].sort((a, b) => a - b);
}

/** Setup `s`'s tools put in `order` (its numbers, in the new order): they take the numbers they
 *  held, in ascending order, so the first listed becomes the lowest. Operations of every setup
 *  follow. Returns the map old -> new (empty when nothing changed). */
export function reorderTools(doc, s, order) {
  const held = setupToolNumbers(s);
  if (order.length !== held.length || !held.every((n) => order.includes(n))) throw new Error("the order must list the setup's tools");
  const map = new Map();
  order.forEach((old, i) => {
    if (old !== held[i]) map.set(old, held[i]);
  });
  if (map.size) renumber(doc, map);
  return map;
}

/** The operations (as "setup / id") of `setups` that use tool `n`, as tool or rest tool. */
export function usersOf(doc, n, setups = doc.setups || []) {
  const out = [];
  for (const s of setups)
    for (const o of s.operations || []) if (o.tool === n || (o.rest_tool && o.rest_tool === n)) out.push(`${s.name || s.id} / ${o.id}`);
  return out;
}

/** Every tool number the project refers to anywhere. */
function referenced(doc) {
  const ns = new Set((doc.tools || []).map((t) => t.number));
  for (const s of doc.setups || []) {
    for (const x of s.tools || []) ns.add(x);
    for (const o of s.operations || []) {
      if (o.tool != null) ns.add(o.tool);
      if (o.rest_tool) ns.add(o.rest_tool);
    }
  }
  for (const x of doc.unindexed || []) ns.add(x);
  if (doc.finish_test?.tool != null) ns.add(doc.finish_test.tool);
  return ns;
}

/** Take tool `n` out of setup `s`. Refused ({ error }) while an operation of this setup uses it, or
 *  the finish test is of it and no other setup has it. A tool no other setup lists any more leaves
 *  the project, and every number above it (tools, lists, operations) moves down one, so the numbers
 *  have no gap. Returns { map } (old -> new). */
export function removeTool(doc, s, n) {
  const users = usersOf(doc, n, [s]);
  if (users.length) return { error: `T${n} is used by ${users.join(", ")}: change or delete ${users.length === 1 ? "that operation" : "those operations"} first.` };
  const elsewhere = (doc.setups || []).some((x) => x !== s && setupToolNumbers(x).includes(n));
  if (!elsewhere && doc.finish_test?.tool === n) return { error: `T${n} is the tool of the finish test: change the test's tool first.` };
  s.tools = (s.tools || []).filter((x) => x !== n);
  const map = new Map();
  if (!elsewhere) {
    doc.tools = (doc.tools || []).filter((t) => t.number !== n);
    if (doc.unindexed) {
      doc.unindexed = doc.unindexed.filter((x) => x !== n);
      if (!doc.unindexed.length) delete doc.unindexed;
    }
    for (const x of referenced(doc)) if (x > n) map.set(x, x - 1);
    renumber(doc, map);
  }
  return { map };
}
