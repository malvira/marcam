# Survey item 26f: flank cutting of ruled walls (rotary wall, advanced "Flank cut")

**Rerun at 093b1a0** (the passes ramp in beyond the free end): see "Rerun at 093b1a0" at the
end. The first package, at 5e62eb2, is kept as `v1/`.

Branch `feature/survey-26-flank` at 5e62eb2, served on :8115 (v4.8.5-1-g5e62eb2). I built the CLI
from a clean `git archive`, and ran the branch's own test (`ruled_flank`) there.

**The part:** `tests/fixtures/ruled_blades/blades.scad`: a hub of R10 along X, 40 long, with four
blades 3 mm thick out to R20, twisted 10° over the length. At every X each blade face is a
straight line from the hub to the tip.

**The stock:** the same part with 3.6 mm blades, 0.3 over each face.

**The two setups:** one rotary wall operation each, the same but for the tool and flank:
- **before:** waterlines 0.3 apart with a 3.175 ball.
- **after:** flank on, one pass a face with the side of a 6 mm flat (Spiral O 6 × 22, stickout 31).

## Result (10° twist, the fixture)

| | before (ball waterlines) | after (flank) |
| --- | --- | --- |
| program | 55,784 lines, 54:41 | 1,326 lines, 2:20 |
| cutting / rapids | 36:12 / 15:09 | 0:51 / 0:18 |
| path (cut / rapid, mm) | 13,519 / 22,143 | 320 / 581 |
| lifts / A travel | 272 / 4,098° | 8 / 80° |
| NC check issues, holder/shank (CLI) | 0, clear | 0, clear |
| CLI gouge check | 0.0032 mm into the part | 0.0000 |
| branch test: left on the faces, mean / most | 0.0043 / 0.0048 | 0.0138 / 0.0151 |
| **my check: left on the faces above r10.5, mean / most** | 0.0135 / 0.2314 (0.0064 / 0.048 over r11-19) | 0.0142 / 0.0179 |
| **my check: left at the foot, r9.89-10.5, mean** | **0.297 (the 0.3 stock untouched)** | **0.023** |
| my check: cut into a face | none | none (least 0.0096) |

All of this matches the build session's numbers. I measured the material left myself, from the
G-code, in `tools/flank26f.py`:
- **The poses:** each feed move split to 0.1 mm or 0.25° of A, and turned into the part's frame
  (`Rx(-A)`).
- **The tools:** the true cutter at each pose: a flat Ø6 with 22 of flute, or a ball R1.5875.
- **The faces:** the blades as blades.scad defines them, sampled every 0.25 mm in X and 0.1 mm
  radially, on all 8 faces. The left is capped at the 0.3 stock.

`left_map.png` shows one face, X against radius, on the same colour scale.

**The two results differ in one place: the foot of each face, at the hub.**
- **Ball:** it can't reach the corner. It leaves the whole 0.3 mm of stock from the hub (r9.89)
  up to r10.4, fading out by r11.3. That band is 1.4 mm tall all along every face.
- **Flank:** the side of the 6 mm flat runs down to its end, which sits 0.05 mm above the hub. It
  leaves 0.018 there.

The branch test's numbers leave the foot out; mine include it.

## Checks asked for

- **Shank and holder clearance.** On every flank move the whole blade lies within the flute.
  - From the tool's tip to the blade's top (r20) is at most **10.07 mm of the 22 mm flute**.
  - The shank starts **11.85 mm** beyond the outermost point of the stock (r20, the tips).
  - The holder (Ø20, from stickout 31) starts **20.85 mm** beyond it.
  - Nothing of the part comes within the shank's or the holder's length along the tool, so
    neither can touch it.
- **Neighbouring blades.** The nearest any other blade comes to the cutter is **8.74 mm**: a
  blade at 90°, its 0.3-over stock face. The blade being cut, other face, is 3.0 mm away through
  the blade.
- **Hub.** The flat's end clears the hub by **0.047 mm** at the least, by design: it is raised
  until its rim is 0.05 above the hub. That is the tightest clearance anywhere. The ball before
  comes to 0.006 mm into the hub's surface, the CLI's 0.0032 gouge reading.
- **Flute length.** The 10.07 mm needed is under the 22 mm flute. The branch also checks this
  (`flute_needed`).
