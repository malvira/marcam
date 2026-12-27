//! Poses that face the walls (Mar: "a huge improvement to flowline"; the fin walls finished with
//! one Y offset a side were weak). The upright tool off the axis in Y meets a wall that radiates
//! from the axis side-on; turned about its ball's centre (Y and A together) it can face it. At each
//! point of a pass the tool is turned to face the wall (the part's nearest face's normal there) but
//! for [`WALL_LEAN`] degrees, off the ball's tip, as far as the part lets it, the ball's centre
//! where it was: the passes stay where they were, the tool leaning with the walls along them.
//! Used by rotary flowline on blade sides and rotary wall finishing.

use super::rotary_wall::{upright, MAX_DA};
use crate::det::Det;
use crate::left3d::Near;
use crate::toolpath::Move;

/// The tool's lean off a wall's normal (degrees): off the ball's tip, where it does not cut.
pub const WALL_LEAN: f64 = 15.0;

/// A pose of the upright tool: X, Y, tip Z (machine), A.
pub(super) type Pose4 = [f64; 4];
/// A point of a pass at its own Y (X, tip Z, A), and the pose that faces the wall there.
pub(super) type Pt = ([f64; 3], Pose4);
/// A pass's own feed move between two of its points (X, tip Z, A).
pub(super) type Same<'a> = dyn Fn(&mut Vec<Move>, [f64; 3], [f64; 3]) + 'a;
/// A pass's own Y at an X (one Y all along, or one for each stretch of X).
pub(super) type YAt<'a> = dyn Fn(f64) -> f64 + 'a;

/// The part, for the walls' normals, and what a pose must keep to.
pub(super) struct Facing<'a> {
    pub near: Near<'a>,
    /// The ball's radius (a tapered ball's tip's).
    pub ball: f64,
    /// The most Y may be (mm, either way).
    pub most: f64,
    /// The Y a pose may be at, `[lo, hi]` (mm, machine Y; rotary flowline's `y_range`, Mar
    /// 2026-12-17): turned no further than keeps it in; [`NO_Y_LIM`]: any.
    pub y_lim: [f64; 2],
    /// The tip's height (machine Z) of the tool upright `y` off the axis at (`x`, `a`), dropped
    /// onto the part from above, never below `floor`: `(x, a, y, floor)`.
    pub tip: &'a (dyn Fn(f64, f64, f64, f64) -> f64 + Sync),
    /// Radial stock to leave (mm), the lowest the tip goes, the tolerance, the point spacing.
    pub leave: f64,
    pub floor: f64,
    pub tol: f64,
    pub sample: f64,
    /// Feed, plunge feed, the ramp angle's tangent.
    pub feeds: (f64, f64, f64),
    /// Whether the shank and the holder stay clear of the part with the tip at a pose `(x, a, y,
    /// tip z)`: a pose turned only as far as they do. None: not checked.
    pub clear: Option<&'a (dyn Fn(f64, f64, f64, f64) -> bool + Sync)>,
    /// The lean chosen along a whole pass ([`super::lean`], `Lean::Smooth`), not point by point.
    pub smooth: bool,
}

/// No limit on a pose's Y but `most` ([`Facing::y_lim`]).
pub const NO_Y_LIM: [f64; 2] = [f64::NEG_INFINITY, f64::INFINITY];

/// `v` (radians) brought to -pi..pi.
fn wrap(v: f64) -> f64 {
    let t = std::f64::consts::TAU;
    v - (v / t).round() * t
}

