// Survey item 16 test part (short links): a 60 x 48 x 10 plate (Z 0 at the pins' tops) with
// a 4 x 3 grid of round pins 6 across and 5 high, 14 mm apart: the roughing's rows are cut
// short at every pin, a short way from the next piece.
$fn = 64;
translate([0, 0, -10]) cube([60, 48, 5]);
for (i = [0:3], j = [0:2]) translate([9 + 14 * i, 10 + 14 * j, -5.01]) cylinder(d = 6, h = 5.01);
