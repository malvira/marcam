//! (Review item C1) How well the finished surface matches the part, as one report: the material
//! left on the part's surface, the scallop between passes, the area cut below the surface, the
//! area left uncut and the area a ball cannot fit into, over the whole part, by the way its faces
//! look, and operation by operation. `marcam coverage` prints it; a test reads [`Report`].
//!
//! Nothing here simulates on its own: the stock is the exact one ([`crate::exact::Scene`], the
//! bar or block minus every cutting move's swept tool, the picture Material left draws), the
//! scallop and the uncut sites are [`crate::surface_finish`]'s, and the distance to the part is
//! [`crate::left3d`]'s nearest-point index.
//!
//! The part's surface is sampled at sites about [`Opts::spacing`] mm apart
//! ([`crate::surface_finish::sites`]: the same sites every run), so each stands for the same
//! area and a count of sites is an area. At each site:
//!
//! - **material left**: one ray down the site's normal from [`LEFT_CAP`] mm above it onto the
//!   stock. Where it stops above the part is the stock left (a ray that starts in stock reads
//!   [`LEFT_CAP`]: "that much or more", so a mean over such sites is a lower bound); where it
//!   stops below the part, or meets no stock at all though the stock as it came covered the
//!   site (cut right through), the stock is cut away there, a negative left: as deep as the
//!   cut goes into the part ([`cut_depth`]). *Over tolerance*: more than [`Opts::tolerance`]
//!   left. *Gouged*: a tool cut more than [`Opts::gouge`] below the surface, whether the cut
//!   was meant or not (an engraving, a V-carve, a chamfer and a slot right through the part
//!   are all cuts below the part's surface as the model has it). *No stock*: the stock as it came
//!   never covered the site (the part reaches out of it), which is neither.
//! - **which operation cut it**: the operation of the piece the ray stopped on (the one the
//!   exact view colours it by, [`crate::exact::COLOUR_DEPTH`]). The sites an operation was the
//!   last to cut are *its* surface: its own left, scallop and gouge figures are over those.
//! - **scallop** and **uncut**: [`crate::surface_finish`]'s measure at the site (a cusp's height
//!   over the higher valley beside it; uncut: the valley under it over
//!   [`crate::surface_finish::UNCUT`] mm).
//! - **cannot fit**: a ball of the finishing tool's radius touching the part at the site would
//!   be inside the part somewhere else (an inside corner tighter than the ball), as
//!   [`crate::left3d::left_in_3d`] tells it.
//!
//! Each operation also has what was left *after it* (the stock cut only as far as its last
//! move) on the faces it was pointed at, or on the whole part when it has no picks; and, for a
//! ball tool, the *pass spacing*: the distance from the ball's centre on one pass to its centre
//! on the pass beside it ([`pass_spacing`]).
//!
//! The part must be a closed solid: on an open mesh (an image relief's sheet, a surface) inside
//! and outside cannot be told apart and every figure would be measured from the wrong side, so
//! [`report`] refuses it, and a closed one whose facets do not all face the same way. It also refuses more than [`MAX_SITES`] sites or [`MAX_RAYS`] of the
//! scallop's rays (a spacing or a step too fine to finish).

use crate::exact::{Piece, Scene, Solid};
use crate::job::Job;
use crate::left3d::Near;
use crate::toolpath::PassKind;
use crate::{surface_finish, Mesh, Toolpath};
use serde::Serialize;

/// How far above a site its ray starts (mm): the most left that is told apart. The same as the
/// surface finish measure's rays (above any finish's scallop, under a blade beside the site).
pub const LEFT_CAP: f64 = 0.5;

/// A ball's centre within this of touching the part (mm) is on a pass: lead-ins, links above
/// the surface and the levels of a roughing above its last are left out of the pass spacing.
pub const CONTACT: f64 = 0.3;

/// Passes' ball centres nearer than this (mm) are one pass cut again (a spring pass, a level of
/// a finish that follows the surface it already reached), not two passes a stepover apart.
pub const RETRACE: f64 = 0.005;

/// A ball that would be this far (mm) inside the part elsewhere still fits (the mesh's facets).
const FIT_SLACK: f64 = 0.02;

/// A mesh with open edges whose gaps are over this share of its surface is not a closed solid
/// ([`check`]); under it, cracks between facets.
pub const OPEN_SHARE: f64 = 0.01;

/// Open edges' ends this near (mm) are one gap's ([`check`]): the two sides of a crack between
/// facets, a T-junction's long edge and the short ones along it.
pub const CRACK: f64 = 0.02;

/// Facets turned against their neighbours over this share of the surface ([`check`]) are not
/// measured; under it they are let by (a fin's end cap wound the wrong way), their sites read
/// from the wrong side.
pub const TURNED_SHARE: f64 = 0.05;

/// An open edge whose middle is this near (mm; a quarter of its length at most) a facet that
/// touches neither of its ends is covered by that facet, not a gap's ([`check`]): a fin set on
/// a hub, its open root on the hub's facets (as near as their chords are to the round).
pub const COVER: f64 = 0.1;

/// The most sites a report measures: a finer [`Opts::spacing`] than fits is refused, with the
/// spacing that does.
pub const MAX_SITES: usize = 2_000_000;

/// The most rays along one line of every site's scallop window together (the sites times
/// `2 * window / step + 1`): a finer [`Opts::step`] than fits is refused, with the step that does.
pub const MAX_RAYS: f64 = 4e8;

/// How it is measured.
#[derive(Debug, Clone, Copy, Serialize, PartialEq)]
pub struct Opts {
    /// A site every this many mm of the surface (about).
    pub spacing: f64,
    /// The scallop's window and its rays' spacing ([`surface_finish::Opts`]).
    pub window: f64,
    pub step: f64,
    /// More left than this (mm) is over tolerance.
    pub tolerance: f64,
    /// Cut deeper than this below the part (mm) is a gouge ([`crate::sim::DEVIATION_TOL`]).
    pub gouge: f64,
    /// The ball the part is checked for fitting (its radius, mm). None: the smallest ball that
    /// cuts in the job.
    pub ball: Option<f64>,
}

impl Default for Opts {
    fn default() -> Opts {
        Opts {
            spacing: 0.5,
            window: 1.0,
            step: 0.02,
            tolerance: 0.02,
            gouge: crate::sim::DEVIATION_TOL,
            ball: None,
        }
    }
}

/// A spread of values (mm): how many, their mean, percentiles and greatest. All 0 when none.
#[derive(Debug, Clone, Copy, Default, Serialize, PartialEq)]
pub struct Dist {
    pub count: usize,
    pub mean: f64,
    pub p5: f64,
    pub p50: f64,
    pub p95: f64,
    pub p99: f64,
    pub max: f64,
    /// Some values stop at a cap (the material left's [`LEFT_CAP`]: "that much or more"), so
    /// the mean is a lower bound. Never for a spread with no cap (a scallop, a pass spacing).
    pub mean_is_lower_bound: bool,
}

impl Dist {
    /// [`Dist::of`] the material left, whose values stop at [`LEFT_CAP`].
    pub fn of_left(v: Vec<f64>) -> Dist {
        let d = Dist::of(v);
        Dist {
            mean_is_lower_bound: d.count > 0 && d.max >= LEFT_CAP - 1e-9,
            ..d
        }
    }

    pub fn of(mut v: Vec<f64>) -> Dist {
        v.retain(|x| x.is_finite());
        if v.is_empty() {
            return Dist::default();
        }
        v.sort_by(f64::total_cmp);
        let pct = |q: f64| v[((v.len() - 1) as f64 * q).round() as usize];
        Dist {
            count: v.len(),
            mean: v.iter().sum::<f64>() / v.len() as f64,
            p5: pct(0.05),
            p50: pct(0.5),
            p95: pct(0.95),
            p99: pct(0.99),
            max: v[v.len() - 1],
            mean_is_lower_bound: false,
        }
    }
}

/// What was found over a set of sites. Areas in mm squared (sites times the area each stands
/// for).
#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct Cover {
    pub sites: usize,
    pub area: f64,
    /// The material left where there was stock to leave (mm; negative: cut below the part; at
    /// most [`LEFT_CAP`], which reads "that much or more").
    pub left: Dist,
    /// More than the tolerance left.
    pub over_tolerance: f64,
    /// Of that, where the ball cannot fit.
    pub over_tolerance_cannot_fit: f64,
    /// Uncut ([`surface_finish::UNCUT`]: rest material, or stock no tool came to).
    pub uncut: f64,
    /// Where the ball cannot fit, whatever is left there.
    pub cannot_fit: f64,
    /// Cut below the part by more than the gouge tolerance, and the deepest (mm).
    pub gouge: f64,
    pub max_gouge: f64,
    /// The stock as it came never covered it.
    pub no_stock: f64,
    /// The scallop over the sites it was measured at (the cut ones), and the area of those with
    /// more than the tolerance.
    pub scallop: Dist,
    pub scallop_over_tolerance: f64,
}

/// A [`Cover`] of the faces that look one way.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct ClassCover {
    /// `floor`, `wall_sides`, `along_x` (a part on the 4th axis: faces that look out from or in
    /// to the axis, round it, and along it) or `top`, `walls`, `under` (a part in a vise).
    pub class: &'static str,
    #[serde(flatten)]
    pub cover: Cover,
}

/// What was left once an operation's last move was made.
#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct After {
    /// `picks`: over the faces it was pointed at. `part`: over the whole part (it has none).
    pub on: &'static str,
    pub sites: usize,
    pub area: f64,
    pub left: Dist,
    pub over_tolerance: f64,
    pub over_tolerance_cannot_fit: f64,
    /// Where its own ball cannot fit (0 for a tool that is not a ball).
    pub cannot_fit: f64,
    pub gouge: f64,
    pub max_gouge: f64,
    pub no_stock: f64,
}

/// One operation.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct OpCover {
    /// Its number in the plan (from 0, as [`crate::toolpath::Move::Operation`] numbers them),
    /// its program, type and tool.
    pub op: u32,
    /// Its id and name in the project, where the caller knows them ([`OpInfo`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub program: String,
    pub kind: String,
    pub tool: u32,
    /// Its ball's radius (a ball or a tapered ball), mm.
    pub ball_radius: Option<f64>,
    /// Its cutting moves reached the stock.
    pub cut: bool,
    /// The sites it was the last to cut, as they are at the end, and the same by face class.
    pub last_cut: Cover,
    pub last_cut_classes: Vec<ClassCover>,
    pub after: After,
    /// The distance between neighbouring passes' ball centres ([`pass_spacing`]), by the kind
    /// of pass.
    pub pass_spacing: Option<PassSpacing>,
}

/// An operation's pass spacing by the kind of pass: each kind measured among its own passes
/// only (a regular pass's neighbour is a regular pass), and all of them together.
#[derive(Debug, Clone, Copy, Serialize, PartialEq)]
pub struct PassSpacing {
    /// Its regular passes: all but those below. None: it has none on the part.
    pub regular: Option<Spacing>,
    /// Rotary flowline's fillet pencil passes ([`PassKind::FilletPencil`]). None: none.
    pub pencil: Option<Spacing>,
    /// Rotary flowline's edge-wrap levels ([`PassKind::EdgeWrap`]). None: none.
    pub edge_wrap: Option<Spacing>,
    /// Every pass, whatever its kind: a pencil pass beside a regular one counts as its
    /// neighbour.
    pub all: Spacing,
}

