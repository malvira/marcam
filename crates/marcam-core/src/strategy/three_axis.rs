//! First 3-axis operations (tool along +Z, work held in a vise): facing, rectangular pocket,
//! drilling (pecking with an end mill), 2D contour and a 3D drop-cutter raster over a mesh.
//! Moves are `Rapid3` / `Line3` in the setup's work coordinates (Z up, Z0 usually the stock
//! top). Every pass starts and ends at the safe Z; rapids never move XY below it.

use crate::det::Det;
use crate::dropcutter::{drop_triangle_above, Cutter};
use crate::job::{Contour, Drill, Face, Pocket, Raster3d, StockBox};
use crate::mesh::Mesh;
use crate::toolpath::Builder;

const UP: [f64; 3] = [0.0, 0.0, 1.0];

thread_local! {
    /// The highest material left in the way of the operation being planned (the stock as the
    /// operations before it left it), when lower than the stock's top: see [`with_material`].
    static MATERIAL: std::cell::Cell<Option<f64>> = const { std::cell::Cell::new(None) };
}

/// Plan with the material in the tool's way no higher than `top` (Mar: in-process stock):
/// [`levels`] leaves out the passes wholly above it, [`material_top`] starts there.
pub fn with_material<T>(top: Option<f64>, f: impl FnOnce() -> T) -> T {
    MATERIAL.with(|m| m.set(top));
    let out = f();
    MATERIAL.with(|m| m.set(None));
    out
}

thread_local! {
    /// Stock left on the walls by the operation being planned (pockets and contours: see
    /// [`LeaveGuard`]).
    static LEAVE_XY: std::cell::Cell<f64> = const { std::cell::Cell::new(0.0) };
}

/// The walls' stock to leave set while it lives.
pub struct LeaveGuard;

impl LeaveGuard {
    pub fn set(v: f64) -> LeaveGuard {
        LEAVE_XY.with(|m| m.set(v));
        LeaveGuard
    }
}

impl Drop for LeaveGuard {
    fn drop(&mut self) {
        LEAVE_XY.with(|m| m.set(0.0));
    }
}

pub(super) fn leave_xy() -> f64 {
    LEAVE_XY.with(|m| m.get())
}

/// The tool's body above its flutes, kept clear of the stock as it stands (adaptive roughing
/// on the 4th axis, indexed: see [`ReachGuard`]): each part's radius and how far above the tip
/// it starts, and the clearance kept round it.
#[derive(Clone, Debug)]
pub struct Reach {
    pub parts: Vec<(f64, f64)>,
    pub clear: f64,
    /// A region of a level (a way in and the cuts after it) taking less of the stock than this
    /// (mm3 a second, its cutting, links and way in counted) is left (0: none left so).
    pub min_rate: f64,
}

thread_local! {
    static REACH: std::cell::RefCell<Option<Reach>> = const { std::cell::RefCell::new(None) };
    /// What the reach left: (cells of material it kept the tool from, the deepest it reached,
    /// the regions left as not worth their time).
    static REACH_LEFT: std::cell::Cell<(usize, f64, usize)> = const { std::cell::Cell::new((0, f64::INFINITY, 0)) };
}

/// [`Reach`] kept by [`adaptive_rough`] while it lives: a level cut only where the shank and
/// the holder over it clear the stock as the levels above left it, and the moves between
/// cuts high enough for them. [`ReachGuard::left`] says what that left.
pub struct ReachGuard;

impl ReachGuard {
    pub fn set(r: Option<Reach>) -> ReachGuard {
        REACH.with(|m| *m.borrow_mut() = r);
        REACH_LEFT.with(|m| m.set((0, f64::INFINITY, 0)));
        ReachGuard
    }

    /// The material the reach kept the tool from (grid cells, as the levels found them), the
    /// lowest level it cut, and the regions left as slower than [`Reach::min_rate`].
    pub fn left(&self) -> (usize, f64, usize) {
        REACH_LEFT.with(|m| m.get())
    }
}

impl Drop for ReachGuard {
    fn drop(&mut self) {
        REACH.with(|m| *m.borrow_mut() = None);
    }
}

/// Each cell's highest value within `radius` of it (a disk), on a grid `h` apart: row by row,
/// each row's sliding maximum over the disk's width at that offset.
pub(super) fn disk_max(v: &[f64], nx: usize, ny: usize, h: f64, radius: f64) -> Vec<f64> {
    let k = (radius / h).floor() as isize;
    let mut out = vec![f64::NEG_INFINITY; v.len()];
    let mut row = vec![f64::NEG_INFINITY; nx];
    for dj in -k..=k {
        let w = (((k * k - dj * dj) as f64).sqrt().floor()) as usize;
        for j in 0..ny {
            let jj = j as isize + dj;
            if jj < 0 || jj >= ny as isize {
                continue;
            }
            let src = &v[jj as usize * nx..(jj as usize + 1) * nx];
            // (sliding maximum over i - w ..= i + w: a monotone queue)
            let mut q: std::collections::VecDeque<usize> = std::collections::VecDeque::new();
            let mut next = 0;
            for (i, r) in row.iter_mut().enumerate() {
                while next < nx && next <= i + w {
                    while q.back().is_some_and(|&b| src[b] <= src[next]) {
                        q.pop_back();
                    }
                    q.push_back(next);
                    next += 1;
                }
                while q.front().is_some_and(|&f| f + w < i) {
                    q.pop_front();
                }
                *r = q.front().map_or(f64::NEG_INFINITY, |&f| src[f]);
            }
            let dst = &mut out[j * nx..(j + 1) * nx];
            for (d, &r) in dst.iter_mut().zip(&row) {
                if r > *d {
                    *d = r;
                }
            }
        }
    }
    out
}

/// [`MATERIAL`] set while it lives (cleared when it goes, on an error too).
pub struct MaterialGuard;

impl MaterialGuard {
    pub fn set(top: Option<f64>) -> MaterialGuard {
        MATERIAL.with(|m| m.set(top));
        MaterialGuard
    }
}

impl Drop for MaterialGuard {
    fn drop(&mut self) {
        MATERIAL.with(|m| m.set(None));
    }
}

thread_local! {
    /// The stock as the operations before left it, for the facing or pocket being planned
    /// (Mar: "3axis facing or pocket ... recuts them"): see [`InProcessGuard`].
    static IN_PROCESS: std::cell::RefCell<Option<std::rc::Rc<InProcess>>> =
        const { std::cell::RefCell::new(None) };
}

/// How far above a level the material left must stand for a pass there to cut it (mm): what
/// an earlier cut left at the level itself is not cut again.
pub const IN_PROCESS_TOL: f64 = 0.02;

/// What the operations before a facing or a pocket left of the stock (in-process stock): its
/// passes cut only where material is left above their level, linked over the rest.
#[derive(Clone)]
pub struct InProcess {
    /// The block's top per cell (as the operations before left it).
    pub hm: crate::sim3::Heightmap3,
    /// The highest material within the tool's reach of each cell (widened past the tool's
    /// radius by a cell and a half: where a point is in its cell, and the samples between).
    pub reach: RestMap,
    /// How far apart a pass is looked at (mm).
    pub step: f64,
    /// The longest stretch of air between two cuts of a pass fed through at its level rather
    /// than left over (mm).
    pub bridge: f64,
}

impl InProcess {
    /// From the block left (`hm`) and the tool's radius.
    pub fn new(hm: crate::sim3::Heightmap3, radius: f64) -> InProcess {
        let step = hm.cell;
        let top = disk_max(&hm.z, hm.nx, hm.ny, hm.cell, radius + 1.5 * hm.cell);
        let reach = RestMap {
            x0: hm.x0,
            y0: hm.y0,
            cell: hm.cell,
            nx: hm.nx,
            ny: hm.ny,
            top,
            bot: None,
        };
        InProcess {
            hm,
            reach,
            step,
            bridge: 4.0 * radius,
        }
    }

    /// Whether the tool centred at `p` with its tip at `z` cuts material left.
    pub fn cuts(&self, p: [f64; 2], z: f64) -> bool {
        self.reach.at_point(p) > z + IN_PROCESS_TOL
    }

    /// Whether the block at `p` itself stands above `z` (no tool round it).
    pub fn stands(&self, p: [f64; 2], z: f64) -> bool {
        self.hm.at(p[0], p[1]) > z + IN_PROCESS_TOL
    }
}

/// [`InProcess`] set for the facing or pocket planned while it lives.
pub struct InProcessGuard;

impl InProcessGuard {
    pub fn set(v: Option<InProcess>) -> InProcessGuard {
        IN_PROCESS.with(|m| *m.borrow_mut() = v.map(std::rc::Rc::new));
        InProcessGuard
    }
}

impl Drop for InProcessGuard {
    fn drop(&mut self) {
        IN_PROCESS.with(|m| *m.borrow_mut() = None);
    }
}

fn in_process() -> Option<std::rc::Rc<InProcess>> {
    IN_PROCESS.with(|m| m.borrow().clone())
}

/// The stretches of a pass that cut what the operations before left, at its level `z`.
pub(super) struct Runs {
    /// Each stretch's points, from the last place before it where the tool cuts nothing (or the
    /// pass's start) to the first after it (or its end); air between two shorter than
    /// [`InProcess::bridge`] fed through.
    pub(super) runs: Vec<Vec<[f64; 2]>>,
    /// Whether the first stretch starts at the pass's start in the material (entered as the
    /// pass is: the others from above, in the air).
    starts_in: bool,
}

/// `pass` (a polyline at `z`) cut only where the in-process stock is left: None when there is
/// none set or the pass cuts material all along (cut as it is). A closed pass (its last point
/// its first) is started in the air.
fn rest_runs(pass: &[[f64; 2]], z: f64) -> Option<Runs> {
    rest_runs_of(&*in_process()?, pass, z)
}

/// [`rest_runs`] on the stock `ip`.
pub(super) fn rest_runs_of(ip: &InProcess, pass: &[[f64; 2]], z: f64) -> Option<Runs> {
    if pass.len() < 2 {
        return None;
    }
    // the samples: (point, a vertex of the pass, cuts there)
    let mut s: Vec<([f64; 2], bool, bool)> = vec![(pass[0], true, ip.cuts(pass[0], z))];
    for w in pass.windows(2) {
        let (a, b) = (w[0], w[1]);
        let len = (b[0] - a[0]).hypot(b[1] - a[1]);
        let n = ((len / ip.step).ceil() as usize).max(1);
        for k in 1..=n {
            let t = k as f64 / n as f64;
            let p = if k == n {
                b
            } else {
                [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
            };
            s.push((p, k == n, ip.cuts(p, z)));
        }
    }
    if s.iter().all(|q| q.2) {
        return None;
    }
    let closed = pass.len() > 2 && pass[0] == pass[pass.len() - 1];
    if closed {
        // (round from a sample in the air, that again at the end)
        s.pop();
        let k = s.iter().position(|q| !q.2).expect("one is in the air");
        s.rotate_left(k);
        s[0].1 = true;
        s.push(s[0]);
    }
    let len = |i: usize, j: usize| -> f64 {
        (i..j)
            .map(|k| (s[k + 1].0[0] - s[k].0[0]).hypot(s[k + 1].0[1] - s[k].0[1]))
            .sum()
    };
    // the stretches as sample ranges: from the sample before the first that cuts to the one
    // after the last
    let mut spans: Vec<(usize, usize)> = Vec::new();
    let mut i = 0;
    while i < s.len() {
        if !s[i].2 {
            i += 1;
            continue;
        }
        let mut j = i;
        while j + 1 < s.len() && s[j + 1].2 {
            j += 1;
        }
        let (a, b) = (i.saturating_sub(1), (j + 1).min(s.len() - 1));
        match spans.last_mut() {
            Some(last) if a <= last.1 || len(last.1, a) < ip.bridge => last.1 = b,
            _ => spans.push((a, b)),
        }
        i = j + 1;
    }
    let starts_in = s[0].2;
    let runs = spans
        .into_iter()
        .map(|(a, b)| {
            let mut r = vec![s[a].0];
            r.extend((a + 1..b).filter(|&k| s[k].1).map(|k| s[k].0));
            if b > a {
                r.push(s[b].0);
            }
            r
        })
        .filter(|r| r.len() >= 2)
        .collect();
    Some(Runs { runs, starts_in })
}

/// Cut `runs` at `z`: each entered from above at the plunge feed (from `z_start`) and left to
/// the safe height; the first by `first` (the pass's own way in: it ends at the pass's start
/// at depth) when it starts in the material.
#[allow(clippy::too_many_arguments)]
fn cut_runs(
    b: &mut Builder,
    safe: f64,
    runs: &Runs,
    z: f64,
    z_start: f64,
    plunge: f64,
    feed: f64,
    first: &mut dyn FnMut(&mut Builder),
) {
    for (k, r) in runs.runs.iter().enumerate() {
        if crate::budget::over() {
            break;
        }
        if k == 0 && runs.starts_in {
            first(b);
        } else {
            enter(b, safe, r[0][0], r[0][1], z_start, z, plunge);
        }
        for q in &r[1..] {
            b.line3(q[0], q[1], z, UP, feed);
        }
        leave(b, safe);
    }
}

/// Where the block stands above `z` among `cells` (in-process stock; all of them when there is
/// none set).
pub(super) fn standing(cells: &[bool], point: &dyn Fn(usize) -> [f64; 2], z: f64) -> Vec<bool> {
    match in_process() {
        Some(ip) => cells
            .iter()
            .enumerate()
            .map(|(k, &c)| c && ip.stands(point(k), z))
            .collect(),
        None => cells.to_vec(),
    }
}

/// A lap along `lp` at `z` (closed or not), entered from `z_start` above its start at the plunge
/// feed: only where material is left (in-process stock).
#[allow(clippy::too_many_arguments)]
pub(super) fn lap(
    b: &mut Builder,
    safe: f64,
    lp: &[[f64; 2]],
    z_start: f64,
    z: f64,
    plunge: f64,
    feed: f64,
) {
    let Some(runs) = rest_runs(lp, z) else {
        enter(b, safe, lp[0][0], lp[0][1], z_start, z, plunge);
        for q in lp.iter().skip(1) {
            b.line3(q[0], q[1], z, UP, feed);
        }
        leave(b, safe);
        return;
    };
    cut_runs(
        b,
        safe,
        &runs,
        z,
        z_start,
        plunge,
        feed,
        &mut |b: &mut Builder| enter(b, safe, lp[0][0], lp[0][1], z_start, z, plunge),
    );
}

/// Where the material in the way of the operation being planned starts: `top`, or lower
/// when the operations before it cut it down.
pub fn material_top(top: f64) -> f64 {
    MATERIAL.with(|m| m.get()).map_or(top, |t| t.min(top))
}

/// How much more than a whole number of steps a depth may be and still take that many levels
/// (mm): a stock top a few microns over N step-downs took N + 1, a whole extra pass (the rotary
/// pocket's took one 0.003 mm under the last). Levels are never closer than this.
pub const LEVEL_TOL: f64 = 0.01;

/// Levels from `top` down to `bottom`, at most `step` apart (or [`LEVEL_TOL`] more), ending
/// exactly at `bottom`. (The operations before it having cut the material down: those wholly
/// above it left out, the last always kept.)
pub fn levels(top: f64, bottom: f64, step: f64) -> Vec<f64> {
    if bottom >= top - 1e-9 {
        return vec![bottom];
    }
    let n = ((top - bottom - LEVEL_TOL) / step.max(1e-3))
        .ceil()
        .max(1.0) as usize;
    let all = (1..=n).map(|k| top - (top - bottom) * k as f64 / n as f64);
    match MATERIAL.with(|m| m.get()) {
        // (a level cuts what is above it, down to it: in air when the material is no higher)
        Some(m) => all
            .filter(|&z| z < m - 1e-6 || (z - bottom).abs() < 1e-9)
            .collect(),
        None => all.collect(),
    }
}

/// (survey item 29) The flat areas' area (mm2) from which each has a level of its own.
pub const FLAT_MIN_AREA: f64 = 1.0;

/// (survey item 29) The heights of the part's flat areas facing up (triangles within 0.5
/// degrees of level, those at one height to 1 um summed) whose middles are in the XY range, each
/// [`FLAT_MIN_AREA`] or more, the highest first.
pub fn flat_heights(dc: &DropCutter3, xr: [f64; 2], yr: [f64; 2]) -> Vec<f64> {
    let mut at: std::collections::BTreeMap<i64, (f64, f64)> = std::collections::BTreeMap::new();
    for t in &dc.tris {
        let a = [0, 1, 2].map(|k| t[1][k] - t[0][k]);
        let c = [0, 1, 2].map(|k| t[2][k] - t[0][k]);
        let n = [
            a[1] * c[2] - a[2] * c[1],
            a[2] * c[0] - a[0] * c[2],
            a[0] * c[1] - a[1] * c[0],
        ];
        let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        if l < 1e-12 || n[2] / l < 0.99996 {
            continue;
        }
        let m = [0, 1, 2].map(|k| (t[0][k] + t[1][k] + t[2][k]) / 3.0);
        if m[0] < xr[0].min(xr[1])
            || m[0] > xr[0].max(xr[1])
            || m[1] < yr[0].min(yr[1])
            || m[1] > yr[0].max(yr[1])
        {
            continue;
        }
        // (its highest corner: an STL's single precision puts a flat a hair off its height,
        // and a level below where the tool rests there would not cut it)
        let top = t[0][2].max(t[1][2]).max(t[2][2]);
        let e = at
            .entry((m[2] * 1000.0).round() as i64)
            .or_insert((0.0, f64::NEG_INFINITY));
        e.0 += 0.5 * l;
        e.1 = e.1.max(top);
    }
    let mut v: Vec<f64> = at
        .into_values()
        .filter(|&(a, _)| a >= FLAT_MIN_AREA)
        .map(|(_, z)| z)
        .collect();
    v.reverse();
    v
}

/// (survey item 29) `zs` (from [`levels`], the highest first) with a level at each of `flats`
/// (plus `up`) strictly between `bottom` and `top` and not within 0.01 mm of one there, below
/// the material ([`MATERIAL`]) as [`levels`] keeps them.
pub fn with_flat_levels(
    mut zs: Vec<f64>,
    flats: &[f64],
    up: f64,
    top: f64,
    bottom: f64,
) -> Vec<f64> {
    let m = MATERIAL.with(|m| m.get()).unwrap_or(f64::INFINITY);
    for &f in flats {
        let z = f + up;
        if z > bottom + 1e-6
            && z < top - 1e-6
            && z < m - 1e-6
            && zs.iter().all(|&q| (q - z).abs() > 0.01)
        {
            zs.push(z);
        }
    }
    zs.sort_by(|a, b| b.total_cmp(a));
    zs
}

/// (survey item 30) How far apart two waterline levels may be on a wall `slope` degrees from
/// the horizontal for `cutter` to leave a scallop `h` high between them: a ball's (a tapered
/// ball's tip) arc between its two touches; a flat (or a cone) end's corner stair, `h` across.
pub fn cusp_step(cutter: Cutter, slope: f64, h: f64) -> f64 {
    let t = slope.clamp(0.5, 90.0).to_radians();
    match cutter {
        Cutter::Ball { radius: r } | Cutter::TaperedBall { tip_radius: r, .. } => {
            let h = h.min(r);
            t.dsin() * 2.0 * (2.0 * r * h - h * h).max(0.0).sqrt()
        }
        _ => {
            let c = t.dcos();
            if c < 1e-9 {
                f64::INFINITY
            } else {
                h / c
            }
        }
    }
}

/// (survey item 30) Waterline levels from `top` down to `bottom` for a scallop `h`: each as
/// far below the last as [`cusp_step`] allows on the shallowest of `walls` (each a grid cell's
/// lowest and highest height, and its slope) between them, at most `step` and at least 0.01
/// apart, ending exactly at `bottom`; those wholly above the material left out as [`levels`].
pub fn cusp_levels(
    top: f64,
    bottom: f64,
    step: f64,
    h: f64,
    cutter: Cutter,
    walls: &[(f64, f64, f64)],
) -> Vec<f64> {
    if bottom >= top - 1e-9 {
        return vec![bottom];
    }
    // the shallowest wall in 0.02 mm bands
    const BAND: f64 = 0.02;
    let nb = ((top - bottom) / BAND).ceil() as usize + 1;
    let mut least = vec![90.0f64; nb];
    let band = |z: f64| (((z - bottom) / BAND).floor().max(0.0) as usize).min(nb - 1);
    for &(lo, hi, s) in walls {
        let (k0, k1) = (band(lo.max(bottom)), band(hi.min(top)));
        for l in least.iter_mut().take(k1 + 1).skip(k0) {
            *l = l.min(s);
        }
    }
    let step = step.max(0.01);
    let mut out = Vec::new();
    let mut z = top;
    while z > bottom + 1e-9 && out.len() < 100_000 {
        let mut dz = step;
        for _ in 0..4 {
            let s = (band((z - dz).max(bottom))..=band(z))
                .map(|k| least[k])
                .fold(90.0f64, f64::min);
            dz = cusp_step(cutter, s, h).clamp(0.01, step).min(dz);
        }
        z -= dz;
        if z < bottom + 0.005 {
            z = bottom;
        }
        out.push(z);
    }
    match MATERIAL.with(|m| m.get()) {
        Some(m) => out
            .into_iter()
            .filter(|&q| q < m - 1e-6 || (q - bottom).abs() < 1e-9)
            .collect(),
        None => out,
    }
}

/// (Mar: "a hard time getting the bottom of that pocket to final dimension ... 3d rough with
/// floor 0") `zs` (a roughing's levels, highest first) with a level added at each flat of the
/// part (up-facing triangles at one height, `area` mm2 of them or more) within `range` ([x0, x1,
/// y0, y1]: their middles) and on the picked faces (`sel`), between `floor` and `top`, raised by
/// `leave` (the floors' stock to leave): a flat between two step-downs is cut to its height, not
/// left a part of a step-down high. One within [`LEVEL_TOL`] of a level is that level.
/// (2026-12-14, survey item 45's ridge: a flat added to the even step-downs, 0.42 mm under the
/// last, took a whole level more of clearing, and a roughing planned before was refused as too
/// fine) the step-downs are spread evenly from one flat to the next instead, `step` apart at most:
/// as many levels as the even ones over the part's flats, each flat one of them.
fn with_flats(
    step: f64,
    dc: &DropCutter3,
    sel: Option<&DropCutter3>,
    range: [f64; 4],
    (floor, top, leave, area): (f64, f64, f64, f64),
) -> Vec<f64> {
    let mut at: std::collections::BTreeMap<i64, (f64, f64)> = std::collections::BTreeMap::new();
    for t in &dc.tris {
        let (u, v) = (
            [t[1][0] - t[0][0], t[1][1] - t[0][1], t[1][2] - t[0][2]],
            [t[2][0] - t[0][0], t[2][1] - t[0][1], t[2][2] - t[0][2]],
        );
        let n = [
            u[1] * v[2] - u[2] * v[1],
            u[2] * v[0] - u[0] * v[2],
            u[0] * v[1] - u[1] * v[0],
        ];
        let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        if l < 1e-12 || n[2] / l < 0.9999 {
            continue;
        }
        let mean = |k: usize| (t[0][k] + t[1][k] + t[2][k]) / 3.0;
        let (x, y) = (mean(0), mean(1));
        if x < range[0] || x > range[1] || y < range[2] || y > range[3] {
            continue;
        }
        if sel.is_some_and(|s| !on_sel(dc, s, x, y)) {
            continue;
        }
        let z = t[0][2].max(t[1][2]).max(t[2][2]);
        let e = at.entry((z * 1000.0).round() as i64).or_insert((0.0, z));
        e.0 += 0.5 * l;
        e.1 = e.1.max(z);
    }
    // (the flats' heights, highest first: where the step-downs from the top break)
    let mut breaks: Vec<f64> = at
        .into_values()
        .filter(|&(a, _)| a >= area)
        .map(|(_, z)| z + leave)
        .filter(|&z| z > floor + LEVEL_TOL && z < top - LEVEL_TOL)
        .collect();
    breaks.sort_by(|a, b| b.total_cmp(a));
    breaks.dedup_by(|a, b| (*a - *b).abs() < LEVEL_TOL);
    breaks.push(floor);
    let mut out: Vec<f64> = Vec::new();
    let mut from = top;
    for b in breaks {
        out.extend(levels(from, b, step));
        from = b;
    }
    out.dedup_by(|a, b| (*a - *b).abs() < LEVEL_TOL);
    out
}

/// Feed down to `z` at the plunge feed, from the safe height above (x, y).
pub(super) fn enter(b: &mut Builder, safe: f64, x: f64, y: f64, z_start: f64, z: f64, plunge: f64) {
    approach(b, safe, x, y, z_start);
    b.line3(x, y, z, UP, plunge);
}

/// To `z_start` above (x, y): by the safe height; or, after a link left the tool over it
/// ([`Builder::linked`]), straight there.
fn approach(b: &mut Builder, safe: f64, x: f64, y: f64, z_start: f64) {
    if std::mem::take(&mut b.linked) {
        if b.p3.is_none_or(|p| (p[2] - z_start).abs() > 1e-9) {
            b.rapid3(Some(x), Some(y), Some(z_start));
        }
        return;
    }
    b.rapid3(None, None, Some(safe));
    b.rapid3(Some(x), Some(y), None);
    b.rapid3(None, None, Some(z_start));
}

/// Survey item 27: a hop from where the tool is to over (x, y) at `h`, up and down rapid and
/// across at the air feed (a rapid across below the safe height is a low rapid to the G-code's
/// check), where that is below the safe height and quicker than going by it; then the next
/// entry goes down from there ([`Builder::linked`]). False: no hop.
pub(super) fn hop(b: &mut Builder, safe: f64, x: f64, y: f64, h: f64, feed: f64) -> bool {
    let Some(p) = b.p3 else {
        return false;
    };
    let h = h.max(p[2]);
    if h >= safe - 1e-9 {
        return false;
    }
    let dist = (x - p[0]).dhypot(y - p[1]);
    let lift = (dist + 2.0 * (safe - h)) / RAPID_GUESS + 2.0 * RAPID_OVERHEAD;
    if dist / air_feed(feed) > lift {
        return false;
    }
    if (p[2] - h).abs() > 1e-9 {
        b.rapid3(None, None, Some(h));
    }
    b.line3(x, y, h, UP, air_feed(feed));
    b.linked = true;
    true
}

/// Where a shaped pocket's links may stay down (survey item 27): the tool's centre inside the
/// outlines (even-odd) and `clear` or more from them (from the walls and the islands), and for
/// a link along the floor within a stepover of a loop already cut at that level.
pub(super) struct Linker {
    paths: Vec<Vec<[f64; 2]>>,
    walls: crate::offset::SegIndex,
    clear: f64,
    loops: Vec<crate::offset::SegIndex>,
    step: f64,
}

impl Linker {
    /// None where the tool's centre may go past the outlines (`first`, its distance in from
    /// them, not positive).
    pub(super) fn new(
        paths: &[Vec<[f64; 2]>],
        loops: &[Vec<[f64; 2]>],
        first: f64,
        step: f64,
    ) -> Option<Linker> {
        if first <= 0.05 {
            return None;
        }
        let paths: Vec<Vec<[f64; 2]>> = paths
            .iter()
            .filter(|p| p.len() >= 3)
            .map(|p| {
                let mut p = p.clone();
                if p[0] != p[p.len() - 1] {
                    p.push(p[0]);
                }
                p
            })
            .collect();
        let refs: Vec<&[[f64; 2]]> = paths.iter().map(|p| p.as_slice()).collect();
        let clear = first - 0.03;
        Some(Linker {
            walls: crate::offset::SegIndex::new(&refs, clear + 0.01),
            paths,
            clear,
            loops: loops
                .iter()
                .map(|l| crate::offset::SegIndex::new(&[l.as_slice()], step * 1.05))
                .collect(),
            step,
        })
    }

    fn inside(&self, q: [f64; 2]) -> bool {
        let mut odd = false;
        for p in &self.paths {
            for w in p.windows(2) {
                let (a, c) = (w[0], w[1]);
                if (a[1] > q[1]) != (c[1] > q[1])
                    && q[0] < a[0] + (q[1] - a[1]) * (c[0] - a[0]) / (c[1] - a[1])
                {
                    odd = !odd;
                }
            }
        }
        odd && self.walls.nearest(q) >= self.clear
    }

    /// Every point of the line from `a` to `c` (0.1 mm apart, its ends left out) passes `ok`.
    fn along(a: [f64; 2], c: [f64; 2], ok: impl Fn([f64; 2]) -> bool) -> bool {
        let n = (((c[0] - a[0]).dhypot(c[1] - a[1]) / 0.1).ceil() as usize).max(1);
        (1..n).all(|k| {
            let t = k as f64 / n as f64;
            ok([a[0] + (c[0] - a[0]) * t, a[1] + (c[1] - a[1]) * t])
        })
    }

    /// Along the floor from `a` to `c`, with loops `..cut` cut at this level: every point in
    /// the pocket and within a stepover of one of them (the tool takes no more than a pass).
    fn at_depth(&self, a: [f64; 2], c: [f64; 2], cut: usize) -> bool {
        cut > 0
            && Self::along(a, c, |q| {
                self.inside(q)
                    && self.loops[..cut]
                        .iter()
                        .any(|l| l.nearest(q) <= self.step * 1.05)
            })
    }

    /// Over the floor from `a` to `c`: every point in the pocket, clear of its walls.
    fn over(&self, a: [f64; 2], c: [f64; 2]) -> bool {
        Self::along(a, c, |q| self.inside(q))
    }
}

pub(super) fn leave(b: &mut Builder, safe: f64) {
    b.rapid3(None, None, Some(safe));
}

/// The points [`zigzag`] feeds to, in turn.
fn zigzag_pass(area: [f64; 4], stepover: f64) -> Vec<[f64; 2]> {
    let [x0, x1, y0, y1] = area;
    let n = (((y1 - y0) / stepover.max(1e-3)).ceil() as usize).max(1);
    let mut out = Vec::with_capacity(2 * n + 2);
    for k in 0..=n {
        let y = y0 + (y1 - y0) * k as f64 / n as f64;
        let (xa, xb) = if k % 2 == 0 { (x0, x1) } else { (x1, x0) };
        out.push([xa, y]);
        out.push([xb, y]);
    }
    out
}

/// Back-and-forth passes along X covering [x0, x1] x [y0, y1] (tool centre) at height z.
/// `area` is [x0, x1, y0, y1].
fn zigzag(b: &mut Builder, area: [f64; 4], z: f64, stepover: f64, feed: f64) {
    let [x0, x1, y0, y1] = area;
    let n = (((y1 - y0).abs() / stepover.max(1e-3)).ceil() as usize).max(1);
    for k in 0..=n {
        if crate::budget::over() {
            break;
        }
        let y = y0 + (y1 - y0) * k as f64 / n as f64;
        let (xa, xb) = if k % 2 == 0 { (x0, x1) } else { (x1, x0) };
        b.line3(xa, y, z, UP, feed);
        b.line3(xb, y, z, UP, feed);
    }
}

/// (Mar: "a way to clear all the remaining stock") facing everything of the stock at each
/// level down to the face's depth, out to the stock's edges: zigzag rows across the stock,
/// broken (up and over) where the part stands above the level (`dc`: the part, with the tool).
pub fn face_clear(
    b: &mut Builder,
    d: f64,
    stock: &StockBox,
    safe: f64,
    op: &Face,
    dc: &DropCutter3,
) -> Result<(), String> {
    let r = d / 2.0;
    let top = stock.max[2];
    let bottom = top - op.depth;
    let ([ax0, ax1], [ay0, ay1]) = face_area(stock, op);
    let (x0, x1) = (ax0 - r * 0.5, ax1 + r * 0.5);
    let (y0, y1) = (ay0 + r * 0.5, ay1 - r * 0.5);
    if x1 <= x0 || y1 <= y0 {
        return Err(if op.y_range.is_some() || op.x_range.is_some() {
            "facing: the area set (X and Y ranges) is narrower than the tool".into()
        } else {
            "facing: the stock is narrower than the tool".into()
        });
    }
    b.comment("--- facing to the stock's edges ---");
    let step = op.stepover * d;
    let n = (((y1 - y0) / step.max(1e-3)).ceil() as usize).max(1);
    let m = (((x1 - x0) / 0.25).ceil() as usize).max(1);
    let mut any = false;
    let stay = op.link == crate::job::Link::StayDown;
    // (survey item 27) a hop from where the tool is to over (x, y): over the part along the way
    // and over the level before (`ceil`), unless that is the safe height
    let hop_to = |b: &mut Builder, x: f64, y: f64, ceil: f64| -> bool {
        let Some(p) = b.p3 else {
            return false;
        };
        let n = (((x - p[0]).dhypot(y - p[1]) / 0.25).ceil() as usize).max(1);
        let high = (0..=n)
            .map(|k| {
                let t = k as f64 / n as f64;
                dc.z_at(
                    p[0] + (x - p[0]) * t,
                    p[1] + (y - p[1]) * t,
                    f64::NEG_INFINITY,
                )
            })
            .fold(ceil, f64::max);
        hop(b, safe, x, y, high + crate::strategy::HOP, op.feed)
    };
    let mut ceil = top;
    for z in levels(top, bottom, op.step_down) {
        let mut down = false;
        for k in 0..=n {
            if crate::budget::over() {
                break;
            }
            let y = y0 + (y1 - y0) * k as f64 / n as f64;
            let xs: Vec<f64> = (0..=m)
                .map(|i| x0 + (x1 - x0) * i as f64 / m as f64)
                .collect();
            let xs: Vec<f64> = if k % 2 == 0 {
                xs
            } else {
                xs.into_iter().rev().collect()
            };
            // the row's stretches where the tool at this level stays clear of the part
            let mut run: Vec<f64> = Vec::new();
            let flush = |run: &mut Vec<f64>, b: &mut Builder, down: &mut bool| {
                if run.len() >= 2 {
                    let (xa, xb) = (run[0], run[run.len() - 1]);
                    // (in-process stock: only where material is left at this level)
                    let pieces = match rest_runs(&[[xa, y], [xb, y]], z) {
                        Some(r) => r
                            .runs
                            .iter()
                            .map(|p| (p[0][0], p[p.len() - 1][0]))
                            .collect(),
                        None => vec![(xa, xb)],
                    };
                    for (xa, xb) in pieces {
                        if !*down {
                            if stay && any {
                                hop_to(b, xa, y, ceil);
                            }
                            enter(b, safe, xa, y, z + 1.0, z, op.plunge_feed);
                            *down = true;
                        } else if stay && hop_to(b, xa, y, ceil) {
                            // (survey item 27) staying down: a hop over the stock to the piece
                            b.linked = false;
                            b.rapid3(None, None, Some(z + 1.0));
                            b.line3(xa, y, z, UP, op.plunge_feed);
                        } else {
                            // over the part (or to the next row's start): up clear, across, down
                            b.rapid3(None, None, Some(safe));
                            b.rapid3(Some(xa), Some(y), None);
                            b.line3(xa, y, z, UP, op.plunge_feed);
                        }
                        b.line3(xb, y, z, UP, op.feed);
                    }
                }
                run.clear();
            };
            for &x in &xs {
                if dc.z_at(x, y, f64::NEG_INFINITY) <= z + 0.01 {
                    run.push(x);
                } else {
                    flush(&mut run, b, &mut down);
                }
            }
            flush(&mut run, b, &mut down);
        }
        if down {
            any = true;
            if !stay {
                leave(b, safe);
            }
        }
        ceil = z;
    }
    if stay && any {
        leave(b, safe);
    }
    if !any && in_process().is_none() {
        return Err(
            "facing to the stock's edges: the part stands above the whole stock at that depth"
                .into(),
        );
    }
    Ok(())
}

/// `paths` (even-odd: an outline and its openings) with the outline alone grown by `g`
/// (outward), the openings as they are.
fn grow_outline_only(paths: &[Vec<[f64; 2]>], g: f64) -> Vec<Vec<[f64; 2]>> {
    let area = |p: &Vec<[f64; 2]>| {
        let n = p.len();
        (0..n)
            .map(|i| p[i][0] * p[(i + 1) % n][1] - p[(i + 1) % n][0] * p[i][1])
            .sum::<f64>()
            .abs()
            / 2.0
    };
    let Some(k) = (0..paths.len()).max_by(|&a, &b| area(&paths[a]).total_cmp(&area(&paths[b])))
    else {
        return paths.to_vec();
    };
    let field = crate::offset::DistanceField::padded(
        &paths[k..k + 1],
        POCKET_FIELD_CELL,
        f64::INFINITY,
        g + 1.0,
    );
    let grown = field.loops(-g);
    if grown.len() != 1 {
        return paths.to_vec();
    }
    let mut out = grown;
    out.extend(
        paths
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != k)
            .map(|(_, p)| p.clone()),
    );
    out
}

