//! (survey item 22) Material left by point-vector clipping (Jerard & Drysdale): the part's
//! surface sampled into points, each carrying a segment along its outward normal from the
//! surface out to the stock's edge (at most [`PvParams::reach`]); every tool pose of every cutting
//! move clips the segments it passes through. What is left of a segment is the material left
//! there; a segment clipped below the surface is a gouge, as deep as the clip. Exact where the
//! tool is (no cells: the tool's own shape against each point's line), the same seen from any
//! side, under overhangs too.

use crate::dexel::{seg_poses, ToolSolid};
use crate::job::Job;
use crate::mesh::Mesh;
use crate::Toolpath;
use serde::Serialize;

/// How finely and how far it looks.
#[derive(Debug, Clone, Copy)]
pub struct PvParams {
    /// Points at most this far apart on the surface (mm).
    pub spacing: f64,
    /// A point's segment out from the surface at most this long (mm): more left reads as this.
    pub reach: f64,
    /// And in below the surface (mm): the deepest gouge it can tell.
    pub depth: f64,
    /// Tool poses along a move at most this far apart (mm).
    pub step: f64,
}

impl Default for PvParams {
    fn default() -> Self {
        PvParams {
            spacing: 0.2,
            reach: 2.0,
            depth: 2.0,
            step: 0.05,
        }
    }
}

/// What the vectors say.
#[derive(Debug, Clone, Default, Serialize)]
pub struct PvLeft {
    pub points: usize,
    /// Points with no stock over them to begin with (the stock's edge on the surface).
    pub bare: usize,
    /// Points no tool came to (their whole segment left).
    pub untouched: usize,
    /// Points on faces inside the part or wound inward (a mesh not closed), left out.
    pub inner: usize,
    /// Of the points a tool came to: the most left (mm), the mean, and how many over 0.05 / 0.1
    /// / 0.2 / 0.5 mm.
    pub max_left: f64,
    pub mean_left: f64,
    pub over: [usize; 4],
    /// Below the surface: the deepest (mm) and how many points over 0.02 mm.
    pub max_gouge: f64,
    pub gouges: usize,
    /// The most left: [left, x, y, z], at most 20.
    pub worst: Vec<[f64; 4]>,
    /// The deepest gouges: [depth, x, y, z], at most 20.
    pub worst_gouges: Vec<[f64; 4]>,
}

struct Pt {
    p: [f64; 3],
    n: [f64; 3],
    /// The segment's outer end (mm along `n`): the stock's edge, then each clip.
    len: f64,
    start: f64,
    touched: bool,
    /// How far in the part goes under it, along -n (at most the depth): a clip wholly past it is
    /// the tool beyond a thin wall, not in it. NaN: not yet cast.
    thick: f64,
    /// On a face inside the part or wound inward (a mesh that is not closed): out along its
    /// normal is still the part. Such points are left out.
    inner: bool,
}

/// The part's triangles in cells, for rays cast into it.
struct TriGrid<'a> {
    mesh: &'a Mesh,
    cell: f64,
    map: std::collections::HashMap<(i64, i64, i64), Vec<u32>>,
}

