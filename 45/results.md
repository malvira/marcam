# Survey item 45: descents fed by the stock (`descents = "stock"`)

Branch `feature/survey-45-descent` (24a0d90), worktree marcam-survey45 (port to follow). Project
`tests/fixtures/descents/descents_before_after.marcam`, four setups on the Z1's vise:
- ridge_before / ridge_after: item 38's 45 deg ridge (`auto_angle.scad`), rough3d (T2 flat, the same
  in both) then a raster3d finish in passes up and down its flanks (T1 3.175 ball), `descents =
  "plunge"` (as it was) vs `"stock"` (new)
- pocket_before / pocket_after: item 33's pocket (`corner_rest.scad`), 3.175 ball rows in 1 mm
  levels on the raw block, then the 1 mm ball's rest rows; plunge vs stock

## What changed and why it matters

The moves are identical (same 105,981 mm and 75,110 mm of path, same retracts, same material left
to the cell); only feeds change. Before, every steep descent was held to the plunge feed (about 60
mm/min) or eased toward it, even where the tip was only skimming down a surface already cut, and
that was most of the pocket's time: 14,134 steep descents took 1 h 59 min of programmed-feed time
in pocket_before. Now a descent is fed at the cutting feed when the tip, all along it, is within
leave + 0.05 mm of the stock as cut so far; only 6 descents into fresh stock keep the plunge feed.
The pocket program goes from 2 h 56 min to 1 h 08 min (2.6x), the ridge finish from 20:38 to 8:19
(the whole ridge setup 2 h 16 to 2 h 03, the roughing unchanged). Same gouge (0.0024 / 0.0043 mm),
0 NC issues: the posted program marks the stock-fed runs so the NC check holds them to the cutting
feed instead of the plunge feed.

## Metrics (Makera Z1 post)

| | ridge_before | ridge_after | pocket_before | pocket_after |
| --- | --- | --- | --- | --- |
| program time (engine estimate) | 2:16:00 | 2:03:00 | 2:56:00 | 1:08:00 |
| finish op time(s) (engine) | 20:38 | 8:19 | 27:33 + 2:29:00 | 16:35 + 51:54 |
| steep (30 deg+) downward feed moves | 1,020 (1,169 mm) | 1,020 (1,169 mm) | 14,134 (7,241 mm) | 14,134 (7,241 mm) |
| of them at the plunge feed (up to 1.35x) | 335 | 1 | 10,817 | 6 |
| their time at programmed feed (min) | 13.6 | 1.3 | 118.9 | 11.8 |
| plunge-feed descents in the plot (mm / min) | 109 / 1.7 | 9 / 0.15 | 6,959 / 115.9 | 13 / 0.2 |
| path length: cutting / descents / rapids (mm, whole program) | 105,413 / 109 / 459 | 105,513 / 9 / 459 | 27,376 / 6,959 / 40,775 | 34,322 / 13 / 40,775 |
| retracts | 9 | 9 | 1,865 | 1,865 |
| left3d max_gouge / mean left / cells over 0.05 mm | 0.0044 / 0.169 / 110,248 | identical | 0.0018 / 0.0037 / 1,184 | identical |
| gouge (CLI run) | 0.0043 | 0.0043 | 0.0024 | 0.0024 |
| NC check issues (marcam run) | 0 | 0 | 0 | 0 |
| build README: descents at the cutting feed | 0 | 1,042 of 1,043 | 0 | 14,158 of 14,164 |

## Files

`ridge_*_paths.png` (finish only, roughing T2 hidden) and `pocket_*_paths.png` (both ops), each
pair at the same view and scale: blue cutting, orange plunge-feed descents, green rapids. The
orange all but disappears after. `metrics.json` has everything.

## Caveats

- The pocket still has 40.8 m of rapids (18 min) in both: the rows lift between every row. Item
  33's corner loops remove those; 45 and 33 together would take the old 2 h 56 rest program to
  under 40 min (not measured together).
- My count of steep descents (moves at least 30 deg down) differs slightly from the build's
  (14,134 vs 14,164; 1,020 vs 1,043): theirs counts every descent the planner slowed.
- Not done by this item: waterline, adaptive finishing and rotary paths (item 3's wall finish's
  extra plunge-feed descents come from rotary_wall.rs's own copy of the descent rule).
- Not checked on the machine: a 1 mm ball fed down a wall at 600 mm/min is the point of the change
  and should be watched on the first real run.
