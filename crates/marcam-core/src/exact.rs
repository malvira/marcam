//! The playback's stock drawn exact (Mar: "there cant be visual artifacts as that defeats the
//! point of the sim"): not a mesh off the tri-dexel's grid, which shows the grid at some zoom
//! however it is smoothed, but the bar minus the tool's swept volumes, met by each pixel's ray.
//!
//! Every cutting move becomes one or more *pieces*: the tool (flat, ball or V, as the
//! tri-dexel takes it: [`ToolSolid`]) moved in a straight line with its axis held, in the part's
//! frame. A straight move with A held is one piece, exact. A move that turns (a rotary move, a
//! pose that turns) is cut into pieces short enough that no point of the tool strays more than
//! [`TOL`] from where the real motion takes it.
//!
//! A piece's swept volume is the Minkowski sum of a convex tool and a segment: convex, so a ray
//! meets it in one interval. With the ray `o + t d` and the piece's parameter `s` (0 to 1
//! along its move), the tool's own coordinates of the ray's point are affine in (t, s): each
//! part of the tool (a cylinder, the ball, the V's cone) is one quadratic and a few linear
//! constraints there, and the interval's ends are the region's extremes in t, found in closed
//! form (the corners, the edges' crossings with the quadric, the quadric's own extremes).
//!
//! A ray's visible point: from where it enters the bar, while it is inside a piece (played
//! before the cutoff), on to where that piece's interval ends (the furthest of those it is
//! in). Where it stops is the surface: the bar's own, or the exit of the piece that cut it
//! there, whose tool gives its normal and whose operation its colour. A bounding volume
//! hierarchy over the pieces (each node with the first segment under it, so a playback's
//! place is a cutoff) finds the pieces a point is in.
//!
//! The same is done per pixel on the GPU (web/gpu/exact.js); this is its reference.

use crate::det::Det;
use crate::dexel::{seg_at, ToolSolid};
use crate::dropcutter::Cutter;
use crate::sim::Segment;
use crate::{Job, Toolpath};

/// How far (mm) any point of the tool may stray from its real path in a turning move's pieces.
pub const TOL: f64 = 0.0005;

/// A straight piece is cut at most this many tool diameters long (the hierarchy's boxes tight).
const MAX_LEN_DIAMETERS: f64 = 2.0;

/// A tool's solid (tip at the origin, axis up): a flat end, a ball, a V or a tapered ball.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Solid {
    pub radius: f64,
    pub ball: bool,
    /// How much of it cuts, from its tip.
    pub height: f64,
    /// A V's, or a tapered ball's cone: the tangent of its half angle (0: none).
    pub cone: f64,
    /// A tapered ball: its ball's radius (0: not one; `ball` is false for it).
    pub tip: f64,
}

impl From<ToolSolid> for Solid {
    fn from(t: ToolSolid) -> Solid {
        Solid {
            radius: t.radius,
            ball: t.ball,
            height: t.height,
            cone: t.cone,
            tip: t.tip,
        }
    }
}

impl Solid {
    /// As a 3-axis job's stock takes it (see [`crate::sim3`]): what is over it, cut as well.
    pub fn of_cutter(c: &Cutter) -> Solid {
        let flat = |radius: f64| Solid {
            radius,
            ball: false,
            height: f64::INFINITY,
            cone: 0.0,
            tip: 0.0,
        };
        match *c {
            // (survey item 41: a bull nose shown square, as before)
            Cutter::Flat { radius } | Cutter::Bull { radius, .. } => flat(radius),
            Cutter::Ball { radius } => Solid {
                ball: true,
                ..flat(radius)
            },
            Cutter::Cone { radius, half_angle } => Solid {
                cone: half_angle.dtan(),
                ..flat(radius)
            },
            Cutter::TaperedBall {
                tip_radius,
                half_angle,
                radius,
            } => {
                if half_angle > 1e-9 && radius > tip_radius {
                    Solid {
                        cone: half_angle.dtan(),
                        tip: tip_radius,
                        ..flat(radius)
                    }
                } else {
                    Solid {
                        ball: true,
                        ..flat(tip_radius)
                    }
                }
            }
        }
    }

    /// Its ball's radius (0: none).
    fn ball_radius(&self) -> f64 {
        if self.tip > 0.0 {
            self.tip
        } else if self.ball {
            self.radius
        } else {
            0.0
        }
    }

    /// Its cone: where its (extended) point is along the axis, where it starts and where it
    /// reaches the radius.
    pub(crate) fn cone_at(&self) -> (f64, f64, f64) {
        if self.tip > 0.0 {
            let k = self.cone;
            let c = 1.0 / (1.0 + k * k).sqrt();
            let sn = k * c;
            let apex = self.tip * (1.0 - 1.0 / sn);
            (apex, self.tip * (1.0 - sn), apex + self.radius / k)
        } else {
            (0.0, 0.0, self.radius / self.cone)
        }
    }
}

/// A rigid move: a point `p` goes to `r p + t`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub r: [[f64; 3]; 3],
    pub t: [f64; 3],
}

impl Frame {
    pub const HERE: Frame = Frame {
        r: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        t: [0.0; 3],
    };
    /// What a stock goes on to the next setup by.
    pub fn of_carry(c: &crate::job::Carry) -> Frame {
        let t = c.map([0.0; 3]);
        let col = Frame::HERE.r.map(|e| sub(c.map(e), t));
        Frame {
            r: [0, 1, 2].map(|i| [col[0][i], col[1][i], col[2][i]]),
            t,
        }
    }
    pub fn dir(&self, v: [f64; 3]) -> [f64; 3] {
        self.r.map(|row| dot(row, v))
    }
    pub fn at(&self, p: [f64; 3]) -> [f64; 3] {
        add(self.dir(p), self.t)
    }
    /// The other way: a direction, a point.
    pub fn back_dir(&self, v: [f64; 3]) -> [f64; 3] {
        [0, 1, 2].map(|k| self.r[0][k] * v[0] + self.r[1][k] * v[1] + self.r[2][k] * v[2])
    }
    pub fn back(&self, p: [f64; 3]) -> [f64; 3] {
        self.back_dir(sub(p, self.t))
    }
    /// This one after `f`.
    fn after(&self, f: &Frame) -> Frame {
        let col = [0, 1, 2].map(|k| self.dir([f.r[0][k], f.r[1][k], f.r[2][k]]));
        Frame {
            r: [0, 1, 2].map(|i| [col[0][i], col[1][i], col[2][i]]),
            t: self.at(f.t),
        }
    }
    /// The box round a box so moved.
    fn boxed(&self, lo: [f64; 3], hi: [f64; 3]) -> ([f64; 3], [f64; 3]) {
        let c = self.at(mul(add(lo, hi), 0.5));
        let h = mul(sub(hi, lo), 0.5);
        let e = self
            .r
            .map(|row| row[0].abs() * h[0] + row[1].abs() * h[1] + row[2].abs() * h[2]);
        (sub(c, e), add(c, e))
    }
}

/// The stock before any cut: what is inside every plane (`n . p <= d`: n and d) and the cylinder.
#[derive(Clone, Debug, PartialEq)]
pub struct Shape {
    /// A point of the cylinder's axis, the axis (unit) and the radius.
    pub round: Option<([f64; 3], [f64; 3], f64)>,
    pub planes: Vec<[f64; 4]>,
    /// A box round it.
    pub lo: [f64; 3],
    pub hi: [f64; 3],
}

/// The most planes a stock has (the shader's).
pub const MOST_PLANES: usize = 32;
/// The most tools and frames (the shader's).
pub const MOST_TOOLS: usize = 32;
pub const MOST_FRAMES: usize = 8;

impl Shape {
    /// A round bar, X from `-length` to 0.
    pub fn bar(radius: f64, length: f64) -> Shape {
        Shape {
            round: Some(([0.0; 3], [1.0, 0.0, 0.0], radius)),
            planes: vec![[-1.0, 0.0, 0.0, length], [1.0, 0.0, 0.0, 0.0]],
            lo: [-length, -radius, -radius],
            hi: [0.0, radius, radius],
        }
    }

    pub fn block(lo: [f64; 3], hi: [f64; 3]) -> Shape {
        let mut planes = Vec::new();
        for k in 0..3 {
            for (sign, d) in [(-1.0, -lo[k]), (1.0, hi[k])] {
                let mut n = [0.0; 4];
                n[k] = sign;
                n[3] = d;
                planes.push(n);
            }
        }
        Shape {
            round: None,
            planes,
            lo,
            hi,
        }
    }

    /// A job's stock as it comes (not what a setup before it left).
    pub fn of_job(job: &Job) -> Result<Shape, String> {
        let st = &job.stock;
        // the bar's axis: along which, a point of it, its section's Y and Z, its ends
        let (along, at, u, v, sb) = match job.stock_box {
            None => (0, [0.0; 3], 1, 2, None),
            Some(sb) => {
                let Some([a, b]) = job.stock_axis else {
                    return Ok(Shape::block(sb.min, sb.max));
                };
                match job.stock_along.as_deref() {
                    Some("y") => (1, [a, 0.0, b], 0, 2, Some(sb)),
                    Some("z") => (2, [a, b, 0.0], 0, 1, Some(sb)),
                    _ => (0, [0.0, a, b], 1, 2, Some(sb)),
                }
            }
        };
        let mut axis = [0.0; 3];
        axis[along] = 1.0;
        let ends = sb.map_or((-st.length, 0.0), |b| (b.min[along], b.max[along]));
        let round = match st.section {
            Some(s) if st.radius >= s.corner_radius() - 1e-9 => None,
            _ => Some((at, axis, st.radius)),
        };
        let mut planes = Vec::new();
        for (sign, d) in [(-1.0, -ends.0), (1.0, ends.1)] {
            let mut n = [0.0; 4];
            n[along] = sign;
            n[3] = d;
            planes.push(n);
        }
        // (the flats: each one's normal round the axis and its distance)
        let mut flat = |phi: f64, d: f64| {
            let mut n = [0.0; 4];
            n[u] = phi.dcos();
            n[v] = phi.dsin();
            n[3] = d + n[u] * at[u] + n[v] * at[v];
            planes.push(n);
        };
        use std::f64::consts::{FRAC_PI_2, TAU};
        match st.section {
            Some(crate::job::Section::Polygon {
                sides,
                across_flats,
                angle,
            }) => {
                let n = sides.max(3);
                for k in 0..n {
                    flat(
                        FRAC_PI_2 + angle.to_radians() + k as f64 * TAU / n as f64,
                        across_flats / 2.0,
                    );
                }
            }
            Some(crate::job::Section::Rect {
                width,
                height,
                angle,
            }) => {
                for k in 0..4 {
                    let d = if k % 2 == 0 { width } else { height };
                    flat(angle.to_radians() + k as f64 * FRAC_PI_2, d / 2.0);
                }
            }
            None => {}
        }
        if planes.len() > MOST_PLANES {
            return Err(format!("a bar with {} flats", planes.len() - 2));
        }
        let (mut lo, mut hi) = ([0.0; 3], [0.0; 3]);
        for k in 0..3 {
            (lo[k], hi[k]) = if k == along {
                ends
            } else {
                (at[k] - st.radius, at[k] + st.radius)
            };
        }
        Ok(Shape {
            round,
            planes,
            lo,
            hi,
        })
    }

    pub fn moved(&self, f: &Frame) -> Shape {
        let (lo, hi) = f.boxed(self.lo, self.hi);
        Shape {
            round: self.round.map(|(p, a, r)| (f.at(p), f.dir(a), r)),
            planes: self
                .planes
                .iter()
                .map(|q| {
                    let n = f.dir([q[0], q[1], q[2]]);
                    [n[0], n[1], n[2], q[3] + dot(n, f.t)]
                })
                .collect(),
            lo,
            hi,
        }
    }

    /// Whether a point is in it.
    pub fn holds(&self, p: [f64; 3]) -> bool {
        self.planes
            .iter()
            .all(|q| dot([q[0], q[1], q[2]], p) <= q[3])
            && self.round.is_none_or(|(at, ax, r)| {
                let w = sub(p, at);
                norm(sub(w, mul(ax, dot(w, ax)))) <= r
            })
    }

    /// Where the ray `o + t d` (`d` unit) enters it and leaves it, and its outward normal where
    /// it enters.
    pub fn span(&self, o: [f64; 3], d: [f64; 3]) -> Option<(f64, f64, [f64; 3])> {
        let (mut t0, mut t1) = (f64::NEG_INFINITY, f64::INFINITY);
        let mut n0 = [0.0; 3];
        if let Some((at, ax, r)) = self.round {
            let w = sub(o, at);
            let (wp, dp) = (sub(w, mul(ax, dot(w, ax))), sub(d, mul(ax, dot(d, ax))));
            let a = dot(dp, dp);
            let b = dot(wp, dp);
            let c = dot(wp, wp) - r * r;
            if a < 1e-14 {
                if c > 0.0 {
                    return None;
                }
            } else {
                let disc = b * b - a * c;
                if disc < 0.0 {
                    return None;
                }
                let q = disc.sqrt();
                t0 = (-b - q) / a;
                t1 = (-b + q) / a;
                n0 = unit(add(wp, mul(dp, t0)));
            }
        }
        for q in &self.planes {
            let n = [q[0], q[1], q[2]];
            let (nd, side) = (dot(n, d), q[3] - dot(n, o));
            if nd.abs() < 1e-14 {
                if side < 0.0 {
                    return None;
                }
                continue;
            }
            let t = side / nd;
            if nd < 0.0 {
                if t > t0 {
                    t0 = t;
                    n0 = n;
                }
            } else {
                t1 = t1.min(t);
            }
        }
        (t0 < t1).then_some((t0, t1, n0))
    }

    /// The furthest any of it is from the A axis (X), at most.
    fn round_x(&self) -> f64 {
        if let Some((p, a, r)) = self.round {
            if a[0].abs() > 1.0 - 1e-12 {
                return r + (p[1] * p[1] + p[2] * p[2]).sqrt();
            }
        }
        let y = self.lo[1].abs().max(self.hi[1].abs());
        let z = self.lo[2].abs().max(self.hi[2].abs());
        (y * y + z * z).sqrt()
    }
}

/// Where a tool is of any use: near the stock.
#[derive(Clone, Copy, Debug)]
pub enum Near {
    /// Round the A axis, X from and to.
    Bar {
        radius: f64,
        x0: f64,
        x1: f64,
    },
    Box {
        lo: [f64; 3],
        hi: [f64; 3],
    },
}

