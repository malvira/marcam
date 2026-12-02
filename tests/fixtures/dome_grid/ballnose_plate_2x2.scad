// Ball nose surface finish test plate for marcam (the part of Tools > Finish test).
// A block with two pockets side by side: on the left half domes standing on a pocket's floor,
// on the right the same number of dishes (hemispherical bowls) cut down from a shallow pocket.
// A small round pocket in the wall between the two pockets, toward the front, says which way
// round it is (the domes are on the left); away from the block's edges, where clamps sit.
//
// All units mm. Origin: XY centered on the part, Z=0 at the top face
// (the usual CAM work zero), so the part occupies Z = -stock_h .. 0.

/* [Domes and dishes] */
// (defaults for 3.2 mm stock and a 2 mm ball: the wizard's plate was dome_d 10, pitch 14,
// depth_offset 1, fillet_r 1.5875, margin 5, wall 8, group_gap 8, floor_t 5, pocket_r 3)
dome_d       = 4;    // half dome and dish diameter (full hemispheres)
count_x      = 2;    // of each, along X
count_y      = 2;    // of each, along Y
pitch        = 8;    // centre to centre, within the domes and within the dishes (without cell walls; with them: cell + cell_wall)
depth_offset = 0.2;  // dome tops and dish rims below the top face

fillet_r     = 1;    // fillets at the dome feet, rounding of the dish rims: the ball's radius (2 mm ball); 0 = sharp

/* [Cells] */
// Each dome and each dish in a small pocket of its own, walls between them: each found as a pocket
// of its own by the app's picking. Off: the domes share one pocket and the dishes another.
cell_walls   = true;
cell         = 10;   // a cell pocket's size (its foot to its wall: 2.17, room for the 2 mm ball)
cell_wall    = 1.5;  // the walls between the cells
cell_spread  = 0.1;  // each cell this much bigger than the one before (10.0, 10.1 ... 10.7): no two alike,
                     // so that picking one never picks its twins too

/* [Pockets and stock] */
margin       = 3;    // gap from the outer domes to the pocket wall
wall         = 6;    // the walls round the outside of the pockets
group_gap    = 6;    // the wall between the domes' pocket and the dishes' (the mark is in it)
floor_t      = 1;    // material under the domes' pocket and the dishes
pocket_r     = 1.5;  // pocket corner radius (at least the ball's radius)
// The block's size: 0 = just big enough for the pockets and walls (63.8 x 34.9 x 3.2 at the defaults; 54 x 30 x 3.2 without cell walls).
// A bigger number fits it to your own stock: the pockets stay in the middle (walls grow), the
// extra height goes under the floor. Smaller than needed: refused.
block_x      = 0;
block_y      = 0;
block_h      = 0;

/* [Orientation mark] */
mark_d       = 3;    // diameter of the round mark in the middle wall (0 = none)
mark_depth   = 0.5;  // how deep it is, from the top face
mark_y       = 0;    // where along Y (0: halfway between the pockets' front edge and their middle)

/* [Resolution] */
$fn = 160;

// ---- derived sizes ----
dome_r   = dome_d / 2;
n_cells  = 2 * count_x * count_y;
cell_max = cell + cell_spread * (n_cells - 1);
step     = cell_walls ? cell_max + cell_wall : pitch;
pocket_x = cell_walls ? (count_x - 1) * step + cell_max : (count_x - 1) * pitch + dome_d + 2 * margin;
pocket_y = cell_walls ? (count_y - 1) * step + cell_max : (count_y - 1) * pitch + dome_d + 2 * margin;
need_x   = 2 * pocket_x + 2 * wall + group_gap;
need_y   = pocket_y + 2 * wall;
deep     = dome_r + depth_offset;
need_h   = deep + floor_t;
stock_x  = block_x > 0 ? block_x : need_x;
stock_y  = block_y > 0 ? block_y : need_y;
stock_h  = block_h > 0 ? block_h : need_h;
side_x   = (pocket_x + group_gap) / 2;   // a pocket's middle from the block's

// ---- fillet geometry (a circle in the XZ half plane, the flat at z = 0): tangent to the flat
// and to the sphere, in the air by a dome's foot, in the material at a dish's rim ----
f        = max(fillet_r, 0);
foot_r   = sqrt(dome_r * dome_r + 2 * dome_r * f);   // where it meets the flat
tangent  = atan2(f, foot_r);                         // elevation where it meets the sphere

assert(stock_x >= need_x, str("block_x at least ", need_x));
assert(stock_y >= need_y, str("block_y at least ", need_y));
assert(stock_h >= need_h, str("block_h at least ", need_h));
assert(2 * foot_r <= step, str("fillets overlap: pitch at least ", 2 * foot_r));
assert(!cell_walls || cell >= 2 * foot_r + 2, str("cell at least ", 2 * foot_r + 2, " (the fillet's foot, and room to its wall)"));
assert(!cell_walls || cell_wall >= 1, "cell_wall at least 1");
assert(cell_walls || foot_r - dome_r <= margin, str("fillet in the pocket wall: margin at least ", foot_r - dome_r));

function arc(c, r, a0, a1, n) = [for (i = [0 : n]) c + r * [cos(a0 + (a1 - a0) * i / n), sin(a0 + (a1 - a0) * i / n)]];

mark_at  = mark_y != 0 ? mark_y : -pocket_y / 4;
assert(mark_d <= 0 || mark_d <= group_gap - 2, str("mark_d at most ", group_gap - 2, " (the middle wall less 1 mm each side)"));
assert(mark_depth < stock_h, "mark_depth: through the block");
assert(mark_d <= 0 || abs(mark_at) + mark_d / 2 <= stock_y / 2 - 1, "mark_y: the mark off the block");

echo(str("Stock ", stock_x, " x ", stock_y, " x ", stock_h));

module pocket(depth) {
    translate([0, 0, -depth])
        linear_extrude(depth + 1)
            offset(r = pocket_r)
                square([pocket_x - 2 * pocket_r, pocket_y - 2 * pocket_r], center = true);
}

module cell_pocket(depth, k = 0) {
    c = cell + cell_spread * k;
    translate([0, 0, -depth])
        linear_extrude(depth + 1)
            offset(r = pocket_r)
                square([c - 2 * pocket_r, c - 2 * pocket_r], center = true);
}

// (each cell's number: the domes 0 .. n-1, the dishes after them)
module cells(first, depth) {
    for (i = [0 : count_x - 1], j = [0 : count_y - 1])
        translate([(i - (count_x - 1) / 2) * step, (j - (count_y - 1) / 2) * step, 0])
            cell_pocket(depth, first + j * count_x + i);
}

module places() {
    for (i = [0 : count_x - 1], j = [0 : count_y - 1])
        translate([(i - (count_x - 1) / 2) * step, (j - (count_y - 1) / 2) * step, 0])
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
                if (cell_walls) {
                    translate([-side_x, 0, 0]) cells(0, deep);
                    translate([side_x, 0, 0]) cells(count_x * count_y, depth_offset);
                } else {
                    translate([-side_x, 0, 0]) pocket(deep);
                    translate([side_x, 0, 0]) pocket(depth_offset);
                }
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
