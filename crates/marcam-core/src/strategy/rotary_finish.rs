//! Mesh finishing with a radial drop-cutter: rasters along the axis (constant A per pass) or a
//! helix around it.

use crate::det::Det;
use crate::dropcutter::DropCutter;
use crate::job::{FinishPattern, RingSpacing, RotaryFinish};
use crate::toolpath::{Builder, Move};

/// How far a straight move may be off the surface under it: `tol` below it (the surface rising
/// above the move, a gouge), and with `two_sided` (review item C5) also `tol` above it (the
/// surface falling away under the move, which stands off the part and leaves that much) where
/// both its ends are on the surface (within `tol`): a move from a point held up off it on purpose
/// (a lead-in, a stretch kept clear of a wall) is not brought down onto it. A move no longer
/// than [`Chord::SHORTEST`] tolerances is not split for that: a chord that short off by more than
/// `tol` is across a jump in the surface, not round a curve (the tip's path round a convex edge
/// is an arc of the ball's radius), and where the surface is torn, at an end face's edge, every
/// half of it is off again: split down to the depth limit, a move became thousands.
///
/// `keep` (on picked faces): a move is split where the surface falls away only where the new
/// point, `(x, a)` on the surface, is on the picks alone (Mar, 2026-12-17: "An operation should
/// never overmachine into a region thats not picked"; a move between two picked lands over an
/// unpicked groove narrower than a sample step went 0.05 mm down into it). A rise is split as
/// before.
#[derive(Clone, Copy)]
pub(crate) struct Chord<'a> {
    pub tol: f64,
    pub two_sided: bool,
    pub keep: Option<&'a (dyn Fn(f64, f64) -> bool + Sync)>,
}

impl Chord<'_> {
    /// See [`Chord`]: the shortest move split where the surface falls away, in tolerances.
    pub const SHORTEST: f64 = 4.0;

    /// Within `tol` below the surface only (as before C5).
    pub fn below(tol: f64) -> Chord<'static> {
        Chord {
            tol,
            two_sided: false,
            keep: None,
        }
    }
}

/// Emit a straight cut from `p0` to `p1` (`[x, r, a]`), split until the surface under the
/// move stays within `tol` below it (checked at the quarter points), and with
/// [`Chord::two_sided`] within `tol` above it too where both ends are on the surface.
pub(crate) fn refine(
    b: &mut Builder,
    cl: &dyn Fn(f64, f64) -> f64,
    p0: [f64; 3],
    p1: [f64; 3],
    chord: Chord<'_>,
    depth: u32,
    feeds: (f64, f64),
) {
    let tol = chord.tol;
    let at = |t: f64| {
        [
            p0[0] + (p1[0] - p0[0]) * t,
            p0[1] + (p1[1] - p0[1]) * t,
            p0[2] + (p1[2] - p0[2]) * t,
        ]
    };
    // highest surface point found above the straight move
    let mut top = f64::NEG_INFINITY;
    let mut rises = false;
    // (a wall between two of them: split down to it, as three_axis::off_line)
    let (mut off, up) = (0.0f64, (p1[1] - p0[1]).abs());
    let across = (p1[0] - p0[0]).dhypot((p1[2] - p0[2]).to_radians() * p0[1].max(p1[1]));
    // (with two_sided, long enough and both ends on the surface: it falls away more than tol
    // under the move)
    let two = chord.two_sided
        && across.dhypot(up) > Chord::SHORTEST * tol
        && [p0, p1].iter().all(|p| p[1] - cl(p[0], p[2]) <= tol);
    let mut falls = false;
    let mut look = |t: f64| {
        let p = at(t);
        let need = cl(p[0], p[2]);
        top = top.max(need);
        rises |= need > p[1] + tol;
        falls |= two && need < p[1] - tol;
        off = off.max((need - p[1]).abs());
    };
    [0.25, 0.5, 0.75].into_iter().for_each(&mut look);
    if across > 0.02 && up > across {
        // (a steep one's edge can be nearer an end)
        [0.0625, 0.125, 0.875, 0.9375]
            .into_iter()
            .for_each(&mut look);
    }
    let wall = across > 0.02 && up > 4.0 * tol && off > tol.max(0.1 * up);
    // (on picks: not down onto what is not picked, see Chord)
    let falls = falls
        && chord.keep.is_none_or(|k| {
            let m = at(0.5);
            k(m[0], m[2])
        });
    if (rises || falls || wall) && depth < 14 {
        let m = at(0.5);
        let mid = [m[0], cl(m[0], m[2]), m[2]];
        refine(b, cl, p0, mid, chord, depth + 1, feeds);
        refine(b, cl, mid, p1, chord, depth + 1, feeds);
        return;
    }
    if rises {
        // a wall (the surface jumps within a few microns): climb, cross, then descend
        let top = top.max(p0[1]).max(p1[1]);
        b.cut(p0[0], top, p0[2], feeds.0, feeds.1);
        b.cut(p1[0], top, p1[2], feeds.0, feeds.1);
    }
    b.cut(p1[0], p1[1], p1[2], feeds.0, feeds.1);
}

