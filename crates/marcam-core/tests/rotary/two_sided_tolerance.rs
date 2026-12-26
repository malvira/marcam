//! The tolerance both ways (`two_sided_tolerance`, review item C5): a straight move between two
//! points on the surface was split only where the surface rises above it by more than
//! `tolerance` (a gouge); where the surface falls away under it (the tool's path is convex there:
//! round a flat of a square bar, across a groove) the move stands off the part and leaves up to
//! its whole chord error. With the option the move is split there too, until it is within the
//! tolerance either way. Off (unset), the moves are as before.
//!
//! What each plan leaves is measured along its feed moves: points 1/16 apart along each move
//! between two points on the surface, as the machine goes (straight in X, Y, the tip's height and
//! A), against where the ball's tip stands on the part there (the drop-cutter's answer).

use marcam::dropcutter::{Cutter, OffsetDrop};
use marcam::job::Profile;
use marcam::{Job, Mesh, Move, Toolpath};
use serde_json::{json, Value};

const TOL: f64 = 0.005;

fn job(op: Value) -> Job {
    Job::from_json(
        &json!({"schema_version": "0.1", "name": "t", "stock": {"radius": 11.0, "length": 40.0},
            "clearance": 3.0, "spindle_rpm": 12000, "part": {"mesh": {"file": "p.stl"}},
            "tools": [{"number": 1, "description": "2 mm", "kind": "ball", "diameter": 2.0, "flute_length": 30.0}],
            "programs": [{"name": "p", "title": "p", "operations": [op]}]})
        .to_string(),
    )
    .unwrap()
}

fn with(mut op: Value, extra: Value) -> Value {
    op.as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    op
}

/// A square bar 10 mm across, along X from -20 to 0.
fn square_bar() -> Mesh {
    let (x0, x1, h) = (-20.0, 0.0, 5.0);
    let c = |i: usize| -> [f64; 3] {
        [
            if i & 1 == 0 { x0 } else { x1 },
            if i & 2 == 0 { -h } else { h },
            if i & 4 == 0 { -h } else { h },
        ]
    };
    let faces = [
        [0, 4, 6, 2],
        [1, 3, 7, 5],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 2, 3, 1],
        [4, 5, 7, 6],
    ];
    let mut t = Vec::new();
    for f in faces {
        t.push([c(f[0]), c(f[1]), c(f[2])]);
        t.push([c(f[0]), c(f[2]), c(f[3])]);
    }
    Mesh {
        triangles: t,
        faces: Vec::new(),
    }
}

/// The twisted test blades (`lean::bladed`, four, straight and upright) on a hub with a groove
/// round it: its radius 5.3 at X -26 and 0, 4.0 at X -13, straight between (a V the ball rounds).
fn grooved_hub() -> Mesh {
    let mut m = crate::lean::bladed(4, 0.0, [0.0, 0.0], 0.0);
    let hub = Profile {
        points: vec![[-26.0, 5.3], [-13.0, 4.0], [0.0, 5.3]],
        beyond_front: None,
    };
    m.triangles.extend(Mesh::revolve(&hub, 180).triangles);
    m
}

/// A plan, its G-code verified and gouge-checked; and how long it took.
fn plan(op: Value, mesh: &Mesh) -> (Vec<Toolpath>, f64) {
    let j = job(op.clone());
    let t0 = std::time::Instant::now();
    let tps = marcam::plan_with_mesh(&j, Some(mesh)).unwrap();
    let s = t0.elapsed().as_secs_f64();
    let profile = marcam::profiles::builtin_machine("makera-z1-4axis").unwrap();
    for tp in &tps {
        let issues = marcam::verify_gcode(
            &marcam::post(tp, &profile.post),
            &marcam::limits_for(tp, &profile.post),
        );
        assert!(issues.is_empty(), "{op}: {} issues", issues.len());
    }
    let g = marcam::gouge_check(&j, &tps, Some(mesh)).unwrap();
    assert!(g.iter().any(|r| r.moves_checked > 0), "nothing checked");
    for r in &g {
        assert!(r.max_depth < 0.01 && r.ops.is_empty(), "{op}: {r:?}");
    }
    (tps, s)
}

/// The feed points in order, each `(x, y, tip height, a)` in the machine's frame (the tool
/// upright), None after a rapid (a move from there is not a cut along the surface).
fn feed_points(tps: &[Toolpath]) -> Vec<Option<[f64; 4]>> {
    let (mut x, mut r, mut a) = (0.0, 0.0, 0.0);
    let mut out = Vec::new();
    for m in tps.iter().flat_map(|t| &t.moves) {
        match *m {
            Move::Rapid {
                x: nx,
                r: nr,
                a: na,
            } => {
                (x, r, a) = (nx.unwrap_or(x), nr.unwrap_or(r), na.unwrap_or(a));
                out.push(None);
            }
            Move::Plunge { r: nr, .. } => {
                r = nr;
                out.push(Some([x, 0.0, r, a]));
            }
            Move::Cut {
                x: nx,
                r: nr,
                a: na,
                ..
            } => {
                (x, r, a) = (nx, nr, na);
                out.push(Some([x, 0.0, r, a]));
            }
            Move::Pose { tip, axis, feed } => {
                // (upright: the axis is the spindle's turned back to the part by A)
                let pa = axis[1].atan2(axis[2]).to_degrees();
                let p = marcam::kinematics::to_machine(tip, pa);
                out.push(feed.map(|_| [p[0], p[1], p[2], pa]));
            }
            _ => {}
        }
    }
    out
}

