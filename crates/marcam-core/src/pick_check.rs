//! The picked-faces check: does an operation with picked faces stay on them? (Mar, 2026-12-17:
//! "An operation should never overmachine into a region thats not picked.")
//!
//! Each feed move of an operation that has `faces` is stepped along (`step` mm of the tip's
//! travel on the part, the rotary axis turning with it as the machine turns it), and at each
//! pose the true tool (its flat, ball, bull, cone or tapered ball, the flutes' length up) is
//! measured against points sampled over the part's surface ([`SPACING`] apart): the picked
//! faces' and the rest's. A pose **touches** a face where the tool is within the operation's
//! stock to leave plus [`TOUCH_PICKED`] (picked) or [`TOUCH_OTHER`] (the rest) of it.
//!
//! A pose is **off the picks** when it touches a face that is not picked and none that is: the
//! tool is cutting where nothing was picked (rolled over a picked edge and down the side beyond
//! it, run on across the floor past a picked wall, carried across between picked patches).
//! Touching both at once is a corner the picks run into (a ball finishing a picked blade down to
//! its root rests on the hub there too), not an overrun. Points of the faces beside the picks
//! within [`EDGE`] of a picked face are their shared edge: neither. For each operation: the
//! poses on the part, the poses off the picks, how far from the picks the furthest such contact
//! is (`reach`, mm: 0 where it touches only their edge, more the further it runs on), and the
//! deepest the tool goes into a face that is not picked under its stock to leave (`gouge`).
//!
//! Known limits (a checker, not a proof):
//!
//! - On a convex edge, a run-off shorter than about sqrt(2 r 0.05) mm (r: the tool's radius)
//!   still touches the picked face within [`TOUCH_PICKED`], so it counts as "both", not off.
//! - The planners' side check ([`crate::strategy::rotary_flowline`]'s `SideClear`) looks at the
//!   nearest unpicked point only; a nearer harmless point can hide a further one against the side.
//! - A gouge is measured at each unpicked sample as how far the point standing the stock to
//!   leave out from its face (along the face's outward normal, the mesh's winding) is inside the
//!   tool: `leave - distance` for a tool square to the face, and 0 for a tool beside it. The
//!   stock to leave there is `leave_z` on floors and tops (|normal z| >= 0.7), `leave_xy` on
//!   walls (<= 0.3), the larger between; for a rotary operation `leave_radial` where the face
//!   faces out from the axis (>= 0.7), `leave_axial` across it (|normal x| >= 0.7), the larger
//!   between; an operation with other leave fields only: the largest. Samples within
//!   [`GOUGE_EDGE`] (0.10 mm, fixed) of the picked faces are never counted: resting on a picked
//!   rim, the tool reaches them by its stock to leave, which is no cut. The deepest sample in
//!   the pose's box is the one kept, not the nearest.
//! - The planners' `SideClear` models only the tip ball (a tapered ball's, not its cone flank).
//! - A rotary move's steps are estimated from three samples of its tip's travel: a move that
//!   turns near or over 360 degrees can be stepped coarser than `step`. The tool's Y offset is
//!   ignored for the shank (the check models the tool along its own axis only).
//!
//! A test and audit tool ([`pick_check`]); the planners do not call it.

use crate::dropcutter::Cutter;
use crate::job::{Job, Operation};
use crate::left3d::Near;
use crate::mesh::Mesh;
use crate::toolpath::Toolpath;
use std::collections::HashMap;

/// The surface points this far apart at most (mm).
pub const SPACING: f64 = 0.12;
/// The tool touches a picked face within this much over the stock to leave (mm): the planners'
/// own tolerances, a chord's sag between their points.
pub const TOUCH_PICKED: f64 = 0.05;
/// The tool touches a face that is not picked within this much over the stock to leave (mm).
pub const TOUCH_OTHER: f64 = 0.01;
/// A point of a face beside the picks this near a picked face is their shared edge (mm).
pub const EDGE: f64 = 0.05;
/// Unpicked samples this near the picked faces are their rim: no gouge is counted on them
/// (mm): a tool resting on a picked face reaches them by its stock to leave.
pub const GOUGE_EDGE: f64 = EDGE + TOUCH_PICKED;
/// A gouge is counted this far under the stock to leave (mm).
pub const GOUGE: f64 = 0.01;

