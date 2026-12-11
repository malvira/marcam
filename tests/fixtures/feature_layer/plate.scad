// Feature layer test part (survey item 44, STEP-NC-style features): a 60 x 40 x 10 plate with
// four 6 mm holes through on a pattern. `version` "a" as designed; "b" a design change
// elsewhere (a 20 x 8 pocket 3 deep added between the holes, re-meshed finer): the holes are
// found again on it; "c" one hole left out.
version = "a";
$fn = version == "b" ? 128 : 96;
xs = [15, 45];
holes = [for (x = xs) for (y = [10, 30]) [x, y]];
kept = version == "c" ? [for (i = [0 : 2]) holes[i]] : holes;
translate([0, 0, -10]) difference() {
    cube([60, 40, 10]);
    for (h = kept) translate([h[0], h[1], -1]) cylinder(d = 6, h = 12);
    if (version == "b") translate([20, 16, 7]) cube([20, 8, 4]);
}
