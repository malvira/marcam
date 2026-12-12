# Z1 machine checks: what to run, in order

Three checks, each in its own folder. Nothing in either part cuts. Do the parts on different days
if you like; within a part, do the steps in order and stop at the first STOP.
Every file is G-code you load in Makera Studio as usual.

General, every run:

- Feed override low (25 to 50 %) the first time you run any file. Hand on feed hold, E-stop in reach.
- The spindle is OFF in every "air" file. Never put a hand near the tool anyway.
- Write down: pass or fail, Studio's run time, any alarm text exactly as shown, photos.

---

## Part A: G18 arcs at one A (survey 26a), folder `26a/`

### A0. Setup

Part A is air runs only: nothing is cut, the spindle stays off throughout.

1. Bar: any round bar up to 25 mm across, any material. It is never cut; it is only there to
   show the clearance. At least 45 mm out of the chuck, no tailstock.
2. Tool T1: the 3.175 mm ball end mill the programs name (any tool of about that length will do,
   it never touches anything), at least 15 mm out of the collet.
3. Zero, as for the knob jobs: X0 on the bar's free end face, Y0 and Z0 on the rotation axis.
   After any Home or power cycle, re-probe the 4th-axis pocket for Y zero first.

### A1. `01_g18_sense_air.nc`: which way the arcs turn (about 1.5 min)

4. Load it. Studio's preview: two arches standing UP above the bar (one going right, one coming
   back), then a flat half circle toward the back. If the preview shows them hanging DOWN, note it
   and still run it (Studio's preview and the machine can differ).
5. Run. What happens:
   - goes to 30 mm over the axis (17 mm over the bar), one short hop = marker 1
   - TEST 1: moves right toward the bar's end in an arch that RISES 10 mm and comes back down
   - two hops = marker 2
   - TEST 2: moves left in an arch that RISES again
   - TEST 3: a flat half circle toward the back and back, Z does not move, then a short move right
6. PASS: both arches rise. STOP (feed hold) if an arch dips down toward the bar: report it, and do
   not run anything else in Part A. (Even the wrong way it stays 7.5 mm over the bar.)
7. Also report: any alarm, any Z soft-limit alarm (it goes to Z40 over the axis), whether Test 3 moved Z.

### A2. `02_lines_air.nc` then `02_arcfit_air.nc`: the real program in air (about 4 min each, spindle OFF)

8. Both are the fixture's finishing program raised 21 mm: the lowest point is 16.5 mm over a 21 mm
   bar (even if the arcs turned the wrong way it would stay 5 mm over it; on a 25 mm bar 14.5 mm
   and 3 mm).
9. Run the lines file first, then the arcs file. They should trace the same bead shapes at every
    angle, 60 passes round the bar.
10. Compare: Studio's run time for each (marcam estimates 4:06 lines, 4:05 arcs, including the tool
    change), smoothness (stutter or pauses where a bead's curve starts or ends, in the arcs file
    especially), any alarm. PASS: same path, no pauses, no alarm. That is the end of Part A.

---

## Part B: probing the work zero for op 2 (survey 44p), folder `44p/`

Read this first: in the Carvera firmware source (which the Z1 is assumed to share), M0 does
nothing and G38 moves are distances from where the probe is, not positions. Steps B1 and B3
find out whether the Z1 does the same. Their answers decide which files you run later.

### B0. Setup

1. A rectangular block in the vise (any size near 50 x 40 x 15 mm), at least 6 mm of it above the
   jaws, the low X low Y corner free all round.
2. The 3D touch probe fitted and measured as the active tool, the way Studio does it on the Z1.
   Note its ball diameter: the macro assumes 1.97 mm (radius 0.985).
3. Note G54 and G55 as Studio shows them now (photo).

### B1. `00_stop_test_air.nc`: do M0 and M600 stop (under a minute, no probing)

4. Jog the probe 20 mm above anything. Run. It hops once, then M0; hops twice, then M600; hops
   three times, then ends.
5. Report for each: did it wait (and what did you press to go on), or carry straight on?
6. M0 stops: use the plain files below. Only M600 stops: use the `_m600` files. Neither: STOP,
   do not run B2 or B5, report.

### B2. `01_dry_run_air.nc` (or `_m600`): the macro's path, 20 mm higher, nothing probed

