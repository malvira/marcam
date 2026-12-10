// Segmented controls: a choice of 2 to 4 options shown as one row of buttons, the chosen one in
// the selection colours. Opt-in: a <select data-seg> anywhere on the page. The select stays in the
// page (hidden) and stays the field: its name, its value and its change events are what the forms
// read, so nothing that reads or sets it changes. A press of a segment sets the select and sends
// its change event; the segments follow the select whenever it changes or the page is drawn anew.
// More options, or a disabled one: the select is left as a dropdown.

const MAX = 4;

/** The options a select offers, as "value\ttext" lines (to see when they change). */
const sig = (s) => [...s.options].map((o) => `${o.value}\t${o.textContent}\t${o.disabled}`).join("\n");

function fits(s) {
  return !s.multiple && s.options.length >= 2 && s.options.length <= MAX && ![...s.options].some((o) => o.disabled || o.hidden);
}

function build(s) {
  const key = s.name || s.id || "";
  const seg = document.createElement("span");
  seg.className = "seg";
  seg.setAttribute("role", "radiogroup");
  seg.dataset.segFor = key;
  const label = s.getAttribute("aria-label") || s.closest("label")?.firstChild?.textContent?.trim() || key;
  if (label) seg.setAttribute("aria-label", label);
  if (s.title) seg.title = s.title;
  seg.innerHTML = [...s.options]
    .map((o) => `<button type="button" role="radio" data-seg-val="${o.value.replace(/"/g, "&quot;")}" title="${o.textContent.replace(/"/g, "&quot;")}">${o.textContent.replace(/&/g, "&amp;").replace(/</g, "&lt;")}</button>`)
    .join("");
  s.after(seg);
  s.classList.add("seg-src");
  s.__seg = seg;
  s.__segSig = sig(s);
  seg.__select = s;
  return seg;
}

/** The segments as the select says (value, disabled). */
function sync(s) {
  const seg = s.__seg;
  if (!seg) return;
  for (const b of seg.children) {
    const on = b.dataset.segVal === s.value;
    if (b.getAttribute("aria-checked") !== String(on)) b.setAttribute("aria-checked", String(on));
    b.tabIndex = on ? 0 : -1;
    b.disabled = s.disabled;
  }
}

/** Every opted-in select under `root`: made, rebuilt when its options change, or kept in step. */
export function enhance(root = document) {
  for (const s of root.querySelectorAll("select[data-seg]")) {
    if (s.__seg && !s.__seg.isConnected) s.__seg = null;
    if (s.__seg && s.__segSig !== sig(s)) {
      s.__seg.remove();
      s.__seg = null;
      s.classList.remove("seg-src");
    }
    if (!s.__seg) {
      if (!fits(s)) continue;
      build(s);
    }
    sync(s);
  }
}

function press(b) {
  const seg = b.closest(".seg");
  const s = seg?.__select;
  if (!s || s.disabled || s.value === b.dataset.segVal) return;
  s.value = b.dataset.segVal;
  sync(s);
  s.dispatchEvent(new Event("input", { bubbles: true }));
  s.dispatchEvent(new Event("change", { bubbles: true }));
}

export function startSegmented() {
  document.addEventListener("click", (ev) => {
    const b = ev.target.closest?.(".seg > button");
    if (!b) return;
    // (in a <label>: the press is the segment's, not the label's)
    ev.preventDefault();
    press(b);
  });
  // arrow keys move the choice, as in a radio group
  document.addEventListener("keydown", (ev) => {
    const b = ev.target.closest?.(".seg > button");
    if (!b || !["ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown"].includes(ev.key)) return;
    const all = [...b.parentElement.children];
    const i = all.indexOf(b) + (ev.key === "ArrowLeft" || ev.key === "ArrowUp" ? -1 : 1);
    const n = all[(i + all.length) % all.length];
    ev.preventDefault();
    press(n);
    n.focus();
  });
  const follow = (ev) => {
    if (ev.target instanceof HTMLSelectElement && ev.target.__seg) sync(ev.target);
  };
  document.addEventListener("change", follow, true);
  document.addEventListener("input", follow, true);
  // (drawn anew: made again before the page is painted, so nothing flickers)
  new MutationObserver(() => enhance()).observe(document.body, { childList: true, subtree: true });
  enhance();
}
