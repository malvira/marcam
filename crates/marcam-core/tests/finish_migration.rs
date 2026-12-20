//! Rotary finish was removed as a duplicate of Rotary parallel (its "along" pattern is Rotary
//! parallel's "line", its "around" its "spiral": one struct and one toolpath each, identical
//! G-code). Every host reads an old `rotary_finish` as Rotary parallel, every field kept (the
//! migration is `Operation`'s `Deserialize`, in `job.rs`; `project_file::migrate_operations` does
//! it to a JSON document). The knob's `knob_finish` files are written as they are now; the old
//! form is made from them here, and must plan the same G-code.

use marcam::job::{FinishPattern, Operation};
use marcam::project::Project;
use marcam::{plan, post, Job, Machine};
use serde_json::json;
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(p: &str) -> String {
    std::fs::read_to_string(root().join(p)).unwrap()
}

/// The knob job as it was before Rotary finish was removed: its two finishes written as Rotary
/// finish "along" and "around".
fn old_job_text() -> String {
    let new = read("examples/knob/knob_finish.job.json");
    let old = new
        .replace(
            "\"type\": \"rotary_parallel\"",
            "\"type\": \"rotary_finish\"",
        )
        .replace("\"pattern\": \"line\"", "\"pattern\": \"along\"")
        .replace("\"pattern\": \"spiral\"", "\"pattern\": \"around\"");
    assert!(old.contains("\"along\"") && old.contains("\"around\""));
    assert!(!old.contains("rotary_parallel"));
    old
}

/// The knob's finish programs' G-code from a job's text.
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
fn an_old_rotary_finish_loads_as_rotary_parallel_with_every_field() {
    let job = Job::from_json(&old_job_text()).unwrap();
    let find = |n: &str| job.programs.iter().find(|p| p.name == n).unwrap();
    let Operation::RotaryParallel(o) = &find("knob_4_finish_along").operations[0] else {
        panic!("not migrated");
    };
    assert_eq!(o.pattern, FinishPattern::Line);
    assert_eq!(
        (o.tool, o.x_range, o.stepover_deg, o.sample_mm, o.feed),
        (3, [-21.0, 0.6], Some(3.0), 0.1, 400.0)
    );
    let Operation::RotaryParallel(o) = &find("knob_5_finish_around").operations[0] else {
        panic!("not migrated");
    };
    assert_eq!(o.pattern, FinishPattern::Spiral);
    assert_eq!(
        (
            o.tool,
            o.x_range,
            o.stepover_mm,
            o.sample_deg,
            o.clean_walls
        ),
        (1, [0.5, -20.0], Some(0.4), 3.0, true)
    );
    // written back it is the new form: nothing writes "rotary_finish", "along" or "around" again
    let back = serde_json::to_string(&job).unwrap();
    assert!(!back.contains("rotary_finish") && !back.contains("\"along\""));
    assert!(!back.contains("\"around\""));
}

#[test]
fn it_plans_the_same_g_code_as_the_new_form() {
    let old = old_job_text();
    let new = read("examples/knob/knob_finish.job.json");
    for name in ["knob_4_finish_along", "knob_5_finish_around"] {
        let (a, b) = (nc_of(&old, name), nc_of(&new, name));
        assert!(
            a.lines().count() > 100,
            "{name}: {} lines",
            a.lines().count()
        );
        assert_eq!(a, b, "{name}");
    }
}

#[test]
fn the_other_fields_are_kept_stepover_deg_y_offset_faces_leave_and_the_slider() {
    // (a helix with only stepover_deg set: the X advance is that arc at the largest radius, as it
    // was; its other fields all kept)
    let old = json!({"type": "rotary_finish", "id": "op9", "name": "Old", "tool": 3,
        "pattern": "around", "x_range": [0.5, -20.0], "stepover_deg": 3.0, "y_offset": 0.4,
        "faces": ["f1"], "leave": 0.1, "leave_axial": 0.05, "clean_walls": false,
        "lead_in": 0.3, "finish": 0.5, "smoothing": 0.01, "arc_fit": true,
        "feed": 300.0, "plunge_feed": 60.0});
    let op: Operation = serde_json::from_value(old.clone()).unwrap();
    let Operation::RotaryParallel(o) = &op else {
        panic!("not migrated")
    };
    assert_eq!(o.pattern, FinishPattern::Spiral);
    assert_eq!(
        (o.stepover_deg, o.stepover_mm, o.y_offset, o.leave_radial),
        (Some(3.0), None, 0.4, 0.1)
    );
    assert_eq!(
        (o.leave_axial, o.faces.clone(), o.clean_walls, o.finish),
        (0.05, vec!["f1".to_string()], false, Some(0.5))
    );
    assert_eq!((o.lead_in, o.smoothing, o.arc_fit), (0.3, Some(0.01), true));
    let back = serde_json::to_value(&op).unwrap();
    assert_eq!(
        (back["type"].as_str(), back["pattern"].as_str()),
        (Some("rotary_parallel"), Some("spiral"))
    );
    // every pattern a Rotary finish had: along and line the line, around and spiral the spiral,
    // circular as it was
    for (was, now) in [
        ("along", "line"),
        ("line", "line"),
        ("around", "spiral"),
        ("spiral", "spiral"),
        ("circular", "circular"),
    ] {
        let mut v = old.clone();
        v["pattern"] = json!(was);
        let op: Operation = serde_json::from_value(v).unwrap();
        assert_eq!(serde_json::to_value(&op).unwrap()["pattern"], now, "{was}");
    }
}

