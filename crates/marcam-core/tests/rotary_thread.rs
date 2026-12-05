//! Rotary thread milling round the A axis: the M10 stretch of the thread bar
//! (tests/fixtures/threads/thread_bar.scad: X -12..0 in front of a 16 mm shoulder) roughed to
//! 10 mm, then threaded M10 x 1.5 with a 60° V-bit standing over the axis: a pitch of X a turn
//! of A, right hand X falling as A rises, deeper each pass, out past the free front and short of
//! the shoulder; the G-code's A words running on with X, no Y; verified, no gouge.

use marcam::job::Job;
use marcam::{limits_for, load_mesh, plan_with_mesh, post, verify_gcode, Move};
use serde_json::{json, Value};
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn bar_with(ops: Value) -> (Job, PathBuf) {
    let dir = root().join("tests/fixtures/threads");
    let text = std::fs::read_to_string(dir.join("thread_bar.project.json")).unwrap();
    let mut v: Value = serde_json::from_str(&text).unwrap();
    let ids: Vec<Value> = ops
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["id"].clone())
        .collect();
    v["setups"][0]["operations"] = ops;
    v["setups"][0]["outputs"] = json!([{"name": "thread", "title": "thread", "operations": ids}]);
    let libs = marcam::profiles::builtin_libraries();
    let job =
        marcam::project::jobs_from_any_with(&v.to_string(), &libs, &|src| src.load(&dir).ok())
            .unwrap()
            .remove(0)
            .1;
    (job, dir)
}

fn thread(extra: Value) -> Value {
    let mut t = json!({"id": "t", "type": "rotary_thread", "tool": 2, "x_start": 0.0, "x_end": -12.0,
        "diameter": 10.0, "pitch": 1.5, "feed": 300.0, "plunge_feed": 60.0});
    for (k, x) in extra.as_object().unwrap() {
        t[k] = x.clone();
    }
    t
}

const TURN: &str = r#"{"id": "turn", "type": "rotary_rough", "tool": 1, "x_range": [-30.0, 2.0], "step_down": 0.5,
    "step_x": 1.0, "leave_radial": 0.0, "feed": 400.0, "plunge_feed": 60.0}"#;

/// The thread's cuts, pass by pass: (x, r, a).
fn passes(tps: &[marcam::Toolpath]) -> Vec<Vec<(f64, f64, f64)>> {
    let mut out: Vec<Vec<(f64, f64, f64)>> = Vec::new();
    let mut on = false;
    let mut at = (0.0, 0.0);
    for m in tps.iter().flat_map(|t| &t.moves) {
        match m {
            Move::Operation { kind, .. } => on = kind == "rotary_thread",
            Move::Rapid { x, a, .. } => {
                at = (x.unwrap_or(at.0), a.unwrap_or(at.1));
            }
            // (where it feeds in: the pass's first point)
            Move::Plunge { r, .. } if on => out.push(vec![(at.0, *r, at.1)]),
            Move::Cut { x, r, a, .. } if on => out.last_mut().unwrap().push((*x, *r, *a)),
            _ => {}
        }
    }
    out
}

