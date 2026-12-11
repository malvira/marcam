// Survey item 26 test part (corners the tool goes round, as arcs): a five-pointed star 44
// across, 5 tall, on a 60 x 60 base (Z 0 at the star's top, the base's top Z -5, X 0 Y 0 at
// the block's corner), an L-shaped hole 5 wide through the star to the base. The project roughs
// round it (adaptive, 0.3 left) and finishes its outline and the hole with one contour.
star = [[30.0, 52.0], [24.1221, 38.0902], [9.0768, 36.7984], [20.4894, 26.9098], [17.0687, 12.2016], [30.0, 20.0], [42.9313, 12.2016], [39.5106, 26.9098], [50.9232, 36.7984], [35.8779, 38.0902]];
hole = [[24.0, 24.0], [36.0, 24.0], [36.0, 29.0], [29.0, 29.0], [29.0, 36.0], [24.0, 36.0]];
translate([0, 0, -10]) cube([60, 60, 5]);
translate([0, 0, -5]) linear_extrude(5) difference() { polygon(star); polygon(hole); }
