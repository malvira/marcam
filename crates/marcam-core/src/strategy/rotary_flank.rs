//! Flank cutting of ruled walls (survey item 26): a wall that is straight from its foot to its
//! top at every X (a blade's face whose rulings lie across the axis, as a twisted extrusion
//! makes) is cut by the side of a flat end mill in one pass along X, its axis along the
//! ruling, A and Y following the twist. [`super::rotary_wall`]'s waterlines cut the same wall
//! with a ball, one radius at a time, a scallop between each.
//!
//! At each X sample the part is cut by the plane across the axis; the section's edges that run
//! out from the axis (more radial than round) are the walls, chained into one straight line a
//! face. The tool's axis is that line moved off the face along its normal by the tool's
//! radius (plus the stock to leave), its tip at the wall's foot, raised until the end of the
//! tool clears the round hub there. A face is followed from one X to the next by its nearest
//! line. Walls that are not straight across (not ruled) are cut along the line through their
//! ends, with a warning saying how far off they are.

use super::rotary_wall::{upright, MAX_DA};
use crate::det::Det;
use crate::dropcutter::OffsetDrop;
use crate::job::RotaryWall;
use crate::kinematics::{solve_a, to_machine};
use crate::mesh::Mesh;
use crate::toolpath::{Builder, Move};

/// One wall's straight line in a section: foot (nearest the axis) and top, the unit direction
/// from foot to top, the unit normal out of the part, and how far the section's points are
/// off the line at most.
#[derive(Clone, Copy, Debug)]
struct Face {
    foot: [f64; 2],
    top: [f64; 2],
    dir: [f64; 2],
    normal: [f64; 2],
    off: f64,
    /// How far the section's points stand out of the line towards the tool at most (a
    /// faceted model's face between its rulings).
    out: f64,
}

fn dot(a: [f64; 2], b: [f64; 2]) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

fn len(a: [f64; 2]) -> f64 {
    a[0].dhypot(a[1])
}

