# Survey item 44p: probing the work zero for a part's second side (`post.probe`) (v1, fcf24fd: superseded by 293ba78 in 44p/results.md)

Branch `feature/survey-44-probe-zero` at fcf24fd, served on :8110 (version.txt v4.8.3-2-gfcf24fd).
I built the CLI from a clean `git archive` of fcf24fd. Nothing here has run on a machine.

## The part and the setups

The part is `tests/fixtures/probe_zero/twosided.scad`: a 50 × 40 × 15 block with a pocket in each
side.
- **Op 1** cuts the top.
- **Op 2** turns the block over front to back (`turn = "x180"`) and cuts the underside's pocket in
  G55. Two versions of it:
  - **before:** G55 is set by hand, as it was.
  - **after:** the setup's G-code option `[setups.post.probe]` with axes `xyz`, diameter 2 and
    feed 100. It is set in the project file only; there is no UI field for it.

## Result

Both programs have 0 NC-check issues, a clear holder check and no gouge. The CLI estimates 1:37
for before and 2:08 for after; the 31 s is the probing moves, with the two M0 stops not timed.

`diff before.nc after.nc`: only the title line, plus 23 lines added after `G55` (lines 7-29). From
`T1 M6` on, every line is identical, so the cutting is unchanged. `nc_probe_block.png` shows the
block with my notes per line.

The block runs in this order:
1. A "MACHINE CHECK NEEDED" comment and an M0 to fit the probe and jog it to about 5 mm above
   X0 Y0.
2. One G38.2 down onto the top, 5 mm in from the corner, then `G10 L20 P2 Z0`.
3. G38.2 in +X onto the low-X face, 3 mm down, then `G10 L20 P2 X-1`.
4. G38.2 in +Y onto the low-Y face, then `G10 L20 P2 Y-1`.
5. M0 to take the probe out.

All of this matches the build session.

## Safety review, line by line

**What is right:**
- **Which WCS:** every G10 is `L20 P2`, and P2 = G55, the work offset that op 2 runs in (line 6).
  The post maps G54-G59 to P1-P6 (and `G54.1 Pn` to n) in `post.rs::probe_lines`.
- **Z0 is the flipped stock's top:** the Z touch is at (5, 5), on the face that was op 1's
  underside and is now the top. Op 1's pocket (now underneath) and op 2's pocket (15-35 × 14-26,
  not yet cut) are both clear of it. `G10 L20 P2 Z0` makes the touched point Z0, which matches the
  setup's "Z0 = top of the stock".
- **X and Y offsets:** the probe touches the low-X face moving +X from X-5, and the low-Y face
  moving +Y from Y-5. At contact the probe's centre is one radius (1 mm, from diameter 2) outside
  the face. So `X-1` / `Y-1` put the face at X0 / Y0, with the sign right for touching from the
  minus side.
- **Probe travel limits:** each G38.2 has a bounded target.
  - Z: from Z5 to Z-5, 10 mm, 5 mm past the expected top.
  - X and Y: from -5 to +3, 8 mm, 3 mm past the expected face.
  - The feed is F100.
- **Retracts:** after each side touch the probe backs off at F100 along the probed axis, away from
  the face (`G1 X-5` / `G1 Y-5`), then rises (`G0 Z5`). It moves sideways only at Z5. There is no
  sideways move at probing height toward the stock.
- **Modes:** the block sets G90 (line 10) and stays in it throughout. G38.2 and G10 targets are
  absolute, and the cutting after it expects G90. There is no G91 anywhere, so nothing to restore.
  G21, G94 and G17 come from the header and are unchanged. F100 is modal, but every cutting move
  after carries its own F. The spindle is off throughout (M3 comes after T1 M6).

**Concerns, most serious first:**
1. **The approach is in the old G55.** The comment asks the operator to jog the probe to about
   5 mm above X0 Y0, but the next moves are absolute in whatever G55 holds before probing:
   `G0 Z5` and `G0 X5 Y5`. The jog doesn't change G55. If G55 is stale (left from another job), or
   if it is still op 1's zero, `G0 Z5` can rapid down, and `G0 X5 Y5` rapid anywhere. Every later
   probe distance is relative to that old G55 too, so the "5 mm past" limits only hold when G55
   was already within a few mm. A fix would set G55 at the jogged point first (`G10 L20 P2 X0 Y0
   Z5` right after the first M0), or make the approach moves G91 relative to the jogged point.
2. **The descents beside the faces are plain G1.** `G1 Z-3` at X-5 and at Y-5 (lines 17, 23) are
   not probe moves. If G55 is off by more than about 4 mm toward the stock, the stylus comes down
   onto the stock's top and the controller does not stop. Most probing cycles use `G38.3` (probe
   toward, no error if no contact) for this kind of protected move.
3. **No probe tool or tool length.** The block never selects a probe tool or applies the probe's
   length offset. `G10 L20 P2 Z0` is set with whatever tool length offset is active, then `T1 M6`
   measures T1. So Z0 is only right if the controller treats the probe's length consistently with
   the tool-length measurement, e.g. Carvera's own wireless probe as its tool. Otherwise the zero
   is off by the difference between the probe's length and the active tool length. This needs a
   check on the machine.
4. **The low-Y face is a jaw face.** The vise jaws stand beside the Y faces. The project's grip is
   the default, the bottom 3 mm, so the jaws' top is at Z-12, and touching at Z-3 is 9 mm above
   them. On a real vise holding more of the block, the jaw can stand above Z-3. Then the
   unprotected `G1 Z-3` at Y-5 would land on the jaw, or the probe would touch the jaw instead of
   the stock.
5. **Stylus calibration.** The offsets use the nominal radius (1 mm). Real probes have an
   effective trigger radius, after pre-travel, that differs by a few hundredths. That is fine for
   most second-side work, but it should be said.

## Firmware (not verified here)

- **Carvera:** its firmware is Smoothieware-based. It supports G38.2 (its own probing uses it) and
  G10 L20 Pn. On a G38.2 that doesn't touch, Smoothieware halts with an alarm rather than going
  on, which is what you want here.
- **Z1:** I have no firmware reference for G38.2 or G10 L20, so both need a machine check.
- **Tool length after the probe on a Carvera:** whether M6's tool length measurement after an M0
  hand-removal of the probe keeps the Z0 just set, given how Carvera handles the probe as a tool.

## Files

- `nc_probe_block.png`: `after.nc` lines 6-30 with the added lines marked and a note per line
  (concerns in red).
- `metrics.json`: the run's numbers and the probe parameters.

## Caveats

- This is a reading of the G-code and the post code, not a run. Everything above needs the
  "step through it with a hand on the stop" check the program itself asks for.
