// The finish test (crates/marcam-core/src/finish_test.rs, finish_profile.rs): its wizard (the
// project of the block of domes and dishes for a tool and a material), its layout sheet, the grades read off the cut
// block, and the finish profile they give, kept with the tool in the tool library for that
// material. Adaptive finishing then takes it from there.

import { calcFeeds } from "./feeds.js";
import { changedValues, saidOf, scadParams, scadToStl } from "./scad.js";

/** (Mar) The plate the wizard cuts in a vise: this .scad, rendered at the person's stock and the
 *  ball's radius (its cells, walls and mark), kept with the part so it can be changed later. */
export const PLATE_SCAD = "../tests/fixtures/dome_grid/ballnose_plate_2x2.scad";
/** The wizard's plate fields: the .scad's variable each sets, and its label. */
const PLATE_FIELDS = [
  ["block_x", "Stock X (mm, 0: just big enough)", 0],
  ["block_y", "Stock Y (mm, 0: just big enough)", 0],
  ["block_h", "Stock thickness (mm, 0: just big enough)", 0],
  ["dome_d", "Dome and dish diameter (mm)", 4],
  ["cell", "Cell size (mm)", 10],
  ["cell_wall", "Wall between cells (mm)", 1.5],
  ["group_gap", "Wall between domes and dishes (mm)", 6],
  ["wall", "Outer walls (mm)", 6],
  ["depth_offset", "Dome tops below the top (mm)", 0.2],
  ["floor_t", "Floor under the cells (mm)", 1],
];

const esc = (s) => String(s ?? "").replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
const ZONES = [
  ["top", "Top"],
  ["uphill", "Uphill flank"],
  ["downhill", "Downhill flank"],
  ["sides", "Side flanks"],
  ["fillet", "Foot fillet"],
  ["floor", "Floor"],
];
/** A dish's zones, by the same names. */
const DISH_ZONES = [
  ["floor", "Rim"],
  ["uphill", "Uphill side"],
  ["downhill", "Downhill side"],
  ["sides", "Front and back"],
  ["top", "Bottom"],
];
/** Of a test cut by adaptive finishing itself (rows on the tops, rings round the sides). */
const CUT_ZONES = [
  ["top", "Top"],
  ["sides", "Sides"],
  ["fillet", "Foot fillet"],
  ["floor", "Floor"],
];
const CUT_DISH_ZONES = [
  ["floor", "Rim"],
  ["sides", "Sides"],
  ["top", "Bottom"],
];
const zonesOf = (test, dish) => (test.adaptive ? (dish ? CUT_DISH_ZONES : CUT_ZONES) : dish ? DISH_ZONES : ZONES);
const SCALE = [
  [5, "no lines visible"],
  [4, "lines only at a glancing light"],
  [3, "lines visible, not felt with a fingernail"],
  [2, "lines felt with a fingernail"],
  [1, "chatter, tearing or gouges"],
];
const PASSES = "The passes run along X, all the same way: from right to left (towards -X). Each dome's uphill flank is its right side, its downhill flank its left side, the side flanks are its front and back.";
const DISHES = "Dishes: the uphill side is the left one, the downhill side the right one.";
const MARK = "The step off the block's corner is by dome 1,1: put it at the front left.";
const BAR_MARK = "The notch in the collar at the free end is over dome 1 (A0): dome 2 and the rest come up as A turns on.";
/** What to know of a test: which way round, the passes' way. */
const told = (test) => (test.bar ? `${BAR_MARK} Each is cut by rotary adaptive finishing as it comes, at its own scallop and feed: rows on the tops, bottoms and the round, rings round the sides.` : test.adaptive ? `${MARK} Each is cut by adaptive finishing as it comes, at its own scallop and feed: rows along X on the tops, bottoms and flats, rings round the sides.` : `${MARK} ${PASSES}${test.dishes ? ` ${DISHES}` : ""}`);
const grids = (test) => (test.dishes ? [false, true] : [false]);
const whatOf = (dish) => (dish ? "Dish" : "Dome");

const num = (v) => String(+(+v).toPrecision(4));
const pct = (f) => `${Math.round(100 * f)}%`;
/** A dome's name on the block: its column along X, its row along Y, both from 1; on a bar its number
 *  round it, and the A it is under the tool at. */
const domeName = (test, c, r) => {
  const k = r * test.scallops.length + c;
  return test.bar ? `${k + 1} (A${Math.round((360 * k) / (test.scallops.length * test.feeds.length))})` : `${c + 1},${r + 1}`;
};

