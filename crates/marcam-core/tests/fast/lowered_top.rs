//! Ordinary bores and pockets on a vise with their top set down in the stock (2027-01-02): what
//! stands above it is cleared in steps, never plunged through nor cut sideways deeper than a
//! step. Where nothing stands there, they are planned from their top as before.

use crate::probe_feature::{cut, vise_moves};
use marcam::job::Job;
use marcam::toolpath::{Move, Toolpath};
use serde_json::{json, Value};

const R: f64 = 1.5875;

/// A block 60 x 40, `zs` its bottom and top, and the operations, T1 a 3.175 flat and T2 a 6.
fn job(zs: [f64; 2], ops: Vec<Value>) -> Job {
    let text =
        std::fs::read_to_string(crate::common::root().join("examples/plate/plate.marcam.toml"))
            .unwrap();
    let (p, _) = marcam::project::Project::from_json_any(&text).unwrap();
    let mut v = serde_json::to_value(&p).unwrap();
    v["models"] = json!([]);
    v["tools"] = json!([
        {"number": 1, "description": "flat 3.175", "kind": "flat", "diameter": 3.175, "flute_length": 12.0},
        {"number": 2, "description": "flat 6", "kind": "flat", "diameter": 6.0, "flute_length": 20.0}
    ]);
    let ids: Vec<String> = (0..ops.len()).map(|k| format!("o{k}")).collect();
    let mut ops = ops;
    for (o, id) in ops.iter_mut().zip(&ids) {
        o["id"] = json!(id);
        o["feed"] = json!(300.0);
        o["plunge_feed"] = json!(60.0);
        if o.get("tool").is_none() {
            o["tool"] = json!(1);
        }
    }
    let s = &mut v["setups"][0];
    s["part"] = json!([]);
    s["stock"] = json!({"shape": "box", "min": [0.0, 0.0, zs[0]], "max": [60.0, 40.0, zs[1]]});
    s["operations"] = json!(ops);
    s["outputs"] = json!([{"name": "a", "title": "a", "operations": ids}]);
    v["setups"] = json!([s]);
    let libs = marcam::profiles::builtin_libraries();
    marcam::project::jobs_from_any_with(&v.to_string(), &libs, &|_| None)
        .unwrap()
        .remove(0)
        .1
}

fn bore(top: f64) -> Value {
    json!({"type": "bore", "points": [[30.0, 20.0]], "diameter": 8.0, "depth": 3.0,
           "helix_pitch": 0.5, "top": top})
}

fn pocket(top: f64) -> Value {
    json!({"type": "pocket", "rect": [20.0, 12.0, 40.0, 28.0], "depth": 3.0, "step_down": 1.0,
           "stepover": 0.4, "top": top})
}

fn face(depth: f64) -> Value {
    json!({"type": "face", "tool": 2, "depth": depth, "step_down": 1.0, "stepover": 0.6})
}

fn with(mut v: Value, more: Value) -> Value {
    for (k, x) in more.as_object().unwrap() {
        v[k] = x.clone();
    }
    v
}

fn plan(job: &Job) -> Toolpath {
    let tp = marcam::plan(job).unwrap().remove(0);
    let notes = tp.notes.join("\n");
    assert!(!notes.contains("rapid descent"), "{notes}");
    tp
}

/// The heights the last operation feeds to, highest first.
fn heights(tp: &Toolpath) -> Vec<f64> {
    let at = tp
        .moves
        .iter()
        .rposition(|m| matches!(m, Move::Operation { .. }))
        .unwrap();
    let mut zs: Vec<f64> = tp.moves[at..]
        .iter()
        .filter_map(|m| match m {
            Move::Line3 { z, .. } => Some(*z),
            _ => None,
        })
        .collect();
    zs.sort_by(|a, b| b.total_cmp(a));
    zs.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    zs
}

#[test]
fn set_4_mm_into_an_uncut_block_they_go_down_in_steps() {
    for (kind, op) in [("bore", bore(-4.0)), ("pocket", pocket(-4.0))] {
        let tp = plan(&job([-10.0, 0.0], vec![op]));
        let left = cut(&vise_moves(&tp), R, 1.02, &|_, _| 0.0);
        assert!((left(30.0, 20.0) + 7.0).abs() < 1e-6, "{kind}");
    }
}

#[test]
fn tall_stock_over_a_top_at_zero_is_cleared_in_steps() {
    for (kind, op) in [("bore", bore(0.0)), ("pocket", pocket(0.0))] {
        let tp = plan(&job([-10.0, 8.0], vec![op]));
        let left = cut(&vise_moves(&tp), R, 1.02, &|_, _| 8.0);
        assert!((left(30.0, 20.0) + 3.0).abs() < 1e-6, "{kind}");
    }
}

