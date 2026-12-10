# Survey item 42: 3D chamfer on a vise (`edges = "part"`)

Branch `feature/survey-42-deburr3d` (dd6a5c5), served on :8088. Part `deburr3d.scad`: a 40 x 30 block whose
top slopes from Z 0 to Z -6 along X. Each setup finishes the top with a ball, then chamfers 0.5 mm
with a 90 deg V-bit. Project `tests/fixtures/deburr3d/deburr3d_before_after.marcam`:
- before: "Top (sloped)" + "Chamfer the outline (as it was)" (the outline at one height)
- after: "Top (sloped)" + "Chamfer the part's edges (new)"

## What changed and why it matters

The old chamfer followed the outline at a single height. On a part whose top slopes, it cut
0.54 mm deep at the high end and ran 5.14 mm in the air at the low end, so most of the long
sloped edges were never chamfered. The new chamfer follows the part's sharp edges in 3D and cuts
0.500 mm deep all along. The program time and length are unchanged (18:03; the chamfer takes 1:19
either way), and the CLI gouge check drops from 0.020 to 0.004 mm. 0 NC issues.

## Metrics (Makera Z1 post, whole setup)

| | before | after |
| --- | --- | --- |
| program time (engine estimate) | 18:03 | 18:03 |
| cutting / plunge-feed descents / rapids | 15:48 / 0:06 / 0:04 | 15:48 / 0:06 / 0:03 |
| path length: cutting / descents / rapids (mm) | 12,509 / 6 / 141 | 12,509 / 6 / 140 |
| lifts after cutting / rapid climbs to the safe height | 5 / 6 | 5 / 6 |
| left3d max / mean left (mm, 0.1 mm cells) | 0.231 / 0.0080 | 0.126 / 0.0049 |
| left3d over 0.05 / 0.1 / 0.2 / 0.5 mm (count) | 3,900 / 2,700 / 900 / 0 | 2,016 / 576 / 0 / 0 |
| left3d deepest gouge (mm) | 0.0174 | 0.0000 |
| NC check issues (marcam run) | 0 | 0 |
| tip under the long sloped edge, x 1 to 39 (branch test) | 0.54 deep at the high end, 5.14 in the air at the low end | 0.500 all along |
| gouge (CLI run) | 0.020 | 0.004 |

## Files

`before_paths.png`, `after_paths.png` (same view and scale), `metrics.json`.

## Caveats

- left3d reads more left and a 0.017 mm "gouge" in the before (3,900 vs 2,016 cells over 0.05
  mm). I have not traced exactly which cells. A chamfer removes part material by design, so these
  whole-part counts mix the chamfer with the finish, and the branch test's edge numbers are the
  measure here.

## App screenshots

I took these in the real app on the item's branch server, in headless Chromium under the PC lock, with the camera left where the project opens it, so every shot of a project shares one view. For each program:
- `<program>_app.png`: that program's operations alone, the others hidden
- `<program>_lastop_app.png`: its last operation alone, where the program has more than one
- `<program>_left.png`: the app's Material left view for that program alone, resimulated

In `app/`, project `deburr3d_before_after.marcam`:
- after: `app/after_app.png`, `app/after_lastop_app.png`, `app/after_left.png`
- before: `app/before_app.png`, `app/before_lastop_app.png`, `app/before_left.png`
