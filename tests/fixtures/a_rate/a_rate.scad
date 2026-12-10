// Survey item 14 test part (the A axis's top rate): a slim twisted bar, 30 mm along X, a 6 x 6
// square turned a half turn over its length, on the turning axis. Finished round A close to the
// axis (radius 3 to 4.2), a cut at F600 turns A about 16000 deg/min, past what A can.
rotate([0, 90, 0]) translate([0, 0, -30])
    linear_extrude(height = 30, twist = 180, slices = 120) square(6, center = true);
