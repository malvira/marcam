// A hub with fins that lean off the radius (marcam toolpath survey, item 9: deburring along the
// edge's bisector). Each fin is a slab leaning `lean` degrees, its top cut square to its own
// sides, so neither top edge is symmetric about the radius: a V-bit over the axis chamfers one
// leg wider than the other; along the bisector, both alike. Origin on the axis, X 0 to length.

/* [Hub] */
hub_r = 8;          // hub radius (mm)
length = 30;        // along X
/* [Fins] */
fins = 6;
height = 4;         // fin height above the hub
thick = 2.4;        // fin thickness
lean = 30;          // degrees the fins lean off the radius
fin_from = 5;       // the fins' X from..to
fin_to = 25;

$fn = 96;

rotate([0, 90, 0]) {
    cylinder(r = hub_r, h = length);
    for (k = [0 : fins - 1])
        rotate([0, 0, k * 360 / fins])
            translate([hub_r - 1, 0, fin_from])
                rotate([0, 0, lean])
                    translate([0, -thick / 2, 0]) cube([height + 1 + 1.5, thick, fin_to - fin_from]);
}
