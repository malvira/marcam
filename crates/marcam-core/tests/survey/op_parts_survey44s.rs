//! (survey item 44, part 8: machining features, STEP-NC-style) on the op test part `op_block`.
//! Not a toolpath setting: its 17 operations' picks adopted into shared features (12, the
//! facing and both engravings on the top face, the three 3D ops on the dome pocket, the 5 mm hole
//! and its thread), the model replaced by itself (each feature found again once: 14 signatures
//! looked for instead of 19), and the process listing. The programs after the replace are the same
//! as main's replace path without features. (That path re-derives the facing's boundary and the
//! engravings' positions from the picks: its programs differ from the project as saved, op1
//! 4,864 to 3,942 lines, clean either way; main's behaviour, not this item's.)

use crate::op_parts;

use serde_json::Value;

fn mesh_of(src: &marcam::job::MeshSource) -> Result<marcam::Mesh, String> {
    src.load(&op_parts::dir()).map_err(|e| e.to_string())
}

fn signatures(l: &Value, key: &str) -> usize {
    l.as_array()
        .into_iter()
        .flatten()
        .map(|o| o[key].as_array().map_or(0, Vec::len))
        .sum()
}

fn body(nc: &[String]) -> Vec<String> {
    nc.iter()
        .map(|g| g.lines().skip(1).collect::<Vec<_>>().join("\n"))
        .collect()
}

#[test]
fn op_block_features() {
    let p = op_parts::project("op_block");
    let (adopted, made) = marcam::features::adopt(&p).unwrap();
    assert_eq!(made.len(), 12, "{made:?}");
    let own = signatures(&p["setups"][0]["operations"], "picks");
    let feats = signatures(&adopted["features"], "signatures");
    eprintln!(
        "{} features; {own} picks on the operations, {feats} on the features",
        made.len()
    );
    assert_eq!((own, feats), (19, 14));

    // the listing: the shared features' operations in order
    let l = marcam::features::listing(&adopted, &|_, _| None);
    let steps = |name: &str| -> Vec<String> {
        let f = l["features"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["name"].as_str().unwrap().starts_with(name))
            .unwrap();
        f["workingsteps"]
            .as_array()
            .unwrap()
            .iter()
            .map(|w| w["op"].as_str().unwrap().to_string())
            .collect()
    };
    assert_eq!(steps("Flat face at Z-0.50"), ["op1", "op15", "op16"]);
    assert_eq!(steps("Pocket 18.00"), ["op5", "op10", "op11"]);
    assert_eq!(steps("Hole 5.00"), ["op7", "op12"]);

    // the model replaced by itself: every operation found again through its feature
    let replace = |q: &Value| {
        marcam::replace::replace_model(
            q,
            "part",
            "op_block.stl",
            &mesh_of,
            &marcam::replace::inline_tool_diameter,
        )
        .unwrap()
    };
    let (again, rep) = replace(&adopted);
    assert_eq!(rep.len(), 17);
    assert!(rep.iter().all(|r| r.ok && r.feature.is_some()), "{rep:?}");
    let (plain, rep) = replace(&p);
    assert!(rep.iter().all(|r| r.ok), "{rep:?}");

    // the programs: the feature path's the same as the plain replace's, clean
    let ids = ["op1", "op15", "op16", "op5", "op10", "op11", "op7", "op12"];
    let a = op_parts::run(&op_parts::only(&again, "setup1", &ids, &[]));
    let b = op_parts::run(&op_parts::only(&plain, "setup1", &ids, &[]));
    eprintln!(
        "features {} lines, {:.0} s; plain {} lines, {:.0} s",
        a.lines, a.secs, b.lines, b.secs
    );
    op_parts::assert_clean(&a, "with features", 0.01);
    op_parts::assert_clean(&b, "without", 0.01);
    assert_eq!(body(&a.nc), body(&b.nc));
    // (12-12: 11,124 lines, 2,459 s)
    assert!((1967.0..2951.0).contains(&a.secs), "{}", a.secs);
}