/// X positions just on the low side of every jump in the tool radius (a wall), found at
/// 12 angles and merged within 0.05 mm.
fn wall_feet(cl: &dyn Fn(f64, f64) -> f64, lo: f64, hi: f64) -> Vec<f64> {
    let step = 0.02;
    let n = ((hi - lo) / step).ceil() as usize;
    let mut feet: Vec<f64> = Vec::new();
    for k in 0..12 {
        let a = k as f64 * 30.0;
        for i in 0..n {
            let (xa, xb) = (lo + step * i as f64, (lo + step * (i + 1) as f64).min(hi));
            let (ra, rb) = (cl(xa, a), cl(xb, a));
            if (rb - ra).abs() < 0.1 {
                continue;
            }
            // bisect the jump; keep the low side
            let rising = rb > ra;
            let (mut p, mut q) = (xa, xb);
            for _ in 0..30 {
                let m = 0.5 * (p + q);
                let rm = cl(m, a);
                if (rm - ra).abs() < (rm - rb).abs() {
                    p = m;
                } else {
                    q = m;
                }
            }
            let foot = if rising { p } else { q };
            if !feet.iter().any(|f| (f - foot).abs() < 0.05) {
                feet.push(foot);
            }
        }
    }
    feet.sort_by(|a, b| a.total_cmp(b));
    feet
}

/// The X step of the patterns that advance along the axis (around, spiral, circular): its
/// `stepover_mm`, else its `stepover_deg` as that arc at the largest radius, as `along` reads a
/// `stepover_mm` (op test parts: a flat tool's "around" kept the 3 degrees a new operation has,
/// no `stepover_mm`, and the program failed).
fn x_step(op: &RotaryFinish, r_max: f64) -> Option<f64> {
    op.stepover_mm
        .or_else(|| op.stepover_deg.map(|d| d.to_radians() * r_max))
}

/// The X of each ring of the circular pattern, `x0` to `x1`. With `ring_spacing` constant (the
/// default) they are `step` apart in X, as ever; otherwise `step` apart along the part's surface
/// rather than in X, by the mean (`mean`) or the steepest (`steepest`) slope of the turn.
/// On a slope the surface between two rings is longer than their X step by `sqrt(1 + (dr/dx)^2)`,
/// and the cusp between them grows with it (impeller finishes compared 2026-12-18: circular p50
/// 0.016 mm against 0.007 for line). The part's profile is sampled along X (every half step) at
/// the turn's angles; at each X the surface length per mm of X is `sqrt(1 + slope^2)` (each at
/// most 8), taken as the mean over the angles (`mean`: impeller p50 0.0101 mm for 47% more time) or
/// the largest (`steepest`: p50 0.0077 mm for 3.4 times the time, every blade making the whole
/// ring dense), and the rings are evenly spaced in that arc length. A flat run (a cylinder) is the
/// plain X steps in every case, and the first and last rings stay on `x0` and `x1`.
fn circular_xs(cl: &(dyn Fn(f64, f64) -> f64 + Sync), op: &RotaryFinish, step: f64) -> Vec<f64> {
    let [x0, x1] = op.x_range;
    let len = (x1 - x0).abs();
    let even = |n: usize| -> Vec<f64> {
        (0..=n)
            .map(|i| x0 + (x1 - x0) * i as f64 / n as f64)
            .collect()
    };
    let n_flat = (len / step).ceil().max(1.0) as usize;
    if len < 1e-9 {
        return even(1);
    }
    if op.ring_spacing == RingSpacing::Constant {
        return even(n_flat);
    }
    let steepest = op.ring_spacing == RingSpacing::Steepest;
    let [a0, a1] = op.a_range;
    let sweep = if (a1 - a0).abs() >= 360.0 - 1e-9 {
        360.0
    } else {
        (a1 - a0).abs()
    };
    // (at most 36 angles to a turn, A = 0 and 360 not both)
    let na = ((sweep / op.sample_deg).ceil().max(1.0) as usize).min(36);
    let count = if sweep >= 360.0 - 1e-9 { na } else { na + 1 };
    let angles: Vec<f64> = (0..count)
        .map(|j| a0 + (a1 - a0).signum() * sweep * j as f64 / na as f64)
        .collect();
    let m = ((len / (0.5 * step)).ceil().max(1.0) as usize).min(4000);
    let h = len / m as f64;
    let dir = (x1 - x0).signum();
    let prof = |i: usize| -> Vec<f64> {
        let x = x0 + dir * h * i as f64;
        angles.iter().map(|&a| cl(x, a)).collect()
    };
    // (the rows asked ahead on every core, then read on this thread from the answers)
    let rows: Vec<usize> = (0..=m).collect();
    let ahead = crate::prefetch::ahead(&rows, |&i| {
        prof(i);
    });
    let cum = crate::prefetch::using(ahead, || {
        let mut cum = Vec::with_capacity(m + 1);
        cum.push(0.0f64);
        let mut prev = prof(0);
        for i in 1..=m {
            if crate::budget::over() {
                return None;
            }
            let cur = prof(i);
            let each = prev
                .iter()
                .zip(&cur)
                .map(|(p, c)| ((c - p) / h).dhypot(1.0).min(8.0));
            let f = if steepest {
                each.fold(1.0f64, f64::max)
            } else {
                each.sum::<f64>() / prev.len() as f64
            };
            cum.push(cum[i - 1] + h * f);
            prev = cur;
        }
        Some(cum)
    });
    // (the planning budget gone: the plain X steps, the plan stops at its own check)
    let Some(cum) = cum else {
        return even(n_flat);
    };
    let total = cum[m];
    // (the plain count where the surface is flat, so a cylinder keeps its rings)
    let n = if total <= len * (1.0 + 1e-9) {
        n_flat
    } else {
        (total / step).ceil().max(1.0) as usize
    };
    let mut xs = Vec::with_capacity(n + 1);
    xs.push(x0);
    let mut i = 0usize;
    for k in 1..n {
        let want = total * k as f64 / n as f64;
        while i + 1 < m && cum[i + 1] < want {
            i += 1;
        }
        let t = ((want - cum[i]) / (cum[i + 1] - cum[i]).max(1e-12)).clamp(0.0, 1.0);
        xs.push(x0 + dir * h * (i as f64 + t));
    }
    xs.push(x1);
    xs
}

