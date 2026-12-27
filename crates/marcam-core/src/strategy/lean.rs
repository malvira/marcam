//! The tool's lean chosen along a whole pass at once (`Lean::Smooth`; the literature survey's
//! item 3: Castagnetti 2008, Plakhotnik and Lauwers 2014, Zhang et al. 2024).
//!
//! With a vertical spindle, A about X and Y off the axis, the tool's axis always lies in a plane
//! X = const: turned about its ball's centre (Y and A together, as [`super::facing`] turns it), a
//! point of a pass has one freedom, the lean λ, the axis's angle off the radius through the ball's
//! centre (Y = ρ·sin λ). [`Lean::PerPoint`](crate::job::Lean::PerPoint) picks it at each point on
//! its own from a ladder (a whole, three quarters, half, a quarter of the turn toward the wall), so
//! A and Y jump between neighbouring points where the ladder's answer flips. Here:
//!
//! 1. at each point, the leans the part allows, a grid [`STEP_DEG`] apart from upright to past the
//!    wanted one (the tip not under the part, Y within reach, the shank and holder clear: the
//!    ladder's own tests);
//! 2. a shortest path over (point, lean) ([`choose`]): a cost for being off the wanted lean and a
//!    cost on the lean's change per mm, the change capped ([`RATE`] degrees a mm, at least
//!    [`MIN_CAP`]); where no lean of a point can be reached from the last point's, the pass is
//!    split there (a new start, as the ladder would jump);
//! 3. constrained averaging ([`average`]): each lean moved toward its neighbours' within the run
//!    of allowed leans it is in, for a lean whose second difference is small too.
//!
//! The moves between two points interpolate the lean ([`Facing::lean_between`]).

use super::facing::{Facing, Pose4, YAt};
use crate::det::Det;

/// The leans tried at a point, this far apart (degrees).
pub const STEP_DEG: f64 = 2.0;
/// How far past the upright pose and the wanted lean the leans tried go (degrees): room for the
/// path to ease into and out of a turn rather than jump.
pub const SPREAD_DEG: f64 = 6.0;
/// The length (mm) over which a change of lean costs as much as being a degree off the wanted
/// one: the larger, the smoother.
pub const SMOOTH_LEN: f64 = 1.0;
/// The most the lean may change per mm the ball's centre travels (degrees): A's turn capped.
pub const RATE: f64 = 20.0;
/// The cap's floor between two points (degrees), so that points close together can still move
/// a grid step.
pub const MIN_CAP: f64 = 2.5;
/// How many leans past the first allowed one (from the wanted end) are tried.
const BAND: usize = 10;
/// The upright pose's grid index: off the grid (no run of leans goes through it).
const UPRIGHT: i32 = i32::MIN / 2;
/// Rounds of constrained averaging.
const AVERAGING: usize = 12;

/// `v` (degrees) brought to -180..180.
fn wrapd(v: f64) -> f64 {
    v - (v / 360.0).round() * 360.0
}

/// One point of a pass: what [`choose`] picks among.
#[derive(Debug, Clone)]
pub struct Choices {
    /// The ball's centre's angle round the axis (degrees).
    pub phi: f64,
    /// How far the ball's centre is from the last point's (mm; the first point's: 0).
    pub ds: f64,
    /// The axis angle wanted here (degrees, the part's frame).
    pub target: f64,
    /// The axis angles allowed (degrees), each with its grid index (consecutive indices: a run of
    /// allowed leans with nothing in between ruled out).
    pub cands: Vec<(i32, f64)>,
}

/// The shortest path's choice: an index into each point's `cands`, and the points where a new
/// stretch starts (no lean of it reachable from the last point's within the cap).
#[derive(Debug, Clone, PartialEq)]
pub struct Chosen {
    pub pick: Vec<usize>,
    pub splits: Vec<usize>,
}

/// The lean change allowed between a point and the last (degrees).
pub fn cap(ds: f64) -> f64 {
    (RATE * ds).max(MIN_CAP)
}

