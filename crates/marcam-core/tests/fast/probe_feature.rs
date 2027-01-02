//! Probe features: a bore, pocket or boss machined into the stock in one setup for the operator
//! to probe in a later one. Its place is the user's (`probe` on the operation); the work zero of
//! a later setup can be put on its centre, followed through the carries. marcam writes no
//! probing G-code.

use marcam::job::Job;
use marcam::project::Project;
use serde_json::{json, Value};
use std::path::Path;

use crate::common::root;

/// The plate (60 x 40 x 10, top at Z0): setup 1 cuts the probe feature `kind`; setup 2 is the block
/// turned over about Y, its work zero on the feature.
fn project(kind: &str) -> Value {
    let text = std::fs::read_to_string(root().join("examples/plate/plate.marcam.toml")).unwrap();
    let (p, _) = Project::from_json_any(&text).unwrap();
    let mut v = serde_json::to_value(&p).unwrap();
    let s1 = v["setups"][0].clone();
    let (w, h) = match kind {
        "bore" => (6.0, 6.0),
        "boss" => (8.0, 8.0),
        _ => (10.0, 7.0),
    };
    let op = json!({
        "id": "p1", "type": "probe_feature", "shape": kind, "tool": 1, "x": 50.0, "y": 15.0,
        "width": w, "height": h, "depth": 3.0, "step_down": 1.5, "stepover": 0.4,
        "feed": 300.0, "plunge_feed": 60.0
    });
    v["setups"][0]["operations"] = json!([op]);
    v["setups"][0]["outputs"] = json!([{"name": "top", "title": "top", "operations": ["p1"]}]);
    let mut s2 = s1.clone();
    s2["id"] = json!("vise2");
    s2["stock"] = json!({"shape": "from_previous", "turn": "y180"});
    s2["operations"] = json!([]);
    s2["outputs"] = json!([]);
    s2["post"] = json!({"zero": {"on": "feature", "op": "p1"}, "origin": [1.0, 0.0, 0.0]});
    v["setups"] = json!([v["setups"][0], s2]);
    v
}

fn jobs(v: &Value, dir: &Path) -> Vec<(String, Job)> {
    let libs = marcam::profiles::builtin_libraries();
    marcam::project::jobs_from_any_with(&v.to_string(), &libs, &|src| src.load(dir).ok()).unwrap()
}

#[test]
fn the_zero_follows_the_feature_through_a_turn_over() {
    let dir = root().join("examples/plate");
    for kind in ["bore", "pocket", "boss"] {
        let js = jobs(&project(kind), &dir);
        // setup 1 cuts it where the user put it (X 50, Y 15), whatever the op's own numbers say
        let tps = marcam::plan(&js[0].1).unwrap();
        let m = marcam::profiles::builtin_machine("makera-carvera-4axis").unwrap();
        let g: String = tps.iter().map(|tp| marcam::post(tp, &m.post)).collect();
        // (the G-code's X and Y words, each cutting move)
        let word = |c: char| -> Vec<f64> {
            g.lines()
                .filter(|l| l.starts_with("G1") || l.starts_with("G2") || l.starts_with("G3"))
                .flat_map(|l| l.split_whitespace())
                .filter_map(|w| w.strip_prefix(c).and_then(|v| v.parse().ok()))
                .collect()
        };
        let (xs, ys) = (word('X'), word('Y'));
        assert!(!xs.is_empty(), "{kind}: nothing cut");
        let (x0, x1) = (
            xs.iter().cloned().fold(1e9, f64::min),
            xs.iter().cloned().fold(-1e9, f64::max),
        );
        let y1 = ys.iter().cloned().fold(-1e9, f64::max);
        assert!(
            x0 > 35.0 && x1 < 60.5 && y1 < 25.5,
            "{kind}: cut X {x0}..{x1}, Y up to {y1}"
        );
        // setup 2, over about Y: X mirrored about 30 (50 -> 10), Y as it was; plus the 1 mm offset
        let o = marcam::work_zero::resolve(&js[1].1, None).unwrap();
        assert_eq!(o, [11.0, 15.0, 0.0], "{kind}");
        // no probing code anywhere
        assert!(
            !g.contains("G38") && !g.contains("G10"),
            "{kind}: probing code in the G-code"
        );
    }
}

#[test]
fn a_zero_on_a_feature_that_is_gone_says_so() {
    let dir = root().join("examples/plate");
    let mut v = project("bore");
    v["setups"][0]["operations"] = json!([]);
    v["setups"][0]["outputs"] = json!([]);
    let js = jobs(&v, &dir);
    let e = marcam::work_zero::resolve(&js[1].1, None).unwrap_err();
    assert!(e.contains("probe feature"), "{e}");
}

