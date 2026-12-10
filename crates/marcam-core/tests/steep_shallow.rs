//! Steep/shallow split (survey item 21) on the steep fixture (a dome whose sides steepen to 53
//! degrees, roughed the same in both, a 3.175 ball, 0.01 scallop): as before the parallel finish
//! runs everywhere, its passes far apart on the steep sides; split, it stops at 33 degrees and a
//! waterline takes the sides from 27. The split leaves far less on the steep sides.

use marcam::dropcutter::Cutter;
use marcam::sim3::{part_top, simulate3, Heightmap3};
use marcam::{plan_with_mesh, Toolpath};
use std::path::PathBuf;

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/steep")
}

/// Time (s), the most left on the dome (cells inside 15 mm of its middle, 0.05 mm), the deepest
/// gouge (both on the finishing tool's simulation after the roughing's).
fn run(setup: &str) -> (f64, f64, f64) {
    let (text, _) = marcam::project_file::read_bundle(
        &std::fs::read(dir().join("steep_before_after.marcam")).unwrap(),
    )
    .unwrap();
    let libs = marcam::profiles::builtin_libraries();
    let mesh = marcam::mesh::Mesh::load(&dir().join("steep.stl")).unwrap();
    let jobs = marcam::project::jobs_from_any_with(&text, &libs, &|_| Some(mesh.clone())).unwrap();
    let job = &jobs.iter().find(|(s, _)| s == setup).unwrap().1;
    let tp: Toolpath = plan_with_mesh(job, Some(&mesh)).unwrap().remove(0);
    let m = marcam::profiles::builtin_machine("makera-z1-4axis").unwrap();
    let t = marcam::estimate::estimate_toolpath(&tp, &m)
        .estimate
        .total_s;
    let mut hm = Heightmap3::new(job.stock_box.as_ref().unwrap(), 0.05);
    let c = |t: u32| {
        Some(if t == 1 {
            Cutter::Ball { radius: 1.5875 }
        } else {
            Cutter::Flat { radius: 1.5875 }
        })
    };
    simulate3(&mut hm, &tp, &c, 0.02);
    let part = part_top(&hm, &mesh);
    let (mut most, mut gouge) = (0.0f64, 0.0f64);
    for j in 0..hm.ny {
        for i in 0..hm.nx {
            let (x, y) = hm.centre(i, j);
            if (x - 25.0).hypot(y - 25.0) < 15.0 {
                if let Some(p) = part[j * hm.nx + i] {
                    let e = hm.z[j * hm.nx + i] - p;
                    most = most.max(e);
                    gouge = gouge.max(-e);
                }
            }
        }
    }
    (t, most, gouge)
}

#[test]
fn the_split_finishes_the_steep_sides_evenly() {
    let (t0, w0, g0) = run("before");
    let (t1, w1, g1) = run("after");
    eprintln!("as before: {t0:.0} s, most left {w0:.4}, gouge {g0:.4}; split: {t1:.0} s, most left {w1:.4}, gouge {g1:.4}");
    assert!(w1 < 0.6 * w0, "{w0} {w1}");
    // (the simulation's cells: a few microns either way)
    assert!(g1 < 0.01, "{g1}");
}

/// An equal-quality before: the parallel finish everywhere at a 0.0045 scallop leaves the steep
/// sides no more than the split does (its time printed against the split's: on this dome the
/// tighter rows are the quicker way to the same finish).
#[test]
fn rows_tightened_reach_the_same_finish() {
    let (t1, w1, _) = run("after");
    let (t2, w2, g2) = run("tight");
    eprintln!("tight rows: {t2:.0} s, most left {w2:.4}, gouge {g2:.4}; split: {t1:.0} s, most left {w1:.4}");
    assert!(w2 <= w1 + 0.001, "{w1} {w2}");
    assert!(g2 < 0.01, "{g2}");
}
