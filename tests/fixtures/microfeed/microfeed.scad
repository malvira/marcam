// Survey item 39 test part (micro-tool feed guard): a 30 x 20 x 5 plate (Z 0 at its top) with
// a 10 x 6 pocket 0.5 deep, for a 0.8 mm two-flute cutter.
difference() {
    translate([0, 0, -5]) cube([30, 20, 5]);
    translate([10, 7, -0.5]) cube([10, 6, 1]);
}
