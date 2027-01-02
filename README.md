# marcam

An open-source CAM engine for 4th-axis (rotary) and 3-axis machining, written in Rust, with a
web app that runs it entirely in your browser.

![The knurled knob in the app: its toolpaths planned, played back on the stock in 3D, each operation in its colour](docs/media/app-knob.png)

You load a part (STL, 3MF, STEP or OpenSCAD), set up the stock and how it is held (a bar on the 4th
axis, indexed 3+1, or a block or bar in a vise), pick operations on the part, and marcam
plans the toolpaths, posts G-code for your machine, checks it for unsafe moves and simulates
the cut. Everything updates as you edit: there is no Generate button.

> **Renamed:** this project was called 4cam until 2026-11-17. The crates are now `marcam-*`
> (library `marcam`), the command is `marcam` (`4cam` still works), and projects save as
> `.marcam`. Older files (`.4cam.json`, `.marcam.json`, `4cam-machine` / `4cam-tools`
> profiles) still open. See [CHANGELOG.md](CHANGELOG.md).

## What it does

Every picture below is the real app, made by `node scripts/media.mjs` from the public example parts in
this repository ([how it is refreshed](docs/release.md#refreshing-the-media)).

### Setups and stock

- **Three ways to hold the work.** A bar on the 4th axis (simultaneous), indexed 3+1 (the bar at
  fixed angles), or a block or bar in a vise (3-axis). A later setup can take the piece the one
  before left (carried over, turned any way), so a part can be cut in a vise and finished on the
  4th axis. Round, square, hex or rectangular bars and blocks, fitted to the part or typed, or a
  stock from a file (a blank or a casting); chuck, tailstock and vise jaws drawn and checked; a
  work zero picked on the stock or the model (G54 and on).
- **Parts** are STL, 3MF, STEP (SolidCraft's kernel) or OpenSCAD (its Customizer variables become
  live fields), and SolidCraft designs with their parameters. Moved and scaled with handles in the
  3D view.
- **Operations are picked on the part.** Faces, edges, pockets (with any floor), holes, walls and
  bosses are found on the model and picked with a click; patches, grow and brush refine a pick;
  a replaced model finds every pick again. Everything updates live: there is no Generate button.

![A block in a vise: the op test block's operations in the tree, a facing's area as handles in the view](docs/media/app-3axis.png)

### 3-axis operations

Every 3-axis operation the engine plans (`marcam ops list` names them all), grouped by what they do:

- **Roughing and clearing:** `face` (facing, an area set with handles), `pocket` (any shape with
  islands, any floor; adaptive, trochoidal slots, rest machining, dogbones and T-bones),
  `rough3d` (3D adaptive roughing, with rest levels, short links, a removal-rate feed cap, a cut-out
  pass).
- **Contours and edges:** `contour` (tabs, ramps, passes side by side, finish and spring pass,
  open paths, picked walls), `outline` (the part's walls at every level, nothing to pick),
  `trace` (picked edges at any heights).
- **Holes and threads:** `drill` (pecking, chip breaking, spotting, a dwell; G81/G82/G83 canned cycles where the machine has them), `bore`, `thread_mill`
  (inside holes and outside bosses, right or left hand), `probe_feature` (a bore, pocket or boss for
  the operator to probe and set the work zero on).
- **3D finishing:** `raster3d` (parallel, spiral, radial, morph or offset rings; rest and corner
  finishing; a roughness target), `waterline` (levels from a scallop height, flats),
  `adaptive_finish` (the whole surface at one scallop height).
- **Marking and carving:** `engrave` (paths, text in TrueType and OpenType, wrapped on curved
  faces), `vcarve` (with male inlay plugs), `chamfer` (outlines, holes and the part's own edges).
- **Your own G-code:** `custom` (checked and posted like marcam's own; lines alone between
  operations), and `import_nc` (a whole `.nc` file as one operation: it cuts the project's stock,
  and its `T` with `M6` tool changes are the project's tools by number).

![Thread milling in a picked hole and on a picked boss, the helix as the toolpath](docs/media/thread-milling.png)

![A contour on picked walls: traced with the side of the mill from the stock's top down to each wall's foot](docs/media/contour-picked-walls.png)

![A probe feature: a bore placed with handles, the work zero on its centre](docs/media/probe-feature-zero.png)

### Rotary (4th-axis) operations

X and A move together; the simultaneous finishes also turn the tool to face the walls where that
helps.

- **Turning and roughing:** `rotary_turning` (a profile in radial levels), `rotary_rough` (bar
  stock down to a mesh plus an allowance, also on the stock the operations before left),
  `rotary_pocket` (an impeller's channels cleared level by level).
- **4-axis simultaneous finishing:** `rotary_parallel` (passes along X, rings or a spiral),
  `rotary_flowline` (passes that follow the channels between the blades, the blade sides with the
  tool turned to face the walls, a pencil pass along each blade-to-hub fillet, passes round the
  blades' ends), `rotary_wall` (waterlines on the blades' faces, or the flank of the tool),
  `rotary_adaptive_finish` (the whole surface round the bar at one scallop height).
- **Features on a bar:** `helical_knurl` (diamond or straight), `flank_chamfer`, `rotary_thread`
  (an outside screw thread, cut as a lathe cuts one), `rotary_deburr`, `parting` (a neck to saw by
  hand, or cut right through).
- **Limits as handles:** the X, Y and A range ends, a facing's area and depth, a thread's or
  knurl's X ends, a chamfer's corner, the floor and the tip's radius are dragged in the 3D view and
  written to the operation's fields.

![Rotary flowline on the impeller's blade sides](docs/media/flowline-blade-sides.png)

![The selected operation's X and A range as handles in the view](docs/media/range-handles.png)

### Simulation and checks

- **Playback.** The stock is simulated in the background (a tri-dexel of the bar or block, on the
  GPU where there is one) and drawn in 3D, each surface in the colour of the operation that last
  cut it. The playback runs from x1 to x1000 of machine time with a scrubber and each operation's
  stretch under it.
- **Exact stock.** At rest the stock is drawn sharp, ray by ray, never filled from a neighbour; a
  mesh of it follows while the view moves or plays.
- **Material left** colours the stock by how much is left over the part (a colour bar whose ends
  can be typed); where the stock is inside the part, an overcut, it is solid fuchsia whatever the
  bar's ends.
- **Surface finish** colours it by the scallop the actual toolpaths leave between passes, with its
  own legend; `marcam surface-finish` gives the same on the command line.
- **A coverage report** on the command line (`marcam coverage`): the material left, scallop and
  uncut areas of the finished surface (gouges are the gouge checks'), for the whole part, by face class and by operation, with the
  spacing between each ball operation's passes ([docs/testing.md](docs/testing.md#coverage-report)).
- **Checks.** Every program is verified (no fast plunges, no low rapids), gouge-checked against
  the part, and checked for the tool's shank and holder against the stock and the fixture (a
  collision in red, a near miss within 0.5 mm in yellow); rapids through the stock are confirmed
  on the 3D stock; overloaded moves, machine limits and workholding are checked too. The
  **warnings and errors** bar lists them, each with a place that jumps the playback there.
- **Finish test.** Tools > Finish test makes a block (or bar) of domes and dishes cut at different
  scallops, graded by eye into a finish profile kept with the tool for that material; the chart
  says which got which.

![The knob at the end of its programs](docs/media/knob-3d-stock.png)

![The knob's knurl played back on the stock in 3D](docs/media/knob-knurl.gif)

![An impeller's stock coloured by the material left](docs/media/impeller-3d-stock.png)

![Material left on the knob with a toolpath driven 0.5 mm into the part on purpose: the overcut in solid fuchsia, the colour bar beside it](docs/media/matleft-overcut.png)

![Surface finish on the plate example: the dome coloured by the scallop its finishing toolpaths leave, with the legend](docs/media/surface-finish.png)

An impeller cut from a bar (the op test impeller: rotary roughing, pocket roughing, flowline, wall
finishing, deburring, parting), played back:

![The impeller's playback from the bar to the finished part, each operation in its colour](docs/media/impeller-playback.gif)

![The warnings and errors list, opened](docs/media/warnings-list.png)

![The finish test's chart](docs/media/finish-test-chart.png)

### G-code, machines and tools

- **Posts and machines.** Profiles for the Makera Z1, Carvera and Carvera Air (each with 4th axis)
  and a generic LinuxCNC machine (G93 inverse-time feeds); machine limits checked; work offsets,
  canned cycles, G2/G3 arcs, per-setup G-code options. The G-code is computed on the CPU and is the
  same on every host. See [docs/profiles.md](docs/profiles.md).
- **Tools.** A starter tool library with cutting data per material, a finish profile per tool and
  material, bull nose, V-bit, tapered ball and thread mill shapes, importers for Fusion 360 tool
  libraries and machine definitions.
- **Time and feeds.** A machining time estimate with the planner's queue in it; feeds from
  engagement; micro-tool guards.
- **Import and export.** `.nc` per program, `.marcam` projects (a zip of TOML and its part), custom
  toolpaths and whole `.nc` programs in from other tools
  ([docs/custom-toolpaths.md](docs/custom-toolpaths.md), [Import NC](docs/custom-toolpaths.md#import-nc)).
- **An installable app.** The web app installs with the browser's own button and then starts
  offline ([docs/release.md](docs/release.md#installing-the-app-pwa)).

### Agents, scripting and embedding

- **A command line** (`marcam run`, `simulate`, `verify`, `left3d`, `surface-finish`, `coverage`, `suggest`,
  `wizard flip`, `pickables`, ...), a **Python** package, a **WebAssembly/npm** package and a **C**
  library, all on the same JSON API ([docs/embedding.md](docs/embedding.md)); examples for Rust, C,
  .NET, Python and Node, and adapters for SolidCraft and FreeCAD.
- **An MCP server** (`marcam mcp --allow <folder>`) so an agent can open and plan projects,
  simulate, pick features and replace the model ([docs/mcp.md](docs/mcp.md)), and an **agent skill**
  that takes a part idea to checked G-code ([skills/marcam/SKILL.md](skills/marcam/SKILL.md)).
- **Embedding the app.** The engine is a library with a small, versioned API and nothing
  host-specific in it; the web app is plain ES modules over the WebAssembly build.

### Milestones

- **0:** reproduces, byte for byte, the knurled-knob programs that were cut on a Makera Z1
  (`tests/golden/`).
- **1:** rotary finishing from a mesh (STL, 3MF), a radial drop-cutter, a LinuxCNC post.
- **2:** roughing and material-removal simulation; gouge checks; Python and WebAssembly
  packages.
- **3:** the web app (the engine in a Web Worker), tested end to end in headless Chrome.
- Since then: 3-axis setups, carried stock, 4-axis simultaneous finishing, a 3D in-process
  stock, holder and shank checks, live planning. See [docs/roadmap.md](docs/roadmap.md).

## Operations (job reference)

- `rotary_turning`: roughs the stock down to the profile in radial levels with a flat
  endmill moving helically along X, then finishes it in one helical pass.
- `helical_knurl`: a knurl, `pattern` diamond (two families of helical V grooves over a
  conical body) or straight (grooves along X). It comes in from the stock as the operations
  before left it, and says so when the stock stands above the knurl's body.
- `flank_chamfer`: chamfers an edge with the flank of a V-bit while the part turns.
- `rotary_thread`: an outside screw thread round the bar, cut as a lathe cuts one: a 60° V-bit
  stands over the axis while A turns and X advances a lead (`pitch` x `starts`) a turn, X and A
  together, in radial `passes` of equal area to the depth where the V's flanks are ISO's (7/8 H),
  right or left `hand`. It runs out in the air past a free end and stops short of a shoulder,
  lifting out. Picking the turned diameter sets the diameter, the span and the metric pitch; the
  bar is turned to the major diameter first (said when it stands above it).
- `parting`: cuts the part off the bar (or grooves it down to a radius) with a flat end mill
  or a V-bit. The tool feeds in helically as the part turns, its depth per turn and its feed
  falling towards the axis (`taper`). It stops at a neck to saw by hand (`stop_radius`, 0.5 mm
  for a new one, never under 0.2), or, with `through` (Right through), cuts the part off: the
  tip `past_axis` beyond the axis (0.2 mm, at most 1). It can leave a `sliver` core to break by hand, cut a
  groove wider than the tool in steps along X, and chamfer the part's edge first. It starts from what
  the operations before left over its groove; a `top` (the starting depth) typed under that is where its
  helix starts, the tool plunging straight down to it first (said in a warning; deeper than 0.3 of the
  tool's diameter into uncut stock, refused). Over what was already cut it says nothing. Its `x` is
  the groove's part-side edge, picked by clicking the part (snapped to a band's end within
  1 mm), typed, or the part's back by default. Operations after a full cut-off are warned
  about. `examples/knob/knob_parting.marcam.toml` cuts the knob off (golden
  `tests/golden/knob_3_parting.nc`).
- `rotary_rough`: roughs bar stock down to the mesh plus an `allowance`.
  - It cuts in radial levels `step_down` apart; each level is a helix advancing `step_x`
    per turn.
  - At every point the tool sits at the lower of the level and the drop-cutter surface, so a
    level never cuts more than one step and never into the allowance.
  - Levels alternate direction so A stays bounded.
  - `rest`: only where the operations before left stock (on the 3D stock), its bite limited.
- `rotary_parallel` finishes the part mesh with a radial drop-cutter (the tool can be flat,
  ball or V-bit); see its entry below. Its `spiral` is one helix around the axis, advancing
  `stepover_mm` per turn (or `stepover_deg`, that arc at the largest radius, when `stepover_mm` is not set),
  and its `line` passes along X at a constant A. (There is no `rotary_finish` operation any more: it was these
  two. A project, job or script with a `rotary_finish` loads as `rotary_parallel`, every field kept, `around` and
  `along` as `spiral` and `line`, the same G-code; it is not listed, and `marcam ops defaults rotary_finish`
  answers with Rotary parallel's.)

  Straight moves are split wherever the surface rises more than `tolerance` (default
  0.005 mm) above them. With **Two-sided tolerance** (`two_sided_tolerance`, off by default;
  review item C5; on `rotary_flowline` too) they are also split where the surface falls more
  than `tolerance` away under them, where the move stands off the part and would leave up to
  its whole chord error (round a flat, across a groove, a coarse `sample_deg` or `sample_mm`):
  only where both ends of the move are on the surface and the move is longer than 4 tolerances,
  and on picked faces only where the new point is on the picks alone.
  At a vertical wall the tool climbs before it crosses. `spiral` adds
  one full turn at the foot of each wall (`clean_walls`, on by default), because a helix only
  reaches a wall's foot at one angle per turn. If the job has
  no `part.mesh`, `rotary_parallel` uses `part.profile`, revolved into a 720-facet mesh.
  With picked `faces`, `on_faces_by` (advanced, survey item 2) says
  how the tool counts as on them: `height` (the default, as before: dropped on them alone it
  sits as high as on the whole part) or `contact` (it rests on one of their triangles and on no
  other as high, so it does not roll over their edge down a tangent fillet; the moves between
  two points are tested along them too).

  `arc_fit` (advanced, off by default; survey item 26): runs of moves at
  one A on a circle in X-Z (a bead's or a cove's profile), within `tolerance`, are written as
  G2/G3 arcs in G18 (back to G17 after), not straight segments.
- `rotary_parallel`, `rotary_flowline`, `rotary_wall`: 4-axis simultaneous finishing (X and
  A together): passes along X, rings (`ring_spacing`: `constant`, the default, a stepover apart in X; `mean` or `steepest`, a stepover apart on the surface by the mean or the steepest slope of the turn, closer in X where the part slopes) or a spiral; passes that follow the channels between an
  impeller's blades, or its blade sides; waterlines on the blades' faces along their twist. Each
  takes a tool offset in Y where that helps. A flowline over the axis can be a rest finish (`rest_tool`: the
  number of an earlier flowline's bigger ball): it cuts only where its own ball reaches deeper
  than that one could (the fillets at the blades' roots, narrow channel floors).
  On blade sides, `rotary_flowline` varies Y along its
  passes (`follow_walls`, on by default, from each side's offset, typed or worked out): the tool turned to face each
  point of a wall but for 15 degrees, off its tip, as far as the part lets it; then one pass along
  each blade's foot, A and Y together, turned to face the corner it makes with the hub
  (`fillet_pencil`, on by default; `fillet_find` how it finds the foot at each X: `foot`, the
  first point past the wall no steeper than 45 degrees, as before, or `rolling_ball`, where the
  ball touches the wall and the floor at once, followed along X, also on picked faces); and round each blade's ends, its leading and trailing edges
  where it ends before the part and the X range do, from one side to the other, a stepover apart
  down the blade (`edge_wrap`, on by default). The lead-in (`lead_in_mm`, 0.5 mm: how far over where a pass
  starts, or comes back onto the stock, the tool stops rapiding and feeds in at the plunge feed; a rapid down
  to it stays that far clear of the stock) has its own for the pencil pass (`pencil_lead_in_mm`, 0.5 mm,
  which overrides it there); both from 0.2 to 10 mm. `pass_spacing` says how its passes on blade
  sides are spaced where the way down a wall and over the floor is longer at one X than at another,
  or the blades run askew of X: `by_fraction` (the default, as before) cuts every pass at every X,
  each at its share of the way there, so the passes are closer together where that way is shorter
  and across a twisted blade; `on_surface` keeps each pass the stepover from the one before it (the
  ball's centre, square to the pass), the passes that do not fit stopping where the channel narrows
  (the last that fits halfway to the end, no nearer than half a stepover), the second side's going
  up to the first side's last pass (which it counts on: where the shank check leaves moves of that
  one out, the strip is not cut from the second side either), and a stretch that cuts only what
  was cut left out: fewer passes, the scallop the stepover asks for. `cut_direction` says which way its passes are cut:
  `zigzag` (the default, as before), back and forth, each pass linked to the
  next on the surface at the channel's end, so a blade side's wall is on the tool's right on every other pass
  and on its left on the rest; or `one_way`, every pass the same way, the wall on the tool's right
  on every pass: every pass climbs against a blade's wall (the spindle clockwise), while over the
  floor half of each side it cuts mostly conventional: the A+ sides' passes go towards
  -X and the A- sides' towards +X; over the axis every pass towards -X, the side the passes step
  to on its right. The tool goes up to the safe radius after each pass, back over the next one's
  start, down by rapid to the lead-in over the stock and in at the plunge feed; the fillet pencil pass goes the same way and every level round a
  blade's end clockwise seen down the tool. The same passes, so the same surface, for more time in
  the air. With `pass_spacing: on_surface` each stretch of a pass goes the pass's way too, the first in from the
  safe radius and the next ones gone on to along the surface where near (else in from the safe radius
  again); the passes round the blades' ends are as with `by_fraction`. With `passes` `morph` or `geodesic` it changes nothing. Its `y_range` ([from, to], empty: no limit) is
  the Y the tool's centre line may be at: each side's Y and the turns facing the walls are kept
  in it, a side out of its reach is left out, and any stretch still outside is left out with the
  tool lifted over it (`ywindow.rs`); over the axis it must take Y 0 in. In the app it is two
  handles past the part's free end while the operation is selected. `rotary_wall` does the
  same with a ball (`follow_walls`, on by default): Y varies along its waterlines, from its `y_offset`
  With `flank` and a flat end mill (survey item 26) it cuts each wall
  with the side of the tool instead, in one pass along X, the tool's axis along the wall's
  straight line from foot to top (walls ruled across the axis), its end at the foot clear of the
  hub, each pass coming in from beyond the part's free end; where the wall twists under the tool's diameter it is kept clear, leaving that much
  (with a warning past 0.025 mm), and `leave_radial` is the stock left on the walls.

  On blade sides, `rotary_flowline`'s **Blade tip lands** (`tip_lands`, off by default; review item C4) takes the passes on
  over the blades' tips, the land on top of each wall. Off, a side's passes start at the middle of
  the wall's top as the tool off the axis sees it (halfway between the two channels' edges), which
  with a typed Y offset, or on a tall or leaning blade, is not on the land's middle: a strip of the
  land, or all of it, is left. On, with both sides each side starts at the middle of the land's
  highest stretch, half a stepover past it, so the two sides' first passes overlap; with one side,
  at the land's far edge (the land: the wall's top as far as it is no steeper than 45 degrees).
  **Wrap the blades' end faces** (`wrap_end_faces`, off by default; review item C4) is for the levels round the blades' ends
  (`edge_wrap`): a blade that ends less than two ball radii and a sample (`sample_mm`) before the part does (a leading
  edge just behind the hub's front, its face square across the axis) is wrapped too, each level only
  where the tip stays in the X range and over the part, with the part under it, from the blade's own
  top (an end face that leans back is wrapped to its tip); and the tool stays
  upright over the axis all the way round instead of turning to the nearest face. Off, such an end
  is taken for the part's own end and left out.

  How far each point turns is `lean` (in all three, rotary adaptive finishing's steep levels too):
  `per_point` (the default) turns each point on its own; `smooth` chooses the lean along the whole
  pass at once, near the wall's and changing as little as it can, A's turn capped, so the tool does
  not rock from one point to the next on twisted blades and tight fillets. A flowline's blade sides
  with the offset worked out take `side_y`: `one` (the default) one Y for each side, `per_x` one
  for each 2 mm of X, that stretch's own, changing gently along X. `pose_check` is what the gouge
  check takes of the turned poses: `ends` (the default) each pose where it ends, `between` also the
  moves between, in 1 degree steps where the tool turns more. With picked faces, `passes` says
  where a flowline's passes run: `angle` (the default) along the channels by a share of their
  angle, kept to where the tool rests on the picks; `morph` on the picks themselves, the level
  curves of a field between their two sides (from one to the other, never leaving the picks or
  crossing); `geodesic` rings a stepover apart in from the picks' edge. Both turn the tool to face
  the part as `lean` says.

  With faces picked (`faces`), `rotary_wall` finishes only their walls,
  where the tool rests on them alone (not on their edges); off them it lifts and links low, as the
  flowline does. No faces: every wall in its X range.
- With a ball (or a tapered ball), `raster3d`, `waterline`, `rotary_parallel`,
  `rotary_flowline` and `rotary_wall` take a `finish` (0: the best finish, 1: the fastest, the
  slider in their form): it sets the stepover (or step down) for a scallop of 0.002 to 0.02 mm, or
  with the tool's finish profile in the material the stepover and the feed that gives. Without
  it the spacing given is used.
- `rotary_adaptive_finish`: 4-axis simultaneous finishing of the whole surface round the bar (or picked
  faces, or a surface painted finer than its faces: Patches, Grow and Brush, as for `rotary_parallel`) to one scallop height, with the same finish slider as `adaptive_finish`: rows along the bar or
  round it (one helix), levels at constant radius on the walls, pencil passes in corners. Where the
  ball would cut with its tip, the tool stands off the axis in Y (`y_offset`: at most so far; empty:
  the ball's radius; 0: never), and no farther than its shank and holder stay clear of the part. On the
  walls (`follow_walls`, on by default) Y varies along the levels, beyond the ball's radius: the tool
  turned to face each point but for 15 degrees, as far as the part, its shank and its holder let it.
  A ball or a tapered ball; roughing before it.
- `descents` (advanced) on `raster3d`, `waterline`, `adaptive_finish`, `rotary_wall`,
  `rotary_flowline` and `rotary_adaptive_finish`: `plunge` (the default, as before) feeds every
  descent steeper than the ramp at the plunge feed, also a ball following a finished surface
  down; `stock` feeds them at the cutting feed unless the stock as cut so far stands more than a
  finishing allowance (the op's leave + 0.05 mm, at least a tenth of the tool's diameter) above
  the bottom of the tool (half its radius), checked against the stock as it was before each run
  of descents: a first pass in the raw block, a corner the tools before did not reach. The
  program marks the descents fed so, and the NC check holds those to the cutting feed.
- `rotary_pocket`, `rotary_deburr`: 4-axis simultaneous pocket roughing (an impeller's channels,
  cleared adaptively level by level, then once round its walls at each level, off them by the stock to leave) and chamfering of the part's sharp edges with a V-bit.
- `link` (`face`, `pocket`, `contour`, `engrave`, `vcarve`): how the tool gets from one cut to the
  next. `retract` (the default) up to the safe height every time, as before; `stay_down` along the
  floor where the way is already cleared (a pocket's next loop, a contour's next level, an open
  engraving back along its groove) or a hop just over the cleared stock, the safe height only where
  neither is sure or quicker.
- `order` (rotary deburr, adaptive finishing and rotary adaptive finishing): the order their pieces
  (the edges to deburr, the chains of levels on steep walls) are cut in. `nearest` (the default) as
  before; `tour` a tour short as a whole, with less travel between the pieces.

  Over a full turn a rotary pocket's levels join round the axis at a seam the clearing does not
  cross: `seam` (advanced) `start` (the default, as before: at the A range's start) or `part`
  (where the part stands highest round the axis, on a blade or a rib, so no pocket is cleared as
  two halves; on a rib narrower than the tool, its middle; a pass along X each side of the seam
  then takes what the clearing left against the rib's walls there).

  With faces picked (`faces`), `rotary_deburr` chamfers only their edges (one of an edge's two faces
  picked), and `rotary_pocket` clears only where the tool comes down on them (a channel's floor
  picked: that channel); no faces: every edge, the whole range.
- 3-axis (vise, or indexed on the bar): `face`, `pocket`, `drill` (Kiri:Moto set K7: `mark`, a spot
  that deep at each hole instead of the depth, in one pass; `dwell`, seconds at the bottom, `G4`,
  or `G82` in a canned cycle without pecks), `bore`, `probe_feature` (a bore, pocket or boss cut where you
  put it, with X, Y, Z and size handles in the 3D view, for the operator to probe and set the work zero on in a later
  setup; marcam writes no probing code, see [docs/probe-features.md](docs/probe-features.md)), `contour`, `outline`
  (Kiri:Moto's Outline: the part's walls cut with the side of the mill at every step-down, nothing
  picked; at each level the tool keeps clear of everything of the part above it, so a draft or a
  foot fillet is followed level by level and never undercut; `side` outside, inside or both,
  `omit_through` and `omit_pockets`, a `wide` cut-out of more passes further out, a `ramp` in
  along the wall, `tabs` at the bottom; with no `bottom` set it goes down to the part's bottom
  but no lower than the tool reaches from the top before its holder, or a shank wider than its
  flutes, comes within 0.5 mm of the stock, and a warning says where it stopped), `trace` (Kiri:Moto's Trace: picked edges of the part
  followed, open or closed, at any heights: `side` on, inside, outside, left, right or clear
  (inside a closed edge), `follow` along the edge's own heights or level passes from its top,
  `depth` by `step_down`, an `offset` from the edge instead of the tool's radius, `offset_z`, a
  cut `through`),
  `raster3d`, `rough3d`, `waterline`, `adaptive_finish`, `engrave`, `vcarve`, `chamfer` (chamfer or deburr
  outlines and holes with a V-bit) and `thread_mill` (threads in holes or on bosses on a
  helix, right or left hand, as G2/G3 on a vise; a picked hole is threaded inside, the metric size its tap
  drill's, a picked round boss outside at its own size, down to its foot less a pitch above a shoulder).

  Options of the 3-axis operations:

  - A shaped `pocket` and a `contour` take `corner_relief` (advanced; survey item 49): `dogbone` or
    `tbone` cuts into the sharp inside corners the tool's radius leaves round, so a square-cornered
    part fits.
  - An adaptive `pocket` slots where it has no way round; `slots = "trochoidal"` (advanced; survey
    item 18) cuts trochoidal loops there instead where there is room.
  - A shaped `pocket` and a `contour` take `slot_feed` (advanced; survey item 48): the feed's share
    on passes cut full width (a `spiral`'s laps too).
  - A `raster3d` on picked faces links its passes along their edge at depth with `links = "coast"`
    (advanced; survey item 47), where that is quicker than lifting.
  - A `custom` operation posted `verbatim` may be lines alone (an `M0` to stop and look between
    two operations; survey item 50).
  - A `face` faces the stock's top, or only its `x_range` and `y_range` (an area set by hand or
    with its handles in the view; empty: the stock's), or a picked face.
  - A `pocket` is cleared to a flat floor, or (`follow_floor`, set by picking one whose floor is
    not flat) level by level to the part's own. Features picked for a pocket at one top and depth
    are one area, their outlines' union (Kiri:Moto set, K4), and an edge loop is an area down to
    its height; the area can be grown or shrunk (`area_offset`), its corners rounded
    (`area_smooth`), cleared by its walls' lap alone (`walls_only`), or with a `finish_cut` before
    that lap. A `pocket` with `rest_tool` (survey item 43: the bigger tool an earlier pocket
    cleared it with) cuts only what that one could not reach, its corners and narrow slots.
    A `pocket`, a `bore` or a `contour`, an `outline` on a vise and a `drill` on a bar whose `top` is below stock still
    standing there clears that stock on the way down, at its own step down, helix pitch or peck.
  - A flat tool given a `corner_radius` in the project (survey item 41) is a bull nose to the 3D
    finishes and roughing: dropped as one, and a `raster3d`'s scallop sets its stepover (the
    flat's width plus the corner's cusp on floors, less on slopes, found by dropping it on the
    part).
  - A tool given an `edge_radius` (and `runout`) in the project (survey item 39) has its cuts fed
    fast enough for a clean chip ([docs/profiles.md](docs/profiles.md)).
  - A `raster3d` finish (survey item 37) runs in rows (`pattern` "zigzag", the default, or
    "one_way"), or round its range's middle: "spiral" (out from it), "radial" (spokes, the
    stepover apart at the range's edge) or "morph" (a spiral that keeps the range's shape); or in
    rings (`pattern` "rings", Kiri:Moto set K5): offsets stepping in from the area's edge (its X
    and Y ranges, or the faces picked), each dropped onto the surface, the next reached at depth,
    so a round or pocket-shaped area has no row ends at its walls.
  - A `raster3d` finish may target a roughness (survey item 40): `ra` (microns) sets its scallop
    from it, less the feed marks at its feed and the spindle's speed; the program and `marcam run`
    say the estimate (Rz about scallop plus feed marks fz^2/8R, Ra about 0.257 Rz).
  - A `raster3d` given a `max_slope` (survey item 21) finishes only where the surface is at most
    that steep: with a `waterline` whose `min_slope` is a few degrees less, a steep/shallow split
    with an overlap band.
  - A `raster3d` rest finish (`rest_tool`) runs in rows (`rest_mode` "parallel", the default) or
    along the corners ("corner", survey item 33: loops round where the larger tool could not
    reach, `stepover` apart, the last a pencil pass down their middle).
  - A `raster3d`'s `skip_flats` (advanced, off by default; Kiri:Moto's skip flats) leaves the flat
    areas out of the parallel finish.
  - A `waterline` takes `flat_levels` (survey item 29, off by default): a level at the height of
    each flat area of the part too, so no step of up to a step-down is left on a flat (an adaptive
    `rough3d` has one at each flat always); its `flat_finish` finishes the flats as well, at their
    height, in passes across them `flat_stepover` apart (0: 0.4 of the tool).
  - A `waterline` with a `scallop` (survey item 30, 0 by default: levels `step_down` apart) sets
    its levels from it: each as far below the last as the shallowest wall between them allows for
    that scallop (a ball's arc, a flat end's stair), `step_down` apart at most.
  - An adaptive `rough3d` takes `rest_step` (advanced, Rest levels; survey item 26; 0, none, the
    default): after its levels, more this far apart between them, cutting only the terraces the
    levels left on shallow slopes.
  - A `rough3d` on a vise with `short_links` (survey item 16) links pieces under three tool
    diameters apart 1 mm over the stock it has left, not at the safe height.
  - A `rough3d` on a vise given an `mrr_cap` (mm3/s, survey item 15) has each cut's feed set from
    the stock it really takes: slots slowed, light cuts and air sped up (a third of the feed to
    twice it, eased between moves).
  - A `rough3d` in a vise whose range ends at the part's outline (the default) clears on to the
    block's edges, above the jaws; with `inside_only` it clears only inside the part's outline
    seen from above, `omit_through` leaves the part's through-holes uncut, and `cut_out` ends it
    with an `outline` pass round the part at every level (Kiri:Moto's Rough, K3).
  - `adaptive_finish` uses its tool's finish profile in the material unless `no_profile` is set
    (as the finish test's own operations have it).
  - A `chamfer` with `edges = "part"` (survey item 42, a vise) chamfers the part's own sharp
    edges with a face looking up, at any height (`min_angle`: how sharp; `x_range`, `y_range`:
    where), the V-bit's axis through each edge.
  - A `drill` (survey item 34) takes its holes `order` "as_given" (the default) or "shortest"
    (nearest first, then 2-opt), and `chip_break` (as G73: after each peck back up only that much,
    out of the hole at its bottom; 0, the default, out after every peck).
  - A `vcarve` (survey item 32) cuts in rows across (`vcarve_pattern` "raster", the default) or in
    loops round the outline ("offset": the walls and corners cut along, true to the V); `inlay`
    "male" cuts an inlay's plug instead, mirrored to fit the pocket turned over: `start_depth`
    deep at its outline, `glue_gap` in from it.
  - An `engrave` or a `vcarve` on a vise with `project` set (survey item 44) is cut onto the part:
    each point its depth below where the tool rests on the part there (a curved or sloped face),
    not below a flat top.
  - A `contour` is cut `climb` (the default, or the machine profile's `cut_direction`) or
    `conventional`, and can leave tabs holding the part: `tabs` evenly round the outline, or
    placed by hand (`tab_at`, a click on the outline in the app: a fraction of the way round the
    outline as written, so it stays put when the operation is planned again, its direction
    changes or the model is replaced), each `tab_width` long and `tab_height` high;
    `tab_place` "auto" (survey item 31; "even" by default, as before) moves each of the `tabs` to
    the nearest place clear of the outline's corners and of where the cut comes down.
  - A setup may carry tabs for all its cut-outs (Kiri:Moto set K8: `tabs = { count, at, width,
    height }` on the setup: `count` evenly round the part's outline at its bottom, one at each
    point of `at` beside it): an outside contour cutting down to the part's bottom and an outline's
    outside walls leave them when they have no tabs of their own; 3D roughing's cut-out says it
    cannot (its passes clear beside the part to the floor).
  - A block in a vise is checked for its holding (survey item 31): a grip under 2 mm, jaws touching
    a carried stock along less than half a Y face, a cut within 0.5 mm of a gripped face below the
    jaws' top, and a cut right through that leaves the part free of what the jaws hold (no tabs):
    each a warning beside the cuts into the jaws.
  - A `contour`'s walls (survey item 28, each off by default, the contour as before): `ramp` (down
    to each level along the contour at that angle, not plunged), `xy_passes` side by side
    `xy_stepover` apart from the waste side in, `finish_pass` (wall stock the levels leave, taken
    off by one pass at the full depth), `spring_pass`, `lead_overlap` (on past the start before
    leaving), `tab_ramp` (up onto the tabs and down at an angle: tabs wider at the foot) and `open`
    (an open path traced on it, each level back the way the last came). With any of them and no
    `ramp`, `spiral` takes each level down along the contour a lap from the level above; with both,
    the ramp wins. Wall and floor stock are `leave_xy` and `leave_z`.
  - A `contour` can clear the stock beside it too (Mar, 2026-12-30; off by default): `clear_width`
    (this far from the outline, on the side the tool runs) or `clear_rest` (out to the stock's
    edges; inside a hole, all of it). Passes `xy_stepover` apart (0.4 of the tool by default, at
    most 0.7) follow the outline from the outside in, before the contour's own at each level (with
    `spiral`, all of them before it), only where stock is left. They keep off the rest of the part
    where it stands above the level, the other outlines picked and the vise's jaws. With tabs they
    go down to the tabs' top only, so the tabs hold to the stock left there.
  - A `contour` of several regions takes `order` (advanced; survey item 44): `region` (the default)
    cuts each to its full depth in turn; `level` cuts every region's level before any goes deeper,
    so a thin wall between two (a tube's outside and its bore) is cut on both sides a level at a
    time (with tabs: by region).
  - A `contour` takes `corners` (advanced; survey item 26): `sharp`, the default, runs out to where
    the offsets meet at each corner it goes round (an outline's corners, a hole's inside ones) and
    back; `round` goes round them on an arc at the tool's radius (the same cut, a shorter path with
    no sharp turn, written as G2/G3).
  - A `contour` also takes a picked `wall` (a closed vertical wall of the part, outer or a
    pocket's): traced with the side of the mill from the stock's top down to the wall's foot; under
    an overhang (a lip's ledge over a pocket's wall) as close as a cutter from above gets. Picking
    for a contour, the app lists the walls it found on the part (Found:, outer first) to pick with
    a click. A contour with `spiral` on (picking a wall turns it on) goes down in one continuous
    ramp round the outline, at most `step_down` a lap, then a lap at the bottom (with tabs: down to
    their top so, then level by level over them).
  - A rapid that would come straight down into the stock (as the moves before left it) stops above
    it and feeds the rest of the way, with a warning.
- The rotary operations that otherwise cut all the way round (`rotary_turning`, `rotary_rough`,
  `rotary_flowline`, `rotary_wall`, `rotary_deburr`, `helical_knurl`, `flank_chamfer`,
  `rotary_thread`) take an `a_range` [from, to] (degrees, 0 to 360 by default): with less than a
  turn they cut only there, the tool lifted to the safe radius to turn between.
- `custom`: a toolpath from your own G-code (or JSON moves), checked and posted like
  marcam's own. See [docs/custom-toolpaths.md](docs/custom-toolpaths.md).
- `import_nc`: a `.nc` file imported whole into a setup (Mar). Its coordinates are the setup's,
  so it cuts the project's stock, and its tool changes (`T` with `M6`) are the project's tools
  by number, changed in the middle of the operation (a `T` the project lacks is a warning).
  Planned, simulated, checked and posted like the others.
  See [docs/custom-toolpaths.md](docs/custom-toolpaths.md#import-nc).

Each library tool can carry cutting data per stock material and operation type (the tool
library's form); a setup's `material` picks it for new operations, and a project can give a
library tool rows of its own (Tools > Tool numbers > Cutting data), picked before the
library's. See [docs/profiles.md](docs/profiles.md).

## Usage

Build once:

```bash
cargo build --release
```

Plan a job. This writes one `.nc` and one `.png` preview per program and verifies each
program:

```bash
target/release/marcam run examples/knob/knob.job.json --out out
```

```bash
target/release/marcam run examples/knob/knob_finish.job.json --machine linuxcnc --out out
```

The other commands:

- Toolpath smoothing: operations that make dense paths take a `smoothing` tolerance (engine
  default 0.005 mm for finishing, 0.01 for roughing, 0 off). Points are dropped while the
  path stays within it (measured square to the move and along the tool, so a steep wall is
  not cut into), rotary moves are reduced in X, radius and arc length (at most 45 degrees of
  A per move), corners at one Z are rounded where the blend is worth it, and on a vise the
  post writes circular runs as G2/G3 (each replaced move within the tolerance of the arc).
  The knob example keeps `smoothing: 0`, so its programs stay the ones that were cut.
- `marcam verify file.nc [--plunge 60] [--safe 15.5] [--ramp 30]` flags feed moves where Z
  falls faster than the plunge feed, and X/A rapids below the safe radius. It reads `G93`
  (inverse-time) files too. Like the planner, it lets descents gentler than the ramp angle
  (default 30 degrees, each operation's `ramp_angle`) run at any feed; steeper descents and
  plunges keep to the plunge feed. `--ramp 0` holds every descent to it.
- `marcam simulate job.json [--out dir] [--dx 0.05] [--na 720]` runs every program in order
  on one simulated bar (a radial heightmap) and compares the result with the part.
  - It reports rapids through stock, the material left and any gouges.
  - It writes `<program>_stock.png` for each program: a side view, and an unrolled map of
    the material left.
  - It skips tools without a full shape (a V-bit with no `diameter`).
  - A block in a vise (3-axis, box stock) is simulated as the web app does it
    (`simulate_block_job`): a heightmap of the block, `--cell` mm a cell (default from
    `--sim-res`), each program on what the one before left, with the jaws; it writes
    `<program>_stock.png`, the block from above coloured by the material left on the part.
- `marcam run` also gouge-checks each turning, roughing and finishing program against the part.
  On a block in a vise it checks the jaws (a cut below their top past the clamped faces of the stock,
  `JAWS:`) and simulates the block as `simulate` does, at the normal cell, for gouges below the
  part (`GOUGE:`); either makes it exit 1.
- `marcam toolpath job.json` prints the machine-neutral toolpath as JSON.
- `marcam wizard flip project.marcam.toml --setup vise` (survey item 36): the setup's through
  cut-outs stop at the part's bottom (no tabs) and a setup after it faces the block turned over
  down to the part's old bottom. With `--params` `{"register": "dowels"}` (Kiri:Moto's register) it
  also drills two holes through the block on the flip axis beside the part, and the flipped
  setup checks them first (its own program; pins in them hold the turned block where it was).
- `marcam mesh-info part.3mf` prints the triangle count, the bounding box and the largest
  radius about X.
- `marcam suggest part.stl` (survey item 35) prints the smallest block for the part, laid flat
  and rounded up to stock sizes, and the fewest 3-axis setups that reach its faces (`--reach`:
  the tool's flute length), and what none reaches.

Built-in machines are `makera-z1-4axis` (the default), `makera-carvera-4axis`,
`makera-carvera-air-4axis` and `linuxcnc-4axis`. The short names `makera-z1`, `carvera`,
`carvera-air` and `linuxcnc` work too.

The machine comes from `--machine`, else the job's `"machine"`, else the Z1. `--machine`
also takes a profile file or a URL. `run` checks the job against the machine's limits.

Profiles and tool libraries:

- `marcam profiles list` shows the built-in and imported profiles and libraries.
- `marcam profiles show <id>` prints a profile.
- `marcam profiles import <file-or-url>` reads marcam JSON, Fusion 360 `.tools`/`.json` tool
  libraries, or `.mch`/`.f3d` machines. It saves the result to the user profile folder.
- `marcam profiles export <id> --out file.json` writes a profile out.

Jobs can use library tools:

```json
{"number": 1, "library": "makera-starter", "tool": "spiral-o-metal-3.175x12"}
```

See [docs/profiles.md](docs/profiles.md).

## For agents (MCP)

`marcam mcp --allow <folder>` serves marcam to agents over the Model Context Protocol
(Claude Desktop, Claude Code): describe the operations, open and plan projects (the G-code
`marcam run` writes), simulate, feeds and speeds, pickable features, replacing the model.
Files only inside the folders allowed. See [docs/mcp.md](docs/mcp.md).

## Agent skill

[skills/marcam/SKILL.md](skills/marcam/SKILL.md) takes an agent with no context from "I want to
make X" to checked `.nc` files: it asks OpenSCAD or SolidCraft, helps design the part in marcam's
frame, installs marcam, makes the project (stock, holding, tools, operations filled by
`marcam ops defaults`, features from `marcam pickables`), plans, simulates and exports, and
reviews it in the web app. Start it with: "Read and understand the marcam skill at
https://github.com/malvira/marcam/blob/main/skills/marcam/SKILL.md, and be ready to apply it."
Worked examples (a 4th-axis handle, a vise plate, a SolidCraft bushing) are in
[skills/marcam/examples](skills/marcam/examples).

## Web app

Build the engine and serve the repository (Linux, macOS, or Git Bash on Windows):

```bash
sh web/serve.sh
```

In Windows PowerShell, `powershell -File web/serve.ps1` does the same.

Then open <http://localhost:8000/web/>. Nothing is uploaded: the engine runs in your
browser. It starts with a blank project, as File > New gives: import a part, open a project, or pick
one from the Example list. Served by `scripts/serve.py`, the page says in its lower right corner which release it is
(`git describe` of the checkout: a tag such as `v1.2.0`, `v1.2.0-2-gabc1234` two commits past it, or
the commit alone).

The app installs from `localhost` with the browser's own install button (Chrome, Edge) and then starts
without the server, from a copy it keeps current while online. From another machine a browser installs
it only over HTTPS: `scripts/serve.py --cert FILE --key FILE` serves over TLS
([docs/release.md](docs/release.md#installing-the-app-pwa)).

- **File:** New, Open (a `.marcam` project, a `.marcam.toml`, or an older `.marcam.json` /
  `.project.json` / `.job.json`; or drop the file on the page), Save / Save as (one
  `.marcam` file: a zip of the project as TOML and its part, so it opens whole anywhere),
  and Import model (STL, 3MF or STEP, mm or inch). The project's name shows with an
  "unsaved" mark; New, Open and the examples ask before discarding changes.
- **The project tree** (left): the tool library, then each setup with its Stock, Part,
  Fixture, tools and operations. A click anywhere on a row opens its details below the tree,
  where every setting is edited in place and applies as it is changed:
  - a setup's type (Rotary 4th axis, Indexed 3+1, 3-axis vise) as cards at the top; a new
    type converts the setup (the part placed again, the stock re-sized, operations that do
    not fit removed, with an Undo);
  - the stock (a round, square, hex or rectangular bar, or a block; fitted to the part with
    a margin, or typed; or from a file, an STL, 3MF or OpenSCAD blank or casting, placed as in
    its file, centred on the part or at its lowest corner, moved with the handles), and the fixture (chuck, tailstock, vise jaws (left to right or front to back, the fixed jaw on either side: the Jaws line), or None: nothing holds it,
    nothing drawn or checked), drawn and checked, its sizes from presets of your own (one the default
    for new setups);
  - the part, moved with handles in the 3D view (arrows and rings, rotary: along X, round
    and across the axis) or with Center on axis, Flush to front and the like; scaled with its own
    handles (Scale in the Part's Handles row: a cube on X, Y and Z, one in the middle for all
    three) or typed in percent (Locked keeps X, Y and Z equal; Reset to 100%), about its middle;
  - each operation with a badge (✓ planned, • changed, ◐ being planned, ⚠ failed), its
    colour, an eye to hide it, duplicate and delete; dragged (or Alt+Up / Alt+Down) to
    reorder. Add operation offers only the types that fit the setup. Operations that work on
    a feature are picked on the part with a click.
  - **NC exports**: named sets of a setup's operations, each written to its own `.nc` file (⤓),
    its line saying whether the file is in sync; dragged (or Alt+Up / Alt+Down) to reorder,
    which numbers their default names again (`1-T1-Facing`), never one you typed.
    **Export all NC**, under the setups, writes them all, or those of the setup chosen beside it (also
    ⤓ on a setup's line): into a folder you choose (Chrome, Edge) or as one zip, a folder in it for
    each setup when there are several. What cannot be written is listed with why.
    **+ Pack** makes another pack of exports for the setup, with its own files in its own order: each
    pack is planned, simulated and checked for crashes by itself, as if the others were not there.
  - **+ Add setup** adds one that continues from the piece the setup before left, or starts
    from its own stock.
- **Live updating** (on by default; Tools > Update automatically): there is no Generate
  button. Half a second after an edit (never while a mouse button is held) the operations it
  touched are planned again in the background, the others kept (the engine's plan cache).
  The results stay on screen until the new ones come; Download .nc waits for them. Tools >
  Replan all plans everything now.
- **A rapid through the stock** found by the simulation: Download .nc, and an NC export's write,
  name each operation with its rapids through the stock and ask, Continue (saves it as it is) or
  Cancel (saves nothing). Nothing is asked before the simulation of the results lands.
- **Results** (one tab per program): the line count, the verifier, machine limits, the
  estimated time, the holder/shank check, the gouge check, the simulated stock's numbers and
  warnings (each foldable, each entry with a place jumping the playback there), the G-code
  with **Download .nc**, and a side view.
- **The 3D view** (three.js): its toggles, also as keys with the pointer over the view: Part
  (P), Simulated stock (S), the stock's outline (B), Toolpaths (T: all, up to the playhead,
  or none), Rapids (R), the Tool (C), Only the selected operation (O), the Chuck (K) and the
  Tailstock (L), and Play (Space). The simulated stock appears with nothing clicked: the
  uncut bar at once, the simulation's stock when it lands (progress in the ring in the
  view's corner), then its 3D surface.
- **The grid** behind it is in mm from the setup's work zero, so what it reads is the G-code's
  coordinate. Its lines are 0.1, 1, 10, 100 mm apart and so on, finer ones coming in as you zoom;
  numbers along X and Y stand beside the work, the lines through zero are red (X) and green (Y).
  In the view cube's front and side views it shows Z too.
- **Playback:** the tool at its place, the toolpath drawn as it is played (each operation in
  its colour), the stock simulated along in 3D. Speed in machine time, ×1 (real time) to
  ×1000 on a log scale; Step; ⏮ ⏭ to the start of the operation before or after (the Left and
  Right arrow keys too, anywhere but in a field or on the scrubber, where they step one move);
  ⇥ to the end; a scrubber, each operation's stretch under it in its colour with a mark where it
  starts, the scrubber snapping to a mark dragged near it; Space plays and pauses (anywhere but
  in a field or on a button). The label shows the machine time reached of the total and the
  operation playing. Hidden operations are left out of
  everything. Speed and stock are remembered.
- **Simulation grid** (Coarse, Normal, Fine, Ultra, or custom cell sizes): the background
  simulation runs at Coarse first, then at the chosen grid when it is quick; one estimated
  over 30 seconds asks first.
- **Tools > Tool library:** view, add, edit and remove tools and their cutting data, import a
  file or URL (Fusion 360 `.tools`/`.json`/`.mch`/`.f3d` or marcam JSON), export JSON.
- **Tools list of a setup (in the tree):** ✕ takes a tool out of the setup (refused, naming the
  operations, while one uses it); dragging a tool row to a new place renumbers the tools in that
  order, and the operations and NC files follow.
- **View > Colours:** every colour the 3D view draws with, kept in this browser, with Reset.

`node web/tests/e2e.mjs` drives the page in an installed Chrome or Edge in headless mode,
over the DevTools protocol, with no npm packages. It checks:

- the knob programs match the golden G-code byte for byte, with 0 issues;
- the 3D view renders and the scrubber works;
- **Download .nc** saves the right file;
- the simulation (in 3D) shows no gouges, and the playback's stock matches it;
- the LinuxCNC post uses G93;
- live planning, the setups, carried stock, the handles and error messages;
- the mesh rough/finish job;
- the phone layout.

The test saves screenshots to `web/tests/screenshots/`.

## Python and WebAssembly

Both packages expose the same JSON API:

- `plan_and_post(job, machine, mesh)` returns each program's G-code, verifier issues, gouge
  check and a tool-tip polyline.
- `simulate(job, ...)` returns the stock heightmap after each program.
- There are also `example_job`, `machine` and `version`.

Python: build the wheel with the standard library only, then install it:

```bash
python scripts/build_wheel.py
```

```bash
pip install target/wheels/marcam-0.1.0-cp39-abi3-win_amd64.whl
```

The wheel name depends on your platform. To use it:

```python
import marcam
res = marcam.plan_and_post(marcam.example_job(), machine="linuxcnc")
print(res["programs"][0]["gcode"][:200])
```

WebAssembly: `scripts/build-wasm.sh` (or `.ps1`) writes `web/pkg/marcam.wasm` and
`marcam.js`. The module has plain exports, so wasm-bindgen is not needed. `marcam.js`
wraps them for browsers and Node:

```js
import { load } from "./pkg/marcam.js";
const cam = await load(new URL("./pkg/marcam.wasm", import.meta.url));
const res = cam.planAndPost(cam.exampleJob(), "makera-z1");
```

`scripts/check.sh` runs everything:

- `cargo fmt` and `cargo clippy`;
- the Rust tests;
- the WebAssembly package under Node, checked against the golden G-code;
- the Python wheel, installed in a fresh venv and tested;
- the C ABI, the embedding examples, the adapters, and the web app's suites.

`scripts/check.sh --fast` is the merge gate. See [docs/testing.md](docs/testing.md).

## Examples

`examples/knob/` has the jobs, the revolved `knob.stl` and, in `output/`, the G-code and
PNG previews they produce, and in `output/sim/` the simulated stock after each program. You
can look at all of these without running anything. Each preview
has two panels: a side view (X against radius, with the finished part filled in grey) and
an unrolled view (X against A, coloured by radius).

## Coordinates

- A rotates the part about X, in degrees. Positive A turns it right-handed about +X.
- X0 is the front face of the part, which extends toward -X.
- Y0/Z0 is the rotation axis, so Z is the radius at the tool tip.
- Units are mm.

A mesh goes on the axis with `part.mesh.axis` (`"x"`, `"y"` or `"z"`: the mesh axis that
becomes X) and `part.mesh.translate`.

## Tests

```bash
cargo test
```

The tests cover:

- the golden G-code;
- the drop-cutter against a brute-force search, and against the analytic knob profile
  (worst error about 1e-4 mm);
- finishing paths, which must never dip more than 0.01 mm below the part;
- the simulated stock after mesh roughing and finishing: no gouges, the allowance kept, and
  the body within 0.06 mm of the part;
- G93 feed arithmetic;
- the mesh import formats;
- the CLI end to end;
- seeded fuzzing of planning and the simulation (`crates/marcam-wasm/tests/fuzz.rs`):
  random parts and operations pushed to extremes, each planned, posted and played back,
  failing on a panic, a NaN, too much time or too much memory. A fixed set runs with
  `cargo test`; `MARCAM_FUZZ_CASES=500` runs more, `MARCAM_FUZZ_SEED=<n> MARCAM_FUZZ_CASES=1`
  replays one (`web/tests/simfuzz.mjs` is a smaller run in the browser).

### New features: checked as a person sees them

Every new feature gets a check in usereye (`web/tests/usereye.mjs`, its sections in the views under
`web/tests/usereye/`) before it is merged or deployed.
The check takes the path a person would, with real mouse and keyboard input in a fresh page:

1. Find the feature by its name on screen.
2. See its fields.
3. Use it.
4. See its result on screen.

After deploying, run usereye again against the deployed app
(`node web/tests/usereye.mjs --url <the app's address>`). A feature is not done, or live,
until that passes. Engine tests and `e2e.mjs` are not enough on their own: they set the
project directly and can pass while the feature is hidden from a person.

The browser suites run in software GL (on Linux, on Windows and in CI); only the timing ones
(`perf.mjs`, the probes) use the GPU, one at a time on the whole machine (`web/tests/gpu_guard.mjs`).
`MARCAM_E2E_GPU=1` runs a suite on the GPU, with the same guard. On Windows the guard also stops a
run (exit 86) when the GPU driver resets; on Linux it shares the GPUs with an llm-server
([docs/testing.md](docs/testing.md#gpu-and-webgl)).

The merge checklist:

1. `scripts/check.sh --fast` green (10 minutes at most, serious breakage only).
2. The feature's usereye check added and passing: `node web/tests/usereye.mjs --only "<words of
   its heading>"` (the core path and that section).
3. Merged and deployed.
4. usereye green against the deployed app.

The full suite (`scripts/check.sh`) runs in the background, in CI nightly and on a
`full-*` tag; it runs every check whatever fails. `node scripts/full-suite.mjs` lists what its
last run found; those go to the fix queue and are fixed in a later batch, they don't block a
merge.

Planning and simulating are bounded: an operation set too fine to plan (more than 2 million
moves, or 300 million units of surface checking) fails in seconds with the reason, and a
simulation estimated to take longer than 10 minutes in a browser is refused, naming the
finest resolution that fits (the app asks first about anything over 30 seconds, and shows a
progress ring in the 3D view that cancels on a click).

## Layout

- `crates/marcam-core`: the library (`marcam`). It holds the job schema, geometry, mesh
  I/O, the drop-cutter, the strategies, the toolpath IR, the post-processor, the verifier
  and the PNG previews.
- `crates/marcam-cli`: the `marcam` binary.
- `crates/marcam-wasm`: the WebAssembly build and its JSON API (`js/marcam.js` wraps it).
- `crates/marcam-py`: the Python bindings (pyo3, abi3, Python 3.9 or later).
- `crates/marcam-capi`: the C ABI. `crates/marcam-step`: STEP import. `crates/marcam-gpu`: the
  optional GPU simulation. `adapters/`: SolidCraft and FreeCAD.
- `web/`: the browser app (`index.html`, `app.js`, `worker.js`) and its test suites.
- `scripts/`: the build and check scripts.
- `crates/marcam-core/profiles/`: built-in machine profiles and tool libraries
  (`profiles/_downloads/` at the root is a git-ignored cache of vendor files).
- `docs/`: the profile formats, Makera sources and the roadmap; start at
  [CONTRIBUTING.md](CONTRIBUTING.md) and [docs/architecture.md](docs/architecture.md);
  [docs/embedding.md](docs/embedding.md) for embedding marcam (Rust, C/C++, C#/.NET, Python,
  JavaScript; runnable examples in `examples/embed/`) and
  [docs/packaging.md](docs/packaging.md) for the crates, wheel and npm package (prepared,
  not published).
- `examples/`: example jobs and their outputs.
- `tests/fixtures/`: test fixtures. These are the knob's original Python part and G-code
  generators, and a synthetic Fusion-format tool library. `crates/marcam-fixtures`
  regenerates `examples/knob/knob.stl`. Part generation is a fixture concern, not an engine
  feature.

## License

Apache-2.0. See `LICENSE`.
