//! A flat pocket on a round bar, indexed: the bar stands above the pocket's rim, so it is cleared
//! down to the rim first, a step-down at a time (it went by rapid to the rim, through the bar).

use marcam::dexel::{replay, Dexel, ToolSolid};
use marcam::{limits_for, plan, post, verify_gcode, Job, Move, Toolpath};
use serde_json::{json, Value};

const R: f64 = 3.175 / 2.0;
const BAR: f64 = 15.0;
const RIM: f64 = 10.0;

fn job(stock: Value, ops: Value) -> Job {
    let ids: Vec<Value> = ops
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["id"].clone())
        .collect();
    let project = json!({
        "schema_version": "0.2", "name": "bar", "models": [],
        "tools": [{"number": 1, "description": "3.175 flat", "kind": "flat", "diameter": 2.0 * R, "flute_length": 30, "stickout": 35}],
        "setups": [{
            "id": "s1", "kind": "indexed", "machine": "makera-z1-4axis",
            "stock": stock,
            "clearance": 3.0, "holding": {"kind": "rotary_chuck", "tailstock": false},
            "part": [], "spindle_rpm": 12000,
            "operations": ops,
            // (each in a file of its own: what one file left is seen by the next)
            "outputs": ids.iter().map(|i| json!({"name": i, "title": i, "operations": [i]})).collect::<Vec<_>>()
        }]
    });
    let libs = marcam::profiles::builtin_libraries();
    marcam::project::jobs_from_any_with(&project.to_string(), &libs, &|_| None)
        .unwrap()
        .remove(0)
        .1
}

fn bar() -> Value {
    json!({"shape": "cylinder", "radius": BAR, "length": 50.0})
}

/// A 16 x 10 pocket, its rim at `RIM`, 4 deep.
fn pocket(id: &str, index: f64, extra: Value) -> Value {
    let mut v = json!({"id": id, "type": "pocket", "tool": 1, "index_a": index, "top": RIM, "depth": 4.0,
        "paths": [[[-30.0, -5.0], [-14.0, -5.0], [-14.0, 5.0], [-30.0, 5.0], [-30.0, -5.0]]],
        "step_down": 1.0, "stepover": 0.4, "feed": 300.0, "plunge_feed": 60.0});
    for (k, e) in extra.as_object().unwrap() {
        v[k] = e.clone();
    }
    v
}

/// The bar faced down to the rim, over more than the pocket.
fn face(id: &str, index: f64) -> Value {
    json!({"id": id, "type": "pocket", "tool": 1, "index_a": index, "depth": BAR - RIM,
        "rect": [-34.0, -14.0, -10.0, 14.0], "step_down": 1.0, "stepover": 0.4, "feed": 300.0, "plunge_feed": 60.0})
}

fn solid() -> ToolSolid {
    ToolSolid {
        radius: R,
        ball: false,
        height: 30.0,
        cone: 0.0,
        tip: 0.0,
    }
}

/// Rapids through the bar, and the biggest bite against a full-width cut one step-down deep.
fn check(name: &str, job: &Job, tps: &[Toolpath]) {
    let z1 = marcam::profiles::builtin_machine("makera-z1-4axis").unwrap();
    for tp in tps {
        let issues = verify_gcode(&post(tp, &z1.post), &limits_for(tp, &z1.post));
        assert!(issues.is_empty(), "{name}: {:?}", &issues[..1]);
    }
    let segs = marcam::sim::segments(tps);
    let mut dx = Dexel::bar(job.stock.radius, job.stock.length, 0.1);
    let r = replay(&mut dx, &segs, &|_| Some(solid()), 0.1, 0.12);
    assert!(
        r.rapid_hits.is_empty(),
        "{name}: {} rapid(s) through the bar: {:?}",
        r.rapid_hits.len(),
        &r.rapid_hits[..r.rapid_hits.len().min(3)]
    );
    for (op, bite, at) in &r.worst_bite {
        // (a plunge, the tool's own area on rays 0.1 apart, is the most)
        let full = (2.0 * R).max(std::f64::consts::PI * R * R) * 1.6;
        assert!(*bite <= full, "{name}: op {op} takes {bite:.2} mm3/mm at move {at} (full width, one level: {full:.2})");
    }
}

/// The heights a plan's cuts run at, highest first.
fn levels(tp: &Toolpath, index: f64) -> Vec<f64> {
    let (s, c) = index.to_radians().sin_cos();
    let zs: Vec<f64> = tp
        .moves
        .iter()
        .filter_map(|m| match m {
            Move::Pose {
                tip, feed: Some(_), ..
            } => Some(s * tip[1] + c * tip[2]),
            _ => None,
        })
        .collect();
    let mut out: Vec<f64> = zs
        .windows(2)
        .filter(|w| (w[0] - w[1]).abs() < 1e-6)
        .map(|w| (w[0] * 1e3).round() / 1e3)
        .collect();
    out.sort_by(|a, b| b.total_cmp(a));
    out.dedup();
    out
}

