//! (Mar, 2026-12-17: "a surface roughness estimate similar to material left ... the expected
//! surface finish based on the actual tool paths") The finish the planned toolpaths leave on the
//! part, measured on the exact simulated stock ([`crate::exact`]), not worked out from an
//! operation's settings ([`crate::roughness`] does that).
//!
//! On a finished surface the material left over the part goes from about 0 in each pass's
//! valley to the cusp's height between two passes. The surface round a site is sampled along
//! four lines through it 45 degrees apart in its tangent plane (within [`Opts::window`] mm each
//! way), so passes running any way are crossed within 22.5 degrees of square. The part's
//! curvature, the tool's shape and its lean, and the 4th axis's wrap are all already in the exact
//! stock and in the distance to the part.
//!
//! The scallop is the cusp's prominence, not the spread of the whole window: on each line a
//! sample's prominence is its left less the higher of the lowest values before and after it
//! ([`prominence`]), the scallop the greatest on the four lines. A step from cut surface to rest
//! material the tool could not reach (a root fillet, the end of the operation's range, leave
//! left by roughing) is monotone and has none; a cusp between two valleys has its height over the
//! higher valley. Samples with more than 0.5 mm left (stock beside the surface) are kept as a
//! plateau at that value, never a valley. A site is uncut when the valley under it (the higher
//! of the lowest values either side of it, the least over the four lines) has more than
//! [`UNCUT`] mm left: rest material, or all stock; a cut site beside rest material is measured,
//! and so is a coarse cusp's peak with cut valleys either side. A line ends where it meets
//! another face (the part's normal there 60 degrees or more off the site's): what lies beyond
//! is another surface's, and joining it to this side's would read rest material beside a wall as a
//! cusp between two valleys; the site's own sample is taken along its normal, and a valley site
//! reads the hill of the side that was not ended. One with stock more than
//! [`crate::sim::DEVIATION_TOL`] inside the part is an overcut. The web view
//! (`web/gpu/exact.js`, Surface finish) measures the same on the exact picture's pixels.

use crate::exact::Scene;
use crate::left3d::Near;
use crate::Mesh;
use serde::Serialize;

/// More than this left (mm) everywhere round a site: uncut, not rough.
pub const UNCUT: f64 = 0.1;
/// The bins' upper ends (mm), the legend's: the finish test's grades 5, 4 and 3 are the first three.
pub const BINS: [f64; 5] = [0.005, 0.010, 0.020, 0.050, 0.100];
/// Ra over the peak to valley height for a train of round cusps ([`crate::roughness::RA_PER_RZ`]).
pub const RA_PER_H: f64 = crate::roughness::RA_PER_RZ;

/// How it is measured.
#[derive(Debug, Clone, Copy)]
pub struct Opts {
    /// A site every this many mm of the surface (about).
    pub spacing: f64,
    /// How far either side of a site its lines reach (mm): at least half a stepover.
    pub window: f64,
    /// The rays' spacing along a line (mm).
    pub step: f64,
}

impl Default for Opts {
    fn default() -> Opts {
        Opts {
            spacing: 1.0,
            window: 1.0,
            step: 0.02,
        }
    }
}

/// A site measured: where (its point on the part and the part's normal there) and what.
#[derive(Debug, Clone, Copy, Serialize, PartialEq)]
pub struct Site {
    pub at: [f64; 3],
    pub normal: [f64; 3],
    /// The scallop: the greatest prominence of the stock left round it, a cusp's height over the
    /// higher valley beside it (mm). None: not measured (no stock
    /// seen round it, or uncut).
    pub h: Option<f64>,
    /// The least and the most left round it (mm), over the samples with 0.5 mm or less left
    /// (both 0.5 when only deeper stock was seen).
    pub min_left: f64,
    pub max_left: f64,
    pub uncut: bool,
    pub overcut: bool,
}

