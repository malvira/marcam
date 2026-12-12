//! Rotary pocket roughing (4-axis simultaneous): a pocket round the bar (an impeller's
//! channels, a recess in a cylinder) cleared level by level in radius, each level as an
//! adaptive (constant-engagement) clearing on the cylinder at that radius, unrolled: X along
//! the bar, the arc round it. The tool stays square to the axis (over it), X and A moving
//! together along each cut; a steady load (the stepover's width), never a full-width slot but
//! where it comes in, down a helix round where it has room.

use crate::dropcutter::DropCutter;
use crate::job::RotaryPocket;
use crate::strategy::adaptive::{clear_level, Grid, Params, Step, SLOT_FEED};
use crate::toolpath::{Builder, Move};

/// What a rotary pocket's planning came to (for its notes).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PocketReport {
    pub levels: usize,
    /// Plunges straight in (no room for a helix).
    pub plunges: usize,
    /// Cells of material the tool could reach but left (crumbs).
    pub left: usize,
    /// The lowest radius it cut at.
    pub floor: f64,
    /// (survey item 51) Passes along the walls.
    pub wall_passes: usize,
}

/// The pocket's levels: from just under the stock's top down to its floor, `step` apart, the
/// floor the last.
fn levels(top: f64, floor: f64, step: f64) -> Vec<f64> {
    let mut out = Vec::new();
    let mut r = top - step;
    // (a top a few microns over whole steps: no level a sliver over the floor)
    while r > floor + super::three_axis::LEVEL_TOL {
        out.push(r);
        r -= step;
    }
    if top > floor + 1e-6 {
        out.push(floor);
    }
    out
}

