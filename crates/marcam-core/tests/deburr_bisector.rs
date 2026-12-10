//! Rotary deburring with the V-bit along each edge's bisector (survey item 9, `tool_axis:
//! bisector`) against over the axis (as before), on fins that lean off the radius
//! (`tests/fixtures/leaning_fins`): how even the chamfer's two legs are. Not in `--fast`.

use marcam::{Job, Mesh, Move};
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn job(extra: &str) -> (Job, Option<Mesh>) {
    let text = format!(
        r#"
schema_version = "0.2"
name = "fins"

[[models]]
id = "part"
name = "leaning_fins.stl"
kind = "mesh"
file = "leaning_fins/leaning_fins.stl"
axis = "x"
translate = [-30.0, 0.0, 0.0]

[[tools]]
number = 2
library = "makera-starter"
tool = "vbit-90-3.175"

[[setups]]
id = "setup1"
name = "Setup 1"
machine = "makera-z1-4axis"
kind = "rotary"
clearance = 3.0
part = ["part"]
spindle_rpm = 12000
tools = [2]

[setups.stock]
shape = "cylinder"
radius = 13.2
length = 34.0

[setups.holding]
kind = "rotary_chuck"
tailstock = false

[[setups.operations]]
id = "op1"
type = "rotary_deburr"
tool = 2
x_range = [-26.0, -4.0]
depth = 0.3
feed = 300.0
plunge_feed = 60.0
{extra}

[[setups.outputs]]
name = "fins"
title = "fins"
reset_a = false
operations = ["op1"]
"#
    );
    let dir = root().join("tests/fixtures");
    let libs = marcam::profiles::builtin_libraries();
    let job = marcam::project::jobs_from_any_with(&text, &libs, &|src| src.load(&dir).ok())
        .unwrap()
        .remove(0)
        .1;
    let mesh = marcam::load_mesh(&job, &dir).unwrap();
    (job, mesh)
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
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
fn unit(a: [f64; 3]) -> [f64; 3] {
    let l = dot(a, a).sqrt().max(1e-12);
    a.map(|c| c / l)
}

/// The chamfer's two legs at each cut point (the edge `depth` up the tool's axis from its tip):
/// the faces there (the triangles within 0.02 mm of the edge point, the two normals furthest
/// apart), each leg where a 90° cone meets that face's plane, across the edge.
#[derive(Debug)]
#[allow(dead_code)]
struct Even {
    points: usize,
    mean: f64,
    worst: f64,
    lines: usize,
    secs: f64,
}

fn even(extra: &str) -> Even {
    let (job, mesh) = job(extra);
    let t0 = std::time::Instant::now();
    let tps = marcam::plan_with_mesh(&job, mesh.as_ref()).unwrap();
    let secs = t0.elapsed().as_secs_f64();
    let m = mesh.as_ref().unwrap();
    let profile = marcam::profiles::builtin_machine("makera-z1-4axis").unwrap();
    let g = marcam::post(&tps[0], &profile.post);
    let issues = marcam::verify_gcode(&g, &marcam::limits_for(&tps[0], &profile.post));
    assert!(issues.is_empty(), "{extra}: {} issues", issues.len());
    let normals: Vec<([[f64; 3]; 3], [f64; 3])> = m
        .triangles
        .iter()
        .map(|t| (*t, unit(cross(sub(t[1], t[0]), sub(t[2], t[0])))))
        .collect();
    let near = |p: [f64; 3], t: &[[f64; 3]; 3]| {
        // (distance to the triangle's edges, enough here: the edge point is on one)
        (0..3)
            .map(|e| {
                let (a, b) = (t[e], t[(e + 1) % 3]);
                let u = sub(b, a);
                let s = (dot(sub(p, a), u) / dot(u, u).max(1e-12)).clamp(0.0, 1.0);
                let q = [0, 1, 2].map(|i| a[i] + s * u[i]);
                dot(sub(p, q), sub(p, q)).sqrt()
            })
            .fold(f64::INFINITY, f64::min)
    };
    let depth = 0.3;
    let (mut sum, mut worst, mut n) = (0.0, 1.0f64, 0usize);
    for mv in &tps[0].moves {
        let (tip, axis) = match *mv {
            Move::Pose {
                tip,
                axis,
                feed: Some(_),
            } => (tip, axis),
            Move::Cut { x, r, a, .. } => (
                marcam::kinematics::to_part([x, 0.0, r], a),
                marcam::kinematics::to_part([0.0, 0.0, 1.0], a),
            ),
            _ => continue,
        };
        let e = [0, 1, 2].map(|i| tip[i] + depth * axis[i]);
        let ns: Vec<[f64; 3]> = normals
            .iter()
            .filter(|(t, _)| near(e, t) < 0.02)
            .map(|(_, n)| *n)
            .collect();
        if ns.len() < 2 {
            continue;
        }
        let (mut n1, mut n2, mut lo) = (ns[0], ns[0], 2.0);
        for &a in &ns {
            for &b in &ns {
                if dot(a, b) < lo {
                    (n1, n2, lo) = (a, b, dot(a, b));
                }
            }
        }
        if lo > 0.7 {
            continue;
        }
        let te = unit(cross(n1, n2));
        let leg = |ni: [f64; 3], nj: [f64; 3]| {
            let mut u = unit(cross(te, ni));
            if dot(u, nj) > 0.0 {
                u = u.map(|c| -c);
            }
            let ud = dot(u, axis);
            let perp = dot(sub(u, axis.map(|c| c * ud)), sub(u, axis.map(|c| c * ud))).sqrt();
            let den = perp - ud;
            if den <= 1e-9 {
                f64::INFINITY
            } else {
                depth / den
            }
        };
        let (s1, s2) = (leg(n1, n2), leg(n2, n1));
        let ratio = s1.max(s2) / s1.min(s2);
        if !ratio.is_finite() {
            continue;
        }
        sum += ratio;
        worst = worst.max(ratio);
        n += 1;
    }
    let e = Even {
        points: n,
        mean: sum / n.max(1) as f64,
        worst,
        lines: g.lines().count(),
        secs,
    };
    eprintln!("{extra}: {e:?}");
    e
}

/// Over the axis, the cone over most of the leaning fins' top edges meets the fin first (left),
/// and where it does cut, one leg is a quarter wider than the other; along the bisector, all of
/// them, the legs alike.
#[test]
fn the_bisector_chamfers_leaning_fins_evenly() {
    let a = even("tool_axis = \"over_axis\"");
    let b = even("tool_axis = \"bisector\"");
    assert!(b.points > 10 * a.points, "{a:?} {b:?}");
    assert!(a.mean > 1.15 && b.mean < 1.02, "{a:?} {b:?}");
}

#[test]
fn over_the_axis_is_as_it_was() {
    let (j0, mesh) = job("");
    let (j1, _) = job("tool_axis = \"over_axis\"");
    let a = marcam::plan_with_mesh(&j0, mesh.as_ref()).unwrap();
    let b = marcam::plan_with_mesh(&j1, mesh.as_ref()).unwrap();
    assert_eq!(
        serde_json::to_string(&a[0].moves).unwrap(),
        serde_json::to_string(&b[0].moves).unwrap()
    );
}

/// One fin's faces picked: its edges alone deburred.
#[test]
fn picked_faces_their_edges_alone() {
    let (_, m) = job("");
    let m = m.unwrap();
    let ang = |p: [f64; 3]| p[2].atan2(p[1]).to_degrees();
    let cen = |t: &[[f64; 3]; 3]| [0, 1, 2].map(|i| (t[0][i] + t[1][i] + t[2][i]) / 3.0);
    let one = m
        .triangles
        .iter()
        .map(cen)
        .find(|c| c[1].hypot(c[2]) > 12.0)
        .map(ang)
        .unwrap();
    let near = |a: f64| ((a - one + 540.0).rem_euclid(360.0) - 180.0).abs() < 25.0;
    let flags: Vec<bool> = m
        .triangles
        .iter()
        .map(|t| {
            let c = cen(t);
            c[1].hypot(c[2]) > 8.5 && near(ang(c))
        })
        .collect();
    let id = marcam::surface::painted_id(&flags);
    for axis in ["over_axis", "bisector"] {
        let (job, mesh) = job(&format!("tool_axis = \"{axis}\"\nfaces = [\"{id}\"]"));
        let tps = marcam::plan_with_mesh(&job, mesh.as_ref()).unwrap();
        let mut n = 0;
        for mv in &tps[0].moves {
            let tip = match *mv {
                Move::Pose {
                    tip, feed: Some(_), ..
                } => tip,
                Move::Cut { x, r, a, .. } => marcam::kinematics::to_part([x, 0.0, r], a),
                _ => continue,
            };
            n += 1;
            assert!(
                near(ang(tip)),
                "{axis}: a cut at {tip:?}, off the picked fin"
            );
        }
        eprintln!("{axis} picked: {n} cuts");
        if axis == "bisector" {
            assert!(n > 50, "{n}");
        }
    }
}
