//! Adaptive finishing (surface finish): the surface split by slope and curvature, each region
//! cut the way that holds one scallop height on the surface in the least time.
//!
//! Everything is read from the drop-cutter surface (where the tool's tip is when it rests on
//! the part, `z` over a grid): its slope is the part's at the contact, and its curvature the
//! part's moved by the ball's radius `R` (convex `rho` becomes `rho + R`, concave `rho - R`).
//! Between two passes whose ball centres are `c` apart (across them, on that surface), the cusp
//! is `c^2 / 8 (1/R - k)`, `k` the curvature there (convex positive): the same as the part's
//! stepover with the effective radius `R rho / (rho + R)` (convex) or `R rho / (rho - R)`
//! (concave). A sharp edge has `k = 1/R`: rolling over it needs no passes at all.
//!
//! - shallow: parallel rows along the region's long axis, each row's spacing what the tightest
//!   point of it needs (shrunk by the slope across the rows);
//! - steep: level contours, each level as far below the last as the surface there needs;
//! - between the two: whichever of them is shorter there;
//! - corners the ball cannot get into: a pencil pass along them.
//!
//! Round the bar (4-axis simultaneous, [`plan_bar`]) it is the same surface unrolled: x, the arc
//! at the part's largest radius for y, the tip's radius for z, the last row of cells beside the
//! first. Slopes, curvatures and spacings are the round surface's own. Rows run along the bar, round it
//! (all the way round: one helix, a ring at each end) or along a region's long axis, whichever
//! is quickest at the speed A turns; levels are at constant radius. Where rows would be cut with
//! the ball's tip, which does not move, the tool stands off the axis in Y
//! ([`Move::YOffset`]: the ball's centre stays where it is), to the side where least of the region
//! is still cut with it and as far as its shank stays clear.
//!
//! Steep and corners first, shallow last. Regions reach over each other by the overlap band,
//! the passes' ends staggered; passes are entered and left along themselves, never straight
//! down on the surface.

use super::facing::{Facing, Pt};
use super::rotary_wall::upright;
use super::three_axis::{descent_feed, DropCutter3, RestMap, REST_CLEAR};
#[allow(unused_imports)]
use crate::det::Det;
use crate::dropcutter::{Cutter, DropCutter, NearbyDrop};
use crate::job::{AdaptiveFinish, RotaryAdaptiveFinish};
use crate::toolpath::{gentle_descent, true_length, Builder, Move};

const UP: [f64; 3] = [0.0, 0.0, 1.0];

/// Real scallops against the theory's (runout, deflection, following error), without a
/// calibration.
pub const SCALLOP_FACTOR: f64 = 1.3;
/// The scallop (mm) at the slider's two ends, without a calibration.
pub const BEST_SCALLOP: f64 = 0.002;
pub const FASTEST_SCALLOP: f64 = 0.02;
/// The finish grades of the default profile: the largest scallop (mm) each stands for.
pub const GRADES: [(u32, f64); 3] = [(5, 0.005), (4, 0.01), (3, FASTEST_SCALLOP)];

/// The scallop (mm) the slider asks for: evenly by ratio from the best to the fastest.
pub fn target_scallop(finish: f64) -> f64 {
    let f = finish.clamp(0.0, 1.0);
    BEST_SCALLOP * (FASTEST_SCALLOP / BEST_SCALLOP).dpowf(f)
}

/// The slider's place for a scallop ([`target_scallop`] turned round).
pub fn finish_for(scallop: f64) -> f64 {
    ((scallop / BEST_SCALLOP).dlog10() / (FASTEST_SCALLOP / BEST_SCALLOP).dlog10()).clamp(0.0, 1.0)
}

/// The spacing on a flat of a ball of radius `r` that leaves cusps `cusp` high.
pub fn spacing(cusp: f64, r: f64) -> f64 {
    2.0 * (cusp * (2.0 * r - cusp.min(r))).sqrt()
}

/// Where on the slider each grade starts: `(position, grade)`, from the best on.
pub fn grade_ticks() -> Vec<(f64, u32)> {
    let span = (FASTEST_SCALLOP / BEST_SCALLOP).dlog10();
    let mut from = BEST_SCALLOP;
    GRADES
        .iter()
        .map(|&(g, upto)| {
            let at = (from / BEST_SCALLOP).dlog10() / span;
            from = upto;
            ((at * 1000.0).round() / 1000.0, g)
        })
        .collect()
}

/// About how fast the machine rapids (mm/min), and what each rapid costs besides (minutes).
const RAPID: f64 = 3000.0;
const RAPID_OVERHEAD: f64 = 0.0025;
/// Most points of the grid the surface is read on.
const MAX_POINTS: f64 = 400_000.0;
/// Most the passes are moved apart by a convex surface, as a multiple of a flat one's.
const MAX_OPENING: f64 = 3.0;
/// A slope this much past a split (degrees) is surely on its side of it; one nearer goes with
/// what it touches.
const HYSTERESIS: f64 = 3.0;
/// A bend inwards of the drop-cutter surface sharper than this (degrees, over two grid steps
/// each way) is a corner the ball cannot get into.
const CORNER_ANGLE: f64 = 25.0;
/// Thicker material over the surface than this (of the tool's diameter) is said: there is no
/// roughing before the finish, or not enough.
const THICK: f64 = 0.75;
/// The surface is a hollow from this curvature on (times the ball's radius).
const HOLLOW: f64 = 0.05;
/// Round the bar rows reach over the surface beside them where it rises no more than this over a
/// grid step.
const WALL: f64 = 3.0;
/// A flat tool finishes what is no steeper than this (degrees).
const FLAT_SLOPE: f64 = 1.5;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    /// Not cut (off the part, not selected, or a sharp edge the tool rolls over).
    None,
    Shallow,
    Transition,
    Steep,
}

/// The surface on its grid.
struct Field {
    x0: f64,
    y0: f64,
    h: f64,
    nx: usize,
    ny: usize,
    z: Vec<f64>,
    /// Cut here: the tool rests on the part (on the faces picked).
    on: Vec<bool>,
    /// Gradient and second derivatives (zx, zy, zxx, zxy, zyy), fitted without reaching over
    /// edges and corners.
    d: Vec<[f64; 5]>,
    /// Round the bar's axis: y is the arc at a radius of so much, z the tip's radius.
    round: Option<Round>,
}

/// The grid wrapped round the bar's axis.
#[derive(Clone, Copy)]
struct Round {
    /// The radius y is measured at.
    at: f64,
    /// The ball's radius (its centre is that much further out than its tip).
    ball: f64,
    /// All the way round: the last row of cells lies beside the first.
    full: bool,
}

impl Field {
    /// The length of a full turn, as y measures it.
    fn turn(&self) -> Option<f64> {
        self.round.map(|r| std::f64::consts::TAU * r.at)
    }
    fn wraps(&self) -> bool {
        self.round.is_some_and(|r| r.full)
    }
    /// How much longer (or shorter) than it reads a length along y is, for the ball's centre
    /// with its tip at `z`.
    fn stretch(&self, z: f64) -> f64 {
        self.round.map_or(1.0, |r| ((z + r.ball) / r.at).max(1e-3))
    }
    /// `p` by whole turns next to `q`.
    fn near(&self, p: [f64; 2], q: [f64; 2]) -> [f64; 2] {
        match self.turn() {
            Some(t) => [p[0], p[1] + ((q[1] - p[1]) / t).round() * t],
            None => p,
        }
    }
    /// How far apart two places are, round the axis the short way.
    fn gap(&self, p: [f64; 2], q: [f64; 2]) -> f64 {
        d2(self.near(p, q), q)
    }
    /// The cell above (`y` up) one, whose number is its own plus a row's.
    fn above(&self, c: usize) -> usize {
        let n = c + self.nx;
        if n >= self.len() && self.wraps() {
            n - self.len()
        } else {
            n
        }
    }
    /// The surface's lengths at a cell, per step along x and y: xx, xy, yy.
    fn metric(&self, c: usize) -> [f64; 3] {
        let [zx, zy, ..] = self.d[c];
        let w = self.stretch(self.z[c]);
        [1.0 + zx * zx, zx * zy, w * w + zy * zy]
    }
    /// The way straight up the surface at a cell, in plan.
    fn uphill(&self, c: usize) -> [f64; 2] {
        let [zx, zy, ..] = self.d[c];
        let w = self.stretch(self.z[c]);
        [zx, zy / (w * w)]
    }
    fn len(&self) -> usize {
        self.nx * self.ny
    }
    fn px(&self, i: usize) -> f64 {
        self.x0 + i as f64 * self.h
    }
    fn py(&self, j: usize) -> f64 {
        self.y0 + j as f64 * self.h
    }
    fn pos(&self, c: usize) -> [f64; 2] {
        [self.px(c % self.nx), self.py(c / self.nx)]
    }
    fn at(&self, p: [f64; 2]) -> usize {
        let i = ((p[0] - self.x0) / self.h).round().max(0.0) as usize;
        let j = if self.wraps() {
            ((p[1] - self.y0) / self.h)
                .round()
                .rem_euclid(self.ny as f64) as usize
        } else {
            ((p[1] - self.y0) / self.h).round().max(0.0) as usize
        };
        j.min(self.ny - 1) * self.nx + i.min(self.nx - 1)
    }
    fn inside(&self, p: [f64; 2]) -> bool {
        let e = 0.501 * self.h;
        p[0] >= self.x0 - e
            && p[0] <= self.px(self.nx - 1) + e
            && (self.wraps() || (p[1] >= self.y0 - e && p[1] <= self.py(self.ny - 1) + e))
    }
    /// The cell `k` steps of `d` from `c`.
    fn step(&self, c: usize, d: (isize, isize), k: isize) -> Option<usize> {
        let i = (c % self.nx) as isize + d.0 * k;
        let mut j = (c / self.nx) as isize + d.1 * k;
        if self.wraps() {
            j = j.rem_euclid(self.ny as isize);
        }
        (i >= 0 && j >= 0 && i < self.nx as isize && j < self.ny as isize)
            .then(|| j as usize * self.nx + i as usize)
    }

    /// The steepest one-sided slope at a cell (degrees): a wall's two sides are both steep.
    fn steepest(&self, c: usize) -> f64 {
        let z = self.z[c];
        let side = |d: (isize, isize)| {
            [1, -1]
                .iter()
                .filter_map(|&k| self.step(c, d, k))
                .map(|n| (self.z[n] - z).abs())
                .fold(0.0, f64::max)
        };
        (side((1, 0)).dhypot(side((0, 1)) / self.stretch(z)) / self.h)
            .datan()
            .to_degrees()
    }

    /// The curvature of the surface at a cell (1/mm, convex positive) along the direction
    /// (a, b) in plan.
    fn curvature(&self, c: usize, a: f64, b: f64) -> f64 {
        let [zx, zy, zxx, zxy, zyy] = self.d[c];
        if let Some(Round { at, ball, .. }) = self.round {
            // (a surface of radius rho over x and the angle)
            let rho = (self.z[c] + ball).max(1e-3);
            let (rt, rxt, rtt, t) = (zy * at, zxy * at, zyy * at * at, b / at);
            let i = a * a * (1.0 + zx * zx) + 2.0 * a * t * zx * rt + t * t * (rho * rho + rt * rt);
            if i < 1e-18 {
                return 0.0;
            }
            let n = (1.0 + zx * zx + (rt / rho).powi(2)).sqrt();
            let ii = a * a * zxx
                + 2.0 * a * t * (rxt - zx * rt / rho)
                + t * t * (rtt - rho - 2.0 * rt * rt / rho);
            return -ii / (i * n);
        }
        let l2 = a * a + b * b + (a * zx + b * zy).powi(2);
        if l2 < 1e-18 {
            return 0.0;
        }
        -(a * a * zxx + 2.0 * a * b * zxy + b * b * zyy) / (l2 * (1.0 + zx * zx + zy * zy).sqrt())
    }
}

/// Fit the derivatives: a quadratic over a window round each cell, the window moved aside where
/// that fits better (so not over an edge or a corner).
fn fit(z: &[f64], nx: usize, ny: usize, h: f64, m: usize) -> Vec<[f64; 5]> {
    let mi = m as isize;
    let w = (2 * m + 1) as f64;
    let s2: f64 = (-mi..=mi).map(|i| (i * i) as f64).sum();
    let mean = s2 / w;
    let q2: f64 = (-mi..=mi).map(|i| ((i * i) as f64 - mean).powi(2)).sum();
    // per row: the sums of v, i v, (i^2 - mean) v and v^2 over the window
    let mut row: Vec<[f64; 4]> = vec![[0.0; 4]; nx * ny];
    let base = z.iter().sum::<f64>() / z.len().max(1) as f64;
    for j in 0..ny {
        for i in m..nx.saturating_sub(m) {
            let mut s = [0.0; 4];
            for k in -mi..=mi {
                let v = z[j * nx + (i as isize + k) as usize] - base;
                s[0] += v;
                s[1] += k as f64 * v;
                s[2] += ((k * k) as f64 - mean) * v;
                s[3] += v * v;
            }
            row[j * nx + i] = s;
        }
    }
    // per window wholly on the grid: its derivatives per step, and how badly it fits
    let mut win: Vec<([f64; 5], f64)> = vec![([0.0; 5], f64::INFINITY); nx * ny];
    for j in m..ny.saturating_sub(m) {
        for i in m..nx.saturating_sub(m) {
            let mut s = [0.0; 7];
            for k in -mi..=mi {
                let r = row[(j as isize + k) as usize * nx + i];
                let k = k as f64;
                s[0] += r[0];
                s[1] += r[1];
                s[2] += k * r[0];
                s[3] += r[2];
                s[4] += k * r[1];
                s[5] += (k * k - mean) * r[0];
                s[6] += r[3];
            }
            let (a1, a2) = (s[1] / (w * s2), s[2] / (w * s2));
            let (b1, b3) = (s[3] / (w * q2), s[5] / (w * q2));
            let b2 = s[4] / (s2 * s2);
            let left = s[6]
                - s[0] * s[0] / (w * w)
                - a1 * s[1]
                - a2 * s[2]
                - b1 * s[3]
                - b3 * s[5]
                - b2 * s[4];
            win[j * nx + i] = ([a1, a2, 2.0 * b1, b2, 2.0 * b3], left.max(0.0));
        }
    }
    let mut out = vec![[0.0; 5]; nx * ny];
    for j in 0..ny as isize {
        for i in 0..nx as isize {
            // the window round it, moved onto the grid near its edge; else one beside it
            // where that fits clearly better
            let home = (
                i.clamp(mi, (nx as isize - 1 - mi).max(mi)),
                j.clamp(mi, (ny as isize - 1 - mi).max(mi)),
            );
            let mut best = (f64::INFINITY, [0.0; 5]);
            for (n, (oi, oj)) in [
                (0, 0),
                (mi, 0),
                (-mi, 0),
                (0, mi),
                (0, -mi),
                (mi, mi),
                (-mi, mi),
                (mi, -mi),
                (-mi, -mi),
            ]
            .into_iter()
            .enumerate()
            {
                let (a, c) = if n == 0 { home } else { (i + oi, j + oj) };
                if a < 0 || c < 0 || a >= nx as isize || c >= ny as isize {
                    continue;
                }
                let (d, e) = win[c as usize * nx + a as usize];
                let e = if n == 0 { e } else { 1.5 * e + 1e-9 };
                if e < best.0 {
                    let (u, v) = ((i - a) as f64, (j - c) as f64);
                    best = (
                        e,
                        [
                            (d[0] + d[2] * u + d[3] * v) / h,
                            (d[1] + d[3] * u + d[4] * v) / h,
                            d[2] / (h * h),
                            d[3] / (h * h),
                            d[4] / (h * h),
                        ],
                    );
                }
            }
            out[j as usize * nx + i as usize] = best.1;
        }
    }
    out
}

/// The second derivatives averaged over the cells round each that face about the same way (a
/// mesh's facets are flat, the surface they stand for is not).
fn average_bends(f: &mut Field) {
    let old = f.d.clone();
    for c in 0..f.len() {
        let mut s = [0.0; 3];
        let mut n = 0.0;
        for dj in -2..=2 {
            for di in -2..=2 {
                let Some(k) = f.step(c, (1, 0), di).and_then(|k| f.step(k, (0, 1), dj)) else {
                    continue;
                };
                if f.on[k] && (old[k][0] - old[c][0]).abs() + (old[k][1] - old[c][1]).abs() < 0.35 {
                    for (a, v) in s.iter_mut().zip(&old[k][2..]) {
                        *a += v;
                    }
                    n += 1.0;
                }
            }
        }
        if n > 0.0 {
            for (v, a) in f.d[c][2..].iter_mut().zip(s) {
                *v = a / n;
            }
        }
    }
}

fn around(f: &Field, c: usize) -> impl Iterator<Item = usize> {
    let (nx, ny, wraps) = (f.nx, f.ny, f.wraps());
    let (i, j) = ((c % nx) as isize, (c / nx) as isize);
    (-1..=1isize)
        .flat_map(move |dj| (-1..=1isize).map(move |di| (i + di, j + dj)))
        .filter(move |&(a, b)| {
            (a, b) != (i, j) && a >= 0 && a < nx as isize && (wraps || (b >= 0 && b < ny as isize))
        })
        .map(move |(a, b)| b.rem_euclid(ny as isize) as usize * nx + a as usize)
}

/// Connected groups (8 neighbours) of the cells `of` is true for: each cell's group + 1, and
/// the groups' cells.
fn groups(of: &[bool], f: &Field) -> (Vec<u32>, Vec<Vec<usize>>) {
    let mut id = vec![0u32; of.len()];
    let mut all = Vec::new();
    for s in 0..of.len() {
        if !of[s] || id[s] != 0 {
            continue;
        }
        let g = all.len() as u32 + 1;
        id[s] = g;
        let mut cells = vec![s];
        let mut k = 0;
        while k < cells.len() {
            let c = cells[k];
            k += 1;
            for n in around(f, c) {
                if of[n] && id[n] == 0 {
                    id[n] = g;
                    cells.push(n);
                }
            }
        }
        all.push(cells);
    }
    (id, all)
}

/// How far each cell the surface is cut at is from the groups' own (mm, up to `reach`), and
/// whose it is nearest.
fn reach_out(f: &Field, id: &[u32], reach: f64, walls: bool) -> (Vec<f32>, Vec<u32>) {
    let mut dist = vec![f32::INFINITY; f.len()];
    let mut own = id.to_vec();
    let mut now: Vec<usize> = Vec::new();
    for c in 0..f.len() {
        if id[c] != 0 {
            dist[c] = 0.0;
            now.push(c);
        }
    }
    let (s, g) = (f.h as f32, (f.h * std::f64::consts::SQRT_2) as f32);
    while !now.is_empty() {
        let mut next = Vec::new();
        for &c in &now {
            for n in around(f, c) {
                let across = n % f.nx != c % f.nx && n / f.nx != c / f.nx;
                let v = dist[c] + if across { g } else { s };
                // (round the bar not up or down a wall: its levels reach the foot)
                if f.round.is_some() && !walls && (f.z[n] - f.z[c]).abs() > WALL * f.h {
                    continue;
                }
                if v < dist[n] - 1e-6 && v as f64 <= reach + 1e-6 && f.on[n] {
                    dist[n] = v;
                    own[n] = own[c];
                    next.push(n);
                }
            }
        }
        now = next;
    }
    (dist, own)
}

