# Survey item 45: descents fed by the stock (`descents = "stock"`), v2

Branch `feature/survey-45-descent` at 6a2eb8f, served on :8095. I regenerated every program with the
branch's own build (target/release, 06:57). Project
`tests/fixtures/descents/descents_before_after.marcam`, 11 setups. Each pair has the same moves
with `descents = "plunge"` (as it was) or `"stock"` (new):
- ridge: item 38's 45 deg ridge, roughed, then a 3D finish up and down the flanks
- ridgeaf: the same ridge, adaptive finish
- pocket: item 33's pocket, 3.175 ball rows in 1 mm levels on the raw block, then 1 mm ball rest rows
- blades: item 3's twisted blades on the bar, rotary roughed, then rotary wall finishing (per-point
  lean: item 3's smooth lean is not on this branch); blades_alone: the wall finish from the bar
- bladesaf: the same blades, rotary adaptive finish

v1 (first version, ridge and pocket only, at 24a0d90) is kept as `results_v1.md`. Its ridge number
(8:19) is stale: a stricter stock check now gives 14:16.

## What changed and why it matters

A steep descent used to be held to the plunge feed (about 60 mm/min) or eased toward it, even
where the tool only skims down a surface already cut. Now it is fed at the cutting feed when the
stock as cut so far stands no more than leave + 0.05 mm above the tool's lower half along the
whole move. Runs are checked against the stock as it was before the run, and only descents into
uncut stock keep the plunge feed. The moves are identical, so the material left is identical
(left3d the same to the cell in every pair) and so is the gouge check. The gains:
- rotary adaptive finish: 3 h 05 to 1 h 19 (setup 4 h 38 to 2 h 52)
- pocket: 2 h 56 to 1 h 09
- ridge finish: 20:38 to 14:16
- ridge adaptive finish: 25:16 to 20:06
- rotary wall finish (item 3's walls): 20:11 to 15:15

All 0 NC issues: the posted program marks the stock-fed runs, and the NC check holds them to the
cutting feed instead.

## Metrics (Makera Z1 post; engine times from `marcam run`)

| pair | op (the same moves) | op time plunge -> stock | setup time plunge -> stock | steep (30 deg+) descents: count, at the plunge feed before -> after | their programmed time (min) before -> after | NC issues | gouge (CLI run) |
| --- | --- | --- | --- | --- | --- | --- | --- |
| ridge | 3D finish up/down the flanks | 20:38 -> 14:16 | 2:16 -> 2:09 | 1,020: 335 -> 120 | 13.6 -> 7.2 | 0 / 0 | 0.0043 / 0.0043 |
| ridgeaf | adaptive finish | 25:16 -> 20:06 | 2:20 -> 2:15 | 1,792: 1,607 -> 13 | 5.5 -> 0.4 | 0 / 0 | 0.0004 / 0.0004 |
| pocket | rows + rest rows | 27:33 + 2:29:00 -> 16:36 + 52:18 | 2:56 -> 1:09 | 14,134: 10,817 -> 32 | 118.9 -> 12.2 | 0 / 0 | 0.0024 / 0.0024 |
| blades | rotary wall finish | 20:11 -> 15:15 | 1:53 -> 1:48 | 12,920: 2,203 -> 1,577 (incl. roughing) | 67.9 -> 62.6 | 0 / 0 | 0.0040 / 0.0040 |
| blades_alone | wall finish from the bar, by stock | 15:35 (vs 20:11 plunge after roughing) | 15:35 | 7,484: 135 at plunge | 1.3 | 0 | 0.0040 |
| bladesaf | rotary adaptive finish | 3:05:00 -> 1:19:00 | 4:38 -> 2:52 | 90,187: 1,929 -> 1,658 (incl. roughing) | 188.5 -> 70.0 | 0 / 0 | 0.0024 / 0.0024 |

Path length, retracts, A travel (110,339 / 192,708 deg) and Y travel are identical before and after
in every pair (see `metrics.json`). Build README counts of descents fed at the cutting feed: ridge
918 of 1,043, ridgeaf 1,860 of 1,860, pocket 14,129 of 14,164, blades 2,789 of 2,848, bladesaf
95,203 of 95,204.

## Files

Each pair at the same view and scale (the shared roughing hidden): `ridge_*`, `ridgeaf_*`,
`pocket_*` (both ops), `blades_*` (+ `blades_alone`), `bladesaf_*` `_paths.png`. The rotary ones
also have `_axes.png` (A and Y along the program). `metrics.json` holds all numbers, with left3d
for every setup.

## Caveats

- In the plots, orange "plunge-feed descents" uses each program's own slowest steep feed as the
  plunge, and after the change that is sometimes not 60. The steep-descent rows in the table are
  the robust measure: the same 1,020 / 14,134 / ... moves, and their programmed time.
- In the rotary pairs the steep counts include the shared roughing's moves. The roughing does not
  change, so the time drop is all the finish.
- left3d reports large figures identical in both members of a pair: 0.57 mm on the ridge
  adaptive pair, 0.94 mm on the blades pairs, 0 on blades_alone. Item 45 does not cause either,
  since the moves are identical. The CLI run's gouge checks read 0.0004 / 0.0024 / 0.0040 mm.
  - Blades, 0.94 mm (1.018 mm at 0.05 mm cells, X -8.4, where the shared roughing's x_range ends):
    unreachable material left under an overhang, not a gouge (exact check: deepest 0.002 mm).
    left3d calls it an "undercut"; its wording is being fixed on main.
  - Ridge, 0.57 mm: looks like a left3d edge artefact, because the depth shrinks with finer cells.
- Not checked on the machine: the 1 mm ball fed down walls at the cutting feed is the change's
  whole point, and the first real run should be watched.

Mesh note (from survey item 22): the twisted-blades test part was exported with 1,328 open edges.
left3d's overhang readings on the blades (the "undercut" figures above) came from that open mesh.
The export is fixed on `feature/survey-22-pvec` (a closed solid), and there left3d finds none.

## App screenshots

I took these in the real app on the item's branch server, in headless Chromium under the PC lock, with the camera left where the project opens it, so every shot of a project shares one view. For each program:
- `<program>_app.png`: that program's operations alone, the others hidden
- `<program>_lastop_app.png`: its last operation alone, where the program has more than one
- `<program>_left.png`: the app's Material left view for that program alone, resimulated

In `app/`, project `descents_before_after.marcam`:
- blades_after: `app/blades_after_app.png`, `app/blades_after_lastop_app.png`, `app/blades_after_left.png`
- blades_alone: `app/blades_alone_app.png`, `app/blades_alone_left.png`
- blades_before: `app/blades_before_app.png`, `app/blades_before_lastop_app.png`, `app/blades_before_left.png`
- bladesaf_after: `app/bladesaf_after_app.png`, `app/bladesaf_after_lastop_app.png`, `app/bladesaf_after_left.png`
- bladesaf_before: `app/bladesaf_before_app.png`, `app/bladesaf_before_lastop_app.png`, `app/bladesaf_before_left.png`
- pocket_after: `app/pocket_after_app.png`, `app/pocket_after_lastop_app.png`, `app/pocket_after_left.png`
- pocket_before: `app/pocket_before_app.png`, `app/pocket_before_lastop_app.png`, `app/pocket_before_left.png`
- ridge_after: `app/ridge_after_app.png`, `app/ridge_after_lastop_app.png`, `app/ridge_after_left.png`
- ridge_before: `app/ridge_before_app.png`, `app/ridge_before_lastop_app.png`, `app/ridge_before_left.png`
- ridgeaf_after: `app/ridgeaf_after_app.png`, `app/ridgeaf_after_lastop_app.png`, `app/ridgeaf_after_left.png`
- ridgeaf_before: `app/ridgeaf_before_app.png`, `app/ridgeaf_before_lastop_app.png`, `app/ridgeaf_before_left.png`
