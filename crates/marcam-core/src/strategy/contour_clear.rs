//! The stock beside a 2D contour cleared with it (Mar, 2026-12-30: "cut out a box in stock but to
//! clear the rest on the perimeter not just follow the contour"): `clear_width` out from the
//! outline on the side the tool runs, or with `clear_rest` out to the stock's edges (a hole: its
//! whole inside). At each level the passes come before the contour's own, from the outside in: the
//! contour is the last cut on the wall.
//!
//! The passes are the offsets of what the tool keeps off (a pocket's loops,
//! [`offset_loops`]): the outline, the other outlines picked, the part wherever it stands above the
//! level (found as an outline operation finds it: [`level_loops`]) and the vise's jaws below their
//! top; cut only where stock is left ([`rest_runs_of`], so from the air at the stock's edge). Round
//! the rest of the part a last pass goes along it too.

use std::rc::Rc;

use super::outline::{level_loops, Grid, NO_PART};
use super::three_axis::{
    disk_max, enter, leave, leave_xy, offset_loops, ramp_along, rest_runs_of, DropCutter3,
    InProcess, IN_PROCESS_TOL, JAW_CLEAR, JAW_SIDE, MAX_LOOP_SPACING, POCKET_LOOP_TOL,
};
use crate::det::Det;
use crate::dropcutter::Cutter;
use crate::engrave::{Nearest, Region};
use crate::job::{Contour, StockBox};
use crate::offset::{simplify, DistanceField};
use crate::sim3::Heightmap3;
use crate::toolpath::{Builder, Move};

const UP: [f64; 3] = [0.0, 0.0, 1.0];
/// At most about this many grid points (a larger area: a coarser grid).
const MAX_POINTS: f64 = 1_000_000.0;
/// The part this near the outline picked (mm) is the outline's own wall.
const OWN_WALL: f64 = 0.1;
/// Kept off the rest of the part, more than the smoothing (mm).
const OFF_PART: f64 = 0.02;

/// One outline of the operation.
#[derive(Clone)]
pub struct Profile {
    pub path: Vec<[f64; 2]>,
    /// The tool runs inside it.
    pub inside: bool,
    /// Where its wall starts.
    pub top: f64,
}

/// What a clearing contour keeps between its outlines and levels.
#[derive(Clone)]
pub struct Clearing {
    cutter: Cutter,
    stock: StockBox,
    profiles: Vec<Profile>,
    /// The part, for the tool wider by the walls' stock to leave.
    part: Option<Rc<DropCutter3>>,
    /// The jaws' top (and the clearance over it), and the axis they clamp along.
    jaws: Option<(f64, usize)>,
    /// How far the tool keeps off the rest of the part.
    off_part: f64,
    /// The grid, its values where the tool rests on the part.
    g: Grid,
    /// Each outline's distance over the grid (inside positive).
    dist: Vec<Option<Rc<Vec<f64>>>>,
    /// The part's loops at the last level looked at, their distance (outside positive), and a
    /// number that changes with them.
    walls: Option<Walls>,
    walls_made: u64,
    kept: Vec<(PassKey, Rc<Passes>)>,
    /// The stock as cut so far, and per cell its highest within a cell less than the tool's
    /// radius: what a pass there is sure to cut.
    left: InProcess,
    sure: Vec<f64>,
}

#[derive(Clone)]
struct Walls {
    loops: Vec<Vec<[f64; 2]>>,
    d: Rc<Vec<f64>>,
    id: u64,
}

/// What a level's passes come from: the same, the same passes.
#[derive(PartialEq, Clone)]
struct PassKey {
    own: usize,
    others: Vec<usize>,
    jaws: bool,
    walls: Option<u64>,
    keep: u64,
    wide: u64,
}

struct Passes {
    /// The tool's distance from what it keeps off, over the grid.
    d: Vec<f64>,
    /// Each pass (closed: its last point its first) with its distance, the farthest first.
    passes: Vec<(f64, Vec<[f64; 2]>)>,
}

