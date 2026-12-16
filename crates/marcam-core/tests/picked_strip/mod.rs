//! A narrow strip picked round the bar (Mar, 2026-12-10: one blade's tip picked on the impeller):
//! a hub with thin twisted fins whose tips fall steeply towards the hub near one end, as the
//! impeller's blades do at its nose, one fin's tip picked. What a finish of the picks alone must
//! do: touch the part only on them (not roll over their edges and down the fin's sides), follow
//! the strip, and get there and away in a few short, tidy moves.

#![allow(dead_code)]

use marcam::job::Job;
use marcam::{Mesh, Move};
use serde_json::{json, Value};
use std::path::PathBuf;

/// The fins' twist (degrees per mm along X), their thickness, the hub's radius.
pub const TWIST: f64 = 2.0;
pub const THICK: f64 = 1.0;
pub const HUB: f64 = 4.0;
/// The fins' X extent.
pub const X: [f64; 2] = [-30.0, -4.0];

/// A fin's tip radius at X `x`: 11, down to 6.5 over 3 mm (56 degrees) from X -12, then 6.5.
pub fn tip(x: f64) -> f64 {
    if x <= -12.0 {
        11.0
    } else if x <= -9.0 {
        11.0 - 4.5 * (x + 12.0) / 3.0
    } else {
        6.5
    }
}

fn quad(t: &mut Vec<[[f64; 3]; 3]>, p: [[f64; 3]; 4]) {
    t.push([p[0], p[1], p[2]]);
    t.push([p[0], p[2], p[3]]);
}

/// The hub and three fins, and which triangles are the first fin's tip.
pub fn finned() -> (Mesh, Vec<bool>) {
    let mut t = Vec::new();
    let mut tip_of = Vec::new();
    let n = 72;
    let at = |x: f64, r: f64, th: f64| [x, r * th.cos(), r * th.sin()];
    for i in 0..n {
        let (a0, a1) = (
            i as f64 * std::f64::consts::TAU / n as f64,
            (i + 1) as f64 * std::f64::consts::TAU / n as f64,
        );
        quad(
            &mut t,
            [
                at(-34.0, HUB, a0),
                at(-34.0, HUB, a1),
                at(0.0, HUB, a1),
                at(0.0, HUB, a0),
            ],
        );
    }
    tip_of.resize(t.len(), false);
    let v = 0.5 * THICK;
    // (slices finer where the tip falls)
    let mut xs = vec![X[0]];
    while *xs.last().unwrap() < X[1] - 1e-9 {
        let x: f64 = *xs.last().unwrap();
        let step = if (-12.5..-8.5).contains(&x) { 0.1 } else { 0.4 };
        xs.push((x + step).min(X[1]));
    }
    for k in 0..3 {
        for w in xs.windows(2) {
            let (x0, x1) = (w[0], w[1]);
            let th = |x: f64| (120.0 * k as f64 + TWIST * (x - X[0])).to_radians();
            // a fin's corner: radius r, v across its thickness, at X x
            let c = |x: f64, r: f64, v: f64| {
                let a = th(x);
                [x, r * a.cos() - v * a.sin(), r * a.sin() + v * a.cos()]
            };
            let (r0, r1) = (tip(x0), tip(x1));
            quad(
                &mut t,
                [c(x0, HUB, -v), c(x0, r0, -v), c(x1, r1, -v), c(x1, HUB, -v)],
            );
            quad(
                &mut t,
                [c(x0, r0, -v), c(x0, r0, v), c(x1, r1, v), c(x1, r1, -v)],
            );
            quad(
                &mut t,
                [c(x1, HUB, v), c(x1, r1, v), c(x0, r0, v), c(x0, HUB, v)],
            );
            tip_of.extend([false, false, k == 0, k == 0, false, false]);
        }
    }
    (
        Mesh {
            triangles: t,
            faces: Vec::new(),
        },
        tip_of,
    )
}

/// The triangles of the first fin's one side (the face at its lower A), as [`finned`] makes them:
/// after the hub's, six a slice for each fin (a side, the tip, the other side).
pub fn first_fin_side(mesh: &Mesh) -> Vec<bool> {
    let hub = 2 * 72;
    let slices = (mesh.triangles.len() - hub) / 18;
    (0..mesh.triangles.len())
        .map(|k| k >= hub && k < hub + 6 * slices && (k - hub) % 6 < 2)
        .collect()
}