/// (Mar: "3axis facing should have handles to set full boundary") the faced area's X and Y
/// extents, each low to high: the op's ranges where set, else the stock's.
pub fn face_area(stock: &StockBox, op: &Face) -> ([f64; 2], [f64; 2]) {
    let span = |r: Option<[f64; 2]>, k: usize| match r {
        Some([a, b]) if a.is_finite() && b.is_finite() => [a.min(b), a.max(b)],
        _ => [stock.min[k], stock.max[k]],
    };
    (span(op.x_range, 0), span(op.y_range, 1))
}

pub fn face(b: &mut Builder, d: f64, stock: &StockBox, safe: f64, op: &Face) -> Result<(), String> {
    if !op.paths.is_empty() {
        // bounded by a face: cleared like a shaped pocket from the stock top down
        let p = Pocket {
            tool: op.tool,
            clear_above: false,
            index_a: op.index_a,
            rect: [0.0; 4],
            paths: op.paths.clone(),
            depth: op.depth,
            top: None,
            step_down: op.step_down,
            stepover: op.stepover,
            feed: op.feed,
            plunge_feed: op.plunge_feed,
            ramp: 0.0,
            slot_feed: 1.0,
            corner_relief: "none".into(),
            adaptive: false,
            slots: "straight".into(),
            smoothing: None,
            follow_floor: false,
            regions: Vec::new(),
            in_process: op.in_process,
            rest_tool: 0,
            leave_xy: 0.0,
            leave_z: 0.0,
            link: op.link,
            area_offset: 0.0,
            area_smooth: 0.0,
            walls_only: false,
            finish_cut: 0.0,
        };
        b.comment("--- facing (bounded by a face) ---");
        // (outward only: the outline grown, its openings as they are)
        if op.outward_only && op.boundary_offset > 0.0 && op.paths.len() > 1 {
            let p = Pocket {
                paths: grow_outline_only(&op.paths, op.boundary_offset),
                ..p
            };
            return path_pocket(b, d, stock, safe, &p, 0.0, None);
        }
        return path_pocket(b, d, stock, safe, &p, op.boundary_offset, None);
    }
    let r = d / 2.0;
    let top = stock.max[2];
    let bottom = top - op.depth;
    // overhang the stock (or the area set) by the tool radius so the edges are cleared (and
    // by the boundary offset: past them, or short of them)
    let g = op.boundary_offset;
    let ([ax0, ax1], [ay0, ay1]) = face_area(stock, op);
    let (x0, x1) = (ax0 - r * 0.5 - g, ax1 + r * 0.5 + g);
    let (y0, y1) = (ay0 + r * 0.5 - g, ay1 - r * 0.5 + g);
    if x1 <= x0 || y1 <= y0 {
        return Err(if op.x_range.is_some() || op.y_range.is_some() {
            format!("facing: the area set (X and Y ranges, boundary offset {g} mm) is narrower than the tool")
        } else {
            format!("facing: a boundary offset of {g} mm leaves nothing of the stock to face")
        });
    }
    b.comment("--- facing ---");
    let stay = op.link == crate::job::Link::StayDown;
    // where a level starts: its first row's start and end, and its first and last rows
    let mut area = [x0, x1, y0, y1];
    for (i, z) in levels(top, bottom, op.step_down).into_iter().enumerate() {
        if crate::budget::over() {
            break;
        }
        // (in-process stock: only where material is left at this level)
        let mut pass = vec![[x0 - r - 1.0, y0], [x0, y0]];
        pass.extend(zigzag_pass([x0, x1, y0, y1], op.stepover * d));
        if let Some(runs) = rest_runs(&pass, z) {
            cut_runs(
                b,
                safe,
                &runs,
                z,
                z + 1.0,
                op.plunge_feed,
                op.feed,
                &mut |b: &mut Builder| enter(b, safe, x0 - r - 1.0, y0, z + 1.0, z, op.plunge_feed),
            );
            continue;
        }
        // (survey item 27) the next level back the way the last one came, from where it ended:
        // out past the stock's edge along the row just faced, down there, and in
        let out = |xa: f64, xb: f64| if xa <= xb { xa - r - 1.0 } else { xa + r + 1.0 };
        if stay && i > 0 {
            if let Some(p) = b.p3 {
                let (xe, ye) = (p[0], p[1]);
                let other = if (xe - x0).abs() < (xe - x1).abs() {
                    x1
                } else {
                    x0
                };
                let far = if (ye - y0).abs() < (ye - y1).abs() {
                    y1
                } else {
                    y0
                };
                area = [xe, other, ye, far];
                b.line3(out(xe, other), ye, p[2], UP, op.feed);
                b.linked = true;
            }
        }
        let [xa, xb, ya, _] = area;
        enter(b, safe, out(xa, xb), ya, z + 1.0, z, op.plunge_feed);
        b.line3(xa, ya, z, UP, op.feed);
        zigzag(b, area, z, op.stepover * d, op.feed);
        if !stay {
            leave(b, safe);
        }
    }
    if stay {
        leave(b, safe);
    }
    Ok(())
}

/// A pocket's levels: from its rim at `top` down; first, where the stock stands above the rim
/// (`over`, a bar on the 4th axis), from there down to the rim.
fn pocket_levels(top: f64, op: &Pocket, over: Option<f64>) -> Vec<f64> {
    let mut zs = match over {
        Some(o) if o > top => levels(o, top, op.step_down),
        _ => Vec::new(),
    };
    zs.extend(levels(top, top - op.depth, op.step_down));
    zs
}

/// `over`: how high the stock stands in the pocket's outline, where that is above its rim.
pub fn pocket(
    b: &mut Builder,
    d: f64,
    stock: &StockBox,
    safe: f64,
    op: &Pocket,
    over: Option<f64>,
) -> Result<(), String> {
    // (K4: the area's options are for a picked or drawn area, cleared by offset loops)
    if (op.walls_only || op.finish_cut > 0.0) && (op.adaptive || op.paths.is_empty()) {
        b.warnings.push(
            "pocket: walls only and the finish cut are for a picked area cleared by offset loops (not adaptive, not a rectangle): left out".into(),
        );
    }
    if (op.area_offset != 0.0 || op.area_smooth > 0.0) && op.paths.is_empty() {
        b.warnings.push(
            "pocket: expand and smooth area are for a picked area (not a rectangle): left out"
                .into(),
        );
    }
    if op.adaptive {
        return adaptive_pocket(b, d, stock, safe, op, over);
    }
    if !op.paths.is_empty() {
        return path_pocket(b, d, stock, safe, op, -leave_xy(), over);
    }
    // (the walls' stock to leave: the tool kept that much further in)
    let r = d / 2.0 + leave_xy();
    let [px0, py0, px1, py1] = op.rect;
    let (x0, x1, y0, y1) = (
        px0.min(px1) + r,
        px0.max(px1) - r,
        py0.min(py1) + r,
        py0.max(py1) - r,
    );
    if op.rect == [0.0; 4] {
        return Err("a pocket needs a rect or closed paths".into());
    }
    if x0 > x1 || y0 > y1 {
        return Err(format!(
            "pocket {:?} is narrower than the {d} mm tool",
            op.rect
        ));
    }
    let top = op.top.unwrap_or(stock.max[2]);
    b.comment("--- pocket ---");
    let stay = op.link == crate::job::Link::StayDown;
    for (i, z) in pocket_levels(top, op, over).into_iter().enumerate() {
        if crate::budget::over() {
            break;
        }
        // (survey item 27) the last level's lap ended over this one's start: down from there
        if stay && i > 0 {
            b.linked = true;
        }
        // in: down along X, back and forth at the ramp's angle (or straight down at the
        // plunge feed), clear, then one finishing lap of the walls
        let z_start = z + op.step_down.max(0.5);
        let way_in = |b: &mut Builder| {
            if op.ramp > 0.0 && x1 - x0 > 1e-6 {
                ramp_in(
                    b,
                    safe,
                    [x0, y0],
                    [x1, y0],
                    z_start,
                    z,
                    op.ramp,
                    op.feed,
                    op.plunge_feed,
                );
            } else {
                enter(b, safe, x0, y0, z_start, z, op.plunge_feed);
            }
        };
        // (in-process stock: only where material is left at this level)
        let mut pass = zigzag_pass([x0, x1, y0, y1], op.stepover * d);
        pass.extend([[x0, y0], [x1, y0], [x1, y1], [x0, y1], [x0, y0]]);
        if let Some(runs) = rest_runs(&pass, z) {
            cut_runs(
                b,
                safe,
                &runs,
                z,
                z_start,
                op.plunge_feed,
                op.feed,
                &mut |b: &mut Builder| way_in(b),
            );
            continue;
        }
        way_in(b);
        zigzag(b, [x0, x1, y0, y1], z, op.stepover * d, op.feed);
        for (x, y) in [(x0, y0), (x1, y0), (x1, y1), (x0, y1), (x0, y0)] {
            b.line3(x, y, z, UP, op.feed);
        }
        if !stay {
            leave(b, safe);
        }
    }
    if stay {
        leave(b, safe);
    }
    Ok(())
}

/// Down from `z_start` to `z` along the line from `a` to `b` and back, at `angle` degrees below
/// the horizontal (fed so the tip falls no faster than `plunge`), ending at `a` at depth.
#[allow(clippy::too_many_arguments)]
pub(super) fn ramp_in(
    bld: &mut Builder,
    safe: f64,
    a: [f64; 2],
    b: [f64; 2],
    z_start: f64,
    z: f64,
    angle: f64,
    feed: f64,
    plunge: f64,
) {
    approach(bld, safe, a[0], a[1], z_start);
    let len = (b[0] - a[0]).dhypot(b[1] - a[1]);
    let drop = len * angle.to_radians().dtan().max(1e-3);
    let mut at = a;
    let mut zz = z_start;
    let mut guard = 0;
    while zz > z + 1e-9 && guard < 10_000 {
        let to = if at == a { b } else { a };
        let next = (zz - drop).max(z);
        // (the last leg partway, where it reaches the depth)
        let frac = if zz - next < drop {
            (zz - next) / drop
        } else {
            1.0
        };
        let p = [
            at[0] + (to[0] - at[0]) * frac,
            at[1] + (to[1] - at[1]) * frac,
        ];
        let f = descent_feed([at[0], at[1], zz], [p[0], p[1], next], feed, plunge, 0.0);
        bld.line3(p[0], p[1], next, UP, f);
        at = if frac < 1.0 { p } else { to };
        zz = next;
        guard += 1;
    }
    // back to the start, at depth
    bld.line3(a[0], a[1], z, UP, feed);
}

/// The unit vector from `a` to `b` (zero when they meet).
fn unit2(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    let l = (b[0] - a[0]).dhypot(b[1] - a[1]);
    if l < 1e-12 {
        [1.0, 0.0]
    } else {
        [(b[0] - a[0]) / l, (b[1] - a[1]) / l]
    }
}

/// Down from `z_start` to `z` along the closed loop `lp` (its last point repeats its first)
/// from its point `s`, at `angle` degrees below the horizontal (fed so the tip falls no faster
/// than `plunge`), round it as often as needed. Returns where it reached the depth: the
/// segment it is on (its first point's index) and the point.
#[allow(clippy::too_many_arguments)]
pub(super) fn ramp_along(
    b: &mut Builder,
    safe: f64,
    lp: &[[f64; 2]],
    s: usize,
    z_start: f64,
    z: f64,
    angle: f64,
    feed: f64,
    plunge: f64,
) -> (usize, [f64; 2]) {
    // (main: the approach as every ramp's, see approach)
    approach(b, safe, lp[s][0], lp[s][1], z_start);
    ramp_down(b, lp, s, z_start, z, angle, feed, plunge)
}

/// [`ramp_along`] from where the tool already is: over `lp[s]` at `z_start`.
#[allow(clippy::too_many_arguments)]
pub(super) fn ramp_down(
    b: &mut Builder,
    lp: &[[f64; 2]],
    s: usize,
    z_start: f64,
    z: f64,
    angle: f64,
    feed: f64,
    plunge: f64,
) -> (usize, [f64; 2]) {
    let n = lp.len() - 1;
    let tan = angle.clamp(0.5, 45.0).to_radians().dtan();
    let (mut k, mut at, mut zz) = (s, lp[s], z_start);
    // (a loop shorter than a hair: nothing to ramp along)
    let perimeter: f64 = (0..n)
        .map(|i| (lp[i + 1][0] - lp[i][0]).dhypot(lp[i + 1][1] - lp[i][1]))
        .sum();
    if perimeter < 1e-3 {
        b.line3(at[0], at[1], z, UP, plunge);
        return (k, at);
    }
    let mut guard = 0;
    while zz > z + 1e-9 && guard < 100_000 {
        let to = lp[(k + 1) % n];
        let seg = (to[0] - at[0]).dhypot(to[1] - at[1]);
        let fall = seg * tan;
        if zz - fall > z {
            let next = [to[0], to[1], zz - fall];
            let f = descent_feed([at[0], at[1], zz], next, feed, plunge, 0.0);
            b.line3(to[0], to[1], zz - fall, UP, f);
            at = to;
            zz -= fall;
            k = (k + 1) % n;
        } else {
            // the depth reached partway along this segment
            let t = if fall > 0.0 { (zz - z) / fall } else { 1.0 };
            let p = [at[0] + (to[0] - at[0]) * t, at[1] + (to[1] - at[1]) * t];
            let f = descent_feed([at[0], at[1], zz], [p[0], p[1], z], feed, plunge, 0.0);
            b.line3(p[0], p[1], z, UP, f);
            at = p;
            zz = z;
        }
        guard += 1;
    }
    (k, at)
}

/// Largest spacing between a shaped pocket's offset loops, in tool diameters (see
/// [`path_pocket`]): a larger stepover is cut at this.
pub const MAX_LOOP_SPACING: f64 = 0.7;
/// Grid spacing of the distance field a shaped pocket is offset on (mm).
pub const POCKET_FIELD_CELL: f64 = 0.05;
/// Offset loops are simplified to within this (mm).
pub const POCKET_LOOP_TOL: f64 = 0.002;

/// The tool-centre loops that clear a shaped pocket at one depth, innermost first: offsets of
/// the outline (and round its islands) at the tool radius, then every `step` deeper in. The
/// last loop of each region is the finishing pass along the walls.
pub fn pocket_loops(
    paths: &[Vec<[f64; 2]>],
    r: f64,
    step: f64,
) -> Result<Vec<Vec<[f64; 2]>>, String> {
    pocket_loops_grown(paths, r, step, 0.0)
}

/// [`pocket_loops`] for the area `grow` mm past the outlines (shrunk when negative): the
/// outermost loop `r - grow` in from them, holes in it smaller by as much.
pub fn pocket_loops_grown(
    paths: &[Vec<[f64; 2]>],
    r: f64,
    step: f64,
    grow: f64,
) -> Result<Vec<Vec<[f64; 2]>>, String> {
    let field = crate::offset::DistanceField::padded(
        paths,
        POCKET_FIELD_CELL,
        f64::INFINITY,
        grow.max(0.0) + if grow > 0.0 { r } else { 0.0 },
    );
    let first = r - grow;
    if field.max() <= first + 1e-6 {
        return Err(format!(
            "the pocket is nowhere wide enough for the {} mm tool",
            2.0 * r
        ));
    }
    Ok(offset_loops(&field, first, r, step)
        .into_iter()
        .map(|(_, l)| l)
        .collect())
}

/// (Kiri:Moto set, K4) [`pocket_loops_grown`] with the walls' lap alone (`walls_only`), or with a
/// finish cut: the lap before the walls' `finish` mm in from it, the rest `step` apart in from
/// there, the walls' lap last.
pub fn area_loops(
    paths: &[Vec<[f64; 2]>],
    r: f64,
    step: f64,
    grow: f64,
    walls_only: bool,
    finish: f64,
) -> Result<Vec<Vec<[f64; 2]>>, String> {
    let field = crate::offset::DistanceField::padded(
        paths,
        POCKET_FIELD_CELL,
        f64::INFINITY,
        grow.max(0.0) + if grow > 0.0 { r } else { 0.0 },
    );
    let first = r - grow;
    if field.max() <= first + 1e-6 {
        return Err(format!(
            "the pocket is nowhere wide enough for the {} mm tool",
            2.0 * r
        ));
    }
    let walls: Vec<Vec<[f64; 2]>> = field
        .loops(first)
        .iter()
        .map(|l| crate::offset::simplify(l, POCKET_LOOP_TOL))
        .filter(|l| l.len() >= 4)
        .collect();
    if walls_only {
        return Ok(walls);
    }
    let mut out: Vec<Vec<[f64; 2]>> = if field.max() > first + finish + 1e-6 {
        offset_loops(&field, first + finish, r, step)
            .into_iter()
            .map(|(_, l)| l)
            .collect()
    } else {
        Vec::new()
    };
    out.extend(walls);
    Ok(out)
}

/// The loops of `field` from `first` in, `step` apart, a tool of radius `r` covers its inside
/// with: each with how far in it is, innermost first.
pub(super) fn offset_loops(
    field: &crate::offset::DistanceField,
    first: f64,
    r: f64,
    step: f64,
) -> Vec<(f64, Vec<[f64; 2]>)> {
    let deepest = field.max();
    let mut levels = Vec::new();
    let mut l = first;
    while l < deepest {
        levels.push(l);
        l += step;
    }
    // the middle (up to `deepest`) must be within reach of the last loop
    if let Some(&last) = levels.last() {
        if deepest - last > 0.9 * r {
            levels.push(deepest - 0.5 * r);
        }
    }
    let mut loops: Vec<(f64, Vec<[f64; 2]>)> = Vec::new();
    for &level in &levels {
        if crate::budget::over() {
            break;
        }
        for lp in field.loops(level) {
            let lp = crate::offset::simplify(&lp, POCKET_LOOP_TOL);
            if lp.len() >= 4 {
                loops.push((level, lp));
            }
        }
    }
    // Ridges between two walls (or a wall and an island) can be less deep than the next
    // level yet out of reach of the last: there, add loops halfway between the levels, kept
    // only where they pass near what is left. Spacing at most 0.7 diameters makes one round
    // enough; up to three are tried.
    for _ in 0..3 {
        let refs: Vec<&[[f64; 2]]> = loops.iter().map(|(_, l)| l.as_slice()).collect();
        let left = field.uncovered(&refs, r);
        if left.is_empty() {
            break;
        }
        let mut have: Vec<f64> = loops.iter().map(|(l, _)| *l).collect();
        have.sort_by(f64::total_cmp);
        have.dedup();
        let mut added = Vec::new();
        for (k, &lo) in have.iter().enumerate() {
            let hi = have.get(k + 1).copied().unwrap_or(deepest);
            if !left.iter().any(|&(_, d)| d > lo && d <= hi) {
                continue;
            }
            let mid = 0.5 * (lo + hi);
            for lp in field.loops(mid) {
                let near = left.iter().any(|&(p, _)| {
                    lp.iter()
                        .any(|q| (q[0] - p[0]).powi(2) + (q[1] - p[1]).powi(2) <= 4.0 * r * r)
                });
                if near {
                    let lp = crate::offset::simplify(&lp, POCKET_LOOP_TOL);
                    if lp.len() >= 4 {
                        added.push((mid, lp));
                    }
                }
            }
        }
        if added.is_empty() {
            break;
        }
        loops.extend(added);
    }
    // innermost first; the walls' laps last
    loops.sort_by(|a, b| b.0.total_cmp(&a.0));
    loops
}

/// One level (at `z`) of a pocket's offset loops, in order: each entered from above at the
/// plunge feed (or down along itself at the ramp's angle) and left to the safe height. `at`:
/// where the last one started; `plunged`: the loops too short to ramp along. `link` (survey item
/// 27): from one loop to the next along the floor, or a hop, where it says so (and then left
/// down: the caller leaves to the safe height at the end).
#[allow(clippy::too_many_arguments)]
pub(super) fn cut_loops(
    b: &mut Builder,
    d: f64,
    safe: f64,
    op: &Pocket,
    loops: &[Vec<[f64; 2]>],
    z: f64,
    at: &mut [f64; 2],
    plunged: &mut usize,
    link: Option<&Linker>,
) {
    // (survey item 48) the loops cut full width (nothing cut beside them yet at this level)
    let share = op.slot_feed.clamp(0.1, 1.0);
    let slots: Vec<Vec<bool>> = if share < 1.0 {
        slot_segments(loops, d)
    } else {
        loops.iter().map(|lp| vec![false; lp.len()]).collect()
    };
    for (i, (lp, slot)) in loops.iter().zip(&slots).enumerate() {
        // (each segment at the slot feed where it is cut full width; the ramp in, where any is)
        let seg_feed = |i: usize| if slot[i] { op.feed * share } else { op.feed };
        let feed = if slot.iter().any(|&f| f) {
            op.feed * share
        } else {
            op.feed
        };
        // start where the last loop ended, as near as the loop allows
        let n = lp.len() - 1;
        let s = (0..n)
            .min_by(|&i, &j| {
                let dd = |k: usize| (lp[k][0] - at[0]).powi(2) + (lp[k][1] - at[1]).powi(2);
                dd(i).total_cmp(&dd(j))
            })
            .filter(|_| at[0].is_finite())
            .unwrap_or(0);
        let start = lp[s];
        let z_start = z + op.step_down.max(0.5);
        // (in-process stock: only where material is left at this level, from the air)
        let from_s: Vec<[f64; 2]> = lp[s..n].iter().chain(&lp[..=s]).copied().collect();
        if let Some(runs) = rest_runs(&from_s, z) {
            cut_runs(
                b,
                safe,
                &runs,
                z,
                z_start,
                op.plunge_feed,
                op.feed,
                &mut |_: &mut Builder| unreachable!("a loop is started in the air"),
            );
            *at = start;
            continue;
        }
        // in: down along the loop itself at the ramp's angle (it stays in the pocket),
        // round it again if one lap is not long enough, then a whole lap at depth from
        // where it got there; or straight down at the plunge feed
        let mut from = (s, start);
        let round: f64 = (0..n)
            .map(|i| (lp[i + 1][0] - lp[i][0]).dhypot(lp[i + 1][1] - lp[i][1]))
            .sum();
        // (survey item 27) from the last loop: along the floor, or a hop over it
        let mut along = false;
        if let (Some(lk), Some(p)) = (link, b.p3) {
            if at[0].is_finite() && p[2] < safe - 1e-9 {
                let a = [p[0], p[1]];
                if (p[2] - z).abs() < 1e-9 && lk.at_depth(a, start, i) {
                    b.line3(start[0], start[1], z, UP, op.feed);
                    along = true;
                } else if !(lk.over(a, start)
                    && hop(
                        b,
                        safe,
                        start[0],
                        start[1],
                        z_start + crate::strategy::HOP,
                        op.feed,
                    ))
                {
                    leave(b, safe);
                }
            }
        }
        if along {
        } else if op.ramp > 0.0 && round < d {
            *plunged += 1;
            enter(b, safe, start[0], start[1], z_start, z, op.plunge_feed);
        } else if op.ramp > 0.0 {
            from = ramp_along(b, safe, lp, s, z_start, z, op.ramp, feed, op.plunge_feed);
        } else {
            enter(b, safe, start[0], start[1], z_start, z, op.plunge_feed);
        }
        let (k0, p0) = from;
        for k in 1..=n {
            let q = lp[(k0 + k) % n];
            b.line3(q[0], q[1], z, UP, seg_feed((k0 + k - 1) % n));
        }
        b.line3(p0[0], p0[1], z, UP, seg_feed(k0));
        if link.is_none() {
            leave(b, safe);
        }
        *at = start;
    }
}

/// (survey item 48) Which segments of a level's loops (in the order they are cut; segment `i`
/// from point `i` to `i + 1`) are cut full width: any of their points (every quarter
/// diameter) farther than 0.75 diameters from every loop cut before.
fn slot_segments(loops: &[Vec<[f64; 2]>], d: f64) -> Vec<Vec<bool>> {
    use std::collections::HashMap;
    let h = (0.25 * d).max(1e-3);
    let near = 0.75 * d;
    let key = |p: [f64; 2]| ((p[0] / d).floor() as i64, (p[1] / d).floor() as i64);
    // each segment's points (its end left to the next)
    let pts = |a: [f64; 2], b: [f64; 2]| -> Vec<[f64; 2]> {
        let l = (b[0] - a[0]).dhypot(b[1] - a[1]);
        let m = ((l / h).ceil() as usize).max(1);
        (0..=m)
            .map(|k| {
                let t = k as f64 / m as f64;
                [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
            })
            .collect()
    };
    let mut grid: HashMap<(i64, i64), Vec<[f64; 2]>> = HashMap::new();
    let mut out = Vec::with_capacity(loops.len());
    for lp in loops {
        let segs: Vec<Vec<[f64; 2]>> = (0..lp.len())
            .map(|i| pts(lp[i], lp[(i + 1) % lp.len()]))
            .collect();
        let far = |p: &[f64; 2]| {
            let (i, j) = key(*p);
            !(i - 1..=i + 1).any(|a| {
                (j - 1..=j + 1).any(|c| {
                    grid.get(&(a, c))
                        .is_some_and(|v| v.iter().any(|q| (q[0] - p[0]).dhypot(q[1] - p[1]) < near))
                })
            })
        };
        out.push(segs.iter().map(|ps| ps.iter().any(far)).collect());
        for p in segs.into_iter().flatten() {
            grid.entry(key(p)).or_default().push(p);
        }
    }
    out
}

/// Whether `p` is inside the closed polygon `poly` (even-odd).
fn point_in_poly(p: [f64; 2], poly: &[[f64; 2]]) -> bool {
    let n = poly.len();
    let mut inside = false;
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        if (a[1] > p[1]) != (b[1] > p[1]) {
            let x = a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]);
            if x > p[0] {
                inside = !inside;
            }
        }
    }
    inside
}

/// A corner sharper than this (its angle on the waste side, degrees) gets a relief; rounder
/// ones (a polygon's arc) none.
const RELIEF_MAX_ANGLE: f64 = 150.0;

/// (survey item 49, Kiri:Moto) Into the sharp corners (on the waste side, `true`: inside the
/// outline) of `outlines` from the tool-centre `loops` (`repeat`: each loop's last point its
/// first): at each corner, the loop's point on its bisector nearest it (the walls' lap) gets an
/// excursion and back (returned: each one's start, far end and `r`): along the bisector until the tool (radius `r`, as far off the walls as
/// the lap is) reaches the corner (`dogbone`), or straight on along the wall it came along as far
/// (`tbone`).
fn corner_reliefs(
    loops: &mut [Vec<[f64; 2]>],
    repeat: bool,
    outlines: &[(Vec<[f64; 2]>, bool)],
    r: f64,
    kind: &str,
) -> Vec<[f64; 5]> {
    let unit = |a: [f64; 2], b: [f64; 2]| -> Option<[f64; 2]> {
        let l = (b[0] - a[0]).dhypot(b[1] - a[1]);
        (l > 1e-9).then(|| [(b[0] - a[0]) / l, (b[1] - a[1]) / l])
    };
    // (loop, its point, the points inserted after it)
    let mut add: Vec<(usize, usize, [[f64; 2]; 2])> = Vec::new();
    for (poly, waste_inside) in outlines {
        let mut poly = poly.clone();
        while poly.len() > 3 && {
            let (a, b) = (poly[0], poly[poly.len() - 1]);
            (a[0] - b[0]).dhypot(a[1] - b[1]) < 1e-9
        } {
            poly.pop();
        }
        let n = poly.len();
        if n < 3 {
            continue;
        }
        let area: f64 = (0..n)
            .map(|i| {
                let (a, b) = (poly[i], poly[(i + 1) % n]);
                a[0] * b[1] - b[0] * a[1]
            })
            .sum();
        let ccw = area > 0.0;
        for i in 0..n {
            let (p, v, q) = (poly[(i + n - 1) % n], poly[i], poly[(i + 1) % n]);
            let (Some(u1), Some(u2)) = (unit(v, p), unit(v, q)) else {
                continue;
            };
            let phi = (u1[0] * u2[0] + u1[1] * u2[1]).clamp(-1.0, 1.0).acos();
            if phi.to_degrees() > RELIEF_MAX_ANGLE || phi.to_degrees() < 5.0 {
                continue;
            }
            // the smaller angle (between the edges) is on the waste side?
            let turn = (v[0] - p[0]) * (q[1] - v[1]) - (v[1] - p[1]) * (q[0] - v[0]);
            let convex = (turn > 0.0) == ccw;
            if convex != *waste_inside {
                continue;
            }
            let Some(s) = unit([0.0, 0.0], [u1[0] + u2[0], u1[1] + u2[1]]) else {
                continue;
            };
            let half = (0.5 * phi).sin();
            // the loops' points on the bisector, out to two radii's corner distance
            let mut best: Option<(f64, usize, usize)> = None;
            for (li, lp) in loops.iter().enumerate() {
                let m = if repeat {
                    lp.len().saturating_sub(1)
                } else {
                    lp.len()
                };
                for (k, c) in lp.iter().take(m).enumerate() {
                    let w = [c[0] - v[0], c[1] - v[1]];
                    let along = w[0] * s[0] + w[1] * s[1];
                    let off = (w[0] * s[1] - w[1] * s[0]).abs();
                    if along <= 0.0 || off > 0.1 || along * half > 2.0 * r {
                        continue;
                    }
                    if best.is_none_or(|(a, _, _)| along < a) {
                        best = Some((along, li, k));
                    }
                }
            }
            let Some((along, li, k)) = best else {
                continue;
            };
            let c = loops[li][k];
            // how far off the walls the lap is (the tool's radius, and what is left)
            let o = along * half;
            if o < 0.5 * r {
                continue;
            }
            let to = if kind == "tbone" {
                let lp = &loops[li];
                let m = if repeat { lp.len() - 1 } else { lp.len() };
                // (the way it came: from the last point back a fifth of the radius off, past the
                // offset loops' small chamfer at a corner)
                let Some(dir) = (1..m)
                    .map(|j| lp[(k + m - j) % m])
                    .find(|q| (q[0] - c[0]).dhypot(q[1] - c[1]) > 0.2 * r)
                    .and_then(|q| unit(q, c))
                else {
                    continue;
                };
                let l = (v[0] - c[0]) * dir[0] + (v[1] - c[1]) * dir[1];
                if l < 1e-3 {
                    continue;
                }
                [c[0] + dir[0] * l, c[1] + dir[1] * l]
            } else {
                let l = along - o;
                [c[0] - s[0] * l, c[1] - s[1] * l]
            };
            add.push((li, k, [to, c]));
        }
    }
    add.sort_by_key(|a| std::cmp::Reverse((a.0, a.1)));
    add.dedup_by(|a, b| a.0 == b.0 && a.1 == b.1);
    let tips = add
        .iter()
        .map(|(_, _, p)| [p[1][0], p[1][1], p[0][0], p[0][1], r])
        .collect();
    for (li, k, pts) in add {
        let lp = &mut loops[li];
        lp.splice(k + 1..k + 1, pts);
    }
    tips
}

