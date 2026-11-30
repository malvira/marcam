//! The exact stock ([`crate::exact`]) as triangles, for the view while it moves: dual contoured on a
//! grid from the pieces' own sweeps, in chunks that stand alone. Which grid points are stock, where
//! the grid's lines cross its surface and the normal there are the scene's own (a turning piece by
//! its poses: within [`crate::exact::TOL`]); a cell's vertex fits those planes, so an edge is kept.
//! What is thinner than the grid (a foil left between two passes) is looked for along the grid's lines
//! in the air: both its sides there, as two surfaces. (A thread thinner than the grid both ways may
//! be missed: the view at rest is the exact one.)

use crate::dexel::ToolSolid;
use crate::exact::{exit_from, sd_tool, Piece, Scene, Solid, COLOUR_DEPTH};

/// The cells a chunk is worked out over, along each axis; it owns one less (its first layer is the
/// chunk before's last, for the quads between).
pub(crate) const N: usize = 32;
const OWN: usize = N - 1;

/// A chunk's triangles: positions, normals (3 each), each vertex's operation, and indices.
#[derive(Default, Debug, Clone)]
pub struct Chunk {
    pub pos: Vec<f32>,
    pub nrm: Vec<f32>,
    pub op: Vec<u16>,
    pub idx: Vec<u32>,
}

/// The mesh of a scene cut up to a segment, on a grid `h` apart.
pub struct Mesher<'a> {
    pub(crate) sc: &'a Scene,
    pub(crate) cut: u32,
    h: f64,
    pub(crate) lo: [f64; 3],
    /// A chunk with a foil in it on a grid twice as fine.
    pub foils: bool,
    /// Chunks along each axis.
    pub n: [usize; 3],
}

pub(crate) type Cross = ([f64; 3], [f64; 3], u16);

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Whether `x` is in the piece, and the pose it is held at: as [`crate::exact::holds`], the poses
/// looked at answering at once where one of them holds it, the rest of the work only where one is
/// near enough.
fn inside(pc: &Piece, t: &Solid, x: [f64; 3], eps: f64) -> Option<f64> {
    if let Some(tr) = pc.turn {
        let d = |f: f64| {
            let (tip, a) = tr.at(f);
            sd_tool(t, tip, a, pc.len, x)
        };
        let m = d(0.5);
        if m <= -eps {
            return Some(0.5);
        }
        if m > 0.5 * tr.speed + eps {
            return None;
        }
        let n = tr.samples.max(2) as usize;
        let reach = 0.5 * tr.speed / (n - 1) as f64 + eps;
        // (a pose is no nearer than the last one less what lies between them: skipped)
        let step = tr.speed / (n - 1) as f64;
        let mut least = f64::INFINITY;
        let mut k = 0;
        while k < n {
            let f = k as f64 / (n - 1) as f64;
            let v = d(f);
            if v <= -eps {
                return Some(f);
            }
            least = least.min(v);
            k += (((v - reach) / step).floor().max(1.0)) as usize;
        }
        // (between two poses the tool is no more than TOL, half a micron, past both: not looked for)
        let _ = least;
        return None;
    }
    crate::exact::holds(pc, t, x, eps)
}

/// Where the ray `o + t d` leaves a turning piece's poses from `t` in them (the poses' tools each
/// in closed form, joined where they overlap).
pub(crate) fn leave(
    pc: &Piece,
    t: &Solid,
    o: [f64; 3],
    d: [f64; 3],
    from: f64,
) -> Option<(f64, [f64; 3])> {
    let tr = pc.turn?;
    let n = tr.samples.max(2) as usize;
    let ts = ToolSolid {
        radius: t.radius,
        ball: t.ball,
        height: pc.len,
        cone: t.cone,
        tip: t.tip,
    };
    let mut best = from;
    let mut at = None;
    for pass in 0..2 {
        let was = best;
        for q in 0..n {
            let k = if pass == 0 { q } else { n - 1 - q };
            let (tip, a) = tr.at(k as f64 / (n - 1) as f64);
            if let Some((x, y)) = ts.along(tip, a, o, d) {
                if x <= best + 1e-9 && y > best {
                    best = y;
                    at = Some((tip, a));
                }
            }
        }
        if best == was {
            break;
        }
    }
    let (tip, a) = at?;
    let q = [0, 1, 2].map(|k| o[k] + d[k] * best);
    Some((best, ts.normal_at(tip, a, q)))
}

