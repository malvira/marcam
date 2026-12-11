# Survey item 44s: machining features (STEP-NC-style feature layer)

Branch `feature/survey-44-feature-layer` at 49aeacb. I built the CLI from a clean `git archive`
and ran the branch's own test (`feature_layer`) there. The feature layer is engine and CLI only:
`marcam features <project> adopt | list [--json] | repick`. The app looks the same, so there are
no app shots, as the coordinator asked.

**The part:** `tests/fixtures/feature_layer/plate.scad`, a 60 × 40 × 10 plate with four Ø6
through holes at (15, 10), (15, 30), (45, 10) and (45, 30). Every setup spots, drills and
chamfers them.
- **before:** each operation keeps its own 4 picks, as it was.
- **after:** the three operations name one feature, `f1` (the four holes).
- **The replacement models:** `plate_b.stl` adds a pocket elsewhere and is re-meshed finer;
  `plate_c.stl` leaves out the hole at (45, 30).

## Result (`cli_sessions.png`, `metrics.json`)

| | before | after |
| --- | --- | --- |
| program on plate_a | 111 lines, 4:38, 0 issues | 111 lines, 4:38, 0 issues; `diff`: the title comment only |
| replace by plate_b: signature lookups (branch test) | 12 | **4** |
| replace by plate_b: operations found again | 6 / 6 | 6 / 6 |
| replace by plate_c (hole gone) | 3 operations in error, 3 reasons | the 3 in error through one, **"feature f1: …"** |
| to fix | 3 re-picks, one an operation | **1** `features repick f1 …` derives all 3 |

All of this matches the build session's numbers. The CLI exits 1 after the plate_c replacement:
operations are in error and left out of the G-code until picked again, as documented.

**After the repick, all three operations point at the 3 remaining holes.**
- `marcam pickables` on plate_c lists them as:
  - `hole:f10297497` (15, 30)
  - `hole:f3d7fb891` (45, 10)
  - `hole:f963eb2fc` (15, 10)
- After the repick:
  - `after1` (spot) and `after2` (drill) have `points` (15, 30), (45, 10), (15, 10).
  - `after3` (chamfer) has `holes` at the same three, Ø6.
  - `f1` holds 3 signatures, with no error left.
- The program (`out_c/after.nc`, 98 lines, 4:46, 0 issues) visits those three XY with T1 and T2.
  T3 is at the chamfer's 2.8 mm offset. (45, 30) is gone.

## Finding: the repick resets the spot drill's depth

Re-deriving the spot from the holes overwrites its own depth.

| `after1` (T1 "3 spot", 3 mm flat) | depth | deepest Z of T1 |
| --- | --- | --- |
| as saved (plate_a) | 1.0 | -1.0 |
| after `features repick f1` (plate_c) | **10.5** | **-10.5** |

So after one repick the spot runs as a full-depth peck drill: 1:14 → 1:42 with 3 holes instead
of 4. That is why the 3-hole program, 4:46, is longer than the 4-hole one, 4:38. With a real
spot drill (a 90° point, short flute) this would break it, or at least drill a hole the size of
the spot through the plate.

`replace-model` with `plate_b`, where the holes are found again, does the same to **both**
setups: `before1` and `after1` both go to 10.5. So the reset is likely older than the feature
layer, in re-deriving from picks, and the repick inherits it. The feature layer does make it
reach every operation on the feature at once.

**The fix:** keep fields the person set (or at least `depth` of a drill used as a spot: depth
less than the hole's) when re-deriving.

## Files

- `cli_sessions.png`: the listing, the two model replacements (errors in red), and the one
  repick.
- `metrics.json`:
  - the run
  - the JSON listing
  - the CLI outputs
  - the branch test's lines
  - the repicked points
  - the spot depths at every step