/// What the planner needs everywhere.
struct Ctx<'a> {
    part: Part<'a>,
    op: &'a AdaptiveFinish,
    f: Field,
    /// Stock left, up.
    up: f64,
    /// Where the ball cuts with its tip: up to this slope (its tangent), the spacing's share.
    tip: (f64, f64),
    /// The same slope (degrees), without a profile too.
    tip_slope: f64,
    /// In hollows: the spacing's share.
    hollow: f64,
    /// Along corners: the feed's share.
    corner_feed: f64,
    /// The ball's radius.
    r: f64,
    /// The spacing on a flat.
    flat: f64,
    band: f64,
    tol: f64,
    sample: f64,
    safe: f64,
    top: f64,
    rest: Option<Rest<'a>>,
}

/// The part under the tool: on a vise dropped on from above; round the bar, towards its axis.
enum Part<'a> {
    Flat(&'a DropCutter3),
    Bar(Bar<'a>),
}

/// What a bar has besides.
struct Bar<'a> {
    dc: NearbyDrop<'a>,
    /// The tool off the axis (its shank's clearance): reaching that far.
    offset: Option<NearbyDrop<'a>>,
    /// (Mar: "check shank and holder against the blades and lean off only as far as is safe") the
    /// tool's shank and holder off the axis, each dropped as a flat cylinder of its radius, and how
    /// far above the tip it starts.
    body: Vec<(NearbyDrop<'a>, f64)>,
    /// The tool's own ball (the one planned with is wider by the axial stock to leave).
    ball: f64,
    /// Most the tool is put off the axis in Y (0: never).
    y_most: f64,
    /// Most A turns (deg/min).
    a_rate: f64,
    /// How fast A turns by rapid (deg/min): slower than it cuts on the Z1.
    a_rapid: f64,
    /// By how much the pass being cut is turned from where it was planned (whole turns, as y).
    turned: SyncCell,
    /// How far off the axis in Y the tool is.
    y: SyncCell,
    /// With `follow_walls`: the steep levels' points turned to face the walls.
    facing: Option<&'a Facing<'a>>,
}

/// A number set and read as a `Cell<f64>` is, that a context shared with the threads asking
/// ahead may hold (they never use it: only the vise's planning is asked ahead).
struct SyncCell(std::sync::atomic::AtomicU64);

impl SyncCell {
    fn new(v: f64) -> SyncCell {
        SyncCell(std::sync::atomic::AtomicU64::new(v.to_bits()))
    }
    fn get(&self) -> f64 {
        f64::from_bits(self.0.load(std::sync::atomic::Ordering::Relaxed))
    }
    fn set(&self, v: f64) {
        self.0
            .store(v.to_bits(), std::sync::atomic::Ordering::Relaxed)
    }
}

/// The material left over the surface: how high a rapid must be over a place, read every
/// `cell` along the way.
#[derive(Clone, Copy)]
struct Rest<'a> {
    over: &'a (dyn Fn(f64, f64) -> f64 + Sync),
    cell: f64,
    /// Round the bar: the stock grown by the shank's and the holder's radius, and how far above
    /// the tip each starts (a low link keeps them over it).
    body: &'a [(crate::sim::RadialMap, f64)],
}

/// One pass: its points (the tool's tip), and whether it goes round (its last point its first
/// again).
#[derive(Clone)]
struct Pass {
    pts: Vec<[f64; 3]>,
    closed: bool,
}

impl Pass {
    /// How far round the axis (as y) a closed pass ends from where it began: whole turns.
    fn round(&self) -> f64 {
        match (self.pts.first(), self.pts.last()) {
            (Some(a), Some(b)) if self.closed => b[1] - a[1],
            _ => 0.0,
        }
    }
    /// The pass moved along y.
    fn moved(mut self, by: f64) -> Pass {
        if by != 0.0 {
            self.pts.iter_mut().for_each(|p| p[1] += by);
        }
        self
    }
}

fn d2(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).dhypot(a[1] - b[1])
}
fn xy(p: [f64; 3]) -> [f64; 2] {
    [p[0], p[1]]
}
fn d3(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

impl Ctx<'_> {
    fn z(&self, x: f64, y: f64) -> f64 {
        self.up
            + match &self.part {
                Part::Flat(dc) => dc.z_at(x, y, self.op.floor),
                Part::Bar(bar) => bar.dc.tip(x, self.angle(y), 0.0, self.op.floor),
            }
    }

    /// The A (degrees) at a y round the bar.
    fn angle(&self, y: f64) -> f64 {
        (y / self.f.round.map_or(1.0, |r| r.at)).to_degrees()
    }

    /// Where the tool is (as the pass it is on was planned).
    fn here(&self, b: &Builder) -> Option<[f64; 3]> {
        match &self.part {
            Part::Flat(_) => b.p3,
            Part::Bar(bar) => {
                let at = self.f.round.map_or(1.0, |r| r.at);
                Some([b.x?, b.a.to_radians() * at - bar.turned.get(), b.r?])
            }
        }
    }

    /// A feed move there.
    fn line(&self, b: &mut Builder, p: [f64; 3], feed: f64) {
        match &self.part {
            Part::Flat(_) => b.line3(p[0], p[1], p[2], UP, feed),
            Part::Bar(bar) => {
                let a = self.angle(p[1] + bar.turned.get());
                let (x0, r0) = (b.x.unwrap_or(p[0]), b.r.unwrap_or(p[2]));
                // (no faster than A turns)
                let da = (a - b.a).abs();
                let len = true_length(p[0] - x0, p[2] - r0, a - b.a, r0, p[2]);
                let most = if da > 1e-9 {
                    len * bar.a_rate / da
                } else {
                    f64::INFINITY
                };
                b.cut(p[0], p[2], a, feed.min(most), self.op.plunge_feed);
            }
        }
    }

    /// Straight up or down by rapid.
    fn rapid_to(&self, b: &mut Builder, z: f64) {
        match &self.part {
            Part::Flat(_) => b.rapid3(None, None, Some(z)),
            Part::Bar(_) => b.rapid_r(z),
        }
    }

    /// By rapid, up at the safe height, to over `p`.
    fn rapid_over(&self, b: &mut Builder, p: [f64; 3]) {
        match &self.part {
            Part::Flat(_) => b.rapid3(Some(p[0]), Some(p[1]), None),
            Part::Bar(bar) => {
                // the turn nearest to where A is
                let t = self.f.turn().unwrap_or(1.0);
                let now = self.angle(p[1] + bar.turned.get());
                let k = ((b.a - now) / 360.0).round();
                bar.turned.set(bar.turned.get() + k * t);
                b.rapid(Some(p[0]), None, Some(self.angle(p[1] + bar.turned.get())));
            }
        }
    }

    /// The tool `y` off the axis from here on (round the bar).
    fn offset(&self, b: &mut Builder, y: f64) {
        if let Part::Bar(bar) = &self.part {
            if bar.y.get() != y {
                b.rapid_r(self.safe);
                bar.y.set(y);
                b.moves.push(Move::YOffset {
                    y,
                    ball_r: bar.ball,
                });
            }
        }
    }

    fn y(&self) -> f64 {
        match &self.part {
            Part::Flat(_) => 0.0,
            Part::Bar(bar) => bar.y.get(),
        }
    }

    /// How far from its tip (degrees round it) the ball touches the surface at a cell, the tool
    /// `y` off the axis.
    fn touches(&self, c: usize, y: f64) -> f64 {
        let [zx, zy, ..] = self.f.d[c];
        let zy = zy / self.f.stretch(self.f.z[c]);
        // the tool's axis leans by what it is off the radius
        let rho = (self.f.z[c] + self.r).max(1e-3);
        let s = (y / rho).clamp(-1.0, 1.0);
        let up = (1.0 - s * s).sqrt();
        let l = (1.0 + zx * zx + zy * zy).sqrt();
        ((up + zy * s) / l).clamp(-1.0, 1.0).dacos().to_degrees()
    }

    /// The spacing of ball centres across the passes where the surface curves `k` across them.
    fn centres(&self, k: f64) -> f64 {
        let open = (1.0 - self.r * k).max(1.0 / (MAX_OPENING * MAX_OPENING));
        // (a hollow: by its own grades)
        let flat = if self.r * k < -HOLLOW {
            self.flat * self.hollow
        } else {
            self.flat
        };
        (flat / open.sqrt()).max(0.3 * flat)
    }

    /// The spacing in plan of rows along `u` at a cell.
    fn row_step(&self, c: usize, u: [f64; 2]) -> f64 {
        let [zx, zy, ..] = self.f.d[c];
        let w = [-u[1], u[0]];
        let on_tip = match self.f.round {
            Some(_) => self.touches(c, self.y()).to_radians().dtan() < self.tip.0,
            None => zx.dhypot(zy) < self.tip.0,
        };
        let share = if on_tip { self.tip.1 } else { 1.0 };
        if self.f.round.is_some() {
            let [xx, xy, yy] = self.f.metric(c);
            let g = |p: [f64; 2], q: [f64; 2]| {
                p[0] * q[0] * xx + (p[0] * q[1] + p[1] * q[0]) * xy + p[1] * q[1] * yy
            };
            let (uu, uw, ww) = (g(u, u), g(u, w), g(w, w));
            let a = -uw / uu;
            let k = self.f.curvature(c, a * u[0] + w[0], a * u[1] + w[1]);
            return share * self.centres(k) / (ww - uw * uw / uu).max(1e-12).sqrt();
        }
        let (zu, zw) = (zx * u[0] + zy * u[1], zx * w[0] + zy * w[1]);
        // across the row, on the surface
        let a = -zu * zw / (1.0 + zu * zu);
        let k = self.f.curvature(c, a * u[0] + w[0], a * u[1] + w[1]);
        share * self.centres(k) * ((1.0 + zu * zu) / (1.0 + zu * zu + zw * zw)).sqrt()
    }

    /// The spacing on the surface (not in plan: see [`Ctx::row_step`]) of passes along `u` at a
    /// cell.
    fn surface_step(&self, c: usize, u: [f64; 2]) -> f64 {
        let [zx, zy, ..] = self.f.d[c];
        let w = [-u[1], u[0]];
        let on_tip = match self.f.round {
            Some(_) => self.touches(c, self.y()).to_radians().dtan() < self.tip.0,
            None => zx.dhypot(zy) < self.tip.0,
        };
        let share = if on_tip { self.tip.1 } else { 1.0 };
        let k = if self.f.round.is_some() {
            let [xx, xy, yy] = self.f.metric(c);
            let g = |p: [f64; 2], q: [f64; 2]| {
                p[0] * q[0] * xx + (p[0] * q[1] + p[1] * q[0]) * xy + p[1] * q[1] * yy
            };
            let a = -g(u, w) / g(u, u).max(1e-12);
            self.f.curvature(c, a * u[0] + w[0], a * u[1] + w[1])
        } else {
            let (zu, zw) = (zx * u[0] + zy * u[1], zx * w[0] + zy * w[1]);
            let a = -zu * zw / (1.0 + zu * zu);
            self.f.curvature(c, a * u[0] + w[0], a * u[1] + w[1])
        };
        share * self.centres(k)
    }

    /// The spacing on the surface of level contours at a cell.
    fn level_step(&self, c: usize) -> f64 {
        let [ux, uy] = self.f.uphill(c);
        self.centres(self.f.curvature(c, ux, uy))
    }

    /// The highest a rapid must be over the straight way from `a` to `b`.
    fn over(&self, a: [f64; 2], b: [f64; 2], z: f64) -> f64 {
        let Some(rest) = self.rest else {
            return self.safe;
        };
        let n = ((d2(a, b) / rest.cell).ceil() as usize).max(1);
        let mut hi = z;
        for k in 0..=n {
            let t = k as f64 / n as f64;
            hi = hi.max((rest.over)(
                a[0] + (b[0] - a[0]) * t,
                a[1] + (b[1] - a[1]) * t,
            ));
            // (round the bar, the shank and the holder over what is beside the ball: a ball with
            // a wide shank, flutes short, meets a blade the tip alone clears)
            for (m, h) in rest.body {
                let (x, y) = (a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t);
                hi = hi.max(stock_at(m, x, self.angle(y), self.top) - h);
            }
        }
        (hi + REST_CLEAR).min(self.safe)
    }

    /// What a link from `q` to above `p` costs (minutes), `up` the height it may go low over the
    /// material at and `start` where it comes down to by rapid: low (up, across at the feed, down)
    /// and high (up to the safe height, over by rapid, down).
    ///
    /// On a vise it is as it always was: the way in the plane at the feed against at the rapid
    /// rate. Round the bar A turns by rapid slower than the linear axes move (1,800 deg/min on
    /// the Z1), and that turn is most of a rapid link there; the way across low is the ball's
    /// centre's, and no faster than A turns by feed.
    fn link_minutes(&self, q: [f64; 3], p: [f64; 3], up: f64, start: f64) -> (f64, f64) {
        let Part::Bar(bar) = &self.part else {
            let d = d2(xy(q), xy(p));
            let low = d / self.op.feed.max(1.0);
            let high = 2.0 * (self.safe - up) / RAPID + 2.0 * RAPID_OVERHEAD + d / RAPID;
            return (low, high);
        };
        let dx = (p[0] - q[0]).abs();
        let turn = (self.angle(p[1]) - self.angle(q[1])).abs();
        let arc = (up + bar.ball).max(0.0) * turn.to_radians();
        let low = (dx.hypot(arc) / self.op.feed.max(1.0)).max(turn / bar.a_rate.max(1.0))
            + ((up - q[2]).max(0.0) + (up - start).max(0.0)) / RAPID
            + 3.0 * RAPID_OVERHEAD;
        let over = (dx / RAPID).max(turn / bar.a_rapid.max(1.0));
        let high = ((self.safe - q[2]).max(0.0) + (self.safe - start).max(0.0)) / RAPID
            + over
            + 4.0 * RAPID_OVERHEAD;
        (low, high)
    }

    /// To above `p` by rapid from wherever the tool is, then down to it by feed.
    fn go(&self, b: &mut Builder, p: [f64; 3], first: bool) {
        let start = match self.rest {
            // (off the axis the tool leans over what is beside it)
            Some(r) if self.y() == 0.0 => ((r.over)(p[0], p[1]) + REST_CLEAR)
                .min(self.top + 1.0)
                .max(p[2]),
            _ => (self.top + 1.0).max(p[2]),
        };
        // a short way low over the material at the feed, if that is quicker than up to the
        // safe height and back
        if let (false, Some(q), Some(_), true) = (first, self.here(b), self.rest, self.y() == 0.0) {
            let planned = p;
            let p = self.close(p, q);
            let up = self.over(xy(q), xy(p), q[2].max(start));
            let (low, high) = self.link_minutes(q, p, up, start);
            if up < self.safe && low <= high {
                self.rapid_to(b, up);
                self.line(b, [p[0], p[1], up], self.op.feed);
                if start < up {
                    self.rapid_to(b, start);
                }
                self.line(b, p, self.op.plunge_feed);
                self.turn_on(p[1] - planned[1]);
                return;
            }
        }
        self.rapid_to(b, self.safe);
        self.rapid_over(b, p);
        self.rapid_to(b, start);
        self.line(b, p, self.op.plunge_feed);
    }

    /// `p` by whole turns next to `q`.
    fn close(&self, p: [f64; 3], q: [f64; 3]) -> [f64; 3] {
        let [x, y] = self.f.near(xy(p), xy(q));
        [x, y, p[2]]
    }

    /// What was planned is cut `by` further round from here on (whole turns).
    fn turn_on(&self, by: f64) {
        if let Part::Bar(bar) = &self.part {
            bar.turned.set(bar.turned.get() + by);
        }
    }

    fn feed_to(&self, b: &mut Builder, p: [f64; 3]) {
        // (round the bar the move itself carries how fast it may come down)
        let feed = match (b.p3, &self.part) {
            (Some(q), Part::Flat(_)) => {
                descent_feed(q, p, self.op.feed, self.op.plunge_feed, b.ramp_tan)
            }
            _ => self.op.feed,
        };
        self.line(b, p, feed);
    }

    /// Straight on the surface to `p`, split where it rises above the straight move.
    fn surface_to(&self, b: &mut Builder, p: [f64; 3], depth: u32) {
        if let (Some(q), true) = (self.here(b), depth < 10) {
            if d2(xy(q), xy(p)) > 0.004 {
                let m = [0.5 * (q[0] + p[0]), 0.5 * (q[1] + p[1])];
                let zm = self.z(m[0], m[1]);
                // (round the bar, a steep move looked at more closely; and one longer than the
                // passes' own, a link from row to row: Mar's impeller, a link 2.5 mm across the
                // hub sound at its middle, 0.04 mm into it a quarter of the way along)
                let steep = self.f.round.is_some()
                    && ((p[2] - q[2]).abs() > 0.7 * d2(xy(q), xy(p))
                        || d2(xy(q), xy(p)) > 2.0 * self.sample);
                let under = |t: f64| {
                    let m = [0, 1, 2].map(|k| q[k] + (p[k] - q[k]) * t);
                    self.z(m[0], m[1]) > m[2] + self.tol
                };
                // (on a vise, a wall between the two: split down to it)
                let wall = self.f.round.is_none()
                    && super::three_axis::off_line(&|x, y| self.z(x, y), q, p, zm, self.tol);
                if wall
                    || zm > 0.5 * (q[2] + p[2]) + self.tol
                    || (steep && (under(0.25) || under(0.75)))
                {
                    self.surface_to(b, [m[0], m[1], zm], depth + 1);
                    self.surface_to(b, p, depth + 1);
                    return;
                }
            }
        }
        if let (Some(q), Some(_)) = (self.here(b), self.f.round) {
            // (round the bar, over a wall: up it, across, down)
            let d = d2(xy(q), xy(p));
            if (p[2] - q[2]).abs() > 2.0 * d + self.tol {
                // (a survey part, bosses on a bar: off a boss's edge the ball rolls down and
                // then falls sheer, the edge a quarter of the way along a short move, the
                // middle already down on the bar; the straight move 0.15 mm under the edge)
                let under = |t: f64| {
                    let m = [0, 1, 2].map(|k| q[k] + (p[k] - q[k]) * t);
                    self.z(m[0], m[1]) > m[2] + self.tol
                };
                if under(0.25) || under(0.5) || under(0.75) {
                    let top = q[2].max(p[2]);
                    self.feed_to(b, [q[0], q[1], top]);
                    self.feed_to(b, [p[0], p[1], top]);
                }
            }
        }
        self.feed_to(b, p);
    }

    /// How far a lead rises, over what length.
    fn lead_size(&self) -> (f64, f64) {
        let rise = (0.25 * self.r).clamp(0.1, 0.5);
        (rise, 4.0 * rise)
    }

    /// The way off a pass's end `p` (`next` the point before it): straight on along it,
    /// rising clear, never below the surface. (Onto its start: the same, backwards.)
    fn lead(&self, p: [f64; 3], next: [f64; 3]) -> Vec<[f64; 3]> {
        let l = d2(xy(p), xy(next)).max(1e-9);
        let u = [(p[0] - next[0]) / l, (p[1] - next[1]) / l];
        let g = ((p[2] - next[2]) / l).clamp(-1.5, 1.5);
        let (rise, len) = self.lead_size();
        (1..=8)
            .map(|k| {
                let t = k as f64 / 8.0;
                let (x, y) = (p[0] + u[0] * len * t, p[1] + u[1] * len * t);
                let z = (p[2] + g * len * t).max(self.z(x, y));
                [x, y, z + rise * t * t]
            })
            .collect()
    }

    /// [`Ctx::lead`] if its straight moves stay off the surface ([`Ctx::clear`]): each point made
    /// and its move looked at before the next, none once a move is not clear.
    fn lead_clear(&self, p: [f64; 3], next: [f64; 3]) -> Option<Vec<[f64; 3]>> {
        let l = d2(xy(p), xy(next)).max(1e-9);
        let u = [(p[0] - next[0]) / l, (p[1] - next[1]) / l];
        let g = ((p[2] - next[2]) / l).clamp(-1.5, 1.5);
        let (rise, len) = self.lead_size();
        let mut out = Vec::with_capacity(8);
        let mut a = p;
        for k in 1..=8 {
            let t = k as f64 / 8.0;
            let (x, y) = (p[0] + u[0] * len * t, p[1] + u[1] * len * t);
            let z = (p[2] + g * len * t).max(self.z(x, y));
            let q = [x, y, z + rise * t * t];
            if !self.clear(a, &[q]) {
                return None;
            }
            out.push(q);
            a = q;
        }
        Some(out)
    }

    /// The way off `pts`'s end: back along it, rising.
    fn back_lead(&self, pts: impl Iterator<Item = [f64; 3]>) -> Vec<[f64; 3]> {
        let (rise, len) = self.lead_size();
        let mut out = Vec::new();
        let (mut s, mut at) = (0.0, None);
        for p in pts {
            if let Some(a) = at {
                s += d3(a, p);
                let t = (s / len).min(1.0);
                out.push([p[0], p[1], p[2] + rise * t * t]);
            }
            at = Some(p);
            if s >= len {
                break;
            }
        }
        out
    }

    /// Whether the straight moves of a way from `p` stay off the surface.
    fn clear(&self, p: [f64; 3], way: &[[f64; 3]]) -> bool {
        let mut a = p;
        way.iter().all(|&q| {
            let ok = [0.25, 0.5, 0.75].iter().all(|&t| {
                let m = [0, 1, 2].map(|k| a[k] + (q[k] - a[k]) * t);
                self.z(m[0], m[1]) <= m[2] + 2.0 * self.tol
            });
            a = q;
            ok
        })
    }

    /// The way onto a pass (from the pass outwards), or off it.
    fn pass_lead(&self, pass: &Pass, end: bool) -> Vec<[f64; 3]> {
        let n = pass.pts.len();
        if pass.closed {
            // on round it (a ring round the axis ends a turn on from where it began)
            let by = pass.round();
            let moved = |p: [f64; 3], d: f64| [p[0], p[1] + d, p[2]];
            if end {
                self.back_lead(pass.pts.iter().map(|&p| moved(p, by)))
            } else {
                self.back_lead(pass.pts.iter().rev().map(|&p| moved(p, -by)))
            }
        } else {
            let (p, next) = if end {
                (pass.pts[n - 1], pass.pts[n - 2])
            } else {
                (pass.pts[0], pass.pts[1])
            };
            // (round the bar, the lead's points made and looked at in turn, stopped at the first
            // move into the surface: most passes cut on picked faces end at an edge they keep
            // off, and the rest of a lead there was surface checks for nothing)
            let out = if self.f.round.is_none() {
                Some(self.lead(p, next))
            } else {
                self.lead_clear(p, next)
            };
            if let Some(out) = out {
                out
            } else if end {
                // (a wall ahead: back over itself)
                self.back_lead(pass.pts.iter().rev().cloned())
            } else {
                self.back_lead(pass.pts.iter().cloned())
            }
        }
    }

    /// In along a lead (given from the pass outwards) to `p`.
    fn enter(&self, b: &mut Builder, lead: &[[f64; 3]], p: [f64; 3], first: &mut bool) {
        let mut way = lead.iter().rev().cloned();
        self.go(b, way.next().unwrap_or(p), *first);
        *first = false;
        for q in way {
            self.lead_to(b, q);
        }
        self.lead_to(b, p);
    }

    /// Along a lead: round the bar over an edge that stands up, not through it.
    fn lead_to(&self, b: &mut Builder, p: [f64; 3]) {
        if let (Some(q), Some(_)) = (self.here(b), self.f.round) {
            if (p[2] - q[2]).abs() > 2.0 * d2(xy(q), xy(p)) {
                let top = q[2].max(p[2]);
                self.feed_to(b, [q[0], q[1], top]);
                self.feed_to(b, [p[0], p[1], top]);
            }
        }
        if let (Some(q), None) = (self.here(b), self.f.round) {
            self.over_to(b, q, p, 0);
            return;
        }
        self.feed_to(b, p);
    }

    /// (On a vise) a lead's move from `q`, where the tool is, to `p`: over what stands between.
    fn over_to(&self, b: &mut Builder, q: [f64; 3], p: [f64; 3], depth: u32) {
        let d = d2(xy(q), xy(p));
        let up = (p[2] - q[2]).abs();
        if depth < 10 && d > 0.02 {
            let at = |t: f64| [0, 1, 2].map(|k| q[k] + (p[k] - q[k]) * t);
            let rises = [0.25, 0.5, 0.75].iter().any(|&t| {
                let m = at(t);
                self.z(m[0], m[1]) > m[2] + 2.0 * self.tol
            });
            if rises || up > d {
                let mut m = at(0.5);
                m[2] = m[2].max(self.z(m[0], m[1]));
                self.over_to(b, q, m, depth + 1);
                self.over_to(b, m, p, depth + 1);
                return;
            }
        }
        self.feed_to(b, p);
    }

    fn leave(&self, b: &mut Builder, pass: &Pass) {
        for p in self.pass_lead(pass, true) {
            self.lead_to(b, p);
        }
    }
}

