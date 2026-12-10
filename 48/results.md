# Survey item 48: slot feed on full-width passes, contour ramps (`slot_feed`, `ramp`)

Branch `feature/survey-48-slotfeed` at d75ea4e, served on :8100. I built the CLI from that
worktree into my own target directory. Its three programs are byte-identical to the build
session's. The part is `tests/fixtures/slotfeed/slotplate.scad`: a 60 x 40 x 12 plate with a
peanut pocket 6 mm deep, cut out of the block with a 6 mm flat, step-down 2 mm, pocket stepover
0.5 D. The project is `slot_before_after.marcam`:
- **before:** as it was, F1000 everywhere, the contour plunging at each level.
- **matched:** as it was, but F600 everywhere, the same load on the slots as after.
- **after:** F1000 with `slot_feed = 0.6` (full-width passes at F600), and the contour ramping
  down along itself at 3 deg.

## What changed

The pocket now marks each loop segment that is cut at full width and runs it at 0.6 of the feed.
The contour, which is all full width, runs at that share too. It also ramps down along itself, a
whole lap at each depth, instead of plunging straight in.

`feed_map.png` shows the result. The pocket's first loops round each lobe and the whole contour go
to F600, and the outer pocket loops stay at F1000.

Against the code as it was at the same slot load (matched), the program is 24 s quicker (6:10 to
5:46, -6.5 %), with no straight plunges (6 to 0) and 5 fewer lifts. Against "before" at its own
F1000 it is 1:27 slower: what it buys there is 40 % less load on the full-width passes. Peak width
x feed falls from 8.5k to 5.7k mm2/min, and the full-width cutting at F1000 drops from 1,235 mm to
1 mm.

## Metrics (Makera Z1 post, engine estimate)

| | before (F1000) | matched (F600 everywhere) | after (slot_feed 0.6, ramp 3 deg) |
| --- | --- | --- | --- |
| program time | 4:19 | 6:10 | 5:46 |
| ops: pocket / contour | 2:56 / 1:22 | 3:58 / 2:12 | 3:17 / 2:29 |
| cutting / plunge-feed descents / rapids | 2:54 / 0:02 / 0:20 | 4:45 / 0:02 / 0:20 | 4:26 / 0:00 / 0:17 |
| path length: cutting / descents / rapids (mm) | 2,842 / 12 / 787 | 2,842 / 12 / 787 | 3,063 / 0 / 680 |
| lifts after cutting / rapid climbs to the safe height | 27 / 28 | 27 / 28 | 22 / 23 |
| straight plunges into material | 6 | 6 | 0 |
| full-width cutting (level moves) and its feed | 1,235 mm at F1000 | 1,235 mm at F600 | 912 mm at F600, 1 mm at F1000 |
| peak width x feed (mm2/min) | 8,499 | 5,100 | 5,668 |
| mean engagement angle, cutting (deg; nominal 90 at 0.5 D) | 138 | 138 | 138 |
| cutting over 120 deg / full slot (mm) | 1,294 / 1,287 | 1,294 / 1,287 | 1,296 / 1,165 |
| gouge, CLI block sim (mm) | 0 | 0 | 0 |
| NC check issues | 0 | 0 | 0 |

Sources for the engagement rows:
- Full-width and width x feed rows: the build session's
  `survey-work/tools/engage_feed.py <nc> 3 -5 85 -15 65` (2D per level, 0.05 mm grid).
- Angle rows: `tools/engage_ang.py` with `ENG_R=3 ENG_AE=3 ENG_BOUNDS=-5,85,-15,65`.

The engagement geometry hardly changes: the path is the same but for the ramps. Mean engagement is
high in all three because a cut-out contour and a pocket's first loop are full slots by nature.
The change is in the feed those slots run at, not their width. In both scripts a ramp's material
is counted at the level it reaches.

## Files

- `feed_map.png`: every cutting move coloured by its programmed feed, top view, all three programs;
  black triangles mark straight plunges.
- `before_paths.png`, `matched_paths.png`, `after_paths.png`: toolpaths, at the same view and
  scale.
- `metrics.json`: all numbers, with engagement and the engage_feed output.

## Caveats

- left3d reads a "gouge" of 11.5 mm in a few 0.1 mm cells: 12 cells in before and matched, 16 in
  after. The CLI's block-sim gouge check reads 0 in all three. This looks like the cut-out contour
  going through the full plate at its outline (cells with no part beneath), not a cut into the
  part, but I have not located the cells.
- left3d's max left of 6.0 mm is a one-cell band at the pocket's outline (for example Y 13.15),
  the same in all three.
- Not checked on the machine. No app screenshots yet (queued).

## App screenshots

I took these in the real app on the item's branch server, in headless Chromium under the PC lock, with the camera left where the project opens it, so every shot of a project shares one view. For each program:
- `<program>_app.png`: that program's operations alone, the others hidden
- `<program>_lastop_app.png`: its last operation alone, where the program has more than one
- `<program>_left.png`: the app's Material left view for that program alone, resimulated

In `app/`, project `slot_before_after.marcam`:
- after: `app/after_app.png`, `app/after_lastop_app.png`, `app/after_left.png`
- before: `app/before_app.png`, `app/before_lastop_app.png`, `app/before_left.png`
- matched: `app/matched_app.png`, `app/matched_lastop_app.png`, `app/matched_left.png`