/** The block seen from above, every dome and dish with its settings (an SVG). */
export function layoutSvg(test) {
  if (test.bar) return barSvg(test);
  const nc = test.scallops.length, nr = test.feeds.length, gs = grids(test);
  const p = 130, m = 70, gw = nc * p + 2 * m, w = gs.length * gw, h = nr * p + 2 * m;
  let s = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${w} ${h}" width="100%" style="max-width:${w}px" font-family="sans-serif" role="img" aria-label="The block from above">`;
  // (its step: the corner by dome 1,1, front left)
  s += `<path d="M6 6 H${w - 6} V${h - 6} H46 L6 ${h - 46} Z" fill="none" stroke="currentColor" stroke-width="2"/>
    <path d="M6 ${h - 46} V${h - 6} H46 Z" fill="currentColor" opacity="0.35"/><text x="52" y="${h - 14}" font-size="12" fill="currentColor">step (front left)</text>`;
  gs.forEach((dish, g) => {
    const x0 = g * gw;
    s += `<rect x="${x0 + m - 22}" y="${m - 22}" width="${gw - 2 * m + 44}" height="${h - 2 * m + 44}" rx="10" fill="none" stroke="currentColor"/>`;
    if (test.dishes) s += `<text x="${x0 + m - 18}" y="${m - 30}" font-size="15" font-weight="bold" fill="currentColor">${dish ? "Dishes (cut in)" : "Domes (standing)"}</text>`;
    for (let r = 0; r < nr; r++)
      for (let c = 0; c < nc; c++) {
        const x = x0 + m + (c + 0.5) * p, y = h - m - (r + 0.5) * p;
        s += `<circle cx="${x}" cy="${y}" r="${0.4 * p}" fill="${dish ? "currentColor" : "none"}" fill-opacity="${dish ? 0.12 : 0}" stroke="currentColor" ${dish ? 'stroke-dasharray="5 3"' : ""}/>
          <text x="${x}" y="${y - 14}" font-size="15" font-weight="bold" text-anchor="middle" fill="currentColor">${test.dishes ? `${whatOf(dish)} ` : ""}${domeName(test, c, r)}</text>
          <text x="${x}" y="${y + 4}" font-size="12" text-anchor="middle" fill="currentColor">${num(test.scallops[c])} mm</text>
          <text x="${x}" y="${y + 20}" font-size="12" text-anchor="middle" fill="currentColor">${pct(test.feeds[r])} (${Math.round(test.feed * test.feeds[r])})</text>`;
      }
  });
  if (!test.adaptive) s += `<path d="M${w - m} 26 H${w - m - 110} m10 -6 l-10 6 l10 6" fill="none" stroke="currentColor" stroke-width="1.5"/><text x="${w - m - 112}" y="20" font-size="12" fill="currentColor">passes (-X)</text>`;
  s += `<text x="${w / 2}" y="${h - 14}" font-size="12" text-anchor="middle" fill="currentColor">X →</text></svg>`;
  return s;
}

/** The bar unrolled, its free end to the right, A0 at the bottom (an SVG). */
function barSvg(test) {
  const n = test.scallops.length * test.feeds.length, p = 130, w = 620, h = n * p + 60;
  let s = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${w} ${h}" width="100%" style="max-width:${w}px" font-family="sans-serif" role="img" aria-label="The bar unrolled">`;
  s += `<rect x="60" y="30" width="${w - 120}" height="${n * p}" fill="none" stroke="currentColor" stroke-width="2"/>
    <path d="M${w - 110} 30 V${30 + n * p} M110 30 V${30 + n * p}" stroke="currentColor" stroke-dasharray="3 4"/>
    <rect x="${w - 110}" y="${30 + (n - 0.5) * p - 10}" width="50" height="20" fill="currentColor" opacity="0.35"/><text x="${w - 85}" y="${30 + (n - 0.5) * p + 26}" font-size="12" text-anchor="middle" fill="currentColor">notch</text>
    <text x="${w - 58}" y="22" font-size="12" text-anchor="end" fill="currentColor">free end (X0)</text><text x="62" y="22" font-size="12" fill="currentColor">chuck</text>`;
  for (const dish of grids(test)) {
    const x = dish ? 200 : 400;
    s += `<text x="${x}" y="22" font-size="15" font-weight="bold" text-anchor="middle" fill="currentColor">${dish ? "Dishes (cut in)" : "Domes (standing)"}</text>`;
    for (let k = 0; k < n; k++) {
      const c = k % test.scallops.length, r = Math.floor(k / test.scallops.length), y = 30 + (n - k - 0.5) * p;
      s += `<circle cx="${x}" cy="${y}" r="${0.4 * p}" fill="${dish ? "currentColor" : "none"}" fill-opacity="${dish ? 0.12 : 0}" stroke="currentColor" ${dish ? 'stroke-dasharray="5 3"' : ""}/>
        <text x="${x}" y="${y - 14}" font-size="15" font-weight="bold" text-anchor="middle" fill="currentColor">${whatOf(dish)} ${domeName(test, c, r)}</text>
        <text x="${x}" y="${y + 4}" font-size="12" text-anchor="middle" fill="currentColor">${num(test.scallops[c])} mm</text>
        <text x="${x}" y="${y + 20}" font-size="12" text-anchor="middle" fill="currentColor">${pct(test.feeds[r])} (${Math.round(test.feed * test.feeds[r])})</text>`;
    }
  }
  return `${s}<text x="${w / 2}" y="${h - 10}" font-size="12" text-anchor="middle" fill="currentColor">X →</text></svg>`;
}