/// Plan a rotary pocket. `stock_top(x, a)`: the stock's radius there (the bar, or what the
/// operations before left); `safe_r`: the radius the tool crosses at.
pub fn rotary_pocket(
    b: &mut Builder,
    dc: &DropCutter,
    stock_top: &dyn Fn(f64, f64) -> f64,
    safe_r: f64,
    op: &RotaryPocket,
) -> Result<PocketReport, String> {
    let r_tool = dc.cutter().radius();
    let d = 2.0 * r_tool;
    if op.step_down <= 0.0 {
        return Err("a rotary pocket needs a step down above 0".into());
    }
    let (x0, x1) = (
        op.x_range[0].min(op.x_range[1]),
        op.x_range[0].max(op.x_range[1]),
    );
    let (a0, a1) = (
        op.a_range[0].min(op.a_range[1]),
        op.a_range[0].max(op.a_range[1]),
    );
    if x1 - x0 < d || a1 - a0 <= 0.0 {
        return Err("a rotary pocket's range is narrower than its tool".into());
    }
    let a_span = (a1 - a0).min(360.0);
    let full = a_span >= 360.0 - 1e-9;
    // the part (and what to leave) and the stock over a grid in (X, A), sampled once: the range
    // and the tool's reach round it (the stock there is cut too, and counts in the load)
    let cell = (d / 8.0).clamp(0.05, 0.5);
    let m = r_tool + 2.0 * cell;
    let ma = if full {
        0.0
    } else {
        (m / op.min_radius.max(2.0)).to_degrees().min(60.0)
    };
    let (ex0, ex1) = (x0 - m, x1 + m);
    let (ea0, espan) = (a0 - ma, if full { 360.0 } else { a_span + 2.0 * ma });
    let r_max = (0..=8)
        .flat_map(|i| (0..=8).map(move |j| (i, j)))
        .map(|(i, j)| {
            stock_top(
                x0 + (x1 - x0) * i as f64 / 8.0,
                a0 + a_span * j as f64 / 8.0,
            )
        })
        .fold(0.0f64, f64::max)
        .max(op.min_radius + op.step_down);
    let nx = ((ex1 - ex0) / cell).ceil() as usize + 1;
    let na = ((espan.to_radians() * r_max) / cell).ceil().max(8.0) as usize + 1;
    let xa = |i: usize, j: usize| {
        (
            ex0 + (ex1 - ex0) * i as f64 / (nx - 1) as f64,
            ea0 + espan * j as f64 / (na - 1) as f64,
        )
    };
    let mut part = vec![0.0f64; nx * na];
    let mut top = vec![0.0f64; nx * na];
    for j in 0..na {
        if crate::budget::over() {
            return Ok(PocketReport::default());
        }
        for i in 0..nx {
            let (x, a) = xa(i, j);
            part[j * nx + i] =
                (dc.radius_at(x, a, op.min_radius) + op.leave_radial).max(op.min_radius);
            top[j * nx + i] = stock_top(x, a);
        }
    }
    let idx = |x: f64, a: f64| -> usize {
        let i = (((x - ex0) / (ex1 - ex0) * (nx - 1) as f64).round().max(0.0) as usize).min(nx - 1);
        let u = if full {
            (a - ea0).rem_euclid(360.0)
        } else {
            a - ea0
        };
        let j = ((u / espan * (na - 1) as f64).round().max(0.0) as usize).min(na - 1);
        j * nx + i
    };
    let at = |v: &[f64], x: f64, a: f64| -> f64 { v[idx(x, a)] };
    // (the floor: the part's lowest inside the range)
    let mut floor = f64::INFINITY;
    for j in 0..na {
        for i in 0..nx {
            let (x, a) = xa(i, j);
            if x >= x0 - 1e-9 && x <= x1 + 1e-9 && (full || (a >= a0 - 1e-9 && a <= a1 + 1e-9)) {
                floor = floor.min(part[j * nx + i]);
            }
        }
    }
    // (v4.8.8, the survey's seam part: a groove's floor of radius 7 meshed with 180 facets is
    // 6.999 at its lowest, between the facets' corners at 7; a level there takes only the cells
    // the part is under, next to none, and the floor was left a whole step-down high. Before,
    // a level that fell on 7 cut it by chance; a stock not whole steps over it left the floor
    // as high.) The floor's level at its highest within LEVEL_TOL of its lowest: every cell of
    // a faceted floor under it, none cut into
    let floor = {
        let mut top_of = floor;
        for j in 0..na {
            for i in 0..nx {
                let (x, a) = xa(i, j);
                let p = part[j * nx + i];
                if x >= x0 - 1e-9
                    && x <= x1 + 1e-9
                    && (full || (a >= a0 - 1e-9 && a <= a1 + 1e-9))
                    && p <= floor + super::three_axis::LEVEL_TOL
                {
                    top_of = top_of.max(p);
                }
            }
        }
        top_of
    };
    let climb = true;
    let params = Params {
        r: r_tool,
        ae: (op.stepover * d).clamp(0.02 * d, d),
        climb,
        helix: if op.helix { 0.75 * r_tool } else { 0.0 },
    };
    let first = b.moves.len();
    let mut report = PocketReport::default();
    let a_mid = a0 + 0.5 * a_span;
    b.comment("--- rotary pocket (adaptive, 4-axis simultaneous) ---");
    let lv = levels(r_max, floor, op.step_down);
    let mut above = r_max;
    for &r in &lv {
        if crate::budget::over() {
            break;
        }
        // the level unrolled: X across, the arc at this radius along (its middle at A a_mid)
        let s_half = 0.5 * a_span.to_radians() * r + m;
        let h = cell;
        let g = Grid {
            x0: ex0,
            y0: -s_half,
            h,
            nx: ((ex1 - ex0) / h).floor() as usize + 1,
            ny: ((2.0 * s_half) / h).floor() as usize + 1,
        };
        let a_of = |s: f64| a_mid + (s / r).to_degrees();
        let n = g.len();
        let mut allowed = vec![false; n];
        let mut stock = vec![false; n];
        let mut open = vec![false; n];
        for c in 0..n {
            let p = g.point(c);
            let a = a_of(p[1]);
            let t = at(&top, p[0], a);
            // (the grid's edges too: the range's ends, and round the axis the seam, which the
            // clearing does not cross; its helices kept inside)
            let inside = p[0] >= x0 - 1e-9
                && p[0] <= x1 + 1e-9
                && (p[1].abs() <= s_half - m + 1e-9)
                && (!full || p[1].abs() < s_half - m - 0.5 * h);
            allowed[c] = inside && at(&part, p[0], a) <= r + 1e-9;
            stock[c] = t > r + 1e-3;
            // (nothing left above the level before: come in from there)
            open[c] = t <= above + 1e-3;
        }
        if !stock.iter().zip(&allowed).any(|(&s, &a)| s && a) {
            above = r;
            continue;
        }
        let cl = clear_level(g, &allowed, &stock, &mut open, params, None);
        report.levels += 1;
        report.floor = r;
        let _ = cl.plunges;
        report.left += cl.left;
        // (the stock's top under the tool at a point: a way in comes down by rapid to just
        // above it, where the levels before did not reach)
        let top_under = |x: f64, s: f64| -> f64 {
            let mut t: f64 = at(&top, x, a_of(s));
            for k in 0..12 {
                let w = std::f64::consts::TAU * k as f64 / 12.0;
                t = t.max(at(&top, x + r_tool * w.cos(), a_of(s + r_tool * w.sin())));
            }
            t
        };
        report.plunges += emit(b, &cl, &g, r, above, &a_of, &top_under, safe_r, op);
        // (survey item 51) a pass along every wall: the clearing reaches a wall to within a cell
        // of its grid, and where its cells fall against a wall moves with the level's start (on
        // a bar with 5 mm ribs, up to 0.8 mm more or less on a wall)
        if op.walls == "pass" {
            let part_r = |x: f64, a: f64| {
                (dc.radius_at(x, a, op.min_radius) + op.leave_radial).max(op.min_radius)
            };
            // (where the clearing came within a tool's radius: it stops up to a cell or so short
            // of a wall, and its swept cells beside the wall are not always the ones next to it;
            // the cells next to it alone dropped two walls' passes of 24 on the ribbed bar)
            let mut near = vec![false; g.len()];
            for (c, &cut) in cl.cut.iter().enumerate() {
                if cut {
                    g.disc(g.point(c), r_tool, |k| near[k] = true);
                }
            }
            let mut runs = wall_runs(
                &g,
                &allowed,
                &near,
                x0,
                x1,
                &|x, s| at(&part, x, a_of(s)) > r + 1e-9,
                &|x, s| part_r(x, a_of(s)),
                r,
            );
            // in turn, the nearest end next; one that starts within two tools' widths of where
            // the last ended (round a pocket's corner) runs on from it at depth
            let mut at: Option<[f64; 2]> = None;
            while !runs.is_empty() {
                let d =
                    |p: [f64; 2]| at.map_or(0.0, |q: [f64; 2]| (p[0] - q[0]).hypot(p[1] - q[1]));
                let (k, rev) = (0..runs.len())
                    .flat_map(|k| [(k, false), (k, true)])
                    .min_by(|&(k, rk), &(l, rl)| {
                        let e = |k: usize, rv: bool| {
                            if rv {
                                runs[k][runs[k].len() - 1]
                            } else {
                                runs[k][0]
                            }
                        };
                        d(e(k, rk)).total_cmp(&d(e(l, rl)))
                    })
                    .unwrap();
                let mut pts = runs.swap_remove(k);
                if rev {
                    pts.reverse();
                }
                let q = pts[0];
                // (on at depth: the way there all on cells the clearing cut, so the tool's
                // side stays in what it opened)
                let clear = |p: [f64; 2]| {
                    let n = ((d(p) / (0.5 * cell)).ceil() as usize).max(1);
                    let o = at.unwrap_or(p);
                    // (its ends are where the tool touches a wall: their cells may be the wall's)
                    (1..n).all(|k| {
                        let t = k as f64 / n as f64;
                        g.cell([o[0] + (p[0] - o[0]) * t, o[1] + (p[1] - o[1]) * t])
                            .is_some_and(|c| allowed[c] && cl.cut[c])
                    })
                };
                // (each pass marked, those run on to at depth too)
                b.comment("--- along a wall ---");
                if at.is_some() && (d(q) <= 2.0 * cell || (d(q) <= 4.0 * r_tool && clear(q))) {
                    b.cut(q[0], r, a_of(q[1]), op.feed, op.plunge_feed);
                } else {
                    let e = (top_under(q[0], q[1]).max(above) + 0.5).min(safe_r);
                    b.rapid_r(safe_r);
                    b.rapid(Some(q[0]), None, Some(a_of(q[1])));
                    b.rapid_r(e);
                    b.plunge(r, op.plunge_feed);
                    report.wall_passes += 1;
                }
                for q in &pts[1..] {
                    b.cut(q[0], r, a_of(q[1]), op.feed, op.plunge_feed);
                }
                at = Some(pts[pts.len() - 1]);
            }
        }
        // what this level cut, in the (X, A) grid: down to it
        for (c, &cut) in cl.cut.iter().enumerate() {
            if cut {
                let p = g.point(c);
                let a = a_of(p[1]);
                let k = idx(p[0], a);
                top[k] = top[k].min(r);
            }
        }
        above = r;
    }
    b.rapid_r(safe_r);
    keep_out(&mut b.moves, first, dc);
    Ok(report)
}

