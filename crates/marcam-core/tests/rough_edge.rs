//! 3D roughing clears the block round the part to its edges (Mar's impeller in the vise: a
//! 0.41 mm shell was left standing round it, the block 2 mm past the part and the tool's edge
//! only 1.59 mm), never into the vise's jaws, through no stock by rapid and not into the part.
//! The dome grid in a block 2 mm (and 8 mm) bigger.

use marcam::dropcutter::Cutter;
use marcam::strategy::three_axis::{DropCutter3, JAW_CLEAR};
use marcam::{jaw_check, load_mesh, plan_with_mesh, Job, Move};
use serde_json::{json, Value};
use std::path::PathBuf;

const BOTTOM: f64 = -13.0;
const FLOOR: f64 = -11.0;
/// The part's outline.
const PART: [f64; 2] = [39.0, 32.0];

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/dome_grid")
}

/// The dome grid in a block `m` mm bigger all round, roughed.
fn job(m: f64, set: Value) -> Job {
    let mut op = json!({"id": "op1", "type": "rough3d", "tool": 1, "x_range": [-PART[0], PART[0]], "y_range": [-PART[1], PART[1]],
        "stepover": 1.25, "sample": 0.3, "step_down": 1.6, "floor": FLOOR, "leave_z": 0.25,
        "pattern": "zigzag", "direction": "climb", "feed": 600.0, "plunge_feed": 60.0});
    for (k, v) in set.as_object().unwrap() {
        op[k] = v.clone();
    }
    let project = json!({
        "schema_version": "0.2", "name": "dome_grid",
        "models": [{"id": "part", "name": "part", "kind": "mesh", "file": "ballnose_dome_grid.stl"}],
        "tools": [{"number": 1, "description": "3.175 flat", "kind": "flat", "diameter": 3.175, "flute_length": 15}],
        "setups": [{
            "id": "vise", "machine": "makera-carvera-4axis",
            "stock": {"shape": "box", "min": [-PART[0] - m, -PART[1] - m, BOTTOM], "max": [PART[0] + m, PART[1] + m, 0.0]},
            "clearance": 5.0, "holding": {"kind": "vise", "tailstock": false},
            "part": ["part"], "spindle_rpm": 12000, "operations": [op],
            "outputs": [{"name": "dome", "title": "dome", "operations": ["op1"]}]
        }]
    });
    let libs = marcam::profiles::builtin_libraries();
    let d = dir();
    let mut jobs =
        marcam::project::jobs_from_any_with(&project.to_string(), &libs, &|s| s.load(&d).ok())
            .unwrap();
    jobs.remove(0).1
}

struct Cut {
    /// The highest stock left round the part beside X (clear of the jaws), and beside Y (off the part's X ends too).
    beside: [f64; 2],
    rapids: usize,
    gouge: f64,
    jaws: Vec<String>,
}

/// (`near`: how far from the part its own stock, left by the roughing, goes.)
fn cut(job: &Job, near: f64) -> Cut {
    let mesh = load_mesh(job, &dir()).unwrap().unwrap();
    let tps = plan_with_mesh(job, Some(&mesh)).unwrap();
    let cutters = |t: u32| {
        job.tool(t)
            .and_then(|d| marcam::cutter_for(t, d.shape).ok())
    };
    let sb = job.stock_box.unwrap();
    let mut hm = marcam::sim3::Heightmap3::new(&sb, 0.2);
    let mut rapids = 0;
    for tp in &tps {
        rapids += hm.cut(tp, &cutters, 0.05).len();
    }
    let dc = DropCutter3::new(&mesh, Cutter::Flat { radius: 1e-4 });
    let mut c = Cut {
        beside: [f64::NEG_INFINITY; 2],
        rapids,
        gouge: 0.0,
        jaws: jaw_check(job, &tps).into_iter().map(|w| w.1).collect(),
    };
    for j in 0..hm.ny {
        for i in 0..hm.nx {
            let (x, y) = (
                hm.x0 + (i as f64 + 0.5) * hm.cell,
                hm.y0 + (j as f64 + 0.5) * hm.cell,
            );
            let z = hm.z[j * hm.nx + i];
            if y.abs() > PART[1] + near {
                c.beside[1] = c.beside[1].max(z);
            } else if x.abs() > PART[0] + near && y.abs() < PART[1] - 2.0 {
                c.beside[0] = c.beside[0].max(z);
            } else if x.abs() < PART[0] - 0.3 && y.abs() < PART[1] - 0.3 {
                let s = dc.z_at(x, y, f64::NEG_INFINITY);
                c.gouge = c.gouge.max(s - z);
            }
        }
    }
    c
}

