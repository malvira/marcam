//! Coastline links (survey item 47) on `tests/fixtures/coast`: a horseshoe boss's domed top
//! picked alone, finished in parallel passes. With `links = "coast"` the passes link along the
//! top's edge at depth where that is quicker than lifting: fewer rapids, less time, still clean.

use marcam::mesh::Mesh;
use std::path::PathBuf;

#[test]
fn coastline_links_lift_less_and_take_less_time() {
    let d = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/coast");
    let (text, _) = marcam::project_file::read_bundle(
        &std::fs::read(d.join("coast_before_after.marcam")).unwrap(),
    )
    .unwrap();
    let libs = marcam::profiles::builtin_libraries();
    let mesh = Mesh::load(&d.join("horseshoe.stl")).unwrap();
    let jobs = marcam::project::jobs_from_any_with(&text, &libs, &|_| Some(mesh.clone())).unwrap();
    let m = marcam::profiles::builtin_machine("makera-z1-4axis").unwrap();
    let mut got = Vec::new();
    for setup in ["before", "after"] {
        let job = &jobs.iter().find(|(s, _)| s == setup).unwrap().1;
        let tps = marcam::plan_with_mesh(job, Some(&mesh)).unwrap();
        let nc = marcam::post(&tps[0], &m.post);
        let issues = marcam::verify_gcode(&nc, &marcam::limits_for(&tps[0], &m.post));
        assert!(
            issues.is_empty(),
            "{setup}: {:?}",
            &issues[..issues.len().min(3)]
        );
        let s = marcam::estimate::estimate_toolpath(&tps[0], &m)
            .estimate
            .total_s;
        let rapids = nc.lines().filter(|l| l.starts_with("G0")).count();
        eprintln!("{setup}: {:.2} min, {rapids} rapids", s / 60.0);
        got.push((s, rapids));
    }
    assert!(got[1].0 < got[0].0 * 0.95, "{got:?}");
    assert!(got[1].1 < got[0].1, "{got:?}");
}
