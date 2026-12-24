//! More mesh features (survey item 44): with a setup's `features = "more"` the part's slots,
//! steps, counterbores and (indexed) holes into its sides are recognised for picking, on
//! `tests/fixtures/more_features` (`block.scad`: a slot, a step, a counterbore over a through
//! hole; `shaft.scad`: a cross hole and a hole into its side). Without it, as before: the slot
//! is a pocket, the step a flat face, the counterbore two holes, the side hole a surface (it
//! is typed by hand). Picked, the new features fill the operations as the old picks and the
//! typed numbers did: the same programs, fewer picks, and no hand-typed side hole.

use marcam::pickables::{apply, pickables, ApplyContext, Frame, Pickable};
use marcam::Mesh;
use serde_json::{json, Map, Value};
use std::path::PathBuf;

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/more_features")
}

fn picks(mesh: &Mesh, sides: bool, more: bool) -> Vec<Pickable> {
    pickables(
        mesh,
        Frame::Xyz {
            index_a: 0.0,
            sides,
            more,
        },
    )
}

fn one<'a>(p: &'a [Pickable], kind: &str) -> &'a Pickable {
    let v: Vec<_> = p.iter().filter(|x| x.kind == kind).collect();
    assert_eq!(
        v.len(),
        1,
        "{kind}: {:?}",
        v.iter().map(|x| &x.label).collect::<Vec<_>>()
    );
    v[0]
}

fn fill(op: &str, p: &[&Pickable], tool: f64) -> Map<String, Value> {
    let cx = ApplyContext {
        stock_top: Some(0.0),
        tool_diameter: Some(tool),
        model: "part".into(),
        op: None,
    };
    apply(op, p, &cx).unwrap().0
}

#[test]
fn block_slot_step_counterbore() {
    let mesh = Mesh::load(&dir().join("block.stl")).unwrap();
    let old = picks(&mesh, false, false);
    let new = picks(&mesh, false, true);
    for k in ["slot", "step", "counterbore"] {
        assert!(old.iter().all(|p| p.kind != k), "{k} without the setting");
    }
    // what was there stays (old picks are found again)
    for p in &old {
        assert!(new.iter().any(|q| q.id == p.id), "{} kept", p.id);
    }
    let slot = one(&new, "slot");
    assert_eq!(slot.label, "Slot 6.00 wide, 30.00 long, 4.00 deep");
    assert_eq!(slot.data["ends"], json!([[10.0, 28.0], [34.0, 28.0]]));
    let step = one(&new, "step");
    assert!(step.label.starts_with("Step at Z-5.00"), "{}", step.label);
    let cb = one(&new, "counterbore");
    assert_eq!(
        cb.label,
        "Counterbore 10.00 x 4.00 deep, hole 5.50 mm through"
    );
    // the operations as the old picks fill them
    let pocket = one(&old, "pocket");
    let face = old
        .iter()
        .find(|p| p.kind == "flat_face" && p.faces == step.faces)
        .unwrap();
    let hole = |d: f64| {
        old.iter()
            .find(|p| p.kind == "hole" && p.data["diameter"] == json!(d))
            .unwrap()
    };
    assert_eq!(
        fill("pocket", &[slot], 3.175),
        fill("pocket", &[pocket], 3.175)
    );
    assert_eq!(fill("face", &[step], 3.175), fill("face", &[face], 3.175));
    assert_eq!(
        fill("bore", &[cb], 3.175),
        fill("bore", &[hole(10.0)], 3.175)
    );
    assert_eq!(fill("drill", &[cb], 5.5), fill("drill", &[hole(5.5)], 5.5));
    eprintln!("pocket {}", Value::Object(fill("pocket", &[slot], 3.175)));
    eprintln!("face {}", Value::Object(fill("face", &[step], 3.175)));
    eprintln!("bore {}", Value::Object(fill("bore", &[cb], 3.175)));
    eprintln!("drill {}", Value::Object(fill("drill", &[cb], 5.5)));
}

#[test]
fn shaft_hole_in_its_side() {
    let mesh = Mesh::load(&dir().join("shaft.stl")).unwrap();
    let old = picks(&mesh, true, false);
    let new = picks(&mesh, true, true);
    let side: Vec<_> = new
        .iter()
        .filter(|p| p.kind == "hole" && p.data["index_a"].is_number())
        .collect();
    assert_eq!(side.len(), 1);
    let h = side[0];
    assert_eq!(
        h.label,
        "Hole 4.00 mm blind, 6.00 deep, in the side at A90.0"
    );
    // before: no hole there, a surface
    assert!(old
        .iter()
        .all(|p| !p.data["index_a"].is_number() || p.kind != "hole"));
    assert!(old
        .iter()
        .any(|p| p.kind == "surface" && p.faces == h.faces[..1]));
    // what was there stays: the surfaces the hole was among them
    for p in &old {
        assert!(new.iter().any(|q| q.id == p.id), "{} kept", p.id);
    }
    let v = fill("drill", &[h], 4.0);
    eprintln!("side drill {}", Value::Object(v.clone()));
    assert_eq!(v["index_a"], json!(90.0));
    assert_eq!(v["points"], json!([[-40.0, 0.0]]));
    assert_eq!(v["top"], json!(12.0));
    assert_eq!(v["depth"], json!(6.0));
    // a hole up already and one in the side: two picks, two ways
    let cross = new
        .iter()
        .find(|p| p.kind == "hole" && p.data["index_a"].is_null())
        .unwrap();
    let cx = ApplyContext {
        stock_top: Some(0.0),
        tool_diameter: Some(4.0),
        model: "part".into(),
        op: None,
    };
    assert!(apply("drill", &[cross, h], &cx).is_err());
}

