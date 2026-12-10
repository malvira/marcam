// What build.mjs does for each op test part, step by step, as a person does it in the app.
// Picks are found by their labels in the pick list (what the app shows when hovering them) and
// clicked on the part where they are seen.
import { join } from "node:path";

// the library's rows (regexes on their names)
const T = {
  flat: "Spiral O Metal 3\\.175 x 12",
  flat2: "Spiral O Metal 2 x 8",
  ball: "Ball nose metal 2 x 6",
  drill3: "Drill 3 x 12",
  thread6: "Thread mill M6",
  chamfer4: "Chamfer 90.{0,4} x 4 mm",
  chamfer3: "Chamfer 90.{0,4} x 3\\.175",
  vbit90: "90 deg V-bit, 3\\.175",
  engrave: "Engraving metal 30.{0,4} x 0\\.2 mm",
  thread60: "Engraving metal 60.{0,4} x 0\\.1",
};
// (not one already picked: a second click on it would unpick it)
const label = (re) => `(x) => new RegExp(${JSON.stringify(re)}).test(x.label) && !window.__marcam.state.tree.pick?.sel?.has(x.id)`;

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
async function op(app, title, tool, picks = [], fields = {}) {
  await app.addOp(title, tool);
  for (const p of picks) await app.pick(label(p), p);
  if (Object.keys(fields).length) await app.fields(fields);
  await app.settled();
  app.note({ op: title, form: await app.form() });
}

export const RECIPES = {
  async op_block(app, { here }) {
    await app.newProject(join(here, "op_block.stl"));
    await app.setupKind("vise");
    await app.stock({ type: "block", margin: 5, fit: true });
    app.note({ after_fit: (await app.job()).setups[0].stock, models: (await app.job()).models.map((m) => ({ translate: m.translate, rotate: m.rotate })) });
    await app.shot("imported");
    await op(app, "Facing (3-axis)", T.flat, ["^Flat face at Z-1\\.00, 10"]);
    await op(app, "Pocket (3-axis)", T.flat, ["^Flat face at Z-7\\.00"]);
    await op(app, "Pocket (3-axis)", T.flat, ["^Pocket 12\\.00 x 10\\.00"], { adaptive: true });
    await op(app, "Pocket (3-axis)", T.flat, ["^Pocket 11\\.99 x 11\\.99.*curved"]);
    await op(app, "3D roughing", T.flat, ["^Pocket 18\\.00 x 18\\.00.*curved"]);
    await op(app, "Boring (3-axis)", T.flat, ["^Hole 8\\.00", "^Hole 5\\.00"]);
    await op(app, "Drilling / pecking (3-axis)", T.drill3, ["^Hole 3\.00", "^Hole 3\.00"]);
    await op(app, "Adaptive finishing (surface finish)", T.ball, ["^Surface Z-3\\.50"]);
    await op(app, "3D parallel finishing", T.ball, ["^Surface Z-5\\.00"]);
    await op(app, "3D waterline finishing", T.ball, ["^Surface Z-5\\.00"]);
    await op(app, "Thread milling (3-axis)", T.thread6, ["^Hole 5\\.00"]);
    await op(app, "Thread milling (3-axis)", T.thread6, ["^Boss 6\\.00"]);
    await op(app, "Chamfer / deburr (3-axis)", T.chamfer4, ["^Hole 8\\.00", "^Edge loop at Z-1\\.00 \\(outline"]);
    await op(app, "Engrave paths / text", T.engrave, ["^Flat face at Z-1\\.00, 10"], { text: "MARCAM", text_height: 3, text_at: "6, 23" });
    await op(app, "V-carve", T.engrave, ["^Flat face at Z-1\\.00, 10"], { text: "OK", text_height: 3.5, text_at: "28, 22.5" });
    await op(app, "2D contour (3-axis)", T.flat, ["^Part outline"], { tabs: 4 });
    await finish(app, "op_block");
  },
  async op_turned(app, { here }) {
    await app.newProject(join(here, "op_turned.stl"));
    await app.setupKind("rotary");
    await app.stock({ type: "round", fields: { stDia: 14, stLen: 48 } });
    app.note({ stock: (await app.job()).setups[0].stock, models: (await app.job()).models.map((m) => ({ translate: m.translate, rotate: m.rotate, axis: m.axis })) });
    await app.shot("imported");
    // (Rotary turning works from a revolved profile only, not a mesh: the app's own knob example has it)
    await op(app, "Rotary roughing (mesh)", T.flat);
    await op(app, "Rotary finishing (mesh)", T.flat);
    await op(app, "Knurl (diamond or straight)", T.vbit90, ["^Cylinder 13\.00 mm"]);
    await op(app, "Rotary thread (4-axis)", T.thread60, ["^Cylinder 10\.00 mm"]);
    await op(app, "V-bit flank chamfer", T.chamfer4, ["^Round edge at X0\.00, 10\.00"]);
    await op(app, "Rotary deburr (4-axis simultaneous)", T.chamfer4);
    await op(app, "Parting (cut-off)", T.flat, ["^Round edge at X-27\.00"]);
    await finish(app, "op_turned");
  },

  async op_sculpt(app, { here }) {
    await app.newProject(join(here, "op_sculpt.stl"));
    await app.setupKind("indexed");
    await app.stock({ type: "round", fields: { stDia: 14, stLen: 56 } });
    app.note({ stock: (await app.job()).setups[0].stock, models: (await app.job()).models.map((m) => ({ translate: m.translate, rotate: m.rotate, axis: m.axis })) });
    await app.shot("imported");
    await op(app, "Facing (3-axis)", T.flat, ["^Flat face"]);
    await op(app, "Drilling / pecking (3-axis)", T.drill3, ["^Hole 3\.00"]);
    await app.planned();
    app.note({ setup1: await app.ops(), summary: await app.summary() });
    await app.shot("indexed");
    await app.addSetup("rotary");
    app.note({ setup2: (await app.job()).setups[1] && { kind: (await app.job()).setups[1].kind, stock: (await app.job()).setups[1].stock } });
    await op(app, "Rotary roughing (mesh)", T.flat);
    await op(app, "Rotary finishing (mesh)", T.ball, ["^Cylinder 12\.00 mm"]);
    await op(app, "Rotary parallel (4-axis simultaneous)", T.ball, ["^Revolved surface X-18"]);
    await op(app, "Rotary adaptive finishing (surface finish)", T.ball, ["^Surface X-29\.00\.\.-20", "^Surface X-29\.00\.\.-20", "^Surface X-29\.00\.\.-20"]);
    await op(app, "Parting (cut-off)", T.flat, ["^Shoulder X-37\.00"]);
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
    await op(app, "Parting (cut-off)", T.flat, ["^Shoulder X-13\.50"]);
    await finish(app, "op_impeller");
  },
};

