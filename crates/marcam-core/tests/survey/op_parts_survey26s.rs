//! (survey item 26: rest levels in adaptive 3D roughing) on the op test part `op_block`: its 3D
//! roughing of the round pocket round the dome (3.175 flat, 1.6 mm levels), adaptive, with
//! `rest_step = 0.5` and without. Each level stops where the dome rises above it, leaving
//! terraces up to a level thick on its shallow top; the rest levels cut them. Both plan clean;
//! in the pocket (0.25 mm left on purpose for the finish) the cells left more than 1 mm over the
//! part all but go (12,562 to 6) and the mean left halves, for about three times the time.

use crate::op_parts;

use serde_json::{json, Value};

/// The setup [`op_parts::only`] chose, planned and its block simulated (0.1 mm cells): in the
/// round pocket (18 across at (45, 33)), the cells left more than 1 mm over the part, and the
/// mean left there (mm).
fn left_in_pocket(p: &Value, tps: &[marcam::Toolpath]) -> (usize, f64) {
    let mut p = p.clone();
    p.as_object_mut().unwrap().remove("test_setup");
    let text = serde_json::to_string(&p).unwrap();
    let libs = marcam::profiles::builtin_libraries();
    let d = op_parts::dir();
    let meshes = move |src: &marcam::job::MeshSource| src.load(&d).ok();
    let jobs = marcam::project::jobs_from_any_with(&text, &libs, &meshes).unwrap();
    let job = &jobs.iter().find(|(n, _)| n == "setup1").unwrap().1;
    let mesh = marcam::load_mesh(job, &op_parts::dir()).unwrap();
    let res = marcam::simulate_block_job(job, tps, mesh.as_ref(), 0.1, 0.02).unwrap();
    let hm = &res.stock;
    let (mut over, mut sum, mut n) = (0usize, 0.0, 0usize);
    for j in 0..hm.ny {
        for i in 0..hm.nx {
            let (x, y) = hm.centre(i, j);
            if (x - 45.0).hypot(y - 33.0) > 7.0 {
                continue;
            }
            let k = j * hm.nx + i;
            if let Some(pt) = res.part[k] {
                let l = hm.z[k] - pt;
                n += 1;
                sum += l;
                if l > 1.0 {
                    over += 1;
                }
            }
        }
    }
    (over, sum / n as f64)
}

fn rough(own: &Value, rest: f64) -> Value {
    let mut o = own.clone();
    o["id"] = json!(format!("survey26s_{rest}"));
    o["pattern"] = json!("adaptive");
    o["rest_step"] = json!(rest);
    o
}

#[test]
fn op_block_rest_levels() {
    let p = op_parts::project("op_block");
    let own = op_parts::op(&p, "setup1", "op5");
    let mut got = Vec::new();
    for rest in [0.0, 0.5] {
        let q = op_parts::only(&p, "setup1", &[], &[rough(&own, rest)]);
        let r = op_parts::run(&q);
        op_parts::assert_clean(&r, &format!("rest_step {rest}"), 0.01);
        let (over, mean) = left_in_pocket(&q, &r.tps);
        eprintln!(
            "rest_step {rest}: {} lines, {:.0} s, in the pocket over 1 mm {over} cells, mean left {mean:.3}",
            r.lines, r.secs
        );
        got.push((r.secs, over, mean));
    }
    let (b, a) = (got[0], got[1]);
    // (12-14, main's roughing levels at each flat: without rest levels already 4,452 cells and
    // 0.670 mm mean left, not 12,562 and 1.28 mm: the rest levels' share of the gain is smaller)
    assert!(a.1 * 100 < b.1 && a.2 < 0.7 * b.2, "{got:?}");
    // (0.561 mm mean left and 705 s on 12-12; 0.413 mm and 747 s on 12-14: a change of more than
    // a fifth is looked at)
    assert!((0.33..0.5).contains(&a.2), "{got:?}");
    assert!((560.0..850.0).contains(&a.0), "{got:?}");
}
