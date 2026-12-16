//! Engraving projected onto a curved face (survey item 44): on
//! `tests/fixtures/projected_engrave` (an arch, `arch.scad`: a top of radius 60, Z 0 in the
//! middle falling to about -8 at the ends), "MARCAM 44" 0.3 mm deep with a V-bit. Before, at
//! 0.3 below the flat top: only the letters near the middle reach the part, the rest is cut
//! in the air over it. With `project` every cut is 0.3 below the arch where it is.

use marcam::toolpath::Move;
use std::path::PathBuf;

/// The arch's top at X.
fn arch(x: f64) -> f64 {
    (60.0f64 * 60.0 - (x - 30.0) * (x - 30.0)).sqrt() - 60.0
}

#[test]
fn every_letter_at_its_depth_on_the_arch() {
    let d =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/projected_engrave");
    let (text, _) = marcam::project_file::read_bundle(
        &std::fs::read(d.join("projected_engrave_before_after.marcam")).unwrap(),
    )
    .unwrap();
    let libs = marcam::profiles::builtin_libraries();
    let dir = d.clone();
    let meshes = move |src: &marcam::job::MeshSource| src.load(&dir).ok();
    let jobs = marcam::project::jobs_from_any_with(&text, &libs, &meshes).unwrap();
    let mesh = marcam::Mesh::load(&d.join("arch.stl")).unwrap();
    let m = marcam::profiles::builtin_machine("makera-z1-4axis").unwrap();
    let mut res = Vec::new();
    for setup in ["before", "after"] {
        let job = &jobs.iter().find(|(s, _)| s == setup).unwrap().1;
        let tp = marcam::plan_with_mesh(job, Some(&mesh)).unwrap().remove(0);
        let nc = marcam::post(&tp, &m.post);
        assert!(marcam::verify_gcode(&nc, &marcam::limits_for(&tp, &m.post)).is_empty());
        // the depth below the arch at each point the bit cuts along a letter (the moves at
        // the cutting feed)
        let depths: Vec<f64> = tp
            .moves
            .iter()
            .filter_map(|m| match m {
                Move::Line3 { x, z, feed, .. } if *feed >= 299.0 => Some(arch(*x) - z),
                _ => None,
            })
            .collect();
        let n = depths.len() as f64;
        let at = depths.iter().filter(|d| (**d - 0.3).abs() < 0.05).count() as f64 / n;
        let air = depths.iter().filter(|d| **d < 0.0).count() as f64 / n;
        eprintln!(
            "{setup}: {} points, {:.0} % at 0.3 +- 0.05, {:.0} % in the air",
            depths.len(),
            100.0 * at,
            100.0 * air
        );
        res.push((at, air));
    }
    let (b, a) = (res[0], res[1]);
    assert!(b.0 < 0.3 && b.1 > 0.5, "before: {b:?}");
    assert!(a.0 > 0.99 && a.1 == 0.0, "after: {a:?}");
}
