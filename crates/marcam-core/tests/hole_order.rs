//! Hole order and chip breaking (survey item 34): 30 holes listed in no useful order (the holes
//! fixture) drilled as given and in the shortest order found (nearest first, then 2-opt); pecks
//! out of the hole each time and broken in it (chip_break).

use marcam::job::Job;
use marcam::toolpath::Move;
use marcam::{limits_for, plan, post, verify_gcode};
use serde_json::{json, Value};

const HOLES: [[f64; 2]; 30] = [
    [52.0, 7.0],
    [8.0, 33.0],
    [30.0, 20.0],
    [15.0, 8.0],
    [45.0, 32.0],
    [22.0, 27.0],
    [38.0, 12.0],
    [5.0, 15.0],
    [55.0, 25.0],
    [27.0, 5.0],
    [12.0, 22.0],
    [48.0, 18.0],
    [33.0, 35.0],
    [18.0, 14.0],
    [42.0, 5.0],
    [7.0, 27.0],
    [25.0, 33.0],
    [50.0, 12.0],
    [35.0, 25.0],
    [10.0, 5.0],
    [20.0, 35.0],
    [40.0, 20.0],
    [28.0, 12.0],
    [53.0, 35.0],
    [15.0, 30.0],
    [45.0, 8.0],
    [32.0, 30.0],
    [5.0, 20.0],
    [38.0, 28.0],
    [22.0, 18.0],
];

fn job(extra: Value) -> Job {
    let mut op = json!({"id": "d", "type": "drill", "tool": 1, "points": HOLES, "depth": 6.0, "peck": 1.0,
                        "retract": 1.0, "feed": 100.0});
    for (k, v) in extra.as_object().unwrap() {
        op[k] = v.clone();
    }
    let doc = json!({
        "schema_version": "0.2", "name": "holes",
        "models": [{"id": "bar", "kind": "profile", "points": [[-30.0, 12.0], [0.0, 12.0]]}],
        "tools": [{"number": 1, "description": "flat 3.175", "kind": "flat", "diameter": 3.175, "flute_length": 12.0}],
        "setups": [{"id": "s", "name": "s", "machine": "makera-z1-4axis",
                    "stock": {"shape": "box", "min": [0.0, 0.0, -8.0], "max": [60.0, 40.0, 0.0]},
                    "clearance": 5.0, "part": ["bar"], "spindle_rpm": 12000, "operations": [op],
                    "outputs": [{"name": "out", "title": "out", "operations": ["d"]}]}]
    });
    let libs = marcam::profiles::builtin_libraries();
    marcam::project::jobs_from_any_with(&doc.to_string(), &libs, &|_| None)
        .unwrap()
        .remove(0)
        .1
}

/// The holes in the order drilled, the XY travel between them, and the time; the NC clean.
fn run(extra: Value) -> (Vec<[f64; 2]>, f64, f64) {
    let job = job(extra);
    let tps = plan(&job).unwrap();
    let m = marcam::profiles::builtin_machine("makera-z1-4axis").unwrap();
    let issues = verify_gcode(&post(&tps[0], &m.post), &limits_for(&tps[0], &m.post));
    assert!(issues.is_empty(), "{:?}", &issues[..issues.len().min(3)]);
    let mut order: Vec<[f64; 2]> = Vec::new();
    for mv in &tps[0].moves {
        if let Move::Line3 { x, y, .. } = *mv {
            if order
                .last()
                .is_none_or(|p| (p[0] - x).abs() > 1e-9 || (p[1] - y).abs() > 1e-9)
            {
                order.push([x, y]);
            }
        }
    }
    let travel: f64 = order
        .windows(2)
        .map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]))
        .sum();
    let t = marcam::estimate::estimate_toolpath(&tps[0], &m)
        .estimate
        .total_s;
    (order, travel, t)
}

#[test]
fn the_shortest_order_drills_every_hole_once_with_less_travel() {
    let (o0, d0, t0) = run(json!({}));
    let (o1, d1, t1) = run(json!({"order": "shortest"}));
    eprintln!("travel {d0:.0} -> {d1:.0} mm, {t0:.0} s -> {t1:.0} s");
    assert_eq!(o0.len(), 30);
    let mut a = o0.clone();
    let mut b = o1.clone();
    let key = |p: &[f64; 2]| (p[0] * 1000.0) as i64 * 100000 + (p[1] * 1000.0) as i64;
    a.sort_by_key(key);
    b.sort_by_key(key);
    assert_eq!(a, b);
    assert!(d1 < 0.6 * d0, "{d0} {d1}");
    assert!(t1 < t0);
}

#[test]
fn chip_breaking_stays_in_the_hole_between_pecks() {
    let (_, _, t0) = run(json!({}));
    let (_, _, t1) = run(json!({"chip_break": 0.3}));
    eprintln!("pecks out of the hole {t0:.0} s, broken in it {t1:.0} s");
    assert!(t1 < t0);
    // (each hole: one way out, at its bottom)
    let job = job(json!({"chip_break": 0.3}));
    let tps = plan(&job).unwrap();
    let mut outs = 0;
    for mv in &tps[0].moves {
        if let Move::Rapid3 { z: Some(z), .. } = *mv {
            if (z - 1.0).abs() < 1e-9 {
                outs += 1;
            }
        }
    }
    assert_eq!(
        outs,
        2 * 30,
        "down to the retract and back out to it, once a hole"
    );
}

#[test]
fn as_given_is_as_it_was() {
    let a = plan(&job(json!({}))).unwrap();
    let b = plan(&job(json!({"order": "as_given", "chip_break": 0.0}))).unwrap();
    assert_eq!(a[0].moves, b[0].moves);
}
