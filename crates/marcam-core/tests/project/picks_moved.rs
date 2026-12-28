//! The part moved or turned in its setup (Center on axis, Fit to part, its handles): every operation's
//! picks found again where it is now (`marcam::replace::moved`). A face's id says where the face is,
//! so it changes with the part; its triangles do not.

use marcam::pickables::{pickables, setup_part, Pickable};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

use crate::common::root;

fn mesh_of(dir: PathBuf) -> impl Fn(&marcam::job::MeshSource) -> Result<marcam::Mesh, String> {
    move |src| src.load(&dir).map_err(|e| e.to_string())
}

fn no_tool(_: &marcam::project::Project, _: u32) -> Option<f64> {
    Some(3.0)
}

/// The setup's part and its features, as `project` places it.
fn features(project: &Value, setup: &str, dir: &Path) -> Vec<Pickable> {
    let (p, _) = marcam::project::Project::from_json_any(&project.to_string()).unwrap();
    let (_, part, frame) =
        setup_part(&p, Some(setup), None, 0.0, &mesh_of(dir.to_path_buf())).unwrap();
    pickables(&part, frame)
}

/// An operation of `kind` in setup 0 as the engine fills it in, with `with` over it.
fn filled(project: &Value, with: Value, dir: &Path) -> Value {
    let (p, _) = marcam::project::Project::from_json_any(&project.to_string()).unwrap();
    let sid = project["setups"][0]["id"].as_str().unwrap();
    let libs = marcam::profiles::builtin_libraries();
    let tool = with["tool"].as_u64().map(|n| n as u32);
    let meshes = |m: &str| {
        let src = p.model_source_in(p.setups.iter().find(|s| s.id == sid)?, m)?;
        src.load(dir).ok()
    };
    let mut v = p
        .op_defaults(
            with["type"].as_str().unwrap(),
            sid,
            tool,
            &[],
            &libs,
            None,
            &meshes,
        )
        .unwrap();
    for (k, x) in with.as_object().unwrap() {
        v[k] = x.clone();
    }
    v
}

/// `project` with these operations in setup 0, their picks found on the part where it is.
fn picked(mut project: Value, ops: Value, dir: &Path) -> Value {
    let ops: Vec<Value> = ops
        .as_array()
        .unwrap()
        .iter()
        .map(|o| filled(&project, o.clone(), dir))
        .collect();
    project["setups"][0]["operations"] = Value::Array(ops);
    let (out, report) =
        marcam::replace::resolve(&project, &mesh_of(dir.to_path_buf()), &no_tool).unwrap();
    assert!(report.iter().all(|r| r.ok), "{report:?}");
    out
}

fn op<'a>(p: &'a Value, id: &str) -> &'a Value {
    p["setups"][0]["operations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["id"] == id)
        .unwrap()
}

fn faces(o: &Value) -> Vec<String> {
    let mut v: Vec<String> = o["geometry"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|g| g["kind"] == "faces")
        .flat_map(|g| {
            g["ids"]
                .as_array()
                .unwrap()
                .iter()
                .map(|s| s.as_str().unwrap().to_string())
        })
        .collect();
    v.sort();
    v
}

