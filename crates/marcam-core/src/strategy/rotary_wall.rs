//! Rotary wall finishing (4-axis simultaneous): waterlines on the walls that radiate from the
//! axis (an impeller's blade faces), A and X together along their twist. A ball dropped
//! radially only grazes such a wall, touching it at one height a pass (Mar's impeller: 0.1 to
//! 0.5 mm left on every blade face after the rotary finish). Here, at radii `step_down` apart,
//! the tool's tip stays at that radius and runs along each wall where the part rises past it:
//! the edges of the stretches round the axis that are clear at that radius
//! ([`super::rotary_flowline::channels_at`]), both faces of every blade, top down.

use super::facing::{Facing, Pose4, Pt};
use super::rotary_finish::{boundary, on_faces_only, refine, Chord};
use super::rotary_flowline::{channels_at, SideClear, SEARCH_DEG};
use crate::det::Det;
use crate::dropcutter::DropCutter;
use crate::job::RotaryWall;
use crate::left3d::Near;
use crate::toolpath::{Builder, Move};

/// The ball's radius at the tip, for [`SideClear`]: a ball's own radius, a tapered ball's tip
/// radius, not its shank's. A flat, a bull nose or a cone has no ball to model and its side is
/// not checked (as the flowline's): the picks themselves and `marcam check-picks` hold it.
fn tip_ball(c: &crate::dropcutter::Cutter) -> Option<f64> {
    match *c {
        crate::dropcutter::Cutter::Ball { radius } => Some(radius),
        crate::dropcutter::Cutter::TaperedBall { tip_radius, .. } => Some(tip_radius),
        _ => None,
    }
}

/// The spacing along X (mm) of the grid the walls are found on: the operation's sample, but
/// never finer than its tolerance (a column closer than the path may stray finds nothing a
/// neighbour has not; a 0.001 mm sample with a 0.005 tolerance dropped the tool 6 million
/// times a side, 35 s, for 8,600 columns where 1,700 serve).
pub(crate) fn x_sample(op: &RotaryWall) -> f64 {
    op.sample_mm.max(op.tolerance.max(1e-4))
}

/// Say a sample finer than the tolerance was planned at the tolerance.
fn say_sample(b: &mut Builder, op: &RotaryWall) {
    if x_sample(op) > op.sample_mm {
        b.warnings.push(format!(
            "rotary wall finishing: a sample of {} mm is finer than the tolerance; the points are {} mm apart at least",
            op.sample_mm,
            x_sample(op)
        ));
    }
}