/// How far the feed moves between two points on the part stand off it: the largest, and how
/// many moves stand off more than `2 * TOL`; also how many feed moves there are.
fn standoff(tps: &[Toolpath], mesh: &Mesh) -> (f64, usize, usize) {
    let od = OffsetDrop::new(mesh, Cutter::Ball { radius: 1.0 });
    let tip = |p: [f64; 4]| od.tip(p[0], p[3], p[1], 0.0);
    let pts = feed_points(tps);
    let (mut worst, mut over, mut moves) = (0.0f64, 0, 0);
    for w in pts.windows(2) {
        let (Some(p), Some(q)) = (w[0], w[1]) else {
            continue;
        };
        moves += 1;
        // (on the part at both ends, one Y: a cut along the surface, not a lead-in or a lift)
        if (p[2] - tip(p)).abs() > 1e-3 || (q[2] - tip(q)).abs() > 1e-3 || p[1] != q[1] {
            continue;
        }
        let mut most = 0.0f64;
        for k in 1..16 {
            let t = k as f64 / 16.0;
            let m = [0, 1, 2, 3].map(|i| p[i] + (q[i] - p[i]) * t);
            most = most.max(m[2] - tip(m));
        }
        worst = worst.max(most);
        over += usize::from(most > 2.0 * TOL);
    }
    (worst, over, moves)
}

/// Each `(name, off, on)`: the plan unset and with the option, what each leaves.
fn compare(name: &str, op: Value, mesh: &Mesh) -> ((f64, usize, usize), (f64, usize, usize)) {
    let (off, t_off) = plan(op.clone(), mesh);
    let (on, t_on) = plan(with(op, json!({"two_sided_tolerance": true})), mesh);
    let (a, b) = (standoff(&off, mesh), standoff(&on, mesh));
    eprintln!(
        "{name}: unset {:.4} mm at most, {} of {} moves over {:.3} ({t_off:.2} s); \
         two-sided {:.4} mm, {} of {} ({t_on:.2} s)",
        a.0,
        a.1,
        a.2,
        2.0 * TOL,
        b.0,
        b.1,
        b.2
    );
    (a, b)
}

/// Rings round a square bar, 10 degrees apart: round a flat the tip's radius is
/// `(5 + 1) / cos(φ) - 1`, convex in A, so each move along the ring stands off the flat in its
/// middle (0.023 mm for a move from the flat's middle to 10 degrees off it).
#[test]
fn rotary_parallel_round_the_flats_of_a_square_bar() {
    let mesh = square_bar();
    let op = json!({"type": "rotary_parallel", "tool": 1, "pattern": "circular",
        "x_range": [-15.0, -5.0], "stepover_mm": 2.0, "sample_deg": 10.0, "tolerance": TOL,
        "smoothing": 0.0, "feed": 600.0, "plunge_feed": 100.0});
    let (off, on) = compare("rotary parallel, rings", op, &mesh);
    assert!(off.0 > 4.0 * TOL && off.1 > 20, "{off:?}");
    assert!(on.0 <= 1.5 * TOL && on.1 == 0, "{on:?}");
    assert!(on.2 > off.2, "no moves added: {} for {}", on.2, off.2);
}

/// Passes along X 2 mm apart: the line round a pass is convex across the groove (and its sharp
/// bottom, rounded by the ball).
#[test]
fn rotary_parallel_along_a_groove() {
    let hub = Profile {
        points: vec![[-26.0, 5.3], [-13.0, 4.0], [0.0, 5.3]],
        beyond_front: None,
    };
    let mesh = Mesh::revolve(&hub, 180);
    let op = json!({"type": "rotary_parallel", "tool": 1, "pattern": "line",
        "x_range": [-20.0, -6.0], "stepover_deg": 30.0, "sample_mm": 2.0, "tolerance": TOL,
        "smoothing": 0.0, "feed": 600.0, "plunge_feed": 100.0});
    let (off, on) = compare("rotary parallel, lines", op, &mesh);
    assert!(off.0 > 4.0 * TOL, "{off:?}");
    assert!(on.0 <= 1.5 * TOL && on.1 == 0, "{on:?}");
}

