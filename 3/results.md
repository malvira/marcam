# Survey item 3: smooth lean along whole passes (`lean: smooth`)

Branch `feature/survey-3-lean` (93efca4), served on :8067. Part `twisted_blades.scad` (four blades on
a 5 mm hub, 40 deg twist over 20 mm, 12 deg lean, 0.6 mm root fillets) on the rotary chuck, stock
r 11.5 x 40, 2 mm ball. Project `tests/fixtures/twisted_blades/lean_before_after.marcam`, one setup
with four programs:
- before_flowline: "Flowline blade sides - lean per point (before)" / after_flowline: "... lean smooth (after)"
- before_wall: "Wall finishing - lean per point (before)" / after_wall: "... lean smooth (after)"

## What changed and why it matters

Before, the tool's lean (the Y offset that tilts the cutting point off the bar's top) was chosen
point by point, so it flipped back and forth along each pass; now it is held smooth over a whole
pass. On the flowline finish this cuts A travel by 37% (27,641 to 17,362 deg), A reversals by 38%
and Y travel by half, and the program runs 4 min quicker (23:09 to 19:06). On the wall finish the
Y offset almost stops jumping (Y travel 1,462 to 235 mm, A travel 60% less, reversals 52% less;
see the `_axes.png` traces), so the rotary axis and the Y slide stop rocking the tool on the wall;
the time is about the same (20:05 to 19:21). The tool tip covers the same ground (cutting path on the part 4,810 vs 4,640 mm and 3,114 vs 3,115 mm): the saving is all in how much the machine swings to get there. Coverage is unchanged: the engine's 3D left map gives
the same count of points over 0.05 mm within 0.1%, the gouge check is the same, 0 NC issues.

## Metrics (Makera Z1 post; each program alone)

| | before_flowline | after_flowline | before_wall | after_wall |
| --- | --- | --- | --- | --- |
| program time (engine estimate) | 23:09 | 19:06 | 20:05 | 19:21 |
| cutting / plunge-feed descents / rapids | 21:31 / 0:07 / 0:28 | 17:39 / 0:04 / 0:20 | 11:43 / 3:11 / 4:09 | 6:39 / 7:40 / 3:59 |
| tool-tip path in the part's frame: cutting / descents / rapids (mm) | 4,810 / 5 / 329 | 4,640 / 4 / 291 | 3,114 / 134 / 4,154 | 3,115 / 384 / 4,129 |
| retracts | 8 | 8 | 96 | 96 |
| A travel, feed moves (deg) | 27,641 | 17,362 | 18,299 | 7,323 |
| A reversals (sign changes over 0.001 deg; build README: 656 / 488 / 314 / 106) | 796 | 492 | 347 | 166 |
| Y travel, feed moves (mm) | 2,360 | 1,196 | 1,462 | 235 |
| left3d points over 0.05 mm (program alone, from the bar) | 125,258 | 125,315 | 141,716 | 141,845 |
| gouge (CLI run, deepest into the part) | 0.0000 | 0.0000 | 0.0040 | 0.0040 |
| NC check issues | 0 | 0 | 0 | 0 |

## Files

- `<program>_paths.png`: the four programs in the part's frame (A unwrapped onto the bar), same
  view and scale; blue cutting, orange plunge-feed descents, green rapids.
- `<program>_axes.png`: A and the Y lean offset along each program's feed path, same scales.
- `*_app.png`, `*_left.png`: the app on :8067 (when the capture under the PC lock lands).
- `metrics.json`: all numbers.

## Caveats

- Max/mean material left are not meaningful here: each program is a finishing op run alone on the
  uncut bar, so left3d's max (6.07 mm) is stock no op touched. I compare the count of points over
  0.05 mm instead (equal within 0.1%: same coverage).
- after_wall spends more time on plunge-feed descents than before_wall (7:40 vs 3:11; 384 vs
  134 mm): with the lean held smooth, more of the wall pass goes down at the eased plunge feed
  (F54-F63) instead of the cutting feed. Its total is still slightly lower; worth a look by the
  build session.
- My reversal count differs from the build README's (their rule is not recorded); the ratio is
  similar.

## v2 note: wall finish with descents fed by the stock (item 45, 6a2eb8f)

On item 45's branch at 6a2eb8f, the same twisted-blades part was rotary roughed and then wall finished. It used per-point lean, because item 3's smooth lean is not on that branch.

| | plunge-fed descents (before) | stock-fed descents (after) |
| --- | --- | --- |
| wall finish op | 20:11 | 15:15 |
| whole setup | 1:53 | 1:48 |
| steep-descent time, whole program | 67.9 min | 62.6 min |

The material left and the gouge are identical in both runs. The plots are in `45/blades_*`.

Note on left3d's "undercut": left3d also reports one at a blade root (X -18.6, r 6.0, A 90): 9
points at 1.16 mm with the lean per point and 10 at 1.25 mm with the smooth lean, plus about
1.25 mm on both flowline programs. This is unreachable material left under an overhang, not a
gouge (exact check: deepest 0.002 mm). The smooth lean does not cause it, and left3d's wording is
being fixed on main.

Mesh note (from survey item 22): the twisted-blades test part was exported with 1,328 open edges.
left3d's overhang readings on the blades (the "undercut" figures above) came from that open mesh.
The export is fixed on `feature/survey-22-pvec` (a closed solid), and there left3d finds none.

## App screenshots

I took these in the real app on the item's branch server, in headless Chromium under the PC lock, with the camera left where the project opens it so that every shot of the item shares one view. For each program there are two shots in `app/`:
- `app/after_flowline_app.png` / `app/after_flowline_left.png`
- `app/after_wall_app.png` / `app/after_wall_left.png`
- `app/before_flowline_app.png` / `app/before_flowline_left.png`
- `app/before_wall_app.png` / `app/before_wall_left.png`

`<program>_app.png` shows that program's operations alone, with the others hidden. `<program>_left.png` shows the app's Material left view for that program, resimulated on its own.
