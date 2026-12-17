//! Skip flats (survey item 29's extension, from Kiri:Moto): a ball's parallel finish after the
//! waterline's flat finish, on `tests/fixtures/flats/skipflats_before_after.marcam` (a rounded
//! hump and flats at three heights). Leaving the flats out, it is quicker, and the block is the
//! same: the flat finish had done them.

use marcam::mesh::Mesh;
use std::path::PathBuf;

#[test]
fn skip_flats_is_quicker_and_leaves_the_same() {
    let d = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/flats");
    let (text, _) = marcam::project_file::read_bundle(
        &std::fs::read(d.join("skipflats_before_after.marcam")).unwrap(),
    )
    .unwrap();
    let libs = marcam::profiles::builtin_libraries();
    let mesh = Mesh::load(&d.join("flats_hump.stl")).unwrap();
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
        let b = marcam::simulate_block_job(job, &tps, Some(&mesh), 0.25, 0.02).unwrap();
        let dv = b.programs[0].deviation.clone();
        eprintln!(
            "{setup}: {:.2} min, left max {:.3} mean {:.4}, gouge {:.4}",
            s / 60.0,
            dv.max_left,
            dv.mean_left,
            dv.max_gouge
        );
        got.push((s, dv));
    }
    assert!(
        got[1].0 < got[0].0 - 60.0,
        "at least a minute quicker: {:?}",
        (got[0].0, got[1].0)
    );
    assert!(
        (got[1].1.mean_left - got[0].1.mean_left).abs() < 1e-3,
        "{got:?}"
    );
    assert!(got[1].1.max_gouge < 0.02, "{got:?}");
}
