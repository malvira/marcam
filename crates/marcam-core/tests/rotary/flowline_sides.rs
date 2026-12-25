//! Rotary flowline on blade sides (Mar's impeller, cut: one side of each blade was fine, the
//! other, leaning over its channel, kept the terraces of the operation before): with `sides` the
//! tool goes off the axis, one side or both, and neither keeps more than a trace.

use marcam::{Job, Mesh, Move, Toolpath};
use serde_json::{json, Value};

/// A hub (radius 4) with four blades to radius 10 that lean by `lean` degrees (over the channel
/// on their A- side for a positive one).
fn bladed(lean: f64) -> Mesh {
    blades_over(lean, -18.0, -8.0)
}

/// [`bladed`] with its blades from `x0` to `x1`.
fn blades_over(lean: f64, x0: f64, x1: f64) -> Mesh {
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
        let (a, b) = (ring(x0), ring(x1));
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

/// The posted program's verifier issues (the Z1's 4th axis): none.
fn verified(tps: &[Toolpath]) {
    let profile = marcam::profiles::builtin_machine("makera-z1-4axis").unwrap();
    for tp in tps {
        let issues = marcam::verify_gcode(
            &marcam::post(tp, &profile.post),
            &marcam::limits_for(tp, &profile.post),
        );
        assert!(
            issues.is_empty(),
            "{} issues: {:?}",
            issues.len(),
            issues
                .iter()
                .take(8)
                .map(|i| i.to_string())
                .collect::<Vec<_>>()
        );
    }
}

fn plan(extra: Value, mesh: &Mesh) -> Vec<Toolpath> {
    let j = job(extra, "ball");
    let tps = marcam::plan_with_mesh(&j, Some(mesh)).unwrap();
    verified(&tps);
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
    // (Face the walls off: one Y for each side, the one typed; on, Y varies from it)
    let tps = plan(
        json!({"sides": "both", "y_offset": 3.0, "follow_walls": false}),
        &mesh,
    );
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

/// (2026-12-19) The lead-ins are from 0.2 to 10 mm, on blade sides and over the axis alike.
#[test]
fn a_lead_in_out_of_range_is_refused() {
    let mesh = bladed(12.0);
    for sides in ["both", "over_axis"] {
        for (name, v) in [
            ("lead_in_mm", 0.0),
            ("lead_in_mm", -1.0),
            ("lead_in_mm", 0.19),
            ("lead_in_mm", 10.5),
            ("pencil_lead_in_mm", 0.0),
            ("pencil_lead_in_mm", -0.5),
            ("pencil_lead_in_mm", 1e9),
        ] {
            let mut extra = json!({"sides": sides});
            extra[name] = json!(v);
            let e = marcam::plan_with_mesh(&job(extra, "ball"), Some(&mesh));
            let e = e.expect_err(&format!("{sides} {name} {v}")).to_string();
            assert!(e.contains(name), "{e}");
        }
        // (the ends of the range plan)
        for v in [0.2, 10.0] {
            let extra = json!({"sides": sides, "lead_in_mm": v, "pencil_lead_in_mm": v});
            marcam::plan_with_mesh(&job(extra, "ball"), Some(&mesh)).expect("planned");
        }
    }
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
/// 0 where it only ever touches them. (A ball touching nothing, on a link lifted off the picks
/// between passes, finishes nothing: 0.)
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
            let (p, q) = (near(true), near(false));
            if p.min(q) > 1.01 {
                0.0
            } else {
                p - q
            }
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

/// The angle (degrees) between the tool and each blade face it cuts (its normal), at every feed
/// pose of the passes whose ball (radius 1) touches a face of `bladed(lean)`.
fn face_angles(tps: &[Toolpath], lean: f64) -> Vec<f64> {
    let l = lean.to_radians();
    let mut out = Vec::new();
    for m in &tps[0].moves {
        let Move::Pose {
            tip,
            axis,
            feed: Some(_),
        } = m
        else {
            continue;
        };
        let c = [0, 1, 2].map(|i| tip[i] + axis[i]);
        for k in 0..4 {
            // (the blade turned back to the top: its faces as in `left`)
            let (s, co) = (-(k as f64) * 90.0_f64).to_radians().sin_cos();
            let q = [c[0], c[1] * co - c[2] * s, c[1] * s + c[2] * co];
            let ax = [
                axis[0],
                axis[1] * co - axis[2] * s,
                axis[1] * s + axis[2] * co,
            ];
            if q[0] < -18.0 || q[0] > -8.0 || q[2] < 4.5 || q[2] > 10.0 {
                continue;
            }
            for side in [1.0, -1.0] {
                let n = [0.0, -side * l.cos(), side * l.sin()];
                // (a point of the face, and the centre's distance off it along its normal)
                let p0 = [q[0], -side * 0.6, 0.0];
                let d: f64 = (0..3).map(|i| (q[i] - p0[i]) * n[i]).sum();
                if (d - 1.0).abs() < 0.02 {
                    let cos: f64 = (0..3).map(|i| ax[i] * n[i]).sum();
                    out.push(cos.clamp(-1.0, 1.0).acos().to_degrees());
                }
            }
        }
    }
    out
}

/// (Mar: "a huge improvement to flowline": the fin walls, finished with one Y a side, were weak) Y
/// varies along the passes: the tool turned to face each point of a blade's face but for 15
/// degrees, where it stood side-on to it with one Y (the ball cutting with its side, the passes'
/// scallops across the face): clean of the part, as much left as before or less.
#[test]
fn the_passes_turn_to_face_the_walls() {
    for lean in [12.0, -12.0] {
        let mesh = bladed(lean);
        let fixed = plan(json!({"sides": "both", "follow_walls": false}), &mesh);
        let follow = plan(json!({"sides": "both"}), &mesh);
        let stats = |a: &[f64]| {
            let side_on = a.iter().filter(|&&x| x > 60.0).count() as f64 / a.len().max(1) as f64;
            let mean = a.iter().sum::<f64>() / a.len().max(1) as f64;
            let tip = a.iter().filter(|&&x| x < 5.0).count();
            (a.len(), side_on, mean, tip)
        };
        let (f, v) = (face_angles(&fixed, lean), face_angles(&follow, lean));
        let (lf, lv) = (left(&fixed, lean), left(&follow, lean));
        let ys = |tps: &[Toolpath]| {
            let mut prev = 0.0;
            let mut ys: Vec<f64> = Vec::new();
            for m in &tps[0].moves {
                if let Move::Pose {
                    tip,
                    axis,
                    feed: Some(_),
                } = m
                {
                    prev = marcam::kinematics::solve_a(*axis, prev).unwrap();
                    ys.push(marcam::kinematics::to_machine(*tip, prev)[1].abs());
                }
            }
            ys.sort_by(f64::total_cmp);
            (ys[0], ys[ys.len() / 2], ys[ys.len() - 1])
        };
        eprintln!(
            "{lean}: one Y {:?} {:?} left {lf:?}; following {:?} {:?} left {lv:?}",
            stats(&f),
            ys(&fixed),
            stats(&v),
            ys(&follow)
        );
        let (sf, sv) = (stats(&f), stats(&v));
        assert!(sv.0 > 500, "{sv:?}");
        assert!(
            sv.2 < sf.2 - 15.0,
            "mean angle {:.1} following, {:.1} with one Y",
            sv.2,
            sf.2
        );
        assert!(
            sv.1 < 0.5 * sf.1,
            "side-on {:.2} following, {:.2} with one Y",
            sv.1,
            sf.1
        );
        assert_eq!(sv.3, 0, "on its tip");
        assert!(lv[0] < 0.02 && lv[1] < 0.02, "{lv:?}");
    }
}

/// (Mar's #14: the same for wall finishing) the leaning blades' faces finished with waterlines:
/// with "Face the walls" the tool turns to face them along the passes (from over the axis, and from
/// a Y offset typed), where it met them side-on; clean of the part, its stock to the end; no more
/// left on either face (over the axis, the face the blade leans over now reached too).
#[test]
fn wall_finishing_turns_to_face_the_walls() {
    for lean in [12.0, -12.0] {
        let mesh = bladed(lean);
        let wall = |extra: Value| {
            let mut op = json!({"type": "rotary_wall", "tool": 1, "x_range": [-17.0, -9.0],
                "step_down": 0.5, "sample_mm": 0.25, "tolerance": 0.005, "feed": 375.0, "plunge_feed": 60.0});
            op.as_object_mut()
                .unwrap()
                .extend(extra.as_object().unwrap().clone());
            let j = Job::from_json(
                &json!({"schema_version": "0.1", "name": "t", "stock": {"radius": 11.0, "length": 40.0},
                    "clearance": 3.0, "spindle_rpm": 12000, "part": {"mesh": {"file": "p.stl"}},
                    "tools": [{"number": 1, "description": "2 mm", "kind": "ball", "diameter": 2.0, "flute_length": 30.0}],
                    "programs": [{"name": "p", "title": "p", "operations": [op]}]})
                .to_string(),
            )
            .unwrap();
            let t0 = std::time::Instant::now();
            let tps = marcam::plan_with_mesh(&j, Some(&mesh)).unwrap();
            let ms = t0.elapsed().as_millis();
            verified(&tps);
            let g = marcam::gouge_check(&j, &tps, Some(&mesh)).unwrap();
            for r in &g {
                assert!(r.max_depth < 0.01 && r.ops.is_empty(), "{extra}: {r:?}");
            }
            let s = marcam::simulate_job(&j, &tps, Some(&mesh), 0.1, 720, 0.02).unwrap();
            let d = &s.programs[0].2;
            assert!(d.max_gouge < 0.02 && d.gouge_cells == 0, "{extra}: {d:?}");
            (tps, ms)
        };
        let mean = |a: &[f64]| a.iter().sum::<f64>() / a.len().max(1) as f64;
        for y in [0.0, 1.5] {
            let (fixed, t0) = wall(json!({"y_offset": y, "follow_walls": false}));
            let (follow, t1) = wall(json!({"y_offset": y}));
            let (f, v) = (face_angles(&fixed, lean), face_angles(&follow, lean));
            eprintln!(
                "{lean} y {y}: fixed {} poses, mean {:.1} deg ({t0} ms); following {} poses, mean {:.1} deg, {} under 5 ({t1} ms)",
                f.len(),
                mean(&f),
                v.len(),
                mean(&v),
                v.iter().filter(|&&a| a < 5.0).count()
            );
            let (lf, lv) = (left(&fixed, lean), left(&follow, lean));
            eprintln!("  left: fixed {lf:?}, following {lv:?}");
            assert!(
                lv[0] <= lf[0] + 1e-3 && lv[1] <= lf[1] + 1e-3,
                "{lf:?} {lv:?}"
            );
            assert!(v.len() > 300, "{}", v.len());
            assert!(
                mean(&v) < mean(&f) - 15.0 || f.is_empty(),
                "{} {}",
                mean(&v),
                mean(&f)
            );
            assert!(v.iter().all(|&a| a > 5.0));
        }
    }
}

/// The first program's moves as poses: the tool off the axis as the post writes it, the upright
/// cuts over the axis as poses too.
fn posed(tps: &[Toolpath]) -> Vec<Toolpath> {
    let mut t = tps[0].clone();
    t.moves = marcam::post::offset_poses(&t.moves, None)
        .into_iter()
        .map(|m| match m {
            Move::Cut { x, r, a, feed, .. } => Move::Pose {
                tip: marcam::kinematics::to_part([x, 0.0, r], a),
                axis: marcam::kinematics::to_part([0.0, 0.0, 1.0], a),
                feed: Some(feed),
            },
            m => m,
        })
        .collect();
    vec![t]
}

/// (Mar: rotary adaptive finishing, Y beyond the ball's radius on steep walls) its steep levels
/// turn to face the walls as the flowline's and the wall finish's passes do: no more left, the
/// tool much nearer square to the faces, nothing gouged.
#[test]
fn adaptive_finish_turns_to_face_the_walls() {
    for lean in [12.0, -12.0] {
        let mesh = bladed(lean);
        let fin = |extra: Value| {
            let mut op = json!({"type": "rotary_adaptive_finish", "tool": 1, "x_range": [-17.0, -9.0],
                "finish": 0.3, "feed": 375.0, "plunge_feed": 60.0});
            op.as_object_mut()
                .unwrap()
                .extend(extra.as_object().unwrap().clone());
            let j = Job::from_json(
                &json!({"schema_version": "0.1", "name": "t", "stock": {"radius": 11.0, "length": 40.0},
                    "clearance": 3.0, "spindle_rpm": 12000, "part": {"mesh": {"file": "p.stl"}},
                    "tools": [{"number": 1, "description": "2 mm", "kind": "ball", "diameter": 2.0, "flute_length": 30.0}],
                    "programs": [{"name": "p", "title": "p", "operations": [op]}]})
                .to_string(),
            )
            .unwrap();
            let t0 = std::time::Instant::now();
            let tps = marcam::plan_with_mesh(&j, Some(&mesh)).unwrap();
            let ms = t0.elapsed().as_millis();
            let g = marcam::gouge_check(&j, &tps, Some(&mesh)).unwrap();
            for r in &g {
                assert!(r.max_depth < 0.01 && r.ops.is_empty(), "{extra}: {r:?}");
            }
            let s = marcam::simulate_job(&j, &tps, Some(&mesh), 0.1, 720, 0.02).unwrap();
            let d = &s.programs[0].2;
            assert!(d.max_gouge < 0.02 && d.gouge_cells == 0, "{extra}: {d:?}");
            (posed(&tps), ms)
        };
        let mean = |a: &[f64]| a.iter().sum::<f64>() / a.len().max(1) as f64;
        let (fixed, t0) = fin(json!({"follow_walls": false}));
        let (follow, t1) = fin(json!({}));
        let (f, v) = (face_angles(&fixed, lean), face_angles(&follow, lean));
        let (lf, lv) = (left(&fixed, lean), left(&follow, lean));
        eprintln!(
            "{lean}: fixed {} poses, mean {:.1} deg, left {lf:?} ({t0} ms); following {} poses, mean {:.1} deg, {} under 5, left {lv:?} ({t1} ms)",
            f.len(),
            mean(&f),
            v.len(),
            mean(&v),
            v.iter().filter(|&&a| a < 5.0).count()
        );
        assert!(
            lv[0] <= lf[0] + 1e-3 && lv[1] <= lf[1] + 1e-3,
            "{lf:?} {lv:?}"
        );
        assert!(v.len() > 100, "{}", v.len());
        assert!(mean(&v) < mean(&f) - 15.0, "{} {}", mean(&v), mean(&f));
    }
}

/// How much each side's corner keeps (mm, the worst along it): from the corner where a blade's
/// face meets the hub out to the nearest ball (a 2 mm ball in a square corner leaves 0.414).
fn corner_left(tps: &[Toolpath], lean: f64) -> [f64; 2] {
    let centres = swept_centres(tps);
    [1.0, -1.0].map(|side: f64| {
        let mut worst = 0.0f64;
        for ix in 0..25 {
            let x = -15.5 + 0.25 * ix as f64;
            for k in 0..4 {
                // (the blade turned to the top, as in `left`: its root's corner with the hub)
                let (s, co) = ((k as f64) * 90.0_f64).to_radians().sin_cos();
                // (the face's line at the hub's radius: it leans by `lean` from the root)
                let mut y0 = -side * 0.6;
                let mut z0 = 4.0;
                for _ in 0..4 {
                    y0 = -side * 0.6 + z0 * lean.to_radians().tan();
                    z0 = (16.0 - y0 * y0).sqrt();
                }
                let q = [x, y0 * co - z0 * s, y0 * s + z0 * co];
                let near = centres
                    .iter()
                    .map(|c| (0..3).map(|i| (c[i] - q[i]).powi(2)).sum::<f64>().sqrt() - 1.0)
                    .fold(f64::INFINITY, f64::min);
                worst = worst.max(near);
            }
        }
        worst
    })
}

/// (Mar's #16) the fillet pencil pass: once the passes across a blade's side are done, one along
/// its foot, turned to face the corner (A and Y together). Where a blade leans, the passes left
/// 0.33 mm in its corners with the hub (a square one keeps 0.27 to 0.30 with the 2 mm ball on this
/// hub at best); the pencil pass takes it to 0.28, and a square one is no worse. Nothing cut into the part (`plan`).
#[test]
fn the_fillet_pencil_pass_cleans_the_corners() {
    for lean in [0.0, 12.0, -12.0] {
        let mesh = bladed(lean);
        let off = corner_left(
            &plan(json!({"sides": "both", "fillet_pencil": false}), &mesh),
            lean,
        );
        let on = corner_left(&plan(json!({"sides": "both"}), &mesh), lean);
        eprintln!("{lean}: corner left without {off:?}, with {on:?}");
        for k in 0..2 {
            assert!(on[k] <= off[k] + 1e-4, "{lean}: {off:?} {on:?}");
            if lean != 0.0 {
                assert!(on[k] < 0.29, "{lean}: {on:?}");
                assert!(on[k] < off[k] - 0.03, "{lean}: {off:?} {on:?}");
            }
        }
    }
}

/// [`plan`] round the blades' ends: what the ball goes into the part checked as it is, how far its
/// centre comes nearer the faces than its radius (a ball beside an end's face, its drop is the
/// blade's top: `plan`'s checks see the blade's height there for a graze).
fn plan_ends(extra: Value, mesh: &Mesh) -> Vec<Toolpath> {
    let j = job(extra, "ball");
    let tps = marcam::plan_with_mesh(&j, Some(mesh)).unwrap();
    verified(&tps);
    let mut worst = (0.0f64, [0.0; 3]);
    for c in swept_centres(&tps) {
        let d = mesh
            .triangles
            .iter()
            .map(|t| distance(c, t))
            .fold(f64::INFINITY, f64::min);
        if 1.0 - d > worst.0 {
            worst = (1.0 - d, c);
        }
    }
    assert!(worst.0 < 0.01, "{worst:?}");
    tps
}

/// The posed moves' ball centres (radius 1), every 0.02 mm along the feed moves.
fn swept_centres(tps: &[Toolpath]) -> Vec<[f64; 3]> {
    let mut centres: Vec<[f64; 3]> = Vec::new();
    let mut prev: Option<[f64; 3]> = None;
    for m in &tps[0].moves {
        let p = match m {
            Move::Pose {
                tip,
                axis,
                feed: Some(_),
            } => [0, 1, 2].map(|i| tip[i] + axis[i]),
            _ => {
                prev = None;
                continue;
            }
        };
        if let Some(q) = prev {
            let d = (0..3).map(|i| (p[i] - q[i]).powi(2)).sum::<f64>().sqrt();
            let n = (d / 0.02).ceil().min(200.0) as usize;
            for k in 1..n {
                let t = k as f64 / n as f64;
                centres.push([0, 1, 2].map(|i| q[i] + (p[i] - q[i]) * t));
            }
        }
        centres.push(p);
        prev = Some(p);
    }
    centres
}

/// What the ball (radius 1) leaves on the blades' ends (`bladed`, square: at X -18 and -8): the
/// furthest it stays from a point of their edges with the sides and of the end faces' middles,
/// between radius 6 and 9.
fn edge_left(tps: &[Toolpath], lean: f64) -> f64 {
    let centres = swept_centres(tps);
    let off = lean.to_radians().tan();
    let mut worst = 0.0f64;
    for x in [-18.0, -8.0] {
        for iz in 0..13 {
            let z = 6.0 + 0.25 * iz as f64;
            for y in [-0.6, 0.0, 0.6] {
                for k in 0..4 {
                    let (s, co) = ((k as f64) * 90.0_f64).to_radians().sin_cos();
                    let y = y + off * z;
                    let q = [x, y * co - z * s, y * s + z * co];
                    let near = centres
                        .iter()
                        .map(|c| (0..3).map(|i| (c[i] - q[i]).powi(2)).sum::<f64>().sqrt() - 1.0)
                        .fold(f64::INFINITY, f64::min);
                    worst = worst.max(near);
                }
            }
        }
    }
    worst
}

/// (Mar's #17) round the blades' ends, their leading and trailing edges in the X range: the ball
/// left 0.35 to 0.38 mm off them, the passes along the sides stepping where the blades end; the
/// wrap leaves 0.03 at most. Nothing cut into the part (`plan_ends`).
#[test]
fn the_blade_edges_are_wrapped() {
    for lean in [0.0, 12.0] {
        let mesh = bladed(lean);
        let on = json!({"sides": "both", "x_range": [-19.9, -6.1], "stepover_mm": 0.5});
        let mut off = on.clone();
        off["edge_wrap"] = json!(false);
        let (off, on) = (
            edge_left(&plan_ends(off, &mesh), lean),
            edge_left(&plan_ends(on, &mesh), lean),
        );
        eprintln!("{lean}: edge left without {off:.4}, with {on:.4}");
        assert!(off > 0.3 && on < 0.05, "{lean}: {off} {on}");
    }
}

/// The pencil passes and the edge-wrap levels are told from the regular passes in the toolpath's
/// own data (`passes`: a report reads it, `marcam coverage`'s pass spacing by kind), and the
/// comments the planner marks them with are not in the path: each option adds its own moves,
/// those and no others of its kind. A comment put in after planning does not move them.
#[test]
fn the_pencil_and_wrap_moves_are_told_apart() {
    use marcam::toolpath::{pass_kinds, PassKind};
    let mesh = bladed(0.0);
    let with = |pencil: bool, wrap: bool| {
        let extra = json!({"sides": "both", "x_range": [-19.9, -6.1], "stepover_mm": 0.5,
            "fillet_pencil": pencil, "edge_wrap": wrap});
        let tps = marcam::plan_with_mesh(&job(extra, "ball"), Some(&mesh)).unwrap();
        for m in &tps[0].moves {
            assert!(
                !matches!(m, Move::Comment { text } if text.starts_with("marcam:")),
                "{m:?}"
            );
        }
        tps
    };
    let count =
        |tp: &Toolpath, k: PassKind| pass_kinds(tp).iter().filter(|x| **x == Some(k)).count();
    let none = with(false, false);
    assert!(none[0].passes.is_empty());
    let n = none[0].moves.len();
    for (pencil, wrap) in [(true, false), (false, true), (true, true)] {
        let tps = with(pencil, wrap);
        let tp = &tps[0];
        let (p, w) = (
            count(tp, PassKind::FilletPencil),
            count(tp, PassKind::EdgeWrap),
        );
        eprintln!(
            "pencil {pencil}, wrap {wrap}: {p} and {w} of {} moves",
            tp.moves.len()
        );
        assert_eq!(p > 0, pencil, "{:?}", tp.passes);
        assert_eq!(w > 0, wrap, "{:?}", tp.passes);
        // (the moves of neither kind are the regular passes', as many as without the options)
        assert_eq!(tp.moves.len() - p - w, n, "{:?}", tp.passes);
        // (the kinds' moves cut)
        let kinds = pass_kinds(tp);
        for k in [PassKind::FilletPencil, PassKind::EdgeWrap] {
            let fed = tp
                .moves
                .iter()
                .zip(&kinds)
                .filter(|(m, x)| **x == Some(k) && matches!(m, Move::Pose { feed: Some(_), .. }))
                .count();
            assert_eq!(
                fed > 0,
                if k == PassKind::FilletPencil {
                    pencil
                } else {
                    wrap
                }
            );
        }
        // (not written into the toolpath's JSON, which is what it was without them; read
        // where they are given; and kept where a comment is put in after)
        let mut written = serde_json::to_value(tp).unwrap();
        assert!(written.get("passes").is_none(), "{:?}", tp.passes);
        let back: Toolpath = serde_json::from_value(written.clone()).unwrap();
        assert!(back.passes.is_empty());
        written["passes"] = serde_json::to_value(&tp.passes).unwrap();
        let back: Toolpath = serde_json::from_value(written).unwrap();
        assert_eq!(back.passes, tp.passes);
        let mut noted = tp.clone();
        noted.moves.insert(
            2,
            Move::Comment {
                text: "a note".into(),
            },
        );
        let mut want = kinds.clone();
        want.insert(2, None);
        assert_eq!(pass_kinds(&noted), want);
    }
}

/// (Mar's #17) where a blade ends with the part (the hub's end, X 0), past it is the bar's stock, not
/// air: no wrap round it; nor where the X range cuts a blade off: the same moves on and off.
#[test]
fn no_wrap_past_the_part_or_the_x_range() {
    let mesh = blades_over(0.0, -18.0, 0.0);
    let on = json!({"sides": "both", "x_range": [-15.1, 2.3], "stepover_mm": 0.5});
    let mut off = on.clone();
    off["edge_wrap"] = json!(false);
    let (on, off) = (plan(on, &mesh), plan(off, &mesh));
    assert_eq!(on[0].moves.len(), off[0].moves.len());
}

/// The machine (X, Y, Z) of every pose of `tps` below `below` (machine Z), and whether it cuts.
fn machine_poses(tps: &[Toolpath], below: f64) -> Vec<([f64; 3], bool)> {
    let mut prev = 0.0;
    let mut out = Vec::new();
    for m in &tps[0].moves {
        if let Move::Pose { tip, axis, feed } = m {
            let a = marcam::kinematics::solve_a(*axis, prev).unwrap();
            prev = a;
            let p = marcam::kinematics::to_machine(*tip, a);
            if p[2] < below {
                out.push((p, feed.is_some()));
            }
        }
    }
    out
}

/// (Mar, 2026-12-17: "flowline should get definable Y extents") With a Y range, the tool's Y is in
/// it at every pose below the safe radius, on both blade sides, facing the walls or not, the cut
/// still checked for gouges (`plan`); and the range is what made the difference (unlimited, the
/// passes go past it).
#[test]
fn the_y_range_keeps_every_move_inside() {
    let mesh = bladed(12.0);
    for extra in [
        json!({"sides": "both"}),
        json!({"sides": "both", "follow_walls": false, "y_offset": 3.0}),
        json!({"sides": "both", "side_y": "per_x"}),
    ] {
        let free = plan(extra.clone(), &mesh);
        let safe = free[0].safe_r - 1e-6;
        let ys: Vec<f64> = machine_poses(&free, safe).iter().map(|p| p.0[1]).collect();
        let (lo, hi) = ys
            .iter()
            .fold((0.0f64, 0.0f64), |m, &y| (m.0.min(y), m.1.max(y)));
        // (a range inside what it used, on both sides)
        let range = [0.5 * lo, 0.6 * hi];
        let mut e = extra.clone();
        e["y_range"] = json!(range);
        let tps = plan(e, &mesh);
        let poses = machine_poses(&tps, safe);
        let cuts = poses.iter().filter(|p| p.1).count();
        assert!(cuts > 300, "{extra}: {cuts} cuts");
        for (p, _) in &poses {
            assert!(
                p[1] >= range[0] - 1e-6 && p[1] <= range[1] + 1e-6,
                "{extra}: Y {} outside {range:?} at {p:?}",
                p[1]
            );
        }
        eprintln!("{extra}: free Y {lo:.2}..{hi:.2}, ranged {range:?}, {cuts} cuts");
    }
}

/// A range wider than the tool goes plans the very same moves as none; with none it is not
/// written in the project.
#[test]
fn a_y_range_wider_than_the_passes_changes_nothing() {
    let mesh = bladed(12.0);
    let free = plan(json!({"sides": "both"}), &mesh);
    let wide = plan(json!({"sides": "both", "y_range": [-50.0, 50.0]}), &mesh);
    assert_eq!(free[0].moves, wide[0].moves);
    let over = plan(json!({}), &mesh);
    let over_wide = plan(json!({"y_range": [-1.0, 1.0]}), &mesh);
    assert_eq!(over[0].moves, over_wide[0].moves);
    let t = serde_json::to_string(&job(json!({}), "ball")).unwrap();
    assert!(!t.contains("y_range"), "{t}");
}

/// A side out of the range's reach (its Y would be of the other sign) is left out, said so; over
/// the axis (Y 0) outside the range is refused.
#[test]
fn a_side_out_of_the_y_range_is_left_out() {
    let mesh = bladed(12.0);
    let tps = plan(json!({"sides": "both", "y_range": [0.5, 6.0]}), &mesh);
    let poses = machine_poses(&tps, tps[0].safe_r - 1e-6);
    assert!(poses.iter().filter(|p| p.1).count() > 300);
    assert!(poses.iter().all(|p| p.0[1] >= 0.5 - 1e-6));
    assert!(
        tps[0].notes.iter().any(|n| n.contains("A- sides")),
        "{:?}",
        tps[0].notes
    );
    let e = marcam::plan_with_mesh(&job(json!({"y_range": [1.0, 2.0]}), "ball"), Some(&mesh));
    assert!(e.unwrap_err().to_string().contains("Y range"));
}
