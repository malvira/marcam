// Survey item 49 test part (dogbones / T-bones): an 80 x 60 x 10 plate with square corners
// everywhere a 6 mm tool cannot reach: a 30 x 20 pocket 6 deep (its four corners), and a 16 wide,
// 12 deep notch in the outline's top side (its two inside corners). Cut from a 100 x 80 block, Z 0
// at its top. A square 30 x 20 tenon fits the pocket only if its corners are relieved.
difference() {
    translate([10, 0, -10]) cube([80, 60, 10]);
    translate([25, 15, -6]) cube([30, 20, 7]);      // the pocket
    translate([62, 48, -11]) cube([16, 13, 12]);    // the notch
}
