//! The posted G-code timed as the Z1's controller runs it, against the estimate, for every rotary
//! operation, in its program and exported alone (Mar's rotary finishing: estimated 7 minutes,
//! 24 on the machine, 17 of them A wound 42 turns there and back before the first cut), and no
//! rapid winding A more than a turn and a half.

use marcam::export::splice;
use marcam::job::Operation;
use marcam::{post, Job, Mesh, Move, Toolpath};
use serde_json::{json, Value};

/// The finned hub, its front at X 0.
fn part() -> Mesh {
    let m = Mesh::load(std::path::Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/fixtures/finned_hub.stl"
    )))
    .unwrap();
    let (_, hi) = m.bounds().unwrap();
    Mesh {
        triangles: m
            .triangles
            .iter()
            .map(|t| t.map(|p| [p[0] - hi[0], p[1], p[2]]))
            .collect(),
        faces: Vec::new(),
    }
}

fn job() -> Job {
    let f = |v: Value| v;
    let ops = [
        f(
            json!({"type": "rotary_rough", "tool": 1, "x_range": [-20.0, -4.0], "step_x": 1.5,
            "step_down": 2.0, "sample_deg": 10.0, "leave_radial": 0.3, "feed": 300.0, "plunge_feed": 60.0}),
        ),
        f(
            json!({"type": "rotary_parallel", "tool": 2, "pattern": "circular", "x_range": [-4.0, -8.0],
            "stepover_mm": 0.5, "sample_mm": 0.25, "sample_deg": 5.0, "lead_in": 0.3, "feed": 375.0, "plunge_feed": 60.0}),
        ),
        f(
            json!({"type": "rotary_flowline", "tool": 2, "x_range": [-12.0, -4.0], "stepover_mm": 1.0,
            "sample_mm": 0.25, "wall_height": 1.0, "feed": 375.0, "plunge_feed": 60.0}),
        ),
        f(
            json!({"type": "rotary_parallel", "tool": 2, "pattern": "line", "x_range": [-4.0, -8.0],
            "a_range": [0.0, 360.0], "stepover_mm": 1.5, "sample_mm": 0.25, "sample_deg": 2.0,
            "lead_in": 0.3, "feed": 375.0, "plunge_feed": 60.0}),
        ),
        f(
            json!({"type": "rotary_parallel", "tool": 2, "pattern": "spiral", "x_range": [-4.0, -8.0],
            "stepover_mm": 0.5, "sample_mm": 0.25, "sample_deg": 5.0, "feed": 375.0, "plunge_feed": 60.0}),
        ),
        f(
            json!({"type": "rotary_wall", "tool": 2, "x_range": [-12.0, -4.0], "step_down": 1.5,
            "feed": 375.0, "plunge_feed": 60.0}),
        ),
        f(
            json!({"type": "rotary_pocket", "tool": 1, "x_range": [-20.0, -4.0], "a_range": [0.0, 360.0],
            "step_down": 3.0, "stepover": 0.4, "leave_radial": 0.3, "feed": 300.0, "plunge_feed": 60.0}),
        ),
        f(
            json!({"type": "rotary_flowline", "tool": 2, "x_range": [-12.0, -4.0], "stepover_mm": 1.0,
            "sides": "both", "y_offset": 1.0, "feed": 375.0, "plunge_feed": 60.0}),
        ),
        f(
            json!({"type": "parting", "tool": 1, "x": -31.0, "stop_radius": 4.0, "depth_per_rev": 0.3,
            "feed": 180.0, "plunge_feed": 60.0}),
        ),
    ];
    Job::from_json(
        &json!({"schema_version": "0.1", "name": "t", "stock": {"radius": 13.0, "length": 60.0},
            "clearance": 3.0, "spindle_rpm": 12000, "part": {"mesh": {"file": "p.stl"}},
            "tools": [
                {"number": 1, "description": "3.175 flat", "kind": "flat", "diameter": 3.175, "flute_length": 30.0},
                {"number": 2, "description": "2 ball", "kind": "ball", "diameter": 2.0, "flute_length": 30.0}],
            "programs": [{"name": "p", "title": "p", "operations": ops}]})
        .to_string(),
    )
    .unwrap()
}

