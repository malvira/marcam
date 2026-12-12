//! Rotary deburring (4-axis simultaneous): the part's sharp convex edges a tool over the axis
//! can reach (a blade's or a fin's top edges, a groove's lips) chamfered with a V-bit that
//! follows each edge, X and A together, its tip `depth` below it.
//!
//! The V-bit stands over the axis with its axis through the edge. Where one face of the edge
//! looks out from the axis (a top) and the other runs down from it (a wall), the cone takes
//! `depth` off the wall and `depth · tan(half angle)` off the top: a 90° bit, a 45° chamfer
//! `depth` on each leg. An edge whose top no face looks out from the axis it cannot reach is
//! left; so is a stretch where the cone over it would meet the part elsewhere first.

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
    deburr_edges_with(mesh, x0, x1, min_angle, false, None)
        .into_iter()
        .map(|(c, _)| c.into_iter().map(|(p, _)| p).collect())
        .collect()
}

/// An edge's chain of points, each with the edge's bisector there, and along each stretch of it
/// its wall's outward normal (the face of the edge that runs down from the top).
type Walled = (Vec<([f64; 3], [f64; 3])>, Vec<[f64; 3]>);

/// [`deburr_edges`], each point with the edge's bisector there (the two faces' normals added,
/// unit: the way a V-bit cuts it evenly), each stretch with its wall's outward normal. `by_turn` (survey item 9): through a vertex where more
/// than two sharp edges meet, a chain goes on along the one it turns least to (within 60°), where
/// [`deburr_edges`] stops; `picked`: only edges of the picked faces (a sub-mesh of the part's).
pub(crate) fn deburr_edges_with(
    mesh: &Mesh,
    x0: f64,
    x1: f64,
    min_angle: f64,
    by_turn: bool,
    picked: Option<&Mesh>,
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
    // (the picked faces' edges)
    let on_picks: Option<std::collections::HashSet<(VKey, VKey)>> = picked.map(|m| {
        let mut set = std::collections::HashSet::new();
        for t in &m.triangles {
            for e in 0..3 {
                let (a, b) = (key(&t[e]), key(&t[(e + 1) % 3]));
                set.insert(if a < b { (a, b) } else { (b, a) });
            }
        }
        set
    });
    let cos_turn = min_angle.to_radians().cos();
    let cos_out = 35f64.to_radians().cos();
    let centroid = |t: &[[f64; 3]; 3]| [0, 1, 2].map(|k| (t[0][k] + t[1][k] + t[2][k]) / 3.0);
    let mut sharp: Vec<(VKey, VKey, [f64; 3])> = Vec::new();
    let mut wall: HashMap<(VKey, VKey), [f64; 3]> = HashMap::new();
    for (&(a, b), list) in &edges {
        if list.len() != 2 {
            continue;
        }
        if on_picks.as_ref().is_some_and(|s| !s.contains(&(a, b))) {
            continue;
        }
        let (ta, tb) = (list[0], list[1]);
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
        if mid[0] < x0 - 1e-9 || mid[0] > x1 + 1e-9 {
            continue;
        }
        let rho = mid[1].hypot(mid[2]);
        if rho < 1e-6 {
            continue;
        }
        let out = [0.0, mid[1] / rho, mid[2] / rho];
        // (a top: one face looking out from the axis)
        if dot(na, out).max(dot(nb, out)) < cos_out {
            continue;
        }
        let bis = [0, 1, 2].map(|k| na[k] + nb[k]);
        let l = dot(bis, bis).sqrt().max(1e-12);
        sharp.push((a, b, bis.map(|c| c / l)));
        wall.insert((a, b), if dot(na, out) < dot(nb, out) { na } else { nb });
    }
    // (in an order of their own: the map's changes from run to run, and the G-code with it)
    sharp.sort_unstable_by_key(|p| (p.0, p.1));
    // chained: through vertices two sharp edges share
    let mut by: HashMap<VKey, Vec<usize>> = HashMap::new();
    for (i, &(a, b, _)) in sharp.iter().enumerate() {
        by.entry(a).or_default().push(i);
        by.entry(b).or_default().push(i);
    }
    let mut used = vec![false; sharp.len()];
    let mut chains = Vec::new();
    // (from an end where there is one, else anywhere: a loop)
    let mut order: Vec<usize> = (0..sharp.len()).collect();
    order.sort_by_key(|&i| {
        let (a, b, _) = sharp[i];
        let ends = (by[&a].len() != 2) as u8 + (by[&b].len() != 2) as u8;
        std::cmp::Reverse(ends)
    });
    // (with `by_turn`, an end: where one sharp edge ends, not where several meet)
    let is_end = |v: &VKey| {
        if by_turn {
            by[v].len() == 1
        } else {
            by[v].len() != 2
        }
    };
    let cos_go = 60f64.to_radians().cos();
    for start in order {
        if used[start] {
            continue;
        }
        used[start] = true;
        let (a, b, n0) = sharp[start];
        let (first, mut cur) = if is_end(&a) { (a, b) } else { (b, a) };
        // (each point's bisector: its edges' added)
        let mut chain = vec![(at[&first], n0), (at[&cur], n0)];
        let mut walls = vec![wall[&(a, b)]];
        let mut prev = first;
        loop {
            let dir = sub(at[&cur], at[&prev]);
            let next = if by_turn {
                let dl = dot(dir, dir).sqrt().max(1e-12);
                by[&cur]
                    .iter()
                    .copied()
                    .filter(|&e| !used[e])
                    .map(|e| {
                        let (p, q, _) = sharp[e];
                        let o = if p == cur { q } else { p };
                        let d = sub(at[&o], at[&cur]);
                        (e, dot(dir, d) / (dl * dot(d, d).sqrt().max(1e-12)))
                    })
                    .filter(|&(_, c)| c >= cos_go)
                    .max_by(|x, y| x.1.total_cmp(&y.1))
                    .map(|(e, _)| e)
            } else {
                by[&cur]
                    .iter()
                    .copied()
                    .filter(|&e| !used[e])
                    .find(|_| by[&cur].len() == 2)
            };
            let Some(e) = next else { break };
            used[e] = true;
            let (p, q, n) = sharp[e];
            walls.push(wall[&(p, q)]);
            prev = cur;
            cur = if p == cur { q } else { p };
            let k = chain.len() - 1;
            let m = [0, 1, 2].map(|i| chain[k].1[i] + n[i]);
            let l = dot(m, m).sqrt().max(1e-12);
            chain[k].1 = m.map(|c| c / l);
            chain.push((at[&cur], n));
        }
        chains.push((chain, walls));
    }
    chains
}

