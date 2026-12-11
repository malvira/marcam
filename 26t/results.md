# Survey item 26t: choosing the roughing tools, the tool-sequence wizard

Branch `feature/survey-26-tool-sequence` at 4c5cc5d, served on :8111 (version.txt v4.8.4-1-g4c5cc5d).
I built the CLI and my block-simulation tool from a clean `git archive` of 4c5cc5d. The wizard is
CLI-only; there is no app control for it.

The part is `tests/fixtures/tool_sequence/tray.scad`: a 70 × 50 × 15 block with a 50 × 30 pocket,
10 deep, with 1.7 mm corners, and a slot 3.6 wide, 10 long and 10 deep off its right side. The
pocket is wide open for a big tool; only the 3.175 reaches the corners and the slot. The
tools are T1 6 mm, T2 4 mm and T3 3.175, all flat. The operation is an adaptive 3D roughing:
stepover 0.6 for T3, 3 mm a level, 0.2 left.

## The wizard, run

```
marcam wizard tool-sequence proj/wiz_in.toml --setup before --op rough --tools 1,2,3 --out proj/wiz_out.toml
```

It took 16 s and printed what `wizard_output.png` shows:

```
chosen: T1 then T3         10 min 48 s, 2100 cells over 0.5 mm
        T3                 13 min 11 s, 2291 cells over 0.5 mm
        T2 then T3         13 min 20 s, 2048 cells over 0.5 mm
        T1 then T2 then T3   12 min 53 s, 2188 cells over 0.5 mm
```

All four lines match the build session's figures.

**How it chooses** (`wizards.rs`):
- It tries every sequence that ends with the smallest tool, biggest first, the rest as rest
  roughing. The stepover is scaled by each tool's diameter: 1.134 for T1, 0.756 for T2.
- Each sequence is planned, timed and simulated at 0.1 mm.
- Any sequence that leaves no more cells over 0.5 mm than the smallest tool alone, give or take
  2 % and 50 cells (2,291 × 1.02 + 50 = 2,386), counts as good enough.
- Of those, the fastest wins.

So leaving less isn't weighed at all once a sequence passes. All three multi-tool sequences pass
here, and T1 then T3 is the fastest.

The project the wizard writes plans to the same G-code as the fixture's "after" setup, comments
aside. That is with the wizard's unrounded stepover 1.1338…; the fixture has 1.134.

## Every candidate (`metrics.json`)

I planned each candidate as its own setup in my copy of the project (`work/proj/cands.toml`) and
simulated it with the branch's block simulation at 0.1 mm, tolerance 0.02, as the wizard does:

| sequence | time | cutting / tool changes | cells over 0.5 mm | mean left (mm) | tool changes | NC lines | path (cut / rapid, mm) |
| --- | --- | --- | --- | --- | --- | --- | --- |
| T3 alone (before) | 13:11 | 12:04 / 1:03 | 2,291 | 0.1433 | 1 | 16,401 | 13,281 / 238 |
| **T1 → T3 (chosen, after)** | **10:48** | 8:34 / 2:06 | **2,100** | 0.1416 | 2 | **7,881** | 9,244 / 453 |
| T2 → T3 | 13:20 | 11:06 / 2:06 | 2,048 | 0.1377 | 2 | 12,416 | 12,084 / 469 |
| T1 → T2 → T3 | 12:53 | 9:31 / 3:09 | 2,188 | 0.1392 | 3 | 8,244 | 10,303 / 676 |

All four have 0 NC-check issues, a clear holder check and no gouge (0 cells, at 0.1 mm and in the
CLI run's own check). **Max left** reads 10 mm in all four. That is the vertical walls and the
slot's end (below), so it doesn't separate them.

## Is the chosen one the best trade?

Yes. T1 then T3 is 2:23 (18 %) faster than T3 alone and leaves 8 % fewer cells over 0.5 mm. Its
program is half the lines.

T2 then T3 leaves 52 cells fewer (2.5 %) but takes 2:32 more. T2's own adaptive pass (10:46) is
slow: it is not much bigger than T3 and it clears the whole pocket at a 0.756 stepover. Adding T2
between T1 and T3 costs a third tool change (63 s on the Z1 estimate) for 88 more cells, not fewer.

What the cells over 0.5 mm are (`left_maps.png`) makes the 2,048-2,291 spread look smaller still:
- **Wall band, about 1,560-1,800 cells:** almost all of the cells sit along the pocket's and the
  slot's vertical walls. The 0.2 mm leave on a vertical wall stands the full 10 mm over the
  floor in the cells on the wall line. That is the leave itself, not missed material, and how
  many cells it covers depends on how each path's last pass falls against the grid.
- **Slot end, 340-450 cells:** a crescent of uncut stock at the slot's rounded end, in all four.
  The end's radius (1.7) is smaller than the 3.175's radius plus the leave (1.79), so no tool
  here reaches it.
- **Elsewhere:** only 5-18 cells inside the pocket.

The difference the wizard's threshold sees between candidates is mostly grid noise on the wall
lines. Fastest-among-acceptable is the right rule for this part. The 2 % + 50-cell tolerance
absorbs that noise; a stricter "least left" rule would have picked T2 → T3 for nothing.

## Files

- `wizard_output.png`: the wizard's command and output, rendered.
- `left_maps.png`: the block simulation's left for the four sequences, same scale, with a
  close-up of the slot and pocket corner.
- `before_paths.png`, `after_paths.png`, `c23_paths.png`, `c123_paths.png`: toolpaths, same view
  and scale.
- `metrics.json`: all numbers, with the wizard's text and the block simulation per sequence.

## Caveats

- The T2 → T3 and T1 → T2 → T3 setups are mine, built from the wizard's rules (stepover scaled by
  diameter, the later tools as rest roughing). Their times and counts match the wizard's printout
  exactly.
- The tool-change time (about 63 s each) is the Z1 estimate's. On a machine with an automatic
  changer it is shorter, which would narrow T1 → T2 → T3's gap. It is still slower than T1 → T3
  without a change.
- Not checked on the machine.

## App screenshots

I took these in the real app on the item's branch server, in headless Chromium under the PC lock, with the camera left where the project opens it, so every shot of a project shares one view. For each program:
- `<program>_app.png`: that program's operations alone, the others hidden
- `<program>_lastop_app.png`: its last operation alone, where the program has more than one
- `<program>_left.png`: the app's Material left view for that program alone, resimulated

In `app/`, project `tool_sequence_before_after.marcam`:
- after: `app/after_app.png`, `app/after_lastop_app.png`, `app/after_left.png`
- before: `app/before_app.png`, `app/before_left.png`
