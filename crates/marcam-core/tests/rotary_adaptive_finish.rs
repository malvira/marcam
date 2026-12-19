//! Adaptive finishing round the bar (4-axis simultaneous) on the dome bar (tests/fixtures/dome_bar:
//! four half domes of radius 4 standing round a groove's floor, four dishes of radius 4 in a band,
//! one of each on the seam of the A axis) with a 3.175 mm ball: the scallop it leaves on the surface
//! is the one asked for on every side of every dome, all of the surface is cut, nothing is gouged,
//! the G-code is clean, and where the ball would cut with its tip the tool stands off the axis.
//!
//! The scallop is worked out from the toolpath itself, as in adaptive_finish.rs.

use marcam::dropcutter::{Cutter, DropCutter, OffsetDrop};
use marcam::strategy::adaptive_finish::{target_scallop, SCALLOP_FACTOR};
use marcam::{limits_for, load_mesh, plan_with_mesh, post, verify_gcode, Job, Move, Toolpath};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::PathBuf;

const R: f64 = 4.0;
const BALL: f64 = 3.175 / 2.0;
/// The domes' middles and the dishes': X, and how far from the axis.
const DOMES: [f64; 2] = [-15.0, 8.0];
const DISHES: [f64; 2] = [-35.0, 12.0];

pub fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/dome_bar")
}

pub fn job(ops: Vec<Value>) -> Job {
    let names: Vec<String> = (1..=ops.len()).map(|k| format!("op{k}")).collect();
    let project = json!({
        "schema_version": "0.2", "name": "dome_bar",
        "models": [{"id": "part", "name": "part", "kind": "mesh", "file": "dome_bar.stl"}],
        "tools": [
            {"number": 1, "description": "3.175 flat", "kind": "flat", "diameter": 3.175, "flute_length": 15},
            {"number": 2, "description": "3.175 ball", "kind": "ball", "diameter": 3.175, "flute_length": 15},
            {"number": 3, "description": "tapered ball", "kind": "tapered_ball", "tip_diameter": 2.0, "taper_angle": 4.0, "diameter": 3.175, "flute_length": 15},
            {"number": 4, "description": "short 3.175 ball, 6 mm shank", "kind": "ball", "diameter": 3.175, "flute_length": 1.0, "shank_diameter": 6.0},
        ],
        "setups": [{
            "id": "rotary", "machine": "makera-z1-4axis",
            "stock": {"shape": "cylinder", "radius": 12.7, "length": 60.0},
            "clearance": 3.0, "holding": {"kind": "rotary_chuck", "tailstock": false},
            "part": ["part"], "spindle_rpm": 12000,
            "operations": ops,
            "outputs": [{"name": "bar", "title": "bar", "operations": names}]
        }]
    });
    let libs = marcam::profiles::builtin_libraries();
    let d = dir();
    let mut jobs =
        marcam::project::jobs_from_any_with(&project.to_string(), &libs, &|s| s.load(&d).ok())
            .unwrap();
    jobs.remove(0).1
}

pub fn rough() -> Value {
    json!({"id": "op1", "type": "rotary_rough", "tool": 1, "x_range": [-46.0, 0.0], "step_down": 1.0,
           "step_x": 1.2, "leave_radial": 0.2, "feed": 600.0, "plunge_feed": 60.0})
}

pub fn finish(finish: f64, extra: Value) -> Value {
    let mut v = json!({"id": "op2", "type": "rotary_adaptive_finish", "tool": 2, "x_range": [-46.0, 0.0],
           "finish": finish, "feed": 600.0, "plunge_feed": 60.0});
    for (k, x) in extra.as_object().unwrap() {
        v[k] = x.clone();
    }
    v
}

pub fn plan(job: &Job) -> Vec<Toolpath> {
    let mesh = load_mesh(job, &dir()).unwrap();
    plan_with_mesh(job, mesh.as_ref()).unwrap()
}

