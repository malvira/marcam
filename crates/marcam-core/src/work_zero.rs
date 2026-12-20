//! A setup's work zero (its WCS origin): where X0 Y0 Z0 of its programs is.
//!
//! Nothing planned depends on it: the post writes the G-code's numbers from it
//! ([`crate::post::shift_work_zero`]). It is an anchor ([`WorkZero`]) on the stock, on the part,
//! or at a point picked on the model, plus a typed offset (`post.origin`). An anchor is worked
//! out when the job is planned, so it follows the stock and the part as they change. With none,
//! the offset is from the setup's own zero (a vise's: the block's low X and Y corner and its
//! top; the 4th axis's: the bar's front on the axis).
//!
//! On the 4th axis the zero stays on the rotation axis (the machine turns A about its Y0 Z0):
//! an anchor gives its X, and an offset in Y or Z is refused.

use crate::det::Det;
use crate::job::{Job, MeshSource};
use crate::mesh::{cross, sub, Mesh, Vec3};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// One way along a box's axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    Min,
    Mid,
    Max,
}

impl Side {
    fn of(self, lo: f64, hi: f64) -> f64 {
        match self {
            Side::Min => lo,
            Side::Mid => 0.5 * (lo + hi),
            Side::Max => hi,
        }
    }
}

/// What the work zero is anchored to.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "on", rename_all = "snake_case")]
pub enum WorkZero {
    /// A point of the stock's box: a corner, the middle of an edge or a face, its centre.
    Stock { at: [Side; 3] },
    /// A point of the part's box.
    Part { at: [Side; 3] },
    /// A point picked on the model, in the model's own coordinates (as in its file): it goes
    /// with the part when that is moved, turned or carried on. `label` says what was picked.
    Point {
        at: [f64; 3],
        #[serde(default, skip_serializing_if = "String::is_empty")]
        label: String,
    },
    /// A probe feature (a bore, pocket or boss machined into the stock by a probe-feature
    /// operation `op`, in this setup or an earlier one): its centre's X and Y, Z left as the
    /// setup's own. `at` is that centre in this setup's coordinates, filled in when the job is
    /// made from the project (it follows the stock through the carries); not saved.
    Feature {
        op: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        at: Option<[f64; 2]>,
        /// On the 4th axis: the A angle (deg) the feature is at in this setup, where the
        /// operator sets A0 (`at` is then `[x, 0]`). Filled in with `at`; not saved.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        a: Option<f64>,
    },
}

impl WorkZero {
    /// A new vise setup's: the stock's top face, its lower left corner. (A setup that says
    /// nothing keeps its own zero; the 4th axis's is the bar's front, on the rotation axis.)
    pub fn vise_default() -> WorkZero {
        WorkZero::Stock {
            at: [Side::Min, Side::Min, Side::Max],
        }
    }
}

/// Two opposite corners.
pub type Bounds = [Vec3; 2];

/// Whether the job turns its part on the rotary axis (the zero stays on it).
pub fn on_axis(job: &Job) -> bool {
    job.stock_box.is_none()
}

/// The stock's box in the setup's coordinates (a bar on the axis: its length and its radius).
pub fn stock_bounds(job: &Job) -> Bounds {
    if let Some(sb) = &job.stock_box {
        return [sb.min, sb.max];
    }
    let r = job.stock.radius;
    let [x0, x1] = job.stock_x.unwrap_or([-job.stock.length, 0.0]);
    [[x0, -r, -r], [x1, r, r]]
}

