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
| cutting / plunge-feed descents / rapids (min) | 38.5 / 117.5 / 18.7 | 22.6 / 13.3 / 0.8 |
| path length: cutting / descents / rapids (mm) | 27,333 / 7,002 / 40,775 | 18,504 / 811 / 1,891 |
| rest op only: cutting / descents / rapids (mm) | 12,989 / 6,341 / 40,544 | 4,159 / 150 / 1,659 |
| retracts (rapid up after a feed move) | 1,865 | 73 |
| max left in the pocket (engine test, 0.05 mm cells, 0.3 mm in from the walls) | 0.022 mm | 0.011 mm |
| mean left, whole part (CLI left3d, 0.1 mm cells) | 0.0037 mm | 0.0055 mm |
| cells over 0.05 mm (left3d, mostly cells straddling vertical walls) | 1,184 | 1,960 |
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
  recomputed; the CLI's `left3d` reads 3.5 mm in both because cells straddling the pocket's
  vertical walls read their full height. Its whole-part mean and over-0.05 count are higher
  after (0.0055 vs 0.0037 mm; 1,960 vs 1,184 cells); its worst cells are all within 0.15 mm of
  the walls, so this is most likely the wall-cell artefact, but I have not ruled out that the
  loops leave a thin band right at the walls' foot that the rows did not.
- The cut/descent split of the engine's cutting time is pro rata to the programmed-feed time of
  each class; descents = feed moves going down at no more than 1.35x the plunge feed (60).
- Rapid time includes the Z1's rapid overheads as the engine estimates them.