/// A level's contours on `cells` (each by its lower corner) where `keep` says: oriented with the
/// part on the tool's right, each crossing exactly where the tool rests at that height, or a
/// hair off.
/// (`walls`: where walls cross the grid's edges, the same at every level.)
fn contours(
    cx: &Ctx,
    z: f64,
    cells: &[usize],
    keep: &dyn Fn(usize) -> bool,
    walls: &mut std::collections::HashMap<usize, f64>,
) -> Vec<Pass> {
    let f = &cx.f;
    let nx = f.nx;
    let mut segs: Vec<(usize, usize)> = Vec::new();
    for &k in cells {
        let (i, j) = (k % nx, k / nx);
        if i + 1 >= nx || (j + 1 >= f.ny && !f.wraps()) || !keep(k) {
            continue;
        }
        let o = f.above(k);
        let c = [k, k + 1, o + 1, o];
        let u = c.map(|v| f.z[v] > z);
        if u.iter().all(|&v| v) || u.iter().all(|&v| !v) {
            continue;
        }
        let edges = [2 * k, 2 * (k + 1) + 1, 2 * o, 2 * k + 1];
        // going round the cell anticlockwise: a contour with the part on its right comes in
        // over the edge that goes into the part, and out over the one that leaves it
        let ins: Vec<usize> = (0..4).filter(|&e| !u[e] && u[(e + 1) % 4]).collect();
        let outs: Vec<usize> = (0..4).filter(|&e| u[e] && !u[(e + 1) % 4]).collect();
        if outs.len() == 1 {
            segs.push((edges[ins[0]], edges[outs[0]]));
        } else {
            // a saddle: its middle in the part, round each free corner; else round each of
            // the part's
            let mid = c.iter().map(|&v| f.z[v]).sum::<f64>() / 4.0 > z;
            for &e in &ins {
                let o = if mid { (e + 3) % 4 } else { (e + 1) % 4 };
                segs.push((edges[e], edges[o]));
            }
        }
    }
    let mut known: std::collections::HashMap<usize, [f64; 2]> = std::collections::HashMap::new();
    let mut point = |e: usize| -> [f64; 2] {
        *known.entry(e).or_insert_with(|| {
            let k = e / 2;
            let pk = f.pos(k);
            let (n, pn) = if e.is_multiple_of(2) {
                (k + 1, [f.px(k % nx + 1), pk[1]])
            } else {
                (f.above(k), [pk[0], f.py(k / nx + 1)])
            };
            let in_k = f.z[k] > z;
            let (a, c) = if in_k { (k, n) } else { (n, k) };
            let (pa, pc) = if in_k { (pk, pn) } else { (pn, pk) };
            let mix = |t: f64| [pa[0] + (pc[0] - pa[0]) * t, pa[1] + (pc[1] - pa[1]) * t];
            let over = |t: f64| {
                let p = mix(t);
                cx.z(p[0], p[1]) - z
            };
            if let Some(&t) = walls.get(&e) {
                if over(t) <= 0.0 && over((t - 0.006 / f.h).max(0.0)) > 0.0 {
                    return mix(t);
                }
            }
            let t0 = ((f.z[a] - z) / (f.z[a] - f.z[c]).max(1e-12)).clamp(0.0, 1.0);
            let e0 = over(t0);
            // (off the surface, not up it)
            let tol = cx.tol * ((f.z[a] - f.z[c]) / f.h).min(6.0).dhypot(1.0);
            if e0.abs() <= tol {
                return mix(t0);
            }
            let (mut lo, mut hi) = ((0.0, f.z[a] - z), (1.0, f.z[c] - z));
            if e0 > 0.0 {
                lo = (t0, e0);
            } else {
                hi = (t0, e0);
            }
            // (by false position where it is smooth, by halves at a wall)
            for k in 0..14 {
                let m = if k < 2 {
                    let u = lo.1 / (lo.1 - hi.1).max(1e-12);
                    lo.0 + (hi.0 - lo.0) * u.clamp(0.02, 0.98)
                } else {
                    0.5 * (lo.0 + hi.0)
                };
                let v = over(m);
                if v.abs() <= tol {
                    return mix(m);
                }
                if v > 0.0 {
                    lo = (m, v);
                } else {
                    hi = (m, v);
                }
            }
            let hi = hi.0;
            // (a wall: a hair off it, the straight moves between points must not touch it)
            let t = (hi + 0.002 / f.h).min(1.0);
            walls.insert(e, t);
            mix(t)
        })
    };
    let mut by_start: std::collections::HashMap<usize, usize> = std::collections::HashMap::new();
    let mut ends: std::collections::HashSet<usize> = std::collections::HashSet::new();
    for (k, &(a, e)) in segs.iter().enumerate() {
        by_start.insert(a, k);
        ends.insert(e);
    }
    let mut used = vec![false; segs.len()];
    let mut out = Vec::new();
    // open ones first (from a segment nothing leads into), then those that go round
    let order: Vec<usize> = (0..segs.len())
        .filter(|&k| !ends.contains(&segs[k].0))
        .chain(0..segs.len())
        .collect();
    for k0 in order {
        if used[k0] {
            continue;
        }
        let mut ids = vec![segs[k0].0];
        let mut k = k0;
        loop {
            used[k] = true;
            ids.push(segs[k].1);
            match by_start.get(&segs[k].1) {
                Some(&n) if !used[n] => k = n,
                _ => break,
            }
        }
        let closed = ids.len() > 3 && ids.first() == ids.last();
        let mut raw: Vec<[f64; 2]> = ids.into_iter().map(&mut point).collect();
        // (on past the last row of cells, round the axis)
        for q in 1..raw.len() {
            raw[q] = f.near(raw[q], raw[q - 1]);
        }
        // (the grid's crossings can be very close together: not two within a third of a step)
        let mut pts: Vec<[f64; 2]> = Vec::with_capacity(raw.len());
        for (q, &p) in raw.iter().enumerate() {
            let near = |l: &[f64; 2]| d2(*l, p) < 0.3 * f.h;
            if q + 1 == raw.len() {
                while pts.len() > 1 && pts.last().is_some_and(near) {
                    pts.pop();
                }
                pts.push(p);
            } else if !pts.last().is_some_and(near) {
                pts.push(p);
            }
        }
        // straight moves that would cut in, bent out round it
        let mut fine: Vec<[f64; 3]> = vec![[pts[0][0], pts[0][1], z]];
        for q in 1..pts.len() {
            // (only where it turns enough for the straight move to be off it by the tolerance)
            let l = d2(pts[q - 1], pts[q]);
            let mut turn = 0.0f64;
            for k in [q.wrapping_sub(2), q - 1] {
                if k < pts.len() && k + 2 < pts.len() {
                    let (a, b, c) = (pts[k], pts[k + 1], pts[k + 2]);
                    let (u, v) = ([b[0] - a[0], b[1] - a[1]], [c[0] - b[0], c[1] - b[1]]);
                    turn = turn.max(
                        (u[0] * v[1] - u[1] * v[0])
                            .abs()
                            .datan2(u[0] * v[0] + u[1] * v[1]),
                    );
                }
            }
            if 0.125 * l * turn > cx.tol {
                bend(cx, z, pts[q - 1], pts[q], 0, &mut fine);
            } else {
                fine.push([pts[q][0], pts[q][1], z]);
            }
        }
        if fine.len() >= 2 && d3(fine[0], fine[1]) > 1e-9 {
            out.push(Pass { pts: fine, closed });
        }
    }
    out
}

/// The contour from `a` to `b` at height `z`, not cutting in between; the free side on its left.
fn bend(cx: &Ctx, z: f64, a: [f64; 2], b: [f64; 2], depth: u32, out: &mut Vec<[f64; 3]>) {
    let l = d2(a, b);
    if depth < 4 && l > 0.02 {
        let m = [0.5 * (a[0] + b[0]), 0.5 * (a[1] + b[1])];
        if cx.z(m[0], m[1]) > z + cx.tol {
            let n = [-(b[1] - a[1]) / l, (b[0] - a[0]) / l];
            let mut off = 0.002;
            while off < 0.5 * l {
                let p = [m[0] + n[0] * off, m[1] + n[1] * off];
                if cx.z(p[0], p[1]) <= z + cx.tol {
                    bend(cx, z, a, p, depth + 1, out);
                    bend(cx, z, p, b, depth + 1, out);
                    return;
                }
                off *= 1.7;
            }
        }
    }
    out.push([b[0], b[1], z]);
}

/// How far below level `z` the next one is for the surface at these contours: the least any
/// point of them needs.
fn next_level(cx: &Ctx, z: f64, passes: &[Pass], guess: f64) -> f64 {
    let total: usize = passes.iter().map(|p| p.pts.len()).sum();
    let every = (total / 24).max(1);
    let mut best = f64::INFINITY;
    let delta = guess.max(0.1 * cx.r);
    for pass in passes {
        for k in (0..pass.pts.len() - 1).step_by(every) {
            let (a, b) = (pass.pts[k], pass.pts[k + 1]);
            let l = d2(xy(a), xy(b));
            if l < 1e-9 {
                continue;
            }
            let mut n = [-(b[1] - a[1]) / l, (b[0] - a[0]) / l];
            let wide = cx.f.stretch(z);
            if cx.f.round.is_some() {
                // (square to it on the bar, not in plan)
                let m = [n[0], n[1] / (wide * wide)];
                let l = m[0].dhypot(m[1]).max(1e-12);
                n = m.map(|v| v / l);
            }
            let reach = 2.5 * (1.0 / wide).max(1.0);
            // how far out the tool rests this much lower
            let out = |drop: f64| -> Option<f64> {
                let gap = |d: f64| cx.z(a[0] + n[0] * d, a[1] + n[1] * d) - (z - drop);
                // (bracketed, then by false position, by halves where a wall makes it slow)
                let (mut lo, mut hi) = ((0.0, drop), (reach * drop, gap(reach * drop)));
                if hi.1 > 0.0 {
                    return None;
                }
                for k in 0..6 {
                    let t = if k % 3 == 2 || lo.1 - hi.1 < 1e-12 {
                        0.5
                    } else {
                        (lo.1 / (lo.1 - hi.1)).clamp(0.02, 0.98)
                    };
                    let d = lo.0 + (hi.0 - lo.0) * t;
                    let g = gap(d);
                    if g.abs() < 2e-4 {
                        return Some(d);
                    }
                    if g > 0.0 {
                        lo = (d, g);
                    } else {
                        hi = (d, g);
                    }
                }
                Some(hi.0)
            };
            let Some(o1) = out(delta) else { continue };
            if let Some(Round { at, ball, .. }) = cx.f.round {
                // the ball's centres at the two levels below, as seen along the level
                let rho = z + ball;
                let dir = [n[0], n[1] * wide];
                let dl = dir[0].dhypot(dir[1]).max(1e-12);
                let place = |o: f64, drop: f64| {
                    let (s, c) = (n[1] * o / at).dsin_cos();
                    let q = rho - drop;
                    [(n[0] * o * dir[0] + q * s * dir[1]) / dl, rho - q * c]
                };
                let p1 = place(o1, delta);
                let c1 = p1[0].dhypot(p1[1]);
                let k = out(2.0 * delta).map_or(0.0, |o2| {
                    let p2 = place(o2, 2.0 * delta);
                    let c2 = p2[0].dhypot(p2[1]);
                    let between = (p2[0] - p1[0]).dhypot(p2[1] - p1[1]);
                    2.0 * (p1[0] * p2[1] - p2[0] * p1[1]) / (c1 * c2 * between).max(1e-12)
                });
                best = best.min(cx.centres(k) * delta / c1.max(1e-9));
                continue;
            }
            let k = out(2.0 * delta).map_or(0.0, |o2| {
                let sides = delta.dhypot(o1) * delta.dhypot(o2 - o1) * (2.0 * delta).dhypot(o2);
                2.0 * (2.0 * o1 - o2) * delta / sides
            });
            best = best.min(cx.centres(k) * delta / delta.dhypot(o1));
        }
    }
    if best.is_finite() {
        best.clamp(0.2 * cx.flat, MAX_OPENING * cx.flat)
    } else {
        guess
    }
}

/// Where a pass's end is within the overlap band (0.4 to 1 of it), so that no line shows where
/// a row of ends would lie.
fn stagger(k: usize) -> f64 {
    let t = k as f64 * 0.618_033_988_75;
    0.4 + 0.6 * (t - t.floor())
}

/// Steep regions: level contours from each region's top down, linked level to level along the
/// rings, region after region.
/// Where the steep regions' levels start, and their walls, in per mille of the operation (the
/// surface sampled before them; the corners and the shallow rows after, a few seconds of the
/// impeller's 90): how far the wheel has filled as each begins.
const STEEP_FROM: usize = 20;
const WALLS_FROM: usize = 120;
const WALLS_TO: usize = 960;

