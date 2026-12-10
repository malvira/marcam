# Survey item 20: one drop-cutter index for all angles (measurement only)

Branch `feature/survey-20-one-index` at 009fb41. This is measurement only: there is no project and no
before/after program, so there are no plots or app shots. The numbers are the build session's,
from `crates/marcam-core/tests/one_index.rs` (ignored by default; run with `ONE_INDEX_MESH=...`).

Indexed (3+1) operations build a 3-axis drop index of the part turned to each angle. The idea
tested here was one index for all angles, turning the query instead. Main already has such an
index: the rotary drop index, `radius_at_offset(x, a, y)`. The test uses 8 angles 45 deg apart,
120 x 120 drops at each, and a 3.175 flat.

| part | triangles | 8 per-angle indexes: build / 115,200 drops | one rotary index: build / the same drops | difference in the drops |
| --- | --- | --- | --- | --- |
| item 3's twisted blades | 21,668 | 0.64 s / 0.50 s | 0.09 s / about 4.7 s | 0.0000 mm |
| item 25's six blades | 91,608 | 1.42 s / 0.71 s | 0.33 s / about 31 s | 0.0000 mm |
| Mar's impeller (local, not committed) | 59,076 | 0.90 s / 0.21 s | 0.27 s / about 23 s | 0.0000 mm |

## Commentary

The single index builds 4 to 7 times faster and gives exactly the same drops. But each drop costs
10 to 45 times more, because the rotary index's bins run by angle round the axis and a drop off
the axis crosses many of them. An indexed roughing makes millions of drops, so one shared index
would make planning much slower. The per-angle indexes build in 0.1 to 0.2 s each anyway.
Result: it does not win and is dropped; a cylindrical CL map (item 19) is the better route.

## Caveats

These are timings on this PC, from single runs. I did not rerun them.
