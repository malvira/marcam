// Survey item 47 test part (coastline links): a 70 x 60 x 6 plate (Z 0 at the boss's highest)
// with a horseshoe boss 14 high whose top is one gently domed face (a big sphere's cap): picked
// alone, parallel passes across the horseshoe leave its top at the notch and come back on the
// other arm, and leave at its outer edge and come back on the next pass.
$fn = 64;
boss_h = 14;
module outline() {
    difference() {
        translate([10, 8]) square([50, 44]);
        translate([27, 22]) square([16, 31]);   // the notch, 16 wide, 30 deep from the top side
    }
}
translate([0, 0, -boss_h - 6]) {
    cube([70, 60, 6]);
    intersection() {
        translate([0, 0, 6]) linear_extrude(boss_h + 1) outline();
        // the domed top: a sphere's cap, 2 mm higher in the middle than at the corners
        translate([35, 30, 6 + boss_h - 160]) sphere(r = 160, $fn = 360);
    }
}
