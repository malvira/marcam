// Project tree (document model 0.2): setups -> outputs (G-code files) -> operations.
// Operations can be added (forms built from the engine's operation registry), edited, turned
// on/off, coloured, reordered, deleted, and limited to faces picked on the 3D model. The
// project JSON in the job editor is the single source of truth: every edit rewrites it.

const PALETTE = ["#3b82f6", "#f59e0b", "#10b981", "#ef4444", "#a855f7", "#14b8a6", "#e11d48", "#84cc16"];
// (the words a registry choice is shown as, where its value is not plain)
const CHOICE_TEXT = {
  ring_spacing: { constant: "Even (plan view)", mean: "Mean slope", steepest: "Steepest slope" },
  pass_spacing: { by_fraction: "Even by fraction", on_surface: "Even on the surface" },
  cut_direction: { zigzag: "Zigzag", one_way: "One way" },
};
const esc = (s) => String(s).replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);

import { decodePainted, isPainted, setupSurfacePick } from "./surfacepick.js";
import { describeStock, ncName, programName, stockRadius } from "./project.js";
import { parseField } from "./scad.js";
import { BLOCK_COORDS, BLOCK_ERROR } from "./opkeep.js";
import * as scMod from "./solidcraft.js";
import { deletePreset, matchingPreset, presetsOf, savePreset, setDefault } from "./fixturepresets.js";
import { applyFixtureField, applyPartField, applyStockField, carriedFrom, carryQuick, FIXTURES, fixtureOf, fixturePane, fitStock, meshModelOf, partPane, rangesFollow, scadStatus, scStatus, stockPane } from "./stockpane.js";
import { calcFeeds, feedsSummary } from "./feeds.js";
import { moveSetup, scaleSetup } from "./handles.js";
import { lightUp } from "./pickhighlight.js";
import { setupWcs } from "./wcs.js";
import { setupOptions } from "./setupoptions.js";
import { removeTool, reorderTools, setupToolNumbers } from "./toolorder.js";
import { setupExportAll } from "./exportall.js";
import { addPack, carryPack, deletePack, FIRST, packsOf, packView, renamePack } from "./packs.js";
import { canPickFile, chosenFile, exportKey, exportsKey, exportStatus, moveChosen, moveChosenAll, reorderExports, writeExport } from "./exports.js";
import { RANGE_KEYS } from "./rangegizmo.js";
import { scrubbing, scrubWrap } from "./scrub.js";

/** The types whose geometry is a placeholder until something is picked (a contour round the whole
 *  bar, a pocket's rectangle): a new one is not planned before a pick. */
export const NEEDS_PICK = new Set(["contour", "pocket", "drill", "chamfer", "thread_mill", "bore", "trace"]);
/** Every pick of it removed (`picks: []` in the project): not planned until picked again (Mar), its
 *  old coordinates or not; as the engine has it (ProjectOp::cleared). */
export const cleared = (op) => Array.isArray(op?.picks) && !op.picks.length && NEEDS_PICK.has(op.type);

