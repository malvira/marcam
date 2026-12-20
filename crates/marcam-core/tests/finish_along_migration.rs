//! A Rotary finish with the "along" pattern is the same toolpath as Rotary parallel's "line",
//! and was removed as a duplicate: every host reads it as Rotary parallel "line" (the
//! migration is `Operation`'s `Deserialize`, in `job.rs`), with its fields and so its G-code
//! unchanged. The knob's `knob_finish` files hold the old form: a ball, 3 deg rasters along X.

use marcam::job::{FinishPattern, Operation};
use marcam::project::Project;
use marcam::{plan, post, Job, Machine};
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(p: &str) -> String {
    std::fs::read_to_string(root().join(p)).unwrap()
}

/// The knob's finish programs' G-code (the "along" one is the first of them) from a job's text.
fn nc_of(text: &str, name: &str) -> String {
    let mut job = Job::from_json(text).unwrap();
    // (the revolved profile stands for the mesh, and the other programs are not needed)
    job.part.mesh = None;
    job.programs.retain(|p| p.name == name);
    let tps = plan(&job).unwrap();
    let tp = tps.iter().find(|t| t.name == name).expect(name);
    post(tp, &Machine::makera_z1())
}

#[test]
fn a_rotary_finish_along_loads_as_rotary_parallel_line() {
    let job = Job::from_json(&read("examples/knob/knob_finish.job.json")).unwrap();
    let prog = job
        .programs
        .iter()
        .find(|p| p.name == "knob_4_finish_along")
        .unwrap();
    let Operation::RotaryParallel(o) = &prog.operations[0] else {
        panic!("not migrated: {:?}", prog.operations[0]);
    };
    // every field kept
    assert_eq!(o.pattern, FinishPattern::Line);
    assert_eq!(
        (o.tool, o.x_range, o.stepover_deg, o.sample_mm, o.feed),
        (3, [-21.0, 0.6], Some(3.0), 0.1, 400.0)
    );
    // the helix stays a Rotary finish
    let around = job
        .programs
        .iter()
        .find(|p| p.name == "knob_5_finish_around")
        .unwrap();
    assert!(
        matches!(&around.operations[0], Operation::RotaryFinish(f) if f.pattern == FinishPattern::Around)
    );
    // written back it is the new form: nothing writes "along" again
    let back = serde_json::to_value(&prog.operations[0]).unwrap();
    assert_eq!(back["type"], "rotary_parallel");
    assert_eq!(back["pattern"], "line");
}

#[test]
fn it_plans_the_same_g_code_as_rotary_parallel_line_written_out() {
    let old = read("examples/knob/knob_finish.job.json");
    assert!(old.contains("\"rotary_finish\"") && old.contains("\"along\""));
    // the same job with the operation written as it is now
    let new = old
        .replacen(
            "\"type\": \"rotary_finish\"",
            "\"type\": \"rotary_parallel\"",
            1,
        )
        .replacen("\"pattern\": \"along\"", "\"pattern\": \"line\"", 1);
    assert_ne!(old, new);
    let a = nc_of(&old, "knob_4_finish_along");
    let b = nc_of(&new, "knob_4_finish_along");
    assert!(a.lines().count() > 100, "{} lines", a.lines().count());
    assert_eq!(a, b);
}

#[test]
fn a_project_file_keeps_its_ids_names_and_outputs() {
    let (p, upgraded) =
        Project::from_json_any(&read("examples/knob/knob_finish.marcam.toml")).unwrap();
    assert!(!upgraded);
    let s = &p.setups[0];
    let op = s.operations.iter().find(|o| o.id == "op2").unwrap();
    assert!(matches!(&op.op, Operation::RotaryParallel(f) if f.pattern == FinishPattern::Line));
    // still in its output, under the same id
    assert!(s
        .outputs
        .iter()
        .any(|o| o.operations.iter().any(|i| i == "op2")));
    // the helix (op3) is as it was
    let around = s.operations.iter().find(|o| o.id == "op3").unwrap();
    assert!(matches!(&around.op, Operation::RotaryFinish(f) if f.pattern == FinishPattern::Around));
    // saved again, it says Rotary parallel "line"
    let text = serde_json::to_string(&p).unwrap();
    let (q, _) = Project::from_json_any(&text).unwrap();
    assert_eq!(p, q);
    assert!(!text.contains("\"along\""));
}

#[test]
fn the_usereye_fixture_holds_the_old_form_and_loads_migrated() {
    let text = read("tests/fixtures/old_finish_along.marcam.toml");
    assert!(text.contains("pattern = \"along\""));
    let (p, _) = Project::from_json_any(&text).unwrap();
    let op = &p.setups[0].operations[0];
    assert_eq!((op.id.as_str(), op.name.as_str()), ("op2", "Old finish"));
    assert!(matches!(&op.op, Operation::RotaryParallel(f) if f.pattern == FinishPattern::Line));
}

#[test]
fn the_files_are_migrated_as_text_too_for_the_web() {
    // (the page reads TOML and bundles through `to_json_text`, so its `#job` holds the new form)
    for file in [
        "examples/knob/knob_finish.marcam.toml",
        "examples/knob/knob_finish.job.json",
    ] {
        let text = read(file);
        let json = marcam::project_file::to_json_text(&text).unwrap();
        let v: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert!(!json.contains("\"along\""), "{file}");
        assert!(json.contains("\"rotary_parallel\""), "{file}");
        // the helix stays
        assert!(
            json.contains("\"rotary_finish\"") && json.contains("\"around\""),
            "{file}"
        );
        assert!(v.is_object());
    }
    // a Rotary finish "line" is the same arm: Rotary parallel "line" too
    let mut doc = serde_json::json!({"setups": [{"operations": [
        {"type": "rotary_finish", "pattern": "line"}, {"type": "rotary_finish", "pattern": "spiral"}]}]});
    assert!(marcam::project_file::migrate_operations(&mut doc));
    let ops = &doc["setups"][0]["operations"];
    assert_eq!(
        (ops[0]["type"].as_str(), ops[1]["type"].as_str()),
        (Some("rotary_parallel"), Some("rotary_finish"))
    );
}

#[test]
fn a_new_rotary_setups_finish_is_the_helix_for_a_flat_tool_and_lines_for_the_rest() {
    let (p, _) = Project::from_json_any(&read("examples/knob/knob_finish.marcam.toml")).unwrap();
    let ask = |tool: u32| {
        p.op_defaults(
            marcam::ops::STARTER_FINISH,
            "setup1",
            Some(tool),
            &[],
            &[],
            None,
            &|_| None,
        )
        .unwrap()
    };
    let flat = ask(1);
    assert_eq!(
        (flat["type"].as_str(), flat["pattern"].as_str()),
        (Some("rotary_finish"), Some("around"))
    );
    let ball = ask(3);
    assert_eq!(
        (ball["type"].as_str(), ball["pattern"].as_str()),
        (Some("rotary_parallel"), Some("line"))
    );
    assert_eq!(ball["stepover_deg"], 3.0);
    assert!(ball.get("stepover_mm").is_none());
    let x = ball["x_range"].as_array().unwrap();
    assert!(x[0].as_f64() < x[1].as_f64(), "first to last: {x:?}");
    // and as it was: the same op as the Rotary finish "along" defaults gave on main for the ball
    let op: Operation = serde_json::from_value(ball).unwrap();
    assert!(matches!(op, Operation::RotaryParallel(f) if f.pattern == FinishPattern::Line));
}
