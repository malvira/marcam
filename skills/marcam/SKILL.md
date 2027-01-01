---
name: marcam
description: Use to design a part in OpenSCAD or SolidCraft and machine it with marcam (4th-axis and 3-axis CAM) - install marcam, make the project, set up stock, holding, tools and operations, check and simulate, and export the .nc G-code files. Load when the user wants to make a part on a CNC (Makera Z1, Carvera, Carvera Air, LinuxCNC), mentions marcam, or asks for G-code from a model.
---

# marcam: from a part idea to checked G-code

**Use it**: tell your agent "Read and understand the marcam skill at
https://github.com/malvira/marcam/blob/main/skills/marcam/SKILL.md, and be ready to apply it."

marcam (https://github.com/malvira/marcam) is an open-source CAM engine for 4th-axis (rotary)
and 3-axis milling, in Rust, with a command line (`marcam`), an MCP server (`marcam mcp`) and a
web app that runs the engine in the browser. This skill takes a user from "I want to make X" to
`.nc` files they can run, in five stages:

1. **Intake**: ask what they are making and how (below).
2. **Install** marcam (and OpenSCAD or SolidCraft).
3. **Design** the part so it can be machined, in OpenSCAD or SolidCraft, and export a mesh.
4. **Make the marcam project**: stock, holding, tools, operations.
5. **Plan, check, simulate, export** the `.nc` files, review them in the web app, hand off.

Work in a project folder of your own (called `work/` below), never inside the marcam checkout.
All lengths are mm, angles degrees, feeds mm/min. Two worked examples, each run to checked
G-code, are in `skills/marcam/examples/` of the checkout: a 4th-axis handle and a vise plate in
OpenSCAD, and a flanged bushing built with SolidCraft's command line.

## When you have just read this skill

If you were asked only to read the skill and be ready, say in two or three lines what you can do
(design a part in OpenSCAD or SolidCraft, then make the marcam project and the G-code), then ask
the intake questions. Do not install or build anything until the user has answered.

## 1. Intake: ask first, in one message

Ask these together and wait for the answers. Offer the default in brackets so a short answer works.

1. **CAD route: OpenSCAD or SolidCraft?**
   - OpenSCAD: a text `.scad` file, parametric through Customizer variables; best for parts made
     of simple solids (turned shapes, plates, knobs, pins, brackets). marcam's web app opens a
     `.scad` directly and shows its variables as live fields.
   - SolidCraft: a parametric B-rep CAD (sketches, fillets, holes, threads) driven through its MCP
     server or headless with `solidcraft-cli`; best for parts with fillets, chamfers, shells or
     many features. marcam reads the saved design (`.sc`) itself, its parameters as live fields
     in the web app and `--param` on the command line, and keeps its real faces for picking
     (STEP works too).
2. **The part**: what it is for, its rough size, the important dimensions and fits (bearing bores,
   threads, mating parts), a sketch, photo or drawing if they have one.
3. **The machine** [Makera Z1 with 4th axis]: Makera Z1, Carvera, Carvera Air, a generic LinuxCNC
   4-axis, or another (it can be imported: see section 5).
4. **How it is held** [ask; suggest from the shape]:
   - a round (or square, hex) bar on the 4th axis, cut 4-axis simultaneous (turned and wrapped
     shapes, impellers, knobs, knurls, threads, anything round);
   - a bar on the 4th axis cut at fixed angles (indexed 3+1: flats, cross holes, pockets on the
     sides of a bar);
   - a block in a vise (3-axis: plates, brackets, pockets, 3D surfaces), possibly flipped for a
     second side.
5. **Stock material and size** [aluminium]: the bar's diameter and length, or the block's size.
6. **Tools they have** [the Makera starter set]: diameters and kinds (flat, ball, V-bit, drill,
   thread mill), flute lengths. Ask the minimum inside radius they can cut (half the smallest end
   mill's diameter).
7. **Their computer** (Windows, macOS or Linux) and whether marcam is already installed and
   served (for example at http://localhost:8000/web/).

Then restate the plan in a few lines (route, holding, stock, the operations you expect) and get a
yes before designing.

## 2. Install

### marcam

Needs: git, Rust (stable; the repo's CI pins 1.99.1, with `rustfmt`, `clippy` and the
`wasm32-unknown-unknown` target for the web app), Python 3, and for the web app Chrome, Edge or
Chromium. On Windows run the `.sh` scripts and the commands below in Git Bash.

```bash
git clone https://github.com/malvira/marcam
cd marcam
cargo build --release -p marcam-cli     # target/release/marcam (marcam.exe on Windows)
cargo build --release -p marcam-step    # only for STEP parts: marcam-step, the same command that also reads STEP
```

Use `marcam-step` everywhere this skill says `marcam` when the part is a STEP file or a
SolidCraft design (the SolidCraft route). It fetches SolidCraft's kernel from git on first build, so it takes longer (a few
minutes).

Check the build with the example the engine is tested on:

```bash
target/release/marcam run examples/knob/knob.marcam.toml --out /tmp/knob-out
cmp /tmp/knob-out/knob_1_profile.nc tests/golden/knob_1_profile.nc && echo same
```

It prints each program with `0 issue(s)` (and a warning that feeds reach past the controller's
cap, normal on the 4th axis: see section 6), and the two files must be the same.

Put the binary on the PATH or call it by its full path. Commands below write `marcam`.
`marcam --help` lists every command; `marcam ops show <type>` every field of an operation.

### The web app (to review what you made, and for the user)

If the user already has marcam served (for example at http://localhost:8000/web/), use that and
never stop or restart it. Otherwise, from the checkout:

```bash
sh scripts/build-wasm.sh          # the engine for the browser: web/pkg/
sh scripts/get-openscad.sh        # only for .scad parts: OpenSCAD's official WebAssembly build
sh scripts/build-step-wasm.sh     # only for STEP parts
python scripts/serve.py 8002 .    # then open http://localhost:8002/web/
```

Use a free port (8002 here); if 8000 is free and the user wants it, `sh web/serve.sh` builds and
serves on 8000. On Windows: `powershell -File web/serve.ps1 -Port 8002`. The page shows its
release (a `git describe` string) in its lower right corner. It starts with a blank project: open
one (File > Open), import a part, or load one from the Example list. What was open before is not
opened again by a reload: save first.

### OpenSCAD (route 1)

Install OpenSCAD 2021.01 or later (a 2024+ nightly renders far faster with
`--backend=manifold`): https://openscad.org/downloads.html. Check: `openscad --version`. On
Windows the command is usually `"C:\Program Files\OpenSCAD\openscad.exe"`, or wherever the
portable zip was unpacked; call the `openscad.com` beside it, which prints to the console.

### SolidCraft (route 2)

Install SolidCraft (https://github.com/tangency-labs/solidcraft, downloads in its README). Two
ways to drive it:

- **Headless, no app**: `solidcraft-cli run part.json --out part.step --out part.stl --save
  part.sc` replays a JSON command script (`{"commands": [{"command": ..., "params": ...}]}`, the
  same commands as the MCP `batch`) and writes the files; `solidcraft-cli eval --in part.sc`
  prints each body's volume, bounding box and face count to check it.
- **Through its MCP server**, connected to your agent as its `docs/mcp.md` says (`batch`,
  `measure`, `screenshot`, `export`).

Either way, first install and read its modelling skills, which teach the commands (plan as
numbers, build in a few batches, verify with `measure` or `eval`):

```bash
git clone --depth 1 https://github.com/tangency-labs/solidcraft
cp -r solidcraft/skills/solidcraft-{modeling,editing,checking} ~/.claude/skills/
```

(Windows PowerShell: `foreach ($s in 'modeling','editing','checking') { Copy-Item -Recurse
solidcraft\skills\solidcraft-$s $HOME\.claude\skills\ }`.) Read `solidcraft-modeling/SKILL.md`
and its `reference.md` before the first SolidCraft command.

### Optional: marcam as an MCP server

The same engine as tools (`describe`, `open_project`, `operation_defaults`, `plan`, `simulate`,
`feeds`, `pickables`, `replace_model`, `add_custom_toolpath`; with `import_nc: true` it adds a `.nc`
as an Import NC operation: its `T`/`M6` tool changes are the project's tools by number), files only inside allowed folders:

```bash
claude mcp add marcam -- /full/path/to/marcam mcp --allow /full/path/to/work
```

The command line below does everything the MCP server does; use whichever you have.

## 3. Coordinates: design the part where marcam wants it

Model the part in marcam's own frame. Then the project needs no placement and the
user's numbers match the G-code.

**4th axis (rotary and indexed setups)**
- X is the rotary axis. The bar's front end is X = 0 and the bar runs to X = -length (the chuck
  is at the back, -X). Put the part's front face at X = 0 too, so the part extends towards -X.
  Y0/Z0 is the axis; Z is the radius at the tool tip; A turns the part about X. The programs'
  zero is the bar's front on the axis (`marcam work-zero <project>` shows it).
- marcam does not face the bar's end: saw and face it square before, or leave the part's front
  a little behind X = 0 and cut it with the operations.
- In OpenSCAD: build the part along Z, then `rotate([0, 90, 0])` and translate so the front is at
  X = 0 and the back at X = -L (see the template below). Equivalently a project can say
  `axis = "z"` on the model, but modelling on X is clearer.
- The bar is longer than the part (`length` of the stock): the part, the parting groove
  (2 to 4 mm) and the length held in the chuck (15 to 20 mm).

**Vise (3-axis)**
- X and Y in the vise's plane, Z up; a new vise clamps left to right: the jaws grip the block's
  X faces (its low and high X sides), fixed jaw on the left (`[setups.holding] orientation =
  "x_left"`; `x_right`, `y_front`, `y_back` are the others). A project saved without
  `orientation` keeps the older front/back jaws (`y_front`): its jaws grip the Y faces. In the app the Fixture details' Jaws line sets it (fixed jaw left or right, front or back). The setup's own zero is the block's low X/Y corner at its top (Z = 0 is the top of the
  stock). A new vise setup's WCS defaults to the lower-left corner of the stock's top face.
- The jaws hold the block's bottom 3 mm (or a third of its height if that is less; set
  `[setups.holding] jaws = <mm>`). Nothing can be cut there. Size the block so that:
  - round the part there is at least the cut-out tool's diameter + 1 mm of stock (the tool
    runs outside the outline);
  - the part's bottom is at least 0.5 mm above the jaws' top, so a cut-out that breaks through
    stays clear of them;
  - the top has 0.5 to 1 mm to face off.
- Model the part inside the block, its top at or just below Z = 0. For example a 60 x 40 x 10
  plate in a 70 x 50 x 15 block: the part from (5, 5, -11) to (65, 45, -1), the block
  `min = [0, 0, -15]`, `max = [70, 50, 0]`, the jaws up to Z -12.
- Anything that must be cut below the jaws needs a second setup that flips the block.

## 4. Design for machining (both routes)

Decide every number first, then model. Check these rules before you export, and tell the user
about any you had to bend:

- **Inside corners** seen from the tool direction need a radius at least the end mill's radius
  (+0.1 mm). A pocket with sharp inside corners keeps the tool's radius there.
- **Depth vs tool**: a pocket or wall deeper than the tool's flute length (3 x its diameter is a
  safe limit for small end mills) needs a longer tool or a different approach. On the 4th axis
  the same holds radially: a cut from the bar's radius down to radius r needs a flute longer than
  (bar radius - r), or the holder check fails (see parting below).
