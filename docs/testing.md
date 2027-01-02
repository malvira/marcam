# Testing

## One page: how to run, what gates

On chug (Linux, since 2026-12-21) every browser, GPU or user-eye run goes through the test lock, one
holder at a time:

```bash
bash ~/ClaudeCode/pc-test-lock/pc-test-lock.sh <your-name> -- sh scripts/check.sh --fast
bash ~/ClaudeCode/pc-test-lock/pc-test-lock.sh --status        # who holds it
```

| What | Command | Gates a merge | Time |
| --- | --- | --- | --- |
| Fast suite | `sh scripts/check.sh --fast` (log ends `FAST CHECKS PASSED in N s`) | **yes** | 10 min at most |
| The feature's own user-eye check | `node web/tests/usereye.mjs --only "<heading words>"` on a test port, not 8000/8001 | **yes**, for that feature | minutes |
| The same, after deploy | `... --url http://127.0.0.1:8000/web/ --only "<heading words>"`; only now is it "live" | yes | minutes |
| Full suite | `sh scripts/check.sh`; or GitHub's `full-*` tag run, read with `node scripts/full-suite.mjs` | **never** | long |
| GPU part (before a stable) | `node scripts/gpu-part.mjs` | gates `:8001` only | |
| Frame budgets | `node web/tests/perf.mjs --gate` (`MARCAM_E2E_GPU=1`) | no | |

