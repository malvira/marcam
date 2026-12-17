//! Bull-nose scallop (survey item 41) on the bullnose fixture (a plate with a shallow dish): a
//! 6 mm cutter with 1 mm corners, a 0.01 mm scallop asked for, as a square flat (as before:
//! stepover 1.0, the passes placed for square corners) and with corner_radius 1 (dropped as a
//! bull nose, the stepover found by dropping it). Both cut with the real bull nose in the
//! simulation: what each leaves, and the time.

use marcam::dropcutter::Cutter;
use marcam::sim3::{part_top, simulate3, Heightmap3};
use marcam::{limits_for, plan_with_mesh, post, verify_gcode};
use std::path::PathBuf;

const BULL: Cutter = Cutter::Bull {
    radius: 3.0,
    corner: 1.0,
};

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/bullnose")
}

/// A setup of the before/after project, its finish's stepover and scallop replaced if given.
fn job(setup: &str, stepover: Option<f64>) -> (marcam::Job, marcam::mesh::Mesh) {
    let (text, _) = marcam::project_file::read_bundle(
        &std::fs::read(dir().join("bullnose_before_after.marcam")).unwrap(),
    )
    .unwrap();
    let libs = marcam::profiles::builtin_libraries();
    let mesh = marcam::mesh::Mesh::load(&dir().join("bullnose.stl")).unwrap();
    let jobs = marcam::project::jobs_from_any_with(&text, &libs, &|_| Some(mesh.clone())).unwrap();
    let mut job = jobs.into_iter().find(|(s, _)| s == setup).unwrap().1;
    if let Some(so) = stepover {
        for p in &mut job.programs {
            for op in &mut p.operations {
                if let marcam::job::Operation::Raster3d(o) = op {
                    o.stepover = so;
                    o.scallop = 0.0;
                }
            }
        }
    }
    (job, mesh)
}

/// Time (s), what is left over the part at each 0.05 mm cell 3 mm in from the plate's edges
/// (None elsewhere), the deepest gouge.
fn run(setup: &str, stepover: Option<f64>) -> (f64, Vec<Option<f64>>, f64) {
    let (job, mesh) = job(setup, stepover);
    let tps = plan_with_mesh(&job, Some(&mesh)).unwrap();
    let m = marcam::profiles::builtin_machine("makera-z1-4axis").unwrap();
    let issues = verify_gcode(&post(&tps[0], &m.post), &limits_for(&tps[0], &m.post));
    assert!(issues.is_empty(), "{:?}", &issues[..issues.len().min(3)]);
    let t = marcam::estimate::estimate_toolpath(&tps[0], &m)
        .estimate
        .total_s;
    let mut hm = Heightmap3::new(job.stock_box.as_ref().unwrap(), 0.05);
    let cutter = |_: u32| Some(BULL);
    simulate3(&mut hm, &tps[0], &cutter, 0.02);
    let part = part_top(&hm, &mesh);
    let mut gouge = 0.0f64;
    let mut left = vec![None; hm.nx * hm.ny];
    for j in 0..hm.ny {
        for i in 0..hm.nx {
            let (x, y) = hm.centre(i, j);
            if x > 3.0 && x < 47.0 && y > 3.0 && y < 37.0 {
                if let Some(p) = part[j * hm.nx + i] {
                    let e = hm.z[j * hm.nx + i] - p;
                    left[j * hm.nx + i] = Some(e);
                    gouge = gouge.max(-e);
                }
            }
        }
    }
    (t, left, gouge)
}

fn most(left: &[Option<f64>]) -> f64 {
    left.iter().flatten().fold(0.0, |a, &b| a.max(b))
}

#[test]
fn the_bull_nose_is_dropped_as_one_and_its_stepover_found() {
    let (t0, l0, g0) = run("before", None);
    let (t1, l1, g1) = run("after", None);
    // what the bull nose cannot reach at any stepover (its 4 mm flat in the dish's hollow):
    // passes 0.1 apart
    let (tr, lr, _) = run("after", Some(0.1));
    let over = l1
        .iter()
        .zip(&lr)
        .filter_map(|(a, b)| Some(a.as_ref()? - b.as_ref()?))
        .fold(0.0f64, f64::max);
    let (w0, w1, wr) = (most(&l0), most(&l1), most(&lr));
    eprintln!("as a flat: {t0:.0} s, most left {w0:.4}, gouge {g0:.4}; as a bull nose: {t1:.0} s, most left {w1:.4} ({over:.4} over passes 0.1 apart: {tr:.0} s, {wr:.4}), gouge {g1:.4}");
    assert!(g1 < 0.005, "{g1}");
    // (the sampled stepover keeps the cusps near the scallop; cells 0.05 mm)
    assert!(over < 0.02, "{over}");
    assert!(w1 < w0, "{w0} {w1}");
}

#[test]
fn the_bull_noses_profile_and_floor_scallop() {
    assert_eq!(BULL.height(1.5), 0.0);
    assert!((BULL.height(3.0) - 1.0).abs() < 1e-12);
    let w = BULL.scallop_width(0.01).unwrap();
    assert!(
        (w - (4.0 + 2.0 * (0.01f64 * 1.99).sqrt())).abs() < 1e-12,
        "{w}"
    );
}
