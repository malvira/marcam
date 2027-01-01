// Packs of NC exports (Mar, 2027-01-01: "a way to make alternate NC export packs for a setup. each
// pack should be considered independant from each other for the ourpose of ordering and stock / crash
// detection"). A setup's exports are its first pack (`exports`, as before there were packs; its name
// in `pack_name`); the others are in `packs`: [{ id, name, exports }]. The operations are the setup's,
// shared by its packs.
//
// Each pack is planned, simulated and checked as what it is: its files run one after another on the
// stock the setup starts with. [`inPackOrder`] gives the engine the setup that way, as its outputs,
// so nothing in the engine knows of packs, and an operation whose toolpath does not depend on those
// before it is taken from the plan cache in every pack.

/** The first pack's id (it has none in the project). */
export const FIRST = "";
/** Whether the first pack too is planned in its exports' order, once that is not the operation
 *  list's. false: always in the operation list's order, as before there were packs. */
export const FIRST_IN_EXPORT_ORDER = true;

/** Setup `s`'s packs, the first one first: [{ id, name, exports }]. */
export const packsOf = (s) => [{ id: FIRST, name: s?.pack_name || "Pack 1", exports: s?.exports || [] }, ...(s?.packs || [])];
/** Whether setup `s` has a pack `id`. */
export const hasPack = (s, id) => id === FIRST || !!s?.packs?.some((p) => p.id === id);
/** The pack whose cut stock the next setup starts with. */
export const carryPack = (s) => (s?.carry_pack && hasPack(s, s.carry_pack) ? s.carry_pack : FIRST);

/** Setup `s` with pack `id`'s exports as its own (read and written there): what edits exports needs
 *  to know of no packs. `s` itself for the first. */
export function packView(s, id) {
  const p = id && s?.packs?.find((x) => x.id === id);
  if (!p) return s;
  return { id: s.id, pack: p.id, operations: s.operations, outputs: s.outputs, get exports() { return p.exports; }, set exports(v) { p.exports = v; } };
}

/** A name or id no pack of `s` has yet: `make(2)`, `make(3)`... */
function unused(s, key, make) {
  const taken = new Set(packsOf(s).map((p) => p[key]));
  let k = 2;
  while (taken.has(make(k))) k++;
  return make(k);
}
/** A new pack of `s`, a copy of pack `from` (none of its files written yet): its id. */
export function addPack(s, from = FIRST) {
  const src = packsOf(s).find((p) => p.id === from);
  const id = unused(s, "id", (k) => `pack${k}`);
  const exports = (src?.exports || []).map(({ posted, posted_at, posted_as, ...e }) => structuredClone(e));
  (s.packs ||= []).push({ id, name: unused(s, "name", (k) => `Pack ${k}`), exports });
  return id;
}
/** Pack `id` of `s` deleted; the first one: the next takes its place, under its own name. Not the
 *  last. Returns the id of the pack to show. */
export function deletePack(s, id) {
  if (!s.packs?.length || !hasPack(s, id)) return id;
  const carried = carryPack(s);
  if (id === FIRST) {
    const next = s.packs.shift();
    s.exports = next.exports;
    s.pack_name = next.name;
    if (carried === next.id) delete s.carry_pack;
  } else {
    s.packs = s.packs.filter((p) => p.id !== id);
    if (carried === id) delete s.carry_pack;
  }
  if (!s.packs.length) {
    delete s.packs;
    delete s.carry_pack;
    delete s.pack_name;
  }
  return FIRST;
}
/** Pack `id` of `s` named `name`: whether it could be (not empty, not another's). */
export function renamePack(s, id, name) {
  name = name.trim();
  if (!name || packsOf(s).some((p) => p.id !== id && p.name.toLowerCase() === name.toLowerCase())) return false;
  if (id === FIRST) s.pack_name = name;
  else s.packs.find((p) => p.id === id).name = name;
  return true;
}