/// The face regions (as a pick names them) that are the first fin's tip (or what `tip_of` marks),
/// and the triangles they hold (which must be those alone).
pub fn picked(mesh: &Mesh, tip_of: &[bool]) -> (Vec<String>, Vec<bool>) {
    let (regions, of) = marcam::geometry::face_regions(mesh, 30.0);
    let mut ids: Vec<String> = Vec::new();
    for (k, &r) in of.iter().enumerate() {
        if tip_of[k] && !ids.contains(&regions[r].id) {
            ids.push(regions[r].id.clone());
        }
    }
    let on: Vec<bool> = of.iter().map(|&r| ids.contains(&regions[r].id)).collect();
    assert_eq!(on, tip_of, "the tip's regions are the tip alone");
    (ids, on)
}

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The ball's radius.
pub const BALL: f64 = 1.0;

/// A job of the one operation `op` (its tool 3, a 2 mm ball) on a 12 mm bar.
pub fn job(op: Value) -> Job {
    let text = std::fs::read_to_string(root().join("examples/knob/knob.job.json")).unwrap();
    let mut v: Value = serde_json::from_str(&text).unwrap();
    v["stock"] = json!({"radius": 12.0, "length": 40.0});
    v["tools"]
        .as_array_mut()
        .unwrap()
        .push(json!({"number": 3, "description": "2 mm ball",
        "kind": "ball", "diameter": 2.0 * BALL, "flute_length": 6.0}));
    v["programs"] = json!([{"name": "p", "title": "p", "operations": [op]}]);
    Job::from_json(&v.to_string()).unwrap()
}

pub fn tri_dist(p: [f64; 3], t: &[[f64; 3]; 3]) -> f64 {
    let sub = |a: [f64; 3], b: [f64; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let to = |q: [f64; 3]| {
        let d = sub(p, q);
        dot(d, d).sqrt()
    };
    let (a, b, c) = (t[0], t[1], t[2]);
    let (ab, ac, ap) = (sub(b, a), sub(c, a), sub(p, a));
    let along =
        |s: f64, u: [f64; 3], o: [f64; 3]| [o[0] + s * u[0], o[1] + s * u[1], o[2] + s * u[2]];
    let (d1, d2) = (dot(ab, ap), dot(ac, ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return to(a);
    }
    let bp = sub(p, b);
    let (d3, d4) = (dot(ab, bp), dot(ac, bp));
    if d3 >= 0.0 && d4 <= d3 {
        return to(b);
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return to(along(d1 / (d1 - d3), ab, a));
    }
    let cp = sub(p, c);
    let (d5, d6) = (dot(ab, cp), dot(ac, cp));
    if d6 >= 0.0 && d5 <= d6 {
        return to(c);
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return to(along(d2 / (d2 - d6), ac, a));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        return to(along((d4 - d3) / ((d4 - d3) + (d5 - d6)), sub(c, b), b));
    }
    let den = 1.0 / (va + vb + vc);
    let (v, w) = (vb * den, vc * den);
    to([
        a[0] + ab[0] * v + ac[0] * w,
        a[1] + ab[1] * v + ac[1] * w,
        a[2] + ab[2] * v + ac[2] * w,
    ])
}

/// Where the ball's middle goes, move by move, in the part's frame: the cuts' (every `step` mm
/// along them; the rapids' ends apart), from the rotary moves and the poses alike.
pub struct Way {
    /// Each point the ball's middle cuts at, with the feed.
    pub cuts: Vec<[f64; 3]>,
    /// The longest single feed move sideways (mm, the ball's middle; a way in or out along the
    /// radius not counted).
    pub longest: f64,
    /// Rapids, and how far they go all told (the ball's middle).
    pub rapids: usize,
    pub rapid_length: f64,
    /// Feed moves all told (mm).
    pub feed_length: f64,
}

pub fn way(moves: &[Move], step: f64) -> Way {
    let d = |p: [f64; 3], q: [f64; 3]| {
        ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) + (p[2] - q[2]).powi(2)).sqrt()
    };
    let centre = |x: f64, r: f64, a: f64| {
        let (s, c) = a.to_radians().sin_cos();
        [x, (r + BALL) * s, (r + BALL) * c]
    };
    let mut w = Way {
        cuts: Vec::new(),
        longest: 0.0,
        rapids: 0,
        rapid_length: 0.0,
        feed_length: 0.0,
    };
    let (mut x, mut r, mut a) = (0.0f64, 0.0f64, 0.0f64);
    let mut at: Option<[f64; 3]> = None;
    let feed = |w: &mut Way, p: [f64; 3], q: [f64; 3]| {
        let l = d(p, q);
        // (sideways: a way in or out along the tool, towards the axis or from it, is no stray)
        let rho = p[1].hypot(p[2]).max(1e-9);
        let u = [0.0, p[1] / rho, p[2] / rho];
        let m = [q[0] - p[0], q[1] - p[1], q[2] - p[2]];
        let along = m[1] * u[1] + m[2] * u[2];
        w.longest = w.longest.max((l * l - along * along).max(0.0).sqrt());
        w.feed_length += l;
        let n = ((l / step).ceil() as usize).max(1);
        for k in 1..=n {
            let t = k as f64 / n as f64;
            w.cuts.push([0, 1, 2].map(|i| p[i] + (q[i] - p[i]) * t));
        }
    };
    for m in moves {
        match *m {
            Move::Rapid {
                x: nx,
                r: nr,
                a: na,
            } => {
                (x, r, a) = (nx.unwrap_or(x), nr.unwrap_or(r), na.unwrap_or(a));
                let q = centre(x, r, a);
                if let Some(p) = at {
                    w.rapids += 1;
                    w.rapid_length += d(p, q);
                }
                at = Some(q);
            }
            Move::Plunge { r: nr, .. } => {
                r = nr;
                let q = centre(x, r, a);
                if let Some(p) = at {
                    feed(&mut w, p, q);
                }
                at = Some(q);
            }
            Move::Cut {
                x: nx,
                r: nr,
                a: na,
                ..
            } => {
                let p = centre(x, r, a);
                (x, r, a) = (nx, nr, na);
                let q = centre(x, r, a);
                // (from where the tool is: after a pose, the rotary state it left)
                feed(&mut w, at.unwrap_or(p), q);
                at = Some(q);
            }
            Move::Pose { tip, axis, feed: f } => {
                let q = [0, 1, 2].map(|i| tip[i] + BALL * axis[i]);
                if let Some(p) = at {
                    if f.is_some() {
                        feed(&mut w, p, q);
                    } else {
                        w.rapids += 1;
                        w.rapid_length += d(p, q);
                    }
                }
                let an = axis[1].atan2(axis[2]).to_degrees();
                a = an + ((a - an) / 360.0).round() * 360.0;
                x = tip[0];
                r = (q[1].hypot(q[2]) - BALL).max(0.0);
                at = Some(q);
            }
            _ => {}
        }
    }
    w
}

