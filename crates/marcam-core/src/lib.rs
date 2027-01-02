//! marcam: a 4th-axis (rotary) CAM engine.
//!
//! Pipeline: [`Job`] (JSON) -> [`plan`] -> machine-neutral [`Toolpath`]s -> [`post`] with a
//! [`Machine`] profile -> G-code, which [`verify_gcode`] can sanity-check.

pub mod archive;
pub mod awindow;
pub mod body;
pub mod budget;
pub mod carry;
pub mod carry_mesh;
pub mod changer;
pub mod check_cache;
pub mod ywindow;
pub use check_cache::CheckCache;
pub mod collision;
pub mod coverage;
pub mod det;
pub mod dexel;
pub mod dropcutter;
pub mod engrave;
pub mod estimate;
pub mod exact;
pub mod exact_mesh;
pub mod exact_patch;
pub mod export;
pub mod features;
pub mod feeds;
mod field;
pub mod finish_bar;
pub mod finish_profile;
pub mod finish_test;
pub mod gcode_in;
pub mod geom;
pub mod geometry;
pub mod gpu_input;
pub mod holding;
pub mod index_cache;
pub mod job;
pub mod kinematics;
pub mod left3d;
pub mod machine;
pub mod mesh;
pub mod numeric;
pub mod offset;
pub mod ops;
pub mod pick_check;
pub mod pickables;
pub mod post;
pub mod prefetch;
pub mod profiles;
pub mod project;
pub mod project_file;
pub mod pvec;
pub mod relief;
pub mod render;
pub mod replace;
pub mod rest_check;
pub mod roughness;
pub mod sim;
pub mod sim3;
pub mod smoothing;
pub mod solid_play;
pub mod strategy;
pub mod suggest;
pub mod surface;
pub mod surface_finish;
pub mod toolpath;
pub mod verify;
pub mod wizards;
pub mod work_zero;

use crate::det::Det;
pub use job::Job;
pub use machine::{FeedMode, Machine};
pub use mesh::Mesh;
pub use toolpath::{Move, Toolpath};
pub use verify::{Issue, IssueKind, Limits};

use dropcutter::{Cutter, DropCutter, OffsetDrop};
use geom::RevolvedProfile;
use job::{Operation, Program, ToolShape};
use std::fmt;
use toolpath::Builder;

/// Errors found while planning a job.
#[derive(Debug, Clone, PartialEq)]
pub enum Error {
    UnsupportedSchema(String),
    UnknownTool {
        program: String,
        tool: u32,
    },
    WrongToolShape {
        program: String,
        tool: u32,
        operation: &'static str,
        needs: &'static str,
    },
    /// Anything else wrong with the job.
    Invalid(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::UnsupportedSchema(v) => write!(
                f,
                "unsupported schema_version {v:?} (expected {:?})",
                job::SCHEMA_VERSION
            ),
            Error::UnknownTool { program, tool } => {
                write!(f, "program {program}: tool T{tool} is not defined")
            }
            Error::WrongToolShape {
                program,
                tool,
                operation,
                needs,
            } => write!(
                f,
                "program {program}: {operation} needs a {needs} tool, T{tool} is not one"
            ),
            Error::Invalid(s) => write!(f, "{s}"),
        }
    }
}

impl std::error::Error for Error {}

fn op_name(op: &Operation) -> &'static str {
    match op {
        Operation::RotaryTurning(_) => "rotary_turning",
        Operation::HelicalKnurl(_) => "helical_knurl",
        Operation::FlankChamfer(_) => "flank_chamfer",
        Operation::RotaryThread(_) => "rotary_thread",
        Operation::RotaryParallel(_) => "rotary_parallel",
        Operation::RotaryFlowline(_) => "rotary_flowline",
        Operation::RotaryWall(_) => "rotary_wall",
        Operation::RotaryAdaptiveFinish(_) => "rotary_adaptive_finish",
        Operation::RotaryPocket(_) => "rotary_pocket",
        Operation::RotaryDeburr(_) => "rotary_deburr",
        Operation::RotaryRough(_) => "rotary_rough",
        Operation::Face(_) => "face",
        Operation::Pocket(_) => "pocket",
        Operation::Drill(_) => "drill",
        Operation::Bore(_) => "bore",
        Operation::ProbeFeature(_) => "probe_feature",
        Operation::Chamfer(_) => "chamfer",
        Operation::ThreadMill(_) => "thread_mill",
        Operation::Contour(_) => "contour",
        Operation::Outline(_) => "outline",
        Operation::Trace(_) => "trace",
        Operation::Raster3d(_) => "raster3d",
        Operation::Waterline(_) => "waterline",
        Operation::AdaptiveFinish(_) => "adaptive_finish",
        Operation::Rough3d(_) => "rough3d",
        Operation::Engrave(_) => "engrave",
        Operation::Vcarve(_) => "vcarve",
        Operation::Parting(_) => "parting",
        Operation::Custom(_) => "custom",
        Operation::ImportNc(_) => "import_nc",
    }
}

/// Facets around the axis when a profile is revolved into a finishing mesh.
pub const PROFILE_SEGMENTS: usize = 720;

/// Planning context shared by the programs of a job.
/// The part's largest radius (about X) over `a <= x <= b`: each triangle cut to that slab,
/// the farthest corner of what is left (0 where the part has nothing there).
fn part_radius_over(m: &Mesh, a: f64, b: f64) -> f64 {
    if b < a {
        return 0.0;
    }
    let rad = |p: [f64; 3]| p[1].hypot(p[2]);
    let mut best = 0.0f64;
    for t in &m.triangles {
        let (lo, hi) = t
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), p| {
                (l.min(p[0]), h.max(p[0]))
            });
        if hi < a || lo > b {
            continue;
        }
        for i in 0..3 {
            let (p, q) = (t[i], t[(i + 1) % 3]);
            if (a..=b).contains(&p[0]) {
                best = best.max(rad(p));
            }
            // where the edge crosses the slab's two faces
            for x in [a, b] {
                if (p[0] - x) * (q[0] - x) < 0.0 {
                    let u = (x - p[0]) / (q[0] - p[0]);
                    best = best.max(rad([x, p[1] + u * (q[1] - p[1]), p[2] + u * (q[2] - p[2])]));
                }
            }
        }
    }
    best
}

struct Ctx<'a> {
    job: &'a Job,
    profile: Option<RevolvedProfile>,
    mesh: Option<&'a Mesh>,
    revolved: Option<Mesh>,
    /// Operations planned before, reused when nothing they depend on changed.
    cache: Option<&'a mut PlanCache>,
    /// What every operation of this job depends on besides itself (stock, part, ...): part of
    /// each cache key.
    job_key: u64,
    /// The moves of the programs planned so far, kept when a rest roughing needs them.
    prior: Vec<Vec<Move>>,
    /// The same when only the stock above a top set down in it is looked up ([`Ctx::before`]):
    /// apart, so that nothing else plans around an earlier program it did not use to see.
    left: Vec<Vec<Move>>,
    /// Whether a program planned so far cuts anything.
    cut_before: bool,
    /// The tools of the operations so far (this one's included): part of each cache key, so an
    /// operation added with a new tool after it leaves it planned (Mar: "adding a new operation
    /// will trigger a full toolpath regen")
    tools_so_far: Vec<u32>,
}

impl Ctx<'_> {
    /// The programs planned so far, for the stock standing above an operation's top.
    fn before(&self) -> &[Vec<Move>] {
        if self.left.is_empty() {
            &self.prior
        } else {
            &self.left
        }
    }
}

/// A hasher fed by a writer (a value serialised straight into it, without the text).
struct HashWriter(std::collections::hash_map::DefaultHasher);

impl std::io::Write for HashWriter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        use std::hash::Hasher;
        self.0.write(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// What the moves before a rest roughing are, for its cache key.
fn moves_key(prior: &[Vec<Move>], before: &[Move]) -> u64 {
    use std::hash::Hasher;
    let mut w = HashWriter(Default::default());
    for m in prior.iter().flatten().chain(before) {
        let _ = serde_json::to_writer(&mut w, m);
    }
    w.0.finish()
}

/// Whether an operation is planned on the stock the moves before it left (so its plan
/// depends on them); `carried`: in a setup whose stock the one before left. Every planner that
/// reads them is here, or is planned with them in its key otherwise (`aware`, `over_rim`): one left
/// out is replayed from the plan cache on stock that is no longer there (fast::plan_cache_prior).
fn uses_prior(op: &Operation, carried: bool) -> bool {
    match op {
        Operation::Rough3d(r) => r.rest || carried || !r.indexes.is_empty() || r.index_count > 0,
        Operation::RotaryRough(r) => r.rest,
        Operation::RotaryPocket(r) => r.rest,
        // (round a boss: the side it goes in on; the shank and the holder clear of the bar)
        Operation::ThreadMill(_) | Operation::RotaryDeburr(_) => true,
        // (its rapids just over the material left)
        Operation::AdaptiveFinish(_) | Operation::RotaryAdaptiveFinish(_) => true,
        // (its approach from the bar as the moves before left it; a parting's start; a thread's)
        Operation::HelicalKnurl(_) | Operation::Parting(_) | Operation::RotaryThread(_) => true,
        // (off the axis: its descents stop over the material the moves before left)
        Operation::RotaryWall(o) => o.y_offset != 0.0 || o.follow_walls,
        _ => false,
    }
}

/// Whether roughing operation `op` cuts only what the operations before it left (3D roughing always
/// does in a vise setup, `three`, whose stock the one before left, `carried`; the rotary ones never do
/// on a carried bar, which they take as it came): posted without them, it would go through the stock
/// they were to take.
fn cuts_rest(op: &Operation, three: bool, carried: bool) -> bool {
    match op {
        Operation::Rough3d(o) => three && (o.rest || carried),
        Operation::RotaryRough(o) => o.rest && !carried,
        Operation::RotaryPocket(o) => o.rest && !carried,
        _ => false,
    }
}

/// Whether an operation in the bar's box `sb` is a pocket, a bore, a drilling or a contour with
/// its top below the bar's radius: what stands above it is the bar as the moves before left it.
fn under_bar(op: &Operation, sb: &job::StockBox) -> bool {
    let below = |top: Option<f64>| top.is_some_and(|t| t < sb.max[2] - 1e-6);
    match op {
        Operation::Pocket(o) if !o.regions.is_empty() => {
            o.regions.iter().any(|r| below(r.top.or(o.top)))
        }
        Operation::Pocket(o) => below(o.top),
        Operation::Bore(o) => below(o.top),
        Operation::Drill(o) => below(o.top),
        Operation::Contour(o) if !o.regions.is_empty() => {
            o.regions.iter().any(|r| below(r.top.or(o.top)))
        }
        Operation::Contour(o) => below(o.top),
        _ => false,
    }
}

/// Whether an operation on a vise's block `sb` is a pocket, a bore, a contour or an outline with
/// its top below the block's: the stock above it, as the moves before left it, is cleared on the way down. (Not a
/// pocket to the part's floor: that one starts at the block's top whatever was cut before.)
fn under_block(op: &Operation, sb: &job::StockBox) -> bool {
    let below = |top: Option<f64>| top.is_some_and(|t| t < sb.max[2] - 1e-6);
    match op {
        Operation::Pocket(o) if !o.regions.is_empty() => o
            .regions
            .iter()
            .any(|r| !r.follow_floor && below(r.top.or(o.top))),
        Operation::Pocket(o) => !o.follow_floor && below(o.top),
        Operation::Bore(o) => below(o.top),
        Operation::Contour(o) if !o.regions.is_empty() => {
            o.regions.iter().any(|r| below(r.top.or(o.top)))
        }
        Operation::Contour(o) => below(o.top),
        Operation::Outline(o) => below(o.top),
        _ => false,
    }
}

/// Whether an operation starts from a top set down in the stock, on a vise's block (`three`) or in the
/// bar's box `sb`: posted without the operations that cleared what stood above it, it would go through
/// that.
fn set_down_in(op: &Operation, three: bool, sb: &job::StockBox) -> bool {
    match op {
        Operation::Drill(o) if three => o.top.is_some_and(|t| t < sb.max[2] - 1e-6),
        _ if three => under_block(op, sb),
        _ => under_bar(op, sb),
    }
}

/// One picked outline of a contour as a contour of its own.
fn region_contour(o: &job::Contour, r: &job::Region) -> job::Contour {
    let mut one = o.clone();
    one.regions.clear();
    one.path = r.path.clone();
    if let Some(side) = &r.side {
        one.side = side.clone();
    }
    one.top = r.top.or(o.top);
    one.depth = r.depth;
    one
}

/// The box round all of a contour's picked outlines and what it cuts beside them (about: its tool,
/// its leads and passes), and the lowest of their tops. Nothing for one outline: what it cuts is
/// box enough.
fn contour_box(op: &Operation, d: f64) -> ([f64; 2], [f64; 2], f64) {
    let mut low = f64::INFINITY;
    let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    if let Operation::Contour(o) = op {
        let beside = o.xy_stepover.unwrap_or(0.4 * d) * o.xy_passes.max(1) as f64
            + o.finish_pass
            + o.lead_in.max(o.lead_out)
            + o.clear_width
            + d;
        for g in o.regions.iter().filter(|_| o.regions.len() > 1) {
            low = low.min(g.top.or(o.top).unwrap_or(f64::INFINITY));
            for p in &g.path {
                for k in 0..2 {
                    lo[k] = lo[k].min(p[k] - beside);
                    hi[k] = hi[k].max(p[k] + beside);
                }
            }
        }
    }
    (lo, hi, low)
}

/// A circle as a closed outline.
fn circle_path(c: [f64; 2], r: f64) -> Vec<[f64; 2]> {
    (0..=96)
        .map(|k| {
            let a = std::f64::consts::TAU * (k % 96) as f64 / 96.0;
            [c[0] + r * a.dcos(), c[1] + r * a.dsin()]
        })
        .collect()
}

/// Less than this above an operation's top (mm) is how finely the bar is known.
const BAR_KNOWN: f64 = 0.06;
/// The bar's cells, where the stock above a top set down in it is looked up (mm).
const BAR_H: f64 = 0.1;

/// How coarsely the bar is known where it is not looked at in 3D but on its map round the axis (a
/// bar carried in, or not a round one): a wall on it is this far from where it is (mm), its
/// cells' width at the bar's surface, and a floor up to [`BAR_MAP_KNOWN`] over where it is.
fn bar_blur(job: &Job) -> f64 {
    if job.carried.is_some() || job.stock.section.is_some() {
        std::f64::consts::TAU * job.stock.radius / 240.0
    } else {
        0.0
    }
}

/// [`BAR_KNOWN`] on the map round the axis (mm).
const BAR_MAP_KNOWN: f64 = 0.1;

/// The height the bar stands at somewhere, turned to an operation's angle.
type BarAt = Box<dyn Fn(f64, f64) -> Option<f64>>;

/// How high the bar (or the piece carried in) stands between `lo` and `hi` in X and Y after the
/// moves before, turned to `index_a`; none where it is no higher than `top`.
#[allow(clippy::too_many_arguments)]
fn bar_at(
    job: &Job,
    prior: &[Vec<Move>],
    before: &[Move],
    sb: &job::StockBox,
    index_a: f64,
    top: f64,
    lo: [f64; 2],
    hi: [f64; 2],
) -> Result<BarAt, String> {
    const H: f64 = BAR_H;
    let most = sb.max[2];
    if job.carried.is_some() || job.stock.section.is_some() {
        let mut map = indexed_bar(job, prior);
        // (past the part's own stretch of the bar: as far as asked)
        let mut area = *sb;
        for k in 0..2 {
            area.min[k] = area.min[k].min(lo[k]);
            area.max[k] = area.max[k].max(hi[k]);
        }
        let (hm, _) = indexed_stock(job, &mut map, &mut 0, before, &area, 0.25, index_a)?;
        return Ok(Box::new(move |x, y| Some(hm.at(x, y))));
    }
    // the bar in 3D, above the top in the box only
    let (mut a, mut b) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for c in 0..8 {
        let pick = |k: usize, l: f64, h: f64| if (c >> k) & 1 == 0 { l } else { h };
        let (p, _) = dexel::pose(
            pick(0, lo[0], hi[0]),
            pick(1, lo[1], hi[1]),
            pick(2, top, most),
            index_a,
        );
        for k in 0..3 {
            a[k] = a[k].min(p[k] - 2.0 * H);
            b[k] = b[k].max(p[k] + 2.0 * H);
        }
    }
    let mut dx = dexel::Dexel::bar_within(job.stock.radius, job.stock.length, H, a, b);
    let moves: Vec<Move> = prior.iter().flatten().chain(before).cloned().collect();
    let segs: Vec<sim::Segment> = sim::segments(&[bar_toolpath(job, &moves)])
        .into_iter()
        .filter(|s| !s.rapid)
        .collect();
    dexel::replay(&mut dx, &segs, &|t| tool_solid(job, t), 0.25, 0.0);
    Ok(Box::new(move |x, y| {
        dx.column(x, y, index_a, top, most, 0.5 * H).map(|c| c.0)
    }))
}

/// The bar over a box of an operation's outlines, above `top` ([`bar_at`]).
struct BarSeen {
    lo: [f64; 2],
    hi: [f64; 2],
    top: f64,
    at: BarAt,
}

/// How high the bar stands over each round hole of a bore or a drilling, where that is above its
/// top: the bar looked at once for all of them.
#[allow(clippy::too_many_arguments)]
fn bar_over_holes(
    job: &Job,
    prior: &[Vec<Move>],
    before: &[Move],
    sb: &job::StockBox,
    index_a: f64,
    top: f64,
    points: &[[f64; 2]],
    d: f64,
) -> Result<Vec<Option<f64>>, String> {
    if top >= sb.max[2] - 1e-6 || points.is_empty() {
        return Ok(vec![None; points.len()]);
    }
    // (not so small a hole that it falls between the bar's cells)
    let r = (0.5 * d).max(0.25);
    let regions: Vec<engrave::Region> = points
        .iter()
        .map(|&p| engrave::Region::new(&[circle_path(p, r)], 1.0))
        .collect();
    let end = |k: usize, f: fn(f64, f64) -> f64, of: &dyn Fn(&engrave::Region) -> [f64; 2]| {
        regions.iter().map(|g| of(g)[k]).reduce(f).unwrap_or(0.0)
    };
    let lo = [0, 1].map(|k| end(k, f64::min, &|g| g.lo));
    let hi = [0, 1].map(|k| end(k, f64::max, &|g| g.hi));
    let at = bar_at(job, prior, before, sb, index_a, top, lo, hi)?;
    let blur = bar_blur(job);
    let (known, off) = if blur > 0.0 {
        (BAR_MAP_KNOWN, (1.5 * BAR_H + blur).min(0.6 * r))
    } else {
        (BAR_KNOWN, 1.5 * BAR_H)
    };
    Ok(regions
        .iter()
        .map(|g| bar_highest(g, &at, top, sb, known, off))
        .collect())
}

/// How high the bar stands under a tool of radius `r` along the feed moves of `tail`, an
/// operation planned from its `top` at `index_a`; None where that is no higher than its top. (A
/// cell less than the radius, as on a vise: the walls beside it are not in its way.) `seen`: the bar
/// as looked at for the operation's outlines before, over all of them at once (`all`: their box and
/// lowest top). `made`: the operation's own moves so far, and its cutter.
#[allow(clippy::too_many_arguments)]
fn bar_over_along(
    job: &Job,
    prior: &[Vec<Move>],
    before: &[Move],
    sb: &job::StockBox,
    index_a: f64,
    top: f64,
    r: f64,
    tail: &[Move],
    made: (&[Move], &Cutter),
    all: ([f64; 2], [f64; 2], f64),
    seen: &mut Option<BarSeen>,
) -> Result<Option<f64>, String> {
    let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for seg in sim3::segments_of3(tail, 0) {
        for p in seg.from.iter().filter(|_| !seg.rapid).chain([&seg.to]) {
            for k in 0..2 {
                lo[k] = lo[k].min(p[k] - r);
                hi[k] = hi[k].max(p[k] + r);
            }
        }
    }
    // (no further than the bar itself: `sb` is only the part's stretch of it)
    let rad = job.stock.radius.max(sb.max[2]);
    let (least, most) = ([-job.stock.length, -rad], [0.0, rad]);
    for k in 0..2 {
        (lo[k], hi[k]) = (lo[k].max(least[k]), hi[k].min(most[k]));
    }
    if !(hi[0] > lo[0] && hi[1] > lo[1]) {
        return Ok(None);
    }
    let has = |s: &BarSeen| {
        (0..2).all(|k| s.lo[k] <= lo[k] + 1e-9 && s.hi[k] >= hi[k] - 1e-9) && s.top <= top
    };
    if !seen.as_ref().is_some_and(has) {
        let (mut a, mut b, mut low) = (lo, hi, top);
        for (l, h, t) in [all]
            .into_iter()
            .chain(seen.as_ref().map(|s| (s.lo, s.hi, s.top)))
        {
            for k in 0..2 {
                a[k] = a[k].min(l[k].max(least[k]));
                b[k] = b[k].max(h[k].min(most[k]));
            }
            low = low.min(t);
        }
        let at = bar_at(job, prior, before, sb, index_a, low, a, b)?;
        *seen = Some(BarSeen {
            lo: a,
            hi: b,
            top: low,
            at,
        });
    }
    let at = &seen.as_ref().expect("looked at above").at;
    // (finer than the tool, but no more than some 200,000 cells)
    let cell = (r / 4.0)
        .clamp(0.05, 0.25)
        .max(((hi[0] - lo[0]) * (hi[1] - lo[1]) / 200_000.0).sqrt())
        .min(r / 2.0);
    let area = job::StockBox {
        min: [lo[0], lo[1], sb.min[2]],
        max: [hi[0], hi[1], sb.max[2]],
    };
    let mut hm = sim3::Heightmap3::new(&area, cell);
    for j in 0..hm.ny {
        for i in 0..hm.nx {
            let (x, y) = hm.centre(i, j);
            hm.z[j * hm.nx + i] = at(x, y).unwrap_or(f64::NEG_INFINITY);
        }
    }
    // (what its outlines before this one cut: one under another starts at that one's floor)
    for seg in sim3::segments_of3(made.0, 0) {
        sim3::apply_segment3(&mut hm, &seg, Some(made.1), cell);
    }
    let blur = bar_blur(job);
    let known = if blur > 0.0 { BAR_MAP_KNOWN } else { BAR_KNOWN };
    let inside = hm.cell + blur.min(0.5 * r);
    let over = highest_within(&hm, tail, r - inside).unwrap_or(f64::NEG_INFINITY);
    if over <= top + known {
        return Ok(None);
    }
    // (down the bar's side the stock is highest at the tool's very edge, in the cell left out:
    // as much higher there as the round bar is, no more, where a wall stands beside it)
    let out = tail
        .iter()
        .filter_map(|m| match m {
            Move::Line3 { y, .. } => Some(y.abs()),
            _ => None,
        })
        .fold(0.0, f64::max);
    let round = |y: f64| (rad * rad - y.max(0.0).powi(2)).max(0.0).sqrt();
    let edge = (round(out - r) - round(out - r + inside)).max(0.0);
    let most = highest_within(&hm, tail, r + hm.cell).unwrap_or(over);
    let over = most.min(over + edge);
    Ok(Some((over + 0.5 * BAR_H).min(sb.max[2])))
}

/// How high the bar (or the piece carried in) stands in the pocket `op`'s outline after the
/// moves before, the part turned to the pocket's angle; None where that is no higher than its rim.
fn bar_over(
    job: &Job,
    prior: &[Vec<Move>],
    before: &[Move],
    sb: &job::StockBox,
    op: &job::Pocket,
) -> Result<Option<f64>, String> {
    let Some(top) = op.top.filter(|&t| t < sb.max[2] - 1e-6) else {
        return Ok(None);
    };
    let paths = if op.paths.is_empty() {
        let [x0, y0, x1, y1] = op.rect;
        vec![vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1], [x0, y0]]]
    } else {
        op.paths.clone()
    };
    let region = engrave::Region::new(&paths, 1.0);
    let (lo, hi) = (region.lo, region.hi);
    if !(hi[0] > lo[0] && hi[1] > lo[1]) {
        return Ok(None);
    }
    let at = bar_at(job, prior, before, sb, op.index_a, top, lo, hi)?;
    Ok(bar_highest(&region, &at, top, sb, BAR_KNOWN, 1.5 * BAR_H))
}

/// The highest the bar stands in an outline, where that is more than `known` above `top`, no nearer
/// its edge than `off`.
fn bar_highest(
    region: &engrave::Region,
    at: &BarAt,
    top: f64,
    sb: &job::StockBox,
    known: f64,
    off: f64,
) -> Option<f64> {
    let (lo, hi) = (region.lo, region.hi);
    let cell = (((hi[0] - lo[0]) * (hi[1] - lo[1])) / 20_000.0)
        .sqrt()
        .max(0.2);
    let n = |k: usize| (((hi[k] - lo[k]) / cell).ceil() as usize).max(1);
    let (nx, ny) = (n(0), n(1));
    let mut best = f64::NEG_INFINITY;
    // (the cells' middles, in the outline: not the hair a tool before left beside its walls)
    for j in 0..ny {
        let y = lo[1] + (hi[1] - lo[1]) * (j as f64 + 0.5) / ny as f64;
        let spans = region.spans(y);
        for i in 0..nx {
            let x = lo[0] + (hi[0] - lo[0]) * (i as f64 + 0.5) / nx as f64;
            if spans.iter().any(|&(a, b)| x >= a && x < b) && region.distance([x, y], 1.0) > off {
                best = best.max(at(x, y).unwrap_or(f64::NEG_INFINITY));
            }
        }
    }
    (best > top + known).then(|| (best + 0.5 * BAR_H).min(sb.max[2]))
}

/// Where the moves before cut (not how fast), for an in-process operation's cache key: a
/// feed changed before it does not plan it again.
fn cuts_key(prior: &[Vec<Move>], before: &[Move]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for m in prior.iter().flatten().chain(before) {
        match m {
            Move::Line3 { x, y, z, .. } => {
                (0u8, x.to_bits(), y.to_bits(), z.to_bits()).hash(&mut h)
            }
            Move::Rapid3 { x, y, z } => (
                1u8,
                x.map(f64::to_bits),
                y.map(f64::to_bits),
                z.map(f64::to_bits),
            )
                .hash(&mut h),
            Move::ToolChange { tool, .. } => (2u8, *tool).hash(&mut h),
            _ => {}
        }
    }
    h.finish()
}

/// Where the moves before cut and with which tools, for the key of a path cleared of the stock
/// they left ([`flowline_shank_clear`]): every move's numbers hashed as they are (not written
/// out as JSON, which made each plan of each flowline serialise the whole path before it), and
/// the shapes of the tools they change to.
fn left_stock_key(job: &Job, prior: &[Vec<Move>], before: &[Move]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    let bits = |v: Option<f64>| v.map(f64::to_bits);
    let mut tools = std::collections::BTreeSet::new();
    for m in prior.iter().flatten().chain(before) {
        match m {
            Move::Rapid3 { x, y, z } => (0u8, bits(*x), bits(*y), bits(*z)).hash(&mut h),
            Move::Line3 {
                x,
                y,
                z,
                axis,
                feed,
            } => (
                1u8,
                x.to_bits(),
                y.to_bits(),
                z.to_bits(),
                axis.map(f64::to_bits),
                feed.to_bits(),
            )
                .hash(&mut h),
            Move::Pose { tip, axis, feed } => (
                2u8,
                tip.map(f64::to_bits),
                axis.map(f64::to_bits),
                bits(*feed),
            )
                .hash(&mut h),
            Move::YOffset { y, ball_r } => (3u8, y.to_bits(), ball_r.to_bits()).hash(&mut h),
            Move::ToolChange { tool, .. } => {
                tools.insert(*tool);
                (4u8, *tool).hash(&mut h)
            }
            Move::Rapid { x, r, a } => (5u8, bits(*x), bits(*r), bits(*a)).hash(&mut h),
            Move::Plunge { r, feed } => (6u8, r.to_bits(), feed.to_bits()).hash(&mut h),
            Move::Cut {
                x,
                r,
                a,
                feed,
                plunge_cap,
            } => (
                7u8,
                x.to_bits(),
                r.to_bits(),
                a.to_bits(),
                feed.to_bits(),
                plunge_cap.to_bits(),
            )
                .hash(&mut h),
            Move::Comment { .. }
            | Move::Stop { .. }
            | Move::Dwell { .. }
            | Move::Operation { .. } => {}
        }
    }
    // (the stock the check cuts is cut with each tool's shape)
    for t in tools {
        t.hash(&mut h);
        format!("{:?}", tool_cutter(job, t)).hash(&mut h);
    }
    h.finish()
}

/// The block left by the moves before a rest roughing (the programs before it and its own
/// program so far), widened by its tool: see [`strategy::three_axis::RestMap`]. Its work
/// counts against the operation's budget.
fn rest_map(
    job: &Job,
    prior: &[Vec<Move>],
    before: &[Move],
    sb: &job::StockBox,
    c: &Cutter,
) -> Result<strategy::three_axis::RestMap, String> {
    let hm = rest_heightmap(job, prior, before, sb, c)?;
    // (a block carried over: its other side's cuts too)
    let bottoms = job.carried.as_ref().map(|k| k.bottoms(&hm));
    Ok(strategy::three_axis::RestMap::with_bottoms(
        &hm,
        c.radius(),
        bottoms.as_deref(),
    ))
}

/// What the moves before (the earlier programs', and this one's so far) leave of the stock.
fn rest_heightmap(
    job: &Job,
    prior: &[Vec<Move>],
    before: &[Move],
    sb: &job::StockBox,
    c: &Cutter,
) -> Result<sim3::Heightmap3, String> {
    // cells an eighth of the tool's radius (between 0.02 and 0.25 mm)
    let cell = (c.radius() / 8.0).clamp(0.02, 0.25);
    cut_heightmap(job, prior, before, sb, cell, c.radius(), "rest roughing")
}

/// What clears a path of the stock: its moves, where the tool stands (X, radius, A), the stock
/// (the bar as the operations before left it, and the bar as it came with those moves), the
/// bar, the tool's cutter and a toolpath maker; the moves, whether anything changed, and what
/// the plan warns of.
type Clearing<'a> = dyn Fn(
        &[Move],
        Option<(f64, f64, f64)>,
        &mut sim::RadialMap,
        &strategy::flowline_reach::Before,
        (f64, f64, f64),
        &Cutter,
        &dyn Fn(Vec<Move>) -> Toolpath,
    ) -> (Vec<Move>, bool, Vec<String>)
    + 'a;

/// A rotary operation's moves from `first` on, `work` done on them: rotary flowline's, the
/// cutting moves left out where the tool's body would go into the stock the moves before left
/// ([`strategy::flowline_reach`]); finishing's, the lifts between pieces made low hops
/// ([`strategy::finish_links`]). Tested
/// on that stock as the holder and shank check builds it (0.4 mm stamps, the same grid, the
/// tool offset in Y where the moves have it). A warning says how many were left out, and the
/// flutes or stickout that would reach. `start`: where the tool stood before them (X, radius, A).
///
/// The result is kept in the plan cache (`cache`, under `raw_key`, the flowline as planned, and
/// the moves before it): the clearing runs again only when those change.
///
/// It is not the 3D confirmation the check ends with (`confirm_in_3d`, a tri-dexel of the whole
/// bar): too slow to plan with. The radial map reads a pocket cut from the side as solid, so a
/// move the check would pass should not be left out here, but may be.
#[allow(clippy::too_many_arguments)]
fn cleared_path(
    job: &Job,
    prior: &[Vec<Move>],
    b: &mut Builder,
    first: usize,
    start: (Option<f64>, Option<f64>, f64),
    number: u32,
    tag: &str,
    work: &Clearing,
    mut cache: Option<&mut PlanCache>,
    raw_key: Option<u64>,
) {
    let (Some(cutter), Some(grid)) = (tool_cutter(job, number), clearing_grid(job)) else {
        return;
    };
    if b.moves.len() <= first + 1 {
        return;
    }
    let len = job.stock.length.max(1.0);
    // (kept under the flowline as planned and what the moves before it are: the clearing is
    // made again when they change, not on each plan)
    let cleared_key = raw_key
        .filter(|_| cache.is_some())
        .map(|k| hash_of(&(k, tag, left_stock_key(job, prior, &b.moves[..first]))));
    if let (Some(c), Some(k)) = (cache.as_deref_mut(), cleared_key) {
        if let Some(hit) = c.map.get(&k).cloned() {
            c.reused(k);
            if !hit.moves.is_empty() {
                // (with this plan's own marker: its number)
                let marker = b.moves[first].clone();
                b.moves.truncate(first);
                b.tell(None, false);
                b.moves.push(marker);
                b.moves.extend(hit.moves.into_iter().skip(1));
            }
            b.warnings.extend(hit.warnings);
            return;
        }
    }
    step_span(Some((800, 830)));
    let (mut stock, made) = check_stock(job, prior, &b.moves[..first], grid);
    let bar = (job.stock.radius, -len, 0.0);
    let mk = |moves: Vec<Move>| bar_toolpath(job, &moves);
    let start = start.0.zip(start.1).map(|(x, r)| (x, r, start.2));
    let (moves, changed, warns) = work(
        &b.moves[first..],
        start,
        &mut stock,
        &made,
        bar,
        &cutter,
        &mk,
    );
    step_span(None);
    if changed {
        // (the page, told the moves again from the first of them: it follows what stands)
        b.moves.truncate(first);
        b.tell(None, false);
        // (the builder's exit state stands: the path's last move is a rapid at the safe radius,
        // which is never left out)
        b.moves.extend(moves);
    }
    b.warnings.extend(warns.iter().cloned());
    if let (Some(c), Some(k)) = (cache, cleared_key) {
        c.keep(
            k,
            CachedOp {
                moves: if changed {
                    b.moves[first..].to_vec()
                } else {
                    Vec::new()
                },
                exit: (None, None, 0.0, None),
                warnings: warns,
                refused: None,
                kept: true,
                reliefs: Vec::new(),
            },
        );
    }
}

/// Where the tool stands for the clearing of `moves` when `start` (X, radius, A) does not say
/// (the first operation of a program): where the rapids that lead them put it, once they have
/// said its X and a radius at or over `safe_r`, all of them at that height or not saying one.
/// Otherwise `start` as it is.
fn start_after_leading_rapids(
    moves: &[Move],
    start: (Option<f64>, Option<f64>, f64),
    safe_r: f64,
) -> (Option<f64>, Option<f64>, f64) {
    if start.0.is_some() && start.1.is_some() {
        return start;
    }
    let (mut x, mut r, mut a) = start;
    for m in moves {
        match *m {
            Move::Rapid {
                x: nx,
                r: nr,
                a: na,
            } => {
                if nr.is_some_and(|v| v < safe_r - 1e-6) {
                    break;
                }
                (x, r) = (nx.or(x), nr.or(r));
                a = na.unwrap_or(a);
                if x.is_some() && r.is_some() {
                    return (x, r, a);
                }
            }
            Move::Operation { .. }
            | Move::ToolChange { .. }
            | Move::Comment { .. }
            | Move::Dwell { .. } => {}
            _ => break,
        }
    }
    start
}

/// The grid [`cleared_path`] tests the moves on (the bar as the check has it: 0.3 mm by 2
/// degrees), or None where it tests nothing: a block in a vise, or a bar too long for it.
fn clearing_grid(job: &Job) -> Option<sim::Grid> {
    if job.stock_box.is_some() {
        return None;
    }
    let len = job.stock.length.max(1.0);
    let grid = sim::Grid::new(-len - 1.0, 3.0, 0.3, 180);
    (grid.len() <= sim::MAX_CELLS).then_some(grid)
}

/// (review item C3) One way's ways in where [`cleared_path`] tests nothing (no cutter for the
/// tool, a block, a bar too long for its grid): each rapid down to the lead-in over a pass's
/// start (over the axis a rapid in the radius, on blade sides a pose along the tool's axis),
/// with the plunge feed straight after it, stops `lead` over the bar as it came, `bar_r` (the
/// ball's lowest point off the axis), and the plunge feeds in from there; a way in that starts
/// no higher than that is fed from where the tool is. What the operations before cut is not
/// known there: the whole bar is taken as there. A rapid is never made lower.
fn lead_ins_over_the_bar(moves: &mut Vec<Move>, bar_r: f64, lead: f64, ball: f64) {
    let top = bar_r + lead;
    // (the next move that is not a comment)
    let next = |moves: &[Move], i: usize| {
        moves[i + 1..]
            .iter()
            .find(|m| !matches!(m, Move::Comment { .. }))
            .cloned()
    };
    let yz = |p: [f64; 3]| p[1].dhypot(p[2]);
    let mut out: Vec<Move> = Vec::with_capacity(moves.len());
    let mut r: Option<f64> = None;
    let mut pose: Option<([f64; 3], [f64; 3])> = None;
    for i in 0..moves.len() {
        let m = moves[i].clone();
        match m {
            Move::Rapid {
                x: None,
                r: Some(nr),
                a: None,
            } if r.is_some_and(|r| r > nr)
                && nr < top - 1e-9
                && matches!(next(moves, i), Some(Move::Plunge { .. })) =>
            {
                let cur = r.unwrap_or(nr);
                if cur > top + 1e-9 {
                    out.push(Move::Rapid {
                        x: None,
                        r: Some(top),
                        a: None,
                    });
                    r = Some(top);
                }
                continue;
            }
            Move::Pose {
                tip,
                axis,
                feed: None,
            } => {
                if let (
                    Some((pt, pa)),
                    Some(Move::Pose {
                        tip: q,
                        axis: qa,
                        feed: Some(_),
                    }),
                ) = (pose, next(moves, i))
                {
                    // (straight down the tool's axis from the last pose to the plunge's start)
                    let along = |a: [f64; 3], b: [f64; 3]| {
                        let d = [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
                        let s = d[0] * axis[0] + d[1] * axis[1] + d[2] * axis[2];
                        let off = [d[0] - s * axis[0], d[1] - s * axis[1], d[2] - s * axis[2]];
                        (s, off[0].dhypot(off[1]).dhypot(off[2]) < 1e-6)
                    };
                    let (s_now, on_line) = along(tip, q);
                    let (s_was, was_on) = along(pt, q);
                    let same =
                        |u: [f64; 3], v: [f64; 3]| (0..3).all(|k| (u[k] - v[k]).abs() < 1e-9);
                    let low = |s: f64| {
                        let c = [0, 1, 2].map(|k| q[k] + axis[k] * (s + ball));
                        yz(c) - ball
                    };
                    if on_line
                        && was_on
                        && same(axis, qa)
                        && same(axis, pa)
                        && s_was > s_now
                        && low(s_now) < top - 1e-9
                    {
                        if low(s_was) < top - 1e-9 {
                            // (the last pose no higher: fed from there)
                            continue;
                        }
                        let (mut lo, mut hi) = (s_now, s_was);
                        for _ in 0..50 {
                            let mid = 0.5 * (lo + hi);
                            if low(mid) < top {
                                lo = mid;
                            } else {
                                hi = mid;
                            }
                        }
                        let t = [0, 1, 2].map(|k| q[k] + axis[k] * hi);
                        out.push(Move::Pose {
                            tip: t,
                            axis,
                            feed: None,
                        });
                        pose = Some((t, axis));
                        continue;
                    }
                }
                pose = Some((tip, axis));
                r = None;
            }
            Move::Pose { tip, axis, .. } => {
                pose = Some((tip, axis));
                r = None;
            }
            Move::Rapid { r: Some(nr), .. } | Move::Plunge { r: nr, .. } => {
                r = Some(nr);
                pose = None;
            }
            Move::Cut { r: nr, .. } => {
                r = Some(nr);
                pose = None;
            }
            _ => {}
        }
        out.push(m);
    }
    *moves = out;
}

/// [`cleared_path`] for rotary flowline: the cutting moves left out where the shank or holder
/// would go into the stock ([`strategy::flowline_reach`]).
#[allow(clippy::too_many_arguments)]
fn flowline_shank_clear(
    job: &Job,
    prior: &[Vec<Move>],
    b: &mut Builder,
    first: usize,
    start: (Option<f64>, Option<f64>, f64),
    number: u32,
    tool: &job::Tool,
    safe_r: f64,
    o: &job::RotaryFlowline,
    cache: Option<&mut PlanCache>,
    raw_key: Option<u64>,
) {
    let body = collision::ToolBody::of(tool);
    let plunge_feed = o.plunge_feed;
    // (review item C3) one way rapids down to the lead-in over each pass's start, and the
    // clearing is what keeps those rapids out of the stock: it tests the moves from where the
    // tool stands. A flowline that starts the program has no such place (the tool's X is not
    // known): its first rapids, at the safe radius, put it over the first pass, and the
    // clearing takes it from there. (Zigzag's path is cleared as it was.)
    let start = if o.cut_direction == job::CutDirection::OneWay {
        start_after_leading_rapids(&b.moves[first..], start, safe_r)
    } else {
        start
    };
    let lead = strategy::flowline_reach::LeadIn {
        general: o.lead_in_mm,
        pencil: o.pencil_lead_in_mm,
    };
    let work = |moves: &[Move],
                start: Option<(f64, f64, f64)>,
                stock: &mut sim::RadialMap,
                made: &strategy::flowline_reach::Before,
                bar: (f64, f64, f64),
                cutter: &Cutter,
                mk: &dyn Fn(Vec<Move>) -> Toolpath| {
        let tested = tested_body(body);
        // (the comments that mark its pencil passes and edge-wrap levels stay in, here and in
        // the cache: taken out below, where they say which moves those are)
        let (moves, rep) = strategy::flowline_reach::keep_shank_clear_marked(
            moves,
            start,
            stock,
            bar,
            number,
            cutter,
            &tested,
            safe_r,
            plunge_feed,
            lead,
            Some(made),
            mk,
        );
        let warns = strategy::flowline_reach::warnings(&rep, &body, number);
        (moves, rep.changed, warns)
    };
    cleared_path(
        job, prior, b, first, start, number, "cleared", &work, cache, raw_key,
    );
    // (review item C3) one way with nothing tested: its ways in kept over the bar as it came
    if o.cut_direction == job::CutDirection::OneWay
        && (tool_cutter(job, number).is_none() || clearing_grid(job).is_none())
    {
        let ball = match tool_cutter(job, number) {
            Some(Cutter::Ball { radius }) => radius,
            Some(Cutter::TaperedBall { tip_radius, .. }) => tip_radius,
            _ => 0.0,
        };
        let mut moves = b.moves.split_off(first);
        lead_ins_over_the_bar(
            &mut moves,
            job.stock.radius,
            o.lead_in_mm.max(o.pencil_lead_in_mm),
            ball,
        );
        b.moves.truncate(first);
        b.tell(None, false);
        b.moves.extend(moves);
    }
    // (the comments that mark the pencil passes and the edge-wrap levels are the flowline's own:
    // they are taken out here, and say which of its moves those passes are)
    if b.moves[first..]
        .iter()
        .any(strategy::flowline_reach::is_marker)
    {
        // (its moves start with its marker: its number)
        let id = match b.moves.get(first) {
            Some(Move::Operation { id, .. }) => Some(*id),
            _ => None,
        };
        let (kept, spans) =
            strategy::flowline_reach::take_markers(&b.moves[first + 1..], id.unwrap_or(0));
        b.moves.truncate(first + 1);
        b.tell(None, false);
        b.moves.extend(kept);
        if id.is_some() {
            b.passes.extend(spans);
        }
    }
}

/// (tested with the flutes a whisker shorter and the shank, neck and holder a whisker fatter:
/// the check's own stamps and tool positions are not these, and a move that grazes it by a
/// hundredth is one it counts)
fn tested_body(body: collision::ToolBody) -> collision::ToolBody {
    let mut tested = body;
    tested.flute_length = (tested.flute_length - 0.05).max(0.0);
    tested.neck_length = (tested.neck_length - 0.05).max(0.0);
    tested.shank_radius += 0.02;
    tested.neck_radius += 0.02;
    tested.holder_radius += 0.02;
    tested
}

/// [`cleared_path`] for rotary finishing on picks: its lifts between pieces made low hops
/// ([`strategy::finish_links`]). `mesh`: the part.
#[allow(clippy::too_many_arguments)]
fn finish_links(
    job: &Job,
    prior: &[Vec<Move>],
    mesh: Option<&Mesh>,
    o: &job::RotaryFinish,
    b: &mut Builder,
    first: usize,
    start: (Option<f64>, Option<f64>, f64),
    number: u32,
    tool: &job::Tool,
    safe_r: f64,
    cache: Option<&mut PlanCache>,
    raw_key: Option<u64>,
) {
    let (Some(mesh), Some(cutter)) = (mesh, tool_cutter(job, number)) else {
        return;
    };
    if o.faces.is_empty() {
        return;
    }
    let Some(grown) = cutter.grown(o.leave_axial) else {
        return;
    };
    let body = collision::ToolBody::of(tool);
    let work = |moves: &[Move],
                start: Option<(f64, f64, f64)>,
                stock: &mut sim::RadialMap,
                _: &strategy::flowline_reach::Before,
                bar: (f64, f64, f64),
                cutter: &Cutter,
                mk: &dyn Fn(Vec<Move>) -> Toolpath| {
        let dc = index_cache::rotary(mesh, grown, 0.0);
        let floor = o.min_radius.max(0.0);
        let part = |x: f64, a: f64| dc.radius_at(x, a, floor) + o.leave_radial;
        let tested = tested_body(body);
        let (moves, rep) = strategy::finish_links::link_pieces(
            moves,
            start,
            stock,
            bar,
            number,
            cutter,
            &tested,
            safe_r,
            (o.feed, o.plunge_feed),
            mesh.max_radius().max(bar.0),
            &part,
            mk,
        );
        (moves, rep.changed, Vec::new())
    };
    cleared_path(
        job, prior, b, first, start, number, "linked", &work, cache, raw_key,
    );
}

/// The bar as the moves before left it, cut as the holder and shank check cuts it: every move
/// (rapids too) stamped 0.4 mm apart, the tool offset in Y where the moves have it; and the bar
/// as it came with those moves, for the finer test of a way in's rapids.
fn check_stock(
    job: &Job,
    prior: &[Vec<Move>],
    before: &[Move],
    grid: sim::Grid,
) -> (sim::RadialMap, strategy::flowline_reach::Before) {
    let mut st = sim::RadialMap::of_job(grid, job);
    let came = st.clone();
    let moves: Vec<Move> = prior.iter().flatten().chain(before).cloned().collect();
    let moves = if moves.iter().any(|m| matches!(m, Move::YOffset { .. })) {
        post::offset_poses(&moves, None)
    } else {
        moves
    };
    let segs = sim::segments(&[bar_toolpath(job, &moves)]);
    let cutters: Vec<Option<Cutter>> = segs
        .iter()
        .map(|s| s.tool.and_then(|t| tool_cutter(job, t)))
        .collect();
    let threads = sim::sim_threads(grid.nx);
    let n = segs.len().div_ceil(4096);
    for (i, (ss, cc)) in segs.chunks(4096).zip(cutters.chunks(4096)).enumerate() {
        phase_step("shank reach", i, n);
        sim::apply_banded(&mut st, ss, cc, 0.4, threads);
    }
    (
        st,
        strategy::flowline_reach::Before {
            stock: came,
            segs,
            cutters,
        },
    )
}

/// The most stock the operations before the `n`th (counted across the job's programs, from 0)
/// leave on the part (mm): the largest of their `leave_radial`, `leave_xy` and `leave_z`, as
/// written; 0 with none.
fn prior_left(job: &Job, n: u32) -> f64 {
    job.programs
        .iter()
        .flat_map(|p| &p.operations)
        .take(n as usize)
        .filter_map(|op| serde_json::to_value(op).ok())
        .flat_map(|v| {
            ["leave_radial", "leave_xy", "leave_z"]
                .map(|k| v.get(k).and_then(|x| x.as_f64()).unwrap_or(0.0))
        })
        .fold(0.0f64, f64::max)
}

/// (Mar) Operation `op` with the stock it leaves taken off what it cuts: its floors (a
/// shallower depth; a drill's bottom; a chamfer raised), and a bore's or a thread's wall (a
/// smaller hole, a shallower thread). Also the walls' stock for a pocket or contour (planned
/// with [`strategy::three_axis::LeaveGuard`]). None: as it is.
fn leave_of(op: &Operation, sb: &job::StockBox) -> Result<(Option<Operation>, f64), String> {
    let less = |depth: f64, z: f64| {
        if z != 0.0 && depth - z <= 0.0 {
            Err(format!(
                "stock to leave on the floor ({z} mm) is as deep as the cut ({depth} mm): nothing left to cut"
            ))
        } else {
            Ok(depth - z)
        }
    };
    let mut o = op.clone();
    let walls = match &mut o {
        Operation::Face(f) => {
            if f.leave_z == 0.0 && f.leave_xy == 0.0 {
                return Ok((None, 0.0));
            }
            f.depth = less(f.depth, f.leave_z)?;
            for r in &mut f.regions {
                r.depth = less(r.depth, f.leave_z)?;
            }
            f.boundary_offset -= f.leave_xy;
            0.0
        }
        Operation::Pocket(p) => {
            if p.leave_z == 0.0 && p.leave_xy == 0.0 {
                return Ok((None, 0.0));
            }
            if p.adaptive && p.leave_xy != 0.0 {
                return Err("stock to leave on the walls of an adaptive pocket: not yet (use a contour finish, or leave 0)".into());
            }
            p.depth = less(p.depth, p.leave_z)?;
            for r in &mut p.regions {
                r.depth = less(r.depth, p.leave_z)?;
            }
            p.leave_xy
        }
        Operation::Contour(c) => {
            if c.leave_z == 0.0 && c.leave_xy == 0.0 {
                return Ok((None, 0.0));
            }
            c.depth = less(c.depth, c.leave_z)?;
            for r in &mut c.regions {
                r.depth = less(r.depth, c.leave_z)?;
            }
            c.leave_xy
        }
        Operation::Drill(d) => {
            if d.leave_z == 0.0 {
                return Ok((None, 0.0));
            }
            d.depth = less(d.depth, d.leave_z)?;
            0.0
        }
        Operation::Bore(b) => {
            if b.leave_z == 0.0 && b.leave_xy == 0.0 {
                return Ok((None, 0.0));
            }
            b.depth = less(b.depth, b.leave_z)?;
            b.diameter -= 2.0 * b.leave_xy;
            if b.diameter <= 0.0 {
                return Err(format!(
                    "stock to leave on the wall ({} mm) closes the hole",
                    b.leave_xy
                ));
            }
            0.0
        }
        Operation::Chamfer(c) => {
            if c.leave_z == 0.0 {
                return Ok((None, 0.0));
            }
            c.top = Some(c.top.unwrap_or(sb.max[2]) + c.leave_z);
            0.0
        }
        Operation::ThreadMill(t) => {
            if t.leave_xy == 0.0 {
                return Ok((None, 0.0));
            }
            let full = t
                .thread_depth
                .unwrap_or(if t.internal { 0.5413 } else { 0.6134 } * t.pitch);
            if full - t.leave_xy <= 0.0 {
                return Err(format!(
                    "stock to leave on the thread ({} mm) is as deep as the thread",
                    t.leave_xy
                ));
            }
            t.thread_depth = Some(full - t.leave_xy);
            0.0
        }
        _ => return Ok((None, 0.0)),
    };
    Ok((Some(o), walls))
}

/// `c` wider by `d` all round (an axial stock to leave on a bar), or why not.
fn grown_for(c: Cutter, d: f64, prog: &str) -> Result<Cutter, Error> {
    c.grown(d).ok_or_else(|| {
        Error::Invalid(format!(
            "program {prog}: stock to leave along X ({d} mm) takes a flat or ball tool, no thinner than it"
        ))
    })
}

/// Whether an in-process stock is planned from (the operation's `in_process`; 2D vise
/// operations).
fn in_process(op: &Operation) -> bool {
    match op {
        Operation::Face(o) => o.in_process,
        Operation::Pocket(o) => o.in_process,
        Operation::Contour(o) => o.in_process,
        Operation::Outline(o) => o.in_process,
        Operation::Drill(o) => o.in_process,
        Operation::Bore(o) => o.in_process,
        _ => false,
    }
}

/// Whether the moves before cut anything (a feed move).
fn has_cuts(prior: &[Vec<Move>], before: &[Move]) -> bool {
    prior.iter().flatten().chain(before).any(|m| {
        matches!(
            m,
            Move::Line3 { .. } | Move::Cut { .. } | Move::Plunge { .. }
        )
    })
}

/// [`has_cuts`], and the cuts of a tool tilted or at an index of the bar: for what an NC export
/// needs before it, not for how an operation is planned.
fn cuts_any(prior: &[Vec<Move>], before: &[Move]) -> bool {
    has_cuts(prior, before)
        || (prior.iter().flatten().chain(before))
            .any(|m| matches!(m, Move::Pose { feed: Some(_), .. }))
}

/// The highest a move of `moves` cuts at (its feed moves' ends).
fn highest_cut(moves: &[Move]) -> f64 {
    moves
        .iter()
        .filter_map(|m| match m {
            Move::Line3 { z, .. } => Some(*z),
            _ => None,
        })
        .fold(f64::NEG_INFINITY, f64::max)
}

/// (Mar) The highest material the moves before (`prior`, `before`) left in the way of `ops`
/// (an operation planned from the stock's top): within its tool's radius `r` of its feed
/// moves. None: none in its way.
fn material_in_way(
    job: &Job,
    prior: &[Vec<Move>],
    before: &[Move],
    ops: &[Move],
    sb: &job::StockBox,
    r: f64,
) -> Result<Option<f64>, String> {
    let cell = (r / 4.0).clamp(0.05, 0.25);
    let hm = cut_heightmap(job, prior, before, sb, cell, r, "in-process stock")?;
    Ok(highest_within(&hm, ops, r + cell * 0.75))
}

/// The moves `plan` plans, taken back out of the builder, on an allowance of work of its own.
fn planned_aside(
    b: &mut Builder,
    plan: &dyn Fn(&mut Builder) -> Result<(), String>,
) -> Result<Vec<Move>, String> {
    let at = (b.moves.len(), b.warnings.len(), b.reliefs.len());
    let was = (b.x, b.r, b.a, b.p3, b.linked, b.hold);
    // (not drawn as it is planned)
    b.hold = true;
    let aside = budget::set_aside();
    budget::start(budget::OP_LIMIT);
    let planned = plan(b);
    budget::put_back(aside);
    let tail = b.moves.split_off(at.0);
    b.warnings.truncate(at.1);
    b.reliefs.truncate(at.2);
    (b.x, b.r, b.a, b.p3, b.linked, b.hold) = was;
    planned.map(|()| tail)
}

/// (Mar's project, 2027-01-02: a bore and a pocket with their top set 4 mm into uncut stock fed
/// straight down through it, the pocket then cut sideways 5 mm deep at a 1 mm step) how high the
/// stock stands, as the moves before left it, where a pocket or bore on a vise goes: `plan` plans
/// it from its `top` and is taken back, and the highest material under the tool along it is
/// looked up (a cell less than its radius: walls beside it are not in its way). None: no higher
/// than its top, so it is planned as it is. Its own allowance of work, not the operation's: an
/// operation that could be planned still can.
#[allow(clippy::too_many_arguments)]
fn stock_above(
    job: &Job,
    prior: &[Vec<Move>],
    stock: &mut BlockLeft,
    b: &mut Builder,
    sb: &job::StockBox,
    r: f64,
    top: f64,
    plan: &dyn Fn(&mut Builder) -> Result<(), String>,
) -> Result<Option<f64>, String> {
    if top >= sb.max[2] - 1e-6 {
        return Ok(None);
    }
    let tail = planned_aside(b, plan)?;
    let Some(hm) = stock.now(job, prior, &b.moves, sb, r) else {
        let w = "the stock above the operation's top is too much to simulate: not looked for, so not cleared in steps (face or clear it first)";
        if !b.warnings.iter().any(|have| have == w) {
            b.warnings.push(w.into());
        }
        return Ok(None);
    };
    // (from where the tool was: the first move starts there)
    let over = highest_within(hm, &tail, r - hm.cell);
    Ok(over.filter(|&z| z > top + INTO).map(|z| z.min(sb.max[2])))
}

/// The block as the moves before left it, for [`stock_above`]: simulated once an operation, then
/// only cut on by the moves it has made since (its holes and regions before).
struct BlockLeft {
    /// How many of the program's moves were there when the operation started.
    from: usize,
    /// The block then, and as the moves up to now left it, with how many cuts of the program's
    /// are in it. None: not looked at yet.
    maps: Option<(sim3::Heightmap3, usize, sim3::Heightmap3, usize)>,
    /// Too much to simulate at any cell the tool can be measured with.
    too_much: bool,
}

impl BlockLeft {
    fn new(from: usize) -> Self {
        BlockLeft {
            from,
            maps: None,
            too_much: false,
        }
    }

    /// The operation is planned again from its start: the block as it was then.
    fn restart(&mut self) {
        if let Some((base, n, map, done)) = &mut self.maps {
            map.clone_from(base);
            *done = *n;
        }
    }

    /// The block as `prior` and the program's `moves` left it, for a tool of radius `r`.
    fn now(
        &mut self,
        job: &Job,
        prior: &[Vec<Move>],
        moves: &[Move],
        sb: &job::StockBox,
        r: f64,
    ) -> Option<&sim3::Heightmap3> {
        let cutter_of = |t: u32| tool_cutter(job, t);
        let cut = |hm: &mut sim3::Heightmap3, segs: &[sim::Segment]| {
            let cell = hm.cell;
            for seg in segs {
                let c = seg.tool.and_then(cutter_of);
                sim3::apply_segment3(hm, seg, c.as_ref(), cell);
            }
        };
        if self.maps.is_none() && !self.too_much {
            let mut segs: Vec<sim::Segment> = Vec::new();
            for (p, m) in prior.iter().enumerate() {
                segs.extend(sim3::segments_of3(m, p as u16));
            }
            let own = sim3::segments_of3(&moves[..self.from], prior.len() as u16);
            let n = own.len();
            segs.extend(own);
            // (coarser for a big job, up to half the tool's radius)
            let most = r / 2.0;
            let mut cell = (r / 4.0).clamp(0.05, 0.25).min(most);
            loop {
                let cells = (sb.max[0] - sb.min[0]) * (sb.max[1] - sb.min[1]) / (cell * cell);
                let work =
                    sim3::work_estimate3(cell, sb.min[2], sb.max[2], &segs, &cutter_of, cell);
                if work + cells <= budget::OP_LIMIT as f64 {
                    break;
                }
                if cell >= most {
                    self.too_much = true;
                    return None;
                }
                cell = (2.0 * cell).min(most);
            }
            let mut hm = sim3::Heightmap3::of_job(job, sb, cell);
            cut(&mut hm, &segs);
            self.maps = Some((hm.clone(), n, hm, n));
        }
        let (_, _, map, done) = self.maps.as_mut()?;
        let own = sim3::segments_of3(moves, prior.len() as u16);
        cut(map, &own[*done..]);
        *done = own.len();
        Some(map)
    }
}

/// The highest the block `hm` stands within `reach` of the feed moves of `ops`.
fn highest_within(hm: &sim3::Heightmap3, ops: &[Move], reach: f64) -> Option<f64> {
    let mut top: Option<f64> = None;
    for seg in sim3::segments_of3(ops, 0) {
        let (Some(a), false) = (seg.from, seg.rapid) else {
            continue;
        };
        let b = seg.to;
        let lo = |v: f64, o: f64| (((v - reach - o) / hm.cell).floor().max(0.0)) as usize;
        let hi = |v: f64, o: f64, n: usize| {
            ((((v + reach - o) / hm.cell).ceil()) as isize).min(n as isize - 1)
        };
        let (i0, j0) = (lo(a[0].min(b[0]), hm.x0), lo(a[1].min(b[1]), hm.y0));
        let (i1, j1) = (
            hi(a[0].max(b[0]), hm.x0, hm.nx),
            hi(a[1].max(b[1]), hm.y0, hm.ny),
        );
        if i1 < i0 as isize || j1 < j0 as isize {
            continue;
        }
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l2 = dx * dx + dy * dy;
        for j in j0..=j1 as usize {
            for i in i0..=i1 as usize {
                let (x, y) = hm.centre(i, j);
                let t = if l2 > 1e-18 {
                    (((x - a[0]) * dx + (y - a[1]) * dy) / l2).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let (ex, ey) = (a[0] + t * dx - x, a[1] + t * dy - y);
                if ex * ex + ey * ey <= reach * reach {
                    let z = hm.z[j * hm.nx + i];
                    top = Some(top.map_or(z, |t: f64| t.max(z)));
                }
            }
        }
    }
    top
}

/// (Mar's impeller) The bar as the programs before left it (the carried bar, or the job's),
/// for [`indexed_stock`] to go on cutting with this program's moves.
fn indexed_bar(job: &Job, prior: &[Vec<Move>]) -> sim::RadialMap {
    let cutter_of = |t: u32| tool_cutter(job, t);
    let mut map = sim::RadialMap::of_job(carry::bar_grid(&job.stock), job);
    if let Some(carry::Carried::Bar(c)) = job.carried.as_deref() {
        map = c.clone();
    }
    let tps: Vec<Toolpath> = prior.iter().map(|m| bar_toolpath(job, m)).collect();
    for seg in sim::segments(&tps) {
        let cut = seg.tool.and_then(cutter_of);
        sim::apply_segment(&mut map, &seg, cut.as_ref(), indexed_step(cut.as_ref()));
    }
    map
}

/// (Mar: "lets try the coarser sampling") how far apart the in-process stock of indexed
/// roughing is cut along each move: half the tool's radius (not less than 0.2 mm). Coarser
/// only ever leaves more material in the simulation (thin slivers at the edges of a tool's
/// path, under 0.03 of its radius deep), never less: the angles after it plan for at least
/// what is there.
fn indexed_step(c: Option<&Cutter>) -> f64 {
    c.map_or(0.2, |c| (0.5 * c.radius()).max(0.2))
}

/// The bar (or the piece carried in) over X `xa..xb` as the moves before (the programs
/// before, and this one's so far) left it: a radial map of it cut by them.
fn bar_after(job: &Job, prior: &[Vec<Move>], before: &[Move], xa: f64, xb: f64) -> sim::RadialMap {
    bar_after_on(
        job,
        prior,
        before,
        sim::Grid::new(xa - 0.5, xb + 0.5, 0.25, 72),
    )
}

/// [`bar_after`] on another grid.
fn bar_after_on(
    job: &Job,
    prior: &[Vec<Move>],
    before: &[Move],
    grid: sim::Grid,
) -> sim::RadialMap {
    let mut st = sim::RadialMap::of_job(grid, job);
    let moves: Vec<Move> = prior.iter().flatten().chain(before).cloned().collect();
    let cutter = |t: u32| tool_cutter(job, t);
    let sg = sim::segments(&[bar_toolpath(job, &moves)]);
    for seg in sg {
        if !seg.rapid {
            let c = seg.tool.and_then(cutter);
            sim::apply_segment(&mut st, &seg, c.as_ref(), 0.1);
        }
    }
    st
}

/// The places along the moves before, 0.25 mm apart, up to which [`left_over`] cuts them in 3D
/// (some tens of seconds at most); past it the radial stock map is read.
const LEFT_OVER_SAMPLES: f64 = 500_000.0;

/// How far from the axis the bar (or the piece carried in) still stands over X `xa..xb` after the
/// moves before: in 3D, the cuts of the indexed roughing too (a radial map keeps the bar where
/// they took it from the side), of that stretch only.
fn left_over(job: &Job, prior: &[Vec<Move>], before: &[Move], xa: f64, xb: f64) -> f64 {
    let moves: Vec<Move> = prior.iter().flatten().chain(before).cloned().collect();
    if job.carried.is_some() || job.stock.section.is_some() {
        return map_top(&bar_after(job, prior, before, xa, xb), xa, xb);
    }
    let r = job.stock.radius;
    let h = DEXEL_H;
    let mut dx = dexel::Dexel::bar_within(
        r,
        job.stock.length,
        h,
        [xa - h, -r - h, -r - h],
        [xb + h, r + h, r + h],
    );
    let segs: Vec<sim::Segment> = sim::segments(&[bar_toolpath(job, &moves)])
        .into_iter()
        .filter(|s| !s.rapid)
        .collect();
    // (a finishing pass of hundreds of thousands of moves over the stretch, the planning fuzz's: many
    // minutes of it. The radial map instead, seconds: nowhere lower than what stands, so the parting
    // starts no deeper, over air at worst where indexed cuts came in from the side)
    let samples: f64 = segs
        .iter()
        .filter_map(|s| {
            s.from
                .map(|f| (dexel::seg_len(s, f) / 0.25).ceil().max(1.0))
        })
        .sum();
    if samples > LEFT_OVER_SAMPLES {
        return map_top(&bar_after(job, prior, before, xa, xb), xa, xb);
    }
    dexel::replay(&mut dx, &segs, &|t| tool_solid(job, t), 0.25, 0.0);
    let n = (((xb - xa) / h).ceil() as usize).max(1);
    let mut top = 0.0f64;
    for i in 0..=n {
        let x = xa + (xb - xa) * i as f64 / n as f64;
        for k in 0..180 {
            top = top.max(dx.radial_top(x, 2.0 * k as f64, r, 0.1));
        }
    }
    // (the rays' spacing: never less than is there)
    (top + 0.5 * h).min(r)
}

/// The highest a radial map stands over X `xa..xb`.
fn map_top(m: &sim::RadialMap, xa: f64, xb: f64) -> f64 {
    let mut top = 0.0f64;
    for i in 0..m.grid.nx {
        let x = m.grid.x(i);
        if x < xa || x > xb {
            continue;
        }
        for j in 0..m.grid.na {
            top = top.max(m.r[i * m.grid.na + j] as f64);
        }
    }
    top
}

fn bar_toolpath(job: &Job, moves: &[Move]) -> Toolpath {
    Toolpath {
        name: String::new(),
        title: String::new(),
        tool: None,
        notes: Vec::new(),
        note_ops: Vec::new(),
        reset_a: false,
        safe_r: job.safe_r(),
        reliefs: Vec::new(),
        passes: Vec::new(),
        moves: moves.to_vec(),
        origin_comment: None,
        plunge_limit: None,
        ramp_angle: None,
        post: None,
    }
}

/// (Mar's impeller) The bar as the moves before left it, seen from above with the part turned
/// to A `index` (indexed 3+1): each column's top and bottom over the block `sb` at `cell` mm.
/// `map` is the bar with this program's moves up to `applied` cut from it: the rest of
/// `before` is cut now (in order, as a simulation of them all from the start would), and
/// `applied` moved on.
fn indexed_stock(
    job: &Job,
    map: &mut sim::RadialMap,
    applied: &mut usize,
    before: &[Move],
    sb: &job::StockBox,
    cell: f64,
    index: f64,
) -> Result<(sim3::Heightmap3, Vec<f64>), String> {
    let cutter_of = |t: u32| tool_cutter(job, t);
    for seg in sim::segments(&[bar_toolpath(job, before)]) {
        if seg.move_index < *applied {
            continue;
        }
        let cut = seg.tool.and_then(cutter_of);
        sim::apply_segment(map, &seg, cut.as_ref(), indexed_step(cut.as_ref()));
    }
    *applied = before.len();
    let m = carry_mesh::bar_mesh(map).rotated_x(index);
    let (x0, y0, nx, ny, top, bot) = carry_mesh::sample_block(&m, cell);
    let block = carry::Carried::Block {
        x0,
        y0,
        cell,
        nx,
        ny,
        top,
        bot,
    };
    let hm = block
        .heightmap(sb, cell)
        .ok_or("the bar could not be seen from above")?;
    let bots = block.bottoms(&hm);
    Ok((hm, bots))
}

/// The rays of the 3D in-process stock of indexed roughing, this far apart (mm).
const DEXEL_H: f64 = 0.2;

/// The rays of the finer 3D stock a rapid the coarse one cannot tell from a graze is looked at
/// on, round it only (mm).
const DEXEL_FINE_H: f64 = 0.05;

/// The operations that take more than [`dexel::HEAVY`] times their tool's normal bite, by
/// program: the bar cut by every program in turn on the 3D stock (rays [`DEXEL_H`] apart), as
/// [`confirm_rapids_3d`] does. For a simulation that has no 3D replay of its own (the GPU's).
pub fn heavy_bites(job: &Job, tps: &[Toolpath]) -> Vec<Vec<dexel::Heavy>> {
    let tool = |t: u32| tool_solid(job, t);
    let mut solid = dexel::Dexel::bar(job.stock.radius, job.stock.length, DEXEL_H);
    let moves: usize = tps
        .iter()
        .map(|tp| sim::segments(std::slice::from_ref(tp)).len())
        .sum();
    let began = work_begin(moves);
    let segs: Vec<Vec<sim::Segment>> = tps
        .iter()
        .map(|tp| sim::segments(std::slice::from_ref(tp)))
        .collect();
    let out = segs
        .iter()
        .enumerate()
        .map(|(k, sg)| {
            let heavy = dexel::replay(&mut solid, sg, &tool, 0.25, DEXEL_H).heavy;
            confirm_heavy(job, &segs, k, heavy)
        })
        .collect();
    work_end(began);
    out
}

/// Program `k`'s overloaded operations as the coarse 3D stock has them, those with only a few
/// such moves ([`dexel::FEW`]) confirmed: each looked at again on rays [`DEXEL_FINE_H`] apart
/// round it, cut by every move before. (A ramp 3 degrees steep took a whole layer of the coarse
/// rays in 0.05 mm of travel: 4.1 times the tool's bite, where there was nothing like it.)
fn confirm_heavy(
    job: &Job,
    segs: &[Vec<sim::Segment>],
    k: usize,
    heavy: Vec<dexel::Heavy>,
) -> Vec<dexel::Heavy> {
    let tool = |t: u32| tool_solid(job, t);
    heavy
        .into_iter()
        .filter_map(|h| {
            let mut h = dexel::Heavy {
                program: k as u16,
                ..h
            };
            if h.moves > dexel::FEW {
                return Some(h);
            }
            let mut real: Vec<(usize, f64)> = Vec::new();
            for &(i, coarse) in &h.first {
                let found = segs[k]
                    .iter()
                    .position(|s| s.move_index == i && !s.rapid)
                    .and_then(|at| {
                        let t = segs[k][at].tool.and_then(tool)?;
                        Some((at, dexel::sweep_box(&segs[k][at], &t, 1.0)?))
                    });
                let Some((at, (lo, hi))) = found else {
                    real.push((i, coarse));
                    continue;
                };
                let mut fine = dexel::Dexel::bar_within(
                    job.stock.radius,
                    job.stock.length,
                    DEXEL_FINE_H,
                    lo,
                    hi,
                );
                for sg in &segs[..k] {
                    dexel::replay(&mut fine, sg, &tool, 0.25, DEXEL_H);
                }
                // (with the moves before it: a bite is by how far the tool came)
                let r = dexel::replay(&mut fine, &segs[k][..=at], &tool, 0.25, DEXEL_H);
                let fine = r
                    .heavy
                    .iter()
                    .flat_map(|f| &f.first)
                    .find(|f| f.0 == i)
                    .copied();
                // (more of them there than are kept: as the coarse one says)
                if r.heavy.iter().any(|f| f.moves > dexel::FEW) {
                    real.push((i, coarse));
                } else {
                    real.extend(fine);
                }
            }
            h.moves = real.len();
            h.first_move = real.first()?.0;
            (h.worst_move, h.worst) =
                real.iter()
                    .copied()
                    .fold((h.first_move, 0.0), |a, b| if b.1 > a.1 { b } else { a });
            h.first = real;
            Some(h)
        })
        .collect()
}

/// The GPU's simulation of a bar on the rotary axis checked as the CPU's is (it has no 3D
/// replay): the rapids it flagged, `flagged` (its segments of the whole job, in
/// [`sim::segments`]'s order, and 2 through the stock or 1 grazing it), confirmed on the 3D
/// stock, and each program's overloaded operations. Each program's (rapids through, rapids
/// grazing: move indices, as the CPU's `rapid_hits`), and its heavy. A carried piece: as
/// flagged (no 3D stock of it), its heavy none.
pub fn confirm_gpu(
    job: &Job,
    tps: &[Toolpath],
    flagged: &[(usize, u8)],
) -> Vec<(Vec<usize>, Vec<usize>, Vec<dexel::Heavy>)> {
    let segs = sim::segments(tps);
    let mut stats: Vec<sim::SimStats> = vec![sim::SimStats::default(); tps.len()];
    for &(s, level) in flagged {
        let Some(seg) = segs.get(s) else {
            continue;
        };
        let st = &mut stats[seg.program as usize];
        if level >= 2 {
            st.rapid_hits.push(seg.move_index);
        } else {
            st.rapid_grazes.push(seg.move_index);
        }
    }
    if job.carried.is_none() {
        let began = work_begin(segs.len());
        let mut st: Vec<&mut sim::SimStats> = stats.iter_mut().collect();
        confirm_rapids_3d(job, tps, &mut st);
        work_end(began);
    }
    stats
        .into_iter()
        .map(|s| (s.rapid_hits, s.rapid_grazes, s.heavy))
        .collect()
}

/// The rapids the radial map flags as through stock or grazing it, confirmed on the 3D stock
/// (a tri-dexel of the bar cut by every move before them): through it (deeper than the radial
/// sim's own [`sim::RAPID_DEPTH`]) still counted; into it by less, a graze, said as one; clear
/// only where the tool is not into it by more than [`dexel::GRAZE`]. First on rays
/// [`DEXEL_H`] apart, where through means deeper than that spacing (the rays are that far
/// apart: a rapid within it of stock it only grazes reads as in it), and the ones in between
/// on rays [`DEXEL_FINE_H`] apart round each.
fn confirm_rapids_3d(job: &Job, tps: &[Toolpath], programs: &mut [&mut sim::SimStats]) {
    use std::collections::HashSet;
    // (every program: the replay also says which operations take more than their tool's
    // bite; Mar's impeller-6, its ball finish after a roughing stopped where its tool
    // reaches, 5.7 times)
    if programs.is_empty() {
        return;
    }
    let last = programs.len() - 1;
    let tool = |t: u32| tool_solid(job, t);
    let segs: Vec<Vec<sim::Segment>> = tps
        .iter()
        .take(last + 1)
        .map(|tp| sim::segments(std::slice::from_ref(tp)))
        .collect();
    let mut solid = dexel::Dexel::bar(job.stock.radius, job.stock.length, DEXEL_H);
    // the ones into the coarse stock but not through it by its spacing
    let mut unsure: Vec<(usize, usize)> = Vec::new();
    for (k, sg) in segs.iter().enumerate() {
        let r = dexel::replay(&mut solid, sg, &tool, 0.25, DEXEL_H);
        let through: HashSet<usize> = r.rapid_hits.iter().map(|h| h.1).collect();
        let touching: HashSet<usize> = r.rapid_grazes.iter().map(|h| h.1).collect();
        let st = &mut *programs[k];
        st.heavy = confirm_heavy(job, &segs, k, r.heavy);
        let mut flagged = std::mem::take(&mut st.rapid_hits);
        flagged.append(&mut st.rapid_grazes);
        flagged.sort_unstable();
        flagged.dedup();
        for i in flagged {
            if through.contains(&i) {
                st.rapid_hits.push(i);
            } else if touching.contains(&i) {
                unsure.push((k, i));
            }
        }
    }
    // each on a fine stock round it, cut by every move before it: those near each other on one
    // stock round them all, cut on from one to the next (the same grid, so the same answers;
    // Mar's impeller: 16 rapids, each its own stock cut from the start, 15 of the 17 minutes)
    let mut found: Vec<(usize, usize, bool)> = Vec::new();
    for group in rapid_groups(job, &segs, &unsure, &tool) {
        let (lo, hi) = group.bounds;
        let mut fine =
            dexel::Dexel::bar_within(job.stock.radius, job.stock.length, DEXEL_FINE_H, lo, hi);
        // (the stock cut up to program `pk`, move `pat`)
        let (mut pk, mut pat) = (0, 0);
        for (k, i, at) in group.rapids {
            while pk < k {
                dexel::replay(&mut fine, &segs[pk][pat..], &tool, 0.25, DEXEL_H);
                (pk, pat) = (pk + 1, 0);
            }
            dexel::replay(&mut fine, &segs[k][pat..at], &tool, 0.25, DEXEL_H);
            pat = at;
            let r = dexel::replay(
                &mut fine,
                std::slice::from_ref(&segs[k][at]),
                &tool,
                0.05,
                sim::RAPID_DEPTH,
            );
            if !r.rapid_hits.is_empty() {
                found.push((k, i, true));
            } else if !r.rapid_grazes.is_empty() {
                found.push((k, i, false));
            }
        }
    }
    for (k, i, hit) in found {
        let st = &mut *programs[k];
        if hit {
            st.rapid_hits.push(i);
        } else {
            st.rapid_grazes.push(i);
        }
    }
    for p in programs.iter_mut() {
        p.rapid_hits.sort_unstable();
        p.rapid_grazes.sort_unstable();
    }
}

/// Rapids [`confirm_rapids_3d`] looks at again on one fine stock: their place (program, move,
/// segment) in order, and the box round them all.
struct RapidGroup {
    rapids: Vec<(usize, usize, usize)>,
    bounds: ([f64; 3], [f64; 3]),
}

/// The most rays (of the three families) one fine stock of [`rapid_groups`] holds: a box
/// round rapids far apart is bigger than the boxes round each, so they go on stocks of
/// their own past it.
const RAPID_GROUP_RAYS: f64 = 2.0e6;

/// The rapids `unsure` (program, move) in order, each with the box round it, grouped while
/// one box holds them all within [`RAPID_GROUP_RAYS`].
fn rapid_groups(
    job: &Job,
    segs: &[Vec<sim::Segment>],
    unsure: &[(usize, usize)],
    tool: &dyn Fn(u32) -> Option<dexel::ToolSolid>,
) -> Vec<RapidGroup> {
    let r = job.stock.radius;
    // (the box clamped to the bar, as the stock is)
    let bar_lo = [-job.stock.length, -r, -r];
    let bar_hi = [0.0, r, r];
    let rays = |lo: [f64; 3], hi: [f64; 3]| {
        let n = [0, 1, 2].map(|c| {
            ((hi[c].min(bar_hi[c]) - lo[c].max(bar_lo[c])).max(0.0) / DEXEL_FINE_H).ceil() + 1.0
        });
        n[0] * n[1] + n[1] * n[2] + n[2] * n[0]
    };
    let mut out: Vec<RapidGroup> = Vec::new();
    for &(k, i) in unsure {
        let Some(at) = segs[k].iter().position(|s| s.move_index == i && s.rapid) else {
            continue;
        };
        let seg = &segs[k][at];
        let Some(t) = seg.tool.and_then(tool) else {
            continue;
        };
        let Some((lo, hi)) = dexel::sweep_box(seg, &t, 1.0) else {
            continue;
        };
        if let Some(g) = out.last_mut() {
            let (glo, ghi) = g.bounds;
            let ulo = [0, 1, 2].map(|c| glo[c].min(lo[c]));
            let uhi = [0, 1, 2].map(|c| ghi[c].max(hi[c]));
            if rays(ulo, uhi) <= RAPID_GROUP_RAYS {
                g.rapids.push((k, i, at));
                g.bounds = (ulo, uhi);
                continue;
            }
        }
        out.push(RapidGroup {
            rapids: vec![(k, i, at)],
            bounds: (lo, hi),
        });
    }
    out
}

/// A tool's solid for the 3D in-process stock (its flutes and shank: what may not pass
/// through the stock).
fn tool_solid(job: &Job, t: u32) -> Option<dexel::ToolSolid> {
    let c = tool_cutter(job, t)?;
    Some(dexel::ToolSolid::of_cutter(&c, 40.0))
}

/// (Mar's impeller; the overhang fixture's wall, 16 normal steps' worth) the bar as the
/// programs before left it in 3D: what an indexed roughing's angles see from above. The
/// radial map cannot hold what an angle before took from the side, under what stays above
/// it. None: a piece carried in (the radial map, as before).
fn indexed_dexel(job: &Job, prior: &[Vec<Move>]) -> Option<dexel::Dexel> {
    if job.carried.is_some() {
        return None;
    }
    let mut dx = dexel::Dexel::bar(job.stock.radius, job.stock.length, DEXEL_H);
    let tps: Vec<Toolpath> = prior.iter().map(|m| bar_toolpath(job, m)).collect();
    let segs: Vec<sim::Segment> = sim::segments(&tps)
        .into_iter()
        .filter(|s| !s.rapid)
        .collect();
    dexel::replay(&mut dx, &segs, &|t| tool_solid(job, t), 0.25, 0.0);
    Some(dx)
}

/// [`indexed_stock`] from the 3D in-process stock.
fn indexed_stock_dexel(
    job: &Job,
    dx: &mut dexel::Dexel,
    applied: &mut usize,
    before: &[Move],
    sb: &job::StockBox,
    cell: f64,
    index: f64,
) -> (sim3::Heightmap3, Vec<f64>) {
    let segs: Vec<sim::Segment> = sim::segments(&[bar_toolpath(job, before)])
        .into_iter()
        .filter(|s| s.move_index >= *applied && !s.rapid)
        .collect();
    step_span(Some((600, 800)));
    dexel::replay(dx, &segs, &|t| tool_solid(job, t), 0.25, 0.0);
    step_span(Some((800, 900)));
    *applied = before.len();
    let mut hm = sim3::Heightmap3::new(sb, cell);
    let mut bots = vec![hm.bottom; hm.nx * hm.ny];
    for j in 0..hm.ny {
        // (the stock seen from this angle: most of an angle's time, its rows told as they go)
        phase_step("stock seen", j, hm.ny);
        for i in 0..hm.nx {
            let (x, y) = hm.centre(i, j);
            let k = j * hm.nx + i;
            match dx.column(x, y, index, sb.min[2], sb.max[2], 0.5 * DEXEL_H) {
                Some((t, u)) => {
                    hm.z[k] = t.min(sb.max[2]);
                    bots[k] = u;
                }
                None => hm.z[k] = sb.min[2],
            }
        }
    }
    step_span(None);
    hm.top = hm.z.iter().copied().fold(sb.min[2], f64::max);
    (hm, bots)
}

/// `n` A angles equally apart, the first where the part is lowest under the upright tool
/// (between its blades): the part turned to each candidate as the indexed roughing turns
/// it, the tool dropped on it along X at Y0; the angle whose `n` turns, and the turns a
/// quarter of the way to the next either side, leave it deepest. (Mar: "the coarser
/// sampling") candidates every 6 degrees, then every 2 round the best of those. The turns'
/// depths are independent of each other: found in parallel natively, and across workers in
/// the browser (see [`gap_keys`], [`gap_fine_keys`], [`gap_depth`] and [`gap_pick`]).
fn gap_angles(mesh: &Mesh, c: Cutter, n: u32, x0: f64, x1: f64) -> Vec<f64> {
    let depths_of = |keys: &[i64]| -> Vec<f64> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            use rayon::prelude::*;
            keys.par_iter()
                .map(|&k| gap_depth(mesh, c, x0, x1, k))
                .collect()
        }
        #[cfg(target_arch = "wasm32")]
        keys.iter()
            .map(|&k| gap_depth(mesh, c, x0, x1, k))
            .collect()
    };
    let keys = gap_keys(n);
    let mut at: std::collections::HashMap<i64, f64> =
        keys.iter().copied().zip(depths_of(&keys)).collect();
    let fine = gap_fine_keys(n, |k| at[&k]);
    let fine: Vec<i64> = fine.into_iter().filter(|k| !at.contains_key(k)).collect();
    at.extend(fine.iter().copied().zip(depths_of(&fine)));
    gap_pick(n, |k| at[&k])
}

/// The candidates every `every` degrees across the first step of `n` angles, each with its
/// `n` turns and a quarter of a step either side.
fn gap_candidates(n: u32, every: f64) -> Vec<(f64, Vec<f64>)> {
    let step = 360.0 / n.max(1) as f64;
    let mut out = Vec::new();
    let mut a0 = 0.0;
    while n > 0 && a0 < step - 1e-9 {
        out.push((a0, gap_turns(n, a0)));
        a0 += every;
    }
    out
}

/// Candidate `a0`'s turns: its `n` angles, and a quarter of a step either side of each.
fn gap_turns(n: u32, a0: f64) -> Vec<f64> {
    let step = 360.0 / n as f64;
    (0..n)
        .flat_map(|k| [-0.25, 0.0, 0.25].map(|f| a0 + (k as f64 + f) * step))
        .collect()
}

/// The coarse candidates' best (the first of the deepest), and the fine ones round it: every 2
/// degrees within 4 of it (the first step's angles, wrapped).
fn gap_fine(n: u32, depth: &impl Fn(i64) -> f64) -> Vec<f64> {
    let step = 360.0 / n as f64;
    let mut best = (f64::INFINITY, 0.0);
    for (a0, turns) in gap_candidates(n, GAP_COARSE) {
        let s: f64 = turns.iter().map(|&a| depth(gap_key(a))).sum();
        if s < best.0 {
            best = (s, a0);
        }
    }
    [-4.0, -2.0, 2.0, 4.0]
        .iter()
        .map(|d| (best.1 + d).rem_euclid(step))
        .filter(|a| *a < step - 1e-9)
        .collect()
}

/// Degrees between the coarse candidates.
const GAP_COARSE: f64 = 6.0;

/// An angle as [`gap_angles`] keys its depths: tenths of a degree, 0 to 3599.
fn gap_key(a: f64) -> i64 {
    (a.rem_euclid(360.0) * 10.0).round() as i64
}

fn keys_of(angles: impl Iterator<Item = f64>) -> Vec<i64> {
    let mut seen = std::collections::HashSet::new();
    angles.map(gap_key).filter(|k| seen.insert(*k)).collect()
}

/// The turns (keys: tenths of a degree) whose depths the coarse search needs for `n` angles,
/// each once, in the order they are first wanted.
pub fn gap_keys(n: u32) -> Vec<i64> {
    keys_of(
        gap_candidates(n, GAP_COARSE)
            .into_iter()
            .flat_map(|(_, t)| t),
    )
}

/// The turns the fine search needs, given the coarse ones' depths (`depth` of a key).
pub fn gap_fine_keys(n: u32, depth: impl Fn(i64) -> f64) -> Vec<i64> {
    if n == 0 {
        return Vec::new();
    }
    keys_of(
        gap_fine(n, &depth)
            .into_iter()
            .flat_map(|a0| gap_turns(n, a0)),
    )
}

/// How deep the upright tool `c` drops on `mesh` turned to `key` (tenths of a degree): the sum
/// of its depths along X (`x0`..`x1`) at Y0.
pub fn gap_depth(mesh: &Mesh, c: Cutter, x0: f64, x1: f64, key: i64) -> f64 {
    let xs: Vec<f64> = (0..=16).map(|i| x0 + (x1 - x0) * i as f64 / 16.0).collect();
    // (only the triangles the tool can touch along its line: the strip it travels, as wide as
    // the tool; the depths are the same, the drop cutter far quicker to make)
    let (sn, cs) = (key as f64 / 10.0).to_radians().dsin_cos();
    let r = c.radius() + 1e-6;
    let strip = {
        mesh.triangles
            .iter()
            .filter_map(|t| {
                let q = t.map(|p| [p[0], cs * p[1] - sn * p[2], sn * p[1] + cs * p[2]]);
                let (xa, xb) = (
                    q[0][0].min(q[1][0]).min(q[2][0]),
                    q[0][0].max(q[1][0]).max(q[2][0]),
                );
                let (ya, yb) = (
                    q[0][1].min(q[1][1]).min(q[2][1]),
                    q[0][1].max(q[1][1]).max(q[2][1]),
                );
                (xb >= x0 - r && xa <= x1 + r && yb >= -r && ya <= r).then_some(q)
            })
            .collect()
    };
    let dc = strategy::three_axis::DropCutter3::for_few(strip, c);
    xs.iter()
        .map(|&x| dc.z_at(x, 0.0, -1e9).max(-1e3))
        .sum::<f64>()
}

/// The `n` angles from the turns' depths (`depth` of a key, see [`gap_keys`] and
/// [`gap_fine_keys`]): of the coarse candidates and the fine ones round their best, in order,
/// the first of the deepest.
pub fn gap_pick(n: u32, depth: impl Fn(i64) -> f64) -> Vec<f64> {
    if n == 0 {
        return Vec::new();
    }
    let step = 360.0 / n as f64;
    let mut cands: Vec<f64> = gap_candidates(n, GAP_COARSE)
        .into_iter()
        .map(|c| c.0)
        .collect();
    cands.extend(gap_fine(n, &depth));
    cands.sort_by(f64::total_cmp);
    cands.dedup();
    let mut best = (f64::INFINITY, 0.0);
    for a0 in cands {
        // (with the turns either side: in the middle of a gap, not at its edge)
        let s: f64 = gap_turns(n, a0).iter().map(|&a| depth(gap_key(a))).sum();
        if s < best.0 {
            best = (s, a0);
        }
    }
    (0..n).map(|k| best.1 + k as f64 * step).collect()
}

/// The X range the part spans (the bar's, without one): where indexed roughing's angles are
/// looked for, the same in planning and across the browser's workers.
fn part_x(job: &Job, mesh: Option<&Mesh>) -> (f64, f64) {
    let profile = job
        .part
        .profile
        .as_ref()
        .map(|p| RevolvedProfile::new(p, job.stock.radius));
    match (&profile, mesh.and_then(Mesh::bounds)) {
        (_, Some((lo, hi))) => (lo[0], hi[0]),
        (Some(p), None) => (p.x_min(), p.x_max()),
        _ => (-job.stock.length, 0.0),
    }
}

/// (The browser's workers) the depths [`gap_angles`] finds for indexed 3D roughing with tool
/// `tool` in `job` (its part `mesh`), at `keys`: the part as the setup places it, the X range
/// it spans.
pub fn indexed_gap_depths(
    job: &Job,
    mesh: Option<&Mesh>,
    tool: u32,
    keys: &[i64],
) -> Result<Vec<f64>, Error> {
    let t = job
        .tool(tool)
        .ok_or_else(|| Error::Invalid(format!("no tool T{tool}")))?;
    let c = cutter_for(tool, t.shape)?;
    let revolved;
    let m = match mesh {
        Some(m) => m,
        None => {
            let p = job.part.profile.as_ref().ok_or_else(|| {
                Error::Invalid("indexed roughing needs the part's mesh or profile".into())
            })?;
            revolved = Mesh::revolve(p, PROFILE_SEGMENTS);
            &revolved
        }
    };
    let (x0, x1) = part_x(job, mesh);
    Ok(keys.iter().map(|&k| gap_depth(m, c, x0, x1, k)).collect())
}

/// What the moves before leave of the stock, at `cell` mm cells (for a tool of `radius`;
/// `what` for the error).
fn cut_heightmap(
    job: &Job,
    prior: &[Vec<Move>],
    before: &[Move],
    sb: &job::StockBox,
    cell: f64,
    radius: f64,
    what: &str,
) -> Result<sim3::Heightmap3, String> {
    let cutter_of = |t: u32| tool_cutter(job, t);
    let mut segs: Vec<sim::Segment> = Vec::new();
    for (p, moves) in prior.iter().map(Vec::as_slice).chain([before]).enumerate() {
        segs.extend(sim3::segments_of3(moves, p as u16));
    }
    let work = sim3::work_estimate3(cell, sb.min[2], sb.max[2], &segs, &cutter_of, cell);
    let mut hm = sim3::Heightmap3::of_job(job, sb, cell);
    let disc = (radius / cell).ceil().powi(2) * 4.0;
    if !budget::spend((work + (hm.nx * hm.ny) as f64 * disc) as u64) {
        return Err(format!(
            "{what}: the operations before it are too much to simulate at {cell} mm cells"
        ));
    }
    for seg in &segs {
        let cut = seg.tool.and_then(cutter_of);
        sim3::apply_segment3(&mut hm, seg, cut.as_ref(), cell);
    }
    Ok(hm)
}

/// Operations planned before, kept between planning runs: an operation is planned again only
/// when something it depends on changed. Its key covers the operation, its tool, the job's
/// stock, clearance, spindle and part (the mesh's triangles, or the profile), the program's
/// frame, and where the tool was when it started (position, A, the tool loaded): anything
/// else gives the same moves, so a hit replays them (bit-identical to planning again).
#[derive(Debug, Default)]
pub struct PlanCache {
    map: std::collections::HashMap<u64, CachedOp>,
    /// Operations reused / planned in the last run (see [`PlanCache::take_counts`]).
    pub hits: usize,
    pub misses: usize,
    /// Each operation planned told to the cache hook ([`set_cache_hook`]) as it is kept, so a
    /// host can hand them to another engine ([`PlanCache::seed`]): a browser page whose
    /// planning worker is ended mid-plan (a plan superseded) seeds the new one with them.
    pub export: bool,
    /// The keys of the operations the runs since [`PlanCache::take_used`] reused or planned.
    used: Vec<u64>,
    /// (Mar: "I saved a regenerated impeller-15 and included toolpaths but when I reloaded it
    /// it started regenerating the toolpaths again") The operations the host has already been
    /// told (when exporting): one reused from the cache that it has not is told as well. The
    /// page forgets what it was told when a project is opened (the next one's are not the
    /// old one's) while its planning worker keeps its cache: the project opened again, every
    /// operation was reused, none told, and the project was saved with no toolpaths.
    /// None: all of them, as before.
    pub known: Option<std::collections::HashSet<u64>>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct CachedOp {
    /// The operation's moves (from its marker on), with its marker's number to renumber.
    moves: Vec<Move>,
    /// The builder after it.
    exit: (Option<f64>, Option<f64>, f64, Option<[f64; 3]>),
    /// What it warned about.
    warnings: Vec<String>,
    /// Refused as too fine to plan ([`too_fine`]): the same inputs are refused again at once
    /// (the budget counts work, not time, so the outcome is the same).
    refused: Option<String>,
    /// Whether it was kept: one that cut nothing is taken back out, its tool change with it, and
    /// the tool before it is still in the spindle. (full-30, stress: knob_finish with every type
    /// added, a rotary turning with T1 that cut nothing replayed from the cache as if T1 were in,
    /// and the parting after it with T1 was written with no tool change)
    #[serde(default = "kept_default")]
    kept: bool,
    /// (survey item 49) Its corner reliefs ([`Builder::reliefs`]).
    reliefs: Vec<[f64; 5]>,
}

fn kept_default() -> bool {
    true
}

impl PlanCache {
    /// Most operations kept (the oldest go first: the whole cache is dropped past it).
    pub const MAX_OPS: usize = 4096;

    pub fn new() -> PlanCache {
        PlanCache::default()
    }

    /// (reused, planned) since the last call, and the counts reset.
    pub fn take_counts(&mut self) -> (usize, usize) {
        let c = (self.hits, self.misses);
        self.hits = 0;
        self.misses = 0;
        c
    }

    pub fn len(&self) -> usize {
        self.map.len()
    }

    /// The keys (hex) of the operations reused or planned since the last call, in order, each
    /// once: what a host keeps of what [`PlanCache::export`] told it.
    pub fn take_used(&mut self) -> Vec<String> {
        let mut seen = std::collections::HashSet::new();
        std::mem::take(&mut self.used)
            .into_iter()
            .filter(|k| seen.insert(*k))
            .map(|k| format!("{k:016x}"))
            .collect()
    }

    /// Operations planned by another engine (the JSON texts the cache hook was told, as
    /// `[[key, op], ...]`) kept as if planned here. Returns how many.
    pub fn seed(&mut self, json: &str) -> Result<usize, String> {
        let got: Vec<(String, CachedOp)> =
            serde_json::from_str(json).map_err(|e| format!("plan cache: {e}"))?;
        let n = got.len();
        for (k, op) in got {
            let key =
                u64::from_str_radix(&k, 16).map_err(|e| format!("plan cache key {k}: {e}"))?;
            if self.map.len() >= PlanCache::MAX_OPS {
                self.map.clear();
            }
            self.map.insert(key, op);
        }
        Ok(n)
    }

    /// Operation `op` kept under `key` (told to the cache hook when exporting).
    fn keep(&mut self, key: u64, op: CachedOp) {
        if self.map.len() >= PlanCache::MAX_OPS {
            self.map.clear();
        }
        if self.export {
            tell_cached(key, &op);
            if let Some(k) = &mut self.known {
                k.insert(key);
            }
        }
        self.used.push(key);
        self.map.insert(key, op);
    }

    /// Operation `key` reused: told to the cache hook when exporting and the host has not been
    /// told it (see [`PlanCache::known`]).
    fn reused(&mut self, key: u64) {
        self.used.push(key);
        if !self.export {
            return;
        }
        if let (Some(k), Some(op)) = (&mut self.known, self.map.get(&key)) {
            if k.insert(key) {
                tell_cached(key, op);
            }
        }
    }

    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }
}

/// An operation kept under `key`, told to the cache hook ([`set_cache_hook`]).
fn tell_cached(key: u64, op: &CachedOp) {
    if let Some(f) = CACHED.get() {
        if let Ok(text) = serde_json::to_string(op) {
            f(&format!("{key:016x}"), &text);
        }
    }
}

pub(crate) fn hash_of<T: std::hash::Hash + ?Sized>(v: &T) -> u64 {
    use std::hash::Hasher;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    v.hash(&mut h);
    h.finish()
}

/// What a job's operations share: everything they may depend on but themselves.
pub(crate) fn job_key(job: &Job, mesh: Option<&Mesh>) -> u64 {
    let mut bits: Vec<u64> = Vec::new();
    if let Some(m) = mesh {
        bits.reserve(m.triangles.len() * 9);
        for t in &m.triangles {
            for p in t {
                bits.extend(p.iter().map(|c| c.to_bits()));
            }
        }
        bits.extend(m.faces.iter().map(|&f| f as u64));
    }
    let rest = serde_json::to_string(&(
        &job.stock,
        &job.stock_box,
        job.clearance,
        job.spindle_rpm,
        &job.part.profile,
        &job.part.mesh,
        // (K8: the setup's tabs, which its cut-outs leave)
        &job.tabs,
        // (the machine: its rates and limits shape what is planned, as the adaptive finish's
        // links, timed at the A axis's rapid rate)
        &job.machine,
    ))
    .unwrap_or_default();
    // (the stock carried from the setup before)
    let carried = job.carried.as_ref().map(|c| c.key());
    hash_of(&(bits, rest, carried, env!("CARGO_PKG_VERSION")))
}

impl Ctx<'_> {
    /// Finishing surface: the loaded mesh, else the revolved profile.
    fn surface(&mut self, program: &str) -> Result<&Mesh, Error> {
        if let Some(m) = self.mesh {
            return Ok(m);
        }
        if self.job.part.mesh.is_some() {
            return Err(Error::Invalid(format!(
                "program {program}: part.mesh is set but the mesh was not loaded (see load_mesh)"
            )));
        }
        let profile = self.job.part.profile.as_ref().ok_or_else(|| {
            Error::Invalid(format!(
                "program {program}: mesh operations need part.mesh or part.profile"
            ))
        })?;
        Ok(self
            .revolved
            .get_or_insert_with(|| Mesh::revolve(profile, PROFILE_SEGMENTS)))
    }
}

/// [`face_subset`] turned to `index`, for passes that keep to where the tool rests on it. A picked
/// feature that is only part of a face (a pocket whose rim is rounded over into the top) has its
/// edge a hair lower ([`RIM_LOWER`]): a flat tool out on the top, its corner on the pocket's edge at
/// the top's height, rests on the top.
fn faces_up(mesh: &Mesh, ids: &[String], index: f64) -> Result<Mesh, String> {
    let sub = face_subset(mesh, ids)?;
    let mut sub = if index != 0.0 {
        sub.rotated_x(index)
    } else {
        sub
    };
    if ids.iter().any(|id| id.starts_with(surface::PICKED)) {
        let key = |p: &mesh::Vec3| p.map(|c| (c * 1e4).round() as i64);
        let mut edges: std::collections::HashMap<([i64; 3], [i64; 3]), usize> =
            std::collections::HashMap::new();
        for t in &sub.triangles {
            for e in 0..3 {
                let (a, b) = (key(&t[e]), key(&t[(e + 1) % 3]));
                *edges
                    .entry(if a < b { (a, b) } else { (b, a) })
                    .or_default() += 1;
            }
        }
        let rim: std::collections::HashSet<[i64; 3]> = edges
            .into_iter()
            .filter(|(_, n)| *n == 1)
            .flat_map(|((a, b), _)| [a, b])
            .collect();
        for p in sub.triangles.iter_mut().flatten() {
            if rim.contains(&key(p)) {
                p[2] -= RIM_LOWER;
            }
        }
    }
    Ok(sub)
}

/// More than the hair by which the tool is held to rest on faces (1e-6).
const RIM_LOWER: f64 = 1.1e-6;

/// The triangles of `mesh` in its face regions `ids` ([`geometry::face_regions`] at 30°,
/// the same regions a face selection names).
pub fn face_subset(mesh: &Mesh, ids: &[String]) -> Result<Mesh, String> {
    let on = face_mask(mesh, ids)?;
    Ok(triangles_where(mesh, &on))
}

/// Which triangles of `mesh` are in its face regions `ids` (see [`face_subset`]).
pub(crate) fn face_mask(mesh: &Mesh, ids: &[String]) -> Result<Vec<bool>, String> {
    face_mask_with(mesh, ids, None)
}

/// [`face_mask`] with the mesh's face regions at 30 degrees given (computed when None).
pub(crate) fn face_mask_with(
    mesh: &Mesh,
    ids: &[String],
    regions: Option<&(Vec<geometry::FaceRegion>, Vec<usize>)>,
) -> Result<Vec<bool>, String> {
    // painted triangles, and whole faces
    let mut on = vec![false; mesh.triangles.len()];
    let mut named: Vec<&String> = Vec::new();
    for id in ids {
        match surface::painted(id, mesh.triangles.len()) {
            Some(tris) => {
                for k in tris? {
                    on[k] = true;
                }
            }
            None => named.push(id),
        }
    }
    if !named.is_empty() {
        let own;
        let (regions, label) = match regions {
            Some(r) => r,
            None => {
                own = geometry::face_regions(mesh, 30.0);
                &own
            }
        };
        let want: Vec<usize> = named
            .iter()
            .map(|id| {
                regions
                    .iter()
                    .position(|r| &r.id == *id)
                    .ok_or(format!("the part has no face {id:?}"))
            })
            .collect::<Result<_, _>>()?;
        for (k, l) in label.iter().enumerate() {
            on[k] |= want.contains(l);
        }
    }
    Ok(on)
}

/// The triangles of `mesh` `on` is true for (with their B-rep faces, for a STEP import).
fn triangles_where(mesh: &Mesh, on: &[bool]) -> Mesh {
    let keep: Vec<usize> = (0..mesh.triangles.len()).filter(|&i| on[i]).collect();
    Mesh {
        triangles: keep.iter().map(|&i| mesh.triangles[i]).collect(),
        faces: if mesh.faces.len() == mesh.triangles.len() {
            keep.iter().map(|&i| mesh.faces[i]).collect()
        } else {
            Vec::new()
        },
    }
}

/// [`face_subset`], and the rest of the part beside it (its triangles within `reach` of the
/// picked ones' bounds). (Mar: "it should really just machine the picked surface") A tool that
/// rests on the picked faces' edge rests on the face beside them too, which shares it: rolling
/// over the edge it touches nothing of the picks but their edge, and the passes went on round it
/// and down the wall below (a blade's tip picked: down both sides of the blade). Where the tool
/// rests on the picks, the drop on what is beside them must be lower: see
/// [`strategy::rotary_finish::on_faces_only`].
pub fn faces_and_beside(mesh: &Mesh, ids: &[String], reach: f64) -> Result<(Mesh, Mesh), String> {
    let on = face_mask(mesh, ids)?;
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for t in mesh
        .triangles
        .iter()
        .zip(&on)
        .filter(|(_, &o)| o)
        .map(|(t, _)| t)
    {
        for p in t {
            for i in 0..3 {
                lo[i] = lo[i].min(p[i]);
                hi[i] = hi[i].max(p[i]);
            }
        }
    }
    let beside: Vec<bool> = mesh
        .triangles
        .iter()
        .zip(&on)
        .map(|(t, &o)| {
            !o && (0..3).all(|i| {
                t.iter().map(|p| p[i]).fold(f64::INFINITY, f64::min) <= hi[i] + reach
                    && t.iter().map(|p| p[i]).fold(f64::NEG_INFINITY, f64::max) >= lo[i] - reach
            })
        })
        .collect();
    Ok((triangles_where(mesh, &on), triangles_where(mesh, &beside)))
}

/// A 4th-axis operation's X range over the part and the bar: refused when it is over neither
/// (nothing under the tool: it would go down to the axis), and what is past the part's end
/// with bar beyond it left out (the tool down the end face into the bar), when no `min_radius`
/// stops it there. `part`: the part's X extent; `bar`: the bar's length; `reach`: the tool's
/// radius. Returns the operation to plan and what to warn of.
fn x_on_part(
    op: &Operation,
    name: &str,
    part: Option<[f64; 2]>,
    bar: f64,
    reach: f64,
) -> Result<(Operation, Option<String>), Error> {
    // (its range, whether it follows the part, and what stops it: a least radius)
    let mut out = op.clone();
    let (range, follows, stop) = match &mut out {
        Operation::RotaryParallel(o) => (&mut o.x_range, true, Some(o.min_radius)),
        Operation::RotaryFlowline(o) => (&mut o.x_range, true, Some(o.min_radius)),
        Operation::RotaryWall(o) => (&mut o.x_range, true, Some(o.min_radius)),
        Operation::RotaryAdaptiveFinish(o) => (&mut o.x_range, true, Some(o.min_radius)),
        Operation::RotaryRough(o) => (&mut o.x_range, true, None),
        Operation::RotaryPocket(o) => (&mut o.x_range, false, None),
        Operation::Rough3d(o) => (&mut o.x_range, false, None),
        _ => return Ok((out, None)),
    };
    let (lo, hi) = (range[0].min(range[1]), range[0].max(range[1]));
    let n = |v: f64| format!("{}", (v * 100.0).round() / 100.0 + 0.0);
    if hi < -bar - reach || lo > reach {
        // (what is off the part too said with where the part is)
        let at = match part {
            Some([a, b]) => format!("the part, at {} to {}", n(a), n(b)),
            None => format!("the bar, at {} to 0", n(-bar)),
        };
        return Err(Error::Invalid(format!(
            "{name}: its X range {} to {} is off {at}",
            n(lo),
            n(hi)
        )));
    }
    let Some([a, b]) = part.filter(|_| follows) else {
        return Ok((out, None));
    };
    if hi < a - reach || lo > b + reach {
        return Err(Error::Invalid(format!(
            "{name}: its X range {} to {} is off the part, at {} to {}",
            n(lo),
            n(hi),
            n(a),
            n(b)
        )));
    }
    if stop.is_none_or(|r| r > 0.0) {
        return Ok((out, None));
    }
    // (a little past it finishes the end's edge, the ball still on it; further on it has nothing
    // under it)
    let (eps, past) = (1e-3, reach / 2.0);
    let from = if a > -bar + eps {
        (a - past).max(lo)
    } else {
        lo
    };
    let to = if b < -eps { (b + past).min(hi) } else { hi };
    if (from <= lo + eps && to >= hi - eps) || from > to {
        return Ok((out, None));
    }
    let end = |v: f64| v.clamp(from, to);
    *range = [end(range[0]), end(range[1])];
    let why = format!(
        "{name}: its X range {} to {} cut to {} to {}: past the part's end there is bar, and nothing but a minimum radius to keep the tool from the axis",
        n(lo),
        n(hi),
        n(from),
        n(to)
    );
    Ok((out, Some(why)))
}

/// (survey item 41) The cutter of the job's tool `t`, as planned and simulated: a flat tool with
/// a corner radius is a bull nose ([`cutter_for`] of its shape otherwise).
pub fn tool_cutter(job: &Job, t: u32) -> Option<Cutter> {
    let d = job.tool(t)?;
    let c = cutter_for(t, d.shape).ok()?;
    Some(match (c, d.corner_radius) {
        (Cutter::Flat { radius }, Some(cr)) if cr > 0.0 => Cutter::Bull {
            radius,
            corner: cr.min(radius),
        },
        (c, _) => c,
    })
}

pub fn cutter_for(number: u32, shape: ToolShape) -> Result<Cutter, Error> {
    Ok(match shape {
        ToolShape::Flat { diameter } => Cutter::Flat {
            radius: diameter / 2.0,
        },
        ToolShape::Ball { diameter } => Cutter::Ball {
            radius: diameter / 2.0,
        },
        ToolShape::Vbit {
            angle,
            diameter: Some(d),
        } => Cutter::Cone {
            radius: d / 2.0,
            half_angle: (angle / 2.0).to_radians(),
        },
        ToolShape::Vbit { diameter: None, .. } => {
            return Err(Error::Invalid(format!(
                "T{number}: rotary_parallel with a V-bit needs the tool's diameter"
            )))
        }
        ToolShape::TaperedBall {
            tip_diameter,
            taper_angle,
            diameter,
        } => {
            if !(tip_diameter > 0.0 && (0.0..90.0).contains(&taper_angle))
                || diameter < tip_diameter
            {
                return Err(Error::Invalid(format!(
                    "T{number}: a tapered ball needs tip_diameter > 0, 0 <= taper_angle < 90 deg                      (each side from the axis) and diameter >= tip_diameter"
                )));
            }
            if taper_angle < 1e-6 {
                // straight sides: a ball end mill of the tip's size
                return Ok(Cutter::Ball {
                    radius: tip_diameter / 2.0,
                });
            }
            Cutter::TaperedBall {
                tip_radius: tip_diameter / 2.0,
                half_angle: taper_angle.to_radians(),
                radius: diameter / 2.0,
            }
        }
    })
}

fn is_three_axis(op: &Operation) -> bool {
    matches!(
        op,
        Operation::Face(_)
            | Operation::Pocket(_)
            | Operation::Drill(_)
            | Operation::Bore(_)
            | Operation::Contour(_)
            | Operation::Outline(_)
            | Operation::Trace(_)
            | Operation::Raster3d(_)
            | Operation::Rough3d(_)
            | Operation::Waterline(_)
            | Operation::AdaptiveFinish(_)
            | Operation::Chamfer(_)
            | Operation::ThreadMill(_)
    )
}

/// Turn machine-frame 3-axis moves made with the rotary at `a_deg` into general moves in
/// the part frame (`Move::Pose`); `start` is the machine position before them. Rapids that do
/// not move are dropped.
fn general_moves(moves: Vec<Move>, start: [f64; 3], a_deg: f64) -> Vec<Move> {
    let axis = kinematics::to_part([0.0, 0.0, 1.0], a_deg);
    let mut p = start;
    let mut out = Vec::with_capacity(moves.len());
    for m in moves {
        let feed = match m {
            Move::Rapid3 { x, y, z } => {
                let q = [x.unwrap_or(p[0]), y.unwrap_or(p[1]), z.unwrap_or(p[2])];
                if q == p {
                    continue;
                }
                p = q;
                None
            }
            Move::Line3 { x, y, z, feed, .. } => {
                p = [x, y, z];
                Some(feed)
            }
            other => {
                out.push(other);
                continue;
            }
        };
        out.push(Move::Pose {
            tip: kinematics::to_part(p, a_deg),
            axis,
            feed,
        });
    }
    out
}

/// The deepest cut into the part of 3-axis moves (more than 0.05 mm): where (x, y), the tip's
/// Z there and the part's (the lowest tip Z that does not cut it), or None.
fn gouge_of(moves: &[Move], mesh: &Mesh, c: Cutter) -> Option<(f64, f64, f64, f64)> {
    // (a tool running along a wall touches it: checked a hair thinner, only what cuts into it)
    let c = c.grown(-0.05).unwrap_or(c);
    let dc = index_cache::dc3(mesh, None, c);
    let mut worst: Option<(f64, f64, f64, f64)> = None;
    let mut prev: Option<[f64; 3]> = None;
    for m in moves {
        let (p, feed) = match m {
            Move::Line3 { x, y, z, .. } => ([*x, *y, *z], true),
            Move::Rapid3 { x, y, z, .. } => (
                [
                    x.unwrap_or(prev.map_or(0.0, |p| p[0])),
                    y.unwrap_or(prev.map_or(0.0, |p| p[1])),
                    z.unwrap_or(prev.map_or(0.0, |p| p[2])),
                ],
                false,
            ),
            _ => continue,
        };
        if feed {
            if let Some(q) = prev {
                // (along the move, every half millimetre)
                let n = ((p[0] - q[0]).hypot(p[1] - q[1]) / 0.5).ceil().max(1.0) as usize;
                for k in 1..=n {
                    let t = k as f64 / n as f64;
                    let (x, y, z) = (
                        q[0] + (p[0] - q[0]) * t,
                        q[1] + (p[1] - q[1]) * t,
                        q[2] + (p[2] - q[2]) * t,
                    );
                    let top = dc.z_at(x, y, -1e9);
                    if top - z > 0.05 && worst.is_none_or(|w| top - z > w.3 - w.2) {
                        worst = Some((x, y, z, top));
                    }
                }
            }
        }
        prev = Some(p);
    }
    worst
}

/// Operations that work on either setup: flat on a vise, wrapped on a rotary setup.
/// The 4th axis's operations whose moves may be poses (the tool's tip and axis, see
/// [`Move::Pose`]): a plunge among them carries no plunge feed of its own.
fn writes_poses(op: &Operation) -> bool {
    matches!(
        op,
        Operation::RotaryWall(_)
            | Operation::RotaryFlowline(_)
            | Operation::RotaryAdaptiveFinish(_)
    )
}

pub fn is_surface_op(op: &Operation) -> bool {
    matches!(
        op,
        Operation::Engrave(_)
            | Operation::Vcarve(_)
            | Operation::Custom(_)
            | Operation::ImportNc(_)
    )
}

/// Keep refusal `e` of the operation with cache key `key`: the same inputs are refused again
/// without planning them. Returns `e`.
fn refuse(cache: Option<&mut PlanCache>, key: Option<u64>, e: Error) -> Error {
    if let (Some(cache), Some(key)) = (cache, key) {
        cache.keep(
            key,
            CachedOp {
                moves: Vec::new(),
                exit: (None, None, 0.0, None),
                warnings: Vec::new(),
                refused: Some(e.to_string()),
                kept: false,
                reliefs: Vec::new(),
            },
        );
    }
    e
}

/// The error for an operation past its planning budget ([`budget`]).
fn too_fine(program: &str, op: &Operation) -> Error {
    Error::Invalid(format!(
        "program {program}: {} is set too fine to plan: it needs more than {} million moves or {} billion surface checks (minutes, and more memory than the app has). Raise its stepover (or scallop), sample spacing, step-down or helix pitch, or narrow its range",
        op_name(op),
        budget::MOVE_LIMIT / 1_000_000,
        op_limit(op) as f64 / 1e9
    ))
}

/// The query work operation `op` may use ([`budget`]): an adaptive finish's slider reaches finer
/// than the others' settings, at its best end on a fine part ([`budget::FINISH_LIMIT`]). So does a
/// rotary flowline over the blades' sides facing the walls (Mar, 2026-12-10: refused on his
/// impeller at normal finish settings; it took 549 million there at a 0.4 finish, 95 s natively,
/// against 282 million without facing the walls). So does rotary wall finishing with the tool off
/// the axis (a Y offset, or facing the walls): on the full-size test impeller a picked blade side
/// leaning over its floor is reached that way only, and at a 0.3 mm step it was refused.
pub fn op_limit(op: &Operation) -> u64 {
    match op {
        Operation::AdaptiveFinish(_) | Operation::RotaryAdaptiveFinish(_) => budget::FINISH_LIMIT,
        Operation::RotaryFlowline(f) if faces_walls(f) => budget::FINISH_LIMIT,
        Operation::RotaryWall(w) if w.y_offset != 0.0 || w.follow_walls => budget::FINISH_LIMIT,
        _ => budget::OP_LIMIT,
    }
}

/// Whether a rotary flowline turns the tool to face the walls (over the blades' sides).
fn faces_walls(f: &job::RotaryFlowline) -> bool {
    f.sides != job::FlowSides::OverAxis && f.follow_walls
}

/// A program's moves as it is planned, told to the moves hook ([`set_moves_hook`]).
pub struct MovesSoFar<'a> {
    /// The program's name.
    pub program: &'a str,
    /// Its moves so far (from its first; the ones told before come first, unchanged unless
    /// fewer than before: then a new plan of it).
    pub moves: &'a [Move],
    /// 3-axis (XYZ) rather than X, radius and A.
    pub three: bool,
    /// An operation just planned: its number (None: told part way through one).
    pub done: Option<u32>,
    /// False for moves only followed, not passed on (moves replayed from the plan cache are
    /// passed on: a replan draws every operation again).
    pub send: bool,
}

/// How many moves an operation plans between two tellings of the moves hook (the hook
/// decides by time whether to pass them on).
pub const MOVES_TOLD_EVERY: u32 = 512;

static MOVES: std::sync::OnceLock<fn(&MovesSoFar)> = std::sync::OnceLock::new();

/// (Mar: "draw the toolpaths as they are being generated") told each program's moves as they
/// are planned: every [`MOVES_TOLD_EVERY`] moves and as each operation is done (the
/// browser's worker sends the new ones to the page, at most every 100 ms). Set once; nothing
/// is told without it, and planning is the same with it.
pub fn set_moves_hook(f: fn(&MovesSoFar)) {
    let _ = MOVES.set(f);
}

/// Whether a moves hook is set.
pub fn moves_hook_set() -> bool {
    MOVES.get().is_some()
}

pub(crate) fn moves_told(m: &MovesSoFar) {
    if let Some(f) = MOVES.get() {
        f(m);
    }
}

static CACHED: std::sync::OnceLock<fn(&str, &str)> = std::sync::OnceLock::new();

/// Told each operation a [`PlanCache`] with `export` on keeps, as it is kept: its key and the
/// operation (JSON), what [`PlanCache::seed`] takes. Set once.
pub fn set_cache_hook(f: fn(&str, &str)) {
    let _ = CACHED.set(f);
}

static PHASE: std::sync::OnceLock<fn(&str)> = std::sync::OnceLock::new();

/// Where the work is, told as it goes (which operation is planned, the checks): for
/// diagnostics, e.g. the browser's worker passes it to the page while a long call runs. Set
/// once; nothing is told without it.
pub fn set_phase_hook(f: fn(&str)) {
    let _ = PHASE.set(f);
}

/// Tell the phase hook (if any) what is done now.
pub fn phase(what: &str) {
    if let Some(f) = PHASE.get() {
        f(what);
    }
}

thread_local! {
    /// Where the plan being made is, as last told: its operation (`[op i/n]`) and, in indexed
    /// roughing, its angle (`[angle k/m]`); a step within it is told after it ([`phase_step`]).
    /// Empty between plans.
    static PLAN_PHASE: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
    /// The share of the operation (or angle) the step under way stands for, per mille from
    /// and to ([`step_span`]); None: no step told.
    static STEP_SPAN: std::cell::Cell<Option<(usize, usize)>> = const { std::cell::Cell::new(None) };
    /// The twentieth of the step under way last told.
    static STEP_TOLD: std::cell::Cell<usize> = const { std::cell::Cell::new(usize::MAX) };
}

/// Tell the phase hook where the plan is (an operation; an angle of one), and keep it for the
/// steps within it ([`phase_step`]), none under way; an empty `what` (the plan over) tells
/// nothing.
pub(crate) fn plan_phase(what: String) {
    if !what.is_empty() {
        phase(&what);
    }
    PLAN_PHASE.with(|p| *p.borrow_mut() = what);
    step_span(None);
}

/// Where the plan being made is, as last told ([`plan_phase`]; empty between plans).
pub(crate) fn plan_phase_now() -> String {
    PLAN_PHASE.with(|p| p.borrow().clone())
}

/// The long step that begins stands for per mille `from` to `to` of the operation (or angle)
/// being planned ([`phase_step`] tells how far into it the work is); None: no step.
pub(crate) fn step_span(span: Option<(usize, usize)>) {
    STEP_SPAN.with(|s| s.set(span));
    STEP_TOLD.with(|t| t.set(usize::MAX));
}

/// (Mar: "a real progress wheel"; the small impeller's view sat still 4 s at each indexed
/// angle while its part was binned and its stock seen from there, and 5 s while the flowline
/// sampled its channels) `k` of the `n` units of the step under way ([`step_span`]) done:
/// told after where the plan is as `[what p/1000]`, `p` how far into the operation (or angle)
/// that is, at each twentieth of the step (the page's wheel fills on through it). Nothing
/// without a phase hook, outside a plan or a step.
pub(crate) fn phase_step(what: &str, k: usize, n: usize) {
    if PHASE.get().is_none() || n == 0 || k > n {
        return;
    }
    let Some((from, to)) = STEP_SPAN.with(|s| s.get()) else {
        return;
    };
    let twentieth = k * 20 / n;
    if STEP_TOLD.with(|t| t.replace(twentieth)) == twentieth {
        return;
    }
    PLAN_PHASE.with(|p| {
        let p = p.borrow();
        if !p.is_empty() {
            let at = from + (to.saturating_sub(from)) * k / n;
            phase(&format!("{p} [{what} {at}/1000]"));
        }
    });
}

/// Ends the plan's phase ([`plan_phase`]) when dropped: no step told after it.
struct PlanPhaseEnd;

impl Drop for PlanPhaseEnd {
    fn drop(&mut self) {
        plan_phase(String::new());
    }
}

/// How much of a long job is done: (units in all, done, the last per mille told).
static WORK: std::sync::Mutex<(usize, usize, usize)> = std::sync::Mutex::new((0, 0, usize::MAX));

/// A long job of `total` units (moves simulated, rows meshed) begins: [`work`] counts them
/// and the phase hook is told `[work d/1000]` as each per mille passes (the page's progress
/// from work done, not a time estimate). Only the outermost job counts (its parts, begun
/// inside it, are already in its total): true when this one is it, to pass to [`work_end`].
pub fn work_begin(total: usize) -> bool {
    let mut w = WORK.lock().unwrap_or_else(|e| e.into_inner());
    if w.0 != 0 || total == 0 {
        return false;
    }
    *w = (total, 0, usize::MAX);
    drop(w);
    work(0);
    true
}

/// `n` more units of the job begun done (nothing without one).
pub fn work(n: usize) {
    let mut w = WORK.lock().unwrap_or_else(|e| e.into_inner());
    if w.0 == 0 {
        return;
    }
    w.1 = (w.1 + n).min(w.0);
    let pm = w.1 * 1000 / w.0;
    if pm != w.2 {
        w.2 = pm;
        drop(w);
        phase(&format!("[work {pm}/1000]"));
    }
}

/// The job [`work_begin`] began (when it said true) over.
pub fn work_end(began: bool) {
    if began {
        *WORK.lock().unwrap_or_else(|e| e.into_inner()) = (0, 0, usize::MAX);
    }
}

/// How far past the part's ends an indexed operation's box takes in the bar (mm): more than
/// a tool's radius beside the part.
const INDEXED_REACH: f64 = 5.0;

/// What the planning of one operation of a program reads (review item C7: `plan_program`'s parts
/// as functions of their own).
#[derive(Clone, Copy)]
struct OpCx<'a> {
    job: &'a Job,
    /// The operation as it is planned: with the finish slider's values, its X range on the part.
    op: &'a Operation,
    tool: &'a job::Tool,
    /// The tool's number (an imported .nc: its first tool).
    number: u32,
    /// A vise setup.
    three: bool,
    /// The block the 3-axis strategies work in (see `plan_program`).
    stock_box: Option<job::StockBox>,
    safe_r: f64,
    /// The operation's number in the plan.
    op_id: u32,
    /// A pocket under the bar's surface: what stands above its rim.
    over_rim: bool,
    /// A pocket or a bore on a vise with its top below the block's ([`under_block`]).
    in_block: bool,
    /// In-process stock: a 2D operation that starts at the material the cuts before left.
    aware: bool,
    /// In-process stock: the first operation whose cuts it planned around.
    on_stock_from: Option<u32>,
    prog: &'a Program,
    /// The cutter of the operations that drop one on the part.
    cutter: Option<Cutter>,
    /// The operation's name as the job has it, for [`wrong_shape`].
    shape_op: &'static str,
    /// A bar on the 4th axis: the stock along all its length.
    bar_x: Option<[f64; 2]>,
    /// Where the operation is, for the progress: operation `op_at` of `op_total`.
    op_at: u32,
    op_total: usize,
    /// The operation as the warnings name it (`op 3 contour`).
    op_label: &'a str,
}

fn plan_program(ctx: &mut Ctx, prog: &Program, next_op: &mut u32) -> Result<Toolpath, Error> {
    // (where the plan is, for the steps within it: forgotten when it is over, however it ends)
    let _plan_phase = PlanPhaseEnd;
    let job = ctx.job;
    // (a probe feature is cut as the bore or pocket it stands for; a project's jobs have them
    // lowered already, a job written by hand not)
    let lowered = lower_probes(prog)?;
    let prog = lowered.as_ref().unwrap_or(prog);
    // where the programs' zero is (the G-code is written from there; nothing planned changes)
    let zero = work_zero::resolve(job, ctx.mesh).map_err(Error::Invalid)?;
    // a vise setup (box stock) runs only 3-axis operations; a rotary setup runs both, the
    // 3-axis ones indexed to a fixed A (3+1)
    let three = job.stock_box.is_some();
    check_setup(prog, three)?;
    // the block the 3-axis strategies work in: the vise stock, or around the bar (its
    // radius in Y and Z over the part's X range) for indexed operations
    let stock_box = job.stock_box.or_else(|| indexed_stock_box(ctx, prog));
    // (a bar on the 4th axis: the stock along all its length, past the part's ends)
    let bar_x = job.stock_box.is_none().then(|| [-job.stock.length, 0.0]);
    // safe radius above the rotary axis, or safe Z above the block
    let safe_r = match (three, stock_box) {
        (true, Some(b)) => b.max[2] + job.clearance,
        _ => job.safe_r(),
    };
    let rapid_safe = |b: &mut Builder| {
        if three {
            b.rapid3(None, None, Some(safe_r));
        } else {
            b.rapid_r(safe_r);
        }
    };
    let mut b = Builder::new();
    if moves_hook_set() {
        b.stream = Some((prog.name.clone(), three));
    }
    if prog.reset_a {
        b.reset_a();
    }
    let mut current: Option<u32> = None;
    let mut first_tool = None;
    // (each operation's warnings: its number, the first and past the last of them, so that an NC
    // export of some of the operations says only theirs)
    let mut warn_ops: Vec<(u32, usize, usize)> = Vec::new();
    // (the first operation of this program: what an in-process operation's stock came from,
    // with the programs before when it saw them too)
    let prog_first = *next_op;
    for op in &prog.operations {
        let (op_id, op_warn_start) = (*next_op, b.warnings.len());
        // the work it may take (see budget): counted until the end of this iteration
        // (Mar: "a real progress wheel") with where it is: operation i of n
        let op_at = *next_op + 1;
        let op_total: usize = job.programs.iter().map(|p| p.operations.len()).sum();
        plan_phase(format!(
            "planning {} ({}) [op {op_at}/{op_total}]",
            op_name(op),
            prog.name
        ));
        let _budget = budget::Guard::start(op_limit(op));
        b.ramp_tan = op
            .ramp_angle()
            .map_or(0.0, |deg| deg.clamp(0.0, 89.0).to_radians().dtan());
        let op_label = format!("op {op_at} {}", op_name(op));
        let number = match op {
            // (an imported .nc starts with its own first tool, when the project has it)
            Operation::ImportNc(o) => {
                let known: Vec<u32> = job.tools.iter().map(|t| t.number).collect();
                strategy::custom::start_tool(o, three, &known).unwrap_or(o.tool)
            }
            _ => op.tool(),
        };
        let tool = job.tool(number).ok_or_else(|| Error::UnknownTool {
            program: prog.name.clone(),
            tool: number,
        })?;
        let shape_op = op_name(op);
        let wrong = |needs| wrong_shape(prog, number, shape_op, needs);
        // (a drill only drills, a thread mill only mills threads; a custom toolpath uses
        // either as it likes)
        if let Some(only) = tool.only.as_deref() {
            if ops::not_for(tool, op_name(op)) {
                return Err(wrong(match only {
                    "drill" => "milling (not a drill)",
                    "thread_mill" => "milling (not a thread mill)",
                    _ => "different",
                }));
            }
        }
        // the finish slider's spacing and feed
        let by_finish = match finish_profile::driven(op, tool, job.spindle_rpm as f64) {
            Some(Ok(o)) => Some(o),
            Some(Err(why)) => {
                b.warnings.push(format!("{op_label}: {why}"));
                None
            }
            None => None,
        };
        let op = by_finish.as_ref().unwrap_or(op);
        // validate before emitting anything
        let cutter = shape_cutter(ctx.profile.is_some(), prog, op, tool, number, shape_op)?;
        // (Mar's impeller) an X range off the part, or off the bar, said so
        let on_part;
        let mut x_warning = None;
        let op = if job.stock_box.is_none() {
            let follows = matches!(
                op,
                Operation::RotaryParallel(_)
                    | Operation::RotaryFlowline(_)
                    | Operation::RotaryWall(_)
                    | Operation::RotaryAdaptiveFinish(_)
                    | Operation::RotaryRough(_)
                    | Operation::RotaryPocket(_)
                    | Operation::Rough3d(_)
            );
            let part = follows
                .then(|| ctx.surface(&prog.name).ok().and_then(Mesh::bounds))
                .flatten()
                .map(|(lo, hi)| [lo[0], hi[0]]);
            let reach = left3d::solid(job, number).map_or(0.0, |t| t.radius);
            (on_part, x_warning) = x_on_part(op, &op_label, part, job.stock.length, reach)?;
            &on_part
        } else {
            op
        };
        // (Mar) in-process stock: a 2D operation after cuts in the setup (or on a stock carried
        // in) starts at the material they left in its way
        let aware = three
            && op.index_a().unwrap_or(0.0) == 0.0
            && in_process(op)
            && (job.carried.is_some() || has_cuts(&ctx.prior, &b.moves));
        // (an NC export of some of the operations: it needs the ones whose cuts this one
        // planned around, see export::left_out)
        // (nor without the ones that cleared the stock above a top set down in it)
        let in_block = three && stock_box.as_ref().is_some_and(|sb| under_block(op, sb));
        // (and rest roughing, which cuts only what they left)
        let on_rest = cuts_rest(op, three, job.carried.is_some()) && cuts_any(&ctx.prior, &b.moves);
        let sunk = stock_box
            .as_ref()
            .is_some_and(|sb| set_down_in(op, three, sb));
        let on_stock_from = (aware
            || on_rest
            || (sunk && (job.carried.is_some() || ctx.cut_before || cuts_any(&[], &b.moves))))
        .then_some(if ctx.prior.is_empty() && !(sunk && ctx.cut_before) {
            prog_first
        } else {
            0
        });
        // planned before with everything the same: replay it (renumbered)
        if !ctx.tools_so_far.contains(&number) {
            ctx.tools_so_far.push(number);
        }
        // (an operation on the stock the ones before left: their tools too, which shaped it;
        // one on its own: its own tool alone, below)
        // (a pocket under the bar's surface: what stands above its rim)
        let over_rim = !three && stock_box.as_ref().is_some_and(|sb| under_bar(op, sb));
        let on_prior = uses_prior(op, job.carried.is_some()) || aware || over_rim || in_block;
        let tools_so_far: Vec<_> = if on_prior {
            ctx.tools_so_far.iter().map(|&n| job.tool(n)).collect()
        } else {
            Vec::new()
        };
        let cx = OpCx {
            job,
            op,
            tool,
            number,
            three,
            stock_box,
            safe_r,
            op_id,
            over_rim,
            in_block,
            aware,
            on_stock_from,
            prog,
            cutter,
            shape_op,
            bar_x,
            op_at,
            op_total,
            op_label: &op_label,
        };
        let key = ctx
            .cache
            .as_ref()
            .map(|_| op_cache_key(&cx, ctx, &b, current, &tools_so_far));
        let mesh_ref = ctx.mesh;
        if let (Some(cache), Some(key)) = (ctx.cache.as_deref_mut(), key) {
            if cache.map.contains_key(&key) {
                cache.reused(key);
            }
            if let Some((kept, last_change)) =
                replay_cached(&cx, &ctx.prior, mesh_ref, cache, key, &mut b, *next_op)?
            {
                warn_ops.push((op_id, op_warn_start, b.warnings.len()));
                *next_op += 1;
                if kept && current != Some(number) {
                    current = Some(number);
                    first_tool.get_or_insert((number, tool.description.clone()));
                }
                if let (true, Operation::ImportNc(_), Some(t)) = (kept, op, last_change) {
                    current = Some(t);
                }
                continue;
            }
            cache.misses += 1;
        }
        let cache_from = b.moves.len();
        let warn_from = b.warnings.len();
        // (where it starts: an operation that cuts nothing is taken back out to here, see below)
        let before_op = (b.x, b.r, b.a, b.p3, current, first_tool.clone());
        let op_start_at = (b.x, b.r, b.a);
        b.warnings.extend(x_warning);
        let op_number = *next_op;
        b.operation(*next_op, op_name(op));
        if let Some(Move::Operation {
            on_stock_from: from,
            ..
        }) = b.moves.last_mut()
        {
            *from = on_stock_from;
        }
        // (survey item 26) rotary finishing's runs at one A on a circle in X-Z: arcs
        if let Operation::RotaryParallel(o) = op {
            if o.arc_fit {
                if let Some(Move::Operation { arcs, .. }) = b.moves.last_mut() {
                    *arcs = Some(o.tolerance.max(1e-4));
                }
            }
        }
        // boring on a vise (not indexed): the post writes its circles as arcs
        if let Operation::Bore(o) = op {
            if o.arcs && o.index_a == 0.0 {
                if let Some(Move::Operation { arcs, .. }) = b.moves.last_mut() {
                    *arcs = Some(o.tolerance.max(1e-4));
                }
            }
        }
        *next_op += 1;
        // smoothing: on a vise (or a flat engraving) the post also writes arcs as G2/G3
        let smooth_tol = smooth_tol_for(op, tool);
        let flat = three
            && (is_three_axis(op) || matches!(op, Operation::Engrave(_) | Operation::Vcarve(_)));
        if smooth_tol > 0.0 && flat && op.index_a().unwrap_or(0.0) == 0.0 {
            if let Some(Move::Operation { arcs, .. }) = b.moves.last_mut() {
                arcs.get_or_insert(smooth_tol);
            }
        }
        let op_start = b.moves.len();
        let relief_from = b.reliefs.len();
        let a_before = b.a;
        let rot_before = (b.x, b.r, b.a);
        if current != Some(number) {
            b.tool_change(number, job.spindle_rpm);
            rapid_safe(&mut b);
            current = Some(number);
            first_tool.get_or_insert((number, tool.description.clone()));
        }
        match (op, tool.shape) {
            (Operation::RotaryTurning(o), ToolShape::Flat { diameter }) => {
                let geom = ctx.profile.as_ref().expect("checked above");
                strategy::rotary_turning(&mut b, geom, diameter, job.stock.radius, safe_r, o)
            }
            (Operation::HelicalKnurl(o), ToolShape::Vbit { angle, diameter }) => {
                plan_helical_knurl(&cx, ctx, &mut b, o, angle, diameter)?;
            }
            (Operation::RotaryThread(o), ToolShape::Vbit { angle, diameter }) => {
                plan_rotary_thread(&cx, ctx, &mut b, o, angle, diameter)?;
            }
            (Operation::FlankChamfer(o), ToolShape::Vbit { angle, .. }) => {
                // (its radial stock to leave: on every pass)
                let mut o = o.clone();
                for p in &mut o.passes {
                    *p += o.leave_radial;
                }
                strategy::flank_chamfer(&mut b, angle, safe_r, &o)
            }
            (Operation::Parting(o), shape) => {
                plan_parting(&cx, ctx, &mut b, o, shape)?;
            }
            (Operation::RotaryWall(o), _) => {
                plan_rotary_wall(&cx, ctx, &mut b, o)?;
            }
            (Operation::RotaryAdaptiveFinish(o), _) => {
                plan_rotary_adaptive_finish(&cx, ctx, &mut b, o)?;
            }
            (Operation::RotaryDeburr(o), _) => {
                plan_rotary_deburr(&cx, ctx, &mut b, o)?;
            }
            (Operation::RotaryPocket(o), _) => {
                plan_rotary_pocket(&cx, ctx, &mut b, o)?;
            }
            (Operation::RotaryFlowline(o), _) => {
                plan_rotary_flowline(&cx, ctx, &mut b, o)?;
            }
            (Operation::RotaryParallel(o), _) => {
                plan_rotary_parallel(&cx, ctx, &mut b, o)?;
            }
            (Operation::RotaryRough(o), _) => {
                plan_rotary_rough(&cx, ctx, &mut b, o)?;
            }
            (Operation::Engrave(_) | Operation::Vcarve(_), shape) => {
                plan_engrave(&cx, ctx, &mut b, shape, *next_op)?;
            }
            // (Mar's impeller) roughing on the 4th axis at several angles in turn: at each, the
            // part turned to it, the stock as the angles before left it, cleared adaptively
            // with the tool upright (Y used), then on to the next
            (Operation::Rough3d(o), _)
                if !three && (!o.indexes.is_empty() || o.index_count > 0) =>
            {
                plan_indexed_rough3d(&cx, ctx, &mut b, o)?;
            }
            (Operation::Custom(o) | Operation::ImportNc(o), _) => {
                // (the tool the program left in hand: the next operation changes from it)
                current = Some(plan_custom(&cx, &mut b, o, op_start)?);
            }
            (op3, shape) if is_three_axis(op3) => {
                plan_three_axis(&cx, ctx, &mut b, op3, shape, smooth_tol, key)?;
            }
            _ => unreachable!("tool shape validated above"),
        }
        if budget::over() {
            return Err(refuse(
                ctx.cache.as_deref_mut(),
                key,
                too_fine(&prog.name, op),
            ));
        }
        // a number that is not one (a strategy dividing by a zero radius, say) is stopped
        // here, with the operation named, before anything downstream sizes work by it
        if let Some(m) = b.moves[op_start..].iter().find(|m| !m.is_finite()) {
            return Err(Error::Invalid(format!(
                "program {}: {} made a move that is not a number ({m:?}): check its parameters",
                prog.name,
                op_name(op)
            )));
        }
        // (Mar, 2026-12-09) a rotary operation that cuts all the way round, given an A window:
        // its moves cut to it, the tool lifted between
        clip_a_window(&cx, &mut b, op_start, rot_before);
        // (Mar, 2026-12-17) a rotary flowline's Y range: whatever of it is still outside, cut out,
        // the tool lifted over it
        clip_y_range(&cx, &mut b, op_start);
        // (Mar's knob3: an outside contour 5 mm out and 10 mm down cut 8.9 mm into the knob's
        // wider body below its picked edge, said only by the simulation's numbers) a vise's
        // 2.5D cuts checked against the part: one into it is the operation's error, with
        // where and how deep
        vise_gouge_check(&cx, ctx.mesh, &mut b, op_start, relief_from);
        // rotary operations and engravings: smoothed here (3-axis ones above)
        if smooth_tol > 0.0 && !is_three_axis(op) {
            let mut tail = b.moves.split_off(op_start);
            smoothing::smooth_from(&mut tail, smooth_tol, flat, rot_before);
            b.moves.extend(tail);
        }
        // (Mar's impeller-6: the parting after a flowline began with 58 turns of A in the air,
        // 18 min) a pose solves its own A, as the machine turns to it: the builder's A after
        // poses is where the machine is, not where it was before them
        settle_pose_a(&mut b, op_start, a_before);
        // (Mar's finish test, a dome cell boxed off the block: "nothing to cut in its area", yet its
        // tool change and the moves to the safe height were in the program, 63 s) an operation
        // with no cutting move: only its marker kept (the page says it cuts nothing), no tool
        // change, no move
        // (a canned cycle or G-code given as it is: its own moves, not these)
        let own = matches!(
            b.moves.get(cache_from),
            Some(
                Move::Operation { cycle: Some(_), .. }
                    | Move::Operation {
                        verbatim: Some(_),
                        ..
                    }
            )
        );
        let mut kept = true;
        if !own
            && !b.moves[op_start..].iter().any(|m| {
                matches!(
                    m,
                    Move::Cut { .. } | Move::Plunge { .. } | Move::Line3 { .. } | Move::Pose { .. }
                )
            })
        {
            b.moves.truncate(cache_from + 1);
            b.reliefs.truncate(relief_from);
            (b.x, b.r, b.a, b.p3, current, first_tool) = before_op;
            kept = false;
        }
        if let (Some(cache), Some(key)) = (ctx.cache.as_deref_mut(), key) {
            cache.keep(
                key,
                CachedOp {
                    moves: b.moves[cache_from..].to_vec(),
                    exit: (b.x, b.r, b.a, b.p3),
                    warnings: b.warnings[warn_from..].to_vec(),
                    refused: None,
                    kept,
                    reliefs: b.reliefs[relief_from..].to_vec(),
                },
            );
        }
        // (rotary flowline: its path kept as planned above, cleared of the stock the moves before
        // left on its way here, and again on each plan that takes it from the cache)
        if let (Operation::RotaryFlowline(o), true) = (op, kept) {
            flowline_shank_clear(
                job,
                &ctx.prior,
                &mut b,
                cache_from,
                op_start_at,
                number,
                tool,
                safe_r,
                o,
                ctx.cache.as_deref_mut(),
                key,
            );
        }
        if let (Operation::RotaryParallel(o), true) = (op, kept) {
            finish_links(
                job,
                &ctx.prior,
                ctx.mesh,
                o,
                &mut b,
                cache_from,
                op_start_at,
                number,
                tool,
                safe_r,
                ctx.cache.as_deref_mut(),
                key,
            );
        }
        b.hold = false;
        b.tell(Some(op_number), true);
        warn_ops.push((op_number, op_warn_start, b.warnings.len()));
    }
    Ok(Toolpath {
        name: prog.name.clone(),
        title: prog.title.clone(),
        tool: first_tool,
        // (and what the operations warned about)
        notes: prog
            .notes
            .iter()
            .cloned()
            .chain(b.warnings.iter().map(|w| format!("(Warning: {w})")))
            .collect(),
        note_ops: note_ops_of(prog, b.warnings.len(), &warn_ops),
        reset_a: prog.reset_a,
        safe_r,
        reliefs: std::mem::take(&mut b.reliefs),
        passes: std::mem::take(&mut b.passes),
        moves: b.moves,
        post: job.post.clone().map(|p| job::PostOptions {
            origin: zero,
            zero: None,
            a_origin: work_zero::zero_a(job),
            ..p
        }),
        origin_comment: work_zero::comment(job, zero).or_else(|| {
            three.then(|| {
                "Zero: the setup's work coordinates, Z up (Z0 = top of the stock)".to_string()
            })
        }),
        // (the 4th axis's operations that write their moves as poses, the tool's tip and axis:
        // their plunge feed, which no plunge or cut move of theirs carries; op test parts: a
        // rotary wall finishing alone in its program was held to 60 mm/min, its own plunges
        // at 200 said too fast)
        plunge_limit: plunge_limit(prog),
        ramp_angle: prog
            .operations
            .iter()
            .filter_map(Operation::ramp_angle)
            .reduce(f64::max)
            .filter(|&r| r > 0.0),
    })
}

/// (Mar, 2026-12-09) A rotary operation that cuts all the way round, given an A window: its moves
/// from `op_start` cut to it, the tool lifted between (`rot_before`: where it was before them).
fn clip_a_window(
    cx: &OpCx,
    b: &mut Builder,
    op_start: usize,
    rot_before: (Option<f64>, Option<f64>, f64),
) {
    let OpCx {
        job, op, safe_r, ..
    } = *cx;
    if let Some(window) = op.a_window() {
        let tail = b.moves.split_off(op_start);
        let (kept, (x, r, a)) = awindow::clip(tail, window, rot_before, safe_r, job.stock.radius);
        b.moves.extend(kept);
        (b.x, b.r, b.a) = (x, r, a);
    }
}

/// (Mar, 2026-12-17) A rotary flowline's Y range: whatever of its moves from `op_start` is still
/// outside, cut out, the tool lifted over it.
fn clip_y_range(cx: &OpCx, b: &mut Builder, op_start: usize) {
    let OpCx { op, safe_r, .. } = *cx;
    if let Operation::RotaryFlowline(o) = op {
        if o.y_range.is_some() {
            let tail = b.moves.split_off(op_start);
            let (kept, cuts) = ywindow::clip(tail, o.y_lim(), safe_r, o.plunge_feed);
            b.moves.extend(kept);
            if cuts > 0 {
                b.warnings.push(format!(
                    "rotary flowline: {cuts} stretch{} left out where the tool would go outside its Y range",
                    if cuts == 1 { "" } else { "es" }
                ));
            }
        }
    }
}

/// A vise's 2.5D cuts (the moves from `op_start`) checked against the part (`mesh`): one into it is
/// the operation's warning, with where and how deep (the moves out to corner reliefs from
/// `relief_from` left out).
fn vise_gouge_check(
    cx: &OpCx,
    mesh: Option<&Mesh>,
    b: &mut Builder,
    op_start: usize,
    relief_from: usize,
) {
    let OpCx {
        op,
        tool,
        number,
        three,
        ..
    } = *cx;
    if three
        && op.index_a().unwrap_or(0.0) == 0.0
        && matches!(
            op,
            Operation::Contour(_)
                | Operation::Outline(_)
                | Operation::Pocket(_)
                | Operation::Face(_)
        )
    {
        if let (Some(mesh), Ok(c)) = (mesh, cutter_for(number, tool.shape)) {
            // (survey item 49: the moves out to corner reliefs cut past the walls as asked)
            let kept: Vec<Move>;
            let moves = if b.reliefs.len() == relief_from {
                &b.moves[op_start..]
            } else {
                let tip = |x: f64, y: f64| {
                    b.reliefs[relief_from..]
                        .iter()
                        .any(|t| (t[2] - x).abs() < 1e-6 && (t[3] - y).abs() < 1e-6)
                };
                kept = b.moves[op_start..]
                    .iter()
                    .filter(|m| !matches!(m, Move::Line3 { x, y, .. } if tip(*x, *y)))
                    .cloned()
                    .collect();
                &kept
            };
            if let Some((x, y, z, top)) = gouge_of(moves, mesh, c) {
                let hint = match op {
                    Operation::Contour(_) => {
                        "a smaller boundary offset, or less depth: the part is wider lower down"
                    }
                    _ => "less depth, or a smaller region",
                };
                // (planned on, as asked: it may be meant, a model short of the finished
                // part; the app shows it as an error)
                // (its number in the plan: the app names it by its id in the project)
                let n = b.moves.iter().rev().find_map(|m| match m {
                    Move::Operation { id, .. } => Some(*id),
                    _ => None,
                });
                b.warnings.push(format!(
                    "GOUGE: {} [op#{}] cuts {:.2} mm into the part at X{x:.2} Y{y:.2}, down to Z{z:.2} where the part is at Z{top:.2}: {hint}",
                    op_name(op),
                    n.map_or("?".to_string(), |n| n.to_string()),
                    top - z
                ));
            }
        }
    }
}

/// The builder's A after the operation's poses (from `op_start`; `a_before`: its A before them):
/// where the machine is, each pose solving its own A as it turns to it.
fn settle_pose_a(b: &mut Builder, op_start: usize, a_before: f64) {
    if b.moves[op_start..]
        .iter()
        .any(|m| matches!(m, Move::Pose { .. }))
    {
        let mut a = a_before;
        for m in &b.moves[op_start..] {
            match *m {
                Move::Rapid { a: Some(v), .. } | Move::Cut { a: v, .. } => a = v,
                Move::Pose { axis, .. } => {
                    if let Ok(na) = kinematics::solve_a(axis, a) {
                        a = na;
                    }
                }
                _ => {}
            }
        }
        b.a = a;
    }
}

/// Thread milling, in the block `sb` (indexed to `index`).
fn t3_thread_mill(
    cx: &OpCx,
    ctx: &mut Ctx,
    b: &mut Builder,
    o: &job::ThreadMill,
    sb: &job::StockBox,
    index: f64,
) -> Result<(), Error> {
    let OpCx {
        job,
        prog,
        tool,
        three,
        safe_r,
        ..
    } = *cx;
    let err = |e: String| Error::Invalid(format!("program {}: {e}", prog.name));
    use strategy::three_axis as t3;
    // the thread mill's radius at its tip: a single-form one's diameter
    let r = match tool.shape {
        ToolShape::Vbit { diameter, .. } => diameter.unwrap_or(0.0) / 2.0,
        ToolShape::Flat { diameter } => diameter / 2.0,
        _ => unreachable!("checked above"),
    };
    if r <= 0.0 {
        return Err(err(
            "thread mill: the tool needs a diameter (its cutting width)".to_string(),
        ));
    }
    // (its library's pitches: another pitch's profile is not its teeth's)
    if let Some([lo, hi]) = tool.pitch {
        if !(o.pitch >= lo - 1e-9 && o.pitch <= hi + 1e-9) {
            return Err(err(format!(
                "thread mill: T{} cuts pitches {lo} to {hi} mm, not {}",
                tool.number, o.pitch
            )));
        }
    }
    // its helices written as G2/G3 arcs on a vise
    if let Some(Move::Operation { arcs, .. }) = b
        .moves
        .iter_mut()
        .rev()
        .find(|m| matches!(m, Move::Operation { .. }))
    {
        *arcs = Some(0.005);
    }
    // (round a boss: the part's top under the tool, for the side it goes
    // in on)
    let dc3 = if o.internal {
        None
    } else {
        ctx.surface(&prog.name).ok().map(|m| {
            t3::DropCutter3::new(
                &m.rotated_x(index),
                crate::dropcutter::Cutter::Flat { radius: r },
            )
        })
    };
    // (op test parts, bug 1: round op_block's boss on its shoulder the
    // tool went in and out on +X, open on the part, but through the
    // block the outline's contour had not cut yet: the holder check
    // flagged 3 moves, 4 mm) and on a vise, the block as the operations
    // before it left it: a side open on the part but not yet cut is not
    // open
    let rest = if dc3.is_some() && three && index == 0.0 {
        let cell = (r / 4.0).clamp(0.1, 0.5);
        cut_heightmap(job, &ctx.prior, &b.moves, sb, cell, r, "thread milling")
            .ok()
            .map(|hm| t3::RestMap::new(&hm, r))
    } else {
        None
    };
    let floor = sb.min[2] - 1.0;
    let part_z = dc3.as_ref().map(|d| {
        let rest = rest.as_ref();
        move |x: f64, y: f64| {
            let z = d.z_at(x, y, floor);
            // (clear of the block by the tool's radius: nothing)
            rest.map_or(z, |m| {
                let (x1, y1) = (m.x0 + m.nx as f64 * m.cell, m.y0 + m.ny as f64 * m.cell);
                if x < m.x0 - r || y < m.y0 - r || x > x1 + r || y > y1 + r {
                    z
                } else {
                    z.max(m.at(x, y))
                }
            })
        }
    });
    strategy::edges::thread_mill(
        b,
        r,
        sb,
        safe_r,
        o,
        part_z.as_ref().map(|f| f as &dyn Fn(f64, f64) -> f64),
    )
    .map_err(err)?;
    Ok(())
}

/// 3-axis adaptive finishing, in the block `sb` (indexed to `index`).
fn t3_adaptive_finish(
    cx: &OpCx,
    ctx: &mut Ctx,
    b: &mut Builder,
    o: &job::AdaptiveFinish,
    sb: &job::StockBox,
    index: f64,
) -> Result<(), Error> {
    let OpCx {
        job,
        prog,
        tool,
        cutter,
        three,
        safe_r,
        ..
    } = *cx;
    let err = |e: String| Error::Invalid(format!("program {}: {e}", prog.name));
    use strategy::three_axis as t3;
    // the material the operations before left: rapids go just over it
    let left = if three {
        // (coarsely: only to fly over it)
        let r = cutter.expect("set above").radius();
        let cell = (r / 4.0).clamp(0.1, 0.5);
        let hm = cut_heightmap(job, &ctx.prior, &b.moves, sb, cell, r, "adaptive finishing")
            .map_err(err)?;
        Some((t3::RestMap::new(&hm, r), hm))
    } else {
        None
    };
    let mesh: &Mesh = if three {
        ctx.mesh.ok_or_else(|| {
            Error::Invalid(format!(
                "program {}: adaptive finishing needs part.mesh",
                prog.name
            ))
        })?
    } else {
        ctx.surface(&prog.name)?
    };
    let turned = (index != 0.0).then_some(index);
    let c = cutter.expect("set above");
    // (survey item 41) a flat tool with a corner radius: a bull nose
    let c = match (c, job.tool(o.tool).and_then(|t| t.corner_radius)) {
        (Cutter::Flat { radius }, Some(cr)) if cr > 0.0 => Cutter::Bull {
            radius,
            corner: cr.min(radius),
        },
        (c, _) => c,
    };
    let c = c.grown(o.leave_xy).ok_or_else(|| {
        err(format!(
            "stock to leave on the walls ({} mm) takes a flat or ball tool, no thinner than it",
            o.leave_xy
        ))
    })?;
    let dc = index_cache::dc3(mesh, turned, c);
    let sel = if o.faces.is_empty() {
        None
    } else {
        Some(faces_up(mesh, &o.faces, index).map_err(err)?)
    };
    let mut o = o.clone();
    if let Some((lo, hi)) = sel.as_ref().and_then(Mesh::bounds) {
        // the passes need cover only the faces, and the tool beside them
        let r = c.radius();
        let clip =
            |v: [f64; 2], a: f64, b: f64| [v[0].min(v[1]).max(a - r), v[0].max(v[1]).min(b + r)];
        o.x_range = clip(o.x_range, lo[0], hi[0]);
        o.y_range = clip(o.y_range, lo[1], hi[1]);
    }
    // the feed and the splits the tool's finish profile gives
    let profile = tool.finish.as_deref().filter(|_| !o.no_profile);
    if let Some(p) = profile {
        let at = p.point(o.finish, 1.0);
        o.feed = p.feed_for(at.feed, o.feed, job.spindle_rpm as f64);
        (o.slope_shallow, o.slope_steep) = p.splits(o.slope_shallow, o.slope_steep);
    }
    let seld = sel.as_ref().map(|s| index_cache::dc3(s, None, c));
    let sum = strategy::adaptive_finish::plan(
        b,
        &dc,
        &c,
        seld.as_deref(),
        left.as_ref().map(|l| &l.0),
        left.as_ref().map(|l| &l.1),
        sb.max[2],
        safe_r,
        &o,
        profile,
    )
    .map_err(err)?;
    if sum == Default::default() && !budget::over() {
        b.warnings
            .push("adaptive finishing: nothing to cut in its area".to_string());
    }
    Ok(())
}

/// An outline round the part, in the block `sb` (indexed to `index`).
fn t3_outline(
    cx: &OpCx,
    ctx: &mut Ctx,
    b: &mut Builder,
    o: &job::Outline,
    sb: &job::StockBox,
    index: f64,
    block: &mut BlockLeft,
) -> Result<(), Error> {
    let OpCx {
        job,
        prog,
        cutter,
        three,
        safe_r,
        op_label,
        ..
    } = *cx;
    let err = |e: String| Error::Invalid(format!("program {}: {e}", prog.name));
    let mesh: &Mesh = if three {
        ctx.mesh
            .ok_or_else(|| err("outline needs the part's model".to_string()))?
    } else {
        ctx.surface(&prog.name)?
    };
    let turned = (index != 0.0).then_some(index);
    let tool = cutter.expect("set above");
    let r = tool.radius();
    // (the walls' stock to leave: the tool wider by it)
    let c = tool.grown(o.leave_xy).ok_or_else(|| {
        err(format!(
            "stock to leave on the walls ({} mm) takes a flat or ball tool, no thinner than it",
            o.leave_xy
        ))
    })?;
    let dc = index_cache::dc3(mesh, turned, c);
    let part = match turned {
        Some(a) => mesh.rotated_x(a).bounds(),
        None => mesh.bounds(),
    }
    .ok_or_else(|| err("outline: the part's model is empty".to_string()))?;
    // (full-35: on the knob's bar the default bottom, the part's lowest
    // point, took the holder 6 mm into the stock) no Bottom set: no lower
    // than the tool reaches from the top, said when the part goes lower
    let o = &outline_within_reach(job, o, sb, part, &mut b.warnings);
    // (K8, Mar: "yes", a note) the setup's tabs asked for, on an outline
    // that would leave them but stops above the part's bottom (on a block
    // fitted tight, the jaws' top, see ops.rs): it does not cut the part
    // free, and leaves none of them; said, not left silently
    let low = o.bottom.unwrap_or(part.0[2]);
    if three
        && turned.is_none()
        && o.tabs == 0
        && o.side != "inside"
        && job.tabs.as_ref().is_some_and(|t| t.any())
        && !cuts_free(mesh, low)
    {
        let jaw_top = job.jaws.map(|g| sb.min[2] + g);
        let why = match jaw_top {
            Some(j) if (low - j).abs() < 0.011 => format!(
                "stops at the vise jaws' top (Z{low:.3}), the block being within a tool of the part"
            ),
            _ => format!(
                "stops at Z{low:.3}, above the part's bottom (Z{:.3})",
                part.0[2]
            ),
        };
        b.warnings.push(format!(
            "{op_label}: {why}, so it does not cut the part free and the setup's tabs are not left: give the block more room round the part, or set Bottom down to the part's bottom (Z{:.3})",
            part.0[2]
        ));
    }
    // (K8) the setup's tabs, on an outline with none of its own that
    // cuts the part free round its outside
    let tabbed;
    let o = match setup_tab_points(job, mesh).filter(|_| {
        three
            && turned.is_none()
            && o.tabs == 0
            && o.side != "inside"
            && cuts_free(mesh, o.bottom.unwrap_or(part.0[2]))
    }) {
        Some((pts, w, hgt)) => {
            let mut c = o.clone();
            c.tab_points = pts;
            c.tab_width = w;
            c.tab_height = hgt;
            tabbed = c;
            &tabbed
        }
        None => o,
    };
    let wide = r + o.leave_xy;
    let run = |b: &mut Builder, over: Option<(f64, &sim3::Heightmap3)>| {
        strategy::outline::outline(b, &dc, wide, part, sb, safe_r, &tool, o, over)
    };
    // (its top down in the block: what stands above its cuts first)
    let over = if cx.in_block {
        let top = o.top.unwrap_or(sb.max[2]);
        let prior = ctx.before();
        stock_above(job, prior, block, b, sb, r, top, &|b| run(b, None))
            .map_err(err)?
            .and_then(|o| Some((o, block.now(job, prior, &b.moves, sb, r)?)))
    } else {
        None
    };
    run(b, over).map_err(err)
}

/// 3D raster, roughing and waterline, in the block `sb` (indexed to `index`): rest roughing, a
/// bull nose's stepover, a target roughness, picks.
fn t3_raster(
    cx: &OpCx,
    ctx: &mut Ctx,
    b: &mut Builder,
    o: &job::Raster3d,
    sb: &job::StockBox,
    index: f64,
) -> Result<(), Error> {
    let OpCx {
        job,
        prog,
        op,
        cutter,
        three,
        safe_r,
        bar_x,
        ..
    } = *cx;
    let err = |e: String| Error::Invalid(format!("program {}: {e}", prog.name));
    use strategy::three_axis as t3;
    let adaptive = o.pattern == "adaptive";
    if adaptive && !matches!(op, Operation::Rough3d(_)) {
        return Err(err(
            "the adaptive pattern is for 3D roughing only".to_string()
        ));
    }
    if adaptive && !three {
        return Err(err(
            "adaptive roughing needs a 3-axis vise setup".to_string()
        ));
    }
    // rest roughing: only where the moves before it left material (and
    // in a setup whose stock the one before left: always)
    let carried_rough = three && job.carried.is_some() && matches!(op, Operation::Rough3d(_));
    let rest = if (o.rest || carried_rough) && !adaptive {
        if !matches!(op, Operation::Rough3d(_)) {
            return Err(err("rest is for 3D roughing only".to_string()));
        }
        if !three {
            return Err(err("rest roughing needs a 3-axis vise setup".to_string()));
        }
        let c = cutter.expect("set above");
        Some(rest_map(job, &ctx.prior, &b.moves, sb, &c).map_err(err)?)
    } else {
        None
    };
    let mesh: &Mesh = if three {
        ctx.mesh.ok_or_else(|| {
            Error::Invalid(format!("program {}: raster3d needs part.mesh", prog.name))
        })?
    } else {
        ctx.surface(&prog.name)?
    };
    let turned = (index != 0.0).then_some(index);
    let c = cutter.expect("set above");
    // (survey item 41) a flat tool with a corner radius: a bull nose
    let c = match (c, job.tool(o.tool).and_then(|t| t.corner_radius)) {
        (Cutter::Flat { radius }, Some(cr)) if cr > 0.0 => Cutter::Bull {
            radius,
            corner: cr.min(radius),
        },
        (c, _) => c,
    };
    // (the walls' stock to leave: the tool wider by it)
    let c = c.grown(o.leave_xy).ok_or_else(|| {
        err(format!(
            "stock to leave on the walls ({} mm) takes a flat or ball tool, no thinner than it",
            o.leave_xy
        ))
    })?;
    let dc = index_cache::dc3(mesh, turned, c);
    let part_bounds = mesh.bounds();
    // (K8) the setup's tabs, which the roughing's cut-out cannot leave
    let cut_out_tabs = if o.cut_out && three {
        job.tabs
            .as_ref()
            .filter(|t| t.any())
            .map(|_| ((), part_bounds.map(|b| b.0[2])))
    } else {
        None
    };
    // (survey item 40) a target roughness: the scallop from it
    let ra_o;
    let o = if o.ra > 0.0 && matches!(op, Operation::Raster3d(_)) {
        let fz = roughness::feed_per_tooth(o.feed, job.spindle_rpm as f64);
        let h = roughness::scallop_for_ra(&c, o.ra, fz).ok_or_else(|| {
            err(format!(
                "Ra {} um: the feed marks alone are rougher at {} mm/min, or the tool is flat (no scallop to set)",
                o.ra, o.feed
            ))
        })?;
        let mut a = o.clone();
        a.scallop = h;
        ra_o = a;
        if let Some(r) = roughness::roughness(&c, t3::raster_stepover(&ra_o, &c), fz) {
            b.comment(format!(
                "surface estimate: scallop {:.2} um + feed marks {:.2} um: Rz {:.2} um, Ra {:.2} um",
                r.scallop_um, r.feed_mark_um, r.rz_um, r.ra_um
            ));
        }
        &ra_o
    } else {
        o
    };
    // (survey item 41) a bull nose's stepover for its scallop, by
    // dropping it on the part: the floors' D_f + 2 sqrt(2 r h) at most;
    // faces picked, measured on them (over their box, as the passes)
    let bull_o;
    let o = if matches!(c, Cutter::Bull { .. })
        && o.scallop > 0.0
        && matches!(op, Operation::Raster3d(_))
    {
        let mut a = o.clone();
        let sel = if o.faces.is_empty() {
            None
        } else {
            let sub = faces_up(mesh, &o.faces, index).map_err(err)?;
            if let Some((lo, hi)) = sub.bounds() {
                let r = c.radius();
                let clip = |range: [f64; 2], l: f64, h: f64| {
                    let (a, b) = (range[0].min(range[1]), range[0].max(range[1]));
                    [a.max(l - r), b.min(h + r)]
                };
                a.x_range = clip(o.x_range, lo[0], hi[0]);
                a.y_range = clip(o.y_range, lo[1], hi[1]);
            }
            Some(index_cache::dc3(&sub, None, c))
        };
        a.stepover = t3::bull_stepover(&dc, sel.as_deref(), &a);
        (a.x_range, a.y_range) = (o.x_range, o.y_range);
        a.scallop = 0.0;
        bull_o = a;
        &bull_o
    } else {
        o
    };
    // 3D roughing in a vise: a range that ends at the part's outline
    // clears on to the block's edges
    // (K3) inside the part's outline only: not on to the block's edges
    let wide =
        (three && matches!(op, Operation::Rough3d(_)) && o.faces.is_empty() && !o.inside_only)
            .then(|| mesh.bounds())
            .flatten()
            .and_then(|part| {
                let jaws = job.jaws.map(|g| sb.min[2] + g);
                t3::ToBlock::of(o, part, sb, jaws, job.jaw_orient())
            });
    // (Kiri:Moto set, K3) the stock outside the part's outline, or over its
    // through-holes, left as it is
    let keep = if matches!(op, Operation::Rough3d(_)) && three {
        t3::Keep::of(&dc, sb, o.inside_only, o.omit_through)
    } else {
        None
    };
    // rest finishing: the earlier finish's tool, to find where it could not reach
    let bigger = if o.rest_tool > 0 && matches!(op, Operation::Raster3d(_)) {
        let t = job.tool(o.rest_tool).ok_or_else(|| {
            err(format!(
                "rest_tool {}: the project has no such tool",
                o.rest_tool
            ))
        })?;
        let gc = cutter_for(o.rest_tool, t.shape)?;
        let big_dc = index_cache::dc3(mesh, turned, gc);
        let point = index_cache::dc3(mesh, turned, Cutter::Flat { radius: 1e-4 });
        Some(t3::RestFinish::new(
            &big_dc,
            &point,
            o.x_range,
            o.y_range,
            gc.radius(),
            c.radius(),
            o.floor,
        ))
    } else {
        None
    };
    // faces picked, for the adaptive and the waterline (the raster's below),
    // on the same tool as the part's
    let picked = if (adaptive || matches!(op, Operation::Waterline(_))) && !o.faces.is_empty() {
        Some(faces_up(mesh, &o.faces, index).map_err(err)?)
    } else {
        None
    };
    let picked = picked.as_ref().map(|s| index_cache::dc3(s, None, c));
    if adaptive {
        // the material's top: the stock, or what the moves before left
        let c = cutter.expect("set above");
        let hm = if o.rest || carried_rough {
            rest_heightmap(job, &ctx.prior, &b.moves, sb, &c).map_err(err)?
        } else {
            sim3::Heightmap3::of_job(job, sb, (c.radius() / 8.0).clamp(0.02, 0.25))
        };
        // (a block carried over: its other side's cuts below)
        let bots = job.carried.as_ref().map(|k| k.bottoms(&hm));
        let bottom = |x: f64, y: f64| match &bots {
            Some(bs) => {
                let i = (((x - hm.x0) / hm.cell).max(0.0) as usize).min(hm.nx - 1);
                let j = (((y - hm.y0) / hm.cell).max(0.0) as usize).min(hm.ny - 1);
                bs[j * hm.nx + i]
            }
            None => f64::NEG_INFINITY,
        };
        t3::adaptive_rough(
            b,
            &dc,
            &|x, y| hm.at(x, y),
            &bottom,
            sb,
            bar_x,
            safe_r,
            o,
            wide.as_ref(),
            picked.as_deref(),
            job.jaws.filter(|_| three).map(|g| sb.min[2] + g),
            job.jaw_orient(),
            keep.as_ref(),
        )
        .map_err(err)?
    } else if matches!(op, Operation::Waterline(_)) {
        t3::waterline(b, &dc, picked.as_deref(), sb, safe_r, o).map_err(err)?
    } else if o.faces.is_empty() {
        t3::raster3d_on(
            b,
            &dc,
            None,
            rest.as_ref(),
            bigger.as_ref(),
            sb,
            safe_r,
            o,
            matches!(op, Operation::Rough3d(_)),
            wide.as_ref(),
            keep.as_ref(),
        )
        .map_err(err)?
    } else {
        let sub = faces_up(mesh, &o.faces, index).map_err(err)?;
        // the passes need cover only the faces, and the tool beside them
        let mut o = o.clone();
        if let Some((lo, hi)) = sub.bounds() {
            let r = c.radius();
            let clip = |range: [f64; 2], a: f64, b: f64| {
                let (l, h) = (range[0].min(range[1]), range[0].max(range[1]));
                let (l, h) = (l.max(a - r), h.min(b + r));
                if range[0] <= range[1] {
                    [l, h]
                } else {
                    [h, l]
                }
            };
            o.x_range = clip(o.x_range, lo[0], hi[0]);
            o.y_range = clip(o.y_range, lo[1], hi[1]);
        }
        let seld = index_cache::dc3(&sub, None, c);
        t3::raster3d_on(
            b,
            &dc,
            Some(&seld),
            rest.as_ref(),
            bigger.as_ref(),
            sb,
            safe_r,
            &o,
            matches!(op, Operation::Rough3d(_)),
            None,
            keep.as_ref(),
        )
        .map_err(err)?
    }
    // (Kiri:Moto set, K3) the roughing's closing pass round the part's
    // outside, at its levels, its stock to leave
    if o.cut_out && three && matches!(op, Operation::Rough3d(_)) {
        let part =
            part_bounds.ok_or_else(|| err("cut-out: the part's model is empty".to_string()))?;
        let tool = cutter.expect("set above");
        let bottom = rough_cut_out_bottom(job, sb, part, &tool, o.floor);
        let ol = job::Outline {
            tool: o.tool,
            index_a: 0.0,
            side: "outside".into(),
            omit_through: o.omit_through,
            omit_pockets: true,
            wide: 0,
            wide_stepover: tool.radius(),
            direction: Some(o.direction.clone()),
            step_down: o.step_down,
            top: None,
            bottom: Some(bottom),
            leave_xy: o.leave_xy,
            leave_z: o.leave_z,
            ramp: 3.0,
            tabs: 0,
            tab_width: 4.0,
            tab_height: 1.0,
            sample: 0.0,
            tab_points: Vec::new(),
            feed: o.feed,
            plunge_feed: o.plunge_feed,
            smoothing: None,
            in_process: true,
        };
        // (K8) the setup's tabs are not left here: the roughing's passes
        // clear the stock beside the part down to its floor, tabs and all
        // (keeping them out of the tabs' way to the block's edge: not yet)
        if cut_out_tabs
            .as_ref()
            .is_some_and(|(_, lo)| lo.is_some_and(|lo| bottom <= lo + 0.05))
        {
            b.warnings.push(
                "the setup's tabs are not left by 3D roughing (its passes clear beside the part to the floor): cut the part free with an outline or a contour, which leave them".into(),
            );
        }
        strategy::outline::outline(
            b,
            &dc,
            tool.radius() + o.leave_xy,
            part,
            sb,
            safe_r,
            &tool,
            &ol,
            None,
        )
        .map_err(err)?
    }
    Ok(())
}

/// A 3-axis operation (`op3`, of a tool of `shape`), on a vise or indexed on the 4th axis (3+1):
/// planned in the machine frame, again from the material in its way with in-process stock,
/// smoothed (`smooth_tol`), and on the 4th axis rewritten as general moves. Past the budget it is
/// refused (`key`: its plan cache key, the refusal kept).
fn plan_three_axis(
    cx: &OpCx,
    ctx: &mut Ctx,
    b: &mut Builder,
    op3: &Operation,
    shape: ToolShape,
    smooth_tol: f64,
    key: Option<u64>,
) -> Result<(), Error> {
    let OpCx {
        job,
        prog,
        op,
        tool,
        cutter,
        three,
        safe_r,
        stock_box,
        over_rim,
        aware,
        ..
    } = *cx;
    let sb = stock_box.as_ref().expect("set above");
    let index = op3.index_a().unwrap_or(0.0);
    let indexed_from = b.moves.len();
    let indexed_start = [b.x.unwrap_or(sb.min[0]), 0.0, safe_r];
    // (on the 4th axis: planned in the machine frame, rewritten below)
    b.hold = !three;
    if !three {
        // indexed 3+1: up to the safe radius, turn A, then cut in X/Y/Z
        b.rapid_r(safe_r);
        b.rapid(None, None, Some(index));
        b.p3 = Some(indexed_start);
    }
    let d = match shape {
        ToolShape::Flat { diameter } | ToolShape::Ball { diameter } => diameter,
        ToolShape::Vbit { diameter, .. } => diameter.unwrap_or(0.0),
        ToolShape::TaperedBall { tip_diameter, .. } => tip_diameter,
    };
    let err = |e: String| Error::Invalid(format!("program {}: {e}", prog.name));
    use strategy::three_axis as t3;
    // (a pocket on a bar: what stands above its rim, as the operations before left it)
    let before: Vec<Move> = if over_rim {
        b.moves[..indexed_from].to_vec()
    } else {
        Vec::new()
    };
    let over_bar = |prior: &[Vec<Move>], o: &job::Pocket| {
        if over_rim {
            bar_over(job, prior, &before, sb, o)
        } else {
            Ok(None)
        }
    };
    let over_floor = |prior: &[Vec<Move>], o: &job::Pocket| {
        Ok::<f64, String>(match (three, o.top) {
            (false, Some(top)) => over_bar(prior, o)?.unwrap_or(top),
            _ => sb.max[2],
        })
    };
    // (a pocket: how high the stock stands above its top; on a vise along what `plan` cuts)
    let block = std::cell::RefCell::new(BlockLeft::new(b.moves.len()));
    type Plan<'a> = &'a dyn Fn(&mut Builder) -> Result<(), String>;
    let over_pocket = |prior: &[Vec<Move>], b: &mut Builder, o: &job::Pocket, plan: Plan| {
        if three {
            {
                let top = o.top.unwrap_or(sb.max[2]);
                stock_above(
                    job,
                    prior,
                    &mut block.borrow_mut(),
                    b,
                    sb,
                    d / 2.0,
                    top,
                    plan,
                )
            }
        } else {
            over_bar(prior, o)
        }
    };
    // (a contour whose top is down in the stock: from what stands along its cuts instead, the same
    // bottom. Everything measured from the bottom stays: its tabs, its finishing pass)
    let bar_seen = std::cell::RefCell::new(None);
    let raised = |prior: &[Vec<Move>],
                  b: &mut Builder,
                  o: job::Contour,
                  clear: Option<&strategy::contour_clear::Clearing>| {
        let top = o.top.unwrap_or(sb.max[2]);
        if top >= sb.max[2] - 1e-6 {
            return Ok::<_, String>(o);
        }
        let plan = |b: &mut Builder| t3::contour(b, d, sb, safe_r, &o, clear.cloned().as_mut());
        let over = if three {
            let block = &mut block.borrow_mut();
            stock_above(job, prior, block, b, sb, d / 2.0, top, &plan)?
        } else {
            let tail = planned_aside(b, &plan)?;
            bar_over_along(
                job,
                prior,
                &before,
                sb,
                o.index_a,
                top,
                d / 2.0,
                &tail,
                (&b.moves[indexed_from..], &Cutter::Flat { radius: d / 2.0 }),
                contour_box(op3, d),
                &mut bar_seen.borrow_mut(),
            )?
        };
        Ok(match over {
            Some(over) => job::Contour {
                top: Some(over),
                depth: o.depth + over - top,
                ..o
            },
            None => o,
        })
    };
    // (a probe feature set down as far as the stock goes)
    let in_stock = |top: Option<f64>| {
        match top {
        Some(top) if top <= sb.min[2] + 1e-6 => Err(format!(
            "a probe feature's top (Z{top:.3}) is at or below the bottom of the stock (Z{:.3}): raise it",
            sb.min[2]
        )),
        _ => Ok(()),
    }
    };
    // (in-process stock: planned once, then again from the material left in the
    // way of its moves, when they start above it)
    let start = (b.moves.len(), b.warnings.len(), b.x, b.r, b.a, b.p3);
    let mut material: Option<f64> = None;
    // (Mar: "3axis facing or pocket ... recuts them") a facing or a pocket cuts only
    // where the operations before left material at each level
    let _rest = t3::InProcessGuard::set(
        if aware && matches!(op3, Operation::Face(_) | Operation::Pocket(_)) {
            let cell = (d / 8.0).clamp(0.05, 0.25);
            let hm = cut_heightmap(
                job,
                &ctx.prior,
                &b.moves[..start.0],
                sb,
                cell,
                d / 2.0,
                "in-process stock",
            )
            .map_err(err)?;
            Some(t3::InProcess::new(hm, d / 2.0))
        } else {
            None
        },
    );
    // (Mar) a contour clearing the stock beside it: what it is planned on
    let clearing = match op3 {
        Operation::Contour(o) if o.clears() => Some(clearing_of(cx, ctx, b, o, sb, d, smooth_tol)?),
        _ => None,
    };
    loop {
        block.borrow_mut().restart();
        let mut clear = clearing.clone();
        let mut cut_to = b.moves.len();
        let guard = t3::MaterialGuard::set(material);
        // (Mar) the stock it leaves: its floors and its walls
        let left = leave_of(op3, sb).map_err(err)?;
        let op3 = left.0.as_ref().unwrap_or(op3);
        let _walls = t3::LeaveGuard::set(left.1);
        match op3 {
            // several picked faces / pockets / outlines: each in turn, nearest next
            Operation::Face(o) if !o.regions.is_empty() => {
                for i in job::region_order(&o.regions, [sb.min[0], sb.min[1]]) {
                    let r = &o.regions[i];
                    let mut one = o.clone();
                    one.regions.clear();
                    one.paths = r.paths.clone();
                    one.depth = r.depth;
                    t3::face(b, d, sb, safe_r, &one).map_err(err)?
                }
            }
            Operation::Pocket(o) if !o.regions.is_empty() => {
                // (its area grown and smoothed as asked: K4)
                let o = &o.shaped();
                for i in job::region_order(&o.regions, [sb.min[0], sb.min[1]]) {
                    let r = &o.regions[i];
                    let mut one = o.clone();
                    one.regions.clear();
                    one.paths = r.paths.clone();
                    one.top = r.top.or(o.top);
                    one.depth = r.depth;
                    one.follow_floor = r.follow_floor;
                    if one.follow_floor {
                        if one.walls_only || one.finish_cut > 0.0 {
                            b.warnings.push("pocket: walls only and the finish cut are for a flat floor's offset loops (not a floor of the part's): left out".into());
                        }
                        let mesh = ctx.surface(&prog.name)?.rotated_x(index);
                        let c = cutter_for(o.tool, shape)?;
                        let over = over_floor(ctx.before(), &one).map_err(err)?;
                        strategy::pocket_floor::pocket_on_floor(
                            b, c, &mesh, sb, safe_r, &one, left.1, over,
                        )
                        .map_err(err)?
                    } else {
                        let plan = |b: &mut Builder| t3::pocket(b, d, sb, safe_r, &one, None);
                        let over = over_pocket(ctx.before(), b, &one, &plan).map_err(err)?;
                        t3::pocket(b, d, sb, safe_r, &one, over).map_err(err)?
                    }
                }
            }
            // (survey item 44) every region's level before any goes deeper: each
            // region's levels one at a time, as the contour of that one level (the
            // same moves as by region, in another order)
            Operation::Contour(o)
                if o.regions.len() > 1
                    && o.order == "level"
                    && o.tabs == 0
                    && o.tab_at.is_empty() =>
            {
                let order = job::region_order(&o.regions, [sb.min[0], sb.min[1]]);
                let mut slices: Vec<Vec<(f64, f64)>> = Vec::new();
                for &i in &order {
                    let one = region_contour(o, &o.regions[i]);
                    let one = raised(ctx.before(), b, one, clear.as_ref()).map_err(err)?;
                    let top = one.top.unwrap_or(sb.max[2]);
                    let zs = t3::levels(top, top - one.depth, o.step_down);
                    let mut above = top;
                    slices.push(
                        zs.into_iter()
                            .map(|z| (std::mem::replace(&mut above, z), z))
                            .collect(),
                    );
                }
                let deepest = slices.iter().map(Vec::len).max().unwrap_or(0);
                for k in 0..deepest {
                    for (n, &i) in order.iter().enumerate() {
                        let Some(&(top, z)) = slices[n].get(k) else {
                            continue;
                        };
                        let mut one = region_contour(o, &o.regions[i]);
                        one.top = Some(top);
                        one.depth = top - z;
                        one.step_down = top - z;
                        t3::contour(b, d, sb, safe_r, &one, clear.as_mut()).map_err(err)?;
                        if let Some(c) = &mut clear {
                            c.cut(&b.moves[std::mem::replace(&mut cut_to, b.moves.len())..]);
                        }
                    }
                }
            }
            Operation::Contour(o) if !o.regions.is_empty() => {
                for i in job::region_order(&o.regions, [sb.min[0], sb.min[1]]) {
                    let one = region_contour(o, &o.regions[i]);
                    let one = raised(ctx.before(), b, one, clear.as_ref()).map_err(err)?;
                    t3::contour(b, d, sb, safe_r, &one, clear.as_mut()).map_err(err)?;
                    if let Some(c) = &mut clear {
                        c.cut(&b.moves[std::mem::replace(&mut cut_to, b.moves.len())..]);
                    }
                }
            }
            // (Mar) everything of the stock at its depth, round the part
            Operation::Face(o) if o.clear_to_stock => {
                let mesh = ctx.mesh.ok_or_else(|| {
                    err(
                        "facing to the stock's edges needs the part's model (to go round it)"
                            .to_string(),
                    )
                })?;
                let c = cutter_for(o.tool, shape).map_err(|e| err(e.to_string()))?;
                let dc = index_cache::dc3(mesh, None, c);
                t3::face_clear(b, d, sb, safe_r, o, &dc).map_err(err)?
            }
            Operation::Face(o) => t3::face(b, d, sb, safe_r, o).map_err(err)?,
            // (a floor of any shape: the part's, level by level)
            Operation::Pocket(o) if o.follow_floor => {
                let o = &o.shaped();
                if o.walls_only || o.finish_cut > 0.0 {
                    b.warnings.push("pocket: walls only and the finish cut are for a flat floor's offset loops (not a floor of the part's): left out".into());
                }
                let mesh = ctx.surface(&prog.name)?.rotated_x(index);
                let c = cutter_for(o.tool, shape)?;
                let over = over_floor(ctx.before(), o).map_err(err)?;
                strategy::pocket_floor::pocket_on_floor(b, c, &mesh, sb, safe_r, o, left.1, over)
                    .map_err(err)?
            }
            Operation::Pocket(o) if o.rest_tool > 0 => {
                // (survey item 43) what the bigger tool left
                let t = job.tool(o.rest_tool).ok_or_else(|| {
                    err(format!(
                        "rest_tool {}: the project has no such tool",
                        o.rest_tool
                    ))
                })?;
                let big = cutter_for(o.rest_tool, t.shape)?.radius() * 2.0;
                if big <= d + 1e-9 {
                    return Err(err(format!(
                        "rest_tool {} ({big} mm) is no bigger than this pocket's {d} mm tool",
                        o.rest_tool
                    )));
                }
                let plan = |b: &mut Builder| t3::rest_pocket(b, d, big, sb, safe_r, o, None);
                let over = over_pocket(ctx.before(), b, o, &plan).map_err(err)?;
                t3::rest_pocket(b, d, big, sb, safe_r, o, over).map_err(err)?
            }
            Operation::Pocket(o) if o.clear_above => {
                // (a probe pocket or boss set down in the stock: what stands over all of its
                // outline cleared to its top, a boss's post with it)
                in_stock(o.top).map_err(err)?;
                let top = o.top.unwrap_or(sb.max[2]);
                let mut above = o.clone();
                above.paths.truncate(1);
                let whole = above.clone();
                let plan = |b: &mut Builder| t3::pocket(b, d, sb, safe_r, &whole, None);
                if let Some(over) = over_pocket(ctx.before(), b, &whole, &plan).map_err(err)? {
                    above.top = Some(over);
                    above.depth = over - top;
                    t3::pocket(b, d, sb, safe_r, &above, None).map_err(err)?
                }
                t3::pocket(b, d, sb, safe_r, o, None).map_err(err)?
            }
            Operation::Pocket(o) => {
                let o = &o.shaped();
                let plan = |b: &mut Builder| t3::pocket(b, d, sb, safe_r, o, None);
                let over = over_pocket(ctx.before(), b, o, &plan).map_err(err)?;
                t3::pocket(b, d, sb, safe_r, o, over).map_err(err)?
            }
            // (a canned cycle: on a vise, the drill along Z)
            Operation::Drill(o) => {
                // (set down in a bar: each hole pecked from what stands over it)
                let over = if over_rim {
                    let top = o.top.unwrap_or(sb.max[2]);
                    bar_over_holes(job, ctx.before(), &before, sb, o.index_a, top, &o.points, d)
                        .map_err(err)?
                } else {
                    Vec::new()
                };
                let canned = o.canned && job.stock_box.is_some() && o.index_a == 0.0;
                t3::drill(b, sb, safe_r, o, canned, &over).map_err(err)?
            }
            Operation::Bore(o) => {
                if o.clear_above {
                    in_stock(o.top).map_err(err)?;
                }
                // (set down in the stock: each hole's helix starts over what stands there)
                let top = o.top.unwrap_or(sb.max[2]);
                let over = if three {
                    let mut over = Vec::new();
                    for &p in &o.points {
                        let hole = job::Bore {
                            points: vec![p],
                            ..o.clone()
                        };
                        let plan =
                            |b: &mut Builder| strategy::bore::bore(b, d, sb, safe_r, &hole, &[]);
                        let block = &mut block.borrow_mut();
                        let r = d / 2.0;
                        over.push(
                            stock_above(job, ctx.before(), block, b, sb, r, top, &plan)
                                .map_err(err)?,
                        );
                    }
                    over
                } else {
                    let (at, wide) = (&o.points, o.diameter);
                    bar_over_holes(job, ctx.before(), &before, sb, o.index_a, top, at, wide)
                        .map_err(err)?
                };
                strategy::bore::bore(b, d, sb, safe_r, o, &over).map_err(err)?
            }
            Operation::Contour(o) => {
                // (Kiri:Moto set, K8) the setup's tabs, on an outside contour with
                // none of its own that cuts the part free
                let tabbed;
                let o = match ctx.mesh.filter(|_| {
                    o.tabs == 0 && o.tab_at.is_empty() && o.side == "outside" && o.index_a == 0.0
                }) {
                    Some(mesh) if cuts_free(mesh, o.top.unwrap_or(sb.max[2]) - o.depth) => {
                        match setup_tab_points(job, mesh) {
                            Some((pts, w, hgt)) => {
                                let mut c = o.clone();
                                c.tab_points = pts;
                                c.tab_width = w;
                                c.tab_height = hgt;
                                tabbed = c;
                                &tabbed
                            }
                            None => o,
                        }
                    }
                    _ => o,
                };
                let o = raised(ctx.before(), b, o.clone(), clear.as_ref()).map_err(err)?;
                t3::contour(b, d, sb, safe_r, &o, clear.as_mut()).map_err(err)?
            }
            Operation::Chamfer(o) if o.edges == "part" => {
                let half = match tool.shape {
                    ToolShape::Vbit { angle, .. } => (angle / 2.0).to_radians(),
                    _ => unreachable!("checked above"),
                };
                let mesh = ctx.mesh.ok_or_else(|| {
                    err("chamfering the part's edges needs its model".to_string())
                })?;
                if !three || index != 0.0 {
                    return Err(err(
                        "chamfering the part's edges in 3D is for a vise setup".to_string()
                    ));
                }
                let c = cutter_for(o.tool, tool.shape)?;
                let dc = index_cache::dc3(mesh, None, c);
                strategy::edges::part_chamfer(b, mesh, &dc, half, safe_r, o).map_err(err)?;
            }
            Operation::Chamfer(o) => {
                let half = match tool.shape {
                    ToolShape::Vbit { angle, .. } => (angle / 2.0).to_radians(),
                    _ => unreachable!("checked above"),
                };
                strategy::edges::chamfer(b, half, sb, safe_r, o).map_err(err)?
            }
            Operation::ThreadMill(o) => {
                t3_thread_mill(cx, ctx, b, o, sb, index)?;
            }
            Operation::AdaptiveFinish(o) => {
                t3_adaptive_finish(cx, ctx, b, o, sb, index)?;
            }
            // (Kiri's Trace: picked edges followed, at any heights)
            Operation::Trace(o) => {
                let tool = cutter.expect("set above");
                strategy::trace::trace(b, &tool, sb, safe_r, o).map_err(err)?
            }
            // (Kiri's Outline: the part's walls at every level, nothing picked)
            Operation::Outline(o) => {
                t3_outline(cx, ctx, b, o, sb, index, &mut block.borrow_mut())?;
            }
            Operation::Raster3d(o) | Operation::Rough3d(o) | Operation::Waterline(o) => {
                t3_raster(cx, ctx, b, o, sb, index)?;
            }
            _ => unreachable!(),
        }
        drop(guard);
        if !aware || material.is_some() {
            break;
        }
        let m = material_in_way(
            job,
            &ctx.prior,
            &b.moves[..start.0],
            &b.moves[start.0..],
            sb,
            d / 2.0,
        )
        .map_err(err)?;
        match m {
            Some(m) if highest_cut(&b.moves[start.0..]) >= m - 1e-6 => {
                b.moves.truncate(start.0);
                b.warnings.truncate(start.1);
                (b.x, b.r, b.a, b.p3) = (start.2, start.3, start.4, start.5);
                material = Some(m);
            }
            _ => break,
        }
    }
    // (past the budget: failing, nothing to smooth)
    if budget::over() {
        return Err(refuse(
            ctx.cache.as_deref_mut(),
            key,
            too_fine(&prog.name, op),
        ));
    }
    // smoothed in the machine frame, before any conversion to general moves
    if smooth_tol > 0.0 {
        let mut tail = b.moves.split_off(indexed_from);
        smoothing::smooth(&mut tail, smooth_tol, true);
        b.moves.extend(tail);
    }
    if !three {
        // back on the axis centreline before any rotary move
        b.rapid3(None, None, Some(safe_r));
        b.rapid3(None, Some(0.0), None);
        b.x = b.p3.map(|p| p[0]);
        b.r = Some(safe_r);
        // the strategy worked in the machine frame at A = index: hand the post
        // general moves (tip and tool direction in the part frame) to solve
        let tail = b.moves.split_off(indexed_from);
        b.moves.extend(general_moves(tail, indexed_start, index));
    }
    b.hold = false;
    Ok(())
}

/// What a contour clears the stock beside it with ([`strategy::contour_clear`]): its outlines, the
/// part and the vise's jaws it keeps off, and the stock as the operations before left it (or as it
/// comes, not in process).
fn clearing_of(
    cx: &OpCx,
    ctx: &mut Ctx,
    b: &Builder,
    o: &job::Contour,
    sb: &job::StockBox,
    d: f64,
    smoothing: f64,
) -> Result<strategy::contour_clear::Clearing, Error> {
    use strategy::contour_clear::{Clearing, Profile};
    let OpCx {
        job,
        prog,
        three,
        aware,
        ..
    } = *cx;
    let err = |e: String| Error::Invalid(format!("program {}: {e}", prog.name));
    let top = |t: Option<f64>| t.or(o.top).unwrap_or(sb.max[2]);
    let profiles = if o.regions.is_empty() {
        vec![Profile {
            path: o.path.clone(),
            inside: o.side == "inside",
            top: top(None),
        }]
    } else {
        o.regions
            .iter()
            .map(|r| Profile {
                path: r.path.clone(),
                inside: r.side.as_ref().unwrap_or(&o.side) == "inside",
                top: top(r.top),
            })
            .collect()
    };
    let cell = strategy::contour_clear::stock_cell(sb, d / 2.0);
    let (prior, before): (&[Vec<Move>], &[Move]) = if aware {
        (&ctx.prior, &b.moves)
    } else {
        (&[], &[])
    };
    let hm =
        cut_heightmap(job, prior, before, sb, cell, d / 2.0, "in-process stock").map_err(err)?;
    // (the walls' stock to leave: the tool wider by it)
    let cutter = Cutter::Flat { radius: d / 2.0 };
    let wider = cutter.grown(o.leave_xy).ok_or_else(|| {
        err(format!(
            "a stock to leave of {} mm on the walls",
            o.leave_xy
        ))
    })?;
    let turned = (o.index_a != 0.0).then_some(o.index_a);
    let part = if three {
        ctx.mesh
    } else {
        ctx.surface(&prog.name).ok()
    }
    .map(|m| index_cache::dc3(m, turned, wider));
    let jaws = job
        .jaws
        .filter(|&g| three && g > 0.0)
        .map(|g| (sb.min[2] + g, job.jaw_orient().clamp_axis()));
    Ok(Clearing::new(
        o, cutter, sb, profiles, part, jaws, hm, smoothing,
    ))
}

/// Engraving and V-carving: flat on a vise, wrapped round the bar, or projected onto the part
/// (`next_op`: the number of the operation after this one, which the male plug's warning names).
fn plan_engrave(
    cx: &OpCx,
    ctx: &mut Ctx,
    b: &mut Builder,
    shape: ToolShape,
    next_op: u32,
) -> Result<(), Error> {
    let OpCx {
        job,
        prog,
        op,
        cutter,
        three,
        safe_r,
        stock_box,
        ..
    } = *cx;
    use strategy::engrave as eg;
    let err = |e: String| Error::Invalid(format!("program {}: {e}", prog.name));
    // (survey item 44) projected onto the part: where the tool rests on it
    let projected = matches!(op, Operation::Engrave(o) if o.project)
        || matches!(op, Operation::Vcarve(o) if o.project);
    let drop = if projected {
        if !three {
            return Err(err("projecting onto the part is for a vise setup".into()));
        }
        let c = match cutter {
            Some(c) => c,
            None => cutter_for(op.tool(), shape).map_err(|e| err(e.to_string()))?,
        };
        let mesh = ctx.surface(&prog.name)?.clone();
        Some(strategy::three_axis::DropCutter3::new(&mesh, c))
    } else {
        None
    };
    let floor = stock_box.map_or(-1e3, |sb| sb.min[2]);
    let z_on = |x: f64, y: f64| drop.as_ref().map_or(0.0, |d| d.z_at(x, y, floor));
    let top_of = |t: Option<f64>| match stock_box {
        Some(_) if drop.is_some() => eg::Surface::Projected { z: &z_on },
        Some(sb) if three => eg::Surface::Flat {
            top: t.unwrap_or(sb.max[2]),
        },
        _ => eg::Surface::Wrapped {
            top: t.unwrap_or(job.stock.radius),
        },
    };
    // wrapped cuts start on the axis centreline from the rotary state
    if !three && b.p3.is_some_and(|p| p[1] != 0.0) {
        b.rapid3(None, None, Some(safe_r));
        b.rapid3(None, Some(0.0), None);
    }
    // (survey item 27) links that stay down: hops just over the stock's top
    let hop = |link: job::Link| match stock_box {
        Some(sb) if three && link == job::Link::StayDown => {
            Some(sb.max[2] + strategy::HOP).filter(|h| *h < safe_r)
        }
        _ => None,
    };
    match op {
        Operation::Engrave(o) => {
            eg::engrave(b, top_of(o.top), safe_r, o, hop(o.link)).map_err(err)?
        }
        Operation::Vcarve(o) => {
            let ToolShape::Vbit { angle, diameter } = shape else {
                unreachable!("checked above")
            };
            // (survey item 32) a male plug deeper than the bit's V: its shank
            // rubs the plug's walls
            if let Some(dia) = diameter.filter(|_| o.inlay == "male") {
                let v = 0.5 * dia / (angle / 2.0).to_radians().dtan();
                let deep = o.start_depth + o.max_depth;
                if deep > v + 1e-6 {
                    b.warnings.push(format!(
                        "vcarve (#{}): the male plug goes {deep:.2} mm deep (start depth and carve depth), deeper than the bit's {v:.2} mm of V: its shank would rub the plug's walls; lower the start depth or the carve depth",
                        next_op
                    ));
                }
            }
            eg::vcarve(
                b,
                top_of(o.top),
                safe_r,
                (angle / 2.0).to_radians(),
                o,
                hop(o.link),
            )
            .map_err(err)?
        }
        _ => unreachable!(),
    }
    if three {
        b.x = None;
    } else {
        b.p3 = None;
    }
    Ok(())
}

/// (Mar's impeller) Roughing on the 4th axis at several angles in turn: at each, the part turned
/// to it, the stock as the angles before left it, cleared adaptively with the tool upright; then
/// at each angle that held back, deeper, region by region.
fn plan_indexed_rough3d(
    cx: &OpCx,
    ctx: &mut Ctx,
    b: &mut Builder,
    o: &job::Raster3d,
) -> Result<(), Error> {
    let OpCx {
        job,
        prog,
        op,
        cutter,
        safe_r,
        stock_box,
        bar_x,
        op_at,
        op_total,
        ..
    } = *cx;
    let sb = *stock_box.as_ref().expect("set above");
    let err = |e: String| Error::Invalid(format!("program {}: {e}", prog.name));
    let c = cutter.expect("set above");
    let mesh = ctx.surface(&prog.name)?.clone();
    let angles = if o.indexes.is_empty() {
        // (over the part, as the browser's workers look for them: not the bar past its
        // ends the block takes in, or the two found other angles)
        let (x0, x1) = part_x(job, ctx.mesh);
        gap_angles(&mesh, c, o.index_count, x0, x1)
    } else {
        o.indexes.clone()
    };
    let cg = c.grown(o.leave_xy).ok_or_else(|| {
        err(format!(
            "stock to leave on the walls ({} mm) takes a flat or ball tool, no thinner than it",
            o.leave_xy
        ))
    })?;
    // (the bar as cut so far: the programs before simulated once, then each
    // angle's moves on top as they come)
    let picked = if o.faces.is_empty() {
        None
    } else {
        Some(face_subset(&mesh, &o.faces).map_err(err)?)
    };
    let mut bar = indexed_bar(job, &ctx.prior);
    let mut stock3d = indexed_dexel(job, &ctx.prior);
    let mut applied = 0;
    let n_angles = angles.len();
    let body = job.tool(o.tool).map(collision::ToolBody::of);
    // (two passes. First every angle as deep as the shank and the holder clear the
    // highest stock anywhere at it, as before. Then, at each angle that held it
    // back, deeper, region by region, as far as they clear the stock round them
    // as it stands, on what every angle's first pass left: cut deep at one angle,
    // what the next would have taken anyway cost the impeller-v4 4 minutes. And
    // only where it is worth the time: a region taking the stock slower than the
    // rest roughing after it would is left to it)
    let mut deep: Vec<(f64, f64)> = Vec::new();
    let mut queue: std::collections::VecDeque<(f64, Option<f64>)> =
        angles.iter().map(|&a| (a, None)).collect();
    let mut k_angle = 0;
    while let Some((index, cap)) = queue.pop_front() {
        // (and within it, angle k of m: each angle twice at most)
        plan_phase(format!(
            "planning {} ({}) [op {op_at}/{op_total}] [angle {}/{}]",
            op_name(op),
            prog.name,
            k_angle + 1,
            2 * n_angles
        ));
        k_angle += 1;
        // (each angle its own share of the work: one is a 3-axis roughing)
        budget::start(budget::OP_LIMIT);
        // (the part binned for the tool at this angle: most of an angle's time on a
        // fine part, then the cuts so far on its stock, then that stock seen from
        // here: told as they go; each angle's index made once: the deep pass and the
        // gouge check ask for it again)
        step_span(Some((0, 600)));
        let dc = index_cache::dc3(&mesh, Some(index), cg);
        step_span(None);
        let seld = picked
            .as_ref()
            .map(|s| index_cache::dc3(s, Some(index), cg));
        let cell = (c.radius() / 4.0).clamp(0.1, 0.5);
        let (hm, bots) = match stock3d.as_mut() {
            Some(dx) => indexed_stock_dexel(job, dx, &mut applied, &b.moves, &sb, cell, index),
            None => indexed_stock(job, &mut bar, &mut applied, &b.moves, &sb, cell, index)
                .map_err(err)?,
        };
        let bottom = |x: f64, y: f64| {
            let i = (((x - hm.x0) / hm.cell).max(0.0) as usize).min(hm.nx - 1);
            let j = (((y - hm.y0) / hm.cell).max(0.0) as usize).min(hm.ny - 1);
            bots[j * hm.nx + i]
        };
        let mut oi = o.clone();
        oi.index_a = index;
        oi.pattern = "adaptive".into();
        // (Mar's impeller on a 24 mm bar, roughed at each angle to Z 0 with a
        // 3.175 x 12 tool: its holder, 17 mm up the tool, went 6.7 mm into the bar
        // round the pocket, 6845 moves) the first pass: no deeper than the flutes
        // reach (and the holder clears) from the highest stock at this angle, by
        // twice the near-miss margin
        let (reach, material) = match cap {
            None => {
                if let Some(body) = body {
                    let top =
                        hm.z.iter()
                            .copied()
                            .filter(|z| z.is_finite())
                            .fold(f64::NEG_INFINITY, f64::max);
                    let lowest =
                        top - body.stickout.min(body.flute_length) + 2.0 * collision::NEAR_MISS;
                    if top.is_finite() && oi.floor < lowest {
                        oi.floor = lowest;
                        deep.push((index, lowest));
                    }
                }
                (None, None)
            }
            // the deep pass: below the cap, region by region
            Some(cap) => {
                let reach = body.map(|body| {
                    let mut parts = vec![(body.holder_radius, body.stickout)];
                    if body.flute_length < body.stickout {
                        parts.push((body.shank_radius, body.flute_length));
                    }
                    strategy::three_axis::Reach {
                        parts,
                        clear: 2.0 * collision::NEAR_MISS,
                        min_rate: DEEP_RATE.with(|r| r.get()).unwrap_or(DEEP_MIN_RATE),
                    }
                });
                (reach, Some(cap))
            }
        };
        let indexed_from = b.moves.len();
        // (planned in the machine frame, rewritten below: told once it is)
        b.hold = true;
        let before = (b.x, b.r, b.a, b.p3);
        let indexed_start = [b.x.unwrap_or(sb.min[0]), 0.0, safe_r];
        b.rapid_r(safe_r);
        b.rapid(None, None, Some(index));
        b.p3 = Some(indexed_start);
        let turned_at = b.moves.len();
        let warned = b.warnings.len();
        let deep_pass = cap.is_some();
        let reach_guard = strategy::three_axis::ReachGuard::set(reach);
        {
            let _below = strategy::three_axis::MaterialGuard::set(material);
            strategy::three_axis::adaptive_rough(
                b,
                &dc,
                &|x, y| hm.at(x, y),
                &bottom,
                &sb,
                bar_x,
                safe_r,
                &oi,
                None,
                seld.as_deref(),
                None,
                job::JawOrient::default(),
                None,
            )
            .map_err(err)?;
        }
        let (kept_from, lowest, slow) = reach_guard.left();
        drop(reach_guard);
        let mut said: Option<String> = None;
        if deep_pass && (kept_from > 0 || slow > 0) {
            if let Some(body) = body {
                let what = if body.flute_length < body.stickout {
                    format!(
                        "the shank, above T{}'s {:.1} mm of flutes,",
                        o.tool, body.flute_length
                    )
                } else {
                    format!("the holder, {:.1} mm up T{},", body.stickout, o.tool)
                };
                let reached = if lowest.is_finite() {
                    format!(" (down to Z {lowest:.2} where it clears)")
                } else {
                    String::new()
                };
                let slow_said = if slow > 0 {
                    format!("; {slow} region(s) left as quicker for the rest roughing")
                } else {
                    String::new()
                };
                said = Some(format!(
                    "indexed roughing at A {index:.1}: below Z {:.2} only where {what} keeps {:.1} mm from the stock round it{reached}{slow_said}; the rest is left for the operations after",
                    cap.unwrap_or(0.0),
                    2.0 * collision::NEAR_MISS
                ));
            }
        }
        if budget::over() {
            break;
        }
        // (a deep pass with nothing to cut: not even its turn of A)
        let cut_any = b.moves[turned_at..]
            .iter()
            .any(|m| matches!(m, Move::Line3 { .. }));
        if deep_pass && !cut_any {
            // (what it left said all the same; its own warnings, of moves gone, not)
            b.moves.truncate(indexed_from);
            b.hold = false;
            b.warnings.truncate(warned);
            b.warnings.extend(said);
            (b.x, b.r, b.a, b.p3) = before;
            if queue.is_empty() && !deep.is_empty() {
                queue.extend(deep.drain(..).map(|(a, cap)| (a, Some(cap))));
            }
            continue;
        }
        b.warnings.extend(said);
        b.rapid3(None, None, Some(safe_r));
        b.rapid3(None, Some(0.0), None);
        b.x = b.p3.map(|p| p[0]);
        b.r = Some(safe_r);
        let tail = b.moves.split_off(indexed_from);
        b.moves.extend(general_moves(tail, indexed_start, index));
        // (each angle's cuts drawn as soon as it is done)
        b.hold = false;
        b.tell(None, true);
        // (the first pass done at every angle: the deep one, angle by angle)
        if queue.is_empty() && !deep_pass {
            queue.extend(deep.drain(..).map(|(a, cap)| (a, Some(cap))));
        }
    }
    Ok(())
}

/// A custom toolpath or an imported .nc (`op_start`: where the operation's moves start in `b`):
/// the tool the program left in hand, which the next operation changes from.
fn plan_custom(cx: &OpCx, b: &mut Builder, o: &job::Custom, op_start: usize) -> Result<u32, Error> {
    let OpCx {
        job,
        prog,
        op,
        number,
        three,
        safe_r,
        ..
    } = *cx;
    let err = |e: String| Error::Invalid(format!("program {}: {e}", prog.name));
    let plan_from = b.moves.len();
    let known: Vec<u32> = job.tools.iter().map(|t| t.number).collect();
    let by_tool = matches!(op, Operation::ImportNc(_)).then(|| strategy::custom::ByTool {
        start: number,
        known: &known,
        rpm: job.spindle_rpm,
    });
    let (own, hand) =
        strategy::custom::plan_by_tool(b, o, three, safe_r, by_tool.as_ref()).map_err(err)?;
    // (verbatim: its own lines posted for its moves; see post)
    if let Some((lines, at)) = own {
        // (each move's line: counted from the move after the operation's marker)
        let marker = b.moves[..op_start]
            .iter()
            .rposition(|m| matches!(m, Move::Operation { .. }));
        if let Some(k) = marker {
            let mut from_marker = vec![0; plan_from.saturating_sub(k + 1)];
            from_marker.extend(at);
            if let Move::Operation {
                verbatim,
                verbatim_at,
                ..
            } = &mut b.moves[k]
            {
                *verbatim = Some(Box::new(lines));
                *verbatim_at = Some(Box::new(from_marker));
            }
        }
    }
    if three {
        b.x = None;
    } else {
        b.p3 = None;
    }
    Ok(hand)
}

/// Rotary wall finishing: waterlines on the walls, over the axis, off it (facing the walls), or
/// with the side of a flat end mill (`flank`).
fn plan_rotary_wall(
    cx: &OpCx,
    ctx: &mut Ctx,
    b: &mut Builder,
    o: &job::RotaryWall,
) -> Result<(), Error> {
    let OpCx {
        job,
        prog,
        tool,
        number,
        cutter,
        safe_r,
        op_id,
        shape_op,
        ..
    } = *cx;
    let wrong = |needs| wrong_shape(prog, number, shape_op, needs);
    let mesh = ctx.surface(&prog.name)?;
    let c = grown_for(cutter.expect("set above"), o.leave_axial, &prog.name)?;
    // (the picks, and the rest of the part beside them: their walls only, the tool on
    // them alone, see faces_and_beside)
    let (sel, beside) = if o.faces.is_empty() {
        (None, None)
    } else {
        let (s, b) = faces_and_beside(mesh, &o.faces, 2.0 * c.radius() + 0.5)
            .map_err(|e| Error::Invalid(format!("program {}: {e}", prog.name)))?;
        (Some(s), Some(b))
    };
    let reach = if o.y_offset != 0.0 || o.follow_walls {
        o.y_offset.abs()
    } else {
        0.0
    };
    let on = sel.as_ref().map(|s| index_cache::rotary(s, c, reach));
    let by = beside.as_ref().map(|s| index_cache::rotary(s, c, reach));
    // (the part's winding, for the ball's side: see SideClear)
    let walls = sel
        .as_ref()
        .zip(beside.as_ref())
        .map(|(picked, beside)| strategy::Beside {
            beside,
            picked,
            out: left3d::check_mesh(mesh).faces_out(),
        });
    if o.flank {
        // (survey item 26: the walls cut with the side of a flat end mill)
        let Cutter::Flat { radius } = cutter.expect("set above") else {
            return Err(wrong("flat"));
        };
        // (the part's drop for the tool with the stock to leave: no pose stands into it)
        let od = index_cache::offset(
            mesh,
            Cutter::Flat {
                radius: radius + o.leave_radial.max(0.0),
            },
        );
        let rep = strategy::rotary_flank(b, mesh, &od, radius, safe_r, o)
            .map_err(|e| Error::Invalid(format!("program {}: {e}", prog.name)))?;
        if rep.shortened > 0 {
            b.warnings.push(format!(
                "flank cutting: {} wall(s) cut short where the tool would run into the part beyond them (the disc or hub at their ends, or another wall): up to {:.1} mm along X left uncut",
                rep.shortened, rep.cut_short_mm
            ));
        }
        if rep.skipped > 0 {
            b.warnings.push(format!(
                "flank cutting: {} wall(s) left uncut: the tool runs into the part beyond them all along (a smaller tool, or the waterlines)",
                rep.skipped
            ));
        }
        if rep.off_line > o.tolerance.max(0.01) {
            b.warnings.push(format!(
                "flank cutting: a wall is up to {:.3} mm off a straight line from its foot to its top (not ruled across the axis): the side of the tool keeps clear of it, leaving up to that much",
                rep.off_line
            ));
        }
        if rep.twist_left > o.tolerance.max(0.025) {
            b.warnings.push(format!(
                "flank cutting: the walls twist under the tool's diameter: it stays up to {:.3} mm off them there (a smaller tool, or the waterlines, leave less)",
                rep.twist_left
            ));
        }
        let tb = collision::ToolBody::of(tool);
        if rep.flute_needed > tb.flute_length + 1e-6 {
            b.warnings.push(format!(
                "flank cutting: the walls need {:.1} mm of flute and the tool has {:.1} mm",
                rep.flute_needed, tb.flute_length
            ));
        }
        Ok(0.0)
    } else if o.y_offset != 0.0 || o.follow_walls {
        // (the tool upright off the axis: the drop along its own line; facing the
        // walls, as far as Y may go)
        let most = if o.follow_walls {
            o.y_offset.abs().max(0.8 * mesh.max_radius())
        } else {
            o.y_offset.abs()
        };
        // (the passes found with the drop at the offset; the poses that turn, with one
        // that reaches as far as they go)
        let dc = index_cache::rotary(mesh, c, o.y_offset.abs());
        let far = o.follow_walls.then(|| (mesh, index_cache::offset(mesh, c)));
        let f = far.as_ref().map(|(m, d)| (*m, &**d));
        // (the shank and the holder kept clear of the part, as rotary adaptive
        // finishing's: each a flat cylinder of its radius from where it starts)
        // (and of the stock the operations before left on it: the full-size
        // impeller's 234 shank hits, every one in the 0.3 and 0.6 mm its roughings
        // left on the blades beside the face cut, none deeper: each cylinder that
        // much wider, and starting that much lower)
        let left = prior_left(job, op_id);
        let tb = collision::ToolBody::of(tool);
        let parts = || {
            [
                (tb.shank_radius, tb.flute_length.max(tb.neck_length)),
                (tb.holder_radius, tb.stickout),
            ]
            .into_iter()
            .filter(|&(r, h)| r > 0.0 && h > 0.0)
            .map(move |(r, h)| (r + left, (h - left).max(0.0)))
        };
        let grow = strategy::body_grow(mesh.max_radius(), strategy::x_sample(o));
        let body: Vec<(std::rc::Rc<DropCutter>, f64)> = parts()
            .map(|(r, h)| {
                let d = index_cache::rotary(
                    mesh,
                    Cutter::Flat { radius: r + grow },
                    o.y_offset.abs(),
                );
                (d, h)
            })
            .collect();
        let far_body: Vec<(std::rc::Rc<OffsetDrop>, f64)> = if o.follow_walls {
            parts()
                .map(|(r, h)| {
                    (index_cache::offset(mesh, Cutter::Flat { radius: r }), h)
                })
                .collect()
        } else {
            Vec::new()
        };
        let body_r: Vec<(&DropCutter, f64)> =
            body.iter().map(|(d, h)| (&**d, *h)).collect();
        let far_body_r: Vec<(&OffsetDrop, f64)> =
            far_body.iter().map(|(d, h)| (&**d, *h)).collect();
        let from = b.moves.len();
        strategy::rotary_wall_offset(
            b,
            &dc,
            on.as_deref()
                .zip(by.as_deref())
                .zip(walls.as_ref())
                .map(|((s, b), m)| (s, b, m)),
            safe_r,
            o,
            f,
            most,
            &body_r,
            &far_body_r,
            mesh.max_radius(),
        )
        .inspect(|_| {
            let own = cutter.expect("set above");
            guard_pose_descents(
                job,
                &ctx.prior,
                &mut b.moves,
                from,
                own,
                o.plunge_feed,
            );
        })
    } else {
        let dc = index_cache::rotary(mesh, c, 0.0);
        strategy::rotary_wall(
            b,
            &dc,
            on.as_deref()
                .zip(by.as_deref())
                .zip(walls.as_ref())
                .map(|((s, b), m)| (s, b, m)),
            safe_r,
            o,
        )
    }
    .map_err(|e| Error::Invalid(format!("program {}: {e}", prog.name)))?;
    Ok(())
}

/// Rotary adaptive finishing: the surface round the bar to one scallop height, the shank and the
/// holder kept clear of the part.
fn plan_rotary_adaptive_finish(
    cx: &OpCx,
    ctx: &mut Ctx,
    b: &mut Builder,
    o: &job::RotaryAdaptiveFinish,
) -> Result<(), Error> {
    let OpCx {
        job,
        prog,
        tool,
        number,
        cutter,
        safe_r,
        shape_op,
        ..
    } = *cx;
    let wrong = |needs| wrong_shape(prog, number, shape_op, needs);
    let err = |e: String| Error::Invalid(format!("program {}: {e}", prog.name));
    // the bar as the operations before left it: rapids go just over it
    let (x0, x1) = (
        o.x_range[0].min(o.x_range[1]),
        o.x_range[0].max(o.x_range[1]),
    );
    let reach = 2.0 * cutter.expect("set above").radius() + 1.0;
    let left = bar_after_on(
        job,
        &ctx.prior,
        &b.moves,
        sim::Grid::new(x0 - reach, x1 + reach, 0.25, 360),
    );
    let mesh = ctx.surface(&prog.name)?;
    let own = cutter.expect("set above");
    let c = grown_for(own, o.leave_axial, &prog.name)?;
    let ball = match own {
        Cutter::Ball { radius } => radius,
        Cutter::TaperedBall { tip_radius, .. } => tip_radius,
        _ => return Err(wrong("ball or tapered_ball")),
    };
    if let Some(y) = o.y_offset.filter(|y| y.abs() > ball + 1e-9) {
        return Err(err(format!(
            "a Y offset of {y} mm is more than the ball's radius ({ball} mm)"
        )));
    }
    let mut o = o.clone();
    let (sel, beside) = if o.faces.is_empty() {
        (None, None)
    } else {
        let (s, b) = faces_and_beside(mesh, &o.faces, 2.0 * c.radius() + 0.5).map_err(err)?;
        (Some(s), Some(b))
    };
    if let Some((lo, hi)) = sel.as_ref().and_then(Mesh::bounds) {
        // the passes need cover only the faces, and the tool beside them
        let r = c.radius();
        o.x_range = [
            o.x_range[0].min(o.x_range[1]).max(lo[0] - r),
            o.x_range[0].max(o.x_range[1]).min(hi[0] + r),
        ];
    }
    // the feed and the splits the tool's finish profile gives
    let profile = tool.finish.as_deref().filter(|_| !o.no_profile);
    if let Some(p) = profile {
        let at = p.point(o.finish, 1.0);
        o.feed = p.feed_for(at.feed, o.feed, job.spindle_rpm as f64);
        (o.slope_shallow, o.slope_steep) = p.splits(o.slope_shallow, o.slope_steep);
    }
    // how fast A turns on the machine, where it is one of ours
    // (and how fast it rapids: slower than it cuts on the Z1, 1,800 against 21,600)
    let machine = job.machine.as_deref().and_then(profiles::builtin_machine);
    let a_rate = machine
        .as_ref()
        .and_then(|m| m.kinematics.rotary.first().and_then(|a| a.max_feed))
        .unwrap_or(f64::INFINITY);
    // (as the estimate has it, its defaults too: planner and estimate agree)
    let a_rapid = machine
        .as_ref()
        .map_or(21_600.0, |m| estimate::Dynamics::from_profile(m).rapid[3]);
    let dc = index_cache::rotary(mesh, c, 0.0);
    let seld = sel.as_ref().map(|s| index_cache::rotary(s, c, 0.0));
    let besided = beside.as_ref().map(|s| index_cache::rotary(s, c, 0.0));
    // (the tool as it is, not wider by the axial stock to leave)
    let y = o.y_offset.map_or(ball, f64::abs);
    let offset = (y > 0.0).then(|| index_cache::rotary(mesh, own, y));
    // (Mar: the shank and the holder checked against the blades when the tool leans
    // off the axis) each as a flat cylinder of its radius, from where it starts
    let tb = collision::ToolBody::of(tool);
    let parts: Vec<(std::rc::Rc<DropCutter>, f64)> = if y > 0.0 {
        [
            (tb.shank_radius, tb.flute_length.max(tb.neck_length)),
            (tb.holder_radius, tb.stickout),
        ]
        .into_iter()
        .filter(|&(r, h)| r > 0.0 && h > 0.0)
        .map(|(r, h)| (index_cache::rotary(mesh, Cutter::Flat { radius: r }, y), h))
        .collect()
    } else {
        Vec::new()
    };
    let body: Vec<(&DropCutter, f64)> = parts.iter().map(|(d, h)| (&**d, *h)).collect();
    // (the walls faced: the tool turned, dropped along its line wherever it is)
    let far = o.follow_walls.then(|| index_cache::offset(mesh, own));
    // (and the shank and the holder, the tool turned to face them: as far as they stay
    // clear too)
    let far_parts: Vec<(std::rc::Rc<OffsetDrop>, f64)> = if o.follow_walls {
        [
            (tb.shank_radius, tb.flute_length.max(tb.neck_length)),
            (tb.holder_radius, tb.stickout),
        ]
        .into_iter()
        .filter(|&(r, h)| r > 0.0 && h > 0.0)
        .map(|(r, h)| (index_cache::offset(mesh, Cutter::Flat { radius: r }), h))
        .collect()
    } else {
        Vec::new()
    };
    let far_body: Vec<(&OffsetDrop, f64)> = far_parts.iter().map(|(d, h)| (&**d, *h)).collect();
    // (what a low link must keep the shank and the holder over: each one's radius,
    // and how far above the tip it starts)
    let reach: Vec<(f64, f64)> = [
        (tb.shank_radius, tb.flute_length.max(tb.neck_length)),
        (tb.holder_radius, tb.stickout),
    ]
    .into_iter()
    .filter(|&(r, h)| r > 0.0 && h > 0.0)
    .collect();
    let sum = strategy::adaptive_finish::plan_bar(
        b,
        &dc,
        seld.as_deref().zip(besided.as_deref()),
        offset.as_deref(),
        &body,
        far.as_deref().map(|d| (mesh, d)),
        &far_body,
        ball,
        Some(&left),
        mesh.max_radius(),
        job.stock.radius,
        safe_r,
        (a_rate, a_rapid),
        &reach,
        &o,
        profile,
    )
    .map_err(err)?;
    if sum == Default::default() && !budget::over() {
        b.warnings
            .push("rotary adaptive finishing: nothing to cut in its area".to_string());
    }
    Ok(())
}

/// Rotary deburring: the part's edges with a V-bit, the shank and the holder clear of the part and
/// of the stock the operations before left.
fn plan_rotary_deburr(
    cx: &OpCx,
    ctx: &mut Ctx,
    b: &mut Builder,
    o: &job::RotaryDeburr,
) -> Result<(), Error> {
    let OpCx {
        job,
        prog,
        tool,
        cutter,
        safe_r,
        ..
    } = *cx;
    // the shank and the holder over the tip, dropped on the part as flat cylinders,
    // and the stock as the operations before left it (a radial map), under each:
    // clear of both by more than a near miss
    let body = collision::ToolBody::of(tool);
    let (x0, x1) = (
        o.x_range[0].min(o.x_range[1]),
        o.x_range[0].max(o.x_range[1]),
    );
    let reach = body.holder_radius.max(body.shank_radius) + 1.0;
    let left = bar_after(job, &ctx.prior, &b.moves, x0 - reach, x1 + reach);
    let mesh = ctx.surface(&prog.name)?;
    let dc = index_cache::rotary(mesh, cutter.expect("set above"), 0.0);
    // (each as the near-miss check has it: fatter by a near miss)
    let (rs, rh) = (
        body.shank_radius + collision::NEAR_MISS,
        body.holder_radius + collision::NEAR_MISS,
    );
    let shank = index_cache::rotary(mesh, Cutter::Flat { radius: rs }, 0.0);
    let holder = index_cache::rotary(mesh, Cutter::Flat { radius: rh }, 0.0);
    let stock_under = |x: f64, a: f64, rad: f64, at_r: f64| -> f64 {
        let g = left.grid;
        let half = (rad / at_r.max(1.0)).min(std::f64::consts::PI).to_degrees();
        let mut top = 0.0f64;
        for i in 0..g.nx {
            if (g.x(i) - x).abs() > rad {
                continue;
            }
            for j in 0..g.na {
                let aj = j as f64 * 360.0 / g.na as f64;
                let d = (aj - a).rem_euclid(360.0);
                if d.min(360.0 - d) <= half {
                    top = top.max(left.r[i * g.na + j] as f64);
                }
            }
        }
        top
    };
    let m = 2.0 * collision::NEAR_MISS;
    let clear = |x: f64, a: f64, tip: f64| {
        let (s_at, h_at) = (tip + body.flute_length, tip + body.stickout);
        shank.radius_at(x, a, 0.0).max(stock_under(x, a, rs, s_at)) <= s_at - m
            && holder.radius_at(x, a, 0.0).max(stock_under(x, a, rh, h_at)) <= h_at - m
    };
    // (Mar: "It doesn't look like wall stays on the picked surfaces": the picks of a
    // deburr were dropped too) the edges of the faces picked
    let picked = if o.faces.is_empty() {
        None
    } else {
        Some(
            face_mask(mesh, &o.faces)
                .map_err(|e| Error::Invalid(format!("program {}: {e}", prog.name)))?,
        )
    };
    strategy::rotary_deburr(b, mesh, picked.as_deref(), &dc, &clear, safe_r, o)
        .map_err(|e| Error::Invalid(format!("program {}: {e}", prog.name)))?;
    Ok(())
}

/// A rotary pocket, from the bar or (`rest`) the stock the operations before left.
fn plan_rotary_pocket(
    cx: &OpCx,
    ctx: &mut Ctx,
    b: &mut Builder,
    o: &job::RotaryPocket,
) -> Result<(), Error> {
    let OpCx {
        job,
        prog,
        cutter,
        safe_r,
        ..
    } = *cx;
    let mesh = ctx.surface(&prog.name)?;
    let dc = index_cache::rotary(mesh, cutter.expect("set above"), 0.0);
    // (its picks were dropped, as rotary wall finishing's were: Mar, "It doesn't look
    // like wall stays on the picked surfaces") the pocket over the faces picked
    let sel = if o.faces.is_empty() {
        None
    } else {
        let (s, _) = faces_and_beside(mesh, &o.faces, 0.0)
            .map_err(|e| Error::Invalid(format!("program {}: {e}", prog.name)))?;
        Some(index_cache::rotary(&s, cutter.expect("set above"), 0.0))
    };
    strategy::rotary_pocket_check(dc.cutter().radius(), o)
        .map_err(|e| Error::Invalid(format!("program {}: {e}", prog.name)))?;
    // the stock: the bar (or the piece carried in), or with `rest` as the
    // operations before (and this program so far) left it, in 3D
    let rest3d = if o.rest {
        indexed_dexel(job, &ctx.prior).map(|mut dx| {
            let segs: Vec<sim::Segment> = sim::segments(&[bar_toolpath(job, &b.moves)])
                .into_iter()
                .filter(|s| !s.rapid)
                .collect();
            dexel::replay(&mut dx, &segs, &|t| tool_solid(job, t), 0.25, 0.0);
            dx
        })
    } else {
        None
    };
    let (x0, x1) = (
        o.x_range[0].min(o.x_range[1]),
        o.x_range[0].max(o.x_range[1]),
    );
    let bar = (!o.rest || rest3d.is_none()).then(|| bar_after(job, &[], &[], x0, x1));
    let top = |x: f64, a: f64| -> f64 {
        if let Some(dx) = &rest3d {
            return dx
                .radial_top(x, 90.0 - a, job.stock.radius + 0.5, 0.1)
                .max(0.0);
        }
        let m = bar.as_ref().expect("one of the two");
        let g = m.grid;
        let i = (((x - g.x0) / g.dx).round().max(0.0) as usize).min(g.nx - 1);
        let j = ((a.rem_euclid(360.0) / 360.0 * g.na as f64).round() as usize) % g.na;
        m.r[i * g.na + j] as f64
    };
    let rep = strategy::rotary_pocket(b, &dc, sel.as_deref(), &top, safe_r, o)
        .map_err(|e| Error::Invalid(format!("program {}: {e}", prog.name)))?;
    if rep.plunges > 0 {
        b.warnings.push(format!(
            "rotary pocket: {} plunge(s) straight into the material (no room for a helix)",
            rep.plunges
        ));
    }
    Ok(())
}

/// Rotary flowline: passes that follow the part's walls, over the axis or on the blades' sides.
fn plan_rotary_flowline(
    cx: &OpCx,
    ctx: &mut Ctx,
    b: &mut Builder,
    o: &job::RotaryFlowline,
) -> Result<(), Error> {
    let OpCx {
        job,
        prog,
        cutter,
        safe_r,
        ..
    } = *cx;
    let mesh = ctx.surface(&prog.name)?;
    let c = grown_for(cutter.expect("set above"), o.leave_axial, &prog.name)?;
    // (the picks, and the rest of the part beside them: on the picks only, not over
    // their edge, see faces_and_beside)
    let (sel, beside) = if o.faces.is_empty() {
        (None, None)
    } else {
        let (s, b) = faces_and_beside(mesh, &o.faces, 2.0 * c.radius() + 0.5)
            .map_err(|e| Error::Invalid(format!("program {}: {e}", prog.name)))?;
        (Some(s), Some(b))
    };
    // (Mar: rest finishing after a flowline with a bigger ball) where that ball rests
    let big = if o.rest_tool > 0 {
        let t = job.tool(o.rest_tool).ok_or_else(|| {
            Error::Invalid(format!(
                "program {}: rest_tool {}: the project has no such tool",
                prog.name, o.rest_tool
            ))
        })?;
        Some(cutter_for(o.rest_tool, t.shape)?)
    } else {
        None
    };
    if sel.is_some() && left3d::check_mesh(mesh).unsound() {
        b.warnings.push(
            "rotary flowline: the part's mesh is open, wound inconsistently or inside out; the picks' sides may be misjudged (repair the model)"
                .into(),
        );
    }
    if big.is_some() && o.sides != job::FlowSides::OverAxis {
        b.warnings.push(
            "rotary flowline: rest finishing works over the axis only; the blade sides are finished all over"
                .into(),
        );
    }
    if o.passes != job::FlowPasses::Angle && sel.is_none() {
        b.warnings.push(
            "rotary flowline: morph and geodesic passes run on picked faces; with none picked, the passes go by angle"
                .into(),
        );
    }
    if let (true, Some(s)) = (o.passes != job::FlowPasses::Angle, sel.as_ref()) {
        strategy::field_finish(b, mesh, s, c, safe_r, o)
    } else if o.sides == job::FlowSides::OverAxis {
        // (over the axis the tool is at Y 0 all along)
        let [lo, hi] = o.y_lim();
        if lo > 1e-9 || hi < -1e-9 {
            return Err(Error::Invalid(format!(
                "program {}: rotary flowline over the axis runs at Y 0, outside its Y range [{lo}, {hi}]: take 0 in, or set Blade sides",
                prog.name
            )));
        }
        let on = sel.as_ref().map(|s| index_cache::rotary(s, c, 0.0));
        let by = beside.as_ref().map(|s| index_cache::rotary(s, c, 0.0));
        let dc = index_cache::rotary(mesh, c, 0.0);
        let big = big.map(|g| index_cache::rotary(mesh, g, 0.0));
        let walls = sel
            .as_ref()
            .zip(beside.as_ref())
            .map(|(picked, beside)| strategy::Beside {
                beside,
                picked,
                out: left3d::check_mesh(mesh).faces_out(),
            });
        strategy::rotary_flowline(
            b,
            &dc,
            on.as_deref()
                .zip(by.as_deref())
                .zip(walls.as_ref())
                .map(|((s, b), m)| (s, b, m)),
            big.as_deref(),
            safe_r,
            o,
        )
    } else {
        strategy::rotary_flowline_sides(
            b,
            mesh,
            sel.as_ref().zip(beside.as_ref()),
            c,
            safe_r,
            o,
        )
    }
    .map_err(|e| Error::Invalid(format!("program {}: {e}", prog.name)))?;
    Ok(())
}

/// Rotary parallel finishing, on the picks or all over, the ball off the axis in Y when asked.
fn plan_rotary_parallel(
    cx: &OpCx,
    ctx: &mut Ctx,
    b: &mut Builder,
    o: &job::RotaryFinish,
) -> Result<(), Error> {
    let OpCx {
        prog,
        cutter,
        safe_r,
        ..
    } = *cx;
    let mesh = ctx.surface(&prog.name)?;
    // (its axial stock to leave: the tool wider by it)
    let c = grown_for(cutter.expect("set above"), o.leave_axial, &prog.name)?;
    let dc = index_cache::rotary(mesh, c, 0.0);
    let sel = if o.faces.is_empty() {
        None
    } else {
        let sub = face_subset(mesh, &o.faces)
            .map_err(|e| Error::Invalid(format!("program {}: {e}", prog.name)))?;
        Some(index_cache::rotary(&sub, c, 0.0))
    };
    // (the rest of the part beside the picks: the ball's side kept clear of it)
    let beside_meshes = if o.faces.is_empty() || strategy::side_ball(c).is_none() {
        None
    } else {
        Some(
            faces_and_beside(mesh, &o.faces, 2.0 * c.radius() + 0.5)
                .map_err(|e| Error::Invalid(format!("program {}: {e}", prog.name)))?,
        )
    };
    // (the part's winding, for the ball's side: see SideClear)
    let beside = beside_meshes
        .as_ref()
        .map(|(picked, beside)| strategy::Beside {
            beside,
            picked,
            out: left3d::check_mesh(mesh).faces_out(),
        });
    // (survey item 2) which triangles are picked: for on_faces_by = "contact", and
    // (review item C5) for two_sided_tolerance's splits, only on the picks alone
    let picked = if o.faces.is_empty() || (o.on_faces_by != "contact" && !o.two_sided_tolerance) {
        None
    } else {
        Some(
            face_mask(mesh, &o.faces)
                .map_err(|e| Error::Invalid(format!("program {}: {e}", prog.name)))?,
        )
    };
    // (rotary parallel's tool offset in Y: a ball's, at most its radius; planned
    // over the axis, the post puts it off it)
    // (the tool's own ball: the planning's is wider by the axial stock to leave)
    let offset = match (o.y_offset, cutter.expect("set above")) {
        (0.0, _) => None,
        (y, Cutter::Ball { radius }) if y.abs() <= radius + 1e-9 => Some((y, radius)),
        (y, Cutter::Ball { radius }) => {
            return Err(Error::Invalid(format!(
                "program {}: a Y offset of {y} mm is more than the ball's radius ({radius} mm)",
                prog.name
            )))
        }
        _ => {
            return Err(Error::Invalid(format!(
                "program {}: a Y offset needs a ball tool",
                prog.name
            )))
        }
    };
    if let Some((y, ball_r)) = offset {
        b.rapid_r(safe_r);
        b.moves.push(Move::YOffset { y, ball_r });
    }
    strategy::rotary_finish_picked(
        b,
        &dc,
        sel.as_deref(),
        picked.as_deref(),
        beside.as_ref(),
        mesh.max_radius(),
        safe_r,
        o,
    )
    .map_err(|e| Error::Invalid(format!("program {}: {e}", prog.name)))?;
    if let Some((_, ball_r)) = offset {
        b.rapid_r(safe_r);
        b.moves.push(Move::YOffset { y: 0.0, ball_r });
    }
    Ok(())
}

/// Rotary roughing, from the bar or (`rest`) the stock the operations before left.
fn plan_rotary_rough(
    cx: &OpCx,
    ctx: &mut Ctx,
    b: &mut Builder,
    o: &job::RotaryRough,
) -> Result<(), Error> {
    let OpCx {
        job,
        prog,
        tool,
        cutter,
        safe_r,
        ..
    } = *cx;
    // (Mar's impeller: the hub under the blades, which no index of the roughing
    // reached) rest roughing: the bar as the operations before left it, simulated
    // (in 3D: the radial map kept what the indexed roughing took from the side,
    // and the rest went round air for 4 h)
    let rest3d = if o.rest {
        indexed_dexel(job, &ctx.prior).map(|mut dx| {
            let segs: Vec<sim::Segment> = sim::segments(&[bar_toolpath(job, &b.moves)])
                .into_iter()
                .filter(|s| !s.rapid)
                .collect();
            dexel::replay(&mut dx, &segs, &|t| tool_solid(job, t), 0.25, 0.0);
            dx
        })
    } else {
        None
    };
    let rest_bar: Option<sim::RadialMap> = None;
    let mesh = ctx.surface(&prog.name)?;
    let c = grown_for(cutter.expect("set above"), o.leave_axial, &prog.name)?;
    let dc = index_cache::rotary(mesh, c, 0.0);
    // a bar carried from an earlier setup: where it is turned down already
    let column = rest_bar
        .as_ref()
        .or(job.carried.as_deref().and_then(|c| match c {
            carry::Carried::Bar(m) => Some(m),
            _ => None,
        }));
    let tops: Option<Vec<f64>> = column.map(|m| {
        (0..m.grid.nx)
            .map(|i| {
                m.r[i * m.grid.na..(i + 1) * m.grid.na]
                    .iter()
                    .fold(0.0f32, |a, &b| a.max(b)) as f64
            })
            .collect()
    });
    // (Mar's impeller: its part and its range lay in front of the bar, X 0..43 with
    // the bar X -63..0; every layer from the bar's radius cut air for 28 h) only
    // where the bar is, the tool's width reaching it: none in front of its face
    // or past its back
    let tr = match tool.shape {
        ToolShape::Flat { diameter } | ToolShape::Ball { diameter } => diameter / 2.0,
        ToolShape::Vbit { diameter, .. } => diameter.unwrap_or(0.0) / 2.0,
        ToolShape::TaperedBall { diameter, .. } => diameter / 2.0,
    };
    let (back, front) = match column {
        Some(m) => (m.grid.x0, m.grid.x0 + m.grid.nx as f64 * m.grid.dx),
        None => (-job.stock.length, 0.0),
    };
    let on_bar = |x: f64| x - tr <= front + 1e-9 && x + tr >= back - 1e-9;
    // (and said: the part where there is no bar)
    if let Some((lo, hi)) = mesh.bounds() {
        let bar = if column.is_some() {
            (-job.stock.length, 0.0)
        } else {
            (back, front)
        };
        if hi[0] > bar.1 + 1.0 || lo[0] < bar.0 - 1.0 {
            let w = format!(
                "the part lies outside the stock: X {:.1}..{:.1} against the bar's X {:.1}..{:.1}; nothing is cut where there is no bar; its Part has Center on axis and Flush to front",
                lo[0], hi[0], bar.0, bar.1
            );
            if !b.warnings.contains(&w) {
                b.warnings.push(w);
            }
        }
    }
    // (rest roughing in 3D: the stock's top round the axis at each X, a quarter mm
    // apart, from 36 angles)
    let rest_tops: Option<(f64, Vec<f64>)> = rest3d.as_ref().map(|dx| {
        let (x0, x1) = (
            o.x_range[0].min(o.x_range[1]) - tr,
            o.x_range[0].max(o.x_range[1]) + tr,
        );
        let n = ((x1 - x0) / 0.25).ceil() as usize + 1;
        let tops = (0..n)
            .map(|i| {
                let x = x0 + i as f64 * 0.25;
                (0..36)
                    .map(|k| dx.radial_top(x, k as f64 * 10.0, job.stock.radius + 0.5, 0.1))
                    .fold(0.0f64, f64::max)
            })
            .collect();
        (x0, tops)
    });
    let stock_at = |x: f64| {
        if !on_bar(x) {
            return 0.0;
        }
        if let Some((x0, t)) = &rest_tops {
            let i = (((x - x0) / 0.25).round().max(0.0) as usize).min(t.len() - 1);
            let j = (i + 1).min(t.len() - 1);
            return t[i].max(t[j]);
        }
        match (column, &tops) {
            (Some(m), Some(t)) => {
                let i = ((x - m.grid.x0) / m.grid.dx - 0.5).round();
                if i < 0.0 || i as usize >= m.grid.nx {
                    job.stock.radius
                } else {
                    t[i as usize]
                }
            }
            _ => job.stock.radius,
        }
    };
    // (a carried piece is not round about the axis: where round a level there is
    // none of it, under the tool's width) the highest of it in a window
    // (rest roughing in 3D: at the stock's radius, its top along the ray the tool
    // meets at that angle; lower, whether the tool's end there takes any of it)
    let near_tool = tool_solid(job, o.tool).map(|t| dexel::ToolSolid {
        height: 2.0 * t.radius + o.step_down,
        ..t
    });
    let stock_near = |x0: f64, x1: f64, a0: f64, a1: f64, r: f64| -> f64 {
        if let (Some(dx), Some(t)) = (rest3d.as_ref(), near_tool) {
            if r >= job.stock.radius - 1e-9 {
                return dx.radial_top(x0, 90.0 - a0, job.stock.radius + 0.5, 0.1);
            }
            // (a negative radius: whether more than a trace stands there, worth a
            // rest pass: 0.5 mm3, a fifth of a mm round a third of the ball)
            let (r, least) = if r < 0.0 { (-r, 0.5) } else { (r, 0.05) };
            let any = [(x0, a0), (x1, a1), (0.5 * (x0 + x1), 0.5 * (a0 + a1))]
                .iter()
                .any(|&(x, a)| {
                    let (tip, dir) = dexel::pose(x, 0.0, r, a);
                    // (more than the stock's sampling round the part)
                    dx.inside(&t, tip, dir) > least
                });
            return if any { r } else { 0.0 };
        }
        let Some(m) = column else {
            return job.stock.radius;
        };
        let g = &m.grid;
        let i0 = ((x0 - tr - g.x0) / g.dx - 0.5).floor().max(0.0) as usize;
        let i1 = (((x1 + tr - g.x0) / g.dx - 0.5).ceil().max(0.0) as usize).min(g.nx - 1);
        if i0 > i1 || i0 >= g.nx {
            return 0.0;
        }
        // the tool at A meets the part's angle 90 - A; its half width there
        let half = if r <= tr {
            90.0
        } else {
            (tr / r).asin().to_degrees()
        };
        let (p0, p1) = (90.0 - a1 - half, 90.0 - a0 + half);
        let d = 360.0 / g.na as f64;
        let (j0, j1) = ((p0 / d - 0.5).floor() as i64, (p1 / d - 0.5).ceil() as i64);
        let span = (j1 - j0 + 1).min(g.na as i64);
        let mut hi = 0.0f32;
        for i in i0..=i1 {
            let row = &m.r[i * g.na..(i + 1) * g.na];
            for k in 0..span {
                hi = hi.max(row[(j0 + k).rem_euclid(g.na as i64) as usize]);
            }
        }
        hi as f64
    };
    // (a limit on the bite: the stock taken from as the passes are planned, to
    // say what each would take)
    // (by default 1.5 times the tool's normal bite: buried to its centre, a ball's
    // half disc, a flat's square of its radius by its width: the impeller's ball
    // 3.96, so 5.94 mm3/mm)
    let mut live = rest3d
        .clone()
        .and_then(|dx| Some((dx, tool_solid(job, o.tool)?)));
    let bite_limit = o.max_bite.unwrap_or_else(|| {
        live.as_ref()
            .map_or(f64::INFINITY, |(_, t)| 1.5 * t.normal_bite())
    });
    strategy::rotary_rough(
        b,
        &dc,
        job.stock.radius,
        safe_r,
        o,
        Some(&stock_at as &dyn Fn(f64) -> f64),
        (column.is_some() || rest3d.is_some()).then_some(&stock_near as strategy::StockNear),
        live.as_mut().map(|(stock, tool)| strategy::Bite {
            stock,
            tool: *tool,
            limit: bite_limit,
        }),
    )
    .map_err(|e| Error::Invalid(format!("program {}: {e}", prog.name)))?;
    Ok(())
}

/// Helical knurling (a V-bit of `angle` and `diameter`): its body kept off the part's shoulders,
/// its approach from the bar as the moves before left it.
fn plan_helical_knurl(
    cx: &OpCx,
    ctx: &mut Ctx,
    b: &mut Builder,
    o: &job::HelicalKnurl,
    angle: f64,
    diameter: Option<f64>,
) -> Result<(), Error> {
    let OpCx {
        job,
        prog,
        tool,
        safe_r,
        ..
    } = *cx;
    // (its radial stock to leave: the body it knurls that much bigger)
    let mut o = o.clone();
    o.body_back[1] += o.leave_radial;
    o.body_front[1] += o.leave_radial;
    // (Mar's walkthrough: a knurl on a Ø25 step next to the square base ran out into
    // the base, the holder 2.7 mm into it) an end at a shoulder of the part: no run
    // out there, and the tool's widest kept off the shoulder's face
    let top = 0.5 * diameter.unwrap_or(0.0);
    let body = o.body_back[1].max(o.body_front[1]) + 0.05;
    let mut runout = [o.runout, o.runout];
    if let Some(m) = ctx.mesh {
        // what stands above the tip, nearest first: the V-bit's widest, the shank
        // (above the flutes), the holder (above the stickout); each kept off a
        // shoulder that rises to its height (the holder: from the tool's data, else
        // the usual 20 mm collet 5 mm above the flutes)
        let tb = collision::ToolBody::of(tool);
        let tip = o.body_back[1].min(o.body_front[1]) - 2.0;
        let zones = [
            (top, 0.0),
            (tb.shank_radius, tb.flute_length),
            (tb.holder_radius, tb.stickout),
        ];
        let inset = |side: f64, x: f64| -> f64 {
            let mut need = 0.0f64;
            for (i, &(zr, from)) in zones.iter().enumerate() {
                let reach = if i == 0 { o.runout + zr } else { zr };
                let (a, b) = if side < 0.0 {
                    (x - reach, x - 1e-3)
                } else {
                    (x + 1e-3, x + reach)
                };
                let rise = part_radius_over(m, a, b);
                if rise > body && (i == 0 || rise > tip + from) {
                    need = need.max(zr + 0.25);
                }
            }
            need
        };
        let back = inset(-1.0, o.body_back[0]);
        if back > 0.0 {
            runout[0] = 0.0;
            o.body_back[0] += back;
        }
        let front = inset(1.0, o.body_front[0]);
        if front > 0.0 {
            runout[1] = 0.0;
            o.body_front[0] -= front;
        }
        if back > top + 0.25 + 1e-9 || front > top + 0.25 + 1e-9 {
            b.warnings.push(format!(
                "the knurl stops {:.1} mm short of the part's shoulder: the tool's holder (Ø{:.0} from {:.1} mm above the tip) would touch it; a longer stickout in the tool's data lets it go nearer",
                back.max(front),
                2.0 * tb.holder_radius,
                tb.stickout
            ));
        }
        if o.body_front[0] <= o.body_back[0] + 0.5 {
            return Err(Error::Invalid(format!(
                "program {}: the knurl's body is too short once kept off the part's shoulders (the tool's holder)",
                prog.name
            )));
        }
    }
    // (the walkthrough: the knurl came in at its body's radius + 0.5 into a step
    // the roughing had left 1 mm proud; the holder hit it 280 times) on a carried
    // bar: its approach from the bar as it is, and said when the bar stands above
    // the body (it was to be turned or finished first)
    // (and on a bar not turned down first, as the knob's knurl on its own: it came
    // in by rapids 6 mm into the Ø25 bar, 13 times) from the bar as the moves
    // before left it, where each groove's rapid comes down (its start, the
    // V-bit's width round it); said when the bar stands above the body
    {
        let (xa, xb) = (o.body_back[0] - runout[0], o.body_front[0] + runout[1]);
        let m = bar_after(job, &ctx.prior, &b.moves, xa - top, xb + top);
        let body = o.body_back[1].max(o.body_front[1]);
        // (a carried bar: from it whenever it stands above the body anywhere, as
        // before; a bar cut here: where the rapid comes down, when it would end
        // within a tenth of a mm of it)
        let carried = matches!(job.carried.as_deref(), Some(carry::Carried::Bar(_)));
        let raise = if carried {
            let t = map_top(&m, xa, xb);
            (t > body + 1e-6).then_some(t)
        } else {
            let t = map_top(&m, xa - top - 0.25, xa + top + 0.25);
            (t + 0.1 > body + o.approach_clearance).then_some(t)
        };
        if let Some(t) = raise {
            o.approach_clearance = o.approach_clearance.max(t - body + 0.5);
        }
        let over = map_top(&m, o.body_back[0], o.body_front[0]);
        if over > body + 0.1 {
            let w = format!(
                "the stock is up to {:.2} mm above the knurl's body (X {:.1}..{:.1}): turn or finish it first",
                over - body,
                o.body_back[0],
                o.body_front[0]
            );
            if !b.warnings.contains(&w) {
                b.warnings.push(w);
            }
        }
    }
    strategy::helical_knurl(b, angle, safe_r, &o, runout)
        .map_err(|e| Error::Invalid(format!("program {}: {e}", prog.name)))?;
    Ok(())
}

/// A thread turned with a V-bit of `angle` and `diameter`, stopped short of a shoulder at an end.
fn plan_rotary_thread(
    cx: &OpCx,
    ctx: &mut Ctx,
    b: &mut Builder,
    o: &job::RotaryThread,
    angle: f64,
    diameter: Option<f64>,
) -> Result<(), Error> {
    let OpCx {
        job, prog, safe_r, ..
    } = *cx;
    let tool_r = 0.5 * diameter.unwrap_or(f64::INFINITY);
    if (angle - 60.0).abs() > 0.5 {
        b.warnings.push(format!(
            "the thread's flanks are the V-bit's, {angle:.0}° apart: an ISO metric thread's are 60°"
        ));
    }
    let r_major = 0.5 * o.diameter;
    let depth = strategy::rotary_thread::depth_of(o, angle);
    let half = depth * (angle / 2.0).to_radians().dtan();
    let (lo, hi) = (o.x_start.min(o.x_end), o.x_start.max(o.x_end));
    // a shoulder at an end: the part standing above the major radius just past it,
    // as far as the V's half-width and the runout reach
    let mut ends = strategy::ThreadEnds::default();
    if let Some(m) = ctx.mesh {
        let reach = half + o.runout.max(0.0) + 0.05;
        let rise = |a: f64, b: f64| {
            let r = part_radius_over(m, a, b);
            (r > r_major + 1e-3).then_some(r - r_major)
        };
        ends.lo = rise(lo - reach, lo - 0.05);
        ends.hi = rise(hi + 0.05, hi + reach);
    }
    // the bar as the moves before left it: come down onto it, and said when it stands
    // above the thread's major diameter (turn it to that first)
    let m = bar_after(job, &ctx.prior, &b.moves, lo - half - 1.0, hi + half + 1.0);
    let top = map_top(&m, lo - half - 1.0, hi + half + 1.0);
    let over = map_top(&m, lo, hi);
    if over > r_major + 0.05 {
        let w = format!(
            "the bar is up to {:.2} mm above the thread's major diameter (X {lo:.1}..{hi:.1}): turn it to Ø{} first",
            over - r_major,
            o.diameter
        );
        if !b.warnings.contains(&w) {
            b.warnings.push(w);
        }
    }
    strategy::rotary_thread(b, angle, tool_r, safe_r, top + 0.5, o, ends)
        .map_err(|e| Error::Invalid(format!("program {}: {e}", prog.name)))?;
    Ok(())
}

/// Parting off with a flat or a V-bit (`shape`), from what the operations before left over its
/// groove.
fn plan_parting(
    cx: &OpCx,
    ctx: &mut Ctx,
    b: &mut Builder,
    o: &job::Parting,
    shape: ToolShape,
) -> Result<(), Error> {
    let OpCx {
        job, prog, safe_r, ..
    } = *cx;
    let t = match shape {
        ToolShape::Vbit { angle, .. } => strategy::PartingTool::Vbit {
            half_angle: angle / 2.0,
        },
        ToolShape::Flat { diameter } => strategy::PartingTool::Flat {
            radius: diameter / 2.0,
        },
        _ => unreachable!("tool shape validated above"),
    };
    // (its axial stock to leave: cut that much further from the front, the part
    // longer)
    let mut o = o.clone();
    o.x += match o.side {
        job::PartingSide::Right => o.leave_axial,
        _ => -o.leave_axial,
    };
    // (what the operations before left over its groove, the tool's edges with it: from
    // there, not from the bar)
    let [xa, xb] = strategy::parting_groove(t, job.stock.radius, &o);
    let (xa, xb) = (xa - 0.5, xb + 0.5);
    // (over the bar: the map is full past its ends)
    let (xa, xb) = (xa.max(-job.stock.length), xb.min(0.0));
    let left = if xa < xb {
        left_over(job, &ctx.prior, &b.moves, xa, xb)
    } else {
        0.0
    };
    // (straight into uncut stock no deeper than PLUNGE_MAX of the tool's diameter,
    // Mar 2026-12-08: "do 0.3 of tool diameter")
    let plunge_max = strategy::PARTING_PLUNGE_MAX
        * match shape {
            ToolShape::Vbit { diameter, .. } => diameter.unwrap_or(3.175),
            ToolShape::Flat { diameter } => diameter,
            _ => unreachable!("tool shape validated above"),
        };
    strategy::parting(b, t, job.stock.radius, safe_r, &o, Some(left), plunge_max)
        .map_err(|e| Error::Invalid(format!("program {}: parting: {e}", prog.name)))?;
    Ok(())
}

/// An operation planned before with everything the same, from `cache`: its moves (renumbered
/// `next_op`) and warnings after `b`'s, and where it left the tool; None when the cache has none.
/// Whether it was kept (it cuts something), and the tool an imported .nc left in hand.
fn replay_cached(
    cx: &OpCx,
    prior: &[Vec<Move>],
    mesh_ref: Option<&Mesh>,
    cache: &mut PlanCache,
    key: u64,
    b: &mut Builder,
    next_op: u32,
) -> Result<Option<(bool, Option<u32>)>, Error> {
    let OpCx {
        job,
        op,
        tool,
        number,
        safe_r,
        op_id,
        on_stock_from,
        ..
    } = *cx;
    let Some(hit) = cache.map.get(&key) else {
        return Ok(None);
    };
    cache.hits += 1;
    if let Some(why) = &hit.refused {
        return Err(Error::Invalid(why.clone()));
    }
    let mut moves = hit.moves.clone();
    if let Some(Move::Operation {
        id,
        on_stock_from: from,
        ..
    }) = moves.first_mut()
    {
        *id = next_op;
        *from = on_stock_from;
    }
    let first = b.moves.len();
    let start = (b.x, b.r, b.a);
    // (an imported .nc may have changed tool on its way: the last one is in hand)
    let last_change = moves.iter().rev().find_map(|m| match m {
        Move::ToolChange { tool, .. } => Some(*tool),
        _ => None,
    });
    b.moves.extend(moves);
    // (what the planning warned about comes first, as on a plan with no cache)
    b.warnings.extend(hit.warnings.iter().cloned());
    let (exit, kept, reliefs) = (hit.exit, hit.kept, hit.reliefs.clone());
    // (its path is kept as it was planned, not as it clears the stock the moves
    // before left: that is kept for those moves, or made again)
    if let (Operation::RotaryFlowline(o), true) = (op, kept) {
        flowline_shank_clear(
            job,
            prior,
            b,
            first,
            start,
            number,
            tool,
            safe_r,
            o,
            Some(&mut *cache),
            Some(key),
        );
    }
    if let (Operation::RotaryParallel(o), true) = (op, kept) {
        finish_links(
            job,
            prior,
            mesh_ref,
            o,
            b,
            first,
            start,
            number,
            tool,
            safe_r,
            Some(&mut *cache),
            Some(key),
        );
    }
    // (Mar, 2026-12-09: a replan clears the toolpaths and draws them again as they are
    // planned) told as one just planned, at once: the page draws it again
    b.tell(Some(op_id), true);
    (b.x, b.r, b.a, b.p3) = exit;
    b.reliefs.extend(reliefs.iter().copied());
    Ok(Some((kept, last_change)))
}

/// The error of a tool of the wrong shape for an operation (`operation`: as the job has it, before
/// the finish slider's values or its X range on the part).
fn wrong_shape(prog: &Program, tool: u32, operation: &'static str, needs: &'static str) -> Error {
    Error::WrongToolShape {
        program: prog.name.clone(),
        tool,
        operation,
        needs,
    }
}

/// The operation's tool checked for its shape before anything is emitted: the cutter of the
/// operations that drop one on the part (`has_profile`: the job has a part profile; `shape_op`:
/// the operation's name for [`wrong_shape`]).
fn shape_cutter(
    has_profile: bool,
    prog: &Program,
    op: &Operation,
    tool: &job::Tool,
    number: u32,
    shape_op: &'static str,
) -> Result<Option<Cutter>, Error> {
    let wrong = |needs| wrong_shape(prog, number, shape_op, needs);
    let cutter = match (op, tool.shape) {
        (Operation::ProbeFeature(_), _) => {
            return Err(Error::Invalid(
                "a probe feature is planned as its bore or pocket".into(),
            ))
        }
        (Operation::RotaryTurning(_), ToolShape::Flat { .. }) => {
            if !has_profile {
                return Err(Error::Invalid(format!(
                    "program {}: rotary_turning needs part.profile",
                    prog.name
                )));
            }
            None
        }
        (Operation::RotaryTurning(_), _) => return Err(wrong("flat")),
        (
            Operation::HelicalKnurl(_) | Operation::FlankChamfer(_) | Operation::RotaryThread(_),
            ToolShape::Vbit { .. },
        ) => None,
        (
            Operation::HelicalKnurl(_) | Operation::FlankChamfer(_) | Operation::RotaryThread(_),
            _,
        ) => return Err(wrong("vbit")),
        (Operation::RotaryDeburr(_), ToolShape::Vbit { .. }) => {
            Some(cutter_for(number, tool.shape)?)
        }
        (Operation::RotaryDeburr(_), _) => return Err(wrong("vbit")),
        (Operation::Parting(_), ToolShape::Flat { .. } | ToolShape::Vbit { .. }) => None,
        (Operation::Parting(_), _) => return Err(wrong("flat or vbit")),
        (
            Operation::RotaryParallel(_)
            | Operation::RotaryFlowline(_)
            | Operation::RotaryWall(_)
            | Operation::RotaryAdaptiveFinish(_)
            | Operation::RotaryPocket(_)
            | Operation::RotaryRough(_)
            | Operation::Raster3d(_)
            | Operation::Rough3d(_)
            | Operation::Waterline(_)
            | Operation::Outline(_)
            | Operation::Trace(_)
            | Operation::AdaptiveFinish(_),
            shape,
        ) => Some(cutter_for(number, shape)?),
        (
            Operation::Face(_)
            | Operation::Pocket(_)
            | Operation::Drill(_)
            | Operation::Bore(_)
            | Operation::Contour(_),
            ToolShape::Flat { .. },
        ) => None,
        (Operation::Engrave(_), _) => None,
        (Operation::Custom(_) | Operation::ImportNc(_), _) => None,
        (Operation::Vcarve(_), ToolShape::Vbit { .. }) => None,
        (Operation::Chamfer(_), ToolShape::Vbit { .. }) => None,
        (Operation::Chamfer(_), _) => return Err(wrong("vbit")),
        (Operation::ThreadMill(_), ToolShape::Vbit { .. } | ToolShape::Flat { .. }) => None,
        (Operation::ThreadMill(_), _) => return Err(wrong("vbit or flat")),
        (Operation::Vcarve(_), _) => return Err(wrong("vbit")),
        (
            Operation::Face(_)
            | Operation::Pocket(_)
            | Operation::Drill(_)
            | Operation::Bore(_)
            | Operation::Contour(_),
            _,
        ) => return Err(wrong("flat")),
    };
    Ok(cutter)
}

/// The operation's plan cache key: everything its moves depend on (see `plan_program`).
fn op_cache_key(
    cx: &OpCx,
    ctx: &Ctx,
    b: &Builder,
    current: Option<u32>,
    tools_so_far: &[Option<&job::Tool>],
) -> u64 {
    let OpCx {
        op,
        tool,
        three,
        stock_box,
        safe_r,
        over_rim,
        in_block,
        aware,
        ..
    } = *cx;
    let key = hash_of(&(
        ctx.job_key,
        serde_json::to_string(&tools_so_far).unwrap_or_default(),
        serde_json::to_string(&(
            op,
            tool,
            three,
            stock_box,
            safe_r.to_bits(),
            current,
            b.x.map(f64::to_bits),
            b.r.map(f64::to_bits),
            b.a.to_bits(),
            b.p3.map(|p| p.map(f64::to_bits)),
            // a rest roughing, or one on the stock the moves before left (indexed
            // roughing, rotary rest roughing): and the moves before it (an earlier
            // operation changed, it is planned again; changed itself or after, the
            // ones before are kept)
            (uses_prior(op, cx.job.carried.is_some()) || over_rim)
                .then(|| moves_key(ctx.before(), &b.moves)),
            // in-process stock: and the moves before it (what they left)
            (aware || in_block).then(|| cuts_key(ctx.before(), &b.moves)),
        ))
        .unwrap_or_default(),
    ));
    // (a contour clearing the stock beside it: and what it keeps off besides the part, and the
    // stock's shape in the vise)
    match op {
        Operation::Contour(o) if o.clears() => hash_of(&(
            key,
            cx.job.jaws.map(f64::to_bits),
            cx.job.jaw_orient().clamp_axis(),
            cx.job.stock_axis.map(|p| p.map(f64::to_bits)),
            &cx.job.stock_along,
        )),
        _ => key,
    }
}

/// The tolerance the operation's moves are smoothed to (0: not smoothed); with a finish profile, a
/// small part of its scallop.
fn smooth_tol_for(op: &Operation, tool: &job::Tool) -> f64 {
    match op {
        // (with a finish profile: a small part of its scallop)
        Operation::AdaptiveFinish(o) if o.smoothing.is_none() => {
            let profile = tool.finish.as_ref().filter(|_| !o.no_profile);
            profile.map_or(op.smoothing(), |p| {
                (0.15 * p.point(o.finish, 1.0).scallop).min(0.002)
            })
        }
        Operation::RotaryAdaptiveFinish(o) if o.smoothing.is_none() => {
            let profile = tool.finish.as_ref().filter(|_| !o.no_profile);
            profile.map_or(op.smoothing(), |p| {
                (0.15 * p.point(o.finish, 1.0).scallop).min(0.002)
            })
        }
        _ => op.smoothing(),
    }
}

/// A program with its probe features lowered to the bores and pockets they stand for (a project's
/// jobs have them lowered already, a job written by hand not); None when it has none.
fn lower_probes(prog: &Program) -> Result<Option<Program>, Error> {
    if !prog
        .operations
        .iter()
        .any(|o| matches!(o, Operation::ProbeFeature(_)))
    {
        return Ok(None);
    }
    let mut ops = Vec::new();
    for o in &prog.operations {
        ops.push(match o {
            Operation::ProbeFeature(p) => p.lower().map_err(Error::Invalid)?,
            o => o.clone(),
        });
    }
    Ok(Some(Program {
        operations: ops,
        ..prog.clone()
    }))
}

/// A vise setup (box stock) runs only 3-axis operations, none indexed: said, before anything is
/// planned.
fn check_setup(prog: &Program, three: bool) -> Result<(), Error> {
    if three
        && prog
            .operations
            .iter()
            .any(|o| !is_three_axis(o) && !is_surface_op(o))
    {
        return Err(Error::Invalid(format!(
            "program {}: rotary operations need bar stock on the rotary axis, not a vise setup",
            prog.name
        )));
    }
    if three {
        if let Some(a) = prog
            .operations
            .iter()
            .filter_map(Operation::index_a)
            .find(|a| *a != 0.0)
        {
            return Err(Error::Invalid(format!(
                "program {}: index_a {a} on a vise setup (it has no rotary axis)",
                prog.name
            )));
        }
    }
    Ok(())
}

/// The block the 3-axis strategies work in on a bar: around it (its radius in Y and Z over the
/// part's X range, and a little past each end), when the program has 3-axis operations.
fn indexed_stock_box(ctx: &Ctx, prog: &Program) -> Option<job::StockBox> {
    let job = ctx.job;
    prog.operations.iter().any(is_three_axis).then(|| {
        let rad = job.stock.radius;
        let (xlo, xhi) = match (&ctx.profile, ctx.mesh.and_then(Mesh::bounds)) {
            (_, Some((lo, hi))) => (lo[0], hi[0]),
            (Some(p), None) => (p.x_min(), p.x_max()),
            _ => (-job.stock.length, 0.0),
        };
        // (the impeller past its nose: the bar there, a tool's reach from the part, left
        // out of the box, was taken for what the indexes before had left at its edge, and
        // slotted 6-11 mm deep) a little of the bar past each end of the part too
        let (xlo, xhi) = (
            (xlo - INDEXED_REACH).max(-job.stock.length),
            (xhi + INDEXED_REACH).min(0.0),
        );
        job::StockBox {
            min: [xlo, -rad, -rad],
            max: [xhi, rad, rad],
        }
    })
}

/// Which operation each of the program's notes is of: none for its own notes, then each warning's
/// (`warn_ops`: an operation's number, the first and past the last of its warnings).
fn note_ops_of(
    prog: &Program,
    warnings: usize,
    warn_ops: &[(u32, usize, usize)],
) -> Vec<Option<u32>> {
    let warn_op = |i: usize| {
        warn_ops
            .iter()
            .find(|(_, from, to)| (*from..*to).contains(&i))
            .map(|w| w.0)
    };
    prog.notes
        .iter()
        .map(|_| None)
        .chain((0..warnings).map(warn_op))
        .collect()
}

/// The least plunge feed of the program's operations that write their moves as 3-axis moves,
/// surface moves or poses (none: no limit).
fn plunge_limit(prog: &Program) -> Option<f64> {
    prog.operations
        .iter()
        .any(|o| is_three_axis(o) || is_surface_op(o) || writes_poses(o))
        .then(|| {
            prog.operations
                .iter()
                .filter_map(|op| match op {
                    Operation::Face(o) => Some(o.plunge_feed),
                    Operation::Pocket(o) => Some(o.plunge_feed),
                    Operation::Drill(o) => Some(o.feed),
                    Operation::Bore(o) => Some(o.plunge_feed),
                    Operation::Contour(o) => Some(o.plunge_feed),
                    Operation::Outline(o) => Some(o.plunge_feed),
                    Operation::Trace(o) => Some(o.plunge_feed),
                    Operation::Chamfer(o) => Some(o.plunge_feed),
                    Operation::ThreadMill(o) => Some(o.plunge_feed),
                    Operation::Raster3d(o) | Operation::Rough3d(o) | Operation::Waterline(o) => {
                        Some(o.plunge_feed)
                    }
                    Operation::AdaptiveFinish(o) => Some(o.plunge_feed),
                    Operation::Engrave(o) => Some(o.plunge_feed),
                    Operation::Vcarve(o) => Some(o.plunge_feed),
                    Operation::Custom(o) | Operation::ImportNc(o) => Some(o.plunge_feed),
                    Operation::RotaryWall(o) => Some(o.plunge_feed),
                    Operation::RotaryFlowline(o) => Some(o.plunge_feed),
                    Operation::RotaryAdaptiveFinish(o) => Some(o.plunge_feed),
                    _ => None,
                })
                .fold(f64::INFINITY, f64::min)
        })
        .filter(|v| v.is_finite())
}

/// Plan every program of the job. Jobs with `part.mesh` need [`plan_with_mesh`].
pub fn plan(job: &Job) -> Result<Vec<Toolpath>, Error> {
    plan_with_mesh(job, None)
}

/// Plan every program, finishing against `mesh` (already oriented, see [`load_mesh`]).
pub fn plan_with_mesh(job: &Job, mesh: Option<&Mesh>) -> Result<Vec<Toolpath>, Error> {
    plan_cached(job, mesh, None)
}

/// [`plan_with_mesh`], reusing the operations `cache` has planned before (and keeping the new
/// ones): the same toolpaths, only the operations whose inputs changed are planned.
pub fn plan_with_mesh_cached(
    job: &Job,
    mesh: Option<&Mesh>,
    cache: &mut PlanCache,
) -> Result<Vec<Toolpath>, Error> {
    plan_cached(job, mesh, Some(cache))
}

fn plan_cached(
    job: &Job,
    mesh: Option<&Mesh>,
    cache: Option<&mut PlanCache>,
) -> Result<Vec<Toolpath>, Error> {
    if job.schema_version != job::SCHEMA_VERSION {
        return Err(Error::UnsupportedSchema(job.schema_version.clone()));
    }
    // (the drop-cutter indexes made once each: see index_cache)
    let _indexes = index_cache::scope();
    let mut ctx = Ctx {
        job,
        profile: job
            .part
            .profile
            .as_ref()
            .map(|p| RevolvedProfile::new(p, job.stock.radius)),
        mesh,
        revolved: None,
        job_key: if cache.is_some() {
            job_key(job, mesh)
        } else {
            0
        },
        cache,
        prior: Vec::new(),
        left: Vec::new(),
        cut_before: false,
        tools_so_far: Vec::new(),
    };
    // (a rest roughing works on what the programs before it left)
    let rest = job.programs.iter().any(|p| {
        p.operations.iter().any(|o| match o {
            Operation::Rough3d(r) => r.rest || job.carried.is_some() || job.stock_box.is_none(),
            // (rotary rest roughing; and indexed 3+1 roughing on a bar, whose angles see
            // the bar as the programs before left it)
            Operation::RotaryRough(r) => r.rest,
            Operation::AdaptiveFinish(_) | Operation::RotaryAdaptiveFinish(_) => true,
            // (a knurl comes in from the bar as the programs before left it; a parting starts there)
            Operation::HelicalKnurl(_) | Operation::Parting(_) => true,
            // (a pocket on a bar: what stands above its rim)
            Operation::Pocket(_) => job.stock_box.is_none(),
            _ => false,
        })
    });
    // (and so does one whose top is set down in the stock)
    let bar_box = job::StockBox {
        min: [-job.stock.length, -job.stock.radius, -job.stock.radius],
        max: [0.0, job.stock.radius, job.stock.radius],
    };
    let set_down = job.programs.iter().any(|p| {
        p.operations.iter().any(|o| match &job.stock_box {
            Some(sb) => under_block(o, sb),
            None => under_bar(o, &bar_box),
        })
    });
    let mut next_op = 0;
    let mut tps: Vec<Toolpath> = Vec::new();
    // (a block or a bar in the vise: the stock as the programs before left it, for the rapid
    // descents of each next one)
    let mut block = job
        .stock_box
        .map(|sb| sim3::Heightmap3::of_job(job, &sb, GUARD_CELL));
    // (survey item 45) descents fed by the stock: the stock as cut so far, finer
    let mut fine = job
        .programs
        .iter()
        .flat_map(|p| &p.operations)
        .any(|o| soft_op(o).is_some())
        .then_some(job.stock_box)
        .flatten()
        .map(|sb| sim3::Heightmap3::of_job(job, &sb, SOFT_CELL));
    // (and on the bar: the 3D stock, finer than the simulation's)
    let mut bar = (job.stock_box.is_none()
        && job.carried.is_none()
        && job
            .programs
            .iter()
            .flat_map(|p| &p.operations)
            .any(|o| soft_op(o).is_some()))
    .then(|| dexel::Dexel::bar(job.stock.radius, job.stock.length, SOFT_DEXEL_H));
    // (survey items 15 and 16) the operations in id order, for their feed schedules and links
    let all_ops: Vec<&Operation> = job.programs.iter().flat_map(|p| &p.operations).collect();
    for p in &job.programs {
        let mut tp = plan_program(&mut ctx, p, &mut next_op)?;
        if let Some(hm) = block.as_ref() {
            short_links(job, &all_ops, hm.clone(), &mut tp.moves);
        }
        let before = block.clone();
        if let Some(hm) = fine.as_mut() {
            relax_descents(job, hm, &mut tp);
        }
        if let Some(dx) = bar.as_mut() {
            relax_descents_bar(job, dx, &mut tp);
        }
        if let Some(hm) = block.as_mut() {
            guard_descents(job, hm, &mut tp);
        }
        if let Some(hm) = before {
            feed_schedule(job, &all_ops, &hm, &mut tp.moves);
        }
        ctx.cut_before |= cuts_any(&[], &tp.moves);
        if rest {
            ctx.prior.push(tp.moves.clone());
        } else if set_down {
            ctx.left.push(tp.moves.clone());
        }
        tps.push(tp);
    }
    cut_off_warnings(job, &mut tps);
    for tp in &mut tps {
        toolpath::short_turns(&mut tp.moves);
        feed_guard(job, &mut tp.moves);
    }
    // (survey item 44) the tools fitted into the tool changer's slots: a stop before each tool
    // swapped in by hand, saying which, and the tools to load listed (the post writes the slots)
    if let Some(k) = job.post.as_ref().and_then(|p| p.changer_slots) {
        for tp in &mut tps {
            fit_changer(job, tp, k);
        }
    }
    Ok(tps)
}

/// (survey item 16) Links this many tool diameters long at most are shortened.
const SHORT_LINK_DIAMETERS: f64 = 3.0;
/// (survey item 16) How far over the stock left a short link goes (mm).
const SHORT_LINK_CLEAR: f64 = 1.0;

/// (survey item 16) Short links: in the 3D roughing operations with `short_links`, each run of
/// rapids between two cuts whose ends are less than [`SHORT_LINK_DIAMETERS`] tool diameters apart
/// (and over the block) goes up only [`SHORT_LINK_CLEAR`] over the highest stock under the tool
/// on the straight way between them, the stock as the program has cut it so far (`hm`, the
/// block as the program finds it, cut along every feed move in turn), then across and down to
/// where the run ended. A run that would go no lower is left.
pub fn short_links(job: &Job, ops: &[&Operation], mut hm: sim3::Heightmap3, moves: &mut Vec<Move>) {
    let wants =
        |id: u32| matches!(ops.get(id as usize), Some(Operation::Rough3d(o)) if o.short_links);
    if !moves
        .iter()
        .any(|m| matches!(m, Move::Operation { id, .. } if wants(*id)))
    {
        return;
    }
    let cutter_of = |t: u32| job.tool(t).and_then(|d| cutter_for(t, d.shape).ok());
    // the stock's highest under the tool at (x, y)
    let top_under = |hm: &sim3::Heightmap3, x: f64, y: f64, r: f64| {
        let n = (r / hm.cell).ceil() as i64;
        let mut top = f64::NEG_INFINITY;
        for i in -n..=n {
            for j in -n..=n {
                let (dx, dy) = (i as f64 * hm.cell, j as f64 * hm.cell);
                if dx * dx + dy * dy <= (r + hm.cell) * (r + hm.cell) {
                    top = top.max(hm.at(x + dx, y + dy));
                }
            }
        }
        top
    };
    let (bx0, by0) = (hm.x0, hm.y0);
    let (bx1, by1) = (
        hm.x0 + hm.nx as f64 * hm.cell,
        hm.y0 + hm.ny as f64 * hm.cell,
    );
    let mut out: Vec<Move> = Vec::with_capacity(moves.len());
    let mut at: [Option<f64>; 3] = [None; 3];
    let mut tool: Option<Cutter> = None;
    let mut on = false;
    let mut feed = 0.0;
    let mut i = 0;
    while i < moves.len() {
        match moves[i] {
            Move::ToolChange { tool: t, .. } => tool = cutter_of(t),
            Move::Operation { id, .. } => {
                on = wants(id);
                if let Some(Operation::Rough3d(o)) = ops.get(id as usize) {
                    feed = o.feed;
                }
            }
            Move::Line3 { x, y, z, .. } => {
                if let ([Some(fx), Some(fy), Some(fz)], Some(c)) = (at, tool.as_ref()) {
                    let len = (x - fx).hypot(y - fy).hypot(z - fz);
                    let k = ((len / (0.5 * hm.cell)).ceil() as usize).max(1);
                    for s in 0..=k {
                        let t = s as f64 / k as f64;
                        hm.stamp(
                            c,
                            fx + (x - fx) * t,
                            fy + (y - fy) * t,
                            fz + (z - fz) * t,
                            0,
                        );
                    }
                }
                at = [Some(x), Some(y), Some(z)];
            }
            Move::Rapid3 { .. } => {
                // the run of rapids (comments among them kept after it)
                let j = (i..moves.len())
                    .find(|&k| !matches!(moves[k], Move::Rapid3 { .. } | Move::Comment { .. }))
                    .unwrap_or(moves.len());
                let mut end = at;
                let mut high = f64::NEG_INFINITY;
                for m in &moves[i..j] {
                    if let Move::Rapid3 { x, y, z } = *m {
                        end = [x.or(end[0]), y.or(end[1]), z.or(end[2])];
                        high = high.max(z.unwrap_or(f64::NEG_INFINITY));
                    }
                }
                let next_cuts = matches!(moves.get(j), Some(Move::Line3 { .. }));
                let mut done = false;
                if let (
                    [Some(px), Some(py), Some(pz)],
                    [Some(qx), Some(qy), Some(qz)],
                    Some(c),
                    true,
                    true,
                ) = (at, end, tool.as_ref(), on, next_cuts)
                {
                    let r = c.radius();
                    let span = (qx - px).hypot(qy - py);
                    let over = |x: f64, y: f64| {
                        x - r >= bx0 && x + r <= bx1 && y - r >= by0 && y + r <= by1
                    };
                    if feed > 0.0
                        && span <= SHORT_LINK_DIAMETERS * 2.0 * r
                        && over(px, py)
                        && over(qx, qy)
                    {
                        let k = ((span / hm.cell).ceil() as usize).max(1);
                        let mut hop = pz.max(qz);
                        for s in 0..=k {
                            let t = s as f64 / k as f64;
                            hop = hop.max(
                                top_under(&hm, px + (qx - px) * t, py + (qy - py) * t, r)
                                    + SHORT_LINK_CLEAR,
                            );
                        }
                        if hop < high - 1e-6 {
                            out.push(Move::Rapid3 {
                                x: None,
                                y: None,
                                z: Some(hop),
                            });
                            // (across at the air feed: a rapid below the safe height is not the
                            // controller's to take across the stock)
                            out.push(Move::Line3 {
                                x: qx,
                                y: qy,
                                z: hop,
                                axis: [0.0, 0.0, 1.0],
                                feed: strategy::three_axis::air_feed(feed),
                            });
                            if (qz - hop).abs() > 1e-9 {
                                out.push(Move::Rapid3 {
                                    x: None,
                                    y: None,
                                    z: Some(qz),
                                });
                            }
                            out.extend(
                                moves[i..j]
                                    .iter()
                                    .filter(|m| matches!(m, Move::Comment { .. }))
                                    .cloned(),
                            );
                            done = true;
                        }
                    }
                }
                if !done {
                    out.extend(moves[i..j].iter().cloned());
                }
                at = end;
                i = j;
                continue;
            }
            _ => {}
        }
        out.push(moves[i].clone());
        i += 1;
    }
    *moves = out;
}

/// (survey item 15) A scheduled feed: at least this share of the op's feed, at most this many
/// times it; each move's feed at most this many times the one before or after it.
const SCHEDULE_LEAST: f64 = 1.0 / 3.0;
const SCHEDULE_MOST: f64 = 2.0;
const SCHEDULE_EASE: f64 = 1.3;
/// Cells for measuring what a scheduled move takes (mm).
const SCHEDULE_CELL: f64 = 0.1;

/// (survey item 15) Ease a run of scheduled feeds (move index, feed) so no neighbour is more
/// than [`SCHEDULE_EASE`] times another, write them, and say so in a comment after the
/// operation's marker at `start`.
fn schedule_run(
    run: &mut Vec<(usize, f64)>,
    moves: &mut [Move],
    notes: &mut Vec<(usize, String)>,
    start: usize,
    cap: f64,
) {
    let n = run.len();
    if n == 0 {
        return;
    }
    for k in 1..n {
        run[k].1 = run[k].1.min(run[k - 1].1 * SCHEDULE_EASE);
    }
    for k in (0..n - 1).rev() {
        run[k].1 = run[k].1.min(run[k + 1].1 * SCHEDULE_EASE);
    }
    let (mut lo, mut hi) = (f64::INFINITY, 0.0f64);
    for &(i, f) in run.iter() {
        if let Move::Line3 { feed, .. } = &mut moves[i] {
            *feed = (f * 10.0).round() / 10.0;
            lo = lo.min(*feed);
            hi = hi.max(*feed);
        }
    }
    notes.push((
        start + 1,
        format!("feed schedule: {n} cuts fed {lo:.0} to {hi:.0} mm/min for {cap:.0} mm3/s"),
    ));
    run.clear();
}

/// (survey item 15) Feed from engagement: for each 3D roughing operation of the program with an
/// `mrr_cap`, cut the program's moves on the stock as the program finds it (`hm`) and set each
/// sideways cut's feed so it removes `mrr_cap` mm3/s (a cut in air: the most), eased between
/// neighbours. Plunges and steep ramps keep theirs.
pub fn feed_schedule(job: &Job, ops: &[&Operation], hm: &sim3::Heightmap3, moves: &mut Vec<Move>) {
    let cap_of = |id: u32| match ops.get(id as usize) {
        Some(Operation::Rough3d(o)) if o.mrr_cap > 0.0 => Some(o.mrr_cap),
        _ => None,
    };
    if !moves
        .iter()
        .any(|m| matches!(m, Move::Operation { id, .. } if cap_of(*id).is_some()))
    {
        return;
    }
    // finer cells than the guard's, over the same block
    let (nx, ny) = (
        ((hm.nx as f64 * hm.cell) / SCHEDULE_CELL).ceil() as usize,
        ((hm.ny as f64 * hm.cell) / SCHEDULE_CELL).ceil() as usize,
    );
    let mut fine = sim3::Heightmap3 {
        x0: hm.x0,
        y0: hm.y0,
        cell: SCHEDULE_CELL,
        nx,
        ny,
        z: vec![0.0; nx * ny],
        op: vec![0; nx * ny],
        bottom: hm.bottom,
        top: hm.top,
    };
    for j in 0..ny {
        for i in 0..nx {
            let (x, y) = fine.centre(i, j);
            fine.z[j * nx + i] = hm.at(x, y);
        }
    }
    let cutter_of = |t: u32| job.tool(t).and_then(|d| cutter_for(t, d.shape).ok());
    let mut run: Vec<(usize, f64)> = Vec::new();
    let mut cap: Option<f64> = None;
    let mut tool: Option<Cutter> = None;
    let mut at: [Option<f64>; 3] = [None; 3];
    let mut notes: Vec<(usize, String)> = Vec::new();
    let mut op_start = 0usize;
    for i in 0..moves.len() {
        match moves[i] {
            Move::ToolChange { tool: t, .. } => tool = cutter_of(t),
            Move::Operation { id, .. } => {
                if let Some(c) = cap {
                    schedule_run(&mut run, moves, &mut notes, op_start, c);
                }
                cap = cap_of(id);
                op_start = i;
            }
            Move::Rapid3 { x, y, z } => at = [x.or(at[0]), y.or(at[1]), z.or(at[2])],
            Move::Line3 { x, y, z, feed, .. } => {
                let to = [x, y, z];
                let prev = at;
                at = [Some(x), Some(y), Some(z)];
                let ([Some(fx), Some(fy), Some(fz)], Some(c)) = (prev, tool.as_ref()) else {
                    continue;
                };
                let from = [fx, fy, fz];
                let side = (to[0] - from[0]).hypot(to[1] - from[1]);
                let len = side.hypot(to[2] - from[2]);
                if len < 1e-9 {
                    continue;
                }
                let k = ((len / (0.5 * SCHEDULE_CELL)).ceil() as usize).max(1);
                let mut vol = 0.0;
                for s in 1..=k {
                    let t = s as f64 / k as f64;
                    vol += fine.stamp_volume(
                        c,
                        from[0] + (to[0] - from[0]) * t,
                        from[1] + (to[1] - from[1]) * t,
                        from[2] + (to[2] - from[2]) * t,
                    );
                }
                let Some(cap) = cap else {
                    continue;
                };
                // (sideways only: plunges and ramps steeper than 45 deg keep their feed; and
                // moves under 0.01 mm, too short to measure and planned at their own feed, F1 at
                // times: scheduled, they would drag their neighbours down by the easing)
                if side < 0.01 || (to[2] - from[2]).abs() > side {
                    continue;
                }
                // removal rate at feed f (mm/min): vol / len * f / 60 mm3/s
                let area = vol / len;
                let f = if area < 1e-6 {
                    feed * SCHEDULE_MOST
                } else {
                    (cap * 60.0 / area).clamp(feed * SCHEDULE_LEAST, feed * SCHEDULE_MOST)
                };
                // (a descent never faster than planned: the planner holds a steep one to the
                // plunge feed)
                let f = if to[2] < from[2] - 1e-9 {
                    f.min(feed)
                } else {
                    f
                };
                run.push((i, f));
            }
            _ => {}
        }
    }
    if let Some(c) = cap {
        schedule_run(&mut run, moves, &mut notes, op_start, c);
    }
    for (k, text) in notes.into_iter().rev() {
        moves.insert(k, Move::Comment { text });
    }
}

/// [`changer::fit`] on a program: its notes (the tools to load, the swaps) and a stop before
/// each swap.
fn fit_changer(job: &Job, tp: &mut Toolpath, slots: u32) {
    let Some(f) = changer::fit(&changer::changes(&tp.moves), slots) else {
        return;
    };
    let name = |t: u32| {
        job.tool(t)
            .map_or(format!("T{t}"), |x| format!("T{t} {}", x.description))
    };
    tp.notes.push(format!(
        "Tool changer, {slots} slots: load {}",
        f.loaded
            .iter()
            .map(|&(s, t)| format!("slot {s}: {}", name(t)))
            .collect::<Vec<_>>()
            .join("; ")
    ));
    if !f.swaps.is_empty() {
        tp.notes.push(format!(
            "{} tool(s) swapped in by hand during the program: it stops (the machine's pause) before each",
            f.swaps.len()
        ));
    }
    let mut at = Vec::new();
    let mut n = 0;
    for (i, m) in tp.moves.iter().enumerate() {
        if matches!(m, Move::ToolChange { .. }) {
            if let Some(&(_, s, out, put)) = f.swaps.iter().find(|w| w.0 == n) {
                at.push((
                    i,
                    format!(
                        "Swap slot {s}: take out {}, put in {}; then cycle start (the change measures it)",
                        name(out),
                        name(put)
                    ),
                ));
            }
            n += 1;
        }
    }
    for (i, text) in at.into_iter().rev() {
        tp.moves.insert(i, Move::Stop { text });
    }
}

/// (survey item 39) The least chip a cutting edge of radius r takes cleanly, as a share of r:
/// thinner, it rubs and ploughs (published 0.2 to 0.4 of r for carbide).
pub const MIN_CHIP: f64 = 0.3;
/// Feed per tooth kept at least this many times the least chip.
pub const CHIP_MARGIN: f64 = 1.5;
/// Runout over this share of the feed per tooth: one flute takes it all (the guard counts one).
pub const RUNOUT_ONE_FLUTE: f64 = 0.5;

/// (survey item 39) The micro-tool feed guard: for a tool with an `edge_radius`, a cutting move
/// (one that goes sideways) slower than [`CHIP_MARGIN`] x [`MIN_CHIP`] x the edge radius per
/// tooth (its `flutes`, 2 when not given; one when its `runout` is over [`RUNOUT_ONE_FLUTE`] of
/// the feed per tooth) at the spindle's speed is fed at that instead, and a comment after the
/// tool change says so. Tools without an edge radius: nothing changes.
pub fn feed_guard(job: &Job, moves: &mut Vec<Move>) {
    // (tool, least feed) for the tool in the spindle; where its change is; moves raised
    let mut least: Option<(u32, f64)> = None;
    let mut at: Option<usize> = None;
    let mut raised = 0usize;
    let mut notes: Vec<(usize, String)> = Vec::new();
    let note = |at: Option<usize>, least: Option<(u32, f64)>, n: usize| {
        let (k, (tool, f)) = (at?, least?);
        (n > 0).then(|| {
            (
                k + 1,
                format!("feed guard: T{tool} fed no slower than {f:.0} mm/min ({n} moves raised): thinner chips rub"),
            )
        })
    };
    let (mut px, mut py) = (f64::NAN, f64::NAN);
    for (i, m) in moves.iter_mut().enumerate() {
        match m {
            Move::ToolChange { tool, rpm } => {
                notes.extend(note(at, least, raised));
                raised = 0;
                at = Some(i);
                least = job.tool(*tool).and_then(|t| {
                    let e = t.edge_radius.filter(|&e| e > 0.0)?;
                    let rpm = *rpm as f64;
                    if rpm <= 0.0 {
                        return None;
                    }
                    let h = CHIP_MARGIN * MIN_CHIP * e;
                    // (runout against that chip: one flute takes it all)
                    let z = if t.runout.unwrap_or(0.0) > RUNOUT_ONE_FLUTE * h {
                        1.0
                    } else {
                        t.flutes.unwrap_or(2).max(1) as f64
                    };
                    Some((*tool, h * z * rpm))
                });
            }
            Move::Rapid3 { x, y, .. } => {
                px = x.unwrap_or(px);
                py = y.unwrap_or(py);
            }
            Move::Line3 { x, y, feed, .. } => {
                let sideways = (*x - px).abs() > 1e-9 || (*y - py).abs() > 1e-9;
                (px, py) = (*x, *y);
                if let Some((_, f)) = least {
                    if sideways && *feed < f - 1e-9 {
                        *feed = f;
                        raised += 1;
                    }
                }
            }
            _ => {}
        }
    }
    notes.extend(note(at, least, raised));
    for (k, text) in notes.into_iter().rev() {
        moves.insert(k, Move::Comment { text });
    }
}

/// How far over the stock (as the moves before left it, on the radial map) a rapid descent
/// along the tool's own line stops instead (mm).
const POSE_DESCENT_CLEAR: f64 = 0.5;

/// (Mar's impeller, its picked walls faced 15.7 mm off the axis: 15 rapids into the stock, the
/// tip up to 4 mm in, where the roughing before left more over a level than the 0.5 mm the
/// wall pass came down to) every rapid descent along the tool's own line among `moves[from..]`
/// that would end in the stock as the moves before left it (the programs before, `prior`,
/// then these moves as they go): stopped [`POSE_DESCENT_CLEAR`] over it and fed the rest of
/// the way at `plunge`. On the radial map: what stands over a place along its ray is counted
/// as there (under an overhang, on the safe side).
fn guard_pose_descents(
    job: &Job,
    prior: &[Vec<Move>],
    moves: &mut Vec<Move>,
    from: usize,
    cutter: Cutter,
    plunge: f64,
) {
    use std::f64::consts::TAU;
    let r = cutter.radius();
    let xs = moves[from..].iter().filter_map(|m| match m {
        Move::Pose { tip, .. } => Some(tip[0]),
        _ => None,
    });
    let (lo, hi) = xs.fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), x| {
        (a.min(x), b.max(x))
    });
    if lo > hi {
        return;
    }
    let grid = sim::Grid::new(lo - r - 1.0, hi + r + 1.0, 0.25, 360);
    let mut st = bar_after_on(job, prior, &moves[..from], grid);
    let cut_by = |t: u32| job.tool(t).and_then(|d| cutter_for(t, d.shape).ok());
    // the stock over a sphere of radius `r` round `c`: the map's highest over its X and angles
    let over = |st: &sim::RadialMap, c: [f64; 3]| {
        let g = st.grid;
        let rho = c[1].dhypot(c[2]);
        let half = (r / rho.max(r)).min(1.0).dasin();
        let cell = TAU / g.na as f64;
        let col = |x: f64| ((x - g.x0) / g.dx).floor().clamp(0.0, (g.nx - 1) as f64) as usize;
        let jc = (c[2].datan2(c[1]).rem_euclid(TAU) / cell).floor() as i64;
        let dj = (half / cell).ceil() as i64 + 1;
        let mut top = 0.0f64;
        for i in col(c[0] - r)..=col(c[0] + r) {
            for k in -dj..=dj {
                top = top.max(st.at(i, (jc + k).rem_euclid(g.na as i64) as usize));
            }
        }
        rho - r >= top + POSE_DESCENT_CLEAR
    };
    // clear of it: the ball round its centre; another tool's tip as well
    let clear = |st: &sim::RadialMap, tip: [f64; 3], ax: [f64; 3]| {
        let c = [0, 1, 2].map(|k| tip[k] + ax[k] * r);
        over(st, c) && (matches!(cutter, Cutter::Ball { .. }) || over(st, tip))
    };
    let segs = sim::segments(&[bar_toolpath(job, moves)]);
    let mut fixes: Vec<(usize, Option<[f64; 3]>)> = Vec::new();
    for seg in segs.iter().filter(|s| s.move_index >= from) {
        let i = seg.move_index;
        if !seg.rapid {
            let c = seg.tool.and_then(cut_by);
            sim::apply_segment(&mut st, seg, c.as_ref(), 0.1);
            continue;
        }
        let (
            Some(Move::Pose {
                tip: a, axis: ax0, ..
            }),
            Move::Pose {
                tip: e,
                axis: ax,
                feed: None,
            },
        ) = (i.checked_sub(1).map(|k| &moves[k]), &moves[i])
        else {
            continue;
        };
        let d = [0, 1, 2].map(|k| e[k] - a[k]);
        let len = d.iter().map(|v| v * v).sum::<f64>().sqrt();
        let same = (0..3).all(|k| (ax0[k] - ax[k]).abs() < 1e-9);
        // (down its own line: the tip ahead of it)
        if !same || len < 1e-6 || (0..3).map(|k| d[k] * ax[k]).sum::<f64>() > -0.999 * len {
            continue;
        }
        if clear(&st, *e, *ax) {
            continue;
        }
        let n = (len / 0.05).ceil() as usize;
        let mut stop = None;
        for k in 0..=n {
            let p = [0, 1, 2].map(|c| a[c] + d[c] * k as f64 / n as f64);
            if !clear(&st, p, *ax) {
                break;
            }
            stop = Some(p);
        }
        fixes.push((i, stop));
    }
    for (i, stop) in fixes.into_iter().rev() {
        let Move::Pose { tip, axis, .. } = moves[i] else {
            continue;
        };
        let down = Move::Pose {
            tip,
            axis,
            feed: Some(plunge),
        };
        match stop {
            Some(p) => {
                moves[i] = Move::Pose {
                    tip: p,
                    axis,
                    feed: None,
                };
                moves.insert(i + 1, down);
            }
            None => moves[i] = down,
        }
    }
}

/// The cells of the stock the rapid descents of a 3-axis job are checked on (mm).
const GUARD_CELL: f64 = 0.25;

/// (survey item 45) The cells of the stock `descents = "stock"` reads (mm).
const SOFT_CELL: f64 = 0.05;

/// (survey item 45) The bar's 3D stock's rays for `descents = "stock"`, this far apart (mm).
const SOFT_DEXEL_H: f64 = 0.05;

/// (survey item 45) An operation's cutting feed and the stock it leaves (mm) when its descents
/// are fed by the stock (`descents = "stock"`); None: at the plunge feed, as before.
fn soft_op(op: &Operation) -> Option<(f64, f64)> {
    match op {
        Operation::Raster3d(o) | Operation::Waterline(o) if o.descents == "stock" => {
            Some((o.feed, o.leave_z))
        }
        Operation::AdaptiveFinish(o) if o.descents == "stock" => Some((o.feed, o.leave_z)),
        Operation::RotaryWall(o) if o.descents == "stock" => Some((o.feed, o.leave_radial)),
        Operation::RotaryFlowline(o) if o.descents == "stock" => Some((o.feed, o.leave_radial)),
        Operation::RotaryAdaptiveFinish(o) if o.descents == "stock" => {
            Some((o.feed, o.leave_radial))
        }
        _ => None,
    }
}

/// The part of the tool's end that counts as its bottom (of its radius): stock above it is
/// what the tool goes down into, not what its side cuts.
const SOFT_BOTTOM: f64 = 0.5;

/// Places across the bottom of a tool of radius `r` ([`SOFT_BOTTOM`]), `cell` apart: (offset
/// from its axis, along two directions across it).
fn bottom_spots(r: f64, cell: f64) -> Vec<(f64, f64)> {
    let reach = r * SOFT_BOTTOM;
    let n = (reach / cell).ceil() as i64;
    let mut out = Vec::new();
    for i in -n..=n {
        for j in -n..=n {
            let (u, v) = (i as f64 * cell, j as f64 * cell);
            if u * u + v * v <= reach * reach + 1e-12 {
                out.push((u, v));
            }
        }
    }
    out
}

/// (survey item 45) The descents of operations with `descents = "stock"` ([`soft_op`]) on a
/// vise: each one the planner slowed toward the plunge feed (steeper than the ramp) fed at the
/// cutting feed when, all along it, the stock as the moves before left it (`hm`; this
/// program's moves cut into it as they go) stands no more than [`job::soft_stock`] above the
/// bottom of the tool ([`SOFT_BOTTOM`] of its radius). Marked for the NC check
/// ([`mark_soft`]).
fn relax_descents(job: &Job, hm: &mut sim3::Heightmap3, tp: &mut Toolpath) {
    let ops: Vec<&Operation> = job.programs.iter().flat_map(|p| &p.operations).collect();
    let soft = |op: u16| soft_op(ops.get((op as usize).checked_sub(1)?)?);
    let cutter_of = |t: u32| job.tool(t).and_then(|d| cutter_for(t, d.shape).ok());
    let segs = sim3::segments_of3(&tp.moves, 0);
    let mut marks: Vec<(usize, bool, f64)> = Vec::new();
    // (a run of descents is checked on the stock as it was before the run: a plunge in small
    // steps, each into what the one before left, is still a plunge)
    let mut run: Vec<&sim::Segment> = Vec::new();
    let flush = |hm: &mut sim3::Heightmap3, run: &mut Vec<&sim::Segment>| {
        for s in run.drain(..) {
            let c = s.tool.and_then(cutter_of);
            sim3::apply_segment3(hm, s, c.as_ref(), 2.0 * hm.cell);
        }
    };
    for seg in &segs {
        let cut = seg.tool.and_then(cutter_of);
        if seg.rapid {
            flush(hm, &mut run);
            continue;
        }
        if let (Some((feed, leave)), Some(from), Some(c), Move::Line3 { feed: f, .. }) = (
            soft(seg.op),
            seg.from,
            cut.as_ref(),
            &tp.moves[seg.move_index],
        ) {
            if *f < feed - 1e-9 && seg.to[2] < from[2] - 1e-9 {
                let allow = job::soft_stock(leave, 2.0 * c.radius());
                let spots = bottom_spots(c.radius(), hm.cell);
                let len = (seg.to[0] - from[0]).hypot(seg.to[1] - from[1]);
                let n = ((len / hm.cell).ceil() as usize).max(1);
                let thick = (1..=n).any(|k| {
                    let t = k as f64 / n as f64;
                    let p: [f64; 3] = std::array::from_fn(|i| from[i] + (seg.to[i] - from[i]) * t);
                    spots.iter().any(|&(u, v)| {
                        hm.at(p[0] + u, p[1] + v) > p[2] + c.height(u.hypot(v)) + allow
                    })
                });
                marks.push((seg.move_index, !thick, feed));
                run.push(seg);
                continue;
            }
        }
        flush(hm, &mut run);
        sim3::apply_segment3(hm, seg, cut.as_ref(), 2.0 * hm.cell);
    }
    mark_soft(tp, &marks);
}

/// (survey item 45) [`relax_descents`] on the bar (rotary operations): the stock is the 3D
/// in-process stock (`dx`), the tool's bottom across its own axis, a descent one that brings
/// the tip nearer the axis.
fn relax_descents_bar(job: &Job, dx: &mut dexel::Dexel, tp: &mut Toolpath) {
    let ops: Vec<&Operation> = job.programs.iter().flat_map(|p| &p.operations).collect();
    let soft = |op: u16| soft_op(ops.get((op as usize).checked_sub(1)?)?);
    let cutter_of = |t: u32| job.tool(t).and_then(|d| cutter_for(t, d.shape).ok());
    let segs: Vec<sim::Segment> = sim::segments(&[bar_toolpath(job, &tp.moves)]);
    let mut marks: Vec<(usize, bool, f64)> = Vec::new();
    // (a run of descents checked on the stock as it was before the run, as on a vise)
    let mut run: Vec<sim::Segment> = Vec::new();
    let tool_of = |t: u32| tool_solid(job, t);
    for seg in &segs {
        if seg.rapid {
            dexel::replay(dx, &std::mem::take(&mut run), &tool_of, 0.25, 0.0);
            continue;
        }
        let f = match tp.moves[seg.move_index] {
            Move::Pose { feed: Some(f), .. } => Some(f),
            Move::Cut { feed, .. } | Move::Line3 { feed, .. } => Some(feed),
            _ => None,
        };
        if let (Some((feed, leave)), Some(f), Some(from), Some(c)) =
            (soft(seg.op), f, seg.from, seg.tool.and_then(cutter_of))
        {
            // (machine Z, or the radius of a move written as (x, r, a))
            let down = if seg.index_a.is_some() {
                seg.to[2] < from[2] - 1e-9
            } else {
                seg.to[1] < from[1] - 1e-9
            };
            if f < feed - 1e-9 && down {
                let allow = job::soft_stock(leave, 2.0 * c.radius());
                let spots = bottom_spots(c.radius(), dx.h);
                let thick = dexel::seg_poses(seg, dx.h)
                    .iter()
                    .skip(1)
                    .any(|&(tip, dir)| {
                        // two directions across the tool's axis
                        let a = if dir[0].abs() < 0.9 {
                            [1.0, 0.0, 0.0]
                        } else {
                            [0.0, 1.0, 0.0]
                        };
                        let u = mesh::cross(dir, a);
                        let un = (u[0] * u[0] + u[1] * u[1] + u[2] * u[2]).sqrt();
                        let u = u.map(|k| k / un);
                        let v = mesh::cross(dir, u);
                        spots.iter().any(|&(i, j)| {
                            let up = c.height(i.dhypot(j)) + allow;
                            dx.solid_at(std::array::from_fn(|k| {
                                tip[k] + u[k] * i + v[k] * j + dir[k] * up
                            }))
                        })
                    });
                marks.push((seg.move_index, !thick, feed));
                run.push(*seg);
                continue;
            }
        }
        run.push(*seg);
        dexel::replay(dx, &std::mem::take(&mut run), &tool_of, 0.25, 0.0);
    }
    dexel::replay(dx, &run, &tool_of, 0.25, 0.0);
    mark_soft(tp, &marks);
}

/// (survey item 45) The descents [`relax_descents`] found in thin stock (`marks`: move index,
/// thin, the cutting feed) fed at the cutting feed, each run of them between
/// [`verify::SOFT_BEGIN`] and [`verify::SOFT_END`] comments (the NC check holds the moves
/// between to the cutting feed), and a note of how many.
fn mark_soft(tp: &mut Toolpath, marks: &[(usize, bool, f64)]) {
    let mut inserts: Vec<(usize, &str)> = Vec::new();
    let mut run: Option<usize> = None;
    let mut last = 0;
    for &(i, relaxed, feed) in marks {
        if relaxed {
            match &mut tp.moves[i] {
                Move::Line3 { feed: f, .. } | Move::Cut { feed: f, .. } => *f = feed,
                Move::Pose { feed: f, .. } => *f = Some(feed),
                _ => {}
            }
            run.get_or_insert(i);
            last = i;
        } else if let Some(first) = run.take() {
            inserts.push((first, verify::SOFT_BEGIN));
            inserts.push((last + 1, verify::SOFT_END));
        }
    }
    if let Some(first) = run {
        inserts.push((first, verify::SOFT_BEGIN));
        inserts.push((last + 1, verify::SOFT_END));
    }
    for &(i, text) in inserts.iter().rev() {
        tp.moves.insert(i, Move::Comment { text: text.into() });
    }
    let n = marks.iter().filter(|m| m.1).count();
    if !marks.is_empty() {
        tp.notes.push(format!(
            "(descents by the stock: {n} of {} descents along the surface fed at the cutting feed; {} into the stock at the plunge feed)",
            marks.len(),
            marks.len() - n
        ));
    }
}

/// How far above the stock a rapid descent into it stops instead (mm).
const DESCENT_CLEAR: f64 = 0.5;

/// How far into the stock a rapid descent's end counts as into it (mm): less is the stock's
/// own height, as a faced level.
const INTO: f64 = 0.01;

/// (the carry-through walkthrough's pocket: its picked face 0.5 mm under the stock's top, the
/// top never faced; it came down by rapid to 0.125 mm above the face, 0.375 mm into the
/// stock) every rapid descent of a 3-axis program (straight down) that would end more than
/// [`INTO`] into the stock as the moves before left it (`hm`, the programs before;
/// this one's moves are cut into it as they go): stopped [`DESCENT_CLEAR`] above it, and
/// fed the rest of the way down at the program's plunge feed (else a third of the next cut's).
/// Said in a warning.
fn guard_descents(job: &Job, hm: &mut sim3::Heightmap3, tp: &mut Toolpath) {
    let cutter_of = |t: u32| tool_cutter(job, t);
    let segs = sim3::segments_of3(&tp.moves, 0);
    // the stock's highest under the tool at (x, y): the cells within its radius less a cell
    // (a pocket's or a contour's walls, a tool's radius off, are beside it, not under it)
    let top_under = |hm: &sim3::Heightmap3, x: f64, y: f64, r: f64| {
        let reach = (r - hm.cell).max(0.0);
        let n = (reach / hm.cell).ceil() as i64;
        let mut top = f64::NEG_INFINITY;
        for i in -n..=n {
            for j in -n..=n {
                let (dx, dy) = (i as f64 * hm.cell, j as f64 * hm.cell);
                if dx * dx + dy * dy <= reach * reach {
                    top = top.max(hm.at(x + dx, y + dy));
                }
            }
        }
        top
    };
    let mut fixes: Vec<(usize, f64, f64)> = Vec::new();
    for (k, seg) in segs.iter().enumerate() {
        let cut = seg.tool.and_then(cutter_of);
        if seg.rapid {
            let (Some(from), Some(c)) = (seg.from, cut.as_ref()) else {
                continue;
            };
            let down = seg.to[2] < from[2] - 1e-9
                && (seg.to[0] - from[0]).abs() < 1e-9
                && (seg.to[1] - from[1]).abs() < 1e-9;
            if !down {
                continue;
            }
            let top = top_under(hm, seg.to[0], seg.to[1], c.radius());
            // (into it: one that ends on it, as at a faced height, is left as planned)
            if seg.to[2] < top - INTO {
                let stop = (top + DESCENT_CLEAR).min(from[2]);
                let feed = segs[k + 1..]
                    .iter()
                    .find(|s| !s.rapid)
                    .and_then(|s| match tp.moves[s.move_index] {
                        Move::Line3 { feed, .. } => Some(feed),
                        _ => None,
                    })
                    .unwrap_or(150.0);
                // (at the program's plunge feed, what the verifier holds its descents to;
                // else a third of the cut's)
                let plunge = tp.plunge_limit.unwrap_or((feed / 3.0).max(30.0)).min(feed);
                fixes.push((seg.move_index, stop, plunge));
            }
            continue;
        }
        sim3::apply_segment3(hm, seg, cut.as_ref(), hm.cell);
    }
    if fixes.is_empty() {
        return;
    }
    for &(i, stop, feed) in fixes.iter().rev() {
        let Move::Rapid3 { x, y, z: Some(z) } = tp.moves[i] else {
            continue;
        };
        let (Some(px), Some(py)) = (
            x.or_else(|| at_xy(&tp.moves[..i]).0),
            y.or_else(|| at_xy(&tp.moves[..i]).1),
        ) else {
            continue;
        };
        let feed_down = Move::Line3 {
            x: px,
            y: py,
            z,
            axis: [0.0, 0.0, 1.0],
            feed,
        };
        if stop > z + 1e-9 {
            tp.moves[i] = Move::Rapid3 {
                x,
                y,
                z: Some(stop),
            };
            tp.moves.insert(i + 1, feed_down);
        } else {
            tp.moves[i] = feed_down;
        }
    }
    tp.notes.push(format!(
        "(Warning: {} rapid descent(s) would have come down into the stock, which stands above where the operation starts there (not faced or cut first): they stop {DESCENT_CLEAR} mm above it and feed the rest of the way)",
        fixes.len()
    ));
}

/// The X and Y the moves end at.
fn at_xy(moves: &[Move]) -> (Option<f64>, Option<f64>) {
    let (mut x, mut y) = (None, None);
    for m in moves {
        match *m {
            Move::Rapid3 { x: a, y: b, .. } => {
                x = a.or(x);
                y = b.or(y);
            }
            Move::Line3 { x: a, y: b, .. } => {
                x = Some(a);
                y = Some(b);
            }
            _ => {}
        }
    }
    (x, y)
}

/// A full cut-off ([`job::Parting`] down to its neck, or right through) leaves nothing on the
/// bar: operations after it (in its program or a later one) would cut air, or the remainder. Its
/// program says so in a warning.
fn cut_off_warnings(job: &Job, tps: &mut [Toolpath]) {
    let ops: Vec<(usize, &Operation)> = job
        .programs
        .iter()
        .enumerate()
        .flat_map(|(p, prog)| prog.operations.iter().map(move |o| (p, o)))
        .collect();
    let Some(k) = ops.iter().position(
        |(_, o)| matches!(o, Operation::Parting(c) if c.through || c.stop_radius <= strategy::PARTING_NECK_MIN),
    ) else {
        return;
    };
    let after = ops.len() - k - 1;
    if after == 0 {
        return;
    }
    let (p, Operation::Parting(c)) = ops[k] else {
        return;
    };
    if let Some(tp) = tps.get_mut(p) {
        tp.notes.push(if c.through {
            format!(
                "(Warning: {after} operation(s) come after the cut-off at X{:.3}: the part is off the bar by then. Put the cut-off last.)",
                c.x
            )
        } else {
            format!(
                "(Warning: {after} operation(s) come after the cut-off at X{:.3}: the part hangs by its neck by then. Put the cut-off last.)",
                c.x
            )
        });
    }
}

/// Load and orient the job's `part.mesh` (path relative to `base_dir`), if any.
pub fn load_mesh(job: &Job, base_dir: &std::path::Path) -> Result<Option<Mesh>, Error> {
    let Some(src) = &job.part.mesh else {
        return Ok(None);
    };
    let mesh = src
        .load(base_dir)
        .map_err(|e| Error::Invalid(e.to_string()))?;
    Ok(Some(mesh))
}

/// Post one toolpath to G-code for `machine`.
pub fn post(tp: &Toolpath, machine: &Machine) -> String {
    post::post(tp, machine)
}

/// Check G-code text against the limits.
pub fn verify_gcode(text: &str, limits: &Limits) -> Vec<Issue> {
    verify::verify(text, limits)
}

/// Limits matching a planned toolpath: its safe radius and slowest plunge feed.
pub fn limits_for(tp: &Toolpath, machine: &Machine) -> Limits {
    let plunge = tp
        .moves
        .iter()
        .filter_map(|m| match m {
            Move::Plunge { feed, .. } => Some(*feed),
            Move::Cut { plunge_cap, .. } => Some(*plunge_cap),
            _ => None,
        })
        .fold(tp.plunge_limit.unwrap_or(f64::INFINITY), f64::min);
    Limits {
        plunge_feed: if plunge.is_finite() { plunge } else { 60.0 },
        // (its G-code's numbers: from the work zero, see post::shift_work_zero)
        safe_r: tp.safe_r - tp.post.as_ref().map_or(0.0, |p| p.origin[2]),
        feed_mode: machine.feed_mode,
        surface_radius_pad: machine.surface_radius_pad,
        ramp_angle: tp.ramp_angle.unwrap_or(0.0),
    }
}

/// How near the part a tool may pass and not be said to cut it in the gouge check (mm): a tool
/// touching a wall, its side square to it, is at the wall's height straight down from it.
pub const GOUGE_TOUCH: f64 = 0.001;

/// Gouge check of one program against the finished part.
#[derive(Debug, Clone, PartialEq)]
pub struct GougeReport {
    pub program: String,
    /// Cut moves checked (moves of tools used by turning, roughing and finishing operations;
    /// knurling and chamfering cut into the part on purpose and are skipped).
    pub moves_checked: usize,
    /// Deepest cut into the part: the smaller of the vertical depth and the distance sideways
    /// (along the bar or round it, to 0.1 mm) to where the tool would clear the part (mm).
    pub max_depth: f64,
    /// Where: `(x, a)`.
    pub at: Option<(f64, f64)>,
    /// The operations that cut into the part by more than a hair ([`GOUGE_SAID`]): their place
    /// in the job (0, 1, ...), their type, how deep and where `(x, a)`.
    pub ops: Vec<(u32, String, f64, (f64, f64))>,
}

/// How deep into the part a cut is said (mm).
pub const GOUGE_SAID: f64 = 0.1;

impl GougeReport {
    /// What is said of them, a line an operation.
    pub fn said(&self) -> Vec<String> {
        self.ops
            .iter()
            .map(|(id, kind, depth, (x, a))| {
                format!(
                    "GOUGE: op {} {kind} cuts {depth:.2} mm into the part, at X {x:.2} A {:.1}",
                    id + 1,
                    a.rem_euclid(360.0)
                )
            })
            .collect()
    }
}

/// Outline with no Bottom set: down to the part's bottom, but no lower than its tool reaches below
/// the top it starts from without its holder (or a shank wider than its flutes, below the neck)
/// coming within [`collision::NEAR_MISS`] of the stock; where the part goes lower, a warning says
/// where it stopped and why. A Bottom set: as set.
fn outline_within_reach(
    job: &Job,
    o: &job::Outline,
    sb: &job::StockBox,
    part: ([f64; 3], [f64; 3]),
    warnings: &mut Vec<String>,
) -> job::Outline {
    let (Some(tool), None) = (job.tool(o.tool), o.bottom) else {
        return o.clone();
    };
    let body = collision::ToolBody::of(tool);
    let shank = body.shank_radius > body.cut_radius + 1e-9;
    let (reach, what) = if shank {
        (body.neck_length, "shank")
    } else {
        (body.stickout, "holder")
    };
    let top = o.top.unwrap_or(sb.max[2]).min(sb.max[2]);
    let lowest = top - (reach - collision::NEAR_MISS).max(0.0);
    if part.0[2] + o.leave_z >= lowest - 1e-9 {
        return o.clone();
    }
    warnings.push(format!(
        "outline: stopped at Z{lowest:.3}, {:.1} mm below the top: lower, T{}'s {what} would reach the stock (the part goes down to Z{:.3}); set its Bottom, or the tool's {}, to go lower",
        top - lowest,
        tool.number,
        part.0[2],
        if shank { "flute length" } else { "stickout" }
    ));
    job::Outline {
        bottom: Some(lowest - o.leave_z),
        ..o.clone()
    }
}

/// (Kiri:Moto set, K3) How low 3D roughing's cut-out pass goes: its floor, no lower than the
/// part, and on a vise no lower than the jaws' top where the tool round the part passes the
/// block's Y faces (as Outline's default bottom).
/// (Kiri:Moto set, K8) The setup's tabs, for a cut-out with none of its own: their centres (the
/// points clicked, and `count` evenly round the part's outline at its bottom), width and height.
fn setup_tab_points(job: &Job, mesh: &Mesh) -> Option<(Vec<[f64; 2]>, f64, f64)> {
    let t = job.tabs.as_ref().filter(|t| t.any())?;
    let part = mesh.bounds()?;
    // (a thin tool: the part's own edge; a grid fine enough, at most about a million points)
    let area = (part.1[0] - part.0[0] + 4.0) * (part.1[1] - part.0[1] + 4.0);
    let h = (area / 1.0e6).sqrt().max(0.1);
    let dc = index_cache::dc3(mesh, None, Cutter::Flat { radius: 0.05 });
    let pts = strategy::outline::tab_places(&dc, part, t.count, &t.at, h);
    (!pts.is_empty()).then_some((pts, t.width, t.height))
}

/// (Kiri:Moto set, K8) The setup's tabs as the app draws them: each one's centre on the part's
/// outline at its bottom, its way along the side and out from it (units), and the tabs' width,
/// height and bottom (the part's). None without tabs or a part.
#[allow(clippy::type_complexity)]
pub fn setup_tab_marks(
    job: &Job,
    mesh: &Mesh,
) -> Option<(Vec<([f64; 2], [f64; 2], [f64; 2])>, f64, f64, f64)> {
    let t = job.tabs.as_ref().filter(|t| t.any())?;
    let part = mesh.bounds()?;
    let area = (part.1[0] - part.0[0] + 4.0) * (part.1[1] - part.0[1] + 4.0);
    let h = (area / 1.0e6).sqrt().max(0.1);
    let dc = index_cache::dc3(mesh, None, Cutter::Flat { radius: 0.05 });
    let marks = strategy::outline::tab_frames(&dc, part, t.count, &t.at, h);
    (!marks.is_empty()).then_some((marks, t.width, t.height, part.0[2]))
}

/// Whether a cut reaching down to `bottom` cuts the part free (to its bottom, within 0.05 mm).
fn cuts_free(mesh: &Mesh, bottom: f64) -> bool {
    mesh.bounds().is_some_and(|b| bottom <= b.0[2] + 0.05)
}

fn rough_cut_out_bottom(
    job: &Job,
    sb: &job::StockBox,
    part: ([f64; 3], [f64; 3]),
    tool: &Cutter,
    floor: f64,
) -> f64 {
    let mut bottom = floor.max(part.0[2]);
    if let Some(grip) = job.jaws {
        let d = 2.0 * tool.radius();
        let jaw_top = sb.min[2] + grip;
        let c = job.jaw_orient().clamp_axis();
        if part.0[c] - d < sb.min[c] || part.1[c] + d > sb.max[c] {
            bottom = bottom.max(jaw_top);
        }
    }
    bottom
}

/// Cuts that reach the vise's jaws: a tool below the jaws' top with its edge past the stock's
/// faces where the jaws stand (the Y faces, or the X faces: [`job::JawOrient`]). One warning per operation, with where. Then the workholding
/// check's ([`holding::holding_check`]: the grip, the carried stock's faces, cuts thinning them,
/// a part cut loose).
pub fn jaw_check(job: &Job, tps: &[Toolpath]) -> Vec<(String, String)> {
    let mut out = jaw_cuts(job, tps);
    out.extend(holding::holding_check(job, tps));
    out
}

fn jaw_cuts(job: &Job, tps: &[Toolpath]) -> Vec<(String, String)> {
    let (Some(sb), Some(grip)) = (job.stock_box, job.jaws) else {
        return Vec::new();
    };
    let top = sb.min[2] + grip;
    let (c, a) = (job.jaw_orient().clamp_axis(), job.jaw_orient().along_axis());
    let mut out = Vec::new();
    for tp in tps {
        let mut tool = None;
        let mut op = String::new();
        let mut seen = std::collections::HashSet::new();
        for m in &tp.moves {
            match m {
                Move::ToolChange { tool: t, .. } => tool = Some(*t),
                Move::Operation { kind, id, .. } => op = format!("{kind} (#{})", id + 1),
                Move::Line3 { x, y, z, .. } if *z < top - 1e-6 => {
                    let r = tool
                        .and_then(|t| job.tool(t))
                        .and_then(|d| cutter_for(0, d.shape).ok())
                        .map_or(0.0, |c| c.radius());
                    let p = [*x, *y];
                    if p[a] + r < sb.min[a] || p[a] - r > sb.max[a] {
                        continue;
                    }
                    let into_jaw = p[c] - r < sb.min[c] - 1e-6 || p[c] + r > sb.max[c] + 1e-6;
                    if into_jaw && seen.insert(op.clone()) {
                        out.push((
                            tp.name.clone(),
                            format!("{op} cuts into the vise jaws: Z{z:.3} below their top (Z{top:.3}) at X{x:.3} Y{y:.3}"),
                        ));
                    }
                }
                _ => {}
            }
        }
    }
    out
}

/// Check every program against the part surface (the mesh if given, else the revolved
/// profile) with a drop-cutter for each tool.
pub fn gouge_check(
    job: &Job,
    tps: &[Toolpath],
    mesh: Option<&Mesh>,
) -> Result<Vec<GougeReport>, Error> {
    gouge_check_with(job, tps, mesh, None)
}

/// [`gouge_check`], taking up where the run before (in `cache`) checked the same: only the
/// operations from the first one changed (or whose moves before changed) are checked again,
/// the reports the same as a check from the start (see [`check_cache`]).
pub fn gouge_check_cached(
    job: &Job,
    tps: &[Toolpath],
    mesh: Option<&Mesh>,
    cache: &mut CheckCache,
) -> Result<Vec<GougeReport>, Error> {
    cache.gouge.begin();
    let out = gouge_check_with(job, tps, mesh, Some(cache));
    cache.gouge.end();
    out
}

/// Whether an operation's turned poses are checked between ([`job::PoseCheck::Between`]).
fn checks_between(o: &Operation) -> bool {
    let p = match o {
        Operation::RotaryWall(w) => w.pose_check,
        Operation::RotaryAdaptiveFinish(f) => f.pose_check,
        Operation::RotaryFlowline(f) => f.pose_check,
        _ => return false,
    };
    p == job::PoseCheck::Between
}

/// The steps of a move from one turned pose to the next (machine tip, A, the tool's direction
/// in the part) where the tool turns over 1 degree: the move cut into steps of at most 1 degree
/// (at most 64), the tip and A going straight as the machine takes them; the steps inside.
fn between_poses(
    (q0, a0, d0): ([f64; 3], f64, [f64; 3]),
    (q1, a1, d1): ([f64; 3], f64, [f64; 3]),
) -> Vec<([f64; 3], f64)> {
    let dot = (d0[0] * d1[0] + d0[1] * d1[1] + d0[2] * d1[2]).clamp(-1.0, 1.0);
    let turn = dot.acos().to_degrees().max((a1 - a0).abs());
    if turn <= 1.0 {
        return Vec::new();
    }
    let n = (turn.ceil() as usize).min(64);
    (1..n)
        .map(|i| {
            let s = i as f64 / n as f64;
            (
                std::array::from_fn(|k| q0[k] + (q1[k] - q0[k]) * s),
                a0 + (a1 - a0) * s,
            )
        })
        .collect()
}

/// How deep a tool `deficit` below the drop-cutter's height is in the part: the smaller of that
/// and the distance sideways to where it clears (`clear(d)`: it does, within [`GOUGE_TOUCH`], `d`
/// mm to one side or another), searched from 0.1 µm to 0.1 mm. A hair into a steep wall is deep
/// straight down; a tool touching a wall, its side square to it, does not cut it. Past the
/// search it is the vertical reading: 0.15 mm into a steep wall reads the wall's height.
///
/// `deepest`: the deepest found so far, which a reading no deeper than does not change. Where
/// the search would stop at or before it, it is not walked: `deepest` comes back (along a
/// wall rubbed by a few hundredths, every pose walked the steps to there, 4 drops each).
fn sideways_depth(deficit: f64, deepest: f64, clear: impl Fn(f64) -> bool) -> f64 {
    // (well inside, not a wall's hair: not searched step by step. Also from a tenth of a
    // micron: a ball wedged between a shoulder's face and the slope beside it, touching both,
    // clears a hair either way and not 0.1 mm, and read the face's height: op_sculpt 1.57 mm,
    // op_impeller 0.50; the bulb there rises two microns a micron along)
    if deficit <= deepest || !(clear(0.1) || clear(0.0001)) {
        return deficit;
    }
    // (the step at or under `deepest`: where it clears, the walk stops there or sooner)
    let s = ((deepest / 0.0005 + 1e-6).floor() as usize).min(200);
    let step = if s >= 1 && s as f64 * 0.0005 <= deepest {
        Some(s as f64 * 0.0005)
    } else {
        (deepest >= 0.0001).then_some(0.0001)
    };
    if step.is_some_and(&clear) {
        return deepest;
    }
    for d in std::iter::once(0.0001).chain((1..=200).map(|s| s as f64 * 0.0005)) {
        if clear(d) {
            return deficit.min(d);
        }
    }
    deficit
}

fn gouge_check_with(
    job: &Job,
    tps: &[Toolpath],
    mesh: Option<&Mesh>,
    mut cache: Option<&mut CheckCache>,
) -> Result<Vec<GougeReport>, Error> {
    phase("gouge check");
    let _indexes = index_cache::scope();
    let revolved;
    let surface = match (mesh, &job.part.profile) {
        (Some(m), _) => m,
        (None, Some(p)) => {
            revolved = Mesh::revolve(p, PROFILE_SEGMENTS);
            &revolved
        }
        (None, None) => return Ok(Vec::new()),
    };
    let mut cutters: std::collections::HashMap<u32, std::rc::Rc<DropCutter>> = Default::default();
    let mut out = Vec::new();
    // (by operation, not by tool: one tool may cut a knurl on purpose and finish the part)
    let all: Vec<&Operation> = job.programs.iter().flat_map(|p| &p.operations).collect();
    // (the marks' keys: the part, the job but its programs)
    let base = cache.as_ref().map(|_| {
        let mut h = check_cache::job_base(job);
        use std::hash::Hash;
        index_cache::fingerprint(surface).hash(&mut h);
        surface.triangles.len().hash(&mut h);
        h
    });
    for (tp, prog) in tps.iter().zip(&job.programs) {
        let is_checked = |o: &Operation| {
            matches!(
                o,
                Operation::RotaryTurning(_)
                    | Operation::RotaryParallel(_)
                    | Operation::RotaryFlowline(_)
                    | Operation::RotaryWall(_)
                    | Operation::RotaryAdaptiveFinish(_)
                    | Operation::RotaryRough(_)
                    | Operation::RotaryPocket(_)
                    | Operation::Parting(_)
            )
        };
        // (Mar's impeller) indexed 3+1 roughing on the 4th axis: its moves checked too, the
        // part turned to each angle and dropped on from above
        let is_indexed = |o: &Operation| matches!(o, Operation::Rough3d(r) if !r.indexes.is_empty() || r.index_count > 0);
        let mut rep = GougeReport {
            program: tp.name.clone(),
            moves_checked: 0,
            max_depth: 0.0,
            at: None,
            ops: Vec::new(),
        };
        // the operation it is in: its place, its deepest
        let mut cur: Option<(u32, &Operation)> = None;
        let mut deepest = (0.0f64, (0.0, 0.0));
        let mut loaded: Option<u32> = None;
        // (a parting's chamfer cuts the part's edge on purpose)
        let mut on_purpose = false;
        let close =
            |rep: &mut GougeReport, cur: Option<(u32, &Operation)>, d: (f64, (f64, f64))| {
                let Some((id, o)) = cur else { return };
                if d.0 > GOUGE_SAID {
                    rep.ops.push((id, op_name(o).to_string(), d.0, d.1));
                }
            };
        // the cutters checked for the operation it is in, with the tool loaded
        let set = |loaded: Option<u32>,
                   cur: Option<(u32, &Operation)>,
                   cutters: &mut std::collections::HashMap<u32, std::rc::Rc<DropCutter>>|
         -> (Option<u32>, Option<(u32, Cutter)>) {
            let (Some(t), Some((_, o))) = (loaded, cur) else {
                return (None, None);
            };
            let Some(c) = tool_cutter(job, t) else {
                return (None, None);
            };
            if is_checked(o) {
                cutters
                    .entry(t)
                    .or_insert_with(|| index_cache::rotary(surface, c, 0.0));
                (Some(t), None)
            } else {
                (None, is_indexed(o).then_some((t, c)))
            }
        };
        let mut turned = TurnedDrops::default();
        let mut itool: Option<(u32, Cutter)> = None;
        let (mut x, mut r, mut a) = (None::<f64>, None::<f64>, 0.0);
        let mut tool: Option<u32> = None;
        // (rotary wall finishing with the tool upright off the axis: its poses dropped on
        // along the tool's own line)
        let off_axis = prog.operations.iter().any(|o| match o {
            Operation::RotaryWall(w) => w.y_offset != 0.0 || w.follow_walls || w.flank,
            Operation::RotaryAdaptiveFinish(f) => f.follow_walls,
            Operation::RotaryFlowline(f) => {
                f.sides != job::FlowSides::OverAxis
                    || (f.passes != job::FlowPasses::Angle && !f.faces.is_empty())
            }
            _ => false,
        });
        let mut offset_dc: std::collections::HashMap<u32, std::rc::Rc<OffsetDrop>> =
            Default::default();
        // (the turned pose before: machine tip, A and the tool's direction in the part, for an
        // operation that checks the moves between poses)
        let mut last_pose: Option<([f64; 3], f64, [f64; 3])> = None;
        // the marks: before each operation's marker (its moves before, each operation as it
        // starts), and at the end; the latest of the run before taken up
        let mut bounds: Vec<(usize, u64)> = Vec::new();
        let mut end_key = 0;
        let mut k0 = 0;
        if let (Some(c), Some(base)) = (cache.as_deref_mut(), base.as_ref()) {
            use std::hash::{Hash, Hasher};
            let mut h = base.clone();
            off_axis.hash(&mut h);
            for (k, m) in tp.moves.iter().enumerate() {
                if let Move::Operation { id, .. } = m {
                    bounds.push((k, h.finish()));
                    serde_json::to_string(&all.get(*id as usize))
                        .unwrap_or_default()
                        .hash(&mut h);
                }
                check_cache::hash_move(&mut h, m);
            }
            "end".hash(&mut h);
            end_key = h.finish();
            let found = c
                .gouge
                .find(end_key)
                .map(|m| (bounds.len(), m))
                .or_else(|| {
                    bounds
                        .iter()
                        .enumerate()
                        .rev()
                        .find_map(|(j, b)| c.gouge.find(b.1).map(|m| (j, m)))
                });
            match found {
                Some((j, m)) => {
                    let m = m.clone();
                    k0 = m.at;
                    rep = GougeReport {
                        program: tp.name.clone(),
                        ..m.rep
                    };
                    cur = m.cur.and_then(|id| all.get(id as usize).map(|o| (id, *o)));
                    (deepest, loaded, on_purpose, tool, itool) =
                        (m.deepest, m.loaded, m.on_purpose, m.tool, m.itool);
                    (x, r, a) = (m.x, m.r, m.a);
                    c.gouge.carry(bounds[..j].iter().map(|b| b.1));
                    c.gouge.resumed += 1;
                    bounds.drain(..j);
                }
                None => c.gouge.fresh += 1,
            }
        }
        // (on every core: the cuts' answers asked ahead, see crate::prefetch)
        let ahead = gouge_ahead(
            job,
            &tp.moves[k0.min(tp.moves.len())..],
            surface,
            &all,
            (x, r, a),
            (loaded, cur.map(|c| c.1), on_purpose),
        );
        let mut bi = 0;
        prefetch::using(ahead, || {
            for (k, m) in tp.moves.iter().enumerate().skip(k0) {
                if bi < bounds.len() && bounds[bi].0 == k {
                    if let Some(c) = cache.as_deref_mut() {
                        c.gouge.keep(
                            bounds[bi].1,
                            check_cache::GougeMark {
                                at: k,
                                rep: rep.clone(),
                                cur: cur.map(|c| c.0),
                                deepest,
                                loaded,
                                on_purpose,
                                tool,
                                itool,
                                x,
                                r,
                                a,
                            },
                        );
                    }
                    bi += 1;
                }
                if !matches!(m, Move::Pose { .. }) {
                    last_pose = None;
                }
                if let (Move::Pose { tip, axis, .. }, Some(t), true) = (m, tool, itool.is_none()) {
                    if off_axis {
                        if let Ok(na) = kinematics::solve_a(*axis, a) {
                            a = na;
                            let q = kinematics::to_machine(*tip, na);
                            // (where the tool is for a cut after it: rotary adaptive finishing's
                            // levels go from poses back to cuts over the axis)
                            (x, r) = (Some(q[0]), Some(q[2]));
                            if let std::collections::hash_map::Entry::Vacant(e) = offset_dc.entry(t)
                            {
                                if let Some(c) = tool_cutter(job, t) {
                                    e.insert(index_cache::offset(surface, c));
                                }
                            }
                            if let Some(dc) = offset_dc.get(&t) {
                                rep.moves_checked += 1;
                                let between = cur.is_some_and(|c| checks_between(c.1));
                                let mut at = vec![(q, na)];
                                if let (true, Some(l)) = (between, last_pose) {
                                    at.extend(between_poses(l, (q, na, *axis)));
                                }
                                for (q, na) in at {
                                    let deficit = dc.tip(q[0], na, q[1], 0.0) - q[2];
                                    if deficit <= deepest.0 {
                                        continue;
                                    }
                                    // sideways (along the bar, or across it) to where the tool
                                    // clears the part, as for the cuts: a ball one radius off a
                                    // face square to it (a blade's end face) only touches it
                                    let ok = q[2] + GOUGE_TOUCH;
                                    let depth = sideways_depth(deficit, deepest.0, |d| {
                                        dc.tip(q[0] - d, na, q[1], 0.0) <= ok
                                            || dc.tip(q[0] + d, na, q[1], 0.0) <= ok
                                            || dc.tip(q[0], na, q[1] - d, 0.0) <= ok
                                            || dc.tip(q[0], na, q[1] + d, 0.0) <= ok
                                    });
                                    if depth > deepest.0 {
                                        deepest = (depth, (q[0], na));
                                    }
                                    if depth > rep.max_depth {
                                        rep.max_depth = depth;
                                        rep.at = Some((q[0], na));
                                    }
                                }
                            }
                            last_pose = Some((q, na, *axis));
                        }
                        continue;
                    }
                }
                if let Move::Pose { tip, axis, .. } = *m {
                    if let (Some((n, c)), Ok(na)) = (itool, kinematics::solve_a(axis, a)) {
                        a = na;
                        let dc = turned.at(n, (na * 1000.0).round() / 1000.0, surface, c);
                        let q = kinematics::to_machine(tip, na);
                        rep.moves_checked += 1;
                        let deficit = dc.z_at(q[0], q[1], f64::NEG_INFINITY) - q[2];
                        if deficit > deepest.0 {
                            deepest = (deficit, (q[0], na));
                        }
                        if deficit > rep.max_depth {
                            rep.max_depth = deficit;
                            rep.at = Some((q[0], na));
                        }
                    }
                    continue;
                }
                match *m {
                    Move::ToolChange { tool: t, .. } => {
                        loaded = Some(t);
                        (tool, itool) = set(loaded, cur, &mut cutters);
                    }
                    Move::Operation { id, .. } => {
                        close(&mut rep, cur, deepest);
                        cur = all.get(id as usize).map(|o| (id, *o));
                        deepest = (0.0, (0.0, 0.0));
                        on_purpose = false;
                        (tool, itool) = set(loaded, cur, &mut cutters);
                        if itool.is_none() {
                            turned.let_go();
                        }
                    }
                    Move::Comment { ref text } => {
                        if matches!(cur, Some((_, Operation::Parting(_)))) {
                            on_purpose = text.contains("chamfer");
                        }
                    }
                    Move::Stop { .. } | Move::Dwell { .. } => {}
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
                    } => {
                        if let (Some(dc), Some(x0), Some(r0)) = (
                            tool.filter(|_| !on_purpose).and_then(|t| cutters.get(&t)),
                            x,
                            r,
                        ) {
                            rep.moves_checked += 1;
                            for k in 1..=4 {
                                let t = k as f64 / 4.0;
                                let (xi, ri, ai) =
                                    (x0 + (nx - x0) * t, r0 + (nr - r0) * t, a + (na - a) * t);
                                let deficit = dc.radius_at(xi, ai, 0.0) - ri;
                                if deficit <= deepest.0 {
                                    continue;
                                }
                                // sideways (along the bar, or round it) to where the tool clears
                                // the part (walls: a hair into a steep one is deep straight down)
                                let depth = sideways_depth(deficit, deepest.0, |d: f64| {
                                    let da = (d / ri.max(0.5)).to_degrees();
                                    let ok = ri + GOUGE_TOUCH;
                                    dc.radius_at(xi - d, ai, 0.0) <= ok
                                        || dc.radius_at(xi + d, ai, 0.0) <= ok
                                        || dc.radius_at(xi, ai - da, 0.0) <= ok
                                        || dc.radius_at(xi, ai + da, 0.0) <= ok
                                });
                                if depth > deepest.0 {
                                    deepest = (depth, (xi, ai));
                                }
                                if depth > rep.max_depth {
                                    rep.max_depth = depth;
                                    rep.at = Some((xi, ai));
                                }
                            }
                        }
                        x = Some(nx);
                        r = Some(nr);
                        a = na;
                    }
                    Move::Rapid3 { .. }
                    | Move::Line3 { .. }
                    | Move::YOffset { .. }
                    | Move::Pose { .. } => {}
                }
            }
        });
        close(&mut rep, cur, deepest);
        if let Some(c) = cache.as_deref_mut() {
            c.gouge.keep(
                end_key,
                check_cache::GougeMark {
                    at: tp.moves.len(),
                    rep: rep.clone(),
                    cur: None,
                    deepest,
                    loaded,
                    on_purpose,
                    tool,
                    itool,
                    x,
                    r,
                    a,
                },
            );
        }
        out.push(rep);
    }
    Ok(out)
}

/// The answers the gouge check of the rotary cuts in `moves` will ask (each cut's quarter
/// points, and the search sideways where one is below the part), asked ahead on every core in
/// pieces ([`prefetch`]): the cuts found as [`gouge_check_with`] walks the moves, from where
/// it is (`at`: X, radius, A; `state`: the tool loaded, the operation, a parting's chamfer).
fn gouge_ahead(
    job: &Job,
    moves: &[Move],
    surface: &Mesh,
    all: &[&Operation],
    at: (Option<f64>, Option<f64>, f64),
    state: (Option<u32>, Option<&Operation>, bool),
) -> prefetch::Answers {
    if !prefetch::can() {
        return Default::default();
    }
    let checked = |o: &Operation| {
        matches!(
            o,
            Operation::RotaryTurning(_)
                | Operation::RotaryParallel(_)
                | Operation::RotaryFlowline(_)
                | Operation::RotaryWall(_)
                | Operation::RotaryAdaptiveFinish(_)
                | Operation::RotaryRough(_)
                | Operation::RotaryPocket(_)
                | Operation::Parting(_)
        )
    };
    let ((mut x, mut r, mut a), (mut loaded, mut cur, mut on_purpose)) = (at, state);
    let mut dcs: Vec<(u32, std::rc::Rc<DropCutter>)> = Vec::new();
    let mut cuts: Vec<(usize, [f64; 6])> = Vec::new();
    let mut pick = |loaded: Option<u32>, cur: Option<&Operation>| -> Option<usize> {
        let (t, o) = (loaded?, cur?);
        if !checked(o) {
            return None;
        }
        let c = tool_cutter(job, t)?;
        if let Some(k) = dcs.iter().position(|d| d.0 == t) {
            return Some(k);
        }
        dcs.push((t, index_cache::rotary(surface, c, 0.0)));
        Some(dcs.len() - 1)
    };
    let mut dc = pick(loaded, cur);
    for m in moves {
        match *m {
            Move::ToolChange { tool, .. } => {
                loaded = Some(tool);
                dc = pick(loaded, cur);
            }
            Move::Operation { id, .. } => {
                cur = all.get(id as usize).copied();
                on_purpose = false;
                dc = pick(loaded, cur);
            }
            Move::Comment { ref text } => {
                if matches!(cur, Some(Operation::Parting(_))) {
                    on_purpose = text.contains("chamfer");
                }
            }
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
            } => {
                if let (Some(k), Some(x0), Some(r0), false) = (dc, x, r, on_purpose) {
                    cuts.push((k, [x0, r0, a, nx, nr, na]));
                }
                (x, r, a) = (Some(nx), Some(nr), na);
            }
            Move::Pose { axis, .. } => {
                if let Ok(na) = kinematics::solve_a(axis, a) {
                    a = na;
                }
            }
            _ => {}
        }
    }
    const PIECE: usize = 256;
    let starts: Vec<usize> = (0..cuts.len()).step_by(PIECE).collect();
    let dcs: Vec<&DropCutter> = dcs.iter().map(|d| &*d.1).collect();
    prefetch::ahead(&starts, |&s| {
        let mut deepest = 0.0f64;
        for &(k, [x0, r0, a0, nx, nr, na]) in &cuts[s..(s + PIECE).min(cuts.len())] {
            let dc = dcs[k];
            for k in 1..=4 {
                let t = k as f64 / 4.0;
                let (xi, ri, ai) = (x0 + (nx - x0) * t, r0 + (nr - r0) * t, a0 + (na - a0) * t);
                let deficit = dc.radius_at(xi, ai, 0.0) - ri;
                if deficit <= deepest {
                    continue;
                }
                // (the check's own search, so that it asks the same)
                let depth = sideways_depth(deficit, deepest, |d: f64| {
                    let da = (d / ri.max(0.5)).to_degrees();
                    let ok = ri + GOUGE_TOUCH;
                    dc.radius_at(xi - d, ai, 0.0) <= ok
                        || dc.radius_at(xi + d, ai, 0.0) <= ok
                        || dc.radius_at(xi, ai - da, 0.0) <= ok
                        || dc.radius_at(xi, ai + da, 0.0) <= ok
                });
                deepest = deepest.max(depth);
            }
        }
    })
}

/// The part turned to the angles of an indexed roughing, to drop on: tens of megabytes each of a
/// fine one, so one at a time as a roughing goes from angle to angle; more kept only where a program
/// comes back to one.
#[derive(Default)]
struct TurnedDrops {
    made: std::collections::HashSet<(u32, u64)>,
    list: Vec<((u32, f64), std::rc::Rc<strategy::three_axis::DropCutter3>)>,
    /// How often one given up was asked for again: twice as many kept each time.
    doubled: u32,
}

impl TurnedDrops {
    #[inline(never)]
    fn at(
        &mut self,
        tool: u32,
        angle: f64,
        surface: &Mesh,
        c: Cutter,
    ) -> &strategy::three_axis::DropCutter3 {
        let key = (tool, angle);
        let at = match self.list.iter().position(|(k, _)| *k == key) {
            Some(at) => at,
            None => {
                if !self.made.insert((tool, angle.to_bits())) {
                    self.doubled += 1;
                }
                let keep = 1usize << self.doubled.min(16);
                // (the ones before given up first: never one more than are kept)
                self.list
                    .drain(..(self.list.len() + 1).saturating_sub(keep));
                self.list
                    .push((key, index_cache::dc3(surface, Some(angle), c)));
                self.list.len() - 1
            }
        };
        &self.list[at].1
    }

    #[inline(never)]
    fn let_go(&mut self) {
        self.list = Vec::new();
    }
}

/// Operation tags (id + 1, as the simulations record them) of operations meant to cut
/// below the part model: those the registry marks as shaping the part (knurls, chamfers,
/// engraving, V-carving) and, on a rotary setup, indexed 3-axis features.
pub fn intended_tags(job: &Job, tps: &[Toolpath]) -> std::collections::HashSet<u16> {
    let mut out = std::collections::HashSet::new();
    for tp in tps {
        for m in &tp.moves {
            if let Move::Operation { id, kind, .. } = m {
                let t = ops::find(kind);
                let feature = t.is_some_and(|t| {
                    t.shapes_part || (job.stock_box.is_none() && t.machine_needs.contains(&"xyz"))
                });
                if feature {
                    out.insert((id + 1).min(u16::MAX as u32) as u16);
                }
            }
        }
    }
    out
}

/// The grid [`simulate_job`] uses for this job (the part's X range plus 3 mm each side).
pub fn sim_grid(job: &Job, mesh: Option<&Mesh>, dx: f64, na: usize) -> Result<sim::Grid, Error> {
    let (lo, hi) = match (mesh, &job.part.profile) {
        (Some(m), _) => {
            let (lo, hi) = m
                .bounds()
                .ok_or_else(|| Error::Invalid("empty mesh".into()))?;
            (lo[0], hi[0])
        }
        (None, Some(p)) => {
            let g = RevolvedProfile::new(p, job.stock.radius);
            (g.x_min(), g.x_max())
        }
        // (Mar's carry-through: the cut piece of the setup before, no model) the stock's own
        (None, None) => (-job.stock.length, 0.0),
    };
    Ok(sim::Grid::new(lo - 3.0, hi + 3.0, dx, na))
}

/// Simulation of a whole job on a radial heightmap, programs in order on the same stock.
#[derive(Debug, Clone)]
pub struct JobSim {
    pub stock: sim::RadialMap,
    pub part: sim::Part,
    /// Stock after each program, with its statistics.
    pub programs: Vec<(String, sim::SimStats, sim::Deviation)>,
    /// Holder and shank collisions per program (G-code lines not filled in).
    pub collisions: Vec<collision::CollisionReport>,
    /// The stock's radii after each program (the page shows each program's result: kept here
    /// rather than simulated a second time)
    pub after: Vec<Vec<f32>>,
}

/// Simulate `tps` (from [`plan_with_mesh`]) on stock of `job.stock.radius`. The grid spans the
/// part's X range plus 3 mm each side with cells `dx` mm long and `na` around. Deviations are
/// measured over the part's X range; `tol` is the gouge threshold (mm).
pub fn simulate_job(
    job: &Job,
    tps: &[Toolpath],
    mesh: Option<&Mesh>,
    dx: f64,
    na: usize,
    tol: f64,
) -> Result<JobSim, Error> {
    if job.stock_box.is_some() {
        return Err(Error::Invalid(
            "the machining simulation doesn't handle 3-axis (box stock) setups yet \
             (the engine's sim3::Heightmap3 does, for tests)"
                .into(),
        ));
    }
    let (x_lo, x_hi, part_fn): (f64, f64, Box<dyn Fn(sim::Grid) -> sim::Part>) =
        match (mesh, &job.part.profile) {
            (Some(m), _) => {
                let (lo, hi) = m
                    .bounds()
                    .ok_or_else(|| Error::Invalid("empty mesh".into()))?;
                (lo[0], hi[0], Box::new(move |g| sim::Part::from_mesh(g, m)))
            }
            (None, Some(p)) => {
                let geom = RevolvedProfile::new(p, job.stock.radius);
                (
                    geom.x_min(),
                    geom.x_max(),
                    Box::new(move |g| sim::Part::from_profile(g, &geom, &p.points)),
                )
            }
            // (Mar's carry-through: the cut piece of the setup before, no model) the stock's
            // own X range, nothing to compare it with (no material left counted, no gouge)
            (None, None) => (
                -job.stock.length,
                0.0,
                Box::new(|g| sim::Part::from_mesh(g, &Mesh::default())),
            ),
        };
    let grid = sim::Grid::new(x_lo - 3.0, x_hi + 3.0, dx, na);
    if grid.len() > sim::MAX_CELLS {
        return Err(Error::Invalid(format!(
            "simulation grid too fine: {} cells (limit {})",
            grid.len(),
            sim::MAX_CELLS
        )));
    }
    let part = part_fn(grid);
    let mut stock = sim::RadialMap::of_job(grid, job);
    let cutters = |t: u32| tool_cutter(job, t);
    let intended = intended_tags(job, tps);
    let bodies = |t: u32| job.tool(t).map(collision::ToolBody::of);
    let bar = (job.stock.radius, -job.stock.length, 0.0);
    let mut programs = Vec::new();
    let mut collisions = Vec::new();
    let mut after = Vec::new();
    // (its work: each move simulated, then each replayed on the 3D stock that confirms rapids)
    let moves: usize = tps
        .iter()
        .map(|tp| sim::segments(std::slice::from_ref(tp)).len())
        .sum();
    let began = work_begin(if job.carried.is_none() {
        2 * moves
    } else {
        moves
    });
    for tp in tps {
        let (st, rep) = collision::simulate_rotary(
            &mut stock,
            tp,
            &cutters,
            &bodies,
            (dx * 2.0).min(0.1),
            bar,
            false,
            job.fixture.as_ref(),
        );
        let dev = sim::deviation_with(&stock, &part, x_lo, x_hi, tol, &|t| intended.contains(&t));
        programs.push((tp.name.clone(), st, dev));
        collisions.push(rep);
        after.push(stock.r.clone());
    }
    // (the radial map keeps only the stock's highest point along each ray from the axis: a
    // rapid beside or under what stands over it, in a pocket an indexed 3+1 roughing cut from
    // the side or under a blade, reads as through stock when it is not; Mar's impeller showed
    // 9 in red. The rapids it flags are confirmed on the 3D stock, a tri-dexel of the bar cut
    // by every move before them, and only those it confirms are counted.)
    if job.carried.is_none() {
        let mut st: Vec<&mut sim::SimStats> = programs.iter_mut().map(|p| &mut p.1).collect();
        confirm_rapids_3d(job, tps, &mut st);
    }
    work_end(began);
    Ok(JobSim {
        stock,
        part,
        programs,
        collisions,
        after,
    })
}

/// The rapids through the stock of each program of a rotary job, found as [`simulate_job`]
/// finds them (the web app's simulation): each program on the radial map of the stock the ones
/// before it left, the tool's cutter swept along each rapid, and those it flags confirmed on the
/// 3D stock. Only the rapids: no deviation from the part, no collisions, and the 3D replay only
/// when the radial map flags one (the command line's `run`, which checks the rest itself).
/// Per program: its name and the moves through the stock.
pub fn rapids_through_stock(
    job: &Job,
    tps: &[Toolpath],
    mesh: Option<&Mesh>,
    dx: f64,
    na: usize,
) -> Result<Vec<(String, Vec<usize>)>, Error> {
    if job.stock_box.is_some() {
        return Err(Error::Invalid(
            "not a rotary setup: a block's rapids are simulate_block_job's".into(),
        ));
    }
    let (x_lo, x_hi) = match (mesh, &job.part.profile) {
        (Some(m), _) => {
            let (lo, hi) = m
                .bounds()
                .ok_or_else(|| Error::Invalid("empty mesh".into()))?;
            (lo[0], hi[0])
        }
        (None, Some(p)) => {
            let geom = RevolvedProfile::new(p, job.stock.radius);
            (geom.x_min(), geom.x_max())
        }
        (None, None) => (-job.stock.length, 0.0),
    };
    let grid = sim::Grid::new(x_lo - 3.0, x_hi + 3.0, dx, na);
    if grid.len() > sim::MAX_CELLS {
        return Err(Error::Invalid(format!(
            "simulation grid too fine: {} cells (limit {})",
            grid.len(),
            sim::MAX_CELLS
        )));
    }
    let mut stock = sim::RadialMap::of_job(grid, job);
    let cutters = |t: u32| job.tool(t).and_then(|d| cutter_for(t, d.shape).ok());
    let mut stats: Vec<sim::SimStats> = tps
        .iter()
        .map(|tp| sim::simulate(&mut stock, tp, &cutters, (dx * 2.0).min(0.1)))
        .collect();
    let flagged = stats
        .iter()
        .any(|s| !s.rapid_hits.is_empty() || !s.rapid_grazes.is_empty());
    if flagged && job.carried.is_none() {
        let mut st: Vec<&mut sim::SimStats> = stats.iter_mut().collect();
        confirm_rapids_3d(job, tps, &mut st);
    }
    Ok(tps
        .iter()
        .zip(stats)
        .map(|(tp, s)| (tp.name.clone(), s.rapid_hits))
        .collect())
}

/// A 3-axis (box stock) job simulated: the block after each program, as the web app's batch
/// simulation shows it ([`simulate_block_job`]).
pub struct BlockSim {
    /// The stock after the last program.
    pub stock: sim3::Heightmap3,
    /// The part's top over each cell (`None` where there is no part).
    pub part: Vec<Option<f64>>,
    pub programs: Vec<BlockProgram>,
}

/// One program of a [`BlockSim`].
pub struct BlockProgram {
    pub name: String,
    pub stats: sim::SimStats,
    /// Material left above the part and gouges below it; cells cut below the part on purpose
    /// (engraving, drilled holes and the like, [`intended_tags`]) are left out.
    pub deviation: sim::Deviation,
    /// Holder and shank collisions: with the stock, the vise's jaws or a fixture.
    pub collision: collision::CollisionReport,
    /// The block's top after this program, a cell each (row-major, as [`sim3::Heightmap3::z`]).
    pub z: Vec<f32>,
}

/// Simulate `tps` (from [`plan_with_mesh`]) on a 3-axis job's block, `cell` mm a cell: each
/// program in turn on the stock the one before left, with the jaws and the fixture, as the web
/// app does (its `simulate`). `tol` is the gouge threshold (mm).
pub fn simulate_block_job(
    job: &Job,
    tps: &[Toolpath],
    mesh: Option<&Mesh>,
    cell: f64,
    tol: f64,
) -> Result<BlockSim, Error> {
    let sb = job
        .stock_box
        .ok_or_else(|| Error::Invalid("not a 3-axis (box stock) setup: use simulate_job".into()))?;
    let mut hm = sim3::Heightmap3::of_job(job, &sb, cell.max(0.005));
    if hm.z.len() > sim::MAX_CELLS {
        return Err(Error::Invalid(format!(
            "simulation grid too fine: {} cells (limit {})",
            hm.z.len(),
            sim::MAX_CELLS
        )));
    }
    let part = mesh
        .map(|m| sim3::part_top(&hm, m))
        .unwrap_or_else(|| vec![None; hm.z.len()]);
    let cutters = |t: u32| tool_cutter(job, t);
    let bodies = |t: u32| job.tool(t).map(collision::ToolBody::of);
    let step = (hm.cell * 0.5).min(0.1);
    let intended = intended_tags(job, tps);
    let mut programs = Vec::new();
    // (survey item 49) the cells the corner reliefs asked for reach, so far
    let mut relief = vec![false; hm.z.len()];
    for tp in tps {
        sim3::mark_reliefs(&hm, &tp.reliefs, &mut relief);
        let (stats, coll) = collision::simulate_block(
            &mut hm,
            tp,
            &cutters,
            &bodies,
            step,
            sb.max[2],
            job.jaws.map(|g| (sb, sb.min[2] + g)),
            job.fixture.as_ref(),
        );
        let deviation = sim3::deviation3_mesh_reliefs(
            &hm,
            &part,
            tol,
            &|t| intended.contains(&t),
            mesh,
            &relief,
        );
        programs.push(BlockProgram {
            name: tp.name.clone(),
            stats,
            deviation,
            collision: coll,
            z: hm.z.iter().map(|&v| v as f32).collect(),
        });
    }
    Ok(BlockSim {
        stock: hm,
        part,
        programs,
    })
}

/// Holder and shank collisions of each program ([`collision`]), from a material-removal
/// simulation of its own: rotary stock 0.3 mm by 2° over the whole bar, 3-axis stock at the
/// "coarse" cell size, tool positions 0.4 mm apart. It is skipped when no move brings a
/// shank or holder below the stock's top. Each collision carries its move's G-code line as
/// `machine` posts it. A program with none says how many moves pass within
/// [`collision::NEAR_MISS`] of it (a near miss).
pub fn collision_check(
    job: &Job,
    tps: &[Toolpath],
    machine: &Machine,
) -> Result<Vec<collision::CollisionReport>, Error> {
    collision_check_with(job, tps, machine, None)
}

/// [`collision_check`], taking up where the run before (in `cache`) simulated the same moves on
/// the same stock: only from the first operation changed (or after a change before it) is the
/// stock cut and checked again, the reports the same as a check from the start (see
/// [`check_cache`]).
pub fn collision_check_cached(
    job: &Job,
    tps: &[Toolpath],
    machine: &Machine,
    cache: &mut CheckCache,
) -> Result<Vec<collision::CollisionReport>, Error> {
    for m in &mut cache.rotary {
        m.begin();
    }
    for m in &mut cache.block {
        m.begin();
    }
    for m in &mut cache.confirm {
        m.begin();
    }
    let out = collision_check_with(job, tps, machine, Some(&mut *cache));
    for m in &mut cache.rotary {
        m.end();
    }
    for m in &mut cache.block {
        m.end();
    }
    for m in &mut cache.confirm {
        m.end();
    }
    out
}

fn collision_check_with(
    job: &Job,
    tps: &[Toolpath],
    machine: &Machine,
    mut cache: Option<&mut CheckCache>,
) -> Result<Vec<collision::CollisionReport>, Error> {
    phase("holder and shank check");
    let base = cache.as_ref().map(|_| check_cache::job_base(job));
    // (pass 0: the bodies as they are; 1: a near miss fatter)
    let seed = |pass: u8| {
        base.clone().map(|mut h| {
            use std::hash::Hash;
            pass.hash(&mut h);
            h
        })
    };
    let bodies = |t: u32| job.tool(t).map(collision::ToolBody::of);
    let mut out = collision_pass(job, tps, &bodies, marks_of(&mut cache, 0, seed(0)))?;
    // (near misses: the shank and holder [`collision::NEAR_MISS`] fatter, the holder as much
    // lower. The impeller turned
    // end for end: its roughing shank passed 0.02 mm from the stock and the check said
    // "clear")
    let fat = |t: u32| {
        bodies(t).map(|mut b| {
            b.shank_radius += collision::NEAR_MISS;
            b.neck_radius += collision::NEAR_MISS;
            b.holder_radius += collision::NEAR_MISS;
            // (and the holder that much lower: the stock under it as near)
            b.stickout = (b.stickout - collision::NEAR_MISS).max(b.flute_length);
            // (and the flutes that much shorter: the shank, and the cut's top, as near)
            b.flute_length = (b.flute_length - collision::NEAR_MISS).max(0.0);
            b.neck_length = (b.neck_length - collision::NEAR_MISS).max(0.0);
            b
        })
    };
    let mut near = collision_pass(job, tps, &fat, marks_of(&mut cache, 1, seed(1)))?;
    // (the shank's and the holder's contacts with the stock, confirmed in 3D: a round bar of
    // its own, nothing carried in)
    if job.stock_box.is_none() && job.carried.is_none() && job.stock.section.is_none() {
        let [m0, m1] = confirm_marks_both(&mut cache, [seed(0), seed(1)]);
        confirm_in_3d(job, tps, [(&mut out, &bodies, m0), (&mut near, &fat, m1)]);
    }
    for (rep, tp) in out.iter_mut().zip(tps) {
        rep.needs = collision::needs(rep, tp, &bodies);
    }
    for (rep, n) in out.iter_mut().zip(near) {
        if rep.count == 0 && n.count > 0 {
            rep.near = n.count;
            rep.near_more = n.more;
            rep.near_first = n.collisions.first().map(|c| c.move_index);
        }
    }
    for (rep, tp) in out.iter_mut().zip(tps) {
        let (_, _, lines) = post::post_lines(tp, machine);
        collision::attach_lines(rep, &lines);
        if let Some(i) = rep.near_first {
            rep.near_line = lines.get(i).copied();
        }
    }
    Ok(out)
}

/// Indexed roughing's deep pass leaves a region taking less of the stock than this (mm3 a
/// second, its cutting, links and way in counted) for the rest roughing after it: kept only
/// where clearly quicker than that (a ball's rest roughing on the impellers took 2 to 3 mm3
/// a second; at 3, the impeller-v4's deep regions made it 100 s slower in all).
const DEEP_MIN_RATE: f64 = 5.0;

thread_local! {
    static DEEP_RATE: std::cell::Cell<Option<f64>> = const { std::cell::Cell::new(None) };
}

/// Plan with indexed roughing's deep pass keeping regions from `rate` mm3 a second (tests: 0
/// keeps every region the holder allows).
#[doc(hidden)]
pub fn with_deep_min_rate<T>(rate: f64, f: impl FnOnce() -> T) -> T {
    DEEP_RATE.with(|r| r.set(Some(rate)));
    let out = f();
    DEEP_RATE.with(|r| r.set(None));
    out
}

/// How much wider and lower the shank and the holder are made for [`confirm_in_3d`] (mm).
const CONFIRM_MARGIN: f64 = 0.25;

/// The moves the radial check finds the shank or the holder in the stock, tested again on a
/// tri-dexel of the stock as the moves before them cut it. (Mar's impeller roughed at six
/// angles: a ray from the axis through a pocket cut at another angle meets the stock past it
/// again, and the radial map, one radius a ray, puts back what the pocket took; 3,716
/// "collisions", none of them in the stock.) A move is let go only where the shank and the
/// holder, made [`CONFIRM_MARGIN`] wider and lower, hold none of the stock at any pose along
/// it, 0.25 mm apart; any doubt keeps it. The chuck and the tailstock are not the stock: those
/// stay.
/// A collision pass's marks and the hash it starts from (see [`collision_pass`]).
type PassMarks<'a> = (
    &'a mut check_cache::Marks<collision::RotaryMark>,
    &'a mut check_cache::Marks<collision::BlockMark>,
    std::collections::hash_map::DefaultHasher,
);

fn marks_of<'a>(
    cache: &'a mut Option<&mut CheckCache>,
    pass: usize,
    seed: Option<std::collections::hash_map::DefaultHasher>,
) -> Option<PassMarks<'a>> {
    let c = cache.as_deref_mut()?;
    Some((&mut c.rotary[pass], &mut c.block[pass], seed?))
}

/// A pass's marks for [`confirm_in_3d`], and the hash it starts from.
type ConfirmKeyed<'a> = (
    &'a mut check_cache::Marks<check_cache::ConfirmMark>,
    std::collections::hash_map::DefaultHasher,
);

/// A pass for [`confirm_in_3d`]: its reports, its tools' bodies, its marks.
type ConfirmInput<'a> = (
    &'a mut [collision::CollisionReport],
    &'a dyn Fn(u32) -> Option<collision::ToolBody>,
    Option<ConfirmKeyed<'a>>,
);

/// A pass of [`confirm_in_3d`] made ready: what its radial check flagged, where it stops, and
/// where it takes up (the run before's latest mark, or the start).
struct ConfirmPass<'a> {
    /// The moves flagged on the stock (program, move), and those flagged above the flutes.
    flagged: std::collections::HashSet<(usize, usize)>,
    cuts: std::collections::HashSet<(usize, usize)>,
    /// The last segment flagged.
    last: usize,
    /// Its marks: before each operation's (or program's) first segment (segment, key).
    bounds: Vec<(usize, u64)>,
    end_key: u64,
    /// Where it takes up: the segment, the stock cut up to `done`, the moves found clear.
    k0: usize,
    done: usize,
    dx: Option<dexel::Dexel>,
    clear: std::collections::HashSet<(usize, usize)>,
    keyed: Option<ConfirmKeyed<'a>>,
}

/// A contact [`confirm_in_3d`] looks at again: the shank's, the holder's, a cut above the flutes.
fn on_stock(c: &collision::Collision) -> bool {
    use collision::Contact;
    matches!(
        c.contact,
        Contact::Shank | Contact::Holder | Contact::AboveFlutes
    )
}

/// A segment's key: its program and its move.
fn seg_key(s: &sim::Segment) -> (usize, usize) {
    (s.program as usize, s.move_index)
}

/// A pass of [`confirm_in_3d`] made ready (None: nothing flagged on the stock).
fn confirm_pass<'a>(
    segs: &[sim::Segment],
    reps: &[collision::CollisionReport],
    keyed: Option<ConfirmKeyed<'a>>,
) -> Option<ConfirmPass<'a>> {
    use collision::Contact;
    use std::collections::HashSet;
    // (a cut above the flutes is told by what it takes, not by what stands there)
    let cuts: HashSet<(usize, usize)> = reps
        .iter()
        .enumerate()
        .flat_map(|(p, r)| {
            r.all
                .iter()
                .filter(|c| c.contact == Contact::AboveFlutes)
                .map(move |c| (p, c.move_index))
        })
        .collect();
    let flagged: HashSet<(usize, usize)> = reps
        .iter()
        .enumerate()
        .flat_map(|(p, r)| {
            r.all
                .iter()
                .filter(|c| on_stock(c))
                .map(move |c| (p, c.move_index))
        })
        .collect();
    if flagged.is_empty() {
        return None;
    }
    let last = segs.iter().rposition(|s| flagged.contains(&seg_key(s)))?;
    let mut pass = ConfirmPass {
        flagged,
        cuts,
        last,
        bounds: Vec::new(),
        end_key: 0,
        k0: 0,
        done: 0,
        dx: None,
        clear: HashSet::new(),
        keyed,
    };
    // the marks: before each operation's (or program's) first segment, keyed by the segments
    // before and which of them the passes flagged; the latest of the run before taken up
    if let Some((marks, mut h)) = pass.keyed.as_mut().map(|(m, h)| (&mut **m, h.clone())) {
        use std::hash::{Hash, Hasher};
        let mut prev = None;
        for (k, s) in segs.iter().enumerate() {
            if prev != Some((s.program, s.op)) {
                pass.bounds.push((k, h.finish()));
                prev = Some((s.program, s.op));
            }
            check_cache::hash_segment(&mut h, s);
            (
                pass.flagged.contains(&seg_key(s)),
                pass.cuts.contains(&seg_key(s)),
            )
                .hash(&mut h);
        }
        ("end", last).hash(&mut h);
        pass.end_key = h.finish();
        let found = marks
            .find(pass.end_key)
            .map(|m| (pass.bounds.len(), m))
            .or_else(|| {
                pass.bounds
                    .iter()
                    .enumerate()
                    .rev()
                    .filter(|(_, b)| b.0 <= last)
                    .find_map(|(j, b)| marks.find(b.1).map(|m| (j, m)))
            });
        match found {
            Some((j, mk)) => {
                let mk = mk.clone();
                (pass.k0, pass.done, pass.clear) = (mk.at, mk.done, mk.clear);
                pass.dx = mk.dx;
                marks.carry(pass.bounds[..j].iter().map(|b| b.1));
                marks.resumed += 1;
                pass.bounds.drain(..j);
            }
            None => marks.fresh += 1,
        }
    }
    Some(pass)
}

impl ConfirmPass<'_> {
    /// Its mark at segment `k` (when one falls there), the stock cut up to `done`.
    fn mark(&mut self, bi: &mut usize, k: usize, dx: &dexel::Dexel, done: usize) {
        if *bi < self.bounds.len() && self.bounds[*bi].0 == k {
            if let Some((marks, _)) = self.keyed.as_mut() {
                let mk = check_cache::ConfirmMark {
                    at: k,
                    dx: Some(dx.clone()),
                    done,
                    clear: self.clear.clone(),
                };
                marks.keep(self.bounds[*bi].1, mk);
            }
            *bi += 1;
        }
    }

    /// Its mark at the end, and its reports without the moves found clear.
    fn finish(mut self, reps: &mut [collision::CollisionReport], done: usize) {
        if let Some((marks, _)) = self.keyed.as_mut() {
            let mk = check_cache::ConfirmMark {
                at: self.last + 1,
                dx: None,
                done,
                clear: self.clear.clone(),
            };
            marks.keep(self.end_key, mk);
        }
        for (p, r) in reps.iter_mut().enumerate() {
            r.keep(|c| !(on_stock(c) && self.clear.contains(&(p, c.move_index))));
        }
    }
}

/// Whether the shank or the holder (`b`, made [`CONFIRM_MARGIN`] wider and lower) holds any of
/// the stock `dx` at a pose along the move `s`, 0.25 mm apart.
fn holds_stock(dx: &dexel::Dexel, s: &sim::Segment, b: &collision::ToolBody) -> bool {
    let m = CONFIRM_MARGIN;
    let holder = dexel::ToolSolid {
        radius: b.holder_radius + m,
        ball: false,
        height: b.holder_length + m,
        cone: 0.0,
        tip: 0.0,
    };
    let shank: Vec<(f64, dexel::ToolSolid)> = b
        .shank_parts()
        .into_iter()
        .filter(|&(lo, hi, _)| hi > lo)
        .map(|(lo, hi, r)| {
            let solid = dexel::ToolSolid {
                radius: r + m,
                ball: false,
                height: hi - lo + m,
                cone: 0.0,
                tip: 0.0,
            };
            (lo, solid)
        })
        .collect();
    dexel::seg_poses(s, 0.25).into_iter().any(|(tip, d)| {
        let at = |l: f64| [0, 1, 2].map(|i| tip[i] + d[i] * l);
        dx.inside(&holder, at(b.stickout - m), d) > 0.0
            || shank
                .iter()
                .any(|(lo, solid)| dx.inside(solid, at(lo - m), d) > 0.0)
    })
}

/// One pass of [`confirm_in_3d`] on a stock of its own (tests: what the two on one stock are
/// held to).
#[cfg(test)]
pub(crate) fn confirm_in_3d_one(
    job: &Job,
    tps: &[Toolpath],
    reps: &mut [collision::CollisionReport],
    bodies: &dyn Fn(u32) -> Option<collision::ToolBody>,
    keyed: Option<ConfirmKeyed<'_>>,
) {
    if !reps.iter().any(|r| r.all.iter().any(on_stock)) {
        return;
    }
    let segs = sim::segments(tps);
    if let Some(pass) = confirm_pass(&segs, reps, keyed) {
        confirm_walk(job, &segs, pass, reps, bodies);
    }
}

/// One pass of [`confirm_in_3d`], made ready, walked on a stock of its own.
fn confirm_walk(
    job: &Job,
    segs: &[sim::Segment],
    mut pass: ConfirmPass<'_>,
    reps: &mut [collision::CollisionReport],
    bodies: &dyn Fn(u32) -> Option<collision::ToolBody>,
) {
    let tool = |t: u32| tool_solid(job, t);
    let mut dx = pass
        .dx
        .take()
        .unwrap_or_else(|| dexel::Dexel::bar(job.stock.radius, job.stock.length, DEXEL_H));
    let mut done = pass.done;
    let mut bi = 0;
    for (k, s) in segs.iter().enumerate().take(pass.last + 1).skip(pass.k0) {
        pass.mark(&mut bi, k, &dx, done);
        if !pass.flagged.contains(&seg_key(s)) {
            continue;
        }
        let Some(b) = s.tool.and_then(bodies) else {
            continue;
        };
        if pass.cuts.contains(&seg_key(s)) {
            // the stretch it was flagged over: this move and those before it, cut pose by
            // pose; what each takes above the flutes is in the stock there just before it
            let mut first = k;
            let mut len = s.from.map_or(0.0, |f| dexel::seg_len(s, f));
            while first > done && len < 2.0 * collision::FLUTE_WINDOW {
                let q = &segs[first - 1];
                let same = !q.rapid && q.tool == s.tool && q.program == s.program;
                let Some(f) = q.from.filter(|_| same) else {
                    break;
                };
                first -= 1;
                len += dexel::seg_len(q, f);
            }
            dexel::replay(&mut dx, &segs[done..first], &tool, 0.25, 0.0);
            done = k + 1;
            let neck = dexel::ToolSolid {
                radius: b.cut_radius,
                ball: false,
                height: 40.0,
                cone: 0.0,
                tip: 0.0,
            };
            let Some(cutter) = s.tool.and_then(tool) else {
                continue;
            };
            let mut took = 0.0;
            for q in &segs[first..=k] {
                for (tip, d) in dexel::seg_poses(q, 0.25) {
                    let up = [0, 1, 2].map(|i| tip[i] + d[i] * b.flute_length);
                    took += dx.inside(&neck, up, d);
                    dx.subtract(&cutter, tip, d);
                }
            }
            if took <= collision::FLUTE_AREA * len.max(collision::FLUTE_WINDOW) {
                pass.clear.insert(seg_key(s));
            }
            continue;
        }
        dexel::replay(&mut dx, &segs[done..k], &tool, 0.25, 0.0);
        done = k;
        if !holds_stock(&dx, s, &b) {
            pass.clear.insert(seg_key(s));
        }
    }
    pass.finish(reps, done);
}

/// The bodies as they are and a near miss fatter (two passes) confirmed on one stock cut for
/// both. Where neither pass has a cut above the flutes (cut pose by pose as it is measured),
/// each move either pass looks at is looked at on the stock as every move before it leaves
/// it (the replay cut up to it, in one go or in stretches, the same), so one stock serves
/// both: the same answers, the stock cut once (Mar's impeller: twice 20 s of cutting, every
/// move up to the last of the 284,553). Otherwise each pass on a stock of its own.
/// Both passes' marks for [`confirm_in_3d`], and the hash each starts from.
fn confirm_marks_both<'a>(
    cache: &'a mut Option<&mut CheckCache>,
    seeds: [Option<std::collections::hash_map::DefaultHasher>; 2],
) -> [Option<ConfirmKeyed<'a>>; 2] {
    let Some(c) = cache.as_deref_mut() else {
        return [None, None];
    };
    let [s0, s1] = seeds;
    let (a, b) = c.confirm.split_at_mut(1);
    [s0.map(|h| (&mut a[0], h)), s1.map(|h| (&mut b[0], h))]
}

fn confirm_in_3d(job: &Job, tps: &[Toolpath], passes: [ConfirmInput<'_>; 2]) {
    if !passes
        .iter()
        .any(|(r, _, _)| r.iter().any(|r| r.all.iter().any(on_stock)))
    {
        return;
    }
    phase("holder and shank check, in 3D");
    let segs = sim::segments(tps);
    let mut ready = Vec::new();
    for (reps, bodies, keyed) in passes {
        let pass = confirm_pass(&segs, reps, keyed);
        ready.push((reps, bodies, pass));
    }
    let shared = ready
        .iter()
        .all(|(_, _, p)| p.as_ref().is_none_or(|p| p.cuts.is_empty()));
    if !shared || ready.iter().filter(|(_, _, p)| p.is_some()).count() < 2 {
        for (reps, bodies, pass) in ready {
            if let Some(pass) = pass {
                confirm_walk(job, &segs, pass, reps, bodies);
            }
        }
        return;
    }
    let tool = |t: u32| tool_solid(job, t);
    // the stock as the pass that takes up earliest left it (the run before's mark, or the bar)
    let first = (0..ready.len())
        .min_by_key(|&i| ready[i].2.as_ref().map_or(usize::MAX, |p| p.k0))
        .expect("two passes");
    let (k0, mut done, mut dx) = {
        let p = ready[first].2.as_mut().expect("a pass");
        (
            p.k0,
            p.done,
            p.dx.take()
                .unwrap_or_else(|| dexel::Dexel::bar(job.stock.radius, job.stock.length, DEXEL_H)),
        )
    };
    let last = ready
        .iter()
        .filter_map(|(_, _, p)| p.as_ref().map(|p| p.last))
        .max()
        .unwrap_or(0);
    let mut bis = vec![0usize; ready.len()];
    for (k, s) in segs.iter().enumerate().take(last + 1).skip(k0) {
        for ((_, _, pass), bi) in ready.iter_mut().zip(&mut bis) {
            if let Some(p) = pass.as_mut().filter(|p| k >= p.k0 && k <= p.last) {
                p.mark(bi, k, &dx, done);
            }
        }
        for (_, bodies, pass) in ready.iter_mut() {
            let Some(p) = pass.as_mut().filter(|p| k >= p.k0 && k <= p.last) else {
                continue;
            };
            if !p.flagged.contains(&seg_key(s)) {
                continue;
            }
            let Some(b) = s.tool.and_then(&**bodies) else {
                continue;
            };
            dexel::replay(&mut dx, &segs[done..k], &tool, 0.25, 0.0);
            done = k;
            if !holds_stock(&dx, s, &b) {
                p.clear.insert(seg_key(s));
            }
        }
    }
    for (reps, _, pass) in ready {
        if let Some(pass) = pass {
            pass.finish(reps, done);
        }
    }
}

/// One pass of [`collision_check`] with the tools' bodies as `bodies` says.
fn collision_pass(
    job: &Job,
    tps: &[Toolpath],
    bodies: &dyn Fn(u32) -> Option<collision::ToolBody>,
    marks: Option<PassMarks<'_>>,
) -> Result<Vec<collision::CollisionReport>, Error> {
    let res = sim::Resolution::preset("coarse").expect("built in");
    let cutters = |t: u32| tool_cutter(job, t);
    // stamps 0.4 mm apart: the cusps left between them are a few hundredths of a mm
    let step = 0.4;
    let mut out = Vec::new();
    // nothing above the flutes ever gets below the stock's top: no simulation needed
    let (segs, top) = match &job.stock_box {
        Some(sb) => (sim3::segments3(tps), sb.max[2]),
        None => (sim::segments(tps), job.stock.radius),
    };
    // (a chuck or a tailstock: checked whatever the tools' bodies)
    let holders = job.fixture.as_ref().is_some_and(|f| {
        job.stock_box.is_none() && (f.chuck(job.stock.length).is_some() || f.tailstock().is_some())
    });
    if !holders && !collision::can_touch(&segs, bodies, top) {
        return Ok(tps
            .iter()
            .map(|tp| collision::CollisionReport {
                program: tp.name.clone(),
                ..Default::default()
            })
            .collect());
    }
    let (mut rot, mut blk, mut h) = match marks {
        Some((r, b, h)) => (Some(r), Some(b), Some(h)),
        None => (None, None, None),
    };
    if let Some(sb) = &job.stock_box {
        let mut hm = sim3::Heightmap3::of_job(job, sb, res.cell_for(sb));
        for tp in tps {
            let keyed = blk
                .as_deref_mut()
                .zip(h.take())
                .map(|(marks, h)| collision::Keyed { marks, h });
            let (_, rep, after) = collision::simulate_block_keyed(
                &mut hm,
                tp,
                &cutters,
                bodies,
                step,
                sb.max[2],
                job.jaws.map(|g| (*sb, sb.min[2] + g)),
                job.fixture.as_ref(),
                keyed,
            );
            h = after;
            out.push(rep);
        }
    } else {
        let len = job.stock.length.max(1.0);
        // 0.3 mm by 2°: holders are tens of mm across, shanks a few
        let grid = sim::Grid::new(-len - 1.0, 3.0, 0.3, 180);
        if grid.len() > sim::MAX_CELLS {
            return Err(Error::Invalid(
                "stock too long for the collision check".into(),
            ));
        }
        let mut stock = sim::RadialMap::of_job(grid, job);
        let bar = (job.stock.radius, -len, 0.0);
        for (k, tp) in tps.iter().enumerate() {
            // the last program's stock is not needed after its last move that can touch
            let last = k + 1 == tps.len();
            let keyed = rot
                .as_deref_mut()
                .zip(h.take())
                .map(|(marks, h)| collision::Keyed { marks, h });
            let (_, rep, after) = collision::simulate_rotary_flutes(
                &mut stock,
                tp,
                &cutters,
                bodies,
                step,
                bar,
                last,
                job.fixture.as_ref(),
                true,
                keyed,
            );
            h = after;
            out.push(rep);
        }
    }
    Ok(out)
}
