// Survey item 26 test part (arcs at one A): a turned bar on the turning axis (X 0 to -40), its
// profile round arcs: a bead R6 centred at X -10 (radius 10 at its top), a cove R4 at X -20 and a
// bead at X -30, on a 6 mm core. A rotary finish along X at each A follows arcs in X-Z.
$fn = 240;
rotate([0, -90, 0]) rotate_extrude() difference() {
    union() {
        square([6, 40]);
        for (z = [10, 30]) translate([4, z]) circle(r = 6);
        translate([0, 16]) square([8, 8]);
    }
    translate([12, 20]) circle(r = 4);
    translate([-20, -20]) square([20, 80]);
    translate([0, -20]) square([20, 20]);
    translate([0, 40]) square([20, 20]);
}