/// The part's box in the setup's coordinates: its mesh's (`mesh`, placed), or its profile's.
pub fn part_bounds(job: &Job, mesh: Option<&Mesh>) -> Option<Bounds> {
    if let Some(m) = mesh.filter(|m| !m.triangles.is_empty()) {
        let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for p in m.triangles.iter().flatten() {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        return Some([lo, hi]);
    }
    let p = job.part.profile.as_ref()?;
    let first = p.points.first()?;
    let last = p.points.last()?;
    let r = p.points.iter().map(|q| q[1]).fold(0.0, f64::max);
    Some([[first[0], -r, -r], [last[0], r, r]])
}

fn in_box([lo, hi]: Bounds, at: [Side; 3]) -> Vec3 {
    [0, 1, 2].map(|k| at[k].of(lo[k], hi[k]))
}

/// Point `p` of a model's file where `src` puts it in the setup.
fn placed(src: &MeshSource, p: Vec3) -> Vec3 {
    let m = Mesh {
        triangles: vec![[p; 3]],
        faces: Vec::new(),
    };
    m.oriented_scaled(src.axis, src.scale, src.rotate, src.turn, src.translate)
        .triangles[0][0]
}

/// The point of the model's file that `src` puts at `p` (a rotation and a shift: undone by the
/// rotation's transpose, and the scale divided out).
fn unplaced(src: &MeshSource, p: Vec3) -> Vec3 {
    let o = placed(src, [0.0; 3]);
    let d = sub(p, o);
    [0, 1, 2].map(|k| {
        let mut e = [0.0; 3];
        e[k] = 1.0;
        let c = sub(placed(src, e), o);
        // (scaled, #30: its column that much longer)
        let v =
            (c[0] * d[0] + c[1] * d[1] + c[2] * d[2]) / (c[0] * c[0] + c[1] * c[1] + c[2] * c[2]);
        // (a hundredth of a micron: no float noise in the project file)
        (v * 1e5).round() / 1e5 + 0.0
    })
}

/// The job's work zero in the setup's coordinates: its anchor (the setup's own zero when it has
/// none) and the typed offset from it. `mesh`: the part as planned, for an anchor on it.
pub fn resolve(job: &Job, mesh: Option<&Mesh>) -> Result<Vec3, String> {
    let Some(post) = &job.post else {
        return Ok([0.0; 3]);
    };
    let axis = on_axis(job);
    if axis && (post.origin[1] != 0.0 || post.origin[2] != 0.0) {
        return Err(
            "the work zero of a 4th-axis setup stays on the rotation axis: its Y and Z offsets must be 0"
                .into(),
        );
    }
    let mut at = match &post.zero {
        // (an offset only: as given, to the last bit)
        None => return Ok(post.origin),
        Some(WorkZero::Stock { at }) => in_box(stock_bounds(job), *at),
        Some(WorkZero::Part { at }) => in_box(
            part_bounds(job, mesh)
                .ok_or("the work zero is on the part, and this setup has no part")?,
            *at,
        ),
        Some(WorkZero::Point { at, .. }) => match &job.part.mesh {
            Some(src) => placed(src, *at),
            None if job.part.profile.is_some() => *at,
            None => {
                return Err(
                    "the work zero was picked on the model, and this setup has no model".into(),
                )
            }
        },
        Some(WorkZero::Feature { at, .. }) => match at {
            Some(a) => [a[0], a[1], 0.0],
            None => {
                return Err(
                    "the work zero is on a probe feature, and none is in this setup or in a setup its stock comes from"
                        .into(),
                )
            }
        },
    };
    if axis {
        at[1] = 0.0;
        at[2] = 0.0;
    }
    // (to a tenth of a micron: no float noise in the G-code's comments or the page's fields)
    let o = [0, 1, 2].map(|k| ((at[k] + post.origin[k]) * 1e4).round() / 1e4 + 0.0);
    if o.iter().any(|v| !v.is_finite()) {
        return Err("the work zero must be numbers".into());
    }
    Ok(o)
}

/// The A angle the work zero puts A0 at: a zero on a probe feature of the bar (4th axis).
pub fn zero_a(job: &Job) -> Option<f64> {
    if !on_axis(job) {
        return None;
    }
    match job.post.as_ref()?.zero.as_ref()? {
        WorkZero::Feature { a: Some(a), .. } => Some(((*a) * 1e4).round() / 1e4 + 0.0),
        _ => None,
    }
}

/// A box's point in words: "top, centre", "bottom, X- Y+ corner", "X+ side, centre".
fn box_words(at: [Side; 3]) -> String {
    use Side::*;
    let pm = |s: Side| if s == Min { "-" } else { "+" };
    let z = match at[2] {
        Max => "top",
        Min => "bottom",
        Mid => "",
    };
    let side = match (at[0], at[1]) {
        (Mid, Mid) => "centre".to_string(),
        (x, Mid) => format!("X{} side", pm(x)),
        (Mid, y) => format!("Y{} side", pm(y)),
        (x, y) => format!("X{} Y{} corner", pm(x), pm(y)),
    };
    match (z, side.as_str()) {
        ("", "centre") => "centre".into(),
        ("", s) if s.ends_with("side") => format!("{s}, centre"),
        ("", s) => format!("{s}, half way up"),
        (z, s) => format!("{z}, {s}"),
    }
}

/// An anchor in words, for the page and the G-code's comments (no parentheses).
pub fn words(zero: Option<&WorkZero>, axis: bool) -> String {
    let end = |s: Side| match s {
        Side::Max => "front",
        Side::Min => "back",
        Side::Mid => "middle",
    };
    match zero {
        None if axis => "bar front".into(),
        None => "setup zero".into(),
        Some(WorkZero::Stock { at }) if axis => format!("bar {}", end(at[0])),
        Some(WorkZero::Part { at }) if axis => format!("part {}", end(at[0])),
        Some(WorkZero::Stock { at }) => format!("stock {}", box_words(*at)),
        Some(WorkZero::Part { at }) => format!("part {}", box_words(*at)),
        Some(WorkZero::Feature { .. }) => "probe feature centre".into(),
        Some(WorkZero::Point { label, .. }) => {
            let l: String = label
                .chars()
                .filter(|c| c.is_ascii() && !c.is_control() && !"();%".contains(*c))
                .collect();
            if l.trim().is_empty() {
                "a point picked on the model".into()
            } else {
                l.trim().to_string()
            }
        }
    }
}

/// The programs' comment on where their zero is, when the setup says (None: as the machine's
/// post has it). `o`: the zero as [`resolve`] gives it.
pub fn comment(job: &Job, o: Vec3) -> Option<String> {
    let post = job.post.as_ref()?;
    let axis = on_axis(job);
    if post.zero.is_none() && !(axis && o != [0.0; 3]) {
        return None;
    }
    let w = words(post.zero.as_ref(), axis);
    let off = if post.origin != [0.0; 3] {
        " and an offset"
    } else {
        ""
    };
    if let Some(a) = zero_a(job) {
        return Some(format!(
            "Zero: {w}{off}, X{:.3} from the setup's; probe it and set A0 at its angle ({a:.3} deg in the setup); Y0/Z0 rotation axis, A rotates about X",
            o[0]
        ));
    }
    Some(if axis {
        format!(
            "Zero: {w}{off}, X{:.3} from the setup's, Y0/Z0 rotation axis, A rotates about X",
            o[0]
        )
    } else {
        format!(
            "Zero: {w}{off}, X{:.3} Y{:.3} Z{:.3} from the setup's",
            o[0], o[1], o[2]
        )
    })
}

/// A point the work zero can be put at.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct ZeroPoint {
    /// "stock", "part", or "face" (a picked face's: its centre, a hole's or a cylinder's axis).
    pub kind: String,
    pub label: String,
    /// Where it is, in the setup's coordinates.
    pub at: Vec3,
    /// The face region it belongs to (see [`crate::geometry::face_regions`]), for a "face".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub face: Option<String>,
    /// The anchor that puts the zero there.
    pub zero: WorkZero,
}

