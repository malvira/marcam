//! Rotary flowline's wrap round the blades' ends, the end faces (review item C4,
//! `wrap_end_faces`): a blade that ends less than a tool's width before the part does (Mar's
//! impeller: its leading edges, 1.5 to 2 mm behind the hub's front) was not wrapped at all, and
//! with a large Y offset the levels were looked for beside the blade. With `wrap_end_faces` the
//! levels are found over the axis, from the blade's tip to the hub, and such an end is wrapped.

use marcam::{Job, Mesh, Move, Toolpath};
use serde_json::{json, Value};

/// A hub (radius 4, X -26 to 0) with four upright blades 1.2 mm thick to 10 mm off the axis,
/// from `x0` to `x1`, their ends square across the axis.
fn blades_over(x0: f64, x1: f64) -> Mesh {
    let hub = marcam::job::Profile {
        points: vec![[-26.0, 4.0], [0.0, 4.0]],
        beyond_front: None,
    };
    let mut t = Mesh::revolve(&hub, 120).triangles;
    for k in 0..4 {
        let (s, c) = (k as f64 * 90.0).to_radians().sin_cos();
        let p = |x: f64, y: f64, z: f64| [x, y * c - z * s, y * s + z * c];
        let ring = |x: f64| {
            [
                p(x, -0.6, 0.0),
                p(x, 0.6, 0.0),
                p(x, 0.6, 10.0),
                p(x, -0.6, 10.0),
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

fn job(extra: Value) -> Job {
    let mut op = json!({"type": "rotary_flowline", "tool": 1, "x_range": [-15.0, 0.0],
        "stepover_mm": 0.25, "sample_mm": 0.25, "wall_height": 1.0, "span": "sector",
        "sides": "both", "tolerance": 0.005, "feed": 375.0, "plunge_feed": 60.0});
    op.as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    Job::from_json(
        &json!({"schema_version": "0.1", "name": "t", "stock": {"radius": 11.0, "length": 40.0},
            "clearance": 3.0, "spindle_rpm": 12000, "part": {"mesh": {"file": "p.stl"}},
            "tools": [{"number": 1, "description": "2 mm", "kind": "ball", "diameter": 2.0, "flute_length": 30.0}],
            "programs": [{"name": "p", "title": "p", "operations": [op]}]})
        .to_string(),
    )
    .unwrap()
}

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

/// Planned, its G-code verified for the Z1's 4th axis, the ball's centre (along its moves) never
/// nearer the part than its radius but for 0.01 mm (round a blade's end the drop checks take the
/// blade's height beside its end face for a gouge: the part's own triangles here, as
/// `flowline_sides.rs`'s `plan_ends`), and no rapid through the stock in the simulation.
fn plan(extra: Value, mesh: &Mesh) -> Vec<Toolpath> {
    let j = job(extra);
    let tps = marcam::plan_with_mesh(&j, Some(mesh)).unwrap();
    let profile = marcam::profiles::builtin_machine("makera-z1-4axis").unwrap();
    for tp in &tps {
        let issues = marcam::verify_gcode(
            &marcam::post(tp, &profile.post),
            &marcam::limits_for(tp, &profile.post),
        );
        assert!(issues.is_empty(), "{} issues", issues.len());
    }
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

/// What the ball leaves on the blades' end faces at `x` (they look along +X): the most, and the
/// share with more than 0.02 mm, over points 0.2 mm apart across each face and 0.25 mm up it,
/// from a ball's radius over the hub to half a millimetre under the tip.
fn left_on_end_faces(tps: &[Toolpath], x: f64) -> (f64, f64) {
    let cs: Vec<[f64; 3]> = swept_centres(tps)
        .into_iter()
        .filter(|c| (c[0] - x).abs() < 1.5)
        .collect();
    let (mut worst, mut over, mut all) = (0.0f64, 0usize, 0usize);
    for k in 0..4 {
        let (s, c) = (k as f64 * 90.0).to_radians().sin_cos();
        for iz in 0..18 {
            for iy in 0..5 {
                let (y, z) = (-0.4 + 0.2 * iy as f64, 5.25 + 0.25 * iz as f64);
                let q = [x, y * c - z * s, y * s + z * c];
                let out = cs
                    .iter()
                    .filter_map(|p| {
                        let d = [0, 1, 2].map(|i| p[i] - q[i]);
                        let along = d[0];
                        let off2 = d[1] * d[1] + d[2] * d[2];
                        (off2 < 1.0 && along > 0.0).then(|| (along - (1.0 - off2).sqrt()).max(0.0))
                    })
                    .fold(1.0f64, f64::min);
                worst = worst.max(out);
                all += 1;
                if out > 0.02 {
                    over += 1;
                }
            }
        }
    }
    (worst, over as f64 / all as f64)
}

/// Blades that end 1.5 mm behind the part's front (less than a tool's width of hub past them):
/// unset, their ends are not wrapped and the end faces keep what the side passes leave; on, the
/// faces are finished from the tip to a ball's radius over the hub. The offset worked out (here
/// over the axis) and typed, 2 mm, as Mar's impeller has.
#[test]
fn an_end_near_the_parts_end_is_wrapped() {
    let mesh = blades_over(-18.0, -1.5);
    for y in [0.0, 2.0] {
        let off = left_on_end_faces(&plan(json!({"y_offset": y}), &mesh), -1.5);
        let on = left_on_end_faces(
            &plan(json!({"y_offset": y, "wrap_end_faces": true}), &mesh),
            -1.5,
        );
        eprintln!("offset {y}: unset {off:?}, on {on:?}");
        assert!(off.0 > 0.3 && off.1 > 0.5, "offset {y}: {off:?}");
        assert!(on.0 < 0.02 && on.1 == 0.0, "offset {y}: {on:?}");
    }
}

/// Blades that end well before the part does, a typed offset of 2 mm: unset, the levels are
/// looked for where the off-axis tool saw the wall's top, beside the blade, and none is cut; on,
/// the end faces are finished. With the offset worked out they were wrapped already, and still
/// are.
#[test]
fn a_typed_offset_finds_the_blade() {
    let mesh = blades_over(-18.0, -8.0);
    let range = json!([-15.0, -5.0]);
    let off = plan(json!({"y_offset": 2.0, "x_range": range}), &mesh);
    let on = plan(
        json!({"y_offset": 2.0, "x_range": range, "wrap_end_faces": true}),
        &mesh,
    );
    let (l_off, l_on) = (left_on_end_faces(&off, -8.0), left_on_end_faces(&on, -8.0));
    eprintln!("typed: unset {l_off:?}, on {l_on:?}");
    assert!(l_off.1 > 0.5, "{l_off:?}");
    assert!(l_on.0 < 0.02 && l_on.1 == 0.0, "{l_on:?}");
    let wraps = |tps: &[Toolpath]| {
        tps[0]
            .passes
            .iter()
            .filter(|s| s.kind == marcam::toolpath::PassKind::EdgeWrap)
            .count()
    };
    assert_eq!((wraps(&off), wraps(&on)), (0, 4));
    for extra in [json!({}), json!({"wrap_end_faces": true})] {
        let mut e = json!({"x_range": range});
        e.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        let l = left_on_end_faces(&plan(e, &mesh), -8.0);
        assert!(l.0 < 0.02 && l.1 == 0.0, "{extra}: {l:?}");
    }
}

/// The tip stays in the X range (a range that ends before the ball is round the end face: the
/// levels that would leave it are left out) and over the part's own length: blades that run to
/// the part's end, the range going on past it, plan the moves they do with the wrap off.
#[test]
fn not_past_the_x_range_or_the_part() {
    let n = |extra: Value, mesh: &Mesh| {
        marcam::plan_with_mesh(&job(extra), Some(mesh)).unwrap()[0]
            .moves
            .len()
    };
    let mesh = blades_over(-18.0, -1.5);
    let cut = json!({"x_range": [-15.0, -1.0], "y_offset": 2.0, "wrap_end_faces": true});
    let tps = marcam::plan_with_mesh(&job(cut.clone()), Some(&mesh)).unwrap();
    for m in &tps[0].moves {
        if let Move::Pose { tip, .. } = m {
            assert!(tip[0] <= -1.0 + 1e-6 && tip[0] >= -15.0 - 1e-6, "{tip:?}");
        }
    }
    // (fewer levels than with the range to the part's end: those that would leave it are left out)
    let whole = json!({"x_range": [-15.0, 0.0], "y_offset": 2.0, "wrap_end_faces": true});
    assert!(n(cut, &mesh) < n(whole, &mesh));
    let mesh = blades_over(-18.0, 0.0);
    let on = json!({"x_range": [-15.0, 2.3], "wrap_end_faces": true});
    let mut none = on.clone();
    none["edge_wrap"] = json!(false);
    assert_eq!(n(on, &mesh), n(none, &mesh));
}

/// Unset it is off: the same moves as with it false, not written in the project; with the wrap
/// off, or over the axis, it changes nothing; the registry offers it, off.
#[test]
fn unset_it_is_off() {
    let mesh = blades_over(-18.0, -8.0);
    let moves = |extra: Value| {
        let mut e = json!({"x_range": [-15.0, -5.0]});
        e.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        marcam::plan_with_mesh(&job(e), Some(&mesh))
            .unwrap()
            .remove(0)
            .moves
    };
    assert!(moves(json!({})) == moves(json!({"wrap_end_faces": false})));
    assert!(
        moves(json!({"edge_wrap": false}))
            == moves(json!({"edge_wrap": false, "wrap_end_faces": true}))
    );
    assert!(
        moves(json!({"sides": "over_axis"}))
            == moves(json!({"sides": "over_axis", "wrap_end_faces": true}))
    );
    let t = serde_json::to_string(&job(json!({}))).unwrap();
    assert!(!t.contains("wrap_end_faces"), "{t}");
    let t = serde_json::to_string(&job(json!({"wrap_end_faces": true}))).unwrap();
    assert!(t.contains("\"wrap_end_faces\":true"), "{t}");
    let flow = serde_json::to_value(marcam::ops::find("rotary_flowline").unwrap()).unwrap();
    let field = flow["params"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == "wrap_end_faces")
        .expect("in the registry");
    assert_eq!(field["default"], json!(false), "{field}");
    assert_eq!(
        field["label"],
        json!("Wrap the blades' end faces"),
        "{field}"
    );
}