/// Where the ball's middle goes in the finishing operation's cuts (in the part's frame), given more
/// finely than 0.05 mm.
fn centres(tps: &[Toolpath], op: u32, ball: f64) -> Vec<[f64; 3]> {
    let mut on = false;
    let mut at = [0.0f64; 3]; // x, r, a
                              // (the ball's middle)
    let mut cen: Option<[f64; 3]> = None;
    let mut out = Vec::new();
    for m in tps.iter().flat_map(|t| &t.moves) {
        match *m {
            Move::Operation { id, .. } => on = id == op,
            Move::Rapid { x, r, a } => {
                at = [x.unwrap_or(at[0]), r.unwrap_or(at[1]), a.unwrap_or(at[2])];
            }
            Move::Plunge { r, .. } => at[1] = r,
            Move::Cut { x, r, a, .. } => {
                let q = [x, r, a];
                if on {
                    let l = (q[0] - at[0])
                        .hypot(q[1] - at[1])
                        .hypot((q[2] - at[2]).to_radians() * (0.5 * (q[1] + at[1]) + ball));
                    let n = (l / 0.05).ceil().max(1.0) as usize;
                    for k in 1..=n {
                        let t = k as f64 / n as f64;
                        let p: Vec<f64> = (0..3).map(|c| at[c] + (q[c] - at[c]) * t).collect();
                        let (s, c) = p[2].to_radians().sin_cos();
                        out.push([p[0], (p[1] + ball) * s, (p[1] + ball) * c]);
                    }
                }
                at = q;
            }
            // (turned to face a wall: the ball's middle straight from the last, A with it)
            Move::Pose { tip, axis, feed } => {
                let a = marcam::kinematics::solve_a(axis, at[2]).unwrap_or(at[2]);
                let m = marcam::kinematics::to_machine(tip, a);
                // (the part's frame here is the kinematics' own)
                let to = [0, 1, 2].map(|k| tip[k] + axis[k] * ball);
                let from = cen.unwrap_or(to);
                if on && feed.is_some() {
                    let l = (0..3)
                        .map(|k| (to[k] - from[k]).powi(2))
                        .sum::<f64>()
                        .sqrt();
                    let n = (l / 0.05).ceil().max(1.0) as usize;
                    for k in 1..=n {
                        let t = k as f64 / n as f64;
                        out.push([0, 1, 2].map(|i| from[i] + (to[i] - from[i]) * t));
                    }
                }
                // (a cut after it starts here: back over the axis)
                at = [m[0], m[2], a];
                cen = Some(to);
                continue;
            }
            _ => {}
        }
        let (sa, ca) = at[2].to_radians().sin_cos();
        cen = Some([at[0], (at[1] + ball) * sa, (at[1] + ball) * ca]);
    }
    out
}

