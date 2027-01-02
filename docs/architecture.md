# Architecture

How marcam is built now. Paths are relative to `crates/marcam-core/src/` unless they say otherwise.
The supported API is [api.md](api.md); embedding it, per language, is [embedding.md](embedding.md).

## Goals

1. **One engine, embeddable.** Every host (CLI, browser, Python, C, .NET, CAD plugins, agents) gets
   the same engine, defaults and checks, as slicers embed a slicing engine. The API is small and
   versioned; nothing in the core assumes a host. Everything [api.md](api.md) does not name is
   internal.
2. **The same G-code everywhere.** Planning is deterministic: transcendental math comes from `libm`
   (`det.rs`; several operations, rotary pocket among them, still call the system's), order never depends on hashing or threads, and no GPU result reaches a toolpath
   ([gpu.md](gpu.md)).
3. **Data, not code, for machines, tools and posts.** Operations describe themselves.
4. **Checked.** Every program is verified, gouge-checked, collision-checked, simulated and timed.

## Pipeline

```text
project file (TOML / JSON / .marcam)      project_file.rs
  -> Project > Setups > Operations        project.rs  (schema 0.2; 0.1 jobs upgrade)
  -> one Job per setup                    job.rs      (schema 0.1: what is planned)
  -> Toolpaths (machine-neutral moves)    lib.rs plan_with_mesh, strategy/
  -> G-code                               post.rs, with a machine profile
  -> checks, simulation, time             verify, gouge_check, collision, sim*, dexel, estimate
```

## Documents

**Project (schema `"0.2"`, `project.rs`).** `models`, `tools` (inline or a library reference),
`setups`. A **setup** has a machine, a kind (`rotary`, `indexed`, `vise`), stock (cylinder, square,
hex or rectangular bar, box, `from_previous`, or `file`: a mesh file), holding (chuck, tailstock, vise jaws), the part's
placement, operations in order, **outputs** (one G-code file each) and named **exports** (some of
the operations posted together, `export.rs`). Operation ids are strings, unique in the project:
colours, simulation tags and picks key off them.

**Job (schema `"0.1"`, `job.rs`).** What a setup is lowered to before planning. A test holds the
knob's G-code identical either way. Old job files still open.

**Files (`project_file.rs`).** TOML is written, TOML and JSON are read; `.marcam` is a zip of
`project.toml` and the part files. Every zip read (`archive.rs`: 3MF, Fusion `.tools` and `.f3d`; `read_bundle` for `.marcam`) distrusts the sizes the file declares: an entry may unpack to 1 GiB at most and an archive's entries to 2 GiB together (`MAX_ENTRY_BYTES`, `MAX_TOTAL_BYTES`), checked before anything is allocated, and an entry that unpacks to more than its header says is an error. For an entry at most 16 MiB is reserved on its header's word, the rest as it unpacks, and what was reserved and not filled is given back (`unpack`'s `shrink_to_fit`): a read archive holds what it unpacked to. A 3MF's components (objects placed in objects, 32 deep at most) are counted before any triangle is made (`mesh.rs`, `size_3mf`): where they repeat the file's objects, the mesh may come to 1,000,000 triangles or 16 times the triangles written in the file, whichever is more (`MAX_3MF_TRIANGLES`, `MAX_3MF_REPEAT`), and the build may place 4,000,000 objects (`MAX_3MF_PLACED`); more is an error that says so. Several part files given together (`mesh::BUNDLE_MAGIC`, what the page hands the engine for a project whose setups have their own parts) are read one level deep by the app; `Mesh::from_bytes` takes the first file of one, and of that again 4 deep at most (`MAX_BUNDLE_DEPTH`, a loop, not a call a level), deeper is an error. Old names (`.4cam.json`, ...) still open. Numbers are read as written, to the last bit (serde_json's `float_roundtrip`): its quicker reading was a bit off for some, and the project the engine gave back was not the page's.

**Carried stock (`carry.rs`, `carry_mesh.rs`).** A setup can start from what any earlier one left,
turned, moved, or passed between the vise and the 4th axis. A stock from a file (`StockDef::File`,
`carry::file_stock`) goes on the same way: the mesh placed (`Project::file_stock_mesh`), sampled as
the setup's block or bar, its solid kept to be drawn.

## Operations

**Registry (`ops.rs`).** `registry()` lists every `OperationType`: its parameters (kind, unit,
default, limits, help, whether folded under More), tool shapes, geometry kinds, machine needs, and whether
it cuts below the part on purpose. `defaults()` fills a new operation, every field, from the tool,
its cutting data, the machine and the part. Hosts draw forms and validate from this; the
defaults live in the engine, not in the page. `check()` validates an operation against it; a key with no
parameter there, or a choice it does not list, is still taken when the operation's own job struct
(`job::Operation`) reads it: kept once read and written back (picked `faces` on the 3D and rotary
finishes, `flat_levels` on 3D roughing), or read where a value nobody takes is not (rotary
finishing's pattern `line`). So the check cannot drift from what the engine reads.

| Group | Types |
| --- | --- |
| Rotary, the part turning | `rotary_turning`, `rotary_rough`, `helical_knurl`, `flank_chamfer`, `rotary_thread` (single-point threading, X and A together: `strategy/rotary_thread.rs`), `parting` |
| 4-axis simultaneous | `rotary_parallel` (line, circular, spiral. It is also the retired Rotary finish: a `rotary_finish` in a file or a script (its "along" a line, its "around" a spiral, the same toolpath, one struct `job::RotaryFinish`, which keeps the name) is migrated on load by `Operation`'s `Deserialize` in `job.rs` (`migrate_operation`; no `Operation::RotaryFinish` any more) and by `project_file::migrate_operations` (`to_json_text`, so the WASM build and the page get it; `web/project.js` `migrateOperations` for the page's own JSON reads), and `ops::find`/`ops::defaults`/`ops::check` take the name as an alias without listing it; a new rotary setup's finish is `Project::op_defaults("starter_finish")`: a spiral for a flat tool, a line for the others; the circular rings' spacing is the op's `ring_spacing`: `constant` (X steps, the default), `mean` or `steepest`, a stepover apart on the part's surface by the mean or the steepest slope of the turn, `circular_xs` in `strategy/rotary_finish.rs`; the field is `RotaryFinish::ring_spacing`; the engine leaves it out of an op it writes when constant, so old projects plan and cache the same), `rotary_flowline`, `rotary_wall`, `rotary_adaptive_finish`, `rotary_pocket`, `rotary_deburr` |
| 3-axis (a vise, or indexed on the bar) | `face`, `pocket`, `drill`, `bore`, `probe_feature` (also on an indexed or kindless bar setup, not a Rotary-kind one: cut at A0, no `index_a`), `contour`, `outline`, `trace`, `chamfer`, `thread_mill`, `raster3d`, `waterline`, `rough3d`, `adaptive_finish` |
| Either | `engrave`, `vcarve`, `custom`, `import_nc` |

Setup tabs (Kiri:Moto set, plan item K8): `Job::tabs` (`SetupTabs`, from the project setup's
`tabs`). Planning (`setup_tab_points`, `lib.rs`) turns them into centres: the points given, and
`count` evenly round the part's outside loops at its bottom (`outline::tab_places`: a thin tool's
rest heights on a grid of at most about a million points, the loops traced as an outline's, each
its share by length); each given point is moved onto those loops' nearest point first (a click on
the part's side lands on its wall; one more than 10 mm off is dropped). In the app the setup's Tabs
line (`tree.js` `tabsPane`, `setupTabAt`: a ray onto the drawn part, its X and Y kept; within 3 mm
of one placed, that one removed). The tabs and the machine are in `job_key`, the plan cache's key for the whole setup:
changed, every operation is planned again. A cut-out with no tabs of its own gets them in its `tab_points` (not saved):
`contour` when it is outside and reaches the part's bottom (`cuts_free`), `outline` when it is
not inside only and its bottom reaches the part's (an outline that would take them but stops
above the part's bottom says so in a note: at the vise jaws' top, where `ops.rs` stops a new
outline on a block fitted tight, or at its Bottom); each makes a tab span where its path passes
nearest a centre (`outline::tab_spans`, within the tool and the offset). 3D roughing's cut-out
takes none: its raster clears beside the part to the floor, tabs and all, and the program says
so; keeping the raster out of the tabs to the block's edge is not done.
The app draws them: the plan result's `setup_tabs` (`setup_tab_marks`: each centre with its way
along the side and out from it, from `outline::tab_frames`) as boxes on the part
(`web/setuptabs.js`), brighter and through the part while the setup's Tabs line is open.

Ring finishing (Kiri:Moto set, plan item K5): `raster3d`'s pattern "rings" (`rings_on`,
`three_axis.rs`) samples the area (the X and Y ranges; with faces picked, where the tool rests on
them, `on_sel`) on a grid a third of the stepover (`rings_cell`), takes its exact Euclidean
distance transform (`edt`, by rows then columns) and traces rings at the stepover's multiples in
from the edge (`area_rings`, a `DistanceField` built from it), outermost first, each started
nearest where the last ended and cut by `masked_row` on the drop-cutter surface (the step-down
levels as the rows have). The rings are not tested against the faces again along them. Roughing
refuses it.

Pocket areas (Kiri:Moto set, plan item K4): `pickables::apply` merges a pocket's picks at one
top and depth (flat floors) into one region, the union of their outlines (`one_area`,
`offset::area`: the largest of the regions' signed distances, taken a hair out over the seams
where two touch and measured again from that outline); an `edge_loop` pick is an area from the
stock top down to its height. `Pocket::shaped` grows the area by `area_offset` and opens it by
`area_smooth` (shrunk that much more, grown back: corners rounded, anything narrower than twice it
gone) before any pocket strategy runs; `area_loops` (`three_axis.rs`) gives the walls' lap alone
(`walls_only`) or a `finish_cut` lap that far in before it. Adaptive, rectangle and part-floor
pockets leave the last two out, with a warning.

