//! The exact stock's mesh ([`crate::exact_mesh`]) kept for a playback: each chunk's grid (which points
//! are stock, where its edges cross the surface), moved on by the new moves' sweeps alone, worked out
//! from the exact pieces as the whole mesh is; sought back to the snapshot before and on from there.

use crate::dexel::ToolSolid;
use crate::exact::{exit_from, holds, Piece, Scene, Solid, COLOUR_DEPTH};
use crate::exact_mesh::{emit, Chunk, Cross, Mesher, N};
use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

/// How far off the exact surface a chunk's triangles may be (mm) before it is made finer.
const OFF: f64 = 0.01;
/// The least blocks a chunk is looked at by: their cells a side.
const LEAF: usize = 4;
/// The pieces that come near a block.
type Near = Arc<Vec<u32>>;

/// A chunk's grid: where it begins, its cells' size, cells a side, points a side, least blocks a side.
struct Grid {
    o: [f64; 3],
    h: f64,
    n: usize,
    m: usize,
    b: usize,
}

impl Grid {
    /// `fine`: times as fine as the mesh's.
    fn new(m: &Mesher, c: usize, h: f64, fine: usize) -> Grid {
        let n = N * fine;
        Grid {
            o: m.origin(c),
            h: h / fine as f64,
            n,
            m: n + 1,
            b: n / LEAF,
        }
    }
    fn points(&self) -> usize {
        self.m * self.m * self.m
    }
    fn ix(&self, q: [usize; 3]) -> usize {
        (q[0] * self.m + q[1]) * self.m + q[2]
    }
    fn cell(&self, k: usize) -> [usize; 3] {
        [k / (self.m * self.m), (k / self.m) % self.m, k % self.m]
    }
    fn at(&self, q: [usize; 3]) -> [f64; 3] {
        [0, 1, 2].map(|k| self.o[k] + q[k] as f64 * self.h)
    }
}

/// A pose: its tip, its axis.
type Pose = ([f64; 3], [f64; 3]);
/// A turning piece's, as it is kept: its tip, its axis across X (Y and Z).
type Kept = [f32; 5];

#[inline]
fn posed_at(k: &Kept) -> Pose {
    let v = k.map(f64::from);
    ([v[0], v[1], v[2]], [0.0, v[3], v[4]])
}

/// The turning pieces' poses, each worked out once.
struct Poses(Vec<OnceLock<Box<[Kept]>>>);

impl Poses {
    fn of(&self, i: u32, pc: &Piece) -> &[Kept] {
        self.0[i as usize].get_or_init(|| match pc.turn {
            Some(tr) => {
                let n = tr.samples.max(2) as usize;
                (0..n)
                    .map(|k| {
                        let (t, a) = tr.at(k as f64 / (n - 1) as f64);
                        [t[0], t[1], t[2], a[1], a[2]].map(|v| v as f32)
                    })
                    .collect()
            }
            None => Box::new([]),
        })
    }
}

/// How far `x` is from the tool, at least (inside it: how deep, below 0), at a pose.
#[inline]
fn near_tool(t: &Solid, (tip, a): Pose, len: f64, x: [f64; 3]) -> f64 {
    let q = [x[0] - tip[0], x[1] - tip[1], x[2] - tip[2]];
    let z = q[0] * a[0] + q[1] * a[1] + q[2] * a[2];
    let r2 = q[0] * q[0] + q[1] * q[1] + q[2] * q[2] - z * z;
    let r = r2.max(0.0).sqrt();
    if t.tip > 0.0 {
        // (by the ball below the cone's normals from its middle, else by the cone, the cylinder, the top)
        let w = z - t.tip;
        if r * t.cone + w < 0.0 || len <= t.tip {
            return (r * r + w * w).sqrt() - t.tip;
        }
        let side = (r - t.cone * z + t.cone * t.cone_at().0) / (1.0 + t.cone * t.cone).sqrt();
        return side.max(r - t.radius).max(z - len);
    }
    if t.ball {
        let rr = t.radius;
        if z < rr || len <= rr {
            (r2.max(0.0) + (z - rr) * (z - rr)).sqrt() - rr
        } else {
            (r - rr).max(z - len)
        }
    } else if t.cone > 0.0 {
        let side = (r - t.cone * z) / (1.0 + t.cone * t.cone).sqrt();
        side.max(r - t.radius).max(z - len)
    } else {
        (r - t.radius).max(-z).max(z - len)
    }
}

