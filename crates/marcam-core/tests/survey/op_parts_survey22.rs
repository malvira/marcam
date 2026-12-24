//! (survey item 22: material left by point vectors) on the op test parts: op_block's facing,
//! pocket and adaptive finish (vise) and op_turned's rotary roughing and finishing. The vectors
//! agree with the gouge check (nothing below the part past 0.02 mm; on 12-12 0.0004 and 0.0012 mm
//! against the check's 0.0000 and 0.0013) and find the stock the ops leave (op_turned's 0.90 mm
//! under its finish's reach; op_block 0.49 mm until main's v6.2 facing crossed the flat's holes:
//! since then 1.96 mm, the depth of the pockets and bores the face passes over and these three
//! ops leave for their own ops, op2, op4, op6, op7; 12-13).

use crate::op_parts;

use marcam::pvec::{left_by_vectors, PvParams};

#[test]
fn op_parts_left_by_point_vectors() {
    for (part, setup, ids, most) in [
        ("op_block", "setup1", vec!["op1", "op3", "op9"], 2.1),
        ("op_turned", "setup1", vec!["op1", "op2"], 1.0),
    ] {
        let p = op_parts::only(&op_parts::project(part), setup, &ids, &[]);
        let r = op_parts::run(&p);
        op_parts::assert_clean(&r, part, 0.01);
        let mut q = p.clone();
        q.as_object_mut().unwrap().remove("test_setup");
        let libs = marcam::profiles::builtin_libraries();
        let d = op_parts::dir();
        let text = serde_json::to_string(&q).unwrap();
        let jobs = marcam::project::jobs_from_any_with(&text, &libs, &|s| s.load(&d).ok()).unwrap();
        let job = &jobs.iter().find(|(s, _)| s == setup).unwrap().1;
        let mesh = marcam::load_mesh(job, &d).unwrap().unwrap();
        let l = left_by_vectors(
            job,
            &r.tps,
            &mesh,
            PvParams {
                spacing: 0.4,
                ..Default::default()
            },
        );
        eprintln!(
            "{part}: {} points, {} untouched, left max {:.3} mean {:.4}, over {:?}, gouge {:.4} (check {:.4})",
            l.points, l.untouched, l.max_left, l.mean_left, l.over, l.max_gouge, r.gouge
        );
        assert!(l.points > l.untouched && l.inner == 0, "{l:?}");
        assert!(
            l.max_gouge < 0.02 && l.gouges == 0,
            "{part}: {}",
            l.max_gouge
        );
        assert!((r.gouge - l.max_gouge).abs() < 0.01);
        assert!(
            l.max_left > 0.1 && l.max_left < most,
            "{part}: {}",
            l.max_left
        );
        assert!(l.over[0] > 0);
    }
}
