//! The lean chosen along a whole pass (`lean: smooth`, the literature survey's item 3) against the
//! lean chosen point by point (`per_point`, as it was): on twisted blades with fillets at their
//! roots, where the per-point ladder flips between turned and upright from one point to the next,
//! the smooth lean swings A back and forth far less, cuts no more and gouges nothing.

use marcam::{Job, Mesh, Move, Toolpath};
use serde_json::{json, Value};

/// A hub (radius 4) along X from -26 to 0 with four blades from X -18 to -8, out to radius 10,
/// twisting `twist` degrees a mm along X and leaning `lean` degrees, each with a fillet of radius
/// `fillet` at its root.
pub fn twisted(twist: f64, lean: f64, fillet: f64) -> Mesh {
    let hub = marcam::job::Profile {
        points: vec![[-26.0, 4.0], [0.0, 4.0]],
        beyond_front: None,
    };
    let mut t = Mesh::revolve(&hub, 120).triangles;
    let (x0, x1, half): (f64, f64, f64) = (-18.0, -8.0, 0.6);
    let shear = lean.to_radians().tan();
    // the blade's section (v across it, r out from the axis), one side up, the other down
    let mut sec: Vec<[f64; 2]> = Vec::new();
    let arc = 6;
    sec.push([half + fillet, 3.8]);
    for k in 0..=arc {
        let th = std::f64::consts::FRAC_PI_2 * k as f64 / arc as f64;
        sec.push([
            half + fillet - fillet * th.sin(),
            4.0 + fillet - fillet * th.cos(),
        ]);
    }
    sec.push([half, 10.0]);
    let right = sec.clone();
    sec.extend(right.iter().rev().map(|p| [-p[0], p[1]]));
    let n = sec.len();
    let slices = ((x1 - x0) / 0.5).round() as usize;
    for b in 0..4 {
        let ring = |x: f64| -> Vec<[f64; 3]> {
            let ang = (b as f64 * 90.0 + twist * (x - x0)).to_radians();
            let (s, c) = ang.sin_cos();
            sec.iter()
                .map(|&[v, r]| {
                    let v = v + shear * r;
                    [x, r * c - v * s, r * s + v * c]
                })
                .collect()
        };
        for j in 0..slices {
            let xa = x0 + (x1 - x0) * j as f64 / slices as f64;
            let xb = x0 + (x1 - x0) * (j + 1) as f64 / slices as f64;
            let (a, bb) = (ring(xa), ring(xb));
            for i in 0..n {
                let k = (i + 1) % n;
                // (wound to face out)
                t.push([a[i], bb[k], a[k]]);
                t.push([a[i], bb[i], bb[k]]);
            }
            if j == 0 || j + 1 == slices {
                let r = if j == 0 { &a } else { &bb };
                let c = [r[0][0], 0.0, 0.0];
                let cen = r.iter().fold([0.0; 3], |m, p| {
                    [c[0], m[1] + p[1] / n as f64, m[2] + p[2] / n as f64]
                });
                for i in 0..n {
                    let k = (i + 1) % n;
                    if j == 0 {
                        t.push([cen, r[i], r[k]]);
                    } else {
                        t.push([cen, r[k], r[i]]);
                    }
                }
            }
        }
    }
    Mesh {
        triangles: t,
        faces: Vec::new(),
    }
}

fn job(op: Value) -> Job {
    Job::from_json(
        &json!({"schema_version": "0.1", "name": "t", "stock": {"radius": 11.0, "length": 40.0},
            "clearance": 3.0, "spindle_rpm": 12000, "part": {"mesh": {"file": "p.stl"}},
            "tools": [{"number": 1, "description": "2 mm", "kind": "ball", "diameter": 2.0, "flute_length": 30.0}],
            "programs": [{"name": "p", "title": "p", "operations": [op]}]})
        .to_string(),
    )
    .unwrap()
}

/// What a plan's numbers are.
#[derive(Debug, Clone, Copy, Default)]
pub struct Numbers {
    /// Moves in the program.
    pub moves: usize,
    /// Feed moves whose A turns back the other way from the one before (over 0.5 degrees each):
    /// the A axis swinging to and fro.
    pub reversals: usize,
    /// The largest turn of A in one feed move (degrees).
    pub max_da: f64,
    /// A's whole travel over the feed moves (degrees).
    pub a_travel: f64,
    /// The lean's (the axis's angle off the radius through the ball's centre) whole change over
    /// the feed moves (degrees): how much the tool rocks about the ball, the pass's own turn not
    /// counted.
    pub lean_travel: f64,
    /// The largest change of lean in one feed move (degrees).
    pub max_dlean: f64,
    /// The deepest gouge the check finds (mm).
    pub gouge: f64,
    /// Planning time (ms).
    pub ms: u128,
}

