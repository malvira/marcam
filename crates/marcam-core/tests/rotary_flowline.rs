//! Rotary flowline on a finned hub (an impeller's blades, simplified): four fins twisting
//! round the axis along X. Its channels found between them, each finished with passes that
//! follow its twist (A and X together), without leaving it; clean of the part.

use marcam::job::Job;
use marcam::{Mesh, Move};
use serde_json::{json, Value};
use std::path::PathBuf;

/// The fins' twist (degrees per mm along X).
const TWIST: f64 = 2.0;

fn quad(t: &mut Vec<[[f64; 3]; 3]>, p: [[f64; 3]; 4]) {
    t.push([p[0], p[1], p[2]]);
    t.push([p[0], p[2], p[3]]);
}

/// A hub of radius 6 from X -30 to 0, and four fins out to radius 12, 2 mm thick, twisting.
fn finned() -> Mesh {
    fins(4)
}

/// The hub with `n` fins, evenly round.
fn fins(n_fins: usize) -> Mesh {
    let mut t = Vec::new();
    let n = 72;
    let at = |x: f64, r: f64, th: f64| [x, r * th.cos(), r * th.sin()];
    for i in 0..n {
        let (a0, a1) = (
            i as f64 * std::f64::consts::TAU / n as f64,
            (i + 1) as f64 * std::f64::consts::TAU / n as f64,
        );
        quad(
            &mut t,
            [
                at(-30.0, 6.0, a0),
                at(-30.0, 6.0, a1),
                at(0.0, 6.0, a1),
                at(0.0, 6.0, a0),
            ],
        );
    }
    for k in 0..n_fins {
        for j in 0..60 {
            let (x0, x1) = (-30.0 + j as f64 * 0.5, -30.0 + (j + 1) as f64 * 0.5);
            let th = |x: f64| (360.0 / n_fins as f64 * k as f64 + TWIST * (x + 30.0)).to_radians();
            // a fin's corner: radius r, v across its thickness, at X x
            let c = |x: f64, r: f64, v: f64| {
                let a = th(x);
                [x, r * a.cos() - v * a.sin(), r * a.sin() + v * a.cos()]
            };
            // (each face wound to face out: the +v side the other way round)
            for (r0, r1, v0, v1) in [(6.0, 12.0, -1.0, -1.0), (12.0, 12.0, -1.0, 1.0)] {
                quad(
                    &mut t,
                    [c(x0, r0, v0), c(x0, r1, v1), c(x1, r1, v1), c(x1, r0, v0)],
                );
            }
            quad(
                &mut t,
                [
                    c(x1, 6.0, 1.0),
                    c(x1, 12.0, 1.0),
                    c(x0, 12.0, 1.0),
                    c(x0, 6.0, 1.0),
                ],
            );
        }
    }
    Mesh {
        triangles: t,
        faces: Vec::new(),
    }
}

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn job(extra: Value) -> Job {
    let text = std::fs::read_to_string(root().join("examples/knob/knob.job.json")).unwrap();
    let mut v: Value = serde_json::from_str(&text).unwrap();
    v["stock"] = json!({"radius": 13.0, "length": 40.0});
    v["tools"]
        .as_array_mut()
        .unwrap()
        .push(json!({"number": 3, "description": "3.175 ball",
        "kind": "ball", "diameter": 3.175, "flute_length": 12.0}));
    let mut op = json!({"type": "rotary_flowline", "tool": 3, "x_range": [-28.0, -2.0],
        "stepover_mm": 0.5, "feed": 600.0, "plunge_feed": 100.0, "smoothing": 0.0});
    for (k, x) in extra.as_object().unwrap() {
        op[k] = x.clone();
    }
    v["programs"] = json!([{"name": "p", "title": "p", "operations": [op]}]);
    Job::from_json(&v.to_string()).unwrap()
}