/// The walls of `mesh` in the plane across the axis at `x`.
fn walls_at(mesh: &Mesh, x: f64) -> Vec<Face> {
    // (the section's edges, each with its triangle's normal across the axis)
    let mut segs: Vec<([f64; 2], [f64; 2], [f64; 2])> = Vec::new();
    for t in &mesh.triangles {
        let mut pts: Vec<[f64; 2]> = Vec::new();
        for k in 0..3 {
            let (p, q) = (t[k], t[(k + 1) % 3]);
            let (dp, dq) = (p[0] - x, q[0] - x);
            if (dp < 0.0) != (dq < 0.0) {
                let s = dp / (dp - dq);
                pts.push([p[1] + s * (q[1] - p[1]), p[2] + s * (q[2] - p[2])]);
            }
        }
        if pts.len() != 2 {
            continue;
        }
        let n = crate::mesh::normal(t);
        let nl = n[1].dhypot(n[2]);
        if nl < 0.3 {
            continue;
        }
        segs.push((pts[0], pts[1], [n[1] / nl, n[2] / nl]));
    }
    // (the walls' edges: running out from the axis, their normals round it)
    let wall: Vec<usize> = (0..segs.len())
        .filter(|&i| {
            let (p, q, n) = segs[i];
            let m = [0.5 * (p[0] + q[0]), 0.5 * (p[1] + q[1])];
            let (ml, dl) = (len(m), len([q[0] - p[0], q[1] - p[1]]));
            if ml < 1e-9 || dl < 1e-9 {
                return false;
            }
            let e = [m[0] / ml, m[1] / ml];
            let d = [(q[0] - p[0]) / dl, (q[1] - p[1]) / dl];
            dot(d, e).abs() > 0.7 && dot(n, e).abs() < 0.7
        })
        .collect();
    // chained where they share an end
    let key = |p: [f64; 2]| ((p[0] * 1e4).round() as i64, (p[1] * 1e4).round() as i64);
    let mut parent: Vec<usize> = (0..wall.len()).collect();
    fn find(p: &mut [usize], i: usize) -> usize {
        let mut i = i;
        while p[i] != i {
            p[i] = p[p[i]];
            i = p[i];
        }
        i
    }
    let mut at: std::collections::BTreeMap<(i64, i64), usize> = Default::default();
    for (j, &i) in wall.iter().enumerate() {
        for p in [segs[i].0, segs[i].1] {
            if let Some(&o) = at.get(&key(p)) {
                let (a, b) = (find(&mut parent, j), find(&mut parent, o));
                parent[a] = b;
            } else {
                at.insert(key(p), j);
            }
        }
    }
    let mut groups: std::collections::BTreeMap<usize, Vec<usize>> = Default::default();
    for (j, &w) in wall.iter().enumerate() {
        let r = find(&mut parent, j);
        groups.entry(r).or_default().push(w);
    }
    let mut out = Vec::new();
    for g in groups.values() {
        let mut pts = Vec::new();
        let mut n = [0.0, 0.0];
        for &i in g {
            let (p, q, nn) = segs[i];
            pts.push(p);
            pts.push(q);
            let w = len([q[0] - p[0], q[1] - p[1]]);
            n = [n[0] + w * nn[0], n[1] + w * nn[1]];
        }
        let foot = *pts
            .iter()
            .min_by(|a, b| len(**a).total_cmp(&len(**b)))
            .expect("two points a group");
        let top = *pts
            .iter()
            .max_by(|a, b| len(**a).total_cmp(&len(**b)))
            .expect("two points a group");
        let dl = len([top[0] - foot[0], top[1] - foot[1]]);
        if dl < 0.5 {
            continue;
        }
        let dir = [(top[0] - foot[0]) / dl, (top[1] - foot[1]) / dl];
        // (the normal square to the line, on the side the triangles face)
        let mut normal = [-dir[1], dir[0]];
        if dot(normal, n) < 0.0 {
            normal = [-normal[0], -normal[1]];
        }
        let off = pts
            .iter()
            .map(|p| dot([p[0] - foot[0], p[1] - foot[1]], normal).abs())
            .fold(0.0, f64::max);
        let bulge = pts
            .iter()
            .map(|p| dot([p[0] - foot[0], p[1] - foot[1]], normal))
            .fold(0.0, f64::max);
        out.push(Face {
            foot,
            top,
            dir,
            normal,
            off,
            out: bulge,
        });
    }
    out
}

/// The side of the tool this far off the face (mm) over the stock to leave: it grazes the face.
const CLEAR: f64 = 0.01;

/// What the flank passes report: the most any wall is off its straight line (mm), and the
/// longest stretch of flute they need (from the tool's tip to the wall's top, mm).
pub struct FlankReport {
    pub off_line: f64,
    pub flute_needed: f64,
    /// The most the tool is set back off a wall where it twists (mm): the side of the tool is
    /// straight across X, the wall turns under it, so it is kept clear of the wall within its
    /// diameter either side and leaves up to this much.
    pub twist_left: f64,
    /// Walls shortened where the tool would run into the part beyond them (the disc or hub at
    /// their ends, another blade), and how far along X is left uncut that way at most (mm).
    pub shortened: usize,
    pub cut_short_mm: f64,
    /// Walls not cut at all: the tool runs into the part beyond them all along.
    pub skipped: usize,
}

/// How far (mm) the tool may stand into the part at a pose before the pose is given up: the
/// tool's side only grazes the wall it cuts, by [`CLEAR`].
const HIT: f64 = 0.005;

