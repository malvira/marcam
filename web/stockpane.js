// The setup's Stock and Part in the tree (Mar: "a place to type in the stock dimensions and
// click on the type of stock ... a text pane in the setup tree"): the stock's type in a
// dropdown (a plate, a bar, or what an earlier setup left), that type's sizes, a bar's axis
// in a vise, Fit to part; the rest folded under More. Where the part sits in the stock (and
// a carried piece in the machine) is moved with the 3D view's handles (see handles.js) or
// typed under More.

import { fitBar, kindOf, lyingBar, parseStl, placePart, stockSpecOf, UP_AXIS } from "./project.js";
import { applyPreset, matchingPreset, presetsOf } from "./fixturepresets.js";
import { scaleOf } from "./handles.js";
import { scrubWrap } from "./scrub.js";

const TYPES = [
  ["block", "Plate"],
  ["round", "Round bar"],
  ["square", "Square bar"],
  ["hex", "Hex bar"],
  ["rect", "Rect bar"],
  ["file", "From a file (mesh or OpenSCAD)"],
];
/** (Mar: a stock from a file) where it goes: as in its file, centred on the part, or at the
 *  part's lowest corner (the engine's StockPlace). */
const PLACES = [
  ["as_in_file", "As in its file"],
  ["centred", "Centred on the part"],
  ["lowest_corner", "On the part's lowest corner"],
];
const TURNS = [["none", "no"], ["y180", "left to right (Y)"], ["x180", "front to back (X)"], ["z180", "end for end (Z)"]];
const r3 = (x) => Math.round(x * 1000) / 1000;
const num = (v) => (v === "" || v == null || !Number.isFinite(+v) ? null : +v);

/** The setup whose stock `s` takes (carried), or null. */
export function carriedFrom(doc, s) {
  if (s.stock?.shape !== "from_previous") return null;
  const i = doc.setups.indexOf(s);
  return doc.setups.find((x) => x.id === s.stock.from) || doc.setups[i - 1] || null;
}

/** Rotations as 3x3 matrices (rows), degrees about X, then Y, then Z (R = Rz Ry Rx), as the
 *  engine's carry_mesh::rotation. */
function rotM([ax, ay, az]) {
  const [cx, sx, cy, sy, cz, sz] = [ax, ax, ay, ay, az, az].map((d, i) => (i % 2 ? Math.sin : Math.cos)((d * Math.PI) / 180));
  const rx = [[1, 0, 0], [0, cx, -sx], [0, sx, cx]], ry = [[cy, 0, sy], [0, 1, 0], [-sy, 0, cy]], rz = [[cz, -sz, 0], [sz, cz, 0], [0, 0, 1]];
  return mulM(rz, mulM(ry, rx));
}
function mulM(a, b) {
  return a.map((row) => [0, 1, 2].map((j) => row.reduce((s, v, k) => s + v * b[k][j], 0)));
}
/** The X, Y, Z degrees of rotation `m` (R = Rz Ry Rx), rounded to 1e-3. */
function eulerM(m) {
  const sy = -m[2][0];
  let x, y, z;
  if (Math.abs(sy) < 1 - 1e-9) {
    y = Math.asin(sy);
    x = Math.atan2(m[2][1], m[2][2]);
    z = Math.atan2(m[1][0], m[0][0]);
  } else {
    y = sy > 0 ? Math.PI / 2 : -Math.PI / 2;
    x = Math.atan2(-m[1][2], m[1][1]);
    z = 0;
  }
  return [x, y, z].map((v) => { const d = r3((v * 180) / Math.PI); return Object.is(d, -0) || Math.abs(d) < 1e-9 ? 0 : d; });
}
/** Which axis of the setup before runs along A (the new X) under the carry's turn. */
function carryAxisOf(st) {
  const m = rotM(st.rotate || [0, 0, 0]);
  // the new X's components from the old axes: the row of the matrix
  const row = m[0].map(Math.abs);
  const k = row.indexOf(Math.max(...row));
  return row[k] > 0.999 ? "xyz"[k] : null;
}

/** (On the 4th axis) a carried piece turned by a quick button: `act` = "x" | "y" | "z" (that
 *  axis of the setup before along A), "flip" (end for end), "quarter" (90° about A). Returns
 *  the edit's label. */
export function carryQuick(s, act) {
  const st = s.stock;
  if (st?.shape !== "from_previous") return null;
  let m = rotM(st.rotate || [0, 0, 0]);
  if (act === "x" || act === "y" || act === "z") {
    // the setup before's axis onto X, the others kept in turn
    m = { x: rotM([0, 0, 0]), y: rotM([0, 0, -90]), z: rotM([0, 90, 0]) }[act];
    delete st.turn;
  } else if (act === "flip") m = mulM(rotM([0, 0, 180]), m);
  else if (act === "quarter") m = mulM(rotM([90, 0, 0]), m);
  else return null;
  const e = eulerM(m);
  if (e.some((v) => v)) st.rotate = e;
  else delete st.rotate;
  return act === "flip" ? `Setup "${s.name || s.id}": the piece turned end for end.` : act === "quarter" ? `Setup "${s.name || s.id}": the piece turned 90° about A.` : `Setup "${s.name || s.id}": the setup before's ${act.toUpperCase()} along A.`;
}

/** The mesh model a setup places (its own), or null. */
export function meshModelOf(doc, s) {
  return doc.models.find((m) => s.part?.includes(m.id) && m.kind === "mesh") || null;
}

/** (Mar: "handles to translate and rotate the stock") What the handles in the 3D view can do for
 *  setup `s`'s stock, in the order of the Handles row: "size" (its size fields), "move" (a block's
 *  Position, a file's or a carried piece's Offset) and "turn" (a bar's flats about its axis, the
 *  Turned field; a carried piece's three angles). None for a stock the engine cannot place or turn:
 *  a block only moves (its sides are the axes'), a round bar has nothing to turn, a bar's front
 *  stays at X0. */
export function stockHandleKinds(doc, s) {
  const st = s?.stock;
  if (!st) return [];
  if (carriedFrom(doc, s)) return ["move", "turn"];
  if (st.shape === "file") return st.file ? ["move"] : [];
  if (st.shape === "box") return ["size", "move"];
  const round = st.shape === "cylinder" || st.radius != null;
  const vise = kindOf(s) === "vise";
  return !round && !vise ? ["size", "turn"] : ["size"];
}

/** The handle kind shown: the one asked for if this stock has it, else the first. */
export function stockHandleMode(doc, s, want) {
  const k = stockHandleKinds(doc, s);
  return k.includes(want) ? want : k[0] || null;
}

