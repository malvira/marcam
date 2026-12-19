//! Offsets of a 2D region (closed polylines, even-odd: an outline and its islands) by
//! distance, as closed loops: the iso-lines of the signed distance to the outline, sampled on
//! a grid and traced with marching squares. Used to clear pockets of any shape.

use crate::engrave::{Nearest, Path2, Region};
use std::collections::HashMap;

/// A grid edge: (i, j, 0) from (i, j) to (i+1, j); (i, j, 1) from (i, j) to (i, j+1).
type Edge = (usize, usize, u8);

/// A region's signed distance (inside positive) sampled on a grid.
pub struct DistanceField {
    pub x0: f64,
    pub y0: f64,
    pub h: f64,
    pub nx: usize,
    pub ny: usize,
    pub d: Vec<f64>,
}

impl DistanceField {
    /// Sample `paths` (even-odd) every `h` mm, distances capped at `cap`.
    pub fn new(paths: &[Path2], h: f64, cap: f64) -> DistanceField {
        DistanceField::padded(paths, h, cap, 0.0)
    }

    /// [`DistanceField::new`] reaching `extra` mm farther out round the region (its loops
    /// outside it, at negative levels down to `-extra`).
    pub fn padded(paths: &[Path2], h: f64, cap: f64, extra: f64) -> DistanceField {
        let region = Region::new(paths, cap);
        let pad = 2.0 * h + extra.max(0.0);
        // uncapped: each sample's distance from the few segments that can be nearest in its
        // 1 mm cell, not from all of them (a billion for a large face at 0.05 mm: seconds);
        // the same values, bit for bit
        let index = cap.is_infinite().then(|| {
            let c = (20.0 * h).max(0.25);
            Nearest::new(
                &region,
                [region.lo[0] - pad - c, region.lo[1] - pad - c],
                [region.hi[0] + pad + c, region.hi[1] + pad + c],
                c,
            )
        });
        let (x0, y0) = (region.lo[0] - pad, region.lo[1] - pad);
        let nx = (((region.hi[0] + pad - x0) / h).ceil() as usize + 1).max(2);
        let ny = (((region.hi[1] + pad - y0) / h).ceil() as usize + 1).max(2);
        let mut d = vec![0.0; nx * ny];
        for j in 0..ny {
            let y = y0 + j as f64 * h;
            let spans = region.spans(y);
            for i in 0..nx {
                let x = x0 + i as f64 * h;
                let inside = spans.iter().any(|&(a, b)| x >= a && x < b);
                let dist = match &index {
                    Some(ix) => ix.distance([x, y]),
                    None => region.distance([x, y], cap),
                };
                d[j * nx + i] = if inside { dist } else { -dist };
            }
        }
        DistanceField {
            x0,
            y0,
            h,
            nx,
            ny,
            d,
        }
    }

    /// (Kiri:Moto set, K4) Several regions (each even-odd: an outline and its islands) as one:
    /// at each sample the largest of their signed distances (inside positive), so its zero
    /// loops are the outlines of their union; `extra` mm of room round them for loops outside.
    pub fn union(sets: &[Vec<Path2>], h: f64, extra: f64) -> DistanceField {
        if sets.len() == 1 {
            return DistanceField::padded(&sets[0], h, f64::INFINITY, extra);
        }
        let regions: Vec<Region> = sets.iter().map(|s| Region::new(s, f64::INFINITY)).collect();
        let pad = 2.0 * h + extra.max(0.0);
        let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        for r in regions.iter().filter(|r| !r.is_empty()) {
            for k in 0..2 {
                lo[k] = lo[k].min(r.lo[k]);
                hi[k] = hi[k].max(r.hi[k]);
            }
        }
        if lo[0] > hi[0] {
            return DistanceField::padded(&[], h, f64::INFINITY, extra);
        }
        let c = (20.0 * h).max(0.25);
        let index: Vec<Nearest> = regions
            .iter()
            .map(|r| {
                Nearest::new(
                    r,
                    [lo[0] - pad - c, lo[1] - pad - c],
                    [hi[0] + pad + c, hi[1] + pad + c],
                    c,
                )
            })
            .collect();
        let (x0, y0) = (lo[0] - pad, lo[1] - pad);
        let nx = (((hi[0] + pad - x0) / h).ceil() as usize + 1).max(2);
        let ny = (((hi[1] + pad - y0) / h).ceil() as usize + 1).max(2);
        let mut d = vec![f64::NEG_INFINITY; nx * ny];
        for (r, ix) in regions.iter().zip(&index) {
            if r.is_empty() {
                continue;
            }
            for j in 0..ny {
                let y = y0 + j as f64 * h;
                let spans = r.spans(y);
                for i in 0..nx {
                    let x = x0 + i as f64 * h;
                    let inside = spans.iter().any(|&(a, b)| x >= a && x < b);
                    let dist = ix.distance([x, y]);
                    let v = if inside { dist } else { -dist };
                    let at = &mut d[j * nx + i];
                    *at = at.max(v);
                }
            }
        }
        DistanceField {
            x0,
            y0,
            h,
            nx,
            ny,
            d,
        }
    }

