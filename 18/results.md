# Survey item 18: adaptive clearing with trochoidal slots (`slots = "trochoidal"`), interim

Branch `feature/survey-18-adaptive` at 0e18b39, served on :8098. This is interim: a feed-tuning
pass is still running on the branch (its worktree has an uncommitted `adaptive.rs` and a newer
build). I used a copy of the 08:02 build. Its four programs are byte-identical to the build
session's, which match 0e18b39.

The project is `tests/fixtures/narrow/narrow_before_after.marcam`: two OpenSCAD plates, a 3.175
flat, stepover 0.25 D (0.79 mm), 2 levels.
- narrow plate: arms 4.2 and 5 mm wide (1.3 and 1.6 x the tool)
- wide plate: arms 6, 7 and 8 mm wide (1.9 to 2.5 x the tool)

## What changed

Adaptive clearing on main steers by engagement and slows heavy steps, but where it has no way
round it cuts a full-width slot. With `slots = "trochoidal"`, those steps go round trochoidal loops
instead where there is room.

Full slots nearly vanish: 123 to 11 mm on the narrow plate and 41 to 7 mm on the wide.
- **Narrow plate:** the load falls a lot. Mean engagement drops from 69 to 53 deg, the 95th
  percentile from 173 to 95 deg, and cutting above 120 deg from 144 to 37 mm.
- **Wide plate:** the mean stays at 53 deg and the time above 120 deg hardly moves (44 to 38 mm).
  The 90 to 120 deg band grows, so cutting wider than 2 x the stepover goes up from 50 to 115 mm.
  `engagement_map.png` shows the cause: each loop's first bite into a fresh wall (the orange crests
  in the right arm).

Both versions are slower:
- narrow: 3:07 to 4:26 (path 1,342 to 2,361 mm)
- wide: 5:09 to 5:30

The loops add path and run at the slot feed share. Material left, gouge (0) and NC issues (0) are
the same.

## Metrics (Makera Z1 post, engine estimate)

| | narrow, main | narrow, trochoidal | wide, main | wide, trochoidal |
| --- | --- | --- | --- | --- |
| program time | 3:07 | 4:26 | 5:09 | 5:30 |
| cutting / plunge-feed descents / rapids | 1:51 / 0:10 / 0:03 | 3:10 / 0:10 / 0:03 | 3:54 / 0:10 / 0:03 | 4:15 / 0:10 / 0:02 |
| path: cutting / descents / rapids (mm) | 1,342 / 10 / 178 | 2,361 / 10 / 150 | 2,958 / 10 / 135 | 3,171 / 10 / 102 |
| retracts | 4 | 4 | 4 | 4 |
| mean engagement angle, cutting (deg; nominal 60) | 69 | 53 | 54 | 53 |
| 95th percentile engagement (deg) | 173 | 95 | 70 | 89 |
| cutting over 90 / 120 deg (mm) | 161 / 144 | 81 / 37 | 47 / 44 | 102 / 38 |
| cut wider than 1.5 / 2 x stepover (mm, per move) | 179 / 161 | 121 / 95 | 73 / 50 | 154 / 115 |
| full slot, at least 0.9 D (mm) | 123 | 11 | 41 | 7 |
| mean effective width (mm) | 1.0 | 0.7 | 0.7 | 0.7 |
| left3d cells over 0.05 mm (of 240,000; max 4.0 mm) | 479 | 474 | 629 | 629 |
| gouge (CLI and left3d) / NC issues | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |

The engagement rows come from `tools/engage_ang.py`, after the build session's `engage2d.py`. It
works per Z level on a 0.04 mm grid. The effective width of each 0.05 mm step is the removed area
divided by the step length, taken as a 0.5 mm running mean. The engagement angle is acos(1 - 2w/D).
The "per move" rows are `engage2d.py`'s own measure, and they reproduce its README numbers.
Maximum engagement is 180 deg in all four (the first cut of each level), so I give the 95th
percentile instead.

## Files

- `engagement_map.png`: every cutting step coloured by engagement angle, all four programs at the
  same scale.
- `engagement_hist.png`: cutting length by engagement angle.
- `<setup>_paths.png`: toolpaths, at the same view and scale.
- `metrics.json`: all numbers, with an engagement block (including a 10 deg histogram) and
  left3d.

## Caveats

- This is interim, from the build before the feed-tuning pass. Times may change, but the
  engagement figures should not, since they depend on the path, not the feed.
- left3d's max 4.0 mm is a one-cell band along the pocket outline (for example X 6.05 to 6.55,
  Y 11.05). It looks like a grid-edge artefact, and it is the same in both versions.
- The engagement measure is 2D and per level. It does not model the ramp entries or the trochoid
  loops' arc feeds.
- Not checked on the machine. No app screenshots yet.
