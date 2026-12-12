//! Rotary pocket roughing down to a faceted floor (v4.8.8, the toolpath survey's seam part: a
//! groove's floor left a whole step-down high). Its levels, and what it leaves on the floor.

use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn job(op: &str) -> (marcam::Job, Option<marcam::Mesh>) {
    job_with(op, "", r#"["op1"]"#)
}

fn job_with(op: &str, extra: &str, ops: &str) -> (marcam::Job, Option<marcam::Mesh>) {
    let text = format!(
        r#"
schema_version = "0.2"
name = "hub"

[[models]]
id = "part"
name = "finned_hub.stl"
kind = "mesh"
file = "finned_hub.stl"
axis = "x"
translate = [-30.0, 0.0, 0.0]

[[tools]]
number = 1
library = "makera-starter"
tool = "spiral-o-metal-3.175x12"

[[setups]]
id = "setup1"
name = "Setup 1"
machine = "makera-z1-4axis"
kind = "rotary"
clearance = 3.0
part = ["part"]
spindle_rpm = 12000
tools = [1]

[setups.stock]
shape = "cylinder"
radius = 14.0
length = 40.0

[setups.holding]
kind = "rotary_chuck"
tailstock = false
chuck = 8.0

[[setups.operations]]
id = "op1"
type = "rotary_pocket"
tool = 1
{op}
feed = 500.0
plunge_feed = 150.0

{extra}

[[setups.outputs]]
name = "hub"
title = "hub"
reset_a = false
operations = {ops}
"#
    );
    let dir = root().join("tests/fixtures");
    let libs = marcam::profiles::builtin_libraries();
    let job = marcam::project::jobs_from_any_with(&text, &libs, &|src| src.load(&dir).ok())
        .unwrap()
        .remove(0)
        .1;
    let mesh = marcam::load_mesh(&job, &dir).unwrap();
    (job, mesh)
}

/// (v4.8.8: the survey's seam part, its groove's floor left a whole step-down high) a bar of
/// radius 10 with a groove to radius 7 from X-28 to X-12, meshed as OpenSCAD's `$fn = 180`
/// meshes it (the floor 6.999 between its facets' corners at 7), in a bar of `stock_r`:
/// the pocket's cut radii (its levels) and the material it leaves on the groove's floor.
fn groove(stock_r: f64) -> (Vec<f64>, f64) {
    let (mut job, _) = job(r#"x_range = [-28.0, -12.0]
a_range = [0.0, 360.0]
step_down = 1.0
stepover = 0.3"#);
    job.stock.radius = stock_r;
    let profile = marcam::job::Profile {
        points: vec![
            [-40.0, 10.0],
            [-28.0, 10.0],
            [-28.0, 7.0],
            [-12.0, 7.0],
            [-12.0, 10.0],
            [0.0, 10.0],
        ],
        beyond_front: None,
    };
    let mesh = marcam::Mesh::revolve(&profile, 180);
    let tps = marcam::plan_with_mesh(&job, Some(&mesh)).unwrap();
    // (the levels: the radii many cuts run at; the ways in, ramps and helices, pass through)
    let mut at: Vec<(f64, usize)> = Vec::new();
    for m in &tps[0].moves {
        if let marcam::Move::Cut { r, .. } = *m {
            match at.iter_mut().find(|l| (l.0 - r).abs() < 1e-6) {
                Some(l) => l.1 += 1,
                None => at.push((r, 1)),
            }
        }
    }
    let mut levels: Vec<f64> = at.iter().filter(|l| l.1 >= 50).map(|l| l.0).collect();
    levels.sort_by(|a, b| b.total_cmp(a));
    // what is left on the floor: the simulated stock over the groove, away from its walls
    let sim = marcam::simulate_job(&job, &tps, Some(&mesh), 0.1, 360, 0.05).unwrap();
    let g = sim.stock.grid;
    let mut left = Vec::new();
    for i in 0..g.nx {
        let x = g.x(i);
        if (-25.0..=-15.0).contains(&x) {
            for j in 0..g.na {
                left.push(sim.stock.r[i * g.na + j] as f64 - 7.0);
            }
        }
    }
    left.sort_by(f64::total_cmp);
    (levels, left[left.len() / 2])
}

#[test]
fn a_faceted_floor_whole_steps_under_the_stock_is_cut() {
    // 3 steps of 1 from 10 to 7: 9, 8 and the floor (v4.8.8: 9 and 8, the floor left 1 mm high)
    let (levels, left) = groove(10.0);
    assert_eq!(levels.len(), 3, "{levels:?}");
    assert!((levels[2] - 7.0).abs() < 1e-3, "{levels:?}");
    assert!(
        left < 0.01,
        "{left} mm left on the floor, levels {levels:?}"
    );
    // not whole steps: 9.5, 8.5, 7.5 and the floor (before: the floor left half a step high)
    let (levels, left) = groove(10.5);
    assert_eq!(levels.len(), 4, "{levels:?}");
    assert!((levels[3] - 7.0).abs() < 1e-3, "{levels:?}");
    assert!(
        left < 0.01,
        "{left} mm left on the floor, levels {levels:?}"
    );
}