fn steep(b: &mut Builder, cx: &Ctx, mask: &[bool], first: &mut bool) -> f64 {
    let f = &cx.f;
    let (id, all) = groups(mask, f);
    let (dist, own) = reach_out(f, &id, cx.band + f.h, true);
    let mut cells_of: Vec<Vec<usize>> = vec![Vec::new(); all.len()];
    for c in 0..f.len() {
        if own[c] != 0 {
            cells_of[own[c] as usize - 1].push(c);
        }
    }
    let mut length = 0.0;
    let mut chains: Vec<Vec<Pass>> = Vec::new();
    // (on every core: each region's levels asked ahead, see crate::prefetch)
    let flat = matches!(cx.part, Part::Flat(_));
    let regions: Vec<usize> = if flat {
        (0..cells_of.len()).collect()
    } else {
        Vec::new()
    };
    let ahead = crate::prefetch::ahead(&regions, |&g| {
        levels(cx, g, &cells_of[g], &own, &dist);
    });
    crate::step_span(Some((STEEP_FROM, WALLS_FROM)));
    let stopped = crate::prefetch::using(ahead, || {
        for (g, cells) in cells_of.iter().enumerate() {
            crate::phase_step("levels", g, cells_of.len());
            let (open, len, stopped) = levels(cx, g, cells, &own, &dist);
            length += len;
            if stopped {
                return true;
            }
            chains.extend(open);
        }
        false
    });
    if stopped {
        return length;
    }
    // nearest chain next, each from its top (on every core: the chains' answers asked ahead,
    // each entered from above its start)
    let pieces: Vec<usize> = if flat {
        (0..chains.len()).collect()
    } else {
        Vec::new()
    };
    let ahead = crate::prefetch::ahead(&pieces, |&k| {
        let mut b = Builder::new();
        let p = chains[k][0].pts[0];
        b.p3 = Some([p[0], p[1], cx.safe]);
        emit_chain(&mut b, cx, &chains[k], &mut false);
    });
    // (each chain its share of the walls; faced, told move by move: see face_chain)
    let all_chains = chains.len().max(1);
    // (`order: tour`, survey item 7: the chains in a tour short as a whole, each from its top;
    // else the nearest next, one at a time)
    let mut toured: Option<std::collections::VecDeque<usize>> =
        (cx.op.order == crate::job::ChainOrder::Tour).then(|| {
            let pieces: Vec<super::order::Piece<[f64; 2]>> = chains
                .iter()
                .map(|c| super::order::Piece {
                    start: xy(c[0].pts[0]),
                    end: c
                        .last()
                        .and_then(|p| p.pts.last())
                        .map_or(xy(c[0].pts[0]), |&q| xy(q)),
                    turns: false,
                })
                .collect();
            let from = cx.here(b).map_or([f.x0, f.y0], xy);
            super::order::tour(from, &pieces, &|p, q| f.gap(q, p))
                .into_iter()
                .map(|(k, _)| k)
                .collect()
        });
    let mut chains: Vec<Option<Vec<Pass>>> = chains.into_iter().map(Some).collect();
    let mut left = chains.len();
    crate::prefetch::using(ahead, || {
        while left > 0 && !crate::budget::over() {
            let done = all_chains - left;
            crate::step_span(Some((
                WALLS_FROM + (WALLS_TO - WALLS_FROM) * done / all_chains,
                WALLS_FROM + (WALLS_TO - WALLS_FROM) * (done + 1) / all_chains,
            )));
            crate::phase_step("walls", 0, 1);
            let from = cx.here(b).map_or([f.x0, f.y0], xy);
            let k = match toured.as_mut() {
                Some(t) => t.pop_front().expect("one a chain"),
                None => (0..chains.len())
                    .filter(|&k| chains[k].is_some())
                    .min_by(|&p, &q| {
                        let d =
                            |k: usize| f.gap(xy(chains[k].as_ref().expect("left")[0].pts[0]), from);
                        d(p).total_cmp(&d(q))
                    })
                    .expect("not empty"),
            };
            let chain = chains[k].take().expect("not cut yet");
            left -= 1;
            let (s, from) = (b.moves.len(), (b.x, b.r, b.a));
            emit_chain(b, cx, &chain, first);
            if let Part::Bar(Bar {
                facing: Some(fc), ..
            }) = &cx.part
            {
                // (turning costs drops of the tool off the axis: up to half the operation's
                // planning work, the rest of the walls cut upright past that, and said)
                // (the smooth lean: every wall faced while the plan has room, not half of it)
                if !faced_out(fc) {
                    face_chain(b, cx, fc, s, from);
                } else {
                    say_part_way(b);
                }
            }
        }
    });
    crate::step_span(None);
    length
}

/// A steep region's level contours from its top down, chained ring under ring: the chains,
/// their length, and whether the budget stopped it (see [`steep`]).
fn levels(
    cx: &Ctx,
    g: usize,
    cells: &[usize],
    own: &[u32],
    dist: &[f32],
) -> (Vec<Vec<Pass>>, f64, bool) {
    let f = &cx.f;
    let mut length = 0.0;
    {
        let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
        for &c in cells {
            lo = lo.min(f.z[c]);
            hi = hi.max(f.z[c]);
        }
        let mut open: Vec<Vec<Pass>> = Vec::new();
        // (down from a little below its top; the rows reach over it there)
        let mut dz = 0.5 * cx.flat;
        let mut z = hi - 0.5 * dz;
        let mut level = 0usize;
        let mut walls = std::collections::HashMap::new();
        while z > lo + 1e-4 {
            if crate::budget::over() {
                return (open, length, true);
            }
            let reach = cx.band * stagger(level) + f.h;
            level += 1;
            let passes = contours(
                cx,
                z,
                cells,
                &|c| own[c] as usize == g + 1 && (dist[c] as f64) <= reach,
                &mut walls,
            );
            let passes = joined(cx, passes);
            dz = next_level(cx, z, &passes, dz);
            // each ring after the one it lies under
            let mut grown = vec![false; open.len()];
            for p in passes {
                length += p.pts.windows(2).map(|w| d3(w[0], w[1])).sum::<f64>();
                let near = (0..grown.len())
                    .filter(|&k| !grown[k])
                    .filter_map(|k| {
                        let last = open[k].last()?;
                        let d = last
                            .pts
                            .iter()
                            .step_by(4)
                            .map(|&q| f.gap(xy(q), xy(p.pts[0])))
                            .fold(f64::INFINITY, f64::min);
                        (last.closed == p.closed && d < 4.0 * cx.flat.max(dz) + f.h)
                            .then_some((d, k))
                    })
                    .min_by(|a, c| a.0.total_cmp(&c.0));
                match near {
                    Some((_, k)) => {
                        grown[k] = true;
                        open[k].push(p);
                    }
                    None => open.push(vec![p]),
                }
            }
            z -= dz;
        }
        (open, length, false)
    }
}

/// A level's open contours joined end to start where one stops less than [`JOIN_CELLS`] cells
/// before the next begins: the same contour, broken where it skims along the edge of what is
/// cut (on picked faces, the edge of where the ball rolls over theirs onto the faces beside, a
/// staircase across the grid). The tool goes on over the gap resting on the surface, not below
/// it. (Mar's impeller, its body picked, its blades' tips not: each level along a blade's side
/// came as one contour and 40 pieces of two points, each led in and out, 10 000 in all, and the
/// finishing too fine to plan at every place on its slider.)
const JOIN_CELLS: f64 = 2.0;

fn joined(cx: &Ctx, passes: Vec<Pass>) -> Vec<Pass> {
    let f = &cx.f;
    join_pieces(
        passes,
        JOIN_CELLS * f.h,
        &|p, q| f.gap(p, q),
        &|p, q| f.near(p, q),
        &|x, y| cx.z(x, y),
    )
}

/// [`joined`] on its own: `gap` the distance between two places, `near` the first moved by
/// whole turns next to the second, `z` the surface's height.
fn join_pieces(
    passes: Vec<Pass>,
    reach: f64,
    gap: &dyn Fn([f64; 2], [f64; 2]) -> f64,
    near: &dyn Fn([f64; 2], [f64; 2]) -> [f64; 2],
    z: &dyn Fn(f64, f64) -> f64,
) -> Vec<Pass> {
    let (open, mut out): (Vec<Pass>, Vec<Pass>) = passes.into_iter().partition(|p| !p.closed);
    let mut open: Vec<Option<Pass>> = open.into_iter().map(Some).collect();
    // (the piece one ending at `e` goes on to: the nearest other start, if near enough; a short
    // piece's own start is often nearer its end than the next one's)
    let after = |open: &[Option<Pass>], e: [f64; 2], not: usize| -> Option<usize> {
        (0..open.len())
            .filter(|&j| j != not)
            .filter_map(|j| Some((j, gap(e, xy(open[j].as_ref()?.pts[0])))))
            .filter(|&(_, d)| d <= reach)
            .min_by(|a, c| a.1.total_cmp(&c.1))
            .map(|(j, _)| j)
    };
    let end = |p: &Pass| xy(*p.pts.last().expect("a pass"));
    // (each chain from a piece no other goes on to, then what is left: rings of pieces)
    let mut into = vec![false; open.len()];
    for k in 0..open.len() {
        if let Some(j) = after(&open, end(open[k].as_ref().expect("all there")), k) {
            into[j] = true;
        }
    }
    let starts: Vec<usize> = (0..open.len()).filter(|&k| !into[k]).collect();
    for k in starts.into_iter().chain(0..open.len()) {
        let Some(mut p) = open[k].take() else {
            continue;
        };
        while let Some(j) = after(&open, end(&p), usize::MAX) {
            let q = open[j].take().expect("found there");
            let (a, c) = (*p.pts.last().expect("a pass"), q.pts[0]);
            // (over the gap: on the surface, never under it)
            let c = {
                let [x, y] = near(xy(c), xy(a));
                [x, y, c[2]]
            };
            let m = [0.5 * (a[0] + c[0]), 0.5 * (a[1] + c[1])];
            let zm = z(m[0], m[1]).max(0.5 * (a[2] + c[2]));
            p.pts.push([m[0], m[1], zm]);
            let by = c[1] - q.pts[0][1];
            p.pts.extend(q.pts.iter().map(|v| [v[0], v[1] + by, v[2]]));
        }
        out.push(p);
    }
    out
}

/// The cuts of a chain of levels just written (its moves from `s` on, the tool at `from` before
/// them: X, radius, A) turned to face the walls (Mar: Y beyond the ball's radius on the steep
/// walls): each point the tool turned about its ball's centre ([`super::facing`]), the levels
/// where they were. Each move no faster than it was; turned, up and back over the axis at the
/// safe height before anything else.
fn face_chain(
    b: &mut Builder,
    cx: &Ctx,
    fc: &Facing,
    s: usize,
    from: (Option<f64>, Option<f64>, f64),
) {
    let moves = b.moves.split_off(s);
    let all = moves.len();
    // (turned, a gentle descent may be steep: the plunge feed, not the cut's own cap)
    let plunge = cx.op.plunge_feed;
    let (mut x, mut r, mut a) = from;
    // the last point cut and its pose (a pose off the planned place: turned)
    let mut cur: Option<Pt> = None;
    let between = |p: Pt, q: Pt, t: f64| {
        let m = [0, 1, 2].map(|k| p.0[k] + (q.0[k] - p.0[k]) * t);
        (m, fc.pose_between(0.0, m, p.1, q.1, t))
    };
    // (the smooth lean: each run of cuts posed together, from its start upright)
    let pre = if fc.smooth {
        smooth_runs(fc, &moves, from)
    } else {
        Vec::new()
    };
    let back = |out: &mut Vec<Move>, c: Option<Pt>, x: Option<f64>, a: f64| {
        if let (Some((q, p4)), Some(x)) = (c, x) {
            if p4 != [q[0], 0.0, q[1], q[2]] {
                out.push(upright(p4[0], p4[1], cx.safe, p4[3], None));
                out.push(upright(x, 0.0, cx.safe, a, None));
                return true;
            }
        }
        false
    };
    // (the work used up part way along the chain: the rest of its cuts as they were, upright, the
    // first to say so)
    let stopped = |b: &mut Builder| {
        let out = faced_out(fc);
        if out {
            say_part_way(b);
        }
        out
    };
    for (k, m) in moves.into_iter().enumerate() {
        crate::phase_step("walls", k, all);
        let pre_k = pre.get(k).copied().flatten();
        match m {
            Move::Cut {
                x: nx,
                r: nr,
                a: na,
                feed,
                plunge_cap,
            } if x.is_some() && r.is_some() && !stopped(b) => {
                let p = [x.unwrap_or(nx), r.unwrap_or(nr), a];
                let q = [nx, nr, na];
                let p4 = match cur {
                    Some((c, c4)) if c == p => c4,
                    _ => [p[0], 0.0, p[1], p[2]],
                };
                let mut q4 = pre_k.unwrap_or_else(|| fc.pose(0.0, q));
                let n0 = b.moves.len();
                fc.follow(
                    &mut b.moves,
                    (p, p4),
                    (q, q4),
                    &|_| 0.0,
                    &between,
                    &|o, _, q| {
                        o.push(Move::Cut {
                            x: q[0],
                            r: q[1],
                            a: q[2],
                            feed,
                            plunge_cap,
                        })
                    },
                    0,
                );
                // (lifted off the way between: the turned tool met something there, its shank
                // or the part beside the wall. The cut as it was, turned back first, rather than a
                // hole in the finish)
                if !between_kept(&b.moves[n0..], p4, q4, fc.ball) {
                    b.moves.truncate(n0);
                    let (pb, qb) = ([p[0], 0.0, p[1], p[2]], [q[0], 0.0, q[1], q[2]]);
                    // (about the ball's centre, in steps: one straight move swinging A that far
                    // takes the ball off it, into the wall)
                    if p4 != pb {
                        fc.feed(&mut b.moves, p4, pb, 0);
                    }
                    b.moves.push(Move::Cut {
                        x: q[0],
                        r: q[1],
                        a: q[2],
                        feed,
                        plunge_cap,
                    });
                    q4 = qb;
                }
                // (no faster than the cut was, nor down faster than it might come down: the
                // machine's Z as the verifier reads it)
                let mut last = (
                    crate::kinematics::to_part([p4[0], p4[1], p4[2]], p4[3]),
                    p4[2],
                    p4[3],
                );
                for mv in &mut b.moves[n0..] {
                    if let Move::Pose {
                        tip,
                        axis,
                        feed: Some(f),
                    } = mv
                    {
                        *f = f.min(feed);
                        let a1 = crate::kinematics::solve_a(*axis, last.2).unwrap_or(last.2);
                        let z = crate::kinematics::to_machine(*tip, a1)[2];
                        let dz = z - last.1;
                        if dz < 0.0 {
                            let len = (0..3)
                                .map(|k| (tip[k] - last.0[k]).powi(2))
                                .sum::<f64>()
                                .sqrt();
                            *f = f.min(0.9 * plunge * (len - 0.002).max(1e-4) / (0.001 - dz));
                        }
                        last = (*tip, z, a1);
                    }
                }
                // (the moves it came to counted as work: a pose turning back and forth between
                // points a hair apart came to 100 moves a cut, and the work of the tool's drops
                // was no measure of the time they took, FACE_SHARE passed late)
                crate::budget::spend(FACED_MOVE * (b.moves.len() - n0) as u64);
                cur = Some((q, q4));
                (x, r, a) = (Some(nx), Some(nr), na);
            }
            m => {
                back(&mut b.moves, cur.take(), x, a);
                match &m {
                    Move::Rapid {
                        x: nx,
                        r: nr,
                        a: na,
                    } => {
                        x = nx.or(x);
                        r = nr.or(r);
                        a = na.unwrap_or(a);
                    }
                    Move::Plunge { r: nr, .. } => r = Some(*nr),
                    Move::Cut {
                        x: nx,
                        r: nr,
                        a: na,
                        ..
                    } => (x, r, a) = (Some(*nx), Some(*nr), *na),
                    _ => {}
                }
                b.moves.push(m);
            }
        }
    }
    if back(&mut b.moves, cur, x, a) {
        b.rapid_r(cx.safe);
    }
}

/// The poses of the cuts in `moves` (the tool at `from` before them: X, radius, A) with the smooth
/// lean: each run of cuts one after the other a pass, its start upright ([`Facing::poses`]); by
/// the moves' index (None: not a cut posed so). The runs as [`face_chain`] finds them.
fn smooth_runs(
    fc: &Facing,
    moves: &[Move],
    from: (Option<f64>, Option<f64>, f64),
) -> Vec<Option<[f64; 4]>> {
    let (mut x, mut r, mut a) = from;
    let mut out: Vec<Option<[f64; 4]>> = vec![None; moves.len()];
    // the run being gathered: its start, its cuts' points and their moves' indices
    let mut run: Vec<[f64; 3]> = Vec::new();
    let mut at: Vec<usize> = Vec::new();
    let flush = |run: &mut Vec<[f64; 3]>, at: &mut Vec<usize>, out: &mut Vec<Option<[f64; 4]>>| {
        if run.len() > 1 {
            let mut free = vec![true; run.len()];
            free[0] = false;
            let (ps, _) = fc.poses(&|_| 0.0, run, &free);
            for (j, &k) in at.iter().enumerate() {
                out[k] = Some(ps[j + 1]);
            }
        }
        run.clear();
        at.clear();
    };
    for (k, m) in moves.iter().enumerate() {
        match *m {
            Move::Cut {
                x: nx,
                r: nr,
                a: na,
                ..
            } if x.is_some() && r.is_some() => {
                let p = [x.unwrap_or(nx), r.unwrap_or(nr), a];
                if run.last() != Some(&p) {
                    flush(&mut run, &mut at, &mut out);
                    run.push(p);
                }
                run.push([nx, nr, na]);
                at.push(k);
                (x, r, a) = (Some(nx), Some(nr), na);
            }
            ref m => {
                flush(&mut run, &mut at, &mut out);
                match *m {
                    Move::Rapid {
                        x: nx,
                        r: nr,
                        a: na,
                    } => {
                        x = nx.or(x);
                        r = nr.or(r);
                        a = na.unwrap_or(a);
                    }
                    Move::Plunge { r: nr, .. } => r = Some(nr),
                    Move::Cut {
                        x: nx,
                        r: nr,
                        a: na,
                        ..
                    } => (x, r, a) = (Some(nx), Some(nr), na),
                    _ => {}
                }
            }
        }
    }
    flush(&mut run, &mut at, &mut out);
    out
}

/// Whether the ball's centre in these poses stays on the straight way between those of `p0` and
/// `p1` (X, Y, tip Z, A), as [`Facing`] moves it, but where it was lifted.
fn between_kept(moves: &[Move], p0: [f64; 4], p1: [f64; 4], ball: f64) -> bool {
    let centre = |p: [f64; 4]| {
        let tip = crate::kinematics::to_part([p[0], p[1], p[2]], p[3]);
        let ax = crate::kinematics::to_part([0.0, 0.0, 1.0], p[3]);
        [0, 1, 2].map(|k| tip[k] + ax[k] * ball)
    };
    let (c0, c1) = (centre(p0), centre(p1));
    let d = [0, 1, 2].map(|k| c1[k] - c0[k]);
    let dd = d.iter().map(|v| v * v).sum::<f64>().max(1e-12);
    moves.iter().all(|m| match m {
        Move::Pose { tip, axis, .. } => {
            let c = [0, 1, 2].map(|k| tip[k] + axis[k] * ball);
            let t = ((0..3).map(|k| (c[k] - c0[k]) * d[k]).sum::<f64>() / dd).clamp(0.0, 1.0);
            (0..3)
                .map(|k| (c[k] - c0[k] - d[k] * t).powi(2))
                .sum::<f64>()
                .sqrt()
                < LIFT_KEPT
        }
        _ => true,
    })
}

/// The share of an operation's planning work past which its walls are no longer faced.
const FACE_SHARE: f64 = 0.5;

/// The share of its work a smooth lean's plan may use before its walls are no longer faced
/// (every wall faced while the plan has room, but it must finish: the moves faced count work, and
/// at the limit the plan would be refused as too fine).
const SMOOTH_SHARE: f64 = 0.95;

/// Whether the plan has used the work its walls may be faced with.
fn faced_out(fc: &Facing) -> bool {
    crate::budget::over()
        || crate::budget::share() >= if fc.smooth { SMOOTH_SHARE } else { FACE_SHARE }
}

/// Say the walls were faced part way, once however many chains or cuts come to it (the notes of
/// a toolpath are not deduplicated later).
fn say_part_way(b: &mut Builder) {
    if !b.warnings.iter().any(|w| w == FACED_PART_WAY) {
        b.warnings.push(FACED_PART_WAY.into());
    }
}

/// What a plan says when it ran out of work before every wall was faced.
const FACED_PART_WAY: &str = "rotary adaptive finishing: the walls faced only part way (the plan at its limit); the rest cut with the tool upright. A coarser finish faces them all";

/// The work one move of a wall faced counts (the planning of it, the drops and the poses, took
/// about this much of what a drop's work times: 0.1 microsecond a unit, as [`crate::budget::FINISH_LIMIT`]
/// was set).
const FACED_MOVE: u64 = 500;

/// How far a turned pass's ball may be lifted off its way (mm) before the cut is kept upright.
const LIFT_KEPT: f64 = 0.005;

