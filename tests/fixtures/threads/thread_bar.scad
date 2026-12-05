// Rotary thread test bar for marcam: a 10 mm diameter (M10) stretch to thread round the 4th
// axis, in front of a 16 mm shoulder.
//
// All units mm. The bar's axis is X (the rotary axis), its front face at X0: the M10 stretch
// X -12..0 (a free end at the front, a shoulder at the back), the 16 mm shank X -30..-12.
// Regenerate: openscad -o thread_bar.stl thread_bar.scad

$fn = 128;

rotate([0, 90, 0]) {
    translate([0, 0, -30]) cylinder(d = 16, h = 18);
    translate([0, 0, -12]) cylinder(d = 10, h = 12);
}
