// Survey item 21 second test part (steep/shallow split on near-vertical walls): a mould core,
// its walls drafted 8 degrees (82 degrees steep), 8 mm high, its top a shallow dome 1 mm high,
// on a 50 x 50 plate; Z 0 at the top, the plate's top at Z -9.
$fn = 96;
module rsq(s, r) { offset(r = r) square(s - 2 * r, center = true); }
draft = 8;
h = 8;
base = 30;
top = base - 2 * h * tan(draft);
translate([0, 0, -12]) cube([50, 50, 3]);
translate([25, 25, 0]) {
    hull() {
        translate([0, 0, -9]) linear_extrude(0.01) rsq(base, 4);
        translate([0, 0, -1.01]) linear_extrude(0.01) rsq(top, 4 - h * tan(draft));
    }
    // the shallow top: a cap of a sphere 1 mm high over the top
    R = (pow(top / sqrt(2), 2) + 1) / 2;
    intersection() {
        translate([0, 0, -1.01]) linear_extrude(1.02) rsq(top, 4 - h * tan(draft));
        translate([0, 0, -R]) sphere(r = R, $fn = 192);
    }
}
