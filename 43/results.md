# Survey item 43: 2D rest machining (`rest_tool`)

Branch `feature/survey-43-rest2d` (979ad64), served on :8094. Part `rest2d.scad`: a pocket with sharp corners
and a 4 mm slot, cleared with a 6 mm cutter, then a 2 mm one. Project
`tests/fixtures/rest2d/rest2d_before_after.marcam`:
- before: "Pocket, 6 mm" + "Pocket, 2 mm, all of it (as it was)"
- after: "Pocket, 6 mm" + "Pocket, 2 mm, rest of the 6 mm (new)"

## What changed and why it matters

Before, the 2 mm cutter cleared the whole pocket again after the 6 mm had done most of it. Now it
cuts only what the 6 mm could not reach (the corners and the slot): its cutting path drops from
4,760 to 1,150 mm. The 2 mm pocket goes 8:41 to 2:09, and the whole setup 11:35 to 5:03 (2.3x
quicker). The result is identical: the left map is the same to the cell, most left 0.000 mm in
the branch test, no gouge, holder clear, 0 NC issues.

## Metrics (Makera Z1 post, whole setup)

| | before | after |
| --- | --- | --- |
| program time (engine estimate) | 11:35 | 5:03 |
| cutting / plunge-feed descents / rapids | 7:57 / 1:00 / 0:32 | 1:55 / 0:36 / 0:26 |
| path length: cutting / descents / rapids (mm) | 4,760 / 60 / 1,013 | 1,150 / 36 / 1,012 |
| lifts after cutting / rapid climbs to the safe height | 60 / 61 | 36 / 37 |
| left3d max / mean left (mm, 0.1 mm cells) | 4.000 / 0.0023 | 4.000 / 0.0023 |
| left3d over 0.05 / 0.1 / 0.2 / 0.5 mm (count) | 138 / 138 / 138 / 138 | 138 / 138 / 138 / 138 |
| left3d deepest gouge (mm) | 0.0000 | 0.0000 |
| NC check issues (marcam run) | 0 | 0 |
| 2 mm pocket time (engine) | 8:41 | 2:09 |

## Files

`before_paths.png`, `after_paths.png` (same view and scale), `metrics.json`.

## Caveats

- left3d max 4 mm (138 cells) in both: cells straddling the pocket's vertical walls.
- Rapid travel is the same (1.0 m): the rest op still visits each corner, and the shared 6 mm op's
  rapids dominate.

## App screenshots

I took these in the real app on the item's branch server, in headless Chromium under the PC lock, with the camera left where the project opens it, so every shot of a project shares one view. For each program:
- `<program>_app.png`: that program's operations alone, the others hidden
- `<program>_lastop_app.png`: its last operation alone, where the program has more than one
- `<program>_left.png`: the app's Material left view for that program alone, resimulated

In `app/`, project `rest2d_before_after.marcam`:
- after: `app/after_app.png`, `app/after_lastop_app.png`, `app/after_left.png`
- before: `app/before_app.png`, `app/before_lastop_app.png`, `app/before_left.png`
