//! Rotary flowline on blade sides (Mar's impeller, cut: one side of each blade was fine, the
//! other, leaning over its channel, kept the terraces of the operation before): with `sides` the
//! tool goes off the axis, one side or both, and neither keeps more than a trace.

use marcam::{Job, Mesh, Move, Toolpath};
use serde_json::{json, Value};

/// A hub (radius 4) with four blades to radius 10 that lean by `lean` degrees (over the channel
/// on their A- side for a positive one).
fn bladed(lean: f64) -> Mesh {
    let hub = marcam::job::Profile {
        points: vec![[-26.0, 4.0], [0.0, 4.0]],
        beyond_front: None,
    };
    let mut t = Mesh::revolve(&hub, 120).triangles;
    let off = 10.0 * lean.to_radians().tan();
    for k in 0..4 {
        let (s, c) = (k as f64 * 90.0).to_radians().sin_cos();
        let p = |x: f64, y: f64, z: f64| [x, y * c - z * s, y * s + z * c];
        // (its root inside the hub)
        let ring = |x: f64| {
            [
                p(x, -0.6, 0.0),
                p(x, 0.6, 0.0),
                p(x, 0.6 + off, 10.0),
                p(x, -0.6 + off, 10.0),
            ]
        };
        let (a, b) = (ring(-18.0), ring(-8.0));
        for i in 0..4 {
            let j = (i + 1) % 4;
            t.push([a[i], a[j], b[j]]);
            t.push([a[i], b[j], b[i]]);
        }
        t.push([a[0], a[2], a[1]]);
        t.push([a[0], a[3], a[2]]);
        t.push([b[0], b[1], b[2]]);
        t.push([b[0], b[2], b[3]]);
    }
    Mesh {
        triangles: t,
        faces: Vec::new(),
    }
}

fn job(extra: Value, kind: &str) -> Job {
    let mut op = json!({"type": "rotary_flowline", "tool": 1, "x_range": [-17.0, -9.0],
        "stepover_mm": 0.25, "sample_mm": 0.25, "wall_height": 1.0, "span": "sector",
        "tolerance": 0.005, "feed": 375.0, "plunge_feed": 60.0});
    op.as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    Job::from_json(
        &json!({"schema_version": "0.1", "name": "t", "stock": {"radius": 11.0, "length": 40.0},
            "clearance": 3.0, "spindle_rpm": 12000, "part": {"mesh": {"file": "p.stl"}},
            "tools": [{"number": 1, "description": "2 mm", "kind": kind, "diameter": 2.0, "flute_length": 30.0}],
            "programs": [{"name": "p", "title": "p", "operations": [op]}]})
        .to_string(),
    )
    .unwrap()
}

fn plan(extra: Value, mesh: &Mesh) -> Vec<Toolpath> {
    let j = job(extra, "ball");
    let tps = marcam::plan_with_mesh(&j, Some(mesh)).unwrap();
    // nothing cut into the part
    let g = marcam::gouge_check(&j, &tps, Some(mesh)).unwrap();
    for r in &g {
        assert!(r.moves_checked > 100, "{r:?}");
        assert!(r.max_depth < 0.01 && r.ops.is_empty(), "{r:?}");
    }
    // nor between its moves, A turning as X, Y and Z go
    let od =
        marcam::dropcutter::OffsetDrop::new(mesh, marcam::dropcutter::Cutter::Ball { radius: 1.0 });
    let (mut at, mut a): (Option<[f64; 3]>, f64) = (None, 0.0);
    for m in &tps[0].moves {
        let Move::Pose { tip, axis, feed } = m else {
            at = None;
            continue;
        };
        let na = marcam::kinematics::solve_a(*axis, a).unwrap();
        let q = marcam::kinematics::to_machine(*tip, na);
        if let (Some(p), Some(_)) = (at, feed) {
            for k in 1..4 {
                let t = k as f64 / 4.0;
                let z = [0, 1, 2].map(|i| p[i] + (q[i] - p[i]) * t);
                let d = od.tip(z[0], a + (na - a) * t, z[1], 0.0) - z[2];
                assert!(d < 0.02, "{d} at {z:?}");
            }
        }
        (at, a) = (Some(q), na);
    }
    // and the simulated stock shows none (a pose that turns was taken at the A it ends at: 0.1
    // to 0.5 mm of gouges that were not there)
    let s = marcam::simulate_job(&j, &tps, Some(mesh), 0.1, 720, 0.02).unwrap();
    let d = &s.programs[0].2;
    assert!(d.max_gouge < 0.02 && d.gouge_cells == 0, "{d:?}");
    tps
}