/// The scallop (mm, times the scallop factor) on the dome (a dish) `k` of four, on its four sides
/// (+X, towards +A, -X, towards -A), `from` to `to` degrees down from its top.
fn sides(points: &[[f64; 3]], k: usize, dish: bool, from: f64, to: f64) -> [f64; 4] {
    let [x0, r0] = if dish { DISHES } else { DOMES };
    let (s, c) = (90.0 * k as f64).to_radians().sin_cos();
    let ro = if dish { R - BALL } else { R + BALL };
    let up = if dish { -1.0 } else { 1.0 };
    let cell = 0.25;
    let key = |p: [f64; 3]| p.map(|v| (v / cell).floor() as i32);
    let mut near: HashMap<[i32; 3], Vec<[f64; 3]>> = HashMap::new();
    for p in points {
        // (turned so it is on top)
        let q = [p[0] - x0, p[1] * c - p[2] * s, p[1] * s + p[2] * c - r0];
        let l = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2]).sqrt();
        if (l - ro).abs() < 0.02 {
            let q = q.map(|v| v * ro / l);
            near.entry(key(q)).or_default().push(q);
        }
    }
    let mut out = [0.0f64; 4];
    for (side, o) in out.iter_mut().enumerate() {
        for a in -10..=10 {
            let az = (90.0 * side as f64 + 2.0 * a as f64).to_radians();
            for s in (from * 10.0) as usize..=(to * 10.0) as usize {
                let sl = (0.1 * s as f64).to_radians();
                let u = [sl.sin() * az.cos(), sl.sin() * az.sin(), up * sl.cos()].map(|v| v * ro);
                let k = key(u);
                let mut d2 = f64::INFINITY;
                for dx in -3..=3 {
                    for dy in -3..=3 {
                        for dz in -3..=3 {
                            for q in near
                                .get(&[k[0] + dx, k[1] + dy, k[2] + dz])
                                .into_iter()
                                .flatten()
                            {
                                d2 = d2.min(
                                    (q[0] - u[0]).powi(2)
                                        + (q[1] - u[1]).powi(2)
                                        + (q[2] - u[2]).powi(2),
                                );
                            }
                        }
                    }
                }
                let left = if d2.is_finite() {
                    let cos = 1.0 - d2 / (2.0 * ro * ro);
                    let sin2 = (1.0 - cos * cos).max(0.0);
                    let reach = (BALL * BALL - ro * ro * sin2).max(0.0).sqrt();
                    if dish {
                        R - (ro * cos + reach)
                    } else {
                        ro * cos - reach - R
                    }
                } else {
                    1.0
                };
                *o = o.max(SCALLOP_FACTOR * left);
            }
        }
    }
    out
}

/// The finishing operation's planned time (s).
fn seconds(job: &Job, tps: &[Toolpath], op: u32) -> f64 {
    let profile = marcam::profiles::builtin_machine(job.machine.as_deref().unwrap()).unwrap();
    tps.iter()
        .flat_map(|t| marcam::estimate::estimate_toolpath(t, &profile).ops)
        .filter(|o| o.0 == op)
        .map(|o| o.2)
        .sum()
}

/// The most left over what a ball resting everywhere would leave (mm), over the whole surface the
/// ball rests on but its walls' edges and corners: where, and how many places were looked at.
fn left_over(dc: &DropCutter, pts: &[[f64; 3]], x: [f64; 2], ball: f64) -> (f64, [f64; 3], usize) {
    let cell = 0.3;
    let key = |p: [f64; 3]| p.map(|v| (v / cell).floor() as i32);
    let mut near: HashMap<[i32; 3], Vec<[f64; 3]>> = HashMap::new();
    for p in pts {
        near.entry(key(*p)).or_default().push(*p);
    }
    let at = |x: f64, a: f64| dc.radius_at(x, a, 0.0);
    let (mut worst, mut n, mut k) = ((0.0f64, [0.0; 3]), 0usize, 7u32);
    let mut next = || {
        k = k.wrapping_mul(1664525).wrapping_add(1013904223);
        (k >> 8) as f64 / 16777216.0
    };
    for _ in 0..40000 {
        let (x, a) = (x[0] + (x[1] - x[0]) * next(), 360.0 * next());
        let rho = at(x, a) + ball;
        let h = 0.01;
        let slope = |x: f64, a: f64| {
            let da = (h / rho).to_degrees();
            (
                (at(x + h, a) - at(x - h, a)) / (2.0 * h),
                (at(x, a + da) - at(x, a - da)) / (2.0 * h),
            )
        };
        let (gx, ga) = slope(x, a);
        let d = (0.06 / rho).to_degrees();
        let smooth = [(0.06, 0.0), (-0.06, 0.0), (0.0, d), (0.0, -d)]
            .iter()
            .all(|&(p, q)| {
                let (px, pa) = slope(x + p, a + q);
                (px.atan() - gx.atan()).abs() < 0.12 && (pa.atan() - ga.atan()).abs() < 0.12
            });
        if gx.hypot(ga) > 6.0 || !smooth {
            continue;
        }
        n += 1;
        // the ball resting there; the point it touches, and how far off it along its normal
        // the nearest of the balls cut
        let (s, c) = a.to_radians().sin_cos();
        let l = (1.0 + gx * gx + ga * ga).sqrt();
        // (along X, along the radius, round it towards +A)
        let m = [-gx / l, 1.0 / l, -ga / l];
        let nrm = [m[0], m[1] * s + m[2] * c, m[1] * c - m[2] * s];
        let mid = [x, rho * s, rho * c];
        let kk = key(mid);
        let mut left = f64::INFINITY;
        for dx in -3..=3 {
            for dy in -3..=3 {
                for dz in -3..=3 {
                    for p in near
                        .get(&[kk[0] + dx, kk[1] + dy, kk[2] + dz])
                        .into_iter()
                        .flatten()
                    {
                        // along the normal from the point touched, out to this ball's skin
                        let v = [0, 1, 2].map(|i| p[i] - mid[i]);
                        let along = v[0] * nrm[0] + v[1] * nrm[1] + v[2] * nrm[2];
                        let across2 = v[0] * v[0] + v[1] * v[1] + v[2] * v[2] - along * along;
                        if across2 < ball * ball {
                            left = left.min(ball + along - (ball * ball - across2).sqrt());
                        }
                    }
                }
            }
        }
        if left > worst.0 {
            worst = (left, [x, a, rho - ball]);
        }
    }
    (worst.0, worst.1, n)
}

