# Survey item 44p: probing the work zero for a part's second side (`post.probe`)

Branch `feature/survey-44-probe-zero` at **85765db**, the follow-ups to the safety fixes, served on
:8110 (version.txt v4.8.3-4-g85765db). Earlier reviews:
- `44p/v1/`: fcf24fd, the first review (1259be9).
- `44p/v2/`: 293ba78, the safety fixes re-checked (215216f).

I built the CLI from a clean `git archive` of 85765db. Nothing here has run on a machine.

The part is `twosided.scad`, a 50 × 40 × 15 block. Op 2 turns it over and cuts the underside's
pocket in G55.
- **before:** G55 set by hand.
- **after:** `[setups.post.probe]`: x low, y low, depth 3, diameter 2, radius 0.985, feed 100.

## Result

- Both programs have 0 NC-check issues.
- before.nc is byte-identical to v1's.
- after.nc (93 lines) differs from before.nc only in its title and the probing block. From
  `T1 M6` on it is identical, so the cutting is unchanged from v1 and v2.
- `nc_probe_block.png` shows the block with a note per line.

## The four follow-ups, verified

**(a) Jaw margin.** The Y face is probed only with at least 1 mm between the jaws' top and the
ball's bottom at the probing depth. Z in the block is the probe's tip: Z0 is set where the tip
touches the top. So at depth 3 the ball's bottom is at Z-3. The cases I ran (grip from the
block's bottom):

| grip | jaws' top | clearance under the tip | Y face |
| --- | --- | --- | --- |
| 9 | Z-6 | 3 mm | probed |
| 10 | Z-5 | 2 mm | probed |
| 10.5 | Z-4.5 | 1.5 mm | probed |
| 11 | Z-4 | 1.0 mm | probed (the boundary) |
| 11.01 | Z-3.99 | 0.99 mm | skipped, with the comment |
| 13 | Z-2 | none | skipped: "less than 1 mm under the probing depth… set Y by hand" |

**Correction to my v2 review.** I read the clearance at grip 11 as 0.015 mm. That was wrong: I
took Z as the ball's centre, and it is its tip. At 293ba78 the check already kept about the ball
radius (0.985 mm) of clearance. 85765db makes it a clean 1 mm. `v2/results.md` now carries this
correction.

**(b) A stop after each protected descent.** Each `G38.3 Z-3` is now followed by a check comment
and `M0`:

> check: the probe went down to Z-3.000 without touching; if it stopped short, something is under
> it: stop the program here

So a descent that touched something can't run on into a `G38.2` that starts triggered. The open
firmware question from v2 is now one the operator answers at the stop.

**(c) Jog height.** The first stop now says to jog the tip to 5 mm above the low X, low Y corner,
no higher. It explains that the Z touch searches 10 mm down from there, and that every G38.2 that
touches nothing alarms.
- That last claim is the firmware behaviour the docs now list as a first machine test. It holds
  for Grbl and for Smoothieware's probe-fail alarm, but I have not checked it on the Carvera or
  the Z1.

**(d) Changer wording.** With `tool = 9`:
- The block opens with `T9 M6`.
- The first stop says only to jog (no "fit the probe").
- The last stop says "probing done: the next tool change puts the probe away".

That matches what the changer does.

## Still to test on the machine

These are the program's own first steps, with a hand on the stop:
- the missed-touch alarm, on each firmware
- the two descent checks
- that M6 after a probe keeps the Z0 just set

## Files

- `nc_probe_block.png`: the probing block at 85765db, with notes.
- `metrics.json`: the run's numbers and the variants.
- `v1/`, `v2/`: the earlier reviews.

## App screenshots

I took these in the real app on the item's branch server, in headless Chromium under the PC lock, with the camera left where the project opens it, so every shot of a project shares one view. For each program:
- `<program>_app.png`: that program's operations alone, the others hidden
- `<program>_lastop_app.png`: its last operation alone, where the program has more than one
- `<program>_left.png`: the app's Material left view for that program alone, resimulated

In `app/`, project `probe_zero_before_after.marcam`:
- after: `app/after_app.png`, `app/after_left.png`
- before: `app/before_app.png`, `app/before_left.png`
- op1: `app/op1_app.png`, `app/op1_left.png`

**Fixture note, from the app shots at 85765db.** The app's project check shows a red box for
all three pockets (`op1a`, `before1`, `after1`): "pocket: stepover = 1.2 is outside 0.05..1".
The fixture `tests/fixtures/probe_zero/probe_zero_before_after.marcam` sets `stepover = 1.2`,
but the registry (`ops.rs`) allows 0.05 to 1.0 for a pocket. The CLI run doesn't flag it, and
the programs plan and verify clean. It doesn't touch the probing being compared. Still, it
belongs in the fixture: `stepover = 1.0` or less would clear the box.

## Recheck at 64c1855 (fixture fix: stepovers within 0.05..1), served on :8110

The build session set the fixture's pocket stepovers inside the registry's range; nothing in
the engine changed. I built from a clean archive of 64c1855 and reran it:

| program | 85765db | 64c1855 |
| --- | --- | --- |
| op 1 (the top) | | 169 lines, 3:50 |
| before (zeroed by hand) | 65 lines | 89 lines, 1:53 |
| after (probed) | 93 lines | 117 lines, 2:01 |

All three have 0 NC issues, the holder clear and no gouge.

**The probing is unchanged.** Everything up to the first `M6` (the probe block, its check
comments and the M0s) is identical to 85765db, for before and after. The `G38`, `G10` and `M0`
lines are identical too, 6 `G38` in the after. Only the pocket's own passes grew, since the
stepover is now 1.0 instead of 1.2.
