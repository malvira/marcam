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
    /// Laps round the walls (one a level for each stretch of wall).
    pub laps: usize,
}

/// (a straight move between two crossings a cell apart may cut across a corner standing
/// in, a fin's: where its middle is not a place to stand, the middle moved in, to the left,
/// the tool's side, until it is, and the halves looked at again)
fn refine(
    p: [f64; 2],
    q: [f64; 2],
    depth: u32,
    h: f64,
    stand: &dyn Fn([f64; 2]) -> bool,
    out: &mut Vec<[f64; 2]>,
) {
    let m = [0.5 * (p[0] + q[0]), 0.5 * (p[1] + q[1])];
    let (dx, dy) = (q[0] - p[0], q[1] - p[1]);
    let len = dx.hypot(dy);
    let lerp = |t: f64| [p[0] + dx * t, p[1] + dy * t];
    if depth == 0 || len < 0.02 || [0.5, 0.25, 0.75].iter().all(|&t| stand(lerp(t))) {
        out.push(q);
        return;
    }
    let nrm = [-dy / len, dx / len];
    let (mut lo, mut hi) = (0.0, 0.0);
    for k in 1..=4 {
        let t = h * k as f64 / 4.0;
        if stand([m[0] + nrm[0] * t, m[1] + nrm[1] * t]) {
            hi = t;
            break;
        }
        lo = t;
    }
    if hi == 0.0 {
        out.push(q);
        return;
    }
    for _ in 0..8 {
        let t = 0.5 * (lo + hi);
        if stand([m[0] + nrm[0] * t, m[1] + nrm[1] * t]) {
            hi = t;
        } else {
            lo = t;
        }
    }
    let m = [m[0] + nrm[0] * hi, m[1] + nrm[1] * hi];
    refine(p, m, depth - 1, h, stand, out);
    refine(m, q, depth - 1, h, stand, out);
}

/// A closed lap (its first point again at its end) moved `by` to its left, the tool's side, at
/// each point whose edge is not the range's end (a point `h` / 2 out from it in the range).
/// A point so moved that is not clear of the part (a lap turning short round a fin's tip, where
/// its two neighbours give no side) stays where it was; then the moves between looked at again
/// (see [`refine`]).
fn leave_off(
    lp: &[[f64; 2]],
    by: f64,
    h: f64,
    ok_in: &dyn Fn([f64; 2]) -> bool,
    clear: &dyn Fn([f64; 2]) -> bool,
) -> Vec<[f64; 2]> {
    let n = lp.len();
    let closed = n > 2 && lp[0] == lp[n - 1];
    let m = if closed { n - 1 } else { n };
    let mut out: Vec<[f64; 2]> = (0..m)
        .map(|k| {
            let prev = if k > 0 {
                lp[k - 1]
            } else if closed {
                lp[m - 1]
            } else {
                lp[k]
            };
            let next = if k + 1 < m {
                lp[k + 1]
            } else if closed {
                lp[0]
            } else {
                lp[k]
            };
            let (dx, dy) = (next[0] - prev[0], next[1] - prev[1]);
            let len = dx.hypot(dy);
            if len < 1e-12 {
                return lp[k];
            }
            let nrm = [-dy / len, dx / len];
            let q = lp[k];
            if !ok_in([q[0] - nrm[0] * 0.5 * h, q[1] - nrm[1] * 0.5 * h]) {
                return q;
            }
            let moved = [q[0] + nrm[0] * by, q[1] + nrm[1] * by];
            if clear(moved) {
                moved
            } else {
                q
            }
        })
        .collect();
    if closed {
        out.push(out[0]);
    }
    let mut fine = vec![out[0]];
    for w in out.windows(2) {
        refine(w[0], w[1], 4, h, clear, &mut fine);
    }
    fine
}

