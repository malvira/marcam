//! Tool holder and shank collisions: whether anything above the flutes (the shank up to the
//! stickout, then the holder) touches material that is still there when the tool passes.
//!
//! The tool stands along machine +Z. Its body above the tip is two cylinders: the shank
//! (`flute_length..stickout`, shank radius) and the holder (`stickout..stickout + holder
//! length`, holder radius). The flutes cut; the rest must not touch the stock. The check
//! runs inside the material-removal simulation: before each move is cut, every evaluated tool
//! position along it is tested against the stock as the earlier moves left it (the rotary
//! [`RadialMap`] or the 3-axis [`Heightmap3`]), and the deepest contact is reported per move.
//!
//! The rotary stock outside the simulated X range is taken as uncut bar (the stock radius
//! over the stock's length, `-length..0`). Chucks, tailstocks and vises are not modelled.

use crate::det::Det;
use crate::dropcutter::Cutter;
use crate::job::{Tool, ToolShape};
use crate::sim::{self, RadialMap, Segment, SimStats};
use crate::sim3::{self, Heightmap3};
use crate::Toolpath;
use serde::Serialize;
use std::f64::consts::{PI, TAU};

/// Holder (collet nut) diameter when a tool does not give one (mm).
pub const DEFAULT_HOLDER_DIAMETER: f64 = 20.0;
/// Holder length when a tool does not give one (mm).
pub const DEFAULT_HOLDER_LENGTH: f64 = 30.0;
/// Stickout when a tool does not give one: flute length plus this (mm).
pub const DEFAULT_STICKOUT_MARGIN: f64 = 5.0;
/// Shank diameter when a tool does not give one (mm): a smaller cutter is ground on a 1/8 in
/// shank; a larger one is its own.
pub const DEFAULT_SHANK_DIAMETER: f64 = 3.175;
/// Flute length when a tool does not give one: this many cutting diameters.
pub const DEFAULT_FLUTE_DIAMETERS: f64 = 3.0;
/// A tapered shank is checked in steps this long at most (mm).
pub const TAPER_STEP: f64 = 0.25;
/// Contacts shallower than this are not reported (mm): a cell's worth of rounding.
pub const CONTACT_TOL: f64 = 0.01;
/// Tool positions checked along a move are at most this far apart (mm), or the
/// simulation's step if that is coarser.
pub const CHECK_STEP: f64 = 0.5;
/// At most this many collisions are listed per program.
pub const MAX_LISTED: usize = 50;
/// Moves in collision are counted up to this many per program; past it the program is
/// reported as having more (`more`) and the rest of it is not checked (a program that far
/// wrong needs changing anyway, and checking every move of it can take minutes).
pub const MAX_COUNTED: usize = 10_000;

/// What of a tool is above its flutes, with every field filled.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct ToolBody {
    /// Cutting radius (the flutes').
    pub cut_radius: f64,
    pub flute_length: f64,
    pub shank_radius: f64,
    /// The shank's radius where it leaves the flutes, and how far above them it is as wide as
    /// [`ToolBody::shank_radius`] (a cone between; 0: straight).
    pub neck_radius: f64,
    /// From the tip to the neck's end, where the cone (or the shank) starts; the flute length:
    /// no neck.
    pub neck_length: f64,
    pub taper: f64,
    pub stickout: f64,
    pub holder_radius: f64,
    pub holder_length: f64,
}

fn cutting_diameter(shape: &ToolShape) -> f64 {
    match *shape {
        ToolShape::Flat { diameter }
        | ToolShape::Ball { diameter }
        | ToolShape::TaperedBall { diameter, .. } => diameter,
        ToolShape::Vbit { diameter, .. } => diameter.unwrap_or(3.175),
    }
}

impl ToolBody {
    /// The tool's body, defaults filled: flute length 3 diameters, shank the cutting
    /// diameter (at least 3.175 mm), stickout flute + 5 mm, holder 20 mm across and 30 mm long.
    pub fn of(tool: &Tool) -> ToolBody {
        let d = cutting_diameter(&tool.shape);
        let flute = tool
            .flute_length
            .unwrap_or(DEFAULT_FLUTE_DIAMETERS * d)
            .max(0.0);
        let stickout = tool
            .stickout
            .unwrap_or(flute + DEFAULT_STICKOUT_MARGIN)
            .max(flute);
        ToolBody {
            cut_radius: d / 2.0,
            flute_length: flute,
            shank_radius: tool.shank_diameter.unwrap_or(d.max(DEFAULT_SHANK_DIAMETER)) / 2.0,
            neck_radius: tool.neck_diameter.map_or(d, |n| n.min(d)) / 2.0,
            neck_length: tool.neck_length.unwrap_or(flute).max(flute),
            taper: tool.shank_taper.unwrap_or(0.0).max(0.0),
            stickout,
            holder_radius: tool.holder_diameter.unwrap_or(DEFAULT_HOLDER_DIAMETER) / 2.0,
            holder_length: tool.holder_length.unwrap_or(DEFAULT_HOLDER_LENGTH),
        }
    }

    /// The parts that must not touch: (which, from, to above the tip, radius).
    fn zones(&self) -> Vec<(Contact, f64, f64, f64)> {
        let mut out: Vec<_> = self
            .shank_parts()
            .into_iter()
            .map(|(lo, hi, r)| (Contact::Shank, lo, hi, r))
            .collect();
        out.push((
            Contact::Holder,
            self.stickout,
            self.stickout + self.holder_length,
            self.holder_radius,
        ));
        out
    }

