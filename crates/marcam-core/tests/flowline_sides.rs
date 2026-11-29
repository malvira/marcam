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

/// The triangles of `bladed` on blade `blade`'s sides: on its A+ and A- channel ends (see `left`),
/// its top and its two ends; none: the hub.
fn side_of(mesh: &Mesh, blade: usize, which: &[usize]) -> Vec<bool> {
    let n = mesh.triangles.len();
    let first = n - 4 * 12 + 12 * blade;
    (0..n)
        .map(|k| k >= first && k < first + 8 && which.contains(&((k - first) / 2)))
        .collect()
}

/// A blade's side (in `bladed`'s rings): its +Y face, its top, its -Y face.
const PLUS_Y: usize = 1;
const MINUS_Y: usize = 3;

fn distance(p: [f64; 3], t: &[[f64; 3]; 3]) -> f64 {
    // (sampled finely: the closest of the triangle's points)
    let mut best = f64::INFINITY;
    let dot = |a: [f64; 3], b: [f64; 3]| (0..3).map(|k| a[k] * b[k]).sum::<f64>();
    let sub = |a: [f64; 3], b: [f64; 3]| [0, 1, 2].map(|k| a[k] - b[k]);
    let (u, v, w) = (sub(t[1], t[0]), sub(t[2], t[0]), sub(p, t[0]));
    let (uu, uv, vv, wu, wv) = (dot(u, u), dot(u, v), dot(v, v), dot(w, u), dot(w, v));
    let det = uu * vv - uv * uv;
    if det > 1e-12 {
        let (s, r) = ((vv * wu - uv * wv) / det, (uu * wv - uv * wu) / det);
        if s >= 0.0 && r >= 0.0 && s + r <= 1.0 {
            let q = [0, 1, 2].map(|k| t[0][k] + s * u[k] + r * v[k]);
            best = dot(sub(p, q), sub(p, q)).sqrt();
        }
    }
    for k in 0..3 {
        let (a, b) = (t[k], t[(k + 1) % 3]);
        let e = sub(b, a);
        let s = (dot(sub(p, a), e) / dot(e, e).max(1e-12)).clamp(0.0, 1.0);
        let q = [0, 1, 2].map(|i| a[i] + s * e[i]);
        best = best.min(dot(sub(p, q), sub(p, q)).sqrt());
    }
    best
}

/// The ball's centres (part frame) at the end of every feed move (cuts and plunges' ends).
fn ball_centres(tps: &[Toolpath]) -> Vec<[f64; 3]> {
    tps[0]
        .moves
        .iter()
        .filter_map(|m| match m {
            Move::Pose {
                tip,
                axis,
                feed: Some(_),
            } => Some([0, 1, 2].map(|i| tip[i] + axis[i])),
            Move::Cut { x, r, a, .. } => {
                let (s, c) = (-a).to_radians().sin_cos();
                Some([*x, -(r + 1.0) * s, (r + 1.0) * c])
            }
            _ => None,
        })
        .collect()
}

/// How much further the picked triangles are from the ball, at most, than the rest of the part:
/// 0 where it only ever touches them.
fn strays(mesh: &Mesh, on: &[bool], tps: &[Toolpath]) -> f64 {
    ball_centres(tps)
        .iter()
        .map(|&c| {
            let near = |want: bool| {
                mesh.triangles
                    .iter()
                    .zip(on)
                    .filter(|(_, o)| **o == want)
                    .map(|(t, _)| distance(c, t))
                    .fold(f64::INFINITY, f64::min)
            };
            near(true) - near(false)
        })
        .fold(f64::NEG_INFINITY, f64::max)
}

fn picks(on: &[bool]) -> Value {
    json!([marcam::surface::painted_id(on)])
}