/// The points of the stock's and the part's boxes: on a vise the corners, the top and bottom
/// centres and the side faces' centres; on the 4th axis the two ends on the axis.
pub fn box_points(job: &Job, mesh: Option<&Mesh>) -> Vec<ZeroPoint> {
    use Side::*;
    let axis = on_axis(job);
    let mut ats: Vec<[Side; 3]> = Vec::new();
    if axis {
        ats.extend([[Max, Mid, Mid], [Min, Mid, Mid]]);
    } else {
        for z in [Max, Min] {
            ats.push([Mid, Mid, z]);
            for (x, y) in [(Min, Min), (Max, Min), (Max, Max), (Min, Max)] {
                ats.push([x, y, z]);
            }
        }
        ats.extend([
            [Min, Mid, Mid],
            [Max, Mid, Mid],
            [Mid, Min, Mid],
            [Mid, Max, Mid],
        ]);
    }
    let mut out = Vec::new();
    let mut add = |kind: &str, b: Bounds, make: &dyn Fn([Side; 3]) -> WorkZero| {
        for &at in &ats {
            let zero = make(at);
            let mut p = in_box(b, at);
            if axis {
                p = [p[0], 0.0, 0.0];
            }
            out.push(ZeroPoint {
                kind: kind.into(),
                label: words(Some(&zero), axis),
                at: p,
                face: None,
                zero,
            });
        }
    };
    add("stock", stock_bounds(job), &|at| WorkZero::Stock { at });
    if let Some(b) = part_bounds(job, mesh) {
        add("part", b, &|at| WorkZero::Part { at });
    }
    out
}