/// Plan the flank passes: `mesh` the part (rotary frame), `radius` the flat end mill's, `od` the
/// part's drop for that flat grown by the stock to leave ([`OffsetDrop`]: the tool upright off
/// the axis, from its tip up). No pose stands the tool into the part: where it would (its end or
/// side in the disc or hub beyond the wall, or another blade), the pass is cut short there, and a
/// wall it cannot reach anywhere is left out.
pub fn rotary_flank(
    b: &mut Builder,
    mesh: &Mesh,
    od: &OffsetDrop,
    radius: f64,
    safe_r: f64,
    op: &RotaryWall,
) -> Result<FlankReport, String> {
    if op.sample_mm <= 0.0 {
        return Err("sample_mm must be > 0".into());
    }
    let [x0, x1] = [
        op.x_range[0].min(op.x_range[1]),
        op.x_range[0].max(op.x_range[1]),
    ];
    let m = ((x1 - x0) / op.sample_mm).ceil().max(1.0) as usize;
    let xs: Vec<f64> = (0..=m)
        .map(|i| x0 + (x1 - x0) * i as f64 / m as f64)
        // (just inside the ends: a section exactly on the part's end faces is empty)
        .map(|x| x.clamp(x0 + 1e-6, x1 - 1e-6))
        .collect();
    let sections: Vec<Vec<Face>> = xs.iter().map(|&x| walls_at(mesh, x)).collect();
    // (the part's ends along X and its largest radius: where the passes come in and lift)
    let (lo, hi) = mesh.bounds().ok_or("an empty part")?;
    let part_x = (lo[0], hi[0]);
    let max_r = mesh.max_radius();
    let ramp_tan = op.ramp_angle.clamp(1.0, 89.0).to_radians().dtan();
    let off_by = radius + op.leave_radial.max(0.0);
    // (the faces followed along X: each pass the face at every X it was found at)
    let mut passes: Vec<Vec<(f64, Face)>> = Vec::new();
    let mut open: Vec<usize> = Vec::new();
    for (i, faces) in sections.iter().enumerate() {
        let mut taken = vec![false; faces.len()];
        let mut still = Vec::new();
        for &p in &open {
            let last = passes[p].last().expect("a pass has a face").1;
            let mid = |f: &Face| [0.5 * (f.foot[0] + f.top[0]), 0.5 * (f.foot[1] + f.top[1])];
            let lm = mid(&last);
            let best = (0..faces.len())
                .filter(|&j| !taken[j] && dot(faces[j].normal, last.normal) > 0.5)
                .min_by(|&a, &b| {
                    let da = len([mid(&faces[a])[0] - lm[0], mid(&faces[a])[1] - lm[1]]);
                    let db = len([mid(&faces[b])[0] - lm[0], mid(&faces[b])[1] - lm[1]]);
                    da.total_cmp(&db)
                });
            if let Some(j) = best {
                let d = len([mid(&faces[j])[0] - lm[0], mid(&faces[j])[1] - lm[1]]);
                if d < 2.0 + 4.0 * op.sample_mm {
                    taken[j] = true;
                    passes[p].push((xs[i], faces[j]));
                    still.push(p);
                }
            }
        }
        for j in 0..faces.len() {
            if !taken[j] {
                passes.push(vec![(xs[i], faces[j])]);
                still.push(passes.len() - 1);
            }
        }
        open = still;
    }
    passes.retain(|p| p.len() >= 2);
    if passes.is_empty() {
        return Err("no walls running out from the axis in the X range".into());
    }
    // (in order round the axis, as the first section has them)
    passes.sort_by(|a, b| {
        let ang = |f: &Face| f.foot[0].datan2(f.foot[1]);
        ang(&a[0].1).total_cmp(&ang(&b[0].1))
    });
    let mut report = FlankReport {
        off_line: 0.0,
        flute_needed: 0.0,
        twist_left: 0.0,
        shortened: 0,
        cut_short_mm: 0.0,
        skipped: 0,
    };
    let mut out: Vec<Move> = Vec::new();
    let mut a_was = b.a;
    let mut last: Option<[f64; 4]> = None;
    // the tool's axis line (a point at the face's foot, and the tip's distance along it)
    let line = |f: &Face, extra: f64| -> ([f64; 2], f64) {
        // the tool's axis: the face's line moved off it, the tip at the foot, raised until the
        // end of the tool clears the hub (round there: the foot's radius)
        // (clear of the face's points that stand out of its line, and by CLEAR besides: the
        // side of the tool only grazes the face)
        let by = off_by + f.out + CLEAR + extra;
        let c0 = [f.foot[0] + by * f.normal[0], f.foot[1] + by * f.normal[1]];
        let hub = len(f.foot);
        let mut t = 0.05;
        for _ in 0..200 {
            let c = [c0[0] + t * f.dir[0], c0[1] + t * f.dir[1]];
            // (the end's rim across the axis: the axis point and the rim either side)
            let lowest = [-1.0, 0.0, 1.0]
                .iter()
                .map(|s| {
                    len([
                        c[0] + s * radius * f.normal[0],
                        c[1] + s * radius * f.normal[1],
                    ])
                })
                .fold(f64::INFINITY, f64::min);
            if lowest >= hub + 0.05 {
                break;
            }
            t += 0.05;
        }
        (c0, t)
    };
    let pose =
        |x: f64, f: &Face, a_prev: f64, extra: f64| -> Result<([f64; 3], f64, f64), String> {
            let (c0, t) = line(f, extra);
            let tip = [x, c0[0] + t * f.dir[0], c0[1] + t * f.dir[1]];
            let a = solve_a([0.0, f.dir[0], f.dir[1]], a_prev)?;
            let reach = t + len([f.top[0] - f.foot[0], f.top[1] - f.foot[1]]);
            Ok((to_machine(tip, a), a, reach))
        };
    for pass in &passes {
        // (how far each pose must stand back: the wall within the tool's radius either side in
        // X, turned by its twist, inside the cylinder the tool fills there)
        let extras: Vec<f64> = pass
            .iter()
            .map(|(x, f)| {
                let (c0, t) = line(f, 0.0);
                let mut most = 0.0f64;
                for (xj, g) in pass.iter().filter(|(xj, _)| (xj - x).abs() < radius) {
                    let w = (radius * radius - (xj - x) * (xj - x)).max(0.0).sqrt();
                    for k in 0..=16 {
                        let u = k as f64 / 16.0;
                        let p = [
                            g.foot[0] + u * (g.top[0] - g.foot[0]),
                            g.foot[1] + u * (g.top[1] - g.foot[1]),
                        ];
                        let rel = [p[0] - c0[0], p[1] - c0[1]];
                        if dot(rel, f.dir) < t {
                            continue;
                        }
                        // (the axis is `radius` off the wall's own line: in the slab the tool
                        // fills there when it is less than `w` off the axis)
                        let d = dot(rel, f.normal) + g.out;
                        most = most.max(d + w + CLEAR + op.leave_radial.max(0.0));
                    }
                }
                most
            })
            .collect();
        let mut pts: Vec<[f64; 4]> = Vec::new();
        let mut a_prev = a_was;
        for (k, (x, f)) in pass.iter().enumerate() {
            report.off_line = report.off_line.max(f.off);
            report.twist_left = report.twist_left.max(extras[k]);
            let (p, a, reach) = pose(*x, f, a_prev, extras[k])?;
            report.flute_needed = report.flute_needed.max(reach);
            if let Some(q) = pts.last().copied().filter(|_| k > 0) {
                // (no step turns A more than MAX_DA: those between filled in)
                let n = ((a - q[3]).abs() / MAX_DA).ceil().max(1.0) as usize;
                for s in 1..n {
                    let u = s as f64 / n as f64;
                    let (px, pf) = &pass[k - 1];
                    let mut g = *f;
                    for c in 0..2 {
                        g.foot[c] = pf.foot[c] + u * (f.foot[c] - pf.foot[c]);
                        g.top[c] = pf.top[c] + u * (f.top[c] - pf.top[c]);
                    }
                    let dl = len([g.top[0] - g.foot[0], g.top[1] - g.foot[1]]);
                    g.dir = [(g.top[0] - g.foot[0]) / dl, (g.top[1] - g.foot[1]) / dl];
                    let mut nn = [-g.dir[1], g.dir[0]];
                    if dot(nn, f.normal) < 0.0 {
                        nn = [-nn[0], -nn[1]];
                    }
                    g.normal = nn;
                    let (pp, aa, _) =
                        pose(px + u * (x - px), &g, a_prev, extras[k].max(extras[k - 1]))?;
                    pts.push([pp[0], pp[1], pp[2], aa]);
                    a_prev = aa;
                }
            }
            pts.push([p[0], p[1], p[2], a]);
            a_prev = a;
        }
        // (no pose stands into the part, nor the move to the next: the tool dropped on along its
        // own axis, from above, stops no higher than the pose's tip. Where it would be higher,
        // the tool's end or side runs into the part beyond the wall: the pass is broken there)
        let deficit = |p: [f64; 4]| od.tip(p[0], p[3], p[1], 0.0) - p[2];
        let mut ok: Vec<bool> = pts.iter().map(|&p| deficit(p) <= HIT).collect();
        for k in 1..pts.len() {
            let (p, q) = (pts[k - 1], pts[k]);
            let mid = [0, 1, 2, 3].map(|c| 0.5 * (p[c] + q[c]));
            if deficit(mid) > HIT {
                ok[k - 1] = false;
                ok[k] = false;
            }
        }
        let mut runs: Vec<Vec<[f64; 4]>> = Vec::new();
        let mut run: Vec<[f64; 4]> = Vec::new();
        for (k, &p) in pts.iter().enumerate() {
            if ok[k] {
                run.push(p);
            } else if !run.is_empty() {
                runs.push(std::mem::take(&mut run));
            }
        }
        if !run.is_empty() {
            runs.push(run);
        }
        runs.retain(|r| r.len() >= 2);
        let span = |r: &[[f64; 4]]| (r[r.len() - 1][0] - r[0][0]).abs();
        let kept: f64 = runs.iter().map(|r| span(r)).sum();
        let whole = span(&pts);
        if runs.is_empty() {
            report.skipped += 1;
            continue;
        }
        if whole - kept > 1e-6 {
            report.shortened += 1;
            report.cut_short_mm = report.cut_short_mm.max(whole - kept);
        }
        // (cut from the part's free end, +X, towards the chuck: the runs reversed)
        for run in runs.into_iter().rev() {
            let pts: Vec<[f64; 4]> = run.into_iter().rev().collect();
            let s = pts[0];
            let e = *pts.last().expect("a pass has points");
            // (no rapid comes down into the stock. Where the pass starts at the part's free end the
            // tool comes down beyond it, clear of it by its radius, on a ramp at the operation's
            // ramp angle away from the part, and feeds in along X; elsewhere it feeds down its own
            // axis from the safe height at the plunge feed. At the end it feeds back up its axis, over the part, and
            // lifts)
            let above = (max_r + 1.0).min(safe_r).max(s[2]);
            let from_end = s[0] + radius >= part_x.1 - 1e-6;
            if from_end {
                let sx = s[0] + radius + 1.0;
                let run = (safe_r - s[2]) / ramp_tan;
                out.push(upright(sx + run, s[1], safe_r, s[3], None));
                out.push(upright(sx, s[1], s[2], s[3], Some(op.feed)));
                out.push(upright(s[0], s[1], s[2], s[3], Some(op.feed)));
            } else {
                // (all the way down at the plunge feed: a descent at the cutting feed breaks the
                // machine's plunge limit)
                out.push(upright(s[0], s[1], safe_r, s[3], None));
                out.push(upright(s[0], s[1], s[2], s[3], Some(op.plunge_feed)));
            }
            for p in &pts[1..] {
                out.push(upright(p[0], p[1], p[2], p[3], Some(op.feed)));
            }
            out.push(upright(e[0], e[1], above.max(e[2]), e[3], Some(op.feed)));
            out.push(upright(e[0], e[1], safe_r, e[3], None));
            a_was = e[3];
            last = Some(e);
        }
    }
    // back over the axis at the safe height
    if let Some(e) = last {
        out.push(upright(e[0], 0.0, safe_r, e[3], None));
        b.moves.extend(out);
        b.rapid(Some(e[0]), Some(safe_r), Some(e[3]));
    }
    Ok(report)
}
