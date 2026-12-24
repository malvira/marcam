//! Spiral, radial and morphed-spiral finishing (survey item 37): the round_finish dome (32 mm
//! across, 8 high, on a plate) finished with a 3.175 ball 0.3 apart, in rows (as before) and
//! with `pattern` "spiral", "radial" and "morph" over the same range, on a vise.

use marcam::sim3::{part_top, simulate3, Heightmap3};
use marcam::{cutter_for, limits_for, load_mesh, plan_with_mesh, post, verify_gcode, Job};
use std::path::PathBuf;

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/round_finish")
}

fn job(pattern: &str) -> Job {
    job_at(pattern, 0.3)
}

fn job_at(pattern: &str, stepover: f64) -> Job {
    let text = format!(
        r#"
schema_version = "0.2"
name = "round"
[[models]]
id = "part"
kind = "mesh"
file = "round_finish.stl"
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
max = [50.0, 50.0, 0.0]
[setups.holding]
kind = "vise"
[[setups.operations]]
id = "f"
type = "raster3d"
tool = 1
x_range = [7.0, 43.0]
y_range = [7.0, 43.0]
stepover = {stepover}
sample = 0.1
step_down = 20.0
floor = -8.5
feed = 1000.0
plunge_feed = 60.0
pattern = "{pattern}"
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

/// Time (s), and the material left over the dome (mean, most; 0.05 mm cells, away from its
/// foot), and the deepest gouge.
fn run(pattern: &str) -> (f64, f64, f64, f64) {
    run_at(pattern, 0.3)
}

fn run_at(pattern: &str, stepover: f64) -> (f64, f64, f64, f64) {
    let job = job_at(pattern, stepover);
    let mesh = load_mesh(&job, &dir()).unwrap();
    let tps = plan_with_mesh(&job, mesh.as_ref()).unwrap();
    let m = marcam::profiles::builtin_machine("makera-z1-4axis").unwrap();
    let issues = verify_gcode(&post(&tps[0], &m.post), &limits_for(&tps[0], &m.post));
    assert!(
        issues.is_empty(),
        "{pattern}: {:?}",
        &issues[..issues.len().min(3)]
    );
    let t = marcam::estimate::estimate_toolpath(&tps[0], &m)
        .estimate
        .total_s;
    let mut hm = Heightmap3::new(job.stock_box.as_ref().unwrap(), 0.05);
    let cutter = |n: u32| cutter_for(n, job.tool(n)?.shape).ok();
    let st = simulate3(&mut hm, &tps[0], &cutter, 0.02);
    assert!(st.rapid_hits.is_empty(), "{pattern}");
    let part = part_top(&hm, mesh.as_ref().unwrap());
    let (mut sum, mut n, mut most, mut gouge) = (0.0, 0usize, 0.0f64, 0.0f64);
    for j in 0..hm.ny {
        for i in 0..hm.nx {
            let (x, y) = hm.centre(i, j);
            if (x - 25.0).hypot(y - 25.0) < 14.0 {
                if let Some(p) = part[j * hm.nx + i] {
                    let e = hm.z[j * hm.nx + i] - p;
                    sum += e.max(0.0);
                    n += 1;
                    most = most.max(e);
                    gouge = gouge.max(-e);
                }
            }
        }
    }
    (t, sum / n as f64, most, gouge)
}

#[test]
fn round_patterns_finish_the_dome_without_gouging() {
    let (t0, m0, w0, g0) = run("zigzag");
    eprintln!("rows: {t0:.0} s, left mean {m0:.4} most {w0:.4} mm, gouge {g0:.4}");
    let mut means = Vec::new();
    for p in ["spiral", "radial", "morph"] {
        let (t, m, w, g) = run(p);
        eprintln!("{p}: {t:.0} s, left mean {m:.4} most {w:.4} mm, gouge {g:.4}");
        assert!(g < 0.01, "{p} gouges {g}");
        assert!(w < w0 + 0.01, "{p}: most left {w} vs rows {w0}");
        means.push(m);
    }
    // radial: the spokes closer than the stepover everywhere but the range's edge
    assert!(means[1] < m0, "radial mean {} vs rows {m0}", means[1]);
}

#[test]
fn rows_are_as_they_were() {
    let a = plan_with_mesh(
        &job("zigzag"),
        load_mesh(&job("zigzag"), &dir()).unwrap().as_ref(),
    )
    .unwrap();
    let text = serde_json::to_string(&job("zigzag")).unwrap();
    assert!(!text.contains("spiral"));
    assert!(!a[0].moves.is_empty());
}

/// (equal quality) rows close enough to leave what the radial spokes leave, and their time
#[test]
#[ignore]
fn rows_as_fine_as_radial() {
    for so in [0.2, 0.15, 0.12, 0.1] {
        let (t, m, w, g) = run_at("zigzag", so);
        eprintln!("rows {so}: {t:.0} s, left mean {m:.4} most {w:.4} mm, gouge {g:.4}");
    }
}
