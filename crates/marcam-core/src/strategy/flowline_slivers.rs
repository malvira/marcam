//! The stock a rotary flowline's way in is tested against, finer than the stock map
//! ([`super::flowline_reach`]). The map (the holder and shank check's, 0.3 mm along X by 2
//! degrees) is cut where the tool covers a cell's centre, so stock narrower than a cell between
//! two cuts reads as cut: a sliver between the holes earlier passes' plunges left at their
//! start, or the skin an earlier operation left at the bar's end. A rapid down into it went
//! through it with the ball's side. A rapid the map finds clear is tested again here, on a patch
//! of stock just round it, [`FINE`] mm a cell, made from the stock as it came and the cuts
//! near it (the moves of the operations before and the flowline's own, as it plans them).

use super::flowline_reach::Before;
use crate::det::Det;
use crate::dropcutter::Cutter;
use crate::sim::{RadialMap, Segment, RAPID_DEPTH};
use std::collections::HashMap;
use std::f64::consts::TAU;

/// The patch's cells, along X and round the axis at the bar's radius (mm).
const FINE: f64 = 0.05;
/// The tool's positions along a cut are at most this far apart on the patch (mm): between two,
/// a ball 1 mm across leaves a ridge of 0.003 mm.
const STEP: f64 = 0.1;
/// The cuts are listed by X, in bins this wide (mm).
const BIN: f64 = 0.5;

/// A tool position: its tip, machine X, Y, Z, and A (degrees).
type At = ([f64; 3], f64);

/// The cuts, and the stock they were made in.
pub(super) struct Slivers<'a> {
    /// The stock before the cuts.
    start: &'a RadialMap,
    /// The bar's ends along X.
    ends: (f64, f64),
    /// The moves before (none: `start` is the stock as they left it).
    before: Option<&'a Before>,
    /// The flowline's own cuts, in order.
    mine: Vec<(Segment, Cutter)>,
    /// The cuts by X bin: the moves before first (by index), then the flowline's.
    bins: Option<HashMap<i64, Vec<u32>>>,
}

/// The patch: rows along X, columns round the axis, a radius each.
struct Patch {
    x0: f64,
    nx: usize,
    p0: f64,
    dp: f64,
    np: usize,
    r: Vec<f32>,
    /// What a rapid tested on it may leave of each cell (+inf: anything).
    need: Vec<f32>,
    /// Cells still above what they need.
    over: usize,
}

impl Patch {
    fn x(&self, i: usize) -> f64 {
        self.x0 + (i as f64 + 0.5) * FINE
    }
    fn phi(&self, j: usize) -> f64 {
        self.p0 + (j as f64 + 0.5) * self.dp
    }
}

