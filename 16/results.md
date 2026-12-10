# Survey item 16: short links in 3D roughing (`short_links`)

Branch `feature/survey-16-links` (0e87c5e), served on :8089. Part `links.scad`: a plate with a grid of
12 pins, roughed zigzag with a 4 mm flat, 2.5 mm levels, so every row is cut short at each pin.
Project `tests/fixtures/links/links_before_after.marcam`:
- before: "3D rough (as it was)" (setup "Before: links at the safe height")
- after: "3D rough, short links (new)" (setup "After: short links")

## What changed and why it matters

Every row is broken by the pins. Before, each break went up to the safe height and back down. Now
the gaps are bridged by short links that hop just over the stock and cross at the air feed (F2000).
Climbs to the safe height drop from 158 to 6, and rapid travel from 5.5 m to 1.5 m (rapid time 2:15
to 0:53). Some of that time moves into feed-rate crossings (cutting-class path 4,651 to 5,831 mm),
so the net gain is modest: 9:54 to 9:14, 40 s or 7%. The stock left is identical (left3d to the
cell), no gouge, 0 NC issues.

## Metrics (Makera Z1 post)

| | before | after |
| --- | --- | --- |
| program time (engine estimate) | 9:54 | 9:14 |
| cutting / plunge-feed descents / rapids | 4:06 / 2:30 / 2:15 | 4:47 / 2:32 / 0:53 |
| path length: cutting / descents / rapids (mm) | 4,651 / 480 / 5,500 | 5,831 / 480 / 1,493 |
| lifts after cutting / rapid climbs to the safe height | 157 / 158 | 157 / 6 |
| left3d max / mean left (mm, 0.1 mm cells) | 5.200 / 0.2545 | 5.200 / 0.2545 |
| left3d over 0.05 / 0.1 / 0.2 / 0.5 mm (count) | 288,000 / 288,000 / 254,064 / 3,152 | 288,000 / 288,000 / 254,064 / 3,152 |
| left3d deepest gouge (mm) | 0.0000 | 0.0000 |
| NC check issues (marcam run) | 0 | 0 |
| links up to the safe height (build README) | 313 | 9 |

## Files

`before_paths.png`, `after_paths.png` (same view and scale), `metrics.json`.

## Caveats

- The links cross at the air feed rather than a rapid because a rapid below the safe height is a
  low rapid to marcam's NC check (linking by rapid would be 9:06 with 152 NC-check flags).
- My count of climbs to the safe height (158 / 6) differs from the README's link count (313 / 9):
  mine counts rapid moves ending at the program's highest rapid Z.

## App screenshots

I took these in the real app on the item's branch server, in headless Chromium under the PC lock, with the camera left where the project opens it, so every shot of the item shares one view. For each program:
- `<program>_app.png`: that program's operations alone, the others hidden
- `<program>_lastop_app.png`: its last operation alone, where the program has more than one
- `<program>_left.png`: the app's Material left view for that program alone, resimulated

- after: `app/after_app.png`, `app/after_left.png`
- before: `app/before_app.png`, `app/before_left.png`