#[test]
fn the_fins_channels_are_found_and_followed_round() {
    let mesh = finned();
    let j = job(json!({}));
    let tps = marcam::plan_with_mesh(&j, Some(&mesh)).unwrap();
    let g = marcam::gouge_check(&j, &tps, Some(&mesh)).unwrap();
    let deepest = g.iter().map(|r| r.max_depth).fold(0.0, f64::max);
    assert!(deepest < 0.01, "{deepest} mm into the part");
    // its moves: one plunge per channel (four), A and X together along them
    let moves = &tps[0].moves;
    let plunges = moves
        .iter()
        .filter(|m| matches!(m, Move::Plunge { .. }))
        .count();
    assert_eq!(plunges, 4, "plunges");
    let cuts: Vec<[f64; 3]> = moves
        .iter()
        .filter_map(|m| match *m {
            Move::Cut { x, r, a, .. } => Some([x, r, a]),
            _ => None,
        })
        .collect();
    let along = cuts
        .windows(2)
        // (one move along a pass: not from one channel's last cut to the next one's first)
        .filter(|w| (w[1][0] - w[0][0]).abs() > 0.1 && (w[1][0] - w[0][0]).abs() < 1.0)
        .collect::<Vec<_>>();
    assert!(along.len() > 500);
    // following the twist: along X, A turns with it (the tool's A is 90 - the part's angle,
    // so against it), as the fins do
    for w in &along {
        let rate = (w[1][2] - w[0][2]) / (w[1][0] - w[0][0]);
        assert!(
            (rate + TWIST).abs() < 0.6,
            "A turns {rate:.2} a mm along X, not {}: {:?}",
            -TWIST,
            w
        );
    }
    // on the hub between the fins, never on a fin's top
    assert!(
        cuts.iter().all(|c| c[1] < 7.05),
        "a cut at radius {:.2}",
        cuts.iter().map(|c| c[1]).fold(0.0, f64::max)
    );
}

#[test]
fn no_channel_where_there_are_no_walls() {
    // a plain cylinder: no walls, nothing to follow
    let mesh = finned();
    let hub = Mesh {
        triangles: mesh.triangles[..144].to_vec(),
        faces: Vec::new(),
    };
    let tps = marcam::plan_with_mesh(&job(json!({})), Some(&hub)).unwrap();
    assert!(!tps[0].moves.iter().any(|m| matches!(m, Move::Cut { .. })));
    assert!(
        tps[0].notes.iter().any(|n| n.contains("no channel")),
        "{:?}",
        tps[0].notes
    );
}

#[test]
fn sector_wide_passes_climb_the_fins_along_their_twist() {
    let mesh = finned();
    let j = job(json!({"span": "sector", "stepover_mm": 1.0}));
    let tps = marcam::plan_with_mesh(&j, Some(&mesh)).unwrap();
    let g = marcam::gouge_check(&j, &tps, Some(&mesh)).unwrap();
    let deepest = g.iter().map(|r| r.max_depth).fold(0.0, f64::max);
    assert!(deepest < 0.01, "{deepest} mm into the part");
    let cuts: Vec<[f64; 3]> = tps[0]
        .moves
        .iter()
        .filter_map(|m| match *m {
            Move::Cut { x, r, a, .. } => Some([x, r, a]),
            _ => None,
        })
        .collect();
    // over the fins' tops (radius 12) as well as the hub between them
    let top = cuts.iter().map(|c| c[1]).fold(0.0, f64::max);
    let low = cuts.iter().map(|c| c[1]).fold(f64::INFINITY, f64::min);
    assert!(top > 11.9 && low < 6.1, "radius {low:.2}..{top:.2}");
    // still one plunge a sector, along the twist
    let plunges = tps[0]
        .moves
        .iter()
        .filter(|m| matches!(m, Move::Plunge { .. }))
        .count();
    assert_eq!(plunges, 4);
    let along: Vec<_> = cuts
        .windows(2)
        .filter(|w| (w[1][0] - w[0][0]).abs() > 0.1 && (w[1][0] - w[0][0]).abs() < 1.0)
        .collect();
    let mean = along
        .iter()
        .map(|w| (w[1][2] - w[0][2]) / (w[1][0] - w[0][0]))
        .sum::<f64>()
        / along.len() as f64;
    assert!((mean + TWIST).abs() < 0.2, "A turns {mean:.2} a mm along X");
}