fn emit_chain(b: &mut Builder, cx: &Ctx, chain: &[Pass], first: &mut bool) {
    // the pass just cut (a ring as it was turned to where the link came onto it)
    let mut last: Option<Pass> = None;
    for p in chain {
        let mut p = p.clone();
        // down along the ring onto the next: on round the last one, moving over to it
        let link = match (&last, cx.here(b)) {
            (Some(l), Some(at)) if l.closed && p.closed => ring_link(cx, l, &p, at),
            (Some(l), Some(_)) if !l.closed && !p.closed => {
                open_link(cx, l, &p).map(|way| (way, p.clone()))
            }
            _ => None,
        };
        match link {
            Some((way, turned)) => {
                for q in way {
                    cx.feed_to(b, q);
                }
                p = turned;
            }
            None => {
                if let Some(l) = &last {
                    cx.leave(b, l);
                }
                if let (true, Some(q)) = (p.closed, cx.here(b)) {
                    p = turned_to(cx, &p, xy(q));
                }
                let lead = cx.pass_lead(&p, false);
                cx.enter(b, &lead, p.pts[0], first);
            }
        }
        for &q in &p.pts[1..] {
            cx.feed_to(b, q);
        }
        last = Some(p);
    }
    if let Some(l) = &last {
        cx.leave(b, l);
    }
}

/// The way from the end of the open pass `from` to the start of the next, `to`, a level below
/// it: back along `from` to its point nearest `to`'s start, and over to it resting on the
/// surface. None when that is far, or not on the surface. (Mar's impeller, its body picked, at
/// 0.4: the levels down the blades' ends at the nose came as pieces a millimetre long, each led
/// out, up over the stock and down to the next at the plunge feed: 1,200 of them, 1 h 23 of the
/// 5 h 17.)
fn open_link(cx: &Ctx, from: &Pass, to: &Pass) -> Option<Vec<[f64; 3]>> {
    let f = &cx.f;
    // (round the bar, where it was found; on a vise the leads stay as they were)
    if !matches!(cx.part, Part::Bar(_)) {
        return None;
    }
    let start = to.pts[0];
    // (by whole turns: not)
    if (f.near(xy(start), xy(*from.pts.last()?))[1] - start[1]).abs() > 1e-9 {
        return None;
    }
    let k = (0..from.pts.len()).min_by(|&a, &c| {
        let d = |k: usize| f.gap(xy(from.pts[k]), xy(start));
        d(a).total_cmp(&d(c))
    })?;
    let q = from.pts[k];
    if f.gap(xy(q), xy(start)) > 2.0 * cx.flat + f.h || start[2] > q[2] + cx.tol {
        return None;
    }
    // (back no further than a lead in and out)
    let back: f64 = from.pts[k..].windows(2).map(|w| d3(w[0], w[1])).sum();
    if back > 4.0 * cx.lead_size().1 {
        return None;
    }
    // over to it, down onto it: on the surface or above it all the way
    let ok = |a: [f64; 3], c: [f64; 3]| {
        (1..8).all(|i| {
            let t = i as f64 / 8.0;
            let m = [0, 1, 2].map(|j| a[j] + (c[j] - a[j]) * t);
            cx.z(m[0], m[1]) <= m[2] + cx.tol
        })
    };
    let over = [start[0], start[1], q[2]];
    if !ok(q, over) || !ok(over, start) {
        return None;
    }
    let mut way: Vec<[f64; 3]> = from.pts[k..from.pts.len() - 1]
        .iter()
        .rev()
        .cloned()
        .collect();
    way.push(over);
    way.push(start);
    Some(way)
}

/// A ring begun at its point nearest `q`.
fn turned_to(cx: &Ctx, p: &Pass, q: [f64; 2]) -> Pass {
    let n = p.pts.len() - 1;
    let k = (0..n)
        .min_by(|&a, &c| {
            let d = |k: usize| cx.f.gap(xy(p.pts[k]), q);
            d(a).total_cmp(&d(c))
        })
        .unwrap_or(0);
    let by = p.round();
    let mut pts: Vec<[f64; 3]> = p.pts[k..n].to_vec();
    pts.extend(p.pts[..=k].iter().map(|v| [v[0], v[1] + by, v[2]]));
    let at = cx.f.near(xy(pts[0]), q)[1] - pts[0][1];
    Pass { pts, closed: true }.moved(at)
}

/// The way from a ring's end (`at`) on round it and over to the next ring; and the next ring
/// begun where it arrives. None when it would not stay on the surface.
fn ring_link(cx: &Ctx, from: &Pass, to: &Pass, at: [f64; 3]) -> Option<(Vec<[f64; 3]>, Pass)> {
    let len = 2.0 * cx.lead_size().1;
    let total: f64 = from.pts.windows(2).map(|w| d3(w[0], w[1])).sum();
    if total < 1.5 * len {
        return None;
    }
    let mut s = 0.0;
    let mut steps: Vec<(f64, [f64; 3])> = Vec::new();
    // (on from the ring's end)
    let by = from.round();
    for w in from.pts.windows(2) {
        s += d3(w[0], w[1]);
        steps.push((s.min(len) / len, [w[1][0], w[1][1] + by, w[1][2]]));
        if s >= len {
            break;
        }
    }
    let last = steps.last()?.1;
    let turned = turned_to(cx, to, xy(last));
    let end = turned.pts[0];
    // (the next ring just below, not the far side of something)
    if d2(xy(end), xy(last)) > 6.0 * cx.flat + 2.0 * cx.f.h {
        return None;
    }
    // along the next ring too, back from where it arrives
    let mut back: Vec<(f64, [f64; 3])> = vec![(0.0, end)];
    let mut d = 0.0;
    let by = turned.round();
    for w in turned.pts.windows(2).rev() {
        d += d3(w[0], w[1]);
        back.push((d, [w[0][0], w[0][1] - by, w[0][2]]));
        if d > 1.5 * len {
            break;
        }
    }
    let mut way = Vec::new();
    let mut p0 = at;
    for &(t, a) in &steps {
        let want = (1.0 - t) * len;
        let j = back.iter().position(|q| q.0 >= want)?;
        let c = if j == 0 {
            back[0].1
        } else {
            let (q0, q1) = (back[j - 1], back[j]);
            let u = (want - q0.0) / (q1.0 - q0.0).max(1e-9);
            [0, 1, 2].map(|k| q0.1[k] + (q1.1[k] - q0.1[k]) * u)
        };
        let e = t * t * (3.0 - 2.0 * t);
        let mut p = [0, 1, 2].map(|k| a[k] + (c[k] - a[k]) * e);
        let need = cx.z(p[0], p[1]);
        if need > p[2] + 0.1 * cx.r || d3(p0, p) > len {
            return None;
        }
        p[2] = p[2].max(need);
        // (nor between)
        let m = [0.5 * (p0[0] + p[0]), 0.5 * (p0[1] + p[1])];
        if cx.z(m[0], m[1]) > 0.5 * (p0[2] + p[2]) + 2.0 * cx.tol {
            return None;
        }
        way.push(p);
        p0 = p;
    }
    Some((way, turned))
}

/// A corner: the cells along its bottom, each with the direction across it.
type Corner = Vec<(usize, (isize, isize))>;

/// The corners the ball cannot get into, as chains of cells along their bottoms (each with the
/// direction across it), and the cells by them.
fn corners(f: &Field) -> (Vec<Corner>, Vec<bool>) {
    const DIRS: [(isize, isize); 4] = [(1, 0), (0, 1), (1, 1), (1, -1)];
    let mut sharp = vec![(0.0f64, 0usize); f.len()];
    for (c, s) in sharp.iter_mut().enumerate() {
        if !f.on[c] {
            continue;
        }
        for (q, &d) in DIRS.iter().enumerate() {
            let l = 2.0 * f.h * (d.0 as f64).dhypot(d.1 as f64 * f.stretch(f.z[c]));
            let (Some(m), Some(p)) = (f.step(c, d, -2), f.step(c, d, 2)) else {
                continue;
            };
            let a = ((f.z[p] - f.z[c]) / l).datan() - ((f.z[c] - f.z[m]) / l).datan();
            if a > s.0 {
                *s = (a, q);
            }
        }
    }
    let least = CORNER_ANGLE.to_radians();
    let mut ridge = vec![false; f.len()];
    let mut near = vec![false; f.len()];
    for c in 0..f.len() {
        let (a, q) = sharp[c];
        let of = |k: isize| f.step(c, DIRS[q], k).map_or(0.0, |n| sharp[n].0);
        if a < least || a < of(-1) || a <= of(1) || a < of(-2) || a <= of(2) {
            continue;
        }
        ridge[c] = true;
        for dj in -3..=3 {
            for di in -3..=3 {
                if let Some(k) = f.step(c, (1, 0), di).and_then(|k| f.step(k, (0, 1), dj)) {
                    near[k] = true;
                }
            }
        }
    }
    // chained cell to cell, nearest next, on in about the same direction
    let mut used = vec![false; f.len()];
    let mut out = Vec::new();
    let vec = |a: usize, b: usize| {
        let mut up = (b / f.nx) as f64 - (a / f.nx) as f64;
        if f.wraps() {
            up -= (up / f.ny as f64).round() * f.ny as f64;
        }
        ((b % f.nx) as f64 - (a % f.nx) as f64, up)
    };
    for s in 0..f.len() {
        if !ridge[s] || used[s] {
            continue;
        }
        used[s] = true;
        let mut chain = vec![s];
        for _ in 0..2 {
            while let Some(&c) = chain.last() {
                let prev = chain.len().checked_sub(2).map(|k| chain[k]);
                let mut best: Option<(f64, usize)> = None;
                for dj in -2..=2 {
                    for di in -2..=2 {
                        let Some(k) = f.step(c, (1, 0), di).and_then(|k| f.step(k, (0, 1), dj))
                        else {
                            continue;
                        };
                        if !ridge[k] || used[k] {
                            continue;
                        }
                        let v = vec(c, k);
                        let l = v.0.dhypot(v.1);
                        let mut cost = l;
                        if let Some(p) = prev {
                            let u = vec(p, c);
                            let cos = (u.0 * v.0 + u.1 * v.1) / (u.0.dhypot(u.1) * l);
                            if cos < -0.2 {
                                continue;
                            }
                            cost += 1.0 - cos;
                        }
                        // (not up the wall)
                        if (f.z[k] - f.z[c]).abs() > 3.0 * l * f.h {
                            continue;
                        }
                        if best.is_none_or(|t| cost < t.0) {
                            best = Some((cost, k));
                        }
                    }
                }
                let Some((_, k)) = best else { break };
                // (the others it passes by are done with it)
                for m in around(f, c) {
                    used[m] |= ridge[m];
                }
                used[k] = true;
                chain.push(k);
            }
            // (then from its other end)
            chain.reverse();
        }
        out.push(chain.into_iter().map(|c| (c, DIRS[sharp[c].1])).collect());
    }
    (out, near)
}

/// A corner's pass: each point where the surface leaves what its flatter side would go on as.
fn corner_pass(cx: &Ctx, chain: &Corner) -> Option<Pass> {
    let f = &cx.f;
    let mut pts: Vec<[f64; 3]> = Vec::new();
    for &(c, d) in chain {
        let dl = ((d.0 * d.0 + d.1 * d.1) as f64).sqrt();
        let e = [d.0 as f64 / dl, d.1 as f64 / dl];
        let mut p = f.pos(c);
        if let Some(&l) = pts.last() {
            p = f.near(p, xy(l));
        }
        let zc = |t: f64| cx.z(p[0] + e[0] * t, p[1] + e[1] * t);
        let h = f.h * dl;
        // towards the steeper side
        let sgn = if (f.z[c] - zc(-2.0 * h)).abs() <= (zc(2.0 * h) - f.z[c]).abs() {
            1.0
        } else {
            -1.0
        };
        let (z1, z2, z3) = (zc(-sgn * h), zc(-sgn * 2.0 * h), zc(-sgn * 3.0 * h));
        let line = |t: f64| {
            let u = t / h;
            0.5 * z1 * (u + 2.0) * (u + 3.0) - z2 * (u + 1.0) * (u + 3.0)
                + 0.5 * z3 * (u + 1.0) * (u + 2.0)
        };
        let off = |t: f64| zc(sgn * t) - line(t) > 0.004;
        let (mut lo, mut hi) = (-0.9 * h, 1.5 * h);
        if off(lo) || !off(hi) {
            continue;
        }
        for _ in 0..9 {
            let m = 0.5 * (lo + hi);
            if off(m) {
                hi = m;
            } else {
                lo = m;
            }
        }
        let t = sgn * (lo - 0.002);
        let q = [p[0] + e[0] * t, p[1] + e[1] * t];
        if let Some(&l) = pts.last() {
            if d2(xy(l), q) < 0.5 * f.h {
                continue;
            }
            // (one that turns back is dropped)
            if pts.len() > 1 {
                let k = pts[pts.len() - 2];
                if (l[0] - k[0]) * (q[0] - l[0]) + (l[1] - k[1]) * (q[1] - l[1]) < 0.0 {
                    continue;
                }
            }
        }
        pts.push([q[0], q[1], cx.z(q[0], q[1])]);
    }
    let len: f64 = pts.windows(2).map(|w| d3(w[0], w[1])).sum();
    if pts.len() < 3 || len < 0.5 * cx.r {
        return None;
    }
    let end = xy(pts[pts.len() - 1]);
    let closed = len > 12.0 * f.h && f.gap(xy(pts[0]), end) < 3.0 * f.h;
    if closed {
        let [x, y] = f.near(xy(pts[0]), end);
        pts.push([x, y, pts[0][2]]);
    }
    Some(Pass { pts, closed })
}

/// Corners the ball cannot get into: along the bottom of each, the ball resting on both sides.
fn pencil(b: &mut Builder, cx: &Ctx, chains: &[Corner], first: &mut bool) -> f64 {
    let f = &cx.f;
    let mut passes: Vec<Pass> = chains.iter().filter_map(|c| corner_pass(cx, c)).collect();
    let mut length = 0.0;
    while !passes.is_empty() && !crate::budget::over() {
        let from = cx.here(b).map_or([f.x0, f.y0], xy);
        let (k, rev) = (0..passes.len())
            .flat_map(|k| [(k, false), (k, true)])
            .min_by(|&p, &q| {
                let d = |(k, rev): (usize, bool)| {
                    let p = &passes[k].pts;
                    f.gap(xy(if rev { p[p.len() - 1] } else { p[0] }), from)
                };
                d(p).total_cmp(&d(q))
            })
            .expect("not empty");
        let mut p = passes.swap_remove(k);
        if rev {
            p.pts.reverse();
        }
        if f.round.is_some() {
            // (an edge may stand up between two points of it, its leads' too)
            let mut pts = vec![p.pts[0]];
            for w in p.pts.windows(2) {
                let n = (d2(xy(w[0]), xy(w[1])) / 0.03).ceil().max(1.0) as usize;
                for k in 1..n {
                    let t = k as f64 / n as f64;
                    let m = [0, 1].map(|i| w[0][i] + (w[1][i] - w[0][i]) * t);
                    pts.push([m[0], m[1], cx.z(m[0], m[1])]);
                }
                pts.push(w[1]);
            }
            p.pts = pts;
        }
        // (an open one: in from over itself and out back over itself, a wall may be past it)
        let lead = if p.closed {
            cx.pass_lead(&p, false)
        } else {
            cx.back_lead(p.pts.iter().cloned())
        };
        cx.enter(b, &lead, p.pts[0], first);
        let from = b.moves.len();
        for &q in &p.pts[1..] {
            let a = cx.here(b).expect("cutting");
            length += d3(a, q);
            let m = [0.5 * (a[0] + q[0]), 0.5 * (a[1] + q[1])];
            if cx.z(m[0], m[1]) > 0.5 * (a[2] + q[2]) + 0.1 * cx.r {
                // (something between the two stands in the way: over it)
                let up = cx.lead_size().0;
                cx.go(b, [q[0], q[1], q[2] + up], false);
            }
            cx.surface_to(b, q, 0);
        }
        // (slower, the ball touching on both sides, where the finish test's feet say so)
        if cx.corner_feed < 1.0 {
            for m in &mut b.moves[from..] {
                if let Move::Line3 { feed, .. } | Move::Cut { feed, .. } = m {
                    *feed = feed.min((cx.corner_feed * cx.op.feed).max(1.0));
                }
            }
        }
        let tail = if p.closed {
            cx.pass_lead(&p, true)
        } else {
            cx.back_lead(p.pts.iter().rev().cloned())
        };
        for q in tail {
            cx.lead_to(b, q);
        }
    }
    length
}

/// A region's cells where they are, those past the seam of the turn moved on beside the rest;
/// and whether the region goes all the way round the axis (then as they are).
fn placed(f: &Field, cells: &[usize]) -> (Vec<[f64; 2]>, bool) {
    let plain = || cells.iter().map(|&c| f.pos(c)).collect::<Vec<_>>();
    let ends = |row: usize| cells.iter().any(|&c| c / f.nx == row);
    if !f.wraps() || !ends(0) || !ends(f.ny - 1) {
        return (plain(), false);
    }
    let of: std::collections::HashMap<usize, usize> =
        cells.iter().enumerate().map(|(k, &c)| (c, k)).collect();
    let mut pos: Vec<Option<[f64; 2]>> = vec![None; cells.len()];
    pos[0] = Some(f.pos(cells[0]));
    let mut now = vec![0usize];
    while let Some(k) = now.pop() {
        let p = pos[k].expect("set before it is looked at");
        for n in around(f, cells[k]) {
            let Some(&m) = of.get(&n) else { continue };
            let q = f.near(f.pos(n), p);
            match pos[m] {
                None => {
                    pos[m] = Some(q);
                    now.push(m);
                }
                Some(was) if (was[1] - q[1]).abs() > 1.0 * f.h => return (plain(), true),
                _ => {}
            }
        }
    }
    (pos.into_iter().flatten().collect(), false)
}

/// A shallow region: what of it is to be cut, and where.
struct Region<'a> {
    cells: &'a [usize],
    pos: Vec<[f64; 2]>,
    /// All the way round the axis.
    round: bool,
    /// Whether a place is in the region, or no further from it than this.
    within: &'a dyn Fn([f64; 2], f64) -> bool,
    near_corner: &'a [bool],
}

/// One row's stretch in the region: the rows it starts and ends on, its points.
struct Run {
    rows: [usize; 2],
    pts: Vec<[f64; 2]>,
}

