// Survey item 44 test part (tools fitted into a 6-slot changer): a plate cut from a 60 x 40 x 12
// block (Z 0 at the top, X 0 Y 0 at its corner) with eight tools, the 4 mm one used twice:
// faced 0.5 (T1 6 mm), a pocket 20 x 24 x 4 (T2 4 mm), holes 1.5 / 2.5 / 2 / 1.2 / 1 mm (T3,
// T4, T5, T7, T8), a pocket 18 x 8 x 2 (T6 3.175), and its outline 54 x 34 cut round 6 deep
// (T2 again). Each feature as its tool leaves it (corners round to the tool, the groove's outer
// corners round about the path's mitred ones).
$fn = 48;
module rpocket(x0, y0, x1, y1, r) {
    translate([x0, y0]) offset(r = r) offset(delta = -r) square([x1 - x0, y1 - y0]);
}
module hole(x, y, d, depth) { translate([x, y, -0.5 - depth]) cylinder(d = d, h = depth + 1); }
difference() {
    translate([0, 0, -12]) cube([60, 40, 11.5]);
    // the pockets
    translate([0, 0, -4.5]) linear_extrude(5) rpocket(10, 8, 30, 32, 2);
    translate([0, 0, -2.5]) linear_extrude(3) rpocket(36, 16, 54, 24, 3.175 / 2);
    // the holes
    for (y = [10, 30]) {
        hole(40, y, 1.5, 3);
        hole(45, y, 2.5, 4);
        hole(50, y, 2, 4);
        hole(55, y, 1.2, 3);
    }
    hole(55, 20, 1, 3);
    // the groove round the outline, 4 wide, 6 down from the faced top
    translate([0, 0, -6.5]) linear_extrude(7) difference() {
        translate([3, 3]) offset(r = 2) offset(delta = 2) square([54, 34]);
        translate([3, 3]) square([54, 34]);
    }
}