fn offsets(tps: &[Toolpath]) -> Vec<f64> {
    tps.iter()
        .flat_map(|t| &t.moves)
        .filter_map(|m| match m {
            Move::YOffset { y, .. } => Some(*y),
            _ => None,
        })
        .collect()
}

#[test]
fn every_side_of_every_dome_and_dish_has_the_scallop_asked_for() {
    for f in [0.3, 0.7] {
        let target = target_scallop(f);
        let j = job(vec![
            rough(),
            finish(f, json!({"follow_walls": std::env::var("FW").is_ok()})),
        ]);
        let t0 = std::time::Instant::now();
        let tps = plan(&j);
        eprintln!(
            "finish {f}: planned in {:.2} s, {:.0} s",
            t0.elapsed().as_secs_f64(),
            seconds(&j, &tps, 1)
        );
        let pts = centres(&tps, 1, BALL);
        for k in 0..4 {
            // (to where the ball touches the groove's floor)
            let (d, h) = (
                sides(&pts, k, false, 5.0, 60.0).map(|v| v / target),
                sides(&pts, k, true, 5.0, 60.0).map(|v| v / target),
            );
            eprintln!("dome {k}: {d:.2?}  dish {h:.2?}");
            for v in d.into_iter().chain(h) {
                assert!((v - 1.0).abs() <= 0.2, "dome {k}: {d:?} dish {h:?}");
            }
        }
    }
}