/// The points the part's faces give, one per face region: a flat face's centre, a hole's or a
/// cylinder's axis at its upper end (the end towards +X for one lying down), the top of any
/// other surface. On the 4th axis: the face's X (its front end), on the axis.
pub fn face_points(job: &Job, mesh: &Mesh) -> Vec<ZeroPoint> {
    let axis = on_axis(job);
    let (regions, of) = crate::geometry::face_regions(mesh, 30.0);
    let mut tris: Vec<Vec<usize>> = vec![Vec::new(); regions.len()];
    for (i, &k) in of.iter().enumerate() {
        tris[k].push(i);
    }
    let mut out = Vec::new();
    for (r, members) in regions.iter().zip(&tris) {
        let Some((what, mut p)) = face_point(mesh, members) else {
            continue;
        };
        let label = if axis {
            p = [r.x[1], 0.0, 0.0];
            if r.x[1] - r.x[0] < 1e-4 {
                "picked face".to_string()
            } else {
                "front end of the picked face".to_string()
            }
        } else {
            what
        };
        let model = job.part.mesh.as_ref().map_or(p, |s| unplaced(s, p));
        out.push(ZeroPoint {
            kind: "face".into(),
            label: label.clone(),
            at: p,
            face: Some(r.id.clone()),
            zero: WorkZero::Point { at: model, label },
        });
    }
    out
}

