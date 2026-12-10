# Survey item 41: bull-nose cutters (`corner_radius`)

Branch `feature/survey-41-bullnose` (6ee5fca), served on :8087. Part `bullnose.scad`: a 50 x 40
plate with a shallow dish (R40, 2 deep, sides to 18 deg). Project
`tests/fixtures/bullnose/bullnose_before_after.marcam`: a 6 mm cutter with 1 mm corners, a 0.01 mm
scallop asked for.
- before: "3D finish, T1 as a flat (as it was)" (the bull nose entered as a square flat)
- after: "3D finish, T2 bull nose (new)" (`corner_radius = 1`)

## What changed and why it matters

Before, a bull nose had to be entered as a square flat. The planner then held the tool up on the
slopes by its sharp corners, and a scallop could not set a stepover for a flat, so it ran 1 mm
apart: quick (3:12) but it leaves up to 0.38 mm when the real rounded corners cut. With the corner
radius known, the tool is put down where its torus touches and the stepover comes from the
scallop: 9:25, and the most left falls to 0.056 mm (the 0.05 at the dish's bottom no stepover
can reach). The engine's 3D left map agrees: cells over 0.05 mm 9,070 to 216, over 0.1 mm 3,826 to
0, mean left 0.0078 to 0.0008 mm. 0 NC issues; gouge 0.003-0.004 mm in both.

## Metrics (Makera Z1 post)

| | before (as a flat) | after (bull nose) |
| --- | --- | --- |
| program time (engine estimate) | 3:12 | 9:25 |
| cutting / descents / rapids | 2:07 / 0:01 / 0:00 | 8:21 / 0:01 / 0:00 |
| path length: cutting / rapids (mm) | 2,094 / 14 | 8,260 / 14 |
| stepover | 1.0 (scallop cannot set it) | found from the 0.01 scallop |
| most left (branch test, real bull nose simulated) | 0.379 mm | 0.056 mm |
| left3d max / mean (CLI, the program's own tool model) | 0.284 / 0.0078 mm | 0.0565 / 0.0008 mm |
| left3d cells over 0.05 / 0.1 / 0.2 mm (of 200,000) | 9,070 / 3,826 / 576 | 216 / 0 / 0 |
| gouge (branch test / CLI run / left3d) | 0.003 / 0.0033 / 0.0032 | 0.005 / 0.0036 / 0.0042 |
| NC check issues | 0 | 0 |
| reference: T2 passes 0.1 apart (build README) | | 21:23, 0.049 mm left |

## Caveats

- left3d models the before's tool as the square flat it was entered as, so it reads 0.284 mm; a
  real bull nose on that path leaves 0.379 mm (branch test). The after's left3d needs the branch
  build of 05:46 (survey-work/41/marcam.exe from 04:10 refuses to plan it as "too fine"; the
  G-code is byte-identical from both).
- No equal-quality before exists: the square-flat model rides on its corners whatever the stepover.
- After is 3x longer: that is the price of the asked 0.01 scallop, against 21:23 for passes 0.1 apart.

## App screenshots

I took these in the real app on the item's branch server, in headless Chromium under the PC lock, with the camera left where the project opens it, so every shot of the item shares one view. For each program:
- `<program>_app.png`: that program's operations alone, the others hidden
- `<program>_lastop_app.png`: its last operation alone, where the program has more than one
- `<program>_left.png`: the app's Material left view for that program alone, resimulated

- after: `app/after_app.png`, `app/after_left.png`
- before: `app/before_app.png`, `app/before_left.png`
