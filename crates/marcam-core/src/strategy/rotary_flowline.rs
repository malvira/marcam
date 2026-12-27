//! Rotary flowline (morph): passes that follow the channels between the part's walls, A and X
//! together. At each X, a channel is a stretch round the axis where the part (the tool's
//! drop-cutter surface) stays within `wall_height` of its lowest at that X; channels are
//! followed from X to X by their overlap. A pass keeps a fixed fraction of the way across
//! its channel (morphing from one wall's line to the other's), its tip on the surface; the
//! passes a stepover apart across the channel's floor, one after the other without leaving
//! the channel (Mar's impeller: the blade channels finished with far fewer retracts than
//! rasters along X).

use super::facing::{Facing, Pose4, Pt};
use super::rotary_finish::{boundary, on_faces_only, refine, Chord};
use super::rotary_wall::{descent_feed, upright, MAX_DA};
use crate::det::Det;
use crate::dropcutter::{DropCutter, OffsetDrop};
use crate::job::{
    CutDirection, FilletFind, FlowSides, FlowSpan, Lean, PassSpacing, RotaryFlowline, SideY,
};
use crate::left3d::Near;
use crate::toolpath::{Builder, Move};

/// Angular resolution of the channel search (degrees).
pub const SEARCH_DEG: f64 = 0.5;
/// The most a channel's middle moves round from one X sample to the next (degrees).
const MAX_SHIFT: f64 = 15.0;

/// Where the flowline's own planning ends in the operation's progress (per mille): the shank
/// reach check that follows (`flowline_reach`, `lib.rs`) tells the last fifth, so the wheel never
/// goes back.
const PLAN_END: usize = 800;
/// Where its surface sampling ends (per mille), all sides' together.
const SURFACE_END: usize = 280;

/// One channel: at each X sample it is in, its angular extent `[lo, hi]` (degrees,
/// unwrapped so that hi > lo and successive samples join up).
#[derive(Debug, Clone)]
pub struct Channel {
    pub xs: Vec<f64>,
    pub lo: Vec<f64>,
    pub hi: Vec<f64>,
}

/// The stretches round the axis (degrees) where `row` (the surface at angles `SEARCH_DEG`
/// apart) is within `wall` of its lowest: circular, as `[start, end]` with end > start.
fn low_runs(row: &[f64], wall: f64) -> Vec<[f64; 2]> {
    let floor = row.iter().copied().fold(f64::INFINITY, f64::min);
    runs_below(row, floor + wall)
}

/// The stretches round the axis (degrees) where `row` is at or below `thr` (none: all
/// above; `[0, 360]`: all below).
fn runs_below(row: &[f64], thr: f64) -> Vec<[f64; 2]> {
    let n = row.len();
    let low: Vec<bool> = row.iter().map(|&r| r <= thr).collect();
    if low.iter().all(|&l| l) {
        return vec![[0.0, 360.0]];
    }
    if !low.iter().any(|&l| l) {
        return Vec::new();
    }
    // start from a high sample so no run wraps over the start
    let s = low.iter().position(|&l| !l).expect("one is high");
    let mut runs = Vec::new();
    let mut start: Option<usize> = None;
    for k in 1..=n {
        let i = (s + k) % n;
        match (low[i], start) {
            (true, None) => start = Some(s + k),
            (false, Some(b)) => {
                // (each end where the surface crosses the wall's foot, between the samples:
                // a pass following a twisting channel turns smoothly)
                let cross = |lo_i: usize, hi_i: usize| {
                    let (p, q) = (row[lo_i % n], row[hi_i % n]);
                    if (q - p).abs() < 1e-12 {
                        0.5
                    } else {
                        ((thr - p) / (q - p)).clamp(0.0, 1.0)
                    }
                };
                let e = s + k - 1;
                let start_at = (b - 1) as f64 + cross(b - 1, b);
                let end_at = e as f64 + cross(e, e + 1);
                runs.push([start_at * SEARCH_DEG, end_at * SEARCH_DEG]);
                start = None;
            }
            _ => {}
        }
    }
    runs
}

/// Each low stretch widened to the middle of the walls on either side of it: from one
/// wall's top to the next's (circular; `runs` in order round the axis).
fn sectors(runs: &[[f64; 2]]) -> Vec<[f64; 2]> {
    let k = runs.len();
    (0..k)
        .map(|i| {
            let prev_end = if i == 0 {
                runs[k - 1][1] - 360.0
            } else {
                runs[i - 1][1]
            };
            let next_start = if i + 1 == k {
                runs[0][0] + 360.0
            } else {
                runs[i + 1][0]
            };
            [
                0.5 * (prev_end + runs[i][0]),
                0.5 * (runs[i][1] + next_start),
            ]
        })
        .collect()
}

/// The channels over `xs`: each X's low stretches (with `sector`, each widened to the walls'
/// tops either side), joined to the last X's by overlap.
pub fn channels(cl: &dyn Fn(f64, f64) -> f64, xs: &[f64], wall: f64, sector: bool) -> Vec<Channel> {
    channels_by(cl, xs, sector, &|row| low_runs(row, wall))
}

/// The channels at one radius `level` over `xs`: where the tool's tip at that radius stands
/// clear of the part, between the walls that rise above it. Their edges are where the tool
/// at that radius touches a wall (a waterline on it).
pub fn channels_at(cl: &dyn Fn(f64, f64) -> f64, xs: &[f64], level: f64) -> Vec<Channel> {
    channels_by(cl, xs, false, &|row| runs_below(row, level))
}

fn channels_by(
    cl: &dyn Fn(f64, f64) -> f64,
    xs: &[f64],
    sector: bool,
    runs_of: &dyn Fn(&[f64]) -> Vec<[f64; 2]>,
) -> Vec<Channel> {
    let n = (360.0 / SEARCH_DEG).round() as usize;
    let mut done: Vec<Channel> = Vec::new();
    let mut open: Vec<Channel> = Vec::new();
    for &x in xs {
        let row: Vec<f64> = (0..n).map(|k| cl(x, k as f64 * SEARCH_DEG)).collect();
        let mut runs = runs_of(&row);
        if sector && !(runs.len() == 1 && runs[0][1] - runs[0][0] >= 360.0 - 1e-9) {
            runs.sort_by(|p, q| p[0].total_cmp(&q[0]));
            runs = sectors(&runs);
        }
        // (no walls at this X, low all round, or none low: no channel; the impeller's hub in
        // front of its blades)
        if runs.is_empty() || (runs.len() == 1 && runs[0][1] - runs[0][0] >= 360.0 - 1e-9) {
            done.append(&mut open);
            continue;
        }
        let mut next: Vec<Channel> = Vec::new();
        let mut taken = vec![false; open.len()];
        for run in runs {
            // the open channel it overlaps (its angle shifted by whole turns to meet it)
            let found = open.iter().enumerate().find_map(|(k, c)| {
                if taken[k] {
                    return None;
                }
                let (plo, phi) = (*c.lo.last()?, *c.hi.last()?);
                let mid = 0.5 * (plo + phi);
                let shift = ((mid - 0.5 * (run[0] + run[1])) / 360.0).round() * 360.0;
                let (lo, hi) = (run[0] + shift, run[1] + shift);
                // (the same channel: overlapping, moved round and grown or shrunk only a
                // little; else a wall ends or begins here and the pass would jump across it)
                let moved = (0.5 * (lo + hi) - mid).abs();
                let ratio = (hi - lo) / (phi - plo).max(1e-9);
                (lo <= phi && hi >= plo && moved <= MAX_SHIFT && (0.5..=2.0).contains(&ratio))
                    .then_some((k, lo, hi))
            });
            match found {
                Some((k, lo, hi)) => {
                    taken[k] = true;
                    let mut c = open[k].clone();
                    c.xs.push(x);
                    c.lo.push(lo);
                    c.hi.push(hi);
                    next.push(c);
                }
                None => next.push(Channel {
                    xs: vec![x],
                    lo: vec![run[0]],
                    hi: vec![run[1]],
                }),
            }
        }
        for (k, c) in open.into_iter().enumerate() {
            if !taken[k] {
                done.push(c);
            }
        }
        open = next;
    }
    done.extend(open);
    done.retain(|c| c.xs.len() >= 2);
    done
}

/// Where a channel goes on past a blade's end, off the axis (`off`): the edge wrap's ends inside
/// it, as (its index, the way the end looks along X) beside the channel's own two. A ball's radius
/// past a blade's end face, where whether the ball touches the face turns on the last bit, the
/// channel's floor (its low stretch at `wall` over the lowest of the row, `row_at`) shrinks to a
/// sliver or a few, and the channel, widened from one wall's top to the next, can go on across it
/// to the one past the end, or end there: like blades were wrapped or not by those last bits. Each
/// stretch of steps where the floor grows or shrinks more than twice (as a channel's own span may
/// not, `channels_by`) is taken as the channel's end there: the last X before it looking along +X,
/// the first after it looking along -X, as for a channel that ends there; not one that reaches
/// the channel's own first or last X, whose end is the channel's own. Passes are not changed.
fn ends_within<'a>(
    c: &Channel,
    row_at: &dyn Fn(f64) -> &'a [f64],
    wall: f64,
    off: &dyn Fn(f64) -> bool,
) -> Vec<(usize, f64)> {
    let floor = |k: usize| -> Option<f64> {
        let (lo, hi) = (c.lo[k], c.hi[k]);
        let mid = 0.5 * (lo + hi);
        let mut runs = low_runs(row_at(c.xs[k]), wall);
        runs.sort_by(|p, q| p[0].total_cmp(&q[0]));
        runs.iter()
            .map(|r| {
                let shift = ((mid - 0.5 * (r[0] + r[1])) / 360.0).round() * 360.0;
                (r[0] + shift, r[1] + shift)
            })
            .find(|&(a, b)| 0.5 * (a + b) >= lo && 0.5 * (a + b) <= hi)
            .map(|(a, b)| b - a)
    };
    let n = c.xs.len();
    let ws: Vec<Option<f64>> = (0..n).map(floor).collect();
    let jumps: Vec<bool> = (1..n)
        .map(|k| {
            off(c.xs[k - 1])
                && off(c.xs[k])
                && matches!((ws[k - 1], ws[k]), (Some(a), Some(b))
                    if !(0.5..=2.0).contains(&(b / a.max(1e-9))))
        })
        .collect();
    let mut out = Vec::new();
    let mut k = 0;
    while k < jumps.len() {
        if !jumps[k] {
            k += 1;
            continue;
        }
        let first = k;
        while k < jumps.len() && jumps[k] {
            k += 1;
        }
        // (steps first..k jump: X first is the last before, k the first after. A stretch that
        // reaches the channel's own first or last X is at its own end, wrapped there already:
        // not again, a grid step off)
        if first > 0 && k < n - 1 {
            out.push((first, 1.0));
            out.push((k, -1.0));
        }
    }
    out
}

const NOT_ON_PICKS: &str =
    "rotary flowline: no pass touches the picked faces (its channels, X range and blade sides), nothing to finish";

