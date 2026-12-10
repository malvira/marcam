# Survey item 21: steep/shallow split (raster up to a slope, waterline from it)

Branch `feature/survey-21-steep` (858bc12), served on :8075. Two parts, each roughed the same (3.175 flat,
adaptive, 0.2 left), then finished with a 3.175 ball:
- dome (`steep.scad`, sides steepening to 53 deg), `tests/fixtures/steep/steep_before_after.marcam`
- mould core (`steep_core.scad`: 30 mm core, walls 82 deg and 8 mm high, a shallow domed top),
  `tests/fixtures/steep/steep_core_before_after.marcam`

Setups in each: before "3D finish, everywhere (as it was)"; tight (equal-quality before) "3D finish,
everywhere, scallop 0.0045 / 0.0015"; after "3D finish, up to 33 deg (new)" + "Waterline, from 27 deg (new)".

## What changed and why it matters

Parallel rows are fine on shallow ground but leave wide scallops on steep walls, where each row
steps a long way down. The split runs the rows only up to 33 deg and a waterline on everything
steeper than 27 deg. On the dome (walls only to 53 deg) this does not pay. The split halves what
is left on the steep sides (0.030 to 0.015 mm), but it costs 8 min more (31:24 to 39:48). Simply
tightening the rows gets the same finish (0.014 mm) in 34:28, 5 min less than the split. On the
mould core (82 deg walls) the split wins: it matches the tight rows' finish (0.085 vs 0.091 mm
most left, branch test) in 45:42 instead of 59:39, 14 min quicker, for 3.5 min more than the
coarse rows. In both parts the raster barely shortens, because a row's shallow pieces are linked
down the walls on the surface. The split's waterline lifts between levels: 412 climbs to the safe
height on the dome and 59 on the core, against 4. 0 NC issues.

## Dome (Makera Z1 post, whole setup)

| | before | tight | after |
| --- | --- | --- | --- |
| program time (engine estimate) | 31:24 | 34:28 | 39:48 |
| cutting / plunge-feed descents / rapids | 26:20 / 2:55 / 0:03 | 28:22 / 3:57 / 0:03 | 30:13 / 3:26 / 4:03 |
| path length: cutting / descents / rapids (mm) | 23,549 / 442 / 145 | 25,936 / 591 / 145 | 25,912 / 349 / 9,020 |
| lifts after cutting / rapid climbs to the safe height | 3 / 4 | 3 / 4 | 412 / 413 |
| left3d max / mean left (mm, 0.1 mm cells) | 2.633 / 0.5296 | 2.633 / 0.5279 | 2.633 / 0.5288 |
| left3d over 0.05 / 0.1 / 0.2 / 0.5 mm (count) | 74,366 / 68,234 / 60,598 / 53,142 | 73,948 / 67,926 / 60,484 / 53,016 | 74,138 / 68,082 / 60,506 / 53,142 |
| left3d deepest gouge (mm) | 0.0050 | 0.0054 | 0.0078 |
| NC check issues (marcam run) | 0 | 0 | 0 |
| most left on the steep sides (branch test, 0.05 mm cells) | 0.0296 | 0.0140 | 0.0150 |
| raster / waterline time (build README) | 7:39 / - | 10:43 / - | 7:35 / 8:28 |

## Mould core (Makera Z1 post, whole setup; G-code regenerated with the branch build)

| | core_before | core_tight | core_after |
| --- | --- | --- | --- |
| program time (engine estimate) | 42:16 | 59:39 | 45:42 |
| cutting / plunge-feed descents / rapids | 32:54 / 7:12 / 0:04 | 39:09 / 18:20 / 0:04 | 35:32 / 7:28 / 0:35 |
| path length: cutting / descents / rapids (mm) | 29,087 / 727 / 217 | 37,640 / 1,845 / 217 | 32,895 / 750 / 1,297 |
| lifts after cutting / rapid climbs to the safe height | 4 / 5 | 4 / 5 | 59 / 60 |
| left3d max / mean left (mm, 0.1 mm cells) | 2.150 / 0.4683 | 2.150 / 0.4574 | 2.150 / 0.4557 |
| left3d over 0.05 / 0.1 / 0.2 / 0.5 mm (count) | 86,322 / 80,256 / 72,124 / 59,962 | 84,418 / 77,246 / 70,398 / 56,856 | 80,842 / 75,938 / 68,688 / 57,086 |
| left3d deepest gouge (mm) | 0.0134 | 0.0344 | 0.1499 |
| NC check issues (marcam run) | 0 | 0 | 0 |
| most left on walls and top, across the surface (branch test) | 0.214 | 0.091 | 0.085 |
| deepest gouge across the surface (branch test) / CLI run check (vertical, 0.208 mm cells) | 0.006 / 0.005 | 0.009 / 0.016 | 0.023 / 0.061 (flagged) |

## Files

Dome: `before_paths.png`, `tight_paths.png`, `after_paths.png`. Core: `core_before_paths.png`,
`core_tight_paths.png`, `core_after_paths.png` (each part's three at the same view and scale).
`metrics.json` has both.

## Caveats

- **Core gouge:** the CLI run flags the after at 0.061 mm, and the CLI run exits 1. left3d at 0.1
  mm cells reads 0.150 mm, against 0.013 / 0.034 for before / tight. These are vertical depths at
  the top's rounded corners over an 82 deg wall, where 0.061 mm down is about 0.008 mm across the
  surface. The build session found the same 0.061 with the old parallel finish alone at a 0.004
  scallop. It has been reported as a possible issue in the check, or in finishing convex corners
  of steep walls. Not resolved here.
- survey-work/21/core/out was empty, so I regenerated the core's G-code with the branch build
  (04:15). Its times match the build README exactly.
- The left map's whole-part counts are dominated by the roughing steps (the same in all), so
  they show only small differences. The finish numbers are the branch test's.

## App screenshots

I took these in the real app on the item's branch server, in headless Chromium under the PC lock, with the camera left where the project opens it, so every shot of a project shares one view. For each program:
- `<program>_app.png`: that program's operations alone, the others hidden
- `<program>_lastop_app.png`: its last operation alone, where the program has more than one
- `<program>_left.png`: the app's Material left view for that program alone, resimulated

In `app/`, project `steep_before_after.marcam`:
- after: `app/after_app.png`, `app/after_lastop_app.png`, `app/after_left.png`
- before: `app/before_app.png`, `app/before_lastop_app.png`, `app/before_left.png`
- tight: `app/tight_app.png`, `app/tight_lastop_app.png`, `app/tight_left.png`

In `app_1/`, project `steep_core_before_after.marcam`:
- after: `app_1/after_app.png`, `app_1/after_lastop_app.png`, `app_1/after_left.png`
- before: `app_1/before_app.png`, `app_1/before_lastop_app.png`, `app_1/before_left.png`
- tight: `app_1/tight_app.png`, `app_1/tight_lastop_app.png`, `app_1/tight_left.png`
