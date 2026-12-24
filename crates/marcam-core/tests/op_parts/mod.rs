//! The op test parts (`tests/fixtures/op_tests`) for the survey items' regression tests: a part's
//! project as JSON, an operation of it changed or one added, one setup planned with only the
//! operations asked for, posted, verified and gouge-checked.
//!
//! (Taken in by the test binaries' `main.rs`; `use crate::op_parts;` in each item's test.)
#![allow(dead_code)]

use marcam::Toolpath;
use serde_json::{json, Value};
use std::path::PathBuf;

/// Where the op test parts are.
pub fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/op_tests")
}

/// A part's project (`op_block`, `op_turned`, `op_sculpt`, `op_impeller`) as JSON.
pub fn project(part: &str) -> Value {
    let bytes = std::fs::read(dir().join(format!("{part}.marcam"))).expect("the op test part");
    let (text, _) = marcam::project_file::read_bundle(&bytes).expect("a bundle");
    let json = marcam::project_file::to_json_text(&text).expect("its project");
    serde_json::from_str(&json).expect("JSON")
}

fn setup_mut<'a>(p: &'a mut Value, setup: &str) -> &'a mut Value {
    p["setups"]
        .as_array_mut()
        .expect("setups")
        .iter_mut()
        .find(|s| s["id"] == setup)
        .unwrap_or_else(|| panic!("no setup {setup}"))
}

/// An operation of the project (a copy).
pub fn op(p: &Value, setup: &str, id: &str) -> Value {
    p["setups"]
        .as_array()
        .expect("setups")
        .iter()
        .find(|s| s["id"] == setup)
        .and_then(|s| s["operations"].as_array())
        .and_then(|ops| ops.iter().find(|o| o["id"] == id))
        .cloned()
        .unwrap_or_else(|| panic!("no operation {id} in {setup}"))
}

/// The setup with only the operations `ids` on (`extra` added after them under the id each has):
/// every other one off, one output with them all.
pub fn only(p: &Value, setup: &str, ids: &[&str], extra: &[Value]) -> Value {
    let mut p = p.clone();
    let s = setup_mut(&mut p, setup);
    let mut keep: Vec<String> = ids.iter().map(|s| s.to_string()).collect();
    let ops = s["operations"].as_array_mut().expect("operations");
    for o in ops.iter_mut() {
        let on = keep.iter().any(|k| o["id"] == k.as_str());
        o["enabled"] = json!(on);
    }
    for e in extra {
        let mut e = e.clone();
        e["enabled"] = json!(true);
        keep.push(e["id"].as_str().expect("an id").to_string());
        ops.push(e);
    }
    s["outputs"] = json!([{ "name": "test", "title": "test", "operations": keep }]);
    p["test_setup"] = json!(setup);
    p
}

/// A setup planned, each program posted for its machine and verified, the gouge check run.
pub struct Run {
    pub tps: Vec<Toolpath>,
    pub nc: Vec<String>,
    /// The verifier's issues, every program.
    pub issues: Vec<String>,
    /// The gouge check's deepest cut into the part (mm).
    pub gouge: f64,
    /// The time estimate (s) and G-code lines, every program.
    pub secs: f64,
    pub lines: usize,
}

/// Plan the setup [`only`] chose.
pub fn run(p: &Value) -> Run {
    let setup = p["test_setup"]
        .as_str()
        .expect("a setup from only()")
        .to_string();
    let mut p = p.clone();
    p.as_object_mut().expect("a project").remove("test_setup");
    let text = serde_json::to_string(&p).expect("JSON");
    let libs = marcam::profiles::builtin_libraries();
    let d = dir();
    let meshes = move |src: &marcam::job::MeshSource| src.load(&d).ok();
    let jobs = marcam::project::jobs_from_any_with(&text, &libs, &meshes).expect("its jobs");
    let job = &jobs.iter().find(|(n, _)| *n == setup).expect("the setup").1;
    let mesh = marcam::load_mesh(job, &dir()).expect("its part");
    let tps = marcam::plan_with_mesh(job, mesh.as_ref()).expect("planned");
    let m = marcam::profiles::builtin_machine(job.machine.as_deref().unwrap_or("makera-z1-4axis"))
        .expect("its machine");
    let mut nc = Vec::new();
    let mut issues = Vec::new();
    let mut secs = 0.0;
    for tp in &tps {
        let g = marcam::post(tp, &m.post);
        issues.extend(
            marcam::verify_gcode(&g, &marcam::limits_for(tp, &m.post))
                .iter()
                .map(|i| i.to_string()),
        );
        secs += marcam::estimate::estimate_toolpath(tp, &m).estimate.total_s;
        nc.push(g);
    }
    let gouge = marcam::gouge_check(job, &tps, mesh.as_ref())
        .expect("the gouge check")
        .iter()
        .map(|g| g.max_depth)
        .fold(0.0, f64::max);
    let lines = nc.iter().map(|g| g.lines().count()).sum();
    Run {
        tps,
        nc,
        issues,
        gouge,
        secs,
        lines,
    }
}

/// Planned clean: no verifier issue, no cut into the part deeper than `tol` (mm).
pub fn assert_clean(r: &Run, what: &str, tol: f64) {
    assert!(
        r.issues.is_empty(),
        "{what}: verifier issues {:?}",
        r.issues
    );
    assert!(r.gouge <= tol, "{what}: {:.4} mm into the part", r.gouge);
    assert!(r.lines > 20, "{what}: {} lines of G-code", r.lines);
}
