//! Rotary pocket walls (survey item 51): on `tests/fixtures/wall_pass` (a bar with a groove split
//! by four ribs 5 mm wide, cleared with a 3.175 flat over the whole turn), `walls = "pass"` adds
//! a pass along every wall at each level. The clearing alone reaches a wall to within a cell of
//! its grid (0.4 mm), and where its cells fall moves with the level's start; the passes leave
//! the walls even. Measured in 3D (left3d) on the rest of the stock: the points left more than
//! 0.5 mm fall to under a third, the most left too, with no NC check issue.

use marcam::mesh::Mesh;
use std::path::PathBuf;

#[test]
fn a_pass_along_every_wall_leaves_the_walls_even() {
    let d = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/wall_pass");
    let (text, _) = marcam::project_file::read_bundle(
        &std::fs::read(d.join("wall_pass_before_after.marcam")).unwrap(),
    )
    .unwrap();
    let libs = marcam::profiles::builtin_libraries();
    let mesh = Mesh::load(&d.join("ribs.stl")).unwrap();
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
        let l = marcam::left3d::left_in_3d(job, &tps, &mesh, 0.1, 1.5875);
        eprintln!(
            "{setup}: {:.1} min, over 0.5 mm {}, most left {:.3}",
            secs / 60.0,
            l.over[3],
            l.max_left
        );
        out.push((secs, l.over[3], l.max_left));
    }
    let (b, a) = (out[0], out[1]);
    assert!(a.1 * 3 < b.1, "{out:?}");
    assert!(a.2 < b.2, "{out:?}");
}
