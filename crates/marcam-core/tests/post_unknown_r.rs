//! After a tool change (and its length probe) or a stop the machine may be anywhere. A rotary
//! rapid across (X, no radius) then rises to the safe radius first (never back down to the
//! radius the program was last at, which may be a cut radius).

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

fn cut_at_3() -> Vec<Value> {
    vec![
        json!({"move": "tool_change", "tool": 1, "rpm": 10000}),
        json!({"move": "rapid", "r": 15.0}),
        json!({"move": "rapid", "x": -5.0, "a": 0.0}),
        json!({"move": "rapid", "r": 3.5}),
        json!({"move": "cut", "x": -5.0, "r": 3.0, "a": 10.0, "feed": 200.0, "plunge_cap": 100.0}),
    ]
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
fn a_rapid_across_after_a_stop_rises_never_goes_down_to_the_cut() {
    let mut m = cut_at_3();
    m.push(json!({"move": "stop", "text": "clear the chips"}));
    m.push(json!({"move": "rapid", "x": -20.0}));
    let nc = nc(m);
    let m = after(&nc, "M600");
    assert_eq!(m[0], "G0 Z15.000", "{nc:#?}");
    assert!(
        m[1].starts_with("G0") && m[1].contains("X-20.000"),
        "{nc:#?}"
    );
}

#[test]
fn a_rapid_across_after_a_tool_change_from_a_cut_rises_never_goes_down() {
    let mut m = cut_at_3();
    m.push(json!({"move": "tool_change", "tool": 2, "rpm": 8000}));
    m.push(json!({"move": "rapid", "x": -20.0}));
    let nc = nc(m);
    let m = after(&nc, "S8000");
    assert_eq!(m[0], "G0 Z15.000", "{nc:#?}");
    assert!(
        m[1].starts_with("G0") && m[1].contains("X-20.000"),
        "{nc:#?}"
    );
}

#[test]
fn a_rapid_across_after_a_stop_from_above_the_safe_radius_stays_there() {
    let nc = nc(vec![
        json!({"move": "tool_change", "tool": 1, "rpm": 10000}),
        json!({"move": "rapid", "r": 18.0}),
        json!({"move": "stop", "text": "clear the chips"}),
        json!({"move": "rapid", "x": -20.0}),
    ]);
    let m = after(&nc, "M600");
    assert_eq!(m[0], "G0 Z18.000", "{nc:#?}");
}