/// One operation's result (see the module's notes).
#[derive(Debug, Clone, PartialEq)]
pub struct PickCheck {
    /// The operation's id (its place in the job's operations, all programs in turn).
    pub op: u32,
    pub kind: String,
    /// Poses checked (feed moves only).
    pub poses: usize,
    /// Poses touching the part (a picked face or another).
    pub on_part: usize,
    /// Poses touching a face that is not picked and none that is.
    pub off: usize,
    /// The furthest from the picked faces an off-the-picks contact is (mm).
    pub reach: f64,
    /// The deepest the tool goes into a face that is not picked, under the stock to leave
    /// (mm; 0: nowhere).
    pub gouge: f64,
    /// Where the furthest (or, with no reach, the deepest) one is: the contact point on the
    /// part (part frame), and the move (program, index in it).
    pub at: Option<[f64; 3]>,
    pub at_move: Option<(u16, usize)>,
}

impl PickCheck {
    /// The share of the poses on the part that are off the picks (%).
    pub fn off_percent(&self) -> f64 {
        100.0 * self.off as f64 / self.on_part.max(1) as f64
    }
}

/// The faces an operation picked (its `faces` field), and its least and most stock to leave.
pub fn picks_of(op: &Operation) -> Option<(Vec<String>, f64, f64)> {
    let v = serde_json::to_value(op).ok()?;
    let m = v.as_object()?;
    let faces: Vec<String> = m
        .get("faces")?
        .as_array()?
        .iter()
        .filter_map(|f| f.as_str().map(str::to_owned))
        .collect();
    if faces.is_empty() {
        return None;
    }
    let leaves: Vec<f64> = m
        .iter()
        .filter(|(k, _)| k.contains("leave") && !k.contains("leave_on"))
        .filter_map(|(_, v)| v.as_f64())
        .collect();
    let lo = leaves.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = leaves.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    Some((
        faces,
        if lo.is_finite() { lo } else { 0.0 },
        if hi.is_finite() { hi } else { 0.0 },
    ))
}

/// An operation's stock to leave by direction (see the module's notes).
#[derive(Debug, Clone, Default)]
struct Leaves {
    z: Option<f64>,
    xy: Option<f64>,
    radial: Option<f64>,
    axial: Option<f64>,
    /// the largest of all its leave fields
    any: f64,
}

impl Leaves {
    fn of(op: &Operation) -> Leaves {
        let mut l = Leaves::default();
        let Some(m) = serde_json::to_value(op)
            .ok()
            .and_then(|v| v.as_object().cloned())
        else {
            return l;
        };
        for (k, v) in &m {
            if !k.contains("leave") || k.contains("leave_on") {
                continue;
            }
            let Some(x) = v.as_f64() else { continue };
            l.any = l.any.max(x);
            match k.as_str() {
                "leave_z" => l.z = Some(x),
                "leave_xy" => l.xy = Some(x),
                "leave_radial" => l.radial = Some(x),
                "leave_axial" => l.axial = Some(x),
                _ => {}
            }
        }
        l
    }

    /// The stock left on a face at `q` (part frame) with the unit outward normal `n`. `axis`: the
    /// tool's axis in the part frame, where it is one for the whole operation (an indexed 3+1
    /// operation at A other than 0: its floors face along it, not along the part's Z); None: Z.
    fn at(&self, q: [f64; 3], n: [f64; 3], axis: Option<[f64; 3]>) -> f64 {
        if n == [0.0; 3] {
            return self.any;
        }
        let (a, b, up) = if self.z.is_some() || self.xy.is_some() {
            // (3-axis: floors and tops by leave_z, walls by leave_xy)
            let up = axis.map_or(n[2].abs(), |t| {
                (n[0] * t[0] + n[1] * t[1] + n[2] * t[2]).abs()
            });
            (self.z.unwrap_or(0.0), self.xy.unwrap_or(0.0), up)
        } else if self.radial.is_some() || self.axial.is_some() {
            // (rotary: faces facing out from the axis by leave_radial, across it by leave_axial)
            let r = q[1].hypot(q[2]).max(1e-9);
            let radial = ((n[1] * q[1] + n[2] * q[2]) / r).abs();
            let axial = n[0].abs();
            let (ra, ax) = (self.radial.unwrap_or(0.0), self.axial.unwrap_or(0.0));
            return if radial >= 0.7 {
                ra
            } else if axial >= 0.7 {
                ax
            } else {
                ra.max(ax)
            };
        } else {
            return self.any;
        };
        if up >= 0.7 {
            a
        } else if up <= 0.3 {
            b
        } else {
            a.max(b)
        }
    }
}

