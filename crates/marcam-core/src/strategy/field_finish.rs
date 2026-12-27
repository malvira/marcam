//! Rotary flowline's field passes on picked faces (`passes: morph | geodesic`, the toolpath
//! survey's item 5). The picks welded into one mesh ([`crate::field`]), a field on it, and the
//! passes its level curves:
//!
//! - morph: harmonic between the picks' two sides (the two longest boundary loops, or one loop
//!   cut at its front and back in X), as many levels as the widest place needs for the stepover
//!   (its width the heat-method distance from one side to the other); the passes go from one
//!   side to the other, on the picks by construction, never crossing.
//! - geodesic: the heat-method distance from the picks' edge, a ring each stepover inward.
//!
//! Each pass point is a point on a picked face: the ball's centre off it along the face's normal,
//! the tool over the axis through it (up onto the part where that is under it), then turned about
//! the ball's centre to face the part as the op's `lean` says ([`Facing::poses`]: per point, or
//! the smooth lean along the whole pass, survey item 3). Moves between poses are [`Facing::feed`]'s (split where the
//! part rises or A turns too far at once). Passes go to and fro; the next one fed to where it is
//! near, else by the safe radius.

use super::facing::{Facing, Pose4};
use super::rotary_wall::upright;
use crate::det::Det;
use crate::dropcutter::Cutter;
use crate::field::{FieldMesh, LevelPt};
use crate::job::{FlowPasses, RotaryFlowline};
use crate::left3d::Near;
use crate::toolpath::{Builder, Move};

/// The most passes one op makes (a field so fine is a mistake in its stepover).
const MOST_LEVELS: usize = 2000;

/// The most faces the picks are split into for the fields.
const MOST_FACES: usize = 400_000;

/// The two sides a morph goes between (vertex lists): the two longest boundary loops, else the
/// longest one cut at its front and back (its least and greatest X).
fn sides(fm: &FieldMesh) -> Option<(Vec<usize>, Vec<usize>)> {
    let loops = fm.boundary_loops();
    if loops.len() >= 2 && loops[1].len() >= 3 {
        return Some((loops[0].clone(), loops[1].clone()));
    }
    let lp = loops.first()?;
    if lp.len() < 4 {
        return None;
    }
    let x = |k: usize| fm.v[lp[k]][0];
    let lo = (0..lp.len()).min_by(|&a, &b| x(a).total_cmp(&x(b)))?;
    let hi = (0..lp.len()).max_by(|&a, &b| x(a).total_cmp(&x(b)))?;
    // (the loop from lo to hi one way, and back the other; the ends themselves free)
    let walk = |from: usize, to: usize| {
        let mut v = Vec::new();
        let mut k = (from + 1) % lp.len();
        while k != to {
            v.push(lp[k]);
            k = (k + 1) % lp.len();
        }
        v
    };
    let (a, b) = (walk(lo, hi), walk(hi, lo));
    (!a.is_empty() && !b.is_empty()).then_some((a, b))
}

/// The passes on the picks: polylines of (point, face).
fn passes(fm: &FieldMesh, mode: FlowPasses, step: f64) -> Result<Vec<Vec<LevelPt>>, String> {
    let n = fm.v.len();
    let (u, values): (Vec<f64>, Vec<f64>) = match mode {
        FlowPasses::Angle => return Ok(Vec::new()),
        FlowPasses::Morph => {
            let (a, b) = sides(fm).ok_or("the picked faces have no two sides to morph between")?;
            let mut fixed = vec![None; n];
            for &i in &a {
                fixed[i] = Some(0.0);
            }
            for &i in &b {
                fixed[i] = Some(1.0);
            }
            let u = fm.harmonic(&fixed);
            // (as many as the widest place needs: the distance across there, along the edges)
            let d = fm.edge_distance(&a);
            let wide = b.iter().map(|&i| d[i]).fold(0.0f64, f64::max);
            let k = ((wide / step).ceil() as usize).clamp(1, MOST_LEVELS);
            (u, (0..=k).map(|j| j as f64 / k as f64).collect())
        }
        FlowPasses::Geodesic => {
            let edge: Vec<usize> = fm.boundary_loops().into_iter().flatten().collect();
            if edge.is_empty() {
                return Err("the picked faces have no edge to step in from".into());
            }
            let d = fm.heat_distance(&edge);
            let most = d.iter().cloned().fold(0.0f64, f64::max);
            let k = ((most / step).floor() as usize).min(MOST_LEVELS);
            (d, (0..=k).map(|j| j as f64 * step).collect())
        }
    };
    // (a level at a side's fixed value is that side: nudged just inside)
    let (lo, hi) = u.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |m, &v| {
        (m.0.min(v), m.1.max(v))
    });
    let eps = 1e-6 * (hi - lo).max(1e-9);
    let values: Vec<f64> = values
        .iter()
        .map(|&v| v.clamp(lo + eps, hi - eps))
        .collect();
    Ok(fm
        .levels(&u, &values)
        .into_iter()
        .flatten()
        .filter(|c| c.len() >= 2)
        .collect())
}

