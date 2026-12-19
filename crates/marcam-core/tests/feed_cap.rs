//! The post never writes an F above the machine's cap (the Z1's controller: 4000), also for
//! simultaneous 4-axis moves: a rotary parallel finish in rings round the bar asks for a surface
//! feed that, read as the Z1 reads F (deg/min for a turn alone), passes the cap (Mar's impeller:
//! F6364 on today's engine). The G-code asks the controller only for what it does; the estimate,
//! which already used the capped F, is the program's length over it. Feeds under the cap are
//! written as before, and a machine saved as JSON and imported again keeps its cap.

use marcam::{post, Job, Mesh};
use serde_json::json;

/// A plain round bar, 6 mm in radius from X -10 to 0: 72 flats, so a ring sampled every 5 degrees
/// stays at one height and each turn is a turn alone (F in deg/min on the Z1).
fn part() -> Mesh {
    let n = 72;
    let at = |k: usize, x: f64| {
        let t = std::f64::consts::TAU * (k % n) as f64 / n as f64;
        [x, 6.0 * t.cos(), 6.0 * t.sin()]
    };
    let mut triangles = Vec::new();
    for k in 0..n {
        let (a, b, c, d) = (at(k, -10.0), at(k + 1, -10.0), at(k, 0.0), at(k + 1, 0.0));
        triangles.push([a, b, c]);
        triangles.push([b, d, c]);
        let (o0, o1) = ([-10.0, 0.0, 0.0], [0.0, 0.0, 0.0]);
        triangles.push([o0, b, a]);
        triangles.push([o1, c, d]);
    }
    Mesh {
        triangles,
        faces: Vec::new(),
    }
}

fn job(feed: f64) -> Job {
    Job::from_json(
        &json!({"schema_version": "0.1", "name": "t", "stock": {"radius": 8.0, "length": 30.0},
            "clearance": 3.0, "spindle_rpm": 12000, "part": {"mesh": {"file": "p.stl"}},
            "tools": [{"number": 2, "description": "2 ball", "kind": "ball", "diameter": 2.0, "flute_length": 30.0}],
            "programs": [{"name": "p", "title": "p", "operations": [
                {"type": "rotary_parallel", "tool": 2, "pattern": "circular", "x_range": [-9.0, -2.0],
                 "stepover_mm": 0.5, "sample_mm": 0.25, "sample_deg": 5.0, "lead_in": 0.3,
                 "feed": feed, "plunge_feed": 60.0}]}]})
        .to_string(),
    )
    .unwrap()
}

/// Every F of a feed move, and the time (s) the Z1 takes for the program's cuts at F as written
/// (F along X, Y, Z or A's arc at the tool's distance from the axis, whichever is longer; a turn
/// alone in deg/min), with F held to `cap`.
fn feeds_and_time(g: &str, cap: f64) -> (Vec<f64>, f64) {
    let (mut p, mut f, mut cut, mut known) = ([0.0f64; 4], 0.0f64, false, [false; 3]);
    let (mut all, mut t) = (Vec::new(), 0.0);
    for line in g.lines() {
        let line = line.split('(').next().unwrap();
        if line.starts_with("G92") {
            p[3] = line.trim()[5..].trim().parse().unwrap();
            continue;
        }
        if line.starts_with("G0 ") || line.trim() == "G0" {
            cut = false;
        }
        if ["G1 ", "G2 ", "G3 "].iter().any(|g| line.starts_with(g)) {
            cut = true;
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
                    if k < 3 && !known[k] {
                        known[k] = true;
                        p[k] = v;
                    }
                }
                "F" => {
                    f = v;
                    if ["G1 ", "G2 ", "G3 "].iter().any(|g| line.starts_with(g)) {
                        all.push(v);
                    }
                }
                _ => {}
            }
        }
        if !moved {
            continue;
        }
        if cut {
            let d: Vec<f64> = (0..4).map(|k| q[k] - p[k]).collect();
            let lin = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
            let turn = d[3].abs();
            let r = (p[1].hypot(p[2]) + q[1].hypot(q[2])) / 2.0;
            let len = if lin > 1e-9 {
                lin.max(r * turn.to_radians())
            } else {
                turn
            };
            t += len / f.min(cap) * 60.0;
        }
        p = q;
    }
    (all, t)
}

#[test]
fn a_circular_finish_never_writes_an_f_above_the_machines_cap() {
    let z1 = marcam::profiles::builtin_machine("makera-z1-4axis").unwrap();
    let cap = z1.max_feed.unwrap();
    assert_eq!(z1.post.max_feed, Some(cap), "the post carries the cap");
    let mut free = z1.post.clone();
    free.max_feed = None;
    // a surface feed (600 mm/min) a turn alone at 6 mm, as deg/min, takes past 4000
    let tps = marcam::plan_with_mesh(&job(600.0), Some(&part())).unwrap();
    let (loose, _) = feeds_and_time(&post(&tps[0], &free), f64::INFINITY);
    assert!(
        loose.iter().cloned().fold(0.0, f64::max) > cap * 1.1,
        "the test needs feeds past the cap: {loose:?}"
    );
    let g = post(&tps[0], &z1.post);
    let (fs, secs) = feeds_and_time(&g, f64::INFINITY);
    let top = fs.iter().cloned().fold(0.0, f64::max);
    assert!(top <= cap, "F{top} above the cap {cap}");
    assert_eq!(top, cap, "the moves past the cap are written at it");
    // the estimate is the moves' length over the capped F
    let e = marcam::estimate::estimate_toolpath(&tps[0], &z1).estimate;
    assert!(
        (e.feed_s - secs).abs() <= 0.05 * secs + 2.0,
        "estimated {:.1} s, length over the capped F {secs:.1} s",
        e.feed_s
    );
}

#[test]
fn feeds_under_the_cap_are_written_as_before() {
    let z1 = marcam::profiles::builtin_machine("makera-z1-4axis").unwrap();
    let mut free = z1.post.clone();
    free.max_feed = None;
    let tps = marcam::plan_with_mesh(&job(250.0), Some(&part())).unwrap();
    let (fs, _) = feeds_and_time(&post(&tps[0], &free), f64::INFINITY);
    assert!(fs.iter().cloned().fold(0.0, f64::max) < z1.max_feed.unwrap());
    assert_eq!(post(&tps[0], &z1.post), post(&tps[0], &free));
}

#[test]
fn a_machine_saved_as_json_and_imported_again_keeps_its_cap() {
    let z1 = marcam::profiles::builtin_machine("makera-z1-4axis").unwrap();
    let text = serde_json::to_string(&z1.post).unwrap();
    let marcam::profiles::Imported::Machine(back) =
        marcam::profiles::import(text.as_bytes(), "z1.json")
            .unwrap()
            .item
    else {
        panic!("not a machine");
    };
    assert_eq!(back.post.max_feed, z1.max_feed);
    let tps = marcam::plan_with_mesh(&job(600.0), Some(&part())).unwrap();
    let (fs, _) = feeds_and_time(&post(&tps[0], &back.post), f64::INFINITY);
    assert_eq!(fs.iter().cloned().fold(0.0, f64::max), z1.max_feed.unwrap());
}
