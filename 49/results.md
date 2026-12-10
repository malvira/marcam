# Survey item 49: dogbones and T-bones in sharp inside corners (`corner_relief`)

Branch `feature/survey-49-dogbones` at 611c08e (first measured at 7f50c56), served on :8101. I built the CLI from that
worktree into my own target directory. Its three programs are byte-identical to the build
session's. The part is `tests/fixtures/corners/cornerplate.scad`, an 80 x 60 x 10 plate cut from a
100 x 80 block:
- a 30 x 20 pocket 6 mm deep with square corners
- a 16 x 12 square notch in the outline's top side (two inside corners), cut out to Z -9.5

It is cut with a 6 mm flat, step-down 2. The project is `corner_before_after.marcam`, three
setups: `corner_relief` = none (before, as it was), `dogbone` (after) and `tbone`.

## What changed

A 6 mm tool leaves a 3 mm radius in every inside corner: 1.27 mm of material at each pocket corner
and 1.24 mm at each notch corner, so a square 30 x 20 tenon does not fit.
- **dogbone:** the tool goes on into each sharp waste-side corner along the bisector until it
  reaches the corner.
- **T-bone:** it goes on along the wall it came along, as far.

Both clear the corners (0 to 0.06 mm left) for 4 to 10 s more. The relief is a deliberate cut past
the walls, 0.88 mm deep for a dogbone and 3.0 mm for a T-bone. The T-bone cuts about three times
the area into one wall, but keeps the other wall clean, which suits a part that must stay straight
on one side.

`corner_closeup.png` is the requested top-view close-up of a pocket corner and a notch corner in
all three versions: grey part, blue cut, red the relief past the walls.

## Metrics (Makera Z1 post, engine estimate; relief measured 2D on a 0.02 mm grid)

| | before (none) | dogbone | T-bone |
| --- | --- | --- | --- |
| program time | 3:43 | 3:47 | 3:53 |
| ops: pocket / contour | 1:59 / 1:45 | 2:01 / 1:46 | 2:04 / 1:48 |
| path: cutting / descents / rapids (mm) | 2,451 / 10 / 464 | 2,506 / 10 / 465 | 2,584 / 10 / 470 |
| retracts | 14 | 14 | 14 |
| material left at each pocket corner (mm) | 1.27 | 0.03 | 0.00 (one 0.06) |
| material left at each notch corner (mm) | 1.24 | 0.00 | 0.00 |
| relief past the walls, each pocket corner: area a level / depth into the wall | - | 4.58 mm2 / 0.88 mm | 13.84 mm2 / 3.00 mm |
| relief volume, each pocket corner (6 mm deep) | 0 | 27.5 mm3 | 83.0 mm3 |
| relief past the walls, each notch corner: area a level / depth | - | 4.73 mm2 / 0.88 mm | 13.84 mm2 / 3.00 mm |
| relief volume, each notch corner (9.5 mm deep) | 0 | 44.9 mm3 | 131.4 mm3 |
| relief, all six corners | 0 | 200 mm3 | 595 mm3 |
| block-sim gouge (611c08e) | 0 | 0 | 0 |
| block-sim corner relief cells, reported apart (611c08e) | - | 174 (max 9.5 mm below the model) | 481 (max 9.5 mm) |
| NC check issues | 0 | 0 | 0 |

The relief rows come from `tools/relief49.py`. It sweeps the tool at every Z level of each program
against the part's section there. A relief is the cut inside the model's section near a corner,
ignoring grid noise under 0.05 mm. Its depth is the deepest point's distance from the nearest wall.
The relief is the same at every level, so the volume is the area at one level times the feature's
depth.

## Files

- `corner_closeup.png`: top-view close-ups of a pocket corner (25,15) at the floor and a notch
  corner (62,48) at the bottom level, for all three versions.
- `<setup>_paths.png`: toolpaths, at the same view and scale.
- `metrics.json`: all numbers, with the relief per corner and level.

## Caveats

- At 611c08e the block simulation reports the reliefs apart from gouges. The CLI run now prints
  "gouge check ... deepest 0.0000 mm below the part" for all three, then for the dogbone "corner
  relief, as requested: 174 cells, max 9.500 mm below the part (not counted as gouges)" and for the
  T-bone the same with 481 cells. At 7f50c56 these were GOUGE lines. The NC programs are
  byte-identical at both commits, so only the report changed. The plan's own 2.5D gouge check leaves
  the reliefs out too.
- The build session's README gives 3:47 / 3:53 for the reliefs and 0.88 / 3.00 mm into the walls;
  my measurements agree.
- Not checked on the machine: whether a 30 x 20 tenon really seats needs a cut part.

## App screenshots

I took these in the real app on the item's branch server, in headless Chromium under the PC lock, with the camera left where the project opens it, so every shot of a project shares one view. For each program:
- `<program>_app.png`: that program's operations alone, the others hidden
- `<program>_lastop_app.png`: its last operation alone, where the program has more than one
- `<program>_left.png`: the app's Material left view for that program alone, resimulated

In `app/`, project `corner_before_after.marcam`:
- after: `app/after_app.png`, `app/after_lastop_app.png`, `app/after_left.png`
- before: `app/before_app.png`, `app/before_lastop_app.png`, `app/before_left.png`
- tbone: `app/tbone_app.png`, `app/tbone_lastop_app.png`, `app/tbone_left.png`
