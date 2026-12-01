// Ball nose surface finish test bar for marcam's 4th axis: ballnose_plate_2x2 wrapped round a bar.
// From the free end: a collar, a groove with half domes standing on its floor all round, a land,
// and a band with the same number of dishes (hemispherical bowls) cut into it, and a collar.
// A notch across the front collar lies over dome 1 (A0); dome 2 comes up at A90 and so on.
// Every dome and dish is one cell of a finish test: rotary adaptive finishing with the cell's own
// X range and A range, finish and feed (dome_bar.marcam.toml beside this file).
//
// All units mm. The bar's axis is X, its free end at X0, the part on X- (marcam's rotary setup).

/* [Bar] */
bar_d        = 25.4;   // the stock's diameter (1 in): the collars are left as it comes
collar_f     = 6;      // front collar
collar_b     = 4;      // back collar
land         = 4;      // between the groove and the dishes

/* [Domes and dishes] */
dome_d       = 8;      // half dome and dish diameter
around       = 4;      // of each, round the bar
depth_offset = 0.7;    // dome tops and dish rims below the bar's surface
margin       = 5;      // along X, from a dome's edge to the groove's wall
dish_margin  = 3;      // along X, from a dish's edge to the band's end
fillet_r     = 1.5875; // fillets at the dome feet, rounding of the dish rims: the ball's radius (3.175 ball); 0 = sharp

/* [Orientation mark] */
mark_w       = 3;      // width of the notch (0 = none)
mark_depth   = 1;

/* [Resolution] */
facets       = 96;     // round a dome
$fn          = 240;    // round the bar

// ---- derived sizes ----
R       = dome_d / 2;
bar_r   = bar_d / 2;
rim_r   = bar_r - depth_offset;        // where the dishes' rims and the domes' tops are
floor_r = rim_r - R;                   // the groove's floor, under the domes
f       = max(fillet_r, 0);
groove  = dome_d + 2 * margin;
band    = dome_d + 2 * dish_margin;
len     = collar_f + groove + land + band + collar_b;
dome_x  = -collar_f - groove / 2;
dish_x  = -collar_f - groove - land - band / 2;

// ---- the rolling ball of the fillets: its centre, so far from the dome's and from the bar's axis,
// in each direction round the dome (the dome's centre at [0, 0, r], the bar's axis along X) ----
// s = 1: outside both (a dome's foot); s = -1: outside the sphere, inside the bar (a dish's rim)
function gap(d, a, r, s) = d * d + pow(zc(d, a, r, s) - r, 2) - pow(R + f, 2);
function zc(d, a, r, s) = sqrt(pow(r + s * f, 2) - pow(d * sin(a), 2));
function solve(a, r, s, lo = 0.5 * R, hi = 1.6 * (R + f), n = 40) =
    n == 0 ? (lo + hi) / 2
    : gap((lo + hi) / 2, a, r, s) > 0 ? solve(a, r, s, lo, (lo + hi) / 2, n - 1)
                                      : solve(a, r, s, (lo + hi) / 2, hi, n - 1);
function centre(a, r, s) = let (d = solve(a, r, s)) [d * cos(a), d * sin(a), zc(d, a, r, s)];
function unit(v) = v / norm(v);
// from its centre to the sphere and to the bar's cylinder
function to_sphere(c, r) = unit([0, 0, r] - c);
function to_bar(c, s) = -s * unit([0, c[1], c[2]]);
function between(u, v, t) = let (w = acos(min(1, max(-1, u * v))))
    (sin((1 - t) * w) * u + sin(t * w) * v) / sin(w);

foot = centre(0, floor_r, 1)[0];   // along X, where the fillet meets the floor
side = centre(90, floor_r, 1);     // round the bar
assert(f == 0 || 2 * asin(side[1] / (floor_r + f)) < 360 / around, "the domes' fillets meet: fewer round the bar, or a smaller dome");
assert(foot < R + margin, "fillet in the groove's wall: more margin");
echo(str("Bar dia ", bar_d, " x ", len, " | floor dia ", 2 * floor_r, " | dome tops and rims dia ", 2 * rim_r,
         " | domes at X", dome_x, ", dishes at X", dish_x, " | a cell every ", 360 / around, " deg, dome 1 under the notch"));

arc = 16;
// the ring of the fillet: its arc in each direction (a hair past both ends) closed over a point
// well inside the body it joins (or, at a rim, in the air)
module ring(r, s) {
    dirs = [for (i = [0 : facets - 1]) 360 * i / facets];
    n = arc + 2;
    pts = [for (a = dirs) let (c = centre(a, r, s), u = to_sphere(c, r), v = to_bar(c, s))
        each concat(
            [for (k = [0 : arc]) c + (f + (k == 0 || k == arc ? 0.004 : 0)) * between(u, v, k / arc)],
            // (past where the two surfaces would meet)
            [let (w = acos(u * v)) c + 1.7 * f / cos(w / 2) * unit(u + v)])];
    m = len(dirs);
    quads = [for (i = [0 : m - 1], k = [0 : n - 1])
        let (j = (i + 1) % m, l = (k + 1) % n)
        each [[i * n + k, j * n + k, j * n + l], [i * n + k, j * n + l, i * n + l]]];
    polyhedron(points = pts, faces = s > 0 ? quads : [for (t = quads) [t[0], t[2], t[1]]], convexity = 6);
}

module rod(r, x0, x1) { translate([x0, 0, 0]) rotate([0, 90, 0]) cylinder(r = r, h = x1 - x0); }
// (its poles up and down: a facet's edge at the top)
module ball(r) { translate([0, 0, r]) sphere(r = R, $fn = facets); }
module each_of(x) { for (k = [0 : around - 1]) translate([x, 0, 0]) rotate([-360 * k / around, 0, 0]) children(); }

difference() {
    union() {
        rod(bar_r, -collar_f, 0);
        rod(floor_r, -collar_f - groove - 1, -collar_f + 1);
        rod(bar_r, -collar_f - groove - land, -collar_f - groove);
        rod(rim_r, -collar_f - groove - land - band - 1, -collar_f - groove - land + 1);
        rod(bar_r, -len, -len + collar_b);
        each_of(dome_x) { ball(floor_r); if (f > 0) ring(floor_r, 1); }
    }
    each_of(dish_x) { ball(rim_r); if (f > 0) ring(rim_r, -1); }
    if (mark_w > 0)
        translate([-collar_f - 1, -mark_w / 2, bar_r - mark_depth]) cube([collar_f + 2, mark_w, mark_depth + 1]);
}
