//! Short links (survey item 16) on the links fixture (a plate with a grid of 12 pins, roughed
//! zigzag with a 4 mm flat): as before every link goes up to the safe height; with
//! `short_links` the links to a piece under three diameters away rise only 1 mm over the stock
//! left, no rapid cuts anything, the stock comes out the same, and the program is quicker.

use marcam::dropcutter::Cutter;
use marcam::sim3::{simulate3, Heightmap3};
use marcam::{plan_with_mesh, Move, Toolpath};
use std::path::PathBuf;

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/links")
}

fn plan(setup: &str) -> (marcam::Job, Toolpath) {
    let (text, _) = marcam::project_file::read_bundle(
        &std::fs::read(dir().join("links_before_after.marcam")).unwrap(),
    )
    .unwrap();
    let libs = marcam::profiles::builtin_libraries();
    let mesh = marcam::mesh::Mesh::load(&dir().join("links.stl")).unwrap();
    let jobs = marcam::project::jobs_from_any_with(&text, &libs, &|_| Some(mesh.clone())).unwrap();
    let job = jobs.iter().find(|(s, _)| s == setup).unwrap().1.clone();
    let tp = plan_with_mesh(&job, Some(&mesh)).unwrap().remove(0);
    (job, tp)
}

fn rapids_up_to(tp: &Toolpath, z: f64) -> usize {
    tp.moves
        .iter()
        .filter(|m| matches!(m, Move::Rapid3 { z: Some(q), .. } if *q >= z - 1e-6))
        .count()
}

#[test]
fn short_links_stay_low() {
    let m = marcam::profiles::builtin_machine("makera-z1-4axis").unwrap();
    let (job0, tp0) = plan("before");
    let (job1, tp1) = plan("after");
    let t0 = marcam::estimate::estimate_toolpath(&tp0, &m)
        .estimate
        .total_s;
    let t1 = marcam::estimate::estimate_toolpath(&tp1, &m)
        .estimate
        .total_s;
    let safe = job0.stock_box.unwrap().max[2] + 5.0;
    let (u0, u1) = (rapids_up_to(&tp0, safe), rapids_up_to(&tp1, safe));
    eprintln!(
        "as before: {t0:.0} s, {u0} rapids up high; short links: {t1:.0} s, {u1} rapids up high"
    );
    assert!(u1 < u0, "{u0} {u1}");
    assert!(t1 < t0, "{t0} {t1}");
    let cut = |job: &marcam::Job, tp: &Toolpath| {
        let mut hm = Heightmap3::new(job.stock_box.as_ref().unwrap(), 0.1);
        let c = |_: u32| Some(Cutter::Flat { radius: 2.0 });
        let hits = simulate3(&mut hm, tp, &c, 0.05).rapid_hits;
        assert!(hits.is_empty(), "{hits:?}");
        hm.z
    };
    let (z0, z1) = (cut(&job0, &tp0), cut(&job1, &tp1));
    assert!(z0.iter().zip(&z1).all(|(a, b)| (a - b).abs() < 1e-9));
}
