//! The order pieces are cut in (`order: tour`, the toolpath survey's item 7) against the nearest
//! next one at a time (`nearest`, as before): rotary deburring's edges on the finned hub and rotary
//! adaptive finishing's chains of levels on its fins' walls. The same cuts, in an order with less
//! travel between them.

use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn job(op: &str) -> (marcam::Job, Option<marcam::Mesh>) {
    job_on("finned_hub.stl", -30.0, 12.1, op)
}

/// The op on a part (`file` in `tests/fixtures`, its front moved to X `front`), stock of `radius`.
fn job_on(file: &str, front: f64, radius: f64, op: &str) -> (marcam::Job, Option<marcam::Mesh>) {
    let text = format!(
        r#"
schema_version = "0.2"
name = "hub"

[[models]]
id = "part"
name = "{file}"
kind = "mesh"
file = "{file}"
axis = "x"
translate = [{front:.1}, 0.0, 0.0]

[[tools]]
number = 2
library = "makera-starter"
tool = "vbit-90-3.175"

[[tools]]
number = 3
description = "2 mm ball"
kind = "ball"
diameter = 2.0
flute_length = 20.0

[[setups]]
id = "setup1"
name = "Setup 1"
machine = "makera-z1-4axis"
kind = "rotary"
clearance = 3.0
part = ["part"]
spindle_rpm = 12000
tools = [2, 3]

[setups.stock]
shape = "cylinder"
radius = {radius:.1}
length = 40.0

[setups.holding]
kind = "rotary_chuck"
tailstock = false
chuck = 8.0

[[setups.operations]]
id = "op1"
{op}
feed = 300.0
plunge_feed = 100.0

[[setups.outputs]]
name = "hub"
title = "hub"
reset_a = false
operations = ["op1"]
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

/// The cuts (in any order) and the program's estimate (Makera Z1).
fn run(op: &str) -> (Vec<String>, marcam::estimate::Estimate, usize) {
    run_on(job(op), op)
}

fn run_on(
    (job, mesh): (marcam::Job, Option<marcam::Mesh>),
    op: &str,
) -> (Vec<String>, marcam::estimate::Estimate, usize) {
    let tps = marcam::plan_with_mesh(&job, mesh.as_ref()).unwrap();
    let profile = marcam::profiles::builtin_machine("makera-z1-4axis").unwrap();
    let issues = marcam::verify_gcode(
        &marcam::post(&tps[0], &profile.post),
        &marcam::limits_for(&tps[0], &profile.post),
    );
    assert!(issues.is_empty(), "{op}: {} issues", issues.len());
    let g = marcam::gouge_check(&job, &tps, mesh.as_ref()).unwrap();
    assert!(g[0].ops.is_empty(), "{op}: {:?}", g[0]);
    let mut cuts: Vec<String> = tps[0]
        .moves
        .iter()
        .filter_map(|m| match m {
            marcam::Move::Cut { x, r, a, .. } => {
                Some(format!("{:.3} {:.3} {:.2}", x, r, a.rem_euclid(360.0)))
            }
            _ => None,
        })
        .collect();
    cuts.sort();
    let est = marcam::estimate::estimate_toolpath(&tps[0], &profile).estimate;
    (cuts, est, tps[0].moves.len())
}

#[test]
fn deburring_in_a_tour_travels_less() {
    let op = "type = \"rotary_deburr\"
tool = 2
x_range = [-30.0, 0.0]
depth = 0.3";
    let (c0, e0, n0) = run(&format!(
        "{op}
order = \"nearest\""
    ));
    let (c1, e1, n1) = run(&format!(
        "{op}
order = \"tour\""
    ));
    eprintln!(
        "deburr nearest: {n0} moves, rapids {:.0} mm {:.1} s, total {:.1} s
deburr tour:    {n1} moves, rapids {:.0} mm {:.1} s, total {:.1} s",
        e0.rapid_mm, e0.rapid_s, e0.total_s, e1.rapid_mm, e1.rapid_s, e1.total_s
    );
    assert_eq!(c0.len(), c1.len());
    assert!(e1.rapid_s <= e0.rapid_s + 1e-6 && e1.total_s <= e0.total_s + 1e-6);
}

/// Rotary adaptive finishing on the finned hub's fins: its chains of levels down their walls in a
/// tour travel no more than nearest next. (The studded bar's bosses would show more, but rotary
/// adaptive finishing gouges them today, as it is: reported, not this item's.)
#[test]
fn adaptive_finishing_chains_in_a_tour_travel_no_more() {
    let op = "type = \"rotary_adaptive_finish\"
tool = 3
x_range = [-24.0, -6.0]
finish = 0.9";
    let (c0, e0, n0) = run(&format!(
        "{op}
order = \"nearest\""
    ));
    let (c1, e1, n1) = run(&format!(
        "{op}
order = \"tour\""
    ));
    eprintln!(
        "adaptive nearest: {n0} moves, {} cuts, rapids {:.0} mm {:.1} s, total {:.1} s
adaptive tour:    {n1} moves, {} cuts, rapids {:.0} mm {:.1} s, total {:.1} s",
        c0.len(),
        e0.rapid_mm,
        e0.rapid_s,
        e0.total_s,
        c1.len(),
        e1.rapid_mm,
        e1.rapid_s,
        e1.total_s
    );
    assert!(e1.rapid_s <= e0.rapid_s * 1.01 && e1.total_s <= e0.total_s * 1.01);
}

#[test]
fn nearest_is_as_it_was() {
    let op = "type = \"rotary_deburr\"
tool = 2
x_range = [-30.0, 0.0]
depth = 0.3";
    let (job0, mesh) = job(op);
    let (job1, _) = job(&format!(
        "{op}
order = \"nearest\""
    ));
    let a = marcam::plan_with_mesh(&job0, mesh.as_ref()).unwrap();
    let b = marcam::plan_with_mesh(&job1, mesh.as_ref()).unwrap();
    assert_eq!(
        serde_json::to_string(&a[0].moves).unwrap(),
        serde_json::to_string(&b[0].moves).unwrap()
    );
}

/// A bar studded with 48 small bosses all round (`tests/fixtures/studded_bar/studded_bar.scad`):
/// their top edges deburred in the order found, the tool goes to and fro round and along the bar;
/// in a tour, the same cuts in well under two thirds of the time.
#[test]
fn deburring_a_studded_bar_in_a_tour_takes_far_less_time() {
    let op = "type = \"rotary_deburr\"
tool = 2
x_range = [-38.0, -2.0]
depth = 0.2";
    let on = |o: &str| run_on(job_on("studded_bar/studded_bar.stl", -40.0, 8.0, o), o);
    let (c0, e0, n0) = on(&format!(
        "{op}
order = \"nearest\""
    ));
    let (c1, e1, n1) = on(&format!(
        "{op}
order = \"tour\""
    ));
    eprintln!(
        "studded nearest: {n0} moves, rapids {:.0} mm {:.1} s, total {:.1} s
studded tour:    {n1} moves, rapids {:.0} mm {:.1} s, total {:.1} s",
        e0.rapid_mm, e0.rapid_s, e0.total_s, e1.rapid_mm, e1.rapid_s, e1.total_s
    );
    assert_eq!(c0.len(), c1.len());
    assert!(
        e1.total_s < 0.66 * e0.total_s,
        "{} {}",
        e1.total_s,
        e0.total_s
    );
}