fn numbers(tps: &[Toolpath], gouge: f64, ms: u128) -> Numbers {
    let mut n = Numbers {
        moves: tps[0].moves.len(),
        gouge,
        ms,
        ..Numbers::default()
    };
    let mut a: Option<f64> = None;
    let mut last_d = 0.0f64;
    let mut lean: Option<f64> = None;
    for m in &tps[0].moves {
        // (the lean of a pose: its axis off the radius through the ball's centre)
        let here = match m {
            Move::Pose {
                tip,
                axis,
                feed: Some(_),
            } => {
                let c = [0, 1, 2].map(|k| tip[k] + axis[k]);
                Some((axis[2].atan2(axis[1]) - c[2].atan2(c[1])).to_degrees())
            }
            Move::Cut { .. } => Some(0.0),
            _ => None,
        };
        match (lean, here) {
            (Some(l0), Some(l1)) => {
                let d = (l1 - l0 + 540.0).rem_euclid(360.0) - 180.0;
                n.lean_travel += d.abs();
                n.max_dlean = n.max_dlean.max(d.abs());
            }
            _ => {}
        }
        lean = here;
        let (na, feed) = match m {
            Move::Pose { axis, feed, .. } => (
                marcam::kinematics::solve_a(*axis, a.unwrap_or(0.0)).unwrap(),
                feed.is_some(),
            ),
            Move::Cut { a: ca, .. } => (*ca, true),
            Move::Rapid { a: Some(ra), .. } => (*ra, false),
            _ => {
                continue;
            }
        };
        if let (Some(pa), true) = (a, feed) {
            let d = na - pa;
            n.max_da = n.max_da.max(d.abs());
            n.a_travel += d.abs();
            if d.abs() > 0.5 {
                if last_d * d < 0.0 {
                    n.reversals += 1;
                }
                last_d = d;
            }
        } else {
            last_d = 0.0;
        }
        a = Some(na);
    }
    n
}

/// The op planned, checked (no gouge, the posted program clean) and measured.
fn plan(op: Value, mesh: &Mesh) -> (Vec<Toolpath>, Numbers) {
    let j = job(op.clone());
    let t0 = std::time::Instant::now();
    let tps = marcam::plan_with_mesh(&j, Some(mesh)).unwrap();
    let ms = t0.elapsed().as_millis();
    let profile = marcam::profiles::builtin_machine("makera-z1-4axis").unwrap();
    for tp in &tps {
        let issues = marcam::verify_gcode(
            &marcam::post(tp, &profile.post),
            &marcam::limits_for(tp, &profile.post),
        );
        assert!(issues.is_empty(), "{op}: {} issues", issues.len());
    }
    let g = marcam::gouge_check(&j, &tps, Some(mesh)).unwrap();
    let mut worst = 0.0f64;
    for r in &g {
        assert!(r.max_depth < 0.01 && r.ops.is_empty(), "{op}: {r:?}");
        worst = worst.max(r.max_depth);
    }
    let n = numbers(&tps, worst, ms);
    (tps, n)
}

fn with(mut op: Value, extra: Value) -> Value {
    op.as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    op
}

/// The three ops that face the walls, each per point and smooth, on the twisted, filleted blades.
#[test]
fn the_smooth_lean_swings_a_less() {
    let mesh = twisted(2.0, 12.0, 0.5);
    let ops = [
        (
            "flowline sides",
            json!({"type": "rotary_flowline", "tool": 1, "x_range": [-17.0, -9.0],
                "stepover_mm": 0.4, "sample_mm": 0.25, "wall_height": 1.0, "span": "sector",
                "sides": "both", "fillet_pencil": false, "edge_wrap": false,
                "tolerance": 0.005, "feed": 375.0, "plunge_feed": 60.0}),
        ),
        (
            "wall",
            json!({"type": "rotary_wall", "tool": 1, "x_range": [-17.0, -9.0],
                "step_down": 0.6, "sample_mm": 0.25, "tolerance": 0.005, "feed": 375.0, "plunge_feed": 60.0}),
        ),
        (
            "adaptive finish",
            json!({"type": "rotary_adaptive_finish", "tool": 1, "x_range": [-17.0, -9.0],
                "finish": 0.3, "feed": 375.0, "plunge_feed": 60.0}),
        ),
    ];
    for (name, op) in ops {
        let (_, before) = plan(with(op.clone(), json!({"lean": "per_point"})), &mesh);
        let (_, after) = plan(with(op.clone(), json!({"lean": "smooth"})), &mesh);
        eprintln!("{name}: per point {before:?}\n{name}: smooth    {after:?}");
        assert!(
            after.reversals <= before.reversals,
            "{name}: {} reversals smooth, {} per point",
            after.reversals,
            before.reversals
        );
        assert!(
            after.lean_travel < before.lean_travel,
            "{name}: {after:?} {before:?}"
        );
    }
}

/// `per_point` is the lean as it was: the same moves as with no `lean` at all.
#[test]
fn per_point_is_as_it_was() {
    let mesh = twisted(1.5, 10.0, 1.0);
    let op = json!({"type": "rotary_wall", "tool": 1, "x_range": [-15.0, -11.0],
        "step_down": 1.0, "sample_mm": 0.25, "tolerance": 0.005, "feed": 375.0, "plunge_feed": 60.0});
    let j0 = job(op.clone());
    let j1 = job(with(op, json!({"lean": "per_point"})));
    let a = marcam::plan_with_mesh(&j0, Some(&mesh)).unwrap();
    let b = marcam::plan_with_mesh(&j1, Some(&mesh)).unwrap();
    assert_eq!(format!("{:?}", a[0].moves), format!("{:?}", b[0].moves));
}
