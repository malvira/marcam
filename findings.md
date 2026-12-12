# Findings: Z1 machine checks for survey 26a and 44p

Sources read (2026-12-11): MakeraInc/CarveraFirmware and Carvera-Community/Carvera_Community_Firmware
(master), Smoothieware (edge/master): `Robot.cpp`, `ZProbe.cpp`, `ATCHandler.cpp`, `Player.cpp`.
The Z1's own firmware is not public; it is assumed to be the Carvera family. Every finding
below about the firmware is from that source, and the kit's air steps test it on the Z1.

Branches read, not changed: feature/survey-26-arcs 437a9d1, feature/survey-44-probe-zero 64c1855.

## 26a: G18 arcs at one A

What marcam writes (post.rs, rotary finish/parallel with Arc fit):

- `G18` once, on the first arc of an operation's run (`G18 G2 X.. Z.. I.. K.. F..`), then plain
  `G2`/`G3` lines; `G17` at the next operation's start and at the program's end.
- Arcs as I/K (centre offsets from the start), never R. No A and no Y word on an arc line; the
  moves between arcs stay `G1 X Z A`.
- Sense: counter-clockwise in (X, Z) seen from the front (X right, Z up) is G2. That is the
  RS274/NIST rule (G2 clockwise seen from +Y looking toward -Y). Example: going +X over the top of
  a bead is G3.

The firmware (all three sources, identical):

