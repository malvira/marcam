//! Corner rest finishing (survey item 33): after a 3.175 ball's parallel finish, a 1 mm ball's
//! rest finish where the big one could not reach, in rows (as before) and along the corners
//! (`rest_mode = "corner"`: loops round that region, the last a pencil pass). The corner rest
//! part (tests/fixtures/corner_rest: a pocket whose inside edges are filleted 0.6 mm) on a vise.

use marcam::sim3::{part_top, simulate3, Heightmap3};
use marcam::{cutter_for, limits_for, load_mesh, plan_with_mesh, post, verify_gcode, Job};
use std::path::PathBuf;

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/corner_rest")
}

fn job(mode: &str) -> Job {
    let text = format!(
        r#"
schema_version = "0.2"
name = "corner"
[[models]]
id = "part"
kind = "mesh"
file = "corner_rest.stl"
[[tools]]
number = 1
library = "makera-starter"
tool = "ball-metal-3.175x10"
[[tools]]
number = 2
library = "makera-starter"
tool = "ball-metal-1x3"
[[setups]]
id = "s"
name = "s"
machine = "makera-z1-4axis"
clearance = 5.0
part = ["part"]
spindle_rpm = 12000
[setups.stock]
shape = "box"
min = [0.0, 0.0, -10.0]
max = [60.0, 40.0, 0.0]
[setups.holding]
kind = "vise"
[[setups.operations]]
id = "f"
type = "raster3d"
tool = 1
x_range = [13.0, 47.0]
y_range = [8.0, 32.0]
stepover = 0.3
sample = 0.1
step_down = 1.0
floor = -4.5
feed = 1000.0
plunge_feed = 60.0
[[setups.operations]]
id = "r"
type = "raster3d"
tool = 2
x_range = [13.0, 47.0]
y_range = [8.0, 32.0]
stepover = 0.1
sample = 0.05
step_down = 1.0
floor = -4.5
rest_tool = 1
feed = 600.0
plunge_feed = 60.0
{mode}
[[setups.outputs]]
name = "out"
title = "out"
operations = ["f", "r"]
"#
    );
    let libs = marcam::profiles::builtin_libraries();
    let d = dir();
    marcam::project::jobs_from_any_with(&text, &libs, &|src| src.load(&d).ok())
        .unwrap()
        .remove(0)
        .1
}

/// The rest finish's time, and the most material left in the pocket over the part (0.05 mm
/// cells, away from its top edge).
fn run(mode: &str) -> (f64, f64) {
    let job = job(mode);
    let mesh = load_mesh(&job, &dir()).unwrap();
    let tps = plan_with_mesh(&job, mesh.as_ref()).unwrap();
    let m = marcam::profiles::builtin_machine("makera-z1-4axis").unwrap();
    let issues = verify_gcode(&post(&tps[0], &m.post), &limits_for(&tps[0], &m.post));
    assert!(issues.is_empty(), "{:?}", &issues[..issues.len().min(3)]);
    let t = marcam::estimate::estimate_toolpath(&tps[0], &m);
    let rest_s = t
        .ops
        .iter()
        .filter(|(id, _, _)| *id == 1)
        .map(|o| o.2)
        .sum::<f64>();
    let mut hm = Heightmap3::new(job.stock_box.as_ref().unwrap(), 0.05);
    let cutter = |n: u32| cutter_for(n, job.tool(n)?.shape).ok();
    let st = simulate3(&mut hm, &tps[0], &cutter, 0.02);
    assert!(st.rapid_hits.is_empty());
    let part = part_top(&hm, mesh.as_ref().unwrap());
    let mut worst: f64 = 0.0;
    for j in 0..hm.ny {
        for i in 0..hm.nx {
            let (x, y) = hm.centre(i, j);
            // inside the pocket, not at its rounded top edge, and a little in from its walls
            // (a cell straddling a vertical wall reads its full height)
            if x > 15.3 && x < 44.7 && y > 10.3 && y < 29.7 {
                if let Some(p) = part[j * hm.nx + i] {
                    worst = worst.max(hm.z[j * hm.nx + i] - p);
                }
            }
        }
    }
    (rest_s, worst)
}

#[test]
fn along_the_corners_leaves_no_more_and_takes_less_time() {
    let (t0, w0) = run("");
    let (t1, w1) = run("rest_mode = \"corner\"");
    eprintln!("rest finish {t0:.0} s -> {t1:.0} s; most left in the pocket {w0:.3} -> {w1:.3} mm");
    assert!(w1 <= w0 + 0.01, "{w0} {w1}");
    assert!(w1 < 0.1, "{w1}");
    assert!(t1 < t0, "{t0} {t1}");
}

#[test]
fn parallel_is_as_it_was() {
    let mesh = load_mesh(&job(""), &dir()).unwrap();
    let a = plan_with_mesh(&job(""), mesh.as_ref()).unwrap();
    let b = plan_with_mesh(&job("rest_mode = \"parallel\""), mesh.as_ref()).unwrap();
    assert_eq!(a[0].moves, b[0].moves);
}
