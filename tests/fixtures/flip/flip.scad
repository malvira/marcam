// Survey item 36 test part (the flip wizard): a 40 x 30 x 8 plate with a 24 x 14 pocket 3 deep
// in its top, cut from a 50 x 40 x 12 block (Z 0 at the block's top, the part's bottom at Z -8).
difference() {
    translate([0, 0, -8]) cube([40, 30, 8]);
    translate([8, 8, -3]) cube([24, 14, 4]);
}
