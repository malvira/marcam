// op_block: the 3-axis (vise) op test part for marcam. One small aluminium block that exercises
// every vise operation:
//   face            the block's top, 1 mm
//   pocket          a 12 x 10 rounded-rectangle pocket, flat floor, 3 deep (adaptive clearing)
//   pocket + follow_floor   a spherical dish, 12 across, 2.5 deep (curved floor)
//   adaptive_finish the dish's floor (ball)
//   rough3d         the round pocket round a dome (18 across, 4 deep, the dome 10 across)
//   raster3d        the dome (ball)
//   waterline       the dome's sides and the pocket's wall (ball)
//   drill           two 3 mm through holes (drill-3)
//   bore            an 8 mm through hole, and the M6 tap-drill hole (5 mm, blind, 8 deep)
//   thread_mill     M6 x 1 inside that hole, and M6 x 1 outside a 6 mm boss standing in a pocket
//   chamfer         the 8 mm hole's edge and the part's outline (V-bit deburr)
//   engrave, vcarve text on the top (marcam's own font, typed in the operation)
//   contour         the cut-out round the outline, with tabs
// Stock: a 60 x 48 x 15 block (aluminium), held in the vise by its Y sides (the jaws take the
// bottom 3 mm). Frame: the block's low X/Y corner at X0 Y0, its top at Z0. The part is 50 x 38 x 10,
// from (5, 5, -11) to (55, 43, -1): 5 mm round it for the 3.175 cut-out tool, 1 mm above the jaws.
// Tools (makera-starter): spiral-o-metal-3.175x12, ball-metal-2x6, drill-3, thread-m6,
// chamfer-90-4, engraving-metal-30-0.2.
// Render: openscad -o op_block.stl --export-format=binstl op_block.scad

/* [Hidden] */
$fn = 96;
eps = 0.01;
top = -1;            // the part's top (1 mm faced off the block)
bottom = -11;        // the part's bottom
x0 = 5; y0 = 5; px = 50; py = 38; corner_r = 3;

module rrect(x, y, r) { offset(r) offset(-r) square([x, y], center = true); }

module part_body() {
  difference() {
    translate([x0 + px / 2, y0 + py / 2, bottom]) linear_extrude(top - bottom) rrect(px, py, corner_r);
    // the pocket the boss stands in: 18 x 16, corners r 3, 6 deep, 5 mm or more round the boss
    // of room for the thread mill (an open corner shoulder put its lead-out in the uncut margin)
    translate([44, 14, top - 6]) linear_extrude(10) rrect(18, 16, 3);
  }
  // the M6 boss in its pocket, flush with the top
  translate([44, 14, top - 6 - eps]) cylinder(d = 6, h = 6 + eps);
}

difference() {
  part_body();
  // flat-floor pocket, 12 x 10, corners r 2, 3 deep
  translate([13, 33, top - 3]) linear_extrude(3 + 1) rrect(12, 10, 2);
  // spherical dish, 12 across, 2.5 deep: R = (6^2 + 2.5^2) / (2 x 2.5)
  let (c = 6, d = 2.5, R = (c * c + d * d) / (2 * d))
    translate([28, 33, top - d + R]) sphere(r = R, $fn = 128);
  // round pocket 18 across, 4 deep, round a dome (below)
  difference() {
    translate([45, 33, top - 4]) cylinder(d = 18, h = 4 + 1);
    // the dome: a spherical cap 10 across, 3.5 high on the pocket's floor
    let (c = 5, h = 3.5, R = (c * c + h * h) / (2 * h))
      intersection() {
        translate([45, 33, top - 4 + h - R]) sphere(r = R, $fn = 128);
        translate([45, 33, top - 4 - eps]) cylinder(d = 12, h = h + 1);
      }
  }
  // 8 mm through hole (bore)
  translate([12, 14, bottom - 1]) cylinder(d = 8, h = 20);
  // M6 tap-drill hole, 5 mm, blind 8 deep (bore, then thread_mill inside)
  translate([24, 14, top - 8]) cylinder(d = 5, h = 9);
  // two 3 mm through holes (drill-3)
  for (y = [9.5, 18.5]) translate([31, y, bottom - 1]) cylinder(d = 3, h = 20);
}