/// A pocket of any shape: at each depth, the offset loops from the middle out, each entered
/// from above at the plunge feed and left to the safe height.
fn path_pocket(
    b: &mut Builder,
    d: f64,
    stock: &StockBox,
    safe: f64,
    op: &Pocket,
    grow: f64,
    over: Option<f64>,
) -> Result<(), String> {
    let r = d / 2.0;
    // Offset loops keep their corners sharp, so along a corner's diagonal they are √2 times
    // the spacing apart: more than 0.7 diameters would leave material there.
    let step = (op.stepover * d).clamp(0.01, MAX_LOOP_SPACING * d);
    let mut loops = if op.walls_only || op.finish_cut > 0.0 {
        area_loops(&op.paths, r, step, grow, op.walls_only, op.finish_cut)?
    } else {
        pocket_loops_grown(&op.paths, r, step, grow)?
    };
    // (survey item 49) the walls' laps into the outline's sharp corners (an island's notches)
    if op.corner_relief != "none" {
        let outlines: Vec<(Vec<[f64; 2]>, bool)> = op
            .paths
            .iter()
            .enumerate()
            .map(|(i, p)| {
                // inside an even number of the others: an outline (the waste inside it)
                let depth = op
                    .paths
                    .iter()
                    .enumerate()
                    .filter(|&(j, q)| j != i && !p.is_empty() && point_in_poly(p[0], q))
                    .count();
                (p.clone(), depth % 2 == 0)
            })
            .collect();
        let tips = corner_reliefs(&mut loops, true, &outlines, r, &op.corner_relief);
        b.reliefs.extend(tips);
    }
    let top = op.top.unwrap_or(stock.max[2]);
    b.comment("--- pocket (outline) ---");
    let mut at = [f64::NAN; 2];
    // loops too short to ramp along (round less than the tool's diameter): plunged
    let mut plunged = 0usize;
    let link = (op.link == crate::job::Link::StayDown)
        .then(|| {
            Linker::new(
                &op.paths,
                &loops,
                r - grow,
                (op.stepover * d).clamp(0.01, MAX_LOOP_SPACING * d),
            )
        })
        .flatten();
    for z in pocket_levels(top, op, over) {
        if crate::budget::over() {
            break;
        }
        cut_loops(
            b,
            d,
            safe,
            op,
            &loops,
            z,
            &mut at,
            &mut plunged,
            link.as_ref(),
        );
    }
    if link.is_some() {
        leave(b, safe);
    }
    if plunged > 0 {
        b.warnings.push(format!(
            "pocket: {plunged} loop(s) too short to ramp along (round less than the {d} mm tool): plunged at the plunge feed"
        ));
    }
    Ok(())
}

/// (survey item 43) 2D rest machining: what a flat tool `rest_d` across, clearing the same
/// pocket, could not reach (where no circle of its size inside the outline covers: the corners
/// and slots narrower than it), cut with this one (`d`) along its own offset loops, only the
/// stretches whose tool reaches that, level by level. Each stretch is entered at the plunge
/// feed (it starts beside what the bigger tool cleared).
#[allow(clippy::too_many_arguments)]
pub fn rest_pocket(
    b: &mut Builder,
    d: f64,
    rest_d: f64,
    stock: &StockBox,
    safe: f64,
    op: &Pocket,
    over: Option<f64>,
) -> Result<(), String> {
    use crate::strategy::adaptive::{distance, Grid};
    let paths: Vec<Vec<[f64; 2]>> = if !op.paths.is_empty() {
        op.paths.clone()
    } else if op.rect != [0.0; 4] {
        let [x0, y0, x1, y1] = op.rect;
        vec![vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1], [x0, y0]]]
    } else {
        return Err("a pocket needs a rect or closed paths".into());
    };
    let r = d / 2.0 + leave_xy();
    let big = rest_d / 2.0 + leave_xy();
    let field = crate::offset::DistanceField::padded(&paths, POCKET_FIELD_CELL, f64::INFINITY, 0.0);
    let g = Grid {
        x0: field.x0,
        y0: field.y0,
        h: field.h,
        nx: field.nx,
        ny: field.ny,
    };
    // where the big tool's centre could go, and what its edge covered from there (the chamfer
    // distance is never under the true one: a cell called covered is)
    let centres: Vec<bool> = field.d.iter().map(|&v| v >= big).collect();
    let to_centre = distance(&g, &centres);
    let rest: Vec<bool> = field
        .d
        .iter()
        .zip(&to_centre)
        .map(|(&v, &c)| v > 0.0 && c > big)
        .collect();
    let to_rest = distance(&g, &rest);
    let near = |p: [f64; 2]| -> bool {
        let i = (((p[0] - g.x0) / g.h).round().max(0.0) as usize).min(g.nx - 1);
        let j = (((p[1] - g.y0) / g.h).round().max(0.0) as usize).min(g.ny - 1);
        // (half a cell more: the cell's centre against the point)
        to_rest[j * g.nx + i] <= r + g.h
    };
    let loops = pocket_loops_grown(
        &paths,
        r,
        (op.stepover * d).clamp(0.01, MAX_LOOP_SPACING * d),
        0.0,
    )?;
    // each loop resampled, cut into the stretches near the rest
    let sample = (0.5 * g.h).max(0.02);
    let mut pieces: Vec<Vec<[f64; 2]>> = Vec::new();
    for lp in &loops {
        if lp.len() < 2 {
            continue;
        }
        let mut pts: Vec<[f64; 2]> = Vec::new();
        for k in 0..lp.len() - 1 {
            let (a, c) = (lp[k], lp[k + 1]);
            let n = (((c[0] - a[0]).dhypot(c[1] - a[1]) / sample).ceil() as usize).max(1);
            for t in 0..n {
                let f = t as f64 / n as f64;
                pts.push([a[0] + (c[0] - a[0]) * f, a[1] + (c[1] - a[1]) * f]);
            }
        }
        pts.push(*lp.last().unwrap());
        // (a closed loop: start where it is away from the rest, so a stretch is not split)
        let closed = lp.len() > 2
            && (lp[0][0] - lp[lp.len() - 1][0]).abs() < 1e-9
            && (lp[0][1] - lp[lp.len() - 1][1]).abs() < 1e-9;
        if closed {
            if let Some(s) = pts.iter().position(|&p| !near(p)) {
                pts.pop();
                pts.rotate_left(s);
                pts.push(pts[0]);
            }
        }
        let mut cur: Vec<[f64; 2]> = Vec::new();
        for p in pts {
            if near(p) {
                cur.push(p);
            } else if !cur.is_empty() {
                pieces.push(std::mem::take(&mut cur));
            }
        }
        if !cur.is_empty() {
            pieces.push(cur);
        }
    }
    let top = op.top.unwrap_or(stock.max[2]);
    b.comment(format!("--- pocket (rest of a {rest_d} mm tool) ---"));
    if pieces.is_empty() {
        return Ok(());
    }
    for z in pocket_levels(top, op, over) {
        if crate::budget::over() {
            break;
        }
        for pc in &pieces {
            enter(
                b,
                safe,
                pc[0][0],
                pc[0][1],
                z + op.step_down.max(0.5),
                z,
                op.plunge_feed,
            );
            for q in &pc[1..] {
                b.line3(q[0], q[1], z, UP, op.feed);
            }
            leave(b, safe);
        }
    }
    Ok(())
}

/// The most pecks a hole may take: a peck smaller than its depth over this is refused.
pub const MAX_PECKS: f64 = 10_000.0;

/// Drill `op`'s holes, pecking. With `canned`, the operation's marker also carries them as a
/// drilling cycle, for a post that writes canned cycles (the moves stay: the simulation and
/// every other check use them). A peck of 0 is no pecking: the hole in one pass, to its depth
/// (a project file, the command line or the API can set it; the form's least is 0.01, and a
/// peck of 0 never finished planning). A negative peck, or not a number, is refused.
/// `over`: for each of `op.points`, how high the stock stands there when that is above the top:
/// pecked from there.
pub fn drill(
    b: &mut Builder,
    stock: &StockBox,
    safe: f64,
    op: &Drill,
    canned: bool,
    over: &[Option<f64>],
) -> Result<(), String> {
    if !op.peck.is_finite() || op.peck < 0.0 {
        return Err(format!(
            "drill: its peck must be 0 (one pass, no pecking) or more, not {}",
            op.peck
        ));
    }
    if op.peck > 0.0 && op.depth / op.peck > MAX_PECKS {
        return Err(format!(
            "drill: a peck of {} mm takes over {MAX_PECKS} pecks to the depth {} mm: use a larger peck, or 0 for one pass",
            op.peck, op.depth
        ));
    }
    if !(op.mark.is_finite() && op.mark >= 0.0 && op.dwell.is_finite() && op.dwell >= 0.0) {
        return Err(format!(
            "drill: mark ({}) and dwell ({}) must be 0 or more",
            op.mark, op.dwell
        ));
    }
    let top = op.top.unwrap_or(stock.max[2]);
    // (K7) mark only: a spot that deep, in one pass
    let marking = op.mark > 0.0;
    let bottom = top - if marking { op.mark } else { op.depth };
    let dwell = (op.dwell > 0.0).then_some(op.dwell);
    let points = if op.order == "shortest" {
        let from = b.p3.map(|p| [p[0], p[1]]);
        shortest_order(&op.points, from)
    } else {
        op.points.clone()
    };
    // (no pecking: the whole depth at once)
    let peck = if op.peck > 0.0 && !marking {
        op.peck
    } else {
        f64::INFINITY
    };
    let cycle_peck = (!marking && op.peck > 1e-9 && op.peck < op.depth - 1e-9).then_some(op.peck);
    // (chip breaking: the moves, not G83)
    let canned = canned && op.chip_break <= 0.0;
    // (a dwell with pecks: G83 has none, so the moves)
    if canned && !points.is_empty() && !(cycle_peck.is_some() && dwell.is_some()) {
        // (its operation's mark: before the tool change, when it changes the tool; the last move
        // only, a drill first with its tool lost the cycle)
        if let Some(cycle) = b.moves.iter_mut().rev().find_map(|m| match m {
            crate::Move::Operation { cycle, .. } => Some(cycle),
            _ => None,
        }) {
            *cycle = Some(Box::new(crate::toolpath::DrillCycle {
                points: points.clone(),
                bottom,
                r: top + op.retract,
                peck: cycle_peck,
                feed: op.feed,
                safe,
                dwell,
            }));
        }
    }
    b.comment("--- drilling ---");
    // (the operations before it having cut the material down: the pecks start there)
    for &[x, y] in &points {
        let i = op.points.iter().position(|p| *p == [x, y]);
        let over = i.and_then(|i| over.get(i).copied().flatten());
        let from = material_top(over.map_or(top, |z| z.max(top)));
        b.rapid3(None, None, Some(safe));
        b.rapid3(Some(x), Some(y), None);
        b.rapid3(None, None, Some(from + op.retract));
        // peck: feed down a peck, rapid back out, rapid down to just above the last depth
        // (chip breaking: back up only the chip break's height, out at the bottom)
        let mut z = from;
        while z > bottom + 1e-9 {
            // (a mark is one pass from its top; the stock standing over that is pecked through)
            let next = if marking && op.peck > 0.0 && z > top + 1e-9 {
                (z - op.peck).max(top)
            } else {
                (z - peck).max(bottom)
            };
            // (always deeper: a peck too small to move z is the last one, to the bottom)
            let next = if next < z { next } else { bottom };
            b.line3(x, y, next, UP, op.feed);
            if op.chip_break > 0.0 && next > bottom + 1e-9 {
                b.rapid3(None, None, Some(next + op.chip_break));
                z = next;
                continue;
            }
            if next <= bottom + 1e-9 {
                if let Some(s) = dwell {
                    b.dwell(s);
                }
            }
            b.rapid3(None, None, Some(from + op.retract));
            if next > bottom + 1e-9 {
                b.rapid3(None, None, Some(next + 0.2));
            }
            z = next;
        }
        b.rapid3(None, None, Some(safe));
    }
    Ok(())
}

/// Whether a closed polygon's edges cross (any two not side by side).
pub(super) fn crosses_itself(p: &[[f64; 2]]) -> bool {
    let n = p.len();
    let cross = |a: [f64; 2], b: [f64; 2], c: [f64; 2]| {
        (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
    };
    let lo = |a: [f64; 2], b: [f64; 2]| [a[0].min(b[0]), a[1].min(b[1])];
    let hi = |a: [f64; 2], b: [f64; 2]| [a[0].max(b[0]), a[1].max(b[1])];
    for i in 0..n {
        let (a, b) = (p[i], p[(i + 1) % n]);
        let (la, ha) = (lo(a, b), hi(a, b));
        for j in i + 2..n {
            if i == 0 && j == n - 1 {
                continue;
            }
            let (c, d) = (p[j], p[(j + 1) % n]);
            let (lc, hc) = (lo(c, d), hi(c, d));
            if lc[0] > ha[0] || la[0] > hc[0] || lc[1] > ha[1] || la[1] > hc[1] {
                continue;
            }
            let (d1, d2) = (cross(a, b, c), cross(a, b, d));
            let (d3, d4) = (cross(c, d, a), cross(c, d, b));
            if ((d1 > 0.0) != (d2 > 0.0)) && ((d3 > 0.0) != (d4 > 0.0)) {
                return true;
            }
        }
    }
    false
}

/// The loop `dist` from a closed polygon (out when positive), as the distance from it reaches
/// that much on a fine grid: round a convex corner an arc, into a corner tighter than `dist` only
/// as far as it fits. The largest loop, None if there is none (an outline smaller than that).
pub(super) fn offset_traced(src: &[[f64; 2]], dist: f64) -> Option<Vec<[f64; 2]>> {
    let mut closed = src.to_vec();
    closed.push(src[0]);
    let h = 0.02;
    let field =
        crate::offset::DistanceField::padded(&[closed], h, f64::INFINITY, dist.max(0.0) + 4.0 * h);
    // (inside the outline positive)
    let best = field
        .loops(-dist)
        .into_iter()
        .map(|l| {
            let a = (0..l.len())
                .map(|i| {
                    let (p, q) = (l[i], l[(i + 1) % l.len()]);
                    p[0] * q[1] - q[0] * p[1]
                })
                .sum::<f64>()
                .abs();
            (a, l)
        })
        .max_by(|a, b| a.0.total_cmp(&b.0))?
        .1;
    let mut l = crate::offset::simplify(&best, 0.001);
    while l.len() > 3 && l.first() == l.last() {
        l.pop();
    }
    (l.len() >= 3).then_some(l)
}

/// (survey item 34) `points` in a short order: nearest first from `from` (or the first point),
/// then 2-opt (a stretch of the order reversed wherever that shortens it) until nothing more
/// does, at most 50 rounds; up to 3000 points (more: nearest first only).
pub fn shortest_order(points: &[[f64; 2]], from: Option<[f64; 2]>) -> Vec<[f64; 2]> {
    let n = points.len();
    if n < 3 {
        return points.to_vec();
    }
    let d = |a: [f64; 2], c: [f64; 2]| (a[0] - c[0]).dhypot(a[1] - c[1]);
    let mut left: Vec<[f64; 2]> = points.to_vec();
    let mut at = from.unwrap_or(points[0]);
    let mut out = Vec::with_capacity(n);
    while !left.is_empty() {
        let k = (0..left.len())
            .min_by(|&i, &j| d(at, left[i]).total_cmp(&d(at, left[j])))
            .unwrap();
        at = left.swap_remove(k);
        out.push(at);
    }
    if n > 3000 {
        return out;
    }
    // (the start fixed where the tool is: the path from it, open at the end)
    let start = from;
    let prev = |o: &[[f64; 2]], i: usize| if i == 0 { start } else { Some(o[i - 1]) };
    for _ in 0..50 {
        let mut better = false;
        for i in 0..n - 1 {
            for j in i + 1..n {
                // reverse out[i..=j]: the edges (i-1, i) and (j, j+1) become (i-1, j), (i, j+1)
                let a = prev(&out, i);
                let next = out.get(j + 1).copied();
                let old = a.map_or(0.0, |a| d(a, out[i])) + next.map_or(0.0, |c| d(out[j], c));
                let new = a.map_or(0.0, |a| d(a, out[j])) + next.map_or(0.0, |c| d(out[i], c));
                if new < old - 1e-9 {
                    out[i..=j].reverse();
                    better = true;
                }
            }
        }
        if !better {
            break;
        }
    }
    out
}

/// Offset a closed polygon by `dist` (outward for a counter-clockwise polygon when positive),
/// joining edges with miters.
pub fn offset_polygon(path: &[[f64; 2]], dist: f64) -> Vec<[f64; 2]> {
    offset_polygon_corners(path, dist, false)
}

/// [`offset_polygon`]; with `round`, (survey item 26) the corners it goes round (where the two
/// offset edges part) as an arc about the corner at `dist`, points 0.002 mm of chord apart at
/// most, instead of out to where the edges meet.
pub fn offset_polygon_corners(path: &[[f64; 2]], dist: f64, round: bool) -> Vec<[f64; 2]> {
    let n = path.len();
    let area: f64 = (0..n)
        .map(|i| {
            let (a, b) = (path[i], path[(i + 1) % n]);
            a[0] * b[1] - b[0] * a[1]
        })
        .sum::<f64>()
        / 2.0;
    let s = if area >= 0.0 { dist } else { -dist }; // outward for either winding
    let lines: Vec<([f64; 2], [f64; 2])> = (0..n)
        .map(|i| {
            let (a, b) = (path[i], path[(i + 1) % n]);
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let l = dx.dhypot(dy).max(1e-12);
            let nrm = [dy / l * s, -dx / l * s]; // right-hand normal = outward for CCW
            ([a[0] + nrm[0], a[1] + nrm[1]], [dx, dy])
        })
        .collect();
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let (p1, d1) = lines[(i + n - 1) % n];
        let (p2, d2) = lines[i];
        let den = d1[0] * d2[1] - d1[1] * d2[0];
        // (the edges part where the corner turns towards the offset's side)
        if round && den * s > 1e-12 {
            let c = path[i];
            let e1 = [p1[0] + d1[0], p1[1] + d1[1]];
            let (a0, a1) = (
                (e1[1] - c[1]).datan2(e1[0] - c[0]),
                (p2[1] - c[1]).datan2(p2[0] - c[0]),
            );
            let mut sweep = a1 - a0;
            // (the short way round, the way the polygon turns)
            while sweep > std::f64::consts::PI {
                sweep -= std::f64::consts::TAU;
            }
            while sweep < -std::f64::consts::PI {
                sweep += std::f64::consts::TAU;
            }
            let rr = dist.abs();
            let step = 2.0 * (1.0 - 0.002 / rr.max(0.002)).clamp(-1.0, 1.0).dacos();
            let k = ((sweep.abs() / step.max(1e-3)).ceil() as usize).max(1);
            for m in 0..=k {
                let t = a0 + sweep * m as f64 / k as f64;
                out.push([c[0] + rr * t.dcos(), c[1] + rr * t.dsin()]);
            }
        } else if den.abs() < 1e-12 {
            out.push(p2);
        } else {
            let t = ((p2[0] - p1[0]) * d2[1] - (p2[1] - p1[1]) * d2[0]) / den;
            out.push([p1[0] + t * d1[0], p1[1] + t * d1[1]]);
        }
    }
    out
}

/// `clear`: the stock beside the contour, for an operation that clears it (`clear_width`,
/// `clear_rest`): each level's passes before the contour's own.
pub fn contour(
    b: &mut Builder,
    d: f64,
    stock: &StockBox,
    safe: f64,
    op: &Contour,
    clear: Option<&mut super::contour_clear::Clearing>,
) -> Result<(), String> {
    // (survey item 28) ramps, several passes, a finishing pass, an open path: its own planner;
    // none of them set, the contour as it was
    if super::contour_walls::wanted(op) {
        return super::contour_walls::contour_walls(b, d, stock, safe, op, clear);
    }
    if op.path.len() < 3 {
        return Err("contour needs a closed path of at least 3 points".into());
    }
    let r = d / 2.0;
    // a closed path may repeat its first point at the end (picked loops do): offset without
    // it, or the zero-length edge there sends the tool back onto the outline
    let mut src = op.path.clone();
    while src.len() > 3 && {
        let (a, b) = (src[0], src[src.len() - 1]);
        (a[0] - b[0]).dhypot(a[1] - b[1]) < 1e-9
    } {
        src.pop();
    }
    // (the outline as written: where tabs placed by hand are measured along)
    let src0 = src.clone();
    // (and the boundary offset: out from the outline when positive, whichever side)
    let lv = leave_xy();
    let g = op.boundary_offset
        + match op.side.as_str() {
            "outside" => lv,
            "inside" => -lv,
            _ => 0.0,
        };
    let round = op.corners == "round";
    let out = match op.side.as_str() {
        "outside" => r + g,
        "inside" => -r + g,
        _ => g,
    };
    let mut path = if out == 0.0 {
        src
    } else {
        let p = offset_polygon_corners(&src, out, round);
        // (Mar's Gridfinity bin, 2026-12-14) round a corner of short edges tighter than the move,
        // the edges moved over cross the wrong way and the path loops back into the part: then
        // the loop that far from the outline, traced on a fine grid
        if crosses_itself(&p) {
            offset_traced(&src, out).ok_or("contour: the outline is too small for the tool")?
        } else {
            p
        }
    };
    // Climb milling, spindle clockwise, keeps the wall it cuts on the tool's right: round an
    // outline (outside, or on it) clockwise, round a hole counter-clockwise (as a bore).
    // Conventional: the other way.
    let area: f64 = (0..path.len())
        .map(|i| {
            let (a, b) = (path[i], path[(i + 1) % path.len()]);
            a[0] * b[1] - b[0] * a[1]
        })
        .sum();
    let climb = op.direction.as_deref() != Some("conventional");
    let want_ccw = (op.side == "inside") == climb;
    if (area > 0.0) != want_ccw {
        path.reverse();
    }
    // (survey item 49) into the outline's sharp corners on the waste side
    if op.corner_relief != "none" && op.side != "on" {
        let mut one = [path];
        let tips = corner_reliefs(
            &mut one,
            false,
            &[(src0.clone(), op.side == "inside")],
            r,
            &op.corner_relief,
        );
        b.reliefs.extend(tips);
        let [p] = one;
        path = p;
    }
    // with leads: start in the middle of the longest edge, so the arcs lie along a straight
    // wall (from a corner, the lead-in's start would be past the next wall)
    if op.lead_in > 0.0 || op.lead_out > 0.0 {
        let n = path.len();
        let k = (0..n)
            .max_by(|&i, &j| {
                let l = |i: usize| {
                    let (a, b) = (path[i], path[(i + 1) % n]);
                    (b[0] - a[0]).dhypot(b[1] - a[1])
                };
                l(i).total_cmp(&l(j))
            })
            .unwrap_or(0);
        let (a, b) = (path[k], path[(k + 1) % n]);
        let mid = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
        let mut rotated = vec![mid];
        rotated.extend((1..=n).map(|i| path[(k + i) % n]));
        path = rotated;
    }
    let top = op.top.unwrap_or(stock.max[2]);
    let bottom = top - op.depth;
    // tabs: the last levels go over them, at the tab's top, for the tab's length plus the tool
    let tab_top = bottom + op.tab_height;
    let mut tabs = if op.tab_place == "auto" {
        auto_tab_spans(
            &path,
            op.tabs,
            op.tab_width + d,
            d.max(op.lead_in.max(op.lead_out) * 2.0),
            d / 2.0,
        )
    } else {
        tab_spans(&path, op.tabs, op.tab_width + d)
    };
    tabs.extend(placed_spans(&src0, &path, &op.tab_at, op.tab_width + d));
    // (Kiri:Moto set, K8) the setup's tabs: where the path passes nearest each (within the tool
    // and the offset from the part's edge)
    tabs.extend(super::outline::tab_spans(
        &path,
        &op.tab_points,
        op.tab_width + d,
        r + g.abs() + d + 1.0,
    ));
    let mut zs = levels(top, bottom, op.step_down);
    if !tabs.is_empty() && tab_top < top && !zs.iter().any(|z| (z - tab_top).abs() < 1e-6) {
        // a level at the tabs' top, so the cut above them is a whole one
        zs.push(tab_top);
        zs.sort_by(|a, b| b.total_cmp(a));
    }
    // the stock beside it cleared first at each level (with tabs, down to their top: what they
    // hold the part to is the stock left there)
    let floor = if tabs.is_empty() { bottom } else { tab_top };
    let mut clear = clear.and_then(|c| c.start(b, op, 0.0, floor));
    b.comment(if tabs.is_empty() {
        "--- contour ---"
    } else {
        "--- contour (with tabs) ---"
    });
    // the leads: quarter arcs on the waste side (away from the part: outside an outline,
    // inside a hole), tangent to the contour where it starts and ends
    let ccw = (0..path.len())
        .map(|i| {
            let (a, b) = (path[i], path[(i + 1) % path.len()]);
            a[0] * b[1] - b[0] * a[1]
        })
        .sum::<f64>()
        > 0.0;
    let waste_left = (op.side == "inside") == ccw;
    let unit = |a: [f64; 2], b: [f64; 2]| {
        let l = (b[0] - a[0]).dhypot(b[1] - a[1]).max(1e-12);
        [(b[0] - a[0]) / l, (b[1] - a[1]) / l]
    };
    let side = |t: [f64; 2]| {
        if waste_left {
            [-t[1], t[0]]
        } else {
            [t[1], -t[0]]
        }
    };
    let p0 = path[0];
    let t_in = unit(p0, path[1]);
    let t_out = unit(path[path.len() - 1], p0);
    const ARC: usize = 8;
    let arc_in: Vec<[f64; 2]> = if op.lead_in > 0.0 {
        let (n, r) = (side(t_in), op.lead_in);
        let c = [p0[0] + n[0] * r, p0[1] + n[1] * r];
        (0..=ARC)
            .map(|k| {
                let th = std::f64::consts::FRAC_PI_2 * k as f64 / ARC as f64;
                let (cs, sn) = (th.dcos(), th.dsin());
                [
                    c[0] - r * (cs * t_in[0] + sn * n[0]),
                    c[1] - r * (cs * t_in[1] + sn * n[1]),
                ]
            })
            .collect()
    } else {
        Vec::new()
    };
    let arc_out: Vec<[f64; 2]> = if op.lead_out > 0.0 {
        let (n, r) = (side(t_out), op.lead_out);
        let c = [p0[0] + n[0] * r, p0[1] + n[1] * r];
        (1..=ARC)
            .map(|k| {
                let th = std::f64::consts::FRAC_PI_2 * k as f64 / ARC as f64;
                let (cs, sn) = (th.dcos(), th.dsin());
                [
                    c[0] + r * (-cs * n[0] + sn * t_out[0]),
                    c[1] + r * (-cs * n[1] + sn * t_out[1]),
                ]
            })
            .collect()
    } else {
        Vec::new()
    };
    // spiral: one ramp round and round from the top down to the bottom (with tabs: their top),
    // at most a step down a lap, then a lap there; the levels below the tabs' top as before
    let spiral_to = if tabs.is_empty() {
        bottom
    } else {
        tab_top.max(bottom)
    };
    // (survey item 48) the feed round the contour, cut full width (a slot)
    let lap_feed = op.feed * op.slot_feed.clamp(0.1, 1.0);
    if op.spiral && spiral_to < top - 1e-9 {
        // (one ramp from the top to the bottom: all of the clearing before it)
        if let Some(c) = &mut clear {
            for &z in zs.iter().filter(|&&z| z >= spiral_to - 1e-9) {
                c.level(b, safe, z);
            }
        }
        let [x, y] = arc_in.first().copied().unwrap_or(p0);
        enter(
            b,
            safe,
            x,
            y,
            top + op.step_down.max(0.5),
            top,
            op.plunge_feed,
        );
        for q in arc_in.iter().skip(1) {
            b.line3(q[0], q[1], top, UP, op.feed);
        }
        let ring: Vec<[f64; 2]> = path
            .iter()
            .skip(1)
            .chain(std::iter::once(&path[0]))
            .copied()
            .collect();
        let lap: f64 = (0..path.len())
            .map(|i| {
                let (a, c) = (path[i], path[(i + 1) % path.len()]);
                (c[0] - a[0]).dhypot(c[1] - a[1])
            })
            .sum::<f64>()
            .max(1e-9);
        let laps = ((top - spiral_to) / op.step_down - 1e-9).ceil().max(1.0) as usize;
        let drop = (top - spiral_to) / (laps as f64 * lap);
        let mut gone = 0.0;
        let mut at = p0;
        for _ in 0..laps {
            for &q in &ring {
                gone += (q[0] - at[0]).dhypot(q[1] - at[1]);
                at = q;
                b.line3(q[0], q[1], (top - gone * drop).max(spiral_to), UP, lap_feed);
            }
        }
        // the last lap flat, at the bottom
        for &q in &ring {
            b.line3(q[0], q[1], spiral_to, UP, lap_feed);
        }
        for q in &arc_out {
            b.line3(q[0], q[1], spiral_to, UP, op.feed);
        }
        leave(b, safe);
        zs.retain(|&z| z < spiral_to - 1e-9);
    }
    let stay = op.link == crate::job::Link::StayDown;
    for (i, z) in zs.into_iter().enumerate() {
        if crate::budget::over() {
            break;
        }
        let cleared = clear.as_mut().is_some_and(|c| c.level(b, safe, z));
        let [x, y] = arc_in.first().copied().unwrap_or(p0);
        // (survey item 27) the next level from the last: straight down in the cut (it ended
        // where this one starts), or with leads, a hop over the stock from the lead-out
        if stay && i > 0 && !cleared {
            if arc_in.is_empty() && arc_out.is_empty() {
                b.linked = true;
            } else {
                hop(
                    b,
                    safe,
                    x,
                    y,
                    stock.max[2].max(top) + crate::strategy::HOP,
                    op.feed,
                );
            }
        }
        // down beside the contour (on the waste side) and in along the arc, or onto it
        enter(b, safe, x, y, z + op.step_down.max(0.5), z, op.plunge_feed);
        for q in arc_in.iter().skip(1) {
            b.line3(q[0], q[1], z, UP, op.feed);
        }
        if z >= tab_top - 1e-9 || tabs.is_empty() {
            for p in path.iter().skip(1).chain(std::iter::once(&path[0])) {
                b.line3(p[0], p[1], z, UP, lap_feed);
            }
        } else {
            contour_with_tabs(b, &path, &tabs, z, tab_top, op);
        }
        // off along the arc (at the tab's top if it ended over one)
        let zo = b.p3.map_or(z, |p| p[2]);
        for q in &arc_out {
            b.line3(q[0], q[1], zo, UP, op.feed);
        }
        if !stay {
            leave(b, safe);
        }
    }
    if stay {
        leave(b, safe);
    }
    Ok(())
}

/// Where tabs go along a closed path: `n` spans of `len` (arc length from the path's first
/// point), evenly spaced, each centred half a spacing in (none when the path is too short).
pub(super) fn tab_spans(path: &[[f64; 2]], n: u32, len: f64) -> Vec<(f64, f64)> {
    if n == 0 || path.len() < 2 {
        return Vec::new();
    }
    let total: f64 = (0..path.len())
        .map(|i| {
            let (a, b) = (path[i], path[(i + 1) % path.len()]);
            (b[0] - a[0]).dhypot(b[1] - a[1])
        })
        .sum();
    let gap = total / n as f64;
    if len >= gap * 0.8 {
        return Vec::new();
    }
    (0..n)
        .map(|k| {
            let c = gap * (k as f64 + 0.5);
            (c - len / 2.0, c + len / 2.0)
        })
        .collect()
}

