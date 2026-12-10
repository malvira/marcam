# Survey item 37: spiral, radial and morphed-spiral finishing

Branch `feature/survey-37-spiral` (a18c232), served on :8085. Part `round_finish.scad`: a dome 32 mm across
and 8 high on a 50 x 50 plate. A 3.175 ball over the same 36 x 36 range in all, 0.3 mm apart
unless said. Project `tests/fixtures/round_finish/round_finish_before_after.marcam`:
- before: "3D finish, rows (as it was)"; rowsfine: "3D finish, rows 0.15 apart (as fine as radial)"
- spiral / radial / morph: "3D finish, spiral | radial | morph (new)"

## What changed and why it matters

A round part finished in straight rows has each row climb up and run back down the dome, and
those descents are slowed toward the plunge feed (6:09 of the before's 11:39). The spiral circles
the dome at a near-constant height, so it hardly descends at all (1 mm of descents). It gives the
same finish as the rows (mean left 0.0030 vs 0.0024 mm, most 0.0199 vs 0.0182, branch test) in
4:30, 2.6x quicker. Morph covers the whole range, including the plate's corners, which the spiral
leaves. Its finish is better than the rows' (mean 0.0012, most 0.0103) and it is quicker (9:28).
Radial is the finest at 0.3 apart (most 0.0043), but its spokes crowd at the middle and run
straight down the dome. At 36:01, rows 0.15 apart reach the same finish in 22:01, so radial does
not win here. All 0 NC issues.

## Metrics (Makera Z1 post)

| | before | spiral | morph | radial | rowsfine |
| --- | --- | --- | --- | --- | --- |
| program time (engine estimate) | 11:39 | 4:30 | 9:28 | 36:01 | 22:01 |
| cutting / plunge-feed descents / rapids | 4:27 / 6:09 / 0:00 | 3:26 / 0:01 / 0:00 | 6:39 / 1:45 / 0:00 | 11:32 / 23:25 / 0:00 | 8:50 / 12:08 / 0:00 |
| path length: cutting / descents / rapids (mm) | 4,184 / 564 / 32 | 3,393 / 1 / 57 | 6,266 / 179 / 57 | 9,928 / 2,091 / 58 | 8,296 / 1,118 / 32 |
| lifts after cutting / rapid climbs to the safe height | 1 / 2 | 1 / 2 | 1 / 2 | 1 / 2 | 1 / 2 |
| left3d max / mean left (mm, 0.1 mm cells) | 8.000 / 3.1295 | 8.000 / 4.2337 | 8.000 / 3.1292 | 8.000 / 3.1301 | 8.000 / 3.1280 |
| left3d over 0.05 / 0.1 / 0.2 / 0.5 mm (count) | 121,906 / 116,156 / 109,202 / 102,816 | 154,198 / 149,470 / 142,784 / 136,502 | 121,826 / 116,134 / 109,305 / 102,716 | 121,300 / 116,020 / 108,952 / 102,842 | 121,456 / 115,724 / 108,974 / 102,696 |
| left3d deepest gouge (mm) | 0.0050 | 0.0051 | 0.0049 | 0.0047 | 0.0051 |
| NC check issues (marcam run) | 0 | 0 | 0 | 0 | 0 |
| left on the dome, mean / most (branch test, 0.05 mm cells) | 0.0024 / 0.0182 | 0.0030 / 0.0199 | 0.0012 / 0.0103 | 0.0005 / 0.0043 | 0.0004 / 0.0047 |

## Files

`before_paths.png`, `spiral_paths.png`, `morph_paths.png`, `radial_paths.png`, `rowsfine_paths.png`
(same view and scale), `metrics.json`.

## Caveats

- Each finish runs alone on the raw block, so left3d's max (8 mm) and counts are mostly uncut
  block. The spiral's extra 32,000 cells over 0.05 mm are the plate's corners, which it leaves to
  another op by design. The dome numbers are the branch test's.
- Rows at other stepovers (branch test): 0.2: 16:50, 0.0082 mm; 0.12: 27:12, 0.0030; 0.1: 32:22, 0.0025.

## App screenshots

I took these in the real app on the item's branch server, in headless Chromium under the PC lock, with the camera left where the project opens it, so every shot of a project shares one view. For each program:
- `<program>_app.png`: that program's operations alone, the others hidden
- `<program>_lastop_app.png`: its last operation alone, where the program has more than one
- `<program>_left.png`: the app's Material left view for that program alone, resimulated

In `app/`, project `round_finish_before_after.marcam`:
- before: `app/before_app.png`, `app/before_left.png`
- morph: `app/morph_app.png`, `app/morph_left.png`
- radial: `app/radial_app.png`, `app/radial_left.png`
- rowsfine: `app/rowsfine_app.png`, `app/rowsfine_left.png`
- spiral: `app/spiral_app.png`, `app/spiral_left.png`
