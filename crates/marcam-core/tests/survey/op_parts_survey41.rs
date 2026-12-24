//! (survey item 41: bull-nose cutters) on the op test part `op_block`: its op10 (the raster3d
//! finish of the pocket's dome, its faces picked, over its own range: the whole part) after the
//! part's rough3d, with a 3.175 mm cutter with 0.5 mm corners, a 0.02 mm scallop asked for: as a
//! square flat (as before: the scallop cannot set a flat's stepover, the passes the op's 0.398
//! apart, placed for square corners) and with `corner_radius = 0.5` (dropped as a bull nose, its
//! stepover found by dropping it). Both clean; both simulated with the real bull nose (0.05 mm
//! cells): as a bull nose it leaves less on the dome. And in a time comparable to the square
//! flat's: the stepover search once counted the pocket's walls and the part's sides in the range
//! and fell to about 0.02 mm, a 3.7 hour finish (fixed 12-12: only the part no steeper than 45
//! degrees, on the faces picked, sets it).

use crate::op_parts;

use marcam::dropcutter::Cutter;
use marcam::sim3::{part_top, simulate3, Heightmap3};
use serde_json::{json, Value};

const BULL: Cutter = Cutter::Bull {
    radius: 1.5875,
    corner: 0.5,
};

/// The most left on the dome (within 3.5 of its middle) and the deepest cut into it, cut with
/// the real bull nose (the roughing with its own tool).
fn on_dome(p: &Value, tps: &[marcam::Toolpath]) -> (f64, f64) {
    let mut p = p.clone();
    p.as_object_mut().unwrap().remove("test_setup");
    let libs = marcam::profiles::builtin_libraries();
    let d = op_parts::dir();
    let meshes = move |src: &marcam::job::MeshSource| src.load(&d).ok();
    let jobs = marcam::project::jobs_from_any_with(&p.to_string(), &libs, &meshes).unwrap();
    let job = &jobs[0].1;
    let mesh = marcam::load_mesh(job, &op_parts::dir()).unwrap().unwrap();
    let mut hm = Heightmap3::new(job.stock_box.as_ref().unwrap(), 0.05);
    let cutter = |n: u32| {
        if n == 9 {
            Some(BULL)
        } else {
            marcam::cutter_for(n, job.tool(n)?.shape).ok()
        }
    };
    for tp in tps {
        simulate3(&mut hm, tp, &cutter, 0.02);
    }
    let part = part_top(&hm, &mesh);
    let (mut most, mut gouge) = (0.0f64, 0.0f64);
    for j in 0..hm.ny {
        for i in 0..hm.nx {
            let (x, y) = hm.centre(i, j);
            if (x - 45.0).hypot(y - 33.0) < 3.5 {
                if let Some(z) = part[j * hm.nx + i] {
                    let e = hm.z[j * hm.nx + i] - z;
                    most = most.max(e);
                    gouge = gouge.max(-e);
                }
            }
        }
    }
    (most, gouge)
}

#[test]
fn op_block_dome_finished_with_a_bull_nose() {
    let p = op_parts::project("op_block");
    let rough = op_parts::run(&op_parts::only(&p, "setup1", &["op5"], &[]));
    let mut got = Vec::new();
    for corner in [None, Some(0.5)] {
        let mut q = p.clone();
        let mut t = json!({ "number": 9, "description": "3.175 mm flat end mill, 0.5 mm corners",
            "kind": "flat", "diameter": 3.175, "flute_length": 14.0 });
        if let Some(c) = corner {
            t["corner_radius"] = json!(c);
        }
        q["tools"].as_array_mut().unwrap().push(t);
        let mut f = op_parts::op(&p, "setup1", "op10");
        f["id"] = json!("survey41");
        f["tool"] = json!(9);
        let q = op_parts::only(&q, "setup1", &["op5"], &[f]);
        let r = op_parts::run(&q);
        let what = format!("corner radius {corner:?}");
        op_parts::assert_clean(&r, &what, 0.01);
        let (most, gouge) = on_dome(&q, &r.tps);
        let secs = r.secs - rough.secs;
        eprintln!(
            "{what}: finish {secs:.0} s, {} lines; cut by the bull nose: most left on the dome {most:.4}, deepest {gouge:.4} mm",
            r.lines - rough.lines
        );
        assert!(gouge < 0.01, "{what}: {gouge}");
        got.push((secs, most));
    }
    let (b, a) = (got[0], got[1]);
    // (12-12: as a flat 589 s, most left 0.301; as a bull nose 927 s, 0.0164 (0.02 asked): a
    // change of more than a fifth in the time is looked at. The stepover search's collapse made
    // it 13,464 s: never more than twice the square flat's)
    assert!(b.1 > 0.2 && a.1 < 0.025, "{got:?}");
    assert!(a.0 < 2.0 * b.0, "{got:?}");
    assert!((740.0..1115.0).contains(&a.0), "{got:?}");
}