/// Whether `x` (its own frame's) is in the piece, and which pose holds it (as [`crate::exact_mesh`]'s).
#[inline]
fn inside(pc: &Piece, t: &Solid, poses: &[Kept], x: [f64; 3], eps: f64) -> Option<usize> {
    let Some(tr) = pc.turn else {
        return holds(pc, t, x, eps).map(|_| 0);
    };
    let n = poses.len();
    let mid = n / 2;
    let v = near_tool(t, posed_at(&poses[mid]), pc.len, x);
    if v <= -eps {
        return Some(mid);
    }
    let step = tr.speed / (n - 1) as f64;
    if v > step * mid as f64 + eps {
        return None;
    }
    // (a pose is no nearer than the last one less what lies between them: skipped)
    let (reach, per) = (0.5 * step + eps, 1.0 / step.max(1e-12));
    let mut k = 0;
    while k < n {
        let v = near_tool(t, posed_at(&poses[k]), pc.len, x);
        if v <= -eps {
            return Some(k);
        }
        k += ((v - reach) * per).floor().clamp(1.0, 1e6) as usize;
    }
    None
}

/// Where the ray `o + s d` leaves a turning piece's poses from `from`, in the one `k` (the poses' tools
/// joined where they overlap).
fn leave(
    pc: &Piece,
    t: &Solid,
    poses: &[Kept],
    (o, d): ([f64; 3], [f64; 3]),
    from: f64,
    k: usize,
) -> Option<(f64, [f64; 3])> {
    let ts = ToolSolid {
        radius: t.radius,
        ball: t.ball,
        height: pc.len,
        cone: t.cone,
        tip: t.tip,
    };
    let mut best = from;
    let mut at = None;
    for q in (k..poses.len()).chain((0..k).rev()) {
        let (tip, a) = posed_at(&poses[q]);
        if let Some((x, y)) = ts.along(tip, a, o, d) {
            if x <= best + 1e-9 && y > best {
                best = y;
                at = Some((tip, a));
            }
        }
    }
    let (tip, a) = at?;
    let q = [0, 1, 2].map(|k| o[k] + d[k] * best);
    Some((best, ts.normal_at(tip, a, q)))
}

/// How near a piece comes to `x`: its nearest pose looked at, how near any can be, and which that was.
fn nearness(pc: &Piece, t: &Solid, poses: &[Kept], x: [f64; 3]) -> (f64, f64, usize) {
    let (mut best, mut pose) = (f64::INFINITY, 0);
    match pc.turn {
        Some(tr) => {
            let n = poses.len();
            let by = n.div_ceil(5);
            let mut k = by / 2;
            let mut last = 0;
            while k < n {
                let d = near_tool(t, posed_at(&poses[k]), pc.len, x);
                if d < best {
                    (best, pose) = (d, k);
                }
                last = k;
                k += by;
            }
            let reach = (by - by / 2).max(by / 2).max(n - 1 - last);
            (best, best - tr.speed * reach as f64 / (n - 1) as f64, pose)
        }
        None => {
            let n = 4;
            for k in 0..n {
                let f = (k as f64 + 0.5) / n as f64;
                let tip = [0, 1, 2].map(|c| pc.p[c] + f * pc.v[c]);
                let d = near_tool(t, (tip, pc.a), pc.len, x);
                best = best.min(d);
            }
            let v = (pc.v[0] * pc.v[0] + pc.v[1] * pc.v[1] + pc.v[2] * pc.v[2]).sqrt();
            (best, best - 0.5 * v / n as f64, 0)
        }
    }
}

/// A crossing on an edge: how far along it, the normal there, the operation that colours it.
#[derive(Clone, Copy, Debug)]
struct Hit {
    t: f64,
    n: [f32; 3],
    op: u16,
}

/// An edge's crossing (and a foil's other side).
#[derive(Clone, Copy, Debug)]
struct Edge {
    at: u32,
    one: Hit,
    two: Option<Hit>,
}

/// A crossing as it is kept.
#[derive(Clone, Copy, Debug)]
struct Packed {
    at: u32,
    t: f32,
    n: [f32; 3],
    op: u16,
}

impl Packed {
    fn of(at: u32, h: &Hit) -> Packed {
        Packed {
            at,
            t: h.t as f32,
            n: h.n,
            op: h.op,
        }
    }
    fn hit(&self) -> Hit {
        Hit {
            t: self.t.into(),
            n: self.n,
            op: self.op,
        }
    }
}

/// A chunk as it is.
#[derive(Debug)]
struct Patch {
    solid: Vec<u64>,
    /// Whether any of its points is stock, and whether all are.
    some: bool,
    all: bool,
    edges: Box<[Packed]>,
    /// The foils' other sides, by their edge's place in those.
    twos: Box<[(u32, Packed)]>,
    /// Which one it is, of all made: told apart by it.
    id: u64,
}

impl Work {
    /// Room for a grid of `m` points a side.
    fn room(&mut self, m: usize) {
        let n = m * m * m;
        if self.solid.len() != n {
            self.solid = vec![false; n];
            self.of = vec![u32::MAX; 3 * n];
            self.by = vec![(u32::MAX, 0); n];
        }
    }
}

impl Patch {
    fn edges(&self) -> Vec<Edge> {
        let mut out: Vec<Edge> = self
            .edges
            .iter()
            .map(|p| Edge {
                at: p.at,
                one: p.hit(),
                two: None,
            })
            .collect();
        for (k, p) in &self.twos {
            out[*k as usize].two = Some(p.hit());
        }
        out
    }

