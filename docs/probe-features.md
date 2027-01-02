# Probe features

Built 2026-12-20 as designed below, with these differences: the feature is its own operation type
`probe_feature` (its fields `shape`, `x`, `y`, `width`, `height`, `ring`, ...; `job::ProbeFeature`,
lowered to a Bore or Pocket when the job is made), `WorkZero::Feature { op, at }`, and handles in
`web/probegizmo.js` and on the work zero's triad (`web/wcs.js`). The warning checks and the
reachability test described below are not built yet.

Sacrificial bores, pockets and bosses machined into the stock in an early setup, probed at the
start of a later setup (after a flip, a turn, a re-grip) to put that setup's work zero (WCS) on
them, and machined away afterwards. Branch `feature/probe-features`.

**Revised 2026-12-19 (Mar):** features are placed and moved by hand with gizmo handles (no automatic
placement), and marcam writes **no probe G-code**: the operator probes the features at the machine
and sets the origin. marcam only machines them and, if asked, writes the setup's G-code numbers
from a feature, so the operator's zero on it is the program's X0 Y0. Sections 1 and 3 below are
rewritten for this; the old probe-G-code design is dropped (survey 44p is no longer a dependency).

## What the code has today (read for this design)

- **Work zero** (`work_zero.rs`): `PostOptions.zero` is an anchor (`WorkZero::Stock | Part | Point`)
  plus a typed `origin` offset. `resolve` turns it into the zero in the setup's coordinates at plan
  time. Nothing planned depends on it: the post writes G-code numbers from it
  (`post::shift_work_zero`). `box_points` / `face_points` list the points the web pane draws as
  dots (`web/wcs.js`, engine call `workZero`).
- **Carry** (`job::Carry`, `carry.rs`): setup M's stock is what setup N left (simulated, a block's
  cells keep top and bottom), moved by `rotate`, `turn`, `shift`. `Carry::map(p)` takes a point of
  the earlier setup into this one, exactly. `WorkZero::Point` already follows the part this way.
- **Ops that need no model**: `Bore { points, diameter, depth }` and `Pocket { rect | paths
  (even-odd, islands), depth }` take plain XY numbers. A boss is a Pocket with an outer outline
  and a circle island. No new cutting strategy is needed.
- **Probing**: the held branch `feature/survey-44-probe-zero` (64c18553, survey 44p; "not yet run
  on a machine") adds `post.probe` (`ProbeZero`) and `post::probe_lines`: probe tool change, an
  `M0` jog stop, `G10 L20 P<n>` on the jogged spot, `G38.3` protected descent + `M0` check,
  `G38.2` onto the face, `G10 L20` from the touch less the calibrated ball radius, a jaw-clearance
  rule for Y faces. It probes the **block's corner and faces** only. `a-flat-probe/` (Z1 stock
  firmware: G38.2/G38.3 work, `[PRB:x,y,z:1]` is printed, **no variables or math**) shows the
  touch pattern (fast F600, back off 1 mm, slow F30) and the paste-back-into-a-page approach.

## The one geometric rule to know (Mar 12-20: the user chooses where features go; this is only a warning, never a restriction)

After a **flip**, the face cut in setup N faces down. A blind pocket or a boss cut from the old
top is hidden in the vise. What setup M can probe:

