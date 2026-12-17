// The stock for arch.scad's test: the arch with its curved top 0.5 mm higher (the top left
// 0.5 mm over by a roughing), the same footprint and bottom.
$fn = 360;
intersection() {
    translate([0, 0, -20]) cube([60, 30, 20.5]);
    translate([30, 0, -60]) rotate([-90, 0, 0]) cylinder(r = 60.5, h = 30);
}