impl Near {
    /// Where the line `tip + s dir` last is within `r` of it (about), or None.
    fn exit(&self, tip: [f64; 3], dir: [f64; 3], r: f64) -> Option<f64> {
        match self {
            Near::Bar { radius, .. } => exit_along(tip, dir, radius + r),
            Near::Box { lo, hi } => {
                let (mut s0, mut s1) = (f64::NEG_INFINITY, f64::INFINITY);
                for k in 0..3 {
                    let (l, h) = (lo[k] - r - tip[k], hi[k] + r - tip[k]);
                    if dir[k].abs() < 1e-12 {
                        if l > 0.0 || h < 0.0 {
                            return None;
                        }
                        continue;
                    }
                    let (a, b) = (l / dir[k], h / dir[k]);
                    s0 = s0.max(a.min(b));
                    s1 = s1.min(a.max(b));
                }
                (s0 <= s1).then_some(s1)
            }
        }
    }
    fn radius(&self) -> f64 {
        match self {
            Near::Bar { radius, .. } => *radius,
            Near::Box { lo, hi } => norm([0, 1, 2].map(|k| lo[k].abs().max(hi[k].abs()))),
        }
    }
    fn x(&self) -> (f64, f64) {
        match self {
            Near::Bar { x0, x1, .. } => (*x0, *x1),
            Near::Box { lo, hi } => (lo[0], hi[0]),
        }
    }
}

/// A tool moved in a straight line, its axis held, in the part's frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Piece {
    /// The tip where it starts.
    pub p: [f64; 3],
    /// Its move.
    pub v: [f64; 3],
    /// The tool's axis (tip to shank, unit).
    pub a: [f64; 3],
    /// How much of the tool (from its tip) can reach the bar.
    pub len: f64,
    /// Its tool, an index into [`Scene::tools`].
    pub tool: u16,
    /// The operation cutting (its tag: id + 1).
    pub op: u16,
    /// The playback's segment it is part of.
    pub seg: u32,
    /// A piece that turns: its motion exactly (then `p`, `v` and `a` are its chord, for show).
    pub turn: Option<Turn>,
    /// What its coordinates are turned and moved by ([`Scene::frames`]; 0: nothing).
    pub frame: u8,
}

/// A turning piece's motion: the machine's tip from `m0` by `dm` and A from `a0` by `da`
/// (radians), both linear in the piece's parameter, as the machine moves; looked at in
/// `samples` poses, as many as keep the tool within [`TOL`] between them (see [`span_at`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Turn {
    pub m0: [f64; 3],
    pub dm: [f64; 3],
    pub a0: f64,
    pub da: f64,
    pub samples: u32,
    /// How fast (mm per the piece's parameter) any point of its tool within the bar moves at
    /// most.
    pub speed: f64,
}

impl Turn {
    /// The tool's tip and axis (part frame) at `f` (0 to 1) along the piece.
    pub fn at(&self, f: f64) -> ([f64; 3], [f64; 3]) {
        let m = add(self.m0, mul(self.dm, f));
        let (s, c) = (-(self.a0 + self.da * f)).sin_cos();
        (
            [m[0], c * m[1] - s * m[2], s * m[1] + c * m[2]],
            [0.0, -s, c],
        )
    }
}

/// A node of the hierarchy: its box, and its children (`count` 0: at `first` and `first + 1`)
/// or its pieces (`count` of them from `first`), the first segment under it, and the node a walk
/// looks at after this one's subtree (`skip`, [`NO_NODE`]: none; children second first). A walk
/// with these needs no stack: where it is, is one number (the GPU keeps it for a ray stopped mid-walk).
#[derive(Clone, Copy, Debug)]
pub struct Node {
    pub lo: [f32; 3],
    pub hi: [f32; 3],
    pub first: u32,
    pub count: u32,
    pub min_seg: u32,
    pub skip: u32,
}

/// No node: the end of a walk ([`Node::skip`]).
pub const NO_NODE: u32 = u32::MAX;

/// The stock and the pieces that cut it.
pub struct Scene {
    pub shape: Shape,
    /// What pieces' coordinates are turned and moved by (the first: nothing).
    pub frames: Vec<Frame>,
    /// The segments before the playback's first: 1 where a setup before cut the stock (its pieces
    /// are of segment 0, the playback's from 1), else 0.
    pub base: u32,
    pub tools: Vec<Solid>,
    pub pieces: Vec<Piece>,
    pub nodes: Vec<Node>,
    /// The hierarchy's leaves' boxes: each a stretch of a piece's tool ([`piece_boxes`]), the
    /// piece's index.
    pub prims: Vec<u32>,
}

pub(crate) fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn add(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn mul(a: [f64; 3], k: f64) -> [f64; 3] {
    [a[0] * k, a[1] * k, a[2] * k]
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
fn unit(a: [f64; 3]) -> [f64; 3] {
    let l = norm(a);
    if l > 0.0 {
        mul(a, 1.0 / l)
    } else {
        a
    }
}

/// Where the line `tip + s dir` leaves the cylinder of radius `rc` round X (the largest `s`
/// inside it), or None when it never is inside.
fn exit_along(tip: [f64; 3], dir: [f64; 3], rc: f64) -> Option<f64> {
    let (py, pz, dy, dz) = (tip[1], tip[2], dir[1], dir[2]);
    let a = dy * dy + dz * dz;
    let c = py * py + pz * pz - rc * rc;
    if a < 1e-12 {
        return (c <= 0.0).then_some(f64::INFINITY);
    }
    let b = py * dy + pz * dz;
    let disc = b * b - a * c;
    if disc < 0.0 {
        return None;
    }
    Some((-b + disc.sqrt()) / a)
}

/// How much of a tool of radius `r` moved from `tip` by `v` along `dir` can reach the stock:
/// the furthest its axis is near it, anywhere along the move (None: nowhere).
fn reach(near: &Near, tip: [f64; 3], v: [f64; 3], dir: [f64; 3], r: f64) -> Option<f64> {
    let at = |f: f64| near.exit(add(tip, mul(v, f)), dir, r);
    // (the set of (f, s) inside is convex: the furthest s concave in f, its maximum found by a
    // golden search where the ends do not hold it)
    let mut best = [0.0, 0.5, 1.0]
        .iter()
        .filter_map(|&f| at(f))
        .fold(f64::NEG_INFINITY, f64::max);
    let (mut lo, mut hi) = (0.0f64, 1.0f64);
    let g = 0.5 * (5f64.sqrt() - 1.0);
    let val = |f: f64| at(f).unwrap_or(f64::NEG_INFINITY);
    let (mut x1, mut x2) = (hi - g * (hi - lo), lo + g * (hi - lo));
    let (mut f1, mut f2) = (val(x1), val(x2));
    for _ in 0..48 {
        if f1 < f2 {
            lo = x1;
            x1 = x2;
            f1 = f2;
            x2 = lo + g * (hi - lo);
            f2 = val(x2);
        } else {
            hi = x2;
            x2 = x1;
            f2 = f1;
            x1 = hi - g * (hi - lo);
            f1 = val(x1);
        }
    }
    best = best.max(f1).max(f2);
    (best > f64::NEG_INFINITY).then_some(best)
}

/// The machine's tip and A (radians) a fraction `f` along a move from `from` (as
/// [`seg_at`] poses it).
fn machine_at(seg: &Segment, from: [f64; 3], f: f64) -> ([f64; 3], f64) {
    let p = [0, 1, 2].map(|k| from[k] + (seg.to[k] - from[k]) * f);
    match seg.index_a {
        Some(a) => (p, seg.a_from.map_or(a, |a0| a0 + (a - a0) * f).to_radians()),
        None => ([p[0], 0.0, p[1]], p[2].to_radians()),
    }
}

/// How far (mm) the tool moves between a turning piece's poses at most: what keeps a ray that
/// meets the tool between two of them from passing both by more than `tol` (a scallop of
/// `tol` on the tool's radius).
fn pose_step(t: &Solid, tol: f64) -> f64 {
    (8.0 * t.radius.max(0.05) * tol).sqrt()
}

/// The pieces of the cutting moves of `segs` (the playback's, in order) on a stock where `near`
/// says. `tool_of`: a tool number's solid.
pub fn pieces(
    near: &Near,
    segs: &[Segment],
    tool_of: &dyn Fn(u32) -> Option<Solid>,
    tol: f64,
) -> (Vec<Solid>, Vec<Piece>) {
    let (near_x0, near_x1) = near.x();
    let mut numbers: Vec<u32> = Vec::new();
    let mut tools: Vec<Solid> = Vec::new();
    let mut out = Vec::new();
    for (k, seg) in segs.iter().enumerate() {
        if seg.rapid {
            continue;
        }
        let (Some(from), Some(n)) = (seg.from, seg.tool) else {
            continue;
        };
        let ti = match numbers.iter().position(|&m| m == n) {
            Some(i) => i,
            None => match tool_of(n) {
                Some(t) => {
                    numbers.push(n);
                    tools.push(t);
                    tools.len() - 1
                }
                None => continue,
            },
        };
        let t = tools[ti];
        let rc = near.radius() + t.radius;
        // (how far it turns: a rotary move's A, a turning pose's)
        let turn = match seg.index_a {
            Some(a) => seg.a_from.map_or(0.0, |a0| (a - a0).to_radians().abs()),
            None => (seg.to[2] - from[2]).to_radians().abs(),
        };
        let at = |f: f64| seg_at(seg, from, f);
        if turn <= 1e-12 {
            // straight, its axis held: exact as it is (in parts, the hierarchy's boxes tight)
            let (p0, a) = at(0.0);
            let (p1, _) = at(1.0);
            let v = sub(p1, p0);
            let parts =
                ((norm(v) / (MAX_LEN_DIAMETERS * 2.0 * t.radius).max(0.5)).ceil() as usize).max(1);
            for j in 0..parts {
                let p = add(p0, mul(v, j as f64 / parts as f64));
                let w = mul(v, 1.0 / parts as f64);
                let Some(r) = reach(near, p, w, a, t.radius) else {
                    continue;
                };
                if r < 0.0 {
                    continue;
                }
                let len = r.min(t.height);
                let lo = p[0].min(p[0] + w[0]) - t.radius - len;
                let hi = p[0].max(p[0] + w[0]) + t.radius + len;
                if hi < near_x0 || lo > near_x1 {
                    continue;
                }
                out.push(Piece {
                    p,
                    v: w,
                    a,
                    len,
                    tool: ti as u16,
                    op: seg.op,
                    seg: k as u32,
                    turn: None,
                    frame: 0,
                });
            }
            continue;
        }
        // turning: pieces of at most 2 degrees and a dozen poses, each pose at most
        // `pose_step` from the next for every point of the tool within the bar
        let (m0, a0) = machine_at(seg, from, 0.0);
        let (m1, a1) = machine_at(seg, from, 1.0);
        let speed = norm(sub(m1, m0)) + rc * (a1 - a0).abs();
        let step = pose_step(&t, tol);
        let np = ((speed / (11.0 * step)).ceil() as usize)
            .max((turn.to_degrees() / 2.0).ceil() as usize)
            .clamp(1, 1 << 20);
        for i in 0..np {
            let (f0, f1) = (i as f64 / np as f64, (i + 1) as f64 / np as f64);
            let (pm0, pa0) = machine_at(seg, from, f0);
            let (pm1, pa1) = machine_at(seg, from, f1);
            let samples = ((speed / np as f64 / step).ceil() as u32 + 1).clamp(3, 16);
            let dm = sub(pm1, pm0);
            let tr = Turn {
                m0: pm0,
                dm,
                a0: pa0,
                da: pa1 - pa0,
                samples,
                speed: norm(dm) + (rc + norm(dm)) * (pa1 - pa0).abs(),
            };
            // the tool's reach into the bar at its poses (and a pose's step more)
            let mut len = f64::NEG_INFINITY;
            for j in 0..=8 {
                let (tip, dir) = tr.at(j as f64 / 8.0);
                if let Some(e) = near.exit(tip, dir, t.radius) {
                    len = len.max(e);
                }
            }
            if len == f64::NEG_INFINITY {
                // (a turn that never comes near the bar at its poses: a pose's step from it at
                // most, so the bar further than that: nothing cut)
                let near = (0..=8).any(|j| {
                    let (tip, dir) = tr.at(j as f64 / 8.0);
                    near.exit(tip, dir, t.radius + speed / np as f64 / 8.0)
                        .is_some()
                });
                if !near {
                    continue;
                }
                len = 0.0;
            }
            let len = (len + speed / np as f64 / 8.0).min(t.height);
            if len < 0.0 {
                continue;
            }
            let (p0, d0) = tr.at(0.0);
            let (p1, d1) = tr.at(1.0);
            out.push(Piece {
                p: p0,
                v: sub(p1, p0),
                a: unit(add(d0, d1)),
                len,
                tool: ti as u16,
                op: seg.op,
                seg: k as u32,
                turn: Some(tr),
                frame: 0,
            });
        }
    }
    (tools, out)
}

/// A static tool's box.
fn tool_box(t: &Solid, tip: [f64; 3], a: [f64; 3], len: f64) -> ([f64; 3], [f64; 3]) {
    let len = len.max(2.0 * t.ball_radius());
    let top = add(tip, mul(a, len));
    let mut lo = [0.0; 3];
    let mut hi = [0.0; 3];
    for k in 0..3 {
        let e = t.radius * (1.0 - a[k] * a[k]).max(0.0).sqrt();
        lo[k] = tip[k].min(top[k]) - e;
        hi[k] = tip[k].max(top[k]) + e;
    }
    (lo, hi)
}

/// A piece's box.
pub fn piece_box(pc: &Piece, t: &Solid) -> ([f64; 3], [f64; 3]) {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    let mut grow = |b: ([f64; 3], [f64; 3]), m: f64| {
        for k in 0..3 {
            lo[k] = lo[k].min(b.0[k] - m);
            hi[k] = hi[k].max(b.1[k] + m);
        }
    };
    match pc.turn {
        None => {
            grow(tool_box(t, pc.p, pc.a, pc.len), 0.0);
            grow(tool_box(t, add(pc.p, pc.v), pc.a, pc.len), 0.0);
        }
        Some(tr) => {
            // (its poses 1/32 apart, each grown by how far any of its points goes before the next)
            let n = 32;
            let (m0, _) = tr.at(0.0);
            let reach = norm(m0) + pc.len + 2.0 * t.radius;
            let m = (norm(tr.dm) + reach * tr.da.abs()) / n as f64;
            for j in 0..=n {
                let (tip, a) = tr.at(j as f64 / n as f64);
                grow(tool_box(t, tip, a, pc.len), m);
            }
        }
    }
    (lo, hi)
}

/// The box of a stretch of a tool from `z0` to `z1` along its axis `a` from `tip`.
fn chunk_box(tip: [f64; 3], a: [f64; 3], z0: f64, z1: f64, r: f64) -> ([f64; 3], [f64; 3]) {
    let (p, q) = (add(tip, mul(a, z0)), add(tip, mul(a, z1)));
    let mut lo = [0.0; 3];
    let mut hi = [0.0; 3];
    for k in 0..3 {
        let e = r * (1.0 - a[k] * a[k]).max(0.0).sqrt();
        lo[k] = p[k].min(q[k]) - e;
        hi[k] = p[k].max(q[k]) + e;
    }
    (lo, hi)
}

/// A piece's boxes: one for each stretch of its tool along its axis, at most this long (tool
/// radii) each. A point in the air under many passes is in few of them: the tall boxes of
/// whole tools (shanks leaning over a channel) held it in hundreds.
const CHUNK_RADII: f64 = 2.0;

pub fn piece_boxes(pc: &Piece, t: &Solid) -> Vec<([f64; 3], [f64; 3])> {
    let top = pc.len.max(2.0 * t.ball_radius());
    let step = (CHUNK_RADII * t.radius).max(0.5);
    let k = ((top / step).ceil() as usize).max(1);
    let zs: Vec<(f64, f64)> = (0..k)
        .map(|i| (top * i as f64 / k as f64, top * (i + 1) as f64 / k as f64))
        .collect();
    let mut out = Vec::with_capacity(k);
    for &(z0, z1) in &zs {
        let mut lo = [f64::INFINITY; 3];
        let mut hi = [f64::NEG_INFINITY; 3];
        let mut grow = |b: ([f64; 3], [f64; 3]), m: f64| {
            for k in 0..3 {
                lo[k] = lo[k].min(b.0[k] - m);
                hi[k] = hi[k].max(b.1[k] + m);
            }
        };
        match pc.turn {
            None => {
                grow(chunk_box(pc.p, pc.a, z0, z1, t.radius), 0.0);
                grow(chunk_box(add(pc.p, pc.v), pc.a, z0, z1, t.radius), 0.0);
            }
            Some(tr) => {
                let n = 32;
                let (m0, _) = tr.at(0.0);
                let reach = norm(m0) + top + 2.0 * t.radius;
                let m = (norm(tr.dm) + reach * tr.da.abs()) / n as f64;
                for j in 0..=n {
                    let (tip, a) = tr.at(j as f64 / n as f64);
                    grow(chunk_box(tip, a, z0, z1, t.radius), m);
                }
            }
        }
        out.push((lo, hi));
    }
    out
}

/// What cut a stock before it was carried into a job: the setup before, its programs, and how it
/// goes on.
pub struct Before {
    pub job: Job,
    pub toolpaths: std::sync::Arc<Vec<Toolpath>>,
    pub carry: crate::job::Carry,
}

impl std::fmt::Debug for Before {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "Before({:?})", self.carry)
    }
}