/// (survey item 51) The passes along a level's walls, in the unrolled grid `g` (X, arc): where a
/// cell the clearing reached (`cut`, `allowed`) has a neighbour the part stands over (`blocked`:
/// the part's grid above the level `r`, as `allowed` was made), the tool's centre where it
/// touches the wall (`part(x, s)`, the part itself, at `r`), found from the first cell on
/// (the part's grid is coarser: the wall may lie a cell or two past where it says). Walls met
/// across the arc give passes along X, walls met along X (the range's ends inside it) passes
/// round; each a run of neighbouring rows (or columns), split where the wall turns more than a
/// cell between them.
#[allow(clippy::too_many_arguments)]
fn wall_runs(
    g: &Grid,
    allowed: &[bool],
    cut: &[bool],
    x0: f64,
    x1: f64,
    blocked: &dyn Fn(f64, f64) -> bool,
    part: &dyn Fn(f64, f64) -> f64,
    r: f64,
) -> Vec<Vec<[f64; 2]>> {
    let h = g.h;
    // from `p` (the tool fits) towards `q`: where it touches (on past `q` a cell at a time, at
    // most three, while it still fits)
    let touch = |p: [f64; 2], q: [f64; 2]| -> [f64; 2] {
        let fits = |t: f64| part(p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t) <= r + 1e-9;
        let mut far = 1.0f64;
        while far < 4.0 && fits(far) {
            far += 1.0;
        }
        if fits(far) {
            return [p[0] + (q[0] - p[0]) * far, p[1] + (q[1] - p[1]) * far];
        }
        let (mut lo, mut hi) = (far - 1.0, far);
        for _ in 0..14 {
            let t = 0.5 * (lo + hi);
            if part(p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t) <= r + 1e-9 {
                lo = t;
            } else {
                hi = t;
            }
        }
        [p[0] + (q[0] - p[0]) * lo, p[1] + (q[1] - p[1]) * lo]
    };
    // a wall between cells c (cut) and its neighbour k (the part above the level, inside the range)
    let wall = |c: usize, k: usize| -> Option<[f64; 2]> {
        if !(allowed[c] && cut[c]) || allowed[k] {
            return None;
        }
        let q = g.point(k);
        if q[0] < x0 - 1e-9 || q[0] > x1 + 1e-9 || !blocked(q[0], q[1]) {
            return None;
        }
        Some(touch(g.point(c), q))
    };
    let mut out = Vec::new();
    // across the arc (each column of X), then along X (each row of arc)
    for along_x in [true, false] {
        let (lines, len) = if along_x { (g.nx, g.ny) } else { (g.ny, g.nx) };
        let cell = |line: usize, k: usize| {
            if along_x {
                k * g.nx + line
            } else {
                line * g.nx + k
            }
        };
        // open runs: (side, the last line, its points)
        let mut open: Vec<(bool, usize, Vec<[f64; 2]>)> = Vec::new();
        for line in 0..lines {
            let mut found: Vec<(bool, [f64; 2])> = Vec::new();
            for k in 0..len.saturating_sub(1) {
                let (c, d) = (cell(line, k), cell(line, k + 1));
                if let Some(p) = wall(c, d) {
                    found.push((true, p));
                }
                if let Some(p) = wall(d, c) {
                    found.push((false, p));
                }
            }
            let mut next = Vec::new();
            for (side, p) in found {
                let along = |q: [f64; 2]| if along_x { q[1] } else { q[0] };
                let k = open.iter().position(|(sd, l, pts)| {
                    *sd == side
                        && *l + 1 == line
                        && (along(p) - along(pts[pts.len() - 1])).abs() < 1.5 * h
                });
                match k {
                    Some(k) => {
                        let (_, _, mut pts) = open.swap_remove(k);
                        pts.push(p);
                        next.push((side, line, pts));
                    }
                    None => next.push((side, line, vec![p])),
                }
            }
            for (_, _, pts) in open.drain(..) {
                if pts.len() > 1 {
                    out.push(pts);
                }
            }
            open = next;
        }
        out.extend(open.into_iter().map(|o| o.2).filter(|p| p.len() > 1));
    }
    out
}