#[test]
fn a_bad_feature_is_refused() {
    let dir = root().join("examples/plate");
    let mut v = project("bore");
    v["setups"][0]["operations"][0]["width"] = json!(0.0);
    let libs = marcam::profiles::builtin_libraries();
    let e = marcam::project::jobs_from_any_with(&v.to_string(), &libs, &|s| s.load(&dir).ok())
        .unwrap_err();
    assert!(e.contains("diameter"), "{e}");
}

#[test]
fn the_fixture_the_app_test_opens_puts_the_zero_on_the_turned_over_hole() {
    let path = root().join("tests/fixtures/probe_feature/probe_feature.marcam.toml");
    let text = std::fs::read_to_string(path).unwrap();
    let libs = marcam::profiles::builtin_libraries();
    let js = marcam::project::jobs_from_any_with(&text, &libs, &|_| None).unwrap();
    assert_eq!(js.len(), 2);
    assert_eq!(
        marcam::work_zero::resolve(&js[1].1, None).unwrap(),
        [10.0, 15.0, 0.0]
    );
}

#[test]
fn a_probe_feature_without_a_stepover_takes_the_default() {
    // (the registry's optional 0.4, which the form leaves out of the project)
    let op: marcam::job::Operation = serde_json::from_value(json!({
        "type": "probe_feature", "tool": 1, "x": 5.0, "y": 5.0, "width": 6.0, "depth": 3.0,
        "step_down": 1.5, "feed": 300.0, "plunge_feed": 60.0
    }))
    .unwrap();
    assert!(matches!(op, marcam::job::Operation::ProbeFeature(p) if p.stepover == 0.4));
}

/// The bar fixture: setup 1 mills a probe hole at A 60, 20 mm from the front; setup 2 is the bar
/// turned end for end, its zero on that hole.
pub(crate) fn bar(extra_op: bool) -> Value {
    let text =
        std::fs::read_to_string(root().join("tests/fixtures/probe_feature/probe_bar.marcam.toml"))
            .unwrap();
    let (p, _) = Project::from_json_any(&text).unwrap();
    let mut v = serde_json::to_value(&p).unwrap();
    if extra_op {
        // a second hole, cut in setup 2 at A 90 (the program there is written from A0 at the
        // first hole's angle)
        v["setups"][1]["operations"] = json!([{
            "id": "p2", "type": "probe_feature", "shape": "bore", "tool": 1, "x": -20.0, "y": 0.0,
            "index_a": 90.0, "width": 4.0, "depth": 3.0, "step_down": 1.0, "stepover": 0.4,
            "feed": 300.0, "plunge_feed": 60.0
        }]);
        v["setups"][1]["outputs"] =
            json!([{"name": "second", "title": "second", "reset_a": true, "operations": ["p2"]}]);
    }
    v
}

#[test]
fn on_the_bar_the_zero_follows_the_hole_in_x_and_angle() {
    let dir = root().join("tests/fixtures/probe_feature");
    let js = jobs(&bar(false), &dir);
    // setup 1: the hole's own X, and A0 at A 60
    let z = marcam::work_zero::resolve(&js[0].1, None).unwrap();
    assert_eq!(z, [0.0; 3], "no zero said there: the bar's front");
    // setup 2: the bar turned end for end about Y: the hole 20 mm from the old front is 20 mm
    // from the old back, which is now at X -60; the angle (60 from up) is mirrored (120)
    let z = marcam::work_zero::resolve(&js[1].1, None).unwrap();
    assert_eq!(z, [-40.0, 0.0, 0.0]);
    assert_eq!(marcam::work_zero::zero_a(&js[1].1), Some(120.0));
}

#[test]
fn on_the_bar_the_program_is_written_from_a_zero_at_the_hole() {
    let dir = root().join("tests/fixtures/probe_feature");
    let js = jobs(&bar(true), &dir);
    let tps = marcam::plan(&js[1].1).unwrap();
    let m = marcam::profiles::builtin_machine("makera-z1-4axis").unwrap();
    let g: String = tps.iter().map(|tp| marcam::post(tp, &m.post)).collect();
    // A 90 in the setup is A -30 from the zero at A 120; X from X0 at the hole; A is not
    // zeroed where the program starts (the operator sets A0 on the hole)
    assert!(g.contains("A-30.000"), "{g}");
    assert!(!g.contains("G92 A0 (re-zero"), "{g}");
    // every A word is from that zero: the hole's own moves (poses at A 90 in the setup) too
    assert!(!g.contains("A90.000"), "{g}");
    // (the program's end: A back to the whole turn it is nearest, the probed zero again; the
    // G92 A0 there, as in every program that ends off A 0, moves nothing)
    let end = g.rfind("G92 A0 (A at a whole turn").expect("the end's G92");
    assert!(g[..end].trim_end().ends_with("G0 A-0.000"), "{g}");
    assert_eq!(g.matches("G92").count(), 1, "{g}");
    assert!(g.contains("set A0 at its angle"), "{g}");
    assert!(!g.contains("G38") && !g.contains("G10 L20"));
}

