// Survey item 18 test part, second variant: a 60 x 50 x 10 plate (Z 0 at its top) with a pocket
// 4 deep: a 24 x 18 room and three arms off it, 6, 7 and 8 wide (1.9, 2.2 and 2.5 x a 3.175
// tool): slots where adaptive clearing has room to turn only a little and usually slots.
translate([0, 0, -10]) difference() {
    cube([60, 50, 10]);
    translate([0, 0, 6]) linear_extrude(5) polygon(pocket());
}
function pocket() = [[6, 15], [14, 15], [14, 4], [22, 4], [22, 15], [30, 15], [30, 21], [52, 21],
                     [52, 27], [30, 27], [30, 33], [21.5, 33], [21.5, 46], [14.5, 46], [14.5, 33],
                     [6, 33]];
