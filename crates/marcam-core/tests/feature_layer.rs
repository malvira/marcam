//! Machining features, STEP-NC-style (survey item 44): on `tests/fixtures/feature_layer` (a
//! plate with four 6 mm holes, spotted, drilled and chamfered), the operations keeping their
//! own picks (setup "before", as it was) against the same operations on one feature (setup
//! "after"). The model replaced by one changed elsewhere (a pocket added), then by one with a
//! hole gone:
//! the features are found again once for all their operations, re-picked once for all of
//! them, and listed with the operations that cut them. A project without features is saved as
//! before. `MAKE_FIXTURE=1 cargo test --test feature_layer make_fixture -- --ignored` writes
//! the project (`feature_layer_before_after.json`, then `marcam convert --bundle`).

use marcam::project::Project;
use serde_json::{json, Value};
use std::path::PathBuf;

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/feature_layer")
}

fn mesh_of(src: &marcam::job::MeshSource) -> Result<marcam::Mesh, String> {
    src.load(&dir()).map_err(|e| e.to_string())
}

#[test]
#[ignore]
fn make_fixture() {
    if std::env::var("MAKE_FIXTURE").is_err() {
        return;
    }
    let text = std::fs::read_to_string(dir().join("base.toml")).unwrap();
    let (p, _) = Project::from_json_any(&text).unwrap();
    let libs = marcam::profiles::builtin_libraries();
    let meshes = |id: &str| match &p.models.iter().find(|m| m.id == id)?.kind {
        marcam::project::ModelKind::Mesh(src) => src.load(&dir()).ok(),
        _ => None,
    };
    let mut doc = serde_json::to_value(&p).unwrap();
    for (s, setup) in ["before", "after"].iter().enumerate() {
        let (_, part, frame) =
            marcam::pickables::setup_part(&p, Some(setup), None, 0.0, &mesh_of).unwrap();
        let mut holes: Vec<_> = marcam::pickables::pickables(&part, frame)
            .into_iter()
            .filter(|x| x.kind == "hole")
            .collect();
        holes.sort_by(|a, b| a.id.cmp(&b.id));
        assert_eq!(holes.len(), 4);
        let picks: Vec<&marcam::pickables::Pickable> = holes.iter().collect();
        let mut ops = Vec::new();
        for (k, (ty, tool, name, depth)) in [
            ("drill", 1, "Spot the holes", Some(1.0)),
            ("drill", 2, "Drill the holes", None),
            ("chamfer", 3, "Chamfer the holes", None),
        ]
        .into_iter()
        .enumerate()
        {
            let mut op = p
                .op_defaults(ty, setup, Some(tool), &[], &libs, None, &meshes)
                .unwrap();
            let cx = marcam::pickables::ApplyContext {
                stock_top: marcam::pickables::stock_top(&p, setup),
                tool_diameter: Some(if tool == 3 { 6.0 } else { 3.0 }),
                model: "plate".into(),
                op: Some(op.clone()),
            };
            let (params, _) = marcam::pickables::apply(ty, &picks, &cx).unwrap();
            for (key, v) in params {
                op[key] = v;
            }
            if let Some(d) = depth {
                op["depth"] = json!(d);
            }
            op["id"] = json!(format!("{setup}{}", k + 1));
            op["name"] = json!(name);
            op["picks"] = Value::Array(holes.iter().map(|h| h.signature.clone()).collect());
            ops.push(op);
        }
        let ids: Vec<Value> = ops.iter().map(|o| o["id"].clone()).collect();
        doc["setups"][s]["operations"] = Value::Array(ops);
        doc["setups"][s]["outputs"] =
            json!([{"name": setup, "title": doc["setups"][s]["name"], "operations": ids}]);
    }
    // the after setup's operations on one feature
    let (mut doc, made) = marcam::features::adopt(&doc).unwrap();
    for op in doc["setups"][0]["operations"].as_array_mut().unwrap() {
        op.as_object_mut().unwrap().remove("feature");
    }
    let keep: Vec<Value> = doc["features"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| f["setup"] == "after")
        .cloned()
        .collect();
    assert_eq!(keep.len(), 1, "{made:?}");
    let mut keep = keep;
    keep[0]["id"] = json!("f1");
    doc["features"] = Value::Array(keep);
    for op in doc["setups"][1]["operations"].as_array_mut().unwrap() {
        op["feature"] = json!("f1");
    }
    std::fs::write(
        dir().join("feature_layer_before_after.json"),
        serde_json::to_string_pretty(&doc).unwrap() + "\n",
    )
    .unwrap();
}

