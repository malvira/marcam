// SolidCraft parts in the browser: SolidCraft's exchange crate, in a module of its own
// (crates/marcam-step, built by scripts/build-step-wasm.sh into pkg/marcam_sc.wasm), opens a
// design (.sc, .solidcraft or its JSON), lists its parameters and builds it at new values into a
// binary STL whose facets carry their face numbers (the engine's face regions "s1", "s2", ...,
// as a STEP part's), with each face's SolidCraft name. It runs in a worker that keeps the design
// open, so a second value change recomputes only the features it reaches; the latest values win.
//
// A design opened as SolidCraft saved it (no values asked of it) is shown at once from the model
// saved in it, read by the STEP module (step.js `scSavedToStl`, 28 MB against this module's 96):
// its parameters come when this module has loaded, in the background (`sc.ready`).
//
// What a project keeps is the STL (so every other marcam reads it as any part), the design file
// beside it and only the values that differ from the file's own: see `sidecar`.

const enc = new TextEncoder(), dec = new TextDecoder();

/** Whether `bytes` (or a file named `name`) is a SolidCraft design. */
export function isSolidCraft(bytes, name = "") {
  if (/\.(sc|solidcraft|solvecraft)$/i.test(name)) return true;
  if (!bytes || !/\.json$/i.test(name)) return false;
  const head = dec.decode(bytes.subarray(0, Math.min(bytes.length, 4096))).replace(/^﻿/, "").trimStart();
  return head.startsWith("{") && /"format"\s*:\s*"solidcraft\//.test(head);
}

/** The parameters the fields show first (user parameters, favourites first), and the design's
 *  own dimensions (sketch and feature: behind "Model dimensions"). */
export function groupParams(params) {
  const user = params.filter((p) => p.source === "user" || p.source === "other");
  const dims = params.filter((p) => p.source === "sketch" || p.source === "feature");
  return { favourites: user.filter((p) => p.favourite), rest: user.filter((p) => !p.favourite), dims, favDims: dims.filter((p) => p.favourite) };
}

/** A parameter's value as its field shows it: a plain number in its unit when its expression is
 *  one, else the expression (`width / 2`). */