#[test]
fn the_setting_is_the_setups_and_the_programs_are_the_same() {
    let (text, _) = marcam::project_file::read_bundle(
        &std::fs::read(dir().join("more_features_before_after.marcam")).unwrap(),
    )
    .unwrap();
    let (p, _) = marcam::project::Project::from_json_any(&text).unwrap();
    let mesh_of = |src: &marcam::job::MeshSource| src.load(&dir()).map_err(|e| e.to_string());
    for (setup, more, sides) in [
        ("before", false, false),
        ("after", true, false),
        ("ibefore", false, true),
        ("iafter", true, true),
    ] {
        let (_, _, frame) =
            marcam::pickables::setup_part(&p, Some(setup), None, 0.0, &mesh_of).unwrap();
        assert_eq!(
            frame,
            Frame::Xyz {
                index_a: 0.0,
                sides,
                more
            },
            "{setup}"
        );
    }
    // the operations the new picks fill are the old ones: the same programs
    let libs = marcam::profiles::builtin_libraries();
    let meshes = |src: &marcam::job::MeshSource| src.load(&dir()).ok();
    let jobs = marcam::project::jobs_from_any_with(&text, &libs, &meshes).unwrap();
    let m = marcam::profiles::builtin_machine("makera-z1-4axis").unwrap();
    let nc = |id: &str| {
        let job = &jobs.iter().find(|(s, _)| s == id).unwrap().1;
        let tp = marcam::plan_with_mesh(job, None).unwrap().remove(0);
        let text = marcam::post(&tp, &m.post);
        assert!(marcam::verify_gcode(&text, &marcam::limits_for(&tp, &m.post)).is_empty());
        text.lines().skip(1).collect::<Vec<_>>().join("\n")
    };
    assert_eq!(nc("before"), nc("after"));
    assert_eq!(nc("ibefore"), nc("iafter"));
}

#[test]
fn a_project_picking_the_side_holes_surface_still_resolves() {
    // a 3D raster that picked the side hole's wall as a surface (as before the setting), in
    // the shaft's after setup (features = "more"): its pick is found again
    let mesh = Mesh::load(&dir().join("shaft.stl")).unwrap();
    let old = picks(&mesh, true, false);
    let new = picks(&mesh, true, true);
    let h = new
        .iter()
        .find(|p| p.kind == "hole" && p.data["index_a"].is_number())
        .unwrap();
    let surf = old
        .iter()
        .find(|p| p.kind == "surface" && p.faces == h.faces[..1])
        .unwrap();
    let (text, _) = marcam::project_file::read_bundle(
        &std::fs::read(dir().join("more_features_before_after.marcam")).unwrap(),
    )
    .unwrap();
    let mut doc: Value =
        serde_json::from_str(&marcam::project_file::to_json_text(&text).unwrap()).unwrap();
    let iafter = doc["setups"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|s| s["id"] == "iafter")
        .unwrap();
    iafter["operations"].as_array_mut().unwrap().push(json!({
        "id": "isurf", "name": "3D raster on the side hole's wall", "type": "raster3d",
        "tool": 3, "angle": 0.0, "direction": "climb", "feed": 300.0, "floor": 0.0,
        "index_a": 0.0, "lead_in": 1.25, "leave_xy": 0.0, "leave_z": 0.0, "pattern": "zigzag",
        "plunge_feed": 60.0, "ramp_angle": 30.0, "rest_tool": 0, "sample": 0.5, "scallop": 0.0,
        "smoothing": 0.005, "step_down": 2.5, "stepover": 0.75, "tolerance": 0.005,
        "x_range": [-60.0, 0.0], "y_range": [-12.0, 12.0],
        "picks": [surf.signature]
    }));
    let mesh_of = |src: &marcam::job::MeshSource| src.load(&dir()).map_err(|e| e.to_string());
    let (_, report) = marcam::replace::resolve(&doc, &mesh_of, &|_, _| Some(4.0)).unwrap();
    let r = report.iter().find(|r| r.op == "isurf").unwrap();
    assert!(r.ok, "{r:?}");
}
