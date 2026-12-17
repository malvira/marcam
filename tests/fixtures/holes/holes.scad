// Survey item 34 test part (hole order and chip breaking): a 60 x 40 x 8 plate (Z 0 at its
// top) with 30 holes 3.2 mm across, 6 deep, scattered (as an imported drawing lists them: in no
// useful order).
holes = [[52,7],[8,33],[30,20],[15,8],[45,32],[22,27],[38,12],[5,15],[55,25],[27,5],
         [12,22],[48,18],[33,35],[18,14],[42,5],[7,27],[25,33],[50,12],[35,25],[10,5],
         [20,35],[40,20],[28,12],[53,35],[15,30],[45,8],[32,30],[5,20],[38,28],[22,18]];
difference() {
    translate([0, 0, -8]) cube([60, 40, 8]);
    for (p = holes) translate([p[0], p[1], -6]) cylinder(d = 3.2, h = 7, $fn = 32);
}