    /// The shank as cylinders (from, to above the tip, radius): the neck, the cone in steps of at most
    /// [`TAPER_STEP`], each as wide as the cone at its top, then the straight rest.
    pub fn shank_parts(&self) -> Vec<(f64, f64, f64)> {
        let (f, top) = (self.neck_length, self.stickout);
        let cone = if self.neck_radius < self.shank_radius {
            self.taper
        } else {
            0.0
        };
        let n = (cone / TAPER_STEP).ceil() as usize;
        let mut out = Vec::new();
        if f > self.flute_length {
            out.push((self.flute_length, f, self.neck_radius));
        }
        for k in 0..n {
            let (a, b) = (k as f64 / n as f64, (k + 1) as f64 / n as f64);
            let r = self.neck_radius + (self.shank_radius - self.neck_radius) * b;
            let (lo, hi) = (f + cone * a, (f + cone * b).min(top));
            if hi > lo {
                out.push((lo, hi, r));
            }
        }
        if top > f + cone || out.is_empty() {
            out.push((f + cone, top.max(f + cone), self.shank_radius));
        }
        out
    }

    /// Height above the tip below which nothing but the flutes is.
    fn lowest(&self) -> f64 {
        self.flute_length
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Contact {
    #[serde(rename = "shank")]
    Shank,
    #[serde(rename = "holder")]
    Holder,
    /// Stock taken above the flutes, inside the cutting diameter: the neck or the shank is in
    /// the cut.
    #[serde(rename = "cutting above the flutes")]
    AboveFlutes,
    /// The shank against the vise's jaws.
    #[serde(rename = "shank on the vise jaws")]
    ShankOnJaws,
    /// The holder against the vise's jaws.
    #[serde(rename = "holder on the vise jaws")]
    HolderOnJaws,
    /// The tool (any of it) against the 4th axis's chuck.
    #[serde(rename = "tool on the chuck")]
    OnChuck,
    /// The tool (any of it) against the tailstock.
    #[serde(rename = "tool on the tailstock")]
    OnTailstock,
}

impl std::fmt::Display for Contact {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Contact::Shank => "shank",
            Contact::Holder => "holder",
            Contact::AboveFlutes => "cutting above the flutes",
            Contact::ShankOnJaws => "shank on the vise jaws",
            Contact::HolderOnJaws => "holder on the vise jaws",
            Contact::OnChuck => "tool on the chuck",
            Contact::OnTailstock => "tool on the tailstock",
        })
    }
}

/// One move where the shank or holder touches material.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Collision {
    /// Index of the move in its toolpath.
    pub move_index: usize,
    /// G-code line of the move (1-based), when known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<usize>,
    pub tool: u32,
    pub contact: Contact,
    /// How far into the material the part reaches (mm, along the tool axis).
    pub depth: f64,
    /// Tool tip there: machine [x, y, z], with the rotary axis at `a` (deg).
    pub tip: [f64; 3],
    pub a: f64,
    pub rapid: bool,
    /// The operation, by its number in the plan (from 0), when the move is in one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub op: Option<u32>,
}

/// What one operation's tool would need to clear, from the collisions counted.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Need {
    /// The operation's number in the plan (from 0), and its type.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub op: Option<u32>,
    pub kind: String,
    pub tool: u32,
    /// Its moves in collision (those counted).
    pub count: usize,
    /// The flute length that clears the shank and the cut there (mm), when that is what hits.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub flute_length: Option<f64>,
    /// The stickout that clears the holder there (mm), when that is what hits.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stickout: Option<f64>,
}

impl Need {
    /// "T2 clears with 6.4 mm of flutes (it has 6 mm)", or the stickout, or both.
    pub fn said(&self, body: &ToolBody) -> String {
        let mut by = Vec::new();
        if let Some(f) = self.flute_length {
            let what = if body.neck_length > body.flute_length {
                "flutes and neck"
            } else {
                "flutes"
            };
            by.push(format!(
                "{f:.1} mm of {what} (it has {} mm)",
                body.neck_length
            ));
        }
        if let Some(l) = self.stickout {
            by.push(format!(
                "{l:.1} mm of stickout (it has {} mm)",
                body.stickout
            ));
        }
        if by.is_empty() {
            return String::new();
        }
        format!("T{} needs {}", self.tool, by.join(" and "))
    }
}

/// Collisions in one program.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct CollisionReport {
    pub program: String,
    /// Moves with a collision (even past the listed ones), up to [`MAX_COUNTED`].
    pub count: usize,
    /// The check stopped at [`MAX_COUNTED`]: more moves may collide.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub more: bool,
    /// Deepest contact (mm) among those found.
    pub max_depth: f64,
    /// The first [`MAX_LISTED`] collisions, in program order.
    pub collisions: Vec<Collision>,
    /// No collision, but this many moves (up to [`MAX_COUNTED`]) pass with the shank or the
    /// holder within [`NEAR_MISS`] of the stock or what holds it: a near miss, said as a
    /// warning (runout or deflection and they touch).
    #[serde(skip_serializing_if = "is_zero")]
    pub near: usize,
    /// The near-miss count stopped at [`MAX_COUNTED`].
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub near_more: bool,
    /// The first near miss: its move, and its G-code line (1-based) when known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub near_first: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub near_line: Option<usize>,
    /// By operation, what its tool would need to clear ([`needs`]).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub needs: Vec<Need>,
    /// Every collision counted (up to [`MAX_COUNTED`]), for [`CollisionReport::keep`].
    #[serde(skip)]
    pub all: Vec<Collision>,
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

