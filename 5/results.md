# Survey item 5: flowline passes laid on the picked faces (`passes: morph | geodesic`)

Branch `feature/survey-5-field` (c21d766, on top of item 3's smooth lean), served on :8068. Part
`twisted_blades.scad` on the rotary chuck, 2 mm ball, one blade side picked (`blade_side.pick`).
Project `tests/fixtures/twisted_blades/field_passes_before_after.marcam`, one setup, three programs:
- before_angle: "Flowline on the picked blade side - passes by angle (before)"
- after_morph: "... morph passes, smooth lean (after)"
- after_geodesic: "... geodesic rings, smooth lean (after)"

## What changed and why it matters

Before, passes on a picked face were laid by angle around the bar and clipped to where the tool
rests on the pick, so they started and stopped all over the face (18 lifts, 475 mm of rapids).
Morph lays the passes on the face itself as level curves of a smooth field between its two sides,
so they run edge to edge without lifting: 1 retract instead of 18, rapids 475 to 100 mm, A travel
halved (1,645 to 831 deg), Y travel down by two thirds, and 10% less time (2:45 to 2:28).
Geodesic rings are quicker still (2:12, A travel 643 deg). Both leave less: the engine's 3D left
map has about 3,000 fewer points over 0.05 mm (128,472 to 125,456 morph / 124,937 geodesic), and
the branch test reports worst left 0.31 to 0.21 mm on the side. No gouge, 0 NC issues.

## Metrics (Makera Z1 post; each program alone)

| | before_angle | after_morph | after_geodesic |
| --- | --- | --- | --- |
| program time (engine estimate) | 2:45 | 2:28 | 2:12 |
| cutting / plunge-feed descents / rapids | 1:14 / 0:12 / 0:16 | 1:10 / 0:09 / 0:06 | 0:50 / 0:10 / 0:09 |
| tool-tip path in the part's frame: cutting / descents / rapids (mm) | 320 / 9 / 475 | 361 / 8 / 100 | 316 / 9 / 184 |
| retracts | 18 | 1 | 5 |
| A travel, feed moves (deg) / reversals | 1,645 / 70 | 831 / 126 | 643 / 78 |
| Y travel, feed moves (mm) | 149 | 55 | 31 |
| left3d points over 0.05 / 0.1 / 0.2 / 0.5 mm (program alone, from the bar) | 128,472 / 127,239 / 121,289 / 103,923 | 125,456 / 123,871 / 117,875 / 100,993 | 124,937 / 123,511 / 117,591 / 100,703 |
| left3d: corner points the ball cannot reach | 990 | 882 | 839 |
| worst left on the side (branch commit 139b795, engine test) | 0.31 mm | 0.21 mm | - |
| gouge (CLI run / left3d undercut) | 0 / 0 | 0 / 0 | 0 / 0 |
| NC check issues | 0 | 0 | 0 |

## Files

`<program>_paths.png` (same view and scale), `<program>_axes.png` (A and Y along the program),
`*_app.png` / `*_left.png` when the app capture lands, `metrics.json`.

## Caveats

- Each program is a finish on the uncut bar, so left3d's max (6.0 mm) is stock no op touched; the
  over-threshold counts compare coverage. Morph has more A reversals (126 vs 70) though far less A
  travel: its passes go to and fro across the face.
- The branch has no README in survey-work/5; the worst-left numbers are from its commit message.

## App screenshots

I took these in the real app on the item's branch server, in headless Chromium under the PC lock, with the camera left where the project opens it so that every shot of the item shares one view. For each program there are two shots in `app/`:
- `app/after_geodesic_app.png` / `app/after_geodesic_left.png`
- `app/after_morph_app.png` / `app/after_morph_left.png`
- `app/before_angle_app.png` / `app/before_angle_left.png`

`<program>_app.png` shows that program's operations alone, with the others hidden. `<program>_left.png` shows the app's Material left view for that program, resimulated on its own.
