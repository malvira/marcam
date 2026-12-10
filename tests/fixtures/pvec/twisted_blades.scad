// Twisted-blade impeller sector for the smooth lean (marcam toolpath survey, item 3).
// Four blades on a hub round the X axis, twisting along X and leaning over their channels,
// with root fillets tighter than a 2 mm ball: where the per-point lean ladder flips between
// turned and upright from one point to the next. Origin on the axis, X from 0 (front) to
// hub_length; the blades from blade_x0 to blade_x1.

/* [Hub] */
hub_r = 5;          // hub radius (mm)
hub_length = 36;    // along X
/* [Blades] */
blades = 4;
blade_x0 = 8;       // where the blades start along X
blade_x1 = 28;      // and end
tip_r = 11;         // blade tip radius
thickness = 1.4;    // blade thickness
lean = 12;          // blade lean over its channel (deg)
twist = 40;         // total twist over the blades' length (deg)
fillet = 0.6;       // root fillet radius (a 2 mm ball's radius is 1)

$fn = 48;

module section() {
    // hub circle and leaning blades, the concave roots filleted (closing: out, then in)
    offset(r = -fillet) offset(r = fillet)
    union() {
        circle(r = hub_r);
        for (k = [0 : blades - 1])
            rotate(k * 360 / blades)
                multmatrix([[1, 0, 0, 0], [tan(lean), 1, 0, 0], [0, 0, 1, 0], [0, 0, 0, 1]])
                    translate([hub_r - 1, -thickness / 2]) square([tip_r - hub_r + 1, thickness]);
    }
}

rotate([0, 90, 0]) {
    // the hub, front and back of the blades
    // (the hub beside the blades only, overlapping them a little: one closed solid)
    cylinder(r = hub_r, h = blade_x0 + 0.5);
    translate([0, 0, blade_x1 - 0.5]) cylinder(r = hub_r, h = hub_length - blade_x1 + 0.5);
    translate([0, 0, blade_x0])
        linear_extrude(height = blade_x1 - blade_x0, twist = twist, slices = 32, convexity = 6)
            section();
}