/// Plan a finishing pass. `r_max` is the part's largest radius (for `stepover_mm` in `along`).
/// Returns the lowest tip radius used.
pub fn rotary_finish(
    b: &mut Builder,
    dc: &DropCutter,
    r_max: f64,
    safe_r: f64,
    op: &RotaryFinish,
) -> Result<f64, String> {
    rotary_finish_on(b, dc, None, r_max, safe_r, op)
}

/// Where the tool rests on the selected faces: dropped on them alone it sits as high as on
/// the whole part (so the contact is theirs), and they are under it at all.
pub(crate) fn on_faces(full: f64, selected: f64, none: f64) -> bool {
    selected > none && selected >= full - 1e-6
}

/// [`on_faces`], and on them only: dropped on the rest of the part beside them (`beside`) it sits
/// lower, so it does not rest on their edge, which the face beside them shares (a ball rolling
/// over a picked blade tip's edge, down the blade's side). See [`crate::faces_and_beside`].
pub(crate) fn on_faces_only(full: f64, selected: f64, beside: f64, none: f64) -> bool {
    on_faces(full, selected, none) && beside < full - 1e-6
}

/// The radius of the ball that stands against a wall beside the picks, for the tools whose tip
/// is one (a ball: its radius; a tapered ball: its tip's, `Cutter::radius` is the shank's).
/// A flat or a bull nose has no ball, and keeps its old test (`SideClear` is a ball's).
pub(crate) fn side_ball(c: crate::dropcutter::Cutter) -> Option<f64> {
    match c {
        crate::dropcutter::Cutter::Ball { radius } => Some(radius),
        crate::dropcutter::Cutter::TaperedBall { tip_radius, .. } => Some(tip_radius),
        _ => None,
    }
}

/// The point next to the boundary between `p` and `q` (one inside, one out), on the inside,
/// to within about 1 um of travel (`len` is the travel from `p` to `q`).
pub(crate) fn boundary<P: Copy>(
    p: P,
    q: P,
    p_inside: bool,
    lerp: &dyn Fn(P, P, f64) -> P,
    inside: &dyn Fn(P) -> bool,
    len: f64,
) -> P {
    let (mut lo, mut hi) = (0.0f64, 1.0f64); // lo on p's side
    let n = ((len.max(1e-9) / 1e-3).dlog2().ceil().max(1.0) as usize).min(40);
    for _ in 0..n {
        let m = 0.5 * (lo + hi);
        if inside(lerp(p, q, m)) == p_inside {
            lo = m;
        } else {
            hi = m;
        }
    }
    lerp(p, q, if p_inside { lo } else { hi })
}