export function setupTree({ engine, engineOn, $, state, readJob, writeJob, showError, onChange, getThree, machineArg }) {
  // gen: bumped when the project is replaced, so editor work still awaiting the engine then
  // is dropped instead of landing in the new project
  const t = { doc: null, problems: [], types: [], setup: null, selected: null, picking: false, regions: null, gen: 0 };
  state.tree = t;

  async function loadTypes() {
    if (!t.types.length) t.types = (await engine("opTypes")).result;
  }

  /** Re-read the editor: 0.1 jobs are shown upgraded (the editor switches to 0.2 on the first edit). */
  async function refresh() {
    // refreshes overlap (a plan ending while an edit is applied): only the latest one, which
    // read the project last, is shown (an older one would put back what was there before)
    const gen = (t.refreshGen = (t.refreshGen || 0) + 1);
    await loadTypes();
    let raw;
    try {
      raw = readJob();
    } catch {
      setTree('<div class="muted small">(fix the JSON to see the project)</div>');
      return;
    }
    try {
      const { result } = await engine("checkProject", raw);
      if (gen !== t.refreshGen) return;
      t.doc = result.project;
      t.problems = result.problems;
      t.upgraded = result.upgraded;
    } catch (e) {
      // (failed late, its worker not started: the tree drawn since stays)
      if (gen === t.refreshGen) setTree(`<div class="error">${esc(e.message)}</div>`);
      return;
    }
    if (!t.doc.setups.some((s) => s.id === t.setup)) t.setup = t.doc.setups[0]?.id ?? null;
    const s = setup();
    const exists = (id) => !!s?.operations.some((o) => o.id === id);
    // an applied operation's pending type change: gone with it
    if (t.retype && !exists(t.retype.op.id)) t.retype = null;
    // a draft whose id has since been taken (an undo brought one back): dropped
    if (t.draft && exists(t.draft.op.id)) t.draft = null;
    // (one being added, its defaults waiting behind this plan: still selected; deselected here,
    // the add was dropped without a word)
    if (t.selected && !exists(t.selected) && !(t.draft && t.draft.op.id === t.selected) && !(t.adding && t.addingId === t.selected)) {
      if (t.picking) endPicking(false);
      t.selected = null;
    }
    // (an undo, a redo, a plan) picking on: what the operation has picked now
    if (t.picking && t.pick) {
      const op = opById(t.selected);
      if (op) {
        t.pick.sel = new Set(initialSel(op, t.pick.list, t.pick.mode));
        paintPicked();
      }
    }
    t.pickFailed = null;
    render();
  }

  /** Write the project back to the editor and refresh everything that depends on it. */
  async function commit(opts = {}) {
    // (what Edit > Undo will say it undoes)
    if (opts.label) window.__marcam.project?.nameEdit?.(opts.label);
    // (the part moved or turned: its operations' picks where it is now)
    t.doc = (await window.__marcam.picksFollow?.(t.doc)) ?? t.doc;
    writeJob(t.doc, opts);
    // (the edit in the tree at once, as it is in the project: drawn after the engine's check only,
    // an operation added or deleted while a plan held the engine was missing, or still there, for
    // as long as the check took; full-15's stress)
    // (after the event that made the edit is over: an edit applied as its field lost the focus, a
    // click on the next field, drew the tree in the middle of that click, before the next field had
    // the focus, and what was then typed went nowhere; full-16, the setup's start and end lines)
    setTimeout(() => t.doc && render(), 0);
    await refresh();
    onChange?.();
  }

  const setup = () => t.doc?.setups.find((s) => s.id === t.setup);
  /** (Mar: "a way to figure out the overall bounding box for a part") setup `s`'s part as placed:
   *  its size and where it is, "X x Y x Z mm: X a to b, Y c to d, Z e to f"; null until the engine
   *  says (then the Part pane's line is filled in). */
  function partSize(s) {
    const m = meshModelOf(t.doc, s);
    if (!m || !state.mesh) return null;
    const key = JSON.stringify([s.id, m.file, m.rotate || null, m.scale || null, m.translate || null, m.axis || null, s.stock || null, state.mesh.length]);
    // (the size asked for last: an older answer, still on its way when the part had been turned
    // again, is kept but not shown over the newer one)
    t.partSizeKey = key;
    const got = (t.partSizes ||= new Map()).get(key);
    if (got !== undefined) return got;
    t.partSizes.set(key, null);
    engine("meshTriangles", t.doc, { setup: s.id, max_triangles: 1 }, state.mesh).then(({ result }) => {
      const [lo, hi] = result.bounds;
      const f = (v) => +v.toFixed(2);
      const text = `${f(hi[0] - lo[0])} x ${f(hi[1] - lo[1])} x ${f(hi[2] - lo[2])} mm: X ${f(lo[0])} to ${f(hi[0])}, Y ${f(lo[1])} to ${f(hi[1])}, Z ${f(lo[2])} to ${f(hi[2])}`;
      t.partSizes.set(key, text);
      const el = $("ptSize");
      if (el && el.dataset.setup === s.id && t.partSizeKey === key) {
        el.textContent = `Size ${text}`;
        el.title = `Size ${text}`;
        el.style.minHeight = "";
      }
    }).catch(() => t.partSizes.delete(key));
    return null;
  }
  // the operation being edited: a new one (draft), an applied one whose type is being changed
  // (retype, written on Apply), else the project's
  const opById = (id) =>
    t.draft && t.draft.op.id === id ? t.draft.op : t.retype && t.retype.op.id === id ? t.retype.op : setup()?.operations.find((o) => o.id === id);
  // (operation `id` of setup `sid` as the project has it now, though another setup may be selected
  // by now, and the project brought back from the engine since an object was read from it)
  const opIn = (sid, id) =>
    t.draft && t.draft.op.id === id ? t.draft.op : t.retype && t.retype.op.id === id ? t.retype.op : t.doc?.setups.find((x) => x.id === sid)?.operations.find((o) => o.id === id);
  const typeOf = (kind) => t.types.find((x) => x.kind === kind);
  /** A project tool as it is: inline, or looked up in its library (built-in or the
   *  person's): { number, kind, diameter, name }. */
  function toolInfo(x) {
    if (!x.library) return { number: x.number, kind: x.only || x.kind, diameter: x.diameter ?? x.tip_diameter, name: x.description, shape: x, neck_diameter: x.neck_diameter, neck_length: x.neck_length, shank_diameter: x.shank_diameter, shank_taper: x.shank_taper, stickout: x.stickout, flutes: x.flutes, flute_length: x.flute_length };
    const libs = [...(state.registry?.libraries || []), ...(window.__marcam.planArgs?.().libraries || [])];
    const t = libs.find((l) => l.id === x.library)?.tools.find((y) => y.id === x.tool);
    return { number: x.number, kind: t?.shape?.kind, diameter: t?.shape?.diameter ?? t?.shape?.tip_diameter, name: t?.name || x.tool, shape: t?.shape, neck_diameter: t?.neck_diameter, neck_length: t?.neck_length, shank_diameter: t?.shank_diameter, shank_taper: t?.shank_taper, stickout: t?.stickout, flutes: t?.flutes, flute_length: t?.flute_length };
  }
  /** The operation form's feeds from the calculator: its tool, stepover and depth per pass,
   *  in the setup's material at the setup's spindle speed. The fields are set, not applied. */
  async function calcOpFeeds() {
    const f = $("opForm");
    const op = opById(t.selected);
    // (kept: the feeds it sets are applied as typed, and the form drawn again without it)
    const say = (text) => {
      t.feedsNote = { op: op.id, text };
      if ($("opFeedsNotes")) $("opFeedsNotes").textContent = text;
    };
    const s = setup();
    if (!f || !op || !s) return;
    const ty = typeOf(op.type);
    // (a spacing the finish slider sets: what it gives)
    const val = (k) => {
      const e = f.elements[k];
      const v = e?.dataset?.driven && e.value === "" ? parseFloat(e.placeholder) : e && e.value !== "" ? +e.value : NaN;
      return Number.isNaN(v) ? undefined : v;
    };
    const n = val("tool") ?? op.tool;
    const x = (t.doc?.tools || []).find((y) => y.number === n);
    try {
      if (!x) throw new Error(`T${n} is not in the project`);
      const info = toolInfo(x);
      if (!info.shape) throw new Error(`T${n} is not in its library`);
      const d = info.diameter || 0;
      // the stepover in mm (a fraction of the tool where the operation takes one)
      const so = ["stepover", "stepover_mm", "step_x", "rough_step"].map((k) => [k, val(k)]).find(([, v]) => v > 0);
      const unit = so && ty.params.find((p) => p.name === so[0])?.unit;
      const stepover = so ? (String(unit || "").startsWith("mm") ? so[1] : so[1] * d) : undefined;
      const stepdown = val("step_down") ?? val("rough_depth") ?? val("depth_per_rev");
      const adaptive = !!f.elements.adaptive?.checked || f.elements.pattern?.value === "adaptive";
      const m = machineArg?.();
      const r = await calcFeeds(engine, {
        material: s.material || "",
        tool: info.shape,
        flutes: info.flutes,
        flute_length: info.flute_length,
        op: op.type,
        adaptive,
        stepover,
        stepdown,
        rpm: s.spindle_rpm || undefined,
        machine: typeof m === "string" || m?.id ? m : null,
      });
      // (the form as it is now: drawn again meanwhile, as by a plan landing)
      const set = (k, v) => {
        const e = t.selected === op.id ? $("opForm")?.elements[k] : null;
        if (!e) return;
        e.value = v;
        e.dispatchEvent(new Event("input", { bubbles: true }));
      };
      set("feed", op.type === "drill" ? r.plunge : r.feed);
      set("rough_feed", r.feed);
      set("finish_feed", Math.round(0.85 * r.feed));
      set("plunge_feed", r.plunge);
      say(feedsSummary(r));
    } catch (e) {
      say(e.message);
    }
  }
  /** A project tool: "T3 · Spiral O Metal 3.175 (flat 3.175)", "— · ..." without a T number. */
  function toolLabel(x) {
    const i = toolInfo(x);
    const unindexed = (t.doc?.unindexed || []).includes(x.number);
    return `${unindexed ? "—" : `T${i.number}`} · ${i.name || i.kind || "tool"} (${i.kind || "tool"}${i.diameter != null ? ` ${i.diameter}` : ""})`;
  }
  /** Why tool `x` does not suit type `ty` ("" when it does). */
  function toolMisfit(ty, x) {
    const kind = toolInfo(x).kind;
    // (a drill only drills, a thread mill only mills threads)
    if (ty && (kind === "drill" || kind === "thread_mill")) {
      return ty.kind === kind || ty.kind === "custom" || ty.kind === "import_nc" ? "" : `${ty.title} does not take a ${kind.replace("_", " ")}`;
    }
    if (!ty?.tool_shapes?.length || !kind || ty.tool_shapes.includes(kind)) return "";
    return `${ty.title} takes ${ty.tool_shapes.join(" or ")} tools`;
  }
  /** Why an operation cannot be planned: its error, or its tool missing from the project. */
  function opProblem(op) {
    if (op.error) return op.error;
    if (op.tool != null && !(t.doc?.tools || []).some((x) => x.number === op.tool)) return `tool T${op.tool} is not in the project`;
    return "";
  }
  const colorOf = (op, i) => op.color || PALETTE[i % PALETTE.length];
  // a vise setup (box stock) takes the 3-axis types; a rotary setup takes everything, the
  // 3-axis types indexed to a fixed A (3+1)
  // a vise setup: a block, or a bar lying in the vise
  const isBox = (s) => s?.stock?.shape === "box" || s?.kind === "vise" || s?.holding?.kind === "vise";
  // the setup's kind (rotary, indexed 3+1 or vise) decides which types fit; a bar without a
  // kind (older projects) takes everything
  const kindOfSetup = (s) => s?.kind ?? (isBox(s) ? "vise" : "rotary");
  /** The picker's entry for 3D roughing at several A angles (indexed 3+1) on a 4th-axis setup. */
  const INDEXED_ROUGH = "rough3d:indexed";
  /** What a field is called on the page. (Mar: "probe feature when in "bore" -- width parameter should
   *  become diameter") a round probe feature's `width`, a bore's or a boss's, is its diameter. */
  const fieldName = (op, p) => (op.type === "probe_feature" && p.name === "width" && op.shape !== "pocket" ? "diameter" : p.label || p.name.replace(/_/g, " "));
  const fieldHelp = (op, p) => (op.type !== "probe_feature" || p.name !== "width" ? p.help : op.shape === "pocket" ? "The pocket's width (X)." : op.shape === "boss" ? "The boss's diameter." : "The bore's diameter.");
  const fits = (ty, s) => {
    const k = kindOfSetup(s);
    if (k === "rotary") return !s?.kind || !ty.machine_needs.includes("xyz");
    if (k === "indexed") return ty.machine_needs.includes("xyz");
    return !ty.machine_needs.includes("rotary_a");
  };
  const KIND_NAMES = { rotary: "Rotary 4th axis", indexed: "Indexed 3+1", vise: "3-axis vise" };
  function setupSummary(s) {
    const st = s.stock || {};
    const r = (v) => +(+v).toFixed(3);
    const stock = describeStock(st.shape ? st : null, s.holding?.chuck);
    const hold = s.holding?.none ? "no fixture" : s.holding?.kind === "vise" ? "vise" : `chuck${s.holding?.tailstock ? " + tailstock" : ""}`;
    return `${KIND_NAMES[kindOfSetup(s)]}${s.kind ? "" : " (any operation)"} · ${s.machine ?? "machine: the selected one"} · ${stock} · ${hold}`;
  }
  const pointsText = (v) => v.map((q) => q.join(" ")).join("; ");

  /** Whether a slider of the operation's form is held, or a scrub field in the panel dragged. */
  const held = () => !!(t.sliding && $("opForm")?.elements[t.sliding]) || scrubbing($("tree")) || document.body.classList.contains("handle-dragging");
  // (Mar's spec) not scrub fields: positions and coordinates (where, not how much), the tool's
  // number, and lists
  const NOT_SCRUBBED = new Set(["x", "x_start", "x_end", "top", "floor", "index_a", "rest_tool", "tool"]);
  /** Whether an operation's field is drawn as a scrub field. */
  // (Mar: "probe feature, x and y position fields need to be scrub sliders (x isn't)") a probe feature's place is
  // dragged into position, in the view or in its fields: all of them scrub (y always did: only `x` is in both lists)
  const PLACED = new Set(["x", "top", "index_a"]);
  const scrubs = (p, v, type) => (p.kind === "number" || p.kind === "integer") && ((type === "probe_feature" && PLACED.has(p.name)) || (!NOT_SCRUBBED.has(p.name) && !TYPED_GEOMETRY.has(p.name))) && !Array.isArray(v) && !Array.isArray(p.default);
  function render() {
    if (held()) return void (t.renderLater = true);
    // (the machine list: this setup's)
    window.__marcam.showMachine?.();
    // (K8) the setup's tabs on the part: brighter while its Tabs pane is open
    setTimeout(() => window.__marcam.refreshSetupTabs?.(), 0);
    const box = $("tree");
    // the form being edited is kept (what is typed in it, the focus, the caret), and the
    // panel's scroll: drawn again, the tree must not change what the person did not touch
    const oldEd = $("opEditor");
    if (oldEd) t.keepEd = { el: oldEd, focus: focusIn(oldEd) };
    // (the setup's form in the details: put back after, focus and all)
    const fa = document.activeElement;
    let sdFocus = null;
    if (fa?.closest?.("#setupDialog.embedded") && fa.id) {
      try {
        sdFocus = { id: fa.id, s: fa.selectionStart, e: fa.selectionEnd };
      } catch {
        sdFocus = { id: fa.id, s: null, e: null };
      }
    }
    // (the Stock and Part panes: the field being typed in kept as typed, focus and caret; Mar
    // typed a stock length and the pane drawn again after the first digit kept only it)
    // (and the Fixture's: Mar, "why are the chuck parameters ghosted out ... I can't edit them":
    // 70 typed in Chuck Ø kept the 7, the pane drawn again after it and the 0 typed into nothing)
    let paneFocus = null;
    if ((fa?.closest?.("#stockPane") || fa?.closest?.("#partPane") || fa?.closest?.("#fixturePane") || fa?.closest?.("#tabsPane") || fa?.closest?.("#wcsPane") || fa?.closest?.("#exportPane") || fa?.closest?.("#setupOptions")) && fa.id && (fa.tagName === "INPUT" || fa.tagName === "TEXTAREA") && fa.type !== "checkbox") {
      paneFocus = { id: fa.id, v: fa.value, s: fa.selectionStart, e: fa.selectionEnd, bad: fa.classList.contains("bad") };
    }
    const scrolls = [];
    for (let e = box; e; e = e.parentElement) if (e.scrollTop) scrolls.push([e, e.scrollTop]);
    // (the tree's own list scrolls too: drawn again, as each plan landing does, it stays where
    // it was; it went back to the top, hiding the NC exports under the files)
    const listTop = $("treeList")?.scrollTop || 0;
    if (!t.doc) return;
    const s = setup();
    if (!s) {
      const lib = window.__marcam.tools?.summary?.() || "";
      setTree(`<div class="tree-list"><div class="tree-lib ${t.focus === "library" ? "sel" : ""}"><div class="tree-setuphead"><span class="twisty-pad"></span><span class="tree-label" data-act="library" title="The tools of every project: add, edit, import, export">Tool library</span> <span class="muted">${esc(lib)}</span></div></div>
        <div class="muted small" id="treeEmpty">No setups yet.</div>
        <div class="row small add-setup"><button type="button" id="treeAddSetup" title="A new setup, made at once (its type and where it starts from chosen beside)">+ Add setup</button>
        <select id="treeAddKind" aria-label="The new setup's type" title="The new setup's type"><option value="vise">3-axis</option><option value="rotary">4th axis</option></select>
        ${t.doc?.setups?.length ? `<select id="treeAddFrom" aria-label="Where the new setup starts" title="Continue from the setup before (its cut result and part), or its own new stock and part"><option value="carry">continue from previous</option><option value="own">independent</option></select>` : ""}</div></div>
        ${t.focus === "library" ? '<div class="tree-details" id="treeDetails"><div class="tree-outname">Tool library</div><div id="libHost"></div></div>' : ""}`);
      window.__marcam.tools?.host?.($("libHost"));
      window.__marcam.project?.hostSetup?.(null);
      return;
    }
    const setupSel = t.doc.setups
      .map((x) => `<option value="${esc(x.id)}" ${x.id === t.setup ? "selected" : ""}>${esc(x.name || x.id)}</option>`)
      .join("");
    // (Mar) the setups as a tree, each with its operations under it; the selected item's
    // details below the tree. (The setup chooser stays for scripts: not shown.)
    // folded or not: as the person left each setup; by default the one worked on unfolded
    t.fold ||= new Map();
    let html = `<select id="treeSetup" class="hidden" aria-hidden="true" tabindex="-1">${setupSel}</select><div class="tree-list" id="treeList">`;
    // (Mar) the tool library, for every project, first
    const lib = window.__marcam.tools?.summary?.() || "";
    html += `<div class="tree-lib ${t.focus === "library" ? "sel" : ""}"><div class="tree-setuphead"><span class="twisty-pad"></span><span class="tree-label" data-act="library" title="The tools of every project: add, edit, import, export">Tool library</span> <span class="muted">${esc(lib)}</span></div></div>`;
    for (const x of t.doc.setups) {
      if (x.id === s.id) {
        html += setupHead(x, true);
        html += `<div class="tree-setupbody" ${isOpen(x) ? "" : "hidden"}>`;
        break;
      }
      html += setupHead(x, false) + otherOps(x) + `</div>`;
    }
    html += setupStockRows(s);
    html += setupTools(s);
    html += `<div class="row small eyes"><span class="muted">Toolpaths shown:</span>
        <button type="button" id="eyeAll" title="Show every toolpath of this setup">Show all</button>
        <button type="button" id="eyeNone" title="Hide every toolpath of this setup (view only)">Hide all</button></div>
      <div class="row small detected" id="detected"></div>`;
    if (t.upgraded) html += `<div class="muted small">0.1 job shown as a 0.2 project; it is saved as 0.2 on the first edit.</div>`;
    let n = 0;
    // estimated times from the last Generate of this setup
    const res = state.result;
    const fmt = window.__marcam?.fmtTime || ((x) => `${Math.round(x)} s`);
    const fileTime = (name) => res?.programs?.find((p) => p.name === name)?.time?.total_s;
    // by project id, or (a 0.1 job shown as a project) by planning order: the enabled
    // operations of the outputs in turn
    const planned = s.outputs.flatMap((o) => o.operations).filter((id) => opById(id)?.enabled !== false && !cleared(opById(id)));
    const opTime = (id) =>
      res?.programs?.flatMap((p) => p.time?.ops || []).find((o) => (o.id ?? planned[o.index]) === id)?.seconds;
    for (const out of s.outputs) {
      const ft = fileTime(out.name);
      const allHidden = out.operations.length && out.operations.every((id) => isHidden(id));
      html += `<div class="tree-out" data-out="${esc(out.name)}"><div class="tree-outname"><button type="button" class="eye ${allHidden ? "off" : ""}" data-out-eye="${esc(out.name)}" aria-label="Show the toolpaths of ${esc(out.name)}" title="Show or hide every toolpath of this file (view only)">${allHidden ? "◌" : "◉"}</button> ${esc(out.name)}.nc <span class="muted">${esc(out.title)}</span>${`<span class="tree-time-slot">${ft != null ? ` <span class="tree-time" title="estimated machining time">${fmt(ft)}</span>` : ""}</span>`}</div>`;
      out.operations.forEach((id, k) => {
        const op = opById(id);
        if (!op) return;
        const i = s.operations.indexOf(op);
        const ot = opTime(id);
        const geo = op.geometry?.length ? ` · ${op.geometry.map((g) => (g.kind === "faces" ? facesLabel(g.ids) : g.kind.replace("_", " "))).join(", ")}` : "";
        html += `<div class="tree-op ${t.selected === id || t.multi?.has(id) ? "sel" : ""} ${op.enabled === false ? "off" : ""}" data-op="${esc(id)}" draggable="true" title="Drag to reorder (or Alt+Up / Alt+Down; Ctrl-click to pick several, for an NC export)">
          <input type="checkbox" data-act="enable" ${op.enabled === false ? "" : "checked"} aria-label="Enable ${esc(id)}">
          <input type="color" data-act="color" value="${colorOf(op, i)}" aria-label="Colour of ${esc(id)}">
          <button type="button" data-act="eye" class="eye ${isHidden(id) ? "off" : ""}" aria-pressed="${!isHidden(id)}" aria-label="Show the toolpath of ${esc(id)}" title="Show or hide this toolpath (view only; Alt-click: show only this)">${isHidden(id) ? "◌" : "◉"}</button>
          <span class="op-state" data-state-for="${esc(id)}" aria-live="polite"></span>
          <span class="tree-label" data-act="select">${opProblem(op) ? `<span class="op-error" title="${esc(opProblem(op))}">⚠</span> ` : ""}${esc(op.name || typeOf(op.type)?.title || op.type)} <span class="muted">${esc(id)} · T${op.tool}${geo}${`<span class="tree-time-slot">${ot != null ? ` · <span class="tree-time">${fmt(ot)}</span>` : ""}</span>`}</span></span>
          <button type="button" data-act="dup" class="op-dup" aria-label="Duplicate ${esc(id)}" title="Duplicate (Ctrl+D; Ctrl+drag onto another setup's operation: a copy there)">⧉</button>
          <button type="button" data-act="delete" aria-label="Delete ${esc(id)}">✕</button></div>`;
        n++;
      });
      html += `</div>`;
    }
    html += exportsList(s);
    let opts = t.types.filter((x) => fits(x, s)).map((x) => `<option value="${x.kind}">${esc(x.title)}</option>`).join("");
    // (Mar: "not seeing the new indexed roughing for 4 axis") on a 4th-axis setup, 3D
    // roughing at several angles in turn, by its name
    if (kindOfSetup(s) === "rotary" && s?.kind && t.types.some((x) => x.kind === "rough3d")) opts += `<option value="${INDEXED_ROUGH}">Indexed roughing (3+1)</option>`;
    html += `<div class="row small"><select id="treeAddType" aria-label="Operation type">${opts}</select>
      <button type="button" id="treeAdd">Add operation</button></div>`;
    if (t.problems.length) html += `<div class="error small">${t.problems.map(esc).join("<br>")}</div>`;
    noteDropped();
    html += `<div id="addWhy" class="add-why small hidden" role="status"></div>`;
    html += `</div></div>`;
    // the setups after the one being worked on
    for (const x of t.doc.setups.slice(t.doc.setups.indexOf(s) + 1)) html += setupHead(x, false) + otherOps(x) + `</div>`;
    html += `<div class="row small add-setup"><button type="button" id="treeAddSetup" title="A new setup, made at once (its type and where it starts from chosen beside)">+ Add setup</button>
        <select id="treeAddKind" aria-label="The new setup's type" title="The new setup's type"><option value="vise">3-axis</option><option value="rotary">4th axis</option></select>
        ${t.doc?.setups?.length ? `<select id="treeAddFrom" aria-label="Where the new setup starts" title="Continue from the setup before (its cut result and part), or its own new stock and part"><option value="carry">continue from previous</option><option value="own">independent</option></select>` : ""}</div></div>`;
    // (Mar, 2027-01-01) every NC export at once: under the list, so it stays in sight as that scrolls
    html += exportAll.row();
    // the details of what is selected: the setup (nothing else selected), or the operation
    html += `<div class="tree-details" id="treeDetails">`;
    const tool = t.focus === "tool" && !t.selected ? t.doc.tools.find((x) => x.number === t.tool) : null;
    if (t.focus === "library" && !t.selected) {
      html += `<div class="tree-outname">Tool library</div><div id="libHost"></div>`;
    } else if (tool) {
      html += toolDetails(tool, s);
    } else if (t.focus === "export" && !t.selected && shownPack(s).exports?.some((e) => e.name === t.export)) {
      html += exportPane(shownPack(s), shownPack(s).exports.find((e) => e.name === t.export));
    } else if (t.focus === "stock" && !t.selected) {
      const m = meshModelOf(t.doc, s);
      html += stockPane(t.doc, s, esc, { canFit: !!(m && window.__marcam.meshFor?.(m.file)), margin: t.stMargin, moreOpen: t.stMore, length: carryLength(s), stockHandleMode: state.stockHandleMode, scad: s.stock?.shape === "file" ? scadInfo(s.stock.file) : null, sc: s.stock?.shape === "file" ? scInfo(s.stock.file) : null });
    } else if (t.focus === "part" && !t.selected) {
      // (the size line as high as it was while the new size is worked out: its "Size ..." one line where
      // the size had wrapped to two moved every button below it up and back down; full-16, Ubuntu)
      const sizeEl = $("ptSize");
      html += partPane(t.doc, s, esc, { handleMode: state.handleMode, scaleLock: state.scaleLock, moreOpen: t.ptMore, choices: modelChoices(s), scad: scadInfo(meshModelOf(t.doc, s)?.file), sc: scInfo(meshModelOf(t.doc, s)?.file), size: partSize(s), sizeMinH: sizeEl?.dataset.setup === s.id ? sizeEl.getBoundingClientRect().height : 0 });
    } else if (t.focus === "fixture" && !t.selected) {
      html += fixturePane(t.doc, s, esc);
    } else if (t.focus === "tabs" && !t.selected && kindOfSetup(s) === "vise") {
      html += tabsPane(s);
    } else if (!t.selected) {
      // (Mar) everything about the setup here: its stock, its
      // type, machine, holding, material, G-code options and work zero (applied as changed)
      const m = meshModelOf(t.doc, s);
      html += `<div class="tree-outname">${esc(s.name || s.id)} <span class="muted">setup</span></div>
        <div class="muted small setup-summary" id="setupSummary">${esc(setupSummary(s))}</div>
        ${typeRow(s)}
        ${t.setupNotes?.[s.id] ? `<div class="small setup-note" id="setupNote">${esc(t.setupNotes[s.id])}</div>` : ""}
        ${sourcePick(s)}
        ${stockPane(t.doc, s, esc, { canFit: !!(m && window.__marcam.meshFor?.(m.file)), margin: t.stMargin, moreOpen: t.stMore, length: carryLength(s), stockHandleMode: state.stockHandleMode, scad: s.stock?.shape === "file" ? scadInfo(s.stock.file) : null, sc: s.stock?.shape === "file" ? scInfo(s.stock.file) : null })}
        ${wcs.pane(s)}
        ${options.pane(s)}
        <div class="row small">${kindOfSetup(s) === "vise" ? "" : '<button type="button" id="treeWizard" title="Add turning, knurl and chamfer from the model\'s faces">Knurl wizard</button> <select id="treeWizardPattern" aria-label="The knurl the wizard adds" title="The knurl the wizard adds: diamond (helices crossing) or straight (along the axis)"><option value="diamond">diamond</option><option value="straight">straight</option></select>'}
        ${s.stock?.shape === "from_previous" ? `<button type="button" id="treeStockStl" title="The stock this setup starts with (what the setup before left, turned as here) as an STL">Incoming stock STL</button>` : ""}</div>
        <div id="setupHost" class="setup-host"></div>`;
    }
    html += `<div id="opEditor"></div></div>`;
    setTree(html);
    box.dataset.ops = String(n);
    showAddWhy();
    renderStates();
    renderEditor();
    // the setup's settings (stock, part, holding, output) in its details; the library's
    window.__marcam.project?.hostSetup?.($("setupHost"), t.setup, sdFocus);
    window.__marcam.tools?.host?.($("libHost"));
    // (kept: a project opened says Opened once its Detected: line is in, so the tree is laid out)
    t.detecting = detectFeatures().catch(() => {});
    // (after the Detected: line, many rows on some parts: scrolled before it was in, the list was
    // that much shorter, and went back up at every plan landing)
    for (const [e, y] of scrolls) e.scrollTop = y;
    if (listTop && $("treeList")) $("treeList").scrollTop = listTop;
    if (paneFocus) {
      const el = document.getElementById(paneFocus.id);
      if (el) {
        el.value = paneFocus.v;
        // (what is typed cannot be taken: still said, unless it was just put back to the value it has)
        if (paneFocus.bad && paneFocus.v !== el.defaultValue) el.classList.add("bad");
        el.focus({ preventScroll: true });
        try {
          if (paneFocus.s != null) el.setSelectionRange(paneFocus.s, paneFocus.e);
        } catch {}
      }
    }
    // (the 3D view's handles: on the selected Part, or hidden)
    window.__marcam.handles?.refresh?.();
    wcs.check();
    wcs.refresh();
  }

  /** A carried piece's length on the 4th axis (for its stick-out): known after the engine
   *  says, then the field filled in. */
  function carryLength(s) {
    if (s.stock?.shape !== "from_previous") return null;
    const key = JSON.stringify([s.id, s.stock, t.doc.setups.indexOf(s)]);
    const got = (t.carryLen ||= new Map()).get(key);
    if (got === undefined) {
      t.carryLen.set(key, null);
      engine("setupFrame", t.doc, { setup: s.id }).then(({ result }) => {
        const len = result.stock?.length || null;
        t.carryLen.set(key, len);
        const f = $("stStickOut");
        if (f && len && f.value === "" && document.activeElement !== f) {
          f.value = String(Math.round(Math.max(0, len - (s.holding?.chuck ?? 0)) * 1000) / 1000);
          f.defaultValue = f.value;
        }
      }).catch(() => {});
    }
    return got || null;
  }

  /** (Mar) The setup's Stock and Part in the tree: selecting one shows its pane (the Part,
   *  the handles in the 3D view too). */
  function setupStockRows(x) {
    const from = carriedFrom(t.doc, x);
    const st = from ? `what ${from.name || from.id} left` : describeStock(x.stock, x.holding?.chuck);
    const m = meshModelOf(t.doc, x);
    const part = from ? "with the stock" : m ? m.file : x.part?.length ? "revolved profile" : "no model";
    const row = (act, name, what, title) =>
      `<div class="tree-stock ${t.focus === act && !t.selected ? "sel" : ""}" data-node="${act}"><span class="tree-label" data-act="${act}" title="${esc(title)}">${name} <span class="muted">${esc(what)}</span></span></div>`;
    // (Kiri:Moto set K8, Mar 2026-12-14) a vise setup's Tabs: every cut-out in it leaves them unless it has its own
    const tabs = kindOfSetup(x) === "vise" ? row("tabs", "Tabs", tabsSummary(x.tabs), "Tabs every cut-out in this setup leaves (an outline, an outside contour to the part's bottom) unless it has its own: a number evenly round the part, and ones clicked on its side") : "";
    return row("stock", "Stock", st, "The stock: its type and sizes") + row("part", "Part", part, "Where the part sits in the stock (handles in the 3D view)") + row("fixture", "Fixture", FIXTURES[fixtureOf(x)], "What holds the stock: its preset and sizes (drawn, and the tool checked against it)") + tabs;
  }

  /** (K8) A setup's tabs in a few words, for its Tabs line. */
  function tabsSummary(tb) {
    const n = tb?.count || 0, k = tb?.at?.length || 0;
    if (!n && !k) return "none";
    const parts = [];
    if (n) parts.push(`${n} round`);
    if (k) parts.push(`${k} placed`);
    return `${parts.join(", ")} · ${tb.width ?? 4} x ${tb.height ?? 1} mm`;
  }

  /** (K8) The setup's Tabs pane: how many evenly round the part, each one's width and height,
   *  and the ones placed by a click on the part's side (while this pane is open). */
  function tabsPane(s) {
    const tb = s.tabs || {};
    const k = tb.at?.length || 0;
    const f = (id, label, v, ph, unit, title) => `<label title="${esc(title)}">${label} <input id="${id}" type="text" inputmode="decimal" value="${v ?? ""}" placeholder="${ph}"> <span class="u">${unit}</span></label>`;
    return `<div id="tabsPane" class="stock-pane" data-setup="${esc(s.id)}"><div class="tree-outname">Tabs <span class="muted">${esc(tabsSummary(s.tabs))}</span></div>
      ${f("tbCount", "Count", tb.count || "", "0", "", "How many tabs evenly round the part's outline at its bottom (0: none but those placed)")}
      ${f("tbWidth", "Width", tb.width, "4", "mm", "Each tab's length along the part's side")}
      ${f("tbHeight", "Height", tb.height, "1", "mm", "Each tab's height above the bottom of the cut")}
      <div class="row small"><span id="tbInfo" class="muted">${k ? `${k} placed` : "none placed"} · click the part's side in the 3D view to add one there (on one: remove it)</span>
      ${k ? '<button type="button" id="tbClear" title="Remove the tabs placed by clicking">Clear</button>' : ""}</div>
      <div class="small muted">Every cut-out in this setup leaves them unless it has tabs of its own: an outline round the part, an outside contour down to its bottom.</div></div>`;
  }

  /** (Mar: "a way in 4th to center up a part") The part on the rotary axis placed in one edit:
   *  its middle onto the axis (`axis`), halfway along the bar (`along`), its front at the
   *  bar's face (`front`) or its back at the bar's end (`back`). A part of its own is moved;
   *  a carried one moves with its stock (the stock's offset). */
  // (X, Y and Z -90° clicked quickly: each asked the engine where the part was, and the turns
  // after the first were made on the project before it, then lost) one after another, each on the
  // project as the one before left it
  let placing = Promise.resolve();
  function placePreset(which, label, data = {}) {
    const run = placing.then(() => placeOne(which, label, data));
    placing = run.catch(() => {});
    return run;
  }
  // (the part's placement in the project: where it is moved to (`t`), and all the rest of it, its
  // turn, rotation and scale, as a string; null once the setup, or the part of its own, is gone)
  function placeFp(doc, sid) {
    const x = doc.setups.find((y) => y.id === sid);
    if (!x) return null;
    if (carriedFrom(doc, x)) {
      const st = x.stock || {};
      return { t: st.offset || [0, 0, 0], rest: JSON.stringify(["carried", st.rotate ?? null, st.turn ?? null]) };
    }
    const m = doc.models.find((y) => x.part?.includes(y.id) && y.kind === "mesh");
    return m ? { t: m.translate || [0, 0, 0], rest: JSON.stringify([m.id, m.rotate ?? null, m.scale ?? null, m.turn ?? null]) } : null;
  }
  // (what an engine answer about setup `sid`'s part depends on: where the part is and how it is placed,
  // the stock; null once the setup, or a part of its own, is gone)
  function partKey(doc, sid) {
    const x = doc?.setups.find((y) => y.id === sid);
    const f = x && placeFp(doc, sid);
    return f && x ? JSON.stringify([f, x.stock ?? null]) : null;
  }
  // (`ask(copy)`: engine calls about setup `sid`'s part, made on a copy of the project as it is now,
  // not on `t.doc` itself: a call held back behind a plan is posted again when an edit drops the plan,
  // and would be given the project as it is then, with that edit in it. The answer holds only for the
  // part as it was asked about: when it was moved, turned or scaled meanwhile, asked again, a few times)
  async function whilePartHolds(sid, ask) {
    for (let n = 0; n < 3; n++) {
      const k0 = partKey(t.doc, sid), gen = t.gen;
      const got = await ask(structuredClone(t.doc));
      // (another project, opened meanwhile, is for the caller to see: its `t.gen` check)
      if (t.gen !== gen || partKey(t.doc, sid) === k0) return got;
    }
    throw Object.assign(new Error("the part was changed while the engine answered; nothing was done, try again"), { raced: true });
  }
  // (how far the placement moved since `fp0`, as an array; false if it was changed in any other way
  // than moved, so that what was asked of the engine about it no longer holds; null if it is gone)
  function placeShift(doc, sid, fp0) {
    const f = placeFp(doc, sid);
    if (!f) return null;
    return f.rest !== fp0.rest ? false : f.t.map((v, i) => v - fp0.t[i]);
  }
  const RETRY = Symbol("ask the engine again");
  // (a part changed otherwise than moved while the engine answered: asked again, a few times)
  async function placeOne(which, label, data = {}) {
    for (let n = 0; n < 3; n++) {
      const got = await placeAttempt(which, label, data);
      if (got !== RETRY) return got;
    }
    showError(`${label}: the part was changed while the engine answered; nothing was done, try again`);
  }
  async function placeAttempt(which, label, data = {}) {
    const s0 = setup();
    if (!s0) return;
    const sid = s0.id;
    // (where the part's placement is: a move while the engine answered shifts the bounds asked for
    // by as much; the turn's pivot and the part's place after it are of the project as it is then)
    const fp0 = placeFp(t.doc, sid);
    if (!fp0) return;
    const shiftFrom = (doc) => placeShift(doc, sid, fp0);
    const bail = (sh) => (sh === false ? RETRY : undefined);
    let lo, hi, len, box, turns, fpF;
    try {
      // (a copy of the project as it is now: a call held back behind a plan is posted later, and
      // would be given the project as it is then, with a move made meanwhile in it)
      const mt = (await engine("meshTriangles", structuredClone(t.doc), { setup: sid }, state.mesh)).result;
      [lo, hi] = mt.bounds;
      turns = mt.axis;
      // (a carried part's stock box moves with it: where it was when the engine was asked)
      fpF = placeFp(t.doc, sid);
      const fr = (await engine("setupFrame", structuredClone(t.doc), { setup: sid })).result;
      len = fr.stock?.length;
      box = fr.stock_box;
    } catch (e) {
      return showError(`${label}: ${e.message}`);
    }
    if (!fpF || fpF.rest !== fp0.rest) return RETRY;
    // (the engine's answers took a while: a plan ahead of them held the engine, and the plan's end
    // brought the project back from the engine, a new `t.doc`; the edit is made on the project as it
    // is after the last answer, in one go, never on a copy that was dropped meanwhile)
    const r = (v) => Math.round(v * 1000) / 1000;
    // a quarter turn (about the part's middle), or none at all
    if (which === "turn" || which === "unturn") {
      const mid0 = [0, 1, 2].map((i) => (lo[i] + hi[i]) / 2);
      // (the turn, or 0°, on setup `x` of `doc`, about the part's middle as `doc` has it)
      const edit = (doc, x, sh) => {
        if (which === "turn") return moveSetup(doc, x, { k: "XYZ".indexOf(data.axis), deg: +data.deg, pivot: mid0.map((v, i) => v + sh[i]) });
        if (carriedFrom(doc, x)) {
          if (!x.stock.rotate && !x.stock.turn) return null;
          delete x.stock.rotate;
          delete x.stock.turn;
          return "unturned";
        }
        const m = doc.models.find((y) => x.part?.includes(y.id) && y.kind === "mesh");
        if (!m?.rotate) return null;
        delete m.rotate;
        return "unturned";
      };
      // (on the 4th axis: kept on the axis, its middle where it was, its front where it was)
      // (in a vise, 0°: its middle where it was; the turns about its middle had moved it, and 0°
      // left it there)
      const keepsPlace = (doc, x) => !carriedFrom(doc, x) && (kindOfSetup(x) !== "vise" || which === "unturn");
      const vise = kindOfSetup(s0) === "vise";
      let b = null;
      let shC = [0, 0, 0];
      const was = placeFp(t.doc, sid);
      if (!was || was.rest !== fp0.rest) return RETRY;
      // (where the part is once turned: asked of a copy of the project with the turn made, so that
      // the project itself is not touched until the answer is in)
      const c = structuredClone(t.doc);
      const cs = c.setups.find((x) => x.id === sid);
      if (!cs) return;
      if (keepsPlace(c, cs)) {
        shC = shiftFrom(c);
        if (!shC) return bail(shC);
        if (!edit(c, cs, shC)) return;
        try {
          b = (await engine("meshTriangles", c, { setup: sid }, state.mesh)).result.bounds;
        } catch (e) {
          return showError(`${label}: ${e.message}`);
        }
      }
      // (after the last answer, with nothing awaited from here to the commit)
      // (the setup clicked on, though another may be selected by now)
      const s = t.doc.setups.find((x) => x.id === sid);
      if (!s) return;
      const shA = shiftFrom(t.doc);
      if (!shA) return bail(shA);
      const what = edit(t.doc, s, shA);
      if (!what) return;
      const m = b && keepsPlace(t.doc, s) ? t.doc.models.find((x) => s.part?.includes(x.id) && x.kind === "mesh") : null;
      if (m) {
        // (the middle and front as the project has them now; the turned bounds, from a copy
        // made earlier, moved along with any move since)
        const mid = mid0.map((v, i) => v + shA[i]);
        const bs = [0, 1].map((j) => b[j].map((v, i) => v + shA[i] - shC[i]));
        const d = vise ? [0, 1, 2].map((i) => mid[i] - (bs[0][i] + bs[1][i]) / 2) : [hi[0] + shA[0] - bs[1][0], mid[1] - (bs[0][1] + bs[1][1]) / 2, mid[2] - (bs[0][2] + bs[1][2]) / 2];
        // (its front where it was: the operations' X ranges where they are)
        m.translate = (m.translate || [0, 0, 0]).map((v, i) => r(v + d[i]));
      }
      return commit({ label: `Setup "${s.name || s.id}": the part ${label}.` });
    }
    // (the bounds asked for, moved along with a move made since)
    {
      const sh = shiftFrom(t.doc);
      if (!sh) return bail(sh);
      lo = lo.map((v, i) => v + sh[i]);
      hi = hi.map((v, i) => v + sh[i]);
      if (turns) turns = turns.map((v, i) => v + (sh[i + 1] || 0));
      if (box && carriedFrom(t.doc, t.doc.setups.find((x) => x.id === sid))) {
        const f = placeFp(t.doc, sid);
        const sb = f.t.map((v, i) => v - fpF.t[i]);
        box = { ...box, min: box.min.map((v, i) => v + sb[i]), max: box.max.map((v, i) => v + sb[i]) };
      }
    }
    const d = [0, 0, 0];
    if (box) {
      const c = [0, 1, 2].map((i) => (box.min[i] + box.max[i]) / 2 - (lo[i] + hi[i]) / 2);
      if (which === "cx" || which === "cxy") d[0] = c[0];
      if (which === "cy" || which === "cxy") d[1] = c[1];
      if (which === "cz") d[2] = c[2];
      if (which === "top") d[2] = box.max[2] - hi[2];
      if (which === "bottom") d[2] = box.min[2] - lo[2];
    }
    // (Mar's 5-blade impeller: its box's middle 0.58 mm off where it turns) a part round, or
    // the same every k-th of a turn, by where it turns about (on it within 0.01 mm: left); else
    // by its box's middle
    if (which === "axis") {
      if (turns) {
        if (Math.hypot(turns[0], turns[1]) >= 0.01) (d[1] = -turns[0]), (d[2] = -turns[1]);
      } else (d[1] = -(lo[1] + hi[1]) / 2), (d[2] = -(lo[2] + hi[2]) / 2);
    }
    if (which === "along") d[0] = -len / 2 - (lo[0] + hi[0]) / 2;
    if (which === "front") d[0] = -hi[0];
    if (which === "back") d[0] = -len - lo[0];
    if (d.every((v) => Math.abs(v) < 1e-4)) return;
    // (the setup as it is now, not as it was before the answers came)
    const s = t.doc.setups.find((x) => x.id === sid);
    if (!s) return;
    if (carriedFrom(t.doc, s)) {
      const off = (s.stock.offset || [0, 0, 0]).map((v, i) => r(v + d[i]));
      if (off.some((v) => v)) s.stock.offset = off;
      else delete s.stock.offset;
    } else {
      const m = t.doc.models.find((x) => s.part?.includes(x.id) && x.kind === "mesh");
      if (!m) return;
      m.translate = (m.translate || [0, 0, 0]).map((v, i) => r(v + d[i]));
    }
    // (the impeller: moved into the bar, its roughing's X range stayed where the part had
    // been) the setup's X ranges go along with the part
    rangesFollow(s, r(d[0]));
    await commit({ label: `Setup "${s.name || s.id}": the part ${label.toLowerCase()}.` });
  }

  /** (Mar #30) The setup's part scaled to `w` (along the view's X, Y and Z; 1: as in its file),
   *  its middle where it was. After the turns and moves asked before it (one after another, as
   *  they are: a typed scale asked again at each key, while the engine was held, made one pivot
   *  of the one before). */
  function scalePartTo(w, typing) {
    const run = placing.then(() => scaleOne(w, typing));
    placing = run.catch(() => {});
    return run;
  }
  async function scaleOne(w, typing) {
    for (let n = 0; n < 3; n++) {
      const got = await scaleAttempt(w, typing);
      if (got !== RETRY) return got;
    }
    showError("Scale: the part was changed while the engine answered; nothing was done, try again");
  }
  async function scaleAttempt(w, typing) {
    const s0 = setup();
    const m0 = s0 && meshModelOf(t.doc, s0);
    if (!m0) return;
    const sid = s0.id;
    const fp0 = placeFp(t.doc, sid);
    if (!fp0) return;
    let pivot;
    try {
      const [lo, hi] = (await engine("meshTriangles", structuredClone(t.doc), { setup: sid }, state.mesh)).result.bounds;
      pivot = [0, 1, 2].map((i) => (lo[i] + hi[i]) / 2);
    } catch (e) {
      return showError(`Scale: ${e.message}`);
    }
    // (the setup and its part looked for again, in the project as it is after the answer; the
    // middle moved with a move made meanwhile; a part replaced, or changed otherwise: not scaled)
    const s = t.doc.setups.find((x) => x.id === sid);
    const m = s && meshModelOf(t.doc, s);
    if (!m || m.id !== m0.id) return;
    const sh = placeShift(t.doc, sid, fp0);
    if (!sh) return sh === false ? RETRY : undefined;
    pivot = pivot.map((v, i) => v + sh[i]);
    const label = scaleSetup(t.doc, s, { to: w, pivot });
    if (label) await commit({ label, typing });
  }

  /** (Mar: "need a way to edit the type of setup after it's been added"; "just move up the
   *  icon based one") its type at the top of its details: the setup's own type cards (the
   *  form's, hidden further down), each choosing the form's own type button, so a change
   *  keeps what fits and turns the stock as there. */
  function typeRow(x) {
    const k = kindOfSetup(x) || (isBox(x) ? "vise" : "rotary");
    const cards = [...document.querySelectorAll("#setupDialog .sd-kind")].map((c) => {
      const v = c.dataset.kind;
      const inner = [...c.childNodes].filter((n) => n.nodeName !== "INPUT").map((n) => n.outerHTML ?? esc(n.textContent)).join("");
      return `<button type="button" class="sd-kind ${v === k ? "on" : ""}" data-setkind="${v}" aria-pressed="${v === k}" title="${esc(c.title || "")}">${inner}</button>`;
    });
    return `<fieldset class="sd-kinds setup-type" id="setupType"><legend>Setup type</legend>${cards.join("")}</fieldset>`;
  }

  /** (Mar) Where setup `x` starts (setup 2 and after): continuing from the setup before (its
   *  cut result, its part locked to it), or independent (its own stock and part, as setup 1). */
  function sourcePick(x) {
    const at = t.doc.setups.indexOf(x);
    if (at < 1) return "";
    const from = carriedFrom(t.doc, x);
    const prev = t.doc.setups[at - 1];
    return `<label class="source-pick" title="Continue from a setup before (its cut result, its part with it) or start independent (its own stock and part, placed freely)">Starts <select id="stSource" aria-label="Where this setup starts">
      <option value="carry" ${from ? "selected" : ""}>continuing from ${esc((from || prev).name || (from || prev).id)}</option>
      <option value="own" ${from ? "" : "selected"}>independent (its own stock and part)</option></select></label>`;
  }

  /** The models a setup's part may be: its own, another setup's (by file), or none. */
  function modelChoices(x) {
    const own = meshModelOf(t.doc, x);
    const seen = new Set(own ? [own.file] : []);
    const out = [];
    for (const o of t.doc.setups) {
      if (o === x) continue;
      const om = meshModelOf(t.doc, o);
      if (om && !seen.has(om.file) && window.__marcam.meshFor?.(om.file)) {
        seen.add(om.file);
        out.push({ value: `setup:${o.id}`, label: `as ${o.name || o.id}: ${om.file}` });
      }
    }
    return out;
  }

  /** The tool numbers a setup lists: those it was given, and those its operations use. */
  function toolsOf(x) {
    const ns = new Set([...(x.tools || []), ...x.operations.map((o) => o.tool).filter((n) => n != null)]);
    return [...ns].sort((a, b) => a - b);
  }
  /** A setup's tools in the tree: T number, name, size; one added from the library. */
  function setupTools(x) {
    const rows = toolsOf(x)
      .map((n) => {
        const e = t.doc.tools.find((y) => y.number === n);
        const i = e ? toolInfo(e) : null;
        const sel = t.focus === "tool" && t.tool === n && !t.selected;
        return `<div class="tree-tool ${sel ? "sel" : ""}" data-tool="${n}" draggable="true" title="Drag to reorder: the tools take the T numbers in the new order, and their operations follow"><span class="tree-label" data-act="tool">T${n} <span class="muted">${esc(i ? `${i.name || i.kind} · Ø${+(+i.diameter || 0).toFixed(3)}` : "not in the project")}</span></span><button type="button" class="tool-del" data-act="tooldel" aria-label="Remove T${n} from this setup" title="Remove T${n} from this setup (refused while an operation uses it; the tools above it move down one number)">✕</button></div>`;
      })
      .join("");
    return `<div class="tree-tools"><div class="tree-outname">Tools <button type="button" id="treeAddTool" class="small" title="A tool from the library for this setup (it gets the next tool number)">+ from library</button></div>${rows}${t.toolNote && t.toolNoteSetup === x.id ? `<div class="tool-note small" role="status">${esc(t.toolNote)}</div>` : ""}</div>`;
  }
  /** A tool's details: as the project has it (its number, what it is, its sizes). */
  function toolDetails(e, x) {
    const i = toolInfo(e);
    const sh = i.shape || {};
    const rows = [
      ["Number", `T${i.number}`],
      ["Name", i.name || ""],
      ["Kind", i.kind || ""],
      ["Diameter", sh.diameter != null ? `${sh.diameter} mm` : i.diameter != null ? `${i.diameter} mm` : ""],
      ["Tip diameter", sh.tip_diameter != null ? `${sh.tip_diameter} mm` : ""],
      ["Angle", sh.angle != null ? `${sh.angle}°` : ""],
      ["Flute length", i.flute_length != null ? `${i.flute_length} mm` : ""],
      ["Neck diameter", i.neck_diameter != null ? `${i.neck_diameter} mm` : ""],
      ["Neck length (from the tip)", i.neck_length != null ? `${i.neck_length} mm` : ""],
      ["Shank diameter", i.shank_diameter != null ? `${i.shank_diameter} mm` : ""],
      ["Shank taper", i.shank_taper != null ? `${i.shank_taper} mm` : ""],
      ["Flutes", i.flutes != null ? String(i.flutes) : ""],
      ["Stickout", i.stickout != null ? `${i.stickout} mm` : ""],
      ["From", e.library ? `library ${e.library}` : "this project"],
      ["Used by", x.operations.filter((o) => o.tool === i.number).map((o) => o.id).join(", ") || "no operation yet"],
    ].filter(([, v]) => v);
    return `<div class="tree-outname">T${i.number} <span class="muted">tool</span></div><table class="small tool-details">${rows.map(([k, v]) => `<tr><td class="muted">${esc(k)}</td><td>${esc(v)}</td></tr>`).join("")}</table>
      <div class="muted small">Its sizes and cutting data are edited in the Tool library.</div>`;
  }

  // ------------------------------------------------------------ NC exports (see exports.js)
  // (`s` below is a setup as its pack shown, see packView: its exports are the pack's)
  /** Setup `s` with the pack shown of it. */
  const shownPack = (s) => packView(s, window.__marcam.packShown(s.id, t.doc));
  /** Setup `sid`'s pack `pack` as the project has it now (none: the setup or the pack is gone). */
  const packIn = (sid, pack) => {
    const s = t.doc.setups.find((x) => x.id === sid);
    return s && packsOf(s).some((p) => p.id === pack) ? packView(s, pack) : null;
  };
  const expSetup = () => (setup() ? shownPack(setup()) : null);
  const packId = (s) => s.pack ?? FIRST;
  /** Whether the results are of setup `s`'s pack. */
  const resultsOf = (s, r = state.result) => !!r && (r.setupId ?? null) === s.id && (r.pack ?? FIRST) === packId(s);
  /** The plan's entry for export `name` of setup `s`, when the results are this setup's. */
  function exportResult(s, name) {
    const r = state.result;
    if (!resultsOf(s)) return null;
    return r.exports?.find((e) => e.name === name) || null;
  }
  /** The setup's operations in the order they are machined (the files' in turn). */
  const opsInOrder = (s) => s.outputs.flatMap((o) => o.operations).map((id) => s.operations.find((o) => o.id === id)).filter(Boolean);
  /** The setup's NC exports, under its files: each with whether its file is in sync. */
  function exportsList(whole) {
    const s = shownPack(whole);
    const rows = (s.exports || [])
      .map((e) => {
        const st = statusNow(s, e);
        const n = e.operations.length;
        return `<div class="tree-exp ${t.focus === "export" && !t.selected && t.export === e.name ? "sel" : ""}" data-export="${esc(e.name)}" draggable="true" title="Drag to reorder (or Alt+Up / Alt+Down)">
          <span class="tree-label" data-act="export" title="This export's operations and file">${esc(e.name)}.nc <span class="muted">${n} op${n === 1 ? "" : "s"}</span></span>
          ${(() => { const [k, mark, title] = exportGen(s, e); return `<span class="exp-gen ${k}" data-exp-gen="${esc(e.name)}" title="${esc(title)}" aria-label="${esc(title)}">${mark}</span>`; })()}
          <span class="exp-state ${st.kind}" data-exp-state="${esc(e.name)}" title="${esc(st.long)}">${esc(st.text)}</span>
          <button type="button" data-act="writeexp" class="exp-write" aria-label="Write ${esc(e.name)}.nc" title="Write ${esc(e.name)}.nc${canPickFile() ? " (to the file chosen for it)" : ""}">⤓</button></div>`;
      })
      .join("");
    const picked = t.multi?.size ? ` (the ${t.multi.size} picked)` : t.selected ? " (the selected operation)" : " (every operation; Ctrl-click operations to pick some)";
    return `<div class="tree-exports" id="treeExports"><div class="tree-exphead"><span class="muted">NC exports</span>
      <button type="button" id="treeAddExport" title="A named set of operations written to a .nc file of its own${esc(picked)}">+ New</button>${s.exports?.length || whole.packs?.length ? '<button type="button" id="treeAddPack" title="Another pack of NC exports for this setup, starting as a copy of this one: its own files in its own order, each pack simulated and checked by itself">+ Pack</button>' : ""}</div>${packRow(whole, s)}${rows}</div>`;
  }
  /** Which pack is shown, and what is done with it (a setup with several). */
  function packRow(whole, s) {
    if (!whole.packs?.length) return "";
    const packs = packsOf(whole), id = packId(s), name = packs.find((p) => p.id === id).name;
    const options = (at) => packs.map((p) => `<option value="${esc(p.id)}" ${p.id === at ? "selected" : ""}>${esc(p.name)}</option>`).join("");
    const k = t.doc.setups.indexOf(whole);
    const next = t.doc.setups.slice(k + 1).find((x) => x.stock?.shape === "from_previous" && sourceOf(x) === whole);
    return `<div class="row small pack-row" id="packRow">${t.packNaming === id
      ? `<input id="packName" name="packName" aria-label="The pack's name" value="${esc(name)}" spellcheck="false" autocomplete="off">`
      : `<select id="packShown" aria-label="The export pack shown" title="The export pack shown: its files and their order, simulated and checked by itself">${options(id)}</select>`}
      ${t.packNaming === id ? "" : `<button type="button" id="packRename" aria-label="Rename the pack ${esc(name)}" title="Rename this pack">✎</button>`}
      <button type="button" id="packDelete" aria-label="Delete the pack ${esc(name)}" title="Delete this pack (its operations stay; files written stay)">✕</button>
      <button type="button" id="packExport" aria-label="Export all NC of ${esc(name)}" title="Export all NC of this pack" ${t.expAll || !s.exports?.length ? "disabled" : ""}>⤓</button></div>
      ${next ? `<div class="row small pack-row"><label for="packCarry">${esc(next.name || next.id)} continues from</label> <select id="packCarry" title="The pack whose cut stock the setup after this one starts with">${options(carryPack(whole))}</select></div>` : ""}`;
  }
  /** The setup whose cut stock setup `x` starts with. */
  function sourceOf(x) {
    const k = t.doc.setups.indexOf(x);
    return x.stock.from ? t.doc.setups.find((y) => y.id === x.stock.from) : t.doc.setups[k - 1];
  }
  /** Pack `id` of the setup shown from now on. */
  function showPack(id) {
    t.packNaming = null;
    if (t.focus === "export") t.focus = "setup";
    window.__marcam.showPack(t.setup, id);
    render();
  }
  async function newPack() {
    const s = setup();
    const id = addPack(s, window.__marcam.packShown(s.id, t.doc));
    for (const e of packView(s, id).exports) moveChosen(expKey(packView(s, id), e.name), null);
    await commit({ label: `Added the export pack ${packsOf(s).find((p) => p.id === id).name}.`, display: true });
    showPack(id);
  }
  async function namePack(name) {
    const s = setup(), id = window.__marcam.packShown(s.id, t.doc), was = packsOf(s).find((p) => p.id === id).name;
    t.packNaming = null;
    if (name.trim() === was) return render();
    if (!renamePack(s, id, name)) {
      showError(name.trim() ? `There is already an export pack named ${name.trim()} in this setup.` : "An export pack needs a name.");
      return render();
    }
    showError("");
    await commit({ label: `Renamed the export pack to ${name.trim()}.`, display: true });
    if (state.result) window.__marcam.selectTab?.(state.tab);
  }
  async function dropPack() {
    const s = setup(), id = window.__marcam.packShown(s.id, t.doc), name = packsOf(s).find((p) => p.id === id).name;
    const files = (p) => packView(s, p).exports.map((e) => expKey(packView(s, p), e.name));
    const gone = [...files(id), ...(id === FIRST ? files(s.packs[0].id) : [])];
    const shown = deletePack(s, id);
    // (the files chosen for it forgotten, and the next one's when it takes the first's place: after an
    // Undo neither would write over the other's)
    t.expFiles = (t.expFiles || Promise.resolve()).then(async () => {
      for (const k of gone) await moveChosen(k, null);
    }).catch(() => {});
    t.chosen?.clear();
    await commit({ label: `Deleted the export pack ${name}.`, display: true });
    showPack(shown);
    // (the first one deleted: what is shown is the next, in the first's place)
    if (id === FIRST) window.__marcam.packChanged();
  }
  /** [`exportStatus`], and out of sync while the toolpaths shown are not of the project as it is. */
  function statusNow(s, e) {
    const st = exportStatus(e, exportResult(s, e.name));
    const why = st.kind === "ok" && window.__marcam.outdated?.(s.id, e.operations);
    return why ? { kind: "stale", text: "⚠ out of sync", long: `Out of sync: ${why}. Writing it plans them first.` } : st;
  }
  /** An export's details: its name, its operations (ticked), its state, Write. */
  function exportPane(s, e) {
    const st = statusNow(s, e);
    const on = new Set(e.operations);
    const ops = opsInOrder(s)
      .map((op) => `<label class="exp-op ${op.enabled === false ? "off" : ""}"><input type="checkbox" data-exp-op="${esc(op.id)}" ${on.has(op.id) ? "checked" : ""}> ${esc(op.name || typeOf(op.type)?.title || op.type)} <span class="muted">${esc(op.id)} · T${op.tool}</span></label>`)
      .join("");
    setTimeout(() => showChosen(s, e), 0);
    return `<div id="exportPane"><div class="tree-outname">${esc(e.name)}.nc <span class="muted">NC export</span></div>
      <div class="row small"><label for="expName">Name</label> <input id="expName" name="expName" value="${esc(e.name)}" spellcheck="false" autocomplete="off"><span class="muted">.nc</span></div>
      <div class="small exp-status ${st.kind}" id="expStatus">${esc(st.long)}</div>
      <div class="small muted" id="expFile">${esc(chosenText(t.chosen?.get(expKey(s, e.name))))}</div>
      <div class="small muted">Its operations, in the order they are machined:</div>
      <div class="exp-ops" id="expOps">${ops}</div>
      <div class="row small"><button type="button" id="expWrite" class="primary">Write ${esc(e.name)}.nc</button>
      ${canPickFile() ? '<button type="button" id="expWriteAs" title="Write it to another file (later writes go there)">Save as...</button>' : ""}
      <button type="button" id="expDelete" title="Delete this export (its operations stay; a file written stays)">Delete</button></div></div>`;
  }
  const expKey = (s, name) => exportKey(t.doc?.name || "untitled", s.pack ? `${s.id}/${s.pack}` : s.id, name);
  // (Mar: each export's NC generation, live: waiting on its toolpaths, generating, ready, or
  // an error and why; beside whether the file written is in sync)
  t.expBusy ||= new Set();
  t.expErr ||= new Map();
  /** An export's G-code: [kind, mark, tooltip]. */
  function exportGen(s, e) {
    const of = window.__marcam?.opState;
    const states = e.operations.map((id) => of?.(s.id, id));
    const k = expKey(s, e.name);
    if (t.expErr.has(k)) return ["error", "⚠", `Its G-code could not be made: ${t.expErr.get(k)}`];
    if (states.includes("paused") || states.includes("held")) return ["waiting", "◌", "Waiting: one of its operations is paused (click its pause mark in the tree to resume)"];
    if (t.expMoving || t.expBusy.has(k) || states.includes("planning")) return ["generating", "⟳", "Generating: its G-code is being made from its operations' toolpaths"];
    const res = exportResult(s, e.name);
    if (!res || states.includes("pending")) return ["waiting", "◌", "Waiting on its operations' toolpaths"];
    if (res.refused) return ["error", "⚠", res.refused];
    if (!res.fingerprint) return ["error", "⚠", "Nothing to write: none of its operations is planned (tick some, or enable them)"];
    if (states.includes("error")) return ["error", "⚠", `Ready without ${res.missing?.length || "some"} of its operations: they are not planned (see their messages)`];
    return ["ready", "●", `Ready: its G-code made from the toolpaths (${res.lines.toLocaleString("en")} lines)`];
  }
  /** The exports' rows' states as they are now (no redraw: called as plans go). */
  function renderExportStates() {
    const s = expSetup();
    if (!s) return;
    for (const el of document.querySelectorAll("#tree [data-exp-gen]")) {
      const e = s.exports?.find((x) => x.name === el.dataset.expGen);
      if (!e) continue;
      const [k, mark, title] = exportGen(s, e);
      if (el.textContent !== mark) el.textContent = mark;
      if (!el.classList.contains(k)) el.className = `exp-gen ${k}`;
      if (el.title !== title) { el.title = title; el.setAttribute("aria-label", title); }
    }
    for (const el of document.querySelectorAll("#tree [data-exp-state]")) {
      const e = s.exports?.find((x) => x.name === el.dataset.expState);
      if (!e) continue;
      const st = statusNow(s, e);
      if (el.textContent !== st.text) el.textContent = st.text;
      if (!el.classList.contains(st.kind)) el.className = `exp-state ${st.kind}`;
      if (el.title !== st.long) el.title = st.long;
    }
    const pane = $("expStatus");
    const e = t.focus === "export" && s.exports?.find((x) => x.name === t.export);
    if (pane && e) {
      const st = statusNow(s, e);
      if (pane.textContent !== st.long) pane.textContent = st.long;
      pane.className = `small exp-status ${st.kind}`;
    }
  }
  /** (Mar: "adding an nc export regenerates all the toolpaths (when it shouldn't regen
   *  anything)") An export added, renamed, deleted or its operations ticked changes no
   *  toolpath: nothing is planned, its G-code is made from the toolpaths planned (the engine's
   *  last plan), the rows' states live meanwhile. */
  async function postExportsNow() {
    const s = expSetup();
    const r = state.result;
    // (the order of its files changed, their toolpaths with it: posted with the plan under way)
    if (!s || !resultsOf(s, r) || window.__marcam.orderChanged(s.id)) return renderExportStates();
    const keys = (s.exports || []).map((e) => expKey(s, e.name));
    const of = exportsKey(s);
    let again = false;
    for (const k of keys) {
      t.expBusy.add(k);
      t.expErr.delete(k);
    }
    renderExportStates();
    try {
      const { result } = await engine("postExports", window.__marcam.packed(t.doc), { setup: s.id });
      if (state.result === r && resultsOf(s, r)) {
        r.exports = result.exports;
        r.exportsOf = of;
      } else if (state.result === r) again = true;
    } catch (err) {
      for (const k of keys) t.expErr.set(k, err.message);
    }
    for (const k of keys) t.expBusy.delete(k);
    renderExportStates();
    // (another pack shown meanwhile, run the same: its own)
    if (again) await exportsLanded();
  }
  /** Whether the results' exports were posted from others than setup `s` has now: another order
   *  (an export may need an operation one before it holds), names or operations. */
  function exportsBehind(s) {
    const r = state.result;
    if (!resultsOf(s)) return false;
    return (r.exportsOf ?? exportsKey(state.job?.setups?.find((x) => x.id === s.id))) !== exportsKey(s);
  }
  /** A plan landed: its exports are those the project had when it began. */
  function exportsLanded() {
    const s = expSetup();
    if (!s || t.expMoving) return null;
    // (or that could not be posted meanwhile, their planning worker started anew)
    return exportsBehind(s) || s.exports?.some((e) => t.expErr.has(expKey(s, e.name))) ? postExportsNow() : null;
  }
  /** (Mar, 2026-12-30: "need to have a way to reorder NC exports by drag and drop") Export `name`
   *  put before or after export `target` (see reorderExports): one edit, undoable. Nothing is
   *  planned: the exports are posted again from the toolpaths there are, in the new order. */
  async function moveExport(name, target, after) {
    const s = expSetup();
    const renamed = s && reorderExports(s, name, target, after, opTitle);
    if (!renamed) return;
    const now = new Map(renamed);
    const to = (n) => now.get(n) ?? n;
    // (the name in its field, not being typed over: the new one, or the field would be drawn with
    // the old one again)
    const field = document.activeElement;
    if (field?.id === "expName" && field.value === t.export) field.value = to(t.export);
    if (t.focus === "export") t.export = to(t.export);
    // (the lines keep what they say until the exports are posted in the new order)
    const r = state.result;
    if (r?.exports && resultsOf(s)) {
      // (of no order the project can have until they are posted again: also when this is undone first)
      r.exportsOf = "";
      r.exports = r.exports.map((e) => ({ ...e, name: to(e.name) }));
    }
    for (const n of renamed.flat()) t.chosen?.delete(expKey(s, n));
    // (one being written, waiting for a plan: written as it is named then)
    for (const w of t.expWrites || []) if (w.sid === s.id && w.pack === packId(s)) w.name = to(w.name);
    const files = (t.expFiles = (t.expFiles || Promise.resolve()).then(() => moveChosenAll(renamed, (n) => expKey(s, n))).catch(() => {}));
    t.expMoving = (t.expMoving || 0) + 1;
    try {
      await commit({ label: `Moved the NC export ${to(name)}.`, display: true });
      showExportRow(to(name));
    } finally {
      t.expMoving--;
    }
    await postExportsNow();
    await files;
    const open = t.focus === "export" && expSetup()?.exports?.find((e) => e.name === t.export);
    if (open) await showChosen(expSetup(), open);
  }
  /** Alt+Up / Alt+Down: export `name` one place up or down. */
  async function nudgeExport(name, dir) {
    const list = expSetup()?.exports || [];
    const k = list.findIndex((e) => e.name === name);
    const over = k < 0 ? null : list[k + dir];
    if (over) await moveExport(name, over.name, dir > 0);
  }
  /** An export's row brought into the list's view (the list keeps its scroll when drawn
   *  again: a new one at its end was below it until the list was clicked). */
  function showExportRow(name) {
    const row = [...document.querySelectorAll("#treeExports .tree-exp")].find((x) => x.dataset.export === name);
    row?.scrollIntoView({ block: "nearest" });
  }
  const chosenText = (f) => (f ? `Writes to ${f} (the file chosen for it).` : canPickFile() ? "The first write asks where to save it; later writes go to that file." : "Each write downloads it.");
  /** Say which file an export writes to (looked up, kept for the next drawing). */
  async function showChosen(s, e) {
    const key = expKey(s, e.name);
    const f = await chosenFile(key);
    (t.chosen ||= new Map()).set(key, f);
    const el = document.getElementById("expFile");
    const text = chosenText(f);
    if (el && t.export === e.name && el.textContent !== text) el.textContent = text;
  }
  /** (Mar, 2026-12-07: "NC export names should default to the name of the operation with an
   *  appended number if not a unique name. They should be prepended with index for the order of the
   *  NC files. The middle field should be the T# index. so like 1-T1-Facing") A new export's name:
   *  its place in the setup's exports, its tools (T1, or T1+T2 when its operations use several, in
   *  their order) and its first operation's name, made a file name (no characters Windows refuses,
   *  spaces as _), with -2, -3... when another export already has that operation's name. A name
   *  typed later is kept as typed. */
  function exportName(s, ops) {
    const byId = (id) => s.operations.find((o) => o.id === id);
    return ncName(s.exports.length + 1, ops.map(byId).filter(Boolean), s.exports.map((e) => e.name), opTitle, "export");
  }
  /** An operation's name when it has none: its type's title. */
  const opTitle = (o) => typeOf(o.type)?.title || o.type;
  async function newExport() {
    const s = expSetup();
    if (!s) return;
    const order = opsInOrder(s).map((o) => o.id);
    const want = t.multi?.size ? [...t.multi] : t.selected && order.includes(t.selected) ? [t.selected] : opsInOrder(s).filter((o) => o.enabled !== false).map((o) => o.id);
    s.exports ||= [];
    const ops = order.filter((id) => want.includes(id));
    const name = exportName(s, ops);
    s.exports.push({ name, operations: ops, given_name: name });
    // (a file chosen for one that had this name before is not this one's)
    moveChosen(expKey(s, name), null);
    t.multi = null;
    t.focus = "export";
    t.export = name;
    t.selected = null;
    await commit({ label: `Added the NC export ${name}.`, display: true });
    showExportRow(name);
    await postExportsNow();
  }
  async function doWriteExport(name, pick) {
    const s = expSetup();
    const e = s?.exports?.find((x) => x.name === name);
    if (!s || !e) return;
    const sid = s.id, pack = packId(s);
    const now = () => packIn(sid, pack);
    // (its name as it is now: see moveExport)
    const w = { sid, pack, name };
    // (Mar) an operation of it paused: its file would be written without it
    const paused = window.__marcam.pausedAmong?.(sid, e.operations, pack) || [];
    if (paused.length) return showError(`${name}.nc is not written: ${paused.join(", ")} ${paused.length === 1 ? "is" : "are"} paused or waiting on a paused operation. Click the pause mark in the tree to resume, then write it.`);
    // (known already not to be written: said before the file chooser, as Chrome empties the file
    // chosen when the chooser closes)
    if (window.__marcam.planIdle()) {
      const { why, now } = window.__marcam.currentNow();
      const refused = why ?? (now && !exportsBehind(s) ? exportResult(s, name)?.refused?.replace(/^Not written: /, "") : null);
      if (refused) return showError(`${name}.nc is not written: ${refused}`);
    }
    (t.expWrites ||= new Set()).add(w);
    try {
      const done = await writeExport({
        name,
        key: expKey(s, name),
        pick,
        whenSettled: async () => {
          await window.__marcam.whenCurrent();
          // (one paused meanwhile: see above)
          const held = window.__marcam.pausedAmong?.(sid, now()?.exports?.find((x) => x.name === w.name)?.operations || [], pack) || [];
          if (held.length) throw new Error(`${held.join(", ")} ${held.length === 1 ? "is" : "are"} paused or waiting on a paused operation.`);
          // (the exports put in another order, or edited, just before: posted as they are now, or
          // one that must not be written in this order would be)
          const s = now();
          if (!s?.exports?.some((x) => x.name === w.name)) throw new Error(`the export was renamed or deleted meanwhile.`);
          if (setup()?.id === sid && exportsBehind(s)) await postExportsNow();
          if (exportsBehind(now() || s) || window.__marcam.orderChanged(sid, pack)) throw new Error(`its G-code is not up to date${t.expErr.has(expKey(s, w.name)) ? ` (${t.expErr.get(expKey(s, w.name))})` : ". Write it again"}.`);
        },
        now: () => ({ name: w.name, key: expKey(s, w.name) }),
        current: () => exportResult(now() || s, w.name),
        // (Mar, 2026-12-26) a rapid through the stock in its operations, found by the simulation
        // of the results shown: asked, Continue or Cancel (when: see writeExport)
        confirm: () => {
          const r = window.__marcam.state.result;
          const ops = (now() || s).exports?.find((x) => x.name === w.name)?.operations || [];
          if (!resultsOf(s, r) || !window.__marcam.rapidsOf) return true;
          return window.__marcam.confirmRapids(`${w.name}.nc`, window.__marcam.rapidsOf(null, new Set(ops)));
        },
      });
      if (!done) return;
      // the fingerprint written: in sync until the toolpaths change
      const x = now()?.exports?.find((y) => y.name === w.name);
      if (!x) return;
      // (Mar, 2026-12-08: "you should be able to regen the NC just by saving the file again. its
      // not clear if that is happening or not") each write makes the G-code again from the
      // toolpaths as they are once planning is done; what it wrote is said: changed since the last
      // write, or the same
      const was = x.posted;
      x.posted = done.fingerprint;
      x.posted_at = new Date().toISOString();
      delete x.posted_as;
      await commit({ label: `Wrote ${w.name}.nc.`, display: true });
      const since = !was ? "" : was === done.fingerprint ? ": the same G-code as its last write (its toolpaths have not changed)" : ": its G-code changed since its last write";
      window.__marcam.setStatus?.(`Wrote ${done.file} (${done.lines.toLocaleString("en")} lines) from the current toolpaths${since}`, "done");
    } catch (err) {
      showError(`Could not write ${w.name}.nc: ${err.message}`);
    } finally {
      t.expWrites.delete(w);
    }
  }

  const exportAll = setupExportAll({ t, $, esc, commit, exportsBehind, postExportsNow });

  /** A setup's line in the tree (its `<div class="tree-setup">` left open): a fold button,
   *  its name (selecting it shows the setup's details), its kind. */
  function setupHead(x, active) {
    const open = isOpen(x);
    return `<div class="tree-setup ${active ? "active" : ""} ${active && !t.selected && (!t.focus || t.focus === "setup") ? "sel" : ""}" data-setup="${esc(x.id)}">
      <div class="tree-setuphead" draggable="true" title="Drag to reorder the setups"><button type="button" class="twisty" data-act="fold" aria-expanded="${open}" aria-label="Show the operations of ${esc(x.name || x.id)}">${open ? "▾" : "▸"}</button>
      <span class="tree-label" data-act="setup" title="This setup's details">${esc(x.name || x.id)}</span> <span class="muted">${esc(KIND_NAMES[kindOfSetup(x)])} · ${x.operations.length} op${x.operations.length === 1 ? "" : "s"}</span>
      ${exportAll.ofSetup(x)}<button type="button" class="setup-del" data-act="delsetup" aria-label="Delete the setup ${esc(x.name || x.id)}" title="Delete this setup (and its operations)">✕</button></div>`;
  }
  /** Another setup's operations (when unfolded): selecting one goes to that setup. */
  function otherOps(x) {
    if (!isOpen(x)) return "";
    return `<div class="tree-setupbody">${x.outputs
      .flatMap((o) => o.operations)
      .map((id) => x.operations.find((o) => o.id === id))
      .filter(Boolean)
      .map((op) => `<div class="tree-op other ${op.enabled === false ? "off" : ""}" data-op="${esc(op.id)}"><span class="tree-label" data-act="select">${esc(op.name || typeOf(op.type)?.title || op.type)} <span class="muted">${esc(op.id)} · T${op.tool}</span></span></div>`)
      .join("")}</div>`;
  }
  const isOpen = (x) => (t.fold?.has(x.id) ? t.fold.get(x.id) : x.id === t.setup);
  /** Delete setup `id` (Mar): with its operations, and the tools and models nothing else
   *  uses; asked first when it has operations. The last one too: what is left is a new
   *  project's (no setups, models, tools or part; the tool library kept). The setups that took their
   *  stock from it take it from the one before it (or, with none, the stock it had), and say
   *  so. Undoable. */
  async function deleteSetup(id) {
    const doc = t.doc;
    const k = doc.setups.findIndex((x) => x.id === id);
    if (k < 0) return;
    const s = doc.setups[k];
    const n = s.operations.length;
    if (n && !window.confirm(`Delete "${s.name || s.id}" and its ${n} operation${n === 1 ? "" : "s"}? (Edit > Undo brings it back.)`)) return;
    if (t.picking) endPicking(false);
    const name = s.name || s.id;
    if (doc.setups.length === 1) {
      // (Mar) the last: as a new project, its name kept (the part goes with it; Undo
      // brings it all back)
      doc.setups = [];
      doc.models = [];
      doc.tools = [];
      t.setup = null;
      t.focus = null;
      t.selected = null;
      t.draft = null;
      t.retype = null;
      // (the part goes as an edit: the snapshot before it keeps the part, for Undo)
      const h = window.__marcam.project?.history;
      if (h) h.loading = false;
      state.extraMeshes?.clear();
      window.__marcam.setMesh?.(null, "");
      await commit({ label: `Deleted the setup "${name}" (the last).` });
      window.__marcam.clearResults?.("No setups yet.", ["add"]);
      return;
    }
    const before = doc.setups[k - 1] || null;
    doc.setups.splice(k, 1);
    t.setupNotes ||= {};
    // the setups that took their stock from it
    doc.setups.forEach((x, i) => {
      if (x.stock?.shape !== "from_previous") return;
      const named = x.stock.from;
      const fromIt = named ? named === id : i === k;
      if (!fromIt) return;
      if (before) {
        // from the one before it: named, unless it is now just before this one
        if (doc.setups[i - 1]?.id === before.id) delete x.stock.from;
        else x.stock.from = before.id;
        t.setupNotes[x.id] = `Its stock came from "${name}", deleted: now from "${before.name || before.id}".`;
      } else {
        // nothing before: the stock the deleted one had (its own, not carried)
        x.stock = structuredClone(s.stock);
        t.setupNotes[x.id] = `Its stock came from "${name}", deleted: now new stock, as "${name}" had (Generate to plan it).`;
      }
    });
    // the tools and models nothing else uses
    const used = new Set(doc.setups.flatMap((x) => [...(x.tools || []), ...x.operations.map((o) => o.tool)]));
    doc.tools = (doc.tools || []).filter((tl) => used.has(tl.number));
    const models = new Set(doc.setups.flatMap((x) => x.part || []));
    doc.models = (doc.models || []).filter((m) => models.has(m.id));
    if (t.setup === id) switchSetup(doc.setups[Math.max(0, k - 1)].id);
    t.focus = "setup";
    t.selected = null;
    await commit({ label: `Deleted the setup "${name}".` });
  }

  /** Move setup `id` before or after setup `target` (Mar: drag and drop in the tree). Each setup
   *  keeps its operations, stock, part and work zero; a setup that carried the stock of "the one
   *  before" keeps carrying from the setup it did (named now, unless it is still just before).
   *  Refused, nothing changed, when a setup would then carry from one after it (or the first
   *  would carry). Undoable; operations are not touched (their setup is the same one). */
  async function reorderSetup(id, target, after) {
    const doc = t.doc;
    if (!doc || id === target) return false;
    const from = doc.setups.findIndex((x) => x.id === id);
    if (from < 0 || !doc.setups.some((x) => x.id === target)) return false;
    const names = (x) => `"${x.name || x.id}"`;
    // who each carrying setup takes its stock from, by id, as the order is now
    const source = new Map();
    doc.setups.forEach((x, i) => {
      if (x.stock?.shape === "from_previous") source.set(x.id, x.stock.from || doc.setups[i - 1]?.id || null);
    });
    const moved = doc.setups[from];
    const order = doc.setups.filter((x) => x.id !== id);
    order.splice(order.findIndex((x) => x.id === target) + (after ? 1 : 0), 0, moved);
    if (order.every((x, i) => x === doc.setups[i])) return false;
    for (let i = 0; i < order.length; i++) {
      const x = order[i];
      if (!source.has(x.id)) continue;
      const src = source.get(x.id);
      const at = order.findIndex((y) => y.id === src);
      if (!src || at < 0 || at >= i) {
        const why = `${names(x)} takes its stock from ${at >= 0 ? names(order[at]) : "the setup before it"}, so it has to stay after it.`;
        window.__marcam.setStatus?.(`Not moved: ${why}`, "ready");
        return false;
      }
    }
    if (t.picking) endPicking(false);
    for (let i = 0; i < order.length; i++) {
      const x = order[i];
      if (!source.has(x.id)) continue;
      // (named only where it is not the one just before: the default stays the default)
      if (order[i - 1]?.id === source.get(x.id)) delete x.stock.from;
      else x.stock.from = source.get(x.id);
    }
    doc.setups = order;
    await commit({ label: `Moved the setup ${names(moved)}.` });
    return true;
  }

  /** Another setup is worked on: what was being edited here is dropped. */
  function switchSetup(id) {
    if (id === t.setup) return;
    if (t.picking) endPicking(false);
    t.setup = id;
    if (detected.get(id)?.failed) detected.delete(id);
    // (its toolpaths are not the ones shown: planned (live, from the cache) or marked out of
    // date; the eyes and the playback were another setup's, Mar's hide/show trouble)
    queueMicrotask(() => window.__marcam.setupSwitched?.());
    t.focus = null;
    t.selected = null;
    t.draft = null;
    t.retype = null;
    t.typeNote = null;
  }

  /** The tree's contents replaced: what lives in it but is not drawn by it (the tool library's
   *  panel, the setup's form) taken out first, to the page, as they are (never left detached:
   *  the app looks their fields up by id); the tree puts them back where they belong. */
  /** The add controls' ids: a setup's type and where it starts, an operation's type. */
  const ADD_CONTROLS = ["treeAddSetup", "treeAddKind", "treeAddFrom", "treeAddType", "treeAdd"];
  function setTree(html) {
    window.__marcam.tools?.host?.(null);
    const dlg = document.getElementById("setupDialog");
    if (dlg && $("tree").contains(dlg)) document.body.appendChild(dlg);
    // (the add controls' choices kept when the tree is drawn again, as it is when a plan
    // lands: a type picked, then Add clicked, added the list's first type instead) the new
    // setup's type and start as they were, the operation type picked in this setup
    const kept = { treeAddKind: $("treeAddKind")?.value, treeAddFrom: $("treeAddFrom")?.value, treeAddType: t.addTypes?.[t.setup] };
    $("tree").innerHTML = html;
    for (const [id, v] of Object.entries(kept)) {
      const e = $(id);
      if (e && v != null && [...e.options].some((o) => o.value === v)) e.value = v;
    }
    // (a setup being added: nothing to add to until it is there, then its own types; the
    // controls only greyed, nothing moves)
    if (t.addingSetup) for (const id of ADD_CONTROLS) if ($(id)) $(id).disabled = true;
  }

  /** The field focused inside `el`, with its caret (to be put back after drawing again). */
  function focusIn(el) {
    const a = document.activeElement;
    if (!el || !a || !el.contains(a) || !a.name) return null;
    let s = null, e = null;
    try {
      s = a.selectionStart;
      e = a.selectionEnd;
    } catch {}
    return { name: a.name, s, e };
  }
  function refocus(el, f) {
    if (!f) return;
    const x = el.querySelector(`[name="${CSS.escape(f.name)}"]`);
    if (!x || document.activeElement === x) return;
    x.focus({ preventScroll: true });
    try {
      if (f.s != null) x.setSelectionRange(f.s, f.e);
    } catch {}
  }
  /** The fields changed in `from` (not applied yet) put into `to`, where `to` was drawn from
   *  the same value (the operation's own value did not change meanwhile). */
  /** What was typed in the operation's form and not applied yet (by field name; `id` the
   *  operation): kept when the form is drawn again before it is, though what the field was
   *  drawn with changed meanwhile (an earlier edit of it planned and landing: full-25, GitHub's
   *  slow runner, Calculate feeds' 508 put back to the 305 applied just before). */
  const typedWaiting = new Map();
  function carryEdits(from, to) {
    if (!from || !to) return;
    const waiting = typedWaiting.id === t.selected ? typedWaiting : new Map();
    for (const a of from.querySelectorAll("input, select, textarea")) {
      if (!a.name) continue;
      const b = to.querySelector(`[name="${CSS.escape(a.name)}"]`);
      if (!b || b.type !== a.type) continue;
      // (a slider moved and not applied yet)
      if (a.dataset.moved) {
        b.dataset.moved = b.value = a.dataset.moved;
        continue;
      }
      if (a.type === "checkbox" || a.type === "radio") {
        if (a.checked !== a.defaultChecked && b.defaultChecked === a.defaultChecked) b.checked = a.checked;
      } else if (a.tagName === "SELECT") {
        // (the tool and the type act at once, through their own handlers; "__" values are
        // commands, such as adding a tool from the library: not edits waiting for Apply)
        if (a.name === "tool" || a.name === "__type" || a.value.startsWith("__")) continue;
        const was = [...a.options].find((o) => o.defaultSelected)?.value;
        const now = [...b.options].find((o) => o.defaultSelected)?.value;
        if (a.value !== was && now === was && [...b.options].some((o) => o.value === a.value)) b.value = a.value;
      } else if (a.value !== a.defaultValue && (b.defaultValue === a.defaultValue || a === document.activeElement || waiting.get(a.name) === a.value)) {
        b.value = a.value;
      }
    }
  }

  // ------------------------------------------------------------ visibility (view only)
  const eyeKey = (id) => `${t.setup}/${id}`;
  function isHidden(id) {
    return !!state.hidden?.has(eyeKey(id));
  }
  function setupOps() {
    return setup()?.operations.map((o) => o.id) || [];
  }
  function setEyes(fn) {
    const next = new Set(state.hidden);
    fn(next);
    window.__marcam.setHidden(next);
  }
  /** Repaint the eye buttons (after the view changed them). */
  function renderEyes() {
    if (t.doc) render();
  }

  // ------------------------------------------------------------ what the operation uses, in 3D
  // The selected operation's picks drawn over the part (faint; the one hovered in the
  // Geometry list brighter), so you see what it works on without picking.
  let overlay = null;
  let overlayKey = null;
  function dropOverlay() {
    const v = state.three;
    if (overlay && v && !v.failed) {
      v.scene.remove(overlay);
      overlay.traverse((o) => {
        o.geometry?.dispose();
        o.material?.dispose?.();
      });
    }
    overlay = null;
    overlayKey = null;
  }
  async function showUses(op) {
    const sigs = op?.picks || [];
    const key = op && sigs.length && !t.picking ? JSON.stringify([op.id, sigs, t.doc?.models, state.mesh?.length]) : null;
    if (key === overlayKey) return;
    dropOverlay();
    if (!key) return;
    overlayKey = key;
    const v = await getThree();
    if (!v || v.failed) return;
    const s = setup();
    const model = partModel(s);
    let regions, found;
    try {
      [{ result: regions }, { result: found }] = await Promise.all([
        engine("faceRegions", t.doc, JSON.stringify({ model, setup: s.id }), state.mesh),
        engine("resolvePicks", t.doc, { setup: s.id, model, index_a: op.index_a ?? 0, signatures: sigs }, state.mesh),
      ]);
    } catch {
      return;
    }
    if (overlayKey !== key) return;
    const bytes = (b64) => (typeof b64 === "string" ? Uint8Array.from(atob(b64), (c) => c.charCodeAt(0)) : b64);
    const tri = new Float32Array(bytes(regions.triangles).buffer);
    const of = new Uint16Array(bytes(regions.region_of).buffer);
    const { THREE } = v;
    const grp = new THREE.Group();
    found.picks.forEach((p, i) => {
      if (!p.faces) return;
      const want = new Set(p.faces);
      const ids = new Set(regions.regions.map((r, k) => (want.has(r.id) ? k : -1)).filter((k) => k >= 0));
      const on = p.lit ? decodePainted(p.lit, of.length) : null;
      const pos = [];
      for (let k = 0; k < of.length; k++) if (ids.has(of[k]) && (!on || on[k])) for (let q = 0; q < 9; q++) pos.push(tri[9 * k + q]);
      if (!pos.length) return;
      const g = new THREE.BufferGeometry();
      g.setAttribute("position", new THREE.Float32BufferAttribute(pos, 3));
      g.computeVertexNormals();
      const m = new THREE.Mesh(g, new THREE.MeshBasicMaterial({ color: 0x3b82f6, transparent: true, opacity: 0.35, depthTest: false, side: THREE.DoubleSide }));
      m.userData.geom = i;
      m.renderOrder = 5;
      grp.add(m);
    });
    overlay = grp;
    v.scene.add(grp);
  }
  /** The Geometry list's row `i` hovered (null: none): brighter in 3D. */
  function hoverUse(i) {
    for (const m of overlay?.children || []) {
      const on = m.userData.geom === i;
      m.material.opacity = on ? 0.75 : 0.35;
      m.material.color.setHex(on ? 0xf59e0b : 0x3b82f6);
    }
  }
  /** (Mar: hovering a picked entry lights that geometry on the part) the chip of feature `id`
   *  hovered (null: none): lit in 3D until the pointer leaves it or it is no longer picked. */
  let lit = null;
  function hoverChip(id, found = false) {
    const x = (id != null && (found || t.pick?.sel.has(id)) && t.pick?.list.find((y) => y.id === id)) || null;
    if (lit && lit.x === x && lit.pick === t.pick) return;
    if (!lit && !x) return;
    lit?.out();
    lit = x ? { x, found, pick: t.pick, out: lightUp(state.three, x, t.regions, t.pick.indexA) } : null;
    window.__marcam.kickView?.();
  }

  /** Remove pick `i` (or every pick) of the selected operation: the rest picked again (their
   *  fields follow); none left, the operation is as before picking. */
  async function removeUse(i) {
    const op0 = opById(t.selected);
    if (!op0?.picks?.length) return;
    const ty = typeOf(op0.type);
    const mode = pickModeOf(ty);
    const s0 = setup();
    const sid = s0.id;
    const id = op0.id;
    const gen = t.gen;
    const model = partModel(s0);
    // (the engine's answers took a while, a plan ahead of them held it, and the plan's end brought the
    // project back from the engine, a new `t.doc`: the operation is read again from it, after the last
    // answer, and the removal made there, in one go, never on the one of a project that was dropped.
    // Asked again, the picks to keep are those the operation has then: a move found them again)
    let got;
    try {
      got = await whilePartHolds(sid, async (doc) => {
        const cur = opIn(sid, id);
        if (!cur?.picks?.length) throw new Error("the operation was changed while the engine answered; nothing was removed, try again");
        const picks = JSON.stringify(cur.picks);
        const keep = i == null ? [] : cur.picks.filter((_, k) => k !== i);
        if (keep.length && !mode?.faces) {
          const { result: f } = await engine("resolvePicks", doc, { setup: sid, model, index_a: cur.index_a ?? 0, signatures: keep }, state.mesh);
          const ids = f.picks.filter((p) => p.id).map((p) => p.id);
          return { picks, keep, params: (await engine("applyPicks", doc, { type: cur.type, ids, setup: sid, model, tool: cur.tool, index_a: cur.index_a ?? 0, op: structuredClone(cur) }, state.mesh)).result.params };
        }
        // faces: the ones the rest cover
        if (mode?.faces) return { picks, keep, found: (await engine("resolvePicks", doc, { setup: sid, model, index_a: cur.index_a ?? 0, signatures: keep }, state.mesh)).result };
        return { picks, keep };
      });
    } catch (e) {
      return showError(`Remove: ${e.message}`);
    }
    // (another project opened meanwhile: its operations are not this one)
    if (t.gen !== gen) return;
    const { keep, params, found } = got;
    const op = opIn(sid, id);
    if (!op || op.type !== op0.type || JSON.stringify(op.picks) !== got.picks) return showError("Remove: the operation was changed while the engine answered; nothing was removed, try again");
    const before = JSON.stringify(t.doc, null, 2);
    if (params) {
      Object.assign(op, params);
      if (op.type === "pocket" && params.paths) delete op.rect;
    } else if (found) {
      const ids = [...new Set(found.picks.flatMap((p) => (p.lit ? [p.lit] : p.faces || []))), ...(op.geometry || []).flatMap((g) => (g.kind === "faces" ? g.ids.filter(isPainted) : []))];
      op.geometry = (op.geometry || []).filter((g) => g.kind !== "faces");
      if (ids.length) op.geometry.push({ kind: "faces", model, ids });
      if (!op.geometry.length) delete op.geometry;
    } else {
      // none left: back to the fields alone (a facing: the whole top again)
      if (op.type === "face") delete op.paths;
      delete op.regions;
    }
    if (keep.length) op.picks = keep;
    else noPicks(op);
    delete op.error;
    if (t.draft?.op.id === op.id || t.retype?.op.id === op.id) return renderEditor();
    window.__marcam.project?.keepUndo?.(i == null ? "Cleared the picks." : "Removed a pick.", before);
    await commit();
  }

  /** Form for the selected operation, built from the registry's parameter specs. */
  /** The operation being added, planned live in the background and drawn over the others
   *  (the app's preview); none: the preview cleared. */
  function previewDraft() {
    const pv = window.__marcam?.previewDraft;
    if (!pv) return;
    if (!t.draft || !t.doc) return pv(null);
    let op = t.draft.op;
    try {
      if (t.selected === t.draft.op.id && $("opForm")) op = readForm();
    } catch {}
    if (unpicked(op)) return pv(null);
    const doc = structuredClone(t.doc);
    const s = doc.setups.find((x) => x.id === t.setup);
    if (!s) return pv(null);
    s.operations.push(op);
    let out = s.outputs.find((o) => o.name === t.draft.out);
    if (!out) s.outputs.push((out = { name: programName(doc, [op], opTitle), title: t.draft.title || op.type, operations: [] }));
    out.operations.push(op.id);
    pv(doc, s.id, op.id);
  }

  const neckNoteHtml = () => `<div class="muted small" id="neckNote">Kept at a radius of 0.2 mm, not ${esc(t.neckNote.was)}: a parting leaves a neck to saw through.</div>`;
  function renderEditor() {
    if (held()) return void (t.renderLater = true);
    // (after the form is drawn)
    queueMicrotask(previewDraft);
    // placing tabs is for the contour selected
    if (t.tabMode && opById(t.selected)?.type !== "contour") t.tabMode = false;
    const ed = $("opEditor");
    // (drawn again by the tree: the form as it was there)
    const kept = t.keepEd;
    t.keepEd = null;
    const op = t.selected && opById(t.selected);
    queueMicrotask(() => (window.__marcam.partingHandles?.refresh(), window.__marcam.rangeHandles?.refresh(), window.__marcam.stockHandles?.refresh(), window.__marcam.probeHandles?.refresh()));
    if (!op) {
      if (t.picking) endPicking(false);
      ed.innerHTML = "";
      ed.__html = "";
      dropOverlay();
      return;
    }
    autoPick(op);
    const ty = typeOf(op.type);
    let typeOpts = t.types
      .filter((x) => fits(x, setup()) || x.kind === op.type)
      .map((x) => `<option value="${x.kind}" ${x.kind === op.type ? "selected" : ""}>${esc(x.title)}</option>`)
      .join("");
    if (op.type !== "rough3d" && kindOfSetup(setup()) === "rotary" && t.types.some((x) => x.kind === "rough3d")) typeOpts += `<option value="${INDEXED_ROUGH}">Indexed roughing (3+1)</option>`;
    let html = `<form class="opform" id="opForm"><div class="tree-outname">${esc(ty?.title || op.type)} <span class="muted">${esc(op.id)}</span></div>
      ${opProblem(op) ? `<div class="error small" id="opError">Not planned: ${esc(opProblem(op))}. ${op.error ? "Pick it again or change its type." : "Choose another tool."}</div>` : ""}
      <label>Type <select name="__type" aria-label="Operation type of ${esc(op.id)}">${typeOpts}</select></label>
      ${t.typeNote && t.typeNote.id === op.id ? `<div class="muted small" id="typeNote">${esc(t.typeNote.text)}</div>` : ""}
      ${t.retype && t.retype.op.id === op.id ? `<div class="muted small">${t.retype.from !== op.type ? `Type changed from ${esc(typeOf(t.retype.from)?.title || t.retype.from)}: ` : "Changed: "}not applied yet (see below)</div>` : ""}
      <label>Name <input name="__name" value="${esc(op.name || "")}"></label>`;
    // (the rarely changed settings folded away under More)
    let more = "";
    // (Mar: "typing in manual coordinates for paths should be an advanced option that's
    // hidden away") the geometry typed as numbers folded away under Advanced: the form shows
    // how the geometry is chosen, picked on the model or the part's defaults
    let adv = "";
    let svg = "";
    const field = (p) => {
      const v = op[p.name];
      // rotary parallel uses one stepover or the other, depending on the
      // pattern
      if (p.name === "stepover_deg" && ["around", "circular", "spiral"].includes(op.pattern)) return;
      // (along, line: both drawn, the one in use shown: see syncDriven)
      if (p.name === "stepover_mm" && ["along", "line"].includes(op.pattern) && op.stepover_deg != null && !onBall(op)) return;
      // (rotary parallel) the rings' spacing: only the circular style has rings
      if (p.name === "ring_spacing" && op.pattern !== "circular") return;
      // a vise has no rotary axis to index
      if (p.name === "index_a" && isBox(setup())) return;
      // a straight knurl: no helix (its angle and families unused)
      if (ty.kind === "helical_knurl" && op.pattern === "straight" && (p.name === "helix_angle" || p.name === "families")) return;
      // a finish slider that takes a ball
      if (p.slider && p.auto && !onBall(op)) return;
      // several picked features: shown in the Geometry list, set by picking
      if (p.kind === "regions" || p.kind === "picked") return;
      const label = `${fieldName(op, p)}${p.unit ? ` (${p.unit})` : ""}`;
      if (p.name === "tool") {
        // the project's tools, those the type cannot use greyed with the reason; a tool the
        // project no longer has stays listed, as missing
        const list = t.doc.tools || [];
        const opts = list.map((x) => {
          const why = toolMisfit(ty, x);
          return `<option value="${x.number}" ${x.number === v ? "selected" : ""} ${why ? `disabled title="${esc(why)}"` : ""}>${esc(toolLabel(x))}${why ? ` (${esc(why)})` : ""}</option>`;
        });
        if (v != null && !list.some((x) => x.number === v)) opts.unshift(`<option value="${v}" selected>T${v} (not in the project)</option>`);
        // a tool from the libraries (or a new one), added to the project
        opts.push(`<option value="__add">Add tool from library...</option>`);
        html += `<label>${label}<select name="tool">${opts.join("")}</select></label>`;
      } else if (p.slider) {
        // (its place set after it is drawn, see syncSliders: a drag is not cut short by the
        // form drawn anew under it)
        const at = (x) => `left:${((100 * (x - p.min)) / (p.max - p.min)).toFixed(2)}%`;
        const info = finishInfoOf(op);
        const ticks = info?.ticks ?? p.slider.ticks;
        const estimate = info ? !info.calibrated : p.slider.estimate;
        html += `<div class="slider-field" title="${esc(p.help)}"><div class="muted">${label}</div>
          <input type="range" name="${p.name}" data-slider min="${p.min}" max="${p.max}" step="${(p.max - p.min) / 100}" aria-label="${esc(label)}">
          <div class="slider-ticks ${estimate ? "estimate" : ""}" aria-hidden="true">${ticks.map((k) => `<span style="${at(k.at)}">${esc(k.label)}</span>`).join("")}</div>
          <div class="slider-ends small"><span>${esc(p.slider.ends[0])}</span><span>${esc(p.slider.ends[1])}</span></div>
          <div class="small muted" data-slider-info="${p.name}" aria-live="polite"></div></div>`;
      } else if (p.kind === "choice") {
        // (2 to 4 choices: shown as a segmented control, see segmented.js)
        html += `<label>${label}<select name="${p.name}" data-seg>${p.choices.map((c) => `<option value="${c}" ${c === v ? "selected" : ""}>${CHOICE_TEXT[p.name]?.[c] ?? c}</option>`).join("")}</select></label>`;
      } else if (p.kind === "boolean") {
        html += `<label>${label}<input type="checkbox" name="${p.name}" ${(v ?? p.default) ? "checked" : ""}></label>`;
      } else if (p.kind === "string") {
        html += `<label title="${esc(p.help)}">${label}<input name="${p.name}" value="${esc(v ?? "")}"></label>`;
      } else if (p.kind === "paths") {
        const n = Array.isArray(v) ? v.length : 0;
        const text = Array.isArray(v) ? v.map(pointsText).join(" | ") : "";
        // (the SVG loader stays in the form: a file, not typed numbers; the numbers under
        // Advanced)
        svg += `<div class="row small"><label class="filebtn">Load SVG into ${p.name.replace(/_/g, " ")}<input type="file" accept=".svg,image/svg+xml" data-svg="${p.name}" hidden></label>
          <label>height (mm) <input name="__svg_height" value="20" size="4"></label></div>`;
        html += `<label title="${esc(p.help)}">${label} <span class="muted">${n} path${n === 1 ? "" : "s"}; x y; x y | ...</span><textarea name="${p.name}" rows="2" spellcheck="false">${esc(text)}</textarea></label>`;
      } else if (p.kind === "gcode") {
        // (a custom toolpath) its program: pasted, or a file chosen; its lines read as the
        // planner reads them, what it cannot read or plan listed with the line
        const text = typeof v === "string" ? v : "";
        const n = text ? text.split("\n").length : 0;
        html += `<label title="${esc(p.help)}">${label} <span class="muted">${n} line${n === 1 ? "" : "s"}</span><textarea name="${p.name}" rows="8" spellcheck="false" placeholder="Paste G-code here, or choose a file" class="gcode-text">${esc(text)}</textarea></label>
          <div class="row small"><label class="filebtn">Choose a G-code file<input type="file" accept=".nc,.gcode,.ngc,.tap,.cnc,.txt" data-gcode="${p.name}" hidden></label></div>
          <div id="gcodeLines" class="gcode-lines small">${gcodeLinesHtml(op)}</div>`;
      } else if (p.kind === "moves" || p.kind === "paths3") {
        html += `<label title="${esc(p.help)}">${label} <span class="muted">JSON</span><textarea name="${p.name}" rows="3" spellcheck="false">${esc(Array.isArray(v) && v.length ? JSON.stringify(v) : "")}</textarea></label>`;
      } else if (p.kind === "points") {
        html += `<label title="${esc(p.help)}">${label} <span class="muted">x y; x y; ...</span><input name="${p.name}" value="${esc(Array.isArray(v) ? pointsText(v) : "")}" placeholder="required"></label>`;
      } else if (p.kind === "points3") {
        html += `<label title="${esc(p.help)}">${label} <span class="muted">x y diameter; ...</span><input name="${p.name}" value="${esc(Array.isArray(v) ? v.map((q) => q.join(" ")).join("; ") : "")}" placeholder="none"></label>`;
      } else if (p.driven_by && onBall(op)) {
        // (its value set after it is drawn, see syncDriven: a drag of the slider that sets it is
        // not cut short by the form drawn anew)
        html += `<label title="${esc(p.help)}">${label}<input name="${p.name}" data-driven="${p.driven_by}"></label>`;
      } else {
        // (a number left at its default, not written in the project: its default shown; so too
        // a pair, as a full turn's A range [0, 360], left out of the project)
        const text = v == null ? (typeof p.default === "number" ? p.default : Array.isArray(p.default) && p.default.length ? p.default.join(", ") : "") : Array.isArray(v) ? v.join(", ") : v;
        const ph = p.default != null ? esc(Array.isArray(p.default) ? p.default.join(", ") : p.default) : p.auto ? "Auto" : p.required ? "required" : "";
        if (scrubs(p, v, op.type)) {
          // (a scrub field, see scrub.js: dragged, typed, nudged)
          const data = `data-scrub="${p.kind === "integer" ? "int" : ""}" data-unit="${esc(p.unit || "")}"${p.min != null ? ` data-min="${p.min}"` : ""}${p.max != null ? ` data-max="${p.max}"` : ""}${p.typical != null ? ` data-typical="${p.typical}"` : ""}${typeof p.default === "number" ? ` data-default="${p.default}"` : ""}`;
          html += `<label title="${esc(fieldHelp(op, p))}">${label}${scrubWrap(`<input name="${p.name}" value="${esc(text)}" placeholder="${ph}" ${data}>`)}</label>`;
        } else {
          // (Mar: a position's number centred as the scrub fields' are; a list stays left)
          const one = (p.kind === "number" || p.kind === "integer") && !Array.isArray(v);
          html += `<label title="${esc(p.help)}">${label}<input name="${p.name}" value="${esc(text)}" placeholder="${ph}"${one ? ' class="num" inputmode="decimal"' : ""}></label>`;
        }
      }
    };
    for (const p of ty.params) {
      const at = html.length;
      field(p);
      if (p.name === "stop_radius" && t.neckNote?.id === op.id) html += neckNoteHtml();
      // (Mar: a parting's X in its form, not under Advanced)
      if (TYPED_GEOMETRY.has(p.name) && !((op.type === "parting" || op.type === "probe_feature") && p.name === "x")) {
        adv += html.slice(at);
        html = html.slice(0, at);
      } else if (p.advanced) {
        more += html.slice(at);
        html = html.slice(0, at);
      }
    }
    html += svg;
    if (more) html += `<details class="op-more op-group" id="opMore" ${t.moreOpen ? "open" : ""}><summary>More</summary><div class="op-fields">${more}</div></details>`;
    const faces = op.geometry?.find((g) => g.kind === "faces");
    const ax = op.geometry?.find((g) => g.kind === "axial_range");
    if (op.type === "raster3d") html += `<div class="muted small" id="rasterInfo"></div>`;
    // tabs placed by hand: a click on the outline adds one there, a click on one removes it
    if (op.type === "contour" && !(t.draft && t.draft.op.id === op.id)) {
      const n = op.tab_at?.length || 0;
      html += `<div class="row small"><button type="button" id="placeTabs" title="Click on the outline in the 3D view to add a tab there (on a tab: remove it)">${t.tabMode ? "Done placing tabs" : "Place tabs on the model"}</button>
        <span id="tabInfo" class="muted">${n ? `${n} tab${n > 1 ? "s" : ""} placed` : "no tabs placed"}${op.tabs ? `, ${op.tabs} evenly round` : ""}${t.tabMode ? " · click the outline" : ""}</span>
        ${n ? '<button type="button" id="clearTabs">Clear</button>' : ""}</div>`;
    }
    const mode = pickModeOf(ty);
    if (mode) {
      const pk = t.picking ? t.pick : null;
      // (Mar: "I don't want a done picking button ... as you pick the toolpaths should
      // update") picking is on while the operation is selected: a click on the part picks or
      // unpicks, each one applied (one undo step) and planned again
      html += `<div class="row small" id="pickRow" title="Click ${esc(mode.kinds.map((k) => k.replace(/_/g, " ")).join(", "))} on the part in the 3D view to pick or unpick">
        ${pk && pk.sel.size && !mode.single ? '<button type="button" id="pickSimilar" title="Add every feature like the ones picked">Select all similar</button>' : ""}
        <span id="pickInfo">${esc(pickInfoText(op, mode))}</span>
        ${mode.faces && faces ? '<button type="button" id="clearFaces">Clear</button>' : ""}</div>`;
      html += surf.html(op);
      // nothing picked: said in one line (what to pick, or what it uses meanwhile)
      if (!op.picks?.length && !faces && !pk?.sel.size) html += `<div class="small muted" id="pickNone">${esc(nothingPicked(op, ty, mode))}</div>`;
      // what it uses (when not picking): a row per pick, × to remove it, hover to see it
      if (!pk && op.picks?.length) {
        const missing = (label) => op.error && op.error.includes(label);
        html += `<div id="geometryList" class="geometry-list"><div class="group-head">Geometry <span class="state-chip">${op.picks.length} picked</span><span class="spacer"></span><button type="button" id="geomClear" title="Clear every pick">Clear all</button></div>${op.picks
          .map((sg, i) => `<div class="geom-row ${missing(sg.label) ? "missing" : ""}" data-geom="${i}" title="${missing(sg.label) ? "Not on the model now: pick it again" : "Hover to see it on the model"}">${esc(sg.label || sg.kind)}${missing(sg.label) ? " (missing)" : ""}<button type="button" data-ungeom="${i}" aria-label="Remove ${esc(sg.label || sg.kind)}">×</button></div>`)
          .join("")}</div>`;
      }
      if (pk) {
        html += `<div id="pickChips" class="pick-chips">${[...pk.sel]
          .map((id) => pk.list.find((x) => x.id === id))
          .filter(Boolean)
          .map((x) => `<span class="pick-chip" data-chip="${esc(x.id)}">${esc(x.label)}<button type="button" data-unpick="${esc(x.id)}" aria-label="Remove ${esc(x.label)}">×</button></span>`)
          .join("")}</div>`;
        // (Mar: "detect the edges / contours and add them to the pick list") the closed walls found
        // on the part, not yet picked, listed ready to pick: outer ones first, longest first
        if (mode.kinds.includes("wall")) {
          const found = pk.list
            .filter((x) => x.kind === "wall" && !pk.sel.has(x.id))
            .sort((x, y) => (y.data?.side === "outside") - (x.data?.side === "outside") || (y.data?.length || 0) - (x.data?.length || 0));
          if (found.length) html += `<div id="pickFound" class="pick-chips"><span class="muted">Found:</span>${found.map((x) => `<button type="button" class="pick-found" data-found="${esc(x.id)}" title="Pick this wall (hover to see it on the part)">+ ${esc(x.label)}</button>`).join("")}</div>`;
        }
        if (pk.notes.length) html += `<div id="pickNotes" class="pick-notes small">${pk.notes.map(esc).join("<br>")}</div>`;
        if (op.type === "drill" && pk.notes.some((n) => /Bore/.test(n))) html += '<div class="row small"><button type="button" id="boreInstead" title="Bore the picked holes (the tool interpolates them)">Bore instead</button></div>';
      }
    }
    // face and axial selections bound rotary operations (X/A) and the 3D raster
    if (mode?.legacy) adv += `<label>axial range (mm)<input name="__axial" value="${ax ? ax.x.join(", ") : ""}" placeholder="all"></label>`;
    if (adv) html += `<details class="op-advanced op-group" id="opAdvanced" ${t.advOpen ? "open" : ""}><summary>Advanced: coordinates typed by hand</summary><div class="op-fields">${adv}</div></details>`;
    const feedy = ty.params.some((p) => ["feed", "rough_feed", "finish_feed", "plunge_feed"].includes(p.name));
    html += `<div id="opErrors" class="error small hidden"></div>${feedy ? '<div id="opFeedsNotes" class="small muted" aria-live="polite">' + (t.feedsNote?.op === op.id ? esc(t.feedsNote.text) : "") + "</div>" : ""}<div class="row">${feedy ? '<button type="button" id="opCalcFeeds" title="Calculate the feeds for this tool, its stepover and depth in the setup\'s material at the setup\'s spindle speed (chip load, chip thinning), within the machine\'s cap">Calculate feeds</button>' : ""}</div></form>`;
    const cur = kept?.el || ed;
    const focus = kept?.focus || focusIn(ed);
    if (cur.__html === html) {
      // nothing it shows changed: the same form, as the person left it
      if (cur !== ed) ed.replaceWith(cur);
      refocus(cur, focus);
      syncSliders(op);
      showUses(op);
      return;
    }
    // (the same operation drawn anew: what was typed in it and not applied carries over)
    const before = cur.__html && cur.__op === `${op.id}:${op.type}` ? cur.querySelector("#opForm") : null;
    ed.innerHTML = html;
    ed.__html = html;
    ed.__op = `${op.id}:${op.type}`;
    syncDriven(op);
    carryEdits(before, ed.querySelector("#opForm"));
    refocus(ed, focus);
    syncSliders(op);
    showUses(op);
  }

  /** Whether an operation's tool is a ball (or a tapered ball): what its finish slider takes. */
  function onBall(op) {
    const x = (t.doc?.tools || []).find((y) => y.number === op.tool);
    return !!x && ["ball", "tapered_ball"].includes(toolInfo(x).kind);
  }

  /** Whether its slider sets one spacing all over (an adaptive finish spaces each place its own). */
  const oneSpacing = (op) => !/adaptive_finish$/.test(op?.type || "");

  /** What a finish slider gives in its setup's material (the tool's finish profile there, or the
   *  defaults): asked of the engine, the form drawn again when it comes; null until then. */
  const finishInfos = new Map();
  function finishInfoOf(op) {
    const own = oneSpacing(op);
    if (own && !(typeOf(op?.type)?.params.some((p) => p.slider) && onBall(op))) return null;
    const s = setup();
    const entry = t.doc?.tools?.find((x) => x.number === op.tool);
    if (!s || !entry) return null;
    const key = JSON.stringify([s.id, s.material, s.spindle_rpm, entry, op.feed, t.profileGen || 0, ...(own ? [op.type, op.min_slope, op.y_offset] : [])]);
    const got = finishInfos.get(key);
    if (got) return got.info;
    if (finishInfos.size > 40) finishInfos.clear();
    const was = { info: null };
    finishInfos.set(key, was);
    engine("finishInfo", t.doc, { setup: s.id, tool: op.tool, feed: op.feed, ...(own ? { op } : {}) })
      .then(({ result }) => {
        was.info = result;
        if (t.selected === op.id && !t.sliding) renderEditor();
      })
      // (asked again when next drawn)
      .catch(() => finishInfos.delete(key));
    return null;
  }
  /** A finish profile saved or removed. */
  state.tree.profilesChanged = () => {
    t.profileGen = (t.profileGen || 0) + 1;
    if (t.selected) renderEditor();
  };

  /** The sliders of the form at the operation's values (not one being moved), and what each
   *  gives: the finish grade, and the time planned. */
  function syncSliders(op) {
    for (const el of $("opForm")?.querySelectorAll("input[data-slider]") || []) {
      const p = typeOf(op.type)?.params.find((x) => x.name === el.name);
      if (!p) continue;
      const v = op[p.name] ?? p.default ?? byHand(op) ?? 0.5 * (p.min + p.max);
      // (moved by the person and not in the project yet: left there)
      if (el.dataset.moved && Math.abs(el.dataset.moved - v) < 1e-9) delete el.dataset.moved;
      if (!el.dataset.moved && t.sliding !== el.name) el.value = v;
      sliderInfo(op, p, el);
    }
    syncDriven(op);
  }

  /** The spacing of an operation whose finish slider is not set: about where on the slider it is
   *  (null: not known), and said. */
  const byAngle = (op) => op.stepover_deg != null && ["along", "line"].includes(op.pattern);
  function byHand(op) {
    const pts = finishInfoOf(op)?.points;
    const [of, v] = op.scallop > 0 ? ["cusp", op.scallop] : ["stepover", byAngle(op) ? null : op.stepover_mm ?? op.stepover ?? op.step_down];
    if (!pts || !(v > 0)) return null;
    const off = (q) => Math.abs(Math.log(q[of] / v));
    return pts.reduce((a, b) => (off(b) < off(a) ? b : a)).at;
  }
  const spacingWord = (op) => (["waterline", "rotary_wall"].includes(op.type) ? "step down" : "stepover");
  function handText(op) {
    if (op.scallop > 0) return `scallop ${op.scallop} mm set by hand`;
    if (byAngle(op)) return `stepover ${op.stepover_deg}° set by hand`;
    return `${spacingWord(op)} ${op.stepover_mm ?? op.stepover ?? op.step_down ?? "?"} mm set by hand`;
  }
  /** The finish slider's place, when it sets the operation's spacing (in the project, or moved
   *  and not in it yet); null: the spacing is set by hand. */
  function finishPlace(op, f = $("opForm")) {
    const el = f?.querySelector("input[data-slider]");
    const v = el?.dataset.moved ?? op.finish;
    return el && v != null ? Number(v) : null;
  }
  /** The fields a finish slider sets: empty with what it gives as their hint; else their own
   *  values. (A value typed and not applied yet is left.) */
  function syncDriven(op) {
    const f = $("opForm");
    if (!f) return;
    const at = finishPlace(op, f);
    const pt = at == null ? null : finishInfoOf(op)?.points[Math.round(100 * at)];
    for (const el of f.querySelectorAll("input[data-driven]")) {
      const p = typeOf(op.type).params.find((x) => x.name === el.name);
      if (el.value === el.defaultValue) el.value = el.defaultValue = at == null ? (op[el.name] ?? p.default ?? "") : "";
      const v = el.name === "scallop" ? pt?.cusp : pt?.stepover;
      el.placeholder = at != null ? (v ? `${+v.toPrecision(3)}, from Finish` : "from Finish") : p.required ? "required" : "";
      // (an angular stepover and one in mm: the one in use)
      if (el.name === "stepover_deg") el.closest("label").style.display = at == null ? "" : "none";
      if (el.name === "stepover_mm") el.closest("label").style.display = at == null && byAngle(op) ? "none" : "";
    }
    const info = $("rasterInfo");
    if (info && op.type === "raster3d") {
      const text = rasterInfo(op, pt);
      if (info.textContent !== text) info.textContent = text;
    }
  }
  function sliderInfo(op, p, el) {
    const info = $("opForm")?.querySelector(`[data-slider-info="${p.name}"]`);
    if (!info) return;
    const fi = finishInfoOf(op);
    const own = oneSpacing(op);
    const hand = own && finishPlace(op) == null;
    const here = fi?.points[Math.round((100 * (el.value - p.min)) / (p.max - p.min))];
    const cal = fi?.calibrated ? here : null;
    const grade = p.slider.ticks.filter((k) => k.at <= Number(el.value) + 1e-9).pop();
    // (with a finish profile: what it gives there)
    const said = hand ? handText(op) : cal
      ? `${cal.grade ? `grade ${cal.grade}` : "below grade 3"}${cal.hollow_grade !== cal.grade ? ` (hollows ${cal.hollow_grade || "below 3"})` : ""} · scallop ${+cal.scallop.toPrecision(2)} mm · ${spacingWord(op)} ${+cal.stepover.toPrecision(2)} mm${cal.feed_mm ? ` · feed ${Math.round(cal.feed_mm)} mm/min` : ""} · profile: ${fi.material}${fi.bar ? ", 4th axis" : ""}`
      : grade ? `${p.slider.estimate ? "estimated " : ""}grade ${grade.label}${own && here ? ` · scallop ${+here.scallop.toPrecision(2)} mm · ${spacingWord(op)} ${+here.stepover.toPrecision(2)} mm` : ""}` : "";
    const planned = setup().outputs.flatMap((o) => o.operations).filter((id) => opById(id)?.enabled !== false && !cleared(opById(id)));
    const sec = state.result?.programs?.flatMap((q) => q.time?.ops || []).find((o) => (o.id ?? planned[o.index]) === op.id)?.seconds;
    const text = `${said}${sec != null && !el.dataset.moved ? ` · planned time ${(window.__marcam?.fmtTime || ((x) => `${Math.round(x)} s`))(sec)}` : ""}`;
    if (info.textContent !== text) info.textContent = text;
  }

  function readForm() {
    const op = opById(t.selected);
    const ty = typeOf(op.type);
    const f = $("opForm");
    const out = { ...op };
    out.name = f.elements.__name.value.trim();
    if (!out.name) delete out.name;
    // (Mar typing an X range "-12 0": "-", "-1", "-12 " on the way, each planned or refused in
    // red as it came) the fields not a whole value yet: the form waits for them
    const halfTyped = [];
    const whole = { vec2: 2, rect: 4 };
    const place = finishPlace(op, f);
    const typed = [...f.querySelectorAll("input[data-driven]")].filter((e) => e.value !== "").map((e) => e.name);
    for (const p of ty.params) {
      const el = f.elements[p.name];
      // (no longer a ball: no finish slider)
      if (!el && p.slider && p.auto && (t.doc?.tools || []).some((x) => x.number === out.tool && toolInfo(x).kind) && !onBall(out)) delete out[p.name];
      // (set by the finish slider; or typed over it: the others it set as they were, or none)
      if (p.driven_by && place != null && !(el && el.value !== "")) {
        if (typed.length && !p.required) delete out[p.name];
        continue;
      }
      if (!el) continue;
      if (p.kind === "boolean") out[p.name] = el.checked;
      else if (p.name === "tool" || p.kind === "integer") out[p.name] = el.value === "" || el.value === "__add" ? (p.name === "tool" ? op.tool : undefined) : parseInt(el.value, 10);
      else if (p.kind === "choice") out[p.name] = el.value;
      else if (p.kind === "string" || p.kind === "gcode") out[p.name] = el.value;
      else if (p.kind === "moves" || p.kind === "paths3") {
        const v = el.value.trim();
        if (v) {
          try {
            out[p.name] = JSON.parse(v);
          } catch (e) {
            throw new Error(`${p.name}: not JSON (${e.message})`);
          }
        } else out[p.name] = [];
      } else if (p.kind === "paths") {
        out[p.name] = el.value
          .split("|")
          .map((path) => path.split(";").map((q) => q.split(/[,\s]+/).filter(Boolean).map(Number)).filter((q) => q.length === 2))
          .filter((path) => path.length >= 2);
      } else if (p.kind === "points") {
        const pts = el.value.split(";").map((q) => q.split(/[,\s]+/).filter(Boolean).map(Number)).filter((q) => q.length);
        out[p.name] = pts.length ? pts : undefined;
      } else if (p.kind === "points3") {
        out[p.name] = el.value.split(";").map((q) => q.split(/[,\s]+/).filter(Boolean).map(Number)).filter((q) => q.length === 3);
      } else if (["vec2", "rect", "numbers", "integers"].includes(p.kind)) {
        const nums = el.value.split(/[,\s]+/).filter(Boolean).map(Number);
        if (nums.some((v) => !Number.isFinite(v)) || (whole[p.kind] && nums.length && nums.length !== whole[p.kind])) halfTyped.push(p.name);
        out[p.name] = nums.length ? nums : undefined;
      } else {
        out[p.name] = el.value === "" ? undefined : Number(el.value);
        // (a slider not moved: its value as it was, not at the nearest of its steps)
        if (p.slider && (p.auto || typeof op[p.name] === "number") && !el.dataset.moved) out[p.name] = op[p.name];
        // (the spacing it sets typed by hand)
        if (p.slider && p.auto && place != null && typed.length) delete out[p.name];
        if (out[p.name] !== undefined && !Number.isFinite(out[p.name])) halfTyped.push(p.name);
      }
      if (out[p.name] === undefined) delete out[p.name];
      // (every pick removed, then coordinates typed by hand: planned by those)
      if (cleared(out) && TYPED_GEOMETRY.has(p.name) && JSON.stringify(out[p.name] ?? null) !== JSON.stringify(op[p.name] ?? null)) delete out.picks;
    }
    const axial = f.elements.__axial;
    if (axial) {
      out.geometry = (out.geometry || []).filter((g) => g.kind !== "axial_range");
      const v = axial.value.split(/[,\s]+/).filter(Boolean).map(Number);
      if (v.length === 2) out.geometry.push({ kind: "axial_range", x: v });
      if (!out.geometry.length) delete out.geometry;
    }
    if (halfTyped.length) {
      const need = (n) => (whole[ty.params.find((p) => p.name === n)?.kind] ? `${whole[ty.params.find((p) => p.name === n).kind]} numbers` : "a number");
      const e = new Error(halfTyped.map((n) => `${n === "width" ? fieldName(out, { name: n }) : n}: ${need(n)}`).join("; "));
      e.halfTyped = true;
      throw e;
    }
    // (a re-made setup put it in error for coordinates typed for the other kind of setup: typing one again clears it)
    if (out.error === BLOCK_ERROR && BLOCK_COORDS.some((k) => JSON.stringify(out[k]) !== JSON.stringify(op[k]))) delete out.error;
    return out;
  }

  /** A custom toolpath's program as the planner reads it: what it can't read or plan, each
   *  with its line, and the program's lines around them; read again when the text changes. */
  const gcodeChecks = new Map();
  function gcodeLinesHtml(op) {
    const text = op.gcode || "";
    if (!text.trim()) return '<span class="muted">No program yet: paste it above, or choose a file.</span>';
    const frame = isBox(setup()) ? "three" : "rotary";
    const key = `${frame}|${text}`;
    const got = gcodeChecks.get(op.id);
    if (!got || got.key !== key) {
      gcodeChecks.set(op.id, { key, res: null });
      engine("readGcode", text, frame).then(({ result }) => {
        const c = gcodeChecks.get(op.id);
        if (c && c.key === key) {
          c.res = result;
          const el = $("gcodeLines");
          if (el && t.selected === op.id) el.innerHTML = gcodeLinesHtml(opById(op.id) || op);
        }
      }).catch(() => {});
      return '<span class="muted">Reading the program...</span>';
    }
    if (!got.res) return '<span class="muted">Reading the program...</span>';
    const r = got.res;
    const lines = text.split("\n");
    const msgs = [...r.errors.map((m) => ["error", m]), ...r.warnings.map((m) => ["warn", m])];
    const head = `<div class="${r.errors.length ? "error" : "muted"}">${r.feeds} feed move${r.feeds === 1 ? "" : "s"} read${r.tools.length ? `, tools ${r.tools.map((x) => "T" + x).join(", ")}` : ""}; ${r.errors.length} error${r.errors.length === 1 ? "" : "s"}, ${r.warnings.length} warning${r.warnings.length === 1 ? "" : "s"}</div>`;
    // (an imported .nc: each tool it changes to, as the project's tool of that number, or not)
    const swaps =
      op.type === "import_nc" && r.changes?.length
        ? `<div class="small import-tools">${[...new Set(r.changes)]
            .map((n) => {
              const x = (t.doc.tools || []).find((y) => y.number === n);
              return x ? `<span class="muted">${esc(toolLabel(x))}</span>` : `<span class="warn">T${n} is not one of the project's tools</span>`;
            })
            .join(" · ")}</div>`
        : "";
    const rows = msgs
      .map(([kind, m]) => {
        const ln = +(/^line (\d+)/.exec(m)?.[1] || 0);
        const src = ln ? `<code>${ln}: ${esc((lines[ln - 1] || "").trim())}</code> ` : "";
        return `<div class="gcode-msg ${kind === "error" ? "error" : "warn"}">${src}${esc(m.replace(/^line \d+: /, ""))}</div>`;
      })
      .join("");
    return head + swaps + rows;
  }

  /** What a 3D parallel finish will do: its stepover, rows and levels (and a hint when no 3D
   *  roughing comes before it, so it also clears the stock). */
  function rasterInfo(op, by) {
    const s = setup();
    const span = Math.abs((op.y_range?.[1] ?? 0) - (op.y_range?.[0] ?? 0));
    const step = by ? +by.stepover.toPrecision(3) : op.stepover > 0 ? op.stepover : 0;
    const rows = step ? Math.ceil(span / step) + 1 : 0;
    const top = s.stock?.shape === "box" ? s.stock.max[2] : isBox(s) ? 0 : stockRadius(s.stock);
    const depth = top - ((op.floor ?? 0) + (op.leave ?? 0));
    const levels = op.step_down > 0 ? Math.max(1, Math.ceil(depth / op.step_down - 1e-9)) : 1;
    const roughed = s.operations.some((o) => o.type === "rough3d" && o.enabled !== false);
    let text = `stepover ${step} mm${by || op.scallop > 0 ? ` (a ${by ? +by.cusp.toPrecision(2) : op.scallop} mm cusp)` : ""} · ${rows} rows · up to ${levels} level${levels === 1 ? "" : "s"}`;
    if (!roughed && levels > 1) text += " — no 3D roughing before it, so it clears the stock too: add a 3D roughing to finish in one pass";
    return text;
  }

  /** What a faces selection has, in words. */
  function facesLabel(ids) {
    const n = ids.filter((id) => !isPainted(id)).length;
    return [n ? `${n} face${n > 1 ? "s" : ""}` : "", n < ids.length ? "a painted surface" : ""].filter(Boolean).join(", ");
  }

  // ------------------------------------------------------------ picking
  const wcs = setupWcs({ t, state, engine, $, esc, setup, commit, getThree, partModel, endPicking, showError });
  t.wcs = wcs;
  const options = setupOptions({ t, $, esc, setup, commit, readJob, showError });
  const surf = setupSurfacePick({
    t, state, engine, $, setup, opById,
    modelOf: () => t.doc?.models.find((m) => m.id === partModel(setup())),
    get colors() {
      return COLORS;
    },
    regionsDone: () => {
      paintPicked();
      renderEditor();
    },
    after: async (what) => {
      if (!t.draft) await commit({ label: `Painted for ${t.selected} (${what}).` });
      renderEditor();
      if (t.draft) await applyForm({ quiet: true, keepPicking: true });
    },
  });
  // One picking mode for every operation: the features it takes light up, a click toggles one
  // (pocket, contour and face take one), "select all similar" adds the ones alike. Finishing
  // operations record the picked faces (a faces selection); the others take the fields the
  // engine fills from the picks (drill points and depth, a pocket's outline, ...).
  const FACE_TYPES = ["raster3d", "rough3d", "waterline", "adaptive_finish", "rotary_adaptive_finish", "rotary_parallel", "rotary_flowline"];
  const SINGLE = ["helical_knurl", "flank_chamfer", "rotary_thread", "engrave", "vcarve"];
  /** The parameters that are geometry typed as numbers (paths, points, corners, ranges, the
   *  body's ends, an edge, a cut's place, tabs' places): under Advanced, not in the form. */
  const TYPED_GEOMETRY = new Set(["paths", "points", "holes", "rect", "path", "x_range", "y_range", "a_range", "body_back", "body_front", "edge", "x", "tab_at"]);

  /** (the part imported into a stock it didn't fit) the red "bigger than the stock" said
   *  then: gone once the stock is changed (Fit to part, a size typed); the next plan says
   *  what is wrong if anything still is. (With nothing planned before a pick it stayed up,
   *  over the form's buttons.) */
  function staleFitWarning() {
    const el = $("error");
    if (el && /is bigger than the stock/.test(el.textContent)) showError("");
  }

  /** Why an operation asked for is not in the list (Mar: "there needs to be a warning message
   *  as to why ... not just a no response failure"): waiting behind a running plan, nothing
   *  picked, a field refused; or why the last one asked for never came. "" when there is none. */
  function addWhy() {
    if (t.adding) return document.body.dataset.state === "busy" ? `${t.adding}: not added yet, waiting for the toolpaths being planned.` : "";
    const d = t.draft;
    if (!d) return t.addNote || "";
    const ty = typeOf(d.op.type);
    const name = ty?.title || d.op.type;
    if (unpicked(d.op)) {
      if (d.op.type === "custom" || d.op.type === "import_nc") return `${name} is not in the list yet: it has no G-code. Load or type its program below.`;
      const mode = pickModeOf(ty);
      return `${name} is not in the list yet. ${mode ? nothingPicked(d.op, ty, mode) : "Nothing picked."} (Or type its coordinates under Advanced.)`;
    }
    return d.refused ? `${name} is not in the list yet: ${d.refused}` : "";
  }
  function showAddWhy() {
    const el = $("addWhy");
    if (!el) return;
    const text = addWhy();
    if (el.textContent !== text) el.textContent = text;
    el.classList.toggle("hidden", !text);
  }
  /** A new operation left before it was complete (another thing selected): said, not just gone. */
  function noteDropped() {
    const was = t.lastDraft;
    t.lastDraft = t.draft ? { draft: t.draft, gen: t.gen, title: typeOf(t.draft.op.type)?.title || t.draft.op.type, picked: !unpicked(t.draft.op) } : null;
    if (!was || t.draft || was.gen !== t.gen || was.draft.done) return;
    t.addNote = `${was.title} was not added: ${was.draft.refused || (was.picked ? "it was left before its fields were complete" : was.draft.op.type === "custom" || was.draft.op.type === "import_nc" ? "it had no G-code" : "nothing was picked for it")}.`.replace(/\.\.$/, ".");
  }

  /** (Mar's picking rule) a new operation of those types with nothing picked and no
   *  coordinates typed under Advanced: its form and the one-line prompt only, not planned (a
   *  contour round the whole bar showed a red holder collision before its pick). */
  function unpicked(op) {
    // (a new custom toolpath: nothing to plan until its program is given)
    if (op?.type === "custom" || op?.type === "import_nc") return !!(t.draft && t.draft.op.id === op.id) && !op.gcode?.trim() && !op.moves?.length;
    if (!op || !NEEDS_PICK.has(op.type) || !(t.draft && t.draft.op.id === op.id) || op.picks?.length) return false;
    return ![...(t.edited || [])].some((k) => TYPED_GEOMETRY.has(k));
  }

  function pickModeOf(ty) {
    if (!ty) return null;
    // before picking existed per type: rotary operations (and the raster) were bounded by faces
    const legacy = ty.kind === "raster3d" || (!ty.machine_needs.includes("xyz") && ty.geometry.some((g) => g === "mesh" || g === "profile" || g === "axial_range"));
    const own = ty.picks || [];
    const kinds = own.length ? own : legacy ? ["cylindrical_band", "revolved_band", "surface"] : [];
    if (!kinds.length) return null;
    return { kinds, faces: FACE_TYPES.includes(ty.kind) || !own.length, single: SINGLE.includes(ty.kind), legacy };
  }

  /** An operation with nothing picked, in one line: what to pick on the part, and what it
   *  uses meanwhile (the coordinates typed under Advanced, the part's own defaults). */
  function nothingPicked(op, ty, mode) {
    const names = { flat_face: "a flat face", side_face: "a side face", pocket: "a pocket", hole: "a hole", boss: "a round boss", outline: "an outline", edge_loop: "an edge loop", wall: "a wall", edge_chain: "an edge", surface: "a surface", cylindrical_band: "a turned diameter", revolved_band: "a turned profile", circular_edge: "a round edge" };
    const list = [...new Set(mode.kinds.map((k) => names[k] || k.replace(/_/g, " ")))];
    const what = list.length > 1 ? `${list.slice(0, -1).join(", ")} or ${list[list.length - 1]}` : list[0];
    const typed = ty.params.some((p) => TYPED_GEOMETRY.has(p.name) && (Array.isArray(op[p.name]) ? op[p.name].length : op[p.name] != null));
    // (Mar's knob4: rotary roughing planned under "Nothing picked. Pick ...") an operation
    // that needs no pick works on the whole part meanwhile: said so, the pick only limits it
    if (!NEEDS_PICK.has(op.type)) return `Nothing picked: it works on the whole part${typed ? " (as far as the coordinates under Advanced say)" : ""}. Pick ${what} to limit it.`;
    const meanwhile = unpicked(op) || cleared(op) ? "" : typed ? " (meanwhile: the coordinates under Advanced)" : mode.faces || mode.legacy ? " (meanwhile: the whole part)" : "";
    return `Nothing picked. Pick ${what} on the part${meanwhile}.`;
  }

  function pickInfoText(op, mode) {
    const pk = t.picking ? t.pick : null;
    if (pk?.hover) return pk.list.find((x) => x.id === pk.hover)?.label || "";
    if (pk) return pk.sel.size ? `${pk.sel.size} picked` : `click ${mode.kinds.map((k) => k.replace(/_/g, " ")).join(" / ")}`;
    if (mode.faces) {
      const f = op.geometry?.find((g) => g.kind === "faces");
      return f ? facesLabel(f.ids) : "whole model";
    }
    return "";
  }

  /** Which of `list` the operation already uses (its faces, or its fields). */
  /** The face ids that bound an operation by a feature: what of its faces is its own, when not all. */
  const boundsOf = (x) => (x?.data.lit ? [x.data.lit] : x?.faces || []);
  /** The same signature, but for its numbers' last digits: the project read and written by the
   *  engine can change those (a face's area: picked, and not in the list). */
  function sameSig(a, b, top = true) {
    if (typeof a === "number" && typeof b === "number") return a === b || Math.abs(a - b) <= 1e-9 * Math.max(1, Math.abs(a), Math.abs(b));
    if (!a || !b || typeof a !== "object" || typeof b !== "object") return a === b;
    // (a SolidCraft part's pick keeps its faces' names beside its numbers: not part of what it is)
    const keys = (o) => Object.keys(o).filter((x) => !(top && x === "names"));
    const k = keys(a);
    return k.length === keys(b).length && k.every((x) => x in b && sameSig(a[x], b[x], false));
  }
  function initialSel(op, list, mode) {
    // its picks, as it keeps them (each feature's signature)
    if (op.picks?.length) {
      const hit = list.filter((x) => x.signature && op.picks.some((sg) => sameSig(sg, x.signature))).map((x) => x.id);
      if (hit.length) return hit;
    }
    // (Mar: the × on the last one brought it back, and the flat face of the same outline with it)
    // every pick removed: none, whatever its coordinates are
    if (op.picks && !op.picks.length) return [];
    if (mode.faces) {
      const f = op.geometry?.find((g) => g.kind === "faces");
      if (!f) return [];
      return list.filter((x) => boundsOf(x).every((id) => f.ids.includes(id))).map((x) => x.id);
    }
    const near = (a, b) => Math.abs(a - b) < 0.01;
    if (op.type === "drill") return list.filter((h) => (op.points || []).some((q) => near(q[0], h.data.center[0]) && near(q[1], h.data.center[1]))).map((h) => h.id);
    const same = (a, b) => Array.isArray(a) && Array.isArray(b) && a.length === b.length && a.every((q, k) => near(q[0], b[k][0]) && near(q[1], b[k][1]));
    if (op.type === "pocket") return list.filter((x) => same(x.data.outline, op.paths?.[0])).map((x) => x.id);
    if (op.type === "contour") return list.filter((x) => same(x.data.path, op.path)).map((x) => x.id);
    return [];
  }

  function partModel(s) {
    return s.part.find((id) => t.doc.models.find((m) => m.id === id)?.kind === "mesh") || s.part[0];
  }

  async function startPicking(quiet = false) {
    const v = await getThree();
    if (!v || v.failed) return quiet ? null : showError("Picking needs the 3D view");
    const s = setup();
    const op = opById(t.selected);
    const mode = pickModeOf(typeOf(op.type));
    if (!mode) return;
    const model = partModel(s);
    const gen = t.gen, sel = t.selected;
    let regions, picks;
    try {
      // (asked of a copy of the project, and again if the part was moved, turned or scaled while the
      // engine answered: the features are kept with where they are, as their signatures)
      [{ result: regions }, { result: picks }] = await whilePartHolds(s.id, (doc) =>
        Promise.all([
          engine("faceRegions", doc, JSON.stringify({ model, setup: s.id }), state.mesh),
          engine("pickables", doc, { setup: s.id, model, index_a: op.index_a ?? 0 }, state.mesh),
        ]),
      );
    } catch (e) {
      t.pickFailed = sel;
      return quiet ? null : showError(`Picking: ${e.message}`);
    }
    // the project was replaced meanwhile (New, Open, an example), or another operation or
    // setup selected (a plan landing meanwhile only reads the same project again)
    if (gen !== t.gen || t.selected !== sel || t.setup !== s.id) return;
    const bytes = (b64) => (typeof b64 === "string" ? Uint8Array.from(atob(b64), (c) => c.charCodeAt(0)) : b64);
    t.regions = { model, list: regions.regions, tri: new Float32Array(bytes(regions.triangles).buffer), of: new Uint16Array(bytes(regions.region_of).buffer) };
    const list = picks.pickables.filter((x) => mode.kinds.includes(x.kind));
    // a face may belong to several features: the one the operation prefers comes first
    const byFace = new Map();
    // (a rim rounded over, the top and the pocket one face: what of its faces is the pocket's)
    for (const x of list) if (x.data.lit) x.on = decodePainted(x.data.lit, t.regions.of.length);
    for (const x of list) for (const f of x.faces) (byFace.get(f) || byFace.set(f, []).get(f)).push(x);
    // (one that is only part of a face first, where it is: a pocket whose rim is rounded over, not the
    // whole of it and the top)
    for (const l of byFace.values()) l.sort((p, q) => !!q.on - !!p.on || mode.kinds.indexOf(p.kind) - mode.kinds.indexOf(q.kind));
    if (t.picking) return;
    t.pick = { mode, list, byFace, sel: new Set(initialSel(op, list, mode)), hover: null, notes: [], opId: op.id, indexA: op.index_a ?? 0 };
    const { THREE } = v;
    const g = new THREE.BufferGeometry();
    g.setAttribute("position", new THREE.BufferAttribute(t.regions.tri, 3));
    g.setAttribute("color", new THREE.BufferAttribute(new Float32Array(t.regions.tri.length).fill(0.7), 3));
    g.computeVertexNormals();
    t.pickMesh = new THREE.Mesh(g, new THREE.MeshStandardMaterial({ vertexColors: true, side: THREE.DoubleSide }));
    makeOverlay(THREE, t.pickMesh);
    v.scene.add(t.pickMesh);
    v.groups.part.visible = false;
    // nothing generated yet, so the view was never framed: frame the part
    if (!v.fitted) {
      g.computeBoundingBox();
      const b = g.boundingBox;
      const c = b.getCenter(new THREE.Vector3());
      const span = Math.max(b.max.x - b.min.x, b.max.y - b.min.y, b.max.z - b.min.z);
      v.toPerspective?.();
      v.camera.position.set(c.x - span * 0.3, c.y - span * 1.2, c.z + span * 0.9);
      v.controls.target.copy(c);
      v.controls.update();
      v.fitted = "picking";
    }
    v.renderer.render(v.scene, v.camera);
    t.picking = true;
    dropOverlay();
    paintPicked();
    renderEditor();
  }

  /** The faces to pick on, as they are over the simulated stock. (Mar: "the remaining stock is
   *  rendering translucent now": the whole part drawn faintly through it) The stock opaque: what is
   *  picked, or under the pointer, coloured where the stock does not hide it (moved a little to the
   *  view: a finished face is the stock's own); the rest not drawn (but the patches' shades, on what
   *  is seen of them), all of it picked by a click all the same. */
  function makeOverlay(THREE, mesh) {
    const solid = mesh.material;
    const over = new THREE.MeshStandardMaterial({ vertexColors: true, side: THREE.DoubleSide, transparent: true, depthWrite: false });
    const base = { value: 0 };
    over.onBeforeCompile = (sh) => {
      sh.uniforms.pickBase = base;
      sh.vertexShader = sh.vertexShader.replace("#include <project_vertex>", "#include <project_vertex>\n\tgl_Position = projectionMatrix * vec4(mvPosition.xyz * (1.0 - 0.3 / max(0.6, length(mvPosition.xyz))), 1.0);");
      sh.fragmentShader = "uniform float pickBase;\n" + sh.fragmentShader.replace("#include <color_fragment>", "#include <color_fragment>\n\tdiffuseColor.a = mix(pickBase, 0.8, smoothstep(0.5, 0.65, abs(vColor.b - vColor.r)));\n\tif (diffuseColor.a < 0.01) discard;");
    };
    mesh.userData.pick = { solid, over, base, isOver: false };
  }

  /** How the faces to pick on are drawn: over the playback's stock (`over`), turned as the work is
   *  (`angle`), or not (`hide`: while it plays). Called every frame. */
  function showPicks({ over = false, hide = false, angle = 0 } = {}) {
    const mesh = t.pickMesh, u = mesh?.userData.pick;
    if (!u) return;
    mesh.visible = !hide;
    mesh.rotation.x = angle;
    u.base.value = t.surf?.tool === "patches" ? 0.45 : 0;
    if (u.isOver === over) return;
    u.isOver = over;
    mesh.material = over ? u.over : u.solid;
    mesh.renderOrder = over ? 999 : 0;
  }
  t.showPicks = showPicks;

  function dropPickMesh() {
    if (!t.pickMesh) return;
    state.three?.scene?.remove(t.pickMesh);
    t.pickMesh.geometry.dispose();
    const u = t.pickMesh.userData.pick;
    for (const m of [u?.solid, u?.over, t.pickMesh.material]) m?.dispose();
    t.pickMesh = null;
  }

  /** Picking follows the selection: on while an operation that takes picks is selected (its
   *  own picks shown), off for anything else. */
  function autoPick(op) {
    const mode = pickModeOf(typeOf(op.type));
    // (an index typed before anything is picked: what can be picked is what is up there)
    const turned = t.pick && !op.picks?.length && !t.pick.sel.size && t.pick.indexA !== (op.index_a ?? 0);
    const same = t.pick && t.pick.opId === op.id && mode && t.pick.mode.kinds.join() === mode.kinds.join() && !turned;
    if (t.picking && !same) endPicking(false);
    if (!mode || t.picking || t.pickStarting === op.id || t.pickFailed === op.id || t.tabMode) return;
    t.pickStarting = op.id;
    queueMicrotask(async () => {
      try {
        if (t.selected === op.id && !t.picking) await startPicking(true);
      } finally {
        if (t.pickStarting === op.id) t.pickStarting = null;
      }
    });
  }

  /** Nothing selected (Escape, a click on empty space): picking ends with it. */
  function deselect() {
    if (!t.selected && !t.picking) return;
    if (t.picking) endPicking(false);
    t.selected = null;
    t.draft = null;
    t.retype = null;
    render();
  }

  function stopPicking() {
    endPicking(true);
    renderEditor();
  }

  /** Leave picking: the highlight goes; `write`: an applied operation's picks are saved. */
  function endPicking(write) {
    // the selection is applied now: one edit
    if (t.pickedChanged && write) writeJob(t.doc);
    t.pickedChanged = false;
    const v = state.three;
    dropPickMesh();
    if (v && !v.failed) window.__marcam.legacyLayers?.();
    t.picking = false;
    t.pick = null;
    hoverChip(null);
  }

  // colours: picked, under the pointer, can be picked, cannot
  const COLORS = { sel: [0.15, 0.39, 0.92], hover: [0.96, 0.62, 0.04], ok: [0.55, 0.8, 0.76], off: [0.72, 0.74, 0.78] };
  function paintPicked() {
    if (!t.pickMesh || !t.pick) return;
    const { byFace, sel, hover } = t.pick;
    const col = t.pickMesh.geometry.attributes.color.array;
    const colorOfRegion = t.regions.list.map((r) => {
      const ps = byFace.get(r.id);
      if (!ps) return COLORS.off;
      if (ps.some((x) => sel.has(x.id))) return COLORS.sel;
      if (ps.some((x) => x.id === hover)) return COLORS.hover;
      return COLORS.ok;
    });
    // (a face only some of which is a feature's: by triangle)
    const parts = t.regions.list.map((r) => byFace.get(r.id)?.some((x) => x.on));
    for (let k = 0; k < t.regions.of.length; k++) {
      const q = t.regions.of[k];
      let c = colorOfRegion[q];
      if (parts[q]) {
        const ps = byFace.get(t.regions.list[q].id).filter((x) => !x.on || x.on[k]);
        c = !ps.length ? COLORS.off : ps.some((x) => sel.has(x.id)) ? COLORS.sel : ps.some((x) => x.id === hover) ? COLORS.hover : COLORS.ok;
      }
      for (let v = 0; v < 3; v++) col.set(c, 9 * k + 3 * v);
    }
    t.pickMesh.geometry.attributes.color.needsUpdate = true;
    if (surf.allowed(opById(t.selected))) surf.paint();
    // (the hovered one just removed: out)
    if (lit) hoverChip(lit.x.id, lit.found && !t.pick?.sel.has(lit.x.id));
  }

  /** The face region under a canvas point (CSS pixels relative to the canvas), or null. */
  function regionAt(px, py) {
    const v = state.three;
    if (!t.picking || !t.pickMesh) return null;
    const el = v.renderer.domElement;
    const ndc = new v.THREE.Vector2((px / el.clientWidth) * 2 - 1, -(py / el.clientHeight) * 2 + 1);
    const ray = new v.THREE.Raycaster();
    ray.setFromCamera(ndc, v.camera);
    const hit = ray.intersectObject(t.pickMesh)[0];
    // (in the part's own frame: the mesh turned with the work while the playback is open)
    return hit ? { ...t.regions.list[t.regions.of[hit.faceIndex]], point: t.pickMesh.worldToLocal(hit.point), tri: hit.faceIndex } : null;
  }

  /** What an operation keeps of its picks: each feature's signature (kind, position, size); on a
   *  SolidCraft part, with its faces' names too (`names`: what finds it again when the part is
   *  built at new values, see replace.rs). */
  const sigsOf = (list, ids) => {
    const s = setup(), built = s && window.__marcam.project?.scOf?.(meshModelOf(t.doc, s)?.file)?.built;
    return ids.map((id) => list.find((x) => x.id === id)).filter((x) => x?.signature).map((x) => {
      const names = built && scMod.namesOf(built, boundsOf(x));
      return names ? { ...x.signature, names } : x.signature;
    });
  };
  /** Every pick removed: the types that need one are said to have none ([`cleared`]), not planned till
   *  picked again; or what was picked was worked out again from their coordinates
   *  ([`initialSel`]). */
  function noPicks(op) {
    if (NEEDS_PICK.has(op.type)) op.picks = [];
    else delete op.picks;
  }
  function keepPicks(op, list, ids) {
    const sigs = sigsOf(list, ids);
    if (sigs.length) op.picks = sigs;
    else noPicks(op);
    // picked again: whatever was missing is not any more
    delete op.error;
  }

  /** The picks become the operation's faces, or the fields the engine fills from them. */
  async function applySel() {
    let op = opById(t.selected);
    const pk = t.pick;
    const { mode } = pk;
    keepPicks(op, pk.list, [...pk.sel]);
    if (mode.faces) {
      const ids = [...new Set([...pk.sel].flatMap((id) => boundsOf(pk.list.find((x) => x.id === id))))];
      ids.push(...((op.geometry || []).find((g) => g.kind === "faces" && g.model === t.regions.model)?.ids || []).filter(isPainted));
      op.geometry = (op.geometry || []).filter((g) => !(g.kind === "faces" && g.model === t.regions.model));
      if (ids.length) op.geometry.push({ kind: "faces", model: t.regions.model, ids });
      if (!op.geometry.length) delete op.geometry;
      // (Mar's finish test on a new plate: a dome picked, its operation still boxed in the old
      // plate's X and Y ranges, cut next to nothing) picked faces: they say where it cuts, its box
      // opened to the whole block (and its floor to the block's bottom)
      const st = setup()?.stock;
      if (ids.length && st?.shape === "box" && Array.isArray(op.x_range) && Array.isArray(op.y_range)) {
        op.x_range = [st.min[0], st.max[0]];
        op.y_range = [st.min[1], st.max[1]];
        if (typeof op.floor === "number" && op.floor > st.min[2]) op.floor = st.min[2];
      }
      pk.notes = [];
      // a side face (indexed): the index that turns it up
      const side = [...pk.sel].map((id) => pk.list.find((x) => x.id === id)).find((x) => x?.kind === "side_face");
      if (side) op.index_a = side.data.index_a;
    } else if (pk.sel.size) {
      try {
        // (the engine's answer took a while, a plan ahead of it held it, and the plan's end brought the
        // project back from the engine, a new `t.doc`: the picks and what they fill in are written to
        // the operation as the project has it after the answer, asked again if the part was moved,
        // turned or scaled meanwhile, as the picked numbers are of the part where it was then)
        // (the picks as they were when asked: what is filled in and the picks kept are of the same ones)
        const sid = t.setup, id = op.id, model = t.regions.model, opAsked = structuredClone(op), asked = [...pk.sel], gen = t.gen;
        const result = await whilePartHolds(sid, async (doc) => (await engine("applyPicks", doc, { type: op.type, ids: asked, setup: sid, model, tool: op.tool, index_a: op.index_a ?? 0, op: opAsked }, state.mesh)).result);
        // (another project opened meanwhile: its operations are not this one)
        if (t.gen !== gen) return;
        const now = opIn(sid, id);
        if (!now) throw new Error("the operation was removed while the engine answered");
        if (now !== op) (keepPicks(now, pk.list, asked), (op = now));
        Object.assign(op, result.params);
        // (the picked feature's numbers, not what was typed in those fields before: kept as
        // an edit not yet applied, a field cleared stayed blank under the pick and the form
        // said it was missing)
        const f = $("opForm");
        if (f) for (const k of Object.keys(result.params)) for (const e of f.querySelectorAll(`[name="${CSS.escape(k)}"]`)) if ("defaultValue" in e) e.value = e.defaultValue;
        // a rectangle no longer applies once the outline is picked
        if (op.type === "pocket" && result.params.paths) delete op.rect;
        pk.notes = result.notes;
      } catch (e) {
        pk.notes = [e.message];
      }
    } else {
      // the last one unpicked: back to the fields alone (a facing: the whole top again)
      if (op.type === "face") delete op.paths;
      delete op.regions;
      pk.notes = [];
    }
    paintPicked();
    // each pick an edit of its own (one undo step), planned again as it is made
    if (!t.draft) {
      const what = pk.sel.size ? `${pk.sel.size} picked` : "nothing picked";
      await commit({ label: `Picked for ${op.id} (${what}).` });
    }
    if (t.draft && mode.faces) await refreshDefaults();
    else renderEditor();
    // (a new one picked for the first time joins the project here: picking goes on, more
    // features may be picked)
    if (t.draft) await applyForm({ quiet: true, keepPicking: true });
  }

  /** The features on a face hit, there. */
  const featuresAt = (region) => (t.pick.byFace.get(region.id) || []).filter((x) => !x.on || x.on[region.tri]);

  /** What a click on `region` (a face hit, with its point) picks: the operation's preferred kind on
   *  that face; of several (a face bordered by two round edges), the one nearest the click along X;
   *  of pockets picked by their rim on one face (their rims rounded over, one in another), the
   *  smallest whose outline the point is in. */
  function pickOf(region) {
    const pk = t.pick;
    const cands = featuresAt(region);
    const best = cands.filter((c) => c.kind === cands[0]?.kind);
    // (edges round a face, Trace's: the one nearest the click)
    if (best.length > 1 && best.every((c) => Array.isArray(c.data.path3))) {
      const q = region.point;
      const far = (c) => {
        const l = c.data.closed ? [...c.data.path3, c.data.path3[0]] : c.data.path3;
        let d = Infinity;
        for (let k = 0; k + 1 < l.length; k++) {
          const [a, b] = [l[k], l[k + 1]];
          const e = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
          const ee = e[0] * e[0] + e[1] * e[1] + e[2] * e[2] || 1e-12;
          const s = Math.max(0, Math.min(1, ((q.x - a[0]) * e[0] + (q.y - a[1]) * e[1] + (q.z - a[2]) * e[2]) / ee));
          d = Math.min(d, Math.hypot(q.x - a[0] - s * e[0], q.y - a[1] - s * e[1], q.z - a[2] - s * e[2]));
        }
        return d;
      };
      return best.reduce((a, c) => (far(c) < far(a) ? c : a));
    }
    if (best.length > 1 && best.every((c) => typeof c.data.x === "number")) return best.reduce((a, c) => (Math.abs(c.data.x - region.point.x) < Math.abs(a.data.x - region.point.x) ? c : a));
    const rims = best.filter((c) => c.data.floor_kind);
    if (rims.length > 1) {
      // (the outlines are of the part turned to the operation's index)
      const a = (pk.indexA * Math.PI) / 180;
      const x = region.point.x, y = region.point.y * Math.cos(a) - region.point.z * Math.sin(a);
      const inside = (l) => l.reduce((odd, [x1, y1], k) => { const [x2, y2] = l[(k + 1) % l.length]; return y1 <= y !== y2 <= y && x < x1 + ((y - y1) / (y2 - y1)) * (x2 - x1) ? !odd : odd; }, false);
      const size = (l) => Math.abs(l.reduce((s, [x1, y1], k) => s + x1 * l[(k + 1) % l.length][1] - l[(k + 1) % l.length][0] * y1, 0));
      const hit = rims.filter((c) => inside(c.data.outline)).sort((p, q) => size(p.data.outline) - size(q.data.outline))[0];
      if (hit) return hit;
    }
    return best[0];
  }

  /** On a pocket operation, a click on a pocket's floor: its floor face, and the pocket picked
   *  there (by its rim) if one is. The pocket picked: a second click picks the floor instead. (By
   *  the face's candidates, not by which one ranks first: that is not the same once one is picked.) */
  function floorOf(region) {
    if (opById(t.selected)?.type !== "pocket") return null;
    const cands = featuresAt(region);
    const floor = cands.find((c) => c.kind === "flat_face" || c.kind === "step");
    if (!floor) return null;
    return { floor, pocket: cands.find((c) => c.kind === "pocket" && t.pick.sel.has(c.id)) || null };
  }

  /** Toggle the feature under a canvas point; returns the face region hit (with the feature
   *  picked as `.pickable`), or null. */
  async function pickAt(px, py) {
    const region = regionAt(px, py);
    if (!region) return null;
    const pk = t.pick;
    let x = pickOf(region);
    if (!x) {
      pk.notes = [`not a ${pk.mode.kinds.map((k) => k.replace(/_/g, " ")).join(" or ")}`];
      renderEditor();
      return { ...region, pickable: null };
    }
    // (Mar: "pocket can't pick only the bottom face") a pocket picked by its rim, its floor
    // clicked again: its floor face alone in its place; that floor clicked again: unpicked
    const f = floorOf(region);
    if (f && pk.sel.has(f.floor.id)) {
      pk.sel.delete(f.floor.id);
      x = f.floor;
    } else if (f?.pocket) {
      pk.sel.delete(f.pocket.id);
      pk.sel.add(f.floor.id);
      x = f.floor;
    } else if (pk.mode.single) pk.sel = pk.sel.has(x.id) ? new Set() : new Set([x.id]);
    else if (pk.sel.has(x.id)) pk.sel.delete(x.id);
    else pk.sel.add(x.id);
    await applySel();
    // parting on a band: where the click is along X, snapped to the band's end within 1 mm
    const op = opById(t.selected);
    if (op?.type === "parting" && pk.sel.has(x.id) && /band$/.test(x.kind) && region.point && Array.isArray(x.data.x)) {
      const [lo, hi] = x.data.x;
      const px = region.point.x;
      const snap = [lo, hi].find((e) => Math.abs(e - px) < 1.0);
      op.x = Math.round((snap ?? px) * 1000) / 1000;
      pk.notes = [snap !== undefined ? `at the band's ${snap === lo ? "back" : "front"}, X${op.x.toFixed(3)}` : `at X${op.x.toFixed(3)}, where you clicked`];
      renderEditor();
    }
    return { ...region, pickable: x };
  }

  /** The drilling being picked becomes a bore of the same holes (same id, same file). */
  async function boreInstead() {
    const pk = t.pick;
    const op0 = opById(t.selected);
    const ids = [...pk.sel];
    const d = Math.max(...ids.map((id) => pk.list.find((x) => x.id === id)?.data.diameter || 0));
    const s0 = setup();
    const sid = s0.id;
    const model = t.regions.model;
    const gen = t.gen;
    try {
      // (the engine's answers took a while: the project may have been brought back from it meanwhile,
      // so the operation is read again from it, after the last answer, and replaced there)
      const { def, filled } = await whilePartHolds(sid, async (doc) => {
        const { result: def } = await engine("opDefaults", doc, { type: "bore", setup: sid, tool: boreTool(d), machine: machineArg?.() ?? null }, state.mesh);
        const { result: filled } = await engine("applyPicks", doc, { type: "bore", ids, setup: sid, model, tool: def.tool, index_a: op0.index_a ?? 0 }, state.mesh);
        return { def, filled };
      });
      // (another project opened meanwhile: its operations are not this one)
      if (t.gen !== gen) return;
      const op = opIn(sid, op0.id);
      if (!op || op.type !== op0.type) throw new Error("the operation was changed while the engine answered; nothing was done, try again");
      const bore = { id: op.id, ...(op.name ? { name: op.name } : {}), ...(op.color ? { color: op.color } : {}), ...def, ...filled.params, index_a: op.index_a ?? 0 };
      keepPicks(bore, pk.list, ids);
      if (t.draft) {
        t.draft.op = bore;
        t.draft.title = typeOf("bore")?.title || "bore";
      } else {
        const ops = t.doc.setups.find((x) => x.id === sid).operations;
        ops[ops.findIndex((o) => o.id === op.id)] = bore;
        t.pickedChanged = true;
      }
      stopPicking();
      if (!t.draft) await commit();
      else renderEditor();
      if (filled.notes.length) showError(filled.notes.join("; "));
    } catch (e) {
      showError(`Bore instead: ${e.message}`);
    }
  }

  /** Add every feature alike the picked ones. */
  async function pickSimilar() {
    const pk = t.pick;
    const keys = new Set([...pk.sel].map((id) => pk.list.find((x) => x.id === id)?.similar));
    for (const x of pk.list) if (keys.has(x.similar)) pk.sel.add(x.id);
    await applySel();
  }

  /** The feature under the pointer lights up, its label shows. */
  let hoverFrame = 0;
  function hoverAt(px, py) {
    if (!t.picking || !t.pick || hoverFrame) return;
    hoverFrame = requestAnimationFrame(() => {
      hoverFrame = 0;
      if (!t.pick) return;
      const r = regionAt(px, py);
      const first = r && featuresAt(r)[0];
      const x = first?.data.floor_kind ? pickOf(r) : first;
      // (a picked pocket's floor, or its floor face picked: the floor face, what a click there takes)
      const f = r && floorOf(r);
      const id = (f && (f.pocket || t.pick.sel.has(f.floor.id)) ? f.floor : x)?.id ?? null;
      if (id === t.pick.hover) return;
      t.pick.hover = id;
      paintPicked();
      const info = $("pickInfo");
      if (info) info.textContent = pickInfoText(opById(t.selected), t.pick.mode);
    });
  }

  // ------------------------------------------------------------ detected features
  // A vise or indexed setup's holes (grouped by "similar") and pockets, each with a button that
  // adds the operation for it
  // (each setup's kept, and the other setups' looked for ahead: looked for at the click on a setup,
  // its line came in after the setup was drawn, and moved the setups below it down under the pointer)
  const detected = new Map();
  /** Each setup's line as last shown: shown again, greyed, while a changed part's features are
   *  looked for. (Left empty meanwhile, all below it went up a row and came back 0.5 to 1.5 s
   *  later: a click on an OpenSCAD part's variable just after a render landed on the one above.) */
  const detectedLine = new Map();
  /** What was asked for last (its key): an answer for a part changed since is not shown. */
  let detectWant = null;
  const detects = (s) => !!state.mesh && ["vise", "indexed"].includes(kindOfSetup(s));
  /** What setup `s`'s features depend on. One that continues from a setup before: also the setups
   *  before, whose stock places its part; one with no part of its own is picked on the piece they left,
   *  so on all they do. */
  const detectKey = (s) => {
    const before = t.doc.setups.slice(0, t.doc.setups.indexOf(s));
    const from = !s.part?.length ? before : s.stock?.shape === "from_previous" ? before.map((x) => [x.id, x.part, x.kind, x.stock, x.holding]) : null;
    return JSON.stringify([s.id, s.part, s.kind, s.stock, s.features, t.doc.models, state.mesh.length, state.meshesGen, from]);
  };
  /** Setup `s`'s features, asked of the engine by `ask` and kept, none where it cannot say (asked
   *  again when the setup is next clicked); an answer for what has changed since is dropped. */
  async function findFeatures(s, key, ask) {
    const gen = t.gen;
    let list = [], failed = false;
    try {
      list = (await ask("pickables", t.doc, { setup: s.id, model: partModel(s) }, state.mesh)).result.pickables;
    } catch {
      failed = true;
    }
    const now = gen === t.gen && state.mesh && t.doc?.setups.find((x) => x.id === s.id);
    if (!now || detectKey(now) !== key) return;
    // (asked twice, ahead and as it was clicked: an answer is not lost to the other's failure)
    if (failed && detected.get(s.id)?.key === key) return;
    detected.set(s.id, { key, list, failed });
  }
  /** The next setup to look for ahead: not one with no part of its own, whose carried piece the engine
   *  would plan and simulate the setups before for. */
  const nextAhead = () => t.doc?.setups.find((x) => x.id !== t.setup && x.part?.length && detects(x) && detected.get(x.id)?.key !== detectKey(x));
  /** The other setups' features, one setup at a time, on the worker the page's edits use beside a
   *  plan: known when one of them is clicked. */
  let detectingAhead = false;
  async function detectAhead() {
    if (detectingAhead) return;
    detectingAhead = true;
    try {
      for (;;) {
        const s = nextAhead();
        if (!s) return;
        await findFeatures(s, detectKey(s), (cmd, ...args) => engineOn("edit", cmd, ...args));
      }
    } finally {
      detectingAhead = false;
    }
  }
  async function detectFeatures() {
    const s = setup();
    if (!$("detected") || !s || !detects(s)) return void detectAhead();
    const key = detectKey(s);
    detectWant = key;
    if (detected.get(s.id)?.key !== key) {
      if (detectedLine.get(s.id)) {
        $("detected").innerHTML = detectedLine.get(s.id);
        // (not to be pressed: the old part's features)
        for (const b of $("detected").querySelectorAll("button")) b.disabled = true;
      }
      await findFeatures(s, key, engine);
      if (detectWant !== key || detected.get(s.id)?.key !== key) return;
    }
    detectAhead();
    const list = detected.get(s.id)?.list || [];
    const groups = new Map();
    for (const x of list) if (x.kind === "hole") (groups.get(x.similar) || groups.set(x.similar, []).get(x.similar)).push(x);
    let html = "";
    for (const hs of groups.values()) {
      const h = hs[0].data;
      // a flat tool of the holes' size drills them; else they are bored
      const how = drillTool(h.diameter) != null ? "drill" : "bore";
      html += `<button type="button" class="detected-btn" data-start="${how}" data-ids="${esc(hs.map((x) => x.id).join(","))}">${how === "drill" ? "Drill" : "Bore"} ${hs.length} × ${h.diameter.toFixed(2)} mm ${h.through ? "through" : "blind"}</button>`;
    }
    // (those that go through: picked on the part; a honeycomb has hundreds)
    for (const x of list.filter((x) => x.kind === "pocket" && !x.data.through)) html += `<button type="button" class="detected-btn" data-start="pocket" data-ids="${esc(x.id)}">${esc(x.label)}</button>`;
    if (setup() !== s || !$("detected")) return;
    detectedLine.set(s.id, html && `<span class="muted">Detected:</span> ${html}`);
    $("detected").innerHTML = detectedLine.get(s.id);
  }

  /** The project's drill (else flat tool) of a hole's size, or null. */
  function drillTool(d) {
    const of = (kind) => (t.doc.tools || []).map(toolInfo).find((x) => x.kind === kind && Math.abs((x.diameter ?? -1) - d) <= 0.05)?.number;
    return of("drill") ?? of("flat") ?? null;
  }

  /** The project's largest flat tool that fits a hole with room to bore it, or undefined. */
  function boreTool(d) {
    const fits = (t.doc.tools || []).map(toolInfo).filter((x) => x.kind === "flat" && x.diameter && x.diameter <= d - 0.2);
    return fits.sort((a, b) => b.diameter - a.diameter)[0]?.number;
  }

  /** A new operation id for setup `s`: unused in the whole project (ids are project-wide). */
  function newOpId(s) {
    const used = new Set(t.doc.setups.flatMap((x) => x.operations.map((o) => o.id)));
    // (one being checked, not in the project yet: another added then took its id, and one of
    // the two was lost)
    if (t.applyingId) used.add(t.applyingId);
    for (let k = s.operations.length + 1; ; k++) if (!used.has(`op${k}`)) return `op${k}`;
  }

  /** A new operation of `type` for the features `ids`: engine defaults, then the picks. */
  async function startFromDetected(type, ids) {
    let s = setup();
    const gen = t.gen;
    try {
      // drilling: the flat tool of the holes' size; boring: the largest that fits inside
      let tool;
      const found = detected.get(s.id)?.list || [];
      const d = found.find((x) => x.id === ids[0])?.data.diameter;
      if (type === "drill") tool = drillTool(d) ?? undefined;
      if (type === "bore") tool = boreTool(d);
      const sid = s.id, model = partModel(s);
      // (asked of copies of the project, again if the part was moved, turned or scaled while the engine answered)
      const { op, filled } = await whilePartHolds(sid, async (doc) => {
        const { result: op } = await engine("opDefaults", doc, { type, setup: sid, tool, machine: machineArg?.() ?? null }, state.mesh);
        const { result: filled } = await engine("applyPicks", doc, { type, ids, setup: sid, model, tool: op.tool }, state.mesh);
        return { op, filled };
      });
      // (a plan landing meanwhile reads the project again: t.doc is a new copy, and what went in
      // the old one was lost) the project and its setup as they are now; replaced (New, Open, an
      // example): nothing to add to
      s = t.doc?.setups.find((x) => x.id === s.id);
      if (gen !== t.gen || !s) return;
      const id = newOpId(s);
      const full = { id, ...op, ...filled.params };
      if (type === "pocket") delete full.rect;
      keepPicks(full, found, ids);
      s.operations.push(full);
      let out = s.outputs[0];
      if (!out) s.outputs.push((out = { name: programName(t.doc, [full], opTitle), title: typeOf(type)?.title || type, operations: [] }));
      out.operations.push(id);
      t.selected = id;
      await commit({ label: `Added ${id}.` });
      if (filled.notes.length) showError(filled.notes.join("; "));
    } catch (e) {
      showError(`Cannot add ${type}: ${e.message}`);
    }
  }

  // ------------------------------------------------------------ events
  // (the surface tools' sliders are not the operation's fields)
  for (const kind of ["input", "change"]) {
    $("tree").addEventListener(kind, (ev) => {
      if (!ev.target.dataset?.surfSet) return;
      ev.stopImmediatePropagation();
      if (kind === "input") surf.onInput(ev.target);
    }, true);
  }
  // (X, Y and Z -90° clicked quickly on a slow machine, full-14: the first turn drew the part pane
  // again between the second's press and its release, and that click never came; the turn was
  // lost) a part button pressed, drawn again before it was let go, and let go on its new self:
  // clicked, as the person did
  let pressed = null;
  $("tree").addEventListener("pointerdown", (ev) => {
    const b = ev.button === 0 ? ev.target.closest?.(".part-presets [data-preset]") : null;
    pressed = b ? { b, html: b.outerHTML, clicked: false } : null;
  }, true);
  $("tree").addEventListener("click", (ev) => {
    if (pressed && ev.target.closest?.(".part-presets [data-preset]")) pressed.clicked = true;
  }, true);
  window.addEventListener("pointerup", (ev) => {
    const p = pressed;
    if (!p || ev.button !== 0) return;
    setTimeout(() => {
      if (pressed === p) pressed = null;
      if (p.clicked || p.b.isConnected) return;
      const now = document.elementFromPoint(ev.clientX, ev.clientY)?.closest?.(".part-presets [data-preset]");
      if (now && $("tree").contains(now) && now.outerHTML === p.html && !now.disabled) now.click();
    }, 0);
  }, true);
  $("tree").addEventListener("click", async (ev) => {
    // empty space of the tree (no row, no form): the operation deselected, picking ended
    if (t.selected && ev.target.matches?.("#tree, .tree-list, .tree-setupbody, .tree-setup")) return deselect();
    // (a line's grey text is part of its label: a click there is a click on the line; the
    // Stock and Part lines did nothing clicked on their sizes or file name, as a person does)
    // (Mar: "the setup line is hard to click on ... different than the other lines in the
    // tree where you can click anywhere on the row") a click anywhere on a row (a setup, the
    // Tool library, Stock, Part, Fixture, a tool, an operation), not on one of its controls,
    // is a click on its label
    const control = ev.target.closest?.("button, input, select, textarea, a");
    const rowEl = !control && ev.target.closest?.(".tree-setuphead, .tree-stock, .tree-tool, .tree-op");
    const label = !control && (ev.target.closest?.(".tree-label[data-act]") || rowEl?.querySelector(".tree-label[data-act]"));
    const el = label || ev.target;
    if (el.id === "treeAdd") {
      const picked = $("treeAddType").value;
      // (indexed roughing: 3D roughing, adaptive, at six angles between the blades)
      const indexed = picked === INDEXED_ROUGH;
      const kind = indexed ? "rough3d" : picked;
      const ty = indexed ? { ...typeOf(kind), title: "Indexed roughing (3+1)" } : typeOf(kind);
      const s = setup();
      const id = newOpId(s);
      // a draft with every field filled by the engine's defaults (from the setup's tools,
      // spindle, machine limits and part faces); it joins the project on Apply
      // (into the setup's last output file, or a new one when it has none: Mar dropped the
      // chooser; an operation dragged in the tree goes to another file)
      const out = s.outputs[s.outputs.length - 1]?.name ?? "__new";
      // a draft already open is replaced; picking for it ends without writing anything
      if (t.picking) endPicking(false);
      t.retype = null;
      t.typeNote = null;
      t.selected = id;
      t.edited = new Set();
      const gen = t.gen;
      t.draft = null;
      t.lastDraft = null;
      t.addNote = null;
      // (the engine may be planning: said while it waits, see addWhy)
      const adding = (t.adding = ty.title);
      t.addingId = id;
      const addingTick = setInterval(showAddWhy, 300);
      const ended = () => {
        clearInterval(addingTick);
        if (t.adding === adding) t.adding = null;
      };
      showAddWhy();
      try {
        const { result } = await engine("opDefaults", structuredClone(t.doc), { type: kind, setup: s.id, machine: machineArg?.() ?? null }, state.mesh);
        // the project was replaced meanwhile (New, Open, an example), another operation or
        // setup selected, or the id taken (an undo brought one back). (A plan landing
        // meanwhile reads the same project again: t.doc is a new copy, not another project.)
        ended();
        if (gen !== t.gen) return showAddWhy();
        if (t.selected !== id || t.setup !== s.id || setup()?.operations.some((o) => o.id === id)) {
          t.addNote = `${ty.title} was not added: something else was selected before it was ready. Press Add operation again.`;
          return showAddWhy();
        }
        // (Mar: "new ops should start paused") planned once its badge's pause mark is clicked:
        // its picks and settings made first, nothing planned meanwhile
        if (window.__marcam.newOpsPaused !== false) window.__marcam.pauseOp?.(s.id, id, true);
        t.draft = { op: { id, ...result, ...(indexed ? { name: "Indexed roughing (3+1)", pattern: "adaptive", index_count: 6, indexes: [] } : {}) }, out, title: ty.title };
        render();
        await applyForm({ quiet: true });
      } catch (e) {
        ended();
        t.draft = null;
        t.selected = null;
        render();
        // (the walkthrough: a knurl in a setup with no V-bit said so, below the fold) the
        // library opened on the tools that suit it; one picked, the operation is added
        if (/needs an? [\w ]+ tool; the job has none/.test(e.message) && window.__marcam.tools?.pick && !ev.__retried) {
          const n = await window.__marcam.tools.pick(ty.tool_shapes, ty.kind);
          await refresh();
          if (n) {
            $("treeAddType").value = picked;
            ev.__retried = true;
            return $("treeAdd").dispatchEvent(Object.assign(new MouseEvent("click", { bubbles: true }), { __retried: true }));
          }
        }
        showError(`Cannot add ${ty.title}: ${e.message}`);
      }
      return;
    }
    if (el.dataset?.preset && el.closest?.(".part-presets")) {
      await placePreset(el.dataset.preset, el.textContent.trim(), el.dataset);
      return;
    }
    // (Mar #30) what the handles in the 3D view do: move, turn or scale (one at a time)
    if (el.dataset?.shmode) {
      if (state.stockHandleMode === el.dataset.shmode) return;
      state.stockHandleMode = el.dataset.shmode;
      render();
      window.__marcam.stockHandles?.refresh?.();
      return;
    }
    if (el.dataset?.hmode && el.closest?.(".handle-modes")) {
      if (state.handleMode === el.dataset.hmode) return;
      state.handleMode = el.dataset.hmode;
      render();
      window.__marcam.handles?.refresh?.();
      return;
    }
    if (el.id === "ptSReset") {
      await scalePartTo([1, 1, 1], false);
      return;
    }
    if (el.id === "ptInch") {
      await window.__marcam.project.scalePart(t.setup, 25.4);
      return;
    }
    if (el.id === "wcsPick") return wcs.picking ? wcs.endPick() : wcs.startPick();
    if (el.id === "ptReplace") {
      $("replaceModelFile").click();
      return;
    }
    // (a SolidCraft part's values back to the file's own)
    if (el.id === "scReset") {
      const box = el.closest("#scFields");
      if (box) window.__marcam.project.setSc(box.dataset.file, { reset: true });
      return;
    }
    // (Mar: a stock from a file) its file chosen
    if (el.id === "stFileImport") {
      $("stockFile").click();
      return;
    }
    if (el.dataset?.act === "library") {
      if (t.picking) endPicking(false);
      t.focus = "library";
      t.selected = null;
      t.draft = null;
      t.retype = null;
      return render();
    }
    if (el.dataset?.act === "stock" || el.dataset?.act === "part" || el.dataset?.act === "fixture" || el.dataset?.act === "tabs") {
      if (t.picking) endPicking(false);
      t.focus = el.dataset.act;
      t.selected = null;
      t.draft = null;
      t.retype = null;
      render();
      window.__marcam.handles?.refresh?.();
      return;
    }
    // the setup's type, from the row at the top of its details: its own type button chosen
    // a carried piece on the 4th axis turned by a quick button
    const cq = el.closest?.("#carryQuick button");
    if (cq) {
      const s = setup();
      const label = s && carryQuick(s, cq.dataset.carryAxis || cq.dataset.carry);
      if (label) await commit({ label });
      return;
    }
    const kindCard = el.closest?.("[data-setkind]");
    if (kindCard) {
      const radio = document.querySelector(`#setupDialog.embedded input[name="sdKind"][value="${kindCard.dataset.setkind}"]`);
      if (!radio) return;
      if (radio.disabled) return showError(radio.closest(".sd-kind")?.title || "This setup can't be that type: a vise holds a part's mesh, a block or the stock a setup before left.");
      if (!radio.checked) radio.click();
      return;
    }
    // (Mar: fixture presets) the sizes kept as a named preset of this fixture type; the one shown deleted
    if (el.id === "fxSaveAs" || el.id === "fxDelete") {
      const s = setup();
      const which = s && fixtureOf(s);
      if (!which || which === "none") return;
      if (el.id === "fxSaveAs") {
        const name = window.prompt(`Save these ${FIXTURES[which]} sizes as the preset:`, matchingPreset(which, s.holding) || "")?.trim();
        if (!name) return;
        if (presetsOf(which).names.includes(name) && !window.confirm(`Replace the preset "${name}"?`)) return;
        savePreset(which, name, s.holding);
      } else {
        const cur = matchingPreset(which, s.holding);
        if (!cur || !window.confirm(`Delete the ${FIXTURES[which]} preset "${cur}"? (This setup keeps its sizes.)`)) return;
        deletePreset(which, cur);
      }
      return render();
    }
    if (el.id === "stFit") {
      const s = setup();
      const m = meshModelOf(t.doc, s);
      const bytes = m && window.__marcam.meshFor?.(m.file);
      if (!bytes) return;
      // (the part as read: an STL's triangles, or a relief from an image as the engine makes it;
      // the plaque's image read as an STL threw, and nothing was fitted)
      const tris = await window.__marcam.project.modelTris(t.doc, m);
      // (the setup or its part changed while the relief was made: not fitted to the old one)
      const s1 = t.doc.setups.find((x) => x.id === s.id);
      const m1 = s1 && meshModelOf(t.doc, s1);
      if (!m1 || m1.file !== m.file || JSON.stringify(m1.image) !== JSON.stringify(m.image) || window.__marcam.meshFor?.(m1.file) !== bytes) return;
      const label = fitStock(t.doc, s1, tris, t.stMargin ?? (s1.kind === "vise" || s1.holding?.kind === "vise" ? 2 : 0.5), { z: true });
      if (label) {
        staleFitWarning();
        await commit({ label });
      }
      return;
    }
    if (el.dataset?.act === "tooldel") {
      const s = setup();
      const n = +el.closest(".tree-tool").dataset.tool;
      if (!s) return;
      const unapplied = [t.draft?.op, t.retype?.op].find((o) => o && (o.tool === n || o.rest_tool === n));
      const r = unapplied ? { error: `T${n} is the tool of the operation being edited: apply or cancel it first.` } : removeTool(t.doc, s, n);
      if (r.error) {
        // (said in the list itself: the status line is rewritten by the plan under way)
        t.toolNote = r.error;
        t.toolNoteSetup = s.id;
        window.__marcam.setStatus?.(r.error, "error");
        return render();
      }
      t.toolNote = null;
      if (t.focus === "tool" && t.tool === n) t.focus = "setup";
      else if (r.map.has(t.tool)) t.tool = r.map.get(t.tool);
      followDrafts(r.map);
      return commit({ label: `Removed T${n} from ${s.name || s.id}.` });
    }
    if (el.dataset?.act === "tool") {
      if (t.picking) endPicking(false);
      t.focus = "tool";
      t.tool = +el.closest(".tree-tool").dataset.tool;
      t.selected = null;
      t.draft = null;
      t.retype = null;
      return render();
    }
    if (el.id === "treeAddTool") {
      // a library tool for this setup: into the project (the next number), listed here
      const n = await window.__marcam.tools?.pick();
      if (!n) return;
      await refresh();
      const s = setup();
      if (!s) return;
      s.tools = [...new Set([...(s.tools || []), n])].sort((a, b) => a - b);
      t.focus = "tool";
      t.tool = n;
      t.selected = null;
      return commit({ label: `Added T${n} to ${s.name || s.id}.` });
    }
    if (el.id === "treeAddExport") return newExport();
    // (Mar, 2027-01-01) every NC export, of the setups chosen or of one setup
    if (el.id === "exportAll") return exportAll.runChosen();
    if (el.dataset?.act === "exportsetup") return exportAll.run(el.closest(".tree-setup").dataset.setup);
    const expRow = el.closest?.(".tree-exp");
    if (expRow && el.dataset?.act === "writeexp") return doWriteExport(expRow.dataset.export, false);
    if (expRow && el.dataset?.act === "export") {
      if (t.picking) endPicking(false);
      t.focus = "export";
      t.export = expRow.dataset.export;
      t.selected = null;
      t.draft = null;
      t.retype = null;
      t.multi = null;
      render();
      // (Alt+Up / Down move it: the keys go to the tree, as with an operation clicked)
      if (!tree.contains(document.activeElement)) tree.focus({ preventScroll: true });
      return;
    }
    if (el.id === "expWrite" || el.id === "expWriteAs") return doWriteExport(t.export, el.id === "expWriteAs");
    if (el.id === "treeAddPack") return newPack();
    if (el.id === "packDelete") return dropPack();
    if (el.id === "packExport") return exportAll.run(t.setup, window.__marcam.packShown(t.setup, t.doc));
    if (el.id === "packRename") {
      t.packNaming = window.__marcam.packShown(t.setup, t.doc);
      render();
      $("packName")?.select();
      return;
    }
    if (el.id === "expDelete") {
      const s = expSetup();
      const name = t.export;
      if (!s?.exports) return;
      s.exports = s.exports.filter((e) => e.name !== name);
      t.focus = "setup";
      moveChosen(expKey(s, name), null);
      await commit({ label: `Deleted the NC export ${name}.`, display: true });
      return postExportsNow();
    }
    const head = el.closest?.(".tree-setup");
    if (el.dataset?.act === "delsetup" && head) return deleteSetup(head.dataset.setup);
    if (el.dataset?.act === "fold" && head) {
      const id = head.dataset.setup;
      const x = t.doc.setups.find((y) => y.id === id);
      if (x) t.fold.set(id, !isOpen(x));
      return render();
    }
    if (el.dataset?.act === "setup" && head) {
      // a setup's name: it is worked on, its details shown
      t.focus = "setup";
      if (t.picking) endPicking(false);
      switchSetup(head.dataset.setup);
      t.selected = null;
      t.draft = null;
      t.retype = null;
      t.typeNote = null;
      return render();
    }
    if (el.dataset?.act === "select" && head && head.dataset.setup !== t.setup) {
      // an operation of another setup: that setup, the operation selected in it
      const id = el.closest(".tree-op")?.dataset.op;
      switchSetup(head.dataset.setup);
      t.selected = id || null;
      return render();
    }
    if (el.id === "treeAddSetup") {
      const kind = $("treeAddKind")?.value || "vise";
      const independent = $("treeAddFrom")?.value === "own";
      // (until the new setup is there, the operation list is the old setup's: an operation
      // picked meanwhile went to the old one, or was lost when the list changed under it)
      t.addingSetup = true;
      for (const id of ADD_CONTROLS) if ($(id)) $(id).disabled = true;
      try {
        await window.__marcam.whenReady(() => window.__marcam.project.addSetup({ kind, independent }));
      } finally {
        t.addingSetup = false;
        for (const id of ADD_CONTROLS) if ($(id)) $(id).disabled = false;
      }
      return;
    }
    if (el.id === "treeStockStl") {
      // (Mar) the stock this setup starts with, as a file
      try {
        const s = setup();
        el.disabled = true;
        const { result } = await engine("carriedMesh", window.__marcam.packed(t.doc), { setup: s.id, stl: true }, state.mesh);
        const a = document.createElement("a");
        a.href = URL.createObjectURL(new Blob([result.stl], { type: "model/stl" }));
        a.download = `${s.id}_incoming_stock.stl`;
        document.body.appendChild(a);
        a.click();
        a.remove();
        setTimeout(() => URL.revokeObjectURL(a.href), 60000);
      } catch (e) {
        showError(`The incoming stock: ${e.message}`);
      } finally {
        el.disabled = false;
      }
      return;
    }
    if (el.id === "opCalcFeeds") {
      await calcOpFeeds();
      return;
    }
    if (el.id === "cancelDraft") {
      if (t.picking) endPicking(false);
      // a new operation goes; an applied one keeps its type and stays selected
      if (t.draft && t.draft.op.id === t.selected) {
        // (taken back by the person: nothing to say)
        t.draft = null;
        t.lastDraft = null;
        t.selected = null;
      }
      t.retype = null;
      t.typeNote = null;
      render();
      return;
    }
    if (el.id === "treeWizard") {
      try {
        const s = setup();
        const doc = structuredClone(t.doc);
        const used = new Set(doc.setups.flatMap((x) => x.outputs.map((o) => o.name)));
        const params = { setup: s.id, pattern: document.getElementById("treeWizardPattern")?.value || "diamond" };
        if (used.has("knob_1_profile") || used.has("knob_2_knurl")) Object.assign(params, { turn_output: `${s.id}_turn`, knurl_output: `${s.id}_knurl` });
        const { result } = await engine("wizardKnurl", doc, params, state.mesh);
        t.doc = result.project;
        await commit({ label: "Added the knurling." });
      } catch (e) {
        showError(e.message);
      }
      return;
    }
    if (el.id === "geomClear") return removeUse(null);
    if (el.dataset?.ungeom != null) return removeUse(Number(el.dataset.ungeom));

    if (el.id === "tbClear") {
      const s = setup();
      if (s?.tabs?.at) {
        const tb = { ...s.tabs };
        delete tb.at;
        if (Object.keys(tb).length) s.tabs = tb;
        else delete s.tabs;
        await commit({ label: "Removed the placed tabs." });
      }
      return;
    }
    if (el.id === "placeTabs") {
      t.tabMode = !t.tabMode;
      return renderEditor();
    }
    if (el.id === "clearTabs") {
      const op = setup()?.operations.find((o) => o.id === t.selected);
      if (op) delete op.tab_at;
      return commit();
    }
    if (surf.onClick(el)) return;
    if (el.id === "pickSimilar") return pickSimilar();
    if (el.id === "boreInstead") return boreInstead();
    if (el.dataset?.found && t.pick) {
      t.pick.sel.add(el.dataset.found);
      return applySel();
    }
    if (el.dataset?.unpick && t.pick) {
      t.pick.sel.delete(el.dataset.unpick);
      return applySel();
    }
    if (el.dataset?.start) return startFromDetected(el.dataset.start, el.dataset.ids.split(","));
    if (el.id === "clearFaces") {
      const op = opById(t.selected);
      op.geometry = (op.geometry || []).filter((g) => g.kind !== "faces");
      if (!op.geometry.length) delete op.geometry;
      // (Mar: Clear did not clear) the picks' signatures too: kept, they were found again when the
      // operation was next shown, and its faces came back
      noPicks(op);
      if (t.pick) t.pick.sel.clear();
      paintPicked();
      return commit();
    }
    if (el.id === "eyeAll") return setEyes((h) => setupOps().forEach((id) => h.delete(eyeKey(id))));
    if (el.id === "eyeNone") return setEyes((h) => setupOps().forEach((id) => h.add(eyeKey(id))));
    if (el.dataset?.outEye) {
      const out = setup().outputs.find((o) => o.name === el.dataset.outEye);
      const all = out.operations.every((id) => isHidden(id));
      return setEyes((h) => out.operations.forEach((id) => (all ? h.delete(eyeKey(id)) : h.add(eyeKey(id)))));
    }
    const row = el.closest(".tree-op");
    if (!row) return;
    const id = row.dataset.op;
    if (el.dataset?.act === "eye") {
      // Alt-click: this one only
      if (ev.altKey) return setEyes((h) => setupOps().forEach((o) => (o === id ? h.delete(eyeKey(o)) : h.add(eyeKey(o)))));
      return setEyes((h) => (h.has(eyeKey(id)) ? h.delete(eyeKey(id)) : h.add(eyeKey(id))));
    }
    const s = setup();
    const out = s.outputs.find((o) => o.operations.includes(id));
    const act = el.dataset.act;
    if (act === "select" && (ev.ctrlKey || ev.metaKey)) {
      // (NC exports) Ctrl-click: several operations picked (+ New in NC exports takes them)
      t.multi ||= new Set(t.selected ? [t.selected] : []);
      if (t.multi.has(id)) t.multi.delete(id);
      else t.multi.add(id);
      t.selected = null;
      t.focus = null;
      return render();
    }
    if (act === "select") {
      t.multi = null;
      t.focus = null;
      if (t.picking) stopPicking();
      // another operation: an unsaved new one or a pending type change is dropped
      t.draft = null;
      t.retype = null;
      t.typeNote = null;
      t.selected = t.selected === id ? null : id;
      render();
      // (Alt+Up / Down move the selected operation: the keys go to the tree, so the focus is
      // put there, where the click left it on the page)
      const tr = document.getElementById("tree");
      if (t.selected && tr && !tr.contains(document.activeElement)) tr.focus({ preventScroll: true });
    } else if (act === "dup") {
      await duplicateOp(id);
    } else if (act === "delete") {
      if (t.selected === id && t.picking) endPicking(false);
      if (t.retype?.op.id === id) t.retype = null;
      s.operations = s.operations.filter((o) => o.id !== id);
      for (const o of s.outputs) o.operations = o.operations.filter((x) => x !== id);
      s.outputs = s.outputs.filter((o) => o.operations.length);
      for (const p of packsOf(s)) for (const e of p.exports) e.operations = e.operations.filter((x) => x !== id);
      if (t.selected === id) t.selected = null;
      await commit({ label: `Deleted ${id}.` });
    }
  });
  // Escape: the operation deselected (picking ends with it)
  document.addEventListener("keydown", (ev) => {
    if (ev.key !== "Escape" || ev.ctrlKey || ev.metaKey || ev.altKey) return;
    const tg = ev.target;
    if (tg && (tg.isContentEditable || /^(INPUT|TEXTAREA|SELECT)$/.test(tg.tagName))) return;
    if (document.querySelector("dialog[open]:not(.embedded)")) return;
    if (!t.selected) return;
    ev.preventDefault();
    deselect();
  });
  // (Mar) Ctrl+D: the selected operation duplicated (not while typing, not with a dialog up)
  document.addEventListener("keydown", (ev) => {
    if (!(ev.key === "d" || ev.key === "D") || !(ev.ctrlKey || ev.metaKey) || ev.altKey || ev.shiftKey) return;
    const tg = ev.target;
    if (tg && (tg.isContentEditable || /^(INPUT|TEXTAREA|SELECT)$/.test(tg.tagName))) return;
    if (document.querySelector("dialog[open]:not(.embedded)")) return;
    if (!t.doc || !t.selected || !setup()?.operations.some((o) => o.id === t.selected)) return;
    ev.preventDefault();
    duplicateOp(t.selected);
  });
  document.addEventListener("keydown", (ev) => {
    if (ev.key !== "Delete" || ev.ctrlKey || ev.metaKey || ev.altKey) return;
    const tg = ev.target;
    if (tg && (tg.isContentEditable || /^(INPUT|TEXTAREA|SELECT)$/.test(tg.tagName))) return;
    if (document.querySelector("dialog[open]:not(.embedded)")) return;
    if (!t.doc || t.selected || (t.focus && t.focus !== "setup")) return;
    ev.preventDefault();
    deleteSetup(t.setup);
  });

  // ------------------------------------------------------------ reordering
  /**
   * Move operation `id` before (or after) operation `target`, in the target's file (a file of
   * the same setup); its old file goes if it is left empty. A real edit (the order is the
   * G-code's), undoable.
   */
  /** (Mar) Operation `id` of the setup worked on duplicated: right after it in its file (or,
   *  `into` another setup, last there; its picks looked for on that setup's part, flagged
   *  when not found), a new id, "<name> copy", everything else the same; selected, its form
   *  open, paused as a new operation is; one edit. */
  async function duplicateOp(id, into) {
    const s0 = setup();
    const sid = s0?.id;
    const op0 = s0?.operations.find((o) => o.id === id);
    if (!op0) return;
    if (t.picking) endPicking(false);
    if (into && !t.doc.setups.some((x) => x.id === into)) return;
    // (its picks on another setup's part, as a new model's are found again: asked first, of a copy of
    // the project, and the copy made after the answer, from the project as it is then; the engine's
    // answer took a while, a plan ahead of it held it, and the plan's end brought the project back
    // from the engine, a new `t.doc`, and an operation put into the old one was lost with it)
    let lost = null;
    let copyError = null;
    const gen = t.gen;
    if (into && into !== sid && op0.picks?.length) {
      try {
        // (asked again, the picks are those the operation has then: a move found them again)
        const got = await whilePartHolds(into, async (doc) => {
          const cur = opIn(sid, id);
          const dest = doc.setups.find((x) => x.id === into);
          if (!cur || !dest) throw new Error("the operation or the setup was changed while the engine answered");
          return { picks: JSON.stringify(cur.picks), found: (await engine("resolvePicks", doc, { setup: into, model: partModel(dest), index_a: cur.index_a ?? 0, signatures: structuredClone(cur.picks) }, state.mesh)).result };
        });
        // (another project opened meanwhile: its operations are not this one)
        if (t.gen !== gen) return;
        lost = got.found.picks.filter((p) => p.error).map((p) => p.label || "a pick");
        // (the picks it was asked about must be the ones it is copying)
        if (JSON.stringify(opIn(sid, id)?.picks) !== got.picks) return showError("Duplicate: the operation was changed while the engine answered; nothing was copied, try again");
      } catch (e) {
        if (e.raced) return showError(`Duplicate: ${e.message}`);
        copyError = `its picks could not be looked for here: ${e.message}`;
      }
    }
    if (t.gen !== gen) return;
    const s = t.doc?.setups.find((x) => x.id === sid);
    const op = s?.operations.find((o) => o.id === id);
    const dest = into ? t.doc.setups.find((x) => x.id === into) : s;
    if (!op || !dest) return;
    const copy = structuredClone(op);
    copy.id = newOpId(dest);
    copy.name = `${op.name || typeOf(op.type)?.title || op.type} copy`;
    delete copy.error;
    if (dest === s) {
      s.operations.splice(s.operations.indexOf(op) + 1, 0, copy);
      const file = s.outputs.find((o) => o.operations.includes(id));
      if (file) file.operations.splice(file.operations.indexOf(id) + 1, 0, copy.id);
      else s.outputs.push({ name: programName(t.doc, [copy], opTitle), title: copy.name, operations: [copy.id] });
    } else {
      dest.operations.push(copy);
      const file = dest.outputs[dest.outputs.length - 1];
      if (file) file.operations.push(copy.id);
      else dest.outputs.push({ name: programName(t.doc, [copy], opTitle), title: copy.name, operations: [copy.id] });
      if (lost?.length) copy.error = `not on this setup's part: ${lost.join(", ")}`;
      else if (copyError) copy.error = copyError;
      switchSetup(dest.id);
    }
    t.draft = null;
    t.retype = null;
    t.focus = null;
    t.selected = copy.id;
    // (Mar: "copying an op (like the last op) triggers a regen of the op that was copied"; "new ops
    // should start paused") the copy, a new operation, starts paused as Add operation's do: planned
    // at once, its toolpath (the same as its original's) was drawn over the original's as it came,
    // which looked like the original planned again
    if (window.__marcam.newOpsPaused !== false) window.__marcam.pauseOp?.(dest.id, copy.id, true);
    await commit({ label: `Duplicated ${id} as ${copy.id}${dest === s ? "" : ` in ${dest.name || dest.id}`}.` });
  }

  async function moveOp(id, target, after) {
    if (id === target) return;
    const s = setup();
    const before = JSON.stringify(t.doc, null, 2);
    const from = s.outputs.find((o) => o.operations.includes(id));
    const to = s.outputs.find((o) => o.operations.includes(target));
    if (!from || !to) return;
    from.operations = from.operations.filter((x) => x !== id);
    const k = to.operations.indexOf(target) + (after ? 1 : 0);
    to.operations.splice(k, 0, id);
    s.outputs = s.outputs.filter((o) => o.operations.length);
    window.__marcam.project?.keepUndo?.(`Moved ${id}.`, before);
    await commit();
  }
  /** Alt+Up / Alt+Down: the selected operation one place up or down (across its setup's files). */
  async function nudge(id, dir) {
    const order = setup().outputs.flatMap((o) => o.operations);
    const k = order.indexOf(id);
    const j = k + dir;
    if (k < 0 || j < 0 || j >= order.length) return;
    await moveOp(id, order[j], dir > 0);
  }
  const tree = $("tree");
  let dragging = null;
  const clearMarks = () => tree.querySelectorAll(".drop-before, .drop-after").forEach((r) => r.classList.remove("drop-before", "drop-after"));
  // (Mar) the setups' order: a setup's line dragged onto another setup, above or below its line
  let draggingSetup = null;
  const clearSetupMarks = () => tree.querySelectorAll(".setup-drop-before, .setup-drop-after, .setup-dragging").forEach((r) => r.classList.remove("setup-drop-before", "setup-drop-after", "setup-dragging"));
  /** The setup under the pointer and which side: the line's upper half before, else after. */
  function setupTarget(ev) {
    const el = ev.target.closest?.(".tree-setup");
    if (!el || el.dataset.setup === draggingSetup) return null;
    const hr = el.querySelector(".tree-setuphead").getBoundingClientRect();
    return { id: el.dataset.setup, el, after: ev.clientY >= hr.top + hr.height / 2 };
  }
  tree.addEventListener("dragstart", (ev) => {
    draggingSetup = null;
    dragging = null;
    const head = ev.target.closest?.(".tree-setuphead");
    if (head && !ev.target.closest?.(".tree-op")) {
      const el = head.closest(".tree-setup");
      if (!el?.dataset.setup) return ev.preventDefault();
      draggingSetup = el.dataset.setup;
      ev.dataTransfer.effectAllowed = "move";
      ev.dataTransfer.setData("text/plain", draggingSetup);
      el.classList.add("setup-dragging");
      return;
    }
    const row = ev.target.closest?.(".tree-op");
    if (!row) return;
    dragging = row.dataset.op;
    ev.dataTransfer.effectAllowed = "copyMove";
    ev.dataTransfer.setData("text/plain", dragging);
    row.classList.add("dragging");
  });
  tree.addEventListener("dragover", (ev) => {
    if (draggingSetup) {
      const to = setupTarget(ev);
      tree.querySelectorAll(".setup-drop-before, .setup-drop-after").forEach((r) => r.classList.remove("setup-drop-before", "setup-drop-after"));
      if (!to) return;
      ev.preventDefault();
      to.el.classList.add(to.after ? "setup-drop-after" : "setup-drop-before");
      return;
    }
    const row = ev.target.closest?.(".tree-op");
    // (Ctrl over another setup's line: a copy goes there)
    if (dragging && !row && ev.ctrlKey && ev.target.closest?.(".tree-setuphead")) return ev.preventDefault();
    if (!dragging || !row) return;
    ev.preventDefault();
    const r = row.getBoundingClientRect();
    clearMarks();
    // the drop line: above or below the row under the pointer
    row.classList.add(ev.clientY < r.top + r.height / 2 ? "drop-before" : "drop-after");
  });
  tree.addEventListener("dragleave", (ev) => {
    if (!tree.contains(ev.relatedTarget)) { clearMarks(); tree.querySelectorAll(".setup-drop-before, .setup-drop-after").forEach((r) => r.classList.remove("setup-drop-before", "setup-drop-after")); }
  });
  tree.addEventListener("drop", async (ev) => {
    if (draggingSetup) {
      const id = draggingSetup, to = setupTarget(ev);
      draggingSetup = null;
      clearSetupMarks();
      if (!to) return;
      ev.preventDefault();
      return reorderSetup(id, to.id, to.after);
    }
    const row = ev.target.closest?.(".tree-op");
    const id = dragging || ev.dataTransfer.getData("text/plain");
    clearMarks();
    tree.querySelectorAll(".dragging").forEach((r) => r.classList.remove("dragging"));
    dragging = null;
    // (Ctrl: a copy, into the setup dropped on: on one of its operations, or its line)
    const into = (row || ev.target.closest?.(".tree-setup"))?.closest(".tree-setup")?.dataset.setup;
    if (!row && id && ev.ctrlKey && into && into !== t.setup) {
      ev.preventDefault();
      return duplicateOp(id, into);
    }
    if (!row || !id) return;
    ev.preventDefault();
    if (ev.ctrlKey && into && into !== t.setup) return duplicateOp(id, into);
    const r = row.getBoundingClientRect();
    await moveOp(id, row.dataset.op, ev.clientY >= r.top + r.height / 2);
  });
  // (on the document, in the capture phase: a tree drawn again during the drag took the line's element away, and its dragend never reached the tree)
  document.addEventListener("dragend", () => {
    draggingSetup = null;
    clearSetupMarks();
    clearMarks();
    tree.querySelectorAll(".dragging").forEach((r) => r.classList.remove("dragging"));
    dragging = null;
  }, true);
  // (Mar: the tools in the setup's list dragged into a new order: they take the T numbers in
  // that order and their operations follow; see toolorder.js)
  /** The operation being added or retyped (not in the project yet) keeps its tool: renumbered too. */
  const followDrafts = (map) => {
    for (const o of [t.draft?.op, t.retype?.op, t.lastDraft?.draft?.op]) {
      if (!o) continue;
      if (map.has(o.tool)) o.tool = map.get(o.tool);
      if (o.rest_tool && map.has(o.rest_tool)) o.rest_tool = map.get(o.rest_tool);
    }
  };
  /** The rows `.tree-<what>` of a list dragged into another order: the row held faded, the drop
   *  line above or below the row under the pointer. `drop(from, to, after)`: their
   *  `data-<key>`, and which side. Let go off the rows but in the tree (below the last one, or the
   *  list scrolled along under the pointer at its edge), it goes where the drop line is. */
  function dragRows(what, key, drop) {
    let from = null, at = null;
    const type = `application/x-marcam-${key}`;
    const rowOf = (id) => tree.querySelector(`.tree-${what}[data-${key}="${CSS.escape(id)}"]`);
    const over = () => {
      from = at = null;
      clearMarks();
      tree.querySelectorAll(".dragging").forEach((r) => r.classList.remove("dragging"));
    };
    /** Where it would go now: { to, after }, or null. */
    const place = (ev) => {
      if (from == null || !ev.dataTransfer.types.includes(type)) return null;
      const row = ev.target.closest?.(`.tree-${what}`);
      if (row) {
        const r = row.getBoundingClientRect();
        at = { to: row.dataset[key], after: ev.clientY >= r.top + r.height / 2 };
      }
      return at;
    };
    tree.addEventListener("dragstart", (ev) => {
      const row = ev.target.closest?.(`.tree-${what}`);
      at = null;
      from = row ? row.dataset[key] : null;
      if (!row) return;
      ev.dataTransfer.effectAllowed = "move";
      ev.dataTransfer.setData(type, from);
      row.classList.add("dragging");
      // (on the row itself: let go with Escape once the tree was drawn again without it, its
      // dragend reaches nothing else)
      row.addEventListener("dragend", over, { once: true });
    });
    tree.addEventListener("dragover", (ev) => {
      const p = place(ev);
      if (!p) return;
      ev.preventDefault();
      clearMarks();
      rowOf(p.to)?.classList.add(p.after ? "drop-after" : "drop-before");
      // (the tree drawn again under the drag, as a plan landing does: the row held faded still)
      rowOf(from)?.classList.add("dragging");
    });
    tree.addEventListener("dragleave", (ev) => {
      if (!tree.contains(ev.relatedTarget)) at = null;
    });
    tree.addEventListener("drop", (ev) => {
      const p = place(ev), held = from;
      over();
      if (!p) return;
      ev.preventDefault();
      return drop(held, p.to, p.after);
    });
  }
  dragRows("exp", "export", moveExport);
  dragRows("tool", "tool", async (from, to, after) => {
    const s = setup();
    if (!s) return;
    const n = +from, over = +to;
    const held = setupToolNumbers(s);
    if (over === n || !held.includes(n) || !held.includes(over)) return;
    const order = setupToolNumbers(s).filter((x) => x !== n);
    order.splice(order.indexOf(over) + (after ? 1 : 0), 0, n);
    let map;
    try {
      map = reorderTools(t.doc, s, order);
    } catch {
      return;
    }
    t.toolNote = null;
    if (!map.size) return render();
    if (map.has(t.tool)) t.tool = map.get(t.tool);
    followDrafts(map);
    await commit({ label: `Reordered the tools of ${s.name || s.id}.` });
    window.__marcam.setStatus?.(`Tools reordered: ${[...map].map(([a, b]) => `T${a} is now T${b}`).join(", ")}`, "done");
  });
  // (the pack's name field: Escape, or leaving it as it was, puts the choice of pack back)
  const nameLeft = (el) => {
    t.packNaming = null;
    el.value = el.defaultValue;
    setTimeout(() => t.doc && render(), 0);
  };
  tree.addEventListener("keydown", (ev) => {
    if (ev.target.id !== "packName") return;
    if (ev.key === "Enter") return ev.target.blur();
    if (ev.key !== "Escape") return;
    ev.preventDefault();
    ev.stopPropagation();
    nameLeft(ev.target);
  });
  tree.addEventListener("focusout", (ev) => {
    if (ev.target.id === "packName" && ev.target.isConnected && t.packNaming != null && ev.target.value === ev.target.defaultValue) nameLeft(ev.target);
  });
  tree.addEventListener("keydown", (ev) => {
    if (!ev.altKey || !(ev.key === "ArrowUp" || ev.key === "ArrowDown")) return;
    if (!t.selected && t.focus === "export" && expSetup()?.exports?.some((e) => e.name === t.export)) {
      ev.preventDefault();
      return nudgeExport(t.export, ev.key === "ArrowUp" ? -1 : 1);
    }
    if (!t.selected) return;
    if (!setup()?.operations.some((o) => o.id === t.selected)) return;
    ev.preventDefault();
    nudge(t.selected, ev.key === "ArrowUp" ? -1 : 1);
  });

  $("tree").addEventListener("mouseover", (ev) => {
    const row = ev.target.closest?.(".geom-row");
    hoverUse(row ? Number(row.dataset.geom) : null);
    const found = ev.target.closest?.(".pick-found")?.dataset.found;
    hoverChip(found ?? ev.target.closest?.(".pick-chip")?.dataset.chip ?? null, found != null);
  });
  $("tree").addEventListener("mouseleave", () => {
    hoverUse(null);
    hoverChip(null);
  });

  // fields the user typed into keep their values when defaults are refreshed
  $("tree").addEventListener("input", (ev) => {
    const f = ev.target.closest("#opForm");
    if (f && ev.target.name && t.edited) t.edited.add(ev.target.name);
    // (a field typed in: the calculator's note was for what it was)
    if (f && ev.isTrusted) t.feedsNote = null;
  });

  // what a type takes from picks: cleared (with a note) when the new type has no such field
  const PICKED = ["points", "paths", "path", "rect", "x_range", "edge", "body_back", "body_front", "diameter", "index_a"];
  /**
   * The operation being edited becomes a `kind`: the form, the defaults and the picker follow
   * the new type's registry entry. Values the two types share (same name, kind and unit) are
   * kept when the person set them (an applied operation's are all theirs); the tool if it fits;
   * picked faces if the new type takes faces. What it cannot take is cleared, with a note.
   */
  async function changeType(kind) {
    const cur = readForm();
    const from = cur.type;
    // (types picked one after the other while the engine is busy: only the last one counts)
    const seq = (t.typeSeq = (t.typeSeq || 0) + 1);
    // (indexed roughing: 3D roughing, adaptive, at six angles, as the Add list makes it)
    const indexed = kind === INDEXED_ROUGH;
    if (indexed) kind = "rough3d";
    if (kind === from) return;
    const was = typeOf(from), ty = typeOf(kind);
    if (!ty) return;
    if (t.picking) endPicking(false);
    const isDraft = !!(t.draft && t.draft.op.id === cur.id);
    const notes = [];
    // the tool: kept if its shape suits the new type
    const tool = (t.doc.tools || []).find((x) => x.number === cur.tool);
    const toolKind = tool && toolInfo(tool).kind;
    const shapeOk = !toolKind || !toolMisfit(ty, tool);
    // picked faces: kept if the new type bounds itself by faces
    const facesMode = pickModeOf(ty)?.faces;
    const geometry = (cur.geometry || []).filter((g) => (g.kind === "faces" ? facesMode : g.kind === "axial_range" ? !!pickModeOf(ty)?.legacy : true));
    if ((cur.geometry || []).some((g) => g.kind === "faces") && !facesMode) notes.push(`the picked faces were cleared (${ty.title} does not take faces)`);
    let result;
    const gen = t.gen;
    try {
      ({ result } = await engine("opDefaults", structuredClone(t.doc), { type: kind, setup: t.setup, tool: shapeOk ? cur.tool : undefined, geometry, machine: machineArg?.() ?? null }, state.mesh));
      // the project replaced, or another operation selected, meanwhile: nothing to change
      if (gen !== t.gen || t.selected !== cur.id || seq !== t.typeSeq) return;
    } catch (e) {
      if (seq !== t.typeSeq) return;
      t.typeNote = { id: cur.id, text: `Cannot change to ${ty.title}: ${e.message}` };
      return renderEditor();
    }
    if (!shapeOk) notes.push(`tool ${cur.tool} (${toolKind}) does not suit ${ty.title}: T${result.tool} instead`);
    const next = { id: cur.id, ...result, type: kind, ...(indexed ? { pattern: "adaptive", index_count: 6, indexes: [] } : {}) };
    for (const k of ["name", "color", "enabled"]) if (cur[k] !== undefined) next[k] = cur[k];
    if (geometry.length) next.geometry = geometry;
    else delete next.geometry;
    const kept = new Set();
    for (const p of ty.params) {
      if (p.name === "tool" || cur[p.name] === undefined) continue;
      const q = was?.params.find((x) => x.name === p.name);
      if (!q || q.kind !== p.kind || (q.unit || "") !== (p.unit || "")) continue;
      // a draft's untouched fields were the old type's defaults: the new type's are better
      if (isDraft && !t.edited?.has(p.name)) continue;
      next[p.name] = cur[p.name];
      kept.add(p.name);
    }
    const lost = PICKED.filter((k) => cur[k] !== undefined && !ty.params.some((p) => p.name === k) && k !== "index_a");
    if (lost.length) notes.push(`cleared what ${ty.title} cannot take: ${lost.join(", ")}`);
    t.typeNote = { id: cur.id, text: `Now ${ty.title}.${kept.size ? ` Kept: ${[...kept].join(", ")}.` : ""}${notes.length ? ` ${notes.join("; ")}.` : ""}` };
    if (isDraft) {
      t.draft.op = next;
      t.draft.title = ty.title;
      t.edited = new Set([...(t.edited || [])].filter((k) => kept.has(k)));
    } else {
      const applied = setup().operations.find((o) => o.id === cur.id);
      // back to the type it has: no pending change (unless another type is being applied, which
      // this one comes after)
      t.retype = applied?.type === kind && !applying ? null : { op: next, from: t.retype?.from || from };
      t.edited = t.retype ? new Set(kept) : null;
    }
    renderEditor();
    // (applied at once: its note stays on the screen, what was kept and what was cleared)
    await applyForm({ keepNote: true });
  }

  /**
   * An applied operation's tool changed in its editor: the values that were the old tool's
   * defaults (stepover, depths, feeds ... derived from the tool) become the new tool's; the
   * values the person set stay. Applied with Apply, like any edit.
   */
  async function retool(tool) {
    const cur = readForm();
    const old = opById(t.selected);
    if (!old || old.tool === tool) return;
    const doc = structuredClone(t.doc);
    const gen = t.gen, sid = t.setup;
    const ask = (n) => engine("opDefaults", doc, { type: cur.type, setup: t.setup, tool: n, geometry: cur.geometry || [], machine: machineArg?.() ?? null }, state.mesh).then((r) => r.result);
    try {
      const [was, now] = await Promise.all([ask(old.tool), ask(tool)]);
      // (the project replaced, another operation selected, or this one's tool changed meanwhile: the answer is about an
      // operation that is not the one shown; nothing is made pending for it)
      if (gen !== t.gen || t.setup !== sid || t.selected !== old.id || opById(old.id)?.tool !== old.tool) return;
      const next = { ...cur, tool };
      const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
      for (const [k, v] of Object.entries(now)) if (k !== "tool" && k in cur && same(cur[k], was[k])) next[k] = v;
      t.retype = { op: next, from: t.retype?.from || cur.type };
      t.typeNote = { id: cur.id, text: `Now T${tool}: the values that came from the old tool follow it; the ones you set stay.` };
      renderEditor();
      await applyForm();
    } catch (e) {
      if (gen !== t.gen) return;
      showError(`Tool T${tool}: ${e.message}`);
    }
  }

  /** Re-derive the draft's defaults (tool or geometry changed), keeping edited fields. */
  async function refreshDefaults() {
    if (!t.draft) return;
    const cur = readForm();
    const gen = t.gen, draft = t.draft;
    try {
      const { result } = await engine(
        "opDefaults",
        structuredClone(t.doc),
        { type: cur.type, setup: t.setup, tool: cur.tool, geometry: cur.geometry || [], machine: machineArg?.() ?? null },
        state.mesh,
      );
      if (gen !== t.gen || draft !== t.draft) return;
      const next = { ...cur };
      for (const [k, v] of Object.entries(result)) if (!t.edited.has(k) && k !== "tool") next[k] = v;
      t.draft.op = next;
      renderEditor();
    } catch (e) {
      const box = $("opErrors");
      if (box) {
        box.textContent = e.message;
        box.classList.remove("hidden");
      }
    }
  }
  state.tree.refreshDefaults = refreshDefaults;

  $("tree").addEventListener("change", async (ev) => {
    const el = ev.target;
    if (el.id === "exportAllOf") return exportAll.choose(el.value);
    // (NC exports) an operation ticked or not, the name
    if (el.id === "packShown") return showPack(el.value);
    if (el.id === "packName") return namePack(el.value);
    if (el.id === "packCarry") {
      const s = setup();
      if (el.value === FIRST) delete s.carry_pack;
      else s.carry_pack = el.value;
      return commit({ label: `${packsOf(s).find((p) => p.id === el.value).name} leaves the stock for the next setup.`, display: true });
    }
    if (el.dataset?.expOp || el.id === "expName") {
      const s = expSetup();
      const e = s?.exports?.find((x) => x.name === t.export);
      if (!e) return;
      if (el.dataset.expOp) {
        const on = new Set(e.operations);
        if (el.checked) on.add(el.dataset.expOp);
        else on.delete(el.dataset.expOp);
        e.operations = opsInOrder(s).map((o) => o.id).filter((id) => on.has(id));
        await commit({ label: `${el.checked ? "Added" : "Took"} ${el.dataset.expOp} ${el.checked ? "to" : "out of"} ${e.name}.nc.`, display: true });
        return postExportsNow();
      }
      const name = el.value.trim().replace(/[.]nc$/i, "").replace(/[\\/:*?"<>|]/g, "_");
      if (!name || name === e.name) return render();
      if (s.exports.some((x) => x.name === name)) {
        showError(`There is already an NC export named ${name} in this setup.`);
        return render();
      }
      showError("");
      moveChosen(expKey(s, e.name), expKey(s, name));
      // (the person's name now: kept as typed when the exports are put in another order)
      e.given_name ??= e.name;
      e.name = name;
      t.export = name;
      await commit({ label: `Renamed the NC export to ${name}.`, display: true });
      showExportRow(name);
      return postExportsNow();
    }
    // the operation type picked, kept for this setup (see setTree)
    if (el.id === "treeAddType") {
      (t.addTypes ||= {})[t.setup] = el.value;
      return;
    }
    // (Mar) the Stock and Part panes: each field an edit (undoable), planned again
    if (el.id === "stSource") {
      const s = setup();
      if (!s) return;
      await window.__marcam.project.setSource(s.id, el.value);
      return;
    }
    // (Mar: fixture presets) the preset shown made the default for new setups of its type, or not:
    // kept in this browser, the project unchanged
    if (el.id === "fxDefault") {
      const s = setup();
      const which = s && fixtureOf(s);
      const cur = which && matchingPreset(which, s.holding);
      if (cur) setDefault(which, el.checked ? cur : null);
      return render();
    }
    if (el.closest?.("#fixturePane")) {
      const s = setup();
      const label = s && applyFixtureField(t.doc, s, el.id, el.value);
      if (label) await commit({ label });
      // (the view's chuck and tailstock toggles follow what holds it, None included)
      if (label) window.__marcam.renderViewToggles?.();
      return;
    }
    if (el.closest?.("#setupOptions")) return options.onField(el);
    if (await wcs.onField(el)) return;
    if (el.dataset?.scad) return applyScad(el);
    if (el.dataset?.sc) return applySc(el);
    if (el.id === "scConfig") return applyScConfig(el);
    if (el.closest?.("#tabsPane")) {
      clearTimeout(paneTimer);
      const s = setup();
      const label = s && applyTabsField(s, el.id, el.value);
      if (label) await commit({ label });
      return;
    }
    if (el.closest?.("#stockPane") || el.closest?.("#partPane")) {
      // (applied now: not again a moment later, as typed; a scrub field let go sends both)
      if (el.tagName === "INPUT" && el.dataset?.scrub != null) clearTimeout(paneTimer);
      const s = setup();
      if (!s) return;
      // (Mar #30) X, Y and Z kept equal as they are typed, or not; a scale typed applies as typed
      if (el.id === "ptSLock") {
        state.scaleLock = el.checked;
        return;
      }
      if (/^ptS[XYZ]$/.test(el.id)) return;
      if (el.id === "stMargin") {
        t.stMargin = +el.value || 0;
        return;
      }
      // (Mar: a stock from a file) its file chosen first: the stock changes once there is one
      // (the type shown as it was meanwhile, and if none is chosen)
      if (el.id === "stType" && el.value === "file" && s.stock?.shape !== "file") {
        render();
        $("stockFile").click();
        return;
      }
      let box = null;
      // (the engine's answer took a while, a plan ahead of it held it, and the plan's end brought the
      // project back from the engine, a new `t.doc`: the field is applied to the setup as the project
      // has it after the answer, with the box asked of a copy of it, asked again if the part or its
      // stock was changed meanwhile)
      const sid = s.id, gen = t.gen;
      const boxOf = async (key) => {
        try {
          return await whilePartHolds(sid, async (doc) => (await engine("setupFrame", doc, { setup: sid })).result[key]);
        } catch (e) {
          if (e.raced) raced = e;
          return null;
        }
      };
      let raced = null;
      if (el.id === "stType" && s.stock?.shape === "from_previous") box = await boxOf("stock_box");
      // (the stick-out: the piece's length less what the chuck holds)
      if (el.id === "stStickOut") box = await boxOf("stock");
      // (another project opened meanwhile: its setups are not this one)
      if (t.gen !== gen) return;
      if (raced) return showError(`Stock: ${raced.message}`);
      const s1 = t.doc?.setups.find((x) => x.id === sid);
      if (!s1) return;
      const label = el.closest("#stockPane") ? applyStockField(t.doc, s1, el.id, el.value, box) : applyPartField(t.doc, s1, el.id, el.value);
      if (label && el.closest("#stockPane")) staleFitWarning();
      if (label) await commit({ label });
      return;
    }
    // an SVG file for a paths field: it replaces the current outline, placed at its corner
    // (else the stock's corner), scaled to the height asked for
    if (el.dataset?.svg && el.files?.[0] && t.selected) {
      const id = t.selected;
      try {
        const text = await el.files[0].text();
        if (t.selected !== id || !$("opForm")) return;
        const op = readForm();
        const s = setup();
        const cur = (op[el.dataset.svg] || []).flat();
        const at = cur.length
          ? [Math.min(...cur.map((q) => q[0])), Math.min(...cur.map((q) => q[1]))]
          : s?.stock?.shape === "box" ? [s.stock.min[0] + 5, s.stock.min[1] + 5] : [op.text_at?.[0] ?? -20, -5];
        const { result } = await engine("svgPaths", text, { at, height: Number($("opForm").elements.__svg_height?.value) || 0 });
        // (the form drawn again meanwhile, the operation's add landing: into the one now there,
        // the outline went into the old one and was lost)
        const f = $("opForm");
        if (t.selected !== id || !f?.elements[el.dataset.svg]) return;
        f.elements[el.dataset.svg].value = result.paths.map(pointsText).join(" | ");
        if (t.edited) t.edited.add(el.dataset.svg);
        await applyForm();
      } catch (e) {
        showError(`SVG: ${e.message}`);
      }
      return;
    }
    // a G-code file for a custom toolpath: its text in the paste area, applied; its T word
    // choosing the tool when the project has it
    if (el.dataset?.gcode && el.files?.[0] && t.selected) {
      const id = t.selected;
      try {
        const text = await el.files[0].text();
        const f = $("opForm");
        if (t.selected !== id || !f?.elements[el.dataset.gcode]) return;
        f.elements[el.dataset.gcode].value = text;
        if (t.edited) t.edited.add(el.dataset.gcode);
        const m = /(?:^|[^A-Z(;])T(\d+)/i.exec(text.replace(/\([^)]*\)|;.*$/gm, ""));
        const tl = m && (t.doc.tools || []).find((x) => x.number === +m[1]);
        if (tl && f.elements.tool) f.elements.tool.value = String(tl.number);
        await applyForm();
      } catch (e) {
        showError(`G-code: ${e.message}`);
      }
      return;
    }
    if (el.closest("#opForm") && el.name === "__type") return changeType(el.value);
    if (el.closest("#opForm") && el.name === "tool" && el.value === "__add") {
      // the library browser; the tool it adds becomes this operation's
      const op = opById(t.selected);
      const ty = op && typeOf(op.type);
      const n = await window.__marcam.tools?.pick(ty?.tool_shapes, ty?.kind);
      await refresh();
      if (!n) return renderEditor();
      if (t.draft && t.draft.op.id === t.selected) {
        t.draft.op.tool = n;
        t.edited?.delete("tool");
        renderEditor();
        return refreshDefaults();
      }
      return retool(n);
    }
    if (el.closest("#opForm") && el.name === "tool" && t.draft && t.draft.op.id === t.selected) {
      t.edited.delete("tool");
      return refreshDefaults();
    }
    if (el.closest("#opForm") && el.name === "tool") return retool(parseInt(el.value, 10));
    if (el.closest("#opForm") && el.name === "__axial" && t.draft) {
      await refreshDefaults();
      return applyForm();
    }
    if (el.closest("#opForm") && el.name && !el.dataset?.svg && el.type !== "file") {
      clearTimeout(opTimer);
      return applyForm({ typing: el.tagName === "INPUT" && el.type !== "checkbox" && el.type !== "radio", left: true });
    }
    if (el.id === "treeSetup") {
      // another setup: what was being edited here is dropped
      switchSetup(el.value);
      return render();
    }
    const row = el.closest(".tree-op");
    if (!row) return;
    // the project's operation, not a pending edit of it (whose copy follows)
    const op = setup().operations.find((o) => o.id === row.dataset.op);
    if (!op) return;
    const pend = t.retype?.op.id === op.id ? t.retype.op : null;
    if (el.dataset.act === "enable") {
      op.enabled = el.checked;
      if (pend) pend.enabled = el.checked;
    }
    if (el.dataset.act === "color") {
      // a colour is for the eye only: saved, but the toolpaths stay as they are
      op.color = el.value;
      if (pend) pend.color = el.value;
      await commit({ display: true, label: `Changed the colour of ${op.id}.` });
      // (Mar: "the toolpaths don't always update"; a colour drew only after a hide and show)
      // the paths drawn again in it, in the still view and the playback
      return window.__marcam.opColorsChanged?.();
    }
    await commit({ label: el.dataset.act === "enable" ? `${el.checked ? "Enabled" : "Disabled"} ${op.id}.` : `Edited ${op.id}.` });
  });
  // a field of the operation being added: its preview again
  $("tree").addEventListener("input", (ev) => {
    if (t.draft && ev.target.closest?.("#opForm")) previewDraft();
  });
  // (Mar) the Stock and Part panes apply as they are typed in (the stock drawn again at once,
  // planned a moment later as any edit is),
  // as the other forms do; the field typed in keeps the focus
  let paneTimer = null;
  /** `fn` on the field `ms` after the last keystroke in it. (The pane drawn again meanwhile, as
   *  an edit or a plan landing does: the field now there, when it holds what was typed and not
   *  what it was drawn with. The old one was gone, and the last digit typed on a slow machine
   *  stood in the field, not in the project: "90" typed, 9 kept.) */
  const paneLater = (el, ms, fn) => {
    clearTimeout(paneTimer);
    const at = t.setup;
    paneTimer = setTimeout(() => {
      if (el.isConnected) return fn(el);
      const now = el.id && t.setup === at ? document.getElementById(el.id) : null;
      if (now && now.value !== now.defaultValue) return fn(now);
    }, ms);
  };
  $("tree").addEventListener("input", (ev) => {
    const el = ev.target;
    if (!el.closest?.("#setupOptions") || el.type === "checkbox") return;
    paneLater(el, 400, (e) => options.onField(e, true));
  });
  $("tree").addEventListener("input", (ev) => {
    const el = ev.target;
    if (!el.closest?.("#wcsPane") || el.tagName !== "INPUT") return;
    paneLater(el, 150, (e) => wcs.onField(e, true));
  });
  $("tree").addEventListener("input", (ev) => {
    const el = ev.target;
    // (Margin typed, Fit to part clicked at once: the change came after the click, through awaits,
    // and Fit took the margin before) kept as it is typed
    if (el.id === "stMargin") {
      if (el.value.trim() !== "" && Number.isFinite(+el.value)) t.stMargin = +el.value;
      return;
    }
    if (el.closest?.("#tabsPane") && el.tagName === "INPUT") {
      return paneLater(el, 150, async (el) => {
        const s = setup();
        const label = s && applyTabsField(s, el.id, el.value);
        if (label) await commit({ label, typing: true });
      });
    }
    if (!(el.closest?.("#stockPane") || el.closest?.("#partPane") || el.closest?.("#fixturePane")) || el.tagName !== "INPUT") return;
    if (el.dataset?.scad) return paneLater(el, 400, (e) => applyScad(e));
    // (a SolidCraft value: built again once typed, or once a scrub is let go, not while dragged)
    if (el.dataset?.sc) return el.closest(".scrubbing") ? undefined : paneLater(el, 700, (e) => applySc(e));
    // (Mar #30) a scale typed (%): locked, the other two the same
    if (/^ptS[XYZ]$/.test(el.id)) {
      if (state.scaleLock !== false) for (const a of "XYZ") if ($(`ptS${a}`) && $(`ptS${a}`) !== el) $(`ptS${a}`).value = el.value;
      return paneLater(el, 150, async () => {
        const w = [..."XYZ"].map((a) => +$(`ptS${a}`)?.value / 100);
        if (w.every((v) => Number.isFinite(v) && v > 0)) await scalePartTo(w, true);
      });
    }
    paneLater(el, 150, async (el) => {
      const s = setup();
      if (!s || el.value === "" || !Number.isFinite(+el.value)) return;
      const id = el.id;
      const label = el.closest("#fixturePane") ? applyFixtureField(t.doc, s, id, el.value) : el.closest("#stockPane") ? applyStockField(t.doc, s, id, el.value, null) : applyPartField(t.doc, s, id, el.value);
      if (!label) return;
      // (a burst of typing one edit: Undo takes it back whole)
      await commit({ label, typing: true });
    });
  });
  // (Mar: "using the blender sliders should live update the view on the right") a stock or
  // holding size being dragged: the stock and its holding drawn from a copy of the project with
  // it, each step (once a frame); nothing applied or planned until it is let go. Let go
  // unchanged (or cancelled): the project's own drawing back
  $("tree").addEventListener("scrubstep", (ev) => {
    const el = ev.target;
    const pane = el.closest?.("#stockPane") ? "stock" : el.closest?.("#fixturePane") ? "fixture" : null;
    if (!pane || el.value === "" || !Number.isFinite(+el.value) || !t.doc) return;
    const doc = structuredClone(t.doc);
    const s = doc.setups.find((x) => x.id === t.setup);
    if (!s) return;
    let label = null;
    try {
      label = pane === "fixture" ? applyFixtureField(doc, s, el.id, el.value) : applyStockField(doc, s, el.id, el.value, null);
    } catch {}
    if (label) window.__marcam?.previewDoc?.(doc);
  });
  $("tree").addEventListener("scrubend", (ev) => {
    if (!(ev.target.closest?.("#stockPane") || ev.target.closest?.("#fixturePane"))) return;
    window.__marcam?.previewEnd?.(!ev.detail?.changed);
  });
  // (Mar: no Apply) the operation's form applies as it is typed in, half a second after the
  // typing stops (a burst one Undo step); the toolpath planned again in the background
  // (Mar) a depth less than its neck set to the neck, said (unless it is to go right through)
  $("tree").addEventListener("change", (ev) => {
    const el = ev.target;
    if (el.name !== "stop_radius" || !el.closest?.("#opForm") || opById(t.selected)?.type !== "parting") return;
    $("neckNote")?.remove();
    t.neckNote = null;
    // (Mar: "parting operations should be allowed to go all the way through": Right through ticked,
    // the radius is not used, nothing set to the neck)
    if (el.form?.elements.through?.checked) return;
    if (el.value.trim() === "" || !(+el.value < 0.2)) return;
    t.neckNote = { id: t.selected, was: el.value };
    el.value = "0.2";
    // (shown at once: the operation may be as it was, its form not drawn again)
    (el.closest("label") || el).insertAdjacentHTML("afterend", neckNoteHtml());
  }, true);
  let opTimer = null;
  $("tree").addEventListener("input", (ev) => {
    const el = ev.target;
    if (!el.closest?.("#opForm") || !el.name || el.tagName === "SELECT" || el.type === "checkbox" || el.type === "radio" || el.type === "file") return;
    clearTimeout(opTimer);
    const id = t.selected;
    if (typedWaiting.id !== id) typedWaiting.clear();
    typedWaiting.id = id;
    typedWaiting.set(el.name, el.value);
    const later = () => {
      // (a slider paused on, still held: applied once let go)
      if (held()) return void (opTimer = setTimeout(later, 200));
      typedWaiting.clear();
      // (the form drawn again meanwhile: what was typed is in the field now there)
      const now = t.selected === id ? $("opForm")?.elements[el.name] : null;
      if (el.isConnected || (now && now.value !== now.defaultValue)) applyForm({ typing: true });
    };
    opTimer = setTimeout(later, 500);
  });
  // a spacing typed: the finish slider no longer sets it
  $("tree").addEventListener("input", (ev) => {
    if (!ev.target.matches?.("#opForm input[data-driven]") || ev.target.value === "") return;
    const el = ev.target.form.querySelector("input[data-slider]");
    if (el) delete el.dataset.moved;
  }, true);
  // a slider: what it gives said as it moves
  $("tree").addEventListener("input", (ev) => {
    const el = ev.target;
    if (!el.matches?.("#opForm input[data-slider]")) return;
    el.dataset.moved = el.value;
    const op = opById(t.selected);
    const p = op && typeOf(op.type)?.params.find((x) => x.name === el.name);
    // (what it sets: no longer as typed)
    for (const d of el.form.querySelectorAll("input[data-driven]")) d.value = d.defaultValue = "";
    if (p) sliderInfo(op, p, el);
    if (p) syncDriven(op);
  }, true);
  $("tree").addEventListener("pointerdown", (ev) => {
    if (ev.target.matches?.("#opForm input[data-slider]")) t.sliding = ev.target.name;
  });
  // (a slider held: the form is not drawn again under it, the drag was lost; drawn, and what it was dragged
  // to applied, once it is let go)
  const letGo = () => {
    if (!t.sliding && !t.renderLater) return;
    if (scrubbing($("tree"))) return;
    t.sliding = null;
    if (!t.renderLater) return;
    t.renderLater = false;
    setTimeout(render, 0);
  };
  for (const ev of ["pointerup", "pointercancel", "scrubend"]) addEventListener(ev, letGo);
  addEventListener("blur", (ev) => ev.target === window && letGo());
  // (the operation form's More: kept open or shut as the person left it)
  $("tree").addEventListener("toggle", (ev) => {
    if (ev.target.id === "opMore") t.moreOpen = ev.target.open;
    if (ev.target.id === "opAdvanced") t.advOpen = ev.target.open;
    options.onToggle(ev.target);
    if (ev.target.id === "stMore") t.stMore = ev.target.open;
    if (ev.target.id === "ptMore") t.ptMore = ev.target.open;
    if (ev.target.id === "scDims") t.scDims = ev.target.open;
  }, true);
  $("tree").addEventListener("submit", async (ev) => {
    // (the operation's form; the setup's form in the details is the setup dialog's own)
    if (ev.target.id !== "opForm") return;
    ev.preventDefault();
    clearTimeout(opTimer);
    await applyForm();
  });
  /** The operation's form written to the project (one edit; a typing burst one Undo step),
   *  when the engine takes it; else the reason shown at the form (at the field it names) and
   *  the last good plan kept. One at a time: a change made meanwhile applied after. */
  let applying = null, applyAgain = null;
  async function applyForm(opts = {}) {
    if (applying) {
      applyAgain = { ...(applyAgain || {}), ...opts };
      return applying;
    }
    applying = applyOnce(opts);
    try {
      return await applying;
    } finally {
      applying = null;
      if (applyAgain) {
        const o = applyAgain;
        applyAgain = null;
        await applyForm(o);
      }
    }
  }
  async function applyOnce(opts) {
    if (!$("opForm") || !t.selected || !opById(t.selected)) return false;
    let op;
    try {
      op = readForm();
    } catch (e) {
      // (still being typed: nothing planned, nothing said, the last plan kept; said when the
      // field is left so)
      if (e.halfTyped && opts.typing && !opts.left) return showFormError(null);
      if (t.draft && t.draft.op.id === t.selected) t.draft.refused = e.message;
      showAddWhy();
      return showFormError(e.message, opts);
    }
    const setupId = t.setup, gen = t.gen;
    const now = t.doc?.setups.find((x) => x.id === setupId);
    if (!now) return false;
    const isNew = !!(t.draft && t.draft.op.id === op.id);
    // (what is being edited now: its type may be changed again, or another operation opened,
    // while the engine checks this)
    const draft0 = t.draft, draftOp0 = t.draft?.op, retype0 = t.retype;
    if (isNew && unpicked(op)) {
      if ((t.draft.op.index_a ?? 0) !== (op.index_a ?? 0)) {
        t.draft.op.index_a = op.index_a;
        autoPick(t.draft.op);
      }
      t.draft.refused = null;
      showFormError(null);
      showAddWhy();
      return false;
    }
    if (!isNew) {
      const was = now.operations.find((o) => o.id === op.id);
      // (a number the form shows at its default, not written in the project: left unwritten)
      for (const p of typeOf(op.type)?.params || []) if (was && was[p.name] === undefined && op[p.name] === p.default) delete op[p.name];
      // nothing changed: nothing to write (nor a pending type change to drop)
      if (was && JSON.stringify(was) === JSON.stringify(op) && !t.retype) {
        showFormError(null);
        return true;
      }
    }
    // the engine parses and checks the result before it replaces the project
    if (isNew) t.applyingId = op.id;
    try {
      let result;
      // (the project edited while the engine checked: checked again on it as it is now, or that
      // edit was lost; one replaced by New, Open or an example takes nothing)
      for (let k = 0; ; k++) {
        const base = JSON.stringify(t.doc);
        const doc = structuredClone(t.doc);
        const s = doc.setups.find((x) => x.id === setupId);
        const i = s ? s.operations.findIndex((o) => o.id === op.id) : -1;
        if (!s || (isNew ? i >= 0 : i < 0)) return false;
        if (isNew) {
          s.operations.push(op);
          let outName = draft0.out;
          if (outName === "__new") {
            outName = programName(doc, [op], opTitle);
            s.outputs.push({ name: outName, title: draft0.title, operations: [] });
          }
          let file = s.outputs.find((o) => o.name === outName);
          if (!file) s.outputs.push((file = { name: programName(doc, [op], opTitle), title: draft0.title, operations: [] }));
          file.operations.push(op.id);
        } else {
          const strip = (o) => JSON.stringify({ ...o, name: undefined, color: undefined });
          t.displayOnly = strip(s.operations[i]) === strip(op);
          s.operations[i] = op;
        }
        ({ result } = await engine("checkProject", doc));
        if (gen !== t.gen) return false;
        if (k >= 5 || JSON.stringify(t.doc) === base) break;
      }
      if (result.problems.length) throw new Error(result.problems.join("; "));
      t.doc = result.project;
      if (isNew && draft0) draft0.done = true;
      if (isNew) t.addNote = null;
      // changed again meanwhile: an edit of the operation now in the project, applied next
      if (t.retype === retype0) t.retype = null;
      if (t.draft === draft0) {
        if (isNew && draft0 && draft0.op !== draftOp0 && t.selected === op.id) {
          t.retype = { op: draft0.op, from: op.type };
          applyAgain = { ...opts, ...(applyAgain || {}) };
        }
        t.draft = null;
      }
      if (!opts.keepNote) t.typeNote = null;
      if (t.picking && !opts.keepPicking && t.pick?.opId !== op.id) endPicking(false);
      const display = !!t.displayOnly;
      t.displayOnly = false;
      showFormError(null);
      await commit({ display, typing: !isNew && !!opts.typing, label: `${isNew ? "Added" : "Edited"} ${op.id}.` });
      return true;
    } catch (e) {
      t.displayOnly = false;
      const why = e.message.replace(/^project 0\.2: /, "");
      if (isNew && t.draft?.op.id === op.id) t.draft.refused = why;
      showAddWhy();
      return showFormError(why, opts);
    } finally {
      if (t.applyingId === op.id) t.applyingId = null;
    }
  }
  /** The reason a form's values are refused, shown under the form and at the field it names
   *  (`msg` null: none). */
  function showFormError(msg, opts = {}) {
    const f = $("opForm");
    for (const x of f?.querySelectorAll(".invalid") || []) x.classList.remove("invalid");
    for (const x of f?.querySelectorAll(".field-error") || []) x.remove();
    const box = $("opErrors");
    if (!box) return false;
    if (!msg || opts.quiet) {
      box.textContent = "";
      box.classList.add("hidden");
      return false;
    }
    box.textContent = msg;
    box.classList.remove("hidden");
    const named = [...(f?.elements || [])].find((x) => x.name && !x.name.startsWith("__") && new RegExp(`\\b${x.name}\\b`).test(msg));
    if (named) {
      named.classList.add("invalid");
      const note = document.createElement("div");
      note.className = "field-error error small";
      note.textContent = msg;
      (named.closest("label") || named).after(note);
    }
    return false;
  }
  state.tree.applyForm = applyForm;
  // clicks on the 3D view pick faces while picking; a drag (orbit, pan) is not a pick
  const host = $("view3d");
  let down = null;
  // (the brush: a press on the part paints, before the view's own controls see it)
  host.addEventListener("pointerdown", (ev) => {
    if (!t.picking || state.machining?.playing || ev.target !== state.three?.renderer?.domElement) return;
    const r = ev.target.getBoundingClientRect();
    if (surf.down(ev, ev.clientX - r.left, ev.clientY - r.top)) {
      ev.target.setPointerCapture?.(ev.pointerId);
      ev.stopPropagation();
      down = [ev.clientX, ev.clientY];
    }
  }, true);
  for (const kind of ["pointerup", "pointercancel", "lostpointercapture"]) host.addEventListener(kind, () => surf.up(), true);
  host.addEventListener("pointerdown", (ev) => {
    down = [ev.clientX, ev.clientY];
  });
  host.addEventListener("pointermove", (ev) => {
    if (surf.stroke) {
      const r = state.three.renderer.domElement.getBoundingClientRect();
      surf.move(ev.clientX - r.left, ev.clientY - r.top);
      return;
    }
    if (!t.picking || state.machining?.playing || ev.buttons) return;
    const r = state.three.renderer.domElement.getBoundingClientRect();
    if (surf.hover(ev.clientX - r.left, ev.clientY - r.top)) return;
    hoverAt(ev.clientX - r.left, ev.clientY - r.top);
  });
  host.addEventListener("click", (ev) => {
    if (!t.picking && !t.tabMode && !setupTabsOpen()) return;
    // (a click on the view's own buttons, its toolbar or playback controls over the 3D view, is
    // not a pick of what is under them: only a click on the view itself picks)
    if (ev.target !== state.three?.renderer?.domElement) return;
    // (playing: the picks are out of the way, a click in the view changes none)
    if (state.machining?.playing && !t.tabMode) return;
    if (down && Math.hypot(ev.clientX - down[0], ev.clientY - down[1]) > 4) return;
    const r = state.three.renderer.domElement.getBoundingClientRect();
    if (t.tabMode) return tabAt(ev.clientX - r.left, ev.clientY - r.top);
    if (!t.picking && setupTabsOpen()) return setupTabAt(ev.clientX - r.left, ev.clientY - r.top);
    // (off the part: empty space, the operation deselected)
    if (!regionAt(ev.clientX - r.left, ev.clientY - r.top)) {
      if (ev.target === state.three.renderer.domElement) deselect();
      return;
    }
    if (surf.click(ev, ev.clientX - r.left, ev.clientY - r.top)) return;
    pickAt(ev.clientX - r.left, ev.clientY - r.top);
  });

  /** (K8) The setup's Tabs pane open: a click on the part places or removes one of its tabs. */
  function setupTabsOpen() {
    return t.focus === "tabs" && !t.selected && !t.draft && kindOfSetup(setup()) === "vise";
  }

  /** (K8) A click on the part with the setup's Tabs open: a tab where it hit the part (its X
   *  and Y; the engine puts it on the part's outline at its bottom), or, within 3 mm of one
   *  placed, that one removed. */
  async function setupTabAt(px, py) {
    const v = state.three, s = setup();
    if (!v || v.failed || !s || !v.groups?.part) return null;
    const el = v.renderer.domElement;
    const ndc = new v.THREE.Vector2((px / el.clientWidth) * 2 - 1, -(py / el.clientHeight) * 2 + 1);
    const ray = new v.THREE.Raycaster();
    ray.setFromCamera(ndc, v.camera);
    const hit = ray.intersectObject(v.groups.part, true)[0];
    if (!hit) return { at: null };
    const q = [Math.round(hit.point.x * 1000) / 1000, Math.round(hit.point.y * 1000) / 1000];
    const tb = { ...(s.tabs || {}) };
    const at = [...(tb.at || [])];
    const near = at.findIndex((p) => Math.hypot(p[0] - q[0], p[1] - q[1]) < 3);
    if (near >= 0) at.splice(near, 1);
    else at.push(q);
    if (at.length) tb.at = at;
    else delete tb.at;
    if (Object.keys(tb).length) s.tabs = tb;
    else delete s.tabs;
    await commit({ label: near >= 0 ? "Removed a tab." : "Placed a tab." });
    return { at: q, removed: near >= 0, n: at.length };
  }

  /** (K8) A field of the setup's Tabs pane applied: its label, or null (not a number). */
  function applyTabsField(s, id, value) {
    const key = { tbCount: "count", tbWidth: "width", tbHeight: "height" }[id];
    if (!key) return null;
    const tb = { ...(s.tabs || {}) };
    const v = String(value).trim();
    if (v === "") delete tb[key];
    else {
      const n = +v;
      if (!Number.isFinite(n) || n < 0) return null;
      if (key === "count") {
        if (Math.round(n)) tb.count = Math.round(n);
        else delete tb.count;
      } else if (n > 0) tb[key] = n;
      else return null;
    }
    if (Object.keys(tb).length) s.tabs = tb;
    else delete s.tabs;
    return "Changed the setup's tabs.";
  }

  /** A closed outline's length, and the fraction of the way round it nearest `q` (and how
   *  far `q` is from it). */
  function outlineFraction(path, q) {
    const n = path.length;
    let total = 0, best = Infinity, at = 0;
    for (let i = 0; i < n; i++) {
      const a = path[i], b = path[(i + 1) % n];
      const dx = b[0] - a[0], dy = b[1] - a[1], l2 = dx * dx + dy * dy, l = Math.sqrt(l2);
      const u = l2 > 0 ? Math.max(0, Math.min(1, ((q[0] - a[0]) * dx + (q[1] - a[1]) * dy) / l2)) : 0;
      const d = Math.hypot(a[0] + dx * u - q[0], a[1] + dy * u - q[1]);
      if (d < best) {
        best = d;
        at = total + u * l;
      }
      total += l;
    }
    return { f: total > 0 ? at / total : 0, total, dist: best };
  }

  /** Tabs placed by hand: the click's point on the cut's top (a horizontal plane) to the
   *  nearest place on the operation's outline; a tab there within 3 mm is removed, else one is
   *  added (kept as a fraction of the way round the outline as written). */
  async function tabAt(px, py) {
    const v = state.three;
    const op = setup()?.operations.find((o) => o.id === t.selected);
    if (!v || v.failed || op?.type !== "contour") return null;
    const path = op.regions?.length ? op.regions[0].path : op.path;
    if (!path || path.length < 3) return null;
    const el = v.renderer.domElement;
    const ndc = new v.THREE.Vector2((px / el.clientWidth) * 2 - 1, -(py / el.clientHeight) * 2 + 1);
    const ray = new v.THREE.Raycaster();
    ray.setFromCamera(ndc, v.camera);
    const sb = state.job?.stock_box || (setup()?.stock?.shape === "box" ? setup().stock : null);
    const z = op.top ?? sb?.max?.[2] ?? 0;
    const hit = new v.THREE.Vector3();
    if (!ray.ray.intersectPlane(new v.THREE.Plane(new v.THREE.Vector3(0, 0, 1), -z), hit)) return null;
    const { f, total, dist } = outlineFraction(path, [hit.x, hit.y]);
    // too far from the outline: not a tab
    if (dist > Math.max(5, 2 * (op.tab_width || 4))) {
      t.tabNote = "not on the outline";
      renderEditor();
      return { f: null };
    }
    const tabs = [...(op.tab_at || [])];
    const near = tabs.findIndex((g) => Math.min(Math.abs(g - f), 1 - Math.abs(g - f)) * total < 3);
    if (near >= 0) tabs.splice(near, 1);
    else tabs.push(Math.round(f * 1e5) / 1e5);
    if (tabs.length) op.tab_at = tabs.sort((a, b) => a - b);
    else delete op.tab_at;
    await commit({ label: `Changed the tabs of ${op.id}.` });
    return { f, removed: near >= 0, tabs: op.tab_at || [] };
  }

  /** A new project: stop picking without writing anything, drop the face regions and the
   *  pick highlight, and forget the selection and any unsaved new operation. */
  function reset() {
    dropOverlay();
    wcs.reset();
    const v = state.three;
    dropPickMesh();
    if (v && !v.failed) window.__marcam.legacyLayers?.();
    Object.assign(t, { doc: null, problems: [], setup: null, selected: null, picking: false, pickedChanged: false, regions: null, pick: null, draft: null, retype: null, typeNote: null, edited: null, upgraded: false, adding: null, addNote: null, lastDraft: null, expScope: null, packNaming: null, gen: t.gen + 1 });
    detected.clear();
    detectedLine.clear();
    detectWant = null;
    setTree("");
  }

  /** Each operation's badge: planned, waiting to be planned again, being planned, or failed
   *  (from the app's opState; in place, nothing else redrawn). */
  const STATE_BADGES = {
    planned: ["✓", "Planned: the toolpath and time shown are this operation's as it is (click to pause it)"],
    pending: ["•", "Changed: it is planned again in a moment (click to pause it)"],
    planning: ["", "Being planned"],
    error: ["⚠", "Not planned: see the message"],
    empty: ["⚠", "Planned, but it cuts nothing: no move in its area (what it was picked on, or its ranges, may miss the part)"],
    // (Mar: a click on the badge pauses the operation; its picks and settings then plan nothing)
    paused: ["", "Paused: not planned while you pick and set it; click to resume (plans it)"],
    unpacked: ["–", "Not in the export pack shown (in another one): not planned in this pack"],
    held: ["•", "Waiting: an operation before it is paused (this one may cut the stock it leaves); click to pause this one too"],
  };
  function renderStates() {
    if (!t.doc) return;
    renderExportStates();
    const s = setup();
    const of = window.__marcam?.opState;
    if (!s || !of) return;
    // (Mar: "a real progress wheel") being planned: a ring filled as far as the plan has got
    // (operation i of n, and angle k of m in indexed roughing); turning where that is unknown
    const pr = window.__marcam?.planProgress;
    for (const el of document.querySelectorAll("#tree .op-state")) {
      const st = of(s.id, el.dataset.stateFor);
      const [mark, title] = STATE_BADGES[st] || ["", ""];
      // (Mar: "the plan generation circles all progress at the same time": each its own) the engine
      // names the operation it is at: that one filled as far as it has got, those after it empty;
      // without the name (a plan not streamed), the whole plan's share, as before
      const mine = st === "planning" && !!pr?.named;
      const f = !pr ? null : !mine ? pr.f : pr.op === el.dataset.stateFor ? pr.opF : 0;
      const pending = mine && pr.op !== el.dataset.stateFor;
      if (st === "planning") {
        const known = f != null;
        el.classList.toggle("spin", !known);
        el.style.setProperty("--p", known ? f.toFixed(3) : "0.25");
        const label = `${pending ? "Waiting to be planned" : known ? `${title}: ${Math.round(f * 100)}%` : title} (click to pause it)`;
        if (el.title !== label) {
          el.title = label;
          el.setAttribute("aria-label", label);
        }
      }
      if (el.dataset.state === st) continue;
      el.dataset.state = st;
      el.className = `op-state ${st}${st === "planning" && f == null ? " spin" : ""}`;
      el.textContent = mark;
      if (st !== "planning") {
        el.title = title;
        el.setAttribute("aria-label", title);
      }
    }
  }

  /** An edit from outside the tree (the 3D view's handles): `fn` changes the project and
   *  says what it did (the Undo label), or returns null for nothing. */
  async function edit(fn) {
    if (!t.doc) return;
    const label = fn(t.doc);
    if (label) await commit({ label });
  }
  /** The operation selected, with what its handles in the view need: its tool's diameter, the
   *  stock's radius (null: none). */
  function opInfo() {
    const op = t.selected && opById(t.selected);
    const s = op && setup();
    if (!s || isBox(s)) return null;
    const tool = (t.doc.tools || []).find((x) => x.number === op.tool);
    const st = s.stock?.shape === "from_previous" ? null : s.stock;
    const radius = (st && stockRadius(st)) || state.three?.bounds?.R;
    return radius ? { op, diameter: (tool && toolInfo(tool).diameter) || 0, radius } : null;
  }
  /** (the range handles, rangegizmo.js) The operation selected, the limits it has that handles
   *  set, the setup's kind, the bar's radius and the A a 3+1 operation is turned to; null when
   *  it has none. */
  function rangeInfo() {
    const op = t.selected && opById(t.selected);
    const s = op && setup();
    const ty = s && typeOf(op.type);
    if (!ty) return null;
    // (a parting's own handles: partgizmo.js)
    if (op.type === "parting") return null;
    const names = new Set(ty.params.map((p) => p.name));
    // (a depth is a limit below a top, or a face's below the stock's top; a deburr's is how far
    // below the edge its tip goes)
    // (a facing of a picked face: its outline bounds it, no X and Y area to drag)
    const picked = op.type === "face" && ((Array.isArray(op.paths) && op.paths.length) || (Array.isArray(op.regions) && op.regions.length));
    const keys = RANGE_KEYS.filter((k) => names.has(k) && (k !== "depth" || names.has("top") || op.type === "face") && (k !== "max_depth" || names.has("top")) && !(picked && (k === "x_range" || k === "y_range")));
    if (!keys.length) return null;
    const box = isBox(s);
    const st = s.stock?.shape === "from_previous" ? null : s.stock;
    const radius = box ? 0 : (st && stockRadius(st)) || state.three?.bounds?.R || 0;
    const index = box ? 0 : Array.isArray(op.indexes) && op.indexes.length ? op.indexes[0] : op.index_a || 0;
    // (a limit reset to its full range: its default, else nothing typed where it may be left out)
    const params = Object.fromEntries(ty.params.filter((p) => keys.includes(p.name)).map((p) => [p.name, { default: p.default, required: !!p.required }]));
    // (a facing's area unset is the stock's, not the part's)
    // (a probe feature's top: its own Z handle, probegizmo.js)
    return { op, keys, ownTop: op.type === "probe_feature", box, radius, index, indexed: names.has("index_a") || names.has("indexes"), params, area: op.type === "face" ? "stock" : "part" };
  }
  /** An OpenSCAD part's text, variables and render, for its fields; null for another part. */
  function scadInfo(file) {
    const pr = window.__marcam.project;
    const scad = pr?.scadOf?.(file);
    return scad ? { scad, values: pr.scadValues(file), run: pr.scadState(file) } : null;
  }
  /** A variable's field changed: the part made again (nothing on a value half typed). */
  function applyScad(el) {
    const box = el.closest("#scadFields");
    const info = box && scadInfo(box.dataset.file);
    const p = info?.scad.params[+el.dataset.scad];
    if (!p) return;
    const v = p.options ? p.options[+el.value]?.value
      : p.type === "boolean" ? el.checked
      : parseField(p, Array.isArray(p.initial) ? [...box.querySelectorAll(`[data-scad="${el.dataset.scad}"]`)].map((e) => e.value) : el.value);
    el.classList.toggle("bad", v === undefined);
    if (v === undefined) return;
    if (JSON.stringify(v) === JSON.stringify(info.values[p.name] ?? p.initial)) return;
    window.__marcam.project.setScad(box.dataset.file, p.name, v);
  }
  /** A SolidCraft part's design, values and build, for its fields; null for another part. */
  function scInfo(file) {
    const pr = window.__marcam.project;
    const sc = pr?.scOf?.(file);
    if (!sc) return null;
    return { sc, asked: pr.scAsked(file), run: pr.scState(file), dimsOpen: !!t.scDims, shown: scMod.shown, changed: scMod.changedValues };
  }
  /** A parameter's field changed: the part built again (an expression as typed: SolidCraft says
   *  whether it can be built). */
  function applySc(el) {
    const box = el.closest("#scFields");
    const info = box && scInfo(box.dataset.file);
    const p = info?.sc.params[+el.dataset.sc];
    if (!p) return;
    const v = el.value.trim();
    if (!v && p.kind !== "text") return;
    if (v === scMod.shown(p, info.asked.values)) return;
    window.__marcam.project.setSc(box.dataset.file, { name: p.name, value: v });
  }
  function applyScConfig(el) {
    const box = el.closest("#scFields");
    if (box) window.__marcam.project.setSc(box.dataset.file, { configuration: el.value || null });
  }
  /** The build begun, done or failed: its line and fields' marks, the fields left alone. */
  function scState() {
    const box = $("scFields"), line = $("scStatus");
    const info = box && scInfo(box.dataset.file);
    if (!info || !line) return;
    line.innerHTML = scStatus(info, esc);
    const bad = info.run?.detail?.parameter;
    for (const el of box.querySelectorAll("[data-sc]")) el.classList.toggle("bad", !!bad && info.sc.params[+el.dataset.sc]?.name === bad);
    // (done: the fields show the values as built; the edited mark follows)
    if (!info.run) refresh?.();
  }
  /** The render begun, done or failed: its line in the Part pane, the fields left alone. */
  function scadState() {
    const box = $("scadFields"), line = $("scadStatus");
    const info = box && scadInfo(box.dataset.file);
    if (info && line) line.innerHTML = scadStatus(info, esc);
  }
  // (a finish profile saved or removed: the app tells the tree here. It told an object without it,
  // and a slider whose profile was asked before the grades were saved kept the estimates)
  return { profilesChanged: () => state.tree.profilesChanged(), detecting: () => t.detecting, detectedAhead: () => !nextAhead(), scadState, scState, opInfo, rangeInfo, refresh, pickAt, tabAt, pickSimilar, reset, renderEyes, renderStates, changeType, moveOp, nudge, exportsLanded, edit, state: t };
}
