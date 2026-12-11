# Survey item 44c: a job's tools fitted into the Carvera's 6-slot changer (`changer_slots`)

Branch `feature/survey-44-changer-fit` at b025ad2, served on :8108 (version.txt v4.8.3-2-gb025ad2).
I built the CLI from a clean `git archive` of b025ad2.

The part is `tests/fixtures/changer_fit/plate.scad` on a Makera Carvera (C1). The job uses eight
tools in order, T1 to T8, then T2 again for the contour. The changer has 6 slots.
- **before:** the tools' own numbers, as it was.
- **after:** the setup's G-code option `changer_slots = 6`. It is set in the project file only;
  there is no UI field for it.

## Result

**Before:** the machine check refuses the program: "T7: the tool changer has slots 1..6" and the
same for T8. The CLI exits 1. It still writes `before.nc` (356 lines, 0 NC-check issues), which I
used for the toolpath comparison.

**After:** no machine-check error and 0 NC-check issues, 7:37 (the same as before). The changes
call slots **1 2 3 4 5 6 1 3 2**, with two hand swaps. Both match the build session.

## Verified from the G-code (`work/verify.json`)

**Slot mapping.** Every T word is slot 1-6. I stepped through the program keeping what each slot
holds: the header's load list, then each swap comment. At every one of the 9 changes, the slot
called holds the tool the job wants there:

| change | job tool | NC T word | slot holds |
| --- | --- | --- | --- |
| 1-6 | T1-T6 | T1-T6 | T1-T6, as loaded |
| 7 | T7 corn 1.2 | T1 | T7, swapped in at line 242 |
| 8 | T8 corn 1 | T3 | T8, swapped in at line 291 |
| 9 | T2 | T2 | T2: slot 2 was never swapped |

**Hand swaps.** Each swap is a comment naming the slot, the tool to take out and the tool to put
in, then `M0`. Both come directly before the change that needs them: lines 242-244 and 291-293.
- Slot 1: T1 (6 mm flat) out, T7 in.
- Slot 3: T3 (1.5 mm flat) out, T8 in.

The swaps take the slots of T1 and T3, which the job never needs again, and keep T2 in slot 2 for
its return. The changer's choice is the right one: no third swap is needed. At each swap the
spindle holds a different tool, T6 and then T7, so the slot being changed is not in use.

**Toolpaths.** The program between each pair of changes is byte-identical to the before, all 9
segments. With comments set aside, the whole of `after.nc` differs from `before.nc` in two places
only: `T7 M6` → `M0` + `T1 M6`, and `T8 M6` → `M0` + `T3 M6`. The header adds three comment lines:
the slot load list, the swap count and the setup title.

## Figures

- `nc_excerpt.png`: the after's header and the lines around each swap and T2's return, rendered
  from `after.nc` with line numbers. Swaps are in orange, changes in blue, the changer's notes in
  green.
- `slot_timeline.png`: what each slot holds at each of the 9 changes. The dark cell is the slot the
  change picks; the job's tool and the NC T word are above.
- `before_paths.png` / `after_paths.png`: the toolpaths, identical.

## Caveats

- **Times:** 7:37 is the CLI run's estimate for the Carvera. My path-statistics script reads
  13:37 for both. It times tool changes differently, so I quote the run's numbers. Its rapid
  length is also 181 mm longer for the after, though the motion lines are identical; that comes
  from how my script handles the M0 stops, not the program.
- **A suggestion, not a fault:** `T1 M6` at line 244 loads T7, but the line names only the slot.
  The swap comment right above names the tool. An operator jumping in at a change would still see
  "T1"; a tool name on the change line itself would help.
- **Pre-existing warning:** "2 rapid descents would have come down into the stock" appears in
  both programs.
- Not run on the machine.

## App screenshots

I took these in the real app on the item's branch server, in headless Chromium under the PC lock, with the camera left where the project opens it, so every shot of a project shares one view. For each program:
- `<program>_app.png`: that program's operations alone, the others hidden
- `<program>_lastop_app.png`: its last operation alone, where the program has more than one
- `<program>_left.png`: the app's Material left view for that program alone, resimulated

In `app/`, project `changer_fit_before_after.marcam`:
- after: `app/after_app.png`, `app/after_lastop_app.png`, `app/after_left.png`
- before: `app/before_app.png`, `app/before_lastop_app.png`, `app/before_left.png`

## Recheck at 02386b5 (fixture fix: stepovers within 0.05..1), served on :8108

I built it from a clean archive.

| | b025ad2 | 02386b5 |
| --- | --- | --- |
| before | 356 lines, 7:37, T7/T8 errors | 455 lines, 8:58, the same T7/T8 errors (CLI exit 1, by design) |
| after | 362 lines, 7:37 | 461 lines, 8:58, no machine-check error |

Only op 1 (face, 0:39 → 1:21), op 2 (pocket, 1:27 → 2:03) and op 6 (pocket, 0:45 → 0:48) take
longer: their stepovers are now in range.

**The changer fit is unchanged.**
- Tool changes, the same as before:
  - before: `T1..T8, T2`
  - after: `T1 T2 T3 T4 T5 T6 T1 T3 T2`
- The before/after diff is the same 12 lines as at b025ad2. So between changes the toolpaths are
  still byte-identical.
