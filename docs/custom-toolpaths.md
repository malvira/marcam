# Custom toolpaths

A **custom toolpath** is an operation whose moves come from elsewhere: G-code an AI writes
through MCP, a person's Python script, another CAM. marcam reads it into its own moves, so it
is simulated, checked (gouges into the part, holder and fixture collisions, machine limits,
feed caps), estimated and carried on to the next setup like any operation, and posted
through the machine's post (or, with `verbatim`, as its own lines).

It works in any setup: 3-axis on a vise, and on the 4th axis.

## The frame

| Setup | Axes | Meaning |
| --- | --- | --- |
| Vise (3-axis) | X Y Z | The tool tip in the setup's own coordinates: X0 Y0 the stock's low corner, Z0 its top (a moved work zero does not change them: only what is posted) |
| 4th axis | X Z A | X along the bar (0 at its front, negative towards the chuck), Z the radius from the axis, A degrees about +X. Y stays 0: moves off the axis are refused, and so is an arc that leaves Y 0 between its ends (the arcs of G17 and G19; write arcs in G18, the X Z plane) |

Units are mm (G21) unless the program says G20 (inches, read and turned into mm).

## What it reads

- Motion: `G0 G1 G2 G3`; arcs in `G17` (XY), `G18` (ZX) and `G19` (YZ), by `I J K`
  (incremental from the start) or `R` (negative: the larger arc); helical arcs (the third
  axis moves linearly). Arcs become lines within 0.002 mm of the circle. An arc with its
  centre and no `X Y Z` word (`G2 I-20`, `G3 J5 F300`; in G18 by `I K`, in G19 by `J K`) is a
  full circle back to where it starts, as on a controller, also on the lines after a `G2` or
  `G3` that give a centre only. With `R` and no `X Y Z` word there is no arc to read (a full
  circle cannot be written by its radius): `line N: G2 with R and no X, Y or Z: a full circle
  is written with its centre (I J K), not its radius: not read`, a warning, and the tool stays
  where it is. Two full circles stop the program with an error (it is not planned until
  the line is put right), as an arc written with its end does: one before the position is
  known (`line 1: G2 with its centre and no X, Y or Z (a full circle) before X is known`), and
  one with no centre word in the active plane, `G2 K5` in G17 (`line 2: G2 with K and no I or
  J in G17: a full circle's centre is written in the arc's plane`).
- Modes: `G90 G91`, `G20 G21`; `F` (mm/min), `S`, `A`.
- Tools and spindle: `T`, `M6`, `M3 M4 M5` (M4 is read as M3, with a warning); coolant
  `M7 M8 M9`; `M0 M1` (no stop when planning).
