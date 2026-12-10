# Survey item 33: corner rest finishing

Branch `feature/survey-33-corner` (f104bc8), served on :8083. Part `corner_rest.scad`: a 30 x 20 x 4 mm
pocket in a 60 x 40 x 10 block, every inside edge filleted 0.6 mm. Project
`tests/fixtures/corner_rest/corner_rest_before_after.marcam`: both setups finish with a 3.175 ball
(identical op), then a 1 mm ball rest-finishes what the big ball could not reach.
- before: setup "Before: rest finish in rows", op "Rest finish, 1 mm ball, rows (as it was)"
- after: setup "After: rest finish along the corners", op "Rest finish, 1 mm ball, along the corners (new)"

## What changed and why it matters

The old rest finish covered the corner region with parallel rows. Every row had to climb over the
pocket walls and come back down, and a ball going down a wall steeper than the ramp angle is held
to the 60 mm/min plunge feed, so 6.3 km of the rest pass ran at plunge feed (1 h 46 min of
descents) and the rows lifted out 1,860 times. The new rest finish runs loops along the corners,
so it hardly ever goes down a wall: the rest op drops from 2 h 29 min to 11 min 16 s (13x
quicker), the whole program from 2 h 56 min to 38 min 49 s, and rapid travel from 40.8 m to 1.9 m.
It also leaves less: the most left in the pocket halves, from 0.022 to 0.011 mm. Both programs
have 0 NC issues and no gouge beyond 0.0024 mm.

## Metrics (whole program, Makera Z1 post; the T1 finish is the same in both)

| | before | after |
| --- | --- | --- |
| program time (engine estimate) | 2:56:00 | 38:49 |
| rest op (T2) time (engine) | 2:29:00 | 11:16 |
| cutting / plunge-feed descents / rapids (min) | 39.1 / 116.9 / 18.7 | 23.1 / 12.8 / 0.8 |
| path length: cutting / descents / rapids (mm) | 27,376 / 6,959 / 40,775 | 18,546 / 769 / 1,891 |
| rest op only: cutting / descents / rapids (mm) | 12,989 / 6,341 / 40,544 | 4,159 / 150 / 1,659 |
| retracts (rapid up after a feed move) | 1,865 | 73 |
| max left in the pocket (engine test, 0.05 mm cells, 0.3 mm in from the walls) | 0.022 mm | 0.011 mm |
| mean left, whole part (CLI left3d, 0.1 mm cells) | 0.0037 mm | 0.0007 mm |
| cells over 0.05 / 0.1 / 0.2 / 0.5 mm (left3d, of 240,000) | 1,184 / 596 / 592 / 592 | 8 / 6 / 4 / 4 |
| deepest gouge (CLI run / left3d) | 0.0024 / 0.0018 mm | 0.0020 / 0.0018 mm |
| NC check issues (verify.rs: plunge 60, safe Z 5, ramp 30 deg) | 0 | 0 |

## Files

- `before_paths.png`, `after_paths.png`: the rest op's moves (T1 hidden), same view and scale;
  blue cutting, orange plunge-feed descents, green rapids.
- `before_rest_iso.png`, `before_rest_top.png`, `after_rest_iso.png`, `after_rest_top.png`: the
  build session's plots (commit fb4c88b).
- `before_app.png`, `after_app.png`, `before_left.png`, `after_left.png`: the app on :8083 (see
  the capture note below if absent).
- `metrics.json`: every number above and more.

## Caveats

- Max left is the branch's engine test (`crates/marcam-core/tests/corner_rest.rs`), not
  recomputed: the CLI's `left3d` reads 3.5 mm in both because a few cells straddle the pocket's
  vertical walls and read their full height. Its whole-part mean and over-0.05 count (1,184 to 8
  cells) agree with the test.
- Correction to my first push: left3d run with survey-work/33/marcam.exe (03:38, older than the
  branch head) gave the after 1,960 cells over 0.05 mm; the branch build (05:07) gives 8. The
  numbers above are the branch build's.
- The cut/descent split of the engine's cutting time is pro rata to the programmed-feed time of
  each class; descents = feed moves at least 30 deg steep going down at no more than 1.35x the
  program's plunge feed (59 here).
- Rapid time includes the Z1's rapid overheads as the engine estimates them.

## App screenshots

I took these in the real app on the item's branch server, in headless Chromium under the PC lock, with the camera left where the project opens it, so every shot of the item shares one view. For each program:
- `<program>_app.png`: that program's operations alone, the others hidden
- `<program>_lastop_app.png`: its last operation alone, where the program has more than one
- `<program>_left.png`: the app's Material left view for that program alone, resimulated

- after: `app/after_app.png`, `app/after_lastop_app.png`, `app/after_left.png`
- before: `app/before_app.png`, `app/before_lastop_app.png`, `app/before_left.png`
