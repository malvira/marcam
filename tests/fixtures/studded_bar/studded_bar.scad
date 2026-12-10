// A bar studded with small square bosses all round (marcam toolpath survey, item 7: the order
// pieces are cut in). Each boss's top edges are short sharp edges to deburr, scattered round
// the axis and along it: cut in the order they are found, the tool goes to and fro; in a tour,
// one ring of bosses after the next. Origin on the axis, X from 0 to length.

/* [Bar] */
bar_r = 6;          // bar radius (mm)
length = 40;        // along X
/* [Bosses] */
rings = 6;          // rings of bosses along X
per_ring = 8;       // bosses round each ring
boss = 3;           // boss size, square (mm)
height = 1.5;       // how far a boss stands off the bar
first_x = 6;        // the first ring's X
pitch = 5;          // X between rings
stagger = true;     // every other ring turned half a pitch

$fn = 96;

rotate([0, 90, 0]) {
    cylinder(r = bar_r, h = length);
    for (i = [0 : rings - 1], j = [0 : per_ring - 1])
        rotate([0, 0, (j + (stagger && i % 2 == 1 ? 0.5 : 0)) * 360 / per_ring])
            translate([bar_r - 0.5, -boss / 2, first_x + i * pitch - boss / 2])
                cube([height + 0.5, boss, boss]);
}