/// Plan the flowline passes (with `sel`, the picked faces and the rest of the part beside them
/// ([`crate::faces_and_beside`]): only where the tool rests on the picks alone, up between).
/// Returns the lowest tip radius used.
pub fn rotary_flowline(
    b: &mut Builder,
    dc: &DropCutter,
    sel: Option<(&DropCutter, &DropCutter, &Beside)>,
    rest: Option<&DropCutter>,
    safe_r: f64,
    op: &RotaryFlowline,
) -> Result<f64, String> {
    if op.stepover_mm <= 0.0 || op.sample_mm <= 0.0 {
        return Err("stepover_mm and sample_mm must be > 0".into());
    }
    for (name, v) in [
        ("lead_in_mm", op.lead_in_mm),
        ("pencil_lead_in_mm", op.pencil_lead_in_mm),
    ] {
        if !(crate::job::LEAD_IN_MIN..=crate::job::LEAD_IN_MAX).contains(&v) {
            return Err(format!(
                "{name} must be between {} and {} mm",
                crate::job::LEAD_IN_MIN,
                crate::job::LEAD_IN_MAX
            ));
        }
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
    let sector = op.span == FlowSpan::Sector;
    // (the surface sampled round the axis, X by X, as the channels are found: seconds on a fine
    // part, told row by row)
    let per_row = (360.0 / SEARCH_DEG).round() as usize;
    let sampled = std::cell::Cell::new(0usize);
    let cl_told = |x: f64, a: f64| {
        let k = sampled.get();
        if k.is_multiple_of(per_row) {
            crate::phase_step("surface", k / per_row, xs.len());
        }
        sampled.set(k + 1);
        cl(x, a)
    };
    // (about a third of the flowline's own share on the small impeller)
    crate::step_span(Some((0, SURFACE_END)));
    // (on every core: the rows asked ahead, see crate::prefetch)
    let rows = crate::prefetch::ahead(&xs, |&x| {
        (0..per_row).for_each(|k| {
            cl(x, k as f64 * SEARCH_DEG);
        })
    });
    let chans = crate::prefetch::using(rows, || {
        channels(&cl_told, &xs, op.wall_height.max(0.0), sector)
    });
    crate::step_span(None);
    if chans.is_empty() {
        b.warnings.push(
            "rotary flowline: no channel between walls in its X range, nothing to follow".into(),
        );
        return Ok(f64::INFINITY);
    }
    let first = b.moves.len();
    let tol = op.tolerance.max(1e-4);
    let feeds = (op.feed, op.plunge_feed);
    // the picked faces: cut only where the tool rests on them, up at their edge and down at it
    // again (as rotary finishing: see rotary_finish_on)
    type P = (f64, f64);
    // (rest finishing: and only where this tool's tip goes lower than the bigger ball's could, by
    // more than what a rest finish leaves)
    // (Mar: "flowline ... still machines down off the picked face": on the picks alone, not on
    // their edge, which the face beside them shares: a ball rolling over it, down the blade's side)
    // (Mar, 2026-12-17: "An operation should never overmachine into a region thats not
    // picked") and not where an unpicked face stands beside the ball, against its side: a pass
    // ended touching the wall at the picks' edge and its lift, its link and the next plunge
    // ran down that wall (a hub picked: the end shoulder, a blade's end face)
    // (the side check models the tip's ball: a ball's own radius, a tapered ball's tip radius,
    // not the shank's, which would be a sphere far too big and cost picked coverage. A flat, a
    // bull nose or a cone over the axis has no ball to model, and its side is not checked here:
    // the picks themselves and the pick checker, `marcam check-picks`, are what hold it)
    let tip_ball = match dc.cutter() {
        crate::dropcutter::Cutter::Ball { radius } => Some(radius),
        crate::dropcutter::Cutter::TaperedBall { tip_radius, .. } => Some(tip_radius),
        _ => None,
    };
    let walls = sel.and_then(|(_, _, m)| tip_ball.map(|b| SideClear::new(m, b)));
    let [xa, xb] = op.x_range;
    let (xlo, xhi) = (xa.min(xb), xa.max(xb));
    // on the picks (the tool resting on them alone), whatever stands beside its side
    let on_picks = |p: P| {
        sel.is_none_or(|(s, by, _)| {
            let full = dc.radius_at(p.0, p.1, -1.0);
            on_faces_only(
                full,
                s.radius_at(p.0, p.1, -1.0),
                by.radius_at(p.0, p.1, -1.0),
                -1.0,
            )
        }) && rest.is_none_or(|g| {
            dc.radius_at(p.0, p.1, -1.0)
                < g.radius_at(p.0, p.1, -1.0) - super::three_axis::REST_FINISH_MIN
        })
    };
    // (the ball's side clear of the unpicked faces beside the picks)
    let side_clear = |p: P| {
        walls
            .as_ref()
            .is_none_or(|w| w.clear(p.0, 0.0, dc.radius_at(p.0, p.1, -1.0), p.1))
    };
    let on = |p: P| on_picks(p) && side_clear(p);
    // (review item C5) with two_sided_tolerance, on picks (or resting finishing) a move is split
    // where the surface falls away only where the new point is on them (`on`: on the picks alone,
    // not on an edge they share with an unpicked face), see Chord
    let keep = |x: f64, a: f64| on((x, a));
    let chord = Chord {
        tol,
        two_sided: op.two_sided_tolerance,
        keep: (sel.is_some() || rest.is_some())
            .then_some(&keep as &(dyn Fn(f64, f64) -> bool + Sync)),
    };
    let cut = |b: &mut Builder, x: f64, a: f64| {
        let p0 = [b.x.unwrap_or(x), b.r.unwrap_or(cl(x, a)), b.a];
        refine(b, &cl, p0, [x, cl(x, a), a], chord, 0, feeds);
    };
    // (a point on the picks with the ball's side against an unpicked wall (the last pass beside a
    // blade's root) is held off it, round A, to just clear of the wall, where the pass still
    // cuts what is up to it; only a point with no such place near it is left for `on` to lift)
    let held = |p: P| -> P {
        if walls.is_none() || side_clear(p) || !on_picks(p) {
            return p;
        }
        let r = cl(p.0, p.1).max(0.5);
        let deg = |mm: f64| (mm / r).to_degrees();
        // (the smallest step, round A either way or along X (a wall facing along it: a blade's
        // end, a shoulder, a ball's radius from a pass's end) that is on and clear, then
        // bisected down to a hair)
        for mm in [0.01, 0.02, 0.04, 0.08, 0.16, 0.32] {
            for (dx, da) in [(0.0, deg(mm)), (0.0, -deg(mm)), (mm, 0.0), (-mm, 0.0)] {
                let q1 = (p.0 + dx, p.1 + da);
                if q1.0 < xlo || q1.0 > xhi || !on(q1) {
                    continue;
                }
                let (mut bad, mut good) = (p, q1);
                for _ in 0..8 {
                    let m = (0.5 * (bad.0 + good.0), 0.5 * (bad.1 + good.1));
                    if on(m) {
                        good = m;
                    } else {
                        bad = m;
                    }
                }
                return good;
            }
        }
        p
    };
    let lerp = |p: P, q: P, t: f64| (p.0 + (q.0 - p.0) * t, p.1 + (q.1 - p.1) * t);
    let edge = |p: P, q: P, p_on: bool| {
        let r = cl(p.0, p.1).max(cl(q.0, q.1)).max(0.5);
        let len = (q.0 - p.0).abs() + r * (q.1 - p.1).to_radians().abs();
        boundary(p, q, p_on, &lerp, &on, len)
    };
    let up = std::cell::Cell::new(true);
    let was = std::cell::Cell::new(None::<P>);
    // (where the tool last left the picks, lifted off them: a pass coming back onto them near by
    // is linked to it low, over the surface, not up to the safe radius and down again)
    let left = std::cell::Cell::new(None::<P>);
    let near = LINK_NEAR.max(4.0 * op.stepover_mm);
    let cl_up = |x: f64, a: f64| cl(x, a) + LINK_LIFT;
    // (review item C3) one way: every pass towards -X, the side the passes step to (up in A,
    // towards +Y under the tool) on the tool's right
    let one_way = op.cut_direction == CutDirection::OneWay;
    // one way, a way in for every pass: by rapid down to the lead-in over where it starts, then
    // at the plunge feed, as the blade sides' ways in are. The rapid down is the clearing pass's
    // to test (`flowline_reach`): where the stock as cut so far stands in its way it is left
    // out, and the tool comes down by rapid only to the lead-in over that stock (at the start of
    // a program, from where the first rapids put the tool: `start_after_leading_rapids`).
    // (Zigzag's few ways in are fed from the safe radius, as before.)
    let lead_down = |b: &mut Builder, r: f64| {
        if one_way && r + op.lead_in_mm < safe_r - 1e-6 {
            b.rapid_r(r + op.lead_in_mm);
        }
    };
    let go = |b: &mut Builder, x: f64, a: f64| {
        if sel.is_none() && rest.is_none() {
            cut(b, x, a);
            return;
        }
        let (x, a) = held((x, a));
        let q = (x, a);
        let prev = was.replace(Some(q));
        match (up.get(), on(q)) {
            (false, true) => cut(b, x, a),
            (true, false) => {}
            (false, false) => {
                let e = prev.map_or(q, |p| edge(p, q, true));
                if prev.is_some() {
                    cut(b, e.0, e.1);
                }
                // (fed up off them: no rapid near the part)
                b.cut(e.0, cl_up(e.0, e.1), e.1, op.feed, op.plunge_feed);
                left.set(Some(e));
                up.set(true);
            }
            (true, true) => {
                let e = prev.map_or(q, |p| edge(p, q, false));
                match left.take() {
                    Some(l)
                        if (e.0 - l.0).abs()
                            + cl(e.0, e.1).max(0.5) * (e.1 - l.1).to_radians().abs()
                            <= near =>
                    {
                        refine(
                            b,
                            &cl_up,
                            [l.0, cl_up(l.0, l.1), l.1],
                            [e.0, cl_up(e.0, e.1), e.1],
                            // (a link over what is not picked, held up off it: one-sided, as
                            // before C5, never brought down into a dip there)
                            Chord::below(tol),
                            0,
                            feeds,
                        );
                    }
                    _ => {
                        b.rapid_r(safe_r);
                        b.rapid(Some(e.0), None, Some(e.1));
                        lead_down(b, cl(e.0, e.1));
                    }
                }
                b.plunge(cl(e.0, e.1), op.plunge_feed);
                up.set(false);
                cut(b, x, a);
            }
        }
    };
    // passes across a channel: a stepover apart at its widest floor (over the walls' tops, a
    // sector: at its highest)
    let widest_of = |c: &Channel| {
        c.xs.iter()
            .zip(c.lo.iter().zip(&c.hi))
            .map(|(&x, (&lo, &hi))| {
                let r = if sector {
                    cl(x, lo).max(cl(x, hi)).max(cl(x, 0.5 * (lo + hi)))
                } else {
                    cl(x, 0.5 * (lo + hi))
                }
                .max(0.5);
                (hi - lo).to_radians() * r
            })
            .fold(0.0, f64::max)
    };
    // (on every core: the passes asked ahead, each from where the one before should end)
    let ahead = if sel.is_none() && rest.is_none() && !one_way {
        passes_ahead(
            &chans,
            b.a,
            sector,
            op,
            &widest_of,
            &|b, x, a| cut(b, x, a),
            &cl,
        )
    } else {
        Default::default()
    };
    // (the passes, the rest of it: told channel by channel, pass by pass)
    crate::step_span(Some((SURFACE_END, PLAN_END)));
    crate::prefetch::using(ahead, || {
        for (ci, c) in chans.iter().enumerate() {
            if crate::budget::over() {
                break;
            }
            let widest = widest_of(c);
            let n = ((widest / op.stepover_mm).ceil() as usize).max(1);
            // (a sector's last pass is the next one's first: on the wall's top between them)
            let last = if sector { n - 1 } else { n };
            let vs: Vec<f64> = (0..=last.max(1)).map(|k| k as f64 / n as f64).collect();
            let at = |i: usize, v: f64| c.lo[i] + v * (c.hi[i] - c.lo[i]);
            // down onto the first pass's start, from the safe radius
            if sel.is_none() && rest.is_none() {
                b.rapid_r(safe_r);
            }
            // (where the first pass starts: one way, at the channel's +X end)
            let i0 = if one_way { c.xs.len() - 1 } else { 0 };
            let a0 = at(i0, vs[0]);
            // (A as near the last as the turn allows)
            let a0 = a0 + ((b.a - a0) / 360.0).round() * 360.0;
            let turn = a0 - at(i0, vs[0]);
            if sel.is_none() && rest.is_none() {
                b.rapid(Some(c.xs[i0]), None, Some(a0));
                lead_down(b, cl(c.xs[i0], a0));
                b.plunge(cl(c.xs[i0], a0), op.plunge_feed);
            } else {
                up.set(true);
                was.set(None);
            }
            for (k, &v) in vs.iter().enumerate() {
                if crate::budget::over() {
                    break;
                }
                crate::phase_step("passes", ci * vs.len() + k, chans.len() * vs.len());
                let idx: Vec<usize> = if !one_way && k % 2 == 0 {
                    (0..c.xs.len()).collect()
                } else {
                    (0..c.xs.len()).rev().collect()
                };
                for (j, &i) in idx.iter().enumerate() {
                    let (x, a) = (c.xs[i], at(i, v) + turn);
                    if j == 0 && k > 0 && one_way {
                        // up to the safe radius, back over this pass's start and in again
                        if sel.is_none() && rest.is_none() {
                            b.rapid_r(safe_r);
                            b.rapid(Some(x), None, Some(a));
                            lead_down(b, cl(x, a));
                            b.plunge(cl(x, a), op.plunge_feed);
                        } else {
                            if !up.get() || left.take().is_some() {
                                b.rapid_r(safe_r);
                            }
                            up.set(true);
                            was.set(None);
                            go(b, x, a);
                        }
                        continue;
                    }
                    if j == 0 && k > 0 {
                        // across to this pass at the channel's end, on the floor
                        let pa = was.get().map_or(b.a, |p| p.1);
                        let steps = (((a - pa).abs() / 1.0).ceil() as usize).max(1);
                        for s in 1..=steps {
                            go(b, x, pa + (a - pa) * s as f64 / steps as f64);
                        }
                        continue;
                    }
                    go(b, x, a);
                }
            }
            if (sel.is_none() && rest.is_none()) || !up.get() || left.take().is_some() {
                b.rapid_r(safe_r);
            }
        }
        if left.take().is_some() {
            b.rapid_r(safe_r);
        }
    });
    crate::step_span(None);
    if (sel.is_some() || rest.is_some()) && b.moves.len() == first && !crate::budget::over() {
        b.warnings.push(if sel.is_some() {
            NOT_ON_PICKS.into()
        } else {
            "rotary flowline: the bigger ball reaches all this one does, nothing left for a rest finish".into()
        });
    }
    Ok(b.moves[first..]
        .iter()
        .filter_map(|m| match m {
            Move::Cut { r, .. } | Move::Plunge { r, .. } => Some(*r),
            _ => None,
        })
        .fold(f64::INFINITY, f64::min))
}

/// How far off the surface a link between passes on the picked faces goes (mm).
const LINK_LIFT: f64 = 0.5;

/// How far apart (mm, along X and round) the tool may leave the picked faces and come back onto
/// them for the link between to stay low, over the surface (at least four stepovers).
const LINK_NEAR: f64 = 3.0;

/// The answers the passes over the axis (no faces picked) will ask, asked ahead on every core
/// ([`crate::prefetch`]): each pass from where the one before it should end, as
/// [`rotary_flowline`] plans them (`a` where A is before the first; `cut` its feed move).
fn passes_ahead(
    chans: &[Channel],
    mut a: f64,
    sector: bool,
    op: &RotaryFlowline,
    widest_of: &(dyn Fn(&Channel) -> f64 + Sync),
    cut: &(dyn Fn(&mut Builder, f64, f64) + Sync),
    cl: &(dyn Fn(f64, f64) -> f64 + Sync),
) -> crate::prefetch::Answers {
    if !crate::prefetch::can() {
        return Default::default();
    }
    let answers = crate::prefetch::ahead(chans, |c| {
        widest_of(c);
    });
    let (widest, mut answers) = crate::prefetch::using_then(answers, || {
        chans.iter().map(widest_of).collect::<Vec<f64>>()
    });
    // a pass: where it starts (X, A), and the points it goes to
    type Piece = ((f64, f64), Vec<(f64, f64)>);
    let mut pieces: Vec<Piece> = Vec::new();
    for (c, widest) in chans.iter().zip(widest) {
        let n = ((widest / op.stepover_mm).ceil() as usize).max(1);
        let last = if sector { n - 1 } else { n };
        let vs: Vec<f64> = (0..=last.max(1)).map(|k| k as f64 / n as f64).collect();
        let at = |i: usize, v: f64| c.lo[i] + v * (c.hi[i] - c.lo[i]);
        let a0 = at(0, vs[0]);
        let a0 = a0 + ((a - a0) / 360.0).round() * 360.0;
        let turn = a0 - at(0, vs[0]);
        let mut from = (c.xs[0], a0);
        for (k, &v) in vs.iter().enumerate() {
            let idx: Vec<usize> = if k % 2 == 0 {
                (0..c.xs.len()).collect()
            } else {
                (0..c.xs.len()).rev().collect()
            };
            let mut pts = Vec::with_capacity(idx.len());
            for (j, &i) in idx.iter().enumerate() {
                let (x, a) = (c.xs[i], at(i, v) + turn);
                if j == 0 && k > 0 {
                    let pa = from.1;
                    let steps = (((a - pa).abs() / 1.0).ceil() as usize).max(1);
                    for s in 1..=steps {
                        pts.push((x, pa + (a - pa) * s as f64 / steps as f64));
                    }
                    continue;
                }
                pts.push((x, a));
            }
            let end = *pts.last().unwrap_or(&from);
            pieces.push((from, pts));
            from = end;
        }
        a = from.1;
    }
    let more = crate::prefetch::ahead(&pieces, |((x, a), pts)| {
        let mut b = Builder::new();
        (b.x, b.r, b.a) = (Some(*x), Some(cl(*x, *a)), *a);
        for &(x, a) in pts {
            cut(&mut b, x, a);
        }
    });
    answers.extend(more);
    answers
}

/// The offsets tried for [`RotaryFlowline::sides`] (mm, this far apart, up to this share of the
/// part's radius), and the points of a side tried at each.
const OFFSET_STEP: f64 = 0.5;
const OFFSET_SHARE: f64 = 0.8;
const OFFSET_POINTS: usize = 400;
/// The tip this near where it would touch a point: it reaches it (mm).
const REACHED: f64 = 0.03;

/// A point of the part a side's passes are to finish: where the tool's ball would have its
/// centre, and the area it stands for.
struct Wanted {
    centre: [f64; 3],
    area: f64,
}

/// The part's walls over `x` that face round the axis to A `plus` or less, as points (evenly by
/// area: deterministic).
fn wanted(mesh: &crate::mesh::Mesh, x: [f64; 2], ball: f64, plus: bool) -> Vec<Wanted> {
    let mut faces: Vec<([f64; 3], [f64; 3], f64)> = Vec::new();
    for t in &mesh.triangles {
        let d = |k: usize| [0, 1, 2].map(|i| t[k][i] - t[0][i]);
        let (u, v) = (d(1), d(2));
        let n = [
            u[1] * v[2] - u[2] * v[1],
            u[2] * v[0] - u[0] * v[2],
            u[0] * v[1] - u[1] * v[0],
        ];
        let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        let c = [0, 1, 2].map(|i| (t[0][i] + t[1][i] + t[2][i]) / 3.0);
        let r = c[1].dhypot(c[2]);
        if l < 1e-12 || r < 0.5 || c[0] < x[0] || c[0] > x[1] {
            continue;
        }
        let n = n.map(|q| q / l);
        // (toward larger angles round X, against A: the part turned to A puts the angle 90 - A
        // under the tool)
        let round = (n[2] * c[1] - n[1] * c[2]) / r;
        if round.abs() < WALL_ROUND || (round > 0.0) != plus {
            continue;
        }
        faces.push(([0, 1, 2].map(|i| c[i] + ball * n[i]), n, 0.5 * l));
    }
    let total: f64 = faces.iter().map(|f| f.2).sum();
    let each = total / OFFSET_POINTS as f64;
    let mut out = Vec::new();
    let mut sum = 0.0;
    for (centre, _, area) in faces {
        sum += area;
        if sum >= each {
            out.push(Wanted { centre, area: sum });
            sum = 0.0;
        }
    }
    out
}

/// A wall faces round the axis: its normal's part along the turn at least this.
const WALL_ROUND: f64 = 0.5;

/// The share of `pts` the tool `y` off the axis reaches.
fn reached(dc: &OffsetDrop, pts: &[Wanted], ball: f64, y: f64, floor: f64) -> f64 {
    let (mut got, mut all) = (0.0, 0.0);
    for p in pts {
        all += p.area;
        let [x, cy, cz] = p.centre;
        let rho = cy.dhypot(cz);
        if rho <= y.abs() {
            continue;
        }
        // turned so that the centre is `y` off, above the axis
        let a = ((rho * rho - y * y).sqrt().datan2(y) - cz.datan2(cy)).to_degrees();
        let z = (rho * rho - y * y).sqrt() - ball;
        if dc.tip(x, a, y, floor) <= z + REACHED {
            got += p.area;
        }
    }
    if all > 0.0 {
        got / all
    } else {
        0.0
    }
}

/// The offset for one side: the least that reaches what can be, of those up to `most`; and the
/// share it reaches.
fn best_offset(
    dc: &OffsetDrop,
    pts: &[Wanted],
    ball: f64,
    sign: f64,
    most: f64,
    floor: f64,
) -> (f64, f64) {
    let n = (most / OFFSET_STEP).floor() as usize;
    let mut best = 0.0f64;
    let mut tries: Vec<(f64, f64)> = Vec::new();
    for k in 0..=n {
        let y = sign * k as f64 * OFFSET_STEP;
        let got = reached(dc, pts, ball, y, floor);
        tries.push((y, got));
        best = best.max(got);
        // (all of it; or past the best, the walls behind in the way)
        if best > 0.995 || got < best - 0.1 {
            break;
        }
    }
    // (the least that reaches nearly as much as the best)
    *tries
        .iter()
        .find(|t| t.1 >= best - 0.02)
        .expect("one tried at least")
}

/// The stretches of X a side's Y is worked out for, with `side_y` per_x (mm).
const Y_STRETCH: f64 = 2.0;
/// How much a side's Y may change per mm of X between stretches, with `side_y` per_x.
const Y_RATE: f64 = 0.5;

/// A side's Y for each stretch of `x` [`Y_STRETCH`] long (its middle, the Y): `best(lo, hi)` the
/// stretch's own, None where it has no wall (then `whole`, the op's); the change from one to the
/// next no more than [`Y_RATE`] a mm (the larger kept: it reaches what the smaller does not).
fn per_x_offsets(
    x: [f64; 2],
    whole: f64,
    best: impl Fn(f64, f64) -> Option<f64>,
) -> Vec<(f64, f64)> {
    let n = (((x[1] - x[0]) / Y_STRETCH).ceil() as usize).max(1);
    let w = (x[1] - x[0]) / n as f64;
    let mut v: Vec<(f64, f64)> = (0..n)
        .map(|k| {
            let lo = x[0] + w * k as f64;
            (lo + 0.5 * w, best(lo, lo + w).unwrap_or(whole))
        })
        .collect();
    // (each no further below its neighbours, in size, than the rate lets it: up, not down)
    let step = Y_RATE * w;
    for _ in 0..n {
        let mut moved = false;
        for k in 0..n {
            for j in [k.wrapping_sub(1), k + 1] {
                if j >= n {
                    continue;
                }
                let (a, b) = (v[k].1, v[j].1);
                if b.abs() - a.abs() > step + 1e-9 {
                    v[k].1 = b.signum() * (b.abs() - step);
                    moved = true;
                }
            }
        }
        if !moved {
            break;
        }
    }
    v
}

/// The Y at `x` from stretches' (middle, Y), in proportion between two; None: no stretches.
fn y_between(ys: &[(f64, f64)], x: f64) -> Option<f64> {
    let (first, last) = (ys.first()?, ys.last()?);
    if x <= first.0 {
        return Some(first.1);
    }
    if x >= last.0 {
        return Some(last.1);
    }
    let k = ys
        .iter()
        .position(|p| p.0 >= x)
        .unwrap_or(ys.len() - 1)
        .max(1);
    let (p, q) = (ys[k - 1], ys[k]);
    Some(p.1 + (q.1 - p.1) * (x - p.0) / (q.0 - p.0).max(1e-12))
}

/// The search's drops this many apart where the part is level between them (mm).
const COARSE: usize = 4;
const LEVEL: f64 = 0.05;

/// The nearest together a wall's points are looked for (degrees).
const STEEP_DEG: f64 = 0.05;

/// (`wrap_end_faces` over the axis) The blade's middle plane round a wrap's origin: looked for
/// this many steps of [`WRAP_PEAK_DEG`] either way of it.
const WRAP_PEAK_STEPS: i32 = 48;
/// See [`WRAP_PEAK_STEPS`] (degrees).
const WRAP_PEAK_DEG: f64 = 0.25;
/// (a side off the axis) The blade's top round a wrap's origin: walked for up to this many steps
/// of [`WRAP_PEAK_DEG`] from it (48 degrees).
const WRAP_PEAK_MOST: i32 = 4 * WRAP_PEAK_STEPS;

/// (`tip_lands`) A land's highest points: within this of the highest (mm).
const LAND_LEVEL: f64 = 0.01;
/// (`tip_lands`) How near a land's edges are found (mm): what the two sides' first passes
/// overlap by at the least.
const LAND_FOUND: f64 = 0.1;

/// How far a point of a pass moves back from a wall before it climbs instead (mm).
const BACK_OFF: f64 = 0.3;

/// The picked faces, for the passes off the axis: where the ball touches them.
struct Picked<'a> {
    part: Near<'a>,
    faces: Near<'a>,
    /// the unpicked faces beside them: the ball rolling over the picks' edge touches the face
    /// beyond as near (Mar: "still machines down off the picked face"), so it is on them only
    /// where those are further
    beside: Near<'a>,
    /// the same, against the ball's side (see [`SideClear`])
    walls: SideClear<'a>,
    ball: f64,
}

