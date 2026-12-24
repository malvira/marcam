//! Roughness readout and Ra target (survey item 40): the estimate's parts, its inverse, and on
//! the roughness fixture (a plate with a low dome) a 3.175 ball finish at stepover 0.3 (as
//! before) against one set to Ra 0.5 um: the simulated scallop on the plate (0.01 mm cells)
//! against the estimate's.

use marcam::dropcutter::Cutter;
use marcam::roughness::{
    feed_mark, feed_per_tooth, roughness, scallop_for_ra, scallop_of, RA_PER_RZ,
};
use marcam::sim3::{simulate3, Heightmap3};
use marcam::{cutter_for, load_mesh, plan_with_mesh, Job};
use std::path::PathBuf;

const BALL: Cutter = Cutter::Ball { radius: 1.5875 };

#[test]
fn the_estimate_and_its_inverse() {
    // scallop of a 0.3 stepover: r - sqrt(r^2 - 0.15^2)
    let h = scallop_of(&BALL, 0.3).unwrap();
    let exact = 1.5875 - (1.5875f64.powi(2) - 0.0225).sqrt();
    assert!((h - exact).abs() < 2e-6, "{h} {exact}");
    // feed marks: 0.05 a tooth, fz^2/8R
    assert!((feed_mark(&BALL, 0.05) - 0.0025 / 12.7).abs() < 1e-12);
    let r = roughness(&BALL, 0.3, 0.05).unwrap();
    assert!((r.ra_um - RA_PER_RZ * r.rz_um).abs() < 1e-9);
    // Ra 0.5 um back to its stepover gives Ra 0.5 um
    let h = scallop_for_ra(&BALL, 0.5, 0.02).unwrap();
    let step = BALL.scallop_width(h).unwrap();
    let back = roughness(&BALL, step, 0.02).unwrap();
    assert!((back.ra_um - 0.5).abs() < 1e-6, "{back:?}");
    // a flat tool: none; feed marks rougher than the target: none
    assert!(roughness(&Cutter::Flat { radius: 1.5 }, 0.3, 0.05).is_none());
    assert!(scallop_for_ra(&BALL, 0.01, 0.2).is_none());
    assert_eq!(feed_per_tooth(1000.0, 10000.0), 0.05);
}

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/roughness")
}

fn job(extra: &str) -> Job {
    let text = format!(
        r#"
schema_version = "0.2"
name = "rough"
[[models]]
id = "part"
kind = "mesh"
file = "roughness.stl"
[[tools]]
number = 1
library = "makera-starter"
tool = "ball-metal-3.175x10"
[[setups]]
id = "s"
name = "s"
machine = "makera-z1-4axis"
clearance = 5.0
part = ["part"]
spindle_rpm = 12000
[setups.stock]
shape = "box"
min = [0.0, 0.0, -5.0]
max = [30.0, 30.0, 2.2]
[setups.holding]
kind = "vise"
[[setups.operations]]
id = "f"
type = "raster3d"
tool = 1
x_range = [0.0, 30.0]
y_range = [0.0, 30.0]
stepover = 0.3
sample = 0.05
step_down = 20.0
floor = -0.5
feed = 1000.0
plunge_feed = 60.0
{extra}
[[setups.outputs]]
name = "out"
title = "out"
operations = ["f"]
"#
    );
    let libs = marcam::profiles::builtin_libraries();
    let d = dir();
    marcam::project::jobs_from_any_with(&text, &libs, &|src| src.load(&d).ok())
        .unwrap()
        .remove(0)
        .1
}

/// The time (s), and the simulated scallop on the plate (its highest less its lowest, in a
/// patch away from the dome and the edges) against the estimate's.
fn run(extra: &str) -> (f64, f64, f64) {
    let job = job(extra);
    let mesh = load_mesh(&job, &dir()).unwrap();
    let tps = plan_with_mesh(&job, mesh.as_ref()).unwrap();
    let m = marcam::profiles::builtin_machine("makera-z1-4axis").unwrap();
    let t = marcam::estimate::estimate_toolpath(&tps[0], &m)
        .estimate
        .total_s;
    let mut hm = Heightmap3::new(job.stock_box.as_ref().unwrap(), 0.01);
    let cutter = |n: u32| cutter_for(n, job.tool(n)?.shape).ok();
    simulate3(&mut hm, &tps[0], &cutter, 0.01);
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for j in 0..hm.ny {
        for i in 0..hm.nx {
            let (x, y) = hm.centre(i, j);
            // (a corner of the plate: the dome's foot is 12.5 round its middle)
            if (1.0..4.0).contains(&x) && (1.0..4.0).contains(&y) {
                let z = hm.z[j * hm.nx + i];
                lo = lo.min(z);
                hi = hi.max(z);
            }
        }
    }
    let mut o = match &job.programs[0].operations[0] {
        marcam::job::Operation::Raster3d(o) => o.clone(),
        _ => unreachable!(),
    };
    let fz = feed_per_tooth(o.feed, 12000.0);
    if o.ra > 0.0 {
        o.scallop = scallop_for_ra(&BALL, o.ra, fz).unwrap();
    }
    let step = marcam::strategy::three_axis::raster_stepover(&o, &BALL);
    let est = scallop_of(&BALL, step).unwrap();
    (t, hi - lo, est)
}

#[test]
fn a_target_ra_sets_the_stepover_and_the_plate_shows_its_scallop() {
    let (t0, s0, e0) = run("");
    let (t1, s1, e1) = run("ra = 0.5");
    eprintln!(
        "stepover 0.3: {t0:.0} s, scallop simulated {:.2} um, estimated {:.2} um",
        s0 * 1e3,
        e0 * 1e3
    );
    eprintln!(
        "Ra 0.5 um: {t1:.0} s, scallop simulated {:.2} um, estimated {:.2} um",
        s1 * 1e3,
        e1 * 1e3
    );
    // (0.01 mm cells: within a few microns)
    assert!((s0 - e0).abs() < 0.003, "{s0} {e0}");
    assert!((s1 - e1).abs() < 0.003, "{s1} {e1}");
    assert!(e1 < e0 && t1 > t0);
}

#[test]
fn no_target_is_as_it_was() {
    let a = plan_with_mesh(&job(""), load_mesh(&job(""), &dir()).unwrap().as_ref()).unwrap();
    let b = plan_with_mesh(
        &job("ra = 0.0"),
        load_mesh(&job(""), &dir()).unwrap().as_ref(),
    )
    .unwrap();
    assert_eq!(a[0].moves, b[0].moves);
}