/// How far the V-bit's axis leans off the radius towards an edge's bisector (survey item 9,
/// `tool_axis: bisector`), degrees.
const LEAN_MOST: f64 = 40.0;

/// Plan the deburring: each chain followed with the V-bit over the axis through it, `depth`
/// below the edge. `dc` the V-bit's drop-cutter (where the cone over a point first meets the
/// part: a stretch where that is above the edge is left; with `tool_axis: bisector` it must reach
/// the Y the tool stands off the axis); `clear(x, a, y, tip)`: the shank and holder over a tip
/// there (`y` off the axis, the tip that high) clear of the part (else the stretch is left too).
/// `picked`: the picked faces (a sub-mesh), their edges alone.
pub fn rotary_deburr(
    b: &mut Builder,
    mesh: &Mesh,
    picked: Option<&Mesh>,
    dc: &DropCutter,
    clear: &dyn Fn(f64, f64, f64, f64) -> bool,
    safe_r: f64,
    op: &RotaryDeburr,
) -> Result<usize, String> {
    use crate::job::DeburrAxis;
    if op.depth <= 0.0 {
        return Err("rotary deburr: the depth must be more than 0".into());
    }
    let (x0, x1) = (
        op.x_range[0].min(op.x_range[1]),
        op.x_range[0].max(op.x_range[1]),
    );
    let bisector = op.tool_axis == DeburrAxis::Bisector;
    // (not the part's back end: the bar goes on past it to the chuck, its edges are not edges
    // of the stock until it is parted off; the holder went into the bar there)
    let back = mesh.bounds().map_or(f64::NEG_INFINITY, |(lo, _)| lo[0]);
    let back_clear = back + 0.25;
    let chains = deburr_edges_with(mesh, x0.max(back_clear), x1, op.min_angle, bisector, picked);
    if chains.is_empty() {
        b.warnings.push(if picked.is_some() {
            format!("rotary deburr: no sharp edge of the picked faces a tool reaches in X {x0:.1}..{x1:.1}")
        } else {
            format!(
            "rotary deburr: no sharp edge a tool over the axis reaches in X {x0:.1}..{x1:.1} (faces turning by {:.0}° or more, one of them looking out from the axis)",
            op.min_angle
        )
        });
        return Ok(0);
    }
    b.comment("--- rotary deburr (V-bit along the edges, 4-axis simultaneous) ---");
    let step = op.sample_mm.max(0.02);
    let mut done = 0;
    let mut skipped = 0usize;
    // the runs along the edges ([X, Y, tip Z, A] in the machine's frame: over the axis, Y 0 and
    // the tip's radius), cut in the order found, or in a tour
    let mut runs: Vec<Vec<[f64; 4]>> = Vec::new();
    let flush = |runs: &mut Vec<Vec<[f64; 4]>>, run: &mut Vec<[f64; 4]>| {
        if run.len() >= 2 {
            runs.push(std::mem::take(run));
        }
        run.clear();
    };
    for (chain, walls) in &chains {
        // over the axis, each point the bit's tip: `depth` below the edge, and as far out over its
        // wall as that wall slopes away from the bit's axis (Mar: "rotary deburr also takes a
        // weird path": under the edge, a wall sloping away left the tip buried below it, and the
        // cone cut a V-groove there, a slot across a blade's top where it turns steeply down, not
        // a chamfer; on the wall, the cone's other side clears it)
        let tip = |p: [f64; 3], n: [f64; 3]| -> [f64; 3] {
            let rho = p[1].hypot(p[2]).max(1e-9);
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
        // resampled along the edge (the bisector between its points too; the tip over the axis
        // for each)
        let mut pts: Vec<([f64; 3], [f64; 3], [f64; 3])> =
            vec![(chain[0].0, chain[0].1, tip(chain[0].0, walls[0]))];
        // (over the axis, where the edge turns a corner onto another wall, its tip moved out by
        // another amount: a run of its own each side, not the bit cut straight across the
        // corner)
        let mut corner: Vec<bool> = vec![false];
        for (i, (w, &wn)) in chain.windows(2).zip(walls).enumerate() {
            let ((p0, n0), (p1, n1)) = (w[0], w[1]);
            let turned =
                !bisector && i > 0 && dot(walls[i - 1], wn) < CORNER_TURN.to_radians().cos() && {
                    let (t0, t1) = (tip(p0, walls[i - 1]), tip(p0, wn));
                    dot(sub(t1, t0), sub(t1, t0)).sqrt() > CORNER_JUMP
                };
            if turned {
                pts.push((p0, n0, tip(p0, wn)));
                corner.push(true);
            }
            let l = dot(sub(p1, p0), sub(p1, p0)).sqrt();
            let n = (l / step).ceil().max(1.0) as usize;
            for k in 1..=n {
                let f = k as f64 / n as f64;
                let m = [0, 1, 2].map(|i| n0[i] + (n1[i] - n0[i]) * f);
                let ml = dot(m, m).sqrt().max(1e-12);
                let p = [0, 1, 2].map(|i| p0[i] + (p1[i] - p0[i]) * f);
                pts.push((p, m.map(|c| c / ml), tip(p, wn)));
                corner.push(false);
            }
        }
        // each point: the A that puts its tip (over the axis) or its bisector (leant) under the
        // tool, continuous
        let mut a_prev: Option<f64> = None;
        let mut run: Vec<[f64; 4]> = Vec::new();
        for (&(p, bis, t), &turn) in pts.iter().zip(&corner) {
            if turn {
                flush(&mut runs, &mut run);
            }
            let theta = if bisector {
                p[2].atan2(p[1]).to_degrees()
            } else {
                t[2].atan2(t[1]).to_degrees()
            };
            // (with the bisector: its way in the YZ plane, no further off the radius than
            // LEAN_MOST)
            let dir = if bisector && bis[1].hypot(bis[2]) > 0.2 {
                let phi = bis[2].atan2(bis[1]).to_degrees();
                let off = (phi - theta) - 360.0 * ((phi - theta) / 360.0).round();
                theta + off.clamp(-LEAN_MOST, LEAN_MOST)
            } else {
                theta
            };
            let mut a = 90.0 - dir;
            if let Some(q) = a_prev {
                a += 360.0 * ((q - a) / 360.0).round();
            }
            a_prev = Some(a);
            let (x, y, z, edge) = if bisector {
                let d = dir.to_radians();
                let tip = [p[0], p[1] - op.depth * d.cos(), p[2] - op.depth * d.sin()];
                let (t, e) = (
                    crate::kinematics::to_machine(tip, a),
                    crate::kinematics::to_machine(p, a),
                );
                (t[0], t[1], t[2], e[2])
            } else {
                let t_rho = t[1].hypot(t[2]);
                (t[0], 0.0, t_rho, t_rho + op.depth)
            };
            // (the cone over this point meets the part above the edge: something else in the
            // way there; the run stops)
            let first = if bisector {
                dc.radius_at_offset(x, a, y, 0.0)
            } else {
                dc.radius_at(x, a, 0.0)
            };
            // (nor where the shank or the holder over it would meet the part: a short V-bit
            // between a hub's fins)
            let blocked = !clear(x, a, y, z);
            if blocked {
                skipped += 1;
            }
            if first > edge + 0.05 || p[0] < back_clear || blocked {
                flush(&mut runs, &mut run);
                continue;
            }
            run.push([x, y, z, a]);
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
            (q.0 - p.0).hypot(da)
        };
        let end = |r: &[f64; 4]| (r[0], r[3]);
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
            let shift = 360.0 * ((b.a - run[0][3]) / 360.0).round();
            for p in &mut run {
                p[3] += shift;
            }
        }
        if bisector {
            // (the tool off the axis in Y: turned poses, back over the axis at the safe height
            // after)
            use super::rotary_wall::upright;
            let [x, y, z, a] = run[0];
            b.rapid_r(safe_r);
            b.moves.push(upright(x, 0.0, safe_r, a, None));
            b.moves.push(upright(x, y, safe_r, a, None));
            b.moves.push(upright(x, y, z + op.depth + 0.5, a, None));
            b.moves.push(upright(x, y, z, a, Some(op.plunge_feed)));
            for &[x, y, z, a] in run.iter().skip(1) {
                b.moves.push(upright(x, y, z, a, Some(op.feed)));
            }
            let [x, y, _, a] = run[run.len() - 1];
            b.moves.push(upright(x, y, safe_r, a, None));
            b.moves.push(upright(x, 0.0, safe_r, a, None));
            b.rapid(Some(x), Some(safe_r), Some(a));
        } else {
            let [x, _, r, a] = run[0];
            b.rapid_r(safe_r);
            b.rapid(Some(x), None, Some(a));
            b.rapid_r(r + op.depth + 0.5);
            b.plunge(r, op.plunge_feed);
            for &[x, _, r, a] in run.iter().skip(1) {
                b.cut(x, r, a, op.feed, op.plunge_feed);
            }
            b.rapid_r(safe_r);
        }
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
