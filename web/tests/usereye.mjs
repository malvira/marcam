// The "user-eye" suite (Mar: features reported live that were not on the screen). It drives
// the app only as a person does, and believes only what is on the screen:
// - real mouse clicks and drags at the screen positions of visible things, typing into the
//   focused field, a file through the file chooser; no app internals, no window.* hooks, no
//   state set directly (the page's DOM is read only for where visible things are, and what
//   they say);
// - asserts on screenshots (pixels of the visible view), what is under the pointer, how many
//   3D views are drawn; never on the app's own variables.
// Mar's path: a fresh page, New project, the knob STL imported, the setup switched to a
// 3-axis vise; the handles there (their red, green and blue in the view), the stock's size
// typed digit by digit (the stock drawn wider as typed), a handle dragged (the part moved on
// screen, its value shown), planned again with nothing pressed; no dialog, no Generate card,
// no red error on the way. Then a setup added (the cut result carried): its handles too.
//
//   node web/tests/usereye.mjs            served from this checkout, as :8000 serves it
//   node web/tests/usereye.mjs --url http://127.0.0.1:8000/web/   (after a deploy)
//
// Screenshots go to web/tests/screenshots/usereye/ (kept on a failure for CI).
//
// The harness (the browser, the options, SECTION_S, IN_FAST, want, check, shot) is
// web/tests/usereye/common.mjs; the sections are in the views under web/tests/usereye/, run here in
// this order (the core path first, then each view's sections in turn: the order they always ran in).
// A view takes the helpers of the ones before it (`shared`: the core path's settled, typeInto, ...).

import { check, fails, ONLY, SECTIONS, shot, shots, url, wanted } from "./usereye/common.mjs";
import core from "./usereye/core.mjs";
import placing from "./usereye/placing.mjs";
import toolpaths from "./usereye/toolpaths.mjs";
import rotary from "./usereye/rotary.mjs";
import playback from "./usereye/playback.mjs";
import projects from "./usereye/projects.mjs";
import materialLeft from "./usereye/material-left.mjs";
import sharp from "./usereye/sharp.mjs";
import operations from "./usereye/operations.mjs";
import kiri from "./usereye/kiri.mjs";
import features from "./usereye/features.mjs";
import pockets from "./usereye/pockets.mjs";
import finishing from "./usereye/finishing.mjs";
import setups from "./usereye/setups.mjs";
import finishTest from "./usereye/finish-test.mjs";
import planning from "./usereye/planning.mjs";
import stockView from "./usereye/stock-view.mjs";
import walls from "./usereye/walls.mjs";
import handles from "./usereye/handles.mjs";
import files from "./usereye/files.mjs";
import app from "./usereye/app.mjs";

const VIEWS = [
  core, placing, toolpaths, rotary, playback, projects, materialLeft, sharp, operations, kiri, features,
  pockets, finishing, setups, finishTest, planning, stockView, walls, handles, files, app,
];
const shared = {};
try {
  for (const view of VIEWS) Object.assign(shared, await view(shared));
} catch (e) {
  check(`the path could be followed (${e.message.replace(/\s*\n\s*/g, " | ")})`, false, (e.stack || "").split("\n").filter((l) => /usereye[./\\]/.test(l)).map((l) => l.trim()).join(" < "));
  await shot("failure").catch(() => {});
}
if (ONLY && !wanted.length) check(`--only "${ONLY}" names a section`, false);
if (SECTIONS && SECTIONS.some((h) => !wanted.includes(h))) check(`MARCAM_USEREYE_SECTIONS names sections (${SECTIONS.filter((h) => !wanted.includes(h)).join("; ")} not found)`, false);
console.log(`\n${fails.length ? `${fails.length} FAILED` : "all passed"} (${url}); screenshots in ${shots}`);
process.exit(fails.length ? 1 : 0);
