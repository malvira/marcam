//! Rotary flowline on blade sides, the blades' tip lands (review item C4, `tip_lands`): a side's
//! passes start at the middle of the wall's top as its tool, off the axis, sees it, which on a
//! tall or leaning blade is not on the land's middle, and a strip of the land was left (Mar's
//! impeller: a third of its lands with more than 0.02 mm). With `tip_lands` the passes go on over
//! the land: both sides to one line on it, one side to its far edge.

use marcam::{Job, Mesh, Move, Toolpath};
use serde_json::{json, Value};

/// A hub (radius 4) with four blades 1.2 mm thick to 10 mm off the axis, their tops flat (the
/// lands), leaning by `lean` degrees; from X -18 to -8.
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

fn job(extra: Value) -> Job {
    let mut op = json!({"type": "rotary_flowline", "tool": 1, "x_range": [-17.0, -9.0],
        "stepover_mm": 0.25, "sample_mm": 0.25, "wall_height": 1.0, "span": "sector",
        "tolerance": 0.005, "feed": 375.0, "plunge_feed": 60.0, "edge_wrap": false});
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

/// Planned, its G-code verified for the Z1's 4th axis, nothing cut into the part (the gouge
/// check and the simulated stock), no rapid through the stock.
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
    for r in &marcam::gouge_check(&j, &tps, Some(mesh)).unwrap() {
        assert!(r.moves_checked > 100, "{r:?}");
        assert!(r.max_depth < 0.01 && r.ops.is_empty(), "{r:?}");
    }
    let s = marcam::simulate_job(&j, &tps, Some(mesh), 0.1, 720, 0.02).unwrap();
    let (stats, d) = (&s.programs[0].1, &s.programs[0].2);
    assert!(stats.rapid_hits.is_empty(), "{:?}", stats.rapid_hits);
    assert!(d.max_gouge < 0.02 && d.gouge_cells == 0, "{d:?}");
    tps
}

/// The ball's centres (radius 1) along the feed moves, 0.05 mm apart at the most.
fn centres(tps: &[Toolpath]) -> Vec<[f64; 3]> {
    let mut c: Vec<[f64; 3]> = Vec::new();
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
}