#[test]
fn a_zero_on_a_bar_hole_in_a_vise_setup_is_left_to_the_vise() {
    // (the vise fixture still resolves as before: an X and Y, no A)
    let dir = root().join("examples/plate");
    let js = jobs(&project("bore"), &dir);
    assert_eq!(marcam::work_zero::zero_a(&js[1].1), None);
}

/// What a flat tool of radius `r` cuts as the moves go, `(x, across, height, rapid)` each, into a
/// stock `top(x, across)` high on a 0.5 mm grid: the rest's height at a point; no rapid may cut
/// and no feed take more than `bite` at once.
pub(crate) fn cut(
    moves: &[([f64; 3], bool)],
    r: f64,
    bite: f64,
    top: &dyn Fn(f64, f64) -> f64,
) -> impl Fn(f64, f64) -> f64 {
    let cell = 0.5;
    let key = move |v: f64| (v / cell).round() as i64;
    let mut left: std::collections::HashMap<(i64, i64), f64> = Default::default();
    let n = key(r);
    for w in moves.windows(2) {
        let (a, (b, rapid)) = (w[0].0, w[1]);
        let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        let steps = (len / 0.25).ceil().max(1.0) as usize;
        // (what one move takes off a cell, all along it)
        let mut before: std::collections::HashMap<(i64, i64), f64> = Default::default();
        for k in 0..=steps {
            let t = k as f64 / steps as f64;
            let p = [a[0] + t * d[0], a[1] + t * d[1], a[2] + t * d[2]];
            for i in key(p[0]) - n..=key(p[0]) + n {
                for j in key(p[1]) - n..=key(p[1]) + n {
                    let (x, y) = (i as f64 * cell, j as f64 * cell);
                    if (x - p[0]).hypot(y - p[1]) > r - 0.05 {
                        continue;
                    }
                    let z = left.entry((i, j)).or_insert_with(|| top(x, y));
                    if *z > p[2] + 1e-6 {
                        let was = *before.entry((i, j)).or_insert(*z);
                        assert!(!rapid, "a rapid into the stock at {p:?}, {was} high");
                        assert!(was - p[2] <= bite, "{} mm at once at {p:?}", was - p[2]);
                        *z = p[2];
                    }
                }
            }
        }
    }
    let fresh: Vec<((i64, i64), f64)> = left.into_iter().collect();
    move |x, y| {
        let k = (key(x), key(y));
        fresh
            .iter()
            .find(|(c, _)| *c == k)
            .map_or(f64::NAN, |c| c.1)
    }
}

/// A vise program's moves for [`cut`].
pub(crate) fn vise_moves(tp: &marcam::toolpath::Toolpath) -> Vec<([f64; 3], bool)> {
    use marcam::toolpath::Move;
    let mut at = [0.0, 0.0, 50.0];
    let mut out = vec![(at, true)];
    for m in &tp.moves {
        match *m {
            Move::Rapid3 { x, y, z } => {
                at = [x.unwrap_or(at[0]), y.unwrap_or(at[1]), z.unwrap_or(at[2])];
                out.push((at, true));
            }
            Move::Line3 { x, y, z, .. } => {
                at = [x, y, z];
                out.push((at, false));
            }
            _ => {}
        }
    }
    out
}

/// A program's moves on the bar at A 60 for [`cut`]: along it, across, and out from the axis.
pub(crate) fn bar_moves(tp: &marcam::toolpath::Toolpath) -> Vec<([f64; 3], bool)> {
    use marcam::toolpath::Move;
    let (s, c) = 60f64.to_radians().sin_cos();
    let mut moves = Vec::new();
    for m in &tp.moves {
        if let Move::Pose { tip, feed, .. } = m {
            let across = tip[1] * c - tip[2] * s;
            moves.push(([tip[0], across, tip[1] * s + tip[2] * c], feed.is_none()));
        }
    }
    moves
}

fn with_top(kind: &str, top: Value) -> Value {
    let mut v = project(kind);
    v["setups"].as_array_mut().unwrap().truncate(1);
    v["setups"][0]["operations"][0]["top"] = top;
    v
}

fn tool_r(job: &Job) -> f64 {
    match job.tools.iter().find(|t| t.number == 1).unwrap().shape {
        marcam::job::ToolShape::Flat { diameter } => diameter / 2.0,
        _ => panic!("a flat tool"),
    }
}

