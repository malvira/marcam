# Survey item 17: rotary pocket seam on the part (`seam = "part"`)

Superseded: this is the first measurement, at e1cdbfc. See `17/results.md` for e9910fe.

Branch `feature/survey-17-rotary-rough` at e1cdbfc, using the branch's own release build. The
project is `tests/fixtures/rotary_seam/seam_before_after.marcam`: a bar 20 mm across with four
pockets round it, separated by 2 mm ribs. Pockets are centred at A 0, 90, 180 and 270 and the ribs
at A 45, 135, 225 and 315. It is cut with a 3.175 flat, step 1 mm, stepover 0.3. My regenerated
programs are byte-identical to the build session's.

## What changed

In a rotary pocket, each unrolled level used to join at the range's start, A 0. On this part that
is the middle of a pocket, so the A 0 pocket was cut as two halves:
- A 2.5 to 27.8
- A 333.5 to 356.2

Each half needed its own entry. With `seam = "part"` the join moves to where the part stands
highest, which is on a rib. The A 0 pocket is then cut in one piece (A -27.6 to 28.0).

The program gets quicker, from 7:44 to 6:35, and does less work:
- entries/lifts: 19 to 14
- rapids: 1:47 to 1:04
- A reversals: 721 to 637

The price is a little more material left on the pocket walls either side of one rib.

## Where the extra material is (location and max)

`left_map.png` unrolls the stock-surface left map from the engine's `left3d::stock_surface`: X
against the A that brings the spot under the tool. Its third panel shows after minus before.

The extra material is on both walls of the rib at A 135, over the whole pocket length (X -27 to
-13), at radius 7.5 to 10:
- A 90 pocket's far wall: A 120 to 130
- A 180 pocket's near wall: A 145 to 150
- the A 90 pocket's near wall by A 58 adds a little

Near the A 135 rib (A 105 to 165):

| | before | after |
| --- | --- | --- |
| stock-surface points over 0.5 mm | 4,977 | 10,372 |
| mean of the points over 0.2 mm | 0.44 mm | 0.53 mm |
| max | 1.09 mm | 1.22 mm |

The extra is typically +0.5 to 0.8 mm on those walls. A smaller part of it is offset elsewhere: the
walls by A 315, where the old seam split the A 0 pocket, go from 13,590 to 11,020 points over
0.5 mm.

Over the whole pocket the stock-surface points over 0.5 mm go from 44,710 to 48,089 (+8 %). The
part-point count from `left3d` goes from 23,743 to 26,657 (of 373k).

The overall maximum does not move. left3d gives 1.20 mm before and after, at the pockets' end
corners (X -13.2 / -26.8, beside the ribs), which the flat cannot reach in either program.

## Metrics (Makera Z1 post, engine estimate)

| | before | after |
| --- | --- | --- |
| program time (engine estimate) | 7:44 | 6:35 |
| cutting / plunge-feed descents / rapids | 4:47 / 0:07 / 1:47 | 4:23 / 0:05 / 1:04 |
| path length: cutting / descents / rapids (mm) | 2,983 / 10 / 532 | 2,705 / 7 / 429 |
| lifts after cutting / rapid climbs to the safe height | 19 / 20 | 14 / 15 |
| straight plunges into material (engine warning) | 3 | 2 |
| A travel (deg) / reversals | 12,435 / 721 | 11,863 / 637 |
| left3d max left (mm) | 1.200 | 1.200 |
| left3d over 0.05 / 0.1 / 0.2 / 0.5 mm (points) | 55,663 / 54,083 / 49,853 / 23,743 | 56,645 / 55,458 / 52,513 / 26,657 |
| left3d unreachable points (max) | 54,370 (1.30) | 54,461 (1.20) |
| gouge check (marcam run) | 0.0010 mm | 0.0006 mm |
| NC check issues | 0 | 0 |

Plots, at the same view and scale: `before_paths.png` / `after_paths.png` (toolpaths) and
`before_axes.png` / `after_axes.png` (A along the program). `left_map.png` shows the left map.

## Caveats

- This is roughing. Left material of 0.5 to 0.8 mm on the A 135 rib's walls is for the finish to
  take, but it is a heavier load there than on the other walls.
- The engine says "feeds reach F6548" in both programs (the Z1 caps at 4000). That is not caused by
  this change.
- I read the seam's rib as A 135 from the left map. The NC runs don't cross a rib, so the program
  doesn't show it directly.
- Not checked on the machine. No app screenshots yet: the PC lock queue is still busy.
