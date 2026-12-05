# Thread milling media (branch feature/thread-milling)

## part/

`thread_test.scad`: a round thread test part. Customizer: `thread_size` M1 to M12, `fine_pitch`
(the first ISO fine pitch instead of coarse), `type` internal or external, `depth` (the hole's
depth or the boss's height), `margin`, `floor`, `recess_room`. Origin on the axis, Z0 at the top.

- internal: a cylinder (major + 2 x margin across) with a **blind** tap-drill hole (major - pitch),
  `depth` deep, `floor` (2 mm) under it.
- external: a boss of the major diameter, `depth` high, on the floor of a round recess
  (about 1.6 x the size + 1 mm of room round it), in a cylinder `margin` wider.

`thread_test_M6_internal.stl`, `thread_test_M8_external.stl`: the two defaults.

## projects/

Made in the app as a person does (usereye's "thread test parts"): vise, stock fitted round the
part (a block: a vise setup's stock cannot be a standing cylinder), work zero "Part top, centre".

- `thread_test_M6_internal.marcam`: Boring (no 5 mm drill in the library), then Thread milling of
  the hole with Makera's M6 thread mill: M6 x 1, 7 deep.
- `thread_test_M8_external.marcam`: Pocket clearing the recess round the boss, then Thread milling
  of the boss with Makera's M8 thread mill: M8 x 1.25 outside, 6.75 deep.
- `thread_test_M8x1_external.marcam`: the same with the pitch typed as 1 and the depth 7.

All planned with 0 verifier issues, simulated to the end with no gouge and no holder/shank collision.

## screenshots/

- `26_thread_boss_lit`: the 8 mm boss of the thread plate picked for thread milling, lit.
- `26_rotary_thread_lit`, `27_rotary_thread_paths`, `28_rotary_thread_stock`: Rotary thread
  (4-axis) on the thread bar's 10 mm stretch: picked, its paths, simulated.
- `29`-`31_threadtest_m6_*`: the M6 hole picked, the paths, simulated.
- `34`-`39_threadtest_m8_*`: the recess picked, the boss picked, the paths, simulated.
- `40_threadtest_m8x1_stock`: M8 x 1, simulated.
