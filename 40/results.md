# Survey item 40: roughness readout and Ra target (`ra`)

Branch `feature/survey-40-roughness` (ddc2a2c), served on :8086. Part `roughness.scad`: a 30 x 30 plate
with a low dome. A 3.175 ball finish. Project `tests/fixtures/roughness/roughness_before_after.marcam`:
- before: "3D finish, stepover 0.3 (as it was)"
- after: "3D finish, Ra 0.5 um (new)"

## What changed and why it matters

`marcam run` now prints the expected surface, for example: "surface after: stepover 0.152 mm,
scallop 1.81 um + feed marks 0.14 um: Rz 1.95 um, Ra 0.50 um (estimate)". An op can also take an
Ra target instead of a stepover. At stepover 0.3 the estimate is Ra 1.86 um (scallop 7.10 um, 6.87
simulated). Asking for Ra 0.5 sets the stepover to 0.152, and the simulated scallop of 1.79 um
matches the estimated 1.81. A finer finish takes longer by design (4:15 to 7:15). The engine's
left map agrees: mean left 0.0028 to 0.0008 mm, max 0.040 to 0.031. Gouge 0.005 (cells), 0 NC
issues.

## Metrics (Makera Z1 post)

| | before | after |
| --- | --- | --- |
| program time (engine estimate) | 4:15 | 7:15 |
| cutting / plunge-feed descents / rapids | 3:08 / 0:03 / 0:00 | 6:08 / 0:03 / 0:00 |
| path length: cutting / descents / rapids (mm) | 3,081 / 3 / 18 | 6,041 / 3 / 18 |
| lifts after cutting / rapid climbs to the safe height | 1 / 2 | 1 / 2 |
| left3d max / mean left (mm, 0.1 mm cells) | 0.040 / 0.0028 | 0.031 / 0.0008 |
| left3d over 0.05 / 0.1 / 0.2 / 0.5 mm (count) | 0 / 0 / 0 / 0 | 0 / 0 / 0 / 0 |
| left3d deepest gouge (mm) | 0.0048 | 0.0049 |
| NC check issues (marcam run) | 0 | 0 |
| stepover / scallop estimated, simulated (um) / Ra estimate (um) | 0.300 / 7.10, 6.87 / 1.86 | 0.152 / 1.81, 1.79 / 0.50 |

## Files

`before_paths.png`, `after_paths.png` (same view and scale), `metrics.json`.

## Caveats

- Ra is an estimate from the scallop and feed marks, not measured on a part.

## App screenshots

I took these in the real app on the item's branch server, in headless Chromium under the PC lock, with the camera left where the project opens it, so every shot of a project shares one view. For each program:
- `<program>_app.png`: that program's operations alone, the others hidden
- `<program>_lastop_app.png`: its last operation alone, where the program has more than one
- `<program>_left.png`: the app's Material left view for that program alone, resimulated

In `app/`, project `roughness_before_after.marcam`:
- after: `app/after_app.png`, `app/after_left.png`
- before: `app/before_app.png`, `app/before_left.png`