    /// Polylines (open strokes) swept by a round pen of radius `r`: `r` minus the distance to
    /// the nearest stroke, sampled every `h` mm. Its zero loops are the outlines of the inked
    /// shape (outer ones counter-clockwise, round holes clockwise).
    pub fn from_strokes(paths: &[Path2], r: f64, h: f64) -> DistanceField {
        let refs: Vec<&[[f64; 2]]> = paths.iter().map(|p| p.as_slice()).collect();
        let reach = r + 3.0 * h;
        let index = SegIndex::new(&refs, reach);
        let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        for q in paths.iter().flatten() {
            for k in 0..2 {
                lo[k] = lo[k].min(q[k]);
                hi[k] = hi[k].max(q[k]);
            }
        }
        if !lo[0].is_finite() {
            lo = [0.0; 2];
            hi = [0.0; 2];
        }
        let (x0, y0) = (lo[0] - reach, lo[1] - reach);
        let nx = (((hi[0] + reach - x0) / h).ceil() as usize + 1).max(2);
        let ny = (((hi[1] + reach - y0) / h).ceil() as usize + 1).max(2);
        let mut d = vec![0.0; nx * ny];
        for j in 0..ny {
            for i in 0..nx {
                let p = [x0 + i as f64 * h, y0 + j as f64 * h];
                d[j * nx + i] = r - index.nearest(p);
            }
        }
        DistanceField {
            x0,
            y0,
            h,
            nx,
            ny,
            d,
        }
    }

    pub fn max(&self) -> f64 {
        self.d.iter().copied().fold(f64::NEG_INFINITY, f64::max)
    }

    fn at(&self, i: usize, j: usize) -> f64 {
        self.d[j * self.nx + i]
    }

    fn point(&self, i: usize, j: usize) -> [f64; 2] {
        [self.x0 + i as f64 * self.h, self.y0 + j as f64 * self.h]
    }

    /// Closed loops where the distance equals `level` (> 0), each with the deeper part on its
    /// left: counter-clockwise round an outline, clockwise round an island. A tool running
    /// them in order climb-mills the remaining wall.
    pub fn loops(&self, level: f64) -> Vec<Path2> {
        self.loops_at(level, &|p, q, a, b| {
            let t = if (a - b).abs() > 1e-300 {
                a / (a - b)
            } else {
                0.5
            };
            [p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t]
        })
    }

