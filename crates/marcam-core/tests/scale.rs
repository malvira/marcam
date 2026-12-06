//! (Mar #30) A part scaled in its setup: `scale` along X, Y and Z, right after the axis mapping
//! and before the turn, about the file's origin (the page moves the part as it scales, to keep
//! its middle where it was). Picks and a work zero picked on the part go with it.

use marcam::job::MeshSource;
use marcam::project::Project;
use marcam::Mesh;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn source(v: Value) -> MeshSource {
    serde_json::from_value(v).unwrap()
}

#[test]
fn each_point_is_scaled_then_turned_then_moved() {
    let bytes = std::fs::read(root().join("examples/plate/dome.stl")).unwrap();
    let plain = source(json!({"file": "dome.stl", "axis": "z"}));
    // (1 along each axis: nothing written, the same part to the last bit)
    let v = serde_json::to_value(&plain).unwrap();
    assert!(v.get("scale").is_none(), "{v}");
    let ones = source(json!({"file": "dome.stl", "axis": "z", "scale": [1.0, 1.0, 1.0]}));
    assert_eq!(
        ones.mesh(&bytes).unwrap().triangles,
        plain.mesh(&bytes).unwrap().triangles
    );
    let s = source(
        json!({"file": "dome.stl", "axis": "z", "scale": [2.0, 1.0, 0.5],
        "rotate": [0.0, 0.0, 90.0], "translate": [1.0, 2.0, 3.0]}),
    );
    let v = serde_json::to_value(&s).unwrap();
    assert_eq!(v["scale"], json!([2.0, 1.0, 0.5]));
    let base = plain.mesh(&bytes).unwrap();
    let got = s.mesh(&bytes).unwrap();
    for (a, b) in base.triangles.iter().zip(&got.triangles) {
        for (p, q) in a.iter().zip(b) {
            // S: (2x, y, z/2); a quarter about Z: (-y, 2x, z/2); then moved
            let want = [-p[1] + 1.0, 2.0 * p[0] + 2.0, 0.5 * p[2] + 3.0];
            for k in 0..3 {
                assert!((q[k] - want[k]).abs() < 1e-9, "{p:?} -> {q:?}");
            }
        }
    }
    // (0 or less: refused, said)
    for bad in [json!([0.0, 1.0, 1.0]), json!([1.0, -1.0, 1.0])] {
        let e = source(json!({"file": "dome.stl", "scale": bad}))
            .mesh(&bytes)
            .unwrap_err()
            .to_string();
        assert!(e.contains("scale must be above 0"), "{e}");
    }
}

fn mesh_of(dir: PathBuf) -> impl Fn(&MeshSource) -> Result<Mesh, String> {
    move |src| src.load(&dir).map_err(|e| e.to_string())
}

fn no_tool(_: &Project, _: u32) -> Option<f64> {
    Some(3.0)
}

