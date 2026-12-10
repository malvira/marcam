//! Flat areas (survey item 29): 3D roughing and waterline with a level at each flat's height,
//! and the waterline's flat finish, against the levels as they were. The flats part
//! (tests/fixtures/flats: the top at -0.7, a pocket floor at -3.4, a shelf at -2.3 with a
//! pocket to -5.6) on a vise, a 3.175 flat, levels 1 mm apart: none of the flats on a level.

use marcam::sim3::{simulate3, Heightmap3};
use marcam::{cutter_for, limits_for, load_mesh, plan_with_mesh, post, verify_gcode, Job};
use std::path::PathBuf;

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/flats")
}

/// The project with the roughing (`rough`: its extra fields) and, if `finish` is some, the
/// waterline after it (its extra fields).
fn job(rough: &str, finish: Option<&str>) -> Job {
    let mut ops = format!(
        r#"
[[setups.operations]]
id = "r"
type = "rough3d"
tool = 1
x_range = [0.0, 60.0]
y_range = [0.0, 40.0]
pattern = "adaptive"
stepover = 1.0
sample = 0.2
step_down = 1.0
floor = -6.0
leave_z = 0.2
leave_xy = 0.2
feed = 1000.0
plunge_feed = 60.0
{rough}
"#
    );
    let mut ids = vec!["\"r\""];
    if let Some(f) = finish {
        ops += &format!(
            r#"
[[setups.operations]]
id = "w"
type = "waterline"
tool = 1
x_range = [0.0, 60.0]
y_range = [0.0, 40.0]
sample = 0.1
step_down = 0.5
floor = -6.0
min_slope = 30.0
feed = 800.0
plunge_feed = 60.0
{f}
"#
        );
        ids.push("\"w\"");
    }
    let text = format!(
        r#"
schema_version = "0.2"
name = "flats"
[[models]]
id = "part"
kind = "mesh"
file = "flats.stl"
[[tools]]
number = 1
library = "makera-starter"
tool = "spiral-o-metal-3.175x12"
[[setups]]
id = "s"
name = "s"
machine = "makera-z1-4axis"
clearance = 5.0
part = ["part"]
spindle_rpm = 12000
[setups.stock]
shape = "box"
min = [0.0, 0.0, -12.0]
max = [60.0, 40.0, 0.0]
[setups.holding]
kind = "vise"
{ops}
[[setups.outputs]]
name = "out"
title = "out"
operations = [{}]
"#,
        ids.join(", ")
    );
    let libs = marcam::profiles::builtin_libraries();
    let d = dir();
    marcam::project::jobs_from_any_with(&text, &libs, &|src| src.load(&d).ok())
        .unwrap()
        .remove(0)
        .1
}

/// Planned, posted (clean), simulated: the stock left, the time and the rapids through the
/// stock in the toolpath. (A waterline comes down by rapid to half a millimetre above its level:
/// once into the wall stock the roughing left beside the shelf's pocket, as before; the post
/// stops that descent above the stock and feeds the rest, with a warning. The flat finish adds
/// none.)
fn run(job: &Job) -> (Heightmap3, f64, usize) {
    let mesh = load_mesh(job, &dir()).unwrap();
    let tps = plan_with_mesh(job, mesh.as_ref()).unwrap();
    let m = marcam::profiles::builtin_machine("makera-z1-4axis").unwrap();
    let text = post(&tps[0], &m.post);
    let issues = verify_gcode(&text, &limits_for(&tps[0], &m.post));
    assert!(issues.is_empty(), "{:?}", &issues[..issues.len().min(3)]);
    let mut hm = Heightmap3::new(job.stock_box.as_ref().unwrap(), 0.1);
    let cutter = |n: u32| cutter_for(n, job.tool(n)?.shape).ok();
    let st = simulate3(&mut hm, &tps[0], &cutter, 0.05);

    let secs = marcam::estimate::estimate_toolpath(&tps[0], &m)
        .estimate
        .total_s;
    (hm, secs, st.rapid_hits.len())
}

/// The flats (their height; a box well inside each, 1 mm off its walls).
const FLATS: [(f64, [f64; 4]); 4] = [
    (-0.7, [2.0, 2.0, 6.0, 38.0]),
    (-3.4, [10.0, 14.0, 26.0, 26.0]),
    (-2.3, [36.0, 8.0, 52.0, 12.0]),
    (-5.6, [41.0, 16.0, 46.0, 24.0]),
];

/// On each flat: the most and the least stock left above it.
fn left(hm: &Heightmap3) -> Vec<(f64, f64)> {
    FLATS
        .iter()
        .map(|&(z, b)| {
            let (mut hi, mut lo) = (f64::NEG_INFINITY, f64::INFINITY);
            for j in 0..hm.ny {
                for i in 0..hm.nx {
                    let (x, y) = (
                        hm.x0 + (i as f64 + 0.5) * hm.cell,
                        hm.y0 + (j as f64 + 0.5) * hm.cell,
                    );
                    if x > b[0] && x < b[2] && y > b[1] && y < b[3] {
                        let d = hm.z[j * hm.nx + i] - z;
                        hi = hi.max(d);
                        lo = lo.min(d);
                    }
                }
            }
            (hi, lo)
        })
        .collect()
}

#[test]
fn roughing_with_flat_levels_leaves_only_its_stock_on_every_flat() {
    let (old, t0, h0) = run(&job("", None));
    let (new, t1, h1) = run(&job("flat_levels = true", None));
    assert_eq!((h0, h1), (0, 0), "a rapid through the stock");
    let (lo, ln) = (left(&old), left(&new));
    eprintln!("roughing: {t0:.0} s -> {t1:.0} s; left on the flats {lo:.2?} -> {ln:.2?}");
    // as it was: a flat between levels keeps up to a step-down more than its stock
    assert!(lo.iter().any(|&(hi, _)| hi > 0.45));
    for &(hi, low) in &ln {
        assert!(hi < 0.2 + 0.03 && low > 0.2 - 0.03, "{ln:?}");
    }
}

#[test]
fn waterline_with_flat_finish_finishes_the_flats_to_their_height() {
    let (old, t0, h0) = run(&job("flat_levels = true", Some("")));
    let (new, t1, h1) = run(&job(
        "flat_levels = true",
        Some("flat_levels = true\nflat_finish = true"),
    ));
    assert!(h1 <= h0, "rapids through the stock {h0} -> {h1}");
    let (lo, ln) = (left(&old), left(&new));
    eprintln!("finishing: {t0:.0} s -> {t1:.0} s; left on the flats {lo:.2?} -> {ln:.2?}");
    assert!(lo.iter().all(|&(hi, _)| hi > 0.15));
    for &(hi, low) in &ln {
        assert!(hi < 0.01 && low > -0.01, "{ln:?}");
    }
}

/// None set: the moves as they were.
#[test]
fn off_is_as_it_was() {
    let mesh = load_mesh(&job("", Some("")), &dir()).unwrap();
    let a = plan_with_mesh(&job("", Some("")), mesh.as_ref()).unwrap();
    let b = plan_with_mesh(
        &job("flat_levels = false", Some("flat_finish = false")),
        mesh.as_ref(),
    )
    .unwrap();
    assert_eq!(a[0].moves, b[0].moves);
}
