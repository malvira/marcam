# Survey item 18: adaptive clearing with trochoidal slots (`slots = "trochoidal"`)

Branch `feature/survey-18-adaptive` at 075d936, served on :8098. This is the final version and the
item is parked. I used the branch's own release build (08:10), which matches af78ef2 / 075d936:
075d936 only drops an unused variable, and the tree is clean. The project is
`tests/fixtures/narrow/narrow_before_after.marcam`: two OpenSCAD plates, a 3.175 flat, stepover
0.25 D (0.79 mm), 2 levels.
- narrow plate: arms 4.2 and 5 mm wide (1.3 and 1.6 x the tool)
- wide plate: arms 6, 7 and 8 mm wide (1.9 to 2.5 x the tool)

The interim package (0e18b39) is kept in `interim/`.

## What changed

Adaptive clearing on main steers by engagement and slows heavy steps, but where it has no way
round it cuts a full-width slot. With `slots = "trochoidal"`, those steps go round trochoidal loops
instead where there is room. In the final version each loop moves on half a stepover, at the full
feed.

The engagement is now well tamed on both plates:
- full slots: 123 to 4.5 mm (narrow) and 41 to 4.5 mm (wide)
- cutting above 120 deg: 144 to 10 mm and 44 to 8 mm
- 95th-percentile engagement: 173 to 69 deg (narrow); 70 to 69 deg (wide), so close to the
  nominal 60 deg
- cutting wider than 2 x the stepover: 161 to 25 mm and 50 to 24 mm

The interim version had made the wide plate's heavy band worse (115 mm over 2 x the stepover).
That is gone.

The price is time:
- narrow: 3:07 to 4:29 (+44 %), the cutting path growing from 1,342 to 2,414 mm
- wide: 5:09 to 5:42 (+11 %)

Material left, gouge and NC issues are the same in each pair. So this is a gentler cut, which
should help with tool life and chatter on a light machine, at a time cost; it is not a speed win.

## Metrics (Makera Z1 post, engine estimate)

| | narrow, main | narrow, trochoidal | wide, main | wide, trochoidal |
| --- | --- | --- | --- | --- |
| program time | 3:07 | 4:29 | 5:09 | 5:42 |
| cutting / plunge-feed descents / rapids | 1:51 / 0:10 / 0:03 | 3:12 / 0:11 / 0:03 | 3:54 / 0:10 / 0:03 | 4:27 / 0:10 / 0:02 |
| path: cutting / descents / rapids (mm) | 1,342 / 10 / 178 | 2,414 / 10 / 129 | 2,958 / 10 / 135 | 3,392 / 10 / 109 |
| retracts | 4 | 4 | 4 | 4 |
| mean engagement angle, cutting (deg; nominal 60) | 69 | 50 | 54 | 51 |
| 95th percentile engagement (deg) | 173 | 69 | 70 | 69 |
| cutting over 90 / 120 deg (mm) | 161 / 144 | 22 / 10 | 47 / 44 | 19 / 8 |
| cut wider than 1.5 / 2 x stepover (mm, per move) | 179 / 161 | 55 / 25 | 73 / 50 | 50 / 24 |
| full slot, at least 0.9 D (mm) | 123 | 4.5 | 41 | 4.5 |
| mean effective width (mm) | 1.0 | 0.6 | 0.7 | 0.6 |
| left3d cells over 0.05 mm (of 240,000; max 4.0 mm) | 479 | 474 | 629 | 629 |
| gouge check, CLI run (simulated block, 0.25 mm cells) | 0 | 4.0 (artefact, see caveats) | 0 | 0 |
| left3d gouge / NC issues | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |

The engagement rows come from `tools/engage_ang.py`, after the build session's `engage2d.py`. It
works per Z level on a 0.04 mm grid. The effective width of each 0.05 mm step is the removed area
divided by the step length, taken as a 0.5 mm running mean. The engagement angle is acos(1 - 2w/D).
The "per move" rows are `engage2d.py`'s own measure. Maximum engagement is 180 deg in all four (the
first cut of each level), so I give the 95th percentile.

## Files

- `engagement_map.png`: every cutting step coloured by engagement angle, all four at the same
  scale.
- `engagement_hist.png`: cutting length by engagement angle.
- `<setup>_paths.png`: toolpaths, at the same view and scale.
- `metrics.json`: all numbers, with engagement (including a 10 deg histogram) and left3d.

## Caveats

- On the narrow trochoidal program, the CLI gouge check's 4.0 mm reading is a corner-cell artefact
  over a 0.03 mm link graze; main grazes 0.006 mm (build session's triage). left3d at 0.1 mm cells
  finds no gouge.
- left3d's max 4.0 mm left is a one-cell band along the pocket outline (for example X 6.05 to
  6.55, Y 11.05). It is the same in both, and looks like a grid-edge artefact.
- The engagement measure is 2D and per level. It does not model the ramp entries or the loops' arc
  feeds.
- Not checked on the machine. No app screenshots yet.

## App screenshots

I took these in the real app on the item's branch server, in headless Chromium under the PC lock, with the camera left where the project opens it, so every shot of a project shares one view. For each program:
- `<program>_app.png`: that program's operations alone, the others hidden
- `<program>_lastop_app.png`: its last operation alone, where the program has more than one
- `<program>_left.png`: the app's Material left view for that program alone, resimulated

In `app/`, project `narrow_before_after.marcam`:
- after: `app/after_app.png`, `app/after_left.png`
- before: `app/before_app.png`, `app/before_left.png`
- wide_after: `app/wide_after_app.png`, `app/wide_after_left.png`
- wide_before: `app/wide_before_app.png`, `app/wide_before_left.png`
