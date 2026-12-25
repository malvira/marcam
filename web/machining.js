// Solid machining simulation: the stock as a closed solid that the tool cuts as the job plays.
// The engine (WebAssembly, in the worker) keeps the stock heightmap and the cut-by-operation
// tags; this module plays it back, updates the GPU buffers in place for the rows that changed,
// and colours each cut surface by the operation that cut it. Rotary setups play on a bar
// (rows = X cells, A turns the work); 3-axis (vise) setups on a block (rows = Y cells, the
// tool moves in XYZ).

import { blockSolid, heightmapSolid, stockObject, STOCK_LEFT, WALL_BAND } from "./meshes.js";
import { GpuStock } from "./gpu/gpusim.js";
import { ExactStock, FINISH_BINS, FINISH_COLORS, FINISH_UNCUT, FINISH_UNCUT_COLOR } from "./gpu/exact.js";
import { ExactMesh } from "./gpu/exactmesh.js";
import { SurfaceBake, bakeOn } from "./gpu/bake.js";
import { CpuTail, poolSize, tailOpts } from "./gpu/exacttail.js";
import { colorNum, colorRgb, overcut } from "./colors.js";

/** A mesh's buffers put on the GPU now, by drawing it once into a 1 x 1 target (nothing of it is seen), so that the
 *  frame it first shows in is not the one that uploads it: tens of MB at the playback's start were a 60 to 80 ms task
 *  (perf.mjs, knob and plate at x10). Its program first built (with the view's lights) without stopping the page. */
async function warmUp(v, mesh, alive = () => true) {
  const r = v.renderer, material = mesh.material;
  // (once for each material: its program is its own, and one that never says it is built, a lost context, is waited for 2 s)
  material.userData.warmProgram ||= Promise.race([r.compileAsync(mesh, v.camera, v.scene).catch(() => {}), new Promise((z) => setTimeout(z, 2000))]);
  await material.userData.warmProgram;
  if (!alive()) return;
  v.warmTarget ||= new v.THREE.WebGLRenderTarget(1, 1);
  const target = r.getRenderTarget(), culled = mesh.frustumCulled;
  mesh.frustumCulled = false;
  try {
    r.setRenderTarget(v.warmTarget);
    r.render(mesh, v.camera);
  } finally {
    r.setRenderTarget(target);
    mesh.frustumCulled = culled;
  }
}

const PALETTE = ["#3b82f6", "#f59e0b", "#10b981", "#ef4444", "#a855f7", "#14b8a6", "#e11d48", "#84cc16"];
// stock not cut yet: the stock's tint (distinct from cuts and from the part)
// (View > Colours: the uncut stock's colour)
const uncut = () => colorRgb("uncut") || STOCK_LEFT;

// (the worker decodes the engine's base64 into bytes; text still decodes here)
const b64ToBytes = (s) => (typeof s === "string" ? Uint8Array.from(atob(s), (c) => c.charCodeAt(0)) : s);
const f32 = (s) => {
  if (s instanceof Float32Array) return s;
  const b = b64ToBytes(s);
  return new Float32Array(b.buffer, b.byteOffset, b.byteLength / 4);
};
const u16 = (s) => {
  if (s instanceof Uint16Array) return s;
  const b = b64ToBytes(s);
  return new Uint16Array(b.buffer, b.byteOffset, b.byteLength / 2);
};
const hexToRgb = (h) => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16) / 255);

// The 3D display shows the engine grid every k cells (each display cell the deepest cut of
// its block) when the grid is large: at most DISPLAY_MAX cells at rest, PLAY_MAX while playing
// (it refines again on pause).
const DISPLAY_MAX = 1_000_000;
const PLAY_MAX = 250_000;