#[test]
fn roughing_clears_the_block_to_its_edges() {
    let jaw_top = BOTTOM + 3.0;
    for (m, set) in [
        (2.0, json!({})),
        (2.0, json!({"rest": true})),
        (2.0, json!({"pattern": "one_way"})),
        (2.0, json!({"angle": 90.0})),
        (2.0, json!({"angle": 30.0, "leave_xy": 0.2})),
        (
            2.0,
            json!({"x_range": [39.0, -39.0], "y_range": [32.0, -32.0]}),
        ),
        (8.0, json!({})),
        (8.0, json!({"pattern": "adaptive"})),
    ] {
        let j = job(m, set.clone());
        assert_eq!(j.jaws, Some(3.0));
        // (rows aslant the walls leave scallops on them)
        let near = if set["angle"] == 30.0 { 0.7 } else { 0.3 };
        let c = cut(&j, near);
        // beside X (the jaws are beside Y): down to the floor
        assert!(
            c.beside[0] < FLOOR + 0.26,
            "{m} {set}: {:.3} beside X",
            c.beside[0]
        );
        // beside Y: to just above the jaws
        let low = jaw_top + JAW_CLEAR;
        let low = if set["pattern"] == "adaptive" {
            low + 1.6
        } else {
            low
        };
        assert!(
            c.beside[1] < low + 0.01,
            "{m} {set}: {:.3} beside Y",
            c.beside[1]
        );
        assert_eq!(c.rapids, 0, "{m} {set}: rapids through stock");
        assert!(c.gouge < 0.01, "{m} {set}: {:.3} into the part", c.gouge);
        assert!(c.jaws.is_empty(), "{m} {set}: {:?}", c.jaws);
    }
}

#[test]
fn a_range_typed_is_where_the_tool_stops() {
    // 1 mm inside the part's outline, and 0.5 mm past it: not the part's outline
    for d in [-1.0, 0.5] {
        let j = job(
            8.0,
            json!({"x_range": [-PART[0] - d, PART[0] + d], "y_range": [-PART[1] - d, PART[1] + d], "step_down": 4.0}),
        );
        let mesh = load_mesh(&j, &dir()).unwrap();
        for m in &plan_with_mesh(&j, mesh.as_ref()).unwrap()[0].moves {
            if let Move::Line3 { x, y, .. } = m {
                assert!(x.abs() < PART[0] + d + 1e-6 && y.abs() < PART[1] + d + 1e-6);
            }
        }
    }
}