/// (found by tests/nc_sanity_full.rs) Blade sides both with a 1 mm ball: a feed move turning more
/// than a degree was split where the tool backs off the wall, and the back-off put the middle at
/// or past an end: the move split into itself until the stack ran out. It plans, clean.
#[test]
fn both_blade_sides_with_a_1_mm_ball_plan() {
    let mesh = finned();
    let mut j = job(json!({"sides": "both", "stepover_mm": 1.5, "plunge_feed": 60.0}));
    for t in &mut j.tools {
        if t.number == 3 {
            t.shape = marcam::job::ToolShape::Ball { diameter: 1.0 };
            t.flute_length = Some(6.0);
        }
    }
    // (on a thread of its own: the old failure took the process down)
    let tps = std::thread::Builder::new()
        .stack_size(8 << 20)
        .spawn(move || {
            let tps = marcam::plan_with_mesh(&j, Some(&mesh)).unwrap();
            let g = marcam::gouge_check(&j, &tps, Some(&mesh)).unwrap();
            let deepest = g.iter().map(|r| r.max_depth).fold(0.0, f64::max);
            assert!(deepest < 0.01, "{deepest} mm into the part");
            tps
        })
        .unwrap()
        .join()
        .unwrap();
    assert!(
        tps[0]
            .moves
            .iter()
            .filter(|m| matches!(m, Move::Pose { feed: Some(_), .. }))
            .count()
            > 1000
    );
}

/// (Mar: "'face the walls' doesn't seem to vary Y") Blade sides both with a typed Y offset and Face
/// the walls on (the default): Y varies along the passes from each side's offset, not only the
/// offset's two Ys (it did only with the offset worked out); clean of the part.
#[test]
fn facing_the_walls_varies_y_from_a_typed_offset() {
    let mesh = finned();
    let ys = |extra: Value| {
        let j = job(extra.clone());
        let tps =
            marcam::plan_with_mesh(&j, Some(&mesh)).unwrap_or_else(|e| panic!("{extra}: {e}"));
        let g = marcam::gouge_check(&j, &tps, Some(&mesh)).unwrap();
        let deepest = g.iter().map(|r| r.max_depth).fold(0.0, f64::max);
        assert!(deepest < 0.01, "{extra}: {deepest} mm into the part");
        // (the tool upright in the machine: its Y the tip's distance off the axis's radial line)
        let mut seen = std::collections::BTreeSet::new();
        for m in &tps[0].moves {
            if let Move::Pose {
                tip,
                axis,
                feed: Some(_),
            } = *m
            {
                let y = tip[2] * axis[1] - tip[1] * axis[2];
                seen.insert((y * 100.0).round() as i64);
            }
        }
        seen.len()
    };
    let faced = ys(json!({"sides": "both", "y_offset": 2.0}));
    let fixed = ys(json!({"sides": "both", "y_offset": 2.0, "follow_walls": false}));
    eprintln!("typed offset: facing the walls {faced} Ys, not {fixed}");
    assert!(fixed <= 2, "{fixed} Ys with Face the walls off");
    assert!(faced > 20, "{faced} Ys facing the walls");
}

/// (Mar: "flowline finishing with both offsets looks pretty good but it leaves a gap in the
/// middle") Blade sides both with a Y offset: the two sides' passes meet in the middle of each
/// channel's floor. Each stopped halfway between its channel's edges in its own A, and off the axis
/// the ball's centre is well round from the A it is under, the other way for the other side: a
/// strip down the middle of every floor uncut. Clean of the part.
#[test]
fn both_blade_sides_meet_in_the_middle_of_the_floor() {
    let mesh = finned();
    // (4 mm off: halfway in each side's own A, 11 degrees of floor between the two sides' last
    // passes, three stepovers)
    let j = job(json!({"sides": "both", "y_offset": 4.0}));
    let tps = marcam::plan_with_mesh(&j, Some(&mesh)).unwrap();
    let g = marcam::gouge_check(&j, &tps, Some(&mesh)).unwrap();
    let deepest = g.iter().map(|r| r.max_depth).fold(0.0, f64::max);
    assert!(deepest < 0.01, "{deepest} mm into the part");
    let ball = 3.175 / 2.0;
    // the ball's centres on the floor (the hub, radius 6): X and part angle (the tool turned to
    // face the walls turns about the ball's centre: it stays where it is)
    let centres: Vec<(f64, f64)> = tps[0]
        .moves
        .iter()
        .filter_map(|m| match *m {
            Move::Pose {
                tip,
                axis,
                feed: Some(_),
            } => {
                let c = [0, 1, 2].map(|k| tip[k] + ball * axis[k]);
                (c[1].hypot(c[2]) < 6.0 + ball + 0.2).then(|| (c[0], c[1].atan2(c[2]).to_degrees()))
            }
            _ => None,
        })
        .collect();
    for want in [-22.0, -15.0, -8.0] {
        // (the passes' X samples: the one nearest)
        let x = centres
            .iter()
            .map(|c| c.0)
            .min_by(|p, q| (p - want).abs().total_cmp(&(q - want).abs()))
            .unwrap();
        let mut at: Vec<f64> = centres
            .iter()
            .filter(|c| (c.0 - x).abs() < 1e-6)
            .map(|c| c.1.rem_euclid(360.0))
            .collect();
        at.sort_by(f64::total_cmp);
        // the gaps round the floor but those across a fin (2 mm thick, the ball's diameter more:
        // over 30 degrees at the ball's centre)
        let mut widest: f64 = 0.0;
        for (k, p) in at.iter().enumerate() {
            let q = at[(k + 1) % at.len()];
            let d = (q - p).rem_euclid(360.0);
            if d < 30.0 {
                widest = widest.max(d);
            }
        }
        // (a stepover round the floor, in degrees, and a little)
        let step = (0.5 / (6.0 + ball)).to_degrees();
        eprintln!("X {x:.2}: {} centres on the floor, the widest gap between passes {widest:.2} degrees (a stepover {step:.2})", at.len());
        assert!(
            widest < 1.5 * step,
            "X {x:.2}: a gap of {widest:.2} degrees on the floor"
        );
    }
}

