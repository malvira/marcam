//! The feed's share on full-width passes and ramps along the contour (survey item 48, from
//! Kiri:Moto) on `tests/fixtures/slotfeed`: a peanut pocket and the plate cut out. "matched" is
//! the code as before with the feed at 600 everywhere (what keeps its slots' load at 600);
//! "after" has the feed at 1000, full-width passes at 0.6 of it and the contour ramping down
//! along itself: the same slot load, quicker, and no straight plunges.

use marcam::mesh::Mesh;
use std::path::PathBuf;

/// (straight plunges below the top, the lowest and highest feeds at a constant height)
fn measure(nc: &str) -> (usize, f64, f64) {
    let (mut z, mut x, mut y, mut f) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
    let (mut plunges, mut lo, mut hi) = (0usize, f64::INFINITY, 0.0f64);
    for l in nc.lines() {
        let s = l.split(['(', ';']).next().unwrap_or("");
        let g1 = s.split_whitespace().any(|w| w == "G1" || w == "G01");
        let (mut nx, mut ny, mut nz) = (x, y, z);
        for w in s.split_whitespace() {
            let v = w[1..].parse::<f64>();
            match (w.as_bytes()[0], v) {
                (b'X', Ok(v)) => nx = v,
                (b'Y', Ok(v)) => ny = v,
                (b'Z', Ok(v)) => nz = v,
                (b'F', Ok(v)) => f = v,
                _ => {}
            }
        }
        if g1 && nz < -0.01 {
            if nx == x && ny == y && nz < z {
                plunges += 1;
            } else if nz == z {
                lo = lo.min(f);
                hi = hi.max(f);
            }
        }
        (x, y, z) = (nx, ny, nz);
    }
    (plunges, lo, hi)
}

#[test]
fn slot_feed_keeps_the_slot_load_quicker_with_the_contour_in_a_spiral() {
    let d = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/slotfeed");
    let (text, _) = marcam::project_file::read_bundle(
        &std::fs::read(d.join("slot_before_after.marcam")).unwrap(),
    )
    .unwrap();
    let libs = marcam::profiles::builtin_libraries();
    let mesh = Mesh::load(&d.join("slotplate.stl")).unwrap();
    let jobs = marcam::project::jobs_from_any_with(&text, &libs, &|_| Some(mesh.clone())).unwrap();
    let m = marcam::profiles::builtin_machine("makera-z1-4axis").unwrap();
    let mut got = Vec::new();
    for setup in ["before", "matched", "after"] {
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
        let (plunges, lo, hi) = measure(&nc);
        eprintln!(
            "{setup}: {:.2} min, {plunges} plunges, feeds {lo}..{hi}",
            s / 60.0
        );
        got.push((s, plunges, lo, hi));
    }
    // before: everything at the feed, a plunge at each contour level
    assert_eq!((got[0].2, got[0].3), (1000.0, 1000.0), "{got:?}");
    assert!(got[0].1 >= 6, "{got:?}");
    // after: the full-width passes at 600, the rest at 1000; no straight plunges
    assert_eq!((got[2].2, got[2].3), (600.0, 1000.0), "{got:?}");
    assert_eq!(got[2].1, 0, "{got:?}");
    // and quicker than everything at 600
    assert!(got[2].0 < got[1].0, "{got:?}");
}
