# Survey item 25: blade symmetry (plan one sector, replay it)

Branch `feature/survey-25-symmetry` (5e84ad0), no port yet. Part `blades6.scad`: a 16 mm hub, six
blades twisting 60 deg over 30 mm. Project `tests/fixtures/symmetry/symmetry_before_after.marcam`,
2 mm ball, rotary finish lines 2 deg apart:
- before: "Rotary finish, lines (as it was)" (setup "Before: the whole turn planned")
- after: "Rotary finish, lines (blade symmetry, new)" (setup "After: one sector, replayed")

## What changed and why it matters

The engine now finds the part's 6-fold symmetry, plans one 60 deg sector and replays it round the
bar. The program comes out essentially the same: 10,110 vs 10,074 cuts (9,659 at a before cut's
place and radius), 27:38 vs 27:57, and the same material left (left3d over-0.05 counts within 7
points of 235,889). The plan is only 0.32 s to 0.23 s, so there is **no real gain on this op**.
The build session points to rotary adaptive finishing (53 s to plan on this part, 2 h 44 of
cutting) as where it would pay, but that op links across sectors and is not done yet.

## Metrics (Makera Z1 post)

| | before | after |
| --- | --- | --- |
| program time (engine estimate) | 27:38 | 27:57 |
| cutting / plunge-feed descents / rapids | 9:20 / 17:15 / 0:00 | 9:20 / 17:32 / 0:01 |
| path length: cutting / descents / rapids (mm) | 5,148 / 1,105 / 50 | 5,146 / 1,123 / 73 |
| lifts after cutting / rapid climbs to the safe height | 1 / 2 | 6 / 7 |
| A travel (deg) / reversals | 358 / 0 | 348 / 0 |
| Y travel (mm) | 0 | 0 |
| left3d max left (mm) | 5.241 | 5.241 |
| left3d over 0.05 / 0.1 / 0.2 / 0.5 mm (count) | 235,889 / 149,958 / 96,828 / 80,241 | 235,896 / 149,964 / 96,830 / 80,246 |
| left3d deepest gouge (mm) | 0.0000 | 0.0000 |
| NC check issues (marcam run) | 0 | 0 |
| planning time / cuts (build README) | 0.32 s / 10,110 | 0.23 s / 10,074 |

## Files

`before_paths.png`, `after_paths.png`, `before_axes.png`, `after_axes.png`, `metrics.json`.

## Caveats

- The after has 5 more lifts (6 vs 1): the replayed sectors are joined by short lifts where the
  whole-turn plan ran on continuously. The extra rapid is 23 mm and costs about 20 s in total.
- Plunge-feed descents dominate the time in both (17 min): the rotary finish lines go down the
  blade flanks at the plunge feed. That is item 45's topic for rotary paths (not covered yet).