    fn keep(&mut self, edges: &[Edge]) {
        self.edges = edges.iter().map(|e| Packed::of(e.at, &e.one)).collect();
        let two = |(k, e): (usize, &Edge)| Some((k as u32, Packed::of(e.at, &e.two?)));
        self.twos = edges.iter().enumerate().filter_map(two).collect();
    }

    /// All of it stock, or none, of `m` points a side.
    fn blank(m: usize, stock: bool) -> Arc<Patch> {
        Arc::new(Patch {
            solid: vec![if stock { u64::MAX } else { 0 }; (m * m * m).div_ceil(64)],
            some: stock,
            all: stock,
            edges: Box::new([]),
            twos: Box::new([]),
            id: 0,
        })
    }

    fn is(&self, k: usize) -> bool {
        self.solid[k >> 6] >> (k & 63) & 1 == 1
    }
}

/// A playhead's chunks (its own share of them).
#[derive(Clone)]
struct State {
    cut: u32,
    chunks: Vec<Arc<Patch>>,
}

/// One of `of` shares of a scene's chunks (the `k`th), kept.
pub struct Patcher {
    h: f64,
    /// Its chunks.
    mine: Vec<u32>,
    /// Where a chunk is in `mine` (u32::MAX: not its).
    at: Vec<u32>,
    /// The pieces by their segment, and each one's first in it.
    order: Vec<u32>,
    first: Vec<u32>,
    cur: State,
    /// Snapshots, the first the uncut stock, by their cut.
    snaps: Vec<State>,
    next: u64,
    poses: Arc<Poses>,
    /// The chunks as they were told last (see [`Patcher::changed`]).
    told: Vec<u64>,
    /// Those of them looked at since, and told on a finer grid if they are to be (see [`Patcher::refine`]).
    refined: Vec<u64>,
    /// (for its grid, and the finer one's)
    work: [Work; 2],
    full: Arc<Patch>,
    empty: Arc<Patch>,
}

/// What the moving on of a chunk needs room for, kept between them.
#[derive(Default)]
struct Work {
    solid: Vec<bool>,
    of: Vec<u32>,
    /// A point that has become air: the piece, and its pose, that holds it.
    by: Vec<(u32, u32)>,
    newly: Vec<u32>,
}

impl Patcher {
    pub fn new(sc: &Scene, h: f64, share: usize, of: usize) -> Patcher {
        let poses = Poses((0..sc.pieces.len()).map(|_| OnceLock::new()).collect());
        Self::with(sc, h, share, of, Arc::new(poses))
    }

    /// The same scene's on another grid (what both work out of its pieces kept once).
    pub fn beside(&self, sc: &Scene, h: f64, share: usize, of: usize) -> Patcher {
        Self::with(sc, h, share, of, self.poses.clone())
    }

    fn with(sc: &Scene, h: f64, share: usize, of: usize, poses: Arc<Poses>) -> Patcher {
        let m = Mesher::new(sc, u32::MAX, h);
        let mine: Vec<u32> = (0..m.chunks())
            .filter(|c| (c / m.n[2] + c % m.n[2]) % of == share)
            .map(|c| c as u32)
            .collect();
        let mut at = vec![u32::MAX; m.chunks()];
        for (k, c) in mine.iter().enumerate() {
            at[*c as usize] = k as u32;
        }
        let mut order: Vec<u32> = (0..sc.pieces.len() as u32).collect();
        order.sort_by_key(|&i| sc.pieces[i as usize].seg);
        let segs = order
            .last()
            .map_or(0, |&i| sc.pieces[i as usize].seg as usize + 1);
        let mut first = vec![0u32; segs + 1];
        for p in &sc.pieces {
            first[p.seg as usize + 1] += 1;
        }
        for k in 0..segs {
            first[k + 1] += first[k];
        }
        let mut p = Patcher {
            h,
            at,
            order,
            first,
            cur: State {
                cut: 0,
                chunks: Vec::new(),
            },
            snaps: Vec::new(),
            next: 1,
            poses,
            told: vec![0; mine.len()],
            refined: vec![0; mine.len()],
            mine,
            work: [Work::default(), Work::default()],
            full: Patch::blank(N + 1, true),
            empty: Patch::blank(N + 1, false),
        };
        p.cur.chunks = (0..p.mine.len())
            .map(|k| p.uncut(&m, &Grid::new(&m, p.mine[k] as usize, h, 1)))
            .collect();
        for k in 0..p.mine.len() {
            let c = &mut p.cur.chunks[k];
            if let Some(c) = Arc::get_mut(c) {
                c.id = p.next;
                p.next += 1;
            }
        }
        p.snaps.push(p.cur.clone());
        p
    }

