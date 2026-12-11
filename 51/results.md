# Survey item 51: rotary pocket, a pass along every wall (`walls = "pass"`)

Branch `feature/survey-51-wall-pass` at **140a7fc** (the fix for the two missing passes), served on
:8105 (version.txt v4.8.2-4-g140a7fc). The first run, on 2b19bfc, is kept in `51/v1/`. I built the
CLI and my tools from a clean `git archive` of each commit and changed nothing in the worktree.

The part is item 17's wider-rib bar: 20 mm across, a groove from X -12 to -28 down to radius 7,
and four 5 mm ribs at A 45, 135, 225 and 315 (`tests/fixtures/wall_pass/ribs.scad`). The project
is `wall_pass_before_after.marcam`: a rotary pocket with a 3.175 flat, step 1 mm, stepover 0.3.
- **before:** advanced Walls: **Current** (clearing alone, as it was)
- **after:** Walls: **Pass**, a pass along every wall at each level with the tool touching it

## What changed

The clearing alone reaches a wall only to within a cell of its grid (0.4 mm for this tool), and
where its cells fall against a wall moves with where the level starts. So the stock on the walls
varies by up to 0.8 mm. The pass runs along each wall at each level, touching it.

At 140a7fc, for 2:37 more (5:45 → 8:22):
- left3d points over 0.5 mm: 29,696 → **21**
- points over 0.2 mm: 51,825 → 22,252
- most left: 1.30 → **0.70 mm**

All four match the build session's figures. The program has all **24 of 24** rib-wall passes: Z 9,
8 and 7 on both walls of all four pockets, read from the G-code (G1 runs along X at one A). At
2b19bfc the A 180 pocket was missing two of them (`v1/results.md`). The four pockets now come out
alike: 1,180 to 1,653 stock-surface points over 0.5 mm each, most left 0.88 to 0.92 mm.

## Metrics (Makera Z1 post, engine estimate)

| | before (Current) | after (Pass), 140a7fc | v1 after, 2b19bfc |
| --- | --- | --- | --- |
| program time | 5:45 | 8:22 | 8:07 |
| cutting / plunge-feed descents / rapids | 3:17 / 0:00 / 1:24 | 3:46 / 0:36 / 2:57 | 3:40 / 0:33 / 2:51 |
| path: cutting / descents / rapids (mm) | 1,986 / 0 / 449 | 2,380 / 52 / 872 | 2,309 / 48 / 831 |
| lifts after cutting | 16 | 37 | 36 |
| A travel (deg) / reversals | 8,351 / 724 | 9,048 / 751 | 8,756 / 735 |
| left3d max left (mm) | 1.300 | 0.700 | 1.100 |
| left3d over 0.05 / 0.1 / 0.2 / 0.5 mm | 58,616 / 56,197 / 51,825 / 29,696 | 38,106 / 33,489 / 22,252 / 21 | 44,498 / 39,794 / 28,801 / 6,393 |
| stock-surface points over 0.5 mm (left map) | 51,866 | 5,829 | 17,730 |
| rib-wall passes found in the G-code | none | 24 of 24 | 22 of 24 |
| gouge: CLI run check / left3d undercut | 0.0000 / 0 | 0.0000 / 0 | 0.0000 / 0 |
| NC check issues | 0 | 0 | 0 |

This part is rotary. The 3D gouge check of main's block simulation (`simulate_block_job` /
`deviation3_mesh`) is for vise setups. So the rotary gouge readings are the CLI run's per-move
check and left3d's undercut, both zero. v1 also read 0 cells over 0.02 mm in `simulate` at its
finest grid.

## Where the remaining 0.70 mm sits, and why

`left_map.png` unrolls the stock-surface left map: X against the A that brings the spot under the
tool, before / after / difference. `left_where.png` marks the after's points over 0.5 and over
0.6 mm, plus a section of all four pockets overlaid.

Every one of the 5,829 stock-surface points left over 0.5 mm is in an **inside corner where a rib
wall meets the groove's end wall** (X -12 or -28). Each is within 1.7 mm of both walls; the median
is 0.7 mm from the rib wall and 0.8 mm from the end wall. The 0.70 mm maximum is left3d's point at
X -12.7, at the top of the rib (radius 10), by the end wall at X -12.

The wall pass can't reach those corners. It runs along X beside each rib wall, and the end wall's
pass runs round A beside it. Both are made with the 3.175 flat, so each inside corner keeps the
tool's 1.59 mm radius in plan. That is up to 1.59 × (√2 − 1) ≈ 0.66 mm across the corner's
diagonal, plus what the step leaves, and it matches the 0.6-0.7 mm read there. Only a smaller tool
(a rest pass) takes it; no pass of this tool can.

## Files

- `left_map.png`: unrolled left map, before / after / difference.
- `left_where.png`: the after's thickest points marked, plus the overlaid section.
- `before_paths.png` / `after_paths.png`, `before_axes.png` / `after_axes.png`: toolpaths and
  A along the program.
- `metrics.json`: all numbers, with the per-rib and per-region counts.
- `v1/`: the 2b19bfc package (857a944), with the two missing passes.

## Caveats

- The two counts differ in kind. left3d counts part points; my left map counts stock-surface
  vertices at 0.1 mm. They agree in direction.
- The engine notes feeds up to F6548 in both programs (the Z1 caps at 4000), as in item 17.
- This "before" is not byte-identical to item 17's wide-rib "before": the branch is from a newer
  main.
- Not checked on the machine.

## App screenshots

I took these in the real app on the item's branch server, in headless Chromium under the PC lock, with the camera left where the project opens it, so every shot of a project shares one view. For each program:
- `<program>_app.png`: that program's operations alone, the others hidden
- `<program>_lastop_app.png`: its last operation alone, where the program has more than one
- `<program>_left.png`: the app's Material left view for that program alone, resimulated

In `app/`, project `wall_pass_before_after.marcam`:
- after: `app/after_app.png`, `app/after_left.png`
- before: `app/before_app.png`, `app/before_left.png`
