// Survey item 42 test part (3D chamfer on a vise): a 40 x 30 block whose top slopes along X from
// Z 0 (at X 0) down to Z -6 (at X 40), its bottom at Z -12: its long top edges are not at one
// height.
translate([0, 30, 0]) rotate([90, 0, 0]) linear_extrude(height = 30)
    polygon([[0, -12], [40, -12], [40, -6], [0, 0]]);
