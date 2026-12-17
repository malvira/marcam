// Survey item 44 test part (thin walls, both sides per level): a square tube 40 x 40 outside
// with a 36 x 36 bore (walls 2 mm, the bore's corners rounded by the tool), 12 deep, cut into a 50 x 50 x 15 block by one contour of two
// regions with a 3.175 flat: round the tube's outside, and inside its bore (the bore's core left
// standing, as a contour leaves it). Z 0 at the top, X 0 Y 0 at the block's corner.
$fn = 48;
t = 3.175;
module sq(s) { translate([25, 25]) square(s, center = true); }
difference() {
    translate([0, 0, -15]) cube([50, 50, 15]);
    translate([0, 0, -12]) linear_extrude(12.01) {
        // round the outside: the tool's width out from it (as the tool sweeps it: its path's
        // corners mitred, the groove's outer corners round)
        difference() { offset(r = t / 2) offset(delta = t / 2) sq(40); sq(40); }
        // inside the bore: the tool's width in from it (the bore's corners round, the core's sharp)
        difference() { offset(r = t / 2) offset(delta = -t / 2) sq(36); offset(delta = -t) sq(36); }
    }
}
