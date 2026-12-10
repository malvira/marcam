# Survey item 29: flat areas in 3D roughing and waterline (`flat_levels`, `flat_finish`)

Branch `feature/survey-29-flats` (aefb175), served on :8079. Part `flats.scad`: a 60 x 40 block with flats
at -0.7 (top), -3.4 (pocket floor), -2.3 (shelf) and -5.6 (pocket in the shelf), none on a 1 mm
step-down's level. Project `tests/fixtures/flats/flats_before_after.marcam`:
- before: "Face the top to the top flat (the same in both)", "3D roughing (as it was)", "Waterline (as it was)"
- after: the same face, "3D roughing, flat levels (new)", "Waterline, flat levels + flat finish (new)"

## What changed and why it matters

Roughing at fixed step-downs leaves whatever lies between a level and a flat that does not sit on
one. Before, that was 0.37 to 0.77 mm on the flats, and the waterline, which only follows walls,
left it there. Now the roughing adds a level at each flat's height and the waterline zigzags
across the flats, so the flats come out finished. The engine's left map of the whole part shows
it plainly: cells over 0.05 mm go from 240,000 (all of them) to 708, and mean left from 0.264 to
0.007 mm. The cost is time, 6:51 to 12:44 (roughing 3:13 to 4:52, waterline 1:16 to 5:31). No
gouge, 0 NC issues.

## Metrics (Makera Z1 post, whole setup)

| | before | after |
| --- | --- | --- |
| program time (engine estimate) | 6:51 | 12:44 |
| cutting / plunge-feed descents / rapids | 5:19 / 0:10 / 0:18 | 9:49 / 0:55 / 0:57 |
| path length: cutting / descents / rapids (mm) | 4,784 / 10 / 730 | 8,561 / 53 / 2,205 |
| lifts after cutting / rapid climbs to the safe height | 24 / 25 | 75 / 76 |
| left3d max / mean left (mm, 0.1 mm cells) | 4.217 / 0.2636 | 3.300 / 0.0068 |
| left3d over 0.05 / 0.1 / 0.2 / 0.5 mm (count) | 240,000 / 230,868 / 52,456 / 20,668 | 708 / 684 / 660 / 636 |
| left3d deepest gouge (mm) | 0.0000 | 0.0000 |
| NC check issues (marcam run) | 0 | 0 |
| op times: face / rough / waterline (engine) | 2:21 / 3:13 / 1:16 | 2:21 / 4:52 / 5:31 |
| stock left on the flats after roughing (build README, -0.7/-3.4/-2.3/-5.6) | 0.70 / 0.50 / 0.37 / 0.77 | 0.20 everywhere |

## Files

`before_paths.png`, `after_paths.png` (same view and scale), `metrics.json`.

## Caveats

- The build README's times (roughing 12:22, setup 17:54) are from before the last commit (aefb175:
  face first, region restriction dropped). The current G-code and run.log give 6:51 and 12:44,
  and I use those. Its per-flat numbers may also be from the older version.
- Both programs warn of 2 rapid descents that would come down into stock above the op's start;
  the engine stops them 0.5 mm above and feeds the rest (the same in both).

Part 2, Skip flats in the parallel finish (f8e96a6): see `skipflats/results.md`.

## App screenshots

I took these in the real app on the item's branch server, in headless Chromium under the PC lock, with the camera left where the project opens it, so every shot of a project shares one view. For each program:
- `<program>_app.png`: that program's operations alone, the others hidden
- `<program>_lastop_app.png`: its last operation alone, where the program has more than one
- `<program>_left.png`: the app's Material left view for that program alone, resimulated

In `app/`, project `flats_before_after.marcam`:
- after: `app/after_app.png`, `app/after_lastop_app.png`, `app/after_left.png`
- before: `app/before_app.png`, `app/before_lastop_app.png`, `app/before_left.png`
