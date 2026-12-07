// Plate for marcam. Units mm. Vise: Z up, the block's top at Z0, its low corner at X0 Y0.
// A 70 x 50 x 15 block; the plate 60 x 40 x 10 from (5, 5, -11) to (65, 45, -1): 5 mm round it
// for the cut-out tool, and its bottom 1 mm above the jaws (3 mm of the block).
// Render: openscad -o plate.stl --export-format=binstl plate.scad

/* [Plate] */
plate_x = 60;     // [20:1:100]
plate_y = 40;     // [20:1:100]
plate_t = 10;     // [3:0.5:20]
corner_r = 4;     // [0:0.5:10]
/* [Pocket] */
pocket_x = 30;    // [5:0.5:50]
pocket_y = 20;    // [5:0.5:30]
pocket_depth = 5; // [1:0.5:9]
pocket_r = 3;     // [2:0.5:10] corner radius seen from above
fillet_r = 1.5;   // [0:0.25:3] floor fillet
/* [Holes] */
hole_d = 3.0;     // [1:0.1:8] the drill-3 drill
hole_inset = 5;   // [3:0.5:10]

/* [Hidden] */
$fn = 96;
eps = 0.01;
x0 = 5; y0 = 5; top = -1;

module rrect(x, y, r) { offset(r) offset(-r) square([x, y], center = true); }

module pocket_cutter() {
  translate([x0 + plate_x / 2, y0 + plate_y / 2, top - pocket_depth]) {
    // walls and the floor fillet: the outline shrunk by the fillet, swept by a ball (the
    // pocket is found by its rim, "curved floor": pocket with follow_floor, then a ball)
    minkowski() {
      translate([0, 0, fillet_r]) linear_extrude(pocket_depth)
        rrect(pocket_x - 2 * fillet_r, pocket_y - 2 * fillet_r, pocket_r - fillet_r);
      sphere(fillet_r);
    }
  }
}

difference() {
  translate([x0 + plate_x / 2, y0 + plate_y / 2, top - plate_t]) linear_extrude(plate_t) rrect(plate_x, plate_y, corner_r);
  pocket_cutter();
  for (sx = [0, 1], sy = [0, 1])
    translate([x0 + hole_inset + sx * (plate_x - 2 * hole_inset), y0 + hole_inset + sy * (plate_y - 2 * hole_inset), top - plate_t - 1])
      cylinder(d = hole_d, h = plate_t + 2);
}