/** The layout sheet (what each dome and dish got, boxes for the grades), as a page. */
export function layoutSheet(test, toolName) {
  const table = (dish) => {
    const rows = [];
    for (let r = 0; r < test.feeds.length; r++)
      for (let c = 0; c < test.scallops.length; c++)
        rows.push(`<tr><td>${whatOf(dish)} ${domeName(test, c, r)}</td><td>${num(test.scallops[c])} mm</td><td>${pct(test.feeds[r])} (${Math.round(test.feed * test.feeds[r])} mm/min)</td>${zonesOf(test, dish).map(() => "<td></td>").join("")}<td></td></tr>`);
    return `<table><tr><th>${whatOf(dish)}</th><th>Scallop</th><th>Feed</th>${zonesOf(test, dish).map((z) => `<th>${z[1]}</th>`).join("")}<th>Measured (mm)</th></tr>${rows.join("")}</table>`;
  };
  return `<!doctype html><meta charset="utf-8"><title>Finish test layout</title>
<style>body{font:13px sans-serif;margin:16px;color:#000}table{border-collapse:collapse;width:100%;margin-top:8px}td,th{border:1px solid #666;padding:4px 6px;text-align:left}td:nth-child(n+4){width:9%;height:20px}svg{max-height:420px}</style>
<h2>Finish test: ${esc(toolName)}, ${esc(test.material)}</h2>
<div>${num(test.rpm)} rpm, 100% = ${num(test.feed)} mm/min. ${test.bar ? "" : "Column: scallop. Row: feed. "}${esc(told(test))}</div>
${layoutSvg(test)}
${grids(test).map(table).join("")}
<p>Grades: ${SCALE.map(([g, t]) => `<b>${g}</b> ${esc(t)}`).join("; ")}.</p>`;
}