impl PartialEq for Before {
    fn eq(&self, o: &Before) -> bool {
        self.carry == o.carry && self.job == o.job
    }
}

/// A stock's shape, the tools and pieces that cut it, and the frames they are in.
struct Cut {
    shape: Shape,
    frames: Vec<Frame>,
    base: u32,
    tools: Vec<Solid>,
    pieces: Vec<Piece>,
}

/// A job's stock and what cuts it: the setups before it whose stock it goes on from too.
fn cut_of(job: &Job, tps: &[Toolpath]) -> Result<Cut, String> {
    let mut c = match &job.before {
        Some(b) => {
            let mut c = cut_of(&b.job, &b.toolpaths)?;
            let f = Frame::of_carry(&b.carry);
            c.shape = c.shape.moved(&f);
            let mut frames = vec![Frame::HERE];
            frames.extend(c.frames.iter().map(|g| f.after(g)));
            c.frames = frames;
            for p in &mut c.pieces {
                p.seg = 0;
                p.op = 0;
                if p.turn.is_some() {
                    // (a piece that turns turns about its own setup's A)
                    p.frame += 1;
                } else {
                    p.p = f.at(p.p);
                    p.v = f.dir(p.v);
                    p.a = f.dir(p.a);
                }
            }
            c.base = 1;
            c
        }
        None if job.carried.is_some() => {
            return Err("a stock carried in, its cuts not known".into())
        }
        None => Cut {
            shape: Shape::of_job(job)?,
            frames: vec![Frame::HERE],
            base: 0,
            tools: Vec::new(),
            pieces: Vec::new(),
        },
    };
    let (tools, pieces) = if job.stock_box.is_some() {
        let near = Near::Box {
            lo: c.shape.lo,
            hi: c.shape.hi,
        };
        pieces(
            &near,
            &crate::sim3::segments3(tps),
            &|t| {
                let cutter = crate::tool_cutter(job, t)?;
                Some(Solid::of_cutter(&cutter))
            },
            TOL,
        )
    } else {
        let near = Near::Bar {
            radius: c.shape.round_x(),
            x0: c.shape.lo[0],
            x1: c.shape.hi[0],
        };
        pieces(
            &near,
            &crate::sim::segments(tps),
            &|t| crate::left3d::solid(job, t).map(Solid::from),
            TOL,
        )
    };
    let (nt, base) = (c.tools.len() as u16, c.base);
    c.tools.extend(tools);
    c.pieces.extend(pieces.into_iter().map(|p| Piece {
        tool: p.tool + nt,
        seg: p.seg + base,
        ..p
    }));
    if c.tools.len() > MOST_TOOLS || c.frames.len() > MOST_FRAMES {
        return Err("more tools or setups than the exact view takes".into());
    }
    Ok(c)
}

impl Scene {
    pub fn new(shape: Shape, tools: Vec<Solid>, pieces: Vec<Piece>) -> Scene {
        let mut s = Scene {
            shape,
            frames: vec![Frame::HERE],
            base: 0,
            tools,
            pieces,
            nodes: Vec::new(),
            prims: Vec::new(),
        };
        s.build();
        s
    }

    /// A round bar and the cutting moves of `segs`.
    pub fn of(
        radius: f64,
        length: f64,
        segs: &[Segment],
        tool_of: &dyn Fn(u32) -> Option<ToolSolid>,
    ) -> Scene {
        let near = Near::Bar {
            radius,
            x0: -length,
            x1: 0.0,
        };
        let (tools, pieces) = pieces(&near, segs, &|t| tool_of(t).map(Solid::from), TOL);
        Scene::new(Shape::bar(radius, length), tools, pieces)
    }

    /// A job's stock (a bar, a block, or what the setup before left) and its programs' moves.
    pub fn of_job(job: &Job, tps: &[Toolpath]) -> Result<Scene, String> {
        let c = cut_of(job, tps)?;
        let mut s = Scene {
            shape: c.shape,
            frames: c.frames,
            base: c.base,
            tools: c.tools,
            pieces: c.pieces,
            nodes: Vec::new(),
            prims: Vec::new(),
        };
        s.build();
        Ok(s)
    }

    /// [`Scene::of_packed`]'s pieces on a stock as [`Scene::stock_json`] says it, with the hierarchy
    /// over them again: to cast in, and to mesh ([`crate::exact_mesh`]).
    pub fn of_packed_stock(
        stock: &serde_json::Value,
        tools: &[[f64; 4]],
        packed: &[f32],
    ) -> Result<Scene, String> {
        let get = |k: &str| serde_json::from_value(stock[k].clone()).map_err(|e| e.to_string());
        let (lo, hi): ([f64; 3], [f64; 3]) = (
            get("lo")?,
            serde_json::from_value(stock["hi"].clone()).map_err(|e| e.to_string())?,
        );
        let err = |e: serde_json::Error| e.to_string();
        let planes = serde_json::from_value(stock["planes"].clone()).map_err(err)?;
        let round = serde_json::from_value(stock["round"].clone()).map_err(err)?;
        let frames: Vec<[f64; 12]> =
            serde_json::from_value(stock["frames"].clone()).map_err(err)?;
        let frames = frames
            .iter()
            .map(|f| Frame {
                r: [0, 1, 2].map(|i| [f[3 * i], f[3 * i + 1], f[3 * i + 2]]),
                t: [f[9], f[10], f[11]],
            })
            .collect();
        let mut s = Scene::of_packed(lo, hi, frames, tools, packed);
        s.shape = Shape {
            round,
            planes,
            lo,
            hi,
        };
        s.base = stock["base"].as_u64().unwrap_or(0) as u32;
        s.build();
        Ok(s)
    }

    /// A piece's boxes ([`piece_boxes`]) where it is.
    pub fn boxes(&self, pc: &Piece) -> Vec<([f64; 3], [f64; 3])> {
        let mut b = piece_boxes(pc, &self.tools[pc.tool as usize]);
        if pc.frame > 0 {
            let f = &self.frames[pc.frame as usize];
            for (lo, hi) in &mut b {
                (*lo, *hi) = f.boxed(*lo, *hi);
            }
        }
        b
    }

    /// [`holds`], of a piece where it is.
    pub fn held(&self, pc: &Piece, x: [f64; 3], eps: f64) -> Option<f64> {
        let x = if pc.frame == 0 {
            x
        } else {
            self.frames[pc.frame as usize].back(x)
        };
        holds(pc, &self.tools[pc.tool as usize], x, eps)
    }

