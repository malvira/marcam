//! A new knurl's range on a turned part with a shoulder in front of its body (op test parts,
//! 2026-12-10): it ran on to the part's front at X0, over the shoulder, the relief groove and
//! the thread; it ends at the shoulder, as a pick of the band gives. (Over a chamfer in front of
//! the body, as on the knob, it still runs on: `wizards`' knob test.)

use std::path::PathBuf;

#[test]
fn a_new_knurl_stops_at_the_shoulder_in_front_of_its_body() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/op_tests");
    let bytes = std::fs::read(dir.join("op_turned.marcam")).unwrap();
    let (text, _) = marcam::project_file::read_bundle(&bytes).unwrap();
    let (p, _) = marcam::project::Project::from_json_any(&text).unwrap();
    let setup = p.setups.iter().find(|s| s.id == "setup1").unwrap();
    let libs = marcam::profiles::builtin_libraries();
    let meshes = |id: &str| p.model_source_in(setup, id)?.load(&dir).ok();
    let d = p
        .op_defaults(
            "helical_knurl",
            "setup1",
            Some(4),
            &[],
            &libs,
            None,
            &meshes,
        )
        .unwrap();
    // the Ø13 body, X -24..-12
    assert_eq!(d["body_back"], serde_json::json!([-24.0, 6.5]), "{d}");
    assert_eq!(d["body_front"], serde_json::json!([-12.0, 6.5]), "{d}");
}
