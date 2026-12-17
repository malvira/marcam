// OpenSCAD parts in the browser: OpenSCAD itself, compiled to WebAssembly (its own official
// build, GPL-2.0, see docs/THIRD-PARTY.md), runs the .scad in a worker. It is a program of its
// own, fetched only when a .scad is opened (scripts/get-openscad.sh puts it in pkg/openscad/):
// a .scad goes in, its Customizer variables and a binary STL come out.
//
// What a project keeps is the STL (so every other marcam reads it as any part), the .scad
// beside it and the variables' values: see `sidecar`.

const enc = new TextEncoder(), dec = new TextDecoder();

export const isScad = (name = "") => /\.scad$/i.test(name);

/** A value as OpenSCAD writes it: numbers, strings, booleans and vectors of them. */
export function scadLiteral(v) {
  if (Array.isArray(v)) return `[${v.map(scadLiteral).join(",")}]`;
  if (typeof v === "number" && Number.isFinite(v)) return String(v);
  if (typeof v === "boolean") return String(v);
  if (typeof v === "string") return `"${v.replace(/\\/g, "\\\\").replace(/"/g, '\\"').replace(/\r/g, "\\r").replace(/\n/g, "\\n").replace(/\t/g, "\\t")}"`;
  throw new Error(`not a value OpenSCAD can be given: ${JSON.stringify(v)}`);
}

const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);

/** The values that differ from the file's own, for its variables only. */
export function changedValues(params, values = {}) {
  const out = {};
  for (const p of params) if (p.name in values && !same(values[p.name], p.initial)) out[p.name] = values[p.name];
  return out;
}

/** The arguments of a run: the part as a binary STL, its variables set. */
export function renderArgs(params, values) {
  const args = ["/part.scad", "-o", "/part.stl", "--export-format=binstl", "--backend=manifold"];
  for (const [k, v] of Object.entries(changedValues(params, values))) args.push("-D", `${k}=${scadLiteral(v)}`);
  return args;
}

/** The file as its quick look: `$preview` true from its first line on. (-D sets it at the file's
 *  end: a variable worked out from it there, as the impeller's `coarse`, was the part's.) */
export const previewText = (text) => `$preview=true; ${text}`;

/** The file's Customizer variables, from OpenSCAD's own list (`--export-format=param`), in the
 *  file's order; [Hidden] ones are not listed. */
export function readParams(json) {
  return (JSON.parse(json).parameters || []).map((p) => ({
    name: p.name,
    group: p.group || "Parameters",
    caption: p.caption || "",
    type: p.type,
    initial: p.initial,
    ...(p.min != null ? { min: p.min } : {}),
    ...(p.max != null ? { max: p.max } : {}),
    ...(p.step != null ? { step: p.step } : {}),
    ...(p.maxLength != null ? { maxLength: p.maxLength } : {}),
    ...(p.options?.length ? { options: p.options } : {}),
  }));
}

/** A field's text (a vector's: its fields' texts) as the variable's value, or undefined when it
 *  is not one (half typed, or past the file's own limits). */
export function parseField(p, text) {
  if (p.type === "boolean") return typeof text === "boolean" ? text : text === "true";
  if (p.type === "string") return String(text);
  const n = (t) => {
    const v = String(t).trim() === "" ? NaN : +t;
    return !Number.isFinite(v) || (p.min != null && v < p.min) || (p.max != null && v > p.max) ? undefined : v;
  };
  if (!Array.isArray(p.initial)) return n(text);
  const vs = (Array.isArray(text) ? text : [text]).map(n);
  return vs.length === p.initial.length && vs.every((v) => v !== undefined) ? vs : undefined;
}

/** What OpenSCAD said that a person needs: its errors and warnings. */
export const saidOf = (log) => log.filter((l) => /^(ERROR|WARNING)/.test(l));

// ---------------------------------------------------------------- running it
let compiled = null;
/** The module, fetched and compiled once per page. */
function load() {
  if (!compiled) {
    compiled = (async () => {
      const res = await fetch(new URL("./pkg/openscad/openscad.wasm", import.meta.url));
      if (!res.ok) throw new Error(`OpenSCAD is not available here (${res.status}): fetch it with scripts/get-openscad.sh`);
      return WebAssembly.compile(await res.arrayBuffer());
    })();
    // a failed load can be tried again
    compiled.catch(() => (compiled = null));
  }
  return compiled;
}

/** One run of OpenSCAD: { out: Uint8Array, log }. `signal` stops it (its worker ended). */
async function run(text, args, outFile, signal) {
  const module = await load();
  signal?.throwIfAborted();
  const w = new Worker(new URL("./scad-worker.js", import.meta.url), { type: "module" });
  try {
    return await new Promise((resolve, reject) => {
      signal?.addEventListener("abort", () => reject(signal.reason), { once: true });
      w.onerror = (e) => reject(new Error(e.message || "OpenSCAD could not be started"));
      w.onmessage = ({ data }) => {
        if (data.error) return reject(new Error(data.error));
        if (data.code || !data.out) {
          const why = data.log.find((l) => /^ERROR/.test(l)) || data.log.filter((l) => l.trim()).pop() || `stopped with code ${data.code}`;
          return reject(Object.assign(new Error(why.replace(/^ERROR: /, "")), { log: data.log }));
        }
        resolve({ out: data.out, log: data.log });
      };
      w.postMessage({ module, text, args, outFile });
    });
  } finally {
    w.terminate();
  }
}

