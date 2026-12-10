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
| `t2_xa_r10.nc` | 37.9 | 12.0 | 13.5 | - |
| `t1_a_only_r20.nc` | 60.0 | 60.0 | 20.9 | - |
| `t2_xa_r20.nc` | 37.9 | 12.0 | 17.4 | - |
| `t1_a_only_r40.nc` | 60.0 | 60.0 | 41.9 | - |
| `t2_xa_r40.nc` | 37.9 | 12.0 | 27.9 | - |
| `t3_g93_r20.nc` | 379.5 | 120.0 | 173.8 | 10.0 |
| `t4_x_only_r20.nc` | 12.0 | 12.0 | 12.0 | - |

- `t1`: A alone, 5 turns at F1800. Degrees read as mm or as deg/min: 60 s whatever the radius;
  as surface speed: shorter the nearer the axis.
- `t2`: X 120 with one turn of A at F600: 38 s with degrees counted as mm, 12 s when F is for
  X alone, 13.5 to 28 s as surface speed (by the radius).
- `t3`: G93 inverse time, F6: a sixth of a minute (10 s) if the firmware takes G93. If it ignores
  G93, F6 is read as a feed: 2 to 6 minutes; stop it after 30 s and write "no G93".
- `t4`: X alone, 12 s plus the time to speed up and slow down: take it off the others.

## How to run them

1. Take everything off the rotary (no stock, nothing in the chuck that sticks out more than
   35 mm from the axis) and put in a short tool.
2. Set the work origin as for a marcam rotary setup: Z0 on the A axis, Y0 over it, and X0 where
   X can travel 125 mm towards the tailstock end.
3. Load each program, run it, and time the move from the end of the first one-second stop to the
   start of the second (a phone stopwatch is close enough: the times differ by seconds). The
   Carvera's own elapsed time for the file also works: take off what `t4` shows over 12 s.
4. Note the stock or community firmware (and its version) in the results.

## Results

Write them here (or send them to the thread), one line a program:

| Program | Firmware | Measured (s) | Reads as |
| --- | --- | --- | --- |
| `t1_a_only_r10.nc` | | | |
| `t1_a_only_r20.nc` | | | |
| `t1_a_only_r40.nc` | | | |
| `t2_xa_r10.nc` | | | |
| `t2_xa_r20.nc` | | | |
| `t2_xa_r40.nc` | | | |
| `t3_g93_r20.nc` | | | |
| `t4_x_only_r20.nc` | | | |
