//! Automatic raster angle (survey item 38): the auto_angle ridge (45 degree flanks, its length
//! at 30 degrees) finished with a 3.175 ball 0.4 apart, passes at 0 degrees (as before: they
//! run slantwise along the flanks) and `angle_mode = "auto"` (up and down them, 120 degrees).

use marcam::sim3::{part_top, simulate3, Heightmap3};
use marcam::strategy::three_axis::auto_raster_angle;
use marcam::{cutter_for, limits_for, load_mesh, plan_with_mesh, post, verify_gcode, Job};
use std::path::PathBuf;

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/auto_angle")
}

fn job(extra: &str) -> Job {
    // (`stepover = ..` in `extra` replaces the 0.4)
    let step = if extra.contains("stepover") {
        ""
    } else {
        "stepover = 0.4"
    };
    let text = format!(
        r#"
schema_version = "0.2"
name = "auto"
[[models]]
id = "part"
kind = "mesh"
file = "auto_angle.stl"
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
min = [0.0, 0.0, -12.0]
max = [60.0, 60.0, 0.0]
[setups.holding]
kind = "vise"
[[setups.operations]]
id = "f"
type = "raster3d"
tool = 1
x_range = [5.0, 55.0]
y_range = [5.0, 55.0]
{step}
sample = 0.1
step_down = 20.0
floor = -8.5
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

/// Time (s) and the most material left on the ridge's flanks (0.05 mm cells, away from its
/// crest, foot and ends).
fn run(extra: &str) -> (f64, f64) {
    let job = job(extra);
    let mesh = load_mesh(&job, &dir()).unwrap();
    let tps = plan_with_mesh(&job, mesh.as_ref()).unwrap();
    let m = marcam::profiles::builtin_machine("makera-z1-4axis").unwrap();
    let issues = verify_gcode(&post(&tps[0], &m.post), &limits_for(&tps[0], &m.post));
    assert!(issues.is_empty(), "{:?}", &issues[..issues.len().min(3)]);
    let t = marcam::estimate::estimate_toolpath(&tps[0], &m)
        .estimate
        .total_s;
    let mut hm = Heightmap3::new(job.stock_box.as_ref().unwrap(), 0.05);
    let cutter = |n: u32| cutter_for(n, job.tool(n)?.shape).ok();
    let st = simulate3(&mut hm, &tps[0], &cutter, 0.02);
    assert!(st.rapid_hits.is_empty());
    let part = part_top(&hm, mesh.as_ref().unwrap());
    let (s, c) = 30f64.to_radians().sin_cos();
    let mut most: f64 = 0.0;
    for j in 0..hm.ny {
        for i in 0..hm.nx {
            let (x, y) = hm.centre(i, j);
            // along and across the ridge
            let (u, v) = (
                (x - 30.0) * c + (y - 30.0) * s,
                -(x - 30.0) * s + (y - 30.0) * c,
            );
            if u.abs() < 15.0 && v.abs() > 2.0 && v.abs() < 6.0 {
                if let Some(p) = part[j * hm.nx + i] {
                    most = most.max(hm.z[j * hm.nx + i] - p);
                }
            }
        }
    }
    (t, most)
}

#[test]
fn auto_crosses_the_flanks_and_leaves_less_on_them() {
    let (t0, w0) = run("");
    let (t1, w1) = run("angle_mode = \"auto\"");
    eprintln!(
        "angle 0: {t0:.0} s, most left on the flanks {w0:.4} mm; auto: {t1:.0} s, {w1:.4} mm"
    );
    assert!(w1 < 0.8 * w0, "{w0} {w1}");
}

#[test]
fn the_angle_found_is_up_the_slope_or_by_the_grain() {
    let job = job("");
    let mesh = load_mesh(&job, &dir()).unwrap().unwrap();
    let a = auto_raster_angle(&mesh.triangles, [5.0, 55.0], [5.0, 55.0], None).unwrap();
    eprintln!("auto {a:.2} deg");
    assert!((a - 120.0).abs() < 1.0, "{a}");
    // grain along X: across it (90) is nearer 120 than along it (0)
    assert_eq!(
        auto_raster_angle(&mesh.triangles, [5.0, 55.0], [5.0, 55.0], Some(0.0)),
        Some(90.0)
    );
    // grain at 150: along it (150) is nearer than across it (60)
    assert_eq!(
        auto_raster_angle(&mesh.triangles, [5.0, 55.0], [5.0, 55.0], Some(150.0)),
        Some(150.0)
    );
    // a range with no slope: none
    assert_eq!(
        auto_raster_angle(&mesh.triangles, [0.5, 3.0], [0.5, 3.0], None),
        None
    );
}

#[test]
fn fixed_is_as_it_was() {
    let a = run("");
    let b = run("angle_mode = \"fixed\"");
    assert_eq!(a, b);
}

/// (equal quality) passes at 0 degrees close enough to leave what auto leaves, and their time
#[test]
#[ignore]
fn rows_at_0_as_fine_as_auto() {
    for so in [0.35, 0.3, 0.25] {
        let (t, w) = run(&format!("stepover = {so}"));
        eprintln!("angle 0, stepover {so}: {t:.0} s, most left on the flanks {w:.4} mm");
    }
}
