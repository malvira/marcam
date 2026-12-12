// op_sculpt: the 4th-axis surface op test for marcam. Four 9 mm sections on a Ø6 core along a
// Ø14 bar, each finished by a different operation, plus indexed (3+1) work at its back:
//   setup 1, indexed (3+1) on the raw bar:
//     face          two flats on the back section, at Z 5 (A 0) and Z -5 (A 180)
//     drill         a Ø3 cross hole through the back section, along Z (A 0)
//   setup 2, rotary, from what setup 1 left:
//     rotary_rough            the whole part (flat end mill)
//     rotary_finish           section 1: an elliptical prism 12 x 8, X -0..-9 (ball, along)
//     rotary_parallel         section 2: an ellipsoid bulb Ø13, X -10..-19 (ball, spiral)
//     rotary_adaptive_finish  section 3: a twisted rounded triangle, X -20..-29 (ball)
//     parting                 off the bar at X -37 (flat end mill), a neck to saw
// Stock: a Ø14 round bar 56 long (aluminium) in the chuck, no tailstock: the part 37, the parting
// groove, about 15 in the jaws. Frame: X the rotary axis, the bar's front at X0, the part
// towards -X; Z up at A 0.
// Tools (makera-starter): spiral-o-metal-3.175x12, ball-metal-2x6, drill-3.
// Render: openscad -o op_sculpt.stl --export-format=binstl op_sculpt.scad

/* [Hidden] */
$fn = 128;
eps = 0.01;

module along_x(x_back, x_front) rotate([0, 90, 0]) translate([0, 0, x_back]) children();

module rounded_triangle(r, rc) offset(rc) offset(-rc) circle(r = r, $fn = 3);

union() {
  // the core, Ø6, the whole length
  along_x(-37, 0) cylinder(d = 6, h = 37);
  // section 1: an elliptical prism, 12 (Y) x 8 (Z) across
  along_x(-9, 0) linear_extrude(9) scale([4 / 6, 1]) circle(d = 12);   // (rotate: x of the 2D is -Z)
  // section 2: an ellipsoid, 13 across, 9 long, its middle at X -14.5
  translate([-14.5, 0, 0]) scale([4.5 / 6.5, 1, 1]) sphere(d = 13);
  // section 3: a rounded triangle 6.5 to its corners, turned 60 degrees along its 9 mm
  along_x(-29, -20) linear_extrude(9, twist = 60, slices = 90) rounded_triangle(6.5, 1.5);
  // section 4: the bar as it is, Ø14, with two flats and a cross hole (indexed, setup 1)
  // (both flats: the part's box is the same on both sides of the axis, as marcam centres it)
  difference() {
    along_x(-37, -30) cylinder(d = 14, h = 7);
    for (z = [5, -10]) translate([-37 - 1, -10, z]) cube([9, 20, 5]);   // the flats at Z 5 and Z -5
    translate([-33.5, 0, -10]) cylinder(d = 3, h = 20);          // the cross hole, along Z
  }
}