/// How far clear of an unpicked face beside the picks the ball's side stays (mm): further than
/// the pick checker's touch ([`crate::pick_check::TOUCH_OTHER`]).
const SIDE_CLEAR: f64 = 0.02;

/// An unpicked face this far up the ball from its tip, at the least (in its radius), stands
/// against its side (a wall), not under it (the face beside a picked edge, which the ball rests
/// on the edge of).
const SIDE_UP: f64 = 0.3;

/// The unpicked faces beside the picks, for a ball standing on the picks: clear of its side?
pub(crate) struct SideClear<'a> {
    near: Near<'a>,
    /// the picked faces: where an unpicked face shares an edge with them
    picks: Near<'a>,
    /// the sign that turns the winding normals outward (-1: the part is wound inside out; 0:
    /// wound both ways, no normal trusted, so no convex edge is let through)
    out: f64,
    ball: f64,
}

/// The rest of the part beside the picks, the picks, and the sign of the part's winding
/// ([`crate::left3d::MeshCheck::faces_out`]: 0 where it is wound both ways): what
/// [`SideClear`] needs.
pub struct Beside<'a> {
    pub beside: &'a crate::mesh::Mesh,
    pub picked: &'a crate::mesh::Mesh,
    pub out: f64,
}

impl<'a> SideClear<'a> {
    pub(crate) fn new(w: &'a Beside<'a>, ball: f64) -> SideClear<'a> {
        SideClear {
            near: Near::new(w.beside, (0.5 * ball).max(0.2), ball + 2.0 * SIDE_CLEAR),
            picks: Near::new(w.picked, 1.0, 1e-3),
            out: w.out,
            ball,
        }
    }

    /// Whether the ball with its tip at (`x`, `y`, `z`) (machine, the tool along +Z), the
    /// part turned to `a`, is [`SIDE_CLEAR`] clear of every unpicked face against its side.
    pub(crate) fn clear(&self, x: f64, y: f64, z: f64, a: f64) -> bool {
        self.blocker(x, y, z, a).is_none()
    }

    /// The nearest point (the part's frame) of an unpicked face against the ball's side, if
    /// [`SideClear::clear`] is not.
    pub(crate) fn blocker(&self, x: f64, y: f64, z: f64, a: f64) -> Option<[f64; 3]> {
        let (s, c) = a.to_radians().dsin_cos();
        let zc = z + self.ball;
        let centre = [x, c * y + s * zc, c * zc - s * y];
        let axis = [0.0, s, c];
        match self.near.nearest_within(centre, self.ball + SIDE_CLEAR) {
            Some((d, q, n)) if d < self.ball + SIDE_CLEAR => {
                let up = (0..3).map(|k| (q[k] - centre[k]) * axis[k]).sum::<f64>() + self.ball;
                // (the ball's centre in front of the face at its nearest point: at a convex
                // edge, a picked wall meeting its unpicked top, it is behind the top's plane
                // and the face is under the ball, not against its side)
                // (only where the face meets the picks: elsewhere, a mesh wound the other way
                // would have the ball behind every wall)
                let facing =
                    self.out * (0..3).map(|k| (centre[k] - q[k]) * n[k]).sum::<f64>() > 1e-9;
                let at_picks = || {
                    self.picks
                        .nearest_within(q, 1e-3)
                        .is_some_and(|p| p.0 < 1e-5)
                };
                let clear = up <= SIDE_UP * self.ball || (self.out != 0.0 && !facing && at_picks());
                (!clear).then_some(q)
            }
            _ => None,
        }
    }
}

/// The picked faces as near the ball as the part's nearest, to this (mm): it touches them.
const AS_NEAR: f64 = 0.003;

impl<'a> Picked<'a> {
    fn new(
        part: &'a crate::mesh::Mesh,
        faces: &'a crate::mesh::Mesh,
        beside: &'a crate::mesh::Mesh,
        w: &'a Beside<'a>,
        ball: f64,
    ) -> Picked<'a> {
        let cell = (0.5 * ball).max(0.2);
        Picked {
            part: Near::new(part, cell, ball + 0.5),
            faces: Near::new(faces, cell, ball + 0.5),
            beside: Near::new(beside, cell, ball + 0.5),
            walls: SideClear::new(w, ball),
            ball,
        }
    }

    /// Whether the ball with its tip at (`x`, `y`, `z`), the part turned to `a`, touches them
    /// (is nearer to them than to the rest of the part) and stands clear of the faces beside
    /// them ([`SideClear`]).
    fn on(&self, x: f64, y: f64, z: f64, a: f64) -> bool {
        self.touches(x, y, z, a) && self.walls.clear(x, y, z, a)
    }

    /// [`Picked::on`], whatever stands against the ball's side.
    fn touches(&self, x: f64, y: f64, z: f64, a: f64) -> bool {
        let (s, c) = a.to_radians().dsin_cos();
        let z = z + self.ball;
        let centre = [x, c * y + s * z, c * z - s * y];
        match (self.faces.nearest(centre), self.part.nearest(centre)) {
            (Some(f), Some(p)) => {
                f.0 <= p.0 + AS_NEAR && self.beside.nearest(centre).is_none_or(|b| b.0 > f.0 + 1e-6)
            }
            _ => false,
        }
    }
}

/// One side's passes: the tool `y` off the axis, `inward` the way round (A) from its wall.
struct Side<'a> {
    dc: &'a OffsetDrop,
    op: &'a RotaryFlowline,
    floor: f64,
    y: f64,
    /// With `side_y` per_x: the side's Y at stretches of X (their middles, in order), between
    /// them in proportion; empty: `y` all along.
    ys: &'a [(f64, f64)],
    inward: f64,
    tol: f64,
    /// (review item C5, `two_sided_tolerance`) A feed move with both ends on the part (within
    /// `tol`) is also split where the part falls away more than `tol` under it, and a point
    /// between two such points of a pass's is put on the part either way, not only up onto it.
    two_sided: bool,
    /// (on picks, with `two_sided`) Where a point may be brought down onto the part, `[X, tip Z,
    /// A]` there: on the picks alone (`Picked::on`), not onto what is not picked (see
    /// [`Chord`]). A rise is still split.
    keep: Option<&'a dyn Fn([f64; 3]) -> bool>,
    feeds: (f64, f64, f64),
}

