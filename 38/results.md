# Survey item 38: automatic raster angle

Branch `feature/survey-38-angle` (870a74f), served on :8092. Part `auto_angle.scad`: a ridge with 45 deg
flanks, its length at 30 deg. A 3.175 ball finish, F1000, plunge F60. Project
`tests/fixtures/auto_angle/auto_angle_before_after.marcam`:
- before: "3D finish, angle 0 (as it was)"; rowsfine: "3D finish, angle 0, 0.3 apart (as fine as auto)"
- after: "3D finish, auto angle (new)"; grain: "3D finish, auto by a grain along X (new)"

## What changed and why it matters

The auto angle does what it should: it picks 120 deg, so the passes run up and down the flanks,
and at the same 0.4 stepover that leaves less on the flanks (0.0196 vs 0.0285 mm). **It does not
win here, though.** Passes straight up and down 45 deg flanks spend half their length descending,
and steep descents are fed near the plunge feed. Plunge-feed descents go from 2:40 to 14:30 of the
program, and the time doubles (10:40 to 21:30). Rows at 0 deg simply 0.3 apart leave less still
(0.0171) in 13:48. Auto would pay where descents are not slowed. Item 45 (descents fed by the
stock) is exactly that: it cuts this same ridge's descent-bound finish from 20:38 to 8:19. The
"grain" option gives 20:38 here. All 0 NC issues.

## Metrics (Makera Z1 post)

| | before | after | grain | rowsfine |
| --- | --- | --- | --- | --- |
| program time (engine estimate) | 10:40 | 21:30 | 20:38 | 13:48 |
| cutting / plunge-feed descents / rapids | 6:56 / 2:40 / 0:00 | 5:57 / 14:30 / 0:00 | 17:49 / 1:45 / 0:00 | 9:14 / 3:30 / 0:00 |
| path length: cutting / descents / rapids (mm) | 6,653 / 161 / 29 | 5,869 / 1,197 / 100 | 6,927 / 109 / 77 | 8,856 / 212 / 29 |
| lifts after cutting / rapid climbs to the safe height | 1 / 2 | 1 / 2 | 1 / 2 | 1 / 2 |
| left3d max / mean left (mm, 0.1 mm cells) | 8.000 / 1.7581 | 8.000 / 1.7663 | 8.000 / 1.7580 | 8.000 / 1.7563 |
| left3d over 0.05 / 0.1 / 0.2 / 0.5 mm (count) | 110,822 / 103,922 / 96,344 / 87,104 | 110,878 / 104,378 / 97,225 / 87,938 | 110,248 / 103,455 / 96,394 / 87,152 | 110,298 / 103,450 / 96,316 / 86,936 |
| left3d deepest gouge (mm) | 0.0046 | 0.0047 | 0.0044 | 0.0047 |
| NC check issues (marcam run) | 0 | 0 | 0 | 0 |
| angle / stepover | 0 / 0.4 | 120 / 0.4 | auto by grain / 0.4 | 0 / 0.3 |
| most left on the flanks (branch test) | 0.0285 | 0.0196 | - | 0.0171 |

## Files

`before_paths.png`, `after_paths.png`, `grain_paths.png`, `rowsfine_paths.png` (same view and scale),
`metrics.json`.

## Caveats

- Each finish runs on the raw block, so left3d's counts are mostly uncut block (equal within 0.6%).
- Combined with item 45 the auto angle might win. I have not measured that combination.

## App screenshots

I took these in the real app on the item's branch server, in headless Chromium under the PC lock, with the camera left where the project opens it, so every shot of a project shares one view. For each program:
- `<program>_app.png`: that program's operations alone, the others hidden
- `<program>_lastop_app.png`: its last operation alone, where the program has more than one
- `<program>_left.png`: the app's Material left view for that program alone, resimulated

In `app/`, project `auto_angle_before_after.marcam`:
- after: `app/after_app.png`, `app/after_left.png`
- before: `app/before_app.png`, `app/before_left.png`
- grain: `app/grain_app.png`, `app/grain_left.png`
- rowsfine: `app/rowsfine_app.png`, `app/rowsfine_left.png`