#[test]
fn the_retired_type_is_not_listed_but_answers_and_checks() {
    assert!(!marcam::ops::registry()
        .iter()
        .any(|t| t.kind == "rotary_finish"));
    assert_eq!(
        marcam::ops::find("rotary_finish").unwrap().kind,
        "rotary_parallel"
    );
    // a raw one is still accepted by the check, around and all
    let op = json!({"type": "rotary_finish", "tool": 3, "pattern": "around",
        "x_range": [0.5, -20.0], "stepover_mm": 0.4, "feed": 300.0, "plunge_feed": 60.0});
    assert!(
        marcam::ops::check(&op, None).is_empty(),
        "{:?}",
        marcam::ops::check(&op, None)
    );
}

#[test]
fn a_project_file_keeps_its_ids_names_and_outputs() {
    let text = read("tests/fixtures/old_finish_along.marcam.toml");
    assert!(text.contains("type = \"rotary_finish\"") && text.contains("pattern = \"along\""));
    let (p, upgraded) = Project::from_json_any(&text).unwrap();
    assert!(!upgraded);
    let op = &p.setups[0].operations[0];
    assert_eq!((op.id.as_str(), op.name.as_str()), ("op2", "Old finish"));
    assert!(matches!(&op.op, Operation::RotaryParallel(f) if f.pattern == FinishPattern::Line));
    // still in its output, under the same id
    assert!(p.setups[0]
        .outputs
        .iter()
        .any(|o| o.operations.iter().any(|i| i == "op2")));
    // saved again, it says Rotary parallel "line"
    let again = serde_json::to_string(&p).unwrap();
    let (q, _) = Project::from_json_any(&again).unwrap();
    assert_eq!(p, q);
    assert!(!again.contains("\"along\"") && !again.contains("rotary_finish"));
}