impl<'a> Slivers<'a> {
    /// The cuts made from `start` (the stock as `before` has it, or the stock as it is), the bar
    /// from `ends.0` to `ends.1` along X.
    pub(super) fn new(
        start: &'a RadialMap,
        ends: (f64, f64),
        before: Option<&'a Before>,
    ) -> Slivers<'a> {
        Slivers {
            start: before.map_or(start, |b| &b.stock),
            ends: (ends.0.min(ends.1), ends.0.max(ends.1)),
            before,
            mine: Vec::new(),
            bins: None,
        }
    }

    fn prior(&self) -> usize {
        self.before.map_or(0, |b| b.segs.len())
    }

    fn cut_of(&self, k: usize) -> Option<(&Segment, &Cutter)> {
        let n = self.prior();
        if k < n {
            let b = self.before?;
            b.cutters[k].as_ref().map(|c| (&b.segs[k], c))
        } else {
            self.mine.get(k - n).map(|(s, c)| (s, c))
        }
    }

    fn bin(x: f64) -> i64 {
        (x / BIN).floor() as i64
    }

    fn file(bins: &mut HashMap<i64, Vec<u32>>, k: usize, seg: &Segment, c: &Cutter) {
        let Some((x0, x1)) = x_span(seg) else {
            return;
        };
        let r = c.radius();
        for b in Self::bin(x0 - r)..=Self::bin(x1 + r) {
            bins.entry(b).or_default().push(k as u32);
        }
    }

    /// A cut of the flowline's, after the others.
    pub(super) fn cut(&mut self, seg: &Segment, c: &Cutter) {
        let k = self.prior() + self.mine.len();
        self.mine.push((*seg, *c));
        if let Some(bins) = self.bins.as_mut() {
            Self::file(bins, k, seg, c);
        }
    }

    /// The bins, made the first time they are needed.
    fn bins(&mut self) -> &HashMap<i64, Vec<u32>> {
        if self.bins.is_none() {
            let mut bins: HashMap<i64, Vec<u32>> = HashMap::new();
            if let Some(b) = self.before {
                for (k, (s, c)) in b.segs.iter().zip(&b.cutters).enumerate() {
                    if let Some(c) = c {
                        Self::file(&mut bins, k, s, c);
                    }
                }
            }
            let n = self.prior();
            for (k, (s, c)) in self.mine.iter().enumerate() {
                Self::file(&mut bins, n + k, s, c);
            }
            self.bins = Some(bins);
        }
        self.bins.as_ref().expect("made")
    }

    /// The stock as it came at X `x`, part angle `phi`: the start map's cell there (the bar's
    /// first or last row within the bar where `x` is between it and the end face: the stock up
    /// to the face is there), none past the bar's ends.
    fn start_at(&self, x: f64, phi: f64) -> f32 {
        let (lo, hi) = self.ends;
        if x < lo || x > hi {
            return 0.0;
        }
        let g = self.start.grid;
        let first = ((lo - g.x0) / g.dx - 0.5).ceil().max(0.0) as i64;
        let last = (((hi - g.x0) / g.dx - 0.5).floor() as i64).min(g.nx as i64 - 1);
        if last < first {
            return 0.0;
        }
        let i = (((x - g.x0) / g.dx).floor() as i64).clamp(first, last) as usize;
        let j = ((phi.rem_euclid(TAU) / TAU * g.na as f64).floor() as usize).min(g.na - 1);
        self.start.r[i * g.na + j]
    }

    /// Whether the rapid `seg` with the ball `fat` goes more than a trace
    /// ([`RAPID_DEPTH`]) into the stock the cuts left: None if not, else the highest the stock
    /// it goes into stands (machine Z, the part at the rapid's last A).
    pub(super) fn hit(&mut self, seg: &Segment, fat: &Cutter) -> Option<f64> {
        let at = rapid_positions(seg);
        let mut p = self.patch(&at, fat)?;
        // (the lowest the rapid goes on each cell's ray: what it needs of the stock there)
        let mut over = 0;
        for i in 0..p.nx {
            let x = p.x(i);
            for j in 0..p.np {
                let k = i * p.np + j;
                let cur = p.r[k] as f64;
                let low = at
                    .iter()
                    .filter_map(|&(t, a)| lowest_in(fat, t, a, x, p.phi(j), cur))
                    .fold(f64::INFINITY, f64::min);
                if low < cur - RAPID_DEPTH {
                    p.need[k] = (low + RAPID_DEPTH) as f32;
                    over += 1;
                }
            }
        }
        p.over = over;
        if over == 0 {
            return None;
        }
        // (the cuts near it, in order, until none of those cells is above what it needs)
        let (xa, xb) = (p.x0, p.x0 + p.nx as f64 * FINE);
        let mut ks: Vec<u32> = Vec::new();
        {
            let bins = self.bins();
            for b in Self::bin(xa)..=Self::bin(xb) {
                if let Some(v) = bins.get(&b) {
                    ks.extend_from_slice(v);
                }
            }
        }
        ks.sort_unstable();
        ks.dedup();
        for k in ks {
            let Some((s, c)) = self.cut_of(k as usize) else {
                continue;
            };
            cut_patch(&mut p, s, c);
            if p.over == 0 {
                return None;
            }
        }
        // (what is left: the highest of it, as machine Z at the rapid's end)
        let a = at.last().map_or(0.0, |&(_, a)| a).to_radians();
        let mut top = f64::NEG_INFINITY;
        for i in 0..p.nx {
            for j in 0..p.np {
                let k = i * p.np + j;
                if p.r[k] > p.need[k] {
                    let (s, _) = (p.phi(j) + a).dsin_cos();
                    top = top.max(p.r[k] as f64 * s);
                }
            }
        }
        Some(top)
    }

    /// The patch round the tool at positions `at` (`c`: its cutter), the stock as it came on it;
    /// None if the tool is nowhere near the stock.
    fn patch(&self, at: &[At], c: &Cutter) -> Option<Patch> {
        let rad = c.radius();
        let (lo, hi) = self.ends;
        let xa = at.iter().map(|p| p.0[0]).fold(f64::INFINITY, f64::min) - rad;
        let xb = at.iter().map(|p| p.0[0]).fold(f64::NEG_INFINITY, f64::max) + rad;
        let (xa, xb) = (xa.max(lo - FINE), xb.min(hi + FINE));
        if xb <= xa {
            return None;
        }
        let top = self.start.top.max(1.0);
        let dp0 = FINE / top;
        let full = (TAU / dp0).ceil() as usize;
        // (the angles round the axis it reaches, from the first position's)
        let mut span: Option<(f64, f64)> = None;
        let mut round = false;
        for &(t, a) in at {
            let Some((p, q)) = arc_of(t, a, rad) else {
                round = true;
                break;
            };
            let (p, q) = match span {
                None => (p, q),
                Some((s0, _)) => {
                    // (the same turn as the first)
                    let d = ((p - s0 + TAU / 2.0).rem_euclid(TAU)) - TAU / 2.0 + s0 - p;
                    (p + d, q + d)
                }
            };
            span = Some(span.map_or((p, q), |(s0, s1)| (s0.min(p), s1.max(q))));
        }
        let (p0, np, dp) = match span {
            Some((s0, s1)) if !round && s1 - s0 < TAU - 4.0 * dp0 => {
                let np = ((s1 - s0) / dp0).ceil() as usize + 2;
                (s0 - dp0, np, dp0)
            }
            _ => (0.0, full, TAU / full as f64),
        };
        let nx = ((xb - xa) / FINE).ceil() as usize;
        let mut p = Patch {
            x0: xa,
            nx,
            p0,
            dp,
            np,
            r: vec![0.0; nx * np],
            need: vec![f32::INFINITY; nx * np],
            over: 0,
        };
        for i in 0..nx {
            let x = p.x(i);
            for j in 0..np {
                p.r[i * np + j] = self.start_at(x, p.phi(j));
            }
        }
        Some(p)
    }
}