/// A pass resampled every `sample` mm along it (its ends kept).
fn resample(c: &[LevelPt], sample: f64) -> Vec<LevelPt> {
    let mut out = vec![c[0]];
    let mut left = sample;
    for w in c.windows(2) {
        let (p, q, f) = (w[0].0, w[1].0, w[0].1);
        let len = (0..3).map(|k| (q[k] - p[k]).powi(2)).sum::<f64>().sqrt();
        let mut s = 0.0;
        while len - s >= left {
            s += left;
            let t = s / len;
            out.push(([0, 1, 2].map(|k| p[k] + (q[k] - p[k]) * t), f));
            left = sample;
        }
        left -= len - s;
    }
    let last = c[c.len() - 1];
    let end = out[out.len() - 1].0;
    if (0..3).map(|k| (last.0[k] - end[k]).powi(2)).sum::<f64>() > 1e-12 {
        out.push(last);
    }
    out
}

/// Plan the field passes on `sel` (the picked faces), the part `mesh`: the lowest radius the
/// tip reaches.
pub fn field_finish(
    b: &mut Builder,
    mesh: &crate::mesh::Mesh,
    sel: &crate::mesh::Mesh,
    cutter: Cutter,
    safe_r: f64,
    op: &RotaryFlowline,
) -> Result<f64, String> {
    if op.stepover_mm <= 0.0 || op.sample_mm <= 0.0 {
        return Err("stepover_mm and sample_mm must be > 0".into());
    }
    let ball = match cutter {
        Cutter::Ball { radius } => radius,
        Cutter::TaperedBall { tip_radius, .. } => tip_radius,
        _ => return Err("rotary flowline's field passes need a ball tool".into()),
    };
    let mut fm = FieldMesh::weld(&sel.triangles);
    // (long thin triangles, a cylinder's strips, split down to the stepover)
    // (only what is in the X range, and a little either side: a cylinder's strip runs the whole
    // part's length)
    let (xa, xb) = (
        op.x_range[0].min(op.x_range[1]) - 1.0,
        op.x_range[0].max(op.x_range[1]) + 1.0,
    );
    let inside = |t: &[[f64; 3]; 3]| t.iter().any(|p| p[0] >= xa) && t.iter().any(|p| p[0] <= xb);
    fm = fm.only(inside);
    fm.refine(op.stepover_mm.max(0.1), MOST_FACES);
    fm = fm.only(|t| t.iter().any(|p| (xa..=xb).contains(&p[0])));
    let curves = passes(&fm, op.passes, op.stepover_mm)?;
    let floor = op.min_radius.max(0.0);
    let most = 0.8 * mesh.max_radius();
    let dc = crate::index_cache::offset(mesh, cutter);
    let od: &crate::dropcutter::OffsetDrop = &dc;
    let tipf = move |x: f64, a: f64, y: f64, fl: f64| od.tip(x, a, y, fl);
    let tol = op.tolerance.max(1e-4);
    let fc = Facing {
        near: Near::new(mesh, (0.5 * ball).max(0.2), ball + 0.5),
        ball,
        most,
        y_lim: op.y_lim(),
        tip: &tipf,
        leave: op.leave_radial,
        floor,
        tol,
        sample: op.sample_mm,
        feeds: (
            op.feed,
            op.plunge_feed,
            op.ramp_angle.clamp(0.0, 89.0).to_radians().dtan(),
        ),
        clear: None,
        smooth: op.lean == crate::job::Lean::Smooth,
    };
    let (x0, x1) = (
        op.x_range[0].min(op.x_range[1]),
        op.x_range[0].max(op.x_range[1]),
    );
    // a point `p` on face `f` as a pass's point (X, tip Z, A): the ball's centre off the face
    // along its normal, the tool over the axis through it (A near `a`), up onto the part where it
    // is under it; turned to face the part by [`Facing::poses`] (the op's `lean`)
    let point = |p: [f64; 3], f: usize, a: f64| -> Option<[f64; 3]> {
        let (n, _) = fm.normal(f);
        let c = [0, 1, 2].map(|k| p[k] + ball * n[k]);
        let rho = c[1].dhypot(c[2]);
        if rho < 1e-9 {
            return None;
        }
        let a1 = crate::kinematics::solve_a([0.0, c[1] / rho, c[2] / rho], a).ok()?;
        let z = rho - ball + op.leave_radial;
        if z - op.leave_radial < floor {
            return None;
        }
        let on = tipf(c[0], a1, 0.0, floor) + op.leave_radial;
        Some([c[0], on.max(z), a1])
    };
    let mut out: Vec<Move> = Vec::new();
    let mut lowest = f64::INFINITY;
    let mut at: Option<Pose4> = None;
    let mut a = 0.0;
    let mut flip = false;
    for (ci, c) in curves.iter().enumerate() {
        if crate::budget::over() {
            break;
        }
        crate::phase_step("passes", ci, curves.len());
        let mut pts: Vec<LevelPt> = resample(c, op.sample_mm)
            .into_iter()
            .filter(|(p, _)| p[0] >= x0 - 1e-9 && p[0] <= x1 + 1e-9)
            .collect();
        if pts.len() < 2 {
            continue;
        }
        // (to and fro: each pass from the end nearer where the last one ended)
        if let Some(e) = at {
            let ce = crate::kinematics::to_part([e[0], e[1], e[2]], e[3]);
            let d = |p: [f64; 3]| (0..3).map(|k| (p[k] - ce[k]).powi(2)).sum::<f64>();
            flip = d(pts[pts.len() - 1].0) < d(pts[0].0);
        }
        if flip {
            pts.reverse();
            // (each point's face is its piece's on to the next: reversed, the one before's)
            let faces: Vec<usize> = pts.iter().map(|p| p.1).collect();
            for k in 1..pts.len() {
                pts[k].1 = faces[k - 1];
            }
        }
        let mut qs: Vec<[f64; 3]> = Vec::with_capacity(pts.len());
        for &(p, f) in &pts {
            if let Some(q) = point(p, f, a) {
                a = q[2];
                qs.push(q);
            }
        }
        let (poses, _) = fc.poses(&|_| 0.0, &qs, &vec![true; qs.len()]);
        if let Some(q) = poses.last() {
            a = q[3];
        }
        if poses.len() < 2 {
            continue;
        }
        let s = poses[0];
        // (near the last pass's end: fed across, up over the part where it rises; else by the
        // safe radius)
        let near = at.is_some_and(|e| {
            let (pe, ps) = (
                crate::kinematics::to_part([e[0], e[1], e[2]], e[3]),
                crate::kinematics::to_part([s[0], s[1], s[2]], s[3]),
            );
            (0..3).map(|k| (pe[k] - ps[k]).powi(2)).sum::<f64>().sqrt()
                <= 2.0 * op.stepover_mm + op.sample_mm
        });
        match at {
            Some(e) if near => fc.feed(&mut out, e, s, 0),
            _ => {
                if let Some(e) = at {
                    out.push(upright(e[0], e[1], safe_r, e[3], None));
                }
                out.push(upright(s[0], s[1], safe_r, s[3], None));
                out.push(upright(s[0], s[1], s[2] + 0.5, s[3], None));
                out.push(upright(s[0], s[1], s[2], s[3], Some(op.plunge_feed)));
            }
        }
        for w in poses.windows(2) {
            if crate::budget::over() {
                break;
            }
            fc.feed(&mut out, w[0], w[1], 0);
        }
        for q in &poses {
            lowest = lowest.min(q[1].dhypot(q[2]));
        }
        at = poses.last().copied();
    }
    let Some(p) = at else {
        b.warnings.push(
            "rotary flowline: no field pass on the picked faces in its X range (nothing planned)"
                .into(),
        );
        return Ok(f64::INFINITY);
    };
    out.push(upright(p[0], p[1], safe_r, p[3], None));
    out.push(upright(p[0], 0.0, safe_r, p[3], None));
    b.moves.extend(out);
    b.rapid(Some(p[0]), Some(safe_r), Some(p[3]));
    Ok(lowest)
}
