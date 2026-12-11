# Survey item 44f: text in a TrueType font (`marcam text-paths`)

Branch `feature/survey-44-truetype` at b12e13e, served on :8113 (version.txt v4.8.4-5-gb12e13e).
I built the CLI and my tools from a clean `git archive` of b12e13e.

The part is `tests/fixtures/font_text/plaque.scad`: an 80 × 20 × 6 plaque with a 6 mm line of
text V-carved on top. The bit is a 30° engraving V with a 0.2 tip; max depth 1.0, F300, plunge
F60.
- **before:** marcam's own single-stroke font, capitals only: "MARCAM 4-AXIS".
- **after:** "Marcam 4-axis" in DejaVu Sans. Its 17 outlines come from `marcam text-paths <font>
  --text "Marcam 4-axis" --height 6 --at 4,7`, pasted as the V-carve's paths.

## Result

| | before | after |
| --- | --- | --- |
| program | 6,175 lines, 29:27 | 5,010 lines, 22:30 |
| cutting / plunge-feed descents / rapids | 2:47 / 20:50 / 4:47 | 2:15 / 15:32 / 3:40 |
| lifts | 625 | 482 |
| deepest cut | Z-1.000 | Z-1.000 |
| NC check issues | 0 | 0 |
| 3D gouge, `simulate_block_job` 0.05 / 0.025 mm, tol 0.005 | 0 cells (max 0.005) | 0 cells (max 0.005) |

Both match the build session. The times differ only because the letters differ.

**The text paths are reproducible.** I ran `text-paths` myself on matplotlib's copy of
`DejaVuSans.ttf` with the same arguments. It printed 17 outlines identical to the project's to the
last decimal (max coordinate difference 0.0).

## The lettering (`carve_top.png`, `counters_closeup.png`)

`carve_top.png` is a top view of each carve, with the cut depth shaded. I swept a 30° V with a
0.2 tip along every feed move of the G-code on a 0.025 mm grid. The after's 17 glyph outlines are
drawn over it.

**Closed and nested correctly.** All 17 outlines are closed: first point = last.
- **Outer shapes:** 13 run clockwise and stand alone: each letter, the hyphen, and the i's stem and
  dot.
- **Counters:** 4 run counter-clockwise, each inside exactly one outer shape: the counters of the
  two a's in "Marcam", the a in "axis", and the 4.
- "Marcam 4-axis" has no e.

**Counters carved as islands, not filled.** Inside each counter the carve leaves 77-81 % of the
area at the surface. Only the V's flank from the surrounding stroke enters it, at most 0.38 mm
deep at its edge. `counters_closeup.png` shows the a and the 4: each counter stands as an island.

**Within the outlines and within the V.**
- Every cut reaches 1.0 mm at most, the max depth. The 30° V is 5.55 mm tall on its 3.175
  shank, so the cut is always in the V, never on the shank.
- 22 % of the after's cut cells lie just outside an outline, all within 0.099 mm of it. That is
  the tip's 0.1 mm radius: a flat-tipped V can't come to a point at the outline.

**The two fonts.**
- **Before:** single strokes, inked to a fixed width (`text_weight` 0.12), with chamfered corners
  and no counters to keep.
- **After:** the font's real shapes: mixed case, bowls and counters.
- DejaVu's strokes at 6 mm (about 0.7-0.8 mm) are close to the V's width at full depth (0.74 mm).
  So most of each stroke is cut to the full 1.0 mm.

## Notes

- **CLI gouge reading:** the CLI run's own gouge check, on the vise block at 0.333 mm cells, reads
  0.0199 mm for the after (0 for before) and doesn't flag it. The finer 3D check reads no cell
  over tolerance at 0.05 or 0.025 mm. So I read the 0.0199 as the coarse grid at the letters'
  edges, not a gouge.
- **The V-carve is plunge-bound, in both programs.** About 70 % of the time is plunge-feed
  descents at F60 (20:50 and 15:32), over 625 and 482 lifts. The beads in `carve_top.png` are
  those plunges. That is the V-carve strategy, unchanged by this branch, but it is where a faster
  V-carve would come from.

## Files

- `carve_top.png`: both carves from above, depth shaded, with the after's glyph outlines.
- `counters_closeup.png`: the a and the 4, with their counters standing.
- `before_paths.png` / `after_paths.png`: toolpaths.
- `metrics.json`: the run, the contour nesting, the counters, the containment and the 3D gouge.
- `app/`: the real-app shots in top view, when the capture has run.

## App screenshots

I took these in the real app on the item's branch server, in headless Chromium under the PC lock, with the camera left where the project opens it, so every shot of a project shares one view. For each program:
- `<program>_app.png`: that program's operations alone, the others hidden
- `<program>_lastop_app.png`: its last operation alone, where the program has more than one
- `<program>_left.png`: the app's Material left view for that program alone, resimulated

In `app/`, project `font_text_before_after.marcam`:
- after: `app/after_app.png`, `app/after_left.png`
- before: `app/before_app.png`, `app/before_left.png`

In `app_oblique/`:
- after: `app_oblique/after_app.png`, `app_oblique/after_left.png`
- before: `app_oblique/before_app.png`, `app_oblique/before_left.png`

**App shots in top view: not obtained.** The capture clicked the view cube's Top face, and the
camera reported straight down, (0, 0, 1). The app then refit the view when it selected each
program, so `app/` shows the usual oblique view.
- The app's status line confirms the 3D gouge reading: "824 cells cut below the part on purpose
  (engraving…) not counted", deepest gouge 0.020 mm.
- `carve_top.png` is the true top view of both carves.
- The first oblique set is kept as `app_oblique/`.
