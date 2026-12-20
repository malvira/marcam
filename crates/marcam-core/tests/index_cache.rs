//! The drop-cutter indexes kept while a plan runs (`marcam::index_cache`): planning and the
//! gouge check give exactly what they give with every index made afresh, and an indexed
//! roughing's angles are made once each, for its two passes and the gouge check after them.

use marcam::index_cache;
use marcam::{Job, Mesh};
use serde_json::json;
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn jobs_of(text: &str, dir: &Path) -> Vec<(String, Job, Option<Mesh>)> {
    let libs = marcam::profiles::builtin_libraries();
    marcam::project::jobs_from_any_with(text, &libs, &|src| src.load(dir).ok())
        .unwrap()
        .into_iter()
        .map(|(id, job)| {
            let mesh = marcam::load_mesh(&job, dir).unwrap();
            (id, job, mesh)
        })
        .collect()
}

/// Planned, gouge-checked and collision-checked as `plan_and_post` does (one scope), with the
/// cache on or off; the plan as JSON, the reports as their debug text (every bit of each f64).
fn run(job: &Job, mesh: Option<&Mesh>, on: bool) -> (String, String, String) {
    index_cache::set_enabled(on);
    let scope = index_cache::scope();
    let tps = marcam::plan_with_mesh(job, mesh).unwrap();
    let gouge = marcam::gouge_check(job, &tps, mesh).unwrap();
    drop(scope);
    let m = marcam::profiles::builtin_machine("makera-z1-4axis").unwrap();
    let coll = marcam::collision_check(job, &tps, &m.post).unwrap();
    index_cache::set_enabled(true);
    (
        serde_json::to_string(&tps).unwrap(),
        format!("{gouge:?}"),
        format!("{coll:?}"),
    )
}

/// An indexed 3+1 roughing of the knob at three angles, adaptive (two passes an angle), with a
/// ball finish over the axis after it: what the impeller's project does, small.
fn indexed_knob() -> (Job, Option<Mesh>) {
    let dir = root().join("examples/knob");
    let v = json!({
        "schema_version": "0.2", "name": "indexed",
        "models": [{"id": "part", "name": "knob.stl", "kind": "mesh", "file": "knob.stl", "axis": "x"}],
        "tools": [
            {"number": 1, "description": "3.175 flat", "kind": "flat", "diameter": 3.175, "flute_length": 12.0},
            {"number": 3, "description": "3.175 ball", "kind": "ball", "diameter": 3.175, "flute_length": 12.0}
        ],
        "setups": [{"id": "s1", "name": "4th", "kind": "rotary", "machine": "makera-z1-4axis", "clearance": 3.0,
            "part": ["part"], "spindle_rpm": 12000,
            "stock": {"shape": "cylinder", "radius": 12.5, "length": 60.0},
            "holding": {"kind": "rotary_chuck", "tailstock": false},
            "operations": [
                {"id": "op1", "type": "rough3d", "tool": 1, "x_range": [-21.0, 0.0], "y_range": [-13.0, 13.0],
                 "stepover": 1.2, "sample": 0.5, "step_down": 3.0, "floor": 0.0, "leave_z": 0.2, "leave_xy": 0.0,
                 "pattern": "adaptive", "index_count": 3, "feed": 600.0, "plunge_feed": 60.0, "ramp_angle": 3.0},
                {"id": "op2", "type": "rotary_parallel", "tool": 3, "pattern": "line", "x_range": [-21.0, 0.6],
                 "a_range": [0.0, 360.0], "stepover_deg": 6.0, "sample_mm": 0.3, "sample_deg": 4.0, "leave": 0.0,
                 "tolerance": 0.01, "min_radius": 0.0, "clean_walls": true, "feed": 400.0, "plunge_feed": 60.0, "ramp_angle": 30.0}
            ],
            "outputs": [{"name": "all", "title": "all", "operations": ["op1", "op2"]}]}]
    });
    let (_, job, mesh) = jobs_of(&v.to_string(), &dir).remove(0);
    (job, mesh)
}

#[test]
fn the_same_toolpaths_and_checks_with_indexes_kept_or_made_afresh() {
    let mut all: Vec<(String, Job, Option<Mesh>)> = Vec::new();
    for dir in std::fs::read_dir(root().join("examples"))
        .unwrap()
        .flatten()
    {
        let d = dir.path();
        for f in std::fs::read_dir(&d).unwrap().flatten() {
            let p = f.path();
            let name = p.file_name().unwrap().to_string_lossy().to_string();
            if !(name.ends_with(".marcam.toml") || name.ends_with(".job.json")) {
                continue;
            }
            for (id, job, mesh) in jobs_of(&std::fs::read_to_string(&p).unwrap(), &d) {
                all.push((format!("{name}/{id}"), job, mesh));
            }
        }
    }
    let (job, mesh) = indexed_knob();
    all.push(("indexed knob".into(), job, mesh));
    assert!(all.len() >= 7, "{}", all.len());
    for (name, job, mesh) in &all {
        let fresh = run(job, mesh.as_ref(), false);
        let kept = run(job, mesh.as_ref(), true);
        assert!(fresh.0 == kept.0, "{name}: toolpaths differ");
        assert_eq!(fresh.1, kept.1, "{name}: gouge check");
        assert_eq!(fresh.2, kept.2, "{name}: collision check");
    }
}

#[test]
fn an_indexed_roughings_angles_are_made_once_each() {
    let (job, mesh) = indexed_knob();
    let scope = index_cache::scope();
    index_cache::take_counts();
    let tps = marcam::plan_with_mesh(&job, mesh.as_ref()).unwrap();
    let planned = index_cache::take_counts();
    marcam::gouge_check(&job, &tps, mesh.as_ref()).unwrap();
    let checked = index_cache::take_counts();
    drop(scope);
    assert_eq!(index_cache::kept_bytes(), 0, "let go when the scope ends");
    // (the roughing's three angles, made for the first pass, reused by the deep pass where
    // there is one; the finish's rotary index)
    assert!(planned.made <= 4, "{planned:?}");
    // the gouge check: the roughing's angles and the finish's index, all kept (one more made:
    // the roughing's flat tool over the axis, which the check sets up for the finish as the
    // finish's marker comes before its tool change; never used, as before)
    assert!(checked.made <= 1, "{checked:?}");
    assert!(checked.reused >= 4, "{checked:?}");
}
