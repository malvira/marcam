// The finish test (crates/marcam-core/src/finish_test.rs, finish_profile.rs): its wizard (the
// dome grid's project for a tool and a material), its layout sheet, the grades read off the cut
// block, and the finish profile they give, kept with the tool in the tool library for that
// material. Adaptive finishing then takes it from there.

import { calcFeeds } from "./feeds.js";

const esc = (s) => String(s ?? "").replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
const ZONES = [
  ["top", "Top"],
  ["uphill", "Uphill flank"],
  ["downhill", "Downhill flank"],
  ["sides", "Side flanks"],
  ["floor", "Floor"],
];
const SCALE = [
  [5, "no lines visible"],
  [4, "lines only at a glancing light"],
  [3, "lines visible, not felt with a fingernail"],
  [2, "lines felt with a fingernail"],
  [1, "chatter, tearing or gouges"],
];
const PASSES = "The passes run along X, all the same way: from right to left (towards -X). Each dome's uphill flank is its right side, its downhill flank its left side, the side flanks are its front and back.";
const MARK = "The step off the block's corner is by dome 1,1: put it at the front left.";

const num = (v) => String(+(+v).toPrecision(4));
const pct = (f) => `${Math.round(100 * f)}%`;
/** A dome's name on the block: its column along X, its row along Y, both from 1. */
const domeName = (c, r) => `${c + 1},${r + 1}`;

/** The block seen from above, every dome with its settings (an SVG). */
export function layoutSvg(test) {
  const nc = test.scallops.length, nr = test.feeds.length;
  const p = 130, m = 70, w = nc * p + 2 * m, h = nr * p + 2 * m;
  let s = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${w} ${h}" width="100%" style="max-width:${w}px" font-family="sans-serif" role="img" aria-label="The block from above">`;
  // (its step: the corner by dome 1,1, front left)
  s += `<path d="M6 6 H${w - 6} V${h - 6} H46 L6 ${h - 46} Z" fill="none" stroke="currentColor" stroke-width="2"/>
    <path d="M6 ${h - 46} V${h - 6} H46 Z" fill="currentColor" opacity="0.35"/><text x="52" y="${h - 14}" font-size="12" fill="currentColor">step (front left)</text>
    <rect x="${m - 22}" y="${m - 22}" width="${w - 2 * m + 44}" height="${h - 2 * m + 44}" rx="10" fill="none" stroke="currentColor"/>`;
  for (let r = 0; r < nr; r++)
    for (let c = 0; c < nc; c++) {
      const x = m + (c + 0.5) * p, y = h - m - (r + 0.5) * p;
      s += `<circle cx="${x}" cy="${y}" r="${0.4 * p}" fill="none" stroke="currentColor"/>
        <text x="${x}" y="${y - 14}" font-size="15" font-weight="bold" text-anchor="middle" fill="currentColor">${domeName(c, r)}</text>
        <text x="${x}" y="${y + 4}" font-size="12" text-anchor="middle" fill="currentColor">${num(test.scallops[c])} mm</text>
        <text x="${x}" y="${y + 20}" font-size="12" text-anchor="middle" fill="currentColor">${pct(test.feeds[r])} (${Math.round(test.feed * test.feeds[r])})</text>`;
    }
  s += `<path d="M${w - m} 26 H${w - m - 110} m10 -6 l-10 6 l10 6" fill="none" stroke="currentColor" stroke-width="1.5"/><text x="${w - m - 112}" y="20" font-size="12" fill="currentColor">passes (-X)</text>
    <text x="${w / 2}" y="${h - 14}" font-size="12" text-anchor="middle" fill="currentColor">X →</text></svg>`;
  return s;
}

