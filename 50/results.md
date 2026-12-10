# Survey item 50: a G-code operation (verbatim lines between operations)

Branch `feature/survey-50-gcode-op` at 961e263, served on :8102. I built the CLI from that worktree
into my own target directory. Its `after.nc` is byte-identical to the build session's. The part is
item 48's `slotplate.scad`: a 60 x 40 x 12 plate with a peanut pocket 6 mm deep, cut out of the
block with a 6 mm flat. The project is `tests/fixtures/gcodeop/gcode_before_after.marcam`.

## What changed

Main already posts custom toolpaths `verbatim`, but it refused one with no feed moves ("the program
has no feed moves"). So a stop to check the pocket before the cut-out meant two programs, each with
its own start and tool change. Now a verbatim custom operation may be lines alone: here
`M0 (check the pocket)`. It is written where the operation stands, between the pocket and the
contour. Without `verbatim` such an operation is still refused.

## Program structure (after.nc, 718 lines)

| lines | content |
| --- | --- |
| 1-3 | header comments: program, tool, work zero |
| 6-7 | `T1 M6`, `M3 S12000` (one start, one tool change) |
| 10-634 | `(--- pocket [outline] ---)`: 626 moves, ending with `G0 Z5.000` (the pocket's last retract) |
| 635-636 | `(custom toolpath: its own lines, as given)` and `M0 (check the pocket)` |
| 637-715 | `(--- contour ---)`: 79 moves, starting `G0 Z5.000`, `G0 X14.975 Y2.000` |
| 716, 718 | `M5`, `M30` |

The M0 lands where expected: after the pocket's last move and its retract to the safe Z, before
the contour's first move, with the tool clear of the part. The moves on each side are the same as
in the two before programs. The pocket's 626 moves are identical to `before_a.nc`, and the
contour's 79 moves to `before_b.nc` (which has one more opening move, its own `G0 Z5`).
`program_structure.png` plots Z along the NC lines of all three files, marking the tool change,
the op starts, the M0 and M30.

## Metrics (Makera Z1 post, engine estimate)

| | before: program 1 (pocket) | before: program 2 (cut-out) | before: total | after: one program |
| --- | --- | --- | --- | --- |
| program time | 2:56 | 2:25 | 5:21 | 4:19 |
| tool changes / starts (1:03 each on the Z1) | 1 | 1 | 2 | 1 |
| path: cutting / descents / rapids (mm) | 1,580 / 0 / 641 | 1,262 / 12 / 149 | 2,842 / 12 / 790 | 2,842 / 12 / 787 |
| retracts | 21 | 6 | 27 | 27 |
| NC check (`marcam run`, the project's plunge 300) | 0 issues | 0 issues | 0 | 0 issues |
| `marcam verify` bare (default plunge limit 60) | 0 | 6 (the contour's F300 plunges) | 6 | 6 (the same 6) |
| gouge (block sim) | 0 | 0 | 0 | 0 |

The result is 1:02 quicker and one file instead of two: one start and tool change fewer.

## Files

- `program_structure.png`: Z along the NC lines for before program 1, before program 2 and after,
  with the M0 marked in red.
- `<program>_paths.png`: toolpaths, at the same view and scale.
- `metrics.json`: all numbers.

## Caveats

- After the M0 the program does not re-issue `M3`: it relies on the controller keeping the spindle
  state through a pause. Check how the Z1 handles `M0` (spindle kept or stopped on resume) before
  relying on it.
- The bare `verify` flags the contour's F300 plunges against its default 60 mm/min limit, in both
  before and after. `marcam run` checks against the project's own plunge feed and reports 0.
- No app shots yet (queued). Not run on the machine.

## App screenshots

I took these in the real app on the item's branch server, in headless Chromium under the PC lock, with the camera left where the project opens it, so every shot of a project shares one view. For each program:
- `<program>_app.png`: that program's operations alone, the others hidden
- `<program>_lastop_app.png`: its last operation alone, where the program has more than one
- `<program>_left.png`: the app's Material left view for that program alone, resimulated

In `app/`, project `gcode_before_after.marcam`:
- after: `app/after_app.png`, `app/after_lastop_app.png`, `app/after_left.png`
- before_a: `app/before_a_app.png`, `app/before_a_left.png`
- before_b: `app/before_b_app.png`, `app/before_b_left.png`
