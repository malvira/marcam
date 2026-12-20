# Op test parts

Four small OpenSCAD parts whose features, between them, exercise every operation marcam has,
each with a `.marcam` project made in the web app as a person makes one (the part imported, the
setup and stock chosen, each operation added with a library tool and its feature clicked on the
part). Made to be cut on a Makera Z1 with its 4th axis, in aluminium, with tools from the
`makera-starter` library. Each `.scad` file's header lists its operations, stock and tools.

| Part | Holding, stock | Operations |
| --- | --- | --- |
| `op_block.scad` | vise, 60 x 48 x 15 block | face, pocket (flat floor, adaptive; open shoulder; curved floor), rough3d, bore, drill, adaptive_finish, raster3d, waterline, thread_mill (inside and outside), chamfer, engrave, vcarve, contour with tabs |
| `op_turned.scad` | 4th axis, Ø14 x 48 bar | rotary_rough, rotary_parallel (flat, spiral), helical_knurl, rotary_thread, flank_chamfer, rotary_deburr, parting |
| `op_sculpt.scad` | 4th axis, Ø14 x 56 bar | setup 1 indexed (3+1): face, drill; setup 2 rotary, from setup 1's result: rotary_rough, rotary_parallel (ball, line), rotary_parallel (ball, spiral), rotary_adaptive_finish, parting |
| `op_impeller.scad` | 4th axis, Ø16 x 34 bar | rotary_rough, rotary_pocket, rotary_flowline, rotary_wall, rotary_deburr, parting |
| `kiri_set.scad` | vise, 72 x 60 x 22 block | the Kiri:Moto 3-axis set: outline (before: contour round the part outline, waterline); rough3d with its cut-out pass and through-holes skipped (before: rough3d as it was); trace (the sloped chamfer edge followed, a through-hole's rim; before: no op could pick either); pocket areas (the top rim: every loop before, walls only and shrunk after); ring finishing (the pocket's surface: rows before, rings after); drilling's mark and dwell (the two holes: pecked, then spotted and drilled with a dwell) |

`kiri_set` is a bin (a 3-degree draft, a fillet flaring its foot out, a pocket with a filleted
floor and a low dome in it, two through-holes in that floor, a slot through one wall, a sloped
chamfer on one top corner): the walls and holes the Kiri:Moto set's operations work on. It is
built in the app as the others are (`build.mjs ... kiri_set`); its project has the closest
operations marcam had before (the before) and the new one (the after) on the same part.

Not here: `rotary_turning` works from a revolved profile, not a mesh (the app's own knob example,
`examples/knob/knob.marcam.toml`, has it); `custom` is G-code of your own, not a feature of a part
(`docs/custom-toolpaths.md`).

Each part's project is beside it (`<part>.marcam`, the part inside it). Picks the app does not
make well are typed in the recipe, with the reason beside them in `recipes.mjs` (an indexed hole
seen from no view, x ranges the rotary picks leave at the whole part, Parting's top from a shoulder
pick).

Render a part:

```bash
openscad -o op_block.stl --export-format=binstl --backend=manifold op_block.scad
```

Make the projects again in the app (a served build, under the PC test lock):

```bash
node tests/fixtures/op_tests/build.mjs --url http://127.0.0.1:8060/web/ --out <dir> [op_block op_turned op_sculpt op_impeller]
```

`build.mjs` drives the app over the Chrome DevTools protocol; `recipes.mjs` says what it does for
each part. It writes `<part>.marcam`, a log of each step (what was picked, the form, each
program's summary) and screenshots of the toolpaths and the simulated stock.

A field it types empty is cleared as a person clears it (all of it selected, then Delete); before
2026-12-13 it typed nothing over the selection, so the field kept its value (the V-carve's
rectangle, Parting's top). A pick is looked for from the slanted view, the top, front, back, both
sides and under the part (before, only the first three were real).

What the projects show (made again 2026-12-13, v6.2.4, `marcam run` / `simulate` on each): every
operation plans, the verifier finds no issue, no rapid goes through the stock, the holder check
finds no collision, and no gouge over 0.02 mm. Left on purpose as findings, not hidden: rotary
deburr on op_turned and op_impeller leaves edges its holder would come too near (a warning).
(op_block's outside thread on the boss, which came down into the uncut block, comes down where the
block is cut since v6.2.3.)
