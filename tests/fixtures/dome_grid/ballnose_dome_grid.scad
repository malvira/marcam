// Ball nose surface finish test part for marcam
// A block with a rectangular pocket and a grid of half domes.
// convex  (concave = false): hemispheres stand up from the pocket floor and
//          their tops sit `depth_offset` below the top face.
// concave (concave = true):  hemispherical bowls are cut down into the pocket
//          floor, which sits `depth_offset` below the top face (0 = bowls cut
//          straight into the top face, no pocket).
// The stock height is the same in both modes.
//
// All units mm. Origin: XY centered on the part, Z=0 at the top face
// (the usual CAM work zero), so the part occupies Z = -stock_h .. 0.

/* [Domes] */
concave      = false; // true = recessed bowls, false = raised domes
dome_d       = 10;   // half dome diameter
count_x      = 4;    // domes along X
count_y      = 3;    // domes along Y
spacing      = 4;    // gap between neighbouring domes (edge to edge)
depth_offset = 1;    // extra recess below the top face (dome tops, or the floor the bowls are cut into)

/* [Pocket and stock] */
margin       = 5;    // gap from the outer domes to the pocket wall
wall         = 8;    // wall thickness around the pocket
floor_t      = 5;    // material under the pocket floor
pocket_r     = 3;    // pocket corner radius (0 = sharp corners)

/* [Orientation mark] */
mark         = 6;    // legs of the step off the corner by dome (1,1) (the -X -Y one); 0 = none
mark_depth   = 1;    // how deep it is, from the top face

/* [Resolution] */
$fn = 96;

// ---- derived sizes ----
dome_r   = dome_d / 2;
pitch    = dome_d + spacing;                       // center to center
grid_x   = count_x * dome_d + (count_x - 1) * spacing;
grid_y   = count_y * dome_d + (count_y - 1) * spacing;
pocket_x = grid_x + 2 * margin;
pocket_y = grid_y + 2 * margin;
pocket_d = concave ? depth_offset : dome_r + depth_offset;  // pocket depth
stock_x  = pocket_x + 2 * wall;
stock_y  = pocket_y + 2 * wall;
stock_h  = dome_r + depth_offset + floor_t;       // same for both modes

echo(str(concave ? "Concave" : "Convex", " | Stock ", stock_x, " x ", stock_y, " x ", stock_h,
         " | pocket ", pocket_x, " x ", pocket_y, " deep ", pocket_d,
         " | pitch ", pitch));

module rounded_rect(x, y, h, r) {
    if (r <= 0)
        translate([-x/2, -y/2, 0]) cube([x, y, h]);
    else
        linear_extrude(h)
            offset(r = r) square([x - 2*r, y - 2*r], center = true);
}

module dome_positions() {
    for (i = [0 : count_x - 1], j = [0 : count_y - 1])
        translate([-grid_x/2 + dome_r + i * pitch,
                   -grid_y/2 + dome_r + j * pitch,
                   -pocket_d])
            children();
}

module half_dome() {
    intersection() {
        sphere(r = dome_r);
        // starts a hair below the floor so the union is manifold
        translate([-dome_r, -dome_r, -0.01]) cube([dome_d, dome_d, dome_r + 0.01]);
    }
}

module bowl() {
    intersection() {
        sphere(r = dome_r);
        // extends a hair above the floor for a clean cut
        translate([-dome_r, -dome_r, -dome_r]) cube([dome_d, dome_d, dome_r + 0.01]);
    }
}

module block_with_pocket() {
    difference() {
        translate([0, 0, -stock_h]) rounded_rect(stock_x, stock_y, stock_h, 0);
        // pocket, overshooting the top face for a clean cut
        if (pocket_d > 0)
            translate([0, 0, -pocket_d])
                rounded_rect(pocket_x, pocket_y, pocket_d + 1, min(pocket_r, margin));
    }
}

// a step off the block's corner: which way round it is
module orientation_mark() {
    if (mark > 0)
        translate([-stock_x/2, -stock_y/2, -mark_depth])
            linear_extrude(mark_depth + 1)
                polygon([[-1, -1], [mark + 1, -1], [-1, mark + 1]]);
}

module part() {
    difference() {
        block_and_domes();
        orientation_mark();
    }
}

module block_and_domes() {
    if (concave)
        difference() {
            block_with_pocket();
            dome_positions() bowl();
        }
    else
        union() {
            block_with_pocket();
            dome_positions() half_dome();
        }
}

part();
