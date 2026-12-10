# Rotary picked-face fixes: before and after

Mar's four rotary reports from 2026-12-10, each shipped as its own patch to :8000: v4.7.7 adaptive finish, v4.7.8 flowline, v4.7.9 wall, v4.7.10 deburr.
In every pair, `*-before-*` is :8000 at v4.7.x before the fixes and `*-after-*` is the fixed build on a test port. Both open Mar's own project, with the other operations hidden as Mar saved it.

- adaptive: rotary adaptive finish on the two picked blade-tip faces
- flowline: rotary flowline on the same picks
- wall: rotary wall finishing (upper wall). Planned time 38 min 26 s → 24 min 55 s; 45,778 → 39,885 lines
- deburr: rotary deburr with the 90° V-bit, paths and simulation. The sim gouge went 0.016 → 0.000 mm and cells cut below the part 75 → 20. The `-all-ops` shots simulate every operation.
