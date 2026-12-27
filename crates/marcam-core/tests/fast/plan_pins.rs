//! (review item C7: `plan_program` split into functions, no change in behaviour) What the 83
//! projects' G-code does not show, pinned as it was on 87d9a420: the texts of the planner's own
//! warnings and errors (the vcarve plug's depth warning and the operation number it prints, the
//! wrong tool shapes found inside a strategy's arm, the setup and Y offset errors), the plan
//! cache's counts and the order of its keys on a replan with one operation changed, and the
//! fields of the toolpath besides its moves.

use marcam::job::{Job, Operation, Tool, ToolShape};
use marcam::ops::{defaults, DefaultsContext};
use marcam::{plan, plan_with_mesh_cached, PlanCache};
use serde_json::{json, Value};

use crate::common::root;

/// The knob's job (bar stock, turning, knurl and chamfer) with a 3.175 ball as T3.
fn knob() -> Job {
    let text = std::fs::read_to_string(root().join("examples/knob/knob.job.json")).unwrap();
    let mut job = Job::from_json(&text).unwrap();
    job.tools.push(Tool {
        flute_length: Some(12.0),
        ..Tool::new(3, "ball 3.175", ToolShape::Ball { diameter: 3.175 })
    });
    job
}

/// The registry's defaults for `kind` on `job` (for the first tool that fits it), with tool `tool`
/// and the fields of `extra`.
fn op_of(job: &Job, kind: &str, tool: u32, extra: Value) -> Operation {
    let z1 = marcam::profiles::builtin_machine("makera-z1-4axis").unwrap();
    let cx = DefaultsContext {
        job,
        regions: None,
        machine: Some(&z1),
        tool: None,
        boundary: None,
        part_xy: None,
        part_z: None,
    };
    let mut v = defaults(kind, &cx).unwrap_or_else(|e| panic!("{kind}: {e}"));
    v["tool"] = tool.into();
    for (k, x) in extra.as_object().unwrap() {
        v[k] = x.clone();
    }
    serde_json::from_value(v).unwrap_or_else(|e| panic!("{kind}: {e}"))
}

/// The knob with one more program of its own: `op` alone.
fn knob_and(op: Operation) -> Job {
    let mut job = knob();
    let mut p = job.programs[0].clone();
    p.name = "pin".into();
    p.operations = vec![op];
    job.programs.push(p);
    job
}

/// The error `plan` gives, as text.
fn refused(job: &Job) -> String {
    match plan(job) {
        Ok(_) => panic!("planned"),
        Err(e) => e.to_string(),
    }
}

/// A vise job of two V-carves of an arrow (the inlay test's), the second a male plug `deep`.
fn vcarves(deep: f64) -> Job {
    let arrow = json!([[
        [10.0, 10.0],
        [30.0, 10.0],
        [30.0, 5.0],
        [42.0, 15.0],
        [30.0, 25.0],
        [30.0, 20.0],
        [10.0, 20.0]
    ]]);
    let op = |id: &str, extra: Value| {
        let mut o = json!({"id": id, "type": "vcarve", "tool": 1, "paths": arrow, "max_depth": 1.2,
            "stepover": 0.2, "sample": 0.1, "feed": 800.0, "plunge_feed": 60.0});
        for (k, v) in extra.as_object().unwrap() {
            o[k] = v.clone();
        }
        o
    };
    let doc = json!({
        "schema_version": "0.2", "name": "vcarve",
        "models": [{"id": "bar", "kind": "profile", "points": [[-30.0, 12.0], [0.0, 12.0]]}],
        "tools": [{"number": 1, "library": "makera-starter", "tool": "vbit-90-3.175"}],
        "setups": [{"id": "s", "name": "s", "machine": "makera-z1-4axis",
                    "stock": {"shape": "box", "min": [0.0, 0.0, -10.0], "max": [55.0, 30.0, 0.0]},
                    "clearance": 5.0, "part": ["bar"], "spindle_rpm": 12000,
                    "operations": [op("a", json!({"max_depth": 0.3})),
                                   op("b", json!({"inlay": "male", "start_depth": deep, "glue_gap": 0.1}))],
                    "outputs": [{"name": "out", "title": "out", "operations": ["a", "b"]}]}]
    });
    let libs = marcam::profiles::builtin_libraries();
    marcam::project::jobs_from_any_with(&doc.to_string(), &libs, &|_| None)
        .unwrap()
        .remove(0)
        .1
}

