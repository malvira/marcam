//! Trochoidal slots in adaptive clearing (survey item 18): on `tests/fixtures/narrow` (two
//! plates: a pocket with arms 1.3 and 1.6 x the tool wide, and one with arms 1.9, 2.2 and 2.5 x),
//! `slots = "trochoidal"` plans clean and no more than half as long again. The load it saves and
//! costs is in the item's README.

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
    let narrow = Mesh::load(&d.join("narrow.stl")).unwrap();
    let wide = Mesh::load(&d.join("wide.stl")).unwrap();
    let jobs = marcam::project::jobs_from_any_with(&text, &libs, &|s| {
        Some(if s.file.contains("wide") {
            wide.clone()
        } else {
            narrow.clone()
        })
    })
    .unwrap();
    let m = marcam::profiles::builtin_machine("makera-z1-4axis").unwrap();
    let mut t = Vec::new();
    for setup in ["before", "after", "wide_before", "wide_after"] {
        let job = &jobs.iter().find(|(s, _)| s == setup).unwrap().1;
        let mesh = if setup.starts_with("wide") {
            &wide
        } else {
            &narrow
        };
        let tps = marcam::plan_with_mesh(job, Some(mesh)).unwrap();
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
    assert!(t[1] <= t[0] * 1.5 && t[3] <= t[2] * 1.5, "{t:?}");
}
