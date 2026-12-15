//! Thin walls cut on both sides a level at a time (survey item 44): on `tests/fixtures/thin_walls`
//! (a square tube 40 x 40, bore 36 x 36, walls 2 mm, 12 deep in a block), one contour of two
//! regions (round the outside, inside the bore), 1.5 mm a level. By region (as before) the
//! outside goes to its full depth first: the wall stands 12 mm cut on one side only. By level
//! (`order = "level"`) both sides are cut at each level: never more than a level, 1.5 mm. The
//! same cuts in another order, both clean, the time within a few percent.

use marcam::mesh::Mesh;
use marcam::Move;
use std::path::PathBuf;

/// The tallest the wall stands cut on one side and not the other (mm): the depths each side has
/// reached, compared after every move.
fn one_sided(tp: &marcam::Toolpath) -> f64 {
    let (mut out, mut inn, mut worst) = (0.0f64, 0.0f64, 0.0f64);
    for m in &tp.moves {
        if let Move::Line3 { x, y, z, .. } = *m {
            // (the outside's path runs 1.6 mm out from the tube, the bore's 1.6 mm in)
            let d = (x - 25.0).abs().max((y - 25.0).abs());
            if d > 20.5 {
                out = out.min(z);
            } else if d < 17.5 {
                inn = inn.min(z);
            }
            worst = worst.max((out - inn).abs());
        }
    }
    worst
}

#[test]
fn both_sides_a_level_at_a_time() {
    let d = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/thin_walls");
    let (text, _) = marcam::project_file::read_bundle(
        &std::fs::read(d.join("thin_walls_before_after.marcam")).unwrap(),
    )
    .unwrap();
    let libs = marcam::profiles::builtin_libraries();
    let mesh = Mesh::load(&d.join("tube.stl")).unwrap();
    let jobs = marcam::project::jobs_from_any_with(&text, &libs, &|_| Some(mesh.clone())).unwrap();
    let m = marcam::profiles::builtin_machine("makera-z1-4axis").unwrap();
    let mut out = Vec::new();
    for setup in ["before", "after"] {
        let job = &jobs.iter().find(|(s, _)| s == setup).unwrap().1;
        let tp = marcam::plan_with_mesh(job, Some(&mesh)).unwrap().remove(0);
        let issues = marcam::verify_gcode(
            &marcam::post(&tp, &m.post),
            &marcam::limits_for(&tp, &m.post),
        );
        assert!(
            issues.is_empty(),
            "{setup}: {:?}",
            &issues[..issues.len().min(3)]
        );
        let secs = marcam::estimate::estimate_toolpath(&tp, &m)
            .estimate
            .total_s;
        let cut: f64 = tp
            .moves
            .windows(2)
            .filter_map(|w| match (&w[0], &w[1]) {
                (
                    Move::Line3 {
                        x: a, y: b, z: c, ..
                    },
                    Move::Line3 { x, y, z, .. },
                ) => Some(((x - a).powi(2) + (y - b).powi(2) + (z - c).powi(2)).sqrt()),
                _ => None,
            })
            .sum();
        let w = one_sided(&tp);
        eprintln!(
            "{setup}: {:.0} s, cut {cut:.0} mm, the wall cut on one side only {w:.2} mm",
            secs
        );
        out.push((secs, cut, w));
    }
    let (b, a) = (out[0], out[1]);
    assert!(b.2 > 11.9 && a.2 < 1.5 + 1e-6, "{out:?}");
    assert!((a.1 - b.1).abs() < 1.0, "{out:?}");
    assert!(a.0 < 1.05 * b.0, "{out:?}");
}
