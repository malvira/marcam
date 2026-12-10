# Survey item 26, part a: arcs at one A in rotary finishing (`arc_fit`)

Branch `feature/survey-26-arcs` at 437a9d1, served on :8104. I built the CLI from that worktree
into my own target directory.

The part is `tests/fixtures/rotary_arcs/beads.scad`: a turned bar with two R6 beads (X -10 and
-30, radius 10 at the top) and an R4 cove at X -20, on a 6 mm core. The project is
`arcs_before_after.marcam`: a 3.175 ball rotary finish along X at each A, 6° apart.
- **before:** straight moves, as it was
- **after:** advanced "Arc fit" on

## What changed

With `arc_fit`, the post writes runs of moves at one A that lie on a circle in X-Z as G18 G2/G3,
and sets G17 again at the end. `verify` and `estimate` read G18 arcs.

The program shrinks from 5,534 to 1,815 lines (183.5 kB to 60.7 kB, -67 %). It has 240 arcs, four
per strip on each of 60 strips: the two beads' tops and the cove's two sides. The time is the same
(4:06 against 4:05, within the estimator's arc timing).

## Post analysis of the arcs (`tools/arcs26.py`, my own reading of the NC)

| check | result |
| --- | --- |
| arcs | 240 (120 G2, 120 G3) |
| every arc in G18 (none in G17 / G19) | **yes**: 0 arcs outside G18 |
| A constant during each arc | **yes**: no arc carries an A word or changes A |
| Y constant during each arc | yes |
| centre words | I and K only (no J, no R) |
| start-radius vs end-radius mismatch (from I/K) | max **0.0008 mm**, none over 0.002 |
| arc radii | 1.671 to 7.588 mm (the ball centre's path: R6 + ball = 7.59, the cove's R4 - ball = 2.41, blends) |
| original straight-move points to the arcs | max **0.0050 mm**, mean 0.0019 |
| arcs to the original polyline (every 0.01 mm along each arc) | max **0.0059 mm**, mean 0.0019 |
| direction | ISO: G3 counter-clockwise with Z across and X up. The opposite reading misses by up to 13.6 mm, so the direction is unambiguous |
| feed path read back (feed moves, mm) | 2,417.1 before, 2,417.3 after |
| feeds | the same F words in both (1,201 under F1000 in each) |
| plane restored to G17 after each arc | **no: only once, at the program's end** (see below) |

On the plane: the program sets G18 once, on its first arc (line 15), and returns to G17 only at
line 1812, after the last cut. So 1,557 straight moves, including the G1 A index moves between
strips, run while G18 is active. Straight moves don't depend on the plane, so this is correct
G-code, and the program ends in G17. But it is not "G17 after each arc". A controller that
mishandles G18 outside arcs, or a hand edit that inserts a G17-plane arc mid-program, would be
affected. If the Z1's firmware wants the plane switched only around arcs, the post would need a
G17 after each arc run.

## Metrics (Makera Z1 post, engine estimate)

| | before | after |
| --- | --- | --- |
| NC lines / size | 5,534 / 183.5 kB | 1,815 / 60.7 kB |
| program time | 4:06 | 4:05 |
| cutting / plunge-feed descents / rapids | 2:09 / 0:53 / 0:00 | 2:09 / 0:53 / 0:00 |
| path: cutting / descents / rapids (mm) | 2,081 / 373 / 59 | 2,081 / 373 / 59 |
| lifts after cutting | 1 | 1 |
| A travel (deg) | 354 | 354 |
| gouge check (marcam run) | 0.0047 mm | 0.0047 mm |
| left3d max left / over 0.05, 0.1, 0.2, 0.5 mm | 4.063 / 81,154, 27,596, 25,310, 20,729 | the same |
| NC check issues (run) | 0 | 0 |

- **My path reader:** my `ncstat` read G2/G3 only in G17. I taught it G18/G19 (ISO directions)
  for this item, so the after path above is the arcs' true length. It matches before to the
  millimetre. The branch's figure of 2,409.6 mm measures the A index moves differently.
- **left3d:** it plans from the project, not from the NC, so its identical numbers say nothing
  about the arcs. The read-back checks above do.

## Files

- `strip_profile.png`: the strips at A 0 and A 6 in X-Z: before's 91 / 90 straight-move points,
  after's arcs (blue) and remaining straight moves (orange).
- `before_paths.png` / `after_paths.png`, `before_axes.png` / `after_axes.png`: toolpaths and
  axes, at the same view and scale.
- `metrics.json`: all numbers, with the arc check.

## Caveats

- **The beads' falling sides stay straight moves.** They carry reduced feeds (F568 down to F346,
  the descending-feed slowdown), so the fit keeps them as lines. Only constant-feed runs become
  arcs. That is why there are 4 arcs per strip, not 6.
- **Verify notes:** the bare `verify` lists the final retract's 300 mm/min descents (lines
  5527-5529 / 1807-1809) against its default 60 plunge limit, the same in both.
- **Feeds:** the engine notes F9550 on the A index moves in both (the Z1 caps at 4000).
- **Estimator:** it times arcs along their length without look-ahead inside the arc.
- Not checked on the machine. Run one strip on the Z1 to confirm its controller takes G18 G2/G3
  with I/K the ISO way.

## App screenshots

I took these in the real app on the item's branch server, in headless Chromium under the PC lock, with the camera left where the project opens it, so every shot of a project shares one view. For each program:
- `<program>_app.png`: that program's operations alone, the others hidden
- `<program>_lastop_app.png`: its last operation alone, where the program has more than one
- `<program>_left.png`: the app's Material left view for that program alone, resimulated

In `app/`, project `arcs_before_after.marcam`:
- after: `app/after_app.png`, `app/after_left.png`
- before: `app/before_app.png`, `app/before_left.png`
