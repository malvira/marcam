//! Rotary deburring (4-axis simultaneous): the part's sharp convex edges a tool over the axis
//! can reach (a blade's or a fin's top edges, a groove's lips) chamfered with a V-bit that
//! follows each edge, X and A together, its tip `depth` below it.
//!
//! The V-bit stands over the axis with its axis through the edge. Where one face of the edge
//! looks out from the axis (a top) and the other runs down from it (a wall), the cone takes
//! `depth` off the wall and `depth · tan(half angle)` off the top: a 90° bit, a 45° chamfer
//! `depth` on each leg. An edge whose top no face looks out from the axis it cannot reach is
//! left; so is a stretch where the cone over it would meet the part elsewhere first.

use crate::det::Det;
use crate::dropcutter::DropCutter;
use crate::job::RotaryDeburr;
use crate::mesh::Mesh;
use crate::toolpath::Builder;
use std::collections::HashMap;

type VKey = (i64, i64, i64);

fn key(p: &[f64; 3]) -> VKey {
    let q = |v: f64| (v * 1e4).round() as i64;
    (q(p[0]), q(p[1]), q(p[2]))
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn unit_normal(t: &[[f64; 3]; 3]) -> Option<[f64; 3]> {
    let (u, v) = (sub(t[1], t[0]), sub(t[2], t[0]));
    let n = [
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ];
    let l = dot(n, n).sqrt();
    (l > 1e-12).then(|| [n[0] / l, n[1] / l, n[2] / l])
}

/// A corner of an edge: where its wall turns by this much (degrees; a curved wall's facets turn
/// less) and the tips either side of it are this far apart (mm), the bit not cut from the one to
/// the other.
const CORNER_TURN: f64 = 30.0;
const CORNER_JUMP: f64 = 0.02;

/// The part's sharp convex edges a tool over the axis reaches, within X `x0..x1`, chained into
/// polylines (part-frame points): where the faces turn by `min_angle` degrees or more and one
/// of them looks out from the axis (within 35°).
pub fn deburr_edges(mesh: &Mesh, x0: f64, x1: f64, min_angle: f64) -> Vec<Vec<[f64; 3]>> {
    edges_and_walls(mesh, x0, x1, min_angle, None)
        .into_iter()
        .map(|(c, _)| c)
        .collect()
}

/// An edge's chain of points and, along each stretch of it, its wall's outward normal.
type Walled = (Vec<[f64; 3]>, Vec<[f64; 3]>);

/// [`deburr_edges`], each chain with its wall's outward normal along each of its stretches (the
/// face of the edge that runs down from the top). `picked` (a flag a triangle): only the edges of
/// the picked faces, one of its two faces picked.
fn edges_and_walls(
    mesh: &Mesh,
    x0: f64,
    x1: f64,
    min_angle: f64,
    picked: Option<&[bool]>,
) -> Vec<Walled> {
    sharp_edges_walled(mesh, min_angle, picked, &|mid| {
        if mid[0] < x0 - 1e-9 || mid[0] > x1 + 1e-9 {
            return None;
        }
        let rho = mid[1].dhypot(mid[2]);
        if rho < 1e-6 {
            return None;
        }
        Some([0.0, mid[1] / rho, mid[2] / rho])
    })
}

/// The part's sharp convex edges (the faces turning by `min_angle` degrees or more), chained
/// into polylines, kept where `out` at the edge's middle gives a direction one of its faces
/// looks along (within 35°): the way the tool comes from (None: not kept).
pub fn sharp_edges(
    mesh: &Mesh,
    min_angle: f64,
    out: &dyn Fn([f64; 3]) -> Option<[f64; 3]>,
) -> Vec<Vec<[f64; 3]>> {
    sharp_edges_walled(mesh, min_angle, None, out)
        .into_iter()
        .map(|(c, _)| c)
        .collect()
}

/// [`sharp_edges`], each chain with its wall's outward normal along each of its stretches;
/// `picked` (a flag a triangle): only the edges of the picked faces (None: every edge).
fn sharp_edges_walled(
    mesh: &Mesh,
    min_angle: f64,
    picked: Option<&[bool]>,
    out: &dyn Fn([f64; 3]) -> Option<[f64; 3]>,
) -> Vec<Walled> {
    let tris = &mesh.triangles;
    let normals: Vec<Option<[f64; 3]>> = tris.iter().map(unit_normal).collect();
    let mut at: HashMap<VKey, [f64; 3]> = HashMap::new();
    let mut edges: HashMap<(VKey, VKey), Vec<usize>> = HashMap::new();
    for (i, t) in tris.iter().enumerate() {
        for e in 0..3 {
            let (p, q) = (t[e], t[(e + 1) % 3]);
            let (a, b) = (key(&p), key(&q));
            at.insert(a, p);
            at.insert(b, q);
            let k = if a < b { (a, b) } else { (b, a) };
            edges.entry(k).or_default().push(i);
        }
    }
    let cos_turn = min_angle.to_radians().dcos();
    let cos_out = 35f64.to_radians().dcos();
    let centroid = |t: &[[f64; 3]; 3]| [0, 1, 2].map(|k| (t[0][k] + t[1][k] + t[2][k]) / 3.0);
    let mut sharp: Vec<(VKey, VKey)> = Vec::new();
    let mut wall: HashMap<(VKey, VKey), [f64; 3]> = HashMap::new();
    for (&(a, b), list) in &edges {
        if list.len() != 2 {
            continue;
        }
        let (ta, tb) = (list[0], list[1]);
        if picked.is_some_and(|p| !p[ta] && !p[tb]) {
            continue;
        }
        let (Some(na), Some(nb)) = (normals[ta], normals[tb]) else {
            continue;
        };
        if dot(na, nb) > cos_turn {
            continue;
        }
        // convex: each face's other side below the other's plane
        if dot(sub(centroid(&tris[tb]), centroid(&tris[ta])), na) > -1e-9 {
            continue;
        }
        let (pa, pb) = (at[&a], at[&b]);
        let mid = [0, 1, 2].map(|k| 0.5 * (pa[k] + pb[k]));
        let Some(out) = out(mid) else {
            continue;
        };
        // (a top: one face looking out from the axis)
        if dot(na, out).max(dot(nb, out)) < cos_out {
            continue;
        }
        sharp.push((a, b));
        wall.insert((a, b), if dot(na, out) < dot(nb, out) { na } else { nb });
    }
    // (in an order of their own: the map's changes from run to run, and the G-code with it)
    sharp.sort_unstable();
    // chained: through vertices two sharp edges share
    let mut by: HashMap<VKey, Vec<usize>> = HashMap::new();
    for (i, &(a, b)) in sharp.iter().enumerate() {
        by.entry(a).or_default().push(i);
        by.entry(b).or_default().push(i);
    }
    let mut used = vec![false; sharp.len()];
    let mut chains = Vec::new();
    // (from an end where there is one, else anywhere: a loop)
    let mut order: Vec<usize> = (0..sharp.len()).collect();
    order.sort_by_key(|&i| {
        let (a, b) = sharp[i];
        let ends = (by[&a].len() != 2) as u8 + (by[&b].len() != 2) as u8;
        std::cmp::Reverse(ends)
    });
    for start in order {
        if used[start] {
            continue;
        }
        used[start] = true;
        let (a, b) = sharp[start];
        let (first, mut cur) = if by[&a].len() != 2 { (a, b) } else { (b, a) };
        let mut chain = vec![at[&first], at[&cur]];
        let mut walls = vec![wall[&(a, b)]];
        loop {
            let next = by[&cur]
                .iter()
                .copied()
                .filter(|&e| !used[e])
                .find(|_| by[&cur].len() == 2);
            let Some(e) = next else { break };
            used[e] = true;
            let (p, q) = sharp[e];
            walls.push(wall[&(p, q)]);
            cur = if p == cur { q } else { p };
            chain.push(at[&cur]);
        }
        chains.push((chain, walls));
    }
    chains
}

/// Plan the deburring: each chain followed with the V-bit over the axis through it, `depth`
/// below the edge. `dc` the V-bit's drop-cutter (where the cone over a point first meets the
/// part: a stretch where that is above the edge is left); `clear(x, a, tip)`: the shank and
/// holder over a tip there clear of the part (else the stretch is left too). `picked` (a flag a
/// triangle, from the operation's faces): only the edges of those faces; None: every edge.
#[allow(clippy::too_many_arguments)]
pub fn rotary_deburr(
    b: &mut Builder,
    mesh: &Mesh,
    picked: Option<&[bool]>,
    dc: &DropCutter,
    clear: &dyn Fn(f64, f64, f64) -> bool,
    safe_r: f64,
    op: &RotaryDeburr,
) -> Result<usize, String> {
    if op.depth <= 0.0 {
        return Err("rotary deburr: the depth must be more than 0".into());
    }
    let (x0, x1) = (
        op.x_range[0].min(op.x_range[1]),
        op.x_range[0].max(op.x_range[1]),
    );
    // (not the part's back end: the bar goes on past it to the chuck, its edges are not edges
    // of the stock until it is parted off; the holder went into the bar there)
    let back = mesh.bounds().map_or(f64::NEG_INFINITY, |(lo, _)| lo[0]);
    let back_clear = back + 0.25;
    let chains = edges_and_walls(mesh, x0.max(back_clear), x1, op.min_angle, picked);
    if chains.is_empty() && picked.is_some() {
        b.warnings.push(format!(
            "rotary deburr: no sharp edge of the picked faces a tool over the axis reaches in X {x0:.1}..{x1:.1} (faces turning by {:.0}° or more, one of them looking out from the axis)",
            op.min_angle
        ));
        return Ok(0);
    }
    if chains.is_empty() {
        b.warnings.push(format!(
            "rotary deburr: no sharp edge a tool over the axis reaches in X {x0:.1}..{x1:.1} (faces turning by {:.0}° or more, one of them looking out from the axis)",
            op.min_angle
        ));
        return Ok(0);
    }
    b.comment("--- rotary deburr (V-bit along the edges, 4-axis simultaneous) ---");
    let step = op.sample_mm.max(0.02);
    let mut done = 0;
    let mut skipped = 0usize;
    // the runs along the edges (X, tip radius, A), cut in the order found, or in a tour
    let mut runs: Vec<Vec<(f64, f64, f64)>> = Vec::new();
    for (chain, walls) in &chains {
        // resampled along the edge, each point the bit's tip: `depth` below the edge, and as far
        // out over its wall as that wall slopes away from the bit's axis (Mar: "rotary deburr also
        // takes a weird path": under the edge, a wall sloping away left the tip buried below it,
        // and the cone cut a V-groove there, a slot across a blade's top where it turns steeply
        // down, not a chamfer; on the wall, the cone's other side clears it)
        let tip = |p: [f64; 3], n: [f64; 3]| -> [f64; 3] {
            let rho = p[1].dhypot(p[2]).max(1e-9);
            let out = [0.0, p[1] / rho, p[2] / rho];
            let up = dot(n, out);
            let h = [n[0] - up * out[0], n[1] - up * out[1], n[2] - up * out[2]];
            let hl = dot(h, h).sqrt();
            // (how far out over the wall: depth / tan of its slope, at most the depth)
            let s = if hl > 1e-6 && up > 0.0 {
                (op.depth * up / hl).min(op.depth)
            } else {
                0.0
            };
            [0, 1, 2].map(|i| p[i] - op.depth * out[i] + s * h[i] / hl.max(1e-9))
        };
        let mut pts: Vec<([f64; 3], [f64; 3])> = vec![(chain[0], tip(chain[0], walls[0]))];
        // (where the edge turns a corner onto another wall, its tip moved out by another
        // amount: a run of its own each side, not the bit cut straight across the corner)
        let mut corner: Vec<bool> = vec![false];
        for (i, (w, &n)) in chain.windows(2).zip(walls).enumerate() {
            let turned = i > 0 && dot(walls[i - 1], n) < CORNER_TURN.to_radians().dcos() && {
                let (t0, t1) = (tip(w[0], walls[i - 1]), tip(w[0], n));
                dot(sub(t1, t0), sub(t1, t0)).sqrt() > CORNER_JUMP
            };
            if turned {
                pts.push((w[0], tip(w[0], n)));
                corner.push(true);
            }
            let l = dot(sub(w[1], w[0]), sub(w[1], w[0])).sqrt();
            let n_pts = (l / step).ceil().max(1.0) as usize;
            for k in 1..=n_pts {
                let f = k as f64 / n_pts as f64;
                let p = [0, 1, 2].map(|i| w[0][i] + (w[1][i] - w[0][i]) * f);
                pts.push((p, tip(p, n)));
                corner.push(false);
            }
        }
        // each point: X, its radius and the A that puts it under the tool (continuous)
        let mut a_prev: Option<f64> = None;
        let mut run: Vec<(f64, f64, f64)> = Vec::new();
        let flush = |runs: &mut Vec<Vec<(f64, f64, f64)>>, run: &mut Vec<(f64, f64, f64)>| {
            if run.len() >= 2 {
                runs.push(std::mem::take(run));
            }
            run.clear();
        };
        for (&(p, t), &turn) in pts.iter().zip(&corner) {
            if turn {
                flush(&mut runs, &mut run);
            }
            let (t_rho, theta) = (t[1].dhypot(t[2]), t[2].datan2(t[1]).to_degrees());
            let mut a = 90.0 - theta;
            if let Some(q) = a_prev {
                a += 360.0 * ((q - a) / 360.0).round();
            }
            a_prev = Some(a);
            // (the cone over this point meets the part above the edge: something else in the
            // way there; the run stops)
            let first = dc.radius_at(t[0], a, 0.0);
            // (nor where the shank or the holder over it would meet the part: a short V-bit
            // between a hub's fins)
            let blocked = !clear(t[0], a, t_rho);
            if blocked {
                skipped += 1;
            }
            if first > t_rho + op.depth + 0.05 || p[0] < back_clear || blocked {
                flush(&mut runs, &mut run);
                continue;
            }
            run.push((t[0], t_rho, a));
        }
        flush(&mut runs, &mut run);
    }
    // (`order: tour`, survey item 7: the runs in a tour short as a whole, each from whichever
    // end is nearer, A from the turn nearest where it is; the cost of going between two: the
    // rapid along X and round together, A's degrees counted as mm as the controller counts them)
    let tour = op.order == crate::job::ChainOrder::Tour;
    if tour && runs.len() > 1 {
        let gap = |p: (f64, f64), q: (f64, f64)| {
            let da = (q.1 - p.1) - ((q.1 - p.1) / 360.0).round() * 360.0;
            (q.0 - p.0).dhypot(da)
        };
        let end = |r: &(f64, f64, f64)| (r.0, r.2);
        let pieces: Vec<super::order::Piece<(f64, f64)>> = runs
            .iter()
            .map(|r| super::order::Piece {
                start: end(&r[0]),
                end: end(&r[r.len() - 1]),
                turns: true,
            })
            .collect();
        let order = super::order::tour((x1, b.a), &pieces, &gap);
        runs = order
            .into_iter()
            .map(|(k, back)| {
                let mut r = runs[k].clone();
                if back {
                    r.reverse();
                }
                r
            })
            .collect();
    }
    for mut run in runs {
        if tour {
            let shift = 360.0 * ((b.a - run[0].2) / 360.0).round();
            for p in &mut run {
                p.2 += shift;
            }
        }
        let (x, r, a) = run[0];
        b.rapid_r(safe_r);
        b.rapid(Some(x), None, Some(a));
        b.rapid_r(r + op.depth + 0.5);
        b.plunge(r, op.plunge_feed);
        for &(x, r, a) in run.iter().skip(1) {
            b.cut(x, r, a, op.feed, op.plunge_feed);
        }
        b.rapid_r(safe_r);
        done += 1;
    }
    if skipped > 0 {
        b.warnings.push(format!(
            "rotary deburr: {:.0} mm of edges left where the tool's shank or holder would come within {:.1} mm of the part or the stock (rough or finish first, or a longer tool)",
            skipped as f64 * step,
            2.0 * crate::collision::NEAR_MISS
        ));
    }
    Ok(done)
}