    /// The hierarchy: binned surface-area splits, at most 4 pieces a leaf.
    fn build(&mut self) {
        let mut boxes: Vec<([f64; 3], [f64; 3])> = Vec::new();
        let mut owner: Vec<u32> = Vec::new();
        for (i, p) in self.pieces.iter().enumerate() {
            for b in self.boxes(p) {
                boxes.push(b);
                owner.push(i as u32);
            }
        }
        let n = boxes.len();
        let mut idx: Vec<u32> = (0..n as u32).collect();
        let mut nodes: Vec<Node> = Vec::with_capacity(2 * n / 2 + 1);
        nodes.push(Node {
            lo: [0.0; 3],
            hi: [0.0; 3],
            first: 0,
            count: 0,
            min_seg: 0,
            skip: NO_NODE,
        });
        // (start, end, node)
        let mut stack = vec![(0usize, n, 0usize)];
        while let Some((s, e, ni)) = stack.pop() {
            let mut lo = [f64::INFINITY; 3];
            let mut hi = [f64::NEG_INFINITY; 3];
            let mut clo = [f64::INFINITY; 3];
            let mut chi = [f64::NEG_INFINITY; 3];
            let mut min_seg = u32::MAX;
            for &i in &idx[s..e] {
                let (l, h) = boxes[i as usize];
                for k in 0..3 {
                    lo[k] = lo[k].min(l[k]);
                    hi[k] = hi[k].max(h[k]);
                    let c = 0.5 * (l[k] + h[k]);
                    clo[k] = clo[k].min(c);
                    chi[k] = chi[k].max(c);
                }
                min_seg = min_seg.min(self.pieces[owner[i as usize] as usize].seg);
            }
            let f = |x: f64, down: bool| {
                let y = x as f32;
                // (rounded outward: a box never smaller than its pieces')
                if down && (y as f64) > x {
                    f32::from_bits(if y > 0.0 {
                        y.to_bits() - 1
                    } else {
                        y.to_bits() + 1
                    })
                } else if !down && (y as f64) < x {
                    f32::from_bits(if y >= 0.0 {
                        y.to_bits() + 1
                    } else {
                        y.to_bits() - 1
                    })
                } else {
                    y
                }
            };
            nodes[ni].lo = [f(lo[0], true), f(lo[1], true), f(lo[2], true)];
            nodes[ni].hi = [f(hi[0], false), f(hi[1], false), f(hi[2], false)];
            nodes[ni].min_seg = if e > s { min_seg } else { 0 };
            let count = e - s;
            if count <= 4 {
                nodes[ni].first = s as u32;
                nodes[ni].count = count as u32;
                continue;
            }
            // binned SAH on the centroids
            const B: usize = 16;
            let mut best = (f64::INFINITY, 0usize, 0usize);
            let area = |l: [f64; 3], h: [f64; 3]| {
                let d = [h[0] - l[0], h[1] - l[1], h[2] - l[2]];
                if d[0] < 0.0 {
                    0.0
                } else {
                    d[0] * d[1] + d[1] * d[2] + d[2] * d[0]
                }
            };
            for ax in 0..3 {
                let ext = chi[ax] - clo[ax];
                if ext <= 1e-12 {
                    continue;
                }
                let mut bl = [([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]); B];
                let mut bc = [0usize; B];
                for &i in &idx[s..e] {
                    let (l, h) = boxes[i as usize];
                    let c = 0.5 * (l[ax] + h[ax]);
                    let b = (((c - clo[ax]) / ext) * B as f64).min(B as f64 - 1.0) as usize;
                    bc[b] += 1;
                    for k in 0..3 {
                        bl[b].0[k] = bl[b].0[k].min(l[k]);
                        bl[b].1[k] = bl[b].1[k].max(h[k]);
                    }
                }
                let mut right = [(0.0f64, 0usize); B];
                let (mut rl, mut rh, mut rc) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3], 0usize);
                for b in (1..B).rev() {
                    rc += bc[b];
                    for k in 0..3 {
                        rl[k] = rl[k].min(bl[b].0[k]);
                        rh[k] = rh[k].max(bl[b].1[k]);
                    }
                    right[b] = (area(rl, rh), rc);
                }
                let (mut ll, mut lh, mut lc) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3], 0usize);
                for b in 0..B - 1 {
                    lc += bc[b];
                    for k in 0..3 {
                        ll[k] = ll[k].min(bl[b].0[k]);
                        lh[k] = lh[k].max(bl[b].1[k]);
                    }
                    let (ra, rcn) = right[b + 1];
                    if lc == 0 || rcn == 0 {
                        continue;
                    }
                    let cost = area(ll, lh) * lc as f64 + ra * rcn as f64;
                    if cost < best.0 {
                        best = (cost, ax, b + 1);
                    }
                }
            }
            let mid = if best.0.is_finite() {
                let (ax, b) = (best.1, best.2);
                let ext = chi[ax] - clo[ax];
                let split = clo[ax] + ext * b as f64 / B as f64;
                let slice = &mut idx[s..e];
                let mut i = 0;
                let mut j = slice.len();
                while i < j {
                    let (l, h) = boxes[slice[i] as usize];
                    if 0.5 * (l[ax] + h[ax]) < split {
                        i += 1;
                    } else {
                        j -= 1;
                        slice.swap(i, j);
                    }
                }
                s + i
            } else {
                s + count / 2
            };
            let mid = if mid == s || mid == e {
                s + count / 2
            } else {
                mid
            };
            let l = nodes.len();
            nodes[ni].first = l as u32;
            nodes[ni].count = 0;
            for _ in 0..2 {
                nodes.push(Node {
                    lo: [0.0; 3],
                    hi: [0.0; 3],
                    first: 0,
                    count: 0,
                    min_seg: 0,
                    skip: NO_NODE,
                });
            }
            stack.push((s, mid, l));
            stack.push((mid, e, l + 1));
        }
        // the pieces in the order the leaves first name them (near ones near in memory)
        let mut new_of = vec![u32::MAX; self.pieces.len()];
        let mut order: Vec<u32> = Vec::with_capacity(self.pieces.len());
        for &i in &idx {
            let o = owner[i as usize] as usize;
            if new_of[o] == u32::MAX {
                new_of[o] = order.len() as u32;
                order.push(o as u32);
            }
        }
        self.pieces = order.iter().map(|&o| self.pieces[o as usize]).collect();
        self.prims = idx
            .iter()
            .map(|&i| new_of[owner[i as usize] as usize])
            .collect();
        // (the walk's order: a node, then its second child's subtree, then its first's, then on)
        for ni in 0..nodes.len() {
            if nodes[ni].count == 0 && nodes[ni].first > 0 {
                let c = nodes[ni].first as usize;
                nodes[c + 1].skip = c as u32;
                nodes[c].skip = nodes[ni].skip;
            }
        }
        self.nodes = nodes;
    }

    /// The stock as the page takes it: `lo`, `hi`, `planes`, `round` ([point, axis, radius] or
    /// null), and the `frames` (each 9 of its rotation, by rows, and 3 of its shift) and `base`.
    pub fn stock_json(&self) -> serde_json::Value {
        let frames: Vec<Vec<f64>> = self
            .frames
            .iter()
            .map(|f| f.r.iter().flatten().chain(&f.t).copied().collect())
            .collect();
        serde_json::json!({
            "lo": self.shape.lo,
            "hi": self.shape.hi,
            "planes": self.shape.planes,
            "round": self.shape.round,
            "frames": frames,
            "base": self.base,
        })
    }

    /// The scene as the GPU takes it (web/gpu/exact.js): the pieces, 16 floats each (tip, or a
    /// turning one's machine tip, and the tool's reach; its move, or the machine's, and its
    /// segment; its axis, or a turning one's A from (within one turn), A by and speed, and
    /// tool * 65536 + operation; its poses and 1 if it turns), the nodes, 12 each (box low
    /// corner and first child or prim; high corner and prims' count, 0 for two children; the
    /// first segment under it) and the prims (a piece's index each).
    pub fn packed(&self) -> (Vec<f32>, Vec<f32>, Vec<f32>) {
        let mut pieces: Vec<f32> = Vec::with_capacity(self.pieces.len() * 16);
        for pc in &self.pieces {
            let toolop = (pc.tool as u32 * 65536 + pc.op as u32) as f32;
            match pc.turn {
                None => pieces.extend_from_slice(&[
                    pc.p[0] as f32,
                    pc.p[1] as f32,
                    pc.p[2] as f32,
                    pc.len as f32,
                    pc.v[0] as f32,
                    pc.v[1] as f32,
                    pc.v[2] as f32,
                    pc.seg as f32,
                    pc.a[0] as f32,
                    pc.a[1] as f32,
                    pc.a[2] as f32,
                    toolop,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                ]),
                Some(tr) => pieces.extend_from_slice(&[
                    tr.m0[0] as f32,
                    tr.m0[1] as f32,
                    tr.m0[2] as f32,
                    pc.len as f32,
                    tr.dm[0] as f32,
                    tr.dm[1] as f32,
                    tr.dm[2] as f32,
                    pc.seg as f32,
                    tr.a0.rem_euclid(std::f64::consts::TAU) as f32,
                    tr.da as f32,
                    tr.speed as f32,
                    toolop,
                    tr.samples as f32,
                    1.0,
                    pc.frame as f32,
                    0.0,
                ]),
            }
        }
        let mut nodes: Vec<f32> = Vec::with_capacity(self.nodes.len() * 12);
        for nd in &self.nodes {
            nodes.extend_from_slice(&[
                nd.lo[0],
                nd.lo[1],
                nd.lo[2],
                nd.first as f32,
                nd.hi[0],
                nd.hi[1],
                nd.hi[2],
                nd.count as f32,
                nd.min_seg as f32,
                if nd.skip == NO_NODE {
                    -1.0
                } else {
                    nd.skip as f32
                },
                0.0,
                0.0,
            ]);
        }
        let prims = self.prims.iter().map(|&i| i as f32).collect();
        (pieces, nodes, prims)
    }

    /// Each of the `n` segments' box round its tools' sweeps (6 floats: low then high corner;
    /// a segment that cuts nothing has an empty box, low above high): where the stock changes
    /// when the playback plays it.
    pub fn seg_boxes(&self, n: usize) -> Vec<f32> {
        let mut b = vec![f32::INFINITY; n * 6];
        for k in 0..n {
            for c in 3..6 {
                b[6 * k + c] = f32::NEG_INFINITY;
            }
        }
        for pc in &self.pieces {
            let k = pc.seg.wrapping_sub(self.base) as usize;
            if k >= n {
                continue;
            }
            for (lo, hi) in self.boxes(pc) {
                for c in 0..3 {
                    b[6 * k + c] = b[6 * k + c].min(lo[c] as f32);
                    b[6 * k + 3 + c] = b[6 * k + 3 + c].max(hi[c] as f32);
                }
            }
        }
        b
    }

    /// Every piece (before segment `cutoff`) whose box holds `p`.
    pub fn query(&self, p: [f64; 3], cutoff: u32, f: &mut dyn FnMut(usize)) {
        if self.pieces.is_empty() {
            return;
        }
        let mut stack = vec![0usize];
        while let Some(ni) = stack.pop() {
            let nd = &self.nodes[ni];
            if nd.min_seg >= cutoff {
                continue;
            }
            if (0..3).any(|k| p[k] < nd.lo[k] as f64 || p[k] > nd.hi[k] as f64) {
                continue;
            }
            if nd.count == 0 {
                stack.push(nd.first as usize);
                stack.push(nd.first as usize + 1);
            } else {
                for k in nd.first..nd.first + nd.count {
                    let i = self.prims[k as usize] as usize;
                    if self.pieces[i].seg < cutoff {
                        f(i);
                    }
                }
            }
        }
    }

    /// A scene of [`Scene::packed`]'s pieces, in their 32 bits (no hierarchy: for its [`Grid`]);
    /// `tools`: each one's radius, 1 for a ball, its cone, a tapered ball's tip; `lo` to `hi`: a box
    /// round the stock.
    pub fn of_packed(
        lo: [f64; 3],
        hi: [f64; 3],
        frames: Vec<Frame>,
        tools: &[[f64; 4]],
        packed: &[f32],
    ) -> Scene {
        let tools = tools
            .iter()
            .map(|t| Solid {
                radius: t[0],
                ball: t[1] > 0.5,
                height: 0.0,
                cone: t[2],
                tip: t[3],
            })
            .collect();
        let pieces = packed
            .as_chunks::<16>()
            .0
            .iter()
            .map(|q| {
                let v = |k: usize| [0, 1, 2].map(|i| q[4 * k + i] as f64);
                let toolop = q[11] as u32;
                let turns = q[13] > 0.5;
                Piece {
                    p: v(0),
                    v: v(1),
                    a: v(2),
                    len: q[3] as f64,
                    tool: (toolop / 65536) as u16,
                    op: (toolop % 65536) as u16,
                    seg: q[7] as u32,
                    turn: turns.then(|| Turn {
                        m0: v(0),
                        dm: v(1),
                        a0: q[8] as f64,
                        da: q[9] as f64,
                        samples: q[12] as u32,
                        speed: q[10] as f64,
                    }),
                    frame: if turns { q[14] as u8 } else { 0 },
                }
            })
            .collect();
        Scene {
            shape: Shape::block(lo, hi),
            frames,
            base: 0,
            tools,
            pieces,
            nodes: Vec::new(),
            prims: Vec::new(),
        }
    }

    /// The cells of the bar known empty (see [`Grid`]), `h` mm wide, or as wide as keeps them to
    /// [`GRID_CELLS`].
    pub fn grid(&self, h: f64) -> Grid {
        let size = sub(self.shape.hi, self.shape.lo);
        let mut h = h.max(1e-3);
        let cells = |h: f64| (size[0] / h).ceil() * (size[1] / h).ceil() * (size[2] / h).ceil();
        while cells(h) > GRID_CELLS as f64 {
            h *= 1.1;
        }
        let n = size.map(|l| ((l / h).ceil() as usize).max(1));
        let lo = self.shape.lo;
        let mut first = vec![u32::MAX; n[0] * n[1] * n[2]];
        // (a cell is inside a pose of the tool where its middle is deeper in it than its corners
        // are far, and the hair the pictures' 32 bits may be off)
        let deep = 0.5 * 3f64.sqrt() * h + GRID_MARGIN;
        let mut order: Vec<usize> = (0..self.pieces.len()).collect();
        order.sort_by_key(|&i| (self.pieces[i].seg, i));
        for i in order {
            let pc = &self.pieces[i];
            let tool = &self.tools[pc.tool as usize];
            if tool.radius <= deep {
                continue;
            }
            let travel = pc.turn.map_or(norm(pc.v), |t| t.speed);
            let poses = (travel / h).ceil().clamp(1.0, 4096.0) as usize;
            for k in 0..=poses {
                let f = k as f64 / poses as f64;
                let (tip, a) = match &pc.turn {
                    Some(t) => t.at(f),
                    None => (add(pc.p, mul(pc.v, f)), pc.a),
                };
                let (tip, a) = if pc.frame > 0 {
                    let g = &self.frames[pc.frame as usize];
                    (g.at(tip), g.dir(a))
                } else {
                    (tip, a)
                };
                let (blo, bhi) = tool_box(tool, tip, a, pc.len);
                let at = |v: f64, c: usize, up: bool| -> i64 {
                    let q = (v - lo[c]) / h - 0.5;
                    if up {
                        q.floor() as i64
                    } else {
                        q.ceil() as i64
                    }
                };
                let range = |c: usize| {
                    (
                        at(blo[c], c, false).max(0),
                        at(bhi[c], c, true).min(n[c] as i64 - 1),
                    )
                };
                let (rx, ry, rz) = (range(0), range(1), range(2));
                for x in rx.0..=rx.1 {
                    for y in ry.0..=ry.1 {
                        let row = (x as usize * n[1] + y as usize) * n[2];
                        for z in rz.0..=rz.1 {
                            let cell = &mut first[row + z as usize];
                            if *cell != u32::MAX {
                                continue;
                            }
                            let m = [
                                lo[0] + (x as f64 + 0.5) * h,
                                lo[1] + (y as f64 + 0.5) * h,
                                lo[2] + (z as f64 + 0.5) * h,
                            ];
                            if sd_tool(tool, tip, a, pc.len, m) <= -deep {
                                *cell = pc.seg;
                            }
                        }
                    }
                }
            }
        }
        Grid { lo, h, n, first }
    }

    /// [`Scene::cast`], through the cells `grid` knows empty without looking at a piece.
    pub fn cast_through(
        &self,
        grid: Option<&Grid>,
        o: [f64; 3],
        d: [f64; 3],
        cutoff: u32,
    ) -> Option<Hit> {
        self.cast_from(grid, o, d, cutoff)
    }

    /// The ray's visible point on the stock cut up to segment `cutoff` (`d` unit): its `t`, the
    /// piece that cut it there (None: the bar's own surface) and its normal (towards the ray).
    pub fn cast(&self, o: [f64; 3], d: [f64; 3], cutoff: u32) -> Option<Hit> {
        self.cast_from(None, o, d, cutoff)
    }

    fn cast_from(&self, grid: Option<&Grid>, o: [f64; 3], d: [f64; 3], cutoff: u32) -> Option<Hit> {
        self.cast_counted(grid, o, d, cutoff, How::NEW, &mut Work::default())
    }

    /// [`Scene::cast_through`], marched as `how` says, its work added to `w`.
    #[doc(hidden)]
    pub fn cast_counted(
        &self,
        grid: Option<&Grid>,
        o: [f64; 3],
        d: [f64; 3],
        cutoff: u32,
        how: How,
        w: &mut Work,
    ) -> Option<Hit> {
        let (t0, t1, n0) = self.shape.span(o, d)?;
        let t0 = t0.max(0.0);
        if t0 >= t1 {
            return None;
        }
        let mut t = t0;
        let mut hit = Hit {
            t,
            piece: None,
            normal: n0,
            steps: 0,
            tests: [0; 2],
            colour: None,
        };
        let eps = 1e-9 * (1.0 + t0.abs());
        if how.single {
            // the pieces met so far and where each one's stretch of the ray ends
            let mut memo = Memo::new();
            loop {
                if let Some(g) = grid {
                    t = g.skip(o, d, t, t1, cutoff);
                    if t >= t1 {
                        return None;
                    }
                }
                hit.steps += 1;
                // one walk down the hierarchy at the ray's point, the point moved on as soon as a
                // piece holds it and the walk gone on from there; a walk in which nothing moves it
                // is the last (no stack: the nodes' skip links, as on the GPU)
                let mut moved = false;
                let before = w.nodes + w.tests + w.poses + w.spans;
                let mut ni = if self.nodes.is_empty() { NO_NODE } else { 0 };
                while ni != NO_NODE {
                    w.nodes += 1;
                    let nd = &self.nodes[ni as usize];
                    ni = nd.skip;
                    if nd.min_seg >= cutoff {
                        continue;
                    }
                    let p = add(o, mul(d, t));
                    if (0..3).any(|k| p[k] < nd.lo[k] as f64 || p[k] > nd.hi[k] as f64) {
                        continue;
                    }
                    if nd.count == 0 {
                        ni = nd.first + 1;
                        continue;
                    }
                    for k in nd.first..nd.first + nd.count {
                        let i = self.prims[k as usize] as usize;
                        let pc = &self.pieces[i];
                        if pc.seg >= cutoff {
                            continue;
                        }
                        let known = if how.memo { memo.get(i as u32) } else { None };
                        if known.is_some_and(|(b, _)| b <= t + eps) {
                            continue;
                        }
                        let p = add(o, mul(d, t));
                        hit.tests[pc.turn.is_some() as usize] += 1;
                        w.tests += 1;
                        let Some(f) = self.held_f(pc, p, eps, how.early, w) else {
                            continue;
                        };
                        let (b, n) = match known {
                            Some(k) => k,
                            None => {
                                let (b, n, keep) = self.stretch(pc, o, d, f, w);
                                if keep && how.memo {
                                    memo.put(i as u32, (b, n));
                                }
                                (b, n)
                            }
                        };
                        // (past the point by more than eps)
                        if b > t + eps {
                            t = b;
                            if t >= t1 {
                                return None;
                            }
                            hit.t = t;
                            hit.piece = Some(i);
                            hit.normal = mul(n, -1.0);
                            moved = true;
                            w.moves += 1;
                        }
                    }
                }
                let done = w.nodes + w.tests + w.poses + w.spans;
                w.look_max = w.look_max.max(done - before);
                w.looks += 1;
                if !moved || hit.steps > 100_000 {
                    break;
                }
            }
        } else {
            loop {
                if let Some(g) = grid {
                    t = g.skip(o, d, t, t1, cutoff);
                    if t >= t1 {
                        return None;
                    }
                }
                let p = add(o, mul(d, t));
                let mut best = t + eps;
                let mut found: Option<(usize, [f64; 3])> = None;
                let tests = &mut hit.tests;
                let x = p;
                let mut ww = Work::default();
                let mut nodes = 0u64;
                self.query_w(p, cutoff, &mut nodes, &mut |i| {
                    let pc = &self.pieces[i];
                    tests[pc.turn.is_some() as usize] += 1;
                    ww.tests += 1;
                    let ex = if how.whole {
                        self.held_f(pc, x, eps, how.early, &mut ww)
                            .map(|f| self.stretch(pc, o, d, f, &mut ww))
                            .map(|(b, n, _)| (b, n))
                    } else {
                        self.held_w(pc, x, eps, &mut ww)
                            .and_then(|f| self.exit_w(pc, o, d, f, &mut ww))
                    };
                    if let Some((exit, n)) = ex {
                        if exit > best {
                            best = exit;
                            found = Some((i, n));
                        }
                    }
                });
                w.nodes += nodes;
                w.tests += ww.tests;
                w.poses += ww.poses;
                w.spans += ww.spans;
                hit.steps += 1;
                match found {
                    None => break,
                    Some((i, n)) => {
                        t = best;
                        if t >= t1 {
                            return None;
                        }
                        hit.t = t;
                        hit.piece = Some(i);
                        hit.normal = mul(n, -1.0);
                    }
                }
                if hit.steps > 100_000 {
                    break;
                }
            }
        }
        // its colour: the first operation to have cut within COLOUR_DEPTH of the surface there
        // (a later one taking a few µm more off the same surface leaves it the earlier's: two
        // finishes on one face were specks of both)
        hit.colour = hit.piece;
        if let Some(i0) = hit.piece {
            let x = add(add(o, mul(d, hit.t)), mul(hit.normal, COLOUR_DEPTH));
            let mut first = self.pieces[i0].seg;
            let mut ww = Work::default();
            let mut nodes = 0u64;
            self.query_w(x, cutoff, &mut nodes, &mut |i| {
                let pc = &self.pieces[i];
                if pc.seg < first {
                    ww.tests += 1;
                    if self.held_f(pc, x, eps, how.early, &mut ww).is_some() {
                        first = pc.seg;
                        hit.colour = Some(i);
                    }
                }
            });
            w.nodes += nodes;
            w.tests += ww.tests;
            w.poses += ww.poses;
            w.spans += ww.spans;
            w.look_max = w.look_max.max(nodes + ww.tests + ww.poses + ww.spans);
            w.looks += 1;
        }
        Some(hit)
    }

    /// [`Scene::query`], its nodes counted.
    fn query_w(&self, p: [f64; 3], cutoff: u32, nodes: &mut u64, f: &mut dyn FnMut(usize)) {
        if self.pieces.is_empty() {
            return;
        }
        let mut stack = vec![0usize];
        while let Some(ni) = stack.pop() {
            *nodes += 1;
            let nd = &self.nodes[ni];
            if nd.min_seg >= cutoff {
                continue;
            }
            if (0..3).any(|k| p[k] < nd.lo[k] as f64 || p[k] > nd.hi[k] as f64) {
                continue;
            }
            if nd.count == 0 {
                stack.push(nd.first as usize);
                stack.push(nd.first as usize + 1);
            } else {
                for k in nd.first..nd.first + nd.count {
                    let i = self.prims[k as usize] as usize;
                    if self.pieces[i].seg < cutoff {
                        f(i);
                    }
                }
            }
        }
    }

    /// [`holds`] where the piece is, counted.
    fn held_w(&self, pc: &Piece, x: [f64; 3], eps: f64, w: &mut Work) -> Option<f64> {
        let x = if pc.frame == 0 {
            x
        } else {
            self.frames[pc.frame as usize].back(x)
        };
        holds_w(pc, &self.tools[pc.tool as usize], x, eps, w)
    }

    /// Whether the piece holds `x` (as [`holds`] says), and the pose it is held at (`early`:
    /// the first pose that holds it, else the deepest place near the nearest pose).
    fn held_f(&self, pc: &Piece, x: [f64; 3], eps: f64, early: bool, w: &mut Work) -> Option<f64> {
        if !early {
            return self.held_w(pc, x, eps, w);
        }
        let x = if pc.frame == 0 {
            x
        } else {
            self.frames[pc.frame as usize].back(x)
        };
        holds_early(pc, &self.tools[pc.tool as usize], x, eps, w)
    }

    /// [`exit_from`] where the piece is, counted.
    fn exit_w(
        &self,
        pc: &Piece,
        o: [f64; 3],
        d: [f64; 3],
        f: f64,
        w: &mut Work,
    ) -> Option<(f64, [f64; 3])> {
        let tool = &self.tools[pc.tool as usize];
        if pc.frame == 0 {
            return exit_from_w(pc, tool, o, d, f, w);
        }
        let g = &self.frames[pc.frame as usize];
        let (t, n) = exit_from_w(pc, tool, g.back(o), g.back_dir(d), f, w)?;
        Some((t, g.dir(n)))
    }

    /// Where the ray leaves the piece's volume, from a point of the ray the piece holds at pose
    /// `f`: [`stretch_end`]; and whether that holds for any point of the ray it holds (to keep).
    fn stretch(
        &self,
        pc: &Piece,
        o: [f64; 3],
        d: [f64; 3],
        f: f64,
        w: &mut Work,
    ) -> (f64, [f64; 3], bool) {
        let tool = &self.tools[pc.tool as usize];
        let (o2, d2, g) = if pc.frame == 0 {
            (o, d, None)
        } else {
            let g = &self.frames[pc.frame as usize];
            (g.back(o), g.back_dir(d), Some(g))
        };
        let r = stretch_end(pc, tool, o2, d2, f, w).unwrap_or((f64::NEG_INFINITY, [0.0; 3], false));
        (r.0, g.map_or(r.1, |g| g.dir(r.1)), r.2)
    }
}