/// How close the shank or the holder may pass to the stock (or the chuck, the jaws) before the
/// check says so (mm): a near miss, a warning.
pub const NEAR_MISS: f64 = 0.5;

impl CollisionReport {
    /// Whether the check has counted [`MAX_COUNTED`] moves and stops.
    fn full(&self) -> bool {
        self.count >= MAX_COUNTED
    }

    /// "12" or "1000+" moves.
    pub fn count_text(&self) -> String {
        format!("{}{}", self.count, if self.more { "+" } else { "" })
    }

    fn add(&mut self, c: Collision) {
        self.count += 1;
        self.max_depth = self.max_depth.max(c.depth);
        if self.collisions.len() < MAX_LISTED {
            self.collisions.push(c.clone());
        }
        self.all.push(c);
    }

    /// Only the collisions `keep` says (the others found clear after all): counted, listed
    /// and the deepest again. (Past [`MAX_COUNTED`] the moves not counted stay as said.)
    pub fn keep(&mut self, keep: impl Fn(&Collision) -> bool) {
        let before = self.all.len();
        self.all.retain(|c| keep(c));
        self.count -= before - self.all.len();
        self.max_depth = self.all.iter().map(|c| c.depth).fold(0.0, f64::max);
        self.collisions = self.all.iter().take(MAX_LISTED).cloned().collect();
    }
}

/// Deepest contact of the tool body with tip at machine `tip`, rotary axis at `a_deg`,
/// against a radial stock map. `bar` is the starting bar, also taken as uncut outside the
/// map: (radius, x from, x to).
pub fn contact_radial(
    stock: &RadialMap,
    bar: (f64, f64, f64),
    tip: [f64; 3],
    a_deg: f64,
    body: &ToolBody,
) -> Option<(Contact, f64)> {
    let g = stock.grid;
    let a = a_deg.to_radians();
    let mut best: Option<(Contact, f64)> = None;
    for (which, lo, hi, rad) in body.zones() {
        if rad <= 0.0 || hi <= lo {
            continue;
        }
        let z_lo = tip[2] + lo;
        let z_hi = tip[2] + hi;
        // the stock never grows: nothing is above the starting bar radius
        if z_lo >= bar.0 {
            continue;
        }
        let mut deepest = 0.0f64;
        // the highest material point inside the zone's cylinder, over the columns it spans
        let mut take = |zmax: f64| {
            if zmax > z_lo {
                // (a step of a tapered shank: how far up it would have to be, not its length)
                let cap = if which == Contact::Shank {
                    tip[2] + body.stickout
                } else {
                    z_hi
                };
                deepest = deepest.max(zmax.min(cap) - z_lo);
            }
        };
        // columns inside the map
        let i0 = (((tip[0] - rad - g.x0) / g.dx - 0.5).ceil()).max(0.0) as usize;
        let i1 = ((tip[0] + rad - g.x0) / g.dx - 0.5).floor();
        // only rays pointing high enough can reach z_lo: sin(th) > z_lo / bar radius
        let span = TAU / g.na as f64;
        let th0 = if z_lo > 0.0 {
            (z_lo / bar.0).min(1.0).dasin()
        } else {
            0.0
        };
        // part angles φ = th - a over th in (th0, π - th0), widened by a cell each side
        let j_lo = ((th0 - a) / span - 1.5).floor() as i64;
        let j_hi = ((PI - th0 - a) / span + 0.5).ceil() as i64;
        let na = g.na as i64;
        if i1 >= 0.0 {
            for i in i0..=(i1 as usize).min(g.nx.saturating_sub(1)) {
                let dx = g.x(i) - tip[0];
                let w = (rad * rad - dx * dx).max(0.0).sqrt();
                // The map holds only each ray's outer radius, so a hole the tool cut along
                // its own axis reads as solid. Above the tip, everything within the cutting
                // radius was cut by the flutes on the way down: the shank is checked only
                // outside it.
                let wi = if which == Contact::Shank {
                    (body.cut_radius.powi(2) - dx * dx).max(0.0).sqrt()
                } else {
                    0.0
                };
                let bands = if wi > 0.0 {
                    [(tip[1] - w, tip[1] - wi), (tip[1] + wi, tip[1] + w)]
                } else {
                    [(tip[1] - w, tip[1] + w), (1.0, 0.0)]
                };
                for jj in j_lo..=j_hi.min(j_lo + na - 1) {
                    let j = jj.rem_euclid(na) as usize;
                    let th = g.phi(j) + a;
                    let rho = stock.r[i * g.na + j] as f64;
                    for &(ylo, yhi) in &bands {
                        if let Some(z) = ray_top(rho, th, ylo, yhi) {
                            take(z);
                        }
                    }
                }
            }
        }
        // uncut bar beyond the map, sampled at the map's X spacing
        let (r0, bx0, bx1) = bar;
        let (map_lo, map_hi) = (g.x0, g.x0 + g.dx * g.nx as f64);
        let mut x = (tip[0] - rad).max(bx0);
        while x <= (tip[0] + rad).min(bx1) {
            if x < map_lo || x > map_hi {
                let dx = x - tip[0];
                let w = (rad * rad - dx * dx).max(0.0).sqrt();
                // the disc of radius r0 inside |y - ty| <= w: highest where |y| is least
                let y = if (tip[1] - w..=tip[1] + w).contains(&0.0) {
                    0.0
                } else {
                    (tip[1] - w).abs().min((tip[1] + w).abs())
                };
                if y < r0 {
                    take((r0 * r0 - y * y).sqrt());
                }
            }
            x += g.dx;
        }
        if deepest > CONTACT_TOL && best.is_none_or(|(_, d)| deepest > d) {
            best = Some((which, deepest));
        }
    }
    best
}