    fn uncut(&self, m: &Mesher, g: &Grid) -> Arc<Patch> {
        let mut solid = vec![0u64; (g.points()).div_ceil(64)];
        let mut count = 0;
        for k in 0..g.points() {
            if m.sc.shape.holds(g.at(g.cell(k))) {
                solid[k >> 6] |= 1 << (k & 63);
                count += 1;
            }
        }
        if count == g.points() {
            return if g.n == N {
                self.full.clone()
            } else {
                Patch::blank(g.m, true)
            };
        }
        if count == 0 {
            return if g.n == N {
                self.empty.clone()
            } else {
                Patch::blank(g.m, false)
            };
        }
        let mut p = Patch {
            solid,
            some: true,
            all: false,
            edges: Box::new([]),
            twos: Box::new([]),
            id: 0,
        };
        let mut edges = Vec::new();
        for k in 0..g.points() {
            let q = g.cell(k);
            for ax in 0..3 {
                let mut e = q;
                e[ax] += 1;
                if e[ax] >= g.m || p.is(k) == p.is(g.ix(e)) {
                    continue;
                }
                let one = self.walk(m, g.h, g.at(q), ax, p.is(k), None, (&[], 0));
                edges.push(Edge {
                    at: (3 * k + ax) as u32,
                    one,
                    two: None,
                });
            }
        }
        p.keep(&edges);
        Arc::new(p)
    }

    /// The cut it is at.
    pub fn cut(&self) -> u32 {
        self.cur.cut
    }

    /// The snapshots' cuts.
    pub fn snapshots(&self) -> Vec<u32> {
        self.snaps.iter().map(|s| s.cut).collect()
    }

    /// The next of its chunks as they are told that has a foil in it, or a groove too narrow for its grid,
    /// on a grid twice as fine (None: none of those looked at now); and how many are still to be looked at.
    pub fn refine(&mut self, sc: &Scene) -> (Option<(u32, Option<Chunk>)>, usize) {
        let m = Mesher::new(sc, self.cur.cut, self.h);
        let mut left: Vec<usize> = (0..self.mine.len())
            .filter(|&k| {
                let c = &self.cur.chunks[k];
                self.told[k] == c.id && self.refined[k] != c.id && !c.edges.is_empty()
            })
            .collect();
        left.reverse();
        for _ in 0..4 {
            let Some(k) = left.pop() else {
                return (None, 0);
            };
            let p = self.cur.chunks[k].clone();
            let c = self.mine[k];
            self.refined[k] = p.id;
            if p.twos.is_empty() && !self.off(&m, c as usize, &p) {
                continue;
            }
            let g = Grid::new(&m, c as usize, self.h, 2);
            let was = self.uncut(&m, &g);
            let end = [g.n; 3];
            let list = m.near(g.at([0; 3]).map(|v| v - 0.01), g.at(end).map(|v| v + 0.01));
            let cut = self.cut_chunk(&m, &g, &was, list, 0);
            let t = self.triangles(&m, &g, cut.as_ref().unwrap_or(&was));
            return (Some((c, t)), left.len());
        }
        (None, left.len())
    }

    /// Whether one in a hundred of a chunk's triangles is further than [`OFF`] from the exact surface.
    fn off(&mut self, m: &Mesher, c: usize, p: &Patch) -> bool {
        let g = Grid::new(m, c, self.h, 1);
        let Some(t) = self.triangles(m, &g, p) else {
            return false;
        };
        let solid = |x: [f64; 3]| {
            let mut s = m.sc.shape.holds(x);
            if s {
                m.at_point(x, m.cut, &mut |i| {
                    s = self.held(m, i, x, 0.0).is_none();
                    s
                });
            }
            s
        };
        let (mut seen, mut bad) = (0, 0);
        for t3 in t.idx.as_chunks::<3>().0.iter().step_by(5) {
            let v = t3.map(|i| [0, 1, 2].map(|k| t.pos[3 * i as usize + k] as f64));
            let (a, b) = (
                [0, 1, 2].map(|k| v[1][k] - v[0][k]),
                [0, 1, 2].map(|k| v[2][k] - v[0][k]),
            );
            let n = [
                a[1] * b[2] - a[2] * b[1],
                a[2] * b[0] - a[0] * b[2],
                a[0] * b[1] - a[1] * b[0],
            ];
            let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            if l < 1e-9 {
                continue;
            }
            let at = |d: f64| [0, 1, 2].map(|k| (v[0][k] + v[1][k] + v[2][k]) / 3.0 + n[k] / l * d);
            seen += 1;
            if !solid(at(-OFF)) || solid(at(OFF)) {
                bad += 1;
            }
        }
        100 * bad > seen
    }

    /// How big what it keeps is, about (bytes).
    pub fn bytes(&self) -> usize {
        let mut seen = std::collections::HashSet::new();
        let mut n = 0;
        for s in self.snaps.iter().chain(std::iter::once(&self.cur)) {
            for c in &s.chunks {
                if seen.insert(Arc::as_ptr(c)) {
                    n += 8 * c.solid.len() + std::mem::size_of::<Packed>() * c.edges.len();
                }
            }
        }
        n
    }