/// A contour's clearing, level by level ([`Clearing::start`]).
pub struct Levels<'a> {
    c: &'a mut Clearing,
    op: &'a Contour,
    own: usize,
    /// The tool's distance from the outline at the contour's outermost pass.
    keep: f64,
    /// How far out from there the outermost pass is.
    wide: f64,
    step: f64,
    floor: f64,
    /// Where the tool stood at the level above, to the last digit (the smoothing leaves these
    /// points as they are): the next level is gone down to from there.
    stood: Vec<[f64; 2]>,
}

/// The stock's cells for a tool of radius `r` (mm): an eighth of the tool, as the other operations'
/// in-process stock, coarser on a block so large that looking at it would take the operation's
/// whole budget.
pub fn stock_cell(stock: &StockBox, r: f64) -> f64 {
    const WORK: f64 = 5e7;
    let area = (stock.max[0] - stock.min[0]) * (stock.max[1] - stock.min[1]);
    let least = (4.0 * area * r * r / WORK).max(0.0).sqrt().sqrt();
    (r / 4.0).clamp(0.05, 0.25).max(least)
}

/// Said when there is no side to clear.
pub(super) fn no_side(b: &mut Builder) {
    warn(b, "contour: Clear width and Clear the rest are for a closed outline cut outside or inside (on it, or an open path, no side is the waste): left out".into());
}

fn warn(b: &mut Builder, w: String) {
    if !b.warnings.contains(&w) {
        b.warnings.push(w);
    }
}

/// The stock with nothing `m` mm round it (a pass beside the block is in the air: looked up in
/// the block's own cells it would be at its edge).
fn beside(hm: &Heightmap3, m: f64) -> Heightmap3 {
    let k = (m / hm.cell).ceil() as usize;
    let (nx, ny) = (hm.nx + 2 * k, hm.ny + 2 * k);
    let mut z = vec![f64::NEG_INFINITY; nx * ny];
    for (j, row) in hm.z.chunks(hm.nx).enumerate() {
        let at = (j + k) * nx + k;
        z[at..at + hm.nx].copy_from_slice(row);
    }
    Heightmap3 {
        x0: hm.x0 - hm.cell * k as f64,
        y0: hm.y0 - hm.cell * k as f64,
        nx,
        ny,
        z,
        op: vec![0; nx * ny],
        ..hm.clone()
    }
}

/// Whether `p` is in the closed polygon (even-odd).
fn within(p: [f64; 2], poly: &[[f64; 2]]) -> bool {
    let n = poly.len();
    (0..n).fold(false, |c, i| {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        c != ((a[1] > p[1]) != (b[1] > p[1])
            && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0])
    })
}

fn far(a: [f64; 2], b: [f64; 2]) -> f64 {
    (b[0] - a[0]).dhypot(b[1] - a[1])
}

fn mix(a: [f64; 2], b: [f64; 2], t: f64) -> [f64; 2] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}

