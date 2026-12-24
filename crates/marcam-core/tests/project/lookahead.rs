//! A finite planner queue in the time estimate (survey item 13). Many short moves round a
//! circle: with the whole program seen at once (as before) the tool keeps its feed; with a
//! 32-block queue (Smoothieware's) each block leaves only as fast as it could stop by the end of
//! the queue: about sqrt(2 a L) over the 31 blocks behind it. Long moves are the same either way.

use marcam::estimate::{estimate_gcode, Dynamics};

fn dy(lookahead: usize) -> Dynamics {
    let m = marcam::profiles::builtin_machine("makera-z1-4axis").unwrap();
    let mut d = Dynamics::from_profile(&m);
    d.accel = [500.0; 4];
    d.max_feed = [1e9; 4];
    d.feed_cap = f64::INFINITY;
    d.lookahead = lookahead;
    d
}

/// A circle of radius 20 in `n` segments at F3000, after a move onto it.
fn circle(n: usize) -> String {
    let mut s = String::from("G21 G90 G94\nG1 X20 Y0 Z0 F3000\n");
    for k in 1..=n {
        let t = std::f64::consts::TAU * k as f64 / n as f64;
        s.push_str(&format!(
            "G1 X{:.4} Y{:.4}\n",
            20.0 * t.cos(),
            20.0 * t.sin()
        ));
    }
    s
}

#[test]
fn a_32_block_queue_slows_short_moves() {
    let g = circle(2500);
    let a = estimate_gcode(&g, &dy(0)).total_s;
    let b = estimate_gcode(&g, &dy(32)).total_s;
    // segments of 0.0503 mm: 31 behind each, 1.56 mm to stop in: sqrt(2 * 500 * 1.56) = 39.5
    // mm/s, under the 50 mm/s asked
    let len = std::f64::consts::TAU * 20.0;
    let v = (2.0 * 500.0 * 31.0 * len / 2500.0).sqrt();
    eprintln!(
        "whole program seen {a:.2} s, 32-block queue {b:.2} s (about {:.2} s at {v:.1} mm/s)",
        len / v
    );
    assert!(b > a * 1.15, "{a} {b}");
    assert!((b - len / v).abs() < 0.1 * b, "{b} {}", len / v);
}

#[test]
fn long_moves_are_the_same() {
    let g = "G21 G90 G94\nG1 X100 F3000\nG1 Y100\nG1 X0\nG1 Y0\n";
    let a = estimate_gcode(g, &dy(0)).total_s;
    let b = estimate_gcode(g, &dy(32)).total_s;
    assert!((a - b).abs() < 1e-9, "{a} {b}");
}
