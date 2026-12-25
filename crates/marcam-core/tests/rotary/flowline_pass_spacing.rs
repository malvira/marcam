//! Rotary flowline's `pass_spacing` on blade sides (review item C2). `by_fraction` (the default,
//! as before) shares each X's own way along the wall and the floor out among all the passes: on
//! blades that are lower at one end, and twisted, the passes come closer together where that way
//! is shorter, and closer across the pass than along the profile. `on_surface` keeps each pass
//! a constant distance from the one before it (ball centres, square to the pass): the passes
//! that do not fit where the channel narrows stop there.

use marcam::{Job, Mesh, Move, Toolpath};
use serde_json::{json, Value};

/// A hub (radius 4) with four blades from X -18 to -8, 1.2 mm thick, their tops at radius 10 at
/// the one end and 6.5 at the other, that end turned 30 degrees round the axis from the first:
/// the way down a blade and over the floor to the channel's middle is longer at the one end,
/// and a line along the blade runs askew of X.
fn tapered() -> Mesh {
    bladed(3.5)
}

/// [`tapered`], the blades' tops `lower` (mm) at the far end than at the near one (0: level, the
/// channels between them as wide all along).
fn bladed(lower: f64) -> Mesh {
    let hub = marcam::job::Profile {
        points: vec![[-26.0, 4.0], [0.0, 4.0]],
        beyond_front: None,
    };
    let mut t = Mesh::revolve(&hub, 120).triangles;
    for k in 0..4 {
        let ring = |x: f64, top: f64, turn: f64| {
            let (s, c) = (k as f64 * 90.0 + turn).to_radians().sin_cos();
            let p = |y: f64, z: f64| [x, y * c - z * s, y * s + z * c];
            // (its root inside the hub)
            [p(-0.6, 0.0), p(0.6, 0.0), p(0.6, top), p(-0.6, top)]
        };
        // (in short stretches: each a little turned from the last, the faces nearly flat)
        let n = 20;
        let at = |i: usize| {
            let u = i as f64 / n as f64;
            ring(-18.0 + 10.0 * u, 10.0 - lower * u, 30.0 * u)
        };
        for i in 0..n {
            let (a, b) = (at(i), at(i + 1));
            for i in 0..4 {
                let j = (i + 1) % 4;
                t.push([a[i], a[j], b[j]]);
                t.push([a[i], b[j], b[i]]);
            }
        }
        let (a, b) = (at(0), at(n));
        t.push([a[0], a[2], a[1]]);
        t.push([a[0], a[3], a[2]]);
        t.push([b[0], b[1], b[2]]);
        t.push([b[0], b[2], b[3]]);
    }
    Mesh {
        triangles: t,
        faces: Vec::new(),
    }
}

const STEPOVER: f64 = 0.25;

/// The passes alone: no pencil pass along the feet, no passes round the blades' ends.
fn job(extra: Value) -> Job {
    let mut op = json!({"type": "rotary_flowline", "tool": 1, "x_range": [-17.0, -9.0],
        "stepover_mm": STEPOVER, "sample_mm": 0.25, "wall_height": 1.0, "span": "floor",
        "sides": "plus", "y_offset": 2.0, "fillet_pencil": false, "edge_wrap": false,
        "tolerance": 0.005, "feed": 375.0, "plunge_feed": 60.0});
    op.as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    Job::from_json(
        &json!({"schema_version": "0.1", "name": "t", "stock": {"radius": 11.0, "length": 40.0},
            "clearance": 3.0, "spindle_rpm": 12000, "part": {"mesh": {"file": "p.stl"}},
            "tools": [{"number": 1, "description": "2 mm", "kind": "ball", "diameter": 2.0, "flute_length": 30.0}],
            "programs": [{"name": "p", "title": "p", "operations": [op]}]})
        .to_string(),
    )
    .unwrap()
}

/// The plan, its G-code verified for the Z1's 4th axis and nothing cut into the part.
fn plan(extra: Value, mesh: &Mesh) -> Vec<Toolpath> {
    let j = job(extra);
    let tps = verified(&j, mesh);
    for r in &marcam::gouge_check(&j, &tps, Some(mesh)).unwrap() {
        assert!(r.moves_checked > 100, "{r:?}");
        assert!(r.max_depth < 0.01 && r.ops.is_empty(), "{r:?}");
    }
    let s = marcam::simulate_job(&j, &tps, Some(mesh), 0.1, 720, 0.02).unwrap();
    let d = &s.programs[0].2;
    assert!(d.max_gouge < 0.02 && d.gouge_cells == 0, "{d:?}");
    tps
}

