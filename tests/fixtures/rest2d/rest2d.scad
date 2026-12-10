// Survey item 43 test part (2D rest machining): a 60 x 40 x 10 plate (Z 0 at its top) with a
// pocket 4 deep: a 40 x 20 rectangle with sharp corners, and a slot 4 wide running 10 out of
// its top side (narrower than a 6 mm cutter: the 2 mm one clears it and the corners).
outline = [[10, 8], [50, 8], [50, 28], [32, 28], [32, 38], [28, 38], [28, 28], [10, 28]];
difference() {
    translate([0, 0, -10]) cube([60, 40, 10]);
    translate([0, 0, -4]) linear_extrude(height = 5) polygon(outline);
}
