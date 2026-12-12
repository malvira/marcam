// op_turned: the turned-part op test for marcam's 4th axis (a mesh part: rotary_turning, which
// works from a revolved profile, is the app's own knob example). A 27 mm long turned part, Ø13 at most:
//   rotary_rough    the bar down to the part (flat end mill)
//   rotary_finish   the turned diameters and shoulders, one helix round (flat end mill, around)
//   rotary_thread   M10 x 1.5 on the front Ø10, X 0..-10 (60° engraving V-bit), running out in
//                   the relief groove
//   flank_chamfer   the front edge (90° chamfer bit)
//   helical_knurl   a diamond knurl on the Ø13 body, X -12..-24 (90° V-bit)
//   rotary_deburr   the body's sharp edges (90° chamfer bit)
//   parting         off the bar behind the part, at X -27 (flat end mill), a neck to saw
// Stock: a Ø14 round bar 48 long (aluminium) in the chuck, no tailstock: the part 27, the
// parting groove, and about 16 in the jaws. Frame: X the rotary axis, the bar's (and the part's)
// front at X0, the part towards -X.
// Tools (makera-starter): spiral-o-metal-3.175x12, engraving-metal-60-0.1, chamfer-90-4,
// vbit-90-3.175.
// Render: openscad -o op_turned.stl --export-format=binstl op_turned.scad

/* [Hidden] */
$fn = 128;
eps = 0.01;

// [x_back, x_front, diameter]: cylinders along X (front at X0)
SECTIONS = [
  [-10, 0, 10],        // the thread, M10
  [-12 - eps, -10 + eps, 8.2], // the thread's relief groove
  [-24, -12, 13],      // the knurled body
  [-27, -24 + eps, 11],  // the back collar
];

rotate([0, 90, 0])          // built along Z, laid on X (+Z goes to +X)
  for (s = SECTIONS) translate([0, 0, s[0]]) cylinder(d = s[2], h = s[1] - s[0]);