/// The plan, its G-code verified for the Z1's 4th axis.
fn verified(j: &Job, mesh: &Mesh) -> Vec<Toolpath> {
    let tps = marcam::plan_with_mesh(j, Some(mesh)).unwrap();
    let profile = marcam::profiles::builtin_machine("makera-z1-4axis").unwrap();
    for tp in &tps {
        let issues = marcam::verify_gcode(
            &marcam::post(tp, &profile.post),
            &marcam::limits_for(tp, &profile.post),
        );
        assert!(issues.is_empty(), "{} issues", issues.len());
    }
    tps
}

/// How often the ball's centre crosses `x` at the feed: the passes there (and the links
/// that cross it).
fn across(tps: &[Toolpath], x: f64) -> usize {
    let mut n = 0;
    let mut prev: Option<f64> = None;
    for m in &tps[0].moves {
        let Move::Pose { tip, axis, feed } = m else {
            prev = None;
            continue;
        };
        let c = tip[0] + axis[0];
        if feed.is_some() && prev.is_some_and(|p| (p - x) * (c - x) < 0.0) {
            n += 1;
        }
        prev = Some(c);
    }
    n
}

/// What the passes show: the length they cut (mm), how often the tool comes down, how many
/// passes there are where the blades are high (X -16.4) and where they are low (X -9.6), and
/// the distance from a pass to the pass beside it (p5, p50, p95; mm).
#[derive(Debug)]
struct Passes {
    cut: f64,
    plunges: usize,
    across: [usize; 2],
    spacing: [f64; 3],
}

/// The ball's centre (radius 1) along the feed moves, a point every 0.1 mm with the way the move
/// goes; then from each point of a pass the nearest point of another stretch of the path that
/// runs alongside it, square to it. A move that keeps its X is a link from one pass to the next
/// at a channel's end, not a pass.
fn passes(tps: &[Toolpath]) -> Passes {
    let sub = |a: [f64; 3], b: [f64; 3]| [0, 1, 2].map(|k| a[k] - b[k]);
    let dot = |a: [f64; 3], b: [f64; 3]| (0..3).map(|k| a[k] * b[k]).sum::<f64>();
    let mut pts: Vec<([f64; 3], [f64; 3])> = Vec::new();
    let (mut cut, mut plunges, mut across) = (0.0, 0, [0, 0]);
    let mut prev: Option<[f64; 3]> = None;
    for m in &tps[0].moves {
        let Move::Pose { tip, axis, feed } = m else {
            prev = None;
            continue;
        };
        let c = [0, 1, 2].map(|i| tip[i] + axis[i]);
        if let (Some(p), Some(_)) = (prev, feed) {
            for (k, x) in [-16.4, -9.6].into_iter().enumerate() {
                if (p[0] - x) * (c[0] - x) < 0.0 {
                    across[k] += 1;
                }
            }
            let v = sub(c, p);
            let len = dot(v, v).sqrt();
            if len > 1e-9 {
                let u = v.map(|x| x / len);
                if u[0].abs() >= 0.2 {
                    cut += len;
                    let n = (len / 0.1).ceil() as usize;
                    for k in 0..=n {
                        pts.push(([0, 1, 2].map(|i| p[i] + v[i] * k as f64 / n as f64), u));
                    }
                }
            }
        }
        if feed.is_some() && prev.is_some_and(|p| (c[0] - p[0]).abs() < 1e-9) {
            let down = |q: [f64; 3]| q[1].hypot(q[2]);
            // (straight down at the plunge feed: a way in)
            if matches!(m, Move::Pose { feed: Some(f), .. } if *f <= 60.0)
                && down(prev.unwrap()) - down(c) > 0.3
            {
                plunges += 1;
            }
        }
        prev = Some(c);
    }
    let mut near: Vec<f64> = Vec::new();
    for i in (0..pts.len()).step_by(5) {
        let (p, u) = pts[i];
        let mut best = f64::INFINITY;
        for (j, &(q, w)) in pts.iter().enumerate() {
            // (30 points: 3 mm of the path, further than a pass is from itself)
            if j.abs_diff(i) < 30 || dot(u, w).abs() < 0.7 {
                continue;
            }
            let v = sub(q, p);
            let d = dot(v, v).sqrt();
            if d < best && d > 1e-9 && dot(v, u).abs() < 0.2 * d {
                best = d;
            }
        }
        if best < 1.0 {
            near.push(best);
        }
    }
    near.sort_by(f64::total_cmp);
    let q = |f: f64| near[((near.len() - 1) as f64 * f) as usize];
    Passes {
        cut,
        plunges,
        across,
        spacing: [q(0.05), q(0.5), q(0.95)],
    }
}

