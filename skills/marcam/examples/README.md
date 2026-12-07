# marcam skill

[SKILL.md](SKILL.md) is an agent skill: it takes an agent with no context from a part idea to
checked `.nc` files with marcam, designing the part in OpenSCAD or SolidCraft.

**Use it**: tell your agent "Read and understand the marcam skill at
https://github.com/malvira/marcam/blob/main/skills/marcam/SKILL.md, and be ready to apply it."

To install it as a Claude Code skill instead, copy this folder to `~/.claude/skills/marcam`.

## Examples

Each was run through the skill to G-code with 0 verifier issues, no gouge and no collision
(Windows, OpenSCAD 2026.11 with `--backend=manifold`, SolidCraft's `solidcraft-cli`):

| Files | Part | Programs |
| --- | --- | --- |
| `handle.scad`, `handle.marcam.toml` | 4th axis: a 20 mm handle, 40 long, a round groove and a rounded front, from a 22 mm bar | rotary rough + finish (T1 3.175 flat, T2 2 mm ball); parting |
| `plate.scad`, `plate.marcam.toml` | vise: a 60 x 40 x 10 plate in a 70 x 50 x 15 block, a pocket with a filleted floor, four 3 mm holes, cut out with 4 tabs | face + pocket (T1); fillet (T2 ball, adaptive finish, `finish = 0.1`); holes (T3 3 mm drill); cut out (T1) |
| `bushing.json`, `bushing.step`, `bushing.marcam.toml` | 4th axis from SolidCraft: a 16 mm bushing with a 24 mm flange, a root fillet and a front chamfer, from a 25 mm bar | rotary rough + finish; parting (4 x 17 mm end mill) |
| `picks2toml.py` | prints `marcam pickables --json` as the TOML fields of a drill, a pocket and a cut-out contour | |

The STL files are not kept: make them with the command at the top of each `.scad` (or the
project file's header).
