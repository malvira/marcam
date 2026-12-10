# Survey item 34: hole order and chip breaking

Branch `feature/survey-34-holes` (17b91da), served on :8090. Part `holes.scad`: a 60 x 40 x 8 plate with
30 holes 6 deep, listed in no useful order. 1 mm pecks in both. Project
`tests/fixtures/holes/holes_before_after.marcam`:
- before: "Drill, as given (as it was)" (out of the hole after each peck)
- after: "Drill, shortest order, chip break 0.3 (new)" (nearest first + 2-opt; chips broken 0.3 up)

## What changed and why it matters

The drill used to visit the holes in the order they were listed and pull out of the hole after
every peck. Now it tours them in a short order and breaks the chip by backing off 0.3 mm inside
the hole. Rapid travel falls from 2,541 to 732 mm (1:20 to 0:27). The feed time rises 10 s because
each chip break is fed back down. The program drops from 4:47 to 4:04 (15%) and from 643 to 493
lines. The holes are the same (left3d identical), no gouge, 0 NC issues.

## Metrics (Makera Z1 post)

| | before | after |
| --- | --- | --- |
| program time (engine estimate) | 4:47 | 4:04 |
| cutting / plunge-feed descents / rapids | 0:00 / 2:24 / 1:20 | 0:00 / 2:34 / 0:27 |
| path length: cutting / descents / rapids (mm) | 0 / 240 / 2,541 | 0 / 255 / 732 |
| lifts after cutting / rapid climbs to the safe height | 180 / 31 | 180 / 31 |
| left3d max / mean left (mm, 0.1 mm cells) | 6.000 / 0.0180 | 6.000 / 0.0180 |
| left3d over 0.05 / 0.1 / 0.2 / 0.5 mm (count) | 720 / 720 / 720 / 720 | 720 / 720 / 720 / 720 |
| left3d deepest gouge (mm) | 0.0000 | 0.0000 |
| NC check issues (marcam run) | 0 | 0 |
| program lines (build README) | 643 | 493 |

## Files

`before_paths.png`, `after_paths.png` (same view and scale), `metrics.json`.

## Caveats

- Drilling is all straight-down feed, so the whole cut appears as plunge-feed descents (orange).
- My "lifts after cutting" counts rapid climbs after a feed move (180 in both). Both programs
  climb to the safe height only 31 times; the peck retracts in the before go to just over the hole.
- left3d max 6 mm (720 cells) is the same in both. It is probably hole-wall cells at 0.1 mm.

## App screenshots

I took these in the real app on the item's branch server, in headless Chromium under the PC lock, with the camera left where the project opens it, so every shot of a project shares one view. For each program:
- `<program>_app.png`: that program's operations alone, the others hidden
- `<program>_lastop_app.png`: its last operation alone, where the program has more than one
- `<program>_left.png`: the app's Material left view for that program alone, resimulated

In `app/`, project `holes_before_after.marcam`:
- after: `app/after_app.png`, `app/after_left.png`
- before: `app/before_app.png`, `app/before_left.png`