#[test]
fn a_top_at_the_stocks_is_the_same_program_as_none() {
    let dir = root().join("examples/plate");
    let m = marcam::profiles::builtin_machine("makera-carvera-4axis").unwrap();
    for kind in ["bore", "pocket", "boss"] {
        let g = |top: Value| -> String {
            let tps = marcam::plan(&jobs(&with_top(kind, top), &dir)[0].1).unwrap();
            tps.iter().map(|tp| marcam::post(tp, &m.post)).collect()
        };
        assert_eq!(g(Value::Null), g(json!(0.0)), "{kind}");
    }
}

#[test]
fn a_feature_set_down_in_the_stock_clears_what_stands_above_it() {
    let dir = root().join("examples/plate");
    for kind in ["bore", "pocket", "boss"] {
        let job = &jobs(&with_top(kind, json!(-4.0)), &dir)[0].1;
        let tps = marcam::plan(job).unwrap();
        let notes = tps[0].notes.join("\n");
        assert!(!notes.contains("rapid descent"), "{kind}: {notes}");
        // (1.5 mm a pass; the bore's helix 0.5 mm a turn)
        let bite = 1.55;
        let left = cut(&vise_moves(&tps[0]), tool_r(job), bite, &|_, _| 0.0);
        // the feature is 3 deep from Z-4: the middle of the hole, or the ring and the post
        if kind == "boss" {
            assert!((left(50.0, 15.0) + 4.0).abs() < 1e-6, "the post's top");
            assert!((left(57.0, 15.0) + 7.0).abs() < 1e-6, "the ring's floor");
        } else {
            assert!((left(50.0, 15.0) + 7.0).abs() < 1e-6, "{kind}: its floor");
        }
    }
}

#[test]
fn a_feature_under_a_pocket_cut_before_it_starts_at_that_pockets_floor() {
    let dir = root().join("examples/plate");
    let mut v = with_top("bore", json!(-4.0));
    let pocket = json!({
        "id": "before", "type": "pocket", "tool": 1, "rect": [42.0, 7.0, 58.0, 23.0],
        "depth": 4.0, "step_down": 1.0, "stepover": 0.4, "feed": 300.0, "plunge_feed": 60.0
    });
    v["setups"][0]["operations"]
        .as_array_mut()
        .unwrap()
        .insert(0, pocket);
    v["setups"][0]["outputs"][0]["operations"] = json!(["before", "p1"]);
    let tps = marcam::plan(&jobs(&v, &dir)[0].1).unwrap();
    let at = tps[0]
        .moves
        .iter()
        .rposition(|m| matches!(m, marcam::toolpath::Move::Operation { .. }))
        .unwrap();
    let highest = tps[0].moves[at..]
        .iter()
        .filter_map(|m| match m {
            marcam::toolpath::Move::Line3 { z, .. } => Some(*z),
            _ => None,
        })
        .fold(f64::MIN, f64::max);
    assert!(highest < -3.4, "it cuts air from Z{highest}");
}

#[test]
fn a_top_below_the_stock_is_refused() {
    let dir = root().join("examples/plate");
    for kind in ["bore", "pocket", "boss"] {
        let e = marcam::plan(&jobs(&with_top(kind, json!(-10.0)), &dir)[0].1).unwrap_err();
        assert!(e.to_string().contains("bottom of the stock"), "{kind}: {e}");
    }
}

#[test]
fn on_the_bar_a_feature_set_down_clears_what_stands_above_it() {
    let dir = root().join("tests/fixtures/probe_feature");
    for kind in ["bore", "pocket", "boss"] {
        let mut v = bar(false);
        let op = &mut v["setups"][0]["operations"][0];
        op["shape"] = json!(kind);
        op["top"] = json!(9.0);
        op["height"] = json!(5.0);
        op["ring"] = json!(4.0);
        let job = &jobs(&v, &dir)[0].1;
        let tps = marcam::plan(job).unwrap();
        let moves = bar_moves(&tps[0]);
        assert!(moves.len() > 10, "{kind}: {} moves", moves.len());
        let bar = |_: f64, y: f64| (12.5f64 * 12.5 - y * y).max(0.0).sqrt();
        let left = cut(&moves, tool_r(job), 1.3, &bar);
        if kind == "boss" {
            assert!((left(-20.0, 0.0) - 9.0).abs() < 1e-3, "the post's top");
            assert!((left(-16.0, 0.0) - 6.0).abs() < 1e-3, "the ring's floor");
        } else {
            assert!((left(-20.0, 0.0) - 6.0).abs() < 1e-3, "{kind}: its floor");
        }
    }
}