- **Walls**: aluminium 1 mm minimum, plastic 1.5 mm, wood 3 mm, unless the user accepts the risk.
- **Holes**: size them for the drill or the tap drill (M3 tap drill 2.5, M4 3.3, M5 4.2, M6 5.0,
  M8 6.8). The Makera starter library's drills go up to 3.175 mm (`drill-0.2` to `drill-3.175`);
  a hole with no drill its size is bored (helical, `bore`) with an end mill smaller than it.
  Threads are milled (`thread_mill` in a vise, `rotary_thread` round the 4th axis); model the
  hole at its tap drill size or the boss at its major diameter, not the thread itself.
- **Undercuts**: in a vise, everything to cut must be visible from +Z (or from -Z in a flipped
  second setup). On the 4th axis, everything must be visible from some radial direction; the tool
  can also stand off the axis in Y for steep walls.
- **Floors**: a pocket of any floor is found, flat or curved (a floor with fillets into the
  walls, a dish): `marcam pickables` lists it by its rim, "Pocket ..., curved floor" when it is
  not flat, cleared with `pocket` and `follow_floor = true`, then finished with a ball
  (`adaptive_finish`, `raster3d`). A flat face is offered on its own only where every facet is
  within about 2.5 degrees of horizontal and the region is flat: faces are split at edges
  sharper than 30 degrees, so a tangent fillet joins the floor to it. To keep a filleted floor's
  flat part as a flat face of its own (to face it, or pocket it flat), end the fillet with a
  0.002 mm step down at its foot (a "lip"), or a crease sharper than 30 degrees.
