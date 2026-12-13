//! A model replaced: its operations' picks found again on it, and what the person typed kept
//! (2026-12-11, the toolpath survey's item 44: a spot drill's typed depth of 1 mm became the
//! new hole's 10.5 mm, and the spot ran as a full-depth peck drill). A value the picks gave and
//! nobody changed follows the new part; one the person changed stays theirs.

use marcam::pickables::{apply, ApplyContext};
use serde_json::{json, Value};
use std::path::PathBuf;

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/replace_keep")
}

fn project() -> Value {
    let text = std::fs::read_to_string(dir().join("project.toml")).unwrap();
    let (p, _) = marcam::project::Project::from_json_any(&text).unwrap();
    serde_json::to_value(&p).unwrap()
}

fn replaced(project: &Value) -> Value {
    let d = dir();
    let (out, report) = marcam::replace::replace_model(
        project,
        "plate",
        "plate.stl",
        &move |src| src.load(&d).map_err(|e| e.to_string()),
        &|_, _| Some(3.0),
    )
    .unwrap();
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

#[test]
fn a_typed_spot_depth_stays_when_the_model_is_replaced() {
    let before = project();
    let after = replaced(&before);
    // the spot: 1 mm, as typed (was 10.5, the holes' depth)
    assert_eq!(op(&after, "spot")["depth"], json!(1.0));
    // the drill's depth is the holes' (the part the same: as it was)
    assert_eq!(op(&after, "drill")["depth"], json!(10.5));
    // nothing else the person set changed either
    for id in ["spot", "drill", "chamfer"] {
        for (k, v) in op(&before, id).as_object().unwrap() {
            if k != "picks" {
                assert_eq!(&op(&after, id)[k], v, "{id}.{k}");
            }
        }
    }
}

#[test]
fn a_depth_the_picks_gave_follows_the_new_part() {
    let mut before = project();
    // (the holes as they were: 9.95 mm deep, the drill's 10.45 from them, never changed; the
    // spot's 1 mm typed)
    for o in before["setups"][0]["operations"].as_array_mut().unwrap() {
        if o["type"] != "drill" {
            continue;
        }
        for s in o["picks"].as_array_mut().unwrap() {
            s["data"]["bottom"] = json!(-9.95);
            s["data"]["depth"] = json!(9.95);
        }
        if o["id"] == "drill" {
            o["depth"] = json!(10.45);
        }
    }
    let after = replaced(&before);
    // the drill follows the holes as they are now; the spot keeps its 1 mm
    assert_eq!(op(&after, "drill")["depth"], json!(10.5));
    assert_eq!(op(&after, "spot")["depth"], json!(1.0));
}

/// The fields a pick gives an operation, worked out again from its signature alone (all that an
/// operation keeps of it), are the ones it gave: on every feature of the op test block and the
/// turned part, for every operation that takes it and fills its fields from it. (What the picks
/// gave is how a changed field is told from a given one.)
#[test]
fn a_picks_signature_gives_what_the_pick_gave() {
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/op_tests");
    let face_types = [
        "raster3d",
        "adaptive_finish",
        "rough3d",
        "waterline",
        "rotary_finish",
        "rotary_parallel",
        "rotary_adaptive_finish",
        "rotary_flowline",
    ];
    let types = marcam::ops::registry();
    let mut checked = 0;
    for (file, frame) in [
        (
            "op_block.stl",
            marcam::pickables::Frame::Xyz {
                index_a: 0.0,
                sides: false,
                more: false,
            },
        ),
        ("op_turned.stl", marcam::pickables::Frame::Rotary),
    ] {
        let mesh = marcam::Mesh::load(&fixtures.join(file)).unwrap();
        let list = marcam::pickables::pickables(&mesh, frame);
        let cx = ApplyContext {
            stock_top: Some(mesh.bounds().unwrap().1[2]),
            tool_diameter: Some(3.0),
            model: "part".into(),
            op: None,
        };
        for t in &types {
            let ty = t.kind;
            if face_types.contains(&ty) {
                continue;
            }
            let takes = marcam::pickables::accepts(ty);
            for p in list.iter().filter(|p| takes.contains(&p.kind.as_str())) {
                let Ok((real, _)) = apply(ty, &[p], &cx) else {
                    continue;
                };
                let was = marcam::replace::as_picked(&p.signature);
                let (from_sig, _) = apply(ty, &[&was], &cx)
                    .unwrap_or_else(|e| panic!("{file} {ty} {}: {e}", p.label));
                for (k, v) in &real {
                    if v.is_number() || v.is_boolean() || v.is_string() {
                        let w = &from_sig[k];
                        let same = match (v.as_f64(), w.as_f64()) {
                            (Some(a), Some(b)) => (a - b).abs() <= 2.5e-4,
                            _ => v == w,
                        };
                        assert!(
                            same,
                            "{file} {ty} {}: {k} {v} from the pick, {w} from its signature",
                            p.label
                        );
                        checked += 1;
                    }
                }
            }
        }
    }
    assert!(checked > 50, "{checked} fields checked");
}
