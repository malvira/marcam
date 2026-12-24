//! After a tool change (and its length probe) or a stop the machine may be anywhere. A 3-axis
//! rapid across then rises to the safe height first (never back down to the depth the program was
//! at), and a 3-axis feed move starts from a place the
//! program has written: up, across, back down, never a feed from wherever the machine was.

use marcam::machine::Machine;
use marcam::{post, Toolpath};
use serde_json::{json, Value};

fn nc(moves: Vec<Value>) -> Vec<String> {
    let tp: Toolpath = serde_json::from_value(json!({
        "name": "t", "title": "t", "tool": [1, "flat"], "notes": [], "reset_a": false,
        "safe_r": 15.0, "moves": moves
    }))
    .expect("toolpath");
    let nc = post(&tp, &Machine::makera_z1());
    let from = nc
        .lines()
        .position(|l| l.starts_with("M6") || l.contains("M6 "))
        .unwrap_or(0);
    nc.lines().skip(from).map(String::from).collect()
}

fn line(x: f64, y: f64, z: f64) -> Value {
    json!({"move": "line3", "x": x, "y": y, "z": z, "axis": [0.0, 0.0, 1.0], "feed": 200.0})
}

/// The first motion line after the last line that has `mark` in it.
fn after<'a>(nc: &'a [String], mark: &str) -> &'a [String] {
    let n = nc.iter().rposition(|l| l.contains(mark)).expect(mark);
    let k = nc[n..]
        .iter()
        .position(|l| l.starts_with("G0") || l.starts_with("G1"))
        .expect("a move");
    &nc[n + k..]
}

#[test]
fn a_rapid_across_after_a_tool_change_goes_to_a_height_first() {
    let nc = nc(vec![
        json!({"move": "tool_change", "tool": 1, "rpm": 10000}),
        json!({"move": "rapid3", "x": 10.0, "y": 5.0}),
        json!({"move": "rapid3", "z": 2.0}),
        line(10.0, 5.0, -1.0),
    ]);
    let m = after(&nc, "S10000");
    assert_eq!(m[0], "G0 Z15.000", "{nc:#?}");
    assert_eq!(m[1], "G0 X10.000 Y5.000", "{nc:#?}");
}

#[test]
fn a_second_tool_change_too_rises_to_the_safe_height() {
    let nc = nc(vec![
        json!({"move": "tool_change", "tool": 1, "rpm": 10000}),
        json!({"move": "rapid3", "z": 15.0}),
        json!({"move": "rapid3", "x": 10.0, "y": 5.0}),
        line(10.0, 5.0, -1.0),
        json!({"move": "rapid3", "z": 12.0}),
        json!({"move": "tool_change", "tool": 2, "rpm": 8000}),
        json!({"move": "rapid3", "x": 20.0}),
    ]);
    let m = after(&nc, "S8000");
    assert_eq!(m[0], "G0 Z15.000", "{nc:#?}");
    assert_eq!(m[1], "G0 X20.000 Y5.000", "{nc:#?}");
}

#[test]
fn a_rapid_across_after_a_stop_rises_never_goes_down_to_the_cut() {
    let nc = nc(vec![
        json!({"move": "tool_change", "tool": 1, "rpm": 10000}),
        json!({"move": "rapid3", "z": 15.0}),
        json!({"move": "rapid3", "x": 10.0, "y": 5.0}),
        line(10.0, 5.0, -1.0),
        json!({"move": "stop", "text": "clear the chips"}),
        json!({"move": "rapid3", "x": 30.0, "y": 5.0}),
    ]);
    let m = after(&nc, "M600");
    assert_eq!(m[0], "G0 Z15.000", "{nc:#?}");
    assert_eq!(m[1], "G0 X30.000 Y5.000", "{nc:#?}");
}

#[test]
fn a_rapid_across_after_a_tool_change_from_a_cut_rises_never_goes_down() {
    let nc = nc(vec![
        json!({"move": "tool_change", "tool": 1, "rpm": 10000}),
        json!({"move": "rapid3", "z": 15.0}),
        json!({"move": "rapid3", "x": 10.0, "y": 5.0}),
        line(10.0, 5.0, -1.0),
        json!({"move": "tool_change", "tool": 2, "rpm": 8000}),
        json!({"move": "rapid3", "x": 30.0, "y": 5.0}),
    ]);
    let m = after(&nc, "S8000");
    assert_eq!(m[0], "G0 Z15.000", "{nc:#?}");
    assert_eq!(m[1], "G0 X30.000 Y5.000", "{nc:#?}");
}

#[test]
fn a_feed_move_after_a_stop_starts_from_a_written_place() {
    let nc = nc(vec![
        json!({"move": "tool_change", "tool": 1, "rpm": 10000}),
        json!({"move": "rapid3", "z": 15.0}),
        json!({"move": "rapid3", "x": 10.0, "y": 5.0}),
        line(10.0, 5.0, -1.0),
        json!({"move": "stop", "text": "clear the chips"}),
        line(30.0, 5.0, -1.0),
    ]);
    let m = after(&nc, "M600");
    assert_eq!(
        &m[..4],
        [
            "G0 Z15.000",
            "G0 X10.000 Y5.000",
            "G0 Z-1.000",
            "G1 X30.000 Y5.000 Z-1.000 F200"
        ],
        "{nc:#?}"
    );
}

#[test]
fn a_feed_move_first_of_all_comes_down_from_the_safe_height() {
    let nc = nc(vec![
        json!({"move": "tool_change", "tool": 1, "rpm": 10000}),
        line(10.0, 5.0, -1.0),
    ]);
    let m = after(&nc, "S10000");
    assert_eq!(
        &m[..3],
        [
            "G0 Z15.000",
            "G0 X10.000 Y5.000",
            "G1 X10.000 Y5.000 Z-1.000 F200"
        ],
        "{nc:#?}"
    );
}

#[test]
fn a_program_that_writes_its_place_is_as_it_was() {
    let nc = nc(vec![
        json!({"move": "tool_change", "tool": 1, "rpm": 10000}),
        json!({"move": "rapid3", "z": 15.0}),
        json!({"move": "rapid3", "x": 10.0, "y": 5.0}),
        json!({"move": "rapid3", "z": 2.0}),
        line(10.0, 5.0, -1.0),
        line(30.0, 5.0, -1.0),
    ]);
    let m = after(&nc, "S10000");
    assert_eq!(
        &m[..5],
        [
            "G0 Z15.000",
            "G0 X10.000 Y5.000",
            "G0 Z2.000",
            "G1 X10.000 Y5.000 Z-1.000 F200",
            "G1 X30.000 Y5.000 Z-1.000 F200"
        ],
        "{nc:#?}"
    );
}
