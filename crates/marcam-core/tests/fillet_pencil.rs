//! Rotary flowline's fillet pencil pass on blade sides (survey item 8): `fillet_find: foot` (as
//! before: the first point of each X's profile past the wall no steeper than 45 degrees) against
//! `rolling_ball` (where the tip's lines off the wall and off the floor meet, the ball touching
//! both, followed along X). The part: `tests/fixtures/filleted_hub` (twisted blades, a 1.5 mm
//! fillet at their roots). Not in `--fast`.

use marcam::{Job, Mesh, Move, Toolpath};
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn job(extra: &str, ball: f64) -> (Job, Option<Mesh>) {
    let text = format!(
        r#"
schema_version = "0.2"
name = "fillet"

[[models]]
id = "part"
name = "filleted_hub.stl"
kind = "mesh"
file = "filleted_hub/filleted_hub.stl"
axis = "x"
translate = [-30.0, 0.0, 0.0]

[[tools]]
number = 1
description = "ball"
kind = "ball"
diameter = {ball:.3}
flute_length = 20.0

[[setups]]
id = "setup1"
name = "Setup 1"
machine = "makera-z1-4axis"
kind = "rotary"
clearance = 3.0
part = ["part"]
spindle_rpm = 12000
tools = [1]

[setups.stock]
shape = "cylinder"
radius = 13.5
length = 34.0

[setups.holding]
kind = "rotary_chuck"
tailstock = false

[[setups.operations]]
id = "op1"
type = "rotary_flowline"
tool = 1
x_range = [-24.0, -6.0]
sides = "both"
stepover_mm = 0.6
sample_mm = 0.3
edge_wrap = false
feed = 600.0
plunge_feed = 100.0
{extra}

[[setups.outputs]]
name = "fillet"
title = "fillet"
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

/// The ball's centres along the feed moves, `step` apart.
fn centres(tps: &[Toolpath], r: f64, step: f64) -> Vec<[f64; 3]> {
    let mut c: Vec<[f64; 3]> = Vec::new();
    let mut prev: Option<[f64; 3]> = None;
    for m in &tps[0].moves {
        let p = match m {
            Move::Pose {
                tip,
                axis,
                feed: Some(_),
            } => [0, 1, 2].map(|i| tip[i] + r * axis[i]),
            _ => {
                prev = None;
                continue;
            }
        };
        if let Some(q) = prev {
            let d = (0..3).map(|i| (p[i] - q[i]).powi(2)).sum::<f64>().sqrt();
            let n = (d / step).ceil().min(400.0) as usize;
            for k in 1..n {
                let t = k as f64 / n as f64;
                c.push([0, 1, 2].map(|i| q[i] + (p[i] - q[i]) * t));
            }
        }
        c.push(p);
        prev = Some(p);
    }
    c
}

/// Whether a triangle is on a fillet: 8.05 to 9.45 mm off the axis, its normal turned from the
/// radial by 15 to 75 degrees.
fn on_fillet(t: &[[f64; 3]; 3]) -> bool {
    let c = [0, 1, 2].map(|i| (t[0][i] + t[1][i] + t[2][i]) / 3.0);
    let rho = c[1].hypot(c[2]);
    if !(8.05..=9.45).contains(&rho) {
        return false;
    }
    let (u, v) = (
        [0, 1, 2].map(|i| t[1][i] - t[0][i]),
        [0, 1, 2].map(|i| t[2][i] - t[0][i]),
    );
    let n = [
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ];
    let nl = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    if nl < 1e-12 {
        return false;
    }
    let cosr = (n[1] * c[1] + n[2] * c[2]) / (nl * rho);
    (15.0..=75.0).contains(&cosr.clamp(-1.0, 1.0).acos().to_degrees())
}

/// Points over the fillets ([`on_fillet`]), X -22 to -8, about 0.2 mm apart.
fn fillet_points(mesh: &Mesh) -> Vec<[f64; 3]> {
    let mut pts = Vec::new();
    for t in &mesh.triangles {
        let c = [0, 1, 2].map(|i| (t[0][i] + t[1][i] + t[2][i]) / 3.0);
        if !on_fillet(t) || !(-22.0..=-8.0).contains(&c[0]) {
            continue;
        }
        let (u, v) = (
            [0, 1, 2].map(|i| t[1][i] - t[0][i]),
            [0, 1, 2].map(|i| t[2][i] - t[0][i]),
        );
        let l = (0..3)
            .map(|e| {
                let (p, q) = (t[e], t[(e + 1) % 3]);
                (0..3).map(|i| (p[i] - q[i]).powi(2)).sum::<f64>().sqrt()
            })
            .fold(0.0f64, f64::max);
        let k = (l / 0.2).ceil().max(1.0) as usize;
        for i in 0..=k {
            for j in 0..=(k - i) {
                let (a, b) = (i as f64 / k as f64, j as f64 / k as f64);
                pts.push([0, 1, 2].map(|d| t[0][d] + a * u[d] + b * v[d]));
            }
        }
    }
    pts
}

#[allow(dead_code)]
#[derive(Debug)]
struct Numbers {
    moves: usize,
    lifts: usize,
    /// feed moves whose tip goes more than the ball's radius
    jumps: usize,
    worst: f64,
    over: f64,
    secs: f64,
}

fn plan(find: &str, ball: f64) -> Numbers {
    plan_with(find, ball, false)
}

/// With `picked`, the fillets alone picked (a painted face).
fn plan_with(find: &str, ball: f64, picked: bool) -> Numbers {
    let mut extra = format!("fillet_find = \"{find}\"");
    if picked {
        let (_, m) = job("", ball);
        let flags: Vec<bool> = m.unwrap().triangles.iter().map(on_fillet).collect();
        extra += &format!(
            "
faces = [\"{}\"]",
            marcam::surface::painted_id(&flags)
        );
    }
    let (job, mesh) = job(&extra, ball);
    let t = std::time::Instant::now();
    let tps = marcam::plan_with_mesh(&job, mesh.as_ref()).unwrap();
    let secs = t.elapsed().as_secs_f64();
    let m = mesh.as_ref().unwrap();
    let g = marcam::gouge_check(&job, &tps, mesh.as_ref()).unwrap();
    assert!(g[0].ops.is_empty(), "{find}: {:?}", g[0]);
    let r = 0.5 * ball;
    let (mut lifts, mut jumps) = (0, 0);
    let mut prev: Option<[f64; 3]> = None;
    for mv in &tps[0].moves {
        match mv {
            Move::Pose {
                tip, feed: Some(_), ..
            } => {
                if let Some(p) = prev {
                    let d = (0..3).map(|i| (tip[i] - p[i]).powi(2)).sum::<f64>().sqrt();
                    if d > r {
                        jumps += 1;
                    }
                }
                prev = Some(*tip);
            }
            Move::Pose {
                tip, feed: None, ..
            } => {
                if tip[1].hypot(tip[2]) > 13.5 {
                    lifts += 1;
                }
                prev = Some(*tip);
            }
            _ => prev = None,
        }
    }
    let cs = centres(&tps, r, 0.05);
    let cell = 0.5;
    let key = |p: [f64; 3]| [0, 1, 2].map(|i| (p[i] / cell).floor() as i64);
    let mut grid: std::collections::HashMap<[i64; 3], Vec<usize>> = Default::default();
    for (i, &c) in cs.iter().enumerate() {
        grid.entry(key(c)).or_default().push(i);
    }
    let pts = fillet_points(m);
    assert!(pts.len() > 1000, "{} fillet points", pts.len());
    let (mut worst, mut over) = (0.0f64, 0usize);
    let reach = ((r + 1.0) / cell).ceil() as i64;
    for &p in &pts {
        let g = key(p);
        let mut best = 1.0f64;
        for dx in -reach..=reach {
            for dy in -reach..=reach {
                for dz in -reach..=reach {
                    if let Some(v) = grid.get(&[g[0] + dx, g[1] + dy, g[2] + dz]) {
                        for &i in v {
                            let c = cs[i];
                            let d = (0..3).map(|j| (c[j] - p[j]).powi(2)).sum::<f64>().sqrt();
                            best = best.min(d - r);
                        }
                    }
                }
            }
        }
        let left = best.clamp(0.0, 1.0);
        worst = worst.max(left);
        if left > 0.05 {
            over += 1;
        }
    }
    let n = Numbers {
        moves: tps[0].moves.len(),
        lifts,
        jumps,
        worst,
        over: over as f64 / pts.len() as f64,
        secs,
    };
    eprintln!("{find} ball {ball} picked {picked}: {n:?}");
    n
}

/// A 2 mm ball (its radius under the fillet's): the rolling ball's pencil follows the fillet
/// along X: fewer feed moves that jump, no more left on the fillets.
#[test]
fn the_rolling_ball_follows_the_fillet() {
    let a = plan("foot", 2.0);
    let b = plan("rolling_ball", 2.0);
    assert!(b.jumps <= a.jumps, "{a:?} {b:?}");
    assert!(b.over <= a.over + 0.002, "{a:?} {b:?}");
}

/// A 4 mm ball (its radius over the fillet's: the corner a crease the ball cannot get into).
#[test]
fn the_rolling_ball_in_a_corner_tighter_than_the_ball() {
    let a = plan("foot", 4.0);
    let b = plan("rolling_ball", 4.0);
    assert!(b.jumps <= a.jumps, "{a:?} {b:?}");
}

/// The fillets alone picked: as before, no fillet pencil with picks; the rolling ball's runs
/// where the ball touches them, and leaves far less on them.
#[test]
fn the_rolling_ball_on_picked_fillets() {
    let a = plan_with("foot", 2.0, true);
    let b = plan_with("rolling_ball", 2.0, true);
    assert!(b.over < a.over, "{a:?} {b:?}");
}

/// Unset, `fillet_find` is foot: the plan as it was.
#[test]
fn foot_is_as_it_was() {
    let (j0, mesh) = job("", 2.0);
    let (j1, _) = job("fillet_find = \"foot\"", 2.0);
    let a = marcam::plan_with_mesh(&j0, mesh.as_ref()).unwrap();
    let b = marcam::plan_with_mesh(&j1, mesh.as_ref()).unwrap();
    assert_eq!(
        serde_json::to_string(&a[0].moves).unwrap(),
        serde_json::to_string(&b[0].moves).unwrap()
    );
}