/// [`rotary_finish`] limited to where the tool rests on the faces in `sel` (a drop-cutter on
/// just those faces): elsewhere it lifts to the safe radius.
pub fn rotary_finish_on(
    b: &mut Builder,
    dc: &DropCutter,
    sel: Option<&DropCutter>,
    r_max: f64,
    safe_r: f64,
    op: &RotaryFinish,
) -> Result<f64, String> {
    rotary_finish_picked(b, dc, sel, None, None, r_max, safe_r, op)
}

/// (survey item 2) [`rotary_finish_on`], with `picked` (each of the part's triangles, in the
/// mesh's order: one of the picked faces'): with `on_faces_by = "contact"` the tool is on the faces
/// where the triangle it rests on is picked, or the picked faces alone hold it within the
/// tolerance, and the moves between two such points are tested along their length too; with
/// `two_sided_tolerance` (either way of telling) a move is split where the surface falls away only
/// where the ball rests on them alone (see [`Chord`]).
///
/// `beside` (a ball's or tapered ball's, with picks): the rest of the part beside the picks. The
/// ball is on them only where it also stands [`SideClear`] of it, so no pass ends, links or
/// plunges with its side against an unpicked wall (Mar, 2026-12-17: "An operation should never
/// overmachine into a region thats not picked"; op_sculpt's band, 2.65 mm onto the shoulder).
#[allow(clippy::too_many_arguments)]
pub fn rotary_finish_picked(
    b: &mut Builder,
    dc: &DropCutter,
    sel: Option<&DropCutter>,
    picked: Option<&[bool]>,
    beside: Option<&super::rotary_flowline::Beside<'_>>,
    r_max: f64,
    safe_r: f64,
    op: &RotaryFinish,
) -> Result<f64, String> {
    let floor = op.min_radius.max(0.0);
    let cl = |x: f64, a: f64| dc.radius_at(x, a, floor) + op.leave_radial;
    let [x0, x1] = op.x_range;
    if op.sample_mm <= 0.0 || op.sample_deg <= 0.0 {
        return Err("sample_mm and sample_deg must be > 0".into());
    }
    let first = b.moves.len();
    let tol = op.tolerance.max(1e-4);
    // face selection: cut only where the tool rests on the selected faces, lifting between
    let contact = picked.filter(|_| op.on_faces_by == "contact");
    let walls = beside
        .zip(side_ball(dc.cutter()))
        .map(|(m, ball)| super::rotary_flowline::SideClear::new(m, ball));
    // on the picks (the tool resting on them alone)
    let on_picks = |s: &DropCutter, x: f64, a: f64| match contact {
        None => on_faces(dc.radius_at(x, a, -1.0), s.radius_at(x, a, -1.0), -1.0),
        Some(on) => {
            // (on them only: not where it rests on their edge as high as on the face
            // beside, a ball rolling over the edge down a fillet; see on_faces_only)
            let [mine, rest] = dc.drop_split(x, a, -1.0, on);
            mine > -1.0 && mine > rest + 1e-6
        }
    };
    let wall = |x: f64, a: f64| {
        walls
            .as_ref()
            .and_then(|w| w.blocker(x, 0.0, dc.radius_at(x, a, -1.0), a))
    };
    let clear = |x: f64, a: f64| wall(x, a).is_none();
    let inside = |x: f64, a: f64| sel.is_none_or(|s| on_picks(s, x, a) && clear(x, a));
    // (review item C5) with two_sided_tolerance on picks, a move is split where the surface falls
    // away only where the ball there rests on the picks alone: inside, and higher on them than on
    // the rest of the part (`picked`, which the caller gives with the option on), not on an edge
    // the picks share with an unpicked face (a groove's, narrower than a sample step)
    let only = |x: f64, a: f64| {
        picked.is_none_or(|on| {
            let [mine, rest] = dc.drop_split(x, a, -1.0, on);
            mine > -1.0 && mine > rest + 1e-6
        })
    };
    let keep = |x: f64, a: f64| inside(x, a) && only(x, a);
    let chord = Chord {
        tol,
        two_sided: op.two_sided_tolerance,
        keep: sel.map(|_| &keep as &(dyn Fn(f64, f64) -> bool + Sync)),
    };
    // feed to (x, a), subdividing where the surface rises above the straight move (and with
    // two_sided_tolerance, where it falls away under it)
    let cut = |b: &mut Builder, x: f64, a: f64| {
        let (xs, rs, as_) = (b.x.unwrap_or(x), b.r.unwrap_or(0.0), b.a);
        refine(
            b,
            &cl,
            [xs, rs, as_],
            [x, cl(x, a), a],
            chord,
            0,
            (op.feed, op.plunge_feed),
        );
    };
    // (a point on the picks but with the ball's side against an unpicked wall (a shoulder one
    // ball radius off an end of the X range, or the foot of a wall inside it): held off the
    // wall by a hair, along X and away from it, where the pass still cuts what is up to the
    // wall; lifted only if no such point is clear and on the picks)
    let [xa, xb] = op.x_range;
    let (xlo, xhi) = (xa.min(xb), xa.max(xb));
    let held = |x: f64, a: f64| -> f64 {
        let Some(s) = sel else {
            return x;
        };
        let Some(q) = wall(x, a).filter(|_| on_picks(s, x, a)) else {
            return x;
        };
        let away = if q[0] > x { -1.0 } else { 1.0 };
        [0.025, 0.04, 0.07, 0.1]
            .iter()
            .flat_map(|d| [x + away * d, x - away * d])
            .find(|&x2| x2 >= xlo && x2 <= xhi && on_picks(s, x2, a) && clear(x2, a))
            .unwrap_or(x)
    };
    let lifted = std::cell::Cell::new(false);
    let last = std::cell::Cell::new(None::<(f64, f64)>);
    // (whole turns taken off the pattern's angle: back on the faces, the tool comes down at the
    // nearest turn of where it is, not on round the turn the pattern went in the air. A helix
    // over faces 27 degrees wide rapided on 333 degrees a turn, 68 turns of A in a 15 min
    // program, 12:44 of it rapids)
    let off = std::cell::Cell::new(0.0f64);
    let lerp =
        |p: (f64, f64), q: (f64, f64), t: f64| (p.0 + (q.0 - p.0) * t, p.1 + (q.1 - p.1) * t);
    let in_p = |p: (f64, f64)| inside(p.0, p.1);
    let go = |b: &mut Builder, x: f64, a: f64| {
        let x = held(x, a);
        if sel.is_none() {
            cut(b, x, a);
            return;
        }
        let prev = last.replace(Some((x, a)));
        let span = |p: (f64, f64)| (x - p.0).abs() + r_max * (a - p.1).to_radians().abs();
        match (lifted.get(), inside(x, a)) {
            (false, true) => {
                // (contact: the move tested along its length, about every 0.2 mm: off the
                // faces between, up over that stretch)
                let gap = prev.filter(|_| contact.is_some()).and_then(|p| {
                    let n = (span(p) / 0.2).ceil().min(200.0) as usize;
                    let at = |k: usize| lerp(p, (x, a), k as f64 / n as f64);
                    let out0 = (1..n).find(|&k| !in_p(at(k)))?;
                    let out1 = (out0..n).rev().find(|&k| !in_p(at(k)))?;
                    Some((at(out0 - 1), at(out0), at(out1), at(out1 + 1)))
                });
                match gap {
                    None => cut(b, x, a - off.get()),
                    Some((i0, o0, o1, i1)) => {
                        let e = boundary(i0, o0, true, &lerp, &in_p, span(i0) + 0.2);
                        cut(b, e.0, e.1 - off.get());
                        b.rapid_r(safe_r);
                        let f = boundary(o1, i1, false, &lerp, &in_p, 0.2);
                        // (down at the turn of it nearest the tool, as back on the faces below)
                        let turns = ((f.1 - off.get() - b.a) / 360.0).round();
                        off.set(off.get() + 360.0 * turns);
                        let fa = f.1 - off.get();
                        b.rapid(Some(f.0), None, Some(fa));
                        b.plunge(cl(f.0, fa), op.plunge_feed);
                        cut(b, x, a - off.get());
                    }
                }
            }
            (true, false) => {}
            (false, false) => {
                // leaving the faces: cut to their edge, then up
                if let Some(p) = prev {
                    let e = boundary(p, (x, a), true, &lerp, &in_p, span(p));
                    cut(b, e.0, e.1 - off.get());
                }
                b.rapid_r(safe_r);
                lifted.set(true);
            }
            (true, true) => {
                // back on them: down at their edge, at the turn of it nearest the tool
                let e = prev.map_or((x, a), |p| {
                    boundary(p, (x, a), false, &lerp, &in_p, span(p))
                });
                let turns = ((e.1 - off.get() - b.a) / 360.0).round();
                off.set(off.get() + 360.0 * turns);
                let ea = e.1 - off.get();
                b.rapid_r(safe_r);
                b.rapid(Some(e.0), None, Some(ea));
                b.plunge(cl(e.0, ea), op.plunge_feed);
                lifted.set(false);
                cut(b, x, a - off.get());
            }
        }
    };
    // the lead-in: down to `lead_in` above the surface a little before `a` (at 15 degrees
    // along the turn), then onto it turning (the move never goes below the surface)
    let lead_deg = |x: f64, a: f64| {
        let r = cl(x, a).max(0.5);
        (op.lead_in / 15f64.to_radians().dtan() / r).to_degrees()
    };
    let onto = |b: &mut Builder, x: f64, a: f64, dir: f64| {
        if op.lead_in > 0.0 {
            let a0 = a - dir * lead_deg(x, a);
            b.rapid(Some(x), None, Some(a0));
            b.plunge(cl(x, a0) + op.lead_in, op.plunge_feed);
            cut(b, x, a);
        } else {
            b.rapid(Some(x), None, Some(a));
            b.plunge(cl(x, a), op.plunge_feed);
        }
    };
    // the first point of a pass: from the safe radius
    let start = |b: &mut Builder, x: f64, a: f64| {
        b.rapid_r(safe_r);
        if sel.is_none() {
            onto(b, x, a, 1.0);
        } else {
            lifted.set(true);
            last.set(None);
            go(b, x, a);
        }
    };
    // (on every core: the passes' answers asked ahead, see crate::prefetch)
    let ring_xs: Vec<f64> = match x_step(op, r_max).filter(|s| *s > 0.0) {
        Some(step) if op.pattern == FinishPattern::Circular => circular_xs(&cl, op, step),
        _ => Vec::new(),
    };
    let ahead = if sel.is_none() && crate::prefetch::can() {
        refine_ahead(
            &cl,
            &targets(op, r_max, &ring_xs),
            chord,
            (op.feed, op.plunge_feed),
        )
    } else {
        Default::default()
    };
    crate::prefetch::using(ahead, || -> Result<(), String> {
        match op.pattern {
            FinishPattern::Circular => {}
            FinishPattern::Along | FinishPattern::Line => {
                let step = match (op.stepover_deg, op.stepover_mm) {
                    (Some(d), _) => d,
                    (None, Some(mm)) => (mm / r_max.max(1e-9)).to_degrees(),
                    (None, None) => return Err("line needs stepover_deg or stepover_mm".into()),
                };
                if step <= 0.0 {
                    return Err("stepover must be > 0".into());
                }
                let [a0, a1] = op.a_range;
                let span = a1 - a0;
                let angles: Vec<f64> = if span.abs() >= 360.0 - 1e-9 {
                    let n = (360.0 / step).ceil().max(1.0) as usize;
                    (0..n)
                        .map(|i| a0 + span.signum() * 360.0 * i as f64 / n as f64)
                        .collect()
                } else {
                    let n = (span.abs() / step).ceil() as usize + 1;
                    (0..n)
                        .map(|i| a0 + span * i as f64 / (n - 1).max(1) as f64)
                        .collect()
                };
                let m = ((x1 - x0).abs() / op.sample_mm).ceil().max(1.0) as usize;
                let xs: Vec<f64> = (0..=m)
                    .map(|i| x0 + (x1 - x0) * i as f64 / m as f64)
                    .collect();
                start(b, xs[0], angles[0]);
                for (i, &a) in angles.iter().enumerate() {
                    if crate::budget::over() {
                        break;
                    }
                    let forward = i % 2 == 0;
                    let mut pass: Vec<f64> = if forward {
                        xs.clone()
                    } else {
                        xs.iter().rev().copied().collect()
                    };
                    // (contact: a pass that starts or ends off the faces, the tool at the X
                    // range's end resting on their edge as high as on the face beside, runs from
                    // their edge to their edge, and the step to the next pass is made there,
                    // on them: not a lift and a plunge at each end of every pass)
                    if contact.is_some() {
                        let on: Vec<bool> = pass.iter().map(|&x| inside(x, a)).collect();
                        if let (Some(f), Some(l)) =
                            (on.iter().position(|&v| v), on.iter().rposition(|&v| v))
                        {
                            let edge = |i: usize, o: usize| {
                                let len = (pass[i] - pass[o]).abs();
                                boundary((pass[i], a), (pass[o], a), true, &lerp, &in_p, len).0
                            };
                            let mut trimmed = Vec::with_capacity(l - f + 3);
                            if f > 0 {
                                trimmed.push(edge(f, f - 1));
                            }
                            trimmed.extend_from_slice(&pass[f..=l]);
                            if l + 1 < pass.len() {
                                trimmed.push(edge(l, l + 1));
                            }
                            pass = trimmed;
                        }
                    }
                    for &x in &pass {
                        if crate::budget::over() {
                            break;
                        }
                        go(b, x, a);
                    }
                    if let Some(&next) = angles.get(i + 1) {
                        let x_end = *pass.last().unwrap();
                        let k = ((next - a).abs() / op.sample_deg).ceil().max(1.0) as usize;
                        for j in 1..=k {
                            go(b, x_end, a + (next - a) * j as f64 / k as f64);
                        }
                    }
                }
                b.rapid_r(safe_r);
            }
            FinishPattern::Around | FinishPattern::Spiral => {
                let step = x_step(op, r_max)
                    .ok_or("spiral needs stepover_mm or stepover_deg (X advance per turn)")?;
                if step <= 0.0 {
                    return Err("stepover_mm must be > 0".into());
                }
                let a0 = op.a_range[0];
                let n_rev = (360.0 / op.sample_deg).ceil() as usize;
                let seg = 360.0 / n_rev as f64;
                // the helix's angle (the tool's while it cuts; kept going while it is lifted)
                let mut at = a0;
                start(b, x0, a0);
                for _ in 0..n_rev {
                    at += seg;
                    go(b, x0, at);
                }
                let len = (x1 - x0).abs();
                if len > 1e-9 {
                    let n = ((len / step * 360.0 / seg).ceil() as usize).max(1);
                    let da = 360.0 * len / step / n as f64;
                    for i in 1..=n {
                        let x = x0 + (x1 - x0) * i as f64 / n as f64;
                        at += da;
                        go(b, x, at);
                    }
                }
                for _ in 0..n_rev {
                    at += seg;
                    go(b, x1, at);
                }
                b.rapid_r(safe_r);
                if op.clean_walls {
                    // A helix reaches the foot of a wall at only one angle per turn, leaving a
                    // strip as wide as the stepover; finish each wall foot with a full turn.
                    for xw in wall_feet(&cl, x0.min(x1), x0.max(x1)) {
                        if sel.is_none() {
                            let a = b.a;
                            b.rapid_r(safe_r);
                            b.rapid_x(xw);
                            if op.lead_in > 0.0 {
                                onto(b, xw, a, 1.0);
                            } else {
                                b.plunge(cl(xw, a), op.plunge_feed);
                            }
                            for k in 1..=n_rev {
                                cut(b, xw, a + seg * k as f64);
                            }
                        } else {
                            start(b, xw, at);
                            for k in 1..=n_rev {
                                go(b, xw, at + seg * k as f64);
                            }
                            at += seg * n_rev as f64;
                        }
                        b.rapid_r(safe_r);
                    }
                }
            }
        }
        // (Rotary parallel's "circular") rings round the axis at fixed X, `stepover_mm` apart in
        // X: a full turn each, the A axis going on round; or across `a_range`, back and forth.
        // From ring to ring along X at the angle it ended at.
        if op.pattern == FinishPattern::Circular {
            let step = x_step(op, r_max)
                .ok_or("circular needs stepover_mm or stepover_deg (X between the rings)")?;
            if step <= 0.0 {
                return Err("stepover_mm must be > 0".into());
            }
            let xs = &ring_xs;
            if xs.is_empty() {
                return Err("circular: no rings (check x_range and stepover_mm)".into());
            }
            let [a0, a1] = op.a_range;
            let full = (a1 - a0).abs() >= 360.0 - 1e-9;
            let sweep = if full { 360.0 } else { (a1 - a0).abs() };
            let k = (sweep / op.sample_deg).ceil().max(1.0) as usize;
            let mut at = a0;
            start(b, xs[0], a0);
            for (i, &x) in xs.iter().enumerate() {
                if crate::budget::over() {
                    break;
                }
                if i > 0 {
                    let from = xs[i - 1];
                    let m = ((x - from).abs() / op.sample_mm).ceil().max(1.0) as usize;
                    for j in 1..=m {
                        go(b, from + (x - from) * j as f64 / m as f64, at);
                    }
                }
                let to = if full {
                    at + 360.0 * (a1 - a0).signum()
                } else if i % 2 == 0 {
                    a1
                } else {
                    a0
                };
                let from = at;
                for j in 1..=k {
                    go(b, x, from + (to - from) * j as f64 / k as f64);
                }
                at = to;
            }
            b.rapid_r(safe_r);
        }
        Ok(())
    })?;
    let r_min = b.moves[first..]
        .iter()
        .filter_map(|m| match m {
            Move::Cut { r, .. } | Move::Plunge { r, .. } => Some(*r),
            _ => None,
        })
        .fold(f64::INFINITY, f64::min);
    Ok(r_min)
}