/// The cuts from `first` on kept out of the part: on a grid of cells a pass may have a point a cell
/// into a wall (0.5 mm into a fin, at one point of 75,000), or a straight move cross a corner;
/// there it goes over it, in short moves.
fn keep_out(moves: &mut Vec<Move>, first: usize, dc: &DropCutter) {
    let mut out: Vec<Move> = Vec::with_capacity(moves.len() - first);
    let (mut x, mut r, mut a) = (None::<f64>, None::<f64>, None::<f64>);
    for m in moves.drain(first..) {
        match m {
            Move::Cut {
                x: nx,
                r: nr,
                a: na,
                feed,
                plunge_cap,
            } => {
                if let (Some(px), Some(pr), Some(pa)) = (x, r, a) {
                    let arc = (na - pa).to_radians().abs() * 0.5 * (pr + nr);
                    let n = ((nx - px).hypot(arc) / 0.2).ceil().clamp(1.0, 400.0) as usize;
                    let at = |t: f64| (px + (nx - px) * t, pr + (nr - pr) * t, pa + (na - pa) * t);
                    let need: Vec<f64> = (1..=n)
                        .map(|k| {
                            let (qx, _, qa) = at(k as f64 / n as f64);
                            dc.radius_at(qx, qa, 0.0)
                        })
                        .collect();
                    let into = (1..=n).any(|k| need[k - 1] > at(k as f64 / n as f64).1 + 2e-3);
                    if into {
                        for k in 1..=n {
                            let (qx, qr, qa) = at(k as f64 / n as f64);
                            out.push(Move::Cut {
                                x: qx,
                                r: qr.max(need[k - 1]),
                                a: qa,
                                feed,
                                plunge_cap,
                            });
                        }
                        (x, a) = (Some(nx), Some(na));
                        r = Some(nr.max(need[n - 1]));
                        continue;
                    }
                }
                (x, r, a) = (Some(nx), Some(nr), Some(na));
                out.push(m);
            }
            Move::Plunge { r: nr, feed } => {
                // (down no further than the part under it)
                let low = match (x, a) {
                    (Some(x), Some(a)) => nr.max(dc.radius_at(x, a, 0.0)),
                    _ => nr,
                };
                r = Some(low);
                out.push(Move::Plunge { r: low, feed });
            }
            Move::Rapid {
                x: nx,
                r: nr,
                a: na,
            } => {
                (x, r, a) = (nx.or(x), nr.or(r), na.or(a));
                out.push(m);
            }
            _ => out.push(m),
        }
    }
    moves.extend(out);
}