fn filled(project: &Value, with: Value, dir: &Path) -> Value {
    let (p, _) = Project::from_json_any(&project.to_string()).unwrap();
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

#[test]
fn the_brackets_picks_stay_picked_when_it_is_scaled() {
    let dir = root().join("tests/fixtures/picking");
    let mut base: Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("bracket.project.json")).unwrap())
            .unwrap();
    let (p, _) = Project::from_json_any(&base.to_string()).unwrap();
    let (_, part, frame) =
        marcam::pickables::setup_part(&p, Some("vise"), None, 0.0, &mesh_of(dir.clone())).unwrap();
    let list = marcam::pickables::pickables(&part, frame);
    let hole = list
        .iter()
        .find(|p| p.kind == "hole" && p.data["through"] == false)
        .unwrap();
    let floor = list.iter().find(|p| p.kind == "flat_face").unwrap();
    let ops: Vec<Value> = [
        json!({"id": "op1", "type": "drill", "tool": 1, "picks": [hole.signature]}),
        json!({"id": "op2", "type": "raster3d", "tool": 3, "picks": [floor.signature]}),
    ]
    .into_iter()
    .map(|o| filled(&base, o, &dir))
    .collect();
    base["setups"][0]["operations"] = Value::Array(ops);
    let (before, report) =
        marcam::replace::resolve(&base, &mesh_of(dir.clone()), &no_tool).unwrap();
    assert!(report.iter().all(|r| r.ok), "{report:?}");
    // a quarter bigger along each axis (the same faces, every angle kept)
    let mut after = before.clone();
    after["models"][0]["scale"] = json!([1.25, 1.25, 1.25]);
    let (out, report) =
        marcam::replace::moved(&before, &after, &mesh_of(dir.clone()), &no_tool).unwrap();
    assert!(
        report.iter().all(|r| r.ok) && report.len() == 2,
        "{report:?}"
    );
    // the drill where the hole is now: its point scaled about the file's origin, then moved
    let at = |p: &Value| -> Vec<f64> {
        let o = p["setups"][0]["operations"]
            .as_array()
            .unwrap()
            .iter()
            .find(|o| o["id"] == "op1")
            .unwrap();
        (0..2)
            .map(|k| o["points"][0][k].as_f64().unwrap())
            .collect()
    };
    let t: Vec<f64> = (0..2)
        .map(|k| before["models"][0]["translate"][k].as_f64().unwrap_or(0.0))
        .collect();
    let (p0, p1) = (at(&before), at(&out));
    for k in 0..2 {
        let want = (p0[k] - t[k]) * 1.25 + t[k];
        assert!((p1[k] - want).abs() < 1e-6, "{p0:?} -> {p1:?}");
    }
}

#[test]
fn a_work_zero_picked_on_the_part_goes_with_it_scaled() {
    let path = root().join("tests/fixtures/picking/bracket.project.json");
    let d = path.parent().unwrap().to_path_buf();
    let text = std::fs::read_to_string(&path).unwrap();
    let held = |post: Value, scale: Option<Value>| {
        let (p, _) = Project::from_json_any(&text).unwrap();
        let mut v: Value = serde_json::to_value(&p).unwrap();
        v["setups"][0]["post"] = post;
        if let Some(s) = scale {
            v["models"][0]["scale"] = s;
            v["models"][0]["rotate"] = json!([0.0, 0.0, 90.0]);
        }
        let libs = marcam::profiles::builtin_libraries();
        let job =
            marcam::project::jobs_from_any_with(&v.to_string(), &libs, &|src| src.load(&d).ok())
                .unwrap()
                .remove(0)
                .1;
        let mesh = marcam::load_mesh(&job, &d).unwrap();
        (job, mesh)
    };
    let (job, mesh) = held(json!({}), None);
    let faces = marcam::work_zero::face_points(&job, mesh.as_ref().unwrap());
    let hole = faces
        .iter()
        .find(|p| p.label.starts_with("hole axis"))
        .unwrap();
    // scaled half again and turned: the zero still on the same place of it (the hole's
    // axis, now 7.5 across)
    let scaled = held(json!({ "zero": hole.zero }), Some(json!([1.5, 1.5, 1.5])));
    let o = marcam::work_zero::resolve(&scaled.0, scaled.1.as_ref()).unwrap();
    let again = marcam::work_zero::face_points(&scaled.0, scaled.1.as_ref().unwrap());
    assert!(
        again
            .iter()
            .any(|p| p.label == "hole axis, D7.50" && (0..3).all(|k| (p.at[k] - o[k]).abs() < 1e-3)),
        "{o:?}"
    );
    // and picked there again, the same point of the file
    let back = again
        .iter()
        .find(|p| p.label == "hole axis, D7.50" && (0..3).all(|k| (p.at[k] - o[k]).abs() < 1e-3))
        .unwrap();
    let xyz = |z: &marcam::work_zero::WorkZero| serde_json::to_value(z).unwrap()["at"].clone();
    for k in 0..3 {
        let (a, b) = (
            xyz(&back.zero)[k].as_f64().unwrap(),
            xyz(&hole.zero)[k].as_f64().unwrap(),
        );
        assert!((a - b).abs() < 1e-4, "{a} {b}");
    }
}
