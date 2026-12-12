# Firmware timing programs (survey item 12)

Programs that time moves of X and A together on the Z1, so we know how its firmware reads F
when A moves, before anything (the time estimate, the rotary feed in the post: items 13 and 14)
depends on it. Each moves the tool in the air, spindle off, with the tip a set distance from the
A axis (10, 20 or 40 mm), and does one timed move between two one-second stops (G4 P1).

marcam's machine profiles name four ways a controller may read F on a move with A
([docs/profiles.md](../../docs/profiles.md), `feed_mode`). Each gives these times (seconds, the
timed move alone, without accelerating and slowing):

| Program | `degrees_as_length` | `linear_only` | `surface_speed` (pad 0) | `inverse_time` (G93) |
| --- | --- | --- | --- | --- |
| `t1_a_only_r10.nc` | 60.0 | 60.0 | 10.5 | - |
| `t2_xa_r10.nc` | 19.0 | 6.0 | 6.8 | - |
| `t1_a_only_r20.nc` | 60.0 | 60.0 | 20.9 | - |
| `t2_xa_r20.nc` | 19.0 | 6.0 | 8.7 | - |
| `t1_a_only_r40.nc` | 60.0 | 60.0 | 41.9 | - |
| `t2_xa_r40.nc` | 19.0 | 6.0 | 13.9 | - |
| `t3_g93_r20.nc` | 379.5 | 120.0 | 173.8 | 10.0 |
| `t4_x_only_r20.nc` | 6.0 | 6.0 | 6.0 | - |
| `t5_x5_a360_r20_f600.nc` | 36.0 | 0.5 | 12.6 | - |
| `t5_x5_a360_r20_f300.nc` | 72.0 | 1.0 | 25.2 | - |
| `t5_x5_a360_r40_f600.nc` | 36.0 | 0.5 | 25.1 | - |

- `t1`: A alone, 5 turns at F1800. Degrees read as mm or as deg/min: 60 s whatever the radius;
  as surface speed: shorter the nearer the axis.
- `t2`: X 60 with half a turn of A at F600: 19 s with degrees counted as mm, 6 s when F is for
  X alone, 6.8 to 14 s as surface speed (by the radius). (It was X 120 with a whole turn: X 120
  passed the Z1's +X soft limit from X0, so the X moves are 60 now.)
- `t3`: G93 inverse time, F6: a sixth of a minute (10 s) if the firmware takes G93. If it ignores
  G93, F6 is read as a feed: 2 to 6 minutes; stop it after 30 s and write "no G93".
- `t4`: X 60 alone, 6 s plus the time to speed up and slow down: take it off the others.
- `t5`: X 5 with a whole turn of A, where the turn is the longer move: 0.5 s if F is for X alone,
  the turn's arc over F as surface speed (twice as long at F300, twice as long at twice the
  radius).

## How to run them

1. Take everything off the rotary (no stock, nothing in the chuck that sticks out more than
   35 mm from the axis) and put in a short tool.
2. Set the work origin as for a marcam rotary setup: Z0 on the A axis, Y0 over it, and X0 where
   X can travel 65 mm towards the tailstock end.
3. Load each program, run it, and time the move from the end of the first one-second stop to the
   start of the second (a phone stopwatch is close enough: the times differ by seconds). The
   Carvera's own elapsed time for the file also works: take off what `t4` shows over 12 s.
4. Note the stock or community firmware (and its version) in the results.

## Results

Mar ran them on the Z1 (2026-12-11, stock firmware). Z0 was about 5 mm off the A axis, so the tip
ran about 5 mm further out than each program's radius (15, 25 and 45 mm).

| Program | Measured (s) | Reads as |
| --- | --- | --- |
| `t1_a_only_r10.nc` (A 1800, F1800) | 60.45 | degrees per minute |
| `t2_xa_r10.nc` (X 60, A 180, F600) | 5.91 | X's 60 mm over F (the arc, 47 mm at 15 mm out, is shorter) |
| `t3_g93_r20.nc` | - | no G93: F6 read as mm/min, stopped |
| `t4_x_only_r20.nc` (X 60, F600) | 5.82 | 6.0 s less a little |
| `t5_x5_a360_r20_f600.nc` | 15.8 | the arc at 25 mm out, 157 mm, over F (15.7 s) |
| `t5_x5_a360_r20_f300.nc` | 31.41 | the same at half the feed (31.4 s) |
| `t5_x5_a360_r40_f600.nc` | 28.27 | the arc at 45 mm out, 283 mm, over F (28.3 s) |

What the Z1 does:

- A alone: F is degrees per minute.
- X and A together: the move takes the longer of X's travel and A's arc at the tip's true
  radius, over F. (Neither `degrees_as_length` nor plain `linear_only`: `t5` shows the arc
  counts when it is the longer.)
- No G93: inverse time is not taken.

The Z1 profile's `feed_mode` and the time estimate are fixed to this in the bug-fix flow, not on
this branch: the feed mode `linear_or_arc` (fix/z1-feed-mode, "The Makera Z1's feeds on moves
with A as the machine reads them", 2026-12-12), its post writing F so the tool's feed holds under
this rule. `crates/marcam-core/tests/timing.rs` there checks each program above.
