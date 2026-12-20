// What build.mjs does for each op test part, step by step, as a person does it in the app.
// Picks are found by their labels in the pick list (what the app shows when hovering them) and
// clicked on the part where they are seen.
import { join } from "node:path";

// the library's rows (regexes on their names)
const T = {
  flat: "Spiral O Metal 3\\.175 x 12",
  flat2: "Spiral O Metal 2 x 8",
  // (kiri_set's walls are 16 deep: a 25 mm flute)
  flat25: "Spiral O 3\\.175 x 25",
  ball: "Ball nose metal 2 x 6",
  drill3: "Drill 3 x 12",
  thread6: "Thread mill M6",
  chamfer4: "Chamfer 90.{0,4} x 4 mm",
  chamfer3: "Chamfer 90.{0,4} x 3\\.175",
  vbit90: "90 deg V-bit, 3\\.175",
  engrave: "Engraving metal 30.{0,4} x 0\\.2 mm",
  thread60: "Engraving metal 60.{0,4} x 0\\.1",
};
// A pick by its label: a regex; "<regex>#n" the n-th (from 0) of those that match. Not one already
// picked (a second click on it would unpick it).
const label = (p) => {
  const m = p.match(/^(.*)#(\d+)$/);
  const re = JSON.stringify(m ? m[1] : p);
  return m
    ? `(x, i, all) => all.filter((y) => new RegExp(${re}).test(y.label)).indexOf(x) === ${m[2]} && !window.__marcam.state.tree.pick?.sel?.has(x.id)`
    : `(x) => new RegExp(${re}).test(x.label) && !window.__marcam.state.tree.pick?.sel?.has(x.id)`;
};

/** Every operation planned, then the summary, the simulation and the shots, then saved. */
async function finish(app, name) {
  await app.planned();
  app.note({ ops: await app.ops(), error: await app.error() });
  await app.view("iso");
  await app.shot("toolpaths");
  await app.simulate();
  app.note({ summary: await app.summary() });
  await app.view("iso");
  await app.shot("simulated");
  await app.save(`${name}.marcam`);
}

/** Operation `title` with `tool`, its picks clicked, then fields typed. */
async function op(app, title, tool, picks = [], fields = {}, before = {}) {
  await app.addOp(title, tool);
  // fields the picks depend on (an indexed op's angle), typed first
  if (Object.keys(before).length) await app.fields(before);
  for (const p of picks) await app.pick(label(p), p);
  if (Object.keys(fields).length) await app.fields(fields);
  await app.settled();
  const form = await app.form();
  // a typed field the form does not show afterwards: noted (and typed once more)
  for (const [k, v] of Object.entries({ ...before, ...fields })) {
    if (form && k in form && typeof v !== "boolean" && String(form[k]).replace(/\s/g, "") !== String(v).replace(/\s/g, "")) {
      app.note({ field: k, typed: v, shown: form[k] });
      await app.fields({ [k]: v });
      await app.settled();
    }
  }
  app.note({ op: title, form: await app.form() });
}

// the block's top face (its Z as Fit to part puts it), the largest flat face
const TOP = "^Flat face at Z-[0-9.]+, 10[0-9][0-9]\\.";

export const RECIPES = {
  async op_block(app, { here }) {
    await app.newProject(join(here, "op_block.stl"));
    await app.setupKind("vise");
    await app.stock({ type: "block", margin: 5, fit: true });
    app.note({ after_fit: (await app.job()).setups[0].stock, models: (await app.job()).models.map((m) => ({ translate: m.translate, rotate: m.rotate })) });
    await app.shot("imported");
    await op(app, "Facing (3-axis)", T.flat, [TOP]);
    // (the shoulder is open to the sides: a boss in a closed pocket could not be picked in the app)
    await op(app, "Pocket (3-axis)", T.flat, ["^Flat face at Z-6\\."]);
    await op(app, "Pocket (3-axis)", T.flat, ["^Pocket 12\\.00 x 10\\.00"], { adaptive: true });
    await op(app, "Pocket (3-axis)", T.flat, ["^Pocket 11\\.99 x 11\\.99.*curved"]);
    await op(app, "3D roughing", T.flat, ["^Pocket 18\\.00 x 18\\.00.*curved"]);
    // (one bore per size: both holes in one bore op bore both at the first one's 8 mm)
    await op(app, "Boring (3-axis)", T.flat, ["^Hole 8\\.00"]);
    await op(app, "Boring (3-axis)", T.flat, ["^Hole 5\\.00"]);
    await op(app, "Drilling / pecking (3-axis)", T.drill3, ["^Hole 3\\.00", "^Hole 3\\.00"]);
    await op(app, "Adaptive finishing (surface finish)", T.ball, ["^Pocket 11\\.99 x 11\\.99.*curved"]);
    await op(app, "3D parallel finishing", T.ball, ["^Pocket 18\\.00 x 18\\.00.*curved"]);
    await op(app, "3D waterline finishing", T.ball, ["^Pocket 18\\.00 x 18\\.00.*curved"]);
    await op(app, "Thread milling (3-axis)", T.thread6, ["^Hole 5\\.00"]);
    await op(app, "Thread milling (3-axis)", T.thread6, ["^Boss 6\\.00"]);
    await op(app, "Chamfer / deburr (3-axis)", T.chamfer4, ["^Hole 8\\.00", "^Edge loop at Z-0\\.[0-9]+ \\(outline"]);
    await op(app, "Engrave paths / text", T.engrave, [TOP], { text: "MARCAM", text_height: 3, text_at: "6, 23" });
    await op(app, "V-carve", T.engrave, [TOP], { paths: "", text: "OK", text_height: 3.5, text_at: "28, 22.5" });
    await op(app, "2D contour (3-axis)", T.flat, ["^Part outline"], { tabs: 4 });
    await finish(app, "op_block");
  },

  // The Kiri:Moto 3-axis set (K1-K8): each new operation beside the closest one marcam had
  // before, on the same part (the before/after). Only the new operation is left on; the befores
  // are paused (a click on their badge plans them).
  async kiri_set(app, { here }) {
    await app.newProject(join(here, "kiri_set.stl"));
    await app.setupKind("vise");
    await app.stock({ type: "block", margin: 12, fit: true });
    app.note({ after_fit: (await app.job()).setups[0].stock, models: (await app.job()).models.map((m) => ({ translate: m.translate, rotate: m.rotate })) });
    await app.shot("imported");
    // K1 before: the part's outline as a 2D contour the bin's whole height (the draft and the
    // foot are wider lower down), and a waterline with the flat tool round every wall
    await op(app, "2D contour (3-axis)", T.flat25, ["^Part outline"], { depth: 16 });
    await op(app, "3D waterline finishing", T.flat25, [], { min_slope: 0, step_down: 2 });
    // K1 after: Outline, nothing picked
    await op(app, "Outline (3-axis)", T.flat25, [], { step_down: 2 });
    // K3 before: 3D roughing as it was; after: with its cut-out pass, the holes left
    await op(app, "3D roughing", T.flat25, [], { step_down: 2 });
    await op(app, "3D roughing", T.flat25, [], { step_down: 2, cut_out: true, omit_through: true });
    // K2 (before: no operation could pick the sloped chamfer edge, nor follow it down)
    // after: Trace along the chamfer's sloped edge, 0.3 under it along its heights; and inside a
    // through-hole's rim from the pocket floor, 1 mm a pass
    await op(app, "Trace (3-axis)", T.flat25, ["^Edge 13\\.5 mm at Z-(4\\.9|4\\.4)"], { depth: 0.3, step_down: 0.3 });
    await op(app, "Trace (3-axis)", T.flat25, ["^Edge 12\\.6 mm at Z-(11\\.00|10\\.50) \\(closed\\)#0"], { side: "inside", depth: 6, step_down: 1 });
    // K4 before: a pocket on the bin's top rim, every offset loop; after: the walls' lap only
    // with a 0.2 mm finish cut, and the area shrunk 0.3 mm off the walls
    await op(app, "Pocket (3-axis)", T.flat25, ["^Flat face at Z-(1\\.00|0\\.50),"], {});
    await op(app, "Pocket (3-axis)", T.flat25, ["^Flat face at Z-(1\\.00|0\\.50),"], { walls_only: true, area_offset: -0.3 });
    // K5 before: the pocket's surface finished in rows; after: in rings from its edge in
    await op(app, "3D parallel finishing", "Ball nose metal 3\\.175 x 10", ["^Surface Z-1(1\\.00|0\\.50)\\.\\.-(1\\.00|0\\.50)"], { pattern: "zigzag" });
    await op(app, "3D parallel finishing", "Ball nose metal 3\\.175 x 10", ["^Surface Z-1(1\\.00|0\\.50)\\.\\.-(1\\.00|0\\.50)"], { pattern: "rings" });
    // K7 before: the two through-holes pecked; after: spotted (mark only, a dwell), then drilled
    // with a dwell at the bottom
    await op(app, "Drilling / pecking (3-axis)", T.drill3, ["^Hole 4\\.00", "^Hole 4\\.00"]);
    await op(app, "Drilling / pecking (3-axis)", T.drill3, ["^Hole 4\\.00", "^Hole 4\\.00"], { mark: 0.5, dwell: 0.5 });
    await op(app, "Drilling / pecking (3-axis)", T.drill3, ["^Hole 4\\.00", "^Hole 4\\.00"], { peck: 0, dwell: 1 });
    await finish(app, "kiri_set");
  },

  async op_turned(app, { here }) {
    await app.newProject(join(here, "op_turned.stl"));
    await app.setupKind("rotary");
    await app.stock({ type: "round", fields: { stDia: 14, stLen: 48 } });
    app.note({ stock: (await app.job()).setups[0].stock, models: (await app.job()).models.map((m) => ({ translate: m.translate, rotate: m.rotate, axis: m.axis })) });
    await app.shot("imported");
    // (Rotary turning works from a revolved profile only, not a mesh: the app's own knob example has it)
    await op(app, "Rotary roughing (mesh)", T.flat);
    await op(app, "Rotary parallel (4-axis simultaneous)", T.flat, [], { pattern: "spiral", stepover_mm: 0.4 });
    await op(app, "Knurl (diamond or straight)", T.vbit90, ["^Cylinder 13\\.00 mm"]);
    await op(app, "Rotary thread (4-axis)", T.thread60, ["^Cylinder 10\\.00 mm"]);
    // (its default edge: the front face's, X0 at 10 mm)
    await op(app, "V-bit flank chamfer", T.chamfer4);
    await op(app, "Rotary deburr (4-axis simultaneous)", T.chamfer4);
    await op(app, "Parting (cut-off)", T.flat, ["^Shoulder X-27\\.00"], { top: "" });
    await finish(app, "op_turned");
  },

  async op_sculpt(app, { here }) {
    await app.newProject(join(here, "op_sculpt.stl"));
    await app.setupKind("indexed");
    await app.stock({ type: "round", fields: { stDia: 14, stLen: 56 } });
    app.note({ stock: (await app.job()).setups[0].stock, models: (await app.job()).models.map((m) => ({ translate: m.translate, rotate: m.rotate, axis: m.axis })) });
    await app.shot("imported");
    await op(app, "Facing (3-axis)", T.flat, ["^Flat face at Z5"]);
    // the other flat, at A180 (picked from under the part it is "Flat face at Z5" too, turned up;
    // picked at A0 here and the op turned after, the same outline)
    await op(app, "Facing (3-axis)", T.flat, ["^Flat face at Z5"], { index_a: 180, depth: 2 });
    // (the hole is seen from no view in the app, and picked it reads "blind, 2.40 deep": it goes
    // right through the flats, Z5 to Z-5, typed; from Z7, the bar's top, as a drill from the
    // flat's Z5 rapids across the uncut bar beside it)
    await op(app, "Drilling / pecking (3-axis)", T.drill3, [], { points: "-33.5 0", top: 7, depth: 12.5 });
    await app.planned();
    app.note({ setup1: await app.ops(), summary: await app.summary() });
    await app.shot("indexed");
    await app.addSetup("rotary");
    app.note({ setup2: (await app.job()).setups[1] && { kind: (await app.job()).setups[1].kind, stock: (await app.job()).setups[1].stock } });
    await op(app, "Rotary roughing (mesh)", T.flat);
    // (the picks leave x_range at the whole part, and over the whole part the finish cuts 1.6 mm
    // into the neck at X-10: typed to the picked sections)
    await op(app, "Rotary parallel (4-axis simultaneous)", T.ball, ["^Cylinder 12\\.[0-9]+ mm"], { pattern: "line", stepover_deg: 3, x_range: "-9, 0" });
    await op(app, "Rotary parallel (4-axis simultaneous)", T.ball, ["^Revolved surface X-18"], { x_range: "-19, -10" });
    await op(app, "Rotary adaptive finishing (surface finish)", T.ball, [], { x_range: "-29, -20" });
    await op(app, "Parting (cut-off)", T.flat, ["^Shoulder X-37\\.00"], { top: "" });
    await finish(app, "op_sculpt");
  },

  async op_impeller(app, { here }) {
    await app.newProject(join(here, "op_impeller.stl"));
    await app.setupKind("rotary");
    await app.stock({ type: "round", fields: { stDia: 16, stLen: 34 } });
    app.note({ stock: (await app.job()).setups[0].stock });
    await app.shot("imported");
    await op(app, "Rotary roughing (mesh)", T.flat);
    await op(app, "Rotary pocket (4-axis simultaneous)", T.flat2);
    await op(app, "Rotary flowline (4-axis simultaneous)", T.ball);
    await op(app, "Rotary wall finishing (4-axis simultaneous)", T.ball);
    await op(app, "Rotary deburr (4-axis simultaneous)", T.chamfer3);
    await op(app, "Parting (cut-off)", T.flat, ["^Shoulder X-13\\.50"], { top: "" });
    await finish(app, "op_impeller");
  },
};