- The browser suites run in software GL; the exact stock view, frame times and WebGPU need
  `MARCAM_E2E_GPU=1` and the GPU lock ([GPU and WebGL](#gpu-and-webgl)). Exit 86 means the GPU was
  reset, 87 that the llm-server was generating, or could not be read, during a frame-time run (neither a pass nor a
  failure).
- The fast suite stops at its first failure; the full suite runs on and lists every failure at the end
  (`--stop` ends it at the first). A user-eye check lists its FAILs.
- Read the result, not a wrapper's exit code. Report only what the log says. A skip is a skip.
- Don't edit a checkout while a suite runs in it (the browser tests serve it live).
- While fixing, rerun only what failed; run the whole gate once at the end.
- A change that alters what the app does updates `e2e.mjs` and its user-eye section in the same commit.
- The fixtures that are Mar's own parts (`fixtures-local`) are never committed; tests that use them skip
  when they are absent.

Before a feature merges: the fast suite and its own user-eye check. After it is deployed: its
user-eye check against `:8000` ([release.md](release.md)).

The browser suites need the engine built (`sh scripts/build-wasm.sh`, which `check.sh` does) and
Chrome, Edge or Chromium. They use no npm packages. Each serves the checkout to itself with
`scripts/serve.py`, as :8000 is served (Python's own `http.server` queues 5 connections, and a burst past them can
lose a script on Windows).

## The fast suite (the gate)

```bash
sh scripts/check.sh --fast
```

[fast.yml](../.github/workflows/fast.yml) runs the same on every push to a branch and PR (Ubuntu). It covers:

- format and clippy;
- the engine's unit tests and its fast tests, one test binary (`crates/marcam-core/tests/fast/`, `--test fast`; a
  file there is in the gate, [The engine's test binaries](#the-engines-test-binaries)): the goldens, export, gouge, collision and simulation tests, and one
  regression test per fixed bug in rotary, pocket, roughing and flowline planning, and Import NC (`import_nc.rs`), and the seeded fuzzing of the file readers (`reader_fuzz.rs`, 2 s) (the list, with
  what each guards against, is [History of the fast suite](#history-of-the-fast-suite) at the end of this page);
- the command line's tests and the WebAssembly build under Node;
- the web app's JS unit tests, with the installable app's `pwa.test.mjs`;
- `scripts/check-doc-paths.mjs` (B5, under a second): every doc (README, CLAUDE, CONTRIBUTING, AGENTS, `docs/**`) names only repo paths that exist. It reads markdown links (from the doc's folder) and backticked paths that start with a top-level folder or end in a known extension (from the repo root; `crates/`, `web/`, `scripts/`, `docs/`, `examples/`, `adapters/`, `skills/` and `.github/` exactly, any other as the tail of a tracked path, so crate-relative `tests/fast/golden.rs` passes), skips fenced code blocks, drops `:line` and `#anchor`, and wants a `*` glob to match a file. "Exists" means tracked by git. Paths meant not to exist (build output, local-only parts, SolidCraft's crates, files outside the repo, runtime file names) are in the `ALLOW` list at the top of the script, each with a reason; a stale reference is fixed in the doc, not allowed;
- `scripts/check-test-mods.mjs` (under a second): every `.rs` file beside a test binary's `main.rs` is one of its
  modules (one that is not would never run, and nothing would say so);
- `e2e.mjs` in its fast form (the app loads, plans, simulates, plays, saves G-code);
- `usereye.mjs --fast`: the core path as a person drives it, plus the sections in its `IN_FAST`
  (`web/tests/usereye/common.mjs`; among them "the warnings and errors bar").

Rules:

- It stays under 10 minutes. A new feature's check goes in the full suite unless its failure means
  the app is broken.
- Read the result, not a wrapper's exit code. The log must end with `FAST CHECKS PASSED in N s`. In
  the background, record the code: `sh scripts/check.sh --fast > fast.log 2>&1; echo "check exit $?"`.
- Don't edit or update a checkout while a suite runs in it: the browser tests serve it live.
- Stopping a background run can leave its children building. End the whole process tree (on
  Linux `kill -- -<pgid>` of the run's process group, on Windows `taskkill /T` on its PID) before starting another.

## The full suite (behind the work)

```bash
sh scripts/check.sh
```

It adds to the fast suite's ground: every Rust test (with seeded fuzzing of planning and
simulation), the GPU crate, the SolidCraft plugin, the C ABI, the embedding examples, the FreeCAD
adapter, the Python wheel, the whole `e2e` and `usereye`, `same_plan`, `exact_same`, `scad_eye`,
`stress`, `viewmonkey`, `simfuzz`, `perf --gate`, and STEP import and SolidCraft designs
(`scripts/check-step.sh`, with `crates/marcam-step/tests/solidcraft.rs` on the designs in
`tests/fixtures/solidcraft/`, made with `solidcraft-cli run <name>.json --save <name>.sc` from the
scripts beside them: parameters, values, configuration rows, and picks found again by their faces'
names (a pocket made deeper stays picked, a suppressed one falls back to its shape and is reported,
inferred names must agree with the shape), and `crates/marcam-step/tests/cli.rs`: `--param`,
`--configuration`, `replace-model` and MCP `replace_model` with a design; `MARCAM_SKIP_STEP=1`
leaves it out). In the page: usereye's "a SolidCraft part and its parameters" opens
`tests/fixtures/solidcraft/bracket.marcam.toml` (with the design, as `marcam-step` writes it), types a
value and scrubs one (built once let go), the pocket still picked and planned deeper, a bad value in red
with the part as it was, saved and reopened. The Python wheel's SolidCraft functions are tested when it is built with
`MARCAM_PY_FEATURES=step`. It runs every check whatever fails; `--stop` ends at the
first failure.

V-carve upgrades (survey item 32): `crates/marcam-core/tests/vise/vcarve_inlay.rs` (not in
`--fast`): an arrow V-carved in rows and in offset loops, simulated at 0.05 mm (the walls off the
V by the rows' ridges, true with loops); its male plug turned over in the pocket (no cell lower
than the floor, the glue gap on the walls); `raster_and_none_are_as_they_were`. The usereye
section "v-carve inlays" opens `tests/fixtures/vcarve_inlay/vcarve_inlay_before_after.marcam`. `a_plug_deeper_than_the_v_is_warned_of`: a plug 2.2 mm deep with the 1.59 mm V is
warned of, 1.5 mm not. On the op test part (`tests/survey/op_parts_survey32.rs`, the shared helper `tests/op_parts/mod.rs`): op_block's V-carve of the letters "OK" as rows and as offset loops, simulated on 0.02 mm cells against the V's depth: both clean, neither leaves a cell uncut (the loops had left the neck between the O and the K), nothing cut outside the letters, each within a fifth of its time (rows 391 s, loops 434 s). Its reference is the letters alone since op_block's op16 lost its paths (e1fb4f8f, 12-13: it carved the 20 x 8 mm rectangle round them before, rows 892 s, loops 934 s); with the rectangle still in the reference it counted 369,438 cells uncut and 0.97 mm cut outside.

Bull nose (survey item 41): `crates/marcam-core/tests/vise/bullnose.rs` on
`tests/fixtures/bullnose/bullnose_before_after.marcam` (a plate with a shallow dish): cut with
the real bull nose in the simulation, the bull-nose plan gouges nothing, leaves less than the
flat-model plan, and no more than 0.02 over passes 0.1 apart (the dish's hollow, 0.05 deep under
the 4 mm flat, no stepover reaches); the profile and floor scallop formula. The usereye section
"bull nose" opens the same project. On the op test part: `op_parts_survey41.rs` runs `op_block`'s op10 (the dome's raster3d finish, its faces picked, over its own range, after the rough3d) with a 3.175 mm cutter with 0.5 mm corners, 0.02 scallop, as a square flat and with `corner_radius = 0.5`: both clean; cut by the real bull nose, most left on the dome 0.301 to 0.0164 mm, 589 to 927 s, and the bull nose never over twice the flat's time (the stepover search once counted the pocket's walls and the part's sides and fell to about 0.02 mm: 13,464 s).

Round finishing (survey item 37): `crates/marcam-core/tests/vise/round_finish.rs` on
`tests/fixtures/round_finish` (a dome on a plate): rows against spiral, radial and morph, a 3.175
ball 0.3 apart; none gouges or leaves more than the rows, radial leaves less on average. `rows_as_fine_as_radial` (ignored; run with
`--ignored`) prints rows 0.2 to 0.1 apart, for the equal-quality comparison. The
usereye section "round finishing" opens `tests/fixtures/round_finish/round_finish_before_after.marcam`. On the op test part: `op_parts_survey37.rs` finishes `op_block`'s dome (after its rough3d) over a 16 x 16 range in rows and with `pattern = "spiral"`: both clean, the spiral 447 to 171 s; on this steep-footed dome it leaves more than the rows (mean 0.0085 to 0.0130, most 0.067 to 0.101 mm), banded.

Hole order and chip breaking (survey item 34): `crates/marcam-core/tests/vise/hole_order.rs`: 30
scattered holes drilled as given and in the shortest order (every hole once, under 60% of the
travel, less time); chip breaking (less time, out of each hole once); `as_given_is_as_it_was`.
The usereye section "setup order: drag a setup's line" (and an e2e block after the deleted-setup one) drags setup lines with the real mouse (the test browser intercepts the drag, `Input.setInterceptDrags`, and the drop is dispatched at the screen coordinates): the order in the tree and the project, "the one before" kept as the carry source, Undo, and a refused move.

The usereye section "probe features" also drags the feature's X, Y and Z arms with the real mouse (one axis
each, 0.1 mm steps, Shift 0.01, one edit on release, one undo, double-click) and scrubs its fields (the outline moved before the release, then
one edit and one plan), and "probe features on the bar" its X
and Z arms. `crates/marcam-core/tests/fast/probe_feature.rs` replays a feature set below the stock's top on a
0.5 mm grid: no rapid into the stock, no more than a step taken at once, on a vise and a bar.
`crates/marcam-core/tests/fast/lowered_top.rs` (about 1 s) holds ordinary bores and pockets on a vise to the same, set
4 mm into an uncut block and under 8 mm of tall stock (an island, adaptive, a ramp, picked, a rest pocket, `in_process`
off), and that they start at their top where the stock was faced or cleared, at what is left where it was faced part way.
Contours too (inside, outside, on the line, led in, spiral, ramped, several passes, tabs, clearing the rest, picked, by
level), and outlines round a stepped block from below its step (wide, ramped, with tabs): the stock over the step is left;
and round a part lower than the outline's top and a boss on a wide flange.
On the probe fixture's bar at A 60 it does the same with a bore, a drilling and contours (led in, spiral, ramped, picked,
by level): no rapid into the bar and no more than a step at once, and from their top where a pocket cleared down to it.
An NC export of one of them without the operation that cleared above it is refused, on the block and the bar, in the same
output and in one after it.
The usereye section "probe features on the bar" opens `tests/fixtures/probe_feature/probe_bar.marcam.toml` (a hole indexed to A 60 on a bar, the bar turned end for end in setup 2), drags the hole's handle along and round the bar and checks the Work zero list names the hole with its angle; the engine's checks are in `crates/marcam-core/tests/fast/probe_feature.rs`. The usereye section "probe features" opens `tests/fixtures/probe_feature/probe_feature.marcam.toml` (a probe hole in setup 1, the block turned over in setup 2 with its zero on it): the feature's handle dragged with the mouse (0.1 mm steps, one edit on release), the G-code with no probing code, the second setup's Work zero listing it. The engine's `probe_feature.rs` follows the zero through the turn for a bore, a pocket and a boss. `a_zero_pose.rs` checks the probe zero's A origin is applied to pose moves (the rotary wall, flowline and adaptive finish) as to cuts, and to a program's start (a first rapid that names no A): no turn of the whole origin at feed; it plans rotary roughing and then each pose-writing operation (and a rotary parallel with a Y offset) on a bar zeroed on a probe feature at A 120 and compares every line with the same program without the zero. Both it and `probe_feature.rs` run in the fast suite (about 2 s).

The usereye section "hole order" opens `tests/fixtures/holes/holes_before_after.marcam`. On the op test part: `op_parts_survey34.rs` drills four of `op_block`'s hole centres (drill-3, 3 mm pecks) as given against `order = "shortest"` with `chip_break = 0.3`: both clean, the travel between holes 47.4 to 29.3 mm, out of each hole once, the drilling 107.2 to 104.8 s.

2D rest machining (survey item 43): `crates/marcam-core/tests/vise/rest_pocket.rs` on
`tests/fixtures/rest2d/rest2d_before_after.marcam` (a pocket with sharp corners and a 4 mm slot,
6 mm then 2 mm): the rest pocket leaves no more than the whole one, in no more time (137 to 129 s: main's pocket already skips the stock the 6 mm cleared, v7.14.2). The
usereye section "rest pocket" opens the same project. On the op test part: `op_parts_survey43.rs` clears `op_block`'s flat-floor pocket (12 x 10, corners r 2) with a 6 mm flat added to the project, then the part's 3.175 mm all over again or with `rest_tool` = the 6 mm: both clean, nothing left in the pocket either way (the 6 mm alone leaves its corners), the 3.175 pass 234 to 114 s.

Picked faces (2026-12-18): `crates/marcam-core/tests/vise/pick_check_rough3d.rs` (not in `--fast`, 1-3 min)
runs the pick checker (`marcam check-picks`, `pick_check.rs`) on `op_block`'s 3D roughing (op 4) resting on a picked face:
no pose touching an unpicked face, no gouge past its leave (until 2026-12-18 the check read
0.198 mm there, from unpicked samples just past the tool's rim).

A contour that clears the stock beside it (`clear_width`, `clear_rest`):
`crates/marcam-core/tests/vise/contour_clear.rs` (not in `--fast`; about 15 s) simulates each cut
and looks at every cell: the area asked for is gone and nothing else, for boxes, round, L-shaped,
notched and overhanging outlines, inside and outside, with leads, ramps, spiral, tabs, stock to
leave, several outlines, a boss, a rib and a pad beside it, the jaws, and 40 seeded parts with
features anywhere. The usereye section "a contour that clears the rest" opens
`tests/fixtures/contour_clear/contour_clear.marcam` (a box in a larger block, made by
`tests/fixtures/contour_clear/box.py`)
and uses the two controls as a person does.

Contour walls (survey item 28): `crates/marcam-core/tests/vise/contour_passes.rs` (not in `--fast`;
`contour_walls.rs` is the picked walls') cuts a 40 x 20 outline on a vise as the contour was and
with each new setting (ramp, Spiral with them, the ramp winning over Spiral, Round corners and Slot feed with them, passes side by side, finishing and spring pass, overlap with leads, ramped tabs, an open path): the part inside
the outline the same, the wall reached, the NC clean, no rapid through the stock; ramped or with Spiral, no
plunge; ramped tabs as high and with more at the foot; `none_set_is_as_it_was` checks the default
plans the same moves. The usereye section "contour walls" opens
`tests/fixtures/contour_walls/contour_walls_before_after.marcam` (the part's `.scad` beside it):
the fields as set, clean, no plunge into the stock. On the op test part (`tests/survey/op_parts_survey28.rs`, through the shared helper `tests/op_parts/mod.rs`): `op_block`'s cut-out with tabs as it was and with the wall settings (3 degree ramp, two passes, finishing and spring pass, overlap, 30 degree tab ramps): both clean, straight-down feeds into the stock 40 to 2 (in the slot), the tabs 41.6 to 50.0 mm3, 1144 to 2393 s.

Corner rest finishing (survey item 33): `crates/marcam-core/tests/vise/corner_rest.rs` (not in
`--fast`): a pocket filleted 0.6 mm finished by a 3.175 ball and rest-finished by a 1 mm ball in
rows and along the corners, simulated at 0.05 mm against the part (0.3 mm in from the walls: a
cell straddling a vertical wall reads its full height): no more left, less time;
`parallel_is_as_it_was`. The usereye section "corner rest" opens
`tests/fixtures/corner_rest/corner_rest_before_after.marcam`. On the op test part (`tests/survey/op_parts_survey33.rs`, through the shared helper `tests/op_parts/mod.rs`): `op_block`'s round pocket and dome, a 3.175 ball's parallel finish, then the 2 mm ball's rest finish in rows and along the corners: both clean, the most left in the pocket 1.181 to 0.464 mm, the mean 0.038 to 0.037, 945 to 3030 s.

Workholding check and automatic tabs (survey item 31): `crates/marcam-core/tests/vise/holding.rs`
(not in `--fast`): an L-shaped plate cut out right through, with no tabs said to be loose, with
tabs not; even tabs at its corners, `tab_place = "auto"` clear of them (the tabs found in the
simulated block); `even_is_as_it_was`; a thin grip, and a block turned over with a step along a
Y face gripped where it was cut away. The usereye section "workholding" opens
`tests/fixtures/holding/holding_before_after.marcam`. On the op test part (`tests/survey/op_parts_survey31.rs`, through the shared helper `tests/op_parts/mod.rs`): `op_block`'s cut-out, its 4 tabs evenly (each on a corner's round, 2.8 mm from the corner) and `tab_place = "auto"` (8.1 mm): both clean and held; the cut stops short of the bottom, so with no tabs it is held too; cut right through with no tabs the jaw check says 1892 mm2 is loose, with tabs it does not.

Links between cuts (survey item 27): `crates/marcam-core/tests/vise/linking.rs` (not in `--fast`) plans
a shaped pocket round two islands, a rectangle, facing, facing to the stock's edges round a boss
(`tests/fixtures/link_plate`, its `.scad` beside it), contours with tabs and with leads, engraved and
V-carved text, each with `link` retract and stay_down, and checks the NC is clean, no rapid goes
through the stock, the simulated block is the same (the volume cut within 0.1%) and staying down is
never slower. The usereye section "facing to the stock's edge" sets Links to stay_down: fewer lifts,
no gouge, the NC clean. On the op test part (`tests/survey/op_parts_survey27.rs`, through the shared helper `tests/op_parts/mod.rs`): `op_block`'s facing, flat-floor pocket, engraving, V-carve and cut-out, each with `link = "stay_down"` and `retract`: all clean, none slower, rapids up 972 to 521 mm, 2428 to 2386 s (1313 to 719 mm before main's rest-aware facing and V-carve changes), the same block left (all five together, simulated).

Flat areas (survey item 29): `crates/marcam-core/tests/vise/flats.rs` (not in `--fast`) roughs and
waterlines `tests/fixtures/flats` (`flats.scad`: flats at -0.7, -3.4, -2.3 and -5.6 under 1 mm
levels) as before and with `flat_levels` / `flat_finish`: the adaptive roughing leaves only its stock on
every flat (0.20; main's level at each flat), the flat finish leaves none, the NC clean,
no new rapid through the stock; `off_is_as_it_was` checks the default plans the same moves. The
usereye section "flat areas" opens `tests/fixtures/flats/flats_before_after.marcam`. On the op test part (`tests/survey/op_parts_survey29.rs`, through the shared helper `tests/op_parts/mod.rs`): `op_block`'s round pocket round the dome, its flat floor between the levels: the adaptive 3D roughing leaves its 0.25 mm on it (a level at each flat); the waterline after it with Flat levels and Flat finish 0.023 instead of 0.20; the parallel finish with `skip_flats` 915 to 838 s, the floor the same; all clean.

Waterline levels from a scallop (survey item 30): `crates/marcam-core/tests/vise/cusp_levels.rs`
(not in `--fast`) cuts `tests/fixtures/cusp_dome` (a dome of radius 12 and a round boss) with
a 3.175 ball as before (levels 0.1 apart) and with `scallop` 0.004: the worst scallop on the
dome (two balls on the sphere, worked out exactly) and on the boss's wall within the target,
fewer levels, less time; `levels_as_fine_as_the_scallop_take_longer` runs the equal-quality
before (levels 0.12 apart, about the same worst scallop): more levels, longer;
`off_is_as_it_was` checks a 0 scallop keeps the step-down's levels.
The usereye section "waterline scallop" opens `tests/fixtures/cusp_dome/cusp_levels_before_after.marcam`. On the op test part (`tests/survey/op_parts_survey30.rs`, through the shared helper `tests/op_parts/mod.rs`): `op_block`'s waterline round the dome and down the round pocket's wall, levels 0.1 mm apart against a 0.005 mm scallop: worst scallop (worked out exactly) 0.0038 and 0.0040 mm, 40 to 35 levels, 951 to 685 s, both clean.

Steep/shallow split (survey item 21): `crates/marcam-core/tests/vise/steep_shallow.rs` on
`tests/fixtures/steep/steep_before_after.marcam` (a dome to 53 degrees, roughed the same in
both): the parallel finish to 33 degrees with a waterline from 27 leaves under 0.6 of what the
parallel finish everywhere leaves on the steep sides, and gouges nothing (under 0.01 mm, read in
3D against the mesh, `sim3::deviation3_mesh`); its setup "tight" (the parallel finish everywhere at a 0.0045 mm scallop)
reaches the same finish on the steep sides. `on_near_vertical_walls` runs the same three on
`steep_core_before_after.marcam` (a mould core, walls drafted to 82 degrees, a shallow top),
measured across the surface: the split leaves under 0.6 of the parallel finish's, and tight
(a 0.0015 scallop) as much as the split only in longer. Each cuts under 0.01 mm into the core
(0.0049 since main's fix to a straight move down a wall under the top's rounded corners), the split
no deeper than tight. The usereye section "steep shallow split" opens it.

Short links (survey item 16): `crates/marcam-core/tests/vise/short_links.rs` on
`tests/fixtures/links/links_before_after.marcam` (a plate with 12 pins, zigzag roughing): fewer
rapids up to the safe height, quicker, no rapid cuts, the same stock left. The usereye section
"short links" opens the project. On the op test part (`tests/survey/op_parts_survey16.rs`, through the shared helper `tests/op_parts/mod.rs`): `op_block`'s 3D roughing round the dome, after the facing, with `short_links` and without: both clean, rapids up to the safe height 152 to 58 (184 to 90 before main's roughing levels at each flat: the same 94 links kept low), a little quicker, the same block left.

Feed from engagement (survey item 15): `crates/marcam-core/tests/vise/feed_schedule.rs` on
`tests/fixtures/feedsched/feedsched_before_after.marcam` (a dome roughed out of a block): as
given its heaviest cuts remove over 180 mm3/s; with `mrr_cap` 120 no sideways cut much over 120,
and the same stock left. Its setup "slow" (the feed as given lowered to F850, the same peak
load) is the equal-load before. The usereye section "feed from engagement" opens the project. On the op test part (`tests/survey/op_parts_survey15.rs`, the shared helper `tests/op_parts/mod.rs`): op_block's 3D roughing after the facing, with `mrr_cap` 12 and without: both clean, the peak removal 23.7 down to 12.0 mm3/s, no sideways cut under 100 mm/min (it found moves under 0.01 mm scheduled at 2 mm/min dragging their neighbours down: they now keep their feed), the block the same, the time within 3% (672 s as given, 671 s capped: the slotting cuts slowed, the light passes at each flat and the air sped up).

3D chamfer (survey item 42): `crates/marcam-core/tests/vise/deburr3d.rs` on
`tests/fixtures/deburr3d/deburr3d_before_after.marcam` (a block with a sloped top): the tip 0.5
under the sloped edge all along in 3D (each chamfer line sampled every 0.25 mm); at one height
from 0.5 deep at the high end to 5 mm in the air at the low end. The usereye section
"3D chamfer" opens the same project. On the op test part: `op_parts_survey42.rs` chamfers `op_block` after its facing and corner shoulder, as set (the top face's outline at one height) and with `edges = "part"` over the shoulder's corner: both clean; the shoulder's outer edges 6 mm down are not chamfered as set, and with the part's edges the tip runs 0.5 mm below them all along (124 points), the top's and the boss's edges 0.5 below too.

The flip wizard (survey item 36): `crates/marcam-core/tests/project/flip_wizard.rs` on
`tests/fixtures/flip` (a pocketed plate in a block, cut out through with 4 tabs): after the wizard
the cut-out is 8 deep without tabs, the flipped setup faces 4 mm, both setups plan; a second run
or an unknown setup is refused and changes nothing. The usereye section "flip wizard" opens
`tests/fixtures/flip/flip_before_after.marcam` (the before and the wizard's after side by side). Register: `register_dowels_go_on_the_flip_axis_beside_the_part`
on `flip_register_before_after.marcam` (before: the vise stop alone; after: dowels), every
program verified clean; the usereye section "flip register" opens it, and "the tree steady as times come in" opens it to check that no setup's name moves (0 px) as the first plan's times come in. On the op test part `op_block`: `tests/survey/op_parts_survey36.rs` runs it on the vise setup: its cut-out as made (under the part, not through the block) left alone and the turned-over setup facing 5 mm; with the cut-out right through the block, stopped at the part's bottom with no tabs; every program clean, the facing's time in a band.

Stock and setup suggestions (survey item 35): `crates/marcam-core/tests/project/suggest.rs` on
`tests/fixtures/suggest` (a block with a top pocket, a bottom recess and a hole along X, drawn on
its side and turned 30 degrees): the stock laid flat, 55 x 35 x 15, under half the drawn box;
setups from the top and the bottom first and one along X, nothing unreached; a 4 mm reach leaves
some. The before/after project `tests/fixtures/suggest/suggest_before_after.marcam` (the part as
drawn in its box, and laid flat in the suggested block) is opened by the usereye section "stock
suggestion". On the op test part `op_block`: `tests/survey/op_parts_survey35.rs` asks for its stock as drawn and stood on its side turned 30 degrees (the part laid flat both times, a 55 x 45 x 12 block) and its setups (+Z then -Z, all of it reached; +Z's share in a band).

The micro-tool feed guard (survey item 39): `crates/marcam-core/tests/vise/feed_guard.rs` on
`tests/fixtures/microfeed/microfeed_before_after.marcam`: no edge radius, the feeds as set; edge
radius 0.004, the cuts at 43.2 mm/min (F30 set, 12000 rpm), plunges as set, one comment; with runout, one flute and
nothing raised. The usereye section "feed guard" opens the same project. On the op test part: `op_parts_survey39.rs` runs `op_block`'s engraving (the 0.2 mm single-flute bit, 12000 rpm) at F15 without and with `edge_radius = 0.004` on its tool: both clean, the same moves, the sideways cuts raised to F21.6 with the program's note, plunges as set, the engraving 501 to 371 s.

Circular ring spacing: `crates/marcam-core/tests/fast/circular_stepover.rs` (under 1 s, in `--fast`): the op's `ring_spacing` (`constant`, the default, `mean`, `steepest`). On an oval cone (the slope differs round the turn) the three plan, with more rings each (33, then more) and the surface between two rings closer to the stepover each, the steepest within 10% of it; with the field left out, the rings are the plain X steps; a cylinder keeps its 33 rings in every spacing; on a 45-degree cone `mean` rings are a stepover apart in surface distance (0.71 mm before for 0.5); an op loaded without the field is `constant`, and saved again leaves it out. The usereye section "rotary parallel (4-axis simultaneous)" drives the Ring spacing select in the form (Even (plan view) / Mean slope / Steepest slope; only with the Circular style): the cuts grow with each, and Steepest slope is kept in a saved .marcam file opened again.
Feed cap: `crates/marcam-core/tests/rotary/feed_cap.rs`: a circular rotary parallel finish on a round bar (72
flats, rings every 5 degrees, so each turn is a turn alone) at 600 mm/min on the Z1 would write F5730
(deg/min); no F passes the profile's 4000, the moves past it are written at 4000, and the estimate is the
moves' length over the capped F (the Z1's clock, as in `controller_time.rs`); at 250 mm/min the G-code is
the same with and without the cap.

Roughness (survey item 40): `crates/marcam-core/tests/vise/roughness.rs`: the estimate against the
exact ball scallop and its inverse; on `tests/fixtures/roughness` the simulated scallop (0.01 mm
cells, in a corner of the plate clear of the dome) within 3 um of the estimate for stepover 0.3 and for Ra 0.5 um; no target, as it was. The
usereye section "roughness target" opens `tests/fixtures/roughness/roughness_before_after.marcam`. On the op test part: `op_parts_survey40.rs` runs `op_block`'s dome finish (after its rough3d) as set and with `ra = 2`: both clean; with the target the program says its estimate (Ra 2.00 um), the passes closer, the mean left on the dome 0.0086 to 0.0030 mm, 505 to 763 s.

Planner queue (survey item 13): `crates/marcam-core/tests/project/lookahead.rs`: a circle of 2500
short moves is slower with a 32-block queue, at about sqrt(2 a L) over the queue's length; long
moves are the same. On the op test part `op_block`: `tests/survey/op_parts_survey13.rs` estimates its waterline finish (op11) with the whole program seen and a 32-block queue, as made (the same) and at 4,000 mm/min with 0.05 mm samples (the queue's time in a band over the whole program's).

Adaptive clearing's own consistency checks (`clear_level`'s `debug_assert!`s: the free cells, the
frontier and what is left, kept up to date, against them worked out afresh) are each a pass over the
whole grid, run in debug builds only, such as the full suite's fuzzing. On a grid of more than
50,000 cells they run every 64th run: full-27's fuzz seed 19, a rotary pocket of 546,000 cells a
level, took 632 s in a debug build checking every run and passed the 240 s limit; 57 s so. A
frontier kept up to date wrongly (its window cut to one cell) still fails three of
`tests/rotary/rotary_pocket.rs`'s tests. `tests/rotary/adaptive_pins.rs` checks that adaptive clearing leaves no
pin between its passes: a flat panel's top faced on the 4th axis, every point of it on a 0.01 mm grid
within the tool's radius of a cut at that level (before 2026-12-12, a pin 0.02 mm past the tool, 2.9 mm
tall, where three passes only just met).

[ci.yml](../.github/workflows/ci.yml) runs it on Ubuntu and Windows, in parts side by side
(`MARCAM_PART=engine|e2e|usereye|stress sh scripts/check.sh`: together every check; usereye and stress in 4
jobs a side each, `usereye-1`..`usereye-4` and `stress-1`..`stress-4`, with `MARCAM_USEREYE_SHARD` or
`MARCAM_STRESS_SHARD=k/4`; the engine in 3, `engine-1`..`engine-3` with `MARCAM_RUST_SHARD=k/3`), with STEP as its
own Ubuntu job: on a tag `full-*` and on demand (Mar, 2026-12-04; `fast.yml` covers each push and PR). The
nightly is such a tag (Mar, 2026-12-07): GitHub's scheduled runs came 8 to 9 hours late or not at all (12-06's
09:17 UTC slot ran at 17:52, 12-07's not by 09:32), so `ci.yml` has no schedule, and at 2:17 AM Denver (09:17 UTC)
chug runs `sh scripts/nightly-tag.sh` inside a hold of its test lock, started by chug itself (since 2026-12-21;
before, Mar's PC): the systemd user timer `marcam-nightly.timer` runs `scripts/nightly-pc.sh`
([release.md](release.md#the-nightly-starts-on-chug);
scheduled tasks in the cloud fire hours late too, 12-08's 2:17 AM wake came at 6:48). It pushes the next `full-<n>` on `main`'s
head, unless that head already has a `full-*` tag whose run is green or under way (main unchanged: nothing new to
run; a red one is run again), and waits up to 15 minutes for the run to start. If none has started by 2:32 AM
(exit 3), chug runs its own full suite on that commit instead (`scripts/pc-full.mjs`, below). The first job,
`nightly` ("once a night"), only ever cancelled a second scheduled run of a night; a tag or on-demand run always
runs, and `scripts/full-suite.mjs` passes over cancelled runs. A run in progress is not cancelled; of those waiting, GitHub keeps the newest. (There is no macOS runner.) It never gates a
merge. A `build` job per OS makes the engine once a run (`web/pkg/marcam.wasm`, `marcam.js` and the release
command line) and hands it to the part jobs as an artifact (`engine-<os>`); they run with `MARCAM_PREBUILT=1`,
where `check.sh` checks the downloaded engine is the checkout's (`scripts/pkg-check.mjs`) and that the command
line is there, and builds neither. Only the engine part installs the Rust toolchain. To run it on one commit whatever is pushed after it, push a tag `full-<anything>` on that
commit (`git tag full-1 <commit> && git push origin full-1`), and read it with `--run <id>`.

**Gating and monitor jobs (Mar, 2026-12-04).** What gates a stable (`:8001`): every Ubuntu job (engine,
e2e, usereye, stress), STEP import, the Windows engine, and the GPU part on the PC (below). Windows' e2e,
usereye and stress run on as **monitors**: their reds go to the fix queue like any other, but they do not
block a promotion. `scripts/full-suite.mjs` marks each job `[gating]` or `[monitor]`, lists the gating reds
and the monitor reds apart, and exits 1 only on a gating red. A job is red by its checks' own steps (`scripts/check.sh`,
the build, STEP), or cancelled or timed out; a step that only reports (`report ...`, `keep ...`, the knob timing)
does not make it red.

**Pre-existing reds (Mar, 2026-12-04).** A red that is also red on the current stable does not block the next
one. `scripts/full-suite.mjs` reads the latest `stable-v*` tag's commit and its last finished full run; a
gating job whose failures (each check's name, without its details and numbers; a panic's place) were all
red there too, on the same OS, is listed as **pre-existing**: still for the fix queue, and not making it exit
1. A red job that names no failure (a timeout) is never pre-existing.

**A FAIL fails its step.** A step of `scripts/check.sh` fails when its process exits non-zero or when
any line of its output starts with `FAIL ` (a harness's failed check), whatever its exit code (a guard;
the harnesses exit 1 on a failure, 2026-12-03).

**One automatic retry (Mar, 2026-12-04).** In the full suite a check that fails is run again once, by
itself, in a fresh process: a user-eye section (`MARCAM_USEREYE_SECTIONS`, a JSON list of headings: the core
path and those sections), a stress scenario (`--only scenarios --match`) or monkey seed, a viewer-monkey or
simulation-fuzz seed, a Rust test by name (its test target alone, `--exact`); a harness with no smaller
part (e2e, same_plan, perf, the JS unit tests) whole. If it passes then, it is said as `FLAKY  <name>`, not
`FAIL`, and the step passes; if it fails again it is red as before. A user-eye run that stopped in a
section (an exception) also runs the sections after it (`MARCAM_USEREYE_AFTER`), as a first run with its
own retry. A crash with no FAIL line runs the harness again whole; a build error, a test binary that ended
without its results and exit 86 are never retried. The node harnesses go through `scripts/retry.mjs`, the
Rust tests through `scripts/cargo-test-timed.mjs`; the first run's FAIL lines are said as `failed once`.
Nothing is skipped or switched off. CI writes the FLAKY lines as a warning annotation ("flaky checks"), and
`scripts/full-suite.mjs` lists them so that a fix gets queued. The fast suite never retries
(`MARCAM_NO_RETRY=1`). A retry's times are kept in a timings file of its own (`-retry<pid>`).
Fixed rather than left flaky (2026-12-13): usereye's "playback: one clock" speed check (full-29,
Ubuntu) times the playback's machine clock against the playback's own frames (`m.last`, each counted
to 0.1 s as it counts it), a still move it passes by design counted apart; it read the clock against
frames of its own, a frame off at each end (with software GL's 100 ms frames, up to 8% of its 2.5 s).

**Waits capped at 5 minutes (2026-12-04).** No wait of a browser test goes on past 5 minutes, however it is
scaled (`MARCAM_PERF_SLACK` on CI): `waitFor` (`web/tests/harness.mjs`, and its copies in `e2e.mjs` and
`stress.mjs`) and user-eye's own polling loops (`capWait`) give up there; the error says what it waited on and
after how long, and a wait asked for longer says that it gave up at the cap. A check whose result needs longer
than that on a runner is a check to make faster, not a wait to raise.

**Stress: page calls and scenarios have a limit (2026-12-29).** `waitFor` looks at its cap between calls into the
page only, so one call never answered was waited for without end (full-54, Windows, stress 4/4: two hours).
`stress.mjs` now makes its calls through `web/tests/pagecalls.mjs`: 5 minutes for a call (`MARCAM_STRESS_CALL_CAP_MS`),
45 for a scenario or seed (`MARCAM_STRESS_SCENARIO_CAP_MS`). The FAIL line names the scenario, the action and why: "the
page was busy" (a script ran on and on: look for a loop on the page's own thread), "the page answers, so what was
asked of it waits" (with the engine calls waiting: look at that worker), "the page is dead" or "crashed", "the browser
is gone". The next scenario gets a fresh page, and `scripts/retry.mjs` runs the failed one again as any other; with the
browser gone the run ends there, and the retry runs the whole shard again, the rest not having run. To see
each caught in a real browser: `MARCAM_STRESS_HANG=busy|engine|crash|gone MARCAM_STRESS_CALL_CAP_MS=20000 node
web/tests/stress.mjs --only scenarios --match "then undone"`. The rules by themselves: `node web/tests/pagecalls.test.mjs`.

**Sections share one browser (2026-12-18).** The sections of one user-eye run share a browser profile, so
what the app remembers in it (`marcam.view.plan` and `marcam.view.sim`, the playback's own toggles, and
`marcam.playSpeed`) carries from one section to the next. A check that needs one of them reads or sets it
in the view it is about (`stockToggleOn` turns the Simulated stock toggle on in the view as it is, the
playback's once it is open), never in the planning view for the playback's sake. The stock simulation's
numbers come after the plan, in the background, so a check of its summary waits for the line to have
them (`Simulated stock: material left max <number>`), not for the playback's end. (The "tapered ball in
narrow channels" check read it still saying "not simulated yet": reproduced with four sections and
twenty busy loops at once. The section now leaves the playback's stock toggle on, the playback's default,
for the sections after it.)
The "a tapered ball on the 4th axis" section turns the stock on in the playback by the same helper (the
section before it in the shard, "the cut piece carried on", ends with it off, so the playback opened
with no stock and the check's wait for it ran to the 5-minute cap).
The "playback operation marks" Space check sets the playback's speed to its default (x10) first: the speed slider
keeps what the sections before it left, and at x1000 the plate plays through in well under a second and stops at
its end, so the first Space's play was over before it was read (reproduced alone with the slider at x1000).

**Timings.** Every run of `scripts/check.sh` keeps each check's and each test's time under
`timings/` (`MARCAM_TIMINGS_DIR`): the node harnesses' PASS/FAIL lines through
`web/tests/timings.mjs` (loaded into every node run by `NODE_OPTIONS`; user-eye's sections by their
headings), the Rust tests through `scripts/cargo-test-timed.mjs` (libtest's JSON report with
`--report-time`), each step's total in `sections.jsonl`. CI keeps them in each job's `check-*`
artifact; `scripts/pc-full.mjs` under `pc-full-logs/<commit>/timings/<part>`.
`node scripts/timing-report.mjs --pc <folder> --gh <folder>` (GitHub's artifacts downloaded and
unpacked into one folder) prints the slowest checks with the PC's and GitHub's times and their ratio,
then the steps' totals. Found in full-14 (2026-12-02), for the suite's speed-up: GitHub's Windows
runner built the knob's playback snapshots in 385.6 s against Ubuntu's 56.7 s (7x), and its background
simulation outlasted the frame-budget test's old 10-minute hang guard. A harness run by hand is timed the same way with
`node --import ./web/tests/timings.mjs web/tests/<harness>.mjs`; user-eye's core path has no section
(its checks' section is empty).

**On the PC.** Mar, 2026-12-06: "start the full run on my PC now. if good, push as stable": a PC full run
all green (its GPU part with it) promotes a commit, as GitHub's does (v2.0.0, e394c83). `scripts/pc-full.mjs`
runs CI's parts and the GPU part on one commit, in a worktree of its own (`marcam-full`):

```bash
node scripts/pc-full.mjs <commit>            # every part (--parts e2e,gpu: some); exit 0 passed
node scripts/pc-full.mjs --status <commit>   # what was recorded: each part, and whether all passed
```

**The whole run at once** (Mar, 2026-12-07: "you should be running shards on the PC and trying to fully utilize
it"). The run is one hold of the PC's test lock: `pc-full.mjs` takes it and runs inside it, so no other thread's
test lands in the middle of it, and its own steps take no turns of their own. In it:

- the engine part beside everything else, in a tree of its own (`marcam-full-engine`, or
  `MARCAM_FULL_ENGINE_TREE`), at normal priority on every core (Mar, 2026-12-03; held to the E-cores at below
  normal, full-14's build of the GPU tests took 19 minutes instead of 1.5);
- STEP, then e2e beside user-eye, then stress: user-eye's 5 shards and stress's 6 run several at once
  (`MARCAM_PARALLEL` browsers; not set, one a 5 threads and 8 GB: 6 on the i9-13900K's 32 threads and 64 GB),
  each its own browser, port and profile (`scripts/check.sh`'s `shards`);
- the GPU part last, alone: no browser beside it (the 0x119 bluescreens, [gpu.md](gpu.md)).
- on Windows, every test process at full speed (`scripts/win-full-speed.ps1`, started by `pc-full.mjs` for as
  long as the run lives): with nobody at the PC Windows gives background processes EcoQoS, parks them on the
  E-cores and clocks them down. On 12-07 at 2:30 AM a run went at a third of its speed with the CPU half idle
  (the impeller planned in 484 s). The watcher takes node, headless Chrome, the engine's tests and servers out
  of power throttling and raises them to above normal every 3 s; the power plan is left as it is.
  `MARCAM_FULL_THROTTLED=1` leaves them as Windows has them. A headless Chrome's renderer, GPU and utility
  processes do not say `--headless` (Chrome drops its renderers to idle priority itself): they are found as its
  children, and the priority is set again every pass. `scripts/check.sh` starts the same watcher for itself on
  Windows (the fast gate took 764 s at night against 398 in the evening), unless one is already on
  (`MARCAM_FULL_SPEED`, set by `pc-full.mjs` and by `check.sh` for what it starts).
- a stalled part stopped and run again once. A part is alive while it prints, while one of its shards' logs
  grows (`check.sh` writes each shard's output as it goes to `pc-full-logs/<commit>/shards/<part>/<k>.out`,
  `MARCAM_SHARD_LOGS`, kept to be read live), or while its process tree uses CPU. One that has done none of
  these for `MARCAM_FULL_STALL_MIN` minutes (default 20: then its tree's CPU is read twice, 2 minutes apart,
  and under 2 s used is a stall), or that was running when the PC slept (the run's clock jumped more than 2
  minutes between two 30 s ticks), is stopped. On 12-07 the PC slept six minutes into stress (the UPS's
  critical battery signal) and on waking its six shards sat idle for two hours, their browsers' connections
  gone, 1 s of CPU between them; v2.0.12 judged by output alone and stopped user-eye, whose shards print only
  as each ends, after 45 silent minutes of work. Its whole tree is stopped (on Windows msys's process group
  from `/proc`, each with its native children; the tree looked at again each round by the parent links
  of all it ever held, until a fresh look finds none of it left, any left stopped again, 15 s at most:
  taskkill only starts an end, and a child still starting may start its own after the first look), the stopped run's log is kept as `<part>.stalled-1.log`, the
  part's line says `restarted`, and a second stall fails the part (`scripts/stall-watch.mjs`;
  `web/tests/stallwatch.test.mjs`, in the fast gate, checks a frozen tree stopped, a quiet one busy on the
  CPU or writing its log left alone, and the sleep). Its tree's CPU is read on Windows from the process
  list, on Linux from `/proc` in clock ticks (`ps` gives whole seconds, too coarse for the test's half-second
  window: full-25), elsewhere from `ps`.

A red seen in such a run is run again by itself once before it counts. Results are lines of
`pc-full.jsonl` beside the main clone (each part's own seconds, its wall time and how many ran at once),
the logs in `pc-full-logs`; the run says its wall time at the end. On e394c83, run part by part (each
shard taking the lock in turn), the parts took 42 (engine), 2, 19, 129 (user-eye) and 89 (stress)
minutes; stress's six at once by hand took 21.

User-eye's sections that CI skips (Mar's own parts beside the checkout, nothing in `SECTION_S`) are dealt
to the shards in turn; the impeller's adaptive finish across its slider is four sections, one a place
(the four in one took an hour, a whole shard).

**The GPU part.** What needs a hardware GPU is not on CI: the exact stock's check skips there. It runs on
the PC, on one commit, in a clean checkout; it builds the engine from it first:

```bash
node scripts/gpu-part.mjs                  # the commit checked out; exit 0 passed, 86 the GPU was reset
node scripts/gpu-part.mjs --status <ref>   # what was recorded for a commit
```

A skip is a failure there. A commit is promoted to `:8001` only with it passed
([release.md](release.md#promoting-to-port-8001)). Each result is a line of `gpu-part.jsonl` beside the main clone, with its
commit, the GPU and its driver. Run it one test at a time, as any browser test on the PC.

On Linux (chug, NVIDIA through Vulkan) Chrome blocklists the GPU and headless WebGL fails, so `glFlags()` in
`web/tests/gpu_guard.mjs` adds `--ignore-gpu-blocklist --use-angle=vulkan --enable-features=Vulkan` there: WebGL and
WebGPU both run on the GPU (`MARCAM_E2E_SOFTWARE_GL` still forces SwiftShader). The container's graphics libraries must
match the kernel driver's version, or Vulkan finds only llvmpipe.

Sweep it at every merge and every couple of hours:

```bash
node scripts/full-suite.mjs
```

It lists the last finished run's failures (the nightly's or a `full-*` tag's), gating reds and monitor reds apart, with each job's
minutes, and the flaky checks (exit 1 on a gating red, 3 while jobs still run; `--run <id>` for another
run).
They go to the fix queue and are fixed in a batch. The checks that need a hardware GPU, or the
`fixtures-local` folder, only run on the PC: run the whole suite there when it is idle.

While fixing, rerun only what failed. Each suite runs alone:

| Suite | Run it |
| --- | --- |
| one Rust test file | `cargo test -p marcam-core --test <binary> <file>::` (the binary is the file's folder: [The engine's test binaries](#the-engines-test-binaries)) |
| command line | `cargo test --release -p marcam-cli --lib --test cli` |
| engine in WebAssembly | `node crates/marcam-wasm/js/test.mjs` |
| JS unit tests | `node web/tests/meshes.test.mjs`, `shading.test.mjs` (the part's smooth shading with sharp edges; on Mar's impeller from `fixtures-local` when it is there), `solidcraft.test.mjs` (SolidCraft parts: parameters grouped, values changed, the bundle's files, face names; and the design module itself when `web/pkg/marcam_sc.wasm` is built), `project.test.mjs` (a part with a flat on one side centred on its own axis on the 4th axis; with a 33 MB ASCII STL read a piece at a time: the same triangles, its share read said, at least 15 MB a second; in the page: usereye's "a big ASCII STL", 134 MB imported and in a project, the page answering all the while, and a broken one's line said), `surfacepick.test.mjs`, `exact_fence.test.mjs` (one batch on the GPU at a time; the CPU hand-off stopped wherever its job is given up), `castqueue.test.mjs` (the CPU hand-off of Material left's last rays: two chunks out to a worker at most, the queued ones dropped when the cast is stopped, the mesh's calls before them; the real `web/worker.js` in Node's worker threads, its engine made up), `scad.test.mjs`, `libraries.test.mjs` (every engine command that reads the project's tools gets the person's libraries), `uiscale.test.mjs` (View > Text size: its steps, Ctrl+Shift+= / - / 0 and not plain Ctrl+=, what is remembered; in the page: usereye's "text size", run with `--light` and `--dark`) (all in `web/tests/`). The harness refuses to serve an engine (`web/pkg`) that is not the checkout's: `node scripts/pkg-check.mjs` says why; `MARCAM_STALE_PKG_OK=1` runs anyway |
| web app | `node web/tests/e2e.mjs` |
| the CLI and the browser plan the same G-code | `node web/tests/same_plan.mjs` (needs the release CLI) |
| stateful UI | `node web/tests/stress.mjs --only scenarios --match "<words>"`; a failure prints `--seeds` to replay |
| viewer monkey | `node web/tests/viewmonkey.mjs --seed <n> --actions <n>` |
| simulation fuzz | `node web/tests/simfuzz.mjs` |
| frame budget | `node web/tests/perf.mjs --gate` |
| exact stock (skipped without a GPU: the app draws the tiles then) | `node web/tests/exact_same.mjs --project knob_indexed` |
| Material left's Resolution slider: settle after a turn, orbit frames and the picture at rest, per resolution (GPU; `--analyze <dir>` compares pictures taken) | `MARCAM_E2E_GPU=1 node web/tests/matleft_res.mjs --project knob --out <dir> [--rays]` |
| exact stock's mesh (with the GPU: `MARCAM_E2E_GPU=1`) | `node web/tests/exact_mesh.mjs --project knob` |
| the playback's kept mesh against the exact picture (with the GPU) | `node web/tests/exact_mesh.mjs --play` |
| how closely a playback's stock follows the playhead (with the GPU) | `node web/tests/exact_play.mjs --project knob` (`--rays`: without the mesh) |
| STEP | `sh scripts/check-step.sh` |
| C ABI, embedding, FreeCAD, Python | `sh scripts/test-capi.sh`, `scripts/test-embed.sh`, `scripts/test-freecad.sh`, `scripts/test-python.sh` |

In-process stock for 2D vise operations: `crates/marcam-core/tests/fast/in_process.rs` (each operation from the
material left in its way; a facing, a rect pocket, an outline pocket, ramped or not, and an adaptive pocket
after a deeper pocket feed under 5% (adaptive 15%) of what they did over it, the simulated block the same as
cutting everything; a facing or a pocket alone byte for byte as with in-process stock off), and usereye's
"facing after a deeper cut" (`tests/fixtures/rest_facing/rest_facing.marcam.toml` opened: the facing's
G-code under 30 mm over the cleared pocket, the program clean). An NC export of the facing without the
pocket it skips (and none before it with the pocket): `in_process.rs` (`export::left_out` names the
pocket; with it in the export or one before, nothing) and usereye's "an export without the cut it
skips" (`tests/fixtures/rest_export`: the facing's export first, planned first and so whole; the pocket's
export deleted: the facing's not written, their rows saying to tick pocket1).
Each setup's own machine: usereye's "each setup's own machine" (`tests/fixtures/two_machines.marcam.toml`, a
setup on the Makera Z1 and one on LinuxCNC: each one's file is byte for byte the engine's for its machine;
custom JSON for one only; neither naming one).
G-code saved is of the project as it is: usereye's "G-code saved is current" (Update automatically off and a
feed typed, an export's ⤓ and Download .nc each plan it first; a plan that failed: neither saves, and why).
An NC export with an operation in error: `web/tests/exportrefused.test.mjs` (fast gate, the engine in
`web/pkg`): no G-code, and which and why; the other exports byte for byte as before; an operation turned
off still left out and the export written.
An earlier cut the export never comes near does not refuse it: `fast::export_apart` (60 pairs of cuts about a
block: each let through by `export::left_out_of` takes the same material with the earlier one not made).
An NC export of a rest roughing without the roughing before it: `rough_rapids.rs` and
`rotary_pocket_rest.rs` (`export::left_out` names the roughing), and usereye's "a rest roughing's export"
(`tests/fixtures/rough_flats` with a finer Rest roughing: not written, then written with the roughing's
export before it).
Adaptive 3D roughing's flats: `crates/marcam-core/tests/fast/rough_flats.rs` (a block with a pocket whose
floor is between two step-downs: a level at the floor, with the floors' stock to leave 0 and 0.2, the
simulated floor at that height, no gouge; a floor on a step-down adds no level; survey item 45's ridge
on its base, the step-downs spread evenly down to the base's flat, planned, not refused as too fine),
and usereye's "rough to a
flat floor" (`tests/fixtures/rough_flats/rough_flats.marcam.toml` opened: the roughing's G-code cuts at
Z-6.3, the program clean).

Pockets of any floor: `crates/marcam-core/tests/vise/pocket_floor.rs` (the simulated block against the part, on
filleted, domed, sloped, bowl, island and flat pockets, as a STEP's faces and an STL's) and usereye's "pockets of
any floor" (a block from `web/tests/curved_pockets.mjs`, picked with clicks). Flat ones on a bar: `tests/rotary/bar_pocket.rs`, usereye's "a flat pocket on a bar, indexed" and "a rim pocket on a faced bar, indexed". (Rotary finishing of picked faces as a helix linked the shortest way in A, no move over half a turn: `tests/rotary/faces_a_links.rs`. Levels a hair over whole step-downs, no sliver pass, and exactly whole steps that many levels, the last at the floor: `three_axis`, `rotary_pocket` and `rotary_rough` unit tests. A drill's peck of 0, negative, not a number or tiny: `tests/vise/drill_peck.rs`. A cell on a wall: `tests/project/wall_cells.rs`; a flat grazing a wall 0.08 mm is that deep, not the wall's 4 mm height,
`tests/vise/ridge_gouge.rs` the survey's 45° ridge finished adaptively: no gouge on the block in 3D, 0.3+ mm along Z,
while 0.3 mm into a wall or a floor is still said. Finishes beside steep walls: `tests/vise/steep_finish.rs` (a parallel finish down 82-degree walls kept off the top's rounded corners: `tests/vise/steep_core_corners.rs`, 0.0050 mm, the path's own tolerance; 0.013 before), on the 4th axis `tests/rotary/steep_rotary.rs`; usereye's "finishes beside steep walls" and "a wall on the simulation's cells".) Open ones: `tests/vise/pocket_open.rs` and usereye's
"pockets open at the side", "pockets open on drafted sides", "the pockets of a STEP part" (`tests/fixtures/step/pockets.step`, made by
`cargo run -p marcam-step --example pockets_step`; `crates/marcam-step/tests/pockets.rs`), "pockets on the 4th axis, indexed", "a pocket over a step" and "pockets that go through" (`web/tests/open_pockets.mjs`). Picks removed with ×: usereye's "every pick removed". A pocket's floor picked alone by a second click on it (the bracket: the pocket, then its flat floor face, 5 mm deep, planned clean, then nothing): usereye's "a pocket's floor picked alone". A pocket picked and its chip hovered must light on
the part: counted as the pixels that turn amber, or that turn warmer (redder, less blue) than the same view at rest,
as the selected pocket's faint blue depth faces are drawn over it (since 2026-12-09; full-27 counted only amber and
went red).
An adaptive pocket's wall laps clear a corner
of the part standing into the pocket by the tool's radius, smoothing included: `tests/fast/pocket_corner_clear.rs`
(the toolpath survey's L pocket; 0.009 mm into it until 2026-12-10).

Thread milling: `crates/marcam-core/tests/vise/edges.rs` (an M6 thread in a hole; M8 and M6 threads round the bosses of
`tests/fixtures/threads/boss_and_hole.scad`, its STL and project beside it: outside them, a pitch a turn, clean, no gouge),
`tests/project/pickables.rs` (bosses found with their shoulders and the room beside them; a boss picked threads outside; sizes
told apart from M1 to M12, the tool too big for a hole said) and usereye's "thread milling on a boss". A bore picked on
holes of two sizes bores the first size only, the others said: `pickables::tests::a_bore_takes_one_size`. Rotary threads:
`strategy/rotary_thread.rs`'s unit tests (a lead a turn, the hand's sense, equal-area passes to 7/8 H, run-outs and
shoulders, several starts), `crates/marcam-core/tests/rotary/rotary_thread.rs` (the M10 stretch of
`tests/fixtures/threads/thread_bar.scad` roughed then threaded: the cuts, the G-code's X and A together and no Y off the
axis, verified, no gouge; left hand, two starts, an untouched bar said), `tests/project/pickables.rs` (the diameter picked) and
usereye's "rotary thread round the A axis". The thread test part, `tests/fixtures/threads/thread_test.scad` (sizes
M1 to M12, coarse or fine, inside or outside; its M6-inside and M8-outside STLs beside it): usereye's "thread test
parts" makes their projects in the app (bored and threaded; the recess cleared and the boss threaded, then M8 x 1),
simulates them and saves them (`THREAD_TEST_OUT=<folder>` keeps the `.marcam` files).

A windows on the rotary operations that cut all the way round: `tests/rotary/a_window.rs` (the knob's turning, knurl
and flank chamfer given A 30 to 150: every cut within it, A turned only at the safe radius, no rapid
through the bar in the simulation, the G-code verified; a full turn plans the same moves as none),
`rotary_flowline.rs`'s `an_a_window_keeps_it_to_the_channels_there` and `awindow.rs`'s unit tests.

Rotary flowline on blade sides: `tests/rotary/flowline_sides.rs` (each plan's G-code verified for the Z1's 4th axis; both sides of leaning blades, picked sides, the
typed offset; `the_passes_turn_to_face_the_walls`: Y along the passes, the tool's angle to the faces) and
usereye's "flowline facing the walls" (the finned hub, "Face the walls" on and off) and "flowline facing
the walls from a typed Y offset" (a Y offset of 2 typed: Y still varies; `rotary_flowline.rs`'s
`facing_the_walls_varies_y_from_a_typed_offset`, `flowline_budget.rs` the budget) and "flowline both
blade sides meet in the middle" (4 mm off: no gap down the floor's middle wider than a stepover and a
half, from the G-code; `rotary_flowline.rs`'s `both_blade_sides_meet_in_the_middle_of_the_floor`); the pencil pass
along the blades' feet: `the_fillet_pencil_pass_cleans_the_corners` (what is left in the corners, with and
without) and usereye's "fillet pencil pass" (survey item 8: Fillet pencil finds set to rolling_ball,
clean); the rolling ball (`fillet_find`, survey item 8): `tests/rotary/fillet_pencil.rs` (not in `--fast`) on
`tests/fixtures/filleted_hub` (its `.scad` beside it; twisted blades, a 1.5 mm fillet at their roots),
foot against rolling_ball: what is left on the fillets with a 2 mm ball, a 4 mm one (bigger than the
fillet), the fillets alone picked, and `foot_is_as_it_was`; round the blades' ends: `the_blade_edges_are_wrapped` (what
is left on the edges, with and without; how far the ball's centre comes nearer the faces than its
radius, the drop checks seeing a blade's height beside its end face), `no_wrap_past_the_part_or_the_x_range`
(a blade that ends with the hub, a range that cuts one off: the same moves), `tests/rotary/flowline_wrap_y_offset.rs` (blades ending 8 mm inside the part, a typed Y offset of 2 and 3 mm: the end faces finished, within 0.02 mm, no gouge, the G-code verified; before, the wrap looked for the blade where the off-axis tool had it and cut no level; `large_offsets_wrap_from_the_blade_tops`: offsets of 4 and 6 mm, each side, the ends that look along +X, and along -X at 4 mm (at 6 mm the minus side's own passes over the bare hub there come down faster than the plunge feed, as on 8c3821c6), the same; before, the levels started 2 mm under the tips and left up to 0.09 mm; `over_the_axis_as_before`: over the axis, each side, Wrap the blades' end faces off and on, the G-code's hash and line count, as 8c3821c6's flowline writes them with `det.rs`'s maths, the same on every system; `close_pitched_blades_wrap_their_own_ends`: eight blades and eight shorter ones between them, 22.5 degrees apart, offsets of 4 and 6 mm, each side, the short ends from 8.5 mm off the axis up wrapped within 0.02 mm, the eight alike (the worst within 0.01 mm of the best), each wrapped once (`wraps_per_end`: the wrap's runs of feed moves given to the nearest short end, a run that starts higher than the last one there ended a wrap begun again; on 121c9418 an end beside a floor's jump at the channel's own end was wrapped twice; the alike check: on 9677b0ed the plus side left one 0.069 mm at 4 mm, its channel going on past the short ends unwrapped); on the fix's first version, c0233577, up to 1.0 mm left, the levels stopping on a blade's side; `off_plane_blades_wrap_from_the_plus_side`: blades 1.5 mm off the axis's plane, plus side, offsets of 4 and 6 mm, within 0.02 mm (on efcf559a not wrapped, 1.0 mm left); `twenty_degree_pitch_wraps_its_own_ends` and `uneven_channels_wrap_within_their_own`: nine and nine blades 20 degrees apart, and six and six in channels of 24 and 36 degrees, the short ends wrapped within 0.12 mm, no gouge, each wrapped once; the six and six alike, the worst blade within 0.01 mm of the best, and each short end wrapped once: on 9677b0ed two of them were not wrapped at 6 mm, 0.106 and 0.045 mm left where the others kept 0.006. The wrap inside a channel that goes on is asked off the axis only, so offset 0 in `close_pitched_blades_wrap_their_own_ends` is not held alike: there the minus side leaves 0.065 mm on two of the eight, as before) and usereye's "blade edges
wrapped" (`tests/fixtures/short_fin_hub.py`: the finned hub's fins ending 6 mm short); wall finishing: `wall_finishing_turns_to_face_the_walls`, `tests/rotary/rotary_flowline.rs`'s `wall_finishing_facing_the_walls_in_channels_narrower_than_the_ball` (ten fins, a ball wider than their channels: planned, clean, A not swinging back and forth) and `wall_finishing_facing_the_walls_writes_the_moves_it_needs` (four and ten fins: no more than 3 and 8 times the upright tool's moves)
and usereye's "wall finishing facing the walls" (its G-code no more than 3 times the upright tool's lines); rotary adaptive finishing's steep levels:
`adaptive_finish_turns_to_face_the_walls` and usereye's "adaptive finish facing the walls". The rolling ball on the op test part `op_impeller`: `tests/survey/op_parts_survey8.rs` runs its flowline on both blade sides over X -8..-4 with the pencil at the foot and by the rolling ball, unpicked and with the sides near the roots picked (all clean; the rolling ball jumps no more and leaves no more on the sharp roots, less where picked, in bands).

Rotary flowline's blade tip lands (`tip_lands`, review item C4): `tests/rotary/flowline_tip_lands.rs` (not
in `--fast`; about 40 s) on a hub with four blades 1.2 mm thick, flat on top, upright and leaning 10 degrees
either way, a 2 mm ball 0.25 mm apart, each plan's G-code verified, gouge-checked and simulated (nothing
cut into the part, no rapid through the stock). It
measures what the ball leaves over the lands (points 0.1 mm apart across each, the ball's centres along
the feed moves). With a Y offset of 2 mm typed and both sides, unset, no pass comes over the lands at all
(every point keeps the 1 mm the measure is capped at); on, 0.007 mm at the most
(`both_sides_finish_the_lands`, which also has the offset worked out: finished either way). One side:
unset 0.05 and 0.26 mm on a fifth and nearly half of the lands, on 0.008 (`one_side_finishes_the_whole_land`).
With the walls not faced, the smooth lean, a 3 mm offset and the edge wrap (`with_the_other_options`);
even on the surface (`pass_spacing: on_surface`, leaning either way, the 2 mm offset: unset no pass over
the lands, on 0.007 mm; `on_the_surface_too`); each blade's land and sides picked (the same, the passes
kept to the picks; `on_picked_faces`); unset it is off, the same moves, not written, nothing over the axis, in the registry
(`unset_it_is_off`). By `marcam coverage` on a part: copy the project, add `tip_lands = true` to the
flowline and compare the sites on the lands; the report has no region filter, so the sites after the
operation were listed by a scratch build and filtered by a script (outward faces above a radius). Mar's
impeller: 37.8% of 23.6 mm2 over 0.02 mm becomes 0.0% (CHANGELOG, 2026-12-25).

Rotary flowline's wrap of the blades' end faces (`wrap_end_faces`, review item C4):
`tests/rotary/flowline_wrap_end_faces.rs` (not in `--fast`; under 2 min) on a hub (X -26 to 0) with four upright
blades whose ends are square across the axis (or leaning), a 2 mm ball 0.25 mm apart, both sides. Each plan's
G-code is verified, the ball's centre, every 0.02 mm along its feed moves, is held against the part's own
triangles (no nearer than its radius but for 0.01 mm: round a blade's end the drop checks of `gouge_check`
take the blade's height beside its end face for a gouge, up to 5 mm here with the wrap off as on, as
`flowline_sides.rs`'s `plan_ends`), and the plan is simulated (nothing cut into the part, no rapid through
the stock). It measures what is left on
the end faces from a ball's radius over the hub to half a millimetre under the tip (a leaning face: to 0.1
mm under it). Blades ending 1.5 mm
behind the part's front: unset 0.47 mm on 71% of the faces (offset worked out) and nothing cut there
(offset 2 mm typed), on 0.008 mm (`an_end_near_the_parts_end_is_wrapped`); blades ending 8 mm before the
part does, the offset typed (2 mm) and worked out: finished off and on (`an_end_well_inside_is_finished_either_way`);
an end face leaning back 20 degrees: with the offset worked out the side passes finish it either way, with
2 mm typed unset 45% keeps up to 1 mm, on 0.007 mm at the most, to the tip (`a_leaning_end_face_is_wrapped`;
with the levels from the tool's height at the wrap's origin, as first written, 15% kept up to 0.27 mm under
the tip); blades starting 1.5 mm in front of the part's back end, the chuck's: unset 0.47 mm on 71% (offset
worked out) and up to 1 mm on 91% (2 mm), on 0.008 mm either way, no tip behind the part
(`an_end_near_the_chucks_end_is_wrapped`); one way (`cut_direction: one_way`, 2 mm typed): unset nothing
wrapped there, on 100 levels, each clockwise round the end seen down the tool (the area the ball's centre,
unrolled, closes is negative, as `flowline_cut_direction.rs` measures it), the faces kept to 0.008 mm, no
rapid through the stock (`one_way_wraps_the_end_faces_clockwise`);
blades whose tip rises away from their end (7 mm off the axis at the end, 1.5 mm behind the part's front,
to 10.3 or 8 at X -18, as a mixed-flow impeller's), measured to 0.1 mm under the end's tip: unset up to
0.17 mm on 41% (offset worked out) and 0.45 mm on 69% (2 mm typed), on 0.008 mm at the most; with the
wrap's top taken further back along X where the tip is higher (tried in review), no level reached round the end
and on kept what unset does (`an_end_whose_tip_rises_behind_it_is_wrapped`);
blades running 1.5 mm past the hub's front with nothing under them there, one of them to 3 mm: no level
the option adds goes down past the hub's front where nothing is under the tool (lower than 6 mm off the
axis; the option still adds the levels with the blade under them there, 472 and 622 moves with the offset
worked out and typed; without that test of each level, down to 4 mm; `no_level_where_nothing_is_under_the_tool`); even on
the surface (`pass_spacing: on_surface`, 2 mm typed: unset up to 1 mm on 96%, on 0.008 mm; `on_the_surface_too`);
a range that ends before the ball is round the face keeps every tip in it, and blades that run to the
part's end, the range past it, plan what they do with the wrap off (`not_past_the_x_range_or_the_part`);
unset it is off, the same moves, not written, nothing without the wrap or over the axis, in the registry
(`unset_it_is_off`). Mar's impeller by `marcam coverage` (as for `tip_lands` above): the X-facing faces at
X -2 to -1, radius 3 to 6, 70.7% over 0.02 mm after the flowline becomes 8.7% (CHANGELOG, 2026-12-26).

Both in the app: `web/tests/blade_ends.mjs` makes a part for them (a hub of radius 4 from X -26 to 0, four
upright blades 1.2 mm thick out to 10 mm off the axis, flat on top, from X -18 to -1.5) and its project (the
2 mm ball's flowline on both blade sides, a 2 mm Y offset typed, X -8 to 0, 0.4 mm apart). The e2e suite's
8st8 opens it: Blade tip lands and Wrap the blades' end faces in the flowline's form, unticked and not in the
project; Blade tip lands on plans another program, Wrap the blades' end faces on too another again; both
off, the first, line for line. Usereye's "flowline tip lands and end faces" opens it through the file
chooser, finds each checkbox by its label and ticks it by a click on the label: in the project, planned
again by itself into another program, clean, and the new passes in its G-code, read as the ball's centres
turned back to the part by A (on the lands, 10.9 mm off the axis or more: none off, 808 with Blade tip
lands; in front of the blades' front ends, X -1.3 to 0.5 within the blade's thickness: none off, 800 with
the wrap alone and 840 with both, by `marcam run`); both unticked, the program it was. Run alone:
`node web/tests/usereye.mjs --only "flowline tip lands and end faces"`.

The tolerance both ways (`two_sided_tolerance`, review item C5): `tests/rotary/two_sided_tolerance.rs` (about
25 s) measures how far each plan's feed moves between two points on the part stand off it (points 1/16 apart
along each move, straight in X, Y, the tip's height and A as the machine goes, against the ball's tip dropped
on the part there), each plan verified and gouge-checked. Rotary parallel's rings round a square bar 10 mm
across, 10 degrees apart: unset 0.055 mm at most (144 moves over 0.01), on 0.004 (none); its lines along X
across a V groove 2 mm apart: unset 0.100, on 0.001; a rotary flowline over the axis (`refine`) across the
groove: unset 0.016, on 0.007; on blade sides with the walls not faced (`Side::feed`): unset 0.066, on 0.007.
op_impeller's flowline over the axis (`not_split_without_end_on_a_torn_surface`, about 15 s): clean, and with
the option fewer than twice the moves (split to the depth limit where the tip's height is torn at the blades'
end faces it had 16 times). Unset and false plan the same moves, false is not written, and the registry has it off on both operations
(`unset_it_is_off`). On picks (by height, and by contact): picked lands either side of an unpicked groove
0.6 mm wide round a bar 20 mm in radius, rotary parallel's rings 2 degrees apart over it
(`not_down_into_an_unpicked_groove_between_picks`), and the same groove round the twisted blades' hub
under the flowline over the axis (`flowline_not_down_into_an_unpicked_groove_between_picks`) and on
blade sides, the walls faced and not (`blade_sides_not_down_into_an_unpicked_groove_between_picks`, read by
the ball's centre): not down into it with the option (0.048, 0.047 and 0.047 mm without the picks' check),
and on the square bar's flats picked it still splits. The contact mode's case passes without the check
too (its moves are tested every 0.2 mm and lifted over the groove): it guards that lift. The edge wrap with `follow_walls` (`edge_wrap_levels_keep_their_height`, about
10 s): its levels, read between its comments from `rotary_flowline_sides` alone, the same moves as
unset. `links_and_pencil_on_blade_sides`: the links between blade-side passes and the fillet pencil (at
the foot and by the rolling ball, the walls faced or not) with the option, clean, fewer than twice the
moves; the walls not faced, the split kept: the links stand off less than unset (0.0082 to 0.0071 mm) and
within twice the tolerance, and the pencil at the foot has more moves and fewer standing off more than
0.01 mm (21 to 1). Each fails with that part back to one-sided. In the app: `web/tests/square_bar.mjs` makes the square bar and its project (the 2 mm
ball's rotary parallel in rings 2 mm apart, 10 degrees between points, no smoothing). The e2e suite's 8st9 (8st7 and 8st8 are the download warning's and C4's)
opens it: Two-sided tolerance in the form, unticked and not in the project; on, another, longer program; off,
the first, line for line. Usereye's "two-sided tolerance round a square bar" opens it through the file
chooser and ticks the checkbox by a click on its label: in the project, planned again by itself into a
longer program, clean; unticked, the program it was. Run alone: `node web/tests/usereye.mjs --only
"two-sided tolerance round a square bar"`.

The smooth lean (`lean: smooth`, survey item 3): `strategy/lean.rs`'s unit tests (the shortest path over
(point, lean): a steady wanted lean followed, a flipping one smoothed within the cap, a blocked lean
gone round, a split where nothing smooth goes on, the lean measured off the radius) and
`tests/rotary/lean.rs` on twisted blades with 0.5 mm root fillets (`twisted`, written in the test; the same
part as an OpenSCAD file in `tests/fixtures/twisted_blades/`): `the_smooth_lean_swings_a_less`
(flowline sides, wall finishing and adaptive finishing, each per point and smooth: clean, no more A
reversals, less rocking of the tool about its ball) and `per_point_is_as_it_was` (the same moves as
with no `lean`); usereye's "smooth lean on twisted blades" (Lean in rotary flowline's form, set to
smooth: clean, A turning back less often in its G-code, fewer lines). Side Y per stretch of X (survey
item 4): `tests/rotary/lean.rs`'s `a_y_for_each_stretch_reaches_more` (blades leaning 0 to 28 degrees along X,
the tool upright: no more left on their sides, measured from the ball's centres, fewer moves, less A
travel) and the same usereye section (Side Y set to per_x: planned clean). The check between poses
(survey item 10): `tests/rotary/lean.rs`'s `the_check_between_poses_sees_a_cut_corner` (two clear poses on a
square bar's flats, A turning 90 degrees between: 0 at the ends, 2 mm into the corner between) and
`between_poses_on_twisted_blades` (never less found between than at the ends, the same moves counted);
the same usereye section (Pose check set to between: still clean). On the op test part `op_impeller`: `tests/survey/op_parts_survey3.rs` runs its flowline on both blade sides over X -8..-4 per point and smooth (both clean; smooth: fewer A reversals, under 0.6 of the lean travel, fewer lines, each in a band).

Field passes on picked faces (`passes: morph | geodesic`, survey items 5 and 6): `field.rs`'s unit
tests (welding and the boundary, refining a long strip down to the edge length with the area and
the boundary kept, a harmonic field linear on a flat and its level curves on the faces they cross,
the heat distance near the true one, a linear field's gradient) and `tests/rotary/field_finish.rs` on
twisted, leaning blades with root fillets: `morph_passes_cover_a_picked_blade_side` (a blade's side
picked: angle, morph, morph with the smooth lean, geodesic; each clean, no gouge, and morph leaving
no more on the side than angle, measured from the ball centres over points 0.2 mm apart, with the
smooth lean in fewer moves), `morph_passes_cover_a_picked_channel_floor` (a channel's hub floor,
whole strips of the hub picked) and `angle_is_as_it_was` (the same moves as with no `passes`);
usereye's "field passes on picked faces". On the op test part `op_impeller`: `tests/survey/op_parts_survey5.rs` picks one blade's side (painted triangles) and runs its flowline on both sides by angle and as the morph with the smooth lean (both clean; the morph leaves less of the pick over 0.05 mm and no worse a worst, each in a band).

Rotary flowline's pass spacing on blade sides (`pass_spacing`, review item C2): `tests/rotary/flowline_pass_spacing.rs`
(not in `--fast`; about 30 s) on a hub with four blades that are lower at one end (radius 10 to 6.5) and
turned 30 degrees end to end, a 2 mm ball 0.25 mm apart, each plan's G-code verified, gouge-checked and
simulated. It measures the passes itself (the ball's centre along the feed moves that go along X, each
point's nearest point of another stretch alongside and square to it): by fraction p5/p50/p95 0.151/0.183/0.231 mm,
on the surface 0.221/0.250/0.258 (`on_the_surface_the_passes_are_evenly_apart`: p5 to p95 within 1.3 times,
the median at the stepover, less length cut); 140 passes at both ends by fraction, 116 and 92 on the surface,
with at the most one more way in a channel, where a pass stops more than four stepovers along X from where
the next starts (`passes_stop_where_the_channel_narrows`); the same hub with level blades and the X range
past their ends, where the ball comes round the end's edge: as many passes 0.6 mm inside the blades' ends
as in the channel's middle, to two a channel, and three in four of them past the ends
(`a_level_channel_keeps_its_passes_past_the_blades_ends`: 128 in the middle, 128 and 124 inside the ends,
118 and 124 past them; simulated and gouge-checked, nothing cut into the part: until 2026-12-26 the gouge
check said 2.5 mm at the blades' end faces with that X range, the ball only touching them); on `tests/fixtures/op_tests/op_impeller.stl`, both sides with the pencil
pass (the foot's and the rolling ball's), the tool is fed to a pencil pass only from within four stepovers
along X of the channel's end it starts at, and is lifted to it from further, the second side's four
(`the_pencil_pass_is_not_fed_to_from_far_along_the_channel`); both sides with the pencil pass and the
passes round the blades' ends (`on_the_surface_with_everything_on`); one blade's sides picked
(`on_the_surface_on_picked_faces`); unset it is `by_fraction`, the same moves, not written in the project,
and the registry offers both (`unset_the_passes_are_by_fraction`). In the app: usereye's "flowline pass
spacing" opens `tests/fixtures/twisted_blades/lean_before_after.marcam`, finds Pass spacing in the after
flowline's form by its label (Even by fraction or Even on the surface, Even by fraction at first and not
in the project), checks the program as it comes and the same again with Even by fraction picked, then
Even on the surface (in the project, planned again by itself into another program, clean) and back (the
program it was). Run alone: `node web/tests/usereye.mjs --only "flowline pass spacing"`. By `marcam coverage` on a part: copy the
project, add `pass_spacing = "on_surface"` to the flowline, run both and compare the operation's own block
(pass spacing, the surface it cut last); with `fillet_pencil` and `edge_wrap` on, those passes lie beside
the others at any distance and hold p5 down in both on the "all passes" line, so compare the "regular
passes" lines ([Coverage report](#coverage-report)).
`tests/fixtures/twisted_blades/lean_before_after.marcam`'s op 1 alone (0.4 mm stepover), regular passes:
0.356/0.382/0.395 mm by fraction, 0.374/0.399/0.401 on the surface (all passes: 0.161/0.381/0.395 and
0.185/0.396/0.401), uncut 212.8 and 213.0 mm2.

A narrow strip picked round the bar (Mar's impeller, one blade's tip): `tests/rotary/rotary_picked_strip.rs` on a hub with thin twisted fins whose tips fall towards the hub near one end (`tests/picked_strip/mod.rs`), the first fin's tip picked. Rotary adaptive finishing touches the part only on the tip (never the rest, hardly ever on its edge), with no sideways feed move of 2 mm or more and few rapids, and no gouge. A rotary flowline on the same pick likewise keeps off the rest and off the tip's edges (before: three quarters of its cut on them); `flowline_sides.rs`'s strays count only a ball that touches the part (a link lifted off the picks touches nothing). `tests/rotary/rotary_picked_body.rs` picks the rest instead, every face but that tip (Mar's impeller, its body picked): rotary adaptive finishing at 0 keeps off the tip, its steep levels joined over the tip's edge (at most 3,000 ways in and out: 2,729; 5,353 unjoined, 3,370 as v4.8.4 joined them), and no gouge.

A narrow strip picked round the bar (Mar's impeller, one blade's tip): `tests/rotary/rotary_picked_strip.rs` on a hub with thin twisted fins whose tips fall towards the hub near one end (`tests/picked_strip/mod.rs`), the first fin's tip picked. Rotary adaptive finishing touches the part only on the tip (never the rest, hardly ever on its edge), with no sideways feed move of 2 mm or more and few rapids, and no gouge. A rotary flowline on the same pick likewise keeps off the rest and off the tip's edges (before: three quarters of its cut on them); `flowline_sides.rs`'s strays count only a ball that touches the part (a link lifted off the picks touches nothing). `tests/rotary/rotary_picked_body.rs` picks the rest instead, every face but that tip (Mar's impeller, its body picked): rotary adaptive finishing at 0 keeps off the tip, its steep levels joined over the tip's edge (at most 2,500 ways in and out: 2,357; 5,353 unjoined, 3,370 as v4.8.4 joined them, 2,729 before a level's piece was linked along the surface to the next below it), and no gouge.
Rotary deburring of the same fins (`rotary_deburr_chamfers_a_crease_without_a_groove`): the crease where each fin's tip turns down is chamfered, and every tip of the V-bit is on a fin's surface, none buried under its slope.
Rotary deburring of picked faces (its picks were dropped as rotary wall finishing's were, the operation had no `faces`): `tests/fast/rotary_deburr_picked.rs`, one fin's tip picked on `picked_strip/mod.rs`'s hub: only that fin's edges are chamfered (1,099 tip points), none of the other two fins' (before: 1,099 and 1,100).
A rotary pocket on picked faces (dropped the same way): `tests/fast/rotary_pocket_picked.rs`, one channel's hub floor painted and picked on the same hub: only that channel is cleared (5,013 cuts), none in the other two (before: 7,963, 6,791 and 7,348 cuts across all three); in the fast gate (under a second).
Rotary wall finishing under a blade leaning over its channel (Mar's impeller, the upper wall): `tests/rotary/rotary_wall_leaning.rs`, a hub with twisted blades with a lip over one side; along both walls the tip stays within 0.045 mm of its level (before: up the lip and down again), and no gouge.

Rotary flowline's cut direction (`cut_direction`, review item C3): `tests/rotary/flowline_cut_direction.rs` (not in
`--fast`; about 80 s) on a hub with four blades leaning 8 degrees, a 2 mm ball 0.4 mm apart, each plan's
G-code verified, gouge-checked and simulated with no rapid through the stock or grazing it (round the blades'
ends, where those checks take the blade's height for a graze, the ball's centre against the part's triangles
instead, as `flowline_sides.rs`'s `plan_ends`). It reads the plan itself: each stretch of feed moves between
two rapids, how far it goes towards +X and -X, and the length it cuts with a blade's side face nearest the
ball and to the tool's right or left as it goes (seen down the tool). Zigzag: 8 stretches (4 channels,
2 sides), each there and back, the wall on the right for 0.48 of the walls' length; one way: 192
stretches, each the whole X range one way (the A+ side's towards -X, the A- side's towards +X), the wall
on the right for all of it, every rapid that goes anywhere at the safe radius
(`one_way_has_the_wall_on_the_right_and_links_at_the_safe_radius`); with the walls faced, the pencil pass
(by the foot and the rolling ball) and the passes round the blades' ends, each of those levels clockwise
seen down the tool (`one_way_with_everything_on`); one blade's sides picked (`one_way_on_picked_faces`);
over the axis on the bar as it comes (nothing roughed), between the walls and from wall top to wall top,
with and without the hub picked, every cut towards -X and a way in for every pass, by rapid down to just
over the stock and not fed from the safe radius, each next pass of a channel up in A from the one before (`one_way_over_the_axis`); a rest finish with a 1 mm ball
after it likewise (`one_way_rest_finish_over_the_axis`); the passes round the blades' ends with a typed Y offset (2 mm), every level clockwise (by the area its way closes, unrolled: the ball turning on the spot to face an end makes a sum of turns jump by whole turns) (`one_way_wraps_the_ends_with_a_typed_y_offset`); with `pass_spacing: on_surface` on twisted blades lower at one end (as `flowline_pass_spacing.rs`'s), where passes stop where the channel narrows: each side alone and both, every stretch one way (the A+ side's towards -X, the A- side's towards +X), the wall on the right, links at the safe radius, the same pass points at X -16.5 and -9.5 as zigzag's but for zigzag's links along the surface between stretches, and one stretch for each pass, a pass's stretches joined along the surface (lifted between them it would be 4 more a side) (`one_way_even_on_the_surface`), on one blade's picked sides (`one_way_even_on_the_surface_on_picked_faces`) and with everything on, the walls faced, the pencil pass and the wrap (`one_way_even_on_the_surface_with_everything_on`: the wall on the right for 0.987 of its length, by fraction 0.994: a tool leaning to face a twisted wall now and then has the nearest blade side on its other hand near the floor's middle or the foot; not facing the walls, 1.000); a bar too long for the clearing's grid (70 m), over the axis and on blade sides: no rapid takes the ball under the bar's radius, the ways in fed from the lead-in over it (before: down to the lead-in over the finished surface, 4.5 mm off the axis) (`one_way_without_the_clearing_keeps_its_rapids_over_the_bar`); unset it is `zigzag`, the same moves, not written in the project, and the
registry offers both (`unset_it_is_zigzag`). The e2e suite's 8st5: the twisted-blade part's flowline on both sides, opened from the test: Cut direction in its form (Zigzag, One way), Zigzag at first and not in the project; One way plans another program with five times the rapids or more; Zigzag again the first, line for line. usereye's "cut direction on twisted blades" opens
`tests/fixtures/twisted_blades/lean_before_after.marcam`, finds Cut direction in the first flowline's form
(Zigzag, One way), clicks One way (planned again, clean, 236 stretches each one way along X, 713 rapids
for 29) and Zigzag again (the G-code it had at first). By `marcam coverage` on a part: copy the project, add
`cut_direction = "one_way"` to the flowline, run both and compare the operation's own block: the passes
are the same, so are the figures (that fixture's first flowline alone: uncut 212.8 and 212.5 mm2, scallop
p95 0.4048 both; Mar's impeller's 2 mm flowline: every figure of the surface the same, the pass spacing line not: 6997 mm
of passes on the part zigzag, 7245 one way); `marcam run` gives
the time, which is what changes.

Rotary wall finishing on a picked wall (Mar: "It doesn't look like wall stays on the picked surfaces"; the operation had no `faces`, so the picks were dropped): `tests/fast/rotary_wall_picked.rs`, one side of one fin of `picked_strip/mod.rs`'s hub picked, over the axis and facing the walls: every cut point touches that side alone, none the other fins, the hub or the side's edges (before: 30,570 of 36,639 points over the axis on the rest), no gouge; in the fast gate (3 s).
What the planner does that the projects' G-code does not show (review item C7, `plan_program` split into functions with no change in behaviour): `tests/fast/plan_pins.rs`, in the fast gate (about 2 s), pinned as on 87d9a420: the male V-carve plug's depth warning word for word, which names the operation one past its own number (`#2` on the second operation, its note on operation 1); a toolpath's fields besides its moves (first tool, safe height, plunge limit, ramp, notes and their operations, the zero's comment) on a vise V-carve and the knob; a tool of the wrong shape found inside a strategy (rotary wall finishing's flank cutting, rotary adaptive finishing) naming the operation as the job has it; the planner's own errors (a rotary operation or an `index_a` on a vise, a Y offset the tool cannot take, a flowline over the axis outside its Y range); and the plan cache on the knob with a rotary parallel and a rotary flowline: (0, 5) planned, then (5, 0) reused, then (4, 1) with the knurl's feed changed, the keys in the operations' order and their values, and the toolpaths the same as with no cache.
Rotary flowline's shank kept out of the stock the roughing left (a 2 mm ball with 3 mm of flutes on a four-blade hub after a rotary parallel leaving 0.3 mm, on blade sides and over the axis: the holder and shank check finds nothing; nothing is left out with long flutes; a warning says what was; the passes kept are a share of those with long flutes; a rapid after moves left out comes straight down; a 6 mm ball's rapid is tested as far as it reaches; the cleared path is cached for the moves before it and equals a plan from scratch after every edit; a rapid down that takes stock at a pass's start is left out with or without a move left out for the shank, and the pass comes in from above at the plunge feed, no feed move ending in the air, with a comment between the rapid and the plunge too; the lead-in: not set it is the old 0.5 mm way in exactly, a shorter one comes down closer and feeds less with the real ball's rapid taking no stock, the pencil's and the general one apart; and passes that end 1.15 mm from the bar's front leave a skin of stock at the front face that the stock grid has not: no rapid of the pass after them, a ball's radius from the front, goes below the bar's top there, `a_rapid_down_beside_the_bars_front_stays_over_the_skin_left_there`; stock narrower than a cell of the stock grid between cuts: two slots 12 degrees apart leave a sliver 0.09 mm wide that the grid reads as cut, and the pass between them comes down over it, `a_rapid_down_between_the_cuts_of_passes_before_stays_over_the_sliver_between_them`, and the skin an operation before left at the front face, given the bar as it came and the moves before (`Before`), `a_rapid_down_beside_the_skin_an_earlier_operation_left_stays_over_it`; two short pieces the moves left out for the shank leave in a hole, half a degree (0.03 mm) apart, each with its own way in before: the second cut on from the first at the feed, one way in down into the hole, nothing more left out; 10 degrees apart each keeps its own, `short_pieces_side_by_side_share_a_way_in`; the head's pass going up by its own retract after the pieces cut on: the tool goes straight up where the chain ends, and the stock map is the one the moves written cut, `after_short_pieces_cut_on_the_tool_goes_straight_up`; a piece whose shank would hit a ring of stock that a pass between the pieces cuts away keeps its place: of three the chain is cut short before the third and the next round cuts the second on alone, of two the first round stands, `a_short_piece_the_shank_cannot_reach_sooner_keeps_its_place`; a short piece that runs on past the pencil's comment keeps its own way in and the comment stays before its pencil moves, `a_short_piece_across_the_pencils_start_is_not_cut_on`): `tests/rotary/flowline_reach.rs`; on the impeller's roots the pencil's lead-in not set (the old plan, line for line) and a shorter one set (same left on the roots, no rapid through the stock, not longer): `tests/survey/op_parts_survey8.rs`. Rotary flowline and wall finishing with a tapered ball: `tests/rotary/rotary_flowline.rs` (clean on the four-fin hub
every way; down channels 1.8 mm wide a ball of its shank cannot reach) and usereye's "tapered ball in narrow
channels" (`tests/fixtures/finned_hub10.stl`, written by `python tests/fixtures/finned_hub.py <file> 10`; its wall with Face the walls off, the program
short enough to simulate to its end).
Thin walls (survey item 44): `tests/vise/thin_walls.rs` on
`tests/fixtures/thin_walls/thin_walls_before_after.marcam` (a square tube, walls 2 mm, 12 deep,
`tube.scad`), one contour of two regions: by region the wall stands 12 mm cut on one side only,
by level (`order = "level"`) never more than its 1.5 mm level; the same cut length, the time
within 5 %, no NC check issue. The usereye section "thin walls" opens the project and checks
both setups plan. On the op test part (`tests/survey/op_parts_survey44t.rs`, the shared helper `tests/op_parts/mod.rs`): op_block's outline (outside, no tabs) and its 8 mm hole (inside), one contour: by region the 3 mm wall between them stands 10.7 mm cut on one side, by level 0.4 (a step down); the same cut length, the time within 5 %, both clean.

Corners as arcs (survey item 26): `tests/vise/corner_arcs.rs` on
`tests/fixtures/corner_arcs/corner_arcs_before_after.marcam` (a star with an L-shaped hole,
`star.scad`, roughed the same, then one contour): with `corners = "round"` 12 fewer turns over
45 degrees, a shorter path, G2/G3 written, the walls simulated the same, no gouge, no NC check
issue. The usereye section "corner arcs" opens the project and checks both setups plan. On the op test part (`tests/survey/op_parts_survey26c.rs`, through the shared helper `tests/op_parts/mod.rs`): a contour round `op_block`'s top above the shoulder (7 mm, 18 levels), whose two corners where the shoulder meets the outline the tool goes round: sharp turns 54 to 18, arcs 72 to 108, the path 25 mm shorter, both clean; the part's own cut-out (rounded corners) the same length with round corners.

Rest levels (survey item 26): `tests/vise/rest_levels.rs` on
`tests/fixtures/rest_levels/rest_levels_before_after.marcam` (a low dome and a 1-in-4 ramp,
`terraces.scad`), adaptive 3D roughing 3 mm a level: with `rest_step = 0.5` the cells left more
than 0.5 mm over the part (the block simulated at 0.1 mm) fall by more than a third and the mean
left by half, no gouge, no NC check issue, under twice the time. The usereye section "rest
levels" opens the project and checks both setups plan. On the op test part (`tests/survey/op_parts_survey26s.rs`, through the shared helper `tests/op_parts/mod.rs`): `op_block`'s 3D roughing round the dome, adaptive, 1.6 mm levels, with `rest_step = 0.5` and without: both clean; in the pocket the cells left over 1 mm 4,452 to 17, the mean left 0.67 to 0.41 mm, 387 to 747 s (12,562 to 6, 1.28 to 0.56 mm before main's roughing levels at each flat, which leave less without rest levels).

Tool changer fit (survey item 44): `tests/project/changer_fit.rs` on
`tests/fixtures/changer_fit/changer_fit_before_after.marcam` (a plate cut with eight tools,
`plate.scad`, a Carvera): with the tools' own numbers the machine check refuses T7 and T8; with
`changer_slots = 6` every change is to slot 1-6, two stops (`M600`, the Carvera's pause; no `M0`) for hand swaps (three first in
first out), the same toolpaths and time, no NC check issue. `changer.rs`'s own tests cover the
slot choice (never the spindle's). The usereye section "changer fit" opens the project and
checks the after setup plans with no machine error. On the op test part `op_block`: `tests/survey/op_parts_survey44c.rs` runs its vise setup on a Carvera with seven tools (T3-T8, then T1): T7 and T8 refused by the machine check with their own numbers; fitted into 6 slots every change to a slot 1-6, one hand swap, the same changes and time (in a band), clean.

More mesh features (survey item 44): `tests/project/more_features.rs` on
`tests/fixtures/more_features` (`block.scad`: a slot, a step, a counterbore over a through
hole; `shaft.scad`: a cross hole and a hole into its side): without the setting none of the
new kinds; with it one slot (its ends), one step, one counterbore, one side hole at A90, the
old pickables all still there; each new pick fills its operation as the old pick (or the typed
side hole) did; the before/after project's setups set the frame, and their programs are the
same; a raster picking the side hole's wall as a surface still resolves with the setting. The usereye section "more features" opens the project and checks the after setups plan. On the op test part (`tests/survey/op_parts_survey44m.rs`, the shared helper `tests/op_parts/mod.rs`): op_block with `more` keeps all 32 pickables and adds one, the corner shoulder as a Step at Z-6.50; with the setup's `features = "more"` the facing, the shoulder pocket, both bores and the drilling post the same G-code, clean.

Text in a font (survey item 44): `tests/vise/font_text.rs`: marcam's own font draws lower case as
capitals and has no "&"; with DejaVu Sans installed (Windows' Fonts, the usual Linux paths, or
`MARCAM_TEST_FONT`; else that part skips) "Marcam 4-axis" is 17 closed contours, the M on the
baseline and 6 mm high, turned 90 degrees exactly, not-a-font an error, and the after setup's
paths in `tests/fixtures/font_text/font_text_before_after.marcam` are these; both plaques plan
with no NC issue. The usereye section "font text" opens the project and checks the after
setup plans. On the op test part (`tests/survey/op_parts_survey44f.rs`, through the shared helper
`tests/op_parts/mod.rs`): op_block's V-carve with "Ok" in DejaVu Sans as its paths, after the
facing: three outlines, no NC issue, nothing cut into the part, its program within a fifth of
2,410 lines (5,984 before main's facing crossed the
flat's holes in one pass, v6.2).

Choosing the roughing tools (survey item 26): `tests/vise/tool_sequence.rs` on
`tests/fixtures/tool_sequence/tool_sequence_before_after.marcam` (a tray, `tray.scad`: a wide
pocket with 1.7 mm corners and a 3.6 mm slot): the wizard on the before setup (the 3.175 alone)
with T1 6 mm, T2 4 mm, T3 3.175 tries 4 sequences and picks T1 then T3 (rest), at least 10 %
faster than T3 alone with no more left; the operation is replaced by the two. The usereye
section "tool sequence" opens the project and checks the after setup's rest roughing plans. On the op test part `op_block`: `tests/survey/op_parts_survey26t.rs` runs the wizard on its 3D roughing with a 6 mm and a 4 mm flat beside the 3.175: every sequence slower than the 3.175 alone (its small pocket), so the operation is left as it was; its time in a band, its program clean.

A custom toolpath's full circles written with the centre only (2026-12-24): `gcode_in.rs`'s unit tests `an_arc_with_only_its_centre_is_a_full_circle` (`G0 X0 Y0 Z1`, `G1 Z-1 F100`, `G2 I10`: 158 steps on the circle about (10, 0), ending exactly where they start; step for step the circle written with its end, for G2 and G3, in G17, G18 and G19, on the lines after a G2 that give a centre only, in G91, in inches and on the 4th axis; 400 of 100 m radius cut at the arcs' bound), `a_full_circle_before_the_position_is_known_is_an_error_with_its_line` (`G2 I10 F100` first: an error naming line 1 and the axis not known, in each plane and on the 4th axis, the rest read) and `a_full_circle_with_no_centre_word_in_its_plane_is_an_error_with_its_line` (`G2 K5` in G17, `G3 J5` in G18, `G2 I5` in G19: an error naming the line, no step of it; `G2 I5 K5` in G17 read as with its end) (both were left out with no word before; the policy is `centre_only_circle_refused`), `an_r_arc_with_no_end_is_said` (`G2 R10` alone: a warning with its line, no step, the next move from where the tool was) and `a_line_with_no_axis_and_no_centre_is_no_motion` (a `G2` alone, an `F` or `S` line after one, `I` or `R` under G0 or G1 or with a dwell: no step and no warning, as before).

A custom toolpath's arc off the 4th axis: `gcode_in.rs`'s unit test `the_4th_axis_refuses_an_arc_that_swings_off_y_0` (on the 4th axis a G17 half circle from X0 to X10 and a G19 one from Z15 to Z5, by I J K and by R, clockwise and not, a full circle, a helix and an arc of 0.001 mm radius that is one step: each an error `line 2: the arc goes to Y..., off the 4th axis`, no step made of it, the line after read from where the arc started; the same programs read as arcs on a vise; an arc 0.000001 mm or less from Y 0 and the G18 arcs read step for step as on a vise; with Y never given, `an arc before Y is known` as before).

A custom toolpath with a G code that is not read: `gcode_in.rs`'s unit test `nothing_is_read_after_a_code_that_is_not_supported` (G93, G81, G83, G90.1, G53, G28: no step from that line on, one warning that says not simulated; G91.1 read without one), and `tests/fast/custom.rs` (planned up to a G81 with the note, the cycle's later holes not planned as moves; a G93 first line is an error that names it). The usereye section "a custom program's unsupported G code" pastes a program with a G81 into a custom toolpath's form on the plate: its line list says line 9's G81 is not supported and that the program is not read from that line on, once, with the 2 feed moves before it counted and no error.

A machine with other axis words (X reversed, Z named W, A named B): `crates/marcam-core/tests/project/post_axis_map_arcs.rs` posts a bead cut at one A with `arcs` set and A wound to 720: no G18 arc, no literal Z or A word, the unwind in the machine's letters; the Z1 writes the arc and the unwind as before.

Arcs at one A (survey item 26): `crates/marcam-core/tests/rotary/rotary_arcs.rs` on
`tests/fixtures/rotary_arcs/arcs_before_after.marcam` (a turned bar, two beads and a cove; a ball's
rotary finish along X): with `arc_fit` under half the lines, verified clean, and read back by
`gcode_in` the same path (the same length within 0.2 %, every point within 0.01 mm). The usereye
section "arcs at one A" opens it. On the op test part (`tests/survey/op_parts_survey26.rs`, the shared helper `tests/op_parts/mod.rs`): op_sculpt's ball finish run along X over its revolved surface after the rotary roughing, without and with `arc_fit`: both clean, 13,788 lines to 11,152 with 288 arcs, the same time.

G-code operation (survey item 50): `crates/marcam-core/tests/project/gcode_op.rs` on `tests/fixtures/gcodeop/gcode_before_after.marcam`: an `M0` between a pocket and a cut-out in one program, quicker than the two programs it took before; not verbatim, still refused. The usereye section "g-code operation" opens it. On the op test part: `op_parts_survey50.rs` runs `op_block`'s facing and pocket, then its cut-out, as two programs (a stop by hand between them) and as one with a verbatim `M0 (check the pocket)` operation between them: both clean; the stop once, after the pocket's cutting and before the cut-out's, 1851 to 1789 s.

Rotary pocket seam (survey item 17): `crates/marcam-core/tests/rotary/rotary_seam.rs` on
`tests/fixtures/rotary_seam/seam_before_after.marcam` (four pockets round a bar): the seam on the
part is quicker with no more entries of the clearing. The usereye section "rotary seam" opens it. `seam_wide_before_after.marcam`
(5 mm ribs, wider than the tool) is the same project on a wider-rib bar, for review. On the op test part (`tests/survey/op_parts_survey17.rs`, the shared helper `tests/op_parts/mod.rs`): op_impeller's rotary pocket after the roughing, seam at the start and on the part, each clean (gouge check 0.01 mm) and the part no more than 10% slower.

Picked faces by contact (survey item 2): `crates/marcam-core/tests/rotary/picked_contact.rs` on
`tests/fixtures/picked_contact/contact_before_after.marcam` (a bar with a pad, its flat top painted,
tangent 3 mm fillets round it; a ball's rotary finish round the bar): by height the cuts go
0.2 degrees or more past the top's edge (13.40 degrees), by contact they stop within 0.05 of it.
The usereye section "picked by contact" opens it. On the op test part (`tests/survey/op_parts_survey2.rs`, the shared helper `tests/op_parts/mod.rs`): op_sculpt's rotary setup, the along finish on its picked cylinder and the spiral on its picked revolved surface, by height and by contact: all clean; by contact the along finish stays on the cylinder (X -9..0) and cuts nothing into the part (by height 0.0036 mm), each pass from its edge to its edge, stepping over there (249 s either way; it had lifted at both ends of every pass, 885 s); the spiral is the same program either way.

The order pieces are cut in (survey item 7): `crates/marcam-core/tests/rotary/order.rs` (not in `--fast`)
plans rotary deburr and rotary adaptive finishing with `order` nearest and tour and compares the
programs' estimates: the same cuts, clean, the tour never slower; on the studded bar
(`tests/fixtures/studded_bar`, its `.scad` beside it) deburring in a tour takes under two thirds of
the time, and its tour is the same program on every system (pinned by hash).
`nearest_is_as_it_was` checks the default plans the same moves as before. The usereye
section "rotary deburr (4-axis simultaneous)" sets Order to tour: the same edges, clean.
`strategy/order.rs` has its own unit tests. On the op test part `op_impeller`: `tests/survey/op_parts_survey7.rs` deburrs its blades (op5, after the roughing) in the order found and in a tour (both clean; the same cuts and feed length, the rapids under 0.6 of the found order's, in a band).

Flank cutting of ruled walls (survey item 26): `tests/rotary/ruled_flank.rs` on
`tests/fixtures/ruled_blades/ruled_blades_before_after.marcam` (a hub with four blades twisted
10 degrees over 40 mm at X -40..0, on the bar's frame, the stock 0.3 over each face): the waterlines with a 3.175 ball against
`flank` with a 6 mm flat. It measures each blade-face point's distance from the nearest place
the tool's surface reached: the flank program under a tenth of the time, nothing over 0.03 mm
left and nothing cut into; no NC issue for either. `no_rapid_through_the_stock` runs the
app's simulation (`simulate_job`) on both: no rapid through the stock (the first flank build
came down G0 beside each blade, 8 through the 0.3 left on it). The usereye section "flank cut" opens the
project and checks the after setup plans clean. `tests/survey/op_parts_survey26f.rs` runs it on the op test part
`op_impeller` (op4, waterlines with the 2 mm ball against `flank` with the 3.175 flat; the shared
helper `tests/op_parts/mod.rs`): both plan clean (gouge <= 0.01 mm, no NC issue; the first flank
build ran the flat 3.03 mm into the back disc and fed its descents at the cutting feed), the flank
program under a tenth of the lines and 0.3 of the time, warning that it cut 8 walls short at the
disc and cannot follow the blades' twist (mean 0.14 mm left on the faces against 0.013).

Descents fed by the stock (survey item 45): `crates/marcam-core/tests/vise/descents.rs` on
`tests/fixtures/descents/descents_before_after.marcam` (item 38's ridge, roughed, then up and
down its flanks; item 33's pocket, 3.175 then 1 mm ball rows): the same moves, marked descents,
clean NC, quicker (about 45 s; the ridge's roughing is most of it; the project's rotary setups
on item 3's blades are checked by the CLI run in the item's README, not here); `verify.rs`'s
`marked_descents_may_run_at_the_cutting_feed`. The usereye section "descents by stock" opens it. On the op test part `op_impeller`: `tests/survey/op_parts_survey45.rs` runs its wall finishing after its roughing with descents at the plunge feed and fed by the stock (both clean; the same moves, the stock's descents marked, the time saved and the marked runs each in a band).

Skip flats (survey item 29): `crates/marcam-core/tests/vise/skip_flats.rs` on `tests/fixtures/flats/skipflats_before_after.marcam` (a hump and flats; the waterline's flat finish, then a ball's parallel finish): with Skip flats at least a minute quicker, the block the same (mean left within a micron), no gouge. The usereye section "skip flats" opens it.

Coastline links (survey item 47): `crates/marcam-core/tests/vise/coast.rs` on `tests/fixtures/coast/coast_before_after.marcam` (a horseshoe's domed top picked): the after clean, at least 5% quicker, fewer rapids. The usereye section "coastline links" opens it. On the op test part: `op_parts_survey47.rs` runs `op_block`'s dome finish on its picked faces (after its rough3d) with `links` lift and coast: both clean, rapids 186 to 5, 505 to 428 s.

Slot feed (survey item 48): `crates/marcam-core/tests/vise/slot_feed.rs` on `tests/fixtures/slotfeed/slot_before_after.marcam` (a peanut pocket, the plate cut out): the after's full-width passes at 600 and the rest at 1000, no straight plunges, quicker than the code as before at 600 everywhere. The usereye section "slot feed" opens it. On the op test part: `op_parts_survey48.rs` runs `op_block`'s flat-floor pocket (as offset loops) and its cut-out (without tabs) before (F300), matched (F180 everywhere) and after (F300, `slot_feed = 0.6`, the contour in a `spiral`): all clean; after, the full-width passes at 180, the rest at 300, no straight plunge (26 before), 1854 s against matched 1940 s.

Engraving projected onto a curved face (survey item 44): `tests/vise/projected_engrave.rs` on
`tests/fixtures/projected_engrave/projected_engrave_before_after.marcam` (an arch, top radius
60; "MARCAM 44" 0.3 deep with a V-bit): before (below the flat top) under 30 % of the cutting
points are 0.3 +- 0.05 below the arch and over half are in the air; with `project` over 99 %
at 0.3 and none in the air; no NC issue. The usereye section "projected engrave" opens the
project and checks the after setup plans. On the op test part: `op_parts_survey44e.rs` engraves "OK" into `op_block`'s spherical dish (after the facing and the dish's pocket) at the flat top and with `project = true`: both clean; at the top all 92 cutting points are in the air over the dish, projected all 78 are at their level (0.15, then 0.3: the op's step-down) below it.

Trochoidal slots (survey item 18): `crates/marcam-core/tests/vise/trochoidal.rs` on `tests/fixtures/narrow/narrow_before_after.marcam`: both plan clean, the after no slower. The usereye section "trochoidal slots" opens it. On the op test part (`tests/survey/op_parts_survey18.rs`, through the shared helper `tests/op_parts/mod.rs`): `op_block`'s flat-floor pocket, entering on its helix, never has to slot, and with `slots = "trochoidal"` its G-code is the same; the open shoulder round the boss, cleared adaptive without a helix at a 0.25 stepover, slots 707 mm full width, 52 mm in loops (over twice the stepover 822 to 132 mm), 2366 to 2862 s, both clean. After main's quicker straight slotting (12-16): 856 to 54 mm full width, 1226 to 167 mm over twice the stepover, 1694 to 3034 s, so the loops may take up to twice the straight time (was 1.5 times).

Machining features (survey item 44): `tests/project/feature_layer.rs` on
`tests/fixtures/feature_layer/feature_layer_before_after.marcam` (a plate, four holes spotted,
drilled and chamfered; `plate.scad`). The model replaced by `plate_b.stl` (a pocket added
elsewhere): all six operations found again, 12 signature lookups before against 4 after, the
operations' fields the same either way (but their own: the spot drill on the feature stays 1
mm deep). By `plate_c.stl` (a hole gone): three operations in
error each way; after, the feature is re-picked once and all three are derived again, their
depths, pecks and the chamfer's width as they were; the
listing names the feature's three workingsteps. Every fixture project without features saves
with no feature key, the same text twice. `make_fixture` (ignored) writes the project. The
usereye section "feature layer" opens the project in the app and checks the after setup plans. On the op test part `op_block`: `tests/survey/op_parts_survey44s.rs` adopts its 17 operations' picks into 12 features (14 signatures instead of 19; the top face shared by the facing and both engravings, the dome pocket by the three 3D ops, the 5 mm hole by its drill and thread), replaces the model by itself (all found again through their features), and checks the programs the same as the plain replace's, clean, the time in a band.

Corner reliefs (survey item 49): `crates/marcam-core/tests/vise/corner_relief.rs` on `tests/fixtures/corners/corner_before_after.marcam` (a square pocket, an outline with a square notch, a 6 mm flat): before, the tool's edge stays over 1.2 mm from each corner; with dogbones and with T-bones within 0.1 mm of all six; no GOUGE in the plan's notes; the block simulation counts the reliefs apart (no gouge cells), and the cut-out moved 1 mm into the part still gouges. The usereye section "corner reliefs" opens it. On the op test part: `op_parts_survey49.rs` cuts `op_block`'s corner shoulder (after the facing) with `corner_relief` none, dogbone and tbone: all clean (the plan's gouge check leaves the reliefs out); the square corner at (37, 22) keeps 6 mm of the tool's round as set and is cleared with either relief (6 reliefs each, 12 and 30 s more).

## The engine's test binaries

`crates/marcam-core/tests` is six test binaries, not one a file (B2, 2026-12-24: 242 files were 242 binaries, each
linked against the engine by itself). A binary is a folder with a `main.rs` that names every file beside it as a
module (`mod <file>;`), so a test's name is `<file>::<test>`:

| Binary | Its files |
| --- | --- |
| `fast` | what `check.sh --fast` runs (in release): the goldens, export, gouge, collision, simulation and NC checks, one regression test per fixed bug |
| `rotary` | the 4th axis: rotary and indexed operations, the bar, flowline and wall finishing |
| `vise` | 3-axis operations on a vise: pockets, contours, drilling, engraving, 3D roughing and finishing |
| `project` | project files, picks, setups and stock, posts and NC files, the caches, the simulation and the exact stock, time estimates |
| `survey` | the survey items on the op test parts (`op_parts_survey*.rs`) |
| `phase_hook` | `plan_steps.rs` and `work_progress.rs`: the engine's phase hook is set once for the whole process and told by every plan in it, so they have a binary to themselves and run one at a time |

- Run one file's tests with `cargo test -p marcam-core --test <binary> <file>::`, one test with
  `... <file>::<test> --exact`. The filter matches anywhere in a name: `left3d::` also runs `zz_left3d::`.
- A new test file goes in the folder it belongs to, with its `mod` line in that folder's `main.rs`
  (`scripts/check-test-mods.mjs`, in the fast gate, fails on a file with none). In `fast/` only when its failure
  means the engine is broken, and it is quick: that folder is the gate.
- What the files share: `tests/common/mod.rs` (the repository's root), `tests/op_parts/mod.rs`,
  `tests/picked_strip/mod.rs` and `tests/nc_check/mod.rs`; a `main.rs` takes in those its files use (`#[path]`),
  a file says `use crate::op_parts;`.
- The tests of one binary share a process: a test must not set anything process-wide (an environment variable, a
  hook set once). One that has to goes in `phase_hook`, or in a binary of its own (`tests/<name>.rs`, which cargo
  still finds, and `scripts/rust-shard.mjs` deals as a target).
- The test profile keeps only line tables of debug information (`debug = "line-tables-only"` in the workspace's
  `Cargo.toml`): a panic's backtrace still names file and line; a debugger shows no variables (build with
  `--config 'profile.test.debug=true'` for those).
- The full suite's shards deal whole binaries (`MARCAM_RUST_SHARD`, below), and a retry runs the failed test by its
  name in its binary.

## Goldens

`tests/golden/` holds G-code that must not change: the knurled-knob programs cut on a Makera Z1,
the knob's parting, and a LinuxCNC finishing (`tests/rotary/finish.rs`, which also plans an "around" given
only degrees: read as that arc at the largest radius). The CLI, MCP, C, WASM, Python and browser tests compare
**byte for byte**. (One test in `golden.rs` accepts a difference of one unit in the last printed
digit; the 0.2 project test beside it, and the CLI's, do not.) Numbers in a project are read to the last
bit: `tests/project/project_toml.rs`'s `numbers_are_read_as_written`. A project the engine cannot read (a tool entry it does
not know), opened in the page: what is wrong said in red as the CLI says it, nothing offered to plan:
usereye's "a project it cannot read". A new knurl's range runs over the knob's chamfer and
stops at op_turned's shoulder: `wizards`' knob test and `tests/rotary/knurl_front.rs`. A program's NC check is held to its operations' own
plunge feeds, those written as poses too: `tests/rotary/wall_plunge_limit.rs` (a rotary wall finishing alone). A parting picked on a shoulder keeps its start:
`pickables::tests::a_parting_on_a_shoulder_keeps_its_start`. A new rotary pocket starts from what the operations
before it left, in a fraction of the time from the bar: `tests/rotary/rotary_pocket_rest.rs` (op_impeller; its pocket's
`rest` line set to each, whatever the project has). Outside thread milling round a boss comes down where
the block, as the operations before it left it, is open: `tests/vise/thread_boss_room.rs` (op_block's boss on its shoulder). A face is cut over its holes and keeps off what stands
up in it: `tests/project/pickables.rs`'s `facing_cuts_over_holes_and_keeps_off_what_stands_up`.
A contour round an outline whose corners are tighter than the tool keeps a radius off them all the way
round (no loop back into the part): `tests/vise/contour_corners.rs` (inside rounded squares, corners 0.5 to 1.5 mm round, a
3.175 mm cutter).
A contour traces a picked wall: `tests/vise/contour_walls.rs` (the bin of `tests/fixtures/walls`, marcam-fixtures `bin_walls`:
its outer wall, its pocket's wall and both, from the stock's top to each wall's foot a radius off it, no gouge; the band under
its chamfered foot found hung over; an outer wall over the part's whole height, the oval grip block's, is no wall but its
outline, cut out through, the bin's under its base's band a wall, `a_full_height_outer_wall_is_the_outline_a_banded_one_a_wall`; and Mar's Gridfinity bin projects `fixtures-local/gridfinity/wood-gridfinity-bin-2.marcam`,
its outer walls, and `-5.marcam`, its pocket's walls under the stacking lip's ledge, skipped without them); a picked wall's contour spirals down it (`a_picked_walls_contour_spirals_down_it`: never up while cutting, at most a step down a lap, a whole lap at the foot, a ramp in the G-code; off, a lap a level) and `contour_tabs.rs` spirals down to the tabs' top, then steps over them, and usereye's
"walls picked for a contour" (the bin's three walls listed as found before any click, outer first; its outer wall and its pocket's clicked for a contour, planned, no error, Spiral turned on; the one left picked from the found list; Mar's two bins too
when they are there).

The caches that make planning faster must not change a bit of what is planned or checked:
`tests/project/plan_cache.rs` (operations reused), `crates/marcam-wasm/tests/cache_tool_change.rs` (full-30's
stress red: an operation that cut nothing, replayed, keeps the tool change of the one after it), `tests/project/index_cache.rs` (drop-cutter indexes kept: plans and
checks the same with it off, over every example and an indexed knob), `tests/project/check_cache.rs` (the
gouge and holder checks taken up after first, last and no-op edits, holders, tools and the part
changed, the same as from the start), `tests/project/carry_cache.rs` (the setup before a carried stock planned
with the plan cache), and the unit tests beside them (`index_cache`, `check_cache`, `collision`: the
indexes' bins as before; a bar, a block and the 3D bar taken up the same, state for state; the two
passes' 3D confirmations on one bar the same as each on its own, from the start and taken up).
Planning on several cores likewise: `tests/project/threads.rs` plans every example, the rotary finishing
patterns, a too-fine refusal and an adaptive finish on 1, 3 and 7 threads, and with 3 engines in step
(as the browser's workers), and compares toolpaths, gouge
and collision reports bit for bit. In the app, usereye (its own server started with `--isolated`, as
`:8000` is served) has "planning in step across the workers": the page cross-origin isolated, Mar's
impeller (fixtures-local) planned in step (asked for with `?planHelpers=3`: off by default), its sets of answers shared, the same G-code as with
`?testNoStep` (one worker). e2e, stress and the harness serve the page without isolation: one worker,
as an embedder without the headers gets.

**NC files checked as a machine runs them** (Mar, 2026-12-04: the flowline file had no Y word while the
simulation, which plays the toolpath and not the file, was right). `crates/marcam-core/tests/nc_check/`
is a deliberately simple G-code interpreter of its own (not the post's or the verifier's code). It runs a
posted file from an unknown machine position, unknown again after every `M6`, and checks:

- the **replay**: after each move's line (as `post_lines` maps them) the tool is where the planned
  toolpath has it, within the printed digits (rotary moves X, Z, A and Y 0; poses as the tip and tool
  direction in the part's frame; drilling cycles and custom toolpaths as given are not replayed);
- every axis (X Y Z, and A in a program that turns A) written before the first cut after the start and
  each tool change;
- no G1/G2/G3 without the spindle on (M3/M4 with S > 0 since the last M6 or M5) and a positive F; arcs
  in the plane G17, G18 or G19 chose, with that plane's centre words (I J, I K, J K), several moves
  written as one arc all on its circle in that plane (a rotary arc at one A: X and Z in G18);
- every word a letter and a finite number; only the G and M codes marcam writes (metric, absolute);
- comments never nested and closed on their line (LinuxCNC stops on a comment in a comment);
- A turned by a rapid only at the clearance height (the distance from the axis); G92 only for A, at a
  whole turn, at the clearance (or at the start, A not known yet);
- a rotary Makera program ends with A in [0, 360) (the wrap), and every program with M5 then M30;
- X, Y, Z inside the planned toolpath's extents.

`tests/fast/nc_sanity.rs` (in the fast gate, about 12 s) runs it on every example program, each operation
exported by itself (`export::splice`, as the app's NC exports) and the first two together, on all four
built-in machines, numbered and without comments too; it also proves the interpreter and the replay
catch a missing Y, a cut with the spindle off, no feed, a bad number, a low A rapid, a missing M30, G91,
an unwound A, a changed number and a comment in a comment. `rotary_arcs_in_g18_run_as_planned` (survey item 26) runs the
rotary arcs project (`tests/fixtures/rotary_arcs`, its arcs in G18 at one A) the same way, and reads an
arc's centre as X+I, Z+K in G18 and X+I, Y+J in G17 (the Z1 check thread: it had read them as X-Y arcs). `tests/project/nc_sanity_full.rs` (full suite) adds the dome bar, the finned
hub (rotary flowline with a 1 mm ball on both blade sides, adaptive finishing round the bar) and every
`.marcam` bundle in `fixtures-local` (Mar's projects, impeller-13 among them; skipped without them).
It found, on its first run, LinuxCNC's two-line tool change throwing the G-code view one line off and a
rotary flowline that never finished planning.

Every program the examples, the dome test bar and a finned hub (rotary flowline, adaptive finishing round
the bar) post, for the Z1, the Carvera and LinuxCNC, writes X, Y, Z (and A, if it turns A) before its first
cut after the start and after each tool change, from at least the cut's height:
`crates/marcam-core/tests/fast/post_full_position.rs`.
The post round trip (B1): `crates/marcam-core/tests/fast/post_roundtrip.rs` (fast gate, about 8 s in release)
plans the example projects and the small fixtures (probe feature, flip, rest export, rough flats),
posts every program for every bundled machine profile (`crates/marcam-core/profiles/*/*.machine.json`), reads the NC
text back with `gcode_in::read` and compares it with the planned moves (in the machine's frame, after
the work zero and A origin shifts, worked out in the test): every point read (rapids, feeds, an arc's
chords) lies within 0.001 mm and 0.001 degrees of the planned path of the same operation, and every
planned feed end point is reached by a point read, in order (inside a G2/G3 the post folded a run of
moves into: within the operation's fit tolerance twice and the chord's 0.002). Each rotary program is
also posted with a probe zero at A 120 (A compared modulo 360). Over a million points and feed ends in
about 140 programs. A second test proves the matcher finds a dropped line and a point 2 microns off.
What the reader cannot follow is said, not passed over: the `linuxcnc-4axis` profile writes `G93`
(inverse time) in its preamble, where `gcode_in` stops by design (`Program::unread_from`; the test
asserts that it does, naming G93), so that text is read once more with G93 written as G94 (positions do
not depend on F); the `G92 A0` re-zero lines are blanked in the copy read; operations with Y off the axis
(a pose indexed off the bar, a rotary parallel's Y offset) are left out, since the reader's rotary frame
refuses Y and its vise frame A (`knob_indexed`'s indexed hole and `probe_bar`: 2 operations). A machine
with a renamed or flipped axis is left out too (the test lists it; no bundled profile has one). The
dome bar (35 s of planning) is not in it; `nc_sanity_full.rs` posts it.
`crates/marcam-core/tests/project/post_unknown_z3.rs` posts hand-made 3-axis toolpaths: a `Rapid3` across right
after a tool change is written after a Z up to the safe height (never back down to the depth the program was at), a `Line3`
after a stop or a tool change is written after up, across, back down, and a program that writes its
place itself is as it was.
`crates/marcam-core/tests/project/post_unknown_r.rs` is the rotary twin: a `Rapid` across after a stop or a tool change
from a cut radius is written after a Z up to the safe radius, never back down to the cut.

An NC export of some of a program's operations writes in its header only their warnings and the
program's own notes; the whole program, all of them (Mar's impeller-13: the flowline file repeated the
roughing's warnings). `an_export_writes_only_its_operations_warnings` in
`crates/marcam-core/tests/fast/export.rs` (fast gate) exports each operation of every example program that
warns by itself.

A parting's starting depth (`top`) typed under what is left over its groove is where its helix starts,
the tool plunging down to it from over the bar (Mar 2026-12-08: the G-code and the NC export did not
change with it): `a_top_typed_lower_is_where_its_cut_starts` in `crates/marcam-core/tests/rotary/parting.rs`
(fast gate), and usereye's "a parting's starting depth in its NC export" (the knob's cut-off opened, its
export written, its top typed 1.5 mm into the bar with a 3 mm tool: refused (0.9 at most); 0.5 mm: out of sync, written again from the new depth, in sync). The same section checks that each Write says it was made
from the current toolpaths and whether its G-code changed since the last write.

A golden changes only on purpose, with the reason in the commit and the CHANGELOG. The LinuxCNC one
is rewritten with `UPDATE_GOLDEN=1` set on `cargo test -p marcam-core --test rotary finish::`. The knob's are
the programs that were cut, but for the word order of the tool change (`T<n> M6` since 2026-11-30)
and their F words on moves with A (2026-12-12: the Z1's feed mode, `linear_or_arc`, timed on the
machine; the moves are the same; 2026-12-19: F held to the Z1's 4000, so 420 F words in knob_1_profile and 60 in knob_3_parting read F4000 where they read F4192 to F7123; the moves are the same). The generated C header is the same idea: `MARCAM_BLESS=1` on
`cargo test -p marcam-capi`.

Example and fixture parts are written by `cargo run -p marcam-fixtures`; `-- --check` fails when a
committed one differs.

The op test parts, [`tests/fixtures/op_tests/`](../tests/fixtures/op_tests/README.md): four small
OpenSCAD parts (a vise block, a turned bar, a sculpted indexed-then-rotary bar, a small impeller)
whose features between them take every operation but `rotary_turning` and `custom`, each with a
`.marcam` project made in the app by `tests/fixtures/op_tests/build.mjs` (it drives the app as a
person does, over the DevTools protocol, under the PC test lock; `recipes.mjs` says what it does
for each part; a field it types empty it clears, all selected and deleted). Not run by any suite: open a project to see an operation on a part made for it, or
`marcam run` / `marcam simulate` one to see that every operation still plans clean.

Setup tabs (Kiri:Moto set, K8): `crates/marcam-core/tests/vise/setup_tabs.rs` on `kiri_set`: an
outline with the setup's 4 tabs rises onto them at 4 places, one on each side; with its own 2 it
keeps those; stopped above the part's bottom it leaves none and says so (at the vise jaws' top on
a block fitted tight, or higher up; nothing said with no tabs, its own, or cut free); one clicked beside the left wall is
one tab there; an outside contour on the part's outline leaves the 4 (its own 3 win); 3D roughing's
cut-out leaves none and says so; the setup's tabs are saved, and a zero width refused; a point
clicked on the wall's top is moved onto the outline, one far off dropped. With the plan cache, the outline planned
and then the setup's tabs set is planned again with them. Its usereye section
"kiri tabs": the vise setup's Tabs line clicked, Count, Width and Height in its pane, 4 typed (and
a height) on the new outline, stopped at the jaws' top of the block fitted to the bin: none left
and its note on the screen; its Bottom typed down to the part's bottom: the outline planned again
over them, the note gone; a click on the part's side places one, again
removes it.

Drilling's extras (Kiri:Moto set, K7): `crates/marcam-core/tests/vise/drill_extras.rs` on
`kiri_set`'s two holes: mark only spots each in one feed (the peck set or not), quicker; a dwell is
a `Move::Dwell` after each bottom, `G4 P1.5` twice, the estimate 3 s longer; in a canned cycle on
LinuxCNC's post `G82 ... P1.5` (no G4), read by the verifier and the estimate; with pecks, the
moves; a negative mark or dwell is refused. The usereye section "kiri drill" adds Drilling with
the 3 mm drill, picks a hole, sees Mark only and Dwell, marks (fewer points) and dwells (a `G4 P1`
per hole).

Outline (Kiri:Moto set, K1): `crates/marcam-core/tests/vise/outline.rs` on the op test part
`kiri_set` (a project built in code): the outer wall and the pocket's wall in one operation with
no gouge on the drafted wall or the foot fillet; outside only, inside only, through-holes and
pockets left out as asked; ramps in, a wide cut-out further out, tabs at the bottom; and every
rapid down only where the operation has cut (each level a little further out than the one above
it, down over a loop cut above and across), on the roughing rapid test's cells; and every level's
loop whole (no chord into the wall, no GOUGE note) on three stock heights at step-down 0.4, where
a level a hair from a grid row once broke a loop; and on the knob's bar (`examples/knob`) with a
3.175 mm flat given no lengths and no Bottom, `outline_stays_within_the_tools_reach_by_default`:
no holder or shank collision, and a warning that it stopped at Z-3.525 (full-35's SolidCraft
adapter test found 819 holder hits there). The usereye
section "kiri outline" imports `kiri_set.stl`, adds Outline (3-axis) with the 3.175 mm flat,
sees its fields and that it plans clean, then ticks Skip through-holes and sees fewer points.
e2e lists Outline and Trace among a vise setup's 3-axis types, and leaves Outline out of "every
operation type takes picks" (nothing to pick, as `tests/project/pickables.rs` does).

Ring finishing (Kiri:Moto set, K5): `crates/marcam-core/tests/vise/rings.rs`: a rectangle's rings
start at its edge and step in by the stepover, a disk's are round; on `kiri_set` with a 3.175 mm
ball, rings over a square round the dome stay in it, reach its edge and middle, sit on the dome's
top and link at depth (at most 4 lifts); with the pocket's surface picked they stay in the pocket,
clean, in at most 6 lifts (the rows: about 200). The usereye section "kiri rings" adds 3D parallel
finishing with the ball, sees "rings" offered, picks the pocket's surface (rows, clean), sets
rings and sees it planned clean with fewer points.

Pocket areas (Kiri:Moto set, K4): `crates/marcam-core/tests/vise/area.rs`: two flat faces side by side
(each narrower than the tool, refused alone) picked as one area and cleared; at another depth,
two areas in turn; an edge loop picked as an area down to its height; an L-shaped area shrunk and
grown (the walls' lap moves by as much), smoothed (the tool's corner as far from the area's corner
as the rounding puts it), walls only (one lap) and a finish cut (a lap 0.3 mm in from the walls').
The usereye section "kiri area" adds Pocket (3-axis) on `kiri_set`, sees the four new fields,
clicks the bin's top rim, sees it cleared clean, ticks Walls only (fewer points, clean) and types
Expand area -0.3 (clean).

Trace (Kiri:Moto set, K2): `crates/marcam-core/tests/vise/trace.rs` on `kiri_set`: its edges found as
edge chains, open and closed (the sloped chamfer edge, the through-holes' rims); the chamfer edge
picked and followed along its heights (every cut the depth under the edge where it is), then
level from its top; left and right of it at the tool's radius and at an offset; a hole's rim
traced inside (no gouge) and cleared; an open edge refused inside. Unit tests in
`strategy/trace.rs` check the offsets. The usereye section "kiri trace" adds Trace (3-axis), sees
its fields and the prompt to pick, clicks beside the chamfer's sloped edge in the view (where a
click picks that edge, the nearest), sees it followed and planned clean, then sets it left of the
edge. `build.mjs` aims at an edge the same way.

3D roughing's Kiri options (K3): `crates/marcam-core/tests/vise/rough_kiri.rs` on `kiri_set`: the
through-holes roughed as before and left with `omit_through` (zigzag and adaptive); `inside_only`
cuts nothing past the part's foot and takes under half the time; `cut_out` adds a pass round the
outside at the floor plus the stock to leave, against the foot, never inside the bin; all three
with the adaptive clean. The usereye section "kiri rough" adds 3D roughing on the imported bin,
sees the three boxes off and a clean plan, ticks Cut-out pass (more cuts) then Inside the part
only (fewer than at first).

A drill's canned cycle after its own tool change: `crates/marcam-core/tests/project/canned_first.rs`
on `op_block`'s two 3 mm holes, a drill first in its program with `canned` on LinuxCNC's post: two `G81` lines
after the `M6`, and no feed down to the bottom written as well. The usereye section "a drill's canned
cycle after its tool change" opens the same as a project on LinuxCNC and reads its program.

## User-eye checks

`web/tests/usereye.mjs` drives the app only as a person does, and believes only what is on the
screen. **Every new feature needs a check in it before it merges.** Engine tests and `e2e.mjs` set
the project directly, so they can pass while the feature is hidden from a person (it happened).

It is run as `node web/tests/usereye.mjs` (the options below); the file itself only runs the views, in
order, and says the result. The harness is `web/tests/usereye/common.mjs`: the browser and the page,
the options and the shards, `SECTION_S`, `IN_FAST`, `want()`, `check()`, `shot()`, `clean()`, `where()`,
`click()` and the other helpers that read and drive the page, and the parts the sections make (STLs,
zips). The sections are in the views under `web/tests/usereye/`, each a run of them by area, in the order
they run: `core.mjs` (the core path, which every run does), then `placing.mjs`, `toolpaths.mjs`,
`rotary.mjs`, `playback.mjs`, `projects.mjs`, `material-left.mjs`, `sharp.mjs`, `operations.mjs`,
`kiri.mjs`, `features.mjs`, `pockets.mjs`, `finishing.mjs`, `setups.mjs`, `finish-test.mjs`,
`planning.mjs`, `stock-view.mjs`, `walls.mjs`, `handles.mjs`, `files.mjs` and `app.mjs` (`VIEWS` in
`usereye.mjs`). A view is `export default async function (shared)`: it takes the helpers of the views
before it from `shared` (the core path's `settled`, `opened`, `typeInto`, `openMore`, `handlesOn` and
`handlesVisible`; `pockets.mjs`'s `pocketEye`) and returns the ones the views after it use. A new
section goes in the view of its area, where in it it should run; a path from `web/tests` is
`testsDir`, a screenshot taken by hand is numbered by `nextStep()` (both from `common.mjs`).

The app starts with a blank project (Mar, 2027-01-01). A section that works on an example loads it: `appUp()` waits
for the blank start, `knobUp()` for that and then the knob example, `loadExample(read, name)`
(`web/tests/example.mjs`) for any other. The scripts on `harness.startApp` get the knob at each opening unless they
say `{ example: "..." }` or, for the page as it starts, `{ example: null }`; `e2e.mjs` and `stress.mjs` load theirs
themselves. The start itself is checked in e2e (the fast suite too), in `pwa_eye.mjs`, and by the usereye section "the
app starts with a blank project": a fresh load shows what File > New gives, nothing planned or said, a reload with an
example open is blank again, and from there a part imported by File > Import part and an operation added and planned.

"Visible" in it (`VISIBLE`, behind `where()` and `click()`, 2026-12-20) means rendered (`checkVisibility()`:
a field in a shut `<details>` is not) and on the screen: an ancestor under the point counts only when the
element's centre is on the screen, a tall element by the part of it that is. Open a fold by asking its
`<details>` (`.open`) and clicking its summary, never by whether a field in it is "visible".

The path, in a fresh page:

1. Come to it as a person does: a fresh load, New project, or an imported part. Cover each way in
   that the feature can be reached by.
2. Find the feature by its name on screen.
3. See its fields, filled in.
4. Use it.
5. See its result on screen.

Rules:

- Real mouse and key events at the screen coordinates of visible things (`click`, `drag`, `type`,
  `where`), files through the file chooser. No app internals, no state set directly. (A few older
  checks read `window.__marcam`; don't add more.)
- Assert on visible pixels (screenshots) and on what `document.elementFromPoint` says is there, not
  on the app's variables. `clean()` checks there is no dialog, no Generate card, no red error.
- **Never type path coordinates.** They are a hidden Advanced option. Drive operations by picking
  model features, with the defaults.
- Wrap the section in `if (want("its heading"))`, so `--only` finds it (and give it its time in
  `SECTION_S`, `web/tests/usereye/common.mjs`, for the shards).
- A choice of 2 to 4 options is a segmented control (`web/segmented.js`): its `<select>` stays in the
  form, hidden, and stays the field (read and set it by `[name=...]` or id); to see or press it on
  screen, use the control, `[data-seg-for=<name or id>]` and its `button[data-seg-val=...]`.
- A number field is a scrub field (`web/scrub.js`): a press on it does not focus it; the click
  (press and release without moving) does, with the caret where it was clicked. Typing works as
  before once it has the focus. A drag on it changes it with no events until the release. The
  section "scrub fields" drives one by its name on the screen. Its step maths and typed values are
  unit-tested in `web/tests/scrub.test.mjs` (in the fast gate). Plain number boxes under the wheel: the
  section "the wheel over plain number boxes". `--dark` and `--light` run the
  page with the system set to dark or light (neither: as the machine is set).
- The view's two sets of toggles (planning and the simulation): the user-eye section "view
  modes" starts from a fresh browser on the plate and reads the toggles' pressed state as a person
  sees them. It opens and closes the playback, changes a toggle in each mode, and checks that each
  mode comes back as it was left, with nothing planned and the camera still.
- The 3D view's grid: the user-eye section "the view's grid" loads the plate, light and dark, and clicks
  the view cube's Top. The numbers are on a canvas, so it reads them off `#viewGrid` (`data-numbers`: what
  is written and where) and checks them against the screen's pixels: a line at every ten, the jaws' faces
  where the numbers say Y -8 and 48, at two zooms. The real wheel makes the step finer and coarser with
  nothing planned; the work zero is picked on the stock's corner through the grid, whose 0 goes there. The
  maths is unit-tested in `web/tests/viewgrid.test.mjs` (in the fast gate).
- Only the selected operation's toolpath (the corner toggle, O) with the playback closed: the
  user-eye section "only the selected, the playback closed" clicks the plate's operations in the
  tree and the toggle, and counts the cuts drawn per operation in whichever lines are shown (the
  playback's own at rest, or the view's while it steps aside for the operation's picks): Only on,
  the selected one's alone; off, the others' drawn again; nothing planned, the camera still. e2e's "the
  viewer's toggles" checks the fold in both sets of lines; the view without a playback draws one
  program (its tab), so on the knob it checks that everything folds on the first program, which
  does not hold the selected op2, and that op2 alone is kept on its own program (the knurl).
- The stock live in the view: the user-eye section "stock live" works on the plate's Stock. It
  drags the X size as a scrub field and checks that the stock is drawn wider before release, with
  nothing applied or planned, then one edit after. It then drags the X handle in the view
  (`stockHandles.screenOf`) and checks that the field and the stock follow live, then one edit,
  with the camera still.
- The stock handles' snaps: the user-eye section "stock snaps" drags the plate's X stock handle
  with real mouse moves and checks that the size field is a 0.1 mm multiple at every step and the
  readout says it. Then Shift goes down mid-drag (the key, then moves with it held): no jump, the
  size moves in 0.01 mm (a value off the 0.1 grid seen) and less than a fifth as far for the same
  travel, and release makes one edit with the size shown. Run it `--light` and `--dark`. The snap
  maths (`stockDragSize`) is unit-tested in `web/tests/stockgizmo.test.mjs` (in the fast gate).
- The stock's move and turn handles: the user-eye section "stock transform handles" presses the
  plate's Handles > Position, drags the X arrow with real mouse moves (the middle-X field a 0.1 mm
  multiple at every step, the stock's drawn box moved with it live and nothing applied, Shift 0.01 mm
  with no jump, one edit on release with the block moved whole); then a knob made a square bar,
  Handles > Rotation, the ring dragged round (the Turned field whole degrees, the bar's drawn extent
  that of the angle, Shift 0.1 degree, one edit). Run it `--light` and `--dark`. The maths
  (`stockDragPosition`, `stockDragAngle`, `ringAngle`, `unwrap`, `applyStockField` for the Position
  fields, `stockHandleKinds`) is unit-tested in `web/tests/stockgizmo.test.mjs`.
- The stock following its handles: the user-eye section "the stock follows its handles" presses a
  handle, moves and holds it, and checks the stock as it is shown (whichever drawing of it is on the
  screen) has gone by the handle's amount with no call to the engine; then lets go: one plan, the same
  place, and no frame in between with the stock elsewhere or gone; one Undo. On a block, a block with
  Simulated stock on, a stock from a file and a carried piece turned over (moved, turned, and by its
  Part's arrows). Run it `--light` and `--dark`. Where a carried piece goes (`carryPose`, `carryMove`,
  as the engine's `mesh_carry_frame`) is unit-tested in `web/tests/stockgizmo.test.mjs`.

```bash
node web/tests/usereye.mjs                        # all of it (the full suite)
node web/tests/usereye.mjs --fast                 # the core path and IN_FAST's sections (the fast suite)
node web/tests/usereye.mjs --only "rotary wall"   # the core path and that section
node web/tests/usereye.mjs --only "work zero (WCS)"   # a setup's work zero
node web/tests/usereye.mjs --url http://127.0.0.1:8000/web/ --only "rotary wall"   # after a deploy
```

Screenshots go to `web/tests/screenshots/usereye/`. The installable app has its own, with a manifest and
service worker (`web/sw.js`): `node web/tests/pwa.test.mjs` (no browser, in the fast suite: the manifest, its
icons at their sizes, the page's links, `sw.js`'s `SHELL` naming every script, style, font and shader, and
`scripts/serve.py`'s MIME types and release stamp, and its `--cert`/`--key` over TLS with a throwaway certificate) and `node web/tests/pwa_eye.mjs` (full suite: the app
served by `serve.py --isolated`, the worker registered at `/web/` and active, the shell and engine kept in
`marcam-<release>`, the browser's own installability check empty (`Page.getInstallabilityErrors`), no install
button on the page, three.js kept with the shell from this server and nothing kept from any other, the server then stopped and the
app started from the kept copy with its engine running and no page error; and a small git site where a
deploy is seen at the next load at once, the new worker deletes the old cache, and an offline start shows
the new copy). Every other browser test opens its page with `?testNoSW` (`newOpsRun`), so the worker never sits
between a test and the app. OpenSCAD parts have their own:
`node web/tests/scad_eye.mjs` (skips without `web/pkg/openscad`; CI fetches it). It also imports a
.scad with Windows line ends (`tests/fixtures/scad_crlf`, kept CRLF by `.gitattributes`) and an LF copy:
the Variables pane lists every variable before `[Hidden]` in its group, with the comment above it
as its caption and its value as in the file, the same for both (screenshots
`web/tests/screenshots/scad_crlf_light.png`, `scad_crlf_dark.png`, and `_end` ones at its last group); `scad.test.mjs` checks the
line ends OpenSCAD is given. A render landing moves none of the fields (a variable's place on every
frame through one: the Detected line above them stays, greyed, until the new part's is known).

Mar's impeller project (`fixtures-local/impeller-adaptive-finish.marcam`, skipped without it): its
part centred with a picked and a painted operation (usereye's "an odd count centred"; the picks that
follow a part moved: `tests/project/picks_moved.rs`), and its rotary adaptive finish dragged from Best finish to
Fastest, planned at each place with the gouge check within 0.02 mm (usereye's "rotary adaptive finish
across its slider at 0", "at 0.4", "at 0.6" and "at 1", a section each).
Mar's wood bin (`fixtures-local/wood-gridfinity-bin.marcam`, skipped without it): setup 2 takes what
setup 1 left turned over; in light and dark, its stock drawn as setup 1's (see-through, its outline)
and the part seen through it, the Part toggle clicked off and on (usereye's "a flipped setup's stock
see-through"). A carried piece is drawn see-through in "the cut piece carried on" and "the view's
paths and setups" too. Its "live picking" check samples only the points of each picked operation's
new path that a person can see (no part surface between the camera and the point), then wants 40% of
them in the operation's own colour.
An X range typed on rotary adaptive finishing (the finned hub on the 4th axis) stays in the project
and its form after it is planned again, saved and opened again (usereye's "a typed x range on rotary
adaptive finishing sticks"; op test parts, bug 5, not seen again).
Centred, its adaptive finish selected, seen from the front right, Material left turned on from its
button: the page's timers, its frames and the GPU (a pixel read back) never held up over 2 s until the
sharp picture is made (usereye's "the impeller's material left turned on": in a new browser of its
own, as a browser keeps the driver's compile; with the GPU only); as it loads, the GPU held by the
driver's compile of the sharp picture's programs under 6 s at a time; then, once the simulation's
line is in (its warnings come in above the view and make it shorter, a view of another size cast
whole again) and the picture is whole, the view turned with the mouse a little and quickly, then further and slowly: the sharp picture whole again within 2.5 s of
letting go, each time; and no draw of the sharp picture over 0.75 s by the GPU's own clock (a timer query a
draw; 1 s were the ray budget over 100,000), its rays stopped at their budget 3% of the stock at most
(the share printed).
Material left turned on in it as saved, with its key: the simulated stock's deepest gouge at the chosen grid
within 0.02 mm, as the gouge check's, and no fuchsia (overcut) on it (usereye's "the impeller's material
left"; the radial map's gouges confirmed in 3D: `sim.rs`'s `overhang_tests`); centred, its adaptive finish selected: with Material left on
its picked faces never painted over the stock (at rest and held mid-drag), with it off shown.
The knob with Material left on: no fuchsia; a custom toolpath driven 0.5 mm into it round 60 degrees,
planned: fuchsia where it cut (more than 150 pixels, round the cut's place on the screen), still fuchsia
with the colour bar set to 0.3 to 1 mm, and the bar's Overcut swatch (usereye's "an overcut in
fuchsia"). Every Material left check and
screenshot is run with the GPU (`MARCAM_E2E_GPU=1`): in software GL (usereye's default) the sharp
picture is never built and the stock shown is the simulation's own surface.

Material left's Resolution slider (Mar, 2026-12-18; usereye's "material left's resolution slider", in light and in dark): the knob, Material left on from its button: the slider in the colour bar at 100%, dragged left with the mouse (its percent follows, kept, the focus not kept), remembered over a reload, dragged back to 100%, gone with Material left off. With the GPU (`MARCAM_E2E_GPU=1`) also the size the picture is cast at, at each stop; software GL checks the slider alone. `web/tests/matleft_res.mjs` measures the settle per resolution.

Material left on 3-axis vise setups (Mar, 2026-12-16; usereye's "material left in the vise", with the GPU only: `MARCAM_E2E_GPU=1`, software GL never builds the sharp picture): the plate example's block with all its operations, and the flip test part's flipped setup (`tests/fixtures/flip/flip_register_before_after.marcam`, stock carried from the setup before), Material left turned on: the sharp picture whole and still whole 2 s on; the stock's pixels read back (each one's distance to the part, which picks its colour) in the ramp's colours on the machined faces, some at the part, the uncut stock's colour on the rest, none an overcut; on the screen the colours changed from the simulation's and no fuchsia; the flipped setup's carried cuts in its picture and, seen from underneath, the setup before's pocket at the part, its floor with no strips left 0.45 mm or more above it.

Operations paused (an operation added: paused, its pause mark read in the pixels, its setting typed
with no plan made, resumed with one plan of it alone; a planned one paused from its tick, the ones
after it waiting): usereye's "operations paused", in the app as it is. The other browser tests open
the app with `?testNewOpsRun` (an operation added is planned at once, as before new operations
started paused): usereye, e2e, stress and `harness.startApp` add it (`newOpsRun`). An added
operation planned alone at the engine: `tests/project/plan_cache.rs`.

A click while a plan runs (the plate example, each plan holding its worker 20 s longer with
`?testPlanBusyMs`; an edit typed, and while it plans an operation's checkbox clicked off, then a pause
mark clicked: each done in about one plan's time, the plan before stopped, its results never coming
back over the pause): usereye's "a click while a plan runs". The operations a superseded worker
planned, handed to the next one and replayed bit for bit: `tests/project/plan_cache.rs`
(`operations_told_as_kept_...`).

An operation unticked (Mar's impeller-13 from fixtures-local, skipped without it: op2's checkbox
clicked off, the badges looked at every 250 ms: op1 kept, and each operation planned after it fills
its wheel as it goes, none only turning for 15 s): usereye's "an operation unticked: the wheels after
it fill".

An eye with an operation paused (the plate from the top: op4 paused, op5 held behind it, their
toolpaths gone from the view; then op6's eye clicked, its toolpath gone, and back with a click
again): usereye's "an eye with an operation paused".

Saved with its toolpaths (Mar #29: the plate, op4 paused, File > Save as... with "Include
toolpaths" ticked and again unticked; each opened in a fresh page: the first shows every operation
as it was, planned 0 operations, op4 still paused and op5 held, the box ticked; op4 resumed then
plans it and op5; the second plans every operation as before): usereye's "saved with its toolpaths"; then the plain one opened again in the same page (its operations reused by the
planning worker, none planned) and saved with the box ticked: the file holds every planned operation's
toolpaths (Mar's impeller-15 held none). While the first opens (Update automatically on) no
"Opened ... Generate to plan its toolpaths." card nor Generate button shows over the view at any
time (Mar, 2026-12-17: "this banner needs to go").

The part scaled (Mar #30: the plate's dome, its typed pocket, holes and outline left where they are on the stock; Scale in the Part's Handles row: the arrows and rings
gone, the cubes there, 100 % typed and Locked; its X cube dragged out half again, the percent said
as it goes, X only, about its middle, Locked unticked; Ctrl+Z; 200 typed Locked; the middle cube;
Reset to 100%; Position again): usereye's "the part scaled". The engine's side (`scale` after the
axis mapping, before the turn; picks and a work zero picked on the part go with it):
`tests/project/scale.rs`. e2e's and the view monkey's handle drags choose the kind in the Handles row first.

A parting's starting depth dragged (the knob, a parting added: an amber handle and ring at the bar's
surface, top empty; dragged 0.8 mm in (inside the 0.3 x tool diameter plunge limit), the top field, the operation and the G-code's cut start follow;
the depth handle then held under it; dragged back out, the top emptied): usereye's "a parting's
starting depth dragged".

An operation's limits dragged in the view (Mar: X, Y, Z and A limits set with handles, like the
parting's): the knob's rotary finishing selected (its X range's ends, its A range's ends and its tip
radius as handles); X's first end dragged 3 mm, the A range's start 40° round from the top, the
radius 4 mm out, each set in its field under Advanced and in the operation, the camera unmoved; X
typed, the handles follow; a drag from the middle of the view turns the view and moves no limit. The A and X handles double-clicked: the whole turn and the part's ends again. Then the plate's dome (X, Y and floor handles on its box): Y's end dragged
4 mm in, the floor 1.5 mm up; the bore shows only its top's and depth's: usereye's "an operation's
limits dragged in the view".

A facing's handles (Mar: "3axis facing should have handles to set full boundary as well as
depth"): the plate, a Facing (3-axis) added by the tree's Add, its area drawn as a box with X, Y
and depth handles; each dragged with real mouse moves and a 1.2 s pause on the way: the box, the
handle, the field and the readout follow live, nothing applied or planned while held; let go, one
edit and one plan, the facing's passes moved with it in 0.1 mm steps, the camera unmoved. The X end
dragged with Shift held: 0.01 mm steps, about a tenth of the travel. An X handle double-clicked:
the stock's area again. Run `--light` and `--dark`: usereye's "facing handles". The snap rule
(`web/dragsnap.js`) is unit-tested in `web/tests/dragsnap.test.mjs` (in the fast gate); the engine's
area in `crates/marcam-core/tests/vise/boundary_offset.rs` (`facing_x_and_y_ranges_set_the_faced_area`).
The rule for a re-made setup's kept operations (`web/opkeep.js`: untouched defaults re-derive, typed and picked values stay, File in inches scales typed positions and feature lengths, never a cut amount) is unit-tested in `web/tests/opkeep.test.mjs` (in the fast gate) and driven by usereye's "a tuned operation survives a re-made setup" (a Setup details edit, File in inches, Ctrl+Z twice), "a picked pocket through File in inches" and "a re-made setup: typed block coordinates across vise and rotary".

The tool list (Mar, 2026-12-18: remove and drag-reorder tools, T numbers following): the pure edits
(`web/toolorder.js`: `reorderTools`, `removeTool`, `renumber`; operations' `tool` and `rest_tool`,
setups' tool lists and `unindexed` follow) are unit-tested in `web/tests/toolorder.test.mjs` (in
the fast gate). usereye's "tool list": a third tool added from the library, ✕ on a tool an
operation uses refused with the operation named in the list, the first tool dragged to the bottom
with real pointer drags (`Input.setInterceptDrags` + `dispatchDragEvent`): the tools hold the new
numbers and the operations follow, in the project and in the tree; ✕ on an unused tool removes it
with no gap left.

NC exports in another order (Mar, 2026-12-30: "need to have a way to reorder NC exports by drag and
drop"): the pure part (`web/exports.js`: `reorderExports`, `defaultNamed`, `exportStatus`) is unit-tested
in `web/tests/exports.test.mjs` (in the fast gate). usereye's "NC exports dragged into another order"
drags a line with the real mouse (`Input.setInterceptDrags` + `dispatchDragEvent`) on the knob: the drop
line, Escape, the order and the numbers in the names, the file written before untouched and said out of
sync, the operations planned in the new order, Alt+Down, a plan landing while a line is held, a typed name kept, undo and redo,
saved and opened again; then on `tests/fixtures/rest_export` the facing whole while its export is
before the pocket's, and skipping what the pocket cleared after it. The files chosen for the exports (Chrome's file chooser) are in `e2e.mjs`, 8st7.

Export all NC (Mar, 2027-01-01): where the files go, what is left out and why, and the zip (read back by
Python's `zipfile`) are unit-tested in `web/tests/exportall.test.mjs` (in the fast gate). usereye's
"export all NC" opens `tests/fixtures/export_all.marcam.toml` (three setups, two exports of the same
name, one refused, one with a rapid through the stock) and clicks the real buttons: the zip, each file
against what its export's own ⤓ writes, every line in sync, only the setup never shown planned; one
setup's; a paused operation; right after an edit; cancelled. Then into a folder: the page's own private
folder (`navigator.storage.getDirectory`) stands in for the one Chrome's chooser gives, with a file there
that is not its own and a folder that cannot be made.

Packs of NC exports (Mar, 2027-01-01): `web/tests/packs.test.mjs` (in the fast gate) has what each pack is
planned as and its edits, then plans with the engine (`web/pkg`): exports in the operation list's order,
byte for byte the G-code without packs; dragged into another, `tests/fixtures/export_packs.marcam.toml`'s
short tool has its holder in the stock; two packs each with their own crashes; the next setup on the stock
of the pack that carries on; a pocket, a bore, a drilling and a contour set down in a block and in a bar, by
what the files before it in its own pack cut, and not written in a pack alone without that. usereye's "NC export packs" opens that fixture and clicks the real buttons: each
pack shown with its own exports, crash and warnings, all of them exported and one of them, an export moved
in one pack only, a pack copied, named, deleted, undone, saved and opened again.

Rotary flowline's Y extents (Mar, 2026-12-17: "flowline should get definable Y extents using gizmo
handles"): the finned hub on the 4th axis, a rotary flowline on both blade sides selected, its Y
range drawn as two planes across the bar with a handle each past the part's free end; each handle
dragged with real mouse moves and a 1.2 s pause on the way (the handle, planes, field and readout
follow live, nothing planned while held), let go: one plan, the range in 0.1 mm steps, every feed
move's Y in the G-code inside it, still cutting, the camera unmoved; the planes and handles drawn in
the dark scheme too; a handle double-clicked: no limit again, the passes as far as before. usereye's
"flowline y extents". The engine: `crates/marcam-core/tests/rotary/flowline_sides.rs`
(`the_y_range_keeps_every_move_inside`: every pose below the safe radius inside the range, with Face
the walls, a typed offset and per-X Y, gouge-checked and simulated; `a_y_range_wider_than_the_passes_changes_nothing`:
the very same moves, over the axis too, and nothing written without one;
`a_side_out_of_the_y_range_is_left_out`) and `ywindow.rs`'s unit test.

Every operation's limit handles (Mar: each operation has the handles its limits allow): every
example's every operation selected in turn shows a handle for each limit its type has (X: a range, a
thread's From and To, a knurl's body ends, a flank chamfer's corner; Y; A; the floor; the tip's
radius; its top and depth) and none for one it lacks; the knob's knurl's body end dragged 2 mm and
the plate's pocket's depth 1 mm, each in the operation; the knob's turning's A range's start dragged 60°
round, its cuts then only from there to 360 (and before it, its A range field reading 0, 360: a full
turn is left out of the project, and its field stood empty until 2026-12-10): usereye's "every
operation's limit handles".

A bundle from the command line with a stock from a file (Mar, 2026-12-10: `marcam convert --bundle` left
the stock's file out): the plate with its block from a file, bundled by the release CLI (`MARCAM_BIN`, or
`target/release`, built when missing) and opened with File > Open, its stock the file's, drawn, planned
clean: usereye's "a bundle from the command line with a stock from a file".

A stock from a file when the part has no file of its own (its files are given to the engine in the place of the
part's file, and there is none): the knob, its part a profile, with a bar from a file 13 mm in radius: every
operation planned with no gouge, the simulation, the work zero, the rest check and a new operation's defaults
answered, played to the end with the bar's radius behind the
knob, saved and opened again: usereye's "a stock from a file, the part with no file".

The part replaced while the stock is from a file (Replace model on the knob, Import part on the knob and the plate):
the operations that fit kept and planned, the stock where it was, picked features found again on the new part, a stock
turned with a part drawn along another axis said: usereye's "the part replaced, its stock from a file".

Setups with parts of their own, one setup's part changed: the operations on picked features stay as they are, planned,
and those whose feature the new part does not have say so: usereye's "the picks kept, the setups with parts of their
own".

A changed part imported under its old name: the operation whose feature is gone says so, painted faces are to be
painted again, and the part as it was changes nothing; a file in the place of the knob's profile, its knurl picked on
a band: usereye's "a changed part imported under its old name".

Toolpaths drawn as they are planned (a finer stepover typed, its lines in the view while it plans,
its wheel clicked: they stay; resumed: gone): usereye's "toolpaths drawn as they are planned". The
cost of sending them: `node web/tests/zz_stream_timing.mjs <example|project> [N]` (a probe, run by
hand) plans from scratch with and without `stream`. A replan clears the toolpaths and draws them
again (the old ones hidden while it plans, the operations before the edited one drawn again at
once, the edited one's growing, then the new results' and no lines left): usereye's "a replan
draws its toolpaths again".

The simulation cancelled by a click on its progress ring, then the play button pressed (Mar 2026-12-09:
it stayed greyed out, the simulation could not be run again): the playback made again and playing,
the playhead moving: usereye's "play after the simulation is cancelled from its ring" (the plate, its
simulation answered late with `?testSimDelayMs`).

A big project opened and planned in step across the workers (Mar 2026-12-10: the progress wheels
jumped about, operations shown planned before they were): its operations' wheels go on one after
another, its toolpaths drawn as they come, then the results' shown: usereye's "an opened project
plans with its wheels and its lines" (Mar's knob4, a local fixture beside the checkout; skipped
without it; `MARCAM_EYE_OPEN_FILES` and `MARCAM_EYE_OPEN_QS` pick other files and page options).

A toolpath hidden by its eye stays hidden while the project plans again (Mar 2026-12-10: the lines
drawn as planned showed it anyway): the plate, op2 hidden, the dome's stepover typed finer; op2's
lines drawn as planned never shown, op3's eye shut meanwhile hides its lines at once: usereye's
"hidden toolpaths stay hidden while it plans".

Adaptive clearing's grid cells count in the work budget (full-30: the fuzz test's seed 19, a rotary pocket
at a 0.05 mm step-down, ran past its 240 s on Windows before it was refused): that seed in `fuzz.rs`.

A rotary flowline over the blades' sides facing the walls is given the finishing budget (Mar 2026-12-10:
refused as too fine on his impeller): `tests/rotary/flowline_budget.rs` (`op_limit` for each side setting), and
usereye's "flowline facing the walls plans" (a copy of Mar's impeller-15 with that flowline alone,
`impeller-15-face-walls.marcam` in the local fixtures; skipped without it): planned, not refused, Y
varying along the passes with A.

A rotary flowline on a picked face stays on it (2026-12-18): usereye's "flowline stays on the picked
hub" opens `tests/fixtures/picks_strict/impeller_hub.marcam` (the op test impeller's flowline with only
its hub picked) and reads the G-code: planned, only the hub picked, no feed move past X -9.9805 toward
the shoulder (until 2026-12-17 it cut to X -9.9999, rubbing the shoulder at X -10).
usereye's "rotary wall keeps off unpicked walls" opens `tests/fixtures/picks_strict/impeller_wall_hub.marcam`
(its rotary wall finishing, upright over the axis, with only the hub picked): planned, no feed move,
and the warning that the picks have no wall in its X range (until 2026-12-18 all its 1640 poses on
the part were on the unpicked blade walls).

A rotary parallel on a picked band stays on it (2026-12-18): usereye's "rotary parallel stays on the
picks" opens `tests/fixtures/picks_strict/sculpt_parallel.marcam` (op_sculpt's setup 2 op6 alone: a
rotary parallel over X -19 to -10 with only its revolved band picked) and reads the G-code: planned,
only the band picked, and few feed moves at X -10 (the shoulder's end of the range, where the ball's
side stood against the shoulder): 64 now, 414 until 2026-12-18 (the pass ended and plunged there with
the ball against the wall); and over 100 between X -10.15 and -10.02 (157 now, 20 before: the end
ring is cut, held off the wall, not dropped).

Rotary wall finishing with the tool off the axis (a Y offset, or facing the walls) is given the finishing
budget too (2026-12-12: on the full-size test impeller a picked blade side leaning over its floor is
reached only that way, and a 0.3 mm step was refused): `tests/fast/wall_budget.rs`.

Off the axis its shank and holder stay clear of the part (2026-12-13: the holder 5 mm into the blade
beside the picked side on the full-size test impeller): `tests/fast/wall_body.rs`, a fin's side picked and a
tool with an 8 mm shank 2 mm above its ball, upright and facing the walls, checked along each pose's
axis against the part's triangles; and of the stock the operations before left on it (2026-12-13: the
same impeller's 234 shank hits, each in the 0.3 and 0.6 mm its roughings left on the blades), the same
with a roughing before it leaving 0.5 mm: the shank that much clear.

The finish slider of the finishing operations: `tests/rotary/finish_slider.rs` and usereye's "finish slider"
(each operation's slider dragged, its spacing typed, a flat tool; rotary flowline's Lead-in and Pencil lead-in in its More fold: both 0.5, 1 typed stays, 0.1 refused, 0.5 typed back); with a finish profile, usereye's "finish test".
The finish test's chart (which dome and dish got which scallop and feed) from Tools > Finish test chart and
from "Show chart" in its grades: usereye's "bar finish test and its grades".

The retired Rotary finish (the same toolpath as Rotary parallel's "line" and "spiral", its "along" removed 2026-12-19 and the whole operation 2026-12-20) loading as Rotary parallel: `tests/rotary/finish_migration.rs` (the knob's finish files, written as the old form from the new, load as `rotary_parallel` "line" and "spiral" with every field and id, every pattern maps as it should, and they plan the same G-code; the type is not listed but `ops::find`, `ops::defaults` and `ops::check` take it; `starter_finish`), the CLI and MCP tests (not listed, `ops defaults rotary_finish` answers with Rotary parallel's), the wasm test, `web/tests/project.test.mjs`, against G-code from the build before (`tests/golden/knob_4_finish_along.nc` and `knob_5_finish_around.nc`, written by the CLI of 244b80a1 on the old-form files `tests/fixtures/old_knob_finish.*`: the test plans those through the alias and must equal them byte for byte; identical byte for byte on the knob's two finishes, and on the impeller's "fin" as around: see the CHANGELOG), and usereye's "a Rotary finish along in an old project" (`tests/fixtures/old_finish_along.marcam.toml` opened: listed as Rotary parallel, Style Line, its name, output and stepover kept, planned; Add operation has no Rotary finish). The goldens did not change.

**Zip files that lie (2026-12-24).** `cargo test -p marcam-core --lib archive:: project_file::` (in every `cargo test`, so in the fast gate; under a second): crafted archives made by the test's own zip writer with their size fields overwritten. An entry of five bytes that declares 4 GiB, stored or deflated, is an error from `entries` and from `read` (nothing reserved for it; exactly 1 GiB declared is allowed and gives its five bytes); three entries declaring 1 GiB each are over the archive's 2 GiB; 64 MiB of zeros deflated to about 64 KiB with a header that says 5 bytes is an error, not 64 MiB; local-header, packed-size and directory offsets of `0xFFFFFFFF` are errors, not panics; and the same through `read_bundle` for a `.marcam`. 64 bytes that say they are 16 MiB come back holding 64 (`an_entry_holds_what_it_unpacked_not_what_its_header_says`).

**Files someone else wrote, fuzzed (2026-12-24).** `cargo test --release -p marcam-core --test fast reader_fuzz::` (in the fast gate; about 2 s, in a debug build too): seeded fuzzing, with the test's own xorshift generator (no new dependency, the same cases on every run and machine), of the zip reader (`archive.rs`: 30,000 cases, 10,000 more with the directory read from the valid file and the bytes changed since, 5,000 with a directory that points anywhere), `.marcam` bundles (`read_bundle`: 30,000), meshes (`Mesh::from_bytes`: binary and ASCII STL, 3MF, several part files together: 40,000) and G-code (`gcode_in::read`, for a vise and for the 4th axis: 20,000). A quarter of the cases are random bytes (half of those behind the start a reader looks for), the rest are small valid files changed one to four times: bits flipped, cut short, pieces removed, repeated or spliced in from another file, random bytes put in, 2- and 4-byte numbers set to huge values (anywhere, and in the fields after a zip record's `PK`); G-code is also made of words and numbers (`G93`, `G90.1`, a number of 300 digits, `((`, a BOM) and changed as text (a word put in, a number swapped, a line said 50 times). The valid files are a fixture bundle (`tests/fixtures/corners/corner_before_after.marcam`), what `write_bundle` writes, zips the test writes (stored, deflated and one zstd entry), a fixture's binary STL (`deburr3d.stl`), an ASCII STL, a 3MF with components, two made-up programs and 240 lines of the knob's posted program; `the_valid_files_read` checks each still reads whole, so the cases do not all end at the first check. A case fails on a panic, on more than 128 MiB held at once (counted for the reader's thread by the test's allocator; no input is over 64 KiB), on more than 10 s, and the process is ended with the case named after 120 s (a hang). G-code is also read twice to the same program, every warning and error names a line of the program, the steps are in its order, and nothing is read from `unread_from` on (with a warning on that line). Made-up files beside the cases: every entry of every valid zip saying each huge size in turn, a binary STL saying 4 billion triangles, part files saying 4 GiB, and 32 MiB of zeros packed into 32 KiB whose header says 5 bytes (under 1 MiB held). A failing case says its seed and its input in hex, made smaller first when it is a panic (over 400 bytes: written to `target/tmp/reader-fuzz/`); `MARCAM_READER_FUZZ_SEED=<k>` replays case k, `MARCAM_READER_FUZZ_CASES=<n>` runs n of each. It found four faults, each fixed in a commit of its own that turned its test on (they run with the others): a 3MF whose nested components multiplied without bound (451 bytes read to 4 million triangles, 288 MiB; now an error that names the bound, `a_3mf_of_nested_assemblies_is_bounded`, which also reads 2^19 triangles of 20 nested assemblies and refuses 2^22 objects with no triangle; `mesh.rs`'s `a_3mf_of_one_part_many_times_is_read`: a part of 5,000 triangles placed 256 times is read, 257 times is an error); part files nested 10,000 deep (a stack overflow, which ends the process; now an error past 4 levels, read on a 2 MiB stack: `part_files_nested_deep_are_an_error`, which also reads 1 and 4 levels to the file's own mesh); G-code arcs unrolled without bound (5.6 KiB to 2.5 million steps, 384 MiB; now 200,000 steps and 4 a byte at most for the arcs of more than 1 m radius, and 2,000,000 and 8 a byte for the others, the reading ended at the arc that would pass either with a warning: `gcode_arcs_are_bounded`, and `gcode_in`'s `the_steps_of_a_programs_arcs_are_bounded`, which has both bounds and also reads 2,000 full circles of 10 mm and 5,000 helical turns of 30 mm whole). And a bundle whose deflated entries each kept the 16 MiB reserved for them (12 KiB holding 1,920 MiB; what is reserved and not filled is now given back: `a_bundle_holds_what_it_unpacked_not_what_it_reserved`, and `archive`'s `an_entry_holds_what_it_unpacked_not_what_its_header_says`). None is left that is not run.

**The engine after a panic (2026-12-24).** `cargo test -p marcam-wasm --lib a_panic` (the hook keeps `message at file:line:column`, and `fc_panic` hands the same bytes behind their length); `crates/marcam-wasm/js/test.mjs` (in the fast gate: `testPanic` throws `engine panic: ... at ...lib.rs:line:column` with `trap` and the `RuntimeError` as its cause, every later call of that engine throws, an argument that cannot be sent is a `TypeError` and leaves the engine usable, another engine works); and the usereye section "the engine after a panic" (`node web/tests/usereye.mjs --only "the engine after a panic"`): `window.__marcam.callPanic.planAndPost` forces a panic in the next plan, an edit starts it, the red bar names the panic and its `file:line:column`, the status is Failed, the last results stay marked out of date, `window.__marcam.traps` has one entry for the planning worker; the next edit plans on the new engine (new G-code, the bar empty); a call queued behind one that panics is answered by the new worker; and the simulating worker likewise.

**An engine worker that cannot be started (2026-12-29).** The usereye section of that name (`web/tests/usereye/app.mjs`) ends the edit worker (16 s idle), then asks for a plan and, at once, a project check, which goes to a new edit worker whose script is not there, or says that its engine did not load: once or twice, the check is answered by the next worker started; three times, it fails and says why, and a tree drawn meanwhile stays; the next check is answered. Before, a check whose worker had no script was never answered.

**Names with markup (2026-12-24).** The usereye section "names with markup" opens `tests/fixtures/markup_names.marcam.toml` (the warnings bar's pocket, its project, tool, setup, operation and output named with an `<img onerror>` that would set `window.__markup`, a `<b>`, an `&amp;` and a quote that would end an attribute; a second setup with plain names): the output's tab shows the name as its text, then its badge; with the bar unfolded, the playback open and the setup's form open, no element or attribute anywhere on the page was made of a name and nothing ran; the bar's folded boxes are keyed by the whole name; the legend's line and its colour's label carry the name as text; the setup form lists the setup to carry from by its name; and for the plain setup the tab's and the legend line's markup, and the form's machine and material options, are character for character what they were.

**Each part file its own bytes (2026-12-28).** `node web/tests/project.test.mjs` (no browser): the project `[main part, dome.stl setup]`, its main part an STL and an image, after each edit that moves the project's first part file to the dome (the setup form's part set to setup2's, the Part pane's Model "as setup2", "no model", the setup deleted): the page's part follows (`mainPartFollows`), and the part files given the engine and saved (`partFiles`) map `dome.stl` to the dome's bytes, never the main part's; the old main part kept under its own name (a model cut and pasted back in the JSON finds it), saved only while the project names it; a STEP main part's own bytes saved, a setup's own saved as its STL, a STEP main part kept beside the new one saved as its STEP's own bytes (the engine given its STL); Replace model's new file named apart from the other part files (`freePartName`), a STEP beside the main part under an `.stl` name (`replacementName`); a revised part imported after setup 1 took setup 2's part: the main part's bytes read for its file (`partBytesOf`, `isExtra`), the older copy gone (`withMainPart`). The usereye section "each part file its own bytes" (`web/tests/usereye/setups.mjs`) opens a bundle made by the test (a 10 x 10 x 2 block STL as vise1's part, the dome as setup2's), chooses setup2's part in vise1's form, types an edit and undoes it (the part files given the engine again): both setups placed 12 x 12 x 4 by `meshTriangles` (before the fix, 10 x 10 x 2: the block), and a Save read back by `bundleRead` has the dome's bytes as `dome.stl` (before, the block's). `e2e.mjs`'s "each setup its own part" block: setup 1 given setup 2's part (the knob), an edit undone, both placed on the knob, the page's part file the knob's; undone.

**An operation on the stock the ones before left, one of them edited (2027-01-02).** `cargo test -p marcam-core --test fast plan_cache_prior`
(a rotary pocket with Rest, 3D roughing on a carried block, a thread round a boss, a rotary deburr: with the
plan cache as from nothing) and usereye's "a rest pocket after an edited one" (the same in the page).

**A STEP part kept beside another (2026-12-28).** The usereye section "a STEP part kept beside another, saved and opened" (`web/tests/usereye/setups.mjs`; skips without `web/pkg/marcam_step.wasm`) opens a bundle made by the test (`tests/fixtures/step/box_with_hole.step` as `box.step`, vise1's and setup3's part, the dome as setup2's), gives vise1 setup2's part in its form, saves and opens the saved file, then gives vise1 setup3's part (the STEP the first part again), saves and opens again: both saved `box.step` begin `ISO-10303-21` and no red error, the last open's part read as a STEP (on 3490876e the saved `box.step` was its STL and the last open said "box.step: not a STEP file"). `e2e.mjs` does the same after its "each setup its own part" block, then opens the first saved file again, scales setup3's own STEP x2 (`scalePart`), saves and opens it: still twice its size (a scaled setup's own part drops its STEP, `scaledExtra`), and opens the second saved file, scales the STEP first part (vise1's) x2, saves and opens it: still twice its size (`scaledSource`); its next block opens an OpenSCAD first part (its STL with its `.scad` and `.scad.json` beside it, nothing rendered), scales it x2 through `window.__marcam.project.scalePart`, saves and opens it: still twice its size, its design beside it. The usereye section "a STEP part in inches, saved and opened" (`web/tests/usereye/setups.mjs`, skips without `web/pkg/marcam_step.wasm`) clicks the Part pane's File in inches on a STEP first part, saves and opens: still 25.4 times its size. The usereye section "a setup's STEP that can't be read" (`web/tests/usereye/setups.mjs`, skips without `web/pkg/marcam_step.wasm`, 2026-12-29) opens through File > Open a bundle made by the test, the dome as vise1's part and setup2's own `bad.step` a STEP header cut short in its DATA section: the red line, read on the screen, says "Setup 2 (setup2): bad.step can't be read as a STEP file: ..." (on 193efe97 nothing was said); the same bundle with `box_with_hole.step` as `bad.step` shows no red line; setup2's Part line > Replace model... with a STEP that reads clears it, the bad STEP chosen there says it again (the same path as File > Replace model... and a STEP dropped on the page, all `replaceModel`), and another project opened clears it. Each bundle has its own project name, and each open waits for that name in the top bar (a timeout fails the section). `e2e.mjs` opens the two bundles after its STEP block, each under its own project name waited for, and reads the same; `project.test.mjs` unit-tests the message (`stepReadError`, `setupsUsing`, `setupLabel`) and that the STEP module not loaded is marked as the module's failure (`stepModule`, `moduleFailed` in `web/step.js`), which the page does not blame on the file. Opening reads a part file as a STEP by what it holds, not by its name (`openBundle`, `openParsed` in `web/project.js`; `isStep` in `web/step.js` looks at the first 256 bytes as the engine's `mesh::is_step`, unit-tested in `project.test.mjs`).

**The Attach mesh input with no part in the page (2026-12-28).** `node web/tests/project.test.mjs`: with no main part in the page, the hidden legacy Attach mesh input (`#mesh`) puts its file in the first part file a setup uses that the page has no bytes for (`attachedPartName` in `web/project.js`), never a setup's own (`extraMeshes`) nor an unused model's file, else a free name (`.step` for a STEP). `e2e.mjs` (before "the work zero") opens a project without its `part.stl` (vise1's and setup2's), gives vise1 the knob in its form, attaches the dome through `#mesh`: vise1 still placed on the knob (20 x 20 x 21.7) and setup2 on the dome (4 x 12 x 12); before, the dome took `knob.stl`'s place. No usereye section: the input is never shown.

**A relief from an image, its setup's form (2026-12-27).** The usereye section "the plaque's setup form, a relief from an image" (`web/tests/usereye/setups.mjs`) loads the plaque example after the knob: no red error, its Vise setup's form open in its details with the relief's size (79.33 x 59.33 x 3.00 mm), not the knob's Rotary setup form under the page; Top below Z0 typed as 1 applies (the relief placed by the engine 79.33 x 59.33 x 3, its top at Z-1, inside its stock). The plaque loaded straight after the plate (both have a setup `vise1`) shows its own form, not the plate's. The races are driven with the engine's `meshTriangles` held a few seconds (`window.__marcam.callBusy`, see `testCallBusyMs`), so each is hit every time (each step waits until the form is waiting: the plaque's setup in its details, its form held for the relief): while the plate loads (`checkProject` held 3 s a call) the plaque's form is not shown under the page, and a change typed into it once the plate's project is in (its tree still reading it) is not applied: the plate's part and stock stay as loaded (without the form's project check the plaque form's settings land on the plate's `vise1`); the plate loaded while the plaque's relief is made (the knob's form open before) shows the plate's own form, its part and stock as loaded; a bundle made by the test (the plate's dome and the plaque's relief, two setups), opened with the relief held 8 s, shows the dome's form at once (an STL's form never waits for a relief), and the relief's setup clicked and the dome's clicked back before the relief is made leaves the dome's form shown, not out of sight; and in a second bundle (the relief's setup and model first, so the project's first part file is the image) a Top typed for the dome's setup applies (the dome placed 12 x 12 x 4, its top at Z-1; the part's line says `dome.stl: 12.00 x 12.00 x 4.00 mm`, the plaque's after its Top `plaque.png (example): 79.33 x ...`), and the dome's setup given the relief setup's part in its form applies with the image (placed 79.33 x 59.33 x 3, its top at Z-1). `e2e.mjs`'s plaque block checks the plaque's form and no red error.

**A relief from an image: Fit to part, + Add setup, independent, File in inches, Import model (2026-12-28).** The usereye section "a relief from an image: fit, add setup, inches, import" (`web/tests/usereye/setups.mjs`) loads the plaque example (its part `plaque.png`, a relief the engine makes from the image) and drives each action that read the part's file as an STL: Fit to part in its Stock fits the block round the relief (83.33 x 63.33, the relief inside it, as `meshTriangles` places it); + Add setup (3-axis, independent) adds a second setup on the relief, its model with the image's settings, inside its own block; a second setup continuing from the plaque's (written in as an edit, the plaque's operations off so its start is the block, not a cut result slow to make in software GL) made independent (Starts: independent) gets its own block fitted round the relief; File in inches, with a second setup added on the relief (independent, its model a copy of the relief's), makes the relief 2015.07 x 1507.07 x 76.2 mm from the same `plaque.png` (its image 2032 x 1524 mm; the plan of the 2 m relief may say its roughing is set too fine, the one error let by) in both setups (every model of `plaque.png` 2032 wide, as an STL's file written again is for every setup; on f332cf06 setup 2's stayed 80), Ctrl+Z brings back 79.33 x 59.33 x 3 in both and Ctrl+Y 25.4 times bigger again; Import model (the plate's `dome.stl`) answered Cancel adds the dome to the relief as one STL (its triangles the relief's, as `modelTris` reads it, and the dome's; 79.33 x 59.33 by the relief and 4 high by the dome), no image settings left and not left on "Importing ..."; answered OK puts the dome (12 x 12 x 4) in place of the relief, no image settings on its model. No red error after any of them. On 3490876e the Fit to part, + Add setup, independent and File in inches checks failed, and the import checks never got an answer from the page. `e2e.mjs`'s plaque block checks Fit to part (83.33 x 63.33, no red error).

**A relief waited for, the project changed meanwhile (2026-12-29).** The usereye section "a relief waited for, the project changed meanwhile" (`web/tests/usereye/setups.mjs`) loads the plaque, its operations off, with a second setup continuing from it (written in as an edit), selected; the relief made anew (its depth 3.5) with the engine's `meshTriangles` held 12 s (`window.__marcam.callBusy`); Starts set to independent, and while the relief is still being made (the check says so, else it proves nothing) setup 1 renamed as an edit. Both are kept: setup 2's own block fitted round the relief (83.33 x 63.33), Starts on independent, setup 1 renamed; no red error. On 24bb612d the switch was dropped (setup 2 still `from_previous`, the select back on "continues"). `e2e.mjs`'s plaque block makes the same check after its Fit to part.

**A relief typed by hand, in inches (2026-12-29).** The usereye section "a relief typed by hand, in inches" (`web/tests/usereye/setups.mjs`) loads the plaque and types into the project's JSON (its operations off) a second setup on `plaque.png` whose model's image has only its sizes, in another order (`height`, `width`, `depth`, `base`: the engine fills in `invert`, `wrap` and `max_pixels`, so it is the same relief); File in inches in the plaque's Part makes both reliefs 25.4 times bigger (2032 x 1524 x 76.2, base -101.6), the typed one keeping its own four keys; no red error. On af99e062 the typed one stayed 80 wide (the models were matched by their JSON text). The unit test in `web/tests/project.test.mjs` checks `scaleReliefs`: a model typed with only its sizes or its keys in another order is made bigger, with its own keys; another depth, `max_pixels`, `invert` or file is not; `base` left out is 0. `e2e.mjs`'s plaque block types setup 2's image so and checks both models 2032 wide after File in inches (on af99e062 setup 2's stayed 80).

**What the server serves (2026-12-24).** `node web/tests/serve.test.mjs` (no browser, in the fast gate, about 2 s): `scripts/serve.py` on a folder laid out as a checkout, with a `.git/config`, a `.env`, sources, `target/` and `tests/local/` of its own holding the word SECRET: the app, its engine, an example and a fixture answer 200 with `no-cache`; `/.git/config` and 17 other spellings of a dot path (`%2egit`, `/web/../.git/config`, `..%2f`, a backslash, `//`) are 404 on GET and HEAD and never answer with the file; `Cargo.toml`, `crates/`, `scripts/`, `target/`, `tests/local/` and `tests/golden/` are 404; no folder is listed; `/` is a 302 to `/web/`; a folder that is not a checkout gives its files but no dot path and no listing; and this checkout itself answers for the page, a script, the worker, an example and a fixture and not for `.git`, with every `src` and `href` of `index.html` inside `web/`.

**No other server (2026-12-24).** `web/tests/pwa.test.mjs` (fast gate, no browser): the import map names only `./vendor/three-0.160.0/...` files that exist, the build says revision 160 and MIT, its `LICENSE` is there, every `three...` module the app imports is there and imports nothing but `three`, every script under `web/vendor/` is in `sw.js`'s `SHELL`, and no script, style or fetch of `index.html`, `web/*.js`, `web/*.css` or `web/gpu/` names another server or a CDN. The usereye section "the app with every other server blocked" loads the page with the browser's cache off and jsDelivr, unpkg, cdnjs, esm.sh and Skypack blocked (`Network.setBlockedURLs`): the 3D view is up with three.js r160, the example plans, the handles' controls load, three.js and its controls came from `/web/vendor/`, and every request the page made went to its own server.

## Ports

`scripts/serve.py` serves only `web/`, `examples/` and `tests/fixtures/` of a checkout: a browser test that
fetches a file from its server keeps it under one of those (usereye fetches `/tests/fixtures/...`, also from
a deployed server with `--url`).

Test instances never use ports 8000 and 8001: those are Mar's. The suites pick a random free port
(`freePort()` in `web/tests/harness.mjs` never returns those); a server you start by hand uses 8002
or above. Only a post-deploy check goes to `:8000`, or a promotion's to `:8001`, with `--url`.

## 3D left material

The standard check for any operation that cuts to the part: judge it on the part, not on its path.

- `marcam left3d <project>` replays every program through a tri-dexel of the setup's stock (the bar,
  or a stock from a file or carried: only what is inside its solid, `Dexel::carve`) and measures the
  stock's surface to the part's mesh; exit 1 when more than 0.05 mm is left where a tool can reach
  (rotary jobs). A rotary job whose stock is from a file (a flat blank on a fixture, a 4th-axis
  panel) is measured in the part's frame: the tri-dexel starts from that file's solid, not the bar
  round it, and the fixture and the uncut blank outside the part's box are left out (a cut surface
  there still counts: a floor left high over the part's top); `part_frame` and `max_xyz` (X, Y, Z)
  in `--json` (`tests/cli.rs`' `left3d_measures_a_flat_part_on_a_fixture_in_its_own_frame`: a panel
  faced to its top leaves nothing, a floor planted 0.3 mm high is said over the whole top). On a
  block in a vise it simulates the block (`simulate_block_job`, `--h` mm cells)
  and measures it against the part's top: exit 1 when more than 0.05 mm is left anywhere on the part
  (inside corners a ball cannot reach included) or it is cut more than 0.02 mm below it.
- `marcam left3d <project> --faces [--picks <ids>]` (survey item 11) reports face by face: the stock
  left along each point's normal (the tri-dexel), the deepest a ball's centre came nearer than its
  radius (the gouge), the degrees round the axis a tool square to X may lean and reach the point, and
  the triangles left for a rest finish as one painted id; exit 1 when a face has over 0.05 mm left.
- In tests: `cargo test -p marcam-core --test project left3d::` and `--test project zz_left3d::`; the face-by-face report:
  `--test rotary coverage::` (not in `--fast`), on `tests/fixtures/leaning_fins` (its `.scad` beside it): uncut,
  every face left and none gouged; after a rotary finish, the faces under the fins partly out of reach,
  and a flowline on the blade sides picked from the report's rest faces leaves far less on them. On the op test part `op_turned`: `tests/survey/op_parts_survey11.rs` reports face by face after its roughing and after roughing and finish (the same faces, none gouged, no face left more after the finish, its diameters left none, the share over 0.05 mm in a band each time).

- On the 4th axis it counts apart, and does not fail on, what is left where no tool reaches: inside
  corners narrower than the ball, and faces under an overhang (`undercut`, `max_undercut`,
  `undercut_at` in `--json`: "left under an overhang"). These are material LEFT on the part, never a
  cut into it; cuts into the part are the gouge check's (`run`, `simulate`). (2026-12-10: the toolpath
  survey read 0.94 mm of `undercut` under a twisted blade as a gouge; an exact check of the tool against
  the mesh found it never entered the part.)
- In tests: `cargo test -p marcam-core --test project left3d::` and `--test project zz_left3d::`.
- Point vectors (survey item 22): `marcam left3d <project> --vectors`; `cargo test -p marcam-core --test project pvec::` on `tests/fixtures/pvec/vectors_before_after.marcam` (the ridge's adaptive finish and the blades' roughing: nothing below the part, the ridge's inside corners left). CLI only: no usereye section.
- In the app: Material left, coloured over the part. On the op test parts (`tests/survey/op_parts_survey22.rs`, the shared helper `tests/op_parts/mod.rs`): op_block's facing, pocket and adaptive finish and op_turned's rotary roughing and finishing, the vectors agreeing with the gouge check (under 0.02 mm, within 0.01 mm of it) and finding the stock left (op_turned 0.90 mm; op_block 1.96 mm since v6.2, the facing crossing the pockets and bores later ops cut, 0.49 mm before).

- In tests: `cargo test -p marcam-core --test project left3d::`, `--test project zz_left3d::` and `--test project left3d_stock::`
  (a stock from a file 0.3 mm over a finned part, nothing cut: 0.3 left, not the bar's gaps).
- In the app: Material left, coloured over the part.

## Coverage report

`marcam coverage <project> [--setup <id>] [--spacing <mm>] [--tolerance <mm>] [--ball <radius>]
[--window <mm>] [--step <mm>] [--json]` (review item C1; `coverage.rs`) says in one report how well the
finished surface matches the part. It simulates nothing of its own: the stock is the exact one
(`exact::Scene`, what Material left draws), the scallop and the uncut test are Surface finish's, the
distance to the part is `left3d`'s. It writes no file, changes no toolpath and exits 0 whatever it finds (an error only where it cannot measure, below).

**What it does not measure: gouges.** A site whose stock is cut down to the part or below it reads 0 left,
and nothing in the report says how deep the cut went. For gouge depths use the gouge checks: `marcam run`
and `marcam simulate` (which fail on a gouge) or `marcam left3d --faces` (the deepest gouge face by face).
The report says so on a line of its own (`notes` in `--json`). Why: the only reading the report has at a
site is its ray along the site's normal, and a cut-away stretch along that ray is not a depth. A tool's flank
0.01 mm into a wall, within tolerance, takes off a layer down the wall's whole height; a site on the top within
0.01 mm of that edge has its ray run down the layer and would read the wall's height (12 mm on
`tests/fixtures/thin_walls` at `--spacing 0.1`). Rules that ask the faces round the stretch (v3 to v5 of this
report) each read some case wrong (a slot through a block's edge read its width, or a flank overcut read the
wall's height), so the depth was taken out rather than given wrong.

At a site every `--spacing` mm (default 0.5) of the part's surface, each standing for the same area:

- **material left**: one ray down the site's normal from 0.5 mm above it. Above the part: the stock left
  (a ray that starts in stock reads `>=0.500`: that much or more). At or below it, or no stock left along the
  ray though the stock as it came covered the site (cut right through): 0. Max, p95, median and mean; a mean over sites of which some are at `>=0.500` is
  a lower bound and is printed with `>=` too (`mean >=0.220`). **Over tolerance** is the area with more than
  `--tolerance` (default 0.02 mm) left.
- **uncut**: Surface finish's test (the valley under the site has more than 0.1 mm left).
- **scallop**: Surface finish's measure at the cut sites (p50, p95, max, mean), and the area over tolerance.
- **ball cannot fit**: a ball of `--ball` (default: the smallest ball that cuts in the setup) touching the
  part there would be inside the part elsewhere; the over-tolerance area is split by it.
- **the stock as it came never covered**: the part reaches out of the stock there; it has no left. Stock
  that was there and is cut away, right through the part, reads 0 left, not this.

It gives these for the whole part after every operation, by the way the faces look (on the 4th axis
`floor`: out from or in to the axis, `wall_sides`: round it, `along_x`; in a vise `top`, `walls`, `under`:
each face is the class its normal is nearest), and for each operation:

- **after it**: the material left once its last move is made, on its picked faces (else the whole part),
  with the area its own ball cannot fit;
- **pass spacing** (a ball tool): the distance from the ball's centre on one pass to its centre on the pass
  beside it, p5 to max, along the cutting moves within 0.3 mm of touching the part (lead-ins, links in the
  air and a roughing's upper levels are left out). "Beside" is the nearest other stretch of the path that
  runs alongside (within 45 degrees), square to the path and along the surface (each within 30 degrees),
  no further than the ball's radius. A stretch within 0.005 mm of another is the same pass cut again and is
  counted apart, as is the length with no pass beside it. One line for each kind of pass, each measured
  among its own passes only, then one for all of them together:
  - `pass spacing, regular passes`: the operation's passes a stepover apart (a regular pass's neighbour is
    a regular pass). Read the stepover and its evenness off this line;
  - `pass spacing, pencil`: rotary flowline's fillet pencil passes (`fillet_pencil`), along the walls'
    feet. One pass along a foot has no other pencil pass beside it: the line then says so ("no pass of its
    kind beside another") and gives its length, all of it "with no pass within";
  - `pass spacing, edge wrap`: rotary flowline's levels round the blades' ends (`edge_wrap`);
  - `pass spacing, all passes`: every pass, whatever its kind: a pencil pass beside a regular one is its
    neighbour, so this line reads tighter than the regular passes' where they meet.

  The pencil and edge wrap lines are there only where the operation has such passes; an operation without
  them reads the same on its regular and all passes lines. Which moves are which is in the toolpath's own
  data (`Toolpath::passes`, [architecture.md](architecture.md)), not guessed from their shape;
- **the surface it cut last**: the sites whose stock it was the last to cut (the operation the exact view
  colours them by), with the same figures and face classes as the whole part. An operation a later one cuts
  over everywhere has none.

The first setup is measured, or `--setup`'s. `--json` gives everything (`coverage::Report`: areas in mm2,
each spread with `count`, `mean`, `p5`, `p50`, `p95`, `p99`, `max` and `mean_is_lower_bound`, true where some
of the material left's values stop at 0.5 mm, the text's `mean >=`; never for a scallop or a pass spacing)
and up to 10 of the sites with the most left on a cut surface. Each operation is headed by its number in the plan and, from a project, its id and name
there (`op 6 [op5, "Dome"]`: the plan follows the programs, not the tree; `id` and `name` in `--json`). They
are named only where the setup plans as many operations as the report has, each of the same type and tool;
otherwise none is, and the report says why on a line of its own ("operations by their number in the plan
only, not named: ...", `unnamed` in `--json`).

It refuses, before it plans, what it cannot measure, and says why:

- a part that is not a closed solid (an image relief's sheet, a surface: `examples/plaque`): with open edges
  inside and outside cannot be told apart and every figure would be measured from the wrong side. Open
  edges are the ones only one facet uses; taken in groups (ends within 0.02 mm of each other: one gap), the
  gaps' areas over 1% of the surface refuse it. Each gap counts its own area, so a tube open at both ends is
  refused (the two ends' areas, taken together, would cancel); a crack between facets or a T-junction, whose
  two sides run opposite ways, has none and is let by, and an open edge another facet covers (its middle
  within 0.1 mm of a facet that touches neither of its ends: a fin set on a hub, `tests/fixtures/finned_hub.stl`)
  is no gap. What it lets by is said in the report: the open edges taken for cracks and T-junctions, and
  those let by as lying on another facet. The latter includes a one-sided sheet resting on a closed body (a
  heightfield bump on a block's top): it passes as a fin on a hub does, and the body's top under it is
  measured as part surface. The check files each facet under the cells of a grid it reaches into (split
  along its longest edge until a piece spans two cells each way at most), not every cell of its box: a
  closed cylinder 1000 mm long on the slant, 4,097 facets, takes about 0.3 s (it took 20 s and 3 GB). Past
  20 million cells (`OPEN_CHECK_CELLS`) it is not done, and the report says "open-mesh check: not done (mesh
  too large for the check)" and measures the part as if closed;
- a part whose facets do not all face the same way (some turned over against the rest, two facets wound
  alike along an edge, over 5% of the surface): the sites on the turned ones would be measured from inside,
  and it says so, not that the part is open. Under 5% is let by (the finned hubs in `tests/fixtures`, each
  fin's end cap half wound the wrong way: 2%), those sites read from the wrong side. A mesh with every
  facet turned in is measured the other way round, as it is;
- more than 2 million sites (`--spacing` too fine: it names the finest that fits the part) or more than
  4e8 scallop rays a line (`--step` too fine for the window and the sites: it names the finest that fits).

Reading it: the whole-part figures count every face of the part's mesh, so a face this setup is not
meant to cut (the underside in the vise, the end still on the bar) is all uncut and at `>=0.500`. Compare
a change by the operation's own figures, by the face classes, or by the difference between two runs.
A cut that goes below the model's surface, meant (an engraving, a V-carve, a chamfer: `examples/ring`) or
not, reads 0 left, as a surface cut exactly to the part does; the gouge checks tell them apart.

The plate example's dome (`examples/plate/plate.marcam.toml`, a 3.175 mm ball rastered 0.3 mm apart over a
curved top; about 2.5 s with planning):

```
$ marcam coverage examples/plate/plate.marcam.toml
coverage of setup vise1: 1105 sites 0.5 mm apart on 276.4 mm2 of part (0.250 mm2 each), 1.7 s
tolerance 0.02 mm left, uncut over 0.1 mm; left is told apart up to 0.5 mm (a mean with sites at 0.5 mm or more reads >=: at least that); ball radius 1.5875 mm
gouges: not measured here (a site cut down to the part or below it reads 0 left); how deep a cut goes below the part is the gouge check's: `marcam run` and `marcam simulate` (or `marcam left3d --faces`)

whole part, after every operation
  material left   max >=0.500, p95 >=0.500, p50 0.027, mean >=0.220 mm
  over tolerance  138.8 mm2 (50.2%), of it 0.0 mm2 where the ball cannot fit
  uncut           128.3 mm2 (46.4%)
  scallop         p50 0.0066, p95 0.0156, max 0.0552, mean 0.0080 mm over 592 sites; 4.3 mm2 (1.5%) over tolerance
  ball cannot fit 0.0 mm2 (0.0%); the stock as it came never covered 0.0 mm2 (0.0%)

by the way the faces look
  faces        area mm2 left p50      p95      max   over tol     uncut scallop p95
  top              77.5    0.000    0.005    0.007       0.0%      0.0%      0.0097
  walls            85.8    0.004    0.281    0.392      30.0%     17.8%      0.0218
  under           113.1  >=0.500  >=0.500  >=0.500     100.0%    100.0%      0.0000

(op 1 to op 5, the flat tool's: each "the surface it cut last: 0.0 mm2 (0.0%)")

op 6 [op5, "Dome"] raster3d (T3, ball radius 1.5875 mm), program plate_2_dome
  after it, on the part (276.4 mm2): left max >=0.500, p95 >=0.500, p50 0.027, mean >=0.220 mm; over tolerance 138.8 mm2 (50.2%), of it 0.0 mm2 where its ball cannot fit
  pass spacing, regular passes (ball centres): p5 0.300, p50 0.312, p95 0.435, p99 0.790, max 1.531 mm over 1209 mm of passes on the part; 823 mm cut again by another pass, 0 mm with no pass within 1.5875 mm
  pass spacing, all passes (ball centres): p5 0.300, p50 0.312, p95 0.435, p99 0.790, max 1.531 mm over 1209 mm of passes on the part; 823 mm cut again by another pass, 0 mm with no pass within 1.5875 mm
  the surface it cut last: 163.3 mm2 (59.1%)
    material left   max 0.392, p95 0.199, p50 0.001, mean 0.026 mm
    over tolerance  25.8 mm2 (15.8%), of it 0.0 mm2 where the ball cannot fit
    uncut           15.3 mm2 (9.3%)
    scallop         p50 0.0066, p95 0.0156, max 0.0552, mean 0.0080 mm over 592 sites; 4.3 mm2 (2.6%) over tolerance
    faces        area mm2 left p50      p95      max   over tol     uncut scallop p95
    top              77.5    0.000    0.005    0.007       0.0%      0.0%      0.0097
    walls            85.8    0.004    0.281    0.392      30.0%     17.8%      0.0218

most left on a cut surface where the ball fits
  0.392 mm at X 46.14, Y 14.03, Z -4.43
  0.384 mm at X 44.62, Y 14.17, Z -4.48
  0.377 mm at X 45.99, Y 25.96, Z -4.41
  0.367 mm at X 50.41, Y 15.93, Z -4.50
  0.365 mm at X 40.80, Y 22.99, Z -4.49
```

The top is finished (nothing over tolerance; scallop p95 0.0097 mm, where a 0.3 mm stepover on a flat
leaves 0.0071 mm: the dome slopes). The walls' 30% is the foot of the dome, where the raster stops at its
floor (Z -4.5). The underside is the mesh's own base, inside the block. 823 of the 1209 mm of passes are
cut again: the raster's three levels (step down 1.5) each follow the surface they have reached. The knob
(`examples/knob/knob_finish.marcam.toml`, on the 4th axis, about 50 s) is the other public part:

```
$ marcam coverage examples/knob/knob_finish.marcam.toml
whole part, after every operation
  material left   max >=0.500, p95 0.020, p50 0.000, mean >=0.015 mm
  over tolerance  77.8 mm2 (5.1%), of it 0.0 mm2 where the ball cannot fit
  uncut           32.3 mm2 (2.1%)
  scallop         p50 0.0160, p95 0.0239, max 0.1735, mean 0.0152 mm over 5927 sites; 380.3 mm2 (25.1%) over tolerance
  ball cannot fit 174.0 mm2 (11.5%); the stock as it came never covered 0.0 mm2 (0.0%)

by the way the faces look
  faces        area mm2 left p50      p95      max   over tol     uncut scallop p95
  floor           978.8    0.002    0.017    0.150       2.1%      0.4%      0.0235
  along_x         535.3    0.000  >=0.500  >=0.500      10.6%      5.3%      0.1632
...
op 2 [op2] rotary_parallel (T3, ball radius 1.5875 mm), program knob_4_finish_along
  pass spacing, regular passes (ball centres): p5 0.242, p50 0.525, p95 0.602, p99 0.606, max 0.607 mm over 3357 mm of passes on the part; 0 mm cut again by another pass, 42 mm with no pass within 1.5875 mm
  pass spacing, all passes (ball centres): p5 0.242, p50 0.525, p95 0.602, p99 0.606, max 0.607 mm over 3357 mm of passes on the part; 0 mm cut again by another pass, 42 mm with no pass within 1.5875 mm
```

(passes 3 degrees apart: 0.607 mm between ball centres at the body's 10 mm radius, 0.24 mm on the 3 mm stem.)

Mar's parts are run the same way from the local fixtures folder; their numbers are never committed.

- In tests: `coverage.rs`'s own (in `--lib`, so in the fast gate): a ball raster over a flat slab reads its
  stepover as the pass spacing and the analytic scallop, and the report's notes say only that gouges are not
  measured (`a_raster_over_a_flat_reads_its_stepover_scallop`); a second operation 0.1 mm too deep over
  a third of the top reads 0 left there, and the half no pass came to is uncut
  (`a_pass_too_deep_reads_none_left_and_a_half_not_cut_is_uncut`); a pass
  marked a pencil's midway between two of the raster's leaves the regular passes' spacing the stepover,
  halves all passes' beside it and has no pass of its own kind beside it, a comment put into the moves
  after or not (`pass_spacing_is_told_by_the_kind_of_pass`); a slot right through the slab reads 0 left
  from the top and from under, not "the stock never covered" (`a_slot_right_through_the_part_is_cut_not_no_stock`);
  a ball's shank 0.01 and 0.05 mm into a 10 mm wall (the top's, wall's and underside's sites over the
  overcut read 0, never the wall's height), a slot 6 mm deep through a block's edge and a thin rib cut away
  all read 0 left, no figure below 0 (`cuts_below_the_part_read_none_left_not_a_depth`,
  `a_thin_rib_cut_away_reads_none_left`); an open mesh, a spacing and a step too fine are
  refused with the reason (`an_open_mesh_and_too_many_sites_are_refused`); a box open at both ends is
  refused as open, its top turned over as facets that do not all face the same way, one facet of a side
  turned is let by, a box turned inside out is measured, a T-junction and a crack all along a seam are let by,
  a one-sided sheet resting on the top is let by as covered, each said in the notes, and past its most cells
  the open-mesh check is not done (`open_ends_and_turned_facets_are_told_apart`); a mean with sites at 0.5 mm
  is marked a lower bound
  (`a_mean_at_the_cap_is_a_lower_bound`); the operations are named from the project only where they match
  it, else the report says why (`operations_are_named_only_where_they_match_the_project`); the face
  classes; the ball's fit.
- `cargo test -p marcam-core --test fast coverage_meshes::` (in the fast gate): every mesh of the examples
  and `tests/fixtures` is one coverage measures (closed, its facets all one way) but
  `rough_flats/pocket_block.stl`, whose pocket's walls face in (8% of it, refused for that), and so is every mesh of
  Mar's projects, impeller-13 among them, when the local fixtures folder has them;
  `the_open_mesh_check_of_a_long_slanted_cylinder_is_quick`: a closed cylinder 1000 mm long along
  (1, 1, 1) with a T-junction (4,097 facets) is checked in about 0.3 s (the test allows 5 s, for the gate running every test at once; 20 s and 3 GB before), the T-junction let by and said.
- `flowline_sides.rs`'s `the_pencil_and_wrap_moves_are_told_apart` (not in the fast gate): rotary
  flowline with the fillet pencil, the edge wrap, or both has those moves and no others in
  `Toolpath::passes`, the moves of neither kind as many as with both off, none of the planner's marker
  comments left in the path, and no `passes` in the toolpath's JSON (read back where a JSON has it).
- `cargo test -p marcam-cli --test cli coverage` (in the fast gate, about 7 s):
  `coverage_reports_the_plate_examples_dome` runs the command on the plate example, `--json` and text;
  `coverage_refuses_an_open_mesh_and_too_fine_a_spacing` (the plaque's relief, `--spacing 0.001`,
  `--step 1e-9`, `--spacing inf`: an error and the reason, nothing printed);
  `coverage_leaves_gouges_to_the_gouge_checks` (the ring's engraving and V-carve: no gouge figure, the line
  that points to the gouge checks).

## Surface finish

- `marcam surface-finish <project> [--picks <ids>] [--spacing] [--window] [--step] [--json]` measures
  the scallop the toolpaths leave on the exact simulated stock (`surface_finish.rs`): the spread over
  the legend's bins, percentiles, an Ra estimate, uncut and overcut sites. Informational: it never
  fails a job.
- In tests: `cargo test -p marcam-core --test project surface_finish::`: a ball-nose raster over a flat and a
  rotary raster round a cylinder each within 5% of the analytic scallop (`ball_scallop_flat`,
  `ball_scallop_cylinder`), a finished flat beside stock left at 0.3 mm (the step is not a scallop:
  the cut side, to the step, reads the analytic cusp; the rest side is uncut), a coarse cusp over
  0.1 mm (ball 1.5, stepover 1.6: 0.231) still measured, and stock never cut is uncut, not rough. In `surface_finish.rs`'s own tests: a 0.25 mm rib 0.3 mm wide on
  scallops of 5, 3, 1.5 and 1 um, on a flat floor and on a floor with 1 um of noise
  (`a_narrow_ridge_is_not_spread_over_its_neighbours`) reads the floor's own height (under 0.002 mm), valleys
  and the site 0.6 mm from it included, and 0.25 mm on it; a uniform 5 um field reads 0.005 at every site
  (`a_uniform_field_reads_its_cusp_everywhere`); a flat shelf at the top of a step down with a rib across it, and a flat floor between two ribs, read under 0.001 (`a_flat_shelf_or_channel_does_not_read_the_rib_across_it`); a step and a slope have no prominence.
- `cargo test -p marcam-core --test project surface_finish::` also has `rest_material_beside_a_thin_fin_is_uncut_not_a_cusp` (a
  thin fin 1.5 mm tall, rest material 0.1 mm from its wall with cut valleys either side: both sites uncut, not a 0.30 mm
  cusp), and `surface_finish.rs` has `a_valley_beside_a_wall_reads_the_open_sides_hill_however_short_the_walled_side`.
- An open relief (a surface, not a solid) is measured from the side the tool comes from: `cargo test -p marcam-core
  --test vise the_plaques_open_relief` (`examples/plaque`, its heights below Z0: over 90% of the sites measured, the median
  scallop under 0.02 mm, an overcut only within 1.5 mm of its open edges) and `--test vise a_cut_into_the_plaques_open_relief`
  (a cut 0.5 mm into it is a gouge in the block's simulation, `simulate_block_job`); `left3d.rs`'s
  `an_open_relief_faces_out_by_its_setup` (`left3d::out_sign`: in a vise's block by the volume under the faces, a relief up
  or down at Z -4, 0 and 6; round the rotary axis by the volume about it, a patch of a bar facing out from the top round
  to under the axis; a closed box turned and not, by both). Material left, Surface finish, `surface-finish`, `left3d`,
  coverage, the rest check and the gouge checks' 3D confirmation (`sim::Confirm`) take that sign. The rotary's wiring:
  `--test vise an_open_patch_under_the_axis` (an open patch of a bar under the axis on a rotary job: a ball cut 0.5 mm into
  it at A 180 a gouge in `simulate_job`, `out_sign_for` +1, `left_in_3d`'s reported volume positive; it fails with
  `Confirm::new(m, true)` in `sim.rs` or with the block rule in `out_sign_for`). In the app: usereye's "an open relief in
  the vise" (GPU only, as "material left in the vise"; the plaque loaded, Material left on: the exact view's part sign +1
  and, read back from the cast's buffer, no overcut pixel more than 2 mm in from the relief's open edges; Surface finish
  on: the legend not waiting, and the finish picture read back measured, mostly 0.02 mm or less, little uncut), and
  e2e's plaque block (the engine's `exactJob` part sign +1, no pixels).
- `node web/tests/finish_pack.mjs` (no browser): the part's normal packed in the cast's normal texture (exact, within 8
  degrees, never code 0, the operation kept) and the finish pass's rule for a pixel whose nearest part is another face.
- `web/tests/finish_perf.mjs` (a probe, GPU, inside the PC lock): per part and mode the toggle's hold,
  frame times while orbiting, zooming and panning (frames over 100 ms counted), the scene's GPU time at rest
  (Finish against Material left: the quad's colouring must cost about the same), the finish pass's
  longest batch of tiles (`ex.fin.longestMs`, a bound on any one draw of it) and its time to make the
  picture, and the glitches (a legend gone, a quad that flickers); `--size WxH [--dpr N]` sets the view's size
  (the resize round trips at its end return to it). `finish_debug.mjs` ports the pass's walk to JS over a
  read-back cast and compares it, pixel for pixel, with the pass's own picture (`vs`, `finHist`), and says
  what the read-back held (`glErr`, `onPart`). The finish pass's batch time is the greater of the timer's and
  the fence's less a frame (`longestMs`; each clock's own longest as `longestTimerMs`, `longestFenceMs`): on the
  RTX 5080 the timer read 6 to 12 us for batches of 11 to 27 tiles, which is not believed.
- In the app: the Surface finish toggle; usereye's "the surface finish view" (with the GPU:
  `MARCAM_E2E_GPU=1 node web/tests/usereye.mjs --only "the surface finish view"`) turns it on by its
  button on the knob and on Mar's impeller (`fixtures-local/impeller-adaptive-finish.marcam`, when
  there), and sees the legend, Material left off, the stock in the legend's colours, Material left
  colouring it differently (in RGB or in hue: a well finished stock is blue in both), the finish pass's
  longest batch of tiles measured and under 50 ms, no main-thread task over 200 ms from the first
  toggle on (the pass's program is built ahead), no frame over 100 ms (two allowed, none past 400)
  while the view is orbited with it on, the finish picture made again where the view rests with the
  legend not waiting, on the knob an op edit with Finish on (the legend must be seen waiting while the
  new plan's picture is made, then not: it guards the legend's waiting state across a replan, which makes
  a new exact stock with no finish picture; it does not itself reach the cut key, which no edit moves
  while the picture stands, so that guard, and the carried-over picture of mode 2, are for the GPU
  run to look at in the screenshots), and the legend gone when it is turned off.

Alongside it: the verifier with 0 issues, no gouge, no rapid through stock, no shank or holder hit,
no overloaded move.

## GPU and WebGL

- `e2e`, `usereye`, `stress`, `viewmonkey`, `simfuzz`, `same_plan`, `scad_eye` and `step`
  run in software GL by default (on chug, on Windows and on CI). `MARCAM_E2E_GPU=1` puts them on the GPU.
- In software GL the app draws the simulated stock as tiles, not the sharp view. Checks of the
  sharp view, of frame times and of WebGPU need a **real GPU: chug's (or the PC's)**. Cloud containers and CI
  have none.
- `perf.mjs`, the `exact_*` scripts and the rest take the machine-wide lock of
  `web/tests/gpu_guard.mjs`: one GPU test at a time, and a driver reset (event 153) ends it with
  exit 86, which stops `check.sh`. The guard is there because resets bluescreened the PC; don't
  bypass it. A native command goes through it as
  `node scripts/gpu-run.mjs cargo test -p marcam-gpu -- --test-threads=1`, and a script that starts
  its own browser must use it.
- On Linux (chug) the same lock holds, without the watch for resets. The GPUs there are shared with
  llm-servers, whose models stay in their memory: a llama.cpp router on the RTX 3080 Ti, Basalt on the RTX 5080
  (2026-12-25). Their addresses are `MARCAM_LLM_URL`, else `~/.config/marcam/llm-url`, one to a line (or between
  commas), each with its GPU by nvidia-smi's index, as chug's file has them:
  ```
  http://omdp18.home:8082 gpu=0
  http://omdp18.home:8081 gpu=1
  ```
  One address alone, with no `gpu=`, works as it always did and counts for every test; with neither, no server is
  looked for. One on another GPU than the test's (`MARCAM_GPU_INDEX`) is not waited for and never keeps a test from
  being judged; what it generated meanwhile is said. Which
  GPU that is, is looked up at each start (`web/tests/browser_gpu.mjs`): Chrome chooses by itself and not always the
  same one (on chug the 3080 Ti early in December 2026, the 5080 on the 28th), so a browser with the tests' flags is
  opened for a moment, WebGL asked which card it draws on, and that card found in nvidia-smi by its device number. `MARCAM_GPU_INDEX` says it
  instead, and nothing is looked up; it does not choose one. A native command (`gpu-run.mjs cargo ...`) is not looked
  up: GPU 0, or `MARCAM_GPU_INDEX`. A router's `/slots` is asked for its loaded models only, with
  `autoload=false`: the tests never load or unload a model.
- Before a GPU test starts (`web/tests/llm_share.mjs`): at least 1 GB of memory must be free on that GPU, or it stops and
  says so, with the GPU's number (either card can be short with its usual model loaded: 0.2 GB free on the 3080 Ti
  and 0.8 to 1.3 GB on the 5080 on 2026-12-29; the model on that card must then be unloaded by hand, when idle, and
  loaded back after); then it waits until the server's `/slots` page has shown it idle for 5 s, 10
  minutes at most, and then runs beside it.
- Browsers left by earlier tests are closed first, on Linux (`web/tests/test_browsers.mjs`), before any browser suite,
  software GL too: a suite killed outright (SIGKILL) can't close its browser, which then keeps its GPU memory (one held
  428 MiB of the 5080 for over 7 hours). Closed is only a headless browser on a debugging port (or the GPU lookup's own), its profile a
  `marcam-*` folder in the temp folder, whose test is gone (its parent is init or systemd): never a person's browser,
  nor one of a test still running, in whatever checkout. So a browser meant to outlive the script that opened it needs a
  profile of another name. A suite ended by SIGTERM, SIGINT or SIGHUP closes its own. `node
  web/tests/test_browsers.test.mjs` checks this with a stand-in browser.
- The server does not wait for the tests, so it is watched while one runs. One that can't be read is never taken
  for an idle one: the test says so and runs, and a broken frame budget in it is no more judged than beside a busy
  one (exit 87 at once if it still does not answer). What goes wrong otherwise in such a run, a picture never whole,
  a page that threw, is a failure all the same. `perf.mjs` and
  `post_orbit_frames.mjs` don't judge a broken frame budget when it generated (or could not be read) during the run: they run again,
  twice at most, then say `NOT MEASURED` and exit 87. `check.sh` lists those apart and exits 87 when nothing
  else failed: neither a pass nor a failure. A budget kept beside it counts as a pass. The other probes only
  print their times and don't look: compare theirs only from an idle server. `node web/tests/llm_share.test.mjs`
  checks all this against stand-in servers.
- The playback's snapshots no longer wait behind the exact picture's mesh calls (any call in a `mesh<n>` worker): they did, and took 62.5 s with the exact picture on against 4.0 s off in a real window (2026-12-23); on chug headless `perf.mjs` they now build in about 5 s. usereye's "the playback in 3D" checks what they wait behind (`machining.warmBlockers`).
- Frame budgets on chug (`perf.mjs --gate`, the llm-server idle). Headless Chrome there composites by reading the canvas
  back (`GLES2::ReadPixels`, then `CommandBufferHelper::Finish`, in the frame's commit), so a GPU draw that runs long shows
  as a main-thread task of 100 to 270 ms that holds no JavaScript. Found for the snapshots check (the knob's playback
  with its stock open, the view orbiting): `window.__marcam.noExact = true` gives 0 long tasks and the snapshots in 4 s,
  the exact picture's ray-march draws (`gpu/exact.js`, its fenced batches, "one ray can hold the GPU a fifth of a second")
  being the cause; the chunk meshes are not (`noExactMesh` alone leaves ~5 long tasks a second, and merging the chunks into
  a third of the draw calls changed nothing). With `noExact = true` the whole `perf.mjs --gate` passes (the plate at x1000 and the replan too), so all the remaining failures have this one cause. A CPU profile (CDP
  `Profiler`, 100 us) shows such a task as one "(program)" stretch; a trace (`Tracing.start`, categories `toplevel`,
  `devtools.timeline`, `gpu`, `cc`) shows what it waits for. A task that does hold JavaScript (the playback's first frame:
  the kept mesh made and uploaded whole, fixed in v12.0.8) is the page's own.

## Environment variables

| Variable | Meaning |
| --- | --- |
| `MARCAM_E2E_GPU=1` | browser suites on the GPU (default: software GL) |
| `MARCAM_E2E_SOFTWARE_GL=1` | a suite in software GL (the suites above set it) |
| `MARCAM_PERF_SLACK=<n>` | loosens time limits on slow machines |
| `MARCAM_LLM_URL=<address> [gpu=<n>], ...` | the llm-servers the GPUs are shared with, on Linux, each with its GPU (`off`: none) |
| `MARCAM_LLM_WAIT_S`, `MARCAM_LLM_IDLE_S` | how long a GPU test waits for it (600), how long it must have been idle (5) |
| `MARCAM_GPU_FREE_MB`, `MARCAM_GPU_INDEX` | the free GPU memory a test asks for (1024), on which GPU (not set: the one the test browser draws on, looked up) |
| `MARCAM_FIXTURES_LOCAL=<folder>` | local-only parts (default: `fixtures-local` beside the checkout) |
| `MARCAM_FUZZ_CASES`, `MARCAM_FUZZ_SEED` | more fuzz cases, or one replayed (`crates/marcam-wasm/tests/fuzz.rs`) |
| `MARCAM_READER_FUZZ_CASES`, `MARCAM_READER_FUZZ_SEED` | more cases of the file readers' fuzzing, or one replayed (`crates/marcam-core/tests/fast/reader_fuzz.rs`) |
| `MARCAM_THREADS` | native simulation threads |
| `MARCAM_BIN` | the command line `same_plan.mjs` runs |
| `MARCAM_STRESS_TRACE` | a trace from `stress.mjs` |
| `MARCAM_USEREYE_SHARD=k/n` | the k-th of n runs of `usereye.mjs`: the core path in each, its sections dealt by their times on GitHub, Ubuntu and Windows (`SECTION_S` in `web/tests/usereye/common.mjs`, from full-20: the longest first, each to the run where the larger of its two loads, against their averages, stays smallest; the first run also does what comes before the sections). In full-20 terms: Ubuntu about 27 min of sections a run at most, Windows under about 63 min a job |
| `MARCAM_RUST_SHARD=k/n` | the engine part's Rust tests in n jobs (`scripts/rust-shard.mjs`; `--list` says what shard k runs): shard 1 runs the engine part's other steps (format, lints, GPU, SolidCraft, C ABI, ...) and the tests of `marcam-cli`, `marcam-fixtures`, `marcam-capi` and `marcam-core`'s unit and doc tests; shards 2..n only `marcam-core`'s integration tests and `marcam-wasm`, dealt by the seconds in the script (per test target, `marcam-core`'s being its six binaries, [The engine's test binaries](#the-engines-test-binaries); the longest first, each to the shard with the least so far; a target not listed counts 30 s). Every test target runs in exactly one shard, with its times and its one retry as in `cargo-test-timed.mjs` |
| `MARCAM_STRESS_SHARD=k/n` | the k-th of n runs of `stress.mjs`: its scenarios and seeds dealt by their cost (the longest first, each to the run with the least so far), so the heavy "every example" and imported-STL scenarios spread evenly |
| `MARCAM_PREBUILT=1` | `check.sh` uses the engine and release command line already built (CI's build job), checking them |
| `MARCAM_NO_RETRY=1` | no automatic retry (the fast suite sets it) |

## Reporting

- State only what was read from logs: the command, its result line, the failing check's text.
- A skip is reported as a skip, not a pass.
- While fixing, rerun only what failed; run the whole gate once at the end.

`web/tests/matleft_stragglers.mjs` (real GPU, not in the fast gate): Material left's settle after a turn with the CPU tail off (`exactCpuTail = false`; it is on by default) and on (docs/gpu.md), round-robin; every pixel of the settled picture compared (colour, point in mm, normal in degrees, stock or nothing; the pure GPU against itself as the noise floor); one more turn with the live rays and batch times per resume round. `--assert` checks the allowances (impeller-13, 1,200 live: t over 1 um on 0 px, operation colour 40 px, normals over 1 degree 20 px; the pure GPU's own points, operations and normals the same run to run), that the hand-off ran (an answer of its written into the picture), and exits 87 when the llm-server generated during the run (`--pictures-only`: only the pictures are judged, not the times, so it does not); `--dump pic.json` saves the first pure-GPU picture's points and normals and `--against pic.json` compares them with another build's (main's, served with `--root <checkout>`, `MARCAM_STALE_PKG_OK=1`): with the flag off the picture is as main's, t and operations the same, normals within 0.1 degree (the ramp colours differ run to run on the GPU itself, so exact bytes cannot be asked). Real GPU, `MARCAM_E2E_GPU=1`. on chug wrap in `bash ~/ClaudeCode/pc-test-lock/pc-test-lock.sh <holder> -- <command>`, one hold; chug's GPUs are shared with the llm-server (omdp18:8080): look at its `/slots` (every slot `is_processing` false, `id_task` unchanged) before and after each timed run. `cargo run --release -p marcam-core --example exact_stragglers -- <project> [--w 966 --h 496] [--k 300] [--dump dir]` times the rays with most work one at a time on the CPU (sum, worst, wall on 1/4/8 workers) and dumps a scene for the WASM timing.
`web/tests/post_orbit_frames.mjs` (real GPU, `MARCAM_E2E_GPU=1`, pc-test-lock): Material left on, an orbit of 120 frames, then every frame's interval until the picture is whole: p50/p95/worst and the settle; `--assert 300` (main is 450 to 770 ms, the fix 140 to 290 on the knob at 2560x1440) fails on a frame over 100 ms after the orbit; `--size 2560x1440`. Resume batches are sized to about 40 ms of GPU time (docs/gpu.md). `--orbits <n>` makes the orbit n times in the one page (the first is the first after the page's load) and writes each one's settle, the CPU hand-off's log lines and the mesh's hold under `orbits`.

## History of the fast suite

What the fast suite's checks were added for, moved here from the fast suite's list (2026-12-24). Each is a regression test for a bug that once got through; the dates are when it was fixed.

- format and clippy;
- the engine's unit tests, goldens, export, gouge, collision and simulation tests, 3D
  roughing's rapids, rest roughing (`rest.rs`, 2 s: v1.1.12's change to its hops slipped past
  the gate without it), and rotary adaptive finishing off a boss's edge (`studded_bar.rs`, 3 s: on
  `tests/fixtures/studded_bar.py`'s bar, made from the toolpath survey's item 7, a 2 mm ball ran
  0.15 mm under an edge until 2026-12-10), and an adaptive pocket's wall laps round a corner of the part
  standing into it (`pocket_corner_clear.rs`, under a second), and a rotary pocket down to a
  faceted groove floor whole step-downs and half a step under the stock (`rotary_pocket_floor.rs`,
  v4.8.8 left the survey's seam groove floor a whole step high, the version before it half
  a step where the stock was not whole steps over it; and out to its walls, 15 s: until 2026-12-12
  a strip of each wall 0.4 to 0.5 mm wide was left the groove's whole depth), and rotary wall finishing on one picked wall
  (`rotary_wall_picked.rs`, 3 s: until 2026-12-12 its picks were dropped and every wall cut) and
  rotary deburring of one picked fin (`rotary_deburr_picked.rs`, under a second: the same) and a
  rotary pocket of one picked channel (`rotary_pocket_picked.rs`, under a second: the same), and a replaced model keeping what
  the person typed (`replace_keep.rs`, under a second: `tests/fixtures/replace_keep/`, the
  survey's item 44 plate; a spot drill's typed 1 mm depth became the holes' 10.5 until
  2026-12-11), and custom toolpaths (`custom.rs`, under a second: until 2026-12-12 a verbatim
  one's moves were all on its last line), Import NC (`import_nc.rs`, under a second: a program
  with T1 and T4 on the plate, whose tools are 1, 3 and 4, its tool changes made by number in the
  middle of the operation, posted clean and checked on every machine (`nc_check`); a T the project
  lacks warned and the tool kept; the program's own first tool; a second import starting with the
  tool the first left; and the round trip, the plate's two programs in one exported and imported:
  the same tool changes, the same stock cut within 0.05 mm, the re-posted cutting length within
  0.2 %; the reader's tool changes are in `cargo test -p marcam-core --lib gcode_in`; usereye's
  "import nc": Import NC picked from the list, a `.nc` with T1 and T4 chosen in its form, its tools
  shown as the project's, the tool changes in the posted NC, its path on the screen), and the gouge check of a tool touching a shoulder
  (`gouge_touch.rs`, 17 s: op_sculpt's and op_impeller's rotary finishes to a shoulder or disc,
  `tests/fixtures/gouge_touch/`, each move there also measured exactly against the triangles;
  until 2026-12-12 the check read 1.57 and 0.50 mm into the part, the moves 0 mm), and of a
  rotary flowline's turned poses touching a blade's end face (`tests/rotary/flowline_end_face_touch.rs`,
  in the rotary binary, not the fast suite, about 30 s: op_impeller's flowline alone with both sides, by fraction and on the surface; the
  poses within 0.05 mm of X -1, one ball radius past the blades' ends, measured exactly against the
  triangles, 0 mm in; the check under 0.01 mm, and 0.05 mm for a pose moved 0.05 mm into the face;
  until 2026-12-26 the check read 0.19 and 0.25 mm at X -1.00, A 42.5; and the same flowline with
  every pose moved 0.08 mm into the blades checked in under 4 times the time of the plan as made
  plus 2 s, reading 0.07 to 0.1 mm (0.085 measured): `poses_rubbing_the_blades_are_checked_about_as_fast`, 3 s against
  1.8, where the sideways search walked every pose's steps, 68 s), and
  the most left beside a wall along the ray (`left_walls.rs`, under a second: a fin 0.1 mm
  thicker than the part's reads 0.1, not the 0.9 along the ray), and in-process stock for 2D vise
  operations (`in_process.rs`, about 6 s: until 2026-12-14 a facing or a pocket after a deeper cut
  fed over it again at every level), and adaptive roughing's flats (`rough_flats.rs`, about 4 s: until
  2026-12-14 a pocket's floor between two step-downs was left up to a step-down high), and a
  rotary flowline on picked faces staying on them (`flowline_picked_strict.rs`, 27 s: on
  the impeller's hub face over the axis and with both blade sides, a picked blade side, and the
  same part wound inside out and wound both ways; until 2026-12-17 the passes rolled past the picks' edge: 101 of 6916
  poses off-pick, 9 with both sides; and each fails if the last pass beside a blade's root is
  dropped, not held off the wall),
  and the rest material check (`rest_warning.rs`, in the fast gate, about 5 s: a revolved groove 10 mm wide, its floor picked: a 3.175 ball leaves more than 10% uncut and warns on its operation, a 1 mm ball does not, nor an operation with no picks, a roughing, or one leaving 0.05 mm or more on purpose (`leave_radial` or `leave_axial`, the boundary tested); the warning is on the right program and `[op#k]`, "nothing cuts here" only where nothing was cut; a later smaller-ball finish in another output clears it, in either order; an adaptive finish is checked too; the plan's toolpaths are byte-identical before and after the check and carry no note of it; the same answer on one thread and all, and from the cache; a renamed output keeps its warning from the cache; the cache key misses on a tool, stock, part, pick or leave change and hits on a feed or name edit; the 30-site minimum and the early stops in a unit test; and in the WebAssembly engine `crates/marcam-wasm/tests/rest_check.rs` and `js/test.mjs`: `plan_and_post` says `rest_pending` and `rest_key`, `restCheck` answers with the project id (`by_program`, `key`, `skipped` without a seed), and the next plan has the warning in `programs[].warnings`, also after a feed edit), and usereye's "rest material warning" (`tests/fixtures/rest_material.marcam.toml`, bundled with the knob's STL: the warning in the bar after Updated, kept without a flicker through a feed edit, a toolpath edit and an output rename, only ever a call of the rest worker, the playback open, a 0.5 mm ball clearing it, no REST text in the NC),
  and a circular rotary parallel's ring spacing, constant, mean and steepest (`circular_stepover.rs`, in the fast gate, under a second),
  and a rotary parallel on picks joining pieces near each other by a low hop, not the safe radius and a long dive (`rotary_parallel_links.rs`, in the fast gate, about a minute, on op_sculpt's setup 2: every link between near pieces is a hop, not left as planned; each hop's crossing stays 0.65 mm over the whole part's drop-cutter at every 0.05 mm; no hops with the tool offset in Y; the linked path cached; no pose off the picks, no gouge, no rapid through the stock), and rotary adaptive finish linking passes a turn apart low, not by the slow A rapid at the safe radius (`rotary_adaptive_finish.rs`, on the dome bar at finish 0.3 upright and 0.9 with the walls faced, in the 1-2 minutes the file takes: the rapids at most 0.65 and 0.85 of what they were, 137 s and 176 s; the operation no slower (1%); also the 6 mm shank ball, 0.6; no gouge, no rapid through the bar, no shank in it, no warning), and a job planned on two machines with one plan cache planning the second again, not reusing the first's (`plan_cache_machine.rs`, seconds), and a vise adaptive finish planning the same moves as before (`adaptive_finish.rs`, a hash of the moves), and a rotary parallel on a picked band staying on it (`rotary_parallel_strict.rs`, 14-25 s: on op_sculpt's setup 2, the rings at the band's ends held off
  the shoulders beside it and still cut; until 2026-12-18, 9 of 9033 poses on the shoulder beyond
  it, 2.65 mm onto it),
  and a rotary wall on picked faces staying on them (`rotary_wall_strict.rs`, about 35 s: on the
  impeller, the hub alone upright over the axis plans nothing and warns, and off the axis and
  facing the walls cuts its floor; a blade's side with the hub, over the axis and facing the
  walls; until 2026-12-18 the hub alone had 56 poses off the picks facing the walls, 2 off the
  axis and 1640 of 9039 upright, with a side 49, 2 and 1214), and, in the full suite only, what
  that wall still cuts on the picks (`rotary_wall_coverage.rs`, about 60 s: a blade's side over
  the axis, off it and facing the walls, all eight sides over the axis and facing the walls, and
  a side with the hub off the axis, no fewer poses on the part than before);
- the command line (its tests and its unit tests: `simulate` starting from a stock from a file, on
  the 4th axis and in a vise, since 2026-12-10: it said the file was "not given"; `convert --bundle`
  keeping that file; left3d's "left under an overhang" line; `run` failing a G0 descent whose 6 mm
  flat's side goes 0.28 mm into the bar and passing it 0.1 mm clear, since 2026-12-11: the
  toolpath survey's item 26f, red in the app, passed by `run`; MCP `plan`'s rapid count; `run`
  failing a pocket whose stepover `ops check` refuses, `simulate` and `toolpath` warning of it,
  since 2026-12-12), and the
  WebAssembly build under Node;
- the web app's JS unit tests (with SolidCraft parts' `solidcraft.test.mjs`, its module half skipped
  where `web/pkg/marcam_sc.wasm` is not built);
- `e2e.mjs` in its fast form (the app loads, plans, simulates, plays, saves G-code);
- `usereye.mjs --fast` (the core path as a person drives it, with a Z +90° turn of the part, and a
  tool added from the library both ways, File > Save and an operation's picking started while a plan holds its worker:
  `?testPlanBusyMs=N` makes each plan hold it N ms longer; `web/tests/usereye/core.mjs`), and the sections in its `IN_FAST`: "the
  warnings and errors bar" (`tests/fixtures/near_miss.marcam.toml` clean, "0 issues";
  `tests/fixtures/warnings_bar.marcam.toml`: 1 error and 2 warnings in the badges, folded, opened with a
  click and folded again, its limits' entries and the near miss's link into the playback; in light and in
  dark, about a minute; each fixture's bar read only once the file is the one opened and every program
  shown is one of its outputs, not those of a project open before it (the page once started with the knob, whose 1 warning it read under load);
  a badge check that fails prints the bar's entries and whose results they are). Other sections read
  the bar's boxes opened (`SUMMARY_LINES`, `openIssues`), and the summary's lines with the bar's as
  one text (`RESULT_TEXT`: the verifier's line, gouges, holder collisions, limits, the vise jaws;
  full-35 read the summary alone and its "... clean" checks found no verifier line). e2e reads the
  Carvera's limits with the bar unfolded.
- A rapid into the stock: `tests/fixtures/rapid_into_stock.marcam.toml` (two custom toolpaths on a bar
  of radius 12.5, "Groove" coming down to Z6 at rapid, "Clean pass" coming down at feed). The e2e
  suite's 8st6 and usereye's "a rapid into the stock counted" (File > Open, Simulated stock pressed):
  the bar's "1 rapid(s) through the stock" and the status line's "1 issue(s)"; `near_miss.marcam.toml`
  simulated still "0 issue(s)". A block's simulation names its rapids by move as the bar lists them:
  `cargo test -p marcam-wasm --lib a_block_simulation_names_its_rapids_through_the_stock` (a G0 across a
  block at Z-3; a G0 straight down is planned as a rapid to 0.5 mm over the block and a feed, so it
  is not one).
  Its NC exports (groove_only, clean_only): the e2e suite's 8st7 and
  usereye's "a download with a rapid into the stock": Download .nc (and in e2e File > Download .nc)
  shows the dialog "Rapids through the stock" naming "Groove (op1): 1 rapid(s) through the stock",
  not Clean pass, with Continue and Cancel, Cancel focused; Cancel (and in usereye Escape) saves
  nothing, Continue saves the program as it is; groove_only's ⤓ asks the same, clean_only's saves
  at once; near_miss simulated saves with nothing asked; in e2e Download pressed as Replan all
  starts waits for the plan and saves with nothing asked (the simulation before dropped, the new
  one not landed), and an export's file chosen anew (the File System Access API's chooser stood in
  for, as headless cancels it) is asked about before its chooser, also with an update pending:
  Cancel opens no chooser, Continue opens it after, clean_only opens it at once.
