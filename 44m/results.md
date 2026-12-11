# Survey item 44m: more mesh features for picking (`features = "more"`)

Branch `feature/survey-44-more-features` at 1b855d2, served on :8112 (version.txt
v4.8.4-5-g1b855d2). I built the CLI from a clean `git archive` of 1b855d2. The setting is set in
the project file only; there is no UI field for it.

There are two test parts:
- **`block.scad`** (vise): a 60 × 40 × 20 block with a slot, a step, and a counterbore over a
  through hole.
- **`shaft.scad`** (indexed 4th axis): a 24 mm shaft with a 5 mm cross hole, and a 4 mm hole 6 deep
  into its side.

The setups `before` and `ibefore` are as it was. `after` and `iafter` set `features = "more"`.

## What the part offers to pick (`pickables_cli.png`)

`marcam pickables <project> --setup <id>`. The after lists are the before lists plus:

| new pick | detected | the .scad's true geometry |
| --- | --- | --- |
| Slot | 6.00 wide, 30.00 long, 4.00 deep, ends at (10, 28) and (34, 28) | `hull()` of d6 circles at X10 and X34, Y28, 4 deep: 6 × 30 ✓ |
| Step | Z-5.00, X50-60 × Y0-40, 400 mm², open on 3 of its 4 sides | a cube from X50 past the block's end, 5 down: 10 × 40 at Z-5 ✓ |
| Counterbore | 10.00 × 4.00 deep at (20, 12), hole 5.50 through (to Z-20) | d10, 4 deep over a d5.5 through hole at (20, 12) ✓ |
| Side hole | 4.00 mm blind, 6.00 deep, at X-40, A90 (radius 12 to 6) | d4, 6 deep from +Y at X-40 ✓ (3.9999 from the $fn 64 facets) |

**Every dimension matches the .scad.**

The features these are made of stay in the block's list: the hole, pocket and flat face entries.
In the shaft's list, though, the side hole's two small surfaces (Z-2..2, 12.5 and 74.2 mm²) are no
longer listed once it is recognised as a hole; its side face stays. The commit says the features
these are made of stay, so this is a small difference from it. It is harmless for picking.

## Programs

| | before | after (`more`) |
| --- | --- | --- |
| block | 6:57, 435 lines, 0 NC issues | 6:57, 435 lines, 0 NC issues |
| shaft (indexed) | 2:47, 47 lines, 0 NC issues | 2:47, 47 lines, 0 NC issues |

`diff` before/after shows only the title comment line, for both parts. Every motion line is
identical. The holder is clear and there is no gouge (the block's simulated block).

**Picks:**
- **Block:** 4 picks become 3. The after's drill (`after3`) and bore (`after4`) both come from the
  one Counterbore pick, at (20, 12), top -4 and depth 16.5 for the drill, Ø10 × 4 for the bore.
  The before needed a hole pick for each.
- **Shaft:** the side hole is one pick carrying its A90 index (`index_a = 90`), where before it was
  typed.

## App screenshots

`app/` comes from my own capture in the real app on :8112, under the PC lock. For each setup:
- `<setup>_detected.png`: the setup panel's "Detected" buttons.
- `<setup>_hover_<feature>.png`: with an operation selected, which turns picking on, and the
  pointer over the feature in the 3D view, so the app's hover highlight shows what one pick would
  take. Before and after use the same pointer spots.

**Note on the "Detected" buttons:** they only ever list hole groups and blind pockets
(`tree.js::detectFeatures`), and this branch doesn't change that. So the new slot, step and
counterbore show up only when picking on the part, not as buttons there. The side hole, being a
hole, can appear there.

## Files

- `pickables_cli.png`: the four pick lists, with what is new marked.
- `metrics.json`: the run, the pick lists, and the detected-vs-.scad comparison.
- `app/`: the real-app shots, when the capture has run.
