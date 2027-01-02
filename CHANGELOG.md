# Changelog

## Unreleased

### Packs of NC exports (2027-01-01)

(Mar: "I also want a way to make alternate NC export packs for a setup. each pack should be considered independant from each other for the ourpose of ordering and stock / crash detection")

- **+ Pack**, beside + New under **NC exports**, adds another pack of exports to the setup, a copy of the one shown. Each pack has its own exports, names and order; the operations are the setup's, and one can be in several packs. With more than one pack a line appears to choose the pack shown, rename it, delete it, and write its files (⤓). A setup with one pack has only the + Pack button more
- Each pack is planned, simulated and checked by itself: its files run one after another, in the pack's order, on the stock the setup starts with. The toolpaths, the simulation, Material left, the crash and rapid checks and the warnings are those of the pack shown, and the warnings say which pack. An operation that only another pack has is marked – and not planned in this one
- **The first pack now follows its exports' order too.** Before, the operations were always planned and checked in the order of the operation list, whatever order the exports were in. Dragging an export now plans what changes. With Update automatically off, an export's ⤓ plans the new order first. While the exports are in the order of the operation list, the G-code is byte for byte what it was. A project saved with its exports in another order is planned in that order from now on, so its G-code can change and its files say out of sync
- Operations in no export of any pack stay in the view. They run after the exports, so no file counts on a cut that no file makes; in a setup with one pack whose exports follow the operation list they stay where they are in the list, as before. With several packs they are not in the stock the next setup starts with. When an operation is in two exports and no order fits both, the operation list's order is used
- When the next setup continues from this one, **continues from** chooses the pack whose cut stock it starts with (the first, until you choose)
- Export all NC writes every pack, each in a folder of its own (`Top_side/Pack_1/...`); beside the button one pack can be chosen. A setup with one pack is written as before
- Files: `web/packs.js` (new), `web/app.js`, `web/tree.js`, `web/exportall.js`, `crates/marcam-core/src/project.rs` (`packs`, `pack_name`, `carry_pack`, all optional), `crates/marcam-core/src/wizards.rs`. Tests: `web/tests/packs.test.mjs` (fast gate), the usereye sections "NC export packs", "NC exports dragged into another order" and "an export without the cut it skips", a check in `e2e.mjs`

### Export all NC: every setup's, or one setup's (2027-01-01)

(Mar: "there needs to be an 'export all NC' button. and an option to export for all setups and a way to export per setup.")

- **Export all NC**, under the list of setups, writes every NC export in one go. Beside it: **All setups**, or one of them. Each setup that has NC exports also has a ⤓ on its line, for its own
- In Chrome and Edge, on a secure address (https, or the computer itself), it asks for a folder and writes the files there. Elsewhere they are downloaded as one zip (a single file as it is)
- A project with several setups gets a folder for each in it, named after the setup, so `1-T1-Facing.nc` of two setups are two files, with the names their own ⤓ gives them. One setup: no folder
- The G-code is what each export's own ⤓ writes, byte for byte, and each one written says in sync. It waits for toolpaths being updated. Nothing planned is planned again; a setup not shown since the project was opened, or changed since, is planned once in the background, and the setup you work on stays as it is
- What cannot be written whole and up to date is not written, and a list says which and why: an operation paused, in error or refused, or a setup that could not be planned. The others are written.
- Rapids through the stock are asked about once for all the files. Only a setup that was shown has been simulated, so only its rapids are known; those not checked are named. A setup not on the screen whose plan has errors (the verifier's, a cut into the part, a holder or shank hit) is named too
- A file already in the folder that its export did not write last is asked about before it is replaced. After this an export's own ⤓ writes to its file in that folder
- A click on the button while it runs cancels it
- Files: `web/exportall.js` (new), `web/app.js`, `web/tree.js`, `web/style.css`. Tests: `web/tests/exportall.test.mjs` (fast gate), the usereye section "export all NC"

### Fix: a cut set down in the stock is not exported without what cleared above it (2027-01-02)

- An operation whose top is set down in the stock rapids to that top where an operation before it cleared the way. Two kinds of NC export were written without that one, in no export up to them, and would have gone into the stock in rapid: a pocket, a bore, a drilling or a contour on a bar, and on a block in the vise a drilling when the clearing was in another output. They are refused now, and the message names the operations to tick
- A rest roughing on a bar after an indexed cut (a pocket at an angle of A) is refused without it too: only rotary cuts counted
- On a bar every earlier cut counts, also one at its other end. On a block only one the tool comes near
- No toolpath changes
- Files: `crates/marcam-core/src/lib.rs` (`set_down_in`, `cuts_any`). Tests: `fast::lowered_top`, two

### Fix: an NC export is not refused for an earlier cut it never comes near (2027-01-02)

- An operation that skips what was cleared before it (a facing, a pocket, a rest roughing) is not exported without those cuts. Any earlier cut counted, even a drill at the block's other end. Now one counts only if the tool, its shank or its holder comes within reach of what it takes while below the stock's top
- On a block in the vise, with plain 3-axis moves. On the rotary axis, with a tapered ball, an imported program or anything else not known to be clear, every earlier cut counts as before
- Files: `crates/marcam-core/src/export.rs` (`left_out_of`, `apart`), `crates/marcam-wasm/src/lib.rs`. Tests: `fast::export_apart` (each one let through is simulated with that cut not made: it takes the same material)

### Fix: a rest roughing is not exported without its roughing (2027-01-02)

- A rest roughing (3D roughing and rotary roughing with Rest, a rotary pocket that starts from what is left) cuts only what the operations before it left. An NC export of it was written even when no export up to it holds those operations, and run that way it goes through the whole stock. It is now refused, as a facing or a pocket that skips what was cleared already is, and the message names the operations to tick
- An export before it (exports run in their order) or the same one holding them: written as before, the same G-code
- So is 3D roughing in a vise setup that starts from the setup before's stock, as it always cuts only what is left
- Files: `crates/marcam-core/src/lib.rs` (`cuts_rest`). Tests: `crates/marcam-core/tests/fast/rough_rapids.rs`, `crates/marcam-core/tests/rotary/rotary_pocket_rest.rs`, the usereye section "a rest roughing's export"

### Fix: an NC export with an operation in error is not written (2027-01-02)

- An export holding an operation in error (a picked face the model no longer has) was written without it, and only its tooltip said so. It now says "not written", and the message names the operation and why. Put it right, or untick it in the export
- So is one holding an operation whose tool is no longer in the project, or with nothing picked for it
- A refused export counts as not run: an export after it that skips what its operations would have cleared is refused too
- An operation you turned off is still left out on purpose, and its export written
- Files: `crates/marcam-wasm/src/lib.rs` (the export's `refused`, for every program that asks the engine). Test: `web/tests/exportrefused.test.mjs`, in the fast gate

### Fix: an NC file saved is always of the project as it is (2027-01-02)

- With **Update automatically** off, an export's ⤓ and **Download .nc** saved the G-code from before the last change, and the export said "in sync". Both now plan the change first, then save
- After a plan that failed they saved the G-code from before it. Now nothing is saved, and the message says why it could not be planned. With every operation paused nothing is saved either
- That is said before a file is chosen, as Chrome empties the file chosen when its chooser closes
- **Download .nc** saves the file you were looking at, also when the plan it waits for shows another
- An export whose toolpaths are not of the project as it is now says "out of sync" on its line, and why
- Files: `web/app.js` (`whenCurrent`, `outdated`), `web/tree.js`. Test: the usereye section "G-code saved is current" (`web/tests/usereye/setups.mjs`, `tests/fixtures/two_machines.marcam.toml`)

### Fix: each setup's files are for its own machine (2027-01-02)

- In a project whose setups are on different machines, every setup was planned, checked and written for the one machine in the list, the first setup's when a project was opened: a second setup on LinuxCNC got the Makera Z1's G-code. Each setup is now planned, checked and written for the machine it names
- The machine list shows the machine of the setup you are in. One chosen there, built in, imported or custom JSON, is for that setup only. As before, the project keeps only a built-in one; an imported or custom one lasts until another project is opened
- A setup that names no machine keeps the one it had when another is chosen for another setup; a new one starts on the last chosen. Editing a setup's form no longer drops an imported machine chosen for it
- Files: `web/app.js`, `web/project.js`, `web/tree.js`. Test: the usereye section "each setup's own machine" (`web/tests/usereye/setups.mjs`, `tests/fixtures/two_machines.marcam.toml`)

### Fix: an operation on what the ones before left is planned again when they change (2027-01-02)

- After an edit to an earlier operation, some operations could keep the toolpath planned on the old stock. On the test part a rotary pocket with Rest kept one that skipped two thirds of its G-code, as if the material the edit left standing were gone
- It took another operation between the two, one that ends in the same place whatever the edit. Then the plan cache saw nothing that had changed
- Four kinds: a rotary pocket with **Rest**, 3D roughing on a block carried over from the setup before, a thread milled round a boss, and a rotary deburr. They are now planned again whenever a cut before them changes
- A project saved with its toolpaths (**File > Include toolpaths**) could carry such a toolpath with it. Opened in this version these four are planned again
- Files: `crates/marcam-core/src/lib.rs` (`uses_prior`). Tests: `fast::plan_cache_prior`, the usereye section "a rest pocket after an edited one" (`tests/fixtures/rest_after_edit.marcam.toml`)

### Fix: the view's grid rests when the view does (2027-01-02)

- After a project is framed, the controls round the camera's place by about a hundred-trillionth of a millimetre on each of the next 110 frames or so, and the grid was drawn again on every one. Without a graphics card those frames took about twice as long. It is now drawn again only when what it shows can have changed
- Files: `web/viewgrid.js`. Tests: a check in the usereye section "the view's grid"

### Fix: a contour or outline set below uncut stock no longer plunges through it (2027-01-02)

- On a vise, a **2D contour** or an **Outline** whose top was set below stock still standing there fed straight down through it, then cut along the wall at that depth: with the top 4 mm down and a 1 mm step, 5 mm deep at once. Clear width could also come down by rapid into it
- It now goes down through that stock first, at its own step down. A contour is cut the same way all the way down (ramps, spiral, leads, tabs, several passes, Clear width and Clear the rest). An outline goes round each path that lies under that stock at every step from there, also where a wall starts lower down (a flange, a part lower than the top); the part's walls above the top are still left alone
- What counts is the stock the operations before left along the cut: where it was faced or cleared down to the top, the G-code is the same as before, byte for byte
- **The G-code of an existing project changes** where such an operation is under uncut stock, a block a little taller than the part and never faced too: one or more passes more. None of the examples or test fixtures that plan from the command line changes
- Not changed: an outline whose top is not set below the block's, on a part that starts lower, still cuts its first pass there at full depth. Where a wall leans out going down, the strip each level takes beside the one above (up to half the tool's radius wide) is cut at the stock's full height, as before
- Drill, chamfer, thread mill, engrave and V-carve on a vise are as before: they feed down to their top, with the warning
- Files: `crates/marcam-core/src/lib.rs` (`raised`, `t3_outline`), `strategy/outline.rs`. Test: `tests/fast/lowered_top.rs`

### Fix: on a bar, a bore, drill or contour set below uncut stock no longer rapids into it (2027-01-02)

- On the 4th axis, a **Bore**, **Drill** or **Contour** whose top was set below stock still standing there came down by rapid into that stock. The rapid check reported it ("RAPIDS THROUGH THE STOCK"), but the program was written
- It now starts where the stock stands, as left by the operations before it, and goes down through it at its own step down, helix pitch or peck. Each hole and each picked outline from its own height; ramps, spirals, leads, tabs, several passes and Clear the rest too. Tabs and depth are measured from the bottom, which stays where it was
- Where the bar was cut down to the top before, the G-code is the same as before, byte for byte
- **The G-code of an existing project changes** where such an operation is under uncut stock. Of the examples, one: in `examples/knob/knob_indexed.marcam.toml` the knurled body stands 0.2 mm above the cross hole's top, so the drill takes one more peck
- Stock standing less than 0.06 mm above the top (0.1 mm on a bar carried in or not round) is taken as cleared, and so is stock that only a narrow edge of the tool reaches (under about 0.5 mm, 0.8 mm on those bars): beside an earlier cut it can still come down by rapid into that edge, and the rapid check says so
- Not changed: a contour's finishing pass can still come down by rapid into the thin skin it is there to cut
- Files: `crates/marcam-core/src/lib.rs` (`bar_over_holes`, `bar_over_along`), `strategy/three_axis.rs` (`drill`). Test: `tests/fast/lowered_top.rs`

### Fix: a bore or pocket set below uncut stock no longer plunges through it (2027-01-02)

- On a vise, a **Bore** or **Pocket** whose top was set below stock still standing there fed straight down through that stock, and a pocket then cut sideways at that depth: with the top 4 mm down and a 1 mm step, 5 mm deep at once. There was a warning, but the program was written
- It now clears the stock above its top on the way down, at the same step down (a bore: the same helix pitch). Picked pockets, pockets with islands, adaptive and rest pockets too. An island is left standing as high as the stock is there
- What counts is the stock the operations before left: where it was faced or cleared down to the top, the G-code is the same as before, byte for byte
- **The G-code of an existing project changes** where such a bore or pocket is under uncut stock: more passes, and a longer time. A pocket picked low in a tall part, with nothing roughed before it, is one. Of the examples and test fixtures only `tests/fixtures/solidcraft/bracket.marcam.toml` changes: its pocket is 31 mm down in the uncut block, 2 min before and 11 min now
- Only these two operations here (contour and outline: the entry above)
- Files: `crates/marcam-core/src/lib.rs` (`stock_above`), `strategy/bore.rs`. Test: `tests/fast/lowered_top.rs`

### A probe feature's position fields are scrub sliders, and the view follows them (2027-01-01)

(Mar: "probe feature, x and y position fields need to be scrub sliders (x isn't). 3d view should live update as it is changed.")

- **X** is a scrub slider as Y was, and so are the **top** and, on a bar, the **index angle**
- While any of its fields is dragged, nudged or typed in, the feature's outline and handles in the 3D view move with it. It is planned once, when it is let go: one undo step. Dragging a handle still updates the fields
- An empty top shows the stock's top in grey, and is dragged from there
- X was left out on purpose: positions are typed fields in every operation, and Y had been missed from that list. The other operations are as they were
- Files: `web/tree.js`, `web/probegizmo.js`. Tests: the usereye sections "probe features" and "probe features on the bar"

### A round probe feature's size is called diameter (2027-01-01)

(Mar: "probe feature when in "bore" -- width parameter should become diameter.")

- With the shape set to bore, the field is **diameter**, not width. A boss is round too, so there it is diameter as well; a pocket keeps width. The name changes as the shape is clicked; the number stays
- Only the name on the page: projects, the API and the G-code are the same
- Files: `web/tree.js`. Test: the usereye section "probe features"

### X, Y and Z handles on a probe feature (2027-01-01)

(Mar: "probe feature needs X Y Z handles to position it.")

- A selected probe feature has three arms at its centre, as the work zero has: **X** and **Y** move it along that axis alone, **Z** moves its top up or down with its depth kept. The centre handle (X and Y together) and the size handles are as they were
- On a 4th-axis bar: X along the bar and Z out from the axis at the feature's angle. The angle is still set by dragging the centre round the bar, so there is no Y arm
- 0.1 mm steps, Shift 0.01 mm. X and Y snap to the middle of the part (or stock). The fields follow; one plan and one undo step on release. Double-click: X or Y back to the middle, Z back to the stock's top
- A top below the stock's now has the stock above it cleared first, in steps; a boss's post is cut down to its top as well. Before, on a vise, the tool went straight down through that stock at the plunge feed. A top at or below the stock's bottom is refused. With the top empty, or at the stock's top, the G-code is the same as before
- The Z arm replaces the blue top handle at the edge of the stock, for probe features only
- Files: `web/probegizmo.js`, `web/wcs.js` (`axisArm`), `web/rangegizmo.js`, `web/tree.js`, `crates/marcam-core/src/lib.rs`, `job.rs` (`clear_above`). Tests: `tests/fast/probe_feature.rs`, the usereye sections "probe features" and "probe features on the bar"

### The 3D view's grid is a real, dimensioned one (2027-01-01)

(Mar: "the marcam grid is nonsense / decoration right now. it needs to be a real dimensioned grid that subdivides properly at the current zoom level")

- The grid was wallpaper: 24-pixel squares behind the view, in the dark theme only, that did not move with it. Now its lines are at round millimetres from the setup's work zero, so what it reads is the G-code's X and Y
- It subdivides as you zoom: lines 0.1, 1, 10, 100 mm apart and so on, every tenth heavier, finer ones fading in before they would be crowded
- Numbers along X and Y, with the unit, stand beside the work and stay at the view's edge when you zoom in past it. The lines through zero are red (X) and green (Y), blue for Z
- It lies under the stock and its vise. In the view cube's front and side views it faces you and shows Z
- In the light theme too, and over a background colour of your own (View > Colours)
- It follows the work zero as you drag or pick it. Its lines are behind everything, so they never cover the part, and neither they nor the numbers take a click
- Files: `web/viewgrid.js`, `web/app.js`, `web/style.css`, `web/sw.js`. Tests: `web/tests/viewgrid.test.mjs` (in the fast gate), the usereye section "the view's grid"

### Fix: the stock follows its handles as they are moved (2027-01-02)

(Mar: "when postioning stock with handles, the stock needs to live update as the handles are moved.")

- A stock from a file and a carried piece (what the setup before left) stood still while a handle was dragged, and went to their place only when it was let go: the drawing of a step of the drag was skipped for both. They now move and turn with the handle, each frame, as a plain block and a bar already did
- With **Simulated stock** (or Material left, or Surface finish) on, every stock stood still: the simulated stock was of where it had been. While a handle is dragged the stock is now shown as it starts, uncut, where the handle has it, until it is simulated again
- A carried piece's part, the vise's jaws, the chuck and the work zero's axes go with it. The arrows of a stock from a file, and the Part's arrows and rings on a carried piece, move the piece itself (an orange ghost of it until now), and the Offset fields follow
- Let go, a carried piece and a stock from a file stay drawn where they are until the engine's drawing comes; they were shown as a plain box for a moment
- As before: nothing is planned, simulated or asked of the engine while a handle is held; one edit and one plan when it is let go; the snaps are the same. The toolpaths stay until the plan
- Files: `web/app.js` (`drawModel`), `web/handles.js` (`carryPose`, `carryMove`), `web/machining.js`, `web/stockgizmo.js`, `web/wcs.js`. Tests: the usereye section "the stock follows its handles", `web/tests/stockgizmo.test.mjs`

### marcam starts with a blank project (2027-01-01)

(Mar: "marcam should startup with a blank project.")

- The app opens on an empty project, the same as **File > New** gives: no part, no setup, no operation, nothing planned. Until now every load opened the knob example and planned it. The same in a browser tab, after a reload and in the installed app
- The examples are where they were, in the **Example** list
- The first setup added gets the machine this browser remembers (the last one picked or imported), as after File > New; the knob example set it back to the Makera Z1 at every load
- As before, a reload does not open the last project again, and the browser asks before leaving unsaved changes. A part, a project, New or an example given while the app is still starting is still done once it is up
- Files: `web/app.js` (the start calls `newProject` of `web/project.js`). Tests: the usereye section "the app starts with a blank project", a check in `e2e.mjs` and in `pwa_eye.mjs`; the tests that worked on the knob of the start now load it (`web/tests/example.mjs`)

### NC exports dragged into another order (2026-12-30)

(Mar: "need to have a way to reorder NC exports by drag and drop")

- A line under **NC exports** is dragged up or down, as an operation is: the line held is faded, a drop line shows where it goes, Escape leaves it where it was. Or click it and press Alt+Up / Alt+Down. One edit, undoable, saved with the project
- Let go off the lines, as below the last one, it goes where the drop line is. The setup's Tools list, dragged by the same code, now does too
- Default names carry the number of their place, so they are numbered again: `3-T1-Facing` dragged to the top is `1-T1-Facing`. A name you typed never changes
- A file already written stays on disk as it was, under its old name. Its export says out of sync, and which name it was written under, until you write it under the new one. A file chosen for an export under its default name is asked for again; one you gave another name stays its export's
- An export that needs what an earlier one cuts is checked again in the new order, and still not written when none before it holds that operation
- No toolpath is planned again; the G-code is made again with the new names. A write waits for the exports' G-code in the order they have by then
- Files: `web/exports.js`, `web/tree.js`, `web/app.js`, `web/project.js`, `crates/marcam-core/src/project.rs` (`given_name`, `posted_as`, both optional). Tests: `web/tests/exports.test.mjs`, the usereye section "NC exports dragged into another order", a check in `e2e.mjs`

### Fix: "Opening ..." stays until the project is open (2026-12-29)

- A project opened while the one before was still being planned: when that plan ended, the page said "Updated ..." or "Generated ..." and was marked done, though the new project was still being read: about 1 to 4 s in a test on a small part, longer with a big file or a STEP part. Now the plan of the project before says nothing over "Opening ...". The plan of the new one is said as before. Older than v15.0.0
- Test: the usereye section "a project opened as the one before is planned" (`web/tests/usereye/operations.mjs`). Files: `web/app.js`, `web/project.js`

### Fix: the setups' rows no longer move by themselves under the pointer (2026-12-29)

- **A setup clicked:** its "Detected:" line (the part's holes and pockets) was looked for only then, and came in after the setup was drawn: the setups below it went down a row 40 to 80 ms later on a small part, later on a big one or a busy machine, and a click there could land on another row or on none. The features of the other 3-axis and indexed setups are now looked for ahead, one setup at a time, once the project is open, on the worker the page's edits use beside a plan: a setup is drawn with its line. (A setup clicked before its own were found still gets its line after, once; so does one with no part of its own, which takes the piece a setup before left: that piece is worked out by planning those setups)
- **The setup list scrolled down:** each time the tree was drawn again, as at every plan landing, the list went back up by the height of the "Detected:" line, over 500 px on a part with many pockets. It was scrolled back before that line was in, the list still too short. It now stays where it is
- Nothing looks different. Both are older than v15.0.0
- Found by full-55's lost clicks (below). Test: the usereye section "the setup list steady" (`web/tests/usereye/operations.mjs`). Files: `web/tree.js`, `web/app.js`

### Fix: an engine worker that cannot be started no longer leaves the page waiting for ever (2026-12-29)

- The page starts engine workers again as it needs them: the one that checks an edit while a plan runs is ended after 15 s idle. When such a start failed, the server away for a moment as during a deploy, that check was never answered, nor any later one until the page was reloaded; only the status line said something, until its next message. Found looking for what hung full-54's stress 4/4 on Windows; that this was its cause is not shown
- Now the worker is started again after 1 s and then 2 s, and asked again what waits on it. If the third start fails too, its calls fail, saying that the engine could not be started, and the next call tries again (`workerNotStarted` in `web/app.js`). The same when the worker came but its engine file did not (`unloaded` in `web/worker.js`), where every call failed until then. A planner started so is given the operations already planned. A simulating worker lost as the page started is replaced when next asked. (The rest material check's worker, its script lost, fails its call at once as before, and the next plan starts another.) A check that fails late no longer puts its error over a tree drawn since (`refresh` in `web/tree.js`)
- Test: the usereye section "an engine worker that cannot be started" (`web/tests/usereye/app.mjs`)

### A 2D contour can clear the stock beside it (2026-12-30)

- Mar, 2026-12-30: a 2D contour needs a way "to cut out a box in stock but to clear the rest on the perimeter not just follow the contour (or a clear the rest checkbox)"
- Two controls in the 2D contour's form. Clear width: the stock cleared this far from the outline, on the side the tool runs (0, the default: only the contour, as before). Clear the rest: all of it, out to the stock's edges; inside a hole, the whole hole
- At each level the passes follow the outline from the outside in, coming in from beside the stock where they reach its edge, and the contour is the last cut on the wall. They are XY stepover apart (0.4 of the tool when empty) and cut only where stock is left, after earlier operations too
- They keep off the rest of the part where it stands above the level, the other outlines picked, and the vise's jaws (said in the operation's note when stock is left beside them)
- With tabs, the rest is cleared down to the tabs' top and only the contour goes deeper: the tabs hold to the stock left there. With Spiral, the rest is cleared first, then the spiral
- With both off, every project's G-code is as it was
- Tests: `crates/marcam-core/tests/vise/contour_clear.rs` and the usereye section "a contour that clears the rest". Files: `crates/marcam-core/src/strategy/contour_clear.rs` (new), `strategy/three_axis.rs`, `strategy/contour_walls.rs`, `lib.rs`, `job.rs`, `ops.rs`

### Test fix: the stall watch's CPU figure held against the command's own (2026-12-29)

- The stall watch's test asks only 0.1 s of CPU of its busy command since the fix below, so a watch that counted a part of the CPU used would have passed. The command now notes its own CPU time as it goes, and every figure the watch reads while it runs has to agree, to 0.1 s under and 0.5 s over (its shell's), however busy the machine is. A watch made to count half of it, or whole seconds only, fails (tried); with a quarter of a core for the command it passes
- Files: `web/tests/stallwatch.test.mjs`

### Fix: a setup's STEP file that can't be read is said in red (2026-12-29)

- A project opened with a setup's own part a STEP file the STEP reader can't read (cut short, or not STEP after its header) said nothing: the file went to the engine as it was. Mar, 2026-12-29: "Show a red error when a setup's STEP file can't be read"
- Now the red error line names the setup and the file, with the reader's reason: `Setup 2 (setup2): bad.step can't be read as a STEP file: <the reason>`. It is said once the project is open, after any error of the open's own (joined with "; "). The same line comes when such a STEP is chosen for a setup's part: its Part line's Replace model... or Import model..., File > Replace model..., or a STEP dropped on the page to replace the part (all go through Replace model; it said only `bad.step: <the reason>`). It goes when the file is replaced by one that reads, or another project is opened. A STEP that reads shows nothing
- Unchanged: a STEP no setup uses says nothing on open; when the STEP module itself could not be loaded, nothing is said on open and Replace model says `bad.step: <the reason>` as before (the file is not blamed); the project's main part's own bad STEP keeps its message
- Tests: `web/tests/project.test.mjs`, the usereye section "a setup's STEP that can't be read" (`web/tests/usereye/setups.mjs`) and a check in `e2e.mjs`. Files: `web/project.js`

### Test fix: the stall watch's own test on a busy machine (2026-12-29)

- The fast gate failed twice on chug at "a quiet command busy on the CPU is left to finish". The test wanted 0.5 s of CPU within the 0.5 to 0.75 s between two looks, most of a core; with the machine busy the command got 0.4 s and was taken for stalled. Now 0.1 s is enough (the frozen command beside it uses none). The full run's own watch asks for 2 s in 2 minutes, as before
- Files: `web/tests/stallwatch.test.mjs`

### Test fix: a project just opened is clicked once its tree is laid out (2026-12-29)

- full-55's usereye 4/4 failed on Windows, also when run again: "feature layer", the after setup's operations not there in 5 minutes. The test's one click on that setup's name hit nothing: the shown setup's "Detected:" line came in between the click's aim and its press, and moved the setups under it down 21 px. The app says "Opened" only once that line is in, but the page was already marked done, by the end of the plan of the project before; the test takes that mark for the opened project. On chug the same click missed in 7 of 80 tries
- Now the 41 places that open a project this way wait for that line too (`projectOpened`). The app is as it was
- Files: `web/tests/usereye/common.mjs`, `web/tests/usereye/features.mjs`, `web/tests/usereye/operations.mjs`, `web/tests/usereye/sharp.mjs`

### Test fix: play after a cancelled simulation is looked at once it plays (2026-12-29)

- full-55's usereye 4/4 failed on Ubuntu, also when run again: "play pressed after the cancel", the playhead still at 0. When the playback was still running as the stock was turned off and on, before the ring was clicked, the page stayed marked as playing; the test took that mark for the new playback, and looked at the playhead before the new simulation (answered 2.5 s late by the test) was there. On chug, with the playback left running: 3 of 3 failed
- Now it waits for the playback's own state, a simulation there, playing, its first frame drawn (3 of 3 passed, as with the playback paused), and says how long the program is. The app is as it was
- Files: `web/tests/usereye/planning.mjs`

### Test fix: a stress test that hangs fails in minutes, and says why (2026-12-29)

- full-54's stress 4/4 on Windows stopped without a word in "every example (plate)" and was cancelled two hours later. The test's calls into the page had no limit of their own: the 5 minute cap is looked at between calls, so one call never answered was waited for without end
- Now a page call has 5 minutes and a scenario or seed 45. One that runs out fails by its name, with the action it was at and what was found: the page busy in a script (ended, to tell), the page answering but waiting for something (its status and the engine calls not answered are said), the page dead or crashed, or the browser gone. A picture is taken where the page still gives one, and the next scenario gets a fresh page; with the browser gone the run ends there, and the retry runs it whole. A crash or a lost browser is said at once
- Tests: `web/tests/pagecalls.test.mjs` (a made-up browser), in both suites of `scripts/check.sh`; in a real one by `MARCAM_STRESS_HANG` (docs/testing.md). Files: `web/tests/pagecalls.mjs` (new), `web/tests/stress.mjs`

### Fix: File in inches on a relief also makes a hand-typed model of it bigger (2026-12-29)

- On a part made from an image (the plaque), File in inches makes every model of that image bigger, as an STL's file written again is for every setup that reads it. A model typed by hand in the project's JSON with only its sizes (`width`, `height`, `depth`, `base`; the engine fills in `invert`, `wrap` and `max_pixels`) or its keys in another order is the same relief, but was not matched (by its JSON text) and stayed as it was: that setup's part 25.4 times smaller than the other's
- Now the image settings are compared with the engine's defaults filled in and in one order (`scaleReliefs` in `web/project.js`); each model keeps its own keys
- Tests: `web/tests/project.test.mjs`, the usereye section "a relief typed by hand, in inches" (`web/tests/usereye/setups.mjs`) and a check in `e2e.mjs`'s plaque block

### Fix: a setup made independent while its relief is made, another edit meanwhile (2026-12-29)

- On a part made from an image (the plaque), a setup's Starts set to independent, or + Add setup, waits for the relief the engine makes when it is not made yet (after File in inches, or its image's settings changed). Another edit of the person's landing meanwhile (an NC export written, a rename, an Undo) dropped the switch or the new setup with nothing said: the select went back on "continues"
- Now it is made again on the project as it is then (up to 5 times), as the setup's form already is; with another project opened meanwhile it is still not made (`setSource` and `addSetup` in `web/project.js`)
- Test: the usereye section "a relief waited for, the project changed meanwhile" (`web/tests/usereye/setups.mjs`) and a check in `e2e.mjs`'s plaque block

### Test fix: the GPU tests look at the memory of the GPU their browser draws on (2026-12-29)

- On chug, with two GPUs, the tests looked at GPU 0 (the RTX 3080 Ti): its free memory, and the llm-server on it waited for. Chrome chooses its GPU by itself: on 2026-12-28 a test browser held 428 MiB on GPU 1 (the RTX 5080) and 3 MiB on GPU 0. So a test could be stopped for want of memory on a GPU it did not use, or run on a full one, and be judged beside the wrong server
- Now a browser with the tests' flags is opened for a moment first and WebGL asked which card it draws on; the free memory, the server waited for and the one watched are that GPU's. `MARCAM_GPU_INDEX` still says it by hand. When it can't be told, the test says so and takes GPU 0. The message of too little memory names the GPU
- Tests: `web/tests/test_browsers.test.mjs`. Files: `web/tests/browser_gpu.mjs` (new), `web/tests/gpu_guard.mjs`, `web/tests/llm_share.mjs`, `scripts/gpu-run.mjs`

### Test fix: browsers left by earlier tests are closed (2026-12-29)

- A browser suite ended by a signal closed neither its browser nor its server; one on chug stayed for over 7 hours, holding GPU memory the next tests needed
- Now a suite ended by SIGTERM, SIGINT or SIGHUP closes them, and, on Linux, each browser suite first closes the browsers of tests that are gone: headless, on a debugging port, on a `marcam-*` profile in the temp folder, their test no longer running. A person's browser and a running test's are never touched
- Tests: `web/tests/test_browsers.test.mjs` (a stand-in browser: its test killed, the next one closes it; a running test's and one on another profile left alone), in both suites of `scripts/check.sh`. Files: `web/tests/test_browsers.mjs` (new), `web/tests/gpu_guard.mjs`

### Fix: `marcam mcp` simulates a stock from a file (2026-12-28)

- The tool `simulate` gave the engine one file, the part's, and one file alone is taken for every file a project names: with a stock from a file the part was the stock too, with nothing said (the plate, its block from a file: 0.002 mm of material left where there are 3.96). With a part that is not a file (the knob) it answered "its stock's file ... is not given". `pickables` asked for another model than the setup's own gave the setup's part's features. `marcam run` and `marcam simulate` read each file by its name and were right
- Now the engine is given every part and stock file the project names, by name, as the web app gives them, and an error names the files it could not read (`mesh_bytes` in `crates/marcam-cli/src/mcp.rs`)
- Test: `simulate_with_a_stock_from_a_file` (`crates/marcam-cli/tests/mcp.rs`): the plate's block and the knob's bar as files, simulated as with their own stocks; a missing part said, not taken from the stock's file of the same name

### Fix: Import part and Replace model keep the operations when the stock is from a file (2026-12-28)

- With a stock from a file, File > Import part over the part there removed every operation of the setup ("removed (they do not fit this setup)": the plate's six), and so did Replace model on a part that is not a file (the knob's profile). Undo brought them back. Two causes: with more than one part file the engine is given them by name, and the new part went in under the old one's name, so the new project's part was not found (also with setups that have parts of their own); and the new part was placed on the stock's file as on a bar with no size, its place not a number
- Now the new part is given under its own name beside the others (`meshesWith` with `files`, in `web/project.js`), and it is placed on the stock's box as on a block or a bar of that size. The stock stays where it was, as any stock does when a part is imported: a stock from a file is placed by the part, so its Offset takes up what the part moved (`stockStays`). The engine turns a stock's file as its part's: a new part drawn along another axis, or not turned as the old one was, turns the stock too, and the page now says so
- A part imported with the name of a stock's file is given another name, and no longer takes the stock's place
- The kept operations' picks are looked for on the new part. When the engine cannot look for them, they say so and are not planned
- Test: the usereye section "the part replaced, its stock from a file" (`web/tests/usereye/files.mjs`), also with operations on picked features

### Fix: Replace model leaves the operations of setups with another part alone (2026-12-28)

- With setups that have parts of their own, Replace model on one put the picked operations of the others in error ("Pocket 20.00 x 14.00 ...: not on the new model"), and they were not planned until picked again. The engine looked for every operation's picks on the new part, also of the setups whose part is another file. So did a setup's part changed to another file, a render of an OpenSCAD or SolidCraft part, and `marcam mcp`'s `replace_model`, which give the engine the new part alone. `marcam replace-model` reads each setup's own file, and did not
- Now only the setups whose part is the replaced file have their picks found again; the others stay as they were and are not in the report (`replace_model_alone` in `crates/marcam-core/src/replace.rs`)
- Tests: `replace_model_and_the_other_setups_part` (`crates/marcam-cli/tests/mcp.rs`), `another_setups_part_replaced_leaves_the_picks_alone` (`crates/marcam-fixtures/src/replace_tests.rs`), and the usereye section "the picks kept, the setups with parts of their own" (`web/tests/usereye/files.mjs`)

### Fix: a setup given another part has its picks looked for on it (2026-12-28)

- A setup given another file, or another setup's part, in its form: when it had shared its part with another setup, every operation of it on picked features went in error, "not found where the part is now: pick it again", though the features are on the new part. The page looked for the old file's faces on the new one (`picksFollow` in `web/app.js`). Now the picks are looked for on the new part, and only an operation whose feature it does not have says so ("not on the new model") and is not planned. The other setup keeps its part
- File > Import part with a part of the same size and place, or with the same file changed and written again under its name: an operation whose feature the new part does not have stayed as it was, planned, with nothing said (nothing had moved, so its picks were not looked for). It says so now as well (`moved_given` in `crates/marcam-core/src/replace.rs`). So does an operation picked on a part that is not a file (the knob's profile) when a file takes its place
- An operation on painted faces kept them after an import, by the triangles' numbers, which are other triangles on another part. With another number of triangles the plan said so; with the same number nothing did. An import now marks the operation, to be painted again; the same part imported again, or the file a project was saved without, keeps them
- A setup whose part cannot be read no longer stops the picks of the other setups from being looked for
- Tests: `a_setup_given_another_part_in_the_same_place` (`crates/marcam-core/tests/project/picks_moved.rs`), the usereye sections "the picks kept, the setups with parts of their own" and "a changed part imported under its old name" (`web/tests/usereye/files.mjs`)

### Fix: a stock from a file works when the part has no file of its own (2026-12-28)

- With a part that is not a file (the knob example's profile, a setup with no model), a stock's file picked in the Stock pane ("From a file") was drawn, but nothing was planned: "setup "setup1": its stock's file "..." is not given" on every operation, and the same for the simulation, the playback, the work zero and a new operation's defaults. The page gives the engine the setups' own files in the place of the project's part file, and did not when there is no part file. So since a stock could be a file; the command line plans such a project as it should
- Now the files are given also when the part has none (`engineOn` in `web/app.js`)
- And the engine takes a file for the setup's part only when the setup names one (`parse_mesh` in `crates/marcam-wasm/src/lib.rs`). It took the first file given, so the knob's whole cut was a 10 mm gouge into its own stock. The same false gouge was reported before this for a profile setup in a project whose other setup has a part file. `marcam run` and `marcam simulate` had neither
- So a setup with no part that holds an operation which needs the part's surface (rotary parallel) now says so ("mesh operations need part.mesh or part.profile"), as the command line does; before, in the web app, it was planned on another setup's part file, not placed. Programs that call the engine themselves: part bytes given with a job that names no part file are not used
- Tests: the usereye section "a stock from a file, the part with no file" (`web/tests/usereye/files.mjs`): the knob with a bar from a file planned with no gouge, played to the end, saved and opened again; and the engine's `a_file_that_is_not_the_part_is_not_taken_for_it`

### Fix: a .scad dropped on the page is imported (2026-12-28)

- An OpenSCAD file dropped on the page was refused with the message "drop an .stl, a .step, a .scad or ... to import it": the page's list of dropped files that are parts did not have it. Now it is taken as File > Import part takes it: a new setup's part, or the selected setup's part replaced. SVG, G-code and other files dropped are answered as before
- Test: the usereye section "a .scad dropped on the page" (`web/tests/usereye/app.mjs`)

### Fix: a part or project given before the app is ready waits for it, and is not lost (2026-12-28)

- The page's menus are up at once; the engine and the first example come after, seconds later on a slow computer. That start clears the project and its part as it goes, so a part imported or dropped meanwhile was lost (the knob in its place, or a project with no part: "no mesh given"), and so were a project opened, New and an example chosen. So since the web app's first Import (2026-11-16)
- Now each of them waits until the start is done, and then they are done one after another in the order given (New, then a part: the part goes in the new project): File > Import part, Replace model, Open and New, a file dropped on the page (a part, a SolidCraft design, a project), a stock's file, the examples, + Add setup, the finish test and the advanced panel's part file (`whenReady` in `web/app.js`). A file that cannot be read keeps its message while the example is planned. Once the app is ready nothing is different: `whenReady` does it at once
- An engine that cannot be loaded (its worker missing) now fails the start instead of leaving it waiting: the page says that the engine failed to start, and says so again when a file is given then (nothing can be done with it without the engine)
- Test: the usereye section "a file given before the app is ready" (`web/tests/usereye/app.mjs`): the start held 6 s (30 s where a slow machine needs it) at the engine's first answer or at the example's, and meanwhile a part picked and dropped, an OpenSCAD and a SolidCraft one, a project opened and dropped, New, an example, New and then a part, Replace model, a part and then a stock's file, a file that is no part, a project without its part file; and the engine's worker missing

### Fix: an open relief in a vise is measured from above, not inside out (found in review item C1, 2026-12-27)

- Material left, Surface finish, the simulation's gouge check and the CLI's `surface-finish` tell a part's outside by its faces' winding, turned by the sign of the mesh's volume. That volume was taken about the origin, which for an open mesh (a relief: a surface, not a closed solid) is no volume: a relief facing up whose heights are below Z0, as the plaque example's are in its vise (Z -4 to -1, the stock's top at Z0), read inside out. On `examples/plaque`: Material left drew a fuchsia "Overcut" band along the relief's left and front edges and in rings round its middle where the toolpath had not cut into it; Surface finish never coloured the relief (its legend stayed at "waiting for the sharp view", the picture Material left's); `marcam surface-finish` gave 0 of 5145 sites measured, all "uncut"; and a cut 0.5 mm into the relief was no gouge in the block's simulation (the app's Simulated stock line, `marcam run` and `simulate`): its 3D confirmation read it as stock over the part
- Now in a vise's block (a 3-axis setup) the sign is the volume under the faces down to their lowest point (each face's area seen from above, signed by its winding, times its centre's height over that point): for an open relief facing up, positive wherever it is placed. On a rotary it is the volume about the origin, on the axis, as before: right for any surface facing away from the axis, a patch of one under the axis too (which the volume under it reads inside out). For a closed mesh both are its volume: nothing changes
- The plaque: Surface finish shows its scallop (`marcam surface-finish`: 5127 of 5145 sites measured, median 0.0097 mm, for the finish's 0.01 mm target), Material left no overcut on the relief, and the cut 0.5 mm into it a gouge. Left: an overcut read within 1.5 mm of the surface's open edges (268 sites, all of them there; the test allows none further in), where the ball rolls off the edge and a surface has no inside beyond it
- The same rule, by setup, in the tri-dexel's Material left (no GPU), `marcam left3d` (its report's volume is now the one the sign is taken from), the coverage, the rest check and the gouge checks' 3D confirmation (`sim::Confirm`). `check-picks` keeps the volume about the origin on purpose: it warns where the mesh is open. The planner is unchanged (the G-code of every project under `examples/` and `tests/fixtures/` and of Mar's impeller-13 the same to the byte)
- Tests: `left3d.rs`'s `an_open_relief_faces_out_by_its_setup` (a relief up and down at Z -4, 0 and 6 in a block; a bar's patch facing out from the top round to under the axis on a rotary; a closed box turned and not, by both), `tests/vise/relief.rs`'s `the_plaques_open_relief_is_measured_from_above` (over 90% of the sites measured, the median under 0.02 mm, no overcut off the edges) and `a_cut_into_the_plaques_open_relief_is_a_gouge` (over 0.3 mm deep, the plan as it is clean); with the old rule all three fail. The rotary's wiring: `an_open_patch_under_the_axis_keeps_its_sign_on_the_rotary` (an open patch of a bar under the axis: a ball cut 0.5 mm into it a gouge in `simulate_job`, `left_in_3d`'s volume positive; it fails with `Confirm::new(m, true)` in `sim.rs` or with the block rule in `out_sign_for`). In the app: usereye's "an open relief in the vise" (`web/tests/usereye/material-left.mjs`, GPU only: the exact view's part sign +1, no overcut pixel more than 2 mm in from the relief's open edges, the finish picture measured) and e2e's plaque block (the engine's `exactJob` part sign +1) Files: `crates/marcam-core/src/left3d.rs` (`outward_volume`, `out_sign`, `out_sign_for`), `sim.rs` (`Confirm::new`), `sim3.rs`, `surface_finish.rs`, `coverage.rs`, `rest_check.rs`, `crates/marcam-wasm/src/lib.rs` (`exact_job`'s `part_sign`)

### Test fix: e2e's checks of deleting a setup see its question again (2026-12-28)

- The full e2e failed on "deleting a setup" and "deleting the last setup" ("asked 0"), the page as it should be: the three newest checks before them (a STEP part beside another, a scaled OpenSCAD part, a part attached) answered the page's questions by replacing `window.confirm`, and left it so for the ones after. They now have their questions answered as every other check does (`web/tests/e2e.mjs`)

### Fix: a scaled main part is saved at its new size (STEP, OpenSCAD, SolidCraft) (2026-12-28)

- When the project's first part was scaled, the page kept the file it was read from beside it, unscaled, and File > Save wrote that file in place of the scaled part: the part was placed and planned at its new size, but opened again it was back at its old size while the setup's placement and operations were the scaled part's. A STEP part scaled with the Part pane's File in inches (x25.4) was saved as the STEP at its old size. An OpenSCAD or SolidCraft part was saved as the STL it was last rendered or built as, at its old size; the Part pane offers File in inches for an STL or a STEP only, so only a scale asked through the page's script (`window.__marcam.project.scalePart`) reached them
- Now a scaled main part is saved at its new size. A STEP: its scaled STL is saved under its file's name (read by what it holds when opened again; the STEP's own bytes are no longer kept). An OpenSCAD or SolidCraft part: its scaled STL is saved, its design beside it as before; changing a value in its SCAD or SolidCraft pane still rebuilds the part at the design's own size
- Tests: `web/tests/project.test.mjs` (`scaledSource`: the STEP main part scaled saves its scaled STL; an OpenSCAD part's design kept with the scaled STL), the usereye section "a STEP part in inches, saved and opened" (`web/tests/usereye/setups.mjs`: the real File in inches, saved and opened: 25.4 times its size; on f90654d7 its old size), checks in `e2e.mjs` (the STEP first part scaled x2, and an OpenSCAD first part scaled x2, each saved and opened: twice its size; on f90654d7 its old size). Files: `web/project.js`

### Fix: the Attach mesh input never takes another setup's part file (2026-12-28)

- With no part in the page (a project opened without its part file, `part.stl` for vise1 and setup2) and a setup given a part file of its own (vise1 given `knob.stl` in its form), a part attached by the hidden legacy Attach mesh input (`#mesh`, never shown on the page) took the name of the project's first part file, `knob.stl`, and its bytes replaced the knob: vise1 was placed and planned on the attached part, and Save wrote it as `knob.stl`; `part.stl` stayed missing
- Now the part attached fills the first part file a setup uses that the page has no bytes for (`part.stl`: setup2 on it), never a setup's own nor a file only an unused model names. When the page has every file the setups use, it gets a name of its own (`.step` for a STEP, saved as the STEP it is); no setup uses it then, so the next edit of the project leaves it out and it is not saved. As before when the project's first part file is the missing one
- Tests: `web/tests/project.test.mjs` (`attachedPartName`: the missing file, a STEP's `.step`, an unused model's file passed over), a check in `e2e.mjs` before "the work zero" (without the fix vise1 placed on the dome, 4 x 12 x 12, not the knob). Files: `web/app.js`, `web/project.js`

### Fix: a STEP part kept beside another setup's is saved as the STEP it is (2026-12-28)

- In a project whose first part is a STEP (`box.step`, used by vise1 and setup3) with another setup on its own part (`dome.stl`), giving vise1 the dome's part (its form or the Part pane) kept the STEP beside the dome, as it should, but File > Save wrote its STL under the name `box.step`. Opened again, nothing showed; once the STEP was the project's first part again (vise1 given setup3's part) and the project saved and opened once more, it said in red "box.step: not a STEP file (no ISO-10303-21 header)" and the part was not read as a STEP. A bundle with a STEP's own bytes among the setups' part files gave the engine those bytes, which it does not read in the browser
- Now Save writes a STEP part kept beside the first one as the STEP it came as, and opening a project reads a STEP among the setups' own part files as a STEP (its STL given the engine, its own bytes kept to save again). A part file is read as a STEP by what it holds, as the engine reads parts, not by its name: a project already saved with an STL under a `.step` name opens with that STL, no red error. A STEP setup's own part that is scaled (File in inches) is saved as its scaled STL, not as the STEP at its old size. The STEP header is looked for in a file's first 256 bytes, as the engine does (it was 64), so a STEP that starts with blank lines is read as a STEP.
- Tests: `web/tests/project.test.mjs` (the STEP's setup given another's part: `a.step` saved as its STEP's own bytes, the engine given its STL, on 3490876e the STL was saved; scaled, its scaled STL saved, `scaledExtra`; `isStep` past 64 bytes of blank lines), the usereye section "a STEP part kept beside another, saved and opened" (`web/tests/usereye/setups.mjs`) and a check in `e2e.mjs` after "each setup its own part" (on 3490876e the saved `box.step` began "marcam STEP", an STL, and the last open said "box.step: not a STEP file"; the e2e check also scales setup3's own STEP x2, saves and opens it: still twice its size). Files: `web/project.js`, `web/step.js`

### Fix: Fit to part, + Add setup, File in inches and Import model work on a part made from an image (2026-12-28)

- In a project whose part is a relief made from an image (the example "Relief plaque from an image (Carvera vise)": its part is `plaque.png`), five actions read the image file as an STL and failed on it: Fit to part in the Stock pane did nothing; + Add setup added nothing; a second setup switched to "independent" in its Stock pane stayed as it was (each said "not an STL file" only in the browser's console); File in inches (x25.4) in the Part pane said in red "Scale the part: not an STL file"; and Import model with the question answered Cancel (add the new file to the part) stayed on "Importing ..." with nothing imported. Import model answered OK (replace the part) put the new STL in, but its model kept the image's settings, so the engine read the STL as an image
- Now each of them takes the part as the engine makes it, as the setup's form does since the plaque's fix: an STL's triangles as before, a relief from an image made by the engine from the image and its settings. Fit to part fits the block round the relief (the plaque's: 83.33 x 63.33 with the 2 mm margin); + Add setup adds a setup on the relief; a setup made independent gets its own block fitted round the relief; File in inches makes the relief 25.4 times bigger by its image's sizes (width, height, depth and base; the image file stays as it is), in every setup whose part is that image, as an STL's file made bigger is for every setup that uses it, and Undo and Redo take it back and again; Import model adds the new part to the relief as one STL, or replaces it, the image's settings dropped from the model either way. Projects whose parts are STLs work as before
- Tests: the usereye section "a relief from an image: fit, add setup, inches, import" (`web/tests/usereye/setups.mjs`; on 3490876e its Fit to part, + Add setup, independent and File in inches checks failed, and its import checks never got an answer from the page; on the first version of this fix, f332cf06, the check of File in inches with a second setup on the relief failed: only the first setup's part was made bigger) and a Fit to part check in `e2e.mjs`'s plaque block. Files: `web/project.js`, `web/tree.js`

### Test fix: usereye imports a part only once the app has started (2026-12-28)

- full-51 was red on GitHub's Windows in one place (usereye 3/4, "no mesh given"); the same check passed there in full-52. The section "a turn and a scale while the part is moved" imported the knob as soon as the File menu was on the page, before the app's own start (its example read from the engine) was done; on a slow machine the start came after the import and cleared its part. With the start held 8 s (a scratch change to the test) it fails so on chug, and passes with the wait
- The section waits for the app to be up first, as the other sections that import a part do. The app itself is not changed: a part imported in the seconds before it says "Ready" can still be lost there

### Fix: each part file keeps its own bytes when the first setup's part changes (2026-12-28)

- In a project whose setups have parts of their own (a `.marcam` with the main part and, say, `dome.stl` for setup 2), the page kept the main part's bytes without the file name they belong to and took the name each time from the project: the first mesh model a setup uses. Four edits of the setup that holds the main part moved that name to another setup's file while the bytes stayed the old part's: its part set to another setup's in its form, its Model set to "as setup N" in the Part pane, "no model" in either, or the setup deleted. Then File > Save wrote the old part's bytes as `dome.stl` and left the real dome out (reopened, every setup was on the old part), and once the part files were given the engine again (an Undo or Redo, a part added or scaled, a SCAD or SolidCraft edit) the other setups were placed, planned and written to G-code (Download .nc) on the old part: with an STL main part, silently. The Part line named the old file beside the new part's size
- Now the page keeps the main part's file name with its bytes, and after each edit of the project, when the project's first part file is another one, that file's bytes become the page's part (the old part kept in the page under its own name, so an edit that takes its model out and puts it back loses nothing; a save leaves out files the project no longer names). The engine and Save are given the part files from one place (`partFiles` in `web/project.js`): every file name with its own bytes, the setups' own saved as their STLs as before. Replace model on a setup whose part is not the main one puts the new file beside the main part instead of over it, and names it apart from the other part files (`bracket_2.stl` when another setup has `bracket.stl`), where before a file of the same name took that setup's part's place; a STEP put beside the main part is kept as its STL, under an `.stl` name. Where a file is the page's main part, its bytes are the ones read (the setup form, the stock fit, a setup added, a scale, a SCAD or SolidCraft part's values), never an older copy of the same name. A project already saved wrong is opened as it is
- Tests: `web/tests/project.test.mjs` (the four edits, an STL and an image main part, a model cut and pasted back, a part imported after a setup took another's, Replace model's file names), the usereye section "each part file its own bytes" (`web/tests/usereye/setups.mjs`; on 98a46e92 both setups placed on the first part and the saved `dome.stl` the first part's bytes) and a check in `e2e.mjs`'s "each setup its own part" block. Files: `web/app.js`, `web/project.js`

### Fix: the plaque example opens with its own setup's form, no "not an STL file" (2026-12-27)

- Loading the example "Relief plaque from an image (Carvera vise)" said in red "not an STL file: neither a binary STL ... nor an ASCII one" (the project itself loaded and planned). The setup's form in its details read the part's file as an STL, and the plaque's part is `plaque.png`, a relief the engine makes from an image. The form was not made, and the one open before stayed open under the page, full width, at any window size: after the knob (the example loaded at start), its "Rotary setup" form (Makera Z1 with 4th axis). A change typed in that form was applied to the plaque's setup ("bad mesh file")
- Now a part made from an image is read for the setup's form as the engine makes it (the relief, as in its file, asked of the engine once per image and its settings): the plaque's Vise setup form is in its details, the part's size said (79.33 x 59.33 x 3.00 mm), and a change typed in it applies: before, the change was written (and kept for Undo), then the part's summary (`placeInfo`, after each setup change) read the project's first part file, the image, as an STL and threw: the rest was skipped (the tree and panes not refreshed, the results not marked out of date, nothing planned again) and the status stayed on "Changing the setup...". The summary now takes each setup's own part (a relief's as the engine made it), so a change to an STL setup in a project whose first part is an image applies too. The part's line names the setup's own file beside that size (a project of one part file: as before). Another setup's relief chosen as a setup's part in the form takes its image settings with it. Setups whose parts are STLs open their forms at once, as before, never waiting for a relief
- While a relief is made, the form open before is kept out of sight in the details, never left under the page: shown again if its own setup is clicked again meanwhile, closed if the new form is not made. A form made for a setup clicked away from, or for a project left meanwhile, is not opened. A setup's form is the project's own: one open for a setup of the project before (the plate and the plaque both have a `vise1`) is not shown, or applied, for the setup of the same name in the next. While the next project loads, the form is out of sight (not left under the page to type in), and a change typed just before is not written onto the next project
- Tests: usereye's "the plaque's setup form, a relief from an image" (`web/tests/usereye/setups.mjs`; the races driven with the engine's answer held) and a check in `e2e.mjs`'s plaque block. Files: `web/project.js`, `web/setupdialog.js`, `web/app.js`

### Fix: rotary flowline wraps like blades alike off the axis (2026-12-27)

- On blade sides off the axis (a Y offset) the wrap round a blade's end was asked only at the ends of a channel. A channel's span is widened from one wall's top to the next, and it goes on from one X to the next where that span overlaps the last. A ball's radius past a short blade's end face (X -7 for ends at X -8, on the 0.25 mm grid), whether the ball touches the face turns on the last bit of the part's corners, and the channel's floor there shrank to a sliver or a few, differently for each of a ring of like blades: some of their channels ended there and were wrapped, others went on across to the channel past the ends and were not. Six blades with six shorter ones (channels of 24 and 36 degrees), plus side, offset 6 mm: four short ends kept 0.006 mm, one 0.045 and one 0.106 (80% of its face over 0.02 mm); at offset 4 two kept 0.020 where the others kept 0.006. Eight and eight 22.5 degrees apart, plus side: one end 0.069 mm at offset 4 and another 0.059 at 6, the others 0.011
- Now, off the axis, the wrap is also asked inside a channel that goes on, where its floor grows or shrinks more than twice from one X to the next (as a channel's own span may not), as at a channel that ends there. Every like blade is wrapped: the six and six 0.006 to 0.007 mm at offsets 4 and 6, the eight and eight 0.011 at most, none over 0.02 mm. The passes are as they were: wraps are only added, each short end wrapped once (a floor's jump that reaches the channel's own first or last X is left to the channel's own end, wrapped there already). Over the axis nothing changes
- The edge-wrap matrix before (29047f15) and now (four blades each: thin, thick, an end leaning back, off the axis's plane; the ends that look along +X and along -X; zigzag and one way; each side; offsets 0, 2, 4 and 6: 128 runs) and the ring parts blade by blade (six and six, eight and eight, nine and nine 20 degrees apart; each side; offsets 0, 4 and 6: 18 runs): 140 of the 146 the same to the move, 6 better (the four above, and nine and nine at offset 4, plus side 0.034 to 0.009 mm, minus side 0.082 to 0.009). Those six have more moves, the wraps added and nothing taken away (six and six, plus side, offset 4: 120,626 to 137,056; nine and nine, plus side, offset 4: 234,279 to 267,811). The ball's centre nearer the part than its radius, the simulation's deepest gouge, gouged cells, rapids through the stock and the G-code check's findings the same in every run
- What is left over the whole part (blades and hub, X -15 to -5, points about 0.25 mm apart) on 8 runs of the ring parts off the axis: no point has more left than before (the most, 0.00000 mm); in the six that change, 1,345 to 28,009 points a run have less, up to the 1.0 mm of an end that was not wrapped
- Every project under `examples/` and `tests/fixtures/` and Mar's impeller-13 (83 projects, 170 programs): the same G-code to the byte
- Tests: `tests/rotary/flowline_wrap_y_offset.rs`'s `uneven_channels_wrap_within_their_own` (back to 12% over 0.02 mm, and the six alike: the worst end within 0.01 mm of the best) and `close_pitched_blades_wrap_their_own_ends` (within 0.02 mm, none over 0.02, and the eight alike, where it allowed 0.03 mm more than over the axis), and in both, and in `twenty_degree_pitch_wraps_its_own_ends`, each short end wrapped once (`wraps_per_end`); the first two fail on 29047f15 (not alike), all three on 121c9418, this fix's first version (an end wrapped twice). Files: `crates/marcam-core/src/strategy/rotary_flowline.rs`

### Internal: plan_program split into functions (review item C7, 2026-12-27)

- Internal refactor, no change in output: the planner's per-program loop (`plan_program` in `crates/marcam-core/src/lib.rs`, about 3,000 lines) is split into functions of their own (the setup's checks, the cache key and replay, each strategy's arm, the checks after it), the code moved as it was. Every project's G-code, the plan cache's keys and the planner's warnings and errors are the same (`tests/fast/plan_pins.rs`).

### Fix: rotary deburring writes the same G-code on every system (2026-12-27)

- On `tests/fixtures/studded_bar` in a tour (`order = "tour"`) the command line's program and the web app's were not the same: one began at A 347.334, the other at A 12.666, and went round the bar the other way. Both cut right: the same 288 runs along the edges at the same X, depth and angle, in the same time (6 min 09 s), the holder and the rapids clear in both. The bar is the same either side of its top, the two edges nearest the start are as near as each other, and the last bit of the system's `atan2` picked one (with it alone put off, the command line wrote the web app's program)
- `rotary_deburr.rs` takes `hypot`, `atan2` and `cos` from `det.rs` now (the fix below, for this operation). Of the 182 programs of the examples, the fixtures and Mar's impeller-13 the web app's build writes every one as before, `marcam run` on chug all but this one, and the two now agree on all 182 to the byte; with the system's maths put off by up to two last bits none of them changes. Where it is cleared against the stock earlier operations leave, those with calls to the system's maths can in principle still move the end of a run; not seen in any of them
- Tests: `tests/rotary/order.rs`'s `the_studded_bars_tour_is_the_same_on_every_system` (the program's hash), and `rotary_deburr.rs` and `order.rs` in `det.rs`'s `the_blade_strategies_use_no_platform_maths`

### Fix: rotary flowline and rotary wall finishing write the same G-code on every system (2026-12-27)

- full-49 failed on GitHub's Linux and Windows and passed on chug: `over_the_axis_as_before` pins flowline's G-code by hash. `rotary_flowline.rs` and what it works with took `hypot`, `atan2`, `sin` and the like from the system's own C library, not the engine's (`det.rs`), and their last bits differ from one library to another: where two heights or angles tie, that bit picks another level or point. With chug's `hypot` replaced by the plain square root of the squares, chug wrote the line counts GitHub had. The web app's build has one maths of its own, the same in every browser but not quite `det.rs`'s either: the command line tool, the Python and C libraries, the CAD plugins and the web app could each write another program
- Now all of them come from `det.rs` in `rotary_flowline.rs`, `rotary_wall.rs`, `facing.rs`, `lean.rs`, `field_finish.rs`, `awindow.rs` and `post.rs`, and in what those two operations call in `sim.rs` (`turned_len`) and `lib.rs` (the lead-ins over the bar, the turned descents)
- Proof: with every such function of the system's put off by up to two last bits (a scratch shim), the four pinned programs are the same to the byte; before, all four changed. The new hashes are also what v14.1.0's `rotary_flowline.rs` writes with the same maths: over the axis nothing had changed, as that test says
- The 86 projects that write G-code (85 of the 102 under `examples/` and `tests/fixtures/`, and Mar's impeller-13; the others have no program or do not run on their own, before or now), by `marcam run` on chug before and now: of their 182 programs 175 are the same to the byte, the impeller's among them, and 7 differ only in the sign of a zero (`Y0.000` for `Y-0.000`, 80 lines in all): no move changes. Planned with the web app's build before and now, the same: 175 to the byte, the same 7 by the sign of a zero. Chug's command line and the web app's build now agree to the byte on 181 of the 182 (before, on 178)
- Not covered: rotary deburring. `tests/fixtures/studded_bar`'s is the one program of the 182 that chug's command line and the web app write differently, before and now (its first edge is started at A 347.334 by one and at A 12.666 by the other), and the one the skewed maths still changes. Other operations have such calls, among them rotary pocket, rotary roughing, adaptive finishing, engraving's corners, 3-axis corner reliefs and imported arcs, and the stock they leave is what these two are cleared against. A fix of their own
- Tests: `flowline_wrap_y_offset.rs`'s hashes pinned again, its parts and measure from `det.rs`; `uneven_channels_wrap_within_their_own` failed on Windows, and here too with the engine's maths: at an offset of 6 mm one of the six like blades keeps up to 0.106 mm on its end where the others keep under 0.05, and a last bit in the part's corners decides it. That is the wrap's own unevenness, not this fix's (the old `rotary_flowline.rs` leaves the same on that part); its limit on the share over 0.02 mm is 16% now, not 12% (15% measured; an end not wrapped leaves 1.0 mm). `det.rs`'s `the_blade_strategies_use_no_platform_maths` fails if such a call comes back in the strategies' own files, `awindow.rs` or `post.rs` (not `lib.rs`, which has others)

### Fix: rotary flowline cuts short pieces side by side under one way in (roadmap, found in review item C4, 2026-12-26)

- Where moves are left out for the shank or holder, the piece of path between them gets a way in of its own (up to the safe radius, across, a rapid down, a plunge at the plunge feed). A piece of a single short move got the whole of it: on Mar's impeller-13 with Wrap the blades' end faces, op 4 (the 1 mm ball) had 20 such pieces, 4 a blade at X -1.25, each a 4 mm plunge at F60 for a 0.7 degree move on the hub's floor, the 4 of a blade 0.7 degrees apart. A piece is now short where its cuts together are shorter than a quarter of its plunge and than the ball's radius (`SHORT_SHARE`), and a short piece that starts within a tenth of the ball's radius of where an earlier short piece ends (`MERGE_GAP`, 0.05 mm for the 1 mm ball) is cut on from that one at its feed, with no way in of its own: the 4 of a blade are one piece. Each link and move cut on is tested for the shank and holder on the stock as it is there (a chain whose next piece is not clear stops before it, and that piece keeps its place and its way in). Pieces are cut on only within one stretch between the flowline's comments (pencil passes, edge-wrap levels; a piece that runs on past one, a pass going on into its pencil, keeps its own way in), never from a piece that is only its plunge, and after them the tool goes straight up where the last one ends before the pass goes on (review of the first version: its retract was a rapid slanting round the axis from there, and the stock map had it straight up). The link, a straight feed move 0.05 mm long at most for the 1 mm ball, goes into a surface of radius R no more than about d²/8R (0.0001 mm over the hub). The progress bar moves only in the first round of the moves, not back in the rounds after it. Short pieces are never left out: tried first, leaving them out left 0.63 mm2 more over 0.02 mm (the hub's floor at X -1.25, up to 0.13 mm, and two sites at X -3.6 and -7.2): the plunge is what finishes the part under such a piece
- Mar's impeller-13 (a scratch copy; `marcam run`, and `marcam coverage --spacing 0.25` with the sites after each operation listed by a scratch build and filtered by a script, as for C4): with Wrap the blades' end faces on (op 3), op 4 takes 31 min 19 s for 33 min 13 s, the program 4 h 06 min for 4 h 08 min, 360,316 lines for 360,376; op 4's pieces 105 for 125, those of a single move 5 for 35 (the 20 at X -1.25 are 5 pieces of 4 moves and 3 links; the 5 pairs at X -3.25 and -3.5, the two halves of a pass's turn 0.5 degrees apart, are one each; the 5 at X -6.75 have no short piece beside them and stay as they were). Nothing gouged (deepest 0.0050 mm, as before), no rapid through the stock, no holder or shank collision. What is left: the X-facing faces at X -2 to -1, radius 3 to 6 mm, 8.7% over 0.02 mm after op 4 and 4.7% after op 5, as before; the whole part 379.65 mm2 over after op 4 and 365.15 after op 5, as before (2 sites of 16,083 changed, both less left). Planning op 4 (the shank and holder clearing, the rounds after the first included) takes 10.7 s for 5.2 s, the whole `marcam run` 139 s for 133 s
- **The G-code of existing projects changes where a flowline has such pieces.** Mar's impeller-13 as it is (no option set): op 4 takes 30 min 51 s for 31 min 14 s (the 5 pairs at X -3.25 and -3.5 merged), 350,074 lines for 350,089, the program 4 h 02 min as before, clean by the same checks; with Blade tip lands, op 4 30 min 52 s for 31 min 14 s. Planning op 4's clearing takes 9.6 s for 4.4 s, the whole run 134 s for 128 s. What is left there is as before (the whole part 390.96 mm2 over 0.02 mm after op 4, 365.52 after op 5; 1 site changed, within 0.02 mm). The 82 projects under `examples/` and `tests/fixtures/` plan the same G-code to the byte (none has such pieces)
- Test: `tests/rotary/flowline_reach.rs`'s `short_pieces_side_by_side_share_a_way_in` (two short pieces in a hole beside a wall the shank cannot pass, half a degree apart: one way in, the second cut on from the first; 10 degrees apart: each its own), `after_short_pieces_cut_on_the_tool_goes_straight_up` (the head's pass going up by its own retract: straight up where the pieces cut on end, the stock map the one the moves written cut; failed before with the rapid slanting from A 1.5 to A 0.5) and `a_short_piece_the_shank_cannot_reach_sooner_keeps_its_place` (a ring of stock that a pass between the pieces cuts away: of three the chain is cut short before the third and the round after cuts the second on alone, of two the first round stands) and `a_short_piece_across_the_pencils_start_is_not_cut_on` (a short piece running on past the pencil's comment: its own way in, the comment before its pencil moves; failed before with it cut on). Files: `crates/marcam-core/src/strategy/flowline_reach.rs` (`Merges`, `Reach::merged`)

### Test fix: the browser tests serve the app as :8000 does, and wait for the page after a reload (2026-12-27)

- full-48 on Windows: e2e's page stayed at "Loading engine..." for a minute after a reload, and four checks after it failed. The page's scripts never ran: one script held back gives the same numbers here (left 400, side 180, the view 591). The probable cause, not proven (the job's whole log was not read): the tests served the app with Python's own `http.server`, a new connection for each file and a queue of 5, and a burst past it can be refused on Windows, as `scripts/serve.py` was mended for before. They use `scripts/serve.py` now
- e2e's two reloads took the old page, still there and ready, for the new one: they wait for the new one, and if it does not come, say which files did not load. The app is unchanged
- Files: `web/tests/harness.mjs`, `e2e.mjs`, `stress.mjs`

### Test fix: usereye scrolls to rotary flowline's Passes before it says whether it is shown (2026-12-27)

- full-48 on Linux: "field passes: Passes in rotary flowline's form" failed, every time. The form has grown (blade tip lands, the blades' end faces, the tolerance both ways), and Passes was 27 px above the window when the check looked. It scrolls to it first, as a person does. The app is unchanged
- Files: `web/tests/usereye/finishing.mjs`

### Fix: rotary flowline's edge wrap from the blade's top on every side off the axis (2026-12-27)

- On blade sides with Wrap the blades' edges on (the default) and a side off the axis (any Y offset, typed or worked out, other than 0), the levels round a blade's end started from the wrap tool's height at the channel's edge, turned round the axis by the side's ball angle at the wall's top (v13.2.1, below), and went down to its height at the channel's middle turned the same way. That edge is the middle of where the side's tool meets the blade's two sides, and turned so it is the blade's middle only near the axis: on four blades with a 2 mm ball it fell short of it, towards the channel, by 8 degrees at an offset of 2 mm, 10.5 at 4 mm and 11 at 6 mm, the ball on the blade's shoulder, and the levels started 0.4, 2.2 and 2.6 mm under the tip. Between close-pitched blades, where the ball does not reach the floor, the turned middle stood on a blade's side, and the levels stopped a millimetre or more over where the ball can go round the end. On blades whose middle plane is off the axis the turned edge stood on the blade's side, which goes on past the end, and the end was left out
- Now, on a side off the axis, the origin is walked round towards that side's own blade (down and across the floor while it is low, up while the tool over the axis rises) to the first top, and set at the middle of what is within half a stepover of it (a flat top is a chord across the blade, its corners higher than its middle); back the other way only where it starts high and falls towards the blade. Whether the blade goes on past the end is asked at the walked origin only. The levels go down to the lowest over the channel's own span (its two edges turned the same way), on downhill only towards the blade where that lowest is at the span's end, not its height at the turned middle. Only an origin on the blade's side of that lowest is walked, so the first top is this side's blade's; one at or past it (the turned edge more than half the channel short, on the neighbour's flank) is left as it was before this fix, origin, top and bottom, the end asked there. No part in the review's sweeps reached that (the turned edge at least 5 degrees on the blade's side; a degree or two short between close-pitched blades, 11 degrees on four). The walks are at most 48 degrees. Over the axis (Y 0) nothing changes, with Wrap the blades' end faces off (the channel's edge) or on (its highest within 12 degrees, as before)
- The test part (a hub with four blades ending inside the part, a 2 mm ball, 0.25 mm apart; zigzag and one way, each side, the ends that look along +X and along -X; the most left on the end faces, before (8c3821c6) and now): blades 1.2 mm thick, offset 4 mm 0.085 to 0.008 (8% of them over 0.02 mm, now none), 6 mm 0.092 to 0.008 (13%, now none), 2 mm 0.0012 to 0.0076 (more than before, still under 0.02: the levels now from the blade's top), 0 (worked out) 0.0083 as before; blades 2.4 mm thick: offset 2 0.0051 to 0.0057, 4 0.046 to 0.005, 6 0.38 to 0.008; an end face leaning back 12 degrees: offset 2 0.0008 to 0.0043, 4 0.042 to 0.008, 6 0.22 to 0.005; blades 1 mm thick whose middle plane is 1.5 mm off the axis: from the minus side offset 2 0.040 to 0.008, 4 0.125 to 0.008, 6 0.124 to 0.008; from the plus side, the ends that look along +X, offsets of 4 and 6 mm 1.0 mm (on 69% and 61%, not wrapped) to 0.008, none over 0.02. Eight blades with eight shorter ones between them (22.5 degrees apart), the short ones' ends from 8.5 mm off the axis up (under that the ball does not fit between them, over the axis too): offsets of 4 and 6 mm 1.0 mm left on 78% (the fix's first version, c0233577, as on 8c3821c6) becomes 0.069 mm on 8% (plus side) and 0.011 mm, none over 0.02 (minus side); over the axis 0.009 and 0.065 mm (16%). Nine and nine 0.6 mm thick, 20 degrees apart, from 7.5 mm up: up to 0.094 mm (plus side, offset 6), over the axis 0.042; six and six with the short ones 24 degrees round (channels of 24 and 36 degrees), plus side, from 8.5 mm up: offset 4 0.020, 6 0.080. The ball's centre nearer the part than its radius by under 0.01 mm, or as before where more (0.024 and 0.032 mm on the close-pitched blades at an offset of 2 mm, 0.012 over the axis on the uneven ones), the simulation's deepest gouge 0.002 mm, before and now, no gouged cell, no rapid through the stock; the runs whose G-code the check refuses (a descent faster than the plunge feed in the side's own passes at an offset of 6 mm, off the wrap) the same before and now; one of them, blades 2.4 mm thick, zigzag, minus side, the ends that look along +X, has two such descents instead of one, both in the side's own passes (not the wrap's moves, the nearest a hundred moves away): the second at X -7 over the bare hub, the same pass written with more turns of A before it (the wrap's extra moves; the likely cause, not proven), its points where the surface is torn at the blades' ends up to 0.02 mm different, one descent there 63 mm/min against the plunge feed's 60
- Every project under `examples/` and `tests/fixtures/` (82) and Mar's impeller-13 gives the same G-code to the byte: none has a blade side off the axis whose blade ends inside the part (the impeller's leading edges are within a tool's width of the hub's front, left out unless Wrap the blades' end faces is on)
- Tests: `tests/rotary/flowline_wrap_y_offset.rs`'s `large_offsets_wrap_from_the_blade_tops` (offsets of 4 and 6 mm, each side, round the ends that look along +X, and along -X at 4 mm), `over_the_axis_as_before` (the G-code's hash and line count over the axis, each side, Wrap the blades' end faces off and on, as 8c3821c6 wrote them), `close_pitched_blades_wrap_their_own_ends` (fails on c0233577: 1.0 mm left), `off_plane_blades_wrap_from_the_plus_side` (fails on efcf559a, the fix's second version: 1.0 mm left on 66%), `twenty_degree_pitch_wraps_its_own_ends` and `uneven_channels_wrap_within_their_own`; not in the fast gate, the file about 100 s. Files: `crates/marcam-core/src/strategy/rotary_flowline.rs`

### Added: the tolerance both ways on rotary parallel and rotary flowline (two_sided_tolerance; review item C5, 2026-12-26)

- Added: `rotary_parallel` and `rotary_flowline` have a new field, **Two-sided tolerance** (`two_sided_tolerance`, off by default). A straight feed move between two points on the surface was split only where the surface rises more than `tolerance` above it (a gouge); where the surface falls away under it (the tip's path convex there: round a flat, across a groove, a coarse `sample_deg` or `sample_mm`) the move stood off the part and left up to its whole chord error. On, such a move is also split there, the new point on the surface, until it is within `tolerance` either way: in `rotary_finish::refine` (rotary parallel, the flowline over the axis) and the flowline's `Side::feed` (blade sides; with `follow_walls` the points `Facing::follow` adds between two turned poses go on the surface either way). Only where both ends of the move are on the surface (a lead-in or a stretch held clear of a wall is not brought down), and not a move shorter than four tolerances (`Chord::SHORTEST`): at a blade's end face the tip's height is torn, every half of a move off again, and split to the depth limit op_impeller's flowline went from 13,465 moves to 210,291. On picked faces a move is split, or a point put, down onto the part only where the ball there rests on the picks alone: picked lands either side of an unpicked groove 0.6 mm wide (2 degrees between points at radius 20, a 2 mm ball) had a ring's move over the groove brought 0.048 mm down into it, where nothing is picked (Mar: never overmachine into what is not picked), and no longer. Left one-sided with the option: the edge wrap's levels (each at one height round a blade's end; with `follow_walls` its in-between points went down off it), the flowline's low links over what is not picked, rotary roughing and rotary wall finishing, which use the same `refine`. The stepover links between blade-side passes and the fillet pencil keep it (clean, within the tolerance, a few more moves)
- Mar's impeller-13 (a scratch copy, the option on its rotary parallel and both flowlines): 350,089 lines become 366,193; the program 4 h 02 min becomes 4 h 05 min (op 2 27 min 58 s to 28 min 02 s, op 3 57 min 24 s to 59 min 40 s, op 6 31 min 14 s to 31 min 15 s); planning 129 s to 138 s by `marcam run` (81 s to 89 s planned alone). `marcam coverage --spacing 0.25`: over 0.02 mm 365.5 mm2 becomes 362.5, the median left 0.0031 mm becomes 0.0018, the scallop's p95 0.079 becomes 0.076. The feed moves' standoff over the part between two points on it (upright moves, by a scratch measure): op 6 (1 mm ball over the axis) 13.1% of its path more than 0.01 mm off becomes 0.3% (mean 0.017 to 0.006 mm); op 3's upright moves (both sides, most of it turned) 2.1% becomes 0.0%; op 2 none either way. Gouge 0.0050 mm both, no rapid through the stock, no holder or shank collision (near misses 1,420 and 1,441), the G-code verified
- op_impeller's flowline (`tests/fixtures/op_tests`): 43,283 lines become 54,373, the operation 15 min 03 s becomes 21 min 29 s (many short moves where the surface is torn at the blades' end faces), the path more than 0.01 mm off 3.7% becomes 2.6%, over 0.02 mm 319.5 mm2 becomes 318.4; the knob's two rotary parallels one line more, the same material left; op_sculpt's rotary finishes are in no output. All clean
- The G-code of every project that does not set the field is the same to the byte (82 projects under `examples/` and `tests/fixtures/` and Mar's impeller), and the field is not written in a project while it is off. On the page: a new checkbox, **Two-sided tolerance**, in the form of rotary parallel and rotary flowline (from the registry, unticked); nothing else changes
- Tests: `tests/rotary/two_sided_tolerance.rs` (rings round a square bar, lines across a groove, a flowline over the axis and on blade sides across it: each unset more than 0.015 mm off, on within the tolerance; op_impeller not split without end; unset is off; not down into an unpicked groove between picks, rotary parallel, the flowline over the axis and on blade sides (the walls faced and not); the edge wrap's levels with `follow_walls` the same as unset; the links between blade-side passes and the fillet pencil clean, and less off the part than unset); in the app, the e2e suite's 8st9 and usereye's "two-sided tolerance round a square bar" (`web/tests/square_bar.mjs`). Files: `crates/marcam-core/src/strategy/rotary_finish.rs`, `rotary_flowline.rs`, `rotary_rough.rs`, `rotary_wall.rs`, `job.rs`, `ops.rs`, `crates/marcam-core/src/lib.rs`

### Test: usereye split into views with a shared harness (review item B3, 2026-12-26)

- `web/tests/usereye.mjs` (18,523 lines) is now the entry point alone (62 lines): the same command line (`--url`, `--only`, `--fast`, `--dark`, `--light`, `MARCAM_USEREYE_SHARD`, `MARCAM_USEREYE_SECTIONS`, `MARCAM_USEREYE_AFTER`) and the same output to the last line. The harness (the browser, the options and shards, `SECTION_S`, `IN_FAST`, `want`, `check`, `shot` and the helpers) is `web/tests/usereye/common.mjs`; the sections are in 21 views under `web/tests/usereye/` (`core.mjs`, the core path, then one file per area), run in the order they always ran. The code was moved, not rewritten: the sections' lines are the same but for `testsDir` for the old file's own folder and `nextStep()` for the three screenshots numbered by hand, and a failure's stack names the views' files too
- Proof: the 219 `want(...)` headings in the same order; the moved lines rebuilt give the old ones exactly (but for `testsDir` and `nextStep()`); on 9cff3ebd and its split, the full run (to the .scad sections, then the rest on the split) and `--fast`, their report lines the same but for times; on fa239fad, `--fast` on the split and the sections changed since ("scrub fields", "the wheel over plain number boxes") with `--only` before and after. Docs: [testing.md](docs/testing.md#user-eye-checks)

### Fix: the wheel no longer changes a plain number box that is clicked into (2026-12-26)

- (Mar: "yes stop it") A number box that is not a scrub field (a setup's origin, the setup dialog's turns and offsets, the simulation's cell sizes, the feeds tables, the finish test's sizes) was stepped by the browser at each turn of the wheel over it once it was clicked into: 0.25 became 0.24, an origin of 0.5 became -0.5, and the pane did not scroll. The wheel now scrolls the pane there and the value, the focus and the caret stay. Typing, the arrow keys and the box's own arrows work as before; scrub fields too
- Test: usereye's "the wheel over plain number boxes". Files: `web/scrub.js` (`onBoxWheel`: one handler for every such box, the ones drawn later too)

### Fix: a variable's field stays marked red while what is typed in it cannot be taken (2026-12-26)

- "abc" typed for an OpenSCAD part's number is marked red and nothing is run. When the panel was drawn again meanwhile (the render of the variable before it landing, a toolpath planned) the field kept the text and lost the mark, so a value the part was not made with looked taken. The mark now stays with the text
- Test: `web/tests/scad_eye.mjs`, a value half typed as a render lands. Files: `web/tree.js`

### Fix: the panel no longer jumps up a row and back while a changed part's features are looked for (2026-12-26)

- On a 3-axis or indexed setup, an OpenSCAD variable changed (or any other change of the part) emptied the tree's **Detected:** line until the new part's holes and pockets were found, 0.5 to 1.5 s: all below it went up a row and came back, so a click on a variable just then landed on the one above it, and what was typed went there. The line now stays, greyed and not to be pressed, until the new one is known (a new part whose line takes more rows, or fewer, still moves what is below it, once). Also in v13.0.0. It is what `scad_eye` found now and then on a busy machine ("abc" typed in `margin` for `wall`; full-16 and full-18 on Windows, a 2 typed in `count_x` for `count_y`)
- Test: `web/tests/scad_eye.mjs`, the place of a variable's field on every frame through a render. Files: `web/tree.js`

### Fix: scrolling a pane slowly no longer changes the number under the pointer (2026-12-26)

- A number field took the wheel once it had been under the pointer for 0.3 s, also when it was there only because the pane was being scrolled. With the pane at its end, or scrolled a little at a time, a turn 0.3 s or more after the one before could change the number a step, and the project took it (a feed of 300 became 280 in four slow turns); so did one turn over a field that was scrolled away and back under a still pointer. The pointer now has to be moved onto the field and rest there. After a scroll, move it a little (3 px) and it counts again. Resting on a field and turning the wheel is as before (a hand shaking less than 3 px no longer interrupts it), and so is a field that has the focus. docs/architecture.md.

### Fix: the wheel turned in passing over a number field no longer changes it when the page is busy as the pointer arrives (2026-12-26)

- The wheel changes a number only once the pointer has rested on its field for 0.3 s; before that it scrolls the pane. That rest was timed by when the page got to each event, so a page busy between the pointer arriving and the wheel (a plan landing, say) took it for a rest: the number moved a step, and the project took it (a feed of 300 became 290 with the page busy for 0.6 s). It now has to be 0.3 s both by when the pointer and the wheel moved and by when the page got to them. In the app since number fields could be dragged (2026-12-09), on every system; found by two usereye checks that failed first on Windows in full-47. Two new checks keep the page busy on purpose. A field that has the focus still takes the wheel at once.

### Added: rotary flowline wraps the blades' end faces (review item C4, 2026-12-26)

- Added: rotary flowline has a new field for blade sides with Wrap the blade edges on, **Wrap the blades' end faces** (`wrap_end_faces`, off by default). Off is as it was: a blade end with less than two ball radii and a sample (`sample_mm`) of the part past it is taken for the part's own end and not wrapped, and the wrap's tool turns to face the nearest face at each point (with Face the walls). On: such an end is wrapped too, each level only where every point of it has the tip in the X range, over the part's own length and with the part under it, from the blade's own top at its end (its highest on its middle plane round where the wrap starts: before, the levels started at the tool's height there, which with a Y offset typed is off the blade's middle plane, and over an end face that leans back is under its tip; not from further back along X, where a blade whose tip rises away from its end is higher than the end and no level would reach round it), and the tool stays upright over the axis all the way round (turned to the nearest face it swung from one face of a thin, leaning blade's end to the other: 2 h 08 min for that operation on Mar's impeller, 1 h 02 min upright). The blade is found as the wrap finds it since the fix for a typed Y offset (below); this option needs no search of its own
- Mar's impeller-13 (its leading edges 1.5 to 2 mm behind the hub's front, the 2 mm ball's flowline, op 3, with a 2 mm offset; `marcam coverage --spacing 0.25` on a scratch copy, the sites after that operation listed by a scratch build and filtered by a script; measured on the final code, over cut_direction and the fix for slivers of stock below): no leading edge was wrapped. The X-facing faces at X -2 to -1, radius 3 to 6 mm (17.3 mm2), after that operation: 70.7% with more than 0.02 mm left (median 0.078, p95 0.322 mm) becomes 8.7% (median 0.002, p95 0.063, max 0.166 mm), what is left being at the blades' roots where the ball does not fit; those faces from radius 3.6 mm up (14.6 mm2): 66.5% (max 0.221 mm) becomes 0.0% (max 0.016 mm). Over the whole part after it 502.2 mm2 over tolerance becomes 490.8. Nothing gouged (deepest 0.005 mm by the gouge check, as before), no rapid through the stock, no holder or shank collision, the G-code verified. Op 3 takes 1 h 01 min for 57 min 24 s; the program 4 h 08 min for 4 h 02 min, 360,376 lines for 350,089. Op 4 (the 1 mm ball's flowline after it) takes 33 min 13 s for 31 min 14 s: it gains 20 pieces of a single move each (4 a blade, at X -1.25, beside the leading edges), each with its own full way in (a retract, a rapid over, a rapid down to Z 6.58, a 4 mm plunge at F60, a 0.7 degree move, a retract again). The shank check left those moves out before (635 moves left out becomes 615): op 3 now clears the stock beside the end faces, and they pass. Op 4's other ways in are the same, their rapids stopping a little lower (Z 6.83 becomes 6.79). (Roadmap: such tiny pieces dropped or merged.) With Blade tip lands too: the lands 0.0% and these faces 8.7%, the whole part 480.8 mm2 over, op 3 1 h 05 min, op 4 33 min 13 s, the program 4 h 12 min, 371,519 lines, clean by the same checks. (As first written, the levels from the tool's height where the wrap starts, before the fix for slivers of stock: these faces 8.3%, op 3 1 h 02 min, the program 4 h 07 min alone and 4 h 10 min with Blade tip lands)
- On the test part (a hub with four blades 1.2 mm thick, their ends square across the axis, a 2 mm ball 0.25 mm apart): blades ending 1.5 mm behind the part's front keep 0.47 mm on 71% of their end faces (offset worked out) or up to 1 mm on 91% (offset 2 mm); on, 0.008 mm at the most either way. Blades ending 8 mm before the part does are wrapped with it off or on (0.0012 mm at the most with a 2 mm offset, 0.008 with it worked out)
- The G-code of every project that does not set the field is the same to the byte (82 projects under `examples/` and `tests/fixtures/` and Mar's impeller), and the field is not written in a project while it is off. A boolean: the form shows it from the registry, nothing on the page changes
- Also on the test part: an end face leaning back 20 degrees with a 2 mm offset, measured up to 0.1 mm under its tip (unset 45% of it keeps up to 1 mm; on 0.007 mm at the most; with the levels from the tool's height where the wrap starts, as first written, 15% kept up to 0.27 mm, the band under the tip), the chuck's end (blades starting 1.5 mm in front of the part's back end: as at the front, no tip behind the part), even on the surface (`pass_spacing: on_surface`), one way (`cut_direction: one_way`: every level clockwise round the end, 100 of them, the faces finished), and blades running past the hub's front with nothing under them there (no level goes down where nothing is under the tool)
- Tests: `tests/rotary/flowline_wrap_end_faces.rs` (not in the fast gate; under 2 min); in the app, the e2e suite's 8st8 and usereye's "flowline tip lands and end faces" (`web/tests/blade_ends.mjs`'s part: Wrap the blades' end faces ticked by its label, planned again by itself, clean, passes round the blades' front ends in the G-code). Files: `crates/marcam-core/src/strategy/rotary_flowline.rs`, `job.rs`, `ops.rs`

### Added: rotary flowline on blade sides goes on over the blades' tip lands (review item C4, 2026-12-26)

- Added: rotary flowline has a new field for blade sides, **Blade tip lands** (`tip_lands`, off by default). Off is as it was: a side's passes start at the middle of the wall's top as its tool, off the axis in Y, sees it (halfway between the two channels' edges round the axis), which is not the land's middle with a typed Y offset or on a tall or leaning blade, so a strip of the land on top of each blade, or all of it, kept what the roughing left. On, the passes go on over the land: with both sides each side's passes start at the middle of the land's highest stretch and half a stepover past it (the two sides' first passes overlap; no less than 0.1 mm), with one side at the land's far edge. The land is the top of the wall, from its highest point either way as far as the tip's line is no steeper than 45 degrees (`Side::land_top`)
- Mar's impeller (2 mm ball, both sides, Y offset 2 mm, 0.25 mm stepover; `marcam coverage --spacing 0.25` on a scratch copy, the sites after that operation listed by a scratch build and filtered by a script: the lands taken as the outward faces above radius 5.5 mm in front of X -8.5, 23.6 mm2): 37.8% of the lands had more than 0.02 mm left (p95 0.073, max 0.096 mm); with `tip_lands` 0.0% (p95 0.004, max 0.006 mm). Over the whole part after that operation 502.2 mm2 over tolerance becomes 491.7. Nothing gouged (deepest 0.005 mm by the gouge check, as before), no rapid through the stock, no holder or shank collision, the G-code verified; the operation takes 1 h 01 min for 57 min 24 s (the program 4 h 06 min for 4 h 02 min), 361,254 lines for 350,089; measured again on the final code (over cut_direction and the fix for slivers of stock below, 2026-12-26), each the same: op 3 1 h 01 min for 57 min 24 s, the program 4 h 06 min for 4 h 02 min, 361,254 lines for 350,089, the lands 37.8% to 0.0% over 0.02 mm, the whole part 502.2 to 491.7 mm2 over
- The test part (a hub with four blades 1.2 mm thick, flat on top, upright and leaning 10 degrees either way, a 2 mm ball 0.25 mm apart): with a 2 mm offset typed and both sides no pass came over the lands (every point keeps the 1 mm the measure is capped at), on 0.007 mm at the most; one side 0.05 and 0.26 mm on 18% and 45% of the lands, on 0.008 mm
- The G-code of every project that does not set the field is the same to the byte (82 projects under `examples/` and `tests/fixtures/` and Mar's impeller), and the field is not written in a project while it is off. A boolean: the form shows it from the registry, nothing on the page changes
- Also on the test part even on the surface (`pass_spacing: on_surface`) and with each blade's land and sides picked: unset no pass over the lands with the 2 mm offset, on 0.007 mm at the most
- Tests: `tests/rotary/flowline_tip_lands.rs` (not in the fast gate; about 40 s); in the app, the e2e suite's 8st8 and usereye's "flowline tip lands and end faces" (`web/tests/blade_ends.mjs`'s part: Blade tip lands ticked by its label, planned again by itself, clean, passes over the lands in the G-code). Files: `crates/marcam-core/src/strategy/rotary_flowline.rs`, `job.rs`, `ops.rs`

### Added: a warning before saving a .nc with a rapid through the stock (Mar, 2026-12-26: "Warn, but allow the download")

- Download .nc (the button and File > Download .nc) and an NC export's write (its ⤓ in the tree, Write and Save as... in its details) now ask first when the simulation of the results shown found a rapid through the stock in what is saved: a dialog in the app's own look ("Rapids through the stock") names each operation with its number of rapids through the stock, with Continue (saves it exactly as before) and Cancel (saves nothing; focused, and Escape is Cancel). Only rapids through the stock ask; with none, nothing is asked. An export counts only its own operations' rapids, as the simulation of the whole programs found them
- When an export's file is chosen anew (its first write, or Save as..., where the browser lets the page choose it), the question comes before the file chooser, with the results shown even while they update: Chrome empties the chosen file as its chooser closes, so Cancel after it would have left an empty file. Continue opens the chooser. A file chosen before, or a download, is asked about once the toolpaths are current
- Before the simulation of the results lands nothing is asked, as before: Download .nc waits for the toolpaths to update (not for the simulation) and saves; the simulation of results before an edit is dropped with them, never used
- The plan's `toolpath.ops` entries (WASM `plan_and_post`) carry each operation's first move in its program and its tool changes (`move`, `tool_changes`), so a rapid the simulation finds (by move) is said by its operation, also with operations hidden from the simulation
- Tests: `tests/fixtures/rapid_into_stock.marcam.toml` has two NC exports (groove_only, clean_only). The e2e suite's 8st7 and usereye's "a download with a rapid into the stock" (the dialog's words and Cancel's focus, Cancel and Escape save nothing, Continue saves the file, the exports' ⤓, a clean pocket saved with nothing asked; e2e also File > Download .nc, Download pressed as Replan all starts, and an export's file chosen anew: asked before its chooser, also with an update pending). Files: `web/app.js` (`rapidsOf`, `confirmRapids`), `web/exports.js`, `web/tree.js`, `crates/marcam-wasm/src/lib.rs`

### Fix: a block's simulation names its rapids through the stock by move (2026-12-26)

- On a 3-axis setup (box stock) the CPU simulation in the app (`simulate`, `simulate_xyz` in `crates/marcam-wasm/src/lib.rs`) gave the number of rapids through the stock but not which moves: the warnings and errors bar's "N rapid(s) through the stock" (a list of the moves, each a link into the playback) and the status line's count never showed them there, and the summary's line alone said it. It now gives `rapid_moves` and `graze_moves` (the first 200 of each) as the 4th axis's simulation does
- A rapid straight down into a block does not reach the simulation: the plan already stops such a descent 0.5 mm over the stock and feeds the rest of the way, with its warning ("rapid descent(s) would have come down into the stock"). A rapid across the block below its top does: that is what the test uses
- Tests: `cargo test -p marcam-wasm --lib a_block_simulation_names_its_rapids_through_the_stock` (a custom toolpath fed down to Z-3 in a block, then a G0 across: 1 rapid through the stock with its move; it failed before, `rapid_moves` missing). Files: `crates/marcam-wasm/src/lib.rs`

### Fix: the status line counts the rapids into the stock (2026-12-26)

- With a rapid through the stock found by the simulation, the warnings and errors bar showed "N rapid(s) through the stock" in red, but the status line still said "Updated 1 program(s) in 3.9 s, 0 issue(s); ...". Once the simulation finds them, the status line's count now takes them in (the plan's own issues plus each rapid through the stock, as the bar lists them; a GPU simulation's once they are confirmed in 3D), while it still shows that plan's line. Nothing else on the screen changes
- Tests: `tests/fixtures/rapid_into_stock.marcam.toml` (new: two custom toolpaths on a bar, one coming down into it at rapid). The e2e suite's 8st6 and usereye's "a rapid into the stock counted": "1 issue(s)" with the bar's "1 rapid(s) through the stock"; a clean pocket simulated still "0 issue(s)". Files: `web/app.js` (`statusRapids`)

### Fix: the gouge check no longer reads a ball touching a blade's end face as cutting into it (2026-12-26)

- The gouge check of turned poses (the tool off the axis: rotary flowline on blade sides, wall finishing that follows the walls) dropped the tool straight down at each pose and read how far it was under that height. A ball exactly one radius off a face square to it (a blade's end face) only touches the face, but straight down it stands on the face's top, so a pass's end that comes round the end's edge and runs on down the face read as a gouge: op_impeller's flowline with both sides 0.19 mm into the part by fraction and 0.25 mm on the surface (X -1.00, A 42.5), and 2.5 mm on a test hub with the X range past the blades' ends. The poses' exact distance to the part's triangles is the ball's radius, and the simulated stock (ultra) and `marcam left3d --faces` find nothing: the passes did not cut the part, the check was wrong.
- A pose below the drop-cutter's height now reads the smaller of that and the distance sideways (along the bar or across it) to where the tool clears the part, as the check of the cuts over the axis has since 2026-12-12. A pose moved 0.05 mm into the face reads 0.05 mm.
- The check only: no toolpath or G-code changes. `marcam run` on op_impeller's flowline with both sides now says 0.0001 mm, by fraction and on the surface.
- The sideways search stops at the deepest reading so far: a pose that clears within it cannot be deeper. Without that, poses rubbing a wall by a few hundredths each walked the search (op_impeller's flowline with every pose 0.08 mm into the blades: 68 s to check, now 3.0 s; as made 1.8 s); the readings are the same.
- Tests: `tests/rotary/flowline_end_face_touch.rs` (it failed before: 0.19 mm; and a timing guard, `poses_rubbing_the_blades_are_checked_about_as_fast`), and `flowline_pass_spacing.rs`'s `a_level_channel_keeps_its_passes_past_the_blades_ends` now holds the check under 0.01 mm. Files: `crates/marcam-core/src/lib.rs`

### Added: rotary flowline, every pass cut the same way (review item C3, 2026-12-26)

- Added: rotary flowline has a new field, **Cut direction** (`cut_direction`). `zigzag` (the default, shown as Zigzag) is as it was: each pass the other way from the one before it, linked to it on the surface at the channel's end, so a blade side's wall is on the tool's right on every other pass and on its left on the rest. `one_way` (One way) cuts every pass the same way, the wall on the tool's right on every pass: every pass climbs against a blade's wall (the spindle clockwise), while over the floor half of each side it cuts mostly conventional; the floor passes are not reordered: the A+ sides' passes go towards -X and the A- sides' towards +X; over the axis every pass towards -X, the side the passes step to on its right. After each pass the tool goes up to the safe radius, back over the next pass's start, down by rapid to the lead-in over the stock as cut so far and in at the plunge feed (the pencil pass by its own lead-in); the fillet pencil pass goes the same way, and every level round a blade's end goes clockwise seen down the tool, the blade on its right. Also with picked faces (`passes: angle`), and with `pass_spacing: on_surface` (review item C2): there a pass may be cut in stretches, where the channel narrows; one way each stretch goes the pass's way, the first come into from the safe radius and the next gone on to along the surface where it starts within four stepovers ahead (as on_surface does), else from the safe radius again; the passes are the same as zigzag's. With `passes` `morph` or `geodesic` the field changes nothing
- The passes are the same ones, so the surface is the same; the time is not. Mar's impeller, the 2 mm ball's flowline on both blade sides (0.25 mm stepover, after roughing): scallop p95 0.0810 mm, 11.9% of what it cut over 0.02 mm, 3.5% uncut, nothing gouged, both ways; 57 min 24 s zigzag, 1 h 17 min one way (the program's rapids 10 min 20 s and 28 min 15 s), 223 fewer lines of G-code. On stock that was not roughed every way in is fed from the stock's surface: the twisted blades' flowline alone (`tests/fixtures/twisted_blades/lean_before_after.marcam`, 0.4 mm stepover, 236 passes) goes from 20 min 35 s to 46 min 12 s. Over the axis each pass is come into by rapid down to the lead-in over the stock as cut so far, not fed from the safe radius: `tests/fixtures/op_tests/op_impeller.marcam`'s flowline (the 2 mm ball from wall top to wall top, after roughing) 15 min 03 s zigzag, 15 min 24 s one way (31 min 13 s fed from the safe radius); the twisted blades' bar not roughed, 0.4 mm stepover: between the walls 3 min 40 s and 11 min 18 s (13 min 55 s), from wall top to wall top 24 min 58 s and 37 min 56 s (45 min 48 s), between the walls with a 1 mm ball's rest finish after it 6 min 55 s and 16 min 29 s (20 min 15 s)
- The G-code of every project that does not set the field is the same to the byte (169 programs of 82 projects: the examples, the test fixtures and Mar's impeller, against the commit before, with the same exit codes), and the field is not written in a project while it is `zigzag`. The form shows the field from the registry; its two values have their words in `web/tree.js` (`CHOICE_TEXT`), the only change to the page
- Where nothing keeps a rapid out of the stock as cut so far (the clearing is skipped: a bar over 66.7 m long, which `marcam run` refuses as longer than the rotary axis but still plans), one way's rapids down to each pass stop the lead-in over the bar as it came and the tool feeds in from there; before, they went down to the lead-in over the finished surface, through the bar (the twisted blades on a 70 m bar: 178 rapids through it over the axis, 178 on blade sides; none now). Zigzag is unchanged there. A block can't take a rotary flowline at all
- Tests: `tests/rotary/flowline_cut_direction.rs` (not in the fast gate; about 80 s): every pass's way along X, the wall on the tool's right by the part's own triangles, the links at the safe radius with no rapid through the stock, with the pencil pass and the passes round the ends (also with a typed Y offset), on picked faces, over the axis, with `pass_spacing: on_surface` on twisted blades (each side, both, picked, everything on), on a bar too long for the clearing, and unset the same moves as before. The e2e suite's 8st5 (the field in the form, One way another program, Zigzag again the first) and usereye's "cut direction on twisted blades". Files: `crates/marcam-core/src/strategy/rotary_flowline.rs`, `lib.rs`, `job.rs`, `ops.rs`, `web/tree.js`, `web/tests/e2e.mjs`

### Docs: the README pictures retaken where the app looks different now (2026-12-26)

- With *Only the selected operation's toolpath* on and the playback closed the view now draws the selected operation's toolpath alone (v12.4.3): `app-3axis.png`, `facing-handles.png`, `flowline-blade-sides.png` and `range-handles.png` showed every operation's. Material left's colour bar has a Resolution slider (v12.3.0): `impeller-3d-stock.png` showed the bar without it. Retaken with `scripts/media.mjs` (software GL, as before); the other pictures still match and are unchanged. `matleft-overcut.png` (GPU only, `--exact`) also shows the bar without the slider and is still to be retaken when the GPU has about 1 GB free

### Fix: rotary flowline's way in no longer rapids through slivers of stock narrower than the stock grid's cells (2026-12-26)

- The step that keeps the shank clear and makes the ways in (`strategy/flowline_reach.rs`) tests a rapid down on the holder and shank check's stock grid, 0.3 mm along X by 2 degrees, whose cells are cut where the tool covers their centre. Stock narrower than a cell between two cuts read as cut: a sliver between the cuts or plunge holes of earlier passes, or the skin an earlier operation left at the bar's front face (the fix before this one kept only the skin the flowline itself leaves there). A way in beside it came down by rapid with the ball's side through it. marcam's own checks passed; an independent check of the G-code found them: on twisted blades (sector, both sides, angles 20 to 200) 1 of 61 rapids down went 0.22 mm into uncut stock with the default zigzag, and over the axis cutting one way (C3's cut direction, not on main) 29 of 180 went 0.12 mm into it
- A rapid down that the grid finds clear is now tested again on a patch of stock just round it, 0.05 mm a cell, made from the bar as it came and the cuts near it: the operations before and the flowline's own so far. Where it would go into stock there the tool comes down by rapid to the next clear height (or just over the stock found) and from there at the plunge feed. Both cases above now have no rapid into stock
- Programs change only where a way in came down beside such stock: of the 82 projects under examples/ and tests/fixtures/ and Mar's impeller-13, three change, each a few ways in coming down by rapid less far and feeding the rest: impeller-13 (10 ways in, op 4 rotary flowline 31 min 05 s to 31 min 14 s, the whole program still 4 h 02 min), `leaning_fins/coverage_before_after` (57 ways in, 33 min 17 s to 34 min 18 s) and `twisted_blades/field_passes_before_after` (4 ways in, 9 min 49 s to 9 min 55 s). Planning impeller-13 takes about as long (140.5 s before, 144.6 s after, three runs each)
- Tests: `tests/rotary/flowline_reach.rs`, `a_rapid_down_between_the_cuts_of_passes_before_stays_over_the_sliver_between_them` (a sliver 0.09 mm wide between two slots 12 degrees apart: the pass between them comes down over it, not through it; it failed before) and `a_rapid_down_beside_the_skin_an_earlier_operation_left_stays_over_it` (the skin at the front face left by an operation before: no rapid below the bar's top there; before, the same case failed). Docs: architecture.md, testing.md. Files: `crates/marcam-core/src/strategy/flowline_slivers.rs` (new), `flowline_reach.rs` (`Before`), `lib.rs` (`check_stock`)

### Fix: rotary flowline's edge wrap finds the blade with a typed Y offset (2026-12-25)

- On blade sides with Wrap the blade edges on (the default), the levels round a blade's end are cut with the tool over the axis, but the blade was looked for at the channel's edge in A as that side's tool, off the axis in Y, has it under it. With a typed Y offset of a ball's diameter or more (2 mm and up with a 2 mm ball) that A is beside the blade for the tool over the axis: the blade's top there was taken for the floor and no level was cut, so blades ending inside the part were not wrapped at all. The channel's edge and middle are now turned to where that side's ball had its centre round the axis (`atan(y / (z + r))` past the A it is under, as the sides' shared middle already does), so the tool over the axis stands where the side's tool stood, on the blade. Any side off the axis (an offset typed or worked out) is turned so; with the tool over the axis (Y 0) nothing changes. Found by review item C4; an end with less than two ball radii and a sample of the part past it is still left out, as before
- The test part (a hub with four blades 1.2 mm thick ending 8 mm inside the part, a 2 mm ball, 0.25 mm apart, offset 2 mm): the blades' end faces kept up to 1.0 mm on 91% of them (no wrap level); now 0.0012 mm at the most (offset 3: 0.0036 mm; offsets 4 and 6 mm: up to about 0.09 mm on 6 to 14% of them, against 1.0 mm before). `marcam coverage --spacing 0.25` on it (flowline alone, and after a rotary roughing leaving 0.2 mm): no edge-wrap passes before, 946 mm of them now; the faces along X with more than 0.02 mm left 142.6 to 122.1 mm2 (roughed: 137.9 to 121.6), the rest the same; no gouge in the simulation (fine) either way (`marcam run`'s gouge check names the same point at X -7.00 before and after, 1.22 mm and roughed 0.90 mm, the side passes' drop check by the blade's end), no rapid through the stock, the holder and shank clear, each wrap in from the safe height and out to it. The operation takes 29 min 18 s for 16 min 08 s (the four ends' levels turned to face the walls, at the feeds the engagement allows)
- Every project under `examples/` and `tests/fixtures/` and Mar's impeller (its leading edges within a tool's width of the hub's front, left out by the rule above) gives the same G-code to the byte
- Tests: `tests/rotary/flowline_wrap_y_offset.rs` (not in the fast gate; about 7 s). Files: `crates/marcam-core/src/strategy/rotary_flowline.rs`

### Added: rotary flowline, passes even on the surface (review item C2, 2026-12-24)

- Added: rotary flowline on blade sides has a new field, **Pass spacing** (`pass_spacing`). `by_fraction` (the default) is as it was: as many passes as the longest way down a wall and over the floor needs, every one of them at every X, each at its share of the way there. Where that way is shorter the passes are closer together, and across a blade that runs askew of X they are closer than the stepover as well. `on_surface` keeps each pass the stepover from the one before it (the ball's centre, square to the pass), from the wall's top: the passes that do not fit where the channel narrows stop there and start again where it widens, the last one that fits halfway between its neighbours (no nearer than half a stepover); with both sides the second side's passes go up to the first side's last pass, which is not cut twice; a stretch that cuts only what was cut already is left out. On the faces as a whole a stretch that starts within four stepovers along X of where the last ended is joined to it along the surface, else the tool lifts; the pencil pass after them starts at the channel's nearer end and is gone to the same way, along the surface from within four stepovers along X, else by a lift (with picked faces a stretch, or the pencil pass, that does not start where the tool is is gone to by a lift). A channel as wide at every X keeps its passes to its ends, past the blades' ends too (the X range running on past them). Also with picked faces (`passes: angle`); over the axis (no blade sides) the field changes nothing
- It makes fewer passes, at the stepover asked for: the scallop is the stepover's, where by fraction it was finer than asked wherever the passes were closer. On the `twisted_blades` fixture's flowline (`tests/fixtures/twisted_blades/lean_before_after.marcam`, op 1 alone, a 2 mm ball 0.4 mm apart; `marcam coverage`): its regular passes' spacing p5/p50/p95 0.356/0.382/0.395 mm by fraction, 0.374/0.399/0.401 on the surface (all passes, the pencil pass with them: 0.161/0.381/0.395 and 0.185/0.396/0.401); uncut 212.8 and 213.0 mm2, over tolerance 339.3 and 338.5 mm2; 46,513 and 40,697 lines, 20 min 35 s and 17 min 00 s. Its blades are as high at one end as at the other, so the two differ little; on the test's own part (blades from 10 to 6.5 mm radius, turned 30 degrees end to end, the passes alone) by fraction is 0.151/0.183/0.231 mm for a 0.25 mm stepover and on the surface 0.221/0.250/0.258
- With both sides the second side counts on the first side's last pass, in the floor's middle, having been cut. Where the shank check leaves moves of it out (the flutes too short for the channel, said in the plan's warning), the second side does not cut it in their place, and a strip up to two stepovers wide stays there, where by fraction each side cuts its own last pass: set `by_fraction` for a channel deeper than the flutes
- The pencil pass along the feet and the passes round the blades' ends lie beside the passes at any distance, as before: with them on, `marcam coverage`'s p5 over all passes stays low whichever spacing is chosen: its "regular passes" line is the one to read the spacing off
- Without the field every plan is what it was: the G-code of every example and fixture and of Mar's impeller (102 project and job files, the 181 programs they write) is byte for byte that of the commit before
- The form shows the field from the registry, its two values under their own words: **Even by fraction** and **Even on the surface** (`CHOICE_TEXT` in `web/tree.js`; the project still holds `by_fraction` and `on_surface`). Nothing else on the page changed
- Tests: `tests/rotary/flowline_pass_spacing.rs` (the spacing p5 to p95 within 1.3 times on the surface, fewer passes where the blades are low, both sides with the pencil and the edge passes, picked faces, unset is by fraction and not written; each plan verified, gouge-checked and simulated; level blades with the X range past their ends keep their passes to the channel's ends; on `tests/fixtures/op_tests/op_impeller.stl`, both sides, the pencil pass is not fed to from further than four stepovers along X). Not in the fast gate. The user-eye check's section "flowline pass spacing" (the field found in the form by its label, Even by fraction at first and the program as it was, Even on the surface planned again into another program, clean, and back). The e2e suite's 8st4 (the twisted-blade part's flowline on both sides: Pass spacing in the form with its two labels, Even by fraction at first and not in the project; Even on the surface plans another program, Even by fraction again the first one, line for line). Docs: README, architecture.md, testing.md, roadmap.md. Files: `crates/marcam-core/src/strategy/rotary_flowline.rs` (`surface_layout`, `surface_meet`), `job.rs` (`PassSpacing`), `ops.rs`, `web/tree.js`, `web/tests/usereye.mjs`, `web/tests/e2e.mjs`

### Added: `marcam coverage`, how well the finished surface matches the part (review item C1, 2026-12-24)

- Added: `marcam coverage <project>` reports, at a site every 0.5 mm of the part's surface (`--spacing`), the material left (max, p95, median, mean, and the area with more than `--tolerance`, default 0.02 mm), the scallop between passes, the area left uncut (over 0.1 mm), the area a ball of the finishing tool cannot fit into (`--ball`) and the area the stock never covered. It gives them for the whole part, by the way the faces look (4th axis: floor, wall sides, faces along X; vise: top, walls, under) and for each operation: the surface it was the last to cut, what was left after it on its picked faces (or the part), and for a ball tool the spacing between neighbouring passes (ball centres), with the length of path cut again by another pass: one line for its regular passes, one each for rotary flowline's fillet pencil passes and edge-wrap levels where it has them (each kind measured among its own passes), and one for all passes together (`pass_spacing.regular`, `.pencil`, `.edge_wrap`, `.all` in `--json`). Plain text, or `--json`; the first setup, or `--setup`'s. Each operation is headed by its number in the plan and its id and name in the project (`id`, `name` in `--json`), given only where the setup plans the same operations, type and tool, as the report has; otherwise the report says why they are not named (`unnamed` in `--json`)
- What it does not measure: gouges. A site whose stock is cut down to the part or below it reads 0 left, and the report gives no depth below the part and no gouged area; it says so on a line of its own (`notes` in `--json`) and points to the gouge checks, `marcam run` and `marcam simulate` (and `marcam left3d --faces`). A depth read along the site's normal is wrong where a tool's flank took a thin layer off the face beside it: within tolerance, 0.01 mm into a wall, it read the wall's whole height (12 mm on `tests/fixtures/thin_walls`), so it is left out rather than given wrong. There is no `--gouge` flag, and no `gouge`, `max_gouge` or `worst_gouge` in `--json`. A mean of the material left over sites that read `>=0.500` is a lower bound and printed `>=` (`mean_is_lower_bound` in `--json`). It refuses, before planning and with the reason, a part that is not a closed solid (an image relief, `examples/plaque`, or a tube open at both ends: it would be measured inside out; open edges are those one facet uses and no other covers, and cracks, T-junctions and fins set on a hub are let by), a part whose facets do not all face the same way (over 5% of it turned against the rest; said as such), more than 2 million sites (a `--spacing` too fine; it names the finest that fits), more than 4e8 scallop rays (a `--step` too fine) and a spacing, window or step that is not a number over 0 (`--spacing inf`). What the open-mesh check let by is said in the report: open edges taken for cracks and T-junctions, and open edges lying on another facet, which includes a one-sided sheet resting on a closed body (a heightfield bump on a block's top: the block's top under it is measured as the part's). On a mesh too large for it (over 20 million grid cells) the check is not done and the report says "open-mesh check: not done (mesh too large for the check)" and that the part is measured as if closed; a long slanted cylinder of 4,097 facets is checked in about 0.3 s (20 s and 3 GB before).
- It measures on what was already there, with no simulation of its own: the exact stock (`exact::Scene`, Material left's), Surface finish's scallop and uncut test, `left3d`'s distance to the part. It is a new command only: it writes no file, changes no toolpath and no other command's output (but the usage text, which lists it), exits 0 whatever it finds, and is not in the app. The G-code of every example is byte for byte what it was. The pencil and edge-wrap moves are told from the others by a list the toolpath now carries (`passes`: which of an operation's moves are which), written by rotary flowline; the moves themselves are unchanged, and the list is kept out of the toolpath's JSON (`marcam toolpath` and the app's engine write what they did)
- For the API: `coverage::report`, `report_scene`, `report_scene_kinds`, `check`, `check_notes`, `name_ops`, `pass_spacing`, `Report`, `Cover`, `OpCover`, `PassSpacing`; `Toolpath::passes`, `toolpath::PassSpan`, `PassKind`, `pass_kinds`. How to read it, with the plate and knob examples' numbers: docs/testing.md, "Coverage report". Tests: `coverage.rs`'s own, the fast binary's `coverage_meshes.rs` (every example and fixture mesh, and Mar's local projects' where they are, is one it measures) and `cli.rs`'s `coverage_reports_the_plate_examples_dome`, `coverage_refuses_an_open_mesh_and_too_fine_a_spacing` and `coverage_leaves_gouges_to_the_gouge_checks`, all in the fast gate, and `flowline_sides.rs`'s `the_pencil_and_wrap_moves_are_told_apart`. Files: `crates/marcam-core/src/coverage.rs`, `crates/marcam-core/src/toolpath.rs`, `crates/marcam-core/src/strategy/flowline_reach.rs`, `crates/marcam-core/src/strategy/rotary_flowline.rs`, `crates/marcam-core/src/lib.rs`, `crates/marcam-cli/src/lib.rs`, `crates/marcam-core/tests/fast/coverage_meshes.rs`

### Docs: the stable version's HTTPS server is on (2026-12-25)

- `marcam-server-8444` runs on chug since v13.0.0 went to `:8001`: <https://chug.home:8444/web/> serves the stable checkout, and it can be installed from there as an app of its own. docs/release.md and docs/roadmap.md said it was still to be started.

### Tests: GitHub's STEP import job builds SolidCraft less optimised for its tests (2026-12-25)

- The job took 70 min in full-44 and 82 in full-45, with a limit of 90. Until full-30 it read a build cache saved on main and took 7 to 8. That cache was gone a week after the full runs moved to tags (GitHub gives a tag's cache to that tag only), so from full-31 it built everything from nothing, about 20 min, and SolidCraft's design crates (from full-37) more than doubled the packages. `scripts/check-step.sh` now builds the crates from outside this repository at `opt-level` 1, without debug information, for `cargo test -p marcam-step`; marcam's own stay at 3. On 4 of chug's CPUs that build takes 616 s instead of 994 s, and the same tests 29 s instead of 24 s. The browser's modules are built as before. The full run's jobs no longer save caches on a tag, where no other run could read them; one run by hand on main saves them for every tag after it.

### Fix: Material left's CPU hand-off no longer leaves its workers idle half the time (2026-12-25)

- Since the GPU's rounds go on while the workers cast the last rays (the fix below), each answer waited about 21 ms for the page's main thread before that worker was sent its next 6 rays, and a turn took about 0.5 s longer to settle than before it. The rays now go out 12 at a time, with the next 12 already queued in each worker: on an impeller of 148,000 pieces (RTX 3080 Ti, a turn of 0.2 rad) the settle is 4.2 s, was 4.7 s (6.4 s with the hand-off off). After an orbit the settle is as it was, and the picture still never waits for the workers. A cast given up has its queued rays dropped in the workers before they begin, and the mesh's work goes ahead of them. Off as before with `?cputail=0`

### Fix: rotary flowline's way in no longer rapids through the skin of stock at the bar's front face (2026-12-25)

- A rotary flowline pass that ends a ball's radius and a little short of the bar's front (a channel that runs out with the part, the part with the bar) leaves a skin of stock at the front face: 0.12 mm thick on Mar's impeller finished on a bar not roughed. The step that keeps the shank clear and makes the ways in (`strategy/flowline_reach.rs`) tests a rapid down on the holder and shank check's stock grid, cells 0.3 mm along X that are cut where the tool covers their centre and hold nothing where their centre is past the bar's end: it read that skin as cut, and a way in beside it came down by rapid (to 6 mm over the start) with the ball's side through it. The finer check after the plan found it ("RAPIDS THROUGH THE STOCK: 5", one a blade, at the re-entry of the fillet pencil pass at the channel's +X end) and `marcam run` exited 1
- The stock at each end face of the bar is now kept apart from the grid (a row 0.06 mm thick, started as the grid has the bar's last row there and cut by the same moves, so only by a tool that comes within 0.03 mm of the face), and a rapid down is tested against it as against the stock: where it would go into it, the tool comes down by rapid to just over it and from there at the plunge feed. Programs whose rapids stay clear of the end faces are unchanged
- Tests: `tests/rotary/flowline_reach.rs`, `a_rapid_down_beside_the_bars_front_stays_over_the_skin_left_there` (passes 1.15 mm short of the front, then one a ball's radius from it: no rapid below the bar's top there, the pass cut; it failed before). Docs: architecture.md, testing.md. Files: `crates/marcam-core/src/strategy/flowline_reach.rs` (`Skins`), `finish_links.rs`

### Test fix: usereye's path colour checks no longer start with the simulated stock left on (2026-12-25)

- Three checks of "the view's paths and setups" (each operation's path in its own colour) failed in the full runs and passed when run again alone. It was not a wait: the section before it, "the cut piece carried on", turns Simulated stock on in planning and turned it off at its end with the playback still open. Planning and the playback have each kept their own toggles since 2026-12-11, so it stayed on in planning, and the opaque stock round the holes and the bore hid their paths. That section now closes the playback first and checks that the stock is off in planning. The colour checks ask for the same as before; the app is unchanged.

### Test fix: the GPU tests watch both llm-servers, and one that can't be read is never taken for idle (2026-12-25)

- chug's GPUs are shared with two llm-servers now, a router on the RTX 3080 Ti and Basalt on the RTX 5080, and the one address set for the tests had stopped answering. They then ran without waiting, and a frame budget broken while a model generated would have been a failure. `MARCAM_LLM_URL` and `~/.config/marcam/llm-url` take several servers, each with its GPU (`http://host:8082 gpu=0`); only the one on the test's GPU is waited for and counts. A router is asked for its loaded models only and never made to load one. A server that can't be read is said, and a broken budget in that run is not judged (exit 87), as beside a busy one; anything else that goes wrong in it is still a failure. One address alone works as before. The 1 GB of free GPU memory asked for is unchanged. The app is unchanged. docs/testing.md, "GPU and WebGL".
### Fix: the FreeCAD macro lists only the operations it can plan (2026-12-25)

- The macro asks for an operation and a folder, nothing else, but its list also had Custom toolpath, Import NC and Trace. The first two need a program and Trace needs edges to follow, so picking one always ended in an error ("a custom toolpath with no G-code (or moves)", "trace: pick the edges to follow"). They are left out of the list; a script can still plan them, giving `plan` that input. The other 26 it lists were each planned on the knob with all defaults. docs/adapters/freecad.md.

### Fix: the SolidCraft plugin no longer offers Import NC (2026-12-25)

- The plugin offers every operation it can make from a SolidCraft body. Import NC, added in v12.1.0, came into its list by itself, though its G-code is a file of its own: picking it without giving a program ended in "a custom toolpath with no G-code (or moves)". It is left out, as a custom toolpath already was. Found by the full run on d163bad2 (`every_entry_matches_the_cli`). Only the plugin changes; the web app and the command line are as they were. docs/adapters/solidcraft.md.

### Fix: Material left's picture never waits for the CPU hand-off (2026-12-25)

- Since v12.4.0 the GPU's rounds stood still while the engine's workers cast the last rays, up to 3 s. When the mesh was being made at the same time in short jobs (after an orbit, most of all in the first minute of a page), the cast's chunks queued between them on every worker, the 3 s ran out, and the picture came 2.7 to 3 s later than with the hand-off off (measured: 7.7 s against 5.0 s on Mar's impeller, RTX 3080 Ti; the review thread saw 8.1 to 8.5 s against 5.3 s on the RTX 5080). The GPU's rounds now go on while the workers cast; their answers are written when they come, for the rays still stopped, and are dropped if the picture is whole first. A slow or failed hand-off costs nothing. docs/gpu.md; `post_orbit_frames.mjs --orbits 3` measures it.
### Test fix: usereye's "a custom toolpath" runs its Python fixture with python3 off Windows (2026-12-25)

- The section makes its .nc with a small Python script and ran it as `python` (or `$PYTHON`). chug has only `python3`, as most Linux systems do, so the section failed there with "spawnSync python ENOENT" in the full run of 0099c037. It now runs `python3` off Windows, as the test harness already does for its web server; `$PYTHON` still names another. The app is unchanged

### Test fix: scad_eye waits for a half typed value's mark, not 0.9 s (2026-12-25)

- "A half typed value: marked, nothing run, the part as it was" typed `abc` into a variable's field and read the field 0.9 s later. The app reads a field 400 ms after the last key; measured on chug, the mark came 0.49 s after the last key on a quiet machine and 0.6 to 2.3 s after it with every thread busy (six runs; the page stalled for 1 to 4.7 s at a time), so on a busy machine the fixed wait could end before the mark: the check failed twice in the full run of 0099c037 and passed four times alone. It now waits for the mark (15 s at most), then 0.6 s more, and asserts what it did, the field marked and the part as it was, and also that OpenSCAD's line is quiet (no render begun); a failure now says which of the three it was, what the field holds and where the typing went (one of six runs of the new check under that load still failed, the field unmarked, for a reason not yet known). The app is unchanged

### Test fix: usereye's "operations paused" and "a copy plans nothing" open the app as it is again (2026-12-25)

- These two sections open the app without the tests' knob that plans a new operation at once (`testNewOpsRun`). They took it out of the address by cutting the word and its `?`; since the installable app (2026-12-24) the address has a second word, `testNoSW`, and the cut left `/web/&testNoSW=1`, a page that is not there: both sections failed with "timed out waiting for the app" in the full suite (the fast gate and `--only` runs of other sections do not reach them). The address is now made by `appAsIs`, which takes out that one word and keeps the rest. The app is unchanged

### Test fix: e2e's "Only and the selection" in the view looks at the selected operation's own program (2026-12-24)

- The check added with v12.4.3 (Only the selected with the playback closed) selected the knob's op2 and counted the view's lines kept, but the view without a playback draws one program, its tab, and the knob's first program (the radial profile) holds op1 only: with op2 selected and Only on, all 21680 of its cuts are folded and none kept, which is right. The check read that as a failure (`in the view -21682`). It now asks both: on the first program everything folds and nothing is kept; on op2's own program (the knurl) op2's 14400 cuts are kept and op3's 242 folded; with Only off again every line is back; then the first tab again. Test only; the app is unchanged (checked on `:8000`, v12.4.11, with the knob: the same numbers)

### Fix: a full circle written with its centre only is read, not skipped (2026-12-24)

- A custom toolpath's (or an imported `.nc`'s) arc with its centre and no end, `G2 I-20` or `G3 J5 F300` with no X, Y or Z word, is a full circle back to where it starts on a controller (RS274/NGC, LinuxCNC, Fanuc). The reader took a line with no axis word for no motion and left it out with no warning: `G0 X0 Y0 Z1`, `G1 Z-1 F100`, `G2 I10` was read to 2 steps, the circle not planned, simulated, checked or posted (posted verbatim it was written, unchecked)
- It is now read as the circle written with its end, step for step (that program: 160 steps, 158 of them the circle of 10 mm radius about X10 Y0): in G17 by I J, in G18 by I K and in G19 by J K, G2 and G3, on the lines after a G2 or G3 that give a centre only, in G91 and in inches, and on the 4th axis in X and Z. The circles count against the arcs' steps as the others do
- An arc with `R` and no X, Y or Z word was left out the same way. No full circle can be written by its radius and controllers refuse the line, so it is still not read, and now said: `line N: G2 with R and no X, Y or Z: a full circle is written with its centre (I J K), not its radius: not read`. The tool stays where it is and the rest of the program is read
- Two such circles can't be read, and each now stops the program with an error that names its line (the operation is not planned or posted until the line is put right, as for an arc written with its end). Before, both were silently skipped: no step, no warning, no error. A circle before the position is known: `G2 I10 F100` as a program's first move is `line 1: G2 with its centre and no X, Y or Z (a full circle) before X is known`. A circle with no centre word in the active plane: `G2 K5 F100` in G17 is `line 2: G2 with K and no I or J in G17: a full circle's centre is written in the arc's plane`. With a centre word in the plane beside one out of it (`G2 I5 K5` in G17) the circle is read and the other word not looked at, as with the end written. On the 4th axis a full circle in G17 or G19 leaves Y 0 and is refused as the one written with its end is (`the arc goes to Y5, off the 4th axis: ...`); in G18 it is read. Both refusals are one function, `gcode_in.rs`'s `centre_only_circle_refused`, whose comment says the policy and the other choice (a warning, the line left out and the rest read)
- Nothing else changes: an arc with an axis word is read to exactly the same steps, and a line with no axis word and no I, J, K or R (a `G2` alone, an `F` or `S` line), or with them under G0 or G1 or a dwell, is no motion as before. Tests: `gcode_in`'s `an_arc_with_only_its_centre_is_a_full_circle`, `a_full_circle_before_the_position_is_known_is_an_error_with_its_line`, `a_full_circle_with_no_centre_word_in_its_plane_is_an_error_with_its_line`, `an_r_arc_with_no_end_is_said`, `a_line_with_no_axis_and_no_centre_is_no_motion`

### Fix: on the 4th axis an arc that leaves Y 0 is refused, not planned as something else (2026-12-24)

- A custom toolpath (or an imported `.nc`) on the 4th axis moves in X, Z (the radius) and A, the tool on Y 0: a line to another Y is an error with its line. An arc in G17 (X Y) or G19 (Y Z) was only looked at where it ends. `G0 X0 Y0 Z15` then `G17 G2 X10 Y0 I5 J0`, a half circle that goes to Y 5 on the machine, was read without a word, and then planned, simulated and checked with its Y left out: a straight line along the bar
- Such an arc is now an error like the line to that Y, found on the circle itself (an arc so small it is one step too): `line 2: the arc goes to Y5, off the 4th axis: a custom toolpath on it moves in X, Z (the radius) and A only`. The program is not planned until it is put right, as with every error of the reader; write the arcs of a 4th-axis program in G18, the X Z plane
- An arc that stays on Y 0 (0.000001 mm from it at most, as for a line), every G18 arc and every arc on a vise are read to exactly the same steps as before. Test: `gcode_in`'s `the_4th_axis_refuses_an_arc_that_swings_off_y_0`

### Fix: a project file holds what it unpacked to, not what its entries claim (2026-12-24)

- Reading a zip entry (a `.marcam`, a 3MF, a `.tools`, a `.f3d`) reserves memory on the word of the entry's header, 16 MiB at most, and that stayed reserved after an entry that unpacked to less. A made-up `.marcam` of 11,863 bytes, 120 entries of 64 bytes each saying 16 MiB, opened without an error and held 1,920 MiB
- What was reserved and not filled is now given back as each entry is read, so that file holds 120 times 64 bytes. An honest file reads to the same bytes as before
- Tests: `reader_fuzz.rs`'s `a_bundle_holds_what_it_unpacked_not_what_it_reserved` (found by the fuzzing of 2026-12-24, not run until now), `archive`'s `an_entry_holds_what_it_unpacked_not_what_its_header_says`

### Fix: a short program of huge arcs does not take all the memory (2026-12-24)

- A custom toolpath's (or an imported `.nc`'s) arcs are read as short lines, 0.002 mm from the circle at most. A full circle of a very large radius is 6,284 of them, from a line of 14 bytes: a made-up program of 400 such lines (5.6 KiB) became 2,513,601 steps, 384 MiB for one reading; 1 MiB of them would have asked for 26 GiB
- Arcs of more than 1 m radius (no machine turns a circle of them; the short ones a CAM writes are a few steps each) may now become 200,000 steps in one program, and 4 more for each byte of it (`gcode_in::ARC_STEPS`, `ARC_STEPS_PER_BYTE`, `ARC_ORDINARY_RADIUS`). The other arcs are counted apart and may become 2,000,000 steps, and 8 more for each byte (`ARC_STEPS_ORDINARY`, `ARC_STEPS_ORDINARY_PER_BYTE`): above what real programs come to (5,000 turns of helical boring at 30 mm radius, written in 13 bytes a turn, are 1,365,000 steps; a pocket of 8,000 full circles up to 200 mm radius, 308 KiB, is 3,764,440). A made-up file of 64 KiB is read to 3 million steps (273 MiB) at most, where it was 29 million (2.6 GiB). The arc that would pass its bound ends the reading at its line, as a G code that is not read does, with one warning: `line N: the program's arcs of more than 1000 mm radius are more than 222436 steps of lines (200000, and 4 for each byte of the program): the program is not read from this line on (not simulated or checked)`
- Every arc under its bound is read to exactly the same steps as before (a full circle of 10 mm radius is 158), so no custom toolpath or imported program that was read before changes. Tests: `reader_fuzz.rs`'s `gcode_arcs_are_bounded` (found by the fuzzing of 2026-12-24, not run until now), `gcode_in`'s `the_steps_of_a_programs_arcs_are_bounded` (both bounds, each cut at a whole arc and said once; 2,000 full circles of 10 mm and 5,000 helical turns of 30 mm are read whole)

### Fix: part files nested thousands deep are an error, not a crash (2026-12-24)

- Several part files given to the engine together (a project whose setups have their own parts: the `MARCAM-MESHES` bundle the page writes) may have such a bundle as their first file. Reading the mesh went one call deeper for each level, so a made-up file of about 150 KiB, nested 10,000 deep, overflowed the stack: the program ended at once (in the browser, the engine), with no error to show
- The mesh is now found without a call a level, and at most 4 levels down (`mesh::MAX_BUNDLE_DEPTH`; the app writes one level, plain files). Deeper is an error: `part files given together, nested more than 4 deep`
- Bundles as the app writes them read exactly as before. Test: `reader_fuzz.rs`'s `part_files_nested_deep_are_an_error` (found by the fuzzing of 2026-12-24, not run until now: it ended the test process)

### Fix: a 3MF whose components multiply is an error, not all the memory there is (2026-12-24)

- A 3MF's objects can hold other objects (components), and those others again. Only the depth was limited (32), not what they multiply to: a file of 451 bytes, each of 22 assemblies holding two of the one below, was read to 4,194,304 triangles (288 MiB); 32 levels would have asked for 4 billion triangles (309 GiB), which ends the program or the browser tab
- What the build comes to is now counted through the components before any triangle is made. A 3MF that repeats its objects is read up to 1,000,000 triangles, or 256 times the triangles written in the file when that is more (a part of 50,000 triangles placed 200 times, 10 million triangles from a file of 400 KiB, is read); its build may place 4,000,000 objects (assemblies with no triangles multiply too). Over that it is an error that says the numbers: `3MF: its components repeat the 1 triangles in the file to 4194304: more than the 1000000 (or 256 times those in the file) read from one 3MF`
- A 3MF that places each object once is never over the bound, whatever its size, and an assembly within it reads to the same triangles as before. For the API: `mesh::MAX_3MF_TRIANGLES`, `MAX_3MF_REPEAT`, `MAX_3MF_PLACED`. Tests: `reader_fuzz.rs`'s `a_3mf_of_nested_assemblies_is_bounded` (found by the fuzzing of 2026-12-24, not run until now), `mesh.rs`'s `a_3mf_of_one_part_many_times_is_read` (5,000 triangles placed 256 times are read, 257 times are an error)

### Fix: a probe feature's handles are one of the view's groups (2026-12-24)

- The handles of a probe feature in the 3D view (2026-12-19) were added to the scene beside the view's groups, as the range and parting handles once were (2026-12-11). Nothing on the screen was wrong, but the full suite's viewer monkey counts anything drawn outside the groups: seed 3, whose first action adds a probe feature, failed with "objects drawn outside the view groups" from that action on. The handles are a view group now (`probeHandles`), as the stock's are (`stockHandles`). No change to what is drawn. `viewmonkey --seeds 1,2,3,4 --actions 50` is the check

### Test fix: "every operation type takes picks" leaves Import NC out, as a custom toolpath (2026-12-24)

- Import NC (a whole .nc program, nothing picked: docs/custom-toolpaths.md) was added to the types but not to the exclusions of `web/tests/e2e.mjs`'s "every operation type takes picks" check and of `pickables.rs`'s same check, so both listed `import_nc` as a type without picking. Both now leave out a custom toolpath, Import NC, Outline and a probe feature. Test only; no engine change.

### Test: the post round trip, every bundled machine profile (2026-12-24)

- New `crates/marcam-core/tests/post_roundtrip.rs` (fast gate, about 8 s): each program of the examples and small fixtures is posted for every bundled machine profile and read back with `gcode_in::read`; every point read lies within 0.001 mm of the planned path of its operation, and every planned feed end point is reached, in order (arcs the post made of runs of moves within their fit tolerance). Also with a probe zero at A 120. The `linuxcnc-4axis` profile's G93 is asserted to stop the reader (`unread_from`, G93 named) and is read again with G93 as G94; operations with Y off the axis are left out, said in the test's output. No change to the engine or to any NC output.

### Fix: Only the selected operation's toolpath works with the playback closed (Mar, 2026-12-24)

- With an operation selected in the tree and its faces there to pick, the view draws the toolpaths itself (the playback's scene steps aside), and those lines ignored the *Only the selected operation's toolpath* toggle (O): every toolpath stayed drawn until the playback was opened. The toggle now hides the other operations' cuts there too, as it does in the playback. View only: nothing is planned again, and nothing else on the screen changes. Checked by usereye's "only the selected, the playback closed" and e2e's "the viewer's toggles".

### Fix: a rotary rapid after a stop or a tool change rises to the safe radius, never back down (2026-12-24)

- A rotary rapid across (X, no radius) right after a stop (`M600`/`M0`) or a tool change went first to the radius the program was last at, which may be a cut radius: `M600`, `G0 Z3.000`, `G0 X-20.000 Y0.000 A10.000` rapided back down to the cut and across there (with the new tool after a change). It now rises to the safe radius first (or stays at the radius it was at when that is larger). Tests: `crates/marcam-core/tests/post_unknown_r.rs`; the goldens and all 168 programs of the examples and fixture projects are byte for byte the same

### Fix: a 3-axis rapid after a stop or a tool change rises to the safe height, never back down (2026-12-24)

- A 3-axis rapid across (X or Y, no Z) right after a stop (`M600`/`M0`) or a tool change went first to the Z the program was last at, which may be a cut depth: `M600`, `G0 Z-1.000`, `G0 X30.000 Y5.000` rapided back down into the part (with the new tool after a change) and across at that depth. It now rises to the safe height first (or stays at the height it was at when that is higher). Tests: `crates/marcam-core/tests/post_unknown_z3.rs`; marcam's own operations retract before every tool change and stop, so their programs do not change

### Feature: Material left's last rays are finished on the CPU by default (Mar, 2026-12-24)

- Mar, after trying the test build: "you can merge and deploy this." The hand-off of the few rays the GPU is still resuming after a turn to the engine's workers (added behind a flag in v10.4.x) is now on by default: Mar's impeller settles in 4.0 to 4.6 s after a turn instead of 6.1 to 6.5 s (RTX 3080 Ti); the picture is the GPU's own to 0.16 um. After a live orbit, while the mesh is using the workers, nothing is handed over and the settle is as before. `?cputail=0` in the page's address turns it off (as does `__marcam.exactCpuTail = false`). On a computer with fewer than 8 threads (under 4 workers) it stays off: not measured there. The picture waits 3 s at most for the CPU (it was 15 s behind the flag); then the GPU's rounds go on. docs/gpu.md.

### Feature: Material left has a Resolution slider (Mar, 2026-12-18; shipped 2026-12-24)

- Mar: "would a resolution slider for the material left view help speed it up?" A Resolution slider in Material left's colour bar, 20 to 100% (the share of the view's pixels along a side that are cast; the picture is shown stretched to the view). The default is 100%: every pixel, exact, as before. Lower settles a turn quicker (Mar's impeller on the RTX 5080: 3.5 s at 100%, 2.9 s at 75%, 2.4 s at 50%, 1.3 s at 35%), but the picture is blocky and a leftover or gouge narrower than a pixel can be missed. Only with Material left on, in planning; the playback and the plain stock keep every pixel. Remembered with the view's toggles. Below 100%, turning Material left off recasts the plain stock at full size first (seconds on a heavy part). docs/gpu.md; `web/tests/matleft_res.mjs` measures it, usereye checks the slider.

### Fix: the CPU hand-off no longer delays the picture after a live orbit (flag only, 2026-12-24)

- With the flag on (`__marcam.exactCpuTail`, still off by default), a hand-off made while the workers were busy with the mesh waited seconds for the CPU (impeller: settle after an orbit 11 to 13 s against 7.5 to 8 s with the flag off; now 8 to 8.7 s). No hand-off is made while a mesh job has held a worker for over 250 ms (it is tried again in the next round); one that was made gives up when no worker has answered its first chunk in 400 ms (the GPU rounds go on), and a chunk held by a busy worker is cast again by a free one after 150 ms. Nothing changes with the flag off.

### Fix: a custom toolpath is not read past a G code marcam does not support (2026-12-24)

- After a G code it does not read (inverse time `G93`, a canned cycle `G81`..`G89`, `G53`, `G28`, absolute arc centres `G90.1`, any other) the reader skipped that one line and read the lines after it as plain moves: a cycle's next holes as rapids or cuts, inverse-time F words as mm/min, moves after `G53`/`G28` from the wrong place. That was simulated and checked as if it were what the machine would do
- The program is now read up to that line only, with one warning: `line N: G93 not supported: the program is not read from this line on (not simulated or checked)`. It shows where the program's warnings already show (the custom toolpath's line list, the program's notes, `read.warnings` from the CLI and MCP). A program with no feed move before that line is an error that names the line
- `G91.1` (arc centres from the arc's start, as they are read anyway) is now accepted without a warning, so a program with it in its first line is still read
- For the API: `gcode_in::Program` has a new field `unread_from` (the line, or none). Tests: `gcode_in`'s `nothing_is_read_after_a_code_that_is_not_supported`, `tests/custom.rs`

### Fix: 3-axis moves after a tool change or a stop never start from wherever the machine was (2026-12-24)

- A 3-axis rapid across (X or Y, no Z) right after a tool change was written as it stood: a sideways rapid at whatever height the length probe left the tool. It is now written after a Z (the height the program was at, or the safe height when it has none yet), as the rotary rapid already was
- A 3-axis feed move right after a stop (`M600`/`M0`, where the operator may jog) or a tool change fed from that unknown place; it is now written after a move up to the safe height, across to where the move starts, and back down. A feed move that was the program's very first motion was dropped; it now comes down on its end from the safe height
- marcam's own operations write a height and a place after each tool change, so their programs do not change (the goldens, and all 28 programs of the examples and fixture projects, are byte for byte the same); this guards custom and plugin toolpaths. Test `crates/marcam-core/tests/post_unknown_z3.rs`

### Fix: a machine with its own axis words gets no X-Z arcs, and the unwind in its own letters (2026-12-24)

- On a machine profile whose axes are not plain X Y Z A (an axis reversed or named otherwise), a rotary finish or parallel with `arc_fit` still wrote its runs as G18 arcs, with I and K unsigned and G2/G3 not mirrored: with X reversed, `G18 G3 X-8.000 W10.000 I4.000 K0.000`, a different circle from the one planned. Those runs are now written as straight moves there, as the X-Y arcs and the drilling cycles already were
- The unwind at the end of a program wound past a turn wrote a literal `G0 Z...` and `G92 A0`; it now uses the machine's letters and signs
- The bundled profiles (all plain X Y Z A) post exactly as before. Test `crates/marcam-core/tests/post_axis_map_arcs.rs`

### Fix: a program on a probe-feature zero starts from that zero's A, and a hole indexed there is written from it (2026-12-24)

- With a work zero on a probe feature (`a_origin`, say 120 degrees) a program whose first rapid names no A (rotary roughing) was written `G0 X.. Y0.000 A0.000` and its first cut then `G1 X.. Z8.000 A-119.906`: A turned by the whole origin while the tool fed down into the stock. A toolpath starts at the setup's A 0, which is the origin less from the probed zero: the post now starts there (`G0 .. A-120.000`)
- The Y offset's poses (`offset_poses`, rotary parallel and adaptive finishing) are worked out before the A zero is applied, not after, so their start is the setup's A 0 too; a program on a probed zero always writes A on its first moves, also one of poses that all stand at the origin's own angle
- `probe_feature.rs` checks the bar's second hole (poses at A 90 in the setup) is written at A -30 throughout: before the pose fix it was rapided to A -30 and then cut at A 90. Its `G92 A0` check now reads the start's re-zero only: the program's end turns A back to the probed zero (`G0 A-0.000`) and writes `G92 A0` there, which moves nothing, as at the end of every program that ends off A 0
- `a_zero_pose.rs` plans rotary roughing and then a flowline on blade sides, a wall finish, an adaptive finish and a parallel finish with a Y offset on a setup zeroed on a probe feature at A 120, 5 mm along the bar: every line is the same move as without the zero, X 5 mm and A 120 degrees less, and no feed move turns A more than the planner's 45 degrees. Both files are in the fast suite now. Without a probed zero nothing changes

### Fix: a probe-feature zero no longer turns A by the whole origin at feed on pose moves (2026-12-24)

- With a work zero on a probe feature (`a_origin`, say 120 degrees) the post wrote A from that zero for rotary rapids and cuts, but a pose move (rotary wall, flowline, adaptive finish) was written from the machine's A: after rotary moves the next pose turned A by the whole origin in one feed move (`G1 X6 Z10 A-30 F100`, then `G1 X7 Y0 Z10 A90 F362`)
- `shift_a_zero` now turns each pose's tip and tool direction about X by the origin, so its solved A is the origin less, as a cut's; the tip lands where it did. Without an origin nothing changes
- Test `crates/marcam-core/tests/a_zero_pose.rs` fails before the fix and passes after. Simulation and the gouge checks read the toolpath as planned (before the post shifts it), so they need no change

### Fix: three.js is part of the app, so the 3D view works with no internet (2026-12-24)

- From the code review of 2026-12-24 (A9). The page loaded three.js 0.160.0 from cdn.jsdelivr.net: on a machine with no way out to it (a workshop PC, a blocked network, the CDN down) there was no 3D view, and the page ran whatever that server sent, unchecked. The same three files are now in the checkout (`web/vendor/three-0.160.0/`: `build/three.module.js` and the Orbit and Transform controls, 1.3 MB, MIT, with their licence; byte for byte the npm package's, docs/THIRD-PARTY.md) and the page's import map points at them. The page now asks no server but its own for anything. They are in the installed app's shell, so an offline start has the 3D view even on a first visit. Nothing looks different.

### Fix: the app's server no longer serves `.git` or the rest of the checkout (2026-12-24)

- From the code review of 2026-12-24 (A8). `scripts/serve.py` (ports 8000 and 8001, the LAN's https ports, every test server) served its whole directory: `http://<server>:8000/.git/config`, the sources, `target/`, `tests/local/` (Mar's own parts) and a listing of every folder, to anyone on the network. Now a path with a part that starts with a dot is 404 however it is spelt (`.git`, `.github`, `.env`, `%2egit`, `..`), no folder is listed, and from a marcam checkout only `web/`, `examples/` and `tests/fixtures/` are served (what the app and its browser tests ask for); `/` goes to `/web/`. A directory that is not a checkout (the folder with the LAN's root certificate, port 8442) is still served whole, less dot paths and listings. The app is unchanged. **The running servers keep the old behaviour until they are restarted with the new script** (docs/release.md).

### Fix: a name that is HTML markup is shown as text (2026-12-24)

- From the code review of 2026-12-24 (A6). A project is a file, and its names are whatever the file says. An output's name went into the result tabs, the playback's colour legend (with the operation's id and colour) and the keys of the folded warning boxes as markup, a setup's or a part file's name into the setup form's lists, and a machine's name into the summary line: a name such as `<img src=x onerror=...>` in a project opened from someone else became an element of the page and could run script. They are set as text now (`renderTabs` and `foldHtml` in `web/app.js`, `renderLegend` in `web/machining.js`, the `options` helper in `web/setupdialog.js`). Nothing looks different: for ordinary names the page's markup is the same to the character.

### Fix: after a panic in the engine the page says what panicked and starts a new engine (2026-12-24)

- From the code review of 2026-12-24 (A5). A panic in the engine (a bug) ends a WebAssembly call as a trap. The worker reported it as "unreachable", with nothing of what failed or where, and went on calling the same engine, whose memory was as the panic left it: later plans could fail oddly or give wrong answers. Now the engine keeps the panic's message and place (a panic hook; a new export `fc_panic`), `marcam.js` throws `engine panic: <message> at <file>:<line>:<column>` (an Error with `trap: true`) and refuses every later call of that engine, the worker says so and answers nothing more, and the page ends it and starts another (`engineTrapped` in `web/app.js`): the planning worker is given the operations already planned and whatever else was waiting on it is asked again; the simulating worker's playback closes, as after a cancel. The failed plan shows the panic in the red bar and the last good results stay, marked out of date, exactly as any failed plan does; the next edit plans on the new engine. Nothing else on the page changes. For hosts of the npm package: a panic used to throw a bare `RuntimeError`; it now throws the named error, and the engine must be loaded again (docs/embedding.md).

### Fix: a zip that lies about its sizes is refused, not unpacked (2026-12-24)

- From the code review of 2026-12-24 (A7). A `.marcam` project, a 3MF part, a Fusion `.tools` library and a `.f3d` design are zip files, and the reader reserved memory for whatever size an entry's header declared (up to 4 GiB each, from a file of a few bytes) and unpacked a compressed entry for as long as it kept giving bytes (a "zip bomb": 64 MiB of zeros is 64 KiB of file). In the browser the first ended the engine. Now an entry that declares more than 1 GiB, or an archive whose entries together declare more than 2 GiB, is an error before anything is reserved, only 16 MiB is reserved ahead of what really unpacks, and an entry that unpacks to more than its header says is an error (`archive.rs`: `MAX_ENTRY_BYTES`, `MAX_TOTAL_BYTES`; `project_file.rs`'s `read_bundle` for `.marcam` uses the same checks). Header offsets that point past the file are errors too, never a panic. Files that say the truth open as before.

### Docs: README rewritten by feature, media regenerated by `scripts/media.mjs`, stale docs brought up to date (2026-12-24)

- README "What it does" lists every operation and view; pictures and GIFs under `docs/media` come from `node scripts/media.mjs` ([release.md](docs/release.md#refreshing-the-media))
- CLAUDE.md, CONTRIBUTING.md, release.md, roadmap.md and testing.md match chug, the current rules and the merged branches
- Brought up to v12.2.0: README "What it does" names `import_nc` and the installable app; roadmap.md says the LAN's HTTPS is built; release.md lists the `marcam-server-8443`, `marcam-server-8444` and `marcam-ca-8442` services with the `:8000`/`:8001` ones, and when `:8444` is started; testing.md's fast suite list names Import NC and `pwa.test.mjs`

### Feature: marcam installs as an app, and starts offline (Mar, 2026-12-24)

- Mar: "make marcam a PWA installable app". In Chrome or Edge, open <http://localhost:8000/web/> and use the browser's own install button (the icon at the right of the address bar, or the menu's *Install marcam*); it then opens in its own window with no browser bar. Nothing on the page changed: there is no install button of our own. A web manifest (`web/manifest.webmanifest`: standalone, the app bar's colour, icons in `web/icons/`, drawn by `scripts/make-pwa-icons.mjs`) and a service worker (`web/sw.js`, registered by `web/pwa.js` a second after the page loads) keep the app shell, the engine (`pkg/marcam.wasm`) and three.js, so it starts with the server stopped or the network down, once it has been opened online.
- Over the LAN (Mar, 2026-12-24: "Yes, add HTTPS on the LAN"): `scripts/serve.py --cert FILE --key FILE` serves over TLS, and chug serves the two checkouts at <https://chug.home:8443/web/> and `:8444` with a local certificate authority; each device trusts its root certificate (<http://chug.home:8442/marcam-ca.crt>) once, and can then install the app from there. Steps for Windows and Android: `docs/release.md`.
- Never stale: while online every file is fetched from the network, revalidated, and the kept copy replaced; the kept copy is used only when the network fails. The cache is named for the release (`scripts/serve.py` puts `git describe` into the worker, so each deploy is a new worker, which deletes the old cache). Offline, planning and simulation work (the engine is in the browser); opening `.scad` parts needs `web/pkg/openscad` to have been used once online.
- Browsers install a page only from `localhost` or HTTPS: <http://localhost:8000/web/> installs; `http://<the PC's address>:8000/` on another machine does not (see docs/release.md, "Installing the app"). Tests run with the worker off (`?testNoSW`), except `web/tests/pwa_eye.mjs`.

### Fix: the playback's snapshots no longer wait behind the exact picture's mesh (Mar, 2026-12-23)

- The 3D playback's background snapshots waited while any engine call but the 3D extras was in flight, and the exact picture's mesh (`exactPatch`, `exactMesh`, `exactCast`, in the `mesh<n>` workers) asks again all the while the playback sits: on the knob in a real window they took 62.5 s with the exact picture on and 4.0 s off. Calls in the mesh workers no longer count (`warmBlockers`); on chug headless `perf.mjs` they build in about 5 s. No change to the exact picture's batch size or any budget. usereye's "the playback in 3D" checks what they wait behind.

### Feature: Import NC, a `.nc` file as one operation with the project's tools (Mar, 2026-12-23)

- Mar: "marcam should have the ability to import .nc files. You could make this as an op called 'import nc' the imported nc would use the same tool indexes as is in the marcam project, and the stock in the project." Add operation, *Import NC (.nc file)*, then choose the file (or paste it). Its `T` with `M6` changes are the project's tools by number, changed in the middle of the operation (the plate's tools are T1, T3 and T4: a program's T4 is the plate's V-bit), the form lists the tools the program names as the project's, and a `T` the project lacks is a warning (the program goes on with the tool it has). Its coordinates are the setup's, so it cuts the project's stock: simulated, checked, estimated and posted like the others, never verbatim; what it can't read is listed with its line. Custom toolpath (G-code) is as it was (one tool, the operation's).
- Also `marcam add-custom ... --import-nc`, the MCP tool `add_custom_toolpath` with `import_nc: true` and the engine's `add_custom` with `"type": "import_nc"`. docs/custom-toolpaths.md.

### Test fix: scripts/check-step.sh prints the time before each command (2026-12-22)

- The STEP import job took 7 to 8 minutes up to 12-13, 19 to 28 on 12-14 to 12-18, 80 on 12-21 and was cancelled at its 90-minute limit on 12-21 and 12-22 (nightlies full-40 and full-41); on chug the whole script passes in about 12 minutes (clippy and tests 8, the wasm builds, step.mjs, solidcraft.test.mjs and `usereye --only solidcraft` 4, also with software GL), so the log of a cancelled run could not say which command it was in. Each command is now preceded by `=== HH:MM:SS <command>`. Nothing else changed.

### Test fix: usereye's "dropped operations in another setup" takes its own import back with Ctrl+Z (2026-12-22)

- The section (added with 12.0.1) checked that the import's notice ("Setup changed: removed (they do not fit this setup): Other side: opMisfitB...") is shown, and then called `clean()`, which fails on any red text in the bar, the notice included: it failed on every run on chug and in the nightly full-41 (usereye-3, Ubuntu and Windows). The notice is meant to stay until the next action, and the import is one step of Undo (the project's history keeps it: `importParsed` writes the project through `writeJob`, which records the step). The section now takes the focus off the page's fields (Ctrl+Z in a field is the field's own undo) and presses Ctrl+Z: setup B's operation is back, and once the plan the undo starts has settled the bar is empty (that plan clears it as it starts, not Undo itself), both checked, and then `clean()` finds nothing. No app change: Undo after an import works.

### Test fix: usereye's "a picked pocket through File in inches" no longer waits for the replan of the part 25.4 times bigger (2026-12-22)

- On chug the section took about 10 minutes: File in inches makes the picked pocket about 610 x 508 mm and the engine's `planAndPost` for it ran 10 minutes ("Updating the toolpaths..."), which the section waited for through `settled()` although it only reads the project. It now waits until the project holds the scaled stock, the same picks and the depth 8 x 25.4, and reads it; the checked values and the pass condition are as they were. The replan is left running: loading the next section's page (or the end of the run) ends it, and a red error that plan would raise is no longer looked for in this section. 650 s to 37 s.

### Docs: what the remaining perf gate failures on chug wait for (2026-12-22)

- `docs/testing.md`: the snapshots check's long tasks are the exact picture's GPU ray-march draws seen through headless Chrome's canvas readback (`noExact` removes them), not the chunk meshes; nothing else changed.

### Fix: the playback's stock mesh no longer stops the page for 60 to 80 ms when it first appears (2026-12-22)

- `perf.mjs --gate` on chug failed the knob and plate at x10 (a main-thread task of 64 to 77 ms in the first frame after Play, 82 ms on the PC too for the knob). A CPU profile and a trace show why: the kept mesh's chunks (the knob 272, 12.6 MB; the plate 783, 35 MB, each its own geometry) were all made in one task (`ExactMesh.take`, about 27 ms), and the first frame that drew them uploaded all of it, the page then waiting in native code for the GPU process to take it. `take` now makes the chunks a few at a time (8 ms of work, then the page may draw), puts each on the GPU as it is made by drawing it once into a 1 x 1 target (`warmUp` in `machining.js`), and a chunk's old mesh is given up only when its new one is in (a fresh answer's others once all are), so the stock is never seen with a hole. Nothing on the screen changes.
- On chug, `perf.mjs --gate` after this: plate x10 has no long task (64 to 67 ms before); knob x10 is 55 ms (77 before), still 5 ms over the 50 ms budget, so that check still fails there.
- Not fixed here: the snapshots check in the background, traced, waits in the browser's own compositor for the GPU (`ReadPixels`/`Finish` in the frame's commit, 100 to 270 ms, no JavaScript in it), the GPU being busy with the page's own drawing; the plate at x1000 and the replan in the background (190 to 214 ms) are not traced yet. See `docs/testing.md`.

### Fix: a re-made setup keeps its operations' typed values and picks (Mar, 2026-12-21)

- File in inches, a Setup details edit (type, machine, tailstock, stock, origin, axis, rotate, model) and an imported part made every kept operation again from the engine's defaults, so a tuned stepover, step down, feeds, depth, rectangle, points and picks were silently reset (Undo brought them back). Now only untouched defaults re-derive: a field still at the default the engine gave for the old part, machine and setup follows the new size (the defaults of a machine edit are the new machine's); typed, dragged and picked values stay (a pocket picked on a step keeps its top and depth, a typed drill depth stays). A part that is another file keeps the pick's values and finds its faces again, as before.
- File in inches also scales the typed coordinates by 25.4 (rectangle, points, paths, ranges, top, floor, text, a bar's radii), and the typed lengths that belong to the part: the depth of a pocket, drill, bore, thread mill, contour or probe feature, text height, diameters, minimum radius, picked regions. Cut amounts (a facing's, engraving's, deburr's or trace's depth) and the tool's and cut's values (stepover, step down, feeds, pitch, leave, wall height) stay as typed.
- Coordinates typed for a block in a vise put the operation in error when the setup becomes a bar (and back); typing one of them again clears it. A range worked out again is no longer moved a second time with the part. Picks follow the part as before; an operation that does not fit the new setup is still removed and named.

### Feature: Material left's last rays finished on the CPU, behind a flag, off (2026-12-22)

- A flag (`__marcam.exactCpuTail = true`, off by default; nothing changes on screen while it is off) hands the few rays the GPU is still resuming after a turn to the engine in the mesh's workers and writes their answers back for the GPU to draw: Mar's impeller settles in 4.0 s after a turn instead of 6.1 s (RTX 3080 Ti), the picture the same to 0.16 um. The workers are given the scene when the exact stock is ready; a worker that fails or takes over 15 s, an orthographic view and a camera inside the stock leave the GPU's rounds as they were. docs/gpu.md.

### Test fix: GPU tests on Linux take turns, and share the GPUs with an llm-server (2026-12-21)

- The one-GPU-test-at-a-time lock worked on Windows only; it now holds on Linux too. A GPU test there first checks that 1 GB of GPU memory is free, then waits (10 minutes at most) for the llm-server on the same GPUs to go idle. A frame budget broken while that server generated is measured again, twice at most, then said as `NOT MEASURED` (exit 87), not as a failure. The app is unchanged.

### Fix: a tool changed in an operation's form is not made pending for another one (2026-12-21)

- Choosing another tool in an applied operation's form asks the engine for the new tool's defaults and then made the change pending for the operation that was selected when it asked. Another operation selected, or the project replaced, while the engine answered made it pending for one that is not shown. It is now dropped then. No effect was found on the project (the next Apply of the operation shown cleared it), so this has no usereye check of its own.

### Fix: Import and Change setup refuse to write over an edit made while the engine answers (2026-12-21)

- Importing a part and changing a setup's type (Setup pane) ask the engine about each operation and then write the project they read before asking, so an edit made meanwhile was lost. They now check the project is still the one they began with and, if not, say "changed while the engine answered; nothing was done, try again" and write nothing. They do not ask again, as File in inches and Replace model do: both make dialog choices (a confirmation, a form) that would have to be asked again. An import gives the engine the new part and puts it in place only once the check has passed, so a refused import leaves the part, the history and the project's name as they were (an undo made meanwhile is not overwritten); the operations' picks are followed on the new part before the check. A refused Change setup drops the file it was given for the setup's part. Not covered: Add setup, whose starters are off by default and which has nothing to ask the engine about without them; Change setup is the same guard, but its form cannot be driven without the Setup pane's dialog, so it has no test of its own. New usereye section "edits made while the engine answers, the part imported" (the rename was lost on origin/main).

### Fix: Replace model while the project is edited keeps the edit (2026-12-21)

- Replace model asked the engine to find the operations' picks again on the new part, then wrote the project it had read before asking (the revolved-profile case too, which re-makes the setup). An edit made meanwhile (while a plan held the engine, or an undo) was written over: lost. Both paths now use `whileProjectHolds` (see the File in inches fix): asked again on the project as it is when the engine answers, the new part given to the engine and put in place only once the project is written (so a failed or refused replace leaves the old part live), nothing written if another project was opened. The operations' picks are followed on the new part before that check, as File in inches does. New usereye section "edits made while the engine answers, the model replaced": the setup's rename was lost on origin/main and is kept now, and Ctrl+Z gives the old model with the rename kept.

### Fix: File in inches while the project is edited keeps the edit (2026-12-21)

- File in inches (the Part pane) re-made the setup by asking the engine for every operation's defaults, then wrote the whole project it had read before asking. While a plan held the engine the questions waited behind it, and an edit made meanwhile (a rename, an undo) was written over: lost. The engine is now asked about the part scaled, which is put in place only once the project is written, and the question is asked again on the project as it is when it answers (a new helper, `whileProjectHolds`, a few times; an undo that put the part's file back meanwhile counts too, and another project opened meanwhile gets nothing written). Ctrl+Z on "in inches" gives the part as it was with the edit made meanwhile kept. `applySetup` takes an optional `mesh` for the engine's calls (the page's part by default), and `meshesWith` builds the bundle of part files with the new one in place of the page's.
- The operations' picks are found again where the part is before that check, not after it, and on the scaled part: they were looked for on the part as it was (at the new place), so a pick in another setup sharing the part was kept as if nothing had changed, with its points at the old size. A uniform scale maps every face to one, so the pick now follows: the same faces on the scaled part, its points and sizes worked out from them again (a drill's points 25.4 times further out), no error. The File in inches of an operation in the setup itself resets its operations, as before (not changed here).
- New usereye section "edits made while the engine answers, the part scaled" (the rename was lost on origin/main and is kept now) and, in "edits made while the engine answers", the pick in a second setup sharing the part (it stayed as it was; it says it is not on the scaled part).


### Fix: importing a part names what its other setups lose (2026-12-21)

- Importing a part into a project with several setups re-makes each of them, but only a warning of the other setups was kept: the operations dropped from them (and any starters added there) went unannounced. The "Setup changed" notice now lists them too, each led by its setup's name. New usereye section "dropped operations are named in other setups".

### Fix: File in inches (x25.4) names the operations it removes (2026-12-21)

- The Part pane's "File in inches" re-makes the setup as a type change does, dropping operations that do not fit it, but threw away the list of what it dropped, so they vanished without a word. It now shows the usual "Setup changed: removed (they do not fit this setup): ..." notice; Ctrl+Z brings them back. The Scale handle and typed % never remove operations (they only change the part's scale). New usereye section "dropped operations are named".

### Fix: a rotary wall samples X no finer than its tolerance (2026-12-21)

- A rotary wall's X grid is no finer than its tolerance (a 0.001 mm sample with a 0.005 tolerance dropped the tool 6 million times a side, 35 s, for 8,600 columns where 1,700 serve); the wall's body clearance and facing use the same spacing, and the plan says so when the sample was finer. Plans are unchanged except when the sample is set finer than the tolerance (the defaults are 0.25 and 0.005; op_impeller's wall: byte for byte the same).

### Fix: a rotary wall's two sides over the axis share one set of drops (2026-12-21)

- A rotary wall following the walls plans each side from a grid of the tool's drops; with Y offset 0 and no picks both sides' grids are the same, and the second asked for them all again (35 s on a 0.001 mm sample). The second side now takes the first's, its planning work counted as before. The same plans, faster (op_impeller's wall: the G-code of the default, following, offset and both variants is byte for byte the same).

### Fix: a rotary pocket checks its range and step-down before replaying the rest stock (2026-12-21)

- A rotary pocket with `rest` replayed every cut before it (minutes after a long finish) before saying its range was narrower than its tool or its step-down was 0. Both are now checked first: the same errors, minutes sooner. Plans that succeed are unchanged.

### Test fix: get-openscad.sh says what it used and why it failed (2026-12-21)

- The OpenSCAD step of the Windows browser jobs (e2e, usereye) has failed within a minute every night since full-28
  with exit 1, which is the script's own: the SHA-256 check or "has no openscad.js/.wasm". The cause is not confirmed
  (the log needs sign-in). Likely: `find` resolving to Windows' `find.exe`, so it now uses `/usr/bin/find`. The script
  also says which find, curl, sha256sum, unzip, tar and python it found and which unpacker ran, prints the expected and
  the actual SHA-256, lists what was unpacked when a file is missing, and falls back to Python's zipfile (a working
  one: the Microsoft Store stub is skipped) before tar. Test script only.

### Test fix: the STEP job runs the SolidCraft browser tests too (2026-12-21)

- `scripts/check-step.sh` now runs `solidcraft.test.mjs` (with the module just built) and usereye's SolidCraft sections
  (`--only solidcraft`; they need no OpenSCAD), so the path the browser shards skip is still covered in CI. The step job
  sets `MARCAM_PERF_SLACK` as the check jobs do.

### Test fix: usereye's SolidCraft sections skip on GitHub where the SolidCraft module is not built (2026-12-21)

- "a SolidCraft part and its parameters" and "a new project, then a SolidCraft part" need `web/pkg/marcam_sc.wasm`,
  which only `scripts/build-step-wasm.sh` makes (the step job builds it; the browser shards run the build job's engine
  and fetch nothing else). Without it every `.sc` import failed ("the SolidCraft module is not available (404)") and the
  first section ended in the 5-minute "Part pane's parameters" timeout. Now, with `GITHUB_ACTIONS` set, both skip with a
  note; anywhere else a missing module is a failure ("build it: scripts/build-step-wasm.sh"), so a gate on the PC never
  passes without them. Test only.

### Test fix: the indexed test knows a probe feature has its own A angle (2026-12-21)

- `every_3_axis_type_defaults_and_plans_on_a_rotary_setup` still expected a probe feature to have no `index_a` and to be
  cut at A0 (the design before 4764d8c8). It is now treated like every other 3-axis type: `index_a` defaults to 0, is set
  to 45, plans, and the program turns to A45. Test only; no engine change.

### Fix: engine calls that feed an edit are given a copy of the project (2026-12-21)

- A call held behind a plan is posted again, with the object it was given, when an edit drops the plan, so the project's
  calls given `t.doc` itself could see edits made later. The calls whose answer goes into a new operation or the pick list
  (starting to pick, a detected feature's operation, Add operation, changing an operation's type, a new tool's defaults,
  the draft's defaults) are now given a copy; the first two also ask again if the part moved meanwhile (at most 3 times, then
  "the part was changed while the engine answered; try again", so picking or a detected feature's button can now say so
  when the part keeps being moved). Nothing else changes when nothing is edited meanwhile. No test of its own: those calls
  cannot be made to wait on their own; the five fixes above cover the mechanism.

### Fix: a stock's type changed while the project is brought back from the engine is not lost (2026-12-21)

- Changing a carried stock's type (to a block, say) or the stick-out asked the engine for the incoming stock's box and then
  applied the field to the setup read before asking; with the project brought back meanwhile the change went to the dropped
  copy and was lost. The box is asked of a copy of the project (again if the part or stock changed meanwhile) and the field
  applied to the setup as the project has it after the answer. usereye "a stock's type changed while its setup is renamed"
  failed on origin/main (still the carried stock) and passes.

### Fix: an operation copied to another setup while the project is brought back is not lost (2026-12-21)

- Ctrl+dragging an operation onto another setup put the copy into the setup read before the engine looked for its picks
  there; with the project brought back meanwhile the copy was lost (and its "not on this setup's part" flag). The engine is
  asked first, of a copy of the project, and the copy is made from the project and the operation as they are after the
  answer. usereye "an operation copied to another setup while it is renamed" failed on origin/main (the copy had the
  old name) and passes.

### Fix: Bore instead while the project is brought back from the engine is not lost (2026-12-21)

- "Bore instead" replaced the operation in the setup read before the engine answered; with the project brought back
  meanwhile the bore went to the dropped copy and the drilling stayed. It is made in the project as it is after the answer,
  from the operation as it is then (its name, colour). usereye "a drilling made a bore while the operation is renamed"
  failed on origin/main (still a drilling) and passes.

### Fix: a pick made while the project is brought back from the engine keeps what it fills in (2026-12-21)

- Picking or unpicking a feature asked the engine for the numbers the picks fill in (the holes' points, a pocket's outline)
  and wrote them to the operation read before asking; an edit made meanwhile left the picks in the project but the numbers
  in a copy that was dropped (after unpicking a hole, its point was still there). The numbers are written to the operation as
  the project has it after the answer (picks made again there), asked again if the part was moved meanwhile. usereye "a pick
  made while the operation is renamed" failed on origin/main (4 points for 3 picks) and passes.

### Fix: removing a pick while the project is brought back from the engine is not lost (2026-12-21)

- Removing a pick (the × in the Geometry list, or Clear all) asked the engine which picks are left and what they fill in,
  and then changed the operation it had read before asking. While a plan held the engine, an edit made meanwhile
  (a rename, a move) brought the project back from the engine as a new copy, and the removal went to the one dropped: the pick
  stayed. The operation is now read again from the project after the last answer (by its setup and id), the engine is given
  a copy of the project and asked again if the part was moved, turned or scaled meanwhile (the picks to keep read again
  as they are then), a project whose operation changed meanwhile is said so, nothing done, and another project opened
  meanwhile is left alone (`t.gen`). The helpers (`whilePartHolds`, `opIn`) are used by the fixes that follow, each of
  which does the same for its own action.
- A test knob, `window.__marcam.callBusy.<command> = ms` (or `?testCallBusyMs=cmd:ms`), holds that command on a worker of
  its own before it runs; usereye "edits made while the engine answers" uses it to make an edit while a call waits.
  It failed on origin/main (the pick stayed) and passes.

### Removed: Rotary finishing (mesh), the whole operation; Rotary parallel is its Line and its Spiral (2026-12-20)

- Mar ("remove it; it duplicates Rotary parallel's spiral", then "remove the whole Rotary finish operation"):
  Rotary finish's one helix ("around") and Rotary parallel's "spiral" are one toolpath (one struct, one code
  path, a full turn at each end), and its "along" had gone into Rotary parallel's "line" the day before.
  Rotary finish is gone from every list: Add operation, the operation types of the CLI (`ops list`), MCP
  (`describe`), WASM (`opTypes`), C and Python, and the pickers.
- Old files and scripts still work, for good: a saved project, job, CLI, MCP, C, Python or WASM call with a
  `rotary_finish` loads as Rotary parallel, every field kept (the stepover in mm or in degrees, y_offset, faces,
  leaves, links, smoothing, the finish slider, arc fit, ids, names, outputs, colours): "around" (and "spiral")
  as "spiral", "along" (and "line") as "line", "circular" as it was. The G-code is identical, byte for byte
  (the knob's two finishes, and the impeller's "fin" with only a `stepover_deg` set, were compared against the
  build before). Saved again, the file says Rotary parallel.
- `marcam ops defaults rotary_finish`, MCP `operation_defaults`, WASM `opDefaults` and `ops::defaults` still answer,
  with Rotary parallel's defaults (its type `rotary_parallel`, a spiral); `ops show rotary_finish`, `ops check` and
  `body_project` (the CAD adapters) take it too.
- A new rotary setup's finish with a flat tool is Rotary parallel set to Spiral (the fields the Rotary finish
  helix started with: a fine `stepover_mm`, the range far end first); with a ball, V-bit or tapered ball it is
  Rotary parallel's Line, as the day before. The setup's starter operation, and its program's name, say Rotary parallel.
- The engine reads it in one place (`Operation`'s `Deserialize`, `job::migrate_operation`); the `RotaryFinish`
  operation kind is gone from the engine (`Operation::RotaryFinish`; the struct both used keeps its name, `job::RotaryFinish`).
  The page's own reads use `migrateOperations` (`web/project.js`), the same rule. A migrated operation with only its
  angular stepover set shows that stepover in its form (Rotary parallel hid it for the spiral).
- This supersedes the 2026-12-19 entry below where it says "Rotary finish keeps its one helix" and "a flat tool the
  Rotary finish helix": there is no Rotary finish, and a flat tool gets Rotary parallel's Spiral.
- The name is kept wherever an operation type is stored, not only in an operation's JSON: a tool's "only", a cutting-data
  row's operation (the tool form shows it as Rotary parallel, so saving it does not widen the row to any operation), the
  pick types (`marcam pick --type`), the cut engagement, `ops::canonical_kind`; the SolidCraft plugin keeps its `rotary-finish`
  entry (it plans a Rotary parallel) and takes `rotary_finish` as an operation name.
- Tests: `finish_migration.rs` (it was `finish_along_migration.rs`; the old form, made from the knob's finish files, loads as
  Rotary parallel with every field and plans the same G-code; `starter_finish`; the name read in presets, tools, picks and
  engagement), and the old-form files in `tests/fixtures/old_knob_finish.*` must plan exactly the G-code the build before wrote,
  kept in `tests/golden/knob_4_finish_along.nc` and `knob_5_finish_around.nc` (made by the CLI of 244b80a1), the CLI and MCP tests (not listed, still answers), the
  e2e and usereye lists (28 operation types), the wasm test. Examples, tests and the op test parts' recipes now say
  Rotary parallel. The goldens did not change.

### Fix: a rotary adaptive finish facing its walls stops at its work limit, not at 2 million moves (2026-12-20)

- Fixed: fuzz seed 19 (a coarse 1600-triangle bar, finish 0.0005) was refused as too fine to plan at the operation's work limit, after minutes (over the CI fuzz's 240 s): facing its walls turned the tool back and forth about 80 degrees between points a hair apart, 100 moves a cut, and the 0.5 share of its work that stops the facing was never reached in good time, since the drops it counts are no measure of the time they take. Each wall move faced now counts 500 units of work (0.1 microsecond a unit, as the limit was set), and the facing stops part way along a chain too, not only between chains, with its warning said once; that seed now plans in 46 s with its walls faced part way. A smooth lean's walls are faced to 0.95 of the limit, so what it counts cannot refuse a plan that finished just under it. On Mar's impeller faced moves cost about a tenth of the limit; the plans are as they were, the drops a split turn no longer asks saving more than that. Also: a turn over 1 degree in a faced move split no longer asks the part's drops it did not use (same moves, fewer drops).

### Removed: Rotary finish's "along" pattern, the same toolpath as Rotary parallel's "line" (2026-12-19)

- Mar ("yes remove duplicate op"): on the impeller, Rotary finish with "along" and Rotary parallel with the
  style "line" wrote identical G-code, so the list offered one operation twice. Rotary finish now has the one
  helix ("around") and its pattern list says so; passes along X are Rotary parallel's Line. The X sample spacing, which
  only "along" used, is under More (the engine still writes it).
- A saved project, job, CLI or MCP call with a Rotary finish "along" loads as Rotary parallel "line", every field
  kept (stepover, ranges, picks, tool, leaves, feeds, links), and so plans byte-identical G-code; the operation
  keeps its id, name, place in its output and its colour. It is read so in the engine's deserialisation (one
  place, `Operation`'s `Deserialize` in `job.rs`), so the CLI, MCP, C and Python APIs and the web app all get
  it; saved again, the file says Rotary parallel "line". (No note is shown: nothing else in marcam shows one for a
  renamed form, and the operation is listed as Rotary parallel, Style Line.)
- Defaults change for every host: a new Rotary finish (`ops::defaults`, the CLI's `ops defaults`, MCP, the Add
  operation list) is now the helix for every tool; with a ball, V-bit or tapered ball it was the "along" rasters.
  Rotary parallel's defaults are unchanged (the spiral). A new rotary setup's finish is asked of the engine
  (`starter_finish`): a flat tool the Rotary finish helix as before, any other tool a Rotary parallel set to Line,
  3 deg, the range first to last, as the Rotary finish "along" it replaces started. Its operation and its
  program (the name is made from the operation's title) are now named for Rotary parallel, where they were
  for Rotary finishing (mesh). Edit setup keeps a Rotary parallel that is a Line a Line.
- A Rotary finish with the pattern "line" is read as the Rotary parallel "line" too (the same arm). Its
  "stepover_deg" stays in Rotary finish's list (More) as the helix's fallback.
- Every way in migrates: TOML, JSON and bundles through the engine's file reader (`project_file::to_json_text`, so
  the page's `#job` holds Rotary parallel), and the page's own JSON and 0.1 example reads
  (`migrateOperations`). The saved colour of a 0.1 job's Rotary finish is kept.
- Tests: `finish_along_migration.rs` (the knob's old-form files load as Rotary parallel "line" with every field,
  and plan the same G-code as the form written out), usereye "a Rotary finish along in an old project". The goldens did not
  change.

### Test fix: usereye's "the playback in 3D" starts from the app's own view settings (2026-12-20)

- Test fix: run after "under an overhang", "picking finer than faces", "an overloaded operation" and "the stock without a click" (as a ship's MARCAM_USEREYE_SECTIONS list runs them), "the playback in 3D" waited out its 5-minute cap for the knob_finish playback's stock and failed, on main 85031dc6 as on a branch: the earlier sections leave the stock resolution and view toggles in localStorage, and with them the stock in 3D was not made in time. The section now clears `marcam.simRes` and `marcam.view.*` before it loads its page, as a first visit. Alone, or in the full run's order, it passed before and passes now.

### Added: probe features on the 4th axis: indexed to an angle, a work zero on X and A (Mar, 2026-12-20)

- Added: a probe feature on a bar (3+1) takes an `index_a` (the Index field in its form): the A angle the bar is turned to while it is cut. A later bar setup's work zero on it puts X0 on the feature and A0 at its angle, carried through the setups' stock (a bar turned end for end flips X and mirrors the angle); the operator probes it and sets A0 there. The program's A words are written from that zero, and it no longer zeroes A where it starts. In the 3D view the feature's handle rides on the bar: dragged along it for X and round it for the angle (whole degrees, snapping to a quarter turn; X snaps to the part's middle). The Work zero list names it with its angle. See docs/probe-features.md. Files: `crates/marcam-core/src/{job,project,work_zero,post,lib,ops}.rs`, `web/probegizmo.js`, `tests/fixtures/probe_feature/probe_bar.marcam.toml`.
### Fix: scaling the part while it is moved keeps its middle where it is now (2026-12-20)

- Fixed: the Part pane's scale asked the engine for the part's middle and then scaled the setup it had read before the answer. A move made while the engine answered left the middle behind, so the part shifted by the move. The middle now follows the part's placement as it is after the answer, and the setup and its part are looked up again by id then (a different part: not scaled). Scales are made one after another, after any turn asked before them: two values typed while the engine was busy each took their middle from before the other, and the second landed off by the first's change. A part changed otherwise than moved while the engine answered is asked about again, up to three times.

### Fix: a turn made while the part is moved turns about the part where it is (2026-12-20)

- Fixed: the Part pane's X/Y/Z quarter turns and 0° asked the engine where the part is, then turned about that middle (and kept its front and middle by it) after the answer. A move made while the engine answered (a plan ahead of it holds the engine for a long time) was not in that middle, so the turn used the old pivot and the part landed off by the move (up to about 14 mm). The middle and the bounds asked for are now moved along with the part's placement as it is when the turn is applied, so the part ends turned about its own middle wherever it is. The Center on axis / Center / Top / Bottom buttons are corrected the same way. The engine is now given a copy of the project as it was asked (a call waiting behind a plan is posted again when an edit drops the plan, with the project as it is then, which would count a move twice), and a part changed otherwise than moved while the engine answered (turned, scaled, replaced) is asked about again, up to three times, instead of being turned about a stale middle. No change when nothing moved meanwhile.

### Fix: a probe feature is offered on indexed and 4th-axis setups again (2026-12-20)

- Fixed: v10.5.3 made Probe feature vise-only. At Mar's request that is lifted: it is offered on vise, indexed (3+1) and kindless bar setups again, and the engine plans it there (they can serve to establish A with the three-Z-probe method). A probe feature on an indexed or bar setup is cut at A0 (it has no `index_a`) as the bore or pocket it lowers to; a Rotary-kind setup still does not offer it (as before v10.5.3). The vise-only tests are removed, and the indexed test now checks that it plans at A0 (every `G0 A` a whole turn) with no `index_a` and cuts something. v10.5.4's "vise-only" wording no longer holds. The stepover default of v10.5.5 stays.

### Fix: a probe feature without a stepover in the file plans (2026-12-20)

- Fixed: the PC stress run's "probe_feature refused after a round trip of types ... missing field `stepover`". The registry marks a probe feature's stepover optional (default 0.4) and the form leaves a value at its default out of the project, but the operation's struct had no serde default for it (the bore's has), so the engine refused the saved operation. It now defaults to 0.4 as the bore's does.

### Test fix: the engine tests know a probe feature is for vise setups and takes no picks (2026-12-20)

- Test fix: the PC full suite's `every_3_axis_type_defaults_and_plans_on_a_rotary_setup` (indexed.rs) failed at `probe_feature` (it has no `index_a`, so the test's `v["index_a"]` read null: not a defaults bug, since a vise setup never has one) and `pickables.rs` listed it under "types without picking". The indexed test now takes the types by the engine's own rule (`fits_setup(t, "indexed")`, which leaves out the vise-only probe feature), and the picking test names `probe_feature` beside `custom` and `outline`: it is placed by hand with handles, no picks (docs/probe-features.md).

### Test fix: e2e knows probe_feature and rotary parallel's Ring spacing (2026-12-20)

- The PC full run on 85031dc6 failed five e2e checks, all out-of-date expectations (the app is as designed):
  the registry has 30 operation types now, `probe_feature` among them (the any-operation (no setup kind) and vise lists, the form fills
  and applies); it takes no picks (placed by hand with handles, docs/probe-features.md), so it joins Outline
  and Custom in the picks exceptions; the counts come from the registry; and the "every parameter shown" check sets
  Style to Circular (Ring spacing shown) and Line (gone), as the form shows it (ec34690b; the default is Spiral).

### Fix: a probe feature is for vise setups only (2026-12-20)

- Fixed: the Add list offered Probe feature on indexed (3+1) and kindless bar setups, and the engine planned it there, against the design (vise setups only: [docs/probe-features.md](docs/probe-features.md)). The type now says it needs a `vise` (`machine_needs`): the Add list, the setup-kind change (which drops operations that no longer fit) and `ops::fits_setup` take it for vise setups only, and the project check refuses it on an indexed or rotary setup, and on a setup with no kind that holds a bar, with "probe_feature does not fit a indexed setup" / "probe_feature is for a vise setup". Vise projects, kindless or not, work as before. A probe feature already on an indexed setup shows a red problem and can be deleted. Scaling or re-importing the part drops it from such a setup without notice (as for any operation that does not fit the setup's kind; unchanged).

### Test fix: usereye's "visible" means rendered and on the screen (2026-12-20)

- A code review found that `VISIBLE` (behind `where()` and `click()`) pulled the sample point back onto the
  screen and then accepted any ancestor under it, so a field in a shut fold (its box below the screen) counted
  as visible and a click on it went nowhere. It is now false for an element that is not rendered
  (`checkVisibility()`: a shut `<details>`, a display:none ancestor), and an ancestor under the point counts
  only when the element's centre is on the screen. A tall element with its centre off the screen counts by the
  part that is on the screen, and `where()` points there.
- What it turned up, all in the tests: the checks of the rotary flowline's Lean and Side Y read their fields
  without scrolling to them (it was the scrolling that mattered, they were never in a fold), and the SolidCraft
  section's `partPane` clicked the Part line even when its pane was up (the click closes it); it now clicks
  only when `#partPane` is absent. The "open More if the field is not visible" guards in front of parting's
  `top`, the pocket's and facing's `index_a` and rotary roughing's `leave_radial` are gone: those are
  main-form fields, so the guard only ever opened an unrelated fold.

### Rest material warning on finishing operations (2026-12-19)

- Added: a rotary finishing operation (finish, parallel, flowline, adaptive finish) with picked faces now warns when more than 10% of the picked faces' area is left uncut (more than 0.1 mm of stock, as Surface finish counts it) once the setup is cut, for example "REST: rotary_parallel op4 leaves 18% of its picked faces uncut (up to 0.5 mm or more): a smaller ball or a wider range reaches the rest". When most of the uncut sites have never been cut (0.5 mm or more of stock) it says "nothing cuts here: widen the range, or rough it first" instead. It is an ordinary warning in "Warnings and errors" (shown a moment after "Updated": the plan does not wait for it), in `marcam run` and in the MCP plan; the toolpath is never changed and the note is not in the NC header. It is a check of its own, never run by planning: the page asks a worker of its own (never the simulating one, so the playback and Material left never wait for it) once the plan is shown, keeps the answer per setup under the toolpaths' geometry (an edit of feeds or names asks nothing again, and a renamed output keeps its warning), and shows the previous warnings (marked "updating...") until a new answer lands, taking them off if there is none, so the bar never flickers; a restarted worker skips it rather than plan the setup. It measures up to 200 sites of the picked faces (80 in the browser, so its percentage can differ a few points), stopping once the answer is settled: on the impeller about 0.5-1 s cold on every core (the fixed cost: the exact stock 0.11 s, the picked faces 0.25 s, the rest the sites) and 1.7-3.9 s on one thread, about 0.01 s kept. Operations with no picks, roughing, wall and deburr operations, operations that leave stock on purpose, and an area a later finish of the setup reaches are not warned; one a later setup finishes is.

### Fix: Stock handles are one of the view's groups (2026-12-20)

- Fixed: the stock's handles (since ea946762) were never one of the view's groups; since 68884e9f they also show on file and carried stock, where the viewer monkey met them, so its audit (and the full CI e2e) failed with "objects drawn outside the view groups". They are now `groups.stockHandles`, as the parting and range handles are. No change to what is drawn.

### Test fix: the golden lead-in plans are compared by fingerprint, not an exact hash (2026-12-20)

- Test fix: `op_impeller_default_lead_in_plans_are_those_of_before_the_setting` compared exact FNV hashes of the G-code, made on Windows, and failed on Linux CI. The post prints coordinates to 0.001 and F as an integer, so another platform can print a value on a rounding edge one unit apart. It now compares each plan's time (within 0.1 s), line and move counts (exact for the first plan, within 2 for the other two), and for each address letter the sum of |value|, and for X, Y, Z and A the travel, each within 5% of the letter's words differing by one printed unit. The goldens are those of origin/main da946a20, before the lead-in setting; the current code gives the same.

### Fix: Surface finish: rest material beside a thin wall is not a cusp (2026-12-19)

- Fixed: `marcam surface-finish` (and the Surface finish view) read stock the tool cannot reach, lying between a wall and the cut surface, as a coarse cusp. The worst spots on Mar's impeller (max scallop 0.44 mm at X -8.41, Y 2.59, every finishing variant) were this: a site on the hub 0.12 mm from a blade's end face, 0.33 mm of rest material over it, the cut hub 0.6 mm either side. The samples over the wall were dropped as another face's, which joined the two sides into one line and made the ridge a cusp between two valleys; the site itself, its nearest part being the wall, lost its own sample too. A line now ends where it meets another face (what lies beyond is another surface's), the site's own sample is taken along its normal, and a valley site beside such an end reads the hill of its open side. The spot reads Uncut. A cusp across a flat is measured as before. The view's shader follows the same rule: the cast keeps the part's normal at each pixel's nearest point (packed in its normal texture's w, with the operation, to about 7 degrees) and the line ends where that differs from the pixel's by 60 degrees; where the pixel's nearest part is another face than its stock's (60 degrees or more apart: beside a wall, or a riser cut by a flat tool), the view does not build a line round it: Uncut where it has 0.1 mm or more left, else not measured (its Material left colour kept). Beside a wall the view's reference face is the wall, the CLI's the site's own face: the two do not agree there, within about 0.1 mm of a wall.

### Surface finish: drawn once per settled picture, not on every frame

- Changed: the Surface finish view was "buggy and froze": its colours were worked out in the sharp view's
  own program, for every pixel, on every redraw (about 60 a second for 1.5 s after any input, every
  frame of a playback, every half second at rest), in one draw over the whole screen with no time
  budget. It is now a pass of its own, drawn in tiles within a time budget, once the picture is whole and
  the view still, and its program is built ahead (the first toggle stalls nothing). No finish is worked
  out on a moving frame: while the view turns, the last finish picture of the same cut is carried over to
  it (stock newly shown keeps Material left's colours until the picture is made again), and a finish
  picture of an earlier cut or plan is never shown. A new picture is made behind the old one and swapped
  in whole. The legend says it is waiting where there is no finish picture of this cut and, at rest,
  until the one for the picture shown is whole. At rest the picture is the same as before. The sharp view's program itself is smaller for it, which helps every
  view, Finish or not.

### Surface finish: a ridge's height is shown on the ridge, not on everything within the window

- Fixed: in the Surface finish view (and `marcam surface-finish`) a narrow rib of rest material (on
  Mar's impeller blade a 0.25 mm rib, a few pixels wide) no longer paints its height on every pixel
  within 1 mm of it, which showed as a wide red band with a yellow halo over a face with next to
  nothing left. A site now reads the prominence of the hill it stands on (its top over the higher
  valley either side of it), so a cusp reads its own height all across it and a rib only on itself and
  its flanks. A site in a valley, or on a flat floor, reads the smaller of the hills beside it, so a floor
  beside a rib does not read the rib's height either, and neither does a flat shelf at the top of a step
  or a floor between two ribs. Ordinary scallops and steps to rest material read as before.

### Stock: a block's position arrows with its size handles (Mar, 2026-12-19)

- Changed: a block's Position arrows are drawn with its size handles whenever the Stock is
  selected, so it can be moved without choosing Handles > Position first (Mar: "stock handles
  should allow you to translate the stock"). Handles > Position still shows the arrows alone.
  Same snaps (0.1 mm, Shift 0.01 mm).

### Fixed: a job planned on another machine does not reuse the first machine's plan (2026-12-19)

- The plan cache's keys did not cover the machine, so a project switched from the Z1 to a Carvera (or any other
  machine) took back operations planned for the first one, tuned to its rates (the rotary adaptive finish's links
  are, since the fix above). The job's machine is now in the key shared by every operation's. A test plans one job
  on two machines with one cache (`plan_cache_machine.rs`).

### Fixed: rotary adaptive finish links its passes low where A's slow rapid cost more (2026-12-19)

- On Mar's impeller the rotary adaptive finish spent 10 of its 72 minutes on rapids (19 m): between two passes the
  tool went up to the safe radius, turned A to the next pass's start by rapid and came down. The Z1's A rapids
  at 1,800 deg/min, a twelfth of what it cuts at (21,600), so a turn of 65 degrees was 2 seconds, and the planner
  that decides between that and a low link (over the stock the operations before left, across at the feed)
  counted the turn at the linear rapid rate and so almost never chose the low one. It now counts the turn at A's
  rapid rate. The impeller's rapids fall from 10 min 18 s to 3 min 30 s (18.9 m to 5.7 m) and the op from 72 to 69
  min; the cuts, the surface (p50 0.0057 mm, 84% at or under 0.010), the gouge (0.0048 mm) and the holder near
  misses (120, the same, so on the cuts and not on the links) are as they were. The low link now also keeps the
  shank and the holder over the stock beside it (a ball with a wide shank and short flutes), the way across is no faster
  than A turns by feed, and a machine with no A rates is timed as the estimate times it (21,600 deg/min). The vise
  shares the planner's choice (`Ctx::go`) and is unchanged: its links are costed as they were, and its plan is the
  same moves as before. Tests: the dome bar (`rotary_adaptive_finish.rs`, with the short ball too) and the vise
  (`adaptive_finish.rs`).

### Rotary flowline: the lead-in of a pass's way in is a setting (2026-12-19)

- Mar: "it should be a parameter that can be changed. Then for these pencil passes you can override the
  defaults." Where a pass comes in from above because a rapid down would take stock (2026-12-18), the way in
  rapids down to the lead-in over where it starts and feeds in from there at the plunge feed, and a rapid
  down to it is tested with the ball that much wider (the simulations' own cells). It was 0.5 mm always; it
  is now `lead_in_mm` (advanced, "Lead-in", 0.5 mm: the plan is as it was), and the fillet pencil pass has
  its own, `pencil_lead_in_mm` ("Pencil lead-in", also 0.5 mm: no change by default), which overrides it
  there; the passes' own entry rapids stop that far over their start too. A rapid whose ball (the real one,
  as the checks have it) takes stock is still never made, whatever the lead-in. On Mar's impeller (the
  picked blade sides, X -8..-4) a shorter lead-in does not bring the time back: 24 of the ways in feed down
  5.4 mm of stock standing beside the pass, which the ball clears by under 0.05 mm, so no rapid is possible
  there at any lead-in. It helps where there is room beside the pass.
  The only UI is the two number rows in the flowline's advanced fields.

### Probe features, and handles on the work zero (Mar, 2026-12-20)

- New operation `probe_feature` (3-axis, a vise): a bore, a pocket or a boss cut into the stock where you put it, for the operator to probe at the machine (after a flip, say) and set the origin on. You place it with handles in the 3D view (its centre across the stock, its diameter or width, a pocket's height; 0.1 mm steps, Shift 0.01 mm) and its fields follow. Dragging the centre snaps X and Y to the middle of the part's box (the stock's, with no part) within 1 mm, with lines drawn across the stock at those middles and the readout saying "part centre"; Shift leaves the snap off. It is planned as the Bore or Pocket it stands for (a boss: the ring round it cleared, the post an island). marcam writes no probing code, and nothing about removing the feature: that is yours to add.
- A setup's work zero can be put on a probe feature's centre (Work zero pane: "Probe features", or a dot in the 3D view while picking): X and Y follow the feature through the setups' turns and moves (a block turned over about Y shows it mirrored), Z stays the setup's own. The program's X0 Y0 are then the operator's probed zero.
- The work zero's triad has translation handles: an arm drags the zero along its axis, the middle ball across X and Y, changing the typed offset (the pane's X Y Z); 0.1 mm snaps, Shift 0.01 mm; a double click puts that axis's offset back to 0. Design: docs/probe-features.md. `crates/marcam-core/tests/probe_feature.rs` checks the engine; usereye's "probe features" drives the handles.

### Test fix: usereye's playback Space check sets the speed first (2026-12-19)

- "playback operation marks: Space plays and pauses with the pointer off the view" failed in some full runs (p1 false, p2 true, playing, speed "3") and never alone. The speed slider keeps what the sections before it left; at x1000 the plate's playback runs to its end in under a second and stops by itself, so the first Space had played and finished before it was read, and the second Space played it again from the start. Reproduced alone by setting the slider to x1000 first (playing true at 300 ms, false at 800 ms). Not an app fault: Space on the focused bar played and paused as it should at x10 (three runs, one beside three other sections). The check now sets the default speed, x10, before it presses Space; it also checks that the playhead moved while it played and stood still after the second Space, so a run to the end cannot pass as a pause.

### Test fix: usereye's dense-model check opens the Advanced fold when it is shut (2026-12-19)

- "a dense model, typed in" failed in every full run since 12-17 (and alone) with the X range still "-30, 0" after "-12 0" was typed: the keys went to the page, not the field. The section opened the "Advanced: coordinates typed by hand" fold only when the field was not "visible", but `VISIBLE` accepts an ancestor under its point (clamped to the screen), so a field in a shut fold, its box below the screen, counted as visible and `where()` returned its off-screen centre: the fold stayed shut and the click landed on nothing. (What changed around 12-17 to expose it is not known: the clamp has been there since d8fa4b53.) It now asks the fold whether it is open, waits for it to open after the click, and the "moved, the stock changed" section does the same instead of forcing the fold open by script. The check's conditions are unchanged; no app change (the app typed and planned the range correctly: "-12, 0", planned, cuts on the screen, once the field was clicked).

### Added: a rotary parallel's Ring spacing (2026-12-19)

- New: a rotary parallel in its circular style has a Ring spacing select. Even (plan view) is the
  default and the spacing as ever: the rings `stepover_mm` apart in X; a project saved before it, and
  every program planned before, is unchanged. Where the part slopes (the impeller's hub flanks, the
  blade sides seen along X) the surface between two rings is longer than their X step by
  `sqrt(1 + (dr/dx)^2)`, and the cusp there is larger (Mar's impeller finish, 2026-12-18: p50 0.0176 mm,
  12.5% of sites within 0.010, against 0.007 and 67% for the line style). Two choices space the rings by
  the surface instead, evenly in its arc length along X (each slope at most 8; the first and last rings
  stay at the X range's ends, a flat or cylindrical run keeps its plain X steps, and the picks and
  side-clear rules are untouched): Mean slope takes at each X the mean over the turn's angles (on that finish: p50 0.0098 mm,
  the share within 0.010 mm 46%, for 45% more time
  in the op, 39 to 57 min); Steepest slope takes the steepest slope along the ring, so the
  stepover along the surface never exceeds the one set (p50 0.0071 mm, 31% within 0.010 mm, but 4.3 times the time, 2 h 48 min). The
  field is `ring_spacing` (`constant`, `mean`, `steepest`) on `rotary_parallel`, in the project
  files, the CLI's TOML, the MCP tools and the Python API alike. The engine leaves it out of an op it
  writes when it is constant, so old projects plan and cache the same; a different value is a different
  plan and cache key.

### Fix: the STEP build is clippy-clean again (2026-12-19)

- Fixed: the browser (wasm) build of the pick check had a redundant closure that failed the STEP build's lints; it now passes the function directly. No change in behaviour.

### Vise orientation: a Jaws line in the Fixture (2026-12-19)

- New: a vise setup's Fixture details have a Jaws line to set how the vise stands: left to right with the fixed jaw on the left or the right, or front to back with the fixed jaw in front or behind. It changes at once: the jaws move in the view (the fixed jaw drawn darker, the one that closes lighter), and the jaw checks, roughing clearance and warnings follow. A project saved before orientations shows Front to back, fixed jaw front, as it has always been cut.

### Fix: no 0.4 to 1 s frames after a turn in the sharp view (2026-12-19)

- After an orbit ended, the frames took 0.4 to 1.0 s for a second or more (2560x1440: knob up to 1.0 s, impeller 0.68 s), also with Material left alone: the sharp view resumed its stopped rays in batches of 250 to 500 ms of GPU time. A batch is now sized to about 40 ms (a tile's draw takes what it took last; a round of more live tiles than fit goes on over several batches, else passes over them). A resumed ray does 2,000 of work a draw (was 20,000) over more passes, and a job's first batch is 2 tiles at a quarter of the work: the same march and picture, shorter draws. The settle is longer (the knob at 2560x1440 about 1.3 s to 2-3 s; the numbers are in the entry's commit). New check: `web/tests/post_orbit_frames.mjs` (worst frame after the orbit under 100 ms).

### Fix: the Part's size line shows only the size asked last (2026-12-19)

- The size is asked of the engine each time the part changes; an answer for an older state arriving after a newer one was drawn over it (the turned part's size shown for a part no longer turned). Only the answer for the size asked last is drawn now; the others are kept for later. Found with the 0° check of "finish test and its profile"; not shown to be the cause of its failure.

### Fix: the Part's 0° and turn are made on the project as it is after the engine answers (2026-12-19)

- Most likely cause of "finish test and its profile" failing at "0° after the turns: the part back where it was" (the part left turned, the size line showing 11 x 50 x 92 mm for the 92 x 50 x 11 mm block; one run of two without this fix, once the turn buttons worked again, ff586268). The Part pane's presets ask the engine where the part is (`meshTriangles`, `setupFrame`: the main worker, behind a plan still running), while the project check goes to the edit worker; so 0° clicked during a plan really starts when the plan ends, just as the plan's end brings the project back from the engine and puts a new copy in place of the one in hand. 0° had taken the turn off the old copy, waited for the engine, and committed the new one: the part stayed turned. The turn and 0° are now made after the last answer, in one go, on the project as it is then (where the part will be is asked of a copy of the project with the turn made, so the project itself is not touched until the answer is in), and the move buttons too (the setup clicked on, its carried stock and its ranges are read again after the answers). The usereye check now brings the project back from the engine over and over while 0° is clicked.

### Fixed: a rotary parallel on picks joins its pieces by a low hop (2026-12-19)

- Since 12-18 (v9.11.4, "stay on picked faces") a rotary parallel or finish on picks breaks its pass wherever the
  ball's side would touch an unpicked wall. Each break went up to the safe radius and came down again at the
  plunge feed all the way. On Mar's impeller circular finish that was 443 breaks, most of them under 1 mm from the
  next piece, each a 4 to 10 mm dive at F60: the op went from 50 to 78 min and the program from 2 h 35 to 3 h 02,
  for the same cut length and finish. A break near the next piece (up to 8 mm of travel) is now a hop: at least 0.75 mm
  (up to 4.75 mm where a lower one is not clear) over the highest of the part (every face, picked or not, the ball swept over it) and the stock the operations
  before left under the path, across at the pass's feed (the program check refuses a rapid in X or A below the
  safe radius), and down at the plunge feed for the way from there alone. Where the hop is
  not clear (the shank or holder in the stock, the ball taking stock by rapid) or the piece is far, the tool goes to
  the safe radius, rapids down to the lowest clear height over the piece and dives from there, as rotary flowline
  does; where that is not clear either the planned moves stand. No link cuts an unpicked face: the feed moves are the
  pass's own, and the hop's crossing, itself a feed move, is over the whole part and the stock. While the tool
  is offset in Y the lifts stand as planned (the shank and holder are checked over the axis).

### Vise jaws clamp left to right

- Fixed: a new vise setup draws and checks its jaws at the block's X faces, fixed jaw on the left, as a real vise sits on the Z1. Saved projects without a jaw orientation keep the old front/back jaws, so their G-code and warnings do not change. The jaw orientation is a field of the setup's holding (`orientation`: `x_left`, `x_right`, `y_front`, `y_back`).
### Test fix: the rolling-ball pencil check no longer counts a pass's way in as a jump (2026-12-19)

- `op_impeller_rolling_ball_pencil_along_the_roots` failed with "jumps 6 6 34 24" since c71b69e8
  (a rapid down into stock is left out and the pass comes in from the safe radius at the plunge feed).
  Its "jumps" are feed moves whose tip goes more than 1 mm, meant to catch a pencil that jumps between
  roots; the ways in are such moves now (24 and 34 of them on the picked blade sides, 6 of 1 mm each
  unpicked, all straight down the tool's axis at the plunge feed; none before c71b69e8). They are no
  longer counted; moves that are not along the tool's axis still are, and the other checks (lines,
  left on the roots, gouge) are as they were. No change to the app. Its side effect, found here: the
  picked flowline's machining time went from 134 s to 252 s (foot) and 148 s to 319 s (rolling ball),
  the ways in at 60 mm/min from the safe radius.

### Fix: a rotary flowline's progress wheel no longer goes back at its shank check (2026-12-19)

- Since the shank reach check (2026-12-18) the wheel of a rotary flowline filled to nearly full over
  its passes and then began again from empty for the check ("shank reach" was told from 0 to 1000 of the
  operation), so `long_steps_of_a_plan_tell_how_far_they_have_got` failed with "back from 976 to 0".
  The flowline's own work now stands for the first 800 per mille of the operation (its surface to 280,
  its passes to 800; over both sides, all the sides' surfaces first, then all their passes) and the check for the last 200 (the stock cut to 830, its moves tested to 900, the
  path made again to 1000), so a step never goes back. The plan, its toolpaths and the page are
  unchanged.

### Fix: the Part pane's turn buttons turn the part again (2026-12-19)

- X, Y and Z -90° and +90° in the Part pane did nothing since v9.12.0, when the setups could be dragged
  into a new order (67400904): the function that moves a setup in the tree took the name of the one
  that turns the part about an axis, so the buttons called the reorder with the wrong arguments and
  nothing changed. It returned a Promise, which is truthy, so each press also committed an unchanged
  project: an empty undo entry. The reorder is now `reorderSetup`, and the turn works as before. The
  core path of usereye (the fast gate too) now turns the part with Z +90° and checks that its X and Y
  sizes swap and that Ctrl+Z takes the turn back.

### Fixed: 4-axis feeds never pass the machine's cap (2026-12-19)

- On a Makera Z1 (controller cap F4000) Mar's impeller, a rotary parallel finish with the circular pattern,
  was written with F up to 6364 (today's engine), and `marcam run` warned that the feeds pass the cap. The
  post never held F to the profile's `max_feed` (only the default feeds of new operations and the estimate
  did), so a turn alone, which the Z1 reads as deg/min, went past it at a small radius. The post now holds
  every F it writes to the machine's cap (G93 inverse time excepted), so the G-code asks the controller
  only for what it does; feeds under the cap are written as before. Times are unchanged (the estimate
  already used the capped F), and the warning, which still says the planned feeds are higher, is truthful.
  The cap also survives a machine saved as JSON and imported again. The knob's Z1 goldens (`knob_1_profile`,
  `knob_3_parting`) change in their F words only: 420 and 60 words that read F4192 to F7123 now read F4000
  (the same moves).

### Test: usereye's Space check says what the playback was when it fails (2026-12-18)

- usereye's "playback operation marks" check that Space plays and pauses failed in the full runs of
  b79392a and e4534b5 (`{"p1":false,"p2":true}`: the first press did not leave the playback playing,
  the second did) and passed on its own, with four sections at once, with twenty busy loops beside them,
  after the sections that come before it in the shard, and with the playback's speed left at x1000. Its
  cause was not found, so nothing in it is changed; its message now carries the playback's state (session,
  expanded, open, busy, swapping, playing, place, segments, speed, stock, resim, idle, focus), so the next failure shows it. No change to
  the app.

### Test fix: usereye's 4th-axis tapered groove check turns the playback's stock on (2026-12-18)

- usereye's "a groove by a tapered ball on the 4th axis, played" failed in the full runs of b79392a and
  e4534b5 with `solid: false`, no tiles, and its wait for the playback with its stock giving up at the
  5-minute cap. Not a load failure, and not the software GL it reported (that only says the exact stock
  view is skipped, as it is in a run that passes): the playback keeps view toggles of its own, remembered
  in the browser (Mar, 2026-12-11), and "the cut piece carried on", the section before it in the shard,
  ends with the playback's Simulated stock toggle pressed off. The check pressed the toggle in the
  planning view, which the playback does not take from, so the playback opened without a stock. Run
  after that section it failed the same way with no load at all; on its own, with no toggle left behind,
  it passed. The check now turns the toggle on in the playback once it is open. What it checks (walls,
  foot) is unchanged. No change to the app.

### Test fix: usereye's tapered-ball channels check waits for the stock's numbers (2026-12-18)

- usereye's "tapered ball in narrow channels" read the results' "Simulated stock" line at the end of the
  playback while it still said "(not simulated yet)" (the full runs of b79392a and e4534b5). The app was
  right: the batch simulation of the stock runs on its own after the plan, in the background, and the
  line fills in when it is done; with twenty busy loops beside four sections (reproduced) it was not done
  2.5 s after the playback ended. The check now waits until the line has its numbers before it reads it,
  and turns the Simulated stock toggle on in the playback's own view (the playback keeps toggles of its
  own, remembered in the browser, so one an earlier section left off can stay off there). What the check
  looks for is unchanged. No change to the app.


### Stock: handles to move and turn it (Mar, 2026-12-18)

- New: the Stock's handles in the 3D view are chosen by a Handles row in the Stock's pane (Size,
  Position, Rotation, where the stock has them). **Position**: three arrows through the middle of a
  block (its middle X, middle Y and top Z, new fields Position X, Y and Z, scrubbable), of a stock from
  a file or a carried piece (their Offset). **Rotation**: a ring about the axis of a square, hex or
  rectangular bar on the 4th axis (its Turned field), and three rings on a carried piece (its X, Y and
  Z angles). A position snaps to 0.1 mm and a turn to 1 degree; Shift: 0.01 mm and 0.1 degree, with a
  tenth of the pointer's travel and no jump when Shift goes down or up mid-drag. The fields follow
  live and the stock is drawn from them; one edit and one plan on release. No new project fields:
  a block's position is its `min` and `max`, a bar's turn its section `angle`, a file's and a
  carried piece's their `offset` and `rotate`, so old projects load unchanged and planning, the
  simulation and the NC export already follow them. Not supported: turning a block about Z (the
  engine's blocks are axis-aligned: the Part's quarter turns swap its sides), moving a bar along
  its axis (its front stays at X0; the Part's X handle moves the part in it) and turning a round bar
  (nothing to see).
### Surface finish: a step to rest material is not a scallop

- Fixed: the Surface finish view (and `marcam surface-finish`) no longer counts the step to stock
  the tool can't reach (a root fillet, the end of the op's range, roughing's leave) as a scallop.
  Beside such a step every site within 1 mm read about 0.3 mm (on Mar's impeller 60% of sites read
  over 0.1 mm for a true cusp near 0.008). The scallop is now a cusp's prominence between two
  valleys; the step reads as Uncut, and the cut surface beside it shows its true cusp. A coarse
  cusp over 0.1 mm is still measured.

### Rotary parallel on picked faces: stay on them (2026-12-18)

- A rotary parallel (or rotary finishing) on picked faces no longer reaches an unpicked face beside
  them: on op_sculpt's revolved band, 9 of 9033 poses touched the shoulder beyond it, 2.65 mm onto it
  at X -9 (a plunge at the band's end with the ball's side against the shoulder). It is 0 now. As the
  flowline's, the ball (or a tapered ball's tip) is on the picks only where its side also stands clear
  of the unpicked faces beside them; a point that would stand against a wall is held off it by a hair
  along X where the pass still cuts what is up to the wall, and lifted only where no such point is
  clear. A flat end mill or a bull nose is not checked, as there. The poses on the part: 8945 of 9242
  (9033 of 9314 before; the band's end ring, 414 feed moves at X -10 on the picked band alone, is
  cut held off the wall now: 64 at X -10, 157 just short of it, 20 before).
  `rotary_parallel_strict.rs` (about 20 s, in `--fast`); usereye "rotary parallel stays on the
  picks".

### Rotary wall on picked faces: stay on them (2026-12-18)

- The rotary wall finishing on picked faces no longer cuts outside the picks. With only the
  impeller's hub picked, 56 of its poses touched the blades' end faces facing the walls and 2 off
  the axis, and upright over the axis it ran along the blades' end faces only (1640 of its 9039
  poses, none on the picks); with a blade's side and the hub picked, 49, 2 and 1214 poses. With a
  blade's wall picked on Mar's own part and the tool 4 mm off the axis (the Y offset), 5 poses ran
  1.41 mm off the picked wall at the blade's outer end. The ball's side is now kept clear of the
  part's other faces beside the picks, as the flowline's is (no pose may touch an unpicked face; a
  flat end mill or a cone is not checked, as there), at the tip each move goes to: over the axis,
  off it and turned to face the wall, and the low links between passes, which ran along a blade's
  end face, are dropped for a lift to the safe radius where they would touch it. What is cut on
  the picks stays as it was (the poses on the part within 3% of before, as the ball's side is let
  touch a convex edge of the picks, where the picks meet the part's top). The hub alone picked
  still finishes its floor facing the walls and off the axis (within 2% of before, 6% off the axis facing
  the walls, without the poses on the blades' end faces); upright over the axis it has no wall to follow, so it plans
  nothing and warns. A wall and the hub beside it picked still cuts the hub's floor passes
  facing the walls and off the axis (within 5% of before); upright over the axis it only ever cut
  the walls, and still does. `rotary_wall_strict.rs` (the cases that failed before: the hub alone,
  and a side with the hub, over the axis and facing the walls) and `rotary_wall_coverage.rs`
  (the poses on the picks, a blade's side and all of them, over the axis, off it and facing the
  walls, and a side with the hub off the axis), on the impeller (op_impeller).

### Rotary flowline on picked faces: no rub at the picks' edge (2026-12-17)

- The rotary flowline on picked faces no longer rubs an unpicked wall at the picks' edge (a
  picked hub: the end shoulder and the blades' end faces). The picked-faces check confirms it:
  `flowline_picked_strict.rs` (the impeller's hub face over the axis and with both blade sides,
  a picked blade side, and the same part wound inside out; until 2026-12-17, 101 of 6916 poses
  off-pick, 9 with both sides).
- A pass point on the picks with the ball's side against such a wall (the last pass beside a
  blade's root) is held off it, to 0.02 mm clear, not dropped (dropping it left the strip along
  each blade root, 0.3-0.4 mm wide, with 0.05-0.16 mm on it); a pass end a ball's radius from a
  wall facing along X (a blade's end, the shoulder) is held off it along X. A ball over the
  convex edge where a picked blade side meets its unpicked top is not taken to stand against the
  top. A part's mesh wound inside out is read outward for all of this (before, the check was off
  on it); on one wound both ways no convex edge is let through (less of the picks may be
  finished, nothing past them is cut), and the planner and `marcam check-picks` warn of an open, inconsistently wound or
  inside-out mesh.
- `marcam check-picks` also reads the stock to leave along an indexed operation's tool axis, not
  the part's Z.

### Rotary flowline no longer rapids down into stock at a pass's start (2026-12-18)

- Mar's impeller: the same flowline (before and after its shank was kept out of the stock) began its passes
  with a rapid to 0.5 mm over the start whose ball took stock the passes beside it, or before it, left
  (5 "RAPIDS THROUGH THE STOCK" in `marcam run`). Each rapid down to below the safe radius is now tested
  on the stock as the moves before it leave it, with the ball 0.5 mm wider for the simulations' own cells,
  whether or not any move is left out for the shank. One that takes stock is left out, the tool stays up,
  and the move after it comes in as a move after moves left out does: from the safe radius by rapid to the
  lowest height clear of the stock, then at the plunge feed with the shank and holder clear (the ball may
  cut on the way down). A flowline with no rapid down is as planned.

### Rotary flowline no longer drives its shank into stock (2026-12-18)

- Mar's impeller: a rotary flowline with a 2 mm ball (6 mm of flutes) on the blade sides planned 55 moves
  whose 3.2 mm shank went up to 0.36 mm into the stock the roughing left beside the blades ("HOLDER/SHANK
  COLLISION", "T2 needs 6.4 mm of flutes"). Flowline now tests each cutting move against the stock the
  operations before it left, as the other finishes do, and leaves out the moves its flutes cannot clear:
  the pass is broken there, the tool goes up, and a warning gives the number of moves left out and the
  flutes that would reach them. That stock stays uncut (a longer tool reaches it). The tool comes down
  again over the next move it keeps by a rapid to the lowest height (over the start, or just over the stock beside it) where the ball (0.5 mm wider, for the
  simulations' own cells) takes no stock and the shank and holder are clear, then at the plunge feed with
  the shank and holder clear all the way (the ball may cut on the way down, as the passes' own entries
  do); where there is none the move is left out too and a warning says so. A rapid down that comes after
  moves left out is left out too, with the tool where it is: the move after it comes in by the way in to
  its own start (a plunge from the rapid's end, to the plunge's end), so no feed move ends in the air. A lift that takes stock goes up the length of the flutes at the plunge feed. The passes,
  picks, Y extents and sides are as planned; a flowline whose shank is clear of that stock everywhere is
  unchanged. The flowline is planned as before and the clearing is kept in the plan cache for the
  moves before it: an edit of an earlier operation clears the flowline again, the flowline itself is
  not planned again.

### Test fix: live-picking colour check ignores path hidden behind the part (2026-12-18)

- usereye's "live picking" check (each picked operation's new path drawn in its own colour) failed on
  the pocket at 0.38 against 0.4. The app drew the pocket's path correctly, in the operation's colour;
  from the iso view most of a 3 mm deep, 6 x 6 mm pocket's floor path sits behind the pocket's own
  walls, so no one could see it. The check now samples only the points of the path that are in line of
  sight (a ray from the camera to the point meets no part surface first). The 0.4 threshold is
  unchanged. No change to the app.

### The tool list: remove a tool, drag tools into a new order (2026-12-18)

- Mar: the tool list needs a remove button per tool and drag-and-drop reordering, with the tool
  index renumbered. In the tree's Tools list of a setup each tool has a ✕ and can be dragged.
  Dragged into a new order, the tools take the T numbers the list held, in that order (the first
  listed gets the lowest), and every operation of the project (its tool and its rest tool), each
  setup's tool list and the "has no number" marks follow, so the NC files' T words follow too.
  ✕ takes the tool out of the setup; it is refused, with the operations named in the list, while an
  operation uses the tool. A tool no setup lists any more leaves the project and the tools
  numbered above it move down one, so the numbers have no gap. The finish test's tool and an
  operation being added or retyped follow a reorder too. Tools > Tool numbers is unchanged.

### Setup tabs (Kiri:Moto set K8, 2026-12-18)

- A setup can hold tabs for all its cut-outs: a number of them evenly round the part, and tabs
  at points beside it, each with a width and a height. An outline round the part, or an outside
  contour cut down to the part's bottom, leaves them unless it has tabs of its own. 3D roughing's
  cut-out cannot (its passes clear beside the part), and its program says so. An outline that
  stops above the part's bottom (on a block fitted tight, at the vise jaws' top) does not cut the
  part free and leaves none: its program says so, and suggests a roomier block or its Bottom down
  to the part's bottom. In the app: the
  setup's Tabs line in the tree (vise setups), its count, width and height; while it is open a
  click on the part's side places a tab there, a click on one removes it. The tabs are drawn on
  the part as small magenta boxes (their width along the side, their height up from the part's
  bottom) whenever the setup has them, brighter and seen through the part while the Tabs line is
  open.

### Surface finish view (2026-12-17)

Mar: "add a surface roughness estimate similar to material left, so you can visualize the
expected surface finish based on the actual tool paths".

- A new view toggle, Surface finish (key F), beside Material left (one or the other): the
  simulated stock coloured by the scallop (peak to valley) the planned toolpaths leave between
  passes, with a legend: 0.005, 0.010, 0.020, 0.050, 0.100 mm and over (the finish test's grades
  5, 4 and 3 are the first three), Uncut (more than 0.1 mm left all round) and Overcut (fuchsia,
  as in Material left). It is measured on the exact stock, so it follows the real stepover, the
  tool's shape and lean, the surface's slope and the 4th axis's wrap. Ra is about a quarter of
  the scallop.
- `marcam surface-finish <project> [--picks <ids>]` measures the same on the CPU: the spread over
  those bins, percentiles, an Ra estimate, and the uncut and overcut share of the part (or of the
  picked faces).

### Reorder the setups by dragging their lines (2026-12-18)

- Mar: drag and drop to reorder setups. A setup's line in the tree is dragged onto another's (a line
  shows above or below it; the upper half of the line is "before"). Each setup keeps its operations,
  stock, part and work zero; the order is the project's (so the NC exports', the plan's, the saved
  file's) and Edit > Undo puts it back. Nothing is planned again.
- A setup that continued from "the one before" keeps continuing from the setup it did (named now,
  unless it is still just before). A move that would leave a setup continuing from one after it (or
  the first setup continuing from anything) is refused: nothing moves and the status line says why.

### Rotary flowline: Y extents, with handles in the view (2026-12-17)

- Mar: "flowline should get definable Y extents using gizmo handles". Rotary flowline has a new
  field, Y range [from, to]: the Y the tool's centre line may be at, off the axis. Each blade
  side's Y and the turns that face the walls stay inside it, a side it leaves out of reach is
  left out (said in the warnings), and any stretch still outside is left out, the tool lifted
  over it: nothing is cut with the tool outside the range. Empty (the default): no limit, the
  toolpaths as before. Over the axis the tool is at Y 0, so a range without 0 is refused there.
- While the operation is selected, the range is drawn as two faint planes across the bar, with a
  green handle each past the part's free end: drag them (0.1 mm steps, Shift for 0.01 mm), one
  plan on release; double-click a handle for no limit.

### Workholding test reads the warnings bar (2026-12-18)

The workholding section was the one check still reading only the summary after the warnings moved to the bar under the views, so it no longer found the "free of what the jaws hold" sentence; it now reads the summary and the bar together as one text, as the other sections do. Tests only.

### Several picked ovals in one face or pocket are two regions again (2026-12-17)

The K4 set merge in `one_area()` swept every pick at one top and depth into one region even when their outlines stood apart, so two picked ovals 8 mm apart pocketed as a single area and the grip test saw none; picked regions now merge only when their outlines touch or overlap, keeping the K4 "one area" merges for faces that meet.

### Every 3-axis op plans on a rotary setup again (Trace) (2026-12-17)

The indexed test plans every 3-axis operation on the rotary knob setup; Trace follows picked edges and has none by default, so it said "pick the edges to follow". The test gives Trace an edge to follow, as the SolidCraft adapter test does. Tests only.

### SolidCraft adapter test gives Trace an edge (2026-12-17)

The adapter test plans every offered operation on the knob; the new Trace follows picked edges and has none by default, so it said "pick the edges to follow". The test now gives it one edge, as the registry's own test does. Tests only.

### Outline keeps its holder out of the stock (2026-12-17)

The nightly full run full-35 found Outline, with its Bottom left empty, cutting the knob on its bar down to the part's lowest point: 20 mm below the bar's top with a 3.175 mm flat whose holder starts 14.5 mm up, so the holder went up to 6 mm into the stock on 819 moves. With no Bottom set, Outline now goes no lower than its tool reaches before the holder (or a shank wider than the flutes) comes within 0.5 mm of the stock, and a warning says where it stopped and that a Bottom, or a longer stickout, takes it lower. A Bottom you set is kept as it is.

### e2e knows Outline and Trace (2026-12-17)

full-35's e2e went red twice on the new Kiri:Moto operations: a vise setup's 3-axis types now include Outline and Trace, and Outline takes no picks (the part's walls at every level, nothing picked), as the engine's own picking test already says. The checks say so now. Tests only.

### The tests read the warnings and errors bar (2026-12-17)

The nightly full run full-35 went red in usereye (six "... clean" checks: the pockets, the slot, the thread mill's boss, the finish test, a flowline on picked faces) and in e2e (the Carvera's rotary feed cap): since the warnings and errors moved to the bar under the views, the verifier's line, gouges, holder collisions and the machine limits are no longer in the summary those checks read. They now read the summary and the bar together, as a person sees them with the bar unfolded. The app is unchanged; the Carvera's warning reads as before ("A turns at up to 5209 deg/min; the axis tops out at 1800 deg/min"). Tests only.

### Drilling: mark only and a dwell (Kiri:Moto set K7, 2026-12-17)

- Drilling has two new fields. Mark only spots each hole to a set depth in one pass, for a spot
  or centre drill before the drill, or holes to drill by hand. Dwell holds the drill at the
  bottom of each hole for some seconds (G4, or G82 when written as a canned cycle).

### Rotary flowline on both blade sides: no gap down the middle of the floor (2026-12-17)

Mar: "flowline finishing with both offsets looks pretty good but it leaves a gap in the middle". Each side's passes ran from its wall's top to halfway between its channel's edges in its own A; off the axis the ball's centre is well round from the A it is under (more on the floor than at the blades' tops), the other way for the other side, and each side sees the blades a little differently. On Mar's impeller-15 (both sides, a Y offset of 2, a 2 mm ball) that left 8 to 17 degrees of every channel's floor between the two sides' last passes, 0.8 to 1.1 mm. Both sides now aim at one middle, the mean of the two sides' own, as the ball's centre is round the axis, each half a stepover past it: the widest gap left between passes there is a pass's own spacing (1.6 to 2.9 degrees), no cut into the part, planned in about 35 s (about 55 s before: each side's surface is sampled before any passes). No new setting. `tests/rotary_flowline.rs` (`both_blade_sides_meet_in_the_middle_of_the_floor`: the finned hub 4 mm off, an 11 degree gap before) and usereye's "flowline both blade sides meet in the middle".

### Ring finishing (Kiri:Moto set K5, 2026-12-17)

- 3D parallel finishing has a new pattern, rings: passes stepping in from the edge of the area
  (the X and Y ranges, or the faces picked), each following the surface, the next reached
  without lifting. A pocket's floor or a round area is finished with no row ends at its walls.

### Pocket areas (Kiri:Moto set K4, 2026-12-17)

- A pocket's picks at one top and depth are now one area, cleared as one, instead of each
  cleared on its own: faces side by side too narrow for the tool alone are cleared together.
- An edge loop can be picked for a pocket: the area inside it, down to its height.
- New pocket fields: Expand area (grow or shrink the area), Smooth area (round its corners),
  Walls only (the lap round the walls alone) and Finish cut (the lap before the walls' that far
  in, so the last lap takes exactly that much).

### Trace (Kiri:Moto set K2, 2026-12-17)

- A new 3-axis operation, Trace: follow edges picked on the part, open or closed, at any
  heights. The tool runs on the edge, beside it (inside or outside a closed edge, left or right
  of an open one) or clears inside a closed edge. It goes down level by level from the edge's
  top, or along the edge's own heights (a sloped chamfer's edge engraved or deburred). The
  offset from the edge, an offset up or down, and a cut-through past the depth can be set.
- Every edge between two faces of the part can now be picked, at any heights: a click near an
  edge picks the nearest one, and it lights up when picked.

### usereye's warnings bar: read off the fixture's own results (2026-12-17)

Under load (another thread's fast gate) "the warnings and errors bar" once saw "1 warning" on its clean pocket. It was not the pocket's: the fixture is given while the page's startup knob still plans, and the knob's results (1 warning: its feeds over the controller's 4000 mm/min cap) landed while the file was being read, the page at rest, so the test read them before the pocket's own plan came. Made certain by holding the project's parse 8 s: the old wait read the knob's warning, the new one the pocket's "0 issues". The section now waits for the file to be the one opened and every program shown to be one of its outputs, and a failed badge check prints the bar's entries and whose results they are. Test only; the app is unchanged.

### Outline (Kiri:Moto set K1, v9.2.0)

- A new 3-axis operation, Outline: the part's walls cut with the side of the mill at every
  step-down, with nothing to pick. Each level follows the part as it is at that height, so a
  drafted wall or a foot fillet is followed down and never undercut. It cuts round the outside,
  round the holes and pockets, or both, in one operation. Through-holes or pockets can be skipped.
  A wide cut-out adds passes further out for deep cuts, the tool ramps in along the wall instead
  of plunging (a small hole it plunges), and tabs can be left at the bottom. It comes down only
  where it has already cut, so no rapid goes into the stock. On a vise, where the tool round the
  part would pass the block's sides, it stops at the jaws' top unless set lower.
- A new op test part, `tests/fixtures/op_tests/kiri_set.scad`: a small Gridfinity-style bin
  (drafted wall, foot fillet, filleted pocket, dome, two through-holes, an open slot, a sloped
  corner chamfer) for the Kiri:Moto set's operations, with its project beside it.

### 3D roughing: cut-out pass, inside only, skip through-holes (Kiri:Moto set K3, 2026-12-17)

- 3D roughing on a vise has three new options. Cut-out pass ends the roughing with a pass round the
  outside of the part at every level, so the side walls come out clean without a separate contour.
  Inside the part only clears just inside the part's outline seen from above, not the stock round
  it. Skip through-holes leaves the part's through-holes uncut. They work with the zigzag and the
  adaptive patterns.

### Rotary flowline: Face the walls with a typed Y offset (2026-12-17)

Mar: "'face the walls' doesn't seem to vary Y". On blade sides, Face the walls worked only with the Y offset worked out (0); with one typed it was silently off: Mar's impeller-15 flowline over both sides at a Y offset of 2 wrote only Y2.000 and Y-2.000. A typed offset is now each side's Y to start from, as rotary wall finishing takes it, and Y varies from there (that impeller: 11,416 different Y words, no cut into the part; it gets the larger planning budget facing the walls needs). Off, it is one Y for each side as before. `tests/rotary_flowline.rs` (`facing_the_walls_varies_y_from_a_typed_offset`) and usereye's "flowline facing the walls from a typed Y offset".

### No "Generate to plan" card while an opened project plans (2026-12-17)

Opening a project showed a dashed card over the 3D view, "Opened <name>. Generate to plan its toolpaths." with a Generate button, until the background plan finished (25 s on Mar's impeller-17), though the plan had already started by itself. With Update automatically on the card no longer shows; with it off the card stays, as the way to plan (usereye's "saved with its toolpaths": no such card at any time while the plate opens).

### Warnings and errors in one bar under the views (2026-12-16)

Mar asked for all the warning boxes to go somewhere else: at the bottom, under an accordion, its badges the number of warnings and errors, the list when it is opened. The coloured boxes of the results (the verifier's line, the machine limits, cuts into the part, the planner's warnings, the holder check's near miss or collision, overloaded bites, rapids that graze or go through the stock) are now in one bar under the 3D view. Folded it is one line: a red badge with the number of errors, an amber one with the number of warnings, or a green "0 issues". A click opens it to every box as before (their entries, their folds and their links into the playback); another folds it again. The plain lines (the program, its lines and tool, the estimated time, the gouge check's and the simulated stock's numbers, "Machine limits: OK", "Holder/shank check: clear") stay above the view. usereye's "the warnings and errors bar", in light and in dark, in the fast suite.

### "Include toolpaths" saves them after a project is opened again (2026-12-16)

Mar saved a regenerated impeller-15 with Include toolpaths and it planned everything again when reopened: the file held no toolpaths. A project opened again in the same page has its operations reused by the planning worker, which told the page only the ones it planned, so the page had none to save. The engine now also tells the page each operation it reuses that the page does not already hold (usereye's "saved with its toolpaths": the plate opened again in the same page and saved, 6 of 6 operations kept; 0 before).

### No false "unknown parameter" for what the engine reads (2026-12-16)

The operation check (the red lines under the tree, `marcam ops check`) said "unknown parameter \"faces\"" for picked faces on 3D raster finishing, rotary finishing and rotary flowline, "unknown parameter \"flat_levels\"" on 3D roughing, and that rotary finishing's pattern "line" should be one of along or around, though the engine reads all of them. It now takes what the operation's own engine struct reads, so it cannot drift again; a key nothing reads is still flagged.

### The flip test part's pockets at a valid stepover (2026-12-16)

The flip test projects (tests/fixtures/flip) gave their pockets a stepover of 1.2, which the pocket reads as a fraction of the tool's diameter (0.05 to 1): the app said so in red, and Material left showed three strips left 0.5 mm or more on the pocket's floor. Now 0.38 (about 1.2 mm with the 3.175 mm tool); usereye's "material left in the vise" checks the floor has no such strips. Test parts only.

### A check of Material left on 3-axis vise setups (2026-12-16)

Mar asked whether Material left works for 3-axis setups as well as the 4th axis: it does, and usereye's new "material left in the vise" now checks it (with the GPU) on the plate example's vise block and on a flipped setup whose stock is carried from the setup before: the colours on the machined faces, the uncut stock's colour elsewhere, no overcut, the earlier setup's cuts shown, and the view settling. Tests only.

### The roughing-to-the-block-edge tests leave the workholding check's warnings to it (2026-12-16)

GitHub's full run full-33 went red in rough_edge.rs: since the workholding check (survey item 31) joined the jaw check, its warning that roughing a part only 2 mm smaller than its block leaves the gripped faces 0.2 to 0.41 mm thick below the jaws' top made the tests' "no cut into the jaws" fail. The plan is unchanged and the warning is right; the tests check cuts into the jaws alone. Tests only.

### V-carve offset loops and male inlay plugs (survey item 32, branch feature/survey-32-vcarve)

- A V-carve takes a Pattern (advanced): "raster", the default, rows across as before, or
  "offset", loops round the outline with each sharp corner traced down its bisector. On the test
  arrow (90 degree bit, 1.2 mm deep at most) the walls come out within 0.005 mm of the V's
  instead of 0.114 mm, in 4:43 against 6:58 on the Z1. Inlay "male" cuts the plug of the same
  outline, mirrored, to fit its pocket with a glue gap; a plug deeper than the bit's V is
  warned of when it is planned (its shank would rub the plug's walls).

### Dogbones and T-bones (survey item 49, branch feature/survey-49-dogbones)

- Shaped pockets and contours take Corner relief (advanced): None (the default, as before),
  Dogbone or T-bone. The tool cuts into each sharp inside corner its radius would leave round,
  so a square-cornered part fits: on the test plate with a 6 mm tool the corners left go from
  1.27 mm to 0.03 mm. The gouge checks leave the reliefs out: the simulation reports them
  apart ("corner relief, as requested: N cells"), and still calls any other cut into the part
  a gouge.

### Bull-nose cutters (survey item 41, branch feature/survey-41-bullnose)

- A flat tool takes a corner radius in the project (`corner_radius`, mm): the 3D finishes and
  roughing drop it as a bull nose, a scallop sets its stepover by dropping it on the part, and the
  simulation and gouge checks cut with it. Without one, as before. On the test plate with a dish
  (a 6 mm cutter, 1 mm corners, 0.01 scallop asked): as a square flat it leaves up to 0.38 mm in
  3:12 on the Z1; as a bull nose 0.056 (0.05 of it the dish's hollow, which the 4 mm flat cannot
  reach at any stepover) in 9:25. The stepover is measured only where the part is no steeper
  than 45 degrees and, faces picked, on them: walls and a part's sides in the range once made it
  about 0.02 mm (`op_block`'s dome finish over its whole range: 3.7 hours, now 15 minutes).

### Spiral, radial and morphed-spiral finishing (survey item 37, branch feature/survey-37-spiral)

- A 3D finish's Pattern takes "spiral", "radial" and "morph" besides the rows ("zigzag", the
  default, and "one_way", as before). On the test dome (3.175 ball, 0.3 mm apart) on the Z1:
  rows 11:39 (most left 0.018 mm), spiral 4:30 (0.020 mm; it stops at the largest circle in the
  range), morph 9:28 (0.010 mm), radial 36:01 (0.004 mm; rows as fine, 0.15 apart, take 22:01).

### Machining features (survey item 44, branch feature/survey-44-feature-layer)

- Projects may name machining features (STEP-NC-style, `[[features]]`) that several operations
  cut: when the model is replaced each feature is found again once, and picking it again
  updates every operation on it. `marcam features adopt|list|repick`. Engine and CLI only;
  projects without features are unchanged.

### Trochoidal slots in adaptive pockets (survey item 18, branch feature/survey-18-adaptive)

- An adaptive pocket takes Slots (advanced): Straight (the default, as before) or Trochoidal:
  where it must slot, trochoidal loops where there is room, half a stepover on a loop, at the full
  feed. On the test pockets full slots go from 123 to 5 mm and 41 to 5 mm, and cutting over twice
  the stepover from 161 to 25 mm and 50 to 24 mm, for 44% and 11% more time.

### Engraving onto curved faces (survey item 44, branch feature/survey-44-projected-engrave)

- Engrave and V-carve take "Project onto the part" (advanced, off by default): on a vise, the
  text or paths are cut their depth below the part's own face wherever it is (domes, arches,
  slopes), not below a flat top.

### Hole order and chip breaking (survey item 34, branch feature/survey-34-holes)

- A Drill takes an Order ("shortest": nearest first, then 2-opt; "as given", the default, as
  before) and a Chip break (mm; 0, the default, out of the hole after every peck as before): each
  peck backs off that much in the hole instead. On the test plate's 30 holes, 6 deep, 1 mm
  pecks: 4:47 becomes 4:04 on the Z1 (rapids 1:20 to 0:27).

### A stray copy of a test project gone from the repository's top (2026-12-15)

A 1 KB copy of survey item 21's project (`steep_before_after.marcam`, its settings only, an older one, with no part) came in at the repository's top with v7.25.0. Nothing reads it: the tests open `tests/fixtures/steep/steep_before_after.marcam`. Removed.

### A project says Opened once its tree is laid out (2026-12-15)

An opened project's setup showed its "Detected:" line (the holes and pockets found on the part) about 50 ms after the page said Opened, moving the setups below about 21 px under a click. Opening a project now waits for that line before it says Opened, so the tree no longer moves then (Mar: the tree steady). usereye's "the tree steady as times come in" measures from Opened again.

### 2D rest machining (survey item 43, branch feature/survey-43-rest2d)

- A Pocket takes a Rest tool (advanced; 0, the default, clears the whole pocket as before): it
  then cuts only what that larger tool could not reach (corners, narrow slots). On the test
  plate, a 2 mm cutter after a 6 mm one: 2:17 becomes 2:09 on the Z1 (the whole pocket already
  skips the stock the 6 mm cleared), nothing more left; on the op test block, 3:54 becomes 1:54.

### usereye's steady-tree check measures from the first plan (2026-12-15)

"the tree steady as times come in" measured from the moment the page said Opened, and on :8000 it once caught the setup's Detected: line arriving 50 ms later (21 px), before any plan had begun. It measures from the first plan's start to its times, which is what it checks. Tests only.

### The project tree no longer jumps as a plan's times come in (2026-12-15)

When an opened project's first plan landed, each operation's line grew to fit its time and wrapped onto a second line, so the setups below moved about 30 px half a second after Opened. A click aimed at a setup's name then took whatever had moved under it. Each line now keeps room for its time from the start, so nothing below it moves when the time comes in (Mar). usereye's "the tree steady as times come in" checks it.

### Contour walls (survey item 28)

(The toolpath survey's item 28) The 2D contour has new settings, each off by default (the contour as before): Ramp (down to each level along the contour itself, not plunged), XY passes side by side with their XY stepover, a Finishing pass (the levels leave that much on the wall, taken off in one pass at the full depth), a Spring pass, an Overlap past the start, a Tab ramp (tabs wider at the foot) and Open path (an open path traced on it). With them and no Ramp, Spiral takes each level down along the contour a lap from the level above; with both, the Ramp wins. On the survey's 40 x 20 block cut out on the Z1's vise: straight-down feeds into the stock 10 to none (the two left come down in the slot already cut), the wall finished by one 0.2 mm pass at the full depth, the tabs half as much again at the foot and as high, the groove on top traced as an open path; 2 min 16 s to 4 min 24 s for the extra passes.

### Corner rest finishing (survey item 33, branch feature/survey-33-corner)

- A 3D finish with a rest tool takes a Rest pattern (advanced): "parallel", the default, rows as
  before, or "corner": loops along the region the earlier tool could not reach, half a stepover
  apart, the last a pencil pass. On the test pocket (fillets 0.6 mm, a 1 mm ball after a 3.175
  ball) the rest finish takes 11:16 on the Z1 instead of 2 h 29 min and leaves 0.011 mm instead of
  0.022.

### Slot feed (survey item 48)

- Shaped pockets and contours take Slot feed (advanced): the feed's share on passes cut full
  width (a pocket's first loops at each level, a contour's laps, a Spiral's too), 1 as before.
  On the test plate, with the contour in a Spiral, full-width passes held at 600 with the rest
  at 1000 take 5:46 against 6:10 for everything at 600, with no plunges. (The survey's contour
  Ramp was left out: Spiral is the contour's way down, Mar 2026-12-15.)

### Workholding check and automatic tabs (survey item 31, branch feature/survey-31-holding)

- The jaw check also says when a cut leaves the part loose (cut right through with no tabs), when
  the vise grips only a thin band of the stock, and when a carried stock is gripped on a face the
  setup before cut away. A contour's Tab placement (advanced) "auto" moves its tabs clear of the
  corners and the start ("even", the default, as before): on the test L plate the tab that
  landed 2.0 mm from a corner is 4.0 mm from it.

### usereye lets an opened project's first plan land before it clicks the tree (2026-12-15)

usereye's sections that open a before/after project clicked a setup's name as soon as the page said Opened. Half a second later the first plan landed and each operation's line grew with its time, moving the setups below about 30 px, so a click aimed before that could land on what had moved there. The setup was never switched and the section waited out its 5-minute limit ("flip register" on the PC's full run, "feed guard" on GitHub's). They wait for that plan now. Tests only.

### usereye waits for File > New to finish (2026-12-15)

usereye read a new project's "No setups yet" 1.2 s after File > New, before the page had always finished it: at a retry's start under the PC's full load it was not there yet. It waits for it now (it shows in 1.3 to 1.7 s under load). Tests only.

### Thin walls cut on both sides a level at a time (survey item 44, branch feature/survey-44-thin-walls)

- A contour of several regions takes Order (advanced): Region, the default, cuts each to its full
  depth in turn, as before; Level cuts every region's level before any goes deeper. A thin wall
  between two regions (a tube's outside and its bore) is then never cut on one side more than a
  level deeper than the other: on a tube with 2 mm walls 12 mm deep, 1.5 mm instead of 12, for
  9 s more (4:31 to 4:40 on the Z1: each level comes in from above twice). With tabs, by region.

### Contour corners as arcs (survey item 26, branch feature/survey-26-corner-arcs)

- A contour takes Corners (advanced): Sharp, the default, as before, runs out to where the
  offsets meet at each corner it goes round and back; Round goes round them on an arc at the
  tool's radius, written as G2/G3: the same cut, a shorter path and no sharp turn there (no
  stop to change direction on a light machine). On a star with an L-shaped hole: the contour
  429 mm to 389 mm, 28 sharp turns to 16, 41 s to 38 s on the Z1.

### Links that stay down (2026-12-10, branch feature/survey-27-linking)

(The toolpath survey's item 27) Pocket, facing, contour, engrave and V-carve have a new setting, Links (`link`): `retract`, the default, goes up to the safe height between every loop, level, span and path as before; `stay_down` goes along the floor where the way is already cleared, comes down from where the last level ended, cuts an open engraving back along its groove, and elsewhere hops just over the cleared stock (up and down in rapid Z, across at the air feed), up to the safe height only where neither is sure or quicker. The same cut, clean NC. On the survey's 60 x 40 plate on the Z1's vise (`tests/fixtures/link_plate`), the whole job 30 min 41 s to 22 min 39 s: facing to the stock's edges round a boss 14 min 38 s to 7 min 50 s, a pocket round two islands 4 min 14 s to 3 min 54 s, engraved text 2 min 03 s to 1 min 42 s, V-carved text 6 min 03 s to 5 min 36 s, the outline with tabs 3 min 43 s to 3 min 38 s.

### usereye's continuing setup gets a facing with work to play (2026-12-15)

usereye's setup 2, continuing from the plate's setup 1, had a facing at its default 0.5 mm, the same as setup 1 had already faced: it so with a facing skipping what is already cut (3-axis rest-aware facing, 2026-12-13) it planned no moves, every time, nothing to play, and the playback check failed on every full run since. (Corrected: first written as sometimes.) The check sets that facing 2 mm deep first. Tests only.

### No red error when a new project is made while the view is still starting (2026-12-15)

File > New on a page just opened, the 3D view still being set up and the first plan's playback being drawn, showed "Cannot read properties of null (reading 'path')": the playback was dropped with the old project while its drawing waited for the view, and the drawing went on without it. It stops now (a full run's retry, on a busy machine).

### Coastline links (survey item 47, branch feature/survey-47-coast)

- 3D parallel finishing on picked faces takes Links (advanced): Lift (the default, as before) or
  Coast: from where a pass leaves the faces to where the next comes back, along their edge at
  depth where that is quicker than lifting. On the horseshoe test part 16:33 becomes 14:07, 900
  rapid lines 498.

(The toolpath survey's item 29, from Kiri:Moto) 3D parallel finishing has Skip flats (advanced, off by default: as before): its passes leave out the flats a flat finish already did (the waterline's Flat finish). On the test part with a hump and three flats the ball's finish takes 7:09 instead of 8:44, the block the same.

### Flat areas in 3D roughing and waterline (2026-12-10, branch feature/survey-29-flats)

(The toolpath survey's item 29) The waterline has Flat levels (off by default: as before): a level at the height of each flat area of the part too, so a flat between two levels is no longer left in a step. Its Flat finish finishes the flats too, at their height, in passes across them; the parallel finish can Skip flats, leaving them to it. (The adaptive 3D roughing already has a level at each flat, so the survey's roughing Flat levels was left out.) On the op test part's round pocket after the roughing: the waterline with both leaves 0.023 mm on its floor instead of 0.20; skipping the flats the parallel finish takes 815 s instead of 892 s, the floor the same.

### Waterline levels from a scallop (survey item 30, branch feature/survey-30-cusp)

- A waterline takes a Scallop (advanced; 0, the default, keeps its levels a step-down apart):
  each level as far below the last as the shallowest wall between them allows for that scallop.
  On the test dome and boss (3.175 ball, 0.004 mm) 63 levels in 22:46 on the Z1, against 86
  levels in 26:39 for levels 0.12 apart (the same worst scallop) and 103 in 32:52 at 0.1.

### Play pressed as the playback opens plays from its start (2026-12-15)

The small play button with the stock on opens the playback with its stock and plays it. Pressed while that playback was still being made (on a busy machine), Play took its clock from where the playback before had been headed, the end of the job: the playhead jumped to the end and stopped at once. And after a play had run out at the end, Play again went straight back to the end, the playhead never moving. A new playback now starts headed for its own start, and Play takes its clock from the place it starts at (full-31's rerun, the playback checks under load).

### Steep/shallow split for the 3D finish (survey item 21, branch feature/survey-21-steep)

- A 3D finish (`raster3d`) takes a Max slope (advanced; 0, the default, runs everywhere as
  before): it finishes only where the surface is at most that steep, and a waterline from a few
  degrees less finishes the steep sides. On the test dome (sides to 53 degrees, roughed the same
  in both, 3.175 ball, 0.01 mm scallop) the most left on the steep sides halves, 0.030 to
  0.015 mm, for 8 minutes more (31:24 to 39:48 on the Z1, the waterline 8:28). The parallel
  finish alone at a 0.0045 mm scallop reaches the same (0.014 mm) in 34:28, so on this dome the
  split is the dearer way to that finish. On a mould core with near-vertical walls (82 degrees)
  the split wins: 0.085 mm left (across the surface) in 45:42, against 0.21 mm in 42:16 for
  the parallel finish and 0.091 mm in 59:39 for the parallel finish tightened to match.

### The viewer monkey lets a carried setup close the playback (2026-12-15)

A carried setup with nothing planned in it closes the setup before's playback when its plan lands, by design, and the view's toggles go back to planning's. Landing late under the next action (seed 4 #34, an apply), the viewer monkey took it for that action changing the toggles (full-31 and its rerun, under load). The carry may now change the toggles and the playback. Tests only.

### usereye types rotary adaptive finishing's X range into the field itself (2026-12-15)

The usereye check that an X range typed for rotary adaptive finishing sticks opened Advanced only when the field read as hidden; below the form's fold it read as shown, Advanced stayed folded and the typing went to its title (full-31's rerun). It now opens Advanced and brings the field into view first. Tests only.

### Rest levels in adaptive 3D roughing (survey item 26, branch feature/survey-26-rest-levels)

- An adaptive 3D roughing takes Rest levels (advanced, 0: none, the default, as before): after
  its levels, more this far apart between them, each cutting only the terraces the levels left
  where the part rises above them (shallow slopes keep up to a step-down). On a low dome and a
  ramp roughed 3 mm a level, rest levels 0.5 mm apart take the cells left more than 0.5 mm from
  127,018 to 68,720 and the mean left from 0.94 to 0.37 mm, for 16:23 to 31:38 on the Z1; a
  0.5 mm step-down everywhere leaves the same (69,262, 0.37 mm) in 1 h 50 min.

### Short links in 3D roughing (survey item 16, branch feature/survey-16-links)

- 3D roughing on a vise takes Short links (advanced; off, the default, as before): a link to a
  cut under three tool diameters away rises only 1 mm over the stock left between them and goes
  across at the air feed (five times the cutting feed, at most 2000), not up to the safe height.
  On the test plate with 12 pins: 313 links to the safe height become 9; 9:54 becomes 9:14 on
  the Z1.

### Feed from engagement for 3D roughing (survey item 15, branch feature/survey-15-feedsched)

- A 3D roughing on a vise takes a Removal rate cap (`mrr_cap`, mm3/s, advanced; 0, the default,
  keeps the feed as given): each cut's feed is set from the stock it really takes, heavy cuts
  slowed to the cap, light cuts and air sped up to twice the feed. On the test dome (6 mm flat,
  F1500, heaviest cuts 212 mm3/s) a 120 mm3/s cap takes 4:36 on the Z1 against 3:41 as given
  and 5:02 for the whole operation slowed to F850 (the same peak load).

### Flank cutting of ruled walls (survey item 26, branch feature/survey-26-flank)

- Rotary wall finishing takes "Flank cut" (advanced, off by default): with a flat end mill,
  each blade face that is straight from hub to tip at every X is cut by the side of the tool in
  one pass along X, instead of waterlines with a ball. On the test part: 2 min 20 s instead of
  54 min 41 s, 0.015 mm left on the faces instead of 0.005.
- Fix (12-12): a flank pass that starts inside the part (not at its free end) comes down from
  the safe height at the plunge feed; it fed its first 3 mm at the cutting feed, over the
  machine's plunge limit (8 NC checker issues on the op test part `op_impeller`).
- Fix (12-12): no flank pass runs the tool into the part beyond the wall it cuts. On
  `op_impeller` the flat's side went 3.03 mm into the back disc at the blades' ends; each pose
  is now dropped on along the tool's axis and the pass cut short where the tool would hit (there:
  8 walls, up to 0.9 mm along X left uncut, with a warning); a wall it cannot reach at all is
  left out with a warning.

### Play starts where the playhead was put after Stock is turned off (2026-12-14)

With the playback opened with its stock, then Stock turned off and the playhead put back to the start, Play went straight to the end of the job instead of playing from the start (full-31's e2e). Play now starts from where the playhead was put.

### e2e turns the playback's stock off once it is open (2026-12-14)

The e2e playback check switched Stock off while the playback was still being opened with its stock, and the playback came up with the stock all the same (full-31, a timeout). It now waits for the playback, then switches Stock off. Tests only; the app showing Stock off over a playback opened with it, when switched that early, is noted as its own glitch.

### e2e expects the drill's counterbore wording (2026-12-14)

The e2e drill check expected "Pick a hole on the part"; since survey item 44 a drill takes a counterbore too and says "Pick a hole or counterbore on the part" (full-31). Tests only.

### usereye counts rotary deburr's plunges straight down only (2026-12-14)

Rotary deburr's Order check counted every move down at one X as a plunge: in a tour a run cut the other way goes down the fin's edge as A turns, and 26 plunges read as 4,967 (full-31). A plunge is now straight down, X and A still. Tests only.

### usereye reads the operation form as the UI overhaul draws it (2026-12-14)

Three usereye checks read the form as it was before the UI overhaul (full-31): rotary deburr's Order (under More, a segmented control, below the form's fold), a roughing's X range typed off the part (under Advanced, still folded: nothing was typed) and a parting's tool side (a segmented control, its select hidden). They now open the section, bring the field into view and read the control shown. Tests only.

### Descents fed by the stock (survey item 45, branch feature/survey-45-descent)

- 3D finishing, waterline, adaptive finishing, rotary wall finishing, rotary flowline and rotary
  adaptive finishing take Descents (advanced): Plunge feed (the default, as before) or By the
  stock: descents along the surface at the cutting feed, unless the tool's bottom goes into more
  than a finishing allowance of the stock as cut so far; those keep the plunge feed. The same
  moves. Item 33's pocket: 2 h 56 → 1 h 09; item 38's ridge, up and down the flanks: 20:38 →
  14:16, adaptive finish 25:16 → 20:06; item 3's blades: wall finishing 20:11 → 15:15, rotary
  adaptive finish 3 h 05 → 1 h 19.

### An NC export without the cut a facing or pocket skips is not written (2026-12-14)

- Since v7.14.2 a 3-axis facing or pocket skips what earlier operations cleared. A named NC export
  posts the operations as they were planned, so an export of such a facing without the pocket it
  skips (and with no export before it holding that pocket) would have rapided or fed through stock
  it took for air. Such an export is now not written: its row shows "⚠ not written" and says which
  operation to tick ("Tick pocket1 in this export or in one before it"). Exports run in their
  order, so splitting by tool (the pocket's export, then the facing's) still writes both. The
  setup's own NC files were safe: each holds its operations in the order they were planned.

### Rotary flowline passes on the picked faces themselves (2026-12-10, branch feature/survey-5-field)

(The toolpath survey's items 5 and 6) Rotary flowline with picked faces has a new field, **Passes**. `angle` is as it was: passes along the channels, stepped across them by a share of their angle, kept to where the tool rests on the picks. `morph` lays the passes on the picks themselves: a smooth field between the picks' two sides (their edge cut at its front and back, or their two edges), its level curves the passes, as many as the widest place needs for the stepover, so they run from one side to the other, cannot leave the picks and never cross. `geodesic` lays rings a stepover apart in from the picks' edge. The tool is turned to face the part as Lean says (smooth: the whole pass at once). On a twisted, leaning blade's side with root fillets (a 2 mm ball, stepover 0.4 mm): 1,461 moves with morph and the smooth lean against 2,636 by angle, at most 0.21 mm left against 0.31, 9.2% of the side with over 0.05 mm left against 9.9%, planned in 0.23 s against 1.5 s; nothing gouged. `angle` stays the default.

### A pocket can pick a pocket's floor alone: click the floor again (2026-12-14)

- On a pocket operation, a click on a pocket's floor picks the whole pocket, as before; a second
  click there now picks its floor face alone in its place ("Flat face at Z..."): the pocket is
  bounded by the floor's outline and cut down to it, not cleared as the whole cavity to its walls.
  A third click unpicks it. Hovering shows which one a click would take. (Mar picked this
  behaviour.)

### Adaptive 3D roughing over a flat plans again where it did before (2026-12-14)

Since adaptive roughing cuts a level at each flat floor (v7.15.1), a flat just under a step-down added a whole level more of clearing, and a roughing that planned before was refused as too fine (survey item 45's 45° ridge on its base). The step-downs are now spread evenly from the top to each flat and on down to the floor: each flat is still cut to its height, with no more levels than the step-down asks for.

### The gouge check between turned poses (2026-12-09, branch feature/survey-3-lean)

(The toolpath survey's item 10) Rotary flowline, rotary wall finishing and rotary adaptive finishing have a new field, **Pose check**. `ends` is as it was: the gouge check takes each turned pose where it ends, so a move between two clear poses that swings the tool through the part went unseen. `between` also checks the moves between: where the tool turns over 1 degree from one pose to the next, the move is cut into 1 degree steps, the tip and A going straight as the machine takes them, and each step is checked. On a square bar, a move from the middle of one flat to the next (A turning 90 degrees) shows 2.07 mm into the corner, where the check at the ends showed 0. On the twisted-blade test part, flowline on both blade sides with the per-point lean: 0.004 mm between its poses, unseen before; with the smooth lean nothing. `ends` stays the default.

### Side Y for each stretch of X on rotary flowline's blade sides (2026-12-09, branch feature/survey-3-lean)

(The toolpath survey's item 4) Rotary flowline on blade sides, its Y offset worked out, has a new field, **Side Y**. `one` is as it was: one Y for each side, the least that reaches what can be of the whole X range. `per_x` works it out for each 2 mm of X from that stretch's own walls, changing no faster than 0.5 mm a mm, the whole op's Y where a stretch has none. It is the Y the passes' points are found at, and the seed the turned poses start from (with Face the walls, Y already varies along the passes as the lean does). On blades leaning from 0 at one end to 28 degrees at the other, the tool upright: 16,799 → 15,471 moves and A's travel 9,570 → 7,848 degrees, no more left on the blades' sides. `one` stays the default.

### A smooth lean for the passes that face the walls (2026-12-09, branch feature/survey-3-lean)

(The toolpath literature survey's item 3) Rotary flowline on blade sides, rotary wall finishing and rotary adaptive finishing have a new field, **Lean**, next to Face the walls. `per_point` is the lean as it was: each point turned toward the wall on its own, as far as the part lets it, so on twisted blades with tight fillets A and Y could rock from one point to the next. `smooth` chooses the lean along the whole pass at once: near the wall's, changing as little as it can, A's turn capped, split only where nothing smooth goes on. On the twisted-blade test part (four blades twisting 2 degrees a mm, leaning 12 degrees, 0.5 mm root fillets, a 2 mm ball): flowline on both blade sides 15,727 → 12,516 moves, A turning back 304 → 184 times, the tool's rocking about its ball 5,619 → 1,104 degrees; wall finishing 1,674 → 465 degrees of rocking; adaptive finishing 109,694 → 86,481 moves, every wall faced. `per_point` stays the default until Mar picks.


### Fixed: a drill's canned cycle after its own tool change

- A drill operation set to write a canned cycle (on a machine that has them) that changed the tool
  first, as the first operation of a program does, wrote its holes as moves instead. It is now
  written as the cycle, after the tool change.

### Tests: scad_eye's light screenshot of a CRLF .scad is the light look (2026-12-14)

scad_eye's "a CRLF .scad" section took its light screenshot before it set the light scheme, and the test browser starts dark: scad_crlf_light.png and scad_crlf_dark.png were the same dark picture. It now sets light before the light shot, and checks that the two looks differ. Nothing in the app changes.


### A part's whole side clicked for a contour cuts the part out again (2026-12-14)

Since walls became picks for a contour, a click on the side of a part whose side runs its whole height (the oval grip block) picked a wall traced to its foot instead of the part's outline, and the cut-out no longer cut the part free (full-31's e2e). An outer wall over the part's whole height is now its outline again, cut out through. A wall that stops short of the part's top or bottom (Mar's Gridfinity bins, under their base's band) and every inner wall stay walls.

### usereye's path colours are looked at again until drawn (2026-12-14)

The three swatch-colour checks in "the view's paths and setups" went red under load (full-31's ubuntu usereye-4, and twice in another thread's runs) and passed when run again by themselves: 7 runs alone on the PC, light and dark, all green. They took one screenshot 1.5 s after the view turned. Each now looks again every second, up to 10 s, until every operation's colour is seen where its path is. Nothing in the app changes.

### 3D chamfer on a vise (survey item 42, branch feature/survey-42-deburr3d)

- A Chamfer with Edges "part" chamfers the part's own sharp edges that face up, at whatever
  height they are, with the V-bit's axis through each edge. The default (the outline at one
  height) is as before. On the test block (its top sloping 6 mm along X), a 0.5 mm chamfer: at
  one height the tip runs 0.5 deep at the high end and 5 mm in the air at the low end; on the
  part's edges it is 0.5 all along. Same time (1:19 on the Z1).

### Text size (View > Text size)

- View > Text size makes the whole interface larger or smaller: 90%, 100%, 110%, 125%, 140%, 150%.
  The menus, panes, tree, fields, dialogs and hints grow together; the 3D view keeps its own size.
  Keys: Ctrl+Shift+= larger, Ctrl+Shift+- smaller, Ctrl+Shift+0 back to 100% (plain Ctrl+= is still
  the browser's zoom). Remembered in this browser, not in the project; 100% looks as before.

### Two engine tests read the machine's own pause (2026-12-14)

full-31's engine-2 was red on both systems: `kinematics.rs` (the stop before a move that needs a second rotary axis) and `op_parts_survey44c.rs` (the hand tool swap on the Carvera) still looked for `M0`. Since v7.5.2 the Makera profiles pause with `M600`, which is what the programs write. Both now look for the machine's own pause. Nothing in the app changes.

### Adaptive 3D roughing takes a pocket's flat floor to its height (2026-12-14)

- Adaptive 3D roughing adds a level at each flat floor of the part that falls between two
  step-downs, so the floor is cut to its height plus the floors' stock to leave (Floors (Z), 0:
  to size), not left as much as a step-down high. On the wood Gridfinity bin the cavity's floor
  at Z-19.75 was left 0.625 mm high (the last step-down over it at Z-19.125); it is now cut at
  Z-19.75. Parts with no flat between step-downs plan as before.

### An OpenSCAD part with Windows line ends lists all its variables (2026-12-14)

A .scad saved with Windows (CRLF) line ends showed a wrong Variables list (Mar: "the scoop options are not showing up correctly"). On UltraLightGridfinityBins.scad, captions and group headings were a line or more off from their variables, and only 14 of its 22 variables were listed: Dividers_Y, the Labels group and both Scoop variables were missing. OpenSCAD's WebAssembly build reads the file's bytes as they are, and it lists a CRLF file wrong; the desktop OpenSCAD on Windows reads CRLF as LF. marcam now gives OpenSCAD the file with LF line ends, so the list is the desktop Customizer's: every variable before [Hidden], in its group, the comment above it as its caption. The .scad kept in a project is unchanged. A project saved before this fix with a CRLF .scad gets its list read again when it opens, and its values are kept.


### Facing (3-axis): handles for its area and its depth (2026-12-14)

- (Mar: "3axis facing should have handles to set full boundary as well as depth") With a Facing
  (3-axis) selected, the area it faces is drawn as a box in the view with a handle on each side
  (X start and end, Y start and end) and one at the bottom of the cut for the depth. Drag one: the
  box and the field under "Advanced: coordinates typed by hand" follow as you drag, and it plans
  once when you let go. Double-click an X or Y handle to go back to the whole stock.
- The facing has two new fields, X range and Y range. Left empty (the default, and every project
  saved before), it faces the whole stock top as before. Not used when a face is picked (its
  outline bounds it, and those handles aren't shown).
- Every operation's limit handles now snap like the stock's: 0.1 mm, and with Shift held 0.01 mm,
  moving a tenth as far for the same pointer travel, with no jump when Shift goes down or up. While
  a handle is held, nothing is applied or planned under it, even if you pause mid-drag.

### 3-axis facing and pockets no longer recut what earlier operations cleared (2026-12-14)

- A facing or a pocket after other cuts in the setup (in-process stock on, the default) only cuts
  where material is left at each of its levels: over an area an earlier operation already cleared
  deeper it goes up and over, or feeds straight through a short gap, instead of cutting air pass
  after pass. Each stretch comes down in the air beside the material. On the wood Gridfinity bin
  with its facing after the 3D roughing, the facing's moves at depth go from 992 mm to 308 mm and
  its plunges from 12 to 2 (4:44 to 2:08); the block left is the same. A facing or pocket with
  nothing cut before it plans exactly as before.

### A contour spirals down a wall (2026-12-14)

Mar: "have the end mill circle around the wall in a spiral". A contour takes Spiral: one continuous ramp down round its outline (at most the step down a lap, the same each lap) and then a lap at the bottom, instead of a lap at each level with a step down between. With tabs it ramps down to their top so, then goes level by level over them. Picking a wall turns it on; other contours keep their levels unless it is ticked.

### Walls found listed to pick for a contour (2026-12-14)

Mar: "I would want marcam to detect the edges / contours and add them to the pick list". Picking for a contour, the closed walls found on the part that are not picked yet are listed under the picked ones (Found:, outer walls first, longest first). A click on one picks it, as a click on the wall in the view does; hovering one lights the wall on the part.

### Walls picked for a contour (2026-12-14)

Mar's Gridfinity bin: "there is no way to mill these walls". A contour took only the edge loops of flat faces and the part's outline (cut it out), so a click on a wall picked nothing: the bin's outer walls between its chamfered foot and stepped lip (picked only as the outline, to below the part's bottom), the outer walls of the bin turned over and the walls of its pocket (a surface, or the pocket's). Now a closed vertical wall, outer or inner, is a pick for a contour: a click on it picks it (an entry "Wall Z.. (outer|inner, .. mm round)"), and the contour traces it with the side of the mill, from the stock's top down to the wall's foot. Several walls are worked in turn. Where the part hangs over the wall above its foot (the stacking lip's ledge over the bin's pocket walls, 1.6 mm), no straight cutter from above reaches under it: the contour keeps that far off the wall, as close as it gets without cutting the part, and says so. `tests/contour_walls.rs`, usereye's "walls picked for a contour".

### A contour keeps a radius off corners tighter than the tool (2026-12-14)

A contour's path was its outline's every edge moved over by the tool's radius and joined where they cross. Round a corner made of many short edges and rounder than the tool by less than that (a pocket's 1.1 mm corners for a 3.175 mm cutter), the moved edges crossed the wrong way and the path looped back out into the part: 0.35 mm into the corners of Mar's Gridfinity bin's pocket. Where the moved edges cross, the path is now the loop a radius from the outline, traced on a 0.02 mm grid: into such a corner only as far as the tool fits. Every other contour is as it was. `tests/contour_corners.rs`.

### Order: pieces cut in a short tour (2026-12-10, branch feature/survey-7-order)

(The toolpath survey's item 7) Rotary deburr, adaptive finishing and rotary adaptive finishing have a new field, **Order**. `nearest` is as it was: rotary deburr cuts its edges in the order it finds them, and the adaptive finishes go to the nearest chain of levels on the steep walls next, one at a time. `tour` plans the order as a whole: nearest next first, then runs of one to three pieces moved to where they add least travel, for as long as that shortens the tour. Rotary deburr's edges are also cut from whichever end is nearer, and A starts from the turn nearest where it is. On a bar studded with 48 small bosses (`tests/fixtures/studded_bar`), deburring their edges took 9 min 05 s (5 min 55 s of rapids); in a tour, the same cuts take 4 min 14 s (1 min 04 s of rapids). On the finned hub, the fins' edges take 1 s less, and the adaptive finish of its fins about the same (its chains were already well ordered).

### Fillet pencil pass: the rolling ball (2026-12-10, branch feature/survey-8-fillet)

(The toolpath survey's item 8) Rotary flowline on blade sides has a new field, **Fillet pencil finds**. `foot` is as it was: at each X the pencil pass goes to the first point past the wall no steeper than 45 degrees, one of the profile's points, and with picked faces there is no pencil pass. `rolling_ball` takes, at each X, where the tip's line down the wall and its line over the floor meet (the ball touching both), between the profile's points, the one nearest the X before; a jump over a ball's radius lifts the tool. With picked faces it runs where the ball touches them. On a hub with twisted blades and a 1.5 mm fillet at their roots (`tests/fixtures/filleted_hub`), a 2 mm ball leaves over 0.05 mm on 4.0% of the fillets instead of 11.9% (worst 0.069 mm instead of 0.080); with the fillets alone picked, 4.2% instead of 38.3%.

### The stock's size handles snap: 0.1 mm, Shift for fine (2026-12-14)

- Dragging a stock size handle in the view (a block's sides and bottom, a bar's length and
  section, a bar in a vise) snaps the size to 0.1 mm: the field and the readout show clean
  values. Hold Shift for fine adjust: 0.01 mm steps, and the handle moves a tenth as far for the
  same pointer travel. Pressing or letting go of Shift mid-drag doesn't make the size jump. As
  before, the stock is planned once, on release.

### Picked faces by contact in rotary finishing (survey item 2, branch feature/survey-2-contact)

- Rotary finishing and rotary parallel take On faces by (advanced; height: as before). By contact the tool counts as on the picked faces only where it rests on one of their triangles and on no other as high, so a ball no longer rolls on over a picked face's edge down a tangent fillet (as flowline and adaptive finishing already do, since v4.7.7-v4.7.10), and the moves between two points are tested along their length too. On the test pad (its flat top picked, 3 mm fillets round it) the finish stops at 13.40 degrees either side, the top's edge, not 13.86 (0.1 mm onto the fillet each side); 15:23 becomes 15:00.

### Rotary pocket seam (survey item 17, branch feature/survey-17-rotary-rough)

- Rotary pocket roughing takes Seam (advanced): over a full turn, where its levels join round
  the axis: at the A range's start (the default, as before) or on the part, where it stands
  highest. On the test bar (four pockets round it), 7:44 becomes 6:35 and 19 entries 14; a
  little more is left beside the rib the seam is on (points over 0.5 mm: 23,743 to 26,657).
- (follow-up) On a rib narrower than the tool the seam goes to the rib's middle, and a pass along
  each of its walls takes what the clearing left there: on the test bar 7:44 becomes 7:36, the
  clearing's entries 19 become 16 (plus 8 short wall passes), points over 0.5 mm 24,777 (over
  0.05 mm fewer than before: 55,062 against 55,663). With ribs wider than the tool (5 mm) it is
  5 s slower (5:50 against 5:45) and leaves less (27,640 against 29,696).
- (fix, 12-12) The passes along the walls beside a seam on the part no longer cut into a blade
  where the wall turns sharply round (op_impeller: 0.1 mm into a blade, now 0.0055 mm): they go
  cell by cell through what the level cleared.

### Fixed: a flipped setup's stock hid the part (2026-12-14)

A setup that starts with what the setup before left (turned over, or carried onto the 4th axis) drew
that piece as an opaque solid, so the part inside it could not be seen. It is drawn as any stock a
setup starts with: the light see-through tint and its outline (Mar: "it should just be an outline").
Its outline is the edges on its outside (the block's edges, a pocket's rim on its top, a bar's ends),
not the steps of the cut inside it.

### usereye's NC exports writes its file again into a folder of its own (2026-12-14)

Once in a survey ship's gate, "NC exports: written again from its line" found no new file within a minute, though the export's line said in sync (the page had written it). Chrome writes a download of the same name over the file by replacing it, and on Windows that fails when something still holds the old file. The second write now goes to an empty folder of its own, so nothing has to be replaced. If the file still doesn't come, the check reports what Chrome said of the download. The cause wasn't reproduced: a page download started 0, 7 or 12 s after its click always arrived (headless Chrome, CDP). Nothing in the app changes.

### G-code operation (survey item 50, branch feature/survey-50-gcode-op)

- A custom toolpath posted verbatim may be lines alone, with no moves: an M0 to stop and check
  a pocket before the cut-out, a coolant switch. They are written between the operations around
  it, in one program (it was refused: "no feed moves"). On the test plate one program takes
  4:19 against 5:21 for the two it took before.

### The stall watch also stops a grandchild started after its first look (2026-12-14)

`web/tests/stallwatch.test.mjs` failed again under load after v6.6.1: the frozen command's grandchild was still alive after the stop. v6.6.1 looked at the tree once and then kept stopping only what that look found; a child still starting when the stall was called started its own child after it (and past taskkill's own walk), so the grandchild was never looked for. The stall watch (`scripts/stall-watch.mjs`, the PC full run's) now looks at the tree again each round, by the parent links of every process it ever held (Windows keeps a dead parent's id on its children), until a fresh look finds none of it left (15 s at most). Nothing in the app changes.

### Arcs at one A in rotary finishing (survey item 26, branch feature/survey-26-arcs)

- Rotary finishing and rotary parallel take Arc fit (advanced, off by default: as before): runs of moves at one A that lie on a circle along the bar (a bead, a cove) are written as G2/G3 arcs in G18. On the test bar the program is 1,815 lines instead of 5,534, the same path and time (4:05). The checks and the time estimate read G18 arcs. Not yet run on a Z1.

### Tests: the resumed rays' check allows 0.002 mm across a tile (2026-12-13)

exact_same's check of rays stopped at a budget and resumed allowed whole 128 px tiles of the knob to take
the GPU's other answer within 0.001 mm; on the RTX 5080 they reach 0.00118 mm at budgets of 1,000 and
more, with or without a budget. Now within 0.002 mm (Mar, 2026-12-13: "allow 0.002mm"). The other checks
keep 0.001 mm.

### Fixed: a hand tool swap stops a Makera machine

- The stop before a tool swapped in by hand (a setup's `changer_slots`) was written as `M0`,
  which Carvera firmware ignores (it is commented out in its source): the program would not
  have stopped for the swap. Each machine profile now says its pause (`pause`): `M600` on the
  Carvera, Carvera Air and Z1, `M0` elsewhere; the "Swap slot" comment before it is as it was.
  The pause is not yet checked on a machine.

### Material left: no stray pixel of stock past the bar's edge (2026-12-13)

A ray of the sharp picture stopped at its budget and resumed could end, on its last stretch, both past its
budget and out of the bar. It was kept as stopped, resumed from beyond the bar where nothing holds its
point, and drawn as the stock there: now and then a pixel or a few on the stock's outline shown as stock
where the picture cast with no budget shows the background. A ray out of the bar is done, whatever its
work. exact_same holds the work scale at 1 for its resumed-rays check (the same rays stopped at the same
places every run) and takes several budgets (`--resume-budgets`).

### A job's tools fitted into a 6-slot tool changer (survey item 44, branch feature/survey-44-changer-fit)

- A setup's G-code options take `changer_slots` (set in the project file; no field in the app's
  setup form yet). With it a program using more tools than the changer holds (or numbers past
  its slots) is written for it: each tool change as its slot, the tools to load listed at the
  top, and a stop (M0) before each tool swapped in by hand, saying which tool comes out and
  which goes in. The tool wanted furthest ahead gives up its slot, never the one in the spindle.
  On a plate cut with eight tools on a Carvera: before, the machine check refuses T7 and T8;
  after, 2 hand swaps (3 for first in first out), the same toolpaths and time.

### More mesh features for picking (survey item 44, branch feature/survey-44-more-features)

- A setup's `features = "more"` (set in the project file; no field in the app yet) also
  recognises slots, steps and counterbores, and in indexed setups holes into the part's sides
  with the A index that turns each up. A counterbore picked fills both its bore and the drill
  from its floor; a side hole picked fills the drill's points and index. Without it, as before.

### Rotary wall finishing off the axis keeps its shank clear of the stock left on the part (2026-12-13)

Off the axis, the wall pass kept its shank and holder clear of the part, but not of the stock the operations before left on it. On the full-size test impeller its shank went through the 0.3 and 0.6 mm the roughings left on the blades beside the face it cut: 234 holder/shank collisions, up to 5.6 mm by the radial check. They now keep that much farther off: no collision there, the wall pass 18 min to 22 min, and a little less of the blades reached (points left over 0.5 mm: 922,100 to 951,429).

### The sharp picture's programs build quicker: a shorter hold at load (2026-12-13)

The first draws of the sharp picture's programs hold the GPU while Windows' shader compiler (FXC) builds
them: on Mar's impeller about 6.4 s in all as a new browser opens a project. Their arrays indexed by a
variable are gone (the extent's quadric and lines and the tool's profile as vectors, the part's walks by
skip links instead of a stack): the same sums in the same order, the same picture. On the RTX 5080 the
hold is now 5.7 to 6.0 s, the draws no slower.

### Text in a TrueType font (survey item 44, branch feature/survey-44-truetype)

- `marcam text-paths <font.ttf> --text "..."` (and `fontPaths` in the engine) turns text in
  any TrueType/OpenType font into outlines for a V-carve's or an engraving's paths: lower
  case, accents and every sign the font has, at a set cap height. marcam's own font is as it
  was.

### Choosing the roughing tools (survey item 26, branch feature/survey-26-tool-sequence)

- `marcam wizard tool-sequence` (CLI): given a setup's 3D roughing and the tools to choose
  from, tries every sequence (biggest first, the rest as rest roughing, ending with the
  smallest), times and simulates each, and writes the fastest that leaves no more than the
  smallest tool alone in the operation's place. Nothing changes unless it is run.

### Rotary wall off the axis no longer comes down by rapid into stock left by the operations before (2026-12-13)

The full-size impeller (stepped roughing, then rotary wall on the picked blade sides 15.7 mm off the axis) simulated with 15 rapids through the stock: each descent to a level came down by rapid to 0.5 mm over where the level starts, but the roughing could not reach under the blades' lean and left 0.15 to 4 mm there. Off the axis, the wall pass's descents now stop 0.5 mm over the stock as the operations before (and its own levels so far) left it, read on the radial stock map (what stands over a place along its ray counted as there, so on the safe side under an overhang), and feed the rest of the way at the plunge feed. On the impeller: 15 rapids through the stock and 2 grazes, now none; the wall pass 15 min 10 s, now 18 min. The pass is planned again when an operation before it changes. A test plans it on the bar as it comes (12 rapids through the stock before).

### Flip wizard (survey item 36, branch feature/survey-36-flip)

- `marcam wizard flip <project> --setup <id>` (and `marcam::wizards::FlipWizard`): a vise
  setup's cut-outs stop at the part's bottom, so the block below holds the part (no tabs), and a
  new setup takes the block turned over about X and faces it down to the part's old bottom. On
  the test block: the before cuts right through with 4 tabs (6:04, then the tabs cut off and filed
  by hand); the after is 4:13 plus 7:05 facing the turned-over block, no tabs, no hand work.
- Register (Kiri:Moto; `register = "dowels"`, off by default): two dowel holes through the block
  on the flip axis, beside the part, drilled in the first side (+0:45), and a check 1 mm into them
  as the flipped side's first program (1:09 with its tool change; it cuts air when the block is
  back where it was). Pins in them put the turned block back without relying on the vise stop.
### STEP import on SolidCraft's kernel of 2026-12-13 (branch feature/solidcraft-parts)

- The STEP reader's SolidCraft pin moves from `31a14ba` to `60935004` (SolidCraft main, 2026-12-13).
  On the test files, faces and bounds are unchanged except one: a hub floor that wraps around its
  surface (`wound_face.step`) is now made by the kernel itself, as two faces split by a seam,
  instead of being meshed from the file as one. Some curved faces take fewer triangles at the
  same chord (the knob 3,998 → 3,870 at 0.01 mm). Mar's impeller STEP keeps its 46 faces and size,
  but is now read as surfaces (the kernel cannot close the seams of one face, and one face is meshed
  from the file): 42,973 triangles at 0.01 mm instead of 442,519.
- The browser's STEP module grows from 18.5 MB to 28.4 MB (SolidCraft's kernel itself grew). It
  still imports nothing from the page.

### SolidCraft designs as parts, with their parameters (branch feature/solidcraft-parts)

- The engine side: `marcam_step::solidcraft` opens a SolidCraft design (`.sc`), lists its
  parameters (name, expression, value, unit, comment, favourite, user or model dimension) and
  configuration rows, and builds the part at new values. The part's faces are numbered as a STEP
  part's (face regions `s1`, `s2`, ...) and keep their SolidCraft names through a change; a value
  the design cannot take is a typed error and the part stays as it was. In the browser it is a
  module of its own, `web/pkg/marcam_sc.wasm` (96 MB, fetched only when a design is opened).
- `marcam-step` reads a design wherever a part file goes, built at `--param NAME=EXPR` and
  `--configuration ROW`; `replace-model` (CLI, MCP `replace_model` with `values` and
  `configuration`, Python with `names` and `solidcraft`) puts a design at new values in a project.
  The values changed and the row are kept in the model (`solidcraft = {file, values,
  configuration}`), and the project reopens at them. Picks follow their faces by name: a pocket
  made 5 mm deep instead of 3 stays picked (by its numbers alone it is lost); a pick whose faces
  are gone is looked for by its shape and reported (`by_shape`). Python (wheel with the `step`
  feature): `solidcraft_params`, `solidcraft_build`.
- The web app opens a design (`.sc`, `.solidcraft`, a SolidCraft JSON) wherever it takes a part:
  File > Import part, the Part pane's Import/Replace model, a setup's part, a stock from a file,
  dropped on the page. The Part pane shows its parameters: the file and a status line
  ("SolidCraft, 9 parameters, 1 body, 17 faces"), the configuration row with "(edited)",
  favourites first then the rest, units, comments as tooltips and a muted line, text parameters as
  text boxes, expressions accepted, Reset, and the design's own dimensions behind "Model
  dimensions (n)", closed. A value typed, or scrubbed and let go, builds the part again in the
  background (the latest values win) and replans, picks found again by their faces' names; a
  value SolidCraft cannot take is said in red and the part stays. Saved, the `.marcam` keeps the
  part's STL, the design beside it and the values changed; reopened, as saved. A project the
  command line made (its model the design itself) opens at its values.

### Stock and setup suggestions (survey item 35, branch feature/survey-35-suggest)

- `marcam suggest <part.stl>` (and `marcam::suggest` in Rust): the smallest block for the part,
  laid flat and rounded up to stock sizes, and the fewest 3-axis setups that reach its faces.
  On the test part (drawn standing on its side, turned 30 degrees) it lays it flat in a 55 x 35 x
  15 block instead of the 55 x 40 x 40 round it as drawn; roughing it from the top takes 10:04 on
  the Z1 with a 6 x 17 flat against 1 h 01 min with a 6 x 32 one as drawn.

### A pocket set far too fine is refused in seconds again (2026-12-13)

full-30 (Windows engine, the fuzz test's seed 19, over its 240 s): a rotary pocket at a 0.05 mm step-down on a 48 mm bar cleared some 2,500 million grid cells before it was refused as too fine (84 s on the PC, 22 s at v6.0.0). Since v6.1.2 adaptive clearing counts a pin between passes as uncut, and goes over it: four times the cells on such a pocket, and the work budget did not count them. They count now, a quarter of a unit each: the same case is refused in 22 s; Mar's impeller projects, whose roughings clear some 90 million, plan as before.

### Micro-tool feed guard (survey item 39, branch feature/survey-39-microfeed)

- A tool may give its cutting edge's radius (`edge_radius`, mm) and its runout (`runout`, mm):
  its sideways cuts are then fed fast enough for a chip at least 1.5 x 0.3 x the edge radius a
  tooth (one flute counted when the runout is over half the chip), so thinner chips do not rub;
  the program says so. Without them, as before. On the test pocket (a 0.8 mm cutter at 12000
  rpm, F30): F43 at least, 43:54 becomes 31:00 on the Z1.

### Tests: the grip block's picked-flat tests let the tool over the flat's hole (2026-12-13)

full-30 (Ubuntu and Windows engine): `grip::picked::facing_a_picked_flat_stays_on_it` and `a_pocket_on_a_picked_flat_stays_on_it` said the tool must keep off each oval flat's through hole. Since v6.2.4 a face's holes are cut over (the part is lower there; kept off, a pin of the stock stood over each: op test parts, bug 6), so they failed. The tool still keeps to the flat and off its slopes and grip; over the hole is allowed, and the facing is checked to pass over it. Nothing in the app changes.

### Roughness readout and Ra target (survey item 40, branch feature/survey-40-roughness)

- Each ball finish's surface is estimated (scallop from the stepover, feed marks from the feed
  per tooth: Rz and Ra), written in the program and printed by `marcam run`. A 3D finish takes an
  Ra target (advanced, um; 0, the default, the stepover as given): its stepover set from it. On
  the test plate a 0.3 mm stepover is Ra 1.86 um (7.1 um scallop, 6.9 simulated) in 4:15 on the
  Z1; Ra 0.5 sets 0.152 mm (1.8 um scallop, 1.8 simulated) in 7:15.

### The stock simulation re-checks rapids near each other at once (2026-12-13)

The full-size impeller (stepped roughing and the picked-wall pass, 107k moves) took 17 minutes to simulate even at the coarse grid, so the app's stock never came in. 15 of those minutes went to 16 rapids the coarse 3D stock could not tell from a graze: each was looked at again on a fine stock round it, cut by every move before it from the start. Rapids near each other are now looked at on one fine stock round them all (the same grid, so the same answers), cut on from one to the next: 6 minutes, the same 15 rapids through stock and 2 grazes. A test checks that each is still looked at on the stock as it is then (a graze, the same rapid clear after the wall is cut back, then one through it).

### Tests: the stall watch waits until the tree it stops has ended (2026-12-13)

`web/tests/stallwatch.test.mjs` failed once in a fast gate on the PC under load: the frozen command's grandchild was still alive when looked at after it was stopped. On Windows the stall watch (`scripts/stall-watch.mjs`, the PC full run's) ran `taskkill /F /T` and went on: taskkill only starts a process's end, and its /T walks the tree as it stands then. It now finds every process of the tree first, and looks at them until each has ended, stopping any left again (15 s at most). (Six runs at once beside twenty busy processes passed with it, and passed before it too: the failure was not made again on demand, so this closes the race taskkill leaves rather than one seen.) Nothing in the app changes.

### Planner queue in the time estimate (survey item 13, branch feature/survey-13-lookahead)

- A machine profile may give its controller's planner queue (`lookahead_blocks`), and `marcam
  estimate --lookahead <blocks>` sets one: each move then leaves no faster than it could stop by
  the end of the queue. Without one, as before (the whole program seen at once). On the test
  dome: F2000 with 0.05 mm samples, 10:08 either way; F4000 with 0.02 mm samples, 10:32 seen at
  once against 11:45 with a 32-block queue.

### A tool change is no longer lost after an operation that cut nothing (2026-12-13)

full-30 (stress, knob_finish with every type added): an operation that cuts nothing is taken back out of the program, its tool change with it. Planned again from the plan cache, it was taken as if its tool were in the spindle, so a later operation with that tool was written with no tool change: a program that differed from a fresh plan, and on the machine the previous tool still cutting. Replayed, it now leaves the tool before it, as a fresh plan does.

### Material left, face by face (2026-12-10, branch feature/survey-11-coverage)

(The toolpath survey's item 11) `marcam left3d <project> --faces` reports each face of the part (or the picks given with `--picks`): how much stock is left along its normals (worst, and the share of its points over 0.05 mm), how deep a ball went into it, and how far round the axis a tool square to X may lean there and still reach it (0: no 4-axis pass reaches that face); and it gives the triangles left that a tool reaches as one painted face id, to pick for a rest finish. On fins leaning 30 degrees (`tests/fixtures/leaning_fins`) after a rotary finish over the axis, the report lists the fins' sides and the hub under them (a quarter of the points under the fins out of reach of any 4-axis tool), and a flowline on the blade sides picked from its rest faces cuts what is left on them from 39% of their points to 15%. Rust: `left3d::coverage`.

### Material left by point vectors (survey item 22, branch feature/survey-22-pvec)

- `marcam left3d <project> --vectors`: material left and gouges by point vectors (a segment
  along each surface point's normal, clipped by every tool pose), on rotary and vise jobs. On
  the ridge's adaptive finish it reads 0.005 mm below the part where the cell check reads 0.57
  mm (an edge artefact); on the blades it agrees with the exact tool checks (nothing below), in
  14-24 s against 62-195 s.

### Tests: the playback speed check times the playback's own frames (2026-12-13)

usereye's "the machine clock runs at the speed shown (within 10%)" failed once on Ubuntu (full-29). It read the playback's clock when it chose, against frames of its own: a frame off at each end, which with CI's software GL frames of 100 ms is up to 8% of its 2.5 s, and a tool change passed in a third of a second (as the playback does by design) counted as speed. It now takes each of the playback's own frames, its clock's step against that frame's time, and counts such passes apart; on the PC three runs read ×2, ×100 and ×2 exactly. The tolerance is unchanged. Nothing in the app changes.

### Tests: the rotary pocket rest test sets its pocket's rest itself (2026-12-13)

full-30 (Windows engine): `tests/rotary_pocket_rest.rs` timed op_impeller's pocket from the bar by replacing its `rest = false`, but the project made again in v6.2.5 has `rest = true`, as a new rotary pocket has since v6.2.1: nothing was replaced and both timings were the same. The test now sets the pocket's own line either way. Nothing in the app changes.

### Tests: a typed X range on rotary adaptive finishing is checked to stick (2026-12-13)

The op test parts (bug 5): an X range typed on rotary adaptive finishing was said not to stick. A usereye check now types one as a person does on the finned hub, and finds it in the project and the form after it is planned again, saved and opened again. It passes on v6.2.4, so it stays as a regression check. Nothing in the app changes.

### Tests: the op test parts' builder clears a field it types empty (2026-12-13)

`tests/fixtures/op_tests/build.mjs` "cleared" a field by selecting its text and typing nothing, so the text stayed: op test bug 13 (the V-carve's rectangle coming back) was that, not the app. It now deletes the selection, as a person does. Its views from the top, the sides and under the part were the slanted view again (the app's test hook knows three); they are turned to now, so op_sculpt's A180 flat, "seen from no view" (op test bug 6), is picked from under the part. The projects are made again with it (op_block's V-carve is its text alone, op_sculpt's parting from the bar's top): every operation still plans clean, no real bug was hidden by the old builder. Nothing in the app changes.

### Facing a picked flat cuts over its holes (2026-12-13)

The op test parts (bug 6): op_sculpt's flat at Z5 was faced round its Ø3 cross hole, as round an island, so a pin of the bar was left standing over the hole, and the drill that followed came down into it (its rapid through the stock). A flat face picked for facing or a pocket now keeps out only what stands up in it (a boss); its holes and the openings that fall away are cut over, as the part is lower there, and drilled by their own operations. A face picked before this keeps its islands until it is picked again. `tests/pickables.rs`.

### Outside thread milling comes down where the block is cut (2026-12-13)

The op test parts (bug 1): round op_block's boss on its shoulder, outside thread milling came down and went in from +X, open on the part, but 10 mm out that was the block the outline's contour had not cut yet: the holder check flagged 3 moves, 4 mm deep. On a vise the side is now chosen on the block as the operations before it left it, and the tool comes down as far out as that side is open, still clear of the boss (said only when no side is open at all). `tests/thread_boss_room.rs`.

### A part with a flat on one side goes on the 4th axis on its own axis (2026-12-12)

The op test parts (bug 9): a part for the 4th axis that is round but for a flat on one side (or anything else cut into its side) was put on by its box's middle, so it sat 0.25 mm off its axis (a 14 mm bar with a flat 0.5 mm deep); op_sculpt was given a second flat opposite to stay centred. Import, Fit to part and Center on axis now put such a part on the centre of the circle its outline follows where it reaches out (the flat falls inside it and is left out: `Mesh::round_axis`, the page's `roundAbout`). A part that turns about its axis is centred as before; one whose outline is not round (a square bar) by its box's middle, as before. `mesh.rs`' `the_axis_a_part_turns_about`, `web/tests/project.test.mjs` and usereye's "a part with a flat centred".

### A new rotary pocket starts from what the operations before it left (2026-12-12)

The op test parts (bug 11): op_impeller's rotary pocket after its roughing took as long as from the whole bar (1 h 13 min), cutting again in the air what the roughing had cut: a rotary pocket's "Rest" was off unless ticked. A new rotary pocket has it on: after the roughing, 2 min 29 s, with the same left on the part (`marcam left3d`: 0.85 mm at most, by the blades' roots, both ways) and no gouge. One with it off, as saved before, stays so. `tests/rotary_pocket_rest.rs`.

### Material left: turning stays sharp, no frame held (2026-12-13)

A moving frame of the sharp picture (Material left on, the view turned or the playhead moved) is cast
with each ray's work bounded (5,000 a draw), its stopped rays resumed a draw a tile before the frame is
shown: as sharp and exact as at rest (Mar's choice, 12-11: the slow pixels carried over, not a coarser
picture), the one before shown meanwhile. Bands are drawn 512 pixels at a time, and every draw's work
is scaled down while the GPU is slow. On Mar's impeller (RTX 5080) no frame over 20 ms while
Material left is turned on and off or the playhead moves (was a quarter over 100 ms, worst 390 ms),
the longest draw 320 ms. The exact program's extent loop is one loop (the same picture, exact_same).

### A parting picked on a shoulder keeps its start (2026-12-12)

The op test parts (bug 7): a parting picked on op_turned's back face, a shoulder, took the shoulder's radius (5.5 mm) as where its cut starts, on a 14 mm bar that was still whole there, and was refused as a plunge into uncut stock. A shoulder is where the radius changes, so what is behind it is not its: picking one now places the parting and leaves its start as it was (the stock's, from what the operations before it leave). A band or an edge picked still gives its radius. `pickables::tests::a_parting_on_a_shoulder_keeps_its_start`.

### Fix: Rotary wall off the axis keeps its shank and holder clear of the part (2026-12-13)

On the full-size test impeller, rotary wall finishing on a picked blade side, 4 mm off the axis
facing the walls, put the holder up to 5 mm into the blade beside it near the hub, and the shank
into it too: a third of its moves. The app's holder check showed it red even after roughing,
because the part itself was in the way. Off the axis, the tool is now kept up where its shank or
holder would meet the part, and a pose turned to face a wall turns only as far as they stay clear,
as rotary adaptive finishing does. On that side it now reaches 82% within 0.1 mm (up to 92% before,
some of it with the holder in the blade), and nothing goes into the part. With faces picked, the
passes are searched for only near them (40 degrees either side), not all the way round: the whole
project now plans in 54 s natively, not 101 s.

### A rotary wall finishing alone in its program passes its own plunge check (2026-12-12)

The op test parts (bug 10): rotary wall finishing alone in its program failed its own NC check, 5142 descents "above plunge limit" on op_impeller. Its moves, turned to face the walls, are written as the tool's tip and axis, which carry no plunge feed, so the program was held to 60 mm/min and its own plunges at 200 were said to be too fast; in a program with other operations it took theirs. A program with rotary wall finishing, flowline or rotary adaptive finishing is now held to their plunge feeds as well. The G-code is unchanged. `tests/wall_plunge_limit.rs`.

### A new knurl stops at the shoulder in front of its body (2026-12-12)

The op test parts (bug 12): a new knurl's range ran from its body on to the part's front, so on op_turned (the Ø13 body at X -24..-12, then a shoulder, a relief groove and an M10 thread) it ran to X0, over the groove and the thread, where a pick of the band gave -12. It now runs on only over the faces that go on from the body's front edge without a shoulder (the knob's chamfer, still knurled over and cut afterwards), to the first shoulder or the part's front face. The knurl wizard the same. `tests/knurl_front.rs`.

### No draw of the sharp picture bigger than a tile (2026-12-12)

The PC's GPU was reset twice (a TDR, a draw past the driver's 2 s) as Mar's impeller was first drawn with Material left on. Each 128-pixel tile of the sharp picture is one draw, its rays' work bounded, but the rays stopped at that bound were resumed in one draw over all their tiles at 4 to 16 times the work each, and a moving frame's bands were the whole view wide: both grew with the view. Measured in WARP (Direct3D on the CPU, no GPU), the first resume on the impeller took 4.3 times the longest tile on a 4K view, and as long as it at 966 x 496. The resumed rays are now drawn a tile at a time at the tiles' bound, in up to 16 passes a round, and a band is cut into stretches of 1,024 pixels: every draw is a tile's pixels at most, and in WARP the longest draw is the longest tile at both sizes. The picture is the same, pixel for pixel (exact_same in WARP: rays stopped at a budget of 3,000 and resumed, against no budget, none differ). Material left's walks over the part were measured too and cost nothing worth bounding (the impeller's picture cast in 16.7 s with and without them). On the RTX 5080, the impeller turned on and turned: 540 draws, the longest 418 ms (a moving frame's band; the longest tile 207 ms), none over a tile's pixels; before, tiles took up to 0.82 s and the resumed rays' draw 1.2 s.

### Rotary finishing around without a stepover in mm plans (2026-12-12)

The op test parts (bug 8): rotary finishing with a flat tool set to "around" (or spiral, or rotary parallel's circular) kept the 3 degrees a new operation has and no `stepover_mm`, and the program failed ("around needs stepover_mm"). The degrees are now read as that arc at the part's largest radius, as "along" reads a `stepover_mm` the other way (3 degrees on a 7 mm radius: 0.37 mm a turn). `tests/finish.rs`'s `around_without_stepover_mm_takes_the_degrees_as_an_arc`.

### A bore picked on holes of two sizes bores one size (2026-12-12)

The op test parts (bug 3): an 8 mm hole and a 5 mm hole picked for one bore were both bored at 8 mm, the 5 mm hole cut 10.5 mm out, with a note saying so. A bore is one size: the holes of the size picked first are bored, as deep as the deepest of them, and the others are left out and said ("1 other hole of 5.00 mm left out (bore it with another operation)"). `pickables::tests::a_bore_takes_one_size`.

### Adaptive clearing leaves no pin between its passes (2026-12-12)

Adaptive clearing keeps each level as a grid of points, a point cut when the tool's disc covers it. Where three passes only just met, a pin about 0.05 mm wide could stand between them, the level's whole height, with no point inside it: the level read as cleared. Facing a flat panel's top on the 4th axis (3D roughing, adaptive) left one 2.9 mm tall. Where the tool's centre may stand, a point now counts as cut only when the whole of its cell is under the tool, so any place the tool misses keeps a point and a pass goes over it (beside a wall, where no two passes meet, as before; what a level says it cut, and where links may go, as before). The same panel is cut everywhere (0.07 mm of overlap where the pin stood), in 28:14 (28:27 before). One thing the new passes showed is fixed with it: indexed roughing's deep pass counted a short pass after a region it left out as taking that region's stock (12 mm3 in 2 s, "quick", kept: it went down through the stock); a region now counts only what no region before it swept. `tests/adaptive_pins.rs`.

### A project the engine cannot read says why when it is opened (2026-12-12)

A project (a .marcam bundle, or JSON) with something the engine does not read, such as a tool entry without its description, opened as if it were fine: the page said "Opened" and offered Generate, and the reason was only in the tree. It now says what is wrong in red as the CLI does (`<file>: project 0.2: …`), the status "Open failed", and offers nothing to plan. usereye's "a project it cannot read".

### Material left in the part's frame on the 4th axis (2026-12-12)

Since the fix before, `marcam left3d` and the app's Material left start from a stock from a file. For a flat panel on a fixture the fixture and the uncut blank round the part still counted as left: Mar's dovetailed side read their whole surface. They are now left out (the stock solid's own uncut surface outside the part's box); a cut surface there still counts (a floor left high over the top). The same panel reads 0.064 mm in 29 points. `--json` says `part_frame` and the worst point's `max_xyz` (X, Y, Z). Round parts on a bar read as before.

### The Makera Z1's feeds on moves with A as the machine reads them (2026-12-12)

The Z1 profile wrote F on moves with A as if the controller counted degrees as millimetres along the (X, Z, A) vector. Timed on Mar's Z1 (the toolpath survey, item 12), it does not: a turn alone reads F as degrees per minute, and a move with X and A takes the longer of its linear travel and its A arc at the tool tip's distance from the axis, over F, with no pad (X60 A180 F600 took 5.9 s, as X60 alone; X5 A360 F600 at radius 25, 15.8 s, its 157 mm arc). So a rotary finish around the bar ran at about four times its feed: the knob's profile, 300 mm/min at radius 13, was written F1323 and cut at 1323 mm/min. The Z1 profile now has its own feed mode, `linear_or_arc`, and the post writes F so the tool's feed holds under that rule (the knob's profile: F300), and the time estimate and the checks of the G-code read F the same way. The knob's golden programs change in their F words on moves with A, nothing else; their time as the Z1 reads them is now what is estimated. `tests/timing.rs` checks each timed program.

### Rotary wall with a Y offset plans at a finishing step (2026-12-12)

On the full-size test impeller, with each blade side picked as its own face, rotary wall finishing
on a side that leans over its floor touched only its top 4 mm, 2% of it: the tool over the axis
cannot see under the lean, and facing the walls turns it from there. Upright 4 mm off the axis
(Y offset 4), facing the walls, it reaches 91% of the side, about all a 2 mm ball can, but at a
0.3 mm step it was refused as "too fine to plan" (it worked at 0.6). Rotary wall with the tool off
the axis now gets the finishing budget the facing flowline has: 0.3 mm plans in 16 to 24 s
natively. Over the axis it keeps the usual one.

### A parallel finish down steep walls keeps off the top's rounded corners (2026-12-12)

The toolpath survey (item 21), a mould core with 82-degree walls 8 mm high and a domed top with rounded corners: the 3D parallel finish (`raster3d`) cut 0.013 mm into the top's corners (read in 3D against the mesh). A straight move down a wall from just past the corner was split only where the surface stood off it at its middle or quarters, and a 7 mm descent passed up to 0.7 mm under the corner between them. A finish's move is now split wherever the surface rises above it by more than the path's tolerance, looked at every 0.05 mm across or up the move, whichever is more. The core reads 0.0050 mm, the tolerance itself (a straight move's sag under a rounded corner between two points on it). `tests/steep_core_corners.rs` (the core as `tests/fixtures/steep/steep_core.scad`).

### Rotary finishing of picked faces no longer turns A round in the air between strips (2026-12-10)

Rotary finishing limited to picked faces, as a helix ("around" or "spiral"), came down onto each strip of the faces at the helix's own angle, a turn on from where the tool had left. Between strips 27 degrees wide A rapided on 333 degrees, the program ended at A 24 494, and rapids took 12 min 44 s of a 15 min 23 s program (the toolpath survey's contact pads). The tool now comes down at the nearest turn of that angle: the same program takes 3 min 53 s, its rapids 1 min 13 s, A within ±14 degrees. Flowline already linked that way.


### Rotary adaptive finishing goes from one level to the next along the surface (2026-12-12)

Mar's impeller with its body picked took 5 h 17 at 0.4 on the slider, against 3 h 54 before
picked faces were kept to (5f5ed4b). The levels down the blades' ends at the nose came as pieces
about a millimetre long, each led out, taken up over the stock and brought down to the next at
the plunge feed: 1,200 of them. A level's piece now goes on to the next one below it along the
surface (back along itself, over and down onto it) when that is near and the way stays on or
above the surface (round the bar; in a vise as before). The impeller at 0.4: 2 h 02, the same
picks cut, no deeper gouge (0.003 mm).

### `marcam run` checks the operations it is given (2026-12-12)

An operation its type refuses (a parameter out of range, unknown or missing; a tool of the wrong
shape; one in a setup it does not fit) was planned and cut without a word by `marcam run`,
`simulate` and `toolpath`: a pocket's stepover of 2, twice the tool's width, left ridges between
its passes. Only `marcam ops check` said so. `run` now says each problem ("operation check: ...")
and exits 1, as for its other checks; `simulate` and `toolpath` say them as warnings.

### Material left in 3D starts from the setup's stock (2026-12-12)

`marcam left3d` and the app's Material left always began from a round bar, whatever the setup's
stock. With a stock from a file (or one carried from the setup before), everything between the
bar and that stock read as material left: on the flank survey's ruled blades, whose stock is the
part 0.3 mm over each face, about 5 mm between the blades. They now start from the stock itself:
the bar cut down to what is inside the stock's solid. The ruled blades read nothing left where a
tool reaches and 0.30 mm in the corners a ball cannot reach (the stock's 0.3 over the part).


### A big ASCII STL opens without freezing the page (2026-12-12)

The impeller rendered by OpenSCAD as an ASCII STL (147 MB, 450,058 triangles), opened in a project, froze the page on :8000 for 15 minutes and more with nothing said. The file was kept as it came: every step after (the part drawn, its stock, each call to the engine) read its 147 MB of text again, on the page's main thread and in the engine. An ASCII STL is now read once, a piece at a time in a worker of its own (`web/stl-worker.js`; 0.8 s for that file), and kept as a binary STL (22.5 MB), the same triangles: whether imported, replaced, a stock's file, or a part file in a project. The status says "Reading <file>... N s" meanwhile; a file that cannot be read says which line, in red. A project with that impeller now opens in about 5 s. Opening a bundle also decodes its files without a call a byte. `web/tests/project.test.mjs`, usereye's "a big ASCII STL".

### Rotary wall, deburr and pocket picks without "unknown parameter" (2026-12-12)

Picking a face for rotary wall finishing, rotary deburring or a rotary pocket showed
"setup1 / op10: rotary_wall: unknown parameter \"faces\"" in red under the operations, though the
operation kept to the faces picked (v4.8.10, v5.0.1, v5.0.2): their picks write the faces into
the operation itself, and the project check knew only the form's fields. It now knows those
three take them; on any other operation a `faces` field is still reported.

### The most material left is measured to the part's surface, not along the ray (2026-12-12)

On the 4th axis the simulation's "material left max" read the stock's height over the part
along the ray from the axis. Beside a wall that runs out nearly along the ray, such as a
blade's face, that is many times what is on the wall: 1.67 mm on the ruled blades of the flank
survey where 0.16 mm was left, and 3.18 mm on op_impeller where `marcam left3d` finds 0.62. For
a mesh part it is now the distance from the stock to the part's surface (the gouge check's
measure, as `left3d`'s). The mean is unchanged, and it costs no time: cells are measured from
the highest read down until the rest read less than the most found.

### The gouge check no longer reads a tool touching a shoulder as cutting into it (2026-12-12)

A rotary finish whose range ended beside a shoulder or disc was said to gouge the part there:
1.57 mm on op_sculpt's finish to the bulb's foot, 0.50 mm on op_impeller's to its back disc.
The ball touched the shoulder's face and the slope under it and was in neither (its exact
distance to the part's triangles: its radius); the check took the face's height, as it searches
sideways for where the tool clears only where 0.1 mm either way does. It now searches from 0.1
µm, and counts a micron as touching. The simulation was right; the toolpaths are unchanged.

### A rotary pocket clears out to its walls (2026-12-12)

A rotary pocket stopped short of its walls: on the toolpath survey's seam groove the tool's side
stayed 0.40 and 0.52 mm off them all the way round, and that strip of each wall was left the
groove's whole depth (the clearing keeps a cell of its grid off where the tool may stand, and the
grid rounds it a cell more). Each level now ends with a lap round its walls, on where the tool
may stand to a micron, off them by the stock to leave. The links it lifts over the part are
lifted at points 0.05 mm apart (they were 0.2: on op_impeller a link went 0.02 mm into a blade's
root between two). On op_impeller the pocket takes 10 minutes more to cut (2 h 02 min) and
3 s more to plan; the gouge check's deepest is 0.0055 mm as before.

### A verbatim custom toolpath's moves on their own lines (2026-12-12)

A custom toolpath posted verbatim gave every one of its moves the block's last line, so a gouge,
a rapid through the stock or a feed cap was reported on the program's last line whatever move
it was, and the playback's line followed the same way. Each move now names the line it was
planned from (the moves to and from the safe height, the line before them).

### `marcam run` finds the rapids through the stock that the app shows in red (2026-12-11)

The toolpath survey (item 26f): the app's simulation showed a rotary wall program's 8 approaches in red, "8 rapid(s) through the stock" (each G0 descent ran the side of a 6 mm flat 0.28 mm into the 0.3 mm stock left on a blade), and `marcam run` passed the same program with 0 issues. Its NC check reads the G-code alone and knew nothing of the stock. `run` now finds each program's rapids through the stock as the app's simulation does, on the stock the programs before it left, the tool's whole cutter swept along each rapid. Each is said with its G-code line ("RAPIDS THROUGH THE STOCK: 8 (G-code lines 11, 175, ...)") and fails the run; a clean program says "rapid check: none through the stock". MCP's `plan` gives each program's `rapids_through_stock` and `rapid_lines` (not checked when some operations are planned alone). A rapid 0.1 mm clear of the stock passes. Planning with `run` takes about half a second longer on the examples.

### Replacing the model keeps a depth you typed (2026-12-11)

The toolpath survey (item 44): a spot drill, its depth typed as 1 mm, became 10.5 mm deep after `replace-model` (the app's Replace model, the CLI, MCP and Python alike), the four holes' full depth: the spot ran as a full-depth peck drill (1:14 became 1:42) and could break the spot drill. Finding the picks again on the new part set every field they fill (points, top, depth, peck, ...) over the operation's own. A field the person has changed from what the picks gave (worked out again from the picks as they were saved) now stays as they set it: a typed spot depth, peck or chamfer width. A field nobody changed still follows the new part (a through hole's depth to its new bottom), and the places, outlines and regions always do. The same holds for every operation that fills its fields from picks, and when the picks are found again after the part moved in its setup. `tests/replace_keep.rs` replaces the plate's model: the typed spot depth stays 1 mm, a drill depth the holes gave follows the holes, and the picks' saved signatures give each field as the pick did, for every operation and feature of the op test block and turned part.

### A rotary pocket keeps to the faces picked (2026-12-12)

A pick on a rotary pocket set its faces, but the operation had no `faces` to hold them, as rotary wall finishing and deburring had none: they were dropped and the whole X range was cleared, every channel round the bar. It now keeps them and clears only where the tool comes down on the faces picked (a channel's floor picked: that channel, up its walls); a pick the tool never comes down on cuts nothing and says so. Projects with no faces picked are planned as before. On the test hub with one channel's floor picked, only that channel is cleared (before: all three). `tests/rotary_pocket_picked.rs`.

### Rotary deburring keeps to the faces picked (2026-12-12)

A pick on a rotary deburr set its faces, but the operation had no `faces` to hold them, as rotary wall finishing had none: they were dropped and every sharp edge in the X range was chamfered. It now keeps them and chamfers only the edges of the faces picked (one of an edge's two faces among them); a pick with no such edge cuts nothing and says so. Projects with no faces picked are planned as before. On the test hub with one fin's tip picked, only that fin's edges are chamfered (before: all three fins'). `tests/rotary_deburr_picked.rs`.

### Rotary wall finishing keeps to the faces picked (2026-12-12)

Mar: "It doesn't look like wall stays on the picked surfaces." A pick on a rotary wall finish set its faces, but the operation had no `faces` to hold them: they were dropped (also from the saved project), and every wall in the X range was finished. It now keeps them and finishes only the walls of the picks, where the tool rests on them alone, not on their edges (as the flowline and the adaptive finish since v4.7.7-v4.7.8): over the axis, off them it lifts 0.5 mm and links back low where it comes onto them again within 3 mm; facing the walls, it goes up to the safe radius between. A pick that holds no wall cuts nothing and says so. Projects with no faces picked are planned as before. On the test hub with one fin's side picked, over the axis, every cut point touches that side alone (before: 30,570 of 36,639 on the other fins and the hub). `tests/rotary_wall_picked.rs`.

### A rotary pocket cuts its floor again (2026-12-11)

v4.8.8 ("No extra pass when the stock sits a hair over whole step-downs") left a rotary pocket's floor uncut where its depth was a whole number of step-downs: the survey's seam part, a groove from a bar of radius 10 to 7 with a step-down of 1, was cut at 9 and 8 only (2,682 lines, 5:45; before, 3,549 lines, 7:44), the floor left 1 mm high. The floor's level was the part's lowest point, and a round floor meshed in facets (OpenSCAD's `$fn = 180`) is 0.001 mm lower between its facets' corners than at them: a level there takes only the cells the part is under, next to none. The level that fell on 7 had cut it by chance until v4.8.8 dropped it as a sliver; a stock not whole step-downs over the floor (a bar of radius 10.5) left it half a step high before that too. The floor's level is now its highest within 0.01 mm of its lowest, every cell of a faceted floor under it, nothing cut into the part: the seam part's levels are 9, 8 and 7 (3,533 lines, 7:18; material left on the part 0.147 mm on average, 0.146 before v4.8.8). Rotary roughing and 3-axis levels were checked for the same and do not have it (rotary roughing's levels follow the part; 3-axis floors are a picked face's height). `tests/rotary_pocket_floor.rs`, in the fast gate, checks both stocks; unit tests in all three level helpers check exactly whole steps (that many levels, the last at the floor), 0.003 over (as many) and 0.02 over (one more).

### No extra pass when the stock sits a hair over whole step-downs (2026-12-10)

When the stock's top sat a few microns above a whole number of step-downs over the floor, the levels took one more: a rotary pocket and rotary roughing made a last level 0.003 mm under the one before, a whole extra pass with its own entries (the toolpath survey's rotary pocket seam), and the 3-axis operations spread one extra level over the depth. A depth up to 0.01 mm over N step-downs now takes N levels, and no level sits within 0.01 mm of the next. This covers 3-axis pockets, roughing, contours, engraving and the like, rotary pockets and rotary roughing. No golden toolpath changed.

### An adaptive pocket's wall lap no longer grazes a corner standing into the pocket (2026-12-10)

Where a corner of the part stood into an adaptive pocket, the wall lap at each level came up to 0.009 mm inside the tool's radius of it. That happened with the 3.175 mm flat and the default 0.01 mm smoothing, and the toolpath survey's narrow plate showed it. The lap was traced on the clearing grid, which cuts across the arc round the corner, and the smoothing after cut across it again. The lap now keeps the tool's radius from the walls all along, and where it rounds a corner it stands the smoothing's tolerance farther out. Straight walls are cut as before.

### Rotary adaptive finish plans the impeller's body picked: the join fixed (2026-12-11)

The fix above went out inside v4.8.4 (with "Large parts keep straight, sharp edges in the view") and did not work: tidied before it was committed, the join began a level's chains at pieces in its middle, in the order the pieces came, and the impeller was still "too fine to plan" at 0 on :8000 (its usereye section red; the timings above were measured on the build before the tidying). A piece's own start, often nearer its end than the next piece's, no longer counts as where it goes on, and a lead off a pass round the bar is looked at point by point, stopping at the first move into the surface (the same lead, fewer surface checks). Timed one at a time on the PC idle, against the build before the picks were kept to (5f5ed4b): at 0 171 s (153 s), at 0.4 146 s (126 s), at 0.6 138 s (139 s); the whole project, roughing on, at 0 in 149 s (153 s); gouge checks at most 0.005 mm. A unit test joins a level's pieces given out of order (two passes; the v4.8.4 join made four), and `tests/rotary_picked_body.rs` now allows 3,000 ways in and out (2,729; 3,370 as v4.8.4 joined them).

### A drill with a peck of 0 drills in one pass instead of planning forever (2026-12-10)

A drill operation whose `peck` was 0, set in a project file, on the command line or through the API (the form's least is 0.01), never finished planning: its peck loop never went deeper. A peck of 0 now means no pecking, one pass to the hole's depth, as in other CAM programs (and `G81` as a canned cycle). A negative peck, or one that is not a number, is refused with a message saying so, as is one that would take over 10 000 pecks. `tests/drill_peck.rs` checks 0, negative, not a number and tiny pecks.

### Large parts keep straight, sharp edges in the view (2026-12-10)

Mar, the impeller: parts over 150,000 triangles are thinned for display, and the blades' edges came out ragged, a saw-tooth along each blade's top. Thinning merges the points in each small cell of a grid into one, which was put at their average: on an edge that pulls the point off both faces. Each cell's point is now put where the planes of its triangles meet (a corner stays on the corner, an edge on the edge, a flat or gently curved surface on the surface). A test thins a 120,000-triangle cube to 3,000: every point stays on the cube's faces and every corner is kept (before: points up to 0.215 mm off). The view's speed and the 150,000 budget are unchanged.

### Rotary adaptive finish plans the impeller's body picked again (2026-12-11)

The nightly full run's usereye: the impeller's rotary adaptive finish, its body picked, "too fine to plan" at 0, 0.4 and 0.6 on the slider since the finishing keeps to the picks (2026-12-10). Where the ball rolls over the blades' tips (not picked) it is no longer cut, and each level along a blade's side broke at that edge into one long piece and some forty of two points, each led in and out: 10,000 passes at 0.4, the plan's billion surface checks spent before the levels were done (before: 1,345 passes, 772 million). A level's pieces are now joined end to start where one stops within two grid cells of where the next begins, the tool going on over the gap on the surface: 1,876 passes at 0.4. Planned in about the time it took before the picks were kept to (at 0: 216 s, was 224 s; at 0.4: 76 s, was 80 s; at 0.6: 70 s, was 72 s), still on the picks only, the gouge check at most 0.003 mm. `tests/rotary_picked_body.rs` checks it on the finned hub, all but one fin's tip picked: 3,370 ways in and out (5,353 unjoined), nothing cut off the picks, no gouge.

### `marcam left3d` says "left under an overhang", not "undercut" (2026-12-10)

`marcam left3d` reported the material it could not measure as reachable as "faces no tool square to X reaches (under an overhang) ... deepest 0.94 mm". That read as a cut 0.94 mm into the part, and the toolpath survey took it for a gouge in rotary roughing and rotary wall finishing. It is material left under a blade that leans over, where no 4-axis tool reaches. The line now says "left under an overhang (a 4-axis tool cannot reach it; material left, not a cut into the part) ... most left". The `--json` field names (`undercut`, `max_undercut`, `undercut_at`) stay as they were. The docs and the marcam skill say that cuts into the part come from the gouge check.

### A selected operation's holes drawn over its range box, not under it (2026-12-11)

A drilling operation selected (a copy of the plate's holes, as made with its copy button): each hole's line lies along an edge of the box of its top and depth (the range handles, v4.2.0), and the box's edges, drawn over everything, hid the holes' paths. The range's shells, boxes and their edges are drawn before the toolpaths now; the handles stay on top. usereye "the view's paths and setups": the copy's colour seen at all its holes (was 8%; red in full-27 and the PC run of ba2f3c8).

### An operation's range handles are one of the view's groups (2026-12-11)

The handles that set an operation's limits in the 3D view (v4.2.0) and the parting's starting depth were added to the scene beside the view's groups, and the range handles' shapes not yet drawn had no points at all. The full suite's view checks counted them as drawn outside the view groups (`viewmonkey`, seed 1 from its select step on), and the e2e's full reset stopped on them while counting the scene's triangles. Both are the view's groups now (`rangeHandles`, `partingHandle`), and a shape not yet drawn has an empty list of points. A new project takes them out of the view and frees what their shapes held there (they come back when an operation is next selected): the e2e's full reset found the scene and the renderer's geometries grown after New.

### Material left shows overcuts in fuchsia (2026-12-09)

(Mar: "material left should high light any places where it over cuts is a solid new color like fuscia") With Material left on, wherever the stock is more than 0.02 mm inside the part (an overcut, the simulation's gouge threshold), it is drawn in solid fuchsia, whatever the colour bar's ends are set to. Cuts into the part on purpose, a knurl's or an engraving's, are not overcuts. The colour bar has an "Overcut" swatch under its ramp. It shows in the sharp view at rest, while the view moves, in the playback and on a vise's block; without a GPU the 3D stock shows overcuts deeper than its grid's spacing.

### marcam left3d on a block says where its deepest gouge is (2026-12-10)

On a block in a vise, `marcam left3d` now says where the deepest cell below the part is: "at X …, Y …" in its text, and `gouge_at` ([X, Y], or null with none) in `--json`. The toolpath survey's ridge ("0.94 mm below the part", from cells beside the plate's wall read along Z) reads 0.002 mm since the gouge check measures in 3D. `tests/ridge_gouge.rs` keeps it there.

### A vise's gouge check reads a graze of a wall as the graze, not the wall's height (2026-12-10)

In a vise the block simulation measured how far a cell was cut below the part along Z. A tool that grazed a wall by hundredths of a millimetre cut cells whose centres lay a hair inside it, and each read the wall's whole height, such as "4.0 mm below the part" in 2 cells. Such cells are now measured in 3D against the part, as on the 4th axis already: a gouge only where the cut is inside the part, and as deep as its distance to the part's surface. Real gouges into a wall or a floor read as before. This applies to `marcam run`, `simulate`, `left3d` and the app's CPU simulation. The GPU simulation's numbers are still read along Z.


### Rotary deburr chamfers a blade's top where it turns down, without a groove (2026-12-10)

Mar, the impeller: "rotary deburr also takes a weird path". Its edges include the crease across each blade's top where the tip turns steeply down towards the nose. The bit's tip went straight under that crease, buried below the slope, so the cone cut a V-groove across the blade, a slot at that end of each blade's tip, not a chamfer. Where an edge's wall slopes away from the bit, the tip now sits out on the wall, so the cone leaves a single chamfer face. At a corner, where the edge turns onto another wall, each side is a run of its own. `tests/rotary_picked_strip.rs` checks it on the finned hub, whose fins' tips turn down at 56°: every tip is on the part's surface (before: 0.3 mm inside the fin).

### Rotary wall finishing runs as cleanly along the upper wall as the lower (2026-12-10)

Mar, the impeller: "rotary wall finishing works ok for the lower wall but is terrible for the upper wall". Where a blade leans over its channel, a tool coming down from above meets the floor, then a hair further round jumps up onto the blade's edge. The wall's line was placed between two samples round the axis by a straight line from one to the other, which put it on that jump: along the upper wall the tool climbed the blade and dropped back again at almost every point (on Mar's file three quarters of its moves, spikes up to 3.4 mm, and the jagged, vertical lines). The line is now moved back to where the tool is at its level, just clear of the jump, and checked between its points. Both walls now run flat at their level. `tests/rotary_wall_leaning.rs` checks it on blades with a lip over their channel.

### Rotary flowline keeps to the faces picked, not their edges (2026-12-10)

Mar, a blade's tip picked for a rotary flowline on the impeller: "flowline is better, but still machines down off the picked face". A ball rolling over the picked faces' edge rests on the edge, which the blade's side shares, and that counted as resting on the picks: three quarters of the cutting moves on the impeller went over the tip's edge and down the blade's sides. Now a place is cut only where the tool is lower on the rest of the part beside the picks than on them, over the axis and on blade sides alike. Between passes on the picks the tool now lifts half a millimetre and moves over the surface to the next one near by, instead of going up to the safe radius and down again (impeller: 24 rapids, was 70). `tests/rotary_picked_strip.rs` checks it on a finned hub with one fin's tip picked.

### Rotary adaptive finish keeps to the faces picked and follows a narrow strip along itself (2026-12-10)

Mar, one blade's tip picked on the impeller: "rotary adaptive finish comes up with crazy over-zealous toolpaths. it should really just machine the picked surface and follow the contour smoothly". Two causes. A ball rolling over the picked faces' edge rests on the edge, which the blade's side shares, and that counted as resting on the picks: the passes went on round the edge and down both sides of the blade (on the impeller, 73% of the cutting moves never touched the tip). Now a place is cut only where the tool is lower on the rest of the part beside the picks than on them. And the tip strip, about a millimetre wide, was cut in short strokes across it (levels where it falls towards the nose, straight rows where it bends), each one entered and left: 1,900 rapids. A narrow strip is now cut along itself, rings at even distances in from its edges linked one to the next: 24 rapids, every cut on the tip. `tests/rotary_picked_strip.rs` checks it on a finned hub with one fin's tip picked.

### `marcam convert --bundle` keeps a stock from a file (2026-12-10)

`marcam convert --bundle` wrote only the part's files into the bundle. A setup whose stock is a mesh file, such as a fixture plate and its blank, opened in the web app without its stock until the file was added by hand. The bundle now holds every file the project names, the stock's included. A command-line test checks it, and a user-eye check opens such a bundle in the web app and plans it.

### `marcam simulate` starts from a stock from a file (2026-12-10)

On a setup whose stock is a mesh file (`shape = "file"`), `marcam simulate` stopped with "its stock's file ... is not given", though `plan` read the file. `simulate`, `left3d` and `toolpath` now read it beside the project, or in its bundle, and simulate from that stock on the 4th axis and in a vise. A command-line test in the fast gate checks both.


### Fix: the part's curved surfaces no longer show stripes (2026-12-10)

Mar: thin light and dark stripes fanned across the impeller's blades in the 3D view, beside the blades' top edges and near the hub. The part was drawn flat, one normal per triangle, so the long thin triangles OpenSCAD's trim leaves on a curved blade, and those of the thinning of a large part for display, each showed a slightly different shade. The part is now shaded smoothly across its curved surfaces and stays sharp at its edges (where the surface turns 30° or more). The normals are worked out by the engine's worker, off the page's thread. A test, `web/tests/shading.test.mjs`, runs in `check.sh`.

### Debug builds check adaptive clearing on large grids less often (2026-12-10)

Nothing changes in the app or its G-code. In debug builds, the ones the full suite's fuzz test runs, adaptive clearing checked its bookkeeping against the whole grid on every pass. That made one too-fine rotary pocket take 632 s and fail the fuzz test's 240 s limit. On grids over 50,000 cells it now checks every 64th pass, and that case takes 57 s.

### A new rotary operation's A range shows 0, 360 again (2026-12-10)

Since the A limits came in, a new rotary turning, roughing, flowline, wall, deburr, knurl, flank chamfer or rotary thread showed its A range field empty under Advanced. A full turn isn't written in the project, and the form showed a default only for single numbers. It now shows the registry's default for a pair too, so a new operation's A range reads 0, 360. The nightly full run's e2e check that every new form is fully filled caught it. A user-eye check on the knob's rotary turning checks it too.

### Rotary adaptive finishing no longer clips a boss's edge (2026-12-10)

On a bar studded with square bosses, rotary adaptive finishing with a 2 mm ball cut 0.15 mm into a boss's top edge where the tool came down off it, and `marcam run` reported a gouge. Rolling off the edge, the ball drops sheer to the bar a short way along the move. The planner checked only the move's middle, which was already down on the bar, so the straight move ran under the edge. It now checks a quarter, half and three quarters of the way along, and goes up, across and down where the part stands in the way. A test on a generated studded bar is part of the fast gate.

### A range handle double-clicked: its limit back to its full range (2026-12-10)

(Mar: "there needs to be a way to reset them to full range") Double-click a range handle in the 3D view and its limit goes back to its full range: an A range to the whole turn, an X or Y range to the whole part (or its default), the floor and the tip's radius to their defaults, the top to the stock's. The readout says so, and while a handle is dragged it says "double-click: full".

### A range's handles kept clear of the X range's end (2026-12-10)

Since the A ends moved past the part's free end (v4.3.1) they could sit right beside the X range's front handle, so a press meant for one could take the other. They now stand about 50 px further along on the screen.

### Flowline facing the walls plans on the impeller again (2026-12-10)

Mar: Rotary flowline over both blade sides with "Face the walls" was refused on his impeller as "set too fine to plan", at normal finish settings. Facing the walls really does take about twice the work of a flowline that doesn't: 549 million surface checks against 282 million at a 0.4 finish, 95 s natively. That was over the 300 million every operation may use. It now gets the larger budget the adaptive finishes have. Other operations are unchanged. A test checks the budget for each side setting, and a user-eye check, "flowline facing the walls plans", plans a copy of Mar's impeller-15 flowline and checks that Y varies with A.

### Fix: Material left: no holes in the picture for a second after a turn (2026-12-08)

After each turn, the sharp picture was shown before its slowest rays were in, those pixels left out: on Mar's impeller the blades showed holes for about a second. The picture the turn left on the screen now stays until every ray is in, then the exact one replaces it.

### Fix: Material left: the view no longer goes empty when it changes size (2026-12-08)

When a line came in above the 3D view (the simulation's numbers and warnings, as it ends) and made it shorter, the sharp picture went empty for 1.6 to 2.2 s and was cast whole again: a turn of the impeller then took 5 to 6 s to settle. The picture shown now stays, stretched to the new size, and is moved on to it as for a turn: no empty view, settled in 2.6 to 2.9 s.

### Material left: the sharp picture's programs built sooner (2026-12-08)

The program that goes on with stopped rays, and draws what a playback has cut since, takes about a second less for the graphics driver to build as a project opens (Windows), under phase 1's again. The picture is the same to the bit.

### Material left: the sharp picture's rays marched faster, the picture exact sooner (2026-12-07)

The sharp picture's rays look down the pieces' tree once a step, moving on at the first piece that holds their point by that piece's whole stretch of the ray, and a stopped ray goes on from exactly where it was in its walk. On Mar's impeller the slowest rays are 4 to 8 times faster (CPU); after a turn the picture is exact in about 2.5 s (it was 3.9 to 8 s), and no draw takes over half a second on the GPU. Colours and surfaces are as before (within a micron); where two passes finished the same surface, its shading may come from the other one (under a tenth of a degree, mostly).

### Material left: the sharp picture exact in every pixel (2026-12-07)

The sharp picture's rays that do more work than one draw allows (on Mar's impeller 2 to 3% of them) were shown as their nearest neighbour's colour. They now stop where they are and go on in later draws from there, until every ray is done: the picture at rest is exact in every pixel, the same to the bit as rays never stopped. It is shown as soon as before; the last rays come in over a few seconds more (on the impeller), and the view counts as settled once they have.

### Planning on one worker again by default (2026-12-10)

Mar: ":8000 is unusable with the current bugs around planning". Planning in step across the browser's workers (v4.1.0) turned out slower on opening Mar's projects: 25 s for the knob against 6 s on one worker, and 192 s against 171 s for the impeller. It is off by default until it is faster. `?planHelpers=3` turns it on for testing. The toolpaths are the same either way.

### Hidden toolpaths stay hidden while the project plans (2026-12-10)

Mar: "The hide toolpaths buttons aren't always hiding the toolpaths while other paths are generating". The toolpaths drawn live as a plan goes ignored the tree's eyes. Since a replan draws every operation again as it is reached (v4.0.1), hidden ones showed until the plan was done, and an eye shut mid-plan did nothing until then. The live toolpaths now follow the eyes, at once. A user-eye check, "hidden toolpaths stay hidden while it plans", covers both.

### The planning progress wheels go in turn again (2026-12-10)

Mar: "the generation wheels just seem a little broken on the latest". Since planning in step across the browser's workers (v4.1.0), a big part's plan has helpers walking the operations at their own pace. The page took their progress as the plan's, so the wheels jumped between operations, and some showed as planned before they were. The wheels now follow only the planning worker. A user-eye check, "an opened project plans with its wheels and its lines", opens Mar's knob and watches the wheels, the toolpaths drawn as they come, and the toolpaths shown at the end.

### Every number centred (2026-12-12)

Number fields that aren't sliders are now centred too, so the forms look even with the sliders. That covers positions and coordinates such as an operation's top, offsets, the work zero's fields, and the numbers in the dialogs. Names, lists and notes stay left-aligned. Typing in them works as before.

### Handles for a bar's size in a vise (2026-12-11)

A bar in a vise (lying along X or Y, or standing) now has handles for its length and for its diameter, side or across flats, plus a rectangular bar's width. They work like the block's handles: the fields and the view follow live, and letting go makes one edit. The bar stays seated as it resizes: its top stays at Z0 and its side against the fixed jaw stays put.

### Handles for the stock's size (2026-12-11)

While the Stock is selected, the 3D view has handles for its size, drawn like an operation's limits:
- A block gets handles on its X and Y sides (it grows about its middle) and on its bottom (its top stays at Z0).
- A 4th-axis bar gets handles on its back end (its length) and on its top (its diameter, side, height or across flats), plus a rectangular bar's side.

As you drag a handle, its field in the Stock's pane and the stock in the view follow live. Sizes snap to 0.1 mm, or 0.01 mm with Shift. When you let go, the stock takes the size once, as if typed, and plans once.

### The view follows a stock size as you drag it (2026-12-11)

Dragging or nudging a stock size in the Stock's pane redraws the stock, the vise's jaws and the chuck in the 3D view at every step, before you let go. The setup dialog's preview follows the same way. Nothing is planned until you let go, then it plans once. Operation fields have nothing to draw before they plan, so for those the view waits for the release.

### Planning and the simulation each keep their own view (2026-12-11)

The view's toggles are now kept apart for planning and for the simulation (the playback open). Planning starts with the part and its toolpaths; the simulation starts with the simulated stock and no toolpaths. Each mode comes back with its toggles as you left them, and this browser remembers both. Switching between them never plans again and leaves the camera where it is.

### Number fields you drag, as in Blender (2026-12-10)

(Mar's UI overhaul, phase 3: "lets go with blender sliders".) The number fields of the operation form, the stock pane, the setup's form, the tool form and the tool dialog are scrub fields, the number centred in the box. Drag sideways on the number to change it: one small step every 6 px (a tenth of the value's size: 0.01 at 0.4, 100 at 1200), Ctrl for whole steps (0.1 at 0.4), Shift for ten times finer. The value shows as you drag; the operation plans once, when you let go. A click without dragging puts the caret where you clicked, to type; Enter or leaving the field sets it, Esc puts it back. Type inches in a mm field and they are converted: `2in` or `2"` is 50.8, `1/8 in` is 3.175. A value out of range or that cannot be read stays red with the reason under it ("Highest is 90") and is not applied. The small arrows at the ends, the arrow keys and the wheel nudge it one step; the wheel only once the pointer has rested on the field (or it has the focus), so scrolling the pane past it changes nothing. A field still at its default is grey italic. Positions and coordinates, tools, choices and the finish slider stay as they were.

### The registry gives a typical size for numbers that are often 0 (2026-12-10)

An operation type's number parameter may carry `typical`, its usual size, for a form's step when the value is 0 (the stock left on walls, floors and the bar: 0.1 mm). Nothing plans differently.

### Compact controls (2026-12-10)

(Mar's UI overhaul, phase 2.) The operation form, the stock pane, the setup's form and the tool form line up as rows: names in a fixed column on the left, the fields filling the rest at one height, a soft ring round the one in focus. Checkboxes sit two to a row. More, Advanced and Geometry are headed groups with a chevron, and Geometry says how many picks it has. A choice of two to four (a knurl's pattern, a wall's sides, the units) is a row of buttons, the chosen one lit; the field and what it does are the same. The 3D view's toolbar floats at the bottom centre of the view, as a card over it.

### A new look, light and dark (2026-12-10)

(Mar asked for SolidCraft's look, phase 1: colours and type only.) The app's colours follow SolidCraft's theme in both colour schemes: a dark top bar, uppercase section strips in the left pane, the selected operation, setup, tool or export filled in the selection colour with its name in bold (no more outline), the 3D view on a gradient (light) or a fine grid (dark), and IBM Plex Sans and Mono (bundled, not fetched) at 12.5 px. The 3D view now shows its ground through (it was always black, so View > Colours > 3D view background had no effect). The layout, the controls and what they do are unchanged.

### A drag begun on the middle of a rotary part turns the view again (2026-12-10)

With a rotary operation that has an A range selected (the impeller's adaptive finish, say), a drag begun on the middle of the part moved the A range's end instead of turning the view: its handles sat over the middle of the part. The A ends and the tip-radius handle are now just past the part's free end.

### A limits for the rotary operations that cut all the way round (2026-12-09)

(Mar: "add A limits to rotary operations that don't have them") Rotary turning, rotary roughing, flowline, wall, deburr, knurl, flank chamfer and rotary thread take an A range, as rotary finishing does, with A handles in the 3D view. Less than a full turn: only the moves within it are kept, and between them the tool goes out to the safe radius, turns there, comes in fast to just above the stock and feeds in. A full turn (the default) plans exactly as before.

### Play works again after the simulation is cancelled from its progress ring (2026-12-09)

Mar: "canceling the sim by clicking the progress wheel makes it so you can't click the play button and regen the sim". A click on the simulation's progress ring closed the playback, and the play button stayed greyed out until something was planned again, so the simulation could not be run. The play button now stays enabled while there are toolpaths to play. A press makes the playback again, simulating the stock along if it is shown, and plays it. A user-eye check, "play after the simulation is cancelled from its ring", cancels from the ring and presses play.

### Planning in step across the browser's workers (2026-12-09)

(Mar: ":8010 is good to merge") In the app, the planner and up to three of the pool's workers now plan the same project in step: at each set of pieces a finishing operation (flowline, rotary parallel, adaptive finish) or the gouge check asks ahead, each worker asks its share of the drop-cutter's questions and all of them get every answer. The toolpaths, warnings, refusals and checks are the same bit for bit. Mar's impeller: its last operation edited 16.3 → 12.6 s, its first 43.2 → 33.6 s. It needs the page cross-origin isolated, so `:8000` and `:8001` are now served with `scripts/serve.py --isolated` (the deploy, the promotion and the "marcam servers" watchdog start them that way). Each helping worker holds as much memory as the planner (the impeller: about 785 MB). Natively, planning on every core shipped in v1.2.0.

### A replan clears the toolpaths and draws them again as they are planned (2026-12-09)

Mar: "when replanning you should clear the toolpaths from the render view and start redrawing them live again". After an edit, the toolpaths of the plan before stayed on the screen while the new plan's lines were drawn faintly over them, so the old and new toolpaths were mixed until the plan was done. Now the old toolpaths go as soon as the replan starts. The operations before the edited one, which are unchanged, are drawn again at once, and the rest are drawn as they are planned, the same as a first plan. Once the plan is done, its toolpaths take their place. A plan that fails or is stopped shows the old toolpaths again. A user-eye check, "a replan draws its toolpaths again", covers it.

### e2e: Replace model's check waits for the new part's plan (2026-12-08)

A test only. On full-25's slow Ubuntu runner, e2e read the replaced part's state before it had been planned: no programs and no message yet. Two checks went red there and passed alone on the PC. The check now waits, up to 4 minutes, for the new part's plan and its message.

### A value typed in an operation's form is no longer lost when the form is drawn again (2026-12-08)

A value typed in an operation's form, or set by Calculate feeds, could be lost on a slow machine. If the form was drawn again before the value was applied, because an earlier edit of the same field had just been planned, the form showed the earlier value and the typed one was never applied. On full-25's slow Ubuntu runner, Calculate feeds' 508 mm/min went back to 305. A value typed and not applied yet now stays in the form and is the one applied. A user-eye check, "a typed value kept when the form is drawn again", draws the form again under a typed feed.

### The nightly starts on the PC itself (2026-12-08)

The 2:17 AM nightly is no longer started by a scheduled task in the cloud: 12-08's wake came four and a half hours late. Windows' Task Scheduler on Mar's PC now runs `scripts/nightly-pc.sh` at 2:17 AM. It tags the next `full-<n>` (GitHub's full run), or runs the PC's own full suite when GitHub's run doesn't start, and logs to `marcam-nightly-logs`. `--dry-run` tries it without a tag. See docs/release.md, "The nightly starts on the PC".

### usereye: the part pane's buttons are watched through the size change, not counted (2026-12-08)

A test only. The check that the part pane's Z buttons stay put while a turned part's longer size comes in asked for more than 20 samples in 8 s. Both of full-25's GitHub runners went red on it while every button stayed still (`moved: 0`). A busy page runs the 25 ms timer only every 250 ms or so; on this PC it took 31 samples. The check now asks for samples taken while the old size was shown and while the new one was, and its detail starts with those counts.

### The gouge check's parting test starts its groove where the stock is (2026-12-08)

A test only. `a_parting_into_the_part_is_said` gave its parting a start of r 12.5 on a 14 mm bar. Since a parting plunges at most 0.3 of its tool's diameter into uncut stock, the engine rightly refuses that (full-25, engine-2 on both systems). The test's parting now starts at what is left, as a new one does.

### The stall watch's CPU read is fine enough on Linux (2026-12-08)

On Linux the full run's stall watch read its tree's CPU from `ps`, which gives whole seconds. The stall-watch test's busy command, read over half a second, showed no CPU and was stopped (full-25, ubuntu engine-1). It now reads `/proc` in clock ticks. Windows is unchanged.

### A parting plunges at most 0.3 of its tool's diameter into uncut stock (2026-12-08)

(Mar: "do 0.3 of tool diameter") A parting whose starting depth (`top`) is typed under what the operations before it left is refused when the straight plunge down to it would go deeper into that uncut stock than 0.3 of the tool's diameter (the change before allowed the whole diameter). With the 3 mm cut-off tool of the knob, a start at most 0.9 mm under the bar. The error says the shallowest `top` it takes. Over stock already cut there is still no plunge and no warning.

### Writing an NC export says it was made fresh, and whether it changed (2026-12-08)

(Mar: "you should be able to regen the NC just by saving the file again. its not clear if that is happening or not") Each Write of an NC export already waited for the planning under way and made its G-code from the toolpaths as they were then, but said only "Wrote <file> (<n> lines)". It now says "from the current toolpaths", and, after the first write, either "its G-code changed since its last write" or "the same G-code as its last write (its toolpaths have not changed)".

### A parting's starting depth changes its G-code (2026-12-08)

(Mar: "if there is already a path generated and you change the starting depth, there is either no way to regenerate the NC file or the NC file is always stale and uses the old value") A parting's `top` (its starting depth) typed under what the operations before it left over its groove was ignored: the cut still started at what was left (for a parting alone, the bar's radius), so the toolpath, the NC export and its in-sync mark did not change. Now its helix starts at `top`. The rapid still stops above what is left, as before (it never rapids into the bar), and the tool plunges straight down to `top` at the plunge feed, with a warning that says so. (Mar: "run a check against the sim and the remaining stock from the previous operations. no warn if they have been cut. but normal warning and errors if you are going to plunge into uncut stock too deep") What is left is the simulated stock after the operations before it: a `top` at or above it (already cut) plans as before and says nothing; under it, the warning; more than the tool's diameter under it, the operation is refused with the shallowest `top` it takes.

### The parting's starting depth as a handle in the 3D view (2026-12-08)

(Mar: "the parting operation should have a gizmo for setting the starting depth of cut in addition to the final depth") A parting selected shows a third handle, amber, under the bar, with a ring where the cut starts (its "top", the material's radius at the groove), beside the depth's (blue). Dragged in, its top field follows and the operation plans from there; the groove drawn starts there too. It is held above the depth, and the depth's handle below it. Dragged out to the bar's surface the field is emptied: the stock's radius, as before.

### An operation's limits set by handles in the 3D view (2026-12-08)

(Mar: each operation's X, Y, Z and A limits settable with draggable gizmos in the 3D view, like the parting's) An operation selected that has limits shows the region it works in, drawn faint, and a handle for each: its X range's two ends, its Y range's two ends and its floor (lowest Z) on a vise or a 3+1 operation, and on the 4th axis its A range's two ends (round the bar) and the radius its tip stays above. Dragging one sets its field under "Advanced: coordinates typed by hand", so the operation applies and plans as when the numbers are typed; a number typed moves its handle. Lengths snap to 0.1 mm (an X end is held at the part's ends within 0.6 mm), angles to 1°. A range keeps its order (a [front, back] range stays front first). An A range of a whole turn has both ends on top: dragged the way A grows its start moves, the other way its end. The value is shown beside the handle while it is dragged. Every operation gets the handles its limits allow: a thread's From and To and a knurl's body ends along the bar, a flank chamfer's corner, and the top and depth of pockets, drills, bores, contours, chamfers, thread milling, facing, engraving and V-carving (their top emptied, the stock's, when dragged back to it). Hidden during playback, as the parting's.

### A new file named after an unnamed operation says "Facing", not "Facing_(3-axis)" (2026-12-08)

A new program or NC export whose first operation has no name of its own was named after the operation type's full title, e.g. `1-T1-Facing_(3-axis)`. It now uses the title without the qualifier in brackets: `1-T1-Facing`, as in Mar's example. The core user-eye path now checks a new program's name. The check added with the names was in a part that only the full run reaches.

### Programs and Save G-code named as NC exports are (2026-12-08)

(Mar, asked whether programs and Save G-code should follow the NC export names: "yes") A new program is named `<its place>-T<its tools>-<its first operation's name>`, e.g. `2-T1-Facing`, instead of `setup2_op1` (or, for a new project's starter programs, `untitled_1_rough`). Save G-code writes `<that name>.nc`. Its place counts every program in the project, all setups in order, because the files are written side by side. The same rules as for NC exports apply: `T1+T2` for several tools, `-2`, `-3`... when another program already has that operation's name, spaces and characters Windows refuses as `_`. A custom toolpath added to a setup with no program, and MCP `plan` with a new operation and no `name`, are named the same way. Programs a project already has keep their names. Names typed in a program's details, given as `name`, or given to the knurl wizard are kept as given.

### NC exports named by their place, their tools and their operation (2026-12-07)

(Mar: "NC export names should default to the name of the operation with an appended number if not a unique name. They should be prepended with index for the order of the NC files. The middle field should be the T# index. so like 1-T1-Facing") A new NC export is named `<its place in the list>-T<its tool>-<its first operation's name>`, e.g. `1-T1-Facing.nc`, instead of `setup1_export1`. An export of operations on several tools lists them in order, `2-T1+T2-Rotary_turning`. When another export already has that operation's name, the new one gets `-2`, `-3`... after it. Spaces become `_`, and characters Windows refuses in a file name become `_`. A name typed in the export's Name field is kept as typed; exports already in a project keep their names.

### usereye: the finish test's library check waits for the form and says what it saw (2026-12-07)

On fde21d4's PC full run (6 browsers at once) "finish test: the profile in the tool's form in the library, after a reload, with Grades to see them again" failed with nothing to say: the list it read was empty. Alone it passed. It slept 800 and 500 ms for the library and the tool's form; it now waits for the ball's row and for its finish profiles (up to 30 s each), and a failure says what was on the screen: the table's rows, whether the form and its list were there, the list's text, its buttons. What is checked is the same.

### The full run's stall watch judges a part by its work, not its output (2026-12-07)

v2.0.12 stopped a part that printed nothing for 45 minutes, but a sharded part (user-eye, stress) prints its shards' output only as each ends: on fde21d4's usereye rerun it stopped the part after 45.5 minutes while all five shards were working. Now a part is alive while it prints, while one of its shards' logs grows (each shard's output is written as it goes to `pc-full-logs/<commit>/shards/<part>/`, to be read live), or while its process tree uses CPU. After 20 quiet minutes (`MARCAM_FULL_STALL_MIN`) its CPU is read twice, 2 minutes apart: under 2 s is a stall (the hang of 12-07 used 1 s in two hours). A part the PC slept under is still stopped at once.

### The PC's full run does not wait forever on a stalled part (2026-12-07)

The PC slept at 14:47 UTC six minutes into the full run's stress part, and on waking its six shards sat idle for two hours (their browsers' connections gone; 1 s of CPU between them) while `pc-full.mjs` waited. A part that prints nothing for 45 minutes (`MARCAM_FULL_STALL_MIN`), or that was running while the PC slept, is now stopped with all it started and run once more; a second stall fails it. The first log is kept as `<part>.stalled-1.log` and the part's result says `restarted`.

### An agent skill: from a part idea to G-code (2026-12-07)

Mar asked for a skill a fresh agent can read from the repo: `skills/marcam/SKILL.md` asks OpenSCAD or SolidCraft, helps design the part where marcam wants it, installs marcam, makes the whole project and exports checked `.nc` files, then reviews them in the web app. Every command in it was run on Windows on three parts, now its examples (`skills/marcam/examples`): a 4th-axis handle and a vise plate from OpenSCAD, and a flanged bushing from SolidCraft's command line through `marcam-step`. Docs only: nothing in the engine or the app changed.

### No bar past the bar's front in the simulation (2026-12-07)

A 4th-axis simulation's grid reaches 3 mm past the part each side, and it filled all of it with the bar, past the bar's front at X0 (and its back) too. Found by the marcam skill's trial on the bushing: a 2 mm ball finishing to X1 had `marcam run` say the holder and shank were clear and `marcam simulate` say "HOLDER/SHANK COLLISION: 90 move(s), deepest 0.477 mm" (fine cells; 0.227 at normal, none at coarse), its shank on uncut "bar" at X2 beyond the front. The bar now runs from `-length` to X0 only: `simulate` and `run` agree (clear), and the simulated stock is no longer drawn past the bar's ends.

### `marcam run` checks the jaws and the block on a vise (2026-12-07)

On a block in a vise `marcam run` wrote the G-code with no jaw or gouge check, where the web app warned "contour (#5) cuts into the vise jaws" (found by the marcam skill's trial). It now prints the web app's jaw warnings (`JAWS: …`) and simulates the block, as `marcam simulate` does at the normal cell, for gouges below the part (`GOUGE: …`, else the deepest reading); either makes it exit 1.

### `marcam simulate` and `left3d` take a block in a vise (2026-12-07)

Both refused a 3-axis (box stock) setup with exit 2 ("the machining simulation doesn't handle 3-axis (box stock) setups yet"), found by the marcam skill's trial: an agent had to send vise checks to the web app. The web app's block simulation is now the engine's `simulate_block_job`, and the command line calls it too: `simulate` reports each program's rapids through stock, material left, gouges and holder/shank collisions (the jaws included) and writes a picture of the block from above; `left3d` measures the block after the last program against the part's top.

### usereye: the part pane's buttons watched by the clock, not the frames (2026-12-07)

GitHub's full run full-24 (46e4d96), ubuntu: "the part pane's buttons stay put" failed twice, with {"moved":0,"narrowed":364,"want":364,"samples":18}: the buttons never moved and the panel was as narrow as meant, but the runner drew 18 frames in the 8 s watched and the check wants more than 20 readings. The buttons are now read every 25 ms by a timer (each read lays the page out), not once a frame. What is checked is the same: not moved at all, the panel within 12 px of the width wanted, more than 20 readings.

### The fast gate at full speed too, and headless Chrome's renderers with it (2026-12-07)

The fast gate took 764 s at night against 398 s in the evening: `scripts/check.sh` now starts `scripts/win-full-speed.ps1` on Windows for as long as it runs (not inside `pc-full.mjs`, which has its own). The watcher missed a headless Chrome's renderers, which do not say `--headless` and which Chrome drops to idle priority itself: it now takes the children of every headless Chrome too, and sets the priority again on every pass.

### The nightly full run starts from a tag (2026-12-07)

GitHub's scheduled nightly came 8 to 9 hours late or not at all (12-06: the 09:17 UTC slot ran at 17:52; 12-07: none by 09:32). `ci.yml` has no schedule now: at 2:17 AM Denver Mar's PC pushes the next `full-<n>` on main (`scripts/nightly-tag.sh`), skipped when main's head already has a green or running full run, and runs the PC's own full suite if GitHub's has not started by 2:32.

### The PC's full run at full speed with nobody at the PC (2026-12-07)

The full run of 12-07 at 2:30 AM went at a third of the evening's speed with the CPU half idle: Windows gives background processes EcoQoS when nobody is at the PC (the E-cores, clocked down). `pc-full.mjs` starts `scripts/win-full-speed.ps1` for as long as it runs: node, headless Chrome, the engine's tests and servers out of power throttling and at above normal priority. The power plan is not changed.

### usereye: the pockets' gouge from the simulated stock again (2026-12-07)

v2.0.3 moved the rotary thread's gouge check to the engine's gouge check of the toolpath, but in the helper every pocket section shares: the pockets have no such line, so GitHub's full run full-23 (66ee56b) failed "a pocket over a step" on ubuntu, twice. What is compared now: where the engine's gouge check runs (its "Gouge check: … deepest … mm" line, the rotary ops), its reading, within 0.02 mm; where it does not, the simulated stock's deepest gouge, within 0.02 mm, as before v2.0.3. Either way the simulated stock has to say no rapid through it, and nothing may say a collision or GOUGE. The check's name says which it read.

### usereye: the rotary thread's gouge from the engine's gouge check (2026-12-07)

GitHub's Windows runner, the full runs of 12-06 and 12-07: "rotary thread round the A axis", its "simulated: … no gouge" failed both nights; on the PC the simulated stock read 0.019 mm deep where the limit is 0.02, and the engine's own gouge check of the toolpath 0.0014 mm. What was compared: the simulated stock's deepest gouge, which goes by its cells, not by the cut. What is compared now: the engine's gouge check of the toolpath ("Gouge check: … deepest … mm"), within the same 0.02 mm; the simulated stock still has to say no rapid through it, and nothing may say a collision or GOUGE. The limit is not widened.

### usereye: the part pane's buttons check says why first (2026-12-07)

GitHub's full run full-22 (e394c83), ubuntu: "the part's size longer after a turn, the panel as narrow as it wraps in: the buttons under it do not move" failed, twice; the summary keeps 300 characters, and the part's sizes came first, the numbers that say why after. It says how far the buttons moved, how narrow the panel was and was meant to be, and the tops seen first. On the PC it passes with Segoe UI, Verdana, Tahoma and DejaVu Sans (ubuntu's: the same widths it read there), the buttons never moving.

### The PC's full run, the whole PC at once (2026-12-07)

Mar: "you should be running shards on the PC and trying to fully utilize it". `scripts/pc-full.mjs` takes the PC's test lock once for the whole run and, in it, runs the engine part beside everything else (in a tree of its own), STEP, then e2e beside user-eye, then stress, user-eye's and stress's shards several browsers at once (6 on the PC; `MARCAM_PARALLEL`), and the GPU part last, alone. The impeller's adaptive finish across its slider is four user-eye sections, one a place, and the sections CI skips are dealt to the shards in turn (the four in one took an hour, a whole shard). On v2.0.0's run, part by part, the browser parts took 129 (user-eye) and 89 (stress) minutes; stress's six at once took 21.

### usereye: an eye with an operation paused, op6's toolpath measured on a smaller screen (2026-12-06)

GitHub's full run of 12-06 (d6c5475), ubuntu: "with op4 paused, op6's eye clicked: its toolpath goes from the view" saw 299 pixels change where it wanted over 300 (359 on the PC); it came back exactly as before. The check wants over 150, and still that it comes back.

### usereye: the chuck and tailstock toggles waited for after the knob loads (2026-12-06)

GitHub's full run of 12-06 (d6c5475), ubuntu: "The chuck and tailstock view toggles…" read none on the knob's 4th-axis setup, twice; on the PC they are there at once. The check waits for the bar to show the chuck's toggle (up to 30 s), as a person would. The section was in the file twice (the same commit applied twice) and ran twice; it is there once.

### usereye: rotary wall finishing counts its descents with the tool facing the walls (2026-12-06)

The PC full run of v1.25.0: usereye's "rotary wall finishing, offered in the menu…" found no plunges (it wants 8), all else clean. Since wall finishing faces the walls (2026-12-04, on by default) the tool goes down to each waterline turned, Y and A moving with Z, and the check counted only moves of Z alone. It counts every descent with X still: 256 on the finned hub.

### Rotary adaptive finishing with Face the walls: no cut into the hub (2026-12-06)

The PC full run of v1.25.0: usereye's "rotary adaptive finish across its slider" found Mar's impeller cut 3.4-3.6 mm into the hub at finish 0.6 and 1.0 (Face the walls on). Where a turned stretch of a level came back upright, the cuts after it were smoothed from the last cut before the turn, not from where the tool was: a move swinging A 52 degrees from there, split in two, its middle in the hub. Smoothing now starts again after a turned stretch, from the cut where it ends. The impeller at finish 0.6 is within 0.005 mm of the part, at 1.0 within 0.008 mm.

### The part scaled in its setup (2026-12-06)

Mar #30: a part (an STL, a STEP or an OpenSCAD part) scaled as part of placing it. The Part's pane has a Handles row: Position (the arrows), Rotation (the rings) or Scale, one at a time in the 3D view. Scale shows a cube on X, Y and Z (dragged out or in: that axis only) and one in the middle (up or right: bigger alike along all three), 1% at a time (Shift: 0.1%), the percent beside the pointer; and X, Y and Z typed in percent, Locked (on by default) keeping them equal, with Reset to 100%. The part scales about its middle, which stays where it was; each drag or typed value is one edit; its operations' picks stay picked (found again on it) and plan again, and what was typed on the stock (a pocket's box, holes, an outline) stays where it is. The project keeps it as the model's `scale` (the engine scales it after the axis mapping, before the turn); a stock from a file is not scaled with it.

### The holder and shank check faster on 4th-axis parts (2026-12-06)

Mar: the gouge and holder checks took about 75 s after every operation was planned on the
impeller. The holder and shank check confirms its flagged moves in 3D twice, for the tool as it
is and for a near miss fatter, each on its own bar cut by every move before them: on the impeller
the whole 284,553-segment program, twice. Both are now confirmed on one bar, cut once, where they
can be (neither flags a cut above the flutes); the findings are the same, byte for byte. On the
impeller the holder and shank check takes 16.6 s natively (was 24.4 s), and 17.7 s in the browser's
engine (was 28.0 s).

### usereye: rotary adaptive finishing over the axis with Face the walls off (2026-12-06)

The PC full run of v1.25.0: usereye's "rotary adaptive finishing: Y offset 0: over the axis all along" found 2,002 poses off the axis. Since Face the walls (Mar's #15, on by default) the levels on steep walls turn off the axis to face them, whatever the Y offset. The check types Y offset 0 and unticks Face the walls, as a person who wants it over the axis does, and finds every pose over the axis.

### usereye: the cut piece carried on types the Stock's Margin where it is (2026-12-06)

The full run of 12-05 (v1.11.3): usereye's "the cut piece carried on" stopped at "nothing visible to click: #stockPane details.op-more": it opened the Stock's More to type the Margin, which is beside Fit to part since v1.4.0 (with no More when nothing is typed by hand). It types the Margin where it is.

### e2e: contour tabs read the G-code's comment as written (2026-12-06)

The full run of 12-05 (v1.11.3): "contour tabs placed by hand" looked for "contour (with tabs)" in the G-code; since NC comments are never nested (v1.11.2) it is written "(--- contour [with tabs] ---)". The check reads it so.

### e2e: the Stock's types with From a file (2026-12-06)

On main since Stock from a file (v1.24.0), e2e's "stock (its Stock in the tree)" and "the Stock item: its type and sizes" still wanted the Stock's types without it. They want block, round, square, hex, rect and file.

### e2e: every operation type counted with Rotary thread (2026-12-06)

The full run of 12-05 (v1.11.3): "a rotary setup offers every operation type" and "every operation type's new form is fully filled" still counted 26 types; Rotary thread (v1.10.0) is the 27th, offered and filled cleanly. The checks count 27.

### Save with the toolpaths (2026-12-06)

(#29) File > Include toolpaths (under Save as...): ticked, Save and Save as put each operation's toolpath in
the .marcam, with what it was planned from (the part, the stock, the fixture, the tool, its settings and
the operations before it) and the engine that planned it. Opened again, every operation nothing changed
for shows done at once, not planned again; one that changed is planned, with those after it that work on
what it leaves. The operations paused when it was saved come up paused. A file saved by another release of
marcam, or without the box ticked, is planned as before. The box is the project's: off for a new one, as
saved for one opened.

### The eye buttons hide an operation's toolpath again with an operation paused (2026-12-06)

Mar: "the hiding toolpath buttons don't seem to hide toolpaths for the op anymore." With any operation
paused, the playback was opened with the project as typed, not as planned: it planned the paused
operations, and those held behind them, itself (minutes on the impeller), still drew their toolpaths, and
an eye's click hid another operation or none. The playback now plays the project as planned: the paused
and held operations' toolpaths leave the view, and each eye hides its own operation's.

### The wheels fill while a rotary flowline or an adaptive finish is planned (2026-12-06)

Mar: "disabling an op with its checkbox triggers a full replan of every op, and the spinners just spin
without progress." Unticking one of the impeller's operations keeps the ones before it and plans again
only the ones after it, which are planned on the stock it left (and that stock changed). But two of those
showed nothing while they planned: the flowlines filled to a third and stood still (25 s for the one over
the blades' sides), and rotary adaptive finishing only turned its wheel, for 90 s. Now they fill as they
go: the flowlines channel by channel and pass by pass (side by side over the blades' sides), the adaptive
finish through its surface, its steep regions' levels and their walls, move by move. The toolpaths are the
same.

### A click while the toolpaths are being planned no longer leaves the wheels spinning (2026-12-06)

Mar: "clicking an op's checkbox in the plan, or pausing ops, while things are replanning can leave the plan
spinners spinning forever instead of showing progress." A plan made out of date by a click (an operation
ticked off, a pause mark, any edit) ran on to its end, minutes on the impeller, and the plan for the click
waited behind it with every wheel turning and no progress (if everything left was paused, the old plan's
toolpaths even came back when it ended). Now the old plan is stopped at once and the new one starts straight
away, its wheels filling as it goes; the operations the old one had already planned are handed over, so
none is planned twice. (The gouge and holder checks after it run in full that once.)

### Material left: the page's first load no longer held longer for the ray bound (2026-12-06)

The bound on each ray's work (the entry below) made the GPU's driver compile the sharp picture's
programs about a second longer at a browser's first load of a project (Mar's impeller: 7.1 s against
6.2 s; the screen not drawn meanwhile). Its count is now added without a branch inside the inner
loops and looked at only in the main loop, and the fill of a stopped ray's pixel is a loop the
compiler does not unroll: 6.5 s, about as before. The longest draw stays about 0.45 s.

### Material left: no draw of the sharp picture runs near the GPU's reset (2026-12-06)

Mar's impeller with Material left on: one draw of the sharp picture took 1.6 s on the GPU, near the
2 s after which Windows resets it (long draws once bluescreened the PC), since the rotary flowline's
passes along the fillets and edges made its rays far longer. Each ray's work is now bounded: the
longest draw there is about 0.46 s. A ray that reaches the bound (2% of the impeller's pixels, none
of the knob's) is shown as its nearest exact neighbour. The view turns no faster for it.

### Stock from a file (2026-12-05)

Mar: "need a way to have stock be defined by a mesh or an openscad." The Stock pane's type list has
"From a file (mesh or OpenSCAD)": Import... takes an STL, a 3MF or a .scad (its variables listed
under it, as a part's; a change renders it again). It is placed as in its file (a blank drawn with
the part lines up with it), centred on the part or on the part's lowest corner, then turned over and
offset; with the Stock selected, the arrows in the 3D view move it. In a vise it is the block the jaws
grip, on the 4th axis the bar. The simulation, roughing and material left start from its shape. A
saved project keeps the file in it.

### Fixture presets and defaults (2026-12-05)

Mar: "vise and chuck and tailstock need a way to set the defaults and/or have presets." The Fixture pane
has a Preset list for its fixture (Vise, Chuck, Chuck + tailstock): Save as… keeps the sizes shown
under a name, ✕ deletes the preset shown, and "Default for new setups" makes it the one each new setup
of that fixture starts with (★ in the list). Picking a preset fills in its sizes, one Undo step. The
presets are kept in this browser, like the tool library; a project keeps its own sizes.

### Fixture: None (2026-12-05)

Mar: "need a fixturing option that's none, so no fixture." The Fixture's list now has None, in a vise and
on the 4th axis: nothing holds the stock, so no jaws, chuck or tailstock is drawn or checked against the
tool, and the chuck's and tailstock's view toggles go. The sizes typed for the fixture are kept for when
one is picked again. Projects without it open as before.


### Wall finishing facing the walls writes the moves it needs (2026-12-06)

Mar: "fix the facing move count". Rotary wall finishing with Face the walls on wrote far more moves
than its passes need: 1.1 million on a ten-fin hub (73 times the upright tool's), 82,700 on a four-fin
one. Points between a pass's own were turned from a rougher height than the pass's points and swung
some 30 degrees there and back, a degree at a time; the floor passes split their moves far finer than
the part's heights are known, and in channels narrower than their reach went down the middle seven
times. Now 95,500 and 16,900 moves for the same passes, clean of the part.

### The playback's operations on its bar (2026-12-05)

Mar: "the simulation playback should have snap markers in the time line for each op. the time line
should be colored to match the operations"; "there should be buttons that rewind or fast forward to the
next operation boundary and the arrow keys should do that also"; "space should pause/play". Under the
playback's bar, each operation's stretch is in its colour (the legend's and the tree's), with a mark where
it starts, and the bar dragged near a mark snaps to it. ⏮ and ⏭ beside Step go to the start of the
operation before or after; so do the Left and Right arrow keys while the playback is open, anywhere but
in a field or on the bar itself, where they still step one move (Mar's choice). Space plays and pauses
anywhere on the page while the playback is open, not only over the view (not in a field, nor on a
button, which Space presses).

### Parting right through (2026-12-05)

Mar: "parting operations should be allowed to go all the way through". A parting has a Right through
box: ticked, it cuts the part off the bar, the tool's tip 0.2 mm past the axis so no pip is left (Past
the axis, under More, at most 1 mm), no neck to saw. The depth handle and the neck ring go from the
view, the simulation shows the part off the bar, and operations after it are warned about. Left
unticked (the default, and every project as it was) it stops at a neck as before.

### The finish test's chart from the Tools menu and from its grades (2026-12-04)

Mar's #3: which dome and dish got which scallop and feed, the chart the wizard shows after making the
test (its layout sheet, to print or save), now also opens from Tools > Finish test chart (the open
project's test) and from "Show chart" at the top of Finish test grades. The chart itself is unchanged.

### Finish test: its roughing an adaptive rough of the plate's pockets, each picked (2026-12-04)

Mar: "the roughing op should default to an adaptive rough with each pocket picked as a geometry." On the
plate of finish_test_plate.scad the wizard's roughing is now adaptive (a steady load) and its geometry is
the plate's pockets and mark, each picked as a person picks them (listed in its form, found again if the
plate changes). The wizard's own plate "as before" is roughed in rows as before (its mark is a corner cut
down, not a pocket).

### Numbers in a project are read as written (2026-12-05)

The engine read some numbers one bit off (a pick's depth 1.9992602616548538 as 1.9992602616548536), so
the project it gave back was not quite the page's. After Fit to part on a plate whose roughing picks its
pockets, the page then took the edit for not yet written and said idle for a moment before planning it.
Numbers are now read exactly as written.

### Wall finishing facing the walls plans in channels narrower than the ball (2026-12-05)

Rotary wall finishing with "Face the walls" (on by default, since v1.12.0) was refused as too fine to plan
on a hub whose channels are narrower than the ball (ten fins 1.8 mm apart at the hub, a 3.175 mm ball).
There the ball spans the channel, touching both walls, and the tool was turned to one wall at one point and
to the other at the next: the A axis swung some 30 degrees back and forth every 0.06 mm. Where the ball spans
the channel it now stays upright (turning it faces neither wall better), and the turned poses are found with
the quicker drop rotary flowline uses. Elsewhere nothing changes.

### The HOZLY tapered ball nose mills in the tool library (2026-12-04)

Mar: four HOZLY tapered ball nose mills, carbide, 2 flutes, 1/8" (3.175 mm) shank, 38 mm long, 15 mm of
flute: tip R0.25 mm (5.173° half-angle), R0.5 (4.28°), R0.75 (3.348°) and R1.0 (2.386°). They are in the
built-in library and come into "My tools" by themselves; their starting feeds are those of Makera's carbide
ball nose with the same tip.

### Rotary flowline: passes round the blades' leading and trailing edges (2026-12-04)

Mar's #17: on blade sides, where a blade ends before the part and the X range do, passes roll round its end from one
side to the other, a stepover apart from its top down to the channel's floor (turned to face the edge,
A and Y together, with "Face the walls"). The passes along the sides stopped short of the ends and
left them stepped: 0.35 to 0.38 mm left on the test blades' edges, now 0.03. "Wrap the blade edges" in
the form, on by default; off, as before.

### Rotary flowline: a pencil pass along each blade's fillet (2026-12-04)

Mar's #16: on blade sides, once the passes across a side are done, one more along its foot (where it
meets the hub), A and Y together, the tool turned to face the corner. Where the blades lean, the passes
left 0.33 mm in those corners on the test hub; the pencil pass leaves 0.28. "Fillet pencil pass" in the
form, on by default; off, as before.

### Rotary adaptive finishing: Y beyond the ball's radius on steep walls (2026-12-04)

Mar's #15, as for flowline and wall finishing: on the steep walls, the levels' points are turned about
the ball's centre to face the wall but for 15 degrees (off its tip), Y and A together, as far as the
part lets it and the shank and the holder stay clear of it, Y up to 0.8 of the part's radius (no longer at most the ball's radius). On the test blades
the tool's angle to the faces goes from 77 to 19 degrees and it leaves less (0.003 mm, was 0.008).
"Face the walls" in the form, on by default; off, as before. Planning takes longer (about 3.5 times on
the test blades).

### Rotary wall finishing: Y along the passes, the tool facing the walls (2026-12-04)

Mar's #14, as for flowline: with a ball, Y now varies along the waterlines, the tool turned about its
ball's centre to face each point of a blade's face but for 15 degrees (off its tip), as far as the part
lets it. From over the axis (Y offset 0) it reaches the face a blade leans over, which the tool over the
axis left (1 mm on the test blades; now 0.014 mm), and leaves a little less on the other (0.013 mm, was
0.017); from a Y offset typed, about half as much (0.03 mm, was 0.06). "Face the walls" in the form, on
by default; off, as before. Planning takes longer (about 5 times on the finned hub).

### A copied operation starts paused (2026-12-05)

Mar: "copying an op (like the last op) triggers a regen of the op that was copied. it shouldn't". The
original was not planned again, but its copy was planned at once, and its toolpath, the same as the
original's, was drawn over it as it came, so the original looked planned again. A copy (its ⧉, Ctrl+D,
or Ctrl+drag onto another setup) now starts paused, as an operation added with Add operation does:
nothing is planned until its pause mark is clicked.

### Tests: the 4th-axis rest roughing check reads the G-code as written now (2026-12-05)

Its section said rest roughing planned nothing along X, while it did: since NC comments are never nested
(v1.2.12) the pass is written "(--- rest roughing [along X] ---)", and the check still looked for
"(along X)". It now reads either. Nothing changed in the app.

### A library thread mill is planned only for the pitches it cuts (2026-12-05)

A thread mill from the tool library lost its pitch range when it was added to a project, so an
operation could mill a 1 mm pitch with a 0.5 mm pitch's teeth and nothing said so. The range is
kept on the project's tool, and a thread mill planned for another pitch is refused with the reason.

### Material left: the view settles sooner after it is turned (2026-12-05)

Mar's impeller with Material left on: once the view stopped turning, its sharp picture took 5 to 8 s
to come back (9 to 14 s zoomed in). It first cast a rough moving frame for where the view stopped,
which took longer than the sharp one. Where that is so, the sharp picture is now cast at once: about
1 to 2 s.

### Round a boss the thread mill goes in where there is room (2026-12-05)

Threading a boss, the tool always came down and went in from the boss's +X side, into whatever
stood there (a wall, another boss). It now goes in on the side where the part leaves the most room,
+X when that side is open as before; where no side is open far enough it says so.

### A thread mill too wide for the thread's tap drill is refused (2026-12-05)

Inside a hole the thread mill goes down the tap drill's hole, the thread's minor diameter, and its
first pass is there. A tool as wide or wider was planned anyway, its first pass inside out; it is now
refused, with the tap drill's size in the reason.

### A new thread mill's depth follows its pitch (2026-12-05)

A new thread milling operation came with a thread depth of 0.54 mm whatever its pitch (the depth
for a 1 mm pitch). It now comes empty, so ISO metric's depth for the pitch is used (0.541 x the
pitch inside a hole, 0.613 x on a boss) and follows the pitch when it is changed.


### Rotary roughing takes each place down to the part, not to the level above it (2026-12-05)

Where the part's lowest point at some X was between two of the roughing's levels, rotary roughing
skipped that X at the lower level and left up to a step-down of stock above the part there. That
level now takes it down to the part.

### The nightly full run has a backup slot (2026-12-05)

Mar: "just add the backup slot". GitHub started no full run on the night of 12-05 (its scheduled runs are
best-effort). The nightly full suite now has a second slot at 10:47 UTC after the 09:17 one, and a first job
that keeps it to one full run a night: a scheduled run that finds tonight's run already there (or one on its
commit) cancels itself, grey, never red. Tag and on-demand runs are unchanged.

### Rotary threads round the A axis (2026-12-05)

Mar: "cutting threads with the rotary around the A axis". A new operation, Rotary thread (4-axis), cuts an
outside screw thread on the bar the way a lathe does: a 60° V-bit stands over the axis while A turns and X
advances one lead a turn, X and A moving together, the V taken down in radial passes that each take the
same area of it. Pick the turned diameter: its size, its span and the metric pitch for it are filled in.
Right or left hand, several starts, climb or conventional, spring passes. Past a free end the V runs out in
the air; at a shoulder it stops short and lifts straight out. Its default depth puts the V's flanks on the
ISO profile's (7/8 H for a sharp 60° V, half a pitch wide at the pitch diameter). It says so when the bar
stands above the thread's major diameter (turn it first) or the V-bit is not 60°.

### Thread milling on picked bosses (2026-12-05)

Mar: "lets add external thread picking". Thread milling now takes round bosses and pins as well as holes:
a click on a boss's wall or its round top threads it outside, at its own diameter, with the pitch of the
metric coarse thread of that size, from its top down to its foot (a pitch short of it where it stands on a
shoulder). A note says when something beside the boss is closer than the tool needs to go round it and come
in from the side.

### The sharp stock view compiles faster on Windows (2026-12-05)

The first time a project with a simulated stock is opened after the app's shader changed, the 3D
view paused while the GPU's driver compiled the sharp picture: about 7.5 s, twice. The shader is
rewritten so the driver compiles it in about 4.5 s, the same picture.

### Tests: the pocket checks fail on a holder or shank collision (2026-12-05)

The user-eye pocket sections' shared checks (the results' lines, and the simulation's at the end) let
a "Holder/shank collision: N move(s)" line through; they fail on it now, like a verifier issue.

### Material left: no freeze as it is turned on (2026-12-05)

Mar's impeller: the first time Material left was turned on, the page stopped for about 7.5 s, then
again for as long once the view moved. The GPU's driver compiled the sharp picture's programs at their
first draw, and the page waited on it. They are now drawn once ahead, as soon as a project needs them,
without the page waiting: turning Material left on no longer stops it (its slowest frame about half a
second). The first time after the app's shader changes, the 3D view may still pause for a few seconds
while it loads (the rest of the page keeps working); after that, never.

### A click on the 3D view's toolbar picks nothing under it (2026-12-05)

With an operation picking its geometry, a click on one of the view's toolbar buttons (Simulated stock,
Play and the others) also picked the face under the button. Only a click on the view itself picks now.

### The chuck and tailstock view toggles only on a 4th-axis setup (2026-12-05)

The 3D view's chuck (K) and tailstock (L) toggles were meant to show only on a 4th-axis setup, and the
tailstock's only when it has one, but the bar's button style kept them on the screen on a vise setup
too. They are now gone where there is nothing for them to show.


### Material left: the stock no longer looks see-through while the view turns; picks not painted over it (2026-12-05)

Mar's impeller, its adaptive finish selected, Material left on: as the view was orbited, zoomed or
panned, the blades looked see-through and broken up, the hub's end ring and the axes showing through
them, until the view had rested a few seconds. The selected operation's picked faces (there the blades
and hub) are drawn over the stock for the camera as it is, while the sharp picture shown was still of
where the view had been: the two did not line up. At rest they washed out the 0 to 0.3 mm colours.
With Material left on, a selected operation's picks are no longer painted over the stock (Mar's
choice); with it off they show as before.

### Rotary flowline on blade sides: Y along the passes, the tool facing the walls (2026-12-04)

Mar: "a huge improvement to flowline" (the fin walls, finished with one Y offset a side, came out
weak). On blade sides, with the Y offset worked out (0), Y now varies along the passes, X, Y, Z and A
together: at each point of a wall the tool is turned to face it but for 15 degrees (off the ball's
tip, where it does not cut), as far as the part lets it, the ball's centre where it was. On the test
blades the tool met the faces side-on (78 degrees off their normal on average); now 20. "Face the
walls" in the form (on by default); off, one Y a side as before. Wall finishing and the rotary
adaptive finish come next.

### Rotary adaptive finishing leans off the axis only as far as the shank and holder stay clear (2026-12-04)

Mar: "Holder/shank clearance for simultaneous Y/A moves: check shank and holder against the blades and lean
off only as far as is safe." Where rotary adaptive finishing stands the tool off the axis in Y (so the ball
does not cut with its tip), it now checks the tool's shank and holder against the part there as well as the
ball, and leans only as far as they stay clear: a quarter, half or three quarters of the way, or not at all.

### Rotary adaptive finishing picks a painted surface (2026-12-04)

Mar: "Rotary adaptive finish gets painted surface picking (Brush/Patches/Grow) like rotary_finish /
rotary_parallel / rotary_flowline." Selected, a rotary adaptive finishing now offers the same surface
tools: Patches (split where the part turns), Grow (from a click until an edge) and Brush, and finishes only
what is picked.

### The simulation's "deepest gouge" agrees with the gouge check on parts with overhangs (2026-12-04)

Mar's impeller: the simulated stock said "deepest gouge 0.000 mm" at Coarse, then 0.673 mm once the chosen
grid came in, while the gouge check said 0.0045 mm. The gouge check was right. The simulation's map keeps
one radius per ray from the axis, and under blades leaning over the hub a ray crosses the part five times
or more: stock in the gap between hub and blade read as cut into the part (2.3 mm deep at Fine). A cell
read below a part that is a mesh is now checked in 3D: no gouge where the stock there is outside the part,
and where it is inside, as deep as it is from the part's surface (as the gouge check measures), not along
the ray. On the impeller at Fine: 0.0006 mm.

### Rotary rest finishing after a flowline (2026-12-04)

Mar: "Rotary rest finishing: after flowline, finish only what a bigger ball couldn't reach, with a smaller
ball." A rotary flowline over the axis has "Rest after tool": the number of the bigger ball an earlier
flowline finished with. It then cuts only where its own, smaller ball reaches deeper than that one could
(the fillets at the blades' roots, the floors of channels too narrow for it), and goes over the rest.

### The Stock's Margin beside Fit to part (2026-12-04)

Mar: "Stock margin field must NOT be hidden under More; put it right alongside the Fit to part button."
The Margin Fit to part leaves round the part is now on its row in the Stock's pane; the More it was folded
under is gone (it held nothing else).

### The release in the lower right corner is this release, not the one before (2026-12-05)

v1.3.0 showed `v1.2.14-1-gc742bf9` in the app's lower right corner on `:8000` until the next deploy: the
server's checkout is of another clone than the one that tags, and only fetched tags at the next deploy.
`release.mjs` now fetches each tag it pushes into the server's checkout (`:8000`'s, and `:8001`'s for a
stable), so the corner says the release within 5 s of its tagging.

### Tests: the finish test's wizard checked on a refusal it still makes (2026-12-05)

Full-21 (Ubuntu and Windows): "finish test: a flat too big to rough between the domes is refused" still
expected the refusal that v1.1.13 removed (a flat bigger than the ball is now taken, the ball roughing
what it left; "finish test with a flat bigger than the ball" checks that). The wizard went on to make the
project and closed, so the next check, "a material Makera has no feed for is said", typed into a closed
wizard and failed too. The check now gives the wizard a scallop of 0: refused, with why, the wizard left
open, the scallops put back. Nothing in the app changed.

### The release shown in the app's lower right corner (2026-12-04)

Mar: "Show the release version in the web app, e.g. lower-right corner." The page now says which release
it is, small, in its lower right corner: the tag (`marcam v1.2.0`), or the tag before and the commits since
(`marcam v1.2.0-2-gabc1234`), or the commit alone. The server (`scripts/serve.py`) tells it, from git, so
`:8000` and `:8001` each show their own. A click there goes to what is under it.

### Tests: the overloaded operation's entry checked once the playback is at rest (2026-12-04)

Full-19 (Ubuntu): "clicking the overload warning's entry ... jumps to that move" read the playback while
a rebuild that began after the jump was being swapped in. The app goes there (probed on the PC: a click
during a rebuild, and the jump then a forced rebuild, end at the entry, move 1126); the check now reads it
once nothing has been seeking, swapping or opened for a second. Nothing in the app changed.

### NC comments are no longer nested (2026-12-04)

Every warning in an NC file's header was written in two pairs of parentheses, `((Warning: ...))`, and a
tool or note with parentheses in its text (`(T2 90 deg V-bit, ... centreline (Y0))`) nested one comment in
another. The Makera runs them, but LinuxCNC stops on a nested comment. Comments are now one pair of
parentheses with brackets inside. The NC checks in the test suite now refuse a comment in a comment.
The knob goldens change on their tool comment line only.

### An NC export no longer lists the other operations' warnings (2026-12-04)

Mar's impeller-13: the flowline file (one operation, T3) began with eight warnings about T1's adaptive
and indexed roughing, which it does not cut. Each warning now remembers its operation, and an NC export
of some operations writes only theirs, with the program's own notes; the whole program still writes all
of them. The toolpaths do not change; a saved export that carried other operations' warnings shows as
out of sync until it is written again.

### The part's size line stays on one line: the buttons under it no longer move as it comes in (2026-12-04)

Full-19 (Ubuntu): with the X, Y and Z quarter turns clicked one after the other, the Z click landed
beside its button. After a turn the part's size is longer; on a narrower panel (or Linux's wider fonts)
it wrapped to a second line as it came in, and every button under it moved down a line while the
person was clicking. The size stays on one line now; what does not fit ends in an ellipsis, the whole
size in its tooltip.

### Tests: rest roughing's cut length leaves out the hops over what is left (2026-12-04)

The rest roughing test (`rest.rs`) failed after v1.1.12: its "how far the operation cuts" summed every
feed move, and the hops across over what is left, now at the air feed instead of rapids, were 3336 mm of
the 12288. They cut nothing; counted out, the rest pass cuts 8551 mm, exactly as before v1.1.12, under
the 1.5 times the full pass (6446 mm) the test has allowed since 2026-11-22. Nothing changes in the
toolpaths. `rest.rs` (2 s) is now in the fast gate.

### Full suite: the engine's Rust tests in 3 jobs per OS (2026-12-04)

The engine job (64 minutes on Ubuntu in full-20) was the slowest job that gates a stable. It is now three
jobs per OS, `engine-1` to `engine-3`. The first runs the engine part's other steps and the small crates'
tests. The other two split marcam-core's integration tests and marcam-wasm by how long each test file
takes (`scripts/rust-shard.mjs`). Every test still runs, once per run, with its one automatic retry.

### Full suite: usereye's 4 jobs balanced by full-20's times (2026-12-04)

Full-20's Ubuntu usereye jobs took 41, 12, 32 and 21 minutes. The sections are now dealt by their measured
times on both Ubuntu and Windows: by full-20's numbers, at most about 27 minutes of sections per Ubuntu job,
and each Windows job under about an hour.

### Every NC file is checked as a machine runs it (tests) (2026-12-04)

Mar's flowline file on the Z1 had no Y word while the simulation (which plays the toolpath, not the file)
was right. The test suite now runs every posted file through a simple G-code interpreter of its own, from
an unknown machine position and again after every tool change, and checks that the tool goes where the
plan has it and that the file keeps the rules a machine needs (every axis written before a cut, spindle on
and a feed before cutting, A turned only at the clearance, the A wrap, M5 and M30 at the end, no bad
numbers). Every example program, each operation exported by itself, on all four machines; Mar's projects
in the full suite. It found the two fixes above. Nothing in the app changes.

### Rotary flowline on both blade sides with a small ball no longer crashes planning (2026-12-04)

Rotary flowline with Blade sides "both" and a 1 mm ball on the finned hub never finished: a move turning
more than a degree is split in two, and where the tool backs off the wall its middle could land at or
past an end, so the move split into itself until the engine ran out of stack (in the app, planning
stops with an error). Past the depth a rise is split to, the middle now backs off only to an angle
between the ends, else it climbs. Toolpaths that planned before are the same (Mar's impeller-13 files
byte for byte). Found by the NC export checks.

### LinuxCNC programs: the G-code view follows the playback after a tool change (2026-12-04)

LinuxCNC's tool change is two lines (`T1 M6`, then `G43 H1`), but it was counted as one: after the first
tool change every move's line was one off, so the G-code view showed the line before the one playing, and
numbered programs left the `G43` without its number (with no comments it was run into the `M6` line).
Each line of a template is now its own. Found by the NC export checks (`tests/nc_sanity.rs`). The Makera
posts were not affected.

### Full suite: a job's verdict from its checks, not from a report step (2026-12-04)

`scripts/full-suite.mjs` judges a job red by the steps that run its checks (or a cancel or timeout), not by
a step that only reports or keeps the log: full-20's jobs were red on such a step with every check passed.

### Full suite: a job without a flaky check no longer fails (2026-12-04)

Full-20: every job without a flaky check went red at its "report the flaky checks" step, though its
checks had all passed: with no FLAKY line, `grep` exited 1 and the step ran under `-e`. That step now
passes when there is nothing to report.

### Every program says where the tool is after each tool change: Y and A written before the first cut (2026-12-04)

Mar's impeller on the Z1: the rotary flowline file (1 mm ball) never sent a Y word, so the machine cut at
whatever Y the tool length probe left it at, beside the part instead of over its axis, while the
simulation showed it right. The adaptive finishing file had no Y for its first 12,900 lines. The post took
Y (and A) as known from the start. Now the machine's place is unknown when a program starts and after
every tool change: the first move across writes X, Y (0, the rotation axis) and A, at the clearance height,
before anything is cut. In Mar's five exports only that one line changed (`G0 X-10.000 A287.471` became
`G0 X-10.000 Y0.000 A287.471`); the knob's goldens change the same way.

### Planning on every core in the native engine, the same toolpaths (2026-12-04)

The CLI, MCP server, C and Python hosts plan finishing operations (flowline, rotary parallel, adaptive
finish) and the gouge check on every core: the drop-cutter's questions are asked ahead in parallel,
then the operation plans as before with the answers at hand, so the moves, warnings, refusals and
checks are the same bit for bit. The impeller 39.8 → 26.8 s, the finish-test plate 38.3 → 20.7 s. The
web app is unchanged (one thread to its engine).

### Each operation's progress circle shows its own progress and finishes in turn (2026-12-04)

Mar: "the plan generation circles all progress at the same time and finish all at once ... they are
planning sequential ops and should be finishing one at a time in turn." Every operation being planned
drew the same share of the whole plan, and all stayed "being planned" until the whole plan came in. The
engine now names the operation it is at: its circle fills as far as it has got, the ones after it wait
empty, and each one before it shows planned as soon as the plan has gone past it.

### Picking an operation's geometry works while toolpaths are being planned (2026-12-04)

Mar: the geometry picker was sometimes unavailable on an operation. Its faces and features were asked of
the worker that plans, so with a plan running the picker came only once that plan was done, and each pick
waited the same way. They are now asked of the editor's own worker while a plan runs: an operation can be
selected and picked whether it is planning, paused or idle.

### The Fixture's chuck fields keep every digit typed (2026-12-04)

Mar: "why are the chuck parameters ghosted out ... like I can't edit them." Empty, they show their
defaults (65, 30, 0) in grey; typed into, the pane was drawn again after the first digit and the rest
went nowhere: 70 typed in Chuck Ø kept 7. The Fixture pane now keeps the field being typed in, as the
Stock and Part panes do.

### Finish test: a roughing flat bigger than the ball is taken, and what it leaves is roughed with the ball (2026-12-04)

Mar: the Finish test wizard refused "the 3.175 mm flat is too big for the plate's cells: rough with a flat
no bigger than the ball (2.000 mm)" (a 2 mm ball tested, roughed with a 3.175 mm Spiral O, the plate of
finish_test_plate.scad). A flat bigger than the ball now roughs what it can reach, and a rest roughing with
the ball ("Rough what the flat left", first in the domes' file, from the stock the flat left) takes what it
could not, so each dome and dish is finished from the same thin layer as after a flat that fits. The same on
the wizard's own plate, where a flat that left too much between the domes was refused. (A bar on the 4th
axis still takes a flat no bigger than the ball.)


### Rest roughing crosses over what is left at the air feed, not as rapids below the safe height (2026-12-04)

A rest roughing in a vise (a smaller tool after a bigger one) hopped from one stretch of material to the
next as rapids 0.3 mm over what was left. Its G-code check then counted every hop as a rapid below the safe
height: a red issue each (8641 on Mar's finish test plate). Across a hop the tool now goes at the air feed
(five times its feed, at most 2000 mm/min), up and down as before; no rapid goes across below the safe height.

### Save and Save As work while toolpaths are being planned (2026-12-04)

Mar: Save and Save As sometimes got stuck. The project's file was written by the worker that plans, so it
waited until the plan running then was done (minutes on a big part, and never if planning did not end).
It is now written at once by the editor's own worker while a plan runs.


### Full suite: usereye in 4 jobs a side (2026-12-04)

GitHub's full run splits the user-eye checks into 4 jobs per OS, their sections dealt by how long each
takes ("finish test and its profile", the longest, gets a job of its own).

### Full suite: stress in 4 jobs a side (2026-12-04)

GitHub's full run splits the stateful UI tests (stress) into 4 jobs per OS, their scenarios dealt by how
long each takes, so the six "every example" scenarios and the imported STLs spread evenly.

### Full suite: the engine built once a run (2026-12-04)

GitHub's full run builds the WebAssembly engine and the release command line once per OS, in a build
job, and hands them to the other jobs; the browser jobs no longer build Rust at all.

### Browser tests: no wait past 5 minutes (2026-12-04)

Every wait of the browser tests gives up after at most 5 minutes, however it is scaled for slow runners,
and says what it waited on (scaled for CI, a stuck wait could hold its job for an hour or more).

### Full suite: reds already red on the stable do not block the next one (2026-12-04)

Mar's rule: a red that was also red on the current stable's full run (the latest `stable-v*` tag) is
listed by `scripts/full-suite.mjs` as pre-existing: still queued for a fix, and not blocking the next
stable.

### Full suite: nightly, on full-* tags and on demand (2026-12-04)

GitHub's full run (ci.yml) no longer starts on every push to main, on pull requests or every three
hours: it runs nightly (09:17 UTC), on a `full-*` tag and on demand. The fast suite (fast.yml) still runs
on every push and pull request.

### Promotion to :8001: GitHub's full run and the GPU part, no full run on the PC (2026-12-04)

Mar's rule: a stable is promoted on GitHub's full run (its gating jobs) and the GPU part on the PC
(`scripts/gpu-part.mjs`). The PC runs no full suite for a promotion; `scripts/pc-full.mjs` stays for a run
by hand ([release.md](docs/release.md#promoting-to-port-8001)).

### Full suite: one automatic retry, flaky checks listed (2026-12-04)

Mar's rule: in the full suite a check that fails is run again once, by itself (a user-eye section, a
stress scenario or seed, a monkey or fuzz seed, a Rust test by name). Passed then, it says `FLAKY` and its
step passes; failed again, it is red as before. Nothing is skipped. `scripts/full-suite.mjs` lists the
flaky checks for the fix queue. The fast suite does not retry.

### Full suite: gating and monitor jobs (2026-12-04)

Mar's rule: a stable (`:8001`) is gated by the Ubuntu jobs, STEP import, the Windows engine and the GPU
part. Windows' e2e, usereye and stress keep running as monitors; their reds go to the fix queue without
holding a stable back. `scripts/full-suite.mjs` lists gating and monitor reds apart, with each job's
minutes, and exits 1 only on a gating red.

### The stock's outline and the part stay in the view once toolpaths are shown (2026-12-04)

Mar: the stock's outline disappeared when he started changing the stock's size, and the part disappeared
while adjusting the stock (the Part toggle brought back the vise's jaws but not the part). Both had one
cause: once a plan has landed the view shows the playback's scene, which drew neither the stock's outline
(only while an operation was selected for picking did the outline show) nor, after the job had been played
with the simulated stock on, the part (that playback was built without a copy of it, so turning the stock
off left nothing to show until the next plan). The playback now always carries the part and the outline,
shown as the Part and outline toggles say.

### Planning and its checks faster, the same toolpaths (2026-12-03)

The drop-cutter indexes a plan needs are made once: an indexed roughing made each angle's twice and
the gouge check made them again, and every operation of a vise setup made the same one. Each is also
made in about half the time. The gouge and holder checks after a plan take up where the plan before
left off: an edit to the last operation checks only it, an edit that changes no toolpath checks nothing
again. An edit to the setup a carried stock comes from plans only what it changed there. Toolpaths, G-code
and every check's findings are exactly as before. Mar's impeller in the app: 44.5 s → 24.0 s to plan, 20.2 s → 8.2 s
after an edit to its last operation ([gpu.md](docs/gpu.md)).

### OpenSCAD check: the Part pane as the last field was clicked, said (2026-12-03)

Full-16 and full-18, Windows: after a .scad project was saved and opened again, the 2 typed into count_y went
into count_x, the field above. Not seen on the PC in 20 runs (10 with the CPU slowed 5 times). The check now
says, on every run, where count_y was when the click was aimed and at the press, the OpenSCAD line's and the
size line's text and height, whether a render was going on, what was under the press, what had the focus, and
both fields' values after the typing. The check itself is unchanged (diagnostic only).

### One edit, the stock shown: its stock simulated once in the background, not again and again (2026-12-03)

Full-17, Windows: after one edit with the simulated stock shown, the same stock was simulated two and three
times over, back to back, 20 minutes on a slow machine: the plan's own background run, and another asked for
by the playback opening again before the first had its stock. A background simulation of the same results is
not asked for again while one runs or waits; a new plan's results still get their own.

### After Fit to part or Center on axis, the page is busy until the new toolpaths are in (2026-12-03)

Full-17, Ubuntu: after Fit to part, the page said done and nothing waiting while the operations' picks were
found again where the part is now; the edit was not yet in the project and no plan waited. What was read then
was the plan before's, and a moment later every operation showed "changed". From the edit until its plan is
waiting, the page now says "Updating the toolpaths..." and counts as busy (and when nothing is planned, says
again what it said before). The same for Center on axis and any edit that moves or turns the part.

### While the small impeller is planned, its progress wheel keeps moving between its lines (2026-12-03)

Full-suite red on the PC: while the small impeller was planned, the view sat still for 4 to 5 s at a time,
with no new line and the wheel where it was. That happened at every indexed-roughing angle, while the part
was binned for the tool at that angle and its stock cut and seen from there, and while the rotary flowline
sampled the surface before its first pass. The operation's progress wheel now fills on through those steps
as they get done, and lines are passed on every 512 moves instead of 2048. The toolpaths and G-code are
unchanged. Shown on the PC, the impeller opened in the app: the longest still went from 5.2 s to 1.1 s.

### Typing on in the next field after an edit is applied keeps the focus (2026-12-03)

Since the tree is drawn at once on its own edits (0.10.22), an edit applied as its field lost the focus (a click
on the next field) drew the tree in the middle of that click: the next field never had the focus, and what was
typed went nowhere. Full-16, Ubuntu, and the PC: a setup's start lines typed, then its end lines, lost the end
lines. The tree is now drawn right after the click, not in it. Shown on the PC: before, the end lines empty and
nothing focused; after, both kept.

### Paused, the playback's slider stays where it was left while the stock catches up (2026-12-03)

Full-16 on the PC: Pause pressed while the stock was behind the playhead sent the slider back to where the
stock was, then it crept forward as the stock caught up: "Pause stops it" saw it move (34 to 46, 80 to 94).
Paused, the slider now shows where the stock is going, the place Pause left it. Shown on the PC: before,
the slider moved after Pause in both runs; after, 103 to 103.

### The part's buttons stay put while its new size is worked out (2026-12-03)

Full-16, Ubuntu: in a part pane narrow enough for the size line to wrap to two lines, a turn showed "Size ..."
on one line until the new size came, moving every button below it up and back down; a click meant for one
hit another, or nothing. The size line keeps its height meanwhile. Shown on the plate in a 320 px pane, the
size worked out 1.5 s late: before, the buttons moved 17 px and back; after, they stay put.

### Stress: an imported STL waited for, then its first plan, each as long as the app's own waits (2026-12-03)

Full-16 on the PC, from the import's own diagnostic: the import was done, its setup in the project, and the
page busy with the starter operations' first plan, 55 to 69 s in with three suites running at once; one 60 s
wait had held the import and the plan together. The import is waited for on its own, then the plan on the
240 s the stress test's other waits for the app take; the check is unchanged. Test only.

### User-eye's quick turns: the three clicks wait for 0° to be in the project (2026-12-03)

Full-16, Ubuntu, from the clicks' own log: X's press came 0.3 s after 0° was clicked, before 0° was in the
project; the part pane was drawn again after it, its buttons moved, and the press hit no button. The three
clicks now wait for 0° to be in the project and the tree drawn from it; the check is unchanged. Test only.

### User-eye's quick Pause/Play: started from early in the job, playing (2026-12-03)

Full-16, Windows: the speed test's drags were slow enough there for the job to play to its end at x100, where
it stops; the four quick Pause/Play clicks then began from a stop and ended stopped, as they should. The test
now pauses, puts the playhead a tenth of the way and plays before them; the checks are unchanged. Test only.

### Play starts from where the playhead was put, not from where the stock still was (2026-12-03)

Full-16, Windows: the playhead put back (paused) and Play pressed before the stock had caught up there
played from where the stock still was; at the end of the job, it stopped at once. Play now starts from the
place the playhead was put. Shown with the playhead at the end, put back a tenth of the way, then Play: before,
it stopped at the end; after, it plays from a tenth of the way.

### An operation added or deleted shows in the tree at once, not after the engine's check (2026-12-03)

Full-15's stress (Ubuntu, Windows, the PC): an operation added or deleted while a plan held the engine was
missing from the tree, or still in it, until the engine had checked the project. The tree is drawn from the
edit as soon as it is written, then again from the check. Shown with every check 0.8 s late: before, the
stress monkey's seeds 3 and 4 found the tree a row out; after, none.

### Frame-budget test: what the background simulation is doing, said every 20 s while it is waited for (2026-12-03)

Full-14 and full-15, Windows: the wait for the background simulation ran out (at 10, then 20 minutes), the
work in flight young each time it was looked at. Not seen on the PC. The run now says what is in flight and
the engine calls so far every 20 s while it waits, so the next one tells restarted from slow. The checks are
unchanged. Test only.

### User-eye's quick turns: what the page saw of the three clicks, said when one is lost (2026-12-03)

Full-14 and full-15, Ubuntu: X, Y and Z -90° clicked at once turned the part by X and Z only, with the
lost-click fix in. Not seen on the PC. When it happens again, the run says each press, release and click
(on which button, still in the page or drawn again) and when the project's rotation changed. The check is
unchanged. Test only.

### Stress: what the page was doing when an STL import's wait runs out, said (2026-12-03)

Full-14 and full-15 on the PC: the stress test's wait for an imported STL ran out now and then, on a busy
machine and an idle one, and 20 runs since did not show it. When it runs out, the run says the project,
status, dialogs and engine calls three times 5 s apart, saves a screenshot and prints the last console
lines; then it fails as before. Test only.

### A check that says FAIL fails its step of the test run, whatever its exit code (2026-12-03)

`scripts/check.sh` fails a step on any line starting with `FAIL ` in its output, as well as on a non-zero
exit: a guard, whatever a harness's exit code. (Written first as a fix for a viewer monkey that "exited 0
after failures"; that was a gate script reading `$?` after a `$(date)` in its own log line. The harnesses
exit 1 on a failure, as they should.) Tests only.

### The playback and the view without it are not drawn together when it steps aside (2026-12-03)

Full-14 and full-15's viewer monkey: a setup added (continuing) or the tool library opened while a playback
was up drew the playback and the part of the view without it at once, until the next frame put it right.
Stepping aside (nothing to play, picking, a new operation's preview, tabs) now hides the playback in the same
step that shows the part. Shown on the plate: before, both drawn; after, the part alone. The viewer monkey
checks it directly at the start of each seed.

### Each stable release is the next major version (2026-12-03)

Mar: the first stable release (port 8001) is v1.0.0, the next v2.0.0, and so on; features and fixes between
them bump minor and patch as before. `node scripts/release.mjs stable` tags the stable commit with the next
major and `stable-vN.0.0`.

### User-eye's Center on axis with picks: judged once the part has moved and been planned (2026-12-03)

Full-14 on the PC: Center on axis on Mar's impeller first finds the picks again where the part goes (seconds
on it); meanwhile the page still said done from before, and the check read the badges of the plan that came
after as planning. It waits for the move to be in the project, then for the plan, and checks as before. Test
only.

### A part turn or place button clicked while the tree is drawn again is not lost (2026-12-03)

Full-14, Ubuntu: X, Y and Z -90° clicked quickly turned the part by X and Z only: the first turn drew the
part pane again between the second click's press and its release, and the browser made no click of it. A
part button pressed, drawn again, and released on its new self is clicked, as the person did.

### User-eye's overload warning: what the playback does while its entry is waited for, said (2026-12-03)

Full-14, Ubuntu: the playback never reached the warning's move (made again, a seek on its way). Not
reproduced on the PC. While it is waited for, its state is logged every 5 s, so the next run tells slow from
stuck. The check is unchanged. Test only.

### Rust tests' timings: a test running over a minute is not counted as failed (2026-12-03)

libtest's note on a test running over 60 seconds was taken for its result, a failed check, in the timing
report. It is skipped; the result that comes later is kept. Tests' timings only.

### Frame-budget test: the background simulation's hang guard scales with the runner (2026-12-03)

The wait for the background simulation (a hang guard, not a measured check) scales with the runner up to
20 minutes instead of 10 (Mar approved). Full-14's Windows runner was still simulating at 10 minutes; its
snapshots took 7x Ubuntu's (noted in docs/testing.md). Every frame-budget check is as it was. Test only.

### User-eye: the app's load after a navigation waits as long as the runner needs (2026-12-03)

Full-14, Windows: the finned hub's section timed out at 2 minutes while the app loaded again after its
navigation, and the run stopped there (the sections after it were not run). Those waits scale with the
runner (MARCAM_PERF_SLACK), as the later sections' already did. Test only.

### User-eye's Play and Pause: judged once the playhead moves (2026-12-03)

Full-14, Windows: a continuing setup's playback moved only after the 1.5 s the check gave it (4 to 6 by
the time Pause was clicked). It waits for the playhead to move, then checks Play and Pause as before. Test
only.

### e2e Replace model: checked once the replaced part and the Undo are in (2026-12-03)

Full-14 on the PC under load: the project was read before the engine had answered (the page is not busy
while it reads the new part, and the tree reads the project a moment after an Undo). The same checks, made
once the action has landed. Reproduced with the engine's replies 1 s late: red before, green after. Test only.

### SolidCraft adapter test: flowline and wall finishing on the knob cut nothing, and say why (2026-12-03)

Full-14's engine part: the test asked every operation's program on the knob for more than 10 lines,
which flowline and wall finishing (the knob has no channel and no wall for them) met only with the empty
tool change an operation that cuts nothing no longer has. For those two it checks the reason said and no
cutting move, as the registry's own test does. Test only.

### A project opened starts with nothing paused; an operation added shows in the tree at once (2026-12-02)

Pauses are kept by setup and operation id, and opening another project (New, Open, an example) kept them:
its operations with the same ids came up paused, and every one after them held. A project opened now
starts with nothing paused, as a reload does. An operation added while the engine was busy with
something other than a plan (the playback's time estimate after a plan, a preview, the carried stock) was
in the project but not in the tree until that was done; the tree's check no longer waits behind it.
After Open, the page no longer says "Opened" (ready, Generate disabled) over the plan that started
meanwhile, and a project opened while indexed roughing's angles were being found no longer stays
"planning" for good.

### Operations follow the part when the stock changes too, and their typed coordinates follow it (2026-12-02)

Mar: after resizing the stock and turning the part, every operation of the finish test had to be picked again.
Picked operations are found again when the stock changes as well as when the part moves or turns (a depth
from the stock's top is worked out again). In a vise, operations with coordinates of their own (X and Y
ranges, points, outlines, no picks) move and turn with the part about Z; turned about X or Y they are put in
error, saying so, instead of a guess.

### A pick on one of features alike picks that one only; Clear clears (2026-12-02)

Mar's finish-test plate: picking one dome picked four, and × and Clear all did not take them away. A surface's
signature had only its height and area, so surfaces alike (mirror cells) were all found again for one pick; it
now says where the surface is too (saved picks still find theirs). Clear also forgets the picks themselves,
which came back when the operation was next shown.

### Operations after one whose feed changed stay planned (2026-12-02)

A feed changed on one operation marked every operation after it as changed (its badge said to plan it again),
though the engine keeps their toolpaths: where the tool goes does not depend on how fast it went before. Only
an operation planned on the stock the earlier moves left (and a pocket on a bar) is now marked by an earlier
operation's feed.

### Rotary adaptive finishing plans across its whole slider (2026-12-02)

Mar: rotary adaptive finishing on the impeller "is set too fine to plan" towards Best finish (the slider at 0 to
0.4). Its work limit was the one for every operation, set to refuse a mistyped stepover in seconds; at its
best end on a part as fine as the impeller its steep walls alone read some 400 million triangles, every
one a drop of the ball the finish needs. Adaptive finishing (on a vise and round the bar) now has a limit
of 1 billion, about 40 s of planning there natively; the other operations keep theirs. And at 0.6 a move
from one row to the next, 2.5 mm across the hub, cut 0.04 mm into it: it was looked at only at its
middle. Such links are now looked at a quarter of the way along too, and split where the surface stands
above them.

### 0° puts a part in a vise back where it was (2026-12-02)

The Part's turns are about its middle; in a vise, 0° took the turn away but left the part where the turns had
moved it. It now stays with its middle where it is, as it was before the turns.

### An operation that cuts nothing adds nothing to the G-code (2026-12-02)

An operation with nothing in its area still put its tool change and its moves to the safe height in the
program (63 s for nothing). It now leaves only its name there; the next operation changes the tool.

### The part's size in its pane; Fit to part with Margin 0 is flush (2026-12-02)

Mar: "there should be a way to figure out the overall bounding box for a part". The Part pane says the part's
size as it is placed, and where it is. In a vise, Fit to part takes the Margin under the part too, and over it
up to the usual 0.5 mm: Margin 0 makes the block exactly the part's size, flush top and bottom (the default 2
is as before: 0.5 over, 2 under).

### The finish test cut from its .scad, on your stock (2026-12-02)

Mar: the finish test on 3.2 mm stock with a 2 mm ball, each dome and dish in a cell of its own. Tools > Finish
test makes its plate from finish_test_plate.scad at first: its sizes asked (the stock's X, Y and thickness, the
domes' diameter, the cells and walls; the fillets the ball's radius), the .scad offered to download, and kept
with the part (its values change it later). The stock is the plate's box, flush, nothing to face; each dome's
and dish's operation is a pick of its own cell. The plate as before is still there to choose.

### A tool added while the toolpaths are planned shows at once (2026-12-02)

Mar: a tool added from the library while a plan ran, from an operation's tool list or with "+ from library",
was not listed and could not be picked until the plan was done. The project tree waited for the planning
worker to check the project; it now asks another while a plan runs. A tool given a number with the Tool
library's "use as...", or a tool the project uses edited there, also shows in the tree at once (the edited one
planned again). A library tool added to a project still in the old format (the startup example) no longer says
"missing field `kind`".

### Toolpaths drawn as they are planned: each in its own colour, indexed roughing angle by angle (2026-12-02)

The lines of an operation being planned are drawn in its own colour (its swatch's), faint, not the
new-operation colour, which read as part of whichever operation was drawn in it beside them. Indexed
roughing shows each angle's cuts as soon as that angle is done (on the small impeller the view sat
still for 11 s while its later angles were planned), and its lines are no longer drawn first in the
machine's frame.

### A finish profile saved shows on the sliders at once (2026-12-02)

Grades saved to the tool library while an operation with that tool had been looked at before: its finish slider
kept the estimates (the planning had the profile). The forms are now told when a profile is saved or removed.

### Quick clicks on the Part's turn buttons are all applied (2026-12-02)

X, Y and Z -90° clicked one after another before the first had landed: the later turns were made on the
project as it was and lost. Each now waits for the one before.

### A pick sets where a finishing operation cuts, not its old box (2026-12-02)

Mar's finish test on a new plate: a dome picked for a finishing operation cut next to nothing in "0 s", the
operation still boxed in the old plate's X and Y ranges. Faces picked for adaptive finishing, 3D parallel,
waterline or 3D roughing now open its X and Y ranges to the whole block (and its floor to the block's bottom):
what is picked says where it cuts.

### An operation that cuts nothing is not ticked (2026-12-02)

Mar's finish test, its part turned: dome and dish operations planned in "0 s" showed the green tick. An
operation planned with no move at all now shows a warning badge instead, saying it cuts nothing (what it was
picked on, or its ranges, may miss the part).

### A project with your own tools turns, picks and replaces its model (2026-12-02)

Mar: "X -90°: tool library "my-tools" is not loaded". With a tool from your own library (My tools, as the
finish test's), turning the part, sizing the stock, picking and Replace model failed with that error: those
steps did not hand the engine your libraries. They do now.

### Play, then another setup: the part stays (2026-12-02)

Play pressed and another setup chosen before the playback was ready: the first setup's playback, its stock
over the part, was drawn in the new setup's view for a moment. It is no longer drawn there.

### Toolpaths drawn as they are planned (2026-12-02)

Mar: "can you draw the toolpaths as they are being generated? this would give a sense of progress but also
allow people to terminate generation early if parameters look bad". While an operation is planned, its
toolpath appears in the view as it is made (in its own colour, faint), a little at a time. To stop
it, click its progress wheel in the tree: it is paused, and what it had made stays on the screen as not
current; a click on its pause mark plans it again and the finished toolpath takes its place.

### Operations paused from their badge; new operations start paused (2026-12-02)

Mar: "clicking on the toolpath generation wait circle should pause it with a little pause symbol", "new
ops should start paused". A click on an operation's badge in the tree (its progress wheel while it plans,
or its planned or changed mark) pauses that operation: a pause mark in its place, and its picks and
settings plan nothing. The operations after it in its setup (and those of setups made from its stock)
wait on it, with a muted dot: they may cut the stock it leaves. A click on the pause mark resumes it and
plans once. An operation added with Add operation starts paused. The results show not current
meanwhile, and an NC export with a paused operation is not written. Pauses last for the page only (a
reload starts with none).

### Adding an operation no longer shows every operation being planned again (2026-12-02)

Mar: "adding a new operation is triggering a full regen". The engine replanned only the new operation,
but each badge's "as planned" check included the files' operation lists, so an operation added,
deleted, duplicated or moved showed every operation as being planned. Now only the operations from
the change on are.

### The finish slider plans across its range on the 4th axis (2026-12-02)

Mar: "things over 3 fail to plan" (the impeller's flowline, its body picked). Towards Best finish the slider made the
4th-axis finishes' point spacing and tolerance finer as well as their stepover, and the flowline ran past the planning
budget from the middle of the slider on. On the 4th axis it now keeps the operation's point spacing and makes the
tolerance no finer than the scallop. The 4th axis's surface lookup also passes over, at a glance, the triangles that
cannot touch the tool: the same toolpaths, in a third of the time on a fine part (the impeller's flowline at Best
finish: 27 s natively, all of the slider plannable).

Mar: "I don't see the slider for flowline". A new finishing operation with a finish slider (parallel, waterline, the 4th
axis's finishes and flowline) came with the project's first tool that fits, often the flat end mill, and the slider
shows only for a ball. It comes with the project's ball (or tapered ball) when it has one, as adaptive finishing did.

### A part put on the 4th axis centred where it turns (2026-12-02)

Mar: "it still looks like the impeller doesn't center correctly". Put on a rotary setup, and with Fit to part, a
part was centred by its box: the five-blade impeller's hub 0.57 mm off the axis. Where a part turns about an axis
(round, or the same every so many degrees), that axis goes on A, as Center on axis does; the box's middle otherwise.
Saved projects stay where they are until re-centred.

### Sloped, open and through pockets on a faced bar (2026-12-02)

On an indexed bar they cleared from the bar's full radius whatever was cut before them; now from the bar as the operations
before left it, as flat pockets do: on a bar faced down to the rim, no passes in the air.
Mar: "Center on axis: operation "op4": model "part" has no faces to select". Center on axis refused to move a part when
an operation had faces picked or painted on it. It moves it, and the picks follow the part wherever it is moved or turned
(Center on axis, Fit to part, the handles): the same faces, the operation derived from them again.

### A parallel finish after a roughing in one level (2026-12-02)

Mar: "fix the default setting to be reasonable". A new 3D parallel finish after a 3D roughing took the tool's
cutting data's depth per pass (Makera's 0.2 mm for a ball in aluminium): dozens of levels, each at the finish's
stepover (20 h on the finish test's block), and refused as too fine to plan towards Best finish. It takes the
whole depth in one level, as it does without cutting data. Without a roughing before it, it still clears the
stock at the cutting data's depth. Operations already in a project keep theirs.

### The page says it is updating until the newest plan is there (2026-12-01)

An edit made just as the toolpaths of the one before landed was planned while the status already said
"Updated": that plan's last step, the project tree drawn again, now leaves a newer plan's status alone.

### New vise setups: work zero at the stock's top lower left corner (2026-11-30)

Mar: "WCS should default to lower left top face corner of stock". A new vise setup's work zero is there
(a new project's first setup, + Add setup, an import, a 4th-axis setup made a vise one, the finish
test), and follows the stock as it is resized. On the 4th axis the default stays the bar's front on
the rotation axis. Projects saved before keep their zero and their G-code. The finish test's block
was zeroed at its middle; a new test is zeroed at that corner.

### No false gouge where a cell lies on a wall (2026-12-02)

The vise simulation could report a gouge (0.25 mm and more) where a tool ran down a vertical wall only touching it, when a
row of its cells lay exactly on the wall: the part was read at the wall's top there. It is read just off the wall, on its
lower side; a tool that goes into the wall is still said.

### The finish slider on the other finishing operations (2026-11-30)

Mar: the slider of adaptive finishing, from Best finish to Fastest, on the other operations that finish a
surface: 3D parallel, waterline, rotary finishing, rotary parallel, rotary flowline and rotary wall finishing, with
a ball (or a tapered ball). It sets the stepover (the step down of waterline and wall finishing), and with the
tool's finish profile in the material the grades, the stepover and the feed come from that. The smoothing,
the tolerance and the point spacing are kept fine enough for the scallop. Typing the spacing puts it back by
hand. An operation saved before, or added and not moved, is planned exactly as before: the slider shows
about where its spacing is.

### "Overloaded" on a shallow ramp (2026-12-01)

On a bar a shallow ramp could be called overloaded (4.1 times) where it was not: it crossed a layer of the 3D stock's rays. An
operation with up to three such moves has them looked at again on rays four times finer before it is said.

### A slider held still keeps its drag (2026-12-01)

An operation's slider paused on while dragged is no longer drawn again under the pointer, the drag lost: the form
waits until it is let go, then applies where it was dragged to.

### The other finishes keep out of steep walls too (2026-12-01)

Waterline and adaptive finishing cut into near-vertical walls as the parallel finish did (up to 4.5 mm straight down, in a
narrow sliver): a waterline's contour is placed beside the wall, not by a straight line between two grid points; an adaptive
finish's rows and leads are split down to the wall. A rotary finish or parallel with a flat tool and coarse sampling
could cut up to 0.15 mm into an edge. Rotary flowline, wall and adaptive finishing had no such fault.
In G-code: a rotary finish coming down a wall goes straight down it first, then on round (the knob's around-finish:
two moves down its steps each become a few, 7 lines more).

### A parting after a very long finish plans in seconds (2026-12-01)

Found by the planning fuzz: after some hundreds of thousands of moves over its groove, planning a parting took many
minutes to find how much of the bar is left there. Past half a million places along those moves it reads
the simpler stock map, which never says less than is there.

### The finish test on a bar, and its grades (2026-12-01)

Mar: "add the grading step". Tools > Finish test can be cut on **a bar on the 4th axis** (25.4 mm, or the diameter
typed) as well as on a block in the vise: domes and dishes round the bar, each by rotary adaptive finishing
with its own scallop and feed. Its layout sheet and Tools > Finish test grades name them by their A. The profile the grades
give is kept beside the vise block's for the tool and material: a setup on the 4th axis uses the
bar's, one in a vise the block's, each the other's where it has none of its own.

### A parallel finish keeps out of steep walls (2026-12-01)

3D parallel finishing up or down a near-vertical wall went straight from one sampled point to the next, through the wall's
corner between them (up to 2.4 mm deep in a narrow sliver). Its moves are split to 0.02 mm there, as roughing's are.

### Flat pockets on a bar, indexed (2026-12-01)

A flat pocket on a round bar with the bar standing above its rim went down to the rim by rapid, through the bar. The bar there
(as the operations before left it) is cleared down to the rim first, a step-down at a time. Cut down to the rim
already, the pocket starts at its rim as before.

### Rotary adaptive finishing (2026-11-30)

A new operation on the 4th axis, **Rotary adaptive finishing (surface finish)** (`rotary_adaptive_finish`; Mar: "yes,
queue these up"): the adaptive finish of the vise round the bar, A turning with X, on the same finish slider and with
the tool's finish profile. Each region is cut along the bar or round it, whichever is quicker; where the ball
would cut with its tip the tool stands off the axis in Y, to the side and as far as its shank stays clear. A
test bar to calibrate it on is in `tests/fixtures/dome_bar` (four domes and four dishes, with an OpenSCAD
source and a project that cuts each with its own finish and feed).

### Pockets on STEP parts and on the 4th axis, checked (2026-12-01)

Every kind of pocket is picked and cut on a STEP part and at any index of an indexed setup. Put right on the way: an index
typed before anything is picked shows what is up at that index to pick (it was A0's); an adaptive pocket's wall lap could
come down by rapid through a sliver of stock beside the wall where the stock stands above the pocket's rim; a pocket with
a rim over a step lights up its higher walls too; and stock standing above a pocket's rim (a round bar's, mostly) is cleared a
step-down at a time, where the first pass took it all and rapids came down into it.

### A finish on a pocket with a rounded rim stays in it (2026-12-01)

A finishing (or 3D roughing) operation picked on a pocket whose rim is rounded over into the top was bounded by the whole
smooth face and went over the top too: it is bounded by the pocket (Mar's list).

### Pockets open on drafted sides (2026-12-01)

A slot or notch that runs out through a drafted (sloped) outer side is open there, as through an upright one:
picked, cleared past the side (Mar's list).

### An operation with every pick removed is not planned (2026-12-01)

Mar's decision. A pocket, contour, drilling, bore, chamfer or thread mill whose picks are all removed (×, Clear all)
is left out of the toolpaths, the G-code and the time, saved and opened again too, until something is picked again or
coordinates are typed under Advanced. It had gone on cutting what had been picked. Operations that were never
picked (typed coordinates, older projects) plan as before; facing, finishing and roughing with nothing picked work on
the whole part, as before.

### Adaptive roughing off the jaws; picks on a waterline (2026-12-01)

Mar: "yes do those suggestions". Adaptive 3D roughing in a vise ran up to a tool's radius past its range, so below the
jaws' top its edge went past the block and into them (on the impeller 0.4 mm). It now stays 0.5 mm above the jaws
wherever its edge would come within 0.2 mm of their faces, and says so when that keeps it from part of its range. Like
the other patterns, it clears on to the block's edges. A waterline's picked faces were ignored, or with a stepover left
from another type failed the plan: it now cuts only round the faces picked. An adaptive roughing with picks and
stock left on the walls finds its faces with the same tool as the part.

### Undo on a slow machine (2026-12-01)

Undo and Redo no longer say the page is ready while the plan they set off is under way.

### Indexed roughing on a fine part: seconds, not minutes (2026-11-30)

Mar: "indexed roughing doesn't seem to generate ever using impeller-small.stl". Adding it asked the planner for a
preview first, which looked for the angles by itself (five minutes on that part) while the plan waited. It is no longer
asked without them, and finding the angles takes about 2 s there instead of two minutes: the same angles.

### A new setup's stock, and slow .scad parts (2026-12-01)

Mar: "Stock doesn't show up and scad part doesn't load". With the stock's outline turned off (the toggle is
remembered) a new setup's view was empty: with nothing planned yet its stock is now drawn when there is no
part, or when Simulated stock is on. A .scad that takes minutes (impeller_param-small.scad: each blade
worked out again) said "Reading..." and looked stuck: it says how long it has been rendering, and what
the browser has made once is kept, so the same file opens at once the next time. What was edited while a
part was being read is no longer lost. A .scad's quick look (`$preview`) had no effect on variables
worked out from it: it has.

### 3D roughing clears the block to its edges (2026-11-30)

Mar: roughing the impeller in the vise left a thin shell at the stock boundary. The tool's centre stopped at the
part's outline, so a block wider than the part by more than the tool's radius kept a wall. In a vise, a side of the
roughing's range that is at the part's outline (the default) now goes on to the block's edge; a side typed anywhere
else is where the tool stops, as before. Past the outline in Y the tool stays 0.5 mm above the vise's jaws. Projects
roughed before plan again with it. Finishing, picked faces and the 4th axis are unchanged.

The same part showed a 2 mm gouge: going up or down a steep wall between two samples, roughing went straight
through the wall's corner. It now follows the wall there, in steps 0.02 mm across.

Faces, pockets or holes picked on a 3D roughing (the page offers them) made the plan fail; they now limit the
roughing to them, in every pattern and at every angle of an indexed one.

### Makera Studio shows the work area of exported programs (2026-11-30)

Mar: no green rectangle in Makera Studio for a Z1 vise program. The Makera profiles (Z1, Carvera, Carvera Air) write
the tool change as `T<n> M6`; with `M6 T<n>` Studio showed no work area. Nothing else in the programs
changes: every move is as it was. The knob's goldens change in that one line each. Exports written before show as out of sync.

### A new project at once, whatever is being planned (2026-12-01)

New, Open and an example stop the plan of the project before: the new one's tree no longer waits until it is done.
An SVG or G-code file chosen while its operation is still being added goes into the operation's form as it
is then, and applies at once.

### Nothing lost while the engine is busy (2026-11-30)

Found by the full suite on slow machines. While a plan runs: an operation's type changed twice in a row
ends as the last one picked; two operations added one after the other are both added; an operation
added from the detected holes and pockets, or any edit made while another is being checked, is kept. A number
typed in the Stock or Part pane is kept whole when the pane is drawn again as it is typed.

### A pocket with a rounded rim lights up alone (2026-11-30)

On an STL whose rim is rounded over, the top and the pocket are one smooth face: hovering or picking the pocket lit
the whole top, and a click on the top picked it. It is the pocket alone now (Mar's list).

### Pockets that go through, or into another cavity (2026-11-30)

A pocket through the part, whatever its outline, is picked as a pocket (Mar's list) and cut 0.2 mm past where it
comes out. A pocket with an opening in its floor, or whose wall opens into another cavity, is found too: the
outer one down to its own floor, the opening a pick of its own.

### Pockets whose rim crosses a step (2026-11-30)

A pocket cut across a step in the part's top is picked whole (Mar's list) and cleared from its highest rim, a
step-down at a time: one with a flat floor was found before, but from its lowest rim, the first pass as
deep as the step. A terrace beside a higher face, with a pocket in it, is not taken for one open pocket any more.

### The last pick can be removed (2026-11-30)

The × on a pocket's, contour's or drilling's last pick (or Clear all) brought it back, and with a pocket the flat
face of the same outline beside it (Mar): with no picks kept, they were worked out again from the operation's
coordinates, as for a project from before picks were kept. An operation whose picks are all removed now has none
(`picks: []` in the project), saved and opened again too; its coordinates stay, under Advanced, as before.

A flat face could be picked and not be in the list: its area's last digit had changed on the way through
the engine, and the pick was looked for to the last digit.

### Pockets open at the part's side (2026-11-30)

Slots open at one or both ends, and notches in a side, are picked as pockets on the part (Mar's list), whatever their
floor. The tool runs past the open side, so nothing is left at the edge. A flat floor can still be picked
as a flat face.

### The stock follows when played at once and turned (2026-11-30)

Mar: "if you orbit during sim playback, the material cutting doesn't update (but the tool keeps moving)". Played
the moment the playback opened, the mesh it follows with was not begun until the next pause, and the picture meanwhile
fell seconds behind as the view turned. It is begun at once.

### Less memory (2026-11-30)

Mar: "just do 1 and 2". The gouge check of indexed roughing holds the part turned to one angle at a time, not to
all of them (0.8 GB less on the impeller), and the workers that find indexed roughing's angles are ended once idle for
15 seconds. The results are the same.

### The sharp stock keeps up with the playback (2026-11-30)

Mar: "yes I want playback sped up too". While the playback plays or the slider is dragged, the stock shown is a
fine mesh that only the new moves' cuts are worked into, so it follows the tool at every speed and the view
turns as it plays; dragged back, the stock goes back with the slider instead of waiting for it to rest, and the tool
stands where the slider is at once. Stopped, the picture is the exact one, as before. (The mesh is ready some
seconds after the playback opens; until then, and zoomed far in, it is drawn as before.)

### A setup's material and G-code output shown (2026-11-30)

Mar: "yes show the things hidden by the css bug". The setup's details show its **Material** and its
**G-code output** (numbered lines, no comments, start and end lines). They were in a part of the
form hidden there since the stock got its own pane. They apply as typed, like the panes beside them.

### The sharp stock turns and zooms smoothly (2026-11-30)

A fine mesh of the sharp stock is made in the background, from the tools' own sweeps, once its picture stands
(some seconds: coarse first, finer as it goes) and is what the view turns and zooms with; at rest the picture
is the exact one, as before. Close in, where the mesh would show, it is drawn as before.

### A setup's work zero (WCS), picked in the view (2026-11-29)

Mar: "need a way to pick / edit the WCS for a setup". A setup's details have its **Work zero**: what
X0 Y0 Z0 is on, an offset from there, and the register (G54 and on). **Pick** shows the stock's and
the part's corners and centres as dots in the 3D view; a click on one, on a face (its centre), or
on a hole or a cylinder (its axis) puts the zero there. A triad stands at it while the setup is
selected. It follows the stock and the part as they change; the toolpaths don't change, the G-code's
numbers do. On the 4th axis the zero stays on the rotation axis: the bar's or the part's ends, or a
picked face's X. (The form that had it before was hidden in the setup's details, its presets were
fixed numbers, and a 4th-axis setup had none.)

`marcam work-zero`, `workZero()` and `marcam.work_zero()` give and set the same; see docs/api.md. A
setup without it posts exactly as before. A custom toolpath posted as its own lines is re-posted
from a moved zero, with a warning: its lines were left unmoved. The setup's form (its name, machine
and material) no longer puts back edits made beside it since it was opened.

### The stock opaque with an operation selected (2026-11-29)

The faces to pick on were drawn faintly through the simulated stock, all of the part: it looked translucent.
Now what is picked or under the pointer is coloured, where the stock does not hide it; the rest is not drawn.

### Finish test: cut by adaptive finishing itself (2026-11-29)

Mar: the finish test's default settings "are not going to produce good surface finishes". Each dome
and dish was cut by plain parallel passes along X, which stand up to 0.18 mm high on the fronts and
backs; each is now cut by adaptive finishing as it comes, only its scallop and feed set: 0.004 and
0.01 mm, either side of the usual 0.0063 (their middle), at 100 and 130% of Makera's feed. The zones
graded are those it makes (a dome's top, sides, foot fillet and floor; a dish's rim, sides and
bottom). Tests and profiles made before are read as they were. Simulated, the scallops are the same
on every side: 0.003 and 0.008 mm.

The block the wizard makes had triangles lying over its pockets along their right walls (part of
the wall would have stayed uncut): its height is checked everywhere against the true shape.

### Pockets of any floor (2026-11-29)

A pocket whose floor is not flat (filleted, domed, sloped, stepped, or between sloped walls) is picked on the
part like any other, by its rim: its outline is the walls', not the flat patch of its floor. A Pocket operation
on it is cleared level by level, at each level only where the part is below it (the floor's stock to leave kept),
by the same offset loops or adaptively; the steps it leaves are for a finish, as the pick's note says. Flat
pockets are found and planned as before, and the G-code of every saved project is the same.

### The sharp stock with an operation selected, and before a setup's first (2026-11-29)

With the simulated stock shown, an operation being picked for leaves it as it is: drawn exact, at rest, as the
view turns and as it plays. The faces to pick on are over it, see-through, and are picked by a click as before;
while it plays they are out of the way. A setup that goes on from the one before shows the piece it gets drawn
exact, with no operation in it yet.

### Finish test: domes and dishes (2026-11-29)

The finish test's block is four half domes standing in a pocket and four dishes cut in beside them
(Mar), both with the same settings: scallops of 0.005 and 0.02 mm, feeds of 100 and 150%. The domes' feet
have fillets of the tested ball's radius, the dishes' rims are rounded by it; the feet are graded too,
and the feed along corners is slower the worse they are. The dishes are graded in zones of their own (rim, uphill and downhill side, front and back, bottom), and
their grades are what adaptive finishing goes by in hollows, the domes' everywhere else. Finish
profiles saved from the test of 12 domes are read and used as they were. 100% is Makera's feed for
the tool in the material, at Makera's speed (500 mm/min at 12000 rpm for the 3.175 metal ball in
aluminium; it was 818, calculated); where Makera has none it is calculated, and said so.

### A tapered ball's own shape on the 4th axis (2026-11-29)

The 3D stock took a tapered ball for a full ball of its shank's size (material left, the playback, the sharp
view) or a flat of it (rest roughing, the rapid check, overloaded moves): it is its own ball and cone now, as
in a vise. Rest roughing after one can change: it sees what the tool left.

### The 3D stock under a ball (2026-11-29)

The 3D stock took too much where one of its lines passed slanted under a ball (up to 0.8 mm for a ball of
1 mm radius): the 3D material left report said gouges that were not there, and rest roughing and the rapid
check on the 4th axis could take stock for gone that stood. An impeller with two finished sides: 3,646
points inside the part before, none now; its G-code the same. Rest roughing
planned after ball operations can change slightly: it sees the stock they left.

### Material left at sharp edges (2026-11-29)

Material left, in the view and in the reports, took some points beside a sharp edge to be inside the part
and read them as none left. Which side a point is on is now told by all the faces that meet at its nearest
point. Reports' numbers change a little: on an impeller with two finished sides, 6,159 points over 0.05 mm
where 6,122 were counted, 3,646 inside the part where 3,698 were.

### No "Toolpath cuts" colour (2026-11-29)

View > Colours had a colour for the cuts that did nothing: each operation's are drawn in its own
colour, set in the tree. Removed.

### Rotary flowline on picked faces (2026-11-29)

Rotary flowline takes the operation's face picks (Features, Patches, Grow, Brush): with picks it finishes
only where the tool touches them, over the axis or on blade sides, up between. The Y offset worked out for
a blade side is then the picked side's. With none it is as it was.

### The sharp stock view in a vise and for carried pieces (2026-11-29)

The stock is drawn exact, from the tool's own sweeps, for every setup: a vise's block, a bar lying or
standing in the vise, a square or hexagonal bar (it was drawn round), and a piece a setup before cut,
turned over, tipped, or moved between the vise and the 4th axis. The cuts of the setup before are drawn
from its own moves, not from samples of them. At rest, as the view turns and as it plays. In a vise,
material left is coloured over the part (beside it the stock is plain).

A flat tool's sloping moves (a ramp's floor) are shaded as the surface the tool's edge sweeps. With no
operation in a setup yet, a carried piece is still drawn from its samples.

### Picking a surface finer than the part's faces (2026-11-29)

A finishing operation on a mesh (rotary finishing, rotary parallel, 3D raster, waterline) picks with four
tools: **Features** (as before), **Patches** (the part split where it turns, the pieces clicked; its
Edge and Patch sliders say how finely: on a 355,710-triangle impeller each blade side is one), **Grow**
(from a click over the surface until an edge; a small fillet is one) and **Brush** (dragged over the
part, its size on a slider). **Erase**, or Shift, takes away. Each pick is planned again and can be
undone; only what is picked is finished. It is kept in the project with the operation, as the part's
triangles: another part is said so, to be painted again.

Faces picked on a rotary finishing were cut short where their angles passed 360 degrees, or cut
nothing (the part's angles taken for A); they are kept to all the way round now. Alike faces (an
impeller's blades) had one id, which named only one of them: numbered.

### Found by the full suite (2026-11-29)

- Rotary deburring planned its edges in another order from run to run: the same project, other
  G-code. Always the same now.
- The last picked face unpicked left a facing cutting its area; now the whole top again.
- The feeds calculator's note vanished as its feeds were applied, and they could miss the form.
- A downloaded file's data was let go after a second: on a busy PC it might not be written.
- Adaptive finishing panicked at the edge of its field in debug builds.

### Finish test and finish profiles (2026-11-29)

Tools > Finish test makes the project that calibrates adaptive finishing for a tool in a material:
the dome grid block (a step off the corner by dome 1,1 says which way round it is) faced, roughed,
and each of 12 domes finished by one-way passes along X with its own scallop (0.002 to 0.02 mm) and
feed (60 to 150%); a layout sheet to print. Tools > Finish test grades takes the grades read off it,
1 to 5 for five zones of each dome (one tap fills a dome), shows the finish profile they give
(scallop and feed for each grade, the tip's zone, where levels take over, the scallop factor) and
saves it with the tool in the tool library, one for each material. Adaptive finishing in that
material then has the calibrated grades on its slider and takes its stepover and feed from them,
never past what was tested.

Drop-cutter queries pass over groups of triangles, and for a ball the triangles whose plane cannot
hold it: adaptive finishing of a part of 150,000 triangles, refused as too fine, is planned.

### A picked entry hovered lights up on the part (2026-11-29)

Hovering a picked face, hole or edge listed in an operation's settings lights it amber on the part
in the 3D view, fainter through whatever is in front of it (an edge: the edge itself), until the
pointer leaves it. The camera and the layout stay as they are.

### Why an operation is not added (2026-11-29)

A new operation that cannot join the list yet says why beside Add operation: nothing picked (what
to pick), no G-code, a field refused, or waiting behind the toolpaths being planned. Left before it
was complete, it says it was not added. An add waiting while a plan landed was dropped: fixed.

New or Open while an example was still loading: the example came back over it. Fixed.

### All of Makera's tools in the library (2026-11-29)

The built-in library holds all 129 cutters Makera sells (it had 15): single flute and corn end
mills, ball nose (metal and not), ball nose engraving, engraving, chamfering, drills and thread
mills, each with its flutes, neck, cone, shank and stickout, and speeds, feeds and depths by
material. Tools have a neck (`neck_diameter`, `neck_length`), checked like the shank. A drill is
for drilling only and a thread mill for thread milling only; both were refused before. The
Fusion 360 import reads necks, shank cones, thread mills and drills' feeds. The tool picker's
search takes words in any order.

### Adaptive finishing (surface finish), vise (2026-11-29)

A finishing operation for the whole surface (or the faces picked) at one scallop height: rows where
it is shallow, levels where it is steep, the shorter of them between (the splits at 35 and 55
degrees), pencil passes along corners, each spaced by the slope and the curvature there. One
slider, from the best finish (a 0.002 mm scallop) to the fastest (0.02 mm), with the finish grades
5, 4 and 3 ticked on it as estimates, the grade and the planned time beside it. On the dome grid
(tests/fixtures/dome_grid) with a 3.175 ball the predicted scallop is the one asked for on every
flank of every dome, to 17%; a parallel finish at the same scallop leaves 6 to 12 times as much on
the flanks its passes step down, and takes 3.4 times as long when made fine enough for them. No
calibration yet (the scallop factor is 1.3).

Drop-cutter queries pass over the triangles that cannot be the highest: about twice as fast on a
finely faceted part, the same results.

### A tool's reach checked on the stock as cut (2026-11-29)

A rotary operation was refused when the bar's radius less its deepest tip was over the flute
length less 1 mm, whatever the operations before it had cut away: a 2 x 6 mm ball was refused on
the small impeller, where it reaches. Nothing is refused for that now: the holder and shank check
tests the stock as cut, also finds stock taken above the flutes, warns within 0.5 mm, and names
each operation with the flute length or stickout that clears it. A cutter under 3.175 mm with no
shank given has a 3.175 mm one, and the tool library and the new-tool dialog take a shank diameter,
the length of its taper and a stickout. A check that could not run is said, not shown as clear.

### 3D roughing: rapids through stock (2026-11-29)

3D roughing (zigzag, one-way) came down by rapid to just above what the level above was taken to
have left. A row climbing a steep wall goes straight from one sample to the next, above the surface
between them, so more stood at a wall's foot than that: the rapid went through it (3 on the dome
grid, 150 with its points 1 mm apart). A descent now comes down by rapid only to just above the
lowest the tool has been at that place, else to above the block. Checked by simulation over 13
settings, in the fast suite.

### GPU tests guarded (2026-11-29)

After three bluescreens from the GPU driver under browser tests: one test on the GPU at a time on
the whole machine, stopped with its browser killed when the driver logs a reset (nvlddmkm 153);
the suites that time no frames run in software GL.

### The fast suite, serious breakage only (2026-11-29)

`scripts/check.sh --fast` had grown to 45 minutes. It now builds, runs the engine's unit tests,
every golden G-code, export, gouges, collisions and simulation, the command line, the WebAssembly
engine, the app's core (loads, plans, simulates, plays, saves G-code) and the core path as a person
drives it; 10 minutes at most. Everything else is the full suite's: it runs in the background,
every check whatever fails, and `scripts/full-suite.mjs` lists its failures. `usereye.mjs --fast`
and `--only "<heading words>"` run the core path, and one feature's section with it.

### The simulated stock always sharp, moving or playing; a colour bar for material left (2026-11-28)

The exact stock is drawn pixel for pixel every frame while the view orbits or zooms and while
the playback plays: never a coarser picture scaled up. Each pixel's hit point, normal and
colour are kept; as the view moves they are moved to where they now land and lit again, and
only the pixels no sample reaches are cast (a pixel between two moved samples within 2 pixels
takes the nearer, until the view rests and is cast whole). Material left colours every pixel
while moving too (never the operations' colours over it). With Material left on, a colour bar
in the view's corner says what the colours mean; click its ends to type other extents (mm),
↺ puts back 0 to 0.5 mm. While the view
moves, the rays are cast a batch at a time, one batch on the GPU at a time: the page keeps its
frames, the picture steps when a view is dear. As many rays
together as the GPU bears by its own clock, the pixels that want none turned away first, and those
of a moving picture straight through what is known empty (a grid of cells the engine works out): on
a knob 41 pictures a second at x10 where there were 14, 28 scrubbing where there were 4.

The sharp view is of a round bar's stock (the 4th axis). A block in the vise, and a setup that takes
the piece the one before it cut, are drawn from the grid as they were.

### Rotary flowline on either side of the blades (2026-11-29)

A blade that leans over its channel hides that side from a tool over the axis: one side of an
impeller's blades was finished, the other kept the terraces of the operation before. Rotary
flowline's **Blade sides** (over_axis, as before; plus; minus; both): the wall at each channel's A+
or A- end, or the one and then the other, the tool off the axis in Y, with passes a stepover apart
along the wall itself. **Y offset** 0: the least that reaches what can be reached, worked out for
each side. A ball tool. On a 20 mm impeller with a 2 mm ball: 0.003 mm left on both sides of the
blades (0.10 on the one before), 3 minutes more.

The simulated stock took a move with the tool off the axis, A turning, at the A it ended at: cuts
of 0.1 to 0.5 mm into the part that were not there ("deepest gouge"), and material left wrong by as
much. The G-code was right. Rotary wall finishing with a Y offset showed it too.

### The command line and the browser plan the same (2026-11-29)

Indexed roughing's start angle was looked for over the part by the browser's workers (parts over
20,000 triangles) and over 5 mm of bar past its ends as well by the planner: other angles, so other
toolpaths, on the command line. Both look over the part. A test compares every line of G-code.

### OpenSCAD parts with live variables

A part can be an OpenSCAD `.scad` file (Import part, Replace model, or dropped on the page). Its
Customizer variables are fields in the Part pane, in the file's groups, with its limits and
choices; a changed one makes the part again in the background, in place (placement, setups and
operations kept, as Replace model does), and plans again. The latest value wins; a value OpenSCAD
cannot make is said beside the fields and the part kept. A file using `$preview` shows that look
first. A `.marcam` keeps the STL (so every other marcam reads it as any part) with the `.scad` and
the values beside it. OpenSCAD runs in the browser (`scripts/get-openscad.sh`). Not yet: files that
`include`/`use` others, and fonts for `text()`.

### A parting dragged into place; cuts into the part said by operation (2026-11-28)

A parting selected has handles in the 3D view: a red one slides its line along the bar (held at the
part's ends, marked green), a blue one sets how deep it goes (never right through); the
groove is drawn at its width, on the side it goes. New **Tool's side**: left of the line (as
before), right, or centered. Its X, side and depth are in its form, not under Advanced.
A parting starts from what the operations before left over its groove (in 3D), not from the bar, and
never rapids below it, whatever `top` is typed. A rotary pocket's cuts are kept out of the part (at one
point of 75,000 it was 0.5 mm into a fin).

A parting never goes right through: a new one stops at a neck of 0.5 mm radius (or as deep as the
flutes reach), to saw by hand; a depth under 0.2 mm typed is kept at 0.2, with a note, and one in
a project is planned at 0.2, with a warning. Other necks are as they were.

The gouge check is by operation, not by tool, and has partings and rotary pockets in it: each
operation that cuts more than 0.1 mm into the part is named in red with how deep and where
("op3 parting cuts 3.40 mm into the part, at X -11.59 A 120.0"), and its program's tab is no longer
OK. A parting left inside the part was not seen before.

The development server (`scripts/serve.py`) takes a burst of connections (it dropped some, and a
page could sit at "Loading engine...") and keeps them open.

### A goes the short way between operations and in exports (2026-11-28)

A rapid that would wind A by more than a turn and a half goes the short way to the same angle, the
moves after it counted from there. An exported file started by winding A to where the operation
before it in the program had ended (42 turns, and 42 back: 17 of the 24 minutes a Z1 showed for a
7 minute finishing). Each file starts with A from 0 to a turn, and on the Makera machines one that ends
past a turn ends, at the safe height, with A the short way to a whole turn and `G92 A0`, so the next
file does not wind it back. The Z1's A rapids are timed at 1800 deg/min (5 rpm), what its controller
shows.

### An X range off the part is said so (2026-11-28)

An operation on the 4th axis whose X range is not over the part (or not over the bar) is refused
with where each is ("op 2 rotary_parallel: its X range 59.6 to 69.6 is off the part, at -12 to
-2"): its tool had nothing under it, went down to the axis and was refused for its flutes' length
instead. Fit to part takes the operations along with the part, as moving it does, and all of what
is placed along the bar goes: X ranges, a parting's groove, a knurl's ends, a chamfer's edge, holes
and outlines (before, only the X ranges, and not with Fit); a quarter turn, which keeps the part's
front where it is, leaves them. A rotary finish, parallel,
flowline or wall finish whose range runs past the part's end with bar beyond it, and with no
minimum radius, stops half the tool's radius past the end, with a warning, rather than going down
the end face into the bar. The flute-length error names the operation and the X and A of its
path's deepest point.

### NC exports plan nothing (2026-11-28)

Adding, deleting, renaming an NC export or ticking its operations no longer generates the
toolpaths again: its G-code is made from the toolpaths already planned (a new engine call,
`postExports`), and no operation is marked changed (the exports, and a file written, were part
of what the tree compared). Each export's line shows its G-code's state live beside whether the
file is in sync: waiting on its toolpaths, generating, ready, or an error and why (in its
tooltip). A new export's line is brought into the list's view at once.

### NC exports: named sets of operations, each to its own .nc file (2026-11-28)

As Fusion's NC programs: under a setup's files in the project tree, **NC exports** lists named
exports. Ctrl-click operations (from any file) and press **+ New**, or tick them in the
export's details; name it and press **Write**. In Chrome and Edge the first write asks where to
save the file and later writes go to the same file; other browsers download `<name>.nc`. The
G-code is the planned toolpaths of its operations (what was simulated), joined with a safe way
in between them (retract, tool, over the start). Each export's line says whether its file is
**in sync** or **out of sync** with the toolpaths, updated as they update in the background.
The tree's list also keeps its scroll when it is drawn again (it went back to the top after
each plan).

### STEP import: no missing faces, and big parts drawn whole (2026-11-23)

A face SolidCraft's kernel cannot trim (one wound round a closed surface that no iso line can
seam, as an impeller's hub floor between twisted blade roots) was left out, so the part came in
with a hole. Such faces, and bodies the kernel cannot mesh, are now meshed by `marcam-step`
from the file itself, within the chord (warning: "face #N meshed from the file"). The web app's
3D view kept every n-th triangle of a part over its display budget (a STEP part at 0.01 mm has
about 440 000), which drew it striped with holes; it now merges nearby vertices instead, so
the part stays whole. Planning always used every triangle.

### Project files are TOML (2026-11-19)

Projects are written as TOML (`name.marcam.toml`), easier to read and edit by hand: the
model's key order, `[[setups.operations]]` tables, no unset fields, numbers as typed,
comments allowed. Part files stay beside it by relative path; the web app saves one
`name.marcam` file (a zip of `project.toml` and the part). JSON keeps reading: `.marcam.json`,
`.project.json` and 0.1 `.job.json` files open as before; `--json` writes JSON. The examples'
projects are now `examples/*/*.marcam.toml` (the 0.1 `knob.job.json` stays, for the goldens).
New: `marcam convert`, `marcam::project_file`, Python `marcam.to_toml`, WebAssembly `toToml`,
`bundleWrite`, `bundleRead`. See docs/api.md, "Project files".

### Renamed: 4cam is now marcam (2026-11-17)

The GitHub repository is now [malvira/marcam](https://github.com/malvira/marcam). Everything
that carried the old name was renamed:

| Was | Now |
| --- | --- |
| crates `fourcam-core`, `-cli`, `-wasm`, `-py`, `-gpu`, `-capi`, `-fixtures` | `marcam-core`, `marcam-cli`, ... |
| Rust library `fourcam` | `marcam` |
| command `4cam` | `marcam` (`4cam` is kept as an alias) |
| C library `fourcam_c`, header `fourcam.h`, functions `fourcam_*` | `marcam_c`, `marcam.h`, `marcam_*` |
| Python module `fourcam`, FreeCAD package `fourcam_freecad`, macro `4cam_plan.FCMacro` | `marcam`, `marcam_freecad`, `marcam_plan.FCMacro` |
| npm package and web files `fourcam.js` / `fourcam.wasm` | `marcam`, `marcam.js` / `marcam.wasm` |
| SolidCraft plugin `fourcam.zip` | `marcam.zip` |
| project files `.4cam.json` (`"format": "4cam-project"`) | `.marcam.json` (`"marcam-project"`) |
| profile formats `4cam-machine`, `4cam-tools` | `marcam-machine`, `marcam-tools` |
| `$FOURCAM_PROFILES`, `%APPDATA%cam\profiles` | `$MARCAM_PROFILES`, `%APPDATA%\marcam\profiles` |

Still read: `.4cam.json` projects, `4cam-machine` and `4cam-tools` profiles,
`$FOURCAM_PROFILES` and an existing `4cam` profile folder (when there is no `marcam` one),
and the web app's settings saved under `4cam.*`.

The G-code is unchanged: no program text carries the name.