/// The most cells a [`Grid`] has (each 4 bytes, and as much again on the GPU).
pub const GRID_CELLS: usize = 1_500_000;
/// The cells' width asked for the pictures (mm).
pub const GRID_H: f64 = 0.5;
/// How much deeper in a tool than its corners a cell is known empty by (mm): the GPU's 32 bits.
const GRID_MARGIN: f64 = 0.02;

/// Cells over the bar, each with the first segment one pose of whose tool holds all of it: empty
/// in every picture cut that far. A ray goes through them without looking at a piece, and lands
/// where it would have.
pub struct Grid {
    pub lo: [f64; 3],
    pub h: f64,
    /// Along X, Y, Z (Z fastest).
    pub n: [usize; 3],
    /// `u32::MAX`: not known empty by any.
    pub first: Vec<u32>,
}

impl Grid {
    /// Its cells as a 3D texture has them (X fastest), in 32 bits; none: past any segment.
    pub fn texture(&self) -> Vec<f32> {
        let [nx, ny, nz] = self.n;
        let mut out = Vec::with_capacity(nx * ny * nz);
        for z in 0..nz {
            for y in 0..ny {
                for x in 0..nx {
                    let v = self.first[(x * ny + y) * nz + z];
                    out.push(if v == u32::MAX { 1e9 } else { v as f32 });
                }
            }
        }
        out
    }

    /// The ray's `t` where it is first in a cell not known empty (`t1` at most).
    pub fn skip(&self, o: [f64; 3], d: [f64; 3], t: f64, t1: f64, cutoff: u32) -> f64 {
        let mut t = t;
        for _ in 0..(self.n[0] + self.n[1] + self.n[2]) {
            if t >= t1 {
                return t1;
            }
            // (the cell just past the ray's point: on a face between two, the one it goes into)
            let e = t + 1e-7 * (1.0 + t.abs());
            let mut c = [0usize; 3];
            let mut out = f64::INFINITY;
            for k in 0..3 {
                let q = (o[k] + d[k] * e - self.lo[k]) / self.h;
                if q < 0.0 || q >= self.n[k] as f64 {
                    return t;
                }
                c[k] = q as usize;
                if d[k] != 0.0 {
                    let side = self.lo[k] + (c[k] as f64 + f64::from(d[k] > 0.0)) * self.h;
                    out = out.min((side - o[k]) / d[k]);
                }
            }
            if self.first[(c[0] * self.n[1] + c[1]) * self.n[2] + c[2]] >= cutoff {
                return t;
            }
            t = out.max(e);
        }
        t
    }
}

/// How much more (mm) a later operation must take off a surface to colour it (see
/// [`Scene::cast`]): far below anything seen or machined.
pub const COLOUR_DEPTH: f64 = 0.003;

#[derive(Clone, Copy, Debug)]
pub struct Hit {
    pub t: f64,
    pub piece: Option<usize>,
    pub normal: [f64; 3],
    /// The point queries it took.
    pub steps: u32,
    /// The pieces it looked at (straight, turning).
    pub tests: [u32; 2],
    /// The piece whose operation colours it (see [`COLOUR_DEPTH`]).
    pub colour: Option<usize>,
}

/// What a cast did (see [`Scene::cast_counted`]): hierarchy nodes looked at, pieces tested
/// (whether they hold a point), a turning piece's tool's distance to a point at a pose, a pose's
/// (or a straight piece's) stretch of the ray.
#[derive(Clone, Copy, Debug, Default)]
pub struct Work {
    pub nodes: u64,
    pub tests: u64,
    pub poses: u64,
    pub spans: u64,
    /// the looks down the hierarchy, the moves, and the most work (nodes, tests, poses, spans)
    /// one look did
    pub looks: u64,
    pub moves: u64,
    pub look_max: u64,
}

/// How a ray is marched (the A/B of the march, `examples/exact_ab.rs`): `early`, whether a piece
/// holds a point found from its first pose that holds it (where only that is asked); `whole`, a
/// turning piece's stretch of the ray worked out once, from no point in it; `single`, the
/// pieces met as the ray goes on, the point moved on at the first that holds it (`memo`: their
/// stretches kept, so a piece passed is not looked at again; the GPU keeps none).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct How {
    pub early: bool,
    pub whole: bool,
    pub single: bool,
    pub memo: bool,
}

impl How {
    /// As it was (v2.0.0): the reference.
    pub const STEPS: How = How {
        early: false,
        whole: false,
        single: false,
        memo: false,
    };
    pub const NEW: How = How {
        early: true,
        whole: true,
        single: true,
        memo: true,
    };
}

/// Where a ray meets a piece's swept volume: from `t0` to `t1`, and the tool's outward normal
/// where it leaves (`n1`).
#[derive(Clone, Copy, Debug)]
pub struct Span {
    pub t0: f64,
    pub t1: f64,
    pub n1: [f64; 3],
}

/// F(t, s) = a t² + 2b ts + c s² + 2d t + 2e s + f.
#[derive(Clone, Copy, Debug)]
struct Quad([f64; 6]);

impl Quad {
    fn at(&self, t: f64, s: f64) -> f64 {
        let [a, b, c, d, e, f] = self.0;
        a * t * t + 2.0 * b * t * s + c * s * s + 2.0 * d * t + 2.0 * e * s + f
    }
}

/// The roots of `a x² + b x + c` (none, one or two).
fn roots(a: f64, b: f64, c: f64, out: &mut Vec<f64>) {
    let scale = a.abs().max(b.abs()).max(c.abs());
    if scale == 0.0 {
        return;
    }
    if a.abs() <= 1e-14 * scale {
        if b.abs() > 1e-14 * scale {
            out.push(-c / b);
        }
        return;
    }
    let disc = b * b - 4.0 * a * c;
    if disc < 0.0 {
        // (a graze: the double root, if within rounding)
        if disc > -1e-12 * b * b {
            out.push(-b / (2.0 * a));
        }
        return;
    }
    let q = -0.5 * (b + b.signum() * disc.sqrt());
    if q != 0.0 {
        out.push(q / a);
        out.push(c / q);
    } else {
        out.push(0.0);
    }
}

/// The extremes in t of { F ≤ 0, every line `α t + β s + γ ≥ 0` }: (t, s, which constraint
/// holds it there: 0 the quadric, i + 1 line i) for the least and the greatest. The first two
/// lines are those of s (0 to 1).
/// A region's extreme: (t, s, the constraint holding it there).
type Extreme = (f64, f64, usize);

fn extent(q: &Quad, lines: &[[f64; 3]]) -> Option<(Extreme, Extreme)> {
    let mut lo: Option<(f64, f64, usize)> = None;
    let mut hi: Option<(f64, f64, usize)> = None;
    let scale = q.0.iter().fold(0.0f64, |m, x| m.max(x.abs())).max(1e-30);
    let ok = |t: f64, s: f64, skip: [usize; 2], quad_on: bool| {
        if !t.is_finite() || !s.is_finite() {
            return false;
        }
        for (i, l) in lines.iter().enumerate() {
            if skip.contains(&(i + 1)) {
                continue;
            }
            let v = l[0] * t + l[1] * s + l[2];
            let m = l[0].abs().max(l[1].abs()).max(l[2].abs()) * 1e-9 + 1e-12;
            if v < -m {
                return false;
            }
        }
        quad_on || q.at(t, s) <= 1e-9 * scale
    };
    let mut take = |t: f64, s: f64, tag: usize| {
        if lo.is_none_or(|l| t < l.0) {
            lo = Some((t, s, tag));
        }
        if hi.is_none_or(|h| t > h.0) {
            hi = Some((t, s, tag));
        }
    };
    let mut r = Vec::with_capacity(2);
    // a line (α t + β s + γ = 0) with the quadric
    let on_line = |l: [f64; 3],
                   tag: usize,
                   skip: usize,
                   r: &mut Vec<f64>,
                   take: &mut dyn FnMut(f64, f64, usize)| {
        let [a, b, c, d, e, f] = q.0;
        r.clear();
        if l[1].abs() >= l[0].abs() {
            if l[1] == 0.0 {
                return;
            }
            let (m, n) = (-l[0] / l[1], -l[2] / l[1]);
            roots(
                a + 2.0 * b * m + c * m * m,
                2.0 * (b * n + c * m * n + d + e * m),
                c * n * n + 2.0 * e * n + f,
                r,
            );
            for &t in r.iter() {
                let s = m * t + n;
                if ok(t, s, [skip, 0], true) {
                    take(t, s, tag);
                }
            }
        } else {
            let (m, n) = (-l[1] / l[0], -l[2] / l[0]);
            roots(
                a * m * m + 2.0 * b * m + c,
                2.0 * (a * m * n + b * n + d * m + e),
                a * n * n + 2.0 * d * n + f,
                r,
            );
            for &s in r.iter() {
                let t = m * s + n;
                if ok(t, s, [skip, 0], true) {
                    take(t, s, tag);
                }
            }
        }
    };
    // the quadric's own extremes in t (∂F/∂s = 0)
    let [_, b, c, _, e, _] = q.0;
    if b != 0.0 || c != 0.0 {
        on_line([b, c, e], 0, 0, &mut r, &mut take);
    }
    for (i, l) in lines.iter().enumerate() {
        // (a line of s (the first two) holds the quadric's normal there; a cap its own)
        let tag = if i < 2 { 0 } else { i + 1 };
        on_line(*l, tag, i + 1, &mut r, &mut take);
    }
    // the corners
    for i in 0..lines.len() {
        for j in i + 1..lines.len() {
            let (l1, l2) = (lines[i], lines[j]);
            let det = l1[0] * l2[1] - l1[1] * l2[0];
            if det.abs() < 1e-14 * (l1[0].abs() + l1[1].abs()) * (l2[0].abs() + l2[1].abs()) {
                continue;
            }
            let t = (-l1[2] * l2[1] + l1[1] * l2[2]) / det;
            let s = (-l1[0] * l2[2] + l1[2] * l2[0]) / det;
            if ok(t, s, [i + 1, j + 1], false) {
                // (a corner of s and a cap: the cap's)
                let tag = if i >= 2 { i + 1 } else { j + 1 };
                take(t, s, tag);
            }
        }
    }
    Some((lo?, hi?))
}