/// (Mar's impeller in the vise: "deepest gouge 2.024 mm") between two samples, one on each side
/// of a wall, the tool went straight from one height to the other, through the wall's corner.
#[test]
fn roughing_up_and_down_a_wall_keeps_out_of_it() {
    for set in [
        json!({"sample": 0.4}),
        json!({"sample": 0.55, "rest": true}),
        json!({"sample": 0.7, "angle": 90.0}),
        json!({"sample": 0.5, "angle": 30.0}),
    ] {
        let mut s = set.clone();
        (s["leave_z"], s["step_down"]) = (json!(0.0), json!(4.0));
        let j = job(2.0, s);
        let mesh = load_mesh(&j, &dir()).unwrap().unwrap();
        let tps = plan_with_mesh(&j, Some(&mesh)).unwrap();
        // (0.03 mm narrower: a wall is gone up and down in steps 0.02 mm across)
        let dc = DropCutter3::new(&mesh, Cutter::Flat { radius: 1.5575 });
        let mut p = [f64::NAN; 3];
        for (i, m) in tps[0].moves.iter().enumerate() {
            match *m {
                Move::Rapid3 { x, y, z } => {
                    p = [x.unwrap_or(p[0]), y.unwrap_or(p[1]), z.unwrap_or(p[2])];
                }
                Move::Line3 { x, y, z, .. } => {
                    let n = (((x - p[0]).hypot(y - p[1]) / 0.05).ceil() as usize).max(1);
                    for k in 0..=n {
                        let t = k as f64 / n as f64;
                        let at = [
                            p[0] + (x - p[0]) * t,
                            p[1] + (y - p[1]) * t,
                            p[2] + (z - p[2]) * t,
                        ];
                        let s = dc.z_at(at[0], at[1], -100.0);
                        assert!(
                            s - at[2] < 0.05,
                            "{set} move {i}: {:.3} into the part at {at:?}",
                            s - at[2]
                        );
                    }
                    p = [x, y, z];
                }
                _ => {}
            }
        }
    }
}

/// (Picks on 3D roughing, as the page offers them, made the plan fail: "takes its geometry from
/// its parameters, not from a selection".) A dome's faces picked: roughed there, nowhere else.
#[test]
fn picked_faces_limit_the_roughing() {
    let plain = job(2.0, json!({}));
    let mesh = load_mesh(&plain, &dir()).unwrap().unwrap();
    let (regions, of) = marcam::geometry::face_regions(&mesh, 30.0);
    // a dome: the faces round its middle
    let dome = [-7.0, 0.0];
    let k = (0..mesh.triangles.len())
        .find(|&k| {
            mesh.triangles[k]
                .iter()
                .all(|p| (p[0] - dome[0]).hypot(p[1] - dome[1]) < 1.0 && p[2] > -2.0)
        })
        .unwrap();
    let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for (t, _) in mesh.triangles.iter().zip(&of).filter(|(_, &r)| r == of[k]) {
        for p in t {
            for a in 0..2 {
                (lo[a], hi[a]) = (lo[a].min(p[a]), hi[a].max(p[a]));
            }
        }
    }
    let cutters = |t: u32| {
        plain
            .tool(t)
            .and_then(|d| marcam::cutter_for(t, d.shape).ok())
    };
    for set in [
        json!({}),
        json!({"rest": true}),
        json!({"pattern": "one_way"}),
        json!({"pattern": "adaptive"}),
    ] {
        let mut s = set.clone();
        s["geometry"] = json!([{"kind": "faces", "model": "part", "ids": [regions[of[k]].id]}]);
        let j = job(2.0, s);
        let tps = plan_with_mesh(&j, Some(&mesh)).unwrap();
        let mut hm = marcam::sim3::Heightmap3::new(&j.stock_box.unwrap(), 0.2);
        let rapids: usize = tps.iter().map(|tp| hm.cut(tp, &cutters, 0.05).len()).sum();
        assert_eq!(rapids, 0, "{set}: rapids through stock");
        let mut cut = 0;
        // (the tool resting on a face's edge reaches its diameter past it)
        let d = 3.175 + 0.3;
        for jj in 0..hm.ny {
            for i in 0..hm.nx {
                let (x, y) = (
                    hm.x0 + (i as f64 + 0.5) * hm.cell,
                    hm.y0 + (jj as f64 + 0.5) * hm.cell,
                );
                if hm.z[jj * hm.nx + i] > -1e-6 {
                    continue;
                }
                cut += 1;
                assert!(
                    x > lo[0] - d && x < hi[0] + d && y > lo[1] - d && y < hi[1] + d,
                    "{set}: cut at {x:.2}, {y:.2}, the faces {lo:?} to {hi:?}"
                );
            }
        }
        assert!(cut > 200, "{set}: {cut} cells cut");
    }
}
