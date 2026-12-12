//! Rotary wall finishing (4-axis simultaneous): waterlines on the walls that radiate from the
//! axis (an impeller's blade faces), A and X together along their twist. A ball dropped
//! radially only grazes such a wall, touching it at one height a pass (Mar's impeller: 0.1 to
//! 0.5 mm left on every blade face after the rotary finish). Here, at radii `step_down` apart,
//! the tool's tip stays at that radius and runs along each wall where the part rises past it:
//! the edges of the stretches round the axis that are clear at that radius
//! ([`super::rotary_flowline::channels_at`]), both faces of every blade, top down.

use super::facing::{Facing, Pose4, Pt};
use super::rotary_finish::refine;
use super::rotary_flowline::{channels_at, SEARCH_DEG};
use crate::dropcutter::DropCutter;
use crate::job::RotaryWall;
use crate::left3d::Near;
use crate::toolpath::{Builder, Move};

/// Plan the wall waterlines. Returns the lowest tip radius used.
pub fn rotary_wall(
    b: &mut Builder,
    dc: &DropCutter,
    safe_r: f64,
    op: &RotaryWall,
) -> Result<f64, String> {
    if op.step_down <= 0.0 || op.sample_mm <= 0.0 {
        return Err("step_down and sample_mm must be > 0".into());
    }
    let floor = op.min_radius.max(0.0);
    let cl = |x: f64, a: f64| dc.radius_at(x, a, floor) + op.leave_radial;
    let [x0, x1] = [
        op.x_range[0].min(op.x_range[1]),
        op.x_range[0].max(op.x_range[1]),
    ];
    let m = ((x1 - x0) / op.sample_mm).ceil().max(1.0) as usize;
    let xs: Vec<f64> = (0..=m)
        .map(|i| x0 + (x1 - x0) * i as f64 / m as f64)
        .collect();
    // the radii the walls span: the lowest and highest of the part over the range
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for &x in xs.iter().step_by(4) {
        for k in 0..180 {
            let r = cl(x, k as f64 * 2.0);
            lo = lo.min(r);
            hi = hi.max(r);
        }
    }
    // (the part round the axis at each X once, for every level's search: the impeller's
    // 60 levels each searching it again was past the planning budget)
    let na = (360.0 / SEARCH_DEG).round() as usize;
    let rows: Vec<Vec<f64>> = xs
        .iter()
        .map(|&x| (0..na).map(|k| cl(x, k as f64 * SEARCH_DEG)).collect())
        .collect();
    let dxs = (x1 - x0) / m as f64;
    let cached = |x: f64, a: f64| {
        let i = (((x - x0) / dxs.max(1e-12)).round().max(0.0) as usize).min(rows.len() - 1);
        let k = ((a.rem_euclid(360.0) / SEARCH_DEG).round() as usize) % na;
        rows[i][k]
    };
    let first = b.moves.len();
    let tol = op.tolerance.max(1e-4);
    let feeds = (op.feed, op.plunge_feed);
    let mut levels = Vec::new();
    let mut level = hi - 0.5 * op.step_down;
    while level > lo + 0.02 {
        levels.push(level);
        level -= op.step_down;
    }
    let mut any = false;
    for &level in &levels {
        if crate::budget::over() {
            break;
        }
        // (the tip at this radius, or on the part where it is higher: the wall's line is
        // found between samples)
        let zf = |x: f64, a: f64| cl(x, a).max(level);
        let go = |b: &mut Builder, x: f64, a: f64| {
            let p0 = [b.x.unwrap_or(x), b.r.unwrap_or(zf(x, a)), b.a];
            refine(b, &zf, p0, [x, zf(x, a), a], tol, 0, feeds);
        };
        // (Mar: "rotary wall finishing works ok for the lower wall but is terrible for the upper
        // wall": where a blade leans over the channel the drop jumps from the level up onto its
        // edge between two samples round the axis, and the wall's line found between them, by
        // the straight line from one to the other, lay on the jump: the tip went up the blade
        // and down again, a spike at every point of it) where the tip at the wall's line is
        // above the level, the line moved back round towards the channel (`into` it: +1 the
        // way A grows), to where the tip is at the level, the crossing found by halving
        let high = |x: f64, a: f64| cl(x, a) > level + WALL_ABOVE;
        // (and kept off the jump by a little: a line on its very foot rose onto it between)
        let gap = (JUMP_GAP / level.max(0.5)).to_degrees();
        let near =
            |x: f64, a: f64, into: f64| high(x, a) || cl(x, a - into * gap) > level + JUMP_RISE;
        let settle = |x: f64, a: f64, into: f64, most: f64| -> f64 {
            if !near(x, a, into) {
                return a;
            }
            let most = most.min(SETTLE_MOST);
            let mut k = 1;
            let lo = loop {
                let t = (k as f64 * SETTLE_STEP).min(most);
                if !near(x, a + into * t, into) {
                    break t;
                }
                if t >= most {
                    return a;
                }
                k += 1;
            };
            let (mut hi_t, mut lo_t) = (lo - SETTLE_STEP.min(lo), lo);
            for _ in 0..8 {
                let m = 0.5 * (hi_t + lo_t);
                if near(x, a + into * m, into) {
                    hi_t = m;
                } else {
                    lo_t = m;
                }
            }
            a + into * lo_t
        };
        // along a wall from `p` to `q` (both at it): split where the line between rises off the
        // level onto the wall, that point settled back, as far as `depth` goes
        #[allow(clippy::too_many_arguments)]
        fn along_wall(
            b: &mut Builder,
            p: (f64, f64),
            q: (f64, f64),
            into: f64,
            most: f64,
            depth: u32,
            high: &dyn Fn(f64, f64) -> bool,
            settle: &dyn Fn(f64, f64, f64, f64) -> f64,
            go: &dyn Fn(&mut Builder, f64, f64),
        ) {
            // (looked at in the middle and at the quarters: a jump's foot wanders between)
            let at = |t: f64| (p.0 + (q.0 - p.0) * t, p.1 + (q.1 - p.1) * t);
            let up = (depth < WALL_DEPTH)
                .then(|| {
                    [0.5, 0.25, 0.75]
                        .into_iter()
                        .map(at)
                        .find(|m| high(m.0, m.1))
                })
                .flatten();
            if let Some(m) = up {
                let m = (m.0, settle(m.0, m.1, into, most));
                along_wall(b, p, m, into, most, depth + 1, high, settle, go);
                along_wall(b, m, q, into, most, depth + 1, high, settle, go);
            } else {
                go(b, q.0, q.1);
            }
        }
        // (a rise of a few hundredths the refining follows: only a spike is split)
        let spike = |x: f64, a: f64| cl(x, a) > level + WALL_SPIKE;
        let along = |b: &mut Builder, p, q, into, most, depth| {
            along_wall(b, p, q, into, most, depth, &spike, &settle, &go)
        };
        for c in channels_at(&cached, &xs, level) {
            if crate::budget::over() {
                break;
            }
            any = true;
            let n = c.xs.len();
            // down beside the first wall's start, from the safe radius
            b.rapid_r(safe_r);
            let a0 = c.lo[0] + ((b.a - c.lo[0]) / 360.0).round() * 360.0;
            let turn = a0 - c.lo[0];
            let a0 = settle(c.xs[0], a0, 1.0, 0.5 * (c.hi[0] - c.lo[0]));
            b.rapid(Some(c.xs[0]), None, Some(a0));
            b.plunge(zf(c.xs[0], a0), op.plunge_feed);
            // along the one wall (the stretch's start), across at the far end, back along the
            // other (its end)
            let half = |i: usize| 0.5 * (c.hi[i] - c.lo[i]);
            let mut at = (c.xs[0], a0);
            for i in 1..n {
                let q = (c.xs[i], settle(c.xs[i], c.lo[i] + turn, 1.0, half(i)));
                along(b, at, q, 1.0, half(i), 0);
                at = q;
            }
            let (pa, a1) = (
                b.a,
                settle(c.xs[n - 1], c.hi[n - 1] + turn, -1.0, half(n - 1)),
            );
            let steps = ((a1 - pa).abs().ceil() as usize).max(1);
            for s in 1..=steps {
                go(b, c.xs[n - 1], pa + (a1 - pa) * s as f64 / steps as f64);
            }
            at = (c.xs[n - 1], a1);
            for i in (0..n - 1).rev() {
                let q = (c.xs[i], settle(c.xs[i], c.hi[i] + turn, -1.0, half(i)));
                along(b, at, q, -1.0, half(i), 0);
                at = q;
            }
            b.rapid_r(safe_r);
        }
    }
    if !any {
        b.warnings.push(
            "rotary wall finishing: no wall rising from the axis in its X range, nothing to follow"
                .into(),
        );
        return Ok(f64::INFINITY);
    }
    Ok(b.moves[first..]
        .iter()
        .filter_map(|m| match m {
            Move::Cut { r, .. } | Move::Plunge { r, .. } => Some(*r),
            _ => None,
        })
        .fold(f64::INFINITY, f64::min))
}