- **The corner the flank pass leaves at the hub.** I took the stock left between the face's skin
  and the stock face (`y` 1.53-1.8 off the blade's mid-plane), over the hub, in cross-sections at
  every 2 mm of X on every face.

  | | cross-section left (mm²) | most height over the hub (mm) |
  | --- | --- | --- |
  | before (ball) | 0.250 | 1.11 |
  | after (flank) | **0.018** | **0.08** |
  | after, 60° twist | 0.293 | 1.15 |

  The flank leaves a 0.3 wide, at most 0.08 tall strip under the flat's end. The fixture's hub
  has no fillet in the model, a sharp corner, and no tool cuts to it.
  - **What would finish it:** a rotary pass over the hub between the blades with the flat's end,
    rough-cut to the hub (e.g. rotary pocket or rotary adaptive finish of the hub surface).
  - The ball's 1.1 mm corner would need a smaller ball, or this flank pass.
- **A and Y along each pass (`axes.png`).** Each pass runs X 0 → 40 at constant Y (±4.521) and Z
  (9.931/9.934), with only A turning: 10° over the length, 0.25°/mm, linear. The blade is a pure
  twist, so the tool pose is fixed in the blade's turning frame. There are 8 passes, 2 a blade,
  4 lifts between blades, and 80° of A in all. The ball's waterlines turn A through 4,098°.

## 60° twist variant (the error the warning reports)

I made `blades.stl` and the stock with `twist = 60` (OpenSCAD 2026.11, `-D twist=60`, and
`-D thick=3.6` for the stock), then ran the same project.

| | before | after |
| --- | --- | --- |
| program | 63,688 lines, 50:19 | 1,327 lines, 2:20, 0 NC issues |
| warning | | "flank cutting: the walls twist under the tool's diameter: it stays up to 0.382 mm off them there" |
| left above r10.5, mean / most | (not measured) | 0.147 / 0.300 |
| over 0.03 | | 92 % of the face |

**Where the error sits along the blade (`left_map.png`, bottom).**
- **By X:** the same all along, 0.146 mean on every face.
- **At the ends** (X 0-1 and 39-40), the most rises to the whole 0.3. There the pass swings Y back
  in, from 4.89 to 4.52 over the last 1.5 mm, as `axes.png` shows.
- **By radius:** the left is greatest at the hub and falls towards the tip.

  | radius | r10 | r12 | r14 | r16 | r18 | r19.9 |
  | --- | --- | --- | --- | --- | --- | --- |
  | left, mean (mm) | 0.29 | 0.24 | 0.19 | 0.13 | 0.07 | 0.01 |

The tool stands back by the twist within its Ø6 (Y 4.52 → 4.89: 0.37 mm, the warning's 0.38).
It touches only near the blade tips, so most of the face keeps its stock. That is what the
warning says, and the operation still cuts nothing it shouldn't: no cut-in, and the hub clears by
0.058. A 60° twist needs the waterlines, or a smaller flat.

## Caveats

- **Corner ledge:** measured in cross-sections every 2 mm of X, at 0.01 mm. The face map is at
  0.25 × 0.1 mm.
- **Neighbour and holder clearance:** measured against the stock's faces and tips, a worst case,
  at every 2nd pose for flank and every 40th for the ball.
- **The faces' left:** after the flank pass it rises gently from 0.010 at the tip to 0.018 at the
  foot. The tool's line is fitted to the mesh section ($fn 90), so it isn't exactly the face's
  line. It stays well under the 0.03 the build checks against.

## Files

- `left_map.png`: one blade face: before, after, 60° after.
- `axes.png`: A, Y and Z along every flank pass, 10° and 60°.
- `before_paths.png` / `after_paths.png` / `before_axes.png` / `after_axes.png`: toolpaths and
  axes.
- `metrics.json`: the run, the branch test's lines, my three checks (`mine_b10`, `mine_a10`,
  `mine_a60`), and the 60° run.
- `app/`: the real-app shots, when the capture has run.

## One blade face, before | after (093b1a0)

`face_before_after.png` looks straight at one blade face (the +y face of blade 0) with the twist
undone, so the face is the grey rectangle: X 0-40 along the part, radius 10 (hub) to 20 (tip).
Both panels share the view and scale.
- **before:** the 3.175 ball's centre on that face: 33 waterline passes along X, one above the other
  up the face (each colour is a pass), and more over the tip.
- **after:** one flank pass. The tool's tip runs along the hub (blue), and its side (orange, every
  4th pose, 22 mm of flute) lies along the whole face from hub to past the tip.

`paths_before_after.png` is `before_paths.png` beside `after_paths.png`: the whole programs at
093b1a0, same view and scale (54:41 and 35.8 m of path before, 3:05 and 1.27 m after).

## App screenshots

I took these in the real app on the item's branch server, in headless Chromium under the PC lock, with the camera left where the project opens it, so every shot of a project shares one view. For each program:
- `<program>_app.png`: that program's operations alone, the others hidden
- `<program>_lastop_app.png`: its last operation alone, where the program has more than one
- `<program>_left.png`: the app's Material left view for that program alone, resimulated

In `app/`, project `ruled_blades_before_after.marcam`:
- after: `app/after_app.png`, `app/after_left.png`
- before: `app/before_app.png`, `app/before_left.png`