/// Highest Z of the material along a cell's ray (angle `th` in the machine Y/Z plane, from
/// the axis out to `rho`) with machine Y in `ylo..=yhi`.
fn ray_top(rho: f64, th: f64, ylo: f64, yhi: f64) -> Option<f64> {
    let (sn, c) = th.dsin_cos();
    if rho <= 0.0 || sn <= 0.0 || yhi - ylo < 1e-9 {
        return None;
    }
    let (mut s0, mut s1) = (0.0f64, rho);
    if c.abs() < 1e-12 {
        if ylo > 0.0 || yhi < 0.0 {
            return None;
        }
    } else {
        let (u, v) = (ylo / c, yhi / c);
        s0 = s0.max(u.min(v));
        s1 = s1.min(u.max(v));
        if s0 > s1 {
            return None;
        }
    }
    Some(sn * s1)
}

/// Deepest contact of the tool body with tip at work `tip` against a 3-axis heightmap.
pub fn contact_block(
    hm: &Heightmap3,
    top: f64,
    tip: [f64; 3],
    body: &ToolBody,
) -> Option<(Contact, f64)> {
    let mut best: Option<(Contact, f64)> = None;
    for (which, lo, hi, rad) in body.zones() {
        if rad <= 0.0 || hi <= lo {
            continue;
        }
        let z_lo = tip[2] + lo;
        if z_lo >= top {
            continue;
        }
        let z_hi = tip[2] + hi;
        let c = hm.cell;
        let i0 = (((tip[0] - rad - hm.x0) / c - 0.5).ceil()).max(0.0) as usize;
        let i1 = ((tip[0] + rad - hm.x0) / c - 0.5).floor();
        let j0 = (((tip[1] - rad - hm.y0) / c - 0.5).ceil()).max(0.0) as usize;
        let j1 = ((tip[1] + rad - hm.y0) / c - 0.5).floor();
        if i1 < 0.0 || j1 < 0.0 {
            continue;
        }
        let mut deepest = 0.0f64;
        for j in j0..=(j1 as usize).min(hm.ny - 1) {
            for i in i0..=(i1 as usize).min(hm.nx - 1) {
                let (x, y) = hm.centre(i, j);
                if (x - tip[0]).powi(2) + (y - tip[1]).powi(2) > rad * rad {
                    continue;
                }
                let z = hm.z[j * hm.nx + i];
                if z > z_lo {
                    let cap = if which == Contact::Shank {
                        tip[2] + body.stickout
                    } else {
                        z_hi
                    };
                    deepest = deepest.max(z.min(cap) - z_lo);
                }
            }
        }
        if deepest > CONTACT_TOL && best.is_none_or(|(_, d)| deepest > d) {
            best = Some((which, deepest));
        }
    }
    best
}

/// How far beyond the stock's X ends the vise's jaws reach (mm; as drawn).
pub const JAW_X: f64 = 10.0;

/// Where a vise's jaws stand: their X span and the Y of their inner faces, from the block
/// `sb` and the fixture's sizes (None: 10 mm past the block's ends, against its Y faces).
pub fn jaw_span(
    sb: &crate::job::StockBox,
    fx: Option<&crate::job::Fixture>,
) -> ([f64; 2], [f64; 2]) {
    let cx = 0.5 * (sb.min[0] + sb.max[0]);
    let cy = 0.5 * (sb.min[1] + sb.max[1]);
    let x = match fx.and_then(|f| f.jaw_width) {
        Some(w) => [cx - w / 2.0, cx + w / 2.0],
        None => [sb.min[0] - JAW_X, sb.max[0] + JAW_X],
    };
    let y = match fx.and_then(|f| f.opening) {
        Some(o) => [cy - o / 2.0, cy + o / 2.0],
        None => [sb.min[1], sb.max[1]],
    };
    (x, y)
}

/// Deepest contact of the shank or holder with the vise's jaws (beside the stock's Y faces
/// `sb`, up to `jaw_top`), tip at work `tip`.
pub fn contact_jaws(
    sb: &crate::job::StockBox,
    jaw_top: f64,
    tip: [f64; 3],
    body: &ToolBody,
) -> Option<(Contact, f64)> {
    contact_jaws_at(jaw_span(sb, None), jaw_top, tip, body)
}