/// (survey item 31) [`tab_spans`]' tabs each moved to the nearest place (to 0.1 mm of arc) where
/// it is clear by `len / 2` of every corner (vertices turning, a millimetre apart at most,
/// more than 20 degrees in all within `len` of arc: a sharp corner, or a tool's offset arc round
/// one; not a long curve) by `len / 2 + pad` (the tool's radius: a sharp corner of the tool's
/// path is that far past the part's corner), of the start (where the cut comes down and the
/// leads are) by `len / 2 + start`, and of the tabs placed before it by `len`; where none is,
/// as it was.
pub(super) fn auto_tab_spans(
    path: &[[f64; 2]],
    n: u32,
    len: f64,
    start: f64,
    pad: f64,
) -> Vec<(f64, f64)> {
    let even = tab_spans(path, n, len);
    if even.is_empty() {
        return even;
    }
    let m = path.len();
    let seg = |i: usize| {
        let (a, b) = (path[i], path[(i + 1) % m]);
        (b[0] - a[0]).dhypot(b[1] - a[1])
    };
    let total: f64 = (0..m).map(seg).sum();
    // each vertex's arc length and turn (degrees)
    let mut at = Vec::with_capacity(m);
    let mut s = 0.0;
    for i in 0..m {
        let (p, a, b) = (path[(i + m - 1) % m], path[i], path[(i + 1) % m]);
        let (u, v) = ([a[0] - p[0], a[1] - p[1]], [b[0] - a[0], b[1] - a[1]]);
        let (lu, lv) = (u[0].dhypot(u[1]), v[0].dhypot(v[1]));
        let turn = if lu > 1e-9 && lv > 1e-9 {
            ((u[0] * v[0] + u[1] * v[1]) / (lu * lv))
                .clamp(-1.0, 1.0)
                .dacos()
                .to_degrees()
        } else {
            0.0
        };
        at.push((s, turn));
        s += seg(i);
    }
    // the corners: runs of turning vertices (spans of arc)
    let mut corners: Vec<(f64, f64)> = Vec::new();
    let mut run: Option<(f64, f64, f64)> = None;
    for &(sv, t) in &at {
        if t < 2.0 {
            continue;
        }
        run = match run {
            Some((a, e, sum)) if sv - e <= 1.0 => Some((a, sv, sum + t)),
            Some((a, e, sum)) => {
                if sum > 20.0 && e - a <= len {
                    corners.push((a, e));
                }
                Some((sv, sv, t))
            }
            None => Some((sv, sv, t)),
        };
    }
    if let Some((a, e, sum)) = run {
        if sum > 20.0 && e - a <= len {
            corners.push((a, e));
        }
    }
    let gap = |a: f64, b: f64| {
        let d = (a - b).rem_euclid(total);
        d.min(total - d)
    };
    let off = |c: f64, (a, e): (f64, f64)| {
        if c >= a && c <= e {
            0.0
        } else {
            gap(c, a).min(gap(c, e))
        }
    };
    let mut placed: Vec<f64> = Vec::new();
    for &(a, b) in &even {
        let c0 = 0.5 * (a + b);
        let ok = |c: f64| {
            corners.iter().all(|&k| off(c, k) >= len / 2.0 + pad)
                && gap(c, 0.0) >= len / 2.0 + start
                && placed.iter().all(|&q| gap(c, q) >= len)
        };
        let steps = (0.5 * total / 0.1).ceil() as usize;
        let found = (0..=steps).find_map(|k| {
            let d = k as f64 * 0.1;
            [c0 + d, c0 - d]
                .into_iter()
                .map(|c| c.rem_euclid(total))
                .find(|&c| ok(c))
        });
        placed.push(found.unwrap_or(c0));
    }
    placed
        .into_iter()
        .map(|c| (c - len / 2.0, c + len / 2.0))
        .collect()
}

