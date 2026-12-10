// Survey item 18 test part (adaptive core hardening): a 60 x 40 x 10 plate (Z 0 at its top) with
// a pocket 4 deep: a 24 x 18 room, sharp-cornered, and two arms off it, one 5 wide (1.6 x a
// 3.175 tool) and one 4.2 wide (1.3 x), 18 long: narrow places where an adaptive clearing has
// no room to turn and slots or overloads.
translate([0, 0, -10]) difference() {
    cube([60, 40, 10]);
    translate([0, 0, 6]) linear_extrude(5) polygon(pocket());
}
function pocket() = [[6, 11], [30, 11], [30, 17.4], [48, 17.4], [48, 21.6], [30, 21.6], [30, 29],
                     [20.5, 29], [20.5, 36], [15.5, 36], [15.5, 29], [6, 29]];
