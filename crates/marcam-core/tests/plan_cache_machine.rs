//! The plan cache's keys cover the machine (2026-12-19). A job planned on one machine and then on
//! another reused the first one's operations, tuned to the first's rates and limits (the adaptive
//! finish's links, timed at the Z1's A rapid rate, on a Carvera).

use marcam::{plan_with_mesh_cached, Job, PlanCache};
use serde_json::json;
use std::path::PathBuf;

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/dome_bar")
}

fn job(machine: &str) -> Job {
    let project = json!({
        "schema_version": "0.2", "name": "dome_bar",
        "models": [{"id": "part", "name": "part", "kind": "mesh", "file": "dome_bar.stl"}],
        "tools": [
            {"number": 1, "description": "3.175 flat", "kind": "flat", "diameter": 3.175, "flute_length": 15},
        ],
        "setups": [{
            "id": "rotary", "machine": machine,
            "stock": {"shape": "cylinder", "radius": 12.7, "length": 60.0},
            "clearance": 3.0, "holding": {"kind": "rotary_chuck", "tailstock": false},
            "part": ["part"], "spindle_rpm": 12000,
            "operations": [
                {"id": "op1", "type": "rotary_rough", "tool": 1, "x_range": [-20.0, -5.0], "step_down": 2.0,
                 "step_x": 2.0, "leave_radial": 0.2, "feed": 600.0, "plunge_feed": 60.0}
            ],
            "outputs": [{"name": "bar", "title": "bar", "operations": ["op1"]}]
        }]
    });
    let libs = marcam::profiles::builtin_libraries();
    let d = dir();
    let mut jobs =
        marcam::project::jobs_from_any_with(&project.to_string(), &libs, &|s| s.load(&d).ok())
            .unwrap();
    jobs.remove(0).1
}

#[test]
fn a_job_planned_on_another_machine_does_not_reuse_the_first_ones_plan() {
    let (z1, carvera) = (job("makera-z1-4axis"), job("makera-carvera-4axis"));
    let mesh = marcam::load_mesh(&z1, &dir()).unwrap();
    let mut cache = PlanCache::default();
    plan_with_mesh_cached(&z1, mesh.as_ref(), &mut cache).unwrap();
    let (hits, planned) = cache.take_counts();
    assert!(hits == 0 && planned > 0, "{hits} {planned}");
    // (the same machine: all of it reused)
    plan_with_mesh_cached(&z1, mesh.as_ref(), &mut cache).unwrap();
    let (hits, planned) = cache.take_counts();
    assert!(hits > 0 && planned == 0, "{hits} {planned}");
    // (another: planned again)
    plan_with_mesh_cached(&carvera, mesh.as_ref(), &mut cache).unwrap();
    let (hits, planned) = cache.take_counts();
    assert!(hits == 0 && planned > 0, "{hits} {planned}");
}
