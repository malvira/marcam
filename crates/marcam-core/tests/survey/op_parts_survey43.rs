//! (survey item 43: 2D rest machining) on the op test part `op_block`: its flat-floor pocket (12 x
//! 10, corners r 2, 3 deep) cleared first with a 6 mm flat (a tool added to the project, its
//! corners too tight for it), then with the part's own 3.175 mm: the whole pocket again (as
//! before) or `rest_tool` = the 6 mm (only what it could not reach). After the facing. Both
//! clean, the same left in the pocket (simulated, 0.05 mm cells), the 3.175 pass in far less
//! time.

use crate::op_parts;

use marcam::sim3::{part_top, simulate3, Heightmap3};
use serde_json::{json, Value};

/// The most left in the pocket (its rounded rectangle at (13, 33), 0.1 in from its walls),
/// simulated.
fn left_in_pocket(p: &Value, tps: &[marcam::Toolpath]) -> f64 {
    let mut p = p.clone();
    p.as_object_mut().unwrap().remove("test_setup");
    let libs = marcam::profiles::builtin_libraries();
    let d = op_parts::dir();
    let meshes = move |src: &marcam::job::MeshSource| src.load(&d).ok();
    let jobs = marcam::project::jobs_from_any_with(&p.to_string(), &libs, &|s| meshes(s)).unwrap();
    let job = &jobs[0].1;
    let mesh = marcam::load_mesh(job, &op_parts::dir()).unwrap().unwrap();
    let mut hm = Heightmap3::new(job.stock_box.as_ref().unwrap(), 0.05);
    let cutter = |n: u32| marcam::cutter_for(n, job.tool(n)?.shape).ok();
    for tp in tps {
        simulate3(&mut hm, tp, &cutter, 0.02);
    }
    let part = part_top(&hm, &mesh);
    let mut most = 0.0f64;
    for j in 0..hm.ny {
        for i in 0..hm.nx {
            let (x, y) = hm.centre(i, j);
            // (inside the rounded rectangle, 0.1 in: corners r 2 less 0.1)
            let (dx, dy) = (
                ((x - 13.0).abs() - 4.0).max(0.0),
                ((y - 33.0).abs() - 3.0).max(0.0),
            );
            if dx.hypot(dy) < 1.9 {
                if let Some(z) = part[j * hm.nx + i] {
                    most = most.max(hm.z[j * hm.nx + i] - z);
                }
            }
        }
    }
    most
}

#[test]
fn op_block_pocket_rest_machined() {
    let mut p = op_parts::project("op_block");
    p["tools"].as_array_mut().unwrap().push(json!({ "number": 10,
        "description": "6 mm flat end mill", "kind": "flat", "diameter": 6.0, "flute_length": 14.0 }));
    let mut big = op_parts::op(&p, "setup1", "op3");
    big["id"] = json!("survey43_big");
    big["tool"] = json!(10);
    let first = op_parts::run(&op_parts::only(&p, "setup1", &["op1"], &[big.clone()]));
    op_parts::assert_clean(&first, "the 6 mm pocket", 0.01);
    // (its corners left for the smaller tool)
    let q = op_parts::only(&p, "setup1", &["op1"], &[big.clone()]);
    let corners = left_in_pocket(&q, &first.tps);
    eprintln!("the 6 mm pocket alone: most left in the pocket {corners:.4} mm");
    assert!(corners > 0.5, "{corners}");
    let mut got = Vec::new();
    for rest in [0, 10] {
        let mut small = op_parts::op(&p, "setup1", "op3");
        small["id"] = json!("survey43");
        small["rest_tool"] = json!(rest);
        let q = op_parts::only(&p, "setup1", &["op1"], &[big.clone(), small]);
        let r = op_parts::run(&q);
        op_parts::assert_clean(&r, &format!("rest_tool {rest}"), 0.01);
        let most = left_in_pocket(&q, &r.tps);
        let secs = r.secs - first.secs;
        eprintln!(
            "rest_tool {rest}: the 3.175 pocket {secs:.0} s, {} lines; most left in the pocket {most:.4} mm",
            r.lines - first.lines
        );
        got.push((secs, most));
    }
    let (b, a) = (got[0], got[1]);
    assert!(b.1 < 0.02 && a.1 < 0.02, "{got:?}");
    assert!(a.0 < 0.5 * b.0, "{got:?}");
    // (12-12: the whole pocket again 330 s, 234 s on 12-15 with main skipping cleared stock; the rest 114 s; a change of more than a fifth is
    // looked at)
    assert!((91.0..137.0).contains(&a.0), "{got:?}");
}