/// (Mar: "rotary rest finishing: after flowline, finish only what a bigger ball couldn't reach,
/// with a smaller ball") the fins' channels finished by a 6 mm ball, then rest finished by the
/// 3.175 mm one: it cuts only where it reaches deeper (along the fins' roots, where the 6 mm ball
/// stood off), a fraction of a full flowline, clean of the part.
#[test]
fn a_rest_flowline_cuts_only_what_the_bigger_ball_could_not_reach() {
    let mesh = finned();
    let with_big = |extra: Value| {
        let mut j = job(extra);
        let mut t = j.tool(3).unwrap().clone();
        t.number = 4;
        t.shape = marcam::job::ToolShape::Ball { diameter: 6.0 };
        j.tools.push(t);
        j
    };
    let cuts = |j: &Job| {
        let tps = marcam::plan_with_mesh(j, Some(&mesh)).unwrap();
        let g = marcam::gouge_check(j, &tps, Some(&mesh)).unwrap();
        let deepest = g.iter().map(|r| r.max_depth).fold(0.0, f64::max);
        assert!(deepest < 0.01, "{deepest} mm into the part");
        let c: Vec<[f64; 3]> = tps[0]
            .moves
            .iter()
            .filter_map(|m| match *m {
                Move::Cut { x, r, a, .. } => Some([x, r, a]),
                _ => None,
            })
            .collect();
        (c, tps[0].notes.clone())
    };
    let (full, _) = cuts(&with_big(json!({})));
    let (rest, notes) = cuts(&with_big(json!({"rest_tool": 4})));
    eprintln!("full {} cuts, rest {} cuts", full.len(), rest.len());
    assert!(!rest.is_empty(), "{notes:?}");
    assert!(
        rest.len() * 2 < full.len(),
        "{} of {}",
        rest.len(),
        full.len()
    );
    // the rest is in the corners: within the 6 mm ball's radius of a fin's side (its angle at that
    // X off the nearest fin by less than what 3 mm round the hub turns)
    let near_fin = |c: &[f64; 3]| {
        let fin = (TWIST * (c[0] + 30.0)).rem_euclid(90.0);
        // (the tool's A is 90 - the part's angle: see the test above)
        let part = (90.0 - c[2]).rem_euclid(90.0);
        let off = (part - fin).rem_euclid(90.0);
        // (4 mm round the hub at radius 6: the fin's half thickness and the big ball's radius)
        off.min(90.0 - off) < (4.0 / 6.0_f64).to_degrees()
    };
    let far = rest.iter().filter(|c| !near_fin(c)).count();
    assert!(
        far * 10 < rest.len(),
        "{far} of {} rest cuts away from the fins",
        rest.len()
    );
}