/// How far above its level (mm) the tip may be at a wall's line before the line is moved back
/// towards the channel.
const WALL_ABOVE: f64 = 0.01;

/// How far above its level (mm) the tip between two points of a wall's line rises before the
/// stretch is split there and that point moved back towards the channel.
const WALL_SPIKE: f64 = 0.05;

/// The step (degrees) round the axis in which a wall's line is moved back towards the channel,
/// before the crossing is found by halving.
const SETTLE_STEP: f64 = 0.5;

/// How far (degrees) a wall's line is moved back at most (a few of the samples round the axis
/// the wall was found between).
const SETTLE_MOST: f64 = 3.0;

/// How far (mm round the axis) a wall's line keeps from a jump of the tip onto a leaning blade,
/// and how high a jump is (mm) over that.
const JUMP_GAP: f64 = 0.02;
const JUMP_RISE: f64 = 0.25;

/// How many times a wall's stretch between two of its points is halved, at most.
const WALL_DEPTH: u32 = 5;

/// A feed move of the upright tool `y` off the axis from `p0` to `p1` (X, tip Z, A), split
/// where the part rises above the straight move (`zf` the tip's lowest height there, on a grid
/// `cell` apart in X and A), as poses; each step turns A at most [`MAX_DA`] degrees (its feed
/// timed along the chord).
#[allow(clippy::too_many_arguments)]
fn offset_refine(
    out: &mut Vec<Move>,
    zf: &dyn Fn(f64, f64) -> f64,
    p0: [f64; 3],
    p1: [f64; 3],
    y: f64,
    tol: f64,
    depth: u32,
    feeds: (f64, f64, f64),
    cell: [f64; 2],
) {
    let at = |t: f64| [0, 1, 2].map(|k| p0[k] + (p1[k] - p0[k]) * t);
    let rises = [0.25, 0.5, 0.75].iter().any(|&t| {
        let p = at(t);
        zf(p[0], p[2]) > p[1] + tol
    });
    // (no finer than a quarter of the grid's cell: `zf` is the highest of the grid round a point
    // between its points, so just off a pass's point, on the grid, it steps up to its neighbour's;
    // split toward that step, the move was halved the 14 times, all along every floor pass in the
    // ten fins' narrow channels: 900,000 moves)
    let coarse = (p1[0] - p0[0]).abs() > 0.25 * cell[0] || (p1[2] - p0[2]).abs() > 0.25 * cell[1];
    if (rises && depth < 14 && coarse) || (p1[2] - p0[2]).abs() > MAX_DA {
        let m = at(0.5);
        // (on the part where it rises, else on the straight move: only cut up for turning)
        let mid = [m[0], if rises { zf(m[0], m[2]) } else { m[1] }, m[2]];
        offset_refine(out, zf, p0, mid, y, tol, depth + 1, feeds, cell);
        offset_refine(out, zf, mid, p1, y, tol, depth + 1, feeds, cell);
        return;
    }
    let f = descent_feed(p0, p1, y, feeds);
    out.push(upright(p1[0], y, p1[1], p1[2], Some(f)));
}