#[test]
fn every_way_a_pocket_is_cut_clears_it_in_steps() {
    let ring = |r: f64| -> Vec<[f64; 2]> {
        (0..48)
            .map(|k| {
                let a = std::f64::consts::TAU * k as f64 / 48.0;
                [30.0 + r * a.cos(), 20.0 + r * a.sin()]
            })
            .collect()
    };
    let paths = json!([ring(9.0), ring(3.0)]);
    for (name, more) in [
        ("an outline and an island", json!({"paths": paths})),
        ("adaptive", json!({"paths": paths, "adaptive": true})),
        ("a ramp", json!({"ramp": 3.0})),
        ("not in process", json!({"in_process": false})),
        (
            "picked",
            json!({"regions": [{"paths": paths, "depth": 3.0, "top": -4.0}]}),
        ),
    ] {
        let tp = plan(&job([-10.0, 0.0], vec![with(pocket(-4.0), more)]));
        let left = cut(&vise_moves(&tp), R, 1.02, &|_, _| 0.0);
        assert!((left(36.0, 20.0) + 7.0).abs() < 1e-6, "{name}");
        if name != "a ramp" && name != "not in process" {
            let post = left(30.0, 20.0);
            assert!(post.is_nan() || post == 0.0, "{name}: the island {post}");
        }
    }
}

#[test]
fn where_the_stock_was_faced_or_cleared_they_start_at_their_top() {
    for in_process in [true, false] {
        for before in [face(4.0), with(pocket(0.0), json!({"depth": 4.0}))] {
            let p = with(pocket(-4.0), json!({"in_process": in_process}));
            let b = with(bore(-4.0), json!({"in_process": in_process}));
            let zs = heights(&plan(&job([-10.0, 0.0], vec![before.clone(), p])));
            assert_eq!(zs, [-5.0, -6.0, -7.0], "{in_process}");
            let zs = heights(&plan(&job([-10.0, 0.0], vec![before, b])));
            assert!(zs[0] < -3.5 && zs[0] > -3.6, "{in_process}: {}", zs[0]);
        }
    }
}

/// (review: what an earlier output had cleared was taken for uncut, and cut again in air)
#[test]
fn stock_cleared_in_an_output_before_counts() {
    for op in [pocket(-4.0), bore(-4.0)] {
        let one = plan(&job([-10.0, 0.0], vec![face(4.0), op.clone()]));
        let tps = marcam::plan(&apart(job([-10.0, 0.0], vec![face(4.0), op]))).unwrap();
        assert_eq!(tps.len(), 2);
        assert_eq!(heights(&tps[1]), heights(&one));
    }
}

/// Each operation of the job's one program in a program of its own.
fn apart(mut job: Job) -> Job {
    let all = job.programs.remove(0);
    for (k, op) in all.operations.iter().enumerate() {
        let mut p = all.clone();
        p.name = format!("p{k}");
        p.operations = vec![op.clone()];
        job.programs.push(p);
    }
    job
}

#[test]
fn faced_part_of_the_way_they_start_at_what_is_left() {
    let zs = heights(&plan(&job([-10.0, 0.0], vec![face(2.0), pocket(-4.0)])));
    assert_eq!(zs, [-3.0, -4.0, -5.0, -6.0, -7.0]);
}

#[test]
fn a_rest_pocket_clears_the_corners_the_bigger_tool_left_standing() {
    let rest = with(pocket(-4.0), json!({"rest_tool": 2}));
    let bigger = with(pocket(-4.0), json!({"tool": 2}));
    let zs = heights(&plan(&job([-10.0, 0.0], vec![bigger, rest])));
    assert_eq!(zs, [-1.0, -2.0, -3.0, -4.0, -5.0, -6.0, -7.0]);
}

/// The same job on a block 100 x 100.
fn wide(job: &Job) -> Job {
    let mut v = serde_json::to_value(job).unwrap();
    v["stock_box"]["max"][0] = json!(100.0);
    v["stock_box"]["max"][1] = json!(100.0);
    serde_json::from_value(v).unwrap()
}

/// (review of the fix: the block simulated again for every hole and region, on the operation's
/// own budget, refused these, which had always been planned)
#[test]
fn many_holes_and_pockets_on_a_big_block_are_planned() {
    let at = |k: usize, pitch: f64| [10.0 + pitch * (k % 5) as f64, 10.0 + pitch * (k / 5) as f64];
    let points: Vec<[f64; 2]> = (0..20).map(|k| at(k, 18.0)).collect();
    let regions: Vec<Value> = (0..20)
        .map(|k| {
            let [x, y] = at(k, 18.0);
            let (u, v) = (x + 12.0, y + 12.0);
            json!({"paths": [[[x, y], [u, y], [u, v], [x, v], [x, y]]], "depth": 3.0, "top": -4.0})
        })
        .collect();
    for tool in [1, 2] {
        let bores = with(bore(-4.0), json!({"points": points, "tool": tool}));
        let pockets = with(pocket(-4.0), json!({"regions": regions, "tool": tool}));
        for op in [bores, pockets] {
            // faced: from the top; uncut: down through the stock
            let faced = heights(&plan(&wide(&job(
                [-10.0, 0.0],
                vec![face(4.0), op.clone()],
            ))));
            assert!(faced[0] < -3.5, "{}", faced[0]);
            let uncut = heights(&plan(&wide(&job([-10.0, 0.0], vec![op]))));
            assert!(uncut[0] > -1.01, "{}", uncut[0]);
        }
    }
}