/// The parts of a tool: its cylinder (from `zlo`, whether its floor is the tool's own), its
/// ball or its cone (from `zlo`, its point, where it would be, at `apex`).
#[derive(Clone, Copy)]
enum Part {
    Cyl { zlo: f64, zhi: f64, floor: bool },
    Ball { r: f64 },
    Cone { apex: f64, zlo: f64, zhi: f64 },
}

fn parts(t: &Solid, len: f64) -> [Option<Part>; 3] {
    let br = t.ball_radius();
    let ball = (br > 0.0).then_some(Part::Ball { r: br });
    if t.cone > 0.0 {
        let (apex, zlo, zc) = t.cone_at();
        let zhi = zc.min(len.max(0.0));
        [
            ball,
            (zhi >= zlo).then_some(Part::Cone { apex, zlo, zhi }),
            (len > zc).then_some(Part::Cyl {
                zlo: zc,
                zhi: len,
                floor: false,
            }),
        ]
    } else if t.ball {
        [
            ball,
            (len > br).then_some(Part::Cyl {
                zlo: br,
                zhi: len,
                floor: false,
            }),
            None,
        ]
    } else {
        [
            Some(Part::Cyl {
                zlo: 0.0,
                zhi: len,
                floor: true,
            }),
            None,
            None,
        ]
    }
}

/// A point's signed distance to a 2D convex polygon (counter-clockwise).
fn sd_poly(p: [f64; 2], v: &[[f64; 2]]) -> f64 {
    let mut d = f64::INFINITY;
    let mut inside = true;
    for i in 0..v.len() {
        let (a, b) = (v[i], v[(i + 1) % v.len()]);
        let e = [b[0] - a[0], b[1] - a[1]];
        let w = [p[0] - a[0], p[1] - a[1]];
        let h = ((w[0] * e[0] + w[1] * e[1]) / (e[0] * e[0] + e[1] * e[1])).clamp(0.0, 1.0);
        let q = [w[0] - e[0] * h, w[1] - e[1] * h];
        d = d.min((q[0] * q[0] + q[1] * q[1]).sqrt());
        if e[0] * w[1] - e[1] * w[0] < 0.0 {
            inside = false;
        }
    }
    if inside {
        -d
    } else {
        d
    }
}

/// A point's signed distance to the tool at `tip` along `a`, `len` long: in the plane through
/// its axis, to its profile (exact outside; inside, its sign right and no further from the
/// surface than it says).
pub fn sd_tool(t: &Solid, tip: [f64; 3], a: [f64; 3], len: f64, x: [f64; 3]) -> f64 {
    let q = sub(x, tip);
    let z = dot(q, a);
    let r = norm(sub(q, mul(a, z)));
    let rr = t.radius;
    if t.tip > 0.0 {
        let disc = (r * r + (z - t.tip).powi(2)).sqrt() - t.tip;
        let (apex, zt, zc) = t.cone_at();
        if len <= zt {
            return disc;
        }
        let (w0, top) = (t.cone * (zt - apex), zc.min(len));
        let w1 = t.cone * (top - apex);
        let body = if len > zc {
            sd_poly(
                [r, z],
                &[
                    [-w0, zt],
                    [w0, zt],
                    [rr, zc],
                    [rr, len],
                    [-rr, len],
                    [-rr, zc],
                ],
            )
        } else {
            sd_poly([r, z], &[[-w0, zt], [w0, zt], [w1, top], [-w1, top]])
        };
        return disc.min(body);
    }
    if t.ball {
        let disc = (r * r + (z - rr).powi(2)).sqrt() - rr;
        if len <= rr {
            return disc;
        }
        disc.min(sd_poly(
            [r, z],
            &[[-rr, rr], [rr, rr], [rr, len], [-rr, len]],
        ))
    } else if t.cone > 0.0 {
        let zc = rr / t.cone;
        if len <= zc {
            let w = t.cone * len;
            sd_poly([r, z], &[[0.0, 0.0], [w, len], [-w, len]])
        } else {
            sd_poly(
                [r, z],
                &[[0.0, 0.0], [rr, zc], [rr, len], [-rr, len], [-rr, zc]],
            )
        }
    } else {
        sd_poly([r, z], &[[-rr, 0.0], [rr, 0.0], [rr, len], [-rr, len]])
    }
}

/// Golden search for the greatest of `g` over [a, b] from `c` within it (`gc` = g(c), the
/// best known); `None` is less than anything. Returns where and what.
fn golden<T: Copy>(
    mut a: f64,
    mut c: f64,
    mut b: f64,
    mut gc: T,
    g: &dyn Fn(f64) -> Option<T>,
    better: &dyn Fn(&T, &T) -> bool,
) -> (f64, T) {
    const G: f64 = 0.381_966_011_250_105_2;
    for _ in 0..40 {
        if b - a < 1e-9 {
            break;
        }
        let right = b - c > c - a;
        let x = if right {
            c + G * (b - c)
        } else {
            c - G * (c - a)
        };
        match g(x) {
            Some(gx) if better(&gx, &gc) => {
                if right {
                    a = c;
                } else {
                    b = c;
                }
                c = x;
                gc = gx;
            }
            _ => {
                if right {
                    b = x;
                } else {
                    a = x;
                }
            }
        }
    }
    (c, gc)
}

/// Whether `a s² + b s + c <= tol` somewhere in [lo, hi].
fn quad_le(a: f64, b: f64, c: f64, lo: f64, hi: f64, tol: f64) -> bool {
    if lo > hi {
        return false;
    }
    let q = |s: f64| (a * s + b) * s + c;
    if q(lo) <= tol || q(hi) <= tol {
        return true;
    }
    if a > 0.0 {
        let v = -b / (2.0 * a);
        return v > lo && v < hi && q(v) <= tol;
    }
    false
}

/// The parameters s where `lo_z <= z0 - s dz <= hi_z`, within [lo, hi].
fn z_range(z0: f64, dz: f64, lo_z: f64, hi_z: f64, lo: f64, hi: f64) -> (f64, f64) {
    if dz.abs() < 1e-15 {
        return if z0 >= lo_z && z0 <= hi_z {
            (lo, hi)
        } else {
            (1.0, 0.0)
        };
    }
    let (a, b) = ((z0 - lo_z) / dz, (z0 - hi_z) / dz);
    (lo.max(a.min(b)), hi.min(a.max(b)))
}

/// Whether the point `x` is in the straight piece's swept volume (`eps` inside, about): there
/// is a place `s` along its move where the tool holds `x`. Each part of the tool is a quadric
/// in s (and a range of s its height allows): the least of it over that range said.
fn holds_straight(pc: &Piece, t: &Solid, x: [f64; 3], eps: f64) -> bool {
    let a = pc.a;
    let q0 = sub(x, pc.p);
    let (z0, vz) = (dot(q0, a), dot(pc.v, a));
    let q0p = sub(q0, mul(a, z0));
    let vp = sub(pc.v, mul(a, vz));
    let r = t.radius - eps;
    // |q0p - s vp|² - r² (the cylinder round the axis)
    let (ca, cb, cc) = (dot(vp, vp), -2.0 * dot(q0p, vp), dot(q0p, q0p) - r * r);
    let tol = 0.0;
    let br = t.ball_radius();
    if br > 0.0 {
        // the ball: |q0 - R a - s v|² <= r²
        let w = sub(q0, mul(a, br));
        if quad_le(
            dot(pc.v, pc.v),
            -2.0 * dot(w, pc.v),
            dot(w, w) - (br - eps) * (br - eps),
            0.0,
            1.0,
            tol,
        ) {
            return true;
        }
    }
    if t.cone > 0.0 {
        let (apex, zt, zc) = t.cone_at();
        // the cone: |q0p - s vp|² - k² (z0 - s vz)² <= 0, z from its point (eps in: its
        // surface moved in by eps, about)
        let k2 = t.cone * t.cone;
        let shift = eps * (1.0 + k2).sqrt() / t.cone;
        let zs = z0 - apex - shift;
        let (lo, hi) = z_range(z0, vz, (apex + shift).max(zt), zc.min(pc.len), 0.0, 1.0);
        if quad_le(
            ca - k2 * vz * vz,
            cb + 2.0 * k2 * zs * vz,
            dot(q0p, q0p) - k2 * zs * zs,
            lo,
            hi,
            tol,
        ) {
            return true;
        }
        if pc.len > zc {
            let (lo, hi) = z_range(z0, vz, zc, pc.len - eps, 0.0, 1.0);
            return quad_le(ca, cb, cc, lo, hi, tol);
        }
        return false;
    }
    if t.ball {
        if pc.len > br {
            let (lo, hi) = z_range(z0, vz, br, pc.len - eps, 0.0, 1.0);
            return quad_le(ca, cb, cc, lo, hi, tol);
        }
        return false;
    }
    let (lo, hi) = z_range(z0, vz, eps, pc.len - eps, 0.0, 1.0);
    quad_le(ca, cb, cc, lo, hi, tol)
}

/// Whether the point `x` is in the piece's swept volume, `eps` inside: the pose (the
/// parameter along the piece) to leave it from. A turning piece: its tool's distance to `x`
/// changes no faster along it than [`Turn::speed`], so its poses show `x` out of it (every
/// one further than half a pose's step), or in it: at the pose nearest (the deepest), between
/// poses found by a golden search.
pub fn holds(pc: &Piece, t: &Solid, x: [f64; 3], eps: f64) -> Option<f64> {
    holds_w(pc, t, x, eps, &mut Work::default())
}

fn holds_w(pc: &Piece, t: &Solid, x: [f64; 3], eps: f64, w: &mut Work) -> Option<f64> {
    let Some(tr) = pc.turn else {
        return holds_straight(pc, t, x, eps).then_some(0.0);
    };
    let poses = std::cell::Cell::new(0u64);
    let dist = |f: f64| {
        poses.set(poses.get() + 1);
        let (tip, a) = tr.at(f);
        sd_tool(t, tip, a, pc.len, x)
    };
    let r = holds_turning(pc, &tr, x, eps, &dist, false);
    w.poses += poses.get();
    r
}

/// Whether the piece holds `x` (as [`holds`] says), found from its first pose that does.
fn holds_early(pc: &Piece, t: &Solid, x: [f64; 3], eps: f64, w: &mut Work) -> Option<f64> {
    let Some(tr) = pc.turn else {
        return holds_straight(pc, t, x, eps).then_some(0.0);
    };
    let poses = std::cell::Cell::new(0u64);
    let dist = |f: f64| {
        poses.set(poses.get() + 1);
        let (tip, a) = tr.at(f);
        sd_tool(t, tip, a, pc.len, x)
    };
    let r = holds_turning(pc, &tr, x, eps, &dist, true);
    w.poses += poses.get();
    r
}

/// The `j`th of `n` poses from the middle out (the middle, one after, one before, ...; the rest
/// of the longer side once the other is done).
fn middle_out(j: usize, n: usize) -> usize {
    let m = (n - 1) / 2;
    // (after the middle: m + 1 .. n - 1, n - 1 - m of them; before: m of them)
    let pairs = m.min(n - 1 - m);
    if j == 0 {
        m
    } else if j <= 2 * pairs {
        if j % 2 == 1 {
            m + j.div_ceil(2)
        } else {
            m - j / 2
        }
    } else if n - 1 - m > m {
        m + (j - pairs)
    } else {
        m - (j - pairs)
    }
}

/// [`holds`] of a turning piece, its tool's distance to the point at a pose `dist`.
fn holds_turning(
    pc: &Piece,
    tr: &Turn,
    x: [f64; 3],
    eps: f64,
    dist: &dyn Fn(f64) -> f64,
    early: bool,
) -> Option<f64> {
    let _ = (pc, x);
    if dist(0.5) > 0.5 * tr.speed + eps {
        return None;
    }
    let n = tr.samples.max(2) as usize;
    let h = 1.0 / (n - 1) as f64;
    let reach = 0.5 * tr.speed * h + eps;
    let (mut kb, mut vb) = (0usize, f64::INFINITY);
    let mut ds = [f64::INFINITY; 16];
    for j in 0..n {
        // (`early`: from the middle out, and done at the first pose that holds the point: the
        // search below, from the nearest pose, no further than this one, would find it held)
        let k = if early { middle_out(j, n) } else { j };
        ds[k] = dist(k as f64 * h);
        if early && ds[k] <= -eps {
            return Some(k as f64 * h);
        }
        if ds[k] < vb {
            kb = k;
            vb = ds[k];
        }
    }
    if vb > reach {
        return None;
    }
    // the deepest place near the nearest pose (and near any other pose near enough)
    let mut tried = 0;
    let mut best: Option<(f64, f64)> = None;
    let mut order: Vec<usize> = (0..n).filter(|&k| ds[k] <= reach).collect();
    order.sort_by(|&i, &j| ds[i].total_cmp(&ds[j]));
    for &k in &order {
        let (fa, fb) = (
            (k.saturating_sub(1)) as f64 * h,
            (k + 1).min(n - 1) as f64 * h,
        );
        let (f, v) = golden(
            fa,
            k as f64 * h,
            fb,
            -ds[k],
            &|f| Some(-dist(f)),
            &|a, b| a > b,
        );
        if -v <= -eps && best.is_none_or(|b| -v < b.1) {
            best = Some((f, -v));
        }
        tried += 1;
        // (as the GPU: the nearest three at most)
        if best.is_some() || tried >= 3 {
            break;
        }
    }
    let _ = kb;
    best.map(|b| b.0)
}

/// Where the ray `o + t d` leaves the piece's volume from a point in it held at `f` (see
/// [`holds`]): a straight piece's whole stretch; a turning one's tool at that pose (the ray is
/// in the volume all that way, if not as far on as the volume takes it: the next look goes on).
pub fn exit_from(
    pc: &Piece,
    t: &Solid,
    o: [f64; 3],
    d: [f64; 3],
    f: f64,
) -> Option<(f64, [f64; 3])> {
    exit_from_w(pc, t, o, d, f, &mut Work::default())
}

fn exit_from_w(
    pc: &Piece,
    t: &Solid,
    o: [f64; 3],
    d: [f64; 3],
    f: f64,
    w: &mut Work,
) -> Option<(f64, [f64; 3])> {
    let Some(tr) = pc.turn else {
        w.spans += 1;
        let sp = span(pc, t, o, d)?;
        return Some((sp.t1, sp.n1));
    };
    let spans = std::cell::Cell::new(0u64);
    let r = exit_turning(pc, &tr, t, o, d, f, &spans);
    w.spans += spans.get();
    r
}