#[test]
fn nothing_is_gouged_nothing_more_is_left_and_the_gcode_is_clean() {
    let f = 0.6;
    let target = target_scallop(f);
    let j = job(vec![
        rough(),
        finish(f, json!({"follow_walls": std::env::var("FW").is_ok()})),
    ]);
    let mesh = load_mesh(&j, &dir()).unwrap().unwrap();
    let tps = plan(&j);
    let g = marcam::gouge_check(&j, &tps, Some(&mesh)).unwrap();
    assert!(
        g.iter()
            .all(|r| r.moves_checked > 1000 && r.max_depth < 0.03),
        "{g:?}"
    );
    let profile = marcam::profiles::builtin_machine("makera-z1-4axis").unwrap();
    for tp in &tps {
        let issues = verify_gcode(&post(tp, &profile.post), &limits_for(tp, &profile.post));
        assert!(
            issues.is_empty(),
            "{:?}",
            issues.iter().map(|i| i.to_string()).collect::<Vec<_>>()
        );
        assert!(
            !tp.notes.iter().any(|n| n.contains("Warning")),
            "{:?}",
            tp.notes
        );
    }
    // no rapid through the bar, no shank or holder in it, the tool where the machine has it
    let grid = marcam::sim::Grid::new(-50.0, 2.0, 0.2, 360);
    let mut st = marcam::sim::RadialMap::of_job(grid, &j);
    let cutters = |t: u32| j.tool(t).and_then(|d| marcam::cutter_for(t, d.shape).ok());
    let bodies = |t: u32| j.tool(t).map(marcam::collision::ToolBody::of);
    for tp in &tps {
        let (stats, rep) = marcam::collision::simulate_rotary(
            &mut st,
            tp,
            &cutters,
            &bodies,
            0.1,
            (12.7, -60.0, 0.0),
            false,
            None,
        );
        assert!(stats.rapid_hits.is_empty(), "{:?}", stats.rapid_hits);
        assert_eq!(rep.count, 0, "{:?}", rep.collisions.first());
    }
    // every move as the machine makes it: the whole cutter, off the axis, clear of the part
    let drop = OffsetDrop::new(&mesh, Cutter::Ball { radius: BALL });
    let mut a = 0.0;
    let mut off_axis = 0;
    for m in marcam::post::offset_poses(&tps[0].moves, tps[0].ramp_angle) {
        if let Move::Pose { tip, axis, .. } = m {
            a = marcam::kinematics::solve_a(axis, a).unwrap();
            let q = marcam::kinematics::to_machine(tip, a);
            let deep = drop.tip(q[0], a, q[1], 0.0) - q[2];
            assert!(deep < 0.03, "{deep} at {q:?} A {a}");
            off_axis += usize::from(q[1].abs() > 0.5);
        }
    }
    assert!(off_axis > 10_000, "{off_axis}");
    // all of the surface
    let pts = centres(&tps, 1, BALL);
    let dc = DropCutter::new(&mesh, Cutter::Ball { radius: BALL });
    let (left, at, n) = left_over(&dc, &pts, [-45.9, -0.1], BALL);
    eprintln!("{n} points, the most left {left:.4} at {at:?} (asked {target:.4})");
    assert!(n > 25_000, "{n}");
    assert!(
        left <= 1.1 * target,
        "{left:.4} left at {at:?}, asked {target:.4}"
    );
}

