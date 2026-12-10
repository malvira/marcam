//! The rotary pocket's seam (survey item 17): on `tests/fixtures/rotary_seam` (four pockets
//! round a bar, the A range's start in the middle of one), `seam = "part"` puts the full turn's
//! join on a rib: that pocket is cleared in one piece, not two halves with an entry each. The
//! clearing stops short of the rib's walls each side of the seam; a pass along each (one entry
//! each) takes what it left there.

use marcam::mesh::Mesh;
use marcam::Move;
use std::path::PathBuf;

#[test]
fn the_seam_on_the_part_clears_each_pocket_whole() {
    let d = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/rotary_seam");
    let (text, _) = marcam::project_file::read_bundle(
        &std::fs::read(d.join("seam_before_after.marcam")).unwrap(),
    )
    .unwrap();
    let libs = marcam::profiles::builtin_libraries();
    let mesh = Mesh::load(&d.join("seam.stl")).unwrap();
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
        // ways in: each rapid down to just above the stock before a cut
        let entries = tp
            .moves
            .windows(2)
            .filter(|w| {
                matches!(w[0], Move::Rapid { .. })
                    && matches!(w[1], Move::Plunge { .. } | Move::Cut { .. })
            })
            .count();
        let walls = tp
            .moves
            .iter()
            .filter(|m| matches!(m, Move::Comment { text } if text.contains("beside the seam")))
            .count();
        eprintln!(
            "{setup}: {:.1} min, {entries} entries ({walls} the passes beside the seam)",
            secs / 60.0
        );
        out.push((secs, entries - walls));
    }
    assert!(out[1].0 < out[0].0, "{out:?}");
    assert!(out[1].1 <= out[0].1, "{out:?}");
}
