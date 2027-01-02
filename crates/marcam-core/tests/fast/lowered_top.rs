//! Ordinary bores and pockets on a vise with their top set down in the stock (2027-01-02): what
//! stands above it is cleared in steps, never plunged through nor cut sideways deeper than a
//! step. Where nothing stands there, they are planned from their top as before.

use crate::probe_feature::{bar, bar_moves, cut, vise_moves};
use marcam::job::Job;
use marcam::toolpath::{Move, Toolpath};
use serde_json::{json, Value};

const R: f64 = 1.5875;

/// A block 60 x 40, `zs` its bottom and top, and the operations, T1 a 3.175 flat, T2 a 6, T3
/// a 6 ball.
fn job(zs: [f64; 2], ops: Vec<Value>) -> Job {
    let text =
        std::fs::read_to_string(crate::common::root().join("examples/plate/plate.marcam.toml"))
            .unwrap();
    let (p, _) = marcam::project::Project::from_json_any(&text).unwrap();
    let mut v = serde_json::to_value(&p).unwrap();
    v["models"] = json!([]);
    v["tools"] = json!([
        {"number": 1, "description": "flat 3.175", "kind": "flat", "diameter": 3.175, "flute_length": 12.0},
        {"number": 2, "description": "flat 6", "kind": "flat", "diameter": 6.0, "flute_length": 20.0},
        {"number": 3, "description": "ball 6", "kind": "ball", "diameter": 6.0, "flute_length": 20.0}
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

/// Operations on the probe fixture's 25 mm bar, at A 60 about X -20.
fn bar_job(ops: Vec<Value>) -> Job {
    let mut v = bar(false);
    let was = v["setups"][0]["operations"][0].clone();
    let mut ids = Vec::new();
    let list: Vec<Value> = ops
        .into_iter()
        .enumerate()
        .map(|(k, o)| {
            ids.push(format!("o{k}"));
            let mut one = json!({"id": ids[k], "index_a": 60.0, "tool": was["tool"],
                                 "feed": 300.0, "plunge_feed": 60.0});
            for (k, x) in o.as_object().unwrap() {
                one[k] = x.clone();
            }
            one
        })
        .collect();
    let s = &mut v["setups"][0];
    s["operations"] = json!(list);
    s["outputs"] = json!([{"name": "a", "title": "a", "reset_a": true, "operations": ids}]);
    v["setups"] = json!([s]);
    let libs = marcam::profiles::builtin_libraries();
    marcam::project::jobs_from_any_with(&v.to_string(), &libs, &|_| None)
        .unwrap()
        .remove(0)
        .1
}

/// Each operation that goes down from a top, 8.5 out from the axis, and a point it cuts.
fn on_the_bar() -> Vec<(&'static str, Value, [f64; 2])> {
    let path = json!([
        [-26.0, -4.0],
        [-14.0, -4.0],
        [-14.0, 4.0],
        [-26.0, 4.0],
        [-26.0, -4.0]
    ]);
    let contour = json!({"type": "contour", "path": path, "side": "inside", "depth": 3.0,
                         "step_down": 1.0, "top": 8.5});
    let region = json!([{"path": path, "side": "inside", "depth": 3.0, "top": 8.5},
                        {"path": [[-10.0, -3.0], [-5.0, -3.0], [-5.0, 3.0], [-10.0, 3.0], [-10.0, -3.0]],
                         "side": "inside", "depth": 3.0, "top": 8.5}]);
    vec![
        (
            "bore",
            json!({"type": "bore", "points": [[-20.0, 0.0]], "diameter": 8.0, "depth": 3.0,
                        "helix_pitch": 0.5, "top": 8.5}),
            [-20.0, 0.0],
        ),
        (
            "drill",
            json!({"type": "drill", "points": [[-12.0, 0.0], [-20.0, 0.0]], "depth": 3.0,
                         "peck": 1.0, "retract": 1.0, "order": "shortest", "top": 8.5}),
            [-20.0, 0.0],
        ),
        ("contour", contour.clone(), [-20.0, 2.5]),
        (
            "led in",
            with(contour.clone(), json!({"lead_in": 1.0, "lead_out": 1.0})),
            [-20.0, 2.5],
        ),
        (
            "spiral",
            with(contour.clone(), json!({"spiral": true})),
            [-20.0, 2.5],
        ),
        (
            "ramped",
            with(contour.clone(), json!({"ramp": 5.0})),
            [-20.0, 2.5],
        ),
        (
            "picked",
            with(contour.clone(), json!({"regions": region})),
            [-20.0, 2.5],
        ),
        (
            "by level",
            with(contour, json!({"regions": region, "order": "level"})),
            [-20.0, 2.5],
        ),
    ]
}

#[test]
fn on_a_bar_they_go_down_through_the_uncut_stock_in_steps() {
    for (kind, op, at) in on_the_bar() {
        let tp = marcam::plan(&bar_job(vec![op])).unwrap().remove(0);
        let surface = |_: f64, y: f64| (12.5f64 * 12.5 - y * y).max(0.0).sqrt();
        // (the rapid down, the pecks, and no more than a step at once)
        let left = cut(&bar_moves(&tp), R, 1.07, &surface);
        let z = left(at[0], at[1]);
        assert!((z - 5.5).abs() < 1e-3, "{kind}: its floor {z}");
    }
}

#[test]
fn on_a_bar_cut_down_to_their_top_they_start_there() {
    let cleared = json!({"type": "pocket", "rect": [-32.0, -9.0, -2.0, 9.0], "depth": 4.0,
                         "step_down": 1.0, "stepover": 0.4});
    for (kind, op, _) in on_the_bar() {
        let tp = marcam::plan(&bar_job(vec![cleared.clone(), op]))
            .unwrap()
            .remove(0);
        let at = tp
            .moves
            .iter()
            .rposition(|m| matches!(m, Move::Operation { .. }))
            .unwrap();
        let (s, c) = 60f64.to_radians().sin_cos();
        let high = tp.moves[at..]
            .iter()
            .filter_map(|m| match m {
                Move::Pose {
                    tip, feed: Some(_), ..
                } => Some(tip[1] * s + tip[2] * c),
                _ => None,
            })
            .fold(f64::NEG_INFINITY, f64::max);
        // (a ramp and a helix come in from a little over the top)
        assert!(high < 9.51, "{kind}: cuts {high} out");
    }
}

/// (Machine safety) Posted without the operation that cleared the stock above its top, each would
/// rapid into it: such an NC export is not written, whether it was cleared in the same output or in one
/// before. With that one in an export before it, or nothing cut before it, it is.
#[test]
fn on_a_bar_one_set_down_is_not_exported_without_what_cleared_above_it() {
    let cleared = json!({"type": "pocket", "rect": [-32.0, -9.0, -2.0, 9.0], "depth": 4.0,
                         "step_down": 1.0, "stepover": 0.4});
    let left = |job: &Job, n: u32, before: &dyn Fn(u32) -> bool| {
        let tps = marcam::plan(job).unwrap();
        marcam::export::left_out_of(job, &tps, &|k| k == n, before)
    };
    for (kind, op, _) in on_the_bar() {
        let one = bar_job(vec![cleared.clone(), op.clone()]);
        for job in [one.clone(), apart(one)] {
            assert_eq!(left(&job, 1, &|_| false), [(1, vec![0])], "{kind}");
            assert!(
                left(&job, 1, &|k| k == 0).is_empty(),
                "{kind}: exported before"
            );
        }
        assert!(
            left(&bar_job(vec![op]), 0, &|_| false).is_empty(),
            "{kind}: alone"
        );
    }
}

/// (Machine safety) The same on a block: a drill too, whether what cleared above it is in its output
/// or in one before (an output before was not counted for a drill).
#[test]
fn on_a_block_one_set_down_is_not_exported_without_what_cleared_above_it() {
    let drill = |top: f64| {
        json!({"type": "drill", "points": [[30.0, 20.0]], "depth": 3.0, "peck": 1.0,
               "retract": 1.0, "top": top})
    };
    let left = |job: &Job| {
        let tps = marcam::plan(job).unwrap();
        marcam::export::left_out_of(job, &tps, &|k| k == 1, &|_| false)
    };
    for (kind, op) in [
        ("drill", drill(-4.0)),
        ("bore", bore(-4.0)),
        ("pocket", pocket(-4.0)),
        ("contour", contour(-4.0, json!({}))),
    ] {
        let one = job([-10.0, 0.0], vec![face(4.0), op]);
        for job in [one.clone(), apart(one)] {
            assert_eq!(left(&job), [(1, vec![0])], "{kind}");
        }
    }
    // (from the block's top it needs nothing cleared)
    let whole = job([-10.0, 0.0], vec![face(4.0), drill(0.0)]);
    assert!(left(&apart(whole)).is_empty());
}

/// A contour's outline on the bar as a picked region.
fn on_bar(x: [f64; 2], y: [f64; 2], top: f64, depth: f64) -> Value {
    let path = [
        [x[0], y[0]],
        [x[1], y[0]],
        [x[1], y[1]],
        [x[0], y[1]],
        [x[0], y[0]],
    ];
    json!({"path": path, "side": "inside", "depth": depth, "top": top})
}

/// (review of the fix on a bar, each a case it had wrong)
#[test]
fn on_a_bar_the_stock_is_looked_up_where_the_tool_goes() {
    let surface = |_: f64, y: f64| (12.5f64 * 12.5 - y * y).max(0.0).sqrt();
    let base = json!({"type": "contour", "side": "inside", "depth": 3.0, "step_down": 1.0,
                      "top": 8.5, "path": []});
    // down the bar's side, where the stock is highest at the tool's edge
    for y in [9.5, 11.0, 12.0] {
        let top = surface(0.0, y) - 2.0;
        let op = with(
            base.clone(),
            json!({"path": [[-30.0, y], [-10.0, y]], "open": true,
                                           "side": "on", "top": top, "depth": 1.0}),
        );
        let tp = marcam::plan(&bar_job(vec![op])).unwrap().remove(0);
        // (no rapid into it: what one pass takes at the edge is as steep as the bar is there)
        let _ = cut(&bar_moves(&tp), R, 9.0, &surface);
    }
    // a second outline under the first one's floor starts there, not at the bar's surface
    let (x, y) = ([-26.0, -14.0], [-4.0, 4.0]);
    let stacked = json!([on_bar(x, y, 12.5, 4.0), on_bar(x, y, 8.5, 3.0)]);
    let tp = marcam::plan(&bar_job(vec![with(
        base.clone(),
        json!({"regions": stacked}),
    )]))
    .unwrap()
    .remove(0);
    let down = bar_moves(&tp)
        .windows(2)
        .filter(|w| !w[1].1 && w[1].0[2] < w[0].0[2] - 0.5)
        .count();
    assert_eq!(down, 7, "4 levels and 3");
    // a mark under standing stock is pecked down to
    let mark = json!({"type": "drill", "points": [[-20.0, 0.0]], "depth": 3.0, "peck": 1.0,
                      "retract": 1.0, "mark": 0.5, "top": 8.5});
    let tp = marcam::plan(&bar_job(vec![mark])).unwrap().remove(0);
    let left = cut(&bar_moves(&tp), R, 1.07, &surface);
    assert!((left(-20.0, 0.0) - 8.0).abs() < 1e-3);
}

#[test]
fn on_a_bar_stock_cleared_in_an_output_before_counts() {
    let cleared = json!({"type": "pocket", "rect": [-32.0, -9.0, -2.0, 9.0], "depth": 4.0,
                         "step_down": 1.0, "stepover": 0.4});
    for (kind, op, _) in on_the_bar() {
        let ops = vec![cleared.clone(), op];
        let one = marcam::plan(&bar_job(ops.clone())).unwrap().remove(0);
        let two = marcam::plan(&apart(bar_job(ops))).unwrap().remove(1);
        let cuts = |tp: &Toolpath| bar_moves(tp).iter().filter(|m| !m.1).count();
        let first = marcam::plan(&bar_job(vec![cleared.clone()]))
            .unwrap()
            .remove(0);
        assert_eq!(cuts(&two), cuts(&one) - cuts(&first), "{kind}");
    }
}

fn contour(top: f64, more: Value) -> Value {
    with(
        json!({"type": "contour", "side": "inside", "depth": 3.0, "step_down": 1.0, "top": top,
               "path": [[20.0, 12.0], [40.0, 12.0], [40.0, 28.0], [20.0, 28.0], [20.0, 12.0]]}),
        more,
    )
}

/// Ways a contour is cut, and a point each cuts.
fn contours() -> Vec<(&'static str, Value, [f64; 2])> {
    let small = json!([
        [5.0, 5.0],
        [12.0, 5.0],
        [12.0, 12.0],
        [5.0, 12.0],
        [5.0, 5.0]
    ]);
    let big = contour(-4.0, json!({}))["path"].clone();
    let regions = json!([{"path": small, "side": "inside", "depth": 3.0, "top": -2.0},
                         {"path": big, "side": "inside", "depth": 3.0, "top": -4.0}]);
    let inside = [21.5, 20.0];
    vec![
        ("inside", contour(-4.0, json!({})), inside),
        (
            "outside",
            contour(-4.0, json!({"side": "outside"})),
            [18.5, 20.0],
        ),
        ("on it", contour(-4.0, json!({"side": "on"})), [20.0, 20.0]),
        (
            "led in",
            contour(-4.0, json!({"lead_in": 1.5, "lead_out": 1.5})),
            inside,
        ),
        ("spiral", contour(-4.0, json!({"spiral": true})), inside),
        ("ramped", contour(-4.0, json!({"ramp": 5.0})), inside),
        (
            "passes",
            contour(-4.0, json!({"xy_passes": 2, "spring_pass": true})),
            inside,
        ),
        (
            "tabs",
            contour(-4.0, json!({"tabs": 2, "tab_height": 1.0})),
            [21.5, 13.5],
        ),
        (
            "clearing the rest",
            contour(-4.0, json!({"clear_rest": true})),
            [30.0, 20.0],
        ),
        ("picked", contour(-4.0, json!({"regions": regions})), inside),
        (
            "by level",
            contour(-4.0, json!({"regions": regions, "order": "level"})),
            inside,
        ),
    ]
}

#[test]
fn a_contour_set_down_in_the_block_clears_it_in_steps() {
    for (name, op, at) in contours() {
        let tp = plan(&job([-10.0, 0.0], vec![op]));
        let left = cut(&vise_moves(&tp), R, 1.02, &|_, _| 0.0);
        let z = left(at[0], at[1]);
        assert!((z + 7.0).abs() < 1e-6, "{name}: its floor {z}");
    }
    let tp = plan(&job([-10.0, 8.0], vec![contour(0.0, json!({}))]));
    let _ = cut(&vise_moves(&tp), R, 1.02, &|_, _| 8.0);
}

#[test]
fn a_contour_where_the_stock_was_faced_starts_at_its_top() {
    for in_process in [true, false] {
        let op = contour(-4.0, json!({"in_process": in_process}));
        let zs = heights(&plan(&job([-10.0, 0.0], vec![face(4.0), op])));
        assert_eq!(zs, [-5.0, -6.0, -7.0], "{in_process}");
    }
}

/// A block 20 x 12 x 10 with a step round its upper half: 16 x 8 above Z-5.
fn stepped() -> marcam::mesh::Mesh {
    boxes(&[
        ([20.0, 14.0, -10.0], [40.0, 26.0, -5.0]),
        ([22.0, 16.0, -5.0], [38.0, 24.0, 0.0]),
    ])
}

fn boxes(all: &[([f64; 3], [f64; 3])]) -> marcam::mesh::Mesh {
    let mut tris = Vec::new();
    for (lo, hi) in all {
        let p = |k: usize| [0, 1, 2].map(|i| if (k >> i) & 1 == 0 { lo[i] } else { hi[i] });
        for [a, b, c, d] in [
            [0, 2, 3, 1],
            [4, 5, 7, 6],
            [0, 1, 5, 4],
            [2, 6, 7, 3],
            [0, 4, 6, 2],
            [1, 3, 7, 5],
        ] {
            tris.push([p(a), p(b), p(c)]);
            tris.push([p(a), p(c), p(d)]);
        }
    }
    marcam::mesh::Mesh {
        triangles: tris,
        faces: Vec::new(),
    }
}

#[test]
fn an_outline_set_down_in_the_block_clears_it_in_steps() {
    let op = |top: f64, more: Value| {
        with(
            json!({"type": "outline", "side": "outside", "step_down": 1.0, "top": top, "bottom": -9.0}),
            more,
        )
    };
    let planned = |ops: Vec<Value>| {
        let job = job([-10.0, 0.0], ops);
        let tp = marcam::plan_with_mesh(&job, Some(&stepped()))
            .unwrap()
            .remove(0);
        assert!(
            !tp.notes.join(" ").contains("rapid descent"),
            "{:?}",
            tp.notes
        );
        tp
    };
    for more in [
        json!({}),
        json!({"wide": 1}),
        json!({"ramp": 5.0}),
        json!({"tabs": 2}),
    ] {
        let tp = planned(vec![op(-6.0, more.clone())]);
        let left = cut(&vise_moves(&tp), R, 1.02, &|_, _| 0.0);
        // (round the lower half, from the top: the step above it is not its to cut)
        assert!(
            (left(18.5, 14.0) + 9.0).abs() < 1e-6,
            "{more}: {}",
            left(18.5, 14.0)
        );
        let step = left(21.0, 20.0);
        assert!(
            step.is_nan() || step == 0.0,
            "{more}: the step's stock {step}"
        );
    }
    let zs = heights(&planned(vec![face(6.0), op(-6.0, json!({}))]));
    assert_eq!(zs, [-7.0, -8.0, -9.0]);
}

/// (review: round its first level's loops only, it plunged where a wall starts lower down)
#[test]
fn an_outline_steps_down_where_a_wall_starts_below_its_top() {
    let boss = ([28.0, 18.0, -5.0], [32.0, 22.0, 0.0]);
    let base = ([20.0, 12.0, -10.0], [40.0, 28.0, -5.0]);
    for (name, mesh) in [
        ("a low part", boxes(&[base])),
        ("a boss on a wide flange", boxes(&[base, boss])),
    ] {
        for more in [
            json!({}),
            json!({"wide": 1}),
            json!({"ramp": 5.0}),
            json!({"tabs": 2}),
        ] {
            let op = with(
                json!({"type": "outline", "side": "outside", "step_down": 1.0, "top": -3.0,
                       "bottom": -9.0}),
                more.clone(),
            );
            let of = |ops| {
                marcam::plan_with_mesh(&job([-10.0, 0.0], ops), Some(&mesh))
                    .unwrap()
                    .remove(0)
            };
            let tp = of(vec![op.clone()]);
            assert!(
                !tp.notes.join(" ").contains("rapid descent"),
                "{name} {more}"
            );
            let left = cut(&vise_moves(&tp), R, 1.02, &|_, _| 0.0);
            let wall = left(18.5, 13.0);
            assert!((wall + 9.0).abs() < 1e-6, "{name} {more}: {wall}");
            // (faced to its top: nothing over it, a ramp's start half a step up aside)
            let zs = heights(&of(vec![face(3.0), op]));
            assert!(zs.iter().all(|&z| z < -2.4), "{name} {more}: {zs:?}");
        }
    }
}

/// (review: what a ball left beside its path, and the stock over high tabs, were gone down through
/// again, in air)
#[test]
fn an_outline_does_not_go_round_twice() {
    let mesh = boxes(&[([20.0, 12.0, -10.0], [40.0, 28.0, 0.0])]);
    let op = |more| {
        with(
            json!({"type": "outline", "side": "outside", "step_down": 1.0, "top": -4.0,
                   "bottom": -9.0}),
            more,
        )
    };
    let rounds = |more: Value| {
        let job = job([-10.0, 0.0], vec![op(more)]);
        let tp = marcam::plan_with_mesh(&job, Some(&mesh)).unwrap().remove(0);
        // (each round ends with the tool going up)
        let up = |w: &[([f64; 3], bool)]| w[1].1 && w[1].0[2] > w[0].0[2] + 0.5;
        vise_moves(&tp).windows(2).filter(|w| up(w)).count()
    };
    assert_eq!(rounds(json!({})), 9);
    assert_eq!(rounds(json!({"tool": 3, "step_down": 0.1})), 90);
    let (low, high) = (
        json!({"tabs": 2, "tab_height": 1.0}),
        json!({"tabs": 2, "tab_height": 7.0}),
    );
    assert_eq!(rounds(high), rounds(low));
}