/// Even on the surface: the passes are the stepover apart all along, where by fraction they are
/// from under a half of it to all of it; they cut less length, and nothing is cut into the part.
#[test]
fn on_the_surface_the_passes_are_evenly_apart() {
    let mesh = tapered();
    let before = passes(&plan(json!({}), &mesh));
    let after = passes(&plan(json!({"pass_spacing": "on_surface"}), &mesh));
    eprintln!("by fraction {before:?}\non the surface {after:?}");
    let [p5, p50, p95] = after.spacing;
    // p5 to p95 within 1.3 times (0.201 to 0.258), at the stepover
    assert!(p95 <= 1.3 * p5 && p5 > 0.75 * STEPOVER, "{after:?}");
    assert!((p50 - STEPOVER).abs() < 0.01, "{after:?}");
    // no further apart than the stepover (the measure's own points are 0.1 mm apart)
    assert!(p95 < STEPOVER + 0.02, "{after:?}");
    // by fraction: closer together, and less evenly (0.151, 0.183, 0.231)
    assert!(before.spacing[0] < 0.7 * STEPOVER, "{before:?}");
    assert!(before.spacing[2] > 1.4 * before.spacing[0], "{before:?}");
    assert!(before.spacing[1] < 0.8 * p50, "{before:?} {after:?}");
    assert!(after.cut < 0.9 * before.cut, "{before:?} {after:?}");
}

/// The passes that do not fit where the blades are low stop there: by fraction there are as
/// many passes at the low end as at the high one, on the surface fewer, as many as fit a
/// stepover apart; at the high end as many as by fraction, or fewer (they are not closer than
/// the stepover across a twisted blade either). A pass that stops a little along X from where
/// the next starts is joined to it along the surface, and one that stops further off is gone to
/// by a lift: at the most one more way in a channel than by fraction.
#[test]
fn passes_stop_where_the_channel_narrows() {
    let mesh = tapered();
    let before = passes(&plan(json!({}), &mesh));
    let after = passes(&plan(json!({"pass_spacing": "on_surface"}), &mesh));
    eprintln!("by fraction {before:?}\non the surface {after:?}");
    assert_eq!(before.across[0], before.across[1], "{before:?}");
    assert!(after.across[1] + 16 < after.across[0], "{after:?}");
    assert!(after.across[0] <= before.across[0], "{before:?} {after:?}");
    assert!(
        after.across[0] * 10 > before.across[0] * 7,
        "{before:?} {after:?}"
    );
    // (one way in a channel by fraction; on the surface one more where a pass stops further
    // along X than `SURFACE_HOP` stepovers from where the next starts, 1.25 mm here)
    assert_eq!(before.plunges, 4);
    assert!((4..=8).contains(&after.plunges), "{after:?}");
}

/// Both blade sides, turned to face the walls, with the pencil pass and the passes round the
/// blades' ends (the operation as it is added): planned, verified, nothing cut into the part.
#[test]
fn on_the_surface_with_everything_on() {
    let mesh = tapered();
    let extra = json!({"sides": "both", "fillet_pencil": true, "edge_wrap": true,
        "pass_spacing": "on_surface"});
    let after = passes(&plan(extra, &mesh));
    eprintln!("on the surface, both sides {after:?}");
    assert!(after.cut > 100.0, "{after:?}");
    // (the passes that start far along X from where the one before stopped: the tool lifted)
    assert!(after.plunges > 8 && after.plunges < 40, "{after:?}");
}

