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

/// The program without its end's turn of A to the nearest whole turn (`G0 A..`, `G92 A0`), which
/// is a different move from a different zero.
fn body(nc: &str) -> String {
    let Some(end) = nc.find("G92 A0 (A at a whole turn") else {
        return nc.to_string();
    };
    let mut lines: Vec<&str> = nc[..end].lines().collect();
    assert!(lines.pop().is_some_and(|l| l.starts_with("G0 A")), "{nc}");
    lines.join("\n")
}

/// Every A word of the program's moves (rapids and feeds), in order.
fn all_a_words(nc: &str) -> Vec<f64> {
    body(nc)
        .lines()
        .filter(|l| l.starts_with("G0") || l.starts_with("G1"))
        .filter_map(|l| {
            l.split('(')
                .next()?
                .split_whitespace()
                .find_map(|w| w.strip_prefix('A')?.parse().ok())
        })
        .collect()
}

#[test]
fn a_program_that_starts_without_an_a_starts_at_the_origin_less() {
    // (rotary roughing's first rapid names no A: the toolpath starts at the setup's A 0, which
    // is A -120 from the probed zero; it was written A0, and the first cut then turned A by the
    // whole origin at the plunge feed)
    let tp = |a_origin: Option<f64>| -> Toolpath {
        let mut post = json!({});
        if let Some(a) = a_origin {
            post["a_origin"] = json!(a);
        }
        serde_json::from_value(json!({
            "name": "t", "title": "t", "tool": [1, "ball"], "notes": [], "reset_a": true,
            "safe_r": 20.0, "post": post,
            "moves": [
                {"move": "rapid", "x": -5.0, "r": 20.0},
                {"move": "plunge", "r": 8.0, "feed": 100.0},
                {"move": "cut", "x": -5.0, "r": 6.0, "a": 0.1, "feed": 100.0, "plunge_cap": 100.0},
                {"move": "cut", "x": -5.0, "r": 6.0, "a": 6.0, "feed": 100.0, "plunge_cap": 100.0}
            ]
        }))
        .expect("toolpath")
    };
    let m = Machine::makera_z1();
    assert_eq!(all_a_words(&post(&tp(None), &m)), vec![0.0, 0.1, 6.0]);
    assert_eq!(
        all_a_words(&post(&tp(Some(120.0)), &m)),
        vec![-120.0, -119.9, -114.0]
    );
    // an origin of 0 writes the same numbers (and no A-0.000)
    let zero = post(&tp(Some(0.0)), &m);
    assert_eq!(all_a_words(&zero), vec![0.0, 0.1, 6.0]);
    assert!(!zero.contains("A-0.000"), "{zero}");
}

/// A hub (radius 4) with four blades to radius 10 that lean 8 degrees (as `flowline_sides.rs`).
fn bladed() -> marcam::Mesh {
    let hub = marcam::job::Profile {
        points: vec![[-26.0, 4.0], [0.0, 4.0]],
        beyond_front: None,
    };
    let mut t = marcam::Mesh::revolve(&hub, 120).triangles;
    let off = 10.0 * 8f64.to_radians().tan();
    for k in 0..4 {
        let (s, c) = (k as f64 * 90.0).to_radians().sin_cos();
        let p = |x: f64, y: f64, z: f64| [x, y * c - z * s, y * s + z * c];
        let ring = |x: f64| {
            [
                p(x, -0.6, 0.0),
                p(x, 0.6, 0.0),
                p(x, 0.6 + off, 10.0),
                p(x, -0.6 + off, 10.0),
            ]
        };
        let (a, b) = (ring(-18.0), ring(-8.0));
        for i in 0..4 {
            let j = (i + 1) % 4;
            t.push([a[i], a[j], b[j]]);
            t.push([a[i], b[j], b[i]]);
        }
        t.push([a[0], a[2], a[1]]);
        t.push([a[0], a[3], a[2]]);
        t.push([b[0], b[1], b[2]]);
        t.push([b[0], b[2], b[3]]);
    }
    marcam::Mesh {
        triangles: t,
        faces: Vec::new(),
    }
}

/// The machine's place (X, Y, Z, A as written, NaN before an axis is) after each move line,
/// and whether the line is a feed.
fn places(nc: &str) -> Vec<(bool, [f64; 4])> {
    let mut p = [f64::NAN; 4];
    let mut out = Vec::new();
    for line in body(nc).lines() {
        let line = line.split('(').next().unwrap_or("").trim();
        let feed = line.starts_with("G1");
        if !feed && !line.starts_with("G0") {
            continue;
        }
        for w in line.split_whitespace() {
            let k = match w.as_bytes()[0] {
                b'X' => 0,
                b'Y' => 1,
                b'Z' => 2,
                b'A' => 3,
                _ => continue,
            };
            p[k] = w[1..].parse().expect("a number");
        }
        out.push((feed, p));
    }
    out
}

