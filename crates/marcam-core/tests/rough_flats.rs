//! (Mar: "a hard time getting the bottom of that pocket to final dimension. I think the 3d rough
//! with floor 0 should work, but it doesn't") adaptive 3D roughing takes a flat of the part that
//! falls between two step-downs to its own height (and the floors' stock to leave), not a part of
//! a step-down above it: on the wood Gridfinity bin its last level was 0.625 mm over the pocket's
//! floor at -19.75, with the floors' stock to leave 0.

use marcam::mesh::{Mesh, Triangle};
use marcam::{plan_with_mesh, Job, Move};
use serde_json::{json, Value};
use std::path::PathBuf;

fn quad(a: [f64; 3], b: [f64; 3], c: [f64; 3], d: [f64; 3]) -> [Triangle; 2] {
    [[a, b, c], [a, c, d]]
}

/// The plate's block (60 x 40, 10 deep) with a pocket [15, 45] x [10, 30], its floor at `floor`.
fn pocketed(floor: f64) -> Mesh {
    let (z0, z1) = (-10.0, 0.0);
    let [px0, px1, py0, py1] = [15.0, 45.0, 10.0, 30.0];
    let mut t: Vec<Triangle> = Vec::new();
    // the top round the pocket (up)
    for (x0, x1, y0, y1) in [
        (0.0, 60.0, 0.0, py0),
        (0.0, 60.0, py1, 40.0),
        (0.0, px0, py0, py1),
        (px1, 60.0, py0, py1),
    ] {
        t.extend(quad([x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]));
    }
    // the pocket's floor (up) and walls (facing in)
    t.extend(quad(
        [px0, py0, floor],
        [px1, py0, floor],
        [px1, py1, floor],
        [px0, py1, floor],
    ));
    t.extend(quad(
        [px0, py0, z1],
        [px0, py0, floor],
        [px1, py0, floor],
        [px1, py0, z1],
    ));
    t.extend(quad(
        [px1, py1, z1],
        [px1, py1, floor],
        [px0, py1, floor],
        [px0, py1, z1],
    ));
    t.extend(quad(
        [px1, py0, z1],
        [px1, py0, floor],
        [px1, py1, floor],
        [px1, py1, z1],
    ));
    t.extend(quad(
        [px0, py1, z1],
        [px0, py1, floor],
        [px0, py0, floor],
        [px0, py0, z1],
    ));
    // the block's sides and bottom
    t.extend(quad(
        [0.0, 0.0, z0],
        [60.0, 0.0, z0],
        [60.0, 0.0, z1],
        [0.0, 0.0, z1],
    ));
    t.extend(quad(
        [60.0, 40.0, z0],
        [0.0, 40.0, z0],
        [0.0, 40.0, z1],
        [60.0, 40.0, z1],
    ));
    t.extend(quad(
        [60.0, 0.0, z0],
        [60.0, 40.0, z0],
        [60.0, 40.0, z1],
        [60.0, 0.0, z1],
    ));
    t.extend(quad(
        [0.0, 40.0, z0],
        [0.0, 0.0, z0],
        [0.0, 0.0, z1],
        [0.0, 40.0, z1],
    ));
    t.extend(quad(
        [0.0, 0.0, z0],
        [0.0, 40.0, z0],
        [60.0, 40.0, z0],
        [60.0, 0.0, z0],
    ));
    Mesh {
        triangles: t,
        faces: Vec::new(),
    }
}

fn job(op: Value) -> Job {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let text = std::fs::read_to_string(root.join("examples/plate/plate.marcam.toml")).unwrap();
    let (p, _) = marcam::project::Project::from_json_any(&text).unwrap();
    let mut v = serde_json::to_value(&p).unwrap();
    v["setups"][0]["operations"] = json!([op]);
    v["setups"][0]["part"] = json!([]);
    v["setups"][0]["outputs"] = json!([{"name": "r", "title": "r", "operations": ["r"]}]);
    v["setups"] = json!([v["setups"][0]]);
    let libs = marcam::profiles::builtin_libraries();
    marcam::project::jobs_from_any_with(&v.to_string(), &libs, &|_| None)
        .unwrap()
        .remove(0)
        .1
}

