// Picking a surface finer than the part's faces (split at sharp edges only: a blade and the hub it
// runs into are one face). Four tools while a finishing operation picks: Features (as before),
// Patches (split where the part turns), Grow (from a click until an edge) and Brush; Erase takes
// away with any of the last three. What is picked is a set of triangles, kept in the operation's
// faces as one id ("tri:<the part's triangles>:<out>.<in>.<out>...", base 36; as the engine's
// surface.rs reads it).

/** The operations that finish only the triangles picked. */
// (Mar: rotary adaptive finishing picked the same way as the other 4th-axis finishes)
export const PAINTABLE = ["raster3d", "waterline", "rotary_finish", "rotary_parallel", "rotary_flowline", "rotary_adaptive_finish"];

export function encodePainted(on) {
  const runs = [];
  let now = 0, n = 0;
  for (let k = 0; k < on.length; k++) {
    if (on[k] !== now) {
      runs.push(n.toString(36));
      now = on[k];
      n = 0;
    }
    n++;
  }
  if (now) runs.push(n.toString(36));
  return `tri:${on.length}:${runs.join(".")}`;
}

/** The triangles of a painted id (null: another part's, or not readable). */
export function decodePainted(id, count) {
  const m = /^(?:tri|pick):(\d+):([0-9a-z.]*)$/.exec(id || "");
  if (!m || +m[1] !== count) return null;
  const on = new Uint8Array(count);
  let at = 0, now = 0;
  for (const r of m[2].split(".")) {
    if (!r) continue;
    const n = parseInt(r, 36);
    if (at + n > count) return null;
    if (now) on.fill(1, at, at + n);
    at += n;
    now ^= 1;
  }
  return on;
}

export const isPainted = (id) => typeof id === "string" && id.startsWith("tri:");

