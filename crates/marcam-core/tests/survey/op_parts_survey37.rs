//! (survey item 37: spiral finishing) on the op test part `op_block`: its dome (10 across, in the
//! round pocket 18 across at (45, 33)) finished with the ball over a 16 x 16 range round it, after
//! the part's rough3d: in rows (as its raster3d does) and with `pattern = "spiral"`. Both clean;
//! the spiral takes well under half the time. This dome is steep at its foot (70 degrees), where a
//! spiral's step is across the slope all round (the rows' only on two sides): it leaves more there
//! than the rows (simulated, 0.05 mm cells), a band on both so a change shows.

use crate::op_parts;

use marcam::sim3::{part_top, simulate3, Heightmap3};
use serde_json::{json, Value};

/// The material left on the dome (mean, most; within 4.5 of its middle), simulated.
fn left_on_dome(p: &Value, tps: &[marcam::Toolpath]) -> (f64, f64) {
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
    let (mut sum, mut n, mut most) = (0.0, 0usize, 0.0f64);
    for j in 0..hm.ny {
        for i in 0..hm.nx {
            let (x, y) = hm.centre(i, j);
            if (x - 45.0).hypot(y - 33.0) < 4.5 {
                if let Some(z) = part[j * hm.nx + i] {
                    let e = hm.z[j * hm.nx + i] - z;
                    sum += e.max(0.0);
                    n += 1;
                    most = most.max(e);
                }
            }
        }
    }
    (sum / n as f64, most)
}

#[test]
fn op_block_spiral_finish_of_the_dome() {
    let p = op_parts::project("op_block");
    let finish = |pattern: &str| {
        let mut f = op_parts::op(&p, "setup1", "op10");
        f["id"] = json!(format!("survey37_{pattern}"));
        f["x_range"] = json!([37.0, 53.0]);
        f["y_range"] = json!([25.0, 41.0]);
        f["pattern"] = json!(pattern);
        f
    };
    let rough = op_parts::run(&op_parts::only(&p, "setup1", &["op5"], &[]));
    let mut got = Vec::new();
    for pattern in ["zigzag", "spiral"] {
        let q = op_parts::only(&p, "setup1", &["op5"], &[finish(pattern)]);
        let r = op_parts::run(&q);
        op_parts::assert_clean(&r, pattern, 0.01);
        let (mean, most) = left_on_dome(&q, &r.tps);
        // (the finish's own: the roughing's taken off)
        let secs = r.secs - rough.secs;
        eprintln!(
            "{pattern}: finish {secs:.0} s, {} lines; left on the dome mean {mean:.4} most {most:.4} mm, deepest {:.4}",
            r.lines - rough.lines,
            r.gouge
        );
        got.push((secs, mean, most));
    }
    let (b, a) = (got[0], got[1]);
    assert!(a.0 < 0.5 * b.0, "{got:?}");
    // (measured 12-12: rows 447 s, mean 0.0085, most 0.067; spiral 171 s, mean 0.0130, most
    // 0.101: a change of more than a fifth is looked at)
    assert!((137.0..205.0).contains(&a.0), "{got:?}");
    assert!((0.0104..0.0156).contains(&a.1), "mean left {got:?}");
    assert!((0.08..0.122).contains(&a.2), "most left {got:?}");
    assert!(b.2 < 0.081 && b.1 < 0.0102, "rows {got:?}");
}