/// A bar's round surface is where a ball over the axis cuts with its tip all along: the tool stands
/// off the axis there, and not where it is told not to; what the ball takes is the same.
#[test]
fn the_tool_stands_off_the_axis_where_the_ball_would_cut_with_its_tip() {
    let band = json!({"x_range": [-46.0, -42.5]});
    let with = plan(&job(vec![rough(), finish(0.6, band.clone())]));
    assert!(
        offsets(&with).iter().any(|y| y.abs() > 1.5),
        "{:?}",
        offsets(&with)
    );
    // (back over the axis at the end)
    assert_eq!(offsets(&with).last(), Some(&0.0));
    let profile = marcam::profiles::builtin_machine("makera-z1-4axis").unwrap();
    let g = post(&with[0], &profile.post);
    assert!(g.contains("Y1.58") || g.contains("Y-1.58"));
    let mut b = band.clone();
    b["y_offset"] = json!(0.0);
    let without = plan(&job(vec![rough(), finish(0.6, b.clone())]));
    assert!(offsets(&without).is_empty());
    let cut = |t: &[Toolpath]| {
        t.iter()
            .flat_map(|t| &t.moves)
            .filter_map(|m| match *m {
                Move::Cut { x, r, a, .. } => Some([x, r, a]),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    // (a move or two onto the first pass)
    assert!(cut(&with).len().abs_diff(cut(&without).len()) <= 4);
    // less, and no more than the ball's radius
    b["y_offset"] = json!(0.8);
    let less = offsets(&plan(&job(vec![rough(), finish(0.6, b.clone())])));
    assert!(
        less.iter().all(|y| y.abs() <= 0.8) && less.iter().any(|y| y.abs() > 0.7),
        "{less:?}"
    );
    b["y_offset"] = json!(2.0);
    let j = job(vec![rough(), finish(0.6, b)]);
    let mesh = load_mesh(&j, &dir()).unwrap();
    let e = plan_with_mesh(&j, mesh.as_ref()).unwrap_err().to_string();
    assert!(e.contains("ball's radius"), "{e}");
}

/// One cell of the test bar: its own X and A range. Nothing is cut outside it, and the seam of
/// the A axis (dome 1 stands on it) is no edge.
#[test]
fn a_cell_of_the_bar_is_cut_in_its_x_and_a_range() {
    let x = [-25.0, -5.0];
    let t = plan(&job(vec![
        rough(),
        finish(0.6, json!({"x_range": x, "a_range": [-45.0, 45.0]})),
    ]));
    let pts = centres(&t, 1, BALL);
    let target = target_scallop(0.6);
    let d = sides(&pts, 0, false, 5.0, 60.0);
    assert!(d.iter().all(|v| (v / target - 1.0).abs() <= 0.2), "{d:?}");
    // (a lead may reach past it)
    let lead = 2.2;
    for p in &pts {
        let a = p[1].atan2(p[2]).to_degrees();
        let past = (a.abs() - 45.0).max(0.0).to_radians() * p[1].hypot(p[2]);
        assert!(
            past < lead && p[0] > x[0] - lead && p[0] < x[1] + lead,
            "{p:?}"
        );
    }
}

/// A plain round band is one helix: never off the surface but at its ends, A turning one way.
#[test]
fn a_round_band_is_one_helix() {
    let t = plan(&job(vec![
        rough(),
        finish(0.6, json!({"x_range": [-46.0, -42.5]})),
    ]));
    let (mut on, mut rapids, mut a, mut back) = (false, 0, 0.0, 0);
    for m in &t[0].moves {
        match *m {
            Move::Operation { id, .. } => on = id == 1,
            Move::Rapid { a: Some(q), .. } if on => {
                rapids += 1;
                a = q;
            }
            Move::Cut { a: q, .. } if on => {
                back += usize::from(q < a - 1e-6);
                a = q;
            }
            _ => {}
        }
    }
    assert!(rapids <= 4 && back == 0, "{rapids} {back}");
}

#[test]
fn a_tapered_ball_stock_to_leave_and_the_best_finish_plan_clean() {
    for (f, extra) in [
        (0.6, json!({"tool": 3, "x_range": [-25.0, -5.0]})),
        (
            0.6,
            json!({"leave_radial": 0.1, "leave_axial": 0.1, "finish_depth": 0.1}),
        ),
        (0.0, json!({})),
    ] {
        let j = job(vec![rough(), finish(f, extra.clone())]);
        let mesh = load_mesh(&j, &dir()).unwrap().unwrap();
        let t0 = std::time::Instant::now();
        let tps = plan(&j);
        eprintln!(
            "{extra}: {:.1} s, {} moves, {:?}",
            t0.elapsed().as_secs_f64(),
            tps[0].moves.len(),
            offsets(&tps)
        );
        let g = marcam::gouge_check(&j, &tps, Some(&mesh)).unwrap();
        assert!(g.iter().all(|r| r.max_depth < 0.03), "{extra}: {g:?}");
    }
}

#[test]
fn a_flat_tool_is_refused_and_a_bar_not_roughed_is_said() {
    let j = job(vec![rough(), finish(0.6, json!({"tool": 1}))]);
    let mesh = load_mesh(&j, &dir()).unwrap();
    assert!(plan_with_mesh(&j, mesh.as_ref()).is_err());
    let mut f = finish(1.0, json!({"x_range": [-25.0, -5.0]}));
    f["id"] = json!("op1");
    let t = plan(&job(vec![f]));
    assert!(
        t[0].notes
            .iter()
            .any(|n| n.contains("add a rotary roughing")),
        "{:?}",
        t[0].notes
    );
}

/// The test bar's own project: every cell planned, clean.
#[test]
fn the_test_bars_project_plans_clean() {
    let d = dir();
    let text = std::fs::read_to_string(d.join("dome_bar.marcam.toml")).unwrap();
    let libs = marcam::profiles::builtin_libraries();
    let j = marcam::project::jobs_from_any_with(&text, &libs, &|s| s.load(&d).ok())
        .unwrap()
        .remove(0)
        .1;
    let mesh = load_mesh(&j, &d).unwrap().unwrap();
    let tps = plan_with_mesh(&j, Some(&mesh)).unwrap();
    let g = marcam::gouge_check(&j, &tps, Some(&mesh)).unwrap();
    assert!(g.iter().all(|r| r.max_depth < 0.03), "{g:?}");
    let profile = marcam::profiles::builtin_machine("makera-z1-4axis").unwrap();
    for tp in &tps {
        let issues = verify_gcode(&post(tp, &profile.post), &limits_for(tp, &profile.post));
        assert!(
            issues.is_empty(),
            "{:?}",
            issues.first().map(|i| i.to_string())
        );
    }
    for (op, (k, f)) in (1..=4).zip([(0, 0.301), (1, 0.699), (2, 0.301), (3, 0.699)]) {
        let target = target_scallop(f);
        for dish in [false, true] {
            let pts = centres(&tps, op + if dish { 4 } else { 0 }, BALL);
            let s = sides(&pts, k, dish, 5.0, 55.0);
            assert!(
                s.iter().all(|v| (v / target - 1.0).abs() <= 0.2),
                "{k} {dish}: {s:?}"
            );
        }
    }
}

/// (Mar: "holder/shank clearance for simultaneous Y/A moves: check shank and holder against the
/// blades and lean off only as far as is safe") the dome bar finished with a ball whose 6 mm shank
/// starts 1 mm above its tip: off the axis beside a dome the shank would meet it; it leans less
/// there, or not at all, and the collision check finds the shank clear.
#[test]
fn off_the_axis_only_as_far_as_the_shank_stays_clear() {
    let long = offsets(&plan(&job(vec![rough(), finish(0.6, json!({}))])));
    let mut short = finish(0.6, json!({}));
    short["tool"] = json!(4);
    let j = job(vec![rough(), short]);
    let tps = plan(&j);
    let short = offsets(&tps);
    // how far off it goes, all told: the leaning regions' offsets added up
    let sum = |o: &[f64]| o.iter().map(|y| y.abs()).sum::<f64>();
    eprintln!(
        "leans: long flutes {} regions {:.2} mm; 6 mm shank {} regions {:.2} mm",
        long.len(),
        sum(&long),
        short.len(),
        sum(&short)
    );
    assert!(sum(&long) > 1.5);
    assert!(sum(&short) < sum(&long), "{short:?}");
    // (so short a tool, its shank 6 mm, meets the domes over the axis too: leaning adds no collision to those)
    let profile = marcam::profiles::builtin_machine("makera-z1-4axis").unwrap();
    let hits = |j: &Job, t: &[Toolpath]| {
        marcam::collision_check(j, t, &profile.post)
            .unwrap()
            .iter()
            .map(|h| h.count)
            .sum::<usize>()
    };
    let mut upright = finish(0.6, json!({"y_offset": 0.0}));
    upright["tool"] = json!(4);
    let ju = job(vec![rough(), upright]);
    let (leaning, over_axis) = (hits(&j, &tps), hits(&ju, &plan(&ju)));
    eprintln!("shank collisions: leaning {leaning}, over the axis {over_axis}");
    assert!(leaning <= over_axis, "{leaning} > {over_axis}");
}

/// What the finishing operation's rapids come to: the seconds of its G0 moves, and how many
/// there are (by the program as posted for the machine, timed as the estimate times it).
fn rapids(job: &Job, tps: &[Toolpath], op: u32) -> (f64, usize) {
    let profile = marcam::profiles::builtin_machine(job.machine.as_deref().unwrap()).unwrap();
    let dy = marcam::estimate::Dynamics::from_profile(&profile);
    let (mut s, mut n) = (0.0, 0);
    for tp in tps {
        let (text, marks) = post::post_marked(tp, &profile.post);
        let est = marcam::estimate::estimate_gcode(&text, &dy);
        let lines: Vec<&str> = text.lines().collect();
        for (k, m) in marks.iter().enumerate() {
            if m.0 != op {
                continue;
            }
            let end = marks.get(k + 1).map_or(lines.len(), |m| m.2);
            for (l, line) in lines.iter().enumerate().take(end).skip(m.2) {
                if line.starts_with("G0") {
                    s += est.per_line.get(l).copied().unwrap_or(0.0);
                    n += 1;
                }
            }
        }
    }
    (s, n)
}

/// (Mar's impeller, rotary adaptive finish: 12 of its 72 minutes were rapids, 10 of them between
/// passes, most of that A turning at its 1,800 deg/min rapid rate to the next pass's start, up at
/// the safe radius and down again.) A link to a pass that is a turn away goes low over the
/// material at the feed when that is quicker than the rapid, A's own rapid rate counted: the
/// rapids of the operation are well below what they were, the bar is as clean as before (nothing
/// gouged, no rapid through it, no shank in it, the same surface cut) and the operation is no
/// slower.
#[test]
fn passes_a_turn_apart_are_linked_low_not_by_a_slow_rapid_at_the_safe_radius() {
    // (as it was: 137 s of rapids in 4,105 s at finish 0.3, upright; 176 s in 3,488 s at 0.9,
    // the walls faced; tool 4, the short ball with a 6 mm shank, 131 s in 4,014 s at 0.3, whose 8,917 shank collisions are the cuts' own and no more)
    for (f, walls, tool, was, op_was, most, hits) in [
        (0.3, false, 2, 137.1, 4105.0, 0.65, 0),
        (0.9, true, 2, 176.2, 3488.0, 0.85, 0),
        (0.3, false, 4, 130.9, 4014.5, 0.6, 8917),
    ] {
        let mut fin = finish(f, json!({"follow_walls": walls}));
        fin["tool"] = json!(tool);
        let j = job(vec![rough(), fin]);
        let tps = plan(&j);
        let (s, n) = rapids(&j, &tps, 1);
        let total = seconds(&j, &tps, 1);
        eprintln!("finish {f}: rapids {s:.1} s of {total:.1} s, {n} moves (were {was} s)");
        assert!(s < most * was, "{s} s of rapids, were {was}");
        assert!(total < 1.01 * op_was, "{total} s, was {op_was}");
        // (the links' low hops put nothing in the bar: no rapid through it, no shank or holder in
        // it, nothing gouged, no warning)
        let mesh = load_mesh(&j, &dir()).unwrap().unwrap();
        let g = marcam::gouge_check(&j, &tps, Some(&mesh)).unwrap();
        assert!(
            g.iter()
                .all(|r| r.moves_checked > 1000 && r.max_depth < 0.03),
            "{g:?}"
        );
        let grid = marcam::sim::Grid::new(-50.0, 2.0, 0.2, 360);
        let mut st = marcam::sim::RadialMap::of_job(grid, &j);
        let cutters = |t: u32| j.tool(t).and_then(|d| marcam::cutter_for(t, d.shape).ok());
        let bodies = |t: u32| j.tool(t).map(marcam::collision::ToolBody::of);
        for tp in &tps {
            let (stats, rep) = marcam::collision::simulate_rotary(
                &mut st,
                tp,
                &cutters,
                &bodies,
                0.1,
                (12.7, -60.0, 0.0),
                false,
                None,
            );
            assert!(stats.rapid_hits.is_empty(), "{:?}", stats.rapid_hits);
            eprintln!("tool {tool}: {} shank or holder collisions", rep.count);
            assert!(rep.count <= hits, "{:?}", rep.collisions.first());
            assert!(
                !tp.notes.iter().any(|n| n.contains("Warning")),
                "{:?}",
                tp.notes
            );
        }
    }
}