fn exit_turning(
    pc: &Piece,
    tr: &Turn,
    t: &Solid,
    o: [f64; 3],
    d: [f64; 3],
    f: f64,
    spans: &std::cell::Cell<u64>,
) -> Option<(f64, [f64; 3])> {
    let at = |f: f64| {
        spans.set(spans.get() + 1);
        let (tip, a) = tr.at(f);
        span(
            &Piece {
                p: tip,
                v: [0.0; 3],
                a,
                turn: None,
                ..*pc
            },
            t,
            o,
            d,
        )
    };
    let here = at(f)?;
    let mut best = (here.t1, here.n1);
    // and on through the run of poses next to it that the ray meets (the volume's stretch of
    // the ray: each pose's tool meets it, the next's overlaps it)
    let n = tr.samples.max(2) as usize;
    let h = 1.0 / (n - 1) as f64;
    let k0 = ((f / h).floor() as usize).min(n - 1);
    let mut sp: Vec<Option<Option<Span>>> = vec![None; n];
    let get = |k: usize, sp: &mut Vec<Option<Option<Span>>>| {
        *sp[k].get_or_insert_with(|| at(k as f64 * h))
    };
    for start in [k0, (k0 + 1).min(n - 1)] {
        if get(start, &mut sp).is_none() {
            continue;
        }
        let mut k = start;
        while let Some(s) = get(k, &mut sp) {
            if s.t1 > best.0 {
                best = (s.t1, s.n1);
            }
            if k == 0 {
                break;
            }
            k -= 1;
        }
        let mut k = start + 1;
        while k < n {
            match get(k, &mut sp) {
                Some(s) => {
                    if s.t1 > best.0 {
                        best = (s.t1, s.n1);
                    }
                }
                None => break,
            }
            k += 1;
        }
    }
    Some(best)
}

/// Where the ray `o + t d` leaves the piece's volume, from a point of it the piece holds at pose
/// `f`: a straight piece's whole stretch (as [`exit_from`]); a turning one's, the run of its
/// sampled poses that meet the ray from the one at `f` (or either side of `f`), each overlapping
/// the next, to the furthest any pose between them takes it (a golden search round the run's
/// furthest pose): the same from any point of the run, unlike [`exit_from`], which takes the tool
/// at `f` itself. No pose there meets the ray (the point held between poses only): the tool at
/// `f`'s stretch. Also whether the run is the piece's every pose (the same for every point of the
/// ray it holds). None: the ray does not meet it.
fn stretch_end(
    pc: &Piece,
    t: &Solid,
    o: [f64; 3],
    d: [f64; 3],
    f: f64,
    w: &mut Work,
) -> Option<(f64, [f64; 3], bool)> {
    let Some(tr) = pc.turn else {
        w.spans += 1;
        let sp = span(pc, t, o, d)?;
        return Some((sp.t1, sp.n1, true));
    };
    let spans = std::cell::Cell::new(0u64);
    let at = |f: f64| {
        spans.set(spans.get() + 1);
        let (tip, a) = tr.at(f);
        span(
            &Piece {
                p: tip,
                v: [0.0; 3],
                a,
                turn: None,
                ..*pc
            },
            t,
            o,
            d,
        )
    };
    let n = tr.samples.max(2) as usize;
    let h = 1.0 / (n - 1) as f64;
    // the run of poses meeting the ray from the one the point is held at (or either side of
    // where it is held between two), each overlapping the next: the same run from any point of it
    let kf = f / h;
    let k0 = if (kf - kf.round()).abs() < 1e-6 {
        kf.round() as usize
    } else {
        kf.floor() as usize
    }
    .min(n - 1);
    let mut start = None;
    for k in [k0, k0 + 1] {
        if k >= n {
            break;
        }
        if let Some(s) = at(k as f64 * h) {
            start = Some((k, s));
            break;
        }
    }
    let r = match start {
        None => at(f).map(|s| (s.t1, s.n1, false)),
        Some((ks, s)) => {
            let (mut kb, mut hi, mut nb) = (ks, s.t1, s.n1);
            let (mut lo_k, mut hi_k) = (ks, ks);
            while lo_k > 0 {
                let Some(s) = at((lo_k - 1) as f64 * h) else {
                    break;
                };
                lo_k -= 1;
                if s.t1 > hi {
                    (kb, hi, nb) = (lo_k, s.t1, s.n1);
                }
            }
            while hi_k + 1 < n {
                let Some(s) = at((hi_k + 1) as f64 * h) else {
                    break;
                };
                hi_k += 1;
                if s.t1 > hi {
                    (kb, hi, nb) = (hi_k, s.t1, s.n1);
                }
            }
            // the furthest between its poses: a golden search round the furthest pose (as the
            // GPU's: STRETCH_SEARCH looks)
            let (mut a, mut b, mut c) = (
                kb.saturating_sub(1) as f64 * h,
                (kb + 1).min(n - 1) as f64 * h,
                kb as f64 * h,
            );
            for _ in 0..STRETCH_SEARCH {
                if b - a < 1e-9 {
                    break;
                }
                let right = b - c > c - a;
                let x = if right {
                    c + 0.381_966_011_250_105_2 * (b - c)
                } else {
                    c - 0.381_966_011_250_105_2 * (c - a)
                };
                match at(x) {
                    Some(s) if s.t1 > hi => {
                        if right {
                            a = c;
                        } else {
                            b = c;
                        }
                        c = x;
                        (hi, nb) = (s.t1, s.n1);
                    }
                    _ => {
                        if right {
                            b = x;
                        } else {
                            a = x;
                        }
                    }
                }
            }
            // (kept for the ray's other points: the run is the piece's every pose)
            Some((hi, nb, lo_k == 0 && hi_k == n - 1))
        }
    };
    w.spans += spans.get();
    r
}

/// How many looks the golden search for a turning piece's furthest pose takes (the GPU's too).
const STRETCH_SEARCH: usize = 16;

/// Pieces' stretch ends, by piece (an open-addressed table: a ray meets a few hundred).
struct Memo {
    keys: Vec<u32>,
    vals: Vec<(f64, [f64; 3])>,
    len: usize,
}

impl Memo {
    fn new() -> Memo {
        Memo {
            keys: vec![u32::MAX; 64],
            vals: vec![(0.0, [0.0; 3]); 64],
            len: 0,
        }
    }
    fn slot(&self, k: u32) -> usize {
        let m = self.keys.len() - 1;
        let mut i = (k.wrapping_mul(0x9E37_79B1) >> 7) as usize & m;
        while self.keys[i] != u32::MAX && self.keys[i] != k {
            i = (i + 1) & m;
        }
        i
    }
    fn get(&self, k: u32) -> Option<(f64, [f64; 3])> {
        let i = self.slot(k);
        (self.keys[i] == k).then(|| self.vals[i])
    }
    fn put(&mut self, k: u32, v: (f64, [f64; 3])) {
        if 2 * (self.len + 1) > self.keys.len() {
            let old: Vec<(u32, (f64, [f64; 3]))> = self
                .keys
                .iter()
                .zip(&self.vals)
                .filter(|(k, _)| **k != u32::MAX)
                .map(|(k, v)| (*k, *v))
                .collect();
            let n = 2 * self.keys.len();
            self.keys = vec![u32::MAX; n];
            self.vals = vec![(0.0, [0.0; 3]); n];
            self.len = 0;
            for (k, v) in old {
                self.put(k, v);
            }
        }
        let i = self.slot(k);
        if self.keys[i] != k {
            self.keys[i] = k;
            self.len += 1;
        }
        self.vals[i] = v;
    }
}

/// Where the ray `o + t d` (`d` unit) meets the volume a straight piece's tool sweeps.
pub fn span(pc: &Piece, t: &Solid, o: [f64; 3], d: [f64; 3]) -> Option<Span> {
    // (t counted from the ray's point nearest the piece's middle: small numbers)
    let mid = add(pc.p, mul(pc.v, 0.5));
    let tc = dot(sub(mid, o), d);
    let o2 = add(o, mul(d, tc));
    let a = pc.a;
    let v = pc.v;
    let w = sub(o2, pc.p);
    let (wz, dz, vz) = (dot(w, a), dot(d, a), dot(v, a));
    let wp = sub(w, mul(a, wz));
    let dp = sub(d, mul(a, dz));
    let vp = sub(v, mul(a, vz));
    let r = t.radius;
    let ps = parts(t, pc.len);
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    let mut n1 = [0.0; 3];
    let mut hi_real = false;
    let s_lines = [[0.0, 1.0, 0.0], [0.0, -1.0, 1.0]];
    let z_ge = |z: f64| [dz, -vz, wz - z];
    let z_le = |z: f64| [-dz, vz, z - wz];
    for part in ps.iter().flatten() {
        let (q, lines): (Quad, Vec<[f64; 3]>) = match *part {
            Part::Cyl { zlo, zhi, .. } => (
                Quad([
                    dot(dp, dp),
                    -dot(dp, vp),
                    dot(vp, vp),
                    dot(dp, wp),
                    -dot(vp, wp),
                    dot(wp, wp) - r * r,
                ]),
                vec![s_lines[0], s_lines[1], z_ge(zlo), z_le(zhi)],
            ),
            Part::Ball { r } => {
                let wc = sub(w, mul(a, r));
                (
                    Quad([
                        1.0,
                        -dot(d, v),
                        dot(v, v),
                        dot(d, wc),
                        -dot(v, wc),
                        dot(wc, wc) - r * r,
                    ]),
                    vec![s_lines[0], s_lines[1]],
                )
            }
            Part::Cone { apex, zlo, zhi } => {
                let k2 = t.cone * t.cone;
                // (from its point)
                let cz = wz - apex;
                (
                    Quad([
                        dot(dp, dp) - k2 * dz * dz,
                        -dot(dp, vp) + k2 * dz * vz,
                        dot(vp, vp) - k2 * vz * vz,
                        dot(dp, wp) - k2 * dz * cz,
                        -dot(vp, wp) + k2 * vz * cz,
                        dot(wp, wp) - k2 * cz * cz,
                    ]),
                    vec![s_lines[0], s_lines[1], z_ge(zlo), z_le(zhi)],
                )
            }
        };
        let Some(((t0, _, _), (t1, s1, tag))) = extent(&q, &lines) else {
            continue;
        };
        lo = lo.min(t0);
        // the normal where it leaves
        let qp = sub(add(w, mul(d, t1)), mul(v, s1));
        let z = dot(qp, a);
        // (on an edge of the profile, a flat's rim: a sloping move sweeps it along a surface of
        // its own, neither its floor nor its wall)
        let perp = unit(sub(qp, mul(a, z)));
        let off = norm(sub(qp, mul(a, z)))
            - match *part {
                Part::Cone { apex, .. } => t.cone * (z - apex),
                _ => r,
            };
        let rim = if tag >= 3 && off.abs() <= 1e-7 * (1.0 + r) {
            let m = cross(v, cross(a, perp));
            let l = norm(m);
            (l > 1e-9 * norm(v) && l > 0.0).then(|| {
                let towards = if tag == 3 { sub(perp, a) } else { perp };
                mul(m, if dot(m, towards) < 0.0 { -1.0 } else { 1.0 } / l)
            })
        } else {
            None
        };
        let (n, real) = match (*part, tag) {
            (Part::Cyl { floor: true, .. }, 3) if rim.is_some() => (rim.unwrap_or(a), true),
            (Part::Cone { .. }, 4) if rim.is_some() => (rim.unwrap_or(a), true),
            (Part::Cyl { .. }, 0) => (unit(sub(qp, mul(a, z))), true),
            (Part::Ball { r }, _) => (unit(sub(qp, mul(a, r))), true),
            (Part::Cone { .. }, 0) => {
                let perp = unit(sub(qp, mul(a, z)));
                (unit(sub(perp, mul(a, t.cone))), true)
            }
            (Part::Cyl { floor, .. }, 3) => (mul(a, -1.0), floor),
            (Part::Cone { .. }, 3) => (mul(a, -1.0), false),
            (_, 4) => (a, true),
            _ => (unit(sub(qp, mul(a, z))), true),
        };
        let eps = 1e-9 * (1.0 + t1.abs());
        if t1 > hi + eps || (t1 >= hi - eps && real && !hi_real) {
            if t1 > hi {
                hi = t1;
            }
            n1 = n;
            hi_real = real;
        }
    }
    (lo <= hi).then_some(Span {
        t0: lo + tc,
        t1: hi + tc,
        n1,
    })
}