/// A controller's clock as the Z1 keeps it (timed on the machine, 2026-12-11): F along X, Y, Z or
/// along A's arc at the tool's distance from the axis, whichever is longer, a turn alone in
/// deg/min, to 4000 (the Z1's), rapids
/// at 4000 mm/min and A at 1800 deg/min, the whole from A 0 (no acceleration); (cutting, rapids)
/// in seconds, and the most a rapid turns A.
fn clock(g: &str) -> (f64, f64, f64) {
    let (mut p, mut f, mut rapid, mut known) = ([0.0f64; 4], 0.0f64, true, [false; 3]);
    let (mut cut, mut air, mut most) = (0.0f64, 0.0f64, 0.0f64);
    for line in g.lines() {
        let line = line.split('(').next().unwrap();
        if line.starts_with("G92") {
            p[3] = line.trim()[5..].trim().parse().unwrap();
            continue;
        }
        if line.starts_with("G0 ") || line.trim() == "G0" {
            rapid = true;
        }
        if line.starts_with("G1 ") {
            rapid = false;
        }
        let mut q = p;
        let mut moved = false;
        for w in line.split_whitespace() {
            let (l, v) = w.split_at(1);
            let Ok(v) = v.parse::<f64>() else { continue };
            match l {
                "X" | "Y" | "Z" | "A" => {
                    let k = "XYZA".find(l).unwrap();
                    q[k] = v;
                    moved = true;
                    // (the way there from where the machine stands: not the program's)
                    if k < 3 && !known[k] {
                        known[k] = true;
                        p[k] = v;
                    }
                }
                "F" => f = v,
                _ => {}
            }
        }
        if !moved {
            continue;
        }
        let d: Vec<f64> = (0..4).map(|k| q[k] - p[k]).collect();
        let lin = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        let turn = d[3].abs();
        if rapid {
            air += (lin / 4000.0).max(turn / 1800.0) * 60.0;
            most = most.max(turn);
        } else {
            assert!(f > 0.0, "{line}");
            let r = (p[1].hypot(p[2]) + q[1].hypot(q[2])) / 2.0;
            let len = if lin > 1e-9 {
                lin.max(r * turn.to_radians())
            } else {
                turn
            };
            cut += len / f.min(4000.0) * 60.0;
        }
        p = q;
    }
    (cut, air, most)
}