export function setupSurfacePick(ctx) {
  const { t, state, engine, $, setup, opById, modelOf, regionsDone, after } = ctx;
  /** The tool in hand and its settings (kept from one operation to the next). */
  const s = (t.surf = { tool: "features", erase: false, edge: 15, spread: 90, brush: null });
  let mesh = null; // {key, next, turn, size}
  let patches = null; // {key, of, count}
  let loading = null;
  let failed = null; // (what was asked for and refused: not asked again and again)
  let stroke = null;
  let hovered = null;
  let hoverIn = null;

  const op = () => opById(t.selected);
  const painting = () => t.picking && t.pick && s.tool !== "features" && allowed(op());
  const allowed = (o) => !!o && PAINTABLE.includes(o.type) && modelOf()?.kind === "mesh";
  const count = () => t.regions.of.length;
  const idOf = (o) => o?.geometry?.find((g) => g.kind === "faces" && g.model === t.regions?.model)?.ids.find(isPainted) || null;

  /** The picked triangles as the operation has them (an undo, another operation: again). */
  function sync() {
    const pk = t.pick;
    if (!pk || !t.regions) return;
    const id = idOf(op());
    if (pk.paintedId === id && pk.tris) return;
    const on = id ? decodePainted(id, count()) : null;
    if (id && !on) pk.notes = ["the painted surface is of another part: paint it again"];
    pk.tris = on || new Uint8Array(count());
    pk.paintedId = id;
  }

  const painted = () => {
    sync();
    let n = 0;
    const a = t.pick?.tris;
    if (a) for (let k = 0; k < a.length; k++) n += a[k];
    return n;
  };

  // ---------------------------------------------------------------- what the engine knows
  const modelKey = () => `${t.regions.model}|${setup().id}|${count()}|${state.mesh?.length}`;
  const ask = (extra) => engine("surfacePatches", t.doc, { model: t.regions.model, setup: setup().id, ...extra }, state.mesh);
  const buf = (b, T) => {
    const u = typeof b === "string" ? Uint8Array.from(atob(b), (c) => c.charCodeAt(0)) : b;
    return new T(u.buffer, u.byteOffset, u.byteLength / 4);
  };

  async function ready() {
    const key = modelKey();
    const pkey = `${key}|${s.edge}|${s.spread}`;
    if (mesh?.key === key && (s.tool !== "patches" || patches?.key === pkey)) return true;
    const mine = (loading = {});
    try {
      const { result } = await ask(s.tool === "patches" ? { edge: s.edge, spread: s.spread } : {});
      if (loading !== mine || !t.picking || modelKey() !== key) return false;
      mesh = { key, next: buf(result.next, Int32Array), turn: buf(result.turn, Float32Array) };
      if (result.patch_of) patches = { key: pkey, of: buf(result.patch_of, Uint32Array), count: result.patches };
      return true;
    } catch (e) {
      if (t.pick) t.pick.notes = [e.message];
      failed = pkey;
      return false;
    } finally {
      if (loading === mine) {
        loading = null;
        hovered = null;
        info();
        paint();
      }
    }
  }

  // ---------------------------------------------------------------- the sets each tool takes
  function patchOf(k) {
    if (!patches || !patches.key.startsWith(modelKey())) return [];
    const p = patches.of[k], out = [];
    for (let j = 0; j < patches.of.length; j++) if (patches.of[j] === p) out.push(j);
    return out;
  }

  function grownFrom(k) {
    const seen = new Uint8Array(count());
    const out = [k];
    seen[k] = 1;
    for (let i = 0; i < out.length; i++) {
      for (let e = 3 * out[i]; e < 3 * out[i] + 3; e++) {
        const j = mesh.next[e];
        if (j >= 0 && !seen[j] && mesh.turn[e] <= s.edge) {
          seen[j] = 1;
          out.push(j);
        }
      }
    }
    return out;
  }

  /** (a sliver the click happened on, a few triangles the surface round it does not reach: grown
   *  from beside it) */
  function grown(k) {
    const out = grownFrom(k);
    if (out.length >= 8 || count() < 64) return out;
    const near = [k];
    const been = new Set(near);
    for (let i = 0; i < near.length && near.length < 24; i++) {
      for (let e = 3 * near[i]; e < 3 * near[i] + 3; e++) {
        const j = mesh.next[e];
        if (j >= 0 && !been.has(j)) {
          been.add(j);
          near.push(j);
          const g = grownFrom(j);
          if (g.length >= 64) return g.includes(k) ? g : [...g, k];
        }
      }
    }
    return out;
  }

  /** The triangles round `k` within the brush of `p`, reached from it over the surface (not the
   *  other side of a thin wall). */
  function brushed(k, p) {
    const tri = t.regions.tri, r2 = s.brush * s.brush;
    const near = (j) => {
      let cx = 0, cy = 0, cz = 0;
      for (let v = 9 * j; v < 9 * j + 9; v += 3) {
        const x = tri[v] - p.x, y = tri[v + 1] - p.y, z = tri[v + 2] - p.z;
        cx += x / 3;
        cy += y / 3;
        cz += z / 3;
      }
      return cx * cx + cy * cy + cz * cz <= r2;
    };
    const seen = new Set([k]);
    const out = [k];
    for (let i = 0; i < out.length; i++) {
      for (let e = 3 * out[i]; e < 3 * out[i] + 3; e++) {
        const j = mesh.next[e];
        if (j >= 0 && !seen.has(j) && near(j)) {
          seen.add(j);
          out.push(j);
        }
      }
    }
    return out;
  }

  // ---------------------------------------------------------------- drawing
  /** The picked triangles' colour over the features' (`list`: those only, as a stroke goes). */
  function paint(list = null) {
    const pk = t.pick;
    if (!t.pickMesh || !pk) return;
    sync();
    const attr = t.pickMesh.geometry.attributes.color;
    const col = attr.array;
    const set = (k, c) => {
      const at = 9 * k;
      for (let v = 0; v < 9; v += 3) {
        col[at + v] = c[0];
        col[at + v + 1] = c[1];
        col[at + v + 2] = c[2];
      }
    };
    if (list) {
      let lo = Infinity, hi = -1;
      for (const k of list) {
        set(k, pk.tris[k] ? ctx.colors.sel : ctx.colors.ok);
        if (k < lo) lo = k;
        if (k > hi) hi = k;
      }
      if (hi >= 0) {
        attr.addUpdateRange?.(9 * lo, 9 * (hi - lo + 1));
        attr.needsUpdate = true;
      }
      return;
    }
    const on = pk.tris;
    const free = painting();
    // (picking begun again meanwhile, its answer thrown away: asked again)
    if (free && !loading) {
      const pkey = `${modelKey()}|${s.edge}|${s.spread}`;
      if (failed !== pkey && (mesh?.key !== modelKey() || (s.tool === "patches" && patches?.key !== pkey))) ready().then(() => info());
    }
    const split = free && s.tool === "patches" && patches?.key.startsWith(modelKey()) ? patches.of : null;
    for (let k = 0; k < on.length; k++) {
      if (on[k]) set(k, ctx.colors.sel);
      // (patches: told apart by their shade)
      else if (split) {
        const h = ((split[k] * 2654435761) >>> 0) / 4294967296;
        const c = ctx.colors.ok;
        set(k, [c[0] * (0.55 + 0.5 * h), c[1] * (0.6 + 0.35 * ((h * 7) % 1)), c[2] * (0.6 + 0.4 * ((h * 13) % 1))]);
      } else if (free) set(k, ctx.colors.ok);
    }
    if (free && hovered) for (const k of hovered) if (!on[k] || s.erase) set(k, ctx.colors.hover);
    attr.clearUpdateRanges?.();
    attr.needsUpdate = true;
  }

  // ---------------------------------------------------------------- the form's row
  function html(o) {
    if (!t.picking || !t.pick || !allowed(o)) return "";
    const b = (id, name, title) => `<button type="button" data-surf="${id}" class="${s.tool === id ? "on" : ""}" aria-pressed="${s.tool === id}" title="${title}">${name}</button>`;
    let out = `<div class="row small surf-tools" id="surfTools" role="group" aria-label="What a click on the part picks">
      ${b("features", "Features", "Pick the part's faces and features, whole")}
      ${b("patches", "Patches", "Split the part where it turns, and pick the pieces")}
      ${b("grow", "Grow", "From a click, over the surface until an edge")}
      ${b("brush", "Brush", "Paint on the part (drag)")}
      ${s.tool === "features" ? "" : `<button type="button" data-surf-erase class="${s.erase ? "on" : ""}" aria-pressed="${s.erase}" title="Take away instead (or hold Shift)">Erase</button>`}</div>`;
    if (s.tool === "features") return out + (painted() ? `<div class="small muted" id="surfInfo">${infoText()}</div>` : "");
    const slider = (id, name, min, max, step, v, unit, title) =>
      `<label class="surf-slider" title="${title}">${name} <input type="range" data-surf-set="${id}" min="${min}" max="${max}" step="${step}" value="${v}"><span data-surf-val="${id}">${v}${unit}</span></label>`;
    out += '<div class="small" id="surfSettings">';
    if (s.tool !== "brush") out += slider("edge", "Edge", 2, 90, 1, s.edge, "°", "Stop where the part turns more than this (over a hundredth of its size: a small fillet is an edge)");
    if (s.tool === "patches") out += slider("spread", "Patch", 5, 180, 5, s.spread, "°", "A patch turns no more than this from where it began: less, finer patches");
    if (s.tool === "brush") {
      const size = partSize();
      out += slider("brush", "Brush", +(size / 200).toPrecision(2), +(size / 6).toPrecision(2), +(size / 400).toPrecision(1), s.brush, " mm", "The brush's radius");
    }
    return `${out}</div><div class="small muted" id="surfInfo">${infoText()}</div>`;
  }

  function partSize() {
    const tri = t.regions.tri;
    const lo = [Infinity, Infinity, Infinity], hi = [-Infinity, -Infinity, -Infinity];
    for (let k = 0; k < tri.length; k += 3) {
      for (let q = 0; q < 3; q++) {
        const v = tri[k + q];
        if (v < lo[q]) lo[q] = v;
        if (v > hi[q]) hi[q] = v;
      }
    }
    return Math.hypot(hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]) || 1;
  }

  function infoText() {
    const n = painted();
    const part = n ? `${n.toLocaleString("en-US")} of ${count().toLocaleString("en-US")} triangles picked` : "no triangles picked";
    if (loading) return `${part} · looking at the surface...`;
    if (s.tool === "patches" && patches) return `${part} · ${patches.count.toLocaleString("en-US")} patches`;
    return part;
  }
  const info = () => {
    const el = $("surfInfo");
    if (el) el.textContent = infoText();
  };

  async function take(tool) {
    s.tool = tool;
    hovered = null;
    if (tool === "brush" && s.brush == null) s.brush = +(partSize() / 30).toPrecision(2);
    if (t.pick) t.pick.hover = null;
    regionsDone();
    if (tool !== "features") await ready();
    regionsDone();
  }

  /** A click or a change in the form's row: true when it was one of its own. */
  function onClick(el) {
    const b = el.closest?.("[data-surf]");
    if (b) {
      take(b.dataset.surf);
      return true;
    }
    if (el.closest?.("[data-surf-erase]")) {
      s.erase = !s.erase;
      regionsDone();
      return true;
    }
    return false;
  }
  let wait = 0;
  function onInput(el) {
    const id = el.dataset?.surfSet;
    if (!id) return false;
    s[id] = +el.value;
    const v = el.parentElement.querySelector(`[data-surf-val="${id}"]`);
    if (v) v.textContent = `${el.value}${id === "brush" ? " mm" : "°"}`;
    if (id !== "brush") {
      clearTimeout(wait);
      wait = setTimeout(() => {
        hovered = null;
        ready();
      }, 120);
    }
    return true;
  }

  // ---------------------------------------------------------------- the 3D view
  function hit(px, py) {
    const v = state.three;
    const el = v.renderer.domElement;
    const ndc = new v.THREE.Vector2((px / el.clientWidth) * 2 - 1, -(py / el.clientHeight) * 2 + 1);
    const ray = new v.THREE.Raycaster();
    ray.setFromCamera(ndc, v.camera);
    const h = ray.intersectObject(t.pickMesh)[0] || null;
    // (in the part's own frame)
    if (h) t.pickMesh.worldToLocal(h.point);
    return h;
  }

  function apply(list, erase) {
    sync();
    const on = t.pick.tris;
    const want = erase ? 0 : 1;
    const changed = [];
    for (const k of list) {
      if (on[k] !== want) {
        on[k] = want;
        changed.push(k);
      }
    }
    return changed;
  }

  /** The operation's faces with what is painted now, as one edit (planned again). */
  async function commit() {
    const o = op();
    const pk = t.pick;
    const n = painted();
    const model = t.regions.model;
    const others = (o.geometry || []).find((g) => g.kind === "faces" && g.model === model)?.ids.filter((id) => !isPainted(id)) || [];
    const rest = (o.geometry || []).filter((g) => !(g.kind === "faces" && g.model === model));
    const id = n ? encodePainted(pk.tris) : null;
    const ids = [...others, ...(id ? [id] : [])];
    if (ids.length) rest.push({ kind: "faces", model, ids });
    if (rest.length) o.geometry = rest;
    else delete o.geometry;
    delete o.error;
    pk.paintedId = id;
    pk.notes = [];
    await after(n ? `${n.toLocaleString("en-US")} triangles` : "nothing painted");
  }

  const erasing = (ev) => s.erase !== !!ev.shiftKey;

  /** A press on the part with the brush: the stroke begins (the view does not turn). */
  function down(ev, px, py) {
    if (!painting() || s.tool !== "brush" || ev.button !== 0 || mesh?.key !== modelKey()) return false;
    const h = hit(px, py);
    if (!h) return false;
    state.three.controls.enabled = false;
    stroke = { at: [px, py], changed: 0, erase: erasing(ev) };
    dab(h);
    return true;
  }
  function dab(h) {
    const c = apply(brushed(h.faceIndex, h.point), stroke.erase);
    stroke.changed += c.length;
    if (c.length) {
      paint(c);
      const v = state.three;
      v.renderer.render(v.scene, v.camera);
    }
  }
  function move(px, py) {
    if (!stroke) return false;
    const [x, y] = stroke.at;
    const n = Math.min(12, Math.max(1, Math.ceil(Math.hypot(px - x, py - y) / 8)));
    for (let k = 1; k <= n; k++) {
      const h = hit(x + ((px - x) * k) / n, y + ((py - y) * k) / n);
      if (h) dab(h);
    }
    stroke.at = [px, py];
    return true;
  }
  function up() {
    if (!stroke) return false;
    const { changed } = stroke;
    stroke = null;
    if (state.three) state.three.controls.enabled = true;
    if (t.pickMesh) {
      t.pickMesh.geometry.attributes.color.clearUpdateRanges?.();
      paint();
    }
    if (changed) commit();
    return true;
  }

  /** A click on the part with a tool in hand: true when it was one. */
  function click(ev, px, py) {
    if (!painting()) return false;
    if (s.tool === "brush") return true;
    const h = hit(px, py);
    if (!h) return false;
    if (mesh?.key !== modelKey()) return true;
    const list = s.tool === "grow" ? grown(h.faceIndex) : patchOf(h.faceIndex);
    // (all of it picked already: a click takes it away, as with a feature)
    sync();
    const all = list.length && list.every((k) => t.pick.tris[k]);
    if (apply(list, erasing(ev) || all).length) {
      hovered = null;
      paint();
      commit();
    }
    return true;
  }

  let frame = 0, hoverKey = -1;
  function hover(px, py) {
    if (!painting()) return false;
    if (s.tool === "brush" || frame || stroke) return true;
    frame = requestAnimationFrame(() => {
      frame = 0;
      if (!painting() || stroke || mesh?.key !== modelKey()) return;
      const h = hit(px, py);
      const k = h ? (s.tool === "patches" ? (patches?.of[h.faceIndex] ?? -1) : h.faceIndex) : -1;
      if (k === hoverKey && (k < 0) === !hovered) return;
      // (Grow: still within what is lit up)
      if (s.tool === "grow" && h && hoverIn?.[h.faceIndex]) return;
      hoverKey = k;
      hovered = h ? (s.tool === "grow" ? grown(h.faceIndex) : patchOf(h.faceIndex)) : null;
      hoverIn = null;
      if (hovered && s.tool === "grow") {
        hoverIn = new Uint8Array(count());
        for (const j of hovered) hoverIn[j] = 1;
      }
      paint();
    });
    return true;
  }

  return { html, onClick, onInput, paint, painted, sync, down, move, up, click, hover, painting, allowed, infoText, get stroke() { return stroke; } };
}
