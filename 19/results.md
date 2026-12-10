# Survey item 19 (+ item 46): cylindrical CL map (measured, parked)

Nothing to capture. Branch `feature/survey-19-clmap` is docs only, with no code change to compare.
The numbers below are the build session's (survey-work/19/README.md).

The question was how many of the drops that rotary operations ask for are asked again at the same
place, so that a cutter-location map could answer them from memory:

| project | drops computed | time in them (all threads) | distinct places | distinct 0.05 mm x 0.25 deg cells | run |
| --- | --- | --- | --- | --- | --- |
| Mar's impeller adaptive finish (local) | 226,358 | 41.2 s | 154,264 | 90,966 | 29 s |
| item 3's lean before/after | 297,086 | 4.6 s | 148,543 | 84,284 | 39 s |
| items 3+45 combined (4 setups) | 1,538,336 | 11.4 s | 242,172 | 124,069 | 31 s |

An exact map, keeping each answer by its exact arguments with the moves byte-for-byte the same,
was tried behind `run --cl-memo`:

| project | off | on |
| --- | --- | --- |
| items 3+45 combined | 28.8 s | 26.8 s |
| item 3 lean | 34.6 s | 32.7 s |
| impeller | 26.7 s | 45.3 s (the planning threads fight over the map's lock) |

## Commentary

An exact map saves about 2 s where drops repeat, but makes the impeller much slower. A gridded
map would ask 1.7 to 12 times fewer drops, but its answers are not the drop's own: the moves
change, and between samples it can gouge unless refined. The repeats come mostly from the same
operation planned in several setups of a before/after project, which is rare in a real job.

Item 46 (the drop map on the GPU) is not started. It would go against the rule that toolpaths are
computed on the CPU, the same on every host. Both items are parked.