#[test]
fn every_rotary_operation_takes_on_the_machine_what_is_estimated() {
    let z1 = marcam::profiles::builtin_machine("makera-z1-4axis").unwrap();
    let j = job();
    let tps = marcam::plan_with_mesh(&j, Some(&part())).unwrap();
    let check = |what: &str, tp: &Toolpath| {
        let g = post(tp, &z1.post);
        let (cut, air, most) = clock(&g);
        assert!(most <= 540.0, "{what}: a rapid turns A {most}");
        let e = marcam::estimate::estimate_toolpath(tp, &z1).estimate;
        let (ours, theirs) = (e.feed_s + e.rapid_s, cut + air);
        eprintln!(
            "{what}: estimated {ours:.0} s, the controller {theirs:.0} s ({cut:.0} + {air:.0})"
        );
        assert!(
            (ours - theirs).abs() <= 0.1 * theirs + 5.0,
            "{what}: estimated {ours:.0} s, the controller {theirs:.0} s"
        );
        g
    };
    check("the program", &tps[0]);
    for (k, op) in j.programs[0].operations.iter().enumerate() {
        let name = format!(
            "{k} {}",
            serde_json::to_value(op).unwrap()["type"].as_str().unwrap()
        );
        let ex = splice(&tps, &|id| id == k as u32, &name).unwrap();
        let g = check(&name, &ex);
        // it begins from 0 to a turn
        let at = |m: &Move| match m {
            Move::Rapid { a: Some(a), .. } | Move::Cut { a, .. } => Some(*a),
            _ => None,
        };
        let first = ex.moves.iter().find_map(at).unwrap_or(0.0);
        assert!((0.0..360.0).contains(&first), "{name}: starts at A {first}");
        // it ends, wound past a turn, the short way to a whole turn at the safe height, zeroed
        // there (never G92 to another value), and no A after it
        let l: Vec<&str> = g.lines().collect();
        let word = |s: &str| {
            s.split('(')
                .next()
                .unwrap()
                .split_whitespace()
                .find_map(|w| w.strip_prefix('A')?.parse::<f64>().ok())
        };
        let k = l.iter().position(|x| x.starts_with("G92 A"));
        let last = l[..k.map_or(l.len(), |k| k - 1)]
            .iter()
            .rev()
            .find_map(|x| word(x))
            .unwrap_or(0.0);
        assert_eq!(
            k.is_some(),
            !(0.0..360.0).contains(&last),
            "{name}: ends at A {last}"
        );
        if let Some(k) = k {
            assert!(l[k].starts_with("G92 A0 "), "{name}: {}", l[k]);
            let whole = word(l[k - 1]).unwrap();
            assert!(l[k - 1].starts_with("G0 A"), "{name}: {}", l[k - 1]);
            assert!(
                (whole / 360.0 - (whole / 360.0).round()).abs() < 1e-9,
                "{name}: {whole}"
            );
            assert!(
                (whole - last).abs() <= 180.0 + 1e-6,
                "{name}: {last} to {whole}"
            );
            assert!(l[k - 2].starts_with("G0 Z"), "{name}: {}", l[k - 2]);
            assert!(l[k + 1..].iter().all(|x| word(x).is_none()), "{name}");
        }
    }
    assert!(matches!(
        j.programs[0].operations[2],
        Operation::RotaryFlowline(_)
    ));
}

#[test]
fn the_part_stands_the_same_at_every_move() {
    // the short way changes A by whole turns only
    let mut moves = vec![
        Move::Rapid {
            x: Some(0.0),
            r: None,
            a: Some(15132.116),
        },
        Move::Cut {
            x: 0.0,
            r: 5.0,
            a: 15500.0,
            feed: 100.0,
            plunge_cap: 100.0,
        },
        Move::Rapid {
            x: None,
            r: Some(9.0),
            a: None,
        },
        Move::Rapid {
            x: None,
            r: None,
            a: Some(-25.196),
        },
        Move::Cut {
            x: 1.0,
            r: 5.0,
            a: 0.0,
            feed: 100.0,
            plunge_cap: 100.0,
        },
        Move::Rapid {
            x: None,
            r: None,
            a: Some(300.0),
        },
    ];
    let was = moves.clone();
    marcam::toolpath::short_turns(&mut moves);
    let a = |m: &Move| match m {
        Move::Rapid { a: Some(a), .. } | Move::Cut { a, .. } => Some(*a),
        _ => None,
    };
    let now: Vec<f64> = moves.iter().filter_map(a).collect();
    for (p, q) in was.iter().filter_map(a).zip(&now) {
        let d = (q - p) / 360.0;
        assert!((d - d.round()).abs() < 1e-9, "{p} {q}");
    }
    assert!(
        (now[0] - 12.116).abs() < 1e-9 && (now[1] - 380.0).abs() < 1e-9,
        "{now:?}"
    );
    assert!(
        (now[2] - 334.804).abs() < 1e-9 && (now[3] - 360.0).abs() < 1e-9,
        "{now:?}"
    );
    assert!((now[4] - 660.0).abs() < 1e-9, "{now:?}");
}
