// Scrub fields: number fields that work like Blender's. Drag sideways on the number to change it
// (one fine step every 6 px, Ctrl whole steps on that grid, Shift ten times finer); a click
// without moving puts the caret where it was clicked, to type; the small arrows at the ends, the
// arrow keys and the wheel (once the pointer has rested on it, or it has the focus) nudge it one
// fine step. What is typed may carry inches ("2in", 2", "1/8 in") and is read into the field's
// unit; what cannot be read, or is out of its range, stays red with the reason and is not applied.
//
// Opt-in: <span class="scrub"><input data-scrub ...></span> anywhere on the page. The input stays
// the field (its name, id and value are what the forms read). While it is dragged its value
// changes with no events (nothing replans); let go, it sends one input and one change event, as
// typing and leaving it does. A field dragged has the class "scrubbing" on its .scrub: the forms
// are not drawn again under it (tree.js's held()).
//
// Its data: data-scrub="int" (whole numbers), data-scrub="expr" (an expression may be typed: what
// is not a number is sent as it is, once it is left, and dragged from data-value), data-unit (else the .u beside it, else none),
// data-min / data-max (else min / max), data-typical (its step at 0), data-default (shown grey
// and italic while it holds that).

export const PX = 6;
const INCH = 25.4;

/** Decimal places a step has (0.01: 2). */
export function decimalsOf(step) {
  if (!(step > 0) || step >= 1) return 0;
  return Math.min(10, Math.max(0, Math.ceil(-Math.log10(step) - 1e-9)));
}

/** A typical size where a field has none (its step at 0): 100 for a feed per minute, 0.1 per rev,
 *  1 otherwise (mm, degrees). */
export function typicalOf(unit) {
  if (/\/min$/.test(unit || "")) return 100;
  if (/\/rev$/.test(unit || "")) return 0.1;
  return 1;
}

/** The fine step at a value: a tenth of its power of ten (0.4: 0.01, 1200: 100); at 0, a tenth
 *  of its typical size's. A whole number: 1. */
export function fineStep(v, { int = false, typical, unit = "" } = {}) {
  if (int) return 1;
  let a = Math.abs(+v);
  if (!(a > 0) || !Number.isFinite(a)) a = typical > 0 ? typical : typicalOf(unit);
  return 10 ** (Math.floor(Math.log10(a) + 1e-9) - 1);
}

const fix = (v, step) => +v.toFixed(decimalsOf(step));

/** The value one step on from `v` (dir +1 or -1). mode "fine" (the step), "coarse" (Ctrl: ten
 *  steps, snapped to that grid: 0.43 up is 0.5), "finer" (Shift: a tenth of a step). Kept between
 *  min and max. */
export function nextValue(v, dir, { step, mode = "fine", min, max, int = false } = {}) {
  v = +v || 0;
  let s = int ? (mode === "coarse" ? 10 : 1) : mode === "coarse" ? step * 10 : mode === "finer" ? step / 10 : step;
  let r;
  if (mode === "coarse") {
    const n = v / s;
    const k = dir > 0 ? Math.floor(n + 1e-9) + 1 : Math.ceil(n - 1e-9) - 1;
    r = k * s;
  } else r = v + dir * s;
  if (min != null && r < min) r = min;
  if (max != null && r > max) r = max;
  return int ? Math.round(r) : fix(r, Math.min(s, step || s));
}

const show = (x) => String(+(+x).toFixed(6));

/** What was typed, read into the field's unit: { value }, { empty: true } (cleared: Auto or its
 *  default), or { error } (why it is not taken). */