/** The Handles row of the Stock pane (only where there is a choice). */
function stockHandleRow(doc, s, want) {
  const kinds = stockHandleKinds(doc, s);
  if (kinds.length < 2) return "";
  const on = stockHandleMode(doc, s, want);
  const names = { size: ["Size", "Handles on its faces: its size"], move: ["Position", "Arrows along X, Y and Z: move it"], turn: ["Rotation", "Rings: turn it"] };
  return `<div class="row small handle-modes stock-handle-modes" role="group" aria-label="What the stock's handles in the 3D view do"><span class="muted">Handles</span>${kinds.map((k) => `<button type="button" data-shmode="${k}" class="${k === on ? "on" : ""}" aria-pressed="${k === on}" title="${names[k][1]}">${names[k][0]}</button>`).join("")}</div>`;
}

/** The Stock pane's HTML for setup `s`. */
export function stockPane(doc, s, esc, opts = {}) {
  const kind = kindOf(s);
  const vise = kind === "vise";
  const st = s.stock || {};
  const from = carriedFrom(doc, s);
  const at = doc.setups.indexOf(s);
  const spec = from ? null : stockSpecOf(st);
  const cur = from ? `cut:${from.id}` : st.shape === "file" ? "file" : spec?.shape;
  const opts1 = TYPES.filter(([k]) => vise || k !== "block").map(([k, n]) => `<option value="${k}" ${k === cur ? "selected" : ""}>${n}</option>`);
  for (const x of doc.setups.slice(0, at)) opts1.push(`<option value="cut:${esc(x.id)}" ${`cut:${x.id}` === cur ? "selected" : ""}>Cut result of ${esc(x.name || x.id)}</option>`);
  const f = (id, label, v, title = "") => `<label ${title ? `title="${esc(title)}"` : ""}>${label} ${scrubWrap(`<input id="${id}" type="text" inputmode="decimal" value="${v == null ? "" : r3(v)}" data-scrub data-unit="mm" data-min="0">`)} <span class="u">mm</span></label>`;
  let html = `<div id="stockPane" class="stock-pane" data-setup="${esc(s.id)}"><div class="tree-outname">Stock <span class="muted">${esc(s.name || s.id)}</span></div>
    <label>Stock <select id="stType" aria-label="The stock's type">${opts1.join("")}</select></label>`;
  if (from) {
    html += `<div class="muted small">What ${esc(from.name || from.id)} left, cut, as a mesh: move and turn it in the ${vise ? "vise" : "chuck"} with the handles in the 3D view, under its Part (its part goes with it).</div>`;
    // (Mar: "I can't get it to orient correctly ... the UI makes all of this very unclear") on
    // the 4th axis: which of the setup before's axes runs along A, end for end, a quarter turn
    // about A, and how far it sticks out of the chuck, in plain words, as buttons
    if (!vise) {
      const along = carryAxisOf(st);
      const name = esc(from.name || from.id);
      html += `<div class="carry-quick" id="carryQuick">
        <div class="row small" role="group" aria-label="Which axis of ${name} runs along A"><span class="muted">Along A:</span>${["x", "y", "z"].map((a) => `<button type="button" data-carry-axis="${a}" aria-pressed="${along === a}" class="${along === a ? "on" : ""}" title="${name}'s ${a.toUpperCase()} axis along the 4th axis (A)">${a.toUpperCase()} of ${name}</button>`).join("")}</div>
        <div class="row small"><button type="button" data-carry="flip" title="Turn it end for end: the other end in the chuck">Flip end for end</button>
        <button type="button" data-carry="quarter" title="Turn it a quarter turn about the 4th axis">Turn 90° about A</button></div>
        <label title="How much of it stands out of the chuck (the rest is held)">Stick out ${scrubWrap(`<input id="stStickOut" type="text" inputmode="decimal" value="${opts.length ? r3(Math.max(0, opts.length - (s.holding?.chuck ?? 0))) : ""}" placeholder="${opts.length ? r3(opts.length) : ""}" data-scrub data-unit="mm" data-min="0">`)} <span class="u">mm</span></label>
      </div>`;
    }
  } else if (st.shape === "file") {
    // (Mar: "stock defined by a mesh or an openscad") its file, where it goes, turned and moved;
    // its size is the file's (no Fit to part, no margin)
    html += `<div class="row small stock-file"><span>File <b id="stFileName">${esc(st.file || "none yet")}</b></span> <button type="button" id="stFileImport" title="An STL, 3MF, OpenSCAD or SolidCraft file for the stock">Import...</button> <span class="muted">(.stl / .3mf / .scad / .sc)</span></div>`;
    if (opts.scad && st.file) html += scadFields(st.file, opts.scad, esc);
    if (opts.sc && st.file) html += scFields(st.file, opts.sc, esc);
    html += `<label title="Where the stock goes: as in its file (a blank drawn with the part lines up with it), or by its box">Placed <select id="stPlace" data-seg>${PLACES.map(([v, n]) => `<option value="${v}" ${(st.place || "as_in_file") === v ? "selected" : ""}>${n}</option>`).join("")}</select></label>`;
    const off = st.offset || [0, 0, 0];
    html += `<div class="row small stock-file-off"><span class="muted">Offset</span> ${["X", "Y", "Z"].map((a, i) => `<label>${a} ${scrubWrap(`<input id="stFOff${a}" type="text" inputmode="decimal" value="${r3(off[i])}" data-scrub data-unit="mm" data-default="0">`)}</label>`).join("")} <span class="u">mm</span></div>`;
    html += `<label title="Turned over about its middle">Turned <select id="stFTurn" data-seg>${TURNS.map(([v, n]) => `<option value="${v}" ${(st.turn || "none") === v ? "selected" : ""}>${n}</option>`).join("")}</select></label>`;
    if (st.min && st.max && st.max.some((v, k) => v !== st.min[k])) html += `<div class="muted small" id="stFileSize">Size ${[0, 1, 2].map((k) => r3(st.max[k] - st.min[k])).join(" x ")} mm</div>`;
    html += `<div class="muted small">Simulation, roughing and material left start from this shape.</div>`;
  } else {
    const d = spec?.dims || {};
    if (spec?.shape === "block") {
      html += f("stX", "X", d.x) + f("stY", "Y", d.y) + f("stZ", "Z (height)", d.z);
      // (Mar: "handles to translate ... the stock") where it is: its middle X and Y, its top Z
      const bx = st.min && st.max ? [(st.min[0] + st.max[0]) / 2, (st.min[1] + st.max[1]) / 2, st.max[2]] : [0, 0, 0];
      const pf = (id, a, v, tip) => `<label title="${tip}">${a} ${scrubWrap(`<input id="${id}" type="text" inputmode="decimal" value="${r3(v)}" data-scrub data-unit="mm" data-default="0">`)} <span class="u">mm</span></label>`;
      html += pf("stPX", "Position X", bx[0], "Where the middle of the block is along X (mm)") + pf("stPY", "Position Y", bx[1], "Where the middle of the block is along Y (mm)") + pf("stPZ", "Position Z (top)", bx[2], "Where the top of the block is (Z, mm; 0: the work zero)");
    } else {
      if (spec?.shape === "round") html += f("stDia", "Diameter Ø", d.radius != null ? 2 * d.radius : null);
      if (spec?.shape === "square") html += f("stSide", "Side", d.side);
      if (spec?.shape === "hex") html += f("stAf", "Across flats", d.across_flats);
      if (spec?.shape === "rect") html += f("stW", "Width", d.width) + f("stH", "Height", d.height);
      html += f("stLen", "Length", spec?.length);
      if (spec?.shape !== "round") html += `<label title="Turned about its own axis (0: a flat on top)">Turned ${scrubWrap(`<input id="stAngle" type="text" inputmode="decimal" value="${r3(d.angle || 0)}" data-scrub data-unit="deg" data-default="0">`)} <span class="u">°</span></label>`;
      if (vise) {
        const al = s.holding?.along || "x";
        html += `<label title="Which way the bar lies in the vise (Z: standing up)">Axis <select id="stAlong" data-seg>${["x", "y", "z"].map((a) => `<option value="${a}" ${a === al ? "selected" : ""}>${a.toUpperCase()}${a === "z" ? " (standing)" : ""}</option>`).join("")}</select></label>`;
      }
    }
    // (Mar: "Stock margin field must NOT be hidden under More; put it right alongside the Fit to part
    // button") the margin it leaves beside it
    if (opts.canFit) html += `<div class="row small fit-row"><button type="button" id="stFit" title="The smallest stock of this type round the part, with the margin beside it">Fit to part</button> <label title="Fit to part leaves this much round the part">Margin ${scrubWrap(`<input id="stMargin" type="text" inputmode="decimal" value="${r3(opts.margin ?? (vise ? 2 : 0.5))}" data-scrub data-unit="mm" data-min="0" data-typical="1">`)} <span class="u">mm</span></label></div>`;
  }

  html += stockHandleRow(doc, s, opts.stockHandleMode);
  const typed = [];
  if (from) {
    const rot = st.rotate || [0, 0, 0], off = st.offset || [0, 0, 0];
    typed.push(`<div class="small muted">Turned (degrees about X, then Y, then Z), then moved:</div>`);
    typed.push(["X", "Y", "Z"].map((a, i) => `<label>${a} ${scrubWrap(`<input id="stRot${a}" type="text" inputmode="decimal" value="${r3(rot[i])}" data-scrub data-unit="deg" data-default="0">`)} <span class="u">°</span></label>`).join(""));
    if (vise) typed.push(`<label>Turned over <select id="stTurn" data-seg>${TURNS.map(([v, n]) => `<option value="${v}" ${(st.turn || "none") === v ? "selected" : ""}>${n}</option>`).join("")}</select></label>`);
    typed.push(["X", "Y", "Z"].map((a, i) => `<label>${a} ${scrubWrap(`<input id="stOff${a}" type="text" inputmode="decimal" value="${r3(off[i])}" data-scrub data-unit="mm" data-default="0">`)} <span class="u">mm</span></label>`).join(""));
  }
  if (typed.length) html += `<details class="op-more op-group" id="stTyped"><summary>Advanced: coordinates typed by hand</summary>${typed.join("")}</details>`;
  return html + `</div>`;
}

