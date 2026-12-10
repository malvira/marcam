// Survey item 33 test part (corner rest finishing): a 60 x 40 x 10 block (Z 0 at its top) with a
// pocket 30 x 20, 4 deep, every inside edge filleted 0.6 mm (its corners and its floor's edge):
// a 3.175 ball leaves them, a 1 mm ball reaches them.
$fn = 24;
r = 0.6;
difference() {
    translate([0, 0, -10]) cube([60, 40, 10]);
    minkowski() {
        translate([15 + r, 10 + r, -4 + r]) cube([30 - 2 * r, 20 - 2 * r, 10]);
        sphere(r = r);
    }
}