/// The fixture as JSON, its model file replaced by `file` and every operation's picks found
/// again: the project and the reports.
fn replaced(file: &str) -> (Value, Vec<marcam::replace::OpReport>) {
    let (text, _) = marcam::project_file::read_bundle(
        &std::fs::read(dir().join("feature_layer_before_after.marcam")).unwrap(),
    )
    .unwrap();
    let doc: Value =
        serde_json::from_str(&marcam::project_file::to_json_text(&text).unwrap()).unwrap();
    marcam::replace::replace_model(
        &doc,
        "plate",
        file,
        &mesh_of,
        &marcam::replace::inline_tool_diameter,
    )
    .unwrap()
}

/// How many signatures are looked for when the model is replaced: every operation's own picks,
/// and each feature's once.
fn lookups(doc: &Value, setup: &str) -> usize {
    let s = doc["setups"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == setup)
        .unwrap();
    let own: usize = s["operations"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|o| o.get("feature").is_none())
        .map(|o| o["picks"].as_array().map_or(0, Vec::len))
        .sum();
    let feats: usize = doc["features"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|f| f["setup"] == setup)
        .map(|f| f["signatures"].as_array().map_or(0, Vec::len))
        .sum();
    own + feats
}

#[test]
fn the_holes_found_again_once_and_repicked_once() {
    // a pocket added elsewhere: every operation found again, the same programs either way
    let (doc, rep) = replaced("plate_b.stl");
    assert!(rep.iter().all(|r| r.ok), "{rep:?}");
    let spot = doc["setups"][1]["operations"][0]["depth"].clone();
    assert_eq!(
        spot,
        json!(1.0),
        "the spot drill on the feature stays 1 deep"
    );
    let (bl, al) = (lookups(&doc, "before"), lookups(&doc, "after"));
    eprintln!("pocket added: {bl} lookups before, {al} after; all 6 operations found again");
    assert_eq!((bl, al), (12, 4));
    assert_eq!(
        rep.iter()
            .filter(|r| r.feature.as_deref() == Some("f1"))
            .count(),
        3
    );
    let points = |setup: &str, op: &str| {
        let s = doc["setups"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["id"] == setup)
            .unwrap();
        let o = s["operations"]
            .as_array()
            .unwrap()
            .iter()
            .find(|o| o["id"] == op)
            .unwrap();
        let mut o = o.clone();
        // (not the operation's own fields: the before setup's are reset by the replace path on
        // main, a bug of its own, fixed there; the feature's path keeps them, checked below)
        for k in ["id", "feature", "picks", "depth", "peck", "width"] {
            o.as_object_mut().unwrap().remove(k);
        }
        o
    };
    for k in 1..=3 {
        assert_eq!(
            points("before", &format!("before{k}")),
            points("after", &format!("after{k}"))
        );
    }

    // a hole gone: before, three operations in error, each to pick again; after, the feature
    // in error, its three operations naming it, picked again once
    let (doc, rep) = replaced("plate_c.stl");
    let bad = |setup: &str| rep.iter().filter(|r| r.setup == setup && !r.ok).count();
    assert_eq!((bad("before"), bad("after")), (3, 3));
    assert!(doc["features"][0]["error"].is_string());
    assert!(rep.iter().filter(|r| r.setup == "after").all(|r| r
        .error
        .as_deref()
        .unwrap()
        .starts_with("feature f1: ")));
    let p: Project = serde_json::from_value(doc.clone()).unwrap();
    let (_, part, frame) =
        marcam::pickables::setup_part(&p, Some("after"), None, 0.0, &mesh_of).unwrap();
    let sigs: Vec<Value> = marcam::pickables::pickables(&part, frame)
        .into_iter()
        .filter(|x| x.kind == "hole")
        .map(|x| x.signature)
        .collect();
    assert_eq!(sigs.len(), 3);
    let v = marcam::features::repick(&doc, "f1", sigs).unwrap();
    let (doc, rep) =
        marcam::replace::resolve(&v, &mesh_of, &marcam::replace::inline_tool_diameter).unwrap();
    assert!(
        rep.iter().filter(|r| r.setup == "after").all(|r| r.ok),
        "{rep:?}"
    );
    assert!(doc["features"][0].get("error").is_none());
    // the operations' own choices kept: the spot drill 1 deep, its peck, the chamfer's width
    let after = |op: &str, k: &str| {
        let s = doc["setups"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["id"] == "after")
            .unwrap();
        s["operations"]
            .as_array()
            .unwrap()
            .iter()
            .find(|o| o["id"] == op)
            .unwrap()[k]
            .clone()
    };
    let (text, _) = marcam::project_file::read_bundle(
        &std::fs::read(dir().join("feature_layer_before_after.marcam")).unwrap(),
    )
    .unwrap();
    let saved: Value =
        serde_json::from_str(&marcam::project_file::to_json_text(&text).unwrap()).unwrap();
    let was = |op: &str, k: &str| {
        saved["setups"][1]["operations"]
            .as_array()
            .unwrap()
            .iter()
            .find(|o| o["id"] == op)
            .unwrap()[k]
            .clone()
    };
    assert_eq!(after("after1", "depth"), json!(1.0));
    for (op, k) in [
        ("after1", "peck"),
        ("after2", "depth"),
        ("after2", "peck"),
        ("after3", "width"),
    ] {
        assert_eq!(after(op, k), was(op, k), "{op} {k}");
    }
    // and their points the three holes left
    assert_eq!(after("after1", "points").as_array().unwrap().len(), 3);
    eprintln!(
        "hole gone: before 3 operations in error (3 re-picks), after 1 feature in error (1 re-pick derives all 3)"
    );

    // the listing: the feature, its three workingsteps in order
    let l = marcam::features::listing(&doc, &|_, _| None);
    let f = &l["features"][0];
    assert_eq!(f["count"], 3);
    let steps: Vec<&str> = f["workingsteps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| w["op"].as_str().unwrap())
        .collect();
    assert_eq!(steps, ["after1", "after2", "after3"]);
    assert_eq!(l["other_operations"].as_array().unwrap().len(), 3);
}

#[test]
fn a_project_without_features_saves_as_before() {
    // every fixture project with no features: read and written again, no feature key, and the
    // same text as a second round
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures");
    let mut n = 0;
    for e in walk(&root) {
        let Ok(data) = std::fs::read(&e) else {
            continue;
        };
        let text = if e.extension().is_some_and(|x| x == "marcam") {
            match marcam::project_file::read_bundle(&data) {
                Ok((t, _)) => t,
                Err(_) => continue,
            }
        } else if e.to_string_lossy().ends_with(".marcam.toml") {
            String::from_utf8(data).unwrap()
        } else {
            continue;
        };
        let Ok((p, _)) = Project::from_json_any(&text) else {
            continue;
        };
        if !p.features.is_empty() {
            continue;
        }
        let once = marcam::project_file::to_toml(&serde_json::to_value(&p).unwrap()).unwrap();
        assert!(!once.contains("feature ="), "{}", e.display());
        assert!(!once.contains("[[features]]"), "{}", e.display());
        let (q, _) = Project::from_json_any(&once).unwrap();
        assert_eq!(
            marcam::project_file::to_toml(&serde_json::to_value(&q).unwrap()).unwrap(),
            once
        );
        n += 1;
    }
    assert!(n >= 5, "{n} projects");
}

fn walk(d: &std::path::Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            out.extend(walk(&p));
        } else {
            out.push(p);
        }
    }
    out
}
