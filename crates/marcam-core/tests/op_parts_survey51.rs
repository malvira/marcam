//! (survey item 51: a pass along every wall in rotary pocket clearing, `walls: pass`) on the op
//! test part `op_impeller`: its rotary pocket (op2, the channels between the blades, the 2 mm
//! flat) with the walls as the clearing leaves them (`current`, the default) and with a pass
//! along every wall at each level. Both plan clean; with the passes, what is left on the stock
//! in 3D (left3d at a 0.3 mm grain, to keep it under a minute: over 0.2 and 0.5 mm, and the
//! most) is less, and the passes are marked.

mod op_parts;

use serde_json::json;

/// The setup's job, as [`op_parts::run`] makes it.
fn job(p: &serde_json::Value) -> marcam::Job {
    let mut p = p.clone();
    p.as_object_mut().unwrap().remove("test_setup");
    let text = serde_json::to_string(&p).unwrap();
    let libs = marcam::profiles::builtin_libraries();
    let d = op_parts::dir();
    let meshes = move |src: &marcam::job::MeshSource| src.load(&d).ok();
    let jobs = marcam::project::jobs_from_any_with(&text, &libs, &meshes).unwrap();
    jobs.into_iter().find(|(n, _)| n == "setup1").unwrap().1
}

#[test]
fn op_impeller_pocket_wall_passes() {
    let p = op_parts::project("op_impeller");
    let mesh = marcam::Mesh::load(&op_parts::dir().join("op_impeller.stl")).unwrap();
    let pocket = |walls: &str| {
        let mut o = op_parts::op(&p, "setup1", "op2");
        o["id"] = json!("survey51");
        o["walls"] = json!(walls);
        let q = op_parts::only(&p, "setup1", &[], &[o]);
        let t = std::time::Instant::now();
        let r = op_parts::run(&q);
        let t1 = t.elapsed().as_secs_f64();
        let l = marcam::left3d::left_in_3d(&job(&q), &r.tps, &mesh, 0.3, 1.0);
        eprintln!(
            "planned {t1:.1} s, left3d {:.1} s",
            t.elapsed().as_secs_f64() - t1
        );
        let passes = r
            .tps
            .iter()
            .flat_map(|t| &t.moves)
            .filter(
                |m| matches!(m, marcam::Move::Comment { text } if text.contains("along a wall")),
            )
            .count();
        eprintln!(
            "{walls}: {} lines, {:.0} s, left3d over 0.05/0.1/0.2/0.5 {:?}, most {:.3}, {passes} wall passes, gouge {:.4}",
            r.lines, r.secs, l.over, l.max_left, r.gouge
        );
        (r, l, passes)
    };
    let (before, lb, pb) = pocket("current");
    let (after, la, pa) = pocket("pass");
    op_parts::assert_clean(&before, "current", 0.01);
    op_parts::assert_clean(&after, "pass", 0.01);
    // (12-12, left3d at 0.3 mm: over 0.2 mm 5,661 points to 2,417, over 0.5 mm 123 to 6, the
    // most 0.909 to 0.673 mm; 322 wall passes; 6,716 s to 7,512 s)
    assert_eq!(pb, 0);
    assert!(
        la.over[2] * 10 < lb.over[2] * 6,
        "{:?} {:?}",
        la.over,
        lb.over
    );
    assert!(la.over[3] * 5 < lb.over[3], "{:?} {:?}", la.over, lb.over);
    assert!(la.max_left < lb.max_left, "{} {}", la.max_left, lb.max_left);
    assert!((1930..2900).contains(&la.over[2]), "{:?}", la.over);
    assert!((0.54..0.81).contains(&la.max_left), "{}", la.max_left);
    assert!((258..386).contains(&pa), "{pa} wall passes");
}
