# Survey item 2: rotary finishing, picked faces by contact (`on_faces_by = "contact"`)

Branch `feature/survey-2-contact` at 7204d97, served on :8103. I built the CLI and my left-map tool
from that worktree into my own target directories.

The part is `tests/fixtures/picked_contact/pad.scad`: a bar 16 mm across on the turning axis with a
pad on top from X -30 to -10. The pad's flat top is at radius 11 and 6 mm wide, rounded into its
sides by 3 mm fillets tangent to the top. Stock is a Ø23.2 cylinder.

The project is `contact_before_after.marcam`. A 3.175 ball finishes the picked flat top, `around`,
stepover 0.3:
- **before:** On faces by **height**, as it was.
- **after:** On faces by **contact**.

## What changed

By height, the tool counts as on the picked face wherever, dropped on the picked triangles alone, it
sits as high as on the whole part. At a tangent edge that stays true for a little way past the
edge, so the ball rolls on over the top's edge down the unpicked fillet.

By contact, it counts as on the picks only where it rests on one of their triangles and on no other
as high. Moves between two points are tested along their length too.

## How much of the cut lands on the picked face vs off it

I sampled every cutting move every 0.01 mm. At each point I took the ball centre (NC Z + ball
radius, at angle A) and found which surface of the exact pad geometry it touches:

| ball touching | before (height) | after (contact) |
| --- | --- | --- |
| picked flat top | 411.8 mm | 400.0 mm |
| unpicked fillets | **16.1 mm (3.8 %)** | **0.7 mm (0.2 %)** |
| unpicked sides / bar / pad ends | 0 | 0 |
| air: the G1 approach from the clearance, at plunge feed | 221.2 mm | 216.3 mm |
| strips end at A | ±13.86° | ±13.40° |
| furthest contact onto the fillet | 1.36° of arc = 0.071 mm past the edge | 0.001 mm (the edge itself) |

The 13.40° is exactly where the ball, resting on the top, touches the top's edge:
atan(3 / 12.5875). The before strips go 0.46° further, onto the fillet. `edge_zoom.png` draws both
strip ends in the section at the top's edge, from the programs' own last points: A 13.859 / Z
11.374 against A 13.395 / Z 11.352.

## Material left on the picks and on the neighbouring unpicked faces

These numbers come from the engine's stock-surface left map (`left3d::stock_surface`, 0.05 mm),
X -29.5 to -10.5, by where each point sits along the surface from the top's edge:

| region | before mean / max (mm) | after mean / max (mm) |
| --- | --- | --- |
| picked flat top | 0.0035 / 0.0067 | 0.0036 / 0.0067 |
| fillet, 0 to 0.25 mm past the edge | 0.0087 / 0.021 | 0.0176 / 0.036 |
| fillet, 0.25 to 0.5 mm | 0.058 / 0.098 | 0.078 / 0.104 |
| fillet, 0.5 to 1 mm | 0.076 / 0.099 | 0.076 / 0.100 |

- **The top:** finished the same, a 0.0067 mm scallop max.
- **The fillet:** the before program shaved its first half millimetre a little: about 0.01 to
  0.02 mm less is left there than after. That is the cut it wasn't asked for. The after program
  leaves the fillet to its own operation.
- **Beyond 0.5 mm:** both leave the same.

`edge_closeup.png` plots this across the edge (mean and max per 0.05 mm) beside the section.
left3d over the whole part hardly moves: max 4.18 mm, the unfinished stock on the bar, in both;
95,349 against 95,283 points over 0.5 mm.

## Metrics (Makera Z1 post, engine estimate)

| | before | after |
| --- | --- | --- |
| program time | 15:23 | 15:00 |
| cutting / plunge-feed descents / rapids | 0:29 / 1:08 / 12:44 | 0:27 / 1:06 / 12:23 |
| path length: cutting / descents / rapids (mm) | 373 / 223 / 747 | 349 / 218 / 712 |
| lifts after cutting | 69 | 67 |
| A travel while cutting (deg) | 1,899 | 1,779 |
| gouge check (marcam run) | 0.0013 mm | 0.0000 mm |
| left3d max left (mm) | 4.181 | 4.181 |
| left3d over 0.05 / 0.1 / 0.2 / 0.5 mm | 110,479 / 103,641 / 101,003 / 95,349 | 110,791 / 104,090 / 101,053 / 95,283 |
| NC check issues | 0 | 0 |

Plots, at the same view and scale: `before_paths.png` / `after_paths.png`.

## Caveats

- **Rapids are 83 % of either program (12:44 of 15:23).** That isn't this change. Each strip
  covers about 27° (−13.4° to +13.4°), but between strips the A axis goes on forward about 333° to
  the next strip's start instead of back 27°. The programs end at A 24,494° (before) and 23,773°
  (after), so about 68 near-full turns are spent in rapids. Worth a look in its own right, for
  example by alternating the strips' direction.
- **Descents:** the "descents" (1:08) are each strip's G1 approach from the 14.6 clearance at the
  200 mm/min plunge feed, all in air.
- **Feeds:** the engine notes feeds up to F4165 in both (the Z1 caps at 4000).
- **Geometry:** my contact classification uses the exact pad geometry from the .scad; the engine
  uses the STL ($fn 48).
- Not checked on the machine.

## App screenshots

I took these in the real app on the item's branch server, in headless Chromium under the PC lock, with the camera left where the project opens it, so every shot of a project shares one view. For each program:
- `<program>_app.png`: that program's operations alone, the others hidden
- `<program>_lastop_app.png`: its last operation alone, where the program has more than one
- `<program>_left.png`: the app's Material left view for that program alone, resimulated

In `app/`, project `vcarve_inlay_before_after.marcam`:
- after: `app/after_app.png`, `app/after_left.png`
- before: `app/before_app.png`, `app/before_left.png`
