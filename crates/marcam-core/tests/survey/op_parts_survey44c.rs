//! (survey item 44, part 2: a job's tools fitted into a 6-slot changer, the setup's
//! `post.changer_slots`) on the op test part `op_block`, its vise setup on a Carvera: its facing
//! (T3), drilling (T4), 3D finish (T5), inside thread (T6), chamfer (T7) and engraving (T8), and a
//! last facing pass with the project's own 3.175 flat (T1): seven tools. With the tools' own
//! numbers the machine check refuses T7 and T8 (no slot); fitted into 6 slots every change is to a
//! slot, the program stops once for a hand swap, and the toolpaths and the time are the same.

use crate::op_parts;

use marcam::Move;
use serde_json::{json, Value};

const IDS: [&str; 6] = ["op1", "op8", "op10", "op12", "op14", "op15"];

/// The project on the Carvera, `slots` set, with the T1 facing after the rest.
fn on_carvera(slots: Option<u32>) -> Value {
    let mut p = op_parts::project("op_block");
    p["setups"][0]["machine"] = json!("makera-carvera-4axis");
    if let Some(k) = slots {
        p["setups"][0]["post"] = json!({ "changer_slots": k });
    }
    let mut last = op_parts::op(&p, "setup1", "op1");
    last["id"] = json!("survey44c");
    last["tool"] = json!(1);
    last["depth"] = json!(0.2);
    op_parts::only(&p, "setup1", &IDS, &[last])
}

/// The machine check's errors for the setup.
fn errors(q: &Value, tps: &[marcam::Toolpath]) -> Vec<String> {
    let mut q = q.clone();
    q.as_object_mut().unwrap().remove("test_setup");
    let text = serde_json::to_string(&q).unwrap();
    let libs = marcam::profiles::builtin_libraries();
    let d = op_parts::dir();
    let meshes = move |src: &marcam::job::MeshSource| src.load(&d).ok();
    let jobs = marcam::project::jobs_from_any_with(&text, &libs, &meshes).unwrap();
    let job = &jobs.iter().find(|(n, _)| n == "setup1").unwrap().1;
    let m = marcam::profiles::builtin_machine("makera-carvera-4axis").unwrap();
    marcam::profiles::check_limits(job, tps, &m)
        .into_iter()
        .filter(|i| i.severity == "error")
        .map(|i| i.message)
        .collect()
}

#[test]
fn op_block_seven_tools_in_six_slots() {
    let mut out = Vec::new();
    for slots in [None, Some(6)] {
        let q = on_carvera(slots);
        let r = op_parts::run(&q);
        op_parts::assert_clean(&r, &format!("slots {slots:?}"), 0.01);
        let errs = errors(&q, &r.tps);
        let written: Vec<u32> =
            r.nc.iter()
                .flat_map(|g| g.lines())
                .filter_map(|l| l.strip_prefix('T')?.split(' ').next()?.parse().ok())
                .collect();
        // (the Carvera's pause, M600 since v7.5.2: its firmware ignores M0)
        let pause = marcam::profiles::builtin_machine("makera-carvera-4axis")
            .unwrap()
            .post
            .pause
            .unwrap_or_else(|| "M0".into());
        let stops =
            r.nc.iter()
                .flat_map(|g| g.lines())
                .filter(|l| l.trim() == pause)
                .count();
        let seq: Vec<u32> = r
            .tps
            .iter()
            .flat_map(|t| &t.moves)
            .filter_map(|m| match m {
                Move::ToolChange { tool, .. } => Some(*tool),
                _ => None,
            })
            .collect();
        eprintln!(
            "slots {slots:?}: changes {seq:?}, written {written:?}, {stops} stop(s), errors {errs:?}, {} lines, {:.0} s",
            r.lines, r.secs
        );
        out.push((errs, written, stops, seq, r.secs));
    }
    // (12-12: T3 T4 T5 T6 T7 T8 T1 written as 3 4 5 6 1 2 1, T7 and T8 loaded in the free slots
    // 1 and 2, one swap (slot 1: T7 out, T1 in); 1,320 s either way)
    let (b, a) = (&out[0], &out[1]);
    assert!(b.0.iter().any(|e| e.contains("T7")) && b.0.iter().any(|e| e.contains("T8")));
    assert!(b.1.iter().any(|&t| t > 6));
    assert_eq!(b.2, 0);
    assert!(a.0.is_empty(), "{:?}", a.0);
    assert!(a.1.iter().all(|&t| (1..=6).contains(&t)), "{:?}", a.1);
    assert_eq!(a.2, 1);
    assert_eq!(a.3, b.3);
    assert!((a.4 - b.4).abs() < 1.0, "{} {}", a.4, b.4);
    assert!((1056.0..1584.0).contains(&a.4), "{}", a.4);
}
