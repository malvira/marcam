# Survey item 14: the A axis's top rate in the post (`post.max_a_rate`)

Branch `feature/survey-14-arate` (7102f0a), machine profile only. Project
`tests/fixtures/a_rate/a_rate.marcam` (`a_rate.scad`: a 6 x 6 bar, 30 long, twisted a half turn),
finished in rings (rotary_finish "circular") with a 2 mm ball at F600, radius 3 to 4.2 from the
axis. The same project is posted twice: before for the Z1 as it is, after with `post.max_a_rate`
3600 (`z1_max_a_rate.machine.json`).

## What changed and why it matters

Close to the axis, a ring at F600 surface speed asks the A axis for far more than it can do: the
before program asks up to F11423 (8,232 moves over F4000). The Z1's controller cuts that to 4000
on its own, so the machine runs slower than planned, and the estimate believed the faster feed.
With the axis's top rate in the post, the program asks at most F3607 (3,601 deg/min of A), and the
estimate counts it: 12:12 to 12:55. That is 43 s longer on paper, which is the truer time. The
moves are the same (10,212 lines, 31,728 mm, 31,680 deg of A) and so is the gouge check (0.007 mm).

| | before (Z1 as it is) | after (max_a_rate 3600) |
| --- | --- | --- |
| highest F in the program | F11423 | F3607 |
| A rate asked, programmed (deg/min) | 11,423 | 3,601 |
| moves asking over F4000 (the Z1's cap) | 8,232 | 0 |
| estimate (engine) | 12:12 (cutting 11:09) | 12:55 (cutting 11:51) |
| path / A travel | 31,728 mm / 31,680 deg | same |

I recomputed the rows from survey-work/14/proj/{before,after}/rings.nc with the branch build. The
planner's "feeds reach F11423" warning is printed in both, because it comes from the toolpath
before the post slows it. No plots or screenshots: nothing changes on the page.