impl Side<'_> {
    /// The side's Y at `x`.
    fn y_at(&self, x: f64) -> f64 {
        y_between(self.ys, x).unwrap_or(self.y)
    }

    fn cl(&self, x: f64, a: f64) -> f64 {
        self.dc.tip(x, a, self.y_at(x), self.floor) + self.op.leave_radial
    }

    /// Whether the part is above a tip at `z` (quicker than how high it is).
    fn above(&self, x: f64, a: f64, z: f64) -> bool {
        let z = (z - self.op.leave_radial).max(self.floor);
        self.dc.tip(x, a, self.y_at(x), z) > z
    }

    /// The nearest to `a`, back from the wall, where the tip at `z` is clear of the part (up to
    /// `most` degrees).
    fn clear(&self, x: f64, a: f64, z: f64, most: f64) -> Option<f64> {
        let (mut bad, mut good) = (0.0, most);
        if self.above(x, a + self.inward * most, z) {
            return None;
        }
        for _ in 0..6 {
            let m = 0.5 * (bad + good);
            if self.above(x, a + self.inward * m, z) {
                bad = m;
            } else {
                good = m;
            }
        }
        Some(a + self.inward * good)
    }

    /// Whether the tip at `p` (X, tip Z, A) is on the part, not more than `tol` over it.
    fn on_part(&self, p: [f64; 3]) -> bool {
        p[1] - self.cl(p[0], p[2]) <= self.tol
    }

    /// `t` of the way from `p` to `q` (X, tip Z, A), up on the part where it rises above that
    /// (with `two_sided` and both on the part, on the part either way).
    fn between(&self, p: [f64; 3], q: [f64; 3], t: f64) -> [f64; 3] {
        let mut m = [0, 1, 2].map(|k| p[k] + (q[k] - p[k]) * t);
        if self.above(m[0], m[2], m[1]) {
            m[1] = self.cl(m[0], m[2]);
        } else if self.two_sided && self.on_part(p) && self.on_part(q) {
            let z = self.cl(m[0], m[2]);
            if self.keep.is_none_or(|k| k([m[0], z, m[2]])) {
                m[1] = z;
            }
        }
        m
    }

    /// A feed move from `p0` to `p1` (X, tip Z, A), split where the part rises above it: there,
    /// back from the wall at the same height, else up; with `two_sided` also where the part falls
    /// away more than `tol` under it: there down onto it.
    fn feed(&self, out: &mut Vec<Move>, p0: [f64; 3], p1: [f64; 3], depth: u32) {
        let at = |t: f64| [0, 1, 2].map(|k| p0[k] + (p1[k] - p0[k]) * t);
        // (a short move is furthest off the part in its middle)
        let long = (p1[0] - p0[0]).dhypot(p1[1] - p0[1]) > 2.0 * self.op.sample_mm;
        let checks: &[f64] = if long { &[0.25, 0.5, 0.75] } else { &[0.5] };
        let rises = checks.iter().any(|&t| {
            let p = at(t);
            self.above(p[0], p[2], p[1] + self.tol)
        });
        // (not a move too short to be off by a curve: see Chord)
        let len = (p1[0] - p0[0])
            .dhypot(p1[1] - p0[1])
            .dhypot((p1[2] - p0[2]).to_radians() * p0[1].max(p1[1]));
        let falls = self.two_sided
            && !rises
            && len > super::rotary_finish::Chord::SHORTEST * self.tol
            && self.on_part(p0)
            && self.on_part(p1)
            && checks.iter().any(|&t| {
                let p = at(t);
                self.cl(p[0], p[2]) < p[1] - self.tol
            })
            // (on picks: not down onto what is not picked)
            && self.keep.is_none_or(|k| {
                let m = at(0.5);
                let z = self.cl(m[0], m[2]);
                z >= m[1] || k([m[0], z, m[2]])
            });
        if ((rises || falls) && depth < 12) || (p1[2] - p0[2]).abs() > MAX_DA {
            let mut m = at(0.5);
            let z = self.cl(m[0], m[2]);
            if falls && z < m[1] {
                m[1] = z;
            } else if z > m[1] {
                let most = (BACK_OFF / self.y_at(m[0]).dhypot(m[1]).max(0.5)).to_degrees();
                // (past the depth a rise is split to, back from the wall only to an A between
                // the ends: one at or past an end split the move into itself, a turn still too
                // long, again and again until the stack ran out; a 1 mm ball down a blade side
                // of the finned hub)
                let inside = |a: f64| depth < 12 || (a - p0[2]) * (p1[2] - a) > 0.0;
                match self.clear(m[0], m[2], m[1], most) {
                    Some(a) if z - m[1] > 2.0 * self.tol && inside(a) => m[2] = a,
                    _ => m[1] = z,
                }
            }
            self.feed(out, p0, m, depth + 1);
            self.feed(out, m, p1, depth + 1);
            return;
        }
        let f = if self.ys.is_empty() {
            descent_feed(p0, p1, self.y, self.feeds)
        } else {
            // (Y changing along the move: its ends' own, as a pose's feed reads them)
            let (y0, y1) = (self.y_at(p0[0]), self.y_at(p1[0]));
            super::facing::pose_feed(
                [p0[0], y0, p0[1], p0[2]],
                [p1[0], y1, p1[1], p1[2]],
                self.feeds,
            )
        };
        out.push(upright(p1[0], self.y_at(p1[0]), p1[1], p1[2], Some(f)));
    }

    /// A feed move from `a` to `b` (each a point at this side's Y and the pose that faces the wall
    /// there, with `follow_walls`): [`Facing::follow`], else [`Side::feed`].
    fn follow(&self, f: Option<&Facing>, out: &mut Vec<Move>, a: Pt, b: Pt) {
        match f {
            Some(f) => f.follow(
                out,
                a,
                b,
                &|x| self.y_at(x),
                &|p, q, t| {
                    let m = self.between(p.0, q.0, t);
                    (m, f.pose_between(self.y_at(m[0]), m, p.1, q.1, t))
                },
                &|o, p, q| self.feed(o, p, q, 0),
                0,
            ),
            None => self.feed(out, a.0, b.0, 0),
        }
    }

    /// The point `q` of a pass as it faces the wall (with `follow_walls`), else as it is.
    fn facing(&self, f: Option<&Facing>, q: [f64; 3]) -> Pose4 {
        match f {
            Some(f) => f.pose(self.y_at(q[0]), q),
            None => [q[0], self.y_at(q[0]), q[1], q[2]],
        }
    }

    /// A whole pass's points as they face the wall ([`Facing::poses`]: point by point, or the lean
    /// chosen along the pass), else as they are; and how often the smooth lean split it.
    fn facings(&self, f: Option<&Facing>, qs: &[[f64; 3]]) -> (Vec<Pose4>, usize) {
        match f {
            Some(f) => f.poses(&|x| self.y_at(x), qs, &[]),
            None => (
                qs.iter()
                    .map(|q| [q[0], self.y_at(q[0]), q[1], q[2]])
                    .collect(),
                0,
            ),
        }
    }

    /// The pose at `e`, a point on the way from `p` to `q` (posed `p4`, `q4`): as `facing` poses
    /// it, or with the smooth lean, the lean between theirs.
    fn facing_at(
        &self,
        f: Option<&Facing>,
        e: [f64; 3],
        (p, p4): ([f64; 3], Pose4),
        (q, q4): ([f64; 3], Pose4),
    ) -> Pose4 {
        match f {
            Some(f) if f.smooth => {
                let d = |u: [f64; 3]| (u[0] - p[0]).dhypot(u[1] - p[1]).dhypot(u[2] - p[2]);
                let t = (d(e) / d(q).max(1e-12)).clamp(0.0, 1.0);
                f.lean_between(self.y_at(e[0]), e, p4, q4, t)
            }
            _ => self.facing(f, e),
        }
    }

    /// At `x`, from the wall's top at `top` to the middle `mid` (degrees): the tip's points a
    /// small turn apart, each with the length of the line to it.
    fn profile(&self, x: f64, top: f64, mid: f64) -> Vec<(f64, f64, f64)> {
        let n = (((mid - top).abs() / SEARCH_DEG).ceil() as usize).max(1);
        // (nearer together down the wall, so that the passes are a stepover apart there)
        fn between(s: &Side, x: f64, p: (f64, f64), q: (f64, f64), out: &mut Vec<(f64, f64)>) {
            if (p.1 - q.1).abs() > 0.5 * s.op.stepover_mm && (q.0 - p.0).abs() > STEEP_DEG {
                let a = 0.5 * (p.0 + q.0);
                let m = (a, s.cl(x, a));
                between(s, x, p, m, out);
                between(s, x, m, q, out);
            } else {
                out.push(q);
            }
        }
        let mut pts = vec![(top, self.cl(x, top))];
        for k in 1..=n {
            let a = top + (mid - top) * k as f64 / n as f64;
            let p = pts[pts.len() - 1];
            between(self, x, p, (a, self.cl(x, a)), &mut pts);
        }
        let mut out: Vec<(f64, f64, f64)> = Vec::with_capacity(pts.len());
        let mut len = 0.0;
        for (a, z) in pts {
            if let Some(&(pa, pz, _)) = out.last() {
                let r = self
                    .y_at(x)
                    .dhypot(0.5 * (z + pz) + self.dc.cutter().radius());
                len += (z - pz).dhypot(r * (a - pa).to_radians());
            }
            out.push((a, z, len));
        }
        out
    }

    /// (review item C4, `tip_lands`) Where this side's passes start on the wall whose top is at
    /// `top` (degrees: the channel's edge, halfway between its floor and the next one's as this
    /// side's tool sees them), so that they go on over the land on top of it. `row`: this side's
    /// surface at `x`, [`SEARCH_DEG`] apart. The wall is the stretch round `top` that stands
    /// more than `wall_height` over the lowest at `x`; its land, from the wall's highest point
    /// either way as far as the tip's line is no steeper than 45 degrees (where the ball has
    /// rolled off the land's edge and goes down a face). With both sides (`both`) the middle of
    /// the land's highest stretch (what is within [`LAND_LEVEL`] of the highest: a level land,
    /// all of it) and [`Side::land_over`] past it, the other side's passes coming up to the same
    /// line from the other face; with one, the land's far edge. `sign`: the side (the A+ side's
    /// wall is at its channel's high end). `top` as it is where no wall stands there.
    fn land_top(&self, x: f64, top: f64, row: &[f64], sign: f64, both: bool) -> f64 {
        let n = row.len();
        let thr = row.iter().copied().fold(f64::INFINITY, f64::min) + self.op.wall_height.max(0.0);
        let at = |k: i64| row[k.rem_euclid(n as i64) as usize];
        let k0 = (top / SEARCH_DEG).round() as i64;
        if at(k0) <= thr {
            return top;
        }
        // (the wall: no further than halfway round either way)
        let (mut lo, mut hi) = (k0, k0);
        while at(lo - 1) > thr && k0 - lo < n as i64 / 2 {
            lo -= 1;
        }
        while at(hi + 1) > thr && hi - k0 < n as i64 / 2 {
            hi += 1;
        }
        let prof = self.profile(x, lo as f64 * SEARCH_DEG, hi as f64 * SEARCH_DEG);
        // (its highest point: of a level land, the middle of what is as high)
        let peak = prof.iter().map(|p| p.1).fold(f64::NEG_INFINITY, f64::max);
        let Some(first) = prof.iter().position(|p| p.1 >= peak - LAND_LEVEL) else {
            return top;
        };
        let mut last = first;
        while last + 1 < prof.len() && prof[last + 1].1 >= peak - LAND_LEVEL {
            last += 1;
        }
        let r = self.dc.cutter().radius();
        let steep = |p: (f64, f64, f64), q: (f64, f64, f64)| {
            let rho = self.y_at(x).dhypot(0.5 * (p.1 + q.1) + r);
            (q.1 - p.1).abs() >= rho * (q.0 - p.0).to_radians().abs()
        };
        let (mut i, mut j) = (first, last);
        while i > 0 && !steep(prof[i - 1], prof[i]) {
            i -= 1;
        }
        while j + 1 < prof.len() && !steep(prof[j], prof[j + 1]) {
            j += 1;
        }
        if both {
            // (the middle of what is highest, not of the land between its edges: the ball goes
            // down a face that leans out further than down one that leans under, so the two
            // sides, each seeing the other's face from behind, would not find the same middle;
            // what is highest they both see alike)
            let rho = self.y_at(x).dhypot(peak + r).max(1e-6);
            0.5 * (prof[first].0 + prof[last].0) + sign * (self.land_over() / rho).to_degrees()
        } else if sign > 0.0 {
            prof[j].0
        } else {
            prof[i].0
        }
    }

    /// How far past a land's middle each side's first pass is (mm), with both sides: half a
    /// stepover, and no less than the land's edges are found to (a step of the search round the
    /// axis at the land).
    fn land_over(&self) -> f64 {
        (0.5 * self.op.stepover_mm).max(LAND_FOUND)
    }

    /// Where a profile's wall meets its floor (its fillet, as the tip goes round it): the first
    /// point, after the wall, where the profile is no steeper than 45 degrees. None: no wall.
    fn foot(&self, x: f64, prof: &[(f64, f64, f64)]) -> Option<[f64; 3]> {
        let r = self.dc.cutter().radius();
        let mut wall = false;
        for w in prof.windows(2) {
            let (p, q) = (w[0], w[1]);
            let rho = self.y_at(x).dhypot(0.5 * (p.1 + q.1) + r);
            if (q.1 - p.1).abs() >= rho * (q.0 - p.0).to_radians().abs() {
                wall = true;
            } else if wall {
                return Some([x, p.1, p.0]);
            }
        }
        None
    }

    /// (survey item 8) The rolling ball's places on a profile: each where a wall gives way to a
    /// floor, the point where the tip's line down the wall (its last steep step) and its line
    /// over the floor (its first shallow step past the one that turns) meet: the ball touching
    /// both, between the profile's points (the tip there on the part). X, tip Z, A.
    fn creases(&self, x: f64, prof: &[(f64, f64, f64)]) -> Vec<[f64; 3]> {
        let r = self.dc.cutter().radius();
        let rho = |p: (f64, f64, f64), q: (f64, f64, f64)| self.y.dhypot(0.5 * (p.1 + q.1) + r);
        let steep = |p: (f64, f64, f64), q: (f64, f64, f64)| {
            (q.1 - p.1).abs() >= rho(p, q) * (q.0 - p.0).to_radians().abs()
        };
        let mut out = Vec::new();
        let mut j = 1;
        while j + 1 < prof.len() {
            // (segment j-1 steep, segment j not: the corner in segment j)
            if steep(prof[j - 1], prof[j]) && !steep(prof[j], prof[j + 1]) {
                let (w0, w1) = (prof[j - 1], prof[j]);
                let (f0, f1) = if j + 2 < prof.len() && !steep(prof[j + 1], prof[j + 2]) {
                    (prof[j + 1], prof[j + 2])
                } else {
                    (prof[j], prof[j + 1])
                };
                let k = rho(w1, f0).to_radians();
                // (unrolled: s along the arc, z up; the two lines met)
                let (ws, wz) = (w0.0 * k, w0.1);
                let (wds, wdz) = ((w1.0 - w0.0) * k, w1.1 - w0.1);
                let (fs, fz) = (f0.0 * k, f0.1);
                let (fds, fdz) = ((f1.0 - f0.0) * k, f1.1 - f0.1);
                let den = wds * fdz - wdz * fds;
                let (lo, hi) = (w1.0.min(prof[j + 1].0), w1.0.max(prof[j + 1].0));
                let a = if den.abs() > 1e-12 {
                    let t = ((fs - ws) * fdz - (fz - wz) * fds) / den;
                    ((ws + t * wds) / k).clamp(lo, hi)
                } else {
                    w1.0
                };
                out.push([x, self.cl(x, a), a]);
            }
            j += 1;
        }
        out
    }

    /// (Mar's #17) Round a blade's end at the tip height `z`: from `o` (X, A: inside the blade) out
    /// along rays a half turn apart, `dir` the way the end faces along X, the first point each
    /// ray is clear of the part (the tip there). The rays a ball's radius apart at most: the part
    /// is offset by the ball, no thinner than its diameter. None: `o` not in the blade, or a ray
    /// clear of it nowhere within `reach`.
    fn wrap_level(
        &self,
        o: [f64; 2],
        dir: f64,
        z: f64,
        n: usize,
        reach: f64,
    ) -> Option<Vec<[f64; 3]>> {
        if !self.above(o[0], o[1], z) {
            return None;
        }
        let ball = self.dc.cutter().radius();
        let rho = self.y_at(o[0]).dhypot(z + ball).max(0.5);
        let step = (0.5 * ball).max(0.05);
        let mut pts = Vec::with_capacity(n + 1);
        for k in 0..=n {
            let phi = -std::f64::consts::FRAC_PI_2 + std::f64::consts::PI * k as f64 / n as f64;
            let (dx, ds) = (dir * phi.dcos(), phi.dsin());
            let at = |t: f64| (o[0] + dx * t, o[1] + (ds * t / rho).to_degrees());
            let mut t = step;
            while {
                let (x, a) = at(t);
                self.above(x, a, z)
            } {
                t += step;
                if t > reach {
                    return None;
                }
            }
            let (mut lo, mut hi) = (t - step, t);
            for _ in 0..10 {
                let m = 0.5 * (lo + hi);
                let (x, a) = at(m);
                if self.above(x, a, z) {
                    lo = m;
                } else {
                    hi = m;
                }
            }
            let (x, a) = at(hi);
            pts.push([x, z, a]);
        }
        Some(pts)
    }

    /// The point `v` (0 to 1) of the way along a profile, the tip on the part (down a wall it
    /// cannot get under: at its height, as near the wall as the part lets it).
    fn on(&self, x: f64, prof: &[(f64, f64, f64)], v: f64) -> [f64; 3] {
        let want = v * prof[prof.len() - 1].2;
        let k = prof
            .iter()
            .position(|p| p.2 >= want)
            .unwrap_or(prof.len() - 1)
            .max(1);
        let (p, q) = (prof[k - 1], prof[k]);
        let t = if q.2 - p.2 > 1e-12 {
            ((want - p.2) / (q.2 - p.2)).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let (a, z) = (p.0 + (q.0 - p.0) * t, p.1 + (q.1 - p.1) * t);
        if p.1 - q.1 > self.op.stepover_mm {
            if let Some(a) = self.clear(x, p.0, z, (q.0 - p.0).abs()) {
                return [x, z, a];
            }
        }
        [x, self.cl(x, a), a]
    }
}

