// Survey item 48 test part (slot feed; the contour in a spiral): a 60 x 40 x 12 plate, corners
// R5, cut out of a 100 x 70 block (Z 0 at its top), with a peanut pocket 6 deep (two R12 lobes
// 24 apart, joined by a 12 wide waist).
$fn = 96;
difference() {
    translate([0, 0, -12]) linear_extrude(12)
        translate([15, 10]) offset(r = 5) square([50, 30]);
    translate([0, 0, -6]) linear_extrude(7) union() {
        translate([28, 25]) circle(r = 12);
        translate([52, 25]) circle(r = 12);
        translate([28, 19]) square([24, 12]);
    }
}