/// The points (X, A) the passes of `op` go to one after another, as [`rotary_finish_on`] plans
/// them over the whole part (no faces picked, no wall feet): what to ask ahead.
fn targets(op: &RotaryFinish, r_max: f64, xs: &[f64]) -> Vec<(f64, f64)> {
    let [x0, x1] = op.x_range;
    let mut pts = Vec::new();
    match op.pattern {
        FinishPattern::Circular => {
            if xs.is_empty() {
                return pts;
            }
            let [a0, a1] = op.a_range;
            let full = (a1 - a0).abs() >= 360.0 - 1e-9;
            let sweep = if full { 360.0 } else { (a1 - a0).abs() };
            let k = (sweep / op.sample_deg).ceil().max(1.0) as usize;
            let mut at = a0;
            pts.push((xs[0], a0));
            for (i, &x) in xs.iter().enumerate() {
                if i > 0 {
                    let from = xs[i - 1];
                    let m = ((x - from).abs() / op.sample_mm).ceil().max(1.0) as usize;
                    for j in 1..=m {
                        pts.push((from + (x - from) * j as f64 / m as f64, at));
                    }
                }
                let to = if full {
                    at + 360.0 * (a1 - a0).signum()
                } else if i % 2 == 0 {
                    a1
                } else {
                    a0
                };
                let from = at;
                for j in 1..=k {
                    pts.push((x, from + (to - from) * j as f64 / k as f64));
                }
                at = to;
            }
        }
        FinishPattern::Along | FinishPattern::Line => {
            let step = match (op.stepover_deg, op.stepover_mm) {
                (Some(d), _) => d,
                (None, Some(mm)) => (mm / r_max.max(1e-9)).to_degrees(),
                (None, None) => return pts,
            };
            if step <= 0.0 {
                return pts;
            }
            let [a0, a1] = op.a_range;
            let span = a1 - a0;
            let angles: Vec<f64> = if span.abs() >= 360.0 - 1e-9 {
                let n = (360.0 / step).ceil().max(1.0) as usize;
                (0..n)
                    .map(|i| a0 + span.signum() * 360.0 * i as f64 / n as f64)
                    .collect()
            } else {
                let n = (span.abs() / step).ceil() as usize + 1;
                (0..n)
                    .map(|i| a0 + span * i as f64 / (n - 1).max(1) as f64)
                    .collect()
            };
            let m = ((x1 - x0).abs() / op.sample_mm).ceil().max(1.0) as usize;
            let xs: Vec<f64> = (0..=m)
                .map(|i| x0 + (x1 - x0) * i as f64 / m as f64)
                .collect();
            for (i, &a) in angles.iter().enumerate() {
                let pass: Vec<f64> = if i % 2 == 0 {
                    xs.clone()
                } else {
                    xs.iter().rev().copied().collect()
                };
                pts.extend(pass.iter().map(|&x| (x, a)));
                if let Some(&next) = angles.get(i + 1) {
                    let x_end = *pass.last().expect("a pass has points");
                    let k = ((next - a).abs() / op.sample_deg).ceil().max(1.0) as usize;
                    for j in 1..=k {
                        pts.push((x_end, a + (next - a) * j as f64 / k as f64));
                    }
                }
            }
        }
        FinishPattern::Around | FinishPattern::Spiral => {
            let Some(step) = x_step(op, r_max).filter(|s| *s > 0.0) else {
                return pts;
            };
            let a0 = op.a_range[0];
            let n_rev = (360.0 / op.sample_deg).ceil() as usize;
            let seg = 360.0 / n_rev as f64;
            let mut at = a0;
            pts.push((x0, a0));
            for _ in 0..n_rev {
                at += seg;
                pts.push((x0, at));
            }
            let len = (x1 - x0).abs();
            if len > 1e-9 {
                let n = ((len / step * 360.0 / seg).ceil() as usize).max(1);
                let da = 360.0 * len / step / n as f64;
                for i in 1..=n {
                    at += da;
                    pts.push((x0 + (x1 - x0) * i as f64 / n as f64, at));
                }
            }
            for _ in 0..n_rev {
                at += seg;
                pts.push((x1, at));
            }
        }
    }
    pts
}

/// The answers of feed moves to `pts` one after another (each split by [`refine`]), asked
/// ahead on every core in pieces, each from the point before it ([`crate::prefetch`]).
pub(crate) fn refine_ahead(
    cl: &(dyn Fn(f64, f64) -> f64 + Sync),
    pts: &[(f64, f64)],
    chord: Chord<'_>,
    feeds: (f64, f64),
) -> crate::prefetch::Answers {
    const PIECE: usize = 128;
    let starts: Vec<usize> = (0..pts.len()).step_by(PIECE).collect();
    crate::prefetch::ahead(&starts, |&s| {
        let mut b = Builder::new();
        let (x, a) = pts[s.saturating_sub(1)];
        (b.x, b.r, b.a) = (Some(x), Some(cl(x, a)), a);
        for &(x, a) in &pts[s..(s + PIECE).min(pts.len())] {
            let p0 = [b.x.unwrap_or(x), b.r.unwrap_or(0.0), b.a];
            refine(&mut b, cl, p0, [x, cl(x, a), a], chord, 0, feeds);
        }
    })
}