/// Wall finishing facing the walls (on by default) in channels narrower than the ball: ten fins,
/// 1.8 mm apart at the hub, a 3.175 mm ball. It turned to one wall at one point and the other at
/// the next, the A axis swinging some 30 degrees back and forth every 0.06 mm, and was refused as
/// past its planning budget. Planned, clean, and turning about as much as with the walls not faced.
#[test]
fn wall_finishing_facing_the_walls_in_channels_narrower_than_the_ball() {
    let mesh = fins(10);
    let plan = |extra: Value| {
        let j = job(extra.clone());
        let tps =
            marcam::plan_with_mesh(&j, Some(&mesh)).unwrap_or_else(|e| panic!("{extra}: {e}"));
        let g = marcam::gouge_check(&j, &tps, Some(&mesh)).unwrap();
        let deepest = g.iter().map(|r| r.max_depth).fold(0.0, f64::max);
        assert!(deepest < 0.01, "{extra}: {deepest} mm into the part");
        // (how far A turns, all told, along the feed moves: posed or cut)
        let pose_a = |axis: [f64; 3]| axis[2].atan2(axis[1]).to_degrees();
        let mut last: Option<f64> = None;
        let mut turned = 0.0;
        let mut feeds = 0;
        for m in &tps[0].moves {
            let (a, fed) = match *m {
                Move::Pose { axis, feed, .. } => (pose_a(axis), feed.is_some()),
                Move::Cut { a, .. } => (a, true),
                _ => {
                    last = None;
                    continue;
                }
            };
            if let (Some(l), true) = (last, fed) {
                turned += ((a - l + 180.0).rem_euclid(360.0) - 180.0).abs();
                feeds += 1;
            }
            last = Some(a);
        }
        (feeds, turned)
    };
    let faced = plan(json!({"type": "rotary_wall", "step_down": 0.5}));
    let upright = plan(json!({"type": "rotary_wall", "step_down": 0.5, "follow_walls": false}));
    eprintln!("facing the walls: {faced:?}; upright: {upright:?}");
    assert!(faced.0 > 1000, "{faced:?}");
    // (the floors faced as before, beside the walls; no swinging back and forth in the channels:
    // 675,000 degrees there before)
    assert!(faced.1 <= 2.0 * upright.1, "{faced:?} {upright:?}");
}

/// (Mar: "tapered ball support in rotary flowline and rotary wall, to reach deep narrow channels
/// without long flexy tools") the fins' channels with a tapered ball (1 mm tip, 4° a side, up to
/// 3.175 mm): followed as with a ball, every way of finishing them, clean of the part.
#[test]
fn a_tapered_ball_finishes_the_channels_and_the_walls() {
    let mesh = finned();
    let tapered = |extra: Value| {
        let mut j = job(extra);
        let t = j.tools.iter_mut().find(|t| t.number == 3).unwrap();
        t.shape = marcam::job::ToolShape::TaperedBall {
            tip_diameter: 1.0,
            taper_angle: 4.0,
            diameter: 3.175,
        };
        j
    };
    for extra in [
        json!({}),
        json!({"span": "sector"}),
        json!({"sides": "both"}),
        json!({"type": "rotary_wall", "step_down": 0.5}),
        json!({"type": "rotary_wall", "step_down": 0.5, "y_offset": 1.0}),
    ] {
        let j = tapered(extra.clone());
        let tps =
            marcam::plan_with_mesh(&j, Some(&mesh)).unwrap_or_else(|e| panic!("{extra}: {e}"));
        let cuts = tps[0]
            .moves
            .iter()
            .filter(|m| matches!(m, Move::Cut { .. } | Move::Pose { feed: Some(_), .. }))
            .count();
        let g = marcam::gouge_check(&j, &tps, Some(&mesh)).unwrap();
        let deepest = g.iter().map(|r| r.max_depth).fold(0.0, f64::max);
        eprintln!(
            "{extra}: {cuts} cuts, deepest {deepest:.4}, notes {:?}",
            tps[0].notes.iter().take(2).collect::<Vec<_>>()
        );
        assert!(cuts > 100, "{extra}: {cuts} cuts");
        assert!(deepest < 0.01, "{extra}: {deepest} mm into the part");
    }
}