/// The feed of a move of the upright tool `y` off the axis: down steeper than the ramp angle, as
/// the verifier reads the machine's move, no faster than the plunge feed, a tenth under and as
/// the written digits may make it. `feeds`: feed, plunge feed, the ramp angle's tangent.
pub(super) fn descent_feed(p0: [f64; 3], p1: [f64; 3], y: f64, feeds: (f64, f64, f64)) -> f64 {
    let (feed, plunge, ramp_tan) = feeds;
    let dz = p1[1] - p0[1];
    let mut f = feed;
    if dz < 0.0 {
        let radius = 0.5 * (y.hypot(p0[1]) + y.hypot(p1[1]));
        let across = (p1[0] - p0[0]).hypot(radius.max(0.5) * (p1[2] - p0[2]).to_radians());
        if !crate::toolpath::gentle_descent(-dz, across, ramp_tan) {
            let t0 = crate::kinematics::to_part([p0[0], y, p0[1]], p0[2]);
            let t1 = crate::kinematics::to_part([p1[0], y, p1[1]], p1[2]);
            let len = ((t1[0] - t0[0]).powi(2) + (t1[1] - t0[1]).powi(2) + (t1[2] - t0[2]).powi(2))
                .sqrt();
            f = f.min(0.9 * plunge * (len - 0.002).max(1e-4) / (0.001 - dz));
        }
    }
    f
}

