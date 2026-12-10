# Survey item 36, part 2: Flip wizard register by dowel holes (`register = "dowels"`)

Branch `feature/survey-36-flip` at 33f8b08, served on :8091. I built the CLI from that worktree
into my own target directory. Part 1 (the flip wizard) is in `36/results.md`. The project is
`tests/fixtures/flip/flip_register_before_after.marcam`:
- **before:** a first side (pocket, cut-out stopped at the part's bottom), then the block turned
  over about X and faced. Only the vise's X stop and the jaw locate it.
- **after:** the same, plus two dowel holes drilled through the block with the first side. The
  flipped setup's first program drills 1 mm into the same two places as a register check.

## What changed

`register = "dowels"` puts two holes through the block on the flip axis, in the block's middle in
Y (which the turn about X keeps), halfway into the margins left and right of the part. Pins in the
holes, into a fixture plate or a sacrificial board, put the turned block back without trusting
the vise stop and the squareness of the block's sawn edges. The flipped side's first program,
"Register check: 1 mm into the dowel holes", cuts air when the block is back where it was. If it
bites, the block has moved.

## Registration numbers

| | first side: dowel holes | flipped side: register check |
| --- | --- | --- |
| hole 1 (X, Y) | -2.500, 15.000 | -2.500, 15.000 |
| hole 2 (X, Y) | 42.500, 15.000 | 42.500, 15.000 |
| depth | 12.5 mm, through the 12 mm block, pecked 1 mm at F60 | 1.0 mm at F60 |
| offset between the sides' hole positions | 0.000 mm (Y 15 is the block's middle, -5..35, kept by the turn) | |

The branch test `register_dowels_go_on_the_flip_axis_beside_the_part` passes on my build (0.07 s).
It checks the following:
- the holes are at the block's Y middle and the margins' middles, [[-2.5, 15], [42.5, 15]]
- the holes go through the block (depth over 12 mm)
- the flipped register op uses the same points
- every program plans
- the wizard refuses when there is too little block beside the part

Its notes:
- "vise_dowels: two holes through the block on the flip axis (Y 15.000) at X -2.500 and 42.500"
- "vise_flip_register: the flipped block checked at the dowel holes first, its own program: it
  cuts nothing when the block is back where it was"
- "vise_flip: the block turned over about X (Y mirrored, X kept ...), faced 4.000 down to the
  part's old bottom"

## Metrics (Makera Z1 post, engine estimate)

| | before: first side | before: flipped | after: first side (+ dowels) | after: register check | after: flipped |
| --- | --- | --- | --- | --- | --- |
| program time | 4:13 | 7:05 | 4:58 | 1:09 | 7:05 |
| ops | pocket 1:58, contour 2:15 | face 7:05 | pocket 1:58, contour 2:15, drill 0:45 | drill 1:09 (1:03 of it the tool change) | face 7:05 |
| path: cutting / descents / rapids (mm) | 1,726 / 11 / 226 | 4,704 / 4 / 186 | 1,726 / 43 / 686 | 0 / 4 / 85 | 4,704 / 4 / 186 |
| retracts | 11 | 4 | 37 | 2 | 4 |
| NC check issues / gouge | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |

Total: 11:18 before against 13:12 after, so the register costs 1:54. Half of that is the check
program's own tool change. The gain is repeatability, which the simulation can't show: with the
vise stop alone, any error in the block's sawn edges moves the second side by that much.

## Files

- `before_paths.png`, `before_flip_paths.png`, `after_paths.png`, `after_flip_register_paths.png`,
  `after_flip_paths.png`: toolpaths.
- `metrics.json`: all numbers.

## Caveats

- On the after first side, the CLI's holder check reports "no collision, but 8 moves pass the
  shank or holder within 0.5 mm of the stock or the chuck (near miss; first at line 172)". That is
  the 12.5 mm dowel holes drilled with a 12 mm-flute 3.175 end mill, so check the stick-out before
  running it.
- The holes are 3.175 mm, the end mill's size, so pins must match: 1/8 in or a reamed fit.
- The build session found on the way that a drill with `peck = 0` never finishes planning
  (`three_axis::drill`'s loop). The page can't enter it (minimum 0.01); it is left for the bug-fix
  flow.
- Not checked on the machine.

## App screenshots

I took these in the real app on the item's branch server, in headless Chromium under the PC lock, with the camera left where the project opens it, so every shot of a project shares one view. For each program:
- `<program>_app.png`: that program's operations alone, the others hidden
- `<program>_lastop_app.png`: its last operation alone, where the program has more than one
- `<program>_left.png`: the app's Material left view for that program alone, resimulated

In `app/`, project `flip_register_before_after.marcam`:
- after: `app/after_app.png`, `app/after_lastop_app.png`, `app/after_left.png`
- after_flip: `app/after_flip_app.png`, `app/after_flip_left.png`
- after_flip_register: `app/after_flip_register_app.png`, `app/after_flip_register_left.png`
- before: `app/before_app.png`, `app/before_lastop_app.png`, `app/before_left.png`
- before_flip: `app/before_flip_app.png`, `app/before_flip_left.png`
