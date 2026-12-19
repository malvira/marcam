// Survey item 29 test part (flat areas): a 60 x 40 block on the vise (Z 0 at the stock's top)
// whose flats are none of them at a 1 mm step-down's level: the top at -0.7, a pocket's floor
// at -3.4, a shelf at -2.3 with a deeper pocket in it to -5.6. Vertical walls.
difference() {
    translate([0, 0, -12]) cube([60, 40, 11.3]);
    translate([8, 12, -3.4]) cube([20, 16, 10]);
    translate([34, 6, -2.3]) cube([20, 28, 10]);
    translate([39, 14, -5.6]) cube([9, 12, 10]);
}
