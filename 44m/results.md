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
- `app/`: the real-app shots (below).

## App shots (`app/`, v4.8.4-6-g4bd6f6b on :8112, under the PC lock)

**`<setup>_detected.png`: the setup panel's Detected buttons.**

| setup | Detected |
| --- | --- |
| before / after (block) | Drill 1 � 5.50 through, Bore 1 � 10.00 blind, Pocket 30.00 x 6.00, 4.00 deep (the same) |
| ibefore (shaft) | Drill 1 � 5.00 through |
| iafter (shaft) | Drill 1 � 5.00 through, **Drill 1 � 4.00 mm blind** (the side hole, new) |

As expected, the block's buttons don't change: they list only hole groups and blind pockets. The
shaft gains the side hole as a one-click Drill button.

**`<setup>_hover_<feature>.png`: hover-highlight attempts.** I selected an operation, which turns
picking on, and moved the pointer by CDP onto the feature's 3D point. These shots show each
operation's editor and the part, but not a clear hover highlight:
- **Slot and step:** the panel's line reads the face under the pointer ("Flat face at Z0.00" and
  "Flat face at Z-5.00"), in both before and after. That is because those operations pick faces.
- **Counterbore (bore op):** it reads "click hole / counterbore".
- **iafter2:** it shows its pick chip, "Hole 4.00 mm blind, 6.00 deep", with 1 picked.

I'm not counting these as showing the new hover highlight on the part. That would need picking
each feature by hand-tuned screen points.

**Fixture note.** The project's operations hold no pick records, only the coordinates the picks
gave. The names, such as "Bore (picked: Counterbore 10.00 x 4.00)", say where the coordinates came
from. So in the app, `after4` opens with "Nothing picked. Pick a hole or counterbore on the part".
The claim that one counterbore pick fills both the drill and the bore therefore shows in the
fields: `after3` drills (20, 12) from -4, and `after4` bores �10 � 4. It doesn't show as a shared
pick chip.

## Recheck at 4bd6f6b and 38f84df (served on :8112)

**4bd6f6b** ("keep the surfaces a side hole is made of pickable") fixes what I noted above. The
shaft's after list now has 8 pickables: the side hole, plus its two surfaces f0b515445 and
f37c356bf back again. Every program is byte-identical to 1b855d2. The block's lists are unchanged.

**38f84df** is the fixture fix: pocket and face stepovers within 0.05..1.
- Block before and after: now 517 lines and 7:20 each. They still differ only in the title
  comment.
- Shaft: 47 lines and 2:47, byte-identical to 1b855d2.
- All four lists of pickables are identical to 4bd6f6b's, so every detected dimension above
  stands.
- 0 NC issues in all four, holder clear, no gouge.
