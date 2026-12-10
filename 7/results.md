# Survey item 7: pieces cut in a short tour (`order: tour`)

Branch `feature/survey-7-order` (f9039c4), served on :8069. Part `studded_bar.scad`: a 12 mm bar with
6 rings of 8 square bosses (3 x 3 x 1.5 mm); 48 x 4 short top edges to deburr. Project
`tests/fixtures/studded_bar/order_before_after.marcam`, rotary, 16 mm stock, 90 deg V-bit:
- before_deburr: "Deburr the bosses - order found (before)" (`order = "nearest"`)
- after_deburr: "Deburr the bosses - tour (after)" (`order = "tour"`)

## What changed and why it matters

The cuts are identical (same 325 mm of chamfer, same descents, same 144 lifts); only the order
changes. The old order hopped to and fro along and round the bar; the tour (nearest next, then
Or-opt moves, runs reversed where shorter) cuts rapid travel from 2,114 to 1,176 mm and rapid
time from 5:55 to 1:04, so the program runs in less than half the time (9:05 to 4:14). The
material left is identical (left3d point counts equal to the point), 0 NC issues.

## Metrics (Makera Z1 post)

| | before_deburr | after_deburr |
| --- | --- | --- |
| program time (engine estimate) | 9:05 | 4:14 |
| cutting / plunge-feed descents / rapids | 1:06 / 1:01 / 5:55 | 1:06 / 1:01 / 1:04 |
| path length: cutting / descents / rapids (mm) | 325 / 101 / 2,114 | 325 / 101 / 1,176 |
| retracts | 144 | 144 |
| A travel, feed moves (deg) / reversals | 283 / 53 | 283 / 96 |
| left3d points over 0.05 mm / undercut points (max) | 233,134 / 80 (1.61 mm) | 233,134 / 80 (1.61 mm) |
| gouge (CLI run) | 0 | 0 |
| NC check issues (marcam run, job limits) | 0 | 0 |

## Caveats

- left3d's "undercut" (80 points, 1.61 mm) is the chamfer itself: a deburr cuts below the part's
  sharp edge by design. Identical in both.
- Bare `marcam verify` with its default 60 mm/min plunge limit flags the V-bit's 100 mm/min
  plunges (144 lines) in both; `marcam run` with the job's limits reports 0. The plunge used for
  the descent class here is the program's own (100).
- Both warn that 230 mm of edges are left where the shank/holder would come within 1 mm of the
  fresh 16 mm stock (unchanged by this item).
- A reversals rise (53 to 96) as the tour reverses runs; A travel is the same.

## App screenshots

I took these in the real app on the item's branch server, in headless Chromium under the PC lock, with the camera left where the project opens it so that every shot of the item shares one view. For each program there are two shots in `app/`:
- `app/after_deburr_app.png` / `app/after_deburr_left.png`
- `app/before_deburr_app.png` / `app/before_deburr_left.png`

`<program>_app.png` shows that program's operations alone, with the others hidden. `<program>_left.png` shows the app's Material left view for that program, resimulated on its own.
