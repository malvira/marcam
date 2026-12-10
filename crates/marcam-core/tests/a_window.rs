//! An A window for the rotary operations that otherwise cut all the way round (Mar, 2026-12-09:
//! "add A limits to rotary operations that don't have them"): the knob's turning, knurl and
//! flank chamfer given A 30 to 150 cut only there, turn A only out at the safe radius, and come
//! in by no rapid through the bar; a full turn plans as before.

use marcam::{plan_with_mesh, Job, Move};
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn load(path: &str) -> Job {
    let text = std::fs::read_to_string(root().join(path)).unwrap();
    let dir = root().join(path).parent().unwrap().to_path_buf();
    let libs = marcam::profiles::builtin_libraries();
    let mut jobs =
        marcam::project::jobs_from_any_with(&text, &libs, &|src| src.load(&dir).ok()).unwrap();
    jobs.remove(0).1
}

/// The job with every operation's A range set to `a`.
fn windowed(job: &Job, a: [f64; 2]) -> Job {
    let mut job = job.clone();
    for p in &mut job.programs {
        for op in &mut p.operations {
            let mut v = serde_json::to_value(&*op).unwrap();
            v["a_range"] = serde_json::json!(a);
            *op = serde_json::from_value(v).unwrap();
        }
    }
    job
}

fn inside(a: f64, a0: f64, a1: f64) -> bool {
    (a - a0).rem_euclid(360.0) <= a1 - a0 + 1e-6
}

#[test]
fn the_knob_cut_only_within_its_a_window() {
    let job = load("examples/knob/knob.job.json");
    let full = plan_with_mesh(&job, None).unwrap();
    // a full turn, set: the same moves as none
    let same = plan_with_mesh(&windowed(&job, [0.0, 360.0]), None).unwrap();
    for (p, q) in full.iter().zip(&same) {
        assert_eq!(p.moves, q.moves, "{}", p.name);
    }
    let win = windowed(&job, [30.0, 150.0]);
    let tps = plan_with_mesh(&win, None).unwrap();
    for tp in &tps {
        let safe = tp.safe_r;
        let mut r = safe;
        let mut a = 0.0;
        let mut cuts = 0;
        for m in &tp.moves {
            match *m {
                Move::Cut { a: na, r: nr, .. } => {
                    assert!(inside(na, 30.0, 150.0), "{}: a cut at A {na}", tp.name);
                    // (from where it was: the whole move within the window)
                    assert!(
                        (na - a).abs() < 120.0 + 1e-6,
                        "{}: a cut across {a}..{na}",
                        tp.name
                    );
                    a = na;
                    r = nr;
                    cuts += 1;
                }
                Move::Rapid { r: nr, a: na, .. } => {
                    if let Some(v) = nr {
                        r = v;
                    }
                    if let Some(v) = na {
                        assert!(
                            r >= safe - 1e-9 || (v - a).abs() < 1e-9,
                            "{}: A turned {a} -> {v} at radius {r} (safe {safe})",
                            tp.name
                        );
                        a = v;
                    }
                }
                Move::Plunge { r: nr, .. } => r = nr,
                _ => {}
            }
        }
        assert!(cuts > 10, "{}: {cuts} cuts", tp.name);
        // fewer moves than all the way round
        let n = |t: &marcam::Toolpath| {
            t.moves
                .iter()
                .filter(|m| matches!(m, Move::Cut { .. }))
                .count()
        };
        let all = full.iter().find(|t| t.name == tp.name).unwrap();
        assert!(
            n(tp) < n(all),
            "{}: {} cuts, all round {}",
            tp.name,
            n(tp),
            n(all)
        );
    }
    // simulated: no rapid through the bar
    let sim = marcam::simulate_job(&win, &tps, None, 0.25, 180, 0.05).unwrap();
    let hits: usize = sim.programs.iter().map(|p| p.1.rapid_hits.len()).sum();
    assert_eq!(hits, 0, "rapids through the bar");
    // the programs verify clean
    let m = marcam::Machine::makera_z1();
    for tp in &tps {
        let g = marcam::post(tp, &m);
        let issues = marcam::verify::verify(&g, &marcam::limits_for(tp, &m));
        assert!(
            issues.is_empty(),
            "{}: {:?}",
            tp.name,
            issues.iter().map(|i| i.to_string()).collect::<Vec<_>>()
        );
    }
}