impl Facing<'_> {
    /// The ball's centre in the part's frame (where it would be with no stock left).
    pub(super) fn centre(&self, p: Pose4) -> [f64; 3] {
        crate::kinematics::to_part([p[0], p[1], p[2] - self.leave + self.ball], p[3])
    }

    /// Whether the part is above a tip at `z` (quicker than how high it is).
    fn above(&self, x: f64, a: f64, y: f64, z: f64) -> bool {
        let z = (z - self.leave).max(self.floor);
        (self.tip)(x, a, y, z) > z
    }

    /// The point `q` (X, tip Z, A) of a pass at `y` with the tool turned to face the wall there
    /// but for [`WALL_LEAN`], its ball's centre where it was: Y and A going with it. As far toward
    /// that as the part lets the tool (its tip not under the part) and Y stays within `most`;
    /// where nothing does, or the wall already faces it as much, `q` as it was.
    pub fn pose(&self, y: f64, q: [f64; 3]) -> Pose4 {
        let base = [q[0], y, q[1], q[2]];
        let (x, a) = (q[0], q[2]);
        let c = self.centre(base);
        let Some((_, _, n)) = self.near.nearest(c) else {
            return base;
        };
        // (the wall's normal round the axis; along X it is not a wall to turn to)
        if n[1].dhypot(n[2]) < 0.3 {
            return base;
        }
        let u0 = crate::kinematics::to_part([0.0, 0.0, 1.0], a);
        let (fn_, f0) = (n[2].datan2(n[1]), u0[2].datan2(u0[1]));
        let off = wrap(f0 - fn_);
        let lean = WALL_LEAN.to_radians();
        if off.abs() <= lean {
            return base;
        }
        let want = wrap(fn_ + off.signum() * lean - f0);
        for t in [1.0, 0.75, 0.5, 0.25] {
            let u = f0 + want * t;
            let Ok(a1) = crate::kinematics::solve_a([0.0, u.dcos(), u.dsin()], a) else {
                continue;
            };
            let m = crate::kinematics::to_machine(c, a1);
            let z = m[2] - self.ball + self.leave;
            if m[1].abs() > self.most
                || m[1] < self.y_lim[0]
                || m[1] > self.y_lim[1]
                || z - self.leave < self.floor
            {
                continue;
            }
            // (the tip dropped there: no higher than the ball where it was, nothing above it)
            let on = (self.tip)(x, a1, m[1], self.floor) + self.leave;
            // (and the shank and the holder clear of it there)
            let clear = || {
                self.clear
                    .is_none_or(|c| c(x, a1, m[1], on.max(z) - self.leave))
            };
            if on <= z + self.tol && clear() {
                // (the ball's centre where it was: up onto the part by the tolerance at most)
                return [x, m[1], on.max(z), a1];
            }
        }
        base
    }

    /// A feed move from `a` to `b` of a pass at `y`: split where a straight move between their
    /// poses strays off the poses between (the ball's centre further than the tolerance from
    /// theirs: `between` the pass's point that far between two, and its pose, found as the pass's
    /// own points' are: [`Facing::pose_between`]), then [`Facing::feed`]; two points as they were
    /// (neither turned) by `same`, the pass's own move.
    #[allow(clippy::too_many_arguments)]
    pub fn follow(
        &self,
        out: &mut Vec<Move>,
        a: Pt,
        b: Pt,
        y: &YAt,
        between: &dyn Fn(Pt, Pt, f64) -> Pt,
        same: &Same,
        depth: u32,
    ) {
        let unturned = |p: &Pt| p.1 == [p.0[0], y(p.0[0]), p.0[1], p.0[2]];
        if unturned(&a) && unturned(&b) {
            same(out, a.0, b.0);
            return;
        }
        // (no finer than a quarter of the passes' own points: they are no truer than that, a pass
        // on the part stepping where the drops it was found with do)
        if depth < 2 {
            let (bm, pm) = between(a, b, 0.5);
            // (between two poses the ball's centre goes straight: see `feed`)
            let (ca, cb) = (self.centre(a.1), self.centre(b.1));
            let (u, v) = (self.centre(pm), [0, 1, 2].map(|k| 0.5 * (ca[k] + cb[k])));
            let off = (0..3).map(|k| (u[k] - v[k]).powi(2)).sum::<f64>().sqrt();
            if off > self.tol {
                self.follow(out, a, (bm, pm), y, between, same, depth + 1);
                self.follow(out, (bm, pm), b, y, between, same, depth + 1);
                return;
            }
        }
        self.feed(out, a.1, b.1, 0);
    }

    /// The pose at `m`, the point of a pass at `y` that far (`t`) between the points posed `p0` and
    /// `p1`: as [`Facing::pose`] turns it point by point, or with [`Facing::smooth`]'s lean, the
    /// lean between theirs ([`Facing::lean_between`]).
    pub fn pose_between(&self, y: f64, m: [f64; 3], p0: Pose4, p1: Pose4, t: f64) -> Pose4 {
        if self.smooth {
            self.lean_between(y, m, p0, p1, t)
        } else {
            self.pose(y, m)
        }
    }

    /// The poses of a pass's points at `y` (X, tip Z, A): each as [`Facing::pose`] turns it, or
    /// with `smooth`, the lean chosen along the whole pass ([`Facing::smooth`]); a point not
    /// `free` as it is (upright at `y`). Also how many times the smooth lean split the pass.
    pub fn poses(&self, y: &YAt, pts: &[[f64; 3]], free: &[bool]) -> (Vec<Pose4>, usize) {
        if self.smooth {
            return self.smooth(y, pts, free);
        }
        let v = pts
            .iter()
            .enumerate()
            .map(|(i, &q)| {
                if free.get(i).copied().unwrap_or(true) {
                    self.pose(y(q[0]), q)
                } else {
                    [q[0], y(q[0]), q[1], q[2]]
                }
            })
            .collect();
        (v, 0)
    }

    /// A feed move between two poses: the ball's centre straight, the tool turning about it (round
    /// a corner it stays in, the tool turns where it is); split where the part rises above it
    /// (there up onto it) or it turns too far at once.
    pub fn feed(&self, out: &mut Vec<Move>, p0: Pose4, p1: Pose4, depth: u32) {
        let (c0, c1) = (self.centre(p0), self.centre(p1));
        let at = |t: f64| {
            let a = p0[3] + (p1[3] - p0[3]) * t;
            let m =
                crate::kinematics::to_machine([0, 1, 2].map(|k| c0[k] + (c1[k] - c0[k]) * t), a);
            [m[0], m[1], m[2] - self.ball + self.leave, a]
        };
        let long = (p1[0] - p0[0]).dhypot(p1[2] - p0[2]) > 2.0 * self.sample
            || (p1[1] - p0[1]).abs() > self.sample;
        let checks: &[f64] = if long { &[0.25, 0.5, 0.75] } else { &[0.5] };
        // (a turn of more than MAX_DA is split whether or not the part rises: the drops asked
        // only where it is not, not at every halving of a long turn)
        let turns = (p1[3] - p0[3]).abs() > MAX_DA && depth < 16;
        let rises = !turns
            && depth < 12
            && checks.iter().any(|&t| {
                let p = at(t);
                self.above(p[0], p[3], p[1], p[2] + self.tol)
            });
        if rises || turns {
            let mut m = at(0.5);
            let z = (self.tip)(m[0], m[3], m[1], self.floor) + self.leave;
            m[2] = m[2].max(z);
            self.feed(out, p0, m, depth + 1);
            self.feed(out, m, p1, depth + 1);
            return;
        }
        out.push(upright(
            p1[0],
            p1[1],
            p1[2],
            p1[3],
            Some(pose_feed(p0, p1, self.feeds)),
        ));
    }
}