/// [`contact_jaws`] with the jaws where `span` (see [`jaw_span`]) puts them.
pub fn contact_jaws_at(
    span: ([f64; 2], [f64; 2]),
    jaw_top: f64,
    tip: [f64; 3],
    body: &ToolBody,
) -> Option<(Contact, f64)> {
    let (jx, jy) = span;
    let mut best: Option<(Contact, f64)> = None;
    for (which, lo, hi, rad) in body.zones() {
        if rad <= 0.0 || hi <= lo {
            continue;
        }
        let z_lo = tip[2] + lo;
        if z_lo >= jaw_top {
            continue;
        }
        let in_x = tip[0] + rad >= jx[0] && tip[0] - rad <= jx[1];
        let past_y = tip[1] - rad < jy[0] - 1e-9 || tip[1] + rad > jy[1] + 1e-9;
        if !(in_x && past_y) {
            continue;
        }
        let d = (jaw_top - z_lo).min(hi - lo);
        let which = if which == Contact::Holder {
            Contact::HolderOnJaws
        } else {
            Contact::ShankOnJaws
        };
        if d > CONTACT_TOL && best.is_none_or(|(_, b)| d > b) {
            best = Some((which, d));
        }
    }
    best
}

/// Deepest contact of any of the tool (its flutes too) with the 4th axis's chuck or
/// tailstock (bodies round the X axis, the same at every A), tip at machine `tip`; the bar
/// `length` long (its back at -length).
pub fn contact_holders(
    fx: &crate::job::Fixture,
    length: f64,
    tip: [f64; 3],
    body: &ToolBody,
) -> Option<(Contact, f64)> {
    let mut best: Option<(Contact, f64)> = None;
    let mut zones = vec![(0.0, body.flute_length, body.cut_radius)];
    zones.extend(body.zones().iter().map(|&(_, lo, hi, r)| (lo, hi, r)));
    let tan30 = 30f64.to_radians().tan();
    // (a zone: the tool's axis at (x, y), from z_lo up; nearest the X axis at its lowest)
    for (lo, hi, rad) in zones {
        if rad <= 0.0 || hi <= lo {
            continue;
        }
        let z_lo = tip[2] + lo;
        let near = z_lo.max(0.0).hypot((tip[1].abs() - rad).max(0.0));
        let (x0, x1) = (tip[0] - rad, tip[0] + rad);
        let mut hit = |c: Contact, r: f64| {
            if near < r {
                let d = (r - near).min(hi - lo);
                if d > CONTACT_TOL && best.is_none_or(|(_, w)| d > w) {
                    best = Some((c, d));
                }
            }
        };
        if let Some((a, b, r)) = fx.chuck(length) {
            if x1 >= a && x0 <= b {
                hit(Contact::OnChuck, r);
            }
        }
        if let Some((point, _, quill)) = fx.tailstock() {
            // its centre a cone 60° across from its point, then the quill
            if x1 >= point {
                hit(Contact::OnTailstock, ((x1 - point) * tan30).min(quill));
            }
        }
    }
    best
}

/// Tool tip positions evaluated along a segment (machine [x, y, z], A), at most `step` apart.
/// Rotary segments ([x, r, a]) put the tip at (x, 0, r).
fn samples(seg: &Segment, step: f64) -> Vec<([f64; 3], f64)> {
    let to = |p: [f64; 3]| match seg.index_a {
        Some(a) => (p, a),
        None => ([p[0], 0.0, p[1]], p[2]),
    };
    let (q, aq) = to(seg.to);
    let Some(from) = seg.from else {
        return vec![(q, aq)];
    };
    let (p, ap) = to(from);
    // (a pose that turns: from the A it started at)
    let ap = seg.a_from.unwrap_or(ap);
    let arc = 0.5 * (p[2] + q[2]) * (aq - ap).to_radians().abs();
    let len = ((q[0] - p[0]).powi(2) + (q[1] - p[1]).powi(2) + (q[2] - p[2]).powi(2))
        .sqrt()
        .max(arc);
    let n = ((len / step).ceil() as usize).max(1);
    (0..=n)
        .map(|k| {
            let t = k as f64 / n as f64;
            (
                [0, 1, 2].map(|i| p[i] + (q[i] - p[i]) * t),
                ap + (aq - ap) * t,
            )
        })
        .collect()
}

/// Whether any move of `segs` brings a tool body low enough to reach stock that tops out at
/// `top` (the bar radius, or the block top): if none does, there is nothing to simulate.
pub fn can_touch(segs: &[Segment], body_for: &dyn Fn(u32) -> Option<ToolBody>, top: f64) -> bool {
    segs.iter().any(|s| {
        s.tool
            .and_then(body_for)
            .is_some_and(|b| lowest_tip(s) + b.lowest() < top)
    })
}

/// The lowest tip Z along a segment (machine), for skipping moves that cannot touch.
fn lowest_tip(seg: &Segment) -> f64 {
    let z = |p: [f64; 3]| if seg.index_a.is_some() { p[2] } else { p[1] };
    seg.from.map_or(z(seg.to), |f| z(f).min(z(seg.to)))
}

