//! Probe features: a bore, pocket or boss machined into the stock in one setup for the operator
//! to probe in a later one. Its place is the user's (`probe` on the operation); the work zero of
//! a later setup can be put on its centre, followed through the carries. marcam writes no
//! probing G-code.

use marcam::job::Job;
use marcam::project::Project;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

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
fn bar(extra_op: bool) -> Value {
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
