// Survey item 35 test part (stock and setup suggestions): a 50 x 30 x 12 block with a pocket in
// its top (20 x 12, 4 deep), a recess in its bottom (16 x 10, 3 deep) and a hole 6 across along
// X right through, drawn standing on its long side and turned 30 degrees about Z (as a model
// often comes): the smallest stock lays it flat again.
tilt = 30;
module part() {
    difference() {
        cube([50, 30, 12]);
        translate([8, 9, 8]) cube([20, 12, 5]);
        translate([30, 10, -1]) cube([16, 10, 4]);
        translate([-1, 15, 6]) rotate([0, 90, 0]) cylinder(d = 6, h = 52, $fn = 48);
    }
}
rotate([0, 0, tilt]) rotate([90, 0, 0]) part();
