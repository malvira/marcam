# Survey item 30: waterline levels from a scallop

Branch `feature/survey-30-cusp` (9f64138), served on :8080. Part `cusp_dome.scad`: a dome of radius 12
(every slope from level to vertical) and a round vertical boss (r 4, to -4). Project
`tests/fixtures/cusp_dome/cusp_levels_before_after.marcam`, a 3.175 ball waterline from 30 deg, roughed
the same in all three:
- before: "Waterline, 0.1 mm levels (as it was)"
- even (equal-quality before): "Waterline, 0.12 mm levels (as it was)"
- after: "Waterline, levels from a 0.004 mm scallop (new)" (levels up to 1 mm apart)

## What changed and why it matters

Fixed waterline levels must be close enough for the shallowest slope the op touches, so they are
far too close on steep walls. Levels from a scallop are spaced by the local slope: close where the
dome is shallow, up to 1 mm apart on the steep walls and the boss. Against the equal-quality 0.12
mm levels the waterline is 4 min (15%) quicker (26:39 to 22:46 by the build's figures), with 63
levels instead of 86 and a worst scallop 0.0035 vs 0.0037 mm on the dome. Against the 0.1 mm
levels it is 10 min quicker, with a slightly coarser but in-target scallop. The whole setup goes
1:37 / 1:31 / 1:27, with fewer lifts (676 / 539 / 516). The material left by the engine's map is
the same within 0.1% in all three. 0 NC issues.

## Metrics (Makera Z1 post, whole setup: same roughing, then the waterline)

| | before | even | after |
| --- | --- | --- | --- |
| program time (engine estimate) | 1:37:00 | 1:31:00 | 1:27:00 |
| cutting / plunge-feed descents / rapids | 1:14:17 / 12:43 / 8:30 | 1:12:18 / 9:42 / 7:03 | 1:09:29 / 8:31 / 6:51 |
| path length: cutting / descents / rapids (mm) | 57,742 / 753 / 21,675 | 55,967 / 576 / 18,506 | 53,451 / 508 / 18,260 |
| lifts after cutting / rapid climbs to the safe height | 676 / 677 | 539 / 540 | 516 / 517 |
| left3d max / mean left (mm, 0.1 mm cells) | 1.732 / 0.2178 | 1.732 / 0.2187 | 1.732 / 0.2185 |
| left3d over 0.05 / 0.1 / 0.2 / 0.5 mm (count) | 195,344 / 191,060 / 17,911 / 15,160 | 195,392 / 191,114 / 18,003 / 15,315 | 195,340 / 191,074 / 17,965 / 15,254 |
| left3d deepest gouge (mm) | 0.0168 | 0.0181 | 0.0170 |
| NC check issues (marcam run) | 0 | 0 | 0 |
| waterline levels / worst scallop dome, boss (build README) | 103 / 0.0026, 0.0008 | 86 / 0.0037, 0.0011 | 63 / 0.0035, 0.0037 |
| waterline time (build README) | 32:52 | 26:39 | 22:46 |

## Files

`before_paths.png`, `even_paths.png`, `after_paths.png` (same view and scale), `metrics.json`.

## Caveats

- The left map is dominated by the roughing's steps on the shallow dome (under 30 deg, where no
  waterline cuts), so it cannot show the scallop difference. The scallop numbers are the branch
  test's.
- The boss wall's scallop rises from 0.0008 to 0.0037 mm: that is the point of the change (still
  within the 0.004 target).
- Note for the build session: left3d with survey-work/30/marcam.exe (03:35) gave the after up to
  2.5 mm left round the boss. Its convert drops the waterline's scallop (the bug fixed on the
  branch). The branch build (04:48) gives the numbers above.

## App screenshots

I took these in the real app on the item's branch server, in headless Chromium under the PC lock, with the camera left where the project opens it, so every shot of a project shares one view. For each program:
- `<program>_app.png`: that program's operations alone, the others hidden
- `<program>_lastop_app.png`: its last operation alone, where the program has more than one
- `<program>_left.png`: the app's Material left view for that program alone, resimulated

In `app/`, project `cusp_levels_before_after.marcam`:
- after: `app/after_app.png`, `app/after_lastop_app.png`, `app/after_left.png`
- before: `app/before_app.png`, `app/before_lastop_app.png`, `app/before_left.png`
- even: `app/even_app.png`, `app/even_lastop_app.png`, `app/even_left.png`
