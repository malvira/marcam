//! (survey item 49: dogbones and T-bones) on the op test part `op_block`: its corner shoulder
//! (the open pocket 6 deep, its inside corner at (37, 22) square), after the facing, with
//! `corner_relief` "none" (the default), "dogbone" and "tbone". All clean (the plan's gouge check
//! leaves the reliefs out, as asked); simulated (0.05 mm cells), the square corner keeps the
//! 3.175 mm tool's round as set, and is cleared into the corner with either relief.

use crate::op_parts;

use marcam::sim3::{simulate3, Heightmap3};
use serde_json::{json, Value};

/// The most left over the shoulder's floor (Z -6.5) in the corner's last 0.8 mm (X 37 to 37.8,
/// Y 21.2 to 22), and the reliefs the plan carries.
fn corner(p: &Value, tps: &[marcam::Toolpath]) -> (f64, usize) {
    let mut p = p.clone();
    p.as_object_mut().unwrap().remove("test_setup");
    let libs = marcam::profiles::builtin_libraries();
    let d = op_parts::dir();
    let meshes = move |src: &marcam::job::MeshSource| src.load(&d).ok();
    let jobs = marcam::project::jobs_from_any_with(&p.to_string(), &libs, &meshes).unwrap();
    let job = &jobs[0].1;
    let mut hm = Heightmap3::new(job.stock_box.as_ref().unwrap(), 0.05);
    let cutter = |n: u32| marcam::cutter_for(n, job.tool(n)?.shape).ok();
    for tp in tps {
        simulate3(&mut hm, tp, &cutter, 0.02);
    }
    let mut most = 0.0f64;
    for j in 0..hm.ny {
        for i in 0..hm.nx {
            let (x, y) = hm.centre(i, j);
            if x > 37.0 && x < 37.8 && y > 21.2 && y < 22.0 {
                most = most.max(hm.z[j * hm.nx + i] + 6.5);
            }
        }
    }
    (most, tps.iter().map(|t| t.reliefs.len()).sum())
}

#[test]
fn op_block_shoulder_corner_relieved() {
    let p = op_parts::project("op_block");
    let mut got = Vec::new();
    for relief in ["none", "dogbone", "tbone"] {
        let mut s = op_parts::op(&p, "setup1", "op2");
        s["id"] = json!("survey49");
        s["corner_relief"] = json!(relief);
        let q = op_parts::only(&p, "setup1", &["op1"], &[s]);
        let r = op_parts::run(&q);
        op_parts::assert_clean(&r, relief, 0.01);
        let (most, reliefs) = corner(&q, &r.tps);
        eprintln!(
            "{relief}: {:.0} s, {} lines, {reliefs} reliefs; most left in the corner {most:.3} mm",
            r.secs, r.lines
        );
        got.push((r.secs, most, reliefs));
    }
    assert!(got[0].1 > 1.0 && got[0].2 == 0, "{got:?}");
    for g in &got[1..] {
        assert!(g.1 < 0.05 && g.2 > 0, "{got:?}");
    }
    // (12-12, with the facing: none 1323 s, dogbone 1335 s, T-bone 1353 s, 6 reliefs each; a
    // change of more than a fifth is looked at)
    assert!((1068.0..1602.0).contains(&got[1].0), "{got:?}");
    assert!(got[1].0 > got[0].0 && got[2].0 > got[0].0, "{got:?}");
    assert_eq!((got[1].2, got[2].2), (6, 6), "{got:?}");
}
