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
    feed_points_in(tps.iter().flat_map(|t| &t.moves))
}

/// [`feed_points`] of some moves.
fn feed_points_in<'a>(ms: impl IntoIterator<Item = &'a Move>) -> Vec<Option<[f64; 4]>> {
    let (mut x, mut r, mut a) = (0.0, 0.0, 0.0);
    let mut out = Vec::new();
    for m in ms {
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
    standoff_of(&feed_points(tps), mesh)
}

/// [`standoff`] of some feed points.
fn standoff_of(pts: &[Option<[f64; 4]>], mesh: &Mesh) -> (f64, usize, usize) {
    let od = OffsetDrop::new(mesh, Cutter::Ball { radius: 1.0 });
    let tip = |p: [f64; 4]| od.tip(p[0], p[3], p[1], 0.0);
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

// ---------------------------------------------------------------- picked faces (review of C5)

/// A bar 20 mm in radius, X -20 to 0, with a groove along X 0.6 mm wide and 0.15 mm deep, its
/// middle at A 1 degree (the mesh's angle 89 degrees from +Y towards +Z); and which of its
/// triangles are the lands (the round, not the groove's walls and floor, not the ends).
fn grooved_bar() -> (Mesh, Vec<bool>) {
    let (x0, x1, r, half, depth): (f64, f64, f64, f64, f64) = (-20.0, 0.0, 20.0, 0.3, 0.15);
    let th0 = 89f64.to_radians();
    let (u, v) = ([th0.cos(), th0.sin()], [-th0.sin(), th0.cos()]);
    let s = (r * r - half * half).sqrt();
    let notch = (half / r).asin();
    // (the section, round from +Y; the groove's four corners in place of the round's points
    // between its edges)
    let mut sec: Vec<([f64; 2], bool)> = Vec::new();
    let n = 720;
    let mut put = false;
    for k in 0..n {
        let th = std::f64::consts::TAU * k as f64 / n as f64;
        let d = (th - th0 + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU)
            - std::f64::consts::PI;
        if d.abs() <= notch {
            if !put {
                let at = |a: f64, b: f64| [u[0] * a + v[0] * b, u[1] * a + v[1] * b];
                // (each point: whether the edge from it to the next is a land's)
                sec.push((at(s, -half), false));
                sec.push((at(s - depth, -half), false));
                sec.push((at(s - depth, half), false));
                sec.push((at(s, half), true));
                put = true;
            }
            continue;
        }
        sec.push(([r * th.cos(), r * th.sin()], true));
    }
    let mut t = Vec::new();
    let mut land = Vec::new();
    let m = sec.len();
    for i in 0..m {
        let (p, is_land) = sec[i];
        let q = sec[(i + 1) % m].0;
        let (a, b, c, d) = (
            [x0, p[0], p[1]],
            [x1, p[0], p[1]],
            [x1, q[0], q[1]],
            [x0, q[0], q[1]],
        );
        t.push([a, b, c]);
        t.push([a, c, d]);
        land.extend([is_land, is_land]);
        // (the ends, fans from the axis)
        t.push([[x0, 0.0, 0.0], d, a]);
        t.push([[x1, 0.0, 0.0], b, c]);
        land.extend([false, false]);
    }
    (
        Mesh {
            triangles: t,
            faces: Vec::new(),
        },
        land,
    )
}

/// How far the feed moves go below `land` where the ball over the part dips (`dips`, at X and
/// A): the deepest, along each move as the machine goes (points 1/64 apart).
fn into(tps: &[Toolpath], land: f64, dips: &dyn Fn(f64, f64) -> bool) -> f64 {
    let pts = feed_points(tps);
    let mut most = 0.0f64;
    for w in pts.windows(2) {
        let (Some(p), Some(q)) = (w[0], w[1]) else {
            continue;
        };
        for k in 0..=64 {
            let t = k as f64 / 64.0;
            let m = [0, 1, 2, 3].map(|i| p[i] + (q[i] - p[i]) * t);
            if dips(m[0], m[3]) {
                most = most.max(land - m[2]);
            }
        }
    }
    most
}

/// (review of C5, Mar 2026-12-17: "An operation should never overmachine into a region thats not
/// picked") The lands either side of a groove 0.6 mm wide picked, the groove not: rotary parallel
/// in rings, its points 2 degrees apart (0.7 mm at radius 20), a 2 mm ball, `on_faces_by` by
/// height. A ring's move from one land to the other over the groove has both its ends on the
/// picks; split where the surface falls away under it, its middle went down into the groove as
/// far as the ball goes (0.046 mm), where nothing is picked. With the option it is not split there
/// (as unset: straight over it), and it still is on the picks alone (the square bar's flats).
#[test]
fn not_down_into_an_unpicked_groove_between_picks() {
    let (mesh, land) = grooved_bar();
    let id = marcam::surface::painted_id(&land);
    let op = json!({"type": "rotary_parallel", "tool": 1, "pattern": "circular",
        "x_range": [-14.0, -6.0], "stepover_mm": 2.0, "sample_deg": 2.0, "tolerance": TOL,
        "smoothing": 0.0, "faces": [id], "feed": 600.0, "plunge_feed": 100.0});
    let od = OffsetDrop::new(&mesh, Cutter::Ball { radius: 1.0 });
    let dips = |x: f64, a: f64| od.tip(x, a, 0.0, 0.0) < 20.0 - 1e-3;
    assert!(
        dips(-10.0, 1.0) && !dips(-10.0, 0.0) && !dips(-10.0, 2.0),
        "the groove is not between two points"
    );
    let job_of = |op: Value| {
        let mut v: Value = serde_json::from_str(&serde_json::to_string(&job(op)).unwrap()).unwrap();
        v["stock"]["radius"] = json!(22.0);
        Job::from_json(&v.to_string()).unwrap()
    };
    let deepest = |op: Value| {
        let j = job_of(op);
        let tps = marcam::plan_with_mesh(&j, Some(&mesh)).unwrap();
        assert!(tps.iter().map(|t| t.moves.len()).sum::<usize>() > 100);
        into(&tps, 20.0, &dips)
    };
    let off = deepest(op.clone());
    let on = deepest(with(op.clone(), json!({"two_sided_tolerance": true})));
    eprintln!("rings over an unpicked groove: unset {off:.4} mm into it, two-sided {on:.4} mm");
    assert!(off < 0.002, "unset: {off}");
    assert!(
        on < 0.002,
        "two-sided went {on:.4} mm into the unpicked groove"
    );
    // (contact: the same. This guards the contact mode's own lift, not the gate: its moves are
    // tested about every 0.2 mm along their length and it already lifts over the groove, so this
    // passes without `Chord::keep` too)
    let contact = deepest(with(
        op,
        json!({"two_sided_tolerance": true, "on_faces_by": "contact"}),
    ));
    assert!(contact < 0.002, "contact: {contact:.4} mm into the groove");

    // (on the picks alone it still splits: the square bar's four flats picked)
    let bar = square_bar();
    let flats: Vec<bool> = bar
        .triangles
        .iter()
        .map(|t| !t.iter().all(|p| p[0] == t[0][0]))
        .collect();
    let id = marcam::surface::painted_id(&flats);
    let op = json!({"type": "rotary_parallel", "tool": 1, "pattern": "circular",
        "x_range": [-15.0, -5.0], "stepover_mm": 2.0, "sample_deg": 10.0, "tolerance": TOL,
        "smoothing": 0.0, "faces": [id], "feed": 600.0, "plunge_feed": 100.0});
    let (off, on) = compare("rotary parallel, rings on the picked flats", op, &bar);
    assert!(off.0 > 4.0 * TOL && off.1 > 20, "{off:?}");
    assert!(on.0 <= 1.5 * TOL && on.1 == 0, "{on:?}");
}

/// The twisted test blades on a hub 4 in radius with a groove round it 0.6 mm wide at X -14,
/// 0.15 mm deep; and the picks: the hub's floor but the groove.
fn hub_with_a_narrow_groove() -> (Mesh, Vec<bool>) {
    let blades = crate::lean::bladed(4, 0.0, [0.0, 0.0], 0.0);
    let plain = marcam::job::Profile {
        points: vec![[-26.0, 4.0], [0.0, 4.0]],
        beyond_front: None,
    };
    let skip = Mesh::revolve(&plain, 120).triangles.len();
    let hub = Profile {
        points: vec![
            [-26.0, 4.0],
            [-14.3, 4.0],
            [-14.3, 3.85],
            [-13.7, 3.85],
            [-13.7, 4.0],
            [0.0, 4.0],
        ],
        beyond_front: None,
    };
    let ring = Mesh::revolve(&hub, 120).triangles;
    let floor: Vec<bool> = ring
        .iter()
        .map(|t| {
            t.iter()
                .all(|p| (p[1].hypot(p[2]) - 4.0).abs() < 0.02 && (p[0] < -14.29 || p[0] > -13.71))
        })
        .collect();
    let mut t = ring;
    t.extend(blades.triangles[skip..].iter().copied());
    let mut picked = floor;
    picked.resize(t.len(), false);
    let mesh = Mesh {
        triangles: t,
        faces: Vec::new(),
    };
    (mesh, picked)
}

/// The same over the axis, rotary flowline (`refine` with `on`): the twisted test blades' hub
/// with a groove round it 0.6 mm wide at X -14 (0.15 mm deep), the hub's floor picked but the
/// groove, the passes' points 2 mm apart along X. A move from the floor at X -15 to X -13 is not
/// brought down into the groove.
#[test]
fn flowline_not_down_into_an_unpicked_groove_between_picks() {
    let (mesh, picked) = hub_with_a_narrow_groove();
    let id = marcam::surface::painted_id(&picked);
    let op = json!({"type": "rotary_flowline", "tool": 1, "x_range": [-17.0, -9.0],
        "stepover_mm": 0.5, "sample_mm": 2.0, "wall_height": 1.0, "fillet_pencil": false,
        "faces": [id], "tolerance": TOL, "feed": 375.0, "plunge_feed": 60.0});
    let od = OffsetDrop::new(&mesh, Cutter::Ball { radius: 1.0 });
    let dips = |x: f64, a: f64| (x + 14.0).abs() < 0.3 && od.tip(x, a, 0.0, 0.0) < 4.0 - 1e-3;
    let deepest = |op: Value| {
        let (tps, _) = plan(op, &mesh);
        into(&tps, 4.0, &dips)
    };
    let off = deepest(op.clone());
    let on = deepest(with(op, json!({"two_sided_tolerance": true})));
    eprintln!("flowline over an unpicked groove: unset {off:.4} mm into it, two-sided {on:.4} mm");
    assert!(off < 0.002, "unset: {off}");
    assert!(
        on < 0.002,
        "two-sided went {on:.4} mm into the unpicked groove"
    );
}

/// The same on blade sides (`Side::keep`, in `Side::feed` and `Side::between`), the walls faced
/// and not: a pass's move from the floor at X -15 to X -13 is not brought down into the unpicked
/// groove. Read by the ball's centre (part frame, along each feed move): over the groove, how far
/// the ball goes inside the hub's radius 4.
#[test]
fn blade_sides_not_down_into_an_unpicked_groove_between_picks() {
    let (mesh, picked) = hub_with_a_narrow_groove();
    let id = marcam::surface::painted_id(&picked);
    for walls in [false, true] {
        let op = json!({"type": "rotary_flowline", "tool": 1, "x_range": [-17.0, -9.0],
            "stepover_mm": 0.5, "sample_mm": 2.0, "wall_height": 1.0, "span": "sector",
            "sides": "both", "follow_walls": walls, "fillet_pencil": false, "edge_wrap": false,
            "faces": [id], "tolerance": TOL, "feed": 375.0, "plunge_feed": 60.0});
        let deepest = |op: Value| {
            let (tps, _) = plan(op, &mesh);
            let mut most = 0.0f64;
            let mut prev: Option<[f64; 3]> = None;
            for m in tps.iter().flat_map(|t| &t.moves) {
                let c = match *m {
                    Move::Pose {
                        tip,
                        axis,
                        feed: Some(_),
                    } => [0, 1, 2].map(|i| tip[i] + axis[i]),
                    _ => {
                        prev = None;
                        continue;
                    }
                };
                if let Some(p) = prev {
                    for k in 0..=16 {
                        let f = k as f64 / 16.0;
                        let q = [0, 1, 2].map(|i| p[i] + (c[i] - p[i]) * f);
                        if (q[0] + 14.0).abs() < 0.3 {
                            most = most.max(4.0 - (q[1].hypot(q[2]) - 1.0));
                        }
                    }
                }
                prev = Some(c);
            }
            most
        };
        let off = deepest(op.clone());
        let on = deepest(with(op, json!({"two_sided_tolerance": true})));
        eprintln!(
            "blade sides over an unpicked groove, walls faced {walls}: unset {off:.4} mm into it, two-sided {on:.4} mm"
        );
        assert!(off < 0.002, "unset: {off}");
        assert!(
            on < 0.002,
            "walls faced {walls}: two-sided went {on:.4} mm into the unpicked groove"
        );
    }
}

// ---------------------------------------------------------------- blade sides: wrap, links, pencil

/// The flowline on blade sides planned alone, its moves as they come (the comments round the
/// pencil and the wrap still in).
fn sides_raw(op: Value, mesh: &Mesh) -> Vec<Move> {
    let j = job(op);
    let marcam::job::Operation::RotaryFlowline(o) = &j.programs[0].operations[0] else {
        panic!("not a flowline");
    };
    let mut b = marcam::toolpath::Builder::new();
    marcam::strategy::rotary_flowline_sides(
        &mut b,
        mesh,
        None,
        Cutter::Ball { radius: 1.0 },
        14.0,
        o,
    )
    .unwrap();
    b.moves
}

/// The moves between the comments `on` and `off`, all the stretches together.
fn within<'a>(moves: &'a [Move], on: &str, off: &str) -> Vec<&'a Move> {
    let mut inside = false;
    let mut out = Vec::new();
    for m in moves {
        match m {
            Move::Comment { text } if text == on => inside = true,
            Move::Comment { text } if text == off => inside = false,
            _ if inside => out.push(m),
            _ => {}
        }
    }
    out
}

