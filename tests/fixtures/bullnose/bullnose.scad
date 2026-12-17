// Survey item 41 test part (bull-nose scallop): a 50 x 40 x 8 plate (Z 0 at its top) with a
// shallow dish in it: a cap of a sphere of radius 40, 2 deep, about 25 across, its sides
// sloping up to 18 degrees.
$fn = 200;
difference() {
    translate([0, 0, -8]) cube([50, 40, 8]);
    translate([25, 20, 38]) sphere(r = 40);
}