/// The shortest path over (point, allowed lean): each point's cost the square of its lean off the
/// wanted one, each step's `SMOOTH_LEN² (Δλ)² / ds`, steps over [`cap`] not taken. Points with no
/// allowed lean are not passed in (each has at least its upright pose).
pub fn choose(pts: &[Choices]) -> Chosen {
    let n = pts.len();
    let mut back: Vec<Vec<usize>> = Vec::with_capacity(n);
    let mut splits = Vec::new();
    // (at a split, the cheapest end of the stretch before it)
    let mut ends: Vec<usize> = Vec::new();
    let node = |p: &Choices, f: f64| wrapd(f - p.target).powi(2);
    let mut cost: Vec<f64> = Vec::new();
    for (i, p) in pts.iter().enumerate() {
        assert!(!p.cands.is_empty(), "a point with no allowed lean");
        let fresh = |p: &Choices| p.cands.iter().map(|c| node(p, c.1)).collect::<Vec<f64>>();
        if i == 0 {
            cost = fresh(p);
            back.push(vec![usize::MAX; p.cands.len()]);
            continue;
        }
        let q = &pts[i - 1];
        let ds = p.ds.max(0.05);
        let cp = cap(p.ds);
        let mut next = vec![f64::INFINITY; p.cands.len()];
        let mut from = vec![usize::MAX; p.cands.len()];
        for (k, &(_, fk)) in p.cands.iter().enumerate() {
            let lk = fk - p.phi;
            for (j, &(_, fj)) in q.cands.iter().enumerate() {
                if !cost[j].is_finite() {
                    continue;
                }
                let d = wrapd(lk - (fj - q.phi));
                if d.abs() > cp + 1e-9 {
                    continue;
                }
                let c = cost[j] + SMOOTH_LEN * SMOOTH_LEN * d * d / ds;
                if c < next[k] {
                    next[k] = c;
                    from[k] = j;
                }
            }
            if next[k].is_finite() {
                next[k] += node(p, fk);
            }
        }
        if next.iter().all(|c| !c.is_finite()) {
            // (nothing smooth goes on: a new stretch from here)
            splits.push(i);
            ends.push(argmin(&cost));
            next = fresh(p);
            from = vec![usize::MAX; p.cands.len()];
        }
        cost = next;
        back.push(from);
    }
    let mut pick = vec![0usize; n];
    if n == 0 {
        return Chosen { pick, splits };
    }
    // (back from the cheapest end of each stretch)
    let mut k = argmin(&cost);
    let mut stretch = ends.len();
    for i in (0..n).rev() {
        pick[i] = k;
        if i == 0 {
            break;
        }
        let j = back[i][k];
        k = if j == usize::MAX {
            // (a stretch's first point: the previous stretch's cheapest end)
            stretch -= 1;
            ends[stretch]
        } else {
            j
        };
    }
    Chosen { pick, splits }
}

/// The index of the least of `cost` (the first of equals).
fn argmin(cost: &[f64]) -> usize {
    (0..cost.len())
        .min_by(|&a, &b| cost[a].total_cmp(&cost[b]))
        .expect("not empty")
}

/// The leans chosen, moved toward their neighbours' (`(λ[i-1] + 2 λ[i] + λ[i+1]) / 4`), each
/// kept within the run of allowed leans its pick is in, never across a split: the axis angles
/// (degrees).
pub fn average(pts: &[Choices], chosen: &Chosen) -> Vec<f64> {
    let n = pts.len();
    // each point's run of consecutive allowed grid indices round its pick: (lowest, highest) angle
    let runs: Vec<(f64, f64)> = pts
        .iter()
        .zip(&chosen.pick)
        .map(|(p, &k)| {
            let (mut lo, mut hi) = (k, k);
            while lo > 0 && p.cands[lo - 1].0 == p.cands[lo].0 - 1 {
                lo -= 1;
            }
            while hi + 1 < p.cands.len() && p.cands[hi + 1].0 == p.cands[hi].0 + 1 {
                hi += 1;
            }
            let (a, b) = (p.cands[lo].1, p.cands[hi].1);
            (a.min(b), a.max(b))
        })
        .collect();
    let mut f: Vec<f64> = pts
        .iter()
        .zip(&chosen.pick)
        .map(|(p, &k)| p.cands[k].1)
        .collect();
    let start = |i: usize| i == 0 || chosen.splits.contains(&i);
    for _ in 0..AVERAGING {
        let lam: Vec<f64> = (0..n).map(|i| f[i] - pts[i].phi).collect();
        for i in 1..n.saturating_sub(1) {
            if start(i) || start(i + 1) {
                continue;
            }
            let (l0, l2) = (
                lam[i] + wrapd(lam[i - 1] - lam[i]),
                lam[i] + wrapd(lam[i + 1] - lam[i]),
            );
            let want = pts[i].phi + 0.25 * (l0 + 2.0 * lam[i] + l2);
            // (within its run, the run's angles near the point's own)
            let base = runs[i].0;
            let w = base + wrapd(want - base);
            f[i] = w.clamp(runs[i].0, runs[i].1);
        }
    }
    f
}