/// (Mar: "tapered ball support in rotary flowline and rotary wall, to reach deep narrow channels
/// without long flexy tools") ten fins, their channels 1.8 mm wide at the hub: a 3.175 mm ball stays
/// a mm above the hub; a tapered ball of the same shank (1 mm tip, 4 degrees a side) finishes down to
/// it, its cone clear of the fins, with flowline and wall finishing both.
#[test]
fn a_tapered_ball_reaches_down_narrow_channels() {
    let mesh = fins(10);
    let lowest = |extra: Value, tapered: bool| {
        let mut j = job(extra.clone());
        if tapered {
            let t = j.tools.iter_mut().find(|t| t.number == 3).unwrap();
            t.shape = marcam::job::ToolShape::TaperedBall {
                tip_diameter: 1.0,
                taper_angle: 4.0,
                diameter: 3.175,
            };
        }
        let tps = marcam::plan_with_mesh(&j, Some(&mesh)).unwrap();
        let g = marcam::gouge_check(&j, &tps, Some(&mesh)).unwrap();
        let deepest = g.iter().map(|r| r.max_depth).fold(0.0, f64::max);
        assert!(deepest < 0.01, "{extra}: {deepest} mm into the part");
        let rs: Vec<f64> = tps[0]
            .moves
            .iter()
            .filter_map(|m| match *m {
                Move::Cut { r, .. } => Some(r),
                // (wall finishing facing the walls writes poses: the tip's distance from the axis)
                Move::Pose {
                    tip, feed: Some(_), ..
                } => Some(tip[1].hypot(tip[2])),
                _ => None,
            })
            .collect();
        assert!(rs.len() > 1000, "{extra}: {} cuts", rs.len());
        rs.into_iter().fold(f64::INFINITY, f64::min)
    };
    let flow = json!({});
    let wall = json!({"type": "rotary_wall", "step_down": 0.5});
    let (ball, tapered) = (lowest(flow.clone(), false), lowest(flow, true));
    eprintln!("flowline: the ball down to radius {ball:.3}, the tapered ball {tapered:.3}");
    assert!(ball > 6.9 && tapered < 6.05, "{ball} {tapered}");
    let (ball, tapered) = (lowest(wall.clone(), false), lowest(wall, true));
    eprintln!("wall: the ball down to radius {ball:.3}, the tapered ball {tapered:.3}");
    // (facing the walls, as wall finishing does by default, its floors reach as low as flowline's)
    assert!(ball > 6.9 && tapered < 6.05, "{ball} {tapered}");
}

/// (Mar: "fix the facing move count") wall finishing facing the walls writes about as many moves
/// as the passes need: on the four fins a level swung 30 degrees and back a degree at a time along
/// every pass (82,700 moves, 9.6 times the upright tool's), and on the ten fins every floor pass
/// split each move 14 times over and went down the narrow channels' middle seven times (1.1 million,
/// 73 times); clean of the part.
#[test]
fn wall_finishing_facing_the_walls_writes_the_moves_it_needs() {
    for (n, most) in [(4usize, 3.0), (10, 8.0)] {
        let mesh = fins(n);
        let count = |extra: Value| {
            let j = job(extra.clone());
            let tps = marcam::plan_with_mesh(&j, Some(&mesh))
                .unwrap_or_else(|e| panic!("{n} fins {extra}: {e}"));
            let g = marcam::gouge_check(&j, &tps, Some(&mesh)).unwrap();
            let deepest = g.iter().map(|r| r.max_depth).fold(0.0, f64::max);
            assert!(
                deepest < 0.01,
                "{n} fins {extra}: {deepest} mm into the part"
            );
            tps[0].moves.len()
        };
        let faced = count(json!({"type": "rotary_wall", "step_down": 1.0}));
        let upright =
            count(json!({"type": "rotary_wall", "step_down": 1.0, "follow_walls": false}));
        eprintln!("{n} fins: facing the walls {faced} moves, upright {upright}");
        assert!(
            faced as f64 <= most * upright as f64,
            "{n} fins: {faced} moves, upright {upright}"
        );
    }
}

#[test]
fn an_a_window_keeps_it_to_the_channels_there() {
    // (Mar, 2026-12-09: A limits on the rotary operations) A 0 to 180: the cuts only there,
    // clean of the part, fewer than all round
    let mesh = finned();
    let all = marcam::plan_with_mesh(&job(json!({})), Some(&mesh)).unwrap();
    let j = job(json!({"a_range": [0.0, 180.0]}));
    let tps = marcam::plan_with_mesh(&j, Some(&mesh)).unwrap();
    let g = marcam::gouge_check(&j, &tps, Some(&mesh)).unwrap();
    let deepest = g.iter().map(|r| r.max_depth).fold(0.0, f64::max);
    assert!(deepest < 0.01, "{deepest} mm into the part");
    let cuts = |t: &marcam::Toolpath| {
        t.moves
            .iter()
            .filter_map(|m| match *m {
                Move::Cut { a, .. } => Some(a),
                _ => None,
            })
            .collect::<Vec<f64>>()
    };
    let (n, kept) = (cuts(&all[0]).len(), cuts(&tps[0]));
    assert!(
        !kept.is_empty() && kept.len() < n,
        "{} cuts, all round {n}",
        kept.len()
    );
    for a in kept {
        assert!(a.rem_euclid(360.0) <= 180.0 + 1e-6, "a cut at A {a}");
    }
}
