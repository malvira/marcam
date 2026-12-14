//! Picked faces by contact (survey item 2): `tests/fixtures/picked_contact` (a bar with a pad
//! whose flat top, painted, is rounded over into its sides by tangent fillets), a ball's rotary
//! finish round the bar on the top alone. By height (as before) the ball rolls on over the top's
//! edge down the fillet until its contact turns a facet; by contact it stops where it leaves the
//! top: at about 13.40 degrees either side (the ball's contact at the flat's edge, 3 mm out at
//! radius 11, the ball 1.5875).

use marcam::mesh::Mesh;
use marcam::Move;
use std::path::PathBuf;

#[test]
fn by_contact_the_finish_stops_at_the_picked_faces_edge() {
    let d = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/picked_contact");
    let (text, _) = marcam::project_file::read_bundle(
        &std::fs::read(d.join("contact_before_after.marcam")).unwrap(),
    )
    .unwrap();
    let libs = marcam::profiles::builtin_libraries();
    let mesh = Mesh::load(&d.join("pad.stl")).unwrap();
    let jobs = marcam::project::jobs_from_any_with(&text, &libs, &|_| Some(mesh.clone())).unwrap();
    let m = marcam::profiles::builtin_machine("makera-z1-4axis").unwrap();
    // the edge: tan(a) = 3 / (11 + 1.5875)
    let edge = (3.0f64 / 12.5875).atan().to_degrees();
    let mut reach = Vec::new();
    for setup in ["before", "after"] {
        let job = &jobs.iter().find(|(s, _)| s == setup).unwrap().1;
        let tp = &marcam::plan_with_mesh(job, Some(&mesh)).unwrap()[0];
        let issues =
            marcam::verify_gcode(&marcam::post(tp, &m.post), &marcam::limits_for(tp, &m.post));
        assert!(
            issues.is_empty(),
            "{setup}: {:?}",
            &issues[..issues.len().min(3)]
        );
        // how far round from the top the cuts go
        let most = tp
            .moves
            .iter()
            .filter_map(|m| match m {
                Move::Cut { a, .. } => {
                    Some((a.rem_euclid(360.0) + 180.0).rem_euclid(360.0) - 180.0)
                }
                _ => None,
            })
            .fold(0.0f64, |m, a| m.max(a.abs()));
        eprintln!("{setup}: cuts to {most:.3} degrees (the edge {edge:.3})");
        reach.push(most);
    }
    assert!(
        reach[0] > edge + 0.2,
        "before rolls over the edge: {reach:?}"
    );
    assert!(
        (reach[1] - edge).abs() < 0.05,
        "after stops at it: {reach:?}"
    );
}
