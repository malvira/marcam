// Survey item 30 test part (waterline levels from a scallop): on a 60 x 40 block on the vise
// (Z 0 at the stock's top), a dome (a sphere of radius 12 centred at Z -14: its top at -2,
// every slope from level to vertical) and a round boss (radius 4, vertical, to -4).
$fn = 128;
union() {
    translate([0, 0, -20]) cube([60, 40, 6]);
    intersection() {
        translate([30, 20, -14]) sphere(r = 12);
        translate([0, 0, -14]) cube([60, 40, 14]);
    }
    translate([51, 20, -14]) cylinder(r = 4, h = 10);
}