/// What the ball touches along the cuts.
#[derive(Debug, Default)]
pub struct Touch {
    /// Points where it touches the part at all (within 5 um).
    pub cutting: usize,
    /// ... where what it touches is the picks' (nearer them than the rest, but by a hair).
    pub on_picks: usize,
    /// ... where it touches the rest of the part and not the picks.
    pub on_rest: usize,
    /// ... where it rolls over the picks' edge: as near the rest as the picks (to 1 um).
    pub on_edge: usize,
}

pub fn touch(mesh: &Mesh, picked: &[bool], cuts: &[[f64; 3]]) -> Touch {
    // (the triangles by 1.5 mm cells)
    let cell = 1.5;
    let key = |p: [f64; 3]| p.map(|v| (v / cell).floor() as i64);
    let mut grid: std::collections::HashMap<[i64; 3], Vec<usize>> = Default::default();
    for (k, t) in mesh.triangles.iter().enumerate() {
        let (mut lo, mut hi) = ([i64::MAX; 3], [i64::MIN; 3]);
        for p in t {
            let q = key(*p);
            for i in 0..3 {
                lo[i] = lo[i].min(q[i]);
                hi[i] = hi[i].max(q[i]);
            }
        }
        for x in lo[0]..=hi[0] {
            for y in lo[1]..=hi[1] {
                for z in lo[2]..=hi[2] {
                    grid.entry([x, y, z]).or_default().push(k);
                }
            }
        }
    }
    let mut out = Touch::default();
    for &p in cuts {
        let (mut dp, mut dr) = (f64::INFINITY, f64::INFINITY);
        let q = key(p);
        for x in -1..=1 {
            for y in -1..=1 {
                for z in -1..=1 {
                    for &k in grid
                        .get(&[q[0] + x, q[1] + y, q[2] + z])
                        .into_iter()
                        .flatten()
                    {
                        let d = tri_dist(p, &mesh.triangles[k]);
                        if picked[k] {
                            dp = dp.min(d);
                        } else {
                            dr = dr.min(d);
                        }
                    }
                }
            }
        }
        if dp.min(dr) > BALL + 0.005 {
            continue;
        }
        out.cutting += 1;
        if dp <= dr + 0.0005 {
            out.on_picks += 1;
            if dr - dp < 1e-6 {
                out.on_edge += 1;
            }
        } else {
            out.on_rest += 1;
        }
    }
    out
}

/// The moves of the job's one program's last operation.
pub fn plan(job: &Job, mesh: &Mesh) -> (Vec<marcam::Toolpath>, Vec<Move>) {
    let tps = marcam::plan_with_mesh(job, Some(mesh)).unwrap();
    let moves = &tps[0].moves;
    let from = moves
        .iter()
        .rposition(|m| matches!(m, Move::Operation { .. }))
        .unwrap_or(0);
    let moves = moves[from..].to_vec();
    (tps, moves)
}
