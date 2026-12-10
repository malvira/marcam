// Survey item 29 "skip flats" test part: a 60 x 40 block on the vise (Z 0 at the stock's top)
// with a rounded hump (a cylinder's top, along X) on the left, peaking at -0.7, on a flat at -4;
// on the right a plateau at -2.3 with a pocket to -5.6. Flats: -4, -2.3, -5.6; the hump slopes.
$fn = 180;
difference() {
    union() {
        translate([0, 0, -12]) cube([60, 40, 8]);                     // top at -4
        translate([34, 6, -12]) cube([20, 28, 9.7]);                   // plateau at -2.3
        intersection() {                                               // hump
            translate([4, 4, -12]) cube([24, 32, 12]);
            translate([0, 20, -0.7 - 22]) rotate([0, 90, 0]) cylinder(r = 22, h = 60);
        }
    }
    translate([39, 14, -5.6]) cube([9, 12, 10]);                       // pocket in the plateau
}