    /// [`DistanceField::loops`], where the loop crosses each grid edge found by `cross`: from
    /// the edge's ends and their values (less `level`).
    pub fn loops_at(
        &self,
        level: f64,
        cross: &dyn Fn([f64; 2], [f64; 2], f64, f64) -> [f64; 2],
    ) -> Vec<Path2> {
        // edges are keyed by (i, j, dir): dir 0 = horizontal edge from (i, j) to (i+1, j),
        // dir 1 = vertical edge from (i, j) to (i, j+1)
        let crossing = |i: usize, j: usize, dir: u8| -> [f64; 2] {
            let (i2, j2) = if dir == 0 { (i + 1, j) } else { (i, j + 1) };
            let (a, b) = (self.at(i, j) - level, self.at(i2, j2) - level);
            cross(self.point(i, j), self.point(i2, j2), a, b)
        };
        // directed segments: from edge -> to edge, oriented with the inside on the left
        let mut next: HashMap<Edge, Edge> = HashMap::new();
        for j in 0..self.ny - 1 {
            for i in 0..self.nx - 1 {
                let v = [
                    self.at(i, j) > level,         // bottom-left
                    self.at(i + 1, j) > level,     // bottom-right
                    self.at(i + 1, j + 1) > level, // top-right
                    self.at(i, j + 1) > level,     // top-left
                ];
                let bottom = (i, j, 0u8);
                let right = (i + 1, j, 1u8);
                let top = (i, j + 1, 0u8);
                let left = (i, j, 1u8);
                let code = v[0] as u8 | (v[1] as u8) << 1 | (v[2] as u8) << 2 | (v[3] as u8) << 3;
                let centre = 0.25
                    * (self.at(i, j)
                        + self.at(i + 1, j)
                        + self.at(i + 1, j + 1)
                        + self.at(i, j + 1))
                    > level;
                // each directed segment has the deeper side on its right; loops are reversed
                // when traced
                let segs: &[(Edge, Edge)] = match code {
                    0 | 15 => &[],
                    1 => &[(left, bottom)],
                    2 => &[(bottom, right)],
                    3 => &[(left, right)],
                    4 => &[(right, top)],
                    5 => {
                        if centre {
                            &[(left, top), (right, bottom)]
                        } else {
                            &[(left, bottom), (right, top)]
                        }
                    }
                    6 => &[(bottom, top)],
                    7 => &[(left, top)],
                    8 => &[(top, left)],
                    9 => &[(top, bottom)],
                    10 => {
                        if centre {
                            &[(bottom, left), (top, right)]
                        } else {
                            &[(bottom, right), (top, left)]
                        }
                    }
                    11 => &[(top, right)],
                    12 => &[(right, left)],
                    13 => &[(right, bottom)],
                    14 => &[(bottom, left)],
                    _ => &[],
                };
                for &(a, b) in segs {
                    next.insert(a, b);
                }
            }
        }
        let mut out = Vec::new();
        let mut keys: Vec<_> = next.keys().copied().collect();
        keys.sort();
        for start in keys {
            if !next.contains_key(&start) {
                continue;
            }
            let mut loop_pts = Vec::new();
            let mut e = start;
            while let Some(n) = next.remove(&e) {
                loop_pts.push(crossing(e.0, e.1, e.2));
                e = n;
                if e == start {
                    break;
                }
            }
            if loop_pts.len() >= 3 {
                loop_pts.push(loop_pts[0]);
                loop_pts.reverse();
                out.push(loop_pts);
            }
        }
        out
    }
}

/// Polyline segments binned on a grid, for "how far is the nearest one" within a reach.
pub struct SegIndex {
    segs: Vec<[[f64; 2]; 2]>,
    x0: f64,
    y0: f64,
    cell: f64,
    nx: usize,
    ny: usize,
    bins: Vec<Vec<u32>>,
}