/// A level's clearing as rotary moves at radius `r` (the points' arc `s` to A by `a_of`).
#[allow(clippy::too_many_arguments)]
fn emit(
    b: &mut Builder,
    cl: &crate::strategy::adaptive::Cleared,
    g: &Grid,
    r: f64,
    above: f64,
    a_of: &dyn Fn(f64) -> f64,
    top_under: &dyn Fn(f64, f64) -> f64,
    safe_r: f64,
    op: &RotaryPocket,
) -> usize {
    let _ = g;
    let mut plunged = 0;
    // (in from just above the level before, or where it never reached, the stock there)
    let entry_at = |q: [f64; 2]| (top_under(q[0], q[1]).max(above) + 0.5).min(safe_r);
    let come_in = |b: &mut Builder, q: [f64; 2]| -> f64 {
        let e = entry_at(q);
        b.rapid_r(safe_r);
        b.rapid(Some(q[0]), None, Some(a_of(q[1])));
        b.rapid_r(e);
        e
    };
    for (si, st) in cl.steps.iter().enumerate() {
        match st {
            Step::Down(q) | Step::Plunge(q) => {
                // (a way in with nothing to cut after it: left out)
                if !matches!(cl.steps.get(si + 1), Some(Step::Cut(_) | Step::Link(_))) {
                    continue;
                }
                let e = come_in(b, *q);
                // (no straight plunge where the cut that follows is long enough: down a ramp
                // along it, out and back, at the ramp angle; the impeller's channels had 69
                // plunges)
                let path = match cl.steps.get(si + 1) {
                    Some(Step::Cut(pts)) if pts.len() >= 2 => Some(pts),
                    _ => None,
                };
                let len: f64 = path.map_or(0.0, |pts| {
                    pts.windows(2)
                        .map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]))
                        .sum()
                });
                let tan = op.ramp_angle.clamp(1.0, 45.0).to_radians().tan();
                match path {
                    Some(pts) if e > r + 0.05 && len * tan > 0.2 * (e - r) => {
                        // out along the cut and back, as often as it takes
                        let mut lp: Vec<[f64; 2]> = pts.clone();
                        lp.extend(pts.iter().rev().skip(1).copied());
                        let (mut z, mut k) = (e, 0usize);
                        let mut at = lp[0];
                        while z > r + 1e-9 {
                            let to = lp[(k + 1) % lp.len()];
                            let seg = (to[0] - at[0]).hypot(to[1] - at[1]);
                            let fall = (seg * tan).min(z - r);
                            z -= fall;
                            b.cut(to[0], z, a_of(to[1]), op.feed * SLOT_FEED, op.plunge_feed);
                            at = to;
                            k = (k + 1) % lp.len();
                            if k == 0 {
                                at = lp[0];
                            }
                        }
                        // back to the cut's start at depth
                        let back: Vec<[f64; 2]> = if k == 0 {
                            Vec::new()
                        } else if k < pts.len() {
                            pts[..k].iter().rev().copied().collect()
                        } else {
                            lp[k..].to_vec()
                        };
                        for q in back {
                            b.cut(q[0], r, a_of(q[1]), op.feed * SLOT_FEED, op.plunge_feed);
                        }
                    }
                    _ => {
                        if matches!(st, Step::Plunge(_)) {
                            plunged += 1;
                        }
                        b.plunge(r, op.plunge_feed)
                    }
                }
            }
            Step::Helix {
                centre,
                radius,
                start,
            } => {
                let n = 36;
                let pt = |k: usize| {
                    let t = start + std::f64::consts::TAU * k as f64 / n as f64;
                    [centre[0] + radius * t.cos(), centre[1] + radius * t.sin()]
                };
                let p0 = pt(0);
                // (from above the stock all round the helix)
                let mut entry = come_in(b, p0);
                for k in 1..n {
                    entry = entry.max(entry_at(pt(k)));
                }
                b.rapid_r(entry);
                // down a turn (or more, gentle) from the entry to the level, then one at depth
                let drop = entry - r;
                let per_turn =
                    (std::f64::consts::TAU * radius * op.ramp_angle.to_radians().tan()).max(0.05);
                let turns = (drop / per_turn).ceil().max(1.0) as usize;
                for k in 1..=turns * n {
                    let q = pt(k % n);
                    let z = entry - drop * k as f64 / (turns * n) as f64;
                    b.cut(q[0], z, a_of(q[1]), op.feed * SLOT_FEED, op.plunge_feed);
                }
                for k in 1..=n {
                    let q = pt(k % n);
                    b.cut(q[0], r, a_of(q[1]), op.feed * SLOT_FEED, op.plunge_feed);
                }
            }
            Step::Cut(pts) => {
                let heavy = cl.heavy.iter().find(|h| h.0 == si).map(|h| &h.1);
                for (i, q) in pts.iter().enumerate() {
                    let k = if i == 0 {
                        1.0
                    } else {
                        heavy.and_then(|h| h.get(i - 1).copied()).unwrap_or(1.0)
                    };
                    b.cut(q[0], r, a_of(q[1]), op.feed * k, op.plunge_feed);
                }
            }
            Step::Link(pts) => {
                for q in pts {
                    b.cut(q[0], r, a_of(q[1]), op.feed, op.plunge_feed);
                }
            }
        }
    }
    plunged
}

