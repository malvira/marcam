# Survey item 22: material left by point-vector clipping (`marcam left3d --vectors`)

Branch `feature/survey-22-pvec` at a1f9ab4. This is CLI only: there is no UI change, so there are
no app shots. I used a copy of the branch's own release build (09:07). The worktree
`marcam-survey20` has since moved on to item 19, but the copy is the a1f9ab4 build. The fixtures
are `tests/fixtures/pvec/vectors_before_after.marcam` (the ridge's adaptive finish and the blades'
rotary roughing) and `vectors_blades_wall.marcam` (the blades' wall finish alone). I split them
into one project per program and ran each check alone, one after another.

## What it does

`left3d` (unchanged, the default) replays each program through a tri-dexel stock and measures the
cut stock's surface against the part. `--vectors` works the other way round:
- it samples the part's surface every 0.2 mm
- it gives each point a segment along its normal: up to 2 mm out to the stock's edge, and up to
  2 mm in, but no further than the part goes there
- it clips the segments with every tool pose, 0.05 mm apart, using the tool's own shape

What is left of a segment outside the part is material left; a clip below the surface is a gouge.

On these fixtures the change gives the right answer to "did the tool go into the part?":
- **Ridge:** the default check's 0.568 mm in 2 cells (the edge artefact noted in item 45) becomes
  0.005 mm.
- **Blades:** both checks read no gouge. The blades' test part is now exported closed: the old
  export had 1,328 open edges, and those gave the 0.94 to 1.90 mm overhang "undercuts" in items 3,
  45 and 3-45.

It is also much faster on rotary jobs: 153 to 21 s for the roughing and 52 to 13 s for the wall
finish. It is slower on the vise ridge (19 to 56 s), where many points sit under many poses.

## Old output vs `--vectors` (closed blades mesh; times are my serial runs, including planning)

| | ridge adaptive finish (vise): default | ridge: --vectors | blades rotary roughing: default | roughing: --vectors | blades wall alone: default | wall: --vectors |
| --- | --- | --- | --- | --- | --- | --- |
| run time | 18.5 s | 55.6 s | 153.0 s | 21.5 s | 51.6 s | 12.8 s |
| what is measured | 360,000 cells of 0.1 mm | 1,775,622 part points | 445,076 stock-surface points | 1,524,086 part points | 434,528 stock-surface points | 1,524,086 part points |
| deepest below the part | 0.568 mm (2 cells) | 0.0047 mm, 0 gouges | none (undercut 0) | 0.0000 mm, 0 gouges | none (undercut 0) | 0.0048 mm, 0 gouges |
| max left | 7.92 mm (the stock's edges) | 1.27 mm | 6.15 mm | 2.00 mm (the cap) | 6.07 mm | 2.00 mm (the cap) |
| mean left | 0.167 mm | 0.222 mm | - | 0.162 mm | - | 0.068 mm |
| over 0.05 / 0.1 / 0.2 / 0.5 mm | 110,427 / 104,764 / 98,014 / 88,120 cells | 276,323 / 264,312 / 249,596 / 228,948 points | 302,331 / 247,988 / 178,693 / 62,935 points | 720,954 / 548,494 / 313,118 / 3,897 points | 94,972 / 86,380 / 76,192 / 63,284 points | 172,578 / 138,350 / 43,798 / 14,572 points |
| other | unreachable inside corners counted apart | bare 1,086,058 (faces the stock never covered) | inside 128,231, unreachable 532 (max 0.46) | untouched 680,361 (outside the ops' X range) | inside 136,592, unreachable 24,864 (max 0.97) | untouched 801,852 |
| exit code | 1 (material left) | 0 (no gouge) | 1 | 0 | 1 | 0 |

The worst points under `--vectors`:
- **Ridge:** 1.27 mm in the inside corners (a 3.175 ball's radius), at the bottom level Z -7.97.
- **Blades:** 2.0 mm (the cap) at X -7.0 to -8.2, the blades' front end, beyond the operations'
  X range.

## Files

- `vectors_vs_default.png`: run time and the deepest reading below the part, default vs
  `--vectors`, for the three cases. The old open blades mesh's 0.94 mm reading is marked.
- `metrics.json`: every number from the six runs.

## Caveats

- The two checks measure different things: cut stock against the part vs part points along
  their normals. So their counts and "max left" are not comparable. `--vectors` caps material
  left at 2 mm and does not report the stock's outer edges.
- The exit codes differ: the default exits 1 when material is left anywhere it can reach;
  `--vectors` exits 1 only on a gouge.
- These are single timing runs on this PC while other sessions were using it.
- Not done on the branch: the web view, and point spacing adapted to curvature.