- **Curved surfaces** need enough facets: OpenSCAD `$fn = 96` to 128 for round parts (or
  `$fa = 1; $fs = 0.2`); SolidCraft exports STEP, so this does not apply there.
- **One solid**: the mesh must be closed and manifold. No zero-thickness walls, no coincident
  faces between unioned solids (overlap them by 0.01 mm).
- **Holding**: on the 4th axis, a part that is cut off the bar (`parting`) is held only by its
  back until the end; parting leaves a neck to saw by hand by default (`stop_radius`). In a
  vise, a part cut out of the block needs tabs (`contour` with `tabs`) or a second setup.

### Route 1: OpenSCAD

Write the part as one `.scad` file with its dimensions as Customizer variables at the top (the
web app shows them as fields and re-renders on change). Comment the frame and units at the top.

```openscad
// <part name> for marcam. Units mm. 4th axis: X is the rotary axis, front face at X0,
// the part extends to -X. Render: openscad -o part.stl --export-format=binstl part.scad

/* [Body] */
length = 40;        // [10:1:120]
diameter = 20;      // [4:0.5:60]
/* [Bore] */
bore_d = 6;         // [0:0.1:20]
bore_depth = 10;    // [0:0.5:40]

/* [Hidden] */
$fn = 128;
eps = 0.01;

rotate([0, 90, 0])                    // the part built along +Z, laid on X
  translate([0, 0, -length])          // front at X0, back at X -length
    difference() {
      cylinder(d = diameter, h = length);
      translate([0, 0, length - bore_depth]) cylinder(d = bore_d, h = bore_depth + eps);
    }
```

(Careful with signs: `rotate([0, 90, 0])` sends +Z to +X, so build from z = -length to z = 0 as
above and the front lands at X = 0. Always check with `marcam mesh-info` as below.)

