# Survey item 36: the flip wizard

Branch `feature/survey-36-flip` (68e15bb), served on :8091. Part `flip.scad`: 8 mm thick with a pocket,
in a 50 x 40 x 12 block. Project `tests/fixtures/flip/flip_before_after.marcam`, the after setups
made by the wizard (`marcam wizard flip ... --setup after`):
- before: "Pocket" + "Cut-out (through, 4 tabs)"
- after: "Pocket" + "Cut-out (to the part's bottom, no tabs: the flip wizard)"
- after_flip: "Face the bottom (the part's old bottom)", the block turned over

## What changed and why it matters

Before, the part was cut right through the 12 mm block and held by 4 tabs, which then had to be
cut and filed by hand. The wizard instead cuts the outline only 8.0 mm deep (not 12.5), then
makes a second setup with the block turned over to face off the remaining 4 mm. The part comes
off with a faced bottom and no tab marks, and the deep through cut that brought the shank within
0.5 mm of the stock 31 times is gone. On the machine it takes 5 min longer (6:04 against 4:13 +
7:05 = 11:18) and one more clamping, but no hand work. 0 NC issues, no gouge.

## Metrics (Makera Z1 post)

| | before | after | after_flip |
| --- | --- | --- | --- |
| program time (engine estimate) | 6:04 | 4:13 | 7:05 |
| cutting / plunge-feed descents / rapids | 4:26 / 0:25 / 0:10 | 2:53 / 0:11 / 0:06 | 5:55 / 0:04 / 0:04 |
| path length: cutting / descents / rapids (mm) | 2,651 / 25 / 405 | 1,726 / 11 / 226 | 4,704 / 4 / 186 |
| lifts after cutting / rapid climbs to the safe height | 17 / 18 | 11 / 12 | 4 / 5 |
| left3d max / mean left (mm, 0.1 mm cells) | 3.000 / 0.0581 | 3.000 / 0.0581 | - / - |
| left3d over 0.05 / 0.1 / 0.2 / 0.5 mm (count) | 2,324 / 2,324 / 2,324 / 2,324 | 2,324 / 2,324 / 2,324 / 2,324 | - |
| left3d deepest gouge (mm) | 0.0000 | 0.0000 | - |
| NC check issues (marcam run) | 0 | 0 | 0 |
| setups / then by hand (build README) | 1 / cut tabs, file marks | 2 / nothing | |
| holder/shank near misses | 31 | 0 | 0 |

## Files

`before_paths.png`, `after_paths.png`, `after_flip_paths.png` (same view and scale; after_flip in the
turned block's own frame), `metrics.json`.

## Caveats

- left3d is the same for before and after (the first setup leaves the bottom 4 mm in both, the
  tabs in the before). It cannot measure the flipped setup on its own: that setup takes its stock from the first.
- The after's "4:13" is shorter than the before's 6:04 only because the second setup does the
  rest. The total is the fair comparison.

Part 2, the dowel register (33f8b08): see `register/results.md`.

## App screenshots

I took these in the real app on the item's branch server, in headless Chromium under the PC lock, with the camera left where the project opens it, so every shot of a project shares one view. For each program:
- `<program>_app.png`: that program's operations alone, the others hidden
- `<program>_lastop_app.png`: its last operation alone, where the program has more than one
- `<program>_left.png`: the app's Material left view for that program alone, resimulated

In `app/`, project `flip_before_after.marcam`:
- after: `app/after_app.png`, `app/after_lastop_app.png`, `app/after_left.png`
- after_flip: `app/after_flip_app.png`, `app/after_flip_left.png`
- before: `app/before_app.png`, `app/before_lastop_app.png`, `app/before_left.png`
