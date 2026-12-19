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
//! and so is a coarse cusp's peak with cut valleys either side. One with stock more than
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
        let c = cross(sub(t[1], t[0]), sub(t[2], t[0]));
        let area2 = dot(c, c).sqrt();
        let Some(n) = unit(c) else { continue };
        let n = mul(n, sign);
        acc += 0.5 * area2 / (spacing * spacing);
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
    cutoff: u32,
    o: &Opts,
) -> Site {
    // (its tangent plane's axes: across X first, as a turning part's passes mostly run)
    let u = unit(cross(n, [1.0, 0.0, 0.0]))
        .or_else(|| unit(cross(n, [0.0, 1.0, 0.0])))
        .unwrap_or([0.0, 1.0, 0.0]);
    let v = cross(n, u);
    let h = std::f64::consts::FRAC_1_SQRT_2;
    let dirs = [u, v, add(mul(u, h), mul(v, h)), sub(mul(u, h), mul(v, h))];
    let m = (o.window / o.step).round().max(1.0) as i64;
    let tol = crate::sim::DEVIATION_TOL;
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    let mut seen = 0usize;
    let mut scallop = 0.0f64;
    let mut base = f64::INFINITY;
    let mut line: Vec<f64> = Vec::with_capacity(2 * m as usize + 1);
    for d in dirs {
        line.clear();
        // (the index in `line` the site itself falls at)
        let mut centre = 0usize;
        let mut has_centre = false;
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
                seen += 1;
                continue;
            }
            let x = add(org, mul(n, -hit.t));
            let Some((l, pn)) = left_at(near, x, sign) else {
                continue;
            };
            // (another face's: across an edge)
            if dot(pn, n) < 0.5 || !l.is_finite() {
                continue;
            }
            seen += 1;
            has_centre |= k == 0;
            if l > START {
                line.push(START);
                continue;
            }
            lo = lo.min(l);
            hi = hi.max(l);
            line.push(l.max(-tol));
        }
        let (prom, b) = prominence(&line, centre, has_centre);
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

/// The scallop along one line of samples (the left at each, in order; the site itself at index
/// `centre`; `has_centre` false: the site's own ray gave no sample and `centre` is where it would
/// fall) and the valley level under the site. A sample's prominence is its height over the
/// higher of the lowest values either side of it: a cusp between two valleys has its height over
/// the higher valley, a step (rest material beside a cut surface: a monotone run) has none. The
/// scallop is the greatest prominence; the valley under the site is the higher of the lowest
/// values either side of it (without a sample of its own: those of the samples either side).
fn prominence(line: &[f64], centre: usize, has_centre: bool) -> (f64, f64) {
    let n = line.len();
    if n == 0 {
        return (0.0, f64::INFINITY);
    }
    let mut suf = vec![0.0; n];
    let mut m = f64::INFINITY;
    for i in (0..n).rev() {
        m = m.min(line[i]);
        suf[i] = m;
    }
    let (mut pre, mut best) = (f64::INFINITY, 0.0f64);
    let mut base = f64::INFINITY;
    let c = centre.min(n);
    for i in 0..n {
        pre = pre.min(line[i]);
        let floor = pre.max(suf[i]);
        best = best.max(line[i] - floor);
        if has_centre && i == c {
            base = floor;
        }
    }
    if !has_centre {
        let before = line[..c].iter().copied().fold(f64::INFINITY, f64::min);
        let after = line[c..].iter().copied().fold(f64::INFINITY, f64::min);
        base = if c == 0 {
            after
        } else if c == n {
            before
        } else {
            before.max(after)
        };
    }
    (best, base)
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
    let one = |&(p, n): &([f64; 3], [f64; 3])| measure_site(scene, &near, sign, p, n, cutoff, o);
    // (natively on every core)
    #[cfg(not(target_arch = "wasm32"))]
    let per: Vec<Site> = {
        use rayon::prelude::*;
        sites.par_iter().map(one).collect()
    };
    #[cfg(target_arch = "wasm32")]
    let per: Vec<Site> = sites.iter().map(one).collect();
    summarize(per, o)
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
