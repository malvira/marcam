// Survey item 25 test part (blade symmetry): a hub 16 across with 6 blades 1.6 thick, 7 high,
// twisting 60 degrees over 30 mm along X, on the turning axis (X 0 to -30): the same turned by
// 60 degrees about X.
$fn = 96;
rotate([0, -90, 0]) {
    cylinder(r = 8, h = 30);
    linear_extrude(height = 30, twist = 60, slices = 90)
        for (k = [0 : 5]) rotate(k * 60) translate([7, -0.8]) square([8, 1.6]);
}