| setup M vs N | probeable features |
| --- | --- |
| flipped (x180 / y180) | **through** features only: a through bore, a through pocket or slot, a through notch at the stock's edge (its walls are seen from both faces) |
| same face up (z180, a re-grip, a shift) | any: blind pocket, bore, boss |
| 4th axis, turned about X (indexed or kindless bar; not a Rotary-kind setup) | a feature indexed to an angle `index_a` on the bar (3+1: a flat or radial hole); a work zero on it puts X0 on it and A0 at its angle (Mar, 2026-12-20: "X and A zero"), see [4th axis](#4th-axis-indexed-x-and-a-zero) |

The engine can check this, not just document it: with the carried block (top and bottom per
cell) it tests that at the probing depth below setup M's top the feature's wall cells are material
and its inside is empty (`probeable`), and warns in the setup if not.

## Design

### 1. How a feature is defined

A new operation type `probe_feature` (registry entry, `ops::kind_of` -> `"probe_feature"`), not a
separate list: it uses the tree, tool picker, ordering and checks that exist, and the work zero
can name its op id.

```
ProbeFeature { tool, kind: "bore" | "pocket" | "boss",
               at: [x, y]            // centre, setup coordinates, snapped like the facing handles
               size: f64 | [w, h]    // bore/boss diameter; pocket w x h
               depth: f64            // below the stock top; "through" = stock thickness + 0.5
               through: bool, in_process, leave_* as the Bore/Pocket ops it delegates to }
```

Planning delegates: `bore` -> the Bore strategy, `pocket` -> Pocket (rect), `boss` -> Pocket with
`paths = [ring outline, circle island]` (a rectangle boss the same). No new G-code is written for
cutting. New features start at the stock's centre in the view and are **placed by hand**: a gizmo
handle in the 3D view drags the centre in X and Y (snapped like the facing handles, `dragsnap.js`,
Shift for 0.01 mm), a second handle sets size, typed fields in the op for exact numbers. Nothing
is placed or moved automatically.

Checks at plan time, warnings only (amber line, as the add-op reason), never moves it: inside the
stock, clear of the part's mesh footprint (+ 1 mm) and the jaws' zone, tool smaller than the
feature, feature wide enough for a probe (info: a typical ball is 2 mm), probeable in the later
setup (see the flip rule above).

### 2. How a later setup anchors its WCS to it

New anchor variant, nothing else in `resolve` changes:

```
WorkZero::Feature { op: "<op id>" }   // X and Y only: Z is the operator's (Mar 12-20)
```

`resolve` finds the op in its source setup, takes the feature's centre, and maps it through the
carry chain (`Carry::map` for each hop from the source setup to this one, the same exact
composition `Point` gets). X and Y are the centre (for a pocket/bore/boss, the average of the
two touches per axis). Z is the setup's own stock top by default (`top`), or the pocket's floor
(`floor`, only when the floor is open to this setup). The typed `origin` offset still applies, so
"G54 on the bore centre, then 12.5 / 7 to the part's corner" is one anchor and one offset. If the
chain is broken (a setup in between is not `from_previous`) it is refused with a message, like
`Point` on a setup with no model. `feature_points` (new, beside `box_points`/`face_points`) lists
every feature of the earlier setups as a "feature" `ZeroPoint`, so the existing pick dots in the 3D
view and the dropdown in the Work zero pane just gain a kind. 4th-axis setups: the zero stays on
the rotation axis, so only a feature's X is taken (as `Point` does).

### 3. Probing is the operator's

marcam writes no probe cycle, no `G38`, no `G10 L20` for it. The operator probes the feature at the
machine with their own routine and sets the work offset. What marcam does is make the program's
numbers agree: with `WorkZero::Feature` the setup's X0 Y0 (and Z0 if `z` says so) is the feature's
centre, plus the typed offset, so "zero on the bore centre" at the machine is exactly the program's
zero. The program's comment says so ("Zero: probe bore (op 3), X.. Y.. from the setup's"), and the
Work zero pane shows the feature's centre and size and, for a bore or pocket, the walls' positions
relative to that zero (so the operator knows what the probe should read). The 44p branch is not
needed.

### 4. Removal is the user's

marcam does nothing about removing a feature (Mar 12-20): no warning, no "Remove it" button, no
automatic op. The feature is an ordinary op; the user adds whatever op removes it, when they like.
The simulation shows what is left as it does for any cut.

## Also: translation handles on the WCS (Mar 12-20)

The work zero's triad in the 3D view (`web/wcs.js`: `makeTriad`, `place`, drawn at `originOf`) gets
drag handles so the zero can be moved by hand, with or without a feature:

- One arrow handle per axis (X red, Y green, Z blue, the colours the triad has) and a small centre
  handle that drags in the view's plane (X and Y). Dragging along an axis changes that axis of the
  setup's typed offset, `post.origin[k]` (the same field the pane's X/Y/Z boxes edit through
  `onField`, so the boxes, the G-code comment and the triad stay in step); the anchor does not
  change. Moved by hand off a feature anchor, the offset is what is typed from it.