/// How near a piece comes to `x`, at most: no nearer than this (its surface; below 0: how deep at
/// least one of its poses holds `x`).
fn nearness(pc: &Piece, t: &Solid, x: [f64; 3]) -> (f64, f64, f64) {
    let (mut best, mut pose, n) = (f64::INFINITY, 0.0, 4);
    for k in 0..n {
        let f = (k as f64 + 0.5) / n as f64;
        let (tip, a) = match pc.turn {
            Some(tr) => tr.at(f),
            None => ([0, 1, 2].map(|c| pc.p[c] + f * pc.v[c]), pc.a),
        };
        let d = sd_tool(t, tip, a, pc.len, x);
        if d < best {
            (best, pose) = (d, f);
        }
    }
    let travel = pc.turn.map_or_else(|| dot(pc.v, pc.v).sqrt(), |t| t.speed);
    (best, best - 0.5 * travel / n as f64, pose)
}

impl<'a> Mesher<'a> {
    /// `cut`: the segments before it (the scene's base aside: as [`Scene::cast`]'s).
    pub fn new(sc: &'a Scene, cut: u32, h: f64) -> Mesher<'a> {
        // (off the round numbers faces lie on: no grid point on one)
        let lo = sc.shape.lo.map(|v| v - 1.37 * h);
        let n = [0, 1, 2].map(|k| {
            (((sc.shape.hi[k] + 1.37 * h - lo[k]) / (h * OWN as f64)).ceil() as usize).max(1)
        });
        Mesher {
            sc,
            cut,
            h,
            lo,
            foils: true,
            n,
        }
    }

    pub fn chunks(&self) -> usize {
        self.n[0] * self.n[1] * self.n[2]
    }

    /// The pieces (before the cutoff) with a box that meets `lo`..`hi`.
    pub(crate) fn near(&self, lo: [f64; 3], hi: [f64; 3]) -> Vec<u32> {
        let mut out = Vec::new();
        let sc = self.sc;
        if sc.pieces.is_empty() {
            return out;
        }
        let mut stack = vec![0usize];
        while let Some(ni) = stack.pop() {
            let nd = &sc.nodes[ni];
            if nd.min_seg >= self.cut
                || (0..3).any(|k| (nd.hi[k] as f64) < lo[k] || (nd.lo[k] as f64) > hi[k])
            {
                continue;
            }
            if nd.count == 0 {
                stack.push(nd.first as usize);
                stack.push(nd.first as usize + 1);
            } else {
                for k in nd.first..nd.first + nd.count {
                    let i = sc.prims[k as usize];
                    if sc.pieces[i as usize].seg < self.cut {
                        out.push(i);
                    }
                }
            }
        }
        out.sort_unstable();
        out.dedup();
        out
    }

    /// Where a chunk's grid begins.
    pub(crate) fn origin(&self, c: usize) -> [f64; 3] {
        let g = [
            c / (self.n[1] * self.n[2]),
            (c / self.n[2]) % self.n[1],
            c % self.n[2],
        ];
        [0, 1, 2].map(|k| self.lo[k] + (g[k] * OWN) as f64 * self.h - self.h)
    }

    /// The pieces before segment `cut` with a box that holds `x` (one twice, it may be), until `f` says
    /// no more.
    pub(crate) fn at_point(&self, x: [f64; 3], cut: u32, f: &mut dyn FnMut(u32) -> bool) {
        let sc = self.sc;
        if sc.pieces.is_empty() {
            return;
        }
        let mut stack = [0u32; 96];
        let mut n = 1;
        while n > 0 {
            n -= 1;
            let nd = &sc.nodes[stack[n] as usize];
            if nd.min_seg >= cut || (0..3).any(|k| x[k] < nd.lo[k] as f64 || x[k] > nd.hi[k] as f64)
            {
                continue;
            }
            if nd.count == 0 {
                stack[n] = nd.first;
                stack[n + 1] = nd.first + 1;
                n += 2;
            } else {
                for k in nd.first..nd.first + nd.count {
                    let i = sc.prims[k as usize];
                    if sc.pieces[i as usize].seg < cut && !f(i) {
                        return;
                    }
                }
            }
        }
    }

    /// A point in a piece's own coordinates.
    pub(crate) fn loc(&self, pc: &Piece, x: [f64; 3]) -> [f64; 3] {
        if pc.frame == 0 {
            x
        } else {
            self.sc.frames[pc.frame as usize].back(x)
        }
    }

    fn inside(&self, i: u32, x: [f64; 3], eps: f64) -> Option<f64> {
        let pc = &self.sc.pieces[i as usize];
        inside(pc, &self.sc.tools[pc.tool as usize], self.loc(pc, x), eps)
    }

    /// Where, on from `m` (in a foil whose normal is `n`) along its plane towards `to`, it ends (None:
    /// not short of there).
    pub(crate) fn rim(
        &self,
        m: [f64; 3],
        n: [f64; 3],
        to: [f64; 3],
        cut: &dyn Fn([f64; 3]) -> bool,
    ) -> Option<[f64; 3]> {
        let w = sub(to, m);
        let along = dot(w, n);
        let w = [0, 1, 2].map(|k| w[k] - along * n[k]);
        let at = |f: f64| [0, 1, 2].map(|k| m[k] + w[k] * f);
        let solid = |p: [f64; 3]| self.sc.shape.holds(p) && !cut(p);
        if !solid(m) || solid(at(1.0)) {
            return None;
        }
        let (mut a, mut z) = (0.0, 1.0);
        for _ in 0..9 {
            let f = 0.5 * (a + z);
            if solid(at(f)) {
                a = f;
            } else {
                z = f;
            }
        }
        Some(at(a))
    }

    /// Whether the piece's tool at that one pose (a straight one's whole sweep) holds `x`.
    fn posed(&self, (i, f): (u32, f64), x: [f64; 3]) -> bool {
        if i == u32::MAX {
            return false;
        }
        let pc = &self.sc.pieces[i as usize];
        let t = &self.sc.tools[pc.tool as usize];
        let x = self.loc(pc, x);
        match pc.turn {
            Some(tr) => {
                let (tip, a) = tr.at(f);
                sd_tool(t, tip, a, pc.len, x) <= 0.0
            }
            None => inside(pc, t, x, 0.0).is_some(),
        }
    }

    /// The chunk's triangles (None: the stock's surface does not pass through it).
    pub fn chunk(&self, c: usize) -> Option<Chunk> {
        match self.chunk_on(c, 1, self.foils) {
            // (a foil in it: its grid twice as fine, its rim where it is)
            Err(()) => self.chunk_on(c, 2, false).unwrap_or(None),
            Ok(c) => c,
        }
    }

    /// [`Mesher::chunk`] on a grid `fine` times as fine (Err: there is a
    /// foil, and `foils` are to be on a finer one).
    fn chunk_on(&self, c: usize, fine: usize, foils: bool) -> Result<Option<Chunk>, ()> {
        // (its own cells, and a layer of the grid before them: on a finer grid its quads reach into
        // the chunk before's, which end half a cell short)
        let n_cells = N * fine;
        let cell = self.h / fine as f64;
        let sc = self.sc;
        let eps = 1e-9;
        let o = self.origin(c);
        let at = |q: [usize; 3]| [0, 1, 2].map(|k| o[k] + q[k] as f64 * cell);
        let m = n_cells + 1;
        let ix = |q: [usize; 3]| (q[0] * m + q[1]) * m + q[2];
        let list = self.near(
            at([0; 3]).map(|v| v - 0.01),
            at([n_cells; 3]).map(|v| v + 0.01),
        );
        let (mut solid, mut asked) = (vec![false; m * m * m], vec![false; m * m * m]);
        let mut any = [false; 2];
        // (the piece, and its pose, that holds an air point)
        let mut holder = vec![(u32::MAX, 0.0f64); m * m * m];
        // (by halves: the pieces that come near one; a half inside one piece's pose is air. Each
        // least half's list kept for its crossings)
        let b = n_cells / 4;
        let mut lists: Vec<Option<std::rc::Rc<Vec<u32>>>> = vec![None; b * b * b];
        let mut stack = vec![([0usize; 3], n_cells, std::rc::Rc::new(list))];
        while let Some((g0, size, list)) = stack.pop() {
            let half = 0.5 * size as f64 * cell;
            let c = at(g0).map(|v| v + half);
            let rad = 3f64.sqrt() * half + 0.005;
            let mut here: Vec<u32> = Vec::with_capacity(list.len());
            let mut air = None;
            for &i in list.iter() {
                let pc = &sc.pieces[i as usize];
                let (d, least, pose) = nearness(pc, &sc.tools[pc.tool as usize], self.loc(pc, c));
                if d <= -rad {
                    air = Some((i, pose));
                    break;
                }
                if least <= rad {
                    here.push(i);
                }
            }
            if air.is_none() && size > 4 && !here.is_empty() {
                let s2 = size / 2;
                let here = std::rc::Rc::new(here);
                for k in 0..8 {
                    let q = [0, 1, 2].map(|a| g0[a] + s2 * (k >> (2 - a) & 1));
                    stack.push((q, s2, here.clone()));
                }
                continue;
            }
            for x in g0[0]..=g0[0] + size {
                for y in g0[1]..=g0[1] + size {
                    for z in g0[2]..=g0[2] + size {
                        let k = ix([x, y, z]);
                        if asked[k] {
                            continue;
                        }
                        asked[k] = true;
                        let p = at([x, y, z]);
                        let mut s = air.is_none() && sc.shape.holds(p);
                        if let Some(a) = air {
                            holder[k] = a;
                        }
                        if s {
                            let by = here
                                .iter()
                                .enumerate()
                                .find_map(|(q, &i)| Some((q, i, self.inside(i, p, eps)?)));
                            if let Some((q, i, f)) = by {
                                s = false;
                                holder[k] = (i, f);
                                here[..=q].rotate_right(1);
                            }
                        }
                        solid[k] = s;
                        any[s as usize] = true;
                    }
                }
            }
            let here = std::rc::Rc::new(here);
            for x in g0[0] / 4..(g0[0] + size) / 4 {
                for y in g0[1] / 4..(g0[1] + size) / 4 {
                    for z in g0[2] / 4..(g0[2] + size) / 4 {
                        lists[(x * b + y) * b + z] = Some(here.clone());
                    }
                }
            }
        }
        if !any[0] {
            return Ok(None);
        }
        // the crossings: from the air end to the stock
        let mut cross: Vec<Cross> = Vec::new();
        let mut of = vec![u32::MAX; 3 * m * m * m];
        let none = std::rc::Rc::new(Vec::new());
        // (an edge through a foil: its other side)
        let mut foil: std::collections::HashMap<usize, u32> = std::collections::HashMap::new();
        for x in 0..m {
            for y in 0..m {
                for z in 0..m {
                    let q = [x, y, z];
                    for ax in 0..3 {
                        let mut e = q;
                        e[ax] += 1;
                        if e[ax] >= m {
                            continue;
                        }
                        let (kq, ke) = (ix(q), ix(e));
                        if solid[kq] && solid[ke] {
                            continue;
                        }
                        // (the list of a least half the edge is in)
                        let lk = q.map(|v| (v / 4).min(b - 1));
                        let l = lists[(lk[0] * b + lk[1]) * b + lk[2]]
                            .as_ref()
                            .unwrap_or(&none);
                        if !solid[kq] && !solid[ke] {
                            // air at both ends: one pose's tool (convex) holds both: air between;
                            // else a foil may stand there
                            let (pq, pe) = (at(q), at(e));
                            if (holder[kq].0 == u32::MAX && holder[ke].0 == u32::MAX)
                                || self.posed(holder[kq], pe)
                                || self.posed(holder[ke], pq)
                            {
                                continue;
                            }
                            let one = self.crossing(pq, pe, l);
                            let d = |p: [f64; 3]| {
                                let w = sub(one.0, p);
                                dot(w, w).sqrt()
                            };
                            if d(pe) < 1e-7 {
                                continue;
                            }
                            let two = self.crossing(pe, pq, l);
                            let v = sub(two.0, one.0);
                            if v[ax] <= 1e-6 {
                                continue;
                            }
                            of[3 * kq + ax] = cross.len() as u32;
                            cross.push(one);
                            foil.insert(3 * kq + ax, cross.len() as u32);
                            cross.push(two);
                            continue;
                        }
                        let (a, s) = if solid[kq] { (e, q) } else { (q, e) };
                        of[3 * ix(q) + ax] = cross.len() as u32;
                        cross.push(self.crossing(at(a), at(s), l));
                    }
                }
            }
        }
        if cross.is_empty() {
            return Ok(None);
        }
        if foils && !foil.is_empty() {
            return Err(());
        }
        let out = emit(
            n_cells,
            cell,
            o,
            &solid,
            &of,
            &cross,
            &foil,
            &|c, m, n, to| {
                let lk = c.map(|v| (v / 4).min(b - 1));
                let l = lists[(lk[0] * b + lk[1]) * b + lk[2]]
                    .as_ref()
                    .unwrap_or(&none);
                self.rim(m, n, to, &|p| {
                    l.iter().any(|&i| self.inside(i, p, 1e-9).is_some())
                })
            },
        );
        Ok((!out.idx.is_empty()).then_some(out))
    }

    /// From the air at `pa` towards the stock at `pb`: where it begins, its normal, the operation
    /// that colours it (the first to have cut within [`COLOUR_DEPTH`] of it).
    fn crossing(&self, pa: [f64; 3], pb: [f64; 3], cand: &[u32]) -> Cross {
        let sc = self.sc;
        let d = sub(pb, pa);
        let l = dot(d, d).sqrt();
        let d = d.map(|v| v / l);
        let mut t = 0.0;
        let mut n = d.map(|v| -v);
        let (mut op, mut seg) = (0, None);
        if !sc.shape.holds(pa) {
            if let Some((t0, _, n0)) = sc.shape.span(pa, d) {
                t = t0.clamp(0.0, l);
                n = n0;
            }
        }
        for _ in 0..200 {
            let x = [0, 1, 2].map(|k| pa[k] + d[k] * t);
            let mut best = t + 1e-9;
            let mut found = None;
            for &i in cand {
                let pc = &sc.pieces[i as usize];
                let tool = &sc.tools[pc.tool as usize];
                if let Some(f) = self.inside(i, x, 1e-9) {
                    let (lo, ld) = if pc.frame == 0 {
                        (pa, d)
                    } else {
                        let g = &sc.frames[pc.frame as usize];
                        (g.back(pa), g.back_dir(d))
                    };
                    let left = match pc.turn {
                        Some(_) => leave(pc, tool, lo, ld, t),
                        None => exit_from(pc, tool, lo, ld, f),
                    };
                    if let Some((e, nn)) = left {
                        if e > best {
                            best = e;
                            let nn = if pc.frame == 0 {
                                nn
                            } else {
                                sc.frames[pc.frame as usize].dir(nn)
                            };
                            found = Some((nn, i));
                        }
                        if best >= l {
                            break;
                        }
                    }
                }
            }
            match found {
                None => break,
                Some((nn, i)) => {
                    t = best;
                    n = nn.map(|v| -v);
                    op = sc.pieces[i as usize].op;
                    seg = Some(sc.pieces[i as usize].seg);
                }
            }
            if t >= l {
                t = l;
                break;
            }
        }
        let p = [0, 1, 2].map(|k| pa[k] + d[k] * t);
        if let Some(mut first) = seg {
            let x = [0, 1, 2].map(|k| p[k] + n[k] * COLOUR_DEPTH);
            for &i in cand {
                let pc = &sc.pieces[i as usize];
                if pc.seg < first && self.inside(i, x, 1e-9).is_some() {
                    first = pc.seg;
                    op = pc.op;
                }
            }
        }
        (p, n, op)
    }
}

/// The triangles of a chunk's grid (`n_cells` a side, `cell` apart, from `o`): its crossings `cross`,
/// by the edge each is on (`of`; a foil's other side in `foil`). `rim`: where a foil in a cell, on from
/// a point in it, ends short of another ([`Mesher::rim`]).
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(crate) fn emit(
    n_cells: usize,
    cell: f64,
    o: [f64; 3],
    solid: &[bool],
    of: &[u32],
    cross: &[Cross],
    foil: &std::collections::HashMap<usize, u32>,
    rim: &dyn Fn([usize; 3], [f64; 3], [f64; 3], [f64; 3]) -> Option<[f64; 3]>,
) -> Chunk {
    let m = n_cells + 1;
    let at = |q: [usize; 3]| [0, 1, 2].map(|k| o[k] + q[k] as f64 * cell);
    let ix = |q: [usize; 3]| (q[0] * m + q[1]) * m + q[2];
    // the cells' vertices: one for each of its surfaces (normals within 30 degrees), all where
    // its planes meet
    let mut out = Chunk::default();
    // (a cell's vertices: the first, and how many; their crossings' normals' sums)
    let mut cells = vec![(u32::MAX, 0u8); n_cells * n_cells * n_cells];
    let mut sums: Vec<[f64; 3]> = Vec::new();
    let cx = |q: [usize; 3]| (q[0] * n_cells + q[1]) * n_cells + q[2];
    let unit = |v: [f64; 3]| {
        let l = dot(v, v).sqrt().max(1e-12);
        v.map(|c| c / l)
    };
    let alike = 30f64.to_radians().cos();
    for x in 0..n_cells {
        for y in 0..n_cells {
            for z in 0..n_cells {
                let mut pts: Vec<Cross> = Vec::new();
                let mut thin = false;
                // (a foil's middle, where the grid's lines go through it: along which axis, and
                // which of the cell's four lines along it)
                let mut mids: Vec<(usize, usize, [f64; 3])> = Vec::new();
                for ax in 0..3usize {
                    for c in 0..4 {
                        let mut q = [x, y, z];
                        q[(ax + 1) % 3] += c & 1;
                        q[(ax + 2) % 3] += c >> 1;
                        let i = of[3 * ix(q) + ax];
                        if i != u32::MAX {
                            pts.push(cross[i as usize]);
                            if let Some(&j) = foil.get(&(3 * ix(q) + ax)) {
                                pts.push(cross[j as usize]);
                                thin = true;
                                let (a, b) = (cross[i as usize].0, cross[j as usize].0);
                                mids.push((ax, c, [0, 1, 2].map(|k| 0.5 * (a[k] + b[k]))));
                            }
                        }
                    }
                }
                if pts.is_empty() {
                    continue;
                }
                let v = vertex(&pts, at([x, y, z]), cell).map(|q| q as f32);
                let first = sums.len() as u32;
                let mut groups: Vec<Vec<Cross>> = Vec::new();
                for pt in &pts {
                    let (_, n, op) = pt;
                    match sums[first as usize..]
                        .iter()
                        .position(|s| dot(unit(*s), *n) > alike)
                    {
                        Some(k) => {
                            for (a, b) in sums[first as usize + k].iter_mut().zip(n) {
                                *a += b;
                            }
                            groups[k].push(*pt);
                        }
                        None => {
                            sums.push(*n);
                            groups.push(vec![*pt]);
                            out.pos.extend(v);
                            out.op.push(*op);
                        }
                    }
                }
                // (a foil's sides, each by its own planes: they meet nowhere near)
                let across = thin
                    && (first as usize..sums.len()).any(|i| {
                        (first as usize..i).any(|j| dot(unit(sums[i]), unit(sums[j])) < -0.5)
                    });
                if across {
                    // (its rim: between a line through it and one beside that misses it, where
                    // it ends; the cell's vertices there)
                    let n = unit(sums[first as usize]);
                    let count = |a: usize| mids.iter().filter(|m| m.0 == a).count();
                    let ax = (0..3).max_by_key(|&a| count(a)).unwrap_or(0);
                    let (u, w) = ((ax + 1) % 3, (ax + 2) % 3);
                    let mut rims: Vec<[f64; 3]> = Vec::new();
                    for &(a, c, m) in mids.iter().filter(|m| m.0 == ax) {
                        let _ = a;
                        for (bit, side) in [(1usize, u), (2, w)] {
                            let o = c ^ bit;
                            if mids.iter().any(|q| q.0 == ax && q.1 == o) {
                                continue;
                            }
                            let mut q = [x, y, z];
                            q[u] += o & 1;
                            q[w] += o >> 1;
                            let mut e = q;
                            e[ax] += 1;
                            // (the line beside it in the air all the way)
                            if solid[ix(q)] || solid[ix(e)] || of[3 * ix(q) + ax] != u32::MAX {
                                continue;
                            }
                            let mut to = m;
                            to[side] += if o & bit != 0 { cell } else { -cell };
                            if let Some(r) = rim([x, y, z], m, n, to) {
                                rims.push(r);
                            }
                        }
                    }
                    let end = (!rims.is_empty()).then(|| {
                        [0, 1, 2]
                            .map(|k| rims.iter().map(|r| r[k]).sum::<f64>() / rims.len() as f64)
                    });
                    for (k, g) in groups.iter().enumerate() {
                        let v = vertex(g, at([x, y, z]), cell);
                        let v = match end {
                            Some(r) => {
                                let w = sub(r, v);
                                let along = dot(w, n);
                                [0, 1, 2].map(|c| v[c] + w[c] - along * n[c])
                            }
                            None => v,
                        };
                        let v = v.map(|c| c as f32);
                        let i = 3 * (first as usize + k);
                        out.pos[i..i + 3].copy_from_slice(&v);
                    }
                }
                cells[cx([x, y, z])] = (first, (sums.len() as u32 - first) as u8);
            }
        }
    }
    for s in &sums {
        out.nrm.extend(unit(*s).map(|v| v as f32));
    }
    // the quads: round each crossed edge its own cells (its first layer's are the chunk before's)
    for x in 1..n_cells {
        for y in 1..n_cells {
            for z in 1..n_cells {
                let q = [x, y, z];
                for ax in 0..3usize {
                    let i = of[3 * ix(q) + ax];
                    if i == u32::MAX {
                        continue;
                    }
                    // (a foil: two quads; the first seen from the low end, its other side from
                    // the high one)
                    let j = foil.get(&(3 * ix(q) + ax)).copied();
                    let sides: &[(u32, bool)] = match j {
                        Some(j) => &[(i, false), (j, true)],
                        None => &[(i, solid[ix(q)])],
                    };
                    for &(i, low) in sides {
                        let n = cross[i as usize].1;
                        let (u, w) = ((ax + 1) % 3, (ax + 2) % 3);
                        let mut v = [0u32; 4];
                        let mut ok = true;
                        for (k, (du, dw)) in
                            [(0, 0), (1, 0), (1, 1), (0, 1)].into_iter().enumerate()
                        {
                            let mut c = q;
                            c[u] -= du;
                            c[w] -= dw;
                            let (first, count) = cells[cx(c)];
                            if count == 0 {
                                ok = false;
                                break;
                            }
                            // (the corner's vertex whose normal is the quad's)
                            v[k] = (first..first + count as u32)
                                .max_by(|&a, &b| {
                                    dot(unit(sums[a as usize]), n)
                                        .total_cmp(&dot(unit(sums[b as usize]), n))
                                })
                                .unwrap_or(first);
                        }
                        if !ok {
                            continue;
                        }
                        // (seen from the air: from the stock's end to the other)
                        if low {
                            out.idx.extend([v[0], v[1], v[2], v[0], v[2], v[3]]);
                        } else {
                            out.idx.extend([v[0], v[2], v[1], v[0], v[3], v[2]]);
                        }
                    }
                }
            }
        }
    }
    out
}

/// The point that fits the crossings' planes best, kept in its cell.
#[allow(clippy::needless_range_loop)]
fn vertex(pts: &[([f64; 3], [f64; 3], u16)], lo: [f64; 3], h: f64) -> [f64; 3] {
    let mut c = [0.0; 3];
    for p in pts {
        for k in 0..3 {
            c[k] += p.0[k] / pts.len() as f64;
        }
    }
    let mut a = [[0.0; 3]; 3];
    let mut b = [0.0; 3];
    for (p, n, _) in pts {
        let r = dot(*n, sub(*p, c));
        for i in 0..3 {
            for j in 0..3 {
                a[i][j] += n[i] * n[j];
            }
            b[i] += n[i] * r;
        }
    }
    // the eigenvectors (Jacobi), the small ones left out
    let mut v = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0f64]];
    for _ in 0..12 {
        for (p, q) in [(0, 1), (0, 2), (1, 2)] {
            if a[p][q].abs() < 1e-14 {
                continue;
            }
            let th = 0.5 * (a[q][q] - a[p][p]) / a[p][q];
            let t = th.signum() / (th.abs() + (th * th + 1.0).sqrt());
            let cs = 1.0 / (t * t + 1.0).sqrt();
            let sn = t * cs;
            for k in 0..3 {
                let (x, y) = (a[k][p], a[k][q]);
                a[k][p] = cs * x - sn * y;
                a[k][q] = sn * x + cs * y;
            }
            for k in 0..3 {
                let (x, y) = (a[p][k], a[q][k]);
                a[p][k] = cs * x - sn * y;
                a[q][k] = sn * x + cs * y;
            }
            for row in v.iter_mut() {
                let (x, y) = (row[p], row[q]);
                row[p] = cs * x - sn * y;
                row[q] = sn * x + cs * y;
            }
        }
    }
    let top = (0..3).map(|k| a[k][k]).fold(0.0, f64::max);
    let mut out = c;
    for k in 0..3 {
        if a[k][k] > 0.05 * top {
            let e = [v[0][k], v[1][k], v[2][k]];
            let s = dot(e, b) / a[k][k];
            for i in 0..3 {
                out[i] += e[i] * s;
            }
        }
    }
    [0, 1, 2].map(|k| out[k].clamp(lo[k], lo[k] + h))
}