/// What the ball (radius 1) leaves on a blade's A+ and A- side (round the axis the one way and the
/// other): the furthest it stays from a point of the faces between radius 5.5 and 9.
fn left(tps: &[Toolpath], lean: f64) -> [f64; 2] {
    let centres: Vec<[f64; 3]> = {
        let mut c: Vec<[f64; 3]> = Vec::new();
        let mut prev: Option<[f64; 3]> = None;
        for m in &tps[0].moves {
            let p = match m {
                Move::Pose {
                    tip,
                    axis,
                    feed: Some(_),
                } => [0, 1, 2].map(|i| tip[i] + axis[i]),
                Move::Cut { x, r, a, .. } => {
                    let (s, co) = (-a).to_radians().sin_cos();
                    [*x, -(r + 1.0) * s, (r + 1.0) * co]
                }
                _ => {
                    prev = None;
                    continue;
                }
            };
            if let Some(q) = prev {
                let d = (0..3).map(|i| (p[i] - q[i]).powi(2)).sum::<f64>().sqrt();
                let n = (d / 0.05).ceil().min(40.0) as usize;
                for k in 1..n {
                    let t = k as f64 / n as f64;
                    c.push([0, 1, 2].map(|i| q[i] + (p[i] - q[i]) * t));
                }
            }
            c.push(p);
            prev = Some(p);
        }
        c
    };
    let l = lean.to_radians();
    [1.0, -1.0].map(|side: f64| {
        // (the blade at the top: its faces' normals)
        let mut worst = 0.0f64;
        for ix in 0..5 {
            for iz in 0..15 {
                let x = -15.5 + 1.25 * ix as f64;
                let z = 5.5 + 3.5 * iz as f64 / 14.0;
                // the face on the -Y side (its channel's A+ end) or the +Y one
                let q = [x, -side * 0.6 + z * l.tan(), z];
                let n = [0.0, -side * l.cos(), side * l.sin()];
                // the surface as cut: along the normal from the point out to the nearest ball
                let out = centres
                    .iter()
                    .filter_map(|c| {
                        let d = [0, 1, 2].map(|i| c[i] - q[i]);
                        let along: f64 = (0..3).map(|i| d[i] * n[i]).sum();
                        let off2 = (0..3).map(|i| d[i] * d[i]).sum::<f64>() - along * along;
                        (off2 < 1.0 && along > 0.0).then(|| (along - (1.0 - off2).sqrt()).max(0.0))
                    })
                    .fold(1.0f64, f64::min);
                worst = worst.max(out);
            }
        }
        worst
    })
}

#[test]
fn both_sides_of_leaning_blades_are_finished() {
    for lean in [12.0, -12.0] {
        let mesh = bladed(lean);
        let over = left(&plan(json!({}), &mesh), lean);
        let both = left(&plan(json!({"sides": "both"}), &mesh), lean);
        let plus = left(&plan(json!({"sides": "plus"}), &mesh), lean);
        let minus = left(&plan(json!({"sides": "minus"}), &mesh), lean);
        eprintln!("{lean}: over the axis {over:?}, both {both:?}, plus {plus:?}, minus {minus:?}");
        // over the axis: the side that leans over keeps a lot
        assert!(over[0].max(over[1]) > 0.1, "{over:?}");
        assert!(both[0] < 0.02 && both[1] < 0.02, "{both:?}");
        assert!(plus[0] < 0.02 && plus[1] > 0.1, "{plus:?}");
        assert!(minus[1] < 0.02 && minus[0] > 0.1, "{minus:?}");
    }
}

#[test]
fn the_offset_typed_is_the_one_used() {
    let mesh = bladed(12.0);
    let tps = plan(json!({"sides": "both", "y_offset": 3.0}), &mesh);
    let (mut plus, mut minus, mut prev) = (0, 0, 0.0);
    for m in &tps[0].moves {
        if let Move::Pose {
            tip,
            axis,
            feed: Some(_),
        } = m
        {
            let a = marcam::kinematics::solve_a(*axis, prev).unwrap();
            prev = a;
            let y = marcam::kinematics::to_machine(*tip, a)[1];
            assert!((y.abs() - 3.0).abs() < 1e-6, "{y}");
            if y > 0.0 {
                plus += 1
            } else {
                minus += 1
            }
        }
    }
    assert!(plus > 500 && minus > 500, "{plus} {minus}");
    // the program ends over the axis, at the safe height
    let Some(Move::Rapid { r: Some(r), .. }) = tps[0]
        .moves
        .iter()
        .rev()
        .find(|m| matches!(m, Move::Rapid { r: Some(_), .. }))
    else {
        panic!("no rapid at the end")
    };
    assert!(*r > 11.0, "{r}");
}

#[test]
fn a_flat_tool_and_an_offset_past_the_part_are_refused() {
    let mesh = bladed(12.0);
    let e = marcam::plan_with_mesh(&job(json!({"sides": "both"}), "flat"), Some(&mesh));
    assert!(e.unwrap_err().to_string().contains("ball"));
    let e = marcam::plan_with_mesh(
        &job(json!({"sides": "both", "y_offset": 30.0}), "ball"),
        Some(&mesh),
    );
    assert!(e.unwrap_err().to_string().contains("Y offset"));
}

#[test]
fn without_sides_it_is_as_it_was() {
    let mesh = bladed(12.0);
    let tps = plan(json!({"sides": "over_axis"}), &mesh);
    assert!(!tps[0].moves.iter().any(|m| matches!(m, Move::Pose { .. })));
    // (and is not written in the project)
    let j = job(json!({}), "ball");
    let t = serde_json::to_string(&j).unwrap();
    assert!(!t.contains("sides") && !t.contains("y_offset"), "{t}");
}
