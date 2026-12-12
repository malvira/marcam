//! A drill's peck from a project file, the command line or the API (the form's least is 0.01):
//! 0 never finished planning (the peck loop stood still). 0 is no pecking, one pass to the
//! depth; a negative peck, or not a number, is refused; a tiny one still finishes.

use marcam::job::{Job, Operation};
use marcam::project::Project;
use marcam::{Move, Toolpath};
use serde_json::json;
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The plate's vise setup with one drill, its hole 5 deep, pecking `peck`.
fn job(peck: f64) -> Job {
    let text = std::fs::read_to_string(root().join("examples/plate/plate.marcam.toml")).unwrap();
    let (p, _) = Project::from_json_any(&text).unwrap();
    let mut v = serde_json::to_value(&p).unwrap();
    v["setups"][0]["operations"] = json!([{"id": "d", "tool": 1, "feed": 300.0, "plunge_feed": 60.0,
        "type": "drill", "points": [[20.0, 20.0]], "depth": 5.0, "peck": peck, "retract": 1.0}]);
    v["setups"][0]["outputs"] = json!([{"name": "all", "title": "all", "operations": ["d"]}]);
    v["setups"] = json!([v["setups"][0]]);
    let libs = marcam::profiles::builtin_libraries();
    let dir = root().join("examples/plate");
    marcam::project::jobs_from_any_with(&v.to_string(), &libs, &|src| src.load(&dir).ok())
        .unwrap()
        .remove(0)
        .1
}

fn plan(j: &Job) -> Result<Vec<Toolpath>, String> {
    marcam::plan_with_mesh(j, None).map_err(|e| e.to_string())
}

/// The feed moves' depths.
fn feeds(tps: &[Toolpath]) -> Vec<f64> {
    tps.iter()
        .flat_map(|t| &t.moves)
        .filter_map(|m| match m {
            Move::Line3 { z, .. } => Some(*z),
            _ => None,
        })
        .collect()
}

#[test]
fn a_peck_of_0_is_one_pass_to_the_depth() {
    let tps = plan(&job(0.0)).unwrap();
    let f = feeds(&tps);
    assert_eq!(f.len(), 1, "{f:?}");
    assert!((f[0] + 5.0).abs() < 1e-9, "{f:?}");
    // (pecking 2: three pecks, the last to the depth)
    let f = feeds(&plan(&job(2.0)).unwrap());
    assert_eq!(f.len(), 3, "{f:?}");
    assert!((f[2] + 5.0).abs() < 1e-9, "{f:?}");
}

#[test]
fn a_negative_peck_or_not_a_number_is_refused() {
    let e = plan(&job(-1.0)).unwrap_err();
    assert!(e.contains("peck"), "{e}");
    let mut j = job(1.0);
    for p in j.programs.iter_mut() {
        for o in p.operations.iter_mut() {
            if let Operation::Drill(d) = o {
                d.peck = f64::NAN;
            }
        }
    }
    let e = plan(&j).unwrap_err();
    assert!(e.contains("peck"), "{e}");
}

#[test]
fn a_tiny_peck_finishes_or_is_refused() {
    // 0.001 into 5 mm: 5000 pecks, planned (to the depth)
    let f = feeds(&plan(&job(0.001)).unwrap());
    assert!((4990..=5010).contains(&f.len()), "{}", f.len());
    assert!((f.last().unwrap() + 5.0).abs() < 1e-9);
    // a micron: 5 million pecks, refused at once
    let t = std::time::Instant::now();
    let e = plan(&job(1e-6)).unwrap_err();
    assert!(e.contains("peck") && t.elapsed().as_secs() < 5, "{e}");
}