/// The nearest point of a polyline: (distance, its segment, the point).
fn nearest(p: [f64; 2], l: &[[f64; 2]]) -> (f64, usize, [f64; 2]) {
    let mut best = (f64::INFINITY, 0, l[0]);
    for (i, w) in l.windows(2).enumerate() {
        let (u, v) = ([w[1][0] - w[0][0], w[1][1] - w[0][1]], w[0]);
        let l2 = u[0] * u[0] + u[1] * u[1];
        let t = if l2 > 0.0 {
            (((p[0] - v[0]) * u[0] + (p[1] - v[1]) * u[1]) / l2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let q = mix(w[0], w[1], t);
        let d = far(p, q);
        if d < best.0 {
            best = (d, i, q);
        }
    }
    best
}

/// The stretches of a polyline where `ok` holds (sampled `h` apart); a closed one that holds all
/// round comes back as it is.
fn clip(l: &[[f64; 2]], h: f64, ok: &dyn Fn([f64; 2]) -> bool) -> Vec<Vec<[f64; 2]>> {
    let mut s: Vec<([f64; 2], bool, bool)> = vec![(l[0], true, ok(l[0]))];
    for w in l.windows(2) {
        let n = ((far(w[0], w[1]) / h).ceil() as usize).max(1);
        for k in 1..=n {
            let p = if k == n {
                w[1]
            } else {
                mix(w[0], w[1], k as f64 / n as f64)
            };
            s.push((p, k == n, ok(p)));
        }
    }
    if s.iter().all(|q| q.2) {
        return vec![l.to_vec()];
    }
    if l.first() == l.last() {
        s.pop();
        if let Some(k) = s.iter().position(|q| !q.2) {
            s.rotate_left(k);
        }
    }
    let mut out = Vec::new();
    for run in s.split(|q| !q.2) {
        if run.len() < 2 {
            continue;
        }
        let e = run.len() - 1;
        out.push(
            run.iter()
                .enumerate()
                .filter(|(i, q)| *i == 0 || *i == e || q.1)
                .map(|(_, q)| q.0)
                .collect(),
        );
    }
    out
}

impl Clearing {
    /// For the operation `op` (its several outlines in `profiles`), the stock as the operations
    /// before left it in `hm`. `part`: the part's drop-cutter for the tool wider by the walls'
    /// stock to leave (none: only the outlines are kept off); `jaw_top` the vise's jaws and the
    /// axis they clamp along.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        op: &Contour,
        cutter: Cutter,
        stock: &StockBox,
        profiles: Vec<Profile>,
        part: Option<Rc<DropCutter3>>,
        jaw_top: Option<(f64, usize)>,
        hm: Heightmap3,
        smoothing: f64,
    ) -> Clearing {
        let r = cutter.radius();
        let mut h = (0.1 * r).clamp(0.05, 0.2);
        // the outlines' boxes, as far out as the passes go
        let out = r + op.boundary_offset.abs() + op.leave_xy.abs() + 1.0;
        let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        for p in &profiles {
            let m = match (p.inside, op.clear_rest) {
                (true, _) => op.boundary_offset.abs() + 1.0,
                (false, true) => f64::INFINITY,
                (false, false) => out + op.clear_width,
            };
            for q in &p.path {
                for k in 0..2 {
                    lo[k] = lo[k].min(q[k] - m);
                    hi[k] = hi[k].max(q[k] + m);
                }
            }
        }
        // (no farther than the tool can be and still reach the stock)
        let at = |k: usize, m: f64| {
            let (a, b) = (stock.min[k] - m, stock.max[k] + m);
            let a1 = lo[k].clamp(a, b);
            (a1, hi[k].clamp(a1, b))
        };
        let size = |m: f64| {
            let (x, y) = (at(0, m), at(1, m));
            (x.1 - x.0) * (y.1 - y.0)
        };
        h = h.max((size(r + 1.0) / MAX_POINTS).sqrt());
        let m = r + 2.0 * hm.cell + 5.0 * h;
        let ((x0, x1), (y0, y1)) = (at(0, m), at(1, m));
        let nx = (((x1 - x0) / h).ceil() as usize + 1).max(3);
        let ny = (((y1 - y0) / h).ceil() as usize + 1).max(3);
        let mut g = Grid {
            x0,
            y0,
            h,
            nx,
            ny,
            v: Vec::new(),
        };
        if let Some(dc) = part.as_deref() {
            // (asked ahead on every core, row by row; none at the grid's border, so that every
            // loop of the part closes on it)
            let rows: Vec<usize> = (1..ny - 1).collect();
            let ahead = crate::prefetch::ahead(&rows, |&j| {
                for i in 1..nx - 1 {
                    let _ = dc.z_at(x0 + h * i as f64, y0 + h * j as f64, NO_PART);
                }
            });
            g.v = crate::prefetch::using(ahead, || {
                let mut v = vec![NO_PART; nx * ny];
                for j in 1..ny - 1 {
                    if crate::budget::over() {
                        break;
                    }
                    for i in 1..nx - 1 {
                        v[j * nx + i] = dc.z_at(x0 + h * i as f64, y0 + h * j as f64, NO_PART);
                    }
                }
                v
            });
        }
        let mut c = Clearing {
            cutter,
            stock: *stock,
            dist: vec![None; profiles.len()],
            profiles,
            part,
            jaws: jaw_top.map(|(z, a)| (z + JAW_CLEAR, a)),
            off_part: OFF_PART + smoothing,
            g,
            walls: None,
            walls_made: 0,
            kept: Vec::new(),
            left: InProcess::new(beside(&hm, 2.0 * r + 1.0), r),
            sure: Vec::new(),
        };
        c.look();
        c
    }

    /// The stock left looked at again.
    fn look(&mut self) {
        let (r, hm) = (self.cutter.radius(), &self.left.hm);
        let over = |by: f64| disk_max(&hm.z, hm.nx, hm.ny, hm.cell, by);
        self.sure = over((r - hm.cell).max(0.5 * r));
        self.left.reach.top = over(r + 1.5 * hm.cell);
    }

    /// The stock cut by `moves` (this operation's since the last time), before its next outline.
    pub fn cut(&mut self, moves: &[Move]) {
        let step = self.left.hm.cell;
        let mut segs = crate::sim3::segments_of3(moves, 0);
        for s in &mut segs {
            s.tool = Some(0);
        }
        let hm = &self.left.hm;
        let work = crate::sim3::work_estimate3(
            hm.cell,
            hm.bottom,
            hm.top,
            &segs,
            &|_| Some(self.cutter),
            step,
        );
        if !crate::budget::spend(work as u64) {
            return;
        }
        for s in &segs {
            crate::sim3::apply_segment3(&mut self.left.hm, s, Some(&self.cutter), step);
        }
        self.look();
    }

    /// Outline `k`'s distance over the grid (inside positive).
    fn outline_dist(&mut self, k: usize) -> Rc<Vec<f64>> {
        if let Some(d) = &self.dist[k] {
            return d.clone();
        }
        let d = Rc::new(self.distance(&[self.profiles[k].path.clone()]));
        self.dist[k] = Some(d.clone());
        d
    }

    /// The distance from closed outlines (even-odd, inside positive) over the grid.
    fn distance(&self, paths: &[Vec<[f64; 2]>]) -> Vec<f64> {
        let g = &self.g;
        let region = Region::new(paths, f64::INFINITY);
        let cell = (20.0 * g.h).max(0.25);
        let end = [
            g.x0 + g.h * g.nx as f64 + cell,
            g.y0 + g.h * g.ny as f64 + cell,
        ];
        crate::budget::spend((g.nx * g.ny) as u64);
        let index = Nearest::new(&region, [g.x0 - cell, g.y0 - cell], end, cell);
        let mut d = Vec::with_capacity(g.nx * g.ny);
        for j in 0..g.ny {
            let y = g.y0 + g.h * j as f64;
            let spans = region.spans(y);
            for i in 0..g.nx {
                let x = g.x0 + g.h * i as f64;
                let v = index.distance([x, y]);
                let inside = spans.iter().any(|&(a, b)| x >= a && x < b);
                d.push(if inside { v } else { -v });
            }
        }
        d
    }

    /// A value over the grid at `p` (between its points; past them, the nearest's).
    fn value(&self, d: &[f64], p: [f64; 2]) -> f64 {
        let g = &self.g;
        let u = ((p[0] - g.x0) / g.h).clamp(0.0, (g.nx - 1) as f64);
        let v = ((p[1] - g.y0) / g.h).clamp(0.0, (g.ny - 1) as f64);
        let (i, j) = ((u as usize).min(g.nx - 2), (v as usize).min(g.ny - 2));
        let (s, t) = (u - i as f64, v - j as f64);
        let at = |i: usize, j: usize| d[j * g.nx + i];
        (at(i, j) * (1.0 - s) + at(i + 1, j) * s) * (1.0 - t)
            + (at(i, j + 1) * (1.0 - s) + at(i + 1, j + 1) * s) * t
    }

    /// The clearing of the contour `op` (one outline), `extra` further out than its innermost
    /// pass, down to `floor`; None when there is nothing to clear (said where that is odd).
    pub(super) fn start<'a>(
        &'a mut self,
        b: &mut Builder,
        op: &'a Contour,
        extra: f64,
        floor: f64,
    ) -> Option<Levels<'a>> {
        let inside = match op.side.as_str() {
            "outside" => false,
            "inside" => true,
            _ => {
                no_side(b);
                return None;
            }
        };
        let own = self
            .profiles
            .iter()
            .position(|p| p.inside == inside && p.path == op.path)?;
        let d = 2.0 * self.cutter.radius();
        let step = op
            .xy_stepover
            .unwrap_or(0.4 * d)
            .clamp(0.02 * d, MAX_LOOP_SPACING * d);
        let (wide, step) = if op.clear_rest {
            (f64::INFINITY, step)
        } else {
            let wide = op.clear_width - d - leave_xy() - extra;
            if wide <= 1e-6 {
                warn(b, format!(
                    "contour: a Clear width of {} mm is no more than the contour's own cut with the {d} mm tool: nothing more to clear",
                    op.clear_width
                ));
                return None;
            }
            (wide, wide / (wide / step - 1e-9).ceil().max(1.0))
        };
        let keep = self.keep(inside, op) + extra;
        Some(Levels {
            c: self,
            op,
            own,
            keep,
            wide,
            step,
            floor,
            stood: Vec::new(),
        })
    }

    /// How far the tool's centre keeps from an outline's wall.
    fn keep(&self, inside: bool, op: &Contour) -> f64 {
        let past = if inside {
            -op.boundary_offset
        } else {
            op.boundary_offset
        };
        self.cutter.radius() + past + leave_xy()
    }
}

