//! (the small impeller's view sat still 4 to 5 s at each indexed angle and while its flowline
//! sampled the surface: no new line, the progress wheel where it was) a plan's long steps tell
//! how far they have got, after where the plan is: an indexed angle's part binned, its stock
//! cut and seen from there, a rotary flowline's surface sampled. Each from the start of its
//! share to its end, never back within an angle or an operation; nothing told of them once the
//! plan is over. Its own test binary: the phase hook is global.

use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

const HUB: &str = r#"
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
tool = "ball-3.175x22"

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
type = "rough3d"
tool = 1
index_a = 0.0
x_range = [-30.0, 0.0]
y_range = [-12.0, 12.0]
stepover = 1.25
sample = 0.4
step_down = 2.0
floor = 0.0
leave_z = 0.25
tolerance = 0.01
pattern = "adaptive"
index_count = 2
feed = 500.0
plunge_feed = 60.0

[[setups.operations]]
id = "op2"
type = "rotary_flowline"
tool = 1
x_range = [-30.0, 0.0]
stepover_mm = 1.0
sample_mm = 0.5
wall_height = 1.0
span = "floor"
tolerance = 0.01
min_radius = 0.0
feed = 500.0
plunge_feed = 60.0

[[setups.operations]]
id = "op3"
type = "rotary_flowline"
tool = 1
x_range = [-30.0, 0.0]
sides = "both"
stepover_mm = 1.0
sample_mm = 0.5
wall_height = 1.0
span = "floor"
tolerance = 0.01
min_radius = 0.0
feed = 500.0
plunge_feed = 60.0

[[setups.outputs]]
name = "hub"
title = "hub"
reset_a = false
operations = ["op1", "op2", "op3"]
"#;

static SAID: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

fn told(what: &str) {
    if !what.starts_with("[work ") {
        SAID.lock().unwrap().push(what.to_string());
    }
}

/// A told step: where the plan was, the step's name, how far into the operation (or angle).
fn step(s: &str) -> Option<(&str, &str, u32)> {
    let (base, last) = s.rsplit_once(" [")?;
    let (name, at) = last.strip_suffix("/1000]")?.rsplit_once(' ')?;
    if !base.contains("[op ") || name == "angle" {
        return None;
    }
    Some((base, name, at.parse().ok()?))
}

#[test]
fn long_steps_of_a_plan_tell_how_far_they_have_got() {
    marcam::set_phase_hook(told);
    let dir = root().join("tests/fixtures");
    let libs = marcam::profiles::builtin_libraries();
    let job = marcam::project::jobs_from_any_with(HUB, &libs, &|src| src.load(&dir).ok())
        .unwrap()
        .remove(0)
        .1;
    let mesh = marcam::load_mesh(&job, &dir).unwrap();
    let tps = marcam::plan_with_mesh(&job, mesh.as_ref()).unwrap();
    let said = std::mem::take(&mut *SAID.lock().unwrap());
    let steps: Vec<_> = said.iter().filter_map(|s| step(s)).collect();
    for name in ["part binned", "stock cut", "stock seen", "surface"] {
        assert!(
            steps.iter().any(|s| s.1 == name),
            "{name} told: {:?}",
            &said[..said.len().min(20)]
        );
    }
    // (within each angle, or operation: from where it began, never back, up to its share)
    let mut last: Option<(&str, u32)> = None;
    for &(base, name, at) in &steps {
        assert!(at <= 1000, "{base} [{name} {at}]");
        if let Some((b, a)) = last {
            if b == base {
                assert!(at >= a, "{base}: back from {a} to {at} ({name})");
            }
        }
        last = Some((base, at));
    }
    let angle = steps
        .iter()
        .filter(|s| s.0.contains("[angle 1/"))
        .map(|s| s.2)
        .collect::<Vec<_>>();
    assert!(
        angle.first() == Some(&0) && angle.iter().any(|&a| a >= 800) && angle.len() >= 10,
        "the first angle from 0 on through its stock: {angle:?}"
    );
    let surface = steps
        .iter()
        .filter(|s| s.1 == "surface")
        .map(|s| s.2)
        .collect::<Vec<_>>();
    assert!(
        surface.first() == Some(&0) && surface.len() >= 10 && surface.iter().all(|&a| a <= 280),
        "the flowline's surface sampled, within its share: {surface:?}"
    );
    // (the flowline over both sides: its surfaces, then its passes, from the start, never back)
    let both: Vec<_> = steps.iter().filter(|s| s.0.contains("[op 3/3]")).collect();
    for name in ["surface", "passes"] {
        assert!(
            both.iter().any(|s| s.1 == name),
            "{name} told over both sides"
        );
    }
    assert!(
        both.iter().filter(|s| s.1 == "surface").all(|s| s.2 <= 280),
        "both sides' surfaces within their share: {both:?}"
    );
    // (once the plan is over: its steps no more, a simulation's work only)
    marcam::simulate_job(&job, &tps, mesh.as_ref(), 0.4, 90, 0.1).unwrap();
    let after = std::mem::take(&mut *SAID.lock().unwrap());
    assert!(
        after.iter().all(|s| step(s).is_none()),
        "no step told after the plan: {:?}",
        &after[..after.len().min(5)]
    );
}
