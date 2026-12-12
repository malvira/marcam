# Survey item 17: rotary pocket seam on the part (`seam = "part"`), at 2309201

Branch `feature/survey-17-rotary-rough` rebased on main v4.8.9 (the floor fix), at 2309201, served on
:8096 (v4.8.9-5-g2309201). I built the CLI and my stock-surface map tool from a clean `git archive`
of 2309201, and recomputed before and after with it. Earlier packages are kept:
- `v3_11fa9f8/` and `wide/v2_11fa9f8/` (v4.8.8's uncut floor)
- `v2_e9910fe/` and `wide/v1_e9910fe/`
- `v1_e1cdbfc/`

## The floor is cut again

Cutting moves per level (Z = radius from the A axis), all four programs. The groove floor is R7:

| program | R9 | R8 | **R7** |
| --- | --- | --- | --- |
| 2 mm ribs, before | 1,205 | 1,089 | **813** |
| 2 mm ribs, after | 1,141 | 948 | **818** |
| 5 mm ribs, before | 939 | 669 | **677** |
| 5 mm ribs, after | 863 | 655 | **533** |

At 11fa9f8 (v4.8.8) none of the four had an R7 level. On the stock-surface map, the floor itself
(r < 7.2) now has a mean of 0.023 mm left with the 2 mm ribs, and 0.033-0.035 with the 5 mm ribs,
95th percentile 0.13-0.15. Before the fix it was 1.0 mm. Near the floor (r < 8.2, wall foot
included) the mean is 0.169 / 0.159 mm (2 mm ribs, before / after) and 0.256 / 0.264 (5 mm), close
to the build's 0.165 / 0.155 and 0.253 / 0.261. The small difference is my map's cut-off radius.

## Metrics (Makera Z1 post, engine estimate)

| | 2 mm, before | 2 mm, after | 5 mm, before | 5 mm, after |
| --- | --- | --- | --- | --- |
| program | 3,533 lines, 7:18 | 3,272 lines, 7:05 | 2,677 lines, 5:45 | 2,402 lines, 5:50 |
| cutting / descents / rapids | 4:45 / 0:00 / 1:30 | 4:26 / 0:10 / 1:26 | 3:17 / 0:00 / 1:24 | 3:11 / 0:10 / 1:26 |
| lifts / A travel / reversals | 16 / 12,435° / 721 | 18 / 11,938° / 590 | 16 / 8,351° / 724 | 18 / 8,080° / 520 |
| left3d over 0.05/0.1/0.2/0.5 mm | 55,730/54,150/49,920/23,810 | 55,072/53,506/49,411/24,787 | 58,616/56,197/51,825/29,696 | 57,369/54,582/49,592/27,640 |
| left3d max (mm) | 1.200 | 1.200 | 1.300 | 1.300 |
| NC issues / gouge (run) | 0 / 0.0000 | 0 / 0.0000 | 0 / 0.0000 | 0 / 0.0000 |

All match the build's figures.

## Stock-surface left, whole groove and beside the ribs

`left_map.png` (2 mm ribs) and `wide/left_map.png` (5 mm ribs): the groove unrolled, before, after,
and after minus before. Points over 0.5 mm, before / after:

| | 2 mm ribs | 5 mm ribs |
| --- | --- | --- |
| whole groove (floor included) | 44,805 / 44,462 | 51,866 / 50,774 |
| whole groove, over 0.2 mm | 89,890 / 88,795 | 85,825 / 84,594 |
| walls only (r > 8.1) | 33,249 / 34,306 | 37,722 / 35,620 |
| rib A 45, ±30° (all / walls) | 8,469 / 7,152 (-16 %) / 4,937 / 5,780 (+17 %) | 11,952 / 10,680 (-11 %) / 8,340 / 6,734 (-19 %) |
| **rib A 135** (all / walls) | **4,995 / 5,846 (+17 %)** / 3,802 / 4,157 (+9 %) | 9,566 / 8,852 (-7 %) / 6,764 / 6,132 (-9 %) |
| rib A 225 (all / walls) | 9,915 / 9,636 (-3 %) / 8,499 / 8,070 (-5 %) | 14,607 / 11,664 (-20 %) / 11,345 / 8,689 (-23 %) |
| rib A 315 (all / walls) | 13,559 / 13,456 (-1 %) / 10,127 / 10,369 (+2 %) | 8,594 / 12,393 (+44 %) / 6,121 / 8,819 (+44 %) |

**2 mm ribs: the band beside the A 135 rib is gone.**
- With the floor cut, the floors are clean (dark) in both programs. Only the walls and the pockets'
  ends carry material, about 1 mm at most, as roughing leaves it.
- The whole groove is slightly better after (44,462 against 44,805 points over 0.5 mm).
- The A 135 rib's band is +17 % on all points, +9 % on walls only. That is against +108 % at
  e1cdbfc, and its max (1.03 mm) is under before's 1.09.
- In the difference panel every wall shows short red and blue strokes, about equal. That is the
  scallops falling in other places, not a band along one rib.
- Along the pockets' ends (X ≈ -27.5) some red strokes appear at A 85-110 and 150-190 and blue at
  A 10-40 and 250-275. They come from the same reshuffle.

**5 mm ribs:** after leaves less overall (50,774 against 51,866). The material moves to the A 315
rib (+44 %), as at the earlier commits; the other three are 9-20 % lower.

## Caveats

- The ±30° rib bands overlap the pockets' walls on both sides of each rib. Per band, not per wall.
- This is roughing, and it hasn't been checked on the machine.
- The engine warns "feeds reach F5730" (the Z1 caps at 4000) and of straight plunges in all four.

## Files

- `left_map.png`, `wide/left_map.png`
- `before_paths.png` / `after_paths.png`, `*_axes.png` (and in `wide/`)
- `metrics.json`
- `app/`, `wide/app/`: app screenshots, framed on the part

## App screenshots

I took these in the real app on the item's branch server, in headless Chromium under the PC lock, with the camera left where the project opens it, so every shot of a project shares one view. For each program:
- `<program>_app.png`: that program's operations alone, the others hidden
- `<program>_lastop_app.png`: its last operation alone, where the program has more than one
- `<program>_left.png`: the app's Material left view for that program alone, resimulated

In `app/`, project `seam_before_after.marcam`:
- after: `app/after_app.png`, `app/after_left.png`
- before: `app/before_app.png`, `app/before_left.png`