#[test]
fn an_m10_thread_round_the_a_axis() {
    let (job, dir) = bar_with(json!([
        serde_json::from_str::<Value>(TURN).unwrap(),
        thread(json!({}))
    ]));
    let mesh = load_mesh(&job, &dir).unwrap();
    let tps = plan_with_mesh(&job, mesh.as_ref()).unwrap();
    let ps = passes(&tps);
    assert_eq!(ps.len(), 4);
    let h = 3f64.sqrt() / 2.0 * 1.5;
    let depth = 0.875 * h;
    let tan = 30f64.to_radians().tan();
    // deeper each pass, the same area of the V each, to 7/8 H
    let d: Vec<f64> = ps.iter().map(|p| 5.0 - p[0].1).collect();
    assert!((d[3] - depth).abs() < 1e-9, "{d:?}");
    assert!(d.windows(2).all(|w| w[1] > w[0]));
    for p in &ps {
        // a lead (the pitch) of X a turn of A; right hand, climbing: A up, X down
        for w in p.windows(2) {
            let (dx, da) = (w[1].0 - w[0].0, w[1].2 - w[0].2);
            assert!(da > 0.0 && dx < 0.0, "{w:?}");
            assert!((-dx / da * 360.0 - 1.5).abs() < 1e-6, "{w:?}");
        }
        // from past the free front (the V clear, 1 mm on) to short of the 16 mm shoulder (the
        // V's half-width at its height, at most the tool's 3 mm radius, and 0.1)
        let (first, last) = (p.first().unwrap().0, p.last().unwrap().0);
        assert!((first - (depth * tan + 1.0)).abs() < 1e-6, "{first}");
        assert!(
            (last - (-12.0 + ((depth + 3.0) * tan).min(3.0) + 0.1)).abs() < 1e-6,
            "{last}"
        );
    }
    // nothing said against it (the bar roughed to 10 mm first; a 60° V)
    let warns: Vec<&String> = tps.iter().flat_map(|t| &t.notes).collect();
    assert!(
        !warns
            .iter()
            .any(|w| w.contains("major diameter") || w.contains("60°")),
        "{warns:?}"
    );
    let m = marcam::profiles::builtin_machine("makera-carvera-4axis").unwrap();
    for tp in &tps {
        let g = post(tp, &m.post);
        let issues = verify_gcode(&g, &limits_for(tp, &m.post));
        assert!(
            issues.is_empty(),
            "{:?}",
            issues.iter().map(|i| i.to_string()).collect::<Vec<_>>()
        );
        // the thread's part of the program: no Y, and A running on with X on its cuts
        let start = g.find("rotary thread").expect("its comment");
        let body = &g[start..];
        // (the tool over the axis: Y0 at most, on the rapids)
        let ys: Vec<&str> = body
            .lines()
            .filter(|l| !l.trim_start().starts_with(['(', ';']))
            .flat_map(|l| l.split_whitespace())
            .filter(|w| w.starts_with('Y') && !w[1..].parse::<f64>().is_ok_and(|y| y == 0.0))
            .collect();
        assert!(
            ys.is_empty(),
            "Y off the axis in the thread's lines: {ys:?}"
        );
        let word = |l: &str, c: char| {
            l.split_whitespace()
                .find(|w| w.starts_with(c))
                .and_then(|w| w[1..].parse::<f64>().ok())
        };
        let mut run = 0;
        let mut prev: Option<(f64, f64)> = None;
        for l in body.lines().filter(|l| l.starts_with("G1")) {
            match (word(l, 'X'), word(l, 'A'), prev) {
                (Some(x), Some(a), Some((px, pa))) if (a - pa) > 0.0 && (a - pa) < 90.0 => {
                    assert!(
                        ((px - x) / (a - pa) * 360.0 - 1.5).abs() < 0.015,
                        "{l}: X{px} A{pa} before"
                    );
                    run += 1;
                    prev = Some((x, a));
                }
                (Some(x), Some(a), _) => prev = Some((x, a)),
                _ => {}
            }
        }
        // (a straight move in X and A at one radius is the helix itself: the smoothing joins
        // the planner's 3° steps into long ones)
        assert!(
            run > 100,
            "{run} cuts of X and A together: {:?}",
            body.lines().skip(5).take(12).collect::<Vec<_>>()
        );
    }
    // the thread cuts below the part's surface by design: no gouge counted
    let g = marcam::gouge_check(&job, &tps, mesh.as_ref()).unwrap();
    assert!(g.iter().all(|r| r.max_depth < 0.02), "{g:?}");
}

#[test]
fn left_hand_two_starts_and_an_untouched_bar_said() {
    let (job, dir) = bar_with(json!([thread(
        json!({"hand": "left", "starts": 2, "passes": 1})
    )]));
    let mesh = load_mesh(&job, &dir).unwrap();
    let tps = plan_with_mesh(&job, mesh.as_ref()).unwrap();
    let ps = passes(&tps);
    assert_eq!(ps.len(), 2);
    for p in &ps {
        for w in p.windows(2) {
            let (dx, da) = (w[1].0 - w[0].0, w[1].2 - w[0].2);
            // left hand, climbing: X rises with A; a lead of two pitches
            assert!(da > 0.0 && dx > 0.0);
            assert!((dx / da * 360.0 - 3.0).abs() < 1e-6);
        }
    }
    // the second start half a turn round at the same X
    let a0 = ps[0][0].2.rem_euclid(360.0);
    let a1 = ps[1][0].2.rem_euclid(360.0);
    assert!(
        ((a0 - a1).rem_euclid(360.0) - 180.0).abs() < 1e-6,
        "{a0} {a1}"
    );
    // the 17 mm bar not turned to 10 first: said
    let warns: Vec<&String> = tps.iter().flat_map(|t| &t.notes).collect();
    assert!(
        warns.iter().any(|w| w.contains("turn it to Ø10 first")),
        "{warns:?}"
    );
}
