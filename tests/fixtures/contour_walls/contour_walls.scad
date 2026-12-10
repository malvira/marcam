// Survey item 28 test part (contour walls): a 40 x 20 x 6 block to be cut out of a 60 x 40 x 10
// block on the vise (Z 0 at the top) by a contour round it with tabs, and a groove 1 mm deep
// along an open path on its top (a hair wider than the 3.175 mm flat: its facets outside the tool), traced by an open contour.
groove = [[15, 20], [30, 24], [45, 20]];
difference() {
    translate([10, 10, -6]) cube([40, 20, 6]);
    for (i = [0 : len(groove) - 2])
        hull() {
            translate([groove[i][0], groove[i][1], -1]) cylinder(r = 1.65, h = 2, $fn = 32);
            translate([groove[i + 1][0], groove[i + 1][1], -1]) cylinder(r = 1.65, h = 2, $fn = 32);
        }
}