- Work offsets `G54..G59`: read as the setup's own coordinates (noted once).
- Harmless modal codes: `G40 G43 G49 G61 G64 G80 G94`, and `G91.1` (arc centres from the
  arc's start, which is how they are read).
- `G4` (a dwell), comments `( )` and `;`, block numbers `N`, program names `O`, `%`;
  `M2`/`M30` ends it (lines after are not read, with a warning).

Anything else is a **warning with its line number**. Nothing is dropped silently.

- An M code or a word that is not read (subprograms `M98`, unknown words) is left out, and a
  line with block delete `/` is not read; the rest of the program is.
- A G code that is not read stops the reading there: canned cycles (`G81..G89`), `G28 G53`,
  cutter compensation `G41 G42`, inverse time `G93`, absolute arc centres `G90.1`, any other.
  After one of them the lines mean something else (a cycle's holes, F as inverse time) or the
  machine is somewhere the reader does not know, so they are not read as plain moves. The
  warning is `line N: G93 not supported: the program is not read from this line on (not
  simulated or checked)`: the operation is planned, simulated and checked up to that line
  only. Posted with marcam's post it ends there; posted verbatim its own lines are all
  written, the ones from that line on unchecked. With no feed move before that line it is an
  error.
- Arcs are read as short lines, so a short program of large circles could become millions of
  them. A program's arcs of 1 m radius at most may become 2,000,000 lines, and 8 more for
  each byte of the program (a full circle of 10 mm radius is 158, one of 100 mm 497; a
  100 KiB program may hold 2,800,000); its arcs of a larger radius, counted apart, 200,000,
  and 4 for each byte. The arc that would pass either stops the reading as a G code that is
  not read does: `line N: the program's arcs are more than ... steps of lines (...): the
  program is not read from this line on (not simulated or checked)`.

**Errors** (the program is not planned): a move off the 4th axis (Y not 0, or an arc in G17 or G19 that goes to a Y off it between its ends: `line N: the arc goes to Y5, off the 4th axis: ...`), `A` on a vise, an
arc whose ends are not on one circle, an `R` too small for its ends, `A` changing along an
arc, a feed move before the position is known (start with a `G0` to a point), a program with
no feed moves.

Instead of G-code, `moves` takes JSON: `[{rapid?, x?, y?, z?, a?, f?}]`, every axis absolute,
in the same frame and units.

## Its tool, feeds and post

- The tool is the operation's `tool`. Adding one, it is the program's `T` word when the
  project has that tool, else the setup's first. A program naming another tool gets a
  warning; it is planned with the operation's.
- `feed` is used by feed moves before the program's first `F`; `plunge_feed` is the fastest
  descent: a program plunging faster is reported by the verifier, as for any operation.
- By default the moves are posted through the machine's post (its axis words, its decimals,
  its feed mode). With `verbatim: true` the program's own lines are written instead (less
  `%` and `M2`/`M30`, and with `G90 G21 G17 G94` after them if it changed those modes);
  they are still simulated and checked as read, and what the checks find (a gouge, a rapid
  through the stock, a feed cap) names the line each move was planned from (the moves to and
  from the safe height, the line before). (In a setup whose work zero is moved, they are
  re-posted from that zero all the same, with a warning: their own numbers are the setup's.)
- (survey item 50, Kiri:Moto's G-code operation) Verbatim, a program may be lines alone, with
  no feed moves: an `M0 (check the pocket)` to stop and look, a coolant or vacuum switch, a
  probe call. They are written where the operation stands, between the operations before and
  after it, in one program. Not verbatim, a program with no feed moves is refused as before.

## Import NC

`import_nc` (Mar, 2026-12-23: "marcam should have the ability to import .nc files ... the imported
nc would use the same tool indexes as is in the marcam project, and the stock in the project") is
a custom toolpath for a whole `.nc` file, with the project's tools:

- **Tools by number.** `T` with `M6` (a program with no `M6` takes each `T`) changes to the
  project's tool of that number, in the middle of the operation: up to the safe height, the
  change, on. The operation starts with the program's own first tool when the project has it
  (else its `tool` field). A `T` the project lacks is a warning (`T5 is not one of the
  project's tools`) and the program goes on with the tool it has. The form lists the tools the
  program names as the project's (`T4 · Vbit...`) or not.
- **The project's stock.** The coordinates are the setup's own (the frame above), so it cuts the
  stock the operations before it left, shows in the 3D view and the simulation, and is checked
  for gouges, holder and fixture collisions and machine limits.
- **Posted** through the machine's post (its tool changes written as the others'); never verbatim.
  What it cannot read is listed with its line, as for a custom toolpath.

In the app: Add operation, *Import NC (.nc file)*, then choose the file. From the command line:
`marcam add-custom part.marcam.toml vise1 job.nc --import-nc`; through MCP: `add_custom_toolpath`
with `import_nc: true`; from Python and the engine's `add_custom`: the option `"type": "import_nc"`.
A program that changes tools many times is one operation in the tree (the tools it uses are not
counted as used by the tool list).

## How to add one

**In the app**: Add operation → *Custom toolpath (G-code)*, then paste the program or choose
a file (`.nc`, `.gcode`, `.ngc`, `.tap`). Below it, what can't be read or planned is listed
with each line.

**From the command line**:

```sh
marcam add-custom part.marcam.toml vise1 slot.nc --name "Slot from my script"
marcam run part.marcam.toml --out out
```

It prints the program's warnings and errors with their lines, plans the setup with it, and
writes the project (`--out` for another file). `--tool 3` picks the tool, `--verbatim` posts
it as given, `--json` answers in JSON.

**From Python**:

```python
import marcam, json
project = json.load(open("part.project.json"))
lines = ["G21 G90", "G0 X5 Y5 Z5", "G1 Z-0.5 F60"]
lines += [f"G1 X{5 + k} Y5 F300" for k in range(1, 21)]
res = marcam.add_custom_toolpath(project, "vise1", "\n".join(lines), name="my slot")
print(res["read"]["warnings"], res["read"]["errors"])
plan = marcam.plan_and_post(res["project"])  # every setup planned and posted
```

**Through MCP** (`marcam mcp`, see [mcp.md](mcp.md)): the `add_custom_toolpath` tool. An AI
client can follow this:

1. `open_project` on the project file, to see its setups (their kind: vise or rotary), stock
   and tools.
2. Write the program in that setup's frame (the table above). On a vise, start above the
   stock (`G0 Z5`), go down with `G1` at a plunge feed, cut with `G1`/`G2`/`G3`.
3. Call `add_custom_toolpath` with `path`, `setup`, `gcode` (and `tool`, `name`, and `out`
   to write the project):

   ```json
   {"name": "add_custom_toolpath", "arguments": {
     "path": "plate/plate.marcam.toml", "setup": "vise1", "name": "Slot",
     "gcode": "G21 G90\nG0 X10 Y10 Z5\nG1 Z-1 F50\nG1 X40 F400\nG2 X40 Y30 I0 J10\nG0 Z5\n",
     "out": "plate/with_slot.marcam.toml"}}
   ```

4. Read the answer: `read.warnings` and `read.errors` (each `line N: ...`), and `plan`: the
   program's first lines of G-code, its verifier `issues`, warnings, time, gouge depth and
   holder collisions. Fix the program and call again until they are clean.
5. `simulate` the written project to see material left and gouges; `plan` with `out` writes
   the `.nc` files.

The same through `plan`: one new operation `{"type": "custom", "gcode": "..."}` plans it
without adding it to the project.

## Proof

- `cargo test -p marcam-core --lib gcode_in`: the reader (modes, units, arcs by IJK and R,
  helices, full circles by their centre alone, the 4th axis (and its arcs off Y 0 refused),
  warnings with lines, the bounds on the arcs' steps, JSON moves);
- `cargo test -p marcam-core --test fast custom::`: a vise program planned, posted clean and cutting
  where it says (simulated), read back from the post as the same path, verbatim (each move on
  the line it was planned from, on a vise and on the 4th axis), the 4th
  axis's helix, errors and warnings, a fast plunge reported, JSON moves;
- `cargo test -p marcam-cli --test mcp`: `add_custom_toolpath` on the plate and the knob,
  refused off the axis, and through `plan`;
- `scripts/test-python.sh`: `add_custom_toolpath` from Python;
- `cargo test -p marcam-core --test project import_nc::`: Import NC (see [testing.md](testing.md));
- `web/tests/usereye/toolpaths.mjs` (usereye's "a custom toolpath"): Custom toolpath picked in the app, a `.nc` made by a Python script
  chosen, its path and the simulated cut on the screen.