/// The moves between the comments `on` and `off` (each such stretch), as JSON.
fn between(moves: &[Move], on: &str, off: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur: Option<Vec<&Move>> = None;
    for m in moves {
        match m {
            Move::Comment { text } if text == on => cur = Some(Vec::new()),
            Move::Comment { text } if text == off => {
                out.push(serde_json::to_string(&cur.take().unwrap_or_default()).unwrap());
            }
            _ => {
                if let Some(c) = cur.as_mut() {
                    c.push(m);
                }
            }
        }
    }
    out
}

fn moves(tps: &[Toolpath]) -> usize {
    tps.iter().map(|t| t.moves.len()).sum()
}

/// The edge wrap's levels, each at one height round a blade's end, stay as they are with the
/// option: with its tool turned to face the walls (`follow_walls`) the points `Facing::follow`
/// adds between two of a level's were put on the part (`Side::between`), down off the level's
/// height. The wrap is one-sided, the option or not: the same moves as unset, every level (read
/// between its comments, from the flowline planned alone).
#[test]
fn edge_wrap_levels_keep_their_height() {
    let mesh = crate::lean::bladed(4, 0.0, [0.0, 0.0], 0.5);
    let op = json!({"type": "rotary_flowline", "tool": 1, "x_range": [-21.0, -5.0],
        "stepover_mm": 0.5, "sample_mm": 0.5, "wall_height": 1.0, "span": "sector",
        "sides": "both", "follow_walls": true, "fillet_pencil": false, "edge_wrap": true,
        "tolerance": TOL, "feed": 375.0, "plunge_feed": 60.0});
    let op_off = op.clone();
    let op_on = with(op, json!({"two_sided_tolerance": true}));
    let (off, _) = plan(op_off.clone(), &mesh);
    let (on, _) = plan(op_on.clone(), &mesh);
    let wrap = |op: Value| {
        between(
            &sides_raw(op, &mesh),
            marcam::strategy::flowline_reach::WRAP_ON,
            marcam::strategy::flowline_reach::WRAP_OFF,
        )
    };
    let (wo, wn) = (wrap(op_off), wrap(op_on));
    eprintln!(
        "edge wrap with follow_walls: {} wraps, {} and {} bytes; the whole {} moves unset, {} two-sided",
        wo.len(),
        wo.iter().map(|s| s.len()).sum::<usize>(),
        wn.iter().map(|s| s.len()).sum::<usize>(),
        moves(&off),
        moves(&on)
    );
    assert!(
        !wo.is_empty() && wo.iter().all(|s| s.len() > 1000),
        "no wrap: {}",
        wo.len()
    );
    assert!(wo == wn, "the wrap's levels changed with the option");
}