/** The text OpenSCAD is given: CRLF line ends read as LF, as the desktop OpenSCAD on Windows
 *  reads a file. The WebAssembly build takes the bytes as they are, and a CRLF file's Customizer
 *  list came out wrong there: captions and groups a line or more off from their variables, and
 *  variables missing (UltraLightGridfinityBins.scad: 14 of its 22; Mar, 2026-12-14). */
export const scadSource = (text) => text.replace(/\r\n/g, "\n");

/** The variables of a .scad. */
export async function scadParams(text, signal) {
  text = scadSource(text);
  const { out } = await run(text, ["/part.scad", "-o", "/part.json", "--export-format=param"], "/part.json", signal);
  return readParams(dec.decode(out));
}

/** A .scad with `values` as a binary STL: { stl, log, ms }. */
export async function scadToStl(text, params, values = {}, { preview = false, signal } = {}) {
  const t0 = performance.now();
  text = scadSource(text);
  const args = renderArgs(params, values);
  const kept = preview ? null : await keptKey(text, args);
  const had = kept && (await fromKept(kept));
  signal?.throwIfAborted();
  if (had) return { ...had, ms: performance.now() - t0 };
  const { out, log } = await run(preview ? previewText(text) : text, args, "/part.stl", signal);
  if (out.length < 134) throw new Error("the .scad makes no solid");
  if (kept) await keep(kept, out, saidOf(log));
  return { stl: out, log, ms: performance.now() - t0 };
}

// What has been made, kept by the browser: a file that took minutes opens at once the next time.
const KEPT = "marcam-scad-1", KEEP = 12;
async function keptKey(text, args) {
  try {
    if (!globalThis.caches) return null;
    const d = new Uint8Array(await crypto.subtle.digest("SHA-256", enc.encode(JSON.stringify([text, args]))));
    return `https://marcam.invalid/scad/${[...d].map((b) => b.toString(16).padStart(2, "0")).join("")}`;
  } catch {
    return null;
  }
}
async function fromKept(key) {
  try {
    const r = await (await caches.open(KEPT)).match(key);
    if (!r) return null;
    return { stl: new Uint8Array(await r.arrayBuffer()), log: JSON.parse(decodeURIComponent(r.headers.get("x-said") || "%5B%5D")) };
  } catch {
    return null;
  }
}
async function keep(key, stl, said) {
  try {
    const c = await caches.open(KEPT);
    await c.put(key, new Response(stl.slice(), { headers: { "x-said": encodeURIComponent(JSON.stringify(said)).slice(0, 8000) } }));
    for (const k of (await c.keys()).slice(0, -KEEP)) await c.delete(k);
  } catch {}
}

/** Whether the file has a quicker look of its own ($preview), shown before the part itself. */
export const hasPreview = (text) => /\$preview\b/.test(text);

/** A .scad opened: its variables, and its part as the file has it. */
export async function openScad(bytes, name) {
  const text = dec.decode(bytes);
  const params = await scadParams(text);
  const r = await scadToStl(text, params);
  return { file: name, text, params, values: {}, stl: r.stl, log: saidOf(r.log) };
}

// ---------------------------------------------------------------- in a project
/** The files a bundle keeps beside the part `stl` ("x.stl"): the .scad as it is, its values. */
export function sidecar(stl, scad) {
  const base = stl.replace(/\.stl$/i, "");
  const info = { version: 1, part: stl, file: scad.file, values: changedValues(scad.params, scad.values), params: scad.params };
  return [
    { name: `${base}.scad`, bytes: enc.encode(scad.text) },
    { name: `${base}.scad.json`, bytes: enc.encode(JSON.stringify(info, null, 1)) },
  ];
}

/** A scad read back whose variables were listed before `scadSource` (a CRLF file's list was
 *  wrong then): listed again, the values kept for the variables it has. Others as they are. */
export async function relisted(scad) {
  if (!scad || !/\r\n/.test(scad.text)) return scad;
  let params;
  try {
    params = await scadParams(scad.text);
  } catch {
    // (OpenSCAD not here: the part opens as it was saved)
    return scad;
  }
  const values = Object.fromEntries(Object.entries(scad.values || {}).filter(([k]) => params.some((p) => p.name === k)));
  return { ...scad, params, values };
}

/** Read back: the scad of part `stl` from a bundle's files ([{ name, bytes }]), or null. */
export function fromSidecar(stl, files) {
  const base = stl.replace(/\.stl$/i, "");
  const src = files.find((f) => f.name === `${base}.scad`);
  const info = files.find((f) => f.name === `${base}.scad.json`);
  if (!src || !info) return null;
  try {
    const j = JSON.parse(dec.decode(info.bytes));
    if (j.version !== 1 || j.part !== stl || !Array.isArray(j.params)) return null;
    return { file: j.file || src.name, text: dec.decode(src.bytes), params: j.params, values: j.values || {}, log: [] };
  } catch {
    return null;
  }
}

if (typeof window !== "undefined") window.__marcam = Object.assign(window.__marcam || {}, { scad: { loaded: () => !!compiled } });
