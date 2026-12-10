# Survey items 3 + 45 together: smooth lean and descents fed by the stock, on the blades' walls

This is a measurement-only branch, `feature/survey-3-45-combined` at 84f4278, served on :8097. I
regenerated the programs with its own release build. The project is
`tests/fixtures/descents/lean_descents_combined.marcam`: item 3's twisted blades on the rotary chuck
(stock r 11.5 x 40), finished with a 2 mm ball using a rotary wall finish with 0.25 mm samples.
- Original (`*_before`): lean per point, descents at the plunge feed, as on main.
- Combined (`*_after`): `lean = "smooth"` and `descents = "stock"`.

Each comes in two versions: the walls alone from the bar, and after a rotary roughing (2 mm flat,
leave 0.2) that is the same in both.

## What the two changes do together

They compose, and each fixes what the other cannot.

The smooth lean (item 3) stops the A axis and the Y slide rocking along the wall:
- A travel: 18,299 to 7,323 deg
- reversals: 347 to 166
- Y travel: 1,462 to 235 mm

On its own it hardly saves time (20:05 to 19:21). Its passes come down the wall in fewer, longer
descents, and at the plunge feed those cost more: 2,325 steep descents at the plunge, 7.9 min.

Feeding descents by the stock (item 45) takes that cost away. Together the walls alone go from
20:05 to 13:41 (-32 %):
- the smooth lean alone gives 19:21
- the stock descents alone give 15:35

After the roughing, the wall op goes from 20:11 to 12:45 (-37 %), against 15:15 with the stock
descents alone, and the setup from 1:53 to 1:46. The tool tip covers the same ground, the material
left is the same (left3d points over 0.05 mm within 0.1 %), the CLI gouge check is the same
(0.0040 mm), and there are 0 NC issues.

## Walls alone from the bar: original, each change alone, combined

| | original (per point + plunge) | smooth lean only (item 3) | stock descents only (item 45) | combined |
| --- | --- | --- | --- | --- |
| program time (engine) | 20:05 | 19:21 | 15:35 | 13:41 |
| steep (30 deg+) descents: total / at the plunge feed | 7,484 / 681 | 2,753 / 2,325 | 7,484 / 135 | 2,753 / 215 |
| their programmed time (min) | 6.2 | 7.9 | 1.3 | 2.4 |
| A travel, feed (deg) / reversals | 18,299 / 347 | 7,323 / 166 | 18,299 / 347 | 7,323 / 166 |
| Y travel, feed (mm) | 1,462 | 235 | 1,462 | 235 |
| path in the part's frame (mm) | 7,402 | 7,628 | 7,402 | 7,628 |
| retracts | 96 | 96 | 96 | 96 |
| gouge (CLI run) / NC issues | 0.0040 / 0 | 0.0040 / 0 | 0.0040 / 0 | 0.0040 / 0 |

All four columns come from the same NC statistics script. The two middle columns are item 3's
`after_wall` (branch 93efca4) and item 45's `blades_alone` (6a2eb8f). Their moves are identical to
the original's or the combined's, as the A/Y/path rows show.

## After the rotary roughing (wall op; whole program in the lower rows)

| | original | stock descents only (item 45) | combined |
| --- | --- | --- | --- |
| wall op time | 20:11 | 15:15 | 12:45 |
| setup time (roughing 1:33 in all) | 1:53 | 1:48 | 1:46 |
| steep descents, whole program: total / at the plunge feed | 12,920 / 2,203 | 12,920 / 1,577 | 8,189 / 1,577 |
| their programmed time (min) | 67.9 | 62.6 | 63.0 |
| A travel, whole program (deg) / reversals | 110,339 / 359 | 110,339 / 359 | 99,363 / 179 |
| Y travel (mm) | 1,462 | 1,462 | 235 |

The 1,577 steep descents still at the plunge feed are the roughing's own, which neither change
touches. I have no smooth-lean-only run after roughing: item 3's branch has no roughed setup.

