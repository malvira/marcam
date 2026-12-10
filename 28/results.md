# Survey item 28: contour walls (ramps, passes, finishing pass, ramped tabs, open paths)

Branch `feature/survey-28-contour` (f0f464a), served on :8078. Part `contour_walls.scad`: a 40 x 20 x 6
block cut out of a 60 x 40 x 10 block on the vise, with a 1 mm groove along an open path on its
top. Project `tests/fixtures/contour_walls/contour_walls_before_after.marcam`:
- before: "Cut out, 4 tabs (as it was)" (plunged at each level, one pass, straight tabs)
- after: "Groove, open path (new)" + "Cut out, 4 tabs (ramped, 2 passes, finishing + spring pass,
  overlap, ramped tabs)"

## What changed and why it matters

The old contour plunged straight down into the stock at every level (10 plunges) and cut the
wall as 6 stacked full-width levels. Each of those leaves a witness line. The new contour ramps
in at 3 deg (0 plunges into stock), roughs in 2 passes 1.2 mm apart, and finishes the wall in one
0.2 mm pass at the full depth followed by a spring pass. It overlaps 1 mm where the loop closes
and ramps the tabs at 30 deg. It can also cut an open path, which the old contour could not, so
the groove on top is now traced. This costs time: 2:16 to 4:24 for the whole setup, including the
groove. The engine's left map shows the part far cleaner: cells over 0.05 mm go 11,078 to 450 and
mean left 0.139 to 0.006 mm, because the groove and the wall's finishing stock are cut. No gouge,
0 NC issues.

## Metrics (Makera Z1 post, whole setup)

| | before | after |
| --- | --- | --- |
| program time (engine estimate) | 2:16 | 4:24 |
| cutting / plunge-feed descents / rapids | 1:00 / 0:10 / 0:03 | 3:08 / 0:01 / 0:12 |
| path length: cutting / descents / rapids (mm) | 800 / 10 / 134 | 2,272 / 1 / 511 |
| lifts after cutting / rapid climbs to the safe height | 6 / 7 | 16 / 17 |
| left3d max / mean left (mm, 0.1 mm cells) | 1.000 / 0.1385 | 1.000 / 0.0056 |
| left3d over 0.05 / 0.1 / 0.2 / 0.5 mm (count) | 11,078 / 11,078 / 11,078 / 11,078 | 450 / 450 / 450 / 450 |
| left3d deepest gouge (mm) | 0.0000 | 0.0000 |
| NC check issues (marcam run) | 0 | 0 |
| straight-down feeds into the stock (build README) | 10 | 0 |
| tab material at the foot (branch test) | 40.8 mm3 | 61.5 mm3, same height |

## Files

`before_paths.png`, `after_paths.png` (same view and scale), `metrics.json`.

## Caveats

- Part of the left-map improvement is the groove itself (the before has no groove op); the rest is
  the finishing pass. I did not separate the two.
- left3d max 1.0 mm in both: the tabs.

## App screenshots

I took these in the real app on the item's branch server, in headless Chromium under the PC lock, with the camera left where the project opens it, so every shot of a project shares one view. For each program:
- `<program>_app.png`: that program's operations alone, the others hidden
- `<program>_lastop_app.png`: its last operation alone, where the program has more than one
- `<program>_left.png`: the app's Material left view for that program alone, resimulated

In `app/`, project `contour_walls_before_after.marcam`:
- after: `app/after_app.png`, `app/after_lastop_app.png`, `app/after_left.png`
- before: `app/before_app.png`, `app/before_left.png`