/// The walls' laps at one level: round the edge of `allowed` (where the tool may stand) on the
/// level's grid, each crossing of a grid edge placed where `stand` says (to a micron), with the
/// tool's place on the left (climb, as the clearing); only those within the tool's radius of
/// `stock` (there is something to cut).
fn wall_laps(
    g: &Grid,
    allowed: &[bool],
    stock: &[bool],
    r_tool: f64,
    stand: &dyn Fn([f64; 2]) -> bool,
) -> Vec<Vec<[f64; 2]>> {
    let field = crate::offset::DistanceField {
        x0: g.x0,
        y0: g.y0,
        h: g.h,
        nx: g.nx,
        ny: g.ny,
        d: allowed
            .iter()
            .map(|&a| if a { 1.0 } else { -1.0 })
            .collect(),
    };
    let loops = field.loops_at(0.0, &|p, q, a, _| {
        // (from the end the tool may stand at towards the other; the grid's cells are the
        // part sampled a cell apart, so the edge may be up to a cell or two past either end:
        // stepped to first, along the grid's edge)
        let (mut i, mut o) = if a > 0.0 { (p, q) } else { (q, p) };
        let grid_in = i;
        let dv = [o[0] - i[0], o[1] - i[1]];
        for _ in 0..3 {
            if !stand(o) {
                break;
            }
            i = o;
            o = [o[0] + dv[0], o[1] + dv[1]];
        }
        for _ in 0..3 {
            if stand(i) {
                break;
            }
            o = i;
            i = [i[0] - dv[0], i[1] - dv[1]];
        }
        // (no edge found: the grid's own end the tool may stand at, inside the range)
        if !stand(i) || stand(o) {
            return grid_in;
        }
        for _ in 0..9 {
            let m = [0.5 * (i[0] + o[0]), 0.5 * (i[1] + o[1])];
            if stand(m) {
                i = m;
            } else {
                o = m;
            }
        }
        i
    });
    let k = (r_tool / g.h).ceil() as i64 + 1;
    let near_stock = |q: [f64; 2]| -> bool {
        let (ci, cj) = (
            ((q[0] - g.x0) / g.h).round() as i64,
            ((q[1] - g.y0) / g.h).round() as i64,
        );
        for dj in -k..=k {
            for di in -k..=k {
                let (i, j) = (ci + di, cj + dj);
                if i >= 0
                    && j >= 0
                    && (i as usize) < g.nx
                    && (j as usize) < g.ny
                    && stock[j as usize * g.nx + i as usize]
                    && ((di * di + dj * dj) as f64).sqrt() * g.h <= r_tool + g.h
                {
                    return true;
                }
            }
        }
        false
    };
    loops
        .into_iter()
        .map(|l| {
            let mut fine = vec![l[0]];
            for w in l.windows(2) {
                refine(w[0], w[1], 4, g.h, stand, &mut fine);
            }
            fine
        })
        .map(|l| crate::offset::simplify(&l, super::three_axis::POCKET_LOOP_TOL))
        .filter(|l| l.len() >= 3 && l.iter().any(|&q| near_stock(q)))
        .collect()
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

/// What makes a rotary pocket impossible whatever the stock: said before the stock is worked out
/// (its rest stock replays every cut before it, minutes after a long finish: fuzz seed 19 spent
/// them on a pocket refused for its range).
pub fn check(r_tool: f64, op: &RotaryPocket) -> Result<(), String> {
    if op.step_down <= 0.0 {
        return Err("a rotary pocket needs a step down above 0".into());
    }
    let [x0, x1] = [
        op.x_range[0].min(op.x_range[1]),
        op.x_range[0].max(op.x_range[1]),
    ];
    let [a0, a1] = [
        op.a_range[0].min(op.a_range[1]),
        op.a_range[0].max(op.a_range[1]),
    ];
    if x1 - x0 < 2.0 * r_tool || a1 - a0 <= 0.0 {
        return Err("a rotary pocket's range is narrower than its tool".into());
    }
    Ok(())
}

/// Plan a rotary pocket. `stock_top(x, a)`: the stock's radius there (the bar, or what the
/// operations before left); `safe_r`: the radius the tool crosses at. `picked`: the tool's
/// drop-cutter on the picked faces alone; only where it comes down on them is cleared (the
/// picks' pocket), None: the whole range.
pub fn rotary_pocket(
    b: &mut Builder,
    dc: &DropCutter,
    picked: Option<&DropCutter>,
    stock_top: &dyn Fn(f64, f64) -> f64,
    safe_r: f64,
    op: &RotaryPocket,
) -> Result<PocketReport, String> {
    let r_tool = dc.cutter().radius();
    let d = 2.0 * r_tool;
    check(r_tool, op)?;
    let (x0, x1) = (
        op.x_range[0].min(op.x_range[1]),
        op.x_range[0].max(op.x_range[1]),
    );
    let (a0, a1) = (
        op.a_range[0].min(op.a_range[1]),
        op.a_range[0].max(op.a_range[1]),
    );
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
    // (where the tool comes down on the picks: their pocket)
    let mut ours = vec![true; nx * na];
    for j in 0..na {
        if crate::budget::over() {
            return Ok(PocketReport::default());
        }
        for i in 0..nx {
            let (x, a) = xa(i, j);
            part[j * nx + i] =
                (dc.radius_at(x, a, op.min_radius) + op.leave_radial).max(op.min_radius);
            top[j * nx + i] = stock_top(x, a);
            if let Some(p) = picked {
                ours[j * nx + i] = p.radius_at(x, a, -1.0) > -1.0 + 1e-9;
            }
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
            if x >= x0 - 1e-9
                && x <= x1 + 1e-9
                && (full || (a >= a0 - 1e-9 && a <= a1 + 1e-9))
                && ours[j * nx + i]
            {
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
                    && ours[j * nx + i]
                    && p <= floor + super::three_axis::LEVEL_TOL
                {
                    top_of = top_of.max(p);
                }
            }
        }
        top_of
    };
    if !floor.is_finite() {
        b.warnings.push(
            "rotary pocket: the tool comes down on none of the picked faces in its range, nothing cut"
                .into(),
        );
        return Ok(PocketReport::default());
    }
    let climb = true;
    let params = Params {
        r: r_tool,
        ae: (op.stepover * d).clamp(0.02 * d, d),
        climb,
        helix: if op.helix { 0.75 * r_tool } else { 0.0 },
        trochoidal: false,
    };
    let first = b.moves.len();
    let mut report = PocketReport::default();
    // (survey item 17) the seam, a full turn's join, where the part stands highest: half a turn
    // from the middle of the unrolled level
    let a_mid = if full && op.seam == "part" {
        let ins: Vec<usize> = (0..nx)
            .filter(|&i| {
                let x = xa(i, 0).0;
                x >= x0 - 1e-9 && x <= x1 + 1e-9
            })
            .collect();
        // each angle's part, its lowest over the cells a tool's width round it
        let w = ((r_tool / (espan.to_radians() * r_max) * (na - 1) as f64).ceil() as usize).max(1);
        let col = |j: usize| -> f64 { ins.iter().map(|&i| part[j * nx + i]).sum::<f64>() };
        let sums: Vec<f64> = (0..na - 1).map(col).collect();
        let n = sums.len();
        // (a rib narrower than the tool: every window then has the same lowest, the pockets'
        // floor beside it; the ties go to the rib's middle, the most part over three tools'
        // widths round it, so the band the seam leaves sits on the rib, not on a pocket's side)
        let score = |j: usize| {
            let low = (0..=2 * w)
                .map(|k| sums[(j + n + k - w) % n])
                .fold(f64::INFINITY, f64::min);
            let wide: f64 = (0..=6 * w).map(|k| sums[(j + 2 * n + k - 3 * w) % n]).sum();
            (low, wide)
        };
        let best = (0..n)
            .max_by(|&p, &q| {
                let (sp, sq) = (score(p), score(q));
                sp.0.total_cmp(&sq.0).then(sp.1.total_cmp(&sq.1))
            })
            .unwrap_or(0);
        xa(0, best).1 + 180.0
    } else {
        a0 + 0.5 * a_span
    };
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
            allowed[c] = inside && at(&part, p[0], a) <= r + 1e-9 && ours[idx(p[0], a)];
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
        // (the survey's seam groove: the clearing keeps a cell off where the tool may stand,
        // and the grid rounds it a cell more, so 0.4 to 0.5 mm of each wall was left whole, the
        // full depth of the groove) then once round the walls, on where the tool may stand
        let ok_in = |q: [f64; 2]| -> bool {
            q[0] >= x0 - 1e-9
                && q[0] <= x1 + 1e-9
                && q[1].abs() <= s_half - m + 1e-9
                && (!full || q[1].abs() < s_half - m - 0.5 * h)
        };
        // (in the range, and the tip at the level no lower than the part with what is to be
        // left over it)
        let clear = |q: [f64; 2]| -> bool {
            ok_in(q)
                && (dc.radius_at(q[0], a_of(q[1]), op.min_radius) + op.leave_radial)
                    .max(op.min_radius)
                    <= r + 1e-9
        };
        let mut laps = wall_laps(&g, &allowed, &stock, r_tool, &clear);
        // (the walls' stock to leave: each point moved in by it, to the tool's side, where the
        // edge there is the part's, not the range's end)
        if op.leave_radial > 0.0 {
            for lp in &mut laps {
                *lp = leave_off(lp, op.leave_radial, h, &ok_in, &clear);
            }
        }
        // (in from above the stock round each lap's start: worked out before the level's cut)
        let entries: Vec<f64> = laps
            .iter()
            .map(|lp| (top_under(lp[0][0], lp[0][1]).max(above) + 0.5).min(safe_r))
            .collect();
        // what this level cut, in the (X, A) grid: down to it
        for (c, &cut) in cl.cut.iter().enumerate() {
            if cut {
                let p = g.point(c);
                let a = a_of(p[1]);
                let k = idx(p[0], a);
                top[k] = top[k].min(r);
            }
        }
        for (lp, &e) in laps.iter().zip(&entries) {
            if crate::budget::over() {
                break;
            }
            let q = lp[0];
            b.rapid_r(safe_r);
            b.rapid(Some(q[0]), None, Some(a_of(q[1])));
            b.rapid_r(e);
            b.plunge(r, op.plunge_feed);
            for q in lp.iter().skip(1) {
                b.cut(q[0], r, a_of(q[1]), op.feed, op.plunge_feed);
            }
            // (what it cut: down to the level, for the ways in below)
            let k = ((r_tool - cell).max(0.0) / cell).floor() as i64;
            for q in lp {
                for di in -k..=k {
                    for dj in -k..=k {
                        let (dx, ds) = (di as f64 * cell, dj as f64 * cell);
                        if dx.hypot(ds) <= r_tool - cell {
                            let c = idx(q[0] + dx, a_of(q[1] + ds));
                            top[c] = top[c].min(r);
                        }
                    }
                }
            }
        }
        report.laps += laps.len();
        above = r;
    }
    b.rapid_r(safe_r);
    keep_out(&mut b.moves, first, dc);
    Ok(report)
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
                        // (op_impeller's links over a blade's root: lifted at points 0.2 mm
                        // apart, the straight moves between them were 0.02 mm into the ridge)
                        // over it at points 0.05 mm apart, each as high as the part under it
                        // and under its neighbours
                        let n = (n * 4).min(1600);
                        let need: Vec<f64> = (0..=n)
                            .map(|k| {
                                let (qx, _, qa) = at(k as f64 / n as f64);
                                dc.radius_at(qx, qa, 0.0)
                            })
                            .collect();
                        let over = |k: usize| {
                            need[k.saturating_sub(1)]
                                .max(need[k])
                                .max(need[(k + 1).min(n)])
                        };
                        for k in 1..=n {
                            let (qx, qr, qa) = at(k as f64 / n as f64);
                            out.push(Move::Cut {
                                x: qx,
                                r: qr.max(over(k)),
                                a: qa,
                                feed,
                                plunge_cap,
                            });
                        }
                        (x, a) = (Some(nx), Some(na));
                        r = Some(nr.max(over(n)));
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