#[cfg(test)]
mod tests {
    use super::levels;

    #[test]
    fn a_top_a_hair_over_whole_steps_takes_no_sliver_level() {
        // (the rotary pocket seam test: a top 0.003 over 3 steps of 1 took a fourth level
        // 0.003 under the third, a whole extra pass)
        let l = levels(13.003, 10.0, 1.0);
        assert_eq!(l.len(), 3, "{l:?}");
        assert_eq!(*l.last().unwrap(), 10.0);
        assert!(l.windows(2).all(|w| w[0] - w[1] > 0.5), "{l:?}");
        assert_eq!(levels(13.5, 10.0, 1.0).len(), 4);
    }

    #[test]
    fn whole_steps_take_that_many_levels_the_last_at_the_floor() {
        // exactly 3 steps, 0.003 over (3) and 0.02 over (4): the floor always the last
        assert_eq!(levels(10.0, 7.0, 1.0), vec![9.0, 8.0, 7.0]);
        let l = levels(10.003, 7.0, 1.0);
        assert_eq!((l.len(), *l.last().unwrap()), (3, 7.0), "{l:?}");
        let l = levels(10.02, 7.0, 1.0);
        assert_eq!((l.len(), *l.last().unwrap()), (4, 7.0), "{l:?}");
    }
}
