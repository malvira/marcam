// op_impeller: the 4th-axis impeller op test for marcam. A small four-blade impeller:
//   rotary_rough     the bar down round the blades (flat end mill)
//   rotary_pocket    the channels between the blades (flat end mill, 4-axis simultaneous)
//   rotary_flowline  the channels' floors and the blades' sides (ball)
//   rotary_wall      the blades' faces, waterlines along their twist (ball)
//   rotary_deburr    the blades' sharp edges (90° chamfer bit)
//   parting          off the bar behind the back disc, at X -13.5 (flat end mill), a neck to saw
// The part: a Ø8 hub, X 0..-13.5; four blades 1.6 thick out to radius 7, X -2..-10, turned 45
// degrees along their length; a Ø14 back disc, X -11..-13.5.
// Stock: a Ø16 round bar 34 long (aluminium) in the chuck, no tailstock: the part 13.5, the
// parting groove, about 17 in the jaws. Frame: X the rotary axis, the bar's front at X0, the part
// towards -X.
// Tools (makera-starter): spiral-o-metal-3.175x12, spiral-o-metal-2x8, ball-metal-2x6,
// chamfer-90-3.175.
// Render: openscad -o op_impeller.stl --export-format=binstl op_impeller.scad

/* [Hidden] */
$fn = 128;
eps = 0.01;
blades = 4;
hub_d = 8;
tip_r = 7;
blade_t = 1.6;
twist = 45;

module along_x(x_back) rotate([0, 90, 0]) translate([0, 0, x_back]) children();

union() {
  along_x(-13.5) cylinder(d = hub_d, h = 13.5);
  // the blades, X -2..-10 (from the hub's inside, overlapped)
  along_x(-10) linear_extrude(8, twist = twist, slices = 100)
    for (k = [0 : blades - 1]) rotate(k * 360 / blades) translate([hub_d / 2 - 0.5, -blade_t / 2]) square([tip_r - hub_d / 2 + 0.5, blade_t]);
  // the back disc
  along_x(-13.5) cylinder(d = 14, h = 2.5);
}