/** What an OpenSCAD part's render is doing, or what OpenSCAD said. */
export function scadStatus({ scad, run }, esc) {
  if (run?.error) return `<span class="scad-bad">${esc(run.error)} (the part is as it was)</span>`;
  if (run) return "Rendering...";
  const said = scad.log || [];
  return said.length ? esc(said.slice(0, 3).join(" · ")) + (said.length > 3 ? ` (and ${said.length - 3} more)` : "") : "";
}

/** The variables of an OpenSCAD part as fields, in the file's groups (`values`: as asked for).
 *  A field's id is its variable's place in the file (and, of a vector, its number). */
export function scadFields(file, { scad, values, run }, esc) {
  let html = `<div class="scad-fields" id="scadFields" data-file="${esc(file)}"><div class="tree-outname">Variables <span class="muted">${esc(scad.file)}</span></div>
    <div class="small muted" id="scadStatus" role="status">${scadStatus({ scad, run }, esc)}</div>`;
  let group = null;
  scad.params.forEach((p, i) => {
    if (p.group !== group) {
      group = p.group;
      html += `<div class="small scad-group">${esc(group)}</div>`;
    }
    const v = p.name in values ? values[p.name] : p.initial;
    const tip = [p.caption, p.min != null && p.max != null ? `${p.min} to ${p.max}` : p.max != null ? `at most ${p.max}` : "", `in the file: ${Array.isArray(p.initial) ? p.initial.join(", ") : p.initial}`].filter(Boolean).join("; ");
    let field;
    if (p.options) field = `<select id="scad${i}" data-scad="${i}">${p.options.map((o, k) => `<option value="${k}" ${JSON.stringify(o.value) === JSON.stringify(v) ? "selected" : ""}>${esc(o.name)}</option>`).join("")}</select>`;
    else if (p.type === "boolean") field = `<input id="scad${i}" data-scad="${i}" type="checkbox" ${v ? "checked" : ""}>`;
    else if (p.type === "string") field = `<input id="scad${i}" data-scad="${i}" type="text" ${p.maxLength ? `maxlength="${p.maxLength}"` : ""} value="${esc(v)}">`;
    else field = (Array.isArray(v) ? v : [v]).map((n, k) => `<input id="scad${i}${Array.isArray(v) ? `_${k}` : ""}" data-scad="${i}" type="text" inputmode="decimal" value="${n}">`).join(" ");
    html += `<label title="${esc(tip)}">${esc(p.name)} ${field}</label>${p.caption ? `<div class="small muted scad-cap">${esc(p.caption)}</div>` : ""}`;
  });
  if (!scad.params.length) html += `<div class="small muted">No variables in this file (assignments of plain values at its top).</div>`;
  return html + `</div>`;
}

/** What a SolidCraft part's build is doing, or what it is: one line ("SolidCraft, 6 parameters,
 *  1 body, 23 faces"), red with SolidCraft's reason when the values cannot be built. */
