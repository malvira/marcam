//! The face-by-face report (survey item 11, `left3d::coverage`): the point-vector check on each
//! face after a plan, how far a 4-axis tool may lean at it, and the faces left for a rest
//! finish. On `tests/fixtures/leaning_fins` (fins leaning 30 degrees: their undersides no
//! 4-axis tool reaches). Not in `--fast`.

use marcam::{Job, Mesh};
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn make(ops: &str) -> (Job, Option<Mesh>) {
    let list: Vec<String> = ops
        .lines()
        .filter_map(|l| l.strip_prefix("id = "))
        .map(|s| s.to_string())
        .collect();
    let list = list.join(", ");
    let text = format!(
        r#"
schema_version = "0.2"
name = "cover"

[[models]]
id = "part"
name = "leaning_fins.stl"
kind = "mesh"
file = "leaning_fins/leaning_fins.stl"
axis = "x"
translate = [-30.0, 0.0, 0.0]

[[tools]]
number = 1
description = "2 mm ball"
kind = "ball"
diameter = 2.0
flute_length = 12.0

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
radius = 13.6
length = 34.0

[setups.holding]
kind = "rotary_chuck"
tailstock = false
{ops}
[[setups.outputs]]
name = "cover"
title = "cover"
reset_a = false
operations = [{list}]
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

const FINISH: &str = r#"
[[setups.operations]]
id = "op1"
type = "rotary_parallel"
pattern = "line"
tool = 1
x_range = [-28.0, -2.0]
stepover_mm = 0.6
feed = 600.0
plunge_feed = 60.0
"#;

/// Nothing cut: every face has the whole stock over it, none gouged.
#[test]
fn uncut_every_face_is_left_none_gouged() {
    let (job, mesh) = make(FINISH);
    let m = mesh.unwrap();
    let c = marcam::left3d::coverage(&job, &[], &m, &[], 0.1, 1.0, 0.3).unwrap();
    assert!(c.faces.len() >= 20);
    assert!(c.faces.iter().all(|f| f.gouge == 0.0 && f.over > 0.9));
}

/// The share of the points left over 0.05 mm, the faces no 4-axis tool reaches at all, those
/// it reaches somewhere.
fn shares(c: &marcam::left3d::Coverage) -> (f64, usize, usize) {
    let total: usize = c.faces.iter().map(|f| f.points).sum();
    let left: f64 = c.faces.iter().map(|f| f.over * f.points as f64).sum();
    let hidden = c.faces.iter().filter(|f| f.unreachable > 0.99).count();
    let open = c.faces.iter().filter(|f| f.lean_deg > 0.0).count();
    (left / total as f64, hidden, open)
}

/// A rotary finish over the axis: the report names the faces it left (the fins' sides and the
/// hub under them), where under the fins no 4-axis pass reaches, and the faces left for a rest
/// finish; a rest finish on those picks ("auto rest": a flowline on the blade sides, the tool off
/// the axis) leaves far less on them.
#[test]
fn the_report_names_what_is_left_and_a_rest_on_its_picks_leaves_less() {
    let (job, mesh) = make(FINISH);
    let m = mesh.unwrap();
    let tps = marcam::plan_with_mesh(&job, Some(&m)).unwrap();
    let t = std::time::Instant::now();
    let c = marcam::left3d::coverage(&job, &tps, &m, &[], 0.1, 1.0, 0.3).unwrap();
    let secs = t.elapsed().as_secs_f64();
    for f in &c.faces {
        eprintln!(
            "{} {} worst {:.3} over {:.1}% gouge {:.2} lean {:.0} none {:.1}%",
            f.id,
            f.points,
            f.worst,
            100.0 * f.over,
            f.gouge,
            f.lean_deg,
            100.0 * f.unreachable
        );
    }
    let (left, _, open) = shares(&c);
    eprintln!(
        "finish: left over 0.05 mm on {:.1}% of the points, {open} faces reachable; {secs:.1} s",
        100.0 * left
    );
    assert!(c.faces.iter().all(|f| f.gouge == 0.0), "a gouge");
    // (under the leaning fins a quarter of their faces' points no 4-axis tool reaches; the tops
    // all of theirs)
    let most = c.faces.iter().map(|f| f.unreachable).fold(0.0, f64::max);
    let least = c.faces.iter().map(|f| f.unreachable).fold(1.0, f64::min);
    assert!(most > 0.2 && least == 0.0, "{most} {least}");
    let rest = c.rest.clone().expect("faces left for a rest");
    // the rest finish on those picks: a flowline on both blade sides (the tool off the axis,
    // turned to face the walls)
    let ops = format!(
        "{FINISH}
[[setups.operations]]
id = \"op2\"
type = \"rotary_flowline\"
sides = \"both\"
tool = 1
x_range = [-28.0, -2.0]
stepover_mm = 0.3
sample_mm = 0.3
faces = [\"{rest}\"]
feed = 600.0
plunge_feed = 60.0
"
    );
    let (job2, _) = make(&ops);
    let tps2 = marcam::plan_with_mesh(&job2, Some(&m)).unwrap();
    let c2 = marcam::left3d::coverage(&job2, &tps2, &m, &[rest], 0.1, 1.0, 0.3).unwrap();
    let c1 = marcam::left3d::coverage(&job, &tps, &m, &[c.rest.clone().unwrap()], 0.1, 1.0, 0.3)
        .unwrap();
    eprintln!(
        "on the rest picks: finish {:.1}% left, then rest {:.1}%",
        100.0 * c1.faces[0].over,
        100.0 * c2.faces[0].over
    );
    assert!(c2.faces[0].over < 0.7 * c1.faces[0].over);
}