/// The feed of a move between two poses: down steeper than the ramp angle (Y's travel counted, as
/// the verifier reads the machine's move), no faster than the plunge feed, a tenth under and as the
/// written digits may make it, along what the tip travels on the part (the post's feed is along
/// that). As [`super::rotary_wall::descent_feed`], with Y at each end its own: a turn about the
/// ball's centre moves Z and Y a lot for little on the part, and the same Y at both ends took it
/// for twice that, Z down at 7 times the plunge feed.
pub(super) fn pose_feed(p0: Pose4, p1: Pose4, feeds: (f64, f64, f64)) -> f64 {
    let (feed, plunge, ramp_tan) = feeds;
    let dz = p1[2] - p0[2];
    if dz >= 0.0 {
        return feed;
    }
    let radius = 0.5 * (p0[1].dhypot(p0[2]) + p1[1].dhypot(p1[2]));
    let arc = radius.max(0.5) * (p1[3] - p0[3]).to_radians();
    let across = (p1[0] - p0[0]).dhypot(p1[1] - p0[1]).dhypot(arc);
    if crate::toolpath::gentle_descent(-dz, across, ramp_tan) {
        return feed;
    }
    let t0 = crate::kinematics::to_part([p0[0], p0[1], p0[2]], p0[3]);
    let t1 = crate::kinematics::to_part([p1[0], p1[1], p1[2]], p1[3]);
    let len = (0..3).map(|k| (t1[k] - t0[k]).powi(2)).sum::<f64>().sqrt();
    feed.min(0.9 * plunge * (len - 0.002).max(1e-4) / (0.001 - dz))
}
