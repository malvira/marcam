// Ball nose surface finish test plate for marcam (the part of Tools > Finish test).
// A block with two pockets side by side: on the left half domes standing on a pocket's floor,
// on the right the same number of dishes (hemispherical bowls) cut down from a shallow pocket.
// A small round pocket in the wall between the two pockets, toward the front, says which way
// round it is (the domes are on the left); away from the block's edges, where clamps sit.
//
// All units mm. Origin: XY centered on the part, Z=0 at the top face
// (the usual CAM work zero), so the part occupies Z = -stock_h .. 0.

/* [Domes and dishes] */
dome_d       = 10;   // half dome and dish diameter
count_x      = 2;    // of each, along X
count_y      = 2;    // of each, along Y
pitch        = 14;   // center to center
depth_offset = 1;    // dome tops and dish rims below the top face

fillet_r     = 1.5875; // fillets at the dome feet, rounding of the dish rims: the ball's radius (3.175 ball); 0 = sharp

/* [Pockets and stock] */
margin       = 5;    // gap from the outer domes to the pocket wall
wall         = 8;    // walls round and between the pockets
floor_t      = 5;    // material under the domes' pocket and the dishes
pocket_r     = 3;    // pocket corner radius
// The block's size: 0 = just big enough for the pockets and walls (92 x 50 x 11 at the defaults).
// A bigger number fits it to your own stock: the pockets stay in the middle (walls grow), the
// extra height goes under the floor. Smaller than needed: refused.
block_x      = 0;
block_y      = 0;
block_h      = 0;

/* [Orientation mark] */
mark_d       = 4;    // diameter of the round mark in the middle wall (0 = none)
mark_depth   = 1;    // how deep it is, from the top face
mark_y       = 0;    // where along Y (0: halfway between the pockets' front edge and their middle)

/* [Resolution] */
$fn = 160;

// ---- derived sizes ----
dome_r   = dome_d / 2;
pocket_x = (count_x - 1) * pitch + dome_d + 2 * margin;
pocket_y = (count_y - 1) * pitch + dome_d + 2 * margin;
need_x   = 2 * pocket_x + 3 * wall;
need_y   = pocket_y + 2 * wall;
deep     = dome_r + depth_offset;
need_h   = deep + floor_t;
stock_x  = block_x > 0 ? block_x : need_x;
stock_y  = block_y > 0 ? block_y : need_y;
stock_h  = block_h > 0 ? block_h : need_h;
side_x   = (pocket_x + wall) / 2;   // a pocket's middle from the block's

// ---- fillet geometry (a circle in the XZ half plane, the flat at z = 0): tangent to the flat
// and to the sphere, in the air by a dome's foot, in the material at a dish's rim ----
f        = max(fillet_r, 0);
foot_r   = sqrt(dome_r * dome_r + 2 * dome_r * f);   // where it meets the flat
tangent  = atan2(f, foot_r);                         // elevation where it meets the sphere

assert(stock_x >= need_x, str("block_x at least ", need_x));
assert(stock_y >= need_y, str("block_y at least ", need_y));
assert(stock_h >= need_h, str("block_h at least ", need_h));
assert(2 * foot_r <= pitch, str("fillets overlap: pitch at least ", 2 * foot_r));
assert(foot_r - dome_r <= margin, str("fillet in the pocket wall: margin at least ", foot_r - dome_r));

function arc(c, r, a0, a1, n) = [for (i = [0 : n]) c + r * [cos(a0 + (a1 - a0) * i / n), sin(a0 + (a1 - a0) * i / n)]];

mark_at  = mark_y != 0 ? mark_y : -pocket_y / 4;
assert(mark_d <= 0 || mark_d <= wall - 2, str("mark_d at most ", wall - 2, " (the middle wall less 1 mm each side)"));
assert(mark_d <= 0 || abs(mark_at) + mark_d / 2 <= stock_y / 2 - 1, "mark_y: the mark off the block");

echo(str("Stock ", stock_x, " x ", stock_y, " x ", stock_h));

module pocket(depth) {
    translate([0, 0, -depth])
        linear_extrude(depth + 1)
            offset(r = pocket_r)
                square([pocket_x - 2 * pocket_r, pocket_y - 2 * pocket_r], center = true);
}

module places() {
    for (i = [0 : count_x - 1], j = [0 : count_y - 1])
        translate([(i - (count_x - 1) / 2) * pitch, (j - (count_y - 1) / 2) * pitch, 0])
            children();
}

module dome() {
    rotate_extrude()
        polygon(concat(
            [[0, -0.01], [foot_r, -0.01]],            // a hair below the floor: manifold union
            f > 0 ? arc([foot_r, f], f, -90, tangent - 180, 32) : [],
            [for (p = arc([0, 0], dome_r, tangent, 90, 48)) [max(p[0], 0), p[1]]]));
}

module dish() {
    rotate_extrude()
        polygon(concat(
            [[0, 0.01], [0, -dome_r]],
            [for (p = arc([0, 0], dome_r, -90, -tangent, 48)) [max(p[0], 0), p[1]]],
            f > 0 ? arc([foot_r, -f], f, 180 - tangent, 90, 32) : [],
            [[foot_r, 0.01]]));                       // a hair above the flat for a clean cut
}

module part() {
    difference() {
        union() {
            difference() {
                translate([-stock_x / 2, -stock_y / 2, -stock_h]) cube([stock_x, stock_y, stock_h]);
                translate([-side_x, 0, 0]) pocket(deep);
                translate([side_x, 0, 0]) pocket(depth_offset);
                translate([side_x, 0, -depth_offset]) places() dish();
            }
            translate([-side_x, 0, -deep]) places() dome();
        }
        if (mark_d > 0)
            translate([0, mark_at, -mark_depth])
                cylinder(d = mark_d, h = mark_depth + 1, $fn = 64);
    }
}

part();
