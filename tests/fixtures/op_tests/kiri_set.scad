// kiri_set: the op test part for marcam's Kiri:Moto 3-axis set (K1-K8). A small Gridfinity-style
// bin, one grid unit (42 x 42) and 16 high, on a vise:
//   outline (K1)        the bin's outer wall, drafted 3 deg with a 2 mm foot fillet flaring out at
//                       its base, and the inner pocket's wall, in one op with nothing picked; the
//                       two through-holes skipped or cut, as asked
//   rough3d cut-out (K3) the same outer wall, closing 3D roughing
//   trace (K2)          the open slot's edges and the sloped chamfer line on the +X+Y corner
//   area picks (K4)     the pocket's floor faces plus its rim loop as one area
//   offset rings (K5)   the shallow dome on the pocket's floor
//   register (K6)       the 12 mm of stock either side in X, for two dowel holes
//   drill extras (K7)   the two 4 mm through-holes (spot, then dwell)
//   global tabs (K8)    the cut-out round the foot
// Stock: a 72 x 60 x 22 block (aluminium or hardwood), held in the vise by its Y sides (the jaws
// take the bottom 3 mm). Frame: the block's low X/Y corner at X0 Y0, its top at Z0. The part's top
// is at Z-1 (1 mm faced off), its bottom at Z-17, 2 mm above the jaws; its centre at X36 Y30.
// Tools (makera-starter): spiral-o-3.175x25 (its 25 mm flute reaches the foot), ball-metal-2x6,
// drill-3.
// Render: openscad -o kiri_set.stl --export-format=binstl --backend=manifold kiri_set.scad

/* [Hidden] */
$fn = 96;
eps = 0.01;
cx = 36; cy = 30;          // the bin's centre
top = -1;                  // its top (1 mm faced off the block)
bottom = -17;              // its bottom
w = 42; corner_r = 4;      // one grid unit, at the top
draft = 3;                 // the outer wall's draft (deg, wider going down)
foot = 2;                  // the foot fillet's radius (flaring out at the base)
pocket_w = 32; pocket_r = 4; pocket_depth = 10; pocket_fillet = 2;
dome_d = 14; dome_h = 1.5;
hole_d = 4; hole_at = [[-9, -9], [9, -9]];
slot_w = 8; slot_depth = 5;  // the open slot through the -Y wall
chamfer = 6;               // the sloped chamfer across the +X+Y top corner

// a rounded rectangle's outline, counter-clockwise, `k` points to a corner (same count for any size)
function rr(sx, sy, r, k = 24) = [
  for (q = [0:3]) let (
    c = [[1, 1], [-1, 1], [-1, -1], [1, -1]][q],
    o = [c[0] * (sx / 2 - r), c[1] * (sy / 2 - r)]
  ) for (i = [0:k]) let (a = 90 * q + 90 * i / k) [o[0] + r * cos(a), o[1] + r * sin(a)]
];

// a solid lofted through rings (each a list of [x, y] with the same count, counter-clockwise, and
// its z), bottom up; faces clockwise seen from outside, as OpenSCAD wants them
module loft(rings) {
  n = len(rings[0][0]);
  m = len(rings);
  pts = [for (r = rings) for (p = r[0]) [p[0], p[1], r[1]]];
  faces = concat(
    [[for (i = [0:n - 1]) i]],
    [[for (i = [n - 1:-1:0]) (m - 1) * n + i]],
    [for (j = [0:m - 2]) for (i = [0:n - 1]) let (a = j * n + i, b = j * n + (i + 1) % n)
      [a, a + n, b + n, b]]
  );
  polyhedron(points = pts, faces = faces, convexity = 4);
}

// how far out the outer wall is at z (beyond the top's outline): the draft, and the foot fillet
function out_at(z) = let (t = z - bottom)
  (top - z) * tan(draft) + (t < foot ? foot - sqrt(foot * foot - (foot - t) * (foot - t)) : 0);
// how far in the pocket's wall is at z (the floor fillet)
function in_at(z) = let (f = top - pocket_depth, t = z - f)
  t < pocket_fillet ? pocket_fillet - sqrt(pocket_fillet * pocket_fillet - (pocket_fillet - t) * (pocket_fillet - t)) : 0;

function steps(a, b, n) = [for (i = [0:n]) a + (b - a) * i / n];

module body() {
  zs = concat(steps(bottom, bottom + foot, 20), [top]);
  translate([cx, cy, 0])
    loft([for (z = zs) let (e = out_at(z)) [rr(w + 2 * e, w + 2 * e, corner_r + e), z]]);
}

module pocket() {
  f = top - pocket_depth;
  zs = concat(steps(f, f + pocket_fillet, 16), [top + 1]);
  translate([cx, cy, 0])
    loft([for (z = zs) let (i = in_at(z)) [rr(pocket_w - 2 * i, pocket_w - 2 * i, max(pocket_r - i, 0.5)), z]]);
}

module dome() {
  R = (dome_d * dome_d / 4 + dome_h * dome_h) / (2 * dome_h);
  f = top - pocket_depth;
  intersection() {
    translate([cx, cy, f + dome_h - R]) sphere(r = R, $fn = 160);
    translate([cx, cy, f - eps]) cylinder(d = dome_d + 1, h = dome_h + 1);
  }
}

difference() {
  body();
  pocket();
  // two through-holes in the pocket's floor
  for (p = hole_at) translate([cx + p[0], cy + p[1], bottom - 1]) cylinder(d = hole_d, h = 20);
  // the open slot: through the -Y wall, from the top down
  translate([cx - slot_w / 2, cy - w, top - slot_depth]) cube([slot_w, w / 2, slot_depth + 1]);
  // the sloped chamfer: a plane across the +X+Y top corner, meeting both walls along sloped lines
  // (x + y + z above the plane through the corner, `chamfer` in along each edge: the simplex
  // between that plane and three far faces)
  let (xc = cx + w / 2, yc = cy + w / 2, S = xc + yc + top - chamfer, F = 20)
    hull() {
      translate([xc + F, yc + F, top + F]) cube(eps);
      translate([xc + F, yc + F, S - xc - yc - 2 * F]) cube(eps);
      translate([xc + F, S - xc - top - 2 * F, top + F]) cube(eps);
      translate([S - yc - top - 2 * F, yc + F, top + F]) cube(eps);
    }
}
dome();