In `app_tooclose/`:
- after: `app_tooclose/after_app.png`, `app_tooclose/after_left.png`
- before: `app_tooclose/before_app.png`, `app_tooclose/before_left.png`

In `app_unframed/`:
- after: `app_unframed/after_app.png`, `app_unframed/after_left.png`
- before: `app_unframed/before_app.png`, `app_unframed/before_left.png`

## Finding from the app shots: 8 rapids through the stock

The app's simulation on :8115 flags the after (flank) program in red, "8 rapid(s) through the
stock", and reads a material left max of 1.668 mm (mean 0.001). The CLI's NC check passes it with
0 issues.

**The 8 rapids are each pass's approach**, for example lines 9-11 of `after.nc`:

    G0 Z23.081
    G0 X0.000 Y4.521 A-180.000
    G0 Z10.934          (rapid down to 1 mm over the pass, then G1 to Z9.934)

At X0 the Ø6 tool spans X 0-3 over the blade. Its rim is at 1.52 off the blade's mid-plane, but
the stock face is at 1.8. So the G0 descent from Z23 to Z10.93 runs the side of the tool 0.28 mm
into the 0.3 mm stock layer, over 3 mm of X and about 9 mm of the blade's height.

**The fix** would be one of:
- approach from beyond the part's end (X < -3) and feed in along X;
- descend at feed once the tool is within the stock's radius.

The CLI check doesn't see it because it isn't simulating against the stock file.

I haven't looked into the 1.668 mm max left. It is likely at the blades' ends or the hub corner,
which my face map caps at the 0.3 stock.

## Rerun at 093b1a0 (:8115, v4.8.5-2-g093b1a0)

I built it from a clean archive. Each pass now starts with a rapid to X66.8 at Z23, then a G1 ramp
in the air to X44 Z9.93, then feeds along X from 44 to 0.

| after (flank) | 5e62eb2 | 093b1a0 |
| --- | --- | --- |
| program | 1,326 lines, 2:20 | 1,334 lines, 3:05 (the 8 ramps in the air, at F375) |
| NC issues / CLI gouge | 0 / 0.0000 | 0 / 0.0000 |
| `marcam simulate` (normal grid) | **8 rapids through stock** | **0 rapids through stock** |
| **my check: least clearance of any rapid to the stock** | **-0.290 mm** (through it) | **+1.048 mm** |
| faces above r10.5, mean / most (my check) | 0.0142 / 0.0179 | 0.0142 / 0.0179 |
| foot, hub clearance, neighbours, shank/holder (my check) | 0.047 hub, 8.74, 11.85 / 20.85 | the same |

The before is byte-identical.

**My rapid check (`tools/rapid26f.py`).** I stepped every G0 at 0.1 mm or 0.25 deg of A and placed
the whole tool there: Ø6 up to the 31 stickout, then the Ø20 holder. I measured it against the
uncut stock: the hub, the 3.6 mm blades out to R20, and their ends at X0 and X40.
- **Old:** the approach descents went 0.29 mm into the stock face.
- **New:** nothing comes within 1.048 mm. The closest is a retract at X0, A-90, Z21.

I measured against the uncut stock, a worst case, so it reads the old end-of-pass lifts as
through the stock too. On the machine those lifts run where the pass has just cut.

**A correction to my earlier note.** `marcam simulate` does flag the old program: "8 rapid(s)
through stock". It's `marcam run`'s own check that doesn't.

## Where the app's 1.668 mm "most left" sits

`marcam simulate proj/after_only.toml --sim-res normal` (0.1 mm x 1.5 deg, the app's grid)
reproduces it: **max 1.668 mm, mean 0.001**. It is the same in the old and the new program.

**Location:** its map (`sim_map_normal.png`) puts every high cell in **X 0-1**, beside each blade
at A about 0/90/180/270, plus or minus a few degrees. Nowhere else along the walls (X 1-40) reads
above the map's lowest colour.

**My analytic measure there:**

| X | left on the faces, mean | most |
| --- | --- | --- |
| 0.125 | 0.0150 | 0.051 (at the foot) |
| 0.375 | 0.0148 | 0.051 |
| 0.875 | 0.0148 | 0.051 |

That is the same as mid-blade, 0.0147 / 0.051. The faces there are finished.

**The reading grows with the grid.** At `fine` (0.05 mm x 0.5 deg) the same program reads
2.587 mm. A real remnant wouldn't grow with resolution; a measure of radial height against
sideways walls would. So it is the radial map reading high, as the build says.

**But only in the first mm of X at the chuck end, not all along the walls.** The claim, as
"sideways walls" in general, doesn't explain why X 1-40 reads clean. I haven't traced that
further. It points at the map's end column at X0, or at the stock file's end face there, rather
than at the walls.