- Snaps by the one rule (`dragsnap.js`): 0.1 mm, Shift = 0.01 mm at a tenth of the travel.
- Rotary setups: only the X arrow (the zero stays on the rotation axis; Y and Z are refused as now).
- A drag is a live edit of the offset (no replan: nothing planned depends on the zero; only the
  G-code's numbers change), committed on release as one undo step; double-click on a handle resets
  that axis's offset to 0 (as the range handles' double-click reset).
- Not shown while picking an anchor (`pick`), and the handles do not hide the pick dots.
- Test: usereye path (select a setup, drag the X arrow, the X box and the program's `Zero:` comment
  follow, one undo restores it).

## Scrub fields that move it live (Mar, 2027-01-01)

X, Y, the top and a bar's index angle are scrub fields, as the sizes and the depth are. While one is
scrubbed, nudged or typed in, the outline and the handles follow at once from the form; it is applied on
release: one edit, one plan, one undo. X was not one because `tree.js` keeps positions (`x`, `top`,
`index_a`, ...) out of the scrub fields, and `y` was never on that list; the other operations' positions
still are. An empty top shows the stock's top in grey and is scrubbed from there.

## Diameter (Mar, 2027-01-01)

A bore's and a boss's size is called **diameter** in the form, its tooltip and the 3D handle's readout; a
pocket's stays **width** (`fieldName` in `web/tree.js`), changing with the shape. The field is still `width`
in the project, the registry and the API.

## X, Y and Z handles (Mar, 2027-01-01)

"probe feature needs X Y Z handles to position it." Three arms stand at the feature's centre, drawn as
the work zero's triad (`axisArm` in `web/wcs.js`, used by both):

- **X, Y**: that axis alone, 0.1 mm steps (Shift 0.01 mm at a tenth of the travel), snapping to the
  middle as the centre handle does. The centre still drags both, the size handles are as they were.
- **Z**: where the feature starts, its field `top`; `depth` is kept, so the floor moves with it. At the
  stock's top (within 0.3 mm, or above it) `top` is emptied: the stock's. It stops 0.1 mm above the
  stock's bottom.
- **On a bar**: X along the bar, Z out from the axis at the feature's angle (`top` is then a radius, at
  least 0.1). No Y arm: the centre handle, dragged round the bar, sets the angle.
- A double click puts X or Y back to the middle (the centre: both; on a bar X alone), Z to the stock's top.
- The fields follow, and it is applied on release: one edit, one plan, one undo.
- X and Y reach 36 px past the size handle on their side. An arm seen within about 14 degrees of end on
  is hidden. Where handles lie close, the one nearest the pointer is taken. The Z arm takes the place of
  the blue top handle every operation with a top has (`rangegizmo.js`, `ownTop`); the depth's stays.

**A top below the stock's.** The stock above the feature is cleared first, at the same steps: a bore's
helix starts over it, a pocket is cleared down through it, and a boss's post is cut down to the top too,
with its ring. Before, the tool went straight down through that stock at the plunge feed on a vise.
On a vise this is how any bore or pocket is planned ([architecture.md](architecture.md), "A top set down
in the block"). `ProbeFeature::lower` adds `clear_above` to the Bore or Pocket (a field not in the
registry): a boss's post is cleared with its ring, and a bore on a bar starts over the stock too, which an
ordinary one there does not. How high the stock stands is what the operations before left along its cuts
(`stock_above`), and on a bar `bar_over`. A top at or below the stock's
bottom is refused. With `top` empty, or at the stock's top, the program is the same as before.

## Snapping to the part's centre lines (Mar, 2026-12-20)