/// With picked faces (one blade's two sides): the passes kept to them, as by fraction.
#[test]
fn on_the_surface_on_picked_faces() {
    let mesh = tapered();
    // (the first blade's side faces: 8 triangles for each of its 20 stretches, 2 for each of the
    // ring's four sides, the sides 1 and 3)
    let n = mesh.triangles.len();
    let first = n - 4 * (20 * 8 + 4);
    let on: Vec<bool> = (0..n)
        .map(|k| k >= first && k < first + 160 && [1, 3].contains(&((k - first) % 8 / 2)))
        .collect();
    let faces = json!([marcam::surface::painted_id(&on)]);
    let all = passes(&plan(
        json!({"sides": "both", "pass_spacing": "on_surface"}),
        &mesh,
    ));
    let extra = json!({"sides": "both", "pass_spacing": "on_surface", "faces": faces});
    let picked = passes(&plan(extra, &mesh));
    let extra = json!({"sides": "both", "faces": faces});
    let before = passes(&plan(extra, &mesh));
    eprintln!("all {all:?}\npicked {picked:?}\npicked, by fraction {before:?}");
    assert!(
        picked.cut > 20.0 && picked.cut < 0.5 * all.cut,
        "{picked:?} {all:?}"
    );
    assert!(picked.cut < before.cut, "{picked:?} {before:?}");
    assert!(picked.spacing[2] <= 1.5 * picked.spacing[0], "{picked:?}");
}

/// Unset it is by fraction: the same plan, and not written in the project.
#[test]
fn unset_the_passes_are_by_fraction() {
    let mesh = tapered();
    let unset = marcam::plan_with_mesh(&job(json!({})), Some(&mesh)).unwrap();
    let typed = job(json!({"pass_spacing": "by_fraction"}));
    let by = marcam::plan_with_mesh(&typed, Some(&mesh)).unwrap();
    assert_eq!(
        format!("{:?}", unset[0].moves),
        format!("{:?}", by[0].moves)
    );
    assert!(!serde_json::to_string(&typed)
        .unwrap()
        .contains("pass_spacing"));
    let on = job(json!({"pass_spacing": "on_surface"}));
    assert!(serde_json::to_string(&on)
        .unwrap()
        .contains("\"pass_spacing\":\"on_surface\""));
    let other = marcam::plan_with_mesh(&on, Some(&mesh)).unwrap();
    assert_ne!(
        format!("{:?}", unset[0].moves),
        format!("{:?}", other[0].moves)
    );
    // (and the registry offers the two, by fraction first)
    let types = serde_json::to_value(marcam::ops::registry()).unwrap();
    let t = types
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["kind"] == "rotary_flowline")
        .unwrap();
    let p = t["params"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == "pass_spacing")
        .unwrap();
    assert_eq!(p["choices"], json!(["by_fraction", "on_surface"]));
    assert_eq!(p["default"], json!("by_fraction"));
}

/// Level blades, the channels as wide at every X, and an X range that runs past the blades'
/// ends, where the ball comes round the end's edge: the passes go on to the channel's ends,
/// about as many there as in its middle (the front of what is cut was gone on with straight
/// past the channel's last X, stepped too far there, and a third of the passes stopped short of
/// the blades' ends, one X sooner with each pass).
#[test]
fn a_level_channel_keeps_its_passes_past_the_blades_ends() {
    let mesh = bladed(0.0);
    let run = |spacing: &str| {
        let j = job(json!({"x_range": [-20.0, -6.0], "pass_spacing": spacing}));
        let tps = verified(&j, &mesh);
        let gouge = marcam::gouge_check(&j, &tps, Some(&mesh)).unwrap();
        let s = marcam::simulate_job(&j, &tps, Some(&mesh), 0.1, 720, 0.02).unwrap();
        // (in the middle; 0.6 mm inside each end of the blades; and past their ends, where the
        // ball is round the end's edge)
        let n = [-13.1, -17.4, -8.6, -18.6, -7.4].map(|x| across(&tps, x));
        eprintln!(
            "{spacing}: across {n:?}, gouge check {:.4}, simulated {:.4}",
            gouge[0].max_depth, s.programs[0].2.max_gouge
        );
        (n, gouge[0].max_depth, s.programs[0].2.max_gouge)
    };
    let (before, gouge_before, sim_before) = run("by_fraction");
    let (after, gouge_after, sim_after) = run("on_surface");
    // by fraction: every pass at every X
    assert!(before.iter().all(|&n| n == before[0]), "{before:?}");
    // on the surface: as many inside the blades' ends as in the middle, to two a channel (of
    // four; the blades are twisted: a pass askew of X ends a little sooner at the one end)
    let mid = after[0];
    assert!(mid > 80 && mid <= before[0], "{after:?} {before:?}");
    for &n in &after[1..3] {
        assert!(n + 8 >= mid && n <= mid + 8, "{after:?}");
    }
    // and past them no fewer than three in four (the way round the end's edge is shorter)
    for &n in &after[3..] {
        assert!(4 * n >= 3 * mid, "{after:?}");
    }
    // nothing cut into the part, as simulated. The gouge check says 2.5 mm at the blades'
    // end faces with this X range, by fraction as well (as before this option): here only
    // that on the surface is no deeper than by fraction
    assert!(
        sim_after < 0.02 && sim_before < 0.02,
        "{sim_before} {sim_after}"
    );
    assert!(
        gouge_after <= gouge_before.max(0.01) + 0.1,
        "{gouge_before} {gouge_after}"
    );
}

