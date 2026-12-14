// Survey item 40 test part (roughness readout and Ra target): a 30 x 30 x 5 plate with a low
// dome (a cap of a sphere of radius 40, 2 high, 25 across) in its middle; Z 0 at the plate's
// top, the dome's top at Z 2.
$fn = 200;
translate([0, 0, -5]) cube([30, 30, 5]);
translate([15, 15, 0]) intersection() {
    translate([0, 0, -38]) sphere(r = 40);
    translate([-20, -20, 0]) cube([40, 40, 5]);
}