/// An operation's pass spacing.
#[derive(Debug, Clone, Copy, Serialize, PartialEq)]
pub struct Spacing {
    /// The spread over the path's points that have a pass beside them (mm): the nearest that
    /// is not the same pass cut again ([`RETRACE`]).
    pub spread: Dist,
    /// The path's length on the part (mm); how much of it has no pass beside it within `reach`
    /// mm (a lone pass; an outermost pass has one on its near side and is not alone); and how
    /// much of it is cut again by another stretch of the path ([`RETRACE`]).
    pub length: f64,
    pub alone: f64,
    pub retraced: f64,
    pub reach: f64,
}

/// The whole report.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Report {
    pub opts: Opts,
    pub left_cap: f64,
    pub uncut_over: f64,
    /// The part turns about X (the 4th axis): how its faces are classed.
    pub rotary: bool,
    /// The part's area (its mesh's), and the area each site stands for.
    pub area: f64,
    pub site_area: f64,
    /// The ball the part was checked for fitting (mm radius). None: no ball in the job.
    pub ball_radius: Option<f64>,
    /// After every operation.
    pub whole: Cover,
    pub classes: Vec<ClassCover>,
    pub operations: Vec<OpCover>,
    /// Up to 10 of the sites with the most left, of those a tool cut and the ball fits (stock no
    /// tool came to is all at [`LEFT_CAP`]: it is in `uncut`), and of the deepest gouges: (mm,
    /// X, Y, Z).
    pub worst_left: Vec<[f64; 4]>,
    pub worst_gouge: Vec<[f64; 4]>,
    /// Why the operations have no id and name: they could not be matched to the project's
    /// ([`name_ops`]). None: named, or not asked.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unnamed: Option<String>,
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

/// A site: its point on the part and the part's outward normal there.
type SiteAt = ([f64; 3], [f64; 3]);
/// A stretch of a pass: the ball's centre at its ends, and the way out of the part there.
type Stretch = ([f64; 3], [f64; 3], [f64; 3]);

/// What one ray down a site's normal found.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Ray {
    /// The stock left (negative: cut below the part). None: no stock there to start with.
    left: Option<f64>,
    /// The operation that cut it there (its tag: id + 1; 0: a setup before). None: not cut, or
    /// cut right through (no piece of the stock is left along the ray to say which cut it).
    by: Option<u16>,
}

/// The part's nearest-point index, the sign its winding gives its normals
/// ([`surface_finish::winding`]) and how far the index looks (mm, at least).
#[derive(Clone, Copy)]
struct Part<'a> {
    near: &'a Near<'a>,
    sign: f64,
    reach: f64,
}

/// How deep a cut goes into the part under the site at `p` (outward normal `n`), the stock gone
/// along the site's ray as far as `along` mm below it: the length of the ray that is cut away
/// inside the part, to where the stock is met or to where the ray leaves the part if that comes
/// first (a cut right through: as deep as the part is thick there).
///
/// But a site on a wall just under a top that was cut too low looks along the cut, a long way,
/// at a cut no deeper than the top's. So where the site's own face is not the nearest all the
/// way down the stretch, the part's faces round the stretch's middle are asked (eight ways
/// square to the ray, each to where it leaves the part, and there one ray down that face's
/// normal): a face cut away there as deep as the middle lies under it is one the cut came in
/// through, and the depth is no more than that face reads. A face that still stands, or is
/// cut less deep than the stretch lies under it, says nothing. Nor does a face that looks less
/// towards the tool that cut the stretch than the site's own face: the cut came in through the
/// site's face then, and a narrow slot or a thin rib cut away reads as deep as it goes, not as
/// wide as it is ([`axis_at`]). `own` false: the ray is such a face's own, which reads its
/// stretch's length.
fn cut_depth(
    scene: &Scene,
    part: &Part,
    (p, n): SiteAt,
    along: f64,
    cutoff: u32,
    own: bool,
) -> f64 {
    // (the least step along the ray: how finely the place the ray leaves the part is found)
    const H: f64 = 0.005;
    // (how far inside the part the ray's point at `s` is, and the part's nearest point and
    // outward normal there. None: outside it)
    let inside = |s: f64| -> Option<(f64, Option<SiteAt>)> {
        let x = sub(p, mul(n, s));
        match part.near.nearest(x) {
            // (no face within reach: the ray came in through the surface, so deep inside)
            None => Some((f64::INFINITY, None)),
            Some((d, q, m)) => {
                // (the index's normal is a sum: its length says nothing)
                let len = dot(m, m).sqrt();
                if len < 1e-12 {
                    return Some((d, None));
                }
                let m = mul(m, part.sign / len);
                (d <= 1e-9 || dot(sub(x, q), m) <= 0.0).then_some((d, Some((q, m))))
            }
        }
    };
    // (the samples along the ray: where, how far inside, the part's nearest point)
    let mut seen: Vec<(f64, f64, Option<SiteAt>)> = Vec::new();
    let (mut s, mut chord) = (along.min(H), along);
    loop {
        let Some((d, q)) = inside(s) else {
            // (it left the part between the last sample and this one: where, by halving)
            let (mut a, mut b) = (seen.last().map_or(0.0, |x| x.0), s);
            for _ in 0..10 {
                let m = 0.5 * (a + b);
                match inside(m) {
                    Some((d, q)) => {
                        seen.push((m, d, q));
                        a = m;
                    }
                    None => b = m,
                }
            }
            chord = 0.5 * (a + b);
            break;
        };
        seen.push((s, d, q));
        if s >= along {
            break;
        }
        let far = if d.is_finite() { d } else { part.reach };
        s = (s + (0.1 * far).max(H).max(0.02 * s)).min(along);
    }
    if !own {
        return chord;
    }
    // (the site's own face the nearest all the way: a cut straight in)
    let straight = seen.iter().all(|(_, _, at)| {
        at.is_none_or(|(q, _)| {
            let w = sub(q, p);
            dot(w, w) < 1e-6
        })
    });
    if straight || chord <= 0.0 {
        return chord;
    }
    let mid = sub(p, mul(n, 0.5 * chord));
    let u = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]
        .into_iter()
        .map(|a| sub(a, mul(n, dot(a, n))))
        .max_by(|a, b| dot(*a, *a).total_cmp(&dot(*b, *b)))
        .unwrap_or([0.0; 3]);
    let u = mul(u, 1.0 / dot(u, u).sqrt().max(1e-12));
    let v = [
        n[1] * u[2] - n[2] * u[1],
        n[2] * u[0] - n[0] * u[2],
        n[0] * u[1] - n[1] * u[0],
    ];
    // (the axis of the tool that cut the stretch's middle away, asked once a face needs it)
    let mut axis: Option<Option<[f64; 3]>> = None;
    let mut depth = chord;
    for k in 0..8 {
        let a = k as f64 * std::f64::consts::FRAC_PI_4;
        let e = add(mul(u, a.cos()), mul(v, a.sin()));
        // (out to the part's face that way: a step as far as the nearest face is each time,
        // which never passes one; no further than the stretch is long, past which a face
        // cannot read less than it)
        let mut t = 0.0;
        let mut face = None;
        for _ in 0..64 {
            let x = add(mid, mul(e, t));
            match part.near.nearest(x) {
                None => t += part.reach,
                Some((d, q, m)) if d < 1e-3 => {
                    let len = dot(m, m).sqrt();
                    if len > 1e-12 {
                        face = Some((q, mul(m, part.sign / len)));
                    }
                    break;
                }
                Some((d, _, _)) => t += d,
            }
            if t > chord {
                break;
            }
        }
        let Some((q, m)) = face else { continue };
        // (the cut came in through the site's own face, not that one)
        let a = *axis.get_or_insert_with(|| axis_at(scene, mid, cutoff));
        if a.is_some_and(|a| dot(n, a) > dot(m, a) + TOWARDS) {
            continue;
        }
        // (how far under that face the stretch's middle lies)
        let under = dot(sub(q, mid), m);
        if let Some(l) = ray_from(scene, part, (q, m), cutoff, false).left {
            if -l > 1e-6 && -l >= under - 1e-6 {
                depth = depth.min(-l);
            }
        }
    }
    depth
}

/// How much more a face must look towards the tool ([`cut_depth`]: the cosine of the angle
/// between its normal and the tool's axis) than another to be the one a cut came in through.
const TOWARDS: f64 = 0.1;

/// The axis (tip to shank, the part's frame) of a tool that cut `x` away before segment
/// `cutoff`: the first piece found that holds it. None: none does.
fn axis_at(scene: &Scene, x: [f64; 3], cutoff: u32) -> Option<[f64; 3]> {
    let mut out = None;
    scene.query(x, cutoff, &mut |i| {
        if out.is_some() {
            return;
        }
        let pc = &scene.pieces[i];
        if let Some(f) = scene.held(pc, x, 1e-4) {
            let a = pc.turn.map_or(pc.a, |t| t.at(f).1);
            // (a piece's coordinates are its frame's, as `held` reads them)
            out = Some(match scene.frames.get(pc.frame as usize) {
                Some(fr) if pc.frame > 0 => fr.dir(a),
                _ => a,
            });
        }
    });
    out
}

/// The stock cut up to `cutoff` over the site at `p` (outward normal `n`).
fn ray(scene: &Scene, part: &Part, p: [f64; 3], n: [f64; 3], cutoff: u32) -> Ray {
    ray_from(scene, part, (p, n), cutoff, true)
}

/// [`ray`]; `own` as [`cut_depth`]'s.
fn ray_from(scene: &Scene, part: &Part, (p, n): SiteAt, cutoff: u32, own: bool) -> Ray {
    let none = Ray {
        left: None,
        by: None,
    };
    let org = add(p, mul(n, LEFT_CAP));
    let down = mul(n, -1.0);
    let Some(hit) = scene.cast(org, down, cutoff) else {
        // (no stock along the ray: none ever, or all of it cut away. The stock as it came
        // tells which: it covered the site if the ray is in it from the site's surface or
        // above to somewhere below)
        return match scene.shape.span(org, down) {
            Some((t0, t1, _)) if t0 <= LEFT_CAP + 1e-6 && t1 > LEFT_CAP + 1e-6 => Ray {
                left: Some(-cut_depth(scene, part, (p, n), t1 - LEFT_CAP, cutoff, own)),
                by: None,
            },
            _ => none,
        };
    };
    let by = hit
        .colour
        .or(hit.piece)
        .and_then(|i| scene.pieces.get(i))
        .map(|pc| pc.op);
    let mut left = LEFT_CAP - hit.t;
    // (the stock's own skin under the part: the part reaches out of the stock there)
    if by.is_none() && left < -1e-6 {
        return none;
    }
    // (cut away at the site: how deep is how far into the part the cut goes, not how far along
    // the ray the stock is)
    if left < 0.0 {
        left = -cut_depth(scene, part, (p, n), -left, cutoff, own);
    }
    Ray {
        left: Some(left),
        by,
    }
}

fn rays(scene: &Scene, part: &Part, sites: &[([f64; 3], [f64; 3])], cutoff: u32) -> Vec<Ray> {
    let one = |&(p, n): &([f64; 3], [f64; 3])| ray(scene, part, p, n, cutoff);
    #[cfg(not(target_arch = "wasm32"))]
    {
        use rayon::prelude::*;
        sites.par_iter().map(one).collect()
    }
    #[cfg(target_arch = "wasm32")]
    sites.iter().map(one).collect()
}