/// The finish over the surface measured.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct SurfaceFinish {
    pub sites: usize,
    /// Measured (finished) sites; uncut ones; overcut ones (these are also measured: counted in
    /// `measured` and `bins` as well); ones nothing was seen at.
    pub measured: usize,
    pub uncut: usize,
    pub overcut: usize,
    pub unseen: usize,
    /// The measured sites in [`BINS`] (6: the last over 0.1 mm).
    pub bins: [usize; 6],
    pub bin_mm: [f64; 5],
    /// The scallop's percentiles and mean over the measured sites (mm).
    pub p50: f64,
    pub p90: f64,
    pub p99: f64,
    pub max: f64,
    pub mean: f64,
    /// Ra estimated from the median scallop (microns).
    pub ra_p50_um: f64,
    /// Up to 20 of the roughest measured sites: (h mm, X, Y, Z).
    pub worst: Vec<[f64; 4]>,
    pub window: f64,
    pub spacing: f64,
    #[serde(skip)]
    pub per_site: Vec<Site>,
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn add(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn mul(a: [f64; 3], s: f64) -> [f64; 3] {
    [a[0] * s, a[1] * s, a[2] * s]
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
fn unit(a: [f64; 3]) -> Option<[f64; 3]> {
    let l = dot(a, a).sqrt();
    (l > 1e-12).then(|| mul(a, 1.0 / l))
}

/// A triangle's area (mm squared) and its unit normal (None: degenerate).
fn tri_area(t: &[[f64; 3]; 3]) -> (f64, Option<[f64; 3]>) {
    let c = cross(sub(t[1], t[0]), sub(t[2], t[0]));
    (0.5 * dot(c, c).sqrt(), unit(c))
}

/// The area of the part's triangles `on` is true for (all when None), mm squared.
pub fn area_of(mesh: &Mesh, on: Option<&[bool]>) -> f64 {
    mesh.triangles
        .iter()
        .enumerate()
        .filter(|(i, _)| on.is_none_or(|o| o.get(*i).copied().unwrap_or(false)))
        .map(|(_, t)| tri_area(t).0)
        .sum()
}

/// Sites on the part's triangles (`on`: only those it is true for), about one each `spacing` mm
/// squared, the same every time: its point and outward normal. `sign`: -1 for a mesh wound
/// inside out.
pub fn sites(
    mesh: &Mesh,
    on: Option<&[bool]>,
    spacing: f64,
    sign: f64,
) -> Vec<([f64; 3], [f64; 3])> {
    let mut out = Vec::new();
    let mut acc = 0.0f64;
    let mut seed = 0x9e37_79b9_7f4a_7c15u64;
    let mut rnd = || {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (seed >> 11) as f64 / (1u64 << 53) as f64
    };
    for (i, t) in mesh.triangles.iter().enumerate() {
        if on.is_some_and(|o| !o.get(i).copied().unwrap_or(false)) {
            continue;
        }
        let (area, n) = tri_area(t);
        let Some(n) = n else { continue };
        let n = mul(n, sign);
        acc += area / (spacing * spacing);
        while acc >= 1.0 {
            acc -= 1.0;
            let (mut u, mut v) = (rnd(), rnd());
            if u + v > 1.0 {
                (u, v) = (1.0 - u, 1.0 - v);
            }
            let p = add(t[0], add(mul(sub(t[1], t[0]), u), mul(sub(t[2], t[0]), v)));
            out.push((p, n));
        }
    }
    out
}

/// The stock's signed distance to the part at `x` (negative inside), and the part's normal at
/// its nearest point. None: no part within reach.
fn left_at(near: &Near, x: [f64; 3], sign: f64) -> Option<(f64, [f64; 3])> {
    let (d, q, n) = near.nearest(x)?;
    let n = unit(mul(n, sign))?;
    Some((if dot(sub(x, q), n) < 0.0 { -d } else { d }, n))
}

/// How far above the part a site's rays start (mm): above any finish's scallop, under a blade
/// beside it.
const START: f64 = 0.5;

/// One site measured on `scene` cut up to `cutoff`.
fn measure_site(
    scene: &Scene,
    near: &Near,
    sign: f64,
    p: [f64; 3],
    n: [f64; 3],
    (cutoff, lines): (u32, usize),
    o: &Opts,
) -> Site {
    // (its tangent plane's axes: across X first, as a turning part's passes mostly run)
    let u = unit(cross(n, [1.0, 0.0, 0.0]))
        .or_else(|| unit(cross(n, [0.0, 1.0, 0.0])))
        .unwrap_or([0.0, 1.0, 0.0]);
    let v = cross(n, u);
    let h = std::f64::consts::FRAC_1_SQRT_2;
    let dirs = [u, v, add(mul(u, h), mul(v, h)), sub(mul(u, h), mul(v, h))];
    let dirs = &dirs[..lines.clamp(1, 4)];
    let m = (o.window / o.step).round().max(1.0) as i64;
    let tol = crate::sim::DEVIATION_TOL;
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    let mut seen = 0usize;
    let mut scallop = 0.0f64;
    let mut base = f64::INFINITY;
    let mut line: Vec<f64> = Vec::with_capacity(2 * m as usize + 1);
    for &d in dirs {
        line.clear();
        // (the index in `line` the site itself falls at)
        let mut centre = 0usize;
        let mut has_centre = false;
        // (this line's own counts, and whether another face ended it on either side: what lies
        // beyond is dropped with its counts)
        let (mut llo, mut lhi, mut lseen) = (f64::INFINITY, f64::NEG_INFINITY, 0usize);
        let (mut edge_before, mut edge_after) = (false, false);
        for k in -m..=m {
            if k == 0 {
                centre = line.len();
            }
            let q = add(p, mul(d, k as f64 * o.step));
            let org = add(q, mul(n, START));
            let Some(hit) = scene.cast(org, mul(n, -1.0), cutoff) else {
                continue;
            };
            if hit.t <= 1e-9 {
                // (rays that start in stock: a high plateau, never a valley)
                has_centre |= k == 0;
                line.push(START);
                lseen += 1;
                continue;
            }
            let x = add(org, mul(n, -hit.t));
            let Some((l, pn)) = left_at(near, x, sign) else {
                continue;
            };
            if !l.is_finite() {
                continue;
            }
            // (another face's: across an edge. The line ends there: what lies beyond is another
            // surface's, and joining it to this side's would turn a ridge of rest material beside
            // the edge into a cusp between two valleys. The site's own sample is its own, taken
            // along its normal, wherever the nearest part is)
            let l = if dot(pn, n) >= 0.5 {
                l
            } else if k == 0 {
                START - hit.t
            } else if k < 0 {
                line.clear();
                (llo, lhi, lseen) = (f64::INFINITY, f64::NEG_INFINITY, 0);
                edge_before = true;
                has_centre = false;
                continue;
            } else {
                edge_after = true;
                break;
            };
            lseen += 1;
            has_centre |= k == 0;
            if l > START {
                line.push(START);
                continue;
            }
            llo = llo.min(l);
            lhi = lhi.max(l);
            line.push(l.max(-tol));
        }
        lo = lo.min(llo);
        hi = hi.max(lhi);
        seen += lseen;
        let (prom, b) = prominence(&line, centre, has_centre, edge_before, edge_after);
        scallop = scallop.max(prom);
        base = base.min(b);
    }
    // (only deep stock seen: uncut)
    if lo > hi {
        (lo, hi) = (START, START);
    }
    let overcut = lo < -tol;
    let uncut = seen > 0 && base > UNCUT;
    let h = (seen > 0 && !uncut).then_some(scallop);
    Site {
        at: p,
        normal: n,
        h,
        min_left: if seen > 0 { lo } else { f64::NAN },
        max_left: if seen > 0 { hi } else { f64::NAN },
        uncut,
        overcut,
    }
}

/// A fall (or rise) under this (mm) is noise, not the start of a valley (or the next hill): the
/// hill walk of [`prominence`] looks through it. 0.2 um: above the web view's resolution of the
/// material left (about 0.06 um in its float), under any scallop worth colouring, so that a flat
/// floor, or one with a micron of noise, does not walk on to a rib beside it.
pub const HILL_TOL: f64 = 0.0002;

/// A run of this many samples (0.1 mm at the line's 0.02 mm step) at one level, met while climbing and
/// followed by a rise, ends the hill: the rise is another hill (a rib across a floor), not the flank of
/// the one the site is on. A cusp's own top is a sample or two.
pub const FLAT_RUN: usize = 5;

/// What a walk found: the top of the hill it climbed, the level it came down to, whether its first
/// move off the site's own level was down, and how many samples it had.
struct Walk {
    top: f64,
    low: f64,
    down_first: bool,
    n: usize,
}

/// From sample `start` outward (`step` -1 or +1 through `line`): climb the hill the walk starts on
/// to its top (a start on the near flank), then go down to the valley beyond it; the valley is the
/// lowest sample before the next rise of more than [`HILL_TOL`]. Where the line (the window) ends
/// first, the valley is the last sample while still climbing, or the lowest seen on the way down.
fn hill_walk(line: &[f64], start: usize, step: isize) -> Walk {
    let v0 = line[start];
    let mut i = start;
    let mut w = Walk {
        top: v0,
        low: v0,
        down_first: false,
        n: 0,
    };
    let mut first = true;
    let mut down = false;
    // (the level the climb last rose to, and how many samples have kept to it since)
    let (mut at, mut flat) = (v0, 0usize);
    loop {
        let j = i as isize + step;
        if j < 0 || j as usize >= line.len() {
            break;
        }
        let v = line[j as usize];
        i = j as usize;
        w.n += 1;
        if first && (v - v0).abs() > HILL_TOL {
            first = false;
            w.down_first = v < v0;
        }
        if !down {
            if v > at + HILL_TOL {
                // (a rise after a flat run: a hill of its own, a rib across a floor, not this one's
                // flank; this hill ends on the flat)
                if flat >= FLAT_RUN {
                    break;
                }
                at = v;
                flat = 0;
            } else if v >= at - HILL_TOL {
                flat += 1;
            } else {
                flat = 0;
            }
            w.top = w.top.max(v);
            w.low = v;
            down = v < w.top - HILL_TOL;
        } else if v > w.low + HILL_TOL {
            // (the next hill's foot: the valley was the lowest sample before it)
            break;
        } else {
            w.low = w.low.min(v);
        }
    }
    w
}

/// The scallop along one line of samples (the left at each, in order; the site itself at index
/// `centre`; `has_centre` false: the site's own ray gave no sample and `centre` is where it would
/// fall) and the valley level under the site.
///
/// The scallop is the prominence of the hill the site stands on, not of everything in the
/// window: from the site, walk outward each way over its hill's flank to the hill's top and down
/// to the first valley ([`hill_walk`]); the hill is what lies between the two valleys, and its
/// prominence is its top less the higher valley. A site on a cusp gets that cusp's height, so a
/// finish colours evenly. A site in a valley (neither walk goes down first: it is at its local
/// lowest, or on a flat floor) has two hills beside it and reads the smaller, so that a floor, or
/// a valley beside a narrow rib of rest material, does not read the rib's height; a rib is read on
/// the rib, and from the foot of its flank to the valley beside it, not on every site within the
/// window of it. A flat run met while climbing and followed by a rise ends the hill there
/// ([`FLAT_RUN`]): a flat shelf at the top of a step down, or a floor between two ribs, reads its
/// own flatness, not the rib across it. A step (rest material beside a cut surface: a monotone run) has none: the window
/// ends while climbing and its last sample is the valley, as high as the top. The valley under
/// the site is the higher of the lowest values either side of it over the whole window (without
/// a sample of its own: those of the samples either side).
fn prominence(
    line: &[f64],
    centre: usize,
    has_centre: bool,
    edge_before: bool,
    edge_after: bool,
) -> (f64, f64) {
    let n = line.len();
    if n == 0 {
        return (0.0, f64::INFINITY);
    }
    let c = centre.min(n);
    let before = line[..c].iter().copied().fold(f64::INFINITY, f64::min);
    let after = line[c..].iter().copied().fold(f64::INFINITY, f64::min);
    // (the whole window's lowest values either side)
    let base = if has_centre {
        before.min(line[c.min(n - 1)]).max(after)
    } else if c == 0 {
        after
    } else if c == n {
        before
    } else {
        before.max(after)
    };
    // (the walks: from the site's sample, or from the two beside its gap; a side with no sample
    // has none)
    let right = (c < n).then(|| (line[c], hill_walk(line, c, 1)));
    let left_from = if has_centre {
        Some(c)
    } else {
        c.checked_sub(1)
    };
    let left = left_from
        .filter(|&i| i < n)
        .map(|i| (line[i], hill_walk(line, i, -1)));
    let side = |(v0, w): &(f64, Walk)| (w.top - v0.max(w.low)).max(0.0);
    let valley = [&left, &right]
        .iter()
        .all(|s| s.as_ref().is_none_or(|(_, w)| !w.down_first));
    // (a side another face ended at the site, or with no samples beyond it, has no hill of its own)
    let (lw, rw) = (
        left.as_ref().is_some_and(|l| l.1.n > 0) && !edge_before,
        right.as_ref().is_some_and(|r| r.1.n > 0) && !edge_after,
    );
    let h = match (&left, &right) {
        (Some(l), Some(r)) if valley => match (lw, rw) {
            (true, false) => side(l),
            (false, true) => side(r),
            _ => side(l).min(side(r)),
        },
        (Some(l), Some(r)) => (l.1.top.max(r.1.top) - l.1.low.max(r.1.low)).max(0.0),
        (Some(x), None) | (None, Some(x)) => (x.1.top - x.1.low).max(0.0),
        (None, None) => 0.0,
    };
    (h, base)
}

/// The finish at `sites` (point, outward normal) of the part `mesh` on `scene` cut by its
/// segments before `cutoff`. `sign`: the mesh's winding (-1 inside out).
pub fn measure_scene(
    scene: &Scene,
    cutoff: u32,
    mesh: &Mesh,
    sign: f64,
    sites: &[([f64; 3], [f64; 3])],
    o: &Opts,
) -> SurfaceFinish {
    let near = Near::new(mesh, 1.0, 2.0);
    summarize(measure_sites(scene, &near, cutoff, sign, sites, o, 4), o)
}

/// Each of `sites` measured (natively on every core).
fn measure_sites(
    scene: &Scene,
    near: &Near,
    cutoff: u32,
    sign: f64,
    sites: &[([f64; 3], [f64; 3])],
    o: &Opts,
    lines: usize,
) -> Vec<Site> {
    let one =
        |&(p, n): &([f64; 3], [f64; 3])| measure_site(scene, near, sign, p, n, (cutoff, lines), o);
    #[cfg(not(target_arch = "wasm32"))]
    {
        use rayon::prelude::*;
        sites.par_iter().map(one).collect()
    }
    #[cfg(target_arch = "wasm32")]
    sites.iter().map(one).collect()
}

fn summarize(per: Vec<Site>, o: &Opts) -> SurfaceFinish {
    let mut hs: Vec<f64> = per.iter().filter_map(|s| s.h).collect();
    hs.sort_by(f64::total_cmp);
    let pct = |q: f64| {
        if hs.is_empty() {
            0.0
        } else {
            hs[((hs.len() - 1) as f64 * q).round() as usize]
        }
    };
    let mut bins = [0usize; 6];
    for h in &hs {
        bins[BINS.iter().position(|b| *h <= *b).unwrap_or(5)] += 1;
    }
    let mut worst: Vec<[f64; 4]> = per
        .iter()
        .filter_map(|s| s.h.map(|h| [h, s.at[0], s.at[1], s.at[2]]))
        .collect();
    worst.sort_by(|a, b| b[0].total_cmp(&a[0]));
    worst.truncate(20);
    let p50 = pct(0.5);
    SurfaceFinish {
        sites: per.len(),
        measured: hs.len(),
        uncut: per.iter().filter(|s| s.uncut).count(),
        overcut: per.iter().filter(|s| s.overcut).count(),
        unseen: per.iter().filter(|s| s.min_left.is_nan()).count(),
        bins,
        bin_mm: BINS,
        p50,
        p90: pct(0.9),
        p99: pct(0.99),
        max: hs.last().copied().unwrap_or(0.0),
        mean: if hs.is_empty() {
            0.0
        } else {
            hs.iter().sum::<f64>() / hs.len() as f64
        },
        ra_p50_um: RA_PER_H * p50 * 1000.0,
        worst,
        window: o.window,
        spacing: o.spacing,
        per_site: per,
    }
}

/// The finish a job's toolpaths leave on its part `mesh` (`faces`: only on those faces, face ids
/// or painted ids as an operation's picks name them; empty: all of it).
pub fn measure(
    job: &crate::job::Job,
    tps: &[crate::Toolpath],
    mesh: &Mesh,
    faces: &[String],
    o: &Opts,
) -> Result<SurfaceFinish, String> {
    let scene = Scene::of_job(job, tps)?;
    let sign = if crate::left3d::check_mesh(mesh).volume < 0.0 {
        -1.0
    } else {
        1.0
    };
    let on = if faces.is_empty() {
        None
    } else {
        Some(crate::face_mask(mesh, faces)?)
    };
    let s = sites(mesh, on.as_deref(), o.spacing, sign);
    Ok(measure_scene(&scene, u32::MAX, mesh, sign, &s, o))
}

/// The scallop a ball of radius `r` leaves between passes `s` apart on a flat (mm).
pub fn ball_scallop_flat(r: f64, s: f64) -> f64 {
    r - (r * r - 0.25 * s * s).max(0.0).sqrt()
}

/// The scallop a ball of radius `r` leaves on a cylinder of radius `rc` (outside, the tool
/// square to the axis) between passes `dtheta` radians apart round it (mm).
pub fn ball_scallop_cylinder(r: f64, rc: f64, dtheta: f64) -> f64 {
    let d = rc + r;
    let (s, c) = (0.5 * dtheta).sin_cos();
    // (the cusp: where the two balls meet on the bisector, the root nearer the axis)
    d * c - (r * r - d * d * s * s).max(0.0).sqrt() - rc
}

/// The picked faces' share left uncut, from a sparse sample ([`measure_rest`]).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Rest {
    /// Sites measured (stock seen round them) and, of those, the uncut ones.
    pub seen: usize,
    pub uncut: usize,
    /// Of the uncut ones, those with only deep stock (0.5 mm or more) round them.
    pub deep: usize,
    /// The most left (mm, at most 0.5: deeper stock counts as 0.5) round any uncut site.
    pub up_to: f64,
}

impl Rest {
    /// The uncut share of the sites seen (0..1).
    pub fn share(&self) -> f64 {
        if self.seen == 0 {
            0.0
        } else {
            self.uncut as f64 / self.seen as f64
        }
    }

    /// This and `o` (another batch of sites) together.
    pub fn plus(&self, o: &Rest) -> Rest {
        Rest {
            seen: self.seen + o.seen,
            uncut: self.uncut + o.uncut,
            deep: self.deep + o.deep,
            up_to: self.up_to.max(o.up_to),
        }
    }
}

/// The sites `sites` measured on `scene` cut up to `cutoff`, counting only how many are uncut
/// ([`UNCUT`]) along the first `lines` (1 to 4) of the four lines through each site (the first two
/// are square to each other, along X and across it as a turning part's passes mostly run): the rest material check (see [`crate::rest_check`]).
pub(crate) fn measure_rest(
    scene: &Scene,
    near: &Near,
    cutoff: u32,
    sign: f64,
    sites: &[([f64; 3], [f64; 3])],
    o: &Opts,
    lines: usize,
) -> Rest {
    let per = measure_sites(scene, near, cutoff, sign, sites, o, lines);
    let uncut: Vec<&Site> = per.iter().filter(|s| s.uncut).collect();
    Rest {
        seen: per.iter().filter(|s| !s.min_left.is_nan()).count(),
        uncut: uncut.len(),
        deep: uncut.iter().filter(|s| s.min_left >= START - 1e-9).count(),
        up_to: uncut.iter().map(|s| s.max_left).fold(0.0, f64::max),
    }
}

/// The nearest-point index [`measure_rest`] needs, for a part `mesh`.
pub(crate) fn near_of(mesh: &Mesh) -> Near<'_> {
    Near::new(mesh, 1.0, 2.0)
}