Turned shapes: build them from `cylinder`s, cones and tori (`rotate_extrude()` of a circle set
off the axis), not from `rotate_extrude()` of a profile with an edge on the axis: that leaves
zero-area triangles along the axis, which marcam reads as open edges (`marcam left3d` then
warns "the part's mesh: N open edge(s)"). `skills/marcam/examples/handle.scad` shows a rounded
front and a groove made this way.

For a vise part, model it directly in the block's frame (section 3) with no rotation.

Render and check:

```bash
openscad -o work/part.stl --export-format=binstl work/part.scad   # add --backend=manifold on 2024+
marcam mesh-info work/part.stl
```

`mesh-info` prints the triangle count, the bounding box and the largest radius about X. Compare
the box with your numbers (4th axis: X from -length to 0, Y and Z within +-radius; vise: inside
the block, top at or below Z = 0). If it is wrong, fix the `.scad`, not the project.

Show the user the part: a PNG from OpenSCAD (`openscad -o part.png --imgsize=800,600
--viewall --autocenter part.scad`) or the web app (File > Import part (STL, STEP, SCAD), or
drop the `.scad` on the page: it renders in the browser and shows the variables as fields).
Iterate until they approve the shape.

### Route 2: SolidCraft

Follow the `solidcraft-modeling` skill: write the plan as numbers (parameters, every feature,
the expected volume and bounding box), build in a few batches, and verify each stage against
the numbers you computed. Model in marcam's frame (section 3): for a 4th-axis part, the axis of
revolution on X, the front face at X = 0, the part towards -X; for a vise part, its top at
Z = 0 or below and its corner at the origin. `solid.cylinder` takes `"axis": "X"` and a `base`
(the centre of its back end) that may be an expression, so a turned part goes straight on X:

```json
{"commands":[
 {"command":"parameters.add","params":{"name":"body_d","expression":"16 mm"}},
 {"command":"parameters.add","params":{"name":"body_l","expression":"20 mm"}},
 {"command":"solid.cylinder","params":{"diameter":"body_d","height":"body_l","base":["-body_l",0,0],"axis":"X","operation":"new","name":"Body"}},
 {"command":"solid.chamfer","params":{"edges":[[0,8,0]],"distance":1,"name":"FrontChamfer"}}
]}
```

Headless: `solidcraft-cli run work/part.json --out work/part.step --out work/part.stl --save
work/part.sc`, then `solidcraft-cli eval --in work/part.sc` (volume as `mass_g / density_g_cm3
* 1000` mm3, `bbox`, `faces`, `closed`) against your numbers; `solidcraft-cli snapshot --in
work/part.sc --out work/part.png --view iso` for the user. Through MCP: `measure`, then
`screenshot`, then

```text
export {"path": "work/part.step"}
export {"path": "work/part.stl"}
save   {"path": "work/part.sc"}
```

Iterate until the user approves. Then `marcam-step mesh-info work/part.sc` and compare the
box. Use `marcam-step` for every marcam command on a SolidCraft part, and name the `.sc` design
itself as the model's `file`: marcam builds it (its B-rep faces as pickable faces, each with its
SolidCraft name). Its parameters stay live:

- `marcam-step mesh-info work/part.sc --param "body_d=18 mm"` (any number of `--param NAME=EXPR`,
  and `--configuration ROW` for a configuration row) builds it at other values;
- `marcam-step replace-model work/part.marcam.toml part work/part.sc --param "body_d=18 mm"
  --out work/part.marcam.toml` puts it in the project at those values: they are kept in the
  model (`solidcraft = { file, values, configuration }`), every command then builds it at them,
  and each operation's picks follow their faces by name (a pocket made deeper stays picked; one
  whose feature is gone is reported). MCP `replace_model` takes `values` and `configuration`;
- in the web app the Part pane shows the design's parameters (favourites first, configuration
  rows, Reset) and replans as they change; a saved `.marcam` keeps the design beside its STL.

