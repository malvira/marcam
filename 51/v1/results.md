# Survey item 51: rotary pocket, a pass along every wall (`walls = "pass"`) (v1, 2b19bfc: superseded by 140a7fc in 51/results.md)

Branch `feature/survey-51-wall-pass` at 2b19bfc (from main d35865e), served on :8105.

The build session was editing in the branch's worktree when I started (HEAD d35865e with
uncommitted changes). So I built the CLI and my tools from a clean `git archive` of 2b19bfc into
my own folder, and changed nothing in the worktree.

The part is item 17's wider-rib bar: 20 mm across, a groove from X -12 to -28 down to radius 7,
and four 5 mm ribs at A 45, 135, 225 and 315 (`tests/fixtures/wall_pass/ribs.scad`). The project
is `wall_pass_before_after.marcam`: a rotary pocket with a 3.175 flat, step 1 mm, stepover 0.3.
- **before:** advanced Walls: **Current** (clearing alone, as it was)
- **after:** Walls: **Pass**, which adds a pass along every wall at each level with the tool
  touching it

## What changed

The clearing alone reaches a wall only to within a cell of its grid (0.4 mm for this tool). Where
its cells fall against a wall moves with where the level starts, so the stock on the walls varies
by up to 0.8 mm. The pass runs along each wall at each level, touching it, so what's left on the
walls is even.

It works, for 2:22 more:
- left3d points over 0.5 mm: 29,696 → 6,393 (-78 %)
- points over 0.2 mm: 51,825 → 28,801
- most left: 1.30 → 1.10 mm

That confirms the build session's figures exactly, including the 5:45 → 8:07 and rapids 1:24 →
2:51.

## Metrics (Makera Z1 post, engine estimate)

| | before (Current) | after (Pass) |
| --- | --- | --- |
| program time | 5:45 | 8:07 |
| cutting / plunge-feed descents / rapids | 3:17 / 0:00 / 1:24 | 3:40 / 0:33 / 2:51 |
| path: cutting / descents / rapids (mm) | 1,986 / 0 / 449 | 2,309 / 48 / 831 |
| lifts after cutting | 16 | 36 (20 more: each wall pass is entered from above) |
| A travel (deg) / reversals | 8,351 / 724 | 8,756 / 735 |
| left3d max left (mm) | 1.300 | 1.100 |
| left3d over 0.05 / 0.1 / 0.2 / 0.5 mm | 58,616 / 56,197 / 51,825 / 29,696 | 44,498 / 39,794 / 28,801 / 6,393 |
| stock-surface points over 0.5 mm (left map, groove) | 51,866 | 17,730 |
| gouge: CLI run check / `simulate` ultra (0.025 mm × 1440) / left3d undercut | 0.0000 / 0.000 / 0 | 0.0000 / 0.000 / 0 |
| NC check issues | 0 | 0 |

This part is rotary. The 3D gouge check of main's block simulation (`simulate_block_job` /
`deviation3_mesh`) is for vise setups. So the rotary gouge readings here are the CLI run's
per-move check, `simulate` at its finest grid (0 cells over 0.02 mm) and left3d's undercut, all
zero.

## Where the remaining 1.10 mm sits, and why

`left_map.png` unrolls the stock-surface left map: X against the A that brings the spot under the
tool, before / after / difference. `left_where.png` marks the after's points over 0.9 and over
1.0 mm, plus a section of all four pockets overlaid.

The thick material is almost all in **one pocket, the one centred at A 180**:
- along its wall by the A 225 rib (A ≈ 195-200), X -13 to -21, 1 mm above the floor (stock
  radius ≈ 8, floor 7): a step one level high
- at its wall by the A 135 rib (A ≈ 157), at the top (radius 10) by the groove's end wall
  (X -13). That is left3d's maximum, 1.10 mm at X -13.1.

The other three pockets' matching walls are cleared to about 0.6 mm or less. The part is
four-fold symmetric, so this is not a reach limit. I read the after program's wall passes (G1
runs along X at one A):

| wall | passes at Z (tip radius) 9 / 8 / 7 |
| --- | --- |
| pocket A 0: A ≈ 12-19 and 341-348 | all three on both walls |
| pocket A 90: A ≈ 71-78 and 102-109 | all three on both walls |
| pocket A 270: A ≈ 251-258 and 282-289 | all three on both walls |
| pocket A 180, wall by the A 135 rib (A ≈ 160-168) | **8 and 7 only: no Z 9 pass** |
| pocket A 180, wall by the A 225 rib (A ≈ 192-199) | **9 and 8 only, plus a short Z 9 run: no Z 7 pass** |

So the wall pass can reach these spots. It is missing on those two walls of that one pocket:
- The top level is missing on one wall, which leaves the 1.10 mm at the top by the end wall.
- The bottom level is missing on the other, which leaves the 1 mm step along it.

Those are 2 of the 24 expected passes (4 pockets × 2 walls × 3 levels). It looks like a gap in
how the passes are found or joined for that pocket. The A 180 pocket is where a level's
unrolling starts or ends, which is item 17's seam territory. That is worth a look in the branch
before merge. With both passes present, the most left would likely drop to the other pockets'
level, about 0.9 mm at the end-wall corners.

Elsewhere, the remaining 0.5-0.9 mm sits:
- in a band along the groove's end walls (X -12.5 to -13, all round)
- in the corners where a rib wall meets an end wall, which the passes along X don't sweep and
  where the tool's 1.59 mm radius stays off the inside corner

## Files

- `left_map.png`: unrolled left map, before / after / difference.
- `left_where.png`: the after's thickest points marked, plus the overlaid section.
- `before_paths.png` / `after_paths.png`, `before_axes.png` / `after_axes.png`: toolpaths and
  A along the program.
- `metrics.json`: all numbers, with the per-rib and per-region counts.

## Caveats

- The two counts differ in kind. left3d counts part points; my left map counts stock-surface
  vertices at 0.1 mm. They agree in direction: -78 % and -66 % over 0.5 mm.
- The engine notes feeds up to F6548 in both programs (the Z1 caps at 4000), as in item 17.
- This "before" is not byte-identical to item 17's wide-rib "before": the branch is from a newer
  main. Its numbers match it to the point.
- Not checked on the machine.
