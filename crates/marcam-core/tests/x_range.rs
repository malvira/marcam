//! An operation's X range off the part or the bar is refused, saying where each is; past the
//! part's end, with bar beyond it, a finish stops at the end rather than going down its face to
//! the axis (Mar's impeller: "T2: radial depth 11.025 mm exceeds usable flute length").

use marcam::{Error, Job, Mesh, Move, PROFILE_SEGMENTS};
use serde_json::{json, Value};

/// A hub 5 mm round from X -12 to -2 (its end faces flat discs to the axis) in a bar 11.125
/// round, 51.5 long.
fn part() -> Mesh {
    let prof = serde_json::from_value(json!({"points": [[-12.0, 5.0], [-2.0, 5.0]]})).unwrap();
    Mesh::revolve(&prof, PROFILE_SEGMENTS)
}

fn job(op: Value, flute: f64) -> Job {
    Job::from_json(
        &json!({
            "schema_version": "0.1", "name": "x_range",
            "stock": {"radius": 11.125, "length": 51.5}, "clearance": 3.0, "spindle_rpm": 12000,
            "part": {"mesh": {"file": "part.stl"}},
            "tools": [{"number": 2, "description": "2 ball", "kind": "ball", "diameter": 2.0, "flute_length": flute}],
            "programs": [{"name": "p", "title": "p", "operations": [op]}]
        })
        .to_string(),
    )
    .unwrap()
}

fn parallel(x: [f64; 2]) -> Value {
    json!({"type": "rotary_parallel", "tool": 2, "pattern": "circular", "x_range": x,
        "stepover_mm": 0.5, "sample_mm": 0.25, "sample_deg": 10.0, "leave_radial": 0.1,
        "leave_axial": 0.1, "min_radius": 0.0, "clean_walls": true, "feed": 375.0,
        "plunge_feed": 60.0})
}

fn flowline(x: [f64; 2]) -> Value {
    json!({"type": "rotary_flowline", "tool": 2, "x_range": x, "stepover_mm": 0.5,
        "sample_mm": 0.25, "wall_height": 1.0, "feed": 375.0, "plunge_feed": 60.0})
}

/// The lowest the path cuts, and the X it goes to.
fn path(op: Value) -> (f64, f64, f64, Vec<String>) {
    let tps = marcam::plan_with_mesh(&job(op, 12.0), Some(&part())).unwrap();
    let (mut r_min, mut lo, mut hi) = (f64::MAX, f64::MAX, f64::MIN);
    for m in &tps[0].moves {
        if let Move::Cut { x, r, .. } = m {
            r_min = r_min.min(*r);
            lo = lo.min(*x);
            hi = hi.max(*x);
        }
    }
    (r_min, lo, hi, tps[0].notes.clone())
}

fn error(op: Value) -> String {
    marcam::plan_with_mesh(&job(op, 12.0), Some(&part()))
        .unwrap_err()
        .to_string()
}

#[test]
fn a_range_off_the_part_says_where_it_is() {
    for op in [parallel([69.6, 59.6]), flowline([59.6, 69.6])] {
        let e = error(op);
        assert!(
            e.contains("its X range 59.6 to 69.6 is off the part, at -12 to -2"),
            "{e}"
        );
        assert!(e.starts_with("op 1 rotary_"), "{e}");
        assert!(!e.contains("flute"), "{e}");
    }
    // over the bar, but behind the part
    let e = error(parallel([-20.0, -30.0]));
    assert!(
        e.contains("its X range -30 to -20 is off the part, at -12 to -2"),
        "{e}"
    );
    // a roughing one not over the bar
    let e = error(
        json!({"type": "rough3d", "tool": 2, "x_range": [59.6, 69.6],
        "y_range": [-5.0, 5.0], "stepover": 1.0, "step_down": 1.0, "sample": 0.5, "floor": 0.0,
        "feed": 300.0, "plunge_feed": 60.0}),
    );
    assert!(e.contains("its X range 59.6 to 69.6 is off the"), "{e}");
}

#[test]
fn past_the_parts_ends_the_tool_stays_out_of_the_bar() {
    for (what, op) in [
        ("parallel", parallel([0.0, -16.0])),
        ("flowline", flowline([-16.0, 0.0])),
        ("finish", {
            let mut v = parallel([0.0, -16.0]);
            v["type"] = json!("rotary_finish");
            v
        }),
    ] {
        let (r_min, lo, hi, warnings) = path(op);
        // (half the ball past each end: the ball still on its edge)
        assert!(
            lo >= -12.5 - 1e-6 && hi <= -1.5 + 1e-6,
            "{what}: X {lo} to {hi}"
        );
        assert!(r_min > 4.8, "{what}: down to r {r_min}");
        assert!(
            warnings
                .iter()
                .any(|w| w.contains("past the part's end there is bar")),
            "{what}: {warnings:?}"
        );
    }
    // a range on the part as it is, and no warning
    let (r_min, lo, hi, warnings) = path(parallel([-2.0, -12.0]));
    assert!((lo + 12.0).abs() < 1e-6 && (hi + 2.0).abs() < 1e-6);
    assert!(r_min > 4.9, "{r_min}");
    assert!(
        !warnings.iter().any(|w| w.contains("X range")),
        "{warnings:?}"
    );
    // (a minimum radius keeps it out itself: the range as it is)
    let mut op = parallel([0.0, -16.0]);
    op["min_radius"] = json!(4.0);
    let (r_min, lo, ..) = path(op);
    assert!((lo + 16.0).abs() < 1e-6 && r_min >= 4.0, "{lo} {r_min}");
}

#[test]
fn the_flute_error_says_which_operation_and_where() {
    let e = marcam::plan_with_mesh(&job(parallel([-2.0, -12.0]), 6.0), Some(&part())).unwrap_err();
    assert!(matches!(
        e,
        Error::FluteTooShort {
            tool: 2,
            at: Some(_),
            ..
        }
    ));
    let e = e.to_string();
    assert!(
        e.starts_with("op 1 rotary_parallel: T2: radial depth") && e.contains("deepest at X -"),
        "{e}"
    );
}