/// Whether a ball of radius `r` touching the part at `p` (outward normal `n`) fits: it is not
/// inside the part anywhere else.
fn fits(near: &Near, p: [f64; 3], n: [f64; 3], r: f64) -> bool {
    near.nearest(add(p, mul(n, r)))
        .is_none_or(|(d, _, _)| d >= r - FIT_SLACK)
}

/// Which way a face looks: 0, 1 or 2 of [`class_names`].
fn class_of(rotary: bool, p: [f64; 3], n: [f64; 3]) -> usize {
    let h = std::f64::consts::FRAC_1_SQRT_2;
    if !rotary {
        return if n[2] >= h {
            0
        } else if n[2] <= -h {
            2
        } else {
            1
        };
    }
    let along = n[0].abs();
    let r = p[1].hypot(p[2]);
    // (on the axis itself no direction is "out": what is not along X is floor)
    let out = if r > 1e-9 {
        ((n[1] * p[1] + n[2] * p[2]) / r).abs()
    } else {
        (1.0 - along * along).max(0.0).sqrt()
    };
    let round = (1.0 - along * along - out * out).max(0.0).sqrt();
    if along >= out && along >= round {
        2
    } else if out >= round {
        0
    } else {
        1
    }
}

fn class_names(rotary: bool) -> [&'static str; 3] {
    if rotary {
        ["floor", "wall_sides", "along_x"]
    } else {
        ["top", "walls", "under"]
    }
}

/// A site as measured at the end.
#[derive(Debug, Clone, Copy)]
struct Seen {
    at: [f64; 3],
    class: usize,
    ray: Ray,
    h: Option<f64>,
    uncut: bool,
    fits: bool,
}

fn cover(sites: &[&Seen], site_area: f64, o: &Opts) -> Cover {
    let a = |n: usize| n as f64 * site_area;
    let count = |f: &dyn Fn(&Seen) -> bool| a(sites.iter().filter(|s| f(s)).count());
    let over = |s: &Seen| s.ray.left.is_some_and(|l| l > o.tolerance);
    let gouged = |s: &Seen| s.ray.left.is_some_and(|l| l < -o.gouge);
    Cover {
        sites: sites.len(),
        area: a(sites.len()),
        left: Dist::of_left(sites.iter().filter_map(|s| s.ray.left).collect()),
        over_tolerance: count(&over),
        over_tolerance_cannot_fit: count(&|s| over(s) && !s.fits),
        uncut: count(&|s| s.uncut),
        cannot_fit: count(&|s| !s.fits),
        gouge: count(&gouged),
        max_gouge: sites
            .iter()
            .filter_map(|s| s.ray.left)
            .fold(0.0, |m: f64, l| m.max(-l))
            + 0.0,
        no_stock: count(&|s| s.ray.left.is_none()),
        scallop: Dist::of(sites.iter().filter_map(|s| s.h).collect()),
        scallop_over_tolerance: count(&|s| s.h.is_some_and(|h| h > o.tolerance)),
    }
}

fn by_class(sites: &[&Seen], rotary: bool, site_area: f64, o: &Opts) -> Vec<ClassCover> {
    class_names(rotary)
        .iter()
        .enumerate()
        .map(|(k, name)| {
            let of: Vec<&Seen> = sites.iter().copied().filter(|s| s.class == k).collect();
            ClassCover {
                class: name,
                cover: cover(&of, site_area, o),
            }
        })
        .collect()
}

/// A ball's radius, if the tool has one at its tip.
fn ball_of(t: &Solid) -> Option<f64> {
    if t.ball {
        Some(t.radius)
    } else if t.tip > 0.0 {
        Some(t.tip)
    } else {
        None
    }
}

/// A piece's ends as its ball's centres, in the part's frame.
fn centres(scene: &Scene, pc: &Piece, r: f64) -> ([f64; 3], [f64; 3]) {
    let f = scene.frames.get(pc.frame as usize).copied();
    let put = |tip: [f64; 3], a: [f64; 3]| {
        let c = add(tip, mul(a, r));
        match (&pc.turn, f) {
            // (a straight piece is already in the part's frame; a turning one in its setup's)
            (Some(_), Some(f)) => f.at(c),
            _ => c,
        }
    };
    match &pc.turn {
        Some(t) => {
            let ((p0, a0), (p1, a1)) = (t.at(0.0), t.at(1.0));
            (put(p0, a0), put(p1, a1))
        }
        None => (put(pc.p, pc.a), put(add(pc.p, pc.v), pc.a)),
    }
}

/// The distance between neighbouring passes of the operation tagged `tag`, between its ball's
/// centres: along its cutting moves on the part (the ball within [`CONTACT`] of touching it), a
/// point every 0.1 mm, and from each the nearest point of another stretch of the path that runs
/// alongside (within 45 degrees of the same line, either way) and lies beside it (square to the
/// path and along the part's surface, each within 30 degrees: a level of the same pass above
/// it is not), no further than the ball's radius (0.5 mm at least). The pass a
/// point is on is not beside it, nor is a link across the passes' ends, nor the same pass cut
/// again ([`RETRACE`]: counted apart). None: not a ball, or nothing of it on the part.
pub fn pass_spacing(scene: &Scene, part: &Mesh, tag: u16) -> Option<Spacing> {
    let near = Near::new(part, 1.0, 2.0);
    pass_spacing_near(scene, &near, tag, &|_| true)
}

/// The kind of pass a piece is part of, by `kinds` (one for each segment of the playback, as
/// [`pass_kinds_of`] has them; a piece with none there is a regular one's).
fn kind_of(scene: &Scene, kinds: &[Option<PassKind>], pc: &Piece) -> Option<PassKind> {
    pc.seg
        .checked_sub(scene.base)
        .and_then(|k| kinds.get(k as usize).copied())
        .flatten()
}

/// [`pass_spacing`] by the kind of pass: `kinds` says which each piece is ([`kind_of`]).
fn pass_spacing_kinds(
    scene: &Scene,
    near: &Near,
    tag: u16,
    kinds: &[Option<PassKind>],
) -> Option<PassSpacing> {
    let all = pass_spacing_near(scene, near, tag, &|_| true)?;
    let of = |k: Option<PassKind>| {
        pass_spacing_near(scene, near, tag, &|pc| kind_of(scene, kinds, pc) == k)
    };
    // (an operation with regular passes only: they are all of them)
    let plain = !scene
        .pieces
        .iter()
        .any(|pc| pc.op == tag && kind_of(scene, kinds, pc).is_some());
    Some(PassSpacing {
        regular: if plain { Some(all) } else { of(None) },
        pencil: (!plain).then(|| of(Some(PassKind::FilletPencil))).flatten(),
        edge_wrap: (!plain).then(|| of(Some(PassKind::EdgeWrap))).flatten(),
        all,
    })
}

/// The kind of pass of each segment of `tps`'s playback (the segments [`Scene::of_job`] cuts
/// its pieces from), by [`Toolpath::passes`].
pub fn pass_kinds_of(job: &Job, tps: &[Toolpath]) -> Vec<Option<PassKind>> {
    if tps.iter().all(|tp| tp.passes.is_empty()) {
        return Vec::new();
    }
    let segs = if job.stock_box.is_some() {
        crate::sim3::segments3(tps)
    } else {
        crate::sim::segments(tps)
    };
    kinds_of_segments(tps, &segs)
}

fn kinds_of_segments(tps: &[Toolpath], segs: &[crate::sim::Segment]) -> Vec<Option<PassKind>> {
    let by_move: Vec<Vec<Option<PassKind>>> = tps.iter().map(crate::toolpath::pass_kinds).collect();
    segs.iter()
        .map(|s| {
            by_move
                .get(s.program as usize)
                .and_then(|m| m.get(s.move_index).copied())
                .flatten()
        })
        .collect()
}

fn pass_spacing_near(
    scene: &Scene,
    near: &Near,
    tag: u16,
    want: &dyn Fn(&Piece) -> bool,
) -> Option<Spacing> {
    const DS: f64 = 0.1;
    let mut r = 0.0f64;
    let mut segs: Vec<Stretch> = Vec::new();
    for pc in scene.pieces.iter().filter(|pc| pc.op == tag && want(pc)) {
        let Some(br) = scene.tools.get(pc.tool as usize).and_then(ball_of) else {
            continue;
        };
        let (c0, c1) = centres(scene, pc, br);
        let d = sub(c1, c0);
        if dot(d, d) < 1e-12 {
            continue;
        }
        let mid = mul(add(c0, c1), 0.5);
        let Some((dist, q, _)) = near.nearest_within(mid, br + CONTACT + 0.01) else {
            continue;
        };
        if dist > br + CONTACT {
            continue;
        }
        let out = sub(mid, q);
        let out = if dist > 1e-9 {
            mul(out, 1.0 / dist)
        } else {
            [0.0; 3]
        };
        r = r.max(br);
        segs.push((c0, c1, out));
    }
    if segs.is_empty() {
        return None;
    }
    let reach = r.max(0.5);
    // (the stretches in cubes `reach` wide)
    let key = |p: [f64; 3]| p.map(|v| (v / reach).floor() as i64);
    let mut cells: std::collections::HashMap<[i64; 3], Vec<u32>> = Default::default();
    for (i, (c0, c1, _)) in segs.iter().enumerate() {
        let (a, b) = (key(*c0), key(*c1));
        for x in a[0].min(b[0])..=a[0].max(b[0]) {
            for y in a[1].min(b[1])..=a[1].max(b[1]) {
                for z in a[2].min(b[2])..=a[2].max(b[2]) {
                    cells.entry([x, y, z]).or_default().push(i as u32);
                }
            }
        }
    }
    let unit = |d: [f64; 3]| mul(d, 1.0 / dot(d, d).sqrt());
    let beside = |i: usize, p: [f64; 3], t: [f64; 3], out: [f64; 3]| -> (Option<f64>, bool) {
        let k = key(p);
        let mut best: Option<f64> = None;
        let mut again = false;
        for x in k[0] - 1..=k[0] + 1 {
            for y in k[1] - 1..=k[1] + 1 {
                for z in k[2] - 1..=k[2] + 1 {
                    let Some(list) = cells.get(&[x, y, z]) else {
                        continue;
                    };
                    for &j in list {
                        let j = j as usize;
                        if j == i {
                            continue;
                        }
                        let (q0, q1, _) = segs[j];
                        let e = sub(q1, q0);
                        let ee = dot(e, e);
                        if dot(unit(e), t).abs() < std::f64::consts::FRAC_1_SQRT_2 {
                            continue;
                        }
                        let s = (dot(sub(p, q0), e) / ee).clamp(0.0, 1.0);
                        let w = sub(add(q0, mul(e, s)), p);
                        let d = dot(w, w).sqrt();
                        if d > reach || dot(w, t).abs() > 0.5 * d {
                            continue;
                        }
                        if d <= RETRACE {
                            again = true;
                        } else if dot(w, out).abs() > 0.5 * d {
                            // (over or under it, not beside it: another level of the same pass)
                        } else if best.is_none_or(|b| d < b) {
                            best = Some(d);
                        }
                    }
                }
            }
        }
        (best, again)
    };
    let one = |(i, (c0, c1, out)): (usize, &Stretch)| -> (Vec<f64>, [f64; 3]) {
        let d = sub(*c1, *c0);
        let len = dot(d, d).sqrt();
        let t = unit(d);
        let n = (len / DS).ceil().max(1.0) as usize;
        let each = len / n as f64;
        let (mut found, mut alone, mut retraced) = (Vec::with_capacity(n), 0.0, 0.0);
        for k in 0..n {
            let p = add(*c0, mul(d, (k as f64 + 0.5) / n as f64));
            let (s, again) = beside(i, p, t, *out);
            match s {
                Some(s) => found.push(s),
                None if !again => alone += each,
                None => {}
            }
            if again {
                retraced += each;
            }
        }
        (found, [alone, retraced, len])
    };
    #[cfg(not(target_arch = "wasm32"))]
    let per: Vec<(Vec<f64>, [f64; 3])> = {
        use rayon::prelude::*;
        segs.par_iter().enumerate().map(one).collect()
    };
    #[cfg(target_arch = "wasm32")]
    let per: Vec<(Vec<f64>, [f64; 3])> = segs.iter().enumerate().map(one).collect();
    let mut all = Vec::new();
    let (mut alone, mut retraced, mut length) = (0.0, 0.0, 0.0);
    for (f, [a, r, l]) in per {
        all.extend(f);
        alone += a;
        retraced += r;
        length += l;
    }
    Some(Spacing {
        spread: Dist::of(all),
        length,
        alone,
        retraced,
        reach,
    })
}

