// Survey item 31 test part (workholding and tabs): an L-shaped plate 6 mm thick, cut out of a
// 60 x 40 x 8 block on the vise (Z 0 at the stock's top) by a contour right through. Its
// corners are where evenly spaced tabs land badly.
outline = [[10, 8], [50, 8], [50, 20], [30, 20], [30, 32], [10, 32]];
translate([0, 0, -6]) linear_extrude(height = 6) polygon(outline);
