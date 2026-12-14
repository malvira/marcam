// Survey item 26 test part (choosing the roughing tools): a tray, a 70 x 50 x 15 block
// (Z 0 at its top, X 0 Y 0 at its corner) with a pocket 50 x 30 x 10 whose corners are 1.7 mm
// round, and a slot 3.6 wide, 16 long and 10 deep off its right side: wide open for a big tool,
// with corners and a slot only the 3.175 reaches.
$fn = 48;
difference() {
    translate([0, 0, -15]) cube([70, 50, 15]);
    translate([0, 0, -10]) linear_extrude(11) {
        translate([10, 10]) offset(r = 1.7) offset(delta = -1.7) square([50, 30]);
        translate([58, 23.2]) offset(r = 1.7) offset(delta = -1.7) square([10, 3.6]);
    }
}