/// At the walls' feet, how far in across the floor the offset finish goes (mm), and its
/// passes' distance apart there.
const FLOOR_REACH: f64 = 3.0;
const FLOOR_STEP: f64 = 0.4;
/// The floor at the walls' feet: within this of its lowest at each X (mm).
const FLOOR_WALL: f64 = 0.3;

/// The offset finish's grid round the axis: this many points to [`SEARCH_DEG`].
const FINE: usize = 2;

/// The most A turns in one pose of the offset finish (degrees): the replay and the checks
/// follow the turn from where it starts, and the post times the feed along the chord.
pub(super) const MAX_DA: f64 = 1.0;

/// The tool upright at machine (x, y, z) with the part at A `a`, as a pose in the part frame.
pub(super) fn upright(x: f64, y: f64, z: f64, a: f64, feed: Option<f64>) -> Move {
    Move::Pose {
        tip: crate::kinematics::to_part([x, y, z], a),
        axis: crate::kinematics::to_part([0.0, 0.0, 1.0], a),
        feed,
    }
}

/// [`rotary_wall`] with the tool upright `op.y_offset` off the axis (the faces either side
/// of each wall, the offset to one side, then the other): its shank leans off the radius,
/// clear of a wall leaning over the face it cuts (Mar's impeller: the faces near the hub,
/// which a tool over the axis cannot reach for the blade above). `dc` must reach that far. With
/// `far` (`follow_walls`, a ball: the part, and a drop that reaches `most`), Y varies along the
/// passes: the tool turned about its ball's centre to face the wall ([`super::facing`]), Y up to
/// `most`; with the offset 0, from over the axis.
pub fn rotary_wall_offset(
    b: &mut Builder,
    dc: &DropCutter,
    safe_r: f64,
    op: &RotaryWall,
    far: Option<(&crate::mesh::Mesh, &crate::dropcutter::OffsetDrop)>,
    most: f64,
) -> Result<f64, String> {
    if op.step_down <= 0.0 || op.sample_mm <= 0.0 {
        return Err("step_down and sample_mm must be > 0".into());
    }
    let floor = op.min_radius.max(0.0);
    let [x0, x1] = [
        op.x_range[0].min(op.x_range[1]),
        op.x_range[0].max(op.x_range[1]),
    ];
    let m = ((x1 - x0) / op.sample_mm).ceil().max(1.0) as usize;
    let xs: Vec<f64> = (0..=m)
        .map(|i| x0 + (x1 - x0) * i as f64 / m as f64)
        .collect();
    let tol = op.tolerance.max(1e-4);
    let feeds = (
        op.feed,
        op.plunge_feed,
        op.ramp_angle.clamp(0.0, 89.0).to_radians().tan(),
    );
    let na = (360.0 / SEARCH_DEG).round() as usize;
    let dxs = (x1 - x0) / m as f64;
    let mut out: Vec<Move> = Vec::new();
    let mut lowest = f64::INFINITY;
    let mut any = false;
    // where the machine is: (x, z, a), y
    let mut at: Option<([f64; 3], f64)> = None;
    let ball = match dc.cutter() {
        crate::dropcutter::Cutter::Ball { radius } => Some(radius),
        crate::dropcutter::Cutter::TaperedBall { tip_radius, .. } => Some(tip_radius),
        _ => None,
    };
    let tipf = |x: f64, a: f64, y: f64, fl: f64| match far {
        Some((_, d)) => d.tip(x, a, y, fl),
        None => dc.radius_at_offset(x, a, y, fl),
    };
    let facing = far.zip(ball).map(|((mesh, _), ball)| Facing {
        near: Near::new(
            mesh,
            (0.5 * ball).max(0.2),
            ball + op.leave_radial.max(0.0) + 0.5,
        ),
        ball,
        most,
        tip: &tipf,
        leave: op.leave_radial,
        floor,
        tol,
        sample: op.sample_mm,
        feeds,
        clear: None,
        smooth: op.lean == crate::job::Lean::Smooth,
    });
    // (each face with its own side's offset: + for the face at the stretch's higher A)
    for &(y, sign) in &[(op.y_offset.abs(), 1.0), (-op.y_offset.abs(), -1.0)] {
        // the tip's lowest height at each X and A, the tool this far off
        // (on a grid FINE_DEG apart round the axis at each X sample, once: dropping the
        // offset tool afresh at every point of every pass was past the planning budget on
        // the impeller; between grid points, the highest of those round it)
        let nf = na * FINE;
        // (the whole turn at the search's spacing, for the stretches; the finer points only
        // where a pass goes, as it needs them)
        let rows: Vec<Vec<f64>> = xs
            .iter()
            .map(|&x| {
                (0..na)
                    .map(|k| {
                        dc.radius_at_offset(x, k as f64 * SEARCH_DEG, y, floor) + op.leave_radial
                    })
                    .collect()
            })
            .collect();
        let memo: std::cell::RefCell<std::collections::HashMap<(usize, usize), f64>> =
            Default::default();
        let fine_at = |i: usize, k: usize| -> f64 {
            if k.is_multiple_of(FINE) {
                return rows[i][k / FINE];
            }
            if let Some(&v) = memo.borrow().get(&(i, k)) {
                return v;
            }
            let v = dc.radius_at_offset(xs[i], k as f64 * SEARCH_DEG / FINE as f64, y, floor)
                + op.leave_radial;
            memo.borrow_mut().insert((i, k), v);
            v
        };
        let cached = |x: f64, a: f64| {
            let i = (((x - x0) / dxs.max(1e-12)).round().max(0.0) as usize).min(rows.len() - 1);
            let k = ((a.rem_euclid(360.0) / SEARCH_DEG).round() as usize) % na;
            rows[i][k]
        };
        let cl = |x: f64, a: f64| {
            let fx = ((x - x0) / dxs.max(1e-12)).clamp(0.0, (rows.len() - 1) as f64);
            let fa = a.rem_euclid(360.0) / (SEARCH_DEG / FINE as f64);
            let (i0, i1) = (
                fx.floor() as usize,
                (fx.ceil() as usize).min(rows.len() - 1),
            );
            let (k0, k1) = (fa.floor() as usize % nf, fa.ceil() as usize % nf);
            fine_at(i0, k0)
                .max(fine_at(i0, k1))
                .max(fine_at(i1, k0))
                .max(fine_at(i1, k1))
        };
        let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
        for row in &rows {
            for &r in row {
                lo = lo.min(r);
                hi = hi.max(r);
            }
        }
        // (top down; then the floor itself at the walls' feet, followed as it rises and falls
        // along X (an impeller's hub is a cone): None)
        let mut levels = Vec::new();
        let mut l = hi - 0.5 * op.step_down;
        while l > lo + 0.02 {
            levels.push(Some(l));
            l -= op.step_down;
        }
        levels.push(None);
        let br = dc.cutter().radius();
        let cell = [dxs, SEARCH_DEG / FINE as f64];
        for level in levels {
            if crate::budget::over() {
                break;
            }
            let zf = |x: f64, a: f64| match level {
                Some(l) => cl(x, a).max(l),
                None => cl(x, a),
            };
            // (at the walls' feet, passes in across the floor too, up to 3 mm or halfway: the
            // floor under a wall leaning over it, which nothing over the axis reaches)
            let floor_passes = if level.is_none() {
                (FLOOR_REACH / FLOOR_STEP).ceil() as usize
            } else {
                0
            };
            // (a step on the floor round the axis: at the radius the ball touches it, its
            // centre `y` off and the tip's height plus its radius up, less its radius)
            let dstep_at = |x: f64, a: f64| {
                let touch = (y.hypot(zf(x, a) + br) - br).max(0.5);
                (FLOOR_STEP / touch).to_degrees()
            };
            let chans = match level {
                Some(l) => channels_at(&cached, &xs, l),
                None => super::rotary_flowline::channels(&cached, &xs, FLOOR_WALL, false),
            };
            for c in chans {
                any = true;
                let n = c.xs.len();
                // (the face this offset leans off: its own side of the stretch; the other
                // side's face is the other offset's)
                let edge = |i: usize| if sign > 0.0 { c.hi[i] } else { c.lo[i] };
                let start = edge(0);
                // up, round at the safe height, down beside the wall
                let a0 = match at {
                    Some((p, py)) => {
                        out.push(upright(p[0], py, safe_r, p[2], None));
                        start + ((p[2] - start) / 360.0).round() * 360.0
                    }
                    None => start + ((b.a - start) / 360.0).round() * 360.0,
                };
                let turn = a0 - start;
                // (turned from where the tool touches, dropped exactly: the grid's height is the
                // highest round it, a little off the wall; not turned, as it was)
                // (the room the ball's centre has across the stretch at a point, mm round the
                // axis at the radius it is at: less than the ball's width, the ball spans the
                // channel, touching both walls at once, and turning it faces neither better; it
                // turned to one wall at one point and the other at the next, the A axis swinging
                // some 30 degrees back and forth every 0.06 mm, past the planning budget)
                let spans = |i: usize| {
                    let r = match level {
                        Some(l) => l,
                        None => cached(c.xs[i], 0.5 * (c.hi[i] + c.lo[i])),
                    };
                    (c.hi[i] - c.lo[i]).to_radians() * (r + br) < 2.0 * br
                };
                // (the point posed from: the tip dropped exactly, at the level)
                let exact = |q: [f64; 3]| {
                    let on = dc.radius_at_offset(q[0], q[2], y, floor) + op.leave_radial;
                    let z = match level {
                        Some(l) => on.max(l),
                        None => on,
                    };
                    [q[0], z, q[2]]
                };
                // (a pose not turned: as it was, at the grid's height)
                let kept = |q: [f64; 3], e: [f64; 3], p: Pose4| {
                    if p == [e[0], y, e[1], e[2]] {
                        [q[0], y, q[1], q[2]]
                    } else {
                        p
                    }
                };
                let face = |q: [f64; 3], i: usize| {
                    let base = [q[0], y, q[1], q[2]];
                    let Some(f) = &facing else { return base };
                    if spans(i) {
                        return base;
                    }
                    let e = exact(q);
                    kept(q, e, f.pose(y, e))
                };
                let z0 = zf(c.xs[0], a0);
                let p0 = [c.xs[0], z0, a0];
                let s4 = face(p0, 0);
                out.push(upright(s4[0], s4[1], safe_r, s4[3], None));
                out.push(upright(s4[0], s4[1], s4[2] + 0.5, s4[3], None));
                out.push(upright(s4[0], s4[1], s4[2], s4[3], Some(op.plunge_feed)));
                let mut p: Pt = (p0, s4);
                // inward across the floor: from the higher edge down, from the lower up
                let inward = if sign > 0.0 { -1.0 } else { 1.0 };
                for k in 0..=floor_passes {
                    // (none once the one before met the middle all along: in a channel narrower
                    // than its reach each went down the middle again, seven times the same)
                    if k > 0
                        && (0..n).all(|i| {
                            (k - 1) as f64 * dstep_at(c.xs[i], edge(i)) >= 0.5 * (c.hi[i] - c.lo[i])
                        })
                    {
                        break;
                    }
                    let pass_a = |i: usize| {
                        let half = 0.5 * (c.hi[i] - c.lo[i]);
                        let d = dstep_at(c.xs[i], edge(i));
                        edge(i) + inward * (k as f64 * d).min(half) + turn
                    };
                    let idx: Vec<usize> = if k % 2 == 0 {
                        (0..n).collect()
                    } else {
                        (0..n).rev().collect()
                    };
                    // (with the smooth lean, the pass's points posed together)
                    let smooth: Option<Vec<Pose4>> = match &facing {
                        Some(f) if f.smooth => {
                            let qs: Vec<[f64; 3]> = idx
                                .iter()
                                .map(|&i| {
                                    let a = pass_a(i);
                                    [c.xs[i], zf(c.xs[i], a), a]
                                })
                                .collect();
                            let es: Vec<[f64; 3]> = qs.iter().map(|&q| exact(q)).collect();
                            let free: Vec<bool> = idx.iter().map(|&i| !spans(i)).collect();
                            let (ps, _) = f.poses(&|_| y, &es, &free);
                            Some(
                                (0..qs.len())
                                    .map(|j| {
                                        if free[j] {
                                            kept(qs[j], es[j], ps[j])
                                        } else {
                                            [qs[j][0], y, qs[j][1], qs[j][2]]
                                        }
                                    })
                                    .collect(),
                            )
                        }
                        _ => None,
                    };
                    for (j, &i) in idx.iter().enumerate() {
                        if k == 0 && j == 0 {
                            continue;
                        }
                        let a = pass_a(i);
                        let q = [c.xs[i], zf(c.xs[i], a), a];
                        let q4 = match &smooth {
                            Some(ps) => ps[j],
                            None => face(q, i),
                        };
                        let same = |o: &mut Vec<Move>, p: [f64; 3], q: [f64; 3]| {
                            offset_refine(o, &zf, p, q, y, tol, 0, feeds, cell)
                        };
                        match &facing {
                            Some(f) => {
                                // (posed as the pass's points are, from the tip dropped exactly:
                                // posed from the grid's height, up to its highest round, it was
                                // posed off another face, turned some 30 degrees less than the
                                // points either side, and each move swung there and back a
                                // degree at a time: 27,000 moves a level on the four fins)
                                let between = |p: Pt, q: Pt, t: f64| {
                                    let m = [0, 1, 2].map(|k| p.0[k] + (q.0[k] - p.0[k]) * t);
                                    let m = [m[0], zf(m[0], m[2]), m[2]];
                                    if !f.smooth || spans(i) {
                                        return (m, face(m, i));
                                    }
                                    let e = exact(m);
                                    (m, kept(m, e, f.lean_between(y, e, p.1, q.1, t)))
                                };
                                f.follow(&mut out, p, (q, q4), &|_| y, &between, &same, 0)
                            }
                            None => same(&mut out, p.0, q),
                        }
                        // (its tip's distance from the axis, for the flutes' reach)
                        lowest = lowest.min(q4[1].hypot(q4[2]));
                        p = (q, q4);
                    }
                }
                let p = p.1;
                out.push(upright(p[0], p[1], safe_r, p[3], None));
                at = Some(([p[0], p[2], p[3]], p[1]));
            }
        }
    }
    if !any {
        b.warnings.push(
            "rotary wall finishing: no wall rising from the axis in its X range, nothing to follow"
                .into(),
        );
        return Ok(f64::INFINITY);
    }
    // back over the axis at the safe height
    if let Some((p, _)) = at {
        out.push(upright(p[0], 0.0, safe_r, p[2], None));
        b.moves.extend(out);
        b.rapid(Some(p[0]), Some(safe_r), Some(p[2]));
    }
    Ok(lowest)
}