export function parseTyped(text, { unit = "", int = false, min, max } = {}) {
  const s = String(text ?? "").trim();
  if (!s) return { empty: true };
  const m = s.match(/^([+-]?)\s*(?:(\d+)\s+(\d+)\s*\/\s*(\d+)|(\d+)\s*\/\s*(\d+)|(\d+(?:\.\d*)?|\.\d+)(?:e([+-]?\d+))?)\s*(mm|millimet(?:er|re)s?|in|inch|inches|"|''|°|deg|degrees?)?$/i);
  const unitWord = unit === "in" ? "inches" : unit === "deg" || unit === "°" ? "degrees" : unit || "";
  if (!m) return { error: `Type a number${unitWord ? ` (${unitWord})` : ""}` };
  let v;
  if (m[2] != null) v = +m[2] + +m[3] / +m[4];
  else if (m[5] != null) v = +m[5] / +m[6];
  else v = +m[7] * (m[8] != null ? 10 ** +m[8] : 1);
  if ((m[4] != null && +m[4] === 0) || (m[6] != null && +m[6] === 0)) return { error: "Can't divide by 0" };
  if (m[1] === "-") v = -v;
  const said = (m[9] || "").toLowerCase();
  const inches = /^(in|inch|inches|"|'')$/.test(said);
  const mm = /^mm|^millimet/.test(said);
  const deg = /^(°|deg)/.test(said);
  const fieldMm = /^mm/.test(unit);
  if (inches) {
    if (fieldMm) v *= INCH;
    else if (unit !== "in") return { error: unit ? `This field is in ${unitWord}` : "No unit here: type a number" };
  } else if (mm) {
    if (unit === "in") v /= INCH;
    else if (!fieldMm) return { error: unit ? `This field is in ${unitWord}` : "No unit here: type a number" };
  } else if (deg && !(unit === "deg" || unit === "°")) return { error: unit ? `This field is in ${unitWord}` : "No unit here: type a number" };
  v = +v.toFixed(6);
  if (!Number.isFinite(v)) return { error: "Type a number" };
  if (int && !Number.isInteger(v)) return { error: "Whole numbers only" };
  if (min != null && v < min) return { error: `Lowest is ${show(min)}` };
  if (max != null && v > max) return { error: `Highest is ${show(max)}` };
  return { value: v };
}

/** Whether `text` is a plain number the forms read as it is (no unit, no fraction). */
export const plain = (text) => /^\s*[+-]?(\d+(\.\d*)?|\.\d+)(e[+-]?\d+)?\s*$/i.test(String(text));

// ---- the page ----

const optNum = (x) => (x == null || x === "" || !Number.isFinite(+x) ? undefined : +x);

/** The field's settings, read from its attributes. */
export function specOf(el) {
  const d = el.dataset;
  let unit = d.unit;
  if (unit == null) {
    const u = el.closest(".scrub")?.nextElementSibling;
    unit = u?.classList?.contains("u") ? u.textContent.trim() : "";
  }
  if (unit === "°") unit = "deg";
  return {
    int: d.scrub === "int",
    expr: d.scrub === "expr",
    unit,
    min: optNum(d.min ?? el.getAttribute("min")),
    max: optNum(d.max ?? el.getAttribute("max")),
    typical: optNum(d.typical),
    def: optNum(d.default),
  };
}

const boxOf = (el) => el.closest(".scrub");

/** Grey italic while it holds its default (or is empty and shows it). */
function markDefault(el) {
  const box = boxOf(el);
  if (!box) return;
  const { def } = specOf(el);
  const at = el.value.trim() === "" ? !!el.placeholder : def != null && plain(el.value) && +el.value === def;
  box.classList.toggle("at-default", at);
}

function setBad(el, why) {
  const box = boxOf(el);
  if (!box) return;
  box.classList.toggle("bad", !!why);
  el.setAttribute("aria-invalid", why ? "true" : "false");
  let tip = box.querySelector(":scope > .scrub-why");
  if (why) {
    if (!tip) {
      tip = document.createElement("span");
      tip.className = "scrub-why";
      tip.setAttribute("role", "alert");
      box.append(tip);
    }
    tip.textContent = why;
  } else tip?.remove();
}

/** Reads what is typed: the field set to it in its unit (true), or marked red (false). */
function settle(el) {
  const spec = specOf(el);
  const r = parseTyped(el.value, spec);
  // (an expression: taken as it is typed, its owner says whether it can be)
  if (r.error && spec.expr && el.value.trim()) {
    setBad(el, "");
    return true;
  }
  if (r.error) {
    setBad(el, r.error);
    return false;
  }
  setBad(el, "");
  if (r.value != null && el.value.trim() !== String(r.value)) el.value = String(r.value);
  markDefault(el);
  return true;
}

/** The value the field holds now, as a number (empty: its default, else 0). */
function current(el) {
  const spec = specOf(el);
  const r = parseTyped(el.value, { ...spec, min: undefined, max: undefined });
  if (r.value != null) return r.value;
  if (spec.expr && optNum(el.dataset.value) != null) return +el.dataset.value;
  const ph = optNum(el.placeholder);
  return spec.def ?? ph ?? 0;
}

const fire = (el) => {
  el.dispatchEvent(new Event("input", { bubbles: true }));
  el.dispatchEvent(new Event("change", { bubbles: true }));
};

// nudges (arrows, keys, wheel) applied once they stop: one replan for a run of them
const nudgeTimers = new WeakMap();
function nudge(el, dir, ev) {
  const spec = specOf(el);
  const v = current(el);
  const mode = ev?.ctrlKey || ev?.metaKey ? "coarse" : ev?.shiftKey ? "finer" : "fine";
  const step = fineStep(v, spec);
  const nv = nextValue(v, dir, { step, mode, ...spec });
  el.value = String(nv);
  setBad(el, "");
  markDefault(el);
  stepped(el);
  clearTimeout(nudgeTimers.get(el));
  const focused = document.activeElement === el;
  // (focused: applied as typing is, and when it is left; else a moment after the last nudge)
  if (focused) el.__nudged = true;
  nudgeTimers.set(el, setTimeout(() => {
    nudgeTimers.delete(el);
    if (!el.isConnected) return;
    if (document.activeElement === el) el.dispatchEvent(new Event("input", { bubbles: true }));
    else fire(el);
  }, 350));
}

/** The caret's place in the input under a click at clientX. */
function caretAt(el, clientX) {
  const cs = getComputedStyle(el);
  const r = el.getBoundingClientRect();
  const c = (caretAt.ctx ||= document.createElement("canvas").getContext("2d"));
  c.font = `${cs.fontStyle} ${cs.fontWeight} ${cs.fontSize} ${cs.fontFamily}`;
  const text = el.value;
  // (the number centred in the box, as Blender has it: where its text starts)
  const inner = r.width - parseFloat(cs.borderLeftWidth) - parseFloat(cs.borderRightWidth) - parseFloat(cs.paddingLeft) - parseFloat(cs.paddingRight);
  const lead = cs.textAlign === "center" ? Math.max(0, (inner - c.measureText(text).width) / 2) : 0;
  const x = clientX - r.left - parseFloat(cs.borderLeftWidth) - parseFloat(cs.paddingLeft) - lead + el.scrollLeft;
  let best = text.length;
  for (let i = 0; i <= text.length; i++) {
    const w = c.measureText(text.slice(0, i)).width;
    if (w >= x) {
      const prev = i ? c.measureText(text.slice(0, i - 1)).width : 0;
      best = i && x - prev < w - x ? i - 1 : i;
      break;
    }
  }
  return best;
}

let drag = null;
// The field the pointer was moved onto, where, and when it last moved there: by the event's own time, and by when the
// page got to it. Rested: 0.3 s by both (a page busy between the move and the wheel gets to the wheel late, and one
// busy before both can get several turns as one, with the time of the last).
let hoverEl = null;
let hoverPos = [0, 0];
let hoverAt = 0;
let hoverSeen = 0;
const restedOn = (el, ev) => hoverEl === el && Math.min(ev.timeStamp - hoverAt, performance.now() - hoverSeen) >= 300;
// Where the pointer was when the wheel last scrolled. Until it moves from there no field is rested on: one still
// under it after a scroll, or scrolled under it, was not pointed at.
let scrolledAt = null;
let lastPos = [NaN, NaN];
const NEAR = 3; // (px: a hand on a wheel shakes)
const near = (ev, [x, y]) => Math.hypot(ev.clientX - x, ev.clientY - y) < NEAR;
function hovered(el, ev) {
  // (told of a move where it already was, as a browser may after a scroll: not a move)
  const still = ev.clientX === lastPos[0] && ev.clientY === lastPos[1];
  lastPos = [ev.clientX, ev.clientY];
  if (still) return;
  if (scrolledAt && !near(ev, scrolledAt)) scrolledAt = null;
  if (scrolledAt || !(el instanceof HTMLInputElement) || el.dataset.scrub == null) return;
  // (rested on already, and shaken: still rested)
  if (restedOn(el, ev) && near(ev, hoverPos)) return;
  hoverEl = el;
  hoverPos = lastPos;
  hoverAt = ev.timeStamp;
  hoverSeen = performance.now();
}
function scrolled(ev) {
  if (ev.defaultPrevented || !(ev.deltaX || ev.deltaY)) return; // (it nudged a field, or turned nothing)
  scrolledAt = [ev.clientX, ev.clientY];
  hoverEl = null;
}
// A plain number box (type=number, not a scrub field): the browser steps the one typed in at each turn of the
// wheel over it. (Mar: "yes stop it") Read-only while the browser takes the turn, so it scrolls the page
// instead; what is typed, the focus and the caret stay. (preventDefault would stop the scrolling too, and
// leaving the box would set what is half typed.) Typing on ends it at once.
let wheelBox = null;
let wheelTimer = 0;
function freeBox() {
  clearTimeout(wheelTimer);
  if (wheelBox) wheelBox.readOnly = false;
  wheelBox = null;
}
function onBoxWheel(ev) {
  const el = ev.target;
  if (!(el instanceof HTMLInputElement) || el.type !== "number" || el !== document.activeElement) return;
  if (el.readOnly && el !== wheelBox) return;
  freeBox();
  wheelBox = el;
  el.readOnly = true;
  wheelTimer = setTimeout(freeBox, 0);
}
// (the field gone from under the pointer: the pane scrolled by its bar or the keys)
function onOut(ev) {
  if (ev.target === hoverEl) hoverEl = null;
}

function onDown(ev) {
  const el = ev.target;
  if (!(el instanceof HTMLInputElement) || el.dataset.scrub == null || !boxOf(el)) return;
  if (ev.button !== 0 || el.disabled || el.readOnly) return;
  // typing in it: the pointer places the caret and selects, as in any text box
  if (document.activeElement === el) return;
  ev.preventDefault();
  const spec = specOf(el);
  const v0 = current(el);
  drag = { el, id: ev.pointerId, x0: ev.clientX, last: ev.clientX, acc: 0, moved: false, v: v0, was: el.value, step: fineStep(v0, spec), spec };
  // (pressed: the form is not drawn again under it from now, or the drag about to start is lost)
  boxOf(el)?.classList.add("pressed");
  try {
    el.setPointerCapture(ev.pointerId);
  } catch {}
}

function onMove(ev) {
  hovered(ev.target, ev);
  if (!drag || ev.pointerId !== drag.id) return;
  if (!drag.moved) {
    if (Math.abs(ev.clientX - drag.x0) < 3) return;
    drag.moved = true;
    drag.last = drag.x0;
    boxOf(drag.el)?.classList.add("scrubbing");
    document.body.classList.add("scrubbing");
  }
  drag.acc += ev.clientX - drag.last;
  drag.last = ev.clientX;
  const mode = ev.ctrlKey || ev.metaKey ? "coarse" : ev.shiftKey ? "finer" : "fine";
  let changed = false;
  while (Math.abs(drag.acc) >= PX) {
    const dir = Math.sign(drag.acc);
    drag.acc -= dir * PX;
    const nv = nextValue(drag.v, dir, { step: drag.step, mode, ...drag.spec });
    if (nv !== drag.v) {
      drag.v = nv;
      changed = true;
    }
  }
  if (changed) {
    // (the live value, no events: nothing plans until it is let go)
    drag.el.value = String(drag.v);
    setBad(drag.el, "");
    markDefault(drag.el);
    stepped(drag.el);
  }
}

/** (Mar: "using the blender sliders should live update the view") each step of a drag or a
 *  nudge: "scrubstep" (bubbling), for the view to draw what the value gives at once. Nothing is
 *  applied or planned for it. */
function stepped(el) {
  el.dispatchEvent(new CustomEvent("scrubstep", { bubbles: true }));
}

function onUp(ev) {
  if (!drag || ev.pointerId !== drag.id) return;
  const d = drag;
  drag = null;
  try {
    d.el.releasePointerCapture(d.id);
  } catch {}
  boxOf(d.el)?.classList.remove("scrubbing", "pressed");
  document.body.classList.remove("scrubbing");
  // ("scrubend": `changed`, whether the value let go is a new one; else what is drawn for the
  // drag goes back to the project's)
  if (ev.type === "pointercancel") {
    if (d.moved) d.el.value = d.was;
    d.el.dispatchEvent(new CustomEvent("scrubend", { bubbles: true, detail: { changed: false } }));
    return;
  }
  if (d.moved) {
    const changed = d.el.value !== d.was;
    if (changed) fire(d.el);
    d.el.dispatchEvent(new CustomEvent("scrubend", { bubbles: true, detail: { changed } }));
    return;
  }
  // a click: to type, the caret where it was clicked (nothing moves)
  const at = caretAt(d.el, ev.clientX);
  d.el.focus({ preventScroll: true });
  try {
    d.el.setSelectionRange(at, at);
  } catch {}
}

function onKey(ev) {
  const el = ev.target;
  if (!(el instanceof HTMLInputElement) || el.dataset.scrub == null || !boxOf(el)) return;
  if (ev.key === "ArrowUp" || ev.key === "ArrowDown") {
    ev.preventDefault();
    if (!settle(el)) return;
    nudge(el, ev.key === "ArrowUp" ? 1 : -1, ev);
  } else if (ev.key === "Enter") {
    // set (what Enter does in the form besides, as before), unless what is typed cannot be taken
    if (!settle(el)) return void ev.preventDefault();
    el.__nudged = false;
    clearTimeout(nudgeTimers.get(el));
    if (el.value !== el.__focusValue || el.__sent) {
      el.__committed = el.value;
      fire(el);
    }
    setTimeout(() => document.activeElement === el && el.blur(), 0);
  } else if (ev.key === "Escape") {
    ev.preventDefault();
    ev.stopPropagation();
    const was = el.__focusValue ?? el.defaultValue;
    el.value = was;
    setBad(el, "");
    markDefault(el);
    // (typed and applied meanwhile: what it was, applied again)
    if (el.__sent) {
      el.__sent = false;
      el.__escaped = true;
      fire(el);
    }
    el.__escaped = true;
    el.blur();
  }
}

function onWheel(ev) {
  const el = ev.target;
  if (!(el instanceof HTMLInputElement) || el.dataset.scrub == null || !boxOf(el) || el.disabled || el.readOnly) return;
  const focused = document.activeElement === el;
  const rested = restedOn(el, ev);
  // (scrolled past: the pane scrolls, see scrolled())
  if (!focused && !rested) return;
  const dy = ev.deltaY || ev.deltaX;
  if (!dy) return;
  ev.preventDefault();
  if (focused && !settle(el)) return;
  nudge(el, dy < 0 ? 1 : -1, ev);
}

// what is typed: read into the unit before the forms read it; what cannot be taken stays red
// and does not reach them
function onInput(ev) {
  const el = ev.target;
  if (!(el instanceof HTMLInputElement) || el.dataset.scrub == null || !boxOf(el)) return;
  if (!ev.isTrusted) {
    el.__sent = true;
    return;
  }
  const r = parseTyped(el.value, specOf(el));
  // (half typed, in inches, or out of range: not applied as it is typed; red once it is left)
  if (r.error || (r.value != null && !plain(el.value))) {
    ev.stopImmediatePropagation();
    if (!r.error) setBad(el, "");
    return;
  }
  setBad(el, "");
  markDefault(el);
  el.__sent = true;
}

function onChange(ev) {
  const el = ev.target;
  if (!(el instanceof HTMLInputElement) || el.dataset.scrub == null || !boxOf(el)) return;
  // (set with Enter already, or put back with Esc: the browser's own change as it is left is
  // not a second edit)
  if (ev.isTrusted && (el.__escaped || (el.__committed != null && el.__committed === el.value))) {
    el.__committed = null;
    ev.stopImmediatePropagation();
    return;
  }
  if (!settle(el)) {
    ev.stopImmediatePropagation();
    return;
  }
}

function onFocus(ev) {
  const el = ev.target;
  if (!(el instanceof HTMLInputElement) || el.dataset.scrub == null) return;
  el.__focusValue = el.value;
  el.__sent = false;
  el.__escaped = false;
  el.__committed = null;
}

function onBlur(ev) {
  const el = ev.target;
  if (!(el instanceof HTMLInputElement) || el.dataset.scrub == null || !boxOf(el)) return;
  // (nudged with the keys or the wheel while typing: applied as it is left)
  if (el.__nudged) {
    el.__nudged = false;
    clearTimeout(nudgeTimers.get(el));
    nudgeTimers.delete(el);
    if (settle(el)) fire(el);
    return;
  }
  // left with what cannot be taken (no change event when nothing was changed since): red
  if (!el.__escaped) {
    const spec = specOf(el);
    const r = parseTyped(el.value, spec);
    if (r.error && !(spec.expr && el.value.trim())) setBad(el, r.error);
  }
}

/** The arrows at the field's two ends (added once; the input is never moved, so its focus and
 *  caret stay as they are). */
function arm(el) {
  const box = boxOf(el);
  if (!box || box.__armed) return;
  box.__armed = true;
  const mk = (cls, dir, label) => {
    const b = document.createElement("button");
    b.type = "button";
    b.className = cls;
    b.tabIndex = -1;
    b.setAttribute("aria-label", label);
    b.addEventListener("pointerdown", (e) => e.preventDefault());
    b.addEventListener("click", (e) => {
      e.preventDefault();
      if (el.disabled || el.readOnly) return;
      if (document.activeElement === el && !settle(el)) return;
      nudge(el, dir, e);
    });
    return b;
  };
  box.insertBefore(mk("scrub-dec", -1, "Less"), el);
  box.append(mk("scrub-inc", 1, "More"));
  if (el.type === "number") {
    // (a number box cannot hold "2in", nor place a caret)
    el.type = "text";
    el.inputMode = "decimal";
  }
  el.autocomplete = "off";
  el.spellcheck = false;
  markDefault(el);
  // (drawn again with what was typed carried over: still red when it cannot be taken)
  if (el.value !== el.defaultValue) {
    const r = parseTyped(el.value, specOf(el));
    if (r.error) setBad(el, r.error);
  }
  el.addEventListener("wheel", onWheel, { passive: false });
}

export function enhance(root = document) {
  for (const el of root.querySelectorAll(".scrub > input[data-scrub]")) arm(el);
}

/** Whether a scrub field is pressed or being dragged (in `root`). */
export const scrubbing = (root = document) => !!root.querySelector?.(".scrub.scrubbing, .scrub.pressed");

/** Markup: an input made a scrub field (its own attributes, and data-scrub). */
export const scrubWrap = (inputHtml) => `<span class="scrub">${inputHtml}</span>`;

let started = false;
export function startScrub() {
  if (started) return;
  started = true;
  addEventListener("pointerdown", onDown, true);
  addEventListener("pointermove", onMove, true);
  addEventListener("pointerout", onOut, true);
  addEventListener("wheel", scrolled, { passive: true });
  addEventListener("wheel", onBoxWheel, { passive: true, capture: true });
  for (const type of ["keydown", "pointerdown", "paste"]) addEventListener(type, freeBox, true);
  addEventListener("pointerup", onUp, true);
  addEventListener("pointercancel", onUp, true);
  addEventListener("keydown", onKey, true);
  addEventListener("input", onInput, true);
  addEventListener("change", onChange, true);
  addEventListener("focusin", onFocus, true);
  addEventListener("focusout", onBlur, true);
  enhance(document);
  new MutationObserver((muts) => {
    for (const m of muts) for (const n of m.addedNodes) if (n.nodeType === 1) {
      if (n.matches?.(".scrub > input[data-scrub]")) arm(n);
      else if (n.querySelector) enhance(n);
    }
  }).observe(document.body, { childList: true, subtree: true });
}