export function scStatus({ sc, run }, esc) {
  if (run?.error) return `<span class="scad-bad">${esc(run.error)} (the part is as it was)</span>`;
  if (run) return "Rebuilding...";
  const user = sc.params.filter((p) => p.source === "user" || p.source === "other").length;
  const b = sc.built?.bodies ?? 0, f = sc.built?.faces ?? 0;
  const failed = sc.built?.failures?.length ? ` · ${sc.built.failures.length} feature(s) failed` : "";
  return esc(`SolidCraft, ${user} parameter${user === 1 ? "" : "s"}, ${b} bod${b === 1 ? "y" : "ies"}, ${f} faces${failed}`);
}

const SC_UNITS = { mm: "mm", in: "in", deg: "deg", "°": "deg" };

/** A SolidCraft parameter as a field: a scrub field taking a number in its unit or an expression
 *  (`width / 2`), a text box for a text; its comment as the tooltip and a muted line. */
function scField(p, i, value, bad, esc) {
  const tip = [p.comment, p.source !== "user" ? `${p.source} dimension` : "", `in the file: ${p.expression}`].filter(Boolean).join("; ");
  const unit = p.kind === "text" ? "" : p.display_unit || "";
  let field;
  if (p.kind === "text") field = `<input id="sc${i}" data-sc="${i}" type="text" value="${esc(value)}" class="${bad ? "bad" : ""}">`;
  else
    field = scrubWrap(
      `<input id="sc${i}" data-sc="${i}" type="text" inputmode="decimal" value="${esc(value)}" data-scrub="expr" data-unit="${esc(SC_UNITS[unit] ?? "")}"${p.value != null ? ` data-value="${p.value}"` : ""}${p.kind === "number" && Number.isInteger(p.value) && /^\s*\d+\s*$/.test(p.expression) ? ' data-typical="1"' : ""} class="${bad ? "bad" : ""}">`,
    );
  return `<label class="sc-param" title="${esc(tip)}"><span class="sc-name">${esc(p.name)}</span> ${field} <span class="u">${esc(unit)}</span></label>${p.comment ? `<div class="small muted scad-cap">${esc(p.comment)}</div>` : ""}`;
}

/** The parameters of a SolidCraft part as fields (`asked`: the values and configuration row as
 *  asked for): its configuration row, favourites first then the rest in the design's order, and
 *  the design's own sketch and feature dimensions behind "Model dimensions" (closed by default). */
export function scFields(file, { sc, asked, run, dimsOpen, shown, changed }, esc) {
  const values = asked.values || {};
  const badName = run?.detail?.parameter;
  const user = sc.params.map((p, i) => [p, i]).filter(([p]) => p.source === "user" || p.source === "other");
  const dims = sc.params.map((p, i) => [p, i]).filter(([p]) => p.source === "sketch" || p.source === "feature");
  const favs = user.filter(([p]) => p.favourite), rest = user.filter(([p]) => !p.favourite);
  const one = ([p, i]) => scField(p, i, shown(p, values), badName === p.name, esc);
  let html = `<div class="scad-fields sc-fields" id="scFields" data-file="${esc(file)}"><div class="tree-outname">Parameters <span class="muted">${esc(sc.file)}</span> <button type="button" id="scReset" class="sc-reset" title="Every value back to the file's own">Reset</button></div>
    <div class="small muted" id="scStatus" role="status">${scStatus({ sc, run }, esc)}</div>`;
  if (sc.configurations?.length) {
    const cur = asked.configuration ?? "";
    const row = sc.configurations.find((c) => c.name === cur);
    const edited = row && JSON.stringify(changed(sc.params, values)) !== JSON.stringify(changed(sc.params, row.values));
    html += `<label title="The design's configurations: a row sets its values">Configuration <select id="scConfig"><option value="" ${cur ? "" : "selected"}>(the file's values)</option>${sc.configurations.map((c) => `<option value="${esc(c.name)}" ${c.name === cur ? "selected" : ""}>${esc(c.name)}</option>`).join("")}</select> <span class="small muted" id="scEdited">${edited ? "(edited)" : ""}</span></label>`;
  }
  if (favs.length) html += `<div class="small scad-group">Favourites</div>${favs.map(one).join("")}${rest.length ? `<div class="small scad-group">Parameters</div>` : ""}`;
  html += rest.map(one).join("");
  if (!user.length) html += `<div class="small muted">No parameters of its own in this design: its dimensions are under Model dimensions.</div>`;
  if (dims.length) html += `<details class="op-more sc-dims" id="scDims" ${dimsOpen ? "open" : ""}><summary>Model dimensions (${dims.length})</summary>${dims.map(one).join("")}</details>`;
  return html + `</div>`;
}

