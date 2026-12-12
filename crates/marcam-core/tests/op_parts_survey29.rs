//! (survey item 29: flat areas in 3D roughing and waterline, skip flats) on the op test part
//! `op_block`, the round pocket round the dome, its floor flat at Z -4.5, between the 1.6 mm
//! levels: its 3D roughing (adaptive) with `flat_levels` cuts the floor down to the stock it
//! leaves instead of a step above it; after it, the waterline (2 mm ball) with `flat_levels` and
//! `flat_finish` finishes the floor too; the parallel finish with `skip_flats` leaves its rows
//! off the floor, quicker, the floor left the same. Each plans clean, with and without.

mod op_parts;

use serde_json::{json, Value};

/// The block the setup [`op_parts::only`] chose leaves (0.1 mm cells): on the round pocket's
/// flat floor (Z -4.5, the ring 5.5 to 7.5 mm from (45, 33) between the dome and the wall), the
/// most and the mean left over the part (mm).
fn on_floor(p: &Value, tps: &[marcam::Toolpath]) -> (f64, f64) {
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
    let (mut most, mut sum, mut n) = (0.0f64, 0.0, 0);
    for j in 0..hm.ny {
        for i in 0..hm.nx {
            let (x, y) = hm.centre(i, j);
            if !(5.5..7.5).contains(&(x - 45.0).hypot(y - 33.0)) {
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

fn plan(p: &Value, ops: &[Value]) -> (f64, (f64, f64)) {
    let q = op_parts::only(p, "setup1", &[], ops);
    let r = op_parts::run(&q);
    op_parts::assert_clean(&r, ops.last().unwrap()["id"].as_str().unwrap(), 0.01);
    let f = on_floor(&q, &r.tps);
    eprintln!(
        "{}: {} lines, {:.0} s, on the floor most {:.3} mean {:.4} mm",
        ops.last().unwrap()["id"],
        r.lines,
        r.secs,
        f.0,
        f.1
    );
    (r.secs, f)
}

fn with(own: &Value, id: &str, fields: &[(&str, Value)]) -> Value {
    let mut o = own.clone();
    o["id"] = json!(id);
    for (k, v) in fields {
        o[*k] = v.clone();
    }
    o
}

#[test]
fn op_block_flat_areas() {
    let p = op_parts::project("op_block");
    let (op5, op10, op11) = (
        op_parts::op(&p, "setup1", "op5"),
        op_parts::op(&p, "setup1", "op10"),
        op_parts::op(&p, "setup1", "op11"),
    );
    let adaptive = ("pattern", json!("adaptive"));
    // the roughing: the floor left a step high, or at the stock it leaves (0.25)
    let r0 = plan(&p, &[with(&op5, "rough", std::slice::from_ref(&adaptive))]);
    let rough = with(
        &op5,
        "rough_flat_levels",
        &[adaptive, ("flat_levels", json!(true))],
    );
    let r1 = plan(&p, std::slice::from_ref(&rough));
    assert!(
        r0.1 .1 > 1.0 && (r1.1 .1 - 0.25).abs() < 0.02,
        "{r0:?} {r1:?}"
    );
    // the waterline after it: the floor finished too
    let w0 = plan(&p, &[rough.clone(), with(&op11, "waterline", &[])]);
    let w1 = plan(
        &p,
        &[
            rough.clone(),
            with(
                &op11,
                "waterline_flat_finish",
                &[("flat_levels", json!(true)), ("flat_finish", json!(true))],
            ),
        ],
    );
    assert!(w0.1 .1 > 0.15 && w1.1 .1 < 0.05, "{w0:?} {w1:?}");
    // the parallel finish after it: off the floor, quicker, the floor left the same
    let f0 = plan(&p, &[rough.clone(), with(&op10, "parallel", &[])]);
    let f1 = plan(
        &p,
        &[
            rough,
            with(&op10, "parallel_skip_flats", &[("skip_flats", json!(true))]),
        ],
    );
    assert!(
        f1.0 < f0.0 && (f1.1 .1 - f0.1 .1).abs() < 0.001,
        "{f0:?} {f1:?}"
    );
    // (on 12-12: 0.0229 mm left on the floor after the flat finish, 838 s skipping the flats: a
    // change of more than a fifth is looked at)
    assert!((0.018..0.028).contains(&w1.1 .1), "{w1:?}");
    assert!((670.0..1005.0).contains(&f1.0), "{f1:?}");
}
