//! The picked-faces check's gouge on a rough3d resting on a picked face (2026-12-18): the tool
//! at leave 0 on the picked floor reaches unpicked samples just past its rim (about 0.0503 mm,
//! outside the edge band) by the unpicked face's leave, which the check wrongly reported as a
//! 0.198 mm gouge on op_block's op 4. Samples within the tool's touch of the picks are no gouge.

use std::path::PathBuf;

#[test]
fn a_rough3d_resting_on_a_picked_face_does_not_gouge_past_its_rim() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/op_tests");
    let bytes = std::fs::read(dir.join("op_block.marcam")).unwrap();
    let (text, _) = marcam::project_file::read_bundle(&bytes).unwrap();
    let libs = marcam::profiles::builtin_libraries();
    let job = marcam::project::jobs_from_any_with(&text, &libs, &|src| src.load(&dir).ok())
        .unwrap()
        .remove(0)
        .1;
    let mesh = marcam::load_mesh(&job, &dir)
        .unwrap()
        .expect("the block's mesh");
    let tps = marcam::plan_with_mesh(&job, Some(&mesh)).unwrap();
    let rows = marcam::pick_check::pick_check(&job, &tps, &mesh, 0.2);
    let row = rows
        .iter()
        .find(|r| r.op == 4)
        .expect("op 4 has picked faces, so it is checked");
    assert_eq!(row.kind, "rough3d");
    assert!(row.poses > 0, "op 4 has feed moves");
    assert!(
        row.off == 0 && row.gouge == 0.0,
        "op 4: {} off the picks, gouge {} mm",
        row.off,
        row.gouge
    );
}
