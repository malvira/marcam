# Survey item 15: feed from engagement (`mrr_cap`)

Branch `feature/survey-15-feedsched` (e4a5b29), served on :8074. Part `feedsched.scad`: a dome on a
plate, roughed out of a block. Project `tests/fixtures/feedsched/feedsched_before_after.marcam`: a
6 mm flat, zigzag, 3 mm levels, 2.5 mm stepover.
- before: "3D rough, F1500 (as it was)"
- slow (equal-load before): "3D rough, F850 (as it was)"
- after: "3D rough, 120 mm3/s (new)"

## What changed and why it matters

The roughing moves are identical in all three; only the feed per move changes. At F1500 the
heaviest cuts (full-width slots) remove 212 mm3/s. To cap that load the old way you slow the whole
op to F850 (5:02). The new schedule feeds each move from its engagement instead: heavy cuts down to
about 420-600 mm/min, light cuts and moves in air up to twice the given feed (3000), so the same
120 mm3/s peak comes in 4:36, 26 s (9%) quicker than slowing everything, and the length-weighted
mean feed is 1,055 vs 842 mm/min. Against the uncapped F1500 it is 55 s slower: it trades time for
a capped load. The stock left is identical (left3d: same to the cell), 0 NC issues, no gouge.

## Metrics (Makera Z1 post)

| | before (F1500) | slow (F850) | after (120 mm3/s) |
| --- | --- | --- | --- |
| program time (engine estimate) | 3:41 | 5:02 | 4:36 |
| cutting / plunge-feed descents / rapids | 2:03 / 0:09 / 0:26 | 3:24 / 0:09 / 0:26 | 2:58 / 0:09 / 0:26 |
| path length: cutting / descents / rapids (mm) | 2,822 / 48 / 1,161 | same | same |
| retracts | 27 | 27 | 27 |
| heaviest cut (build README) | 212 mm3/s | 120 mm3/s | 120 mm3/s |
| feed range on cutting moves / mean by length (mm/min) | 300-1500 / 1,476 | 300-850 / 842 | 300-3000 / 1,055 |
| distinct feeds in the program | 82 | 82 | 487 |
| left3d mean left / cells over 0.5 mm (rough, 0.1 mm cells) | 0.372 / 25,287 | same | same |
| gouge | 0 | 0 | 0 |
| NC check issues | 0 | 0 | 0 |

## Files

`before_paths.png`, `slow_paths.png`, `after_paths.png` (identical moves, same view and scale);
`feeds.png`: the feed along the cutting path for all three, the item's real difference;
`metrics.json`.

## Caveats

- 178 mm of the after's cutting runs above F1500 (up to F3000) where the engagement is light;
  the Z1's real acceleration may not reach those feeds on short moves (the estimate includes
  acceleration but this is not checked on the machine).
- The engagement and mm3/s figures are the build session's (README); I did not recompute them.

## App screenshots

I took these in the real app on the item's branch server, in headless Chromium under the PC lock, with the camera left where the project opens it, so every shot of the item shares one view. For each program:
- `<program>_app.png`: that program's operations alone, the others hidden
- `<program>_lastop_app.png`: its last operation alone, where the program has more than one
- `<program>_left.png`: the app's Material left view for that program alone, resimulated

- after: `app/after_app.png`, `app/after_left.png`
- before: `app/before_app.png`, `app/before_left.png`
- slow: `app/slow_app.png`, `app/slow_left.png`
