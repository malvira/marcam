// The UI's scale (Mar 2026-12-14: "the text is all a little small"): View > Text size, and
// Ctrl+Shift+= / Ctrl+Shift+- / Ctrl+Shift+0. Every size in style.css is a number of --u
// (1 px times --ui-scale), so the panes, menus, dialogs, scrub fields and hints grow together;
// the 3D view's own drawing, its gizmos and picking stay in screen pixels (no CSS zoom: pointer
// maths is untouched). Remembered in this browser (an app preference, not in the project file);
// index.html sets it on <html> before the first paint, from the same key, so nothing jumps.

export const KEY = "marcam.uiScale";
export const STEPS = [0.9, 1, 1.1, 1.25, 1.4, 1.5];

/** The step nearest `s` (a stored value read back, or anything out of range). */
export function snap(s) {
  const v = Number(s);
  if (!Number.isFinite(v) || v <= 0) return 1;
  return STEPS.reduce((best, x) => (Math.abs(x - v) < Math.abs(best - v) ? x : best), 1);
}

/** The step one up (dir 1) or down (-1) from `s`, held at the ends. */
export function stepFrom(s, dir) {
  const i = STEPS.indexOf(snap(s));
  return STEPS[Math.max(0, Math.min(STEPS.length - 1, i + dir))];
}

/** "125%" */
export const label = (s) => `${Math.round(snap(s) * 100)}%`;

/** Which change a key press asks for: 1 larger, -1 smaller, 0 back to 100%, null none. By the
 *  key's place (code), so a keyboard's layout and Shift's character do not matter; plain Ctrl+=
 *  and Ctrl+- stay the browser's own zoom. */
export function keyAction(ev) {
  if (!(ev.ctrlKey || ev.metaKey) || !ev.shiftKey || ev.altKey) return null;
  if (ev.code === "Equal" || ev.code === "NumpadAdd") return 1;
  if (ev.code === "Minus" || ev.code === "NumpadSubtract") return -1;
  if (ev.code === "Digit0" || ev.code === "Numpad0") return 0;
  return null;
}

/** The scale in use (what <html> carries). */
export function current() {
  if (typeof document === "undefined") return 1;
  return snap(document.documentElement.style.getPropertyValue("--ui-scale") || 1);
}

/** Read the stored scale (1 if none, or storage is blocked). */
export function stored(storage = globalThis.localStorage) {
  try {
    const v = storage?.getItem(KEY);
    return v == null ? 1 : snap(v);
  } catch {
    return 1;
  }
}

/** Put scale `s` on the page and remember it; tells the page ("marcam:uiscale") so sizes kept
 *  in pixels (the splitters) follow. */
export function set(s, storage = globalThis.localStorage) {
  const v = snap(s);
  const root = document.documentElement;
  root.style.setProperty("--ui-scale", String(v));
  root.toggleAttribute("data-ui-scaled", v !== 1);
  try {
    if (v === 1) storage?.removeItem(KEY);
    else storage?.setItem(KEY, String(v));
  } catch {}
  window.dispatchEvent(new CustomEvent("marcam:uiscale", { detail: v }));
  return v;
}

/** View > Text size's buttons and value, and the keys. */
export function startUiScale({ down, up, value, reset }) {
  const show = () => {
    const v = current();
    value.textContent = label(v);
    down.disabled = v === STEPS[0];
    up.disabled = v === STEPS[STEPS.length - 1];
    if (reset) reset.disabled = v === 1;
  };
  down.addEventListener("click", () => (set(stepFrom(current(), -1)), show()));
  up.addEventListener("click", () => (set(stepFrom(current(), 1)), show()));
  reset?.addEventListener("click", () => (set(1), show()));
  document.addEventListener("keydown", (ev) => {
    const a = keyAction(ev);
    if (a == null) return;
    ev.preventDefault();
    set(a === 0 ? 1 : stepFrom(current(), a));
    show();
  });
  // (another tab changed it: this one follows)
  window.addEventListener("storage", (ev) => {
    if (ev.key === KEY || ev.key === null) {
      set(stored());
      show();
    }
  });
  set(stored());
  show();
}
