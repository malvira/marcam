# Survey item 10: the gouge check between turned poses (`pose_check: between`)

On branch `feature/survey-3-lean` (commit 0c561c0; worktree marcam-survey3). Part `twisted_blades.scad`
(item 3's). Project `pose_check_before_after.marcam` (survey-work/10/proj): the same flowline (lean
per point) twice:
- before_pose_check: checked at the poses' ends (as it was)
- after_pose_check: checked between them too (new)

## What changed and why it matters

When A turns between two poses, the tool sweeps through angles the old check never looked at. It
only checked each move's ends, so a move that turns a lot could cut a corner unseen. The engine
test shows the case: two clear poses on a square bar's flats, A turning 90 deg between them,
gives 0.000 mm at the ends and 2.071 mm into the corner between. On real plans today it finds
little, because the planners keep each move to about 1 deg of A: 0.000 mm on this project both
ways, 0.004 mm on the per-point flowline in the branch test. The programs are identical (only
the header differs): 46,513 lines, 23:09, the same path. It is a safety net at no cost in moves.

## Metrics (Makera Z1 post)

| | before_pose_check | after_pose_check |
| --- | --- | --- |
| program time (engine estimate) | 23:09 | 23:09 |
| cutting / plunge-feed descents / rapids | 21:31 / 0:07 / 0:28 | 21:31 / 0:07 / 0:28 |
| path length: cutting / descents / rapids (mm) | 4,810 / 5 / 329 | 4,810 / 5 / 329 |
| lifts after cutting / rapid climbs to the safe height | 8 / 9 | 8 / 9 |
| A travel (deg) / reversals | 27,641 / 796 | 27,641 / 796 |
| Y travel (mm) | 2,360 | 2,360 |
| NC check issues (marcam run) | 0 | 0 |
| moves checked / deepest found (build README) | 46,513 / 0.000 mm | 46,513 / 0.000 mm |

## Files

`before_pose_check_paths.png`, `after_pose_check_paths.png` (identical paths), `*_axes.png`, `metrics.json`.

## Caveats

- Before and after are the same moves, so the plots are the same by design. The difference is
  only in what the check reports.
