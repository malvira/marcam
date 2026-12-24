//! (survey item 40: roughness readout and Ra target) on the op test part `op_block`: its raster3d
//! on the dome (the 2 mm ball, scallop 0.02, F300 at 12000 rpm), after the part's rough3d, as set
//! and with `ra = 2` (microns). As set: no estimate, the scallop as given. With the target: the
//! program says the estimate (Ra 2.00), the passes closer, and less left on the dome (simulated,
//! 0.05 mm cells), in more time (a finer finish, by design). Both clean.

use crate::op_parts;

use marcam::sim3::{part_top, simulate3, Heightmap3};
use marcam::Move;
use serde_json::{json, Value};

/// The material left on the dome (mean; within 4.5 of its middle), simulated.
fn left_on_dome(p: &Value, tps: &[marcam::Toolpath]) -> f64 {
    let mut p = p.clone();
    p.as_object_mut().unwrap().remove("test_setup");
    let libs = marcam::profiles::builtin_libraries();
    let d = op_parts::dir();
    let meshes = move |src: &marcam::job::MeshSource| src.load(&d).ok();
    let jobs = marcam::project::jobs_from_any_with(&p.to_string(), &libs, &meshes).unwrap();
    let job = &jobs[0].1;
    let mesh = marcam::load_mesh(job, &op_parts::dir()).unwrap().unwrap();
    let mut hm = Heightmap3::new(job.stock_box.as_ref().unwrap(), 0.05);
    let cutter = |n: u32| marcam::cutter_for(n, job.tool(n)?.shape).ok();
    for tp in tps {
        simulate3(&mut hm, tp, &cutter, 0.02);
    }
    let part = part_top(&hm, &mesh);
    let (mut sum, mut n) = (0.0, 0usize);
    for j in 0..hm.ny {
        for i in 0..hm.nx {
            let (x, y) = hm.centre(i, j);
            if (x - 45.0).hypot(y - 33.0) < 4.5 {
                if let Some(z) = part[j * hm.nx + i] {
                    sum += (hm.z[j * hm.nx + i] - z).max(0.0);
                    n += 1;
                }
            }
        }
    }
    sum / n as f64
}

#[test]
fn op_block_finish_to_a_target_roughness() {
    let p = op_parts::project("op_block");
    let rough = op_parts::run(&op_parts::only(&p, "setup1", &["op5"], &[]));
    let mut got = Vec::new();
    for ra in [0.0, 2.0] {
        let mut f = op_parts::op(&p, "setup1", "op10");
        f["id"] = json!("survey40");
        f["ra"] = json!(ra);
        let q = op_parts::only(&p, "setup1", &["op5"], &[f]);
        let r = op_parts::run(&q);
        op_parts::assert_clean(&r, &format!("ra {ra}"), 0.01);
        let notes: Vec<String> = r
            .tps
            .iter()
            .flat_map(|t| t.moves.iter())
            .filter_map(|m| match m {
                Move::Comment { text } if text.starts_with("surface estimate") => {
                    Some(text.clone())
                }
                _ => None,
            })
            .collect();
        let mean = left_on_dome(&q, &r.tps);
        let secs = r.secs - rough.secs;
        eprintln!(
            "ra {ra}: finish {secs:.0} s, {} lines, left on the dome mean {mean:.4} mm; {notes:?}",
            r.lines - rough.lines
        );
        got.push((secs, mean, notes));
    }
    let (b, a) = (&got[0], &got[1]);
    assert!(b.2.is_empty(), "{got:?}");
    assert_eq!(a.2.len(), 1, "{got:?}");
    assert!(a.2[0].ends_with("Ra 2.00 um"), "{got:?}");
    assert!(a.1 < b.1 && a.0 > b.0, "{got:?}");
    // (12-12: as set 505 s, mean 0.0086; Ra 2: 763 s, mean 0.0030; a change of more than a
    // fifth is looked at)
    assert!((610.0..915.0).contains(&a.0), "{got:?}");
    assert!((0.0024..0.0036).contains(&a.1), "{got:?}");
}
