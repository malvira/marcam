// Survey item 32 test part (V-carve inlays): a 55 x 30 x 10 block (Z 0 at its top) with an
// arrow (not symmetric: the plug must be mirrored) V-carved by a 90 degree bit, 1.2 mm deep at
// most (the wide parts flat). The V's walls in 0.05 mm steps. The plug is cut from the same
// outline with Inlay "male" (start depth 1.0, glue gap 0.1) and turned over about Y.
arrow = [[10, 10], [30, 10], [30, 5], [42, 15], [30, 25], [30, 20], [10, 20]];
depth = 1.2;
step = 0.05;
difference() {
    translate([0, 0, -10]) cube([55, 30, 10]);
    for (k = [0 : round(depth / step) - 1])
        translate([0, 0, -(k + 1) * step])
            linear_extrude(height = step + 0.01) offset(delta = -k * step) polygon(arrow);
}