/// Plan the wall waterlines. Returns the lowest tip radius used. `sel`: the picked faces, the
/// rest of the part beside them, and the beside-mesh to keep the ball's side clear of
/// ([`crate::faces_and_beside`]): only the walls of the picks, where the tool rests on them alone
/// ([`on_faces_only`]) and the ball's side stays [`SideClear`] of the part's other faces beside
/// them, at the tip the move goes to; None: every wall in the X range.
pub fn rotary_wall(
    b: &mut Builder,
    dc: &DropCutter,
    sel: Option<(
        &DropCutter,
        &DropCutter,
        &super::rotary_flowline::Beside<'_>,
    )>,
    safe_r: f64,
    op: &RotaryWall,
) -> Result<f64, String> {
    if op.step_down <= 0.0 || op.sample_mm <= 0.0 {
        return Err("step_down and sample_mm must be > 0".into());
    }
    say_sample(b, op);
    let floor = op.min_radius.max(0.0);
    let cl = |x: f64, a: f64| dc.radius_at(x, a, floor) + op.leave_radial;
    let [x0, x1] = [
        op.x_range[0].min(op.x_range[1]),
        op.x_range[0].max(op.x_range[1]),
    ];
    let m = ((x1 - x0) / x_sample(op)).ceil().max(1.0) as usize;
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
    let start = (b.x, b.r, b.a);
    let tol = op.tolerance.max(1e-4);
    let feeds = (op.feed, op.plunge_feed);
    let mut levels = Vec::new();
    let mut level = hi - 0.5 * op.step_down;
    while level > lo + 0.02 {
        levels.push(level);
        level -= op.step_down;
    }
    let mut any = false;
    // (Mar: "It doesn't look like wall stays on the picked surfaces": the picks were dropped and
    // every wall was cut) on the picks: the tool resting on them alone, not on their edge, which
    // the face beside them shares (as the flowline and the adaptive finish), and the ball's side
    // clear of the part's other faces beside them (the flowline's SideClear), with the tip
    // where the move goes (`zf`: the part's, the finish left, or the level)
    type P = (f64, f64);
    let walls = sel.and_then(|(_, _, m)| tip_ball(&dc.cutter()).map(|b| SideClear::new(m, b)));
    let lerp = |p: P, q: P, t: f64| (p.0 + (q.0 - p.0) * t, p.1 + (q.1 - p.1) * t);
    // (off the picks: up, where it left them, by LINK_LIFT, fed; back onto them near by, linked
    // that high over the surface, not up to the safe radius and down again)
    let up = std::cell::Cell::new(true);
    let was = std::cell::Cell::new(None::<P>);
    let left = std::cell::Cell::new(None::<P>);
    let cut_any = std::cell::Cell::new(false);
    for &level in &levels {
        if crate::budget::over() {
            break;
        }
        // (the tip at this radius, or on the part where it is higher: the wall's line is
        // found between samples)
        let zf = |x: f64, a: f64| cl(x, a).max(level);
        let zf_up = |x: f64, a: f64| zf(x, a) + LINK_LIFT;
        let on = |p: P| {
            sel.is_none_or(|(s, by, _)| {
                on_faces_only(
                    dc.radius_at(p.0, p.1, -1.0),
                    s.radius_at(p.0, p.1, -1.0),
                    by.radius_at(p.0, p.1, -1.0),
                    -1.0,
                ) && walls
                    .as_ref()
                    .is_none_or(|w| w.clear(p.0, 0.0, zf(p.0, p.1), p.1))
            })
        };
        let plain = |b: &mut Builder, x: f64, a: f64| {
            // (a pass in the air over the picks, as over a hub, is no wall cut: it must touch the
            // part's surface grown by the stock to leave, to within what the picked-faces check counts
            // as on it)
            if cl(x, a) >= level - ON_PART {
                cut_any.set(true);
            }
            let p0 = [b.x.unwrap_or(x), b.r.unwrap_or(zf(x, a)), b.a];
            refine(b, &zf, p0, [x, zf(x, a), a], Chord::below(tol), 0, feeds);
        };
        let edge = |p: P, q: P, p_on: bool| {
            let len = (q.0 - p.0).abs() + level.max(0.5) * (q.1 - p.1).to_radians().abs();
            boundary(p, q, p_on, &lerp, &on, len)
        };
        let go = |b: &mut Builder, x: f64, a: f64| {
            if sel.is_none() {
                plain(b, x, a);
                return;
            }
            let q = (x, a);
            let prev = was.replace(Some(q));
            match (up.get(), on(q)) {
                (false, true) => plain(b, x, a),
                (true, false) => {}
                (false, false) => {
                    let e = prev.map_or(q, |p| edge(p, q, true));
                    if prev.is_some() {
                        plain(b, e.0, e.1);
                    }
                    b.cut(e.0, zf_up(e.0, e.1), e.1, op.feed, op.plunge_feed);
                    left.set(Some(e));
                    up.set(true);
                }
                (true, true) => {
                    let e = prev.map_or(q, |p| edge(p, q, false));
                    // (back onto the picks near where it left them: linked low over the surface,
                    // if the ball's side stays clear of the part's other faces all along the
                    // link, which follows the part between two points that are clear: at the
                    // end of the walls, where the ball is tangent to a blade's end face, it did
                    // not, and ran along it; else up to the safe radius and down again)
                    let linked = match left.take() {
                        Some(l)
                            if (e.0 - l.0).abs()
                                + level.max(0.5) * (e.1 - l.1).to_radians().abs()
                                <= LINK_NEAR =>
                        {
                            let (n0, was) = (b.moves.len(), (b.x, b.r, b.a));
                            refine(
                                b,
                                &zf_up,
                                [l.0, b.r.unwrap_or(zf_up(l.0, l.1)), l.1],
                                [e.0, zf_up(e.0, e.1), e.1],
                                Chord::below(tol),
                                0,
                                feeds,
                            );
                            let clear = b.moves[n0..].iter().all(|m| match m {
                                Move::Cut { x, r, a, .. } => {
                                    walls.as_ref().is_none_or(|w| w.clear(*x, 0.0, *r, *a))
                                }
                                _ => true,
                            });
                            if !clear {
                                b.moves.truncate(n0);
                                (b.x, b.r, b.a) = was;
                            }
                            clear
                        }
                        _ => false,
                    };
                    if !linked {
                        b.rapid_r(safe_r);
                        b.rapid(Some(e.0), None, Some(e.1));
                    }
                    b.plunge(zf(e.0, e.1), op.plunge_feed);
                    up.set(false);
                    plain(b, x, a);
                }
            }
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
            let a0 = c.lo[0] + ((b.a - c.lo[0]) / 360.0).round() * 360.0;
            let turn = a0 - c.lo[0];
            let a0 = settle(c.xs[0], a0, 1.0, 0.5 * (c.hi[0] - c.lo[0]));
            if sel.is_none() {
                // down beside the first wall's start, from the safe radius
                b.rapid_r(safe_r);
                b.rapid(Some(c.xs[0]), None, Some(a0));
                b.plunge(zf(c.xs[0], a0), op.plunge_feed);
            } else {
                // (on the picks, the gate above goes down where they start)
                was.set(None);
                go(b, c.xs[0], a0);
            }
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
            if sel.is_none() {
                b.rapid_r(safe_r);
            } else if !up.get() {
                // (off the end of the stretch, lifted as off the picks)
                let e = (b.x.unwrap_or(c.xs[0]), b.a);
                b.cut(e.0, zf_up(e.0, e.1), e.1, op.feed, op.plunge_feed);
                left.set(Some(e));
                up.set(true);
            }
        }
    }
    if sel.is_some() {
        b.rapid_r(safe_r);
        if !cut_any.get() {
            // (the passes that stayed on the picks all ran in the air: none of them)
            b.moves.truncate(first);
            (b.x, b.r, b.a) = start;
            b.warnings.push(
                "rotary wall finishing: no wall of the picked faces in its X range, nothing cut"
                    .into(),
            );
            return Ok(f64::INFINITY);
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

/// How far off the surface a link between stretches of the picked walls goes (mm), and how far
/// apart (mm, along X and round) the tool may leave them and come back for the link to stay low,
/// over the surface (as the flowline's).
const LINK_LIFT: f64 = 0.5;
/// How far above the part (mm) a pose still counts as cutting it (a wall's line is found to
/// within a few hundredths).
const ON_PART: f64 = 0.05;
const LINK_NEAR: f64 = 3.0;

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
        let radius = 0.5 * (y.dhypot(p0[1]) + y.dhypot(p1[1]));
        let across = (p1[0] - p0[0]).dhypot(radius.max(0.5) * (p1[2] - p0[2]).to_radians());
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
/// Higher than it would be by more than this (mm), and a turned tool's shank or holder meets the
/// part.
const BODY_TOL: f64 = 0.002;
/// The shank and the holder off the axis are dropped every this many search points round it (at
/// every one: 2 degrees apart, widened for it, cost the full-size impeller a third of its reach).
const BODY_STEP: usize = 1;
/// With picks, the passes are searched for this far round the axis either side of them
/// (degrees).
const PICK_MARGIN: f64 = 40.0;

/// How much wider than it is a shank or holder is dropped off the axis (mm), for a part of
/// largest radius `top` and points `sample` apart along X: what the part turns or moves between
/// two drops, so one between them is no lower than the highest round it.
pub fn body_grow(top: f64, sample: f64) -> f64 {
    top * (0.5 * BODY_STEP as f64 * SEARCH_DEG).to_radians() + 0.5 * sample
}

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
/// `most`; with the offset 0, from over the axis. `sel` as [`rotary_wall`]'s (`dc`'s reach): off
/// the picks the tool goes up to the safe radius, and down again where it comes back onto them.
/// `body`: the shank and the holder, each a flat cylinder of its radius dropped at the offset and
/// how far above the tip it starts; the tool kept up so they clear the part (the full-size test
/// impeller: off the axis at the hub, the holder went 5 mm into the blade beside the one cut).
/// `far_body`: the same for a pose that turns, which turns only as far as they stay clear. `top`:
/// the part's largest radius (nothing to meet above it).
#[allow(clippy::too_many_arguments)]
pub fn rotary_wall_offset(
    b: &mut Builder,
    dc: &DropCutter,
    sel: Option<(
        &DropCutter,
        &DropCutter,
        &super::rotary_flowline::Beside<'_>,
    )>,
    safe_r: f64,
    op: &RotaryWall,
    far: Option<(&crate::mesh::Mesh, &crate::dropcutter::OffsetDrop)>,
    most: f64,
    body: &[(&DropCutter, f64)],
    far_body: &[(&crate::dropcutter::OffsetDrop, f64)],
    top: f64,
) -> Result<f64, String> {
    if op.step_down <= 0.0 || op.sample_mm <= 0.0 {
        return Err("step_down and sample_mm must be > 0".into());
    }
    say_sample(b, op);
    let floor = op.min_radius.max(0.0);
    let [x0, x1] = [
        op.x_range[0].min(op.x_range[1]),
        op.x_range[0].max(op.x_range[1]),
    ];
    let m = ((x1 - x0) / x_sample(op)).ceil().max(1.0) as usize;
    let xs: Vec<f64> = (0..=m)
        .map(|i| x0 + (x1 - x0) * i as f64 / m as f64)
        .collect();
    let tol = op.tolerance.max(1e-4);
    let feeds = (
        op.feed,
        op.plunge_feed,
        op.ramp_angle.clamp(0.0, 89.0).to_radians().dtan(),
    );
    let na = (360.0 / SEARCH_DEG).round() as usize;
    let dxs = (x1 - x0) / m as f64;
    let mut out: Vec<Move> = Vec::new();
    let mut lowest = f64::INFINITY;
    let mut any = false;
    let mut cut_any = false;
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
    // (a pose that turns: as far as the shank and the holder stay clear of the part)
    let clearf = |x: f64, a: f64, y: f64, z: f64| {
        far_body
            .iter()
            .all(|&(d, h)| z + h >= top || d.tip(x, a, y, (z + h).max(0.0)) <= z + h + BODY_TOL)
    };
    let facing = far.zip(ball).map(|((mesh, _), ball)| Facing {
        near: Near::new(
            mesh,
            (0.5 * ball).max(0.2),
            ball + op.leave_radial.max(0.0) + 0.5,
        ),
        ball,
        most,
        y_lim: super::facing::NO_Y_LIM,
        tip: &tipf,
        leave: op.leave_radial,
        floor,
        tol,
        sample: x_sample(op),
        feeds,
        clear: (!far_body.is_empty())
            .then_some(&clearf as &(dyn Fn(f64, f64, f64, f64) -> bool + Sync)),
        smooth: op.lean == crate::job::Lean::Smooth,
    });
    // (on the picks, as over the axis: the ball's side clear of the part's other faces beside
    // them, the flowline's SideClear, at the pose the move goes to)
    let walls = sel.and_then(|(_, _, m)| ball.map(|b| SideClear::new(m, b)));
    // (the tip's drops of the first side, kept for the second when the tool is on the axis and
    // nothing is picked, both at the same Y: asked again they would answer the same, and cost 10 s
    // on a fine grid)
    let mut ball_kept: Option<(u64, Vec<Vec<f64>>)> = None;
    // (each face with its own side's offset: + for the face at the stretch's higher A)
    for &(y, sign) in &[(op.y_offset.abs(), 1.0), (-op.y_offset.abs(), -1.0)] {
        // the tip's lowest height at each X and A, the tool this far off
        // (on a grid FINE_DEG apart round the axis at each X sample, once: dropping the
        // offset tool afresh at every point of every pass was past the planning budget on
        // the impeller; between grid points, the highest of those round it)
        let nf = na * FINE;
        // (the whole turn at the search's spacing, for the stretches; the finer points only
        // where a pass goes, as it needs them. With picks, only round them, PICK_MARGIN either
        // side: the rest is never cut, and the whole turn was most of the planning budget on the
        // full-size impeller; elsewhere the part's top, a wall the passes stop at)
        let near_picks: Vec<bool> = match sel {
            None => vec![true; na],
            Some((s, _, _)) => {
                let seen: Vec<bool> = (0..na / BODY_STEP)
                    .map(|j| {
                        let a = (j * BODY_STEP) as f64 * SEARCH_DEG;
                        xs.iter()
                            .any(|&x| s.radius_at_offset(x, a, y, -1.0) > -1.0 + 1e-6)
                    })
                    .collect();
                let reach = (PICK_MARGIN / SEARCH_DEG).ceil() as usize + BODY_STEP;
                let mut near = vec![false; na];
                for (j, _) in seen.iter().enumerate().filter(|(_, &v)| v) {
                    for d in 0..=2 * reach {
                        near[(j * BODY_STEP + na + d - reach) % na] = true;
                    }
                }
                near
            }
        };
        let used0 = crate::budget::used();
        let again = ball_kept.take().map(|(cost, rows)| {
            // (its work counted as if asked again)
            crate::budget::spend(cost);
            rows
        });
        let ball_rows: Vec<Vec<f64>> = again.unwrap_or_else(|| {
            xs.iter()
                .map(|&x| {
                    (0..na)
                        .map(|k| {
                            if near_picks[k] {
                                dc.radius_at_offset(x, k as f64 * SEARCH_DEG, y, floor)
                            } else {
                                top
                            }
                        })
                        .collect()
                })
                .collect()
        });
        let ball_cost = crate::budget::used() - used0;
        // the lowest the tip may go for the shank and the holder to clear the part, every
        // BODY_STEP grid points round the axis (each a cylinder wider by what the part turns
        // between: see body_grow), only where the ball is low enough for them to reach it
        let nb = na / BODY_STEP;
        let brows: Vec<Vec<f64>> = if body.is_empty() {
            Vec::new()
        } else {
            xs.iter()
                .enumerate()
                .map(|(i, &x)| {
                    (0..nb)
                        .map(|j| {
                            if !near_picks[j * BODY_STEP] {
                                return f64::NEG_INFINITY;
                            }
                            let low = (0..=2 * BODY_STEP)
                                .map(|d| ball_rows[i][(j * BODY_STEP + na + d - BODY_STEP) % na])
                                .fold(f64::INFINITY, f64::min);
                            let a = (j * BODY_STEP) as f64 * SEARCH_DEG;
                            body.iter()
                                .filter(|&&(_, h)| low + h < top)
                                .map(|&(d, h)| d.radius_at_offset(x, a, y, floor) - h)
                                .fold(f64::NEG_INFINITY, f64::max)
                        })
                        .collect()
                })
                .collect()
        };
        // (between them, the highest of those round it)
        let body_at = |x: f64, a: f64| {
            if brows.is_empty() {
                return f64::NEG_INFINITY;
            }
            let fx = ((x - x0) / dxs.max(1e-12)).clamp(0.0, (brows.len() - 1) as f64);
            let fa = a.rem_euclid(360.0) / (BODY_STEP as f64 * SEARCH_DEG);
            let (i0, i1) = (
                fx.floor() as usize,
                (fx.ceil() as usize).min(brows.len() - 1),
            );
            let (j0, j1) = (fa.floor() as usize % nb, fa.ceil() as usize % nb);
            brows[i0][j0]
                .max(brows[i0][j1])
                .max(brows[i1][j0])
                .max(brows[i1][j1])
        };
        // the tip's height at the offset: the ball on the part, the shank and the holder clear
        let drop = |x: f64, a: f64| dc.radius_at_offset(x, a, y, floor).max(body_at(x, a));
        let rows: Vec<Vec<f64>> = ball_rows
            .iter()
            .zip(&xs)
            .map(|(row, &x)| {
                row.iter()
                    .enumerate()
                    .map(|(k, &t)| t.max(body_at(x, k as f64 * SEARCH_DEG)) + op.leave_radial)
                    .collect()
            })
            .collect();
        if sign > 0.0 && sel.is_none() && y == 0.0 {
            ball_kept = Some((ball_cost, ball_rows));
        }
        let memo: std::cell::RefCell<std::collections::HashMap<(usize, usize), f64>> =
            Default::default();
        let fine_at = |i: usize, k: usize| -> f64 {
            if k.is_multiple_of(FINE) {
                return rows[i][k / FINE];
            }
            if let Some(&v) = memo.borrow().get(&(i, k)) {
                return v;
            }
            let v = drop(xs[i], k as f64 * SEARCH_DEG / FINE as f64) + op.leave_radial;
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
        let lerp =
            |p: (f64, f64), q: (f64, f64), t: f64| (p.0 + (q.0 - p.0) * t, p.1 + (q.1 - p.1) * t);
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
                let touch = (y.dhypot(zf(x, a) + br) - br).max(0.5);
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
                        // (on the picks: already up where it left them)
                        if sel.is_none() {
                            out.push(upright(p[0], py, safe_r, p[2], None));
                        }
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
                    let on = drop(q[0], q[2]) + op.leave_radial;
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
                // (the picks, as over the axis: the tool this far off resting on them alone, and
                // the ball's side clear of the faces beside them, at the pose the move goes to:
                // turned to face the wall as the pass's points are, so the side that is checked
                // is the side that cuts. With the smooth lean, the pose each point is given is
                // smoothed from these; the unsmoothed turn is what is checked there)
                let on = |p: (f64, f64)| {
                    sel.is_none_or(|(s, by, _)| {
                        on_faces_only(
                            dc.radius_at_offset(p.0, p.1, y, -1.0),
                            s.radius_at_offset(p.0, p.1, y, -1.0),
                            by.radius_at_offset(p.0, p.1, y, -1.0),
                            -1.0,
                        ) && walls.as_ref().is_none_or(|w| {
                            let i = (0..n)
                                .min_by(|&i, &j| {
                                    (c.xs[i] - p.0).abs().total_cmp(&(c.xs[j] - p.0).abs())
                                })
                                .unwrap_or(0);
                            let q4 = face([p.0, zf(p.0, p.1), p.1], i);
                            w.clear(q4[0], q4[1], q4[2], q4[3])
                        })
                    })
                };
                let z0 = zf(c.xs[0], a0);
                let p0 = [c.xs[0], z0, a0];
                let s4 = face(p0, 0);
                let down_at = |out: &mut Vec<Move>, s4: [f64; 4]| {
                    out.push(upright(s4[0], s4[1], safe_r, s4[3], None));
                    out.push(upright(s4[0], s4[1], s4[2] + 0.5, s4[3], None));
                    out.push(upright(s4[0], s4[1], s4[2], s4[3], Some(op.plunge_feed)));
                };
                let mut down = on((p0[0], p0[2]));
                if down {
                    down_at(&mut out, s4);
                    cut_any = true;
                }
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
                        // (on the picks only: up where it leaves them, down where it comes back)
                        let q_on = on((q[0], q[2]));
                        // (the point it stops at, and leaves the picks there)
                        let (mut q, mut q4, mut leave) = (q, q4, false);
                        if sel.is_some() && down != q_on {
                            let len = (q[0] - p.0[0]).abs()
                                + q[1].max(0.5) * (q[2] - p.0[2]).to_radians().abs();
                            let e = boundary((p.0[0], p.0[2]), (q[0], q[2]), down, &lerp, &on, len);
                            let eq = [e.0, zf(e.0, e.1), e.1];
                            let e4 = face(eq, i);
                            if down {
                                (q, q4, leave) = (eq, e4, true);
                            } else {
                                down_at(&mut out, e4);
                                cut_any = true;
                                down = true;
                                p = (eq, e4);
                            }
                        }
                        if !down {
                            p = (q, q4);
                            continue;
                        }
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
                        lowest = lowest.min(q4[1].dhypot(q4[2]));
                        p = (q, q4);
                        if leave {
                            out.push(upright(q4[0], q4[1], safe_r, q4[3], None));
                            at = Some(([q4[0], q4[2], q4[3]], q4[1]));
                            down = false;
                            // (the pass goes on from the point it was making for, off the picks)
                            let a = pass_a(i);
                            let q = [c.xs[i], zf(c.xs[i], a), a];
                            p = (q, face(q, i));
                        }
                    }
                }
                let p = p.1;
                // (on the picks, off them at the end: up where it left them, nothing more)
                if sel.is_none() || down {
                    out.push(upright(p[0], p[1], safe_r, p[3], None));
                    at = Some(([p[0], p[2], p[3]], p[1]));
                }
            }
        }
    }
    if !any || (sel.is_some() && !cut_any) {
        b.warnings.push(if any {
            "rotary wall finishing: no wall of the picked faces in its X range, nothing cut".into()
        } else {
            "rotary wall finishing: no wall rising from the axis in its X range, nothing to follow"
                .into()
        });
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