impl<'a> TriGrid<'a> {
    fn new(mesh: &'a Mesh, cell: f64) -> TriGrid<'a> {
        let mut map: std::collections::HashMap<(i64, i64, i64), Vec<u32>> =
            std::collections::HashMap::new();
        for (k, t) in mesh.triangles.iter().enumerate() {
            let lo = [0, 1, 2].map(|d| (t[0][d].min(t[1][d]).min(t[2][d]) / cell).floor() as i64);
            let hi = [0, 1, 2].map(|d| (t[0][d].max(t[1][d]).max(t[2][d]) / cell).floor() as i64);
            for i in lo[0]..=hi[0] {
                for j in lo[1]..=hi[1] {
                    for l in lo[2]..=hi[2] {
                        map.entry((i, j, l)).or_default().push(k as u32);
                    }
                }
            }
        }
        TriGrid { mesh, cell, map }
    }

    /// The first face the ray from `p` along `d` meets past a hair, within `max` (`max`: none),
    /// and whether the ray leaves the part there (the face's normal along the ray).
    fn first_hit(&self, p: [f64; 3], d: [f64; 3], max: f64) -> (f64, bool) {
        let mut seen: Vec<u32> = Vec::new();
        let mut best = max;
        let mut leaves = false;
        let n = ((max / (0.5 * self.cell)).ceil() as usize).max(1);
        for s in 0..=n {
            let t = max * s as f64 / n as f64;
            let q = [0, 1, 2].map(|k| ((p[k] + d[k] * t) / self.cell).floor() as i64);
            for di in -1..=1 {
                for dj in -1..=1 {
                    for dl in -1..=1 {
                        let Some(v) = self.map.get(&(q[0] + di, q[1] + dj, q[2] + dl)) else {
                            continue;
                        };
                        for &k in v {
                            if seen.contains(&k) {
                                continue;
                            }
                            seen.push(k);
                            let tri = self.mesh.triangles[k as usize];
                            if let Some(h) = ray_tri(p, d, tri) {
                                if h > 1e-4 && h < best {
                                    best = h;
                                    let nn = cross(sub(tri[1], tri[0]), sub(tri[2], tri[0]));
                                    leaves = dot(nn, d) > 0.0;
                                }
                            }
                        }
                    }
                }
            }
        }
        (best, leaves)
    }
}

/// Möller–Trumbore: where the ray meets the triangle.
fn ray_tri(o: [f64; 3], d: [f64; 3], t: [[f64; 3]; 3]) -> Option<f64> {
    let e1 = sub(t[1], t[0]);
    let e2 = sub(t[2], t[0]);
    let p = cross(d, e2);
    let det = dot(e1, p);
    if det.abs() < 1e-14 {
        return None;
    }
    let inv = 1.0 / det;
    let s = sub(o, t[0]);
    let u = dot(s, p) * inv;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = cross(s, e1);
    let v = dot(d, q) * inv;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    Some(dot(e2, q) * inv)
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// The part's surface as points at most `s` apart, each with its face's outward normal.
fn sample(mesh: &Mesh, s: f64) -> Vec<([f64; 3], [f64; 3])> {
    let mut out = Vec::new();
    for t in &mesh.triangles {
        let (a, b, c) = (t[0], t[1], t[2]);
        let nn = cross(sub(b, a), sub(c, a));
        let l = dot(nn, nn).sqrt();
        if l < 1e-12 {
            continue;
        }
        let n = nn.map(|v| v / l);
        let longest = [sub(b, a), sub(c, b), sub(a, c)]
            .iter()
            .map(|e| dot(*e, *e).sqrt())
            .fold(0.0, f64::max);
        let k = ((longest / s).ceil() as usize).max(1);
        // barycentric points on a k-grid, at the small triangles' centres
        for i in 0..k {
            for j in 0..k - i {
                for up in [false, true] {
                    if up && i + j + 1 >= k {
                        continue;
                    }
                    let (u, v) = if up {
                        ((i as f64 + 2.0 / 3.0), (j as f64 + 2.0 / 3.0))
                    } else {
                        ((i as f64 + 1.0 / 3.0), (j as f64 + 1.0 / 3.0))
                    };
                    let (u, v) = (u / k as f64, v / k as f64);
                    let p = [0, 1, 2].map(|d| a[d] + u * (b[d] - a[d]) + v * (c[d] - a[d]));
                    out.push((p, n));
                }
            }
        }
    }
    out
}

/// Where the line `p + t n` leaves the stock (the bar round X, or the block), from t = 0.
fn stock_exit(job: &Job, p: [f64; 3], n: [f64; 3]) -> f64 {
    if let Some(b) = &job.stock_box {
        let mut t = f64::INFINITY;
        for d in 0..3 {
            if n[d] > 1e-12 {
                t = t.min((b.max[d] - p[d]) / n[d]);
            } else if n[d] < -1e-12 {
                t = t.min((b.min[d] - p[d]) / n[d]);
            }
        }
        return t;
    }
    let r = job.stock.radius;
    // |(p + t n)_yz| = r
    let (a, b, c) = (
        n[1] * n[1] + n[2] * n[2],
        2.0 * (p[1] * n[1] + p[2] * n[2]),
        p[1] * p[1] + p[2] * p[2] - r * r,
    );
    let mut t = f64::INFINITY;
    if a > 1e-12 {
        let disc = b * b - 4.0 * a * c;
        if disc >= 0.0 {
            t = (-b + disc.sqrt()) / (2.0 * a);
        }
    }
    // the bar's ends: X from -length to 0
    if n[0] > 1e-12 {
        t = t.min((0.0 - p[0]) / n[0]);
    } else if n[0] < -1e-12 {
        t = t.min((-job.stock.length - p[0]) / n[0]);
    }
    t
}

/// The interval of t where the line `q + t n` is inside the tool at `tip` along `dir`; None:
/// it misses.
fn clip(
    tool: &ToolSolid,
    tip: [f64; 3],
    dir: [f64; 3],
    q: [f64; 3],
    n: [f64; 3],
) -> Option<(f64, f64)> {
    let r = tool.radius;
    let w = sub(q, tip);
    // the cylinder of radius r about the axis, between axial heights h0 and h1
    let cyl = |h0: f64, h1: f64| -> Option<(f64, f64)> {
        let (wa, na) = (dot(w, dir), dot(n, dir));
        let wp = sub(w, dir.map(|v| v * wa));
        let np = sub(n, dir.map(|v| v * na));
        let (a, b, c) = (dot(np, np), 2.0 * dot(wp, np), dot(wp, wp) - r * r);
        let (mut lo, mut hi) = if a < 1e-14 {
            if c > 0.0 {
                return None;
            }
            (f64::NEG_INFINITY, f64::INFINITY)
        } else {
            let disc = b * b - 4.0 * a * c;
            if disc < 0.0 {
                return None;
            }
            let s = disc.sqrt();
            ((-b - s) / (2.0 * a), (-b + s) / (2.0 * a))
        };
        // h(t) = wa + t na within [h0, h1]
        if na.abs() < 1e-14 {
            if wa < h0 || wa > h1 {
                return None;
            }
        } else {
            let (t0, t1) = ((h0 - wa) / na, (h1 - wa) / na);
            lo = lo.max(t0.min(t1));
            hi = hi.min(t0.max(t1));
        }
        (lo <= hi).then_some((lo, hi))
    };
    if tool.ball {
        let centre = [0, 1, 2].map(|d| tip[d] + r * dir[d]);
        let wc = sub(q, centre);
        let b = dot(wc, n);
        let disc = b * b - (dot(wc, wc) - r * r);
        let sphere = (disc >= 0.0).then(|| (-b - disc.sqrt(), -b + disc.sqrt()));
        let body = cyl(r, tool.height);
        return match (sphere, body) {
            (Some(s), Some(b)) => Some((s.0.min(b.0), s.1.max(b.1))),
            (s, b) => s.or(b),
        };
    }
    if tool.cone > 0.0 {
        // (a V-bit or a tapered ball: sampled along the line, the cone's profile)
        let prof = |h: f64| -> f64 {
            if h < 0.0 {
                return -1.0;
            }
            if tool.tip > 0.0 {
                let (_, start, _) = tool.taper();
                if h < start {
                    let d = tool.tip - h;
                    return (tool.tip * tool.tip - d * d).max(0.0).sqrt();
                }
            }
            (h * tool.cone + if tool.tip > 0.0 { tool.tip } else { 0.0 }).min(r)
        };
        let (wa, na) = (dot(w, dir), dot(n, dir));
        let mut lo = f64::INFINITY;
        let mut hi = f64::NEG_INFINITY;
        let mut t = -4.0;
        while t <= 4.0 {
            let h = wa + t * na;
            let x = sub(
                [w[0] + t * n[0], w[1] + t * n[1], w[2] + t * n[2]],
                dir.map(|v| v * h),
            );
            if h <= tool.height && dot(x, x).sqrt() <= prof(h) {
                lo = lo.min(t);
                hi = hi.max(t);
            }
            t += 0.005;
        }
        return (lo <= hi).then_some((lo, hi));
    }
    cyl(0.0, tool.height)
}

/// Material left on `mesh` after all of `tps`, by point vectors.
pub fn left_by_vectors(job: &Job, tps: &[Toolpath], mesh: &Mesh, prm: PvParams) -> PvLeft {
    let pts0 = sample(mesh, prm.spacing);
    let mut pts: Vec<Pt> = pts0
        .into_iter()
        .map(|(p, n)| {
            let e = stock_exit(job, p, n).min(prm.reach);
            Pt {
                p,
                n,
                len: e,
                start: e,
                touched: false,
                thick: f64::NAN,
                inner: false,
            }
        })
        .collect();
    // (no stock over them to begin with: nothing to clip, counted apart)
    let bare = pts.iter().filter(|q| q.start <= 0.005).count();
    pts.retain(|q| q.start > 0.005);
    let segs: Vec<crate::sim::Segment> = crate::sim::segments(tps)
        .into_iter()
        .filter(|s| s.from.is_some())
        .collect();
    let solid = |t: u32| -> Option<ToolSolid> {
        let c = job
            .tool(t)
            .and_then(|d| crate::cutter_for(t, d.shape).ok())?;
        Some(ToolSolid::of_cutter(&c, 40.0))
    };
    // the points in 1 mm-ish cells
    let cell = 1.0f64;
    let key = |p: [f64; 3]| -> (i64, i64, i64) {
        (
            (p[0] / cell).floor() as i64,
            (p[1] / cell).floor() as i64,
            (p[2] / cell).floor() as i64,
        )
    };
    let threads = {
        #[cfg(target_arch = "wasm32")]
        {
            1
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            std::thread::available_parallelism().map_or(1, |n| n.get())
        }
    };
    // (each thread its own points: by cell, in turn)
    let mut parts: Vec<Vec<Pt>> = (0..threads).map(|_| Vec::new()).collect();
    for q in pts.drain(..) {
        let (i, j, k) = key(q.p);
        let h =
            (i.wrapping_mul(73_856_093) ^ j.wrapping_mul(19_349_663) ^ k.wrapping_mul(83_492_791))
                .rem_euclid(threads as i64) as usize;
        parts[h].push(q);
    }
    let tris = TriGrid::new(mesh, 1.0);
    let run = |mine: &mut Vec<Pt>| {
        let mut grid: std::collections::HashMap<(i64, i64, i64), Vec<usize>> =
            std::collections::HashMap::new();
        for (ix, q) in mine.iter().enumerate() {
            grid.entry(key(q.p)).or_default().push(ix);
        }
        let mut cand: Vec<usize> = Vec::new();
        for seg in &segs {
            let Some(tool) = seg.tool.and_then(solid) else {
                continue;
            };
            // the tool's lower part (what can reach a point's segment): its flutes' worth
            let low = (prm.reach + 2.0 * tool.radius).min(tool.height);
            let poses = seg_poses(seg, prm.step);
            let grow = tool.radius + prm.reach;
            let mut lo = [f64::INFINITY; 3];
            let mut hi = [f64::NEG_INFINITY; 3];
            for (tip, dir) in &poses {
                for d in 0..3 {
                    let top = tip[d] + dir[d] * low;
                    lo[d] = lo[d].min(tip[d].min(top) - grow);
                    hi[d] = hi[d].max(tip[d].max(top) + grow);
                }
            }
            let (a, b) = (key(lo), key(hi));
            let ncell = ((b.0 - a.0 + 1) * (b.1 - a.1 + 1) * (b.2 - a.2 + 1)) as usize;
            cand.clear();
            if ncell <= grid.len() {
                for i in a.0..=b.0 {
                    for j in a.1..=b.1 {
                        for k in a.2..=b.2 {
                            if let Some(v) = grid.get(&(i, j, k)) {
                                cand.extend_from_slice(v);
                            }
                        }
                    }
                }
            } else {
                for (c, v) in &grid {
                    if (a.0..=b.0).contains(&c.0)
                        && (a.1..=b.1).contains(&c.1)
                        && (a.2..=b.2).contains(&c.2)
                    {
                        cand.extend_from_slice(v);
                    }
                }
            }
            if cand.is_empty() {
                continue;
            }
            for (tip, dir) in &poses {
                for &ix in &cand {
                    let q = &mut mine[ix];
                    if q.len <= -prm.depth {
                        continue;
                    }
                    // (a quick miss: the point farther from the tip than the tool's lower part
                    // and the segment together)
                    let w = sub(q.p, *tip);
                    if dot(w, w) > (low + tool.radius + prm.reach).powi(2) {
                        continue;
                    }
                    if let Some((t0, t1)) = clip(&tool, *tip, *dir, q.p, q.n) {
                        if t1 < -prm.depth || t0 > q.len {
                            continue;
                        }
                        if t0 < 0.0 {
                            // (in under the surface: only as far as the part goes there)
                            if q.thick.is_nan() {
                                q.thick = tris.first_hit(q.p, q.n.map(|v| -v), prm.depth).0;
                                // (out along the normal, the first face met is left by: the
                                // point is inside the part)
                                let (h, leaves) = tris.first_hit(q.p, q.n, prm.reach.max(5.0));
                                q.inner = leaves && h < prm.reach.max(5.0);
                            }
                            // (a tool along the far face of a thin wall: touching it, within a hair)
                            if q.inner || t1 < -q.thick + 0.01 {
                                continue;
                            }
                        }
                        q.touched = true;
                        q.len = q.len.min(t0.max(-prm.depth));
                    }
                }
            }
        }
    };
    #[cfg(target_arch = "wasm32")]
    for m in parts.iter_mut() {
        run(m);
    }
    #[cfg(not(target_arch = "wasm32"))]
    std::thread::scope(|s| {
        for m in parts.iter_mut() {
            s.spawn(|| run(m));
        }
    });
    let all: Vec<Pt> = parts.into_iter().flatten().collect();
    let mut out = PvLeft {
        points: all.len() + bare,
        bare,
        ..Default::default()
    };
    let (mut sum, mut cnt) = (0.0, 0usize);
    let mut worst = Vec::new();
    let mut gouges = Vec::new();
    for q in &all {
        if q.inner {
            out.inner += 1;
            continue;
        }
        if q.len < 0.0 {
            let g = -q.len;
            if g > 0.02 {
                out.gouges += 1;
                gouges.push([g, q.p[0], q.p[1], q.p[2]]);
            }
            out.max_gouge = out.max_gouge.max(g);
        }
        if !q.touched {
            out.untouched += 1;
            continue;
        }
        let l = q.len.max(0.0);
        sum += l;
        cnt += 1;
        out.max_left = out.max_left.max(l);
        for (k, t) in [0.05, 0.1, 0.2, 0.5].iter().enumerate() {
            if l > *t {
                out.over[k] += 1;
            }
        }
        if l > 0.05 {
            worst.push([l, q.p[0], q.p[1], q.p[2]]);
        }
    }
    out.mean_left = if cnt > 0 { sum / cnt as f64 } else { 0.0 };
    worst.sort_by(|a, b| b[0].total_cmp(&a[0]));
    gouges.sort_by(|a, b| b[0].total_cmp(&a[0]));
    worst.truncate(20);
    gouges.truncate(20);
    out.worst = worst;
    out.worst_gouges = gouges;
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dexel::ToolSolid;

    #[test]
    fn a_ball_clips_a_vector_where_it_enters() {
        let t = ToolSolid {
            radius: 1.0,
            ball: true,
            height: 40.0,
            cone: 0.0,
            tip: 0.0,
        };
        // a point on a floor at z 0, its normal up; the ball's tip 0.3 above it
        let c = clip(
            &t,
            [0.0, 0.0, 0.3],
            [0.0, 0.0, 1.0],
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 1.0],
        );
        let (t0, _) = c.unwrap();
        assert!((t0 - 0.3).abs() < 1e-9, "{t0}");
        // the tip 0.2 below the floor: a gouge 0.2 deep
        let c = clip(
            &t,
            [0.0, 0.0, -0.2],
            [0.0, 0.0, 1.0],
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 1.0],
        );
        assert!((c.unwrap().0 + 0.2).abs() < 1e-9);
        // beside it, 0.5 over: the ball's side, sqrt(1 - 0.25) up from its centre's level
        let c = clip(
            &t,
            [0.5, 0.0, 0.0],
            [0.0, 0.0, 1.0],
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 1.0],
        );
        assert!((c.unwrap().0 - (1.0 - 0.75f64.sqrt())).abs() < 1e-9);
        // a flat end: from its bottom face
        let f = ToolSolid { ball: false, ..t };
        let c = clip(
            &f,
            [0.5, 0.0, 0.1],
            [0.0, 0.0, 1.0],
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 1.0],
        );
        assert!((c.unwrap().0 - 0.1).abs() < 1e-9);
        // a wall at x 0 facing -X, the tool's side 0.05 off it
        let c = clip(
            &f,
            [-1.05, 0.0, -5.0],
            [0.0, 0.0, 1.0],
            [0.0, 0.0, 0.0],
            [-1.0, 0.0, 0.0],
        );
        assert!((c.unwrap().0 - 0.05).abs() < 1e-9);
    }
}