fn dot(a: Vec3, b: Vec3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// What a face is and its point (see [`face_points`]).
fn face_point(mesh: &Mesh, members: &[usize]) -> Option<(String, Vec3)> {
    let len = |a: Vec3| dot(a, a).sqrt();
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    // (each triangle's unit normal and area)
    let mut ns: Vec<(Vec3, f64)> = Vec::new();
    for &i in members {
        let t = &mesh.triangles[i];
        for p in t {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        let n = cross(sub(t[1], t[0]), sub(t[2], t[0]));
        let l = len(n);
        if l > 1e-12 {
            ns.push(([n[0] / l, n[1] / l, n[2] / l], 0.5 * l));
        }
    }
    let mid = [0, 1, 2].map(|k| 0.5 * (lo[k] + hi[k]));
    let (n0, _) = *ns.iter().max_by(|a, b| a.1.total_cmp(&b.1))?;
    // flat: its box's middle, on its plane
    if ns.iter().all(|(n, _)| dot(*n, n0) > 0.9999) {
        let p0 = mesh.triangles[*members.first()?][0];
        let d = dot(sub(mid, p0), n0);
        let p = [0, 1, 2].map(|k| mid[k] - d * n0[k]);
        return Some(("face centre".into(), p));
    }
    // a cylinder: every normal square to one direction, the points on one circle about it
    let far = ns
        .iter()
        .map(|(n, _)| cross(n0, *n))
        .max_by(|a, b| dot(*a, *a).total_cmp(&dot(*b, *b)))?;
    if len(far) > 0.2 {
        let l = len(far);
        let mut ax = [far[0] / l, far[1] / l, far[2] / l];
        // (its upper end: up, else towards +X, else towards +Y)
        let big = if ax[2].abs() > 1e-3 {
            2
        } else if ax[0].abs() > 1e-3 {
            0
        } else {
            1
        };
        if ax[big] < 0.0 {
            ax = ax.map(|v| -v);
        }
        if ns.iter().all(|(n, _)| dot(*n, ax).abs() < 0.02) {
            if let Some((c, r, inside)) = circle(mesh, members, ax) {
                let top = members
                    .iter()
                    .flat_map(|&i| mesh.triangles[i])
                    .map(|p| dot(p, ax))
                    .fold(f64::NEG_INFINITY, f64::max);
                let d = top - dot(c, ax);
                let p = [0, 1, 2].map(|k| c[k] + d * ax[k]);
                let what = if inside { "hole" } else { "cylinder" };
                return Some((format!("{what} axis, D{:.2}", 2.0 * r), p));
            }
        }
    }
    // any other surface: over its middle, at its top
    Some(("top of the picked surface".into(), [mid[0], mid[1], hi[2]]))
}

/// The circle the faces' points lie on, seen along `ax` (a point of the axis, the radius, and
/// whether the faces look inwards: a hole); None when they don't (within 1 %).
fn circle(mesh: &Mesh, members: &[usize], ax: Vec3) -> Option<(Vec3, f64, bool)> {
    let e = if ax[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let u = cross(ax, e);
    let l = dot(u, u).sqrt();
    let u = u.map(|v| v / l);
    let v = cross(ax, u);
    let pts: Vec<[f64; 2]> = members
        .iter()
        .flat_map(|&i| mesh.triangles[i])
        .map(|p| [dot(p, u), dot(p, v)])
        .collect();
    let n = pts.len() as f64;
    let mean = [0, 1].map(|k| pts.iter().map(|p| p[k]).sum::<f64>() / n);
    // least squares: x^2 + y^2 = 2 a x + 2 b y + c, about the mean
    let (mut xx, mut xy, mut yy, mut xz, mut yz, mut zz) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    for p in &pts {
        let (x, y) = (p[0] - mean[0], p[1] - mean[1]);
        let z = x * x + y * y;
        xx += x * x;
        xy += x * y;
        yy += y * y;
        xz += x * z;
        yz += y * z;
        zz += z;
    }
    let det = xx * yy - xy * xy;
    if det.abs() < 1e-12 * (xx + yy) * (xx + yy) {
        return None;
    }
    let a = 0.5 * (xz * yy - yz * xy) / det;
    let b = 0.5 * (yz * xx - xz * xy) / det;
    let r = (zz / n + a * a + b * b).sqrt();
    let c = [mean[0] + a, mean[1] + b];
    let off = pts
        .iter()
        .map(|p| ((p[0] - c[0]).dhypot(p[1] - c[1]) - r).abs())
        .fold(0.0, f64::max);
    if off.is_nan() || off > (0.01 * r).max(1e-3) {
        return None;
    }
    let at = [0, 1, 2].map(|k| c[0] * u[k] + c[1] * v[k]);
    let mut outwards = 0.0;
    for &i in members {
        let t = &mesh.triangles[i];
        let nn = cross(sub(t[1], t[0]), sub(t[2], t[0]));
        let q = [0, 1, 2].map(|k| (t[0][k] + t[1][k] + t[2][k]) / 3.0 - at[k]);
        outwards += dot(nn, q) - dot(nn, ax) * dot(q, ax);
    }
    Some((at, r, outwards < 0.0))
}

/// Everything about the job's work zero, as the bindings give it: `{origin | error, words,
/// axis, zero, offset, work_offset, points, faces?}`. `faces`: the part's faces' points too.
pub fn describe(job: &Job, mesh: Option<&Mesh>, faces: bool) -> Value {
    let post = job.post.clone().unwrap_or_default();
    let axis = on_axis(job);
    let mut out = json!({
        "axis": axis,
        "words": words(post.zero.as_ref(), axis),
        "zero": post.zero,
        "offset": post.origin,
        "work_offset": post.work_offset,
        "points": box_points(job, mesh),
    });
    match resolve(job, mesh) {
        Ok(o) => out["origin"] = json!(o),
        Err(e) => out["error"] = json!(e),
    }
    if faces {
        let revolved;
        let m = match (mesh, &job.part.profile) {
            (Some(m), _) => Some(m),
            (None, Some(p)) => {
                revolved = Mesh::revolve(p, 360);
                Some(&revolved)
            }
            _ => None,
        };
        out["faces"] = json!(m.map(|m| face_points(job, m)).unwrap_or_default());
    }
    out
}