/// The part's triangles for the exact view's material left (web/gpu/exact.js: each pixel's
/// distance to the part, as [`crate::left3d`] measures it at its vertices): a bounding volume
/// hierarchy over them, its nodes 8 floats each (box low corner and first child or triangle;
/// high corner and triangle count, 0 for two children at `first` and `first + 1`) and the
/// triangles in its leaves' order, 12 floats each (its corners, each with a 0).
pub fn part_bvh(tris: &[[[f64; 3]; 3]]) -> (Vec<f32>, Vec<f32>) {
    let n = tris.len();
    let mut idx: Vec<u32> = (0..n as u32).collect();
    let cen: Vec<[f64; 3]> = tris
        .iter()
        .map(|t| [0, 1, 2].map(|k| (t[0][k] + t[1][k] + t[2][k]) / 3.0))
        .collect();
    let mut nodes: Vec<[f32; 8]> = vec![[0.0; 8]];
    let mut stack = vec![(0usize, n, 0usize)];
    while let Some((s, e, ni)) = stack.pop() {
        let mut lo = [f64::INFINITY; 3];
        let mut hi = [f64::NEG_INFINITY; 3];
        for &i in &idx[s..e] {
            for p in &tris[i as usize] {
                for k in 0..3 {
                    lo[k] = lo[k].min(p[k]);
                    hi[k] = hi[k].max(p[k]);
                }
            }
        }
        let nd = &mut nodes[ni];
        for k in 0..3 {
            nd[k] = lo[k] as f32 - 1e-4;
            nd[4 + k] = hi[k] as f32 + 1e-4;
        }
        if e - s <= 4 {
            nd[3] = s as f32;
            nd[7] = (e - s) as f32;
            continue;
        }
        // split at the median of the widest spread of centroids
        let mut clo = [f64::INFINITY; 3];
        let mut chi = [f64::NEG_INFINITY; 3];
        for &i in &idx[s..e] {
            for k in 0..3 {
                clo[k] = clo[k].min(cen[i as usize][k]);
                chi[k] = chi[k].max(cen[i as usize][k]);
            }
        }
        let ax = (0..3)
            .max_by(|&a, &b| (chi[a] - clo[a]).total_cmp(&(chi[b] - clo[b])))
            .unwrap();
        let mid = s + (e - s) / 2;
        idx[s..e].select_nth_unstable_by(mid - s, |&a, &b| {
            cen[a as usize][ax].total_cmp(&cen[b as usize][ax])
        });
        let l = nodes.len();
        nodes[ni][3] = l as f32;
        nodes[ni][7] = 0.0;
        nodes.push([0.0; 8]);
        nodes.push([0.0; 8]);
        stack.push((s, mid, l));
        stack.push((mid, e, l + 1));
    }
    let flat: Vec<f32> = nodes.iter().flatten().copied().collect();
    let mut t = Vec::with_capacity(n * 12);
    for &i in &idx {
        for p in &tris[i as usize] {
            t.extend_from_slice(&[p[0] as f32, p[1] as f32, p[2] as f32, 0.0]);
        }
    }
    (flat, t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn middle_out_names_every_pose_once() {
        for n in 2..=16 {
            let mut seen: Vec<usize> = (0..n).map(|j| middle_out(j, n)).collect();
            assert_eq!(seen[0], (n - 1) / 2);
            seen.sort();
            assert_eq!(seen, (0..n).collect::<Vec<_>>(), "n {n}");
        }
    }

    fn flat(r: f64) -> Solid {
        Solid {
            radius: r,
            ball: false,
            height: 20.0,
            cone: 0.0,
            tip: 0.0,
        }
    }
    fn ball(r: f64) -> Solid {
        Solid {
            radius: r,
            ball: true,
            height: 20.0,
            cone: 0.0,
            tip: 0.0,
        }
    }

    /// Whether `x` is in the tool at `tip` along `a` (its length `len`).
    fn in_tool(t: &Solid, tip: [f64; 3], a: [f64; 3], len: f64, x: [f64; 3]) -> bool {
        let q = sub(x, tip);
        let z = dot(q, a);
        let rr = norm(sub(q, mul(a, z)));
        if t.tip > 0.0 {
            // (its ball, its cone tangent to it, its shank)
            let k = t.cone;
            let sn = k / (1.0 + k * k).sqrt();
            let zt = t.tip * (1.0 - sn);
            let at = t.tip * (1.0 - sn * sn).sqrt() + (z - zt) * k;
            return norm(sub(q, mul(a, t.tip))) <= t.tip
                || (z >= zt && z <= len && rr <= at.min(t.radius));
        }
        if z < 0.0 || z > len.max(if t.ball { 2.0 * t.radius } else { 0.0 }) {
            return false;
        }
        if t.ball {
            if z < t.radius {
                return norm(sub(q, mul(a, t.radius))) <= t.radius;
            }
            return (rr <= t.radius && z <= len) || norm(sub(q, mul(a, t.radius))) <= t.radius;
        }
        if t.cone > 0.0 && z < t.radius / t.cone {
            return rr <= t.cone * z;
        }
        rr <= t.radius
    }

    /// The span by brute force: the ray sampled finely, each point tested against the tool at
    /// many places along the piece.
    fn brute(
        pc: &Piece,
        t: &Solid,
        o: [f64; 3],
        d: [f64; 3],
        t_lo: f64,
        t_hi: f64,
    ) -> Option<(f64, f64)> {
        let n = 4000;
        let mut first = None;
        let mut last = None;
        for i in 0..=n {
            let tt = t_lo + (t_hi - t_lo) * i as f64 / n as f64;
            let x = add(o, mul(d, tt));
            let inside = (0..=400).any(|k| {
                let s = k as f64 / 400.0;
                in_tool(t, add(pc.p, mul(pc.v, s)), pc.a, pc.len, x)
            });
            if inside {
                first.get_or_insert(tt);
                last = Some(tt);
            }
        }
        Some((first?, last?))
    }

    #[test]
    fn spans_match_brute_force() {
        let mut seed = 12345u64;
        let mut rnd = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % 1_000_000) as f64 / 1_000_000.0
        };
        let tools = [
            flat(1.5),
            ball(1.5),
            Solid {
                radius: 1.5,
                ball: false,
                height: 20.0,
                cone: 1.0,
                tip: 0.0,
            },
            Solid {
                radius: 1.5,
                ball: false,
                height: 20.0,
                cone: 0.3,
                tip: 0.8,
            },
        ];
        let mut checked = 0;
        for _ in 0..300 {
            let t = tools[(rnd() * 4.0) as usize % 4];
            let a = unit([rnd() - 0.5, rnd() - 0.5, rnd() - 0.5]);
            let pc = Piece {
                p: [rnd() * 2.0 - 1.0, rnd() * 2.0 - 1.0, rnd() * 2.0 - 1.0],
                v: mul([rnd() - 0.5, rnd() - 0.5, rnd() - 0.5], 6.0 * rnd()),
                a,
                len: 2.0 + 4.0 * rnd(),
                tool: 0,
                op: 1,
                seg: 0,
                turn: None,
                frame: 0,
            };
            let o = [rnd() * 20.0 - 10.0, rnd() * 20.0 - 10.0, 15.0];
            let target = [rnd() * 4.0 - 2.0, rnd() * 4.0 - 2.0, rnd() * 4.0 - 2.0];
            let d = unit(sub(target, o));
            let got = span(&pc, &t, o, d);
            let want = brute(&pc, &t, o, d, 0.0, 40.0);
            match (got, want) {
                (Some(g), Some(w)) => {
                    let step = 40.0 / 4000.0;
                    assert!(
                        (g.t0 - w.0).abs() < 2.0 * step && (g.t1 - w.1).abs() < 2.0 * step,
                        "{:?} vs {:?} ({:?} {:?})",
                        (g.t0, g.t1),
                        w,
                        pc,
                        t
                    );
                    checked += 1;
                }
                (None, None) => {}
                (Some(g), None) => assert!(
                    g.t1 - g.t0 < 0.05,
                    "span {:?} where brute none",
                    (g.t0, g.t1)
                ),
                (None, Some(w)) => assert!(w.1 - w.0 < 0.05, "none where brute {:?}", w),
            }
        }
        assert!(checked > 40, "{checked}");
    }

    #[test]
    fn a_slot_in_the_bar_seen_from_above() {
        // a flat Ø4 down 2 mm into a Ø20 bar, across it along Y at X = -10
        let r = 10.0;
        let pc = Piece {
            p: [-10.0, -15.0, 8.0],
            v: [0.0, 30.0, 0.0],
            a: [0.0, 0.0, 1.0],
            len: 20.0,
            tool: 0,
            op: 7,
            seg: 0,
            turn: None,
            frame: 0,
        };
        let sc = Scene::new(Shape::bar(r, 30.0), vec![flat(2.0)], vec![pc]);
        let down = [0.0, 0.0, -1.0];
        // in the slot: its floor at z = 8, op 7, normal up
        let h = sc.cast([-10.5, 0.0, 50.0], down, 1).unwrap();
        assert!((h.t - 42.0).abs() < 1e-9, "{}", h.t);
        assert_eq!(h.piece.map(|i| sc.pieces[i].op), Some(7));
        assert!((h.normal[2] - 1.0).abs() < 1e-9, "{:?}", h.normal);
        // beside it: the bar's own top
        let h = sc.cast([-13.0, 0.0, 50.0], down, 1).unwrap();
        assert!((h.t - 40.0).abs() < 1e-9 && h.piece.is_none());
        // before the cut is played: the bar's top in the slot too
        let h = sc.cast([-10.5, 0.0, 50.0], down, 0).unwrap();
        assert!((h.t - 40.0).abs() < 1e-9 && h.piece.is_none());
        // the slot's wall seen at a slant: the cylinder's side, its normal along -X
        let d = unit([1.0, 0.0, -1.0]);
        let o = sub([-8.0, 0.0, 9.0], mul(d, 30.0));
        let h = sc.cast(o, d, 1).unwrap();
        let p = add(o, mul(d, h.t));
        assert!(
            (p[0] + 8.0).abs() < 1e-9 && (p[2] - 9.0).abs() < 1e-9,
            "{p:?}"
        );
        assert!((h.normal[0] + 1.0).abs() < 1e-9, "{:?}", h.normal);
    }

    #[test]
    fn turning_spans_match_dense_poses() {
        // (asked: random rays against turning moves, against the tool's poses 0.01 degrees
        // apart; none may miss the volume, invent it, or leave it anywhere but its boundary)
        let mut seed = 987654321u64;
        let mut rnd = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % 1_000_000) as f64 / 1_000_000.0
        };
        let tools = [
            flat(1.5),
            ball(1.5),
            Solid {
                radius: 1.5875,
                ball: false,
                height: 20.0,
                cone: 1.0,
                tip: 0.0,
            },
            flat(0.4),
            ball(0.5),
            Solid {
                radius: 1.5875,
                ball: false,
                height: 20.0,
                cone: 0.0875,
                tip: 1.0,
            },
        ];
        let tol = 1.5 * TOL;
        let (mut checked, mut inside_checked, mut cases) = (0, 0, 0);
        let mut most_looks = 0;
        let mut all_looks: Vec<usize> = Vec::new();
        for case in 0..std::env::var("EXACT_CASES")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(600)
        {
            let t = tools[case % tools.len()];
            // a turning move: tip at machine (x, y, z) near the bar's surface (radius 10)
            let m0 = [rnd() * 4.0 - 2.0, rnd() * 4.0 - 2.0, 8.0 + rnd() * 3.0];
            let dm = mul([rnd() - 0.5, rnd() - 0.5, rnd() - 0.5], 2.0 * rnd());
            let da = (rnd() - 0.5) * 4f64.to_radians();
            let a0 = rnd() * std::f64::consts::TAU;
            let len = 4.0 + 4.0 * rnd();
            let speed = norm(dm) + (10.0 + t.radius) * da.abs();
            let want = (speed / pose_step(&t, TOL)).ceil() as u32 + 1;
            if want > 16 {
                continue;
            }
            cases += 1;
            let tr = Turn {
                m0,
                dm,
                a0,
                da,
                samples: want.max(3),
                // (the test's points anywhere the tool reaches, not only in a bar of radius 10)
                speed: norm(dm) + (norm(m0) + len + t.radius + norm(dm)) * da.abs(),
            };
            let (p0, d0) = tr.at(0.0);
            let (p1, d1) = tr.at(1.0);
            let pc = Piece {
                p: p0,
                v: sub(p1, p0),
                a: unit(add(d0, d1)),
                len,
                tool: 0,
                op: 1,
                seg: 0,
                turn: Some(tr),
                frame: 0,
            };
            // the reference: the tool every 0.01 degrees (and 2 µm of the tip's travel)
            let nref =
                ((da.abs().to_degrees() / 0.01).max(norm(dm) / 0.002).ceil() as usize).max(200);
            let poses: Vec<([f64; 3], [f64; 3])> =
                (0..=nref).map(|i| tr.at(i as f64 / nref as f64)).collect();
            // (the nearest pose then refined between its neighbours: the poses' own scallops out)
            let sd = |x: [f64; 3]| {
                let (mut bi, mut bv) = (0usize, f64::INFINITY);
                for (i, &(tip, a)) in poses.iter().enumerate() {
                    let v = sd_tool(&t, tip, a, len, x);
                    if v < bv {
                        bi = i;
                        bv = v;
                    }
                }
                let g = |f: f64| {
                    let (tip, a) = tr.at(f);
                    sd_tool(&t, tip, a, len, x)
                };
                let (mut lo, mut hi) = (
                    bi.saturating_sub(1) as f64 / nref as f64,
                    (bi + 1).min(nref) as f64 / nref as f64,
                );
                for _ in 0..60 {
                    let (m1, m2) = (lo + (hi - lo) / 3.0, hi - (hi - lo) / 3.0);
                    if g(m1) < g(m2) {
                        hi = m2;
                    } else {
                        lo = m1;
                    }
                }
                bv.min(g(0.5 * (lo + hi)))
            };
            // a ray at a point near the tool's path, from anywhere around
            let (pm, am) = tr.at(rnd());
            let aim = add(
                add(pm, mul(am, rnd() * 3.0)),
                mul(
                    [rnd() - 0.5, rnd() - 0.5, rnd() - 0.5],
                    2.0 * t.radius + 1.0,
                ),
            );
            let o = add(
                aim,
                mul(unit([rnd() - 0.5, rnd() - 0.5, rnd() - 0.5]), 25.0),
            );
            let d = unit(sub(aim, o));
            // along the ray: where the reference is inside
            let n = 2000;
            let ts: Vec<f64> = (0..=n).map(|i| 15.0 + 20.0 * i as f64 / n as f64).collect();
            let inside: Vec<f64> = ts.iter().map(|&tt| sd(add(o, mul(d, tt)))).collect();
            let ins: Vec<usize> = (0..=n).filter(|&i| inside[i] < -tol).collect();
            for q in 0..10 {
                // asked at a point inside (if any) or anywhere
                let tq = if q % 2 == 0 && !ins.is_empty() {
                    ts[ins[(rnd() * ins.len() as f64) as usize % ins.len()]]
                } else {
                    ts[(rnd() * n as f64) as usize]
                };
                let here = sd(add(o, mul(d, tq)));
                let eps = 1e-9;
                let got = holds(&pc, &t, add(o, mul(d, tq)), eps);
                checked += 1;
                match got {
                    None => assert!(
                        here > -tol,
                        "case {case}: missed: inside by {here} at t {tq} ({pc:?} {t:?} o {o:?} d {d:?})"
                    ),
                    Some(_) => {
                        inside_checked += 1;
                        assert!(here < tol, "case {case}: invented: outside by {here} at t {tq}");
                        // on as the cast goes (a pose held, out of it, again): no material passed
                        // over, and out at the volume's boundary in a few looks
                        let mut tt = tq;
                        let mut looks = 0;
                        while let Some(f) = holds(&pc, &t, add(o, mul(d, tt)), eps) {
                            let (exit, _) = exit_from(&pc, &t, o, d, f).expect("held, so met");
                            if exit <= tt + eps {
                                break;
                            }
                            let steps = 100;
                            for i in 0..=steps {
                                let u = tt + (exit - tt) * i as f64 / steps as f64;
                                let s = sd(add(o, mul(d, u)));
                                assert!(s < tol, "case {case}: passed over material ({s} at t {u}, from {tt} to {exit})");
                            }
                            tt = exit;
                            looks += 1;
                            assert!(looks < 64, "case {case}: still in after 64 looks");
                        }
                        most_looks = most_looks.max(looks);
                        all_looks.push(looks);
                        let s = sd(add(o, mul(d, tt)));
                        assert!(
                            s > -tol,
                            "case {case}: stopped inside by {s} at {tt} (asked at {tq}; {pc:?} {t:?} o {o:?} d {d:?})"
                        );
                    }
                }
            }
        }
        all_looks.sort();
        println!(
            "looks through one turning piece: most {most_looks}, median {}, 95% {}",
            all_looks[all_looks.len() / 2],
            all_looks[all_looks.len() * 95 / 100]
        );
        assert!(
            cases > 200 && checked > 2000 && inside_checked > 500,
            "{cases} {checked} {inside_checked}"
        );
    }
}