/// `v` rounded up to three figures (a limit to tell: the value itself fits).
fn round_up(v: f64) -> f64 {
    if !(v > 0.0 && v.is_finite()) {
        return v;
    }
    let unit = 10f64.powf(v.log10().floor() - 2.0);
    let r = (v / unit).ceil() * unit;
    // (no 0.30000000000000004)
    format!("{r:.12}").parse().unwrap_or(r)
}

/// An operation's picked faces (`faces`), whichever type it is.
fn picks(op: &crate::job::Operation) -> Vec<String> {
    serde_json::to_value(op)
        .ok()
        .and_then(|v| {
            v.get("faces").and_then(|f| f.as_array()).map(|a| {
                a.iter()
                    .filter_map(|s| s.as_str().map(str::to_string))
                    .collect()
            })
        })
        .unwrap_or_default()
}

/// What an operation is in the plan.
#[derive(Debug, Clone)]
pub struct OpInfo {
    pub op: u32,
    /// Its id and name in the project, where known (a job has neither: [`ops_of`] leaves
    /// them out).
    pub id: Option<String>,
    pub name: Option<String>,
    pub program: String,
    pub kind: String,
    pub tool: u32,
    /// Its picked faces (face ids or painted ids); empty: none.
    pub faces: Vec<String>,
}

/// A job's operations as planned, in order.
pub fn ops_of(job: &Job) -> Vec<OpInfo> {
    let mut out = Vec::new();
    for prog in &job.programs {
        for op in &prog.operations {
            out.push(OpInfo {
                op: out.len() as u32,
                id: None,
                name: None,
                program: prog.name.clone(),
                kind: crate::op_name(op).to_string(),
                tool: op.tool(),
                faces: picks(op),
            });
        }
    }
    out
}

/// The report of a job's toolpaths `tps` on its part `mesh`.
pub fn report(job: &Job, tps: &[Toolpath], mesh: &Mesh, o: &Opts) -> Result<Report, String> {
    crate::phase("coverage report");
    check(mesh, o)?;
    let scene = Scene::of_job(job, tps)?;
    report_scene_kinds(
        &scene,
        mesh,
        &ops_of(job),
        job.stock_box.is_none(),
        o,
        &pass_kinds_of(job, tps),
    )
}

/// [`report`] on a stock already built: `ops` its operations (pieces tagged `op + 1`), `rotary`
/// whether the part turns about X (which way its faces are classed).
pub fn report_scene(
    scene: &Scene,
    mesh: &Mesh,
    ops: &[OpInfo],
    rotary: bool,
    o: &Opts,
) -> Result<Report, String> {
    report_scene_kinds(scene, mesh, ops, rotary, o, &[])
}

/// An edge by its ends' keys (in microns), the lesser first.
type Ends = ([i64; 3], [i64; 3]);

/// The edges of `mesh` between two facets wound alike (one of them turned over against the
/// other), and the area of the facets turned: each part of the mesh joined by edges two facets
/// use, its facets told which way they face against one of them, the smaller side's area (a
/// mesh turned inside out all of it has none).
fn turned(mesh: &Mesh) -> (usize, f64) {
    use std::collections::HashMap;
    let key = |p: [f64; 3]| [0, 1, 2].map(|k| (p[k] * 1000.0).round() as i64);
    let mut edges: HashMap<Ends, Vec<(usize, bool)>> = HashMap::new();
    for (i, t) in mesh.triangles.iter().enumerate() {
        for k in 0..3 {
            let (a, b) = (key(t[k]), key(t[(k + 1) % 3]));
            if a != b {
                edges
                    .entry(if a < b { (a, b) } else { (b, a) })
                    .or_default()
                    .push((i, a < b));
            }
        }
    }
    // (each facet's neighbours, and whether it is wound alike along the edge: turned)
    let mut next: Vec<Vec<(usize, bool)>> = vec![Vec::new(); mesh.triangles.len()];
    let mut flipped = 0;
    for v in edges.values() {
        if let [(i, fi), (j, fj)] = v[..] {
            next[i].push((j, fi == fj));
            next[j].push((i, fi == fj));
            flipped += usize::from(fi == fj);
        }
    }
    if flipped == 0 {
        return (0, 0.0);
    }
    let size = |t: &[[f64; 3]; 3]| {
        let (a, b) = (sub(t[1], t[0]), sub(t[2], t[0]));
        let n = [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ];
        0.5 * dot(n, n).sqrt()
    };
    let mut way: Vec<Option<bool>> = vec![None; mesh.triangles.len()];
    let mut area = 0.0;
    for s in 0..mesh.triangles.len() {
        if way[s].is_some() {
            continue;
        }
        way[s] = Some(false);
        let (mut stack, mut sides) = (vec![s], [0.0f64; 2]);
        while let Some(i) = stack.pop() {
            let w = way[i].unwrap_or(false);
            sides[usize::from(w)] += size(&mesh.triangles[i]);
            for &(j, turn) in &next[i] {
                if way[j].is_none() {
                    way[j] = Some(w != turn);
                    stack.push(j);
                }
            }
        }
        area += sides[0].min(sides[1]);
    }
    (flipped, area)
}

/// A mesh's open edges ([`open_gap`]): how many, and the area of the gaps they go round.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Open {
    edges: usize,
    gap: f64,
}

/// The open edges of `mesh` (used by one facet only, its vertices matched within a micron, and
/// no other facet covering them: [`uncovered`]) and the area of the gaps they go round. The edges are taken in groups, ends within [`CRACK`] mm
/// of each other in one group (a gap's own edges meet at their ends; so do a crack's two sides,
/// and a T-junction's long edge and the short ones along it), and each group's area is the
/// length of its edges' vector area (about its middle): a gap's own, and nothing for a crack
/// or a T-junction, whose sides run opposite ways. Two ends open apart (a tube) are two gaps,
/// each its own area: the vector area of them all together would cancel.
fn open_gap(mesh: &Mesh) -> Open {
    use std::collections::HashMap;
    let key = |p: [f64; 3]| [0, 1, 2].map(|k| (p[k] * 1000.0).round() as i64);
    // (each edge by its ends in order: how many facets use it, and the way the first ran)
    let mut edges: HashMap<Ends, (u32, [f64; 3], [f64; 3])> = HashMap::new();
    for t in &mesh.triangles {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            let (ka, kb) = (key(a), key(b));
            if ka == kb {
                continue;
            }
            let e = if ka < kb { (ka, kb) } else { (kb, ka) };
            edges.entry(e).or_insert((0, a, b)).0 += 1;
        }
    }
    let open: Vec<([f64; 3], [f64; 3])> = edges
        .values()
        .filter(|e| e.0 == 1)
        .map(|e| (e.1, e.2))
        .collect();
    let open = uncovered(mesh, open);
    if open.is_empty() {
        return Open { edges: 0, gap: 0.0 };
    }
    // (the ends: two an edge, joined to their edge's other end and to any end within CRACK)
    let n = open.len() * 2;
    let end = |i: usize| {
        if i.is_multiple_of(2) {
            open[i / 2].0
        } else {
            open[i / 2].1
        }
    };
    let mut up: Vec<usize> = (0..n).collect();
    fn root(up: &mut [usize], mut i: usize) -> usize {
        while up[i] != i {
            up[i] = up[up[i]];
            i = up[i];
        }
        i
    }
    let join = |up: &mut Vec<usize>, a: usize, b: usize| {
        let (ra, rb) = (root(up, a), root(up, b));
        if ra != rb {
            up[ra] = rb;
        }
    };
    let cell = |p: [f64; 3]| [0, 1, 2].map(|k| (p[k] / CRACK).floor() as i64);
    let mut grid: HashMap<[i64; 3], Vec<usize>> = HashMap::new();
    for i in 0..n {
        grid.entry(cell(end(i))).or_default().push(i);
    }
    for i in 0..n {
        if !i.is_multiple_of(2) {
            join(&mut up, i - 1, i);
        }
        let (p, c) = (end(i), cell(end(i)));
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    let Some(near) = grid.get(&[c[0] + dx, c[1] + dy, c[2] + dz]) else {
                        continue;
                    };
                    for &j in near {
                        let d = sub(end(j), p);
                        if j < i && dot(d, d) <= CRACK * CRACK {
                            join(&mut up, i, j);
                        }
                    }
                }
            }
        }
    }
    // (each group's vector area about its middle)
    let mut groups: HashMap<usize, (Vec<usize>, [f64; 3])> = HashMap::new();
    for (e, &(a, b)) in open.iter().enumerate() {
        let g = groups
            .entry(root(&mut up, 2 * e))
            .or_insert((Vec::new(), [0.0; 3]));
        g.0.push(e);
        g.1 = add(g.1, add(a, b));
    }
    let mut gap = 0.0;
    for (es, sum) in groups.values() {
        let mid = mul(*sum, 0.5 / es.len() as f64);
        let mut v = [0.0f64; 3];
        for &e in es {
            let (a, b) = (sub(open[e].0, mid), sub(open[e].1, mid));
            v = add(
                v,
                mul(
                    [
                        a[1] * b[2] - a[2] * b[1],
                        a[2] * b[0] - a[0] * b[2],
                        a[0] * b[1] - a[1] * b[0],
                    ],
                    0.5,
                ),
            );
        }
        gap += dot(v, v).sqrt();
    }
    Open {
        edges: open.len(),
        gap,
    }
}