/** The Part pane: its model, and where it sits (typed, or the handles in the 3D view). */
export function partPane(doc, s, esc, opts = {}) {
  const m = meshModelOf(doc, s);
  const from = carriedFrom(doc, s);
  let html = `<div id="partPane" class="stock-pane" data-setup="${esc(s.id)}"><div class="tree-outname">Part <span class="muted">${esc(m?.file || (s.part?.length ? "revolved profile" : "no model"))}</span></div>`;
  // (Mar) its bounding box as placed (filled in when the engine says)
  if (m) html += `<div id="ptSize" class="muted small" data-setup="${esc(s.id)}"${!opts.size && opts.sizeMinH ? ` style="min-height:${opts.sizeMinH.toFixed(3)}px"` : ""}${opts.size ? ` title="Size ${esc(opts.size)}"` : ""}>${opts.size ? `Size ${esc(opts.size)}` : "Size ..."}</div>`;
  // (Mar) its model: its own, another setup's, none, or a new file (Replace model)
  if (!from) {
    const own = m ? `<option value="own" selected>its own: ${esc(m.file)}</option>` : s.part?.length ? `<option value="own" selected>its revolved profile</option>` : "";
    const others = (opts.choices || []).map((c) => `<option value="${esc(c.value)}">${esc(c.label)}</option>`).join("");
    html += `<label>Model <select id="ptModel" aria-label="This setup's part">${own}${others}<option value="none" ${s.part?.length ? "" : "selected"}>no model</option></select></label>
      <div class="row small"><button type="button" id="ptReplace" title="${m ? "A new STL, STEP, SCAD or SolidCraft design for the part: its placement, the setups and the operations stay; picked features are found again on it" : "An STL, STEP, SCAD or SolidCraft design for this setup's part: placed on it, its stock fitted round it"}">${m ? "Replace model..." : "Import model..."}</button>
      ${m && !opts.scad && !opts.sc ? '<button type="button" id="ptInch" title="The file was drawn in inches: the part made 25.4 times bigger, its stock fitted again (Undo takes it back)">File in inches (x25.4)</button>' : ""}</div>`;
  }
  // (Mar: "a way in 4th to center up a part"): on the rotary axis, placed in one click
  // (Mar: preset buttons) in the vise: centred or flush in the block, and quarter turns
  const presets = kindOf(s) === "vise" ? `<div class="row small part-presets" role="group" aria-label="Place the part in the block">
      <span class="muted">Position</span>
      <button type="button" data-preset="cx" title="The part's middle at the block's middle in X">Center X</button>
      <button type="button" data-preset="cy" title="The part's middle at the block's middle in Y">Center Y</button>
      <button type="button" data-preset="cxy" title="The part's middle at the block's middle in X and Y">Center XY</button>
      <button type="button" data-preset="top" title="The part's top at the block's top (Z0)">Top flush</button>
      <button type="button" data-preset="bottom" title="The part's bottom at the block's bottom">Bottom flush</button>
      <button type="button" data-preset="cz" title="The part's middle at the block's middle in Z">Center Z</button></div>` + `<div class="row small part-presets" role="group" aria-label="Turn the part a quarter">
      <span class="muted">Rotation</span>
      ${["X", "Y", "Z"].map((a) => `<button type="button" data-preset="turn" data-axis="${a}" data-deg="-90" title="A quarter turn back about ${a}">${a} −90°</button><button type="button" data-preset="turn" data-axis="${a}" data-deg="90" title="A quarter turn about ${a}">${a} +90°</button>`).join("")}
      <button type="button" data-preset="unturn" title="Not turned at all">0°</button></div>` : kindOf(s) !== "vise" ? `<div class="row small part-presets" role="group" aria-label="Place the part on the rotary axis">
      <button type="button" data-preset="axis" title="The part's middle (across X) onto the rotary axis">Center on axis</button>
      <button type="button" data-preset="along" title="The part halfway along the bar">Center along stock</button>
      <button type="button" data-preset="front" title="The part's front at the bar's front face (X0)">Flush to front</button>
      <button type="button" data-preset="back" title="The part's back at the bar's back end">Flush to back</button></div>` : "";
  // (Mar: "missing the quick buttons for part rotation") on the 4th axis too: quarter turns,
  // the part kept on the axis with its front where it was
  const turns = `<div class="row small part-presets" role="group" aria-label="Turn the part a quarter">
      <span class="muted">Rotation</span>
      ${["X", "Y", "Z"].map((a) => `<button type="button" data-preset="turn" data-axis="${a}" data-deg="-90" title="A quarter turn back about ${a}">${a} −90°</button><button type="button" data-preset="turn" data-axis="${a}" data-deg="90" title="A quarter turn about ${a}">${a} +90°</button>`).join("")}
      <button type="button" data-preset="unturn" title="Not turned at all">0°</button></div>`;
  // (carried in the vise: the block is the piece itself; turned a quarter, its stock with it)
  const carriedPresets = kindOf(s) === "vise" ? `<div class="row small part-presets" role="group" aria-label="Turn the part a quarter">
      <span class="muted">Rotation</span>
      ${["X", "Y", "Z"].map((a) => `<button type="button" data-preset="turn" data-axis="${a}" data-deg="-90" title="A quarter turn back about ${a}">${a} −90°</button><button type="button" data-preset="turn" data-axis="${a}" data-deg="90" title="A quarter turn about ${a}">${a} +90°</button>`).join("")}
      <button type="button" data-preset="unturn" title="Not turned at all">0°</button></div>` : presets;
  if (from) return html + `<div class="muted small">It goes with the stock ${esc(from.name || from.id)} left: move and turn them together with the handles in the 3D view.</div>${handleModes(opts.handleMode, false)}${carriedPresets}</div>`;
  if (m && opts.scad) html += scadFields(m.file, opts.scad, esc);
  if (m && opts.sc) html += scFields(m.file, opts.sc, esc);
  if (!m) return html + `<div class="muted small">${s.part?.length ? "A revolved profile stays on the rotary axis." : "This setup has no model: its operations work on the stock."}</div></div>`;
  const t = m.translate || [0, 0, 0], r = m.rotate || [0, 0, 0];
  const rotary = kindOf(s) !== "vise";
  html += `<div class="muted small">Move it in the stock with the handles in the 3D view (its rings: 5° on their ticks, free inside).${rotary ? " On the rotary axis: turned about X; moved along X, or across it off the axis." : ""}</div>${handleModes(opts.handleMode, true)}`;
  // (Mar #30) typed scales, in percent of the file's size, about the part's middle
  if (opts.handleMode === "scale") {
    const k = scaleOf(m).map((v) => +(v * 100).toFixed(2));
    const lock = opts.scaleLock !== false;
    html += `<div class="row small part-scale" role="group" aria-label="Scale the part">
      ${["X", "Y", "Z"].map((a, i) => `<label title="Along ${a}, in percent of the file's size">${a} <input id="ptS${a}" type="text" inputmode="decimal" value="${k[i]}"> <span class="u">%</span></label>`).join("")}
      <label title="X, Y and Z kept equal"><input type="checkbox" id="ptSLock" ${lock ? "checked" : ""}> Locked</label>
      <button type="button" id="ptSReset" title="As in the file, 100% along X, Y and Z" ${k.every((v) => v === 100) ? "disabled" : ""}>Reset to 100%</button></div>`;
  }
  html += `${presets}${rotary ? turns : ""}`;
  html += `<details class="op-more op-group" id="ptMore" ${opts.moreOpen ? "open" : ""}><summary>More</summary>
    <div class="small muted">Moved (mm):</div>${["X", "Y", "Z"].map((a, i) => `<label>${a} <input id="ptT${a}" type="text" inputmode="decimal" value="${r3(t[i])}"></label>`).join("")}
    <div class="small muted">Turned (degrees about X, then Y, then Z):</div>${["X", "Y", "Z"].map((a, i) => `<label>${a} <input id="ptR${a}" type="text" inputmode="decimal" value="${r3(r[i])}"></label>`).join("")}</details>`;
  return html + `</div>`;
}

/** (Mar #30) What the handles in the 3D view do: move, turn or (`scale`: a part of its own)
 *  scale it; one at a time. */
function handleModes(mode, scale) {
  const on = mode === "turn" || (mode === "scale" && scale) ? mode : "move";
  const b = (k, label, title) => `<button type="button" data-hmode="${k}" class="${k === on ? "on" : ""}" aria-pressed="${k === on}" title="${title}">${label}</button>`;
  return `<div class="row small handle-modes" role="group" aria-label="What the handles in the 3D view do">
      <span class="muted">Handles</span>${b("move", "Position", "Arrows along X, Y and Z: move it")}${b("turn", "Rotation", "Rings about X, Y and Z: turn it")}${scale ? b("scale", "Scale", "Cubes on X, Y and Z: scale it along one, the middle one alike along all three") : ""}</div>`;
}