7. Jog the probe tip to 25 mm above the block's low X low Y corner. Run. Every move is relative to
   that spot; no offset is written. It goes to 5 mm in from the corner, "probes" down 10 mm, goes
   out beside the low X face, down 8 mm, in 8 mm and back, the same on the low Y face, then
   returns.
8. At each stop look at where it is. The lowest it goes is 15 mm over the block's top.
9. STOP if it heads away from the block or anywhere near the jaws. Report: pass or fail, where it
   stopped.

### B3. `02a_g383_free_air_x.nc`: are G38 words distances or positions

10. Jog the probe to a spot with at least 15 mm free on +X and below it, well above everything.
    The file makes that spot G55 X-5 Y0 (G55 Z is not touched).
11. It probes along +X with G38.3: no touch, no alarm expected.
12. Report: how far it moved (5 mm: distances, as the Carvera source; 10 mm: positions), the DRO
    in G55 after it, the PRB line if Studio shows one.

### B4. `02b_g38_free_air_z.nc` (only if B3 moved 5 mm), then `02c_touch_flat.nc`

13. 02b: jog 15 mm free below. G38.3 down 5 mm (no alarm expected), up, then G38.2 down 5 mm
    touching nothing: ALARM Probe fail expected, the program halts. Clear the alarm. Report the
    alarm text and whether the last lines ran.
14. 02c: jog the probe to about 3 mm above the middle of the block's top. Two slow touches
    (G38.2, 60 then 30 mm/min). Report both PRB lines: their Z should agree within 0.01 mm.

### B5. The macro: `03a_macro_as_exported.nc` or `03b_macro_relative_g38.nc` (with `_m600` if B1 said so)

15. If B3 moved 5 mm (distances): 03a is expected to stop with ALARM Probe fail at its first or
    second G38.2 (that is the bug). Run 03a once to confirm, clear the alarm, then run 03b, the
    same macro with the probe moves written as distances by hand.
    If B3 moved 10 mm (positions): run 03a only. Do not run 03b.
16. First stop: jog the tip to 5 mm above the block's low X low Y corner, no higher. Resume.
17. It touches the top, goes beside the block, down 3 mm under the top, touches the low X face,
    then the low Y face. Before every offset write there is a stop: note the last PRB line and the
    DRO, then resume.
18. At each "check: the probe went down to Z-3" stop: if it stopped short (something under it),
    STOP the program.
19. At the end it moves slowly to 1 mm over the new corner G55 X0 Y0 and stops: the ball should sit
    just over the corner. Photo from the front and the side.
20. Report: the PRB lines, G55 in Studio before and after, the photos, any alarm text.
21. After Part B: set G54 Z again before any other job. Any G10 with a Z word makes the probe the
    tool length reference (firmware), so Z set earlier with another tool may be off.

---

## Part C: the A axis's top rate in the post (survey 14), folder `14/`

Air only, spindle off, NO stock in the chuck. Two runs of the same rings program (a 2 mm ball
finishing a twisted 6 x 6 bar in rings): before the cap, and after it (A held to 3600 deg/min).

### C0. Setup

1. Nothing in the chuck, no tailstock. The tip passes 3 to 4.2 mm from the axis, exactly as in
   the real job, so the timing is the real one. (Raising it in Z would change the Z1's timing:
   it counts A's arc at the tip's distance from the axis.)
2. Zero: Y0 and Z0 on the rotation axis; X0 at least 40 mm in front of the jaw faces (the
   program stays between X-28 and X0).
3. Any tool as T1 (the program names a 2 mm ball). A phone stopwatch.

### C1. `01_before_air.nc`, then `02_after_air.nc`

4. Run each. Time from when A starts turning to when it stops (A turns the whole time, 88
   turns). Also note Studio's total run time.
5. marcam's estimates: before 12:12, after 12:55 (each with 1:03 of tool change and dwells; the
   turning part 11:09 and 11:51). My reading of the Z1 rule from survey 12 says the turning part
   will be much shorter, about 1:40 if A's top rate is 21600 deg/min, and the before and after
   about the same (findings.md).
6. Watch and listen: A at its top speed the whole time (a steady high whine is expected), any
   stutter, A lagging or jerking, any alarm. STOP if A grinds or the 4th axis loses position
   (an A that ends visibly off where it started: it should end on a whole turn).
7. Report: the stopwatch time and Studio's time for each, what A sounded like, any alarm text.
   The two times give A's real top rate (`14/check_report.md` says how).