#[test]
fn planned_pose_operations_are_written_from_the_probed_zero_move_for_move() {
    // rotary roughing (rotary moves, no A on its first rapid), then each operation that writes
    // poses, on a setup whose work zero is a probe feature at A 120, 5 mm along the bar: every
    // line of the program is the same move as without the zero, X 5 mm and A 120 degrees less
    let rough = json!({"type": "rotary_rough", "tool": 1, "x_range": [-20.0, -6.0], "step_down": 3.0,
        "step_x": 1.5, "leave_radial": 0.2, "feed": 600.0, "plunge_feed": 120.0});
    let ops = [
        (
            "flowline sides",
            json!({"type": "rotary_flowline", "tool": 1, "x_range": [-17.0, -9.0],
            "stepover_mm": 0.5, "sample_mm": 0.25, "wall_height": 1.0, "span": "sector",
            "sides": "both", "tolerance": 0.005, "feed": 375.0, "plunge_feed": 60.0}),
        ),
        (
            "wall",
            json!({"type": "rotary_wall", "tool": 1, "x_range": [-17.0, -9.0],
            "step_down": 1.0, "sample_mm": 0.25, "tolerance": 0.005, "follow_walls": true,
            "feed": 375.0, "plunge_feed": 60.0}),
        ),
        (
            "adaptive finish",
            json!({"type": "rotary_adaptive_finish", "tool": 1,
            "x_range": [-17.0, -9.0], "finish": 0.5, "feed": 375.0, "plunge_feed": 60.0}),
        ),
        (
            "parallel, Y offset",
            json!({"type": "rotary_parallel", "tool": 1, "pattern": "spiral",
            "x_range": [-7.0, -2.0], "stepover_mm": 1.0, "stepover_deg": 20.0, "feed": 600.0,
            "plunge_feed": 100.0, "smoothing": 0.0, "y_offset": 0.6}),
        ),
    ];
    let mesh = bladed();
    let m = marcam::profiles::builtin_machine("makera-z1-4axis").unwrap();
    for (name, op) in ops {
        let mut job = marcam::Job::from_json(
            &json!({"schema_version": "0.1", "name": "t", "stock": {"radius": 11.0, "length": 40.0},
                "clearance": 3.0, "spindle_rpm": 12000, "part": {"mesh": {"file": "p.stl"}},
                "tools": [{"number": 1, "description": "2 mm", "kind": "ball", "diameter": 2.0, "flute_length": 30.0}],
                "programs": [{"name": "p", "title": "p", "reset_a": true, "operations": [rough, op]}]})
            .to_string(),
        )
        .unwrap();
        let plain = marcam::plan_with_mesh(&job, Some(&mesh)).unwrap();
        job.post = Some(marcam::job::PostOptions {
            zero: Some(marcam::work_zero::WorkZero::Feature {
                op: "probe".into(),
                at: Some([-5.0, 0.0]),
                a: Some(120.0),
            }),
            ..Default::default()
        });
        let zeroed = marcam::plan_with_mesh(&job, Some(&mesh)).unwrap();
        assert_eq!(zeroed[0].post.as_ref().unwrap().a_origin, Some(120.0));
        assert_eq!(plain[0].moves, zeroed[0].moves, "{name}: planned the same");
        let (g0, g1) = (post(&plain[0], &m.post), post(&zeroed[0], &m.post));
        assert!(
            g0.contains("G92 A0 (re-zero"),
            "{name}: plain zeroes A at its start"
        );
        assert!(
            !g1.contains("G92 A0 (re-zero"),
            "{name}: the probed zero is kept"
        );
        let (p0, p1) = (places(&g0), places(&g1));
        assert_eq!(p0.len(), p1.len(), "{name}: as many moves");
        assert!(p0.iter().filter(|p| p.0).count() > 1000, "{name}: it cuts");
        let mut turn = 0.0f64;
        for (i, (a, b)) in p0.iter().zip(&p1).enumerate() {
            assert_eq!(
                a.0, b.0,
                "{name}: move {i} a feed in one, a rapid in the other"
            );
            for (k, off) in [(0, -5.0), (1, 0.0), (2, 0.0), (3, 120.0)] {
                assert_eq!(
                    a.1[k].is_nan(),
                    b.1[k].is_nan(),
                    "{name}: move {i} axis {k}"
                );
                if !a.1[k].is_nan() {
                    // (each number rounded to a thousandth on its own)
                    let d = (a.1[k] - off - b.1[k]).abs();
                    assert!(
                        d < 0.0011,
                        "{name}: move {i} axis {k}: {} and {}",
                        a.1[k],
                        b.1[k]
                    );
                }
            }
            if i > 0 && b.0 && !p1[i - 1].1[3].is_nan() {
                turn = turn.max((b.1[3] - p1[i - 1].1[3]).abs());
            }
        }
        // (no feed move turns A further than the planner's 45 degrees a move)
        assert!(turn < 45.5, "{name}: a feed move turns A {turn} degrees");
    }
}
