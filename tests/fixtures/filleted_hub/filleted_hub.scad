// A hub with twisted blades and a real fillet where each blade meets the hub (marcam toolpath
// survey, item 8: the fillet pencil pass as a rolling ball). Each cross-section is the hub and
// blades with their inside corners rounded (offset in, then out), twisted along X. Origin on the
// axis, X from 0 to length.

/* [Hub] */
hub_r = 8;          // hub radius (mm)
length = 30;        // along X
/* [Blades] */
blades = 5;
tip_r = 13;         // blade tip radius
thick = 2.5;        // blade thickness
twist = 40;         // degrees the blades turn over the length
/* [Fillet] */
fillet = 1.5;       // fillet radius where a blade meets the hub

$fn = 48;

module section()
    offset(r = -fillet) offset(delta = fillet) {
        circle(r = hub_r);
        for (k = [0 : blades - 1])
            rotate(k * 360 / blades) translate([0, -thick / 2]) square([tip_r, thick]);
    }

rotate([0, 90, 0]) rotate([0, 0, 0])
    linear_extrude(height = length, twist = twist, slices = 40, convexity = 6) section();