/// The open edges of `mesh` ([`open_gap`]) that no facet covers ([`COVER`]): those whose middle
/// is further than that from every facet that touches neither of the edge's ends.
fn uncovered(mesh: &Mesh, open: Vec<([f64; 3], [f64; 3])>) -> Vec<([f64; 3], [f64; 3])> {
    use std::collections::HashMap;
    if open.is_empty() {
        return open;
    }
    let key = |p: [f64; 3]| [0, 1, 2].map(|k| (p[k] * 1000.0).round() as i64);
    // (the facets by the cells of a grid their boxes reach into)
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for p in mesh.triangles.iter().flatten() {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    let d = sub(hi, lo);
    let h = (dot(d, d).sqrt() / 100.0).max(1.0);
    let cell = |v: f64, k: usize| ((v - lo[k]) / h).floor() as i64;
    let mut grid: HashMap<[i64; 3], Vec<usize>> = HashMap::new();
    for (i, t) in mesh.triangles.iter().enumerate() {
        let r = |k: usize| {
            let (a, b) = (
                t[0][k].min(t[1][k]).min(t[2][k]),
                t[0][k].max(t[1][k]).max(t[2][k]),
            );
            cell(a, k)..=cell(b, k)
        };
        for x in r(0) {
            for y in r(1) {
                for z in r(2) {
                    grid.entry([x, y, z]).or_default().push(i);
                }
            }
        }
    }
    open.into_iter()
        .filter(|&(a, b)| {
            let (ka, kb) = (key(a), key(b));
            let m = mul(add(a, b), 0.5);
            let w = sub(b, a);
            let tol = COVER.min(0.25 * dot(w, w).sqrt());
            let r = |k: usize| cell(m[k] - tol, k)..=cell(m[k] + tol, k);
            for x in r(0) {
                for y in r(1) {
                    for z in r(2) {
                        let Some(ts) = grid.get(&[x, y, z]) else {
                            continue;
                        };
                        for &i in ts {
                            let t = &mesh.triangles[i];
                            if t.iter().any(|p| {
                                let kp = key(*p);
                                kp == ka || kp == kb
                            }) {
                                continue;
                            }
                            let q = sub(crate::left3d::closest(m, t), m);
                            if dot(q, q) <= tol * tol {
                                return false;
                            }
                        }
                    }
                }
            }
            true
        })
        .collect()
}

/// Whether `mesh` can be measured as `o` says: Err with why not (an open mesh; no spacing,
/// window or step; more sites or rays than [`MAX_SITES`] and [`MAX_RAYS`]). [`report`] asks it
/// first; a caller may ask it before it plans.
pub fn check(mesh: &Mesh, o: &Opts) -> Result<(), String> {
    if !(o.spacing > 0.0 && o.window > 0.0 && o.step > 0.0) {
        return Err("coverage: spacing, window and step must be over 0".into());
    }
    let area = surface_finish::area_of(mesh, None);
    // (some facets face the other way: their sites would be measured from inside)
    let (flipped, turned) = turned(mesh);
    if turned > TURNED_SHARE * area {
        return Err(format!(
            "coverage: the part's mesh's facets do not all face the same way ({flipped} edges \
             between two facets wound alike; {turned:.1} mm2 of its {area:.1} mm2 turned over \
             against the rest), so the sites on the turned ones would be measured from inside \
             the part. Coverage needs a mesh whose facets all face out (or all in); repair its \
             orientation"
        ));
    }
    // (an open mesh has no inside: its signed volume, which the normals' sign is read from,
    // says nothing, and a relief's sheet reads inside out)
    let open = open_gap(mesh);
    if open.gap > OPEN_SHARE * area {
        return Err(format!(
            "coverage: the part's mesh is not a closed solid ({} open edges round gaps of \
             {:.1} mm2, on {area:.1} mm2 of surface: an image relief's sheet or a surface), \
             so its inside cannot be told from its outside and every figure would be \
             measured from the wrong side. Coverage needs a closed part",
            open.edges, open.gap
        ));
    }
    // (as many sites as the area holds, and the scallop's rays at each: refused before any is
    // made where they are more than can be measured)
    let count = area / (o.spacing * o.spacing);
    if !count.is_finite() || count > MAX_SITES as f64 {
        return Err(format!(
            "coverage: a site every {} mm is {:.3e} sites on {:.1} mm2 of part, over the {} it \
             measures at most: the finest spacing for this part is {} mm",
            o.spacing,
            count,
            area,
            MAX_SITES,
            round_up((area / MAX_SITES as f64).sqrt())
        ));
    }
    let line = 2.0 * (o.window / o.step).round().max(1.0) + 1.0;
    if !line.is_finite() || count.max(1.0) * line > MAX_RAYS {
        return Err(format!(
            "coverage: a step of {} mm over a {} mm window is {:.3e} rays a line at each of \
             {:.0} sites, over the {:.0e} it measures at most: the finest step at this \
             spacing and window is {} mm",
            o.step,
            o.window,
            line,
            count.max(1.0),
            MAX_RAYS,
            round_up(2.0 * o.window / (MAX_RAYS / count.max(1.0) - 1.0).max(1.0))
        ));
    }
    Ok(())
}

/// [`report_scene`] with the kind of pass of each segment of the scene's playback
/// ([`pass_kinds_of`]; empty: every pass a regular one), for the pass spacing by kind.
pub fn report_scene_kinds(
    scene: &Scene,
    mesh: &Mesh,
    ops: &[OpInfo],
    rotary: bool,
    o: &Opts,
    kinds: &[Option<PassKind>],
) -> Result<Report, String> {
    check(mesh, o)?;
    let sign = surface_finish::winding(mesh);
    let area = surface_finish::area_of(mesh, None);
    let sites = surface_finish::sites(mesh, None, o.spacing, sign);
    if sites.is_empty() {
        return Err("coverage: the part has no surface to measure".into());
    }
    let site_area = area / sites.len() as f64;
    // (each operation's ball, and the last segment it cut in)
    let mut ball: Vec<Option<f64>> = vec![None; ops.len()];
    let mut last_seg: Vec<Option<u32>> = vec![None; ops.len()];
    for pc in &scene.pieces {
        let Some(k) = (pc.op as usize).checked_sub(1).filter(|k| *k < ops.len()) else {
            continue;
        };
        last_seg[k] = Some(last_seg[k].map_or(pc.seg, |s: u32| s.max(pc.seg)));
        if let Some(b) = scene.tools.get(pc.tool as usize).and_then(ball_of) {
            ball[k] = Some(ball[k].map_or(b, |x: f64| x.min(b)));
        }
    }
    let fit_r = o
        .ball
        .or_else(|| ball.iter().flatten().copied().reduce(f64::min));
    let most = ball
        .iter()
        .flatten()
        .copied()
        .chain(fit_r)
        .fold(0.0, f64::max);
    let reach = (most + 0.5).max(2.0);
    let near = Near::new(mesh, 1.0, reach);
    let part = Part {
        near: &near,
        sign,
        reach,
    };
    let fin = surface_finish::measure_scene(
        scene,
        u32::MAX,
        mesh,
        sign,
        &sites,
        &surface_finish::Opts {
            spacing: o.spacing,
            window: o.window,
            step: o.step,
        },
    );
    let end = rays(scene, &part, &sites, u32::MAX);
    let seen: Vec<Seen> = sites
        .iter()
        .zip(&end)
        .zip(&fin.per_site)
        .map(|((&(p, n), ray), s)| Seen {
            at: p,
            class: class_of(rotary, p, n),
            ray: *ray,
            h: s.h,
            uncut: s.uncut,
            fits: fit_r.is_none_or(|r| fits(&near, p, n, r)),
        })
        .collect();
    let all: Vec<&Seen> = seen.iter().collect();
    let mut regions = None;
    let mut operations = Vec::new();
    for (k, info) in ops.iter().enumerate() {
        let tag = (k + 1) as u16;
        let mine: Vec<&Seen> = seen.iter().filter(|s| s.ray.by == Some(tag)).collect();
        // (what it was pointed at: its picks' own sites, else the part's)
        let mut on = "part";
        let mut own: Option<(Vec<SiteAt>, f64)> = None;
        if !info.faces.is_empty() {
            if regions.is_none()
                && info
                    .faces
                    .iter()
                    .any(|f| crate::surface::painted(f, 0).is_none())
            {
                regions = Some(crate::geometry::face_regions(mesh, 30.0));
            }
            if let Ok(mask) = crate::face_mask_with(mesh, &info.faces, regions.as_ref()) {
                let a = surface_finish::area_of(mesh, Some(&mask));
                let s = surface_finish::sites(mesh, Some(&mask), o.spacing, sign);
                if !s.is_empty() {
                    let each = a / s.len() as f64;
                    own = Some((s, each));
                    on = "picks";
                }
            }
        }
        let (at, each) = match &own {
            Some((s, each)) => (s.as_slice(), *each),
            None => (sites.as_slice(), site_area),
        };
        let after = match last_seg[k] {
            Some(seg) => {
                let rs = rays(scene, &part, at, seg.saturating_add(1));
                let fit: Vec<bool> = at
                    .iter()
                    .map(|&(p, n)| ball[k].is_none_or(|r| fits(&near, p, n, r)))
                    .collect();
                let a = |n: usize| n as f64 * each;
                let over = |r: &Ray| r.left.is_some_and(|l| l > o.tolerance);
                After {
                    on,
                    sites: at.len(),
                    area: a(at.len()),
                    left: Dist::of_left(rs.iter().filter_map(|r| r.left).collect()),
                    over_tolerance: a(rs.iter().filter(|r| over(r)).count()),
                    over_tolerance_cannot_fit: a(rs
                        .iter()
                        .zip(&fit)
                        .filter(|(r, f)| over(r) && !**f)
                        .count()),
                    cannot_fit: a(fit.iter().filter(|f| !**f).count()),
                    gouge: a(rs
                        .iter()
                        .filter(|r| r.left.is_some_and(|l| l < -o.gouge))
                        .count()),
                    max_gouge: rs
                        .iter()
                        .filter_map(|r| r.left)
                        .fold(0.0, |m: f64, l| m.max(-l))
                        + 0.0,
                    no_stock: a(rs.iter().filter(|r| r.left.is_none()).count()),
                }
            }
            None => After {
                on,
                ..After::default()
            },
        };
        operations.push(OpCover {
            op: info.op,
            id: info.id.clone(),
            name: info.name.clone(),
            program: info.program.clone(),
            kind: info.kind.clone(),
            tool: info.tool,
            ball_radius: ball[k],
            cut: last_seg[k].is_some(),
            last_cut: cover(&mine, site_area, o),
            last_cut_classes: by_class(&mine, rotary, site_area, o),
            after,
            pass_spacing: ball[k].and_then(|_| pass_spacing_kinds(scene, &near, tag, kinds)),
        });
    }
    let worst = |f: &dyn Fn(&Seen) -> Option<f64>| {
        let mut w: Vec<[f64; 4]> = seen
            .iter()
            .filter_map(|s| f(s).map(|v| [v, s.at[0], s.at[1], s.at[2]]))
            .collect();
        w.sort_by(|a, b| b[0].total_cmp(&a[0]));
        w.truncate(10);
        w
    };
    Ok(Report {
        opts: *o,
        left_cap: LEFT_CAP,
        uncut_over: surface_finish::UNCUT,
        rotary,
        area,
        site_area,
        ball_radius: fit_r,
        whole: cover(&all, site_area, o),
        classes: by_class(&all, rotary, site_area, o),
        operations,
        worst_left: worst(&|s| {
            s.ray
                .left
                .filter(|l| s.fits && s.ray.by.is_some() && *l > o.tolerance)
        }),
        worst_gouge: worst(&|s| s.ray.left.map(|l| -l).filter(|g| *g > o.gouge)),
        unnamed: None,
    })
}

/// [`name_ops`]'s match: each operation's id and name, or why they do not match.
fn op_names(
    r: &Report,
    p: &crate::project::Project,
    setup: &str,
) -> Result<Vec<(String, Option<String>)>, String> {
    let s = p
        .setup(setup)
        .ok_or(format!("the project has no setup {setup:?}"))?;
    let ids = p.planned_op_ids(s);
    if ids.len() != r.operations.len() {
        return Err(format!(
            "setup {setup:?} plans {} operations, the report has {}",
            ids.len(),
            r.operations.len()
        ));
    }
    let mut named = Vec::with_capacity(ids.len());
    for (op, id) in r.operations.iter().zip(ids) {
        let po = s
            .operations
            .iter()
            .find(|o| o.id == id)
            .ok_or(format!("setup {setup:?} has no operation {id:?}"))?;
        // (a probe feature is planned as the bore or pocket it stands for)
        let kind = match &po.op {
            crate::job::Operation::ProbeFeature(pf) => pf.lower().ok(),
            o => Some(o.clone()),
        }
        .map(|o| crate::op_name(&o));
        if kind != Some(op.kind.as_str()) || po.op.tool() != op.tool {
            return Err(format!(
                "operation {} of the plan is {} on T{}, the project's {id:?} is {} on T{}",
                op.op + 1,
                op.kind,
                op.tool,
                crate::op_name(&po.op),
                po.op.tool()
            ));
        }
        named.push((id, Some(po.name.clone()).filter(|n| !n.is_empty())));
    }
    Ok(named)
}

/// Gives the report's operations their ids and names in setup `setup` of project `p` (the
/// one it was planned from): the operations the setup plans, in its outputs' order
/// ([`crate::project::Project::planned_op_ids`]), each checked against the one planned there
/// by its type and tool. Where they do not all match, none is named, and the report says why
/// (`unnamed`), as the Err does.
pub fn name_ops(r: &mut Report, p: &crate::project::Project, setup: &str) -> Result<(), String> {
    match op_names(r, p, setup) {
        Ok(named) => {
            for (op, (id, name)) in r.operations.iter_mut().zip(named) {
                op.id = Some(id);
                op.name = name;
            }
            r.unnamed = None;
            Ok(())
        }
        Err(e) => {
            for op in &mut r.operations {
                op.id = None;
                op.name = None;
            }
            r.unnamed = Some(e.clone());
            Err(e)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dexel::ToolSolid;
    use crate::toolpath::Move;

    const R: f64 = 1.5;
    const STEP: f64 = 0.6;

    fn ball(_: u32) -> Option<ToolSolid> {
        Some(ToolSolid {
            radius: R,
            ball: true,
            height: 20.0,
            cone: 0.0,
            tip: 0.0,
        })
    }

    /// A slab 20 x 12 x 2 mm, its top at Z 0 (the part), under a block 1 mm higher.
    fn slab() -> Mesh {
        cuboid([0.0, 0.0, -2.0], [20.0, 12.0, 0.0])
    }

    /// A box from `lo` to `hi`, its facets facing out.
    fn cuboid(lo: [f64; 3], hi: [f64; 3]) -> Mesh {
        let c = |i: usize| {
            [
                if i & 1 == 0 { lo[0] } else { hi[0] },
                if i & 2 == 0 { lo[1] } else { hi[1] },
                if i & 4 == 0 { lo[2] } else { hi[2] },
            ]
        };
        let quads = [
            [0, 2, 3, 1],
            [4, 5, 7, 6],
            [0, 1, 5, 4],
            [2, 6, 7, 3],
            [0, 4, 6, 2],
            [1, 3, 7, 5],
        ];
        let mut triangles = Vec::new();
        for q in quads {
            triangles.push([c(q[0]), c(q[1]), c(q[2])]);
            triangles.push([c(q[0]), c(q[2]), c(q[3])]);
        }
        Mesh {
            triangles,
            faces: vec![],
        }
    }

    /// Zigzag passes along X at each of `ys`, the ball's tip at `z`, as operation `id`.
    fn raster(id: u32, ys: &[f64], z: f64) -> Vec<Move> {
        let mut m = vec![
            Move::ToolChange {
                tool: 1,
                rpm: 10000,
            },
            Move::Operation {
                id,
                kind: "finish".into(),
                arcs: None,
                cycle: None,
                verbatim: None,
                verbatim_at: None,
                on_stock_from: None,
            },
            Move::Rapid3 {
                x: None,
                y: None,
                z: Some(5.0),
            },
            Move::Rapid3 {
                x: Some(-3.0),
                y: Some(ys[0]),
                z: None,
            },
        ];
        let line = |x: f64, y: f64| Move::Line3 {
            x,
            y,
            z,
            axis: [0.0, 0.0, 1.0],
            feed: 300.0,
        };
        m.push(line(-3.0, ys[0]));
        for (k, y) in ys.iter().enumerate() {
            let (a, b) = if k % 2 == 0 {
                (-3.0, 23.0)
            } else {
                (23.0, -3.0)
            };
            m.push(line(a, *y));
            m.push(line(b, *y));
        }
        m
    }

    /// A profile in X and Z (`outline` anticlockwise, X right and Z up) made solid from Y 0
    /// to 12, its ends covered by the rectangles `caps` (corners on the outline's points, so no
    /// edge ends along another), every facet facing out.
    fn prism(outline: &[[f64; 2]], caps: &[[[f64; 2]; 4]]) -> Mesh {
        let at = |p: [f64; 2], y: f64| [p[0], y, p[1]];
        let mut triangles = Vec::new();
        // (a quad's two facets, turned to face `out`)
        let mut quad = |q: [[f64; 3]; 4], out: [f64; 3]| {
            for t in [[q[0], q[1], q[2]], [q[0], q[2], q[3]]] {
                let (a, b) = (sub(t[1], t[0]), sub(t[2], t[0]));
                let n = [
                    a[1] * b[2] - a[2] * b[1],
                    a[2] * b[0] - a[0] * b[2],
                    a[0] * b[1] - a[1] * b[0],
                ];
                triangles.push(if dot(n, out) >= 0.0 {
                    t
                } else {
                    [t[0], t[2], t[1]]
                });
            }
        };
        for c in caps {
            quad(c.map(|p| at(p, 0.0)), [0.0, -1.0, 0.0]);
            quad(c.map(|p| at(p, 12.0)), [0.0, 1.0, 0.0]);
        }
        for k in 0..outline.len() {
            let (p, q) = (outline[k], outline[(k + 1) % outline.len()]);
            let out = [q[1] - p[1], 0.0, p[0] - q[0]];
            quad([at(p, 0.0), at(q, 0.0), at(q, 12.0), at(p, 12.0)], out);
        }
        Mesh {
            triangles,
            faces: vec![],
        }
    }

    /// [`scene_in`] with the block from `lo` to `hi`.
    fn scene_box(tp: &Toolpath, lo: [f64; 3], hi: [f64; 3]) -> Scene {
        let near = crate::exact::Near::Box { lo, hi };
        let (tools, pieces) = crate::exact::pieces(
            &near,
            &crate::sim3::segments3(std::slice::from_ref(tp)),
            &|t| ball(t).map(Solid::from),
            crate::exact::TOL,
        );
        Scene::new(crate::exact::Shape::block(lo, hi), tools, pieces)
    }

    fn scene(moves: Vec<Move>) -> Scene {
        scene_of(&toolpath(moves))
    }

    fn toolpath(moves: Vec<Move>) -> Toolpath {
        Toolpath {
            name: "t".into(),
            title: "t".into(),
            tool: Some((1, "ball".into())),
            notes: vec![],
            note_ops: vec![],
            reset_a: false,
            safe_r: 12.0,
            moves,
            reliefs: vec![],
            passes: Vec::new(),
            origin_comment: None,
            plunge_limit: None,
            ramp_angle: None,
            post: None,
        }
    }

    fn scene_of(tp: &Toolpath) -> Scene {
        scene_in(tp, -2.0)
    }

    /// [`scene_of`] with the block's bottom at `bottom`.
    fn scene_in(tp: &Toolpath, bottom: f64) -> Scene {
        scene_box(tp, [0.0, 0.0, bottom], [20.0, 12.0, 1.0])
    }

    fn info(op: u32) -> OpInfo {
        OpInfo {
            op,
            id: None,
            name: None,
            program: "t".into(),
            kind: "finish".into(),
            tool: 1,
            faces: vec![],
        }
    }

    fn opts() -> Opts {
        Opts {
            spacing: 0.4,
            ..Opts::default()
        }
    }

    fn class<'a>(r: &'a Report, name: &str) -> &'a Cover {
        &r.classes.iter().find(|c| c.class == name).unwrap().cover
    }

    /// A ball raster over the top, one stepover apart: the top is cut to the part within the
    /// scallop, whose height and the passes' spacing are the ones set; the sides and the
    /// underside, which no pass came to, are not gouged and the top has nothing uncut.
    #[test]
    fn a_raster_over_a_flat_reads_its_stepover_scallop_and_no_gouge() {
        let ys: Vec<f64> = (0..=24).map(|k| -1.2 + k as f64 * STEP).collect();
        let s = scene(raster(0, &ys, 0.0));
        let r = report_scene(&s, &slab(), &[info(0)], false, &opts()).unwrap();
        let top = class(&r, "top");
        let want = surface_finish::ball_scallop_flat(R, STEP);
        assert!((top.area - 240.0).abs() < 12.0, "{top:?}");
        assert!(
            top.left.max <= want + 0.002 && top.left.max > 0.5 * want,
            "{top:?}"
        );
        assert!(top.left.p5 > -0.001, "{top:?}");
        assert_eq!(top.gouge, 0.0, "{top:?}");
        assert_eq!(top.uncut, 0.0, "{top:?}");
        // (a 0.0303 mm cusp: over the 0.02 mm tolerance on the strips under the cusps only)
        assert!(
            top.over_tolerance > 0.0 && top.over_tolerance < 0.5 * top.area,
            "{top:?}"
        );
        assert!(
            (top.scallop.p50 - want).abs() < 0.003,
            "{:?} {want}",
            top.scallop
        );
        let op = &r.operations[0];
        assert!(op.cut);
        assert_eq!(op.ball_radius, Some(R));
        assert!(
            (op.last_cut.area - top.area).abs() < 0.1 * top.area,
            "{op:?}"
        );
        let sp = op.pass_spacing.unwrap();
        // (no pass of another kind: the regular passes are all of them)
        assert_eq!(sp.regular, Some(sp.all), "{sp:?}");
        assert_eq!((sp.pencil, sp.edge_wrap), (None, None), "{sp:?}");
        let sp = sp.all;
        assert!((sp.spread.p5 - STEP).abs() < 1e-6, "{sp:?}");
        assert!((sp.spread.p95 - STEP).abs() < 1e-6, "{sp:?}");
        assert_eq!((sp.alone, sp.retraced), (0.0, 0.0), "{sp:?}");
        // (the block's sides still stand 1 mm over the part's: no tool came down them)
        assert_eq!(r.whole.gouge, 0.0);
        assert_eq!(r.worst_gouge.len(), 0);
    }

    /// A pass of another kind (a fillet pencil's, by the toolpath's `passes`) midway between two
    /// of the raster's: the regular passes read their own stepover, as without it; all the
    /// passes together read the half stepover beside it; and the pencil pass, the only one of
    /// its kind, has none beside it. A comment put into the moves after does not move it.
    #[test]
    fn pass_spacing_is_told_by_the_kind_of_pass() {
        use crate::toolpath::PassSpan;
        let ys: Vec<f64> = (0..=24).map(|k| -1.2 + k as f64 * STEP).collect();
        let mut moves = raster(0, &ys, 0.0);
        // (the moves after the operation's marker, which the span counts from)
        let from = (moves.len() - 2) as u32;
        let mid = ys[5] + 0.5 * STEP;
        moves.push(Move::Rapid3 {
            x: None,
            y: None,
            z: Some(5.0),
        });
        moves.push(Move::Rapid3 {
            x: Some(-3.0),
            y: Some(mid),
            z: None,
        });
        for x in [-3.0, 23.0] {
            moves.push(Move::Line3 {
                x,
                y: mid,
                z: 0.0,
                axis: [0.0, 0.0, 1.0],
                feed: 300.0,
            });
        }
        let mut tp = toolpath(moves);
        tp.passes.push(PassSpan {
            op: 0,
            kind: PassKind::FilletPencil,
            from,
            to: from + 4,
        });
        tp.moves.insert(
            4,
            Move::Comment {
                text: "a note".into(),
            },
        );
        let s = scene_of(&tp);
        let kinds = kinds_of_segments(
            std::slice::from_ref(&tp),
            &crate::sim3::segments3(std::slice::from_ref(&tp)),
        );
        let r = report_scene_kinds(&s, &slab(), &[info(0)], false, &opts(), &kinds).unwrap();
        let sp = r.operations[0].pass_spacing.unwrap();
        let regular = sp.regular.unwrap();
        assert!((regular.spread.p5 - STEP).abs() < 1e-6, "{regular:?}");
        assert!((regular.spread.max - STEP).abs() < 1e-6, "{regular:?}");
        assert_eq!(regular.alone, 0.0, "{regular:?}");
        assert!((sp.all.spread.p5 - 0.5 * STEP).abs() < 1e-6, "{sp:?}");
        assert!((sp.all.spread.max - STEP).abs() < 1e-6, "{sp:?}");
        let pencil = sp.pencil.unwrap();
        assert_eq!(pencil.spread.count, 0, "{pencil:?}");
        assert!(
            pencil.length > 19.0 && (pencil.alone - pencil.length).abs() < 1e-9,
            "{pencil:?}"
        );
        assert!(
            (sp.all.length - regular.length - pencil.length).abs() < 1e-6,
            "{sp:?}"
        );
        assert_eq!(sp.edge_wrap, None);
        // (told nothing of the kinds: every pass a regular one)
        let plain = report_scene(&s, &slab(), &[info(0)], false, &opts()).unwrap();
        let plain = plain.operations[0].pass_spacing.unwrap();
        assert_eq!(plain.regular, Some(sp.all));
        assert_eq!(plain.all, sp.all);
    }

    /// Half the top cut 0.1 mm too deep and the other half not at all: the deep half is
    /// gouged by 0.1 mm, the other uncut, and each operation is told its own.
    #[test]
    fn a_pass_too_deep_is_a_gouge_and_a_half_not_cut_is_uncut() {
        // (op 0: Y up to 6 at the surface; op 1: the first 3 mm again, 0.1 mm too deep)
        let a: Vec<f64> = (0..=12).map(|k| -1.2 + k as f64 * STEP).collect();
        let b: Vec<f64> = (0..=6).map(|k| -1.2 + k as f64 * STEP).collect();
        let mut m = raster(0, &a, 0.0);
        m.extend(raster(1, &b, -0.1));
        let s = scene(m);
        let r = report_scene(&s, &slab(), &[info(0), info(1)], false, &opts()).unwrap();
        let top = class(&r, "top");
        assert!(top.gouge > 40.0 && top.gouge < 80.0, "{top:?}");
        assert!((top.max_gouge - 0.1).abs() < 0.002, "{top:?}");
        assert!(top.uncut > 80.0 && top.uncut < 130.0, "{top:?}");
        assert!((top.left.max - LEFT_CAP).abs() < 1e-9, "{top:?}");
        let (first, second) = (&r.operations[0], &r.operations[1]);
        assert_eq!(first.last_cut.gouge, 0.0, "{first:?}");
        assert!(second.last_cut.gouge > 40.0, "{second:?}");
        assert!(
            (second.last_cut.max_gouge - 0.1).abs() < 0.002,
            "{second:?}"
        );
        // (after the first alone nothing was gouged yet)
        assert_eq!(first.after.gouge, 0.0, "{first:?}");
        assert!(second.after.gouge > 40.0, "{second:?}");
        assert!(r.worst_gouge[0][0] > 0.09, "{:?}", r.worst_gouge);
    }

    /// One pass of the R1.5 ball along Y 6 with its tip 1 mm under the slab, the block ending
    /// with the slab: a slot right through the part. No stock is left along the rays of the
    /// sites over it, which is a gouge as deep as the slab is thick (2 mm), not "the stock
    /// never covered" them: the block as it came did.
    #[test]
    fn a_slot_right_through_the_part_is_a_gouge_not_no_stock() {
        let s = scene_in(&toolpath(raster(0, &[6.0], -3.0)), -2.0);
        let r = report_scene(&s, &slab(), &[info(0)], false, &opts()).unwrap();
        let top = class(&r, "top");
        // (the slot at the top: 3 mm wide over 20 mm, the ball's shank)
        assert!((top.gouge - 60.0).abs() < 5.0, "{top:?}");
        assert!((top.max_gouge - 2.0).abs() < 0.01, "{top:?}");
        assert_eq!(top.no_stock, 0.0, "{top:?}");
        // (and from under: 2.83 mm wide where the ball's round leaves the slab)
        let under = class(&r, "under");
        assert!((under.gouge - 56.6).abs() < 5.0, "{under:?}");
        assert_eq!(r.whole.no_stock, 0.0, "{:?}", r.whole);
        assert!((r.whole.max_gouge - 2.0).abs() < 0.01, "{:?}", r.whole);
        assert!((r.operations[0].after.max_gouge - 2.0).abs() < 0.01);
        // (over the slot's middle, from the top and from under: right through, 2 mm; and no
        // operation's own, with no stock left along the ray to say whose)
        let part = slab();
        let near = Near::new(&part, 1.0, 2.0);
        let part = Part {
            near: &near,
            sign: 1.0,
            reach: 2.0,
        };
        for (p, n) in [
            ([10.0, 6.0, 0.0], [0.0, 0.0, 1.0]),
            ([10.0, 6.0, -2.0], [0.0, 0.0, -1.0]),
        ] {
            let got = ray(&s, &part, p, n, u32::MAX);
            assert!((got.left.unwrap() + 2.0).abs() < 1e-3, "{got:?}");
            assert_eq!(got.by, None);
        }
        // (before the pass was made: the block as it came, 1 mm over the top, none gouged)
        let got = ray(&s, &part, [10.0, 6.0, 0.0], [0.0, 0.0, 1.0], 0);
        assert_eq!(got.left, Some(LEFT_CAP));
    }

    /// The same pass with its tip at the slab's underside, the block going on 4 mm below: a
    /// slot 2 mm deep whose floor is level with the part's underside. The sites over it are
    /// gouged, 2 mm over its middle (the ray leaves the part where it meets the stock), not
    /// "0 left" because the stock's point is on a face of the part.
    #[test]
    fn a_slot_as_deep_as_the_part_is_a_gouge_of_its_depth() {
        let s = scene_in(&toolpath(raster(0, &[6.0], -2.0)), -6.0);
        let r = report_scene(&s, &slab(), &[info(0)], false, &opts()).unwrap();
        let top = class(&r, "top");
        // (2.83 mm wide at the top: the ball's centre 0.5 mm under it)
        assert!((top.gouge - 56.6).abs() < 5.0, "{top:?}");
        assert!((top.max_gouge - 2.0).abs() < 0.01, "{top:?}");
        assert_eq!(top.no_stock, 0.0, "{top:?}");
        // (the operation's own: the slot's sites on top, where stock is left under them)
        let op = &r.operations[0];
        assert!(
            (op.last_cut_classes[0].cover.gouge - top.gouge).abs() < 1e-9,
            "{op:?}"
        );
        // (the sites over its middle: 2 mm; further out, as deep as the ball's round is there)
        for w in &r.worst_gouge {
            assert!(w[0] > 1.9 && w[0] < 2.001, "{:?}", r.worst_gouge);
        }
        let seen = |y: f64| -> f64 {
            let part = slab();
            let near = Near::new(&part, 1.0, 2.0);
            let part = Part {
                near: &near,
                sign: 1.0,
                reach: 2.0,
            };
            -ray(&s, &part, [10.0, y, 0.0], [0.0, 0.0, 1.0], u32::MAX)
                .left
                .unwrap()
        };
        assert!((seen(6.0) - 2.0).abs() < 1e-3, "{}", seen(6.0));
        // (1 mm off the middle: the ball's surface is 0.5 + sqrt(1.5^2 - 1) under the top)
        let want = 0.5 + (R * R - 1.0f64).sqrt();
        assert!((seen(7.0) - want).abs() < 2e-3, "{} {want}", seen(7.0));
        // (clear of the slot: the block's 1 mm over the part, never cut)
        assert!((seen(9.0) + LEFT_CAP).abs() < 1e-9, "{}", seen(9.0));
    }

    /// A top shaved 0.1 mm too low reads 0.1 mm at a site on a wall just under it too, whose
    /// ray runs along the cut: no deeper than the cut is in the part.
    #[test]
    fn a_ray_along_a_shallow_cut_reads_no_deeper_than_the_cut() {
        let ys: Vec<f64> = (0..=24).map(|k| -1.2 + k as f64 * STEP).collect();
        let s = scene(raster(0, &ys, -0.1));
        let part = slab();
        let near = Near::new(&part, 1.0, 2.0);
        let part = Part {
            near: &near,
            sign: 1.0,
            reach: 2.0,
        };
        // (on the wall at Y 0, 0.05 mm under the top: the ray runs 12 mm through the cut)
        let r = ray(&s, &part, [10.0, 0.0, -0.05], [0.0, -1.0, 0.0], u32::MAX);
        let g = -r.left.unwrap();
        assert!(g > 0.07 && g <= 0.1 + 1e-6, "{r:?}");
    }

    /// An open mesh (the slab without its underside: a relief's sheet) is refused, and says
    /// why; so are a spacing and a step too fine to measure, with the ones that fit.
    #[test]
    fn an_open_mesh_and_too_many_sites_are_refused() {
        let s = scene(raster(0, &[6.0], 0.0));
        let mut open = slab();
        open.triangles.drain(0..2);
        let e = report_scene(&s, &open, &[info(0)], false, &opts()).unwrap_err();
        assert!(
            e.contains("not a closed solid") && e.contains("open edges"),
            "{e}"
        );
        // (a crack with no area to it: one corner of the underside pulled 0.01 mm along it)
        let mut cracked = slab();
        cracked.triangles[0][0][0] += 0.01;
        assert!(crate::left3d::check_mesh(&cracked).open_edges > 0);
        assert!(check(&cracked, &opts()).is_ok());
        let with = |spacing: f64, step: f64| {
            let o = Opts {
                spacing,
                step,
                ..Opts::default()
            };
            report_scene(&s, &slab(), &[info(0)], false, &o).unwrap_err()
        };
        // (the slab is 608 mm2: 2 million sites at 0.0175 mm)
        let e = with(0.001, 0.02);
        assert!(
            e.contains("finest spacing for this part is 0.0175 mm"),
            "{e}"
        );
        let e = with(0.5, 1e-9);
        assert!(e.contains("finest step"), "{e}");
        assert!(check(&slab(), &Opts::default()).is_ok());
        assert!(check(
            &slab(),
            &Opts {
                spacing: 0.0175,
                ..Opts::default()
            }
        )
        .is_ok());
    }

    /// A slot 6 mm deep through the edge of a block 10 mm thick (the ball's centre line 1 mm in
    /// from the face at Y 12): the top over it reads the slot's depth, 6 mm, as a slot in the
    /// middle would, not its width. The face at Y 12, cut away down to the slot's floor, is
    /// not the one the cut came in through: the tool came down through the top.
    #[test]
    fn a_slot_through_the_edge_reads_its_depth_not_its_width() {
        let block = cuboid([0.0, 0.0, -10.0], [20.0, 12.0, 0.0]);
        let s = scene_box(
            &toolpath(raster(0, &[11.0, 11.6], -6.0)),
            [0.0, 0.0, -11.0],
            [20.0, 12.0, 1.0],
        );
        let r = report_scene(&s, &block, &[info(0)], false, &opts()).unwrap();
        let top = class(&r, "top");
        assert!(top.max_gouge > 5.9 && top.max_gouge < 6.001, "{top:?}");
        assert!(r.worst_gouge[0][0] > 5.9, "{:?}", r.worst_gouge);
        // (the face at Y 12 reads as far as the cut goes in from it: about 2.5 mm, under the
        // ball's centre lines 0.4 to 1 mm in and its 1.5 mm radius)
        let walls = class(&r, "walls");
        assert!(walls.max_gouge > 2.0 && walls.max_gouge < 2.6, "{walls:?}");
    }

    /// A rib 0.8 mm thick and 3 mm tall on a slab, cut right away by a raster down to the
    /// slab's top: the rib's top reads 3 mm, how far the cut went down through it, not the
    /// 0.8 mm across it; its sides read 0.8 mm (the cut right through it across).
    #[test]
    fn a_thin_rib_cut_away_reads_its_height() {
        let rib = prism(
            &[
                [0.0, -2.0],
                [9.6, -2.0],
                [10.4, -2.0],
                [20.0, -2.0],
                [20.0, 0.0],
                [10.4, 0.0],
                [10.4, 3.0],
                [9.6, 3.0],
                [9.6, 0.0],
                [0.0, 0.0],
            ],
            &[
                [[0.0, -2.0], [9.6, -2.0], [9.6, 0.0], [0.0, 0.0]],
                [[9.6, -2.0], [10.4, -2.0], [10.4, 0.0], [9.6, 0.0]],
                [[10.4, -2.0], [20.0, -2.0], [20.0, 0.0], [10.4, 0.0]],
                [[9.6, 0.0], [10.4, 0.0], [10.4, 3.0], [9.6, 3.0]],
            ],
        );
        assert!(check(&rib, &opts()).is_ok());
        let ys: Vec<f64> = (0..=24).map(|k| -1.2 + k as f64 * STEP).collect();
        let s = scene_box(
            &toolpath(raster(0, &ys, 0.0)),
            [0.0, 0.0, -2.0],
            [20.0, 12.0, 4.0],
        );
        let r = report_scene(&s, &rib, &[info(0)], false, &opts()).unwrap();
        assert!(
            r.whole.max_gouge > 2.95 && r.whole.max_gouge < 3.001,
            "{:?}",
            r.whole
        );
        let top = r.worst_gouge[0];
        assert!(
            top[0] > 2.95 && (top[3] - 3.0).abs() < 1e-6,
            "{:?}",
            r.worst_gouge
        );
        let walls = class(&r, "walls");
        assert!(
            walls.max_gouge > 0.7 && walls.max_gouge < 0.801,
            "{walls:?}"
        );
    }

    /// A box open at both ends (a tube: the gaps' vector areas cancel) is not a closed solid;
    /// a box with its facets all turned in is one, measured the other way round; a box with
    /// one facet turned is refused for that, not for being open; cracks and T-junctions are
    /// let by.
    #[test]
    fn open_ends_and_turned_facets_are_told_apart() {
        let o = opts();
        // (the slab's quads: under, top, Y 0, Y 12, X 0, X 20)
        let mut tube = slab();
        tube.triangles.drain(8..12);
        let e = check(&tube, &o).unwrap_err();
        assert!(
            e.contains("not a closed solid") && e.contains("open edges"),
            "{e}"
        );
        let mut inside_out = slab();
        for t in &mut inside_out.triangles {
            t.swap(1, 2);
        }
        assert!(check(&inside_out, &o).is_ok());
        // (the top turned over: 240 of 608 mm2)
        let mut top = slab();
        for t in &mut top.triangles[2..4] {
            t.swap(1, 2);
        }
        let e = check(&top, &o).unwrap_err();
        assert!(
            e.contains("do not all face the same way")
                && e.contains("240.0 mm2 of its 608.0 mm2 turned")
                && !e.contains("not a closed solid"),
            "{e}"
        );
        // (one facet of a side turned over, 20 mm2: under TURNED_SHARE, let by)
        let mut one = slab();
        one.triangles[4].swap(1, 2);
        assert!(crate::left3d::check_mesh(&one).flipped_edges > 0);
        assert!(check(&one, &o).is_ok());
        // (a T-junction: the top's edge at Y 12 split in two on the top's side only)
        let mut tj = slab();
        let top: Vec<[[f64; 3]; 3]> = tj
            .triangles
            .iter()
            .filter(|t| t.iter().all(|p| p[2] == 0.0))
            .copied()
            .collect();
        tj.triangles.retain(|t| !t.iter().all(|p| p[2] == 0.0));
        let (a, b, c, d) = (
            [0.0, 0.0, 0.0],
            [20.0, 0.0, 0.0],
            [20.0, 12.0, 0.0],
            [0.0, 12.0, 0.0],
        );
        let m = [10.0, 12.0, 0.0];
        assert_eq!(top.len(), 2);
        tj.triangles
            .extend([[a, b, c], [a, c, m], [a, m, d]].into_iter().map(|mut t| {
                // (as the slab's top faces)
                let (u, v) = (sub(t[1], t[0]), sub(t[2], t[0]));
                if u[0] * v[1] - u[1] * v[0] < 0.0 {
                    t.swap(1, 2);
                }
                t
            }));
        assert!(crate::left3d::check_mesh(&tj).open_edges > 0);
        assert!(check(&tj, &o).is_ok());
        // (a crack all along a seam: the top lifted 0.01 mm off the walls)
        let mut crack = slab();
        for t in &mut crack.triangles {
            if t.iter().all(|p| p[2] == 0.0) {
                for p in t.iter_mut() {
                    p[2] += 0.01;
                }
            }
        }
        assert!(crate::left3d::check_mesh(&crack).open_edges >= 4);
        assert!(check(&crack, &o).is_ok());
    }

    /// The material left's mean over sites that stop at [`LEFT_CAP`] is a lower bound, and
    /// says so; a scallop's never is.
    #[test]
    fn a_mean_at_the_cap_is_a_lower_bound() {
        let s = scene_in(&toolpath(raster(0, &[6.0], -2.0)), -6.0);
        let r = report_scene(&s, &slab(), &[info(0)], false, &opts()).unwrap();
        assert!(r.whole.left.max >= LEFT_CAP - 1e-9);
        assert!(r.whole.left.mean_is_lower_bound);
        assert!(!r.whole.scallop.mean_is_lower_bound);
        let v = serde_json::to_value(&r).unwrap();
        assert_eq!(v["whole"]["left"]["mean_is_lower_bound"], true);
        assert_eq!(v["whole"]["scallop"]["mean_is_lower_bound"], false);
        assert!(v.get("unnamed").is_none());
        // (nothing at the cap: a plain mean)
        let d = Dist::of_left(vec![0.1, -0.2, 0.3]);
        assert!(!d.mean_is_lower_bound);
    }

    /// The operations are named from the project only where the setup plans as many as the
    /// report has, each of the same type and tool; otherwise none is, and the report says why.
    #[test]
    fn operations_are_named_only_where_they_match_the_project() {
        let project = |ops: &str, outputs: &str| {
            let text = format!(
                r#"schema_version = "0.2"
name = "p"
models = []

[[tools]]
number = 1
description = "3.175 mm flat"
kind = "flat"
diameter = 3.175
flute_length = 5.0
shank_diameter = 3.175
stickout = 20.0
holder_diameter = 20.0

[[setups]]
id = "s1"
name = "S"
machine = "makera-carvera-4axis"
spindle_rpm = 12000
part = []
outputs = [{{ name = "o", title = "o", operations = [{outputs}] }}]

[setups.stock]
shape = "box"
min = [0.0, 0.0, -2.0]
max = [20.0, 12.0, 1.0]

[setups.holding]
kind = "vise"
tailstock = false
{ops}"#
            );
            crate::project::Project::from_json_any(&text).unwrap().0
        };
        let op = |id: &str, name: &str| {
            format!(
                r#"
[[setups.operations]]
id = "{id}"
name = "{name}"
type = "pocket"
tool = 1
rect = [0.0, 0.0, 20.0, 12.0]
depth = 1.0
step_down = 1.0
stepover = 0.5
feed = 300.0
plunge_feed = 60.0
"#
            )
        };
        let s = scene(raster(0, &[6.0], 0.0));
        let mut r = report_scene(&s, &slab(), &[info(0)], false, &opts()).unwrap();
        // (the report's one is a "finish"; the project's a pocket)
        let p = project(&op("a", "Pocket A"), r#""a""#);
        let e = name_ops(&mut r, &p, "s1").unwrap_err();
        assert!(
            e.contains("is finish on T1") && e.contains("is pocket on T1"),
            "{e}"
        );
        assert_eq!(r.unnamed.as_deref(), Some(e.as_str()));
        assert_eq!(r.operations[0].id, None);
        r.operations[0].kind = "pocket".into();
        name_ops(&mut r, &p, "s1").unwrap();
        assert_eq!(r.operations[0].id.as_deref(), Some("a"));
        assert_eq!(r.operations[0].name.as_deref(), Some("Pocket A"));
        assert_eq!(r.unnamed, None);
        // (two planned, one in the report: none named, and why)
        let two = project(&(op("a", "A") + &op("b", "B")), r#""a", "b""#);
        let e = name_ops(&mut r, &two, "s1").unwrap_err();
        assert!(e.contains("plans 2 operations, the report has 1"), "{e}");
        assert_eq!(r.operations[0].id, None);
        assert!(name_ops(&mut r, &p, "nope")
            .unwrap_err()
            .contains("no setup"));
    }

    #[test]
    fn faces_are_classed_by_the_way_they_look() {
        // (a part on the 4th axis: out from the axis, round it, along it)
        assert_eq!(class_of(true, [0.0, 0.0, 5.0], [0.0, 0.0, 1.0]), 0);
        assert_eq!(class_of(true, [0.0, 0.0, 5.0], [0.0, 1.0, 0.0]), 1);
        assert_eq!(class_of(true, [0.0, 0.0, 5.0], [-1.0, 0.0, 0.0]), 2);
        assert_eq!(class_of(false, [0.0; 3], [0.0, 0.0, 1.0]), 0);
        assert_eq!(class_of(false, [0.0; 3], [1.0, 0.0, 0.0]), 1);
        assert_eq!(class_of(false, [0.0; 3], [0.0, 0.0, -1.0]), 2);
    }

    #[test]
    fn a_ball_does_not_fit_an_inside_corner_tighter_than_it() {
        let m = slab();
        let near = Near::new(&m, 1.0, 3.0);
        // (over the middle of the top it fits; the slab has no inside corner at all)
        assert!(fits(&near, [10.0, 6.0, 0.0], [0.0, 0.0, 1.0], R));
        // (a point "inside" a wall's reach: the ball's centre 0.5 mm from the top)
        assert!(!fits(&near, [10.0, 6.0, -1.0], [0.0, 0.0, 1.0], R));
    }
}
