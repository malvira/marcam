//! An operation that cuts nothing is taken back out with its tool change; replayed from the plan
//! cache it must leave the tool before it in the spindle, as a fresh plan does. (full-30, stress:
//! knob_finish with every type added: a rotary turning that cut nothing was replayed as if its
//! tool were in, and the parting after it, with that tool, was written with no tool change)
use marcam_wasm::api;
use serde_json::{json, Value};

fn programs(r: &Value) -> Vec<(String, String)> {
    assert!(r.get("error").is_none(), "{r}");
    r["programs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            (
                p["name"].as_str().unwrap().to_string(),
                p["gcode"].as_str().unwrap().to_string(),
            )
        })
        .collect()
}

#[test]
fn an_operation_that_cuts_nothing_leaves_the_tool_before_it_when_replayed() {
    let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/knob");
    let text = std::fs::read_to_string(dir.join("knob_finish.marcam.toml")).unwrap();
    let (p, _) = marcam::project::Project::from_json_any(&text).unwrap();
    let mut doc: Value = serde_json::to_value(&p).unwrap();
    let mesh = std::fs::read(dir.join("knob.stl")).unwrap();
    let opts = json!({"setup": "setup1"}).to_string();
    let add = |doc: &mut Value, ty: &str, id: &str| {
        let mut op = api::op_defaults(
            &doc.to_string(),
            &json!({"type": ty, "setup": "setup1"}).to_string(),
            &mesh,
        );
        assert!(op.get("error").is_none(), "{op}");
        op["id"] = json!(id);
        op["type"] = json!(ty);
        doc["setups"][0]["operations"]
            .as_array_mut()
            .unwrap()
            .push(op);
        let outs = doc["setups"][0]["outputs"].as_array_mut().unwrap();
        outs.last_mut().unwrap()["operations"]
            .as_array_mut()
            .unwrap()
            .push(json!(id));
        api::plan_and_post(&doc.to_string(), "", &mesh, &opts)
    };
    // adaptive finishing with T3, then a rotary pocket with T1 that cuts nothing (taken back
    // out, its tool change with it): the parting after it, with T1, changes back to T1
    for (ty, id) in [
        ("rotary_adaptive_finish", "afin"),
        ("rotary_pocket", "pocket"),
    ] {
        let r = add(&mut doc, ty, id);
        assert!(r.get("error").is_none(), "{r}");
    }
    // the parting: replanned from the cache, as a fresh plan writes it
    let cached = programs(&add(&mut doc, "parting", "part"));
    let fresh = programs(&api::plan_and_post(
        &doc.to_string(),
        "",
        &std::fs::read(dir.join("knob.stl")).unwrap(),
        &json!({"setup": "setup1", "cache": false}).to_string(),
    ));
    assert_eq!(cached.len(), fresh.len());
    for ((name, a), (_, b)) in cached.iter().zip(&fresh) {
        assert!(
            a == b,
            "program {name} replanned from the cache differs from a fresh plan"
        );
    }
}