/// The deepest contact along a move, checked at points about `step` (at least
/// [`CHECK_STEP`]) apart along the path: `since` carries the distance travelled since the
/// last point checked from one move to the next (`f64::INFINITY`: check the next point), so
/// a run of tiny moves (a fine helix) is checked every `step` of travel, not at each move.
fn worst(
    seg: &Segment,
    step: f64,
    tool: u32,
    contact: &dyn Fn([f64; 3], f64) -> Option<(Contact, f64)>,
    since: &mut f64,
) -> Option<Collision> {
    let step = step.max(CHECK_STEP);
    let pts = samples(seg, step);
    // a move longer than `step` is checked at each of its points (its first one too unless
    // the last check was just before it)
    let long = pts.len() > 2;
    let mut out: Option<Collision> = None;
    let mut prev: Option<([f64; 3], f64)> = None;
    for (i, (tip, a)) in pts.into_iter().enumerate() {
        if let Some((p, pa)) = prev {
            let arc = 0.5 * (p[2] + tip[2]).abs() * (a - pa).to_radians().abs();
            let d = ((tip[0] - p[0]).powi(2) + (tip[1] - p[1]).powi(2) + (tip[2] - p[2]).powi(2))
                .sqrt();
            *since += d.max(arc);
        }
        prev = Some((tip, a));
        // (the samples are at most `step` apart: a point a whisker short of it counts)
        if *since < step * 0.999 && !(long && i > 0) {
            continue;
        }
        *since = 0.0;
        if let Some((which, depth)) = contact(tip, a) {
            if out.as_ref().is_none_or(|c| depth > c.depth) {
                out = Some(Collision {
                    move_index: seg.move_index,
                    line: None,
                    tool,
                    contact: which,
                    depth,
                    tip,
                    a,
                    rapid: seg.rapid,
                    op: seg.op.checked_sub(1).map(u32::from),
                });
            }
        }
    }
    out
}

/// Moves cut together at most, between tellings of the work done (a whole program was one).
const WORK_RUN: usize = 1024;

/// [`sim::simulate`] that also checks the tool bodies: moves whose tip stays high enough that
/// nothing above the flutes can reach the stock (`bar.0`, the starting radius, bounds it) are
/// cut in bulk; the others are checked against the stock before they cut it. With
/// `check_only`, cutting stops after the last move that can touch (the stock is then not the
/// program's result: use it for the last program only).
#[allow(clippy::too_many_arguments)]
pub fn simulate_rotary(
    stock: &mut RadialMap,
    tp: &Toolpath,
    cutter_for: &dyn Fn(u32) -> Option<Cutter>,
    body_for: &dyn Fn(u32) -> Option<ToolBody>,
    step: f64,
    bar: (f64, f64, f64),
    check_only: bool,
    fixture: Option<&crate::job::Fixture>,
) -> (SimStats, CollisionReport) {
    simulate_rotary_flutes(
        stock, tp, cutter_for, body_for, step, bar, check_only, fixture, false,
    )
}

/// [`simulate_rotary`]; with `flutes`, also what each move takes above its tool's flutes
/// ([`Contact::AboveFlutes`]).
#[allow(clippy::too_many_arguments)]
pub(crate) fn simulate_rotary_flutes(
    stock: &mut RadialMap,
    tp: &Toolpath,
    cutter_for: &dyn Fn(u32) -> Option<Cutter>,
    body_for: &dyn Fn(u32) -> Option<ToolBody>,
    step: f64,
    bar: (f64, f64, f64),
    check_only: bool,
    fixture: Option<&crate::job::Fixture>,
    flutes: bool,
) -> (SimStats, CollisionReport) {
    // (the chuck and the tailstock reach as far out as they are)
    let reach_fx = fixture.map_or(0.0, |f| {
        f.chuck(-bar.1)
            .map_or(0.0, |c| c.2)
            .max(f.tailstock().map_or(0.0, |t| t.2))
    });
    // (rotary parallel's tool offset in Y: its holder and shank where the machine has them,
    // upright beside the axis, not along the radius as the planned moves say)
    let offset;
    let tp = if tp
        .moves
        .iter()
        .any(|m| matches!(m, crate::toolpath::Move::YOffset { .. }))
    {
        offset = Toolpath {
            moves: crate::post::offset_poses(&tp.moves, tp.ramp_angle),
            ..tp.clone()
        };
        &offset
    } else {
        tp
    };
    let segs = sim::segments(std::slice::from_ref(tp));
    let cutters: Vec<Option<Cutter>> = segs.iter().map(|s| s.tool.and_then(cutter_for)).collect();
    let mut st = SimStats::default();
    let mut rep = CollisionReport {
        program: tp.name.clone(),
        ..Default::default()
    };
    let risky = |s: &Segment| -> Option<(u32, ToolBody)> {
        let t = s.tool?;
        let b = body_for(t)?;
        (lowest_tip(s) + b.lowest() < bar.0 || lowest_tip(s) < reach_fx).then_some((t, b))
    };
    let threads = sim::sim_threads(stock.grid.nx);
    // nothing after the last move that can touch matters
    let end = if check_only {
        segs.iter()
            .rposition(|s| risky(s).is_some())
            .map_or(0, |e| e + 1)
    } else {
        segs.len()
    };
    let mut k = 0;
    let mut since = f64::INFINITY;
    let mut above = AboveFlutes::default();
    while k < end {
        // the count full in the last program: its stock is not needed
        if check_only && rep.full() {
            break;
        }
        // a run of moves that cannot touch (or the rest, once the count is full): cut together
        let mut e = k;
        // (in runs of at most WORK_RUN: the work done told as it goes)
        while e < end && e - k < WORK_RUN && (rep.full() || risky(&segs[e]).is_none()) {
            e += 1;
        }
        if e > k {
            for (seg, eff) in segs[k..e].iter().zip(sim::apply_banded(
                stock,
                &segs[k..e],
                &cutters[k..e],
                step,
                threads,
            )) {
                tally(&mut st, seg, &eff);
            }
            crate::work(e - k);
            k = e;
            since = f64::INFINITY;
            above.reset();
            continue;
        }
        let seg = &segs[k];
        let mut cut = None;
        if let Some((t, b)) = risky(seg) {
            let contact = |tip: [f64; 3], a: f64| {
                let st = contact_radial(stock, bar, tip, a, &b);
                let fx = fixture.and_then(|f| contact_holders(f, -bar.1, tip, &b));
                match (st, fx) {
                    (Some(x), Some(y)) => Some(if y.1 > x.1 { y } else { x }),
                    (x, y) => x.or(y),
                }
            };
            if let Some(c) = worst(seg, step, t, &contact, &mut since) {
                rep.add(c);
                if rep.full() {
                    rep.more = segs[k + 1..].iter().any(|s| risky(s).is_some());
                }
            }
            // (what it takes above the flutes: cut a step at a time, a plunge's own way down
            // cut by the flutes before the rest of the tool comes there)
            let reaches = lowest_tip(seg) + b.lowest() < bar.0;
            match (&cutters[k], seg.from) {
                (Some(c), Some(_)) if flutes && reaches && !seg.rapid => {
                    for sub in sub_segments(seg, CHECK_STEP) {
                        let (eff, hit) = above.cut(stock, &sub, c, step, t, &b);
                        tally(&mut st, seg, &eff);
                        // (one collision a move)
                        if let Some(c) = hit.filter(|h| {
                            !rep.full()
                                && rep.all.last().is_none_or(|l| l.move_index != h.move_index)
                        }) {
                            rep.add(c);
                        }
                    }
                    cut = Some(());
                }
                _ => above.reset(),
            }
        }
        if cut.is_none() {
            let eff = sim::apply_segment(stock, seg, cutters[k].as_ref(), step);
            tally(&mut st, seg, &eff);
        }
        crate::work(1);
        k += 1;
    }
    (st, rep)
}

