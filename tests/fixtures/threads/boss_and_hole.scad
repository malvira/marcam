// Thread milling test plate for marcam: two round bosses to thread outside and a tap-drilled
// hole to thread inside, on a plate.
//
// All units mm. Origin: the plate's front left corner at Z=0 on its bottom; the plate 50 x 30 x 8,
// so the bosses' tops are the part's top (Z 18 and Z 16).
//   - an M8 boss: 8 mm across, 10 high (Z 8..18) at (10, 15), on the plate's top (a shoulder);
//   - an M6 boss: 6 mm across, 8 high (Z 8..16) at (36, 15);
//   - a 5 mm hole through the plate at (24, 15), between them: M6 x 1's tap drill.
// Regenerate: openscad -o boss_and_hole.stl boss_and_hole.scad

$fn = 96;

difference() {
    union() {
        cube([50, 30, 8]);
        translate([10, 15, 8]) cylinder(d = 8, h = 10);
        translate([36, 15, 8]) cylinder(d = 6, h = 8);
    }
    translate([24, 15, -1]) cylinder(d = 5, h = 10);
}
