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
fn a_probe_feature_is_for_vise_setups_only() {
    // (design: vise setups only, no 4th axis) refused on an indexed or a rotary setup, kind
    // stated or not
    let t = marcam::ops::find("probe_feature").unwrap();
    assert!(marcam::ops::fits_setup(&t, "vise"));
    assert!(!marcam::ops::fits_setup(&t, "indexed"));
    assert!(!marcam::ops::fits_setup(&t, "rotary"));
    let (p, _) = Project::from_json_any(
        &std::fs::read_to_string(root().join("examples/plate/plate.marcam.toml")).unwrap(),
    )
    .unwrap();
    let mut v = serde_json::to_value(&p).unwrap();
    v["setups"][0]["operations"] = json!([{
        "id": "p1", "type": "probe_feature", "tool": 1, "x": 50.0, "y": 15.0,
        "width": 6.0, "depth": 3.0, "step_down": 1.5, "stepover": 0.4,
        "feed": 300.0, "plunge_feed": 60.0
    }]);
    let check = |v: &Value| {
        let p: Project = serde_json::from_value(v.clone()).unwrap();
        p.check_operations()
    };
    // a block in a vise: fine, with the kind stated or left out
    assert!(
        check(&v).iter().all(|e| !e.contains("probe_feature")),
        "{:?}",
        check(&v)
    );
    v["setups"][0]["kind"] = json!("vise");
    assert!(check(&v).iter().all(|e| !e.contains("probe_feature")));
    v["setups"][0]["kind"] = json!("indexed");
    assert!(
        check(&v)
            .iter()
            .any(|e| e.contains("probe_feature does not fit")),
        "{:?}",
        check(&v)
    );
    // a bar on the 4th axis without a kind (an older project)
    v["setups"][0]["kind"] = Value::Null;
    v["setups"][0]["stock"] = json!({"shape": "cylinder", "radius": 10.0, "length": 60.0});
    v["setups"][0]["holding"] = json!({"kind": "rotary_chuck", "tailstock": false});
    let e = check(&v);
    assert!(
        e.iter().any(|e| e.contains("probe_feature is for a vise")),
        "{e:?}"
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
