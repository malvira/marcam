# Survey item 29, part 2: Skip flats in the parallel finish (`skip_flats`)

Branch `feature/survey-29-flats` at f8e96a6, served on :8079. I built the CLI from that worktree
into my own target directory. Part 1 (Flat levels / Flat finish) is in `29/results.md`.

The part is `tests/fixtures/flats/flats_hump.scad`: a rounded hump with flats at -4, -2.3 and
-5.6. The project is `skipflats_before_after.marcam`, two setups:
1. 3D roughing (3.175 flat)
2. waterline with Flat levels + Flat finish, so the flats are done flat
3. a 3.175 ball parallel finish (`raster3d`, stepover 0.3), whose tool-centre range stays a
   ball's radius in from the block's sides

"before" runs the finish everywhere; "after" sets `skip_flats = true`.

## What changed

With `skip_flats`, the parallel finish's rows leave out the flats: surface at one height within
2 um, a third of the tool's radius round. Those are already finished flat by the waterline's Flat
finish. The rows cross each flat either at depth or over it, whichever is quicker.

On this part the ball finish drops from 8:44 to 7:09 (-18 %), and the setup from 28:37 to 27:02.
The finish's cutting path shrinks from 7,420 to 5,537 mm (-25 %). The rows cross the flats at
depth here (no extra lifts: 1 retract in both), so rapids hardly change. The finished surface is
the same: left3d's material left and gouge are identical to three decimals.

## Metrics (Makera Z1 post, engine estimate)

The ball finish alone (T2; roughing and waterline hidden, the same in both):

| | before (everywhere) | after (skip flats) |
| --- | --- | --- |
| ball finish op time | 8:44 | 7:09 |
| cutting path (mm) | 7,420 | 5,537 |
| plunge-feed descents (mm) / rapids (mm) | 289 / 63 | 289 / 37 |
| retracts | 1 | 1 |

The whole setup:

| | before | after |
| --- | --- | --- |
| program time | 28:37 | 27:02 |
| ops: rough3d / waterline / raster3d | 14:46 / 5:07 / 8:44 | 14:46 / 5:07 / 7:09 |
| cutting / plunge-feed descents / rapids | 23:27 / 1:21 / 1:43 | 21:52 / 1:21 / 1:43 |
| path length: cutting / descents / rapids (mm) | 20,783 / 396 / 4,193 | 18,901 / 396 / 4,167 |
| lifts after cutting | 128 | 128 |
| left3d max / mean left (mm) | 3.300 / 0.0041 | 3.300 / 0.0041 |
| left3d over 0.05 / 0.1 / 0.2 / 0.5 mm (cells) | 2,152 / 212 / 212 / 212 | 2,152 / 212 / 212 / 212 |
| gouge: CLI block sim / left3d (mm) | 0.0031 / 0.0033 | 0.0031 / 0.0033 |
| NC check issues | 0 | 0 |

`before_paths.png` / `after_paths.png` show the ball finish alone, at the same view and scale: the
rows stop at the flats in the after plot.

## Caveats (from the build session's measurements)

- It wins only where rows run wholly over flats. With the finish's range out to the block's sides,
  it saves nothing: every row then starts and ends on the sides' edge.
- Lifting over each flat instead of choosing the quicker crossing was twice as slow (18:47).
- The max left of 3.3 mm is the pocket's square corners, the same in both.
- Both setups warn of 6 straight plunges in the roughing and 16 rapid descents stopped short of
  uncut stock (the roughing is shared and the same in both).
- Not checked on the machine.

## App screenshots

I took these in the real app on the item's branch server, in headless Chromium under the PC lock, with the camera left where the project opens it, so every shot of a project shares one view. For each program:
- `<program>_app.png`: that program's operations alone, the others hidden
- `<program>_lastop_app.png`: its last operation alone, where the program has more than one
- `<program>_left.png`: the app's Material left view for that program alone, resimulated

In `app/`, project `skipflats_before_after.marcam`:
- after: `app/after_app.png`, `app/after_lastop_app.png`, `app/after_left.png`
- before: `app/before_app.png`, `app/before_lastop_app.png`, `app/before_left.png`