/// A region's rows along `u`, spaced by what each row's tightest point needs; round the axis and
/// along it, one helix. None past the planning budget.
fn lay(
    cx: &Ctx,
    g: &Region,
    u: [f64; 2],
    step: &dyn Fn(usize, [f64; 2]) -> f64,
) -> Option<(Vec<f64>, Vec<Run>)> {
    let f = &cx.f;
    let w = [-u[1], u[0]];
    // its extent along and across the rows
    let (mut w0, mut w1) = (f64::INFINITY, f64::NEG_INFINITY);
    let (mut t0, mut t1) = (f64::INFINITY, f64::NEG_INFINITY);
    for p in &g.pos {
        let (t, v) = (p[0] * u[0] + p[1] * u[1], p[0] * w[0] + p[1] * w[1]);
        w0 = w0.min(v);
        w1 = w1.max(v);
        t0 = t0.min(t);
        t1 = t1.max(t);
    }
    // what each stretch across needs: its tightest point
    let bins = ((w1 - w0) / f.h).ceil() as usize + 1;
    // (across all the way round: the last beside the first)
    let turns = g.round && u[1] == 0.0;
    let bin = |v: f64| {
        let k = ((v - w0) / f.h).round();
        if turns {
            k.rem_euclid(f.ny as f64) as usize
        } else {
            (k.max(0.0) as usize).min(bins - 1)
        }
    };
    let bins = if turns { f.ny } else { bins };
    let mut need = vec![f64::INFINITY; bins];
    for (&c, p) in g.cells.iter().zip(&g.pos) {
        if !g.near_corner[c] {
            let k = bin(p[0] * w[0] + p[1] * w[1]);
            need[k] = need[k].min(step(c, u));
        }
    }
    let tightest = |a: f64, c: f64| {
        let (i, j) = (bin(a), bin(c));
        let least = |r: &[f64]| r.iter().cloned().fold(f64::INFINITY, f64::min);
        if i <= j {
            least(&need[i..=j])
        } else {
            least(&need[i..]).min(least(&need[..=j]))
        }
    };
    let mut rows: Vec<f64> = Vec::new();
    let (mut v, mut to) = (w0 - 0.7 * cx.band, w1 + 0.7 * cx.band);
    if turns {
        (v, to) = (w0, w0 + f.turn().unwrap_or(0.0));
    } else if g.round {
        // (a full ring at the ends of the range)
        (v, to) = (v.max(-f.px(f.nx - 1)), to.min(-f.px(0)));
    }
    while v < to && rows.len() < 100_000 {
        rows.push(v);
        let s = tightest(v, v);
        let s = if s.is_finite() { s } else { cx.flat };
        // (and over the whole stretch to the next)
        v += s.min(tightest(v, v + s));
    }
    if !turns {
        rows.push(to);
    }
    // each row's runs inside the region and its overlap
    let mut runs: Vec<Run> = Vec::new();
    if g.round && u[0] == 0.0 {
        // one helix, a ring at each end
        let turn = f.turn().unwrap_or(0.0);
        let n = ((turn / cx.sample).ceil() as usize).max(36);
        let last = rows.len() - 1;
        let mut run = Run {
            rows: [0, 0],
            pts: Vec::new(),
        };
        for k in 0..=last + 1 {
            if crate::budget::over() {
                return None;
            }
            let reach = cx.band * stagger(k);
            let (from, to) = (rows[k.saturating_sub(1)], rows[k.min(last)]);
            for i in (if k == 0 { 0 } else { 1 })..=n {
                let t = i as f64 / n as f64;
                let v = from + (to - from) * t;
                let s = f.y0 + turn * (k as f64 + t);
                let p = [s * u[0] + v * w[0], s * u[1] + v * w[1]];
                let ok = (g.within)(p, reach);
                if ok {
                    if run.pts.is_empty() {
                        run.rows[0] = k.min(last);
                    }
                    run.rows[1] = k.min(last);
                    run.pts.push(p);
                }
                if (!ok || (k > last && i == n)) && !run.pts.is_empty() {
                    let r = std::mem::replace(
                        &mut run,
                        Run {
                            rows: [0, 0],
                            pts: Vec::new(),
                        },
                    );
                    if r.pts.len() >= 2 {
                        runs.push(r);
                    }
                }
            }
        }
        return Some((rows, runs));
    }
    let (ta, tb) = (t0 - cx.band, t1 + cx.band);
    let m = (((tb - ta) / cx.sample).ceil() as usize).max(1);
    for (k, &v) in rows.iter().enumerate() {
        if crate::budget::over() {
            return None;
        }
        let reach = cx.band * stagger(k);
        let mut run: Vec<[f64; 2]> = Vec::new();
        for i in 0..=m {
            let t = ta + (tb - ta) * i as f64 / m as f64;
            let p = [t * u[0] + v * w[0], t * u[1] + v * w[1]];
            let ok = (g.within)(p, reach);
            if ok {
                run.push(p);
            }
            if (!ok || i == m) && !run.is_empty() {
                let pts = std::mem::take(&mut run);
                if pts.len() >= 2 {
                    runs.push(Run { rows: [k, k], pts });
                }
            }
        }
    }
    Some((rows, runs))
}

/// About how long a region's rows take (minutes), the A axis's speed counted.
fn minutes(cx: &Ctx, rows: usize, runs: &[Run]) -> f64 {
    let f = &cx.f;
    let rate = match &cx.part {
        Part::Bar(b) => b.a_rate,
        Part::Flat(_) => f64::INFINITY,
    };
    let feed = cx.op.feed.max(1.0);
    let ramp = cx.op.ramp_angle.clamp(0.0, 89.0).to_radians().dtan();
    let mut t = 0.0;
    for r in runs {
        for q in r.pts.windows(2) {
            let (za, zb) = (f.z[f.at(q[0])], f.z[f.at(q[1])]);
            let wide = f.stretch(0.5 * (za + zb));
            // (a wall's edge between two cells is no length of the row's)
            let rise = (zb - za).abs().min(2.0 * f.h);
            let l = (q[1][0] - q[0][0])
                .dhypot((q[1][1] - q[0][1]) * wide)
                .dhypot(rise);
            let across = (q[1][0] - q[0][0]).dhypot((q[1][1] - q[0][1]) * wide);
            // (down steeper than the ramp: at the plunge feed)
            let down = if zb < za && !gentle_descent(za - zb, across, ramp) {
                rise / cx.op.plunge_feed.max(1.0)
            } else {
                0.0
            };
            t += (l / feed)
                .max((cx.angle(q[1][1]) - cx.angle(q[0][1])).abs() / rate)
                .max(down);
        }
    }
    // (across from row to row)
    if let (Some(a), Some(b)) = (runs.first(), runs.last()) {
        let (p, q) = (a.pts[0], b.pts[0]);
        let wide = f.stretch(f.z[f.at(p)]);
        t += ((q[0] - p[0]).dhypot((q[1] - p[1]) * wide) / feed)
            .max((cx.angle(q[1]) - cx.angle(p[1])).abs() / rate);
    }
    // (a row broken up is left and come back to; each one's ends turned round at)
    t + runs.len().saturating_sub(rows) as f64 * PIECE + runs.len() as f64 * END
}

/// About what coming back to a row costs (minutes).
const PIECE: f64 = 0.015;
/// About what a row's end costs.
const END: f64 = 0.002;

/// How much of a region the ball would cut with its tip, the tool `y` off the axis: a cell at
/// the tip counts one, at the tip slope and past it nothing.
fn on_tip(cx: &Ctx, cells: &[usize], y: f64) -> f64 {
    let most = cx.tip_slope.to_radians().dsin().max(1e-6);
    cells
        .iter()
        .map(|&c| {
            let t = cx.touches(c, y).min(90.0).to_radians().dsin();
            (1.0 - t / most).max(0.0)
        })
        .sum()
}

/// Most cells a lean of the tool is tried on.
const LEAN_CELLS: usize = 8000;
/// Higher than it would be by more than this (mm), and the tool off the axis touches something else
/// than what its ball is on.
const LEAN_TOL: f64 = 0.002;

/// How far off the axis the tool is best put for a region (`cells`; `all` with what its passes'
/// ends and leads reach): to the side, if any, where least of it is cut with the ball's tip, as
/// far as its shank stays clear.
fn best_offset(cx: &Ctx, cells: &[usize], all: &[usize]) -> f64 {
    let Part::Bar(bar) = &cx.part else { return 0.0 };
    let (Some(dc), true) = (&bar.offset, bar.y_most > 0.0) else {
        return 0.0;
    };
    let f = &cx.f;
    let low = all
        .iter()
        .map(|&c| f.z[c] + bar.ball)
        .fold(f64::INFINITY, f64::min);
    let most = bar.y_most.min(0.7 * low);
    let now = on_tip(cx, cells, 0.0);
    // (nothing to gain)
    if most <= 0.02 || now < 0.02 * cells.len() as f64 {
        return 0.0;
    }
    let every = all.len().div_ceil(LEAN_CELLS).max(1);
    let clear = |y: f64| {
        all.iter().step_by(every).all(|&c| {
            let p = f.pos(c);
            let rho = f.z[c] + bar.ball;
            let a = cx.angle(p[1]) - (y / rho).dasin().to_degrees();
            let z = (rho * rho - y * y).sqrt() - bar.ball;
            dc.tip(p[0], a, y, 0.0) <= z + LEAN_TOL
                && bar
                    .body
                    .iter()
                    .all(|(d, h)| d.tip(p[0], a, y, 0.0) <= z + h + LEAN_TOL)
        })
    };
    let mut best = (0.95 * now, 0.0);
    // (as far off as the shank and holder stay clear: the farthest that does)
    for part in [1.0, 0.75, 0.5, 0.25] {
        for side in [1.0, -1.0] {
            let y = ((side * part * most) * 1e4).round() * 1e-4;
            let v = on_tip(cx, cells, y);
            if v < best.0 && clear(y) {
                best = (v, y);
            }
        }
        if best.1 != 0.0 {
            break;
        }
    }
    best.1
}

/// Shallow regions: rows along each region's long axis (round the bar, whichever way is
/// quickest), spaced by what each row's tightest point needs, back and forth, linked on the
/// surface.
fn shallow(
    b: &mut Builder,
    cx: &Ctx,
    mask: &[bool],
    near_corner: &[bool],
    step: &(dyn Fn(usize, [f64; 2]) -> f64 + Sync),
    first: &mut bool,
) -> f64 {
    let f = &cx.f;
    let (id, all) = groups(mask, f);
    let (dist, own) = reach_out(f, &id, cx.band + f.h, false);
    // (round the bar, the tool off the axis: what its passes and leads go over)
    let mut over: Vec<Vec<usize>> = vec![Vec::new(); all.len()];
    if matches!(&cx.part, Part::Bar(bar) if bar.y_most > 0.0) {
        let (_, whose) = reach_out(f, &id, cx.band + cx.lead_size().1 + 2.0 * f.h, true);
        for (c, &w) in whose.iter().enumerate() {
            if w != 0 {
                over[w as usize - 1].push(c);
            }
        }
    }
    let mut length = 0.0;
    let mut left: Vec<usize> = (0..all.len()).collect();
    // (on every core: each region's rows asked ahead, see crate::prefetch)
    let pieces: Vec<usize> = if matches!(cx.part, Part::Flat(_)) {
        (0..all.len()).collect()
    } else {
        Vec::new()
    };
    let ahead = crate::prefetch::ahead(&pieces, |&g| {
        let mut b = Builder::new();
        let mut len = 0.0;
        shallow_region(
            &mut b,
            cx,
            g,
            &all,
            &own,
            &dist,
            &over,
            near_corner,
            step,
            &mut false,
            &mut len,
        );
    });
    crate::prefetch::using(ahead, || {
        while !left.is_empty() {
            let from = cx.here(b).map_or([f.x0, f.y0], xy);
            let k = (0..left.len())
                .min_by(|&p, &q| {
                    let d = |k: usize| f.gap(f.pos(all[left[k]][0]), from);
                    d(p).total_cmp(&d(q))
                })
                .expect("not empty");
            let g = left.remove(k);
            if !shallow_region(
                b,
                cx,
                g,
                &all,
                &own,
                &dist,
                &over,
                near_corner,
                step,
                first,
                &mut length,
            ) {
                return;
            }
        }
        cx.offset(b, 0.0);
    });
    length
}

/// One shallow region's rows, cut (see [`shallow`]); false: stopped (the budget, or no rows
/// could be laid), nothing more to cut.
#[allow(clippy::too_many_arguments)]
fn shallow_region(
    b: &mut Builder,
    cx: &Ctx,
    g: usize,
    all: &[Vec<usize>],
    own: &[u32],
    dist: &[f32],
    over: &[Vec<usize>],
    near_corner: &[bool],
    step: &(dyn Fn(usize, [f64; 2]) -> f64 + Sync),
    first: &mut bool,
    length: &mut f64,
) -> bool {
    let f = &cx.f;
    let cells = &all[g];
    let (pos, round) = placed(f, cells);
    cx.offset(b, best_offset(cx, cells, &over[g]));
    let within = |p: [f64; 2], reach: f64| {
        let c = f.at(p);
        f.inside(p) && own[c] as usize == g + 1 && (dist[c] as f64) <= reach + 1e-6
    };
    let long = (!round).then(|| long_axis(f, &pos));
    let region = Region {
        cells,
        pos,
        round,
        within: &within,
        near_corner,
    };
    // the ways the rows can run: on a vise along it; round the bar the quickest
    let mut ways: Vec<[f64; 2]> = long.into_iter().collect();
    if f.round.is_some() {
        for u in [[1.0, 0.0], [0.0, 1.0]] {
            if !ways.contains(&u) {
                ways.push(u);
            }
        }
    }
    let mut best: Option<(f64, Vec<f64>, Vec<Run>)> = None;
    for &u in &ways {
        let Some((rows, runs)) = lay(cx, &region, u, step) else {
            return false;
        };
        let t = if ways.len() > 1 {
            let used: std::collections::HashSet<usize> = runs.iter().map(|r| r.rows[0]).collect();
            minutes(cx, used.len(), &runs)
        } else {
            0.0
        };
        // (hardly quicker is no reason to turn instead of going along)
        if best.as_ref().is_none_or(|b| t < 0.97 * b.0) {
            best = Some((t, rows, runs));
        }
    }
    let Some((_, rows, runs)) = best else {
        return true;
    };
    // joined back and forth while the way between stays in the region
    let stays = |a: [f64; 2], c: [f64; 2]| {
        let n = ((d2(a, c) / (0.5 * f.h)).ceil() as usize).max(1);
        (0..=n).all(|k| {
            let t = k as f64 / n as f64;
            within(
                [a[0] + (c[0] - a[0]) * t, a[1] + (c[1] - a[1]) * t],
                cx.band,
            )
        })
    };
    let mut done = vec![false; runs.len()];
    let mut at: Option<(usize, [f64; 2])> = None;
    let mut last: Option<Pass> = None;
    for _ in 0..runs.len() {
        if crate::budget::over() {
            return false;
        }
        // a run of the next row or two beside this one's end, else the nearest
        let mut link: Option<(f64, usize, bool)> = None;
        let mut any: Option<(f64, usize, bool)> = None;
        for (q, run) in runs.iter().enumerate() {
            if done[q] {
                continue;
            }
            let r = &run.pts;
            for rev in [false, true] {
                let s = if rev { r[r.len() - 1] } else { r[0] };
                let k = run.rows[usize::from(rev)];
                let from = at.map(|t| t.1).or(cx.here(b).map(xy)).unwrap_or(s);
                let s = f.near(s, from);
                let d = d2(from, s);
                if any.is_none_or(|t| d < t.0) {
                    any = Some((d, q, rev));
                }
                if let Some((k0, p)) = at {
                    let gap = (rows[k] - rows[k0]).abs();
                    if (1..=2).contains(&k.abs_diff(k0))
                        && d < (4.0 * gap).max(1.5 * cx.band)
                        && link.is_none_or(|t| d < t.0)
                        && stays(p, s)
                    {
                        link = Some((d, q, rev));
                    }
                }
            }
        }
        let Some((_, q, rev)) = link.or(any) else {
            break;
        };
        done[q] = true;
        let mut r = runs[q].pts.clone();
        if rev {
            r.reverse();
        }
        if let (true, Some((_, p))) = (link.is_some(), at) {
            // (round the axis, on from where the last one ended)
            let by = f.near(r[0], p)[1] - r[0][1];
            if by != 0.0 {
                r.iter_mut().for_each(|p| p[1] += by);
            }
        }
        let pass = Pass {
            pts: r.iter().map(|p| [p[0], p[1], cx.z(p[0], p[1])]).collect(),
            closed: false,
        };
        if link.is_some() {
            cx.surface_to(b, pass.pts[0], 0);
        } else {
            if let Some(l) = &last {
                cx.leave(b, l);
            }
            let lead = cx.pass_lead(&pass, false);
            cx.enter(b, &lead, pass.pts[0], first);
        }
        for &p in &pass.pts[1..] {
            *length += cx.here(b).map_or(0.0, |a| d3(a, p));
            cx.surface_to(b, p, 0);
        }
        at = Some((runs[q].rows[usize::from(!rev)], r[r.len() - 1]));
        last = Some(pass);
    }
    if let Some(l) = &last {
        cx.leave(b, l);
    }
    true
}

/// The direction rows run in a region: along its long axis (X when it has none).
fn long_axis(f: &Field, pos: &[[f64; 2]]) -> [f64; 2] {
    let n = pos.len().max(1) as f64;
    // (in cells)
    let at = |p: &[f64; 2]| [((p[0] - f.x0) / f.h).round(), ((p[1] - f.y0) / f.h).round()];
    let (mut mx, mut my) = (0.0, 0.0);
    for p in pos {
        let [x, y] = at(p);
        mx += x / n;
        my += y / n;
    }
    let (mut xx, mut xy, mut yy) = (0.0, 0.0, 0.0);
    for p in pos {
        let [x, y] = at(p);
        let (x, y) = (x - mx, y - my);
        xx += x * x;
        xy += x * y;
        yy += y * y;
    }
    let d = ((xx - yy).powi(2) + 4.0 * xy * xy).sqrt();
    let (big, small) = (0.5 * (xx + yy + d), 0.5 * (xx + yy - d));
    let a = 0.5 * (2.0 * xy).datan2(xx - yy);
    let deg = a.to_degrees();
    if big <= 1.3 * small.max(1e-9) || deg.abs() < 3.0 {
        return [1.0, 0.0];
    }
    if (deg.abs() - 90.0).abs() < 3.0 {
        return [0.0, 1.0];
    }
    let (s, c) = a.dsin_cos();
    [c, s]
}

/// The regions: every cell's kind (the transition already given to rows or levels).
fn classify(cx: &Ctx, slope: &[f64]) -> Vec<Kind> {
    let f = &cx.f;
    let (lo, hi) = (cx.op.slope_shallow, cx.op.slope_steep);
    let mut kind = vec![Kind::None; f.len()];
    // surely of a kind first, the cells by a split then with what they touch
    let sure = |s: f64| {
        if s < lo - HYSTERESIS {
            Kind::Shallow
        } else if s > hi + HYSTERESIS {
            Kind::Steep
        } else if s > lo + HYSTERESIS && s < hi - HYSTERESIS {
            Kind::Transition
        } else {
            Kind::None
        }
    };
    let mut next: Vec<usize> = Vec::new();
    for c in 0..f.len() {
        if f.on[c] {
            kind[c] = sure(slope[c]);
            if kind[c] != Kind::None {
                next.push(c);
            }
        }
    }
    let fits = |s: f64, k: Kind| match k {
        Kind::Shallow => s <= lo + HYSTERESIS,
        Kind::Steep => s >= hi - HYSTERESIS,
        Kind::Transition => s >= lo - HYSTERESIS && s <= hi + HYSTERESIS,
        Kind::None => false,
    };
    while !next.is_empty() {
        let mut then = Vec::new();
        for &c in &next {
            for n in around(f, c) {
                if f.on[n] && kind[n] == Kind::None && fits(slope[n], kind[c]) {
                    kind[n] = kind[c];
                    then.push(n);
                }
            }
        }
        next = then;
    }
    for c in 0..f.len() {
        if f.on[c] && kind[c] == Kind::None {
            kind[c] = if slope[c] < lo {
                Kind::Shallow
            } else if slope[c] > hi {
                Kind::Steep
            } else {
                Kind::Transition
            };
        }
    }
    // a sharp edge the ball rolls over: the surface there is one point of the part
    for (c, k) in kind.iter_mut().enumerate() {
        let [ux, uy] = f.uphill(c);
        let l = ux.dhypot(uy);
        if matches!(k, Kind::Shallow | Kind::Transition)
            && l > 0.05
            && f.curvature(c, ux / l, uy / l) > 0.85 / cx.r
        {
            *k = Kind::None;
        }
    }
    kind
}

