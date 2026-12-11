# Survey item 44p: probing the work zero for a part's second side (`post.probe`) (v2, 293ba78: superseded by 85765db in 44p/results.md)

Branch `feature/survey-44-probe-zero` at **293ba78**, the safety fixes, served on :8110 (version.txt
v4.8.3-3-g293ba78). The first version, fcf24fd, and my review of it are in `44p/v1/` (1259be9). I
built the CLI from a clean `git archive` of 293ba78. Nothing here has run on a machine.

The part is `tests/fixtures/probe_zero/twosided.scad`: a 50 × 40 × 15 block with a pocket in each
side. Op 2 turns it over front to back and cuts the underside's pocket in G55.
- **before:** G55 set by hand.
- **after:** the setup's `[setups.post.probe]`: x low, y low, depth 3, diameter 2, calibrated
  radius 0.985, feed 100. It is set in the project file only; there is no UI field for it.

## Result

Both programs have 0 NC-check issues, a clear holder check and no gouge. before.nc is
byte-identical to v1's. after.nc differs from before.nc only in its title plus 24 lines after
`G55`. From `T1 M6` on, it is identical to before (and so to v1), so the cutting is unchanged.
`nc_probe_block.png` shows the block with a note per line: the fixes in brown and the one open
question in red.

## My five concerns from v1, re-checked

1. **The approach in the old G55: fixed.** `G10 L20 P2 X0 Y0 Z5` comes right after the first M0
   and G90, before any move. From then on every move is bounded relative to the jogged point.
   - `G0 X5 Y5` at the jogged height
   - `G38.2 Z-5`: at most 10 mm down
   - Z is set from the touch, then `G0 Z5` puts the probe 5 mm above the real top
   - the side approaches are 5 mm outside the faces (the faces still as jogged), each descent at
     most 8 mm, each side touch at most 8 mm
   - `G0` sideways moves happen only at Z5
   No move depends on G55's earlier value.
2. **The descents beside the faces: fixed.** They are now `G38.3 Z-3`: probe toward, stop on
   contact, no error if none. The normal case, no contact, reaches Z-3 and goes on. For the case
   with contact, see "New" below.
3. **Probe tool length: fixed with an option.**
   - With no `tool`, the block opens with a comment that the probe's tool length offset must be
     the active one, measured as a tool.
   - With `tool = 9` (my variant), it opens with `T9 M6`, so the machine measures the probe as it
     measures the tools after it.
4. **The jaw face: fixed, but with no margin.** In a vise the Y face is touched only if the jaws'
   top is below the ball's bottom at the probing depth, Z-3 - 0.985 = Z-3.985. Otherwise the block
   leaves it out with a comment ("set Y by hand"). Variants I ran on the jaws' grip (from the
   block's bottom):

   | grip | jaws' top | Y face |
   | --- | --- | --- |
   | 3 (default) | Z-12 | probed |
   | 9 | Z-6 | probed |
   | 11 | Z-4.000 | **probed, 0.015 mm over the jaw** |
   | 11.02 | Z-3.98 | skipped, with the comment |
   | 13 | Z-2 | skipped, with the comment |

   The check is `jaw_top > depth - r`, with no clearance. A real jaw a few hundredths higher than
   the model, or a jog a little low, puts the `G38.3` descent onto the jaw. It would stop there
   (it's G38.3), but the Y touch would then start triggered (see below). A margin would close
   this, e.g. skip unless the jaws are at least 1 mm below the ball.
5. **The calibrated radius: fixed.** The offsets use `radius` when set: `X-0.985` / `Y-0.985`
   here. Without it they use half the diameter: `X-1` / `Y-1` in my `nocal` variant.

## Other variants

- **`y = "none"`:** the Y touch is left out entirely; X and Z only.
- **`x = "high"`, `y = "high"`:** the high faces are touched from outside, moving -X / -Y.
  - The approaches are X55 and Y45, 5 mm past the faces at X50 / Y40.
  - The offsets are `X50.985` / `Y40.985`, so the zero stays at the low corner, 50 and 40 mm in
    from the touched faces. That relies on the block's nominal size; it is right only if the
    stock is that size.
  - The rapid out to X55 is 55 mm from the jog, at Z5, still bounded.
- **`tool = 9`:** `T9 M6` comes before the "fit the probe, jog it" M0.

## New

- **G38.3 that touches (red in the figure).** If the side descent touches something (the stock's
  top, when the jog was more than about 4 mm off toward the stock, or a jaw), it stops there
  without an alarm, which is right. But the next line is `G38.2` toward the face with the stylus
  already deflected.
  - Grbl alarms on that ("probe not in expected initial state").
  - Smoothieware, the Carvera's base, reports a probe already triggered before the move.
  - I can't confirm whether either firmware then halts the program or goes on.
  - If it goes on, the following `G10 L20 P2 X…` would set X at the wrong place without a word.
  The same question applies to a `G38.2` that misses. **This needs the machine check before the
  first real use.** The program's own "step through it with a hand on the stop" covers it.
- **The Z touch if the jog is far off.** If the jog is more than 5 mm outside the block,
  `G38.2 Z-5` misses the top and goes down to 5 mm below it, beside the block. If a jaw stood
  there within that reach (jaws above Z-5), it would touch the jaw and set Z0 on it. With the
  default grip the jaws are at Z-12, out of reach.
- **`tool = N` on a Carvera:** the M0 that follows says "fit the probe", and the last one says
  "take the probe out". With a changer, the T9 M6 already put the probe in, and the next M6 would
  return it to its slot. So those two stops should say only "check" in that case, or the probe
  ends up handled twice. A wording issue.

## Firmware (not verified here)

- **Carvera:** Smoothieware-based. G38.2 and G38.3 are in Smoothieware's probing, and so is
  G10 L20 Pn.
- **Z1:** I have no firmware reference for any of the three.
- **What to confirm on the machine:** how a G38.2 that starts triggered, or misses, ends.

## Files

- `nc_probe_block.png`: after.nc lines 6-31 at 293ba78, with notes.
- `metrics.json`: the run's numbers, the probe parameters and the variants.
- `v1/`: the fcf24fd review (1259be9).

## Caveats

- This is a reading of the G-code and of `post.rs::probe_lines`, plus variant runs of the CLI. It
  is not a machine run.

## App screenshots

I took these in the real app on the item's branch server, in headless Chromium under the PC lock, with the camera left where the project opens it, so every shot of a project shares one view. For each program:
- `<program>_app.png`: that program's operations alone, the others hidden
- `<program>_lastop_app.png`: its last operation alone, where the program has more than one
- `<program>_left.png`: the app's Material left view for that program alone, resimulated

In `app/`, project `probe_zero_before_after.marcam`:
- after: `app/after_app.png`, `app/after_left.png`
- before: `app/before_app.png`, `app/before_left.png`
- op1: `app/op1_app.png`, `app/op1_left.png`

**Correction (added at 85765db):** my 0.015 mm jaw clearance above was wrong. Z in the block is the probe tip (Z0 is set where the tip touches the top), so at grip 11 the ball bottom is at Z-3 and the jaws at Z-4: 1.0 mm clear. The 293ba78 check already kept about the ball radius (0.985 mm) of clearance.
