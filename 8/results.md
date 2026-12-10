# Survey item 8: the fillet pencil pass as a rolling ball (`fillet_find: rolling_ball`)

Branch `feature/survey-8-fillet` (8153794), served on :8070. Part `filleted_hub.scad`: a 16 mm hub,
5 blades to r 13 (2.5 mm thick), 40 deg twist over 30 mm, 1.5 mm root fillets. Project
`tests/fixtures/filleted_hub/fillet_before_after.marcam`: rotary flowline, both blade sides, 2 mm
ball, stepover 0.6, X -24..-6:
- before_foot: "Fillet pencil - foot (before)"
- after_rolling_ball: "Fillet pencil - rolling ball (after)"

## What changed and why it matters

The pencil pass that cleans the blade-root fillet used to follow the first profile point past the
wall that was no steeper than 45 deg (the fillet's "foot"), which misses the middle of the fillet.
It now follows where a ball would touch both the wall and the floor. The program is the same size
and time (10:21 to 10:18), but the fillets are cleaner: the branch test has the share of fillet
over 0.05 mm going from 11.9% to 4.0% (worst 0.080 to 0.069 mm), and the engine's 3D left map has
2,912 fewer points over 0.05 mm on the whole part. With only the fillets picked the old code
made no pencil pass at all (38.3% over 0.05 mm); now 4.2%. No gouge, 0 NC issues.

## Metrics (Makera Z1 post)

| | before_foot | after_rolling_ball |
| --- | --- | --- |
| program time (engine estimate) | 10:21 | 10:18 |
| cutting / plunge-feed descents / rapids | 8:45 / 0:07 / 0:27 | 8:41 / 0:07 / 0:27 |
| tool-tip path in the part's frame: cutting / descents / rapids (mm) | 3,855 / 6 / 350 | 3,853 / 6 / 345 |
| retracts | 10 | 10 |
| A travel (deg) / reversals | 6,914 / 245 | 6,656 / 223 |
| Y travel (mm) | 712 | 675 |
| fillet share over 0.05 mm / worst (branch test, 2 mm ball) | 11.9% / 0.080 mm | 4.0% / 0.069 mm |
| fillets alone picked: share over 0.05 / worst (branch test) | 38.3% / 0.181 mm | 4.2% / 0.086 mm |
| left3d points over 0.05 mm (whole part, program alone) | 145,337 | 142,425 |
| gouge (CLI run / left3d undercut) | 0 / 0 | 0 / 0 |
| NC check issues | 0 | 0 |

## Caveats

- The fillet numbers are the branch's test (`tests/fillet_pencil.rs`, points 0.2 mm apart, X -22..-8);
  left3d's whole-part max (6.26 mm) is stock outside the blade sides.
- A 4 mm ball (bigger than the fillet) leaves the same either way (100% over 0.05 mm), as expected.

## App screenshots

I took these in the real app on the item's branch server, in headless Chromium under the PC lock, with the camera left where the project opens it so that every shot of the item shares one view. For each program there are two shots in `app/`:
- `app/after_rolling_ball_app.png` / `app/after_rolling_ball_left.png`
- `app/before_foot_app.png` / `app/before_foot_left.png`

`<program>_app.png` shows that program's operations alone, with the others hidden. `<program>_left.png` shows the app's Material left view for that program, resimulated on its own.
