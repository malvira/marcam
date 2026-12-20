//! Rest material on picked faces in the page's engine: `plan_and_post` only reads the check's
//! kept answer and says `rest_pending` on a miss; `rest_check` measures (a worker of the
//! page's own) and keeps it, so the next plan of the same toolpaths has the warning in
//! `programs[].warnings` with the operation's project id, a feed edit hitting the same answer.
use marcam_wasm::api;
use serde_json::{json, Value};

/// The knob's 5 mm radius step (3 mm long, a concave corner at each end) finished by a 3.175 ball
/// (op "fin"), on that face alone: the ball cannot reach into its corners.
fn doc(feed: f64) -> (Value, Vec<u8>) {
    let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/knob");
    let text = std::fs::read_to_string(dir.join("knob_finish.marcam.toml")).unwrap();
    let (p, _) = marcam::project::Project::from_json_any(&text).unwrap();
    let mut d: Value = serde_json::to_value(&p).unwrap();
    let mesh = std::fs::read(dir.join("knob.stl")).unwrap();
    d["setups"][0]["part"] = json!(["mesh"]);
    let r = api::face_regions(&d.to_string(), "mesh", &mesh);
    let step = r["regions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| {
            g["shape"] == "cylinder"
                && (g["r"][0].as_f64().unwrap() - 5.0).abs() < 0.1
                && (g["r"][1].as_f64().unwrap() - 5.0).abs() < 0.1
        })
        .unwrap_or_else(|| panic!("the step's face in {r}"))["id"]
        .as_str()
        .unwrap()
        .to_string();
    let mut op = d["setups"][0]["operations"][1].clone();
    op["id"] = json!("fin");
    op["x_range"] = json!([-19.0, -14.0]);
    op["feed"] = json!(feed);
    op["geometry"] = json!([{"kind": "faces", "model": "mesh", "ids": [step]}]);
    d["setups"][0]["operations"] = json!([op]);
    d["setups"][0]["outputs"] = json!([{"name": "prog", "title": "t", "operations": ["fin"]}]);
    (d, mesh)
}

fn warnings(r: &Value) -> Vec<String> {
    assert!(r.get("error").is_none(), "{r}");
    r["programs"][0]["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| w.as_str().unwrap().to_string())
        .collect()
}

#[test]
fn the_plan_waits_for_the_check_and_then_has_it() {
    let (d, mesh) = doc(600.0);
    let opts = json!({"setup": "setup1"}).to_string();
    // the plan: no measuring, so no warning yet and the page told to ask
    let r = api::plan_and_post(&d.to_string(), "", &mesh, &opts);
    assert_eq!(r["rest_pending"], true, "{r}");
    assert!(warnings(&r).iter().all(|w| !w.starts_with("REST: ")));
    // the check: the warning, the operation by its project id; not kept before
    let c = api::rest_check(&d.to_string(), &opts, &mesh);
    assert!(c.get("error").is_none(), "{c}");
    assert_eq!(c["kept"], false);
    let said = c["warnings"]["prog"][0].as_str().expect("a warning");
    assert!(
        said.starts_with("REST: rotary_parallel fin leaves "),
        "{said}"
    );
    assert_eq!(
        c["by_program"][0][0],
        json!(said),
        "by place in the job too"
    );
    assert!(c["key"].is_string());
    // (a worker with no toolpaths handed over plans nothing for it)
    let no = api::rest_check(
        &d.to_string(),
        &json!({"setup": "setup1", "only_seeded": true, "plan_key": "none"}).to_string(),
        &mesh,
    );
    assert_eq!(no["skipped"], true, "{no}");
    // asked again: kept
    assert_eq!(api::rest_check(&d.to_string(), &opts, &mesh)["kept"], true);
    // the plan after it has it in the program's warnings, nothing pending, also after a feed edit
    for feed in [600.0, 900.0] {
        let (d, mesh) = doc(feed);
        let r = api::plan_and_post(&d.to_string(), "", &mesh, &opts);
        assert_eq!(r["rest_pending"], false, "feed {feed}");
        assert!(
            warnings(&r).contains(&said.to_string()),
            "feed {feed}: {:?}",
            warnings(&r)
        );
    }
}

#[test]
fn no_checked_operation_has_no_key_and_nothing_pending() {
    // (no picks: the operation is not checked)
    let (mut d, mesh) = doc(600.0);
    d["setups"][0]["operations"][0]["geometry"] = json!([]);
    let opts = json!({"setup": "setup1"}).to_string();
    let r = api::plan_and_post(&d.to_string(), "", &mesh, &opts);
    assert!(r.get("error").is_none(), "{r}");
    assert!(r["rest_key"].is_null(), "{}", r["rest_key"]);
    assert_eq!(r["rest_pending"], false);
    assert!(api::rest_check(&d.to_string(), &opts, &mesh)["key"].is_null());
}
