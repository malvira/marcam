# Survey item 4: a Y for each stretch of X on rotary flowline's blade sides (`side_y: per_x`)

On branch `feature/survey-3-lean` (commit 823a313; worktree marcam-survey3, :8067). Part
`leaning_blades.scad`: four blades on a 5 mm hub, leaning 0 deg at the front to 28 deg at the back,
twisting 20 deg. Project `side_y_before_after.marcam` (in survey-work/4/proj), stepover 0.5, sample
0.3, X -27 to -9:
- before_side_y: "Flowline on both blade sides, one Y a side (as it was)"
- after_side_y: "Flowline on both blade sides, a Y for each 2 mm of X (new)"

## What changed and why it matters

The idea is to let the side's Y offset (how far off the axis the tool reaches round a leaning
blade) change along X as the lean changes, instead of one Y for the whole side. **On this part it
is worse.** The whole op's best Y is 0 for both sides. Individual 2 mm stretches pick Y up to 7
mm, and the rate limit carries those into their neighbours, so Y wanders (0 to 1,236 mm of Y
travel), A reversals triple (214 to 723), and the program grows from 9:39 to 13:30. It also leaves
more on the blade sides (worst 0.065 to 0.108 mm, 0.5% to 2.8% over 0.05 mm). On the shorter
blades in the branch test it does help (A travel 9,570 to 7,848 deg, the same left). The build
session's recommendation stands: keep `one` as the default.

## Metrics (Makera Z1 post)

| | before_side_y | after_side_y |
| --- | --- | --- |
| program time (engine estimate) | 9:39 | 13:30 |
| cutting / plunge-feed descents / rapids | 7:38 / 0:30 / 0:28 | 11:38 / 0:27 / 0:22 |
| path length: cutting / descents / rapids (mm) | 4,123 / 27 / 332 | 3,727 / 14 / 387 |
| lifts after cutting / rapid climbs to the safe height | 8 / 9 | 8 / 9 |
| A travel (deg) / reversals | 9,721 / 214 | 11,494 / 723 |
| Y travel (mm) | 0 | 1,236 |
| NC check issues (marcam run) | 0 | 0 |
| left on the blade sides, worst / share over 0.05 mm (build README) | 0.065 / 0.5% | 0.108 / 2.8% |

## Files

`before_side_y_paths.png`, `after_side_y_paths.png` (same view and scale); `*_axes.png` (A and Y along
each program: the after's Y wandering is plain there); `metrics.json`.

## Caveats

- No app screenshots taken separately: the project is not among the served fixtures.
- A reversals by my rule (sign changes over 0.001 deg): 214 / 723. The build README has 213 / 598.