/** Setup `s` as its pack `id` runs: its exports in their order, each operation where it comes first;
 *  within an export in the operation list's order, as it is posted. Operations of another pack only
 *  are not in it. Those in no export of any pack stay, to be seen and simulated: after the exports, so
 *  that no file counts on a cut that no file makes; in a setup with one pack whose exports follow the
 *  operation list, where they are in it, as before there were packs. `s` itself when that is the
 *  operation list as it is. `taken`: the output names used so far. `carried`: run for the stock it
 *  leaves the next setup: of several packs, what its files cut and nothing else. */
export function setupOfPack(s, id, taken = new Set(), carried = false) {
  const pack = packsOf(s).find((p) => p.id === id) || packsOf(s)[0];
  const list = (s.outputs || []).flatMap((o) => o.operations);
  const at = new Map(list.map((op, i) => [op, i]));
  const inList = (e) => e.operations.filter((op) => at.has(op)).sort((a, b) => at.get(a) - at.get(b));
  const mine = new Set(pack.exports.flatMap(inList));
  const elsewhere = new Set(packsOf(s).flatMap((p) => p.exports.flatMap((e) => e.operations)).filter((op) => !mine.has(op)));
  const several = !!s.packs?.length;
  const spare = (op) => !mine.has(op) && !elsewhere.has(op) && !(several && carried);
  const seen = new Set();
  const files = pack.exports.map((e) => ({ e, ops: inList(e).filter((op) => !seen.has(op) && seen.add(op)) }));
  const place = new Map([...seen].map((op, i) => [op, i]));
  const rises = (ops, where) => ops.every((op, i) => !i || where.get(ops[i - 1]) < where.get(op));
  // (an operation in two exports that want it in different places: no order has both, so the list's)
  const asListed = rises([...seen], at) || !pack.exports.every((e) => rises(inList(e), place)) || (pack.id === FIRST && !FIRST_IN_EXPORT_ORDER);
  if (asListed && !several) return s;
  const { packs, pack_name, carry_pack, ...rest } = s;
  const free = (name) => {
    let n = name;
    for (let k = 2; taken.has(n); k++) n = `${name}-${k}`;
    taken.add(n);
    return n;
  };
  // (the setup's own programs, of the operations wanted; a name used already: another)
  const keep = (want, own) => s.outputs.map((o) => ({ ...o, operations: o.operations.filter(want) })).filter((o) => o.operations.length).map((o) => (own ? o : { ...o, name: used.has(o.name) ? free(o.name) : o.name }));
  const used = new Set();
  const ofFile = ({ e, ops }) => {
    const from = s.outputs.filter((o) => ops.some((op) => o.operations.includes(op)));
    const notes = [...new Set(from.flatMap((o) => o.notes || []))];
    const name = free(e.name);
    return { name, title: name, ...(notes.length ? { notes } : {}), reset_a: !!from[0].reset_a, operations: ops };
  };
  let outputs;
  if (!asListed) outputs = [...files.filter((f) => f.ops.length).map(ofFile), ...keep(spare)];
  // (what is in no export comes last in the list too: its programs as they are)
  else if (rises([...list.filter((op) => mine.has(op)), ...list.filter(spare)], at)) outputs = keep((op) => mine.has(op) || spare(op), true);
  else {
    outputs = keep((op) => mine.has(op), true);
    for (const o of outputs) used.add(o.name);
    outputs.push(...keep(spare));
  }
  const run = new Set(outputs.flatMap((o) => o.operations));
  return { ...rest, exports: pack.exports, operations: s.operations.filter((o) => run.has(o.id)), outputs };
}

/** `doc` as it is planned with pack `pack` of setup `setupId` shown, and every other setup's pack that
 *  carries its stock on: `doc` itself when no setup differs. */
export function inPackOrder(doc, setupId, pack = FIRST) {
  if (doc?.schema_version !== "0.2") return doc;
  const taken = new Set(doc.setups.flatMap((s) => (s.outputs || []).map((o) => o.name)));
  const setups = doc.setups.map((s) => setupOfPack(s, s.id === setupId ? pack : carryPack(s), taken, s.id !== setupId));
  return setups.every((s, i) => s === doc.setups[i]) ? doc : { ...doc, setups };
}
