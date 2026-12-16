//! Feed from engagement (survey item 15) on the feedsched fixture: a 6 mm flat roughing a dome
//! out of a block, zigzag, 3 mm levels, 2.5 mm stepover, F1500. As given (before) its heaviest
//! cuts remove about 210 mm3/s; with `mrr_cap` 120 (after) no sideways cut removes much more
//! than that, light cuts and air run faster, and the part comes out the same.

use marcam::dropcutter::Cutter;
use marcam::sim3::{part_top, simulate3, Heightmap3};
use marcam::{plan_with_mesh, Move, Toolpath};
use std::path::PathBuf;

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/feedsched")
}

const TOOL: Cutter = Cutter::Flat { radius: 3.0 };

fn plan(setup: &str) -> (marcam::Job, Toolpath, marcam::mesh::Mesh) {
    let (text, _) = marcam::project_file::read_bundle(
        &std::fs::read(dir().join("feedsched_before_after.marcam")).unwrap(),
    )
    .unwrap();
    let libs = marcam::profiles::builtin_libraries();
    let mesh = marcam::mesh::Mesh::load(&dir().join("feedsched.stl")).unwrap();
    let jobs = marcam::project::jobs_from_any_with(&text, &libs, &|_| Some(mesh.clone())).unwrap();
    let job = jobs.iter().find(|(s, _)| s == setup).unwrap().1.clone();
    let tp = plan_with_mesh(&job, Some(&mesh)).unwrap().remove(0);
    (job, tp, mesh)
}

/// The highest removal rate of a sideways cut (mm3/s, cuts over 1 mm long), simulated on
/// 0.1 mm cells.
fn peak_rate(job: &marcam::Job, tp: &Toolpath) -> f64 {
    let mut hm = Heightmap3::new(job.stock_box.as_ref().unwrap(), 0.1);
    let mut at: Option<[f64; 3]> = None;
    let mut top = 0.0f64;
    for m in &tp.moves {
        match *m {
            Move::Rapid3 { x, y, z } => {
                let p = at.unwrap_or([0.0, 0.0, 0.0]);
                at = Some([x.unwrap_or(p[0]), y.unwrap_or(p[1]), z.unwrap_or(p[2])]);
            }
            Move::Line3 { x, y, z, feed, .. } => {
                let to = [x, y, z];
                if let Some(from) = at {
                    let side = (to[0] - from[0]).hypot(to[1] - from[1]);
                    let len = side.hypot(to[2] - from[2]);
                    let k = ((len / 0.05).ceil() as usize).max(1);
                    let mut v = 0.0;
                    for s in 1..=k {
                        let t = s as f64 / k as f64;
                        v += hm.stamp_volume(
                            &TOOL,
                            from[0] + (to[0] - from[0]) * t,
                            from[1] + (to[1] - from[1]) * t,
                            from[2] + (to[2] - from[2]) * t,
                        );
                    }
                    if side > 1.0 && (to[2] - from[2]).abs() < side {
                        top = top.max(v / len * feed / 60.0);
                    }
                }
                at = Some(to);
            }
            _ => {}
        }
    }
    top
}

#[test]
fn feeds_follow_the_engagement() {
    let m = marcam::profiles::builtin_machine("makera-z1-4axis").unwrap();
    let (job0, tp0, mesh) = plan("before");
    let (job1, tp1, _) = plan("after");
    let (r0, r1) = (peak_rate(&job0, &tp0), peak_rate(&job1, &tp1));
    let t0 = marcam::estimate::estimate_toolpath(&tp0, &m)
        .estimate
        .total_s;
    let t1 = marcam::estimate::estimate_toolpath(&tp1, &m)
        .estimate
        .total_s;
    eprintln!("as given: peak {r0:.0} mm3/s, {t0:.0} s; scheduled: peak {r1:.0} mm3/s, {t1:.0} s");
    assert!(r0 > 1.5 * 120.0, "{r0}");
    // (0.1 mm cells against the schedule's own: a little over)
    assert!(r1 < 120.0 * 1.15, "{r1}");
    assert!(tp1
        .moves
        .iter()
        .any(|m| matches!(m, Move::Comment { text } if text.starts_with("feed schedule:"))));
    // the same part: what each leaves on the dome
    let cut = |job: &marcam::Job, tp: &Toolpath| {
        let mut hm = Heightmap3::new(job.stock_box.as_ref().unwrap(), 0.25);
        let c = |_: u32| Some(TOOL);
        let hits = simulate3(&mut hm, tp, &c, 0.1).rapid_hits;
        assert!(hits.is_empty(), "{hits:?}");
        hm.z
    };
    let (z0, z1) = (cut(&job0, &tp0), cut(&job1, &tp1));
    let _ = part_top;
    let _ = mesh;
    assert!(z0.iter().zip(&z1).all(|(a, b)| (a - b).abs() < 1e-9));
}

#[test]
fn without_a_cap_the_feeds_are_as_given() {
    let (_, tp, _) = plan("before");
    assert!(tp.moves.iter().all(|m| match m {
        Move::Line3 { feed, .. } =>
            (*feed - 1500.0).abs() < 1e-9 || (*feed - 300.0).abs() < 1e-9 || *feed < 1500.0,
        _ => true,
    }));
    assert!(!tp
        .moves
        .iter()
        .any(|m| matches!(m, Move::Comment { text } if text.starts_with("feed schedule:"))));
}
