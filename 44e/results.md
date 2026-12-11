# Survey item 44e: engraving projected onto the part (`project = true`)

Branch `feature/survey-44-projected-engrave` at 22dccf4, served on :8114 (v4.8.5-1-g22dccf4).
I built the CLI and my tools from a clean `git archive`.

**The part:** `tests/fixtures/projected_engrave/arch.scad`, a 60 × 30 block whose top is an R60
cylinder along Y. Z0 is at X30, falling about 8 mm to the ends.

**The stock:** `arch_stock.scad`, the same arch 0.5 mm higher.

**The cut:** "MARCAM 44" engraved 6 mm high and 0.3 deep with the 30° × 0.2 mm engraving V, at
F300 with plunge F60. Before and after differ only in the advanced "Project onto the part":
- **before:** off, so every stroke runs at Z-0.3 below the flat top.
- **after:** on, so each point is cut 0.3 below where the tool rests on the part.

## Result

| | before | after |
| --- | --- | --- |
| program | 112 lines, 1:49 | 131 lines, 2:01 |
| cutting / plunge-feed descents / rapids | 0:27 / 0:14 / 0:06 | 0:27 / 0:25 / 0:06 |
| path (cut / descents / rapid, mm) | 132 / 14 / 171 | 133 / 25 / 192 |
| lifts | 11 | 11 |
| NC check issues | 0 | 0 |
| **engraving points 0.3 ± 0.05 below the arch** | **11 %** | **100 %** |
| points in the air over the part | 75 % | 0 % |
| depth below the arch, min / mean / max (mm) | -4.08 / -1.27 / 0.30 | 0.2996 / 0.3018 / 0.3056 |
| 3D gouge (`simulate_block_job` 0.05 / 0.025 mm) | 0 cells | 0 cells |

**Points.** I sampled every 0.05 mm along each horizontal or projected feed move; plunges and
lifts are left out. The depth below the arch is `(-60 + √(3600 - (x-30)²)) - Z` at each point.

**Differences from the build session's numbers.** It reported 133 lines and 1:51 for the after,
and 4 % → 100 % within the band, with 79 % in the air before. My run of 22dccf4 gives 131 lines
and 2:01, and 11 % / 75 %.
- **The time:** the after's extra 12 s is in the plunge-feed descents (14 → 25 mm at F60). Each
  stroke now goes down to the arch, which is lower than Z0 away from the middle.
- **The percentages:** these depend on how the points are sampled. I count the band as
  0.25-0.35 mm.

## Plots

- `section.png`: a side section over all Y.
  - **Top panel:** the tip's Z against the arch and the stock top.
  - **Bottom panel:** the depth below the arch along X.
  - **Before:** only X 20-40 lies under the stock top, and only X 26-36 reaches into the part.
    Towards the ends the tip runs up to 4.1 mm in the air.
  - **After:** the depth is a flat line at 0.30 mm right across, X 7.5 to 51.5.
- `carve_top.png`: the strokes from above, coloured by depth below the arch.
  - **Before:** only the middle letters ("CAM") reach the part.
  - **After:** every letter is at the same depth.
- `before_paths.png` / `after_paths.png`: the toolpaths.

## Checks

- **Depth stays within the asked 0.3 mm.** The deepest point is 0.3056 mm. The 0.006 over is the
  0.2 mm chords lying just under the convex arch (sagitta 0.2² / (8 × 60) ≈ 0.0001 per chord,
  plus the drop-cutter's own sampling). Nothing goes deeper than 0.35, so the V is 0.3 deep and
  about 0.36 wide at most.
- **No gouge.**
  - The 3D block check finds no cell over tolerance at 0.05 or 0.025 mm cells, in both programs.
  - The CLI's own check reads 0.0146 / 0.0193 mm below the part at 0.25 mm cells, unflagged.
  - Both checks count the engraving as wanted, so they don't see the 0.3 mm cut.
  - The material left reads 0.60 max and 0.52 mean in both: the stock's 0.5 mm over the arch,
    which no roughing in this project removes.
- **On a slope.** The arch's slope at the text's ends (X 7.5 and 51.5) is 22°. The V's flank is
  75° from horizontal, so the tip, not the flank, rests on the part. Projecting the tip there is
  right.

## Caveat

The stock is 0.5 mm over the part, so in the after the engraving is 0.8 mm deep in the stock
until something finishes the top. That is the fixture's choice: "0.3 below the part". If the
engraving is meant to be cut before the finishing pass, the same option would need to project
onto the stock instead.

## Files

- `section.png`
- `carve_top.png`
- `before_paths.png` and `after_paths.png`
- `metrics.json`
- `app/`: when the capture has run.

## App screenshots

I took these in the real app on the item's branch server, in headless Chromium under the PC lock, with the camera left where the project opens it, so every shot of a project shares one view. For each program:
- `<program>_app.png`: that program's operations alone, the others hidden
- `<program>_lastop_app.png`: its last operation alone, where the program has more than one
- `<program>_left.png`: the app's Material left view for that program alone, resimulated

In `app/`, project `projected_engrave_before_after.marcam`:
- after: `app/after_app.png`, `app/after_left.png`
- before: `app/before_app.png`, `app/before_left.png`
