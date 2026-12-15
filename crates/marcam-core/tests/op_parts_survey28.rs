//! (survey item 28: contour walls) on the op test part `op_block`: its cut-out with tabs as it
//! was, and with the new wall settings (with main's Spiral: down to each level along the contour, a
//! lap from the level above, instead of a lead-in and a plunge, two passes 1.2 mm apart, a 0.2 mm finishing pass at the full depth, a spring
//! pass, 1 mm overlap at the start, tabs ramped at 30 degrees). Both plan clean; no straight-down
//! feed into the stock coming down, and more material at the tabs' feet, for nearly four times
//! the time (the extra passes, and a whole lap down to each level).

mod op_parts;

use marcam::Move;
use serde_json::{json, Value};

/// Straight-down feed moves below the stock's top.
fn plunges(tps: &[marcam::Toolpath]) -> usize {
    let mut n = 0;
    let mut at: Option<[f64; 3]> = None;
    for m in tps.iter().flat_map(|t| t.moves.iter()) {
        match *m {
            Move::Line3 { x, y, z, .. } => {
                if let Some(p) = at {
                    if (p[0] - x).abs() < 1e-9
                        && (p[1] - y).abs() < 1e-9
                        && z < p[2] - 1e-9
                        && z < -0.01
                    {
                        n += 1;
                    }
                }
                at = Some([x, y, z]);
            }
            Move::Rapid3 { x, y, z } => {
                let p = at.unwrap_or([0.0; 3]);
                at = Some([x.unwrap_or(p[0]), y.unwrap_or(p[1]), z.unwrap_or(p[2])]);
            }
            _ => {}
        }
    }
    n
}

/// How far (x, y) is outside the part's outline (50 x 38 from (5, 5), corners r 3; negative
/// inside).
fn outside(x: f64, y: f64) -> f64 {
    let (qx, qy) = ((x - 30.0).abs() - 22.0, (y - 24.0).abs() - 16.0);
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - 3.0
}

/// The block the setup [`op_parts::only`] chose leaves (0.1 mm cells): the material standing in
/// the cut-out's slot (from 0.1 to 3 mm outside the outline) above the part's bottom (mm3).
fn in_slot(p: &Value, tps: &[marcam::Toolpath]) -> f64 {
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
    let mut v = 0.0;
    for j in 0..hm.ny {
        for i in 0..hm.nx {
            let (x, y) = hm.centre(i, j);
            let o = outside(x, y);
            if (0.1..3.0).contains(&o) {
                v += (hm.z[j * hm.nx + i] + 10.5).max(0.0) * hm.cell * hm.cell;
            }
        }
    }
    v
}

fn walls(own: &Value) -> Value {
    let mut o = own.clone();
    o["id"] = json!("survey28");
    o["lead_in"] = json!(0.0);
    o["lead_out"] = json!(0.0);
    o["spiral"] = json!(true);
    o["xy_passes"] = json!(2);
    o["xy_stepover"] = json!(1.2);
    o["finish_pass"] = json!(0.2);
    o["spring_pass"] = json!(true);
    o["lead_overlap"] = json!(1.0);
    o["tab_ramp"] = json!(30.0);
    o
}

#[test]
fn op_block_contour_walls() {
    let p = op_parts::project("op_block");
    let own = op_parts::op(&p, "setup1", "op17");
    let mut got = Vec::new();
    for (what, q) in [
        ("as it was", op_parts::only(&p, "setup1", &["op17"], &[])),
        ("walls", op_parts::only(&p, "setup1", &[], &[walls(&own)])),
    ] {
        let r = op_parts::run(&q);
        op_parts::assert_clean(&r, what, 0.01);
        let (n, v) = (plunges(&r.tps), in_slot(&q, &r.tps));
        eprintln!(
            "{what}: {} lines, {:.0} s, {n} plunges, {v:.1} mm3 standing in the slot, deepest {:.4}",
            r.lines, r.secs, r.gouge
        );
        got.push((r.secs, n, v));
    }
    let (b, a) = (got[0], got[1]);
    // (as it was: a plunge at each level's lead-in and off each tab; the ramps leave two, in the
    // slot already cut)
    assert!(b.1 >= 20 && a.1 <= 2, "{got:?}");
    // the tabs still there, wider at their feet
    assert!(b.2 > 30.0 && a.2 > b.2 + 4.0, "{got:?}");
    // (50.0 mm3 and 4,365 s on 12-15, with Spiral: each level down along a whole lap, where
    // 28's own 3 degree ramp, left out, took 2,393 s on 12-12; a change of more than a fifth
    // is looked at)
    assert!((40.0..60.0).contains(&a.2), "{got:?}");
    assert!((3500.0..5250.0).contains(&a.0), "{got:?}");
}
