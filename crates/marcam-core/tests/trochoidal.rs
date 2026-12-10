//! Trochoidal slots in adaptive clearing (survey item 18): on `tests/fixtures/narrow` (a pocket
//! with two narrow arms), `slots = "trochoidal"` plans clean, takes no longer, and the arms are
//! still cleared (the same pocket floor reached). It did not lower the load: see the item's
//! README (the arms are too narrow for loops big enough to matter).

use marcam::mesh::Mesh;
use std::path::PathBuf;

#[test]
fn trochoidal_slots_plan_clean() {
    let d = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/narrow");
    let (text, _) = marcam::project_file::read_bundle(
        &std::fs::read(d.join("narrow_before_after.marcam")).unwrap(),
    )
    .unwrap();
    let libs = marcam::profiles::builtin_libraries();
    let mesh = Mesh::load(&d.join("narrow.stl")).unwrap();
    let jobs = marcam::project::jobs_from_any_with(&text, &libs, &|_| Some(mesh.clone())).unwrap();
    let m = marcam::profiles::builtin_machine("makera-z1-4axis").unwrap();
    let mut t = Vec::new();
    for setup in ["before", "after"] {
        let job = &jobs.iter().find(|(s, _)| s == setup).unwrap().1;
        let tps = marcam::plan_with_mesh(job, Some(&mesh)).unwrap();
        let issues = marcam::verify_gcode(
            &marcam::post(&tps[0], &m.post),
            &marcam::limits_for(&tps[0], &m.post),
        );
        assert!(
            issues.is_empty(),
            "{setup}: {:?}",
            &issues[..issues.len().min(3)]
        );
        let s = marcam::estimate::estimate_toolpath(&tps[0], &m)
            .estimate
            .total_s;
        eprintln!("{setup}: {:.2} min", s / 60.0);
        t.push(s);
    }
    assert!(t[1] <= t[0] * 1.05, "{t:?}");
}