/// What the ball leaves on the lands: the most over them, and the share of them with more than
/// 0.02 mm (points 0.1 mm apart across each land, 0.5 mm along it, between X -16 and -10).
fn left_on_lands(tps: &[Toolpath], lean: f64) -> (f64, f64) {
    let cs = centres(tps);
    let off = 10.0 * lean.to_radians().tan();
    let (mut worst, mut over, mut all) = (0.0f64, 0usize, 0usize);
    for k in 0..4 {
        let (s, c) = (k as f64 * 90.0).to_radians().sin_cos();
        // (near this land only: quicker)
        let top = [(off) * c - 10.0 * s, (off) * s + 10.0 * c];
        let near: Vec<[f64; 3]> = cs
            .iter()
            .filter(|p| (p[1] - top[0]).hypot(p[2] - top[1]) < 3.0)
            .copied()
            .collect();
        for ix in 0..13 {
            for iy in 0..11 {
                let (x, y) = (-16.0 + 0.5 * ix as f64, off - 0.5 + 0.1 * iy as f64);
                let q = [x, y * c - 10.0 * s, y * s + 10.0 * c];
                let n = [0.0, -s, c];
                let out = near
                    .iter()
                    .filter_map(|p| {
                        let d = [0, 1, 2].map(|i| p[i] - q[i]);
                        let along: f64 = (0..3).map(|i| d[i] * n[i]).sum();
                        let off2 = (0..3).map(|i| d[i] * d[i]).sum::<f64>() - along * along;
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

/// A typed offset of 2 mm (as Mar's impeller has): unset, neither side's passes come over the
/// lands at all; on, they are finished. With the offset worked out (here over the axis) the lands
/// were finished already, and still are.
#[test]
fn both_sides_finish_the_lands() {
    for lean in [10.0, -10.0, 0.0] {
        let mesh = bladed(lean);
        let off = left_on_lands(
            &plan(json!({"sides": "both", "y_offset": 2.0}), &mesh),
            lean,
        );
        let on = left_on_lands(
            &plan(
                json!({"sides": "both", "y_offset": 2.0, "tip_lands": true}),
                &mesh,
            ),
            lean,
        );
        eprintln!("lean {lean}: off {off:?}, on {on:?}");
        assert!(off.0 > 0.05 && off.1 > 0.3, "lean {lean}: {off:?}");
        assert!(on.0 < 0.01 && on.1 == 0.0, "lean {lean}: {on:?}");
    }
    let mesh = bladed(10.0);
    let on = left_on_lands(
        &plan(json!({"sides": "both", "tip_lands": true}), &mesh),
        10.0,
    );
    assert!(on.0 < 0.01 && on.1 == 0.0, "{on:?}");
}

#[test]
fn one_side_finishes_the_whole_land() {
    let lean = 10.0;
    let mesh = bladed(lean);
    for sides in ["plus", "minus"] {
        let off = left_on_lands(&plan(json!({"sides": sides}), &mesh), lean);
        let on = left_on_lands(
            &plan(json!({"sides": sides, "tip_lands": true}), &mesh),
            lean,
        );
        eprintln!("{sides}: off {off:?}, on {on:?}");
        assert!(off.0 > 0.03, "{sides}: {off:?}");
        assert!(on.0 < 0.01 && on.1 == 0.0, "{sides}: {on:?}");
    }
}

/// With the walls not faced, a typed offset, the pencil pass off: the same.
#[test]
fn with_the_other_options() {
    let lean = 10.0;
    let mesh = bladed(lean);
    for extra in [
        json!({"follow_walls": false}),
        json!({"y_offset": 3.0}),
        json!({"fillet_pencil": false, "lean": "smooth"}),
        json!({"edge_wrap": true}),
    ] {
        let mut e = json!({"sides": "both", "tip_lands": true});
        e.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        let on = left_on_lands(&plan(e, &mesh), lean);
        eprintln!("{extra}: {on:?}");
        assert!(on.0 < 0.01 && on.1 == 0.0, "{extra}: {on:?}");
    }
}

/// Even on the surface (`pass_spacing: on_surface`, review item C2): each pass a stepover from
/// the one before it, from the land's line as by fraction. A 2 mm offset typed: unset no pass
/// comes over the lands, on they are finished.
#[test]
fn on_the_surface_too() {
    for lean in [10.0, -10.0] {
        let mesh = bladed(lean);
        let e = json!({"sides": "both", "y_offset": 2.0, "pass_spacing": "on_surface"});
        let off = left_on_lands(&plan(e.clone(), &mesh), lean);
        let mut e = e;
        e["tip_lands"] = json!(true);
        let on = left_on_lands(&plan(e, &mesh), lean);
        eprintln!("lean {lean}: off {off:?}, on {on:?}");
        assert!(off.0 > 0.05 && off.1 > 0.3, "lean {lean}: {off:?}");
        assert!(on.0 < 0.01 && on.1 == 0.0, "lean {lean}: {on:?}");
    }
}

/// With picked faces (each blade's land and its two sides): the passes, kept to them, go on over
/// the lands as well. A 2 mm offset typed: unset no pass comes over the lands, on they are
/// finished.
#[test]
fn on_picked_faces() {
    let lean = 10.0;
    let mesh = bladed(lean);
    // (each blade's 12 triangles, after the hub's: its sides 2 and 3, 6 and 7, the land 4 and 5)
    let n = mesh.triangles.len();
    let first = n - 4 * 12;
    let on: Vec<bool> = (0..n)
        .map(|k| k >= first && (2..8).contains(&((k - first) % 12)))
        .collect();
    let faces = json!([marcam::surface::painted_id(&on)]);
    let e = json!({"sides": "both", "y_offset": 2.0, "faces": faces});
    let off = left_on_lands(&plan(e.clone(), &mesh), lean);
    let mut e = e;
    e["tip_lands"] = json!(true);
    let on = left_on_lands(&plan(e, &mesh), lean);
    eprintln!("off {off:?}, on {on:?}");
    assert!(off.0 > 0.05 && off.1 > 0.3, "{off:?}");
    assert!(on.0 < 0.01 && on.1 == 0.0, "{on:?}");
}

/// Unset it is off: the same moves as with it false, not written in the project; over the axis
/// it changes nothing; the registry offers it, off.
#[test]
fn unset_it_is_off() {
    let mesh = bladed(10.0);
    let unset = marcam::plan_with_mesh(&job(json!({"sides": "both"})), Some(&mesh)).unwrap();
    let off = marcam::plan_with_mesh(
        &job(json!({"sides": "both", "tip_lands": false})),
        Some(&mesh),
    )
    .unwrap();
    assert!(unset[0].moves == off[0].moves);
    let t = serde_json::to_string(&job(json!({"sides": "both"}))).unwrap();
    assert!(!t.contains("tip_lands"), "{t}");
    let t = serde_json::to_string(&job(json!({"sides": "both", "tip_lands": true}))).unwrap();
    assert!(t.contains("\"tip_lands\":true"), "{t}");
    let over = marcam::plan_with_mesh(&job(json!({})), Some(&mesh)).unwrap();
    let over_on = marcam::plan_with_mesh(&job(json!({"tip_lands": true})), Some(&mesh)).unwrap();
    assert!(over[0].moves == over_on[0].moves);
    let flow = serde_json::to_value(marcam::ops::find("rotary_flowline").unwrap()).unwrap();
    let field = flow["params"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == "tip_lands")
        .expect("in the registry");
    assert_eq!(field["default"], json!(false), "{field}");
    assert_eq!(field["label"], json!("Blade tip lands"), "{field}");
}