/// The transition given to rows or levels, whichever is shorter there, and specks to what is
/// round them.
fn settle(cx: &Ctx, slope: &[f64], kind: &mut [Kind]) {
    let f = &cx.f;
    let mid: Vec<bool> = kind.iter().map(|&k| k == Kind::Transition).collect();
    let (_, parts) = groups(&mid, f);
    for cells in &parts {
        let (pos, round) = placed(f, cells);
        // (all the way round the bar: along it)
        let u = if round {
            [1.0, 0.0]
        } else {
            long_axis(f, &pos)
        };
        let mut steps: Vec<f64> = cells.iter().map(|&c| cx.row_step(c, u)).collect();
        steps.sort_by(f64::total_cmp);
        let tight = steps[steps.len() / 20];
        let (mut rows, mut levels) = (0.0, 0.0);
        for &c in cells {
            let [zx, zy, ..] = f.d[c];
            if f.round.is_some() {
                let [xx, xy, yy] = f.metric(c);
                let along = u[0] * u[0] * xx + 2.0 * u[0] * u[1] * xy + u[1] * u[1] * yy;
                rows += along.sqrt() / tight;
                levels += (xx * yy - xy * xy).max(0.0).sqrt() / cx.level_step(c);
                continue;
            }
            let zu = zx * u[0] + zy * u[1];
            rows += (1.0 + zu * zu).sqrt() / tight;
            levels += (1.0 + zx * zx + zy * zy).sqrt() / cx.level_step(c);
        }
        let k = if rows <= levels {
            Kind::Shallow
        } else {
            Kind::Steep
        };
        for &c in cells {
            kind[c] = k;
        }
    }
    for (from, to) in [(Kind::Steep, Kind::Shallow), (Kind::Shallow, Kind::Steep)] {
        let of: Vec<bool> = kind.iter().map(|&k| k == from).collect();
        let (_, parts) = groups(&of, f);
        for cells in parts.iter().filter(|c| c.len() < 6) {
            if cells.iter().all(|&c| slope[c] < 75.0) {
                for &c in cells {
                    kind[c] = to;
                }
            }
        }
    }
}

/// How much was planned (mm of cutting).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Summary {
    pub rows: f64,
    pub levels: f64,
    pub corners: f64,
}

/// Plan an adaptive finish: `sel` the picked faces (their own drop-cutter), `rest` the material
/// the operations before left, `stock` that material itself, `top` the stock's top, `profile`
/// what the tool's finish is in the material (the feed and the splits are the operation's, set
/// from it already).
#[allow(clippy::too_many_arguments)]
pub fn plan(
    b: &mut Builder,
    dc: &DropCutter3,
    cutter: &Cutter,
    sel: Option<&DropCutter3>,
    rest: Option<&RestMap>,
    stock: Option<&crate::sim3::Heightmap3>,
    top: f64,
    safe: f64,
    op: &AdaptiveFinish,
    profile: Option<&crate::finish_profile::FinishProfile>,
) -> Result<Summary, String> {
    let ball = match *cutter {
        Cutter::Ball { radius } => Some(radius),
        Cutter::TaperedBall { tip_radius, .. } => Some(tip_radius),
        Cutter::Flat { .. } | Cutter::Bull { .. } => None,
        Cutter::Cone { .. } => {
            return Err(
                "adaptive finishing takes a ball, a tapered ball or (flats only) a flat tool"
                    .into(),
            )
        }
    };
    if op.slope_steep < op.slope_shallow {
        return Err(format!(
            "adaptive finishing: the steep split ({}) is below the shallow one ({})",
            op.slope_steep, op.slope_shallow
        ));
    }
    let r = ball.unwrap_or(cutter.radius());
    let order = |v: [f64; 2]| [v[0].min(v[1]), v[0].max(v[1])];
    let ([x0, x1], [y0, y1]) = (order(op.x_range), order(op.y_range));
    let h = (r / 10.0)
        .clamp(0.02, 0.5)
        .max(((x1 - x0) * (y1 - y0) / MAX_POINTS).sqrt());
    let nx = ((x1 - x0) / h + 1e-9).floor() as usize + 1;
    let ny = ((y1 - y0) / h + 1e-9).floor() as usize + 1;
    if nx < 8 || ny < 8 {
        return Err("adaptive finishing: the area is smaller than the tool".into());
    }
    let mut f = Field {
        // (centred, so both edges of the range are as near)
        x0: x0 + 0.5 * ((x1 - x0) - (nx - 1) as f64 * h),
        y0: y0 + 0.5 * ((y1 - y0) - (ny - 1) as f64 * h),
        h,
        nx,
        ny,
        z: vec![op.floor + op.leave_z; nx * ny],
        on: vec![false; nx * ny],
        d: Vec::new(),
        round: None,
    };
    // (on every core: the surface's rows asked ahead, see crate::prefetch)
    let rows: Vec<usize> = (0..ny).collect();
    let ahead = crate::prefetch::ahead(&rows, |&j| {
        for c in j * nx..(j + 1) * nx {
            let [x, y] = f.pos(c);
            let z = dc.z_at(x, y, f64::NEG_INFINITY);
            if let (Some(s), true) = (sel, z.is_finite() && z >= op.floor - 1e-6) {
                s.z_at(x, y, f64::NEG_INFINITY);
            }
        }
    });
    let sampled = crate::prefetch::using(ahead, || {
        for c in 0..f.len() {
            if c % nx == 0 && crate::budget::over() {
                return false;
            }
            let [x, y] = f.pos(c);
            let z = dc.z_at(x, y, f64::NEG_INFINITY);
            if z.is_finite() && z >= op.floor - 1e-6 {
                f.z[c] = z + op.leave_z;
                f.on[c] = sel.is_none_or(|s| {
                    super::rotary_finish::on_faces(
                        z,
                        s.z_at(x, y, f64::NEG_INFINITY),
                        f64::NEG_INFINITY,
                    )
                });
            }
        }
        true
    });
    if !sampled {
        return Ok(Summary::default());
    }
    let m = ((0.3 * r / h).ceil() as usize).clamp(2, 3);
    f.d = fit(&f.z, nx, ny, h, m);
    let at = match profile {
        Some(p) => p.point(op.finish, r),
        None => crate::finish_profile::default_point(op.finish, r),
    };
    let target = at.scallop;
    let flat = match ball {
        Some(_) => at.stepover,
        // (a flat tool leaves no cusps on a flat: a tenth to four tenths of it apart)
        None => (0.2 + 0.6 * op.finish.clamp(0.0, 1.0)) * r,
    };
    let over = rest.map(|m| (|x: f64, y: f64| m.at(x, y), m.cell));
    let mut cx = Ctx {
        part: Part::Flat(dc),
        op,
        r,
        flat,
        up: op.leave_z,
        hollow: at.hollow.sqrt(),
        corner_feed: profile.map_or(1.0, |p| p.corner_feed),
        tip: profile.map_or((0.0, 1.0), |p| {
            (p.tip_slope.to_radians().dtan(), at.tip.sqrt())
        }),
        tip_slope: crate::finish_profile::DEFAULT_TIP_SLOPE,
        band: op.overlap.max(0.0) * r,
        tol: (0.1 * target).clamp(0.0002, 0.001),
        // (a straight move along a hollow stands off it little next to the scallop)
        sample: (1.6 * r * target).sqrt().clamp(0.05, 0.5),
        safe,
        top,
        rest: over.as_ref().map(|(over, cell)| Rest {
            over,
            cell: *cell,
            body: &[],
        }),
        f,
    };
    let stock = stock.map(|hm| |x: f64, y: f64| hm.at(x, y));
    let sum = cut(
        b,
        &mut cx,
        ball.is_some(),
        stock.as_ref().map(|s| s as &dyn Fn(f64, f64) -> f64),
        target,
        profile,
    );
    b.rapid3(None, None, Some(safe));
    Ok(sum)
}

/// The surface classified and cut.
fn cut(
    b: &mut Builder,
    cx: &mut Ctx,
    ball: bool,
    stock: Option<&dyn Fn(f64, f64) -> f64>,
    target: f64,
    profile: Option<&crate::finish_profile::FinishProfile>,
) -> Summary {
    let (op, flat) = (cx.op, cx.flat);
    let slope: Vec<f64> = (0..cx.f.len()).map(|c| cx.f.steepest(c)).collect();
    let kind = if ball {
        let mut kind = classify(cx, &slope);
        average_bends(&mut cx.f);
        settle(cx, &slope, &mut kind);
        kind
    } else {
        if (0..cx.f.len()).any(|c| cx.f.on[c] && slope[c] > FLAT_SLOPE) {
            b.warnings.push("adaptive finishing: a flat tool finishes the flat areas only; the sloped ones take a ball".into());
        }
        slope
            .iter()
            .zip(&cx.f.on)
            .map(|(&s, &on)| {
                if on && s <= FLAT_SLOPE {
                    Kind::Shallow
                } else {
                    Kind::None
                }
            })
            .collect()
    };
    if let Some(stock) = stock {
        too_thick(b, cx, &kind, stock, 2.0 * cx.r);
    }
    let mut first = true;
    if op.finish_depth > 0.0 {
        // the same regions, that much higher, a third of the tool's radius apart
        let d = op.finish_depth;
        cx.f.z.iter_mut().for_each(|z| *z += d);
        (cx.up, cx.flat) = (cx.up + d, flat.max(0.33 * cx.r));
        b.comment("--- adaptive finishing: down to the finish depth ---");
        regions(b, cx, &kind, ball, &mut first);
        cx.f.z.iter_mut().for_each(|z| *z -= d);
        (cx.up, cx.flat) = (op.leave_z, flat);
    }
    b.comment("--- adaptive finishing ---");
    b.comment(format!(
        "scallop {target:.4} mm, {flat:.3} mm apart on a flat{}",
        profile.map_or(String::new(), |p| format!(
            " (finish profile: {})",
            p.material
        ))
    ));
    regions(b, cx, &kind, ball, &mut first)
}

/// Plan an adaptive finish round the bar: the tool dropped towards the axis, A turning with X.
/// `dc` the part under the tool as planned with, `sel` the picked faces and the rest of the part
/// beside them ([`crate::faces_and_beside`]), `offset` the part under
/// the tool as it is, reaching as far off the axis as it may be put; `ball` the tool's own ball's
/// radius; `stock` the material the operations before left; `part_r` the part's largest radius;
/// `a_rate` the most A turns (deg/min) by feed and by rapid. `reach`: the shank's and the
/// holder's radius and how far above the tip each starts.
#[allow(clippy::too_many_arguments)]
pub fn plan_bar(
    b: &mut Builder,
    dc: &DropCutter,
    sel: Option<(&DropCutter, &DropCutter)>,
    offset: Option<&DropCutter>,
    body: &[(&DropCutter, f64)],
    far: Option<(&crate::mesh::Mesh, &crate::dropcutter::OffsetDrop)>,
    far_body: &[(&crate::dropcutter::OffsetDrop, f64)],
    ball: f64,
    stock: Option<&crate::sim::RadialMap>,
    part_r: f64,
    top: f64,
    safe: f64,
    (a_rate, a_rapid): (f64, f64),
    reach: &[(f64, f64)],
    op: &RotaryAdaptiveFinish,
    profile: Option<&crate::finish_profile::FinishProfile>,
) -> Result<Summary, String> {
    let r = match dc.cutter() {
        Cutter::Ball { radius } => radius,
        Cutter::TaperedBall { tip_radius, .. } => tip_radius,
        _ => return Err("rotary adaptive finishing takes a ball or a tapered ball".into()),
    };
    if op.slope_steep < op.slope_shallow {
        return Err(format!(
            "rotary adaptive finishing: the steep split ({}) is below the shallow one ({})",
            op.slope_steep, op.slope_shallow
        ));
    }
    let order = |v: [f64; 2]| [v[0].min(v[1]), v[0].max(v[1])];
    let ([x0, x1], [a0, a1]) = (order(op.x_range), order(op.a_range));
    let full = a1 - a0 >= 360.0 - 1e-9;
    let at = part_r.max(r);
    let (ya, yb) = (a0.to_radians() * at, a1.to_radians() * at);
    let turn = std::f64::consts::TAU * at;
    let span = if full { turn } else { yb - ya };
    let mut h = (r / 10.0)
        .clamp(0.02, 0.5)
        .max(((x1 - x0) * span / MAX_POINTS).sqrt());
    let ny = if full {
        let n = (span / h).ceil();
        h = span / n;
        n as usize
    } else {
        (span / h + 1e-9).floor() as usize + 1
    };
    let nx = ((x1 - x0) / h + 1e-9).floor() as usize + 1;
    if nx < 8 || ny < 8 {
        return Err("rotary adaptive finishing: the area is smaller than the tool".into());
    }
    let floor = op.min_radius.max(0.0);
    let mut f = Field {
        x0: x0 + 0.5 * ((x1 - x0) - (nx - 1) as f64 * h),
        y0: if full {
            ya
        } else {
            ya + 0.5 * (span - (ny - 1) as f64 * h)
        },
        h,
        nx,
        ny,
        z: vec![floor + op.leave_radial; nx * ny],
        on: vec![false; nx * ny],
        d: Vec::new(),
        round: Some(Round { at, ball: r, full }),
    };
    let near = NearbyDrop::new(dc);
    let sel = sel.map(|(s, b)| (NearbyDrop::new(s), NearbyDrop::new(b)));
    // (Mar: "the spinners just spin without progress": the impeller's took 90 s with its wheel
    // turning and nothing told) how far it is, told as it goes: the surface, a few per mille;
    // the steep regions' levels and walls the most of it (see steep)
    crate::step_span(Some((0, STEEP_FROM)));
    for c in 0..f.len() {
        if c % nx == 0 && crate::budget::over() {
            return Ok(Summary::default());
        }
        if c % nx == 0 {
            crate::phase_step("surface", c / nx, ny);
        }
        let [x, y] = f.pos(c);
        let a = (y / at).to_degrees();
        let z = near.tip(x, a, 0.0, -1.0);
        if z > 0.0 && z >= floor - 1e-6 {
            f.z[c] = z + op.leave_radial;
            // (on the picks only: not rolling over their edge, down the face beside them)
            f.on[c] = sel.as_ref().is_none_or(|(s, b)| {
                super::rotary_finish::on_faces_only(
                    z,
                    s.tip(x, a, 0.0, -1.0),
                    b.tip(x, a, 0.0, -1.0),
                    -1.0,
                )
            });
        }
    }
    let m = ((0.3 * r / h).ceil() as usize).clamp(2, 3);
    f.d = if full {
        // (the last rows before the first, and the first after the last)
        let k = (2 * m + 1).min(ny);
        let rows = |from: usize, to: usize| f.z[from * nx..to * nx].iter().copied();
        let z: Vec<f64> = rows(ny - k, ny)
            .chain(rows(0, ny))
            .chain(rows(0, k))
            .collect();
        fit(&z, nx, ny + 2 * k, h, m)[k * nx..(k + ny) * nx].to_vec()
    } else {
        fit(&f.z, nx, ny, h, m)
    };
    let point = match profile {
        Some(p) => p.point(op.finish, r),
        None => crate::finish_profile::default_point(op.finish, r),
    };
    let target = point.scallop;
    // what the vise planner reads of the operation
    let flat_op = AdaptiveFinish {
        tool: op.tool,
        index_a: 0.0,
        x_range: [x0, x1],
        y_range: [ya, yb],
        finish: op.finish,
        slope_shallow: op.slope_shallow,
        slope_steep: op.slope_steep,
        overlap: op.overlap,
        no_profile: op.no_profile,
        finish_depth: op.finish_depth,
        floor,
        leave_z: op.leave_radial,
        leave_xy: 0.0,
        faces: Vec::new(),
        feed: op.feed,
        plunge_feed: op.plunge_feed,
        ramp_angle: op.ramp_angle,
        smoothing: None,
        descents: op.descents.clone(),
        order: op.order,
    };
    let grown = stock.map(|s| grow(s, dc.cutter().radius()));
    // (the stock grown by what is wider than the ball: the shank, the holder)
    let bodies: Vec<(crate::sim::RadialMap, f64)> = stock
        .map(|s| {
            reach
                .iter()
                .filter(|&&(rad, _)| rad > r + 0.01)
                .map(|&(rad, h)| (grow(s, rad), h))
                .collect()
        })
        .unwrap_or_default();
    let over = grown.as_ref().map(|m| {
        (
            |x: f64, y: f64| stock_at(m, x, (y / at).to_degrees(), top),
            0.5,
        )
    });
    // (the walls faced: the part, a drop that reaches as far as Y may go)
    let tipf = |x: f64, a: f64, y: f64, fl: f64| match far {
        Some((_, d)) => d.tip(x, a, y, fl),
        None => fl,
    };
    // (the shank and the holder, each from where it starts above the tip, clear of the part
    // with the tip at `z`: a wall faced only as far as they are)
    let clearf = |x: f64, a: f64, y: f64, z: f64| {
        far_body
            .iter()
            .all(|&(b, h)| b.tip(x, a, y, (z + h).max(0.0)) <= z + h + LEAN_TOL)
    };
    let facing = far.map(|(mesh, _)| Facing {
        near: crate::left3d::Near::new(
            mesh,
            (0.5 * ball).max(0.2),
            ball + op.leave_radial.max(0.0) + 0.5,
        ),
        ball,
        most: 0.8 * mesh.max_radius(),
        y_lim: super::facing::NO_Y_LIM,
        tip: &tipf,
        leave: op.leave_radial,
        floor,
        tol: (0.1 * target).clamp(0.0002, 0.001),
        sample: (1.6 * r * target).sqrt().clamp(0.05, 0.5),
        feeds: (
            op.feed,
            op.plunge_feed,
            op.ramp_angle.clamp(0.0, 89.0).to_radians().tan(),
        ),
        clear: (!far_body.is_empty())
            .then_some(&clearf as &(dyn Fn(f64, f64, f64, f64) -> bool + Sync)),
        smooth: op.lean == crate::job::Lean::Smooth,
    });
    let mut cx = Ctx {
        part: Part::Bar(Bar {
            dc: near,
            offset: offset.map(NearbyDrop::new),
            body: body.iter().map(|&(d, h)| (NearbyDrop::new(d), h)).collect(),
            ball,
            y_most: op.y_offset.map_or(ball, f64::abs).min(ball),
            a_rate,
            a_rapid,
            turned: SyncCell::new(0.0),
            y: SyncCell::new(0.0),
            facing: facing.as_ref(),
        }),
        op: &flat_op,
        r,
        flat: point.stepover,
        up: op.leave_radial,
        hollow: point.hollow.sqrt(),
        corner_feed: profile.map_or(1.0, |p| p.corner_feed),
        tip: profile.map_or((0.0, 1.0), |p| {
            (p.tip_slope.to_radians().dtan(), point.tip.sqrt())
        }),
        tip_slope: profile.map_or(crate::finish_profile::DEFAULT_TIP_SLOPE, |p| p.tip_slope),
        band: op.overlap.max(0.0) * r,
        tol: (0.1 * target).clamp(0.0002, 0.001),
        sample: (1.6 * r * target).sqrt().clamp(0.05, 0.5),
        safe,
        top,
        rest: over.as_ref().map(|(over, cell)| Rest {
            over,
            cell: *cell,
            body: &bodies,
        }),
        f,
    };
    let stock = stock.map(|m| |x: f64, y: f64| stock_at(m, x, (y / at).to_degrees(), top));
    let sum = cut(
        b,
        &mut cx,
        true,
        stock.as_ref().map(|s| s as &dyn Fn(f64, f64) -> f64),
        target,
        profile,
    );
    b.rapid_r(safe);
    Ok(sum)
}

/// The stock's radius at `x` under the tool with the part at A `a` (`none` past the map's ends).
fn stock_at(m: &crate::sim::RadialMap, x: f64, a: f64, none: f64) -> f64 {
    let g = m.grid;
    let i = ((x - g.x0) / g.dx).floor();
    if i < 0.0 || i >= g.nx as f64 {
        return none;
    }
    // (the part's angle under the tool)
    let j = ((90.0 - a).rem_euclid(360.0) / 360.0 * g.na as f64) as usize % g.na;
    m.r[i as usize * g.na + j] as f64
}