/// The stepover links between a side's passes (at the channel's ends, along the profile) and the
/// fillet pencil (at the foot, and by the rolling ball) keep the option's split (reviewed: safe,
/// and it helps a little). With it on, the walls faced or not: verified and gouge-checked
/// (`plan`), not blown up (fewer than twice the moves, the pencil too). The walls not faced
/// (upright moves, measured): the links (feed moves at one X, along the profile) stand off less
/// than unset, and within twice the tolerance; the pencil at the foot is split (more moves), fewer
/// of its moves standing off more than twice the tolerance than unset. (The grooved hub: the links 236 moves standing off 0.0082 mm at most
/// become 293 and 0.0071; the pencil at the foot 320 moves becomes 416; with the walls faced, 202
/// and 205 links, 0.0006 mm both.) Either back to one-sided fails here.
#[test]
fn links_and_pencil_on_blade_sides() {
    let mesh = grooved_hub();
    for (find, walls) in [
        ("foot", false),
        ("rolling_ball", false),
        ("foot", true),
        ("rolling_ball", true),
    ] {
        let op = json!({"type": "rotary_flowline", "tool": 1, "x_range": [-17.0, -9.0],
            "stepover_mm": 0.5, "sample_mm": 1.0, "wall_height": 1.0, "span": "sector",
            "sides": "both", "follow_walls": walls, "fillet_pencil": true, "fillet_find": find,
            "edge_wrap": false, "tolerance": TOL, "feed": 375.0, "plunge_feed": 60.0});
        let op_on = with(op.clone(), json!({"two_sided_tolerance": true}));
        let (off, _) = plan(op.clone(), &mesh);
        let (on, _) = plan(op_on.clone(), &mesh);
        // (the pencil's moves, and how far they stand off the part: see standoff)
        let pencil = |op: &Value| {
            let raw = sides_raw(op.clone(), &mesh);
            let ms = within(
                &raw,
                marcam::strategy::flowline_reach::PENCIL_ON,
                marcam::strategy::flowline_reach::PENCIL_OFF,
            );
            let s = standoff_of(&feed_points_in(ms.iter().copied()), &mesh);
            (ms.len(), s.0, s.1)
        };
        let (po, pn) = (pencil(&op), pencil(&op_on));
        let (lo, ln) = (links_off(&off, &mesh), links_off(&on, &mesh));
        eprintln!(
            "blade sides, pencil by {find}, follow_walls {walls}: {} moves unset, {} two-sided; \
             the pencil {} and {} moves, standing off {:.4} and {:.4} mm at most, {} and {} moves more than {:.3}; the links {} and {} \
             moves, standing off {:.4} and {:.4} mm at most",
            moves(&off),
            moves(&on),
            po.0,
            pn.0,
            po.1,
            pn.1,
            po.2,
            pn.2,
            2.0 * TOL,
            lo.1,
            ln.1,
            lo.0,
            ln.0
        );
        assert!(po.0 > 10, "no pencil");
        assert!(
            moves(&on) < 2 * moves(&off),
            "{} moves for {}",
            moves(&on),
            moves(&off)
        );
        assert!(pn.0 < 2 * po.0 + 10, "the pencil blew up");
        if !walls {
            // (the fall split kept on the links: less off than unset, within the tolerance)
            assert!(
                ln.0 < lo.0 - 0.0005 && ln.0 <= 2.0 * TOL,
                "the links stand off {:.4} mm, {:.4} unset",
                ln.0,
                lo.0
            );
            assert!(ln.1 > lo.1, "the links not split: {} and {}", ln.1, lo.1);
            if find == "foot" {
                // (and on the pencil at the foot)
                assert!(
                    pn.0 > po.0 && pn.2 < po.2,
                    "the pencil not split: {pn:?}, unset {po:?}"
                );
            }
        }
    }
}

/// The links between a side's passes, read as the feed moves at one X (along the profile at the
/// channel's end): how far the furthest stands off the part, and how many there are (upright
/// moves only, both ends on the part).
fn links_off(tps: &[Toolpath], mesh: &Mesh) -> (f64, usize) {
    let od = OffsetDrop::new(mesh, Cutter::Ball { radius: 1.0 });
    let tip = |p: [f64; 4]| od.tip(p[0], p[3], p[1], 0.0);
    let pts = feed_points(tps);
    let (mut worst, mut n) = (0.0f64, 0);
    for w in pts.windows(2) {
        let (Some(p), Some(q)) = (w[0], w[1]) else {
            continue;
        };
        if (p[0] - q[0]).abs() > 1e-9 || (p[3] - q[3]).abs() < 1e-9 || p[1] != q[1] {
            continue;
        }
        if (p[2] - tip(p)).abs() > 1e-3 || (q[2] - tip(q)).abs() > 1e-3 {
            continue;
        }
        n += 1;
        for k in 1..16 {
            let t = k as f64 / 16.0;
            let m = [0, 1, 2, 3].map(|i| p[i] + (q[i] - p[i]) * t);
            worst = worst.max(m[2] - tip(m));
        }
    }
    (worst, n)
}