    /// Another snapshot, on from the last, at `cut` (`over`: in its place, unless it is the first).
    pub fn snapshot(&mut self, sc: &Scene, cut: u32, over: bool) {
        let Some(last) = self.snaps.last() else {
            return;
        };
        if cut <= last.cut {
            return;
        }
        let mut s = last.clone();
        self.on(sc, &mut s, cut);
        if over && self.snaps.len() > 1 {
            self.snaps.pop();
        }
        self.snaps.push(s);
    }

    /// To `cut`: on from where it is, or from the snapshot before it, whichever is nearer.
    pub fn go(&mut self, sc: &Scene, cut: u32) {
        let mut s = match self.snaps.iter().rev().find(|s| s.cut <= cut) {
            Some(s) if self.cur.cut > cut || s.cut > self.cur.cut => s.clone(),
            _ => State {
                cut: self.cur.cut,
                chunks: std::mem::take(&mut self.cur.chunks),
            },
        };
        self.on(sc, &mut s, cut);
        self.cur = s;
    }

    /// The chunks that are not as they were told last (all told as they are now): each one's number and
    /// triangles (None: none any more).
    pub fn changed(&mut self, sc: &Scene) -> Vec<(u32, Option<Chunk>)> {
        let m = Mesher::new(sc, self.cur.cut, self.h);
        let mut out = Vec::new();
        for k in 0..self.mine.len() {
            let c = self.cur.chunks[k].clone();
            if c.id == self.told[k] {
                continue;
            }
            self.told[k] = c.id;
            self.refined[k] = 0;
            let c0 = self.mine[k];
            let g = Grid::new(&m, c0 as usize, self.h, 1);
            out.push((c0, self.triangles(&m, &g, &c)));
        }
        out
    }

    /// All told anew.
    pub fn forget(&mut self) {
        self.told.fill(0);
    }

    fn on(&mut self, sc: &Scene, s: &mut State, cut: u32) {
        let m = Mesher::new(sc, cut, self.h);
        // the new pieces, by the chunks their boxes meet
        let mut lists: HashMap<u32, Vec<u32>> = HashMap::new();
        let end = self.first.len() - 1;
        let (a, b) = (
            self.first[(s.cut as usize).min(end)] as usize,
            self.first[(cut as usize).min(end)] as usize,
        );
        let own = (N - 1) as f64 * self.h;
        for &i in &self.order[a..b.max(a)] {
            for (lo, hi) in sc.boxes(&sc.pieces[i as usize]) {
                // (a chunk is from a cell before its own cells to their end)
                let r = [0, 1, 2].map(|k| {
                    let f = |v: f64| ((v - m.lo[k]) / own).floor();
                    let first = f(lo[k] - 0.011).max(0.0) as usize;
                    let last = f(hi[k] + self.h + 0.011).min(m.n[k] as f64 - 1.0);
                    (first, last)
                });
                if r.iter().any(|r| (r.0 as f64) > r.1) {
                    continue;
                }
                for x in r[0].0..=r[0].1 as usize {
                    for y in r[1].0..=r[1].1 as usize {
                        for z in r[2].0..=r[2].1 as usize {
                            let c = (x * m.n[1] + y) * m.n[2] + z;
                            let k = self.at[c];
                            if k != u32::MAX && s.chunks[k as usize].some_left() {
                                let l = lists.entry(k).or_default();
                                if l.last() != Some(&i) {
                                    l.push(i);
                                }
                            }
                        }
                    }
                }
            }
        }
        for (k, list) in lists {
            let c = self.mine[k as usize] as usize;
            if let Some(mut p) = self.cut_chunk(
                &m,
                &Grid::new(&m, c, self.h, 1),
                &s.chunks[k as usize],
                list,
                s.cut,
            ) {
                p.id = self.next;
                self.next += 1;
                s.chunks[k as usize] = Arc::new(p);
            }
        }
        s.cut = cut;
    }