/// The male plug's depth warning, word for word: it names the operation by `*next_op` as it is
/// when the warning is made, one past the operation's own number (the second operation, number 1
/// in the plan, says "#2"); the note is the second operation's.
#[test]
fn the_vcarve_plug_warning_names_the_next_number() {
    let tps = plan(&vcarves(1.0)).unwrap();
    assert_eq!(tps.len(), 1);
    assert_eq!(
        tps[0].notes,
        ["(Warning: vcarve (#2): the male plug goes 2.20 mm deep (start depth and carve depth), deeper than the bit's 1.59 mm of V: its shank would rub the plug's walls; lower the start depth or the carve depth)"]
    );
    assert_eq!(tps[0].note_ops, [Some(1)]);
    // (within the V: no warning)
    assert!(plan(&vcarves(0.3)).unwrap()[0].notes.is_empty());
}

/// The fields of a toolpath besides its moves: its first tool, safe height, plunge limit, ramp,
/// notes and which operation each is of, and the zero's comment.
#[test]
fn the_toolpaths_fields_are_as_they_were() {
    let tp = &plan(&vcarves(1.0)).unwrap()[0];
    assert_eq!(tp.tool, Some((1, "90 deg V-bit, 3.175 mm".to_string())));
    assert_eq!(
        (tp.safe_r, tp.plunge_limit, tp.ramp_angle, tp.reset_a),
        (5.0, Some(60.0), Some(30.0), false)
    );
    assert_eq!(
        tp.origin_comment.as_deref(),
        Some("Zero: the setup's work coordinates, Z up (Z0 = top of the stock)")
    );
    let tps = plan(&knob()).unwrap();
    let got: Vec<_> = tps
        .iter()
        .map(|tp| {
            (
                tp.name.as_str(),
                tp.tool.clone().map(|t| t.0),
                tp.safe_r,
                tp.plunge_limit,
                tp.ramp_angle,
                tp.notes.clone(),
                tp.note_ops.clone(),
            )
        })
        .collect();
    assert_eq!(
        got,
        [
            (
                "knob_1_profile",
                Some(1),
                15.5,
                None,
                Some(30.0),
                vec![],
                vec![]
            ),
            (
                "knob_2_knurl",
                Some(2),
                15.5,
                None,
                Some(30.0),
                vec![
                    "Pattern is rotationally symmetric: A start position does not matter"
                        .to_string()
                ],
                vec![None]
            ),
        ]
    );
}

/// A tool of the wrong shape found inside a strategy's own arm (rotary wall finishing's flank
/// cutting wants a flat, rotary adaptive finishing a ball) names the operation as the job has it.
#[test]
fn wrong_shapes_inside_an_arm_name_the_operation() {
    let k = knob();
    let wall = knob_and(op_of(&k, "rotary_wall", 3, json!({"flank": true})));
    assert!(matches!(
        plan(&wall),
        Err(marcam::Error::WrongToolShape {
            tool: 3,
            operation: "rotary_wall",
            needs: "flat",
            ..
        })
    ));
    assert_eq!(
        refused(&wall),
        "program pin: rotary_wall needs a flat tool, T3 is not one"
    );
    let raf = knob_and(op_of(&k, "rotary_adaptive_finish", 1, json!({})));
    assert_eq!(
        refused(&raf),
        "program pin: rotary_adaptive_finish needs a ball or tapered_ball tool, T1 is not one"
    );
}