#[test]
fn the_brackets_picks_follow_it_across_the_vise() {
    let dir = root().join("tests/fixtures/picking");
    let base: Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("bracket.project.json")).unwrap())
            .unwrap();
    let list = features(&base, "vise", &dir);
    let hole = list
        .iter()
        .find(|p| p.kind == "hole" && p.data["through"] == false)
        .unwrap();
    let floor = list
        .iter()
        .find(|p| p.kind == "flat_face" && p.label.contains("-5"))
        .unwrap_or_else(|| list.iter().find(|p| p.kind == "flat_face").unwrap());
    let before = picked(
        base,
        json!([
            {"id": "op1", "type": "drill", "tool": 1, "picks": [hole.signature]},
            {"id": "op2", "type": "raster3d", "tool": 3, "picks": [floor.signature]},
        ]),
        &dir,
    );
    // the part 3 mm along X and 2 along Y in its block
    let mut after = before.clone();
    after["models"][0]["translate"] = json!([3.0, 2.0, 0.0]);
    let (out, report) =
        marcam::replace::moved(&before, &after, &mesh_of(dir.to_path_buf()), &no_tool).unwrap();
    assert!(
        report.iter().all(|r| r.ok) && report.len() == 2,
        "{report:?}"
    );
    // the drill where the hole is now
    let pts = |p: &Value| op(p, "op1")["points"].clone();
    let (p0, p1) = (pts(&before), pts(&out));
    let shift = |p: &Value, k: usize| p[0][k].as_f64().unwrap();
    assert!(
        (shift(&p1, 0) - shift(&p0, 0) - 3.0).abs() < 1e-6
            && (shift(&p1, 1) - shift(&p0, 1) - 2.0).abs() < 1e-6,
        "{p0} -> {p1}"
    );
    // the faces those of the part as it is now, and the same ones of it
    let now = features(&out, "vise", &dir);
    let ids: Vec<String> = now.iter().flat_map(|p| p.faces.clone()).collect();
    let got = faces(op(&out, "op2"));
    assert!(
        !got.is_empty() && got.iter().all(|f| ids.contains(f)),
        "{got:?}"
    );
    assert_ne!(
        got,
        faces(op(&before, "op2")),
        "a face's id says where it is"
    );
    // nothing moved: nothing changed
    let (still, r) =
        marcam::replace::moved(&before, &before, &mesh_of(dir.to_path_buf()), &no_tool).unwrap();
    assert!(r.is_empty() && still == before);
}

#[test]
fn the_knobs_bands_and_painted_faces_follow_it_onto_the_axis() {
    let dir = root().join("examples/knob");
    let base = json!({
        "schema_version": "0.2", "name": "knob",
        "models": [{"id": "part", "name": "knob", "kind": "mesh", "file": "knob.stl", "axis": "x"}],
        "tools": [{"number": 2, "description": "3 ball", "kind": "ball", "diameter": 3.0, "flute_length": 12}],
        "setups": [{"id": "s1", "name": "4th", "kind": "rotary", "machine": "makera-z1-4axis", "clearance": 3.0, "part": ["part"], "spindle_rpm": 12000,
            "stock": {"shape": "cylinder", "radius": 13.0, "length": 50.0}, "holding": {"kind": "rotary_chuck", "tailstock": false},
            "operations": [], "outputs": []}]
    });
    let list = features(&base, "s1", &dir);
    let band = list.iter().find(|p| p.kind == "cylindrical_band").unwrap();
    let mut before = picked(
        base,
        json!([{"id": "op1", "type": "rotary_parallel", "tool": 2, "picks": [band.signature]}]),
        &dir,
    );
    // painted faces (their triangles' numbers) and faces picked by their ids alone
    let n = marcam::Mesh::load(&dir.join("knob.stl"))
        .unwrap()
        .triangles
        .len();
    let painted = &marcam::surface::painted_id(&(0..n).map(|k| k % 7 == 0).collect::<Vec<_>>());
    let lone = faces(op(&before, "op1"));
    let o2 = filled(
        &before,
        json!({"id": "op2", "type": "rotary_flowline", "tool": 2,
            "geometry": [{"kind": "faces", "model": "part", "ids": [painted]}]}),
        &dir,
    );
    let o3 = filled(
        &before,
        json!({"id": "op3", "type": "rotary_parallel", "tool": 2,
            "geometry": [{"kind": "faces", "model": "part", "ids": lone.clone()}]}),
        &dir,
    );
    before["setups"][0]["operations"]
        .as_array_mut()
        .unwrap()
        .extend([o2, o3]);
    // off the axis across it, as a part put on by its box's middle and centred
    let mut after = before.clone();
    after["models"][0]["translate"] = json!([-2.0, 0.4, -0.3]);
    let (out, report) =
        marcam::replace::moved(&before, &after, &mesh_of(dir.to_path_buf()), &no_tool).unwrap();
    assert!(report.iter().all(|r| r.ok), "{report:?}");
    let now = features(&out, "s1", &dir);
    let ids: Vec<String> = now.iter().flat_map(|p| p.faces.clone()).collect();
    for k in ["op1", "op3"] {
        let got = faces(op(&out, k));
        assert!(
            !got.is_empty() && got.iter().all(|f| ids.contains(f)),
            "{k}: {got:?}"
        );
        assert_ne!(got, lone, "{k}");
    }
    assert_eq!(
        faces(op(&out, "op1")),
        faces(op(&out, "op3")),
        "the same faces either way"
    );
    assert_eq!(faces(op(&out, "op2")), vec![painted.to_string()]);
    // and the faces are found where the part is (no "model has no face")
    let mut out = out;
    out["setups"][0]["outputs"] =
        json!([{"name": "all", "title": "all", "operations": ["op1", "op2", "op3"]}]);
    let libs = marcam::profiles::builtin_libraries();
    let jobs =
        marcam::project::jobs_from_any_with(&out.to_string(), &libs, &|src| src.load(&dir).ok())
            .unwrap();
    assert_eq!(jobs.len(), 1);
}