    /// Along the edge from `q` on its axis `ax`, from its air end (the far one when `back`) into the stock:
    /// where it begins; on from `from`, nothing of what was there before in the way. `new`: pieces looked
    /// at first, and the segment the others are before.
    #[allow(clippy::too_many_arguments)]
    fn walk(
        &self,
        m: &Mesher,
        h: f64,
        q: [f64; 3],
        ax: usize,
        back: bool,
        from: Option<Hit>,
        (new, before): (&[u32], u32),
    ) -> Hit {
        let sc = m.sc;
        let mut pa = q;
        let mut d = [0.0; 3];
        if back {
            pa[ax] += h;
            d[ax] = -1.0;
        } else {
            d[ax] = 1.0;
        }
        let mut t = 0.0;
        let mut n = d.map(|v: f64| -v);
        let mut op = 0;
        if let Some(f) = from {
            t = if back { h - f.t } else { f.t };
            n = f.n.map(f64::from);
            op = f.op;
        } else if !sc.shape.holds(pa) {
            if let Some((t0, _, n0)) = sc.shape.span(pa, d) {
                t = t0.clamp(0.0, h);
                n = n0;
            }
        }
        let mut seg = None;
        let exit = |i: u32, x: [f64; 3], t: f64| -> Option<(f64, [f64; 3])> {
            let pc = &sc.pieces[i as usize];
            let tool = &sc.tools[pc.tool as usize];
            let (lx, lo, ld) = if pc.frame == 0 {
                (x, pa, d)
            } else {
                let g = &sc.frames[pc.frame as usize];
                (g.back(x), g.back(pa), g.back_dir(d))
            };
            let poses = self.poses.of(i, pc);
            let k = inside(pc, tool, poses, lx, 1e-9)?;
            let (e, nn) = match pc.turn {
                Some(_) => leave(pc, tool, poses, (lo, ld), t, k),
                None => exit_from(pc, tool, lo, ld, 0.0),
            }?;
            let nn = if pc.frame == 0 {
                nn
            } else {
                sc.frames[pc.frame as usize].dir(nn)
            };
            Some((e, nn))
        };
        // (the new ones in turn, each from where the one before left it, until none of them takes it on;
        // then those before)
        let point = |t: f64| [0, 1, 2].map(|k| pa[k] + d[k] * t);
        let mut took = 0;
        'on: for _ in 0..200 {
            let mut since = 0;
            let mut k = took;
            while since < new.len() && t < h {
                let i = new[k];
                match exit(i, point(t), t) {
                    Some((e, nn)) if e > t + 1e-9 => {
                        t = e;
                        n = nn.map(|v| -v);
                        op = sc.pieces[i as usize].op;
                        seg = Some(sc.pieces[i as usize].seg);
                        since = 0;
                        took = k;
                    }
                    _ => since += 1,
                }
                k = if k + 1 == new.len() { 0 } else { k + 1 };
            }
            if t >= h {
                break;
            }
            let x = point(t);
            let mut found = None;
            m.at_point(x, before, &mut |i| {
                found = exit(i, x, t).filter(|e| e.0 > t + 1e-9).map(|e| (e, i));
                found.is_none()
            });
            let Some(((e, nn), i)) = found else {
                break 'on;
            };
            t = e;
            n = nn.map(|v| -v);
            op = sc.pieces[i as usize].op;
            seg = Some(sc.pieces[i as usize].seg);
        }
        t = t.min(h);
        if let Some(mut first) = seg {
            let x = [0, 1, 2].map(|k| pa[k] + d[k] * t + n[k] * COLOUR_DEPTH);
            m.at_point(x, first, &mut |i| {
                let pc = &sc.pieces[i as usize];
                if pc.seg < first && self.held(m, i, x, 1e-9).is_some() {
                    first = pc.seg;
                    op = pc.op;
                }
                true
            });
        }
        Hit {
            t: if back { h - t } else { t },
            n: n.map(|v| v as f32),
            op,
        }
    }

    /// The chunk with the new pieces of `list` cut out of it (None: they cut nothing of it).
    fn cut_chunk(
        &mut self,
        m: &Mesher,
        g: &Grid,
        was: &Patch,
        list: Vec<u32>,
        before: u32,
    ) -> Option<Patch> {
        let sc = m.sc;
        let h = g.h;
        let at = |q: [usize; 3]| g.at(q);
        let mut w = std::mem::take(&mut self.work[g.n / N - 1]);
        w.room(g.m);
        for k in 0..g.points() {
            w.solid[k] = was.is(k);
        }
        // the blocks with anything of the stock in them
        let top = g.b.trailing_zeros() as usize;
        let b = g.b;
        let mut full: Vec<Vec<bool>> = vec![vec![]; top + 1];
        full[top] = vec![false; b * b * b];
        for x in 0..b {
            for y in 0..b {
                for z in 0..b {
                    full[top][(x * b + y) * b + z] = was.all
                        || (0..=LEAF).any(|i| {
                            (0..=LEAF).any(|j| {
                                let k = g.ix([LEAF * x + i, LEAF * y + j, LEAF * z]);
                                w.solid[k..=k + LEAF].iter().any(|v| *v)
                            })
                        });
                }
            }
        }
        for (_, e) in &was.twos {
            let l = g.cell(e.at as usize / 3).map(|v| (v / LEAF).min(b - 1));
            full[top][(l[0] * b + l[1]) * b + l[2]] = true;
        }
        for lev in (0..top).rev() {
            let n = 1 << lev;
            let mut up = vec![false; n * n * n];
            for (k, f) in full[lev + 1].iter().enumerate() {
                if *f {
                    let q = [k / (4 * n * n), (k / (2 * n)) % (2 * n), k % (2 * n)].map(|v| v / 2);
                    up[(q[0] * n + q[1]) * n + q[2]] = true;
                }
            }
            full[lev] = up;
        }
        // the points that are air now
        let mut touched: Vec<([usize; 3], usize, Option<Near>)> = Vec::new();
        let mut stack: Vec<([usize; 3], usize, Near)> = vec![([0; 3], 0, Arc::new(list))];
        while let Some((g0, lev, list)) = stack.pop() {
            let size = g.n >> lev;
            {
                let n = 1 << lev;
                let q = g0.map(|v| v / size);
                if !full[lev][(q[0] * n + q[1]) * n + q[2]] {
                    continue;
                }
            }
            let half = 0.5 * size as f64 * h;
            let mid = at(g0).map(|v| v + half);
            let rad = 3f64.sqrt() * half + 0.005;
            let mut here: Vec<u32> = Vec::new();
            let mut air = None;
            for &i in list.iter() {
                let pc = &sc.pieces[i as usize];
                let (d, least, pose) = nearness(
                    pc,
                    &sc.tools[pc.tool as usize],
                    self.poses.of(i, pc),
                    m.loc(pc, mid),
                );
                if d <= -rad {
                    air = Some((i, pose as u32));
                    break;
                }
                if least <= rad {
                    here.push(i);
                }
            }
            if here.is_empty() && air.is_none() {
                continue;
            }
            if air.is_none() && size > LEAF {
                let here = Arc::new(here);
                for k in 0..8 {
                    let q = [0, 1, 2].map(|a| g0[a] + (size / 2) * (k >> (2 - a) & 1));
                    stack.push((q, lev + 1, here.clone()));
                }
                continue;
            }
            for x in g0[0]..=g0[0] + size {
                for y in g0[1]..=g0[1] + size {
                    let k0 = g.ix([x, y, g0[2]]);
                    for z in 0..=size {
                        let k = k0 + z;
                        if !w.solid[k] {
                            continue;
                        }
                        let by = match air {
                            Some(a) => Some(a),
                            None => {
                                let p = at([x, y, g0[2] + z]);
                                let by = here.iter().enumerate().find_map(|(q, &i)| {
                                    Some((q, i, self.held(m, i, p, 1e-9)? as u32))
                                });
                                by.map(|(q, i, f)| {
                                    here[..=q].rotate_right(1);
                                    (i, f)
                                })
                            }
                        };
                        if let Some(a) = by {
                            w.solid[k] = false;
                            w.by[k] = a;
                            w.newly.push(k as u32);
                        }
                    }
                }
            }
            touched.push((g0, size, air.is_none().then(|| Arc::new(here))));
        }
        // its edges' crossings
        for (j, e) in was.edges.iter().enumerate() {
            w.of[e.at as usize] = j as u32;
        }
        let mut edges = was.edges();
        let mut gone = vec![false; edges.len()];
        let mut any = !w.newly.is_empty();
        let held = |i: &[u32], x: [f64; 3]| i.iter().any(|&i| self.held(m, i, x, 0.0).is_some());
        for (g0, size, here) in &touched {
            let g1 = g0.map(|v| if v + size == g.n { g.m } else { v + size });
            for x in g0[0]..g1[0] {
                for y in g0[1]..g1[1] {
                    for z in g0[2]..g1[2] {
                        let q = [x, y, z];
                        let kq = g.ix(q);
                        for ax in 0..3 {
                            let mut e = q;
                            e[ax] += 1;
                            if e[ax] >= g.m {
                                continue;
                            }
                            let ke = g.ix(e);
                            let j = w.of[3 * kq + ax];
                            let (sq, se) = (w.solid[kq], w.solid[ke]);
                            if sq && se {
                                continue;
                            }
                            let newly = w.by[kq].0 != u32::MAX || w.by[ke].0 != u32::MAX;
                            if !newly && j == u32::MAX {
                                continue;
                            }
                            let old = (j != u32::MAX).then(|| edges[j as usize]);
                            let Some(here) = here else {
                                // (one pose holds the block: no stock on any of its edges)
                                if j != u32::MAX {
                                    gone[j as usize] = true;
                                    w.of[3 * kq + ax] = u32::MAX;
                                    any = true;
                                }
                                continue;
                            };
                            let pt = |t: f64| {
                                let mut p = at(q);
                                p[ax] += t;
                                p
                            };
                            let cut = |hit: &Hit| held(here, pt(hit.t));
                            if !newly
                                && old.is_some_and(|o| {
                                    !cut(&o.one) && !o.two.is_some_and(|t| cut(&t))
                                })
                            {
                                continue;
                            }
                            any = true;
                            // (an end in the air before as it is now: on from where the stock began)
                            let same = |k: usize| w.by[k].0 == u32::MAX;
                            let mut new = None;
                            if sq != se {
                                let from = old.filter(|o| o.two.is_none() && same(kq) && same(ke));
                                let one = self.walk(
                                    m,
                                    h,
                                    at(q),
                                    ax,
                                    sq,
                                    from.map(|o| o.one),
                                    (here, before),
                                );
                                new = Some(Edge {
                                    at: (3 * kq + ax) as u32,
                                    one,
                                    two: None,
                                });
                            } else {
                                // air at both ends (as `Mesher::chunk`'s): a foil between?
                                if !self.posed(m, w.by[kq], at(e))
                                    && !self.posed(m, w.by[ke], at(q))
                                {
                                    let a = old.filter(|o| o.two.is_some()).map(|o| o.one);
                                    let z = old.and_then(|o| o.two);
                                    let one = self.walk(m, h, at(q), ax, false, a, (here, before));
                                    if one.t < h - 1e-7 {
                                        let two =
                                            self.walk(m, h, at(q), ax, true, z, (here, before));
                                        if two.t - one.t > 1e-6 {
                                            new = Some(Edge {
                                                at: (3 * kq + ax) as u32,
                                                one,
                                                two: Some(two),
                                            });
                                        }
                                    }
                                }
                            }
                            match (new, j) {
                                (Some(n), u32::MAX) => {
                                    w.of[3 * kq + ax] = edges.len() as u32;
                                    edges.push(n);
                                    gone.push(false);
                                }
                                (Some(n), j) => edges[j as usize] = n,
                                (None, u32::MAX) => {}
                                (None, j) => {
                                    gone[j as usize] = true;
                                    w.of[3 * kq + ax] = u32::MAX;
                                }
                            }
                        }
                    }
                }
            }
        }
        for e in edges
            .iter()
            .map(|e| e.at)
            .chain(was.edges.iter().map(|e| e.at))
        {
            w.of[e as usize] = u32::MAX;
        }
        let out = any.then(|| {
            let mut solid = vec![0u64; (g.points()).div_ceil(64)];
            let mut count = 0;
            for (k, s) in w.solid.iter().enumerate() {
                if *s {
                    solid[k >> 6] |= 1 << (k & 63);
                    count += 1;
                }
            }
            let mut k = 0;
            edges.retain(|_| {
                k += 1;
                !gone[k - 1]
            });
            let mut p = Patch {
                solid,
                some: count > 0,
                all: count == g.points(),
                edges: Box::new([]),
                twos: Box::new([]),
                id: 0,
            };
            p.keep(&edges);
            p
        });
        for &k in &w.newly {
            w.by[k as usize] = (u32::MAX, 0);
        }
        w.newly.clear();
        self.work[g.n / N - 1] = w;
        out
    }

    /// Which pose of the piece holds `x`.
    #[inline]
    fn held(&self, m: &Mesher, i: u32, x: [f64; 3], eps: f64) -> Option<usize> {
        let pc = &m.sc.pieces[i as usize];
        inside(
            pc,
            &m.sc.tools[pc.tool as usize],
            self.poses.of(i, pc),
            m.loc(pc, x),
            eps,
        )
    }

    /// Whether the piece's tool at that one pose (a straight one's whole sweep) holds `x`.
    fn posed(&self, m: &Mesher, (i, k): (u32, u32), x: [f64; 3]) -> bool {
        if i == u32::MAX {
            return false;
        }
        let pc = &m.sc.pieces[i as usize];
        let t = &m.sc.tools[pc.tool as usize];
        let x = m.loc(pc, x);
        match pc.turn {
            Some(_) => near_tool(t, posed_at(&self.poses.of(i, pc)[k as usize]), pc.len, x) <= 0.0,
            None => holds(pc, t, x, 0.0).is_some(),
        }
    }

    fn triangles(&mut self, m: &Mesher, g: &Grid, p: &Patch) -> Option<Chunk> {
        if p.edges.is_empty() {
            return None;
        }
        let (o, h) = (g.o, g.h);
        let mut w = std::mem::take(&mut self.work[g.n / N - 1]);
        w.room(g.m);
        for k in 0..g.points() {
            w.solid[k] = p.is(k);
        }
        let mut cross: Vec<Cross> = Vec::with_capacity(p.edges.len());
        let mut foil: HashMap<usize, u32> = HashMap::new();
        for e in &p.edges() {
            let at = e.at as usize;
            let q = g.cell(at / 3);
            let of = |hit: &Hit| {
                let mut x = [0, 1, 2].map(|k| o[k] + q[k] as f64 * h);
                x[at % 3] += hit.t;
                (x, hit.n.map(f64::from), hit.op)
            };
            w.of[at] = cross.len() as u32;
            cross.push(of(&e.one));
            if let Some(t) = &e.two {
                foil.insert(at, cross.len() as u32);
                cross.push(of(t));
            }
        }
        let out = emit(
            g.n,
            h,
            o,
            &w.solid,
            &w.of,
            &cross,
            &foil,
            &|_, mid, n, to| {
                m.rim(mid, n, to, &|x| {
                    let mut held = false;
                    m.at_point(x, m.cut, &mut |i| {
                        held = self.held(m, i, x, 1e-9).is_some();
                        !held
                    });
                    held
                })
            },
        );
        for e in &p.edges {
            w.of[e.at as usize] = u32::MAX;
        }
        self.work[g.n / N - 1] = w;
        (!out.idx.is_empty()).then_some(out)
    }
}

impl Patch {
    /// Whether there is any of the stock left in it.
    fn some_left(&self) -> bool {
        self.some || !self.edges.is_empty()
    }
}
