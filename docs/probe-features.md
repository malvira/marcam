# Probe features (design, step 1: nothing built yet)

Sacrificial bores, pockets and bosses machined into the stock in an early setup, probed at the
start of a later setup (after a flip, a turn, a re-grip) to put that setup's work zero (WCS) on
them, and machined away afterwards. Branch `feature/probe-features`.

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

## The one geometric rule that shapes it

After a **flip**, the face cut in setup N faces down. A blind pocket or a boss cut from the old
top is hidden in the vise. What setup M can probe:

| setup M vs N | probeable features |
| --- | --- |
| flipped (x180 / y180) | **through** features only: a through bore, a through pocket or slot, a through notch at the stock's edge (its walls are seen from both faces) |
| same face up (z180, a re-grip, a shift) | any: blind pocket, bore, boss |
| 4th axis, turned about X | features on the bar's end face or a radial bore at index A (v2, not v1) |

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

Planning delegates: `bore` -> the Bore strategy (rings + helix + spring passes), `pocket` ->
Pocket (rect), `boss` -> Pocket with `paths = [ring outline, circle island]` (rectangle bosses the
same). No new G-code is written for cutting. Defaults on add: Ø10 bore/boss, 12 x 12 pocket, depth
4 mm (through for a bore if the next setup is flipped), placed by the engine in the stock margin
outside the part's footprint and the jaws (`probe_feature_spot`), moveable by a handle (reusing
`dragsnap.js`).

Constraints checked at plan time (all warnings in the op's amber line, like the add-op reason):
inside the stock, clear of the part's mesh footprint (+ 1 mm), clear of the jaws' zone, bore/pocket
at least probe ball Ø + 2 mm across, tool smaller than the feature, probeable in the setup(s)
that use it.

### 2. How a later setup anchors its WCS to it

New anchor variant, nothing else in `resolve` changes:

```
WorkZero::Feature { op: "<op id>", z: "top" | "floor" }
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

### 3. The probe G-code

A feature anchor also turns probing on: `ProbeZero` (from 44p) gets `feature: Option<ProbedFeature>`
filled in `plan_program` the way `block`/`jaw_top` are (kind, the centre and size in this program's
work coordinates, the walls' depth). `post::probe_feature_lines` writes after the header, before
the first tool. Shared start as 44p's: probe tool change (or the "length offset must be active"
note), `M0` to jog the probe over the feature (inside the bore, within the pocket; beside the boss),
a comment "MACHINE CHECK NEEDED".

All touches at the probing depth (default 3 mm below the setup top; a through feature is probed
there too), each: `G38.3` protected descent (stops on contact, no alarm) + `M0` "did it reach
depth?" check (as 44p), then per wall `G38.2 <axis><far> F100`, back off 1 mm, `G38.2` again
`F30`, back to the centre.

- **Bore / pocket**, per axis: touch -wall, touch +wall; centre = midpoint. The ball radius cancels
  out of the centre; it only matters for the size check (measured width + 2r vs nominal; a warning
  comment line if off by > 0.1 mm, which means a chip or the wrong feature).
- **Boss**: the same from outside: `G0` to beside the boss, `G38.3` down, `G38.2` in from -X, then
  from +X, then -Y, +Y (four descents, each with the `M0` check).
- **Z** (top): as 44p, one `G38.2 Z` on the stock face next to the feature; (floor): `G38.2 Z`
  at the pocket's centre (the ball sits on the floor, `G10 L20 Z` with the floor's known depth
  less nothing, the ball's tip touches).
- **Setting the zero**, which depends on the controller (profile flag `probe_math`):
  - *Math-capable* (`probe_math: true`: LinuxCNC-type, Fanuc/Haas macro B): the touches are read
    from the probe result parameters (`#5061..`), `G1` to the midpoint, then `G10 L20 P<n> X<..> Y<..>`
    where the value is the centre less the work zero (the same arithmetic 44p's block uses).
  - *No math* (the Z1 stock firmware, per `a-flat-probe`): the program touches and prints `[PRB]`; a
    small page (the a-flat-probe `index.html` approach, in the Work zero pane under "Probe
    results") takes the pasted console text and returns the `G10 L20 P<n> X.. Y.. Z..` line to send
    in MDI. Fallback if the user will not paste: touch -wall, `G10 L20` as if the feature were its
    nominal size, touch +wall and print it; the centre then carries half the size error (about
    0.01-0.03 mm from a bore cut with the same tool and spring passes). Marked in the program.
  - Every case: the NC check (`nc_check`) already reads G10/G38 on the 44p branch; the feature
    block adds no other word.
  Nothing here has run on a machine; it says so in the program, as 44p does.

### 4. How it gets removed

By construction a feature sits in waste: outside the part's footprint and the jaws (checked in
1). It then goes with the cut-out: the part's outside contour/outline/parting in the last setup
removes the margin around the part, features included. The engine checks this with the simulation
it already has (`verify.rs` and the final stock): after the last setup, material still in the
feature's footprint outside the part's mesh -> "this probe feature is still on the stock after the
last setup" with a "Remove it" button that adds an ordinary Pocket/face op over its footprint at
the end of the last setup, editable like any op. A feature that sits in the stock the user keeps
(a plate left as a block) is the user's call: the warning can be dismissed (`keep: true` on the op).

## Where it touches the code

- `job.rs`: `Operation::ProbeFeature`; `ProbeZero.feature`; serde, `ops.rs` registry + `defaults`,
  `kind_of`, `check`.
- `strategy/`: a thin `probe_feature.rs` delegating to `bore`/`pocket`.
- `work_zero.rs`: `WorkZero::Feature`, `resolve`, `words`, `feature_points`; `describe` for the web.
- `post.rs`: `probe_feature_lines` next to 44p's `probe_lines`; profile key `probe_math`.
- `lib.rs`: `plan_program` fills `ProbeZero.feature`; probeable / removal checks (`verify.rs`).
- web: `tree.js` (add-op menu entry + its fields), a handle via `dragsnap.js`, `wcs.js` (a "feature"
  kind of dot and one dropdown group), probe settings (tool, ball Ø, calibrated radius, feed, depth)
  shown in the Work zero pane only when the anchor is a feature. No other layout change.
- tests: core (zero follows a bore through a y180 carry within 1e-6; boss/pocket/bore golden
  G-code; probeable false for a blind pocket after a flip; removal warning), NC check on the
  examples, `usereye` path (add a through bore in setup 1, flip, anchor setup 2's WCS to it, see
  the probe block and no removal warning), a flip added to the `op_block` test part.

## Open questions for Mar

1. **Flip = through features only** (above). OK? Can the Z1 cut through the stock in the vise
   (parallels / spoilboard clearance), or should the default depth stop short and the flip case be
   a through *notch at the stock's edge*?
2. **Z1 firmware**: confirmed no variables on stock. Paste-back page (accurate) or the nominal-size
   fallback (no extra step, ~0.02 mm)? Does the community firmware have a macro/variable form we
   should target with `probe_math`?
3. **Probe**: which tool number and ball Ø do you use, and is its radius calibrated?
4. **Removal**: is "goes away with the cut-out, warn otherwise" right, or must every feature get
   its own removal op?
5. **44p**: it is held and not run on a machine. Land it first (this reuses its `ProbeZero`), or
   build the feature probing on a copy of it and let 44p stay held?
6. **Z**: top of the stock is enough, or do you want the pocket's floor as an option?
7. **4th axis** (bar end face / radial bore): later (v2), agreed?