/// The errors the planner gives itself, word for word: a setup that cannot run a program, and a Y
/// offset the tool cannot take.
#[test]
fn the_planners_errors_are_as_they_were() {
    let k = knob();
    let cases = [
        (
            knob_and(op_of(&k, "rotary_adaptive_finish", 3, json!({"y_offset": 2.0}))),
            "program pin: a Y offset of 2 mm is more than the ball's radius (1.5875 mm)",
        ),
        (
            knob_and(op_of(&k, "rotary_parallel", 1, json!({"y_offset": 1.0}))),
            "program pin: a Y offset needs a ball tool",
        ),
        (
            knob_and(op_of(&k, "rotary_parallel", 3, json!({"y_offset": 2.0}))),
            "program pin: a Y offset of 2 mm is more than the ball's radius (1.5875 mm)",
        ),
        (
            knob_and(op_of(&k, "rotary_flowline", 3, json!({"y_range": [1.0, 2.0]}))),
            "program pin: rotary flowline over the axis runs at Y 0, outside its Y range [1, 2]: take 0 in, or set Blade sides",
        ),
    ];
    for (job, want) in &cases {
        assert_eq!(refused(job), *want);
    }
    let mut vise = vcarves(0.3);
    vise.programs[0]
        .operations
        .push(op_of(&k, "rotary_parallel", 1, json!({})));
    assert_eq!(
        refused(&vise),
        "program out: rotary operations need bar stock on the rotary axis, not a vise setup"
    );
    let mut vise = vcarves(0.3);
    vise.programs[0]
        .operations
        .push(op_of(&k, "face", 1, json!({"index_a": 30.0})));
    assert_eq!(
        refused(&vise),
        "program out: index_a 30 on a vise setup (it has no rotary axis)"
    );
}

/// The plan cache on the knob with a rotary parallel and a rotary flowline (planned again from
/// the cache, each's links or shank check made again): every operation planned the first time,
/// every one reused the second, and with the knurl's feed changed that one alone planned again;
/// the keys in the order the operations are (their values: what the key is made of, as on
/// 87d9a420; a change of the hasher in the toolchain would change them too), and the toolpaths
/// the same as with no cache.
#[test]
fn the_plan_cache_counts_and_keys_are_as_they_were() {
    let mut job = knob();
    let par = op_of(
        &job,
        "rotary_parallel",
        3,
        json!({"x_range": [-28.0, -16.0]}),
    );
    let flow = op_of(
        &job,
        "rotary_flowline",
        3,
        json!({"x_range": [-28.0, -16.0]}),
    );
    job.programs[1].operations.extend([par, flow]);
    let mut cache = PlanCache::new();
    let a = plan_with_mesh_cached(&job, None, &mut cache).unwrap();
    let first = cache.take_used();
    assert_eq!(cache.take_counts(), (0, 5));
    assert_eq!(a, plan(&job).unwrap());
    let b = plan_with_mesh_cached(&job, None, &mut cache).unwrap();
    assert_eq!(cache.take_counts(), (5, 0));
    assert_eq!(cache.take_used(), first);
    assert_eq!(a, b);
    if let Operation::HelicalKnurl(o) = &mut job.programs[1].operations[0] {
        o.feed += 10.0;
    }
    let c = plan_with_mesh_cached(&job, None, &mut cache).unwrap();
    assert_eq!(cache.take_counts(), (4, 1));
    let used = cache.take_used();
    assert_eq!(used.len(), 5);
    for (k, (u, f)) in used.iter().zip(&first).enumerate() {
        assert_eq!(u == f, k != 1, "key {k}");
    }
    assert_eq!(c, plan(&job).unwrap());
    assert_eq!(first, KEYS);
}

const KEYS: [&str; 5] = [
    "9e93a2154ea1ecac",
    "34ae32b6065f6b95",
    "0f1d9d773d93b704",
    "fb866903e0143332",
    "fea304369bef563c",
];