/// Arc length along a closed path to its point nearest `q`.
fn arc_of(path: &[[f64; 2]], q: [f64; 2]) -> f64 {
    let n = path.len();
    let (mut best, mut at, mut s) = (f64::INFINITY, 0.0, 0.0);
    for i in 0..n {
        let (a, b) = (path[i], path[(i + 1) % n]);
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l2 = dx * dx + dy * dy;
        let t = if l2 > 0.0 {
            (((q[0] - a[0]) * dx + (q[1] - a[1]) * dy) / l2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let p = [a[0] + dx * t, a[1] + dy * t];
        let d = (p[0] - q[0]).dhypot(p[1] - q[1]);
        if d < best {
            best = d;
            at = s + t * l2.sqrt();
        }
        s += l2.sqrt();
    }
    at
}

/// The point a fraction `f` of the way round a closed path from its first point.
fn point_at(path: &[[f64; 2]], f: f64) -> [f64; 2] {
    let n = path.len();
    let len = |i: usize| {
        let (a, b) = (path[i], path[(i + 1) % n]);
        (b[0] - a[0]).dhypot(b[1] - a[1])
    };
    let total: f64 = (0..n).map(len).sum();
    let mut want = f.rem_euclid(1.0) * total;
    for i in 0..n {
        let l = len(i);
        if want <= l || i + 1 == n {
            let (a, b) = (path[i], path[(i + 1) % n]);
            let t = if l > 0.0 { (want / l).min(1.0) } else { 0.0 };
            return [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
        }
        want -= l;
    }
    path[0]
}

/// Tabs placed by hand (`at`: fractions of the outline `src` as written) as spans of `len`
/// along the tool's `path`: each where the path passes nearest its point on the outline. A
/// span across the path's start is split in two.
pub(super) fn placed_spans(
    src: &[[f64; 2]],
    path: &[[f64; 2]],
    at: &[f64],
    len: f64,
) -> Vec<(f64, f64)> {
    if src.len() < 2 || path.len() < 2 {
        return Vec::new();
    }
    let total: f64 = (0..path.len())
        .map(|i| {
            let (a, b) = (path[i], path[(i + 1) % path.len()]);
            (b[0] - a[0]).dhypot(b[1] - a[1])
        })
        .sum();
    let mut out = Vec::new();
    for &f in at {
        let c = arc_of(path, point_at(src, f));
        let (a, e) = (c - len / 2.0, c + len / 2.0);
        if a < 0.0 {
            out.push((a + total, total));
            out.push((0.0, e));
        } else if e > total {
            out.push((a, total));
            out.push((0.0, e - total));
        } else {
            out.push((a, e));
        }
    }
    out
}

/// One pass round `path` at `z`, rising to `tab_top` over each tab span (straight up and
/// down at the span's ends).
pub(super) fn contour_with_tabs(
    b: &mut Builder,
    path: &[[f64; 2]],
    tabs: &[(f64, f64)],
    z: f64,
    tab_top: f64,
    op: &Contour,
) {
    let n = path.len();
    let mut s = 0.0;
    let on_tab = |s: f64| tabs.iter().any(|&(a, e)| s > a + 1e-9 && s < e - 1e-9);
    for i in 0..n {
        let (a, c) = (path[i], path[(i + 1) % n]);
        let l = (c[0] - a[0]).dhypot(c[1] - a[1]);
        if l < 1e-12 {
            continue;
        }
        // the segment's breakpoints: its tab starts and ends
        let mut cuts: Vec<f64> = tabs
            .iter()
            .flat_map(|&(t0, t1)| [t0, t1])
            .filter(|&t| t > s && t < s + l)
            .collect();
        cuts.push(s + l);
        let mut at = s;
        for t in cuts {
            let mid = 0.5 * (at + t);
            let zz = if on_tab(mid) { tab_top } else { z };
            let f = (t - s) / l;
            let p = [a[0] + (c[0] - a[0]) * f, a[1] + (c[1] - a[1]) * f];
            // up or down at a tab's end, where the height changes: straight
            let fa = (at - s) / l;
            let pa = [a[0] + (c[0] - a[0]) * fa, a[1] + (c[1] - a[1]) * fa];
            b.line3(
                pa[0],
                pa[1],
                zz,
                UP,
                if zz > z { op.feed } else { op.plunge_feed },
            );
            b.line3(p[0], p[1], zz, UP, op.feed);
            at = t;
        }
        s += l;
    }
    // back down at the start, closed
    b.line3(path[0][0], path[0][1], z, UP, op.plunge_feed);
}

/// Vertical drop-cutter over a mesh, with a simple XY bin index.
pub struct DropCutter3 {
    /// Its answers' key ([`crate::prefetch`]).
    id: u64,
    cutter: Cutter,
    tris: Vec<[[f64; 3]; 3]>,
    /// XY box of each triangle: [x_min, y_min, x_max, y_max].
    boxes: Vec<[f64; 4]>,
    x0: f64,
    y0: f64,
    cell: f64,
    nx: usize,
    ny: usize,
    bins: Vec<Vec<u32>>,
    /// A long bin's triangles in groups of [`GROUP`] near each other: each group's XY box and
    /// its top (a short bin has none: its triangles the highest first).
    groups: Vec<Vec<([f64; 4], f64)>>,
    /// (a ball) each triangle's plane, z = c + gx x + gy y: `[c, gx, gy]`; NaN for a wall.
    planes: Vec<[f64; 3]>,
}

/// Triangles in a group of a bin, and the length from which a bin is in groups.
const GROUP: usize = 12;
const GROUPED: usize = 48;

/// Each triangle's XY box.
fn boxes_of(tris: &[[[f64; 3]; 3]]) -> Vec<[f64; 4]> {
    tris.iter()
        .map(|t| {
            [
                t[0][0].min(t[1][0]).min(t[2][0]),
                t[0][1].min(t[1][1]).min(t[2][1]),
                t[0][0].max(t[1][0]).max(t[2][0]),
                t[0][1].max(t[1][1]).max(t[2][1]),
            ]
        })
        .collect()
}

/// (a ball) each triangle's plane (see [`DropCutter3`]).
fn planes_of(tris: &[[[f64; 3]; 3]], cutter: Cutter) -> Vec<[f64; 3]> {
    match cutter {
        Cutter::Ball { .. } => tris
            .iter()
            .map(|t| {
                let (a, b) = (
                    [0, 1, 2].map(|k| t[1][k] - t[0][k]),
                    [0, 1, 2].map(|k| t[2][k] - t[0][k]),
                );
                let n = [
                    a[1] * b[2] - a[2] * b[1],
                    a[2] * b[0] - a[0] * b[2],
                    a[0] * b[1] - a[1] * b[0],
                ];
                let g = [-n[0] / n[2], -n[1] / n[2]];
                // (steeper than 89 degrees: not by its plane)
                if g[0].abs().max(g[1].abs()) < 50.0 {
                    [t[0][2] - g[0] * t[0][0] - g[1] * t[0][1], g[0], g[1]]
                } else {
                    [f64::NAN; 3]
                }
            })
            .collect(),
        _ => Vec::new(),
    }
}

impl DropCutter3 {
    /// About how many bytes it holds (see [`crate::index_cache`]).
    pub fn heap_bytes(&self) -> usize {
        use std::mem::size_of;
        self.tris.len() * size_of::<[[f64; 3]; 3]>()
            + self.boxes.len() * size_of::<[f64; 4]>()
            + self.planes.len() * size_of::<[f64; 3]>()
            + self
                .bins
                .iter()
                .map(|b| b.capacity() * 4 + size_of::<Vec<u32>>())
                .sum::<usize>()
            + self
                .groups
                .iter()
                .map(|g| g.capacity() * size_of::<([f64; 4], f64)>() + size_of::<Vec<u32>>())
                .sum::<usize>()
    }

    /// For a few queries: its triangles in one list, the highest first (the cells of [`DropCutter3::new`]
    /// take far longer to make than a few queries of them save). It answers the same.
    pub fn for_few(tris: Vec<[[f64; 3]; 3]>, cutter: Cutter) -> DropCutter3 {
        let r = cutter.radius();
        let boxes = boxes_of(&tris);
        let planes = planes_of(&tris, cutter);
        let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        for b in &boxes {
            for c in 0..2 {
                lo[c] = lo[c].min(b[c]);
                hi[c] = hi[c].max(b[c + 2]);
            }
        }
        if tris.is_empty() {
            (lo, hi) = ([0.0; 2], [1.0; 2]);
        }
        let tops: Vec<f64> = tris
            .iter()
            .map(|t| t[0][2].max(t[1][2]).max(t[2][2]))
            .collect();
        let mut ids: Vec<u32> = (0..tris.len() as u32).collect();
        // (the highest first, equals by number: as a stable sort by top had them)
        ids.sort_unstable_by(|&p, &q| {
            tops[q as usize]
                .total_cmp(&tops[p as usize])
                .then(p.cmp(&q))
        });
        DropCutter3 {
            id: crate::prefetch::index_id("dropcutter3 few", &cutter, &tris),
            cutter,
            x0: lo[0] - r,
            y0: lo[1] - r,
            cell: (hi[0] - lo[0]).max(hi[1] - lo[1]) + 2.0 * r + 1.0,
            nx: 1,
            ny: 1,
            bins: vec![ids],
            groups: vec![Vec::new()],
            boxes,
            planes,
            tris,
        }
    }

    pub fn new(mesh: &Mesh, cutter: Cutter) -> DropCutter3 {
        let r = cutter.radius();
        let (lo, hi) = mesh.bounds().unwrap_or(([0.0; 3], [1.0; 3]));
        // bins of half the radius, each listing the triangles within the radius of it: a
        // query looks at one bin, so small bins mean few candidates
        let cell = (0.5 * r).max(0.25);
        let (x0, y0) = (lo[0] - r, lo[1] - r);
        let nx = (((hi[0] + r - x0) / cell).ceil() as usize).max(1);
        let ny = (((hi[1] + r - y0) / cell).ceil() as usize).max(1);
        // (a fine part binned: seconds, told as it goes in a long step of a plan: its
        // triangles counted into the bins, then put in them, then grouped, a third each)
        let n_tris = mesh.triangles.len().max(1);
        let told = |third: usize, k: usize, n: usize| {
            crate::phase_step("part binned", third * 1000 + k * 1000 / n, 3000)
        };
        let boxes = boxes_of(&mesh.triangles);
        // each triangle's top, once
        let tops: Vec<f64> = mesh
            .triangles
            .iter()
            .map(|t| t[0][2].max(t[1][2]).max(t[2][2]))
            .collect();
        let top = |k: u32| tops[k as usize];
        // the bins a triangle is in: [i0, i1] x [j0, j1]
        let span = |k: usize| {
            let bb = &boxes[k];
            let i0 = (((bb[0] - r - x0) / cell).floor().max(0.0)) as usize;
            let i1 = ((((bb[2] + r - x0) / cell).floor()) as usize).min(nx - 1);
            let j0 = (((bb[1] - r - y0) / cell).floor().max(0.0)) as usize;
            let j1 = ((((bb[3] + r - y0) / cell).floor()) as usize).min(ny - 1);
            (i0, i1, j0, j1)
        };
        // highest triangles first: a query stops at the first one that cannot beat its best.
        // (The triangles taken in that order, the highest first and equals by number, and each
        // put in its bins: every bin in that order with no sort of its own, as a stable sort of
        // each by top had it. The bins' lengths counted first: each made once at its size.)
        let mut order: Vec<u32> = (0..mesh.triangles.len() as u32).collect();
        order.sort_unstable_by(|&p, &q| top(q).total_cmp(&top(p)).then(p.cmp(&q)));
        let mut lens = vec![0u32; nx * ny];
        for k in 0..mesh.triangles.len() {
            if k % 4096 == 0 {
                told(0, k, n_tris);
            }
            let (i0, i1, j0, j1) = span(k);
            for j in j0..=j1 {
                for i in i0..=i1 {
                    lens[j * nx + i] += 1;
                }
            }
        }
        let mut bins: Vec<Vec<u32>> = lens
            .iter()
            .map(|&n| Vec::with_capacity(n as usize))
            .collect();
        for (n, &k) in order.iter().enumerate() {
            if n % 4096 == 0 {
                told(1, n, n_tris);
            }
            let (i0, i1, j0, j1) = span(k as usize);
            for j in j0..=j1 {
                for i in i0..=i1 {
                    bins[j * nx + i].push(k);
                }
            }
        }
        // (a finely made part: hundreds of triangles in a bin, all but a few of them out of the
        // tool's way; groups of neighbours are passed over whole)
        let n_bins = bins.len().max(1);
        let mut groups: Vec<Vec<([f64; 4], f64)>> = vec![Vec::new(); bins.len()];
        for (k, (b, g)) in bins.iter_mut().zip(&mut groups).enumerate() {
            told(2, k, n_bins);
            if b.len() < GROUPED {
                continue;
            }
            // (neighbours: strips along Y of the bin's reach, by X in each)
            let mid = |k: u32, c: usize| {
                let bb = &boxes[k as usize];
                0.5 * (bb[c] + bb[c + 2])
            };
            // (sorted as a stable sort would: equals kept in the order they were in)
            let by = |s: &mut [u32], c: usize| {
                let mut keyed: Vec<(f64, u32, u32)> = s
                    .iter()
                    .enumerate()
                    .map(|(at, &k)| (mid(k, c), at as u32, k))
                    .collect();
                keyed.sort_unstable_by(|p, q| p.0.total_cmp(&q.0).then(p.1.cmp(&q.1)));
                for (d, (_, _, k)) in s.iter_mut().zip(keyed) {
                    *d = k;
                }
            };
            by(b, 1);
            let strips = ((b.len() / GROUP) as f64).sqrt().ceil().max(1.0) as usize;
            let per = b.len().div_ceil(strips).div_ceil(GROUP) * GROUP;
            for s in b.chunks_mut(per) {
                by(s, 0);
            }
            *g = b
                .chunks(GROUP)
                .map(|c| {
                    let mut bb = [
                        f64::INFINITY,
                        f64::INFINITY,
                        f64::NEG_INFINITY,
                        f64::NEG_INFINITY,
                    ];
                    let mut z = f64::NEG_INFINITY;
                    for &k in c {
                        let o = &boxes[k as usize];
                        bb = [
                            bb[0].min(o[0]),
                            bb[1].min(o[1]),
                            bb[2].max(o[2]),
                            bb[3].max(o[3]),
                        ];
                        z = z.max(top(k));
                    }
                    (bb, z)
                })
                .collect();
        }
        let planes = planes_of(&mesh.triangles, cutter);
        DropCutter3 {
            id: crate::prefetch::index_id("dropcutter3", &cutter, &mesh.triangles),
            cutter,
            tris: mesh.triangles.clone(),
            boxes,
            x0,
            y0,
            cell,
            nx,
            ny,
            bins,
            groups,
            planes,
        }
    }

    /// Lowest tip Z at (x, y) that does not cut into the mesh (never below `floor`).
    /// The part's own top over (x, y) (no tool round it): the highest triangle there, or
    /// `floor`.
    pub fn part_top(&self, x: f64, y: f64, floor: f64) -> f64 {
        let (i, j) = ((x - self.x0) / self.cell, (y - self.y0) / self.cell);
        if i < 0.0 || j < 0.0 || i >= self.nx as f64 || j >= self.ny as f64 {
            return floor;
        }
        let bin = j as usize * self.nx + i as usize;
        let (ids, groups) = (&self.bins[bin], &self.groups[bin]);
        if groups.is_empty() {
            return self.top_of(ids, x, y, floor, true);
        }
        let mut best = floor;
        for (c, (bb, top)) in ids.chunks(GROUP).zip(groups) {
            if *top > best && bb[0] <= x && bb[2] >= x && bb[1] <= y && bb[3] >= y {
                best = self.top_of(c, x, y, best, false);
            }
        }
        best
    }

    /// The highest of the triangles `ids` over (x, y), or `floor` (`sorted`: the highest first).
    fn top_of(&self, ids: &[u32], x: f64, y: f64, floor: f64, sorted: bool) -> f64 {
        let mut best = floor;
        for &k in ids {
            let bb = &self.boxes[k as usize];
            if bb[0] > x || bb[2] < x || bb[1] > y || bb[3] < y {
                continue;
            }
            let t = &self.tris[k as usize];
            if t[0][2].max(t[1][2]).max(t[2][2]) <= best {
                if sorted {
                    break;
                }
                continue;
            }
            // (x, y) in the triangle seen from above: its height there
            let (ax, ay) = (t[1][0] - t[0][0], t[1][1] - t[0][1]);
            let (bx, by) = (t[2][0] - t[0][0], t[2][1] - t[0][1]);
            let det = ax * by - ay * bx;
            if det.abs() < 1e-12 {
                continue;
            }
            let (px, py) = (x - t[0][0], y - t[0][1]);
            let u = (px * by - py * bx) / det;
            let v = (ax * py - ay * px) / det;
            if u < -1e-9 || v < -1e-9 || u + v > 1.0 + 1e-9 {
                continue;
            }
            best = best.max(t[0][2] + u * (t[1][2] - t[0][2]) + v * (t[2][2] - t[0][2]));
        }
        best
    }

    pub fn z_at(&self, x: f64, y: f64, floor: f64) -> f64 {
        crate::prefetch::query(
            || crate::prefetch::key(self.id, x, y, floor, 0.0),
            || self.z_at_now(x, y, floor),
        )
    }

    fn z_at_now(&self, x: f64, y: f64, floor: f64) -> f64 {
        let (i, j) = ((x - self.x0) / self.cell, (y - self.y0) / self.cell);
        // (past the planning budget: the operation is failing, see crate::budget)
        if crate::budget::over() || i < 0.0 || j < 0.0 || i >= self.nx as f64 || j >= self.ny as f64
        {
            return floor;
        }
        let bin = j as usize * self.nx + i as usize;
        let (ids, groups) = (&self.bins[bin], &self.groups[bin]);
        let mut best = floor;
        // the work: the triangles looked at, up to the first no higher than the best (sorted by
        // top, none after it can be). (The whole bin was counted: Mar's 355,710-triangle
        // impeller, its bins thousands deep and each query stopping after a few, was refused as
        // "too fine to plan" at a tenth of the limit's real work.)
        let mut looked = 0u64;
        if groups.is_empty() {
            best = self.drop_on(ids, x, y, best, true, &mut looked);
        } else {
            // a group's top, met by the tool as far out as its box is: no higher than that; the
            // likeliest group first
            looked += groups.len() as u64 / 4;
            let mut first = (best, usize::MAX);
            for (g, (bb, top)) in groups.iter().enumerate() {
                let v = self.reach(bb, *top, x, y);
                if v > first.0 {
                    first = (v, g);
                }
            }
            let chunk = |g: usize| &ids[g * GROUP..((g + 1) * GROUP).min(ids.len())];
            if first.1 != usize::MAX {
                best = self.drop_on(chunk(first.1), x, y, best, false, &mut looked);
                for (g, (bb, top)) in groups.iter().enumerate() {
                    if g != first.1 && self.reach(bb, *top, x, y) > best - 1e-9 {
                        best = self.drop_on(chunk(g), x, y, best, false, &mut looked);
                    }
                }
            }
        }
        crate::budget::spend(crate::budget::PER_QUERY + looked);
        best
    }

    /// How high the tool at (x, y) can be held by something inside the box `bb`, no higher than
    /// `top` (beyond the tool's reach: nowhere).
    #[inline]
    fn reach(&self, bb: &[f64; 4], top: f64, x: f64, y: f64) -> f64 {
        let (ox, oy) = (
            (bb[0] - x).max(x - bb[2]).max(0.0),
            (bb[1] - y).max(y - bb[3]).max(0.0),
        );
        let r = self.cutter.radius();
        let d2 = ox * ox + oy * oy;
        if d2 > r * r * (1.0 + 1e-9) {
            return f64::NEG_INFINITY;
        }
        if d2 > 0.0 {
            top - self.cutter.height(d2.sqrt())
        } else {
            top
        }
    }

    /// The tool at (x, y) dropped on the triangles `ids` (`sorted`: the highest first), from
    /// `best` up.
    fn drop_on(
        &self,
        ids: &[u32],
        x: f64,
        y: f64,
        mut best: f64,
        sorted: bool,
        looked: &mut u64,
    ) -> f64 {
        let r = self.cutter.radius();
        // (one ruled out by its box or its plane is a fraction of one dropped on)
        let mut passed = 0u64;
        for &k in ids {
            passed += 1;
            let bb = &self.boxes[k as usize];
            if bb[0] > x + r || bb[2] < x - r || bb[1] > y + r || bb[3] < y - r {
                continue;
            }
            let t = &self.tris[k as usize];
            let top = t[0][2].max(t[1][2]).max(t[2][2]);
            if top <= best {
                // sorted by top: no later triangle can be higher
                if sorted {
                    break;
                }
                continue;
            }
            // (its top, met by the tool as far out as its box is: no higher than that)
            if self.reach(bb, top, x, y) <= best - 1e-9 {
                continue;
            }
            // (a ball: on the triangle's plane it would rest so high, touching it at one point;
            // where the triangle is off that point it holds the ball lower, by at least the
            // distance squared over the ball's diameter)
            if let Some(&[c, gx, gy]) = self.planes.get(k as usize) {
                let w = (1.0 + gx * gx + gy * gy).sqrt();
                let high = c + gx * x + gy * y + r * (w - 1.0);
                let (px, py) = (x + r * gx / w, y + r * gy / w);
                let (ox, oy) = (
                    (bb[0] - px).max(px - bb[2]).max(0.0),
                    (bb[1] - py).max(py - bb[3]).max(0.0),
                );
                // (false for a wall's NaN)
                if high - (ox * ox + oy * oy) / (2.0 * r) <= best - 1e-7 {
                    continue;
                }
            }
            let lt = [
                [t[0][0] - x, t[0][1] - y, t[0][2]],
                [t[1][0] - x, t[1][1] - y, t[1][2]],
                [t[2][0] - x, t[2][1] - y, t[2][2]],
            ];
            *looked += 1;
            best = best.max(drop_triangle_above(&self.cutter, &lt, best));
        }
        *looked += passed.div_ceil(8);
        best
    }
}

/// Stepover for a raster: from the scallop target when one is set and the tool has a
/// curved or pointed tip ([`Cutter::scallop_width`]: ball 2 sqrt(h (2R - h)), V-bit
/// 2 h tan(half angle), tapered ball by its ball and then its cone), else the operation's
/// stepover.
pub fn raster_stepover(op: &Raster3d, c: &Cutter) -> f64 {
    c.scallop_width(op.scallop).unwrap_or(op.stepover).max(0.01)
}

/// Clip the line t*u + v*w (u, w unit, perpendicular) to the rectangle; the t range.
fn clip_line(u: [f64; 2], w: [f64; 2], v: f64, x: [f64; 2], y: [f64; 2]) -> Option<(f64, f64)> {
    let (mut t0, mut t1) = (f64::NEG_INFINITY, f64::INFINITY);
    for (k, lim) in [(0, x), (1, y)] {
        let p = v * w[k];
        if u[k].abs() < 1e-12 {
            if p < lim[0].min(lim[1]) - 1e-9 || p > lim[0].max(lim[1]) + 1e-9 {
                return None;
            }
        } else {
            let (a, b) = ((lim[0] - p) / u[k], (lim[1] - p) / u[k]);
            t0 = t0.max(a.min(b));
            t1 = t1.min(a.max(b));
        }
    }
    (t1 >= t0 - 1e-9).then_some((t0, t1.max(t0)))
}

/// Parallel passes over the part mesh at `angle`, zigzag or one-way, in step-down levels from
/// the top of the stock to the part (+ `leave`). Zigzag rows are linked at depth along the
/// surface; one-way passes lift to the safe height and re-enter from above the stock.
pub fn raster3d(
    b: &mut Builder,
    dc: &DropCutter3,
    stock: &StockBox,
    safe: f64,
    op: &Raster3d,
) -> Result<(), String> {
    raster3d_on(b, dc, None, None, None, stock, safe, op, false, None, None)
}

/// Material thicker than this (mm) left by the earlier finish is cut by a rest finish.
pub const REST_FINISH_MIN: f64 = 0.02;

/// Where a rest finish cuts: the surface the earlier finish's ball (radius `big`) leaves (the
/// lower envelope of the ball everywhere it rests on the part), where it stands more than
/// [`REST_FINISH_MIN`] above the part, widened by the rest finish's tool radius (`small`).
#[derive(Debug, Clone)]
pub struct RestFinish {
    x0: f64,
    y0: f64,
    h: f64,
    nx: usize,
    ny: usize,
    cut: Vec<bool>,
    /// (survey item 33) What the earlier tool leaves at each point (the top of the material
    /// left there; the part's top where it left none).
    left: Vec<f64>,
}

impl RestFinish {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        big_dc: &DropCutter3,
        part: &DropCutter3,
        x_range: [f64; 2],
        y_range: [f64; 2],
        big: f64,
        small: f64,
        floor: f64,
    ) -> RestFinish {
        // (the balls placed on a grid: between them the envelope stands proud of a curved
        // surface by about the square of the spacing; a sixth of the small radius keeps that
        // well under the threshold)
        let h = (small / 6.0).clamp(0.03, 0.25);
        // a margin of the big ball round the area: its envelope there reaches in
        let (x0, x1) = (
            x_range[0].min(x_range[1]) - big,
            x_range[0].max(x_range[1]) + big,
        );
        let (y0, y1) = (
            y_range[0].min(y_range[1]) - big,
            y_range[0].max(y_range[1]) + big,
        );
        let nx = ((x1 - x0) / h).ceil() as usize + 1;
        let ny = ((y1 - y0) / h).ceil() as usize + 1;
        let at = |i: usize, j: usize| (x0 + i as f64 * h, y0 + j as f64 * h);
        // the big ball's centre over each point, and the part's top there
        let mut centre = vec![f64::NEG_INFINITY; nx * ny];
        let mut top = vec![f64::NEG_INFINITY; nx * ny];
        for j in 0..ny {
            for i in 0..nx {
                let (x, y) = at(i, j);
                centre[j * nx + i] = big_dc.z_at(x, y, floor) + big;
                top[j * nx + i] = part.z_at(x, y, floor);
            }
        }
        // what it leaves: at each point the lowest of the balls over it
        let k = (big / h).ceil() as isize;
        let mut left_over = vec![false; nx * ny];
        let mut left = vec![f64::NEG_INFINITY; nx * ny];
        for j in 0..ny as isize {
            for i in 0..nx as isize {
                let mut low = f64::INFINITY;
                for dj in -k..=k {
                    for di in -k..=k {
                        let (a, c) = (i + di, j + dj);
                        if a < 0 || c < 0 || a >= nx as isize || c >= ny as isize {
                            continue;
                        }
                        let d2 = ((di * di + dj * dj) as f64) * h * h;
                        if d2 > big * big {
                            continue;
                        }
                        low =
                            low.min(centre[c as usize * nx + a as usize] - (big * big - d2).sqrt());
                    }
                }
                let t = top[j as usize * nx + i as usize];
                left_over[j as usize * nx + i as usize] =
                    t.is_finite() && low - t > REST_FINISH_MIN;
                left[j as usize * nx + i as usize] = if low.is_finite() { low.max(t) } else { t };
            }
        }
        // the small tool cuts there with any part of it: widened by its radius
        let s = (small / h).ceil() as isize;
        let mut cut = vec![false; nx * ny];
        for j in 0..ny as isize {
            for i in 0..nx as isize {
                if !left_over[j as usize * nx + i as usize] {
                    continue;
                }
                for dj in -s..=s {
                    for di in -s..=s {
                        let (a, c) = (i + di, j + dj);
                        if a < 0 || c < 0 || a >= nx as isize || c >= ny as isize {
                            continue;
                        }
                        if ((di * di + dj * dj) as f64) * h * h <= small * small {
                            cut[c as usize * nx + a as usize] = true;
                        }
                    }
                }
            }
        }
        RestFinish {
            x0,
            y0,
            h,
            nx,
            ny,
            cut,
            left,
        }
    }

    /// (survey item 33) The highest material the earlier tool leaves within `r` of (x, y).
    fn left_near(&self, x: f64, y: f64, r: f64) -> f64 {
        let k = (r / self.h).ceil() as isize;
        let (ci, cj) = (
            ((x - self.x0) / self.h).round() as isize,
            ((y - self.y0) / self.h).round() as isize,
        );
        let mut most = f64::NEG_INFINITY;
        for dj in -k..=k {
            for di in -k..=k {
                let (a, c) = (ci + di, cj + dj);
                if a < 0 || c < 0 || a >= self.nx as isize || c >= self.ny as isize {
                    continue;
                }
                most = most.max(self.left[c as usize * self.nx + a as usize]);
            }
        }
        most
    }

    /// Whether the rest finish cuts with its tool over (x, y).
    pub fn cuts(&self, x: f64, y: f64) -> bool {
        let i = ((x - self.x0) / self.h).round();
        let j = ((y - self.y0) / self.h).round();
        if i < 0.0 || j < 0.0 || i as usize >= self.nx || j as usize >= self.ny {
            return false;
        }
        self.cut[j as usize * self.nx + i as usize]
    }
}

/// (survey item 33) Rest finishing along the corners: the region where the earlier tool could
/// not reach ([`RestFinish`]) as a distance in from its edge, its loops there half a `stepover`
/// apart from a quarter of one in (and one at the middle of each part: the pencil pass), the innermost
/// first, each point dropped onto the part (with `leave_z`), sampled `sample` apart.
fn corner_rest(
    b: &mut Builder,
    dc: &DropCutter3,
    rf: &RestFinish,
    safe: f64,
    op: &Raster3d,
) -> Result<(), String> {
    use crate::strategy::adaptive::{distance, Grid};
    let g = Grid {
        x0: rf.x0,
        y0: rf.y0,
        h: rf.h,
        nx: rf.nx,
        ny: rf.ny,
    };
    // inside positive: the distance to the nearest cell outside, less half a cell
    let outside: Vec<bool> = rf.cut.iter().map(|&c| !c).collect();
    let dist = distance(&g, &outside);
    let d: Vec<f64> = dist
        .iter()
        .zip(&rf.cut)
        .map(|(&v, &c)| if c { v - 0.5 * rf.h } else { -0.5 * rf.h })
        .collect();
    let field = crate::offset::DistanceField {
        x0: rf.x0,
        y0: rf.y0,
        h: rf.h,
        nx: rf.nx,
        ny: rf.ny,
        d,
    };
    let widest = field.max();
    if widest <= 0.0 {
        return Ok(());
    }
    // (half the rows' stepover: the region is the fillets and corners, steep, where a step
    // across is longer along the surface; at a stepover the corners where three fillets meet
    // were left 0.1 mm proud)
    let step = 0.5 * raster_stepover(op, &dc.cutter).max(0.01);
    let mut at_levels = Vec::new();
    let mut l = 0.5 * step;
    while l < widest - 0.25 * rf.h {
        at_levels.push(l);
        l += step;
    }
    at_levels.push(widest - 0.25 * rf.h);
    b.comment("--- 3D rest finish (along the corners) ---");
    let sample = op.sample.max(0.01);
    let z = |p: [f64; 2]| dc.z_at(p[0], p[1], op.floor) + op.leave_z;
    for &lv in at_levels.iter().rev() {
        if crate::budget::over() {
            break;
        }
        for lp in field.loops(lv) {
            if lp.len() < 2 {
                continue;
            }
            // the loop resampled, closed
            let mut pts: Vec<[f64; 2]> = Vec::new();
            for k in 0..lp.len() {
                let (a, c) = (lp[k], lp[(k + 1) % lp.len()]);
                let n = (((c[0] - a[0]).dhypot(c[1] - a[1]) / sample).ceil() as usize).max(1);
                for t in 0..n {
                    let f = t as f64 / n as f64;
                    pts.push([a[0] + (c[0] - a[0]) * f, a[1] + (c[1] - a[1]) * f]);
                }
            }
            pts.push(pts[0]);
            let z0 = z(pts[0]);
            // (down to just above what the earlier tool left round it, rapid)
            let over = rf
                .left_near(pts[0][0], pts[0][1], dc.cutter.radius())
                .max(z0)
                + 1.0;
            enter(
                b,
                safe,
                pts[0][0],
                pts[0][1],
                over.min(safe),
                z0,
                op.plunge_feed,
            );
            // (refined onto the part, a steep descent at the plunge feed, as the rows)
            let z_of = |x: f64, y: f64| z([x, y]);
            let mut from = [pts[0][0], pts[0][1], z0];
            for q in &pts[1..] {
                let to = [q[0], q[1], z(*q)];
                line_refined(
                    b,
                    &z_of,
                    from,
                    to,
                    op.tolerance,
                    false,
                    0,
                    [op.feed, op.plunge_feed],
                );
                from = to;
            }
            leave(b, safe);
        }
    }
    Ok(())
}

/// (survey item 37) A finish over the op's range round its middle: "spiral" (Archimedean, out
/// from the middle, `step` apart, to the largest circle in the range), "radial" (spokes out and back in, `step` apart at the range's
/// edge, linked along the edge and round the middle at depth) or "morph" (a spiral that keeps the
/// range's own shape: each turn the edge drawn in towards the middle, at most `step` apart). Each
/// point dropped onto the part (as the rows are), `sample` apart; with `sel`, only where the tool
/// rests on the picked faces. "conventional" turns the other way (clockwise seen from above).
#[allow(clippy::too_many_arguments)]
fn round_finish(
    b: &mut Builder,
    dc: &DropCutter3,
    sel: Option<&DropCutter3>,
    rest: Option<&RestMap>,
    top: f64,
    safe: f64,
    op: &Raster3d,
    step: f64,
) -> Result<(), String> {
    let (xa, xb) = (
        op.x_range[0].min(op.x_range[1]),
        op.x_range[0].max(op.x_range[1]),
    );
    let (ya, yb) = (
        op.y_range[0].min(op.y_range[1]),
        op.y_range[0].max(op.y_range[1]),
    );
    let c = [(xa + xb) / 2.0, (ya + yb) / 2.0];
    let step = step.max(0.01);
    let sample = op.sample.max(0.01);
    let turn = if op.direction == "conventional" {
        -1.0
    } else {
        1.0
    };
    // the range's edge from the middle at angle t
    let edge = |t: f64| -> f64 {
        let (s, co) = t.dsin_cos();
        let mut r = f64::INFINITY;
        if co.abs() > 1e-12 {
            r = r.min(((if co > 0.0 { xb } else { xa }) - c[0]) / co);
        }
        if s.abs() > 1e-12 {
            r = r.min(((if s > 0.0 { yb } else { ya }) - c[1]) / s);
        }
        r.max(0.0)
    };
    let inside = |p: [f64; 2]| {
        p[0] >= xa - 1e-9 && p[0] <= xb + 1e-9 && p[1] >= ya - 1e-9 && p[1] <= yb + 1e-9
    };
    let rmax = (xb - xa).dhypot(yb - ya) / 2.0;
    let tau = std::f64::consts::TAU;
    // the path's points in XY, in order
    let mut pts: Vec<[f64; 2]> = Vec::new();
    let at = |r: f64, t: f64| {
        let (s, co) = (turn * t).dsin_cos();
        [c[0] + r * co, c[1] + r * s]
    };
    match op.pattern.as_str() {
        "spiral" => {
            // r = step * t / 2 pi, out to the largest circle in the range (a round part's
            // silhouette: turning out into the range's corners only lifted over them each turn;
            // the morph covers the whole range); the angle step keeps the points `sample` apart
            let rin = (xb - xa).min(yb - ya) / 2.0;
            let mut t: f64 = 0.0;
            loop {
                let r = step * t / tau;
                if r > rin {
                    break;
                }
                pts.push(at(r, t));
                t += (sample / r.max(sample)).min(0.5);
            }
        }
        "morph" => {
            // r = edge(t) * (turns so far / all turns): every turn the same shape, smaller
            let far = (0..360)
                .map(|k| edge(k as f64 * tau / 360.0))
                .fold(0.0, f64::max);
            let turns = (far / step).ceil().max(1.0);
            let mut t: f64 = 0.0;
            while t <= turns * tau + 1e-9 {
                let tt = t.min(turns * tau);
                let r = edge(turn * tt) * tt / (turns * tau);
                pts.push(at(r, tt));
                t += (sample / r.max(sample)).min(0.5);
                if tt >= turns * tau {
                    break;
                }
            }
            // and once round the edge itself
            let mut t2 = 0.0;
            while t2 <= tau {
                pts.push(at(edge(turn * (turns * tau + t2)), turns * tau + t2));
                t2 += (sample / far.max(sample)).min(0.5);
            }
        }
        _ => {
            // radial: spokes `step` apart at the far corners, out and back in in turn, from
            // a circle `step` round the middle
            let n = ((tau * rmax / step).ceil() as usize).max(8);
            let r0 = step.min(rmax);
            for k in 0..=n {
                let t = tau * k as f64 / n as f64;
                let r1 = edge(turn * t);
                if r1 <= r0 {
                    continue;
                }
                let m = (((r1 - r0) / sample).ceil() as usize).max(1);
                let spoke: Vec<[f64; 2]> = (0..=m)
                    .map(|i| at(r0 + (r1 - r0) * i as f64 / m as f64, t))
                    .collect();
                if k % 2 == 0 {
                    pts.extend(spoke);
                } else {
                    pts.extend(spoke.into_iter().rev());
                }
            }
        }
    }
    // the links between points (spokes' ends, along the edge or round the middle) sampled
    let mut path: Vec<[f64; 2]> = Vec::with_capacity(pts.len());
    for p in pts {
        if let Some(&q) = path.last() {
            let l = (p[0] - q[0]).dhypot(p[1] - q[1]);
            let k = (l / sample).ceil() as usize;
            for i in 1..k {
                let f = i as f64 / k as f64;
                path.push([q[0] + (p[0] - q[0]) * f, q[1] + (p[1] - q[1]) * f]);
            }
        }
        path.push(p);
    }
    b.comment(format!("--- 3D finish ({}) ---", op.pattern));
    let z = |p: [f64; 2]| dc.z_at(p[0], p[1], op.floor) + op.leave_z;
    let z_of = |x: f64, y: f64| z([x, y]);
    // where a descent starts: above the block (as the rows), or just above what is left there
    let start = |p: [f64; 2], zp: f64| {
        rest.map_or(top + 1.0, |r| {
            (r.at(p[0], p[1]) + REST_CLEAR).min(top + 1.0)
        })
        .max(zp)
    };
    let mut cutting = false;
    for p in path {
        let ok = inside(p) && sel.is_none_or(|s| on_sel(dc, s, p[0], p[1]));
        if !ok {
            if cutting {
                leave(b, safe);
                cutting = false;
            }
            continue;
        }
        let zp = z(p);
        if !cutting {
            if crate::budget::over() {
                break;
            }
            enter(b, safe, p[0], p[1], start(p, zp), zp, op.plunge_feed);
            cutting = true;
        } else {
            // (refined onto the part as the rows are: no chord under a curve, a steep
            // descent at the plunge feed)
            let from = b.p3.expect("cutting");
            line_refined(
                b,
                &z_of,
                from,
                [p[0], p[1], zp],
                op.tolerance,
                false,
                0,
                [op.feed, op.plunge_feed],
            );
        }
    }
    if cutting {
        leave(b, safe);
    }
    Ok(())
}

/// (survey item 41) A bull nose's stepover search counts a cusp only where the tool's path under
/// the passes beside it (a tool's width each side), across them and along them, is no steeper
/// than this (tan 45 degrees). A scallop is a floor's and a slope's measure: at a wall, a hole or
/// a part's side the passes leave a step whatever the stepover, and measured there (op_block's
/// op10: its pocket's walls and the part's sides) the search fell to 0.02 mm, a 3.7 hour finish.
pub const BULL_STEEP_TAN: f64 = 1.0;

/// (survey item 41) The widest stepover (mm) at which a bull nose (`dc`'s cutter) leaves cusps
/// no higher than `op.scallop` on the part in the op's range: on a floor the flat's width plus
/// its corner's cusp ([`Cutter::scallop_width`]); on slopes less, found by dropping the tool at
/// 15 x 15 places a stepover apart across the passes and measuring the cusp between them against
/// what passes packed 0.02 mm apart leave (so a crease or an edge no stepover reaches does not
/// count), halving the bracket 12 times. The cusp is measured square to the surface, and only
/// where the part round it is no steeper than [`BULL_STEEP_TAN`] and (faces picked: `sel`, a
/// drop-cutter on just them) the passes each side rest on the picked faces: walls and the part
/// beside the picks do not set it.
pub fn bull_stepover(dc: &DropCutter3, sel: Option<&DropCutter3>, op: &Raster3d) -> f64 {
    let c = dc.cutter;
    let h = op.scallop;
    let Some(most) = c.scallop_width(h) else {
        return op.stepover;
    };
    let r = c.radius();
    let (sa, ca) = op.angle.to_radians().dsin_cos();
    let w = [-sa, ca];
    let (xa, xb) = (
        op.x_range[0].min(op.x_range[1]),
        op.x_range[0].max(op.x_range[1]),
    );
    let (ya, yb) = (
        op.y_range[0].min(op.y_range[1]),
        op.y_range[0].max(op.y_range[1]),
    );
    let n = 15;
    let places: Vec<[f64; 2]> = (0..n)
        .flat_map(|i| {
            (0..n).map(move |j| {
                [
                    xa + (xb - xa) * (i as f64 + 0.5) / n as f64,
                    ya + (yb - ya) * (j as f64 + 0.5) / n as f64,
                ]
            })
        })
        .collect();
    let at = |p: [f64; 2], t: f64| [p[0] + w[0] * t, p[1] + w[1] * t];
    let e = |d: f64| {
        if d.abs() <= r {
            c.height(d.abs())
        } else {
            f64::INFINITY
        }
    };
    // what passes packed close would leave along each place's line (the tool dropped every
    // 0.02 mm): the cusp is measured over it, not the part, so a crease or an edge the tool
    // cannot reach at any stepover does not count
    let fine = 0.02;
    let lo_t = -r;
    let nf = ((most + 2.0 * r) / fine).ceil() as usize + 1;
    let dense: Vec<Vec<f64>> = places
        .iter()
        .map(|&p| {
            (0..nf)
                .map(|k| {
                    let q = at(p, lo_t + k as f64 * fine);
                    dc.z_at(q[0], q[1], op.floor)
                })
                .collect()
        })
        .collect();
    // (faces picked) whether the tool there rests on them
    let on: Option<Vec<Vec<bool>>> = sel.map(|s| {
        places
            .iter()
            .map(|&p| {
                (0..nf)
                    .map(|k| {
                        let q = at(p, lo_t + k as f64 * fine);
                        super::rotary_finish::on_faces(
                            dc.z_at(q[0], q[1], f64::NEG_INFINITY),
                            s.z_at(q[0], q[1], f64::NEG_INFINITY),
                            f64::NEG_INFINITY,
                        )
                    })
                    .collect()
            })
            .collect()
    });
    let reach = |pi: usize, t: f64| -> f64 {
        let row = &dense[pi];
        let k0 = (((t - r - lo_t) / fine).floor().max(0.0)) as usize;
        let k1 = ((((t + r - lo_t) / fine).ceil()) as usize).min(nf - 1);
        (k0..=k1)
            .map(|k| row[k] + e(lo_t + k as f64 * fine - t))
            .fold(f64::INFINITY, f64::min)
    };
    // the tool's tip height a distance t along a place's line (between the 0.02 mm drops)
    let tip = |pi: usize, t: f64| -> f64 {
        let u = ((t - lo_t) / fine).clamp(0.0, (nf - 1) as f64);
        let k = (u.floor() as usize).min(nf - 2);
        let f = u - k as f64;
        dense[pi][k] * (1.0 - f) + dense[pi][k + 1] * f
    };
    // each place's steep drops: how many of its first k drops stand where the tool's path rises
    // or falls more steeply than BULL_STEEP_TAN, across the passes (to the drop before) or along
    // them (to a drop beside it, 0.02 mm along the pass), so a stretch's count is a difference
    let steep: Vec<Vec<u32>> = places
        .iter()
        .zip(&dense)
        .map(|(&p, row)| {
            let mut acc = vec![0u32; nf];
            for k in 1..nf {
                let q = at(p, lo_t + k as f64 * fine);
                let along = dc.z_at(q[0] + ca * fine, q[1] + sa * fine, op.floor);
                let gx = (row[k] - row[k - 1]) / fine;
                let gy = (along - row[k]) / fine;
                let g2 = gx * gx + gy * gy;
                acc[k] =
                    acc[k - 1] + u32::from(g2.is_nan() || g2 > BULL_STEEP_TAN * BULL_STEEP_TAN);
            }
            acc
        })
        .collect();
    // whether the cusp counts between the passes at a and b (a < b) along a place's line: the
    // tool's path from a tool's width before one to a tool's width past the other no steeper
    // than BULL_STEEP_TAN,
    // and (faces picked) both on the faces; and 1 / the path's length per unit across, which a
    // vertical cusp is multiplied by to be measured square to the surface
    let counts = |pi: usize, a: f64, b: f64| -> Option<f64> {
        let idx = |t: f64| (((t - lo_t) / fine).round().max(0.0) as usize).min(nf - 1);
        let (ka, kb) = (idx(a - r).saturating_sub(1), (idx(b + r) + 1).min(nf - 1));
        if let Some(on) = &on {
            if !(on[pi][idx(a)] && on[pi][idx(b)]) {
                return None;
            }
        }
        if steep[pi][kb] != steep[pi][ka] {
            return None;
        }
        let m = (tip(pi, b) - tip(pi, a)) / (b - a);
        Some(1.0 / (1.0 + m * m).sqrt())
    };
    // the highest cusp over what close passes leave, with passes `s` apart through each place
    // (every pass whose tool reaches the point counts, not only the two beside it: on a slope a
    // pass further down can cut under its neighbours)
    let worst = |s: f64| -> f64 {
        let mut worst: f64 = 0.0;
        let nj = (r / s).ceil() as i64 + 1;
        for pi in 0..places.len() {
            let Some(sq) = counts(pi, 0.0, s) else {
                continue;
            };
            let k = 20;
            for m in 1..k {
                let t = s * m as f64 / k as f64;
                let mut env = f64::INFINITY;
                for jj in -nj..=nj {
                    let tj = jj as f64 * s;
                    if (tj - t).abs() <= r && tj >= lo_t && tj <= most + r {
                        env = env.min(tip(pi, tj) + e(tj - t));
                    }
                }
                worst = worst.max((env - reach(pi, t)) * sq);
            }
        }
        worst
    };
    if worst(most) <= h {
        return most;
    }
    let (mut lo, mut hi) = (0.0f64, most);
    for _ in 0..12 {
        let mid = 0.5 * (lo + hi);
        if worst(mid) <= h {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    lo.max(0.01)
}

/// Material thinner than this (mm) over what a pass leaves is not cut by rest roughing: the
/// finish takes it.
pub const REST_MIN: f64 = 0.05;
/// How far above the material left a rest roughing comes down to, or passes over it (mm).
pub const REST_CLEAR: f64 = 0.3;

/// What the operations before a rest roughing left of the block, as the highest top under a
/// tool of `radius` at each cell (the block's heightmap after them, widened by the tool): a
/// pass at Z cuts material at (x, y) only where this is above Z.
#[derive(Debug, Clone)]
pub struct RestMap {
    pub x0: f64,
    pub y0: f64,
    pub cell: f64,
    pub nx: usize,
    pub ny: usize,
    pub top: Vec<f64>,
    /// The lowest bottom of the material under the tool (a block turned over: what an earlier
    /// side cut is gone below it); None: the block's bottom everywhere.
    pub bot: Option<Vec<f64>>,
}

impl RestMap {
    /// [`RestMap::new`], with each cell's bottom (`bottoms`, a block carried over from an
    /// earlier setup: its other side's cuts).
    pub fn with_bottoms(
        hm: &crate::sim3::Heightmap3,
        radius: f64,
        bottoms: Option<&[f64]>,
    ) -> RestMap {
        let mut m = RestMap::new(hm, radius);
        if let Some(b) = bottoms {
            let (nx, ny, cell) = (hm.nx, hm.ny, hm.cell);
            let k = (radius / cell).ceil() as isize;
            let mut low = vec![f64::INFINITY; nx * ny];
            for j in 0..ny as isize {
                for i in 0..nx as isize {
                    let mut v = f64::INFINITY;
                    for dj in -k..=k {
                        for di in -k..=k {
                            let (a, c) = (i + di, j + dj);
                            if a < 0 || c < 0 || a >= nx as isize || c >= ny as isize {
                                continue;
                            }
                            let ci = c as usize * nx + a as usize;
                            // (a cell cut through holds nothing)
                            if hm.z[ci] > b[ci] {
                                v = v.min(b[ci]);
                            }
                        }
                    }
                    low[j as usize * nx + i as usize] = v;
                }
            }
            m.bot = Some(low);
        }
        m
    }

    /// The lowest the material goes under the tool centred at (x, y) (minus infinity: down to
    /// the block's bottom).
    pub fn bottom_at(&self, x: f64, y: f64) -> f64 {
        let Some(b) = &self.bot else {
            return f64::NEG_INFINITY;
        };
        let i = (((x - self.x0) / self.cell).max(0.0) as usize).min(self.nx - 1);
        let j = (((y - self.y0) / self.cell).max(0.0) as usize).min(self.ny - 1);
        b[j * self.nx + i]
    }

    /// From the block left (`hm`) and the rest tool's radius.
    pub fn new(hm: &crate::sim3::Heightmap3, radius: f64) -> RestMap {
        let (nx, ny, cell) = (hm.nx, hm.ny, hm.cell);
        let k = (radius / cell).ceil() as isize;
        // the disc's cells, as offsets (its centre cell included)
        let disc: Vec<(isize, isize)> = (-k..=k)
            .flat_map(|dj| (-k..=k).map(move |di| (di, dj)))
            .filter(|&(di, dj)| {
                let (dx, dy) = (
                    (di.unsigned_abs() as f64 - 0.5).max(0.0) * cell,
                    (dj.unsigned_abs() as f64 - 0.5).max(0.0) * cell,
                );
                dx * dx + dy * dy <= radius * radius
            })
            .collect();
        // a row's maximum over each run of cells first, then the disc's rows (separable
        // per row width): kept simple, the disc's offsets directly
        let mut top = vec![f64::NEG_INFINITY; nx * ny];
        for j in 0..ny as isize {
            for i in 0..nx as isize {
                let mut m = f64::NEG_INFINITY;
                for &(di, dj) in &disc {
                    let (a, c) = (i + di, j + dj);
                    if a < 0 || c < 0 || a >= nx as isize || c >= ny as isize {
                        continue;
                    }
                    m = m.max(hm.z[c as usize * nx + a as usize]);
                }
                top[j as usize * nx + i as usize] = m;
            }
        }
        RestMap {
            x0: hm.x0,
            y0: hm.y0,
            cell,
            nx,
            ny,
            top,
            bot: None,
        }
    }

    /// [`RestMap::at`] at a point.
    pub fn at_point(&self, p: [f64; 2]) -> f64 {
        self.at(p[0], p[1])
    }

    /// The highest material under the tool centred at (x, y) (beside the block: its edge).
    pub fn at(&self, x: f64, y: f64) -> f64 {
        let fi = (x - self.x0) / self.cell;
        let fj = (y - self.y0) / self.cell;
        if fi < 0.0 || fj < 0.0 || fi >= self.nx as f64 || fj >= self.ny as f64 {
            // (beside the block the tool's edge still reaches it: the nearest cell)
            let i = (fi.max(0.0) as usize).min(self.nx - 1);
            let j = (fj.max(0.0) as usize).min(self.ny - 1);
            return self.top[j * self.nx + i];
        }
        self.top[fj as usize * self.nx + fi as usize]
    }
}

/// A roughing row's cuts at one level: each straight one from (t, z) to (t, z), t along the row.
#[derive(Clone, Debug, Default)]
struct RowCuts(Vec<([f64; 2], [f64; 2])>);

impl RowCuts {
    /// The cuts of `moves` along the row through `wk` (across it: `w`), the tool at `at` before
    /// them. The links between rows are none of them.
    fn of(
        moves: &[crate::Move],
        at: Option<[f64; 3]>,
        u: [f64; 2],
        w: [f64; 2],
        wk: f64,
    ) -> RowCuts {
        let on = |p: [f64; 3]| (p[0] * w[0] + p[1] * w[1] - wk).abs() < 1e-6;
        let tz = |p: [f64; 3]| [p[0] * u[0] + p[1] * u[1], p[2]];
        let mut p = at.unwrap_or([f64::NAN; 3]);
        let mut out = Vec::new();
        for m in moves {
            match *m {
                crate::Move::Rapid3 { x, y, z } => {
                    p = [x.unwrap_or(p[0]), y.unwrap_or(p[1]), z.unwrap_or(p[2])];
                }
                crate::Move::Line3 { x, y, z, .. } => {
                    let q = [x, y, z];
                    if on(p) && on(q) && p[2].is_finite() {
                        out.push((tz(p), tz(q)));
                    }
                    p = q;
                }
                _ => {}
            }
        }
        RowCuts(out)
    }

    /// How low the tool was over `p` (infinite: it was not).
    fn lowest(&self, p: [f64; 2], u: [f64; 2]) -> f64 {
        let t = p[0] * u[0] + p[1] * u[1];
        // (the runs' ends are found to 1 um)
        let eps = 2e-3;
        let mut low = f64::INFINITY;
        for &(a, c) in &self.0 {
            let (lo, hi) = (a[0].min(c[0]), a[0].max(c[0]));
            if t < lo - eps || t > hi + eps {
                continue;
            }
            let z = if hi - lo < 1e-9 {
                a[1].min(c[1])
            } else {
                a[1] + (c[1] - a[1]) * ((t - a[0]) / (c[0] - a[0])).clamp(0.0, 1.0)
            };
            low = low.min(z);
        }
        low
    }
}

/// How far above the vise's jaws (mm) roughing past the part's outline stays over them.
pub const JAW_CLEAR: f64 = 0.5;
/// And how far from their faces (mm) adaptive roughing keeps the tool's edge below that.
pub const JAW_SIDE: f64 = 0.2;

/// (Kiri:Moto set, K3) Where 3D roughing leaves the stock as it is: outside the part's outline
/// seen from above (inside only: the tool's centre a radius in from it, so the tool stays
/// within it), or over a through-hole (nothing of the part under it, inside the outline). A
/// grid of the part's top over each point round the block.
pub struct Keep {
    x0: f64,
    y0: f64,
    cell: f64,
    nx: usize,
    ny: usize,
    kept: Vec<bool>,
    top: f64,
}

impl Keep {
    /// None when neither is asked for.
    pub fn of(
        dc: &DropCutter3,
        stock: &StockBox,
        inside_only: bool,
        omit_through: bool,
    ) -> Option<Keep> {
        if !inside_only && !omit_through {
            return None;
        }
        let r = dc.cutter.radius();
        let cell = (r / 4.0).clamp(0.05, 0.25);
        // (a cell's margin past the tool round the block: the border is outside the part)
        let pad = r + 2.0 * cell;
        let (x0, y0) = (stock.min[0] - pad, stock.min[1] - pad);
        let nx = ((stock.max[0] + pad - x0) / cell).ceil() as usize + 1;
        let ny = ((stock.max[1] + pad - y0) / cell).ceil() as usize + 1;
        let part: Vec<bool> = (0..nx * ny)
            .map(|c| {
                let (x, y) = (x0 + cell * (c % nx) as f64, y0 + cell * (c / nx) as f64);
                dc.part_top(x, y, f64::NEG_INFINITY) > f64::NEG_INFINITY
            })
            .collect();
        // outside: no part, reached from the border without crossing the part
        let mut outside = vec![false; nx * ny];
        let mut todo: Vec<usize> = (0..nx * ny)
            .filter(|&c| {
                let (i, j) = (c % nx, c / nx);
                (i == 0 || j == 0 || i + 1 == nx || j + 1 == ny) && !part[c]
            })
            .collect();
        for &c in &todo {
            outside[c] = true;
        }
        while let Some(c) = todo.pop() {
            let (i, j) = (c % nx, c / nx);
            let mut go = |k: usize| {
                if !part[k] && !outside[k] {
                    outside[k] = true;
                    todo.push(k);
                }
            };
            if i > 0 {
                go(c - 1);
            }
            if i + 1 < nx {
                go(c + 1);
            }
            if j > 0 {
                go(c - nx);
            }
            if j + 1 < ny {
                go(c + nx);
            }
        }
        let mut kept: Vec<bool> = if omit_through {
            part.iter().zip(&outside).map(|(&p, &o)| !p && !o).collect()
        } else {
            vec![false; nx * ny]
        };
        if inside_only {
            // within the tool's radius of the outside
            let k = (r / cell).ceil() as isize;
            let near: Vec<(isize, isize)> = (-k..=k)
                .flat_map(|a| (-k..=k).map(move |b| (a, b)))
                .filter(|&(a, b)| ((a * a + b * b) as f64).sqrt() * cell <= r + 1e-9)
                .collect();
            for (c, _) in outside.iter().enumerate().filter(|(_, &o)| o) {
                let (i, j) = ((c % nx) as isize, (c / nx) as isize);
                for &(a, b) in &near {
                    let (ii, jj) = (i + a, j + b);
                    if ii >= 0 && jj >= 0 && (ii as usize) < nx && (jj as usize) < ny {
                        kept[jj as usize * nx + ii as usize] = true;
                    }
                }
            }
        }
        Some(Keep {
            x0,
            y0,
            cell,
            nx,
            ny,
            kept,
            top: stock.max[2],
        })
    }

    /// The lowest the tool may go over (x, y): the block's top where it is kept, else no limit.
    pub fn floor(&self, x: f64, y: f64) -> f64 {
        let i = ((x - self.x0) / self.cell).round();
        let j = ((y - self.y0) / self.cell).round();
        if i < 0.0 || j < 0.0 || i >= self.nx as f64 || j >= self.ny as f64 {
            return f64::NEG_INFINITY;
        }
        if self.kept[j as usize * self.nx + i as usize] {
            self.top
        } else {
            f64::NEG_INFINITY
        }
    }
}

/// A roughing range's sides that end at the part's outline (the default), taken on to the
/// block's edges. (Mar's impeller in the vise: the block 2 mm past the part, the tool's centre
/// stopping at the part and its edge 1.59 mm past it: a 0.41 mm shell left standing round the
/// block.)
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ToBlock {
    /// The tool centre's extent, low to high, at least the operation's own.
    pub x: [f64; 2],
    pub y: [f64; 2],
    /// Past the operation's own range on the axis the jaws clamp along (`clamp`: 1 for the Y
    /// faces, 0 for the X faces) the tip goes no lower than this: the vise's jaws stand there
    /// (minus infinity: none).
    pub jaws: f64,
    pub clamp: usize,
}

impl ToBlock {
    /// For a range round `part` (its low and high corners) in `stock`, its jaws up to `jaw_top`;
    /// None where no side changes. A side typed anywhere else than at the part's outline is
    /// where the tool stops, as typed.
    pub fn of(
        op: &Raster3d,
        part: ([f64; 3], [f64; 3]),
        stock: &StockBox,
        jaw_top: Option<f64>,
        orient: crate::job::JawOrient,
    ) -> Option<ToBlock> {
        // (the default is the part's bounds to 0.01 mm)
        const AT_PART: f64 = 0.011;
        let side = |range: [f64; 2], k: usize| {
            let (lo, hi) = (range[0].min(range[1]), range[0].max(range[1]));
            let out = [
                if (lo - part.0[k]).abs() <= AT_PART && stock.min[k] < lo - 1e-6 {
                    stock.min[k]
                } else {
                    lo
                },
                if (hi - part.1[k]).abs() <= AT_PART && stock.max[k] > hi + 1e-6 {
                    stock.max[k]
                } else {
                    hi
                },
            ];
            (out, out != [lo, hi])
        };
        let ((x, dx), (y, dy)) = (side(op.x_range, 0), side(op.y_range, 1));
        (dx || dy).then_some(ToBlock {
            x,
            y,
            jaws: jaw_top.map_or(f64::NEG_INFINITY, |t| t + JAW_CLEAR),
            clamp: orient.clamp_axis(),
        })
    }
}

/// [`raster3d`] limited to where the tool rests on the faces in `sel` (a drop-cutter on just
/// those faces, following the whole part through `dc`): it lifts to the safe height between
/// runs, and links rows at depth only when the link stays on the faces.
#[allow(clippy::too_many_arguments)]
pub fn raster3d_on(
    b: &mut Builder,
    dc: &DropCutter3,
    sel: Option<&DropCutter3>,
    rest: Option<&RestMap>,
    bigger: Option<&RestFinish>,
    stock: &StockBox,
    safe: f64,
    op: &Raster3d,
    rough: bool,
    wide: Option<&ToBlock>,
    keep: Option<&Keep>,
) -> Result<(), String> {
    if let Some(rf) = bigger.filter(|_| op.rest_mode == "corner" && !rough) {
        return corner_rest(b, dc, rf, safe, op);
    }
    let [x0, x1] = op.x_range;
    let [y0, y1] = op.y_range;
    // the operation's own extent on the axis the jaws clamp along (Y unless the vise's fixture
    // says otherwise); past it (`wide`) the tip stays above the jaws
    let own_y = [y0.min(y1), y0.max(y1)];
    let own_x = [x0.min(x1), x0.max(x1)];
    let floor = op.floor;
    let d = 2.0 * dc.cutter.radius();
    let step = raster_stepover(op, &dc.cutter);
    if !rough && matches!(op.pattern.as_str(), "spiral" | "radial" | "morph") {
        return round_finish(b, dc, sel, rest, stock.max[2], safe, op, step);
    }
    // (Kiri:Moto set, K5) rings stepping in from the area's edge instead of rows
    if op.pattern == "rings" {
        if rough {
            return Err("pattern \"rings\" is a finishing pattern (3D parallel finishing)".into());
        }
        return rings_on(b, dc, sel, rest, bigger, stock, safe, op, step);
    }
    let one_way = match op.pattern.as_str() {
        "zigzag" => false,
        "one_way" => true,
        p => {
            return Err(format!(
                "pattern {p:?}: use \"zigzag\", \"one_way\" or \"rings\""
            ))
        }
    };
    // one-way climb (M3 spindle): the uncut side (+w, the next passes) on the tool's right,
    // so the passes run along -u
    let backwards = match op.direction.as_str() {
        "climb" => true,
        "conventional" => false,
        p => {
            return Err(format!(
                "direction {p:?}: use \"climb\" or \"conventional\""
            ))
        }
    };
    let (sa, ca) = op.angle.to_radians().dsin_cos();
    let (u, w) = ([ca, sa], [-sa, ca]);
    let corners = [[x0, y0], [x1, y0], [x0, y1], [x1, y1]];
    let ws: Vec<f64> = corners.iter().map(|c| c[0] * w[0] + c[1] * w[1]).collect();
    let (w0, w1) = (
        ws.iter().cloned().fold(f64::INFINITY, f64::min),
        ws.iter().cloned().fold(f64::NEG_INFINITY, f64::max),
    );
    // angle 0: the rows run from y0 to y1, as given
    let (w0, w1) = if op.angle == 0.0 { (y0, y1) } else { (w0, w1) };
    let n = (((w1 - w0).abs() / step).ceil() as usize).max(1);
    let mut rows: Vec<f64> = (0..=n)
        .map(|k| w0 + (w1 - w0) * k as f64 / n as f64)
        .collect();
    // out to the block's edges: the same rows, longer, and more of them past the first and last
    let (x0, x1, y0, y1) = match wide {
        None => (x0, x1, y0, y1),
        Some(t) => {
            let along = |v: [f64; 2], fwd: bool| if fwd { (v[0], v[1]) } else { (v[1], v[0]) };
            let ((x0, x1), (y0, y1)) = (along(t.x, x0 <= x1), along(t.y, y0 <= y1));
            let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
            for c in [[x0, y0], [x1, y0], [x0, y1], [x1, y1]] {
                // (angle 0: the rows are at Y exactly)
                let v = if op.angle == 0.0 {
                    c[1]
                } else {
                    c[0] * w[0] + c[1] * w[1]
                };
                (lo, hi) = (lo.min(v), hi.max(v));
            }
            let (e0, e1) = if w0 <= w1 { (lo, hi) } else { (hi, lo) };
            // (one row just beside the part's outline, so a wall along the rows is cut to)
            let beside = dc.cutter.radius() + 0.01;
            let more = |a: f64, e: f64| -> Vec<f64> {
                let len = (e - a).abs();
                let mut stops = vec![len];
                if len > beside + 0.01 {
                    stops.insert(0, beside);
                }
                let mut out = Vec::new();
                let mut from = 0.0;
                for to in stops {
                    if to - from > 1e-6 {
                        let k = (((to - from) / step).ceil() as usize).max(1);
                        out.extend((1..=k).map(|i| {
                            let t = from + (to - from) * i as f64 / k as f64;
                            a + (e - a) * (t / len)
                        }));
                    }
                    from = to;
                }
                out
            };
            let mut all = more(w0, e0);
            all.reverse();
            all.append(&mut rows);
            all.extend(more(w1, e1));
            rows = all;
            (x0, x1, y0, y1)
        }
    };
    // the surface under each point, once for all the levels (the same values every time)
    let cache = std::cell::RefCell::new(std::collections::HashMap::<(u64, u64), f64>::new());
    let surf = |x: f64, y: f64| {
        let key = (x.to_bits(), y.to_bits());
        if let Some(&z) = cache.borrow().get(&key) {
            return z;
        }
        let mut z = dc.z_at(x, y, floor) + op.leave_z;
        if let Some(t) = wide {
            let (v, own) = if t.clamp == 1 { (y, own_y) } else { (x, own_x) };
            if v < own[0] - 1e-9 || v > own[1] + 1e-9 {
                z = z.max(t.jaws);
            }
        }
        if let Some(k) = keep {
            z = z.max(k.floor(x, y));
        }
        // (past the budget nothing more is kept: the operation is failing)
        if !crate::budget::over() {
            cache.borrow_mut().insert(key, z);
        }
        z
    };
    let top = stock.max[2];
    let feeds = [op.feed, op.plunge_feed];
    b.comment("--- 3D raster ---");
    // (roughing) each row's cuts at the last level that cut there
    let mut cut_rows: Vec<RowCuts> = vec![RowCuts::default(); rows.len()];
    let zs = levels(top, floor + op.leave_z, op.step_down.max(d * 0.05));
    for level in zs {
        if crate::budget::over() {
            break;
        }
        // a level that holds the tool up nowhere is the surface pass itself: every deeper
        // level would cut exactly the same path again, so it is the last
        let held = std::cell::Cell::new(false);
        let z_of = |x: f64, y: f64| {
            let s = surf(x, y);
            if level > s {
                held.set(true);
            }
            s.max(level)
        };
        let mut first = true;
        // face selection: at the safe height until the first run on the faces
        let mut lifted = true;
        // rest roughing: the tool left down where the material ended (see masked_row)
        let mut air: Option<[f64; 2]> = None;
        let mut emitted = 0usize;
        for (&wk, cuts) in rows.iter().zip(cut_rows.iter_mut()) {
            if crate::budget::over() {
                break;
            }
            let row: Vec<[f64; 2]> = if op.angle == 0.0 {
                let m = (((x1 - x0).abs() / op.sample.max(0.01)).ceil() as usize).max(1);
                (0..=m)
                    .map(|i| [x0 + (x1 - x0) * i as f64 / m as f64, wk])
                    .collect()
            } else {
                let Some((t0, t1)) = clip_line(u, w, wk, [x0, x1], [y0, y1]) else {
                    continue;
                };
                let m = (((t1 - t0) / op.sample.max(0.01)).ceil() as usize).max(1);
                (0..=m)
                    .map(|i| {
                        let t = t0 + (t1 - t0) * i as f64 / m as f64;
                        [t * u[0] + wk * w[0], t * u[1] + wk * w[1]]
                    })
                    .collect()
            };
            let reverse = if one_way { backwards } else { emitted % 2 == 1 };
            emitted += 1;
            let row: Vec<[f64; 2]> = if reverse {
                row.into_iter().rev().collect()
            } else {
                row
            };
            // (roughing, the walkthrough: a square base as wide as the block held the tool on
            // its top at every level below it, the same pass again and again, 4 h 55 min)
            // only where this level goes deeper than the one above it
            let deeper = |p: [f64; 2]| {
                !rough || surf(p[0], p[1]) < level + op.step_down.max(d * 0.05) - 1e-6
            };
            // (survey item 29) a finish leaving out the flats: where the tool rests on a level
            // face, the same height a third of its radius round
            let skip = op.skip_flats && !rough;
            let h = dc.cutter.radius() / 3.0;
            let flat = |p: [f64; 2]| {
                let z = [[0.0, 0.0], [h, 0.0], [-h, 0.0], [0.0, h], [0.0, -h]]
                    .map(|o| surf(p[0] + o[0], p[1] + o[1]));
                let (lo, hi) = z
                    .iter()
                    .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), &v| {
                        (a.min(v), b.max(v))
                    });
                hi - lo < FLAT_SAME
            };
            // (survey item 21) the shallow side of a steep/shallow split: where the tool's
            // surface is at most `max_slope` steep
            let shallow = |p: [f64; 2]| {
                if rough || op.max_slope <= 0.0 {
                    return true;
                }
                let e = op.sample.max(0.05);
                let gx = (surf(p[0] + e, p[1]) - surf(p[0] - e, p[1])) / (2.0 * e);
                let gy = (surf(p[0], p[1] + e) - surf(p[0], p[1] - e)) / (2.0 * e);
                gx.dhypot(gy).datan().to_degrees() <= op.max_slope
            };
            if skip
                || sel.is_some()
                || rest.is_some()
                || bigger.is_some()
                || (!rough && op.max_slope > 0.0)
                || (rough && row.iter().any(|&p| !deeper(p)))
            {
                // on the selected faces, (rest roughing) where material is left above the
                // pass, and (rest finishing) where the earlier finish's larger tool could not
                // go as deep
                // (rest roughing keeps its own: what is left above the pass; skipping there too
                // let its links at depth cut 0.3 mm into a part)
                let inside = |p: [f64; 2]| {
                    (rest.is_some() || deeper(p))
                        && shallow(p)
                        && sel.is_none_or(|s| on_sel(dc, s, p[0], p[1]))
                        && rest.is_none_or(|r| {
                            r.at(p[0], p[1]) > z_of(p[0], p[1]) + REST_MIN
                                // (and not all of it below this level's layer)
                                && r.bottom_at(p[0], p[1]) < level + op.step_down
                        })
                        && bigger.is_none_or(|g| g.cuts(p[0], p[1]))
                        && !(skip && flat(p))
                };
                // where the levels above cut lower than the block's top: as low as the tool was
                // here (a row climbing a wall goes straight from one sample to the next, above
                // the surface between them: the rapid down to the level's own height went
                // through what that left)
                let before = std::mem::take(cuts);
                let was = |p: [f64; 2]| before.lowest(p, u);
                let from = b.moves.len();
                let p3 = b.p3;
                masked_row(
                    b,
                    &inside,
                    &z_of,
                    &row,
                    safe,
                    top,
                    op,
                    &mut lifted,
                    // (faces picked: beside them stock is left standing, so no gap is crossed
                    // at depth)
                    if sel.is_some() { None } else { rest },
                    &mut air,
                    // (skipping flats: across one at depth or over it, whichever is quicker;
                    // survey item 21: the shallow side's pieces of a row linked across the
                    // steep band on the surface when that is quicker than lifting over it)
                    skip || (!rough && op.max_slope > 0.0 && sel.is_none()),
                    if rough { Some(&was) } else { None },
                    sel.is_some() && rest.is_none() && op.links == "coast",
                );
                if rough {
                    let now = RowCuts::of(&b.moves[from..], p3, u, w, wk);
                    *cuts = if now.0.is_empty() { before } else { now };
                }
                continue;
            }
            let from = b.moves.len();
            let p3 = b.p3;
            let [sx, sy] = row[0];
            let z0 = z_of(sx, sy);
            // the lead-in: from `lead_in` above the surface, a little behind the pass's start,
            // down along the pass at the ramp angle (never below the surface)
            let lead = |b: &mut Builder| {
                let tan = op.ramp_angle.clamp(1.0, 45.0).to_radians().dtan();
                let len = op.lead_in / tan;
                let u = unit2(row[0], row.get(1).copied().unwrap_or(row[0]));
                let n = ((len / op.sample.max(0.05)).ceil() as usize).clamp(2, 200);
                let pts: Vec<[f64; 3]> = (0..=n)
                    .map(|k| {
                        let back = len * (1.0 - k as f64 / n as f64);
                        let (x, y) = (sx - u[0] * back, sy - u[1] * back);
                        [x, y, z_of(x, y) + op.lead_in * (1.0 - k as f64 / n as f64)]
                    })
                    .collect();
                enter(
                    b,
                    safe,
                    pts[0][0],
                    pts[0][1],
                    top + 1.0,
                    pts[0][2],
                    op.plunge_feed,
                );
                for w in pts.windows(2) {
                    let f = descent_feed(w[0], w[1], op.feed, op.plunge_feed, tan);
                    b.line3(w[1][0], w[1][1], w[1][2].max(z_of(w[1][0], w[1][1])), UP, f);
                }
            };
            if first {
                // one entry per level (per pass one-way), from above the uncut stock, so the
                // tool never drops beside material outside the raster area
                if op.lead_in > 0.0 {
                    lead(b);
                } else {
                    enter(b, safe, sx, sy, top + 1.0, z0, op.plunge_feed);
                }
                first = false;
            } else if one_way {
                leave(b, safe);
                if op.lead_in > 0.0 {
                    lead(b);
                } else {
                    enter(b, safe, sx, sy, top + 1.0, z0, op.plunge_feed);
                }
            } else {
                let p = b.p3.expect("inside a level");
                line_refined(b, &z_of, p, [sx, sy, z0], op.tolerance, rough, 0, feeds);
            }
            for q in row.windows(2) {
                // split where the surface rises above the straight move
                line_refined(
                    b,
                    &z_of,
                    [q[0][0], q[0][1], z_of(q[0][0], q[0][1])],
                    [q[1][0], q[1][1], z_of(q[1][0], q[1][1])],
                    op.tolerance,
                    rough,
                    0,
                    feeds,
                );
            }
            if rough {
                *cuts = RowCuts::of(&b.moves[from..], p3, u, w, wk);
            }
        }
        leave(b, safe);
        if !held.get() {
            break;
        }
    }
    Ok(())
}

/// Most grid points a waterline samples the part at.
pub const WATERLINE_MAX_POINTS: usize = 4_000_000;

/// 3D waterline finishing: at each level from the part's top down to `floor` (every
/// `step_down`), the tool goes round where it touches the part at that height: the level's
/// contour on a grid of drop-cutter heights (`sample` apart), followed with the part on the
/// tool's right (climb with a clockwise spindle; conventional: the other way). With
/// `min_slope`, only where the surface is at least that steep (the walls a parallel finish
/// passes down too far apart); shallow stretches are left for it. With `sel` (a drop-cutter on
/// just the faces picked), only where the tool touches those.
pub fn waterline(
    b: &mut Builder,
    dc: &DropCutter3,
    sel: Option<&DropCutter3>,
    stock: &StockBox,
    safe: f64,
    op: &Raster3d,
) -> Result<(), String> {
    let (x0, x1) = (
        op.x_range[0].min(op.x_range[1]),
        op.x_range[0].max(op.x_range[1]),
    );
    let (y0, y1) = (
        op.y_range[0].min(op.y_range[1]),
        op.y_range[0].max(op.y_range[1]),
    );
    let h = op.sample.max(0.02);
    let nx = ((x1 - x0) / h).ceil() as usize + 1;
    let ny = ((y1 - y0) / h).ceil() as usize + 1;
    if nx * ny > WATERLINE_MAX_POINTS {
        return Err(format!(
            "waterline: a {h} mm sample over {:.0} x {:.0} mm is {} points (at most {WATERLINE_MAX_POINTS}): sample coarser",
            x1 - x0,
            y1 - y0,
            nx * ny
        ));
    }
    let floor = op.floor + op.leave_z;
    let px = |i: usize| x0 + (x1 - x0) * i as f64 / (nx - 1).max(1) as f64;
    let py = |j: usize| y0 + (y1 - y0) * j as f64 / (ny - 1).max(1) as f64;
    // the tool's height over each grid point (where it rests on the part, plus what is left)
    let mut v = vec![floor; nx * ny];
    for j in 0..ny {
        if crate::budget::over() {
            return Ok(());
        }
        for i in 0..nx {
            v[j * nx + i] = (dc.z_at(px(i), py(j), op.floor) + op.leave_z).max(floor);
        }
    }
    let top = v
        .iter()
        .cloned()
        .fold(f64::NEG_INFINITY, f64::max)
        .min(stock.max[2]);
    let at = |i: usize, j: usize| v[j * nx + i];
    // (faces picked) whether the tool over a grid point rests on them, once for all the levels
    let seen: Vec<std::cell::Cell<Option<bool>>> = vec![Default::default(); nx * ny];
    let picked = |i: usize, j: usize| {
        sel.is_none_or(|s| {
            let c = &seen[j * nx + i];
            c.get().unwrap_or_else(|| {
                let on = on_sel(dc, s, px(i), py(j));
                c.set(Some(on));
                on
            })
        })
    };
    // the surface's steepness at a cell (degrees), from its corners
    let steep = |i: usize, j: usize| {
        let gx = ((at(i + 1, j) - at(i, j)) + (at(i + 1, j + 1) - at(i, j + 1))) / (2.0 * h);
        let gy = ((at(i, j + 1) - at(i, j)) + (at(i + 1, j + 1) - at(i + 1, j))) / (2.0 * h);
        gx.dhypot(gy).datan().to_degrees()
    };
    // how far above its level the tool may touch the part
    let tol = op.tolerance.clamp(1e-3, 0.02);
    let over = |p: [f64; 2], z: f64| (dc.z_at(p[0], p[1], op.floor) + op.leave_z).max(floor) - z;
    // a grid edge's id: 2 * point + (0 along X, 1 along Y)
    let known = std::cell::RefCell::new(std::collections::HashMap::<(usize, u64), [f64; 2]>::new());
    let edge_point = |e: usize, z: f64| -> [f64; 2] {
        if let Some(&p) = known.borrow().get(&(e, z.to_bits())) {
            return p;
        }
        let (k, dir) = (e / 2, e % 2);
        let (i, j) = (k % nx, k / nx);
        let (a, bv, q) = if dir == 0 {
            (at(i, j), at(i + 1, j), [px(i), px(i + 1), py(j), py(j)])
        } else {
            (at(i, j), at(i, j + 1), [px(i), px(i), py(j), py(j + 1)])
        };
        let t = if (bv - a).abs() < 1e-12 {
            0.5
        } else {
            ((z - a) / (bv - a)).clamp(0.0, 1.0)
        };
        let mix = |t: f64| [q[0] + (q[1] - q[0]) * t, q[2] + (q[3] - q[2]) * t];
        // (between two points either side of a wall the surface is not the straight line: there
        // the tool went into the wall by as much as the sample) off it: where the tool rests at
        // this height, or beside the wall
        let mut p = mix(t);
        let d = over(p, z);
        if d > tol || d < -4.0 * tol {
            // (lo in the part, hi clear of it)
            let (mut lo, mut hi) = if a > bv { (0.0, 1.0) } else { (1.0, 0.0) };
            if d > 0.0 {
                lo = t;
            } else {
                hi = t;
            }
            while (hi - lo).abs() * h > 5e-4 {
                let m = 0.5 * (lo + hi);
                if over(mix(m), z) > 0.0 {
                    lo = m;
                } else {
                    hi = m;
                }
            }
            p = mix(hi);
        }
        known.borrow_mut().insert((e, z.to_bits()), p);
        p
    };
    // the contour from `a` to `b` at `z`, bent out where the straight move would cut in between
    // (the part on its right climbing, on its left otherwise)
    #[allow(clippy::too_many_arguments)]
    fn bend(
        over: &dyn Fn([f64; 2], f64) -> f64,
        z: f64,
        tol: f64,
        side: f64,
        a: [f64; 2],
        b: [f64; 2],
        depth: u32,
        out: &mut Vec<[f64; 2]>,
    ) {
        let l = (b[0] - a[0]).dhypot(b[1] - a[1]);
        if depth < 6 && l > STEEP_STEP {
            let m = [0.5 * (a[0] + b[0]), 0.5 * (a[1] + b[1])];
            if over(m, z) > tol {
                let n = [-side * (b[1] - a[1]) / l, side * (b[0] - a[0]) / l];
                let at = |d: f64| [m[0] + n[0] * d, m[1] + n[1] * d];
                let mut hi = 0.002;
                while hi < l && over(at(hi), z) > 0.5 * tol {
                    hi *= 1.7;
                }
                if hi < l {
                    bend(over, z, tol, side, a, at(hi), depth + 1, out);
                    bend(over, z, tol, side, at(hi), b, depth + 1, out);
                    return;
                }
            }
        }
        out.push(b);
    }
    let climb = op.direction != "conventional";
    let feeds = [op.feed, op.plunge_feed];
    let _ = feeds;
    b.comment("--- 3D waterline ---");
    let mut last: Option<[f64; 2]> = None;
    // (survey item 29) flats: a level just above each (its cells on it not above it)
    let flats = if op.flat_levels || op.flat_finish {
        flat_heights(dc, op.x_range, op.y_range)
    } else {
        Vec::new()
    };
    // (survey item 30) a scallop target: each level as far below the last as the shallowest
    // wall cut between them leaves that scallop, at most the step-down apart
    let mut zs = if op.scallop > 0.0 {
        let mut slopes: Vec<(f64, f64, f64)> = Vec::new();
        for j in 0..ny - 1 {
            for i in 0..nx - 1 {
                let c = [at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)];
                let lo = c.iter().copied().fold(f64::INFINITY, f64::min);
                let hi = c.iter().copied().fold(f64::NEG_INFINITY, f64::max);
                if hi - lo < 1e-6 || hi <= floor + 1e-9 {
                    continue;
                }
                let s = steep(i, j);
                if s < op.min_slope.max(1.0) {
                    continue;
                }
                let ij = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)];
                if !ij.iter().any(|&(a, bb)| picked(a, bb)) {
                    continue;
                }
                slopes.push((lo, hi, s));
            }
        }
        cusp_levels(
            top,
            floor,
            op.step_down.max(0.01),
            op.scallop,
            dc.cutter,
            &slopes,
        )
    } else {
        levels(top, floor, op.step_down.max(0.01))
    };
    // (survey item 29) and a level at each flat
    if op.flat_levels || op.flat_finish {
        zs = with_flat_levels(zs, &flats, op.leave_z + FLAT_LIFT, top, floor);
    }
    for z in zs {
        if crate::budget::over() {
            break;
        }
        // the level's contour: per cell, oriented segments (edge to edge) with the part
        // (above the level) on the right when climbing
        let mut segs: Vec<(usize, usize)> = Vec::new();
        for j in 0..ny - 1 {
            for i in 0..nx - 1 {
                let c = [at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)];
                let up = c.map(|vv| vv > z);
                if up.iter().all(|&u| u) || up.iter().all(|&u| !u) {
                    continue;
                }
                // (a contour runs round what stands above it: that has to be the faces picked)
                let ij = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)];
                if !(0..4).any(|q| up[q] && picked(ij[q].0, ij[q].1)) {
                    continue;
                }
                if op.min_slope > 0.0 && steep(i, j) < op.min_slope {
                    continue;
                }
                let k = j * nx + i;
                // the cell's edges: bottom, right, top, left (between corners 0-1, 1-2, 2-3, 3-0)
                let edges = [2 * k, 2 * (k + 1) + 1, 2 * (k + nx), 2 * k + 1];
                let cross: Vec<usize> = (0..4).filter(|&e| up[e] != up[(e + 1) % 4]).collect();
                let pairs: Vec<(usize, usize)> = if cross.len() == 2 {
                    vec![(cross[0], cross[1])]
                } else {
                    // a saddle: the middle decides which corners join
                    let mid = c.iter().sum::<f64>() / 4.0 > z;
                    if mid == up[0] {
                        vec![(0, 1), (2, 3)]
                    } else {
                        vec![(0, 3), (1, 2)]
                    }
                };
                for (ea, eb) in pairs {
                    // which side of a -> b the part (above) is on
                    let (pa, pb) = (edge_point(edges[ea], z), edge_point(edges[eb], z));
                    let corner = (0..4)
                        .find(|&q| up[q])
                        .map(|q| {
                            [
                                [px(i), py(j)],
                                [px(i + 1), py(j)],
                                [px(i + 1), py(j + 1)],
                                [px(i), py(j + 1)],
                            ][q]
                        })
                        .unwrap();
                    let cross_z = (pb[0] - pa[0]) * (corner[1] - pa[1])
                        - (pb[1] - pa[1]) * (corner[0] - pa[0]);
                    let (sa, sb) = if (cross_z < 0.0) == climb {
                        (edges[ea], edges[eb])
                    } else {
                        (edges[eb], edges[ea])
                    };
                    segs.push((sa, sb));
                }
            }
        }
        // chained into runs: each segment's end is the next one's start
        let mut by_start: std::collections::HashMap<usize, usize> =
            std::collections::HashMap::new();
        let mut ends: std::collections::HashSet<usize> = std::collections::HashSet::new();
        for (k, &(a, e)) in segs.iter().enumerate() {
            by_start.insert(a, k);
            ends.insert(e);
        }
        let mut used = vec![false; segs.len()];
        let mut runs: Vec<Vec<[f64; 2]>> = Vec::new();
        // open runs first (from a segment nothing leads into), then the closed loops
        let order: Vec<usize> = (0..segs.len())
            .filter(|&k| !ends.contains(&segs[k].0))
            .chain(0..segs.len())
            .collect();
        for k0 in order {
            if used[k0] {
                continue;
            }
            let mut pts = vec![edge_point(segs[k0].0, z)];
            let mut k = k0;
            loop {
                used[k] = true;
                pts.push(edge_point(segs[k].1, z));
                match by_start.get(&segs[k].1) {
                    Some(&n) if !used[n] => k = n,
                    _ => break,
                }
            }
            if pts.len() >= 2 {
                let side = if climb { 1.0 } else { -1.0 };
                let mut fine = vec![pts[0]];
                for w in pts.windows(2) {
                    bend(&over, z, tol, side, w[0], w[1], 0, &mut fine);
                }
                runs.push(fine);
            }
        }
        // nearest first
        while !runs.is_empty() {
            let from = last.unwrap_or(runs[0][0]);
            let k = (0..runs.len())
                .min_by(|&a, &c| {
                    let d = |r: &Vec<[f64; 2]>| (r[0][0] - from[0]).dhypot(r[0][1] - from[1]);
                    d(&runs[a]).total_cmp(&d(&runs[c]))
                })
                .unwrap();
            let run = runs.swap_remove(k);
            let [sx, sy] = run[0];
            enter(
                b,
                safe,
                sx,
                sy,
                z + op.step_down.max(0.5),
                z,
                op.plunge_feed,
            );
            for q in run.iter().skip(1) {
                b.line3(q[0], q[1], z, UP, op.feed);
            }
            leave(b, safe);
            last = run.last().copied();
        }
    }
    if op.flat_finish {
        let so = if op.flat_stepover > 0.0 {
            op.flat_stepover
        } else {
            0.8 * dc.cutter.radius()
        };
        for &f in &flats {
            let z = f + op.leave_z;
            if z < floor - 1e-6 || z > stock.max[2] - 1e-3 || crate::budget::over() {
                continue;
            }
            flat_pass(b, dc, sel, safe, op, z, so, (x0, x1), (y0, y1));
        }
    }
    Ok(())
}

