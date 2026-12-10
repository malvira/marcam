# Survey item 31: workholding check and automatic tabs

Branch `feature/survey-31-holding` (e03282c), served on :8081. Part `holding.scad`: an L-shaped plate cut
out of a 60 x 40 x 8 block on the Z1's vise, 3.175 flat, a contour right through. Project
`tests/fixtures/holding/holding_before_after.marcam`:
- loose: "Cut out, no tabs" (the new check's case)
- before: "Cut out, 4 tabs even (as it was)"
- after: "Cut out, 4 tabs auto (new)"

## What changed and why it matters

Two things. First, a new check: a contour that cuts right through with no tabs now gets a JAWS
line in the run ("cuts right through and leaves 720 mm2 of the stock free of what the jaws hold").
Before, nothing was said and the part would come loose in the vise. Second, `tab_place = auto`
places the tabs clear of the part's corners. The nearest tab to a corner moves from 2.0 to 4.0 mm,
which is easier to break off and clean up. The before and after programs are the same length and
time (3:14), so the gain is in safety and finish, not time. The engine's left map is clean in all
three (tabs are not part of the part's mesh here). No gouge, 0 NC issues.

## Metrics (Makera Z1 post)

| | loose | before | after |
| --- | --- | --- | --- |
| program time (engine estimate) | 2:52 | 3:14 | 3:14 |
| cutting / plunge-feed descents / rapids | 1:36 / 0:09 / 0:05 | 1:47 / 0:19 / 0:05 | 1:47 / 0:19 / 0:05 |
| path length: cutting / descents / rapids (mm) | 1,266 / 9 / 203 | 1,415 / 18 / 225 | 1,415 / 18 / 225 |
| lifts after cutting / rapid climbs to the safe height | 9 / 10 | 10 / 11 | 10 / 11 |
| left3d max / mean left (mm, 0.1 mm cells) | 0.000 / 0.0000 | 0.000 / 0.0000 | 0.000 / 0.0000 |
| left3d over 0.05 / 0.1 / 0.2 / 0.5 mm (count) | 0 / 0 / 0 / 0 | 0 / 0 / 0 / 0 | 0 / 0 / 0 / 0 |
| left3d deepest gouge (mm) | 0.0000 | 0.0000 | 0.0000 |
| NC check issues (marcam run) | 0 | 0 | 0 |
| tabs / nearest tab to a corner (branch test) | none / - | 4 even / 2.0 mm | 4 auto / 4.0 mm |
| workholding check | JAWS: 720 mm2 loose (CLI exits 1, as intended) | clear | clear |

## Files

`loose_paths.png`, `before_paths.png`, `after_paths.png` (same view and scale), `metrics.json`.

## Caveats

- left3d reads 0 everywhere: its simulated block does not keep the tabs, so it cannot show them.
- The JAWS line makes `marcam run` exit 1 on this project. That is intended, but a script that
  runs every fixture should expect it.

## App screenshots

I took these in the real app on the item's branch server, in headless Chromium under the PC lock, with the camera left where the project opens it, so every shot of a project shares one view. For each program:
- `<program>_app.png`: that program's operations alone, the others hidden
- `<program>_lastop_app.png`: its last operation alone, where the program has more than one
- `<program>_left.png`: the app's Material left view for that program alone, resimulated

In `app/`, project `holding_before_after.marcam`:
- after: `app/after_app.png`, `app/after_left.png`
- before: `app/before_app.png`, `app/before_left.png`
- loose: `app/loose_app.png`, `app/loose_left.png`
