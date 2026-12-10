# Survey item 39: micro-tool feed guard (`edge_radius`, `runout`)

Branch `feature/survey-39-microfeed` (c55f233), served on :8093. Part `microfeed.scad`: a 10 x 6 pocket
0.5 deep. A 0.8 mm two-flute cutter at 12000 rpm fed at 30 mm/min, which is 0.00125 mm a tooth.
That is under the 0.0018 mm a 0.004 mm edge needs for a clean chip, so it rubs. Project
`tests/fixtures/microfeed/microfeed_before_after.marcam`:
- before: "Pocket, T1 (as it was)" (no edge radius)
- after: "Pocket, T2 edge radius (new)" (edge_radius 0.004)
- runout: "Pocket, T3 edge radius and runout (new)" (and runout 0.002: one flute counted)

## What changed and why it matters

A micro tool fed too slowly rubs instead of cutting. That wears the edge and burnishes the
surface, and the old engine could not know. Given the tool's edge radius, the guard raises the
sideways feed to the least that makes a chip: F30 to F43 on 250 moves, and the program says so.
That is also quicker, 43:54 to 31:00. With 0.002 runout only one flute cuts, so F30 already
gives 21.6 needed per flute and the feed stays as set (43:54). The moves are identical in all
three (1,281 mm of cutting) and so is the stock left. Plunges are not raised. 0 NC issues.

## Metrics (Makera Z1 post)

| | before | after | runout |
| --- | --- | --- | --- |
| program time (engine estimate) | 43:54 | 31:00 | 43:54 |
| cutting / plunge-feed descents / rapids | 42:42 / 0:07 / 0:02 | 29:47 / 0:08 / 0:02 | 42:42 / 0:07 / 0:02 |
| path length: cutting / descents / rapids (mm) | 1,281 / 2 / 68 | 1,281 / 2 / 68 | 1,281 / 2 / 68 |
| lifts after cutting / rapid climbs to the safe height | 5 / 6 | 5 / 6 | 5 / 6 |
| left3d max / mean left (mm, 0.1 mm cells) | 0.500 / 0.0001 | 0.500 / 0.0001 | 0.500 / 0.0001 |
| left3d over 0.05 / 0.1 / 0.2 / 0.5 mm (count) | 12 / 12 / 12 / 0 | 12 / 12 / 12 / 0 | 12 / 12 / 12 / 0 |
| left3d deepest gouge (mm) | 0.0000 | 0.0000 | 0.0000 |
| NC check issues (marcam run) | 0 | 0 | 0 |
| sideways feed (moves raised) | F30 | F43 (250) | F30 (0: 21.6 needed) |

## Files

`before_paths.png`, `after_paths.png`, `runout_paths.png` (identical moves), `metrics.json`.

## Caveats

- Not checked on the machine: the gain (a chip, not rubbing) is the build's model, not measured.

## App screenshots

I took these in the real app on the item's branch server, in headless Chromium under the PC lock, with the camera left where the project opens it, so every shot of a project shares one view. For each program:
- `<program>_app.png`: that program's operations alone, the others hidden
- `<program>_lastop_app.png`: its last operation alone, where the program has more than one
- `<program>_left.png`: the app's Material left view for that program alone, resimulated

In `app/`, project `microfeed_before_after.marcam`:
- after: `app/after_app.png`, `app/after_left.png`
- before: `app/before_app.png`, `app/before_left.png`
- runout: `app/runout_app.png`, `app/runout_left.png`
