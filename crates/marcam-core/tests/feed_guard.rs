//! The micro-tool feed guard (survey item 39): a 0.8 mm two-flute cutter at 12000 rpm pocketing
//! at 30 mm/min (the microfeed fixture). No edge radius: the feeds as set (as before). An edge
//! radius of 0.004: every sideways cut fed at 43.2 mm/min at least (1.5 x 0.3 x 0.004 mm a tooth,
//! two teeth, 12000 rpm), plunges as set, a comment says so. With 0.002 runout: one flute, 21.6.

use marcam::toolpath::Move;
use marcam::{limits_for, plan, post, verify_gcode};
use std::path::PathBuf;

fn jobs() -> Vec<(String, marcam::Job)> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/microfeed");
    let file = dir.join("microfeed_before_after.marcam");
    let (text, _) = marcam::project_file::read_bundle(&std::fs::read(file).unwrap()).unwrap();
    let libs = marcam::profiles::builtin_libraries();
    marcam::project::jobs_from_any_with(&text, &libs, &|_| None).unwrap()
}

/// The slowest sideways cut and the slowest Z-only cut, and the comments.
fn feeds(job: &marcam::Job) -> (f64, f64, Vec<String>) {
    let tps = plan(job).unwrap();
    let m = marcam::profiles::builtin_machine("makera-z1-4axis").unwrap();
    let issues = verify_gcode(&post(&tps[0], &m.post), &limits_for(&tps[0], &m.post));
    assert!(issues.is_empty(), "{:?}", &issues[..issues.len().min(3)]);
    let (mut side, mut down) = (f64::INFINITY, f64::INFINITY);
    let (mut px, mut py) = (f64::NAN, f64::NAN);
    let mut notes = Vec::new();
    for mv in &tps[0].moves {
        match mv {
            Move::Rapid3 { x, y, .. } => {
                px = x.unwrap_or(px);
                py = y.unwrap_or(py);
            }
            Move::Line3 { x, y, feed, .. } => {
                if (x - px).abs() > 1e-9 || (y - py).abs() > 1e-9 {
                    side = side.min(*feed);
                } else {
                    down = down.min(*feed);
                }
                (px, py) = (*x, *y);
            }
            Move::Comment { text } if text.starts_with("feed guard") => notes.push(text.clone()),
            _ => {}
        }
    }
    (side, down, notes)
}

#[test]
fn an_edge_radius_feeds_the_cuts_fast_enough_for_a_clean_chip() {
    let jobs = jobs();
    let by = |id: &str| &jobs.iter().find(|(s, _)| s == id).unwrap().1;
    let (s0, d0, n0) = feeds(by("before"));
    let (s1, d1, n1) = feeds(by("after"));
    let (s2, _, n2) = feeds(by("runout"));
    eprintln!("before {s0} / {d0}; after {s1} / {d1} {n1:?}; runout {s2} {n2:?}");
    assert_eq!(s0, 30.0);
    assert!(n0.is_empty());
    assert!((s1 - 43.2).abs() < 1e-6, "{s1}");
    assert_eq!(d1, d0, "plunges as set");
    assert_eq!(n1.len(), 1);
    // runout: one flute, 21.6 mm/min, under the 30 set: nothing raised
    assert_eq!(s2, 30.0);
    assert!(n2.is_empty());
}
