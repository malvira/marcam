//! (survey item 33: corner rest finishing) on the op test part `op_block`: the round pocket and
//! its dome finished by a 3.175 ball's parallel finish (its own raster3d with the project's
//! 3.175 ball, 0.3 stepover), then its 2 mm ball rest-finishing where the big one could not reach
//! (the pocket wall's foot, the dome's foot), in rows (as before) and along the corners
//! (`rest_mode = "corner"`). Both plan clean; along the corners the most left in the pocket falls
//! by more than half (the rows leave it as the big ball did), the mean no higher. Here it takes
//! about three times as long as the rows (on the item's own part it was 13 times quicker).

use crate::op_parts;

use serde_json::{json, Value};

/// The block the setup [`op_parts::only`] chose leaves (0.05 mm cells), in the round pocket
/// (18 across at (45, 33)) 0.3 mm in from its wall: the most and the mean left over the part.
fn left_in_pocket(p: &Value, tps: &[marcam::Toolpath]) -> (f64, f64) {
    let mut p = p.clone();
    p.as_object_mut().unwrap().remove("test_setup");
    let text = serde_json::to_string(&p).unwrap();
    let libs = marcam::profiles::builtin_libraries();
    let d = op_parts::dir();
    let meshes = move |src: &marcam::job::MeshSource| src.load(&d).ok();
    let jobs = marcam::project::jobs_from_any_with(&text, &libs, &meshes).unwrap();
    let job = &jobs.iter().find(|(n, _)| n == "setup1").unwrap().1;
    let mesh = marcam::load_mesh(job, &op_parts::dir()).unwrap();
    let res = marcam::simulate_block_job(job, tps, mesh.as_ref(), 0.05, 0.02).unwrap();
    let hm = &res.stock;
    let (mut most, mut sum, mut n) = (0.0f64, 0.0, 0);
    for j in 0..hm.ny {
        for i in 0..hm.nx {
            let (x, y) = hm.centre(i, j);
            if (x - 45.0).hypot(y - 33.0) > 9.0 - 0.3 {
                continue;
            }
            let k = j * hm.nx + i;
            if let Some(pt) = res.part[k] {
                let l = hm.z[k] - pt;
                most = most.max(l);
                sum += l;
                n += 1;
            }
        }
    }
    (most, sum / n as f64)
}

#[test]
fn op_block_corner_rest_finishing() {
    let p = op_parts::project("op_block");
    let own = op_parts::op(&p, "setup1", "op10");
    let mut big = own.clone();
    big["id"] = json!("survey33_big");
    big["tool"] = json!(2);
    big["stepover"] = json!(0.3);
    let mut got = Vec::new();
    for mode in ["parallel", "corner"] {
        let mut rest = own.clone();
        rest["id"] = json!(format!("survey33_{mode}"));
        rest["rest_tool"] = json!(2);
        rest["stepover"] = json!(0.1);
        rest["rest_mode"] = json!(mode);
        let q = op_parts::only(&p, "setup1", &[], &[big.clone(), rest]);
        let r = op_parts::run(&q);
        op_parts::assert_clean(&r, mode, 0.01);
        let l = left_in_pocket(&q, &r.tps);
        eprintln!(
            "{mode}: {} lines, {:.0} s, in the pocket most left {:.3} mean {:.4} mm",
            r.lines, r.secs, l.0, l.1
        );
        got.push((r.secs, l));
    }
    let (b, a) = (got[0], got[1]);
    assert!(a.1 .0 < 0.5 * b.1 .0 && a.1 .1 <= b.1 .1 + 1e-4, "{got:?}");
    // (0.464 mm most left and 3,030 s on 12-12: a change of more than a fifth is looked at)
    assert!((0.37..0.56).contains(&a.1 .0), "{got:?}");
    assert!((2420.0..3640.0).contains(&a.0), "{got:?}");
}
