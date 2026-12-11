# Survey item 26c: a contour's corners as arcs (`corners = "round"`)

Branch `feature/survey-26-corner-arcs` at 1602eb8, served on :8109 (version.txt v4.8.3-2-g1602eb8).
I built the CLI and my tools from a clean `git archive` of 1602eb8.

The part is `tests/fixtures/corner_arcs/star.scad`: a five-pointed star 44 across and 5 tall, on a
60 × 60 base, with an L-shaped hole 5 wide through it. The project roughs round it (adaptive,
0.3 left), then finishes the outline and the hole with one contour: a 3.175 flat, 2 levels of
2.5 mm, F800. The setups differ only in the contour's advanced Corners option:
- **before:** **Sharp** (as it was). The tool's path meets at a mitred point beyond each corner it
  goes round.
- **after:** **Round**. A G2/G3 arc about each corner it goes round.

## Result (the contour, both levels)

| | before (Sharp) | after (Round) |
| --- | --- | --- |
| contour time (engine estimate, Z1) | 41 s | 38 s |
| contour cutting path in XY (mm) | 429 | 389 |
| turns over 45° | 28 | 16 |
| G2/G3 arcs | 0 | 12 |
| stop-and-go estimate, 500 mm/s² (stops) | 33.0 s (31) | 29.7 s (19) |
| block sim 0.05 mm: mean left over the part (mm) | 0.2049 | 0.2087 (+0.0038) |
| 3D gouge (simulate_block_job, 0.05 mm, tol 0.005) / CLI run check | 0 / 0.0000 | 0 / 0.0000 |
| holder check / NC check issues | clear / 0 | clear / 0 |
| whole program (roughing 26:56 the same) | 27:37 | 27:34 |

All of it matches the build session's figures:
- path 429 → 389 mm
- turns over 45° 28 → 16
- G2/G3 0 → 12
- 41 → 38 s
- mean left +0.004 mm
- 0 NC issues and 0 gouge

## The arcs, verified (`work/arcs.json`, `tools/arcs26c.py`)

- **Plane:** all 12 arcs are G2 in the G17 plane.
- **I/J and radius:** the radius from the start point and from the end point (centre = start +
  I, J) differ by 0.0011 mm at most. All radii are 1.5872-1.5880: the tool's radius, 1.5875, to
  the post's 3 decimals.
- **Tangency:** the line into each arc and the arc's start tangent differ by 0.015° at most; the
  arc's end tangent and the line out by 0.043° at most. So there is no turn at any arc end.
- **Centre and part corner:** each arc is centred on a corner of the part, within 0.001 mm. The
  12 arcs are the star's 5 points and the hole's one reflex corner (29, 29), at each of the 2
  levels. With the centre on the corner and the radius equal to the tool's, the tool touches the
  corner throughout the arc. **The part's corner stays sharp**: the arc leaves no rounding on the
  part.
- **Only outside corners are rounded:** comparing the before's and after's path corner points
  (contour section only):
  - All of the before's inside-corner points are in the after unchanged: the star's 5 notches
    (a 62° turn) and the hole's 90° corners.
  - The only points that went are the 6 mitre tips, e.g. (30, 56.078), 4.08 mm past the star's top
    point. Each of those turned 134°.
  - The 16 turns over 45° left in the after are all those inside corners.

## Corner deceleration (stop-and-go model)

The engine's estimate does slow at junctions: it uses Grbl-style junction deviation (0.02 mm),
with 500 mm/s² per axis, the default, since the Z1's profile sets no `accel`. As a bound, I also
used a cruder model:
- The machine comes to a full stop at every turn over 45° and at every break in the path.
- Each run between stops accelerates from rest to F800 and back at a set acceleration.

| stop-and-go, F800 | before | after |
| --- | --- | --- |
| 250 mm/s² | 33.9 s | 30.3 s |
| 500 mm/s² (the engine's default) | 33.0 s | 29.7 s |
| 1000 mm/s² | 32.6 s | 29.5 s |
| stops | 31 | 19 |

This covers the contour's cutting in XY only; the 41/38 s engine figures include its plunges and
rapids. At F800 a full stop costs only about v/a = 0.03 s at 500 mm/s². So the 12 fewer stops are
worth about 0.3 s, and almost all of the 3 s saved is the 40 mm of shorter path. The arcs matter
more for the finish than for the time: the tool doesn't stop and dwell beyond each point, and
doesn't run 4 mm out and back.

## Where the mean left rises

The +0.0038 mm is 18,086 cells (0.05 mm), each holding 0.3 mm more after; none holds less.
`star_point.png` (right) shows where: crescents on the base just beyond each star point. That is
the roughing's 0.3 mm leave, which the mitre's overshoot used to sweep off and the arc no longer
reaches. It is on the base's top, outside the star's walls, not on the part's corners.

## Files

- `star_point.png`: the star's top point before / after, with the tool drawn at the tip, plus the
  map of where the left rises.
- `before_paths.png` / `after_paths.png`: the whole program's paths (mostly roughing, the same in
  both).
- `metrics.json`: all numbers, with every arc's checks.

## Caveats

- The stop-and-go model is mine and deliberately crude. It brackets the effect; it doesn't predict
  the Z1's motion.
- Not checked on the machine.

## App screenshots

I took these in the real app on the item's branch server, in headless Chromium under the PC lock, with the camera left where the project opens it, so every shot of a project shares one view. For each program:
- `<program>_app.png`: that program's operations alone, the others hidden
- `<program>_lastop_app.png`: its last operation alone, where the program has more than one
- `<program>_left.png`: the app's Material left view for that program alone, resimulated

In `app/`, project `corner_arcs_before_after.marcam`:
- after: `app/after_app.png`, `app/after_lastop_app.png`, `app/after_left.png`
- before: `app/before_app.png`, `app/before_lastop_app.png`, `app/before_left.png`
