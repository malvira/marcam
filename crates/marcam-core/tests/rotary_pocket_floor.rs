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

/// The groove of [`groove`] cleared with `leave` left: the tip's X extent at the floor (its
/// cuts at radius 7 plus the leave), the most left at each wall (the simulated bar, beside
/// it), and the deepest gouge.
fn walls(leave: f64) -> ([f64; 2], [f64; 2], f64) {
    let (job, _) = job(&format!(
        r#"x_range = [-28.0, -12.0]
a_range = [0.0, 360.0]
step_down = 1.0
stepover = 0.3
leave_radial = {leave}"#
    ));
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
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for m in &tps[0].moves {
        if let marcam::Move::Cut { x, r, .. } = *m {
            if (r - 7.0 - leave).abs() < 1e-3 {
                lo = lo.min(x);
                hi = hi.max(x);
            }
        }
    }
    let sim = marcam::simulate_job(&job, &tps, Some(&mesh), 0.05, 360, 0.05).unwrap();
    let g = sim.stock.grid;
    // (the most left over the floor between `a` and `b`, in the groove: the bar's radius, up to
    // the rim's, less the floor's; over the rim, with stock to leave, the levels step down as
    // anywhere)
    let left = |a: f64, b: f64| -> f64 {
        let mut most: f64 = 0.0;
        for i in 0..g.nx {
            if (a..=b).contains(&g.x(i)) {
                for j in 0..g.na {
                    most = most.max((sim.stock.r[i * g.na + j] as f64).min(10.0) - 7.0);
                }
            }
        }
        most
    };
    let gouge = marcam::gouge_check(&job, &tps, Some(&mesh))
        .unwrap()
        .iter()
        .map(|r| r.max_depth)
        .fold(0.0, f64::max);
    (
        [lo, hi],
        [left(-27.9 + leave, -26.0), left(-14.0, -12.1 - leave)],
        gouge,
    )
}

// (the survey's seam groove, until 2026-12-12: the clearing kept the tip within X -26.016 to
// -14.109 at every level, the tool's side 0.40 and 0.52 mm off the walls, and that strip of
// each wall was left the groove's whole depth)
#[test]
fn a_groove_is_cleared_out_to_its_walls() {
    let r = 3.175 / 2.0;
    let (x, left, gouge) = walls(0.0);
    assert!(
        (x[0] - (-28.0 + r)).abs() < 0.01,
        "tip from X{} (the wall at -28)",
        x[0]
    );
    assert!(
        (x[1] - (-12.0 - r)).abs() < 0.01,
        "tip to X{} (the wall at -12)",
        x[1]
    );
    assert!(
        left[0] < 0.02 && left[1] < 0.02,
        "left beside the walls: {left:?}"
    );
    assert!(gouge < 0.01, "gouge {gouge}");
    // with stock to leave: off the walls by it too (left on them), never into them
    let (x, left, gouge) = walls(0.3);
    // (and from 0.1 mm past what is left on the walls: no more than it on the floor)
    assert!(
        (x[0] - (-28.0 + r + 0.3)).abs() < 0.02,
        "tip from X{} (0.3 off the wall)",
        x[0]
    );
    assert!(
        (x[1] - (-12.0 - r - 0.3)).abs() < 0.02,
        "tip to X{} (0.3 off the wall)",
        x[1]
    );
    assert!(
        left[0] < 0.35 && left[1] < 0.35,
        "left beside the walls: {left:?}"
    );
    assert!(gouge < 0.01, "gouge {gouge}");
}
