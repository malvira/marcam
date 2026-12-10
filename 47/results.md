# Survey item 47: coastline links in 3D parallel finishing (`links = "coast"`)

Branch `feature/survey-47-coast` at cb2c506, served on :8099. I built the CLI from that worktree
into my own target directory. Its two programs are byte-identical to the build session's. The part
is `tests/fixtures/coast/horseshoe.scad`, a horseshoe boss with only its domed top picked, finished
by `raster3d` with a 3.175 ball, 0.5 mm stepover along X, across the horseshoe's notch. The project
is `coast_before_after.marcam`: setup "before" uses `links = "lift"` (the default, as it was) and
"after" uses `links = "coast"`.

## What changed

Before, where a pass left the picked faces (at the notch and at the ends) the tool lifted to the
safe height, moved over, and plunged at the plunge feed to the next pass. With `coast`, it goes
from where a pass leaves the faces to where the next one comes back at depth, along the shortest
way that stays on the faces. It does this only when that takes at most half the guessed time of
lifting.

The program gets 15 % quicker, 16:33 to 14:07:
- lifts: 224 to 124
- plunge-feed descents: 1,265 to 753 mm (4:11 to 2:28)
- rapids: 4,474 to 3,109 mm (2:14 to 1:27)

The cutting path grows only 52 mm, since the coast links are cutting moves. The finish passes
themselves, the gouge reading and the NC check (0 issues) are the same.

## Metrics (Makera Z1 post, engine estimate)

| | before (lift) | after (coast) |
| --- | --- | --- |
| program time | 16:33 | 14:07 |
| cutting / plunge-feed descents / rapids | 9:05 / 4:11 / 2:14 | 9:09 / 2:28 / 1:27 |
| path length: cutting / descents / rapids (mm) | 8,800 / 1,265 / 4,474 | 8,852 / 753 / 3,109 |
| lifts after cutting / rapid climbs to the safe height | 224 / 225 | 124 / 125 |
| G0 lines (build README) | 900 | 498 |
| gouge: CLI block sim / left3d (mm) | 0.0048 / 0.0049 | 0.0048 / 0.0049 |
| NC check issues | 0 | 0 |

`before_paths.png` / `after_paths.png` show the toolpaths, at the same view and scale (blue
cutting, orange plunge-feed descents, green rapids). The coast links show as blue links along the
dome where the lifts used to be.

## Caveats

- The share is 0.5: coasting only where it takes half the lift's guessed time. The build session
  found that allowing it whenever it is no slower (share 1.0) made the program 21:42, because the
  lift-time guess errs on the slow side.
- left3d's material left is not meaningful here: the finish runs on the raw block with no roughing,
  so every cell is "over" in both. Only its gouge reading is used.
- Not checked on the machine. No app screenshots yet (queued).

## App screenshots

I took these in the real app on the item's branch server, in headless Chromium under the PC lock, with the camera left where the project opens it, so every shot of a project shares one view. For each program:
- `<program>_app.png`: that program's operations alone, the others hidden
- `<program>_lastop_app.png`: its last operation alone, where the program has more than one
- `<program>_left.png`: the app's Material left view for that program alone, resimulated

In `app/`, project `coast_before_after.marcam`:
- after: `app/after_app.png`, `app/after_left.png`
- before: `app/before_app.png`, `app/before_left.png`
