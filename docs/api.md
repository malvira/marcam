# Embedding marcam

marcam is meant to be easy for other software to embed, the way FDM slicers embed a slicing
engine. Every host gets the same engine, defaults and checks. The surfaces below are the
supported API. Everything else is internal and may change.

## The document

The document is a project, `schema_version = "0.2"`, written as TOML (see "Project files"
below; JSON reads too). It holds:

- models: a revolved profile and/or a mesh file. A mesh model can instead be a grayscale
  image (PNG or PGM) with `"image": {"width", "height", "depth", "base", "invert", "wrap"}`:
  a relief, flat (white at `base + depth`) or wrapped round the rotary axis (`base` is then
  the radius of black). `MeshSource::mesh(bytes)` builds either kind;
- tools: inline, or references to a library;
- setups: machine, stock, holding, part, operations, and outputs (G-code files).

  Stock is a bar on the rotary axis (`{"shape": "cylinder", ...}`), the previous setup's
  result (`"from_previous"`), or a block in a vise (`{"shape": "box", "min": [x, y, z],
  "max": [x, y, z]}`, work coordinates, Z up, Z0 normally the top). Bars can be square, hexagonal
  or rectangular too. Box setups take the 3-axis operation types (`opTypes` says which an
  operation needs; [architecture.md](architecture.md#operations) lists them); bar setups take the
  rotary ones, and also the 3-axis types with `index_a` (deg): indexed 3+1, cut with the
  part turned to that A. A vise setup rejects a non-zero `index_a`. Example: `examples/plate/plate.marcam.toml`.

  Stock carried between setups: `{"shape": "from_previous", "turn": "y180", "offset": [x, y,
  z]}` starts a setup from what the setup before it left (planned and simulated), in a vise
  or on the rotary axis like that one. `turn` is `x180` or `y180` (over: front to back, left
  to right), `z180` (end for end) or absent; the stock is re-zeroed where it was (its X and
  Y low corner, and a block's top at Z0), then moved by `offset`. The part turns and moves
  with it (the setup's job takes the previous one's part placement, turned: `MeshSource`
  has a `turn`), so the other side of a block can be machined after the first. A block
  carries each cell's top and bottom, so cuts from either side are kept, through-cuts
  included (`marcam::carry`). From it, 3D roughing works only where material is left (a
  rest roughing of the carried block, also below: the other side's pocket is a hollow it
  skips), adaptive clearing too, and the simulation starts from it. A bar's `radius` and
  `length` are the previous setup's unless given. `carry::carry_stock` works it out for a
  project's jobs; `marcam run`, the web app, `marcam mcp` and the plugins do it.

  Stock from a file: `{"shape": "file", "file": "blank.stl", "place": "centred", "turn":
  "x180", "offset": [x, y, z], "min": [...], "max": [...]}`. The file (STL or 3MF; a .scad as
  the host rendered it) is found as a part's is (beside the project, or in its bundle) and read
  with the part's file placement. `place` is `as_in_file` (the default: a blank drawn with the part
  lines up with it), `centred` (its box's middle at the part's) or `lowest_corner`; `turn` turns
  it over about its middle, then `offset` moves it. In a vise it is the block (its box; the jaws
  grip it as a plate's), on the 4th axis the bar (round the axis, from its back end), and the
  mesh is sampled as a carried piece is: the simulation, roughing and material left start from it.
  `min` and `max` are its box as placed, kept by the host for when the file is not at hand.
  `project::jobs_from_any_with` puts it on the jobs (`Project::file_stock`); a missing file is
  an error naming it. On the command line, `plan`, `run`, `simulate`, `left3d` and `toolpath` read
  it beside the project (or in its bundle).

  G-code options per setup: `"post": {"work_offset": "G55", "header": ["M8"], "footer":
  ["M9"], "line_numbers": true, "no_comments": true, "changer_slots": 6}`. The work offset (`G54`..`G59`,
  `G59.1`..`G59.3`, `G54.1 P<n>`) and the header lines come after the machine's preamble,
  the footer before its postamble (`{tool}`, `{rpm}`, `{safe}` filled in); line numbers are
  `N10`, `N20`, ...; without comments, `(...)` and `;` comments go. `changer_slots` (survey
  item 44) fits the program's tools into a tool changer of that many slots: each tool change
  written as its slot, the tools to load listed at the top, and a stop (the machine's pause: `M600` on the Makera machines,
  `M0` elsewhere; its comment saying
  which tool goes in which slot) before each tool swapped in by hand; the toolpath keeps the
  tools' own numbers. A drill's `mark` (mm, 0 off) spots each hole that deep instead of its depth,
  in one pass; its `dwell` (seconds, 0 off) holds at each hole's bottom: a `{"move": "dwell",
  "s": ...}` in the toolpath, `G4 P<s>` in the program, or `G82 ... P<s>` in a canned cycle without
  pecks (with pecks, the moves). A drill operation with
  `"canned": true` (a vise setup) is written as one drilling cycle (`G98 G83 ... R Q F`, or
  `G81` when it does not peck: `peck = 0`, one pass to the depth; a negative peck, or one that takes
  over 10 000 pecks, is refused; then `G80`) on a machine whose post has
  `"canned_cycles": true` (LinuxCNC's), switching from inverse-time feeds to G94 around it,
  written at the operation's first motion (after its own tool change, when it has one);
  elsewhere as its moves, with a comment saying so. The toolpath keeps the moves, so the
  simulation and the checks are the same; the verifier and the G-code time estimate read
  the cycles as the moves they make.

  The work zero (WCS origin) is in the same `post`: `"zero"` is what X0 Y0 Z0 is anchored to,
  `"origin": [x, y, z]` an offset from it (mm). A new vise setup (the web app's,
  `wizardFinishTest`'s; `WorkZero::vise_default()` in Rust) is anchored to the lower left corner of
  the stock's top face, `{"on": "stock", "at": ["min", "min", "max"]}`; a 4th-axis one has none.
  With neither, it is the setup's own zero: a
  vise's is the block's low X and Y corner and its top, the 4th axis's the bar's front on the
  axis. Anchors:

  - `{"on": "stock", "at": ["mid", "mid", "max"]}`: a point of the stock's box (`min`, `mid` or
    `max` along X, Y and Z; here its top centre);
  - `{"on": "part", "at": [...]}`: the same of the part's box;
  - `{"on": "point", "at": [x, y, z], "label": "hole axis, D5.00"}`: a point picked on the
    model, in the model's own coordinates (as in its file).

  An anchor is worked out when the setup is planned, so it follows the stock and the part as they
  are resized, moved, turned or carried on. Nothing planned depends on the zero: the post writes
  the G-code's numbers from it and says where it is in a comment. On the 4th axis an anchor gives
  X only, the zero stays on the rotation axis, and an `origin` with a Y or Z is an error. A custom
  toolpath posted `verbatim` is written as its moves when the zero is moved. Files without `zero`
  post as before.

0.1 jobs upgrade automatically. Machine profiles and tool libraries are separate JSON files
(`docs/profiles.md`).

### Project files

marcam writes projects as TOML and reads TOML or JSON (JSON forever: `.marcam.json`,
`.project.json` and 0.1 `.job.json` files keep opening). The model is the same in both forms.

- **`name.marcam.toml`**: the project. Part files (STL, 3MF, STEP, a relief's image) stay
  beside it, named by relative path (`file = "knob.stl"`). Keys come in the model's order;
  operations are `[[setups.operations]]` tables; unset fields are not written; numbers are
  written as typed (3.175, not 3.1750000000000003). Comments (`# ...`) are allowed and
  ignored. Lengths are mm, angles degrees, feeds mm/min unless a key says otherwise.
- A part built from a SolidCraft design names the design (`file = "bracket.sc"`) and keeps the
  values changed from the design's own, and its configuration row, in the model:
  `solidcraft = { file = "bracket.sc", values = { pocket_depth = "5 mm" }, configuration = "Standard" }`.
  Opened by a program that reads designs (`marcam-step`, the web app), the part is built at them.
- A setup's `tabs` (Kiri:Moto set K8): `[setups.tabs]` with `count` (evenly round the part's
  outline at its bottom), `at` (`[[x, y], ...]`, each moved onto the part's outline at its bottom, a tab where a cut passes nearest it; more than 10 mm off it: none),
  `width` and `height` (mm, default 4 and 1; above 0, or the project is refused). Every cut-out
  with no tabs of its own leaves them: an outside `contour` down to the part's bottom, an
  `outline`'s outside walls down to it. A `rough3d` cut-out leaves none and its program says so.
- **`name.marcam`**: the single-file form the web app saves: a zip of `project.toml` and the
  part files it names (and `view.json`, the web view: which toolpaths are hidden, and, saved
  with File > Include toolpaths, `toolpaths: true` and the operations paused; then
  `toolpaths.json` too: `{"engine": <SHA-256 of marcam.wasm>, "ops": [[key, op], ...]}`, the
  plan cache's entries as `seedPlanCache` takes them). Any zip tool opens it. Limits when it
  is read (and a 3MF, a `.tools` or a `.f3d`): 1 GiB an entry and 2 GiB an archive, unpacked, by
  what the entries declare; an entry that unpacks to more than it declares is an error. A 3MF
  whose components repeat its objects is read up to 1,000,000 triangles, or 256 times the
  triangles written in the file when that is more (one that places each object once is
  never over), and 4,000,000 objects placed; more is an error.

Machining features (survey item 44, STEP-NC-style; optional): a top-level `[[features]]`
table, each `id`, `name`, `kind` (the pickables' kind, or "mixed"), `setup`, `index_a` (when
not 0), `signatures` (as an operation's `picks`) and `error` (when the model no longer has
it); an operation names the one it cuts with `feature = "<id>"`. Its picks are then the
feature's, found again once for all its operations when the model is replaced. A project
without features is read and written exactly as before (neither key is written).

A short one:

```toml
schema_version = "0.2"
name = "knob"

[[models]]
id = "part"
kind = "profile"
points = [[-20.0, 10.0], [-10.0, 8.0], [0.0, 6.0]]   # X (back to front), radius

[[tools]]
number = 1
description = "3.175 mm flat"
kind = "flat"
diameter = 3.175
flute_length = 15

[[setups]]
id = "s"
kind = "rotary"
stock = { shape = "cylinder", radius = 11.0, length = 30.0 }
clearance = 3.0
part = ["part"]
spindle_rpm = 12000

[[setups.operations]]
id = "op1"
type = "rotary_turning"
tool = 1
rough_depth = 0.4
rough_step = 1.0
rough_feed = 300.0
finish_allowance = 0.15
finish_step = 0.4
finish_feed = 250.0
plunge_feed = 60.0

[[setups.outputs]]
name = "knob"
title = "turned"
operations = ["op1"]
```

A setup may also list named NC exports (as Fusion's NC programs): some of its operations, from
any of its outputs, posted together to `<name>.nc` in planning order. Their toolpaths are the
planned ones (not planned again); where an operation does not follow straight on from the one
before it in the export, the post retracts, loads its tool and comes over to where it was
planned from. `posted` is the fingerprint of the G-code last written: the web app compares it
with what the operations post now and marks the export out of sync when they differ. The web app names a new export
`<its place>-T<its tools>-<its first operation>` (its name, or its type's title without the qualifier in brackets), e.g. `1-T1-Facing` (`1-T1+T2-Rotary_turning` when its
operations use two tools; spaces as `_`, characters Windows refuses as `_`), with `-2`, `-3`... after the
operation's name when an export already has it; a name typed in its Name field is kept.
The exports run in their listed order. Dragged into another order in the web app, each that still has
its default name takes the number of its new place, the rest of the name as it was (`3-T1-Facing` ->
`1-T1-Facing`). `given_name` is the name the app gave: the default while `name` is the same, else the
person's, never changed (one with no `given_name`, from an older project, counts as default when it
is `<n>-T<tools>-<name>` with the name of one of its operations). `posted_as` is the name it was last
written under, there only when its number changed since: that file is left as it is, and the export is
out of sync until written under its new name. A setup can have more packs of exports beside `exports`, its
first pack: `packs`, each `{ id, name, exports }`; `pack_name` is the first one's name, `carry_pack` the id
of the pack whose cut stock the next setup starts with (the first without it). The web app gives the engine
a setup as one of its packs runs (`web/packs.js`: the pack's exports as the setup's outputs, in their order);
the engine itself plans the `outputs` it is given and only keeps the packs. All of these are optional, for the web app only: the
command line and MCP do not write a project's exports.
A new program (an output: the file Save G-code writes, and the CLI's `<name>.nc`) is named the same
way when the web app, `add_custom_toolpath` or MCP `plan` (a new `operation` and no `name`) makes
one, its place counted among all the project's programs, every setup's in order (their files are
written side by side, so their names are unique across the project). Names a project file already
has, or that are typed or given (`name`, the knurl wizard's `turn_output`/`knurl_output`), are kept;
`marcam::export::file_name` is the rule.

```toml
[[setups.exports]]
name = "turn_and_chamfer"
operations = ["op1", "op3"]
given_name = "1-T1+T2-Turning"       # written by the app; optional
posted = "9f0c3a1b2d4e5f60"          # written by the app; optional
posted_at = "2026-11-28T05:10:00Z"
```

`plan_and_post` (WebAssembly) returns `exports: [{name, operations, missing, refused, lines,
fingerprint, gcode}]` for the setup planned; Rust: `marcam::export::{splice, fingerprint,
left_out}`. `refused` (else null): why the export is not written, no G-code: it holds an operation
planned on the stock earlier ones left (`Move::Operation`'s `on_stock_from`: a facing or a pocket that
skips what they cleared, a rest roughing, one whose top is set down in the stock) without one of them,
and no export before it (exports run in their order) holds it (`left_out`; on a block in the vise only
a cut its tool, shank or holder comes near, `left_out_of`); or it holds an operation
in error, without its tool or with nothing picked (not one turned off), which has no toolpath. A refused
export counts as not run for those after it.
Rest material (`rest_check.rs`, a check of its own beside the gouge and collision checks, never run by
planning): `rest_check::check(job, tps, mesh)` (Rust) lists the rotary finishing operations (finish,
parallel, flowline, adaptive finish) with picked faces that leave more than 10% of them uncut, as "REST:
<kind> [op#k] leaves P% of its picked faces uncut (up to X mm): ..." (`[op#k]` is the operation's number
in the plan, which the page swaps for its project id; `rest_check::plain` writes "op k+1"; "nothing cuts
here: widen the range, or rough it first" when most uncut sites have 0.5 mm or more left: the range or
reach, or no roughing). Uncut is Surface finish's
(`surface_finish::UNCUT`: more than 0.1 mm left), measured on the exact stock after every operation of the
job (a setup: its programs are outputs, so a later finish in another output that reaches the rest clears
it; a later setup does not), at up to 200 sites of the picks (80 in the browser's single thread, so its percentage can differ a few
points from the CLI's; at least 30 seen). Operations with no picks, roughing, wall and deburr operations, and operations leaving stock on
purpose (`leave_axial` or `leave_radial` of 0.05 mm or more) are not checked. Its warnings are not notes
of the toolpaths: they are in `marcam run` ("warning:") and the MCP `plan`'s `warnings` (not when only some
operations are planned), and in the page, never in the NC header (so G-code stays the same on every host).
It never changes a move. WebAssembly: `plan_and_post` only reads the answer kept for the setup
(`rest_check::cached`, `CheckCache`; the key hashes the job but its programs, the part, the checked
operations' picks and leaves and the toolpaths' move positions, not feeds, names, cycles, arcs or
verbatim lines, which the exact stock does not cut with) and returns `rest_key` (what an answer is for)
and `rest_pending: true` while it has none. `restCheck(job, {setup, plan_key, only_seeded}, mesh)`
(`rest_check`) measures and keeps it: `{warnings: {program: [...]}, by_program: [[...], ...], key,
kept}`, the operations by their project ids; the warnings are kept by the program's place in the setup
and named as the job names it now (an output renamed keeps its). With `only_seeded` a worker that has not
been handed the plan's toolpaths (`seedPlan`: it was restarted) answers `{skipped: true}` and plans nothing, nor carries earlier setups (asked before the job is read); it takes the seed rather than copying it.
In the page a worker of its own, `rest`, is seeded with a plan's toolpaths only when a check is asked, and
measures there: never on the simulating worker, so the playback and Material left never wait for it, and
a worker kept while idle (15 s: its cache, and the part's face regions in it, serve a later check of the same part; one measuring an older plan is ended). The check is asked at once after the plan's toolpaths are seeded, before the tree is refreshed. The page keeps each setup's answer
(`restPage`, by `rest_key`): a plan whose key it has shows it in the first render; a plan whose key
differs shows the setup's previous warnings until the new answer lands (or is dropped as superseded or
skipped, failed or without a key, when the carried warnings are taken off), so the bar never flickers (the carried lines say "(updating...)"); a setup with no checked operation forgets it.
An export's header carries the program's notes and the warnings of the operations in it only
(`Toolpath::note_ops` says which operation each warning came from).

Every function below that takes a document takes it as TOML text, JSON text or a parsed
object. Rust: `marcam::project_file` (`to_json_text`, `project_to_toml`, `write_bundle`,
`read_bundle`); WebAssembly: `toToml(doc)`, `bundleWrite(doc, files)`, `bundleRead(bytes)`;
Python: `marcam.to_toml(project)`; CLI: `marcam convert <file> [--json] [--bundle x.marcam]` (the bundle with every file the
project names: the parts' and a stock's from a file) (and `marcam upgrade` writes TOML unless `--json`).

## Rust (`marcam` crate)

| Call | What it does |
| --- | --- |
| `project::Project::from_json_any(text)` | Parse a 0.1 job or 0.2 project. |
| `project::jobs_from_any_with(text, libraries, meshes)` | One plannable job per setup. |
| `plan_with_mesh(&job, mesh)` | Plan a setup into toolpaths (machine-neutral). |
| `post(&toolpath, &machine)` | Toolpath to G-code. |
| `verify_gcode(text, &limits)` | Unsafe-move check. |
| `kinematics::solve_a` / `to_machine` | General moves (`Move::Pose`: tip and tool direction in the part frame) solved for a machine. |
| `profiles::check_limits` | Check a job against a machine profile's limits. |
| `estimate::estimate_toolpath` / `estimate::estimate_gcode` | Machining time of a program (split by operation) or of any G-code text, for a machine profile. |
| `gouge_check` | Check toolpaths against the part. |
| `pick_check` | Whether an operation with picked faces stays on them: its poses on the part, the poses off the picks (touching a face not picked and none picked), the furthest's distance from the picks and the deepest cut under the stock to leave. |
| `collision_check` | Tool shank and holder against the stock, per move with its G-code line (`collision::ToolBody` gives a tool's defaults). `simulate_job` reports the same per program, and `simulate_block_job` for a 3-axis (box stock) job: the block after each program, its material left, gouges and collisions, as the web app's simulation (it calls it). |
| `ops::registry()` | Operation types and their parameters (each with its kind, unit, default, `min`/`max`, and for a number that is often 0 a `typical` size: a form's step at 0). |
| `ops::check` | Validate an operation. |
| `job::Operation` (de)serialisation | Reads the operations that were retired as what replaced them, in one place for every host (project files, jobs, CLI, MCP, C, Python, WASM): a `rotary_finish` (it was `rotary_parallel`'s Spiral and Line: one struct, one toolpath, identical G-code) is read as `rotary_parallel`, every field kept, its `pattern` "along" as "line" and "around" as "spiral" (`job::migrate_operation`; "line", "spiral" and "circular" are as they were). There is no `Operation::RotaryFinish`. `project_file::migrate_operations(doc)` does the same to a JSON document (setups and a 0.1 job's programs), and `project_file::to_json_text` calls it, so a host that reads files through it (the WASM build's `bundleRead` and `checkProject`) gets the migrated document; the web page's own JSON reads use `migrateOperations` in `web/project.js`. The registry does not list `rotary_finish`; `ops::find`, `ops::defaults` (so `ops defaults`, MCP `operation_defaults`, WASM `opDefaults`) and `ops::check` still take it, as Rotary parallel. |
| `project::Project::op_defaults` / `ops::defaults` | A new operation with every field filled from the tool, spindle, machine limits and part faces. |
| `geometry::face_regions` | Pickable faces with stable ids. A `faces` selection on `raster3d` or `rotary_parallel` keeps the passes where the tool rests on those faces (`face_subset` gives their triangles; `faces_and_beside` them and the rest of the part beside them, for rotary adaptive finishing, which keeps off their edges). |
| `wizards::KnurlWizard` | The knurl wizard. |
| `wizards::FlipWizard` | (survey item 36) A vise setup's second side: its through cut-outs stop at the part's bottom (no tabs), and a setup after it faces the block turned over about X down to the part's old bottom. `register: "dowels"` (with `run_xy`) adds dowel holes on the flip axis and a check in the flipped setup. |

| `suggest::suggest_stock` / `suggest::suggest_setups` | (survey item 35) The smallest block for a part mesh, laid flat and rounded up to stock sizes; the fewest 3-axis setups (of the six directions) that reach its faces within a tool's reach, and what none reaches. Advice only. |

| `roughness::roughness` / `roughness::scallop_for_ra` | (survey item 40) A finish's estimated scallop, feed marks, Rz and Ra from its tool, stepover and feed per tooth; and the scallop for a target Ra. |
| `surface_finish::measure` / `measure_scene` | (Mar, 2026-12-17) The finish the toolpaths leave, measured on the exact simulated stock (`exact::Scene`): sites about `Opts::spacing` mm apart on the part (or on the faces given, face ids or painted ids), at each the scallop of the stock left over the part within `Opts::window` mm along four lines 45 degrees apart (the prominence of the hill the site stands on: its top over the higher of the valleys either side of it, walked outward from the site, so a step to rest material beside a cut surface is not a scallop; a site in a valley or on a flat floor reads the smaller of the hills beside it; a narrow rib of rest material is read on itself and down its flanks, not on every site within the window of it; uncut when the valley under the site has more than `UNCUT` left; a line ends where it meets another face, the part's normal there 60 degrees or more off the site's, and the site's own sample is taken along its normal); `SurfaceFinish`: bins (`BINS`), percentiles, Ra from the median (`RA_PER_H`), uncut (`UNCUT`) and overcut sites, the roughest 20. `ball_scallop_flat` / `ball_scallop_cylinder`: the analytic scallops it is tested against. CLI: `marcam surface-finish`. |
| `coverage::report` / `report_scene` | (Review item C1) How well the finished surface matches the part, on the exact simulated stock (`exact::Scene`) at sites `Opts::spacing` mm apart (0.5): `Report` with a `Cover` for the whole part, for each face class (`floor`, `wall_sides`, `along_x` on the 4th axis; `top`, `walls`, `under` in a vise) and for the surface each operation was the last to cut: the material left along the site's normal (a `Dist`: count, mean, p5, p50, p95, p99, max; at most `LEFT_CAP`, 0 where the stock is cut down to the part or below it, a cut right through included), the areas over `Opts::tolerance`, uncut (`surface_finish::UNCUT`), where the ball (`Opts::ball`, else the smallest that cuts) cannot fit and where the stock never was, and the scallop (`surface_finish`'s). Each `OpCover` also has `after` (what was left once its last move was made, on its picks or the part) and, for a ball tool, `pass_spacing` (a `PassSpacing`: `regular`, `pencil`, `edge_wrap` and `all`, each a `Spacing` as `coverage::pass_spacing` measures it: the distance between neighbouring passes' ball centres, with the length cut again within `RETRACE` and the length alone; the kinds each among their own passes, told by `Toolpath::passes`, a list of `PassSpan` (operation, `PassKind`, the moves from and to) that rotary flowline writes for its fillet pencil passes and edge-wrap levels, that no post or simulation reads and that is not written into the toolpath's JSON; `report_scene_kinds` takes the kinds for a scene already built, `pass_kinds_of` gives them). `OpCover::id` and `name` are the operation's in the project where the caller gives them (`OpInfo`, or `name_ops`; the CLI does). `coverage::check` says, before any planning, what cannot be measured: a part that is not a closed solid (edges one facet uses and no other facet covers, `COVER`, in groups whose ends are within `CRACK` mm, round gaps over `OPEN_SHARE` of its surface, each gap its own area: an image relief, a tube open at both ends; cracks between facets, T-junctions and fins set on a hub are let by), a part whose facets do not all face the same way (over `TURNED_SHARE` of its surface turned against the rest; a message of its own), more than `MAX_SITES` sites or `MAX_RAYS` rays; `report` asks it first. `coverage::check_notes` is the same and gives what it let by or could not check, which the report carries in `Report::notes`: open edges taken for cracks and T-junctions, open edges let by as lying on another facet (a fin on a hub, or a one-sided sheet resting on the body, whose surface under it is then measured as the part's), and the open-mesh check not done on a mesh that files under more than `OPEN_CHECK_CELLS` grid cells. **It does not measure gouges**: how deep a cut goes below the part is not in the report (`Report::notes` starts with `GOUGE_NOTE`, which points to the gouge checks of `marcam run` and `marcam simulate`, and `left3d --faces`); a site cut down to the part or below reads 0 left, whether the cut was meant (an engraving, a V-carve) or not. `coverage::name_ops` gives the operations the ids and names of a project's setup where they match it (as many, each of the same type and tool), else none and says why in `Report::unnamed`. Each `Dist` of the material left has `mean_is_lower_bound`: some of its values stop at `LEFT_CAP`, so its mean is at least that (false for a scallop or a spacing). It changes nothing and plans nothing. CLI: `marcam coverage`. |
| `sim::Playback` | Material-removal playback (rotary). |
| `sim3::Heightmap3` | Material removal for 3-axis programs (a Z heightmap of the block). |
| `project::simulate_project` | Simulate all setups in order. |
| `features::adopt` / `features::repick` / `features::listing` | Machining features (survey item 44, STEP-NC-style): operations with the same picks given one shared feature; a feature picked again; each feature with the operations that cut it (JSON, not ISO 14649 Part 21). `replace::resolve` finds each feature once and derives its operations from it (`OpReport::feature` names it). |

## WebAssembly (`web/pkg/marcam.js`)

All calls take and return JSON. No wasm-bindgen is needed. A call throws only when the engine
itself stopped (a panic: `engine panic: <message> at <file>:<line>:<column>`, `error.trap ===
true`); that engine then refuses every later call and the module is loaded again
([embedding.md](embedding.md)). `testPanic(message)` forces one, for tests of a host.

`version()` returns `{name, version, schema_version, sim_tolerance}`; `sim_tolerance` (mm,
`sim::DEVIATION_TOL`) is how far the simulated stock may differ from the part before it is said:
the summary's deepest gouge, and the stock drawn fuchsia (an overcut) in Material left.

- **Planning and posting:**
  - `planAndPost(doc, machine, mesh, {setup, libraries})` returns G-code, issues, the limit
    check, the gouge check and a toolpath polyline. Polyline points are `[x, r, a, kind]` for
    rotary programs (kind 0 rapid, 1 feed) and `[x, y, z, kind]` for 3-axis ones (kind 2
    rapid, 3 feed); box setups also return `stock_box`. With `stream: true` the toolpaths are
    also told as they are planned, to `load(..., { onMoves(meta, points) })` (`points` as the
    polyline's, `meta` `{program, done, ops: [{id, start}]}`); in Rust, `set_moves_hook` is told
    each program's moves (`MovesSoFar`) as they are planned, and `render::Polyline` turns moves
    fed in pieces into the same points. With `cache_out: true` each operation the plan cache keeps
    is told to `load(..., { onCached(key, op) })` as it is kept (`key` hex, `op` JSON text), and with
    `cache_known: [key, ...]` (the keys the host already holds) each one it reuses that is not among them
    is told as well; the
    result's `plan_cache_keys` lists the keys the plan used; `seedPlanCache(json)` (the text
    `[[key, op], ...]`) gives them to another engine, whose plan then reuses them (in Rust:
    `PlanCache::export`, `set_cache_hook`, `PlanCache::seed`, `PlanCache::take_used`).
- **Operations:**
  - `opTypes()` lists the operation types;
  - `opDefaults(doc, {type, setup, tool, geometry, machine}, mesh)` returns a new operation
    with every field filled. Two requests are not a plain type: `type: "starter_finish"` (the finish a
    new rotary setup starts with: a flat tool a `rotary_parallel` set to Spiral (its defaults), any other
    tool a `rotary_parallel` set to Line, 3 deg, the range first to last), and, for `type:
    "rotary_parallel"`, `pattern: "line"` (its defaults as a Line: what Edit setup asks for an operation that
    is one, so it stays one). The CLI's `marcam ops defaults` and MCP's `op_defaults` pass `starter_finish`
    on (it is not in `ops list`);
  - `checkProject(doc)` upgrades and validates a document.
- **Geometry and wizards:**
  - `faceRegions(doc, model, mesh)` returns the model's faces with stable ids;
  - `pickables(doc, {setup, model, index_a}, mesh)` returns the features of a setup's part
    an operation can be pointed at (`hole`, `boss` (a round boss or pin: its centre, diameter, top, bottom,
    height, `shoulder` and the `room` beside it), `pocket`, `flat_face`, `edge_loop`, `edge_chain` (an edge between two faces at any heights, open or closed: `path3`, `closed`, `length`, `z`), `surface` (with the setup's

    height, `shoulder` and the `room` beside it), `pocket`, `flat_face`, `edge_loop`, `wall` (a closed vertical wall, outer or inner:
    its loop `path`, `side`, `top`, `bottom`, and `overhang` with the `reach` loop that far off it when the part
    hangs over it), `surface` (with the setup's
    `features = "more"`, survey item 44: also `slot`, `step`, `counterbore`, and in indexed
    setups holes into the part's sides with their `index_a`)
    on a vise or an indexed setup turned to `index_a`; `cylindrical_band`,
    `revolved_band`, `surface` on a rotary one), each with an `id`, a `label`, the face ids
    it covers, a `similar` key ("select all similar") and its numbers (`data`), plus
    `accepts`: the kinds each operation type takes;
  - `applyPicks(doc, {type, ids, setup, tool, index_a}, mesh)` returns `{params, notes}`:
    the fields picked features set on an operation of that type (drill: points, top, depth,
    peck; pocket: paths, top, depth (several picks at one top and depth: one area, their outlines' union; an edge loop: down to its height), and `follow_floor` for one whose floor is not flat (its
    `data` has a `floor_kind`: "curved", "sloped", "stepped", "drafted", "through", or "flat" when it is open at the side: `open`, for each edge of
    its outline); contour: path, side, top, depth; trace: paths (X Y Z) and follow, for a
    sloped edge; face: depth; finishing:

    its outline); contour: path, side, top, depth (a wall: spiral on too); face: depth; finishing:
    faces; rotary roughing: x_range), and notes such as "use Bore instead" for a hole the
    tool cannot drill. Python: `marcam.pickables(project, mesh, setup=...)` and
    `marcam.apply_picks(project, type, ids, mesh, ...)`; C: `marcam_pickables`,
    `marcam_apply_picks`; Rust: `marcam::pickables`;
  - each pickable also has a `signature` (its kind, label and numbers, without the mesh's
    face ids). An operation keeps the signatures of what was picked for it in `picks` (`[]`: every pick was removed: a pocket, contour, drill, bore, chamfer or thread mill is then left out of the plan, its coordinates or not, until picked again; absent: never picked or not known, planned by its coordinates);
  - `replaceModel(doc, {model, file}, mesh)` replaces a mesh model with a new part (`mesh`:
    its bytes; `file`: the name the project gives it). Its placement, the setups, tools and
    operations stay. The `picks` of every operation on it are looked for on the new part (within
    0.05 mm, or 1 % of a size); the setups whose part is another file stay as they are. Found: the operation is derived from them again. Not found,
    or more than one match: it gets an `error` naming the feature, stays in the project and
    is left out of planning until it is picked again or its type is changed. Returns
    `{project, operations: [{setup, op, ok, picks, error}]}`. Python:
    `marcam.replace_model(project, mesh, file, model=None, names=None, solidcraft=None)`; Rust:
    `marcam::replace::replace_model` (`replace_model_alone` when only the new file can be read);
    CLI: `marcam replace-model`;
    A part built from a SolidCraft design: `{model, file, names: {face_names, inferred},
    solidcraft: {file, values, configuration}}`. `names` are its faces' names (face `s<n>` is
    `face_names[n-1]`): a pick that kept its faces' names (`names` beside its numbers) is found by
    them first, so a pocket made deeper stays picked; when a name is gone (a feature suppressed)
    it is looked for by its numbers and the report lists it in `by_shape`. A name SolidCraft only
    worked out from the geometry (`inferred`) counts only when the numbers agree. The picks found
    keep their faces' names as they are now. `solidcraft` is kept in the model (Rust:
    `replace_model_named`, `resolve_named`, `find_by_name`, `FaceNames`);
  - `picksMoved(before, {after, given?}, mesh)`: the part moved or turned in its setups (`before` the project as it
    was, `after` as it is): every operation's picks and picked faces found again where it is now (a face's
    id says where it is; its triangles do not change), the operations derived from them again; painted faces
    stay. `given`: the ids of setups given another part file (`before` with that file already): their picks
    are looked for on it also where it did not move. A setup whose part cannot be read has its operations left as
    they are, or, given, put in error; the others are looked for all the same. Returns `{project, operations}` as `replaceModel`. Rust:
    `marcam::replace::moved`, `moved_given`. The page calls
    it on every edit that moves or turns a part (Center on axis, Fit to part, the handles, the setup's form);
  - `setupFrame(doc, {setup})` reads only the setup's stock, part and frame: an operation's picked or painted
    faces (they need the part's mesh) are not read;
  - `workZero(doc, {setup, faces}, mesh)` returns a setup's work zero: `{origin, words, axis, zero,
    offset, work_offset, points, faces}` (`error` instead of `origin` when it cannot be worked
    out). `points` are the stock's and the part's (corners, centres; on the 4th axis the two ends),
    `faces` (when asked for) the part's faces' (a flat face's centre, a hole's or a cylinder's axis
    at its upper end, the top of any other surface), each with a `label`, where it is (`at`) and
    the `zero` to write in the setup's `post`. Python: `marcam.work_zero(project, mesh, setup=...,
    faces=...)`; Rust: `marcam::work_zero`; CLI: `marcam work-zero`;
  - `wizardKnurl(doc, params, mesh)` runs the knurl wizard.
  - `wizardFinishTest({params, machine, libraries})` makes the finish test's project and part (`params.bar`: on a bar of that diameter on the 4th axis);
    `finishDerive(test)` the finish profile its grades give; `finishInfo(doc, {setup, tool,
    op, libraries})` what a finish slider gives at 101 places on it (`op`: the operation, when it
    is not an `adaptive_finish`; its `stepover` is then the operation's own spacing). In the registry
    a parameter with `driven_by: "finish"` is what the slider sets when `finish` is given.
  - Operation parameters with a choice: `rotary_parallel`'s `ring_spacing` (`constant`, the default and the plain X steps between a circular style's rings; `mean`; `steepest`: the rings a stepover apart on the surface by the mean or the steepest slope of the turn) is in the registry as a `choice`; the engine leaves it out of an op it writes when `constant`, so old projects plan and cache the same.
- **Simulation:**
  - `gpuOpen(doc, {res, dx, na, cell, setup}, mesh)` / `gpuStats(opts, keyBytes)`: inputs
    for the WebGPU stock simulation (`web/gpu/stamp.wgsl`, run by `web/gpu/gpusim.js`) and
    the report for a stock it produced; an error means "simulate on the CPU";
  - `simGrid(doc, {res, dx, na, cell, setup}, mesh)` gives the grid a resolution makes
    (cells, memory) before running; `res` is coarse, normal, fine or ultra;
  - `simulate(doc, {res, dx, na, cell}, mesh)` simulates material removal for the whole job.
    Box setups return `"kind": "xyz"`, an X/Y `grid` (`cell` mm, default about 240 cells
    along the longer side), the part top per cell and the block tops `z` after each program;
  - `simOpen(doc, {setup, dx, na, cell}, mesh)` and `simSeek(n)` play it back move by move
    (for box setups the changed rows are Y rows, with `z` and the operation tags).
- **Profiles:**
  - `estimateGcode(gcode, machine)` estimates the machining time of any G-code text;
    `planAndPost` results carry `time` per program (with `ops`) and `time_total_s`;
  - `svgPaths(svgText, {at, height, tolerance})` turns an SVG into polylines (mm, Y up) for
    `engrave`/`vcarve` paths;
  - `fontPaths(fontBytes, {text, height, at, rotate, tolerance})` (survey item 44) turns a
    line of text in a TrueType/OpenType font into closed outlines for `vcarve`/`engrave`
    paths (Rust `engrave::font_text`; cap height `height`; `ttf-parser`);
  - `profileList()` lists the built-in machines and tool libraries;
  - `importProfile(bytes, name)` reads a marcam or Fusion 360 profile file.

## Python (`import marcam`)

The same JSON API is available from Python as `plan_and_post`, `simulate`, `estimate`,
`pickables`, `work_zero`, `apply_picks`, `replace_model`, `add_custom_toolpath`, `body_project`, `to_toml`,
`example_job`, `machine` and `version`; `call` reaches any engine function by name. Built with
the `step` feature (`MARCAM_PY_FEATURES=step python scripts/build_wheel.py`) it reads STEP parts
and SolidCraft designs too: `solidcraft_params(design)` (its parameters and configuration rows)
and `solidcraft_build(design, values=None, configuration=None, chord=None)` (`{stl, info}`: the
part, its faces' names for `replace_model`'s `names`; a value it cannot take raises ValueError
with SolidCraft's reason).

## CLI (`marcam`)

The CLI covers the same features:

- `run`, `simulate`, `verify`, `estimate` (`--lookahead <blocks>`: a planner queue, survey
  item 13) and `toolpath`;
- `left3d` (what is left on a rotary part, in 3D; on a block in a vise, the simulated block against the part's top);

- `run`, `simulate`, `verify`, `estimate` and `toolpath`;

- `run`, `simulate`, `verify`, `estimate` and `toolpath`;
- `left3d` (what is left on a rotary part, in 3D; on a block in a vise, the simulated block against the part's top;
  `--faces`, survey item 11: face by face, each face's stock left along its normals, gouges, how far a 4-axis
  tool may lean there, and the faces left for a rest finish as one painted id to pick; Rust: `left3d::coverage`);

- `left3d` (what is left on a rotary part, in 3D; on a block in a vise, the simulated block against the part's top; `--vectors [--spacing mm]`: by point vectors instead, `marcam::pvec::left_by_vectors`, survey item 22);

- `left3d` (what is left on a rotary part, in 3D; on a block in a vise, the simulated block against the part's top; its `--json` gives `gouge_at`, the X, Y of the deepest cell below the part, or null; its `undercut*` fields are material left under an overhang, not cuts into the part);

- `run`, `simulate`, `verify`, `estimate` and `toolpath` (`run` checks each program as the app
  does: the verifier, machine limits, holder and shank, gouges and rapids through the stock, found
  as the app's simulation finds them, and first the operations against their types as `ops check`
  does; any of them exits 1. `simulate` and `toolpath` say the operations' problems as warnings);
- `left3d` (what is left on a rotary part, in 3D, in the part's own frame when its stock is from a file: a flat panel on a fixture; on a block in a vise, the simulated block against the part's top; its `--json` gives `gouge_at`, the X, Y of the deepest cell below the part, or null; its `undercut*` fields are material left under an overhang, not cuts into the part);
- `coverage <project>` (`--setup`, `--spacing`, `--tolerance`, `--ball`, `--window`, `--step`,
  `--json`): how well the finished surface matches the part: material left, scallop, uncut and
  ball-cannot-fit areas (not gouges: `run`'s and `simulate`'s gouge checks measure those), for the whole part, by face class and by operation, with each ball operation's
  pass spacing ([testing.md](testing.md#coverage-report)); a report only, it exits 0 whatever it finds
  (an error where it cannot measure: an open mesh such as an image relief's, a spacing or step too fine);
- `upgrade` and `convert`;
- `add-custom` (a custom toolpath, see [custom-toolpaths.md](custom-toolpaths.md));
- `mcp` (see [mcp.md](mcp.md));
- `ops list|show|check|defaults`;
- `faces`;
- `pickables` (`--type drill` lists only what drilling takes, `--json` for programs);
- `check-picks <project>` (`--setup`, `--step` in mm, default 0.2, `--json`): whether each
  operation with picked faces stays on them: its poses on the part, the poses off the picks
  (touching a face not picked and none picked), the furthest's distance from the picks, the
  deepest cut under the stock to leave into a face not picked; exits 1 when one is off, when one
  gouges (except deburr and chamfer operations, which cut beside a picked edge), when an
  operation with picks has no feed moves to check, or a setup with such operations has no mesh
  (each said on stderr as "not checked"); `--step` must be above 0; its faces' outward side is
  told by the mesh's volume about the origin (`MeshCheck::out_sign`), not by
  `left3d::out_sign`'s setup rule, on purpose: it warns on stderr where the mesh is open, wound
  inconsistently or inside out;
- `work-zero <project>` (where a setup's work zero is and the points it can be put at; `--set`,
  `--offset` and `--wcs` write it);
- `replace-model <project> <model> <new mesh>` (exits 1 when an operation is put in error);
  with `marcam-step`, the new part may be a SolidCraft design (`.sc`, `.solidcraft`), built at
  `--param NAME=EXPR` (any number, e.g. `--param "width=100 mm"`) and `--configuration ROW`;
  those values are kept in the model and the picks follow its faces by name;
- `marcam-step` reads a design wherever a part file goes (`mesh-info bracket.sc --param
  width=100`, a project whose model is a `.sc`), built at its saved values, then `--param`;
- `features <project> adopt|list|repick <feature> <pickable>...` (machining features,
  STEP-NC-style: `list --json` is the process listing);
- `wizard knurl`;
- `wizard tool-sequence <project> --setup <id> --op <id> --tools <n,n,..> [--out file]` (survey
  item 26: which of the tools to rough a 3D roughing with, biggest first and the rest as rest
  roughing; every sequence ending with the smallest planned, timed and simulated, the fastest
  that leaves no more than the smallest alone written in the operation's place; Rust
  `wizards::tool_sequence`);

- `wizard knurl`, `wizard flip <project> --setup <id>`;
- `profiles list|show|import|export`;
- `mesh-info`;
- `text-paths <font.ttf> --text <text> [--height] [--at x,y] [--rotate] [--tolerance]` (survey
  item 44: a font's outlines of the text as JSON `paths`).

- `suggest <mesh> [--margin] [--reach] [--json]` (the stock and setups `suggest::` finds).

## Adapters

- MCP: `marcam mcp` serves the engine to agents over the Model Context Protocol (stdio).
  See `docs/mcp.md`.
- SolidCraft: `adapters/solidcraft` is a SolidCraft command plugin: `plan` runs any marcam
  operation on a body and writes G-code to a granted folder, `describe` lists the operations
  and their fields, `plan-project` plans a whole project from a folder. See
  `docs/adapters/solidcraft.md`.
