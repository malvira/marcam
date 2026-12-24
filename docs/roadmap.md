# Roadmap

Status as of 2026-11-29 (`main` at 28d8472). Update this page in the same change that does, starts
or drops something. Details of what landed are in [CHANGELOG.md](../CHANGELOG.md); how it works is in
[architecture.md](architecture.md).

marcam is meant to become a general-purpose CAM engine. It stays focused on 4th-axis (rotary) and
3-axis work; the interfaces are shaped so that does not box it in.

## Current phase: feature freeze (since 2026-11-20)

The focus is **stability, glitch fixes, and UI work only when Mar asks for it**. New features land
only when Mar asks in words; several have since (below). No UI changes are made otherwise.

**The exception: true simultaneous 4-axis toolpaths**, in progress as the main engine work.

| 4-axis simultaneous operation | Status |
| --- | --- |
| Rotary parallel: line, circular, spiral, Y offset | done (2026-11-25) |
| Machining features, STEP-NC-style (survey item 44; engine and CLI, no UI) | on branch feature/survey-44-feature-layer, for Mar to review (2026-12-11) |

| Engraving projected onto curved faces (survey item 44) | on branch feature/survey-44-projected-engrave, for Mar to review (2026-12-11) |

| Thin walls: a contour's regions a level at a time (survey item 44; its other parts not started) | on branch feature/survey-44-thin-walls, for Mar to review (2026-12-11) |

| Contour corners as G2/G3 arcs (survey item 26, "G2 corner blending") | on branch feature/survey-26-corner-arcs, for Mar to review (2026-12-11) |

| Rest levels in adaptive 3D roughing (survey item 26, the "Z-level step-up rest" part) | on branch feature/survey-26-rest-levels, for Mar to review (2026-12-11) |

| Flank cutting of ruled walls (`rotary_wall` `flank`, survey item 26) | on branch feature/survey-26-flank, for Mar to review (2026-12-11) |

| Arcs at one A (G18) in rotary finishing (survey item 26; its other parts not started) | on branch feature/survey-26-arcs, for Mar to review (2026-12-10) |

| A job's tools fitted into the 6-slot changer (survey item 44, its last part) | on branch feature/survey-44-changer-fit, for Mar to review (2026-12-11) |

| More mesh features: slots, steps, counterbores, holes in the sides (survey item 44) | on branch feature/survey-44-more-features, for Mar to review (2026-12-11) |

| Text in TrueType/OpenType fonts (survey item 44) | on branch feature/survey-44-truetype, for Mar to review (2026-12-11) |

| Choosing the roughing tools (survey item 26: tool-sequence wizard) | on branch feature/survey-26-tool-sequence, for Mar to review (2026-12-11) |
| Rotary flowline / morph: floor, sector, blade sides (either or both), picked faces | done (2026-11-25 to 29) |
| Rotary finishing / parallel: picked faces by contact (survey item 2) | on branch feature/survey-2-contact, for Mar to review (2026-12-10) |
| Rotary flowline on blade sides: Y along the passes, the tool turned to face the walls | done (2026-12-04, Mar asked) |
| Rotary flowline on blade sides: a pencil pass along each blade-to-hub fillet (A + Y) | done (2026-12-04, Mar asked) |
| The fillet pencil as a rolling ball, followed along X, also on picks (survey item 8, `fillet_find: rolling_ball`) | on branch feature/survey-8-fillet, for Mar to review (2026-12-10) |
| Rotary flowline on blade sides: passes round the blades' leading and trailing edges | done (2026-12-04, Mar asked) |
| Wall finishing, with Y offset | done (2026-11-25) |
| Wall finishing: Y along the passes, the tool turned to face the walls | done (2026-12-04, Mar asked) |
| Rotary pocket roughing | done (2026-11-26) |
| Dogbones and T-bones in sharp inside corners (survey item 49, from Kiri:Moto) | on branch feature/survey-49-dogbones, for Mar to review (2026-12-10) |