/// A flowline over the axis (`refine`), its points 2 mm apart along X across the hub's groove.
#[test]
fn flowline_over_the_axis_across_a_groove() {
    let mesh = grooved_hub();
    let op = json!({"type": "rotary_flowline", "tool": 1, "x_range": [-17.0, -9.0],
        "stepover_mm": 0.5, "sample_mm": 2.0, "wall_height": 1.0, "fillet_pencil": false,
        "tolerance": TOL, "feed": 375.0, "plunge_feed": 60.0});
    let (off, on) = compare("flowline over the axis", op, &mesh);
    assert!(off.0 > 3.0 * TOL && off.1 > 0, "{off:?}");
    assert!(on.0 <= 2.0 * TOL && on.1 == 0, "{on:?}");
}

/// A flowline on blade sides (`Side::feed`, the walls not faced), points 2 mm apart along X
/// across the hub's groove.
#[test]
fn flowline_on_blade_sides_across_a_groove() {
    let mesh = grooved_hub();
    let op = json!({"type": "rotary_flowline", "tool": 1, "x_range": [-17.0, -9.0],
        "stepover_mm": 0.5, "sample_mm": 2.0, "wall_height": 1.0, "span": "sector",
        "sides": "both", "follow_walls": false, "fillet_pencil": false, "edge_wrap": false,
        "tolerance": TOL, "feed": 375.0, "plunge_feed": 60.0});
    let (off, on) = compare("flowline on blade sides", op, &mesh);
    assert!(off.0 > 4.0 * TOL && off.1 > 0, "{off:?}");
    assert!(on.0 <= 2.0 * TOL && on.1 == 0, "{on:?}");
}

/// Unset, it is off: not written in the operation, and in the registry for both operations,
/// off by default.
#[test]
fn unset_it_is_off() {
    for kind in ["rotary_parallel", "rotary_flowline"] {
        let t = marcam::ops::find(kind).unwrap();
        let p = t
            .params
            .iter()
            .find(|p| p.name == "two_sided_tolerance")
            .unwrap_or_else(|| panic!("{kind}: no two_sided_tolerance"));
        assert_eq!(p.default, json!(false), "{kind}");
    }
    // (unset and set false: the same moves, and false not written)
    let mesh = grooved_hub();
    let op = json!({"type": "rotary_flowline", "tool": 1, "x_range": [-17.0, -9.0],
        "stepover_mm": 0.5, "sample_mm": 2.0, "wall_height": 1.0, "fillet_pencil": false,
        "tolerance": TOL, "feed": 375.0, "plunge_feed": 60.0});
    let off = with(op.clone(), json!({"two_sided_tolerance": false}));
    let back = serde_json::to_string(&job(off.clone())).unwrap();
    assert!(!back.contains("two_sided_tolerance"), "{back}");
    let moves = |op: Value| {
        let tps = marcam::plan_with_mesh(&job(op), Some(&mesh)).unwrap();
        serde_json::to_string(&tps.iter().map(|t| &t.moves).collect::<Vec<_>>()).unwrap()
    };
    assert!(moves(op) == moves(off), "unset and false plan differently");
}

/// op_impeller's flowline over the axis (`tests/fixtures/op_tests`), alone: with the option the
/// moves round the axis at the blades' end faces, where the tip's height is torn (it jumps within
/// a hundredth of a degree), are not split down to the depth limit (each half off again: the
/// operation went from 13,465 moves to 210,291), and a move from a point held up off the part is
/// not brought down onto it. Clean, and not twice the moves.
#[test]
fn not_split_without_end_on_a_torn_surface() {
    let dir = crate::common::root().join("tests/fixtures/op_tests");
    let bytes = std::fs::read(dir.join("op_impeller.marcam")).unwrap();
    let (text, _) = marcam::project_file::read_bundle(&bytes).unwrap();
    let out = text.find("[[setups.outputs]]").unwrap();
    let only = |extra: &str| {
        let t = text.replacen(
            "type = \"rotary_flowline\"",
            &format!("type = \"rotary_flowline\"{extra}"),
            1,
        );
        let t = format!(
            "{}[[setups.outputs]]\nname = \"flowline\"\ntitle = \"Flowline\"\noperations = [\"op3\"]\n",
            &t[..out + (t.len() - text.len())]
        );
        let libs = marcam::profiles::builtin_libraries();
        let job = marcam::project::jobs_from_any_with(&t, &libs, &|src| src.load(&dir).ok())
            .unwrap()
            .remove(0)
            .1;
        let mesh = marcam::load_mesh(&job, &dir).unwrap().unwrap();
        let tps = marcam::plan_with_mesh(&job, Some(&mesh)).unwrap();
        let g = marcam::gouge_check(&job, &tps, Some(&mesh)).unwrap();
        for r in &g {
            assert!(r.max_depth < 0.01, "{extra}: {r:?}");
        }
        tps.iter().map(|t| t.moves.len()).sum::<usize>()
    };
    let (off, on) = (only(""), only("\ntwo_sided_tolerance = true"));
    eprintln!("op_impeller's flowline: {off} moves unset, {on} two-sided");
    assert!(on > off && on < 2 * off, "{on} moves for {off}");
}
