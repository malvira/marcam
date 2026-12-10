# Survey item 32: V-carve in offset loops, and male inlay plugs

Branch `feature/survey-32-vcarve` (f803c37), served on :8082. Part `vcarve_inlay.scad`: an arrow (not
symmetric, so the plug's mirroring shows). 90 deg V-bit, at most 1.2 mm deep (the wide parts flat),
stepover 0.2. Project `tests/fixtures/vcarve_inlay/vcarve_inlay_before_after.marcam`:
- before: "Arrow pocket, rows (as it was)"
- after: "Arrow pocket, offset loops (new)"
- plug: "Arrow plug, male inlay (new)" (start depth 0.3, glue gap 0.1)

## What changed and why it matters

The old V-carve cleared the pocket in rows across it, so the V's walls were stepped where each row
ended (0.114 mm off the true V in the branch test). The new one follows the outline in offset
loops and traces each sharp outside corner down its bisector, so the walls come out true (0.005
mm). It is also quicker: 6:58 to 4:43, with lifts 100 to 34 and rapid travel halved. It adds
male inlay plugs, a mirrored arrow standing proud to glue into the pocket. The plug fits the pocket
with a least clearance of -0.014 mm (cells), and a plug planned deeper than the bit's V now gets a
warning. 0 NC issues in all three.

## Metrics (Makera Z1 post)

| | before | after | plug |
| --- | --- | --- | --- |
| program time (engine estimate) | 6:58 | 4:43 | 12:09 |
| cutting / plunge-feed descents / rapids | 3:38 / 1:40 / 0:37 | 2:15 / 1:09 / 0:16 | 2:32 / 6:42 / 1:53 |
| path length: cutting / descents / rapids (mm) | 1,673 / 100 / 961 | 1,550 / 66 / 480 | 625 / 401 / 3,703 |
| lifts after cutting / rapid climbs to the safe height | 100 / 101 | 34 / 35 | 208 / 209 |
| left3d max / mean left (mm, 0.1 mm cells) | 0.155 / 0.0096 | 0.152 / 0.0096 | - / - |
| left3d over 0.05 / 0.1 / 0.2 / 0.5 mm (count) | 28,821 / 88 / 0 / 0 | 22,583 / 437 / 0 / 0 | - |
| left3d deepest gouge (mm) | 0.0199 | 0.0198 | - |
| NC check issues (marcam run) | 0 | 0 | 0 |
| walls off the V (branch test, 0.05 mm cells) | 0.114 mm | 0.005 mm | fits, least clearance -0.014 mm |
| holder/shank near misses (within 0.5 mm, no collision) | 142 | 391 | 326 |

## Files

`before_paths.png`, `after_paths.png`, `plug_paths.png` (same view and scale), `metrics.json`.

## Caveats

- left3d at 0.1 mm cells is too coarse for the V walls. Its counts go two ways: over 0.05 mm down
  (28,821 to 22,583), over 0.1 mm up (88 to 437). Its max is 0.15 in both. The branch test at
  0.05 mm cells is the better measure, and I report it. The rise over 0.1 mm should be checked
  against the corner creases at finer cells.
- left3d could not measure the plug: "left3d needs the part's mesh" (the plug has no part mesh of its own).
- The after has more holder near misses (391 vs 142). None are collisions.

## App screenshots

I took these in the real app on the item's branch server, in headless Chromium under the PC lock, with the camera left where the project opens it, so every shot of a project shares one view. For each program:
- `<program>_app.png`: that program's operations alone, the others hidden
- `<program>_lastop_app.png`: its last operation alone, where the program has more than one
- `<program>_left.png`: the app's Material left view for that program alone, resimulated

In `app/`, project `vcarve_inlay_before_after.marcam`:
- after: `app/after_app.png`, `app/after_left.png`
- before: `app/before_app.png`, `app/before_left.png`
- plug: `app/plug_app.png`, `app/plug_left.png`
