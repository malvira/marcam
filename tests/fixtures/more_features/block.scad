// Survey item 44 test part (more mesh features), the vise side: a 60 x 40 x 20 block (Z 0 at
// its top, X 0 Y 0 at its corner) with a slot 6 wide and 30 long, 4 deep (round ends); a step
// 10 wide and 5 down along its right end (open on three sides); a counterbore 10 x 4 deep over
// a 5.5 mm through hole.
$fn = 64;
difference() {
    translate([0, 0, -20]) cube([60, 40, 20]);
    // the slot, along X at Y 28
    translate([0, 0, -4]) linear_extrude(5) hull() {
        translate([10, 28]) circle(d = 6);
        translate([34, 28]) circle(d = 6);
    }
    // the step
    translate([50, -1, -5]) cube([11, 42, 6]);
    // the counterbore
    translate([20, 12, -4]) cylinder(d = 10, h = 5);
    translate([20, 12, -21]) cylinder(d = 5.5, h = 22);
}
