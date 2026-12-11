// Survey item 44 test part (more mesh features), the 4th-axis side: a 24 mm shaft along X
// (X -60..0) with a 5 mm cross hole straight through at X -20 (along Z) and a 4 mm hole 6 deep
// into its side at X -40 (along Y, from +Y): holes in the part's sides, square to the axis.
$fn = 64;
difference() {
    rotate([0, 90, 0]) translate([0, 0, -60]) cylinder(r = 12, h = 60);
    translate([-20, 0, -13]) cylinder(d = 5, h = 26);
    translate([-40, 12 - 6, 0]) rotate([-90, 0, 0]) cylinder(d = 4, h = 7);
}
