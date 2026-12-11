// Survey item 44 test part (text in a TrueType font): a plaque, an 80 x 20 x 6 block (Z 0 at
// its top, X 0 Y 0 at its corner), V-carved with a line of text 6 mm high on its top.
cube_size = [80, 20, 6];
translate([0, 0, -cube_size[2]]) cube(cube_size);