/** The layout sheet (what each dome got, boxes for the grades), as a page. */
export function layoutSheet(test, toolName) {
  const rows = [];
  for (let r = 0; r < test.feeds.length; r++)
    for (let c = 0; c < test.scallops.length; c++)
      rows.push(`<tr><td>${domeName(c, r)}</td><td>${num(test.scallops[c])} mm</td><td>${pct(test.feeds[r])} (${Math.round(test.feed * test.feeds[r])} mm/min)</td>${ZONES.map(() => "<td></td>").join("")}<td></td></tr>`);
  return `<!doctype html><meta charset="utf-8"><title>Finish test layout</title>
<style>body{font:13px sans-serif;margin:16px;color:#000}table{border-collapse:collapse;width:100%;margin-top:8px}td,th{border:1px solid #666;padding:4px 6px;text-align:left}td:nth-child(n+4){width:9%;height:20px}svg{max-height:420px}</style>
<h2>Finish test: ${esc(toolName)}, ${esc(test.material)}</h2>
<div>${num(test.rpm)} rpm, 100% = ${num(test.feed)} mm/min. Column: scallop. Row: feed. ${esc(MARK)} ${esc(PASSES)}</div>
${layoutSvg(test)}
<table><tr><th>Dome</th><th>Scallop</th><th>Feed</th>${ZONES.map((z) => `<th>${z[1]}</th>`).join("")}<th>Measured (mm)</th></tr>${rows.join("")}</table>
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
    const sel = $("tree") && state.tree?.doc?.setups?.find((s) => s.id === state.tree.setup);
    wiz.innerHTML = `<form method="dialog" id="finishWizardForm"><h3>Finish test</h3>
      <div class="muted small">Makes a project that cuts a test block: faced, its pocket roughed, then 12 domes, each with its own scallop and feed. Grade them afterwards (Tools &gt; Finish test grades) and adaptive finishing uses the result for this tool in this material.</div>
      <label>Tool tested <select name="ball" aria-label="Tool tested">${balls.map(opt).join("")}</select></label>
      <label>Material <input name="material" list="ftMaterials" value="${esc(sel?.material || "")}" placeholder="required" required></label>
      <datalist id="ftMaterials">${(state.registry?.materials || []).map((m) => `<option value="${esc(m)}">`).join("")}</datalist>
      <label>Roughed with <select name="flat" aria-label="Roughed with">${flats.map(opt).join("")}</select></label>
      <label>Spindle (rpm) <input name="rpm" type="number" min="1" step="1" value="${esc(sel?.spindle_rpm || 12000)}" required></label>
      <label>Feed, 100% (mm/min) <input name="feed" type="number" min="1" step="any" value="400" required></label>
      <div class="small muted" id="ftFeedNote" aria-live="polite"></div>
      <details><summary>More</summary>
        <label>Scallops, a column each (mm) <input name="scallops" value="0.002, 0.005, 0.01, 0.02"></label>
        <label>Feeds, a row each (%) <input name="feeds" value="60, 100, 150"></label>
        <label>Stock above the block (mm) <input name="over" type="number" min="0" step="any" value="0.5"></label></details>
      <div id="ftError" class="error small hidden"></div>
      <div class="row"><button type="submit" class="primary" id="ftCreate" value="go">Make the test</button> <button type="button" id="ftCancel">Cancel</button></div></form>`;
    const f = wiz.querySelector("form");
    let typed = false;
    f.elements.feed.addEventListener("input", () => (typed = true));
    /** The feed the tool's data gives in that material, until one is typed. */
    async function suggest() {
      if (typed || !f.elements.material.value.trim()) return;
      const [library, tool] = JSON.parse(f.elements.ball.value || "[]");
      const t = libTool({ library, tool });
      const note = wiz.querySelector("#ftFeedNote");
      if (!t) return;
      try {
        const m = machineArg?.();
        const r = await calcFeeds(engine, { material: f.elements.material.value.trim(), tool: t.shape, flutes: t.flutes, flute_length: t.flute_length, op: "adaptive_finish", rpm: Number(f.elements.rpm.value) || undefined, machine: typeof m === "string" || m?.id ? m : null });
        if (typed || !f.isConnected) return;
        f.elements.feed.value = r.feed;
        note.textContent = `${r.feed} mm/min calculated for it`;
      } catch (e) {
        note.textContent = e.message;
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
          ...(typeof m === "string" && m ? { machine: m } : {}),
        };
        if (![...params.scallops, ...params.feeds].every((v) => v > 0)) throw new Error("Scallops and feeds: numbers over 0");
        const { result } = await engine("wizardFinishTest", { params, machine: m ?? null, libraries: libraries() });
        if (!window.__marcam.project.mayDiscard("Make the finish test")) return;
        wiz.close();
        const stl = typeof result.stl === "string" ? Uint8Array.from(atob(result.stl), (c) => c.charCodeAt(0)) : result.stl;
        await window.__marcam.project.openParsed({ project: result.project, mesh: stl, meshName: result.file, view: null }, null);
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
      <div class="small muted">${esc(toolName)}, ${esc(test.material)}: ${num(test.rpm)} rpm, 100% = ${num(test.feed)} mm/min. ${esc(MARK)} ${esc(PASSES)}</div>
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
    test.grades = Array.from({ length: nc * nr }, (_, k) => ({ ...(test.grades?.[k] || {}) }));
    let derived = null;
    const sel = (k, z) => `<label>${esc(z[1])}<select data-dome="${k}" data-zone="${z[0]}"><option value=""></option>${SCALE.map(([g]) => `<option value="${g}" ${test.grades[k][z[0]] === g ? "selected" : ""}>${g}</option>`).join("")}</select></label>`;
    const card = (c, r) => {
      const k = r * nc + c;
      return `<div class="fg-dome" data-card="${k}"><div><strong>${domeName(c, r)}</strong> <span class="muted">${num(test.scallops[c])} mm, ${pct(test.feeds[r])}</span></div>
        <div class="fg-all" role="group" aria-label="All of dome ${domeName(c, r)}">${SCALE.map(([g, t]) => `<button type="button" data-all="${k}" data-g="${g}" title="Every zone ${g}: ${esc(t)}">${g}</button>`).join("")}</div>
        ${ZONES.map((z) => sel(k, z)).join("")}
        <label>Measured (mm)<input data-dome="${k}" data-zone="measured" type="number" min="0" step="any" value="${test.grades[k].measured ?? ""}" placeholder="optional"></label></div>`;
    };
    let cards = "";
    // (as the block lies: row 1 in front)
    for (let r = nr - 1; r >= 0; r--) for (let c = 0; c < nc; c++) cards += card(c, r);
    gr.innerHTML = `<form method="dialog"><h3>Finish test grades</h3>
      <div class="small muted">${esc(toolName)}, ${esc(test.material)}. A number fills a whole dome; change only the zones that differ. ${esc(MARK)} ${esc(PASSES)}</div>
      <div class="small fg-scale">${SCALE.map(([g, t]) => `<span><b>${g}</b> ${esc(t)}</span>`).join("")}</div>
      <div class="fg-grid" style="grid-template-columns:repeat(${nc}, minmax(0, 1fr))">${cards}</div>
      <div id="fgProfile" class="small" aria-live="polite"></div>
      <div id="fgError" class="error small hidden"></div>
      <div class="row"><button type="button" class="primary" id="fgSave" disabled>Save to the tool library</button> <button type="button" id="fgLayout">Layout sheet</button> <button type="submit">Close</button></div></form>`;
    const mark = (k) => {
      const d = test.grades[k];
      const vals = ZONES.map((z) => d[z[0]]);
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
        if (!derived) return void (box.textContent = `${result.graded} of ${nc * nr} domes graded.`);
        const p = derived;
        box.innerHTML = `<div>${result.graded} of ${nc * nr} domes graded. The slider's grades: ${result.ticks.length ? result.ticks.map(([, g]) => g).join(", ") : "none (not even 3)"}.</div>
          <table class="tools small"><tr><th>Grade</th><th>Scallop up to</th><th>Feed up to</th><th>At the tip, scallop</th></tr>${p.grades.map((g) => `<tr><td>${g.grade}</td><td>${num(g.scallop)} mm</td><td>${pct(g.feed)} (${Math.round(g.feed * p.feed)} mm/min)</td><td>${pct(g.tip)}</td></tr>`).join("")}</table>
          <div class="muted">Scallop factor ${num(p.scallop_factor)}; tip zone below ${num(p.tip_slope)}°; levels from ${num(p.steep_split)}°.</div>`;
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
      const b = ev.target.closest("button");
      if (!b) return;
      if (b.dataset.all) {
        const k = Number(b.dataset.all), g = Number(b.dataset.g);
        for (const z of ZONES) test.grades[k][z[0]] = g;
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
    for (let k = 0; k < nc * nr; k++) mark(k);
    gr.showModal();
    derive();
  }

  /** The profile into library tool `entry` (for its material, the one before replaced). */
  function store(entry, profile) {
    const libs = structuredClone(libraries());
    const t = libs.find((l) => l.id === entry.library)?.tools.find((x) => x.id === entry.tool);
    if (!t) throw new Error("The tool is not in your tool library any more");
    const key = (m) => String(m || "").toLowerCase().replace(/[\s_-]/g, "").replace(/^aluminum$/, "aluminium");
    t.finish = [...(t.finish || []).filter((p) => key(p.material) !== key(profile.material)), profile];
    saveLibraries(libs);
    onProfiles?.();
    return `Saved: ${t.name} in ${profile.material}. Adaptive finishing uses it.`;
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

  /** A library tool's finish profiles, for its form: a row each. */
  function profilesHtml(tool) {
    const list = tool?.finish || [];
    if (!list.length) return '<div class="small muted">None yet: Tools &gt; Finish test makes the test that gives one.</div>';
    return list
      .map((p, i) => `<div class="row small fp-row"><span><strong>${esc(p.material)}</strong> <span class="muted">${p.grades.length ? `grades ${p.grades.map((g) => g.grade).join(", ")}; scallop factor ${num(p.scallop_factor)}` : "grade 3 not reached"}</span></span> <button type="button" data-fp-grade="${i}">Grades...</button> <button type="button" data-fp-del="${i}" aria-label="Remove the finish profile for ${esc(p.material)}">✕</button></div>`)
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

  return { openWizard, gradeProject, openLayout, profilesHtml, gradeLibrary };
}
