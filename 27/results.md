# Survey item 27: links that stay down (`link: stay_down`, 3-axis vise)

Branch `feature/survey-27-linking` (c7efdeb), served on :8076. Part `link_plate.scad`: a plate from a
60 x 40 x 10 block, faced round a boss, a 3 mm pocket round two islands, text engraved and V-carved
on the floor, outline cut with 4 tabs. Project `tests/fixtures/link_plate/links_before_after.marcam`:
setup "Before: links retract" (every op `retract`) vs "After: links stay down" (every op
`stay_down`): face, pocket, engrave, V-carve, outline.

## What changed and why it matters

Before, every op went up to the safe height between each loop, level, span and path, then came
back down at the plunge feed. Now each op stays down where that is safe: pocket loops link along
the floor, levels step straight down, facing comes back the way it went, and engraving and V-carve
spans hop just over the stock. Climbs to the safe height drop from 360 to 29. Plunge-feed descents
fall from 733 to 315 mm (12:17 to 5:21) and rapid travel from 6.8 to 3.4 m. The job goes from 30:41
to 22:39 (26% quicker); most of the gain is the facing op (14:38 to 7:50). The stock is the same
(left3d over-0.05 cells 1,647 vs 1,638; same gouge 0.0199 mm, the grid's), 0 NC issues.

## Metrics (Makera Z1 post, whole job)

| | before | after |
| --- | --- | --- |
| program time (engine estimate) | 30:41 | 22:39 |
| cutting / plunge-feed descents / rapids | 11:56 / 12:17 / 3:19 | 12:15 / 5:21 / 1:55 |
| path length: cutting / descents / rapids (mm) | 9,056 / 733 / 6,841 | 9,563 / 315 / 3,425 |
| lifts after cutting / rapid climbs to the safe height | 359 / 360 | 324 / 29 |
| left3d max / mean left (mm, 0.1 mm cells) | 3.000 / 0.0160 | 3.000 / 0.0159 |
| left3d over 0.05 / 0.1 / 0.2 / 0.5 mm (count) | 1,647 / 1,647 / 1,647 / 1,647 | 1,638 / 1,638 / 1,638 / 1,638 |
| left3d deepest gouge (mm) | 0.0199 | 0.0199 |
| NC check issues (marcam run) | 0 | 0 |

Per op (engine, build README): face 14:38 to 7:50, pocket 4:14 to 3:54, engrave 2:03 to 1:42,
V-carve 6:03 to 5:36, outline 3:43 to 3:38.

## Files

`before_paths.png`, `after_paths.png` (same view and scale), `metrics.json`.

## Caveats

- Hops cross at the air feed, not at rapid, because a rapid below the safe height is a low rapid
  to the NC check.
- left3d max 3.0 mm is the tabs and the uncut plate bottom (the same in both).

## App screenshots

I took these in the real app on the item's branch server, in headless Chromium under the PC lock, with the camera left where the project opens it, so every shot of a project shares one view. For each program:
- `<program>_app.png`: that program's operations alone, the others hidden
- `<program>_lastop_app.png`: its last operation alone, where the program has more than one
- `<program>_left.png`: the app's Material left view for that program alone, resimulated

In `app/`, project `links_before_after.marcam`:
- after: `app/after_app.png`, `app/after_lastop_app.png`, `app/after_left.png`
- before: `app/before_app.png`, `app/before_lastop_app.png`, `app/before_left.png`
