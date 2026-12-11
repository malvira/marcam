// Survey item 44 test part (probing the work zero for the second side): a 50 x 40 x 15 block
// (Z 0 at its top, X 0 Y 0 at its corner) with a pocket 30 x 20 x 4 in its top and a pocket
// 20 x 12 x 3 in its underside, each with corners as a 3.175 tool leaves them. Op 1 cuts the
// top; op 2, the block turned over front to back, the underside.
$fn = 48;
r = 3.175 / 2;
module rpocket(x0, y0, x1, y1) {
    translate([x0, y0]) offset(r = r) offset(delta = -r) square([x1 - x0, y1 - y0]);
}
difference() {
    translate([0, 0, -15]) cube([50, 40, 15]);
    translate([0, 0, -4]) linear_extrude(5) rpocket(10, 10, 40, 30);
    translate([0, 0, -16]) linear_extrude(4) rpocket(15, 14, 35, 26);
}
