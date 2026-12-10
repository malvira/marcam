# Survey item 11: material left face by face, and the auto rest picks

Branch `feature/survey-11-coverage` (afdd131), CLI only (no app change: no screenshots). Part
`leaning_fins.scad` (fins leaning 30 deg over a 16 mm hub), stock 13.6 mm, 2 mm ball. New check
`marcam left3d <project> --faces [--picks <ids>]`. Project
`tests/fixtures/leaning_fins/coverage_before_after.marcam`, one setup, program `fin`:
- before: op1 "Rotary finish (before: one number for the part)" alone (`before.marcam.toml`)
- after: op1 then op2 "Rest on the report's picks (after: auto rest)", a rotary flowline on both
  blade sides whose faces are the report's rest picks

## What changed and why it matters

Before, `left3d` said one thing about a finished part: max 4.246 mm left, 139,370 of 447,116 points
over 0.05 mm. It did not say which faces, or whether any 4-axis tool could reach them. Now the
report goes face by face (31 faces here). It shows the fin tops clean, the fin sides 14-21% over,
and the faces under the fins 85-99% over, with a quarter of their points out of reach of any
4-axis pass. It also writes the reachable triangles left over 0.05 mm as one pick ("auto rest").
Fed to a rest flowline, that pick goes from 39.2% to 15.4% of its points over 0.05 mm. 15.5% of
the pick no 4-axis tool can reach, so the rest pass gets close to the floor that is possible.
This costs 1 h 00 min of extra machining (12:23 to 1:13:00). 0 NC issues; gouge 0.0045 mm in both.

## Metrics (Makera Z1 post)

| | before (op1 alone) | after (op1 + auto rest op2) |
| --- | --- | --- |
| program time (engine estimate) | 12:23 | 1:13:00 (op2 1:00:00) |
| cutting / plunge-feed descents / rapids | 6:47 / 4:33 / 0:00 | 1:04:47 / 6:13 / 0:39 |
| tool-tip path in the part's frame: cutting / descents / rapids (mm) | 3,940 / 277 / 53 | 12,962 / 371 / 767 |
| retracts | 1 | 33 |
| A travel (deg) / reversals | 357 / 0 | 24,945 / 1,379 |
| Y travel (mm) | 0 | 2,647 |
| on the rest picks (27,984 points): worst / share over 0.05 mm | 0.950 / 39.2% | 0.950 / 15.4% |
| share of the picks no 4-axis tool reaches | 15.5% | 15.5% |
| whole part (old one-number left3d, before) | max 4.246 mm, 139,370 / 447,116 points over 0.05 | see `faces_after.txt` (build session) |
| gouge (CLI run) | 0.0045 | 0.0045 |
| NC check issues | 0 | 0 |

## Files

`before_paths.png`, `after_paths.png` (same view and scale); `before_axes.png`, `after_axes.png`
(A and Y along the program); `metrics.json`. The face reports are in
`survey-work/11/proj/{left3d_before,faces_before,faces_after,picks_before_after}.txt`.

## Caveats

- The worst point on the picks stays 0.950 mm: it is among the points no 4-axis tool reaches.
- The before program is `before.marcam.toml` (op1 alone) run with the branch's build. Its op1 is
  the same as the after's op1.
- The before warns that feeds reach F4299, above the controller's 4000 cap. Those moves run
  slower than planned (inherited from op1).
