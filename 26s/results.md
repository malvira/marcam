# Survey item 26s: rest levels in adaptive 3D roughing (`rest_step`)

Branch `feature/survey-26-rest-levels` at aa69d3b, served on :8107 (version.txt v4.8.3-1-gaa69d3b).
I built the CLI and my tools from a clean `git archive` of aa69d3b.

The part is `tests/fixtures/rest_levels/terraces.scad`, 50 × 50 and 12 deep on a floor 10 down.
It has a low dome (an R 30 sphere cap, 7 high and 39 across) and a ramp rising 1 in 4 along
Y 46-50, cut from a block 25 deep. The roughing is adaptive 3D with a 3.175 flat, 3 mm a level,
0.2 mm left.
- **before:** advanced Rest levels **0** (as it was)
- **after:** Rest levels **0.5 mm**. After the 3 mm levels, levels 0.5 mm apart run between
  them, top down. Each clears only the cells whose material still stands more than its minimum
  above it.
- **reference:** the before op with a **0.5 mm step-down everywhere**. This setup is mine: I added
  it to my copy of the project (`project3.toml`, the "before" setup with step_down 0.5); it is not
  in the branch's fixture.

## What changed

A 3 mm level stops where the part rises above it, so on shallow slopes each level leaves a
terrace up to 3 mm thick. The rest levels cut those terraces back to what a 0.5 mm step-down
leaves, at about a quarter of its time:

| | before | after | reference |
| --- | --- | --- | --- |
| program time (Z1 estimate) | 16:23 | 31:38 | 1 h 50:00 |
| cutting / plunge-feed descents / rapids | 15:14 / 0:03 / 0:04 | 30:07 / 0:08 / 0:20 | 1:48:54 / 0:06 / 0:23 |
| path: cutting / descents / rapids (mm) | 16,170 / 9 / 192 | 29,712 / 26 / 904 | 104,978 / 18 / 1,185 |
| lifts after cutting | 4 | 20 | 20 |
| block sim 0.1 mm: cells left over 0.5 mm | 127,018 | 68,720 | 69,262 |
| cells left over 1 mm | 99,841 | 654 | 558 |
| cells left over 0.2 mm | 136,549 | 136,540 | 136,625 |
| mean left (mm) | 0.94 | 0.37 | 0.37 |
| 3D gouge (simulate_block_job, 0.1 mm / tol 0.02 and 0.05 mm / tol 0.005) | 0, 0 cells | 0, 0 cells | 0, 0 cells |
| CLI run gouge check (3D, 0.208 mm cells) / holder | 0.0000 / clear | 0.0000 / clear | 0.0000 / clear |
| NC check issues | 0 | 0 | 0 |

All three match the build session's figures exactly: 16:23 → 31:38, 127,018 → 68,720 and 0.94 →
0.37, reference 1 h 50, 69,262 and 0.37. At 0.05 mm cells the over-0.5 mm counts are 508,115 /
274,156 / 276,840, the same proportions. The cells over 0.2 mm hardly move, as expected with
0.2 mm left: what changes is how much stands above it.

## The staircase (`terraces.png`)

**Top row:** the block simulation's left over the part in plan, same scale (0-3 mm).
- **Before:** three bright rings on the dome and four sawtooth bands on the ramp, the 3 mm
  terraces.
- **After and the reference:** fine 0.5 mm rings, the two nearly the same.

**Bottom row:** sections through the dome (Y 21) and along the ramp (Y 48).
- **Before:** peaks of up to 2.7 mm at each level's edge, tapering down the slope.
- **After:** a 0.5 mm sawtooth that sits on the reference's line almost everywhere.

On the ramp's flat top (X 36-50 at Y 48), before leaves 2.0 mm and after 0.53 mm. That is where
the top's height falls between levels.

## Files

- `terraces.png`: the left in plan for all three, plus the two sections.
- `before_paths.png` / `after_paths.png` / `ref_paths.png`: toolpaths, same view and scale.
- `metrics.json`: all numbers, with the block simulation at both cell sizes.

## Caveats

- **Cells over 3 mm:** the same 468 cells read over 3 mm in all three (max 10 before, 8.53 after
  and in the reference). They are almost all along the ramp's vertical side face at Y 45.85-45.95,
  where the 0.2 mm leave keeps the tool off the face. The cells there take the floor as the part's
  top but keep the ramp's stock. It is the same face in all three and it is in the max-left
  figures. That is why the max isn't a useful comparison here; the counts and mean are.
- **Figure counts:** the titles in `terraces.png` count from the grid as I rounded it to 0.001 mm
  (126,990 / 68,608 / 69,150). The table is the tool's own count.
- **Times:** engine estimates, Z1 post. Not checked on the machine.

## App screenshots

I took these in the real app on the item's branch server, in headless Chromium under the PC lock, with the camera left where the project opens it, so every shot of a project shares one view. For each program:
- `<program>_app.png`: that program's operations alone, the others hidden
- `<program>_lastop_app.png`: its last operation alone, where the program has more than one
- `<program>_left.png`: the app's Material left view for that program alone, resimulated

In `app/`, project `rest_levels_before_after.marcam`:
- after: `app/after_app.png`, `app/after_left.png`
- before: `app/before_app.png`, `app/before_left.png`