/// The lift of a waterline level at a flat (mm): above it by as little as keeps the flat's own
/// cells (at its height to rounding) below the level.
const FLAT_LIFT: f64 = 1e-4;

/// (survey item 29) Passes along X `so` apart across where the tool rests at `z` (its flat,
/// plus the stock left), zigzag, each run's ends found to 0.01 mm; to the next run at that height
/// when the straight way there stays on the flat, over it otherwise.
#[allow(clippy::too_many_arguments)]
fn flat_pass(
    b: &mut Builder,
    dc: &DropCutter3,
    sel: Option<&DropCutter3>,
    safe: f64,
    op: &Raster3d,
    z: f64,
    so: f64,
    (x0, x1): (f64, f64),
    (y0, y1): (f64, f64),
) {
    const ON: f64 = 0.003;
    let on = |p: [f64; 2]| {
        (dc.z_at(p[0], p[1], op.floor) + op.leave_z - z).abs() < ON
            && sel.is_none_or(|s| on_sel(dc, s, p[0], p[1]))
    };
    let h = op.sample.max(0.02);
    let n = ((y1 - y0) / so).ceil().max(1.0) as usize;
    let nx = ((x1 - x0) / h).ceil().max(1.0) as usize;
    let edge = |a: [f64; 2], c: [f64; 2]| {
        // (a on it, c off it)
        let (mut lo, mut hi) = (0.0, 1.0);
        while (hi - lo) * (c[0] - a[0]).abs() > 0.01 {
            let m = 0.5 * (lo + hi);
            if on([a[0] + (c[0] - a[0]) * m, a[1]]) {
                lo = m;
            } else {
                hi = m;
            }
        }
        [a[0] + (c[0] - a[0]) * lo, a[1]]
    };
    b.comment(format!("--- flat finish at Z{z:.3} ---"));
    let mut at: Option<[f64; 2]> = None;
    let mut forward = true;
    for k in 0..=n {
        let y = y0 + (y1 - y0) * k as f64 / n as f64;
        let px = |i: usize| x0 + (x1 - x0) * i as f64 / nx as f64;
        let mut runs: Vec<([f64; 2], [f64; 2])> = Vec::new();
        let mut start: Option<[f64; 2]> = None;
        let mut prev = [px(0), y];
        for i in 0..=nx {
            let q = [px(i), y];
            let here = on(q);
            match (start, here) {
                (None, true) => start = Some(if i == 0 { q } else { edge(q, prev) }),
                (Some(s0), false) => {
                    runs.push((s0, edge(prev, q)));
                    start = None;
                }
                _ => {}
            }
            prev = q;
        }
        if let Some(s0) = start {
            runs.push((s0, prev));
        }
        if runs.is_empty() {
            continue;
        }
        if !forward {
            runs.reverse();
            for r in runs.iter_mut() {
                *r = (r.1, r.0);
            }
        }
        forward = !forward;
        for (a, c) in runs {
            let link = at.is_some_and(|p| {
                let m = ((p[0] - a[0]).dhypot(p[1] - a[1]) / h).ceil().max(1.0) as usize;
                (0..=m).all(|t| {
                    let t = t as f64 / m as f64;
                    on([p[0] + (a[0] - p[0]) * t, p[1] + (a[1] - p[1]) * t])
                })
            });
            if link {
                b.line3(a[0], a[1], z, UP, op.feed);
            } else {
                if at.is_some() {
                    leave(b, safe);
                }
                enter(b, safe, a[0], a[1], z + 1.0, z, op.plunge_feed);
            }
            b.line3(c[0], c[1], z, UP, op.feed);
            at = Some(c);
        }
    }
    if at.is_some() {
        leave(b, safe);
    }
}

/// Where the tool rests on the selected faces (see [`super::rotary_finish::on_faces`]).
/// The grid a ring finish's area is sampled on: a third of the stepover, 0.05 to 0.5 mm.
fn rings_cell(step: f64) -> f64 {
    (step / 3.0).clamp(0.05, 0.5)
}

/// (Kiri:Moto set, K5) The tool-centre rings of an area, from its edge in, `step` apart: the
/// area is where `inside` holds on a grid `h` mm apart over `x` x `y`; its distance in from the
/// edge (a Euclidean distance transform of the grid) traced at each ring's distance. Outermost
/// first; each closed (its first point again at the end), counter-clockwise round the outside.
pub fn area_rings(
    x: [f64; 2],
    y: [f64; 2],
    h: f64,
    step: f64,
    inside: &dyn Fn([f64; 2]) -> bool,
) -> Vec<Vec<[f64; 2]>> {
    let (x0, x1) = (x[0].min(x[1]), x[0].max(x[1]));
    let (y0, y1) = (y[0].min(y[1]), y[0].max(y[1]));
    // a cell of margin round it: outside
    let (gx, gy) = (x0 - h, y0 - h);
    let nx = (((x1 - x0) / h).ceil() as usize + 3).max(3);
    let ny = (((y1 - y0) / h).ceil() as usize + 3).max(3);
    let mut mask = vec![false; nx * ny];
    for j in 1..ny - 1 {
        for i in 1..nx - 1 {
            let p = [gx + i as f64 * h, gy + j as f64 * h];
            if p[0] <= x1 + 1e-9 && p[1] <= y1 + 1e-9 {
                mask[j * nx + i] = inside(p);
            }
        }
    }
    let d2 = edt(&mask, nx, ny);
    // inside: how far in (to the middle between this sample and the nearest outside one)
    let d: Vec<f64> = mask
        .iter()
        .zip(&d2)
        .map(|(&m, &q)| if m { (q.sqrt() - 0.5) * h } else { -0.5 * h })
        .collect();
    let field = crate::offset::DistanceField {
        x0: gx,
        y0: gy,
        h,
        nx,
        ny,
        d,
    };
    let deepest = field.max();
    if deepest <= 0.0 {
        return Vec::new();
    }
    let mut levels = Vec::new();
    // (the first half a sample in: the area's edge, on its side)
    let mut l = 0.5 * h;
    while l < deepest {
        levels.push(l);
        l += step;
    }
    if let Some(&last) = levels.last() {
        if deepest - last > 0.6 * step {
            levels.push(0.5 * (deepest + last));
        }
    }
    let mut out = Vec::new();
    for level in levels {
        for lp in field.loops(level) {
            let mut lp = crate::offset::simplify(&lp, 0.25 * h);
            // (the edge is found between samples: held to the ranges)
            for q in &mut lp {
                q[0] = q[0].clamp(x0, x1);
                q[1] = q[1].clamp(y0, y1);
            }
            if lp.len() < 4 {
                continue;
            }
            if lp.first() != lp.last() {
                lp.push(lp[0]);
            }
            out.push(lp);
        }
    }
    out
}