#[test]
fn only_the_picked_blade_side_is_finished() {
    for lean in [12.0, -12.0] {
        let mesh = bladed(lean);
        // (the blade at the top: the one `left` looks at)
        for (side, face) in [(0, MINUS_Y), (1, PLUS_Y)] {
            let on = side_of(&mesh, 0, &[face]);
            assert_eq!(on.iter().filter(|o| **o).count(), 2);
            for sides in ["both", if side == 0 { "plus" } else { "minus" }] {
                let tps = plan(json!({"sides": sides, "faces": picks(&on)}), &mesh);
                let all = plan(json!({"sides": sides}), &mesh);
                let (s, l) = (strays(&mesh, &on, &tps), left(&tps, lean));
                let n = [ball_centres(&tps).len(), ball_centres(&all).len()];
                eprintln!("{lean} {sides} {face}: strays {s:.4}, left {l:?}, points {n:?}");
                assert!(s < 0.02, "{s}");
                assert!(l[side] < 0.02, "{l:?}");
                assert!(l[1 - side] > 0.3, "{l:?}");
                assert!(n[0] > 200 && n[0] * 3 < n[1], "{n:?}");
            }
        }
        // the side the passes asked for never touch: said, and nothing cut
        let on = side_of(&mesh, 0, &[PLUS_Y]);
        let j = job(json!({"sides": "plus", "faces": picks(&on)}), "ball");
        let tps = marcam::plan_with_mesh(&j, Some(&mesh)).unwrap();
        let w = format!("{:?}", tps[0]);
        assert!(
            ball_centres(&tps).is_empty(),
            "{}",
            ball_centres(&tps).len()
        );
        assert!(w.contains("no pass touches the picked faces"), "{w}");
    }
}

#[test]
fn over_the_axis_only_the_picked_faces_are_finished() {
    let mesh = bladed(0.0);
    // the hub's floor: every channel's, and no blade
    let n = mesh.triangles.len() - 48;
    let hub: Vec<bool> = (0..mesh.triangles.len()).map(|k| k < n).collect();
    let tops = side_of(&mesh, 2, &[2]);
    for span in ["floor", "sector"] {
        let all = plan(json!({"span": span}), &mesh);
        let tps = plan(json!({"span": span, "faces": picks(&hub)}), &mesh);
        let s = strays(&mesh, &hub, &tps);
        let c = [ball_centres(&tps).len(), ball_centres(&all).len()];
        eprintln!("{span}: strays {s:.4}, points {c:?}");
        assert!(s < 0.02, "{s}");
        assert!(c[0] > 150 && c[0] <= c[1], "{c:?}");
        // (down and up again at the picks' edges only: in the air at the safe radius between)
        let rapid_low = tps[0]
            .moves
            .iter()
            .any(|m| matches!(m, Move::Rapid { r: Some(r), .. } if *r < 11.0));
        assert!(!rapid_low);
    }
    let tps = plan_some(json!({"span": "sector", "faces": picks(&tops)}), &mesh);
    let c = ball_centres(&tps).len();
    assert!(c > 5 && strays(&mesh, &tops, &tps) < 0.02, "{c}");
}

/// [`plan`] without its least number of moves (a blade's top is a few passes).
fn plan_some(extra: Value, mesh: &Mesh) -> Vec<Toolpath> {
    let j = job(extra, "ball");
    let tps = marcam::plan_with_mesh(&j, Some(mesh)).unwrap();
    for r in &marcam::gouge_check(&j, &tps, Some(mesh)).unwrap() {
        assert!(r.max_depth < 0.01 && r.ops.is_empty(), "{r:?}");
    }
    tps
}

#[test]
fn every_face_picked_is_every_face() {
    // all of the part picked: what is finished with nothing picked is finished
    let mesh = bladed(12.0);
    let on = vec![true; mesh.triangles.len()];
    let l = left(
        &plan(json!({"sides": "both", "faces": picks(&on)}), &mesh),
        12.0,
    );
    assert!(l[0] < 0.02 && l[1] < 0.02, "{l:?}");
    // none: not written, and the same moves
    let t = serde_json::to_string(&job(json!({"faces": []}), "ball")).unwrap();
    assert!(!t.contains("faces"), "{t}");
    let (p, q) = (
        plan(json!({"sides": "both"}), &mesh),
        plan(json!({"sides": "both", "faces": []}), &mesh),
    );
    assert_eq!(format!("{:?}", p[0].moves), format!("{:?}", q[0].moves));
    // a painting of another part: refused
    let j = job(json!({"sides": "both", "faces": picks(&[true; 7])}), "ball");
    assert!(marcam::plan_with_mesh(&j, Some(&mesh)).is_err());
}
