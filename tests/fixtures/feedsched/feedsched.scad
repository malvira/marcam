// Survey item 15 test part (feed from engagement: roughing a dome out of a block, full slots, side cuts and air): a dome 32 mm across
// and 8 high (a cap of a sphere of radius 20) on a 50 x 50 plate; Z 0 at the dome's top, the
// plate's top at Z -8.
$fn = 160;
translate([0, 0, -12]) cube([50, 50, 4]);
translate([25, 25, -8]) intersection() {
    translate([0, 0, -12]) sphere(r = 20);
    translate([-20, -20, 0]) cube([40, 40, 10]);
}