// ------------------------------------------------------------ the fixture (Mar)
/** What holds setup `s`: "vise", "chuck" or "chuck_tailstock". */
export function fixtureOf(s) {
  // (Mar: "a fixturing option that's none, so no fixture")
  if (s.holding?.none) return "none";
  if (kindOf(s) === "vise") return "vise";
  return s.holding?.tailstock ? "chuck_tailstock" : "chuck";
}
export const FIXTURES = { vise: "Vise", chuck: "Chuck", chuck_tailstock: "Chuck + tailstock", none: "None" };
/** The chuck's diameter when none is given (mm): the 4th axis's own. */
export const CHUCK_D = 65;
/** The ways a vise can stand (holding.orientation): which faces its jaws grip, and the fixed jaw's side.
 *  A project saved before orientations has none: its jaws grip the Y faces, fixed at the front. */
export const JAW_ORIENTS = {
  x_left: "Left to right, fixed jaw left",
  x_right: "Left to right, fixed jaw right",
  y_front: "Front to back, fixed jaw front",
  y_back: "Front to back, fixed jaw back",
};

/** The Fixture's pane: its preset (those that fit the setup's type) and its sizes, each
 *  applied as it is typed. */
export function fixturePane(doc, s, esc) {
  const which = fixtureOf(s);
  const h = s.holding || {};
  const opts = (kindOf(s) === "vise" ? ["vise", "none"] : ["chuck", "chuck_tailstock", "none"]).map((k) => `<option value="${k}" ${k === which ? "selected" : ""}>${FIXTURES[k]}</option>`).join("");
  const f = (id, label, v, ph, title) => `<label title="${esc(title)}">${label} <input id="${id}" type="text" inputmode="decimal" value="${v ?? ""}" placeholder="${ph}"> <span class="u">mm</span></label>`;
  let html = `<div id="fixturePane" class="stock-pane" data-setup="${esc(s.id)}"><div class="tree-outname">Fixture <span class="muted">${esc(FIXTURES[which])}</span></div>
    <label>Fixture <select id="fxPreset" aria-label="What holds the stock">${opts}</select></label>`;
  if (which !== "none") {
    // (Mar: "a way to set the defaults and/or have presets") this fixture type's presets, kept in
    // this browser: picking one fills the sizes; the default (★) starts each new setup of the type
    const { names, default: def } = presetsOf(which);
    const cur = matchingPreset(which, h);
    const popts = `<option value="" ${cur ? "" : "selected"}>(none)</option>` + names.map((n) => `<option value="${esc(n)}" ${n === cur ? "selected" : ""}>${n === def ? "★ " : ""}${esc(n)}</option>`).join("");
    html += `<label title="Saved ${esc(FIXTURES[which])} sizes (kept in this browser)">Preset <select id="fxSaved" aria-label="The fixture's preset">${popts}</select></label>
    <span class="fx-presets"><button type="button" id="fxSaveAs" title="Keep these sizes as a preset">Save as…</button> <button type="button" id="fxDelete" title="Delete this preset" aria-label="Delete this preset" ${cur ? "" : "disabled"}>✕</button>
    <label title="New ${esc(FIXTURES[which])} setups start with this preset's sizes"><input type="checkbox" id="fxDefault" ${cur && cur === def ? "checked" : ""} ${cur ? "" : "disabled"}> Default for new setups</label></span>`;
  }
  if (which === "none") {
    // (nothing to size: the sizes typed before are kept for when one is picked again)
  } else if (which === "vise") {
    const o = JAW_ORIENTS[h.orientation] ? h.orientation : "y_front";
    html += `<label title="Which faces the jaws grip, and which jaw is the fixed one (the other closes)">Jaws <select id="fxOrient" aria-label="How the vise's jaws stand">${Object.entries(JAW_ORIENTS).map(([k, t]) => `<option value="${k}" ${k === o ? "selected" : ""}>${t}</option>`).join("")}</select></label>`;
    html += f("fxJawW", "Jaw width", h.jaw_width, "block + 20", "The jaws' length along their faces (X for jaws at the Y faces, Y for jaws at the X faces)");
    html += f("fxJawH", "Jaw height", h.jaw_height, "to the grip", "The jaws' own height (drawn)");
    html += f("fxOpen", "Opening", h.opening, "the block's width", "Between the jaws (across them: X for jaws at the X faces, Y for jaws at the Y faces); empty: gripping the block");
    html += f("fxGrip", "Grip depth", h.jaws, "default", "How deep the jaws grip the stock, up from its bottom");
  } else {
    html += f("fxChuckD", "Chuck Ø", h.chuck_diameter, String(CHUCK_D), "The chuck's diameter: the tool is checked against it");
    html += f("fxChuckL", "Chuck length", h.chuck_length, "30", "The chuck's body behind the bar");
    html += f("fxGripLen", "Jaw grip", h.chuck, "0", "The bar's length held in the chuck's jaws, from its back end");
    if (which === "chuck_tailstock") {
      html += f("fxTailX", "Tailstock at X", h.tailstock_x, "0 (the bar's front)", "Where the tailstock's centre meets the bar");
      html += f("fxDepth", "Centre depth", h.centre_depth, "3", "How deep the tailstock's centre goes into the bar");
    }
  }
  return html + `<div class="muted small">${which === "none" ? "Nothing drawn in the view or checked against the tool." : `${which === "vise" ? "Drawn in the view, and the tool" : "The tool"} checked against it.`}</div></div>`;
}

/** A Fixture pane field (`id`) changed: setup `s`'s holding to match; a label for Undo. */
export function applyFixtureField(doc, s, id, val) {
  s.holding ||= { kind: kindOf(s) === "vise" ? "vise" : "rotary_chuck", tailstock: false };
  const h = s.holding;
  const name = `Setup "${s.name || s.id}"`;
  if (id === "fxPreset") {
    if (val === "none") h.none = true;
    else delete h.none;
    if (val === "none") {
      // (held by nothing: the kind and sizes kept, for when one is picked again)
    } else if (val === "vise") {
      // (a vise newly picked: the Z1's, jaws clamping left to right, the fixed one on the left; one
      // that was a vise keeps how its jaws stand)
      if (h.kind !== "vise") h.orientation = "x_left";
      Object.assign(h, { kind: "vise", tailstock: false });
    }
    else {
      Object.assign(h, { kind: "rotary_chuck", tailstock: val === "chuck_tailstock" });
      // (picked: its chuck checked, at the usual size unless one is given)
      h.chuck_diameter ??= CHUCK_D;
    }
    return val === "none" ? `${name}: held by nothing (no fixture).` : `${name}: held by ${FIXTURES[val] || val}.`;
  }
  if (id === "fxOrient") {
    if (!JAW_ORIENTS[val]) return null;
    h.orientation = val;
    return `${name}: the vise's jaws ${JAW_ORIENTS[val].toLowerCase()}.`;
  }
  if (id === "fxSaved") {
    // (a preset picked: its sizes filled in, one Undo step; "(none)": the sizes as they are)
    const which = fixtureOf(s);
    if (!val || !applyPreset(which, val, h)) return null;
    return `${name}: the fixture's sizes from the preset "${val}".`;
  }
  const key = { fxJawW: "jaw_width", fxJawH: "jaw_height", fxOpen: "opening", fxGrip: "jaws", fxChuckD: "chuck_diameter", fxChuckL: "chuck_length", fxGripLen: "chuck", fxTailX: "tailstock_x", fxDepth: "centre_depth" }[id];
  if (!key) return null;
  const v = num(val);
  if (val === "" || v == null) delete h[key];
  else if (key !== "tailstock_x" && v < 0) return null;
  else h[key] = r3(v);
  return `${name}: the fixture's ${key.replace(/_/g, " ")}.`;
}