impl SegIndex {
    /// The segments of `paths`, binned `cell` mm (queries reach at most `cell`).
    pub fn new(paths: &[&[[f64; 2]]], cell: f64) -> SegIndex {
        let segs: Vec<[[f64; 2]; 2]> = paths
            .iter()
            .flat_map(|p| {
                let mut s: Vec<[[f64; 2]; 2]> = p.windows(2).map(|w| [w[0], w[1]]).collect();
                if p.len() == 1 {
                    s.push([p[0], p[0]]); // a dot
                }
                s
            })
            .collect();
        let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        for s in &segs {
            for q in s {
                for k in 0..2 {
                    lo[k] = lo[k].min(q[k]);
                    hi[k] = hi[k].max(q[k]);
                }
            }
        }
        if segs.is_empty() {
            lo = [0.0; 2];
            hi = [0.0; 2];
        }
        let cell = cell.max(1e-3);
        let nx = (((hi[0] - lo[0]) / cell).floor() as usize + 1).max(1);
        let ny = (((hi[1] - lo[1]) / cell).floor() as usize + 1).max(1);
        let mut bins = vec![Vec::new(); nx * ny];
        for (k, s) in segs.iter().enumerate() {
            let i0 = ((s[0][0].min(s[1][0]) - lo[0]) / cell).floor() as usize;
            let i1 = (((s[0][0].max(s[1][0]) - lo[0]) / cell).floor() as usize).min(nx - 1);
            let j0 = ((s[0][1].min(s[1][1]) - lo[1]) / cell).floor() as usize;
            let j1 = (((s[0][1].max(s[1][1]) - lo[1]) / cell).floor() as usize).min(ny - 1);
            for j in j0..=j1 {
                for i in i0..=i1 {
                    bins[j * nx + i].push(k as u32);
                }
            }
        }
        SegIndex {
            segs,
            x0: lo[0],
            y0: lo[1],
            cell,
            nx,
            ny,
            bins,
        }
    }

