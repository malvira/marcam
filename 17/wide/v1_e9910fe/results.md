# Survey item 17, wider ribs: `seam_wide_before_after.marcam` at e9910fe

This is the same project as `17/results.md` on a bar whose four ribs are 5 mm wide, wider than the
3.175 flat (`tests/fixtures/rotary_seam/seam_wide.scad`). "before" puts the seam at A 0 (mid-pocket);
"after" sets `seam = "part"`. I built the branch's CLI at e9910fe into my own target directory.

## Result

On this part, after is 5 s slower (5:50 against 5:45) and leaves a little less overall. The
material moves between ribs rather than going away.

Stock-surface points over 0.5 mm, within ±30 deg of each rib (`left_map.png`, X -28.5 to -11.5):

| | before | after | max before / after (mm) |
| --- | --- | --- | --- |
| rib A 45 | 11,952 | 10,680 | 1.27 / 1.15 |
| rib A 135 | 9,566 | 8,852 | 1.31 / 1.13 |
| rib A 225 | 14,607 | 11,664 | 1.34 / 1.35 |
| rib A 315 | 8,594 | **12,393** | 1.21 / 1.34 |
| whole groove | 51,866 | 50,774 | |

The difference panel shows the change:
- **More left:** a band along the wall at A 335-340, beside the A 315 rib, at +0.4 to 0.8 mm. Also
  the wall at A 20 and the A 160 wall.
- **Less left:** the A 200 wall and the A 70-75 wall.

So beside one rib there is still a band of extra material on this part, while the 2 mm-rib bar no
longer shows one. I haven't traced which rib holds the seam on this part; the A 315 band is the
likely place.

## Metrics (Makera Z1 post, engine estimate)

| | before | after |
| --- | --- | --- |
| program time | 5:45 | 5:50 |
| cutting / plunge-feed descents / rapids | 3:17 / 0:00 / 1:24 | 3:11 / 0:10 / 1:26 |
| path: cutting / descents / rapids (mm) | 1,986 / 0 / 449 | 1,996 / 15 / 498 |
| lifts after cutting | 16 | 18 |
| A travel (deg) / reversals | 8,351 / 724 | 8,080 / 520 |
| left3d max left (mm) | 1.300 | 1.300 |
| left3d over 0.05 / 0.1 / 0.2 / 0.5 mm | 58,616 / 56,197 / 51,825 / 29,696 | 57,369 / 54,582 / 49,592 / 27,640 |
| gouge check (marcam run) | 0.0000 mm | 0.0000 mm |
| NC check issues | 0 | 0 |

left3d's 29,696 → 27,640 matches the branch's README. Plots: `before_paths.png` /
`after_paths.png`, `before_axes.png` / `after_axes.png`, and `left_map.png`.

## Caveats

- This is roughing; the finish takes what's left.
- The engine says "feeds reach F6548" in both programs.
- Not checked on the machine.

## App screenshots

I took these in the real app on the item's branch server, in headless Chromium under the PC lock, with the camera left where the project opens it, so every shot of a project shares one view. For each program:
- `<program>_app.png`: that program's operations alone, the others hidden
- `<program>_lastop_app.png`: its last operation alone, where the program has more than one
- `<program>_left.png`: the app's Material left view for that program alone, resimulated

In `app/`, project `seam_wide_before_after.marcam`:
- after: `app/after_app.png`, `app/after_left.png`
- before: `app/before_app.png`, `app/before_left.png`