`outline` (`strategy/outline.rs`, Kiri:Moto's Outline, plan item K1) samples where the tool rests
on the part (the drop-cutter, the walls' stock to leave in the tool's radius) over a grid round it,
then at each level traces where the tool stands above it (marching squares, each crossing halved
onto the part to under a micron; a hair above the level, `FLOOR_TOL`, so a floor at the level's
own height has a clean edge; each segment's direction told by which corners are up, not by
the crossing points' geometry, which a level a hair from a grid row puts on the corners): loops
with the part on the right, clockwise round the outside,
counter-clockwise round holes. A hole is through when most of what is free inside it has no part
under it. The wide cut-out's passes are the same on the rest heights grown by each pass's
distance (`disk_max`). Loops are cut nearest first, in down `ramp_along`'s ramp (a loop narrower
than the tool's radius plunges), over tab spans round each outside loop at the tabs' top. It keeps
what it has cut (`Cleared`: the loops, and the lowest the tool came over each grid point) and
comes down by rapid only over a loop already cut no higher than the level above, the nearest
within a tool's width, then across to the new loop at that height (`ramp_down`): a level's loop is
not where the one above it was (a draft), so straight down over it the tool would catch the
sliver between. The registry's default bottom on a vise is the jaws' top when the tool round the
part would pass the block's Y faces. With no bottom set, the plan (`outline_within_reach` in
`lib.rs`) stops no lower than the tool reaches below the top (`collision::ToolBody`: the
stickout, or the neck when the shank is wider than the flutes, less `NEAR_MISS`), with a warning
where the part goes lower (full-35: on the knob's bar the holder went 6 mm into the stock).

`trace` (`strategy/trace.rs`, Kiri:Moto's Trace, plan item K2) follows edges picked on the part:
the pickable `edge_chain` (`pickables.rs`, `edge_chains`) is every run of mesh edges between two
different face regions, chained end to end (open) or round (closed), at any heights, at least
1 mm long, the 400 longest. Each edge is its own points (`paths`, X Y Z; a closed one ends where
it starts). On it, or moved beside it in XY (left or right as it runs; inside or outside a
closed one, by its winding) by the offset or the tool's radius: point by point with mitred bends
(an open edge, or one followed), or as a region's offset on the distance field (a closed one in
level passes). `follow` keeps each pass the edge's shape, lower by the depth so far; off, level
passes from its highest point (`levels`). Clearing inside a closed edge is `pocket_loops`. A
sloped pass is fed so Z never falls faster than the plunge feed (`descent_feed`). It is a
part-shaping type (`shapes_part`): what it cuts is what was asked for. A click in the view on a
face with several edges round it picks the edge nearest the click (`pickOf`, `web/tree.js`).

3D roughing's Kiri options (K3): `three_axis::Keep` is a grid of the part seen from above
(`part_top` at each point), its outside the cells reached from the border without crossing the
part. Where the stock is kept (within the tool's radius of the outside, `inside_only`; enclosed
cells with no part, `omit_through`) both clearing engines (`raster3d_on`'s `surf` and
`adaptive_rough`'s) hold the tool at the block's top, as they hold it above the jaws. `cut_out`
runs `strategy::outline` after the roughing, outside only, the roughing's step-down, stock to
leave and floor (no lower than the part, nor the jaws' top where Outline's default stops there:
`rough_cut_out_bottom`).

Which types an app offers depends on the setup; a `rotary_a` type needs a rotary axis about X. Indexed
3+1 plans a 3-axis type at fixed A angles.

**Adaptive 3D roughing's levels (`three_axis::adaptive_rough`, `with_flats`).** A level at each flat of
the part between the material's top and the floor (up-facing triangles at one height, at least the
tool's disc of them, their middles in the X/Y range and on the picked faces), raised by the floors'
stock to leave, and step-downs at most `step_down` apart spread evenly from the top to the first flat,
from each flat to the next and down to the floor (`levels` on each stretch): a pocket's floor between
two step-downs is cut to its own height, not left up to a step-down high, and no level is added just
under another (a whole level more of clearing: survey item 45's ridge was refused as too fine).

**Strategies (`strategy/`).** Each emits moves into a `Builder` (`toolpath.rs`). Surface work goes
through the drop-cutter (`dropcutter.rs`). `adaptive_finish.rs` plans both adaptive finishes on a grid of
the drop-cutter's surface: on a vise over X and Y, round the bar over X and the arc, unrolled, the last row
of cells beside the first (its module comment has the geometry). Between two passes `Ctx::go` links low (over the stock the operations before left, `REST_CLEAR` above it, across at the feed, down from there) where `Ctx::link_minutes` finds that quicker than up to the safe radius, over by rapid and down: round the bar the rapid's A turn is counted at the machine's A rapid rate (`max_rapid`, 1,800 deg/min on the Z1, against 21,600 deg/min to cut), most of a rapid link there; `Ctx::go` is shared with the vise, whose links are costed as they always were (a test holds its plan); the shank and the holder are kept over the stock beside the hop (`Rest::body`); the cost model ignored the turn until 2026-12-19 (Mar's impeller: 10 of the 72 minutes were rapids, 3.5 after; the cuts, the finish and the holder near misses as they were). `facing.rs` turns the upright tool off the axis about its ball's centre to face a wall (Y and A together), for rotary flowline on blade sides, rotary wall finishing (not where the ball spans the channel; the points between a pass's own posed as those are, `Facing::follow`'s `between`) and rotary adaptive finishing's steep levels (`follow_walls`; there each pose turned only as far as the shank and the holder stay clear, `Facing::clear`). How far each point is turned is the op's `lean` (`job::Lean`): `per_point` (the default, as it was) tries a whole, three quarters, half and a quarter of the turn at each point on its own (`Facing::pose`); `smooth` (`lean.rs`, the literature survey's item 3) poses a whole pass at once (`Facing::poses`): at each point the leans the part allows on a grid 2 degrees apart in lean (the axis's angle off the radius through the ball's centre, the same grid at every point), then a shortest path over (point, lean) with a cost for being off the wanted lean and one on the lean's change per mm, that change capped (20 degrees a mm, at least 2.5 between points), split where nothing reachable goes on, then constrained averaging within each point's run of allowed leans; the points between two a pass's own interpolate the lean (`Facing::pose_between`). Rotary adaptive finishing's steep levels are posed a run of cuts at a time (`smooth_runs`), and with `smooth` they are faced as long as the plan has room (`budget::over`), not only for its first half (`FACE_SHARE`). Rotary flowline's blade sides with `side_y: per_x` (survey item 4) work the side's Y out for each 2 mm stretch of X (`per_x_offsets`: `best_offset` on that stretch's `wanted` points, no faster than `Y_RATE` a mm), and `Side::y_at` gives it at any X; the passes' points are dropped there, and `Facing`'s calls take Y as a function of X (`facing::YAt`). With both sides, each side's surface and channels are sampled before any passes, and each side's passes end at one middle shared by the two (`mids`: the mean of the two sides' ball-centre angles at their own halfway, `A + atan(y / (z + r))` from the sampled rows, each side half a stepover past it, A by bisection), not halfway in its own A, which left a strip of floor uncut between them off the axis. Rotary flowline with picked faces and `passes: morph | geodesic` (survey items 5 and 6) is `field_finish.rs`: the picks welded and refined (`field.rs`: `FieldMesh::weld`, cropped to the X range, every face's longest edge split down to the stepover, red-green so the mesh stays whole), then a field on them: morph, harmonic (the cotan Laplacian solved with the two sides fixed at 0 and 1: the two longest boundary loops, else the one cut at its least and greatest X), as many levels as the widest place needs (the distance across along the edges, Dijkstra's); geodesic, the heat method's distance from the boundary (Crane 2013), a level each stepover. The level curves (`FieldMesh::levels`, each piece on its face) are resampled at the sample spacing; each point's ball centre is off its face along the normal, posed over the axis through it (up onto the part where that is under it), then turned by `Facing::poses` as the op's `lean` says; moves between are `Facing::feed`'s, the passes to and fro, the next fed to where it is near. `field.rs` is plain geometry (no tool): the cotan Laplacian and lumped mass, gradient and divergence, a Jacobi-preconditioned conjugate gradient solver with fixed values (no outside solver, so it builds for WASM), harmonic fields, heat-method distance, edge distance and level curves; the survey's curvature tensor is not in it yet. The finish test is made by `finish_test.rs` (the vise block: roughed with the flat; a flat bigger than

of cells beside the first (its module comment has the geometry). Round the bar a short move that falls more than twice its length is checked a quarter, half and three quarters along, and goes up, across and down where the surface stands over it (off a boss's edge the ball rolls down, then falls sheer). A narrow strip of it to cut (no wider than four spacings either side of its middle, three times as long as it is wide: a blade's tip picked) is cut along itself first (`along`): rings at even distances in from its edges on the surface, linked ring to ring. With faces picked, a cell is cut where the tool rests on them and lower on the rest of the part beside them (`faces_and_beside`, `rotary_finish::on_faces_only`; a rotary flowline's too, over the axis and on blade sides, its `Picked`): resting on their edge, which the face beside them shares, is rolling over it, not cutting them. A steep level's contour broken along that edge (a staircase across the grid) is joined piece to piece where one ends within `JOIN_CELLS` of the next's start (`joined`), not led in and out of each. A rotary flowline on picks lifts off them by `LINK_LIFT` and links to the next pass over the surface where it comes back onto them within `LINK_NEAR` (or four stepovers), the safe radius only beyond. `rotary_deburr.rs` puts the V-bit's tip `depth` below each edge and, where the edge's wall slopes away from the bit's axis, out over that wall by `depth` over the slope's tangent (on the wall, not buried under it), a run of its own each side of a corner where the wall turns. `rotary_wall.rs` runs the upright tool along each wall at its level; where the wall's line, found between two samples round the axis, has the tip above the level (on a blade that leans over its channel the drop jumps from the floor onto the blade's edge between them), the line is moved back towards the channel to where the tip is at the level and a little clear of such a jump (`settle`), and a stretch between two of its points is split where the tip rises off the level between (`along_wall`). `facing.rs` turns the upright tool off the axis about its ball's centre to face a wall (Y and A together), for rotary flowline on blade sides, rotary wall finishing (not where the ball spans the channel; the points between a pass's own posed as those are, `Facing::follow`'s `between`) and rotary adaptive finishing's steep levels (`follow_walls`; there each pose turned only as far as the shank and the holder stay clear, `Facing::clear`). The finish test is made by `finish_test.rs` (the vise block: roughed with the flat; a flat bigger than

of cells beside the first (its module comment has the geometry). `facing.rs` turns the upright tool off the axis about its ball's centre to face a wall (Y and A together), for rotary flowline on blade sides, rotary wall finishing (not where the ball spans the channel; the points between a pass's own posed as those are, `Facing::follow`'s `between`) and rotary adaptive finishing's steep levels (`follow_walls`; there each pose turned only as far as the shank and the holder stay clear, `Facing::clear`). How far each point is turned is the op's `lean` (`job::Lean`): `per_point` (the default, as it was) tries a whole, three quarters, half and a quarter of the turn at each point on its own (`Facing::pose`); `smooth` (`lean.rs`, the literature survey's item 3) poses a whole pass at once (`Facing::poses`): at each point the leans the part allows on a grid 2 degrees apart in lean (the axis's angle off the radius through the ball's centre, the same grid at every point), then a shortest path over (point, lean) with a cost for being off the wanted lean and one on the lean's change per mm, that change capped (20 degrees a mm, at least 2.5 between points), split where nothing reachable goes on, then constrained averaging within each point's run of allowed leans; the points between two a pass's own interpolate the lean (`Facing::pose_between`). Rotary adaptive finishing's steep levels are posed a run of cuts at a time (`smooth_runs`), and with `smooth` they are faced as long as the plan has room (`budget::over`), not only for its first half (`FACE_SHARE`). Rotary flowline's blade sides with `side_y: per_x` (survey item 4) work the side's Y out for each 2 mm stretch of X (`per_x_offsets`: `best_offset` on that stretch's `wanted` points, no faster than `Y_RATE` a mm), and `Side::y_at` gives it at any X; the passes' points are dropped there, and `Facing`'s calls take Y as a function of X (`facing::YAt`). With both sides, each side's surface and channels are sampled before any passes, and each side's passes end at one middle shared by the two (`mids`: the mean of the two sides' ball-centre angles at their own halfway, `A + atan(y / (z + r))` from the sampled rows, each side half a stepover past it, A by bisection), not halfway in its own A, which left a strip of floor uncut between them off the axis. The finish test is made by `finish_test.rs` (the vise block: roughed with the flat; a flat bigger than

Rotary flowline on blade sides starts a side's passes at its channel's edge, halfway between two channels' floors round the axis as that side's tool, off the axis in Y, sees them. With `tip_lands` (Blade tip lands in the form, review item C4) `Side::land_top` moves that start onto the land on top of the wall: the wall is the stretch round the channel's edge more than `wall_height` over the lowest at that X, the land runs from its highest point either way while the tip's line is no steeper than 45 degrees; with both sides each starts at the middle of the highest stretch (within 0.01 mm of the highest: both sides see that alike, where the land's edges they do not, the ball going down a face that leans out further than down one that leans under) and half a stepover past it, with one side at the land's far edge. The levels round a blade's end (`edge_wrap`) are cut with the tool over the axis, at the channel's edge and middle turned to where the side's ball had its centre (`A + atan(y / (z + r))`); off the axis the levels' origin is then walked round its A, in steps of `WRAP_PEAK_DEG`, towards that side's own blade (the turned edge falls short of it, towards the channel: about 10 degrees with an offset of 4 mm and more): down and across the floor while it is low, up while the tool over the axis rises, to the first top, and set at the middle of what is within half a stepover of it (a flat top is a chord, its corners higher than its middle); back the other way only where it starts high and falls towards the blade (past its top); at most `WRAP_PEAK_MOST` steps (48 degrees). Only an origin on the blade's side of the channel's lowest (below) is walked, so the first top that way is this side's blade's; one at or past the lowest (the turned edge more than half the channel short, on the neighbour's flank: none in the review's sweeps) keeps the wrap as before the fix, its origin, top and bottom as turned, the end asked there, with `wrap_end_faces` the fixed search. The levels go down to the lowest over the channel's own span, its two edges turned so, in steps of `WRAP_PEAK_DEG` (between close-pitched blades the turned middle stands on a blade's side, and at a large offset can stand past a crest, over the next channel); where that lowest is at the span's end towards the blade, downhill on that way, at most `WRAP_PEAK_MOST` steps, never the other way. Off the axis, where the origin is walked, whether the blade goes on past the end is asked at the walked origin only (the turned edge can stand on a longer neighbour's side); over the axis at the edge. Off the axis the wrap is also asked inside a channel that goes on past a blade's end (`ends_within`): a ball's radius past an end face, where whether the ball touches the face turns on the last bit, the channel's floor (its low stretch before it was widened to the walls' tops) shrinks to a sliver or a few, and the widened channel can go on across it to the one past the end or end there, like blades one way or the other by those last bits; each stretch of steps where the floor grows or shrinks more than twice is taken as an end there (the last X before it looking along +X, the first after it along -X), the passes as they were; a stretch that reaches the channel's own first or last X is left to that end, already wrapped there, so no end is wrapped twice. An end is left out where the blade goes on past it or where nothing is under the tool two ball radii and a sample past the channel's end (the part's own end). With `wrap_end_faces` (Wrap the blades' end faces in the form, review item C4) that second test gives way to one on each level: every point's tip in the X range, within the mesh's own X extent (`mesh.bounds()`, read only with the option on), something of the part under it (the tool dropped there finds more than the floor); the levels start at the blade's own top, not at the tool's height at the origin (the origin's A, the channel's edge as the side's tool saw it, is off the blade's middle plane with a Y offset typed, and an end face that leans back is lower over the origin than behind it): over the axis the origin is moved to the highest the tool rests at round its A (`WRAP_PEAK_STEPS` of `WRAP_PEAK_DEG` either way, kept at that fixed 12 degrees, the middle of what is as high; off the axis the walk above), at the origin's own X (not back along X: a blade whose tip rises away from its end would start the levels over the end's height, and none would reach round it); and the poses stay upright over the axis (no `Facing`), where turned to the nearest face they swung from one face of a thin, leaning blade's end to the other.

of cells beside the first (its module comment has the geometry). Rotary flowline's fillet pencil on blade sides finds the wall's foot at each X by the first point no steeper than 45 degrees (`Side::foot`), or with `fillet_find: rolling_ball` (`job::FilletFind`, survey item 8) where the tip's lines off the wall and off the floor meet (`Side::creases`), followed along X with a jump limit of a ball's radius (`rolling`), also on picks. Its passes on blade sides are spaced by `pass_spacing` (`job::PassSpacing`, review item C2): `by_fraction`, pass k of n at k/n of each X's own profile (the tip's line from the wall's top to the floor's middle, `Side::profile`), or `on_surface` (`surface_layout`): each pass the line a stepover from the front of what is cut so far, by the ball's centre in the part's frame (`profile_centre`) and its distance to the front's polyline along X, so square to the pass (the polyline ends with the channel, not gone on with past its last X, and a piece of it between two X whose points are more than four stepovers apart, `FRONT_TORN`, is not measured from: past a blade's end the last X's profile stands off its neighbour's, and a front bent there took the passes away from the channel's end one X at a time); a pass is at an X only where it fits before the profile's end (halfway to it where one step fits but not two), the second side's profiles end at the first side's last pass (`surface_meet`: both are half a stepover past the floor's middle; not with a Y or an A range; the plan does not know which moves the shank check will leave out after it, so the second side does not cut that pass where the first side's is left out), a stretch that cuts within 5% of the stepover of what was cut is dropped (`same_strip`), and the stretches, and the pencil pass after them from the channel's nearer end, are joined along the surface where one starts within four stepovers along X of where the tool is (`SURFACE_HOP`), else by a lift. `facing.rs` turns the upright tool off the axis about its ball's centre to face a wall (Y and A together), for rotary flowline on blade sides, rotary wall finishing (not where the ball spans the channel; the points between a pass's own posed as those are, `Facing::follow`'s `between`) and rotary adaptive finishing's steep levels (`follow_walls`; there each pose turned only as far as the shank and the holder stay clear, `Facing::clear`). The finish test is made by `finish_test.rs` (the vise block: roughed with the flat; a flat bigger than

of cells beside the first (its module comment has the geometry). Round the bar a short move that falls more than twice its length is checked a quarter, half and three quarters along, and goes up, across and down where the surface stands over it (off a boss's edge the ball rolls down, then falls sheer). A narrow strip of it to cut (no wider than four spacings either side of its middle, three times as long as it is wide: a blade's tip picked) is cut along itself first (`along`): rings at even distances in from its edges on the surface, linked ring to ring. With faces picked, a cell is cut where the tool rests on them and lower on the rest of the part beside them (`faces_and_beside`, `rotary_finish::on_faces_only`; a rotary flowline's too, over the axis and on blade sides, its `Picked`; rotary wall finishing's waterlines too, over the axis and facing the walls, off them lifted by its own `LINK_LIFT` and linked low within `LINK_NEAR`, or to the safe radius when facing the walls): resting on their edge, which the face beside them shares, is rolling over it, not cutting them. A steep level's contour broken along that edge (a staircase across the grid) is joined piece to piece where one ends within `JOIN_CELLS` of the next's start (`joined`), not led in and out of each. A rotary flowline on picks lifts off them by `LINK_LIFT` and links to the next pass over the surface where it comes back onto them within `LINK_NEAR` (or four stepovers), the safe radius only beyond. `rotary_deburr.rs` puts the V-bit's tip `depth` below each edge and, where the edge's wall slopes away from the bit's axis, out over that wall by `depth` over the slope's tangent (on the wall, not buried under it), a run of its own each side of a corner where the wall turns. `rotary_wall.rs` runs the upright tool along each wall at its level; where the wall's line, found between two samples round the axis, has the tip above the level (on a blade that leans over its channel the drop jumps from the floor onto the blade's edge between them), the line is moved back towards the channel to where the tip is at the level and a little clear of such a jump (`settle`), and a stretch between two of its points is split where the tip rises off the level between (`along_wall`). `facing.rs` turns the upright tool off the axis about its ball's centre to face a wall (Y and A together), for rotary flowline on blade sides, rotary wall finishing (not where the ball spans the channel; the points between a pass's own posed as those are, `Facing::follow`'s `between`) and rotary adaptive finishing's steep levels (`follow_walls`; there each pose turned only as far as the shank and the holder stay clear, `Facing::clear`). The finish test is made by `finish_test.rs` (the vise block: roughed with the flat; a flat bigger than

of cells beside the first (its module comment has the geometry). Round the bar a short move that falls more than twice its length is checked a quarter, half and three quarters along, and goes up, across and down where the surface stands over it (off a boss's edge the ball rolls down, then falls sheer). A narrow strip of it to cut (no wider than four spacings either side of its middle, three times as long as it is wide: a blade's tip picked) is cut along itself first (`along`): rings at even distances in from its edges on the surface, linked ring to ring. With faces picked, a cell is cut where the tool rests on them and lower on the rest of the part beside them (`faces_and_beside`, `rotary_finish::on_faces_only`; a rotary flowline's too, over the axis and on blade sides, its `Picked`): resting on their edge, which the face beside them shares, is rolling over it, not cutting them. Rotary finishing and rotary parallel do the same with `on_faces_by = "contact"` (survey item 2): `DropCutter::drop_split` drops the tool on the picked triangles and on the rest at once (one pass over the bin, the mesh's triangle order), and the tool is on the picks where theirs is higher by over 1e-6 mm; `rotary_finish_picked` also tests each move between two such points about every 0.2 mm, up over a stretch off them. A rotary flowline on picks lifts off them by `LINK_LIFT` and links to the next pass over the surface where it comes back onto them within `LINK_NEAR` (or four stepovers), the safe radius only beyond. `rotary_deburr.rs` puts the V-bit's tip `depth` below each edge and, where the edge's wall slopes away from the bit's axis, out over that wall by `depth` over the slope's tangent (on the wall, not buried under it), a run of its own each side of a corner where the wall turns. `rotary_wall.rs` runs the upright tool along each wall at its level; where the wall's line, found between two samples round the axis, has the tip above the level (on a blade that leans over its channel the drop jumps from the floor onto the blade's edge between them), the line is moved back towards the channel to where the tip is at the level and a little clear of such a jump (`settle`), and a stretch between two of its points is split where the tip rises off the level between (`along_wall`). `facing.rs` turns the upright tool off the axis about its ball's centre to face a wall (Y and A together), for rotary flowline on blade sides, rotary wall finishing (not where the ball spans the channel; the points between a pass's own posed as those are, `Facing::follow`'s `between`) and rotary adaptive finishing's steep levels (`follow_walls`; there each pose turned only as far as the shank and the holder stay clear, `Facing::clear`). The finish test is made by `finish_test.rs` (the vise block: roughed with the flat; a flat bigger than

of cells beside the first (its module comment has the geometry). Round the bar a short move that falls more than twice its length is checked a quarter, half and three quarters along, and goes up, across and down where the surface stands over it (off a boss's edge the ball rolls down, then falls sheer). A narrow strip of it to cut (no wider than four spacings either side of its middle, three times as long as it is wide: a blade's tip picked) is cut along itself first (`along`): rings at even distances in from its edges on the surface, linked ring to ring. With faces picked, a cell is cut where the tool rests on them and lower on the rest of the part beside them (`faces_and_beside`, `rotary_finish::on_faces_only`; a rotary flowline's too, over the axis and on blade sides, its `Picked`): resting on their edge, which the face beside them shares, is rolling over it, not cutting them. A steep level's contour broken along that edge (a staircase across the grid) is joined piece to piece where one ends within `JOIN_CELLS` of the next's start (`joined`), not led in and out of each. A rotary flowline on picks lifts off them by `LINK_LIFT` and links to the next pass over the surface where it comes back onto them within `LINK_NEAR` (or four stepovers), the safe radius only beyond. `rotary_deburr.rs` puts the V-bit's tip `depth` below each edge and, where the edge's wall slopes away from the bit's axis, out over that wall by `depth` over the slope's tangent (on the wall, not buried under it), a run of its own each side of a corner where the wall turns. `rotary_wall.rs` runs the upright tool along each wall at its level; where the wall's line, found between two samples round the axis, has the tip above the level (on a blade that leans over its channel the drop jumps from the floor onto the blade's edge between them), the line is moved back towards the channel to where the tip is at the level and a little clear of such a jump (`settle`), and a stretch between two of its points is split where the tip rises off the level between (`along_wall`). `facing.rs` turns the upright tool off the axis about its ball's centre to face a wall (Y and A together), for rotary flowline on blade sides, rotary wall finishing (not where the ball spans the channel; the points between a pass's own posed as those are, `Facing::follow`'s `between`) and rotary adaptive finishing's steep levels (`follow_walls`; there each pose turned only as far as the shank and the holder stay clear, `Facing::clear`). The finish test is made by `finish_test.rs` (the vise block: roughed with the flat; a flat bigger than

of cells beside the first (its module comment has the geometry). Round the bar a short move that falls more than twice its length is checked a quarter, half and three quarters along, and goes up, across and down where the surface stands over it (off a boss's edge the ball rolls down, then falls sheer). A narrow strip of it to cut (no wider than four spacings either side of its middle, three times as long as it is wide: a blade's tip picked) is cut along itself first (`along`): rings at even distances in from its edges on the surface, linked ring to ring. With faces picked, a cell is cut where the tool rests on them and lower on the rest of the part beside them (`faces_and_beside`, `rotary_finish::on_faces_only`; a rotary flowline's too, over the axis and on blade sides, its `Picked`; rotary wall finishing's waterlines too, over the axis and facing the walls, off them lifted by its own `LINK_LIFT` and linked low within `LINK_NEAR`, or to the safe radius when facing the walls); a rotary deburr's picks keep its edges to theirs, one of an edge's two faces picked, `face_mask`; a rotary pocket's keep its cells to those where the tool's drop on the picks alone meets them: resting on their edge, which the face beside them shares, is rolling over it, not cutting them. A steep level's contour broken along that edge (a staircase across the grid) is joined piece to piece where one ends within `JOIN_CELLS` of the next's start (`joined`), not led in and out of each. A rotary flowline on picks lifts off them by `LINK_LIFT` and links to the next pass over the surface where it comes back onto them within `LINK_NEAR` (or four stepovers), the safe radius only beyond. `rotary_deburr.rs` puts the V-bit's tip `depth` below each edge and, where the edge's wall slopes away from the bit's axis, out over that wall by `depth` over the slope's tangent (on the wall, not buried under it), a run of its own each side of a corner where the wall turns. `rotary_wall.rs` runs the upright tool along each wall at its level; where the wall's line, found between two samples round the axis, has the tip above the level (on a blade that leans over its channel the drop jumps from the floor onto the blade's edge between them), the line is moved back towards the channel to where the tip is at the level and a little clear of such a jump (`settle`), and a stretch between two of its points is split where the tip rises off the level between (`along_wall`). `facing.rs` turns the upright tool off the axis about its ball's centre to face a wall (Y and A together), for rotary flowline on blade sides, rotary wall finishing (not where the ball spans the channel; the points between a pass's own posed as those are, `Facing::follow`'s `between`) and rotary adaptive finishing's steep levels (`follow_walls`; there each pose turned only as far as the shank and the holder stay clear, `Facing::clear`). The finish test is made by `finish_test.rs` (the vise block: roughed with the flat; a flat bigger than

of cells beside the first (its module comment has the geometry). Round the bar a short move that falls more than twice its length is checked a quarter, half and three quarters along, and goes up, across and down where the surface stands over it (off a boss's edge the ball rolls down, then falls sheer). A narrow strip of it to cut (no wider than four spacings either side of its middle, three times as long as it is wide: a blade's tip picked) is cut along itself first (`along`): rings at even distances in from its edges on the surface, linked ring to ring. With faces picked, a cell is cut where the tool rests on them and lower on the rest of the part beside them (`faces_and_beside`, `rotary_finish::on_faces_only`; a rotary flowline's too, over the axis and on blade sides, its `Picked`; rotary wall finishing's waterlines too, over the axis and facing the walls, off them lifted by its own `LINK_LIFT` and linked low within `LINK_NEAR`, or to the safe radius when facing the walls); a rotary deburr's picks keep its edges to theirs, one of an edge's two faces picked, `face_mask`; a rotary pocket's keep its cells to those where the tool's drop on the picks alone meets them: resting on their edge, which the face beside them shares, is rolling over it, not cutting them. A steep level's contour broken along that edge (a staircase across the grid) is joined piece to piece where one ends within `JOIN_CELLS` of the next's start (`joined`), not led in and out of each. A rotary flowline on picks lifts off them by `LINK_LIFT` and links to the next pass over the surface where it comes back onto them within `LINK_NEAR` (or four stepovers), the safe radius only beyond. `rotary_deburr.rs` puts the V-bit's tip `depth` below each edge and, where the edge's wall slopes away from the bit's axis, out over that wall by `depth` over the slope's tangent (on the wall, not buried under it), a run of its own each side of a corner where the wall turns. `rotary_wall.rs` runs the upright tool along each wall at its level; where the wall's line, found between two samples round the axis, has the tip above the level (on a blade that leans over its channel the drop jumps from the floor onto the blade's edge between them), the line is moved back towards the channel to where the tip is at the level and a little clear of such a jump (`settle`), and a stretch between two of its points is split where the tip rises off the level between (`along_wall`). `facing.rs` turns the upright tool off the axis about its ball's centre to face a wall (Y and A together), for rotary flowline on blade sides, rotary wall finishing (not where the ball spans the channel; the points between a pass's own posed as those are, `Facing::follow`'s `between`) and rotary adaptive finishing's steep levels (`follow_walls`; there, and in rotary wall finishing, each pose turned only as far as the shank and the holder stay clear, `Facing::clear`). Rotary wall finishing off the axis also keeps the upright tool up where its shank or holder, each dropped as a flat cylinder at the offset, would meet the part (on a grid round the axis, each widened by what the part turns between points, `body_grow`), or the stock the operations before left on it (each that much wider and starting that much lower: the largest `leave_radial`, `leave_xy` or `leave_z` before it, `prior_left`), and with faces picked searches for its passes only within `PICK_MARGIN` of them. Rotary finishing and parallel on picks (`rotary_finish.rs`) break a pass where the ball's side stands against an unpicked wall; the planned path is then passed through `strategy/finish_links.rs` (`link_pieces`, called from `finish_links` in `lib.rs` through the same `cleared_path` as the flowline's clearing, with its own cache key): each lift to the safe radius and plunge down to the next piece within `GAP_MAX` (8 mm of travel) becomes a hop to `HOP` (0.75 mm) over the highest of the part (`DropCutter`, the whole part, so never through an unpicked face) and the stock the operations before left (`stock_top`, as an upper bound: the finish's own cuts only lower it) sampled every 0.2 mm along it, then across at the pass's feed (a feed move: the program check refuses X/A rapids below the safe radius; tested as the rapid it would be) and down at the plunge feed from there; a hop whose shank or holder meets the stock or whose ball (0.5 mm wider) takes stock by rapid is tried 0.5, 1, 2 and 4 mm higher, then falls back to `flowline_reach::enter` (the safe radius, a rapid down to the lowest clear height, the dive), then to the planned moves. The samples along a hop are 0.2 mm apart at the outermost radius of the part and the stock; the shank and holder are checked against the stock map only (the part is the drop-cutter's: the ball swept over it), and while a `YOffset` is on the lifts stand as planned (the checks are made over the axis). The plain rapid up is kept: `flowline_reach::lift` would feed the flute length up wherever the stock map, which has not the finish's own cuts, holds stock at the pose. Rotary flowline's planned path is then passed through `strategy/flowline_reach.rs` (`keep_shank_clear`, called from `flowline_shank_clear` in `lib.rs`: the plan cache keeps the path as planned, and the path as cleared of the stock the moves before it left under a key of both, so an edit to an earlier operation clears it again and nothing else). The bar as the operations before it left it (`check_stock`: the holder and shank check's own grid, 0.3 mm by 2 degrees, 0.4 mm stamps, every move and the tool offset in Y as the check has them) is cut by the path's moves one by one. That grid cannot hold the stock between the bar's last cell centre and an end face once that centre is cut (up to a cell; a cell whose centre is past the bar's end is empty): the skin a pass leaves at the bar's front when it ends a ball's radius and a little from it is kept apart (`Skins`: a row 0.06 mm thick at each end face inside the grid, started as the grid has the bar's last row, cut by the same moves) and a rapid down and the way in's rapid are tested against it as well. Nor can it hold stock narrower than a cell between two cuts (a sliver between the holes earlier passes' plunges left at the end they start from, or a skin an earlier operation left at a face): a rapid down, and the way in's rapid, that the grid and the skins find clear is tested again on a patch of stock just round it (`strategy/flowline_slivers.rs`, `Slivers`: cells 0.05 mm along X and round the axis at the bar's radius, made from the bar as it came, `flowline_reach::Before` from `check_stock`, cut by the moves before and the flowline's own kept so far that come near it, listed by X in 0.5 mm bins, the tool every 0.1 mm along each; the cells the rapid's ball would go more than 0.05 mm into are the only ones cut, and the test stops once none of them stands above it); where it goes into stock there, the way in also tries a hover just over the stock it found. Moves clear of that stock alone are known clear (it only shrinks), so a path with none flagged and no rapid down to below the safe radius is left as it is (a rapid down is tested on the stock the moves before it left, flagged or not: its ball, the lead-in (`lead_in_mm`, 0.5 mm) wider, that takes stock leaves it out, a pass's entry rapid to the lead-in over its start among them; on blade sides the generator's own entry rapids stop the lead-in over their start too, over the axis they stay 0.5 mm); each cutting move whose tool body (`collision::ToolBody`, flutes 0.05 mm shorter, shank, neck and holder 0.02 mm fatter, as a margin) would go into the stock by more than `CONTACT_TOL`, tested every 0.25 mm along it with `collision::contact_radial`, is left out (a rapid down whose shank or holder would is too). The tool goes up to the safe radius there (the first flute length of a lift that takes stock at the plunge feed). Where the next move kept starts it comes down again (`enter`): from the safe radius by rapid to the lowest height (the lead-in over the start, then those of `HOVER`, or just over the stock inside the wide ball's footprint there, `stock_top`) where the shank and holder are clear and the rapid, its ball the lead-in wider (0.5 mm: `lead_in_mm`, and the fillet pencil pass's own, `pencil_lead_in_mm`, also 0.5: the flowline puts comments round the pencil passes, `PENCIL_ON` and `PENCIL_OFF`, which `keep_shank_clear_with` reads and takes out, and the generator's own entry rapids stop that far over the start too; the cutter widened as it is shaped, the stock copied for the test as far either side as its radius), takes nothing, then at the plunge feed with the shank and holder clear all the way (the ball cutting on the way down is how the passes' own entries come down); with no such way the move is left out too (a separate warning), never plunged from the safe radius through the stock. A piece such a way in makes (the cuts kept after it, until the tool goes up again or a move is left out) is short where its cuts together are shorter than a quarter of its plunge and than the ball's radius (`SHORT_SHARE`); a short piece that starts within a tenth of the ball's radius of where an earlier short piece ends (`MERGE_GAP`) is cut on from that one at the feed, with no way in of its own (`Merges`: chains in the path's order, each within one span between the generator's comments (`PENCIL_ON` and the like; a piece that runs on past one, as a pass into its pencil, is in none) and never headed by a piece that is only its plunge, found in a first round of the moves; the moves are then made again from the stock as it was, each chained piece where its chain's head ends and not where it was, every link and move tested for the shank and holder on the stock as it is there; a chain whose next piece is not clear is cut on only up to it, in a round more, at most `MERGE_ROUNDS`, else the first round stands; after a chain the tool goes up where it ends, straight up, before the head's own retract; `Reach::merged` counts the ways in saved). As `travel` measures it the gap is not the exact distance between two poses turned to face a wall on blade sides; the link across it, at the feed, goes into the surface no more than about d²/(8R) for a gap d over a surface of radius R. A short piece is never left out: its plunge finishes the part under it. A rapid down after moves left out is left out too (`left_out_end`), the tool staying where it is, and the move after it comes in by the way in to its own start (a plunge straight down from the rapid's end: to the plunge's end), so no feed move ends in the air. The dives and lifts are safe against the part because every flowline pose is a drop result along machine Z at its own Y; a strategy that feeds the pass other poses must add a part check. The cleared path's cache key hashes the moves before it as numbers (`left_stock_key`) with the shapes of their tools. The stock the flutes cannot reach stays uncut and a warning gives the flutes (or stickout) that would. The pass is not the 3D confirmation the check ends with (`confirm_in_3d`: a tri-dexel of the whole bar, too slow to plan with): the radial map reads a pocket cut from the side as solid, so a move the check would pass may be left out (the other way round should not happen). The builder's exit state stands because the path's last move is a rapid at the safe radius, which is never left out. The finish test is made by `finish_test.rs` (the vise block: roughed with the flat; a flat bigger than
the ball, or one that leaves too much between the domes, followed by a rest roughing with the ball) and
`finish_bar.rs` (the bar), its grades turned into a profile by `finish_profile.rs`; `pick` takes the one tested
on the setup's own axis first. Rest operations work on the stock the operations before
them left (`dexel.rs` on a bar, a heightmap in a vise). Rest finishes cut only where their tool reaches deeper than an earlier finish's bigger one (`rest_tool`): the 3D raster by the bigger ball's envelope (`RestFinish`), a rotary flowline where its tip goes lower than the bigger ball's at the same X and A. `awindow.rs` cuts a rotary operation that otherwise goes all the way round to its `a_range` (`Operation::a_window`): its feed moves kept within the window, the tool lifted to the safe radius between (lib.rs, right after the strategy). `ywindow.rs` (Mar, 2026-12-17) does the same for rotary flowline's `y_range` (the machine Y of the tool's centre line), after the A window: a pose below the safe radius outside it is left out, the tool lifted over the stretch and back down past it; the strategy already keeps each side's Y and the turns facing the walls (`Facing::y_lim`) inside. `order.rs` (survey item 7) orders pieces in a tour short as a whole: nearest next, then Or-opt (runs of one to three pieces moved to where they add least, pieces that may be cut either way turned round where shorter); the caller gives the cost between two ends. Operations with `order: tour` (`job::ChainOrder`) use it: the adaptive finishes for their chains of levels on steep walls (`steep`), rotary deburr for its runs along the edges (cost: the rapid along X and A together, degrees as mm). `smoothing.rs` thins moves within a
tolerance; `budget.rs` bounds the work, so a setting far too fine fails in seconds with a reason (adaptive finishing, whose slider reaches a 2-micron scallop, has a larger limit: `op_limit`). The finish

them left (`dexel.rs` on a bar, a heightmap in a vise). Rest finishes cut only where their tool reaches deeper than an earlier finish's bigger one (`rest_tool`): the 3D raster by the bigger ball's envelope (`RestFinish`), a rotary flowline where its tip goes lower than the bigger ball's at the same X and A. `awindow.rs` cuts a rotary operation that otherwise goes all the way round to its `a_range` (`Operation::a_window`): its feed moves kept within the window, the tool lifted to the safe radius between (lib.rs, right after the strategy). `ywindow.rs` (Mar, 2026-12-17) does the same for rotary flowline's `y_range` (the machine Y of the tool's centre line), after the A window: a pose below the safe radius outside it is left out, the tool lifted over the stretch and back down past it; the strategy already keeps each side's Y and the turns facing the walls (`Facing::y_lim`) inside. `smoothing.rs` thins moves within a
tolerance; `budget.rs` bounds the work (surface queries, moves kept, and adaptive clearing's grid cells, a quarter unit each), so a setting far too fine fails in seconds with a reason (adaptive finishing, whose slider reaches a 2-micron scallop, a rotary flowline over the blades' sides facing the walls, 549 million on Mar's impeller at a 0.4 finish, and rotary wall finishing with the tool off the axis have a larger limit: `op_limit`). The finish
slider (`finish`) is turned into a spacing, and with a finish profile a feed, before a strategy sees the
operation (`finish_profile::driven`); adaptive finishing, which spaces each place its own way, does it itself. On a vise it also
tightens the point spacing and the tolerance to the scallop; on the 4th axis, whose moves are split where the surface
rises above them, only the tolerance, and to the scallop at most (finer, the impeller's flowline ran past the budget).

How far a 4th-axis feed move may stand off the surface (review item C5): `rotary_finish::refine` (rotary parallel, rotary flowline over the axis and its links on picks; also rotary roughing and rotary wall finishing, always one-sided there) and rotary flowline's `Side::feed` (blade sides) split a straight move between two points on the surface, checked at its quarter points, where the surface rises more than `tolerance` above it (a gouge). With `two_sided_tolerance` (`rotary_parallel` and `rotary_flowline`, off by default) they take a `Chord { tol, two_sided, keep }` and split also where the surface falls more than `tolerance` under the move (it stands off the part there, a chord across a convex stretch of the tip's path: round a flat, across a groove), the new point on the surface, only where both ends of the move are on the surface within `tolerance` (a lead-in or a stretch held clear of a wall is not brought down) and the move is longer than `Chord::SHORTEST` (four) tolerances (a chord that short off by more is across a jump, not round a curve: where the tip's height is torn at a blade's end face every half was off again, and op_impeller's flowline split to the depth limit had 16 times the moves); `Side::between` (the points `Facing::follow` adds between two turned poses with `follow_walls`, and the picks' boundary search) puts its point on the surface either way where both its ends are on it, not only up onto it. On picks (`keep`), a move is split, or a point put, down onto the part only where the ball there rests on the picks alone (rotary parallel: inside, and higher on the picked triangles than on the rest by `DropCutter::drop_split`, the mask given with the option in either `on_faces_by`; the flowline over the axis: its `on`, `on_faces_only` and clear of the walls beside; blade sides: `Picked::on`), never onto an edge the picks share with an unpicked face (Mar, 2026-12-17: never overmachine into what is not picked); a rise is split as before. Left one-sided with the option: the edge wrap's levels (each at one height round a blade's end), and the flowline over the axis's low links between two stretches on picks (held `LINK_LIFT` over what is not picked). The stepover links between blade-side passes and the fillet pencil keep it (tested clean, a few more moves). Off, every move is as before.

Links between cuts (survey item 27): the 2D operations (`face`, `pocket`, `contour`, `engrave`,
`vcarve`) take `link`. `retract` (the default) is the old code, up to the safe height every time.
`stay_down`: a shaped pocket goes from loop to loop along the floor where every point of the way is
inside the outline, clear of its walls and islands, and within a stepover of a loop already cut at
that level (`three_axis::Linker`), else hops just over the level before; a rectangle, a contour
without leads and a closed engraving go down from where the last level ended; facing comes back the
way it went; facing to the stock's edges hops just over the part along the way (its drop cutter) and
the level before; an open engraving cuts back along its groove; between engraved paths and V-carve
spans a hop goes just over the stock's top (`strategy::HOP`, 1 mm). A hop is up and down in rapid
Z and across at the air feed (a rapid across, below the safe height, is a low rapid to the G-code's
check), taken only where it is quicker than going by the safe height; else the old way.

**In-process stock for 2D vise operations (`lib.rs`, `strategy/three_axis.rs`).** A face, pocket,
contour, drill or bore with `in_process` on, after cuts in the setup (or on a stock carried in), is
planned once and, where its moves start above the highest material the moves before left in their way
(`material_in_way`), again with the levels wholly above that left out (`MaterialGuard`, `levels`). A
face or pocket also gets the block those moves left (`InProcessGuard`: its heightmap, and each cell's
highest material within the tool's radius plus a cell and a half), so each of its passes at a level
cuts only where material stands more than `IN_PROCESS_TOL` above it (`rest_runs`): a stretch runs from
the last sample in the air before the material to the first after it, air shorter than four tool
radii between two stretches is fed through, and each stretch starts from above, in the air, at the
plunge feed (the first, where the pass starts in the material, by the pass's own way in). Zigzag
facing and rect pockets, offset loops (outline pockets, faces bounded by a face, pockets to the
part's floor), rows of facing to the stock's edges and adaptive pockets' wall laps cut so; an
adaptive pocket clears only the cells where the block stands above the level (`standing`). With
nothing cut before (or the material all along a pass) a pass is planned byte for byte as before.
Such an operation's `Move::Operation` carries `on_stock_from`: the first operation whose cuts it
planned around (the program's first, or the setup's first when it saw the programs before); so does a
rest roughing (`cuts_rest`), which cuts only what they left, and an operation whose top is set down in
the stock (`set_down_in`) after any cut in the setup, on a block or a bar. A named
NC export posts the operations as planned for the setup (`export::splice`), so one that holds it
without one of those (and with no export before it holding it, the exports run in their order) would
cut stock it took for air: `export::left_out_of` names them (on a block in the vise only those whose cuts it comes near), and the app does not write that export but
says which operation to tick (`exports_json`'s `refused`).
A setup's NC exports can be several packs (`Setup::packs`), each planned, simulated and checked by itself.
The engine knows nothing of it: `web/packs.js` (`inPackOrder`) gives it the setup shown as the pack shown
runs, and every setup before it as the pack that carries its stock on (`carry_pack`) runs: the pack's
exports as the setup's outputs, in their order, the operations only another pack has left out, those in
no export after them (not in the stock carried on, when there are several packs). In `app.js`
that is the first step of `effective`, so the plan, the simulation, the checks and the badges are all of
the same pack; `result.pack` says which one the results are of, and what the page keeps by setup it keeps
by pack (`slotOf`). The plan cache is by operation, so what does not change between packs is not planned
again. The first pack does the same once its exports are not in the operation list's order
(Mar, 2027-01-02: "Yes, in every pack"); while they are, the project goes to the engine untouched.

**A top set down in the block (`lib.rs`, `stock_above`).** A bore, a pocket, a contour or an outline on a
vise (each picked region, a rest pocket and a probe feature too) whose `top` is below the block's is planned
once from its top and taken back, and the highest stock the moves before left under the tool along it is
looked up (`highest_within`, a cell inside the tool's radius, so the walls of an earlier cut beside it do
not count, nor a skin thinner than about a cell, at most 0.25 mm, left on them: that is cut at full depth,
as a finishing pass is). The block is simulated once an operation (`BlockLeft`), then only cut on by its own
holes and regions before, on an allowance of its own and not the operation's budget; where it is too much
even at cells of half the tool's radius it is not looked for, with a warning. The programs before
count too: kept apart for this (`Ctx::left`), as what else the planner does with them (`Ctx::prior`) is
only for the jobs that had them before. Where that stands above the top, the operation goes down through it first: a pocket's levels start from it at its step down
(`pocket_levels`), a bore's helix starts over it at its pitch, each hole from its own. Where nothing does
(faced or cleared before), it is planned from its top, byte for byte as before. This does not depend on
`in_process`: the plan depends on the cuts before it (its cache key has them, and it carries
`on_stock_from`). A pocket to the part's floor (`follow_floor`) starts at the block's top.
On a bar (`bar_at`: the bar in 3D over the operation's box, looked at once an operation) a pocket, a bore
and a drilling are measured inside their outlines (`bar_over`, `bar_over_holes`), a contour along its own
cuts, planned from its top and taken back (`bar_over_along`). A bore's helix and a drill's pecks start from
there, and a contour (on a vise too) is planned as one that much taller with the same bottom (`raised`), so
its levels, ramps, leads and tabs need nothing of their own. An outline (a vise's) goes round each
loop that comes down through that stock at every step from there (`down_through`; a loop where the level
above it went round does not): the part's walls above its top are not traced. Less than `BAR_KNOWN` (0.06
mm) above the top does not count; on a bar carried in or not round, known on a map round the axis
(`bar_blur`), `BAR_MAP_KNOWN` (0.1 mm). The other operations with a `top` start at it: on a vise `guard_descents`
stops their rapid 0.5 mm over the stock and feeds down, with a warning.

**Selecting geometry.** `geometry.rs` splits a model into face regions with stable ids; `pickables.rs`
recognises features (holes, round bosses, pockets, faces, edge loops, edge chains at any heights, bands) and fills an operation's fields

recognises features (holes, round bosses, pockets, faces, edge loops, closed vertical walls (`pickables/wall.rs`: a
contour traces one, outer or inner, down to its foot; an outer one over the part's whole height is its outline instead,
cut out through), bands) and fills an operation's fields
from them (a thread mill: a hole inside, by its tap drill; a boss outside, at its size, warned when what is beside it
leaves the tool no `room`; when planned on a vise it comes down and goes in on the side open furthest out on the
block as the operations before it left it, as far out as that is open; a flat face for facing or a pocket: bounded by
its outline, what stands up in it kept out as islands, its holes and lower openings cut over, `islands_up`); `surface.rs` picks finer than faces (patches, grow, brush; offered on the operations `PAINTABLE` in `web/surfacepick.js` lists: the raster, waterline and the rotary finishes (parallel, flowline), rotary adaptive finishing among them). `replace.rs` finds picks
again on a new version of the part (`resolve`), and where the part is after it moved or turned (`moved`:
each pick's feature as it was, then the one of the same faces where it is). Either way the operation is derived again from the features found, but a plain field the person changed from what the picks gave (`merge`: worked out again from the saved signatures, `as_picked`) stays theirs: a typed spot depth is not reset to the hole's. Coordinates typed by hand are an Advanced option.
An operation's `picks` tell three things apart: picked (their signatures), never picked or not known (absent: typed
coordinates, older projects: planned by them), and every pick removed (`[]`, kept in the file): a type that needs a
pick is then not planned (`ProjectOp::cleared`, `cleared` in `web/tree.js`) until it is picked again or coordinates are typed.

**Where the machine is (`post.rs`, `State::known`).** The post tracks which of X, Y, Z, A the
program has written since it began, since the last tool change (its length probe leaves the machine
anywhere) and since the last stop (the operator may jog). Until an axis is written its place is
unknown: a rapid across (rotary `Rapid` with X, 3-axis `Rapid3` with X or Y) first goes to its
height (the program's last Z, else the safe height); a feed move (`Plunge`, `Cut`, `Line3`, a
drilling cycle) is preceded by `settle`: up to the safe height, across to where the move starts,
back down. A `Line3` with no start at all (the program's first motion) comes down on its end from
the safe height.

**Feed cap (`post.rs`, `Machine::cap_feed`).** `MachineProfile::max_feed` (the controller's cap, 4000
mm/min on the Z1) is copied to the post's `Machine::max_feed` when a profile is loaded, and the post
holds every F it writes to it (all feed moves, arcs and canned cycles; not inverse time). A move whose
F, as the controller reads it (a turn alone in deg/min, X-Y-Z-A moves by the feed mode), would pass
the cap is written at the cap, so the G-code and `estimate.rs` (which reads it) agree on the time.
`profiles::check_limits` still warns that the planned feeds reach higher.

**Work zero (`work_zero.rs`).** Where X0 Y0 Z0 of a setup's programs is: an anchor on the stock, the
part or a picked point of the model (kept in the model's own coordinates), plus a typed offset.
`plan_program` works it out and hands it on as the toolpath's `post.origin`; only `post.rs`
(`shift_work_zero`) and the verifier's safe height read it. Moves, the simulation and the plan
cache's key never depend on it. On the 4th axis it stays on the rotation axis (X only). A new vise setup is
anchored to the stock's top lower left corner (`vise_default`); one without an anchor (older files)
is never given one. The web
app's side is `web/wcs.js`: the pane, the triad, and picking in the view.

**Pockets by their rim (`pickables/rim.rs`, `strategy/pocket_floor.rs`).** A pocket whose floor is not
flat (filleted, domed, sloped, stepped, or between sloped walls).

- *Found:* an opening in an up-facing face (triangles at one height, whatever smooth region they are
  part of; or an up-facing region that is not flat) whose edge falls all the way round, with all the
  surface reached from it without crossing it again. Reaching the face itself: it goes through, not a
  pocket. Round holes in it are left out (they are drilled). Its outline is the opening's, its top the
  rim, its depth to the lowest point.
- *Beside the flat ones:* what the recogniser of flat floors finds is untouched (ids, labels,
  numbers), so saved projects' picks and replaced models match as before. A rim pocket is added only
  where no flat floor reaches the walls (99.5 % of the opening). A chamfered or rounded rim over straight
  walls is still a flat pocket, and a round hole with a drill point or a countersink a hole. Where both are
  found (a filleted floor whose flat is a face of its own, as in STEP) both are in the list, the rim's first:
  what a click on that floor picks. On a pocket operation a second click on the floor of a pocket just picked takes its floor face alone in its place (`floorOf` in `web/tree.js`: bounded by the floor's outline, cut from the stock's top down to it; Mar: "pocket can't pick only the bottom face"), and a third unpicks it; what lights under the pointer is what the click would take. A rim pocket has a `floor_kind` in its data ("curved", "sloped", "stepped",
  "drafted") and a flat one none; `replace.rs` matches a pick only with one of the same kind.
- *Planned:* picking one sets the operation's `follow_floor` (and its regions'). At each level the tool's
  centre may stand a radius in from the outline where the drop-cutter, over the part inside the
  outline, rests no higher than the level (less the floor's stock to leave). That area is traced on a
  grid of 0.1 mm or less, each crossing found to a micron or two, and cleared by the flat pocket's
  offset loops, or adaptively, with its own outline as the last lap. Flat parts of the floor get a level
  of their own. Steps a step-down high are left for a finish (the pick's note says so). A flat
  pocket is planned as before, byte for byte; only on a bar, indexed, with the bar standing above its rim
  (`bar_over` in `lib.rs`: the 3D stock the moves before left, in its outline) it is cleared down to the rim first.
  An adaptive pocket's wall laps (traced on its clearing grid, 0.26 mm for a 3.175 tool) are kept a tool's
  radius from the walls all along by `offset::keep_clear`: points moved out to it, points added where a
  straight move would cut across a corner of the part standing into the pocket, and where the lap bends
  its points stand the smoothing's tolerance farther out, since the smoothing after (chords, blends)
  always cuts the inner side of a bend.
  A rim pocket on a bar starts at the same measure.
- *Open at the part's side (`pickables/open.rs`):* from a flat level, all that hangs from it and is seen from
  above, up to the part's outer sides (upright, or drafted up to 27 degrees either way, the outside beyond them in the plan; an opening through the
  part is not the outside), chamfers along them left out. Its edge seen from above is the outline, each part of
  it the rim, a wall that goes on up, or open (`open` in its data). Walls must face each other across it: a
  shoulder or a corner step is not a pocket. Its floor can be flat (`floor_kind` "flat"): it is cleared
  to the part's floor like the others. Picked, the open edges are moved out 1.5 tool radii, the walls carried on,
  so the tool runs past the side.
  A run of open edges round the part's corners, with little wall, is a terrace beside the level, not a pocket.
- *Its rim over a step (`open.rs` too):* a closed pocket between a level and walls that go on up past it is found
  from the lower level; its top is the highest of them (`rim_low` the lowest), so it is cleared a
  step-down at a time from there, the levels kept above the part as ever. A flat-floored one is also found from
  its floor, as before (its top the lowest wall): both are in the list, this one first.
- *Through, or into another cavity:* what the rim's flood would leak out of is taken as what is in the opening seen
  from above, not what looks down. Its own walls ending on a face that looks down: `through`, its depth to where
  they end and, picked, 0.2 past it (`BREAKTHROUGH`). An opening in its floor is left out of it (down to
  where that opens) and is a pocket of its own. Round holes stay holes. The Detected list leaves the through
  ones out (a honeycomb has hundreds): they are picked on the part.
- *An STL whose rim is rounded over smoothly* has its top and its pocket as one face. Such a pick has `lit` in its
  data (its triangles, as a painted face's id; not in its signature): hovering, picking and what lights up go by it,
  and a click on the top is not on the pocket. An operation bounded by it (a finish) gets that id (`pick:...`, as a
  painted face's `tri:...`) instead of the whole faces (`Pickable::bounds`).

**Plan cache (`PlanCache`, `lib.rs`).** An operation is planned again only when something it
depends on changed. The key covers the operation, tool, stock, part, frame and start position, and
the cuts before it where it uses them. An operation that cut nothing is kept as taken back out:
replayed, it leaves the tool before it in the spindle, as a fresh plan does.

**Drop-cutter indexes made once (`index_cache.rs`).** Within a scope (`plan_and_post` in every
host, `plan_with_mesh`, `gouge_check`) each drop-cutter index (`DropCutter3`, the rotary
`DropCutter`, `OffsetDrop`) is kept by what it is made from: a fingerprint of every bit of the
mesh's triangles, the cutter, the angle the mesh is turned to and the reach off the axis. An
indexed roughing's angles are made once for both its passes and the gouge check after it, and
the operations of a vise setup share one. The index is the same however it is reached, so
toolpaths and checks are bit-identical with it on or off (`tests/project/index_cache.rs`). It is bounded
(1 GB natively, 512 MB in the browser, whose memory never shrinks): the first indexes are kept,
one that no longer fits is made and let go as before; everything goes when the outermost scope
ends (in `plan_and_post`, right after the gouge check).

**Checks taken up where they left off (`CheckCache`, `check_cache.rs`).** The gouge check and
the holder and shank checks (both passes, and the confirmation in 3D) leave a mark before each
operation's first move and at the end: their state there (where the tool is, the stock as cut so
far, what was found), keyed by a hash of everything that led to it (the job without its programs,
the carried stock, the part for the gouge check, every move or segment before, each operation as
it starts, which moves the passes flagged). The next run takes up the latest mark its own moves
lead to and checks only from there: a last-operation edit checks only that operation, an edit that
changes no move checks nothing, an edit to the first operation, a tool, the stock or the part
checks everything. Only the last run's marks are kept (at most 64 a pass, 8 of the 3D
confirmation's, whose bar is megabytes). The reports are the same as a check from the start
(`tests/project/check_cache.rs`: the examples and an indexed knob through first, last and no-op edits,
holders, tools and the part changed). The web app keeps one beside its `PlanCache`; `cache:
false` checks from scratch.

**The confirmation in 3D, one bar for both passes (`confirm_in_3d`).** The holder and shank check
flags moves twice, with the bodies as they are and a near miss fatter, and confirms each pass's
flagged moves on a tri-dexel bar cut by every move before them. A move confirmed after a plain
replay sees the bar as the moves before it leave it, cut in one go or in stretches the same, so
where neither pass flags a cut above the flutes (cut pose by pose while it is measured) both are
confirmed on one bar, cut once; otherwise each on a bar of its own as before. The answers and the
marks it leaves are the same either way (`check_cache` unit test
`the_two_passes_on_one_stock_are_as_each_on_its_own`). Mar's impeller: the holder and shank check
24.4 s to 16.6 s natively and 28.0 s to 17.7 s in the browser's engine, the bar cut once instead of twice.

**Parting** stops at a neck (`strategy/parting.rs`: 0.5 mm radius for a new one, never under 0.2),
unless it is set to go right through (`through`, Mar 2026-12-05): then the tip goes `past_axis` beyond
the axis (0.2 mm by default, at most `PAST_AXIS_MAX` 1 mm, a negative radius), so no pip is left; the
operations after it are warned about as cutting after the part is off the bar (`cut_off_warnings`).
It starts from what the moves before left over its groove (`left_over` in `lib.rs`): cut in 3D, or, past
`LEFT_OVER_SAMPLES` (500,000) places along those moves, read from the radial stock map, in seconds. The
map never says less than stands there (it keeps what indexed cuts took from the side), so the parting
starts no deeper, over air at worst. A `top` typed under what is left (Mar 2026-12-08: the starting depth
changed, the G-code the same) is where its helix starts: the rapid stays over what is left, the tool
plunges straight down to `top` at the plunge feed, and a warning says so; a plunge into that uncut stock
deeper than 0.3 of the tool's diameter (`PLUNGE_MAX` in `strategy/parting.rs`) is refused. A `top` at or over what is left (already cut)
says nothing.

**Custom toolpaths** ([custom-toolpaths.md](custom-toolpaths.md)) read outside G-code
(`gcode_in.rs`) into the same moves, with the same checks. A G code it does not read (G93, a
canned cycle, G53, G28, G90.1) ends the reading at that line (`Program::unread_from`, one warning):
the lines after it are not taken for plain moves. So does the arc that would take the program's arcs
past their bound (an arc is unrolled to lines, a full circle of a large radius to over 6,000 from a line
of 14 bytes): `ARC_STEPS`, 200,000 steps of lines, and `ARC_STEPS_PER_BYTE`, 4, for each byte of the program,
for the arcs of more than 1 m radius (`ARC_ORDINARY_RADIUS`); `ARC_STEPS_ORDINARY`, 2,000,000, and
`ARC_STEPS_ORDINARY_PER_BYTE`, 8 a byte, for the others, counted apart. One posted verbatim keeps its lines
on its operation's marker (`Move::Operation`'s `verbatim`), with the line each move after the
marker was planned from (`verbatim_at`), which `post_lines` gives each move. Script generators and plugins are a
proposal ([operation-plugins.md](operation-plugins.md)).

**Import NC** (`Operation::ImportNc`, the same `job::Custom` struct as `custom`; Mar,
2026-12-23) is a `.nc` imported whole. `gcode_in::read` records where the program changes tool
(`Program::tool_changes`: each `M6` takes the last `T`; a program with no `M6` takes each `T`),
and `strategy::custom::plan_by_tool` makes each change in the middle of the operation: up to the
safe height, `Builder::tool_change` to the project's tool of that number, `hand` the tool left in
the end (a number the project lacks is a warning and the tool stays). `lib.rs` starts the
operation with the program's own first tool when the project has it (`custom::start_tool`, so no
change to the operation's `tool` first), sets `current` to the tool left in hand (also when the
plan cache answers: the last `ToolChange` of the cached moves), and the checks follow the
`ToolChange` moves as for any program. Never posted verbatim. The coordinates and the stock are the
setup's, as for `custom`; `web/follow.js` and `web/stockpane.js` leave it where it is when the stock
moves. Not done: a tool the program uses is not counted as used by the tool list (a deleted tool
shows as the warning above).

V-carve upgrades (survey item 32): `strategy/engrave.rs` `offset_carve` (loops of
`offset::DistanceField` every `stepover` in, each at its depth, the outermost first: every loop's
outer flank lies on the wall, then each sharp outside corner of the outline traced down its
bisector, deepening with `Region::distance`, to where its walls stop meeting: corner sharpening,
the crease the loops' corners a step apart would leave short) and `male_plug` (the outline mirrored about its middle, rows across
it and the V's width round it, the tip `start_depth` plus the distance out from the plug's wall
down the V; `plan_engrave` warns when the start depth and carve depth together are deeper than
the bit's V, its diameter's half over the tangent of its half angle). The default rows are
`vcarve` as before.

Bull nose (survey item 41): `Cutter::Bull { radius, corner }` (dropcutter.rs: its profile, contact
distance, scallop width `2 (R - r) + 2 sqrt(h (2r - h))` and growth), made from a flat tool with a
`corner_radius` for the 3D finishes and roughing; `three_axis::bull_stepover` finds a raster's
stepover for its scallop by dropping it along lines at 15 x 15 places and measuring the cusp
that passes a stepover apart leave over what passes 0.02 mm apart leave (every pass in the tool's
reach counts; a hollow its flat cannot reach at any stepover does not), square to the surface and
only where the tool's path a tool's width round the cusp is no steeper than 45 degrees
(`BULL_STEEP_TAN`) and, faces picked, the passes rest on them (walls, holes and the part's sides
leave a step at any stepover). `tool_cutter(job, t)` is
the tool's cutter as planned, a bull nose included, for the CPU simulation, the gouge and holder
checks and the exact view (`cutter_for` is the shape's alone). The GPU simulation has no bull
nose (it is simulated on the CPU).

Round finishing patterns (survey item 37): `three_axis::round_finish`, called from
`raster3d_on` for a finish whose `pattern` is "spiral", "radial" or "morph": the XY path round
the range's middle, its links sampled, every point dropped onto the part and each move refined
onto it as the rows' are (`line_refined`: no chord under a curve, a steep descent at the plunge
feed), cut into pieces where it leaves the range or the picked faces, each coming down from the
block's top (or just over the rest stock) as the rows do. The spiral stops at the largest circle in the range (a round part's
silhouette); the morph covers the whole range. The morph here keeps the
rectangle's shape by drawing its edge in each turn (item 6's field module, on its own branch,
is not used: it is not on main).

Machining features (survey item 44, STEP-NC-style): `Project::features` (`project::Feature`)
and `ProjectOp::feature`, both optional and unwritten when unset. `features.rs` adopts
(operations with the same picks in a setup share one feature), re-picks and lists them;
`replace::resolve` finds each feature's signatures once on the new part, rewrites them, and
derives each operation on it from what was found (`take`, as for its own picks, its `picks`
rewritten as a copy the app reads), keeping the operation's own choices (`OWN_FIELDS`: depth,
peck, step down, stepover, width, leaves: a spot drill's depth is not the hole's); `replace::moved` refreshes them from their operations.
Planning does not read features: an operation's fields are already derived.

Engraving projected onto the part (survey item 44): `strategy::engrave::Surface::Projected`
carries the tool's drop-cutter height over the part (`three_axis::DropCutter3::z_at`, made in
the engrave/vcarve arm of the planner from the tool's cutter and the setup's surface mesh);
each point is placed that far below it, engraving segments split to `PROJECTED_STEP` (0.2 mm)
and V-carve rows sampled no coarser, so the cut follows the part. Vise only.

Hole order and chip breaking (survey item 34): `three_axis::shortest_order` (nearest first from
where the tool is, then 2-opt, up to 3000 holes) orders a `drill`'s points with `order =
"shortest"`; `chip_break` pecks back up only that much (the moves, not a canned G83).

2D rest machining (survey item 43): `three_axis::rest_pocket`: on the pocket's distance field,
the big tool's centres (distance >= its radius) and what it covers from them (chamfer distance:
a cell called covered is); the rest is the inside not covered; the small tool's own offset loops
are cut to the stretches within its radius of the rest, entered at the plunge feed.

Contour walls (survey item 28): `strategy/contour_walls.rs` plans a contour when any of `ramp`,
`xy_passes`, `finish_pass`, `spring_pass`, `lead_overlap`, `tab_ramp` or `open` is set (none set:
`three_axis::contour` as before, its `spiral` too). It walks the tool's path by arc length
(`Ring`), so a ramp (or, with `spiral` and no `ramp`, a whole lap from the level above; with
both, the ramp, Mar 2026-12-15) ends at the contour's start at depth, held up over the tabs,
then a lap at depth; its first pass at each level and an open path take `slot_feed` (survey item 48), the passes inside them, the finishing and spring passes and the leads the feed; its offsets take `corners` (survey item 26) and fall back to `offset_traced` where one crosses
itself, as `three_axis::contour`'s; and a tab's sides can be ramps; passes
side by side are the outline offset further out on the waste side; the finishing and spring passes
come down in the slot already cut beside the wall and feed across onto it.

A contour's clearing (`clear_width`, `clear_rest`; Mar, 2026-12-30): `strategy/contour_clear.rs`,
handed to `three_axis::contour` and `contour_walls` as a `Clearing` (made in `lib.rs`
`clearing_of`), which cuts each level's passes before the contour's own. On one grid (a million
points at most) the tool's distance from everything it keeps off is the least of: the outline (where
the contour's outermost pass runs), the other outlines picked whose wall reaches the level, the part
above the level (`outline::level_loops` on its drop-cutter, `leave_xy` wider; nothing when only the
outline's own wall is there) and the jaws below their top (`JAW_CLEAR`, `JAW_SIDE`). The passes are
its loops (`offset_loops`, a pocket's, its coverage of ridges too), the farthest first, with the
edge of `clear_width` and a last pass round the rest of the part; each cut only where the stock
stands (`rest_runs_of` on the block with nothing round it, so it starts and ends in the air), and
left out when it is not sure to cut anything. The next pass is fed to across the floor where that is
no longer than the tool's distance from what it keeps off. Rapid down to the level above only where
the tool stood there, or in the air; elsewhere fed from the stock's top. Several outlines: the stock
is cut by each one's moves before the next (`Clearing::cut`), so nothing is cleared twice. The plan
cache's key has the jaws for these contours.

Corner rest finishing (survey item 33): with `rest_mode = "corner"` `raster3d_on` hands a rest
finish to `three_axis::corner_rest`: the `RestFinish` region's distance in from its edge (the
adaptive grid's chamfer distance) as an `offset::DistanceField`, its loops half a `stepover`
apart (the region is steep: a step across is longer along the surface) from a quarter of one in
and one at its widest (the pencil pass), the innermost first, dropped onto the part and refined
as the rows are (`line_refined`: a steep descent at the plunge feed); each loop comes down to
1 mm over the highest the earlier tool left round its start (`RestFinish::left_near`).

Vise jaw orientation (`job::JawOrient`, `Fixture.jaw_orient`, project `holding.orientation`; the Fixture pane's Jaws line, `stockpane.js` `JAW_ORIENTS`, sets it, and the view draws the fixed jaw darker): `x_left`/`x_right` jaws grip the stock's X faces, `y_front`/`y_back` its Y faces. New vise setups write `x_left`; a project without the field is `y_front` (the old hard-wired behaviour, so its NC is unchanged) and is never rewritten with it. Collision, `jaw_cuts`, `ToBlock`, adaptive/raster jaw floors, outline's default bottom and the holding check all use the clamp axis (`JawOrient::clamp_axis`).

Workholding check (survey item 31): `holding::holding_check` runs inside `jaw_check` (so its
warnings reach the CLI and the app where the jaws' do): the grip's depth, a carried block's Y
faces in the jaws' band (`Carried::bottoms`), cuts within `FACE_KEEP` of a gripped face below
the jaws' top, and, when a program cuts down to the stock's bottom, the block simulated
(`simulate3`, 0.25 mm cells) and flooded from its Y faces: material not reached is cut loose
(`loose_area`). Automatic tabs: `three_axis::auto_tab_spans` (`tab_place = "auto"`): each
even tab moved to the nearest place clear of the path's corners by half its span and the tool's
radius (a sharp corner of the tool's path is that far past the part's).

Thin walls (survey item 44): a contour of several regions with `order = "level"` (and no tabs)
is planned in `lib.rs` as each region's levels (`three_axis::levels`, as the contour makes them)
taken one at a time: for each level in turn, each region's contour of that one level (`top` the
level above, `depth` and `step_down` one level). The same cuts as by region, in another order.

Corners as arcs (survey item 26): `three_axis::offset_polygon_corners` with `round` puts an arc
about the source corner (radius the offset, points 0.002 mm of chord apart) where two offset
edges part, instead of their meeting point; a contour with `corners = "round"` offsets with it.
The post's arc fitting (on for vise operations with smoothing) writes the arcs as G2/G3; verify
and the estimate already read them.

Flat areas (survey item 29): `three_axis::flat_heights` finds the part's flats facing up in an
operation's range (triangles within 0.5 degrees of level, by height to 1 um, 1 mm2 or more; each at
its highest corner, the STL's single precision kept from leaving it uncut), and `with_flat_levels`
adds them to the waterline's levels when `flat_levels` is set. (The 3D roughing has none of its
own: `adaptive_rough` has a level at each flat always, `with_flats`, since v7.15.1; back and forth
left no step on a flat to cut. Mar, 2026-12-15.) The waterline's `flat_finish` (`flat_pass`) runs zigzag rows across where
the tool rests at each flat's height, each run's ends found to 0.01 mm.

Waterline levels from a scallop (survey item 30): with `scallop` > 0 `waterline` takes its
levels from `three_axis::cusp_levels`: the shallowest wall (cell slopes at or above `min_slope`,
on the faces picked) in 0.02 mm bands, and each level as far below the last as `cusp_step`
allows on the shallowest wall between them (a ball, or a tapered ball's tip: `2 sin(slope)
sqrt(2rh - h^2)`; a flat or cone end: `h / cos(slope)`), between 0.01 and `step_down`.

Steep/shallow split (survey item 21): `Raster3d::max_slope`; in `raster3d_on` (finishing) a
point is cut only where the tool's dropped surface, by central differences a sample apart, is
at most that steep; the waterline's `min_slope` is the steep side. A row's shallow pieces are
linked across the steep band on the surface (`masked_row`'s `stay`) where that is quicker than
lifting over it.

Rest levels (survey item 26): an adaptive `rough3d` with `rest_step` runs, after its levels
(`three_axis::adaptive_rough`), the levels `rest_step` apart that are not among them, from the
top down, each with the cells to clear limited to those whose material top (`mat_top`, kept per
cell as the levels cut) stands more than `REST_MIN` above it: the terraces a level leaves where
the part rises above it. With `rest_step` 0 the levels are as before.

Short links (survey item 16): `short_links` (lib.rs), after each program is planned on a vise,
before the descents' guard, for its `rough3d` operations with `short_links`: the program's feed
moves cut in turn on a copy of the stock as the program finds it, and each run of rapids
between two cuts under three diameters apart replaced by up to 1 mm over the highest stock
under the tool on the straight way (a rapid up), across at the air feed (`three_axis::air_feed`, as the
rest roughing's hops and item 27's links; a rapid below the safe height is flagged by the NC check), and down where the run ended.

Feed from engagement (survey item 15): `feed_schedule` (lib.rs), after each program is planned on
a vise, for its `rough3d` operations with an `mrr_cap`: their moves cut in turn on a 0.1 mm copy
of the stock as the program finds it (`Heightmap3::stamp_volume`), each sideways cut's feed set
to remove `mrr_cap` mm3/s (between a third and twice the feed; air at twice), neighbours eased to
1.3 times each other, and a "feed schedule:" comment after the operation's marker. A descending
move is never fed faster than planned (the planner holds a steep one to the plunge feed).

Flank cutting (survey item 26): `strategy::rotary_flank`, for a `rotary_wall` with `flank`
and a flat end mill. At each X sample the part's section across the axis is taken; its edges
running out from the axis are chained into one straight line a wall face (foot to top, the
normal from the triangles), and faces are followed from section to section by their nearest
line. The tool's axis is that line moved off the face by the radius, the stock to leave, the
most the faceted face stands out of its line and 0.01 mm; then by as much more as the face
within the tool's radius either side in X, turned by its twist, would come inside the
cylinder the tool fills (a straight tool cannot follow a twisted wall exactly); its tip at the
foot, raised until its end clears the hub. No pose stands into the part: each, and each move's
middle, is dropped on along the tool's own axis (`OffsetDrop` for the flat grown by the stock to
leave, as the gouge check does) and given up where the tool would stop more than 0.005 mm higher
(its end or side in the disc or hub beyond the wall, another blade); the pass is broken into the
runs left, and a wall with none is left uncut, each with a warning. Each pass runs from the part's free end (+X)
towards the chuck: it comes down beyond that end, on a ramp at the operation's ramp angle, and
feeds in along X (a pass that starts inside the part feeds down its own axis at the plunge
feed); at its end it feeds back up its axis over the part, then lifts: no rapid into the
stock. Poses (`Move::Pose`, A at most 1 degree a step),
checked like the offset wall finish's (`off_axis`).

3D chamfer on a vise (survey item 42): `rotary_deburr::sharp_edges` (the rotary deburr's edge
finding, its "looks out from the axis" now a closure) with up for a vise; `edges::part_chamfer`
follows each chain with the V-bit's axis through it, `width / tan(half)` below, and leaves a
stretch where the cone over it meets the part higher first.

Arcs at one A (survey item 26): a rotary finish or parallel with `arc_fit` sets its operation marker's `arcs` (its tolerance); `post.rs`'s `fit_arc_xz` takes the longest run of `Cut` moves from the last point at the same A and feed, none descending faster than its plunge cap allows, on one circle in (X, radius) (`fit_arc_pts`, shared with the vise's `fit_arc`), and writes `G18 G2|G3 X Z I K` (counter-clockwise in X-Z seen from the front is G2), `G17` again at the next operation or the end. Only on a machine whose axis map is the identity (`machine.axes.is_identity()`, as the X-Y arcs and the canned cycles): on any other the run stays straight moves, since I, K and the sense of the turn are not mapped. The unwind at the end of a program wound past a turn (`G0 Z<safe>`, `G0 A<whole turn>`, `G92 A0`) is written with the machine's own letters and signs. `verify.rs` and `estimate.rs` read G18 arcs (their length from the centre at I, K); `gcode_in.rs` already did.

Tool changer fit (survey item 44): `changer.rs` places a program's tool changes in a changer of
`PostOptions::changer_slots` slots: the first tools wanted loaded before it (a tool's own number
when that slot is free), and when one is wanted with the changer full, the tool wanted furthest
ahead (or never) gives up its slot ("keep tool needed soonest", Tang and Denardo 1988), never the
slot of the tool in the spindle. Planning (`fit_changer` in `lib.rs`) adds the program's notes
(the tools to load) and a `Move::Stop` (a comment and the machine's `pause`, `M0` unless the profile says otherwise:
`M600` on the Makera machines) before each hand swap; the toolpath
keeps the tools' own numbers, which the simulation and the checks look the tools up by; the post
writes each change as its slot (`changer::fit` again on the same changes).

A `Move::Dwell { s }` (Kiri:Moto set, K7) holds the tool where it is: a drill's `dwell` at each
hole's bottom, posted as `G4 P<s>` (seconds); the simulation and the checks pass over it, the
G-code estimate counts it. A drill's `mark` cuts each hole only that deep, in one pass. A canned
cycle with a dwell and no pecks is `G82 ... P<s>` (`DrillCycle::dwell`; with pecks the moves, as
G83 has no dwell); the verifier and the estimate read G82 as the moves and the dwell it makes. A
cycle is written at its operation's first motion, after the tool change it may begin with.

More mesh features (survey item 44): a setup's `features = "more"` sets `Frame::Xyz.more`
(`pickables::setup_part`); recognition then also adds, from what it found already
(`more_features`), counterbores (a blind hole over a narrower one on its axis), slots (a pocket
with no island, at least twice as long as wide, its area a stadium's within 3 %) and steps (an
up face open on part of its edge), and in indexed setups (`side_holes`) holes square to the
rotary axis: each region whose normals are all square to one axis in the YZ plane is looked
at with the part turned to the A index bringing that axis up (`atan2(uy, uz)`, and +180), and
kept if the hole recogniser finds it there; `index_a` in its data (the surfaces it was stay).
The features they are made of stay, so earlier picks are found again. `apply` fills a drill
from a counterbore's floor, a bore with its wide part, and `index_a` from a side hole.

Text in a font (survey item 44): `engrave::font_text` reads a TrueType/OpenType file with
`ttf-parser` (MIT OR Apache-2.0, no dependencies, `std` only), scales it to the cap height
(the font's, else its H's), advances by the glyphs' widths and `kern` pairs, and flattens the
quadratic and cubic contours to within a tolerance (`Flatten`, an `OutlineBuilder`). The
outlines go into an operation's `paths` (`marcam text-paths`, wasm `fontPaths`): no font file
in projects, the operations unchanged.

Choosing the roughing tools (survey item 26): `wizards::tool_sequence` takes a setup's
`rough3d` and a list of flat end mills, builds each sequence ending with the smallest (the
operation copied per tool, its stepover scaled with the diameter, the later ones `rest`),
plans, times (`estimate`) and simulates each (`simulate_block_job`, 0.1 mm cells, cells over
0.5 mm counted) and keeps the fastest within 2 % (+50 cells) of the smallest tool alone. Every
path is tried whole, not a graph of tool pairs: a handful of tools, and what each rest pass
inherits counts. A wizard: it writes ordinary operations, the planner is unchanged.

The flip wizard (survey item 36): `wizards::FlipWizard` edits the project as JSON: the setup's
contours down to the block's bottom or past it stop at the part's bottom (`tabs` 0), and a setup
`<id>_flip` after it takes `from_previous` stock turned `x180` (Y mirrored, X kept: a stop at the
jaws' left end finds the block again) with one `face` down to the part's old bottom, less `skin`. `register = "dowels"` (`run_xy`, the
part's X extent): a `drill` `<id>_dowels` through the block at the stock's middle Y (which the
turn about X keeps) halfway into the margins left and right of the part (each at least 2 mm), in
the setup's first output; the flipped setup's first operation `<id>_flip_register` drills 1 mm
at the same points, in an output of its own.

Stock and setup suggestions (survey item 35): `suggest.rs`. `suggest_stock` tries each of the
part's six sides down and each of its six largest flat areas down (`flat_normals`, `down_for`: a
part drawn turned has no side on an axis), turned about Z every degree over a quarter turn, the box with a margin
rounded up (thickness to `THICKNESSES`, sides to 5 mm): the least volume, the lowest, the long
side along X. `suggest_setups` marks for each triangle the directions (of +/-X, Y, Z) it faces or
is a wall along, unblocked out of the part that way (a ray, boxes first) and within `reach` of
the part's extent, then picks directions greedily by the area each adds facing it (a wall it sees edge on counts a
thousandth: from the side every top and bottom is edge on, yet no side setup cuts them).

The micro-tool feed guard (survey item 39): `feed_guard` (lib.rs), the last step of `plan`:
for a tool with an `edge_radius`, every sideways `Line3` slower than `CHIP_MARGIN` x `MIN_CHIP`
x the edge radius per tooth (its `flutes`, one when its `runout` is over `RUNOUT_ONE_FLUTE` of
that chip) at the tool change's rpm is raised to it, with a `feed guard:` comment after the tool
change. A library tool takes `edge_radius` and `runout` in the project's tool entry, and then
the library's `flutes`.

Roughness (survey item 40): `roughness.rs` estimates a finish's scallop (the inverse of
`Cutter::scallop_width`), its feed marks (fz^2 / 8 R, 2 flutes assumed: the project's tools do
not carry their flute count on main), Rz (their sum) and Ra (0.257 Rz, uncalibrated). `plan`
sets a `raster3d`'s `scallop` from `ra` when given, with a `surface estimate:` comment.

## Conventions

- A rotates the part about X, in degrees, right-handed about +X.
- A part's file is placed in its setup (`MeshSource`) by: the axis mapping, its `scale` (X, Y, Z;
  1 is as in the file, never written then; Mar #30), its `rotate` (degrees about X, then Y, then Z),
  its `turn`, then its `translate`. The scale is about the file's origin, inside the rotation, so a
  carried piece's turn and a picked work zero (`work_zero.rs`) follow it; the page moves the part as
  it scales, to keep its middle where it was. A stock from a file is never scaled with the part.
- X0 is the part's front face; it extends toward -X. On a rotary setup Z is the radius at the tool
  tip and Y0/Z0 is the rotation axis. On a vise, Z0 is the top of the stock. A setup's
  work zero moves the G-code's numbers from there, not these.
- Units: mm, degrees, mm/min.
- Moves are machine-neutral: rotary moves carry `(x, r, a)`, 3-axis `Line3` work XYZ, and `Pose` a
  tip and tool direction, which `kinematics.rs` solves for the machine's A.
- X, Y and Z describe the tool's motion relative to the work. The profile's axis map gives each
  machine its own letters and signs.

## Machines, tools and posts

Profiles are JSON data ([profiles.md](profiles.md)), in `crates/marcam-core/profiles/`: Makera Z1, Carvera,
Carvera Air, and generic LinuxCNC, plus the Makera tool library. The post is a set of templates
and a feed mode: no per-machine code. The modes are `degrees_as_length`, `linear_only`,
`inverse_time` (G93), `surface_speed` and `linear_or_arc`.

**Makera Z1.** A tool change is `T<n> M6` (the T word first: with `M6 T<n>` Makera Studio shows no
work area for the file) **before** `M3`: the post always writes the tool change
first, then the spindle start. The Z1 reads F as mm/min along the linear axes or along the
rotation's arc at the tool tip's distance from the axis, whichever is longer, and a pure rotation
as deg/min (`linear_or_arc`, timed on the machine 2026-12-11; see profiles.md). The post converts
the toolpath's surface feed to that, and the time estimate and the verifier read F the same way.

## Simulation

| Module | Stock | Used for |
| --- | --- | --- |
| `sim.rs` | radial heightmap (X by angle) | fast bar simulation, reports, playback's numbers |
| `sim3.rs` | Z heightmap of a block | vise setups |
| `dexel.rs`, `solid_play.rs` | tri-dexel (3D solid intervals) | rest roughing, rapids confirmed, overloaded moves, the 3D playback, 3D left material |
| `exact.rs` | none: the tool's swept volumes | the sharp stock view (CPU reference for `web/gpu/exact.js`) |
| `exact_mesh.rs` | triangles of the same volumes | the sharp stock view while it moves (`web/gpu/exactmesh.js`) |
| `exact_patch.rs` | those triangles' grid, kept and cut on by new moves | the sharp stock view while it plays (`web/gpu/exactmesh.js`) |
| `exact.rs`'s `Scene::cast_through` via `exact_cast` (`marcam-wasm`) | single rays cast to the end, in workers | the last stopped rays of Material left (on by default, `web/gpu/exacttail.js`) |
| `gpu_input.rs` | inputs for the GPU heightmap | `crates/marcam-gpu`, `web/gpu/gpusim.js` |

Radial maps hold only the outer surface along each ray, so undercuts need the tri-dexel. Tool shapes
used are the true ones (ball, cone, tapered ball).

A radial map's gouges (`sim::deviation_with`, the reports' "deepest gouge") are confirmed in 3D where the
part is a mesh (`sim::Part::mesh`): a cell read more than 1 µm below the part is a gouge only where its
stock point is inside the part, and as deep as its distance to the part's surface (`left3d::Near`, the
side by the nearest point's angle-weighted normal), never more than along the ray. A ray under an
overhang can cross the part five times or more, and one beside a wall running out from the axis meets it
at a glancing angle; read along the ray, both made gouges of millimetres that were none or microns (Mar's
impeller: 2.3 mm at Fine where the gouge check said 0.0045 mm). The same measure as the gouge check.
The block in a vise (`sim3::deviation3_mesh`, `simulate_block_job`: `marcam run`, `simulate`, `left3d` and
the app's CPU simulation) measures its gouges the same way: along Z a cell beside a wall, its centre a
hair in it, read the wall's whole height (the toolpath survey: "4.0 mm below the part" for a graze of
hundredths, 2026-12-10). The GPU block simulation's numbers (`marcam-wasm`, from the GPU's cells, no
mesh at hand there) are still along Z.

## Verification

- **Verifier (`verify.rs`)**: G-code read back for fast descents and low X/A rapids. Between a
  `SOFT_BEGIN` and a `SOFT_END` comment (survey item 45: operations with `descents = "stock"`,
  `soft_op` in `lib.rs`; marked by `relax_descents` on a 0.05 mm heightmap of the stock as cut so
  far, next to `guard_descents`, and on the bar by `relax_descents_bar` on a 0.05 mm dexel stock;
  a run of descents is checked on the stock before the run) descents are not held to the plunge
  feed.
- **Gouge check (`gouge_check`, `lib.rs`)**: drop-cutter against the part, by operation.

- **Verifier (`verify.rs`)**: G-code read back for fast descents and low X/A rapids.
- **Gouge check (`gouge_check`, `lib.rs`)**: drop-cutter against the part, by operation. Turned
  poses (the tool off the radius) are checked where they end; an operation with `pose_check: between`
  (`job::PoseCheck`, survey item 10) also has the moves between checked, where the tool turns over 1
  degree, in 1 degree steps (at most 64) with the tip and A interpolated as the machine moves them
  (`between_poses`).

- **Gouge check (`gouge_check`, `lib.rs`)**: drop-cutter against the part, by operation. A cut
  below the drop-cutter's height reads the smaller of that and the distance sideways (along the
  bar or round it) to where the tool clears, from 0.1 µm; within `GOUGE_TOUCH` (1 µm) is clear
  (a tool touching a wall square to it is at the wall's top straight down from it). Turned poses
  (the tool off the axis) are searched the same way, along the bar and across it in Y
  (`sideways_depth`, since 2026-12-26: a flowline pass's end run on down a blade's end face, its
  ball one radius off it, read 0.19 to 0.25 mm on op_impeller). The search goes to 0.1 mm; past it
  the reading jumps to the vertical one: a tool 0.15 mm into a steep wall reads the wall's height,
  and so does a ball wedged in a slot narrower than it. A reading of several mm may mean "more than
  0.1 mm into a steep wall", not that depth. A step no further than the deepest reading so far
  that clears ends the search: that pose cannot be deeper (along a wall rubbed by a few
  hundredths every pose walked the steps, 4 drops each: op_impeller's flowline with every pose
  moved 0.08 mm into the blades, 1.8 s checked unmoved, 68 s with the walk and 3.0 s now).
- **Pick check (`pick_check.rs`)**: whether an operation with picked faces stays on them:
  its poses on the part (each feed move stepped, the rotary axis turning with the tip),
  the poses off the picks (a pose touching a face not picked and none picked), the furthest's
  distance from the picks and the deepest cut under the stock to leave into a face not
  picked; the tool is measured against the part's true faces. The stock to leave on a face is
  read by its direction to the tool's axis (an indexed operation's, in the part's frame; else Z).
  A ball on the picks stands `SideClear` of the unpicked faces beside them (`rotary_flowline.rs`,
  0.02 mm, the ball's centre in front of the face): a pass point on the picks but against such a
  wall is held off it (round A over the axis, along the profile on a blade's side), and only a
  point with no clear place near it is lifted.
- **Shank, holder and fixture (`collision.rs`)**: against the stock as the earlier moves left it,
  the vise's jaws, the chuck and the tailstock; a near miss is within 0.5 mm. A setup whose
  `holding.none` is set (Fixture: None) has no jaws or fixture in its job, so none is checked.
- **Rapids through stock and overloaded moves**: from the simulation, rapids confirmed on the 3D stock.
- **Left material**: from the simulation, and `left3d.rs` (3D, against the mesh) for rotary parts.
  `left3d::coverage` (survey item 11) is the same face by face: points over each face region (or each
  pick) about 0.3 mm apart by area, each checked along its normal (Jerard and Drysdale's point-vector
  check) against the tri-dexel for the stock left, against the balls' centres along the feed moves for
  gouges, and for the leans a tool square to X may take there (its ball touching, its shank clear of
  the part, in 10 degree steps round the axis); the triangles left that a tool reaches are returned as
  one painted id, picks for a rest finish.

- **Left material**: from the simulation, and `left3d.rs` (3D, against the mesh) for rotary parts. `pvec.rs` (survey item 22, `left3d --vectors`): point-vector clipping, the surface sampled into points each with a segment along its normal (2 mm out, 2 mm in, inward no further than the part goes), clipped by the tool's own shape at every pose 0.05 mm apart; left and gouges with no cells, rotary and vise alike. Points on faces inside the part (a mesh not closed) are left out.

  `marcam run` and MCP's `plan` find the rapids the same way without the rest of the simulation
  (`rapids_through_stock`: the radial map at the Normal grid, the 3D replay only when it flags one;
  a block: `simulate_block_job`), so a rapid the app shows in red fails `run` too. The app's
  batch simulation gives each program's rapids through the stock and grazes by move
  (`rapid_moves`, `graze_moves`: the first 200), the 4th axis's and a block's (`simulate_xyz`)
  alike. A rapid straight down into a block never gets there: the plan stops such a descent
  0.5 mm over the stock and feeds the rest (`DESCENT_CLEAR`, with its warning).
- **Rotary links in A**: a pass coming back onto picked faces (rotary finishing's helix, flowline's
  passes) comes down at the turn of its angle nearest where A is, never on round a turn in the air.
- **Left material**: from the simulation, and `left3d.rs` (3D, against the mesh) for rotary parts:
  the bar's tri-dexel, or (a stock from a file, or carried as a solid) the bar carved to that solid
  (`Dexel::carve`, even-odd along each ray) and measured in the part's frame (the solid's own uncut
  surface outside the part's box, the fixture, left out). The app's Material left view
  (`stock_surface`) starts from the same stock.
- **Rest material warning** (`rest_check.rs`, 2026-12-19): a check of its own, never run by planning. Rotary finishing operations with picks (no stock left on purpose) are measured with Surface finish's uncut test on the exact stock after the whole job, at up to 200 sites (80 on the wasm's one thread, two lines through each, in a scattered order and in batches that stop once the 10% verdict is settled); over 10% uncut (at least 30 sites seen) is a warning `REST: <kind> [op#k] ...`, not a note of the toolpath, so not in the NC header. The CLI and MCP run it at once. In the page, `plan_and_post` only reads the answer kept in `CheckCache::rest` (per setup, keyed by the job but its programs, the part, the checked operations' picks and leaves and the toolpaths' move positions) and says `rest_pending` and `rest_key`; the page then asks `restCheck` of a worker of its own (`rest`, seeded with the plan's toolpaths only for this, so the playback and Material left, on the simulating worker, never wait for it, and kept while idle, 15 s, with its cache and the part's face regions for a later check of the same part; with `only_seeded` a restarted worker answers skipped and never plans the setup). The page keeps the answers by key and shows them in the first render of a plan with the same key; a plan with another key shows the previous warnings, marked "(updating...)", until the new answer lands (taken off if it is skipped, fails or has no key), so nothing flickers; an answer for results no longer current is dropped. Answers are kept by the program's place and named as the job names it now (a renamed output keeps its warning). The browser's 80 sites against the CLI's 200 can differ by a few points. Impeller: 0.5-1 s cold on every core (the exact stock 0.11 s, the part's face regions 0.25 s kept for the next check on the same part, the sites the rest), 1.7-3.9 s on one thread, 0.01 s kept.
- **Coverage report** (`coverage.rs`, review item C1; `marcam coverage`): one report of how well the
  finished surface matches the part, built only from what is already here: the exact scene's cast (one ray
  down each site's normal for the material left, the piece it stops on for the operation that cut the
  site, a cutoff at each operation's last segment for what was left after it), Surface finish's scallop
  and uncut test at the same sites, and `left3d`'s nearest-point index for whether a ball fits. A ray that
  meets no stock is told by the stock as it came (`Shape::span`): never covered, or cut right through, which
  reads 0 left as a cut down to or below the part does: gouge depths are not measured (a ray along a site's
  normal can run down a layer a flank took off the face beside it), the report points to the gouge checks
  (`GOUGE_NOTE`). It refuses an open mesh
  (`open_gap`: the edges one facet uses that no other facet covers, `uncovered`, its facets filed under the
  grid cells they reach into, at most `OPEN_CHECK_CELLS` of them, past which the check is not done and
  the report says so; in groups of ends within `CRACK`, each gap its own area: no inside to measure from), one whose facets do not all face one way (`turned`: over `TURNED_SHARE` of it turned
  against the rest) and more sites or rays than `MAX_SITES` and `MAX_RAYS`
  (`coverage::check`, asked before planning). Each operation's pass spacing is read off the scene's pieces (the ball's centres), for
  its regular passes, its fillet pencil passes and its edge-wrap levels apart and for all of them:
  which moves are which is in the toolpath (`Toolpath::passes`, a list of `PassSpan`: the operation's
  number, the kind, and the moves from and to, counted after the operation's marker with comments and
  stops left out, so that the notes put in after planning do not move them). Rotary flowline writes
  them where it takes out the comments it marks those passes with (`flowline_reach::take_markers`, in
  `flowline_shank_clear`); the moves, and so the G-code, are the same with or without them, and
  nothing but the report reads them. The list is not written into a toolpath's JSON (`marcam toolpath`'s
  output and the engine's JSON to the app are what they were); it is read where a JSON gives it. It is a
  check of its own: planning, the post and the other checks never call it, and it is not in the wasm's API.
  What it measures and how to read it: [testing.md](testing.md#coverage-report).
- **Surface finish** (`surface_finish.rs`, Mar 2026-12-17): the scallop the toolpaths leave,
  measured on the exact scene (`exact::Scene::of_job`, the reference cast) at sites on the part (or
  its picked faces): the scallop (the prominence of the hill the site stands on: its top over the higher
  valley either side of it, so a step to rest material is not one; a site in a valley reads the smaller hill beside it; a narrow rib counts on itself and its flanks only; a line ends where it meets another face, the part's normal there 60 degrees or more off the site's, and the site's own sample is taken along its normal, a valley site beside such an end reading the hill of its open side) of the stock left over the part
  along four short lines across each site, rays cast along the part's normal from 0.5 mm above it. The web view's Surface
  finish measures the same on the exact picture's pixels ([gpu.md](gpu.md)). `roughness.rs` is the
  other way round: a finish's scallop worked out from its settings.
  On the 4th axis the most left (`sim::deviation_with`) is, for a mesh part, the stock point's
  distance to the part's surface, not its height over the part along the ray (beside a wall
  that runs out nearly along the ray that reads many times what is on it); cells are measured
  from the highest read down, stopping where the rest read less than the most found. The mean
  is along the ray.
- **Machine limits (`profiles::check_limits`)**: travel, envelope, speeds, feeds, tools.
- **Time (`estimate.rs`)**: read from the G-code as the controller reads it, with acceleration and look-ahead.
  (Survey item 13) `Dynamics::lookahead` (the profile's `timing.lookahead_blocks`, the CLI's
  `estimate --lookahead`): a planner queue of that many blocks, each leaving only as fast as it
  could stop by the queue's end (Smoothieware: 32); 0, the default, sees the whole program.

## Hosts and bindings

`crates/marcam-wasm`'s `api` module is the JSON API; the C ABI, Python and the browser all call it.

| Host | Where | Interface |
| --- | --- | --- |
| Command line | `crates/marcam-cli` | `marcam <command>`; `marcam` with no arguments lists them |
| Agents (MCP) | `crates/marcam-cli/src/mcp.rs` | `marcam mcp`, [mcp.md](mcp.md) |
| C and others | `crates/marcam-capi` | `marcam.h`, JSON in and out, `marcam_abi_version` |
| Python | `crates/marcam-py` | pyo3, one abi3 wheel |
| Browser, Node | `crates/marcam-wasm` | raw exports `fc_alloc`, `fc_free`, `fc_call`, and `fc_panic` (the last panic's message and place, kept by a panic hook: read after a call trapped); `js/marcam.js` wraps them, no wasm-bindgen |
| SolidCraft, FreeCAD | `adapters/` | plugins; both use `body.rs` |

**STEP** (`crates/marcam-step`) reads B-rep files through SolidCraft's kernel, pinned to one git
commit. It registers a reader with the core (`mesh::set_step_reader`), so `marcam-core` does not
depend on it; the published `marcam` is without it, and the `marcam-step` command has it. In the browser
its own WebAssembly module is fetched only when a STEP file is opened (`web/step.js`). Triangles carry
B-rep face ids, so face regions are the file's faces. **SolidCraft designs** (`.sc`) go through the
same crate (`marcam_step::solidcraft`, feature `solidcraft`, on SolidCraft's exchange crate): `open`
keeps the design, `params` lists its parameters and configuration rows, `build(values, chord)` gives
the part with the same face numbering plus each face's SolidCraft name (persistent through the
design's history) and typed errors (`solidcraft::Error`: unknown parameter, bad value, failed
features...) that leave the design as it was. A project's mesh model may say which design and values
its STL was built from (`MeshSource.solidcraft`: `{file, values, configuration}`). `marcam-core`
knows no CAD program: a host that reads designs registers a reader (`mesh::set_design_reader`,
`marcam-step` does), and a model whose file is a design is built at its saved values then
(`MeshSource::load`, `mesh::read_design`; the CLI's `--param` set with `set_design_values`). Picks
of such a part keep their faces' names beside their numbers (`names`); `replace::resolve_named`
finds them by name first, by shape when a name is gone (`OpReport.by_shape`), and an inferred name
only where the shape agrees. In the browser the design module is a second, larger WebAssembly module
(`web/pkg/marcam_sc.wasm`, 96 MB: SolidCraft's design reader and feature engine) fetched only when a
design is opened. Both modules import nothing: `getrandom` 0.2 and 0.4, `chrono` and `web-time` are
patched with stand-ins (`crates/*-shim`) and the page seeds the random numbers (`ms_seed`). **OpenSCAD** parts run in OpenSCAD's own
WebAssembly build, in a worker, likewise fetched on demand (`web/scad.js`). OpenSCAD is given the
file with CRLF line ends read as LF (`scadSource`), as the desktop OpenSCAD on Windows reads it: the
WebAssembly build lists a CRLF file's Customizer variables wrong. The file itself is kept as it was;
licences: [THIRD-PARTY.md](THIRD-PARTY.md).

## The web app

`web/` is plain ES modules served as static files; three.js 0.160.0 is in the checkout (`web/vendor/`, named by the import map in `index.html`), so the page asks no other server for anything. Nothing is uploaded.

| File | What |
| --- | --- |
| `app.js` | state, workers, live planning, results, the 3D scene; the results' plain lines above the view (`#summary`), their warnings and errors in the bar under it (`#issues`, `showIssues`: folded, counts in badges; errors are the verifier's issues, machine limits of severity error, each cut into the part, a holder collision or a check that could not run, rapids through the stock; warnings the other limits, each planner warning, a holder near miss, each overloaded operation, rapids that graze); the status line's "N issue(s)" after a plan is the verifier's issues, and, once the simulation lands, each rapid through the stock the bar lists (`statusRapids`, while the line is still that plan's). Before a .nc is saved (Download .nc, File > Download .nc, an NC export's write through `exports.js`'s `confirm`), the rapids through the stock the simulation of the results shown found in it, by operation (`rapidsOf`: each move placed in its operation by the plan's `toolpath.ops[].move`, less the moves of the operations the simulation left out, `tool_changes` kept), are named in a `tool-dialog` with Continue and Cancel, Cancel focused (`confirmRapids`); no simulation landed, nothing is asked. An export's count is its operations' share of the whole programs' simulation: an approximation for an export of some of the operations (the stock they would leave alone is not simulated), and a program's rapids past the first 200 the simulation names (`rapid_moves`) are not placed in an operation, so not counted for an export. `writeExport` asks before the file chooser when a file is chosen anew (Chrome empties the chosen file as the chooser closes; Continue's click opens it), else once the toolpaths are current (a file chosen before, or a download) |
| `tree.js` | the project tree, operation forms (from the registry), picking |
| `project.js`, `setupdialog.js`, `stockpane.js`, `fixturepresets.js` | open, save, import, setups (the part files: the main part's bytes `state.mesh` under its file `state.meshFile`, the setups' own in `state.extraMeshes`; after each write the main part follows the project's first part file, `mainPartFollows`, the old one kept in the page, and the engine and Save take them from `partFiles`, each name with its own bytes, a STEP saved as its own bytes and read again as a STEP by what it holds (a setup's own STEP the reader cannot read is given the engine as it is and said in red once the open's reset is done, after anything the open itself says, naming the setups that use it and the file, `stepReadError`; one no setup uses is not said; Replace model says the same for a STEP chosen that cannot be read; a failure of the STEP module itself, marked `stepModule` by `web/step.js` and `readPart`, is not blamed on the file); a setup's part as read, `modelTris`: an STL's triangles, or a relief from an image as the engine makes it (`meshTriangles` on the model alone, kept per image and its settings), for the setup's form, + Add setup, Fit to part, a setup made independent, File in inches (a relief: its image's width, height, depth and base times 25.4 on every model of that file and relief, as an STL's file written again is for every model that reads it, the image file unchanged; `scaleReliefs` matches the image settings with the engine's defaults filled in, `reliefSettings`, so one typed with only its sizes is the same relief) and an import added to the part; a relief waited for is not written into a project changed meanwhile, `trisFor`: + Add setup and a setup made independent are made again on the project as it is then, up to 5 times, unless another project was opened), stock (a file's too: kept with the part files and saved in the bundle, its box asked of the engine as the project is written, `fileStockBoxes` in `app.js`), part and fixture (its presets kept in the browser, `marcam.fixtures`: copied into a project when picked, never linked; the engine never sees them) |
| `opkeep.js` | how a re-made setup (File in inches, a Setup details edit, an imported part, a new setup: `applySetup` in `project.js`) treats the operations it keeps (Mar, 2026-12-21): the engine's defaults are asked for the old part and setup and for the new; a field still at its old default takes the new one (relative 1e-9, as `set_material`), everything typed, dragged or picked stays; File in inches also scales the typed positions (through the part's frame: world = k (world - old translate) + new translate) and the part's lengths (top, floor, ranges, points, rect, paths, holes, text position, text height, diameter, minimum radius, a bar's radii, picked regions, and depth only where it is a feature's length: pocket, drill, bore, thread mill, contour, probe feature) by k, never the tool's or the cut's (stepover, step down, feeds, pitch, leave, lead-ins, ramps, passes, angles); kept typed block coordinates across vise and rotary are put in error; `follow.js` moves the other typed coordinates with the part and skips what `applySetup` already worked out (`handled`). Unit test `web/tests/opkeep.test.mjs` (fast gate), usereye "a tuned operation survives a re-made setup" |
| `stl.js`, `stl-worker.js` | STL files: binary ones written (`encodeStl`), ASCII ones read a piece at a time (`parseAsciiStl`); a part's ASCII STL read in a worker of its own and kept as a binary one (`asciiToBinary` in `project.js`), on import, replace, a stock's file and a project's part files |
| `machining.js`, `gpu/exact.js`, `gpu/exactmesh.js`, `gpu/gpusim.js` | playback (it draws copies of the main view's part and stock outline, turning with A, as the view's toggles say; its bar's operation strip and marks from the path's operation tags, `opMarks`, snapping, ⏮ ⏭ and the keys), the sharp stock, the GPU simulation |
| `worker.js`, `shading.js` | the engine in a worker, results as transferred arrays; the part's normals for the view (`meshTriangles` with `shade`: smooth across a surface, sharp where it turns 30° or more, `creasedNormals`) worked out there; a part over `max_triangles` (150k) is thinned in the engine first (`thin_for_display`, `marcam-wasm`: vertex clustering, each cell's point where the planes of its triangles meet, so sharp edges and corners stay on them) |
| `toolorder.js` | the tree's tool list edits, pure (no browser): `reorderTools` (a setup's tools take the numbers the list held, in the new order; `renumber` makes operations' `tool`/`rest_tool`, setups' `tools` and `unindexed` follow), `removeTool` (refused with the operations named while one uses it; a tool no setup lists leaves, those above move down one); wired to the Tools list's ✕ and its dragged rows in `tree.js`; unit-tested in `web/tests/toolorder.test.mjs` |
| `handles.js`, `protractor.js`, `scalegizmo.js`, `partgizmo.js`, `rangegizmo.js`, `probegizmo.js`, `stockgizmo.js`, `viewcube.js` | handles in the 3D view (`probegizmo.js`: a probe feature's centre, size, and X, Y and Z arms, drawn as the work zero's by `axisArm` in `wcs.js`; `stockgizmo.js`: the stock's sizes while the Stock's pane is shown (a block's X, Y and bottom, a bar's back end and top, a rectangular bar's side; a bar in a vise: its far end and its section's free sides, its top at Z0 and its low side kept, as `lyingBar`), each writing its field in the pane live with `scrubstep` and applying it as typed on release; the size snapped to 0.1 mm, Shift held 0.01 mm with a tenth of the pointer's travel, re-anchored where it is when Shift changes so it never jumps (`stockDragSize`, unit-tested in `web/tests/stockgizmo.test.mjs`); (Mar: move and turn the stock; a block's position arrows are also drawn with its size handles, six arrows in all) the Stock pane's Handles row (`stockHandleKinds`, `state.stockHandleMode`: Size | Position | Rotation) picks what they are: **Position**, arrows out from the middle of the box, writing a block's `stPX`, `stPY`, `stPZ` (its middle X and Y and its top Z: `applyStockField` moves `min` and `max` whole), a stock from a file's `stFOff*` or a carried piece's `stOff*` offset; **Rotation**, rings (`stockDragAngle`, `ringAngle` the pointer's angle about the axis, `unwrap` past 180) writing a bar's `stAngle` (its section's angle about A) or a carried piece's `stRot*`; moves snap to 0.1 mm and turns to 1 degree (`dragSnap`'s `step` and `fineStep`), Shift 0.01 mm / 0.1 degree, same re-anchoring; no engine field was added: a block's position is its `min` and `max`, so planning, simulation and the NC export follow it, and a block is not turned (its sides are the axes'); the rule `dragSnap` in `dragsnap.js`, shared with the operations' limit handles; `rangegizmo.js`: the selected operation's limits (X, Y, A ranges, a thread's or knurl's X ends, a chamfer's corner, floor, tip radius, top and depth; a facing's X and Y ranges are its area, unset the stock's, `rangeInfo().area`), written to its form's fields, snapped by `dragSnap` (unit-tested in `web/tests/dragsnap.test.mjs`); `tree.rangeInfo()` says which it has; while one is held the body has the class `handle-dragging` and the form is neither applied nor drawn again (`held()` in `tree.js`), so a drag is one edit and one plan) |
| `viewgrid.js` | the 3D view's grid (Mar, 2027-01-01): lines at round mm of the setup's axes counted from its work zero (the triad's place, `v.axes`), so a reading is the G-code's coordinate. In perspective it is flat (X, Y) at the lowest Z of the stock, its vise and the part; in an orthographic face view it faces the view (X Y, X Z or Y Z). Decade steps, each fading in from 8 px apart, worked out per pixel in a shader (`MIN_PX`, `gridStep`), every tenth line heavier, the axes through zero in the triad's colours; numbers (steps of 1, 5, 10, `axisNumbers`) and "X mm" beside the work on the viewer's side, or at the view's edge when that is off it (`numberLines`). Two canvases of its own in a shadow root: the lines (WebGL 2) behind the 3D view's see-through canvas, never over the part, and the numbers (2D) over it, so that jaws or a part filling the view do not hide them; no depth shared, nothing to pick (clicks go through), no part of the scene or its bounds. `draw()` runs at each frame and returns at once unless the camera, work zero, work box or colours changed. What is written and where is on `#viewGrid` (`data-step`, `data-numbers`) for the tests. mm only: the app has no display unit setting |
| `surfacepick.js`, `pickhighlight.js` | picking finer than faces, and highlighting |
| `segmented.js` | a `<select data-seg>` of 2 to 4 options shown as a segmented control; the select stays the field (hidden), its change events as before |
| `scrub.js` | scrub fields: a `<span class="scrub"><input data-scrub>` dragged, typed (inches read into mm) and nudged; the input stays the field; its step maths exported for `web/tests/scrub.test.mjs` |
| `packs.js` | packs of NC exports: what each is planned as (`setupOfPack`, `inPackOrder`), a setup seen as one of its packs (`packView`), added, named, deleted; unit-tested with the engine in `web/tests/packs.test.mjs` |
| `exports.js`, `feeds.js`, `tooldialog.js`, `finishtest.js`, `colors.js` | NC exports (their order and default names, `reorderExports`; the file chosen for each; whether it is in sync; dragged by the row drag the Tools list has too, `dragRows` in `tree.js`; `exportsKey`: what they were posted from, so a plan that lands after they were put in another order posts them again, and a write waits for it; unit-tested in `web/tests/exports.test.mjs`), feeds, tools, finish test, colours |
| `exportall.js` | Export all NC (Mar, 2027-01-01): the button, which setups, where each file goes (`exportPlaces`: a folder per setup when there are several, the same for one setup as for all), what is left out and why (`whyNot`), the folder (File System Access) or the zip (`zipParts`, stored); unit-tested in `web/tests/exportall.test.mjs`. The G-code of a setup not shown: `exportsNow` in `app.js` (kept from when it was shown, in `exportsKept`, good while `setupInputs`, the setup and those its stock comes from, is the same), else `planExports`, a plan on a worker of its own (`exports`) given `planKept` and ended after; what it plans is handed to the planner |
| `uiscale.js` | View > Text size (90% to 150%) and its keys, Ctrl+Shift+= / - / 0 (plain Ctrl+= stays the browser's zoom): `--ui-scale` on `<html>`, kept in the browser (`marcam.uiScale`, not in the project); `index.html` puts it on before the first paint; its steps and keys tested in `web/tests/uiscale.test.mjs` |

- **Workers.** One plans and answers the editor, one simulates, and others start when needed (3D
  stock, indexed roughing's angles). A simulation never holds up an edit; a cancel ends only the
  simulating one. While the planning worker has other work (a plan, a draft's preview, the playback's
  time estimate, the carried stock), the editor's quick calls (`checkProject`, `opDefaults`, `opTypes`),
  Save's file (`bundleWrite`) and the picker's (`faceRegions`, `pickables`, `applyPicks`, `resolvePicks`,
  `surfacePatches`) go to an "edit" worker, so a tool added, an operation's tool changed, an operation
  added or a pick shows at once, and Save saves at once, not when that work ends. It also looks for the
  features (`pickables`) of the 3-axis and indexed setups not shown, one setup at a time, once a project is
  open and when a part changes (`detectAhead` in `tree.js`), so that a setup clicked is drawn with its
  Detected line and no row moves after. That worker and the ones that find the angles are ended once idle for 15 s:
  an engine's memory never shrinks. `worker.js` tells the page where a long call has got to (`marcam_phase`), a plan's moves as they are made (`marcam_moves`, see below) and the operations it planned (`marcam_cached`, see Live planning).
- **Planning on several cores** (`marcam::prefetch`). Natively (CLI, MCP, C, Python), the pieces of a finishing operation
  (flowline rows and passes, rotary parallel's points, adaptive finish's rows, regions and chains, the
  gouge check's moves) are planned ahead on rayon's threads; every drop-cutter answer they get is kept
  with the budget it cost, then the unchanged serial code plans with those answers at hand. In the
  browser (one thread to an engine) the planner and up to three of the pool's workers plan the same
  project **in step** (`prefetch::Pool`, `web/aheadpool.js`, `planInStep` in `app.js`): at each set of
  pieces each asks its share and posts its answers; the page hands every engine all of them through a
  SharedArrayBuffer mailbox (the waiting worker reads no message) and each plans on. Helpers return after
  the gouge check and are kept 10 min idle, their plan caches in step with the planner's. Indexes in a
  pool are keyed by what they are made of (`index_id`), so an engine out of step only misses answers.
  Exact either way: an answer is the drop-cutter's own and its cost is counted as if asked. Needs the
  page cross-origin isolated (`scripts/serve.py --isolated`); otherwise one worker plans, as before. Off by
  default since 2026-12-10 (`?planHelpers=N` turns it on): opening Mar's knob took 25 s in step and 6 s
  on one worker, the impeller 192 s and 171 s.
  Each helper holds as much memory as the planner (the impeller: ~785 MB).
- **A worker that cannot be started is started again.** Workers are started long after the page too (one ended when idle, a planner after a dropped plan). When its script or `marcam.wasm` cannot be fetched then, `workerNotStarted` in `app.js` starts another after 1 s, then 2 s, and posts again what waits (`pending` keeps each message); a third failure (for the rest material check's worker, its script lost, the first) fails those calls, and the next call starts afresh (`needWorker`, the planner's seeded from `planKept`). `worker.js` marks an answer given before its engine loaded with `unloaded: true`. At the page's own start a failure is the start's, as said there.
- **An engine that panicked is not used again.** A panic ends the call as a WebAssembly trap; the engine's memory is then as the panic left it. `marcam.js` reads the panic's message and place (`fc_panic`), throws `engine panic: ... at file:line:column` with `trap: true`, and refuses later calls. `worker.js` answers `{ok: false, error, trap: true}` and then nothing more; the page (`engineTrapped` in `app.js`) fails that call with the text, ends the worker and starts another: the planner's seeded with the operations planned so far (`planKept`, as `dropPlan` does) and what else waited on it asked again in order; the simulating one through `cancelEngine` (its playback and sessions are gone with it); the others started again when next asked. `window.__marcam.traps` lists them, and `window.__marcam.callPanic.<command> = "message"` is the tests' way to force one (the engine's `test_panic`).
- **Live planning.** 500 ms after an edit, never while a mouse button is held, only what the edit
  touched. A newer request supersedes a running one: the planning worker is ended and started
  again at once (the only way to stop a call in WebAssembly; it ran on to its end before, minutes on
  the impeller, the new plan and its progress waiting behind it), and the new worker is first given the
  operations planned so far (`dropPlan(.., true)`): each plan asks with `cache_out: true`, its engine
  tells every operation its `PlanCache` keeps as it keeps it (`marcam_cached`, `set_cache_hook`, the key
  in hex and the operation as JSON; and, the page's `cache_known` keys sent with the plan, each it
  reuses that the page does not hold: a project opened again while the worker keeps its operations),
  the page keeps them (`planKept`, pruned after each plan to the
  keys each setup's last plan used, `plan_cache_keys`, `planKeptBy`) and seeds the new engine with them (`seedPlanCache`,
  `PlanCache::seed`): the same moves, bit for bit. What else the old engine kept is gone: the checks
  (`CheckCache`) and a carried setup's stock are made again once. A pause or a disable that leaves
  nothing to plan stops the running plan too (`stopPlan`). **Saved with its toolpaths** (Mar #29:
  File > Include toolpaths, off for a new project, the choice saved with it): the `.marcam` holds
  `toolpaths.json`, the same entries (`keptToolpaths`) and the engine that planned them (the SHA-256
  of `marcam.wasm`, `engineId`), and its `view.json` says `toolpaths: true` and which operations
  were paused. Opened by the same engine, the planner is seeded with them before its first plan
  (`seedToolpaths`) and those operations paused again: each operation whose key is the same (its
  part, stock, fixture, tool, settings and the operations before it unchanged) is replayed, shown
  done at once; one changed, and those after it that depend on it, are planned. Another engine's
  toolpaths are left out: everything is planned as for a file without them. Old results stay on screen until the new
  ones come; exports wait for the current results. View actions plan nothing. An operation being added is
  previewed by the planner, except an indexed roughing whose angles are not found yet.
- **Operations paused.** A click on an operation's badge in the tree (its progress wheel, its
  planned or changed mark) pauses that operation; another click resumes it. A paused operation is
  planned as if disabled, and so are the operations after it in its setup and those of later
  setups that start from its stock: they are held (they may cut the stock it leaves), shown with a
  muted dot. An operation added with Add operation, or copied (its ⧉, Ctrl+D, Ctrl+drag to another setup), starts paused. An edit that changes nothing
  planned (one to a paused operation, its picks or settings) plans nothing (`planInputs`); a
  resume plans once. Their toolpaths leave the view meanwhile, the playback's too (it, its time
  estimate and its sharp stock are given the project as planned, `effective`: the eyes' planning
  numbers are of that), the results shown as not current;
  an NC export with a paused or held operation is not written. Kept for the page only: a reload, New,
  Open or an example starts with nothing paused. (The page itself starts with a blank project, always: its
  start, the engine up, calls File > New's own `newProject`; what is given meanwhile waits for it,
  `whenReady`. Nothing of the last project is kept over a reload; the browser asks before leaving unsaved
  changes.) Tests of
  other things open the app with `?testNewOpsRun` (operations added planned at once).
- **Toolpaths as they are planned.** `planAndPost` with `stream: true` tells the page a plan's
  moves as they come: the engine's moves hook (`set_moves_hook`, `MovesSoFar`) is told a program's
  moves every 512 moves its builder keeps and as each operation is done; the worker turns the new
  ones into points (`render::Polyline`, fed in pieces) and sends them at most every 100 ms (each
  operation's last ones at once), up to 20,000 points a batch, with which operation each run of
  points is of. Operations replayed from the plan cache are told at once, whole (Mar, 2026-12-09: a
  replan draws every operation again); moves planned in another frame and rewritten
  (an indexed angle's, `Builder::hold`) are told once rewritten, angle by angle; moves rewritten
  shorter (smoothing) are followed again, nothing sent twice. The page appends each batch to its operation's
  lines (one buffer for cuts, one for rapids, grown by doubling), in the operation's own colour
  (its swatch's), faint. While a plan streams, the toolpaths of the results before it are not drawn
  (`pathsCovered`: the playback's and the view's lines of those results hidden), so a replan clears
  the toolpaths and draws them again as they come; a plan that fails or stops shows the old ones
  again. An operation whose eye is shut has its lines drawn hidden, and an eye changed while it
  plans shows or hides them at once (`partialHidden`). The lines go once the new results' own are drawn (the playback swapped in, `pathsDrawn`),
  except a paused operation's (as far as it got), which go once it is planned; a new plan drops
  the lines of the one before and starts again. Planning is the same with
  or without it. Between lines, the badge's progress wheel
  fills as the plan goes: the phase hook is told `[op i/n]`, `[angle k/m]` in indexed roughing,
  and within either how far a long step has got, `[what j/1000]` of the operation (or angle), at
  each twentieth of the step (`step_span`, `phase_step`): an indexed angle's part binned for the
  tool (to 600), its stock cut by the moves so far (to 800) and seen from the angle (to 900); a
  rotary flowline's surface sampled round the axis, X by X (to 280), then its passes, channel by
  channel and pass by pass (to 800), then the shank reach check on its finished path (the stock it is
  tested against cut to 830, its moves tested to 900, the path made again to 1000); a flowline over the blades' sides, all the sides' surfaces first (to 280, each its share), then all their channels' passes (to 800, each side its share); an
  adaptive finish's surface (to 20), its steep regions' levels (to 120) and their walls, chain by
  chain and, faced from the side on the 4th axis, move by move (to 960). The WebAssembly module adds
  `[id <op>]`, the operation's project id, so each badge shows its own: the one at `[op i/n]` filled to
  `(k - 1 + j/l)/m`, the ones after it empty, the ones before it planned (each finishes in turn); without
  the id (a plan not streamed) every badge shows the whole plan's share, `(i - 1 + (k - 1 + j/l)/m)/n`. Only the
  planning worker's own phases move the badges: a plan in step has the pool's helpers walking the
  operations too, at their own pace (Mar 2026-12-10: their places taken as the plan's moved the wheels).
- **Badges by place.** An operation shows as current when it, and every operation planned before
  it in its setup (each in its file), is as planned (`placeKey`): an operation added, deleted or
  moved leaves the ones before it current, never every badge "being planned".
- **The view's two cameras** (`makeThree` in `app.js`). `v.camera` is a getter: the perspective
  camera, or, in one of the view cube's six face views (Top, Bottom, Front, Back, Left, Right), an
  orthographic one (no depth: a block seen from the top is one rectangle). The cube's `goTo` turns
  in perspective (`v.toPerspective()` first) and, a face reached, calls `v.toOrtho()`: the ortho
  camera takes the perspective one's place and turn, its frustum as tall as the perspective view
  showed at the orbit target (`distance × tan(fov/2)`), so nothing jumps; its near and far reach
  4000 mm either side. Pan and the wheel stay orthographic (the wheel changes its `zoom`). An orbit
  that turns the view off the face (`orbitedAway`, on the controls' change and each frame), the home
  button, an edge or corner of the cube, `setView` and the fits go back to perspective at the distance
  that shows the same height. Switching sets the OrbitControls' `object` and every
  `TransformControls`' `camera`; everything else reads `v.camera` when it acts, so never keep the
  camera in a variable across frames. Picking (`Raycaster.setFromCamera`), the handles' screen sizes
  (`isPerspectiveCamera ? … : (top - bottom) / zoom`), the sharp stock's rays (`exOrtho` in
  `gpu/exact.js`: parallel rays, each from its own point across the view) and `pixelsPerMm` in
  `machining.js` handle both. The view cube's own camera is always orthographic.
- **One source of truth.** The project in the editor; the tree rewrites it on each edit.
- **Debug hook.** `window.__marcam` is for tests and diagnostics only.

### The look (`style.css`)

The web app's colours and sizes follow SolidCraft's theme tokens (`crates/theme/src/palettes.rs`,
`Tokens::light()` and `Tokens::dark()`; see [THIRD-PARTY.md](THIRD-PARTY.md)), light or dark as the
system's colour scheme says (`prefers-color-scheme`). Every colour is a custom property at the top
of `style.css`; rules use the properties, never a colour of their own (the one exception: the app
bar's own controls, light on the bar, dark in both schemes).

| Property | What | Light / dark |
| --- | --- | --- |
| `--appbar`, `--appbar-ink`, `--appbar-dim`, `--appbar-line` | the top bar (menus, project, examples, status) | `#343840` / `#1C1F26`; text `#E6EAF2` |
| `--panel`, `--panel-head` | panes and dialogs; the left pane's section strips | `#FAFBFC` / `#272B34`; `#ECEEF2` / `#2F343E` |
| `--line`, `--rule` | borders; rules between rows | `#D5DBE3` / `#3F4552`; `#E6EAF0` / `#353B47` |
| `--ink`, `--ink2`, `--muted` | text, labels, dim text | `#1B2430` / `#DEE2E8`, `#4A5868` / `#B4BBC8`, `#6E7480` / `#949BA8` |
| `--bg`, `--field-line`, `--code-bg` | controls' fill and border (and the G-code's) | `#FFFFFF` / `#1C1F26`, `#C3CBD6` / `#4A5262` |
| `--accent`, `--hover` | primary; a row under the pointer | `#236EAD` / `#3A88EE` |
| `--sel-bg`, `--sel-ink` | the selected row or tab: filled, its text in this colour at weight 600 | `#E8F1FA` / `#2A466E`, `#1A507F` / `#9CC7F5` |
| `--ok`, `--warn`, `--bad` (and `-bg`) | success, warning, error | `#276B2C` / `#7FD1AE`, `#B84A00` / `#F0A27A`, `#A1342C` / `#FF9C98` |
| `--viewport-bg`, `--viewport` | the 3D view's ground (light: a gradient `#F0F3F7` to `#CBD2DD`; dark: flat `#2E3440`; the grid over it is `viewgrid.js`'s); its flat colour, the Colours dialog's default | |

Type: IBM Plex Sans and IBM Plex Mono, bundled in `web/fonts/` (SIL OFL 1.1, `web/fonts/OFL.txt`),
never fetched from elsewhere. Body text 12.5 px, buttons 13 px, panel titles 14 px; section headers
(the left pane's folds, legends) uppercase at 10.5 px, weight 600, letter spacing 0.04em. Mono
(`--mono`) for G-code and the version string. Controls have 6 px corners. A colour a person picks
in View > Colours is set on the element itself and wins over these.

**Sizes scale with View > Text size.** Every length in `style.css` that sets the size of text or of
a control (font sizes, padding, margins, gaps, widths and heights, positions of overlays) is a number
of `--u`, one CSS pixel times `--ui-scale`: write `calc(12 * var(--u))`, never `12px`. Borders,
shadows, corners and 1 px lines stay in px. So at 125% the panes, menus, dialogs, tree, scrub fields
and hints all grow together and the layout keeps its proportions. The 3D view's own drawing (the
canvas, its gizmos, the view cube, picking) stays in screen pixels: there is no CSS `zoom`, so
pointer maths (`getBoundingClientRect` against `clientX`) is untouched. The left pane's, the
G-code's and the tool list's splitters (`splitters.js`, `scaled: true`) keep their sizes at 100%
and scale them, so a pane set wide enough for its text stays so. The sizes given here are at 100%.
Native `title` tooltips are drawn by the browser at its own size.

Controls follow SolidCraft's compact feature panel. The operation form, the stock pane, the setup's
form and the tool form are rows: a fixed label column (`--label-w`, 96 px), the control filling the
rest, 28 px tall (`--ctl-h`) with a 9 px inset and 6 px corners; focus is a primary border and a
ring in `--sel-bg`. Checkboxes sit two to a row, the box before its name. Groups (More, Advanced,
Geometry, the stock's and the part's folds) have uppercase 10.5 px headers over a 1 px rule; folded
ones a chevron, and their state on the header line in a chip (`.state-chip`, e.g. "2 picked"). A
choice of 2 to 4 options marked `data-seg` is a segmented control (`segmented.js`), the chosen
segment in the selection colours; longer lists stay dropdowns, and so does the tool list.

Number fields are scrub fields (`scrub.js`), as in Blender, the number centred. Dragged sideways on the number, the
value moves one fine step every 6 px: a tenth of the value's power of ten (0.01 at 0.4, 100 at
1200), fixed when the drag starts; at 0 a tenth of the registry's `typical` size's (else 1 for mm
and degrees, 100 for feeds). Ctrl moves whole steps snapped to that grid (0.1 at 0.4), Shift ten
times finer; whole numbers step 1 (Ctrl 10). The value shows live while it is dragged, with no
events: the forms see nothing until it is let go, then one `input` and one `change`, so the
operation plans once. Each step of a drag or a nudge sends a bubbling `scrubstep` for the view: a
stock or holding size in the Stock's pane (`tree.js`) draws the stock, the vise's jaws and the
chuck from a copy of the project with that value (`window.__marcam.previewDoc`, `drawModel({
preview })`: the part as drawn, nothing asked of the engine, at most once a frame; a carried piece
or a stock from a file: what is drawn is moved and turned to where the engine will place it,
`carryMove` in `handles.js`, the same rule as `mesh_carry_frame` in `project.rs`, a carried piece's
part with it; the simulated stock of where the stock was steps aside until the next one,
`state.three.simAside`; the work zero's axes follow, `wcs.js` `follow`), and the setup
dialog draws its preview; `scrubend` says whether the value let go is new, and if it is not, the
project's own drawing comes back (`previewEnd`). An operation's fields have nothing to draw before
they plan, so the view waits for the release; but a probe feature's outline and handles follow each step, and
each key typed (`probegizmo.js`). While one is pressed or dragged the panel is not drawn again under it (`held()` in
`tree.js`). A click without moving (under 3 px) puts the caret where it was clicked, to type; Enter
or leaving it sets it, Esc puts it back. What is typed may carry inches (`2in`, `2"`, `1/8 in`) and
is read into the field's unit before the form reads it; what cannot be read or is outside the
field's `min` and `max` stays red with the reason under it ("Highest is 90") and is not applied,
never clamped. Arrows at the ends, the arrow keys and the wheel nudge one fine step; the wheel only
once the pointer was moved onto the field and has rested there 300 ms, or it has the focus (otherwise the
pane scrolls). A field scrolled under a still pointer, or still under it after a scroll, was not pointed
at: the pointer has to move first (3 px after a scroll with the wheel). Rested, it may shake up to 3 px.
A plain number box (`type=number`, no scrub field) never changes with the wheel, clicked into or not: `onBoxWheel`
makes it read-only while the browser takes the turn, so the pane scrolls and what is typed stays.
A field at its default is grey italic; an empty Auto field says Auto. Not scrub fields: tools,
choices, checkboxes, positions and coordinates (`x`, `x_start`, `x_end`, `top`, `floor`,
`index_a`, the ranges, the typed geometry under Advanced; a probe feature's `x`, `top` and `index_a` are:
`PLACED` in `tree.js`), the finish slider, lists and driven
fields. Every single number is centred, a scrub field or not (`input.num`, decimal and number
inputs); names and lists stay left. The viewer's toolbar (`.view-toggles`) is a card floating at the bottom
centre of the 3D view, over it, so the view keeps all its room; the view cube stays in its corner.

The toggles come in two sets (`machining.js`, `setViewMode`): planning (`marcam.view.plan`: the
part with its toolpaths by default) and the simulation, which is the playback's controls open
(`marcam.view.sim`: the simulated stock, no toolpaths). Opening the playback (`expand`, Playback)
switches to the simulation's set, and folding or closing it switches back. Each set is remembered
as it was left, and the material-left bar's extents are shared by both.

## Adding to the architecture

An operation: [CONTRIBUTING.md](../CONTRIBUTING.md#adding-or-changing-an-operation). A machine: a
profile, no code. A host: use the JSON API, and put what only that host needs in its adapter.

Corner reliefs (survey item 49): `three_axis.rs` `corner_reliefs` adds an excursion and back at the tool-centre point nearest each sharp waste-side corner of the outlines (on its bisector: a pocket's walls' lap, a contour's path), along the bisector (dogbone) or on along the wall (T-bone), until the tool reaches the corner. Each one (start, far end, tool radius) goes in `Builder::reliefs` and the program's `Toolpath::reliefs` (kept with a cached operation too): the plan's 2.5D gouge check (`lib.rs`) leaves the moves to them out, and the block simulation (`simulate_block_job`, `sim3::mark_reliefs`, `deviation3_reliefs`) counts the cells below the part within a relief's reach apart (`Deviation::relief_cells`, `max_relief`), not as gouges; a cut below the part anywhere else is still one.

Trochoidal slots (survey item 18): `adaptive.rs` `Params::trochoidal` (a pocket's `slots`): a step that must slot (more than `SLOT_OVER` times the stepover's width at the least) goes round a trochoidal loop (`Level::loop_on`, the centre a loop's radius to either side, moving half a stepover on over the loop, `LOOP_ADVANCE`, at the full feed), its radius the most room there is from 0.75 to 0.2 of the tool's.

Slot feed (survey item 48): `three_axis.rs` `slot_segments` marks the segments of a level's pocket loops cut full width (any point 0.75 D from every loop cut before), cut at `slot_feed` of the feed by `cut_loops`; a `contour`'s laps (its levels', a `spiral`'s) at `slot_feed` of the feed, its leads at the feed. (48's contour ramp was left out for `spiral`, Mar 2026-12-15.)

Coastline links (survey item 47): `three_axis.rs` `coast_link`, from `masked_row` when a `raster3d` on picked faces has `links = "coast"`: from where a pass leaves the faces to where the next comes on, the shortest way that stays on them (Dijkstra on a grid of `inside`, pulled straight), at depth, taken when it takes at most half (`COAST_SHARE`) the guessed time of lifting.

Skip flats (survey item 29, from Kiri:Moto): `raster3d_on` with `skip_flats` (finishing) runs its rows through `masked_row` with the flats left out (the surface the same height, within `FLAT_SAME`, a third of the tool's radius round), crossing a flat at depth or over it, whichever is quicker (`stay`).

Rotary pocket seam (survey item 17): `rotary_pocket.rs` with `seam = "part"` over a full turn
puts the unrolled level's middle (`a_mid`) half a turn from the angle where the part, summed over
the X range and its lowest within a tool's radius round, stands highest; ties (a rib narrower than
the tool) go to the most part over three tools' widths, the rib's middle. The walls each side of
the seam are cleared by the level's laps round its walls (`wall_laps`, main's v5.0.6), as every
other wall; the item's own passes along them were dropped then (12-12: they added 80 s on its
fixtures and 580 s on op_impeller and left the same).

G-code operation (survey item 50): `strategy/custom.rs` accepts a verbatim program with no feed moves (lines alone); planned as the move to the safe height and back, which the post replaces by the lines (`post.rs`, at the operation's first motion), so they stand between the operations around it.