    /// Distance from `p` to the nearest segment, or `cell` if none is that close.
    pub fn nearest(&self, p: [f64; 2]) -> f64 {
        let fi = ((p[0] - self.x0) / self.cell).floor();
        let fj = ((p[1] - self.y0) / self.cell).floor();
        let mut best = self.cell;
        for dj in -1i64..=1 {
            for di in -1i64..=1 {
                let (i, j) = (fi as i64 + di, fj as i64 + dj);
                if i < 0 || j < 0 || i >= self.nx as i64 || j >= self.ny as i64 {
                    continue;
                }
                for &k in &self.bins[j as usize * self.nx + i as usize] {
                    let [a, b] = self.segs[k as usize];
                    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                    let l2 = dx * dx + dy * dy;
                    let t = if l2 > 0.0 {
                        (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    let (ex, ey) = (p[0] - a[0] - t * dx, p[1] - a[1] - t * dy);
                    best = best.min((ex * ex + ey * ey).sqrt());
                }
            }
        }
        best
    }
}

impl DistanceField {
    /// Grid points at least `r` inside that no loop passes within `r` of: what a tool of
    /// radius `r` following `loops` would leave. Returns (point, its distance).
    pub fn uncovered(&self, loops: &[&[[f64; 2]]], r: f64) -> Vec<([f64; 2], f64)> {
        let index = SegIndex::new(loops, r * 1.01);
        let mut out = Vec::new();
        for j in 0..self.ny {
            for i in 0..self.nx {
                let d = self.at(i, j);
                if d >= r {
                    let p = self.point(i, j);
                    if index.nearest(p) > r {
                        out.push((p, d));
                    }
                }
            }
        }
        out
    }
}

/// Douglas-Peucker on a closed loop (first point repeated at the end).
/// (Kiri:Moto set, K4) One area from several regions (each even-odd): their union, grown
/// `offset` mm (shrunk when negative), its corners rounded to `smooth` mm (opened: shrunk that
/// much more, then grown back, so a corner sharper than that radius is rounded and anything
/// narrower than twice it goes), as closed outlines (even-odd) sampled every `h` mm. One region
/// with nothing to change comes back as it is.
pub fn area(sets: &[Vec<Path2>], offset: f64, smooth: f64, h: f64) -> Vec<Path2> {
    let sets: Vec<Vec<Path2>> = sets
        .iter()
        .filter(|s| s.iter().any(|p| p.len() >= 3))
        .cloned()
        .collect();
    if sets.len() == 1 && offset == 0.0 && smooth <= 0.0 {
        return sets[0].clone();
    }
    if sets.is_empty() {
        return Vec::new();
    }
    let smooth = smooth.max(0.0);
    let close = |l: &Path2| {
        let mut l = simplify(l, 0.002);
        if l.len() > 1 && l.first() != l.last() {
            l.push(l[0]);
        }
        l
    };
    // Several: the largest of their distances is 0 along a seam where two touch (each one's
    // own edge), so their union is taken a hair (`seam`) out, over the seams, and its
    // distances measured again from that outline, `seam` more than the union's own. (A corner
    // of the material it rounds that little: a few microns.)
    let (field, seam) = if sets.len() == 1 {
        (
            DistanceField::padded(&sets[0], h, f64::INFINITY, offset.max(0.0) + h),
            0.0,
        )
    } else {
        let seam = 0.005;
        let joined: Vec<Path2> = DistanceField::union(&sets, h, seam + h)
            .loops(-seam)
            .iter()
            .map(close)
            .filter(|l| l.len() >= 4)
            .collect();
        (
            DistanceField::padded(&joined, h, f64::INFINITY, offset.max(0.0) + h),
            seam,
        )
    };
    // (a level of 0 exactly: a hair inside, so the loops are the outlines themselves)
    let level = smooth - offset + seam;
    let level = if level == 0.0 { 1e-9 } else { level };
    let inner: Vec<Path2> = field
        .loops(level)
        .iter()
        .map(close)
        .filter(|l| l.len() >= 4)
        .collect();
    if smooth <= 0.0 || inner.is_empty() {
        return inner;
    }
    let back = DistanceField::padded(&inner, h, f64::INFINITY, smooth + h);
    back.loops(-smooth)
        .iter()
        .map(close)
        .filter(|l| l.len() >= 4)
        .collect()
}

pub fn simplify(p: &[[f64; 2]], tol: f64) -> Vec<[f64; 2]> {
    fn rec(p: &[[f64; 2]], tol: f64, keep: &mut [bool], a: usize, b: usize) {
        if b <= a + 1 {
            return;
        }
        let (pa, pb) = (p[a], p[b]);
        let (dx, dy) = (pb[0] - pa[0], pb[1] - pa[1]);
        let len = (dx * dx + dy * dy).sqrt();
        let mut best = (0.0, a);
        for (k, q) in p.iter().enumerate().take(b).skip(a + 1) {
            let d = if len < 1e-12 {
                ((q[0] - pa[0]).powi(2) + (q[1] - pa[1]).powi(2)).sqrt()
            } else {
                ((q[0] - pa[0]) * dy - (q[1] - pa[1]) * dx).abs() / len
            };
            if d > best.0 {
                best = (d, k);
            }
        }
        if best.0 > tol {
            keep[best.1] = true;
            rec(p, tol, keep, a, best.1);
            rec(p, tol, keep, best.1, b);
        }
    }
    if p.len() < 4 {
        return p.to_vec();
    }
    let mut keep = vec![false; p.len()];
    let n = p.len() - 1;
    // split the loop at its first point and the point farthest from it
    let far = (1..n)
        .max_by(|&i, &j| {
            let d = |k: usize| (p[k][0] - p[0][0]).powi(2) + (p[k][1] - p[0][1]).powi(2);
            d(i).total_cmp(&d(j))
        })
        .unwrap_or(1);
    keep[0] = true;
    keep[far] = true;
    keep[n] = true;
    rec(p, tol, &mut keep, 0, far);
    rec(p, tol, &mut keep, far, n);
    p.iter()
        .zip(&keep)
        .filter(|(_, k)| **k)
        .map(|(q, _)| *q)
        .collect()
}

/// A loop traced at `level` from the outline (first point repeated at the end), kept that far
/// from it everywhere along it, `dist` the exact distance from the outline: points moved out to
/// `level` where they are nearer (the grid's straight-line crossings come short of it round a
/// convex corner), and points added where a straight move between two would pass nearer (the
/// chord of the arc round the corner). Where it bends (round a convex corner) its points stand
/// `margin` farther out, so smoothing within `margin` (its chords and blended corners, always on
/// the inner side of a bend) keeps it `level` away. (The toolpath survey, 2026-12-10: a 3.175
/// mm tool's wall lap 0.009 mm into a pocket's corner, 0.26 mm cells and 0.01 mm smoothing.)
/// Nothing changes along a straight wall.
pub fn keep_clear(
    lp: &[[f64; 2]],
    level: f64,
    margin: f64,
    dist: &dyn Fn([f64; 2]) -> f64,
) -> Vec<[f64; 2]> {
    const SLACK: f64 = 1e-6;
    // out along the distance's gradient until `level` (a few steps: it is 1 long)
    let out = |mut p: [f64; 2]| -> [f64; 2] {
        for _ in 0..8 {
            let d = dist(p);
            if d >= level - SLACK * 0.5 {
                break;
            }
            let e = 1e-5;
            let g = [
                dist([p[0] + e, p[1]]) - dist([p[0] - e, p[1]]),
                dist([p[0], p[1] + e]) - dist([p[0], p[1] - e]),
            ];
            let n = g[0].hypot(g[1]);
            if n < 1e-12 {
                break;
            }
            let s = level - d + 0.25 * SLACK;
            p = [p[0] + g[0] / n * s, p[1] + g[1] / n * s];
        }
        p
    };
    // the nearest point of the straight move a..b, sampled (and where)
    let low = |a: [f64; 2], b: [f64; 2]| -> (f64, [f64; 2]) {
        let len = (b[0] - a[0]).hypot(b[1] - a[1]);
        let n = ((len / 0.01).ceil() as usize).clamp(2, 4000);
        (1..n)
            .map(|k| {
                let t = k as f64 / n as f64;
                let q = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
                (dist(q), q)
            })
            .fold((f64::INFINITY, a), |m, v| if v.0 < m.0 { v } else { m })
    };
    fn split(
        a: [f64; 2],
        b: [f64; 2],
        level: f64,
        depth: u32,
        out: &dyn Fn([f64; 2]) -> [f64; 2],
        low: &dyn Fn([f64; 2], [f64; 2]) -> (f64, [f64; 2]),
        to: &mut Vec<[f64; 2]>,
    ) {
        let (d, q) = low(a, b);
        if d < level - SLACK && depth < 24 {
            let m = out(q);
            split(a, m, level, depth + 1, out, low, to);
            split(m, b, level, depth + 1, out, low, to);
        } else {
            to.push(b);
        }
    }
    if lp.len() < 2 {
        return lp.to_vec();
    }
    let closed = lp.first() == lp.last();
    let pts: Vec<[f64; 2]> = lp.iter().map(|&p| out(p)).collect();
    let mut to = vec![pts[0]];
    for w in pts.windows(2) {
        split(w[0], w[1], level, 0, &out, &low, &mut to);
    }
    if closed {
        *to.last_mut().expect("two at least") = to[0];
    }
    if margin <= 0.0 || to.len() < 4 {
        return to;
    }
    // the points where it bends, `margin` farther out (along the distance's gradient)
    let n = if closed { to.len() - 1 } else { to.len() };
    let bends: Vec<bool> = (0..n)
        .map(|k| {
            let (a, b) = match (k, closed) {
                (0, false) => return false,
                (k, false) if k == n - 1 => return false,
                (0, true) => (to[n - 1], to[1]),
                (k, _) => (to[k - 1], to[k + 1]),
            };
            let p = to[k];
            let (u, v) = ([p[0] - a[0], p[1] - a[1]], [b[0] - p[0], b[1] - p[1]]);
            let cross = u[0] * v[1] - u[1] * v[0];
            let lu = u[0].hypot(u[1]);
            let lv = v[0].hypot(v[1]);
            lu > 1e-9 && lv > 1e-9 && (cross / (lu * lv)).abs() > 1e-3
        })
        .collect();
    let far = |p: [f64; 2]| -> [f64; 2] {
        let mut p = p;
        for _ in 0..8 {
            let d = dist(p);
            if d >= level + margin - 1e-7 {
                break;
            }
            let e = 1e-5;
            let g = [
                dist([p[0] + e, p[1]]) - dist([p[0] - e, p[1]]),
                dist([p[0], p[1] + e]) - dist([p[0], p[1] - e]),
            ];
            let l = g[0].hypot(g[1]);
            if l < 1e-12 {
                break;
            }
            let s = level + margin - d;
            p = [p[0] + g[0] / l * s, p[1] + g[1] / l * s];
        }
        p
    };
    for (k, &b) in bends.iter().enumerate() {
        if b {
            to[k] = far(to[k]);
        }
    }
    if closed {
        to[n] = to[0];
    }
    to
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The uncapped field's distances (from each sample's candidate segments) are the
    /// distances to the whole outline, bit for bit: random outlines with holes, small and
    /// large, against the minimum over every segment.
    #[test]
    fn the_uncapped_field_is_exact() {
        let mut s = 0x2545f4914f6cdd1du64;
        let mut rnd = || {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            (s >> 11) as f64 / (1u64 << 53) as f64
        };
        for case in 0..12 {
            let size = [3.0, 20.0, 110.0][case % 3];
            let (cx, cy) = (size * rnd(), size * rnd());
            let mut paths = Vec::new();
            // a wobbly outline, and a few holes inside it
            let n = 8 + (rnd() * 200.0) as usize;
            paths.push(
                (0..n)
                    .map(|k| {
                        let a = std::f64::consts::TAU * k as f64 / n as f64;
                        let r = size * (0.35 + 0.1 * rnd());
                        [cx + r * a.cos(), cy + 0.7 * r * a.sin()]
                    })
                    .collect::<Vec<_>>(),
            );
            for _ in 0..(case % 4) {
                let (hx, hy, hr) = (
                    cx + size * 0.15 * (rnd() - 0.5),
                    cy + size * 0.1 * (rnd() - 0.5),
                    size * 0.04 * (0.2 + rnd()),
                );
                paths.push(
                    (0..24)
                        .rev()
                        .map(|k| {
                            let a = std::f64::consts::TAU * k as f64 / 24.0;
                            [hx + hr * a.cos(), hy + hr * a.sin()]
                        })
                        .collect(),
                );
            }
            let h = size / 400.0;
            let f = DistanceField::new(&paths, h, f64::INFINITY);
            let all = Region::new(&paths, f64::INFINITY);
            for j in 0..f.ny {
                for i in 0..f.nx {
                    let p = f.point(i, j);
                    let want = all.distance(p, f64::INFINITY);
                    let got = f.at(i, j).abs();
                    assert_eq!(
                        got.to_bits(),
                        want.to_bits(),
                        "case {case} at {p:?}: {got} vs {want}"
                    );
                }
            }
        }
    }

    /// Mar: facing the oval grip's picked top face took seconds. A face like it (106 x 84 mm,
    /// a wobbly outline of 200 points, two round holes) at the pockets' 0.05 mm: 3.6 million
    /// samples, each once measured against every segment (a billion). Built from the
    /// candidates it must be many times quicker than that (a ratio, the same on any machine;
    /// the slow way timed on every tenth row).
    #[test]
    fn the_uncapped_field_of_a_large_face_is_quick() {
        let (cx, cy) = (52.9, 42.0);
        let outline: Vec<[f64; 2]> = (0..200)
            .map(|k| {
                let a = std::f64::consts::TAU * k as f64 / 200.0;
                let w = 1.0 + 0.02 * (9.0 * a).sin();
                [cx + 50.9 * w * a.cos(), cy + 40.0 * w * a.sin()]
            })
            .collect();
        let hole = |hx: f64| -> Vec<[f64; 2]> {
            (0..32)
                .rev()
                .map(|k| {
                    let a = std::f64::consts::TAU * k as f64 / 32.0;
                    [hx + 3.8 * a.cos(), cy + 3.8 * a.sin()]
                })
                .collect()
        };
        let paths = vec![outline, hole(25.25), hole(80.6)];
        let t = std::time::Instant::now();
        let f = DistanceField::new(&paths, 0.05, f64::INFINITY);
        let quick = t.elapsed().as_secs_f64();
        let all = Region::new(&paths, f64::INFINITY);
        let t = std::time::Instant::now();
        let mut sum = 0.0;
        for j in (0..f.ny).step_by(10) {
            for i in 0..f.nx {
                sum += all.distance(f.point(i, j), f64::INFINITY);
            }
        }
        let slow = 10.0 * t.elapsed().as_secs_f64();
        assert!(sum > 0.0);
        assert!(
            slow > 5.0 * quick,
            "the field took {quick:.3} s, every segment {slow:.3} s"
        );
    }
}