/** The stock a type change starts from: its sizes kept as near as they go. */
function stockOfType(type, st, box) {
  const sp = stockSpecOf(st) || {};
  const d = sp.dims || {};
  // the old stock's sizes: a block's, a bar's (its length, its width), or the carried box's
  const size = box ? [box.max[0] - box.min[0], box.max[1] - box.min[1], box.max[2] - box.min[2]] : sp.shape === "block" ? [d.x, d.y, d.z] : null;
  const len = sp.length ?? (size ? size[0] : 50);
  const across = size ? Math.min(size[1], size[2]) : d.radius ? 2 * d.radius : d.side ?? d.across_flats ?? d.width ?? 20;
  switch (type) {
    case "block": {
      const [x, y, z] = size ?? [len, across, across];
      return { shape: "box", min: [0, 0, -r3(z)], max: [r3(x), r3(y), 0] };
    }
    case "round": return { shape: "cylinder", radius: r3(across / 2), length: r3(len) };
    case "square": return { shape: "square", side: r3(across), length: r3(len), angle: 0 };
    case "hex": return { shape: "hex", across_flats: r3(across), length: r3(len), angle: 0 };
    default: return { shape: "rect", width: r3(size ? size[1] : across), height: r3(size ? size[2] : across), length: r3(len), angle: 0 };
  }
}

/**
 * A field of the Stock pane changed (`id`): setup `s` of `doc` changed to match (in place).
 * `frameBox`: the setup's stock box as the engine has it (a type change from carried stock
 * starts from its size). Returns a label for the edit, or null when nothing changed.
 */
export function applyStockField(doc, s, id, val, frameBox) {
  const st = s.stock;
  const v = num(val);
  const set = (k, x) => {
    if (x == null || x <= 0) return false;
    st[k] = r3(x);
    return true;
  };
  if (id === "stType") {
    // (its kind as it was: a vise's block made a bar stays in the vise)
    if (!s.kind) s.kind = kindOf(s);
    if (val.startsWith("cut:")) {
      const src = val.slice(4);
      const at = doc.setups.indexOf(s);
      s.stock = { shape: "from_previous" };
      if (doc.setups[at - 1]?.id !== src) s.stock.from = src;
      return `Setup "${s.name || s.id}": its stock is what ${src} left.`;
    }
    // (a file's stock: its file chosen first, see importStockFile)
    if (val === "file") return null;
    s.stock = stockOfType(val, st, st?.shape === "from_previous" ? frameBox : st?.shape === "box" || st?.shape === "file" ? { min: st.min, max: st.max } : null);
    if (val === "block") delete s.holding?.along;
    return `Setup "${s.name || s.id}": the stock a ${TYPES.find(([k]) => k === val)?.[1].toLowerCase()}.`;
  }
  const what = `Setup "${s.name || s.id}": the stock's sizes.`;
  if (st?.shape === "file") {
    if (id === "stPlace") {
      if (val === "as_in_file") delete st.place;
      else st.place = val;
      return `Setup "${s.name || s.id}": the stock ${PLACES.find(([k]) => k === val)?.[1].toLowerCase() ?? val}.`;
    }
    if (id === "stFTurn") {
      if (val === "none") delete st.turn;
      else st.turn = val;
      return `Setup "${s.name || s.id}": the stock turned over.`;
    }
    const k = /^stFOff([XYZ])$/.exec(id);
    if (k) {
      const a = st.offset ? [...st.offset] : [0, 0, 0];
      a["XYZ".indexOf(k[1])] = r3(v ?? 0);
      if (a.some((x) => x)) st.offset = a;
      else delete st.offset;
      return `Setup "${s.name || s.id}": the stock moved.`;
    }
    return null;
  }
  if (st?.shape === "box") {
    // (Mar: handles to translate the stock) its middle X and Y, its top Z: the block moved whole
    const kp = { stPX: 0, stPY: 1, stPZ: 2 }[id];
    if (kp != null) {
      if (v == null) return null;
      const w = st.max[kp] - st.min[kp];
      if (kp === 2) [st.min[2], st.max[2]] = [r3(v - w), r3(v)];
      else [st.min[kp], st.max[kp]] = [r3(v - w / 2), r3(v - w / 2 + w)];
      return `Setup "${s.name || s.id}": the stock moved.`;
    }
    // (its low corner and its top stay where they are)
    const k = { stX: 0, stY: 1, stZ: 2 }[id];
    if (k == null || v == null || v <= 0) return null;
    if (k === 2) st.min[2] = r3(st.max[2] - v);
    else {
      // (the walkthrough: 34 typed down to 30 left the part 2 mm off the block's middle, and
      // off the 4th axis when carried there) the block grows or shrinks about its middle: the
      // part stays where it is in it, and on the screen
      const grow = v - (st.max[k] - st.min[k]);
      st.min[k] = r3(st.min[k] - grow / 2);
      st.max[k] = r3(st.min[k] + v);
    }
    return what;
  }
  const ok = {
    stDia: () => set("radius", v / 2),
    stSide: () => set("side", v),
    stAf: () => set("across_flats", v),
    stW: () => set("width", v),
    stH: () => set("height", v),
    stLen: () => set("length", v),
    stAngle: () => v != null && ((st.angle = r3(v)), true),
  }[id];
  if (ok) return ok() ? what : null;
  if (id === "stAlong") {
    s.holding ||= { kind: "vise" };
    if (val === "x") delete s.holding.along;
    else s.holding.along = val;
    return `Setup "${s.name || s.id}": the bar along ${val.toUpperCase()}.`;
  }
  if (id === "stJaws") {
    s.holding ||= { kind: "vise" };
    if (v == null) delete s.holding.jaws;
    else s.holding.jaws = r3(v);
    return `Setup "${s.name || s.id}": the jaws' grip.`;
  }
  if (id === "stStickOut" && st?.shape === "from_previous") {
    const len = frameBox?.length;
    if (v == null || !len) return null;
    s.holding ||= { kind: "rotary_chuck" };
    s.holding.chuck = r3(Math.max(0, len - v));
    return `Setup "${s.name || s.id}": the piece sticks out ${r3(v)} mm.`;
  }
  if (id === "stChuck") {
    s.holding ||= { kind: "rotary_chuck" };
    if (v == null || v <= 0) delete s.holding.chuck;
    else s.holding.chuck = r3(v);
    return `Setup "${s.name || s.id}": the bar held in the chuck.`;
  }
  const m3 = /^st(Rot|Off)([XYZ])$/.exec(id);
  if (m3 && st?.shape === "from_previous") {
    const key = m3[1] === "Rot" ? "rotate" : "offset";
    const a = st[key] ? [...st[key]] : [0, 0, 0];
    a["XYZ".indexOf(m3[2])] = r3(v ?? 0);
    if (a.some((x) => x)) st[key] = a;
    else delete st[key];
    return `Setup "${s.name || s.id}": the stock ${key === "rotate" ? "turned" : "moved"}.`;
  }
  if (id === "stTurn" && st?.shape === "from_previous") {
    if (val === "none") delete st.turn;
    else st.turn = val;
    return `Setup "${s.name || s.id}": the stock turned over.`;
  }
  return null;
}

