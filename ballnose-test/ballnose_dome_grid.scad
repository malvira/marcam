// Ball nose surface finish test part for marcam
// A block with a rectangular pocket and a grid of half domes.
// convex  (concave = false): hemispheres stand up from the pocket floor and
//          their tops sit `depth_offset` below the top face.
// concave (concave = true):  hemispherical bowls are cut down into the pocket
//          floor, which sits `depth_offset` below the top face (0 = bowls cut
//          straight into the top face, no pocket).
// The stock height is the same in both modes. `fillet_r` blends the dome or
// bowl into the flat: a concave fillet at the foot of a convex dome, a rounded
// edge at the rim of a concave bowl. The spherical part keeps radius dome_d/2;
// `spacing` and `margin` are measured from the sphere edge, so the fillet
// uses up some of them. A CAM face picker that groups facets by the angle between
// them (marcam: any edge under 30 degrees joins) would take floor, fillets and
// domes as one curved face: `floor_lip` ends the fillet, still fully tangent, that
// far above the floor with a vertical step down to it.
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
fillet_r     = 1;    // radius blending the dome/bowl into the flat floor (0 = sharp edge)
floor_lip    = 0.002; // tiny step where the fillet meets the floor, so the floor is its own flat face (0 = smooth)

/* [Pocket and stock] */
margin       = 5;    // gap from the outer domes to the pocket wall
wall         = 8;    // wall thickness around the pocket
floor_t      = 5;    // material under the pocket floor
pocket_r     = 3;    // pocket corner radius (0 = sharp corners)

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

// ---- fillet geometry (2D profile in the XZ half plane, floor at z = 0) ----
// The fillet circle sits in the material, outside the sphere -> |c| = R + f:
// convex at (fx, h+f) (concave blend at the foot), concave at (fx, h-f)
// (rounded rim, no undercut). Both are raised by the lip h; the sphere is not.
// (no lip without a fillet, nor above the top face when bowls are cut into it)
f      = max(fillet_r, 0);
h      = f > 0 && pocket_d > 0 ? max(floor_lip, 0) : 0;
fz     = (concave ? -f : f) + h;
fx     = sqrt(pow(dome_r + f, 2) - fz*fz);
foot_r = f > 0 ? fx : dome_r;                      // where the blend meets the flat

assert(2 * foot_r <= pitch + 1e-9,
       str("fillets overlap: increase spacing to at least ", 2*foot_r - dome_d));
assert(foot_r - dome_r <= margin + 1e-9,
       str("fillet runs into the pocket wall: increase margin to at least ", foot_r - dome_r));

echo(str(concave ? "Concave" : "Convex", " | Stock ", stock_x, " x ", stock_y, " x ", stock_h,
         " | pocket ", pocket_x, " x ", pocket_y, " deep ", pocket_d,
         " | pitch ", pitch, " | fillet ", f, " | footprint dia ", 2*foot_r));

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

// points on an arc, without its first point (it equals the previous segment's end)
function arc(c, r, a0, a1, n) = [for (i = [1 : n]) c + r * [cos(a0 + (a1 - a0) * i / n),
                                                            sin(a0 + (a1 - a0) * i / n)]];
function segs(deg) = max(2, ceil($fn / 4 * abs(deg) / 90));

// Revolved profiles: the pole and the tangent points sit exactly on the
// design surface, so dome tops / bowl bottoms land at the nominal depth.
module half_dome() {
    phi = atan2(fz, fx);                           // sphere/fillet tangent elevation
    rotate_extrude()
        polygon(concat(
            [[0, -0.01], [foot_r, -0.01], [foot_r, h]], // a hair below the floor: manifold union
            f > 0 ? arc([fx, fz], f, -90, phi - 180, segs(90 - phi)) : [],
            arc([0, 0], dome_r, phi, 90, segs(90 - phi))));
}

module bowl() {
    psi = atan2(fz, fx);                           // sphere/fillet tangent elevation
    rotate_extrude()
        polygon(concat(
            [[0, h + 0.01], [0, -dome_r]],
            arc([0, 0], dome_r, -90, psi, segs(psi + 90)),
            f > 0 ? arc([fx, fz], f, 180 + psi, 90, segs(90 + psi)) : [],
            [[foot_r, h + 0.01]]));                // a hair above the floor: clean cut
}

// the lip round a bowl: a disk standing h above the floor, cut out by the bowl
module bowl_lip() {
    top = fz + f;                                  // = h, rounded as the bowl arc ends: no slivers
    rotate_extrude() polygon([[0, -0.01], [foot_r, -0.01], [foot_r, top], [0, top]]);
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

module part() {
    if (concave)
        difference() {
            union() {
                block_with_pocket();
                if (h > 0) dome_positions() bowl_lip();
            }
            dome_positions() bowl();
        }
    else
        union() {
            block_with_pocket();
            dome_positions() half_dome();
        }
}

part();
