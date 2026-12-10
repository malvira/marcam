# Survey item 13: the planner queue in the time estimate (`--lookahead`, `lookahead_blocks`)

Branch `feature/survey-13-lookahead` (8347f1b), CLI and machine profile only. Project
`tests/fixtures/lookahead/lookahead.marcam` (`lookahead.scad`: a dome on a plate, 3.175 ball
finish). The same G-code is estimated twice: before as `marcam estimate <nc>`, which sees the whole
program at once, and after as `marcam estimate <nc> --lookahead 32`, a 32-block queue as in
Smoothieware.

## What changed and why it matters

The Z1's controller plans speed over only its next 32 moves. With many very short moves at a
high feed it cannot see far enough ahead to reach full speed and still stop in time, so it holds
the tool back. The old estimate ignored that. At F2000 with 0.05 mm samples nothing changes
(10:08 both ways): 31 blocks of 0.054 mm leave room to stop from 41 mm/s, above the 33 mm/s asked.
At F4000 with 0.02 mm samples the queue adds 1:13 (10:32 to 11:45, +12%). Nothing is saved: the
gain is a truer estimate for fine, fast programs.

| program | lines | before (whole program) | after (32-block queue) | change |
| --- | --- | --- | --- | --- |
| finish: F2000, 0.05 mm samples | 87,344 | 10:08 (cutting 9:04) | 10:08 (cutting 9:04) | 0 |
| fast: F4000, 0.02 mm samples | 217,938 | 10:32 (cutting 9:29) | 11:45 (cutting 10:41) | +1:13 (+12%) |

I recomputed both rows with the branch build; they match the build README. Same path in both
(4,748 mm cutting). Not checked against a timed Z1 run (item 12's programs are the way to do it).
No plots or screenshots: nothing changes on the page.