/// The sign a part mesh's winding gives its normals (-1 for one wound inside out): from its
/// signed volume, without the edge checks [`crate::left3d::check_mesh`] makes.
pub(crate) fn winding(mesh: &Mesh) -> f64 {
    let v: f64 = mesh
        .triangles
        .iter()
        .map(|t| dot(t[0], cross(t[1], t[2])))
        .sum();
    if v < 0.0 {
        -1.0
    } else {
        1.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A line over [-1, 1] mm at the default 0.02 mm step: scallops `amp` mm high one 0.25 mm
    /// stepover apart (valleys at multiples of 0.25), `noise` mm of deterministic noise, and a rib
    /// of rest material `rib` mm high and 0.3 mm wide from 0.6 to 0.9 mm. Index 50 is y = 0.
    fn ribbed(amp: f64, noise: f64, rib: f64) -> Vec<f64> {
        (-50..=50)
            .map(|k| {
                let y = k as f64 * 0.02;
                let s = (std::f64::consts::PI * y / 0.25).sin().powi(2) * amp;
                let z = noise * (((k * 7919 + 13) % 11) as f64 / 10.0 - 0.5);
                // (the rib's top is rest material: flat)
                if rib > 0.0 && (0.6..0.9).contains(&y) {
                    rib + z
                } else {
                    s + z
                }
            })
            .collect()
    }
    fn at(line: &[f64], y: f64) -> f64 {
        prominence(line, (50.0 + y / 0.02).round() as usize, true, false, false).0
    }

    #[test]
    fn a_narrow_ridge_is_not_spread_over_its_neighbours() {
        // (the rib 0.6 mm from the site at y = 0, on scallops of 5, 3, 1.5 and 1 um, flat, and flat with 1 um
        // of noise: the site reads its own surface, never the rib's 0.25 mm)
        for (amp, noise) in [
            (0.005, 0.0),
            (0.003, 0.0),
            (0.0015, 0.0),
            (0.001, 0.0),
            (0.0, 0.0),
            (0.0, 0.001),
        ] {
            let line = ribbed(amp, noise, 0.25);
            for y in [-0.2, -0.1, 0.0, 0.01, 0.1, 0.3, 0.4] {
                let h = at(&line, y);
                assert!(
                    h < amp.max(noise) + 0.0006,
                    "amp {amp} noise {noise}, site at {y}: {h}"
                );
            }
        }
        // (the 5 um scallops read their own height, valleys included, up to the cusp the rib stands on: that one rises into the rib with no valley between, one hill)
        let line = ribbed(0.005, 0.0, 0.25);
        for k in -50..=20 {
            let h = prominence(&line, (50 + k) as usize, true, false, false).0;
            assert!((h - 0.005).abs() < 0.0006, "site {k}: {h}");
        }
        // (on the rib: its height)
        assert!((at(&line, 0.75) - 0.25).abs() < 0.01);
        // (a site with no sample of its own beside the rib)
        let mut l2 = ribbed(0.005, 0.0, 0.25);
        l2.remove(50);
        let (h, _) = prominence(&l2, 50, false, false, false);
        assert!((h - 0.005).abs() < 0.0006, "no centre sample: {h}");
    }

    #[test]
    fn a_flat_shelf_or_channel_does_not_read_the_rib_across_it() {
        let y = |k: i32| k as f64 * 0.02;
        // (a shelf: a 0.03 mm leave from y = 0.04 on, finished (0) below it, a 0.25 mm rib on the leave at
        // 0.6 to 0.9 mm: the sites on the shelf read their flatness)
        let shelf: Vec<f64> = (-50..=50)
            .map(|k| {
                let y = y(k);
                if (0.6..0.9).contains(&y) {
                    0.28
                } else if y >= 0.04 {
                    0.03
                } else {
                    0.0
                }
            })
            .collect();
        for k in [0.1, 0.2, 0.3, 0.4] {
            let h = prominence(
                &shelf,
                (50.0 + k / 0.02_f64).round() as usize,
                true,
                false,
                false,
            )
            .0;
            assert!(h < 0.001, "shelf site at {k}: {h}");
        }
        // (a channel: a flat floor between two ribs, each within the window)
        let channel: Vec<f64> = (-50..=50)
            .map(|k| {
                let y = y(k).abs();
                if (0.6..0.9).contains(&y) {
                    0.25
                } else {
                    0.0
                }
            })
            .collect();
        for k in [-0.3, -0.1, 0.0, 0.1, 0.3] {
            let h = prominence(
                &channel,
                (50.0 + k / 0.02_f64).round() as usize,
                true,
                false,
                false,
            )
            .0;
            assert!(h < 0.001, "channel site at {k}: {h}");
        }
        // (a site on either rib reads its height)
        assert!((prominence(&channel, 50 + 37, true, false, false).0 - 0.25).abs() < 0.01);
        assert!((prominence(&channel, 50 - 37, true, false, false).0 - 0.25).abs() < 0.01);
    }

    #[test]
    fn a_uniform_field_reads_its_cusp_everywhere() {
        let line = ribbed(0.005, 0.0, 0.0);
        for k in 0..=100 {
            let h = prominence(&line, k, true, false, false).0;
            // (the window's ends have one side only: still the cusp, or less where a hill is cut off)
            if (5..=95).contains(&k) {
                assert!((h - 0.005).abs() < 0.0006, "site {k}: {h}");
            }
        }
    }

    #[test]
    fn a_step_and_a_slope_have_no_prominence() {
        let step: Vec<f64> = (0..51).map(|k| if k < 25 { 0.0 } else { 0.3 }).collect();
        for c in [5, 24, 25, 45] {
            assert!(
                prominence(&step, c, true, false, false).0 < 1e-9,
                "step at {c}"
            );
        }
        let ramp: Vec<f64> = (0..51).map(|k| 0.004 * k as f64).collect();
        assert!(prominence(&ramp, 25, true, false, false).0 < 1e-9);
    }

    #[test]
    fn a_valley_beside_a_wall_reads_the_open_sides_hill_however_short_the_walled_side() {
        // (a valley site, one sample climbing on the walled side before another face ended the
        // line; the open side a cusp 0.1 high)
        let mut line = vec![0.2, 0.0];
        line.extend([0.0, 0.05, 0.1, 0.05, 0.0, 0.0]);
        let (h_open, _) = prominence(&line, 1, true, true, false);
        assert!((h_open - 0.1).abs() < 1e-9, "{h_open}");
        // (the wall's side given no end: the smaller hill, the walled side's, which is none)
        let (h, _) = prominence(&line, 1, true, false, false);
        assert!(h < 1e-9, "{h}");
        // (no sample on the walled side at all: the same as an ended one)
        let (h0, _) = prominence(&line[1..], 0, true, false, false);
        assert!((h0 - h_open).abs() < 1e-9, "{h0}");
    }
}
