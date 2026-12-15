// A setup's material and G-code output in its details: the stock's material (the tools' cutting
// data for it), and the lines its programs start and end with, numbered, with or without
// comments. Applied as they are changed, like the panes beside them.

/** A textarea's lines as they are kept: trimmed, none empty. */
const linesOf = (text) => text.split("\n").map((l) => l.trim()).filter(Boolean);

export function setupOptions({ t, $, esc, setup, commit, readJob, showError }) {
  const LINES = { sdHeader: "header", sdFooter: "footer" };
  const TICKS = { sdLineNums: "line_numbers", sdNoComments: "no_comments" };
  let gen = 0;
  /** The project as it is now (an older job: as the tree has it, upgraded). */
  const now = () => {
    const d = readJob();
    return d.schema_version === "0.2" ? d : t.doc;
  };

  function pane(s) {
    const p = s.post || {};
    const open = t.gcodeOpen?.[s.id] ?? !!(p.header?.length || p.footer?.length || p.line_numbers || p.no_comments);
    const area = (id, text, label) => `<label class="sd-lines">${text} <textarea id="${id}" rows="2" spellcheck="false" aria-label="${label}">${esc((p[LINES[id]] || []).join("\n"))}</textarea></label>`;
    const tick = (id, text) => `<label><input type="checkbox" id="${id}" ${p[TICKS[id]] ? "checked" : ""}> ${text}</label>`;
    return `<div id="setupOptions" class="stock-pane" data-setup="${esc(s.id)}">
      <label title="The stock's material: picks the tools' cutting data for it (feeds, depths, stepovers); typed values stay">Material <input id="sdMaterial" list="sdMaterials" placeholder="not set" autocomplete="off" size="16" value="${esc(s.material || "")}"></label>
      <details class="op-more op-group" id="sdPostBox" ${open ? "open" : ""}><summary>G-code output</summary>
        ${tick("sdLineNums", "number the lines (N10, N20...)")}
        ${tick("sdNoComments", "no comments")}
        ${area("sdHeader", "Start lines (after the machine's; {tool}, {rpm}, {safe} filled in)", "Lines written at the start")}
        ${area("sdFooter", "End lines (before the machine's)", "Lines written at the end")}
      </details></div>`;
  }

  async function setMaterial(s, material) {
    if ((s.material || null) === material) return;
    const mine = ++gen;
    const id = s.id;
    for (;;) {
      const asked = now(), text = JSON.stringify(asked);
      let result;
      try {
        result = await window.__marcam.project.materialFor(asked, id, material);
      } catch (e) {
        // (the engine restarted under it: asked again)
        if (e?.message !== "cancelled" && e?.message !== "superseded") throw e;
        await new Promise((r) => setTimeout(r, 100));
        if (mine !== gen) return;
        continue;
      }
      // (another project, or another material chosen meanwhile)
      if (mine !== gen || !t.doc?.setups.some((x) => x.id === id)) return;
      // (something else edited meanwhile: worked out again on it, that edit kept)
      if (JSON.stringify(now()) !== text) continue;
      t.doc = result.project;
      const x = t.doc.setups.find((y) => y.id === id);
      await commit({ label: `Setup "${x.name || x.id}": material ${material ?? "not set"}.` });
      window.__marcam.project.saidMaterial(material, result.changed.length);
      return;
    }
  }

  /** A field changed (`typing`: still being typed in). */
  async function onField(el, typing = false) {
    const s = setup();
    if (!s) return;
    if (el.id === "sdMaterial") {
      const v = el.value.trim();
      // (typed: only once it is one of the list, as when chosen from it; any other on leaving)
      if (typing && ![...($("sdMaterials")?.options || [])].some((o) => o.value === v)) return;
      return setMaterial(s, v || null).catch((e) => showError(`Material: ${e.message}`));
    }
    const post = { ...s.post };
    const key = LINES[el.id] || TICKS[el.id];
    if (!key) return;
    const v = LINES[el.id] ? linesOf(el.value) : el.checked;
    if (v === true || v.length) post[key] = v;
    else delete post[key];
    if (JSON.stringify(post) === JSON.stringify(s.post || {})) return;
    if (Object.keys(post).length) s.post = post;
    else delete s.post;
    await commit({ label: `Setup "${s.name || s.id}": G-code output.`, ...(typing ? { typing: true } : {}) });
  }

  function onToggle(el) {
    if (el.id === "sdPostBox") (t.gcodeOpen ||= {})[t.setup] = el.open;
  }

  return { pane, onField, onToggle };
}