/// A segment's X span (its tip's), if it cuts.
fn x_span(seg: &Segment) -> Option<(f64, f64)> {
    let from = seg.from?;
    Some((from[0].min(seg.to[0]), from[0].max(seg.to[0])))
}

/// The tool's positions along a cut, at most [`STEP`] apart: the tip in machine X, Y, Z and A,
/// as the simulation has them (a rotary move's tool over the axis at its radius; a 3-axis one's
/// where it is, A held or turning with a pose).
fn positions(seg: &Segment, step: f64) -> Vec<At> {
    let Some(from) = seg.from else {
        return Vec::new();
    };
    let to = seg.to;
    let (p, q, a0, a1) = match seg.index_a {
        Some(a) => (from, to, seg.a_from.unwrap_or(a), a),
        None => ([from[0], 0.0, from[1]], [to[0], 0.0, to[1]], from[2], to[2]),
    };
    let rad = 0.5 * (p[1].dhypot(p[2]) + q[1].dhypot(q[2]));
    let len = ((q[0] - p[0]).powi(2) + (q[1] - p[1]).powi(2) + (q[2] - p[2]).powi(2))
        .sqrt()
        .max(rad * (a1 - a0).to_radians().abs());
    let n = ((len / step).ceil() as usize).max(1);
    (0..=n)
        .map(|k| {
            let t = k as f64 / n as f64;
            (
                [0, 1, 2].map(|i| p[i] + (q[i] - p[i]) * t),
                a0 + (a1 - a0) * t,
            )
        })
        .collect()
}

/// A rapid's positions: its end alone where it goes straight down or up (the tool, open
/// upward, sweeps no more than it stands in at its lower end), else every [`STEP`].
fn rapid_positions(seg: &Segment) -> Vec<At> {
    let at = positions(seg, STEP);
    if at.len() < 2 {
        return at;
    }
    let ((p, a), (q, b)) = (at[0], at[at.len() - 1]);
    if (p[0] - q[0]).abs() < 1e-9 && (p[1] - q[1]).abs() < 1e-9 && (a - b).abs() < 1e-9 {
        return vec![if q[2] < p[2] { (q, b) } else { (p, a) }];
    }
    at
}

/// The part angles (radians, from, to) where the tool at tip `t`, A `a` (degrees), `rad` its
/// radius, can meet a ray from the axis: between the lower corners of its strip as seen from
/// the axis (`sim`'s bound); None: any.
fn arc_of(t: [f64; 3], a: f64, rad: f64) -> Option<(f64, f64)> {
    if t[2] <= 0.0 {
        return None;
    }
    let a = a.to_radians();
    let t0 = t[2].datan2(t[1] + rad);
    let t1 = t[2].datan2(t[1] - rad);
    Some((t0 - a, t1 - a))
}

/// Whether the point at radius `rho` on the ray at X `x`, machine angle (`c`, `s` its cosine
/// and sine), is inside the tool `cut` at tip `t`.
fn inside(cut: &Cutter, t: [f64; 3], x: f64, (c, s): (f64, f64), rho: f64) -> bool {
    let lim = cut.radius() * (1.0 - 1e-9);
    let u = x - t[0];
    let d = (u * u + (rho * c - t[1]).powi(2)).sqrt();
    d < lim && rho * s >= t[2] + cut.height(d)
}