/// The levels the roughing cuts at (its feed moves' heights, a level with 50 of them or more).
fn levels(tps: &[marcam::Toolpath]) -> Vec<f64> {
    let mut at: std::collections::BTreeMap<i64, usize> = Default::default();
    for m in tps.iter().flat_map(|t| &t.moves) {
        if let Move::Line3 { z, .. } = m {
            *at.entry((z * 1000.0).round() as i64).or_default() += 1;
        }
    }
    at.into_iter()
        .filter(|&(_, n)| n >= 50)
        .map(|(z, _)| z as f64 / 1000.0)
        .collect()
}

fn rough(leave_z: f64) -> Value {
    json!({"id": "r", "type": "rough3d", "tool": 1, "x_range": [-2.0, 62.0], "y_range": [-2.0, 42.0],
        "stepover": 0.4, "sample": 0.4, "step_down": 2.0, "floor": -9.0, "leave_z": leave_z, "leave_xy": 0.3,
        "feed": 600.0, "plunge_feed": 100.0, "pattern": "adaptive", "ramp_angle": 3.0})
}

#[test]
fn adaptive_roughing_takes_a_flat_between_step_downs_to_its_height() {
    // the pocket's floor at -6.3: the step-downs 1.8 apart down to the floor at -9, -5.4 the last
    // over the pocket (-7.2 is in the part there): -6.3 added
    let mesh = pocketed(-6.3);
    for leave_z in [0.0, 0.2] {
        let job = job(rough(leave_z));
        let tps = plan_with_mesh(&job, Some(&mesh)).unwrap();
        let lv = levels(&tps);
        let want = -6.3 + leave_z;
        assert!(
            lv.iter().any(|&z| (z - want).abs() < 1e-3),
            "leave {leave_z}: no level at {want}: {lv:?}"
        );
        // (and none below it in the pocket, none into the part)
        let g = marcam::gouge_check(&job, &tps, Some(&mesh)).unwrap();
        assert!(g.iter().all(|r| r.max_depth < 0.02), "{g:?}");
        // the block left over the pocket's floor (in from its walls by the tool and the walls'
        // stock): the floor's stock to leave, not a part of a step-down
        let sb = job.stock_box.unwrap();
        let mut hm = marcam::sim3::Heightmap3::new(&sb, 0.1);
        let cutter = |t: u32| {
            job.tool(t)
                .and_then(|d| marcam::cutter_for(t, d.shape).ok())
        };
        for seg in marcam::sim3::segments3(&tps) {
            let c = seg.tool.and_then(cutter);
            marcam::sim3::apply_segment3(&mut hm, &seg, c.as_ref(), 0.05);
        }
        let mut worst = f64::NEG_INFINITY;
        for j in 0..hm.ny {
            for i in 0..hm.nx {
                let (x, y) = hm.centre(i, j);
                if x > 15.0 + 2.5 && x < 45.0 - 2.5 && y > 10.0 + 2.5 && y < 30.0 - 2.5 {
                    worst = worst.max(hm.z[j * hm.nx + i]);
                }
            }
        }
        assert!(
            (worst - want).abs() < 0.02,
            "leave {leave_z}: the pocket's floor left at {worst}, not {want}"
        );
    }
}

#[test]
fn a_flat_on_a_step_down_adds_no_level() {
    // the floor at -5.4: a step-down is there already; the step-downs alone
    let mesh = pocketed(-5.4);
    let tps = plan_with_mesh(&job(rough(0.0)), Some(&mesh)).unwrap();
    let lv = levels(&tps);
    assert!(
        lv.iter()
            .all(|z| (z / 1.8 - (z / 1.8).round()).abs() < 1e-6),
        "{lv:?}"
    );
}
