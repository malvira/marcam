// NC exports (Mar: "as Fusion"): a named set of a setup's operations, picked from any of its
// files, written to a .nc file of its own. The engine posts each export with every plan (the
// operations' planned toolpaths, in planning order: what was simulated and checked) with a
// fingerprint of the G-code; the project keeps the fingerprint of what was last written, so the
// tree says, as the toolpaths update in the background, whether the file is still in sync.
//
// Where the browser lets a page write files (Chrome, Edge), the first write asks where to save
// it and later writes go to that same file without asking; elsewhere each write downloads
// <name>.nc.

import { opFileName } from "./project.js";

const DB = "marcam-exports";
const STORE = "handles";

function idb() {
  return new Promise((res, rej) => {
    const r = indexedDB.open(DB, 1);
    r.onupgradeneeded = () => r.result.createObjectStore(STORE);
    r.onsuccess = () => res(r.result);
    r.onerror = () => rej(r.error);
  });
}
async function dbDo(mode, fn) {
  const db = await idb();
  try {
    return await new Promise((res, rej) => {
      const tx = db.transaction(STORE, mode);
      const r = fn(tx.objectStore(STORE));
      tx.oncomplete = () => res(r?.result);
      tx.onerror = () => rej(tx.error);
    });
  } finally {
    db.close();
  }
}
export const getHandle = (k) => dbDo("readonly", (s) => s.get(k)).catch(() => null);
export const putHandle = (k, h) => dbDo("readwrite", (s) => s.put(h, k)).catch(() => {});
const delHandle = (k) => dbDo("readwrite", (s) => s.delete(k)).catch(() => {});

/** Whether writes go to a file the person chose (and stay there). */
export const canPickFile = () => typeof window.showSaveFilePicker === "function";

/** Where an export's chosen file is remembered: the project, the setup, the export. */
export const exportKey = (project, setupId, name) => `${project}|${setupId}|${name}`;

/** The file an export writes to, if one was chosen: its name. */
export async function chosenFile(key) {
  if (!canPickFile()) return null;
  return (await getHandle(key))?.name ?? null;
}

/** An export renamed or deleted: its chosen file follows it, or is forgotten. */
export async function moveChosen(from, to) {
  const h = await getHandle(from);
  await delHandle(from);
  if (h && to) await putHandle(to, h);
  // (a file kept under that name by an export that had it before: not this one's)
  else if (to) await delHandle(to);
}

/** Exports renumbered (`pairs`: [old name, new name]; `keyOf(name)`: its key): a file chosen under
 *  another name of the person's own follows its export. One named after the export (its old number)
 *  does not: the next write asks for a file by the new name, the old file never written over under
 *  a number not its own. (Each stays under its old name too: an Undo gives that name back, and with
 *  it its file.) */
export async function moveChosenAll(pairs, keyOf) {
  // (all read first: one's new name can be another's old one)
  const held = await Promise.all(pairs.map(([from]) => getHandle(keyOf(from))));
  for (const [i, [from, to]] of pairs.entries()) {
    if (held[i] && held[i].name !== `${from}.nc`) await putHandle(keyOf(to), held[i]);
    else await delHandle(keyOf(to));
  }
}

/** An export's name in its parts when it is made as a default one: "1-T1-Facing". */
const NUMBERED = /^\d+-(T|T\d+(?:\+T\d+)*)-(.+)$/;

/** Whether export `e` still has the name the app gave it (`given_name`). One from before that was
 *  kept: when it is made as a default one, of the name of one of its operations (`ops`; a -2, -3...
 *  after it). */
export function defaultNamed(e, ops, title) {
  const m = NUMBERED.exec(e.name);
  if (!m) return false;
  if (e.given_name != null) return e.given_name === e.name;
  return ops.some((o) => {
    const base = opFileName(o, title);
    return !!base && (m[2] === base || (m[2].startsWith(`${base}-`) && /^\d+$/.test(m[2].slice(base.length + 1))));
  });
}

/** (Mar, 2026-12-30: "need to have a way to reorder NC exports by drag and drop") Setup `s`'s
 *  export `name` put before (or `after`) export `target`. The exports that still have their default
 *  name take the number of their place, the rest of the name as it was; names the person gave stay.
 *  A file written stays as it is: `posted_as` keeps the name it was written under. Returns the names
 *  changed, [old, new] each (maybe none), or null when the order stays as it was. */
export function reorderExports(s, name, target, after, title) {
  const list = s.exports || [];
  const moved = list.find((e) => e.name === name);
  if (!moved || name === target || !list.some((e) => e.name === target)) return null;
  const order = list.filter((e) => e !== moved);
  order.splice(order.findIndex((e) => e.name === target) + (after ? 1 : 0), 0, moved);
  if (order.every((e, i) => e === list[i])) return null;
  s.exports = order;
  const own = order.map((e) => defaultNamed(e, e.operations.map((id) => s.operations.find((o) => o.id === id)).filter(Boolean), title));
  const taken = new Set(order.filter((e, i) => !own[i]).map((e) => e.name));
  const renamed = [];
  order.forEach((e, i) => {
    if (!own[i]) return;
    const [, tools, tail] = NUMBERED.exec(e.name);
    const base = `${i + 1}-${tools}-${tail}`;
    let to = base;
    for (let k = 2; taken.has(to); k++) to = `${base}-${k}`;
    taken.add(to);
    e.given_name = to;
    if (to === e.name) return;
    if (e.posted) e.posted_as ??= e.name;
    if (e.posted_as === to) delete e.posted_as;
    renamed.push([e.name, to]);
    e.name = to;
  });
  return renamed;
}

