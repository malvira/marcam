# Survey item 44t: thin walls, a contour's regions a level at a time (`order = "level"`)

Branch `feature/survey-44-thin-walls` at bf01aa0, served on :8106 (version.txt v4.8.2-3-gbf01aa0).
I built the CLI and my tools from a clean `git archive` of bf01aa0.

The part is `tests/fixtures/thin_walls/tube.scad`: a 40 × 40 square tube with a 36 × 36 bore, so
its walls are 2 mm thick and 12 mm tall, in a 50 × 50 × 15 block. One contour with a 3.175 flat,
1.5 mm a level, has two regions: round the tube's outside, and inside its bore (the bore's core
is left standing, as a contour leaves it).
- **before:** advanced Order: **Region** (as it was). The outside goes to its full depth, then the
  bore.
- **after:** Order: **Level**. Every region's level is cut before any region goes deeper.

## What changed

The cut is the same; only its order changes. Both programs have 2,432 mm of cutting and 24 mm of
plunge-feed descents. The order adds 537 mm of rapids, moving between the two regions at each
level: 9 s, 4:31 → 4:40. Both match the build session.

The gain is the wall's stiffness while it is cut, which the simulation can't show. `order.png`
shows it as the program runs:
- **left:** the wall height cut on one side only, against progress through the cutting path
- **right:** the wall's section at 12, 25, 50, 75 and 100 % of the path, with the stock still
  standing beside it on each side

**Before:** the outside goes down a level at a time, so the wall stands one-sided up to **12 mm**
at the halfway point. Then the bore brings it back down. Through the second half the 2 mm wall is
a free-standing 6:1 fin, cut from its open side.

**After:** the wall is never cut more than **1.5 mm** (one level) deeper on one side than the
other. The bore side catches up at each level, so at most a level's height stands one-sided
before the other side is cut.

## Metrics (Makera Z1 post, engine estimate)

| | before (Region) | after (Level) |
| --- | --- | --- |
| program time | 4:31 | 4:40 |
| cutting / plunge-feed descents / rapids | 3:04 / 0:14 / 0:10 | 3:04 / 0:14 / 0:19 |
| path: cutting / descents / rapids (mm) | 2,432 / 24 / 442 | 2,432 / 24 / 979 |
| lifts after cutting | 16 | 16 |
| most wall height cut on one side only | 12.0 mm | 1.5 mm |
| 3D gouge, simulate_block_job (0.05 mm cells / 0.025 mm) | 0.0002 / 0.0000 mm, 0 cells | 0.0002 / 0.0000 mm, 0 cells |
| CLI run gouge check (3D, 0.208 mm cells) | 0.0000 | 0.0000 |
| holder/shank: near misses within 0.5 mm (no collision) | 10 | 10 |
| left3d over 0.05 mm (points) / max | 6 / 12.0 mm | 6 / 12.0 mm |
| NC check issues | 0 | 0 |

## Files

- `order.png`: the wall's one-sided height against program progress, plus the section panels.
- `before_paths.png` / `after_paths.png`: toolpaths in plan and side view, same scale.
- `metrics.json`: all numbers, with the order trace.

## Caveats

- **What the figure is:** it is from the G-code alone. Each cutting move is classed as the
  outside's or the bore's by its distance from the tube's centre, and I tracked the deepest Z each
  side has reached. It shows the order, not a force or deflection model: whether 12 mm one-sided
  chatters or bends on a given wall is a machine test.
- **left3d's 12 mm:** the same 6 points read 12 mm in both programs, at the groove's rounded
  outer corners near the block's corners, e.g. (2.15, 2.45). The build session traced it to a grid
  artefact: the cells are centred on the edge circle of the tool's sweep, 0.05 µm outside it. No
  real sliver stands there, and the order doesn't change it.
- **Near misses:** the 10 holder/shank near misses within 0.5 mm are the same count in both
  programs.
- **Tabs:** with tabs, the contour cuts by region (per the branch).
- Not checked on the machine.

## App screenshots

I took these in the real app on the item's branch server, in headless Chromium under the PC lock, with the camera left where the project opens it, so every shot of a project shares one view. For each program:
- `<program>_app.png`: that program's operations alone, the others hidden
- `<program>_lastop_app.png`: its last operation alone, where the program has more than one
- `<program>_left.png`: the app's Material left view for that program alone, resimulated

In `app/`, project `thin_walls_before_after.marcam`:
- after: `app/after_app.png`, `app/after_left.png`
- before: `app/before_app.png`, `app/before_left.png`