export function setupFinishTest({ $, state, readJob, writeJob, engine, libraries, saveLibraries, machineArg, showError, onProfiles }) {
  const dialog = (id, label) => {
    const d = document.createElement("dialog");
    d.id = id;
    d.className = "tool-dialog finish-dialog";
    d.setAttribute("aria-label", label);
    document.body.appendChild(d);
    return d;
  };
  const toolsOf = (kinds) => libraries().flatMap((l) => (l.tools || []).filter((t) => kinds.includes(t.shape?.kind)).map((t) => ({ library: l.id, tool: t.id, t, lib: l })));
  const keyOf = (x) => JSON.stringify([x.library, x.tool]);
  const libTool = (entry) => libraries().find((l) => l.id === entry?.library)?.tools.find((t) => t.id === entry?.tool);

  // ------------------------------------------------------------ the wizard
  const wiz = dialog("finishWizard", "Finish test");
  async function openWizard() {
    showError("");
    const balls = toolsOf(["ball", "tapered_ball"]), flats = toolsOf(["flat"]);
    const opt = (x) => `<option value="${esc(keyOf(x))}">${esc(x.t.name)}</option>`;
    /** The flat it is roughed with: the biggest no bigger than the ball, one with cutting data
     *  for the material if there is one (its flutes past the block's 6.5 mm). */
    function flatFor() {
      const [library, tool] = JSON.parse(f.elements.ball.value || "[]");
      const b = libTool({ library, tool });
      const d = b?.shape.kind === "tapered_ball" ? b.shape.tip_diameter : b?.shape.diameter;
      const m = matKey(f.elements.material.value);
      const fits = flats.filter((x) => x.t.shape.diameter <= d * 1.02 && !(x.t.flute_length < 7) && (!x.t.only || x.t.only === "flat"));
      const has = (x) => (x.t.presets || []).some((p) => matKey(p.material) === m);
      const list = (m && fits.some(has) ? fits.filter(has) : fits).sort((p, q) => q.t.shape.diameter - p.t.shape.diameter);
      if (!typedFlat && list[0]) f.elements.flat.value = keyOf(list[0]);
    }
    const sel = $("tree") && state.tree?.doc?.setups?.find((s) => s.id === state.tree.setup);
    wiz.innerHTML = `<form method="dialog" id="finishWizardForm"><h3>Finish test</h3>
      <div class="muted small">Makes a project that cuts a test block or bar: roughed, then 4 domes and 4 dishes, each by adaptive finishing with its own scallop and feed (either side of its usual 0.0063 mm). Grade them afterwards (Tools &gt; Finish test grades) and adaptive finishing uses the result for this tool in this material.</div>
      <label>Cut on <select name="on" aria-label="Cut on"><option value="block">a block in the vise</option><option value="bar">a bar on the 4th axis</option></select></label>
      <label class="hidden" id="ftBar">Bar diameter (mm) <input name="bar" type="number" min="1" step="any" value="25.4"></label>
      <label>Tool tested <select name="ball" aria-label="Tool tested">${balls.map(opt).join("")}</select></label>
      <label>Material <input name="material" list="ftMaterials" value="${esc(sel?.material || "")}" placeholder="required" required></label>
      <datalist id="ftMaterials">${(state.registry?.materials || []).map((m) => `<option value="${esc(m)}">`).join("")}</datalist>
      <label>Roughed with <select name="flat" aria-label="Roughed with">${flats.map(opt).join("")}</select></label>
      <label>Spindle (rpm) <input name="rpm" type="number" min="1" step="1" value="${esc(sel?.spindle_rpm || 12000)}" required></label>
      <label>Feed, 100% (mm/min) <input name="feed" type="number" min="1" step="any" value="400" required></label>
      <div class="small muted" id="ftFeedNote" aria-live="polite"></div>
      <details><summary>More</summary>
        <label>Scallops, a column each (mm) <input name="scallops" value="0.004, 0.01"></label>
        <label>Feeds, a row each (%) <input name="feeds" value="100, 130"></label>
        <label id="ftOver" class="hidden">Stock above the block (mm) <input name="over" type="number" min="0" step="any" value="0.5"></label></details>
      <details id="ftPlate" open><summary>Plate</summary>
        <label>Made <select name="plate" aria-label="Plate"><option value="scad">from finish_test_plate.scad: each dome and dish in a cell of its own, your stock</option><option value="own">as before (domes 10 mm, its own stock)</option></select></label>
        <div id="ftScad">${PLATE_FIELDS.map(([n, label, v]) => `<label>${esc(label)} <input name="${n}" type="number" min="0" step="any" value="${v}"></label>`).join("")}
        <div class="small"><a href="${PLATE_SCAD}" download="finish_test_plate.scad">Download the .scad</a></div></div></details>
      <div id="ftError" class="error small hidden"></div>
      <div class="row"><button type="submit" class="primary" id="ftCreate" value="go">Make the test</button> <button type="button" id="ftCancel">Cancel</button></div></form>`;
    const f = wiz.querySelector("form");
    let typed = false, typedRpm = false, typedFlat = false, plunge = null;
    f.elements.flat.addEventListener("change", () => (typedFlat = true));
    const shown = () => {
      const bar = f.elements.on.value === "bar", scad = !bar && f.elements.plate.value === "scad";
      wiz.querySelector("#ftBar").classList.toggle("hidden", !bar);
      wiz.querySelector("#ftPlate").classList.toggle("hidden", bar);
      wiz.querySelector("#ftScad").classList.toggle("hidden", !scad);
      // (the plate of the .scad: the stock its own size, flush, nothing to face)
      wiz.querySelector("#ftOver").classList.toggle("hidden", bar || scad);
    };
    f.elements.on.addEventListener("change", shown);
    f.elements.plate.addEventListener("change", shown);
    f.elements.feed.addEventListener("input", () => (typed = true));
    f.elements.rpm.addEventListener("input", () => (typedRpm = true));
    const matKey = (m) => String(m || "").toLowerCase().replace(/[\s_-]/g, "").replace(/^aluminum$/, "aluminium");
    /** Makera's speed and feed for the tool in the material (its library's row for finishing
     *  there, else for any operation there), or null. */
    function makera(toolId, material) {
      const t = (state.registry?.libraries || []).find((l) => l.id === "makera-starter")?.tools.find((x) => x.id === toolId);
      const rows = (t?.presets || []).filter((p) => matKey(p.material) && matKey(p.material) === matKey(material) && p.feed > 0);
      return rows.find((p) => p.op === "adaptive_finish") || rows.find((p) => p.op === "raster3d") || rows.find((p) => !p.op) || null;
    }
    /** The feed (100%) and the speed: Makera's for the tool in that material, else calculated,
     *  until they are typed. */
    async function suggest() {
      const material = f.elements.material.value.trim();
      const note = wiz.querySelector("#ftFeedNote");
      flatFor();
      if (!material) return;
      const [library, tool] = JSON.parse(f.elements.ball.value || "[]");
      const t = libTool({ library, tool });
      if (!t) return;
      const p = makera(tool, material);
      plunge = p?.plunge > 0 ? p.plunge : null;
      if (p) {
        if (!typed) f.elements.feed.value = p.feed;
        if (!typedRpm && p.rpm > 0) f.elements.rpm.value = p.rpm;
        note.textContent = `Makera's for this tool in ${p.material}: ${p.feed} mm/min at ${p.rpm} rpm`;
        return;
      }
      if (typed) return;
      try {
        const m = machineArg?.();
        const r = await calcFeeds(engine, { material, tool: t.shape, flutes: t.flutes, flute_length: t.flute_length, op: "adaptive_finish", rpm: Number(f.elements.rpm.value) || undefined, machine: typeof m === "string" || m?.id ? m : null });
        if (typed || !f.isConnected || f.elements.material.value.trim() !== material) return;
        f.elements.feed.value = r.feed;
        note.textContent = `Makera has no feed for this tool in ${material}: ${r.feed} mm/min calculated`;
      } catch (e) {
        note.textContent = `Makera has no feed for this tool in ${material}, and none could be calculated: ${e.message}`;
      }
    }
    for (const n of ["ball", "material", "rpm"]) f.elements[n].addEventListener("change", suggest);
    f.querySelector("#ftCancel").addEventListener("click", () => wiz.close());
    f.addEventListener("submit", async (ev) => {
      ev.preventDefault();
      const err = wiz.querySelector("#ftError");
      const list = (n) => f.elements[n].value.split(/[,;\s]+/).filter(Boolean).map(Number);
      const entry = (n) => {
        const [library, tool] = JSON.parse(f.elements[n].value || "[]");
        return { library, tool };
      };
      try {
        const m = machineArg?.();
        const params = {
          ball: entry("ball"),
          flat: entry("flat"),
          material: f.elements.material.value.trim(),
          rpm: Math.round(Number(f.elements.rpm.value)),
          feed: Number(f.elements.feed.value),
          scallops: list("scallops"),
          feeds: list("feeds").map((v) => v / 100),
          over: Number(f.elements.over.value) || 0,
          ...(f.elements.on.value === "bar" ? { bar: Number(f.elements.bar.value) } : {}),
          ...(plunge ? { plunge_feed: plunge } : {}),
          ...(typeof m === "string" && m ? { machine: m } : {}),
        };
        if (params.bar != null && !(params.bar > 0)) throw new Error("Bar diameter: a number over 0");
        if (![...params.scallops, ...params.feeds].every((v) => v > 0)) throw new Error("Scallops and feeds: numbers over 0");
        // (Mar) the plate of the .scad: rendered at the stock typed and the ball's radius, a cell for
        // each scallop and feed; the engine picks each cell for its operation
        let plate = null;
        if (params.bar == null && f.elements.plate.value === "scad") {
          const b = libTool(params.ball);
          const d = b?.shape.kind === "tapered_ball" ? b.shape.tip_diameter : b?.shape.diameter;
          if (!(d > 0)) throw new Error("The tool tested: its diameter is not known");
          const text = await (await fetch(PLATE_SCAD)).text();
          const sp = await scadParams(text);
          const values = { fillet_r: d / 2, count_x: params.scallops.length, count_y: params.feeds.length, cell_walls: true };
          for (const [n] of PLATE_FIELDS) {
            const v = Number(f.elements[n].value);
            if (!(v >= 0)) throw new Error(`${PLATE_FIELDS.find((x) => x[0] === n)[1]}: a number, 0 or more`);
            values[n] = v;
          }
          err.textContent = "Making the plate...";
          err.classList.remove("hidden");
          const r = await scadToStl(text, sp, values);
          // (diagnostics: how long the plate took to render)
          window.__marcam.finishPlate = { ms: Math.round(r.ms), bytes: r.stl?.length ?? 0 };
          const said = saidOf(r.log);
          if (!r.stl) throw new Error(`The plate: ${said.join("; ") || "OpenSCAD made nothing"}`);
          err.classList.add("hidden");
          plate = { stl: r.stl, scad: { file: "finish_test_plate.scad", text, params: sp, values: changedValues(sp, values), log: said } };
          params.over = 0;
          params.dome_d = values.dome_d;
        }
        const { result } = await engine("wizardFinishTest", { params, machine: m ?? null, libraries: libraries() }, plate?.stl);
        if (!window.__marcam.project.mayDiscard("Make the finish test")) return;
        wiz.close();
        const stl = plate ? plate.stl : typeof result.stl === "string" ? Uint8Array.from(atob(result.stl), (c) => c.charCodeAt(0)) : result.stl;
        await window.__marcam.whenReady(() => window.__marcam.project.openParsed({ project: result.project, mesh: stl, meshName: result.file, view: null, ...(plate ? { scad: plate.scad } : {}) }, null));
        if (result.notes?.length) showError(result.notes.join("; "));
        // planned at once, its layout shown meanwhile
        $("generate").click();
        openLayout(result.project.finish_test, toolNameOf(result.project));
      } catch (e) {
        err.textContent = e.message;
        err.classList.remove("hidden");
      }
    });
    wiz.showModal();
    shown();
    suggest();
  }

  function toolNameOf(doc) {
    const e = doc?.tools?.find((t) => t.number === doc.finish_test?.tool);
    return e?.description || libTool(e)?.name || e?.tool || "";
  }

  // ------------------------------------------------------------ the layout sheet
  const lay = dialog("finishLayout", "Finish test layout");
  function openLayout(test, toolName) {
    lay.innerHTML = `<form method="dialog"><h3>Finish test layout</h3>
      <div class="small muted">${esc(toolName)}, ${esc(test.material)}: ${num(test.rpm)} rpm, 100% = ${num(test.feed)} mm/min. ${esc(told(test))}</div>
      <div class="finish-layout">${layoutSvg(test)}</div>
      <div class="row"><button type="button" id="flPrint">Print the sheet</button> <button type="button" id="flSave">Save the sheet (HTML)</button> <button type="submit" class="primary">Close</button></div></form>`;
    const sheet = layoutSheet(test, toolName);
    lay.querySelector("#flPrint").addEventListener("click", () => {
      const fr = document.createElement("iframe");
      fr.style.cssText = "position:fixed;width:0;height:0;border:0";
      fr.srcdoc = sheet;
      fr.onload = () => {
        fr.contentWindow.print();
        setTimeout(() => fr.remove(), 60000);
      };
      document.body.appendChild(fr);
    });
    lay.querySelector("#flSave").addEventListener("click", () => {
      const a = document.createElement("a");
      a.href = URL.createObjectURL(new Blob([sheet], { type: "text/html" }));
      a.download = "finish_test_layout.html";
      document.body.appendChild(a);
      a.click();
      a.remove();
      setTimeout(() => URL.revokeObjectURL(a.href), 1000);
    });
    lay.showModal();
  }

  // ------------------------------------------------------------ the grades
  const gr = dialog("finishGrades", "Finish test grades");
  /** Grade a test: `keep(test)` as it changes, `save(profile)` into the tool library. */
  function openGrades(test0, toolName, keep, save) {
    const test = structuredClone(test0);
    const nc = test.scallops.length, nr = test.feeds.length;
    const gs = grids(test), count = gs.length * nc * nr;
    test.grades = Array.from({ length: count }, (_, k) => ({ ...(test.grades?.[k] || {}) }));
    let derived = null;
    const sel = (k, z) => `<label>${esc(z[1])}<select data-dome="${k}" data-zone="${z[0]}"><option value=""></option>${SCALE.map(([g]) => `<option value="${g}" ${test.grades[k][z[0]] === g ? "selected" : ""}>${g}</option>`).join("")}</select></label>`;
    const card = (dish, c, r) => {
      const k = (dish ? nc * nr : 0) + r * nc + c;
      return `<div class="fg-dome ${dish ? "dish" : ""}" data-card="${k}"><div><strong>${whatOf(dish)} ${domeName(test, c, r)}</strong> <span class="muted">${num(test.scallops[c])} mm, ${pct(test.feeds[r])}</span></div>
        <div class="fg-all" role="group" aria-label="All of ${whatOf(dish).toLowerCase()} ${domeName(test, c, r)}">${SCALE.map(([g, t]) => `<button type="button" data-all="${k}" data-g="${g}" title="Every zone ${g}: ${esc(t)}">${g}</button>`).join("")}</div>
        ${zonesOf(test, dish).map((z) => sel(k, z)).join("")}
        <label>Measured (mm)<input data-dome="${k}" data-zone="measured" type="number" min="0" step="any" value="${test.grades[k].measured ?? ""}" placeholder="optional"></label></div>`;
    };
    let cards = "";
    // (as the block lies: row 1 in front, the dishes to the right)
    for (let r = nr - 1; r >= 0; r--) for (const dish of gs) for (let c = 0; c < nc; c++) cards += card(dish, c, r);
    // (round a bar: the domes one after another, the dishes under them)
    if (test.bar) {
      cards = "";
      for (const dish of gs) {
        cards += `<div class="fg-head" style="grid-column:1 / -1"><strong>${dish ? "Dishes (cut in)" : "Domes (standing)"}</strong></div>`;
        for (let k = 0; k < nc * nr; k++) cards += card(dish, k % nc, Math.floor(k / nc));
      }
    }
    const heads = test.dishes && !test.bar ? gs.map((dish) => `<div class="fg-head" style="grid-column:span ${nc}"><strong>${dish ? "Dishes (cut in)" : "Domes (standing)"}</strong></div>`).join("") : "";
    gr.innerHTML = `<form method="dialog"><h3>Finish test grades</h3>
      <div class="small muted">${esc(toolName)}, ${esc(test.material)}. A number fills a whole dome${test.dishes ? " or dish" : ""}; change only the zones that differ. ${esc(told(test))} <a href="#" id="fgChart">Show chart</a></div>
      <div class="small fg-scale">${SCALE.map(([g, t]) => `<span><b>${g}</b> ${esc(t)}</span>`).join("")}</div>
      <div class="fg-grid" style="grid-template-columns:repeat(${test.bar ? nc * nr : gs.length * nc}, minmax(0, 1fr))">${heads}${cards}</div>
      <div id="fgProfile" class="small" aria-live="polite"></div>
      <div id="fgError" class="error small hidden"></div>
      <div class="row"><button type="button" class="primary" id="fgSave" disabled>Save to the tool library</button> <button type="button" id="fgLayout">Layout sheet</button> <button type="submit">Close</button></div></form>`;
    const mark = (k) => {
      const d = test.grades[k];
      const vals = zonesOf(test, k >= nc * nr).map((z) => d[z[0]]);
      for (const b of gr.querySelectorAll(`[data-all="${k}"]`)) b.setAttribute("aria-pressed", String(vals.every((v) => v === Number(b.dataset.g))));
      for (const s of gr.querySelectorAll(`select[data-dome="${k}"]`)) s.value = d[s.dataset.zone] ?? "";
    };
    let run = 0;
    async function derive() {
      const me = ++run;
      const box = gr.querySelector("#fgProfile"), err = gr.querySelector("#fgError"), btn = gr.querySelector("#fgSave");
      try {
        const { result } = await engine("finishDerive", test);
        if (me !== run) return;
        derived = result.profile;
        err.classList.add("hidden");
        btn.disabled = !derived;
        const all = `${result.graded} of ${count} ${test.dishes ? "domes and dishes" : "domes"} graded`;
        if (!derived) return void (box.textContent = `${all}.`);
        const p = derived;
        const rows = (list, what) => list.map((g) => `<tr><td>${g.grade}${what}</td><td>${num(g.scallop)} mm</td><td>${pct(g.feed)} (${Math.round(g.feed * p.feed)} mm/min)</td><td>${pct(g.tip)}</td></tr>`).join("");
        box.innerHTML = `<div>${all}. The slider's grades: ${result.ticks.length ? result.ticks.map(([, g]) => g).join(", ") : "none (not even 3)"}.${p.hollow ? ` In hollows: ${p.hollow.length ? p.hollow.map((g) => g.grade).join(", ") : "none (not even 3)"}.` : ""}</div>
          <table class="tools small"><tr><th>Grade</th><th>Scallop up to</th><th>Feed up to</th><th>At the tip, scallop</th></tr>${rows(p.grades, p.hollow ? " (domes, flats)" : "")}${p.hollow ? rows(p.hollow, " in hollows (dishes)") : ""}</table>
          <div class="muted">Scallop factor ${num(p.scallop_factor)}; tip zone below ${num(p.tip_slope)}°; levels from ${num(p.steep_split)}°${p.corner_feed < 1 ? `; along corners ${pct(p.corner_feed)} of the feed` : ""}.</div>`;
      } catch (e) {
        if (me !== run) return;
        err.textContent = e.message;
        err.classList.remove("hidden");
        btn.disabled = true;
      }
    }
    const changed = (k) => {
      mark(k);
      keep?.(structuredClone(test));
      derive();
    };
    gr.onclick = async (ev) => {
      if (ev.target.closest("#fgChart")) {
        ev.preventDefault();
        return openLayout(test, toolName);
      }
      const b = ev.target.closest("button");
      if (!b) return;
      if (b.dataset.all) {
        const k = Number(b.dataset.all), g = Number(b.dataset.g);
        for (const z of zonesOf(test, k >= nc * nr)) test.grades[k][z[0]] = g;
        changed(k);
      } else if (b.id === "fgLayout") openLayout(test, toolName);
      else if (b.id === "fgSave" && derived) {
        try {
          const said = await save(derived);
          gr.querySelector("#fgProfile").insertAdjacentHTML("beforeend", `<div id="fgSaved"><strong>${esc(said)}</strong></div>`);
        } catch (e) {
          gr.querySelector("#fgError").textContent = e.message;
          gr.querySelector("#fgError").classList.remove("hidden");
        }
      }
    };
    gr.onchange = (ev) => {
      const el = ev.target;
      if (el.dataset.dome == null) return;
      const k = Number(el.dataset.dome);
      if (el.value === "") delete test.grades[k][el.dataset.zone];
      else test.grades[k][el.dataset.zone] = Number(el.value);
      changed(k);
    };
    for (let k = 0; k < count; k++) mark(k);
    gr.showModal();
    derive();
  }

  /** The profile into library tool `entry` (for its material, the one before replaced). */
  function store(entry, profile) {
    const libs = structuredClone(libraries());
    const t = libs.find((l) => l.id === entry.library)?.tools.find((x) => x.id === entry.tool);
    if (!t) throw new Error("The tool is not in your tool library any more");
    const key = (m) => String(m || "").toLowerCase().replace(/[\s_-]/g, "").replace(/^aluminum$/, "aluminium");
    t.finish = [...(t.finish || []).filter((p) => key(p.material) !== key(profile.material) || !!p.test?.bar !== !!profile.test?.bar), profile];
    saveLibraries(libs);
    onProfiles?.();
    return profile.test?.bar ? `Saved: ${t.name} in ${profile.material}, on the 4th axis. Adaptive finishing there uses it.` : `Saved: ${t.name} in ${profile.material}. Adaptive finishing uses it.`;
  }

  /** The project's finish test graded. */
  function gradeProject() {
    showError("");
    const doc = readJob();
    if (!doc?.finish_test) return showError("This project is not a finish test: make one with Tools > Finish test, cut it, then grade it here (or open the finish test's project).");
    openGrades(
      doc.finish_test,
      toolNameOf(doc),
      (test) => {
        const d = readJob();
        d.finish_test = test;
        writeJob(d);
      },
      (profile) => {
        const d = readJob();
        const e = d.tools.find((t) => t.number === d.finish_test.tool);
        // (a tool that is not in one of the person's libraries: copied into the first, and
        // the project's pointed at it)
        if (!libTool(e)) {
          const libs = structuredClone(libraries());
          const built = (state.registry?.libraries || []).find((l) => l.id === e.library)?.tools.find((t) => t.id === e.tool);
          const shape = built ? null : Object.fromEntries(Object.entries({ kind: e.kind, diameter: e.diameter, tip_diameter: e.tip_diameter, taper_angle: e.taper_angle }).filter(([, v]) => v != null));
          const t = built ? structuredClone(built) : { id: `finish-${Date.now()}`, name: e.description || "tool", shape, ...(e.flute_length ? { flute_length: e.flute_length } : {}) };
          if (!libs[0]) throw new Error("There is no tool library to save it in");
          if (!libs[0].tools.some((x) => x.id === t.id)) libs[0].tools.push(t);
          saveLibraries(libs);
          d.tools[d.tools.indexOf(e)] = { number: e.number, library: libs[0].id, tool: t.id, ...(e.description ? { description: e.description } : {}) };
          writeJob(d);
          return store({ library: libs[0].id, tool: t.id }, profile);
        }
        return store(e, profile);
      },
    );
  }

  /** (Mar's #3) The project's finish test's chart: which dome and dish got which scallop and feed. */
  function chartProject() {
    showError("");
    const doc = readJob();
    if (!doc?.finish_test) return showError("This project is not a finish test: make one with Tools > Finish test (or open the finish test's project), and its chart shows here.");
    openLayout(doc.finish_test, toolNameOf(doc));
  }

  /** A library tool's finish profiles, for its form: a row each. */
  function profilesHtml(tool) {
    const list = tool?.finish || [];
    if (!list.length) return '<div class="small muted">None yet: Tools &gt; Finish test makes the test that gives one.</div>';
    return list
      .map((p, i) => `<div class="row small fp-row"><span><strong>${esc(p.material)}${p.test?.bar ? ", 4th axis" : ""}</strong> <span class="muted">${p.grades.length ? `grades ${p.grades.map((g) => g.grade).join(", ")}; scallop factor ${num(p.scallop_factor)}` : "grade 3 not reached"}</span></span> <button type="button" data-fp-grade="${i}">Grades...</button> <button type="button" data-fp-del="${i}" aria-label="Remove the finish profile for ${esc(p.material)}${p.test?.bar ? ", 4th axis" : ""}">✕</button></div>`)
      .join("");
  }
  /** Grade a library tool's test again. */
  function gradeLibrary(library, tool, i, done) {
    const t = libTool({ library, tool });
    if (!t?.finish?.[i]) return;
    openGrades(t.finish[i].test, t.name, null, (profile) => {
      const said = store({ library, tool }, profile);
      done?.();
      return said;
    });
  }

  return { openWizard, gradeProject, chartProject, openLayout, profilesHtml, gradeLibrary };
}
