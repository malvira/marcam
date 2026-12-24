//! Material left by point vectors (survey item 22) on `tests/fixtures/pvec`: the ridge's adaptive
//! finish, where the cell-based check reads a 0.57 mm gouge at an edge that is not there, and the
//! blades' rotary roughing. The vectors find nothing below the part on either, and stock left
//! over the ridge's inside corners (a ball's radius it cannot reach).

use marcam::mesh::Mesh;
use marcam::pvec::{left_by_vectors, PvParams};
use std::path::PathBuf;

#[test]
fn point_vectors_find_no_gouge_where_there_is_none() {
    let d = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/pvec");
    let (text, _) = marcam::project_file::read_bundle(
        &std::fs::read(d.join("vectors_before_after.marcam")).unwrap(),
    )
    .unwrap();
    let libs = marcam::profiles::builtin_libraries();
    let load = |f: &str| Mesh::load(&d.join(f)).unwrap();
    let jobs = marcam::project::jobs_from_any_with(&text, &libs, &|s| Some(load(&s.file))).unwrap();
    for (setup, deep) in [("ridgeaf_before", true), ("blades_before", false)] {
        let Some((_, job)) = jobs.iter().find(|(s, _)| s == setup) else {
            panic!(
                "no setup {setup}: {:?}",
                jobs.iter().map(|j| &j.0).collect::<Vec<_>>()
            );
        };
        let mesh = marcam::load_mesh(job, &d).unwrap();
        let tps = marcam::plan_with_mesh(job, mesh.as_ref()).unwrap();
        let l = left_by_vectors(
            job,
            &tps,
            mesh.as_ref().unwrap(),
            PvParams {
                spacing: 0.4,
                ..Default::default()
            },
        );
        eprintln!("{setup}: {l:?}");
        assert!(l.max_gouge < 0.02, "{setup}: {} deep", l.max_gouge);
        if deep {
            assert!(l.over[3] > 0, "{setup}: the inside corners' stock");
        }
    }
}