/// A setup given another part file, in the same place: a pick whose feature that part does not have
/// is said, also though nothing moved.
#[test]
fn a_setup_given_another_part_in_the_same_place() {
    let dir = root().join("tests/fixtures/picking");
    let mut p: Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("oval_grip.project.json")).unwrap())
            .unwrap();
    let sid = p["setups"][0]["id"].as_str().unwrap().to_string();
    let fs = features(&p, &sid, &dir);
    let pocket = |right: bool| {
        fs.iter()
            .find(|x| {
                x.kind == "pocket" && (x.data["outline"][0][0].as_f64().unwrap() > 30.0) == right
            })
            .unwrap()
            .signature
            .clone()
    };
    let op = |id: &str, right| json!({"id": id, "type": "pocket", "tool": 2, "rect": [1.0, 1.0, 5.0, 5.0], "depth": 1.0, "step_down": 0.5, "stepover": 0.5, "feed": 800.0, "plunge_feed": 200.0, "picks": [pocket(right)]});
    p["setups"][0]["operations"] = json!([op("left", false), op("right", true)]);
    p["models"][0]["file"] = json!("oval_grip_one_oval.stl");
    let find = |given: &[&str]| {
        marcam::replace::moved_given(&p, &p, given, &mesh_of(dir.clone()), &no_tool).unwrap()
    };
    let (q, report) = find(&[]);
    assert!(report.is_empty() && q == p, "{report:?}");
    let (q, report) = find(&[&sid]);
    let ok: Vec<(&str, bool)> = report.iter().map(|r| (r.op.as_str(), r.ok)).collect();
    assert_eq!(ok, [("left", true), ("right", false)], "{report:?}");
    let e = q["setups"][0]["operations"][1]["error"].as_str().unwrap();
    assert!(e.contains("not on the new model"), "{e}");
    // another setup whose part cannot be read stops nothing: its operations as they are, and, given
    // that part, in error
    let mut two = p.clone();
    let mut other = p["setups"][0].clone();
    other["id"] = json!("other");
    other["part"] = json!([]);
    other["operations"][0]["id"] = json!("left2");
    other["operations"][1]["id"] = json!("right2");
    two["setups"].as_array_mut().unwrap().insert(0, other);
    let find = |given: &[&str]| {
        marcam::replace::moved_given(&two, &two, given, &mesh_of(dir.clone()), &no_tool)
            .unwrap()
            .0
    };
    let errors = |q: &Value, k: usize| {
        let ops = q["setups"][k]["operations"].as_array().unwrap();
        ops.iter()
            .map(|o| o["error"].is_string())
            .collect::<Vec<_>>()
    };
    let q = find(&[&sid]);
    assert_eq!(
        (errors(&q, 0), errors(&q, 1)),
        (vec![false, false], vec![false, true])
    );
    let q = find(&["other", &sid]);
    assert_eq!(
        (errors(&q, 0), errors(&q, 1)),
        (vec![true, true], vec![false, true])
    );
}