/// Squared distance (in cells) from each cell of `mask` to the nearest cell that is not in it
/// (Felzenszwalb and Huttenlocher's transform, by rows then columns).
fn edt(mask: &[bool], nx: usize, ny: usize) -> Vec<f64> {
    const FAR: f64 = 1e20;
    let mut g: Vec<f64> = mask.iter().map(|&m| if m { FAR } else { 0.0 }).collect();
    let line = |f: &[f64]| -> Vec<f64> {
        let n = f.len();
        let mut out = vec![0.0; n];
        let mut v = vec![0usize; n];
        let mut z = vec![0.0f64; n + 1];
        let mut k = 0usize;
        z[0] = f64::NEG_INFINITY;
        z[1] = f64::INFINITY;
        for q in 1..n {
            loop {
                let p = v[k];
                let s = ((f[q] + (q * q) as f64) - (f[p] + (p * p) as f64))
                    / (2.0 * (q as f64 - p as f64));
                if s <= z[k] && k > 0 {
                    k -= 1;
                    continue;
                }
                if s <= z[k] {
                    // (k = 0: replaces the first)
                    v[0] = q;
                    z[1] = f64::INFINITY;
                    break;
                }
                k += 1;
                v[k] = q;
                z[k] = s;
                z[k + 1] = f64::INFINITY;
                break;
            }
        }
        k = 0;
        for (q, o) in out.iter_mut().enumerate() {
            while z[k + 1] < q as f64 {
                k += 1;
            }
            let p = v[k];
            *o = (q as f64 - p as f64).powi(2) + f[p];
        }
        out
    };
    for j in 0..ny {
        let row = line(&g[j * nx..(j + 1) * nx]);
        g[j * nx..(j + 1) * nx].copy_from_slice(&row);
    }
    for i in 0..nx {
        let col: Vec<f64> = (0..ny).map(|j| g[j * nx + i]).collect();
        let col = line(&col);
        for j in 0..ny {
            g[j * nx + i] = col[j];
        }
    }
    g
}

/// (K5) A 3D parallel finish in rings: the area (the X and Y ranges; with faces picked, where the
/// tool rests on them) cut ring by ring from its edge in, each dropped onto the surface, the next
/// reached at depth when the way there stays in the area.
#[allow(clippy::too_many_arguments)]
fn rings_on(
    b: &mut Builder,
    dc: &DropCutter3,
    sel: Option<&DropCutter3>,
    rest: Option<&RestMap>,
    bigger: Option<&RestFinish>,
    stock: &StockBox,
    safe: f64,
    op: &Raster3d,
    step: f64,
) -> Result<(), String> {
    let floor = op.floor;
    let d = 2.0 * dc.cutter.radius();
    let in_area = |p: [f64; 2]| sel.is_none_or(|s| on_sel(dc, s, p[0], p[1]));
    let h = rings_cell(step);
    let mut rings = area_rings(op.x_range, op.y_range, h, step, &in_area);
    if rings.is_empty() {
        return Err("rings: no area to finish (the ranges, or the faces picked, are empty)".into());
    }
    let climb = op.direction != "conventional";
    for r in &mut rings {
        // (anticlockwise round the outside: climb with a clockwise spindle; resampled at the
        // sample spacing)
        let mut area2 = 0.0;
        for w in r.windows(2) {
            area2 += w[0][0] * w[1][1] - w[1][0] * w[0][1];
        }
        if (area2 > 0.0) != climb {
            r.reverse();
        }
        let mut q = vec![r[0]];
        for w in r.windows(2) {
            let len = (w[1][0] - w[0][0]).dhypot(w[1][1] - w[0][1]);
            let m = ((len / op.sample.max(0.01)).ceil() as usize).max(1);
            for k in 1..=m {
                let t = k as f64 / m as f64;
                q.push([
                    w[0][0] + (w[1][0] - w[0][0]) * t,
                    w[0][1] + (w[1][1] - w[0][1]) * t,
                ]);
            }
        }
        *r = q;
    }
    let surf = |x: f64, y: f64| dc.z_at(x, y, floor) + op.leave_z;
    let top = stock.max[2];
    b.comment("--- 3D finish: rings ---");
    for level in levels(top, floor + op.leave_z, op.step_down.max(d * 0.05)) {
        if crate::budget::over() {
            break;
        }
        let held = std::cell::Cell::new(false);
        let z_of = |x: f64, y: f64| {
            let s = surf(x, y);
            if level > s {
                held.set(true);
            }
            s.max(level)
        };
        // (on the faces picked, tested along each ring and its link as rows test theirs: a ring is
        // in the area only to its grid, and a link from the last one is a straight line; across a
        // through-hole in the faces either dropped the tool down the hole, to the level, past the
        // part's bottom: kiri_set, Z-20.6 with the floor at the block's bottom)
        let inside = |p: [f64; 2]| {
            in_area(p)
                && rest.is_none_or(|r| {
                    r.at(p[0], p[1]) > z_of(p[0], p[1]) + REST_MIN
                        && r.bottom_at(p[0], p[1]) < level + op.step_down
                })
                && bigger.is_none_or(|g| g.cuts(p[0], p[1]))
        };
        let mut lifted = true;
        let mut air: Option<[f64; 2]> = None;
        let mut at: Option<[f64; 2]> = None;
        for r in &rings {
            if crate::budget::over() {
                break;
            }
            // from where the last one ended: the nearest point of this one first, round it
            let n = r.len() - 1;
            let k = at.map_or(0, |a| {
                (0..n)
                    .min_by(|&i, &j| {
                        let di = (r[i][0] - a[0]).dhypot(r[i][1] - a[1]);
                        let dj = (r[j][0] - a[0]).dhypot(r[j][1] - a[1]);
                        di.total_cmp(&dj)
                    })
                    .unwrap_or(0)
            });
            let ring: Vec<[f64; 2]> = (0..=n).map(|i| r[(k + i) % n]).collect();
            masked_row(
                b,
                &inside,
                &z_of,
                &ring,
                safe,
                top,
                op,
                &mut lifted,
                None,
                &mut air,
                false,
                None,
                // (rings link at depth themselves: no coasting, as before main's coast links)
                false,
            );
            at = ring.last().copied();
        }
        leave(b, safe);
        if !held.get() {
            break;
        }
    }
    Ok(())
}

fn on_sel(dc: &DropCutter3, sel: &DropCutter3, x: f64, y: f64) -> bool {
    super::rotary_finish::on_faces(
        dc.z_at(x, y, f64::NEG_INFINITY),
        sel.z_at(x, y, f64::NEG_INFINITY),
        f64::NEG_INFINITY,
    )
}

/// (survey item 29) A flat for a finish leaving them out: heights round a point within this (mm).
const FLAT_SAME: f64 = 0.002;

/// About how fast the machine rapids (mm/min), for choosing between a link at depth and a
/// lift: a guess on the slow side.
const RAPID_GUESS: f64 = 3000.0;
/// The feed a hop over what is left goes across at (mm/min): below the safe height it is not a
/// rapid, but faster than cutting (five times the feed, at most 2000).
pub(crate) fn air_feed(feed: f64) -> f64 {
    feed.max((5.0 * feed).min(2000.0))
}
/// And what each rapid costs besides its length (minutes: about 0.15 s of speeding up and
/// slowing down).
const RAPID_OVERHEAD: f64 = 0.0025;

/// One raster row on selected faces, or (rest roughing) where material is left: cut its runs
/// there, finding their edges to 1 um, lifting between runs; a row's first run is reached at
/// depth from the last one when the straight link stays on the faces. With `rest`, the tool
/// comes down from just above the material left (not the block's top), and crosses a gap at
/// depth when that is quicker than lifting (nothing is left there to cut).
#[allow(clippy::too_many_arguments)]
fn masked_row(
    b: &mut Builder,
    inside: &dyn Fn([f64; 2]) -> bool,
    z_of: &dyn Fn(f64, f64) -> f64,
    row: &[[f64; 2]],
    safe: f64,
    top: f64,
    op: &Raster3d,
    lifted: &mut bool,
    rest: Option<&RestMap>,
    air: &mut Option<[f64; 2]>,
    // (roughing: across a gap at depth or over it, whichever is quicker, as rest roughing)
    stay: bool,
    // (roughing: how low the levels above cut here, so a descent comes in just above it)
    cleared: Option<&dyn Fn([f64; 2]) -> f64>,
    // (survey item 47) off the faces and back on: along their edge at depth, where quicker
    coast: bool,
) {
    let feeds = [op.feed, op.plunge_feed];
    let rough = cleared.is_some();
    let lerp =
        |p: [f64; 2], q: [f64; 2], t: f64| [p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t];
    let dist = |p: [f64; 2], q: [f64; 2]| ((q[0] - p[0]).powi(2) + (q[1] - p[1]).powi(2)).sqrt();
    let at = |p: [f64; 2]| [p[0], p[1], z_of(p[0], p[1])];
    // where a descent starts: above the block, or just above what is left there
    let start = |p: [f64; 2], z: f64| {
        rest.map_or(
            cleared.map_or(top + 1.0, |c| (c(p) + REST_CLEAR).min(top + 1.0)),
            |r| (r.at(p[0], p[1]) + REST_CLEAR).min(top + 1.0),
        )
        .max(z)
    };
    let mut prev: Option<[f64; 2]> = None;
    for &q in row {
        let here = inside(q);
        match (*lifted, here) {
            (false, true) => {
                let from = b.p3.expect("cutting");
                // from the last row's end: at depth only if the link stays on the faces (rest
                // roughing: always, as a full pass would)
                let link_ok = prev.is_some() || rest.is_some() || {
                    let a = [from[0], from[1]];
                    let n = ((dist(a, q) / op.sample.max(0.01)).ceil() as usize).max(1);
                    (1..n).all(|k| inside(lerp(a, q, k as f64 / n as f64)))
                };
                let coasted = !link_ok
                    && coast
                    && coast_link(b, inside, z_of, from, q, safe, top, op, feeds, rough);
                if link_ok {
                    line_refined(b, z_of, from, at(q), op.tolerance, rough, 0, feeds);
                } else if !coasted {
                    leave(b, safe);
                    let z = z_of(q[0], q[1]);
                    enter(b, safe, q[0], q[1], start(q, z), z, op.plunge_feed);
                }
            }
            (true, false) => {}
            (false, false) => {
                // leaving: cut to the edge, then up (rest roughing: maybe not)
                if let Some(p) = prev {
                    let e = super::rotary_finish::boundary(p, q, true, &lerp, inside, dist(p, q));
                    let from = b.p3.expect("cutting");
                    line_refined(b, z_of, from, at(e), op.tolerance, rough, 0, feeds);
                }
                if rest.is_some() || stay || coast {
                    *air = b.p3.map(|p| [p[0], p[1]]);
                } else {
                    leave(b, safe);
                }
                *lifted = true;
            }
            (true, true) => {
                // onto the faces (or the material): at their edge
                let e = prev.map_or(q, |p| {
                    super::rotary_finish::boundary(p, q, false, &lerp, inside, dist(p, q))
                });
                let z = z_of(e[0], e[1]);
                let from = b.p3;
                match (air.take(), from, rest) {
                    (Some(a), Some(f), Some(r)) => {
                        // across the gap at depth, or over it just above what is left along
                        // the way: whichever is quicker
                        let s = start(e, z);
                        let n = ((dist(a, e) / r.cell).ceil() as usize).max(1);
                        let hop = (0..=n)
                            .map(|k| r.at_point(lerp(a, e, k as f64 / n as f64)))
                            .fold(f[2].max(s), f64::max)
                            + REST_CLEAR;
                        let hop = hop.min(safe);
                        let lift = ((hop - f[2]) + (hop - s)) / RAPID_GUESS
                            + dist(a, e) / air_feed(op.feed)
                            + 3.0 * RAPID_OVERHEAD
                            + (s - z) / op.plunge_feed.max(1e-6);
                        if dist(a, e) / op.feed.max(1e-6) <= lift {
                            line_refined(b, z_of, f, at(e), op.tolerance, rough, 0, feeds);
                        } else {
                            // (up and down rapid; across at the air feed: a rapid across, below
                            // the safe height, was a low rapid to the G-code's check, a red
                            // issue for every one, Mar's finish test plate 8641 of them)
                            b.rapid3(None, None, Some(hop));
                            b.line3(e[0], e[1], hop, UP, air_feed(op.feed));
                            b.rapid3(None, None, Some(s));
                            b.line3(e[0], e[1], z, UP, op.plunge_feed);
                        }
                    }
                    (Some(a), Some(f), None) if stay => {
                        // (the same, over the part itself: the tool held up on it)
                        let s = start(e, z);
                        let n = ((dist(a, e) / op.sample.max(0.05)).ceil() as usize).max(1);
                        let hop = (0..=n)
                            .map(|k| {
                                let p = lerp(a, e, k as f64 / n as f64);
                                z_of(p[0], p[1])
                            })
                            .fold(f[2].max(s), f64::max)
                            + REST_CLEAR;
                        let hop = hop.min(safe);
                        let lift = ((hop - f[2]) + (hop - s)) / RAPID_GUESS
                            + dist(a, e) / air_feed(op.feed)
                            + 3.0 * RAPID_OVERHEAD
                            + (s - z) / op.plunge_feed.max(1e-6);
                        if dist(a, e) / op.feed.max(1e-6) <= lift {
                            line_refined(b, z_of, f, at(e), op.tolerance, rough, 0, feeds);
                        } else {
                            // (up and down rapid; across at the air feed: a rapid across, below
                            // the safe height, was a low rapid to the G-code's check, a red
                            // issue for every one, Mar's finish test plate 8641 of them)
                            b.rapid3(None, None, Some(hop));
                            b.line3(e[0], e[1], hop, UP, air_feed(op.feed));
                            b.rapid3(None, None, Some(s));
                            b.line3(e[0], e[1], z, UP, op.plunge_feed);
                        }
                    }
                    (Some(_), Some(f), None) if coast => {
                        if !coast_link(b, inside, z_of, f, e, safe, top, op, feeds, rough) {
                            leave(b, safe);
                            enter(b, safe, e[0], e[1], start(e, z), z, op.plunge_feed);
                        }
                    }
                    _ => enter(b, safe, e[0], e[1], start(e, z), z, op.plunge_feed),
                }
                *lifted = false;
                if dist(e, q) > 1e-9 {
                    line_refined(b, z_of, at(e), at(q), op.tolerance, rough, 0, feeds);
                }
            }
        }
        prev = Some(q);
    }
    // one-way passes always come back from above
    if op.pattern == "one_way" && !*lifted {
        leave(b, safe);
        *lifted = true;
    }
}

/// (survey item 47) A link at depth instead of a lift only when it takes this share of the lift
/// at most.
const COAST_SHARE: f64 = 0.5;

/// (survey item 47) From `from` (the tool at depth, on the faces) to `to` on them: along the
/// shortest way that stays on them (`inside`; a grid search, the path then pulled straight
/// where it can be), at depth, when that is quicker than up to the safe height, across and down
/// again. False: no such way, or lifting is quicker (nothing moved).
#[allow(clippy::too_many_arguments)]
fn coast_link(
    b: &mut Builder,
    inside: &dyn Fn([f64; 2]) -> bool,
    z_of: &dyn Fn(f64, f64) -> f64,
    from: [f64; 3],
    to: [f64; 2],
    safe: f64,
    top: f64,
    op: &Raster3d,
    feeds: [f64; 2],
    rough: bool,
) -> bool {
    let a = [from[0], from[1]];
    let dist = |p: [f64; 2], q: [f64; 2]| ((q[0] - p[0]).powi(2) + (q[1] - p[1]).powi(2)).sqrt();
    let straight = dist(a, to);
    let z = z_of(to[0], to[1]);
    // lifting: up, across at a rapid, down to above the block, the plunge
    let lift = ((safe - from[2]) + (safe - (top + 1.0)) + straight) / RAPID_GUESS
        + 3.0 * RAPID_OVERHEAD
        + ((top + 1.0) - z).max(0.0) / op.plunge_feed.max(1e-6);
    // (the guess above is on the slow side: a link at depth is taken only when it takes at most
    // half of it, so it is quicker on a fast machine too)
    let lift = COAST_SHARE * lift;
    let most = lift * op.feed;
    if straight > most {
        return false;
    }
    let h = (0.5 * op.sample.max(0.05)).max(most / 400.0);
    let m = 0.5 * (most - straight) + h;
    let (x0, y0) = (a[0].min(to[0]) - m, a[1].min(to[1]) - m);
    let nx = (((a[0].max(to[0]) + m - x0) / h).ceil() as usize + 1).min(800);
    let ny = (((a[1].max(to[1]) + m - y0) / h).ceil() as usize + 1).min(800);
    let cell = |p: [f64; 2]| -> Option<usize> {
        let i = ((p[0] - x0) / h).round();
        let j = ((p[1] - y0) / h).round();
        (i >= 0.0 && j >= 0.0 && (i as usize) < nx && (j as usize) < ny)
            .then(|| j as usize * nx + i as usize)
    };
    let pt = |c: usize| [x0 + (c % nx) as f64 * h, y0 + (c / nx) as f64 * h];
    let (Some(s), Some(g)) = (cell(a), cell(to)) else {
        return false;
    };
    // Dijkstra on the 8-neighbour grid over the cells on the faces (the ends always allowed)
    let mut ok = vec![0u8; nx * ny];
    let mut best = vec![f64::INFINITY; nx * ny];
    let mut came = vec![usize::MAX; nx * ny];
    let mut heap = std::collections::BinaryHeap::new();
    best[s] = 0.0;
    heap.push((std::cmp::Reverse(0u64), s));
    while let Some((std::cmp::Reverse(dk), c)) = heap.pop() {
        let d = dk as f64 * 1e-6;
        if c == g {
            break;
        }
        if d > best[c] + 1e-6 || d > most {
            continue;
        }
        let (i, j) = ((c % nx) as i64, (c / nx) as i64);
        for (di, dj) in [
            (-1i64, 0i64),
            (1, 0),
            (0, -1),
            (0, 1),
            (-1, -1),
            (1, -1),
            (-1, 1),
            (1, 1),
        ] {
            let (ii, jj) = (i + di, j + dj);
            if ii < 0 || jj < 0 || ii as usize >= nx || jj as usize >= ny {
                continue;
            }
            let n = jj as usize * nx + ii as usize;
            if n != s && n != g {
                if ok[n] == 0 {
                    ok[n] = if inside(pt(n)) { 1 } else { 2 };
                }
                if ok[n] != 1 {
                    continue;
                }
            }
            let nd = d + h * ((di * di + dj * dj) as f64).sqrt();
            if nd < best[n] {
                best[n] = nd;
                came[n] = c;
                heap.push((std::cmp::Reverse((nd * 1e6) as u64), n));
            }
        }
    }
    if !best[g].is_finite() || best[g] > most {
        return false;
    }
    let mut cells = vec![g];
    while let Some(&c) = cells.last() {
        if c == s {
            break;
        }
        cells.push(came[c]);
    }
    cells.reverse();
    let mut path: Vec<[f64; 2]> = cells.iter().map(|&c| pt(c)).collect();
    path[0] = a;
    *path.last_mut().expect("a path") = to;
    // pulled straight: from each point, the farthest one it sees along the faces
    let sees = |p: [f64; 2], q: [f64; 2]| {
        let n = ((dist(p, q) / (0.5 * h)).ceil() as usize).max(1);
        (1..n).all(|k| {
            let t = k as f64 / n as f64;
            inside([p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t])
        })
    };
    let mut pulled = vec![path[0]];
    let mut k = 0;
    while k + 1 < path.len() {
        let mut far = k + 1;
        for t in (k + 2..path.len()).rev() {
            if sees(path[k], path[t]) {
                far = t;
                break;
            }
        }
        pulled.push(path[far]);
        k = far;
    }
    let len: f64 = pulled.windows(2).map(|w| dist(w[0], w[1])).sum();
    if len / op.feed.max(1e-6) > lift {
        return false;
    }
    let mut p = from;
    for q in pulled.into_iter().skip(1) {
        let q3 = [q[0], q[1], z_of(q[0], q[1])];
        line_refined(b, z_of, p, q3, op.tolerance, rough, 0, feeds);
        p = q3;
    }
    true
}

/// A move up or down a wall is split until it goes this far across (mm).
const STEEP_STEP: f64 = 0.02;

/// A finish's line is split where the surface is off it by more than this much of its rise.
/// (A wall between two points is off it by half at one of the quarters; a smooth slope is not.)
const STEEP_SKEW: f64 = 0.1;

/// Whether a finish's straight move between two points on the surface is to be split for a wall
/// between them: longer across than [`STEEP_STEP`], and the surface along it (`zm` at its middle)
/// off it, above or below. (A wall between two of the points shows at one of them.)
pub(super) fn off_line(
    z_of: &dyn Fn(f64, f64) -> f64,
    p0: [f64; 3],
    p1: [f64; 3],
    zm: f64,
    tol: f64,
) -> bool {
    let (across, up) = ((p1[0] - p0[0]).dhypot(p1[1] - p0[1]), (p1[2] - p0[2]).abs());
    across > STEEP_STEP
        && up > 4.0 * tol
        && [0.5, 0.25, 0.75].iter().any(|&t| {
            let z = if t == 0.5 {
                zm
            } else {
                z_of(p0[0] + (p1[0] - p0[0]) * t, p0[1] + (p1[1] - p0[1]) * t)
            };
            (z - (p0[2] + (p1[2] - p0[2]) * t)).abs() > tol.max(STEEP_SKEW * up)
        })
}

/// Across a finish's move, the surface is looked at every this far (mm) for where it stands
/// above the move (see [`above_line`]).
const ABOVE_STEP: f64 = 0.05;

/// Where along a finish's move from `p0` to `p1` the surface `z_of` stands highest above it,
/// if anywhere by more than `tol`: the point on the surface there. Looked at every
/// [`ABOVE_STEP`] across or up, whichever is more (at most 256 points), only on a move longer across than that which
/// falls or rises more than `4 tol` (a level move or a short one is judged at its middle). (The
/// survey's mould core, 2026-12-10: a straight move 7 mm down an 82-degree wall from just past
/// the top's rounded corner passed under the corner, 0.7 mm off at most, its middle and quarters
/// on the wall: 0.012-0.020 mm into the corner, read in 3D.)
pub(super) fn above_line(
    z_of: &dyn Fn(f64, f64) -> f64,
    p0: [f64; 3],
    p1: [f64; 3],
    tol: f64,
) -> Option<[f64; 3]> {
    let (across, up) = ((p1[0] - p0[0]).dhypot(p1[1] - p0[1]), (p1[2] - p0[2]).abs());
    if across <= ABOVE_STEP || up <= 4.0 * tol {
        return None;
    }
    // (as finely up a steep move as across it: on an 82-degree wall a step of 0.05 across is
    // 0.35 up, and the corner it passes under is narrower)
    let n = ((across.max(up) / ABOVE_STEP).ceil() as usize).clamp(2, 256);
    let mut best: Option<([f64; 3], f64)> = None;
    for k in 1..n {
        let t = k as f64 / n as f64;
        let (x, y) = (p0[0] + (p1[0] - p0[0]) * t, p0[1] + (p1[1] - p0[1]) * t);
        let z = z_of(x, y);
        let over = z - (p0[2] + (p1[2] - p0[2]) * t);
        if over > tol && best.is_none_or(|b| over > b.1) {
            best = Some(([x, y, z], over));
        }
    }
    best.map(|b| b.0)
}

/// A line split where the surface at its middle is above it; (`rough`) while it is steeper than
/// 45 degrees and longer across than [`STEEP_STEP`]; and (a finish) while it is that long and the
/// surface along it is not the line, above or below. (Mar's impeller roughed: between two samples
/// the wall of a blade stood nearer one of them, its middle on the low side; the line cut the
/// blade's corner, 2.3 mm down. A finish the same.)
#[allow(clippy::too_many_arguments)]
fn line_refined(
    b: &mut Builder,
    z_of: &dyn Fn(f64, f64) -> f64,
    p0: [f64; 3],
    p1: [f64; 3],
    tol: f64,
    rough: bool,
    depth: u32,
    feed: [f64; 2],
) {
    if depth < 12 {
        let m = [(p0[0] + p1[0]) / 2.0, (p0[1] + p1[1]) / 2.0];
        let zm = z_of(m[0], m[1]);
        let (across, up) = ((p1[0] - p0[0]).dhypot(p1[1] - p0[1]), (p1[2] - p0[2]).abs());
        let wall = if rough {
            across > STEEP_STEP && up > across
        } else {
            off_line(z_of, p0, p1, zm, tol)
        };
        if wall || zm > (p0[2] + p1[2]) / 2.0 + tol {
            let mid = [m[0], m[1], zm];
            line_refined(b, z_of, p0, mid, tol, rough, depth + 1, feed);
            line_refined(b, z_of, mid, p1, tol, rough, depth + 1, feed);
            return;
        }
        // (a finish: the surface above it anywhere along it, not only at its middle and quarters:
        // split there)
        if !rough {
            if let Some(q) = above_line(z_of, p0, p1, tol) {
                line_refined(b, z_of, p0, q, tol, rough, depth + 1, feed);
                line_refined(b, z_of, q, p1, tol, rough, depth + 1, feed);
                return;
            }
        }
    }
    b.line3(
        p1[0],
        p1[1],
        p1[2],
        UP,
        descent_feed(p0, p1, feed[0], feed[1], b.ramp_tan),
    );
}

/// Feed for a move from `p0` to `p1`: a descent no steeper than the ramp (`ramp_tan` =
/// tan(ramp angle)) runs at `feed`; a steeper one so Z never falls faster than `plunge`
/// mm/min, even after the post rounds coordinates to 0.001 mm (whole mm/min, rounded down).
pub fn descent_feed(p0: [f64; 3], p1: [f64; 3], feed: f64, plunge: f64, ramp_tan: f64) -> f64 {
    const ROUND: f64 = 1e-3;
    let dz = p0[2] - p1[2];
    if dz <= -ROUND {
        return feed;
    }
    let across = (p1[0] - p0[0]).dhypot(p1[1] - p0[1]);
    // the post's rounding may make a move up to 2 microns steeper than planned
    if crate::toolpath::gentle_descent(dz + 2.0 * ROUND, across, ramp_tan) {
        return feed;
    }
    let len = ((p1[0] - p0[0]).powi(2) + (p1[1] - p0[1]).powi(2) + dz * dz).sqrt();
    feed.min(
        (plunge * (len - ROUND).max(0.0) / (dz + ROUND))
            .floor()
            .max(1.0),
    )
}

/// Grid cells for adaptive clearing: a 24th of the tool (coarser if the area is huge).
pub(super) fn adaptive_cell(d: f64, w: f64, l: f64) -> f64 {
    let mut h = (d / 24.0).clamp(0.02, 0.5);
    while (w / h) * (l / h) > ADAPTIVE_MAX_CELLS as f64 {
        h *= 1.25;
    }
    h
}

/// Most grid cells an adaptive clearing works on per level.
pub const ADAPTIVE_MAX_CELLS: usize = 1_500_000;

/// The moves of a level's adaptive clearing at height `z` (the material from `z_top` down):
/// rapids over the top between runs, helices at the ramp's angle (or plunges), cuts and
/// links at depth. It ends at the safe height.
use crate::strategy::adaptive::SLOT_FEED;

/// The cells within `rad` of the tool's centre anywhere along a level's moves (its ways in, its
/// helices' circles, its cuts and links sampled half a cell apart).
fn stamp_steps(
    steps: &[crate::strategy::adaptive::Step],
    g: &crate::strategy::adaptive::Grid,
    rad: f64,
) -> Vec<bool> {
    use crate::strategy::adaptive::Step;
    let mut out = vec![false; g.len()];
    let mut mark = |q: [f64; 2], rad: f64| g.disc(q, rad, |c| out[c] = true);
    for st in steps {
        match st {
            Step::Down(q) | Step::Plunge(q) => mark(*q, rad),
            Step::Helix { centre, radius, .. } => mark(*centre, radius + rad),
            Step::Cut(pts) | Step::Link(pts) => {
                for w in pts.windows(2) {
                    let len = (w[1][0] - w[0][0]).dhypot(w[1][1] - w[0][1]);
                    let k = (len / (0.5 * g.h)).ceil().max(1.0) as usize;
                    for i in 0..=k {
                        let t = i as f64 / k as f64;
                        mark(
                            [
                                w[0][0] + (w[1][0] - w[0][0]) * t,
                                w[0][1] + (w[1][1] - w[0][1]) * t,
                            ],
                            rad,
                        );
                    }
                }
            }
        }
    }
    out
}

/// [`adaptive_rough`]'s deep pass: the level's regions (a way in, and the cuts and links after
/// it) that take the stock left in the level's layer slower than `min_rate` (mm3 a second:
/// their cutting and links at the feed, a helix's turns, the way in and out about 1.5 s)
/// dropped: their steps gone, their cells not cut, the material left closed to the levels
/// below. Returns how many were dropped.
#[allow(clippy::too_many_arguments)]
fn drop_slow_regions(
    cl: &mut crate::strategy::adaptive::Cleared,
    g: &crate::strategy::adaptive::Grid,
    open: &mut [bool],
    stock_here: &[bool],
    mat_top: &[f64],
    z: f64,
    layer: f64,
    op: &Raster3d,
    r: f64,
    min_rate: f64,
) -> usize {
    use crate::strategy::adaptive::Step;
    let n = g.len();
    let entry = |s: &Step| matches!(s, Step::Down(_) | Step::Plunge(_) | Step::Helix { .. });
    let mut starts: Vec<usize> = (0..cl.steps.len())
        .filter(|&i| entry(&cl.steps[i]))
        .collect();
    if starts.first() != Some(&0) {
        starts.insert(0, 0);
    }
    let feed = op.feed.max(1.0);
    let mut owner = vec![usize::MAX; n];
    let mut keep = vec![true; cl.steps.len()];
    let mut dropped_cells = vec![false; n];
    let mut kept_cells = vec![false; n];
    // (the cells a region before swept, kept or not: a region after it was planned as if they
    // were cut, its passes only the crumbs between, and takes none of their stock; counted, a
    // short pass after a region left was "quick", 12 mm3 in 2 s, and went down through stock
    // that region was to take)
    let mut swept_before = vec![false; n];
    let mut dropped = 0;
    for (ri, &s0) in starts.iter().enumerate() {
        let s1 = starts.get(ri + 1).copied().unwrap_or(cl.steps.len());
        let mut cells: Vec<usize> = Vec::new();
        let mut secs = 1.5;
        {
            let mut mark = |q: [f64; 2], rad: f64| {
                g.disc(q, rad, |c| {
                    if owner[c] != ri {
                        owner[c] = ri;
                        cells.push(c);
                    }
                })
            };
            for st in &cl.steps[s0..s1] {
                match st {
                    Step::Down(q) | Step::Plunge(q) => mark(*q, r),
                    Step::Helix { centre, radius, .. } => {
                        mark(*centre, radius + r);
                        secs += 2.0 * std::f64::consts::TAU * radius / feed * 60.0;
                    }
                    Step::Cut(pts) | Step::Link(pts) => {
                        for w in pts.windows(2) {
                            let len = (w[1][0] - w[0][0]).dhypot(w[1][1] - w[0][1]);
                            secs += len / feed * 60.0;
                            let k = (len / (0.5 * g.h)).ceil().max(1.0) as usize;
                            for i in 0..=k {
                                let t = i as f64 / k as f64;
                                mark(
                                    [
                                        w[0][0] + (w[1][0] - w[0][0]) * t,
                                        w[0][1] + (w[1][1] - w[0][1]) * t,
                                    ],
                                    r,
                                );
                            }
                        }
                    }
                }
            }
        }
        let vol: f64 = cells
            .iter()
            .filter(|&&c| stock_here[c] && !kept_cells[c] && !swept_before[c])
            .map(|&c| (mat_top[c].min(z + layer) - z).max(0.0) * g.h * g.h)
            .sum();
        for &c in &cells {
            swept_before[c] = true;
        }
        if vol / secs < min_rate {
            dropped += 1;
            keep[s0..s1].iter_mut().for_each(|k| *k = false);
            for c in cells {
                dropped_cells[c] = true;
            }
        } else {
            for c in cells {
                kept_cells[c] = true;
            }
        }
    }
    if dropped == 0 {
        return 0;
    }
    let mut new_index = vec![usize::MAX; cl.steps.len()];
    let mut steps = Vec::new();
    for (i, st) in std::mem::take(&mut cl.steps).into_iter().enumerate() {
        if keep[i] {
            new_index[i] = steps.len();
            steps.push(st);
        }
    }
    cl.steps = steps;
    cl.heavy = std::mem::take(&mut cl.heavy)
        .into_iter()
        .filter(|(i, _)| keep[*i])
        .map(|(i, v)| (new_index[i], v))
        .collect();
    for c in 0..n {
        if dropped_cells[c] && !kept_cells[c] {
            cl.cut[c] = false;
            if stock_here[c] {
                open[c] = false;
            }
        }
    }
    dropped
}

