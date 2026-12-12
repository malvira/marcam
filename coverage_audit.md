# Survey branches: test coverage audit (2026-12-12, against origin/main e09c156)

Read from git only (each branch against its merge base with main). Columns:
- ahead / behind: commits on the branch not on main / on main not on the branch
- files: files changed; src: Rust source files changed under `crates/`
- unit tests: `#[test]` functions added
- test files: changed files under tests/, golden or usereye
- usereye: the branch changes `web/tests/usereye*`
- op parts: the branch changes `tests/fixtures/op_tests/`. **None does.**

| branch | ahead | behind | files | src | unit tests | test files | usereye | op parts |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 11-coverage | 2 | 35 | 11 | 2 | 2 | 4 | 0 | 0 |
| 12-timing | 2 | 34 | 15 | 0 | 0 | 12 | 0 | 0 |
| 13-lookahead | 1 | 34 | 13 | 3 | 2 | 4 | 0 | 0 |
| 14-arate | 1 | 34 | 13 | 3 | 2 | 5 | 0 | 0 |
| 15-feedsched | 1 | 34 | 15 | 4 | 2 | 6 | 1 | 0 |
| 16-links | 3 | 34 | 15 | 4 | 1 | 6 | 1 | 0 |
| 17-rotary-rough | 5 | 0 | 16 | 3 | 1 | 8 | 1 | 0 |
| 18-adaptive | 5 | 28 | 18 | 6 | 1 | 7 | 1 | 0 |
| 19-clmap | 1 | 28 | 1 | 0 | 0 | 0 | 0 | 0 |
| 2-contact | 1 | 21 | 16 | 6 | 1 | 5 | 1 | 0 |
| 20-one-index | 1 | 28 | 3 | 0 | 1 | 1 | 0 | 0 |
| 21-steep | 5 | 16 | 18 | 3 | 3 | 9 | 1 | 0 |
| 22-pvec | 1 | 28 | 17 | 3 | 2 | 9 | 0 | 0 |
| 25-symmetry | 1 | 34 | 14 | 4 | 3 | 5 | 1 | 0 |
| 26-arcs | 1 | 20 | 16 | 6 | 1 | 5 | 1 | 0 |
| 26-corner-arcs | 1 | 10 | 13 | 3 | 1 | 5 | 1 | 0 |
| 26-flank | 2 | 4 | 16 | 5 | 2 | 6 | 1 | 0 |
| 26-rest-levels | 1 | 11 | 14 | 3 | 1 | 6 | 1 | 0 |
| 26-tool-sequence | 1 | 9 | 12 | 2 | 1 | 5 | 1 | 0 |
| 27-linking | 2 | 35 | 18 | 8 | 8 | 5 | 1 | 0 |
| 28-contour | 1 | 35 | 15 | 5 | 7 | 5 | 1 | 0 |
| 29-flats | 4 | 35 | 18 | 3 | 4 | 10 | 1 | 0 |
| 3-45-combined | 9 | 29 | 27 | 10 | 14 | 12 | 1 | 0 |
| 3-lean | 6 | 45 | 19 | 9 | 11 | 5 | 1 | 0 |
| 30-cusp | 1 | 34 | 13 | 3 | 3 | 5 | 1 | 0 |
| 31-holding | 1 | 34 | 15 | 5 | 4 | 5 | 1 | 0 |
| 32-vcarve | 2 | 34 | 14 | 4 | 4 | 5 | 1 | 0 |
| 33-corner | 2 | 34 | 14 | 3 | 2 | 6 | 1 | 0 |
| 34-holes | 1 | 34 | 13 | 3 | 3 | 5 | 1 | 0 |
| 35-suggest | 1 | 34 | 14 | 3 | 2 | 5 | 1 | 0 |
| 36-flip | 2 | 34 | 15 | 2 | 3 | 7 | 1 | 0 |
| 37-spiral | 3 | 34 | 12 | 2 | 3 | 5 | 1 | 0 |
| 38-angle | 1 | 34 | 15 | 4 | 4 | 6 | 1 | 0 |
| 39-microfeed | 1 | 34 | 15 | 4 | 1 | 5 | 1 | 0 |
| 40-roughness | 1 | 34 | 17 | 5 | 3 | 6 | 1 | 0 |
| 41-bullnose | 2 | 34 | 26 | 15 | 2 | 5 | 1 | 0 |
| 42-deburr3d | 1 | 34 | 15 | 5 | 1 | 5 | 1 | 0 |
| 43-rest2d | 1 | 34 | 14 | 4 | 2 | 5 | 1 | 0 |
| 44-changer-fit | 2 | 10 | 19 | 8 | 5 | 5 | 1 | 0 |
| 44-feature-layer | 2 | 3 | 21 | 8 | 3 | 9 | 1 | 0 |
| 44-more-features | 3 | 5 | 25 | 6 | 4 | 15 | 1 | 0 |
| 44-probe-zero | 4 | 10 | 14 | 4 | 2 | 5 | 1 | 0 |
| 44-projected-engrave | 1 | 4 | 16 | 4 | 1 | 7 | 1 | 0 |
| 44-thin-walls | 1 | 12 | 13 | 3 | 1 | 5 | 1 | 0 |
| 44-truetype | 1 | 5 | 15 | 3 | 2 | 5 | 1 | 0 |
| 45-descent | 2 | 29 | 17 | 5 | 3 | 7 | 1 | 0 |
| 47-coast | 1 | 28 | 14 | 3 | 1 | 6 | 1 | 0 |
| 48-slotfeed | 1 | 28 | 13 | 3 | 1 | 5 | 1 | 0 |
| 49-dogbones | 2 | 28 | 29 | 11 | 2 | 13 | 1 | 0 |
| 5-field | 6 | 45 | 22 | 11 | 19 | 6 | 1 | 0 |
| 50-gcode-op | 1 | 27 | 13 | 2 | 1 | 5 | 1 | 0 |
| 51-wall-pass | 2 | 12 | 13 | 3 | 1 | 5 | 1 | 0 |
| 7-order | 2 | 35 | 16 | 6 | 6 | 5 | 1 | 0 |
| 8-fillet | 2 | 35 | 13 | 3 | 4 | 5 | 1 | 0 |
| 9-deburr | 3 | 35 | 21 | 8 | 9 | 8 | 1 | 0 |