/// The stock as far out as it is anywhere within `radius` (and a cell) of each place.
fn grow(m: &crate::sim::RadialMap, radius: f64) -> crate::sim::RadialMap {
    let g = m.grid;
    let mut out = m.clone();
    let ki = (radius / g.dx).ceil() as usize + 1;
    for i in 0..g.nx {
        for j in 0..g.na {
            let mut v = 0.0f32;
            for q in i.saturating_sub(ki)..=(i + ki).min(g.nx - 1) {
                v = v.max(m.r[q * g.na + j]);
            }
            out.r[i * g.na + j] = v;
        }
    }
    let along = out.r.clone();
    let step = std::f64::consts::TAU / g.na as f64;
    for i in 0..g.nx {
        let row = &along[i * g.na..(i + 1) * g.na];
        for j in 0..g.na {
            // (the tool's side reaches so far round material at that radius)
            let mut v = row[j];
            for k in 1..=g.na / 2 {
                for q in [(j + k) % g.na, (j + g.na - k) % g.na] {
                    let d = (k - 1) as f64 * step;
                    let (s, c) = d.dsin_cos();
                    if c > 0.0 && row[q] as f64 * s <= radius {
                        v = v.max(row[q]);
                    }
                }
            }
            out.r[i * g.na + j] = v;
        }
    }
    out
}

/// The material over the surface to be finished, along its normal: more than a finish should
/// take (over an area as big as the tool's) is said. (The whole depth is cut in one pass.)
fn too_thick(b: &mut Builder, cx: &Ctx, kind: &[Kind], stock: &dyn Fn(f64, f64) -> f64, d: f64) {
    let f = &cx.f;
    let (mut n, mut most) = (0.0, 0.0f64);
    for (c, &k) in kind.iter().enumerate() {
        let [zx, zy, ..] = f.d[c];
        let wide = f.stretch(f.z[c]);
        let zy = zy / wide;
        let l = (1.0 + zx * zx + zy * zy).sqrt();
        // (not up a wall, whose stock is beside it)
        if k == Kind::None || l > 2.0 {
            continue;
        }
        let p = f.pos(c);
        let touch = [
            p[0] + cx.r * zx / l,
            p[1] + cx.r * zy / l,
            f.z[c] + cx.r * (1.0 - 1.0 / l),
        ];
        let t = if let Some(Round { at, .. }) = f.round {
            // (beside the radius: round it)
            let (side, up) = (cx.r * zy / l, touch[2]);
            (stock(touch[0], p[1] + at * side.datan2(up)) - up.dhypot(side)) / l
        } else {
            (stock(touch[0], touch[1]) - touch[2]) / l
        };
        if t > THICK * d {
            n += wide;
            most = most.max(t);
        }
    }
    if n * f.h * f.h > d * d {
        b.warnings.push(format!(
            "{}: up to {most:.1} mm of material stands on the surface, cut in one pass by a {d:.2} mm tool: add a {} roughing before it",
            if f.round.is_some() { "rotary adaptive finishing" } else { "adaptive finishing" },
            if f.round.is_some() { "rotary" } else { "3D" }
        ));
    }
}

/// A region to cut no wider than this either side of its middle (in spacings on a flat), and
/// longer than this many times its width, is a strip: cut along itself ([`along`]).
const STRIP_WIDE: f64 = 4.0;
const STRIP_LONG: f64 = 3.0;

/// (Mar: a blade's tip picked, "it should really just machine the picked surface and follow the
/// contour smoothly") Narrow strips cut along themselves: rings at even distances in from the
/// strip's edges (on the surface), the outer first, each as far from the next as the tightest
/// point across them needs, linked ring to ring along the surface. Rows along a straight way, or
/// levels, cross a strip that bends or falls along its length in many short strokes, each one
/// entered and left. The strips' cells are taken out of `kind`. Returns the length planned.
fn along(b: &mut Builder, cx: &Ctx, kind: &mut [Kind], first: &mut bool) -> f64 {
    let f = &cx.f;
    // (the edges the ball rolls over too: along a strip it goes over them, not round)
    let (_, all) = groups(&f.on, f);
    // each strip's chains of rings, and where the tool is off the axis for it
    let mut chains: Vec<(Vec<Pass>, f64)> = Vec::new();
    for cells in &all {
        let Some(levels) = strip(cx, cells) else {
            continue;
        };
        for &c in cells {
            kind[c] = Kind::None;
        }
        let y = best_offset(cx, cells, cells);
        let mut open: Vec<Vec<Pass>> = Vec::new();
        for rings in levels {
            // each ring after the one beside it, outside it
            let mut grown = vec![false; open.len()];
            for p in rings {
                let near = (0..grown.len())
                    .filter(|&k| !grown[k])
                    .filter_map(|k| {
                        let last = open[k].last()?;
                        let d = last
                            .pts
                            .iter()
                            .step_by(4)
                            .map(|&q| f.gap(xy(q), xy(p.pts[0])))
                            .fold(f64::INFINITY, f64::min);
                        (last.closed == p.closed && d < 4.0 * cx.flat + f.h).then_some((d, k))
                    })
                    .min_by(|a, c| a.0.total_cmp(&c.0));
                match near {
                    Some((_, k)) => {
                        grown[k] = true;
                        open[k].push(p);
                    }
                    None => open.push(vec![p]),
                }
            }
        }
        chains.extend(open.into_iter().map(|c| (c, y)));
    }
    let mut length = 0.0;
    // nearest chain next
    while !chains.is_empty() && !crate::budget::over() {
        let from = cx.here(b).map_or([f.x0, f.y0], xy);
        let k = (0..chains.len())
            .min_by(|&p, &q| {
                let d = |k: usize| f.gap(xy(chains[k].0[0].pts[0]), from);
                d(p).total_cmp(&d(q))
            })
            .expect("not empty");
        let (chain, y) = chains.remove(k);
        cx.offset(b, y);
        length += chain
            .iter()
            .map(|p| p.pts.windows(2).map(|w| d3(w[0], w[1])).sum::<f64>())
            .sum::<f64>();
        emit_chain(b, cx, &chain, first);
    }
    cx.offset(b, 0.0);
    length
}

/// A group of cells to cut, if it is a strip ([`STRIP_WIDE`], [`STRIP_LONG`]): its rings, level
/// by level from the outside in.
fn strip(cx: &Ctx, cells: &[usize]) -> Option<Vec<Vec<Pass>>> {
    use std::cmp::Reverse;
    let f = &cx.f;
    if cells.len() < 16 {
        return None;
    }
    let mut inside = vec![false; f.len()];
    for &c in cells {
        inside[c] = true;
    }
    // (the length on the surface of a step from a cell)
    let len = |c: usize, (di, dj): (isize, isize)| {
        let [xx, xy, yy] = f.metric(c);
        let (a, b) = (di as f64, dj as f64);
        f.h * (a * a * xx + 2.0 * a * b * xy + b * b * yy).max(0.0).sqrt()
    };
    const SIDES: [(isize, isize); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];
    const ROUND: [(isize, isize); 8] = [
        (1, 0),
        (-1, 0),
        (0, 1),
        (0, -1),
        (1, 1),
        (1, -1),
        (-1, 1),
        (-1, -1),
    ];
    // how far in from its edge each cell is, on the surface (the edge half a step out)
    let mut d = vec![f64::INFINITY; f.len()];
    let mut heap = std::collections::BinaryHeap::new();
    for &c in cells {
        let e = SIDES
            .iter()
            .filter(|&&s| f.step(c, s, 1).is_none_or(|n| !inside[n]))
            .map(|&s| 0.5 * len(c, s))
            .fold(f64::INFINITY, f64::min);
        if e.is_finite() {
            d[c] = e;
            heap.push(Reverse((e.to_bits(), c)));
        }
    }
    while let Some(Reverse((bits, c))) = heap.pop() {
        let at = f64::from_bits(bits);
        if at > d[c] {
            continue;
        }
        for &s in &ROUND {
            if let Some(n) = f.step(c, s, 1).filter(|&n| inside[n]) {
                let v = at + len(c, s);
                if v < d[n] {
                    d[n] = v;
                    heap.push(Reverse((v.to_bits(), n)));
                }
            }
        }
    }
    let wide = cells.iter().map(|&c| d[c]).fold(0.0, f64::max);
    let area: f64 = cells
        .iter()
        .map(|&c| {
            let [xx, xy, yy] = f.metric(c);
            f.h * f.h * (xx * yy - xy * xy).max(0.0).sqrt()
        })
        .sum();
    if !wide.is_finite() || wide > STRIP_WIDE * cx.flat || area < STRIP_LONG * 4.0 * wide * wide {
        return None;
    }
    // the spacing across: what the tightest point needs (as a region's rows: see settle)
    let mut steps: Vec<f64> = cells
        .iter()
        .map(|&c| {
            // (along the rings: square to the way in from the edge)
            let slope = |s: (isize, isize)| {
                let ahead = f.step(c, s, 1).filter(|&n| inside[n]);
                let back = f.step(c, (-s.0, -s.1), 1).filter(|&n| inside[n]);
                match (ahead, back) {
                    (Some(a), Some(b)) => (d[a] - d[b]) / (2.0 * f.h),
                    (Some(a), None) => (d[a] - d[c]) / f.h,
                    (None, Some(b)) => (d[c] - d[b]) / f.h,
                    (None, None) => 0.0,
                }
            };
            let (gx, gy) = (slope((1, 0)), slope((0, 1)));
            let l = gx.dhypot(gy);
            let u = if l > 1e-9 {
                [-gy / l, gx / l]
            } else {
                [1.0, 0.0]
            };
            cx.surface_step(c, u)
        })
        .collect();
    steps.sort_by(f64::total_cmp);
    let tight = steps[steps.len() / 20].max(0.05 * cx.flat);
    let n = ((wide / tight - 1e-9).ceil() as usize).max(1);
    // the field the rings are lines of: in the strip how far in, a little below nothing out of it
    let v: Vec<f64> = (0..f.len())
        .map(|c| if inside[c] { d[c] } else { -0.5 * f.h })
        .collect();
    let mut corner = vec![false; f.len()];
    for &c in cells {
        corner[c] = true;
        for s in [(-1, 0), (0, -1)] {
            if let Some(n) = f.step(c, s, 1) {
                corner[n] = true;
                if let Some(m) = f.step(n, (s.1, s.0), 1) {
                    corner[m] = true;
                }
            }
        }
    }
    let squares: Vec<usize> = (0..f.len()).filter(|&c| corner[c]).collect();
    let levels = (0..n)
        .map(|k| {
            let at = wide * (2 * k + 1) as f64 / (2 * n) as f64;
            lines(f, &v, at, &squares)
                .into_iter()
                .filter(|(pts, _)| pts.len() >= 2)
                .map(|(pts, closed)| Pass {
                    pts: on_surface(cx, &pts),
                    closed,
                })
                // (a speck of a ring round a bump in the middle: the rings beside it reach it)
                .filter(|p| {
                    !p.closed || p.pts.windows(2).map(|w| d3(w[0], w[1])).sum::<f64>() > 2.0 * tight
                })
                .collect()
        })
        .collect();
    Some(levels)
}

/// The lines where `v` (on the grid's cells) is `at`, over the squares whose lower corners are
/// `squares`: each with what is over `at` on its right, and whether it closes.
fn lines(f: &Field, v: &[f64], at: f64, squares: &[usize]) -> Vec<(Vec<[f64; 2]>, bool)> {
    let nx = f.nx;
    let mut segs: Vec<(usize, usize)> = Vec::new();
    for &k in squares {
        let (i, j) = (k % nx, k / nx);
        if i + 1 >= nx || (j + 1 >= f.ny && !f.wraps()) {
            continue;
        }
        let o = f.above(k);
        let c = [k, k + 1, o + 1, o];
        let u = c.map(|q| v[q] > at);
        if u.iter().all(|&q| q) || u.iter().all(|&q| !q) {
            continue;
        }
        let edges = [2 * k, 2 * (k + 1) + 1, 2 * o, 2 * k + 1];
        // (as contours: in over the edge that goes into it, out over the one that leaves it)
        let ins: Vec<usize> = (0..4).filter(|&e| !u[e] && u[(e + 1) % 4]).collect();
        let outs: Vec<usize> = (0..4).filter(|&e| u[e] && !u[(e + 1) % 4]).collect();
        if outs.len() == 1 {
            segs.push((edges[ins[0]], edges[outs[0]]));
        } else {
            let mid = c.iter().map(|&q| v[q]).sum::<f64>() / 4.0 > at;
            for &e in &ins {
                let o = if mid { (e + 3) % 4 } else { (e + 1) % 4 };
                segs.push((edges[e], edges[o]));
            }
        }
    }
    let point = |e: usize| -> [f64; 2] {
        let k = e / 2;
        let pk = f.pos(k);
        let (n, pn) = if e.is_multiple_of(2) {
            (k + 1, [f.px(k % nx + 1), pk[1]])
        } else {
            (f.above(k), [pk[0], f.py(k / nx + 1)])
        };
        let t = ((v[k] - at) / (v[k] - v[n])).clamp(0.0, 1.0);
        [pk[0] + (pn[0] - pk[0]) * t, pk[1] + (pn[1] - pk[1]) * t]
    };
    let mut by_start: std::collections::HashMap<usize, usize> = std::collections::HashMap::new();
    let mut ends: std::collections::HashSet<usize> = std::collections::HashSet::new();
    for (k, &(a, e)) in segs.iter().enumerate() {
        by_start.insert(a, k);
        ends.insert(e);
    }
    let mut used = vec![false; segs.len()];
    let mut out = Vec::new();
    let order: Vec<usize> = (0..segs.len())
        .filter(|&k| !ends.contains(&segs[k].0))
        .chain(0..segs.len())
        .collect();
    for k0 in order {
        if used[k0] {
            continue;
        }
        let mut ids = vec![segs[k0].0];
        let mut k = k0;
        loop {
            used[k] = true;
            ids.push(segs[k].1);
            match by_start.get(&segs[k].1) {
                Some(&n) if !used[n] => k = n,
                _ => break,
            }
        }
        let closed = ids.len() > 3 && ids.first() == ids.last();
        let mut raw: Vec<[f64; 2]> = ids.into_iter().map(point).collect();
        for q in 1..raw.len() {
            raw[q] = f.near(raw[q], raw[q - 1]);
        }
        // (not two within a third of a step)
        let mut pts: Vec<[f64; 2]> = Vec::with_capacity(raw.len());
        for (q, &p) in raw.iter().enumerate() {
            let near = |l: &[f64; 2]| d2(*l, p) < 0.3 * f.h;
            if q + 1 == raw.len() {
                while pts.len() > 1 && pts.last().is_some_and(near) {
                    pts.pop();
                }
                pts.push(p);
            } else if !pts.last().is_some_and(near) {
                pts.push(p);
            }
        }
        out.push((pts, closed));
    }
    out
}

/// A way in plan, the tool resting on the surface along it: points between where a straight move
/// would cut in.
fn on_surface(cx: &Ctx, pts: &[[f64; 2]]) -> Vec<[f64; 3]> {
    fn between(cx: &Ctx, a: [f64; 3], c: [f64; 3], depth: u32, out: &mut Vec<[f64; 3]>) {
        let m = [0.5 * (a[0] + c[0]), 0.5 * (a[1] + c[1])];
        let zm = cx.z(m[0], m[1]);
        if depth < 4 && d2(xy(a), xy(c)) > 0.004 && zm > 0.5 * (a[2] + c[2]) + cx.tol {
            let m = [m[0], m[1], zm];
            between(cx, a, m, depth + 1, out);
            between(cx, m, c, depth + 1, out);
            return;
        }
        out.push(c);
    }
    let mut out: Vec<[f64; 3]> = Vec::with_capacity(pts.len());
    for &p in pts {
        let q = [p[0], p[1], cx.z(p[0], p[1])];
        match out.last() {
            Some(&a) => between(cx, a, q, 0, &mut out),
            None => out.push(q),
        }
    }
    out
}

/// The regions cut: narrow strips along themselves, steep, corners, shallow.
fn regions(b: &mut Builder, cx: &Ctx, kind: &[Kind], ball: bool, first: &mut bool) -> Summary {
    let mut sum = Summary::default();
    let mut kind = kind.to_vec();
    if ball {
        sum.rows = along(b, cx, &mut kind, first);
    }
    let kind = &kind[..];
    let part = |k: Kind| -> Vec<bool> { kind.iter().map(|&q| q == k).collect() };
    if ball {
        sum.levels = steep(b, cx, &part(Kind::Steep), first);
        let (chains, near) = corners(&cx.f);
        sum.corners = pencil(b, cx, &chains, first);
        sum.rows += shallow(
            b,
            cx,
            &part(Kind::Shallow),
            &near,
            &|c, u| cx.row_step(c, u),
            first,
        );
    } else {
        let near = vec![false; cx.f.len()];
        sum.rows = shallow(b, cx, &part(Kind::Shallow), &near, &|_, _| cx.flat, first);
    }
    sum
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A level broken along the picks' edge (Mar's impeller, its body picked): one contour and
    /// many pieces of two points, each shorter than the gap to the next, which come in no order.
    /// They are one pass, each piece once, in order along the level; and two levels apart stay
    /// two. (A piece's own start, nearer its end than the next one's, must not count as where it
    /// goes on: v4.8.4 began chains at pieces in the middle of a level: 4 passes here.)
    #[test]
    fn a_levels_pieces_are_joined_in_order_whatever_order_they_come_in() {
        let gap = |p: [f64; 2], q: [f64; 2]| d2(p, q);
        let near = |p: [f64; 2], _: [f64; 2]| p;
        let z = |_: f64, _: f64| 0.0;
        // (pieces 0.05 long, 0.1 apart, starts 0.15 apart along y; at x 0 and at x 5)
        let pieces = |x: f64| -> Vec<Pass> {
            (0..20)
                .map(|k| {
                    let y = 0.15 * k as f64;
                    Pass {
                        pts: vec![[x, y, 1.0], [x, y + 0.05, 1.0]],
                        closed: false,
                    }
                })
                .collect()
        };
        let mut all: Vec<Pass> = pieces(0.0).into_iter().chain(pieces(5.0)).collect();
        // (in no order: a fixed shuffle)
        let mut seed = 7u64;
        for k in (1..all.len()).rev() {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            all.swap(k, (seed >> 33) as usize % (k + 1));
        }
        let out = join_pieces(all, 0.2, &gap, &near, &z);
        assert_eq!(
            out.len(),
            2,
            "{:?}",
            out.iter().map(|p| p.pts.len()).collect::<Vec<_>>()
        );
        for p in &out {
            // every piece once (two points each, a point over each of 19 gaps), in order
            assert_eq!(p.pts.len(), 20 * 2 + 19);
            assert!(p.pts.windows(2).all(|w| w[1][1] > w[0][1]), "{:?}", p.pts);
            assert!(p.pts.iter().all(|q| q[0] == p.pts[0][0]));
        }
    }

    /// A plan stopped part way along one chain and met again by the next chains says so once.
    #[test]
    fn walls_faced_part_way_are_said_once() {
        let mut b = Builder::new();
        for _ in 0..3 {
            say_part_way(&mut b);
        }
        assert_eq!(
            b.warnings.iter().filter(|w| *w == FACED_PART_WAY).count(),
            1
        );
    }

    #[test]
    fn the_slider_goes_from_the_best_scallop_to_the_fastest() {
        assert!((target_scallop(0.0) - 0.002).abs() < 1e-12);
        assert!((target_scallop(1.0) - 0.02).abs() < 1e-9);
        assert!(target_scallop(0.4) < target_scallop(0.6));
        let t = grade_ticks();
        assert_eq!(t.iter().map(|t| t.1).collect::<Vec<_>>(), [5, 4, 3]);
        assert_eq!(t[0].0, 0.0);
        assert!(
            (t[1].0 - 0.398).abs() < 1e-9 && (t[2].0 - 0.699).abs() < 1e-9,
            "{t:?}"
        );
    }
}
