//! Fields on a triangle mesh (the toolpath survey's item 6): the shared geometry processing that
//! field-driven passes are built on. A triangle soup welded into an indexed mesh ([`FieldMesh`]),
//! its boundary loops, the cotan Laplacian and the lumped mass, the gradient of a field on each
//! face and the divergence of a face vector field at each vertex, a preconditioned conjugate
//! gradient solver with fixed values (no outside solver: it builds for WASM as it is), a harmonic
//! field between two sets of fixed vertices ([`FieldMesh::harmonic`]), geodesic distance by the
//! heat method ([`FieldMesh::heat_distance`], Crane, Weischedel & Wardetzky 2013) and level
//! curves that keep the face each piece lies on ([`FieldMesh::levels`]).
//!
//! Pure geometry: no tool, no machine. Used by rotary flowline's field passes
//! (`strategy/field_finish.rs`, survey item 5).

use std::collections::HashMap;

/// A welded triangle mesh: shared vertices, faces as vertex indices, each face's triangle in the
/// soup it came from.
#[derive(Debug, Clone)]
pub struct FieldMesh {
    pub v: Vec<[f64; 3]>,
    pub f: Vec<[usize; 3]>,
    /// The soup's triangle each face is.
    pub src: Vec<usize>,
}

/// A sparse symmetric matrix, a row per vertex: (column, value), sorted by column.
pub type Sparse = Vec<Vec<(usize, f64)>>;

