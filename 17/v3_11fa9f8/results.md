# Survey item 17: rotary pocket seam on the part (`seam = "part"`), at 11fa9f8

Branch `feature/survey-17-rotary-rough` at 11fa9f8, with main v4.8.8 merged, served on :8096
(v4.8.8-4-g11fa9f8). I built the CLI and my stock-surface map tool (`tools/leftmap17c`) from a
clean `git archive` of 11fa9f8. Both before and after are recomputed with that build, since
left3d changed on main; don't compare these figures with the older tables.

The earlier packages are kept:
- `v2_e9910fe/` and `wide/v1_e9910fe/`, at e9910fe
- `v1_e1cdbfc/`, at e1cdbfc

## First: v4.8.8 leaves the groove floor 1 mm high (a regression on main)

The groove runs from the stock's R10 to a floor at R7 (`seam.scad`), with `step_down` 1. Its
depth is exactly 3 steps. Cutting moves per level (Z = radius, modal), in the before program:

| build | levels cut | before program |
| --- | --- | --- |
| b26e105 (main just before 780f2a3) | R9 1,205, R8 1,089, **R7 813** | 3,549 lines, 7:44 |
| **v4.8.8 = 780f2a3** (on :8000 now) | R9 1,205, R8 1,089, **none at R7** | 2,682 lines, 5:45 |
| 11fa9f8 (this branch) | R9, R8, **none at R7**, in before and after | |

The only moves at the floor are single X strokes at Z6.999: 3 in before, the after's wall
passes. The stock-surface map agrees: in the groove the stock surface sits at R8, and where
r < 8.2 the left has a median of **1.000 mm** (95th percentile 1.012). At e9910fe it was 0.004 /
0.57. `left_map.png` shows the floors at 1.0 mm (green), except the X strokes at the floor (dark).

780f2a3 ("No extra pass when the stock sits a hair over whole step-downs") makes the rotary loops
stop a level near the floor, "the floor taking its place". Here the R7 level is stopped but the
floor isn't added. So the build's "levels 9, 8, 6.999 (no sliver)" is the floor pass gone, not a
sliver removed. Its times and lines below are programs that stop 1 mm above the floor. I reported
this to the coordinator for main's owner. I haven't changed anything.

## The rerun (matches the build's numbers)

| | 2 mm ribs, before | 2 mm ribs, after | 5 mm ribs, before | 5 mm ribs, after |
| --- | --- | --- | --- | --- |
| program | 2,682 lines, 5:45 | 2,430 lines, 5:43 | 1,958 lines, 4:38 | 1,841 lines, 4:42 |
| cutting / descents / rapids | 3:25 / 0:07 / 1:10 | 3:03 / 0:17 / 1:20 | 2:18 / 0:05 / 1:11 | 2:18 / 0:13 / 1:08 |
| lifts / A travel / reversals | 14 / 8,910° / 472 | 18 / 7,846° / 390 | 13 / 5,724° / 429 | 16 / 5,757° / 341 |
| left3d over 0.05/0.1/0.2/0.5 mm | 103,669/98,781/91,758/63,956 | 101,600/96,014/88,072/60,781 | 80,143/77,939/73,585/51,922 | 79,159/76,929/71,536/49,996 |
| left3d max (mm) | 1.200 | 1.200 | 1.300 | 1.300 |
| NC issues / gouge (run) | 0 / 0.0010 | 0 / 0.0010 | 0 / 0.0009 | 0 / 0.0009 |

The engine warns "feeds reach F5730" (the Z1 caps at 4000) and of 2-4 straight plunges, in all
four programs.

## Is the band beside the ribs gone?

The floor's 1 mm swamps a whole-groove count. So I count stock-surface points over 0.5 mm on the
**walls only** (r > 8.1), ±30° about each rib, X -28.5 to -11.5. Before / after:

| rib | 2 mm ribs | 5 mm ribs |
| --- | --- | --- |
| A 45 | 5,064 / 6,508 (+29 %) | 8,331 / 6,734 (-19 %) |
| **A 135** (the v1 seam's rib) | **3,910 / 4,227 (+8 %)** | 6,763 / 6,138 (-9 %) |
| A 225 | 9,231 / 9,013 (-2 %) | 11,351 / 8,694 (-23 %) |
| A 315 | 10,261 / 10,768 (+5 %) | 6,121 / 8,823 (+44 %) |
| walls, whole groove | 35,256 / 36,783 | 38,869 / 37,022 |

**2 mm ribs:** the band along the A 135 rib is gone.
- That rib is at **+8 %**, against +108 % at e1cdbfc and +17 % at e9910fe. Its max, 1.03 mm, is
  under before's 1.09.
- In the difference panel, its walls show only the light ±0.2-0.4 shuffle that every wall shows.
- The walls overall are at +4 %: A 45 has 1,444 more points, and A 225 has fewer.
- The after has one new red stroke, +0.8 mm, at A ≈ 173, X -25 to -15. It is next to its new
  floor stroke at A ≈ 200, so it sits on the uncut floor, not beside a rib.

**5 mm ribs:** the walls are at -5 % overall.
- A 315 gains 44 %, as it did at e9910fe; the material moves between ribs.
- A 45, 135 and 225 lose 12-23 %.

## Caveats

- **The floor:** every count here is on programs that leave the floor 1 mm high (above). Once
  main restores the floor level, the wall counts should stand: the floor pass cuts at R7 with the
  tool's end. Both whole-groove counts and the program times will change.
- **The map:** the ±30° rib bands overlap the pockets' walls on both sides of each rib. Per band,
  not per wall.
- This is roughing, and it hasn't been checked on the machine.

## Files

- `left_map.png` and `wide/left_map.png`: stock-surface maps, before, after, and after minus
  before.
- `before_paths.png` / `after_paths.png` / `*_axes.png` (and the same in `wide/`).
- `metrics.json`.
- `app/` and `wide/app/`: when the capture has run.

## App screenshots

I took these in the real app on the item's branch server, in headless Chromium under the PC lock, with the camera left where the project opens it, so every shot of a project shares one view. For each program:
- `<program>_app.png`: that program's operations alone, the others hidden
- `<program>_lastop_app.png`: its last operation alone, where the program has more than one
- `<program>_left.png`: the app's Material left view for that program alone, resimulated

In `app/`, project `seam_before_after.marcam`:
- after: `app/after_app.png`, `app/after_left.png`
- before: `app/before_app.png`, `app/before_left.png`