/** (the impeller) On the rotary axis everything of the operations placed along the bar goes with
 *  the part, moved `dx` along X (by the handles, a typed X, a placement, Fit to part): their X
 *  ranges, a parting's groove (left where the part's back had been, it cut 2 mm into it), a
 *  knurl's ends, a chamfer's edge, picked holes and outlines, a text's start. Not a custom
 *  toolpath's own G-code. */
export function rangesFollow(s, dx) {
  if (!dx || kindOf(s) === "vise") return;
  const x = (v) => (typeof v === "number" ? r3(v + dx) : v);
  const pt = (q) => (Array.isArray(q) && q.length >= 2 ? [x(q[0]), ...q.slice(1)] : q);
  const list = (a) => (Array.isArray(a) ? a.map(pt) : a);
  for (const o of s.operations || []) {
    if (o.type === "custom" || o.type === "import_nc") continue;
    if (Array.isArray(o.x_range) && o.x_range.length === 2) o.x_range = o.x_range.map(x);
    if (o.type === "parting") o.x = x(o.x);
    for (const k of ["body_back", "body_front", "edge", "text_at"]) if (Array.isArray(o[k])) o[k] = pt(o[k]);
    for (const k of ["points", "holes", "path"]) if (Array.isArray(o[k])) o[k] = list(o[k]);
    if (Array.isArray(o.paths)) o.paths = o.paths.map(list);
    if (Array.isArray(o.rect) && o.rect.length === 4) o.rect = [x(o.rect[0]), o.rect[1], x(o.rect[2]), o.rect[3]];
  }
}

/** A Part pane field (`ptTX` ..., `ptRZ`): the setup's model moved or turned. */
export function applyPartField(doc, s, id, val) {
  if (id === "ptModel") {
    if (val === "own") return null;
    if (val === "none") {
      s.part = [];
      const used = new Set(doc.setups.flatMap((x) => x.part || []));
      doc.models = doc.models.filter((x) => used.has(x.id));
      return `Setup "${s.name || s.id}": no model.`;
    }
    const o = doc.setups.find((x) => `setup:${x.id}` === val);
    const om = o && meshModelOf(doc, o);
    if (!om) return null;
    // its own copy of that model (placed as it is there)
    const id2 = `${s.id}_part`;
    doc.models = doc.models.filter((x) => x.id !== id2).concat({ ...structuredClone(om), id: id2 });
    s.part = [id2];
    return `Setup "${s.name || s.id}": the part as ${o.name || o.id}'s.`;
  }
  const m = meshModelOf(doc, s);
  const v = num(val) ?? 0;
  const k = /^pt([TR])([XYZ])$/.exec(id);
  if (!m || !k) return null;
  const key = k[1] === "T" ? "translate" : "rotate";
  const a = m[key] ? [...m[key]] : [0, 0, 0];
  if (key === "translate" && k[2] === "X") rangesFollow(s, r3(v) - a[0]);
  a["XYZ".indexOf(k[2])] = r3(v);
  if (key === "rotate" && !a.some((x) => x)) delete m.rotate;
  else m[key] = a;
  return `Setup "${s.name || s.id}": the part ${key === "rotate" ? "turned" : "moved"}.`;
}

/** Fit to part: the smallest stock of the setup's type round its part (`tris`, mm), `margin`
 *  round it; the part placed in it. */
export function fitStock(doc, s, tris, margin, opts = {}) {
  const m = meshModelOf(doc, s);
  if (!m || !tris) return null;
  const kind = kindOf(s);
  const vise = kind === "vise";
  const sp = stockSpecOf(s.stock) || { shape: vise ? "block" : "round" };
  const axis = vise ? Object.entries(UP_AXIS).find(([, v]) => v === (m.axis ?? "x"))?.[0] ?? "z" : m.axis ?? "x";
  // (Mar: Margin 0, a 3.2 mm plate fitted to a 5.7 mm block) `opts.z`: the margin in Z too, under
  // the part, and over it up to the usual 0.5 (the default 2: 0.5 over, 2 under, as before; 0:
  // flush top and bottom)
  const z = vise && sp.shape === "block" && opts.z ? { bottom: margin } : {};
  const spec = { shape: sp.shape, mode: "fit", margin, dims: { angle: sp.dims?.angle ?? 0 }, ...(vise && sp.shape === "block" ? { margins: { xl: margin, xh: margin, yl: margin, yh: margin, ...z } } : {}), ...(s.holding?.chuck ? { chuck: s.holding.chuck } : {}) };
  const place = placePart(tris, { kind, axis, up: axis, margin, stock: spec, rotate: m.rotate, scale: m.scale, along: s.holding?.along, ...(z.bottom != null ? { origin: Math.min(margin, 0.5) } : {}) });
  s.stock = place.stock;
  const was = m.translate?.[0] ?? 0;
  // (an impeller put back in its bar by Fit to part: its X ranges were left 70 mm off it)
  if ((m.axis ?? "x") === place.axis) rangesFollow(s, r3(place.translate[0] - was));
  m.axis = place.axis;
  m.translate = place.translate.map(r3);
  return `Setup "${s.name || s.id}": the stock fitted to the part.`;
}

export { fitBar, lyingBar, parseStl };
