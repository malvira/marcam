//! A setup's work zero (Mar: "setups need a way to change the WCS"): a vise setup's
//! post.origin moves the program's X0 Y0 Z0. Nothing planned changes; the G-code's numbers are
//! written from there, and it still verifies clean.

use marcam::project::Project;
use marcam::{limits_for, plan_with_mesh, post, verify_gcode};
use serde_json::{json, Value};
use std::path::PathBuf;

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/plate")
}

fn plate(origin: Option<[f64; 3]>) -> marcam::Job {
    let text = std::fs::read_to_string(dir().join("plate.marcam.toml")).unwrap();
    let (p, _) = Project::from_json_any(&text).unwrap();
    let mut v: Value = serde_json::to_value(&p).unwrap();
    if let Some(o) = origin {
        v["setups"][0]["post"] = json!({ "origin": o });
    }
    let libs = marcam::profiles::builtin_libraries();
    let d = dir();
    marcam::project::jobs_from_any_with(&v.to_string(), &libs, &|src| src.load(&d).ok())
        .unwrap()
        .remove(0)
        .1
}

/// Every X, Y and Z word of the program, in order.
fn words(g: &str) -> Vec<(char, f64)> {
    g.lines()
        .filter(|l| !l.starts_with('(') && !l.starts_with(';'))
        .flat_map(|l| {
            l.split_whitespace()
                .filter_map(|w| {
                    let c = w.chars().next()?;
                    if "XYZ".contains(c) {
                        w[1..].parse::<f64>().ok().map(|v| (c, v))
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>()
        })
        .collect()
}

#[test]
fn the_work_zero_moves_the_programs_numbers_not_the_cuts() {
    let m = marcam::profiles::builtin_machine("makera-carvera-4axis").unwrap();
    let run = |o: Option<[f64; 3]>| {
        let job = plate(o);
        let mesh = marcam::load_mesh(&job, &dir()).unwrap();
        let tps = plan_with_mesh(&job, mesh.as_ref()).unwrap();
        tps.iter()
            .map(|tp| {
                let g = post(tp, &m.post);
                let issues = verify_gcode(&g, &limits_for(tp, &m.post));
                assert!(
                    issues.is_empty(),
                    "{o:?}: {:?}",
                    issues.iter().map(|i| i.to_string()).collect::<Vec<_>>()
                );
                (tp.moves.clone(), g)
            })
            .collect::<Vec<_>>()
    };
    let base = run(None);
    for o in [[30.0, 20.0, 0.0], [0.0, 0.0, -10.0], [60.0, 40.0, -10.0]] {
        let moved = run(Some(o));
        for ((m0, g0), (m1, g1)) in base.iter().zip(&moved) {
            // planned the same
            assert_eq!(m0, m1);
            // written from the new zero
            let (w0, w1) = (words(g0), words(g1));
            assert_eq!(w0.len(), w1.len());
            for (a, b) in w0.iter().zip(&w1) {
                let k = "XYZ".find(a.0).unwrap();
                assert_eq!(a.0, b.0);
                assert!((a.1 - o[k] - b.1).abs() < 0.0011, "{o:?}: {a:?} -> {b:?}");
            }
            assert!(g1.contains("Work zero"), "{g1}");
        }
    }
    // none: nothing written of it
    let j = plate(None);
    assert!(j.post.as_ref().is_none_or(|p| p.origin == [0.0; 3]));
}

/// A project's setup with its `post`, as a job and its part.
fn held(
    file: &str,
    post: Value,
    change: &dyn Fn(&mut Value),
) -> (marcam::Job, Option<marcam::Mesh>) {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(file);
    let d = path.parent().unwrap().to_path_buf();
    let text = std::fs::read_to_string(&path).unwrap();
    let (p, _) = Project::from_json_any(&text).unwrap();
    let mut v: Value = serde_json::to_value(&p).unwrap();
    v["setups"][0]["post"] = post;
    change(&mut v);
    let libs = marcam::profiles::builtin_libraries();
    let job = marcam::project::jobs_from_any_with(&v.to_string(), &libs, &|src| src.load(&d).ok())
        .unwrap()
        .remove(0)
        .1;
    let mesh = marcam::load_mesh(&job, &d).unwrap();
    (job, mesh)
}

const PLATE: &str = "examples/plate/plate.marcam.toml";
const BRACKET: &str = "tests/fixtures/picking/bracket.project.json";
const KNOB: &str = "examples/knob/knob.marcam.toml";

fn at(job: &(marcam::Job, Option<marcam::Mesh>)) -> [f64; 3] {
    marcam::work_zero::resolve(&job.0, job.1.as_ref()).unwrap()
}

#[test]
fn an_anchor_on_the_stock_follows_it() {
    let post = json!({ "zero": { "on": "stock", "at": ["mid", "mid", "max"] }, "origin": [0.0, 1.0, 0.0] });
    let a = held(PLATE, post.clone(), &|_| {});
    assert_eq!(at(&a), [30.0, 21.0, 0.0]);
    // the stock made wider: its middle
    let b = held(PLATE, post, &|v| {
        v["setups"][0]["stock"]["max"][0] = json!(80.0)
    });
    assert_eq!(at(&b), [40.0, 21.0, 0.0]);
    // the programs say it, and their numbers are from there (as from the same point typed)
    let m = marcam::profiles::builtin_machine("makera-carvera-4axis").unwrap();
    let tps = plan_with_mesh(&a.0, a.1.as_ref()).unwrap();
    let g = post_all(&tps, &m.post);
    assert!(
        g.contains(
            "(Zero: stock top, centre and an offset, X30.000 Y21.000 Z0.000 from the setup's)"
        ),
        "{g}"
    );
    let t = held(PLATE, json!({ "origin": [30.0, 21.0, 0.0] }), &|_| {});
    let g1 = post_all(&plan_with_mesh(&t.0, t.1.as_ref()).unwrap(), &m.post);
    assert_eq!(words(&g), words(&g1));
    // its round trip
    let p = a.0.post.clone().unwrap();
    let back: marcam::job::PostOptions =
        serde_json::from_value(serde_json::to_value(&p).unwrap()).unwrap();
    assert_eq!(back, p);
}

fn post_all(tps: &[marcam::toolpath::Toolpath], m: &marcam::Machine) -> String {
    tps.iter().map(|tp| post(tp, m)).collect()
}

#[test]
fn a_point_picked_on_the_part_goes_with_it() {
    let (job, mesh) = held(BRACKET, json!({}), &|_| {});
    let m = mesh.as_ref().unwrap();
    let faces = marcam::work_zero::face_points(&job, m);
    let hole = faces
        .iter()
        .find(|p| p.label.starts_with("hole axis"))
        .unwrap();
    // (as the hole is recognised for drilling)
    let holes: Vec<_> = marcam::pickables::pickables(
        m,
        marcam::pickables::Frame::Xyz {
            index_a: 0.0,
            sides: false,
            more: false,
        },
    )
    .into_iter()
    .filter(|x| x.kind == "hole")
    .collect();
    assert!(
        holes.iter().any(|h| {
            let c = &h.data["center"];
            (c[0].as_f64().unwrap() - hole.at[0]).abs() < 1e-3
                && (c[1].as_f64().unwrap() - hole.at[1]).abs() < 1e-3
        }),
        "{hole:?}"
    );
    assert!(faces.iter().any(|p| p.label == "face centre"));
    let post = json!({ "zero": hole.zero });
    let a = held(BRACKET, post.clone(), &|_| {});
    for k in 0..3 {
        assert!((at(&a)[k] - hole.at[k]).abs() < 1e-3);
    }
    // the part moved, and turned a quarter about Z: the same place on it
    let moved = held(BRACKET, post, &|v| {
        for x in v["models"].as_array_mut().unwrap() {
            let t = x["translate"]
                .as_array()
                .unwrap()
                .iter()
                .map(|c| c.as_f64().unwrap())
                .collect::<Vec<_>>();
            x["rotate"] = json!([0.0, 0.0, 90.0]);
            x["translate"] = json!([t[0] + 5.0, t[1] - 2.0, t[2]]);
        }
    });
    let again = marcam::work_zero::face_points(&moved.0, moved.1.as_ref().unwrap());
    let o = at(&moved);
    assert!(
        again
            .iter()
            .any(|p| p.label == hole.label && (0..3).all(|k| (p.at[k] - o[k]).abs() < 1e-3)),
        "{o:?}"
    );
    // the part's box
    let b = held(
        BRACKET,
        json!({ "zero": { "on": "part", "at": ["min", "max", "min"] } }),
        &|_| {},
    );
    let box_ = marcam::work_zero::part_bounds(&b.0, b.1.as_ref()).unwrap();
    for (got, want) in at(&b).iter().zip([box_[0][0], box_[1][1], box_[0][2]]) {
        assert!((got - want).abs() < 1e-4);
    }
}

#[test]
fn on_the_4th_axis_the_zero_moves_along_x_only() {
    let m = marcam::profiles::builtin_machine("makera-z1-4axis").unwrap();
    let base = held(KNOB, json!({}), &|_| {});
    let g0 = post_all(&plan_with_mesh(&base.0, base.1.as_ref()).unwrap(), &m.post);
    // (no zero: the golden's bytes, as with no post at all)
    let none = held(KNOB, Value::Null, &|_| {});
    assert_eq!(
        g0,
        post_all(&plan_with_mesh(&none.0, none.1.as_ref()).unwrap(), &m.post)
    );
    let back = held(
        KNOB,
        json!({ "zero": { "on": "stock", "at": ["min", "max", "max"] } }),
        &|_| {},
    );
    let o = at(&back);
    assert!(o[0] < -1.0 && o[1] == 0.0 && o[2] == 0.0, "{o:?}");
    let tps = plan_with_mesh(&back.0, back.1.as_ref()).unwrap();
    let g1 = post_all(&tps, &m.post);
    for tp in &tps {
        let g = post(tp, &m.post);
        let issues = verify_gcode(&g, &limits_for(tp, &m.post));
        assert!(
            issues.is_empty(),
            "{:?}",
            issues.iter().map(|i| i.to_string()).collect::<Vec<_>>()
        );
    }
    let (w0, w1) = (words(&g0), words(&g1));
    assert_eq!(w0.len(), w1.len());
    let mut xs = 0;
    for (a, b) in w0.iter().zip(&w1) {
        let d = if a.0 == 'X' { o[0] } else { 0.0 };
        xs += (a.0 == 'X') as usize;
        assert!((a.1 - d - b.1).abs() < 0.0011, "{a:?} -> {b:?}");
    }
    assert!(xs > 100);
    assert!(
        g1.contains("(Zero: bar back, X") && g1.contains("Y0/Z0 rotation axis"),
        "{}",
        &g1[..400]
    );
    assert!(!g1.contains("X0 front face"));
    // off the axis: refused
    let off = held(KNOB, json!({ "origin": [0.0, 0.0, 2.0] }), &|_| {});
    let e = plan_with_mesh(&off.0, off.1.as_ref())
        .unwrap_err()
        .to_string();
    assert!(e.contains("rotation axis"), "{e}");
    // the two ends of the bar and of the part, on the axis
    let pts = marcam::work_zero::box_points(&base.0, base.1.as_ref());
    assert_eq!(pts.len(), 4);
    assert!(pts.iter().all(|p| p.at[1] == 0.0 && p.at[2] == 0.0));
}

#[test]
fn a_custom_toolpath_posted_as_given_is_written_from_a_moved_zero() {
    let custom = |post: Value| {
        held(PLATE, post, &|v| {
            let tool = v["setups"][0]["operations"][0]["tool"].clone();
            let s = &mut v["setups"][0];
            s["operations"] = json!([{ "id": "c1", "type": "custom", "tool": tool, "feed": 300.0, "plunge_feed": 100.0,
                "gcode": "G0 X10 Y10 Z5\nG1 Z-1 F100\nG1 X20 Y10\nG0 Z5\n", "verbatim": true }]);
            s["outputs"] = json!([{ "name": "c", "title": "c", "operations": ["c1"] }]);
            s.as_object_mut().unwrap().remove("exports");
        })
    };
    let m = marcam::profiles::builtin_machine("makera-carvera-4axis").unwrap();
    let a = custom(Value::Null);
    let g0 = post_all(&plan_with_mesh(&a.0, a.1.as_ref()).unwrap(), &m.post);
    assert!(
        g0.contains("its own lines, as given") && g0.contains("G1 X20 Y10"),
        "{g0}"
    );
    let b = custom(json!({ "zero": { "on": "stock", "at": ["mid", "mid", "max"] } }));
    let g1 = post_all(&plan_with_mesh(&b.0, b.1.as_ref()).unwrap(), &m.post);
    assert!(
        !g1.contains("as given")
            && g1.contains("X-10.000")
            && g1.contains("Warning: the work zero is moved"),
        "{g1}"
    );
}
