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
//! Steep and corners first, shallow last. Regions reach over each other by the overlap band,
//! the passes' ends staggered; passes are entered and left along themselves, never straight
//! down on the surface.

use super::three_axis::{descent_feed, DropCutter3, RestMap, REST_CLEAR};
#[allow(unused_imports)]
use crate::det::Det;
use crate::dropcutter::Cutter;
use crate::job::AdaptiveFinish;
use crate::toolpath::Builder;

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
}

impl Field {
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
        let j = ((p[1] - self.y0) / self.h).round().max(0.0) as usize;
        j.min(self.ny - 1) * self.nx + i.min(self.nx - 1)
    }
    fn inside(&self, p: [f64; 2]) -> bool {
        let e = 0.501 * self.h;
        p[0] >= self.x0 - e
            && p[1] >= self.y0 - e
            && p[0] <= self.px(self.nx - 1) + e
            && p[1] <= self.py(self.ny - 1) + e
    }
    /// The cell `k` steps of `d` from `c`.
    fn step(&self, c: usize, d: (isize, isize), k: isize) -> Option<usize> {
        let i = (c % self.nx) as isize + d.0 * k;
        let j = (c / self.nx) as isize + d.1 * k;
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
        (side((1, 0)).dhypot(side((0, 1))) / self.h)
            .datan()
            .to_degrees()
    }

    /// The curvature of the surface at a cell (1/mm, convex positive) along the direction
    /// (a, b) in plan.
    fn curvature(&self, c: usize, a: f64, b: f64) -> f64 {
        let [zx, zy, zxx, zxy, zyy] = self.d[c];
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

fn around(c: usize, nx: usize, ny: usize) -> impl Iterator<Item = usize> {
    let (i, j) = ((c % nx) as isize, (c / nx) as isize);
    (-1..=1isize)
        .flat_map(move |dj| (-1..=1isize).map(move |di| (i + di, j + dj)))
        .filter(move |&(a, b)| {
            (a, b) != (i, j) && a >= 0 && b >= 0 && a < nx as isize && b < ny as isize
        })
        .map(move |(a, b)| b as usize * nx + a as usize)
}

/// Connected groups (8 neighbours) of the cells `of` is true for: each cell's group + 1, and
/// the groups' cells.
fn groups(of: &[bool], nx: usize, ny: usize) -> (Vec<u32>, Vec<Vec<usize>>) {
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
            for n in around(c, nx, ny) {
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
fn reach_out(f: &Field, id: &[u32], reach: f64) -> (Vec<f32>, Vec<u32>) {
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
            for n in around(c, f.nx, f.ny) {
                let across = n % f.nx != c % f.nx && n / f.nx != c / f.nx;
                let v = dist[c] + if across { g } else { s };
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
    dc: &'a DropCutter3,
    op: &'a AdaptiveFinish,
    f: Field,
    /// Stock left, up.
    up: f64,
    /// Where the ball cuts with its tip: up to this slope (its tangent), the spacing's share.
    tip: (f64, f64),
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
    rest: Option<&'a RestMap>,
}

/// One pass: its points (the tool's tip), and whether it goes round (its last point its first
/// again).
#[derive(Clone)]
struct Pass {
    pts: Vec<[f64; 3]>,
    closed: bool,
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
        self.dc.z_at(x, y, self.op.floor) + self.up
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
        let (zu, zw) = (zx * u[0] + zy * u[1], zx * w[0] + zy * w[1]);
        // across the row, on the surface
        let a = -zu * zw / (1.0 + zu * zu);
        let k = self.f.curvature(c, a * u[0] + w[0], a * u[1] + w[1]);
        let share = if zx.dhypot(zy) < self.tip.0 {
            self.tip.1
        } else {
            1.0
        };
        share * self.centres(k) * ((1.0 + zu * zu) / (1.0 + zu * zu + zw * zw)).sqrt()
    }

    /// The spacing on the surface of level contours at a cell.
    fn level_step(&self, c: usize) -> f64 {
        let [zx, zy, ..] = self.f.d[c];
        self.centres(self.f.curvature(c, zx, zy))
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
            hi = hi.max(rest.at(a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t));
        }
        (hi + REST_CLEAR).min(self.safe)
    }

    /// To above `p` by rapid from wherever the tool is, then down to it by feed.
    fn go(&self, b: &mut Builder, p: [f64; 3], first: bool) {
        let start = match self.rest {
            Some(r) => (r.at(p[0], p[1]) + REST_CLEAR)
                .min(self.top + 1.0)
                .max(p[2]),
            None => (self.top + 1.0).max(p[2]),
        };
        // a short way low over the material at the feed, if that is quicker than up to the
        // safe height and back
        if let (false, Some(q), Some(_)) = (first, b.p3, self.rest) {
            let up = self.over(xy(q), xy(p), q[2].max(start));
            let low = d2(xy(q), xy(p)) / self.op.feed.max(1.0);
            let high = 2.0 * (self.safe - up) / RAPID + 2.0 * RAPID_OVERHEAD;
            if up < self.safe && low <= high + d2(xy(q), xy(p)) / RAPID {
                b.rapid3(None, None, Some(up));
                b.line3(p[0], p[1], up, UP, self.op.feed);
                if start < up {
                    b.rapid3(None, None, Some(start));
                }
                b.line3(p[0], p[1], p[2], UP, self.op.plunge_feed);
                return;
            }
        }
        b.rapid3(None, None, Some(self.safe));
        b.rapid3(Some(p[0]), Some(p[1]), None);
        b.rapid3(None, None, Some(start));
        b.line3(p[0], p[1], p[2], UP, self.op.plunge_feed);
    }

    fn feed_to(&self, b: &mut Builder, p: [f64; 3]) {
        let feed = match b.p3 {
            Some(q) => descent_feed(q, p, self.op.feed, self.op.plunge_feed, b.ramp_tan),
            None => self.op.feed,
        };
        b.line3(p[0], p[1], p[2], UP, feed);
    }

    /// Straight on the surface to `p`, split where it rises above the straight move.
    fn surface_to(&self, b: &mut Builder, p: [f64; 3], depth: u32) {
        if let (Some(q), true) = (b.p3, depth < 10) {
            if d2(xy(q), xy(p)) > 0.004 {
                let m = [0.5 * (q[0] + p[0]), 0.5 * (q[1] + p[1])];
                let zm = self.z(m[0], m[1]);
                if zm > 0.5 * (q[2] + p[2]) + self.tol {
                    self.surface_to(b, [m[0], m[1], zm], depth + 1);
                    self.surface_to(b, p, depth + 1);
                    return;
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

    /// The way onto a pass (from the pass outwards), or off it.
    fn pass_lead(&self, pass: &Pass, end: bool) -> Vec<[f64; 3]> {
        let n = pass.pts.len();
        if pass.closed {
            // on round it
            if end {
                self.back_lead(pass.pts.iter().cloned())
            } else {
                self.back_lead(pass.pts.iter().rev().cloned())
            }
        } else if end {
            self.lead(pass.pts[n - 1], pass.pts[n - 2])
        } else {
            self.lead(pass.pts[0], pass.pts[1])
        }
    }

    /// In along a lead (given from the pass outwards) to `p`.
    fn enter(&self, b: &mut Builder, lead: &[[f64; 3]], p: [f64; 3], first: &mut bool) {
        let mut way = lead.iter().rev().cloned();
        self.go(b, way.next().unwrap_or(p), *first);
        *first = false;
        for q in way {
            self.feed_to(b, q);
        }
        self.feed_to(b, p);
    }

    fn leave(&self, b: &mut Builder, pass: &Pass) {
        for p in self.pass_lead(pass, true) {
            self.feed_to(b, p);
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
        if i + 1 >= nx || j + 1 >= f.ny || !keep(k) {
            continue;
        }
        let c = [k, k + 1, k + 1 + nx, k + nx];
        let u = c.map(|v| f.z[v] > z);
        if u.iter().all(|&v| v) || u.iter().all(|&v| !v) {
            continue;
        }
        let edges = [2 * k, 2 * (k + 1) + 1, 2 * (k + nx), 2 * k + 1];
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
            let n = if e.is_multiple_of(2) { k + 1 } else { k + nx };
            let (a, c) = if f.z[k] > z { (k, n) } else { (n, k) };
            let (pa, pc) = (f.pos(a), f.pos(c));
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
        let raw: Vec<[f64; 2]> = ids.into_iter().map(&mut point).collect();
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
            let n = [-(b[1] - a[1]) / l, (b[0] - a[0]) / l];
            // how far out the tool rests this much lower
            let out = |drop: f64| -> Option<f64> {
                let gap = |d: f64| cx.z(a[0] + n[0] * d, a[1] + n[1] * d) - (z - drop);
                // (bracketed, then by false position, by halves where a wall makes it slow)
                let (mut lo, mut hi) = ((0.0, drop), (2.5 * drop, gap(2.5 * drop)));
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
fn steep(b: &mut Builder, cx: &Ctx, mask: &[bool], first: &mut bool) -> f64 {
    let f = &cx.f;
    let (id, all) = groups(mask, f.nx, f.ny);
    let (dist, own) = reach_out(f, &id, cx.band + f.h);
    let mut cells_of: Vec<Vec<usize>> = vec![Vec::new(); all.len()];
    for c in 0..f.len() {
        if own[c] != 0 {
            cells_of[own[c] as usize - 1].push(c);
        }
    }
    let mut length = 0.0;
    let mut chains: Vec<Vec<Pass>> = Vec::new();
    for (g, cells) in cells_of.iter().enumerate() {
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
                return length;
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
                            .map(|&q| d2(xy(q), xy(p.pts[0])))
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
        chains.extend(open);
    }
    // nearest chain next, each from its top
    while !chains.is_empty() && !crate::budget::over() {
        let from = b.p3.map_or([f.x0, f.y0], xy);
        let k = (0..chains.len())
            .min_by(|&p, &q| {
                let d = |k: usize| d2(xy(chains[k][0].pts[0]), from);
                d(p).total_cmp(&d(q))
            })
            .expect("not empty");
        let chain = chains.remove(k);
        emit_chain(b, cx, &chain, first);
    }
    length
}

fn emit_chain(b: &mut Builder, cx: &Ctx, chain: &[Pass], first: &mut bool) {
    // the pass just cut (a ring as it was turned to where the link came onto it)
    let mut last: Option<Pass> = None;
    for p in chain {
        let mut p = p.clone();
        // down along the ring onto the next: on round the last one, moving over to it
        let link = match (&last, b.p3) {
            (Some(l), Some(at)) if l.closed && p.closed => ring_link(cx, l, &p, at),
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
                if let (true, Some(q)) = (p.closed, b.p3) {
                    p = turned_to(&p, xy(q));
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

/// A ring begun at its point nearest `q`.
fn turned_to(p: &Pass, q: [f64; 2]) -> Pass {
    let n = p.pts.len() - 1;
    let k = (0..n)
        .min_by(|&a, &c| d2(xy(p.pts[a]), q).total_cmp(&d2(xy(p.pts[c]), q)))
        .unwrap_or(0);
    let mut pts: Vec<[f64; 3]> = p.pts[k..n].to_vec();
    pts.extend_from_slice(&p.pts[..=k]);
    Pass { pts, closed: true }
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
    for w in from.pts.windows(2) {
        s += d3(w[0], w[1]);
        steps.push((s.min(len) / len, w[1]));
        if s >= len {
            break;
        }
    }
    let last = steps.last()?.1;
    let turned = turned_to(to, xy(last));
    let end = turned.pts[0];
    // (the next ring just below, not the far side of something)
    if d2(xy(end), xy(last)) > 6.0 * cx.flat + 2.0 * cx.f.h {
        return None;
    }
    // along the next ring too, back from where it arrives
    let mut back: Vec<(f64, [f64; 3])> = vec![(0.0, end)];
    let mut d = 0.0;
    for w in turned.pts.windows(2).rev() {
        d += d3(w[0], w[1]);
        back.push((d, w[0]));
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
            let l = 2.0 * f.h * ((d.0 * d.0 + d.1 * d.1) as f64).sqrt();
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
        (
            (b % f.nx) as f64 - (a % f.nx) as f64,
            (b / f.nx) as f64 - (a / f.nx) as f64,
        )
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
                for m in around(c, f.nx, f.ny) {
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
        let p = f.pos(c);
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
    let closed = len > 12.0 * f.h && d2(xy(pts[0]), xy(pts[pts.len() - 1])) < 3.0 * f.h;
    if closed {
        pts.push(pts[0]);
    }
    Some(Pass { pts, closed })
}

/// Corners the ball cannot get into: along the bottom of each, the ball resting on both sides.
fn pencil(b: &mut Builder, cx: &Ctx, chains: &[Corner], first: &mut bool) -> f64 {
    let f = &cx.f;
    let mut passes: Vec<Pass> = chains.iter().filter_map(|c| corner_pass(cx, c)).collect();
    let mut length = 0.0;
    while !passes.is_empty() && !crate::budget::over() {
        let from = b.p3.map_or([f.x0, f.y0], xy);
        let (k, rev) = (0..passes.len())
            .flat_map(|k| [(k, false), (k, true)])
            .min_by(|&p, &q| {
                let d = |(k, rev): (usize, bool)| {
                    let p = &passes[k].pts;
                    d2(xy(if rev { p[p.len() - 1] } else { p[0] }), from)
                };
                d(p).total_cmp(&d(q))
            })
            .expect("not empty");
        let mut p = passes.swap_remove(k);
        if rev {
            p.pts.reverse();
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
            let a = b.p3.expect("cutting");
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
                if let crate::Move::Line3 { feed, .. } = m {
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
            cx.feed_to(b, q);
        }
    }
    length
}

/// Shallow regions: rows along each region's long axis, spaced by what each row's tightest point
/// needs, back and forth, linked on the surface.
fn shallow(
    b: &mut Builder,
    cx: &Ctx,
    mask: &[bool],
    near_corner: &[bool],
    step: &dyn Fn(usize, [f64; 2]) -> f64,
    first: &mut bool,
) -> f64 {
    let f = &cx.f;
    let (id, all) = groups(mask, f.nx, f.ny);
    let (dist, own) = reach_out(f, &id, cx.band + f.h);
    let mut length = 0.0;
    let mut left: Vec<usize> = (0..all.len()).collect();
    while !left.is_empty() {
        let from = b.p3.map_or([f.x0, f.y0], xy);
        let k = (0..left.len())
            .min_by(|&p, &q| {
                let d = |k: usize| d2(f.pos(all[left[k]][0]), from);
                d(p).total_cmp(&d(q))
            })
            .expect("not empty");
        let g = left.remove(k);
        let cells = &all[g];
        let u = long_axis(f, cells);
        let w = [-u[1], u[0]];
        // its extent along and across the rows
        let (mut w0, mut w1) = (f64::INFINITY, f64::NEG_INFINITY);
        let (mut t0, mut t1) = (f64::INFINITY, f64::NEG_INFINITY);
        for &c in cells {
            let p = f.pos(c);
            let (t, v) = (p[0] * u[0] + p[1] * u[1], p[0] * w[0] + p[1] * w[1]);
            w0 = w0.min(v);
            w1 = w1.max(v);
            t0 = t0.min(t);
            t1 = t1.max(t);
        }
        // what each stretch across needs: its tightest point
        let bins = ((w1 - w0) / f.h).ceil() as usize + 1;
        let bin = |v: f64| (((v - w0) / f.h).round().max(0.0) as usize).min(bins - 1);
        let mut need = vec![f64::INFINITY; bins];
        for &c in cells {
            if !near_corner[c] {
                let p = f.pos(c);
                let k = bin(p[0] * w[0] + p[1] * w[1]);
                need[k] = need[k].min(step(c, u));
            }
        }
        let tightest = |a: f64, c: f64| {
            need[bin(a)..=bin(c)]
                .iter()
                .cloned()
                .fold(f64::INFINITY, f64::min)
        };
        let mut rows: Vec<f64> = Vec::new();
        let (mut v, to) = (w0 - 0.7 * cx.band, w1 + 0.7 * cx.band);
        while v < to && rows.len() < 100_000 {
            rows.push(v);
            let s = tightest(v, v);
            let s = if s.is_finite() { s } else { cx.flat };
            // (and over the whole stretch to the next)
            v += s.min(tightest(v, v + s));
        }
        rows.push(to);
        // each row's runs inside the region and its overlap
        let within = |p: [f64; 2], reach: f64| {
            let c = f.at(p);
            f.inside(p) && own[c] as usize == g + 1 && (dist[c] as f64) <= reach + 1e-6
        };
        let mut runs: Vec<(usize, Vec<[f64; 2]>)> = Vec::new();
        let (ta, tb) = (t0 - cx.band, t1 + cx.band);
        let m = (((tb - ta) / cx.sample).ceil() as usize).max(1);
        for (k, &v) in rows.iter().enumerate() {
            if crate::budget::over() {
                return length;
            }
            let reach = cx.band * stagger(k);
            let mut run: Vec<[f64; 2]> = Vec::new();
            for i in 0..=m {
                let t = ta + (tb - ta) * i as f64 / m as f64;
                let p = [t * u[0] + v * w[0], t * u[1] + v * w[1]];
                let ok = within(p, reach);
                if ok {
                    run.push(p);
                }
                if (!ok || i == m) && !run.is_empty() {
                    let r = std::mem::take(&mut run);
                    if r.len() >= 2 {
                        runs.push((k, r));
                    }
                }
            }
        }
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
                return length;
            }
            // a run of the next row or two beside this one's end, else the nearest
            let mut link: Option<(f64, usize, bool)> = None;
            let mut any: Option<(f64, usize, bool)> = None;
            for (q, (k, r)) in runs.iter().enumerate() {
                if done[q] {
                    continue;
                }
                for rev in [false, true] {
                    let s = if rev { r[r.len() - 1] } else { r[0] };
                    let from = at.map(|t| t.1).or(b.p3.map(xy)).unwrap_or(s);
                    let d = d2(from, s);
                    if any.is_none_or(|t| d < t.0) {
                        any = Some((d, q, rev));
                    }
                    if let Some((k0, p)) = at {
                        let gap = (rows[*k] - rows[k0]).abs();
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
            let mut r = runs[q].1.clone();
            if rev {
                r.reverse();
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
                length += b.p3.map_or(0.0, |a| d3(a, p));
                cx.surface_to(b, p, 0);
            }
            at = Some((runs[q].0, r[r.len() - 1]));
            last = Some(pass);
        }
        if let Some(l) = &last {
            cx.leave(b, l);
        }
    }
    length
}

/// The direction rows run in a region: along its long axis (X when it has none).
fn long_axis(f: &Field, cells: &[usize]) -> [f64; 2] {
    let n = cells.len().max(1) as f64;
    let (mut mx, mut my) = (0.0, 0.0);
    for &c in cells {
        mx += (c % f.nx) as f64 / n;
        my += (c / f.nx) as f64 / n;
    }
    let (mut xx, mut xy, mut yy) = (0.0, 0.0, 0.0);
    for &c in cells {
        let (x, y) = ((c % f.nx) as f64 - mx, (c / f.nx) as f64 - my);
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
            for n in around(c, f.nx, f.ny) {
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
        let [zx, zy, ..] = f.d[c];
        let l = zx.dhypot(zy);
        if matches!(k, Kind::Shallow | Kind::Transition)
            && l > 0.05
            && f.curvature(c, zx / l, zy / l) > 0.85 / cx.r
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
    let (_, parts) = groups(&mid, f.nx, f.ny);
    for cells in &parts {
        let u = long_axis(f, cells);
        let mut steps: Vec<f64> = cells.iter().map(|&c| cx.row_step(c, u)).collect();
        steps.sort_by(f64::total_cmp);
        let tight = steps[steps.len() / 20];
        let (mut rows, mut levels) = (0.0, 0.0);
        for &c in cells {
            let [zx, zy, ..] = f.d[c];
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
        let (_, parts) = groups(&of, f.nx, f.ny);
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
        Cutter::Flat { .. } => None,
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
    };
    for c in 0..f.len() {
        if c % nx == 0 && crate::budget::over() {
            return Ok(Summary::default());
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
    let mut cx = Ctx {
        dc,
        op,
        r,
        flat,
        up: op.leave_z,
        hollow: at.hollow.sqrt(),
        corner_feed: profile.map_or(1.0, |p| p.corner_feed),
        tip: profile.map_or((0.0, 1.0), |p| {
            (p.tip_slope.to_radians().dtan(), at.tip.sqrt())
        }),
        band: op.overlap.max(0.0) * r,
        tol: (0.1 * target).clamp(0.0002, 0.001),
        // (a straight move along a hollow stands off it little next to the scallop)
        sample: (1.6 * r * target).sqrt().clamp(0.05, 0.5),
        safe,
        top,
        rest,
        f,
    };
    let slope: Vec<f64> = (0..cx.f.len()).map(|c| cx.f.steepest(c)).collect();
    let kind = if ball.is_some() {
        let mut kind = classify(&cx, &slope);
        average_bends(&mut cx.f);
        settle(&cx, &slope, &mut kind);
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
    if let Some(hm) = stock {
        too_thick(b, &cx, &kind, hm, 2.0 * r);
    }
    let mut first = true;
    if op.finish_depth > 0.0 {
        // the same regions, that much higher, a third of the tool's radius apart
        let d = op.finish_depth;
        cx.f.z.iter_mut().for_each(|z| *z += d);
        (cx.up, cx.flat) = (cx.up + d, flat.max(0.33 * r));
        b.comment("--- adaptive finishing: down to the finish depth ---");
        regions(b, &cx, &kind, ball.is_some(), &mut first);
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
    let sum = regions(b, &cx, &kind, ball.is_some(), &mut first);
    b.rapid3(None, None, Some(safe));
    Ok(sum)
}

/// The material over the surface to be finished, along its normal: more than a finish should
/// take (over an area as big as the tool's) is said. (The whole depth is cut in one pass.)
fn too_thick(b: &mut Builder, cx: &Ctx, kind: &[Kind], hm: &crate::sim3::Heightmap3, d: f64) {
    let f = &cx.f;
    let (mut n, mut most) = (0usize, 0.0f64);
    for (c, &k) in kind.iter().enumerate() {
        let [zx, zy, ..] = f.d[c];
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
        let t = (hm.at(touch[0], touch[1]) - touch[2]) / l;
        if t > THICK * d {
            n += 1;
            most = most.max(t);
        }
    }
    if n as f64 * f.h * f.h > d * d {
        b.warnings.push(format!(
            "adaptive finishing: up to {most:.1} mm of material stands on the surface, cut in one pass by a {d:.2} mm tool: add a 3D roughing before it"
        ));
    }
}

/// The regions cut: steep, corners, shallow.
fn regions(b: &mut Builder, cx: &Ctx, kind: &[Kind], ball: bool, first: &mut bool) -> Summary {
    let part = |k: Kind| -> Vec<bool> { kind.iter().map(|&q| q == k).collect() };
    let mut sum = Summary::default();
    if ball {
        sum.levels = steep(b, cx, &part(Kind::Steep), first);
        let (chains, near) = corners(&cx.f);
        sum.corners = pencil(b, cx, &chains, first);
        sum.rows = shallow(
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