#[allow(clippy::too_many_arguments)]
pub(super) fn emit_adaptive(
    b: &mut Builder,
    cl: &crate::strategy::adaptive::Cleared,
    z: f64,
    entry: &dyn Fn(f64, f64, f64) -> f64,
    safe: f64,
    feed: f64,
    plunge: f64,
    ramp: f64,
    climb: bool,
    body: Option<&dyn Fn(f64, f64) -> f64>,
) {
    use crate::strategy::adaptive::Step;
    // (each way in from just above what is there: the level above, or, where that level
    // never reached, the material still standing under the tool)
    let mut ramped: Option<usize> = None;
    for (si, st) in cl.steps.iter().enumerate() {
        if ramped == Some(si) {
            continue;
        }
        match st {
            Step::Down(q) | Step::Plunge(q) => {
                let zs = entry(q[0], q[1], 0.0).max(z + 0.5);
                // (no full-width plunge where there is stock to go through: down a ramp along
                // the cut that follows, out and back, then that cut from its start)
                let next = match cl.steps.get(si + 1) {
                    Some(Step::Cut(pts))
                        if ramp > 0.0
                            && pts.len() >= 2
                            && (pts[0][0] - q[0]).abs() < 1e-6
                            && (pts[0][1] - q[1]).abs() < 1e-6 =>
                    {
                        Some(pts)
                    }
                    _ => None,
                };
                let len: f64 = next.map_or(0.0, |pts| {
                    pts.windows(2)
                        .map(|w| (w[1][0] - w[0][0]).dhypot(w[1][1] - w[0][1]))
                        .sum()
                });
                match next {
                    Some(pts) if zs > z + 0.55 && len > 1.0 => {
                        let mut lp: Vec<[f64; 2]> = pts.clone();
                        lp.extend(pts.iter().rev().skip(1).copied());
                        // (into the material: at the slot feed)
                        let f = feed * SLOT_FEED;
                        let (k, _) = ramp_along(b, safe, &lp, 0, zs, z, ramp, f, plunge);
                        // back to the start at depth, then the cut
                        for q in lp.iter().skip(k + 1) {
                            b.line3(q[0], q[1], z, UP, f);
                        }
                        let heavy = cl.heavy.iter().find(|h| h.0 == si + 1).map(|h| &h.1);
                        for (i, q) in pts.iter().enumerate().skip(1) {
                            let k = heavy.and_then(|h| h.get(i - 1).copied()).unwrap_or(1.0);
                            b.line3(q[0], q[1], z, UP, feed * k);
                        }
                        ramped = Some(si + 1);
                    }
                    // (a way in with nothing to cut after it: a hole for nothing, left out)
                    _ if !matches!(cl.steps.get(si + 1), Some(Step::Cut(_) | Step::Link(_))) => {}
                    _ => enter(b, safe, q[0], q[1], zs, z, plunge),
                }
            }
            Step::Helix {
                centre,
                radius,
                start,
            } => {
                let side = if climb { 1.0 } else { -1.0 };
                let n = 36;
                let lp: Vec<[f64; 2]> = (0..=n)
                    .map(|i| {
                        let a = start + side * std::f64::consts::TAU * i as f64 / n as f64;
                        [centre[0] + radius * a.dcos(), centre[1] + radius * a.dsin()]
                    })
                    .collect();
                let z_start = entry(centre[0], centre[1], *radius).max(z + 0.5);
                let (k, _) = ramp_along(b, safe, &lp, 0, z_start, z, ramp, feed, plunge);
                // a whole turn at depth, on round to the start
                for i in 1..=(n + (n - k) % n) {
                    let q = lp[(k + i) % n];
                    b.line3(q[0], q[1], z, UP, feed);
                }
            }
            // (a link at depth goes where the tool's centre was never checked for its shank and
            // holder (the cut's footprint round the checked centres): over it, where they need
            // the tool higher, the link is made at that height, the tool down again after it)
            Step::Link(pts) if body.is_some() && pts.len() >= 2 => {
                // (as low as they let it along the way: down at the level where they clear,
                // up only where they need it, as much as they need)
                let need = body.expect("matched");
                let mut path: Vec<[f64; 3]> = Vec::new();
                for w in pts.windows(2) {
                    let len = (w[1][0] - w[0][0]).dhypot(w[1][1] - w[0][1]);
                    let n = (len / 0.1).ceil().max(1.0) as usize;
                    for k in 1..=n {
                        let t = k as f64 / n as f64;
                        let (x, y) = (
                            w[0][0] + (w[1][0] - w[0][0]) * t,
                            w[0][1] + (w[1][1] - w[0][1]) * t,
                        );
                        path.push([x, y, need(x, y).max(z)]);
                    }
                }
                // (each rise begun before it: the height ahead within the tool's radius)
                let r_ahead = 2.0;
                let mut lifted = path.clone();
                for (k, q) in lifted.iter_mut().enumerate() {
                    for o in &path[k..] {
                        if (o[0] - q[0]).dhypot(o[1] - q[1]) > r_ahead {
                            break;
                        }
                        q[2] = q[2].max(o[2]);
                    }
                    for o in path[..k].iter().rev() {
                        if (o[0] - q[0]).dhypot(o[1] - q[1]) > r_ahead {
                            break;
                        }
                        q[2] = q[2].max(o[2]);
                    }
                }
                // (only the corners of the profile: a point dropped where the line past it
                // keeps its height and its heading)
                let mut out: Vec<[f64; 3]> = Vec::new();
                for q in lifted {
                    if out.len() >= 2 {
                        let (a, m) = (out[out.len() - 2], out[out.len() - 1]);
                        let same_z = (a[2] - m[2]).abs() < 1e-6 && (m[2] - q[2]).abs() < 1e-6;
                        let cross = (m[0] - a[0]) * (q[1] - a[1]) - (m[1] - a[1]) * (q[0] - a[0]);
                        if same_z && cross.abs() < 1e-6 {
                            out.pop();
                        }
                    }
                    out.push(q);
                }
                // (a rise straight up where it starts: never into the wall ahead)
                let mut last_z = z;
                for q in out {
                    if q[2] > last_z + 1e-9 {
                        let at = b.p3.unwrap_or([q[0], q[1], z]);
                        b.line3(at[0], at[1], q[2], UP, feed);
                        b.line3(q[0], q[1], q[2], UP, feed);
                    } else if q[2] < last_z - 1e-9 {
                        b.line3(q[0], q[1], last_z, UP, feed);
                        b.line3(q[0], q[1], q[2], UP, plunge);
                    } else {
                        b.line3(q[0], q[1], q[2], UP, feed);
                    }
                    last_z = q[2];
                }
                // (a link ending lifted, the rise begun ahead held past its end too: straight
                // down at the plunge feed to the level before the cut after it. The cut came
                // down from it at the feed, 298 mm/min: the verifier's "Z descends" nine times)
                if last_z > z + 1e-9 {
                    let e = pts[pts.len() - 1];
                    b.line3(e[0], e[1], z, UP, plunge);
                }
            }
            Step::Cut(pts) | Step::Link(pts) => {
                // (a slot, full-width: slower, its load a minute as a step's at the stepover)
                let heavy = cl.heavy.iter().find(|h| h.0 == si).map(|h| &h.1);
                for (i, q) in pts.iter().enumerate().skip(1) {
                    let k = heavy.and_then(|h| h.get(i - 1).copied()).unwrap_or(1.0);
                    b.line3(q[0], q[1], z, UP, feed * k);
                }
            }
        }
    }
    leave(b, safe);
}

/// A pocket cleared adaptively: at each depth the tool comes down a helix (or plunges, with
/// no ramp) and cuts at a steady load (the stepover's width) out to the walls, then laps the
/// walls once.
fn adaptive_pocket(
    b: &mut Builder,
    d: f64,
    stock: &StockBox,
    safe: f64,
    op: &Pocket,
    over: Option<f64>,
) -> Result<(), String> {
    use crate::strategy::adaptive::{clear_level, Grid, Params};
    let r = d / 2.0;
    let paths: Vec<Vec<[f64; 2]>> = if op.paths.is_empty() {
        let [x0, y0, x1, y1] = op.rect;
        if op.rect == [0.0; 4] {
            return Err("a pocket needs a rect or closed paths".into());
        }
        let (x0, x1, y0, y1) = (x0.min(x1), x0.max(x1), y0.min(y1), y0.max(y1));
        vec![vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1], [x0, y0]]]
    } else {
        op.paths.clone()
    };
    let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for q in paths.iter().flatten() {
        for k in 0..2 {
            lo[k] = lo[k].min(q[k]);
            hi[k] = hi[k].max(q[k]);
        }
    }
    let h = adaptive_cell(d, hi[0] - lo[0], hi[1] - lo[1]);
    let field = crate::offset::DistanceField::new(&paths, h, r + 4.0 * h);
    if field.max() <= r + 1e-6 {
        return Err(format!(
            "the pocket is nowhere wide enough for the {d} mm tool"
        ));
    }
    let g = Grid {
        x0: field.x0,
        y0: field.y0,
        h: field.h,
        nx: field.nx,
        ny: field.ny,
    };
    let allowed: Vec<bool> = field.d.iter().map(|&v| v >= r).collect();
    let inside: Vec<bool> = field.d.iter().map(|&v| v > 0.0).collect();
    let mut open = vec![true; g.len()];
    // (pockets climb-mill)
    let climb = true;
    let params = Params {
        r,
        ae: (op.stepover * d).clamp(0.02 * d, d),
        climb,
        helix: if op.ramp > 0.0 { 0.75 * r } else { 0.0 },
        trochoidal: op.slots == "trochoidal",
    };
    // the walls' laps: climb counter-clockwise round the outline, clockwise round islands
    // (kept a tool's radius from the walls all along, round convex corners too: the grid's
    // loop and its simplification cut across them)
    let walls = crate::engrave::Region::new(&paths, r + 4.0 * h);
    // (the smoothing the moves get after: within it of them, both ways)
    let smooth = crate::job::Operation::Pocket(op.clone()).smoothing();
    let laps: Vec<Vec<[f64; 2]>> = field
        .loops(r)
        .into_iter()
        .map(|l| crate::offset::simplify(&l, POCKET_LOOP_TOL))
        .filter(|l| l.len() >= 4)
        .map(|l| crate::offset::keep_clear(&l, r, smooth, &|p| walls.distance(p, r + 4.0 * h)))
        .collect();
    let top = op.top.unwrap_or(stock.max[2]);
    b.comment("--- pocket (adaptive) ---");
    let mut plunges = 0;
    let mut z_top = over.map_or(top, |o| o.max(top));
    for z in pocket_levels(top, op, over) {
        if crate::budget::over() {
            break;
        }
        // (in-process stock: where the block still stands above this level)
        let stock = standing(&inside, &|k| g.point(k), z);
        let cl = clear_level(g, &allowed, &stock, &mut open, params, None);
        plunges += cl.plunges;
        // (a pocket's every level is the same area: in from just above the one before)
        let above = z_top;
        emit_adaptive(
            b,
            &cl,
            z,
            &|_, _, _| above + 0.5,
            safe,
            op.feed,
            op.plunge_feed,
            op.ramp,
            climb,
            None,
        );
        for lp in &laps {
            lap(b, safe, lp, z_top.max(z) + 0.5, z, op.plunge_feed, op.feed);
        }
        z_top = z;
    }
    if plunges > 0 {
        b.warnings.push(format!(
            "adaptive pocket: {plunges} plunge(s) straight into the material (no room for a helix, or no ramp)"
        ));
    }
    Ok(())
}

/// 3D roughing cleared adaptively: at each level, the tool cuts at a steady load (the
/// stepover's width) wherever it can stand without cutting into the part (plus what is
/// left for the finish), coming down a helix (or plunging) where nothing is open, linking at
/// depth across what it has cleared. `stock_top` is the material's top at a point (the stock,
/// or what the operations before left), `stock_bottom` its bottom (a block carried over from
/// an earlier setup: cut from its other side). `stock_x`: where along X the stock really is
/// when `stock` is only the box round the part (a bar on the 4th axis, indexed: it goes on
/// past the part's ends, towards the chuck).
#[allow(clippy::too_many_arguments)]
pub fn adaptive_rough(
    b: &mut Builder,
    dc: &DropCutter3,
    stock_top: &dyn Fn(f64, f64) -> f64,
    stock_bottom: &dyn Fn(f64, f64) -> f64,
    stock: &StockBox,
    stock_x: Option<[f64; 2]>,
    safe: f64,
    op: &Raster3d,
    wide: Option<&ToBlock>,
    sel: Option<&DropCutter3>,
    // the top of the vise's jaws, beside the block's faces on the axis they clamp along
    jaw_top: Option<f64>,
    orient: crate::job::JawOrient,
    keep: Option<&Keep>,
) -> Result<(), String> {
    use crate::strategy::adaptive::{clear_level, Grid, Params};
    let r = dc.cutter.radius();
    let d = 2.0 * r;
    let (x0, x1) = (
        op.x_range[0].min(op.x_range[1]),
        op.x_range[0].max(op.x_range[1]),
    );
    let (y0, y1) = (
        op.y_range[0].min(op.y_range[1]),
        op.y_range[0].max(op.y_range[1]),
    );
    // (Mar's impeller in the vise: up to a radius past the range, the tool's edge went 0.4 mm
    // into the jaws) where the tool's edge would pass the block's Y faces, or come within
    // JAW_SIDE of them, it stays above the jaws
    let real_r = r - op.leave_xy.max(0.0);
    let cax = orient.clamp_axis();
    let clear_y = [
        stock.min[cax] + real_r + JAW_SIDE,
        stock.max[cax] - real_r - JAW_SIDE,
    ];
    let (c0, c1) = if cax == 1 { (y0, y1) } else { (x0, x1) };
    let jaws = jaw_top.map(|t| t + JAW_CLEAR);
    if let Some(j) = jaws {
        if op.floor + op.leave_z < j - 1e-6 && (c0 < clear_y[0] - 1e-6 || c1 > clear_y[1] + 1e-6) {
            b.warnings.push(format!(
                "adaptive roughing: the stock beside the vise jaws is left below Z{j:.3} (they stand up to Z{:.3}); grip less of the block, or a wider block clears it",
                j - JAW_CLEAR
            ));
        }
    }
    // out to the block's edges
    let ([x0, x1], [y0, y1]) = wide.map_or(([x0, x1], [y0, y1]), |t| (t.x, t.y));
    // the tool's reach round the range (and its centre there, beside the stock: in the air,
    // to come in from the side)
    let m = 2.0 * r + d / 12.0;
    let h = adaptive_cell(d, x1 - x0 + 2.0 * m, y1 - y0 + 2.0 * m);
    let g = Grid {
        x0: x0 - m,
        y0: y0 - m,
        h,
        nx: ((x1 - x0 + 2.0 * m) / h).ceil() as usize + 1,
        ny: ((y1 - y0 + 2.0 * m) / h).ceil() as usize + 1,
    };
    let n = g.len();
    // the tool's lowest over each point (inside the range), and the material's top
    let mut surf = vec![f64::INFINITY; n];
    let mut top_at = vec![f64::NEG_INFINITY; n];
    let mut bot_at = vec![f64::NEG_INFINITY; n];
    let mut part_at = vec![f64::NEG_INFINITY; n];
    for c in 0..n {
        if c % g.nx == 0 && crate::budget::over() {
            return Ok(());
        }
        let p = g.point(c);
        let in_range =
            p[0] >= x0 - 1e-9 && p[0] <= x1 + 1e-9 && p[1] >= y0 - 1e-9 && p[1] <= y1 + 1e-9;
        // (the overhang fixture's 3+1 roughing: the bar past the part's end, towards the chuck,
        // taken for air: the tool came in from the side there and rapids went into it)
        let [sx0, sx1] = stock_x.unwrap_or([stock.min[0], stock.max[0]]);
        let inside_block = p[0] >= sx0.min(stock.min[0])
            && p[0] <= sx1.max(stock.max[0])
            && p[1] >= stock.min[1]
            && p[1] <= stock.max[1];
        // beside the range only off the stock (within the tool's radius of the range)
        let near_range = (p[0] - p[0].clamp(x0, x1)).dhypot(p[1] - p[1].clamp(y0, y1)) <= r;
        // (the impeller past its nose: the tool kept inside the range reached the stock there
        // only late, beside the blades, and slotted it 6-9 mm deep) within a tool's radius of
        // the range the tool may stand over the stock too, where it misses the part: that
        // stock is cleared a level at a time
        // (faces picked: the tool stands only where it would come down on them)
        if (in_range || near_range) && sel.is_none_or(|s| on_sel(dc, s, p[0], p[1])) {
            surf[c] = dc.z_at(p[0], p[1], op.floor) + op.leave_z;
            if let Some(j) = jaws {
                if p[cax] < clear_y[0] - 1e-9 || p[cax] > clear_y[1] + 1e-9 {
                    surf[c] = surf[c].max(j);
                }
            }
            if let Some(k) = keep {
                surf[c] = surf[c].max(k.floor(p[0], p[1]));
            }
        }
        if inside_block {
            top_at[c] = stock_top(p[0], p[1]);
            bot_at[c] = stock_bottom(p[0], p[1]);
            // (the walkthrough: a square base as wide as the block was roughed round at every
            // level, touching nothing, 4 h 55 min) the part's own top: no material to cut
            // where the part stands above the level
            part_at[c] = dc.part_top(p[0], p[1], f64::NEG_INFINITY);
        }
    }
    let top = top_at
        .iter()
        .cloned()
        .fold(f64::NEG_INFINITY, f64::max)
        .min(stock.max[2]);
    let floor = op.floor + op.leave_z;
    if top <= floor + 1e-6 {
        return Ok(());
    }
    let climb = op.direction != "conventional";
    let params = Params {
        r,
        ae: raster_stepover(op, &dc.cutter).clamp(0.02 * d, d),
        climb,
        helix: if op.ramp_angle > 0.0 { 0.75 * r } else { 0.0 },
        trochoidal: false,
    };
    let mut open = vec![true; n];
    b.comment("--- 3D roughing (adaptive) ---");
    let mut plunges = 0;
    // (the overhang fixture's 3+1 roughing: 26 rapids down to "just above the level before"
    // where that level had not reached, into the stock) the material's top in each cell as
    // the levels cut it: a way in comes down by rapid only to just above what stands under
    // the tool there
    let mut mat_top: Vec<f64> = top_at.clone();
    // (the stock left as the real tool leaves it: what a way in comes down to just above)
    let mut entry_top: Vec<f64> = top_at.clone();
    // (Mar's impeller, indexed: each angle no deeper than the shank cleared the highest stock
    // anywhere, deep pockets between low walls left uncut) the tool's body above the flutes
    // kept clear of the stock round it as it stands at each level: the range's cells as the
    // levels above cut them, the stock round the range as it was
    let reach = REACH.with(|m| m.borrow().clone());
    let pad = reach.as_ref().map_or(0, |rc| {
        let far = rc.parts.iter().map(|p| p.0).fold(0.0, f64::max) + rc.clear + 2.0 * h;
        (far / h).ceil() as usize + 1
    });
    let (ex, ey) = (g.nx + 2 * pad, g.ny + 2 * pad);
    let mut ext: Vec<f64> = Vec::new();
    if reach.is_some() {
        ext = vec![f64::NEG_INFINITY; ex * ey];
        let [sx0, sx1] = stock_x.unwrap_or([stock.min[0], stock.max[0]]);
        for j in 0..ey {
            for i in 0..ex {
                let p = [
                    g.x0 + (i as f64 - pad as f64) * h,
                    g.y0 + (j as f64 - pad as f64) * h,
                ];
                let inside = p[0] >= sx0.min(stock.min[0])
                    && p[0] <= sx1.max(stock.max[0])
                    && p[1] >= stock.min[1]
                    && p[1] <= stock.max[1];
                if inside {
                    ext[j * ex + i] = stock_top(p[0], p[1]).min(stock.max[2]);
                }
            }
        }
    }
    // (the stock as the real tool leaves it, for the reach: the tool is planned grown by the
    // walls' stock, and its footprint marks as cut a ring that wide it does not cut, at every
    // edge of a level's cut; the holder grazed one)
    let mut real_top: Vec<f64> = if reach.is_some() {
        top_at.clone()
    } else {
        Vec::new()
    };
    let mut reach_left = 0usize;
    let mut reach_low = f64::INFINITY;
    let mut slow_left = 0usize;
    // (survey item 26) with rest levels, after the levels (a level at each flat among them):
    // those between them, from the top down, each cutting only what the levels left standing
    // above it (terraces on shallow slopes; the material's top per cell, `mat_top`, says where)
    let coarse = with_flats(
        op.step_down.max(d * 0.05),
        dc,
        sel,
        [x0, x1, y0, y1],
        (floor, top, op.leave_z, std::f64::consts::PI * r * r),
    );
    let mut zs = coarse.clone();
    let rest_from = (op.rest_step > 0.0).then_some(coarse.len());
    if op.rest_step > 0.0 {
        zs.extend(
            levels(top, floor, op.rest_step.max(d * 0.02))
                .into_iter()
                .filter(|z| coarse.iter().all(|c| (c - z).abs() > 1e-6)),
        );
    }
    for (n_level, z) in zs.into_iter().enumerate() {
        if crate::budget::over() {
            break;
        }
        // (material in this level's layer: above it and not all of it below)
        let layer = op.step_down.max(d * 0.05);
        // (the overhang fixture past the part's end: the tool came along a level into stock
        // standing 11 mm above it, where no level above had been able to reach: a slot as
        // deep as its flutes) the tool stands only where nothing under it stands more than a
        // layer above the level
        let tall: Vec<bool> = mat_top.iter().map(|&t| t > z + layer + 0.05).collect();
        let near_tall = crate::strategy::adaptive::distance(&g, &tall);
        // (and no way in from above through it: a cell still standing that high is not open)
        for (o, &t) in open.iter_mut().zip(&tall) {
            if t {
                *o = false;
            }
        }
        let mut allowed: Vec<bool> = surf
            .iter()
            .zip(&near_tall)
            .map(|(&s, &dt)| s <= z + 1e-9 && dt > r)
            .collect();
        let mut stock_here: Vec<bool> = top_at
            .iter()
            .zip(&bot_at)
            .zip(&part_at)
            .map(|((&t, &u), &pt)| t > z + 1e-6 && u < z + layer && pt < z + 1e-6)
            .collect();
        // (a rest level: only what the levels left standing above it, more than a crumb)
        if rest_from.is_some_and(|k| n_level >= k) {
            for (s, &t) in stock_here.iter_mut().zip(&mat_top) {
                if t <= z + REST_MIN {
                    *s = false;
                }
            }
        }
        // (the lowest the tip may go at each cell for the shank and the holder to clear the
        // stock round it: none needed for a part wholly above everything left)
        let mut need = vec![f64::NEG_INFINITY; n];
        if let Some(rc) = &reach {
            for j in 0..g.ny {
                let row = (j + pad) * ex + pad;
                ext[row..row + g.nx].copy_from_slice(&real_top[j * g.nx..(j + 1) * g.nx]);
            }
            let highest = ext.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            // (the grid's own cells on top of the clearance: a cut's edge, and a level's, known
            // to a cell; the holder grazed a wall's edge 0.9 mm nearer than the grid said)
            let (out, up) = (rc.clear + 2.0 * h, rc.clear + h);
            for &(radius, above) in &rc.parts {
                if highest - above + up <= z + 1e-9 {
                    continue;
                }
                let m = disk_max(&ext, ex, ey, h, radius + out);
                for j in 0..g.ny {
                    for i in 0..g.nx {
                        let v = m[(j + pad) * ex + i + pad] - above + up;
                        let c = j * g.nx + i;
                        if v > need[c] {
                            need[c] = v;
                        }
                    }
                }
            }
            for c in 0..n {
                if allowed[c] && need[c] > z + 1e-9 {
                    allowed[c] = false;
                    if stock_here[c] {
                        reach_left += 1;
                    }
                }
            }
        }
        let mut cl = clear_level(g, &allowed, &stock_here, &mut open, params, None);
        // (the deep pass: a region that takes the stock slower than the operations after it
        // would is left to them, its cells as they were, closed to the levels below)
        if let Some(rc) = reach.as_ref().filter(|rc| rc.min_rate > 0.0) {
            slow_left += drop_slow_regions(
                &mut cl,
                &g,
                &mut open,
                &stock_here,
                &mat_top,
                z,
                layer,
                op,
                r,
                rc.min_rate,
            );
        }
        if cl.cut.iter().any(|&c| c) {
            reach_low = reach_low.min(z);
        }
        plunges += cl.plunges;
        let standing = |x: f64, y: f64, extra: f64| -> f64 {
            // the cells under the tool (and a helix's circle), a cell more for the grid
            let rr = r + extra + g.h;
            let (i0, i1) = (
                ((x - rr - g.x0) / g.h).floor().max(0.0) as usize,
                (((x + rr - g.x0) / g.h).ceil().max(0.0) as usize).min(g.nx - 1),
            );
            let (j0, j1) = (
                ((y - rr - g.y0) / g.h).floor().max(0.0) as usize,
                (((y + rr - g.y0) / g.h).ceil().max(0.0) as usize).min(g.ny - 1),
            );
            let mut hi = f64::NEG_INFINITY;
            for j in j0..=j1 {
                for i in i0..=i1 {
                    let c = j * g.nx + i;
                    let p = g.point(c);
                    if (p[0] - x).dhypot(p[1] - y) <= rr {
                        hi = hi.max(entry_top[c]);
                    }
                }
            }
            hi + 0.5
        };
        // (the lowest the tip may go at a point for the shank and the holder: the cells round it)
        let body_at = |x: f64, y: f64| -> f64 {
            let (i, j) = (((x - g.x0) / g.h).round(), ((y - g.y0) / g.h).round());
            let mut hi = f64::NEG_INFINITY;
            for dj in -1..=1 {
                for di in -1..=1 {
                    let (ii, jj) = (i as isize + di, j as isize + dj);
                    if ii >= 0 && jj >= 0 && (ii as usize) < g.nx && (jj as usize) < g.ny {
                        hi = hi.max(need[jj as usize * g.nx + ii as usize]);
                    }
                }
            }
            hi
        };
        emit_adaptive(
            b,
            &cl,
            z,
            &standing,
            safe,
            op.feed,
            op.plunge_feed,
            op.ramp_angle,
            climb,
            reach
                .is_some()
                .then_some(&body_at as &dyn Fn(f64, f64) -> f64),
        );
        for (c, &cut) in cl.cut.iter().enumerate() {
            if cut {
                mat_top[c] = mat_top[c].min(z);
            }
        }
        // (and as the real tool leaves it, for the ways in: with stock left on the walls the tool
        // is planned grown by it, its footprint marking as cut a ring that wide it does not cut.
        // Mar's impeller-small (0.25 mm on the walls): a way in came down by rapid, "just above
        // what stands there", into that ring, twice. The planning keeps the grown footprint: the
        // walls' stock stands all the way down, the grown tool beside it by design)
        if op.leave_xy > 0.0 {
            for (c, cut) in stamp_steps(&cl.steps, &g, (r - op.leave_xy).max(0.0))
                .into_iter()
                .enumerate()
            {
                if cut {
                    entry_top[c] = entry_top[c].min(z);
                }
            }
        } else {
            entry_top.copy_from_slice(&mat_top);
        }
        if reach.is_some() {
            // (cut, for the reach, only where the real tool surely went: discs round its
            // centres along the level's moves, as wide as the real tool (the planned one less
            // the walls' stock) less a cell and a half. A cell counted cut from two passes
            // that only just met left a fin a level high between them, and the holder grazed
            // it)
            let surely = stamp_steps(&cl.steps, &g, (r - op.leave_xy.max(0.0) - 1.5 * h).max(0.0));
            for c in 0..n {
                if surely[c] {
                    real_top[c] = real_top[c].min(z);
                }
            }
        }
    }
    if reach.is_some() {
        REACH_LEFT.with(|m| m.set((reach_left, reach_low, slow_left)));
    }
    if plunges > 0 {
        b.warnings.push(format!(
            "adaptive roughing: {plunges} plunge(s) straight into the material (no room for a helix, or no ramp angle)"
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[allow(unused_imports)]
    use crate::det::Det;

    /// Test meshes for the index: the knob (turned), and a terraced grid (many triangles of
    /// the same top, long bins).
    pub(crate) fn index_meshes() -> Vec<Mesh> {
        let knob = Mesh::from_bytes(
            &std::fs::read(
                std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../../examples/knob/knob.stl"),
            )
            .unwrap(),
        )
        .unwrap();
        let mut grid = Mesh::default();
        let z = |i: i32, j: i32| {
            ((i as f64 * 0.37).sin() * 3.0 + (j as f64 * 0.21).cos()).round() * 0.5
        };
        let h = 0.2;
        for i in 0..60 {
            for j in 0..50 {
                let p = |a: i32, b: i32| [a as f64 * h, b as f64 * h, z(a, b)];
                grid.triangles.push([p(i, j), p(i + 1, j), p(i, j + 1)]);
                grid.triangles
                    .push([p(i + 1, j), p(i + 1, j + 1), p(i, j + 1)]);
            }
        }
        vec![knob.rotated_x(37.0), knob, grid]
    }

    #[test]
    fn the_index_made_as_before() {
        // (the bins as they were made before: filled by number, each sorted (stably) by top,
        // long ones then by their middles' Y and in strips by X)
        fn before(mesh: &Mesh, cutter: Cutter) -> Vec<Vec<u32>> {
            let r = cutter.radius();
            let (lo, hi) = mesh.bounds().unwrap_or(([0.0; 3], [1.0; 3]));
            let cell = (0.5 * r).max(0.25);
            let (x0, y0) = (lo[0] - r, lo[1] - r);
            let nx = (((hi[0] + r - x0) / cell).ceil() as usize).max(1);
            let ny = (((hi[1] + r - y0) / cell).ceil() as usize).max(1);
            let mut bins = vec![Vec::new(); nx * ny];
            for (k, t) in mesh.triangles.iter().enumerate() {
                let (mut a, mut b) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
                for p in t {
                    for c in 0..2 {
                        a[c] = a[c].min(p[c]);
                        b[c] = b[c].max(p[c]);
                    }
                }
                let i0 = (((a[0] - r - x0) / cell).floor().max(0.0)) as usize;
                let i1 = ((((b[0] + r - x0) / cell).floor()) as usize).min(nx - 1);
                let j0 = (((a[1] - r - y0) / cell).floor().max(0.0)) as usize;
                let j1 = ((((b[1] + r - y0) / cell).floor()) as usize).min(ny - 1);
                for i in i0..=i1 {
                    for j in j0..=j1 {
                        bins[j * nx + i].push(k as u32);
                    }
                }
            }
            let top = |k: u32| {
                let t = &mesh.triangles[k as usize];
                t[0][2].max(t[1][2]).max(t[2][2])
            };
            for b in &mut bins {
                b.sort_by(|&p, &q| top(q).total_cmp(&top(p)));
            }
            let boxes = boxes_of(&mesh.triangles);
            for b in bins.iter_mut() {
                if b.len() < GROUPED {
                    continue;
                }
                let mid = |k: u32, c: usize| {
                    let bb = &boxes[k as usize];
                    0.5 * (bb[c] + bb[c + 2])
                };
                b.sort_by(|&p, &q| mid(p, 1).total_cmp(&mid(q, 1)));
                let strips = ((b.len() / GROUP) as f64).sqrt().ceil().max(1.0) as usize;
                let per = b.len().div_ceil(strips).div_ceil(GROUP) * GROUP;
                for s in b.chunks_mut(per) {
                    s.sort_by(|&p, &q| mid(p, 0).total_cmp(&mid(q, 0)));
                }
            }
            bins
        }
        let mut long = 0;
        for m in index_meshes() {
            for c in [
                Cutter::Flat { radius: 1.5875 },
                Cutter::Ball { radius: 0.5 },
                Cutter::Flat { radius: 0.1 },
            ] {
                let dc = DropCutter3::new(&m, c);
                assert_eq!(dc.bins, before(&m, c), "{c:?}");
                long += dc.groups.iter().filter(|g| !g.is_empty()).count();
            }
            // (for a few: one list, the highest first)
            let few = DropCutter3::for_few(m.triangles.clone(), Cutter::Ball { radius: 1.0 });
            let mut ids: Vec<u32> = (0..m.triangles.len() as u32).collect();
            let top = |k: &u32| {
                let t = &m.triangles[*k as usize];
                t[0][2].max(t[1][2]).max(t[2][2])
            };
            ids.sort_by(|p, q| top(q).total_cmp(&top(p)));
            assert_eq!(few.bins, vec![ids]);
        }
        assert!(long > 100, "{long}");
    }

    #[test]
    fn levels_end_at_the_bottom() {
        assert_eq!(levels(0.0, -1.0, 0.4), vec![-1.0 / 3.0, -2.0 / 3.0, -1.0]);
        assert_eq!(levels(0.0, 0.0, 0.4), vec![0.0]);
        // (a top 0.003 over 4 steps: 4 levels, not 5)
        let l = levels(4.003, 0.0, 1.0);
        assert_eq!(l.len(), 4, "{l:?}");
        assert_eq!(*l.last().unwrap(), 0.0);
        // (and 0.02 over: a fifth)
        assert_eq!(levels(4.02, 0.0, 1.0).len(), 5);
        // exactly 4 steps: 4, the last at the bottom; and the last always the bottom
        assert_eq!(levels(4.0, 0.0, 1.0), vec![3.0, 2.0, 1.0, 0.0]);
        for top in [4.0, 4.003, 4.02] {
            assert_eq!(*levels(top, 0.0, 1.0).last().unwrap(), 0.0, "{top}");
        }
    }

    #[test]
    fn offsets_are_outward_for_both_windings() {
        let sq = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]];
        let out = offset_polygon(&sq, 1.0);
        assert_eq!(out[0], [-1.0, -1.0]);
        assert_eq!(out[2], [11.0, 11.0]);
        let mut cw = sq;
        cw.reverse();
        let out = offset_polygon(&cw, 1.0);
        assert!(out.contains(&[-1.0, -1.0]) && out.contains(&[11.0, 11.0]));
        let inn = offset_polygon(&sq, -1.0);
        assert_eq!(inn[0], [1.0, 1.0]);
    }
}