/// [`sim3::simulate3`] that also checks the tool bodies (see [`simulate_rotary`]); `top` is
/// the block's starting top.
#[allow(clippy::too_many_arguments)]
pub fn simulate_block(
    hm: &mut Heightmap3,
    tp: &Toolpath,
    cutter_for: &dyn Fn(u32) -> Option<Cutter>,
    body_for: &dyn Fn(u32) -> Option<ToolBody>,
    step: f64,
    top: f64,
    jaws: Option<(crate::job::StockBox, f64)>,
    fixture: Option<&crate::job::Fixture>,
) -> (SimStats, CollisionReport) {
    let mut st = SimStats::default();
    let mut rep = CollisionReport {
        program: tp.name.clone(),
        ..Default::default()
    };
    let mut since = f64::INFINITY;
    for seg in sim3::segments3(std::slice::from_ref(tp)) {
        // (the jaws' top may be above the stock's when it is gripped whole)
        let reach = jaws.map_or(top, |(_, jt)| top.max(jt));
        let body = seg
            .tool
            .and_then(|t| body_for(t).map(|b| (t, b)))
            .filter(|(_, b)| lowest_tip(&seg) + b.lowest() < reach);
        match body {
            Some((t, b)) if !rep.full() => {
                let contact = |tip: [f64; 3], _a: f64| {
                    let stock = contact_block(hm, top, tip, &b);
                    let jaw = jaws
                        .and_then(|(sb, jt)| contact_jaws_at(jaw_span(&sb, fixture), jt, tip, &b));
                    match (stock, jaw) {
                        (Some(s), Some(j)) => Some(if j.1 > s.1 { j } else { s }),
                        (s, j) => s.or(j),
                    }
                };
                if let Some(c) = worst(&seg, step, t, &contact, &mut since) {
                    rep.add(c);
                }
            }
            // (counted to the cap: more of them could collide)
            Some(_) => rep.more = true,
            None => since = f64::INFINITY,
        }
        let c = seg.tool.and_then(cutter_for);
        let eff = sim3::apply_segment3(hm, &seg, c.as_ref(), step);
        tally(&mut st, &seg, &eff);
    }
    (st, rep)
}

/// A move cut into moves at most `step` mm (of the tip's travel, or of arc) long.
fn sub_segments(seg: &Segment, step: f64) -> Vec<Segment> {
    let Some(from) = seg.from else {
        return vec![*seg];
    };
    let n = samples(seg, step).len().saturating_sub(1).max(1);
    let a1 = seg.index_a;
    let a0 = seg.a_from.or(a1);
    (0..n)
        .map(|k| {
            let f = [k as f64 / n as f64, (k + 1) as f64 / n as f64];
            let at = |t: f64| [0, 1, 2].map(|i| from[i] + (seg.to[i] - from[i]) * t);
            let turn = |t: f64| Some(a0? + (a1? - a0?) * t);
            Segment {
                from: Some(at(f[0])),
                to: at(f[1]),
                a_from: seg.a_from.and(turn(f[0])),
                index_a: turn(f[1]),
                ..*seg
            }
        })
        .collect()
}

/// Stock taken above the flutes is said over stretches of this much travel (mm): what a move
/// of a tenth of a mm takes says more of the stock's cells than of the cut.
pub(crate) const FLUTE_WINDOW: f64 = 1.0;
/// A cut above the flutes is one that takes more than this for each mm of travel (mm2): a
/// tenth of a mm off a wall half a mm above them.
pub(crate) const FLUTE_AREA: f64 = 0.05;

/// What the moves of late have taken above their tool's flutes.
#[derive(Default)]
struct AboveFlutes {
    volume: f64,
    travel: f64,
    worst: Option<(f64, [f64; 3], f64)>,
}

impl AboveFlutes {
    fn reset(&mut self) {
        *self = AboveFlutes::default();
    }