A STEP export works too (name the `.step` as the model's `file`), without the parameters. The
web app reads STEP and designs once `scripts/build-step-wasm.sh` has been run. marcam also ships a SolidCraft plugin
(`docs/adapters/solidcraft.md`) that plans one operation on an open body; for a whole job, the
project route below is the one to use.

## 5. Make the marcam project

A project is a TOML file, `work/<name>.marcam.toml`, with the part file beside it. Start from the
nearest example in the marcam checkout and change it, rather than from nothing:

| Example | Shows |
| --- | --- |
| `skills/marcam/examples/handle.marcam.toml` | 4th axis from an OpenSCAD mesh: rotary rough, finish, parting |
| `skills/marcam/examples/plate.marcam.toml` | vise from an OpenSCAD mesh: face, curved-floor pocket, ball finish, drill, cut out with tabs |
| `skills/marcam/examples/bushing.marcam.toml` | 4th axis from a SolidCraft STEP (`marcam-step`) |
| `examples/knob/knob.marcam.toml` | 4th axis: turning a revolved profile, diamond knurl, V-bit chamfer |
| `examples/knob/knob_finish.marcam.toml` | 4th axis from a mesh: rotary rough and finish |
| `examples/knob/knob_indexed.marcam.toml` | indexed 3+1 operations on a bar |
| `examples/knob/knob_parting.marcam.toml` | parting off |
| `examples/knob/knob_two_setups.marcam.toml` | two setups, the second starting from the first's stock |
| `examples/plate/plate.marcam.toml` | vise: face, pocket, drill, bore, contour, 3D raster |
| `examples/ring/ring.marcam.toml` | engraving and V-carving wrapped round a bar |
| `examples/plaque/plaque.marcam.toml` | an image relief |

The skeleton (4th axis, a mesh part). Every setup needs `operations` and `outputs`, so a new one
says `operations = []` and `outputs = []` (above its `[setups.stock]`) until the first operation
and output tables replace them:

```toml
schema_version = "0.2"
name = "my part"

[[models]]
id = "part"
name = "part.stl"
kind = "mesh"
file = "part.stl"          # beside this file; part.step with marcam-step
axis = "x"                 # the mesh axis that becomes the rotary X (modelled on X: "x")
translate = [0.0, 0.0, 0.0]

[[tools]]
number = 1
library = "makera-starter"
tool = "spiral-o-metal-3.175x12"

[[tools]]
number = 2
library = "makera-starter"
tool = "ball-metal-2x6"

[[setups]]
id = "s1"
name = "4th axis"
kind = "rotary"            # "rotary" (simultaneous), "indexed" (3+1) or "vise"
machine = "makera-z1-4axis"
material = "aluminium"     # picks the tools' cutting data for new operations
clearance = 3.0
part = ["part"]
spindle_rpm = 12000
operations = []            # until the [[setups.operations]] tables below
outputs = []               # until the [[setups.outputs]] tables below

[setups.stock]
shape = "cylinder"
radius = 11.0              # the bar's radius, not its diameter
length = 60.0

[setups.holding]
kind = "rotary_chuck"
tailstock = false

# [[setups.operations]] ... (below)

# [[setups.outputs]]       # one .nc file per output
# name = "part_1_rough_finish"
# title = "Rough and finish"
# operations = ["op1", "op2"]
```

For a vise: `kind = "vise"`, `[setups.stock] shape = "box"`, `min = [x, y, z]`, `max = [x, y,
0.0]`, and `[setups.holding] kind = "vise"`. Other stock: square, hex and rectangular bars,
`from_previous` (the stock the setup before left, optionally `turn = "y180"` to flip it) and
`file` (a blank or casting from an STL, 3MF or rendered `.scad`, beside the project; a fixture
plate and its blank in one file too: `simulate` cuts it as it is); see `docs/api.md`, "The
document".

**Machines**: `makera-z1-4axis` (the default), `makera-carvera-4axis`, `makera-carvera-air-4axis`,
`linuxcnc-4axis` (G93 inverse-time feeds). `marcam profiles list` shows them; `marcam profiles
import <file-or-url>` reads a Fusion 360 machine (`.mch`, `.f3d`) or tool library (`.tools`,
`.json`).

**Tools**: `marcam profiles show makera-starter` prints the starter library as JSON (flat
`spiral-o-*`, `spiral-o-metal-*`, `corn-*`, ball `ball-*`, `ball-metal-*`, tapered balls
`hozly-tapered-ball-*`, V-bits `vbit-90-3.175` and `chamfer-90-*`, engraving bits, drills
`drill-*` up to 3.175, thread mills `thread-m*`), each with its flute length, shank and cutting
data per material. The `-metal-` tools are the ones for metal. A tool the user has that is not
there goes in inline:

```toml
[[tools]]
number = 3
description = "6 mm 3-flute flat, 20 mm flute"
kind = "flat"              # flat, ball, vbit (angle = 90), ...
diameter = 6.0
flute_length = 20.0
```

Materials: aluminium, brass, copper, mild steel, stainless steel, titanium, hardwood, softwood,
plywood, mdf, acrylic, polycarbonate, pom, nylon, hdpe, pvc, pcb/fr4, machining wax, foam. The
starter library has cutting data for aluminium, brass, copper, hardwood, softwood, acrylic,
polycarbonate, pom, pcb/fr4 and carbon fiber; for the others marcam computes it.

### Operations: let marcam fill them

Never write an operation's fields from memory. Ask marcam:

```bash
marcam ops list                                   # every type: group, tools it takes, geometry
marcam ops show rotary_parallel                   # its fields as JSON: unit, range, choices, help
marcam ops defaults rotary_parallel work/part.marcam.toml --setup s1 --tool 2
```

`ops defaults` prints a whole operation as JSON with every field filled from the setup, the
tool, the machine's limits and the material's cutting data. Write it into the project as a
`[[setups.operations]]` table (TOML: `key = value` per field, the same values; `"type"` and
`"tool"` included), give it an `id` (`op1`, `op2`, ...) and a `name`, change only what you mean
to change, and add its id to an output. Then:

```bash
marcam ops check work/part.marcam.toml            # every operation's fields valid
```

What the defaults do not know, set yourself:

- **Where on the part (3-axis)**: a vise operation's defaults do not use the part's features: a
  pocket gets a placeholder `rect`, a contour the part's bounding rectangle, a drill one point
  at the centre, depths of a few mm from the stock's top. Take the outlines, points and depths
  from `marcam pickables` (below).
- **`top`** after facing: an operation after a `face` starts at the faced height (`top = -1.0`
  when 1 mm was faced off).
- **4th axis `x_range`**: the defaults cover the part's length. To finish a rounded or chamfered
  front edge, run the finish past the front by the ball's radius (`x_range = [-40, 1]`) and set
  `min_radius` so the tool's shank stays above the bar (`min_radius` >= bar radius - flute
  length + 0.1); otherwise the edge keeps up to a few tenths of a mm.