/// The part's frame's angle (degrees) of the tool's axis at `a`.
fn axis_angle(a: f64) -> f64 {
    let u = crate::kinematics::to_part([0.0, 0.0, 1.0], a);
    u[2].datan2(u[1]).to_degrees()
}

impl Facing<'_> {
    /// The pose about the ball's centre `c` with the axis at `f` (degrees, the part's frame), A
    /// near `a`, the tip at `x`: None where the part does not let it (as the ladder tests a turn:
    /// Y within `most`, the tip not under the floor nor under the part, the shank and holder
    /// clear).
    fn turned(&self, x: f64, c: [f64; 3], f: f64, a: f64) -> Option<Pose4> {
        let u = f.to_radians();
        let a1 = crate::kinematics::solve_a([0.0, u.dcos(), u.dsin()], a).ok()?;
        let m = crate::kinematics::to_machine(c, a1);
        let z = m[2] - self.ball + self.leave;
        if m[1].abs() > self.most
            || m[1] < self.y_lim[0]
            || m[1] > self.y_lim[1]
            || z - self.leave < self.floor
        {
            return None;
        }
        let on = (self.tip)(x, a1, m[1], self.floor) + self.leave;
        let clear = || {
            self.clear
                .is_none_or(|cl| cl(x, a1, m[1], on.max(z) - self.leave))
        };
        (on <= z + self.tol && clear()).then_some([x, m[1], on.max(z), a1])
    }

    /// The axis angle wanted at the point with base pose `base` (degrees): turned to face the wall
    /// but for [`super::facing::WALL_LEAN`], as [`Facing::pose`] wants it; upright where there is
    /// no wall to face.
    fn wanted(&self, base: Pose4) -> f64 {
        let a = base[3];
        let f0 = axis_angle(a);
        let c = self.centre(base);
        let Some((_, _, n)) = self.near.nearest(c) else {
            return f0;
        };
        if n[1].dhypot(n[2]) < 0.3 {
            return f0;
        }
        let fn_ = n[2].datan2(n[1]).to_degrees();
        let off = wrapd(f0 - fn_);
        let lean = super::facing::WALL_LEAN;
        if off.abs() <= lean {
            return f0;
        }
        f0 + wrapd(fn_ + off.signum() * lean - f0)
    }

    /// The poses of a whole pass at `y` (points X, tip Z, A), each lean chosen with the others
    /// ([`choose`], [`average`]); a point not `free` stays as it is (upright at `y`). Also the
    /// number of stretches the pass was split into past the first.
    pub fn smooth(&self, y: &YAt, pts: &[[f64; 3]], free: &[bool]) -> (Vec<Pose4>, usize) {
        let mut ch: Vec<Choices> = Vec::with_capacity(pts.len());
        let mut poses: Vec<Vec<Pose4>> = Vec::with_capacity(pts.len());
        let mut last_c: Option<[f64; 3]> = None;
        for (i, q) in pts.iter().enumerate() {
            let base = [q[0], y(q[0]), q[1], q[2]];
            let c = self.centre(base);
            let phi = c[2].datan2(c[1]).to_degrees();
            let ds = last_c.map_or(0.0, |p| {
                (0..3).map(|k| (c[k] - p[k]).powi(2)).sum::<f64>().sqrt()
            });
            last_c = Some(c);
            let f0 = axis_angle(q[2]);
            // (the upright pose, always allowed; its index off the grid, a run of its own)
            let mut cands = vec![(UPRIGHT, f0)];
            let mut ps = vec![base];
            let target = if free.get(i).copied().unwrap_or(true) {
                let t = self.wanted(base);
                // (the grid in lean, the same at every point: a lean kept along the pass is the
                // same grid line, whatever the pass's own A does)
                let (l0, lt) = (wrapd(f0 - phi), wrapd(t - phi));
                let lo = (l0.min(l0 + wrapd(lt - l0)) - SPREAD_DEG) / STEP_DEG;
                let hi = (l0.max(l0 + wrapd(lt - l0)) + SPREAD_DEG) / STEP_DEG;
                // (from the wanted end toward upright; past the first allowed, [`BAND`] more
                // and no further: the rest are leans no smooth path near the wanted one takes,
                // and each costs drops of the tool)
                let (m0, m1) = (lo.ceil() as i32, hi.floor() as i32);
                let ms: Vec<i32> = if lt >= l0 {
                    (m0..=m1).rev().collect()
                } else {
                    (m0..=m1).collect()
                };
                let mut since: Option<usize> = None;
                for m in ms {
                    if since.is_some_and(|k| k >= BAND) {
                        break;
                    }
                    let f = f0 + wrapd(phi + m as f64 * STEP_DEG - f0);
                    if (f - f0).abs() < 1e-9 {
                        continue;
                    }
                    if let Some(k) = &mut since {
                        *k += 1;
                    }
                    if let Some(p) = self.turned(q[0], c, f, q[2]) {
                        since.get_or_insert(0);
                        cands.push((m, f));
                        ps.push(p);
                    }
                }
                // (in order of angle, the upright one where it falls)
                let mut ord: Vec<usize> = (0..cands.len()).collect();
                ord.sort_by(|&x, &y| cands[x].1.total_cmp(&cands[y].1));
                cands = ord.iter().map(|&k| cands[k]).collect();
                ps = ord.iter().map(|&k| ps[k]).collect();
                t
            } else {
                f0
            };
            ch.push(Choices {
                phi,
                ds,
                target,
                cands,
            });
            poses.push(ps);
        }
        if ch.is_empty() {
            return (Vec::new(), 0);
        }
        let chosen = choose(&ch);
        let f = average(&ch, &chosen);
        let out = pts
            .iter()
            .enumerate()
            .map(|(i, q)| {
                let k = chosen.pick[i];
                let fk = ch[i].cands[k].1;
                if (f[i] - fk).abs() < 1e-9 {
                    return poses[i][k];
                }
                let c = self.centre([q[0], y(q[0]), q[1], q[2]]);
                self.turned(q[0], c, f[i], q[2]).unwrap_or(poses[i][k])
            })
            .collect();
        (out, chosen.splits.len())
    }

    /// The pose at the point `m` (X, tip Z, A) of a pass at `y` that lies `t` of the way from the
    /// point posed `p0` to the one posed `p1`: the lean between theirs, as near it as the part
    /// lets it (halved toward upright where not), else upright at `y`.
    pub fn lean_between(&self, y: f64, m: [f64; 3], p0: Pose4, p1: Pose4, t: f64) -> Pose4 {
        let base = [m[0], y, m[1], m[2]];
        let lean = |p: Pose4| {
            let c = self.centre(p);
            axis_angle(p[3]) - c[2].datan2(c[1]).to_degrees()
        };
        let (l0, l1) = (lean(p0), lean(p1));
        let l = l0 + wrapd(l1 - l0) * t;
        let c = self.centre(base);
        let phi = c[2].datan2(c[1]).to_degrees();
        let f0 = axis_angle(m[2]);
        let mut d = wrapd(phi + l - f0);
        for _ in 0..4 {
            if d.abs() < 1e-6 {
                break;
            }
            if let Some(p) = self.turned(m[0], c, f0 + d, m[2]) {
                return p;
            }
            d *= 0.5;
        }
        base
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pt(phi: f64, ds: f64, target: f64, allowed: &[i32]) -> Choices {
        Choices {
            phi,
            ds,
            target,
            cands: allowed.iter().map(|&m| (m, m as f64 * STEP_DEG)).collect(),
        }
    }

    #[test]
    fn follows_a_steady_target() {
        // the wanted lean 20 degrees all along, every lean allowed: that one everywhere
        let pts: Vec<Choices> = (0..20)
            .map(|i| {
                pt(
                    0.0,
                    if i == 0 { 0.0 } else { 0.25 },
                    20.0,
                    &(-3..=13).collect::<Vec<_>>(),
                )
            })
            .collect();
        let c = choose(&pts);
        assert!(c.splits.is_empty());
        for (i, &k) in c.pick.iter().enumerate() {
            assert_eq!(pts[i].cands[k].1, 20.0, "point {i}");
        }
    }

    #[test]
    fn a_target_that_flips_is_smoothed() {
        // the ladder's flip: the wanted lean 24 degrees, then 0 at every other point (a fillet
        // seam). The chosen lean changes by no more than the cap at each step, and far less than
        // the per-point answer's 24-degree swings in total
        let all: Vec<i32> = (-3..=15).collect();
        let pts: Vec<Choices> = (0..40)
            .map(|i| {
                let t = if i % 2 == 0 { 24.0 } else { 0.0 };
                pt(0.0, if i == 0 { 0.0 } else { 0.25 }, t, &all)
            })
            .collect();
        let c = choose(&pts);
        let f: Vec<f64> = c
            .pick
            .iter()
            .enumerate()
            .map(|(i, &k)| pts[i].cands[k].1)
            .collect();
        let swing: f64 = f.windows(2).map(|w| (w[1] - w[0]).abs()).sum();
        for w in f.windows(2) {
            assert!((w[1] - w[0]).abs() <= cap(0.25) + 1e-9, "{f:?}");
        }
        assert!(swing < 0.25 * 24.0 * 39.0, "total swing {swing}: {f:?}");
        let g = average(&pts, &c);
        let swing2: f64 = g.windows(2).map(|w| (w[1] - w[0]).abs()).sum();
        assert!(swing2 <= swing + 1e-9, "{swing2} > {swing}");
    }

    #[test]
    fn splits_where_nothing_smooth_goes_on() {
        // only upright allowed for 5 points, then only 30 degrees: past the cap, a split
        let mut pts: Vec<Choices> = (0..5)
            .map(|i| pt(0.0, if i == 0 { 0.0 } else { 0.1 }, 0.0, &[0]))
            .collect();
        pts.extend((0..5).map(|_| pt(0.0, 0.1, 30.0, &[15])));
        let c = choose(&pts);
        assert_eq!(c.splits, vec![5]);
        assert!(c.pick.iter().all(|&k| k == 0));
    }

    #[test]
    fn eases_round_a_blocked_lean() {
        // a lean ruled out in the middle of the pass (the shank would meet the next blade there):
        // the path goes round it, within the allowed ones, with no split
        let pts: Vec<Choices> = (0..30)
            .map(|i| {
                let allowed: Vec<i32> = if (12..18).contains(&i) {
                    (-3..=5).collect()
                } else {
                    (-3..=12).collect()
                };
                pt(0.0, if i == 0 { 0.0 } else { 0.25 }, 24.0, &allowed)
            })
            .collect();
        let c = choose(&pts);
        assert!(c.splits.is_empty());
        let f: Vec<f64> = c
            .pick
            .iter()
            .enumerate()
            .map(|(i, &k)| pts[i].cands[k].1)
            .collect();
        for i in 12..18 {
            assert!(f[i] <= 10.0, "{f:?}");
        }
        for w in f.windows(2) {
            assert!((w[1] - w[0]).abs() <= cap(0.25) + 1e-9, "{f:?}");
        }
        let g = average(&pts, &c);
        for i in 12..18 {
            assert!(g[i] <= 10.0 + 1e-9, "{g:?}");
        }
    }

    #[test]
    fn lean_is_off_the_radius() {
        // the same axis angle is a different lean at another angle round the axis: a pass whose
        // centre turns 10 degrees a point with the axis turning with it keeps its lean
        let pts: Vec<Choices> = (0..10)
            .map(|i| {
                let phi = 10.0 * i as f64;
                Choices {
                    phi,
                    ds: if i == 0 { 0.0 } else { 0.5 },
                    target: phi + 20.0,
                    cands: (-5..=20).map(|m| (m, phi + m as f64 * STEP_DEG)).collect(),
                }
            })
            .collect();
        let c = choose(&pts);
        assert!(c.splits.is_empty());
        for (i, &k) in c.pick.iter().enumerate() {
            assert!((pts[i].cands[k].1 - pts[i].phi - 20.0).abs() < 1e-9);
        }
    }

    #[test]
    fn wraps_round() {
        assert!((wrapd(350.0) + 10.0).abs() < 1e-12);
        assert!((wrapd(-190.0) - 170.0).abs() < 1e-12);
    }
}
