# Survey item 9: rotary deburr along the edge's bisector (`tool_axis: bisector`)

Branch `feature/survey-9-deburr` (bd43a34, on top of item 7's tour), served on :8071. Part
`leaning_fins.scad`: a 16 mm hub with 6 fins (2.4 mm thick, 4 mm high) leaning 30 deg off the radius.
Project `tests/fixtures/leaning_fins/deburr_axis_before_after.marcam`: 90 deg V-bit, depth 0.3, X -26..-4:
- before_over_axis: "Deburr - over the axis (before)"
- after_bisector: "Deburr - along the bisector (after)"

## What changed and why it matters

A V-bit held over the bar's axis can only reach a leaning fin's edge where the edge happens to face
up, and it cuts a lopsided chamfer there. Along the bisector the tool is tilted (Y offset with A)
to split the angle between the two faces, so it reaches almost the whole edge: 24x the points cut
(30 to 714 in the branch test) and chamfer legs even (mean leg ratio 1.248 to 1.006). The price is
time, 2:13 to 3:57, mostly rapids between the many more short edges (rapid 319 to 752 mm, 9 to 18
retracts). 0 NC issues, no gouge.

## Metrics (Makera Z1 post)

| | before_over_axis | after_bisector |
| --- | --- | --- |
| program time (engine estimate) | 2:13 | 3:57 |
| cutting / plunge-feed descents / rapids | 0:27 / 0:07 / 0:37 | 0:28 / 0:14 / 2:12 |
| tool-tip path in the part's frame: cutting / descents / rapids (mm) | 132 / 7 / 319 | 139 / 14 / 752 |
| retracts | 9 | 18 |
| A travel on feed moves (deg) | 49 | 0 (each edge cut at a fixed A, the tilt in Y) |
| Y travel (mm) | 0 | 19 |
| points cut, 0.2 mm apart (branch test) | 30 | 714 |
| chamfer leg ratio, mean / worst (branch test; 1 = even) | 1.248 / 1.287 | 1.006 / 1.414 |
| left3d points over 0.05 / 0.2 mm (whole part, program alone) | 164,700 / 154,274 | 164,984 / 154,098 |
| gouge (CLI run) | 0 | 0 |
| NC check issues | 0 | 0 |

## Caveats

- left3d over a whole part barely moves for a 0.3 mm chamfer (the bar is uncut stock); the branch
  test's per-edge numbers are the meaningful ones. Its worst leg ratio 1.414 is where the lean hits
  the 40 deg cap.
- The tool-tip cutting path is only 5% longer although 24x more edge points are cut: the old path
  ran over the axis where it cut little.
- Both warn about edges left where the shank/holder would come within 1 mm of the fresh stock
  (131-136 mm): the stock stands over the fins.

## App screenshots

I took these in the real app on the item's branch server, in headless Chromium under the PC lock, with the camera left where the project opens it so that every shot of the item shares one view. For each program there are two shots in `app/`:
- `app/after_bisector_app.png` / `app/after_bisector_left.png`
- `app/before_over_axis_app.png` / `app/before_over_axis_left.png`

`<program>_app.png` shows that program's operations alone, with the others hidden. `<program>_left.png` shows the app's Material left view for that program, resimulated on its own.