/// The tool's shape about its axis: the signed distance (mm, negative inside) from a point
/// `h` above the tip along the axis, `rho` from the axis.
#[derive(Debug, Clone)]
enum Profile {
    /// A flat (`c` 0), a ball (`c` = `r`) or a bull nose: a box `r` in radius rounded by `c`.
    Round { r: f64, c: f64, len: f64 },
    /// A cone or a tapered ball: the ball's disc (`rt` in radius over the tip) and the convex
    /// outline above it (half of it: right of the axis, from the tangent point up).
    Taper {
        rt: f64,
        poly: Vec<[f64; 2]>,
        len: f64,
    },
}

impl Profile {
    fn of(c: Cutter, len: f64) -> Profile {
        match c {
            Cutter::Flat { radius } => Profile::Round {
                r: radius,
                c: 0.0,
                len,
            },
            Cutter::Ball { radius } => Profile::Round {
                r: radius,
                c: radius,
                len: len.max(2.0 * radius),
            },
            Cutter::Bull { radius, corner } => Profile::Round {
                r: radius,
                c: corner.min(radius),
                len: len.max(2.0 * corner.min(radius)),
            },
            Cutter::Cone { radius, half_angle } => Profile::taper(0.0, half_angle, radius, len),
            Cutter::TaperedBall {
                tip_radius,
                half_angle,
                radius,
            } => Profile::taper(tip_radius, half_angle, radius, len),
        }
    }

    fn taper(rt: f64, a: f64, r: f64, len: f64) -> Profile {
        let (s, c) = (a.sin(), a.cos());
        let t = [rt * c, rt - rt * s];
        let ta = a.tan().max(1e-9);
        let hc = t[1] + (r - t[0]) / ta;
        let mut half = vec![t];
        if hc < len {
            half.push([r, hc]);
            half.push([r, len]);
        } else {
            half.push([t[0] + (len - t[1]) * ta, len]);
        }
        // the whole outline: up the right, down the left
        let mut poly = half.clone();
        poly.extend(half.iter().rev().map(|p| [-p[0], p[1]]));
        Profile::Taper { rt, poly, len }
    }

    fn reach(&self) -> f64 {
        match self {
            Profile::Round { r, .. } => *r,
            Profile::Taper { poly, rt, .. } => poly.iter().fold(*rt, |m, p| m.max(p[0].abs())),
        }
    }

    fn len(&self) -> f64 {
        match self {
            Profile::Round { len, .. } | Profile::Taper { len, .. } => *len,
        }
    }

    fn dist(&self, h: f64, rho: f64) -> f64 {
        match *self {
            Profile::Round { r, c, len } => {
                let hm = 0.5 * len;
                let qx = rho - (r - c);
                let qy = (h - hm).abs() - (hm - c).max(0.0);
                let o = qx.max(0.0).hypot(qy.max(0.0));
                o + qx.max(qy).min(0.0) - c
            }
            Profile::Taper { rt, ref poly, .. } => {
                let p = [rho, h];
                let d = polygon_sdf(poly, p);
                if rt > 0.0 {
                    d.min(rho.hypot(h - rt) - rt)
                } else {
                    d
                }
            }
        }
    }
}