| Adaptive hardening: trochoidal forced slots (survey item 18; a load win: full slots and heavy cuts cut 2 to 25 times, for 11-44% more time; the medial-axis pre-pass and minimum radius not done) | on branch feature/survey-18-adaptive, for Mar to review (2026-12-10) |

| Slot feed on full-width passes (survey item 48, from Kiri:Moto; its contour ramp left out for Spiral) | done (2026-12-15) |

| Coastline links on picked faces (survey item 47, from Kiri:Moto) | on branch feature/survey-47-coast, for Mar to review (2026-12-10) |

| Rotary pocket seam on the part (survey item 17, one of its five fixes; the others: see the survey) | on branch feature/survey-17-rotary-rough, for Mar to review (2026-12-10) |
| Rotary pocket: entries from the open axial ends, clearing ordered by pocket (survey item 17's other fixes) | not started (2026-12-10) |

| G-code operation: verbatim lines alone between operations (survey item 50, from Kiri:Moto) | on branch feature/survey-50-gcode-op, for Mar to review (2026-12-10) |
| Outline op: the part's walls at every step-down, nothing picked (Kiri:Moto set, K1) | done (2026-12-17, v9.2.0) |
| 3D roughing's cut-out pass, inside the outline only, through-holes skipped (Kiri:Moto set, K3) | done (2026-12-17, v9.3.0) |
| Trace op: picked edges, open or closed, at any heights (Kiri:Moto set, K2) | done (2026-12-17, v9.4.0) |
| Pocket areas: picks as one area, edge loops, expand/smooth, walls only, finish cut (Kiri:Moto set, K4) | done (2026-12-17, v9.5.0); raster finishing inside picked edges not done (needs the mesh at pick time) |
| Setup tabs left by every cut-out: outline, outside contour (Kiri:Moto set, K8; engine, project file and the setup's Tabs line in the app, Mar 2026-12-14; 3D roughing's cut-out not yet: its raster must keep out of the tabs to the block's edge) | done (2026-12-18, v9.10.0) |

| Drilling: mark only (a spot to a set depth) and a dwell at the bottom, G4 or G82 (Kiri:Moto set, K7) | done (2026-12-17, v9.7.0) |

| Offset-ring surface finish: 3D parallel finishing pattern "rings" (Kiri:Moto set, K5; the survey's "scallop / offset rings" gap) | done (2026-12-17, v9.6.0) |

| Material left by point vectors, `left3d --vectors` (survey item 22) | on branch feature/survey-22-pvec, for Mar to review (2026-12-10) |
| Holder check by tool profile (survey item 24) | measured, parked (2026-12-10): the holder/shank contacts are 0.57 s of a 25 s impeller run |
| 3D stock for rest after 3+1 (survey item 23) | already done: rotary pocket and rotary roughing replay a tri-dexel after indexed roughing |
| Rotary deburr | done (2026-11-26) |
| V-carve offset loops and male inlay plugs (survey item 32; corner sharpening along the bisectors done; full medial-axis paths and loop starts not done) | on branch feature/survey-32-vcarve, for Mar to review (2026-12-10) |

| Bull-nose tools in the 3D finishes, scallop by drop-cutter sampling (survey item 41; the simulation, gouge and collision checks still see a square corner; library bull tools still load as flat unless the project gives corner_radius) | on branch feature/survey-41-bullnose, for Mar to review (2026-12-10) |

| Spiral, radial and morphed-spiral 3D finishing (survey item 37; the range's middle only, no picked centre) | on branch feature/survey-37-spiral, for Mar to review (2026-12-10) |

| Hole order (nearest + 2-opt) and chip breaking (survey item 34; choosing drill, bore or thread mill from a hole's size not done) | on branch feature/survey-34-holes, for Mar to review (2026-12-10) |

| 2D rest machining for pockets (survey item 43; flat tools, plain pockets; adaptive and floor-following pockets not done) | on branch feature/survey-43-rest2d, for Mar to review (2026-12-10) |

| Contour walls: ramps, passes side by side, finishing and spring pass, overlap, ramped tabs, open paths (survey item 28; the ramp wins over Spiral) | done (2026-12-15) |

| Corner rest finishing along the corners with a pencil pass (survey item 33; across-on-steep and bitangency filtering not done) | on branch feature/survey-33-corner, for Mar to review (2026-12-10) |

| Workholding check and automatic tabs (survey item 31) | on branch feature/survey-31-holding, for Mar to review (2026-12-10) |

| Links that stay down in 2D operations: pocket, face, contour, engrave, V-carve (survey item 27, `link: stay_down`) | on branch feature/survey-27-linking, for Mar to review (2026-12-10) |

| Flat areas: levels at the flats in the waterline, its flat finish (survey item 29; the roughing's left out, adaptive has them always) | done (2026-12-15) |
| Skip flats in the parallel finish (survey item 29, from Kiri:Moto) | done (2026-12-15) |

| Waterline levels from a scallop height (survey item 30) | on branch feature/survey-30-cusp, for Mar to review (2026-12-10) |

| Steep/shallow split for the 3D finish (survey item 21; vise only: steepness against the radial direction on rotary not done) | on branch feature/survey-21-steep, for Mar to review (2026-12-10) |

| Short links in 3D roughing on a vise (survey item 16; staying down at depth, helix/ramp entries and ordering by link time not done) | on branch feature/survey-16-links, for Mar to review (2026-12-10) |

| Feed from engagement for 3D roughing on a vise (survey item 15; removal-rate cap only: no force model, no rotary, the planners' own links not shortened) | on branch feature/survey-15-feedsched, for Mar to review (2026-12-10) |

| 3D chamfer and deburr on a vise for edges not at one height (survey item 42; the V-bit's axis through the edge: exact for square edges only; shank and holder not checked) | on branch feature/survey-42-deburr3d, for Mar to review (2026-12-10) |

| Pieces cut in a short tour: deburr edges, adaptive finishing's steep chains (survey item 7, `order: tour`) | on branch feature/survey-7-order, for Mar to review (2026-12-10) |

| Flip wizard for a vise part's second side, CLI `wizard flip` (survey item 36; no button on the page: no UI change asked) | on branch feature/survey-36-flip, for Mar to review (2026-12-10) |
| Flip wizard register: dowel holes on the flip axis, checked when flipped (survey item 36, from Kiri:Moto) | on branch feature/survey-36-flip, for Mar to review (2026-12-10) |

| Stock and setup suggestions, CLI `suggest` (survey item 35; 4th-axis indices not done) | on branch feature/survey-35-suggest, for Mar to review (2026-12-10) |

| Micro-tool feed guard: edge radius and runout per tool (survey item 39; set in the project file, no tool-editor field: no UI change asked) | on branch feature/survey-39-microfeed, for Mar to review (2026-12-10) |

| Roughness readout and Ra target for 3D finishing (survey item 40; not calibrated on a cut plate yet; height-grid topography simulation later) | on branch feature/survey-40-roughness, for Mar to review (2026-12-10) |

| Planner queue in the time estimate (survey item 13; Smoothieware's arc segmentation and a split into cutting, linking and acceleration not done) | on branch feature/survey-13-lookahead, for Mar to review (2026-12-10) |

| Material left face by face, reach by 4-axis lean, rest picks (survey item 11, `left3d --faces`; the colours in the view only if Mar asks) | on branch feature/survey-11-coverage, for Mar to review (2026-12-10) |
| Rotary rest roughing on the 3D stock | done (2026-11-25) |
| Descents fed by the stock (survey item 45; 3D finish, waterline, adaptive finish, rotary wall, flowline and adaptive finish; rotary parallel's spiral and line not done: they were the helical and line rotary finishes, until 2026-12-20) | on branch feature/survey-45-descent, for Mar to review (2026-12-10) |
| Continuous 4-axis optimization, as in Zhang et al., CGF 2024 | researched, not started |
| Iso-scallop spiral | researched, not started |
| Adaptive finishing on the bar (below) | done (2026-11-30) |
| Adaptive finishing on the bar: Y along the steep levels, the tool turned to face the walls | done (2026-12-04, Mar asked) |
| A smooth lean along whole passes for the three that face the walls (survey item 3, `lean: smooth`) | on branch feature/survey-3-lean, for Mar to review (2026-12-09) |
| Rotary flowline's blade sides: a Y for each stretch of X (survey item 4, `side_y: per_x`) | on branch feature/survey-3-lean, for Mar to review (2026-12-09) |
| The gouge check between turned poses, in 1 degree steps (survey item 10, `pose_check: between`) | on branch feature/survey-3-lean, for Mar to review (2026-12-09) |
| Rotary flowline's passes on the picked faces themselves, morph or geodesic, and the field module under them (survey items 5 and 6, `passes`) | on branch feature/survey-5-field (on top of feature/survey-3-lean: it uses its smooth lean), for Mar to review (2026-12-10) |

## Adaptive surface finishing

`adaptive_finish` finishes the whole surface at one scallop height, with rows, levels and pencil
passes by slope and curvature. Its calibration is the **finish test**: a block of domes and dishes,
each cut by `adaptive_finish` itself (as it comes but for the scallop and the feed, without the
tool's profile), graded by eye, and turned into a finish profile kept with the tool for that material.

| Step | Status |
| --- | --- |
| 1. Vise version, finish slider, defaults only | done (2026-11-29) |
| 2. Finish test, grades, finish profile | done (2026-11-29); **no real block has been cut and graded yet** |
| The finish test's chart from Tools > Finish test chart and from its grades (Mar's #3) | done (2026-12-04, Mar asked) |
| The finish slider on the other finishing operations (parallel, waterline, rotary parallel, flowline, wall; rotary finishing was folded into rotary parallel, 2026-12-20) | done (2026-11-30, Mar asked) |
| 3. Feed and speed adapted per move | not started |
| 4. Rotary version (`rotary_adaptive_finish`: radial tool axis, off the axis in Y at the tip) | done (2026-11-30); its test piece is `tests/fixtures/dome_bar`, made and graded by Tools > Finish test since 2026-12-01; **no real bar has been cut and graded yet** |
| 5. Even engagement from the in-process stock | not started |
| 6. Predicted finish view (UI) | only if Mar asks |

Steps 3, 5 and 6 wait for Mar.

## Done

- **M0:** the knurled-knob programs cut on a Makera Z1, reproduced byte for byte.
- **M1:** rotary finishing from meshes (STL, 3MF), the radial drop-cutter, the LinuxCNC G93 post.
  (Dropped as an operation of its own, 2026-12-20: Rotary finish was Rotary parallel's Spiral and Line,
  one toolpath. It is Rotary parallel now; old files and scripts load as it, `rotary_finish` kept as a hidden alias.)
- **M2:** mesh roughing, material-removal simulation, gouge checks, Python and WebAssembly packages.
- **M3:** the web app on the WebAssembly build.
- **Profiles:** machine profiles and tool libraries, Makera first; Fusion 360 importers; machine limits.
- **General-purpose architecture** (document model 0.2, operation registry, setups with stock
  carried between them, geometry selection, the knurl wizard, the project tree, first 3-axis
  operations): all seven phases, 2026-11-15 on.
- **3-axis:** facing, pockets of any shape with islands, drilling, boring, contours with tabs, chamfers,
  thread milling, 3D roughing and adaptive clearing, parallel and waterline finishing, engraving,
  V-carving, relief milling from images; indexed 3+1 on the bar.
- **Pockets of any floor** (2026-11-29, Mar asked): filleted, domed, sloped or stepped, picked by
  their rim and cleared level by level down to the part ([architecture.md](architecture.md),
  "Pockets by their rim"). Open at the part's side (slots, notches) and
  with a rim over a step since 2026-11-30, through or into another cavity since 2026-11-30.
- **Probe features** (2026-12-20): `probe_feature` (bore, pocket, boss) placed by handles, the work zero on its centre through the carries, handles on the work zero's triad; no probing code, removal left to the user (docs/probe-features.md).
- **Carried stock** between vise and 4th axis, turned any way; work offsets (G54 and on), a work zero picked on the
  stock or the model (2026-11-29), canned
  drilling cycles and per-setup G-code options.
- **Simulation and checks:** 3D in-process stock (tri-dexel), holder, shank, jaws, chuck and tailstock
  collisions, rapids through stock confirmed in 3D, overloaded moves, 3D left material, machining
  time estimates, GPU simulation, the sharp stock view for every setup, a mesh of it while the view moves and the playback plays.
- **Live app:** no Generate button; plans and simulates in the background; parts as STEP (SolidCraft's
  kernel) and OpenSCAD (its Customizer variables as live fields); NC exports; custom toolpaths;
  finer surface picking (patches, grow, brush).
- **Planning speed, phase 1** (2026-12-02, Mar asked; merged 2026-12-03 after the first stable): drop-cutter indexes made once a plan and faster, the gouge and holder checks taken up
  where the last run left off, the setup before a carried stock planned with the plan cache; the same
  toolpaths and G-code. Next (measured, not started): the query loops on several threads, a finer rotary
  index, the too-fine budget estimated before planning.
- **Planning speed, phase 2: more cores** (2026-12-04, Mar asked): drop-cutter answers asked ahead on
  every core in the native engine (v1.2.0), and the browser's workers planning in step (merged
  2026-12-09, Mar: ":8010 is good to merge"; edits ~20% faster, ~785 MB a helper, needs the page
  cross-origin isolated). The same G-code.
  Not split yet: indexed roughing, the holder check in 3D. Not started: a finer rotary index, the
  too-fine budget estimated before planning.
- **Thread milling on bosses** (2026-12-05, Mar asked; on the branch `feature/thread-milling`, not merged):
  round bosses picked for thread milling, threaded outside at their size; the size guess from M1 up.
  Rotary thread milling round the A axis (`rotary_thread`) on the same branch.
- **An operation's limits as handles in the 3D view** (2026-12-08, Mar asked; merged 2026-12-09): X,
  Y and A range ends, a thread's or knurl's X ends, a chamfer's corner, the floor, the tip's radius,
  the top and the depth dragged, written to the operation's fields (`web/rangegizmo.js`). A facing's
  area (`x_range`, `y_range`, new, unset: the stock's) and depth (Mar asked 2026-12-13, 0.1 mm snaps,
  Shift fine).
- **A limits for the rotary operations that cut all the way round** (Mar asked 2026-12-09; on the
  branch `feature/rotary-a-limits`): an `a_range` for rotary turning, roughing, flowline, wall,
  deburr, knurl, flank chamfer and rotary thread, their moves cut to it (`awindow.rs`), with A handles.
- **Rotary flowline Y extents** (Mar asked 2026-12-17): a `y_range` for rotary flowline, the Y the
  tool's centre line may be at, kept by the strategy and cut to after it (`ywindow.rs`), with two
  handles in the view (`web/rangegizmo.js`).
- **UI overhaul** (Mar asked 2026-12-09/10, merged 2026-12-13 after the bug-fix queue cleared and
  v6.0.0 went stable): SolidCraft's look in light and dark, compact and segmented controls, scrub
  number fields as in Blender (`web/scrub.js`) with every number centred, separate planning and
  simulation view modes, the stock drawn live while its size is scrubbed, and handles for the
  stock's size in the 3D view, a vise's bar too (`web/stockgizmo.js`).
- **Installable app** (Mar asked 2026-12-24): the web app is a PWA (`web/manifest.webmanifest`,
  `web/sw.js`, `web/pwa.js`, [release.md](release.md#installing-the-app-pwa)): installs from `localhost`
  with the browser's own button, starts offline, never serves a stale shell after a deploy. HTTPS for LAN
  installs is not built.
- **Hosts:** C ABI, Python, WebAssembly, npm, MCP server, SolidCraft and FreeCAD adapters, embedding
  examples. Packaging is prepared, not published ([packaging.md](packaging.md)).
- **Surface finish view** (Mar, 2026-12-17): the expected finish from the actual toolpaths, a view
  toggle beside Material left with its legend, and `marcam surface-finish`. Next (Mar): the impeller
  finished with each rotary finish, compared on it, and the generators refined.

## Next

1. Stability and the full suite's fix queue ([testing.md](testing.md)).
2. The remaining 4-axis simultaneous strategies above.
3. Cutting and grading a real finish test block, then adaptive finishing's next steps.
4. Custom operations: script generators, then plugins. A proposal under review
   ([operation-plugins.md](operation-plugins.md)); static G-code is done, and so is Import NC
   (a `.nc` file as one operation with the project's tools by number, Mar, 2026-12-23).
5. Material left phase 3 (Mar, 2026-12-09: "still needs the stutters and long pauses sped up"):
   the sharp picture's load hold (6.5 to 7.3 s on a busy PC, aim under 6 s) first, then the
   stutters and pauses measured on Mar's impeller; and the GPU's cast taking one of two answers
   a 128 px tile at a time (a ten-thousandth of a millimetre apart, on the shader before the
   rewrite too; allowed in `exact_same`'s budget check, Mar 2026-12-10), found and removed
   ([gpu.md](gpu.md)).
6. SolidCraft designs as parts with their parameters (Mar asked, 2026-12-13; on evaluation branch
   `feature/solidcraft-parts`, not merged): `.sc` parts in the engine, the command line, MCP,
   Python and the web app's Part pane, picks following faces by their SolidCraft names. Open: a
   configuration row can suppress but not bring back a feature the file suppresses (SolidCraft's
   edits have no unsuppress); the design module is 96 MB.

Not planned for now, kept possible:

- a second rotary axis (5-axis heads and tables): a move already carries a tip and a tool direction
  (`Move::Pose`); a direction leaning along X posts a comment and the machine's pause
  (`M0`; `M600` on the Makera machines);
- curves and 2D paths as geometry selections; B-rep face ids from SolidCraft;
- other typefaces for engraving; OpenSCAD `include`/`use` files and `text()` fonts;
- engraved and indexed features in the part model (the simulation summary counts them as gouges);
- conda packages and signed release assets.

- **GPU block simulation's gouges are read along Z** (known gap, 2026-12-10): the app's GPU path
  (`marcam-wasm`, from the GPU's cells, no mesh at hand) can still show a cell beside a wall as the wall's
  whole height below the part (a false 4 mm where a tool grazes a wall). The CPU path, `marcam run`,
  `simulate` and `left3d` measure in 3D (`sim3::deviation3_mesh`). Not changed in the freeze.

## Staying general

- **Machines.** A profile describes linear axes with travels and zero or more rotary axes, each
  with an axis of rotation, letter, limits or wrap, and whether it carries the work or the tool
  ([profiles.md](profiles.md)). That covers 3-axis mills, 3+1 rotary machines and later 5-axis
  machines without a format change.
- **Tools.** Libraries don't depend on the machine type.
- **Toolpaths.** Machine-neutral moves; the post converts them.
- **Operations** read only the machine abilities they need; the limit check says what a machine can't do.