- **Stepover on the 4th axis**: `stepover_deg` is an angle, so the scallop grows with the
  radius. A 2 mm ball at 3 degrees leaves 0.05 mm at radius 12 (over `left3d`'s limit); use 2
  degrees there, or the `finish` slider (0 best, 1 fastest), which sets the stepover for a
  scallop.

### Features on the part (picks)

Operations that work on a feature (drill, bore, pocket, contour, chamfer, thread mill, finishing
of chosen faces, rotary roughing of a range) take its coordinates. marcam finds them:

```bash
marcam pickables work/part.marcam.toml --setup s1                 # holes, pockets, faces, outlines, bands
marcam pickables work/part.marcam.toml --setup s1 --type drill --json
marcam faces work/part.marcam.toml                                 # face regions and their ids
```

With `--json` each feature's numbers are in its `data`:

| Feature | Use |
| --- | --- |
| `hole` | `center` [x, y], `top`, `bottom`, `diameter`, `through`: a `drill` or `bore`'s `points`, `top`, and `depth` (top - bottom, + 0.5 to break through) |
| `pocket` (and its rim, "curved floor") | `outline` [[x, y], ...], `islands`, `top`, `floor`, `depth`, `floor_kind`: a `pocket`'s `paths = [outline, islands...]`, `top`, `depth`; `follow_floor = true` when the floor is curved |
| `outline` | `path`, `top`, `bottom`: a cut-out `contour`'s `path`, `side = "outside"`, `depth` (top - bottom + 0.3) and `tabs` |
| `flat_face` | `outline`, `z`: a `face`'s `paths` |
| `surface` | a 3D surface: the area for `adaptive_finish`, `raster3d` (`x_range`, `y_range`) |
| `cylindrical_band` (4th axis) | an X range for rotary operations |

A short script that reads the JSON and writes those fields saves copying hundreds of points by
hand. Or put the project in the web app and pick with a click (section 7), which writes the
same fields. After a change to the part, `marcam replace-model` finds picks made in the app
again; coordinates written by hand have to be taken from `pickables` again.

### Typical operation plans

Pick from these and adapt; confirm the list with the user before planning.

**Turned or round part on the 4th axis (bar stock)**
1. `rotary_rough` (flat end mill): bar down to the part, leaving `leave_radial` (0.15 mm by
   default) for the finish.
2. `rotary_parallel` (ball, or flat for straight turned shapes): `pattern = "line"` (passes along
   X, stepping round), `"circular"` (rings) or `"spiral"` (one helix with a full turn at each
   end, cleans walls). A project or script from before with a `rotary_finish` loads as
   `rotary_parallel` (`"along"` as `"line"`, `"around"` as `"spiral"`; migrated, same G-code); there is
   no `rotary_finish` in the list any more. Or,
   for a part made of a revolved profile model (`kind = "profile"`, points of X and radius),
   `rotary_turning` does rough and finish in one.
3. Details as needed: `helical_knurl` (V-bit), `flank_chamfer` (V-bit), `rotary_thread`
   (60-degree V-bit), `engrave` / `vcarve` wrapped round the bar, `rotary_deburr`.
4. `parting` last (flat end mill or V-bit) at `x` = the part's back: leaves a neck to saw by hand
   (`stop_radius`, 0.5 mm), or with `through = true` cuts right through. Its depth (bar radius -
   `stop_radius`) must be less than the tool's flute length, or the holder comes within 0.5 mm
   of the stock ("near miss"): use a tool with longer flutes for a thick bar (the bushing example
   parts a 25 mm bar with a 4 x 17 mm end mill).

**Impeller, blades, sculpted parts on the 4th axis**: `rotary_rough` (or indexed `rough3d`
roughing, then `rotary_rough` with `rest`), `rotary_pocket` for channels, then 4-axis
simultaneous finishing: `rotary_flowline` (channels and blade sides), `rotary_wall` (blade
faces), `rotary_parallel`, or `rotary_adaptive_finish` (the whole surface to one scallop height),
then `rotary_deburr` and `parting`. With a ball, the `finish` field (0 best, 1 fastest) sets the
stepover for the scallop.

`rotary_parallel` with `pattern = "circular"` spaces its rings `stepover_mm` apart in X by default. On a sloped part (hub flanks, blade sides) set `ring_spacing = "mean"` (a stepover apart on the surface by the mean slope of the turn: finer finish, about 1.5x the time on an impeller) or `"steepest"` (by the steepest slope: the stepover along the surface never exceeds the one set, about 3x the time). `"constant"` is the default.

**Indexed 3+1 (flats and holes on a bar)**: `kind = "indexed"`, 3-axis operations each with
`index_a` (the bar's angle): `face`, `pocket`, `drill`, `contour`, `rough3d`, `raster3d`,
`chamfer`.

**Block in a vise (3-axis)**
1. `face` the top (flat end mill), `depth` = what is above the part.
2. `rough3d` (adaptive clearing) for 3D shapes, or `pocket` for pockets (`adaptive = true` for
   clearing; a non-flat floor: `follow_floor = true`).
3. `drill` (pecking `peck` mm at a time; `peck = 0` drills the hole in one pass) or `bore`
   (helical) holes; `thread_mill` threads.
4. Finishing: `raster3d`, `waterline` or `adaptive_finish` (ball) for 3D surfaces and fillets;
   `contour` for walls. To leave a box or boss standing with the stock round it gone, one
   `contour` round it with `clear_rest = true` (out to the stock's edges; inside a hole, all of
   it) or `clear_width` (mm out from the outline); its passes are `xy_stepover` apart and keep off
   the rest of the part, the other outlines and the jaws. With `tabs` it clears to their top.
5. `chamfer` edges and holes (V-bit), `engrave` / `vcarve` text.
6. `contour` round the outline with `tabs` to cut the part out, last, or a second setup with
   stock `from_previous` turned `y180` to machine the back.

Group the operations into outputs (programs) by tool and order: one `.nc` file per output, run
in order, each starting with its tool change.

## 6. Plan, check, simulate, export

```bash
marcam run work/part.marcam.toml --out work/nc
```

This plans every setup, writes one `<output name>.nc` and one `.png` preview per output into
`work/nc`, verifies each program (no fast plunges, no low rapids: `0 issue(s)`), checks the
machine's limits and the holder and shank against the stock, gouge-checks every program
against the part (4th axis: the toolpath; vise: the simulated block), checks a vise's jaws, and
prints the time estimate per program and operation. Read all of it:

- **A failure** exits 1 and says so: a verifier issue, a limit violation, `HOLDER/SHANK
  COLLISION`, `GOUGE:`, `JAWS:` (a cut into the vise jaws), an operation error. Fix the project (or the part) and run again. Never
  hand over a program with one.
- **"gouge check: ... deepest 0.006 mm into the part"** (a vise: "deepest 0.0006 mm below the
  part") is within tolerance; a gouge is a `GOUGE` line, or the simulation's "cells over 0.02
  mm" above 0.
- **Warnings** need a look; explain to the user any you leave. "feeds reach F...; the
  controller caps feeds at 4000 mm/min" and "A turns at up to ... deg/min" are normal on the 4th
  axis (degrees count as length in the feed): those moves run at the machine's limit. A holder
  "near miss" (within 0.5 mm of the stock or chuck) wants a longer tool or a shallower cut.
- **"op N leaves P% of its picked faces uncut (up to X mm)"** (`marcam run` and the MCP plan; a
  rotary finish, parallel, flowline or adaptive finish with picked faces) means more than 10% of
  the picks still has over 0.1 mm of stock after the whole setup. Use a smaller ball for the roots
  (or a finish with one after it), widen the X or A range, or rough the area first ("nothing cuts
  here: widen the range, or rough it first"). The toolpath is unchanged; a later setup that finishes the area does not clear it.
- An operation set too fine to plan fails within seconds, naming the reason: coarsen it.

Then simulate the cut and measure what is left (4th axis and vise alike):

```bash
marcam simulate work/part.marcam.toml --out work/sim      # --sim-res coarse|normal|fine|ultra
marcam left3d work/part.marcam.toml                        # material left, in 3D
marcam estimate work/nc/part_1_rough_finish.nc --machine makera-z1-4axis
```

`simulate` exits 1 on rapids through the stock, gouges or a holder collision (the jaws
included), prints the material left and the deepest gouge per program, and writes a stock image
per program; look at them. `left3d` measures what is left after the last program (exit 1 over
0.05 mm anywhere the tool can reach) and names the worst points: on the 4th axis by X, radius
and angle (and it first says whether the part's mesh is closed), in a vise by X and Y against
the part's top, with the deepest cell below it (`gouge_at` in `--json`). A 4th-axis part on a stock from a file (a flat panel on its fixture) is measured
in the part's frame: from that file's solid, the fixture left out, the worst point also as X, Y, Z
(`max_xyz`); export fixture and blank as one closed solid (an OpenSCAD `union`), not overlapping
shells. They say which operation to extend or refine: a front edge (section 5's
`x_range`), a scallop (a smaller stepover or `finish`; the plate example's fillet needs
`finish = 0.1`, at 0.5 it left 0.08 mm in its corners). Rest material in corners a ball cannot
reach is counted apart and is expected, and so is what is "left under an overhang" (`undercut*` in
`--json`): material standing under a blade or ledge that leans over, which no 4-axis tool square to X
reaches. Both are material left, not cuts into the part: a gouge is what `run` and `simulate`'s gouge
check report.

To share the whole project as one file (it opens in the web app with the part, and a stock from a
file, inside):

```bash
marcam convert work/part.marcam.toml --bundle work/part.marcam
```

## 7. Review in the web app

Open the web app (section 2), then File > Open... `work/part.marcam` (or drop it on the page).
Ask the user to look, or look yourself if you can drive a browser:

- the part sits in the stock where expected, the fixture (chuck or vise jaws) clear of the cuts;
- each operation in the tree has a ✓ badge (planned); each program's tab says OK, and its
  results "Verifier: 0 issues", "Holder/shank check: clear", on the 4th axis "Gouge check: ...
  deepest" under 0.02 mm, and no "Warning: ... cuts into the vise jaws" (the same checks as
  `marcam run`; here you see them);
- turn on the simulated stock (the stock button above the 3D view): each tab's "Simulated
  stock" line then reads the material left, the deepest gouge (under 0.02 mm) and "0 rapid(s)
  through stock" (each tab reads the stock after its program and those before it);
- press Play (Space) and scrub: the simulated stock ends up as the part, each surface in the
  colour of the operation that cut it.

Picks made in the app (a click on a hole, a pocket, a face) and any field edits replan live.
File > Save writes the `.marcam` back; `marcam convert work/part.marcam --out
work/part.marcam.toml` turns it back into TOML if you carry on from the command line. Each
program's Download .nc saves its G-code, as `marcam run` writes it.

## 8. Hand off

Give the user:

- the `.nc` files in the order to run them, each with its tools (T numbers and what they are),
  the stock, and how it is held;
- where the work zero is (4th axis: X0 at the bar's front face, Y0/Z0 on the rotary axis; vise:
  the lower-left corner of the stock's top, unless the setup's `post.zero` says otherwise;
  each program's header says it) and how to set it on their machine;
- the project (`.marcam.toml` and the part, or the `.marcam` bundle) and the part's source
  (`.scad`, or SolidCraft `.sc`, `.json` script and `.step`), so it can be changed and
  re-planned;
- the estimated time per program, and every warning left, in plain words.

Machine notes worth passing on:
- **Makera Z1 / Carvera 4th axis**: the rotary axis's Y zero must be probed (the 4th axis's probe
  pocket) after any Home or power cycle; a Y zero off the axis cuts everything offset. Run the
  first program in the air (Z raised) or on wax if the user is unsure.
- The programs write X, Y, Z and A after every tool change, so a tool probe cannot leave a stale
  Y. Tool changes are `T<n> M6` (tool change and length measurement); make sure the machine's
  tool numbers match the project's.
- A part changed later: export the new mesh and run `marcam replace-model work/part.marcam.toml
  part <new.stl>`; it finds every operation's picks again on the new part and flags those it
  cannot.

## Troubleshooting

| Symptom | Likely cause and fix |
| --- | --- |
| The part sits outside the stock, or the box from `mesh-info` is off | Modelled in the wrong frame (section 3). Fix the model, not `translate`, unless the user wants the file left as is. |
| `missing field operations` (or `outputs`) | A setup with none yet: `operations = []` and `outputs = []` before its `[setups.stock]`. |
| `left3d` warns of open edges | The mesh is not closed: in OpenSCAD, a `rotate_extrude` of a profile on the axis (section 4); overlapping or touching solids. |
| A pocket is not offered, or only its flat part | The floor is curved: use the "Pocket ..., curved floor" feature (its rim) with `follow_floor = true`. |
| `unknown operation type` or a field refused | Get fields from `marcam ops show` / `ops defaults`, never from memory; field names change between versions. |
| Gouge or "rapid through stock" | Check the order of operations (roughing before finishing), the stock size, `clearance`; a finishing tool too big for an inside corner. |
| `HOLDER/SHANK COLLISION` or a near miss | A cut deeper than the flute length: a longer tool, a thinner bar, or `min_radius`; on the 4th axis a `y_offset` / different pattern. |
| Material left at the front edge of a 4th-axis part | The finish stops at X0: extend its `x_range` past the front by the ball's radius, with `min_radius` (section 5). |
| `JAWS: ... cuts into the vise jaws` | The part too close to the block's clamped sides (X for a new vise, Y for `y_*`) or too low: size the block as in section 3. |
| `.scad` renders slowly | `--backend=manifold` (OpenSCAD 2024+), and a lower `$fn` while designing (96+ for the final). |
| A STEP file is refused | Use `marcam-step`, not `marcam`; or export STL. |
| An operation is "too fine to plan" | A larger stepover, sample or tolerance; split the region. |

## More

In the marcam checkout: `README.md` (every operation and its fields, the app), `docs/api.md`
(the project format), `docs/mcp.md` (the MCP server), `docs/profiles.md` (machines, tools,
cutting data), `docs/custom-toolpaths.md` (your own G-code as an operation),
`docs/adapters/solidcraft.md`.
