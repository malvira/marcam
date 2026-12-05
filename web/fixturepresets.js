// marcam: the fixture presets (Mar: "vise and chuck and tailstock need a way to set the defaults
// and/or have presets"). Kept in this browser (localStorage "marcam.fixtures"), like the tool
// library: per fixture type ("vise", "chuck", "chuck_tailstock") named sets of the Fixture pane's
// sizes, and the one each new setup of that type starts with. A project keeps its own values: a
// preset is copied into it when picked, never linked.

const KEY = "marcam.fixtures";

/** The holding's sizes each fixture type has (the keys a preset keeps). */
export const PRESET_FIELDS = {
  vise: ["jaw_width", "jaw_height", "opening", "jaws"],
  chuck: ["chuck_diameter", "chuck_length", "chuck"],
  chuck_tailstock: ["chuck_diameter", "chuck_length", "chuck", "tailstock_x", "centre_depth"],
};

function load() {
  try {
    const d = JSON.parse(localStorage.getItem(KEY) || "{}");
    return d && typeof d === "object" ? d : {};
  } catch {
    return {};
  }
}
function store(d) {
  try {
    localStorage.setItem(KEY, JSON.stringify(d));
  } catch {
    // (storage full or off: the presets live as long as the page)
  }
}
function typeOf(d, type) {
  const t = (d[type] ||= {});
  t.presets ||= {};
  return t;
}

/** The presets of a fixture type: { names (sorted), default (a name or null) }. */
export function presetsOf(type) {
  const t = load()[type];
  const names = Object.keys(t?.presets || {}).sort((a, b) => a.localeCompare(b));
  return { names, default: t?.default && names.includes(t.default) ? t.default : null };
}

/** The sizes of holding `h` a preset of `type` keeps (those given). */
export function sizesOf(type, h) {
  const out = {};
  for (const k of PRESET_FIELDS[type] || []) if (h?.[k] != null) out[k] = h[k];
  return out;
}

/** The preset of `type` whose sizes are holding `h`'s, or null. */
export function matchingPreset(type, h) {
  const t = load()[type];
  const mine = JSON.stringify(sizesOf(type, h));
  const { names } = presetsOf(type);
  return names.find((n) => JSON.stringify(sizesOf(type, t.presets[n])) === mine) ?? null;
}

/** Keeps holding `h`'s sizes as preset `name` of `type` (replacing one of that name). */
export function savePreset(type, name, h) {
  const d = load();
  typeOf(d, type).presets[name] = sizesOf(type, h);
  store(d);
}

/** Deletes preset `name` of `type` (and its being the default). */
export function deletePreset(type, name) {
  const d = load();
  const t = typeOf(d, type);
  delete t.presets[name];
  if (t.default === name) delete t.default;
  store(d);
}

/** Makes preset `name` (null: none) the one new setups of `type` start with. */
export function setDefault(type, name) {
  const d = load();
  const t = typeOf(d, type);
  if (name && t.presets[name]) t.default = name;
  else delete t.default;
  store(d);
}

/** Sets holding `h`'s sizes to preset `name` of `type`: those it does not give cleared. */
export function applyPreset(type, name, h) {
  const p = load()[type]?.presets?.[name];
  if (!p) return false;
  for (const k of PRESET_FIELDS[type] || []) {
    if (p[k] != null) h[k] = p[k];
    else delete h[k];
  }
  return true;
}

/** A new setup's holding `h` of `type`: the default preset's sizes, when there is one. */
export function applyDefault(type, h) {
  const { default: name } = presetsOf(type);
  return name ? applyPreset(type, name, h) : false;
}