/// The lowest radius on the ray at X `x`, part angle `phi`, inside the tool `cut` at tip `t`
/// and A `a` (degrees), below `cur`; None if it is not below it. The tool, open upward, meets
/// the ray in one stretch: found by its highest point (the tool's bottom less the ray's height
/// is concave along it), then its lower end.
fn lowest_in(cut: &Cutter, t: [f64; 3], a: f64, x: f64, phi: f64, cur: f64) -> Option<f64> {
    let lim = cut.radius() * (1.0 - 1e-9);
    let u = x - t[0];
    let w2 = lim * lim - u * u;
    if w2 <= 0.0 {
        return None;
    }
    let w = w2.sqrt();
    let (s, c) = (phi + a.to_radians()).dsin_cos();
    let cs = (c, s);
    // (the stretch of the ray within the tool's radius of its axis)
    let (mut ra, mut rb) = if c.abs() < 1e-12 {
        if t[1].abs() >= w {
            return None;
        }
        (0.0, cur)
    } else {
        let (p, q) = ((t[1] - w) / c, (t[1] + w) / c);
        (p.min(q), p.max(q))
    };
    ra = ra.max(0.0);
    rb = rb.min(cur);
    if rb <= ra {
        return None;
    }
    let f = |rho: f64| {
        let d = (u * u + (rho * c - t[1]).powi(2)).sqrt();
        rho * s - t[2] - cut.height(d.min(lim))
    };
    // (its highest point below `cur`)
    let top = if f(rb) >= 0.0 && inside(cut, t, x, cs, rb) {
        rb
    } else {
        let (mut lo, mut hi) = (ra, rb);
        for _ in 0..48 {
            let m1 = lo + (hi - lo) / 3.0;
            let m2 = hi - (hi - lo) / 3.0;
            if f(m1) < f(m2) {
                lo = m1;
            } else {
                hi = m2;
            }
        }
        let m = 0.5 * (lo + hi);
        if f(m) < 0.0 || !inside(cut, t, x, cs, m) {
            return None;
        }
        m
    };
    if inside(cut, t, x, cs, ra) {
        return Some(ra);
    }
    let (mut lo, mut hi) = (ra, top);
    while hi - lo > 1e-5 {
        let mid = 0.5 * (lo + hi);
        if inside(cut, t, x, cs, mid) {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    Some(hi)
}

/// The cut `seg` (cutter `c`) made in the patch, in the cells still above what they need, as
/// the simulation makes it (a cell's radius inside the tool goes down to where its ray enters
/// it).
fn cut_patch(p: &mut Patch, seg: &Segment, c: &Cutter) {
    let rad = c.radius();
    let lim = rad * (1.0 - 1e-9);
    let (xa, xb) = (p.x0, p.x0 + p.nx as f64 * FINE);
    let (pa, pb) = (p.p0, p.p0 + p.np as f64 * p.dp);
    let whole = p.np as f64 * p.dp >= TAU - 1e-9;
    for (t, a) in positions(seg, STEP) {
        if t[0] + rad <= xa || t[0] - rad >= xb {
            continue;
        }
        // (the columns it reaches)
        let (j0, j1) = match arc_of(t, a, rad) {
            Some((q0, q1)) if !whole => {
                // (the turn of the arc nearest the patch)
                let mid = 0.5 * (pa + pb);
                let d = ((0.5 * (q0 + q1) - mid + TAU / 2.0).rem_euclid(TAU)) - TAU / 2.0 + mid
                    - 0.5 * (q0 + q1);
                let (q0, q1) = (q0 + d, q1 + d);
                if q1 <= pa || q0 >= pb {
                    continue;
                }
                (
                    (((q0 - pa) / p.dp).floor().max(0.0) as usize).min(p.np),
                    ((((q1 - pa) / p.dp).ceil() + 1.0).max(0.0) as usize).min(p.np),
                )
            }
            _ => (0, p.np),
        };
        let i0 = (((t[0] - rad - xa) / FINE).floor().max(0.0) as usize).min(p.nx);
        let i1 = ((((t[0] + rad - xa) / FINE).ceil() + 1.0).max(0.0) as usize).min(p.nx);
        let ar = a.to_radians();
        for i in i0..i1 {
            let x = p.x(i);
            if (x - t[0]).abs() >= lim {
                continue;
            }
            for j in j0..j1 {
                let k = i * p.np + j;
                let cur = p.r[k];
                if cur <= p.need[k] {
                    continue;
                }
                let (s, cc) = (p.phi(j) + ar).dsin_cos();
                let cs = (cc, s);
                let cur = cur as f64;
                if !inside(c, t, x, cs, cur) {
                    continue;
                }
                let rho = if inside(c, t, x, cs, 0.0) {
                    0.0
                } else {
                    let (mut lo, mut hi) = (0.0, cur);
                    while hi - lo > 1e-5 {
                        let mid = 0.5 * (lo + hi);
                        if inside(c, t, x, cs, mid) {
                            hi = mid;
                        } else {
                            lo = mid;
                        }
                    }
                    hi
                };
                p.r[k] = rho as f32;
                if p.r[k] <= p.need[k] {
                    p.over -= 1;
                }
            }
        }
    }
}
