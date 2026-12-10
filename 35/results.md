# Survey item 35: stock and setup suggestions (`marcam suggest`)

Branch `feature/survey-35-suggest` (78cec09), CLI only. Part `suggest.scad`: a 50 x 30 x 12 block with a
top pocket, a bottom recess and a hole along X, drawn standing on its side and turned 30 deg.
Project `tests/fixtures/suggest/suggest_before_after.marcam`:
- before: "3D rough from the top", part as drawn (block 55 x 40 x 40, a 6 x 32 flat)
- after: "3D rough from the top", part laid flat as suggested (block 55 x 35 x 15, a 6 x 17 flat)

## What changed and why it matters

`marcam suggest` now proposes the stock and the setups. For this part it lays it flat: block 55 x
35 x 15 (1.6x the part's box) and setups from +Z, -Z and -X reaching 60.6%, 88.1% and 100% of
the part. Taken as drawn, the part stands 30 mm tall in a 55 x 40 x 40 block (88,000 mm3), and
the first roughing takes 1 h 01 min with a long 32 mm flat. Laid flat, the block is a third of
the volume (28,875 mm3), and the same roughing takes 10:04 with a 17 mm flat. That is 6x quicker,
with a stiffer tool. 0 NC issues, no gouge.

## Metrics (Makera Z1 post)

| | before | after |
| --- | --- | --- |
| program time (engine estimate) | 1:01:00 | 10:04 |
| cutting / plunge-feed descents / rapids | 59:22 / 0:00 / 0:16 | 8:47 / 0:06 / 0:07 |
| path length: cutting / descents / rapids (mm) | 57,559 / 0 / 898 | 7,817 / 18 / 369 |
| lifts after cutting / rapid climbs to the safe height | 11 / 12 | 7 / 8 |
| left3d max / mean left (mm, 0.1 mm cells) | 1.000 / 1.0000 | 9.997 / 1.5625 |
| left3d over 0.05 / 0.1 / 0.2 / 0.5 mm (count) | 59,996 / 59,996 / 59,996 / 59,996 | 150,000 / 150,000 / 150,000 / 150,000 |
| left3d deepest gouge (mm) | 0.0000 | 0.0000 |
| NC check issues (marcam run) | 0 | 0 |
| block (mm, mm3) | 55 x 40 x 40, 88,000 | 55 x 35 x 15, 28,875 |
| tool | 6 x 32 flat | 6 x 17 flat |

## Files

`before_paths.png`, `after_paths.png` (same view and scale), `metrics.json`. CLI only, so no app
shots.

## Caveats

- left3d is not comparable across the two: different blocks, and each is only the first setup's
  roughing (the rest comes from the other setups).
- The after warns that the roughing leaves stock below the vise jaws' top. The part's bottom is
  the second setup's job.
