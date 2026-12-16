// Survey item 26 test part (rest levels in adaptive roughing): shallow slopes that a deep
// step-down leaves in terraces. 50 x 50, 12 deep (Z 0 at the top, X 0 Y 0 at its
// corner): a low dome (an R 30 sphere cap, 7 high, 39 across) and a ramp along one side rising
// 1 in 4, on a floor 10 down. (The project cuts it from a block 25 deep, clear of the jaws.)
$fn = 96;
translate([0, 0, -12]) cube([50, 50, 2]);
// the dome
intersection() {
    translate([25, 21, -10 - (30 - 7)]) sphere(r = 30);
    translate([0, 0, -10]) cube([50, 50, 12]);
}
// the ramp: Y 46 to 50 (clear of the dome by more than the tool), from Z -10 at X 4 up to
// Z -2 at X 36, flat on to X 50
translate([0, 46, -10]) rotate([90, 0, 0]) mirror([0, 0, 1])
    linear_extrude(4) polygon([[4, 0], [36, 8], [50, 8], [50, 0]]);