fn kinds() -> Vec<(&'static str, Value)> {
    vec![
        ("loops", json!({})),
        ("loops, ramped", json!({"ramp": 3.0})),
        (
            "adaptive",
            json!({"adaptive": true, "stepover": 0.2, "ramp": 3.0}),
        ),
        (
            "a rectangle",
            json!({"paths": [], "rect": [-30.0, -5.0, -14.0, 5.0]}),
        ),
        (
            "regions",
            json!({"paths": [], "regions": [
            {"paths": [[[-30.0, -5.0], [-24.0, -5.0], [-24.0, 5.0], [-30.0, 5.0], [-30.0, -5.0]]], "top": RIM, "depth": 4.0},
            {"paths": [[[-20.0, -5.0], [-14.0, -5.0], [-14.0, 5.0], [-20.0, 5.0], [-20.0, -5.0]]], "top": RIM - 1.0, "depth": 3.0}]}),
        ),
    ]
}

#[test]
fn a_flat_pocket_in_a_bar_is_cleared_from_the_bars_top() {
    for (name, extra) in kinds() {
        for index in [0.0, 90.0, 215.0] {
            let name = format!("{name} at A{index}");
            let j = job(bar(), json!([pocket("p", index, extra.clone())]));
            let tps = plan(&j).unwrap();
            check(&name, &j, &tps);
            let z = levels(&tps[0], index);
            assert!(z[0] > BAR - 1.1 && z[0] < BAR, "{name}: {z:?}");
            assert!((z[z.len() - 1] - 6.0).abs() < 0.01, "{name}: {z:?}");
        }
    }
}

#[test]
fn where_the_bar_was_cut_down_to_the_rim_the_pocket_starts_there() {
    for (name, extra) in kinds() {
        for index in [0.0, 90.0] {
            let name = format!("{name} at A{index}, faced");
            let j = job(
                bar(),
                json!([face("f", index), pocket("p", index, extra.clone())]),
            );
            let tps = plan(&j).unwrap();
            check(&name, &j, &tps);
            let z = levels(&tps[1], index);
            // (the second region's rim is 1 mm further down, under stock)
            assert!(z[0] < RIM - 0.9 + 1e-6, "{name}: {z:?}");
        }
    }
    // faced at another angle: the bar still stands here
    let j = job(
        bar(),
        json!([face("f", 180.0), pocket("p", 0.0, json!({}))]),
    );
    let tps = plan(&j).unwrap();
    check("faced on the other side", &j, &tps);
    assert!(levels(&tps[1], 0.0)[0] > BAR - 1.1);
}

#[test]
fn a_pocket_in_the_bar_planned_from_the_cache_sees_what_comes_before() {
    let with = job(bar(), json!([face("f", 0.0), pocket("p", 0.0, json!({}))]));
    let mut without = with.clone();
    without.programs.remove(0);
    let mut cache = marcam::PlanCache::default();
    for j in [&with, &without, &with] {
        let got = marcam::plan_with_mesh_cached(j, None, &mut cache).unwrap();
        let want = plan(j).unwrap();
        for (g, w) in got.iter().zip(&want) {
            assert!(g.moves == w.moves);
        }
    }
}

/// The app check's pocket: its ramp down crosses a layer of the coarse stock's rays.
fn ramped() -> (Job, Vec<Toolpath>) {
    let mut p = pocket(
        "p",
        90.0,
        json!({"ramp": 3.0, "step_down": 0.4, "stepover": 0.5, "top": 7.0, "depth": 5.0}),
    );
    p["paths"] = json!([[
        [-30.0, -6.0],
        [-16.0, -6.0],
        [-16.0, 6.0],
        [-30.0, 6.0],
        [-30.0, -6.0]
    ]]);
    let j = job(
        json!({"shape": "cylinder", "radius": 14.5, "length": 50.0}),
        json!([p]),
    );
    let tps = plan(&j).unwrap();
    (j, tps)
}

/// The overloaded moves as the app has them, and as the coarse stock alone does.
fn heavy(job: &Job, tps: &[Toolpath]) -> (usize, usize) {
    let said: usize = marcam::heavy_bites(job, tps)
        .iter()
        .flatten()
        .map(|h| h.moves)
        .sum();
    let mut dx = Dexel::bar(job.stock.radius, job.stock.length, 0.2);
    let t = marcam::dexel::ToolSolid {
        height: 40.0,
        ..solid()
    };
    let r = replay(
        &mut dx,
        &marcam::sim::segments(tps),
        &|_| Some(t),
        0.25,
        0.2,
    );
    (said, r.heavy.iter().map(|h| h.moves).sum())
}

#[test]
fn a_ramp_across_a_layer_of_the_stocks_rays_is_not_overloaded() {
    let (j, tps) = ramped();
    let (said, coarse) = heavy(&j, &tps);
    assert!(coarse > 0, "nothing to confirm: the coarse stock has none");
    assert_eq!(said, 0);
}

#[test]
fn a_lone_overloaded_move_is_still_said() {
    // straight down into the bar, then one move full width 8 mm deep
    let deep = pocket(
        "p",
        0.0,
        json!({"top": BAR, "depth": 8.0, "step_down": 8.0}),
    );
    let j = job(bar(), json!([deep]));
    let whole = plan(&j).unwrap();
    let cuts = whole[0].moves.len();
    // (the plunge may be one the finer stock clears; the move after it is not)
    let few: Vec<(usize, usize)> = (1..cuts)
        .map(|n| {
            let mut tp = whole[0].clone();
            tp.moves.truncate(n);
            heavy(&j, &[tp])
        })
        .take_while(|h| h.1 <= marcam::dexel::FEW)
        .collect();
    assert!(few.iter().any(|h| h.0 == 1), "{few:?}");
}
