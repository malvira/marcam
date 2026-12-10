// Survey item 38 test part (automatic raster angle): a ridge 40 long, 16 wide at its foot and
// 8 high (45 degree flanks) on a 60 x 60 plate, its length turned 30 degrees from X; Z 0 at its
// top, the plate's top at Z -8. Its flanks slope at 120 degrees (across the ridge).
translate([0, 0, -12]) cube([60, 60, 4]);
translate([30, 30, -8]) rotate([0, 0, 30])
    rotate([90, 0, 90]) linear_extrude(height = 40, center = true)
        polygon([[-8, 0], [8, 0], [0, 8]]);