Dragging a feature's centre snaps X and Y, each on its own, to the middle of the part's box (the
stock's when the setup has no part) when within 1 mm of it. Faint lines across the stock at those
middles are drawn during the drag, the snapped one lit; the readout says "part centre". Shift (fine
adjust) leaves the snap off. `web/probegizmo.js`; usereye "probe features".

## 4th axis: indexed, X and A zero (Mar, 2026-12-20)

On a bar (a rotary setup, 3+1) a probe feature has `index_a`: the A angle the bar is turned to while
it is cut, as every indexed 3-axis operation has (`x` along the bar, `y` across; the tool comes down
on the bar's top at that angle). It is cut as the Bore or Pocket it lowers to, with that index.

A later setup's work zero on it, on a bar setup:

- **X0** is the feature's X, carried through the setups' stock: a bar turned end for end flips X.
- **A0** is the angle the feature faces out at in that setup, carried the same way: the angle is
  measured from up, so a turn end for end about Y mirrors it (60 becomes 120). The operator probes
  the feature at the machine and sets A0 there. The program's A words are written from that zero (an
  op indexed to A 90 in the setup posts as A -30 with A0 at 120), and the program no longer zeroes A
  where it starts (`G92 A0`), since the operator has set it. The header comment says so ("probe it
  and set A0 at its angle"). Every move is written from it: rotary moves, the poses of an indexed
  or simultaneous operation, and the program's start (the setup's A 0 is the angle less). A
  program that ends with A outside 0 to 360 from that zero turns A back to the nearest whole turn,
  the probed zero again, and writes `G92 A0` there, as every program does: the zero stays where it
  was probed. Y0 and Z0 stay on the rotation axis, as they always do on a bar.
- A carry that leaves the feature not facing straight out from the axis (a bar turned about Z, say)
  is refused for the zero ("does not face out from the rotation axis in this setup").
- The Work zero list names it with its angle ("probe bore centre (probe1, A 120°)").

In the 3D view the feature's centre handle rides on the bar: dragged, its X moves along the bar
(0.1 mm steps, Shift 0.01 mm, snapping to the part's middle within 1 mm with a ring round the bar at
the middle) and its angle round it (whole degrees, Shift 0.1°, snapping to a quarter turn within 2°);
the outline and the size handles stand where the tool comes down. Engine: `Project::probe_axis`,
`work_zero::zero_a`, `post::shift_a_zero`, `PostOptions.a_origin`. Tests:
`crates/marcam-core/tests/fast/probe_feature.rs` (the bar fixture
`tests/fixtures/probe_feature/probe_bar.marcam.toml`) and usereye "probe features on the bar".

## Where it touches the code

- `job.rs`: `Operation::ProbeFeature`; serde, `ops.rs` registry + `defaults`,
  `kind_of`, `check`.
- `strategy/`: a thin `probe_feature.rs` delegating to `bore`/`pocket`.
- `work_zero.rs`: `WorkZero::Feature`, `resolve`, `words`, `feature_points`; `describe` for the web.
- `lib.rs` / `verify.rs`: the reachability warning; the zero comment.
- web: `tree.js` (add-op menu entry + its fields), a handle via `dragsnap.js`, `wcs.js` (a "feature"
  kind of dot and one dropdown group), the feature's handles (position, size). No other layout change; no probe settings.
- tests: core (zero follows a bore through a y180 carry within 1e-6; boss/pocket/bore cut as the Bore/Pocket ops they delegate to; the program writes no G38; probeable false for a blind pocket after a flip), NC check on the
  examples, `usereye` path (add a through bore in setup 1, flip, anchor setup 2's WCS to it, see
  no probe code in the program), a flip added to the `op_block` test part.

## Open questions for Mar

None. Settled: bosses stay; the anchor is the feature's centre in X and Y (Z the operator's);
offered on vise, indexed (3+1) and kindless bar setups (not a Rotary-kind setup, which takes the turning operations only) (Mar, 2026-12-20: they may serve to establish A with the three-Z-probe method). On an indexed or bar setup it is cut at its `index_a` (0 unless set) as the bore or pocket it lowers to; the zero stays on the rotation axis, so a work zero on it takes its X and A (see [4th axis](#4th-axis-indexed-x-and-a-zero)); removal is the user's; marcam writes no probe G-code; placement is
by hand with handles; the WCS triad gets translation handles.
