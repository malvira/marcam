//! Rest levels in adaptive 3D roughing (survey item 26): on `tests/fixtures/rest_levels` (a low
//! dome and a 1-in-4 ramp, `terraces.scad`), 3 mm a level. Each level stops where the part rises
//! above it, so the shallow slopes keep terraces up to 3 mm thick. With `rest_step = 0.5` the
//! levels between cut only those terraces: the cells left more than 0.5 mm over the part (the
//! block simulated at 0.1 mm) fall by more than a third, the mean left by half, with no NC check
//! issue and no gouge, for under twice the time (a 0.5 mm step-down everywhere takes
//! nearly seven times as long for the same result).

use marcam::mesh::Mesh;
use std::path::PathBuf;

#[test]
fn rest_levels_cut_the_terraces() {
    let d = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/rest_levels");
    let (text, _) = marcam::project_file::read_bundle(
        &std::fs::read(d.join("rest_levels_before_after.marcam")).unwrap(),
    )
    .unwrap();
    let libs = marcam::profiles::builtin_libraries();
    let mesh = Mesh::load(&d.join("terraces.stl")).unwrap();
    let jobs = marcam::project::jobs_from_any_with(&text, &libs, &|_| Some(mesh.clone())).unwrap();
    let m = marcam::profiles::builtin_machine("makera-z1-4axis").unwrap();
    let mut out = Vec::new();
    for setup in ["before", "after"] {
        let job = &jobs.iter().find(|(s, _)| s == setup).unwrap().1;
        let tps = marcam::plan_with_mesh(job, Some(&mesh)).unwrap();
        let tp = &tps[0];
        let issues =
            marcam::verify_gcode(&marcam::post(tp, &m.post), &marcam::limits_for(tp, &m.post));
        assert!(
            issues.is_empty(),
            "{setup}: {:?}",
            &issues[..issues.len().min(3)]
        );
        let secs = marcam::estimate::estimate_toolpath(tp, &m).estimate.total_s;
        let res = marcam::simulate_block_job(job, &tps, Some(&mesh), 0.1, 0.02).unwrap();
        let over = res
            .part
            .iter()
            .enumerate()
            .filter(|(k, p)| p.is_some_and(|p| res.stock.z[*k] - p > 0.5))
            .count();
        let dev = res.programs.last().unwrap().deviation.clone();
        eprintln!(
            "{setup}: {:.1} min, over 0.5 mm {over}, mean left {:.3}, gouge {:.4}",
            secs / 60.0,
            dev.mean_left,
            dev.max_gouge
        );
        assert!(dev.max_gouge < 0.02, "{setup}: gouge {}", dev.max_gouge);
        out.push((secs, over, dev.mean_left));
    }
    let (b, a) = (out[0], out[1]);
    assert!(3 * a.1 < 2 * b.1, "{out:?}");
    assert!(a.2 < 0.5 * b.2, "{out:?}");
    assert!(a.0 < 2.0 * b.0, "{out:?}");
}