impl Levels<'_> {
    /// Clear the level at `z`; false when nothing was cut there.
    pub(super) fn level(&mut self, b: &mut Builder, safe: f64, z: f64) -> bool {
        if z < self.floor - 1e-9 || crate::budget::over() {
            return false;
        }
        let made = self.passes(b, z);
        if crate::budget::over() {
            return false;
        }
        let r = self.c.cutter.radius();
        let mut down = false;
        let mut stood = Vec::new();
        let mut k = 0;
        while k < made.passes.len() {
            // the passes at one distance: what of them cuts, nearest first
            let at = made.passes[k].0;
            let mut runs: Vec<Vec<[f64; 2]>> = Vec::new();
            while k < made.passes.len() && (made.passes[k].0 - at).abs() < 1e-9 {
                let p = &made.passes[k].1;
                k += 1;
                match rest_runs_of(&self.c.left, p, z) {
                    None => runs.push(p.clone()),
                    Some(r) => runs.extend(r.runs),
                }
            }
            runs.retain(|p| self.cuts(p, z));
            while !runs.is_empty() {
                if crate::budget::over() {
                    break;
                }
                let here = b.p3.map(|p| [p[0], p[1]]);
                let to = |p: &[[f64; 2]]| match here {
                    None => 0.0,
                    Some(h) if p[0] == p[p.len() - 1] => nearest(h, p).0,
                    Some(h) => far(h, p[0]),
                };
                let n = (0..runs.len())
                    .min_by(|&i, &j| to(&runs[i]).total_cmp(&to(&runs[j])))
                    .expect("not empty");
                let run = runs.swap_remove(n);
                // across at this depth where that is short and off everything kept off (no nearer
                // than the end of it: the tool's own distance is at least as long)
                let link = |p: [f64; 2]| {
                    here.is_some_and(|h| {
                        let l = far(h, p);
                        down && l <= 2.0 * r && l <= self.c.value(&made.d, h) + 0.005
                    })
                };
                stood.extend(self.run(b, safe, &run, z, here, &link, !down));
                down = true;
            }
        }
        self.stood = stood;
        if down {
            leave(b, safe);
        }
        down
    }

    /// Whether a pass is sure to cut something of the stock left at `z`.
    fn cuts(&self, p: &[[f64; 2]], z: f64) -> bool {
        let hm = &self.c.left.hm;
        let at = |q: [f64; 2]| {
            let i = (((q[0] - hm.x0) / hm.cell).max(0.0) as usize).min(hm.nx - 1);
            let j = (((q[1] - hm.y0) / hm.cell).max(0.0) as usize).min(hm.ny - 1);
            self.c.sure[j * hm.nx + i] > z + IN_PROCESS_TOL
        };
        p.windows(2).any(|w| {
            let n = ((far(w[0], w[1]) / hm.cell).ceil() as usize).max(1);
            (0..=n).any(|k| at(mix(w[0], w[1], k as f64 / n as f64)))
        })
    }

    /// One pass (closed: started where the tool stood at the level above or nearest to where it
    /// is, and back to there); where it came down in the stock, if it did.
    #[allow(clippy::too_many_arguments)]
    fn run(
        &self,
        b: &mut Builder,
        safe: f64,
        pts: &[[f64; 2]],
        z: f64,
        here: Option<[f64; 2]>,
        link: &dyn Fn([f64; 2]) -> bool,
        first: bool,
    ) -> Option<[f64; 2]> {
        let op = self.op;
        let closed = pts[0] == pts[pts.len() - 1];
        let mut lp = pts.to_vec();
        // started at `q` on its segment `i`
        let from = |i: usize, q: [f64; 2]| {
            let n = pts.len() - 1;
            let mut lp = vec![q];
            lp.extend((1..=n).map(|k| pts[(i + k) % n]));
            lp.push(q);
            lp.dedup_by(|a, b| far(*a, *b) < 1e-9);
            lp
        };
        if let (true, Some(h)) = (closed, here) {
            let (_, i, q) = nearest(h, pts);
            lp = from(i, q);
            if !link(q) {
                let on = self.stood.iter().map(|&p| (p, nearest(p, pts)));
                let on = on.filter(|(_, n)| n.0 < 1e-6);
                if let Some((p, n)) = on.min_by(|a, b| far(h, a.0).total_cmp(&far(h, b.0))) {
                    lp = from(n.1, p);
                }
            }
        }
        // (the first pass at a level is cut full width: at the slot's feed)
        let feed = if first {
            op.feed * op.slot_feed.clamp(0.1, 1.0)
        } else {
            op.feed
        };
        let start = lp[0];
        // rapid down to the level above only where the tool stood there (elsewhere it may have cut
        // nothing, the part's outline changed between them); else from the top of what the
        // operations before left
        let mut z_start = z + op.step_down.max(0.5);
        if !self.stood.contains(&start) {
            z_start = z_start.max(self.c.left.reach.at_point(start));
        }
        let n = lp.len() - 1;
        let long: f64 = lp.windows(2).map(|w| far(w[0], w[1])).sum();
        // down: a feed across from the pass before; from above in the air; in the stock as the
        // contour goes down, along the pass at the ramp's angle or (Spiral) a lap long, or plunged
        let angle = if op.ramp > 0.0 {
            op.ramp
        } else if op.spiral {
            ((z_start - z) / long.max(1e-9)).datan2(1.0).to_degrees()
        } else {
            0.0
        };
        // (a comment: the smoothing ends there)
        let stood = |b: &mut Builder| b.comment("clearing: at depth");
        let mut at = Some(start);
        if link(start) {
            b.line3(start[0], start[1], z, UP, op.feed);
            at = None;
        } else if !self.c.left.cuts(start, z) || angle <= 0.0 || long < 2.0 * self.c.cutter.radius()
        {
            enter(b, safe, start[0], start[1], z_start, z, op.plunge_feed);
        } else if closed && lp.len() > 3 {
            let (k, p) = ramp_along(b, safe, &lp, 0, z_start, z, angle, feed, op.plunge_feed);
            // a whole lap at depth from where it got there
            for i in 1..=n {
                let q = lp[(k + i) % n];
                b.line3(q[0], q[1], z, UP, feed);
            }
            b.line3(p[0], p[1], z, UP, feed);
            stood(b);
            return Some(p);
        } else {
            // an open one: there and back along its first tool's width, then back to its start
            let (mut there, mut l) = (vec![start], 0.0);
            for w in lp.windows(2) {
                if l >= 2.0 * self.c.cutter.radius() {
                    break;
                }
                l += far(w[0], w[1]);
                there.push(w[1]);
            }
            there.extend(there.clone().iter().rev().skip(1));
            let (k, _) = ramp_along(b, safe, &there, 0, z_start, z, angle, feed, op.plunge_feed);
            for q in &there[k + 1..] {
                b.line3(q[0], q[1], z, UP, feed);
            }
            stood(b);
        }
        for q in &lp[1..] {
            b.line3(q[0], q[1], z, UP, feed);
        }
        at
    }

    /// The part's distance (outside positive) at `z`, where it stands in the area cleared: `own`
    /// the distance from the outlines kept off.
    fn walls(&mut self, z: f64, own: &[f64]) -> Option<(u64, Rc<Vec<f64>>)> {
        let c = &mut *self.c;
        let dc = c.part.clone()?;
        let exact = |p: [f64; 2]| dc.z_at(p[0], p[1], NO_PART);
        let loops: Vec<Vec<[f64; 2]>> = level_loops(&c.g, &c.g.v, z, Some(&exact))
            .into_iter()
            .map(|l| {
                let mut p = l.pts;
                p.push(p[0]);
                p
            })
            .collect();
        // (the outline's own wall, and what is behind it, is no wall to go round)
        let wide = self.wide;
        if !loops.iter().flatten().any(|&p| {
            let v = c.value(own, p);
            v > OWN_WALL && v <= wide + 2.0 * c.cutter.radius()
        }) {
            return None;
        }
        if let Some(w) = c.walls.as_ref().filter(|w| w.loops == loops) {
            return Some((w.id, w.d.clone()));
        }
        let d: Vec<f64> = c.distance(&loops).iter().map(|v| -v).collect();
        c.walls_made += 1;
        let (id, d) = (c.walls_made, Rc::new(d));
        c.walls = Some(Walls {
            loops,
            d: d.clone(),
            id,
        });
        Some((id, d))
    }

    /// The outlines the level at `z` keeps off besides its own: each, and whether its inside is
    /// where the tool may be.
    fn others(&self, z: f64) -> Vec<(usize, bool)> {
        let me = &self.c.profiles[self.own];
        self.c
            .profiles
            .iter()
            .enumerate()
            .filter(|(k, p)| {
                // (its wall starts further down; or the same outline again)
                *k != self.own && z < p.top - 1e-6 && p.path != me.path
            })
            .filter_map(|(k, p)| {
                let round_me = within(me.path[0], &p.path);
                match (round_me, me.inside, p.inside) {
                    // a hole in it: its inside is cleared, whatever it is in
                    (true, true, _) => None,
                    // a boss in a hole picked: out to the hole's wall
                    (true, false, true) => Some((k, true)),
                    _ => Some((k, false)),
                }
            })
            .collect()
    }

    /// The level's passes.
    fn passes(&mut self, b: &mut Builder, z: f64) -> Rc<Passes> {
        let r = self.c.cutter.radius();
        let others = self.others(z);
        // how far the tool is from the outlines it keeps off (past them negative)
        let dist = self.c.outline_dist(self.own);
        let sign = if self.c.profiles[self.own].inside {
            1.0
        } else {
            -1.0
        };
        let own: Vec<f64> = dist.iter().map(|v| sign * v - self.keep).collect();
        let mut outlines = own.clone();
        for &(k, inside) in &others {
            // (beside a hole picked, its wall is of unknown thickness: the tool no further than
            // its edge)
            let keep = if self.c.profiles[k].inside && !inside {
                r
            } else {
                self.c.keep(inside, self.op)
            };
            let sign = if inside { 1.0 } else { -1.0 };
            let dist = self.c.outline_dist(k);
            for (o, v) in outlines.iter_mut().zip(dist.iter()) {
                *o = o.min(sign * v - keep);
            }
        }
        let walls = self.walls(z, &outlines);
        let jaws = self.c.jaws.filter(|(top, _)| z < top - 1e-6);
        let key = PassKey {
            own: self.own,
            others: others.iter().map(|o| o.0).collect(),
            jaws: jaws.is_some(),
            walls: walls.as_ref().map(|w| w.0),
            keep: self.keep.to_bits(),
            wide: self.wide.to_bits(),
        };
        if let Some((_, p)) = self.c.kept.iter().find(|(k, _)| *k == key) {
            return p.clone();
        }
        let mut d = outlines.clone();
        if let Some((_, w)) = &walls {
            for (o, v) in d.iter_mut().zip(w.iter()) {
                *o = o.min(v - self.c.off_part);
            }
        }
        let (g, sb) = (&self.c.g, &self.c.stock);
        let at = |k: usize| {
            let (i, j) = (k % g.nx, k / g.nx);
            [g.x0 + g.h * i as f64, g.y0 + g.h * j as f64]
        };
        if let Some((top, a)) = jaws {
            // beside the jaws, below their top: the tool's edge short of the block's faces
            let (lo, hi) = (sb.min[a] + r + JAW_SIDE, sb.max[a] - r - JAW_SIDE);
            let mut left = false;
            for (k, o) in d.iter_mut().enumerate() {
                let q = at(k);
                let v = (q[a] - lo).min(hi - q[a]);
                left |= v < 0.0 && *o > 0.0 && own[k] <= self.wide;
                *o = o.min(v);
            }
            if left {
                warn(b, format!(
                    "contour: the stock beside the vise jaws is not cleared below Z{top:.3} (they stand up to Z{:.3}); grip less of the block, or a wider block clears it",
                    top - JAW_CLEAR
                ));
            }
        }
        // (past where a pass is looked at for stock in the tool's reach, and at the grid's border:
        // nothing to clear; the loops close there, in the air)
        let out = r + 2.0 * self.c.left.hm.cell + 3.0 * g.h;
        let past = |k: usize| {
            let (i, j) = (k % g.nx, k / g.nx);
            let q = at(k);
            i == 0
                || j == 0
                || i == g.nx - 1
                || j == g.ny - 1
                || (0..2).any(|a| q[a] < sb.min[a] - out || q[a] > sb.max[a] + out)
        };
        for (k, o) in d.iter_mut().enumerate() {
            if past(k) {
                *o = -1.0;
            }
        }
        crate::budget::spend(4 * (g.nx * g.ny) as u64);
        let field = |d: Vec<f64>| DistanceField {
            x0: g.x0,
            y0: g.y0,
            h: g.h,
            nx: g.nx,
            ny: g.ny,
            d,
        };
        let c = &*self.c;
        let wide = self.wide;
        let mut passes: Vec<(f64, Vec<[f64; 2]>)> = Vec::new();
        if wide.is_finite() {
            // the edge of the width cleared (closed at the grid's border: that part left out)
            let edge = own.iter().enumerate();
            let edge = edge.map(|(k, &v)| if past(k) { -1.0 } else { v });
            for l in field(edge.collect()).loops(wide) {
                let l = simplify(&l, POCKET_LOOP_TOL);
                passes.extend(
                    clip(&l, g.h, &|p| {
                        c.value(&d, p) >= -1e-3 && (c.value(&own, p) - wide).abs() < 0.05
                    })
                    .into_iter()
                    .map(|l| (wide, l)),
                );
            }
        }
        // (a pocket's loops, their distance measured from the walls: a radius more than the
        // tool's centre's)
        let from_walls = field(d.iter().map(|v| v + r).collect());
        for (level, l) in offset_loops(&from_walls, r, r, self.step) {
            let level = level - r;
            let kept = if level > 1e-6 {
                if wide.is_finite() {
                    clip(&l, g.h, &|p| c.value(&own, p) <= wide - 1e-3)
                } else {
                    vec![l]
                }
            } else {
                // along what is kept off: the outlines' own contours do theirs
                clip(&l, g.h, &|p| {
                    c.value(&outlines, p) > OWN_WALL && c.value(&own, p) <= wide + 0.01
                })
            };
            passes.extend(kept.into_iter().map(|l| (level, l)));
        }
        passes.retain(|(_, l)| l.windows(2).map(|w| far(w[0], w[1])).sum::<f64>() > g.h);
        passes.sort_by(|a, b| b.0.total_cmp(&a.0));
        // (each loop climbs as it is)
        if self.op.direction.as_deref() == Some("conventional") {
            for (_, l) in &mut passes {
                l.reverse();
            }
        }
        let p = Rc::new(Passes { d, passes });
        if self.c.kept.len() >= 4 {
            self.c.kept.remove(0);
        }
        self.c.kept.push((key, p.clone()));
        p
    }
}