export function shown(p, values = {}) {
  if (p.name in values) return String(values[p.name]);
  if (p.kind === "text") return p.text ?? unquote(p.expression);
  const plainNumber = /^\s*[+-]?(\d+(\.\d*)?|\.\d+)(e[+-]?\d+)?\s*([a-zA-Zµ°"']+)?\s*$/.exec(p.expression);
  if (plainNumber && p.value != null) return String(+p.value.toFixed(6));
  return p.expression;
}

const unquote = (s = "") => {
  const t = s.trim();
  return /^".*"$/.test(t) ? t.slice(1, -1).replace(/\\"/g, '"').replace(/\\\\/g, "\\") : t;
};

/** A text parameter's text as the design writes it (quoted). */
export const quoted = (t) => `"${String(t).replace(/\\/g, "\\\\").replace(/"/g, '\\"')}"`;

/** The values that differ from the file's own (as their fields show them), for its parameters
 *  only: { name: expression }. */
export function changedValues(params, values = {}) {
  const out = {};
  for (const p of params) {
    if (!(p.name in values)) continue;
    const v = String(values[p.name]).trim();
    if (v === "" || v === shown(p) || v === p.expression) continue;
    out[p.name] = v;
  }
  return out;
}

/** The overrides a build is given: the changed values, a text parameter's quoted. */
export function overrides(params, values = {}) {
  const out = {};
  for (const [k, v] of Object.entries(changedValues(params, values))) {
    const p = params.find((x) => x.name === k);
    out[k] = p?.kind === "text" && !/^\s*".*"\s*$/.test(v) ? quoted(v) : v;
  }
  return out;
}

/** "SolidCraft, 6 parameters, 1 body, 23 faces" */
export function summary(sc, built = sc.built) {
  const n = groupParams(sc.params).favourites.length + groupParams(sc.params).rest.length;
  const b = built?.bodies ?? 0, f = built?.faces ?? 0;
  return `SolidCraft, ${n} parameter${n === 1 ? "" : "s"}, ${b} bod${b === 1 ? "y" : "ies"}, ${f} faces`;
}

// ---------------------------------------------------------------- the worker
let compiled = null;
function load() {
  if (!compiled) {
    compiled = (async () => {
      const res = await fetch(new URL("./pkg/marcam_sc.wasm", import.meta.url));
      if (!res.ok) throw new Error(`the SolidCraft module is not available (${res.status}): build it with scripts/build-step-wasm.sh`);
      return WebAssembly.compile(await res.arrayBuffer());
    })();
    compiled.catch(() => (compiled = null));
  }
  return compiled;
}

/** One worker per design (by its file name and size), kept: its evaluation is reused. */
const workers = new Map();
function workerFor(key) {
  let w = workers.get(key);
  if (w) return w;
  const worker = new Worker(new URL("./solidcraft-worker.js", import.meta.url), { type: "module" });
  w = { worker, next: 1, waiting: new Map(), opened: null, busy: Promise.resolve(), latest: 0 };
  worker.onmessage = ({ data }) => {
    const p = w.waiting.get(data.id);
    if (!p) return;
    w.waiting.delete(data.id);
    if (data.error) p.reject(Object.assign(new Error(data.error.message || String(data.error)), { detail: data.error }));
    else p.resolve(data);
  };
  worker.onerror = (e) => {
    for (const p of w.waiting.values()) p.reject(new Error(e.message || "the SolidCraft worker stopped"));
    w.waiting.clear();
    workers.delete(key);
  };
  workers.set(key, w);
  return w;
}
function ask(w, msg, transfer = []) {
  const id = w.next++;
  return new Promise((resolve, reject) => {
    w.waiting.set(id, { resolve, reject });
    w.worker.postMessage({ ...msg, id }, transfer);
  });
}
const keyOf = (sc) => `${sc.file}\u0000${sc.bytes.length}\u0000${sc.hash || ""}`;

async function opened(sc) {
  const w = workerFor(keyOf(sc));
  if (!w.opened) {
    w.opened = (async () => {
      const module = await load();
      const seed = crypto.getRandomValues(new Uint8Array(32));
      return ask(w, { kind: "open", module, bytes: sc.bytes.slice(), seed });
    })();
    w.opened.catch(() => {
      w.opened = null;
    });
  }
  await w.opened;
  return w;
}

/**
 * The design at `values` (its fields' texts) and configuration row: { stl, info, ms }, info
 * { bodies, faces, triangles, names, face_names, inferred, failures, params }. Builds run one at a
 * time per design; one overtaken by a later call before it starts is skipped (rejected with
 * "superseded"). Throws with SolidCraft's reason (`detail`: its typed error) when the values
 * cannot be built: the part as it was stays.
 */
export async function scBuild(sc, values = {}, { configuration = null, chord = 0.01, signal } = {}) {
  const t0 = performance.now();
  const w = await opened(sc);
  const mine = ++w.latest;
  const run = w.busy.then(async () => {
    if (mine !== w.latest || signal?.aborted) throw new Error("superseded");
    const r = await ask(w, { kind: "build", request: { overrides: overrides(sc.params, values), configuration, chord } });
    return r;
  });
  w.busy = run.catch(() => {});
  let r;
  try {
    r = await run;
  } catch (e) {
    // (the module stopped: the design opened again next time)
    if (/^SolidCraft stopped/.test(e.message)) {
      w.worker.terminate();
      for (const [k, v] of workers) if (v === w) workers.delete(k);
    }
    throw e;
  }
  signal?.throwIfAborted();
  return { stl: r.stl, info: r.info, ms: performance.now() - t0 };
}

/** Its parameters, configurations and active row, from the design module, into `sc`. */
async function readParams(sc) {
  const w = await opened(sc);
  const { info } = await ask(w, { kind: "params" });
  sc.params = info.params;
  sc.configurations = info.configurations || [];
  sc.active = info.active ?? null;
  sc.configuration = sc.active && sc.configurations.some((c) => c.name === sc.active) ? sc.active : null;
}

/** A design's saved model's part as `built` keeps one (its bodies' names from its faces'). */
const savedBuilt = (r) => ({ bodies: new Set(r.face_names.map((n) => n.split("/")[0])).size, faces: r.faces, names: [...new Set(r.face_names.map((n) => n.split("/")[0]))], face_names: r.face_names, inferred: [], failures: [] });

/** A design shown from its saved model has its parameters (or could not have them): the page
 *  is told ("marcam-sc-params", detail: the design, its `bytes` the same as the part's). */
const onParams = (sc) => typeof window !== "undefined" && window.dispatchEvent(new CustomEvent("marcam-sc-params", { detail: sc }));

/** A design opened: its parameters, configurations, and its part as the file has it, or at
 *  `asked` ({ values, configuration }: a project's entry for it). Opened as the file has it, the
 *  part comes from the model saved in it when it has one (the STEP module): then `sc.ready` is the
 *  parameters still coming (`sc.loading` until then, `sc.loadError` if they cannot). */
export async function openSolidCraft(bytes, name, asked = null) {
  const b = bytes instanceof Uint8Array ? bytes : new Uint8Array(bytes);
  const hash = await digest(b);
  const sc = { file: name, bytes: b, hash, params: [], configurations: [], active: null, configuration: null, values: {} };
  // (as saved: nothing asked of it but the design itself)
  const asSaved = !asked || (!Object.keys(asked.values || {}).length && asked.configuration === undefined);
  if (asSaved) {
    try {
      const { scSavedToStl } = await import("./step.js");
      const r = await scSavedToStl(b);
      sc.built = savedBuilt(r);
      sc.loading = true;
      sc.ready = readParams(sc).then(
        () => {
          sc.loading = false;
          onParams(sc);
        },
        (e) => {
          sc.loading = false;
          sc.loadError = e.message || String(e);
          onParams(sc);
        },
      );
      return { ...sc, stl: r.stl };
    } catch {
      // (no saved model of its own document: built by the design module)
    }
  }
  await readParams(sc);
  if (asked) {
    if (asked.configuration !== undefined) sc.configuration = asked.configuration ?? null;
    sc.values = changedValues(sc.params, asked.values || {});
  }
  const r = await scBuild(sc, sc.values, { configuration: sc.configuration });
  sc.built = slim(r.info);
  return { ...sc, stl: r.stl };
}

/** What is kept of a build: its counts and face names (no parameters: the design has them). */
export const slim = (info) => ({ bodies: info.bodies, faces: info.faces, names: info.names, face_names: info.face_names, inferred: info.inferred, failures: info.failures || [] });

async function digest(bytes) {
  try {
    const d = new Uint8Array(await crypto.subtle.digest("SHA-256", bytes));
    return [...d.subarray(0, 8)].map((x) => x.toString(16).padStart(2, "0")).join("");
  } catch {
    return "";
  }
}

// ---------------------------------------------------------------- in a project
const extOf = (file) => (/\.json$/i.test(file) ? ".solidcraft.json" : /\.solidcraft$/i.test(file) ? ".solidcraft" : ".sc");

/** The design's file in a bundle, beside part `stl`. */
export const designName = (stl, sc) => `${stl.replace(/\.stl$/i, "")}${extOf(sc.file)}`;

/** A project's part file that is a design itself (a project the command line made: `file =
 *  "bracket.sc"`): the name its STL takes in the page, which keeps the design beside it as it
 *  does for a design imported ("bracket.stl"), not one of `taken`. */
export function stlNameFor(file, taken = new Set()) {
  const base = file.replace(/\.(solidcraft\.json|sc|solidcraft|solvecraft|json)$/i, "");
  let name = `${base}.stl`;
  for (let k = 2; taken.has(name); k++) name = `${base}_${k}.stl`;
  return name;
}

/** The project's part entry's `solidcraft` key: the design beside the part, the values that
 *  differ from the file's own, the configuration row. */
export function projectEntry(stl, sc) {
  return { file: designName(stl, sc), values: changedValues(sc.params, sc.values), ...(sc.configuration ? { configuration: sc.configuration } : {}) };
}

/** The files a bundle keeps beside the part `stl` ("x.stl"): the design as it is, and what was
 *  asked of it (the changed values, the configuration row, the faces' names as built). */
export function sidecar(stl, sc) {
  const base = stl.replace(/\.stl$/i, "");
  const design = designName(stl, sc);
  const info = {
    version: 1, part: stl, file: sc.file, design, configuration: sc.configuration ?? null, active: sc.active ?? null,
    values: changedValues(sc.params, sc.values), params: sc.params, configurations: sc.configurations, built: sc.built || null,
  };
  return [
    { name: design, bytes: sc.bytes },
    { name: `${base}.sc.json`, bytes: enc.encode(JSON.stringify(info, null, 1)) },
  ];
}

/** Read back: the design of part `stl` from a bundle's files ([{ name, bytes }]), or null. */
export function fromSidecar(stl, files) {
  const base = stl.replace(/\.stl$/i, "");
  const info = files.find((f) => f.name === `${base}.sc.json`);
  if (!info) return null;
  try {
    const j = JSON.parse(dec.decode(info.bytes));
    if (j.version !== 1 || j.part !== stl || !Array.isArray(j.params)) return null;
    const src = files.find((f) => f.name === j.design);
    if (!src) return null;
    return {
      file: j.file || src.name, bytes: src.bytes, hash: "", params: j.params, configurations: j.configurations || [], active: j.active ?? null,
      configuration: j.configuration ?? null, values: j.values || {}, built: j.built || null,
    };
  } catch {
    return null;
  }
}

/** The faces' SolidCraft names of the face ids a pick covers ("s3" → "Body1/F3:+z"); null when
 *  any has none. */
export function namesOf(built, ids = []) {
  if (!built?.face_names?.length || !ids.length) return null;
  const out = [];
  for (const id of ids) {
    const m = /^s(\d+)$/.exec(id);
    const n = m && built.face_names[+m[1] - 1];
    if (!n) return null;
    out.push(n);
  }
  return out;
}

if (typeof window !== "undefined") window.__marcam = Object.assign(window.__marcam || {}, { solidcraft: { loaded: () => !!compiled, workers: () => workers.size } });