/// (survey item 8) The rolling ball's fillet pencil along a channel, its X in the order `idx`:
/// at each X the place ([`Side::creases`]) nearest the one before; None where there is none, or
/// where the nearest is more than a ball's radius (`ball`) away: the tool lifts there.
fn rolling(
    side: &Side,
    xs: &[f64],
    profs: &[Vec<(f64, f64, f64)>],
    idx: &[usize],
    ball: f64,
) -> Vec<Option<[f64; 3]>> {
    let jump = ball.max(3.0 * side.op.sample_mm);
    let gap = |p: [f64; 3], q: [f64; 3]| {
        let rho = side.y.dhypot(0.5 * (p[1] + q[1]) + ball);
        (q[1] - p[1]).dhypot(rho * (q[2] - p[2]).to_radians())
    };
    let mut out = Vec::with_capacity(idx.len());
    let mut prev: Option<[f64; 3]> = None;
    for &i in idx {
        let cs = side.creases(xs[i], &profs[i]);
        let pick = match prev {
            None => cs.first().copied(),
            Some(p) => cs
                .iter()
                .copied()
                .min_by(|a, b| gap(p, *a).total_cmp(&gap(p, *b))),
        };
        match pick {
            Some(q) => {
                if prev.is_some_and(|p| gap(p, q) > jump) {
                    out.push(None);
                }
                out.push(Some(q));
                prev = Some(q);
            }
            None => {
                out.push(None);
                prev = None;
            }
        }
    }
    out
}

