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
    leaning(twist, [lean, lean], fillet)
}

/// [`twisted`] with the lean going from `lean[0]` at the blades' front (X -18) to `lean[1]` at
/// their back (X -8).
pub fn leaning(twist: f64, lean: [f64; 2], fillet: f64) -> Mesh {
    bladed(4, twist, lean, fillet)
}

/// [`leaning`] with `count` blades.
pub fn bladed(count: usize, twist: f64, lean: [f64; 2], fillet: f64) -> Mesh {
    let hub = marcam::job::Profile {
        points: vec![[-26.0, 4.0], [0.0, 4.0]],
        beyond_front: None,
    };
    let mut t = Mesh::revolve(&hub, 120).triangles;
    let (x0, x1, half): (f64, f64, f64) = (-18.0, -8.0, 0.6);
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
    for b in 0..count {
        let ring = |x: f64| -> Vec<[f64; 3]> {
            let ang = (b as f64 * 360.0 / count as f64 + twist * (x - x0)).to_radians();
            let (s, c) = ang.sin_cos();
            let shear = (lean[0] + (lean[1] - lean[0]) * (x - x0) / (x1 - x0))
                .to_radians()
                .tan();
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
#[allow(dead_code)] // (the gouge and the time: only printed)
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
        if let (Some(l0), Some(l1)) = (lean, here) {
            let d = (l1 - l0 + 540.0).rem_euclid(360.0) - 180.0;
            n.lean_travel += d.abs();
            n.max_dlean = n.max_dlean.max(d.abs());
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

/// The ball's centres along the program (radius `r`), a point at most `step` apart.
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
            Move::Cut { x, r: rr, a, .. } => {
                let (s, co) = (-a).to_radians().sin_cos();
                [*x, -(rr + r) * s, (rr + r) * co]
            }
            _ => {
                prev = None;
                continue;
            }
        };
        if let Some(q) = prev {
            let d = (0..3).map(|i| (p[i] - q[i]).powi(2)).sum::<f64>().sqrt();
            let n = (d / step).ceil().min(200.0) as usize;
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

/// What is left on the blades' sides between radius 6 and 9.5 and X `x`: each side face's
/// triangles' middles, the nearest ball (radius `r`) from each; the worst (mm) and the share of
/// points with over 0.05 left.
fn left_on_sides(mesh: &Mesh, tps: &[Toolpath], r: f64, x: [f64; 2]) -> (f64, f64) {
    let cs = centres(tps, r, 0.05);
    let cell = 0.5;
    let key = |p: [f64; 3]| [0, 1, 2].map(|i| (p[i] / cell).floor() as i64);
    let mut grid: std::collections::HashMap<[i64; 3], Vec<usize>> = Default::default();
    for (i, &c) in cs.iter().enumerate() {
        grid.entry(key(c)).or_default().push(i);
    }
    let (mut worst, mut over, mut n) = (0.0f64, 0usize, 0usize);
    for t in &mesh.triangles {
        let m = [0, 1, 2].map(|i| (t[0][i] + t[1][i] + t[2][i]) / 3.0);
        let rad = m[1].hypot(m[2]);
        if !(6.0..=9.5).contains(&rad) || m[0] < x[0] || m[0] > x[1] {
            continue;
        }
        let u = [0, 1, 2].map(|i| t[1][i] - t[0][i]);
        let v = [0, 1, 2].map(|i| t[2][i] - t[0][i]);
        let nn = [
            u[1] * v[2] - u[2] * v[1],
            u[2] * v[0] - u[0] * v[2],
            u[0] * v[1] - u[1] * v[0],
        ];
        let l = (nn[0] * nn[0] + nn[1] * nn[1] + nn[2] * nn[2]).sqrt();
        if l < 1e-12 {
            continue;
        }
        // (a side: its normal round the axis, not out along the radius)
        let round = (nn[2] * m[1] - nn[1] * m[2]) / (l * rad);
        if round.abs() < 0.6 {
            continue;
        }
        n += 1;
        let k = key(m);
        let reach = (r / cell).ceil() as i64 + 2;
        let mut best = f64::INFINITY;
        for dx in -reach..=reach {
            for dy in -reach..=reach {
                for dz in -reach..=reach {
                    if let Some(v) = grid.get(&[k[0] + dx, k[1] + dy, k[2] + dz]) {
                        for &i in v {
                            let c = cs[i];
                            let d = (0..3).map(|j| (c[j] - m[j]).powi(2)).sum::<f64>().sqrt();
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
    (worst, over as f64 / n.max(1) as f64)
}

/// (Survey item 4) blades leaning more at one end, the tool upright (Face the walls off): one Y
/// for each side, the one the most leaning stretch needs, all along; a Y for each stretch of X
/// leaves no more on their sides, nothing gouged, with A turning less to reach them. (With Face the
/// walls on, the poses already turn Y along the passes, Y = rho sin(lean): the seed matters little.)
#[test]
fn a_y_for_each_stretch_reaches_more() {
    let mesh = leaning(1.0, [0.0, 28.0], 0.5);
    let op = json!({"type": "rotary_flowline", "tool": 1, "x_range": [-17.0, -9.0],
        "stepover_mm": 0.3, "sample_mm": 0.25, "wall_height": 1.0, "span": "sector",
        "sides": "both", "fillet_pencil": false, "edge_wrap": false, "follow_walls": false,
        "tolerance": 0.005, "feed": 375.0, "plunge_feed": 60.0});
    let (one, a) = plan(with(op.clone(), json!({"side_y": "one"})), &mesh);
    let (per_x, b) = plan(with(op, json!({"side_y": "per_x"})), &mesh);
    let (l1, s1) = left_on_sides(&mesh, &one, 1.0, [-17.0, -9.0]);
    let (l2, s2) = left_on_sides(&mesh, &per_x, 1.0, [-17.0, -9.0]);
    eprintln!(
        "one Y: {a:?} left {l1:.3} mm, {:.1}% over 0.05
per X: {b:?} left {l2:.3} mm, {:.1}% over 0.05",
        100.0 * s1,
        100.0 * s2
    );
    assert!(l2 <= l1 + 1e-3 && s2 <= s1 + 1e-9, "{l2} {s2}, {l1} {s1}");
    assert!(b.a_travel < a.a_travel && b.moves < a.moves, "{b:?} {a:?}");
}

/// A square bar 10 mm across, along X from -20 to 0.
fn square_bar() -> Mesh {
    let (x0, x1, h) = (-20.0, 0.0, 5.0);
    let c = |i: usize| -> [f64; 3] {
        [
            if i & 1 == 0 { x0 } else { x1 },
            if i & 2 == 0 { -h } else { h },
            if i & 4 == 0 { -h } else { h },
        ]
    };
    // (each face's corners in order round it, facing out)
    let faces = [
        [0, 4, 6, 2],
        [1, 3, 7, 5],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 2, 3, 1],
        [4, 5, 7, 6],
    ];
    let mut t = Vec::new();
    for f in faces {
        t.push([c(f[0]), c(f[1]), c(f[2])]);
        t.push([c(f[0]), c(f[2]), c(f[3])]);
    }
    Mesh {
        triangles: t,
        faces: Vec::new(),
    }
}

/// (Survey item 10) two turned poses, the ball on the middle of one flat of a square bar and then
/// the next: each pose clear, but the move between them, A turning 90 degrees, takes the tool
/// through the corner. The check of the poses where they end sees nothing; the check between
/// them, in 1 degree steps, sees the tool 2 mm into the corner.
#[test]
fn the_check_between_poses_sees_a_cut_corner() {
    let mesh = square_bar();
    let op = json!({"type": "rotary_wall", "tool": 1, "x_range": [-15.0, -5.0],
        "step_down": 1.0, "sample_mm": 0.5, "tolerance": 0.01, "feed": 375.0, "plunge_feed": 60.0});
    let depth = |check: &str| {
        let j = job(with(op.clone(), json!({"pose_check": check})));
        let mut tps = marcam::plan_with_mesh(&j, Some(&mesh)).unwrap();
        let feed = Some(375.0);
        tps[0].moves = vec![
            Move::Operation {
                id: 0,
                kind: "rotary_wall".into(),
                arcs: None,
                cycle: None,
                verbatim: None,
                verbatim_at: None,
                on_stock_from: None,
            },
            Move::ToolChange {
                tool: 1,
                rpm: 12000,
            },
            Move::Pose {
                tip: [-10.0, 0.0, 5.0],
                axis: [0.0, 0.0, 1.0],
                feed,
            },
            Move::Pose {
                tip: [-10.0, 5.0, 0.0],
                axis: [0.0, 1.0, 0.0],
                feed,
            },
        ];
        let g = marcam::gouge_check(&j, &tps, Some(&mesh)).unwrap();
        g[0].max_depth
    };
    let (ends, between) = (depth("ends"), depth("between"));
    eprintln!("ends {ends:.3} mm, between {between:.3} mm");
    assert!(ends < 0.01, "{ends}");
    assert!(between > 1.5, "{between}");
}

/// (Survey item 10) the twisted blades' passes facing the walls, per point and smooth: what the
/// check between poses finds that the one at their ends does not.
#[test]
fn between_poses_on_twisted_blades() {
    let mesh = twisted(2.0, 12.0, 0.5);
    let ops = [
        json!({"type": "rotary_flowline", "tool": 1, "x_range": [-17.0, -9.0],
            "stepover_mm": 0.4, "sample_mm": 0.25, "wall_height": 1.0, "span": "sector",
            "sides": "both", "fillet_pencil": false, "edge_wrap": false,
            "tolerance": 0.005, "feed": 375.0, "plunge_feed": 60.0}),
        json!({"type": "rotary_wall", "tool": 1, "x_range": [-17.0, -9.0],
            "step_down": 0.6, "sample_mm": 0.25, "tolerance": 0.005, "feed": 375.0, "plunge_feed": 60.0}),
    ];
    for op in ops {
        for lean in ["per_point", "smooth"] {
            let base = with(op.clone(), json!({"lean": lean}));
            let tps = marcam::plan_with_mesh(&job(base.clone()), Some(&mesh)).unwrap();
            let check = |c: &str| {
                let j = job(with(base.clone(), json!({"pose_check": c})));
                let g = marcam::gouge_check(&j, &tps, Some(&mesh)).unwrap();
                (g[0].max_depth, g[0].moves_checked)
            };
            let (ends, between) = (check("ends"), check("between"));
            eprintln!("{} {lean}: ends {ends:?}, between {between:?}", op["type"]);
            assert!(between.0 >= ends.0 - 1e-9 && between.1 == ends.1);
        }
    }
}
