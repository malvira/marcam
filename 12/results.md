# Survey item 12: firmware timing programs (how the Z1 reads F when A moves)

Branch `feature/survey-12-timing` (05e6794). Nothing to compare before and after: the item adds
eight G-code programs in `tests/firmware-timing/` to run on the Z1 in the air, spindle off. They
time moves of X and A together with the tip 10, 20 and 40 mm from the axis, in G94 and G93. The
measured times will tell which of marcam's four `feed_mode`s the Z1's firmware uses, and the time
estimate and the rotary post (items 13 and 14) depend on that answer.

## What each feed mode predicts (seconds, the timed move alone; the branch README)

| Program | degrees_as_length | linear_only | surface_speed | inverse_time (G93) |
| --- | --- | --- | --- | --- |
| t1_a_only_r10 | 60.0 | 60.0 | 10.5 | - |
| t2_xa_r10 | 37.9 | 12.0 | 13.5 | - |
| t1_a_only_r20 | 60.0 | 60.0 | 20.9 | - |
| t2_xa_r20 | 37.9 | 12.0 | 17.4 | - |
| t1_a_only_r40 | 60.0 | 60.0 | 41.9 | - |
| t2_xa_r40 | 37.9 | 12.0 | 27.9 | - |
| t3_g93_r20 | 379.5 | 120.0 | 173.8 | 10.0 |
| t4_x_only_r20 | 12.0 | 12.0 | 12.0 | - |

The modes differ by seconds to minutes, so a phone stopwatch is enough. **To do (Mar, on the
machine):** run the eight programs as the branch README's "How to run them" says (nothing on the
rotary, Z0 on the axis) and fill in its results table. No screenshots or plots: nothing changes in
the app.