/// (review item C2, `pass_spacing: on_surface`) The passes of one side of a channel, each a
/// constant distance `d` from the one before it: for each pass, at each X of `xs`, its share of
/// the way along that X's profile (`profs`), or None where the pass is not.
///
/// The distance is the ball centre's, in space, square to the pass: a pass that runs askew of
/// X (a twisted blade's) is `d` from its neighbour, where sharing out each X's profile (by
/// fraction) puts them `d` apart along the profile and nearer together across the pass.
///
/// Pass 0 is the wall's top and the last one the profiles' ends, both at every X. Between
/// them each pass is the line `d` from the front of what is cut so far (at each X the last pass
/// there), wherever the pass after it fits as well (the profile's end is two such steps away or
/// more). Where one step fits but not two it is halfway to the profile's end, between `d / 2`
/// and `d` from both; where less than one fits it is not there, nor where it would be at one X
/// alone. So a pass moves along X without a jump (halfway is the whole step just where the next
/// pass starts), no two passes are nearer than `d / 2`, and none is further than `d` from the
/// next (but across a single X left out).
///
/// With `ends` (the second of two sides, [`surface_meet`]) a profile ends where they say, at the
/// other side's last pass, and this side has no last pass of its own at that X.
fn surface_layout(
    side: &Side,
    xs: &[f64],
    profs: &[Vec<(f64, f64, f64)>],
    ball: f64,
    d: f64,
    ends: &[Option<f64>],
) -> Vec<Vec<Option<f64>>> {
    let m = xs.len();
    let end = |i: usize| ends.get(i).copied().flatten();
    let lens: Vec<f64> = (0..m)
        .map(|i| end(i).unwrap_or(profs[i][profs[i].len() - 1].2))
        .collect();
    let longest = lens.iter().fold(0.0f64, |a, &b| a.max(b));
    // (a pass's place as a share of the whole profile)
    let whole = |i: usize| profs[i][profs[i].len() - 1].2.max(1e-9);
    let centre = |i: usize, s: f64| profile_centre(side, xs[i], &profs[i], s, ball);
    let sub = |a: [f64; 3], b: [f64; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    // (the distance from `c` to the line from `a` to `b`, between the two)
    let to_line = |c: [f64; 3], a: [f64; 3], b: [f64; 3]| -> f64 {
        let (ab, ac) = (sub(b, a), sub(c, a));
        let l2 = dot(ab, ab);
        let t = if l2 > 1e-18 {
            (dot(ac, ab) / l2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let e = [ac[0] - ab[0] * t, ac[1] - ab[1] * t, ac[2] - ab[2] * t];
        dot(e, e).sqrt()
    };
    let dx = xs
        .windows(2)
        .fold(f64::INFINITY, |a, w| a.min((w[1] - w[0]).abs()))
        .max(1e-6);
    // (the nearest point of the front is within `d` along X)
    let reach = ((d / dx).ceil() as usize).min(m) + 2;
    let mut front = vec![0.0f64; m];
    let mut out: Vec<Vec<Option<f64>>> = vec![vec![Some(0.0); m]];
    // (a pass is `d` along its profile from the one before, or more: no more than this many)
    let most = 2 * ((longest / d).ceil() as usize) + 16;
    for _ in 0..most {
        let line: Vec<[f64; 3]> = (0..m).map(|i| centre(i, front[i])).collect();
        // (the front ends with the channel, and is not gone on with past it: at a channel's
        // last X a pass is the distance from the front's end there. Gone on with straight, by
        // the front's last two points, it stepped too far wherever those two are not one
        // line: past a blade's end, where the ball comes round the end's edge, the last X's
        // profile stands back from its neighbour's, the step there was two to four times the
        // distance, and the front, ahead at the end, pushed its neighbours ahead in turn, one
        // X more with each pass: a third of the passes gone by the channel's end, the channel
        // as wide as before. Without it the leading end of a pass askew of X is the distance
        // along its profile, not square to the pass: a little nearer, at the one X)
        // (and where the front's points at two X next to each other are far apart
        // ([`FRONT_TORN`]: past a blade's end the one X's profile is over the hub, its
        // neighbour's up the blade) the line between them is not on the surface: no pass is
        // measured from it, only from its own X's point)
        let torn = |j: usize| {
            let e = sub(line[j + 1], line[j]);
            dot(e, e).sqrt() > FRONT_TORN * d.max((xs[j + 1] - xs[j]).abs())
        };
        let dist = |i: usize, c: [f64; 3]| -> f64 {
            let own = {
                let e = sub(c, line[i]);
                dot(e, e).sqrt()
            };
            if m < 2 {
                return own;
            }
            let (lo, hi) = (i.saturating_sub(reach), (i + reach).min(m - 1));
            (lo..hi).fold(own, |best, j| {
                if torn(j) {
                    best
                } else {
                    best.min(to_line(c, line[j], line[j + 1]))
                }
            })
        };
        let mut pass: Vec<Option<f64>> = vec![None; m];
        let mut next = front.clone();
        for i in 0..m {
            let rest = lens[i] - front[i];
            if rest <= 1e-9 || dist(i, centre(i, lens[i])) <= d * (1.0 + 1e-6) {
                continue;
            }
            // (the step along this profile that is `d` from the front)
            let (mut s0, mut s1) = (front[i], front[i]);
            while s1 < lens[i] {
                s1 = (s1 + 0.25 * d).min(lens[i]);
                if dist(i, centre(i, s1)) >= d {
                    break;
                }
                s0 = s1;
            }
            for _ in 0..24 {
                let mid = 0.5 * (s0 + s1);
                if dist(i, centre(i, mid)) >= d {
                    s1 = mid;
                } else {
                    s0 = mid;
                }
            }
            let step = (s1 - front[i]).max(1e-9);
            let s = if rest >= 2.0 * step {
                front[i] + step
            } else {
                front[i] + 0.5 * rest
            };
            next[i] = s;
            pass[i] = Some((s / whole(i)).min(1.0));
        }
        // (one point is not a pass: the tool would come down and go up again)
        for (i0, i1) in surface_runs(&pass) {
            if i0 == i1 && m > 1 {
                pass[i0] = None;
                next[i0] = front[i0];
            }
        }
        if pass.iter().all(|p| p.is_none()) {
            break;
        }
        out.push(pass);
        front = next;
    }
    out.push((0..m).map(|i| end(i).is_none().then_some(1.0)).collect());
    out
}

/// (`pass_spacing: on_surface`) The front of what is cut, at two X next to each other, is a line
/// on the surface only where its two points are no further apart than this many times the
/// pass distance (or the X step, the larger): see [`surface_layout`].
const FRONT_TORN: f64 = 4.0;

/// The ball's centre in the part's frame, `s` along the profile `prof` of the X `x` (the tip's
/// points with the length to each, [`Side::profile`]).
fn profile_centre(side: &Side, x: f64, prof: &[(f64, f64, f64)], s: f64, ball: f64) -> [f64; 3] {
    let k = prof.partition_point(|p| p.2 < s).clamp(1, prof.len() - 1);
    let (p, q) = (prof[k - 1], prof[k]);
    let t = if q.2 - p.2 > 1e-12 {
        ((s - p.2) / (q.2 - p.2)).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let (a, z) = (p.0 + (q.0 - p.0) * t, p.1 + (q.1 - p.1) * t + ball);
    let (sn, cs) = a.to_radians().dsin_cos();
    let y = side.y_at(x);
    [x, cs * y + sn * z, cs * z - sn * y]
}

/// (`pass_spacing: on_surface`, both sides) Where this side's profiles reach the other side's
/// last pass, the length along each: `other(i)` is the ball's centres of the other side's last
/// passes at the X of index `i`. The two sides' last passes are each half a stepover past the
/// floor's middle, a stepover apart: the other's is that far before this profile's end, and the
/// ball rests in the same place there whichever side the tool is off the axis on. This side's
/// passes then stop short of it as they would of their own last pass, and that one, and those
/// beside it that the other side has cut already, are not cut again. None at an X: no last pass
/// of the other side is found on the profile there (the sides' channels differ, or the other's
/// last pass is past this profile's end); the side keeps its own.
///
/// This counts on the other side's last pass being cut. The plan does not know which moves the
/// shank check leaves out after it ([`super::flowline_reach`]: the flutes shorter than the
/// channel is deep): where it leaves the other side's last pass out this side does not cut it
/// in its place, and the strip between the two sides stays (by fraction each side cuts its own
/// last pass, half a stepover past the middle). Said in the docs; not made up for here.
fn surface_meet<'a>(
    side: &Side,
    xs: &[f64],
    profs: &[Vec<(f64, f64, f64)>],
    ball: f64,
    d: f64,
    other: &dyn Fn(usize) -> &'a [[f64; 3]],
) -> Vec<Option<f64>> {
    let far = |a: [f64; 3], b: [f64; 3]| (a[1] - b[1]).dhypot(a[2] - b[2]);
    (0..xs.len())
        .map(|i| {
            let len = profs[i][profs[i].len() - 1].2;
            let end = profile_centre(side, xs[i], &profs[i], len, ball);
            // (the other side's nearest: its channel here)
            let q = *other(i)
                .iter()
                .min_by(|a, b| far(**a, end).total_cmp(&far(**b, end)))?;
            if far(q, end) > 2.5 * d {
                return None;
            }
            // (where on this profile, within three stepovers of its end)
            let at = |k: usize| (len - 3.0 * d * k as f64 / 192.0).max(0.0);
            let gap = |k: usize| far(profile_centre(side, xs[i], &profs[i], at(k), ball), q);
            let k = (0..=192).min_by(|&a, &b| gap(a).total_cmp(&gap(b)))?;
            (gap(k) < 0.1 * d).then(|| at(k))
        })
        .collect()
}

/// The stretches of X (first and last index) where a pass of [`surface_layout`] is.
fn surface_runs(pass: &[Option<f64>]) -> Vec<(usize, usize)> {
    let mut runs: Vec<(usize, usize)> = Vec::new();
    for (i, v) in pass.iter().enumerate() {
        if v.is_none() {
            continue;
        }
        match runs.last_mut() {
            Some(r) if r.1 + 1 == i => r.1 = i,
            _ => runs.push((i, i)),
        }
    }
    runs
}

/// A stretch of a pass cuts what the passes before it cut (`pass_spacing: on_surface` drops
/// it): every one of its points (X, tip Z, A) within this share of the pass distance of the
/// last point cut at its X.
const SAME_STRIP: f64 = 0.05;

/// (`pass_spacing: on_surface`) A stretch of a pass that starts this many stepovers along X, at
/// the most, from where the one before it ended is gone on to along the surface; further, the
/// tool lifts and comes down again.
const SURFACE_HOP: f64 = 4.0;

fn same_strip(qs: &[[f64; 3]], idx: &[usize], cut: &[Option<[f64; 3]>], ball: f64, d: f64) -> bool {
    qs.iter().zip(idx).all(|(q, &i)| {
        cut[i].is_some_and(|p| {
            let rho = (0.5 * (p[1] + q[1]) + ball).abs();
            (q[1] - p[1]).dhypot(rho * (q[2] - p[2]).to_radians()) < SAME_STRIP * d
        })
    })
}

/// The flowline passes on the channels' walls, one side or both, the tool upright off the axis
/// in Y: a wall leaning over its channel (Mar's impeller: one side of each blade) is hidden from
/// a tool over the axis. Each pass keeps its share of the way along the wall and the floor's
/// half below it, at every X: the passes a stepover apart along the surface, not round the axis
/// (which leaves terraces on a steep wall). With `pass_spacing: on_surface` each pass is a stepover
/// from the one before it instead, only at the X where it fits ([`surface_layout`]). With `sel`
/// (the picked faces alone) only where the ball touches them, up between. Returns the lowest tip
/// radius used.
pub fn rotary_flowline_sides(
    b: &mut Builder,
    mesh: &crate::mesh::Mesh,
    sel: Option<(&crate::mesh::Mesh, &crate::mesh::Mesh)>,
    cutter: crate::dropcutter::Cutter,
    safe_r: f64,
    op: &RotaryFlowline,
) -> Result<f64, String> {
    use crate::dropcutter::Cutter;
    if op.stepover_mm <= 0.0 || op.sample_mm <= 0.0 {
        return Err("stepover_mm and sample_mm must be > 0".into());
    }
    for (name, v) in [
        ("lead_in_mm", op.lead_in_mm),
        ("pencil_lead_in_mm", op.pencil_lead_in_mm),
    ] {
        if !(crate::job::LEAD_IN_MIN..=crate::job::LEAD_IN_MAX).contains(&v) {
            return Err(format!(
                "{name} must be between {} and {} mm",
                crate::job::LEAD_IN_MIN,
                crate::job::LEAD_IN_MAX
            ));
        }
    }
    let ball = match cutter {
        Cutter::Ball { radius } => radius,
        Cutter::TaperedBall { tip_radius, .. } => tip_radius,
        _ => return Err("a rotary flowline on blade sides needs a ball tool".into()),
    };
    let floor = op.min_radius.max(0.0);
    let [x0, x1] = [
        op.x_range[0].min(op.x_range[1]),
        op.x_range[0].max(op.x_range[1]),
    ];
    let m = ((x1 - x0) / op.sample_mm).ceil().max(1.0) as usize;
    let xs: Vec<f64> = (0..=m)
        .map(|i| x0 + (x1 - x0) * i as f64 / m as f64)
        .collect();
    let most = OFFSET_SHARE * mesh.max_radius();
    let signs: &[f64] = match op.sides {
        FlowSides::OverAxis => return Err("no blade side to finish".into()),
        FlowSides::Plus => &[1.0],
        FlowSides::Minus => &[-1.0],
        FlowSides::Both => &[1.0, -1.0],
    };
    if op.y_offset < 0.0 || op.y_offset > mesh.max_radius() {
        return Err(format!(
            "a Y offset of {} mm: from 0 to the part's radius, {:.2} mm",
            op.y_offset,
            mesh.max_radius()
        ));
    }
    let dc = crate::index_cache::offset(mesh, cutter);
    // (the part's winding, for the ball's side: see SideClear)
    let mc = crate::left3d::check_mesh(mesh);
    let out = mc.faces_out();
    let beside_of = sel.map(|(f, by)| Beside {
        beside: by,
        picked: f,
        out,
    });
    let picked = sel
        .zip(beside_of.as_ref())
        .map(|((f, by), w)| Picked::new(mesh, f, by, w, ball));
    // (the drop itself, not its Rc: shared with the threads asking ahead)
    let od: &crate::dropcutter::OffsetDrop = &dc;
    let tipf = move |x: f64, a: f64, y: f64, fl: f64| od.tip(x, a, y, fl);
    // (Mar: "'face the walls' doesn't seem to vary Y": a typed offset is each side's Y to start
    // from, as rotary wall finishing takes it, Y varying from there)
    // (the walls' normals turn the tool toward them: from a mesh wound outward)
    let turned: crate::mesh::Mesh;
    let wound = if mc.out_sign() < 0.0 {
        turned = crate::mesh::Mesh {
            triangles: mesh.triangles.iter().map(|t| [t[0], t[2], t[1]]).collect(),
            faces: Vec::new(),
        };
        &turned
    } else {
        mesh
    };
    let facing = op.follow_walls.then(|| Facing {
        near: Near::new(
            wound,
            (0.5 * ball).max(0.2),
            ball + op.leave_radial.max(0.0) + 0.5,
        ),
        ball,
        most: most.max(op.y_offset),
        y_lim: op.y_lim(),
        tip: &tipf,
        leave: op.leave_radial,
        floor,
        tol: op.tolerance.max(1e-4),
        sample: op.sample_mm,
        feeds: (
            op.feed,
            op.plunge_feed,
            op.ramp_angle.clamp(0.0, 89.0).to_radians().dtan(),
        ),
        clear: None,
        smooth: op.lean == Lean::Smooth,
    });
    let fc = facing.as_ref();
    let ys: Vec<f64> = if op.y_offset > 0.0 {
        signs.iter().map(|s| s * op.y_offset).collect()
    } else {
        signs
            .iter()
            .map(|&s| {
                // (the picked walls; a floor alone picked: the part's)
                let mut pts = wanted(sel.map(|s| s.0).unwrap_or(mesh), [x0, x1], ball, s > 0.0);
                if pts.is_empty() && sel.is_some() {
                    pts = wanted(mesh, [x0, x1], ball, s > 0.0);
                }
                best_offset(&dc, &pts, ball, s, most, floor).0
            })
            .collect()
    };
    // (Mar, 2026-12-17: the op's Y range) each side's Y kept within it; a side whose Y would have
    // to be of the other sign (its wall out of the range's reach) left out
    let lim = op.y_lim();
    let (signs, ys): (Vec<f64>, Vec<f64>) = signs
        .iter()
        .zip(ys)
        .filter_map(|(&s, y)| {
            let c = y.clamp(lim[0], lim[1]);
            if c * s < -1e-9 {
                b.warnings.push(format!(
                    "rotary flowline: the Y range [{}, {}] keeps the tool off the blades' A{} sides (they need Y {} 0); not finished",
                    lim[0],
                    lim[1],
                    if s > 0.0 { "+" } else { "-" },
                    if s > 0.0 { ">=" } else { "<=" },
                ));
                None
            } else {
                Some((s, c))
            }
        })
        .unzip();
    if signs.is_empty() {
        return Ok(f64::INFINITY);
    }
    // (survey item 4, `side_y` per_x: each side's Y worked out for each stretch of X, the whole
    // op's Y where a stretch has no wall of its own; that Y only the seed the turned poses start
    // from)
    let yprofs: Vec<Vec<(f64, f64)>> = if op.side_y == SideY::PerX && op.y_offset == 0.0 {
        ys.iter()
            .zip(&signs)
            .map(|(&y, &s)| {
                let src = sel.map(|s| s.0).unwrap_or(mesh);
                per_x_offsets([x0, x1], y, |lo, hi| {
                    let mut pts = wanted(src, [lo, hi], ball, s > 0.0);
                    if pts.is_empty() && sel.is_some() {
                        pts = wanted(mesh, [lo, hi], ball, s > 0.0);
                    }
                    (!pts.is_empty()).then(|| best_offset(&dc, &pts, ball, s, most, floor).0)
                })
                .into_iter()
                .map(|(x, y)| (x, y.clamp(lim[0], lim[1])))
                .collect()
            })
            .collect()
    } else {
        vec![Vec::new(); ys.len()]
    };
    let mut out: Vec<Move> = Vec::new();
    let mut lowest = f64::INFINITY;
    let mut at: Option<([f64; 3], f64)> = None;
    // (Mar: "the spinners just spin without progress": the impeller's wheel stood at a third for
    // 25 s) each side its share of the operation, a sixth of it the surface sampled, the rest its
    // channels' passes, told as they go
    let sides = ys.len().max(1);
    let side_of = |i: usize| Side {
        dc: &dc,
        op,
        floor,
        y: ys[i],
        ys: &yprofs[i],
        inward: -signs[i],
        tol: op.tolerance.max(1e-4),
        two_sided: op.two_sided_tolerance,
        keep: None,
        feeds: (
            op.feed,
            op.plunge_feed,
            op.ramp_angle.clamp(0.0, 89.0).to_radians().dtan(),
        ),
    };
    // (review item C3) one way: the wall on the tool's right on every pass. The
    // A+ side's wall is up in A from its passes, towards +Y under the tool: its passes go
    // towards -X; the A- side's towards +X
    let one_way = op.cut_direction == CutDirection::OneWay;
    let na = (360.0 / SEARCH_DEG).round() as usize;
    let dxs = (x1 - x0) / m as f64;
    let ix_of = |x: f64| (((x - x0) / dxs.max(1e-12)).round().max(0.0) as usize).min(xs.len() - 1);
    // each side's surface and channels first, then its passes: both sides' channels are needed to
    // find where their passes meet
    let mut scans: Vec<(Vec<Vec<f64>>, Vec<Channel>)> = Vec::with_capacity(sides);
    for i in 0..ys.len() {
        // (all the sides' surfaces first, to 280, each its share)
        let (share, base) = (SURFACE_END / sides, SURFACE_END * i / sides);
        let side = side_of(i);
        // (the search's drops, once; between two about as high, between them)
        crate::step_span(Some((base, base + share)));
        let rows: Vec<Vec<f64>> = xs
            .iter()
            .enumerate()
            .map(|(ix, &x)| {
                crate::phase_step("surface", ix, xs.len());
                let mut row = vec![0.0; na];
                for k in (0..na).step_by(COARSE) {
                    row[k] = side.cl(x, k as f64 * SEARCH_DEG);
                }
                for k in (0..na).step_by(COARSE) {
                    let (p, q) = (row[k], row[(k + COARSE) % na]);
                    for j in 1..COARSE {
                        row[k + j] = if (p - q).abs() < LEVEL {
                            p + (q - p) * j as f64 / COARSE as f64
                        } else {
                            side.cl(x, (k + j) as f64 * SEARCH_DEG)
                        };
                    }
                }
                row
            })
            .collect();
        let cached = |x: f64, a: f64| {
            rows[ix_of(x)][((a.rem_euclid(360.0) / SEARCH_DEG).round() as usize) % na]
        };
        let chans = channels(&cached, &xs, op.wall_height.max(0.0), true);
        scans.push((rows, chans));
    }
    // (Mar: "flowline finishing with both offsets ... leaves a gap in the middle") where each
    // side's passes end: halfway between its channel's edges in its own A, the two sides stopped
    // about 10 degrees apart on Mar's impeller (a 2 mm ball 2 mm off): off the axis the ball's
    // centre is `atan(y / (z + r))` round from the A it is under, more on the floor than at the
    // walls' tops, and each side sees the walls a little differently. Both sides now aim at one
    // middle, the mean of the two's, as the part's own angle, and half a stepover past it (the
    // ball's angle is found from the surface sampled: the two last passes overlap, not just meet).
    // Both over the axis (the offsets worked out to 0): halfway, the same middle for both.
    let mids: Vec<Vec<Vec<f64>>> = (0..scans.len())
        .map(|i| {
            let side = side_of(i);
            // (between the search's drops in proportion: the middle found moves smoothly)
            let z_at = |j: usize, x: f64, a: f64| {
                let row = &scans[j].0[ix_of(x)];
                let u = a.rem_euclid(360.0) / SEARCH_DEG;
                let k = u.floor() as usize % na;
                row[k] + (row[(k + 1) % na] - row[k]) * u.fract()
            };
            // (the ball's centre round the axis, in A: A and its turn off the A it is under)
            let seen = |j: usize, x: f64, a: f64| {
                a + side_of(j).y_at(x).datan2(z_at(j, x, a) + ball).to_degrees()
            };
            scans[i]
                .1
                .iter()
                .map(|c| {
                    (0..c.xs.len())
                        .map(|k| {
                            let (x, lo, hi) = (c.xs[k], c.lo[k], c.hi[k]);
                            let half = 0.5 * (lo + hi);
                            // (both over the axis: the same middle already)
                            if scans.len() < 2
                                || (side.y_at(x) == 0.0 && side_of(1 - i).y_at(x) == 0.0)
                            {
                                return half;
                            }
                            let j = 1 - i;
                            let own = seen(i, x, half);
                            // (the other side's channel there, its middle nearest)
                            let Some(other) = scans[j]
                                .1
                                .iter()
                                .filter_map(|d| {
                                    let kk = d.xs.iter().position(|&v| (v - x).abs() < 1e-9)?;
                                    let q = seen(j, x, 0.5 * (d.lo[kk] + d.hi[kk]));
                                    Some(q + ((own - q) / 360.0).round() * 360.0)
                                })
                                .min_by(|p, q| (p - own).abs().total_cmp(&(q - own).abs()))
                                .filter(|q| (q - own).abs() < 0.5 * (hi - lo))
                            else {
                                return half;
                            };
                            let rho = side.y_at(x).dhypot(z_at(i, x, half) + ball).max(1e-6);
                            let want = 0.5 * (own + other)
                                + side.inward * (0.5 * op.stepover_mm / rho).to_degrees();
                            // (the ball's angle rises with A on the floor: halved where it is met)
                            let g = |a: f64| seen(i, x, a) - want;
                            let (mut a0, mut a1) = (lo, hi);
                            if g(a0) > 0.0 || g(a1) < 0.0 {
                                return half;
                            }
                            for _ in 0..30 {
                                let mid = 0.5 * (a0 + a1);
                                if g(mid) < 0.0 {
                                    a0 = mid;
                                } else {
                                    a1 = mid;
                                }
                            }
                            0.5 * (a0 + a1)
                        })
                        .collect()
                })
                .collect()
        })
        .collect();
    // (review item C2, even on the surface) the first side's last passes, the ball's centres at
    // each X: the second side's passes go up to them. Not with a Y or an A range: a stretch of
    // the first side's last pass may be left out there.
    let mut lasts: Vec<Vec<[f64; 3]>> = vec![Vec::new(); xs.len()];
    let whole = op.y_range.is_none() && (op.a_range[1] - op.a_range[0]).abs() >= 360.0 - 1e-9;
    for (si, (&sign, (_, chans))) in signs.iter().zip(&scans).enumerate() {
        // (then all the sides' passes, 280 to PLAN_END, each its share)
        let share = (PLAN_END - SURFACE_END) / sides;
        let base = SURFACE_END + (PLAN_END - SURFACE_END) * si / sides;
        let side = side_of(si);
        crate::step_span(Some((base, base + share)));
        for (ci, c) in chans.iter().enumerate() {
            if crate::budget::over() {
                break;
            }
            crate::phase_step("passes", ci, chans.len());
            let profs: Vec<Vec<(f64, f64, f64)>> = (0..c.xs.len())
                .map(|i| {
                    let top = if sign > 0.0 { c.hi[i] } else { c.lo[i] };
                    // (review item C4, `tip_lands`: from the land on top of the wall)
                    let top = if op.tip_lands {
                        let row = &scans[si].0[ix_of(c.xs[i])];
                        side.land_top(c.xs[i], top, row, sign, sides == 2)
                    } else {
                        top
                    };
                    side.profile(c.xs[i], top, mids[si][ci][i])
                })
                .collect();
            let longest = profs.iter().fold(0.0f64, |m, p| m.max(p[p.len() - 1].2));
            let n = ((longest / op.stepover_mm).ceil() as usize).max(1);
            // (review item C2) even on the surface: the passes this far apart along every
            // profile, each only at the X where it fits
            let surface = op.pass_spacing == PassSpacing::OnSurface;
            let apart = op.stepover_mm;
            // (the second side: up to the first side's last pass, where the two meet)
            let ends = if surface && si == 1 && sides == 2 && picked.is_none() && whole {
                surface_meet(&side, &c.xs, &profs, ball, apart, &|i| {
                    lasts[ix_of(c.xs[i])].as_slice()
                })
            } else {
                Vec::new()
            };
            let layout = if surface {
                surface_layout(&side, &c.xs, &profs, ball, apart, &ends)
            } else {
                Vec::new()
            };
            if surface && si == 0 {
                for (i, prof) in profs.iter().enumerate() {
                    let len = prof[prof.len() - 1].2;
                    lasts[ix_of(c.xs[i])].push(profile_centre(&side, c.xs[i], prof, len, ball));
                }
            }
            let n = if surface { layout.len() - 1 } else { n };
            // (the last point cut at each X, with `turn`)
            let mut cut: Vec<Option<[f64; 3]>> = vec![None; if surface { c.xs.len() } else { 0 }];
            // (pass `k` towards -X: one way on the A+ side, else every other one. Even on the
            // surface, one way, each of a pass's stretches goes that way too)
            let back = |k: usize| if one_way { sign > 0.0 } else { k % 2 == 1 };
            let i0 = if back(0) { c.xs.len() - 1 } else { 0 };
            let start = side.on(c.xs[i0], &profs[i0], 0.0);
            let a0 = match at {
                Some((p, py)) => {
                    out.push(upright(p[0], py, safe_r, p[2], None));
                    start[2] + ((p[2] - start[2]) / 360.0).round() * 360.0
                }
                None => start[2] + ((b.a - start[2]) / 360.0).round() * 360.0,
            };
            let turn = a0 - start[2];
            if let Some(pk) = &picked {
                // (the last pose at the safe height said above is where it was: no move)
                if at.is_some() {
                    out.pop();
                }
                // only where the ball touches what is picked
                let on = |p: [f64; 3]| pk.on(p[0], side.y_at(p[0]), p[1] - op.leave_radial, p[2]);
                // (review item C5, two_sided_tolerance: brought down onto the part only on the
                // picks)
                let side = Side {
                    keep: Some(&on),
                    ..side
                };
                // the point of pass `k` at X index `i`; one on the picks with the ball's side
                // against an unpicked wall (a pass beside a blade's root) is held off it, along
                // the profile, to just clear of the wall, where the pass still cuts what is up
                // to it (the picks' own edge lifts it as before)
                let point = |i: usize, k: usize| -> [f64; 3] {
                    let v = if surface {
                        layout[k][i].unwrap_or(1.0)
                    } else {
                        k as f64 / n as f64
                    };
                    let mut q = side.on(c.xs[i], &profs[i], v);
                    q[2] += turn;
                    let (y, lr) = (side.y_at(q[0]), op.leave_radial);
                    if !pk.touches(q[0], y, q[1] - lr, q[2]) || on(q) {
                        return q;
                    }
                    let len = profs[i][profs[i].len() - 1].2.max(1e-9);
                    let at = |v: f64, dx: f64| {
                        let mut q = side.on(c.xs[i] + dx, &profs[i], v.clamp(0.0, 1.0));
                        q[2] += turn;
                        q
                    };
                    // (along the profile either way, or along X where the wall faces it: a pass
                    // end a ball's radius from a blade's end; within the X range)
                    for mm in [0.01, 0.02, 0.04, 0.08, 0.16, 0.32] {
                        for (dv, dx) in [(mm / len, 0.0), (-mm / len, 0.0), (0.0, mm), (0.0, -mm)] {
                            let xx = c.xs[i] + dx;
                            let v1 = (v + dv).clamp(0.0, 1.0);
                            if xx < x0 || xx > x1 || !on(at(v1, dx)) {
                                continue;
                            }
                            let (mut bad, mut good) = ((v, 0.0), (v1, dx));
                            for _ in 0..8 {
                                let m = (0.5 * (bad.0 + good.0), 0.5 * (bad.1 + good.1));
                                if on(at(m.0, m.1)) {
                                    good = m;
                                } else {
                                    bad = m;
                                }
                            }
                            return at(good.0, good.1);
                        }
                    }
                    q
                };
                let lerp = |p: [f64; 3], q: [f64; 3], t: f64| side.between(p, q, t);
                let edge = |p: [f64; 3], q: [f64; 3], p_on: bool| {
                    let len = (q[0] - p[0]).dhypot(q[1] - p[1])
                        + safe_r * (q[2] - p[2]).to_radians().abs();
                    boundary(p, q, p_on, &lerp, &on, len)
                };
                let mut last: Option<([f64; 3], Pose4)> = None;
                // (where it is down: the point at the side's Y, and as it faces the wall)
                let mut down: Option<([f64; 3], Pose4)> = None;
                // (even on the surface: the X index the last stretch ended at)
                let mut here: Option<usize> = None;
                for k in 0..=n {
                    if crate::budget::over() {
                        break;
                    }
                    crate::phase_step("passes", ci * (n + 1) + k, chans.len() * (n + 1));
                    // (even on the surface: the pass's stretches, each where it fits)
                    let mut runs: Vec<Vec<usize>> = if surface {
                        surface_runs(layout.get(k).map_or(&[], |p| p.as_slice()))
                            .into_iter()
                            .map(|(i0, i1)| (i0..=i1).collect())
                            .collect()
                    } else {
                        vec![(0..c.xs.len()).collect()]
                    };
                    if back(k) {
                        runs.reverse();
                        for idx in &mut runs {
                            idx.reverse();
                        }
                    }
                    // (one way: up from the last pass's end, this one's start come onto anew)
                    if one_way {
                        if let Some((_, p)) = down.take() {
                            out.push(upright(p[0], p[1], safe_r, p[3], None));
                            at = Some(([p[0], p[2], p[3]], p[1]));
                        }
                        last = None;
                    }
                    for idx in runs {
                        let qs: Vec<[f64; 3]> = idx.iter().map(|&i| point(i, k)).collect();
                        if surface {
                            if same_strip(&qs, &idx, &cut, ball, apart) {
                                continue;
                            }
                            // (not on from where the tool is: up, and down again at its start)
                            if here != Some(idx[0]) {
                                if let Some((_, p)) = down.take() {
                                    out.push(upright(p[0], p[1], safe_r, p[3], None));
                                    at = Some(([p[0], p[2], p[3]], p[1]));
                                }
                                last = None;
                            }
                            for (&i, &q) in idx.iter().zip(&qs) {
                                cut[i] = Some(q);
                            }
                            here = idx.last().copied();
                        }
                        let (q4s, _) = side.facings(fc, &qs);
                        for (&q, &q4) in qs.iter().zip(&q4s) {
                            let prev = last.replace((q, q4));
                            match (down, on(q)) {
                                (Some(p), true) => {
                                    side.follow(fc, &mut out, p, (q, q4));
                                    lowest = lowest.min(q4[1].dhypot(q4[2]));
                                    down = Some((q, q4));
                                }
                                (None, false) => {}
                                (Some(p), false) => {
                                    let e = edge(p.0, q, true);
                                    let e4 = side.facing_at(fc, e, p, (q, q4));
                                    side.follow(fc, &mut out, p, (e, e4));
                                    out.push(upright(e4[0], e4[1], safe_r, e4[3], None));
                                    at = Some(([e4[0], e4[2], e4[3]], e4[1]));
                                    down = None;
                                }
                                (None, true) => {
                                    let e = prev.map_or(q, |p| edge(p.0, q, false));
                                    let e4 = match prev {
                                        Some(pp) => side.facing_at(fc, e, pp, (q, q4)),
                                        None => side.facing(fc, e),
                                    };
                                    if let Some((p, py)) = at {
                                        out.push(upright(p[0], py, safe_r, p[2], None));
                                    }
                                    out.push(upright(e4[0], e4[1], safe_r, e4[3], None));
                                    out.push(upright(
                                        e4[0],
                                        e4[1],
                                        e4[2] + op.lead_in_mm,
                                        e4[3],
                                        None,
                                    ));
                                    out.push(upright(
                                        e4[0],
                                        e4[1],
                                        e4[2],
                                        e4[3],
                                        Some(op.plunge_feed),
                                    ));
                                    side.follow(fc, &mut out, (e, e4), (q, q4));
                                    lowest =
                                        lowest.min(e4[1].dhypot(e4[2])).min(q4[1].dhypot(q4[2]));
                                    down = Some((q, q4));
                                }
                            }
                        }
                    }
                }
                // (survey item 8) the rolling ball's fillet pencil, where the ball touches what is
                // picked; a jump, or off the picks, lifts the tool
                if op.fillet_pencil
                    && op.fillet_find == FilletFind::RollingBall
                    && !crate::budget::over()
                {
                    let idx: Vec<usize> = if back(n + 1) {
                        (0..c.xs.len()).rev().collect()
                    } else {
                        (0..c.xs.len()).collect()
                    };
                    // (one way: up from the last pass's end, in at the pencil pass's start)
                    if one_way {
                        if let Some((_, p)) = down.take() {
                            out.push(upright(p[0], p[1], safe_r, p[3], None));
                            at = Some(([p[0], p[2], p[3]], p[1]));
                        }
                    }
                    // (even on the surface the passes may have ended anywhere along the channel:
                    // up, if the pencil pass starts far from there)
                    if let (true, Some((q, p))) = (surface, down) {
                        if (q[0] - c.xs[idx[0]]).abs() > SURFACE_HOP * apart {
                            out.push(upright(p[0], p[1], safe_r, p[3], None));
                            at = Some(([p[0], p[2], p[3]], p[1]));
                            down = None;
                        }
                    }
                    for q in rolling(&side, &c.xs, &profs, &idx, ball) {
                        let q = q.map(|mut q| {
                            q[2] += turn;
                            q
                        });
                        match (down, q.filter(|&q| on(q))) {
                            (Some(p), Some(q)) => {
                                let q4 = side.facing(fc, q);
                                side.follow(fc, &mut out, p, (q, q4));
                                lowest = lowest.min(q4[1].dhypot(q4[2]));
                                down = Some((q, q4));
                            }
                            (Some(p), None) => {
                                let p4 = p.1;
                                out.push(upright(p4[0], p4[1], safe_r, p4[3], None));
                                at = Some(([p4[0], p4[2], p4[3]], p4[1]));
                                down = None;
                            }
                            (None, Some(q)) => {
                                let q4 = side.facing(fc, q);
                                if let Some((p, py)) = at {
                                    out.push(upright(p[0], py, safe_r, p[2], None));
                                }
                                out.push(upright(q4[0], q4[1], safe_r, q4[3], None));
                                out.push(upright(q4[0], q4[1], q4[2] + op.lead_in_mm, q4[3], None));
                                out.push(upright(q4[0], q4[1], q4[2], q4[3], Some(op.plunge_feed)));
                                lowest = lowest.min(q4[1].dhypot(q4[2]));
                                down = Some((q, q4));
                            }
                            (None, None) => {}
                        }
                    }
                }
                if let Some((_, p)) = down {
                    out.push(upright(p[0], p[1], safe_r, p[3], None));
                    at = Some(([p[0], p[2], p[3]], p[1]));
                }
                continue;
            }
            let s3 = [start[0], start[1], a0];
            // (the first pass's points, posed together: its first point is the start)
            let pass = |k: usize| -> Vec<[f64; 3]> {
                let idx: Vec<usize> = if !back(k) {
                    (0..c.xs.len()).collect()
                } else {
                    (0..c.xs.len()).rev().collect()
                };
                idx.iter()
                    .map(|&i| {
                        let mut q = side.on(c.xs[i], &profs[i], k as f64 / n as f64);
                        q[2] += turn;
                        q
                    })
                    .collect()
            };
            let mut first: Option<(Vec<[f64; 3]>, Vec<Pose4>)> = None;
            let s4 = match fc {
                Some(f) if f.smooth => {
                    let qs = pass(0);
                    let (q4s, _) = side.facings(fc, &qs);
                    let s4 = if qs.first() == Some(&s3) {
                        q4s[0]
                    } else {
                        side.facing(fc, s3)
                    };
                    first = Some((qs, q4s));
                    s4
                }
                _ => side.facing(fc, s3),
            };
            out.push(upright(s4[0], s4[1], safe_r, s4[3], None));
            out.push(upright(s4[0], s4[1], s4[2] + op.lead_in_mm, s4[3], None));
            out.push(upright(s4[0], s4[1], s4[2], s4[3], Some(op.plunge_feed)));
            let mut p: Pt = (s3, s4);
            // up to the safe radius from where the tool is, over `q4` and in by the lead-in `lead`
            let relink = |out: &mut Vec<Move>, from: Pose4, q4: Pose4, lead: f64| {
                out.push(upright(from[0], from[1], safe_r, from[3], None));
                out.push(upright(q4[0], q4[1], safe_r, q4[3], None));
                out.push(upright(q4[0], q4[1], q4[2] + lead, q4[3], None));
                out.push(upright(q4[0], q4[1], q4[2], q4[3], Some(op.plunge_feed)));
            };
            // (whether the passes end at the channel's last X: the pencil pass starts there and
            // goes towards -X. One way: whether the passes go towards -X)
            let mut ended_back = n.is_multiple_of(2);
            // (review item C2) even on the surface: each pass's stretches, the nearer end of the
            // nearest first; on from where the tool is along the surface where that is near
            // ([`SURFACE_HOP`]), else up and down again. One way (review item C3): each pass's
            // stretches in turn the pass's way along X, each cut that way; the first up from the
            // last pass and in again, the others gone on to along the surface where near, as
            // above (they start ahead of where the tool is), else up and in again
            let mut here = i0;
            for (k, places) in layout.iter().enumerate() {
                if crate::budget::over() {
                    break;
                }
                crate::phase_step("passes", ci * (n + 1) + k, chans.len() * (n + 1));
                let mut runs = surface_runs(places);
                // (one way: no stretch of this pass cut yet, after the first pass)
                let mut fresh = one_way && k > 0;
                while !runs.is_empty() {
                    let (i0, i1, forward) = if one_way {
                        // (the pass's way along X: the furthest back stretch first)
                        let j = if back(k) {
                            (0..runs.len()).max_by_key(|&j| runs[j].1)
                        } else {
                            (0..runs.len()).min_by_key(|&j| runs[j].0)
                        }
                        .unwrap_or(0);
                        let (i0, i1) = runs.remove(j);
                        (i0, i1, !back(k))
                    } else {
                        let far = |r: &(usize, usize)| r.0.abs_diff(here).min(r.1.abs_diff(here));
                        let j = (0..runs.len()).min_by_key(|&j| far(&runs[j])).unwrap_or(0);
                        let (i0, i1) = runs.remove(j);
                        (i0, i1, i0.abs_diff(here) <= i1.abs_diff(here))
                    };
                    let idx: Vec<usize> = if forward {
                        (i0..=i1).collect()
                    } else {
                        (i0..=i1).rev().collect()
                    };
                    let (qs, q4s) = match first.take() {
                        Some(f) if k == 0 => f,
                        _ => {
                            let qs: Vec<[f64; 3]> = idx
                                .iter()
                                .map(|&i| {
                                    let v = places[i].unwrap_or(1.0);
                                    let mut q = side.on(c.xs[i], &profs[i], v);
                                    q[2] += turn;
                                    q
                                })
                                .collect();
                            if same_strip(&qs, &idx, &cut, ball, apart) {
                                continue;
                            }
                            let (q4s, _) = side.facings(fc, &qs);
                            (qs, q4s)
                        }
                    };
                    // (a stretch that starts within a few stepovers along X of where the tool is:
                    // on to it along the surface, between passes cut already)
                    let hop = (c.xs[idx[0]] - c.xs[here]).abs();
                    for (j, (&q, &q4)) in qs.iter().zip(&q4s).enumerate() {
                        if j == 0 && (fresh || hop > SURFACE_HOP * apart) {
                            relink(&mut out, p.1, q4, op.lead_in_mm);
                        } else {
                            side.follow(fc, &mut out, p, (q, q4));
                        }
                        lowest = lowest.min(q4[1].dhypot(q4[2]));
                        p = (q, q4);
                        cut[idx[j]] = Some(q);
                    }
                    fresh = false;
                    here = idx[idx.len() - 1];
                }
            }
            // (even on the surface the last stretch may end anywhere along the channel (the
            // second side has no last pass where the first side's is): the pencil pass starts
            // at the channel's nearer end, and is gone to along the surface only from near by.
            // One way: it goes the passes' way, in again from the safe radius)
            let last_x = c.xs.len() - 1;
            if surface {
                ended_back = c.xs[here] - c.xs[0] > c.xs[last_x] - c.xs[here];
            }
            if one_way {
                ended_back = back(n + 1);
            }
            let far_off =
                |p: &Pt, q: [f64; 3]| surface && (q[0] - p.0[0]).abs() > SURFACE_HOP * apart;
            for k in 0..=n {
                if surface || crate::budget::over() {
                    break;
                }
                crate::phase_step("passes", ci * (n + 1) + k, chans.len() * (n + 1));
                let (qs, q4s) = match first.take() {
                    Some(f) if k == 0 => f,
                    _ => {
                        let qs = pass(k);
                        let (q4s, _) = side.facings(fc, &qs);
                        (qs, q4s)
                    }
                };
                for (j, (&q, &q4)) in qs.iter().zip(&q4s).enumerate() {
                    if one_way && k > 0 && j == 0 {
                        relink(&mut out, p.1, q4, op.lead_in_mm);
                    } else {
                        side.follow(fc, &mut out, p, (q, q4));
                    }
                    lowest = lowest.min(q4[1].dhypot(q4[2]));
                    p = (q, q4);
                }
            }
            // (Mar's #16) back along the wall's foot, its fillet to the floor: the tool turned to
            // face it, A and Y together, for what the passes across it leave in the corner
            // (survey item 8: the rolling ball's, followed along X; a jump lifts the tool)
            let pencil_marked = op.fillet_pencil && !crate::budget::over();
            if pencil_marked {
                out.push(Move::Comment {
                    text: super::flowline_reach::PENCIL_ON.into(),
                });
            }
            if op.fillet_pencil
                && op.fillet_find == FilletFind::RollingBall
                && !crate::budget::over()
            {
                let idx: Vec<usize> = if ended_back {
                    (0..c.xs.len()).rev().collect()
                } else {
                    (0..c.xs.len()).collect()
                };
                // (one way: up from the last pass's end, in at the pencil pass's start)
                let mut lifted = one_way;
                // (its first point: see `far_off`)
                let mut begun = false;
                for q in rolling(&side, &c.xs, &profs, &idx, ball) {
                    let Some(mut q) = q else {
                        lifted = true;
                        continue;
                    };
                    q[2] += turn;
                    let q4 = side.facing(fc, q);
                    if lifted || (!begun && far_off(&p, q)) {
                        relink(&mut out, p.1, q4, op.pencil_lead_in_mm);
                        lifted = false;
                    } else {
                        side.follow(fc, &mut out, p, (q, q4));
                    }
                    begun = true;
                    lowest = lowest.min(q4[1].dhypot(q4[2]));
                    p = (q, q4);
                }
            } else if op.fillet_pencil && !crate::budget::over() {
                let idx: Vec<usize> = if ended_back {
                    (0..c.xs.len()).rev().collect()
                } else {
                    (0..c.xs.len()).collect()
                };
                let qs: Vec<[f64; 3]> = idx
                    .iter()
                    .filter_map(|&i| {
                        let mut q = side.foot(c.xs[i], &profs[i])?;
                        q[2] += turn;
                        Some(q)
                    })
                    .collect();
                let (q4s, _) = side.facings(fc, &qs);
                for (j, (&q, &q4)) in qs.iter().zip(&q4s).enumerate() {
                    if j == 0 && (one_way || far_off(&p, q)) {
                        relink(&mut out, p.1, q4, op.pencil_lead_in_mm);
                    } else {
                        side.follow(fc, &mut out, p, (q, q4));
                    }
                    lowest = lowest.min(q4[1].dhypot(q4[2]));
                    p = (q, q4);
                }
            }
            if pencil_marked {
                out.push(Move::Comment {
                    text: super::flowline_reach::PENCIL_OFF.into(),
                });
            }
            // (Mar's #17) round the ends of the blade on this side of the channel, its leading and
            // trailing edges where they are in the X range: the tool over the axis (turned to face
            // them, A and Y together, with `follow_walls`), a level a stepover apart down the blade
            if op.edge_wrap && sign == signs[0] && !crate::budget::over() {
                // (told from the other passes by a report: the comments come out of the path)
                out.push(Move::Comment {
                    text: super::flowline_reach::WRAP_ON.into(),
                });
                // (review item C5: the levels each at one height, as the wrap makes them, the
                // option or not: one-sided, no point between brought down onto the part)
                let w = Side {
                    y: 0.0,
                    ys: &[],
                    two_sided: false,
                    ..side
                };
                let reach = 4.0 * ball + 6.0;
                // (`wrap_end_faces`: the part's own X extent; read only with it on)
                let part_x = if op.wrap_end_faces {
                    mesh.bounds().map_or([x0, x1], |(lo, hi)| [lo[0], hi[0]])
                } else {
                    [x0, x1]
                };
                let n = ((std::f64::consts::PI * (ball + 1.0) / op.sample_mm).ceil() as usize)
                    .clamp(16, 90);
                let last = c.xs.len() - 1;
                // (a side off the axis: also where the channel goes on past a blade's end, below)
                let mut ends = vec![(0, -1.0), (last, 1.0)];
                ends.extend(ends_within(
                    c,
                    &|x| scans[si].0[ix_of(x)].as_slice(),
                    op.wall_height.max(0.0),
                    &|x| side.y_at(x) != 0.0,
                ));
                for (end, dir) in ends {
                    let x_e = c.xs[end];
                    // (the channel ends with the X range: the blade's end is not in it)
                    if (dir < 0.0 && x_e <= x0 + op.sample_mm)
                        || (dir > 0.0 && x_e >= x1 - op.sample_mm)
                    {
                        continue;
                    }
                    // (inside the blade: a ball and a bit back from where its channel ends)
                    let back: Vec<usize> = if dir > 0.0 {
                        (0..=end).rev().collect()
                    } else {
                        (end..=last).collect()
                    };
                    let Some(i) = back
                        .into_iter()
                        .find(|&i| (c.xs[i] - x_e).abs() >= ball + 0.5)
                    else {
                        continue;
                    };
                    // (the channel's edge and middle are in A as this side's tool, off the axis,
                    // has them under it; the wrap's tool is over the axis: each turned to where
                    // that tool's ball had its centre, `atan(y / (z + r))` round from the A it is
                    // under, so the tool over the axis stands where it stood. Over the axis: the
                    // same A)
                    let seen = |a: f64| {
                        let y = side.y_at(c.xs[i]);
                        if y == 0.0 {
                            return a;
                        }
                        let z = side.cl(c.xs[i], a) - op.leave_radial;
                        a + y.datan2(z + ball).to_degrees()
                    };
                    let edge = if sign > 0.0 { c.hi[i] } else { c.lo[i] };
                    let o = [c.xs[i], seen(edge)];
                    let top = w.cl(o[0], o[1]);
                    let mid = seen(0.5 * (c.lo[i] + c.hi[i]));
                    // (down to the channel's floor there)
                    let bottom = w.cl(o[0], mid);
                    // (a side off the axis: the channel's middle turned so is not its lowest for
                    // the tool over the axis either, and between close-pitched blades, where the
                    // ball does not reach the floor, it stands on a blade's side, or on a crest
                    // past the channel's own span at a large offset: the levels stopped there, a
                    // millimetre or more over where the ball can go round the end, or none at
                    // all. The lowest over this channel's own span, its two edges turned so, in
                    // steps of `WRAP_PEAK_DEG`, and its A, for the levels only: whether there is
                    // something past the end is still asked at the turned middle. Over the axis:
                    // as before)
                    let (bottom, a_low) = if side.y_at(c.xs[i]) != 0.0 {
                        let (a0, a1) = (seen(c.lo[i]), seen(c.hi[i]));
                        let (a0, a1) = (a0.min(a1), a0.max(a1));
                        let n = ((a1 - a0) / WRAP_PEAK_DEG).ceil().max(0.0) as i32;
                        let (z, a) = (0..=n)
                            .map(|k| (a0 + k as f64 * WRAP_PEAK_DEG).min(a1))
                            .map(|a| (w.cl(o[0], a), a))
                            .fold((f64::INFINITY, mid), |m, p| if p.0 < m.0 { p } else { m });
                        // (the lowest at the span's end towards this side's blade: the edges
                        // turned so fell more than half the channel short of it, and the floor
                        // is further that way. Walked on downhill that way, up to
                        // `WRAP_PEAK_MOST` steps; never the other way, into the next channel)
                        let own = if sign > 0.0 { 1.0 } else { -1.0 };
                        let end = if sign > 0.0 { a1 } else { a0 };
                        if (end - a) * own < WRAP_PEAK_DEG {
                            let mut low = (z, a);
                            for k in 1..=WRAP_PEAK_MOST {
                                let b = end + own * k as f64 * WRAP_PEAK_DEG;
                                let zb = w.cl(o[0], b);
                                if zb >= low.0 - 1e-9 {
                                    break;
                                }
                                low = (zb, b);
                            }
                            low
                        } else {
                            (z, a)
                        }
                    } else {
                        (bottom, mid)
                    };
                    // (a side off the axis whose origin is not on this side's own blade's side
                    // of the channel's lowest: the turned edge fell more than half the channel
                    // short, onto the neighbour's flank, and a walk from there could take the
                    // neighbour's top. Not moved: that channel's wrap as before this fix, its
                    // origin, top and bottom as turned, the end asked at the origin, and with
                    // `wrap_end_faces` the fixed search. No part reached it in the review's
                    // sweeps: the turned edge stood at least 5 degrees on the blade's side)
                    let own = if sign > 0.0 { 1.0 } else { -1.0 };
                    let off = side.y_at(c.xs[i]) != 0.0;
                    let keep = off && (o[1] - a_low) * own <= 0.0;
                    let bottom = if keep { w.cl(o[0], mid) } else { bottom };
                    let walk = off && !keep;
                    let beyond = x_e + dir * (2.0 * ball + op.sample_mm);
                    // (the blade goes on past it: not its end; or nothing past it, the part's own
                    // end: the bar's stock is there, not air. Review item C4, `wrap_end_faces`: an
                    // end with less than that of the part past it is wrapped too, each level only
                    // where the part is under the tool and the tip in the X range, below. A side
                    // off the axis whose origin is walked asks whether the blade goes on at the
                    // origin it is walked to, below: its turned edge can stand on a longer
                    // neighbour's side)
                    if (!walk && w.above(beyond, o[1], top - op.stepover_mm))
                        || (!op.wrap_end_faces
                            && w.cl(beyond, mid) - op.leave_radial <= floor + w.tol)
                    {
                        continue;
                    }
                    // (a side off the axis: the levels from the blade's own top. The origin's A,
                    // as this side's tool saw the channel's edge, is off the blade's middle plane:
                    // the edge is the middle of where that tool meets the blade's two sides,
                    // turned by its ball's angle over the wall's top, which is the blade's middle
                    // only near the axis, and short of it, towards the channel (an offset of 4 mm
                    // on a 2 mm ball: 10 degrees short, the levels from 2 mm under the tip). So
                    // the origin is walked round towards this side's blade (`sign`: the channel's
                    // edge is that way), down and across the floor while it is low, up while the
                    // tool rises, to the first top, and set at the middle of the blade's top
                    // there (below); back the other way only where it starts high and falls that
                    // way (already past the top). Only an origin on the blade's side of the
                    // channel's lowest is walked (`walk`, above), so the first top that way is
                    // this side's blade's. Up to `WRAP_PEAK_MOST` steps. Not back along X: a
                    // blade whose top rises away from
                    // its end would take the levels from up there, over the end's height, and none
                    // of them would reach round the end)
                    let (o, top) = if walk {
                        let at = |s: i32| o[1] + s as f64 * WRAP_PEAK_DEG;
                        let z = |s: i32| w.cl(o[0], at(s));
                        let high = |z: f64| z - bottom >= op.stepover_mm;
                        let own = if sign > 0.0 { 1 } else { -1 };
                        let (z0, eps) = (z(0), 1e-9);
                        let d = if high(z0) && z(own) < z0 - eps && z(-own) > z0 + eps {
                            -own
                        } else {
                            own
                        };
                        let mut s: i32 = 0;
                        while s.abs() < WRAP_PEAK_MOST {
                            let (zc, zn) = (z(s), z(s + d));
                            if zn > zc + eps || (d == own && !high(zc)) {
                                s += d;
                            } else {
                                break;
                            }
                        }
                        // (the blade's top: what is within half a stepover of the first top, the
                        // first level's height under it. A flat top is a chord across the blade,
                        // its corners further off the axis than its middle: within the
                        // tolerance alone the corner reached first, not the middle)
                        let first = z(s);
                        let near = 0.5 * op.stepover_mm;
                        let (mut k, mut l) = (s, s);
                        while k > -WRAP_PEAK_MOST && z(k - 1) >= first - near {
                            k -= 1;
                        }
                        while l < WRAP_PEAK_MOST && z(l + 1) >= first - near {
                            l += 1;
                        }
                        let hi = (k..=l).map(z).fold(first, f64::max);
                        ([o[0], 0.5 * (at(k) + at(l))], hi.max(top))
                    } else if op.wrap_end_faces {
                        // (`wrap_end_faces` over the axis: the blade's highest point within
                        // `WRAP_PEAK_STEPS` either way, as it was. An end face that leans back
                        // stands higher there than over the origin)
                        let zs: Vec<f64> = (-WRAP_PEAK_STEPS..=WRAP_PEAK_STEPS)
                            .map(|s| w.cl(o[0], o[1] + s as f64 * WRAP_PEAK_DEG))
                            .collect();
                        let hi = zs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
                        let at =
                            |k: usize| o[1] + (k as i32 - WRAP_PEAK_STEPS) as f64 * WRAP_PEAK_DEG;
                        let k = zs.iter().position(|&z| z >= hi - w.tol).unwrap_or(0);
                        let mut l = k;
                        while l + 1 < zs.len() && zs[l + 1] >= hi - w.tol {
                            l += 1;
                        }
                        ([o[0], 0.5 * (at(k) + at(l))], hi.max(top))
                    } else {
                        (o, top)
                    };
                    // (the blade the origin was moved to goes on past the end: not its end)
                    if walk && w.above(beyond, o[1], top - op.stepover_mm) {
                        continue;
                    }
                    if top - bottom < op.stepover_mm {
                        continue;
                    }
                    let mut zs: Vec<f64> = Vec::new();
                    let mut z = top - 0.5 * op.stepover_mm;
                    while z > bottom + w.tol {
                        zs.push(z);
                        z -= op.stepover_mm;
                    }
                    zs.push(bottom + w.tol);
                    let mut down = false;
                    for (k, &z) in zs.iter().enumerate() {
                        if crate::budget::over() {
                            break;
                        }
                        let Some(mut pts) = w.wrap_level(o, dir, z, n, reach) else {
                            continue;
                        };
                        // (`wrap_end_faces`: the tip in the X range and over the part's own
                        // length, the part under it: past its end is the bar's stock, or the
                        // chuck)
                        if op.wrap_end_faces
                            && pts.iter().any(|q| {
                                q[0] < x0.max(part_x[0]) - 1e-9
                                    || q[0] > x1.min(part_x[1]) + 1e-9
                                    || w.cl(q[0], q[2]) - op.leave_radial <= floor + w.tol
                            })
                        {
                            continue;
                        }
                        // (one way: every level clockwise round the blade's end seen down the
                        // tool, the blade on its right: the levels run up in A, towards +Y, round
                        // the end at `dir`; each from the safe radius)
                        let turned = if one_way { dir > 0.0 } else { k % 2 == 1 };
                        if turned {
                            pts.reverse();
                        }
                        if one_way {
                            down = false;
                        }
                        for q in &mut pts {
                            q[2] += turn;
                        }
                        // (`wrap_end_faces`: upright over the axis all the way round. The faces
                        // round a thin, leaning blade's end are near one another, and a tool
                        // turned to the nearest at each point swings from one to the other)
                        let fc = if op.wrap_end_faces { None } else { fc };
                        let (q4s, _) = w.facings(fc, &pts);
                        for (&q, &q4) in pts.iter().zip(&q4s) {
                            if !down {
                                let r = p.1;
                                out.push(upright(r[0], r[1], safe_r, r[3], None));
                                out.push(upright(q4[0], q4[1], safe_r, q4[3], None));
                                out.push(upright(q4[0], q4[1], q4[2] + op.lead_in_mm, q4[3], None));
                                out.push(upright(q4[0], q4[1], q4[2], q4[3], Some(op.plunge_feed)));
                                down = true;
                            } else {
                                w.follow(fc, &mut out, p, (q, q4));
                            }
                            lowest = lowest.min(q4[1].dhypot(q4[2]));
                            p = (q, q4);
                        }
                    }
                }
                out.push(Move::Comment {
                    text: super::flowline_reach::WRAP_OFF.into(),
                });
            }
            let p = p.1;
            out.push(upright(p[0], p[1], safe_r, p[3], None));
            at = Some(([p[0], p[2], p[3]], p[1]));
        }
    }
    let Some((p, _)) = at else {
        b.warnings.push(if sel.is_some() {
            NOT_ON_PICKS.into()
        } else {
            "rotary flowline: no channel between walls in its X range, nothing to follow".into()
        });
        return Ok(f64::INFINITY);
    };
    // back over the axis at the safe height
    out.push(upright(p[0], 0.0, safe_r, p[2], None));
    b.moves.extend(out);
    b.rapid(Some(p[0]), Some(safe_r), Some(p[2]));
    Ok(lowest)
}