## Full metrics for this project

| | alone_before | alone_after | roughed_before | roughed_after |
| --- | --- | --- | --- | --- |
| program time (engine estimate) | 20:05 | 13:41 | 1:53:00 | 1:46:00 |
| cutting / plunge-feed descents / rapids | 11:43 / 3:11 / 4:09 | 7:08 / 1:31 / 3:59 | 1:27:52 / 19:08 / 4:17 | 1:22:25 / 16:35 / 4:07 |
| path length: cutting / descents / rapids (mm) | 3,114 / 134 / 4,154 | 3,423 / 76 / 4,129 | 22,493 / 1,079 / 4,263 | 22,851 / 973 / 4,238 |
| lifts after cutting / rapid climbs to the safe height | 96 / 97 | 96 / 97 | 109 / 110 | 109 / 110 |
| A travel (deg) / reversals | 18,299 / 347 | 7,323 / 166 | 110,339 / 359 | 99,363 / 179 |
| Y travel (mm) | 1,462 | 235 | 1,462 | 235 |
| left3d max left (mm) | 6.069 | 6.069 | 6.151 | 6.151 |
| left3d over 0.05 / 0.1 / 0.2 / 0.5 mm (count) | 141,716 / 128,999 / 111,828 / 89,231 | 141,845 / 129,112 / 111,940 / 89,297 | 150,779 / 134,548 / 115,386 / 89,112 | 150,871 / 134,624 / 115,459 / 89,142 |
| left3d "undercut": unreachable under an overhang, not a gouge (points, mm) | 9, 1.16 | 10, 1.25 | 197, 1.90 | 198, 1.90 |
| NC check issues (marcam run) | 0 | 0 | 0 | 0 |

In the cutting / descents split, "descents" means plunge-feed descents as my script reads them.
The stock-fed descents count as cutting there, which is why the after columns' cutting time and
length go up.

## Files

- `alone_*_paths.png`, `roughed_*_paths.png`: toolpaths in the part's frame, at the same view and
  scale. In the roughed plots the roughing (T2) is hidden.
- `alone_*_axes.png`, `roughed_*_axes.png`: A and the Y lean offset along the feed path, on the same
  scales.
- `metrics.json`: all numbers, with left3d.

## Caveats

- The left3d "undercut" readings are unreachable material left under an overhang, not a gouge
  (exact check: deepest 0.002 mm). They are the same in the original and combined programs, and
  left3d's wording is being fixed on main.
  - roughed programs: 1.90 mm at X -8.5, where the roughing's x_range ends (1.018 mm at 0.05 mm
    cells)
  - walls alone: 1.16 / 1.25 mm at a blade root (X -18.6, r 6.0, A 90), also in item 3's numbers
- The CLI gouge check (0.0040 mm) and the NC check agree: no gouge.
- Not checked on the machine.

Mesh note (from survey item 22): the twisted-blades test part was exported with 1,328 open edges.
left3d's overhang readings on the blades (the "undercut" figures above) came from that open mesh.
The export is fixed on `feature/survey-22-pvec` (a closed solid), and there left3d finds none.

## App screenshots

I took these in the real app on the item's branch server, in headless Chromium under the PC lock, with the camera left where the project opens it, so every shot of a project shares one view. For each program:
- `<program>_app.png`: that program's operations alone, the others hidden
- `<program>_lastop_app.png`: its last operation alone, where the program has more than one
- `<program>_left.png`: the app's Material left view for that program alone, resimulated

In `app/`, project `lean_descents_combined.marcam`:
- alone_after: `app/alone_after_app.png`, `app/alone_after_left.png`
- alone_before: `app/alone_before_app.png`, `app/alone_before_left.png`
- roughed_after: `app/roughed_after_app.png`, `app/roughed_after_lastop_app.png`, `app/roughed_after_left.png`
- roughed_before: `app/roughed_before_app.png`, `app/roughed_before_lastop_app.png`, `app/roughed_before_left.png`