export function setupMachining({ engine, engineOn, getThree, $, state, readJob, setStatus, showError, libraries, simOpts, confirmSimRes, simGpu, showBackend, simLock, machineArg, simMeshOf }) {
  const m = {
    open: false,
    session: null, // sim_open result (+ decoded arrays)
    r: null, // Float32Array radii, or block tops for 3-axis (mirror of the engine stock)
    xyz: false,
    op: null, // Uint16Array cut-by tags
    pos: 0,
    playing: false,
    busy: false,
    target: 0,
    last: 0,
    colors: {}, // tag -> [r, g, b]
    hiddenTags: new Set(), // operations hidden in the tree (view only): cuts in grey, no tool
  };
  state.machining = m;
  // bumped by reset(): an open() still waiting on the engine then drops its result
  let epoch = 0;

  /** Dispose an object tree's geometries and materials. */
  const disposeTree = (o) =>
    o.traverse((c) => {
      // (the part's and the outline's copies share the main view's geometry; the exact stock is
      // its own: see dropExact)
      if (c.userData.shared || c.userData.borrowed || c.userData.exactStock) return;
      c.geometry?.dispose();
      for (const mat of [].concat(c.material || [])) mat.dispose();
    });

  // ---- the playback's controls: speed in machine time (×1 to ×1000, a log slider), the
  // stock toggle; both remembered
  const remember = (k, v) => {
    try {
      localStorage.setItem(k, String(v));
    } catch {}
  };
  const recall = (k) => {
    try {
      return localStorage.getItem(k);
    } catch {
      return null;
    }
  };
  const speedFactor = () => Math.pow(10, Math.max(0, Math.min(3, +$("simSpeed").value || 0)));
  function showSpeed() {
    const f = speedFactor();
    $("simSpeedLabel").textContent = `×${f < 10 ? f.toFixed(1).replace(/\.0$/, "") : Math.round(f)}`;
  }
  {
    const sp = recall("marcam.playSpeed");
    if (sp !== null && Number.isFinite(+sp)) $("simSpeed").value = sp;
    showSpeed();
  }

  // ---- what the viewer shows (Mar: "way too busy"): a row of toggles in the 3D view's
  // corner, each with a key, remembered. View only: nothing is planned or simulated again
  // for them, except the stock, which shows the background simulation's result (and runs
  // it if there is none yet).
  // (leftLo, leftHi: the material-left colour bar's extents, mm)
  const VIEW_DEFAULT = { part: true, stock: false, left: false, finish: false, leftLo: 0, leftHi: 0.5, leftFin: 100, paths: "all", rapids: false, tool: true, only: false, chuck: false, tailstock: false, outline: true };
  /** The stock shown: its toggle; (Mar's carry-through) or, in a setup with no model (a cut
   *  piece carried in), the part's toggle: the piece is the part there. */
  const stockOn = () => {
    // (Mar: the material left on the part, its own toggle: the stock shown, coloured by it)
    if (view.stock || view.left || view.finish) return true;
    if (!view.part) return false;
    const t = state.tree;
    const s = t?.doc?.setups?.find((x) => x.id === t.setup);
    return !!s && !s.part?.length;
  };
  /** The part's own screen (its handles to move it): the part shown there, never the
   *  simulated stock over it (the stock of where the part was, hiding the one being moved). */
  /** An object's own id for keys (made on first asking). */
  const idOf = (o) => (o ? (o.__id ||= Math.random()) : 0);
  const partScreen = () => state.tree?.focus === "part" && !state.tree?.selected;
  // (Mar, 2026-12-11) planning and the simulation (the playback's controls open) each keep their
  // own toggles: planning shows the part with its toolpaths, the simulation the simulated stock
  // left with no toolpaths; switching brings back each one's toggles as it was left. Each set
  // remembered in this browser; the material-left bar's extents shared by both.
  const VIEW_KEYS = { plan: "marcam.view.plan", sim: "marcam.view.sim" };
  const MODE_DEFAULT = { plan: { ...VIEW_DEFAULT }, sim: { ...VIEW_DEFAULT, part: false, stock: true, paths: "off", outline: false } };
  const loadSet = (mode) => {
    const v = { ...MODE_DEFAULT[mode] };
    try {
      const saved = JSON.parse(recall(VIEW_KEYS[mode]) || "null");
      if (saved && typeof saved === "object") for (const k of Object.keys(VIEW_DEFAULT)) if (k in saved && typeof saved[k] === typeof VIEW_DEFAULT[k]) v[k] = saved[k];
    } catch {}
    if (!["all", "playhead", "off"].includes(v.paths)) v.paths = MODE_DEFAULT[mode].paths;
    if (!(v.leftHi > v.leftLo && v.leftLo >= 0 && v.leftHi <= 10)) [v.leftLo, v.leftHi] = [VIEW_DEFAULT.leftLo, VIEW_DEFAULT.leftHi];
    // (the Resolution slider: percent of the view's pixels along a side, 20 to 100, in steps of 5)
    v.leftFin = v.leftFin >= 20 && v.leftFin <= 100 ? Math.round(v.leftFin / 5) * 5 : 100;
    // (Only hides every other operation's path: a view of the moment, never brought back from
    // an earlier visit)
    v.only = false;
    return v;
  };
  const viewSets = { plan: loadSet("plan"), sim: loadSet("sim") };
  let viewMode = "plan";
  const view = { ...viewSets.plan };
  m.view = view;
  /** The shown toggles remembered as this mode's (the colour bar's extents for both). */
  const saveView = () => {
    viewSets[viewMode] = { ...view };
    remember(VIEW_KEYS[viewMode], JSON.stringify(view));
    const other = viewMode === "plan" ? "sim" : "plan";
    const shared = ["leftLo", "leftHi", "leftFin"];
    if (shared.some((k) => viewSets[other][k] !== view[k])) {
      Object.assign(viewSets[other], Object.fromEntries(shared.map((k) => [k, view[k]])));
      remember(VIEW_KEYS[other], JSON.stringify(viewSets[other]));
    }
  };
  /** Planning or the simulation: the toggles that mode had when it was left (view only:
   *  nothing planned; the camera stays). Callers lay the layers out after. */
  function setViewMode(mode) {
    if (mode === viewMode) return;
    viewSets[viewMode] = { ...view };
    viewMode = mode;
    const stockWas = stockOn();
    Object.assign(view, viewSets[mode], { only: false });
    m.viewMode = mode;
    syncInputs();
    if (stockOn() !== stockWas || view.left || view.finish) m.finalKey = null;
    if (stockOn() && !state.sim && mode === "plan") window.__marcam.statsInBackground?.();
  }
  m.viewMode = viewMode;
  (window.__marcam ||= {}).viewMode = () => viewMode;
  // (the older switches stay as the state the rest of the app reads)
  const syncInputs = () => {
    $("showPart").checked = view.part;
    $("simStock").checked = view.stock;
    $("showRapids").checked = view.rapids;
    $("showStock").checked = view.outline;
  };
  syncInputs();
  const TOGGLES = [
    { k: "part", key: "p", title: "Part", svg: '<path d="M4 7l6-3 6 3v7l-6 3-6-3z M4 7l6 3 6-3 M10 10v7"/>' },
    { k: "stock", key: "s", title: "Simulated stock (the background simulation's result; while playing, simulated along)", svg: '<path d="M3 8h14v8H3z M3 8l2-3h10l2 3 M7 8v3h6V8"/>' },
    // (Mar: "the material left view is useful. But there doesn't seem to be a way to trigger it")
    { k: "left", key: "m", title: "Material left on the part (the stock coloured by how much is left over the part, 0 to 0.5 mm)", svg: '<path d="M3 15h14 M3 15c2-6 4-9 7-9s5 3 7 9" /><path d="M6 15v-3 M10 15v-6 M14 15v-3" stroke-dasharray="1 1.5"/>' },
    // (Mar, 2026-12-17: "a surface roughness estimate similar to material left ... the expected surface
    // finish based on the actual tool paths")
    { k: "finish", key: "f", title: "Surface finish (the stock coloured by the scallop the toolpaths leave between passes)", svg: '<path d="M2 14c1-3 2-3 3 0s2 3 3 0 2-3 3 0 2 3 3 0 2-3 3 0" /><path d="M2 17h16"/>' },
    // (Mar) the stock the setup starts with (see-through, its edges; a carried piece too): on or off
    { k: "outline", key: "b", title: "The stock as the setup starts with it (its outline)", svg: '<path d="M3 6h14v9H3z" stroke-dasharray="2 1.5"/>' },
    { k: "paths", key: "t", title: "Toolpaths: all, up to the playhead, or off", svg: '<path d="M3 15l3-9 3 9 3-9 3 9 2-6"/>' },
    { k: "rapids", key: "r", title: "Rapid moves", svg: '<path d="M3 10h9 M3 10h1 M6 10h2 M10 10h2 M12 6l5 4-5 4" stroke-dasharray="2 2"/>' },
    { k: "tool", key: "c", title: "The tool (during playback)", svg: '<path d="M8 2h4v8H8z M9 10h2v6l-1 2-1-2z"/>' },
    { k: "only", key: "o", title: "Only the selected operation's toolpath (others dimmed when off)", svg: '<circle cx="10" cy="10" r="6"/><circle cx="10" cy="10" r="2"/>' },
    // (Mar) the 4th axis's holding: off by default, shown on a 4th-axis setup only
    { k: "chuck", key: "k", title: "The chuck (4th axis)", rotary: true, svg: '<path d="M3 4h6v12H3z M9 6h4v2H9z M9 12h4v2H9z M13 9h4v2h-4z"/>' },
    { k: "tailstock", key: "l", title: "The tailstock (4th axis, when the setup has one)", rotary: true, tail: true, svg: '<path d="M17 6v8h-6l-4-4 4-4z M3 10h4"/>' },
  ];
  (window.__marcam ||= {}).renderViewToggles = () => renderToggles();
  window.__marcam.setLeftRange = (lo, hi) => setLeftRange(lo, hi);
  /** (Mar: "the material left view needs a color bar showing what the colors mean. there
   *  should be a way to adjust the extents if necessary") A small bar in the view's corner while
   *  Material left is on: the ramp, its ends' values (mm) to click and type, a reset. */
  function renderLeftBar() {
    const host = $("view3d");
    if (!host) return;
    let bar = $("leftBar");
    if (!view.left) {
      bar?.classList.add("hidden");
      return;
    }
    if (!bar) {
      bar = document.createElement("div");
      bar.id = "leftBar";
      bar.className = "left-bar";
      bar.setAttribute("role", "group");
      bar.setAttribute("aria-label", "Material left: what the colours mean");
      host.appendChild(bar);
      // (the resolution slider: the value shown as it is dragged; applied as it is let go)
      bar.addEventListener("input", (ev) => {
        const el = ev.target.closest("input[data-lb=res]");
        if (!el) return;
        el.nextElementSibling.textContent = `${el.value}%`;
      });
      bar.addEventListener("change", (ev) => {
        const el = ev.target.closest("input[data-lb=res]");
        if (!el) return;
        setRes(+el.value);
        // (the shortcuts (M, S, P, Space) are not taken by a slider that keeps the focus after a drag; moved with the
        // arrow keys it keeps it, each step a change)
        if (bar.dataset.ptr) el.blur();
      });
      bar.addEventListener("pointerdown", () => (bar.dataset.ptr = "1"), true);
      bar.addEventListener("keydown", () => delete bar.dataset.ptr, true);
      bar.addEventListener("click", (ev) => {
        const el = ev.target.closest("[data-lb]");
        if (!el) return;
        if (el.dataset.lb === "res") return;
        if (el.dataset.lb === "reset") return setLeftRange(VIEW_DEFAULT.leftLo, VIEW_DEFAULT.leftHi);
        if (el.tagName === "INPUT") return;
        // its value typed in place: Enter sets it, Escape (or leaving it) puts it back
        const which = el.dataset.lb;
        const inp = document.createElement("input");
        inp.type = "number";
        inp.step = "0.01";
        inp.dataset.lb = which;
        inp.className = "lb-edit";
        inp.value = String(which === "hi" ? view.leftHi : view.leftLo);
        inp.setAttribute("aria-label", which === "hi" ? "Material left: the value shown red, mm" : "Material left: the value shown blue, mm");
        el.replaceWith(inp);
        inp.focus();
        inp.select();
        const done = (ok) => {
          if (inp.dataset.done) return;
          inp.dataset.done = "1";
          const v = +inp.value;
          if (ok && Number.isFinite(v)) {
            const lo = which === "lo" ? v : view.leftLo, hi = which === "hi" ? v : view.leftHi;
            // (0 to 10 mm: how far the part is looked for)
            if (hi > lo && lo >= 0 && hi <= 10) return setLeftRange(lo, hi);
          }
          renderLeftBar();
        };
        inp.addEventListener("keydown", (k) => {
          if (k.key === "Enter") done(true);
          else if (k.key === "Escape") done(false);
          k.stopPropagation();
        });
        inp.addEventListener("blur", () => done(false));
      });
    }
    bar.classList.remove("hidden");
    const f = (x) => (Math.abs(x) >= 10 ? x.toFixed(1) : +x.toFixed(3)).toString();
    const lo = view.leftLo, hi = view.leftHi;
    const mid = [0.75, 0.5, 0.25].map((t) => f(lo + t * (hi - lo)));
    const tip = `Material left on the part: blue ${f(lo)} mm or less, red ${f(hi)} mm or more; fuchsia: overcut, inside the part. Click a value at an end to type another.`;
    bar.title = tip;
    bar.innerHTML = `<span class="lb-unit">mm</span>
      <span class="lb-val lb-end" data-lb="hi" title="The value shown red (mm): click to type another">${f(hi)}</span>
      <div class="lb-body"><div class="lb-ramp"></div><div class="lb-ticks">${mid.map((x) => `<span>${x}</span>`).join("")}</div></div>
      <span class="lb-val lb-end" data-lb="lo" title="The value shown blue (mm): click to type another">${f(lo)}</span>
      <span class="lb-over" title="Overcut: the stock is inside the part (more than ${overcut.mm} mm), whatever the extents"><i></i>Overcut</span>
      <button type="button" class="lb-reset" data-lb="reset" title="Back to 0 to 0.5 mm" aria-label="Material left: extents back to 0 to 0.5 mm">↺</button>
      ${resRow()}`;
    // (the surface bake's ring is the bar's child: put back)
    bakeWheel();
  }
  /** The resolution slider's row (Material left's picture at rest: the share of the view's pixels
   *  along a side that is cast). */
  function resRow() {
    const v = view.leftFin;
    return `<label class="lb-res" title="The picture's resolution (the share of the view's pixels along a side that is cast; 100%: every pixel, exact). Lower settles quicker, but the picture is blocky and a thin leftover or gouge narrower than a pixel can be missed."><span>Resolution</span><input type="range" data-lb="res" min="20" max="100" step="5" value="${v}" aria-label="Material left: picture resolution, percent"><output>${v}%</output></label>`;
  }
  function setRes(pct) {
    view.leftFin = Math.max(20, Math.min(100, Math.round(pct)));
    saveView();
    applyRes();
    window.__marcam.kickView?.();
  }
  /** The exact stock told the resolution (a fraction): only with Material left on, in planning. */
  function applyRes() {
    m.exact?.setRes(view.left && !m.expanded ? view.leftFin / 100 : 1);
  }
  window.__marcam.setMatleftRes = (fin) => {
    view.leftFin = Math.max(20, Math.min(100, Math.round(fin)));
    saveView();
    applyRes();
    renderLeftBar();
    window.__marcam.kickView?.();
  };
  /** The colour bar's extents set (remembered with the view's toggles): the stock coloured
   *  again at once, nothing planned or simulated. */
  function setLeftRange(lo, hi) {
    view.leftLo = lo;
    view.leftHi = hi;
    saveView();
    m.finalKey = null;
    renderLeftBar();
    applyLayers();
    window.__marcam.kickView?.();
    syncFrame();
  }

  /** (Mar, 2026-12-17) The surface finish's legend while it is on: the scallop's bins (the finish
   *  test's grades 5, 4 and 3 are the first three), uncut and overcut. At rest only: playing, the
   *  stock is in the operations' colours. */
  function renderFinishBar() {
    const host = $("view3d");
    if (!host) return;
    let bar = $("finishBar");
    if (!view.finish || m.expanded) {
      bar?.classList.add("hidden");
      return;
    }
    if (!bar) {
      bar = document.createElement("div");
      bar.id = "finishBar";
      bar.className = "left-bar finish-bar";
      bar.setAttribute("role", "group");
      bar.setAttribute("aria-label", "Surface finish: what the colours mean");
      const f = (x) => x.toFixed(3);
      const rows = FINISH_COLORS.map((c, i) => [c, i < FINISH_BINS.length ? `≤ ${f(FINISH_BINS[i])}` : `> ${f(FINISH_BINS[FINISH_BINS.length - 1])}`]).reverse();
      bar.title = `Surface finish: the scallop (a cusp's height over the higher valley beside it) the toolpaths leave between passes, from the simulated stock; Ra is about a quarter of it. Uncut: more than ${FINISH_UNCUT} mm left in the valley under it. Fuchsia: overcut, inside the part.`;
      bar.innerHTML = `<span class="lb-unit">Scallop, mm</span>` +
        rows.map(([c, t]) => `<span class="fb-row"><i style="background:${c}"></i>${t}</span>`).join("") +
        `<span class="fb-row"><i style="background:${FINISH_UNCUT_COLOR}"></i>Uncut</span>` +
        `<span class="lb-over" title="Overcut: the stock is inside the part (more than ${overcut.mm} mm)"><i></i>Overcut</span>` +
        `<span class="fb-wait">waiting for the sharp view…</span>`;
      host.appendChild(bar);
    }
    bar.classList.remove("hidden");
    finishWaiting();
    bakeWheel();
  }
  /** The legend says it is waiting while the sharp view is not shown, while there is no finish picture of
   *  this cut (the material-left colours stand in for it: the cast's, not the scallops'), and at rest while
   *  the finish for this picture is made (an older one of the same cut, or the last view's, held meanwhile).
   *  Not while the view moves and its last finish picture is carried over. */
  function finishWaiting() {
    // (a finish program that did not link says so in the waiting line's place, not waiting for ever; in the
    // playback (expanded) Finish is off and the legend hidden: whatever is set here is not seen)
    const w = $("finishBar")?.querySelector(".fb-wait");
    const failed = !!m.exact?.finishFailed;
    if (w && w.dataset.failed !== String(failed)) {
      w.dataset.failed = String(failed);
      w.textContent = failed ? "finish view unavailable" : "waiting for the sharp view…";
    }
    // (the surface bake drawn, gpu/bake.js: the stock in the legend's colours, not waiting)
    // (nor while the finish's bake is made: the stock plain, the ring beside the legend)
    $("finishBar")?.classList.toggle("waiting", !bakeShown() && !(view.finish && bakePlain()) && (!m.exact?.quad.visible || (view.finish && (!m.exact.finishShown || (m.exact.complete && !m.exact.finishCurrent)))));
  }

  /** (Mar, 2026-12-25, of the surface bake's first colours: "id rather see nothing but have an indication that
   *  something was generating in the background. like a progress wheel") A ring beside the colour bar (Material
   *  left's, or the finish's legend) while the surface bake (gpu/bake.js) of what that view shows is being made: the
   *  simulation's ring's look, filling with the bake's progress, turning while there is none to tell. Gone once all
   *  of it is there to draw, when it failed, and with the bar itself (the view turned off, the playback); never
   *  shown for a bake already made. It is the bar's child, placed outside it: nothing in the view moves for it.
   *  `bake`: the bake as the view's step has it (null: none wanted); none given: as it was last told. */
  function bakeWheel(bake) {
    if (bake !== undefined) m.wheelBake = bake;
    const b = m.wheelBake;
    const fin = !!view.finish;
    const bar = fin ? $("finishBar") : $("leftBar");
    let el = $("bakeRing");
    const f = b && b === m.bake && !m.expanded && (view.left || fin) && bar && !bar.classList.contains("hidden") ? b.progress(fin) : 1;
    if (f >= 1) {
      m.wheel = null;
      el?.classList.add("hidden");
      return;
    }
    // (looked at again while it is not made: the view is not drawn while the bake waits on the stock's mesh's
    // workers, nor once all is still)
    m.wheelTick ||= setTimeout(() => {
      m.wheelTick = 0;
      bakeWheel();
    }, 250);
    const now = performance.now();
    // (never going back while it is the same bake's, of the same view)
    if (!m.wheel || m.wheel.bake !== b || m.wheel.fin !== fin) m.wheel = { bake: b, fin, at: now, f: 0 };
    const w = m.wheel;
    w.f = Math.max(w.f, f);
    // (shown once it takes a moment, as the simulation's)
    if (now - w.at < 400) return;
    if (!el) {
      el = document.createElement("div");
      el.id = "bakeRing";
      el.className = "sim-ring bake-ring hidden";
      el.setAttribute("role", "progressbar");
      el.setAttribute("aria-valuemin", "0");
      el.setAttribute("aria-valuemax", "100");
    }
    if (el.parentNode !== bar) bar.appendChild(el);
    const pct = Math.round(w.f * 100);
    if (el.dataset.pct !== String(pct) || el.dataset.fin !== String(fin)) {
      el.dataset.pct = String(pct);
      el.dataset.fin = String(fin);
      el.classList.toggle("spin", pct === 0);
      el.style.setProperty("--p", pct === 0 ? "0.25" : (pct / 100).toFixed(2));
      const label = `${fin ? "Surface finish" : "Material left"}: the colours for the moving view are being made${pct ? ` (${pct}%)` : ""}; the sharp view at rest does not wait for them`;
      el.title = label;
      el.setAttribute("aria-label", label);
      el.setAttribute("aria-valuenow", String(pct));
    }
    el.classList.remove("hidden");
  }

  function renderToggles() {
    let bar = $("viewToggles");
    const host = $("view3d");
    if (!host) return;
    if (!bar) {
      bar = document.createElement("div");
      bar.id = "viewToggles";
      bar.className = "view-toggles";
      bar.setAttribute("role", "toolbar");
      bar.setAttribute("aria-label", "What the 3D view shows");
      bar.innerHTML = TOGGLES.map((t) => `<button type="button" data-v="${t.k}" title="${t.title} (${t.key.toUpperCase()})" aria-label="${t.title}"><svg viewBox="0 0 20 20" width="16" height="16" aria-hidden="true">${t.svg}</svg><span class="vt-sub"></span></button>`).join("") +
        '<button type="button" id="vtPlay" title="Play the toolpaths (Space)" aria-label="Play"><svg viewBox="0 0 20 20" width="16" height="16" aria-hidden="true"><path d="M6 4l10 6-10 6z" class="fill"/></svg></button>';
      host.appendChild(bar);
      bar.addEventListener("click", (ev) => {
        const b = ev.target.closest("button");
        if (!b) return;
        if (b.id === "vtPlay") return playButton();
        toggle(b.dataset.v);
      });
    }
    // (the chuck and tailstock toggles: on a 4th-axis setup; the tailstock's when it has one)
    const t0 = state.tree;
    const s0 = t0?.doc?.setups?.find((x) => x.id === t0.setup);
    const rotarySetup = !!s0 && !s0.holding?.none && !(s0.kind === "vise" || s0.holding?.kind === "vise" || s0.stock?.shape === "box");
    for (const b of bar.querySelectorAll("button[data-v]")) {
      const tg = TOGGLES.find((x) => x.k === b.dataset.v);
      b.hidden = !!tg?.rotary && (!rotarySetup || (tg.tail && !s0?.holding?.tailstock));
    }
    for (const b of bar.querySelectorAll("button[data-v]")) {
      const k = b.dataset.v;
      const on = k === "paths" ? view.paths !== "off" : !!view[k];
      b.setAttribute("aria-pressed", String(on));
      b.dataset.state = k === "paths" ? view.paths : on ? "on" : "off";
      b.querySelector(".vt-sub").textContent = k === "paths" ? (view.paths === "playhead" ? "▸" : "") : "";
    }
    const play = $("vtPlay");
    // (with no playback, as after one cancelled from the ring: enabled while there are results to
    // play, a press makes it again)
    play.disabled = !m.session?.segments && !playable();
    // (Mar: "the play stop and rewind controls are gone") hidden only while the playback's own
    // controls are on the screen: never both gone
    play.classList.toggle("hidden", !!m.expanded && !$("simControls").classList.contains("hidden"));
    // (and the material-left colour bar, shown with its toggle)
    if (!$("leftBar") || !!view.left === $("leftBar").classList.contains("hidden") || !view.left) renderLeftBar();
    renderFinishBar();
  }
  /** One toggle (paths cycles all, up to the playhead, off). */
  function toggle(k) {
    if (!(k in view)) return;
    if (k === "paths") view.paths = { all: "playhead", playhead: "off", off: "all" }[view.paths];
    else view[k] = !view[k];
    // (material left or the surface finish: one colouring at a time)
    if (k === "left" && view.left) view.finish = false;
    if (k === "finish" && view.finish) view.left = false;
    saveView();
    syncInputs();
    renderToggles();
    if (k === "stock" || k === "left" || k === "finish") {
      // (the background simulation's stock coloured again: by material left, or plain)
      m.finalKey = null;
      applyLayers();
      window.__marcam.legacyLayers?.();
      return stockToggled();
    }
    applyLayers();
    showRange();
    m.selKey = null;
    syncFrame();
    window.__marcam.legacyLayers?.();
  }
  /** The stock shown or not: while playing, the playback again at the same place (the stock
   *  simulated along); otherwise the background simulation's result (run if missing). */
  async function stockToggled() {
    if (m.open && m.expanded) {
      const playing = m.playing;
      m.playing = false;
      await open();
      if (playing && m.session) $("simPlay").click();
      return;
    }
    if (stockOn() && !state.sim) window.__marcam.statsInBackground?.();
    m.finalKey = null;
    syncFrame();
  }
  /** Whether there are results a playback can be made of (none open, a press of play makes it). */
  const playable = () => !!state.result?.programs?.some((p) => p.toolpath?.points?.length) && !state.planning;
  /** The small play button: the playback's controls open (from the start if at the end) and
   *  it plays; again: pause. */
  async function playButton() {
    // (Mar: "canceling the sim by clicking the progress wheel makes it so you can't click the play
    // button and regen the sim") the playback cancelled, or lost to an engine stopped: made again
    // from the results, then played
    if (!m.session && playable()) {
      try {
        await expand();
        await open();
      } catch {
        return;
      }
    }
    if (!m.session?.segments) return;
    if (!m.expanded || $("simControls").classList.contains("hidden")) {
      // (its opening dropped by a newer plan: the playback after it opens unfolded)
      try {
        await expand();
      } catch {
        return;
      }
    }
    $("simPlay").click();
  }
  /** The playback's controls (scrubber, speed, the end): shown, the stock simulated along if
   *  it is on. */
  async function expand() {
    m.expanded = true;
    setViewMode("sim");
    // (at once: the final stock steps aside for the part while the playback is made again)
    showFinalStock();
    applyLayers();
    document.body.dataset.playback = "open";
    window.__marcam.handles?.refresh?.();
    window.__marcam.partingHandles?.refresh();
    window.__marcam.rangeHandles?.refresh();
    window.__marcam.stockHandles?.refresh();
    renderToggles();
    if (stockOn() && m.session && !m.stock) {
      m.keepAt = 0;
      m.open = false;
      await open();
    } else if (m.session) {
      $("simControls").classList.remove("hidden");
      if (m.pos >= m.session.segments) await seek(0);
    }
    renderToggles();
    showRange();
    syncFrame();
  }
  /** Back to the still view: the controls folded away, the whole toolpath drawn. */
  function collapse() {
    if (m.playing) $("simPlay").click();
    m.expanded = false;
    setViewMode("plan");
    showFinalStock();
    applyLayers();
    document.body.dataset.playback = "";
    window.__marcam.handles?.refresh?.();
    window.__marcam.partingHandles?.refresh();
    window.__marcam.rangeHandles?.refresh();
    window.__marcam.stockHandles?.refresh();
    $("simControls").classList.add("hidden");
    renderToggles();
    showRange();
    syncFrame();
  }
  // (Mar: "all the other toolpaths disappeared", "the part is gone and I can't get it back":
  // a form drawn again under the caret left the page focused, and the letters typed next
  // switched Only on and the part off) the view's letters act with the pointer over the view
  let overView = false;
  $("view3d")?.addEventListener("pointerenter", () => (overView = true));
  $("view3d")?.addEventListener("pointerleave", () => (overView = false));
  document.addEventListener("keydown", (ev) => {
    if (ev.ctrlKey || ev.metaKey || ev.altKey || ev.shiftKey) return;
    const t = ev.target;
    // (Mar: "space should pause/play"; the arrow keys to the operation before or after) with the
    // playback open, anywhere on the page: not typing (a text field, a list), not on a button or
    // a box Space presses, not in a dialog; the arrows not on a slider (the bar itself steps one
    // move, Mar) nor a splitter
    if (m.session?.segments && m.expanded && !$("simControls").classList.contains("hidden") && !document.querySelector("dialog[open]:not(.embedded)")) {
      const typing = t && (t.isContentEditable || /^(TEXTAREA|SELECT)$/.test(t.tagName) || (t.tagName === "INPUT" && t.type !== "range"));
      if (ev.key === " " && !typing && !(t && /^(BUTTON|SUMMARY|A)$/.test(t.tagName)) && !t?.closest?.("[role=button], [role=menuitem], [role=tab]")) {
        ev.preventDefault();
        playButton();
        return;
      }
      if ((ev.key === "ArrowLeft" || ev.key === "ArrowRight") && !typing && t?.tagName !== "INPUT" && !t?.closest?.(".splitter, [role=slider], [role=separator]")) {
        ev.preventDefault();
        opJump(ev.key === "ArrowLeft" ? -1 : 1);
        return;
      }
    }
    if (t && (t.isContentEditable || /^(INPUT|TEXTAREA|SELECT)$/.test(t.tagName))) return;
    if (!overView && !t?.closest?.("#view3d")) return;
    if (document.querySelector("dialog[open]:not(.embedded)")) return;
    const key = ev.key.toLowerCase();
    if (key === " " && (!t || t === document.body || t.closest?.("#view3d"))) {
      if (!m.session) return;
      ev.preventDefault();
      playButton();
      return;
    }
    const tg = TOGGLES.find((x) => x.key === key);
    if (!tg) return;
    // (the chuck's and tailstock's only where their buttons are shown)
    if (tg.rotary && document.querySelector(`#viewToggles button[data-v="${tg.k}"]`)?.hidden) return;
    ev.preventDefault();
    toggle(tg.k);
  });
  /** Machine time (s) when `n` segments have been played. */
  const timeAt = (n) => (n > 0 && m.session?.times ? m.session.times[Math.min(n, m.session.times.length) - 1] : 0);
  /** Segments played by machine time `t`. */
  function segmentsBy(t) {
    const ts = m.session.times;
    let lo = 0, hi = ts.length;
    while (lo < hi) {
      const mid = (lo + hi) >> 1;
      if (ts[mid] <= t) lo = mid + 1;
      else hi = mid;
    }
    return lo;
  }
  const fmtClock = (t) => {
    const h = Math.floor(t / 3600), mi = Math.floor((t % 3600) / 60), se = Math.floor(t % 60);
    return h ? `${h}:${String(mi).padStart(2, "0")}:${String(se).padStart(2, "0")}` : `${mi}:${String(se).padStart(2, "0")}`;
  };

  const opKey = (o) => `${o.program}#${o.id}#${o.kind}`;
  const savedColors = () => {
    try {
      return JSON.parse(localStorage.getItem("marcam.opColors") || "{}");
    } catch {
      return {};
    }
  };

  // ---- (Mar: "the simulation playback should have snap markers in the time line for each op. the
  // time line should be colored to match the operations"; "there should be buttons that rewind or
  // fast forward to the next operation boundary and the arrow keys should do that also") where each
  // operation starts along the playback, in moves played (from the path's operation tags)
  function opMarks() {
    const s = m.session;
    if (!s?.segments || !s.path) return [];
    if (s.opMarks) return s.opMarks;
    const marks = [];
    let prev = null;
    for (let k = 0; k < s.segments; k++) {
      const tag = s.path[7 * k + 6];
      if (tag !== prev) marks.push({ at: k, tag });
      prev = tag;
    }
    return (s.opMarks = marks);
  }
  /** The bar's operations: each one's stretch in its colour (the legend's, the tree's), a mark
   *  where it starts. */
  function renderOpStrip() {
    const box = $("simOps");
    if (!box) return;
    box.innerHTML = "";
    const s = m.session;
    const n = s?.segments || 0;
    if (!n) return;
    const marks = opMarks();
    marks.forEach((mk, i) => {
      const end = i + 1 < marks.length ? marks[i + 1].at : n;
      const c = m.colors[mk.tag] || [0.6, 0.6, 0.6];
      const op = s.ops.find((o) => o.tag === mk.tag);
      const e = document.createElement("span");
      e.className = "simop";
      e.dataset.tag = String(mk.tag);
      e.dataset.at = String(mk.at);
      if (op?.project_id != null) e.dataset.op = op.project_id;
      e.style.left = `${(100 * mk.at) / n}%`;
      e.style.width = `${(100 * (end - mk.at)) / n}%`;
      e.style.background = `rgb(${c.map((v) => Math.round(v * 255)).join(",")})`;
      box.appendChild(e);
    });
  }
  /** `at` (moves played) put on an operation's start when it is within a few pixels of one (the
   *  bar dragged); as it is otherwise. */
  function snapped(at) {
    const n = m.session?.segments || 0;
    const w = $("simScrub").getBoundingClientRect().width - 16;
    if (!n || w <= 0) return at;
    let best = at, d = (6 / w) * n;
    for (const mk of opMarks()) {
      const e = Math.abs(mk.at - at);
      if (e <= d) (d = e), (best = mk.at);
    }
    return best;
  }
  /** The playback taken to `at` moves played, as the bar dragged there takes it (playing: on from
   *  there). */
  function scrubTo(at) {
    $("simScrub").value = String(at);
    // (playing: the clock goes on from where it was dropped, not from where the stock was)
    m.clock = m.playing && m.session?.times?.length ? timeAt(at) : null;
    m.head = m.playing ? at : null;
    m.scrubAt = performance.now();
    m.scrubTo = at;
    seek(at);
    placeTool();
  }
  /** The playback taken to the start of the operation before (`dir` -1: where the one under way
   *  starts, or the one before when it is there already) or after (+1; the end after the last). */
  function opJump(dir) {
    const s = m.session;
    if (!s?.segments) return;
    const now = Math.floor(shownAt());
    const at = [0, ...opMarks().map((x) => x.at), s.segments];
    const to = dir < 0 ? Math.max(...at.filter((a) => a < now), 0) : Math.min(...at.filter((a) => a > now), s.segments);
    scrubTo(to);
  }

  function renderLegend() {
    const box = $("opLegend");
    box.innerHTML = "";
    if (!m.session) return;
    const saved = savedColors();
    const proj = m.session.project_ops;
    // colours follow the operation (its id), as the tree shows them: the same whatever is
    // hidden (hidden operations are not played, so the list has fewer entries)
    const setupOps = state.tree?.doc?.setups?.find((x) => x.id === state.tree?.setup)?.operations || [];
    m.session.ops.forEach((o, i) => {
      if (proj) o.project_id = proj.ids[i];
      const k = o.project_id != null ? setupOps.findIndex((x) => x.id === o.project_id) : -1;
      // (the tree's swatch: the project's colour, else the palette's by its place in the
      // setup; colours saved in this browser only for a 0.1 job, with no project's to follow)
      const own = k >= 0 ? setupOps[k].color : null;
      const hex = own || (proj && proj.colors[i]) || (proj ? null : saved[opKey(o)] ?? saved[opKey({ ...o, kind: o.kind === "rotary_parallel" ? "rotary_finish" : o.kind })]) || PALETTE[(k >= 0 ? k : i) % PALETTE.length];
      m.colors[o.tag] = hexToRgb(hex);
      const row = document.createElement("label");
      row.className = "oprow";
      const hid = m.hiddenTags.has(o.tag);
      row.classList.toggle("op-hidden", hid);
      // (built as elements: the output's name, the operation's id and its colour are whatever the
      // project's file says, and are text and attribute values here, never markup)
      const input = document.createElement("input");
      input.type = "color";
      input.setAttribute("value", hex);
      input.dataset.tag = o.tag;
      input.setAttribute("aria-label", `Colour for ${o.program} ${o.kind}`);
      const label = document.createElement("span");
      label.textContent = `${o.program}: ${o.kind.replace(/_/g, " ")}${o.project_id ? ` (${o.project_id})` : ""}${hid ? " (hidden)" : ""}`;
      row.append(input, " ", label);
      box.appendChild(row);
    });
    renderOpStrip();
    const un = document.createElement("div");
    un.className = "oprow small muted";
    un.innerHTML = `<span class="swatch" style="background: rgb(${uncut().map((c) => Math.round(c * 255)).join(",")})"></span> uncut stock`;
    box.appendChild(un);
  }

  // a hidden operation's cuts: grey (the material is still gone; it is just not highlighted)
  const HIDDEN_CUT = [0.5, 0.52, 0.56];
  const colorOf = (tag) => (tag ? (m.hiddenTags.has(tag) ? HIDDEN_CUT : m.colors[tag] || [1, 0, 1]) : uncut());

  /** Which playback operations the tree's eyes hide (by project id, or a 0.1 job's planning
   *  order). */
  function refreshHidden() {
    // (hidden operations are left out of the playback altogether: nothing played is hidden)
    m.hiddenTags = new Set();
  }

  /** The tree's eyes changed: the playback plays the visible operations, so it is opened
   *  again at the same place (nothing is planned again). */
  async function applyHidden() {
    // (open, its playback stopped by a newer plan: made again now with these eyes; else the
    // eyes changed nothing on it until a plan came: Mar's "can't get both to show")
    if (!m.session && !m.open) return;
    if (m.open) {
      // (a view action: opened again by itself, the status line keeps the job's times; at
      // the place last asked for, a scrub still under way included: the reopen keeps it)
      await open({ auto: true });
    } else {
      refreshHidden();
      renderLegend();
    }
  }

  // the engine grid as rows x cols (rotary: X rows of na cells; 3-axis: Y rows of nx cells)
  const dims = () => {
    const g = m.session.grid;
    return m.xyz ? { R: g.ny, C: g.nx } : { R: g.nx, C: g.na };
  };
  /** Smallest stride whose display grid has at most `limit` cells (rotary: dividing na). */
  function strideFor(limit) {
    const { R, C } = dims();
    let k = 1;
    for (;;) {
      if ((m.xyz || C % k === 0) && Math.ceil(R / k) * Math.ceil(C / k) <= limit) return k;
      k++;
      if (k > 64) return 64;
    }
  }
  function displayGrid(k) {
    const g = m.session.grid;
    return m.xyz
      ? { x0: g.x0, y0: g.y0, cell: g.cell * k, nx: Math.ceil(g.nx / k), ny: Math.ceil(g.ny / k) }
      : { x0: g.x0, dx: g.dx * k, nx: Math.ceil(g.nx / k), na: g.na / k };
  }
  /** Recompute display rows rd0..rd1 from the engine mirror (deepest cell of each block). */
  function fillRows(rd0, rd1) {
    const k = m.stride;
    const { R, C } = dims();
    const CD = Math.ceil(C / k);
    for (let rd = rd0; rd <= rd1; rd++) {
      for (let cd = 0; cd < CD; cd++) {
        let best = Infinity, tag = 0;
        for (let r = rd * k; r < Math.min(R, rd * k + k); r++)
          for (let c = cd * k; c < Math.min(C, cd * k + k); c++) {
            const v = m.r[r * C + c];
            if (v < best) {
              best = v;
              tag = m.op[r * C + c];
            }
          }
        m.dr[rd * CD + cd] = best;
        m.dop[rd * CD + cd] = tag;
      }
    }
  }

  /** The stock drawn exact (see gpu/exact.js) for a 3D playback's session: its pieces asked of
   *  the engine once, the tiles shown meanwhile (and wherever the GPU cannot: no WebGL2). */
  /** The exact view's stock (see gpu/exact.js) for the plan the playback shows: its pieces
   *  asked of the engine once a plan (straight from the plan: at rest the whole job's stock,
   *  no simulation waited for; playing, cut to the playhead), the tiles or the background
   *  simulation's stock shown meanwhile (and wherever the GPU cannot: no WebGL2). */
  function exactKey() {
    return m.exactArgs ? `${m.exactArgs.key}|${m.session?.segments}` : null;
  }
  async function ensureExact(session) {
    // (window.__marcam.noExact: the tiles only, as before the exact stock; for comparisons)
    if (!session || window.__marcam?.noExact || !m.exactArgs) return;
    const key = exactKey();
    if (m.exactFor === key) return attachExact();
    m.exactFor = key;
    const v = await getThree();
    if (!v || v.failed || !v.renderer.capabilities.isWebGL2) return;
    // (no GPU, the browser drawing in software: a frame of the exact stock would take it
    // seconds; the tiles only)
    // (a test may ask for it anyway: window.__marcam.exactOnSoftware, D3D11 on the CPU, no GPU touched)
    if (softwareGl(v) && !window.__marcam?.exactOnSoftware) {
      m.exactSkipped = "software GL";
      return;
    }
    ExactStock.prewarm(v.THREE, v.renderer, v.camera, v.scene);
    // (built only once planning is idle: its seconds of work never compete with a plan's)
    while (window.__marcam?.planIdle?.() === false) {
      await new Promise((r) => setTimeout(r, 250));
      if (exactKey() !== key) return;
    }
    let res;
    try {
      const { job, opts } = m.exactArgs;
      ({ result: res } = await engine("exactJob", job, opts, state.mesh));
    } catch (e) {
      console.warn("exact stock:", e.message);
      return;
    }
    if (exactKey() !== key || res.segments !== m.session?.segments) return;
    dropExact();
    const ex = (m.exact = new ExactStock(v.THREE, res, colorOf));
    ex.key0 = key;
    ex.tailEngine = engineOn;
    ex.meshBusy = () => (m.exactMesh?.heldMs?.() || 0) > 250;
    ex.ready = false;
    ex.mesh.visible = false;
    attachExact();
    // (shown once its program is built: the tiles meanwhile)
    const t0 = performance.now();
    ex.building = ex.compile(v.renderer, v.camera, v.scene);
    await ex.building;
    ex.building = null;
    if (m.exact !== ex) return;
    ex.ready = true;
    // (the CPU tail's workers given the scene now, off the first turn's settle: only where the stock is shown, so a
    // page that never shows it starts no workers for it; turned on later, they are given it at the first resume round)
    if (tailOpts() && (stockOn() || view.left || view.finish) && window.__marcam?.planIdle?.() !== false) (ex.tail ||= new CpuTail(ex, engineOn)).warm(tailOpts());
    ex.readyMs = performance.now() - t0;
    applyLayers();
  }
  /** Whether the browser draws without a GPU (SwiftShader, llvmpipe, Windows' basic driver). */
  function softwareGl(v) {
    try {
      const gl = v.renderer.getContext();
      const e = gl.getExtension("WEBGL_debug_renderer_info");
      const name = e ? gl.getParameter(e.UNMASKED_RENDERER_WEBGL) : gl.getParameter(gl.RENDERER);
      return /swiftshader|llvmpipe|softpipe|basic render/i.test(String(name));
    } catch {
      return false;
    }
  }
  /** The exact stock's view (drawn whole when the view rests: see exactStep) into the scene. */
  function attachExact() {
    const v = state.three;
    if (!m.exact || !v || v.failed || !v.groups.machining) return;
    if (m.exact.key0 !== exactKey()) return dropExact();
    if (m.exact.quad.parent !== v.groups.machining) v.groups.machining.add(m.exact.quad);
    applyLayers();
    placeTool();
  }
  function dropExact() {
    if (!m.exact) return;
    const ex = m.exact;
    m.exact = null;
    m.exactMesh?.dispose();
    m.exactMesh = null;
    m.bake?.dispose();
    m.bake = null;
    ex.quad.parent?.remove(ex.quad);
    // (its program still being built: three looks at it until it is, gone only then)
    if (ex.building) ex.building.then(() => ex.dispose(), () => ex.dispose());
    else ex.dispose();
  }
  /** Each frame, before the view is drawn: the exact stock drawn on, a share at a time, while
   *  the view rests; shown instead of the tiles once whole. Whether it is still at it (the view
   *  is then drawn again next frame). */
  /** Whether the exact stock is the one to show: playing (the stock simulated along), or at
   *  rest with the stock on (the whole job's, the part's own screen and editing aside). */
  function exactWanted() {
    if (!m.exact?.ready || !m.open || !m.session || !stockOn() || m.exact.key0 !== exactKey()) return false;
    if (m.expanded) return true;
    return !partScreen() && (nothingToPlay() ? !(state.tree?.draft || state.tree?.tabMode) : !m.editing);
  }
  function exactStep() {
    const v = state.three, ex = m.exact;
    if (!v || v.failed || !v.groups.work || !exactWanted()) {
      if (ex?.quad.visible || m.exactMesh?.seen) {
        m.meshShown = false;
        applyLayers();
      }
      bakeWheel(null);
      return false;
    }
    // (at rest the whole job, coloured by material left when that is on; playing, the playhead)
    ex.setCut(m.expanded ? Math.max(0, Math.min(Math.floor(head()), m.session.segments)) : m.session.segments);
    // (the surface finish: cast as for material left, its colours worked out as it is shown)
    ex.setLeft(!m.expanded && (view.left || view.finish));
    ex.setLeftRange(view.leftLo, view.leftHi);
    ex.setFinish(!m.expanded && view.finish);
    // (only with Material left on, in planning: the plain sharp stock and the playback keep every pixel)
    ex.setRes(view.left && !m.expanded ? view.leftFin / 100 : 1);
    // (Mar: "Always display the clear view") exact frame by frame however it moves: orbit, zoom
    // or the playback playing
    let meshed = meshInstead(v, ex);
    // (EVALUATION, gpu/bake.js: material left and the scallop measured once and carried by the stock's mesh as
    // colour, that mesh drawn while the view moves and until the exact picture of where it rests is whole)
    const bake = surfaceBake(v, ex);
    bakeWheel(bake);
    if (bake) {
      bake.xm = m.exactMesh;
      // (asked for here, not by its step: with nothing else to make it is not stepped)
      if (view.finish) bake.wantFinish = true;
    }
    const baked = bakeInstead(v, ex, bake);
    if (baked) meshed = baked;
    // (the exact picture cast whole where the view rests, none carried on from a view gone by: only when the
    // mesh is what the moving view shows, else main's reprojection)
    ex.noReuse = !!bake && bakeFits(v, ex, bake);
    if (meshed !== (m.meshShown || null) || (m.exactMesh?.bake && m.exactMesh.bake.on.value !== bakeMode(meshed))) {
      m.meshShown = meshed;
      applyLayers();
    }
    const baking = !!bake && !bake.done && !bake.failed && window.__marcam?.planIdle?.() !== false;
    // (a bake that makes nothing for a minute is failed, whatever it waits on: the ring gone, the view main's)
    if (baking) bake.watch(performance.now());
    // (the finish on and its bake being made: the stock plain where the finish's picture is not there yet)
    const plain = !!view.finish && bakePlain();
    if (plain !== !!m.plainOn) {
      m.plainOn = plain;
      window.__marcam?.kickView?.();
    }
    ex.setPlain(plain);
    // (kick: the mesh's colours changed, to be drawn: see `quiet` below)
    // (calm: the view at rest, its picture whole and the stock's mesh not being made, whose workers' answers wait for
    // the page's thread: a longer batch of the bake's then holds up nothing but the page's own frame)
    const bakeStep = () => bake.step(v.renderer, performance.now(), !!view.finish, { warm: (o) => warmUp(v, o, () => !!o.parent), kick: () => ((m.bakeDrew = true), window.__marcam?.kickView?.()), calm: () => !!ex.complete && !!m.meshStill && !m.exactMesh?.jobs.size });
    const layers0 = m.layersGen || 0;
    // (the mesh in its place while the view moves: no ray cast, and none behind it)
    // (with the bake's mesh the picture of where the view rests is begun 60 ms after it last moved, not 120: main
    // casts its moving frames of that view meanwhile and keeps them, the bake's whole cast had nothing by then)
    const still = m.meshStill || (!!baked && performance.now() - (m.meshMoved ?? -1e9) >= 60);
    if (meshed && !still) {
      ex.complete = false;
      // (the GPU is the bake's meanwhile)
      const r = baking ? bakeStep() : false;
      bakeWheel();
      return r;
    }
    // (a batch of the bake in turn with the exact picture's; all of the GPU once that is whole. One batch on the
    // GPU at a time: what is put on here, the exact picture's step below waits for)
    // (the picture first: while it is not whole the bake puts a batch on only when the picture's step has left
    // the GPU free three frames running, as while its last rays are on the CPU. In turn with it, a batch each,
    // the view took twice as long to come to rest while the scallop's sites were measured, minutes on a big part.
    // `__marcam.surfaceBake = { turns: "even" }`: in turn, for the tests to measure that)
    let baked1 = false;
    if (baking) {
      const even = window.__marcam?.surfaceBake?.turns === "even";
      const pictures = !!ex.batchOf && ex.batchOf !== "bake";
      if (pictures && !even) m.bakeHeld = 0;
      const turn = ex.complete || (even ? ex.batchOf !== "bake" : false) || (m.bakeHeld = (m.bakeHeld || 0) + 1) > 3;
      if (turn) {
        if (even) m.bakeHeld = 0;
        baked1 = bakeStep();
      }
    }
    const busy = ex.step(v.renderer, v.camera, v.scene, v.groups.work) || baked1 || (baking && !bake.done);
    // (the exact picture whole by this very step: shown in this frame, not the next; the mesh was only in its place)
    if (baked && m.meshShown === baked && !bakeInstead(v, ex, bake)) {
      m.meshShown = null;
      applyLayers();
    }
    if (view.finish) finishWaiting();
    if (ex.complete && !ex.gridAsked) askGrid(ex);
    if (ex.quad.visible !== (!!ex.showing && !m.meshShown)) applyLayers();
    // ("quiet": more to do, and nothing new to draw: the mesh in the bake's colours stands in the view at rest
    // while the picture's last rays are on the CPU (exacttail.js), the same picture each frame. Drawn each frame
    // meanwhile (the stock's mesh at 0.1 mm is hundreds of chunks), the page's own thread was kept from the
    // workers' answers: the hand-off took 0.2 s longer on the knob with the bake than without. Only then: while
    // the picture's batches are on the GPU a frame drawn is what gets them through it, and undrawn the rounds
    // took a third longer. `__marcam.surfaceBake = { redraw: "always" }`: drawn each frame, for the tests)
    const quiet = busy && !!baked && m.meshShown === baked && m.meshStill && ex.job?.resume?.phase === "tail" && layers0 === (m.layersGen || 0) && !m.bakeDrew && window.__marcam?.surfaceBake?.redraw !== "always";
    m.bakeDrew = false;
    // (the ring as the bake is after this step: gone in the very frame it is made)
    bakeWheel();
    return quiet ? "quiet" : busy;
  }

  /** (EVALUATION) The surface bake of the exact stock as it is (gpu/bake.js): made when Material left or
   *  Surface finish is first on for this toolpath version, kept as long as its exact stock is. */
  function surfaceBake(v, ex) {
    if (m.bake && m.bake.ex !== ex) {
      m.bake.dispose();
      m.bake = null;
    }
    const want = bakeOn() && !m.expanded && (view.left || view.finish) && ex.part.tris.length > 0;
    if (!m.bake && want && window.__marcam?.planIdle?.() !== false) m.bake = new SurfaceBake(v.THREE, ex);
    return want ? m.bake : null;
  }

  /** Whether the stock's mesh with the bake's colours could be what the moving view shows: Material left (or the
   *  finish) on, every chunk of the mesh with its values, the mesh of the stock as it is cut and fine enough for
   *  this view (main's own rule for the mesh: under a pixel and a half off). Else the moving view is main's: rays. */
  function bakeFits(v, ex, bake) {
    const xm = m.exactMesh;
    if (!bake || !xm?.bake || ex.uniforms.exLeftMode.value !== 1 || !bake.ready(!!view.finish)) return false;
    const cut = ex.uniforms.exCut.value;
    if (cut !== bake.cut) return false;
    const size = v.renderer.getDrawingBufferSize(m.meshSize || (m.meshSize = new v.THREE.Vector2()));
    return xm.fits(cut, pixelsPerMm(v, ex, size));
  }

  /** The stock's mesh, when it is the one to show in the bake's colours: bakeFits, and the view moving or its
   *  exact picture (and the finish's, with Finish on) not yet whole. */
  function bakeInstead(v, ex, bake) {
    if (!bakeFits(v, ex, bake)) return null;
    const fin = !!view.finish;
    // (__marcam.surfaceBakeHold, for the tests: shown at rest as well, to be compared with the exact picture)
    if (!window.__marcam?.surfaceBakeHold && m.meshStill && ex.complete && ex.showing && (!fin || ex.finishFailed || (ex.finishShown && ex.finishCurrent))) return null;
    const xm = m.exactMesh;
    if (xm.group.parent !== v.groups.work) v.groups.work.add(xm.group);
    return xm.group;
  }

  /** What the stock's mesh is coloured by when `shown` is what the view shows: 0 the operations, 1 material left,
   *  2 the Surface finish (its uniform, ExactMesh's `bake`). */
  function bakeMode(shown) {
    const xm = m.exactMesh;
    if (!shown || !xm || shown !== xm.group || m.exact?.uniforms.exLeftMode.value !== 1) return 0;
    // (3: main's mesh in the view while the bake of the view that is on is still made: plain, not the operations'
    // colours, Mar 2026-12-25 "id rather see nothing")
    if (!m.bake?.ready(!!view.finish)) return bakePlain() ? 3 : 0;
    return view.finish ? 2 : 1;
  }

  /** (Mar, 2026-12-25: nothing until the colours are ready) Whether the view that is on (Material left or the Surface
   *  finish) has its bake being made, not failed: the stock is drawn plain meanwhile where nothing else has its
   *  colours (the finish's exact picture not there, main's mesh while the view moves), the ring beside the bar. */
  function bakePlain() {
    const b = m.bake;
    return !!b && b === m.wheelBake && !b.failed && !m.expanded && (view.left || view.finish) && b.progress(!!view.finish) < 1;
  }

  /** Whether the stock's mesh in the bake's colours is in the view. */
  function bakeShown() {
    const xm = m.exactMesh;
    return !!xm?.bake && (xm.bake.on.value === 1 || xm.bake.on.value === 2) && xm.group.visible;
  }

  /** Whether the exact stock's mesh (gpu/exactmesh.js) is the one to show: the view moving (and until
   *  the exact picture of where it came to rest is whole), the mesh there for the stock as it is cut,
   *  fine enough for this view. Made once the exact picture of the stock as it is stands. While the
   *  playback plays or is scrubbed: the one kept for it, as near the playhead as it has got.
   *  Which of its two groups (null: neither). */
  function meshInstead(v, ex) {
    const now = performance.now();
    const cut = ex.uniforms.exCut.value;
    const size = v.renderer.getDrawingBufferSize(m.meshSize || (m.meshSize = new v.THREE.Vector2()));
    const sig = [...v.camera.matrixWorld.elements, ...v.camera.projectionMatrix.elements, v.groups.work.rotation.x, size.x, size.y, cut];
    const same = m.meshSig && sig.every((x, i) => Math.abs(x - m.meshSig[i]) <= 1e-7 * Math.max(1, Math.abs(x)));
    if (!same) {
      m.meshSig = sig;
      m.meshMoved = now;
    }
    m.meshStill = now - (m.meshMoved ?? -1e9) >= 120;
    if (window.__marcam?.noExactMesh) return null;
    // (asked for once the stock is as it will be a while: the whole job at rest, or the playback
    // paused; its workers busy with nothing else)
    const running = !!m.expanded && (m.playing || now - (m.scrubAt ?? -1e9) < 400);
    const settled = !running && !m.busy && ex.complete && ex.prev?.cut === cut;
    const idle = window.__marcam?.planIdle?.() !== false;
    const playable = !!m.expanded && !nothingToPlay();
    if (m.exactMesh && playable && (running || !m.exactMesh.caughtUp(cut))) m.exactMesh.hold();
    if (((settled && m.exactMesh?.wanted !== cut) || (playable && !m.exactMesh)) && idle) {
      if (!m.exactMesh) {
        const n = poolSize();
        const { stock, tools, pieces } = ex.data;
        m.exactMesh = new ExactMesh(v.THREE, { stock, tools, pieces }, ex.uniforms.exOps, engineOn, Array.from({ length: n }, (_, i) => `mesh${i}`), {
          idle: () => window.__marcam?.planIdle?.() !== false,
          // (its program built before the view first moves with it)
          shown: (g) => v.renderer.compileAsync(g, v.camera, v.scene).catch(() => {}),
          // (a chunk's buffers put on the GPU as it is made, in a 1 x 1 target, not all in the frame it first shows in)
          warm: (mesh, alive) => warmUp(v, mesh, alive),
        });
        // (the surface bake's colours are drawn on this mesh: gpu/bake.js)
        if (bakeOn()) m.exactMesh.bake = { on: { value: 0 }, lo: ex.uniforms.exLeftLo, hi: ex.uniforms.exLeftHi };
        v.groups.work.add(m.exactMesh.group, m.exactMesh.patch);
        m.exactMesh.put = () => window.__marcam?.kickView?.();
      }
      // (in a playback, those kept for it)
      if (settled && (!playable || m.exactMesh.patchFailed)) m.exactMesh.build(cut);
    }
    const xm = m.exactMesh;
    if (!xm) return null;
    if (playable && !xm.patchFailed) {
      if (!xm.preparing) {
        // (played at once as well: its snapshots when it is paused)
        if (idle) xm.prepare(cut, ex.base, ex.base + m.session.segments, running);
      } else if (xm.patchCut != null) {
        xm.follow(cut, running);
        // (at rest a second: the thin of it finer)
        if (settled && idle && xm.caughtUp(cut) && xm.refined !== cut) {
          if (now - m.meshMoved > 1000) xm.refine(cut);
          else if (!m.refineTimer) m.refineTimer = setTimeout(() => { m.refineTimer = 0; window.__marcam?.kickView?.(); }, 1100);
        }
      }
    }
    // (the colour by material left is the rays' own)
    if (ex.uniforms.exLeftMode.value === 1) return null;
    for (const g of [xm.group, xm.patch]) if (g.parent !== v.groups.work) v.groups.work.add(g);
    const ppm = pixelsPerMm(v, ex, size);
    if (running && playable) {
      // (too close in for it, or not as far on yet: the rays as long as they keep up, the view turning as
      // well; else the nearest of the two to the playhead)
      const late = (c) => (c == null ? Infinity : lateBy(c - ex.base, cut - ex.base));
      const [mesh, cast] = [xm.patchFailed ? Infinity : late(xm.patchCut), ex.showing ? late(ex.rtCut) : Infinity];
      if (mesh === Infinity) return null;
      if (!(xm.patchFits(ppm) ? mesh <= Math.max(0.3, cast) : cast > 0.3 && mesh < cast)) return null;
      m.meshStill = false;
      return xm.patch;
    }
    if (m.meshStill && ex.complete && ex.showing) return null;
    if (xm.fits(cut, ppm)) return xm.group;
    if (!playable || xm.patchCut == null) return null;
    // (come to rest: until the rays have the stock as it is, rather than as it was when they were last cast,
    // the nearest to it there is)
    const late = !ex.showing || ex.rtCut == null ? Infinity : Math.abs(ex.rtCut - cut);
    if (Math.abs(xm.patchCut - cut) < late) return xm.patchFits(ppm, true) ? xm.patch : null;
    return xm.patchCut === cut && xm.patchFits(ppm) ? xm.patch : null;
  }

  /** How long ago the playhead was at move `a`, now at `b` (seconds; scrubbed: by the moves between). */
  function lateBy(a, b) {
    if (a === b) return 0;
    if (!m.playing || !m.session.times?.length) return Math.abs(b - a) / 100;
    return Math.abs(timeAt(b) - timeAt(a)) / speedFactor();
  }

  /** How many pixels a millimetre is where the stock is nearest the view. */
  function pixelsPerMm(v, ex, size) {
    const { lo, hi } = ex.data.stock;
    const p = v.groups.work.worldToLocal(v.camera.position.clone());
    const d = Math.hypot(...["x", "y", "z"].map((k, i) => Math.max(lo[i] - p[k], 0, p[k] - hi[i])));
    if (v.camera.isOrthographicCamera) return (size.y * v.camera.zoom) / (v.camera.top - v.camera.bottom);
    return (size.y * v.camera.zoom) / (2 * Math.tan((v.camera.fov * Math.PI) / 360) * Math.max(d, v.camera.near));
  }

  /** The first picture drawn: the cells known empty asked of a worker with nothing else to do (the
   *  simulating one's seeks wait for no one), for the pictures while the view moves. */
  async function askGrid(ex) {
    ex.gridAsked = true;
    const { stock, tools, pieces } = ex.data;
    const t0 = performance.now();
    try {
      const { result } = await engineOn("pool0", "exactGrid", { stock, tools }, new Uint8Array(pieces.buffer.slice(pieces.byteOffset, pieces.byteOffset + pieces.byteLength)));
      if (m.exact !== ex) return;
      ex.setGrid(result);
      ex.gridMs = performance.now() - t0;
    } catch (e) {
      console.warn("exact stock, empty cells:", e.message);
    }
  }

  /** Build the stock solid and the tool from the current arrays. */
  async function buildScene() {
    const v = await getThree();
    // (2026-12-15, a full run's retry on a fresh page: the playback made after the first plan, the
    // project made new while the view was still being set up; its toolpath read from the session
    // gone with it, "Cannot read properties of null (reading 'path')" in red) nothing to build
    if (!v || v.failed || !m.session) return;
    const { THREE } = v;
    if (!v.groups.machining) {
      v.groups.machining = new THREE.Group();
      // (hidden until shown: made anew after a reset while the view without it is drawn, it
      // was drawn with it for a frame, another setup chosen)
      v.groups.machining.visible = false;
      v.scene.add(v.groups.machining);
      v.groups.work = new THREE.Group(); // turns with A
      v.groups.machining.add(v.groups.work);
      v.groups.toolModel = new THREE.Group();
      v.groups.machining.add(v.groups.toolModel);
    }
    const work = v.groups.work;
    // built aside and swapped in at the end (the old one stays shown meanwhile, never half
    // a scene), in two parts with a pause between them: neither holds the page for long
    const gen = (m.buildGen = (m.buildGen || 0) + 1);
    const next = new THREE.Group();
    const s = m.session;
    const swap = () => {
      for (const c of [...work.children]) {
        work.remove(c);
        // (the exact stock's mesh goes with the exact stock, not with a playback: see dropExact)
        if (m.exactMesh && (c === m.exactMesh.group || c === m.exactMesh.patch)) continue;
        disposeTree(c);
      }
      for (const c of [...next.children]) work.add(c);
      m.selKey = null;
      applyLayers();
      showRange();
      window.__marcam.pathsDrawn?.(m.pathsOf);
    };
    // the toolpath played so far, on the part (it turns with A)
    buildPath(THREE, next);
    await new Promise((r) => setTimeout(r, 0));
    if (gen !== m.buildGen || s !== m.session) {
      disposeTree(next);
      return;
    }
    // the part and the stock's outline as the main view has them (they turn with A); shown as the
    // toggles say (see applyLayers), whether the stock is simulated along or not
    for (const k of viewCopies(v)) next.add(k);
    if (!m.stock) {
      // no stock: the part itself turns under the tool
      m.stockMesh = null;
      m.ghost = null;
      swap();
      // (at rest the exact stock of the whole job, as soon as the plan is there)
      ensureExact(s);
      m.toolNumber = null;
      showMachining(true);
      placeTool();
      return;
    }
    if (m.solid) {
      // the stock in 3D: a mesh a tile, made again as the tool goes through it
      const grp = new THREE.Group();
      m.tiles = new Map();
      solidTiles(THREE, grp, s.solid.tiles);
      s.solid.tiles = null;
      m.stockMesh = grp;
      next.add(grp);
      // (and drawn exact as soon as the engine has its pieces)
      ensureExact(s);
      const { stock_radius: rr } = s;
      const len = (state.result?.stock?.length ?? 0) || 0;
      const ghost = stockObject(THREE, new THREE.CylinderGeometry(rr, rr, len || 1, 64, 1, false).rotateZ(-Math.PI / 2).translate(-(len || 1) / 2, 0, 0), 0.1);
      ghost.visible = $("simGhost").checked;
      m.ghost = ghost;
      next.add(ghost);
      swap();
      attachExact();
      m.toolNumber = null;
      showMachining(true);
      placeTool();
      return;
    }
    const { R, C } = dims();
    m.dgrid = displayGrid(m.stride);
    m.dr = new Float32Array(Math.ceil(R / m.stride) * Math.ceil(C / m.stride));
    m.dop = new Uint16Array(m.dr.length);
    fillRows(0, Math.ceil(R / m.stride) - 1);
    const mesh = m.xyz ? blockSolid(m.dgrid, m.dr, s.stock_box.min[2], (k) => colorOf(m.dop[k]), uncut()) : heightmapSolid(m.dgrid, m.dr, (k) => colorOf(m.dop[k]), uncut());
    // (the block's sides: the cut's band under each top, moved with it)
    m.wallMid = mesh.wallMid || null;
    m.blockBottom = m.xyz ? s.stock_box.min[2] : null;
    const g = new THREE.BufferGeometry();
    g.setAttribute("position", new THREE.BufferAttribute(mesh.positions, 3));
    g.setAttribute("color", new THREE.BufferAttribute(mesh.colors, 3));
    g.setIndex(new THREE.BufferAttribute(mesh.indices, 1));
    g.computeVertexNormals();
    m.stockMesh = new THREE.Mesh(g, new THREE.MeshStandardMaterial({ vertexColors: true, roughness: 0.55, metalness: 0.15 }));
    next.add(m.stockMesh);
    // ghost of the original bar or block: shows how much has been removed
    let ghost;
    if (m.xyz) {
      const { min, max } = s.stock_box;
      ghost = stockObject(THREE, new THREE.BoxGeometry(max[0] - min[0], max[1] - min[1], max[2] - min[2]), 0.1);
      ghost.position.set((min[0] + max[0]) / 2, (min[1] + max[1]) / 2, (min[2] + max[2]) / 2);
    } else {
      const { x0, dx, nx } = s.grid;
      ghost = stockObject(THREE, new THREE.CylinderGeometry(s.stock_radius, s.stock_radius, nx * dx, 64, 1, false).rotateZ(-Math.PI / 2).translate(x0 + (nx * dx) / 2, 0, 0), 0.1);
    }
    ghost.visible = $("simGhost").checked;
    m.ghost = ghost;
    next.add(ghost);
    swap();
    // (a block, a bar of another section or a piece carried in: drawn exact as well)
    ensureExact(s);
    attachExact();
    m.toolNumber = null;
    showMachining(true);
    placeTool();
  }

  /** The toolpath as lines in the part's frame (machine tip turned back by A): the cuts in
   *  their operation's colour and the rapids red, each as what has been played (drawn up to
   *  the playback's position) and what is still to come (faint). The segments are indexed the
   *  same in both geometries (the other kind's collapsed to a point), so one position cuts
   *  both. */
  function buildPath(THREE, work) {
    const p = m.session.path;
    const n = m.session.segments;
    const geo = { cut: [new Float32Array(n * 6), new Float32Array(n * 6)], rapid: [new Float32Array(n * 6), new Float32Array(n * 6)] };
    const rapidRgb = colorRgb("rapid");
    let prev = null;
    for (let k = 0; k < n; k++) {
      const [x, y, z, a, rapid, , tag] = p.subarray(7 * k, 7 * k + 7);
      const r = (a * Math.PI) / 180;
      const c = Math.cos(r), sn = Math.sin(r);
      const q = [x, y * c + z * sn, -y * sn + z * c];
      const from = prev || q;
      const [mine, other] = rapid ? [geo.rapid, geo.cut] : [geo.cut, geo.rapid];
      mine[0].set(from, 6 * k);
      mine[0].set(q, 6 * k + 3);
      other[0].set(q, 6 * k);
      other[0].set(q, 6 * k + 3);
      const rgb = rapid ? rapidRgb : m.colors[tag] || colorRgb("cut");
      mine[1].set(rgb, 6 * k);
      mine[1].set(rgb, 6 * k + 3);
      prev = q;
    }
    const lines = ([pos, col], opacity) => {
      const g = new THREE.BufferGeometry();
      g.setAttribute("position", new THREE.BufferAttribute(pos, 3));
      g.setAttribute("color", new THREE.BufferAttribute(col, 3));
      return new THREE.LineSegments(g, new THREE.LineBasicMaterial({ vertexColors: true, transparent: true, opacity }));
    };
    m.paths = {
      cut: [lines([geo.cut[0].slice(), geo.cut[1].slice()], 0.9), lines(geo.cut, 0.22)],
      rapid: [lines(geo.rapid, 0.6), lines(geo.rapid, 0.15)],
    };
    // (what each line is: for whoever looks at the scene, e.g. the tests)
    for (const [k, pair] of Object.entries(m.paths)) for (const o of pair) o.userData.path = k;
    m.pathLine = m.paths.cut[0];
    // (the selection's dimming and folding work from these)
    m.pathBase = { pos: geo.cut[0].slice(), col: geo.cut[1].slice() };
    m.selKey = null;
    for (const pair of Object.values(m.paths)) for (const o of pair) work.add(o);
    // (the results they are of: hidden while a plan replacing them streams; shown for new
    // results, the lines drawn as those were planned go, see swap and app.js pathsDrawn)
    m.pathsOf = m.openedFor;
    showRange();
    applyLayers();
  }

  /** Whether the playback is moving (playing, or scrubbed a moment ago): only then are the
   *  played and the coming toolpath told apart. */
  const moving = () => !!m.expanded && (m.playing || performance.now() - (m.scrubAt || 0) < 1500);
  /** The toolpath drawn: at rest all of it alike; while moving, what has been played and
   *  (faint) what is to come; "up to the playhead": only what has been played. */
  /** The playhead: the clock's place while playing (see frame), else the stock's. */
  /** Where the slider stands while paused: where the stock is going (the place the playhead was
   *  left at, or put), not each step of its way there. (Paused while the stock was behind the
   *  playhead, the slider went back to the stock and crept up to it again; full-16, the PC) */
  function shownAt() {
    return m.busy && m.target != null ? Math.max(0, Math.min(m.target, m.session?.segments ?? m.target)) : head();
  }
  function head() {
    if (m.playing && m.head != null) return m.head;
    // (scrubbed, the exact stock shown: where the slider is at once, the engine's stock catching up)
    if (m.scrubTo != null && m.busy && m.solid && exactWanted()) return Math.max(0, Math.min(m.scrubTo, m.session.segments));
    return m.pos;
  }

  function showRange() {
    // (a new playback being built: the old one shown as it is, its toolpath drawn as it was)
    if (!m.paths || !m.session || m.swapping) return;
    const n = m.session.segments;
    const at = Math.min(head(), n);
    const upTo = m.expanded && view.paths === "playhead" ? at : moving() ? at : n;
    const ahead = m.expanded && view.paths === "all" && moving() ? n - at : 0;
    m.moving = moving();
    for (const [played, rest] of Object.values(m.paths)) {
      played.geometry.setDrawRange(0, 2 * upTo);
      rest.geometry.setDrawRange(2 * at, 2 * ahead);
    }
  }

  /** The viewer's switches: toolpaths, rapids, the part (it turns under the tool without
   *  stock). */
  function applyLayers() {
    // (what is drawn may have changed: exactStep's `quiet`)
    m.layersGen = (m.layersGen || 0) + 1;
    const v = state.three;
    if (!v || v.failed || !v.groups.work) return;
    // (Mar: a replan clears the toolpaths and draws them again as they are planned: see app.js
    // pathsCovered)
    const covered = !!window.__marcam.pathsCovered?.(m.pathsOf);
    for (const o of m.paths?.cut || []) o.visible = view.paths !== "off" && !covered;
    for (const o of m.paths?.rapid || []) o.visible = view.paths !== "off" && view.rapids && !covered;
    // the stock as the toggle says at once (while the playback is made again without it)
    // (the exact stock, once there, instead of the tri-dexel's tiles: see ensureExact)
    // (the exact stock once drawn whole for the view as it is; the tiles meanwhile, or at rest
    // the background simulation's stock)
    const meshed = exactWanted() && !!m.meshShown;
    const exact = exactWanted() && (!!m.exact.showing || meshed);
    // (at rest with material left on: never the playback's tiles in the operations' colours,
    // the stock coloured by material left shown instead while the view moves)
    if (m.stockMesh) m.stockMesh.visible = stockOn() && !exact && !(!m.expanded && (view.left || view.finish));
    if (m.exact) m.exact.quad.visible = exact && !meshed;
    if (m.exactMesh) for (const g of [m.exactMesh.group, m.exactMesh.patch]) g.visible = meshed && m.meshShown === g;
    // (the surface bake: what the stock's mesh is coloured by, gpu/bake.js)
    if (m.exactMesh?.bake) m.exactMesh.bake.on.value = meshed ? bakeMode(m.meshShown) : 0;
    // (after the mesh is set: the legend is not waiting while the mesh shows the scallop)
    finishWaiting();
    if (v.groups.simFinal && exact && !m.expanded) v.groups.simFinal.visible = false;
    if (m.ghost) m.ghost.visible = stockOn() && $("simGhost").checked;
    // at rest with the stock on: the background simulation's stock instead of the part
    // (and only while it is in the scene, shown)
    const inView = (o) => { for (let x = o; x; x = x.parent) if (!x.visible) return false; let p = o; while (p?.parent) p = p.parent; return p === v.scene; };
    const finalStock = !m.expanded && stockOn() && (!!v.groups.simFinal?.children.length || exact) && !m.editing && inView(v.groups.machining);
    // (the stock simulated along drawn: it stands for the part and its outline; turned off, the part
    // is back. Mar: the part gone for good once the playback had been played with the stock)
    const ownStock = !!m.stock && stockOn();
    for (const c of v.groups.work.children) {
      if (c.userData.copy === "part") c.visible = view.part && !finalStock && !ownStock;
      // (Mar: the stock's outline gone as soon as a plan was shown: drawn only with the playback aside)
      else if (c.userData.copy === "outline") c.visible = view.outline && (view.part || view.stock) && !finalStock && !ownStock;
    }
  }

  /** The selected operation's toolpath stands out: the others dimmed, or (Only) not drawn. */
  function applySelection() {
    if (!m.paths || !m.pathBase || !m.session) return;
    const sel = state.tree?.selected || null;
    const ids = {};
    for (const o of m.session.ops) ids[o.tag] = o.project_id;
    const p = m.session.path;
    const n = m.session.segments;
    const geo = m.paths.cut[0].geometry;
    const pos = geo.attributes.position.array, col = geo.attributes.color.array;
    const { pos: pos0, col: col0 } = m.pathBase;
    for (let k = 0; k < n; k++) {
      const tag = p[7 * k + 6];
      const other = sel && ids[tag] !== sel;
      for (let j = 0; j < 6; j++) {
        col[6 * k + j] = other ? col0[6 * k + j] * 0.3 + 0.08 : col0[6 * k + j];
        // (only the selected one: the others' segments folded to a point)
        pos[6 * k + j] = other && view.only ? pos0[6 * k + (j % 3) + 3] : pos0[6 * k + j];
      }
    }
    geo.attributes.position.needsUpdate = true;
    geo.attributes.color.needsUpdate = true;
  }

  /** At rest with the stock on: the background simulation's last stock, in the part's frame. */
  function showFinalStock() {
    const v = state.three;
    if (!v || v.failed || !v.groups.machining) return;
    if (!v.groups.simFinal) {
      v.groups.simFinal = new v.THREE.Group();
      v.groups.machining.add(v.groups.simFinal);
    }
    // (Mar: "the part is gone and I can't get it back") a playback made again since: the
    // stock goes with the one shown, never left on the old one (out of the scene, the part
    // stepping aside for a stock no one sees)
    if (v.groups.simFinal.parent !== v.groups.machining) v.groups.machining.add(v.groups.simFinal);
    const want = !m.expanded && stockOn() && !partScreen() && state.sim ? state.sim : null;
    // (Mar: "unclear what it's displaying") the stock shown but not simulated yet: the bar as
    // it starts (the setup's stock, solid), never an empty view; the simulated one in its
    // place when it lands
    const bar = !m.expanded && stockOn() && !partScreen() && !state.sim ? v.groups.stock : null;
    const key = want ? `${view.left}|${view.leftLo}|${view.leftHi}|${idOf(want)}` : bar ? `bar|${v.modelKey}|${bar.children.length}` : null;
    if (m.finalKey !== key || (want && !v.groups.simFinal.children.length)) {
      m.finalKey = key;
      for (const c of [...v.groups.simFinal.children]) {
        v.groups.simFinal.remove(c);
        disposeTree(c);
      }
      const last = want?.stocks?.[want.stocks.length - 1];
      if (last && simMeshOf) v.groups.simFinal.add(simMeshOf(v.THREE, want, last, { left: view.left, leftLo: view.leftLo, leftHi: view.leftHi }));
      else if (bar) {
        const mat = new v.THREE.MeshStandardMaterial({ color: new v.THREE.Color(...uncut()), roughness: 0.55, metalness: 0.15 });
        // (the stock group's solids, not its edge lines nor a carried piece's guide)
        bar.traverse((o) => {
          if (!o.isMesh || o.userData.guide) return;
          o.updateWorldMatrix(true, false);
          const g = o.geometry.clone().applyMatrix4(o.matrixWorld);
          const mesh = new v.THREE.Mesh(g, mat);
          mesh.userData.bar = true;
          v.groups.simFinal.add(mesh);
        });
      }
      applyLayers();
    }
    v.groups.simFinal.visible = (!!want || !!bar) && !m.editing && !((m.exact?.quad.visible || m.exactMesh?.seen) && !m.expanded);
  }

  /** Only the machining view while it is open. */
  function showMachining(on) {
    const v = state.three;
    if (!v || v.failed) return;
    if (v.groups.machining) v.groups.machining.visible = on;
    // the view without the playback: as the corner toggles say (none of it while it shows)
    if (window.__marcam.legacyLayers) window.__marcam.legacyLayers();
    else for (const k of ["part", "stock", "sim", "path", "tool"]) v.groups[k].visible = !on;
  }

  /** Tool model: shank + cutting end, tip at the origin, axis +Z (the spindle). */
  function toolModel(THREE, t) {
    const grp = new THREE.Group();
    const mat = new THREE.MeshStandardMaterial({ color: colorNum("tool"), metalness: 0.6, roughness: 0.35 });
    const d = t?.diameter ?? 3.175;
    const R = d / 2;
    const flute = Math.max(t?.flute_length ?? 8, 2);
    const add = (geo, z) => {
      const mesh = new THREE.Mesh(geo.rotateX(Math.PI / 2), mat);
      mesh.position.z = z;
      grp.add(mesh);
    };
    if (t?.kind === "vbit") {
      const h = R / Math.tan(((t.angle ?? 90) * Math.PI) / 360);
      // ConeGeometry's apex is at +Y; turned -90deg about X it points down (-Z): tip at 0
      const cone = new THREE.Mesh(new THREE.ConeGeometry(R, h, 32).rotateX(-Math.PI / 2), mat);
      cone.position.z = h / 2;
      grp.add(cone);
      add(new THREE.CylinderGeometry(R, R, 20, 32), h + 10);
    } else if (t?.kind === "ball") {
      const ball = new THREE.Mesh(new THREE.SphereGeometry(R, 24, 16), mat);
      ball.position.z = R;
      grp.add(ball);
      add(new THREE.CylinderGeometry(R, R, flute + 20 - R, 32), R + (flute + 20 - R) / 2);
    } else {
      add(new THREE.CylinderGeometry(R, R, flute + 20, 32), (flute + 20) / 2);
    }
    return grp;
  }

  function placeTool() {
    // (as showRange: the old playback untouched while the new one is built)
    if (m.swapping) return;
    const v = state.three;
    // (every operation hidden: nothing to play, no tool to place; on a vise, the work square)
    if (v && !v.failed && m.session && !m.session.segments && m.xyz && v.groups.work) {
      m.angle = 0;
      v.groups.work.rotation.x = 0;
    }
    if (!v || v.failed || !m.session || !m.session.segments) return;
    const s = m.session;
    // (Mar: "the wrong playback speed", chunky when fast) the playhead: where the clock is
    // while playing, the stock catching up behind it; else the stock's place
    const at = head();
    // (the exact stock cut to the playhead, not to where the tiles have caught up)
    if (m.exact) m.exact.setCut(Math.max(0, Math.min(Math.floor(at), s.segments)));
    const k = Math.max(0, Math.min(at, s.segments) - 1);
    const p = s.path;
    // machine tool tip, A, rapid, tool, operation tag
    let [x, y, z, a, , toolNo, opTag] = p.subarray(7 * k, 7 * k + 7);
    // playing: part of the way along the move under way (it does not jump move to move)
    const f = m.playing && m.fracAt === at ? m.frac || 0 : 0;
    if (f > 0 && at < s.segments && at > 0) {
      const q = p.subarray(7 * at, 7 * at + 7);
      if (q[5] === toolNo) {
        x += (q[0] - x) * f;
        y += (q[1] - y) * f;
        z += (q[2] - z) * f;
        a += (q[3] - a) * f;
      }
    }
    if (toolNo !== m.toolNumber) {
      const tm = v.groups.toolModel;
      for (const c of [...tm.children]) {
        tm.remove(c);
        disposeTree(c);
      }
      tm.add(toolModel(v.THREE, s.tools.find((t) => t.number === toolNo)));
      m.toolNumber = toolNo;
    }
    const op = s.ops.find((o) => o.tag === opTag);
    const where = m.xyz ? `X${x.toFixed(1)} Y${y.toFixed(1)} Z${z.toFixed(2)}` : y ? `A${a.toFixed(1)} · Y${y.toFixed(2)} Z${z.toFixed(2)}` : `A${a.toFixed(1)}`;
    // the work turns by A (right-handed about +X; 0 on a vise); the tool stands at its tip
    m.angle = (a * Math.PI) / 180;
    v.groups.work.rotation.x = m.angle;
    v.groups.toolModel.position.set(x, y, z);
    // the tool: during playback (Tool on), never at rest
    v.groups.toolModel.visible = !!m.expanded && view.tool;
    syncFrame();
    showRange();
    const clock = s.times?.length ? ` · ${fmtClock(timeAt(at))} / ${fmtClock(s.times[s.times.length - 1])}` : "";
    if (m.playing) $("simScrub").value = String(at);
    $("simLabel").textContent = `move ${at.toLocaleString("en")} / ${s.segments.toLocaleString("en")}${clock}${op ? ` · ${op.program}: ${op.kind.replace(/_/g, " ")}` : ""} · ${where} · ${m.stock ? (m.gpu ? "GPU" : "CPU") : "no stock"}${m.note ? ` · ${m.note}` : ""}`;
    renderSimProgress();
  }

  /** (Mar: "It's also very unclear as to what its displaying and when it's still rendering.
   *  I think the progress bar should be used to visualize what has been rendered / simulated
   *  and what is still to go") The playback's bar: the stock simulated so far filled, where
   *  it is still being simulated to striped, the rest plain; and a word of what is shown: the
   *  stock simulating (how far), the smooth 3D stock being made, or ready. */
  function renderSimProgress() {
    const bar = $("simScrub");
    const s = m.session;
    if (!bar) return;
    const n = s?.segments || 0;
    const pct = (k) => (n ? Math.max(0, Math.min(100, (100 * k) / n)) : 0);
    const done = m.stock ? pct(m.pos) : 0;
    const want = m.stock && m.busy ? pct(Math.max(m.target ?? m.pos, m.pos)) : done;
    bar.style.setProperty("--sim-done", `${done.toFixed(2)}%`);
    bar.style.setProperty("--sim-want", `${want.toFixed(2)}%`);
    bar.classList.toggle("sim-progress", !!m.stock);
    // what is shown, in words
    const ring = window.__marcam.simRing;
    const sim = state.sim;
    let say = "";
    if (m.stock && m.busy) say = `Simulating the stock along the playback: ${Math.round(done)}% of the moves, to ${Math.round(want)}%`;
    else if (ring?.active) {
      const t = (performance.now() - ring.t0) / 1000;
      // (the work done when the engine says it; else the time estimate)
      say = ring.work != null ? `Simulating the stock: ${Math.round(100 * ring.work)}%` : ring.estimate > 0 ? `Simulating the stock: ${Math.min(97, Math.round((100 * t) / ring.estimate))}%` : "Simulating the stock...";
    } else if (sim?.surfacing) say = `The stock in 3D: being made${sim.surfaceWork != null ? `, ${Math.round(100 * sim.surfaceWork)}%` : ""} (the stock shown meanwhile is the quick one)`;
    else if (sim?.surface) say = "Ready: the stock in 3D";
    else if (sim) say = "Ready";
    let el = $("simProgress");
    if (!el) {
      el = document.createElement("div");
      el.id = "simProgress";
      el.className = "small sim-progress-label";
      el.setAttribute("role", "status");
      $("simLabel")?.after(el);
    }
    if (el.textContent !== say) el.textContent = say;
  }

  /** Apply a sim_seek result: rows changed -> update vertices and colours in place. */
  /** Tiles of the stock in 3D into `grp` (made or made again; an empty one gone). */
  function solidTiles(THREE, grp, tiles) {
    // (each vertex in the colour of the operation that last cut there, as the radial stock was)
    const mat = m.tileMat || (m.tileMat = new THREE.MeshStandardMaterial({ vertexColors: true, roughness: 0.55, metalness: 0.15 }));
    for (const t of tiles || []) {
      const key = t.key.join(",");
      const old = m.tiles.get(key);
      if (old) {
        grp.remove(old);
        old.geometry.dispose();
        m.tiles.delete(key);
      }
      const pos = f32(t.positions);
      if (!pos.length) continue;
      const idx = t.indices instanceof Uint32Array ? t.indices : (() => {
        const ib = b64ToBytes(t.indices);
        return new Uint32Array(ib.buffer, ib.byteOffset, ib.byteLength / 4);
      })();
      const g = new THREE.BufferGeometry();
      g.setAttribute("position", new THREE.BufferAttribute(pos, 3));
      const ops = t.ops ? u16(t.ops) : null;
      const col = new Float32Array(pos.length);
      for (let k = 0; k < pos.length / 3; k++) col.set(colorOf(ops ? ops[k] : 0), 3 * k);
      g.setAttribute("color", new THREE.BufferAttribute(col, 3));
      g.setIndex(new THREE.BufferAttribute(idx, 1));
      // (its normals from the worker; made here only when it sent none)
      if (t.normals?.length === pos.length) g.setAttribute("normal", new THREE.BufferAttribute(t.normals, 3));
      else g.computeVertexNormals();
      const mesh = new THREE.Mesh(g, mat);
      mesh.userData.tile = key;
      mesh.userData.ops = ops;
      grp.add(mesh);
      m.tiles.set(key, mesh);
    }
  }

  function applyRows(res) {
    m.pos = res.pos;
    if (res.tiles) {
      const v = state.three;
      if (m.solid && m.stockMesh && v && !v.failed) solidTiles(v.THREE, m.stockMesh, res.tiles);
      else if (m.solid && m.session?.solid) {
        // (no stock drawn yet, as on reopening: the tiles kept, each replacing its key, for the scene)
        const by = new Map((m.session.solid.tiles || []).map((t) => [t.key.join(","), t]));
        for (const t of res.tiles) by.set(t.key.join(","), t);
        m.session.solid.tiles = [...by.values()];
      }
      if (!m.playing) $("simScrub").value = String(shownAt());
      placeTool();
      return;
    }
    if (res.rows) {
      // the engine mirror first (rows of C cells), then the display rows they fall in; the
      // WASM playback sends base64, the GPU one typed arrays
      const { C } = dims();
      const [r0] = res.rows;
      const h = f32(m.xyz ? res.z : res.r);
      const op = u16(res.op);
      // (rows of a playback since replaced, another grid: dropped, never written past it)
      if (r0 * C + h.length > m.r.length || r0 * C + op.length > m.op.length) return;
      m.r.set(h, r0 * C);
      m.op.set(op, r0 * C);
    }
    const k = m.stride;
    if (res.rows && m.stockMesh && m.xyz) {
      // display rows are Y rows; vertex v is display cell v (the walls share those vertices)
      const [j0, j1] = res.rows.map((r) => Math.floor(r / k));
      fillRows(j0, j1);
      const { nx } = m.dgrid;
      const pos = m.stockMesh.geometry.attributes.position.array;
      const col = m.stockMesh.geometry.attributes.color.array;
      for (let v = j0 * nx; v < (j1 + 1) * nx; v++) {
        pos[3 * v + 2] = m.dr[v];
        col.set(colorOf(m.dop[v]), 3 * v);
      }
      if (m.wallMid) {
        const [lo, hi] = [j0 * nx, (j1 + 1) * nx];
        for (let t = 0; t < m.wallMid.length; t += 2) {
          const v = m.wallMid[t];
          if (v >= lo && v < hi) pos[3 * m.wallMid[t + 1] + 2] = Math.max(m.blockBottom, m.dr[v] - WALL_BAND);
        }
      }
      m.stockMesh.geometry.attributes.position.needsUpdate = true;
      m.stockMesh.geometry.attributes.color.needsUpdate = true;
      blockNormals(m.stockMesh.geometry, j0 - 1, j1 + 1);
    } else if (res.rows && m.stockMesh) {
      const [i0, i1] = res.rows.map((r) => Math.floor(r / k));
      fillRows(i0, i1);
      const { na, nx } = m.dgrid;
      const pos = m.stockMesh.geometry.attributes.position.array;
      const col = m.stockMesh.geometry.attributes.color.array;
      const setV = (vi, i, j, paint = true) => {
        const k = i * na + j;
        const phi = ((j + 0.5) * 2 * Math.PI) / na;
        pos[3 * vi + 1] = m.dr[k] * Math.cos(phi);
        pos[3 * vi + 2] = m.dr[k] * Math.sin(phi);
        if (!paint) return;
        const c = colorOf(m.dop[k]);
        col[3 * vi] = c[0];
        col[3 * vi + 1] = c[1];
        col[3 * vi + 2] = c[2];
      };
      for (let i = i0; i <= i1; i++) for (let j = 0; j < na; j++) setV(i * na + j, i, j);
      // end caps repeat the first and last rings
      // (their faces in the stock's own colour: only moved)
      if (i0 === 0) for (let j = 0; j < na; j++) setV(nx * na + j, 0, j, false);
      if (i1 === nx - 1) for (let j = 0; j < na; j++) setV(nx * na + na + 1 + j, nx - 1, j, false);
      m.stockMesh.geometry.attributes.position.needsUpdate = true;
      m.stockMesh.geometry.attributes.color.needsUpdate = true;
      barNormals(m.stockMesh.geometry, i0 - 1, i1 + 1);
    }
    if (!m.playing) $("simScrub").value = String(shownAt());
    placeTool();
  }

  /** The block's top normals over display rows j0..j1 only (from the neighbouring cells:
   *  the whole mesh's normals each frame took most of a frame on a large block). The walls
   *  and bottom keep theirs. */
  function blockNormals(g, j0, j1) {
    const { nx, ny, cell } = m.dgrid;
    const nrm = g.attributes.normal.array;
    const z = m.dr;
    j0 = Math.max(0, j0);
    j1 = Math.min(ny - 1, j1);
    for (let j = j0; j <= j1; j++) {
      const jm = Math.max(0, j - 1), jp = Math.min(ny - 1, j + 1);
      for (let i = 0; i < nx; i++) {
        // (the edge rows and columns border the walls: theirs stay as built)
        if (i === 0 || i === nx - 1 || j === 0 || j === ny - 1) continue;
        const k = j * nx + i;
        const zx = (z[k + 1] - z[k - 1]) / (2 * cell);
        const zy = (z[jp * nx + i] - z[jm * nx + i]) / ((jp - jm) * cell);
        const l = Math.hypot(zx, zy, 1);
        nrm[3 * k] = -zx / l;
        nrm[3 * k + 1] = -zy / l;
        nrm[3 * k + 2] = 1 / l;
      }
    }
    g.attributes.normal.needsUpdate = true;
  }

  /** The bar's normals over display rings i0..i1 only (a surface of revolution r(x, phi)). */
  function barNormals(g, i0, i1) {
    const { na, nx, dx } = m.dgrid;
    const nrm = g.attributes.normal.array;
    const r = m.dr;
    const dphi = (2 * Math.PI) / na;
    i0 = Math.max(0, i0);
    i1 = Math.min(nx - 1, i1);
    for (let i = i0; i <= i1; i++) {
      const im = Math.max(0, i - 1), ip = Math.min(nx - 1, i + 1);
      for (let j = 0; j < na; j++) {
        const k = i * na + j;
        const rr = r[k];
        const rx = ip > im ? (r[ip * na + j] - r[im * na + j]) / ((ip - im) * dx) : 0;
        const rp = (r[i * na + ((j + 1) % na)] - r[i * na + ((j + na - 1) % na)]) / (2 * dphi);
        const phi = (j + 0.5) * dphi;
        const c = Math.cos(phi), s = Math.sin(phi);
        // T_phi x T_x, T_x = (1, rx c, rx s), T_phi = (0, rp c - r s, rp s + r c): outward
        const ty = rp * c - rr * s, tz = rp * s + rr * c;
        const nX = ty * rx * s - tz * rx * c, nY = tz, nZ = -ty;
        const l = Math.hypot(nX, nY, nZ) || 1;
        nrm[3 * k] = nX / l;
        nrm[3 * k + 1] = nY / l;
        nrm[3 * k + 2] = nZ / l;
      }
    }
    g.attributes.normal.needsUpdate = true;
  }

  /** (Mar: "if you click a specific one, it should go to that location and time in the sim")
   *  The playback at move `move` of program `prog`: open and unfolded, played up to it (the
   *  stock as it was then), the tool there, and the view turned to look at it. Returns the
   *  segment, or null. */
  async function jumpTo(prog, move) {
    for (let i = 0; i < 300 && !m.session; i++) await new Promise((r) => setTimeout(r, 100));
    if (!m.session) return null;
    if (!m.expanded) await expand();
    const s = m.session;
    if (!s.moves) return null;
    const starts = s.program_starts || [0];
    const from = starts[prog] ?? 0;
    const to = prog + 1 < starts.length ? starts[prog + 1] : s.segments;
    let lo = from, hi = to;
    while (lo < hi) {
      const mid = (lo + hi) >> 1;
      if (s.moves[mid] < move) lo = mid + 1;
      else hi = mid;
    }
    const k = Math.min(lo, to - 1);
    if (k < from) return null;
    if (m.playing) $("simPlay").click();
    await seek(k + 1);
    for (let i = 0; i < 600 && m.busy; i++) await new Promise((r) => setTimeout(r, 50));
    $("simScrub").value = String(m.pos);
    placeTool();
    // (the one camera move here, asked for: the view's centre onto the tool, as far away)
    const v = state.three;
    if (v && !v.failed && v.groups.toolModel) {
      const p = v.groups.toolModel.getWorldPosition(new v.THREE.Vector3());
      const d = p.clone().sub(v.controls.target);
      v.camera.position.add(d);
      v.controls.target.copy(p);
      v.controls.update();
      window.__marcam.kickView?.();
    }
    syncFrame();
    return { segment: k, pos: m.pos };
  }

  // ---- the 3D stock's snapshots, built in the background (Mar: a 10 s scrub to the middle
  // of the impeller): a long jump plays on from the nearest, the job's replay cost cut in
  // equal parts. In the simulating worker, a little at a time while nothing else runs there
  // or anywhere (planning, the background simulation; its 3D extras may go on) and nothing
  // plays: a scrub waits a step at most.
  const WARM_MS = 40;
  const SNAPSHOT_SAVES_MS = 750;
  const EXTRAS = new Set(["simSurface", "simHeavy"]);
  // (the exact picture's own work, in the pool's workers "mesh0", "mesh1"...: exactMesh, exactPatch,
  // exactCast. It never waits for the snapshots and asks again for as long as the playback sits, so
  // waiting for it starved them: 62.5 s with the exact picture on, 4.0 s off, on the knob in a real
  // window, 2026-12-23)
  const isMeshWorker = (w) => /^mesh\d+$/.test(w || "");
  /** The engine calls `calls` (see inFlight) the snapshots wait behind: not the background
   *  simulation's 3D extras, nor anything in the exact picture's mesh workers. */
  const warmBlockers = (calls) => (calls || []).filter((c) => !EXTRAS.has(c.cmd) && !isMeshWorker(c.worker));
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  /** The memory the snapshots may hold, MB: by the device's (where the browser says it). */
  function snapshotMb() {
    const gb = navigator.deviceMemory;
    return !gb || gb >= 8 ? 256 : gb >= 4 ? 160 : gb >= 2 ? 96 : 48;
  }
  async function warmSnapshots(session) {
    if (m.warming === session) return;
    m.warming = session;
    // (the budget each call plays, in the engine's cost: so that a call takes about WARM_MS;
    // and the rate it went at, cost per ms: a snapshot no closer than SNAPSHOT_SAVES_MS of
    // playing to the last, none in a job quicker than that to play whole)
    let budget = (session.solid?.cost || 0) / 2000 || 1e5;
    // (the rate from the median of the first calls', then kept: it varies call to call by a
    // half, and the snapshots' places moved with it)
    const rates = [];
    let rate = null;
    try {
      while (m.session === session && m.stock && m.solid) {
        // (not behind the background simulation's 3D extras, the material left in 3D and the
        // overload check: minutes on the impeller, in a worker of their own)
        const busy = m.busy || m.playing || document.hidden || warmBlockers(window.__marcam.inFlight?.()).length > 0;
        if (busy) {
          await sleep(250);
          continue;
        }
        const t0 = performance.now();
        const asked = Math.max(1, Math.round(budget));
        // (m.snapshotSavesMs: a test's knob, the knob's short job given snapshots to build)
        const { result } = await engine("simWarm", asked, rate ? { min_spacing: rate * (m.snapshotSavesMs ?? SNAPSHOT_SAVES_MS) } : {});
        const ms = performance.now() - t0;
        // (a call that played little says little: messages and setting up are most of it)
        if (ms > 10 && rate == null) {
          rates.push(asked / ms);
          if (rates.length === 5) rate = rates.sort((a, b) => a - b)[2];
        }
        if (m.session !== session) break;
        m.snapshots = result.snapshots || [];
        m.snapshotInfo = { wanted: result.wanted, mb: result.mb, ms, rate };
        if (!result.more) break;
        budget *= Math.min(4, Math.max(0.25, WARM_MS / Math.max(1, ms)));
        await sleep(15);
      }
    } catch {
      // the playback gone with its worker (cancelled, a new plan): made again when opened
    } finally {
      if (m.warming === session) m.warming = null;
    }
  }

  const SEEK_CHUNK = 4000;
  async function seek(n) {
    if (!m.session) return;
    // (the place asked for: a playback opened again meanwhile goes there)
    m.wanted = n;
    if (n !== m.scrubTo) m.scrubTo = null;
    // no stock: only the tool and the path move
    if (!m.stock) {
      m.pos = Math.max(0, Math.min(n, m.session.segments));
      // (2026-12-14, full-31: the playback opened with its stock, then Stock off, put back at its
      // start: Play went at once to the end, the clock taken from the place the stock had been
      // headed for, the end) the place asked for is where Play starts from
      m.target = m.pos;
      $("simScrub").value = String(m.pos);
      placeTool();
      return;
    }
    m.target = n;
    if (m.busy) return;
    m.busy = true;
    try {
      while (m.session && m.stock && m.target !== m.pos) {
        const session = m.session;
        // in steps of at most SEEK_CHUNK moves: a newer place asked for (a scrub during the
        // long run to the end) is taken up after the step under way, not after the whole run
        // (back: the engine starts again from the top)
        // (back, the slider still moving: a rewind runs the whole job again from the top, so
        // wait for it to rest a moment instead of chasing each place it passes)
        if (m.target < m.pos && performance.now() - (m.scrubAt || 0) < 150) {
          await new Promise((r) => setTimeout(r, 60));
          continue;
        }
        const goal = m.target;
        renderSimProgress();
        const from = goal < m.pos ? 0 : m.pos;
        // (back: the engine starts again from the top, run to the place in one go, so no
        // state on the way there is drawn; Mar's scrub glitch)
        // (on, with a snapshot built further on than a step: there in one go, the engine
        // playing from the nearest snapshot)
        const ahead = m.solid && goal > from && (m.snapshots || []).some((s) => s > from + SEEK_CHUNK && s <= goal);
        const want = (from === 0 && goal < m.pos) || ahead ? goal : Math.min(goal, from + SEEK_CHUNK);
        const before = m.pos;
        let result;
        if (m.gpu) {
          // on the GPU: run the segments, read back only the rows they touched
          const gpu = m.gpu;
          const rows = gpu.seek(want);
          result = { pos: gpu.pos, rows: null };
          if (rows) {
            const { h, op } = gpu.decode(await gpu.readRows(rows[0], rows[1]));
            result = { pos: gpu.pos, rows, [m.xyz ? "z" : "r"]: h, op };
          }
        } else {
          result = (await engine("simSeek", want)).result;
        }
        // closed while the engine worked: nothing to show; another opened meanwhile (the
        // playback opened again after a plan): on to the place asked for in that one
        if (!m.session) break;
        if (m.session !== session) continue;
        if (!result) break;
        if (result.snapshots) m.snapshots = result.snapshots;
        applyRows(result);
        // (the engine stopped short, at the end of the program: done; short of the place
        // otherwise, on with the next step: a scrub was left stopped half-way, the playhead
        // jumping there later by itself)
        if (m.pos === before || m.pos >= session.segments) break;
      }
    } catch (e) {
      // cancelled, or a newer plan (the playback went with the engine's worker, and a seek
      // still on its way found the new worker without one): nothing more to show here, the
      // playback made again goes to the place asked for
      if (!["cancelled", "superseded", "replanning"].includes(e.message) && !/no playback open/.test(e.message)) throw e;
    } finally {
      m.busy = false;
    }
  }

  /** Open (or open again, at the same place) the playback. `opts.auto`: by itself after a
   *  plan (nothing asked, the status left alone, at the end the first time). */
  async function open(opts = {}) {
    m.openedFor = state.result;
    if (!opts.auto) showError("");
    // (the exact stock's program built ahead, while the engine plays the job: see ensureExact)
    getThree().then((v) => v && !v.failed && v.renderer.capabilities.isWebGL2 && !softwareGl(v) && ExactStock.prewarm(v.THREE, v.renderer, v.camera, v.scene)).catch(() => {});
    let job;
    try {
      job = readJob();
    } catch (e) {
      return showError(e.message);
    }
    // one simulation at a time (the engine does one thing at a time, and two on the GPU at
    // once can stall it): after the one running
    if (!simLock) return openLocked(job, opts);
    // (what the status said before: put back if the playback is not drawn after all)
    if (!opts.auto) opts = { ...opts, before: [$("status").textContent, document.body.dataset.state] };
    return simLock.run("playback", () => {
      if (!opts.auto) setStatus("Opening machining simulation...", "busy");
      return openLocked(job, opts);
    }, { quiet: !!opts.auto });
  }

  async function openLocked(job, opts = {}) {
    try {
      return await openLocked1(job, opts);
    } finally {
      m.swapping = false;
    }
  }

  async function openLocked1(job, opts = {}) {
    // the stock simulated along while playing (Stock on); at rest only the tool and the path
    // (the stock shown then is the background simulation's)
    let stock = stockOn() && !!m.expanded;
    m.note = "";
    if (stock && opts.auto) {
      // opened by itself (after a plan): nothing asked; too long a simulation is not started
      try {
        const t = (await engine("simGrid", job, { ...(simOpts?.() || {}), libraries: libraries(), setup: job.schema_version === "0.2" ? state.tree?.setup : undefined, estimate: true }, state.mesh)).result.time;
        if (t?.seconds > 30) {
          stock = false;
          m.note = `stock not simulated: about ${Math.round(t.seconds)} s at this resolution (choose a coarser one, or turn stock off and on to start it anyway)`;
        }
      } catch {}
    } else if (stock && confirmSimRes && !(await confirmSimRes())) {
      setStatus("Machining simulation not started", "done");
      return;
    }
    const mine = epoch;
    // the same place when open again; the first time, the end (the whole job drawn)
    // (the place a seek under way is going to; else where it is: played on since a scrub, the
    // place it was scrubbed to is not where it is)
    const keep = m.open ? (m.busy && m.wanted != null ? m.wanted : m.pos) : (m.keepAt ?? Number.POSITIVE_INFINITY);
    m.keepAt = null;
    // open again (after a plan): the old playback stays shown, untouched, until the new one
    // is built at the same place, then swapped in (never a frame from its start)
    const reopening = m.open;
    try {
      const setup = job.schema_version === "0.2" ? state.tree?.setup : undefined;
      const machine = machineArg?.() ?? null;
      // (opened by itself after a plan: a newer plan makes it stale, and stops it)
      m.autoOpening = !!opts.auto;
      // (the exact stock's pieces made from the same plan, keyed by it)
      {
        const eo = { ...(simOpts?.() || {}), libraries: libraries(), setup };
        m.exactArgs = { job, opts: eo, key: JSON.stringify([eo.plan_key ?? null, setup ?? null, eo.hide ?? null, state.result?.programs?.length ?? 0]) + idOf(state.result) };
      }
      let result;
      try {
        ({ result } = await engine("simOpen", job, { ...(simOpts?.() || {}), libraries: libraries(), setup, machine: typeof machine === "string" ? machine : null, path_only: !stock, solid: stock, snapshot_mb: snapshotMb() }, state.mesh));
      } finally {
        m.autoOpening = false;
      }
      // (another setup chosen while it was made: the playback of the one before is not drawn in
      // its view, its stock over the part there for a moment; the new setup's plan opens its own)
      if (mine === epoch && setup !== (job.schema_version === "0.2" ? state.tree?.setup : undefined)) {
        if (opts.before && $("status").textContent === "Opening machining simulation...") setStatus(opts.before[0], state.planning ? "busy" : opts.before[1] === "busy" ? "done" : opts.before[1]);
        return;
      }
      result.path = f32(result.path);
      result.times = result.times ? f32(result.times) : null;
      result.moves = result.moves ? f32(result.moves) : null;
      if (reopening) m.swapping = true;
      m.session = result;
      m.stock = stock;
      m.snapshots = [];
      m.xyz = result.kind === "xyz";
      // (a vise's work never turned: no A left from a rotary playback before it, which with
      // nothing to play was never placed again; the knob in a vise drawn turned)
      if (m.xyz) m.angle = 0;
      m.pos = 0;
      // (2026-12-15, full-31's rerun: and the place it is headed for, the stock's start too, not the
      // old playback's: Play pressed before the new one was run to its place took its clock from
      // there, the end of the job, and stopped at once)
      m.target = 0;
      m.clock = null;
      m.gpu?.destroy();
      m.gpu = null;
      // (the place, within the new job: clamped if it got shorter)
      const at = Math.min(keep, result.segments);
      if (!stock) {
        if (mine !== epoch) return void (m.session = null);
        m.backend = "";
        renderLegend();
        m.pos = at;
        m.target = at;
        await buildScene();
        m.swapping = false;
        // (the new one's toolpath drawn to its place, its tool there)
        showRange();
        placeTool();
        $("simScrub").max = String(result.segments);
        $("simScrub").value = String(m.pos);
        $("simControls").classList.toggle("hidden", !m.expanded);
        m.open = true;
        document.body.dataset.machining = "open";
        renderToggles();
        if (keep) await seek(Math.min(keep, result.segments));
        if (!opts.auto) setStatus(`Playback: ${result.segments.toLocaleString("en")} moves, ${result.ops.length} operations, ${fmtClock(result.times?.[result.times.length - 1] || 0)} of machining (no stock)`, "done");
        // (the stock shown, the playback shut: the background simulation's stock, started
        // without a click; a project opened or an example loaded showed none until one)
        if (stockOn()) window.__marcam.statsInBackground?.();
        return;
      }
      // (the stock in 3D: tiles of its surface from the engine, no radial grid here)
      m.solid = !!result.solid;
      const n = m.solid ? 0 : m.xyz ? result.grid.nx * result.grid.ny : result.grid.nx * result.grid.na;
      m.r = new Float32Array(n).fill(m.xyz ? result.stock_box?.max[2] ?? 0 : result.stock_radius);
      // (a square, hex or rectangular bar: its radius at each angle)
      if (!m.solid && !m.xyz && result.stock_ring) for (let i = 0; i < result.grid.nx; i++) m.r.set(result.stock_ring, i * result.grid.na);
      // (a bar lying in the vise: each row from the bar's top there)
      if (m.xyz && result.stock_rows) result.stock_rows.forEach((z, j) => m.r.fill(z, j * result.grid.nx, (j + 1) * result.grid.nx));
      // (Mar's carry-through: a setup taking the cut piece of the one before, or a bar standing
      // in the vise) every cell as the stock starts, not a fresh bar
      if (result.stock_start) {
        const st = f32(result.stock_start);
        if (st.length === n) m.r.set(st);
      }
      m.op = new Uint16Array(n);
      m.stride = m.solid ? 1 : strideFor(DISPLAY_MAX);
      // the stock on the GPU when there is one and the engine offers the job to it
      const { gpu, why } = simGpu && !m.solid ? await simGpu() : { gpu: null, why: m.solid ? "the stock in 3D" : "" };
      let backend = `CPU (${why})`;
      if (gpu) {
        try {
          const { result: g } = await engine("gpuOpen", job, { ...(simOpts?.() || {}), libraries: libraries(), setup }, state.mesh);
          const same = m.xyz ? g.grid.nx === result.grid.nx && g.grid.ny === result.grid.ny : g.grid.nx === result.grid.nx && g.grid.na === result.grid.na;
          if (!same || g.input.seg_start.length === 0) throw new Error("grid mismatch");
          m.gpu = new GpuStock(gpu, g);
          if (m.gpu.segments !== result.segments) throw new Error(`segments ${m.gpu.segments} vs ${result.segments}`);
          backend = `GPU (${gpu.name})`;
        } catch (e) {
          m.gpu?.destroy();
          m.gpu = null;
          backend = `CPU (${e.message})`;
        }
      }
      if (mine !== epoch) {
        // the project was replaced meanwhile
        m.gpu?.destroy();
        m.gpu = null;
        m.session = null;
        return;
      }
      m.backend = backend;
      showBackend?.(backend);
      await engine("simSeek", 0);
      refreshHidden();
      renderLegend();
      if (reopening && at > 0) {
        // the stock run to the place first (into the engine's mirror only: the old scene
        // stays as it was), then built there
        m.stockMesh = null;
        await seek(at);
        if (m.session !== result) return;
      }
      await buildScene();
      m.swapping = false;
      showRange();
      placeTool();
      $("simScrub").max = String(result.segments);
      $("simScrub").value = String(m.pos);
      $("simControls").classList.toggle("hidden", !m.expanded);
      m.open = true;
      document.body.dataset.machining = "open";
      renderToggles();
      if (keep) await seek(Math.min(keep, result.segments));
      if (!opts.auto) setStatus(`Machining simulation: ${result.segments.toLocaleString("en")} moves, ${result.ops.length} operations`, "done");
      // the stock's numbers (material left, gouges, rapids through it): the batch simulation,
      // in the background
      window.__marcam.statsInBackground?.();
      // (and the 3D stock's snapshots, built when nothing else runs)
      if (m.solid) warmSnapshots(result);
    } catch (e) {
      // (the project went meanwhile, or a newer plan: nothing to say)
      if (e.message === "superseded" || e.message === "replanning") return;
      if (opts.auto) {
        // (opened by itself: the status line stays the person's)
        if (e.message !== "cancelled") showError(e.message);
        return;
      }
      if (e.message === "cancelled") return setStatus("Machining simulation cancelled", "done");
      showError(e.message);
      setStatus("Machining simulation failed", "error");
    }
  }

  function close() {
    m.playing = false;
    m.open = false;
    // (a playback cancelled from the ring in the view's corner, or lost with its worker, left
    // the controls folded away and the small play button hidden: both gone) folded, the play
    // button back to open it again
    m.expanded = false;
    setViewMode("plan");
    document.body.dataset.playback = "";
    window.__marcam.handles?.refresh?.();
    window.__marcam.partingHandles?.refresh();
    window.__marcam.rangeHandles?.refresh();
    window.__marcam.stockHandles?.refresh();
    m.gpu?.destroy();
    m.gpu = null;
    $("simControls").classList.add("hidden");
    $("simPlay").textContent = "Play";
    document.body.dataset.machining = "";
    showMachining(false);
    renderToggles();
  }

  /** A new project: close the playback and forget its session, GPU stock and meshes. */
  function reset() {
    m.openedFor = null;
    epoch++;
    close();
    dropExact();
    Object.assign(m, { session: null, r: null, op: null, pos: 0, target: 0, wanted: null, busy: false, stockMesh: null, ghost: null, dgrid: null, dr: null, dop: null, toolNumber: null, colors: {} });
    // (the play button disabled with the session gone: close drew it while it was there)
    renderToggles();
    $("opLegend").innerHTML = "";
    const v = state.three;
    if (v && !v.failed && v.groups.machining) {
      v.scene.remove(v.groups.machining);
      m.exactMesh?.group.removeFromParent();
      m.exactMesh?.patch.removeFromParent();
      disposeTree(v.groups.machining);
      delete v.groups.machining;
      delete v.groups.work;
      delete v.groups.toolModel;
    }
  }

  /** Rebuild the display at the stride for the current state (playing or at rest). */
  async function restride() {
    // (without stock there is no grid to show coarser while playing)
    if (!m.session || !m.stock || m.solid) return;
    const want = strideFor(m.playing ? PLAY_MAX : DISPLAY_MAX);
    if (want !== m.stride) {
      m.stride = want;
      await buildScene();
    }
  }

  /** Start the playing loop: one at a time (a Play pressed again, or Pause then Play within
   *  a frame, started a second one, and it played twice as fast). */
  function startLoop() {
    const id = (m.loopId = (m.loopId || 0) + 1);
    const step = (t) => {
      if (id !== m.loopId) return;
      if (frame(t)) requestAnimationFrame(step);
    };
    requestAnimationFrame(step);
  }

  /** One frame of playing: false when it stops. */
  function frame(t) {
    if (!m.playing) {
      m.head = null;
      // (paused: the tool where the stock is, at the move shown, not part of the way along
      // the next one; a fresh seek to that place draws the same)
      placeTool();
      restride();
      return false;
    }
    // (the playback being replaced after a plan: on once it is)
    if (!m.session || m.swapping) {
      m.last = t;
      return true;
    }
    const dt = Math.min(0.1, (t - (m.last || t)) / 1000);
    m.last = t;
    let next;
    if (m.session.times?.length) {
      // machine time runs `speed` times faster than the clock; the tool goes part of the way
      // along the move under way (placeTool), so a long move is seen, not jumped
      // (from where the playhead was put: Play pressed while the stock was still on its way there,
      // after a scrub, started from where the stock still was, the end of the job, and stopped
      // at once; full-16, Windows)
      if (m.clock == null) m.clock = timeAt(m.target ?? m.pos);
      m.clock += dt * speedFactor();
      const ts = m.session.times;
      // a move that goes nowhere (a tool change, a dwell) passes in a third of a second at
      // most: watching nothing move for its real length looks like a hang
      {
        const k = segmentsBy(m.clock);
        if (k < ts.length) {
          const p = m.session.path;
          // (the first move carries the program's start: its tool change)
          const still = k === 0 || (p[7 * k] === p[7 * k - 7] && p[7 * k + 1] === p[7 * k - 6] && p[7 * k + 2] === p[7 * k - 5] && p[7 * k + 3] === p[7 * k - 4]);
          if (still) m.clock = Math.max(m.clock, ts[k] - 0.3 * speedFactor() + dt * speedFactor());
        }
      }
      next = segmentsBy(m.clock);
      // (a run of moves that take no time: one at least each frame)
      const from = m.head ?? m.pos;
      if (next < ts.length && next === from && ts[next] <= timeAt(from)) next++;
      const t0 = timeAt(next), t1 = next < ts.length ? ts[next] : t0;
      m.frac = t1 > t0 ? Math.max(0, Math.min(1, (m.clock - t0) / (t1 - t0))) : 0;
      m.fracAt = next;
    } else {
      next = Math.round(m.pos + Math.max(1, 300 * speedFactor() * dt));
      m.frac = 0;
    }
    next = Math.min(m.session.segments, next);
    // the playhead goes where the clock is, every frame; the stock follows it (as far as the
    // engine has got: it catches up in the frames after, never holding the playhead back)
    m.head = next;
    if (next !== m.target || (!m.busy && next !== m.pos)) seek(next);
    placeTool();
    if (next >= m.session.segments && m.pos >= m.session.segments) {
      m.playing = false;
      m.head = null;
      $("simPlay").textContent = "Play";
      document.body.dataset.playing = "";
      restride();
      return false;
    }
    return true;
  }

  // opened again by hand: not open until the new playback is (at the same place)
  // (Playback: the controls open, the playback made again at the same place)
  $("simOpen").addEventListener("click", () => {
    m.expanded = true;
    setViewMode("sim");
    renderToggles();
    document.body.dataset.playback = "open";
    window.__marcam.handles?.refresh?.();
    window.__marcam.partingHandles?.refresh();
    window.__marcam.rangeHandles?.refresh();
    window.__marcam.stockHandles?.refresh();
    if (m.open) {
      m.keepAt = m.busy && m.wanted != null ? m.wanted : m.pos;
      m.open = false;
      document.body.dataset.machining = "";
    }
    open();
  });
  $("simClose").addEventListener("click", collapse);
  $("simPlay").addEventListener("click", () => {
    if (!m.session) return;
    m.playing = !m.playing;
    $("simPlay").textContent = m.playing ? "Pause" : "Play";
    document.body.dataset.playing = m.playing ? "yes" : "";
    if (m.playing) {
      if (m.pos >= m.session.segments) seek(0);
      // (2026-12-15, full-31's rerun: its clock from the place it starts at; left at the end by a
      // play run out there, Play again went back to the end, the playhead never moving)
      m.clock = null;
      m.last = 0;
      m.head = null;
      restride().then(() => m.playing && startLoop());
    }
  });
  $("simStep").addEventListener("click", () => {
    m.clock = null;
    if (m.session) seek(Math.min(m.session.segments, m.pos + 1));
  });
  // (dragged with the pointer, it snaps to an operation's start near it; Mar: the arrow keys on the
  // bar itself still step it one move)
  let barHeld = false;
  $("simScrub").addEventListener("pointerdown", () => (barHeld = true));
  window.addEventListener("pointerup", () => (barHeld = false), true);
  $("simScrub").addEventListener("input", () => {
    const v = +$("simScrub").value;
    scrubTo(barHeld ? snapped(v) : v);
  });
  $("simPrevOp").addEventListener("click", () => opJump(-1));
  $("simNextOp").addEventListener("click", () => opJump(1));
  $("simEnd").addEventListener("click", () => {
    m.clock = null;
    if (m.session) seek(m.session.segments);
  });
  $("simSpeed").addEventListener("input", () => {
    showSpeed();
    remember("marcam.playSpeed", $("simSpeed").value);
  });
  // the older switches (scripts set them): as their toggles
  $("simStock").addEventListener("change", () => {
    if ($("simStock").checked !== view.stock) toggle("stock");
  });
  $("simGhost").addEventListener("change", () => m.ghost && (m.ghost.visible = $("simGhost").checked));
  $("showRapids").addEventListener("change", () => {
    if ($("showRapids").checked !== view.rapids) toggle("rapids");
  });
  $("showPart").addEventListener("change", () => {
    if ($("showPart").checked !== view.part) toggle("part");
  });
  $("opLegend").addEventListener("input", (ev) => {
    const inp = ev.target.closest("input[type=color]");
    if (!inp) return;
    const tag = +inp.dataset.tag;
    m.colors[tag] = hexToRgb(inp.value);
    renderOpStrip();
    const o = m.session.ops.find((x) => x.tag === tag);
    const saved = savedColors();
    saved[opKey(o)] = inp.value;
    try {
      localStorage.setItem("marcam.opColors", JSON.stringify(saved));
    } catch {}
    // recolour every vertex from the tag mirror
    m.exact?.recolor(colorOf);
    if (m.solid) {
      for (const t of m.tiles?.values() || []) {
        const col = t.geometry.attributes.color.array;
        const ops = t.userData.ops;
        for (let k = 0; k < col.length / 3; k++) col.set(colorOf(ops ? ops[k] : 0), 3 * k);
        t.geometry.attributes.color.needsUpdate = true;
      }
    } else if (m.stockMesh && m.xyz) {
      const col = m.stockMesh.geometry.attributes.color.array;
      for (let k = 0; k < m.dop.length; k++) col.set(colorOf(m.dop[k]), 3 * k);
      m.stockMesh.geometry.attributes.color.needsUpdate = true;
    } else if (m.stockMesh) {
      const { na, nx } = m.dgrid;
      const col = m.stockMesh.geometry.attributes.color.array;
      const paint = (vi, k) => col.set(colorOf(m.dop[k]), 3 * vi);
      for (let k = 0; k < nx * na; k++) paint(k, k);
      // (the ends: the stock's own colour)
      const u = uncut();
      for (let j = 0; j < na; j++) {
        col.set(u, 3 * (nx * na + j));
        col.set(u, 3 * (nx * na + na + 1 + j));
      }
      m.stockMesh.geometry.attributes.color.needsUpdate = true;
    }
  });

  /** The engine's worker was ended (a cancel): its playback is gone, so this one closes. */
  function lost(why) {
    // a newer plan (the playback being made for the last one stopped): what is shown stays
    // until the new playback replaces it, at the same place
    // (and one the person just unfolded, being opened again with the stock: closed here, its
    // controls folded and the playback after the plan came folded; ▶ pressed, nothing to see)
    if (why === "replanning" && (m.open || m.expanded)) {
      if (m.session) m.keepAt = m.busy && m.wanted != null ? m.wanted : m.pos;
      m.session = null;
      // (the play button as it is: nothing to play until the new playback; left enabled, a
      // press did nothing)
      renderToggles();
      return;
    }
    if (m.session || m.open) close();
    m.session = null;
    renderToggles();
  }

  /** The main view's objects the playback draws copies of, in its own frame (they turn with A):
   *  the part, and the stock as the setup starts with it (its outline). */
  const COPIED = { part: (v) => v.groups.part, outline: (v) => v.groups.stock };
  /** Copies of the main view's `kind` (all of them without): their geometry the main view's
   *  (never disposed here). The part's marked shared, as they always were (tests read them so). */
  function viewCopies(v, kind) {
    if (!kind) return Object.keys(COPIED).flatMap((k) => viewCopies(v, k));
    return (COPIED[kind](v)?.children || []).map((c) => {
      const k = c.clone(true);
      k.traverse((x) => (x.userData[kind === "part" ? "shared" : "borrowed"] = true));
      k.userData.src = c;
      k.userData.copy = kind;
      return k;
    });
  }

  /** The playback's copies of the part and of the stock's outline where they are: (Mar's knob)
   *  dragged off the axis, the part stayed drawn on it, the copies made when the playback was;
   *  its plan failing, for good. Placed as the main view's each frame, made again when its meshes
   *  are new (cheap: a compare while nothing moved). */
  function syncPartCopies(v) {
    const work = v.groups.work;
    if (!v.groups.part || m.swapping) return;
    let made = false;
    for (const kind of Object.keys(COPIED)) if (syncCopies(v, work, kind)) made = true;
    if (made) applyLayers();
  }
  /** One kind's copies (see syncPartCopies): true when made again. */
  function syncCopies(v, work, kind) {
    const copies = work.children.filter((c) => c.userData.copy === kind);
    const srcs = COPIED[kind](v)?.children || [];
    if (copies.length !== srcs.length || copies.some((k, i) => k.userData.src !== srcs[i])) {
      // (the main view's meshes made anew: copies of them; the old ones' geometry is the old
      // part's, not disposed here)
      for (const k of copies) work.remove(k);
      for (const k of viewCopies(v, kind)) work.add(k);
      return true;
    }
    for (const k of copies) {
      const c = k.userData.src;
      if (!k.position.equals(c.position) || !k.quaternion.equals(c.quaternion) || !k.scale.equals(c.scale)) {
        k.position.copy(c.position);
        k.quaternion.copy(c.quaternion);
        k.scale.copy(c.scale);
      }
    }
  }

  /** Whether the playback is open with no operation in the setup (a piece carried in). */
  const nothingToPlay = () => !!m.session && !m.session.segments && !state.result?.programs?.length;

  /** Whether the playback steps aside: a new operation's preview, placing tabs; picking on the
   *  model with the stock not shown and nothing being played. (Mar: "yes i want them") With the
   *  stock shown, or the playback's controls open, it stays, the faces to pick on over it. And with
   *  nothing to play (a piece carried in, no operation yet): until it is drawn exact. */
  function steppedAside() {
    const t = state.tree;
    if (t && (t.draft || t.tabMode || t.wcsPick)) return true;
    if (t?.picking && !m.expanded && !stockOn()) return true;
    return nothingToPlay() && !(exactWanted() && m.exact.showing);
  }

  /** Picking on the model, a new operation's preview, placing tabs: they are drawn in the
   *  part's own frame, so the work is shown at A0 (and the tool hidden) meanwhile. Called
   *  every frame (cheap). */
  function syncFrame() {
    const v = state.three;
    // the vise's jaws go with the part and the stock, a playback open or not
    if (v?.groups?.jaws) v.groups.jaws.visible = view.part || view.stock;
    if (!m.open || !v || v.failed || !v.groups.work) {
      state.tree?.showPicks?.();
      return;
    }
    syncPartCopies(v);
    // (a test's chosen layers, View hooks: they stand until it clears them)
    if (state.viewShow) {
      if (v.groups.machining) v.groups.machining.visible = false;
      return;
    }
    const t = state.tree;
    const editing = steppedAside();
    // the part and stock as they are (the playback steps aside), and back after (each
    // frame: other views set these too; while a new playback is built as well)
    const was = m.editing;
    m.editing = editing;
    showMachining(!editing);
    // (Mar's impeller, op3 selected, Material left on: its picked faces, drawn over the stock for the
    // camera as it is, hid the 0 to 0.3 mm colours, and while the view turned stood over a sharp
    // picture still of the view a few frames back, the stock looking see-through. Mar, 2026-12-05:
    // with Material left on the picks are never painted over the stock; they are back with it off)
    const left = !editing && !m.expanded && (view.left || view.finish);
    t?.showPicks?.({ over: !editing, hide: (!editing && !!m.playing) || left, angle: !editing && m.expanded ? m.angle || 0 : 0 });
    // (the part stands in for the simulated stock while that steps aside: as the toggles say)
    if (was !== editing) applyLayers();
    // (a new playback being built: the old one shown as it is meanwhile)
    if (m.swapping || !m.session) return;
    // at rest the part stands at A0 (the whole toolpath drawn on it); playing, it turns
    if (!editing) v.groups.work.rotation.x = m.expanded ? m.angle || 0 : 0;
    if (v.groups.toolModel) v.groups.toolModel.visible = !editing && !!m.expanded && view.tool;
    if (v.groups.jaws) v.groups.jaws.visible = view.part || view.stock;
    // the played/coming distinction ends a moment after the last scrub
    if (m.moving !== moving()) showRange();
    // the selection changed: its toolpath stands out
    const sel = `${t?.selected || ""}|${view.only}`;
    if (sel !== m.selKey) {
      m.selKey = sel;
      applySelection();
    }
    showFinalStock();
  }

  /** The colours changed (View > Colours): the open playback drawn again. */
  async function recolor() {
    if (!m.open || !m.session) return;
    m.toolNumber = null;
    // (the colours as the project has them now: an operation's swatch changed)
    renderLegend();
    await buildScene();
  }

  renderToggles();
  return { open, close, seek, jumpTo, renderSimProgress, reset, applyHidden, applyLayers, colorOf, lost, recolor, syncFrame, exactStep, expand, collapse, toggle, renderToggles, steppedAside, warmBlockers, exactSeen: () => !!(m.exact?.quad.visible || m.exactMesh?.seen), state: m };
}