#[test]
fn the_files_are_migrated_as_text_too_for_the_web() {
    // (the page reads TOML and bundles through `to_json_text`, so its `#job` holds the new form)
    let toml = read("tests/fixtures/old_finish_along.marcam.toml");
    let json = marcam::project_file::to_json_text(&toml).unwrap();
    assert!(!json.contains("rotary_finish") && !json.contains("\"along\""));
    assert!(json.contains("\"rotary_parallel\"") && json.contains("\"line\""));
    // a JSON job with the old form, too
    let old = old_job_text();
    let json = marcam::project_file::to_json_text(&old).unwrap();
    assert!(!json.contains("rotary_finish") && !json.contains("\"around\""));
    assert!(json.contains("\"spiral\""));
    // JSON without it is handed back as it was
    let new = read("examples/knob/knob_finish.job.json");
    assert!(matches!(
        marcam::project_file::to_json_text(&new).unwrap(),
        std::borrow::Cow::Borrowed(_)
    ));
    let mut doc = json!({"setups": [{"operations": [
        {"type": "rotary_finish", "pattern": "line"}, {"type": "rotary_finish", "pattern": "spiral"},
        {"type": "rotary_finish", "pattern": "around"}, {"type": "rotary_parallel", "pattern": "around"}]}]});
    assert!(marcam::project_file::migrate_operations(&mut doc));
    let ops = &doc["setups"][0]["operations"];
    let got: Vec<_> = (0..4)
        .map(|i| {
            (
                ops[i]["type"].as_str().unwrap(),
                ops[i]["pattern"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        got,
        [
            ("rotary_parallel", "line"),
            ("rotary_parallel", "spiral"),
            ("rotary_parallel", "spiral"),
            ("rotary_parallel", "around")
        ]
    );
}

#[test]
fn a_new_rotary_setups_finish_is_the_spiral_for_a_flat_tool_and_lines_for_the_rest() {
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
        (Some("rotary_parallel"), Some("spiral"))
    );
    // the fields the old flat default had: the stepover in mm (fine), the range far end first
    assert!(flat["stepover_mm"].is_number() && flat.get("stepover_deg").is_none());
    let x = flat["x_range"].as_array().unwrap();
    assert!(x[0].as_f64() > x[1].as_f64(), "far end first: {x:?}");
    let ball = ask(3);
    assert_eq!(
        (ball["type"].as_str(), ball["pattern"].as_str()),
        (Some("rotary_parallel"), Some("line"))
    );
    assert_eq!(ball["stepover_deg"], 3.0);
    assert!(ball.get("stepover_mm").is_none());
    let x = ball["x_range"].as_array().unwrap();
    assert!(x[0].as_f64() < x[1].as_f64(), "first to last: {x:?}");
}

#[test]
fn the_retired_name_is_read_wherever_an_operation_type_is_kept() {
    use marcam::feeds::Engagement;
    use marcam::profiles::{pick_preset, Preset};
    // a cutting-data row for "rotary_finish" is Rotary parallel's (and the other way round)
    let row = |op: Option<&str>, feed: f64| -> Preset {
        serde_json::from_value(json!({"material": "", "op": op, "feed": feed})).unwrap()
    };
    let (any, old, new) = (
        row(None, 100.0),
        row(Some("rotary_finish"), 200.0),
        row(Some("rotary_parallel"), 300.0),
    );
    for ask in ["rotary_parallel", "rotary_finish"] {
        assert_eq!(
            pick_preset(&[&any, &old], ask, None).unwrap().feed,
            200.0,
            "{ask}"
        );
        assert_eq!(
            pick_preset(&[&any, &new], ask, None).unwrap().feed,
            300.0,
            "{ask}"
        );
    }
    // another operation still falls back to the row for any operation
    assert_eq!(
        pick_preset(&[&any, &old], "pocket", None).unwrap().feed,
        100.0
    );
    // engagement and picking
    assert_eq!(
        Engagement::of("rotary_finish", false),
        Engagement::of("rotary_parallel", false)
    );
    assert!(matches!(
        Engagement::of("rotary_finish", false),
        Engagement::Finish
    ));
    assert_eq!(
        marcam::pickables::accepts("rotary_finish"),
        marcam::pickables::accepts("rotary_parallel")
    );
    assert!(!marcam::pickables::accepts("rotary_finish").is_empty());
    assert_eq!(
        marcam::ops::canonical_kind("rotary_finish"),
        "rotary_parallel"
    );
    assert_eq!(marcam::ops::canonical_kind("pocket"), "pocket");
}

/// The knob's finish programs as the build before Rotary finish was removed wrote them (the
/// CLI of 244b80a1 on the old-form files: `tests/fixtures/old_knob_finish.*`, a Rotary finish
/// "along" and "around"), in `tests/golden/`: the old files, read through the alias, must plan
/// exactly these.
#[test]
fn old_rotary_finish_files_plan_the_g_code_the_old_build_wrote() {
    let dir = root().join("examples/knob");
    let libs = marcam::profiles::builtin_libraries();
    let machine = Machine::makera_z1();
    for file in [
        "tests/fixtures/old_knob_finish.job.json",
        "tests/fixtures/old_knob_finish.marcam.toml",
    ] {
        let text = read(file);
        assert!(
            text.contains("\"rotary_finish\"") || text.contains("type = \"rotary_finish\""),
            "{file}"
        );
        let (_, job) =
            marcam::project::jobs_from_any_with(&text, &libs, &|src| src.load(&dir).ok())
                .unwrap()
                .remove(0);
        let mesh = marcam::load_mesh(&job, &dir).unwrap();
        let tps = marcam::plan_with_mesh(&job, mesh.as_ref()).unwrap();
        let mut compared = 0;
        for name in ["knob_4_finish_along", "knob_5_finish_around"] {
            let tp = tps.iter().find(|t| t.name == name).expect(name);
            let ours = post(tp, &machine);
            let golden = read(&format!("tests/golden/{name}.nc")).replace("\r\n", "\n");
            assert!(golden.lines().count() > 1900, "{name}: the golden is whole");
            assert!(
                ours == golden,
                "{file}: {name} differs from the old build's G-code"
            );
            compared += 1;
        }
        assert_eq!(compared, 2);
    }
}