- `G18` selects `select_plane(X_AXIS, Z_AXIS, Y_AXIS)`, I/J/K map to X/Y/Z offsets.
- `append_arc`: `if (plane_axis_2 == Y_AXIS) is_clockwise = !is_clockwise;` ("Math for XZ
  plane is reverse of other 2 planes"). With (X, Z) as its axes 0 and 1, that makes G2 a
  counter-clockwise turn in (X, Z), the same as RS274 and the same as marcam. **The senses match.**
- Arcs are cut into chords: `mm_max_arc_error` 0.002 mm by default in the Carvera firmware (0.01
  in Smoothieware), `mm_per_arc_segment` 0 by default. On the beads' R7.59 tool-path arcs that is
  about 0.35 mm a chord: fewer, longer blocks than the 0.1 mm lines they replace.
- A word on an arc line would only move on the last chord (the chords copy the current machine
  position for every axis but the plane's). marcam writes none; keep it that way.
- Feeds on arcs are mm/min (G94): fine on the Z1.

Checks run on the kit's files:

- No cutting (Mar, 2026-12-12: "id rather not make cuts if we can"): Part A is air runs only. The
  wood cut that compared an arc half with a line half is dropped (it was in 4bc06575); the air
  runs already show the main risk, an arc turned the wrong way.
- Independent reader (`26a/tools/kit26a.py`, RS274 G18, no marcam code): every arc point within
  0.0043 mm of the straight-move program's path at the same A (02; limit 0.01). Read with
  G2/G3 swapped the same arcs are 15.1 mm off, so the test tells the two senses apart. No radius
  mismatch, no A on an arc line. Lowest Z: 01 30.0 (wrong way 20.0), 02 27.0 (wrong way 15.8),
  bar top 10.5 (01 assumes up to 12.5).
- `marcam verify` (plunge 300): 0 issues on every file. `marcam estimate`: 01 1:35, 02 4:05 arcs /
  4:06 lines.
- `nc_check::run` (the nc_sanity interpreter, run from a scratch copy): **does not know G18**. It
  flags `G18: not a code marcam writes` and would read the arcs as XY arcs from I/J. Bug on
  feature/survey-26-arcs: nc_check's G_OK and its arc centre need G17/G18 and K before the arc
  output goes into nc_sanity's parts. (`verify.rs` on the branch does read G18.) Its other flags on
  the air files are the intended "a cut with the spindle off".
- Known, not new: the pure-A moves between passes are F9550 (deg/min) and the Z1 caps them at
  4000.

## 44p: probing the work zero

What marcam writes (post.rs `probe_lines`): `G10 L20 P2 X0 Y0 Z5` at the jogged spot, `G38.2 Z-5`
over the top, `G38.3 Z-3` beside each face, `G38.2 X3` / `G38.2 Y3` to the faces, `G10 L20 P2`
after each, `M0` stops. The G38 words are absolute positions in G55.

The firmware:

1. **G38 words are distances, not positions.** `ZProbe::probe_XYZ` takes X/Y/Z as a delta from the
   current position (`Robot::delta_move`) in all three sources. On the Carvera family the
   exported macro searches 5 mm down instead of 10 (from exactly 5 mm over the top it reaches the
   top at the end of its travel), then 3 mm down beside the block instead of 8 (it stays 2 mm over
   the top), then 3 mm toward a face from 5 mm out: `ALARM: Probe fail`. The simulator
   (`44p/tools/kit44p.py`) runs it both ways: as distances it always ends in that alarm before
   any X or Y offset is written; it never writes a wrong offset. `03b` is the macro with the
   distances written by hand (Z-10, Z-8, X8, Y8): G55 lands on the corner both ways in the
   simulator, jogged at 5 or 6 mm or 1 mm off. Bug on feature/survey-44-probe-zero: the Makera
   profiles need the probe moves as distances (or a profile flag), and the NC check should read
   them that way.
2. G38.2 and G38.3 are both supported (38.4/38.5 too; 38.6 is the tool setter's calibration).
   G38.2 touching nothing: `ALARM: Probe fail`, the machine halts. G38.3: no alarm. A probe
   already triggered before the move: `Error:ZProbe triggered before move`, halt.
3. The report is `[PRB:x,y,z:1]` (`:0` no touch), in **machine** coordinates, not G55.
4. Probe input: G38.2 to 38.5 read `probe_pin` (the 3D touch probe's input); the tool setter is
   `calibrate_pin` (G38.6). With the probe as the active tool (0 or 9999), a trigger during any
   ordinary move halts: `ALARM: unexpected probe trigger`.
5. `G10 L20 P2` is supported (P2 = G55, P0 = the current one). **A G10 L2/L20 with a Z word makes
   the current tool the length reference** (`set_ref_tool_mz`) and clears the tool length
   offset. Z0 set from the probe and the next tool's measurement at M6 then agree, if the probe's
   length was measured as the current tool. Side effect: other work offsets' Z set with another
   reference tool may be off afterwards (CHECKLIST B step 21). The community firmware refuses G10
   L20 Z when the probe is not calibrated. Only G54 is saved to EEPROM: G55 is lost at power off.
6. **M0 does nothing** in the Carvera firmware: its case in `Robot.cpp` is commented out. M600
   suspends a played file (resume restores the saved position); the community firmware adds M1
   (optional stop). If the Z1 ignores M0 too, every stop in the macro runs straight through,
   including "take the probe out" before `T1 M6`. Bug on the branch if B1 confirms it: the
   Makera profiles need a stop that stops (M600, if B1 shows it waits).
7. `nc_check::run` does not know G10, G38 or L either (the README's "NC check 0 issues" is
   `verify_gcode`, which does). Same gap as 26a's G18.
8. In a vise the Y face descent is at Y-5, over the jaw: the block must stand at least 4 mm (6 to
   be safe) above the jaws. The fixture sets no jaw top, so the post's jaw guard does not apply.
9. The fixture's ball radius is 0.985: it must be Mar's probe's, or X and Y are off by the
   difference.

## 14: the A axis's top rate in the post

What the branch does (feature/survey-14-arate 7102f0a4, post.rs): with `max_a_rate` set, each
rotary move's time is at least |dA| / max_a_rate, and its F is written from that time in the
profile's feed mode. The Z1 profile is `degrees_as_length`: F = sqrt(dx2 + dz2 + dA2) / time. The
estimate reads F back the same way. Fixture: tests/fixtures/a_rate, rings with a 2 mm ball, the
tip 3 to 4.2 mm from the axis; after = `z1_max_a_rate.machine.json` (max_a_rate 3600).

What the Z1 does (Mar's survey 12 runs, 2026-12-11; the Carvera firmware's `append_milestone`
has the same shape): A alone, F is deg/min; A with any linear motion, the move takes the longer
of the linear travel and A's arc at the tip's distance from the axis, over F (mm/min).

**14's cap and estimate do not match the Z1.** 10048 of the program's 10195 feed moves move Z and
A together (dZ a few hundredths of a mm, dA 2 to 4 degrees). On the Z1 their F is mm/min of arc at
3 to 4 mm from the axis, so F3600 asks A for about 50000 to 69000 deg/min: only A's own top
rate in the firmware slows it. Under the Z1 rule (`14/tools/kit14.py`), after the cap A still runs
over 3600 deg/min on all 10048 of them (fastest asked 68561); the cap holds only on the pure-A
moves (before: 16 of them over, after: none). The turning part takes about 1:39 if A tops at
21600 deg/min (the profile's figure, not measured; 0:51 with no limit at all), against marcam's
11:09 before and 11:51 after. Before and after come out the same on the Z1.

The cause is the Z1 profile's `degrees_as_length`, which survey 12 showed wrong; 14 works through
it. Bug for the build thread (feature branch not changed): with the Z1's rule a move with A and a
linear axis needs F = max(linear travel, arc at the tip's radius) / time and a pure A move F =
|dA| / time, where time = max(path / feed, |dA| / max_a_rate); the estimate must read F the same
way. Then A never passes the cap. Part C measures it: Studio's times against 12:12 and 12:55.

Checks on the two air files: `marcam verify` 0 issues; `marcam estimate` 12:12 / 12:55 with both
profiles; `nc_check::run` only "a cut with the spindle off" (intended). The branch's own program
(gen/after/rings.nc) 0 problems.
