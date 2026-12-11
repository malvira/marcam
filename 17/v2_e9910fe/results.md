# Survey item 17: rotary pocket seam on the part (`seam = "part"`), at e9910fe

Branch `feature/survey-17-rotary-rough`, now at e9910fe (served on :8096). I built the CLI and my
left-map tool against that worktree in my own target directories. The first measurement, at
e1cdbfc, is kept in `v1_e1cdbfc/`. The wider-rib project is in `wide/`.

The project is `tests/fixtures/rotary_seam/seam_before_after.marcam`: a bar 20 mm across with
four pockets round it, separated by 2 mm ribs. Pockets are centred at A 0, 90, 180 and 270 and the
ribs at A 45, 135, 225 and 315. It is cut with a 3.175 flat, step 1 mm, stepover 0.3. "before" is
byte-identical at both commits; only "after" changed.

## What changed since e1cdbfc

At e1cdbfc, `seam = "part"` moved each unrolled level's join from A 0 (mid-pocket) to the
highest point of the part, a rib. That left extra material on both walls of the A 135 rib.

At e9910fe a tie on a rib narrower than the tool goes to the rib's middle. After each level, a
short pass along X each side of the seam takes what the clearing left against the walls there.

## Is the extra material beside the rib gone? Mostly, yes

`left_map.png` unrolls the stock-surface left map (`left3d::stock_surface`): X against the A that
brings the spot under the tool. The panels are before, after at e1cdbfc (v1), after at e9910fe,
and e9910fe minus before.

Stock-surface points over 0.5 mm, within ±30 deg of each rib (X -28.5 to -11.5):

| | before | after, e1cdbfc | after, e9910fe |
| --- | --- | --- | --- |
| rib A 45 | 8,469 | 8,824 | 7,152 |
| rib A 135 (the v1 seam's rib) | 4,977 | **10,372** | **5,822** |
| rib A 225 | 9,915 | 9,869 | 9,636 |
| rib A 315 | 13,590 | 11,020 | 13,460 |
| whole groove | 44,710 | 48,089 | 44,415 |
| max near rib A 135 (mm) | 1.09 | 1.22 | 1.03 |
| mean of points over 0.2 mm near A 135 (mm) | 0.44 | 0.53 | 0.44 |

- **Near A 135:** the +5,395 points over 0.5 mm (+108 %) at e1cdbfc become +845 (+17 %). The max
  there is now under before's.
- **Whole groove:** 44,415 points over 0.5 mm, slightly fewer than before's 44,710.
- **What remains:** in the difference panel, short red strokes (+0.4 to 0.8 mm) remain on the
  walls by A 125, 150 and 235 and by A 300. They are about as large as the blue strokes (less left)
  elsewhere. That is the usual shuffle of where a roughing pass's scallops fall, not a band along a
  wall.
- **left3d's part points over 0.5 mm:** 23,743 before, 26,657 at e1cdbfc, 24,777 now. Over 0.05 mm
  it is now below before (55,062 against 55,663). The max of 1.20 mm at the pockets' end corners
  doesn't move.

## Metrics (Makera Z1 post, engine estimate)

| | before | after, e1cdbfc | after, e9910fe |
| --- | --- | --- | --- |
| program time | 7:44 | 6:35 | 7:36 |
| cutting / plunge-feed descents / rapids | 4:47 / 0:07 / 1:47 | 4:23 / 0:05 / 1:04 | 4:29 / 0:20 / 1:44 |
| path: cutting / descents / rapids (mm) | 2,983 / 10 / 532 | 2,705 / 7 / 429 | 2,811 / 30 / 633 |
| lifts after cutting | 19 | 14 | 24 (the clearing's 16 entries plus 8 wall passes, per the branch) |
| straight plunges (engine warning) | 3 | 2 | 4 |
| A travel (deg) / reversals | 12,435 / 721 | 11,863 / 637 | 11,938 / 590 |
| left3d max left (mm) | 1.200 | 1.200 | 1.200 |
| left3d over 0.05 / 0.1 / 0.2 / 0.5 mm | 55,663 / 54,083 / 49,853 / 23,743 | 56,645 / 55,458 / 52,513 / 26,657 | 55,062 / 53,496 / 49,401 / 24,777 |
| gouge check (marcam run) | 0.0010 mm | 0.0006 mm | 0.0010 mm |
| NC check issues | 0 | 0 | 0 |

The wall passes cost most of e1cdbfc's time saving: 7:36 against 7:44 before, instead of 6:35. The
rapids go back to before's 1:44, and the descents triple (20 s) with the passes' entries.

Plots, at the same view and scale: `before_paths.png` / `after_paths.png` and
`before_axes.png` / `after_axes.png` (A along the program).

## Caveats

- This is roughing. What is left on the walls is for the finish.
- The engine says "feeds reach F6548" in both programs (the Z1 caps at 4000); that is not this
  change.
- The ±30 deg rib bands overlap the pockets' walls on both sides of each rib. The numbers are
  per band, not per wall.
- Per the branch's roadmap, entries from the open axial ends and clearing ordered by pocket (the
  item's other fixes) are "not started".
- Not checked on the machine.

## App screenshots

I took these in the real app on the item's branch server, in headless Chromium under the PC lock, with the camera left where the project opens it, so every shot of a project shares one view. For each program:
- `<program>_app.png`: that program's operations alone, the others hidden
- `<program>_lastop_app.png`: its last operation alone, where the program has more than one
- `<program>_left.png`: the app's Material left view for that program alone, resimulated

In `app/`, project `seam_before_after.marcam`:
- after: `app/after_app.png`, `app/after_left.png`
- before: `app/before_app.png`, `app/before_left.png`