/** What setup `s`'s exports are posted from besides the toolpaths: their names, operations and
 *  order (an export may need an operation one before it holds). */
export const exportsKey = (s) => JSON.stringify((s?.exports || []).map((e) => [e.name, e.operations]));

function when(iso) {
  if (!iso) return "";
  const d = new Date(iso);
  if (Number.isNaN(+d)) return "";
  const today = new Date().toDateString() === d.toDateString();
  return today ? `at ${d.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" })}` : `on ${d.toLocaleDateString([], { month: "short", day: "numeric" })} ${d.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" })}`;
}

/** An export's state against the toolpaths planned for its setup (`res`: the plan's export
 *  entry, or null before the setup is planned): kind (ok, stale, new, empty, unknown), a
 *  short text for the tree and a sentence for its details. */
export function exportStatus(ex, res) {
  const file = `${ex.name}.nc`;
  const at = when(ex.posted_at);
  const missing = res?.missing?.length ? ` ${res.missing.length} of its operations ${res.missing.length === 1 ? "is" : "are"} not planned (disabled, in error or deleted) and left out.` : "";
  // (renumbered since it was written: the file there has the old number, in its name and its title)
  const old = ex.posted && ex.posted_as && ex.posted_as !== ex.name ? { kind: "stale", text: "⚠ out of sync", long: `Out of sync: written ${at} under its old number, as ${ex.posted_as}. Write it again as ${ex.name}.${missing}` } : null;
  if (!res && old) return old;
  if (!res) return ex.posted ? { kind: "unknown", text: "written", long: `Written ${at}.` } : { kind: "new", text: "not written", long: `Not written yet.` };
  // (machine safety) an operation of it planned on what an operation it leaves out cleared
  if (res.refused) return { kind: "empty", text: "⚠ not written", long: res.refused };
  if (!res.fingerprint) return { kind: "empty", text: "nothing to write", long: `Nothing to write: none of its operations is planned (tick some below, or enable them).` };
  if (!ex.posted) return { kind: "new", text: "not written", long: `Not written yet: ${res.lines.toLocaleString("en")} lines ready.${missing}` };
  if (old) return old;
  if (ex.posted === res.fingerprint) return { kind: "ok", text: "✓ in sync", long: `In sync: ${file} was written ${at} and its operations' toolpaths have not changed since.${missing}` };
  return { kind: "stale", text: "⚠ out of sync", long: `Out of sync: the toolpaths changed since ${file} was written ${at}. Write it again to update the file.${missing}` };
}

/** Write an export: the file is chosen (or its permission asked) at once, while the click
 *  still counts, then its G-code is taken once the toolpaths are current. `current()` gives
 *  the plan's entry for it then. `confirm()` (optional) asks whether to go on (a rapid through
 *  the stock in it; it resolves true at once when there is none): asked only where Cancel leaves
 *  every file as it was. A file chosen anew is asked about first, with the results shown (Chrome
 *  empties the file chosen as its chooser closes; Continue's click opens the chooser), and not
 *  again; a file chosen before (its permission only) or a download is asked about once the
 *  toolpaths are current. `now()` gives its name and key once the toolpaths are current (it may be
 *  renumbered while it waits). Resolves {fingerprint, file, lines}, or null when the person cancelled
 *  the file chooser or the question. */
export async function writeExport({ name, key, pick = false, current, whenSettled, now = null, confirm = null }) {
  let asked = false;
  let handle = null;
  if (canPickFile()) {
    handle = pick ? null : await getHandle(key);
    if (handle) {
      let p = await handle.queryPermission?.({ mode: "readwrite" });
      if (p !== "granted") p = await handle.requestPermission?.({ mode: "readwrite" });
      if (p !== "granted") handle = null;
    }
    if (!handle) {
      if (confirm) {
        if (!(await confirm())) return null;
        asked = true;
      }
      try {
        handle = await window.showSaveFilePicker({ suggestedName: `${name}.nc`, types: [{ description: "G-code", accept: { "text/plain": [".nc", ".gcode", ".tap", ".ngc"] } }] });
      } catch (e) {
        if (e?.name === "AbortError") return null;
        throw e;
      }
    }
  }
  await whenSettled();
  if (now) ({ name, key } = now());
  const r = current();
  if (r?.refused) throw new Error(r.refused);
  if (!r?.fingerprint) throw new Error(`Nothing to write in ${name}.nc: none of its operations is planned.`);
  if (confirm && !asked && !(await confirm())) return null;
  if (handle) {
    const w = await handle.createWritable();
    await w.write(r.gcode);
    await w.close();
    await putHandle(key, handle);
  } else {
    const url = URL.createObjectURL(new Blob([r.gcode], { type: "text/plain" }));
    const a = document.createElement("a");
    a.href = url;
    a.download = `${name}.nc`;
    document.body.appendChild(a);
    a.click();
    a.remove();
    setTimeout(() => URL.revokeObjectURL(url), 60000);
  }
  return { fingerprint: r.fingerprint, file: handle?.name || `${name}.nc`, lines: r.lines };
}