/// A distance ordered as `f64::total_cmp` orders it (for a heap).
#[derive(Debug, Clone, Copy, PartialEq)]
struct Dist(f64);
impl Eq for Dist {}
impl PartialOrd for Dist {
    fn partial_cmp(&self, o: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Dist {
    fn cmp(&self, o: &Self) -> std::cmp::Ordering {
        self.0.total_cmp(&o.0)
    }
}

/// A point of a level curve and the face it lies on (its segment's on to the next point).
pub type LevelPt = ([f64; 3], usize);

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
fn norm(a: [f64; 3]) -> f64 {
    dot(a, a).sqrt()
}

/// The cotangent of the angle between `a` and `b`, kept within +-1000 (a sliver's).
fn cot(a: [f64; 3], b: [f64; 3]) -> f64 {
    let s = norm(cross(a, b));
    (dot(a, b) / s.max(1e-12)).clamp(-1e3, 1e3)
}

impl FieldMesh {
    /// The soup's triangles welded where their corners meet (within `1e-5` mm); triangles with
    /// two corners the same are left out.
    pub fn weld(tris: &[[[f64; 3]; 3]]) -> FieldMesh {
        let q = |p: [f64; 3]| p.map(|c| (c * 1e5).round() as i64);
        let mut at: HashMap<[i64; 3], usize> = HashMap::new();
        let (mut v, mut f, mut src) = (Vec::new(), Vec::new(), Vec::new());
        for (k, t) in tris.iter().enumerate() {
            let ids = t.map(|p| {
                *at.entry(q(p)).or_insert_with(|| {
                    v.push(p);
                    v.len() - 1
                })
            });
            if ids[0] != ids[1] && ids[1] != ids[2] && ids[0] != ids[2] {
                f.push(ids);
                src.push(k);
            }
        }
        FieldMesh { v, f, src }
    }

    /// Edges longer than `most` split in two at their middles, all at once round after round
    /// (each face's longest edge where it is longer; each face in two, three or four as one, two
    /// or three of its edges are, its neighbours' too: the same plane,
    /// the same winding, the same `src`), until none is or the mesh has `cap` faces: long thin
    /// triangles (a cylinder's strips) made fit for the fields.
    pub fn refine(&mut self, most: f64, cap: usize) {
        loop {
            // (each face's longest edge, where too long: a sliver's short edges left whole)
            let mut mid: HashMap<(usize, usize), usize> = HashMap::new();
            for t in &self.f {
                let (mut best, mut k) = (most, None);
                for e in 0..3 {
                    let (a, b) = (t[e], t[(e + 1) % 3]);
                    let l = norm(sub(self.v[a], self.v[b]));
                    if l > best {
                        (best, k) = (l, Some((a.min(b), a.max(b))));
                    }
                }
                if let Some(k) = k {
                    if let std::collections::hash_map::Entry::Vacant(e) = mid.entry(k) {
                        let (p, q) = (self.v[k.0], self.v[k.1]);
                        self.v.push([0, 1, 2].map(|d| 0.5 * (p[d] + q[d])));
                        e.insert(self.v.len() - 1);
                    }
                }
            }
            if mid.is_empty() || self.f.len() >= cap {
                return;
            }
            let (mut f, mut src) = (Vec::with_capacity(4 * self.f.len()), Vec::new());
            for (k, t) in self.f.iter().enumerate() {
                let m = |e: usize| {
                    let (a, b) = (t[e], t[(e + 1) % 3]);
                    mid.get(&(a.min(b), a.max(b))).copied()
                };
                let ms = [m(0), m(1), m(2)];
                let new: Vec<[usize; 3]> = match ms.iter().filter(|x| x.is_some()).count() {
                    0 => vec![*t],
                    1 => {
                        let e = (0..3).find(|&e| ms[e].is_some()).expect("one");
                        let mm = ms[e].expect("one");
                        let (x, y, o) = (t[e], t[(e + 1) % 3], t[(e + 2) % 3]);
                        vec![[x, mm, o], [mm, y, o]]
                    }
                    2 => {
                        let u = (0..3).find(|&e| ms[e].is_none()).expect("one");
                        let (a, b, c) = (t[u], t[(u + 1) % 3], t[(u + 2) % 3]);
                        let (m1, m2) =
                            (ms[(u + 1) % 3].expect("two"), ms[(u + 2) % 3].expect("two"));
                        // (the quad left cut by its shorter diagonal)
                        let d = |i: usize, j: usize| norm(sub(self.v[i], self.v[j]));
                        if d(b, m2) < d(a, m1) {
                            vec![[a, b, m2], [b, m1, m2], [m1, c, m2]]
                        } else {
                            vec![[a, b, m1], [a, m1, m2], [m1, c, m2]]
                        }
                    }
                    _ => {
                        let [m01, m12, m20] = ms.map(|x| x.expect("three"));
                        vec![
                            [t[0], m01, m20],
                            [m01, t[1], m12],
                            [m20, m12, t[2]],
                            [m01, m12, m20],
                        ]
                    }
                };
                for n in new {
                    f.push(n);
                    src.push(self.src[k]);
                }
            }
            self.f = f;
            self.src = src;
        }
    }

    /// Only the faces `keep` says, the vertices they use (renumbered).
    pub fn only(&self, keep: impl Fn(&[[f64; 3]; 3]) -> bool) -> FieldMesh {
        let mut at = vec![usize::MAX; self.v.len()];
        let mut out = FieldMesh {
            v: Vec::new(),
            f: Vec::new(),
            src: Vec::new(),
        };
        for (k, t) in self.f.iter().enumerate() {
            if !keep(&t.map(|i| self.v[i])) {
                continue;
            }
            let ids = t.map(|i| {
                if at[i] == usize::MAX {
                    out.v.push(self.v[i]);
                    at[i] = out.v.len() - 1;
                }
                at[i]
            });
            out.f.push(ids);
            out.src.push(self.src[k]);
        }
        out
    }

    /// The distance along the edges from `sources` (Dijkstra's): a little over the geodesic one,
    /// quick.
    pub fn edge_distance(&self, sources: &[usize]) -> Vec<f64> {
        let mut nb: Vec<Vec<(usize, f64)>> = vec![Vec::new(); self.v.len()];
        for t in &self.f {
            for e in 0..3 {
                let (a, b) = (t[e], t[(e + 1) % 3]);
                let l = norm(sub(self.v[a], self.v[b]));
                nb[a].push((b, l));
                nb[b].push((a, l));
            }
        }
        let mut d = vec![f64::INFINITY; self.v.len()];
        let mut heap = std::collections::BinaryHeap::new();
        for &s in sources {
            d[s] = 0.0;
            heap.push((std::cmp::Reverse(Dist(0.0)), s));
        }
        while let Some((std::cmp::Reverse(Dist(dist)), i)) = heap.pop() {
            if dist > d[i] {
                continue;
            }
            for &(j, l) in &nb[i] {
                if dist + l < d[j] {
                    d[j] = dist + l;
                    heap.push((std::cmp::Reverse(Dist(d[j])), j));
                }
            }
        }
        d
    }

    /// A face's unit normal (by its winding) and area.
    pub fn normal(&self, k: usize) -> ([f64; 3], f64) {
        let [i, j, l] = self.f[k];
        let n = cross(sub(self.v[j], self.v[i]), sub(self.v[l], self.v[i]));
        let a = norm(n);
        (n.map(|c| c / a.max(1e-300)), 0.5 * a)
    }

    /// The mean edge length.
    pub fn mean_edge(&self) -> f64 {
        let mut s = 0.0;
        for t in &self.f {
            for e in 0..3 {
                s += norm(sub(self.v[t[(e + 1) % 3]], self.v[t[e]]));
            }
        }
        s / (3 * self.f.len()).max(1) as f64
    }

    /// The boundary loops (edges with one face), each a closed list of vertices in the faces'
    /// winding; longest first. Where the boundary pinches (a vertex on two loops) a loop may be
    /// cut short: what is left of it starts a loop of its own.
    pub fn boundary_loops(&self) -> Vec<Vec<usize>> {
        let mut count: HashMap<(usize, usize), i32> = HashMap::new();
        for t in &self.f {
            for e in 0..3 {
                let (a, b) = (t[e], t[(e + 1) % 3]);
                *count.entry((a.min(b), a.max(b))).or_default() += 1;
            }
        }
        let mut next: HashMap<usize, Vec<usize>> = HashMap::new();
        for t in &self.f {
            for e in 0..3 {
                let (a, b) = (t[e], t[(e + 1) % 3]);
                if count[&(a.min(b), a.max(b))] == 1 {
                    next.entry(a).or_default().push(b);
                }
            }
        }
        let mut starts: Vec<usize> = next.keys().copied().collect();
        starts.sort_unstable();
        let mut loops = Vec::new();
        for s in starts {
            while next.get(&s).is_some_and(|n| !n.is_empty()) {
                let mut lp = vec![s];
                let mut cur = s;
                while let Some(n) = next.get_mut(&cur).and_then(|n| n.pop()) {
                    if n == s {
                        break;
                    }
                    lp.push(n);
                    cur = n;
                    if lp.len() > self.v.len() {
                        break;
                    }
                }
                loops.push(lp);
            }
        }
        let len = |l: &Vec<usize>| -> f64 {
            (0..l.len())
                .map(|k| norm(sub(self.v[l[(k + 1) % l.len()]], self.v[l[k]])))
                .sum()
        };
        loops.sort_by(|a, b| len(b).total_cmp(&len(a)));
        loops
    }

    /// The cotan Laplacian (positive semidefinite: `L[i][i]` the sum of the weights, `L[i][j]`
    /// minus the weight of edge ij, the weight half the sum of the cotangents opposite it) and the
    /// lumped mass (a third of the area of each face round a vertex).
    pub fn laplacian(&self) -> (Sparse, Vec<f64>) {
        let n = self.v.len();
        let mut rows: Vec<HashMap<usize, f64>> = vec![HashMap::new(); n];
        let mut mass = vec![0.0; n];
        for (k, t) in self.f.iter().enumerate() {
            let (_, area) = self.normal(k);
            if area < 1e-14 {
                continue;
            }
            for e in 0..3 {
                let (i, j, o) = (t[e], t[(e + 1) % 3], t[(e + 2) % 3]);
                let w = 0.5 * cot(sub(self.v[i], self.v[o]), sub(self.v[j], self.v[o]));
                *rows[i].entry(j).or_default() -= w;
                *rows[j].entry(i).or_default() -= w;
                *rows[i].entry(i).or_default() += w;
                *rows[j].entry(j).or_default() += w;
                mass[t[e]] += area / 3.0;
            }
        }
        let l = rows
            .into_iter()
            .map(|r| {
                let mut r: Vec<(usize, f64)> = r.into_iter().collect();
                r.sort_by_key(|e| e.0);
                r
            })
            .collect();
        (l, mass)
    }

    /// The gradient of the field `u` (a value a vertex) on each face.
    pub fn gradient(&self, u: &[f64]) -> Vec<[f64; 3]> {
        (0..self.f.len())
            .map(|k| {
                let (nrm, area) = self.normal(k);
                if area < 1e-14 {
                    return [0.0; 3];
                }
                let t = self.f[k];
                let mut g = [0.0; 3];
                for e in 0..3 {
                    // (the edge opposite corner e, in the winding)
                    let edge = sub(self.v[t[(e + 2) % 3]], self.v[t[(e + 1) % 3]]);
                    let c = cross(nrm, edge);
                    for d in 0..3 {
                        g[d] += u[t[e]] * c[d];
                    }
                }
                g.map(|c| c / (2.0 * area))
            })
            .collect()
    }

    /// The divergence at each vertex of `x` (a vector a face): half the sum over its faces of
    /// the cotangent-weighted flux through its two edges there.
    pub fn divergence(&self, x: &[[f64; 3]]) -> Vec<f64> {
        let mut d = vec![0.0; self.v.len()];
        for (k, t) in self.f.iter().enumerate() {
            for e in 0..3 {
                let (i, j, l) = (t[e], t[(e + 1) % 3], t[(e + 2) % 3]);
                let (e1, e2) = (sub(self.v[j], self.v[i]), sub(self.v[l], self.v[i]));
                // (the angle opposite e1 is at l, opposite e2 at j)
                let c1 = cot(sub(self.v[i], self.v[l]), sub(self.v[j], self.v[l]));
                let c2 = cot(sub(self.v[i], self.v[j]), sub(self.v[l], self.v[j]));
                d[i] += 0.5 * (c1 * dot(e1, x[k]) + c2 * dot(e2, x[k]));
            }
        }
        d
    }

    /// A field fixed at some vertices (`fixed`: the value, or None), harmonic elsewhere (the
    /// Laplacian's solution; free boundaries take no flow across).
    pub fn harmonic(&self, fixed: &[Option<f64>]) -> Vec<f64> {
        let (l, _) = self.laplacian();
        solve(&l, None, &vec![0.0; self.v.len()], fixed)
    }

    /// The geodesic distance from `sources` (vertices) by the heat method: heat let flow for a
    /// short time (the mean edge length squared), its gradient normalised, the distance whose
    /// gradient fits that best (0 at the sources).
    pub fn heat_distance(&self, sources: &[usize]) -> Vec<f64> {
        let n = self.v.len();
        let (l, mass) = self.laplacian();
        let h = self.mean_edge();
        let t = h * h;
        let mut delta = vec![0.0; n];
        for &s in sources {
            delta[s] = 1.0;
        }
        let free = vec![None; n];
        // (M + t L) u = delta
        let u = solve(&l, Some((&mass, t)), &delta, &free);
        let x: Vec<[f64; 3]> = self
            .gradient(&u)
            .into_iter()
            .map(|g| {
                let m = norm(g);
                if m < 1e-300 {
                    [0.0; 3]
                } else {
                    g.map(|c| -c / m)
                }
            })
            .collect();
        let div = self.divergence(&x);
        // (L is minus the Laplace operator: L phi = -div)
        let rhs: Vec<f64> = div.iter().map(|d| -d).collect();
        let mut fixed = vec![None; n];
        for &s in sources {
            fixed[s] = Some(0.0);
        }
        let phi = solve(&l, None, &rhs, &fixed);
        // (growing away from the sources)
        let mean = phi.iter().sum::<f64>() / n.max(1) as f64;
        if mean < 0.0 {
            phi.into_iter().map(|p| -p).collect()
        } else {
            phi
        }
    }

    /// The level curves of `u` at each of `values`: for each value its curves, each a polyline
    /// of points on the faces' edges and the face each piece lies on (a closed curve's last point
    /// its first).
    pub fn levels(&self, u: &[f64], values: &[f64]) -> Vec<Vec<Vec<LevelPt>>> {
        values.iter().map(|&c| self.level(u, c)).collect()
    }

    fn level(&self, u: &[f64], c: f64) -> Vec<Vec<LevelPt>> {
        // each face crossed: its segment between two edges (vertex pairs, the smaller first)
        type Key = (usize, usize);
        let key = |a: usize, b: usize| (a.min(b), a.max(b));
        let mut segs: Vec<(Key, Key, usize)> = Vec::new();
        // (a value exactly at a vertex taken as just above it)
        let val = |i: usize| if u[i] == c { c + 1e-12 } else { u[i] };
        for (k, t) in self.f.iter().enumerate() {
            let mut cut: Vec<Key> = Vec::new();
            for e in 0..3 {
                let (a, b) = (t[e], t[(e + 1) % 3]);
                if (val(a) - c) * (val(b) - c) < 0.0 {
                    cut.push(key(a, b));
                }
            }
            if cut.len() == 2 {
                segs.push((cut[0], cut[1], k));
            }
        }
        let point = |e: Key| {
            let (a, b) = e;
            let s = ((c - val(a)) / (val(b) - val(a))).clamp(0.0, 1.0);
            let (p, q) = (self.v[a], self.v[b]);
            [0, 1, 2].map(|d| p[d] + (q[d] - p[d]) * s)
        };
        let mut by_edge: HashMap<Key, Vec<usize>> = HashMap::new();
        for (s, (a, b, _)) in segs.iter().enumerate() {
            by_edge.entry(*a).or_default().push(s);
            by_edge.entry(*b).or_default().push(s);
        }
        let mut used = vec![false; segs.len()];
        let mut curves = Vec::new();
        // (open curves from their ends first, then the closed ones)
        let mut order: Vec<usize> = (0..segs.len())
            .filter(|&s| by_edge[&segs[s].0].len() == 1 || by_edge[&segs[s].1].len() == 1)
            .collect();
        order.extend(0..segs.len());
        for s0 in order {
            if used[s0] {
                continue;
            }
            // start from the edge with no other segment (an open curve's end), else either
            let (a, b, f) = segs[s0];
            let (start, mut at) = if by_edge[&b].len() == 1 {
                (b, a)
            } else {
                (a, b)
            };
            used[s0] = true;
            let mut pts: Vec<LevelPt> = vec![(point(start), f), (point(at), f)];
            while let Some(&s) = by_edge[&at].iter().find(|&&s| !used[s]) {
                used[s] = true;
                let (p, q, f) = segs[s];
                let next = if p == at { q } else { p };
                // (the previous point's piece is on this face up to here)
                let n = pts.len();
                pts[n - 1].1 = f;
                pts.push((point(next), f));
                at = next;
            }
            curves.push(pts);
        }
        curves
    }
}

/// `x` from `a x = b` (`a` the matrix `l`, or with `mass` `(m, t)`: `diag(m) + t l`), `x` fixed
/// where `fixed` says: Jacobi-preconditioned conjugate gradients over the free values, to a
/// relative residual of 1e-8 (at most 4 times as many steps as values).
pub fn solve(
    l: &Sparse,
    mass: Option<(&[f64], f64)>,
    b: &[f64],
    fixed: &[Option<f64>],
) -> Vec<f64> {
    let n = b.len();
    let mul = |x: &[f64], y: &mut [f64]| {
        for (i, row) in l.iter().enumerate() {
            let mut s = 0.0;
            for &(j, w) in row {
                s += w * x[j];
            }
            y[i] = match mass {
                Some((m, t)) => m[i] * x[i] + t * s,
                None => s,
            };
        }
    };
    let diag: Vec<f64> = (0..n)
        .map(|i| {
            let d = l[i].iter().find(|e| e.0 == i).map_or(0.0, |e| e.1);
            let d = match mass {
                Some((m, t)) => m[i] + t * d,
                None => d,
            };
            if d.abs() > 1e-300 {
                d
            } else {
                1.0
            }
        })
        .collect();
    let mut x: Vec<f64> = fixed.iter().map(|f| f.unwrap_or(0.0)).collect();
    let free = |i: usize| fixed[i].is_none();
    let mut ax = vec![0.0; n];
    mul(&x, &mut ax);
    let mut r: Vec<f64> = (0..n)
        .map(|i| if free(i) { b[i] - ax[i] } else { 0.0 })
        .collect();
    let bn = (0..n)
        .filter(|&i| free(i))
        .map(|i| b[i] * b[i])
        .sum::<f64>()
        .sqrt()
        .max(r.iter().map(|v| v * v).sum::<f64>().sqrt())
        .max(1e-300);
    let mut z: Vec<f64> = (0..n).map(|i| r[i] / diag[i]).collect();
    let mut p = z.clone();
    let mut rz: f64 = (0..n).map(|i| r[i] * z[i]).sum();
    let mut ap = vec![0.0; n];
    for _ in 0..(4 * n).max(10) {
        if r.iter().map(|v| v * v).sum::<f64>().sqrt() <= 1e-8 * bn {
            break;
        }
        mul(&p, &mut ap);
        for (i, v) in ap.iter_mut().enumerate() {
            if !free(i) {
                *v = 0.0;
            }
        }
        let pap: f64 = (0..n).map(|i| p[i] * ap[i]).sum();
        if pap.abs() < 1e-300 {
            break;
        }
        let alpha = rz / pap;
        for i in 0..n {
            x[i] += alpha * p[i];
            r[i] -= alpha * ap[i];
        }
        for i in 0..n {
            z[i] = r[i] / diag[i];
        }
        let rz2: f64 = (0..n).map(|i| r[i] * z[i]).sum();
        let beta = rz2 / rz;
        rz = rz2;
        for i in 0..n {
            p[i] = z[i] + beta * p[i];
        }
    }
    x
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A flat grid `w` by `h` mm, `n` by `m` squares each cut in two, in the XY plane facing +Z.
    fn grid(w: f64, h: f64, n: usize, m: usize) -> Vec<[[f64; 3]; 3]> {
        let p = |i: usize, j: usize| [w * i as f64 / n as f64, h * j as f64 / m as f64, 0.0];
        let mut t = Vec::new();
        for i in 0..n {
            for j in 0..m {
                t.push([p(i, j), p(i + 1, j), p(i + 1, j + 1)]);
                t.push([p(i, j), p(i + 1, j + 1), p(i, j + 1)]);
            }
        }
        t
    }

    #[test]
    fn refining_splits_long_edges_and_keeps_the_boundary() {
        let mut fm = FieldMesh::weld(&grid(20.0, 1.0, 1, 1));
        fm.refine(0.5, 100_000);
        let mut longest = 0.0f64;
        for t in &fm.f {
            for e in 0..3 {
                longest = longest.max(norm(sub(fm.v[t[e]], fm.v[t[(e + 1) % 3]])));
            }
        }
        assert!(longest <= 0.5 + 1e-9, "{longest}");
        let area: f64 = (0..fm.f.len()).map(|k| fm.normal(k).1).sum();
        assert!((area - 20.0).abs() < 1e-9);
        assert_eq!(fm.boundary_loops().len(), 1);
    }

    #[test]
    fn welds_and_finds_the_boundary() {
        let fm = FieldMesh::weld(&grid(4.0, 2.0, 4, 2));
        assert_eq!(fm.v.len(), 15);
        assert_eq!(fm.f.len(), 16);
        let loops = fm.boundary_loops();
        assert_eq!(loops.len(), 1);
        assert_eq!(loops[0].len(), 12);
    }

    #[test]
    fn a_harmonic_field_between_two_sides_is_linear_on_a_flat() {
        let fm = FieldMesh::weld(&grid(10.0, 4.0, 10, 4));
        let fixed: Vec<Option<f64>> =
            fm.v.iter()
                .map(|p| {
                    if p[0] < 1e-9 {
                        Some(0.0)
                    } else if p[0] > 10.0 - 1e-9 {
                        Some(1.0)
                    } else {
                        None
                    }
                })
                .collect();
        let u = fm.harmonic(&fixed);
        for (p, v) in fm.v.iter().zip(&u) {
            assert!((v - p[0] / 10.0).abs() < 1e-6, "{p:?} {v}");
        }
        // its levels: straight across, at the X the value says, on the faces they cross
        let lv = fm.levels(&u, &[0.25, 0.55]);
        for (c, curves) in [0.25, 0.55].iter().zip(&lv) {
            assert_eq!(curves.len(), 1);
            let curve = &curves[0];
            let ys = [curve[0].0[1], curve[curve.len() - 1].0[1]];
            assert!((ys[0] - ys[1]).abs() > 4.0 - 1e-9, "{curve:?}");
            for (p, f) in curve {
                assert!((p[0] - 10.0 * c).abs() < 1e-6);
                let t = fm.f[*f];
                let xs = t.map(|i| fm.v[i][0]);
                assert!(xs.iter().cloned().fold(f64::INFINITY, f64::min) <= p[0] + 1e-9);
                assert!(xs.iter().cloned().fold(f64::NEG_INFINITY, f64::max) >= p[0] - 1e-9);
            }
        }
    }

    #[test]
    fn the_heat_distance_on_a_flat_is_near_the_true_one() {
        let fm = FieldMesh::weld(&grid(10.0, 10.0, 20, 20));
        let s: Vec<usize> = (0..fm.v.len()).filter(|&i| fm.v[i][0] < 1e-9).collect();
        let d = fm.heat_distance(&s);
        let mut worst = 0.0f64;
        for (p, v) in fm.v.iter().zip(&d) {
            worst = worst.max((v - p[0]).abs());
        }
        assert!(worst < 0.25, "{worst}");
    }

    #[test]
    fn the_gradient_of_a_linear_field_is_its_slope() {
        let fm = FieldMesh::weld(&grid(3.0, 3.0, 3, 3));
        let u: Vec<f64> = fm.v.iter().map(|p| 2.0 * p[0] - p[1]).collect();
        for g in fm.gradient(&u) {
            assert!((g[0] - 2.0).abs() < 1e-9 && (g[1] + 1.0).abs() < 1e-9 && g[2].abs() < 1e-9);
        }
    }
}