/// Signed distance from `p` to a polygon (negative inside).
fn polygon_sdf(v: &[[f64; 2]], p: [f64; 2]) -> f64 {
    let n = v.len();
    let sub = |a: [f64; 2], b: [f64; 2]| [a[0] - b[0], a[1] - b[1]];
    let dot = |a: [f64; 2], b: [f64; 2]| a[0] * b[0] + a[1] * b[1];
    let mut d = f64::INFINITY;
    let mut inside = false;
    let mut j = n - 1;
    for i in 0..n {
        let e = sub(v[j], v[i]);
        let w = sub(p, v[i]);
        let ee = dot(e, e);
        let t = if ee > 1e-18 {
            (dot(w, e) / ee).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let b = [w[0] - e[0] * t, w[1] - e[1] * t];
        d = d.min(dot(b, b));
        if (v[i][1] > p[1]) != (v[j][1] > p[1]) {
            let x = v[i][0] + (p[1] - v[i][1]) * (v[j][0] - v[i][0]) / (v[j][1] - v[i][1]);
            if p[0] < x {
                inside = !inside;
            }
        }
        j = i;
    }
    if inside {
        -d.sqrt()
    } else {
        d.sqrt()
    }
}

/// Points over triangles, `s` apart at most.
fn sample(tris: &[[[f64; 3]; 3]], s: f64) -> Vec<[f64; 3]> {
    sample_of(tris, s).into_iter().map(|(p, _)| p).collect()
}

/// The same, each with the index of its triangle.
fn sample_of(tris: &[[[f64; 3]; 3]], s: f64) -> Vec<([f64; 3], u32)> {
    let mut out = Vec::new();
    for (ti, t) in tris.iter().enumerate() {
        let len = |a: [f64; 3], b: [f64; 3]| {
            ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
        };
        let e = len(t[0], t[1]).max(len(t[1], t[2])).max(len(t[2], t[0]));
        let n = ((e / s).ceil() as usize).clamp(1, 4000);
        for i in 0..=n {
            for j in 0..=(n - i) {
                let (u, v) = (i as f64 / n as f64, j as f64 / n as f64);
                let w = 1.0 - u - v;
                out.push((
                    [0, 1, 2].map(|k| w * t[0][k] + u * t[1][k] + v * t[2][k]),
                    ti as u32,
                ));
            }
        }
    }
    out
}

/// Points in cubes `cell` mm on a side.
struct Grid {
    cell: f64,
    pts: Vec<[f64; 3]>,
    cells: HashMap<[i32; 3], Vec<u32>>,
}

impl Grid {
    fn new(pts: Vec<[f64; 3]>, cell: f64) -> Grid {
        let mut cells: HashMap<[i32; 3], Vec<u32>> = HashMap::new();
        for (i, p) in pts.iter().enumerate() {
            cells
                .entry(p.map(|v| (v / cell).floor() as i32))
                .or_default()
                .push(i as u32);
        }
        Grid { cell, pts, cells }
    }

    /// The points in the box `lo`..`hi`, each given to `f` (which returns false to stop).
    fn each(&self, lo: [f64; 3], hi: [f64; 3], f: &mut dyn FnMut(u32, [f64; 3]) -> bool) {
        let a = lo.map(|v| (v / self.cell).floor() as i32);
        let b = hi.map(|v| (v / self.cell).floor() as i32);
        for x in a[0]..=b[0] {
            for y in a[1]..=b[1] {
                for z in a[2]..=b[2] {
                    if let Some(v) = self.cells.get(&[x, y, z]) {
                        for &i in v {
                            if !f(i, self.pts[i as usize]) {
                                return;
                            }
                        }
                    }
                }
            }
        }
    }
}

/// One pose's verdict.
struct Pose {
    on_part: bool,
    off: bool,
    /// the nearest point of the faces not picked (index), and the tool's distance from it
    other: Option<(u32, f64)>,
    /// the sample, further than [`GOUGE_EDGE`] from the picks, the tool stands deepest into
    /// with the stock to leave in front of its face, and how deep (mm)
    deep: Option<(u32, f64)>,
}

/// One operation's surfaces and tool.
struct Surfaces {
    picked: Grid,
    other: Grid,
    /// per sample of `other`: within [`GOUGE_EDGE`] of the picked faces
    rim: Vec<bool>,
    /// per sample of `other`: its face's unit outward normal (0: unknown) and the stock to
    /// leave on it
    nrm: Vec<[f64; 3]>,
    leave: Vec<f64>,
}

fn pose(
    s: &Surfaces,
    prof: &Profile,
    tip: [f64; 3],
    axis: [f64; 3],
    touch_p: f64,
    touch_o: f64,
) -> Pose {
    let reach = prof.reach() + touch_p.max(touch_o);
    let top = [0, 1, 2].map(|k| tip[k] + axis[k] * prof.len());
    let lo = [0, 1, 2].map(|k| tip[k].min(top[k]) - reach);
    let hi = [0, 1, 2].map(|k| tip[k].max(top[k]) + reach);
    let d = |p: [f64; 3]| {
        let r = [p[0] - tip[0], p[1] - tip[1], p[2] - tip[2]];
        let h = r[0] * axis[0] + r[1] * axis[1] + r[2] * axis[2];
        let q = [r[0] - h * axis[0], r[1] - h * axis[1], r[2] - h * axis[2]];
        prof.dist(h, (q[0] * q[0] + q[1] * q[1] + q[2] * q[2]).sqrt())
    };
    let mut picked = false;
    s.picked.each(lo, hi, &mut |_, p| {
        if d(p) < touch_p {
            picked = true;
        }
        !picked
    });
    let mut other: Option<(u32, f64)> = None;
    let mut deep: Option<(u32, f64)> = None;
    s.other.each(lo, hi, &mut |i, p| {
        let v = d(p);
        if other.is_none_or(|o| v < o.1) {
            other = Some((i, v));
        }
        let lv = s.leave[i as usize];
        // (the point standing `lv` out from the face, in the tool: the tool is at least `v`
        // from the face and the point `lv` further, so nothing to measure when `v` > `lv`)
        if !s.rim[i as usize] && v < lv {
            let n = s.nrm[i as usize];
            let g = -d([p[0] + n[0] * lv, p[1] + n[1] * lv, p[2] + n[2] * lv]);
            if g > 0.0 && deep.is_none_or(|o| g > o.1) {
                deep = Some((i, g));
            }
        }
        true
    });
    let touches_other = other.is_some_and(|o| o.1 < touch_o);
    Pose {
        on_part: picked || touches_other,
        off: touches_other && !picked,
        other,
        deep,
    }
}

/// Check every operation with picked faces in `tps` (planned from `job` on `mesh`), stepping
/// along its feed moves `step` mm apart (see the module's notes).
pub fn pick_check(job: &Job, tps: &[Toolpath], mesh: &Mesh, step: f64) -> Vec<PickCheck> {
    let ops: Vec<&Operation> = job.programs.iter().flat_map(|p| &p.operations).collect();
    let segs = crate::sim::segments(tps);
    let mut out = Vec::new();
    for (id, op) in ops.iter().enumerate() {
        let Some((faces, _, hi_leave)) = picks_of(op) else {
            continue;
        };
        let Ok(mask) = crate::face_mask(mesh, &faces) else {
            continue;
        };
        let (pt, ot): (Vec<_>, Vec<_>) = mesh.triangles.iter().zip(&mask).partition(|(_, &m)| m);
        let pt: Vec<[[f64; 3]; 3]> = pt.into_iter().map(|(t, _)| *t).collect();
        let ot: Vec<[[f64; 3]; 3]> = ot.into_iter().map(|(t, _)| *t).collect();
        let picked_mesh = Mesh {
            triangles: pt.clone(),
            faces: Vec::new(),
        };
        let near_picked = Near::new(&picked_mesh, 1.0, 2.0 * EDGE);
        let ppts = sample(&pt, SPACING);
        // each face's unit outward normal (the mesh's winding, or its reverse when it is inside
        // out)
        let out_sign = crate::left3d::check_mesh(mesh).out_sign();
        let tri_n: Vec<[f64; 3]> = ot
            .iter()
            .map(|t| {
                let e = |a: usize, b: usize| [0, 1, 2].map(|k| t[b][k] - t[a][k]);
                let (u, v) = (e(0, 1), e(0, 2));
                let c = [
                    u[1] * v[2] - u[2] * v[1],
                    u[2] * v[0] - u[0] * v[2],
                    u[0] * v[1] - u[1] * v[0],
                ];
                let l = (c[0] * c[0] + c[1] * c[1] + c[2] * c[2]).sqrt();
                if l < 1e-12 {
                    [0.0; 3]
                } else {
                    c.map(|x| out_sign * x / l)
                }
            })
            .collect();
        let mine: Vec<&crate::sim::Segment> = segs
            .iter()
            .filter(|s| !s.rapid && s.op as usize == id + 1)
            .collect();
        // (the tool's axis in the part frame, when the whole operation is indexed to one angle)
        let tool_axis = {
            let mut axes = mine.iter().map(|s| {
                s.index_a
                    .map(|a| crate::kinematics::to_part([0.0, 0.0, 1.0], a))
            });
            axes.next().flatten().filter(|t| {
                axes.all(|u| u.is_some_and(|u| (0..3).all(|k| (u[k] - t[k]).abs() < 1e-6)))
            })
        };
        let leaves = Leaves::of(op);
        let kept: Vec<([f64; 3], u32)> = sample_of(&ot, SPACING)
            .into_iter()
            .filter(|&(p, _)| {
                near_picked
                    .nearest_within(p, EDGE)
                    .is_none_or(|n| n.0 > EDGE)
            })
            .collect();
        let nrm: Vec<[f64; 3]> = kept.iter().map(|&(_, t)| tri_n[t as usize]).collect();
        let opts: Vec<[f64; 3]> = kept.iter().map(|&(p, _)| p).collect();
        let leave: Vec<f64> = opts
            .iter()
            .zip(&nrm)
            .map(|(&p, &n)| leaves.at(p, n, tool_axis))
            .collect();
        let near_rim = Near::new(&picked_mesh, 1.0, 2.0 * GOUGE_EDGE);
        let rim: Vec<bool> = opts
            .iter()
            .map(|&p| {
                near_rim
                    .nearest_within(p, GOUGE_EDGE)
                    .is_some_and(|n| n.0 <= GOUGE_EDGE)
            })
            .collect();
        let surf = Surfaces {
            picked: Grid::new(ppts, 1.0),
            other: Grid::new(opts, 1.0),
            rim,
            nrm,
            leave,
        };
        let far = Near::new(&picked_mesh, 2.0, 20.0);
        let touch_p = hi_leave + TOUCH_PICKED;
        let touch_o = hi_leave + TOUCH_OTHER;
        // (each move's poses, on every core)
        let per_seg = |s: &&crate::sim::Segment| -> Vec<(Pose, [f64; 3], u16, usize)> {
            let Some(t) = s.tool else { return Vec::new() };
            let Some(c) = crate::tool_cutter(job, t) else {
                return Vec::new();
            };
            let len = job
                .tool(t)
                .and_then(|d| d.flute_length)
                .unwrap_or(12.0)
                .clamp(1.0, 40.0);
            let prof = Profile::of(c, len);
            // the tip and the axis in the part frame at a fraction of the move
            let at = |f: f64| -> ([f64; 3], [f64; 3]) {
                let from = s.from.unwrap_or(s.to);
                let lerp = |k: usize| from[k] + (s.to[k] - from[k]) * f;
                match s.index_a {
                    Some(a1) => {
                        let a = s.a_from.map_or(a1, |a0| a0 + (a1 - a0) * f);
                        let m = [lerp(0), lerp(1), lerp(2)];
                        (
                            crate::kinematics::to_part(m, a),
                            crate::kinematics::to_part([0.0, 0.0, 1.0], a),
                        )
                    }
                    None => {
                        let (x, r, a) = (lerp(0), lerp(1), lerp(2));
                        (
                            crate::kinematics::to_part([x, 0.0, r], a),
                            crate::kinematics::to_part([0.0, 0.0, 1.0], a),
                        )
                    }
                }
            };
            let (p0, _) = at(0.0);
            let (pm, _) = at(0.5);
            let (p1, _) = at(1.0);
            let dl = |a: [f64; 3], b: [f64; 3]| {
                ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
            };
            let travel = dl(p0, pm) + dl(pm, p1);
            let n = if s.from.is_none() {
                0
            } else {
                ((travel / step).ceil() as usize).clamp(1, 20000)
            };
            (if n == 0 { 0..=0 } else { 1..=n })
                .map(|k| {
                    let f = if n == 0 { 1.0 } else { k as f64 / n as f64 };
                    let (tip, axis) = at(f);
                    (
                        pose(&surf, &prof, tip, axis, touch_p, touch_o),
                        tip,
                        s.program,
                        s.move_index,
                    )
                })
                .collect()
        };
        #[cfg(not(target_arch = "wasm32"))]
        let poses: Vec<_> = {
            use rayon::prelude::*;
            mine.par_iter().flat_map_iter(per_seg).collect()
        };
        #[cfg(target_arch = "wasm32")]
        let poses: Vec<_> = mine.iter().flat_map(|s| per_seg(s)).collect();
        let mut r = PickCheck {
            op: id as u32,
            kind: serde_json::to_value(op)
                .ok()
                .and_then(|v| v.get("type").and_then(|t| t.as_str()).map(str::to_owned))
                .unwrap_or_default(),
            poses: poses.len(),
            on_part: 0,
            off: 0,
            reach: 0.0,
            gouge: 0.0,
            at: None,
            at_move: None,
        };
        for (p, _tip, prog, mv) in &poses {
            r.on_part += p.on_part as usize;
            if let Some((i, g)) = p.deep {
                if g > GOUGE && g > r.gouge {
                    r.gouge = g;
                    if r.reach == 0.0 {
                        r.at = Some(surf.other.pts[i as usize]);
                        r.at_move = Some((*prog, *mv));
                    }
                }
            }
            if let (true, Some((i, _))) = (p.off, p.other) {
                let q = surf.other.pts[i as usize];
                r.off += 1;
                let reach = far.nearest(q).map_or(20.0, |n| n.0);
                if reach > r.reach {
                    r.reach = reach;
                    r.at = Some(q);
                    r.at_move = Some((*prog, *mv));
                }
            }
        }
        out.push(r);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profiles_measure_the_tool() {
        let ball = Profile::of(Cutter::Ball { radius: 2.0 }, 10.0);
        assert!((ball.dist(-1.0, 0.0) - 1.0).abs() < 1e-9);
        assert!((ball.dist(2.0, 3.0) - 1.0).abs() < 1e-9);
        assert!((ball.dist(5.0, 2.5) - 0.5).abs() < 1e-9);
        assert!(ball.dist(1.0, 0.0) < 0.0);
        let flat = Profile::of(Cutter::Flat { radius: 3.0 }, 10.0);
        assert!((flat.dist(-0.5, 1.0) - 0.5).abs() < 1e-9);
        assert!((flat.dist(5.0, 3.2) - 0.2).abs() < 1e-9);
        assert!((flat.dist(-3.0, 7.0) - 5.0).abs() < 1e-9);
        let bull = Profile::of(
            Cutter::Bull {
                radius: 3.0,
                corner: 1.0,
            },
            10.0,
        );
        // a flute shorter than the corner's two radii: the tool still ends at its tip
        let short = Profile::of(Cutter::Ball { radius: 2.0 }, 1.0);
        assert!((short.dist(-1.0, 0.0) - 1.0).abs() < 1e-9);
        assert!(short.dist(0.5, 0.0) < 0.0);
        let short_bull = Profile::of(
            Cutter::Bull {
                radius: 3.0,
                corner: 1.0,
            },
            1.0,
        );
        assert!((short_bull.dist(-0.5, 0.0) - 0.5).abs() < 1e-9);
        assert!((bull.dist(-0.5, 0.0) - 0.5).abs() < 1e-9);
        // under the corner's middle, 45 degrees out
        let k = 1.0 / 2f64.sqrt();
        assert!((bull.dist(1.0 - 2.0 * k, 2.0 + 2.0 * k) - 1.0).abs() < 1e-9);
        let tb = Profile::of(
            Cutter::TaperedBall {
                tip_radius: 0.5,
                half_angle: 5f64.to_radians(),
                radius: 2.0,
            },
            20.0,
        );
        assert!((tb.dist(-1.0, 0.0) - 1.0).abs() < 1e-9);
        assert!((tb.dist(0.5, 0.7) - 0.2).abs() < 0.01);
        assert!((tb.dist(19.0, 2.5) - 0.5).abs() < 1e-6);
        let cone = Profile::of(
            Cutter::Cone {
                radius: 3.0,
                half_angle: 45f64.to_radians(),
            },
            10.0,
        );
        assert!((cone.dist(1.0, 1.0)).abs() < 1e-9);
        assert!((cone.dist(-1.0, 0.0) - 1.0).abs() < 1e-9);
    }

    #[test]
    fn floors_face_along_the_tool_axis() {
        let l = Leaves {
            z: Some(0.5),
            xy: Some(0.1),
            any: 0.5,
            ..Default::default()
        };
        let q = [0.0; 3];
        // a face looking along part Y: a wall to a tool along Z, a floor to one indexed to
        // look along Y (A 90)
        assert_eq!(l.at(q, [0.0, 1.0, 0.0], None), 0.1);
        assert_eq!(l.at(q, [0.0, 1.0, 0.0], Some([0.0, 1.0, 0.0])), 0.5);
        assert_eq!(l.at(q, [0.0, 0.0, 1.0], Some([0.0, 1.0, 0.0])), 0.1);
        assert_eq!(l.at(q, [0.0, 0.0, 1.0], Some([0.0, 0.0, 1.0])), 0.5);
    }

    /// Surfaces for a test: picked and unpicked sample points (the latter with their normals
    /// and stock to leave); the rim flags by brute force.
    fn surfaces(
        floor: Vec<[f64; 3]>,
        wall: Vec<[f64; 3]>,
        normal: [f64; 3],
        leave: f64,
    ) -> Surfaces {
        let rim: Vec<bool> = wall
            .iter()
            .map(|w| {
                floor.iter().any(|f| {
                    (0..3).map(|c| (f[c] - w[c]).powi(2)).sum::<f64>().sqrt() <= GOUGE_EDGE
                })
            })
            .collect();
        Surfaces {
            nrm: vec![normal; wall.len()],
            leave: vec![leave; wall.len()],
            picked: Grid::new(floor, 1.0),
            other: Grid::new(wall, 1.0),
            rim,
        }
    }

    fn deepest(s: &Surfaces, tip: [f64; 3]) -> f64 {
        let flat = Profile::of(Cutter::Flat { radius: 3.0 }, 10.0);
        pose(s, &flat, tip, [0.0, 0.0, 1.0], TOUCH_PICKED, TOUCH_OTHER)
            .deep
            .map_or(0.0, |d| d.1)
    }

    /// A flat tool resting on a picked floor with an unpicked wall beside it, 0.2 mm into the
    /// tool's side, is a gouge of 0.2 mm (leave 0), 0.5 with a leave of 0.3 on the wall; a
    /// sample on the rim, as deep, does not hide it.
    #[test]
    fn a_wall_beside_a_picked_floor_is_a_gouge() {
        let mut floor = Vec::new();
        for i in -20..=20 {
            for j in -20..=20 {
                floor.push([i as f64 * 0.1, j as f64 * 0.1, 0.0]);
            }
        }
        // the rim sample first (as deep as the wall's), then the wall up from 0.5 mm
        let mut wall = vec![[2.8, 0.0, 0.0]];
        for j in -20..=20 {
            for k in 5..=40 {
                wall.push([2.8, j as f64 * 0.1, k as f64 * 0.1]);
            }
        }
        let mut s = surfaces(floor.clone(), wall.clone(), [-1.0, 0.0, 0.0], 0.0);
        s.rim[0] = true;
        assert!(!s.rim[1]);
        assert!((deepest(&s, [0.0; 3]) - 0.2).abs() < 1e-6);
        let mut s = surfaces(floor, wall, [-1.0, 0.0, 0.0], 0.3);
        s.rim[0] = true;
        assert!((deepest(&s, [0.0; 3]) - 0.5).abs() < 1e-6);
    }

    /// A flat tool on a picked wall (leave 0) below an unpicked top face that starts at the wall's
    /// rim (leave 0.25 vertically): the tool beside the top face is no gouge.
    #[test]
    fn a_top_face_beside_a_picked_wall_is_no_gouge() {
        let mut wall = Vec::new();
        for j in -20..=20 {
            for k in -50..=5 {
                wall.push([0.0, j as f64 * 0.1, k as f64 * 0.1]);
            }
        }
        let mut top = Vec::new();
        for i in 2..=30 {
            for j in -20..=20 {
                top.push([-(i as f64) * 0.1, j as f64 * 0.1, 0.5]);
            }
        }
        // the tool's side on the wall at x = 0, its tip below the top face
        let s = surfaces(wall, top, [0.0, 0.0, 1.0], 0.25);
        assert_eq!(deepest(&s, [3.0, 0.0, -2.0]), 0.0);
    }
}
