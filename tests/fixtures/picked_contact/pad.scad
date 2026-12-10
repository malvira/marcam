// Survey item 2 test part (picked faces by contact): a bar 16 across on the turning axis (X 0 to
// -40) with a pad on top from X -30 to -10: its top flat at radius 11, 6 wide, rounded over into
// its sides by 3 mm fillets tangent to the top. The pad's flat top is the face to finish (painted
// in the project: the fillets round it are in the same 30-degree face region).
$fn = 48;
rotate([0, -90, 0]) cylinder(r = 8, h = 40);
translate([-30, 0, 0]) rotate([90, 0, 90]) linear_extrude(20)
    hull() {
        for (s = [-1, 1]) translate([s * 3, 8]) circle(r = 3);
        translate([-6, 0]) square([12, 8]);
    }
