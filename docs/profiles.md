# Machine profiles and tool libraries

marcam keeps what it knows about machines and cutters in two versioned JSON formats. Built-in
ones live in `crates/marcam-core/profiles/`. Your own go in the user profile folder (`marcam profiles dir`) or, in
the web app, in browser storage.

## Machine profile (`"format": "marcam-machine"`, `"version": 1`)

```json
{
  "format": "marcam-machine", "version": 1,
  "id": "makera-z1-4axis", "name": "Makera Z1 with 4th axis",
  "vendor": "Makera", "model": "Z1",
  "sources": [{ "url": "...", "note": "what came from where" }],
  "kinematics": {
    "linear": [
      { "letter": "X", "direction": [1, 0, 0], "min": -10, "max": 200, "max_feed": 4000, "max_rapid": 4000 }
    ],
    "rotary": [
      { "letter": "A", "axis": [1, 0, 0], "carries": "workpiece", "handedness": "right",
        "continuous": true, "max_feed": 21600 }
    ],
    "spindle_axis": [0, 0, 1]
  },
  "rotary_envelope": { "max_diameter": 80, "max_length": 150 },
  "spindle": { "min_rpm": 0, "max_rpm": 13000, "power_w": 150 },
  "max_feed": 4000,
  "tool_changer": { "kind": "manual", "max_tool_diameter": 8 },
  "notes": ["anything uncertain"],
  "post": { "...": "G-code templates, see below" }
}
```

**Kinematics.** Kinematics is a general description. It has any number of linear axes and
any number of rotary axes. Each rotary axis has its axis of rotation, what it carries
(`workpiece` for a table or rotary chuck, `tool` for a head), its handedness, and either
`continuous` or `min`/`max` in degrees.

The same format describes:

- a 3-axis mill (no rotary axes);
- a 3+1 machine like the Z1;
- later, 5-axis trunnions or head-head machines.

Today's rotary strategies need a rotary axis about X (any letter). The limit check says so
if a machine has none.

**Axis directions and posting.**
- **Linear `direction`.** This is the tool's motion relative to the work when the axis
  moves positive. Fusion 360 machine files give the carriage's own direction instead, so the
  importer reverses axes that move the table rather than the head. A Makera table's Y
  `[0, -1, 0]` becomes `[0, 1, 0]`.
- **The axis map.** marcam's toolpaths use one convention: X, Y, Z are the tool's motion
  relative to the work, and A turns the work right-handed about +X. When a profile loads,
  `axis_map` works out each word for this machine:
  - each linear word comes from the axis that moves the tool along that direction, with its
    sign;
  - the rotary word comes from the axis about X, with its letter;
  - the rotary sign flips for a left-handed axis, for an axis along -X, and for a head that
    turns the tool instead of the work.
- **The post writes through that map.** Every built-in profile maps one to one. A machine
  whose A turns the other way gets every A word negated, and is still correct.
- **Unsupported.** Linear axes that are not along X, Y or Z are refused.

**Units.** Linear values are in mm and mm/min; rotary feeds are in deg/min.

**Optional fields.** Anything a source doesn't give is left out, and the reason goes in
`notes`.

**Post templates (`post`).** These fields control the G-code marcam writes:

| Field | Meaning |
| --- | --- |
| `feed_mode` | How the controller reads F on moves that include A: `degrees_as_length` (GRBL/Smoothieware, F along the X-Z-A vector with degrees counted as mm), `linear_only` (F for the linear axes; a pure rotation in deg/min), `inverse_time` (G93), or `surface_speed` (Makera Carvera: mm/min of surface, the rotation counted as its arc at the tool's distance from the axis, from the work Y and Z, plus `surface_radius_pad`), or `linear_or_arc` (Makera Z1: mm/min along the linear axes or the rotation's arc at the tool tip's distance from the axis, whichever is longer, no pad; a pure rotation in deg/min). |
| `surface_radius_pad` | `surface_speed` only: mm the controller adds to that distance (stock Carvera firmware: 15, i.e. 30 mm on the diameter; community firmware 2.1.0c: 0). |
| `decimals` | Number of decimals in axis words. |
| `origin_comment`, `preamble`, `reset_rotary`, `tool_change`, `spindle_on`, `dwell`, `postamble` | Lines of G-code. They may contain `{tool}`, `{rpm}` and `{safe}`. |
| `pause` | The word that pauses the program for the operator (a tool swapped in by hand, a pose it cannot reach): `M0` when unset. The Makera profiles (Carvera, Carvera Air, Z1) say `M600`: Carvera firmware comments M0 out (it does nothing), and M600 is its pause. Not yet checked on a machine. |
| `canned_cycles` | `true`: the controller runs G81/G83 drilling cycles (G80, G98), so a drill operation asking for one is written so (LinuxCNC's profile has it; the Makera ones do not). Default `false`. |

**Validation.** A profile is checked when it loads. The error names the field, for example
`axis X: min -10 must be below max -50` or `axis letters repeat`.

**Limit check.** After planning, `check_limits` reports problems with the job and its
toolpaths:

- *Errors*, which the machine cannot do:
  - spindle rpm outside the range;
  - stock larger than the rotary envelope;
  - a tool wider than the spindle takes;
  - a tool number outside the ATC slots (unless the setup's G-code options fit the tools into
    them, `changer_slots`, survey item 44), or `changer_slots` more than the changer has;
  - X or Z travel exceeded;
  - A outside its limits.
- *Warnings*, which run but not as planned: feeds or A rates above the controller's caps. The
  post holds every F it writes to the profile's `max_feed` (`Machine::cap_feed`, from the profile's
  cap; not G93's inverse-time F), including F read as deg/min on a turn alone and the F of
  simultaneous X-Y-Z-A moves, and the estimate reads that F, so a job at the cap runs as long as
  estimated; the warning says the planned feed was higher. Only the profile's top-level `max_feed` counts
  (not a per-axis one), and a machine saved as JSON and imported again keeps it. Feeds under the cap are written as planned.

`marcam run` prints both kinds and fails on errors. The web app shows them per program.

## Tool library (`"format": "marcam-tools"`, `"version": 1`)

```json
{
  "format": "marcam-tools", "version": 1, "id": "makera-starter", "name": "Makera starter tools",
  "tools": [
    {
      "id": "spiral-o-metal-3.175x12", "number": 1,
      "name": "Spiral O Metal 3.175 x 12 mm (single flute)", "vendor": "Makera",
      "shape": { "kind": "flat", "diameter": 3.175 },
      "flute_length": 12, "overall_length": 38, "shank_diameter": 3.175, "stickout": 20,
      "flutes": 1,
      "presets": [{ "material": "aluminium", "rpm": 12000, "feed": 500, "plunge": 200 }]
    }
  ]
}
```

### Cutting data (`presets`)

Each row is a tool's starting values for one stock material and, optionally, one operation
type. A new operation in a setup whose `material` is set takes the row that fits best: its
type in that material, then any type in that material, then its type in any material, then a
row with neither; with none, the computed defaults stand (0.025 mm per tooth at the setup's
spindle speed, depths and stepovers from the tool size). A project can give a library tool
rows of its own (`cutting` on the tool entry), which win over the library's when equally
specific. Materials match ignoring case, spaces, `-` and `_` ("aluminum" is "aluminium").

| Field | Meaning |
| --- | --- |
| `material` | stock material (`""` or absent: any) |
| `op` | operation type (`"pocket"`, `"rotary_turning"` ...; absent: any) |
| `rpm` | the spindle speed the feeds are for: they are scaled to the setup's speed (same chip load) |
| `feed`, `plunge` | mm/min (a roughing+finishing operation finishes at 85% of the feed) |
| `stepdown` | depth per pass, mm (not for a 3D parallel finish after a 3D roughing: that one takes the whole depth in one level) |
| `stepover` | mm (an operation that takes its stepover as a fraction of the tool gets it divided by the diameter) |
| `ramp_angle` | degrees |

Changing a setup's material later changes only the values its operations still have from the
old material; values typed over are kept.

These are the shapes a tool can have, and how the strategies use each:

| Shape | Fields | Used by the strategies as |
| --- | --- | --- |
| `flat` | `diameter` | a flat end mill |
| `ball` | `diameter` | a ball end mill |
| `bull` | `diameter`, `corner_radius` | a flat end mill (conservative: a flat cutter never goes lower than the bull nose could) |
| `vbit` | `angle` (included), `diameter`, optional `tip_diameter` | a sharp cone (the tip flat is ignored) |
| `tapered_ball` | `tip_diameter`, `taper_angle` (each side from the axis, deg), `diameter` | a ball of the tip's size blending (tangent) into a cone up to the diameter; drop-cutter, scallop stepover and simulation use the true shape (a taper of 0 is a plain ball). The GPU simulation has no such shape, so these programs run on the CPU |
| `drill` | `diameter`, `point_angle` | a flat tool only drilling takes (its point at the hole's depth) |
| `thread_mill` | `diameter`, `angle`, optional `pitch` ([smallest, largest]) | a V-bit only thread milling takes, its `pitch` kept on the job's tool: a thread mill planned for another pitch is refused |

### What is above the flutes: shank, stickout, holder

A tool's body above the cutting edge is checked against the stock (see `marcam run`'s
"holder/shank check"). Library and inline tools take these fields. Every one has a default:

| Field | Meaning | Default |
| --- | --- | --- |
| `flute_length` | cutting length from the tip | 3 cutting diameters |
| `shank_diameter` | shank above the flutes | the cutting diameter, 3.175 mm for a smaller cutter |
| `shank_taper` | length of the cone above the flutes, from the cutting diameter to the shank | none: straight |
| `neck_diameter` | neck above the flutes, ground narrower than the cut | the cutting diameter |
| `neck_length` | from the tip to the neck's end, where the cone or the shank starts | the flute length: no neck |
| `stickout` | tip to holder | flute length + 5 mm (never less than the flute length) |
| `holder_diameter` | holder / collet nut | 20 mm (inline tools only for now) |
| `holder_length` | holder length above the stickout | 30 mm (inline tools only for now) |

The check runs the material-removal simulation and, before each move cuts, tests every tool
position along it against the stock as the earlier moves left it:

- rotary stock: the whole bar, where the bar beyond the simulated range is taken as uncut;
- 3-axis stock: the block heightmap.

It also checks the vise's jaws, and the chuck and the tailstock where the setup describes them.

It reports each move where the shank or holder reaches into material: the program, the
G-code line, the tool, which part touched, how deep, and where. The check covers rotary,
indexed 3+1 and vise programs, rapids included.

The rotary stock map stores only each ray's outer radius. A hole the tool cuts along its own
axis therefore still reads as solid inside. To avoid false alarms there, on rotary stock the
shank is checked only outside the cutting radius, where the flutes have not already cut.
Inside it, the check looks at what each move takes: stock
taken above the flutes is a collision ("cutting above the flutes"). A slot deeper than the
flutes cut in passes is not; a shank as wide as the slot beside its walls is a near miss.
The 3-axis heightmap is exact and checks the whole shank.

An operation is never refused for its flutes: how deep it goes in the bar says nothing of what
earlier operations left there. With a collision, each operation is named with the flute length
or the stickout that clears it. Passing within 0.5 mm, beside or above, is a near miss.

The library does not depend on the machine type. A job uses a library tool either inline, or
by reference:

```json
"tools": [{ "number": 1, "library": "makera-starter", "tool": "spiral-o-metal-3.175x12" }]
```

`number` sets the T number. An optional `description` replaces the library name in the G-code
header.

### Corner radius (survey item 41)

A project's flat tool (library or inline) may give `corner_radius` (mm): a bull nose. The 3D
finishes and roughing drop it as one and a scallop sets its stepover; nothing else changes (the
simulation still draws it square). Without one, a flat tool is square-cornered, as before.

### Edge radius and runout (survey item 39)

A project's tool entry (library or inline) may give `edge_radius` (its cutting edges' radius,
mm: a few microns for carbide) and `runout` (measured in the spindle, mm). With an edge radius,
planning feeds every sideways cut at least 1.5 x 0.3 x the edge radius per tooth (the library's
`flutes`, 2 if not known; one when the runout is over half that chip) at the spindle's speed,
so a micro tool takes a chip instead of rubbing; a `feed guard:` comment in the program says so.
Without one nothing changes.

### Planner queue (survey item 13)

A machine profile's `timing` may give `lookahead_blocks`: how many moves its controller plans
ahead (Smoothieware, the Carvera's firmware: 32). The time estimate then lets each move leave
only as fast as the machine could stop by the end of that queue, which slows long runs of short
moves (fine finishing). Not given: the whole program seen at once (as before).

## Importing

`marcam profiles import <file-or-url>`, or **Import** in the web app's tool library panel,
reads any of these formats:

- **marcam JSON:** either of the formats above.
- **Fusion 360 tool library:** `.tools` (a zip containing `tools.json`) or the JSON itself.
  The tool types map as follows:
  - flat, slot and face mills → `flat`;
  - ball and lollipop mills → `ball`;
  - bull nose → `bull`;
  - chamfer, engrave and spot tools → `vbit` (Fusion `TA` is the half angle, so `angle = 2*TA`;
    `tip-diameter` is kept);
  - tapered mills → `tapered_ball`;
  - drills → `drill`;
  - thread mills → `thread_mill`.

  The body above the flutes comes from the shoulder (the neck, where it is narrower than the
  cut or longer than the flutes) and the shaft's first cone (`shank_taper`).

  Presets keep the material name, `n` (rpm), `v_f` (feed), `v_f_plunge`, stepdown and
  stepover. Holders, lasers and other tools are skipped, with a note.
- **Fusion 360 machine definition:** `.mch` JSON, or a `.f3d` design that embeds one, as in
  Makera's downloads. The import reads:
  - the kinematic tree: linear axes with travels and per-axis feeds, and rotary axes with
    their axis of rotation and limits;
  - the head's spindle range, power and largest tool;
  - the tool changer;
  - the multi-axis feed method: `FPM`/`combination` becomes `degrees_as_length`, and inverse
    time becomes `inverse_time`.

  Makera machines get Makera post templates. Missing data is reported in `notes`.
- **Older marcam machine file:** post templates only.

## Makera sources (checked 2026-11-15)

Makera's software page (https://www.makera.com/pages/software) links its CAM profiles to
https://github.com/MakeraInc/CarveraProfiles. The Fusion 360 download is
`CAM_Post_Processors/Fusion360-profiles/Fusion-Profiles.zip` (commit 2e69312, 2026-08-05).
It contains:

- machine designs for the Z1, Carvera and Carvera Air, in 3-axis and 4-axis versions
  (`.f3d`, with an embedded `simulation.mch`);
- the post `Carvera.cps` (Makera Carvera Community Post v1.4.6);
- tool libraries (`.tools`, `.csv`, `.hsmlib`).

**License.** The repository has no license file, and the post is
"Copyright (C) 2012-2022 by Autodesk, Inc.". So none of these files are copied into this
repository:

- marcam's built-in profiles are written from the facts in them, with sources cited in each
  profile.
- The importers accept the original files at runtime.
- The tests use synthetic files in the same format (`tests/fixtures/`).
- `crates/marcam-core/tests/project/makera_downloads.rs` runs against the real files when they are
  cached in `profiles/_downloads/` (ignored by git).

**The tool library** (`makera-starter`, "Makera tools", 2026-11-29): all 129 cutters Makera sells
and the knob's V-bit, written by `scripts/makera-tools.py` from the facts in the Fusion 360
libraries (the script says what they lack or have wrong, and where the rest comes from). The id
stays from when it held 15 of them, so projects that use it still load. The stickouts are those
of a Carvera tool holder; set your own for a Z1's collet. The lasers and the holders are left out.
Beside Makera's, Mar's four HOZLY tapered ball nose mills (carbide, 2 flutes, 1/8 in shank, 38 mm long, 15
mm of flute; tip R0.25 / 5.173°, R0.5 / 4.28°, R0.75 / 3.348°, R1.0 / 2.386° half-angle): their cutting
data that of Makera's carbide ball nose with the same tip (the 0.5 mm tip: the 1 mm one's, its depths
halved), the stepover a seventh of the tip.

**What the Makera files say:**

- **Z1 4-axis:**
  - X -10..200, Y -200..10, Z 0..100;
  - A about +X, right-handed, no limits;
  - 4000 mm/min;
  - spindle 0–13000 rpm, 150 W, 8 mm largest tool.

  The file declares a 99-tool changer, but the Z1 changes tools by hand, so our profile says
  `manual`.
- **Carvera and Carvera Air 4-axis:** A about +X, 4000 mm/min, 6-tool changer, no travel or
  spindle limits. Ours come from published specs and are marked as such in `notes`.
- **Feed mode:** the post uses `FEED_DPM` with `DPM_COMBINATION`, which is what marcam calls
  `degrees_as_length`, and the Z1 profile followed it until 2026-12-12. Timed on Mar's Z1
  (2026-12-11, survey item 12, programs in `tests/firmware-timing` on the survey branch), the
  firmware reads F otherwise, and the profile is now `linear_or_arc`:

  | Program | Z1 | Reading |
  |---|---|---|
  | A1800 F1800 (radius 10) | 60.45 s | a pure rotation: F in deg/min (surface speed: 10.5 s) |
  | X60 A180 F600 (radius 10) | 5.91 s | the linear travel, 60 mm (degrees as length: 19.0 s) |
  | X60 F600 | 5.82 s | the same: the A added costs nothing |
  | X5 A360 F600 (radius 25) | 15.8 s | the arc, 157 mm (F300: 31.41 s) |
  | X5 A360 F600 (radius 45) | 28.27 s | the arc, 283 mm |
  | G93 | unusable | F6 read as 6 mm/min: no inverse time |

  So a mixed move takes the longer of its linear travel and its A arc at the tool tip's true
  radius from the axis, over F (not their vector sum), with no pad; a pure rotation takes
  A degrees over F. (Radii are the tool's Z plus 5 mm: Z0 sat 5 mm off the axis on that
  setup.)
- **Carvera and Carvera Air feeds:** the Carvera firmware documents its own rule, which these
  profiles follow (`surface_speed`): on G1/G2/G3 with A, F is mm/min of surface at a radius it
  estimates from the work Y and Z, and a pure rotation turns F into a rate through that
  circumference; G0 is not limited this way. The stock firmware adds 30 mm to the diameter
  (`surface_radius_pad` 15) and caps the rotary at 5 RPM (A `max_feed` 1800 deg/min). The
  community firmware 2.1.0c drops the padding and uses the configured rate, about 6.6 RPM
  (pad 0, 2376 deg/min). Sources:
  [rotary feed rate](https://carvera-community.gitbook.io/docs/firmware/features/rotary-a-feed-rate),
  [firmware 2.1.0c](https://carvera-community.gitbook.io/docs/updates/firmware-controller-2.1.0c).
- **The tool change is `T<n> M6`, the T word first** (all three Makera profiles), as `Carvera.cps`
  and Makera's own programs write it. With `M6 T<n>` Makera Studio loaded the file but showed no
  work area (its green rectangle); tested in Studio 2026-11-30 with one change at a time: the word
  order alone brings it back, and the line ends, G54, comments, G94, the dwell and the order of S
  and M3 do not matter to it.
- **Every axis is written again after a tool change** (all posts). The post takes the machine's
  place as unknown at the start of a program and after each `M6` (the Z1's tool length probe leaves
  it anywhere): the first move across writes X, Y and A (Y 0, the rotation axis, on a rotary
  program) at the clearance height before any cut; an axis a move would leave unwritten is written
  that way first. (2026-12-04: Mar's rotary flowline never sent Y and cut beside the part.)
  `crates/marcam-core/tests/fast/post_full_position.rs` checks it on every example program.
- **Comments are never nested** (all posts). Every comment marcam writes (the title, the tool, the
  zero, notes, warnings, operation labels) is one `( ... )` on its line; parentheses inside the text
  become brackets: `(T2 90 deg V-bit, tip on the axis centreline [Y0])`. LinuxCNC stops on a comment
  in a comment. (2026-12-04: every warning was written `((Warning: ...))`.) Machine templates and a
  custom toolpath's own lines are written as given.
- **Where `Carvera.cps` differs from the marcam Z1 templates** (none of these change feeds or
  motion):
  - the program starts `G90 G94 G17` + `G21`, where ours is `G21 G90 G94` + `G17`;
  - at the end it turns A back to 0 and retracts with `G28` before `M30`, where ours does
    `G0 Z<safe>`.

**Uncertain specs:**

- The Carvera's 15000 rpm comes from a review, not a Makera spec sheet.
- For the Carvera Air spindle, Makera says 0–13000 rpm and a community guide says
  3000–13000.
- The Carvera's 4th-axis envelope is unknown.
- MakeraCAM's own tool library format is not published, so it isn't supported.