/// The four-blade impeller of the operation tests (`tests/fixtures/op_tests`): blades X -10 to
/// -2, twisted, level; a back disc behind them.
fn impeller() -> Mesh {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/fixtures/op_tests/op_impeller.stl"
    );
    Mesh::load(std::path::Path::new(path)).unwrap()
}

/// Both sides and the pencil pass, the X range past the blades' ends: the second side's passes
/// stop where the first side's last pass is, its last stretch anywhere along the channel, and
/// the pencil pass after them starts at the channel's nearer end. From further than four
/// stepovers along X (`SURFACE_HOP`) the tool is taken up and comes down at the pencil pass's
/// start: it was fed there along the surface from wherever it was, over the passes cut and up
/// the wall over the blade's end, 3.5 mm on this part.
#[test]
fn the_pencil_pass_is_not_fed_to_from_far_along_the_channel() {
    use marcam::toolpath::{pass_kinds, PassKind};
    let mesh = impeller();
    for find in ["foot", "rolling_ball"] {
        let j = job(
            json!({"x_range": [-13.5, 0.0], "span": "sector", "y_offset": 0.0,
            "sides": "both", "fillet_pencil": true, "fillet_find": find,
            "pass_spacing": "on_surface"}),
        );
        let tps = verified(&j, &mesh);
        let tp = &tps[0];
        let kinds = pass_kinds(tp);
        // each pencil pass: the ball's centre along X before it, and whether the tool is fed
        // to it (the feed moves to it are the pencil pass's own); and the X the passes go over
        let mut runs: Vec<(f64, bool)> = Vec::new();
        let mut ends = [f64::INFINITY, f64::NEG_INFINITY];
        let mut prev: Option<f64> = None;
        let mut was_pencil = false;
        for (m, k) in tp.moves.iter().zip(&kinds) {
            let Move::Pose { tip, axis, feed } = m else {
                continue;
            };
            let x = tip[0] + axis[0];
            let pencil = *k == Some(PassKind::FilletPencil);
            if pencil && !was_pencil {
                runs.push((prev.expect("a pass before the pencil pass"), feed.is_some()));
            }
            if !pencil && feed.is_some() {
                ends = [ends[0].min(x), ends[1].max(x)];
            }
            was_pencil = pencil;
            prev = Some(x);
        }
        // (four channels, two sides; every channel over the same X)
        assert_eq!(runs.len(), 8, "{find}: {runs:?}");
        let hop = 4.0 * STEPOVER;
        let (mut near, mut lifted) = (0, 0);
        for &(from, fed) in &runs {
            // (how far along X the passes ended from the channel's nearer end, where the
            // pencil pass starts)
            let off = (from - ends[0]).abs().min((from - ends[1]).abs());
            if fed {
                assert!(
                    off <= hop + 1e-6,
                    "{find}: fed to from {off:.2} mm off, {runs:?}"
                );
                near += 1;
            } else if off > hop {
                lifted += 1;
            }
        }
        eprintln!("{find}: pencil passes fed to from near by {near}, lifted to from far {lifted}");
        // (the second side's passes end far from the channels' ends, one side of each channel)
        assert!(lifted >= 4, "{find}: {runs:?}");
    }
}