    /// Cuts `seg` (short: [`sub_segments`]) and says a cut above the flutes once the stretch
    /// is long enough to tell.
    fn cut(
        &mut self,
        stock: &mut RadialMap,
        seg: &Segment,
        cutter: &Cutter,
        step: f64,
        tool: u32,
        body: &ToolBody,
    ) -> (sim::SegmentEffect, Option<Collision>) {
        let pts = samples(seg, f64::INFINITY);
        let (from, to) = (pts[0], pts[pts.len() - 1]);
        let g = stock.grid;
        // (over a neck narrower than the cut there is room beside it)
        let rad = body.neck_radius.min(body.cut_radius);
        let (lo, hi) = (from.0[0].min(to.0[0]) - rad, from.0[0].max(to.0[0]) + rad);
        let cell = |x: f64| ((x - g.x0) / g.dx).clamp(0.0, g.nx as f64) as usize;
        let i0 = cell(lo - g.dx);
        let i1 = cell(hi + 2.0 * g.dx).max(i0);
        let before: Vec<f32> = stock.r[i0 * g.na..i1 * g.na].to_vec();
        let eff = sim::apply_segment(stock, seg, Some(cutter), step);
        let (tip, a) = to;
        let z_lo = tip[2] + body.flute_length;
        if eff.cells_cut > 0 {
            let mut top = f64::NEG_INFINITY;
            for i in i0..i1 {
                let dx = g.x(i) - tip[0];
                let w = (rad * rad - dx * dx).max(0.0).sqrt();
                for j in 0..g.na {
                    let was = before[(i - i0) * g.na + j] as f64;
                    let now = stock.r[i * g.na + j] as f64;
                    if now >= was {
                        continue;
                    }
                    let th = g.phi(j) + a.to_radians();
                    let Some(z) = ray_top(was, th, tip[1] - w, tip[1] + w) else {
                        continue;
                    };
                    let base = z_lo.max(now * th.dsin_cos().0);
                    if z > base + CONTACT_TOL {
                        self.volume += (z - base) * g.dx * was * (TAU / g.na as f64);
                        top = top.max(z);
                    }
                }
            }
            let depth = top - z_lo;
            if depth > 0.0 && self.worst.is_none_or(|w| depth > w.0) {
                self.worst = Some((depth, tip, a));
            }
        }
        let arc = 0.5 * (from.0[2] + to.0[2]).abs() * (to.1 - from.1).to_radians().abs();
        let d = (0..3)
            .map(|i| (to.0[i] - from.0[i]).powi(2))
            .sum::<f64>()
            .sqrt();
        self.travel += d.max(arc);
        let mut hit = None;
        if self.travel >= FLUTE_WINDOW {
            if self.volume > FLUTE_AREA * self.travel {
                // (the stretch's last move, with the tip where it was worst)
                hit = self.worst.map(|(depth, tip, a)| Collision {
                    move_index: seg.move_index,
                    line: None,
                    tool,
                    contact: Contact::AboveFlutes,
                    depth,
                    tip,
                    a,
                    rapid: false,
                    op: seg.op.checked_sub(1).map(u32::from),
                });
            }
            self.reset();
        }
        (eff, hit)
    }
}

/// By operation, what the tools would need to clear the collisions counted: the flutes to
/// above what the shank or the cut meets, the stickout to above what the holder does.
pub fn needs(
    rep: &CollisionReport,
    tp: &Toolpath,
    body_for: &dyn Fn(u32) -> Option<ToolBody>,
) -> Vec<Need> {
    let kind = |op: Option<u32>| {
        tp.moves
            .iter()
            .find_map(|m| match m {
                crate::toolpath::Move::Operation { id, kind, .. } if Some(*id) == op => {
                    Some(kind.clone())
                }
                _ => None,
            })
            .unwrap_or_default()
    };
    let up = |v: f64| (v * 10.0 - 1e-6).ceil() / 10.0;
    let mut by: std::collections::BTreeMap<(Option<u32>, u32), Need> = Default::default();
    for c in &rep.all {
        let Some(b) = body_for(c.tool) else { continue };
        let n = by.entry((c.op, c.tool)).or_insert_with(|| Need {
            op: c.op,
            kind: kind(c.op),
            tool: c.tool,
            count: 0,
            flute_length: None,
            stickout: None,
        });
        n.count += 1;
        let more = |old: Option<f64>, v: f64| Some(old.map_or(v, |o| o.max(v)));
        match c.contact {
            Contact::Shank | Contact::AboveFlutes | Contact::ShankOnJaws => {
                n.flute_length = more(n.flute_length, up(b.neck_length + c.depth));
            }
            Contact::Holder | Contact::HolderOnJaws => {
                n.stickout = more(n.stickout, up(b.stickout + c.depth));
            }
            Contact::OnChuck | Contact::OnTailstock => {}
        }
    }
    by.into_values().collect()
}

fn tally(st: &mut SimStats, seg: &Segment, e: &sim::SegmentEffect) {
    st.samples += e.samples;
    st.cells_cut += e.cells_cut;
    if e.rapid_hit {
        st.rapid_hits.push(seg.move_index);
    }
}

/// Fill in each collision's G-code line from the post's per-move line map.
pub fn attach_lines(rep: &mut CollisionReport, lines: &[usize]) {
    for c in &mut rep.collisions {
        c.line = lines.get(c.move_index).copied();
    }
}
