//! The finish slider of the operations with one spacing all over: what is planned is the
//! operation with the stepover, the smoothing and the tolerance it gives; the finer, the longer.

use marcam::finish_profile::{driven, point_for};
use marcam::job::{Job, Tool, ToolShape};
use marcam::{plan_with_mesh, post, Machine, Mesh, Toolpath};
use serde_json::{json, Value};
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The knob with one program, `op`, and a 3.175 ball as T3 (a flat as T1).
fn knob(op: &Value) -> Job {
    let text = std::fs::read_to_string(root().join("examples/knob/knob.job.json")).unwrap();
    let mut v: Value = serde_json::from_str(&text).unwrap();
    v["programs"] = json!([{"name": "p", "title": "p", "operations": [op]}]);
    let mut job = Job::from_json(&v.to_string()).unwrap();
    job.tools.push(Tool {
        flute_length: Some(12.0),
        ..Tool::new(3, "ball 3.175", ToolShape::Ball { diameter: 3.175 })
    });
    job
}

fn spiral(tool: u32, finish: Value) -> Value {
    json!({"type": "rotary_parallel", "tool": tool, "pattern": "spiral", "x_range": [-18.0, -8.0],
        "stepover_mm": 1.0, "finish": finish, "feed": 600.0, "plunge_feed": 100.0})
}

fn raster(finish: Value) -> Value {
    json!({"type": "raster3d", "tool": 3, "index_a": 0.0, "x_range": [-18.0, -8.0],
        "y_range": [-4.0, 4.0], "stepover": 1.0, "sample": 0.3, "step_down": 20.0, "floor": 0.0,
        "pattern": "zigzag", "direction": "climb", "finish": finish, "feed": 600.0,
        "plunge_feed": 100.0})
}

fn plan(op: &Value) -> (Job, Vec<Toolpath>) {
    let job = knob(op);
    let mesh = Mesh::revolve(job.part.profile.as_ref().unwrap(), 180);
    let tps = plan_with_mesh(&job, Some(&mesh)).unwrap();
    (job, tps)
}

/// How many moves the program has.
fn cuts(t: &[Toolpath]) -> usize {
    t.iter().map(|t| t.moves.len()).sum()
}

#[test]
fn it_plans_the_operation_with_the_spacing_the_slider_gives() {
    for (set, make) in [
        (
            spiral(3, json!(0.4)),
            &spiral as &dyn Fn(u32, Value) -> Value,
        ),
        (raster(json!(0.4)), &|_, f| raster(f)),
    ] {
        let (job, by_slider) = plan(&set);
        let op = &job.programs[0].operations[0];
        let tool = job.tool(3).unwrap();
        let mut by_hand =
            serde_json::to_value(driven(op, tool, job.spindle_rpm as f64).unwrap().unwrap())
                .unwrap();
        by_hand.as_object_mut().unwrap().remove("finish");
        let (_, hand) = plan(&by_hand);
        assert_eq!(by_slider[0].moves, hand[0].moves);
        let z1 = Machine::makera_z1();
        assert!(post(&by_slider[0], &z1) == post(&hand[0], &z1));
        // and not the stepover written beside it
        let at = point_for(op, tool, 0.4).unwrap();
        assert!(at.stepover < 0.3, "{at:?}");
        let best = cuts(&plan(&make(3, json!(0.0))).1);
        let fast = cuts(&plan(&make(3, json!(1.0))).1);
        assert!(2 * best > 3 * fast, "{}: {best} {fast}", set["type"]);
    }
}

#[test]
fn a_flat_tool_keeps_its_own_spacing_and_says_so() {
    let (_, set) = plan(&spiral(1, json!(0.5)));
    let (_, not) = plan(&spiral(1, Value::Null));
    assert_eq!(set[0].moves, not[0].moves);
    let said = |t: &[Toolpath]| t[0].notes.iter().any(|w| w.contains("takes a ball"));
    assert!(said(&set) && !said(&not), "{:?}", set[0].notes);
}

#[test]
fn out_of_its_range_it_is_refused() {
    let tools = &knob(&spiral(3, Value::Null)).tools;
    assert!(marcam::ops::check(&spiral(3, json!(0.5)), Some(tools)).is_empty());
    assert!(!marcam::ops::check(&spiral(3, json!(1.5)), Some(tools)).is_empty());
}
