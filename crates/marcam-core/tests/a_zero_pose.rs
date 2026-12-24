//! A work zero on a probe feature (`a_origin`) writes every A word from A0 there: the poses'
//! too (they were written from the machine's A, so a pose after rotary moves turned A by the
//! whole origin at feed).

use marcam::machine::Machine;
use marcam::{post, Toolpath};
use serde_json::json;

fn tp(a_origin: Option<f64>) -> Toolpath {
    let mut post = json!({});
    if let Some(a) = a_origin {
        post["a_origin"] = json!(a);
    }
    serde_json::from_value(json!({
        "name": "t", "title": "t", "tool": [1, "ball"], "notes": [], "reset_a": true,
        "safe_r": 20.0, "post": post,
        "moves": [
            {"move": "rapid", "x": 0.0, "r": 20.0, "a": 150.0},
            {"move": "cut", "x": 0.0, "r": 6.0, "a": 150.0, "feed": 100.0, "plunge_cap": 100.0},
            {"move": "cut", "x": 1.0, "r": 6.0, "a": 160.0, "feed": 100.0, "plunge_cap": 100.0},
            // a pose with the tool at A = 170 (in the part frame: tip on the radius, y = r sin, z = r cos)
            {"move": "pose", "tip": [2.0, 6.0 * 170f64.to_radians().sin(), 6.0 * 170f64.to_radians().cos()],
             "axis": [0.0, 170f64.to_radians().sin(), 170f64.to_radians().cos()], "feed": 100.0},
            {"move": "pose", "tip": [3.0, 6.0 * 180f64.to_radians().sin(), 6.0 * 180f64.to_radians().cos()],
             "axis": [0.0, 180f64.to_radians().sin(), 180f64.to_radians().cos()], "feed": 100.0}
        ]
    }))
    .expect("toolpath")
}

/// The A words of the program's feed moves, in order.
fn a_words(nc: &str) -> Vec<f64> {
    nc.lines()
        .filter(|l| l.starts_with("G1"))
        .filter_map(|l| {
            l.split_whitespace()
                .find_map(|w| w.strip_prefix('A')?.parse().ok())
        })
        .collect()
}

#[test]
fn poses_are_written_from_the_probed_a_zero() {
    let m = Machine::makera_z1();
    let plain = a_words(&post(&tp(None), &m));
    let zeroed = a_words(&post(&tp(Some(120.0)), &m));
    assert_eq!(
        plain,
        vec![150.0, 160.0, 170.0, 180.0],
        "unchanged without an origin"
    );
    assert_eq!(
        zeroed,
        vec![30.0, 40.0, 50.0, 60.0],
        "every A (the poses' too) is 120 less"
    );
    // no turn bigger than the moves themselves asked for, between feed moves
    assert!(zeroed
        .windows(2)
        .all(|w| (w[1] - w[0]).abs() <= 10.0 + 1e-6));
}
